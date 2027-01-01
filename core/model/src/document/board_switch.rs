// SPDX-License-Identifier: MIT
//! A board's two shapes in the document: which boards a Bend Board bent and
//! the shape each has at the marker ([`Document::board_states`]), and the
//! one command that switches it ([`Document::switch_board`]).
//!
//! A switch is a feature, Flatten Board or Bend Again. Looking at the other
//! shape and coming back leaves no trace: the last switch is taken back
//! instead of adding its opposite, as long as nothing uses it, no toolpath
//! either. A switch that would fail is refused with the design as it was.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;
use std::sync::Arc;

use serde_json::Value;

use super::{Added, DocState, Document, ModelError, invalid};
use crate::features::board_state::{
    BoardNow, BoardShape, BoardStep, FromBent, board_now, board_steps, came_from_bent,
};
use crate::features::{BendAgainDef, FeatureDef, FeatureEntry, FlattenBoardDef, ValueInput};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::recompute::{ChangeHead, FeatureResult, FeatureStatus, Output, Read};

/// A board that a Bend Board bent, as it is at the marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardState {
    pub body: BodyUid,
    pub shape: BoardShape,
    /// The last Flatten Board or Bend Again of the board; a copy's goes on
    /// from its original's.
    pub last_switch: Option<FeatureUid>,
}

/// What [`Document::switch_board`] did.
#[derive(Debug, Clone, PartialEq)]
pub enum Switched {
    /// A Flatten Board or a Bend Again was added at the marker and
    /// succeeded, maybe with warnings.
    Added(Added),
    /// The board's last switch was taken back.
    Removed(FeatureUid),
}

impl<K: Kernel> Document<K> {
    /// The boards at the marker that a Bend Board bent, their copies by
    /// Move/Copy among them, in the order of their ids.
    pub fn board_states(&self) -> Vec<BoardState> {
        let history = self.history_to_marker();
        let entries = self.entries_by_uid();
        let bends = history.iter().any(|result| {
            matches!(
                entries.get(&result.uid).map(|entry| &entry.def),
                Some(FeatureDef::BendBoard(_))
            )
        });
        if !bends {
            return Vec::new();
        }
        let mut bodies: Vec<BodyUid> = self.bodies().iter().map(|body| body.uid).collect();
        bodies.sort_unstable();
        bodies
            .into_iter()
            .filter_map(|body| {
                let now = board_now(&self.steps_of(history, &entries, body));
                Some(BoardState {
                    body,
                    shape: now.shape?,
                    last_switch: now.last_switch,
                })
            })
            .collect()
    }

    /// Switches the board `body` to the shape `to` at the marker, in one
    /// undo step named after what was asked for: Flatten Board or Bend
    /// Again. The last switch is removed when the board has `to` without it
    /// and nothing uses it, no feature and no toolpath that is up to date;
    /// else the feature is added, to the body's component. A feature that
    /// would fail is not added: the command is refused with its words
    /// (failures of other features do not refuse it).
    ///
    /// `held` tells whether a toolpath is up to date that reads the body:
    /// CAM's commands are in a crate above this one, so the caller asks them
    /// (`cam_holds_version` of `mitcad-model-cam`).
    pub fn switch_board(
        &mut self,
        body: BodyUid,
        to: BoardShape,
        held: impl Fn(&Self, BodyUid) -> bool,
    ) -> Result<Switched, ModelError> {
        let component = self
            .body_component(body)
            .filter(|_| self.body_shape(body).is_some())
            .ok_or_else(|| invalid(format!("body {body} does not exist")))?;
        let label = self.body_name(body);
        let history = self.history_to_marker();
        let entries = self.entries_by_uid();
        let steps = self.steps_of(history, &entries, body);
        let now: BoardNow = board_now(&steps);
        match now.shape {
            Some(shape) if shape != to => {}
            Some(BoardShape::Flat) => return Err(invalid(format!("{label} is already flat"))),
            Some(BoardShape::Bent) => return Err(invalid(format!("{label} is already bent"))),
            None => {
                let piece = came_from_bent(history, |uid| entries.get(&uid).copied(), body)
                    == Some(FromBent::Piece);
                return Err(invalid(if piece {
                    format!(
                        "{label} was split off a bent board and cannot be switched: copy the \
                         board with Move/Copy and cut each copy instead"
                    )
                } else {
                    format!("{label} is not bent by a Bend Board")
                }));
            }
        }
        let command = match to {
            BoardShape::Flat => "Flatten Board",
            BoardShape::Bent => "Bend Again",
        };
        let undone = now
            .last_switch
            .filter(|uid| self.takes_back(*uid, body, to, &steps) && !held(self, body));
        if let Some(uid) = undone {
            if let Some(entry) = self.state.entry(uid) {
                self.state.editable(entry.component)?;
            }
            return self.apply(|state: &mut DocState| {
                state.remove_features(&BTreeSet::from([uid]));
                state.drop_gone_exclusions();
                Ok((command.to_owned(), Switched::Removed(uid)))
            });
        }
        let def: FeatureDef<ValueInput> = match (to, now.last_switch) {
            (BoardShape::Flat, _) => FeatureDef::FlattenBoard(FlattenBoardDef {
                body,
                marker: PhantomData,
            }),
            // (A flat board was made so by its last switch, a Flatten Board.)
            (BoardShape::Bent, Some(flatten)) => FeatureDef::BendAgain(BendAgainDef {
                body,
                flatten,
                marker: PhantomData,
            }),
            (BoardShape::Bent, None) => {
                return Err(invalid(format!("{label} is already bent")));
            }
        };
        self.state.editable(component)?;
        let added_uid = Cell::new(None);
        self.apply_checked(
            |state| {
                let added = state.add_feature_in(&def, None, component)?;
                added_uid.set(Some(added.uid));
                Ok((command.to_owned(), Switched::Added(added)))
            },
            |_, result| match added_uid
                .get()
                .and_then(|uid| result.result(uid))
                .map(|result| &result.status)
            {
                Some(FeatureStatus::Failed(failure)) => Err(invalid(failure.clone())),
                _ => Ok(()),
            },
        )
    }

    /// The results of the features before the marker.
    fn history_to_marker(&self) -> &[FeatureResult<K::Shape>] {
        let end = self.state.marker.min(self.result.results.len());
        &self.result.results[..end]
    }

    fn entries_by_uid(&self) -> BTreeMap<FeatureUid, &Arc<FeatureEntry>> {
        self.state
            .features
            .iter()
            .map(|entry| (entry.uid, entry))
            .collect()
    }

    fn steps_of(
        &self,
        history: &[FeatureResult<K::Shape>],
        entries: &BTreeMap<FeatureUid, &Arc<FeatureEntry>>,
        body: BodyUid,
    ) -> Vec<BoardStep> {
        board_steps(history, |uid| entries.get(&uid).copied(), body, |_| {})
    }

    /// Whether removing the switch `uid` of `body` gives the board the shape
    /// `to` and nothing in the design uses it: it is the board's own switch, not one a
    /// copy goes on from, no feature between it and the marker has anything
    /// to do with the board, and none in the timeline depends on it. Nor does
    /// a feature behind the marker name the board, or read or change it when
    /// it was last built: it was made on the shape this switch gives, and
    /// would miss it once the marker is there again. (A toolpath that is up
    /// to date and reads the board uses it too, which `held` of
    /// [`Self::switch_board`] tells: it was computed for what this very
    /// switch gave, and another one in its place later would leave it out of
    /// date although the board is the same.)
    fn takes_back(
        &self,
        uid: FeatureUid,
        body: BodyUid,
        to: BoardShape,
        steps: &[BoardStep],
    ) -> bool {
        let Some(at) = self.state.position(uid) else {
            return false;
        };
        let own = match &self.state.features[at].def {
            FeatureDef::FlattenBoard(def) => def.body == body,
            FeatureDef::BendAgain(def) => def.body == body,
            _ => false,
        };
        if !own || !self.state.dependents(&BTreeSet::from([uid])).is_empty() {
            return false;
        }
        let without: Vec<BoardStep> = steps
            .iter()
            .filter(|step| step.uid != uid)
            .cloned()
            .collect();
        if board_now(&without).shape != Some(to) {
            return false;
        }
        let history = self.history_to_marker();
        let (before, behind) =
            self.state.features[at + 1..].split_at(self.state.marker.saturating_sub(at + 1));
        // One that is not built just now: what it will do when it is cannot be
        // told.
        let used = before.iter().any(|entry| {
            history
                .iter()
                .find(|result| result.uid == entry.uid)
                .filter(|result| result.status.is_ok())
                .and_then(|result| result.output.as_deref())
                .is_none_or(|output| touches_board(output, body) || names_board(entry, body))
        });
        // Behind the marker none is built.
        let awaited = || {
            behind.iter().any(|entry| {
                let last = self.cache.last_output(entry.uid);
                last.is_some_and(|output| touches_board(output, body)) || names_board(entry, body)
            })
        };
        !used && !awaited()
    }
}

/// Whether the evaluation that gave `output` read or changed `body`.
fn touches_board<S>(output: &Output<S>, body: BodyUid) -> bool {
    output.reads.iter().any(|read| reads_body(read, body))
        || output.changes.heads().iter().any(|head| match head {
            ChangeHead::Set(uid, _) | ChangeHead::Remove(uid) => *uid == body,
        })
}

/// Whether the feature's definition names `body`.
fn names_board(entry: &FeatureEntry, body: BodyUid) -> bool {
    // Its JSON form, which finds the body wherever a definition names it;
    // the values do not matter here.
    let def = entry
        .def
        .map_params(&mut |_, _| Ok::<_, ()>(()))
        .ok()
        .and_then(|def| serde_json::to_value(def).ok())
        .unwrap_or(Value::Null);
    names(&def, &body.to_string())
}

/// Whether an evaluation that recorded `read` looked at `body`.
fn reads_body(read: &Read, body: BodyUid) -> bool {
    // (Every kind is listed, so that a new one is decided here.)
    match read {
        Read::Body(uid, _)
        | Read::BodyIn(_, uid, _)
        | Read::Sheet(uid, _)
        | Read::PrintBed(uid, _) => *uid == body,
        Read::AllBodies(bodies) | Read::BodiesIn(_, bodies) => {
            bodies.iter().any(|(uid, _)| *uid == body)
        }
        Read::InPosition(_, read) => reads_body(read, body),
        Read::SheetRules(..)
        | Read::Param(..)
        | Read::Sketch(..)
        | Read::Output(..)
        | Read::Datum(..)
        | Read::Placement(..)
        | Read::Assembly(..)
        | Read::JoinTolerance(..)
        | Read::Source(..)
        | Read::Pieces(..)
        | Read::PrintLayer(..)
        | Read::WallFlange(..)
        | Read::Placing(..)
        | Read::Flexed(..)
        | Read::Gravity(..)
        | Read::Density(..)
        | Read::CornerReliefs(..)
        | Read::PrintVolume(..)
        | Read::Table(..)
        | Read::Condition(..)
        | Read::PositionProblem(..)
        | Read::CutScope(..)
        | Read::ListsTargets
        | Read::Profiles(..)
        | Read::PartNumbers(..)
        | Read::PiecesUnlisted
        | Read::Formula(..)
        | Read::Available(..)
        | Read::Structure(..)
        | Read::RigidGroups(..) => false,
    }
}

/// Whether a definition's JSON has `body` anywhere, as a value or a key.
fn names(value: &Value, body: &str) -> bool {
    match value {
        Value::String(text) => text == body,
        Value::Array(list) => list.iter().any(|value| names(value, body)),
        Value::Object(map) => map
            .iter()
            .any(|(key, value)| key == body || names(value, body)),
        _ => false,
    }
}
