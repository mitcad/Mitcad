// SPDX-License-Identifier: MIT
//! Shaft grooves (mitcad#6397) as the parts and the texts on them need
//! them: the groove a picked face is of, its standard and the face it is
//! cut into, and the options of a ring or a key placed on it, which are
//! bound to the groove's own parameters, so that the part follows the
//! groove (`reference/linked-designs.md`, "Mount frames").

use std::collections::BTreeMap;

use super::components::InsertOptions;
use super::mounts::{MountInput, MountSource, listed_mounts};
use super::{DocState, Document, ModelError};
use crate::features::geom_ref::GeomRef;
use crate::features::joint::{MountGroove, MountSpec};
use crate::features::shaft_groove::{CalloutFace, GrooveKind, GrooveStandard, MOUNT};
use crate::features::{FeatureDef, Seat, ShaftGrooveDef, ValueInput};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::topo::FaceName;

/// The groove a ring or a key is placed in (mitcad#6397): its feature and
/// name, its standard, and the size and length the part's options take.
#[derive(Debug, Clone, PartialEq)]
pub struct GroovePlace {
    pub feature: FeatureUid,
    pub name: String,
    pub standard: GrooveStandard,
    /// mm; None when the part has no option for it.
    pub size: Option<f64>,
    pub length: Option<f64>,
}

/// Of a part's frames the one for a groove of `standard`: the first made
/// for it, else the first made for any groove.
pub(super) fn groove_frame<T>(
    frames: &[T],
    spec: impl Fn(&T) -> &MountSpec,
    standard: GrooveStandard,
) -> Option<&T> {
    let made_for = |f: &T| spec(f).groove.as_ref().map(|g| g.standard);
    frames
        .iter()
        .find(|f| made_for(f) == Some(standard))
        .or_else(|| frames.iter().find(|f| made_for(f).is_some()))
}

impl<K: Kernel> Document<K> {
    /// The shaft groove at the marker a face, an edge of one or its frame
    /// is of.
    fn picked_groove(&self, geometry: &GeomRef) -> Option<(FeatureUid, &ShaftGrooveDef)> {
        let makers: Vec<FeatureUid> = match geometry {
            GeomRef::Face { face, .. } => vec![face.feature],
            GeomRef::Edge { edge, .. } => edge.faces().iter().map(|f| f.feature).collect(),
            GeomRef::Mount { feature, name } if name == MOUNT => vec![*feature],
            _ => Vec::new(),
        };
        makers
            .into_iter()
            .find_map(|uid| match &self.feature(uid)?.def {
                FeatureDef::ShaftGroove(def) => Some((uid, def)),
                _ => None,
            })
    }

    /// [`Document::picked_groove`] of a standard, with it; a custom groove
    /// has none.
    pub(super) fn standard_groove(
        &self,
        geometry: &GeomRef,
    ) -> Option<(FeatureUid, GrooveStandard)> {
        let (uid, _) = self.picked_groove(geometry)?;
        Some((uid, self.groove_standard(uid)?))
    }

    /// The standard of a shaft groove: its own, its mate's or the one its
    /// face gives; None for a custom one.
    pub fn groove_standard(&self, uid: FeatureUid) -> Option<GrooveStandard> {
        let FeatureDef::ShaftGroove(def) = &self.feature(uid)?.def else {
            return None;
        };
        if let Some(mate) = def.mate {
            let FeatureDef::ShaftGroove(mate) = &self.feature(mate)?.def else {
                return None;
            };
            return Some(mate.standard.unwrap_or(GrooveStandard::Din6885));
        }
        match (def.kind, def.standard) {
            (GrooveKind::Custom, _) => None,
            (_, Some(standard)) => Some(standard),
            (GrooveKind::Keyway, None) => Some(GrooveStandard::Din6885),
            (GrooveKind::RetainingRing, None) => Some(if self.shaft_groove_face(uid)?.hole {
                GrooveStandard::Din472
            } else {
                GrooveStandard::Din471
            }),
        }
    }

    /// The shaft or the bore a groove is cut into, at the marker. A ring
    /// groove's bottom tells a bore by itself.
    pub fn shaft_groove_face(&self, uid: FeatureUid) -> Option<CalloutFace> {
        let entry = self.feature(uid)?;
        let FeatureDef::ShaftGroove(def) = &entry.def else {
            return None;
        };
        if def.kind != GrooveKind::Keyway {
            let shape = self.body_shape(def.body)?;
            let bottom: FaceName = format!("{uid}:bottom").parse().ok()?;
            let cylinder = self.kernel().face_cylinder(shape, &bottom).ok()?;
            return Some(CalloutFace {
                diameter: 2.0 * cylinder.radius,
                hole: cylinder.internal,
            });
        }
        let seat = Seat {
            shaft: GeomRef::Face {
                body: def.body,
                face: def.face.clone(),
            },
            link: None,
            offset: None,
            flip: false,
            near: None,
        };
        let frame = self.seat_frame(&seat, entry.component).ok()?;
        Some(CalloutFace {
            diameter: frame.diameter,
            hole: frame.hole,
        })
    }

    /// What a plan says of the groove its part goes into.
    pub(super) fn groove_place(
        &self,
        uid: FeatureUid,
        standard: GrooveStandard,
        made_for: &MountGroove,
    ) -> Option<GroovePlace> {
        let entry = self.feature(uid)?;
        let FeatureDef::ShaftGroove(def) = &entry.def else {
            return None;
        };
        let value = |option: &Option<String>, id| {
            option
                .as_ref()
                .and(id)
                .and_then(|id| self.parameters().value(id))
        };
        Some(GroovePlace {
            feature: uid,
            name: entry.name.clone(),
            standard,
            size: value(&made_for.size, def.size_parameter),
            length: value(&made_for.length, def.length_parameter),
        })
    }

    /// A part of the design `source` placed by `input` on a shaft groove of
    /// the standard its frame is made for: the frame's `groove` and the
    /// shaft groove. None for any other placement.
    fn made_for_groove(
        &self,
        source: &DocState,
        input: &MountInput,
    ) -> Option<(MountGroove, &ShaftGrooveDef)> {
        let geometry = input.at.geometry.as_ref()?;
        let (_, standard) = self.standard_groove(geometry)?;
        let (_, def) = self.picked_groove(geometry)?;
        let specs: Vec<MountSpec> = listed_mounts(source)
            .into_iter()
            .map(|(_, spec)| spec)
            .collect();
        let own = match &input.frame {
            Some(name) => specs.iter().find(|s| s.name == *name),
            None => groove_frame(&specs, |s| s, standard),
        }?;
        let made_for = own.groove.clone().filter(|g| g.standard == standard)?;
        Some((made_for, def))
    }

    /// Whether a part of the design `source` placed by `input` goes into a
    /// shaft groove made for it, which then gives its size: By Diameter
    /// (mitcad#6398) has none to choose.
    pub(super) fn sized_by_groove(&self, source: &DocState, input: &MountInput) -> bool {
        self.made_for_groove(source, input).is_some()
    }

    /// The options of a part of the design `source` placed by `input` on a
    /// shaft groove of the standard its frame is made for: `given` and,
    /// where it does not say otherwise, the options the frame names bound
    /// to the groove's size and length. None for any other placement.
    pub(super) fn groove_values(
        &self,
        source: &DocState,
        input: &MountInput,
        given: Option<&BTreeMap<String, ValueInput>>,
    ) -> Option<BTreeMap<String, ValueInput>> {
        let (made_for, def) = self.made_for_groove(source, input)?;
        let mut values = given.cloned().unwrap_or_default();
        let mut bound = false;
        for (option, id) in [
            (&made_for.size, def.size_parameter),
            (&made_for.length, def.length_parameter),
        ] {
            if let (Some(option), Some(id)) = (option, id)
                && !values.contains_key(option)
            {
                values.insert(option.clone(), ValueInput::Name(self.parameters().name(id)));
                bound = true;
            }
        }
        bound.then_some(values)
    }

    /// An insert's options with those a groove gives
    /// ([`Document::groove_values`]); None when it gives none. A copy has
    /// the design's own values.
    pub(super) fn bound_to_groove(
        &self,
        source: MountSource<'_>,
        options: &InsertOptions,
    ) -> Result<Option<InsertOptions>, ModelError> {
        let Some(input) = options.mount.as_ref().filter(|_| options.link) else {
            return Ok(None);
        };
        let picked = input.at.geometry.as_ref();
        if picked.and_then(|g| self.standard_groove(g)).is_none() {
            return Ok(None);
        }
        let (design, _) = self.mount_design(source)?;
        Ok(self
            .groove_values(&design, input, options.parameters.as_ref())
            .map(|parameters| InsertOptions {
                parameters: Some(parameters),
                ..options.clone()
            }))
    }
}
