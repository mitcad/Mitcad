// SPDX-License-Identifier: MIT
//! Components of other documents filled from those documents (mitcad#196).
//!
//! The replay places each occurrence of a component of another document as
//! an occurrence of an empty component standing for it
//! ([`crate::components`]). When the caller has imported the other
//! document from its own file (`mitcad-ffi`: a local reference folder, a
//! file the user chose), [`link_references`] copies it with its history
//! into that component once the replay is done, so that every occurrence
//! shows it where the file places it. The replay itself does not see the
//! copied bodies: it matches the file's own history, which keeps none of
//! them.
//!
//! The captured positions of occurrences inside those components (left
//! out of the replay: the components were empty) then place the copied
//! occurrences, as `capture_position` features of those components at the
//! end of the timeline: each path's levels inside the other document are
//! named by the GUIDs its occurrences carry. A copied component is shared
//! by all occurrences of the other document's component, so an occurrence
//! inside it takes its last captured placement, where the paths that place
//! it then agree.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use mitcad_dump::{Dump, OccurrenceNode};
use mitcad_model::assembly::{Assembly, Occurrence, inverse, matrix_rows};
use mitcad_model::{
    BodyUid, ComponentCopy, ComponentUid, Document, FeatureDef, FeatureUid, Kernel, OccurrenceUid,
    Transform, ValueInput,
};
use serde_json::{Value, json};

use crate::captures::{INSIDE, NO_LONGER};
use crate::components::InsertedComponent;
use crate::report::{DesignReport, ItemReport, Outcome};
use crate::timeline_notes::partly;

/// Another document, imported on its own, to fill the components standing
/// for its components.
pub struct Referenced<'a, K: Kernel> {
    pub document: &'a Document<K>,
    /// Its occurrences by the GUIDs the file gives them (its import's
    /// [`crate::components::ComponentReport::occurrence_guids`], which this function also
    /// extends with those of the documents it filled in it).
    pub occurrence_guids: &'a HashMap<String, Vec<OccurrenceUid>>,
    /// Its occurrences by their object ids in its file (its import's
    /// [`crate::components::ComponentReport::occurrence_objects`]): the
    /// placements the design stores for paths inside it name them so
    /// ([`outer_placements`], mitcad#1892).
    pub occurrence_objects: &'a HashMap<u64, OccurrenceUid>,
    /// The name its component takes (made unique).
    pub name: String,
    /// Its bodies by the names its import gave the stored bodies they
    /// match (`BREP.<guid>.smbh#<record>`, [`crate::report::BodyReport::file`]),
    /// which the other design names bodies of it by
    /// (`_f3d.stored`).
    pub stored_bodies: &'a HashMap<String, BodyUid>,
    /// Its bodies by the body objects its file names them by
    /// ([`DesignReport::body_entities`]), which a design that derives them
    /// names (mitcad#324).
    pub entity_bodies: &'a BTreeMap<u64, BodyUid>,
    /// Its occurrences by their object ids in its file, with those of the
    /// documents it copies in turn (its import's
    /// [`crate::components::ComponentReport::object_guids`]): the paths a
    /// design stores through it name the levels deeper than its own
    /// occurrences so (mitcad#2528). None: only its own levels are
    /// resolved.
    pub object_guids: Option<Arc<ObjectGuids>>,
}

/// A component filled from another document.
#[derive(Debug, Clone, PartialEq)]
pub struct Linked {
    pub component: ComponentUid,
    /// The other document's URN.
    pub document: String,
    /// The component's name in this design.
    pub name: String,
    pub occurrences: usize,
}

/// What [`link_references`] did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinkOutcome {
    pub linked: Vec<Linked>,
    /// Components that could not be filled: the document's URN and why.
    pub failed: Vec<(String, String)>,
    /// Captured positions inside the filled components that placed their
    /// occurrences.
    pub positions: usize,
    /// Those left out, by why.
    pub positions_left_out: BTreeMap<String, usize>,
}

/// Fills the components standing for components of other documents
/// (`report.components.inserted`) from `sources` (by the documents' URNs),
/// then places the occurrences inside them where the design's captured
/// positions put them ([`Linker`]). Components of documents not in
/// `sources` stay empty.
pub fn link_references<K: Kernel>(
    doc: &mut Document<K>,
    report: &mut DesignReport,
    sources: &HashMap<String, Referenced<'_, K>>,
) -> LinkOutcome {
    let mut linker = Linker::default();
    split_variants(doc, report, sources);
    let mut documents: Vec<String> = Vec::new();
    for i in &report.components.inserted {
        if !documents.contains(&i.document) {
            documents.push(i.document.clone());
        }
    }
    for document in documents {
        if let Some(source) = sources.get(&document) {
            linker.fill(doc, report, &document, source);
        }
    }
    linker.separate(doc, report);
    linker.finish(doc, report)
}

/// Most components `Linker::separate` makes for one design.
const MAX_SEPARATIONS: usize = 200;

/// [`link_references`] one document at a time, so that the caller can drop
/// each document once it is copied.
#[derive(Debug, Default)]
pub struct Linker {
    /// The occurrences inside each filled component, by their GUIDs.
    inside: HashMap<ComponentUid, HashMap<String, Vec<OccurrenceUid>>>,
    out: LinkOutcome,
    /// Where the captured positions inside put occurrences ([`Linker::plan`]).
    plan: Option<Plan>,
    /// The captured positions whose positions inside came in at their
    /// point of the timeline ([`Linker::place_at`]): the features made and
    /// why others were left out, by timeline index.
    placed_at: BTreeMap<i64, (Vec<FeatureUid>, Vec<String>)>,
    /// Where the file places the design's own occurrences on the positions'
    /// paths right after each item of the timeline ([`Linker::set_outer`]).
    outer: Outer,
    /// What the copies may share ([`Linker::share_below`], mitcad#4905).
    sharing: Option<Sharing>,
    /// With `MITCAD_IMPORT_TRACE`, each feature the fills and the copies of
    /// them made, with the name of its document and the feature of the
    /// document it is ([`Linker::trace_evaluations`], mitcad#4979).
    origins: HashMap<FeatureUid, (String, FeatureUid)>,
    /// The occurrences the copies of the filled components made, each in
    /// place of one of the component it copies ([`Linker::original_path`],
    /// mitcad#5053): not the fills' own, which stand for the documents'.
    made: std::collections::BTreeSet<OccurrenceUid>,
    /// For the trace (mitcad#5174): the components the rule of the
    /// positions inside kept copied in the copies made, with their copies
    /// ([`Linker::follow_kept`]), and those it let the copies share, as
    /// every copy places the occurrences in them alike. Each kept one with
    /// why the copy that kept it did (mitcad#5174, second round: the trace
    /// tells the rules apart).
    kept: BTreeMap<ComponentUid, KeptBy>,
    alike: std::collections::BTreeSet<ComponentUid>,
}

/// Why a copy kept a component the positions inside or what the design
/// hides inside name ([`Linker::copy_also`]), for the trace
/// ([`Linker::trace_evaluations`], mitcad#5174).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum KeptBy {
    /// The captured positions place occurrences in it differently along
    /// its paths ([`crate::inside_plans::placed_apart`]).
    PlacedApart,
    /// The design hides occurrences in it.
    Hidden,
    /// A copy made for a reference's context needs it: a reference is in
    /// one of its occurrences and an earlier reference of the same item in
    /// another, though the positions place occurrences in it alike on every
    /// path ([`Linker::copy_also_for_contexts`], mitcad#5339: before, such a
    /// copy named every component the positions place alike, also those it
    /// does not copy).
    ForContext,
}

/// Writes one trace line with its newline in one write, as `recompute.rs`
/// does (mitcad#2673), so that a line another thread writes at the same
/// moment (the kernel's trace) does not land inside it (mitcad#5798). (A
/// log, as `eprintln!`: the translations' message scan passes its text by.)
macro_rules! stderr_line {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let mut text = format!($($arg)*);
        text.push('\n');
        let _ = std::io::stderr().lock().write_all(text.as_bytes());
    }};
}

impl KeptBy {
    /// Writes the rule in words into the trace (a trace text, not a
    /// message a person sees).
    fn trace_words(self) {
        match self {
            KeptBy::PlacedApart => {
                eprint!("the positions inside place occurrences in it differently along its paths");
            }
            KeptBy::Hidden => eprint!("the design hides occurrences in it"),
            KeptBy::ForContext => eprint!(
                "a copy for a reference's context needs it: a reference is in one occurrence of it and an earlier one of the same item in another"
            ),
        }
    }

    /// Why each component of `why.touched` is there.
    fn of(why: &CopyAlso, c: ComponentUid) -> KeptBy {
        if why.hidden.contains(&c) {
            KeptBy::Hidden
        } else {
            KeptBy::PlacedApart
        }
    }
}

/// Notes the occurrences `copy` made (those that are not their own copies:
/// the occurrences inside the components it shares are, mitcad#4905).
fn note_made(made: &mut std::collections::BTreeSet<OccurrenceUid>, copy: &ComponentCopy) {
    made.extend(
        copy.occurrences
            .iter()
            .filter(|(of, to)| of != to)
            .map(|(_, to)| *to),
    );
}

/// [`Linker::original_path`] of the occurrence paths `paths` to a
/// component, given the occurrences the copies made.
fn original_path(
    paths: Vec<Vec<OccurrenceUid>>,
    made: &std::collections::BTreeSet<OccurrenceUid>,
) -> Option<Vec<OccurrenceUid>> {
    if paths.len() < 2 {
        return None;
    }
    let mut originals = paths
        .into_iter()
        .filter(|path| !path.iter().any(|o| made.contains(o)));
    let first = originals.next()?;
    originals.next().is_none().then_some(first)
}

/// What the copies of a filled component may share (mitcad#4905): a
/// second arrangement of a document is filled from the component the first
/// was filled with, and the components made unique inside copies are
/// copied, keeping the components placed below them that nothing makes
/// differ ([`Document::make_unique_sharing`]); the components the design
/// treats one placement at a time are copied as before.
#[derive(Debug, Default)]
struct Sharing {
    /// What the design names without a context.
    named: Named,
    /// The components made for a second arrangement of a document
    /// ([`split_variants`]), each with the component it was made from.
    variants: HashMap<ComponentUid, ComponentUid>,
    /// What each filled component was filled with: each occurrence and
    /// feature of its document with its copy.
    fills: HashMap<ComponentUid, ComponentCopy>,
}

/// The entities of other documents that the design's items name without
/// the placement of the occurrence they are in (`_f3d.context`): the import
/// finds those in the first copy that has them, and the occurrence they are
/// in by the one path that leads to it that no copy made
/// ([`Linker::original_path`], mitcad#5053); the component of a body named
/// so is copied wherever a copy is made (mitcad#4905, mitcad#4979). Those
/// with a context are found in the occurrence it says (`focus.rs`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Named {
    /// Bodies, as `<document GUID>|<stored body>`
    /// ([`crate::components::ComponentReport::external_bodies`]).
    pub stored: std::collections::BTreeSet<String>,
    /// The documents (GUIDs, lower case) of the entities named otherwise
    /// (faces, edges): found among the bodies of every copy of the
    /// document and seen through the path to the original's
    /// ([`Linker::original_path`]), so their copies share as the others'
    /// do (mitcad#5053; before, nothing in them was shared).
    pub documents: std::collections::BTreeSet<String>,
    /// Of `stored`, the bodies some item also names with a context
    /// (mitcad#4979): every copy of them keeps a component of its own, as
    /// the links of those references may need the one path to it.
    pub with_context: std::collections::BTreeSet<String>,
}

impl Named {
    /// What the items of a design name without a context.
    pub fn of_items(items: &[mitcad_dump::TimelineItem]) -> Self {
        let mut named = Self::default();
        for item in items {
            if let Some(detail) = item
                .detail
                .as_ref()
                .and_then(|d| serde_json::to_value(d).ok())
            {
                named.collect(&detail);
            }
        }
        named
    }

    fn collect(&mut self, value: &Value) {
        match value {
            Value::Object(map) => {
                if let Some(f) = map.get("_f3d").and_then(Value::as_object)
                    && let Some(document) = f.get("document").and_then(Value::as_str)
                {
                    let document = document.to_lowercase();
                    let stored = f.get("stored").and_then(Value::as_str);
                    match (stored, f.get("context").is_none()) {
                        (Some(stored), true) => {
                            self.stored.insert(format!("{document}|{stored}"));
                        }
                        (None, true) => {
                            self.documents.insert(document);
                        }
                        (Some(stored), false) => {
                            self.with_context.insert(format!("{document}|{stored}"));
                        }
                        (None, false) => {}
                    }
                }
                for v in map.values() {
                    self.collect(v);
                }
            }
            Value::Array(list) => {
                for v in list {
                    self.collect(v);
                }
            }
            _ => {}
        }
    }
}

/// What the design's timeline does to the occurrences above the positions
/// inside the filled components ([`Linker::set_outer`]).
#[derive(Debug, Default, Clone)]
pub struct Outer {
    /// Where the file places the design's own occurrences in their parents
    /// right after each item of the timeline, by occurrence and timeline
    /// index.
    pub placements: HashMap<OccurrenceUid, BTreeMap<i64, Transform>>,
    /// The timeline indices of the design's joints (not its as-built
    /// joints, rigid groups or relationships).
    pub joints: std::collections::BTreeSet<i64>,
}

impl Linker {
    /// Where the file places the design's own occurrences above the
    /// positions inside right after each item of the timeline (in their
    /// parents), and where its joints are. The positions inside are read
    /// relative to those occurrences right after their captured position's
    /// item, as they come in at that point of the timeline
    /// ([`Linker::place_at`]), where the same captured position does not
    /// list them itself; and one comes in there only while the file leaves
    /// them where they are and no joint comes until the occurrence inside
    /// is placed again ([`Plan::not_at_point`]).
    pub fn set_outer(&mut self, outer: Outer) {
        self.outer = outer;
    }

    /// Lets the copies share what nothing makes differ (mitcad#4905): the
    /// components made for the second arrangements of documents
    /// (`variants`, [`split_variants`], each with the component it was
    /// made from) are filled from the component the first one was filled
    /// with, and [`Linker::separate`] and the contexts (`focus.rs`) copy
    /// only what must differ, except what the design names without a
    /// context (`named`). Without it every copy is a whole one.
    pub fn share_below(&mut self, named: Named, variants: &[(ComponentUid, ComponentUid)]) {
        self.sharing = Some(Sharing {
            named,
            variants: variants.iter().map(|(of, made)| (*made, *of)).collect(),
            fills: HashMap::new(),
        });
    }

    /// The components a copy made now must copy wherever they are below
    /// what it copies (mitcad#4905): those the design hides occurrences in
    /// and those its captured positions place occurrences in differently
    /// along different paths ([`touched`], mitcad#5174: one placed alike
    /// on every path is shared), and those holding the bodies it names
    /// without a context. The components filled from a document whose
    /// other entities it names without a context are no longer among them
    /// (mitcad#5053, [`Linker::original_path`]). None: the copy is a whole
    /// one (sharing is off, or the design names a body the import cannot
    /// tell the component of). `alias`: a component not filled yet, read
    /// as the one it will be filled from.
    pub(crate) fn copy_also<K: Kernel>(
        &mut self,
        doc: &Document<K>,
        report: &DesignReport,
        alias: Option<(ComponentUid, ComponentUid)>,
    ) -> Option<std::collections::BTreeSet<ComponentUid>> {
        let why = self.copy_also_why(doc, report, alias)?;
        for c in &why.touched {
            self.kept.entry(*c).or_insert(KeptBy::of(&why, *c));
        }
        self.alike.extend(why.alike.iter().copied());
        let mut also = why.touched;
        also.extend(why.named_bodies);
        Some(also)
    }

    /// [`Linker::copy_also`] for a copy made for the context of reference
    /// `reference` of the item at `index` (`find_contexts`), which is in the
    /// occurrences `hits` (shallowest first): the components the same rule
    /// as for the other copies names (mitcad#5339: a component the
    /// positions place occurrences in alike on every path is shared here
    /// too), and those of `hits`, which the reference needs copied.
    ///
    /// Such a copy is made once the positions are planned
    /// ([`Linker::plan`]), so the plan does not name the occurrences of what
    /// it copies: those stay where its last placements put them all
    /// through the timeline. A shared component keeps the original's
    /// occurrences, which the plan places at the positions' points: every
    /// path to it has the same plan, so the copy's path finds them where the
    /// file has them on that path, as it did before the copy was made, and
    /// at the end every path has them where a copy's own would be. Before
    /// mitcad#5339 the copy named every component the positions place
    /// occurrences in, and the trace counted them as kept for a context
    /// although a copy only copies what is below the occurrence it makes
    /// unique. A component of `hits` that the positions place alike is the
    /// one case where the reference itself needs the copy: the trace says
    /// which reference and which occurrence.
    pub(crate) fn copy_also_for_contexts<K: Kernel>(
        &mut self,
        doc: &Document<K>,
        report: &DesignReport,
        hits: &[crate::focus::Hit],
        reference: u64,
        index: i64,
    ) -> Option<std::collections::BTreeSet<ComponentUid>> {
        let why = self.copy_also_why(doc, report, None)?;
        for c in &why.touched {
            self.kept.entry(*c).or_insert(KeptBy::of(&why, *c));
        }
        self.alike.extend(why.alike.iter().copied());
        let mut also = why.touched;
        also.extend(why.named_bodies);
        let a = doc.assembly();
        for (c, path) in hits {
            if why.alike.contains(c) && !also.contains(c) {
                self.kept.entry(*c).or_insert(KeptBy::ForContext);
                if crate::tracing() {
                    eprintln!(
                        "import: {} keeps a component of its own for reference {reference} (item {index}): the reference is in {}, an earlier one of the item in another occurrence of it, though the positions inside place it alike",
                        a.name(*c),
                        path.last()
                            .map_or_else(String::new, |o| a.occurrence_name(*o))
                    );
                }
            }
            also.insert(*c);
        }
        Some(also)
    }

    /// Notes, for the trace, the copies `copy` made of the components the
    /// rule of the positions inside kept copied (mitcad#5174).
    fn follow_kept<K: Kernel>(&mut self, doc: &Document<K>, copy: &ComponentCopy) {
        let a = doc.assembly();
        let more: Vec<(ComponentUid, KeptBy)> = copy
            .occurrences
            .iter()
            .filter(|(of, to)| of != to)
            .filter_map(|(of, to)| {
                let of = a.occurrence(*of)?.component;
                let to = a.occurrence(*to)?.component;
                let by = *self.kept.get(&of)?;
                (of != to).then_some((to, by))
            })
            .collect();
        for (c, by) in more {
            self.kept.entry(c).or_insert(by);
        }
    }

    /// [`Linker::copy_also`] by the rule that names each component
    /// (mitcad#4979, also for the trace of the filling).
    fn copy_also_why<K: Kernel>(
        &self,
        doc: &Document<K>,
        report: &DesignReport,
        alias: Option<(ComponentUid, ComponentUid)>,
    ) -> Option<CopyAlso> {
        let named = &self.sharing.as_ref()?.named;
        let components = &report.components;
        let found = touched(doc, report, &self.inside, alias);
        // Of the components the positions place occurrences in, those
        // they place differently along different paths (mitcad#5174).
        let apart = if found.positioned.is_empty() {
            std::collections::BTreeSet::new()
        } else {
            crate::inside_plans::placed_apart(doc, report, &self.inside, &self.outer, alias)
        };
        let mut why = CopyAlso::default();
        for c in found.positioned {
            if apart.contains(&c) || found.hidden.contains(&c) {
                why.touched.insert(c);
            } else {
                why.alike.insert(c);
            }
        }
        why.touched.extend(found.hidden.iter().copied());
        why.hidden = found.hidden;
        let (owners, unmatched) = named_body_owners(named, &components.external_bodies, |body| {
            doc.body_component(body)
                .or_else(|| doc.feature(body.feature).map(|f| f.component))
        })?;
        why.named_bodies = owners;
        // (The documents whose other entities it names without a context
        // are shared like the rest, mitcad#5053: their lookups see what
        // they find through its original path, [`Linker::original_path`].
        // Before, everything filled from them was copied whole.)
        why.named_documents = named.documents.clone();
        why.named_documents.extend(unmatched);
        Some(why)
    }

    /// The one occurrence path to `component`, placed on several, that no
    /// copy of a filled component made (mitcad#5053): the path a lookup
    /// that finds an entity of another document without the occurrence it
    /// is in (`refs::bodies_for` without a focus, a reference named without
    /// a context) sees it through. The copies made since the fills
    /// ([`Linker::fill`] from another fill, [`Linker::separate`],
    /// `find_contexts`) share the components nothing makes differ: such a
    /// component is placed in each copy by an occurrence the copy made, and
    /// is the one a whole copy would have copied there. The path made of
    /// none of them is the one it had before it was shared, where a whole
    /// copy left it (the original's, whose bodies come first among the
    /// copies'). None when its paths are not several, or when none or
    /// several are free of the copies' occurrences (a component placed
    /// more than once in the file): then nothing tells them apart, as
    /// before.
    pub(crate) fn original_path(
        &self,
        assembly: &Assembly,
        component: ComponentUid,
    ) -> Option<Vec<OccurrenceUid>> {
        original_path(assembly.paths_to(component), &self.made)
    }

    /// Fills the components standing for components of the document
    /// `document` (its URN) with copies of `source`; a second arrangement
    /// ([`Linker::share_below`]) with a copy of the first one's component
    /// that shares what nothing makes differ (mitcad#4905).
    pub fn fill<K: Kernel>(
        &mut self,
        doc: &mut Document<K>,
        report: &mut DesignReport,
        document: &str,
        source: &Referenced<'_, K>,
    ) {
        for inserted in report.components.inserted.clone() {
            if inserted.document != document {
                continue;
            }
            if crate::abandoned() {
                break;
            }
            // A second arrangement: from the first one's copy.
            let from_first = self.sharing.as_ref().and_then(|s| {
                let of = *s.variants.get(&inserted.component)?;
                Some((of, s.fills.get(&of)?.clone()))
            });
            let from_first = from_first.and_then(|(of, first)| {
                let also = self.copy_also(doc, report, Some((inserted.component, of)))?;
                Some((of, first, also))
            });
            let began = crate::prefill::Began::now();
            let copy = match from_first {
                Some((of, first, also)) => doc
                    .fill_component_sharing(of, inserted.component, Some(&source.name), &also)
                    .map(|level| {
                        if crate::tracing() {
                            eprintln!(
                                "import: {} filled from the copy in {}: {} features copied, {} shared",
                                doc.assembly().name(inserted.component),
                                doc.assembly().name(of),
                                level.features.len(),
                                first.features.len().saturating_sub(level.features.len())
                            );
                        }
                        note_made(&mut self.made, &level);
                        self.follow_kept(doc, &level);
                        through(&first, &level)
                    }),
                None => {
                    doc.fill_component_copy(source.document, inserted.component, Some(&source.name))
                }
            };
            crate::tick();
            let components = &mut report.components;
            match copy {
                Ok(copies) => {
                    // What the copy's recompute evaluated, the longest
                    // first (mitcad#5920).
                    if crate::tracing() {
                        let e = crate::prefill::evaluated(doc, &began);
                        eprintln!(
                            "import: [{:.2}] the copy in {}: {} features evaluated, {:.2} s of evaluation{}; the longest of 0.5 s or more: [{}]",
                            crate::trace_clock(),
                            doc.assembly().name(inserted.component),
                            e.count,
                            e.seconds,
                            e.wall,
                            e.longest
                        );
                        // What it took of the document's own results
                        // instead (mitcad#6081; a second arrangement of
                        // those the first one's copy has, mitcad#5920),
                        // and what differed where it could not.
                        let apart: Vec<String> = copies
                            .results
                            .apart
                            .iter()
                            .map(|(uid, why)| {
                                let name = doc.feature(*uid).map_or("?", |f| f.name.as_str());
                                format!("{name}: {why}")
                            })
                            .collect();
                        eprintln!(
                            "import: [{:.2}] the copy in {}: {} results taken from its document; the first evaluated apart in each component: [{}]",
                            crate::trace_clock(),
                            doc.assembly().name(inserted.component),
                            copies.results.taken,
                            apart.join("; ")
                        );
                    }
                    // Its sketches and construction features shown or
                    // hidden as in the document's own import (mitcad#2449).
                    for (original, copy) in &copies.features {
                        let Some(shown) = source.document.feature_shown(*original) else {
                            continue;
                        };
                        report.light_bulbs.copied += 1;
                        if doc.feature_shown(*copy) != Some(shown) {
                            report.light_bulbs.copies_differ += 1;
                        }
                    }
                    let guids: HashMap<String, Vec<OccurrenceUid>> = source
                        .occurrence_guids
                        .iter()
                        .filter_map(|(g, list)| {
                            let copied: Vec<OccurrenceUid> = list
                                .iter()
                                .filter_map(|o| copies.occurrences.get(o).copied())
                                .collect();
                            (!copied.is_empty()).then(|| (g.clone(), copied))
                        })
                        .collect();
                    // Its stored bodies, as the copies' bodies (a body a
                    // second arrangement shares, once, mitcad#4905).
                    let add = |list: &mut Vec<BodyUid>, body: BodyUid| {
                        if !list.contains(&body) {
                            list.push(body);
                        }
                    };
                    if let Some(guid) = inserted.document_guid.as_deref() {
                        for (stored, body) in source.stored_bodies {
                            if let Some(feature) = copies.features.get(&body.feature) {
                                add(
                                    components
                                        .external_bodies
                                        .entry(format!("{}|{stored}", guid.to_lowercase()))
                                        .or_default(),
                                    BodyUid::new(*feature, body.index),
                                );
                            }
                        }
                        // By the body objects a derive names (mitcad#324).
                        for (object, body) in source.entity_bodies {
                            if let Some(feature) = copies.features.get(&body.feature) {
                                add(
                                    components
                                        .external_entities
                                        .entry(format!("{}|{object}", guid.to_lowercase()))
                                        .or_default(),
                                    BodyUid::new(*feature, body.index),
                                );
                            }
                        }
                    }
                    for (g, copied) in &guids {
                        let list = components.occurrence_guids.entry(g.clone()).or_default();
                        for o in copied {
                            if !list.contains(o) {
                                list.push(*o);
                            }
                        }
                    }
                    self.inside.insert(inserted.component, guids);
                    // (Which feature of the document each one is, for the
                    // trace of how often each is evaluated, mitcad#4979.)
                    if crate::tracing() {
                        for (of, made) in &copies.features {
                            self.origins.insert(*made, (source.name.clone(), *of));
                        }
                    }
                    if let Some(sharing) = self.sharing.as_mut() {
                        sharing.fills.insert(inserted.component, copies);
                    }
                    components.filled.push(inserted.component);
                    components.linked += inserted.occurrences;
                    self.out.linked.push(Linked {
                        component: inserted.component,
                        document: inserted.document.clone(),
                        name: doc.assembly().name(inserted.component),
                        occurrences: inserted.occurrences,
                    });
                }
                Err(e) => self
                    .out
                    .failed
                    .push((inserted.document.clone(), e.to_string())),
            }
        }
    }

    /// Makes the occurrences of a copy of a component inside a filled
    /// component ([`Document::make_unique`]) known by the GUIDs of the
    /// occurrences they copy.
    pub(crate) fn register_copy<K: Kernel>(
        &mut self,
        doc: &Document<K>,
        copy: &ComponentCopy,
        report: &mut DesignReport,
    ) {
        self.follow_kept(doc, copy);
        let name = |lists: &mut HashMap<String, Vec<OccurrenceUid>>| {
            for list in lists.values_mut() {
                let more: Vec<OccurrenceUid> = list
                    .iter()
                    .filter_map(|o| copy.occurrences.get(o).copied())
                    .collect();
                for o in more {
                    if !list.contains(&o) {
                        list.push(o);
                    }
                }
            }
        };
        for lists in self.inside.values_mut() {
            name(lists);
        }
        name(&mut report.components.occurrence_guids);
        // Its bodies matched to stored bodies of the document: the copy's.
        for bodies in report.components.external_bodies.values_mut() {
            let more: Vec<BodyUid> = bodies
                .iter()
                .filter_map(|b| Some(BodyUid::new(*copy.features.get(&b.feature)?, b.index)))
                .collect();
            bodies.extend(more);
        }
        for (of, made) in &copy.features {
            if let Some(origin) = self.origins.get(of).cloned() {
                self.origins.insert(*made, origin);
            }
        }
        note_made(&mut self.made, copy);
        report.components.copies += 1;
    }

    /// Says (`MITCAD_IMPORT_TRACE`) how often the design evaluates each
    /// feature of the documents it filled components with, once the
    /// copies are made (mitcad#4979): each document's features, how many
    /// of them are evaluated more than once (a copy of a copy that could
    /// not share them), each of those with its count and why its component
    /// is copied, and the components each rule of [`Linker::copy_also`]
    /// keeps copied.
    pub(crate) fn trace_evaluations<K: Kernel>(&self, doc: &Document<K>, report: &DesignReport) {
        if !crate::tracing() {
            return;
        }
        let a = doc.assembly();
        let mut why = self.copy_also_why(doc, report, None);
        // Why each one is kept: as the copy that kept it saw it, else as
        // the positions place it now (mitcad#5174, second round).
        let mut rules: BTreeMap<ComponentUid, KeptBy> = BTreeMap::new();
        for (c, by) in &self.kept {
            if a.exists(*c) {
                rules.insert(*c, *by);
            }
        }
        if let Some(why) = why.as_ref() {
            for c in &why.touched {
                rules.entry(*c).or_insert(KeptBy::of(why, *c));
            }
        }
        // The components the rule of the positions inside kept copied
        // when the copies were made, with their copies (mitcad#5174): now
        // that each copy has its own, they are placed on one path each.
        if let Some(why) = why.as_mut() {
            why.touched
                .extend(self.kept.keys().copied().filter(|c| a.exists(*c)));
        }
        match &why {
            Some(why) => {
                let names = |set: &std::collections::BTreeSet<ComponentUid>| {
                    set.iter().map(|c| a.name(*c)).collect::<Vec<_>>()
                };
                // Each line in one write (mitcad#5798): `eprintln!` writes
                // a line's pieces one by one, and a line the kernel writes
                // from another thread at that moment lands inside it.
                stderr_line!(
                    "import: copies keep a component of their own for the positions inside: {:?}",
                    names(&why.touched)
                );
                for by in [KeptBy::PlacedApart, KeptBy::Hidden, KeptBy::ForContext] {
                    let set: std::collections::BTreeSet<ComponentUid> = rules
                        .iter()
                        .filter(|(_, b)| **b == by)
                        .map(|(c, _)| *c)
                        .collect();
                    let set = names(&set);
                    // The rule's words as `KeptBy::trace_words` writes them.
                    match by {
                        KeptBy::PlacedApart => stderr_line!(
                            "import: copies keep a component of their own as the positions inside place occurrences in it differently along its paths: {set:?}"
                        ),
                        KeptBy::Hidden => stderr_line!(
                            "import: copies keep a component of their own as the design hides occurrences in it: {set:?}"
                        ),
                        KeptBy::ForContext => stderr_line!(
                            "import: copies keep a component of their own as a copy for a reference's context needs it: a reference is in one occurrence of it and an earlier one of the same item in another: {set:?}"
                        ),
                    }
                }
                let alike: std::collections::BTreeSet<ComponentUid> = self
                    .alike
                    .iter()
                    .copied()
                    .filter(|c| a.exists(*c) && !why.touched.contains(c))
                    .collect();
                stderr_line!(
                    "import: copies share the components every copy places the occurrences in alike (mitcad#5174): {:?}",
                    names(&alike)
                );
                stderr_line!(
                    "import: copies keep a component of their own for the bodies named without a context: {:?}",
                    names(&why.named_bodies)
                );
                for document in &why.named_documents {
                    stderr_line!(
                        "import: copies keep no component of their own for document {document}: its entities named without a context are seen through the original's path (mitcad#5053)"
                    );
                }
            }
            None => stderr_line!("import: every copy is a whole one (nothing shared)"),
        }
        let also = why
            .map(|w| {
                let mut also = w.touched;
                also.extend(w.named_bodies);
                also
            })
            .unwrap_or_default();
        // Each feature of each document with the design's features that
        // are it (only those still in the design).
        let mut by_document: BTreeMap<&str, BTreeMap<FeatureUid, Vec<FeatureUid>>> =
            BTreeMap::new();
        for (made, (document, of)) in &self.origins {
            if doc.feature(*made).is_some() {
                by_document
                    .entry(document.as_str())
                    .or_default()
                    .entry(*of)
                    .or_default()
                    .push(*made);
            }
        }
        for (document, features) in by_document {
            let again: Vec<_> = features.values().filter(|m| m.len() > 1).collect();
            eprintln!(
                "import: document {document}: {} features, {} of them evaluated more than once",
                features.len(),
                again.len()
            );
            for made in again {
                let mut made = made.clone();
                made.sort();
                let Some(first) = doc.feature(made[0]) else {
                    continue;
                };
                let component = first.component;
                eprint!(
                    "import:   {} ({}) in {}: evaluated {} times; its component is copied because ",
                    first.name,
                    first.def.type_name(),
                    a.name(component),
                    made.len(),
                );
                trace_blocker(doc, doc.sharing_blocker(component, &also), &rules);
            }
        }
    }

    /// Gives the occurrences inside the filled components that the design's
    /// captured positions place differently on different paths a copy of
    /// their component each. A component placed several times inside a
    /// copy (a bearing in an assembly) has one set of occurrences, so a
    /// design that arranges what is inside each occurrence of it
    /// differently needs a component of its own for each arrangement
    /// ([`Document::make_unique`]); the positions then name the
    /// occurrences of the copy. The copy shares the components below it
    /// that nothing makes differ ([`Linker::copy_also`]), those the
    /// positions place occurrences in alike along every path too
    /// (mitcad#5174). Returns how many it made.
    pub fn separate<K: Kernel>(
        &mut self,
        doc: &mut Document<K>,
        report: &mut DesignReport,
    ) -> usize {
        let mut made = 0;
        for _ in 0..MAX_SEPARATIONS {
            let Some(conflict) = plan_inside(doc, report, &self.inside, &self.outer, true).conflict
            else {
                break;
            };
            if crate::abandoned() {
                break;
            }
            // The first level where the two paths part inside the copy:
            // the occurrence of the later one gets a copy of its component.
            let parting = (conflict.outer..conflict.first.len().min(conflict.second.len()))
                .find(|k| conflict.first[*k] != conflict.second[*k]);
            let Some(occurrence) = parting.map(|k| conflict.second[k]) else {
                break;
            };
            // Only the levels that must differ (mitcad#4905).
            let copy = match self.copy_also(doc, report, None) {
                Some(also) => doc.make_unique_sharing(occurrence, &also),
                None => doc.make_unique(occurrence),
            };
            crate::tick();
            match copy {
                Ok((_, copy)) => {
                    if crate::tracing() {
                        eprintln!(
                            "import: {} made unique inside a copy: {} features copied, {} results taken",
                            doc.assembly().occurrence_name(occurrence),
                            copy.features.len(),
                            copy.results.taken
                        );
                    }
                    self.register_copy(doc, &copy, report);
                    made += 1;
                }
                Err(e) => {
                    if crate::tracing() {
                        eprintln!(
                            "import: {} could not get a component of its own: {e}",
                            doc.assembly().occurrence_name(occurrence)
                        );
                    }
                    break;
                }
            }
        }
        made
    }

    /// Works out where the design's captured positions put the occurrences
    /// inside the filled components (once the filled components' placements
    /// are where the file has them): the occurrences, each with its last
    /// placement in its parent and the timeline index of the position that
    /// gave it. The positions that cannot be placed are counted for
    /// [`Linker::finish`].
    pub fn plan<K: Kernel>(
        &mut self,
        doc: &Document<K>,
        report: &DesignReport,
    ) -> Vec<(i64, OccurrenceUid, Transform)> {
        let plan = plan_inside(doc, report, &self.inside, &self.outer, false);
        let placed = plan
            .items
            .iter()
            .flat_map(|(index, item)| {
                item.placed
                    .values()
                    .flatten()
                    .map(move |(o, t)| (*index, *o, *t))
            })
            .collect();
        self.plan = Some(plan);
        placed
    }

    /// Every placement the captured positions gave the occurrences inside
    /// the filled components ([`Linker::plan`] gives the last of each), in
    /// timeline order: the occurrence, its placement in its parent from
    /// the position on.
    pub fn trail(&self) -> Vec<(i64, OccurrenceUid, Transform)> {
        self.plan
            .as_ref()
            .map(|p| p.trail.clone())
            .unwrap_or_default()
    }

    /// Places the occurrences inside the filled components that the
    /// design's captured position at timeline index `index` places (not
    /// the grounded ones, [`move_grounded`], nor those two paths put in
    /// different places at the end): a `capture_position` feature in each
    /// component, named `name`, where the replay is (the replay of that
    /// captured position), also for the positions a later one replaces
    /// ([`Plan::trail`]), except those the file moves an occurrence above
    /// before they are placed again ([`Plan::not_at_point`]). The items
    /// after it are then replayed with the
    /// occurrences inside where the file has them there (mitcad#4025: a
    /// threaded rod inside a frame document stayed where that document's
    /// own captured positions put it, 20 mm from where the design's
    /// positions have it, so the rows making parts concentric with it did
    /// not hold). Returns the features made.
    pub fn place_at<K: Kernel>(
        &mut self,
        doc: &mut Document<K>,
        index: i64,
        name: Option<&str>,
    ) -> Vec<FeatureUid> {
        let Some(plan) = self.plan.as_mut() else {
            return Vec::new();
        };
        let mut placed: BTreeMap<ComponentUid, Vec<(OccurrenceUid, Transform)>> = BTreeMap::new();
        for (at, occurrence, local) in &plan.trail {
            if *at != index
                || plan.unplaced.contains(occurrence)
                || plan.not_at_point.contains(&(index, *occurrence))
            {
                continue;
            }
            let Some(o) = doc.assembly().occurrence(*occurrence) else {
                continue;
            };
            if o.grounded {
                continue;
            }
            let list = placed.entry(o.parent).or_default();
            list.retain(|(x, _)| x != occurrence);
            list.push((*occurrence, *local));
        }
        if placed.is_empty() {
            return Vec::new();
        }
        // The trail has every placement of this position, its last ones
        // too, which `finish` then need not place again.
        if let Some(positions) = plan.items.get_mut(&index) {
            for list in positions.placed.values_mut() {
                list.retain(|(o, _)| !placed.values().flatten().any(|(x, _)| x == o));
            }
            positions.placed.retain(|_, list| !list.is_empty());
        }
        let (added, left_out) = capture_inside(doc, &placed, name, &mut self.out);
        self.placed_at.insert(index, (added.clone(), left_out));
        added
    }

    /// What was linked so far, for a design kept before
    /// [`Linker::finish`] (mitcad#6827).
    pub(crate) fn outcome(&self) -> LinkOutcome {
        self.out.clone()
    }

    /// Places the occurrences inside the filled components where the
    /// design's captured positions put them: a `capture_position` feature
    /// in each component per captured position, at the end of the
    /// timeline for those [`Linker::place_at`] did not place at their
    /// point; the captured position's report entry and timeline note no
    /// longer say they were left out.
    pub fn finish<K: Kernel>(
        mut self,
        doc: &mut Document<K>,
        report: &mut DesignReport,
    ) -> LinkOutcome {
        if self.plan.is_none() {
            self.plan(doc, report);
        }
        if let Some(plan) = self.plan.take() {
            add_inside(doc, report, plan, &self.placed_at, &mut self.out);
        }
        report.components.placed_inside += self.out.positions;
        // What the design hides inside them (mitcad#2966).
        let (hidden, missing) = hide_inside(doc, report, &self.inside);
        report.components.hidden_inside_applied += hidden;
        report.components.hidden_inside_left_out += missing;
        self.out
    }
}

/// What became of the positions inside components of other documents of
/// one captured position.
#[derive(Debug, Default)]
struct ItemPositions {
    /// Their occurrences, by the component they are placed in, with their
    /// placements there.
    placed: BTreeMap<ComponentUid, Vec<(OccurrenceUid, Transform)>>,
    /// Grounded occurrences the paths the design stores through the copies
    /// place otherwise than the other document (positions at
    /// [`INSIDE_PLACEMENTS_INDEX`] only), with their placements in their
    /// parents: a `move_occurrence` feature after the timeline moves each
    /// there, as a `capture_position` cannot move a grounded occurrence
    /// (mitcad#2731).
    grounded: Vec<(OccurrenceUid, Transform)>,
    /// Why others are left out.
    left_out: Vec<String>,
    /// How many of its positions a later one replaces (a later captured
    /// position, or the design's own placements at its end, places the
    /// same occurrence again): the replay honours them for the items
    /// between ([`Plan::trail`]), and the occurrence ends where the last
    /// one puts it, so they are told, not left out (mitcad#3003).
    replaced: usize,
    /// How many of its positions put a grounded level where it is
    /// ([`GROUNDED_IN_PLACE`]), and where the design's paths put it at the
    /// end ([`GROUNDED_AT_END`]): told, not left out (mitcad#3057).
    grounded_in_place: usize,
    grounded_at_end: usize,
    /// How many of its positions name, at some level, an occurrence that
    /// none of the other document's occurrences goes by ([`NOT_IN_DOCUMENT`]):
    /// the file's own position places nothing either, so they are told, not
    /// left out (mitcad#3120).
    gone: usize,
}

/// Two paths to one occurrence of a copy that the same captured position
/// places differently: the occurrences they lead through differ where a
/// component is placed more than once inside the copy.
#[derive(Debug, Clone, PartialEq)]
struct Conflict {
    first: Vec<OccurrenceUid>,
    second: Vec<OccurrenceUid>,
    /// How many of their first occurrences are the design's own (outside
    /// the copy).
    outer: usize,
}

/// Where the captured positions inside filled components put the
/// occurrences ([`Linker::plan`]), by captured position.
#[derive(Debug, Default)]
struct Plan {
    items: BTreeMap<i64, ItemPositions>,
    /// The first conflict, when the plan stopped at it.
    conflict: Option<Conflict>,
    /// Every placement the positions gave an occurrence, in timeline order
    /// (the occurrence's placement then, for the items between).
    trail: Vec<(i64, OccurrenceUid, Transform)>,
    /// The occurrences two paths put in different places at the end, left
    /// where they are.
    unplaced: std::collections::BTreeSet<OccurrenceUid>,
    /// The placements of the trail, by timeline index and occurrence, that
    /// a joint of the design comes after, or the file moves an occurrence
    /// above, before the occurrence inside is placed again: in the file a
    /// joint leaves the occurrences inside a component of another document
    /// where that document has them, and the file tells nothing of where
    /// the occurrence inside is once one above it moves; so
    /// [`Linker::place_at`] leaves them, and the occurrence inside is where
    /// its last placement puts it all through the timeline (mitcad#4025: a
    /// captured position moved a circuit board inside a driver document,
    /// and the joint right after it, which turns the driver by 90°, holds
    /// in the file only with the board where the driver document has it;
    /// another moved a cage inside a wheel's side assembly 1 mm, and a
    /// joint three items later holds in the file only with the cage where
    /// the side assembly has it; the design's paths have both there at the
    /// end. Its relationships keep them: rows of a frame assembly hold with
    /// a threaded rod inside the frame document where the captured
    /// positions before them put it).
    not_at_point: std::collections::BTreeSet<(i64, OccurrenceUid)>,
}

/// The captured positions inside filled components (see the module
/// documentation): where they put the occurrences. With `stop`, at the
/// first conflict (two paths to one occurrence place it differently at the
/// same point of the timeline), which [`Plan::conflict`] gives; else the
/// occurrences with a conflict are left where they are.
fn plan_inside<K: Kernel>(
    doc: &Document<K>,
    report: &DesignReport,
    inside: &HashMap<ComponentUid, HashMap<String, Vec<OccurrenceUid>>>,
    outer: &Outer,
    stop: bool,
) -> Plan {
    if report.components.positions_inside.is_empty() {
        return Plan::default();
    }
    let mut items: BTreeMap<i64, ItemPositions> = BTreeMap::new();
    // Each occurrence's placement in its parent, by the positions in
    // timeline order: the last one, unless two paths disagree; the path
    // that gave it.
    type Placed = (i64, Option<Transform>, Vec<OccurrenceUid>);
    let mut placed: BTreeMap<OccurrenceUid, Placed> = BTreeMap::new();
    // The same placements for the levels above, as the positions put them
    // so far (a position names the levels it moves and the levels it does
    // not, whose placements it leaves).
    let mut planned: HashMap<OccurrenceUid, Transform> = HashMap::new();
    let mut trail: Vec<(i64, OccurrenceUid, Transform)> = Vec::new();
    // The design's own occurrences above each placement of the trail.
    let mut trail_above: Vec<Vec<OccurrenceUid>> = Vec::new();
    // The positions of grounded levels of the timeline's captured
    // positions: by timeline index, the level and its placement in its
    // parent.
    let mut grounded_positions: Vec<(i64, OccurrenceUid, Transform)> = Vec::new();
    let mut positions: Vec<_> = report.components.positions_inside.iter().collect();
    positions.sort_by_key(|p| (p.index, p.inner.len()));
    for p in positions {
        if crate::abandoned() {
            break;
        }
        crate::tick();
        let a = doc.assembly();
        let item = items.entry(p.index).or_default();
        let mut skip = |why: &str| item.left_out.push(why.to_owned());
        let Some(start) = p
            .outer
            .last()
            .and_then(|o| a.occurrence(*o))
            .map(|o| o.component)
        else {
            skip("a position of an occurrence not in the occurrence tree");
            continue;
        };
        let Some(guids) = inside.get(&start) else {
            skip("a position inside a component of a document not found");
            continue;
        };
        let mut path = p.outer.clone();
        let mut component = start;
        // A level no occurrence of the other document goes by at all.
        let mut gone = false;
        for g in &p.inner {
            match inside_occurrence(a, guids, g, component) {
                Some(o) => {
                    path.push(o.uid);
                    component = o.component;
                }
                None => {
                    let known = guids.get(&g.to_lowercase()).map(Vec::len);
                    gone = known.is_none();
                    if crate::tracing() {
                        eprintln!(
                            "import: a position inside {}: {g} is not an occurrence placed in {} ({} known with that GUID); at level {} of {:?}",
                            a.name(start),
                            a.name(component),
                            known.unwrap_or(0),
                            path.len() - p.outer.len(),
                            p.inner
                        );
                    }
                    path.clear();
                    break;
                }
            }
        }
        if path.len() <= p.outer.len() {
            if gone {
                // No occurrence of the other document's file goes by that
                // GUID (a position captured of an earlier content of the
                // document): the file's own position places nothing either
                // (mitcad#3120).
                item.gone += 1;
            } else {
                skip("a position of an occurrence the other document does not have");
            }
            continue;
        }
        let (&last, parents) = path.split_last().expect("a path");
        // A grounded level takes where the design's paths through the copy
        // leave it at the end (mitcad#2731: the side parts of a wheel
        // assembly, grounded in their own document, a wheel's hub and a
        // planetary gear's sun gear stayed where their documents have them,
        // 2.8 to 19 mm from where the file places them), moved there after
        // the timeline ([`move_grounded`]), so that the copied document's
        // joints on it are solved where its document has it: placed before
        // the replay, a wheel's hub took the wheel's bearings along by the
        // wheel's own as-built joints (mitcad#2597), and with those joints
        // left out the wheel's second bearing stayed 103 mm off and the
        // assembly's joint on it moved the whole wheel (mitcad#2731's first
        // round). A captured position of the timeline does not move it.
        let grounded = a.occurrence(last).is_some_and(|o| o.grounded);
        // Where the occurrences above it are: the design's own ones where
        // the same captured position lists them (mitcad#3057: the levels
        // inside are placed relative to them as it has them), else where
        // the file places them right after the captured position's item
        // (mitcad#4025: the positions inside come in at that point, and a
        // board inside a driver document read relative to where its
        // document's occurrence is at the end, turned by 90° from where
        // it is there, came in 215 mm off the joint after it), else as
        // the positions before put them, else at the end of the timeline.
        let (from, own) = match p.above.filter(|_| p.index != INSIDE_PLACEMENTS_INDEX) {
            Some(above) => (above, p.outer.len()),
            None => (Transform::IDENTITY, 0),
        };
        let timeline = p.index != INSIDE_PLACEMENTS_INDEX;
        let parent = parents
            .iter()
            .enumerate()
            .skip(own)
            .fold(from, |t, (level, o)| {
                t.after(
                    &planned
                        .get(o)
                        .copied()
                        .or_else(|| {
                            (timeline && level < p.outer.len())
                                .then(|| {
                                    outer
                                        .placements
                                        .get(o)
                                        .and_then(|s| s.get(&p.index))
                                        .copied()
                                })
                                .flatten()
                        })
                        .or_else(|| doc.placement(*o))
                        .unwrap_or(Transform::IDENTITY),
                )
            });
        let local = inverse(&parent).after(&p.placement);
        if grounded && p.index != INSIDE_PLACEMENTS_INDEX {
            // Whether it moves the level is told once the design's paths'
            // placements at the end are known (below).
            if crate::tracing() {
                eprintln!(
                    "import: a captured position at {} puts grounded {} at {:?} in its parent (rows {:?}); stored {:?}; path {:?}",
                    p.index,
                    a.occurrence_name(last),
                    local.translation,
                    local.linear,
                    a.occurrence(last).map(|o| o.transform.translation),
                    path.iter()
                        .map(|o| a.occurrence_name(*o))
                        .collect::<Vec<_>>(),
                );
            }
            grounded_positions.push((p.index, last, local));
            continue;
        }
        if crate::tracing() && p.index == INSIDE_PLACEMENTS_INDEX {
            eprintln!(
                "import: a position inside puts {}{} at {:?} in its parent (path {:?})",
                a.occurrence_name(last),
                if grounded { " (grounded)" } else { "" },
                local.translation,
                path.iter()
                    .map(|o| a.occurrence_name(*o))
                    .collect::<Vec<_>>()
            );
        }
        // A shared component: another path that puts the occurrence
        // elsewhere at the same point of the timeline leaves it where it is.
        match placed.get_mut(&last) {
            Some((index, at, first)) if *index == p.index => {
                if at.is_some_and(|t| !same(&t, &local)) {
                    if crate::tracing() {
                        eprintln!(
                            "import: positions of {} put it in different places: {:?} and {:?}; path {:?} and {:?}",
                            a.occurrence_name(last),
                            at.map(|t| t.translation),
                            local.translation,
                            first
                                .iter()
                                .map(|o| a.occurrence_name(*o))
                                .collect::<Vec<_>>(),
                            path.iter()
                                .map(|o| a.occurrence_name(*o))
                                .collect::<Vec<_>>(),
                        );
                    }
                    if stop {
                        return Plan {
                            items,
                            trail,
                            unplaced: Default::default(),
                            not_at_point: Default::default(),
                            conflict: Some(Conflict {
                                first: first.clone(),
                                second: path,
                                outer: p.outer.len(),
                            }),
                        };
                    }
                    *at = None;
                }
            }
            Some(entry) => {
                // An earlier captured position's, which this one replaces
                // (mitcad#3003).
                let earlier = entry.0;
                *entry = (p.index, Some(local), path.clone());
                items.entry(earlier).or_default().replaced += 1;
                planned.insert(last, local);
                // (A grounded one is there all along: its stored transform.)
                if !grounded {
                    trail.push((p.index, last, local));
                    trail_above.push(p.outer.clone());
                }
            }
            None => {
                placed.insert(last, (p.index, Some(local), path.clone()));
                planned.insert(last, local);
                if !grounded {
                    trail.push((p.index, last, local));
                    trail_above.push(p.outer.clone());
                }
            }
        }
    }
    // A captured position of the timeline does not move a grounded level
    // (above). One that puts it where it is, or where the design's paths
    // put it at the end (where `move_grounded` moves it after the
    // timeline), places nothing more than Mitcad does: told, not left out
    // (mitcad#3057: the reported assembly package's top design has 10
    // captured positions whose only positions left put a wheel's hub,
    // grounded in its own document, where the paths through the wheel
    // place it at the end, 19.57 mm from where the wheel has it; they were
    // skipped as failures).
    for (index, level, local) in grounded_positions {
        let Some(o) = doc.assembly().occurrence(level) else {
            continue;
        };
        // Where it is: where the copied document leaves it (in the package,
        // the wheel document's own Move after its timeline puts its hub
        // where the top design's positions do, mitcad#2731).
        let is = doc.placement(level).unwrap_or(o.transform);
        // Where it ends: where the paths' position puts it (None where
        // two paths disagree), else where it is.
        let end = match placed
            .get(&level)
            .filter(|(at, _, _)| *at == INSIDE_PLACEMENTS_INDEX)
        {
            Some((_, at, _)) => *at,
            None => Some(is),
        };
        let item = items.entry(index).or_default();
        match end {
            Some(end) if same_within(&end, &local) => {
                if same_within(&end, &is) {
                    item.grounded_in_place += 1;
                } else {
                    item.grounded_at_end += 1;
                }
            }
            _ => {
                if crate::tracing() {
                    eprintln!(
                        "import: a captured position at {index} puts grounded {} at {:?}, where it neither is ({:?}) nor ends ({:?})",
                        doc.assembly().occurrence_name(level),
                        local.translation,
                        is.translation,
                        end.map(|t| t.translation)
                    );
                }
                item.left_out
                    .push("a position of a grounded occurrence".to_owned());
            }
        }
    }
    let mut unplaced = std::collections::BTreeSet::new();
    for (occurrence, (index, at, _)) in placed {
        let item = items.entry(index).or_default();
        let Some(at) = at else {
            unplaced.insert(occurrence);
            item.left_out.push(
                "occurrences of the other document's component put it in different places"
                    .to_owned(),
            );
            continue;
        };
        let Some(o) = doc.assembly().occurrence(occurrence) else {
            continue;
        };
        if o.grounded {
            item.grounded.push((occurrence, at));
            continue;
        }
        let parent = o.parent;
        item.placed
            .entry(parent)
            .or_default()
            .push((occurrence, at));
    }
    // The placements of the trail that a joint comes after, or the file
    // moves an occurrence above, before the occurrence inside is placed
    // again (by a later captured position, or by the design's paths at the
    // end).
    let mut not_at_point = std::collections::BTreeSet::new();
    for (k, ((index, occurrence, _), above)) in trail.iter().zip(&trail_above).enumerate() {
        if *index == INSIDE_PLACEMENTS_INDEX {
            continue;
        }
        let next = trail[k + 1..]
            .iter()
            .find(|(_, o, _)| o == occurrence)
            .map_or(INSIDE_PLACEMENTS_INDEX, |(at, _, _)| *at)
            .max(index + 1);
        let joint = outer.joints.range(index + 1..next).next().copied();
        let moved = above.iter().any(|o| {
            let Some(steps) = outer.placements.get(o) else {
                return false;
            };
            let Some(there) = steps.get(index) else {
                return false;
            };
            steps
                .range(index + 1..next)
                .any(|(_, t)| !same_within(t, there))
        });
        if joint.is_some() || moved {
            if crate::tracing() {
                eprintln!(
                    "import: the position at {index} of {} inside is not placed at its point: before it is placed again (at {next}), {}",
                    doc.assembly().occurrence_name(*occurrence),
                    match joint {
                        Some(at) => format!("a joint at {at} comes"),
                        None => "the file moves an occurrence above it".to_owned(),
                    }
                );
            }
            not_at_point.insert((*index, *occurrence));
        }
    }
    Plan {
        items,
        conflict: None,
        trail,
        unplaced,
        not_at_point,
    }
}

/// The `capture_position` features of the positions [`plan_inside`] placed,
/// and the captured positions' report entries.
/// A `capture_position` feature per component for the positions inside
/// filled components of one captured position (named `name`), where the
/// timeline's marker is: the features made, and why each position not
/// placed was left out. All of them in one step with one recompute
/// (mitcad#5920: a captured position of the ten-document design has up to 27
/// such components, and a step each took 4 s of its item). One that is
/// refused is left out with why and the others still go in together
/// (mitcad#6475: they went in a step each then, and a captured position of
/// a reported package's linked design took 30 s and 1.2 GiB); only where the
/// step as a whole is refused is each tried in a step of its own.
pub(crate) fn capture_inside<K: Kernel>(
    doc: &mut Document<K>,
    placed: &BTreeMap<ComponentUid, Vec<(OccurrenceUid, Transform)>>,
    name: Option<&str>,
    out: &mut LinkOutcome,
) -> (Vec<FeatureUid>, Vec<String>) {
    let defs: Vec<(ComponentUid, usize, Result<FeatureDef<ValueInput>, String>)> = placed
        .iter()
        .map(|(component, list)| {
            let def = json!({"type": "capture_position", "positions": list
                .iter()
                .map(|(o, t)| json!({"occurrence": o.to_string(), "transform": matrix_rows(t)}))
                .collect::<Vec<_>>()});
            let def = serde_json::from_value(def).map_err(|e| e.to_string());
            (*component, list.len(), def)
        })
        .collect();
    // Why each component's positions are refused, by its place in `defs`.
    let mut refused: BTreeMap<usize, String> = defs
        .iter()
        .enumerate()
        .filter_map(|(k, (_, _, def))| Some((k, def.as_ref().err()?.clone())))
        .collect();
    let label = format!("Add {}", name.unwrap_or("Position"));
    while defs.len() > refused.len() + 1 {
        // (Refused while the features go in, before anything is evaluated:
        // the next round costs no recompute.)
        let mut failed: Option<(usize, String)> = None;
        let together = doc.add_features_with(&label, |batch| {
            let mut added = Vec::with_capacity(defs.len());
            for (k, (component, _, def)) in defs.iter().enumerate() {
                let Ok(def) = def else { continue };
                if refused.contains_key(&k) {
                    continue;
                }
                match batch.add(def, name, *component) {
                    Ok(feature) => added.push(feature.uid),
                    Err(e) => {
                        failed = Some((k, e.to_string()));
                        return Err(e);
                    }
                }
            }
            Ok(added)
        });
        match (together, failed) {
            (Ok(added), _) => {
                let mut left_out = Vec::new();
                for (k, (_, count, _)) in defs.iter().enumerate() {
                    match refused.get(&k) {
                        Some(e) => left_out.extend(std::iter::repeat_n(e.clone(), *count)),
                        None => out.positions += count,
                    }
                }
                if !refused.is_empty() && crate::tracing() {
                    eprintln!(
                        "import: the positions in {} components placed in one step, those in {} \
                         refused",
                        added.len(),
                        refused.len()
                    );
                }
                return (added, left_out);
            }
            (Err(_), Some((k, e))) => {
                refused.insert(k, e);
            }
            // (Not one component's: the step as a whole.)
            (Err(_), None) => break,
        }
    }
    let mut added = Vec::new();
    let mut left_out = Vec::new();
    for (k, (component, count, def)) in defs.into_iter().enumerate() {
        if let Some(e) = refused.remove(&k) {
            left_out.extend(std::iter::repeat_n(e, count));
            continue;
        }
        let result = def.and_then(|def| {
            doc.add_feature_to(&def, name, Some(component))
                .or_else(|_| doc.add_feature_to(&def, None, Some(component)))
                .map_err(|e| e.to_string())
        });
        match result {
            Ok(feature) => {
                out.positions += count;
                added.push(feature.uid);
            }
            Err(e) => left_out.extend(std::iter::repeat_n(e, count)),
        }
    }
    (added, left_out)
}

fn add_inside<K: Kernel>(
    doc: &mut Document<K>,
    report: &mut DesignReport,
    plan: Plan,
    placed_at: &BTreeMap<i64, (Vec<FeatureUid>, Vec<String>)>,
    out: &mut LinkOutcome,
) {
    for (index, positions) in plan.items {
        let at = report.items.iter().position(|i| i.index == index);
        let name = at.map(|i| report.items[i].name.clone());
        let mut left_out = positions.left_out;
        // Those placed at the captured position's point of the timeline
        // ([`Linker::place_at`]), then the rest here, at its end.
        let (mut added, earlier) = placed_at.get(&index).cloned().unwrap_or_default();
        left_out.extend(earlier);
        let (more, not_placed) = capture_inside(doc, &positions.placed, name.as_deref(), out);
        added.extend(more);
        left_out.extend(not_placed);
        // The grounded levels, each moved by a feature of its own.
        let (moved, not_placed) = move_grounded(doc, &positions.grounded, name.as_deref());
        out.positions += positions.grounded.len() - not_placed.len();
        added.extend(moved);
        left_out.extend(not_placed);
        for why in &left_out {
            *out.positions_left_out.entry(why.clone()).or_default() += 1;
        }
        if let Some(at) = at {
            renote(
                doc,
                &mut report.items[at],
                &added,
                &left_out,
                &[
                    (positions.replaced, REPLACED),
                    (positions.grounded_in_place, GROUNDED_IN_PLACE),
                    (positions.grounded_at_end, GROUNDED_AT_END),
                    (positions.gone, NOT_IN_DOCUMENT),
                ],
            );
        }
    }
}

/// Moves grounded occurrences inside the filled components to the given
/// placements in their parents after the timeline (mitcad#2731): a
/// `move_occurrence` feature each, in the occurrence's parent, by the
/// motion from where the timeline leaves it (a Move that lists a grounded
/// occurrence moves it and keeps it grounded, mitcad#1196; a captured
/// position cannot). The joints of the copied documents come before it in
/// the timeline, so they are solved where their documents have the level,
/// and the levels joined to it stay where the design puts them. One already
/// there gets none. Returns the features made, and why for each one that
/// could not be moved.
fn move_grounded<K: Kernel>(
    doc: &mut Document<K>,
    list: &[(OccurrenceUid, Transform)],
    name: Option<&str>,
) -> (Vec<FeatureUid>, Vec<String>) {
    let mut added = Vec::new();
    let mut left_out = Vec::new();
    for (occurrence, at) in list {
        let Some(o) = doc.assembly().occurrence(*occurrence) else {
            continue;
        };
        let parent = o.parent;
        let current = doc.placement(*occurrence).unwrap_or(o.transform);
        if same(&current, at) {
            continue;
        }
        let by = at.after(&inverse(&current));
        let def = json!({"type": "move_occurrence", "occurrences": [occurrence.to_string()],
            "transform": {"type": "free", "matrix": matrix_rows(&by)}});
        let result = serde_json::from_value::<FeatureDef<ValueInput>>(def)
            .map_err(|e| e.to_string())
            .and_then(|def| {
                doc.add_feature_to(&def, name, Some(parent))
                    .or_else(|_| doc.add_feature_to(&def, None, Some(parent)))
                    .map_err(|e| e.to_string())
            });
        match result {
            Ok(feature) => added.push(feature.uid),
            Err(e) => {
                if crate::tracing() {
                    eprintln!(
                        "import: {} could not be moved where the paths inside put it: {e}",
                        doc.assembly().occurrence_name(*occurrence)
                    );
                }
                left_out.push(
                    "a grounded occurrence that could not be moved where the design's paths place it"
                        .to_owned(),
                );
            }
        }
    }
    (added, left_out)
}

/// A captured position's report entry once the positions inside
/// components of other documents came in (`added`, its new features) or
/// not (`left_out`), and how many of them place nothing more than Mitcad
/// does (`told`: each count with its note, [`REPLACED`] and the grounded
/// levels'): its note and outcome, and its features' timeline notes.
fn renote<K: Kernel>(
    doc: &mut Document<K>,
    item: &mut ItemReport,
    added: &[FeatureUid],
    left_out: &[String],
    counted: &[(usize, &str)],
) {
    // The note's reasons, without those of the positions inside; the
    // positions of occurrences the design no longer has are told, not
    // left out (mitcad#3003).
    let note = item.note.clone().unwrap_or_default();
    let mut reasons: Vec<String> = Vec::new();
    let mut told: Vec<String> = Vec::new();
    for part in note.split("; ") {
        let part = part.strip_prefix("left out: ").unwrap_or(part);
        if part.ends_with(NO_LONGER) {
            told.push(part.to_owned());
        } else if !part.is_empty() && !part.ends_with(INSIDE) {
            reasons.push(part.to_owned());
        }
    }
    reasons.extend(left_out.iter().cloned());
    // Positions a later one replaces: the occurrences end where the file
    // leaves them (mitcad#3003); positions of grounded levels where they
    // are or end anyway (mitcad#3057).
    for &(count, what) in counted {
        match count {
            0 => {}
            1 => told.push(what.to_owned()),
            n => told.push(format!("{n} × {what}")),
        }
    }
    item.features
        .extend(added.iter().map(|uid| uid.to_string()));
    if item.features.is_empty() {
        item.note = if reasons.is_empty() {
            // Nothing of its own left to place: the file's positions place
            // nothing more than what Mitcad has (said so, as an item the
            // file leaves without geometry, not as one that failed).
            (!told.is_empty()).then(|| format!("no geometry: {}", told.join("; ")))
        } else {
            Some(
                reasons
                    .iter()
                    .chain(&told)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; "),
            )
        };
        return;
    }
    item.outcome = if reasons.is_empty() {
        Outcome::Parametric
    } else {
        Outcome::Partial
    };
    let parts: Vec<String> = (!reasons.is_empty())
        .then(|| format!("left out: {}", reasons.join("; ")))
        .into_iter()
        .chain(told)
        .collect();
    item.note = (!parts.is_empty()).then(|| parts.join("; "));
    let timeline = match item.outcome {
        Outcome::Partial => partly(item.note.as_deref()),
        _ => String::new(),
    };
    let notes: Vec<(FeatureUid, String)> = item
        .features
        .iter()
        .filter_map(|f| f.parse().ok())
        .map(|uid| (uid, timeline.clone()))
        .collect();
    let _ = doc.set_import_notes(&notes);
}

/// Ends a line of the trace with why a copy copies a component
/// ([`Linker::trace_evaluations`], mitcad#4979).
fn trace_blocker<K: Kernel>(
    doc: &Document<K>,
    blocker: Option<mitcad_model::SharingBlocker>,
    rules: &BTreeMap<ComponentUid, KeptBy>,
) {
    use mitcad_model::SharingBlocker as B;
    let a = doc.assembly();
    let feature = |uid: FeatureUid| {
        doc.feature(uid)
            .map_or_else(|| uid.to_string(), |f| f.name.clone())
    };
    match blocker {
        None => eprintln!("it is the level a copy makes or places one that must differ"),
        // Which rule of copy_also (mitcad#5174, second round): one of the
        // positions inside or what is hidden, else the bodies named
        // without a context.
        Some(B::Named(c)) => {
            eprint!("{} must differ (a rule of copy_also: ", a.name(c));
            match rules.get(&c) {
                Some(by) => by.trace_words(),
                None => eprint!("it holds a body named without a context"),
            }
            eprintln!(")");
        }
        Some(B::Missing(c)) => eprintln!("{c} is not in the design"),
        Some(B::Linked(c)) => eprintln!("{} is linked", a.name(c)),
        Some(B::MadeByFeature(c)) => eprintln!("{} is made by a feature", a.name(c)),
        Some(B::GivenBodies(c)) => eprintln!("{} is given bodies by a feature", a.name(c)),
        Some(B::ReadsAround(c, f)) => eprintln!(
            "{} in {} reads the assembly around it, has no result or is after the marker",
            feature(f),
            a.name(c)
        ),
        Some(B::Reads(c, f, x)) => {
            eprintln!("{} in {} reads {}", feature(f), a.name(c), a.name(x));
        }
    }
}

/// The components a copy made now must copy wherever they are below what
/// it copies ([`Linker::copy_also`]), by the rule that names them
/// (mitcad#4979).
#[derive(Debug, Default)]
struct CopyAlso {
    /// Those the design hides occurrences in, and those its captured
    /// positions place occurrences in differently along different paths
    /// ([`touched`], [`crate::inside_plans::placed_apart`], mitcad#5174).
    touched: std::collections::BTreeSet<ComponentUid>,
    /// Of `touched`, those the design hides occurrences in (for the trace,
    /// [`KeptBy`]).
    hidden: std::collections::BTreeSet<ComponentUid>,
    /// Those its captured positions place occurrences in alike on every
    /// path: not named, a copy shares them (mitcad#5174; before, they were
    /// named as the others).
    alike: std::collections::BTreeSet<ComponentUid>,
    /// Those holding the bodies it names without a context
    /// ([`named_body_owners`]).
    named_bodies: std::collections::BTreeSet<ComponentUid>,
    /// The documents (GUIDs) whose other entities it names without a
    /// context, and those of the bodies no copy has matched yet: none of
    /// their components is named for them (mitcad#5053), the lookups see
    /// what they find there through [`Linker::original_path`]. Before,
    /// everything filled from them was copied whole. For the trace.
    named_documents: std::collections::BTreeSet<String>,
}

/// The components holding the bodies the design names without a context
/// (`named.stored`) that must keep the one path that leads to them, with
/// the documents of the names no copy has matched yet (found by the
/// lookups among the copies of their document, [`Linker::original_path`],
/// mitcad#5053); None when the component of such a body is not known. `found` lists the bodies matched to each stored body, one per
/// copy of its document, first the first copy's; `owner` gives a body's
/// component.
///
/// A reference without a context is found on the first of them
/// ([`crate::Importer::external_body`]), seen through the one path to its
/// component: only that component must be copied wherever a copy is made
/// (mitcad#4979). The other copies' ones are found only by references with
/// a context, through the occurrence the context says; where an item names
/// the same body with a context too (`named.with_context`), every copy's
/// is kept, as before (mitcad#4905).
fn named_body_owners(
    named: &Named,
    found: &HashMap<String, Vec<BodyUid>>,
    owner: impl Fn(BodyUid) -> Option<ComponentUid>,
) -> Option<(
    std::collections::BTreeSet<ComponentUid>,
    std::collections::BTreeSet<String>,
)> {
    let mut owners = std::collections::BTreeSet::new();
    let mut unmatched = std::collections::BTreeSet::new();
    for key in &named.stored {
        match found.get(key) {
            Some(bodies) => {
                let used = if named.with_context.contains(key) {
                    &bodies[..]
                } else {
                    &bodies[..bodies.len().min(1)]
                };
                for body in used {
                    owners.insert(owner(*body)?);
                }
            }
            None => {
                unmatched.insert(key.split('|').next().unwrap_or_default().to_owned());
            }
        }
    }
    Some((owners, unmatched))
}

/// What a fill of another document (`first`: each occurrence and feature
/// of the document with its copy) and a copy of that copy (`level`, which
/// shares what it does not copy, mitcad#4905) make of the document's
/// occurrences and features: the copy's own, else the shared one. The
/// results are those the second copy took (mitcad#5920).
fn through(first: &ComponentCopy, level: &ComponentCopy) -> ComponentCopy {
    ComponentCopy {
        occurrences: first
            .occurrences
            .iter()
            .map(|(o, c)| (*o, level.occurrences.get(c).copied().unwrap_or(*c)))
            .collect(),
        features: first
            .features
            .iter()
            .map(|(f, c)| (*f, level.features.get(c).copied().unwrap_or(*c)))
            .collect(),
        results: level.results.clone(),
        ..ComponentCopy::default()
    }
}

/// The components the design's captured positions inside the filled
/// components place occurrences in, and those it hides occurrences in
/// ([`touched`]).
#[derive(Debug, Default)]
struct Touched {
    positioned: std::collections::BTreeSet<ComponentUid>,
    hidden: std::collections::BTreeSet<ComponentUid>,
}

/// The components that the design's captured positions inside the filled
/// components place occurrences in, and those it hides occurrences in
/// (mitcad#4905): a copy that shared them would move or hide them in the
/// original too (of the first, only those placed differently along
/// different paths must differ, mitcad#5174). `alias`: a component not
/// filled yet, whose paths are read as those of the one it will be filled
/// from.
fn touched<K: Kernel>(
    doc: &Document<K>,
    report: &DesignReport,
    inside: &HashMap<ComponentUid, HashMap<String, Vec<OccurrenceUid>>>,
    alias: Option<(ComponentUid, ComponentUid)>,
) -> Touched {
    let components = &report.components;
    Touched {
        positioned: touched_by(
            doc,
            inside,
            alias,
            components
                .positions_inside
                .iter()
                .map(|p| (&p.outer, &p.inner)),
        ),
        hidden: touched_by(
            doc,
            inside,
            alias,
            components
                .hidden_inside
                .iter()
                .map(|h| (&h.outer, &h.inner)),
        ),
    }
}

/// [`touched`] by the paths of the positions or of what is hidden.
fn touched_by<'p, K: Kernel>(
    doc: &Document<K>,
    inside: &HashMap<ComponentUid, HashMap<String, Vec<OccurrenceUid>>>,
    alias: Option<(ComponentUid, ComponentUid)>,
    paths: impl Iterator<Item = (&'p Vec<OccurrenceUid>, &'p Vec<String>)>,
) -> std::collections::BTreeSet<ComponentUid> {
    let a = doc.assembly();
    let mut out = std::collections::BTreeSet::new();
    for (outer, inner) in paths {
        let Some(mut component) = outer
            .last()
            .and_then(|o| a.occurrence(*o))
            .map(|o| o.component)
        else {
            continue;
        };
        if let Some((filled, from)) = alias
            && component == filled
        {
            component = from;
        }
        let Some(guids) = inside.get(&component) else {
            continue;
        };
        for (k, g) in inner.iter().enumerate() {
            let Some(o) = inside_occurrence(a, guids, g, component) else {
                break;
            };
            if k + 1 == inner.len() {
                out.insert(component);
            }
            component = o.component;
        }
    }
    out
}

/// The occurrence of a copy that a GUID of the other document names in
/// `parent` (a GUID names one per copy of the occurrence's component).
pub(crate) fn inside_occurrence<'a>(
    a: &'a Assembly,
    guids: &HashMap<String, Vec<OccurrenceUid>>,
    guid: &str,
    parent: ComponentUid,
) -> Option<&'a Occurrence> {
    guids
        .get(&guid.to_lowercase())?
        .iter()
        .filter_map(|o| a.occurrence(*o))
        .find(|o| o.parent == parent)
}

/// Where the captured positions put the occurrences inside one occurrence
/// of a component of another document: by the GUIDs of the levels, each
/// level's placement in that occurrence's coordinates (the last captured
/// position's).
type Arrangement = BTreeMap<Vec<String>, Transform>;

/// The arrangement the captured positions give the inside of `occurrence`.
fn arrangement<K: Kernel>(
    doc: &Document<K>,
    report: &DesignReport,
    occurrence: OccurrenceUid,
) -> Arrangement {
    let mut positions: Vec<_> = report
        .components
        .positions_inside
        .iter()
        .filter(|p| p.outer.last() == Some(&occurrence))
        .collect();
    positions.sort_by_key(|p| p.index);
    let mut out = Arrangement::new();
    for p in positions {
        // The occurrence's coordinates in the position's component.
        let frame = p.outer.iter().fold(Transform::IDENTITY, |t, o| {
            t.after(&doc.placement(*o).unwrap_or(Transform::IDENTITY))
        });
        let key: Vec<String> = p.inner.iter().map(|g| g.to_lowercase()).collect();
        out.insert(key, inverse(&frame).after(&p.placement));
    }
    out
}

/// Where a level of the other document is in the coordinates of the
/// occurrence of its root component, as that document places it itself;
/// None for a path it does not have.
fn default_placement<K: Kernel>(source: &Referenced<'_, K>, path: &[String]) -> Option<Transform> {
    let a = source.document.assembly();
    let mut at = ComponentUid::ROOT;
    let mut t = Transform::IDENTITY;
    for guid in path {
        let o = inside_occurrence(a, source.occurrence_guids, guid, at)?;
        t = t.after(&source.document.placement(o.uid)?);
        at = o.component;
    }
    Some(t)
}

/// Whether two occurrences of a component of another document have the
/// same arrangement inside: each level either is placed the same by their
/// positions or, where only one is placed, is where the other document
/// leaves it.
fn same_arrangement<K: Kernel>(
    source: &Referenced<'_, K>,
    a: &Arrangement,
    b: &Arrangement,
) -> bool {
    a.keys().chain(b.keys()).all(|path| {
        let Some(default) = default_placement(source, path) else {
            // A level the other document does not have (left out anyway).
            return true;
        };
        let of = |x: &Arrangement| x.get(path).copied().unwrap_or(default);
        same(&of(a), &of(b))
    })
}

/// Gives the occurrences of a component of another document that the
/// design's captured positions arrange differently inside each a component
/// of their own, so that each can be filled with its own copy
/// ([`Linker::fill`]): the occurrences with the same arrangement share one
/// (as the file's occurrences of one document do), and those that are
/// arranged alike by every position or by none keep the first component.
/// Components of documents not in `sources` stay as they are. Returns each
/// component made with the component it was made from.
pub(crate) fn split_variants<K: Kernel>(
    doc: &mut Document<K>,
    report: &mut DesignReport,
    sources: &HashMap<String, Referenced<'_, K>>,
) -> Vec<(ComponentUid, ComponentUid)> {
    let mut made = Vec::new();
    if report.components.positions_inside.is_empty() {
        return made;
    }
    for inserted in report.components.inserted.clone() {
        if crate::abandoned() {
            break;
        }
        crate::tick();
        let Some(source) = sources.get(&inserted.document) else {
            continue;
        };
        let occurrences: Vec<OccurrenceUid> = doc
            .assembly()
            .occurrences_of(inserted.component)
            .map(|o| o.uid)
            .collect();
        if occurrences.len() < 2 {
            continue;
        }
        let arrangements: Vec<Arrangement> = occurrences
            .iter()
            .map(|o| arrangement(doc, report, *o))
            .collect();
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for i in 0..occurrences.len() {
            match groups
                .iter_mut()
                .find(|g| same_arrangement(source, &arrangements[g[0]], &arrangements[i]))
            {
                Some(group) => group.push(i),
                None => groups.push(vec![i]),
            }
        }
        if crate::tracing() {
            eprintln!(
                "import: the {} occurrences of {} are arranged {} ways inside by the positions",
                occurrences.len(),
                doc.assembly().name(inserted.component),
                groups.len()
            );
        }
        for group in groups.iter().skip(1) {
            let name = doc.assembly().name(inserted.component);
            let Ok(component) =
                doc.give_occurrence_own_component(occurrences[group[0]], Some(&name))
            else {
                continue;
            };
            let mut moved = 1;
            for &i in &group[1..] {
                if doc.place_other_component(occurrences[i], component).is_ok() {
                    moved += 1;
                }
            }
            report.components.inserted.push(InsertedComponent {
                component,
                occurrences: moved,
                ..inserted.clone()
            });
            if let Some(first) = report
                .components
                .inserted
                .iter_mut()
                .find(|i| i.component == inserted.component)
            {
                first.occurrences -= moved;
            }
            report.components.copies += 1;
            made.push((inserted.component, component));
        }
    }
    made
}

/// Whether two placements are the same within rounding.
pub(crate) fn same(a: &Transform, b: &Transform) -> bool {
    (0..3).all(|r| {
        (0..3).all(|c| (a.linear[r][c] - b.linear[r][c]).abs() <= 1e-9)
            && (a.translation[r] - b.translation[r]).abs() <= 1e-6
    })
}

/// One occurrence's placements: its path's placement in the root component
/// after each item (by timeline index), in timeline order.
pub(crate) type Steps = Vec<(Option<i64>, Transform)>;

/// Where the file places the occurrences of components of other documents
/// that it stores placements for only along paths inside them (mitcad#1892:
/// a joint on a part inside an inserted design moves the whole occurrence,
/// and the file keeps the placement of the path to each occurrence inside,
/// `_f3d.inside_placements`), by the occurrence's object id. Each path's
/// placements with its inner levels' placement in the other document taken
/// off are the occurrence's own; the paths whose inner levels the other
/// document's import has (`sources`) are used, and where they part (by
/// the last placement) the most of them agree on is taken.
pub(crate) fn outer_placements<K: Kernel>(
    dump: &Dump,
    sources: &HashMap<String, Referenced<'_, K>>,
) -> HashMap<u64, Steps> {
    let mut out = HashMap::new();
    let mut nodes: Vec<&OccurrenceNode> = dump.occurrences.iter().flatten().collect();
    while let Some(node) = nodes.pop() {
        nodes.extend(node.children.iter().flatten());
        let Some(f3d) = node.f3d.as_ref() else {
            continue;
        };
        let (Some(id), Some(inside)) = (f3d.object_id, f3d.inside_placements.as_ref()) else {
            continue;
        };
        let Some(source) = f3d.external_document.as_ref().and_then(|d| sources.get(d)) else {
            continue;
        };
        // The paths' own placements, grouped by where they leave it.
        let mut groups: Vec<Vec<Steps>> = Vec::new();
        for path in inside {
            let Some(inner) =
                inner_placement(source, path.inner.as_deref().unwrap_or_default(), false)
            else {
                continue;
            };
            let last_stored = path
                .placements
                .iter()
                .flatten()
                .next_back()
                .and_then(|s| crate::components::transform(s.transform.as_ref()?));
            if last_stored.is_some_and(|l| insert_transform_only(node, &l, &inner, None)) {
                if crate::tracing() {
                    eprintln!(
                        "import: occurrence object {id}: the path to {:?} ends at the occurrence's own stored transform: not a placement of its level",
                        path.inner
                    );
                }
                continue;
            }
            let undo = inverse(&inner);
            let steps: Option<Steps> = path
                .placements
                .iter()
                .flatten()
                .map(|s| {
                    let t = crate::components::transform(s.transform.as_ref()?)?;
                    Some((s.index, t.after(&undo)))
                })
                .collect();
            let Some(steps) = steps.filter(|s| !s.is_empty()) else {
                continue;
            };
            let last = |s: &Steps| s.last().map(|(_, t)| *t);
            match groups
                .iter_mut()
                .find(|g| matches!((last(&g[0]), last(&steps)), (Some(a), Some(b)) if same(&a, &b)))
            {
                Some(g) => g.push(steps),
                None => groups.push(vec![steps]),
            }
        }
        if groups.len() > 1 && crate::tracing() {
            eprintln!(
                "import: occurrence object {id}: the paths inside it place it {} ways",
                groups.len()
            );
        }
        // Where they part, the group that leaves the occurrence where its
        // own last stored placement does (mitcad#2848: the paths into a
        // wheel go on with the wheel's spin on its axle, which the design's
        // later items turn; taken off as the wheel's stored placement, they
        // turned the whole wheel assembly about the axle, 16.5 mm off, and
        // the paths to its shaft and side assembly, which end where the
        // occurrence's own placements do, were outvoted five to two); else
        // the largest group (the first of equal ones).
        let own_last = f3d
            .placements
            .iter()
            .flatten()
            .next_back()
            .and_then(|s| crate::components::transform(s.transform.as_ref()?));
        let agreeing = own_last.filter(|_| groups.len() > 1).and_then(|own| {
            groups
                .iter()
                .position(|g| g[0].last().is_some_and(|(_, t)| same_within(t, &own)))
        });
        let best = match agreeing {
            Some(k) => {
                if crate::tracing() {
                    eprintln!(
                        "import: occurrence object {id}: the paths of group {k} end where its own placements do"
                    );
                }
                Some(groups.swap_remove(k))
            }
            None => groups.into_iter().rev().max_by_key(Vec::len),
        };
        if let Some(steps) = best.and_then(|g| g.into_iter().next()) {
            out.insert(id, steps);
        }
    }
    out
}

/// Where the file has occurrences of components of other documents at the
/// relationship items that pick faces or edges inside them (mitcad#3994),
/// by the occurrence's object id, for those whose placements the file
/// stores only as their insert's.
///
/// A relationship moves the occurrences it ties, and the file keeps no new
/// placement for an occurrence of another document that only relationships
/// move: its own placements stay its insert's, and no paths inside it are
/// stored ([`outer_placements`]). What does record where it went is the
/// placement each picked face or edge keeps of the occurrence it was picked
/// in (`_f3d.context`, SCHEMA.md: where that occurrence is in the item's
/// component before the item). With the other document's file, that
/// placement with the inner levels' placement in the other document taken
/// off (where its import leaves them) is the outer occurrence's own: the
/// occurrence was there after the last earlier item that names it (the
/// relationship that moved it there), else after the item before. In the
/// reported cabinet's backup copy, two relationships pick faces inside an
/// inserted assembly and an inserted housing kept where their inserts put
/// them: those occurrences stood 347 mm and 145.1 mm from where the file's
/// later relationships have them, so those rows (and the three earlier
/// relationships that moved them) did not hold and were left out.
///
/// Only top-level occurrences of the design are worked out, from the rows
/// of relationship items of the root component; an occurrence placed along
/// paths inside it ([`outer_placements`], already in `outer`), one with
/// placements of its own other than its stored transform, or one a
/// captured position places levels inside (`captured`) keeps what the file
/// stores. Where the placements of one step disagree (beyond the files'
/// rounding) that step is not taken; where every step agrees with the
/// stored transform nothing changes.
pub(crate) fn context_placements<K: Kernel>(
    dump: &Dump,
    components: &crate::components::Components,
    sources: &HashMap<String, Referenced<'_, K>>,
    outer: &HashMap<u64, Steps>,
    captured: &[crate::captures::InsidePosition],
) -> HashMap<u64, Steps> {
    // The candidates: top-level occurrences of linked documents whose
    // placements the file stores only as their insert's.
    struct Placed<'s, 'a, K: Kernel> {
        source: &'s Referenced<'a, K>,
        stored: Transform,
        own: Steps,
    }
    let mut candidates: HashMap<u64, Placed<'_, '_, K>> = HashMap::new();
    for node in dump.occurrences.iter().flatten() {
        let Some(f3d) = node.f3d.as_ref() else {
            continue;
        };
        let Some(id) = f3d.object_id else {
            continue;
        };
        if outer.contains_key(&id) {
            continue;
        }
        let Some(source) = f3d.external_document.as_ref().and_then(|d| sources.get(d)) else {
            continue;
        };
        let Some(stored) = node
            .transform
            .as_ref()
            .and_then(crate::components::transform)
        else {
            continue;
        };
        let own: Option<Steps> = f3d
            .placements
            .iter()
            .flatten()
            .map(|s| {
                Some((
                    s.index,
                    crate::components::transform(s.transform.as_ref()?)?,
                ))
            })
            .collect();
        let Some(own) = own.filter(|o| o.iter().all(|(_, t)| same_within(t, &stored))) else {
            continue;
        };
        let uid = components.occurrence(id);
        if uid.is_some_and(|u| captured.iter().any(|p| p.outer.first() == Some(&u))) {
            continue;
        }
        candidates.insert(
            id,
            Placed {
                source,
                stored,
                own,
            },
        );
    }
    if candidates.is_empty() {
        return HashMap::new();
    }
    // The items that name each candidate (their occurrence paths start at
    // it), and the placements the relationship rows' contexts give it:
    // (the item's timeline index, the placement).
    let mut named: HashMap<u64, Vec<i64>> = HashMap::new();
    let mut seen: HashMap<u64, Vec<(i64, Transform)>> = HashMap::new();
    for (position, item) in dump.timeline_items().iter().enumerate() {
        let index = item.index.unwrap_or(position as i64);
        let detail = item
            .detail
            .as_ref()
            .and_then(|d| serde_json::to_value(d).ok())
            .unwrap_or(Value::Null);
        if item.is_suppressed != Some(true) {
            let mut firsts = Vec::new();
            first_path_levels(&detail, &mut firsts);
            for id in firsts {
                if candidates.contains_key(&id) {
                    named.entry(id).or_default().push(index);
                }
            }
        }
        if !matches!(
            item.object_type(),
            Some("GeometricRelationship" | "TangentRelationship")
        ) {
            continue;
        }
        let owner = item.f3d.as_ref().and_then(|f| f.component);
        for row in detail["rows"].as_array().into_iter().flatten() {
            for (key, entities) in [
                ("occurrenceOne", "entitiesOne"),
                ("occurrenceTwo", "entitiesTwo"),
            ] {
                let f3d = &row[key]["_f3d"];
                // In the root component.
                let component = f3d["context_component"]
                    .as_u64()
                    .or(owner)
                    .and_then(|c| components.of_object(c));
                if component.is_some_and(|c| !c.is_root()) {
                    continue;
                }
                let Some(levels) = f3d["path"].as_array() else {
                    continue;
                };
                let Some(id) = levels.first().and_then(Value::as_u64) else {
                    continue;
                };
                let Some(candidate) = candidates.get(&id) else {
                    continue;
                };
                if levels.len() < 2 || levels[1..].iter().any(|l| !l.is_null()) {
                    continue;
                }
                let guids: Option<Vec<String>> = (1..levels.len())
                    .map(|k| f3d["path_guids"][k].as_str().map(str::to_lowercase))
                    .collect();
                let Some(inner) = guids.and_then(|g| guid_path_placement(candidate.source, &g))
                else {
                    continue;
                };
                let Some(context) = row[entities].as_array().and_then(|list| {
                    list.iter().find_map(|e| {
                        let m = e.pointer("/_f3d/context")?;
                        crate::components::transform(&serde_json::from_value(m.clone()).ok()?)
                    })
                }) else {
                    continue;
                };
                seen.entry(id)
                    .or_default()
                    .push((index, context.after(&inverse(&inner))));
            }
        }
    }
    let mut out = HashMap::new();
    for (id, list) in seen {
        let candidate = &candidates[&id];
        let names = named.get(&id).map(Vec::as_slice).unwrap_or_default();
        // Each placement after the last earlier item naming the occurrence
        // (else the item before); a step whose placements disagree is
        // dropped.
        let mut steps: BTreeMap<i64, Option<Transform>> = BTreeMap::new();
        for (index, t) in list {
            let after = names
                .iter()
                .copied()
                .filter(|i| *i < index)
                .max()
                .unwrap_or(index - 1);
            let slot = steps.entry(after).or_insert(Some(t));
            if slot.is_some_and(|s| !same_within(&s, &t)) {
                *slot = None;
            }
        }
        let steps: Vec<(i64, Transform)> = steps
            .into_iter()
            .filter_map(|(i, t)| Some((i, t?)))
            .collect();
        if steps.iter().all(|(_, t)| same_within(t, &candidate.stored)) {
            continue;
        }
        if crate::tracing() {
            eprintln!(
                "import: occurrence object {id}: placed by its relationships' contexts {:?} (stored {:?})",
                steps
                    .iter()
                    .map(|(i, t)| (*i, t.translation))
                    .collect::<Vec<_>>(),
                candidate.stored.translation
            );
        }
        let mut all: Steps = steps.into_iter().map(|(i, t)| (Some(i), t)).collect();
        for (i, t) in &candidate.own {
            if !all.iter().any(|(at, _)| at == i) {
                all.push((*i, *t));
            }
        }
        all.sort_by_key(|(i, _)| *i);
        out.insert(id, all);
    }
    out
}

/// The first level of every occurrence path (`_f3d.path`) in an item's
/// detail that is an object id of the design.
fn first_path_levels(v: &Value, out: &mut Vec<u64>) {
    match v {
        Value::Object(map) => {
            if let Some(id) = map
                .get("_f3d")
                .and_then(|f| f.get("path"))
                .and_then(Value::as_array)
                .and_then(|p| p.first())
                .and_then(Value::as_u64)
            {
                out.push(id);
            }
            for x in map.values() {
                first_path_levels(x, out);
            }
        }
        Value::Array(list) => {
            for x in list {
                first_path_levels(x, out);
            }
        }
        _ => {}
    }
}

/// The placement, in the other document's root component, of the path its
/// occurrences' GUIDs (lowercase) name, each level placed in the one before,
/// where its import leaves them; None where a level is not there.
fn guid_path_placement<K: Kernel>(
    source: &Referenced<'_, K>,
    guids: &[String],
) -> Option<Transform> {
    let assembly = source.document.assembly();
    let mut placement = Transform::IDENTITY;
    let mut parent = ComponentUid::ROOT;
    for guid in guids {
        let o = source
            .occurrence_guids
            .get(guid)?
            .iter()
            .filter_map(|u| assembly.occurrence(*u))
            .find(|o| o.parent == parent)?;
        placement = placement.after(&end_placement(source, o));
        parent = o.component;
    }
    Some(placement)
}

/// The timeline index the positions [`inside_positions`] makes take: after
/// every item of the timeline, as the placements they come from are where
/// the file leaves the occurrences at its end (and no item's report entry
/// is theirs).
pub const INSIDE_PLACEMENTS_INDEX: i64 = i64::MAX / 2;

/// The note of a captured position's positions inside components of other
/// documents that a later one replaces ([`ItemPositions::replaced`]): told,
/// not left out (mitcad#3003: in the reported assembly package's top design
/// an early captured position whose every position a later one replaces
/// was skipped with no note at all).
pub(crate) const REPLACED: &str =
    "a position of an occurrence placed again later (it ends where the last one puts it)";

/// The note of a captured position's positions of grounded levels inside
/// components of other documents that put them where they are
/// ([`ItemPositions::grounded_in_place`]): told, not left out (mitcad#3057).
pub(crate) const GROUNDED_IN_PLACE: &str =
    "a position of a grounded occurrence where it is (it moves nothing)";

/// The note of those that put them where the design's paths through the
/// copy place them at the end, where they are moved after the timeline
/// ([`ItemPositions::grounded_at_end`], [`move_grounded`]): told, not left
/// out (mitcad#3057).
pub(crate) const GROUNDED_AT_END: &str = "a position of a grounded occurrence where the design's \
     paths place it (it is moved there after the timeline)";

/// The note of a captured position's positions inside components of other
/// documents that name an occurrence none of the document's occurrences goes
/// by ([`ItemPositions::gone`]; the reported assembly's board document has
/// other parts than its captured position names): told, not left out
/// (mitcad#3120).
pub(crate) const NOT_IN_DOCUMENT: &str = "a position of an occurrence the other document no longer has (it places nothing in the file either)";

/// The placements the design stores for paths that go on inside
/// occurrences of components of other documents (`_f3d.inside_placements`,
/// mitcad#1892) as positions inside them, which place the copied
/// occurrences inside as the captured positions inside do (mitcad#2492).
/// A design places the levels inside a copy otherwise than the other
/// document does itself (an assembly whose parts the other document leaves
/// where it inserted them and the design moved with its joints; an
/// assembly that turns a lift arm of a shell it places), and the file
/// keeps where only in those paths: before, they gave only the outer
/// occurrence's own placement ([`outer_placements`]), so the levels inside
/// stayed where the other document has them.
///
/// Each path's last placement (in the root component) is the position;
/// its levels are named by the GUIDs the other document's import gives
/// the occurrences its object ids name (each level placed in the one
/// before). A path whose last level is where the other document has it
/// already, given the outer occurrence's own last placement, makes none:
/// where the other document's import leaves it at the end of its timeline
/// (its own captured positions and joints included), not its stored
/// transform (mitcad#2597: a wheel's tyre and bearing, which the wheel's
/// own captured positions move off the axle, and a side assembly's shaft
/// stayed there, though the design's paths put them on it), where the
/// paths put the outer occurrence where the design stores it. `outer` are
/// the placements [`outer_placements`] worked out.
pub fn inside_positions<K: Kernel>(
    dump: &Dump,
    components: &crate::components::Components,
    sources: &HashMap<String, Referenced<'_, K>>,
    outer: &HashMap<u64, Steps>,
    captured: &[crate::captures::InsidePosition],
) -> Vec<crate::captures::InsidePosition> {
    let mut out = Vec::new();
    // (node, the design's occurrences down to it).
    let mut nodes: Vec<(&OccurrenceNode, Vec<OccurrenceUid>)> = dump
        .occurrences
        .iter()
        .flatten()
        .map(|n| (n, Vec::new()))
        .collect();
    while let Some((node, above)) = nodes.pop() {
        let Some(f3d) = node.f3d.as_ref() else {
            continue;
        };
        let Some(uid) = f3d.object_id.and_then(|id| components.occurrence(id)) else {
            continue;
        };
        let mut path = above;
        path.push(uid);
        nodes.extend(node.children.iter().flatten().map(|c| (c, path.clone())));
        let (Some(id), Some(inside)) = (f3d.object_id, f3d.inside_placements.as_ref()) else {
            continue;
        };
        let Some(source) = f3d.external_document.as_ref().and_then(|d| sources.get(d)) else {
            continue;
        };
        // The outer occurrence's own last placement in the root, where the
        // file gives one: worked out from the paths, else its own steps,
        // else (at the top) its stored transform.
        let own = outer
            .get(&id)
            .and_then(|s| s.last().map(|(_, t)| *t))
            .or_else(|| {
                f3d.placements
                    .iter()
                    .flatten()
                    .next_back()
                    .and_then(|s| crate::components::transform(s.transform.as_ref()?))
            })
            .or_else(|| {
                (path.len() == 1)
                    .then(|| {
                        node.transform
                            .as_ref()
                            .and_then(crate::components::transform)
                    })
                    .flatten()
            });
        // Whether a level is there is decided against where the other
        // document's import leaves it at its end only where the paths put
        // the occurrence where the design stores it (at the top of the
        // design, mitcad#2597): the positions are worked out against the
        // design's placements, so where the paths' frame for the copy is
        // not the design's (an older layout keeps no transform on the node)
        // the stored placements decide, as before.
        let at_end = path.len() == 1
            && matches!(
                (own, node.transform.as_ref().and_then(crate::components::transform)),
                (Some(own), Some(stored)) if same_within(&own, &stored)
            );
        // (Whether the other document has it there already, the position.)
        let mut paths: Vec<(bool, crate::captures::InsidePosition)> = Vec::new();
        if crate::tracing() {
            eprintln!(
                "import: paths inside occurrence object {id} ({:?}, of {}, {} paths): own {:?}, stored {:?}, end placements {at_end}",
                node.name,
                source.name,
                inside.len(),
                own.map(|t| t.translation),
                node.transform
                    .as_ref()
                    .and_then(crate::components::transform)
                    .map(|t| t.translation)
            );
        }
        for p in inside {
            let inner = p.inner.as_deref().unwrap_or_default();
            let Some(guids) = inner_guids(source, inner) else {
                if crate::tracing() {
                    eprintln!(
                        "import: path inside occurrence object {id} to {inner:?}: its levels are not the other document's occurrences (of {}: levels known by object id {:?}, deeper documents' ids {})",
                        source.name,
                        inner
                            .iter()
                            .map(|i| source.occurrence_objects.contains_key(i))
                            .collect::<Vec<_>>(),
                        source.object_guids.is_some()
                    );
                }
                continue;
            };
            let Some(last) = p
                .placements
                .iter()
                .flatten()
                .next_back()
                .and_then(|s| crate::components::transform(s.transform.as_ref()?))
            else {
                continue;
            };
            // (A path on into the documents the other one copies has no
            // object ids of its own beyond the first of them: its GUIDs
            // name the levels, mitcad#2528.) Where the other document's
            // import leaves the levels at its end, where that can be
            // compared (`at_end`, mitcad#2597).
            let default = inner_placement(source, inner, at_end)
                .or_else(|| guid_placement(source, &guids, at_end));
            let as_other = matches!((own, default), (Some(own), Some(d)) if same_within(&own.after(&d), &last));
            // A level the design's own captured positions put elsewhere
            // earlier in its timeline is not there at the end, though the
            // other document has it where the path does: the path is where
            // the file leaves it, after those positions (mitcad#2731: a
            // planetary assembly's captured position put its input gear
            // 13 mm off the motor's axis, where the path through the gear's
            // document, as that document has it, puts it on the axis).
            let captured_elsewhere =
                as_other && captured_elsewhere(source, captured, &path, &guids, &last);
            // A path that ends at the occurrence's own stored transform
            // keeps its insert's transform, not a placement of the level
            // (mitcad#2848): the level stays where the other document has
            // it.
            let insert_only =
                default.is_some_and(|d| insert_transform_only(node, &last, &d, own.as_ref()));
            let there = (as_other && !captured_elsewhere) || insert_only;
            if crate::tracing() {
                eprintln!(
                    "import: path inside occurrence object {id} to {inner:?} {:?} {guids:?}: there {there}{}, last {:?}, the other document's {:?}",
                    level_names(source, &guids),
                    if captured_elsewhere {
                        " (a captured position of the design put it elsewhere)"
                    } else if insert_only {
                        " (the path ends at the occurrence's own stored transform)"
                    } else {
                        ""
                    },
                    last.translation,
                    own.zip(default).map(|(o, d)| o.after(&d).translation)
                );
            }
            paths.push((
                there,
                crate::captures::InsidePosition {
                    index: INSIDE_PLACEMENTS_INDEX,
                    outer: path.clone(),
                    inner: guids,
                    placement: last,
                    above: None,
                },
            ));
        }
        // A path whose last level is where the other document has it makes
        // none, unless a level above it moves: then the levels below would
        // move with it, away from where the file has them (mitcad#2528: the
        // board inside the electronics stack, placed again by the top
        // design, took its printed circuit component, which the stack's own
        // paths had left where the file has it, 10.8 mm away).
        let moved: Vec<Vec<String>> = paths
            .iter()
            .filter(|(there, _)| !there)
            .map(|(_, p)| p.inner.clone())
            .collect();
        out.extend(paths.into_iter().filter_map(|(there, p)| {
            let below_moved = moved
                .iter()
                .any(|m| m.len() < p.inner.len() && p.inner.starts_with(m));
            (!there || below_moved).then_some(p)
        }));
    }
    out
}

/// The placement in the other document's root component of the path of
/// its occurrences named by `guids` (from the outermost down, each placed
/// in the one before), as its import has them (stored, or with `at_end`
/// where it leaves them at its end, [`end_placement`]), also inside the
/// copies of the documents it copies; None where a level is not found
/// (mitcad#2528).
fn guid_placement<K: Kernel>(
    source: &Referenced<'_, K>,
    guids: &[String],
    at_end: bool,
) -> Option<Transform> {
    let assembly = source.document.assembly();
    let mut placement = Transform::IDENTITY;
    let mut parent = ComponentUid::ROOT;
    for g in guids {
        let o = inside_occurrence(assembly, source.occurrence_guids, g, parent)?;
        let step = if at_end {
            end_placement(source, o)
        } else {
            o.transform
        };
        placement = placement.after(&step);
        parent = o.component;
    }
    Some(placement)
}

/// Whether the design's own captured positions inside the copy (`captured`,
/// the file's captured positions of levels inside components of other
/// documents) last put the level of the path `outer`/`guids` elsewhere than
/// `last` (both in the root component's coordinates; a captured position
/// of a component other than the root names a path that does not start at
/// the root, and is not compared). The levels are the same where their
/// GUIDs are, or name a common occurrence of the other document (an
/// occurrence carries several).
fn captured_elsewhere<K: Kernel>(
    source: &Referenced<'_, K>,
    captured: &[crate::captures::InsidePosition],
    outer: &[OccurrenceUid],
    guids: &[String],
    last: &Transform,
) -> bool {
    let same_level = |a: &String, b: &String| {
        let (a, b) = (a.to_lowercase(), b.to_lowercase());
        a == b
            || matches!(
                (source.occurrence_guids.get(&a), source.occurrence_guids.get(&b)),
                (Some(x), Some(y)) if x.iter().any(|o| y.contains(o))
            )
    };
    captured
        .iter()
        .filter(|c| {
            c.outer == outer
                && c.inner.len() == guids.len()
                && c.inner.iter().zip(guids).all(|(a, b)| same_level(a, b))
        })
        .max_by_key(|c| c.index)
        .is_some_and(|c| !same_within(&c.placement, last))
}

/// The names of the other document's occurrences along the path its GUIDs
/// `guids` name (from its root down; `?` from a level not found), for the
/// import trace.
fn level_names<K: Kernel>(source: &Referenced<'_, K>, guids: &[String]) -> Vec<String> {
    let assembly = source.document.assembly();
    let mut parent = Some(ComponentUid::ROOT);
    guids
        .iter()
        .map(|g| {
            let o = parent.and_then(|p| inside_occurrence(assembly, source.occurrence_guids, g, p));
            parent = o.map(|o| o.component);
            o.map_or_else(|| "?".to_owned(), |o| assembly.occurrence_name(o.uid))
        })
        .collect()
}

/// Where the other document's import leaves an occurrence in its parent at
/// the end of its timeline: its own captured positions and joints may
/// move it from its stored transform, and a copy of the document carries
/// them (mitcad#2597).
fn end_placement<K: Kernel>(source: &Referenced<'_, K>, o: &Occurrence) -> Transform {
    source.document.placement(o.uid).unwrap_or(o.transform)
}

/// The GUIDs the other document's import gives the occurrences of the
/// path `inner` (object ids in its file, each placed in the one before):
/// for each, the GUID that names the fewest occurrences (of equal ones the
/// first in order); None where a level is not one of its occurrences, not
/// placed in the level before, or has no GUID.
///
/// A path goes on past a level whose component the other document filled
/// from a third document (the board inside the electronics stack, the
/// bearings inside the lift system inside the shell): the levels after it
/// are object ids in that document's file, named by the GUIDs its import
/// gives them ([`ObjectGuids`], `source.object_guids`), and so on down
/// (mitcad#2528). Before, such a path was not resolved, so the levels
/// more than one document deep stayed where the documents in between had
/// them.
fn inner_guids<K: Kernel>(source: &Referenced<'_, K>, inner: &[u64]) -> Option<Vec<String>> {
    if inner.is_empty() {
        return None;
    }
    let assembly = source.document.assembly();
    let mut parent = ComponentUid::ROOT;
    let mut out = Vec::new();
    let mut levels = inner.iter();
    // The levels in the other document itself, up to one filled from a
    // third document.
    let mut deeper: Option<Arc<ObjectGuids>> = None;
    for id in levels.by_ref() {
        let uid = *source.occurrence_objects.get(id)?;
        let o = assembly.occurrence(uid)?;
        if o.parent != parent {
            return None;
        }
        out.push(fewest_guid(source.occurrence_guids, uid)?);
        parent = o.component;
        deeper = source
            .object_guids
            .as_ref()
            .and_then(|t| t.occurrences.get(id))
            .and_then(|level| level.inside.clone());
        if deeper.is_some() {
            break;
        }
    }
    // The levels in the documents the copies come from.
    for id in levels {
        let (guid, inside) = {
            let level = deeper.as_ref()?.occurrences.get(id)?;
            (level.guid.clone(), level.inside.clone())
        };
        out.push(guid);
        if inside.is_some() {
            deeper = inside;
        }
    }
    Some(out)
}

/// The GUID of `guids` that names the occurrence `uid` and the fewest
/// others (of equal ones the first in order).
fn fewest_guid(guids: &HashMap<String, Vec<OccurrenceUid>>, uid: OccurrenceUid) -> Option<String> {
    guids
        .iter()
        .filter(|(_, list)| list.contains(&uid))
        .min_by(|a, b| a.1.len().cmp(&b.1.len()).then_with(|| a.0.cmp(b.0)))
        .map(|(guid, _)| guid.clone())
}

/// A document's occurrences by their object ids in its file, as a design
/// that inserts it names the levels of the paths it stores through it
/// (mitcad#2528): for each, the GUID its import names it by (the one that
/// names the fewest occurrences, as [`inner_guids`] takes it) and, where
/// its component was filled from another document, that document's in
/// turn. A path through a copy names the levels inside the documents the
/// copy copies by their own files' object ids.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObjectGuids {
    pub occurrences: HashMap<u64, ObjectGuid>,
}

/// One occurrence of [`ObjectGuids`].
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectGuid {
    pub guid: String,
    /// The document its component was filled from, where it was.
    pub inside: Option<Arc<ObjectGuids>>,
}

/// The [`ObjectGuids`] of the design `doc` once its components of other
/// documents are filled (`components`, its import's report; `sources`, the
/// documents it was filled from): each occurrence its file names by an
/// object id, with the GUID and the filled document's own.
pub fn object_guids<K: Kernel>(
    doc: &Document<K>,
    components: &crate::components::ComponentReport,
    sources: Option<&HashMap<String, Referenced<'_, K>>>,
) -> ObjectGuids {
    let assembly = doc.assembly();
    // The filled components by the documents they were filled from.
    let documents: HashMap<ComponentUid, &str> = components
        .inserted
        .iter()
        .filter(|i| components.filled.contains(&i.component))
        .map(|i| (i.component, i.document.as_str()))
        .collect();
    // Each occurrence's GUID: the one naming the fewest occurrences.
    let mut named: HashMap<OccurrenceUid, (usize, &String)> = HashMap::new();
    for (guid, list) in &components.occurrence_guids {
        for o in list {
            let better = named
                .get(o)
                .is_none_or(|(n, g)| (list.len(), guid) < (*n, *g));
            if better {
                named.insert(*o, (list.len(), guid));
            }
        }
    }
    let mut out = ObjectGuids::default();
    for (&id, &uid) in &components.occurrence_objects {
        let Some((_, guid)) = named.get(&uid) else {
            continue;
        };
        let inside = assembly
            .occurrence(uid)
            .and_then(|o| documents.get(&o.component))
            .and_then(|d| sources?.get(*d)?.object_guids.clone());
        out.occurrences.insert(
            id,
            ObjectGuid {
                guid: (*guid).clone(),
                inside,
            },
        );
    }
    out
}

/// A path through `node` whose last placement `last` is the occurrence's
/// own stored transform (its insert's), while the path's level is not at
/// the identity in the other document (`inner`, its placement there) and,
/// where `own` is given, the design places the occurrence elsewhere than
/// that stored transform: the file kept the insert's transform as the
/// path's placement, not a placement of the level (mitcad#2848: the top
/// design's path to a wheel assembly's second side assembly ends at the
/// identity, and at a 70 mm move in the other copy, each copy's stored
/// transform; taken as the level's place it put the side assembly at the
/// design's origin, 136.6 mm from the joint on it, where the STEP export
/// has it where the wheel assembly's own document places it).
fn insert_transform_only(
    node: &OccurrenceNode,
    last: &Transform,
    inner: &Transform,
    own: Option<&Transform>,
) -> bool {
    let Some(stored) = node
        .transform
        .as_ref()
        .and_then(crate::components::transform)
    else {
        return false;
    };
    same_within(last, &stored)
        && !same_within(inner, &Transform::IDENTITY)
        && own.is_none_or(|o| !same_within(o, &stored))
}

/// Whether two placements (mm) are the same within the files' rounding
/// (as the decoder compares placements: 1e-5 in the rotation, 5 µm).
pub(crate) fn same_within(a: &Transform, b: &Transform) -> bool {
    (0..3).all(|r| {
        (0..3).all(|c| (a.linear[r][c] - b.linear[r][c]).abs() <= 1e-5)
            && (a.translation[r] - b.translation[r]).abs() <= 5e-3
    })
}

/// An occurrence inside a component of another document that the design
/// hides (mitcad#2966, `_f3d.hidden_inside`).
#[derive(Debug, Clone, PartialEq)]
pub struct HiddenInside {
    /// The path's occurrences in this design, from the root down to the
    /// occurrence of the other document's component.
    pub outer: Vec<OccurrenceUid>,
    /// The GUIDs of the levels inside that component, from the outermost
    /// down, as [`crate::captures::InsidePosition::inner`].
    pub inner: Vec<String>,
}

/// The occurrences inside components of other documents that the design
/// hides (`_f3d.hidden_inside` of its occurrences, mitcad#2966), with
/// their levels named by the GUIDs the other documents' imports give them
/// (as [`inside_positions`] names the levels of the paths it places). A
/// design hides what is inside a component it places though the other
/// document shows it (in a reported assembly package, test pads and
/// jumpers of its electronics boards); before, those paths were left to
/// the other documents' files, which do not hide them. The paths whose
/// levels the other document's import does not have are counted in
/// `left_out`.
pub fn hidden_inside<K: Kernel>(
    dump: &Dump,
    components: &crate::components::Components,
    sources: &HashMap<String, Referenced<'_, K>>,
    left_out: &mut usize,
) -> Vec<HiddenInside> {
    let mut out = Vec::new();
    let mut nodes: Vec<(&OccurrenceNode, Vec<OccurrenceUid>)> = dump
        .occurrences
        .iter()
        .flatten()
        .map(|n| (n, Vec::new()))
        .collect();
    while let Some((node, above)) = nodes.pop() {
        let Some(f3d) = node.f3d.as_ref() else {
            continue;
        };
        let Some(uid) = f3d.object_id.and_then(|id| components.occurrence(id)) else {
            continue;
        };
        let mut path = above;
        path.push(uid);
        nodes.extend(node.children.iter().flatten().map(|c| (c, path.clone())));
        let Some(hidden) = f3d.hidden_inside.as_ref() else {
            continue;
        };
        let source = f3d.external_document.as_ref().and_then(|d| sources.get(d));
        for inner in hidden {
            match source.and_then(|s| inner_guids(s, inner)) {
                Some(guids) => out.push(HiddenInside {
                    outer: path.clone(),
                    inner: guids,
                }),
                None => *left_out += 1,
            }
        }
    }
    out
}

/// Hides the occurrences inside the filled components that the design
/// hides ([`hidden_inside`], `report.components.hidden_inside`): each
/// path's last level in the copy, found by the levels' GUIDs as the
/// captured positions inside find theirs. An occurrence inside a component
/// placed several times in a copy is one occurrence for all of them, as
/// for the design's own hidden paths. Returns how many it hid and how many
/// paths it did not find in the copies.
fn hide_inside<K: Kernel>(
    doc: &mut Document<K>,
    report: &DesignReport,
    inside: &HashMap<ComponentUid, HashMap<String, Vec<OccurrenceUid>>>,
) -> (usize, usize) {
    let (mut hidden, mut missing) = (0, 0);
    for h in &report.components.hidden_inside {
        let a = doc.assembly();
        let Some(mut component) = h
            .outer
            .last()
            .and_then(|o| a.occurrence(*o))
            .map(|o| o.component)
        else {
            missing += 1;
            continue;
        };
        let Some(guids) = inside.get(&component) else {
            missing += 1;
            continue;
        };
        let mut last = None;
        for g in &h.inner {
            match inside_occurrence(a, guids, g, component) {
                Some(o) => {
                    component = o.component;
                    last = Some(o.uid);
                }
                None => {
                    last = None;
                    break;
                }
            }
        }
        match last {
            Some(o) if doc.set_occurrence_visible(o, false).is_ok() => hidden += 1,
            _ => missing += 1,
        }
    }
    (hidden, missing)
}

/// The placement in the other document's root component of the path of
/// its occurrences `inner` (object ids in its file, from the outermost
/// down), each placed in the one before: by their stored transforms, or
/// with `at_end` where its import leaves them ([`end_placement`]); None
/// where a level is not one of its occurrences or not placed there.
fn inner_placement<K: Kernel>(
    source: &Referenced<'_, K>,
    inner: &[u64],
    at_end: bool,
) -> Option<Transform> {
    if inner.is_empty() {
        return None;
    }
    let assembly = source.document.assembly();
    let mut placement = Transform::IDENTITY;
    let mut parent = ComponentUid::ROOT;
    for id in inner {
        let o = assembly.occurrence(*source.occurrence_objects.get(id)?)?;
        if o.parent != parent {
            return None;
        }
        let step = if at_end {
            end_placement(source, o)
        } else {
            o.transform
        };
        placement = placement.after(&step);
        parent = o.component;
    }
    Some(placement)
}

#[cfg(test)]
mod sharing_tests {
    use super::*;

    #[test]
    fn what_a_design_names_without_a_context_is_collected_by_its_document() {
        // (mitcad#4905) A body by its stored name, an entity of another
        // document without one, and one with a context, which the import
        // finds in the occurrence the context says: left out.
        let mut named = Named::default();
        named.collect(&json!({
            "inputs": [
                {"_f3d": {"document": "AB12", "stored": "BREP.x.smbh#3"}},
                {"faces": [{"_f3d": {"document": "cd34"}}]},
                {"_f3d": {"document": "ef56", "context": [1.0]}},
                {"_f3d": {"producer": 4}},
            ]
        }));
        assert_eq!(
            named.stored,
            std::collections::BTreeSet::from(["ab12|BREP.x.smbh#3".to_owned()])
        );
        assert_eq!(
            named.documents,
            std::collections::BTreeSet::from(["cd34".to_owned()])
        );
    }

    #[test]
    fn a_body_named_with_a_context_too_is_noted() {
        // (mitcad#4979) The same stored body named without a context by one
        // item and with one by another.
        let mut named = Named::default();
        named.collect(&json!({
            "a": {"_f3d": {"document": "AB12", "stored": "BREP.x.smbh#3"}},
            "b": {"_f3d": {"document": "ab12", "stored": "BREP.x.smbh#3", "context": [1.0]}},
            "c": {"_f3d": {"document": "ab12", "stored": "BREP.y.smbh#4", "context": [1.0]}},
        }));
        assert_eq!(
            named.stored,
            std::collections::BTreeSet::from(["ab12|BREP.x.smbh#3".to_owned()])
        );
        assert_eq!(
            named.with_context,
            std::collections::BTreeSet::from([
                "ab12|BREP.x.smbh#3".to_owned(),
                "ab12|BREP.y.smbh#4".to_owned()
            ])
        );
        assert!(named.documents.is_empty());
    }

    #[test]
    fn only_the_first_copy_of_a_body_named_without_a_context_keeps_its_own_component() {
        // (mitcad#4979) Three copies of a document, each with its copy of
        // the named body in a component of its own: a reference without a
        // context is found on the first one, so only its component must
        // keep its one path; the others may be shared.
        let body = |f: u64| BodyUid::new(FeatureUid(f), 0);
        let owner = |b: BodyUid| u32::try_from(b.feature.0 * 10).ok().map(ComponentUid);
        let found = HashMap::from([(
            "ab12|BREP.x.smbh#3".to_owned(),
            vec![body(1), body(2), body(3)],
        )]);
        let mut named = Named {
            stored: std::collections::BTreeSet::from([
                "ab12|BREP.x.smbh#3".to_owned(),
                "cd34|BREP.z.smbh#9".to_owned(),
            ]),
            ..Named::default()
        };
        let (owners, unmatched) = named_body_owners(&named, &found, owner).unwrap();
        assert_eq!(owners, std::collections::BTreeSet::from([ComponentUid(10)]));
        // A body no copy has matched yet: its document is noted (since
        // mitcad#5053 for the trace only: the lookups find it among the
        // copies and see it through the original's path).
        assert_eq!(
            unmatched,
            std::collections::BTreeSet::from(["cd34".to_owned()])
        );
        // Named with a context too: every copy's component, as before.
        named.with_context.insert("ab12|BREP.x.smbh#3".to_owned());
        let (owners, _) = named_body_owners(&named, &found, owner).unwrap();
        assert_eq!(
            owners,
            std::collections::BTreeSet::from([
                ComponentUid(10),
                ComponentUid(20),
                ComponentUid(30)
            ])
        );
        // A body whose component is not known: no sharing at all.
        assert!(named_body_owners(&named, &found, |_| None).is_none());
    }

    #[test]
    fn an_entity_named_without_a_context_is_seen_through_the_original_path() {
        // (mitcad#5053) A component of a document filled into component 1
        // (placed by occurrence 1, its occurrence 5 placing the component),
        // shared by a second arrangement filled from it (placed by
        // occurrence 2: its occurrence 15 copies 5 and places the same
        // component) and by a copy made unique for a context (occurrence 25
        // copies 5 there). What was not copied keeps its own occurrences
        // (6 inside the shared component maps to itself).
        let o = OccurrenceUid;
        let mut made = std::collections::BTreeSet::new();
        note_made(
            &mut made,
            &ComponentCopy {
                occurrences: HashMap::from([(o(5), o(15)), (o(6), o(6))]),
                ..ComponentCopy::default()
            },
        );
        note_made(
            &mut made,
            &ComponentCopy {
                occurrences: HashMap::from([(o(5), o(25))]),
                ..ComponentCopy::default()
            },
        );
        assert_eq!(made, std::collections::BTreeSet::from([o(15), o(25)]));
        // The path a whole copy left it on: the one no copy made.
        let shared = vec![vec![o(2), o(15)], vec![o(1), o(5)], vec![o(3), o(25)]];
        assert_eq!(original_path(shared, &made), Some(vec![o(1), o(5)]));
        // One path: the users take it as they did.
        assert_eq!(original_path(vec![vec![o(1), o(5)]], &made), None);
        // Placed twice in the file (no copy made either path): nothing
        // tells them apart, as before.
        assert_eq!(
            original_path(vec![vec![o(1), o(5)], vec![o(4), o(5)]], &made),
            None
        );
        // Every path through a copy's occurrence: none is the original.
        assert_eq!(
            original_path(vec![vec![o(2), o(15)], vec![o(3), o(25)]], &made),
            None
        );
    }

    #[test]
    fn a_copy_of_a_copy_maps_the_document_to_its_own_or_the_shared_ones() {
        let first = ComponentCopy {
            occurrences: HashMap::from([
                (OccurrenceUid(1), OccurrenceUid(11)),
                (OccurrenceUid(2), OccurrenceUid(12)),
            ]),
            features: HashMap::from([
                (FeatureUid(1), FeatureUid(21)),
                (FeatureUid(2), FeatureUid(22)),
            ]),
            ..ComponentCopy::default()
        };
        // The level copied the first occurrence and feature, shared the
        // others.
        let level = ComponentCopy {
            occurrences: HashMap::from([(OccurrenceUid(11), OccurrenceUid(31))]),
            features: HashMap::from([(FeatureUid(21), FeatureUid(41))]),
            ..ComponentCopy::default()
        };
        let made = through(&first, &level);
        assert_eq!(made.occurrences[&OccurrenceUid(1)], OccurrenceUid(31));
        assert_eq!(made.occurrences[&OccurrenceUid(2)], OccurrenceUid(12));
        assert_eq!(made.features[&FeatureUid(1)], FeatureUid(41));
        assert_eq!(made.features[&FeatureUid(2)], FeatureUid(22));
    }

    #[test]
    fn a_captured_positions_components_are_placed_in_one_step() {
        // (mitcad#5920) Two holders with a pin each: one captured position
        // places both pins, a feature in each holder, one step of the
        // design.
        use mitcad_model::testing::MockKernel;
        let mut doc = Document::new(MockKernel::default());
        let mut placed: BTreeMap<ComponentUid, Vec<(OccurrenceUid, Transform)>> = BTreeMap::new();
        for (x, name) in [(0.0, "Left"), (100.0, "Right")] {
            let (holder, _) = doc
                .add_component(
                    Some(name),
                    ComponentUid::ROOT,
                    Transform::translation([x, 0.0, 0.0]),
                )
                .unwrap();
            let (_, pin) = doc
                .add_component(Some("Pin"), holder, Transform::IDENTITY)
                .unwrap();
            placed.insert(
                holder,
                vec![(pin, Transform::translation([0.0, 0.0, x + 7.0]))],
            );
        }
        let (depth, recomputes) = (doc.undo_depth(), doc.recompute_count());
        let mut out = LinkOutcome::default();
        let (added, left_out) = capture_inside(&mut doc, &placed, Some("Position1"), &mut out);
        assert!(left_out.is_empty(), "{left_out:?}");
        assert_eq!(out.positions, 2);
        assert_eq!(doc.undo_depth(), depth + 1);
        assert_eq!(doc.recompute_count(), recomputes + 1);
        let holders: Vec<ComponentUid> = added
            .iter()
            .map(|f| doc.feature(*f).unwrap().component)
            .collect();
        assert_eq!(holders, placed.keys().copied().collect::<Vec<_>>());
        for (pin, there) in placed.values().flatten() {
            assert_eq!(doc.placement(*pin), Some(*there));
        }
    }

    #[test]
    fn a_refused_components_positions_leave_the_others_in_one_step() {
        // (mitcad#6475) Forty holders with a pin each; the positions of one
        // list its pin twice, which no captured position takes: they are
        // left out with why, and the others still come in as one step with
        // one recompute (each came in as a step of its own then).
        use mitcad_model::testing::MockKernel;
        const HOLDERS: usize = 40;
        const REFUSED: usize = 17;
        let mut doc = Document::new(MockKernel::default());
        let mut placed: BTreeMap<ComponentUid, Vec<(OccurrenceUid, Transform)>> = BTreeMap::new();
        for k in 0..HOLDERS {
            let (holder, _) = doc
                .add_component(None, ComponentUid::ROOT, Transform::IDENTITY)
                .unwrap();
            let (_, pin) = doc
                .add_component(None, holder, Transform::IDENTITY)
                .unwrap();
            let there = Transform::translation([0.0, 0.0, k as f64 + 1.0]);
            let times = if k == REFUSED { 2 } else { 1 };
            placed.insert(holder, vec![(pin, there); times]);
        }
        let (depth, recomputes) = (doc.undo_depth(), doc.recompute_count());
        let mut out = LinkOutcome::default();
        let (added, left_out) = capture_inside(&mut doc, &placed, Some("Position1"), &mut out);
        assert_eq!(added.len(), HOLDERS - 1);
        assert_eq!(out.positions, HOLDERS - 1);
        assert_eq!(left_out.len(), 2, "{left_out:?}");
        assert!(
            left_out.iter().all(|e| e.contains("more than once")),
            "{left_out:?}"
        );
        assert_eq!(doc.undo_depth(), depth + 1);
        assert_eq!(doc.recompute_count(), recomputes + 1);
        for list in placed.values() {
            let (pin, there) = list[0];
            let expected = if list.len() == 1 {
                there
            } else {
                Transform::IDENTITY
            };
            assert_eq!(doc.placement(pin), Some(expected));
        }
    }
}
