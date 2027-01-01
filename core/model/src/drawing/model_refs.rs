// SPDX-License-Identifier: MIT
//! Every place where a drawing names the model (mitcad#6460): a body, the
//! occurrence that places it, a face or an edge of it, a feature. One list
//! for all that rewrites those names when the model's change: an occurrence
//! moved to another parent (`document/reparent.rs`), a component replaced
//! (`document/replace_component.rs`), bodies moved or renamed
//! (`document/follow_paths.rs`) and a component copied with its drawings
//! (`document/drawings.rs`).
//!
//! The definitions are taken apart field by field, without `..`: a new
//! field of a sheet, a view, a pick or a cut sheet's part does not compile
//! until it is said here whether it names the model.

use super::annotate_def::{EdgeCrossing, ViewPick};
use super::cut_sheet_def::{CutMark, CutPart, CutSheet};
use super::def::{
    BodyEdges, Drawing, DrawingSheet, DrawingView, HiddenMark, HiddenPlacement, LineStyle,
    LocalSection, Subject, SubjectBody,
};
use super::hatch_def::HatchChoice;
use super::instructions_def::Instructions;
use super::review_def::SubjectScope;
use super::shared::Shared;
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, FeatureUid, OccurrenceUid};
use crate::topo::{EdgeName, FaceName};

/// The occurrence path of a [`ModelRef`], from the drawing's component.
#[derive(Debug)]
pub(crate) enum RefPath<'a> {
    /// It has none: a sketch or a bend, named by its feature alone.
    None,
    /// The occurrence itself is what is named (a view of an occurrence, one
    /// taken out of a view).
    Named(&'a mut OccurrencePath),
    /// Where the body is placed; left out, in the drawing's component
    /// itself (a pick, a line's style).
    Own(&'a mut Option<OccurrencePath>),
    /// Where the body is placed; left out, wherever the design places it (a
    /// view's recorded body, a cut sheet's part).
    Anywhere(&'a mut Option<OccurrencePath>),
}

impl RefPath<'_> {
    /// The path, when one is kept.
    pub(crate) fn get_mut(&mut self) -> Option<&mut OccurrencePath> {
        match self {
            Self::None => None,
            Self::Named(path) => Some(path),
            Self::Own(path) | Self::Anywhere(path) => Option::as_mut(path),
        }
    }

    /// Where the body is placed, as far as the reference says: the empty
    /// path for one left out in the drawing's component itself; None when
    /// it does not say.
    fn placed(&self) -> Option<&[OccurrenceUid]> {
        match self {
            Self::None => None,
            Self::Named(path) => Some(&path.0),
            Self::Own(path) => Some(Option::as_ref(path).map_or(&[], |p| p.0.as_slice())),
            Self::Anywhere(path) => Option::as_ref(path).map(|p| p.0.as_slice()),
        }
    }
}

/// One name of the model a drawing keeps, to read or to change in place.
#[derive(Debug)]
pub(crate) struct ModelRef<'a> {
    pub path: RefPath<'a>,
    pub body: Option<&'a mut BodyUid>,
    pub edge: Option<&'a mut EdgeName>,
    pub face: Option<&'a mut FaceName>,
    /// A sketch or a sheet-metal feature.
    pub feature: Option<&'a mut FeatureUid>,
    /// A hatch choice, which shows nothing of its own: it never keeps an
    /// occurrence from moving out of the drawing's component (mitcad#6508).
    pub hatch: bool,
}

impl<'a> ModelRef<'a> {
    fn at(path: RefPath<'a>) -> Self {
        Self {
            path,
            body: None,
            edge: None,
            face: None,
            feature: None,
            hatch: false,
        }
    }

    fn feature(feature: &'a mut FeatureUid) -> Self {
        Self {
            feature: Some(feature),
            ..Self::at(RefPath::None)
        }
    }

    /// Its path as `map` gives it for the one it has (the empty one where
    /// a body lies in the drawing's component itself); None keeps it.
    /// Whether it changed.
    pub(crate) fn repath(
        &mut self,
        map: impl FnOnce(&[OccurrenceUid]) -> Option<Vec<OccurrenceUid>>,
    ) -> bool {
        let Some(old) = self.path.placed() else {
            return false;
        };
        let Some(new) = map(old).filter(|new| new != old) else {
            return false;
        };
        let new = OccurrencePath(new);
        match &mut self.path {
            RefPath::None => return false,
            RefPath::Named(path) => **path = new,
            RefPath::Own(path) | RefPath::Anywhere(path) => **path = Some(new),
        }
        true
    }

    /// Itself with the names that `rename` renames in its JSON form, an
    /// object of its `body`, `occurrence`, `edge`, `face` and `feature` (so
    /// that a body's new name can depend on where it is placed); as it was
    /// when that does not read back. Whether it changed.
    ///
    /// An occurrence named alone that would become one above it stays as it
    /// was: the occurrence is gone, and what was chosen for it is not chosen
    /// for all that held it.
    pub(crate) fn rename(&mut self, rename: &dyn Fn(&mut serde_json::Value) -> bool) -> bool {
        use serde_json::{Map, Value};
        fn put<T: serde::Serialize>(fields: &mut Map<String, Value>, key: &str, item: Option<&T>) {
            if let Some(value) = item.and_then(|item| serde_json::to_value(item).ok()) {
                fields.insert(key.to_owned(), value);
            }
        }
        /// The new content of a field it has; None when it does not read.
        fn take<T: serde::de::DeserializeOwned>(
            fields: &mut Map<String, Value>,
            key: &str,
            held: bool,
        ) -> Option<Option<T>> {
            if !held {
                return Some(None);
            }
            serde_json::from_value(fields.remove(key)?).ok().map(Some)
        }

        let mut fields = Map::new();
        put(&mut fields, "body", self.body.as_deref());
        put(&mut fields, "occurrence", self.path.get_mut().as_deref());
        put(&mut fields, "edge", self.edge.as_deref());
        put(&mut fields, "face", self.face.as_deref());
        put(&mut fields, "feature", self.feature.as_deref());
        let mut value = Value::Object(fields);
        if !rename(&mut value) {
            return false;
        }
        let Value::Object(mut fields) = value else {
            return false;
        };
        let held = self.path.get_mut().is_some();
        let (Some(body), Some(path), Some(edge), Some(face), Some(feature)) = (
            take::<BodyUid>(&mut fields, "body", self.body.is_some()),
            take::<OccurrencePath>(&mut fields, "occurrence", held),
            take::<EdgeName>(&mut fields, "edge", self.edge.is_some()),
            take::<FaceName>(&mut fields, "face", self.face.is_some()),
            take::<FeatureUid>(&mut fields, "feature", self.feature.is_some()),
        ) else {
            return false;
        };
        let whole = self.body.is_none();
        if let (Some(old), Some(new)) = (self.path.get_mut(), &path)
            && whole
            && old.0.len() > new.0.len()
            && old.0.starts_with(&new.0)
        {
            return false;
        }
        let mut changed = false;
        changed |= set(self.path.get_mut(), path);
        changed |= set(self.body.as_deref_mut(), body);
        changed |= set(self.edge.as_deref_mut(), edge);
        changed |= set(self.face.as_deref_mut(), face);
        changed |= set(self.feature.as_deref_mut(), feature);
        changed
    }
}

/// `slot` given `new`, where there are both: whether that changed it.
pub(crate) fn set<T: PartialEq>(slot: Option<&mut T>, new: Option<T>) -> bool {
    match (slot, new) {
        (Some(slot), Some(new)) if *slot != new => {
            *slot = new;
            true
        }
        _ => false,
    }
}

fn recorded<'a>(body: &'a mut SubjectBody, out: &mut Vec<ModelRef<'a>>) {
    let SubjectBody { body, occurrence } = body;
    out.push(ModelRef {
        body: Some(body),
        ..ModelRef::at(RefPath::Anywhere(occurrence))
    });
}

fn picked<'a>(pick: &'a mut ViewPick, out: &mut Vec<ModelRef<'a>>) {
    let ViewPick {
        body,
        occurrence,
        edge,
        face,
        point: _,
        on_face: _,
        on_cut: _,
        // A mark another annotation of the view draws.
        drawn: _,
        side: _,
        outline: _,
        extreme: _,
        bend,
        crossing,
        along: _,
        // A leg of the view's own section line.
        leg: _,
        tangent: _,
    } = pick;
    out.push(ModelRef {
        body: Some(body),
        edge: edge.as_mut(),
        face: face.as_mut(),
        // A bend line's bend (mitcad#2280).
        feature: bend.as_mut().map(|line| &mut line.bend.feature),
        ..ModelRef::at(RefPath::Own(occurrence))
    });
    // The second edge of where two edges cross (mitcad#4626), whose body
    // may be another.
    if let Some(crossing) = crossing {
        let EdgeCrossing {
            body,
            occurrence,
            edge,
            face,
            side: _,
            sense: _,
            index: _,
        } = &mut **crossing;
        out.push(ModelRef {
            body: Some(body),
            edge: edge.as_mut(),
            face: face.as_mut(),
            ..ModelRef::at(RefPath::Own(occurrence))
        });
    }
}

/// What names a body where it is placed, or, without a body, every body an
/// occurrence places.
fn chosen<'a>(
    body: &'a mut Option<BodyUid>,
    occurrence: &'a mut Option<OccurrencePath>,
) -> ModelRef<'a> {
    ModelRef {
        body: body.as_mut(),
        ..ModelRef::at(RefPath::Own(occurrence))
    }
}

fn of_view<'a>(view: &'a mut DrawingView, out: &mut Vec<ModelRef<'a>>) {
    let DrawingView {
        id: _,
        kind: _,
        place: _,
        scale: _,
        scale_notation: _,
        style: _,
        label: _,
        label_offset: _,
        letter_offsets: _,
        arrow_offsets: _,
        subject,
        breaks: _,
        local_sections,
        aligned: _,
        center_marks: _,
        retrieved_dimensions: _,
        model_annotations: _,
        annotations,
        rotation: _,
        sketch,
        lines,
        // An explode view, by its name, and its step.
        explode: _,
        explode_step_id: _,
        hidden: _,
        scope,
        frame: _,
        isometric_hidden_lines: _,
        inherit_breaks: _,
        thread_symbols: _,
        body_edges,
        sketches,
        hidden_marks,
        model_space_number: _,
        hidden_placements,
        show_zone: _,
        sheet_scale: _,
        given_direction: _,
    } = view;
    match subject {
        Some(Subject::Occurrence { occurrence }) => {
            out.push(ModelRef::at(RefPath::Named(occurrence)));
        }
        Some(Subject::Bodies { bodies }) => bodies.iter_mut().for_each(|b| recorded(b, out)),
        // A Flat Pattern's body (mitcad#2280).
        Some(Subject::FlatPattern {
            body,
            occurrence,
            bend_notes: _,
            flipped: _,
        }) => out.push(ModelRef {
            body: Some(body),
            ..ModelRef::at(RefPath::Anywhere(occurrence))
        }),
        // A Display State, by its name.
        Some(Subject::Design | Subject::ModelSpace { .. } | Subject::DisplayState { .. })
        | None => {}
    }
    // What its recorded bodies stand for (mitcad#3649).
    match scope {
        Some(SubjectScope::Component {
            hidden,
            excluded,
            excluded_occurrences,
            warn: _,
        }) => {
            for body in hidden.iter_mut().chain(excluded) {
                recorded(body, out);
            }
            for occurrence in excluded_occurrences {
                out.push(ModelRef::at(RefPath::Named(occurrence)));
            }
        }
        Some(SubjectScope::Chosen) | None => {}
    }
    // What a local section's depth is measured to (mitcad#3854).
    for section in local_sections {
        let LocalSection {
            boundary: _,
            depth: _,
            shape: _,
            sides: _,
            sketch: _,
            depth_from,
        } = section;
        if let Some(reference) = depth_from {
            picked(&mut reference.pick, out);
        }
    }
    // The annotations' picks with the reference edges (mitcad#5429), a
    // drawn line's or arc's references (mitcad#3323) and the curves its
    // sketches project from its edges (mitcad#5811).
    let picks = annotations
        .iter_mut()
        .flat_map(|a| a.all_picks_mut())
        .chain(sketch.iter_mut().flat_map(|s| s.refs_mut()))
        .chain(
            sketches
                .iter_mut()
                .flat_map(|s| s.links.iter_mut().filter_map(|l| l.edge_mut())),
        );
    for pick in picks {
        picked(pick, out);
    }
    // The lines' styles (mitcad#1546).
    for line in lines {
        let LineStyle {
            body,
            occurrence,
            edge,
            width: _,
            pattern: _,
            shown: _,
            color: _,
            plain: _,
        } = line;
        out.push(ModelRef {
            edge: edge.as_mut(),
            ..chosen(body, occurrence)
        });
    }
    // The bodies' hidden and tangent edges (mitcad#5158).
    for choice in body_edges {
        let BodyEdges {
            body,
            occurrence,
            hidden: _,
            tangent: _,
        } = choice;
        out.push(chosen(body, occurrence));
    }
    // The automatic centre marks hidden (mitcad#5933).
    for mark in hidden_marks {
        let HiddenMark {
            body,
            occurrence,
            edge,
            face,
        } = mark;
        out.push(ModelRef {
            body: Some(body),
            edge: edge.as_mut(),
            face: face.as_mut(),
            ..ModelRef::at(RefPath::Own(occurrence))
        });
    }
    // What it alone hides (mitcad#6258).
    for placement in hidden_placements {
        let HiddenPlacement { body, occurrence } = placement;
        out.push(chosen(body, occurrence));
    }
}

impl DrawingSheet {
    /// Every place where the sheet names the model, to change in place.
    pub(crate) fn model_refs(&mut self) -> Vec<ModelRef<'_>> {
        let Self {
            name: _,
            size: _,
            orientation: _,
            projection: _,
            title_block: _,
            template: _,
            units: _,
            // A ratio and its notation (mitcad#8198).
            chosen_scale: _,
            annotations: _,
            views,
            notes: _,
            // Items on the sheet refer to no model.
            legacy_sketch: _,
            paper: _,
            hatches,
            // Views of another design's drawing, by its file.
            linked: _,
            drawn_annotations: _,
            // Inspection items name annotations and views, not the model.
            inspection: _,
            // Parameters by their names, as the texts do.
            parameter_tables: _,
            links,
            // A page of assembly instructions names its own items.
            page: _,
            // Other sheets' views, named there; taken over from them again
            // once the drawing is changed (`Drawing::link_sheets`).
            elsewhere: _,
        } = self;
        let mut out = Vec::new();
        for view in views {
            of_view(view, &mut out);
        }
        // The hatching chosen for bodies and occurrences (mitcad#3135).
        for choice in hatches {
            let HatchChoice {
                body,
                occurrence,
                angle: _,
                spacing: _,
                sectioned: _,
            } = choice;
            out.push(ModelRef {
                hatch: true,
                ..chosen(body, occurrence)
            });
        }
        // The leaders and offsets between views (mitcad#5816).
        for link in links {
            for end in link.ends_mut() {
                if let Some(pick) = end.pick_mut() {
                    picked(pick, &mut out);
                }
            }
        }
        out
    }
}

impl Instructions {
    /// Every place where the instructions name the model (mitcad#7285), to
    /// change in place.
    pub(crate) fn model_refs(&mut self) -> Vec<ModelRef<'_>> {
        let Self {
            explode: _,
            size: _,
            orientation: _,
            steps_per_page: _,
            parts_page: _,
            cover: _,
            words: _,
            steps: _,
            bodies,
            unplaced,
            hidden,
        } = self;
        let mut out = Vec::new();
        for body in bodies.iter_mut().chain(unplaced).chain(hidden) {
            recorded(body, &mut out);
        }
        out
    }
}

impl CutSheet {
    /// Every place where the cut sheet names the model, to change in place.
    pub(crate) fn model_refs(&mut self) -> Vec<ModelRef<'_>> {
        let Self {
            width: _,
            height: _,
            parts,
            kerf: _,
            cutting: _,
            kerf_from_rules: _,
            spacing: _,
            edge: _,
            grain: _,
            offcut,
            nested: _,
            saw,
        } = self;
        let mut out = Vec::new();
        // A saw plan's parts; what came of it counts them by their places.
        for part in saw.iter_mut().flat_map(|saw| &mut saw.parts) {
            let super::saw_plan_def::SawPart {
                body,
                count: _,
                grain: _,
                left_out: _,
                around: _,
            } = part;
            out.push(ModelRef {
                body: Some(body),
                ..ModelRef::at(RefPath::None)
            });
        }
        // The offcut's sketch (mitcad#7222).
        if let Some(offcut) = offcut {
            let super::cut_sheet_def::CutOffcut { sketch, region: _ } = offcut;
            out.push(ModelRef::feature(sketch));
        }
        for part in parts {
            let CutPart {
                id: _,
                body,
                occurrence,
                face,
                place: _,
                rotation: _,
                flat: _,
                marks,
                grain: _,
                coped: _,
            } = part;
            out.push(ModelRef {
                body: Some(body),
                face: face.as_mut(),
                ..ModelRef::at(RefPath::Anywhere(occurrence))
            });
            for mark in marks {
                let CutMark { sketch, kind: _ } = mark;
                out.push(ModelRef::feature(sketch));
            }
        }
        out
    }
}

impl Drawing {
    /// Changes every place where the drawing names the model with `edit`,
    /// which says whether it changed the one it is given; whether any
    /// changed. A sheet without a change stays shared
    /// ([`Drawing::change_sheets`], mitcad#4828).
    pub(crate) fn change_model_refs(
        &mut self,
        mut edit: impl FnMut(&mut ModelRef<'_>) -> bool,
    ) -> bool {
        let mut each = |refs: Vec<ModelRef<'_>>| {
            let mut changed = false;
            for mut reference in refs {
                changed |= edit(&mut reference);
            }
            changed
        };
        let mut changed = false;
        for sheet in &mut self.sheets {
            changed |= Shared::change(sheet, |sheet| each(sheet.model_refs()));
        }
        if let Some(cut) = &mut self.cut_sheet {
            changed |= each(cut.model_refs());
        }
        if let Some(instructions) = &mut self.instructions {
            changed |= each(instructions.model_refs());
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    /// A drawing with every kind of name of the model on it, each through
    /// the occurrence O1, and a cut sheet's part (which a drawing with
    /// views has none of outside this test).
    fn every_kind() -> Drawing {
        let pick = |edge: &str| {
            json!({"body": "F2.b0", "occurrence": "O1", "edge": edge,
                   "bend": {"bend": {"feature": "F2", "slot": 1}},
                   "crossing": {"body": "F2.b0", "occurrence": "O1", "edge": edge, "sense": 1}})
        };
        let edge = "E{F2:end(r{c1})|F2:side(c1)}";
        let body = json!({"body": "F2.b0", "occurrence": "O1"});
        let of = |fields: Value| {
            let mut all = body.clone();
            for (key, value) in fields.as_object().unwrap() {
                all[key] = value.clone();
            }
            all
        };
        serde_json::from_value(json!({
            "uid": "D1", "name": "Drawing1",
            "sheets": [{
                "name": "Sheet1",
                "views": [
                    {"id": 1, "kind": {"type": "base", "direction": "front"}, "place": [0, 0],
                     "subject": {"type": "bodies", "bodies": [body]},
                     "scope": {"type": "component", "hidden": [body], "excluded": [body],
                               "excluded_occurrences": ["O1"]},
                     "local_sections": [{"boundary": [[0, 0], [1, 0], [0, 1]], "depth": 5,
                                         "depth_from": {"view": 2, "pick": pick(edge)}}],
                     "annotations": [{"id": 1, "type": "linear", "picks": [pick(edge)],
                                      "reference": pick(edge)}],
                     "lines": [of(json!({"edge": edge, "width": "thick",
                                         "pattern": "continuous"}))],
                     "body_edges": [of(json!({"hidden": true}))],
                     "sketches": [{"id": 1, "name": "Sketch1",
                                   "links": [{"curve": "c1", "pick": pick(edge)}]}],
                     "hidden_marks": [of(json!({"face": "F2:side(c1)"}))],
                     "hidden_placements": [body, {"occurrence": "O1"}]},
                    {"id": 2, "kind": {"type": "base", "direction": "top"}, "place": [0, 0],
                     "subject": {"type": "occurrence", "occurrence": "O1"}},
                    {"id": 3, "kind": {"type": "base", "direction": "top"}, "place": [0, 0],
                     "subject": {"type": "flat_pattern", "body": "F2.b0", "occurrence": "O1"}},
                ],
                "hatches": [of(json!({"angle": 135})),
                            {"occurrence": "O1", "sectioned": false}],
                "links": [{"id": 4, "type": "leader",
                           "first": {"on": "view", "view": 1, "pick": pick(edge)},
                           "second": {"on": "sheet", "at": [0, 0]}}],
            }],
            "cut_sheet": {"width": 100, "height": 100,
                          "offcut": {"sketch": "F2", "region": "r{c1}"}, "parts": [
                of(json!({"id": 1, "place": [0, 0], "face": "F2:side(c1)",
                          "marks": [{"sketch": "F2", "kind": "engrave"}]}))]},
            "instructions": {"explode": "Explode1", "bodies": [body], "unplaced": [body]},
        }))
        .unwrap()
    }

    /// mitcad#6460: no place of a drawing that names the model is left out,
    /// whatever it is: nothing of the old names is in its file form after
    /// each was changed.
    #[test]
    fn no_place_that_names_the_model_is_left_out() {
        let mut drawing = every_kind();
        let step = drawing.sheets[0].clone();
        // Nothing changed: the sheet stays the pointer it was.
        assert!(!drawing.change_model_refs(|_| false));
        assert!(Shared::ptr_eq(&drawing.sheets[0], &step));

        let new = OccurrenceUid(7);
        assert!(drawing.change_model_refs(|r| r.repath(|_| Some(vec![new]))));
        let text = serde_json::to_string(&drawing).unwrap();
        assert!(!text.contains("\"O1\""), "{text}");

        let rename = |value: &mut Value| {
            let old = value.to_string();
            let new = old.replace("F2", "F9");
            *value = serde_json::from_str(&new).unwrap();
            new != old
        };
        assert!(drawing.change_model_refs(|r| r.rename(&rename)));
        let text = serde_json::to_string(&drawing).unwrap();
        assert!(!text.contains("F2"), "{text}");
        assert!(text.contains("\"O7\""), "{text}");
    }

    #[test]
    fn a_path_left_out_follows_only_where_it_names_a_place() {
        let into = |_: &[OccurrenceUid]| Some(vec![OccurrenceUid(3)]);
        // A pick without a path is on a body of the drawing's component.
        let mut own = None;
        let mut reference = ModelRef::at(RefPath::Own(&mut own));
        assert!(reference.repath(into));
        assert_eq!(own, Some(OccurrencePath(vec![OccurrenceUid(3)])));
        // A recorded body without one is found wherever it is placed.
        let mut anywhere = None;
        assert!(!ModelRef::at(RefPath::Anywhere(&mut anywhere)).repath(into));
        assert_eq!(anywhere, None);
    }

    #[test]
    fn a_choice_for_an_occurrence_that_is_gone_is_not_made_for_all_that_held_it() {
        let cut = |value: &mut Value| {
            value["occurrence"] = json!("O1");
            true
        };
        let inner = || Some(OccurrencePath(vec![OccurrenceUid(1), OccurrenceUid(4)]));
        let (mut path, mut none) = (inner(), None);
        assert!(!chosen(&mut none, &mut path).rename(&cut));
        assert_eq!(path, inner());
        // A body's own choice goes with the body.
        let mut body = Some(BodyUid::new(FeatureUid(2), 0));
        assert!(chosen(&mut body, &mut path).rename(&cut));
        assert_eq!(path, Some(OccurrencePath(vec![OccurrenceUid(1)])));
    }
}
