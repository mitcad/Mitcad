// SPDX-License-Identifier: MIT
//! Copies of components with their history (F6): Paste New, and inserting
//! a copy of another design file. The copied features get new uids and
//! keep their source's names, generated ones too (mitcad#3831: a feature's
//! name carries no mark of being chosen; names may be shared, and lookups
//! by name refuse a shared one, see `feature_names`); references among
//! them follow (feature and body ids,
//! topological names, occurrences), their own parameters are copied with
//! their expressions, and other parameters are shared (the same document)
//! or brought along by name (another file).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

use serde_json::Value;

use super::{ComponentCopy, DocState, ModelError, invalid};
use crate::appearance::{self, ImageData, Texture};
use crate::assembly::{Assembly, Occurrence};
use crate::expr::ParamSpec;
use crate::features::{
    ChamferSizeDef, CombineTool, FeatureDef, FeatureEntry, FilletSizeDef, OccurrencePath,
};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::library::{LibraryRequest, LinkResolver};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::topo::{
    CurveId, EdgeName, FaceBoundaryRef, FaceName, RegionKey, RoleKey, SegmentKey, TopoName,
    VertexName,
};
use crate::transform::Transform;

/// Marks a parameter in the JSON form of a copied definition.
pub(super) const PARAM: char = '\u{1}';

pub(super) struct CopiedParameters {
    pub(super) ids: HashMap<ParamId, ParamId>,
    names: HashMap<String, String>,
    tables: HashMap<String, String>,
}

impl CopiedParameters {
    pub(super) fn expression(&self, text: &str) -> String {
        let Ok(expr) = crate::expr::Expr::parse(text) else {
            return text.to_owned();
        };
        super::tables::rename_tables_in(&rename_references(text, &expr, &self.names), &self.tables)
    }
}

/// Appearance definitions are shared within a document. Copies from
/// elsewhere keep image paths tied to the source, never the target file.
pub(crate) enum CopySource<'a> {
    SameDocument,
    Document(Option<&'a Path>),
    Library {
        resolver: &'a dyn LinkResolver,
        request: &'a LibraryRequest,
    },
}

impl CopySource<'_> {
    /// Each image of the set (the base colour and the other maps,
    /// mitcad#313) that is a file: an absolute path from another design,
    /// embedded from a library.
    pub(super) fn texture(&self, texture: &mut Texture) -> Result<(), ModelError> {
        for slot in texture.slots_mut() {
            if slot.data.is_none() {
                self.image(slot.path, slot.data)?;
            }
        }
        Ok(())
    }

    fn image(
        &self,
        image_path: &mut String,
        data: &mut Option<ImageData>,
    ) -> Result<(), ModelError> {
        match self {
            Self::SameDocument => {}
            Self::Document(directory) => {
                let path = Path::new(image_path.as_str());
                if path.is_relative() {
                    let directory = directory.ok_or_else(|| {
                        invalid(format!(
                            "cannot copy relative texture {image_path}: save the source design \
                             first, or use an absolute path or an embedded image"
                        ))
                    })?;
                    let path = directory.join(path);
                    *image_path = std::path::absolute(&path)
                        .map_err(|e| {
                            invalid(format!("cannot resolve texture {}: {e}", path.display()))
                        })?
                        .to_string_lossy()
                        .into_owned();
                }
            }
            Self::Library { resolver, request } => {
                let bytes = resolver
                    .library_texture(request, image_path)
                    .map_err(invalid)?;
                if bytes.len() > appearance::MAX_EMBEDDED_IMAGE {
                    return Err(invalid("the library texture image is too large to embed"));
                }
                if appearance::image_format(&bytes).is_none() {
                    return Err(invalid("the library texture image is no PNG or JPEG file"));
                }
                *data = Some(ImageData::from_bytes(&bytes));
            }
        }
        Ok(())
    }
}

impl DocState {
    /// The light bulbs of the copied sketches and construction features
    /// (mitcad#2449): a copy is shown or hidden as its source is. Only a
    /// light bulb that differs from the copy's default is kept, as
    /// [`Document::set_feature_visible`](super::Document::set_feature_visible)
    /// keeps them: a sketch is used in the copy as in its source (its
    /// consumers are copied with it), unless a feature outside the copy
    /// used it, and then the copy follows its default. Before, the copies
    /// of another document's design (the `.f3d` import's components of
    /// other documents) showed every sketch that document hides and no
    /// feature uses. The display sizes of copied planes and axes come
    /// along too (mitcad#1748).
    pub(super) fn copy_light_bulbs(
        &mut self,
        source: &DocState,
        uids: &HashMap<FeatureUid, FeatureUid>,
    ) {
        let mut sizes: Vec<(FeatureUid, f64)> = source
            .datum_display_sizes
            .iter()
            .filter_map(|(uid, size)| uids.get(uid).map(|copy| (*copy, *size)))
            .collect();
        sizes.sort_by_key(|(uid, _)| *uid);
        self.datum_display_sizes.extend(sizes);
        // Keep Screen Size comes along with them (mitcad#4634).
        let screen: Vec<FeatureUid> = source
            .datum_screen_sizes
            .iter()
            .filter_map(|uid| uids.get(uid).copied())
            .collect();
        self.datum_screen_sizes.extend(screen);
        let mut bulbs: Vec<(FeatureUid, bool)> = source
            .feature_visibility
            .iter()
            .filter_map(|(uid, on)| uids.get(uid).map(|copy| (*copy, *on)))
            .collect();
        if bulbs.is_empty() {
            return;
        }
        bulbs.sort_by_key(|(uid, _)| *uid);
        let used = self.used_sketches();
        for (uid, on) in bulbs {
            let Some(entry) = self.entry(uid) else {
                continue;
            };
            if Self::shown_by_default(entry, &used) != on {
                self.feature_visibility.insert(uid, on);
            }
        }
    }

    /// The eyes of the copied components' Bodies, Sketches and
    /// Construction folders (mitcad#2966): a copy's folder is hidden where
    /// its source's is, as its light bulbs follow the source's
    /// ([`DocState::copy_light_bulbs`]); what the destination component
    /// hides already stays hidden. The Annotations folder stays the root's.
    /// Before, the `.f3d` import's components of other documents showed
    /// the sketches of a component whose Sketches folder that document
    /// hides.
    pub(super) fn copy_folder_eyes(
        &mut self,
        source: &DocState,
        copied: &BTreeMap<ComponentUid, ComponentUid>,
    ) {
        for (component, copy) in copied {
            let Some(hidden) = source.display.folders.get(component) else {
                continue;
            };
            let mut eyes = self.display.folders.get(copy).copied().unwrap_or_default();
            eyes.bodies |= hidden.bodies;
            eyes.sketches |= hidden.sketches;
            eyes.construction |= hidden.construction;
            if !eyes.is_default() {
                self.display.folders.insert(*copy, eyes);
            }
        }
    }

    /// The library source of another document's derived part (mitcad#2676),
    /// brought into this one: a source this design already has with the
    /// same library record, design and `build` is used, else the source is
    /// added under the next free id. Its id here; a source the other
    /// document lacks keeps its id (the part fails here as it does there).
    /// Before, Insert Component as a copy of a design whose components are
    /// derived parts (a frame's profiles) left their sources behind: the
    /// parts failed and the design could not be opened again once saved.
    fn bring_library_source(
        &mut self,
        source: &DocState,
        id: crate::build::SourceId,
    ) -> crate::build::SourceId {
        let Some(wanted) = source.library_sources.get(id) else {
            return id;
        };
        // A section of a sketch of the other design (mitcad#5762) comes as
        // the shape it has there: its sketch is not in this design, and a
        // sketch here that has the same uid is another one.
        let mut wanted = wanted.clone();
        wanted.section = None;
        let same = self.library_sources.iter().find(|s| {
            s.section.is_none()
                && s.library == wanted.library
                && s.name == wanted.name
                && s.standard == wanted.standard
                && s.design == wanted.design
                && s.build == wanted.build
                && s.supplier == wanted.supplier
                && s.part_number == wanted.part_number
                && s.supplier_url == wanted.supplier_url
        });
        if let Some(same) = same.map(|s| s.id) {
            // The rows' standards and articles, when that one was saved
            // without them (mitcad#6281, mitcad#6298).
            wanted.id = same;
            self.library_sources.keep(&wanted);
            return same;
        }
        let mut added = wanted;
        added.id = self.library_sources.next_id();
        let new = added.id;
        self.library_sources.0.push(added);
        new
    }

    /// Adds a feature with resolved values at the marker: checked, and a
    /// new-component operation makes its component, placed in the
    /// feature's own. Returns the component it made.
    pub(crate) fn insert_resolved(
        &mut self,
        entry: FeatureEntry,
    ) -> Result<Option<ComponentUid>, ModelError> {
        let position = self.marker;
        self.check_feature(position, &entry)
            .map_err(ModelError::Invalid)?;
        let made = entry.def.info().new_component().then(|| {
            // Named after what it makes where the feature says (mitcad#577).
            let name = self.made_component_name(&entry.def);
            let made = self.assembly.create(name.as_deref(), Some(entry.uid));
            self.assembly
                .place(made, entry.component, Transform::IDENTITY);
            made
        });
        let uid = entry.uid;
        self.features.insert(position, Arc::new(entry));
        self.marker += 1;
        self.sync_point_pattern(uid)?;
        Ok(made)
    }

    /// Copies the component at `source_path` of `source` (this document's
    /// state before the copy with `SameDocument`, else another file's)
    /// with its features before the marker, the components placed in it and their
    /// occurrences, at the marker. `into` is already placed in the
    /// destination assembly. With `maker` (the same document only), the
    /// feature that made the source component is copied too and owns
    /// `into`. An empty source path copies another file's root component.
    /// Returns `into` and the copied occurrences and features (the
    /// source's, each with its copy).
    pub(crate) fn copy_component_mapped(
        &mut self,
        source: &DocState,
        source_path: &[OccurrenceUid],
        into: ComponentUid,
        maker: Option<FeatureUid>,
        origin: CopySource<'_>,
    ) -> Result<(ComponentUid, ComponentCopy), ModelError> {
        self.copy_component_overriding(source, source_path, into, maker, origin, &HashMap::new())
    }

    /// [`DocState::copy_component_mapped`] with `overrides`: parameters of
    /// the source (by id) that are not copied but stand for parameters of
    /// this design, which the copied features and expressions use instead
    /// (Convert to Features, mitcad#1815: a derived part's length).
    pub(crate) fn copy_component_overriding(
        &mut self,
        source: &DocState,
        source_path: &[OccurrenceUid],
        into: ComponentUid,
        maker: Option<FeatureUid>,
        origin: CopySource<'_>,
        overrides: &HashMap<ParamId, ParamId>,
    ) -> Result<(ComponentUid, ComponentCopy), ModelError> {
        self.copy_component_sharing(
            source,
            source_path,
            into,
            maker,
            origin,
            overrides,
            &BTreeSet::new(),
        )
    }

    /// [`DocState::copy_component_overriding`] that leaves the components
    /// of `shared` (placed somewhere below the copied component, in this
    /// same document) and everything placed in them uncopied
    /// (mitcad#4905): the copied occurrences that place one of them place
    /// it itself, and references into them keep their occurrences, bodies
    /// and names. The caller makes sure nothing in them depends on where
    /// they are placed ([`Document::make_unique_sharing`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn copy_component_sharing(
        &mut self,
        source: &DocState,
        source_path: &[OccurrenceUid],
        into: ComponentUid,
        maker: Option<FeatureUid>,
        origin: CopySource<'_>,
        overrides: &HashMap<ParamId, ParamId>,
        shared: &BTreeSet<ComponentUid>,
    ) -> Result<(ComponentUid, ComponentCopy), ModelError> {
        let same_document = matches!(origin, CopySource::SameDocument);
        if !shared.is_empty() && !same_document {
            return Err(invalid(
                "only a copy within the same design can share the components below it",
            ));
        }
        let a = &source.assembly;
        let from =
            crate::joints::path_component(a, ComponentUid::ROOT, source_path).map_err(invalid)?;
        // The shared components with everything placed in them: what the
        // copy places as it is.
        let mut kept: BTreeSet<ComponentUid> = BTreeSet::new();
        let mut todo: Vec<ComponentUid> = shared.iter().copied().filter(|c| *c != from).collect();
        while let Some(c) = todo.pop() {
            if kept.insert(c) {
                todo.extend(a.children(c).map(|o| o.component));
            }
        }
        let kept_occurrence = |o: OccurrenceUid| {
            a.occurrence(o)
                .is_some_and(|o| kept.contains(&o.parent))
                .then_some(o)
        };
        let kept_feature = |uid: FeatureUid| {
            source
                .entry(uid)
                .is_some_and(|f| kept.contains(&f.component))
                .then_some(uid)
        };
        let before_marker: BTreeSet<_> = source.features[..source.marker]
            .iter()
            .map(|f| f.uid)
            .collect();
        let copy_occurrence = |o: &Occurrence| {
            o.pattern
                .as_ref()
                .is_none_or(|p| before_marker.contains(&p.feature))
        };
        // The components to copy: `from` and everything placed in it.
        let mut inside = BTreeSet::from([from]);
        let mut todo = vec![from];
        while let Some(c) = todo.pop() {
            for o in a.children(c) {
                if !copy_occurrence(o) || kept.contains(&o.component) {
                    continue;
                }
                if inside.insert(o.component) {
                    todo.push(o.component);
                }
            }
        }
        let rule_dependencies: BTreeSet<_> = source.features[..source.marker]
            .iter()
            .filter(|f| inside.contains(&f.component) || Some(f.uid) == maker)
            .filter_map(|f| match &f.def {
                FeatureDef::SheetFace(d) => Some(d.rules),
                FeatureDef::SheetContour(d) => Some(d.rules),
                FeatureDef::SheetConvert(d) => Some(d.rules),
                FeatureDef::SheetLoftedFlange(d) => Some(d.rules),
                FeatureDef::SheetContourRoll(d) => Some(d.rules),
                // A Bump Bending's profile (mitcad#5823).
                FeatureDef::SheetBumpBend(d) => d.rules,
                _ => None,
            })
            .collect();
        let features: Vec<&FeatureEntry> = source.features[..source.marker]
            .iter()
            .filter(|f| {
                inside.contains(&f.component)
                    || Some(f.uid) == maker
                    || rule_dependencies.contains(&f.uid)
            })
            .map(|f| &**f)
            .collect();
        let mut uids: HashMap<FeatureUid, FeatureUid> = HashMap::new();
        for f in &features {
            uids.insert(f.uid, self.new_uid());
        }
        // The occurrences copied: those placed in a copied component.
        let copied_occurrences: BTreeSet<OccurrenceUid> = a
            .occurrences
            .iter()
            .filter(|o| inside.contains(&o.parent) && copy_occurrence(o))
            .map(|o| o.uid)
            .collect();
        let params = self.copy_parameters(
            source,
            &features,
            &uids,
            &copied_occurrences,
            same_document,
            overrides,
        )?;

        let mut components: BTreeMap<ComponentUid, ComponentUid> = BTreeMap::new();
        components.insert(from, into);
        if let Some(maker) = maker.and_then(|m| source.entry(m)) {
            components.insert(maker.component, maker.component);
        }
        // Make the whole assembly before validating features: links and
        // joints must already be able to resolve their copied occurrences.
        for c in &inside {
            if !components.contains_key(c) {
                let name = self.free_component_name(&a.name(*c));
                components.insert(*c, self.assembly.create(Some(&name), None));
            }
            if let Some(copy) = self.assembly.component_mut(components[c]) {
                copy.created_by = a
                    .component(*c)
                    .and_then(|d| d.created_by)
                    .and_then(|f| uids.get(&f).copied());
                // A copy keeps the policy; another design's root gives its
                // own (mitcad#220).
                copy.policy = a.policy(*c);
                // A part converted to features keeps its listing (mitcad#1815).
                copy.listed = a.component(*c).and_then(|d| d.listed.clone());
                // The empty component of a missing file stays one
                // (mitcad#2658).
                copy.missing_file = a.component(*c).and_then(|d| d.missing_file.clone());
                // Its chosen color (mitcad#3134).
                copy.color = a.component(*c).and_then(|d| d.color);
                // The purchased items its design gave it, or those its
                // options give (mitcad#2941); another design's root's are
                // given by the insert that copies it.
                copy.purchased = if *c == from && (c.is_root() || !same_document) {
                    Vec::new()
                } else {
                    source.purchased_rows_of(*c)
                };
            }
        }
        let mut occurrences: HashMap<OccurrenceUid, OccurrenceUid> = HashMap::new();
        for o in a
            .occurrences
            .iter()
            .filter(|o| inside.contains(&o.parent) && copy_occurrence(o))
        {
            // A shared component is placed itself (mitcad#4905).
            let placed = components.get(&o.component).copied().unwrap_or(o.component);
            let target = self
                .assembly
                .place(placed, components[&o.parent], o.transform);
            let placed = self.assembly.occurrence_mut(target).expect("placed");
            set_flags(placed, o);
            occurrences.insert(o.uid, target);
        }
        // A flexible one stays flexible, its own joint values those of the
        // copied joints (mitcad#1805), its kept placements those of the
        // copied parts (mitcad#2016).
        for (o, target) in &occurrences {
            if let Some(flex) = a.occurrence(*o).and_then(|o| o.flexible.as_ref()) {
                // (What is inside a shared component stays as it is.)
                let flex = flex.remapped(
                    &|uid| uids.get(&uid).copied().or_else(|| kept_feature(uid)),
                    &|o| occurrences.get(&o).copied().or_else(|| kept_occurrence(o)),
                );
                self.assembly
                    .occurrence_mut(*target)
                    .expect("placed")
                    .flexible = Some(flex);
            }
        }
        // Their properties, and the bodies' of the copied features
        // (mitcad#496): another design's root gives its own to `into`.
        self.copy_properties(source, &components, &occurrences, &uids);
        // The copied components' drawings come along (mitcad#707).
        let copied: BTreeMap<ComponentUid, ComponentUid> = components
            .iter()
            .filter(|(c, _)| inside.contains(*c))
            .map(|(c, copy)| (*c, *copy))
            .collect();
        self.copy_drawings(source, &copied, &occurrences, &uids);
        let prefix = crate::links::first_path(&self.assembly, into, None).map_err(invalid)?;

        // The features, in timeline order, checked only after all their
        // reference names and occurrence paths have been mapped.
        for f in &features {
            // Rule dependencies can be outside the copied component subtree.
            // Their independent copies precede consumers in this component.
            let component = components.get(&f.component).copied().unwrap_or(into);
            let mut def = copy_def(&f.def, &params.ids, &uids)?;
            // Another document's derived part brings its source (mitcad#2676).
            if !same_document && let FeatureDef::DerivedPart(part) = &mut def {
                part.source = self.bring_library_source(source, part.source);
            }
            let references = CopyReferences {
                source: a,
                destination: &self.assembly,
                source_path,
                prefix: &prefix,
                occurrences: &occurrences,
                uids: &uids,
                same_document,
                before: &self.features[..self.marker],
                kept: &kept,
            };
            references.links(&mut def, &f.def, component)?;
            match &mut def {
                // Root-relative paths were already mapped by links().
                FeatureDef::PatternAtPoints(_) => {}
                FeatureDef::MoveOccurrence(m) => {
                    for o in &mut m.occurrences {
                        *o = occurrences.get(o).copied().unwrap_or(*o);
                    }
                }
                FeatureDef::CapturePosition(c) => {
                    for p in &mut c.positions {
                        p.occurrence = occurrences
                            .get(&p.occurrence)
                            .copied()
                            .unwrap_or(p.occurrence);
                    }
                }
                // Joints between occurrences (mitcad#55).
                def => {
                    crate::joints::remap_occurrences(def, &|o| {
                        occurrences.get(&o).copied().unwrap_or(o)
                    });
                }
            }
            let entry = FeatureEntry {
                uid: uids[&f.uid],
                // The source's name, as it is (mitcad#3831).
                name: f.name.clone(),
                suppressed: f.suppressed,
                component,
                def,
            };
            self.check_feature(self.marker, &entry)
                .map_err(|e| invalid(format!("copy of {}: {e}", f.name)))?;
            // Components and placements, including ones made by these
            // features, were created above; insert_resolved would make
            // them a second time.
            if let (FeatureDef::PatternAtPoints(original), FeatureDef::PatternAtPoints(copy)) =
                (&f.def, &entry.def)
                && let (
                    crate::features::PatternObjects::Components {
                        occurrences: sources,
                    },
                    crate::features::PatternObjects::Components {
                        occurrences: mapped,
                    },
                ) = (&original.objects, &copy.objects)
            {
                for o in &a.occurrences {
                    let Some(instance) = o.pattern.as_ref().filter(|p| p.feature == f.uid) else {
                        continue;
                    };
                    let Some(target) = occurrences.get(&o.uid) else {
                        continue;
                    };
                    let source_index = sources
                        .iter()
                        .position(|p| *p == instance.source)
                        .ok_or_else(|| invalid("pattern source ownership is inconsistent"))?;
                    let target_index = original
                        .targets
                        .iter()
                        .position(|p| instance.target.as_ref() == Some(p))
                        .ok_or_else(|| invalid("pattern target ownership is inconsistent"))?;
                    self.assembly
                        .occurrence_mut(*target)
                        .expect("copied")
                        .pattern = Some(crate::features::point_pattern::PatternInstance {
                        feature: entry.uid,
                        source: mapped[source_index].clone(),
                        target: Some(copy.targets[target_index].clone()),
                        step: None,
                    });
                }
            }
            self.features.insert(self.marker, Arc::new(entry));
            self.marker += 1;
        }
        for (uid, expression) in &source.bindings.suppressed_when {
            if let Some(copied) = uids.get(uid) {
                self.bindings
                    .suppressed_when
                    .insert(*copied, params.expression(expression));
            }
        }
        // An occurrence shown by a condition keeps it (mitcad#2695).
        for (uid, expression) in &source.bindings.occurrence_visible_when {
            if let Some(copied) = occurrences.get(uid) {
                self.bindings
                    .occurrence_visible_when
                    .insert(*copied, params.expression(expression));
            }
        }
        self.copy_light_bulbs(source, &uids);
        // The copied components' folder eyes (mitcad#2966).
        self.copy_folder_eyes(source, &copied);
        // Import only appearances used by copied bodies/faces. Existing
        // target definitions stay unchanged even when ids or names collide.
        let appearances = if same_document {
            BTreeMap::new()
        } else {
            self.copy_appearances(source, &uids, &origin)?
        };
        // Materials the copied bodies and components name (mitcad#640),
        // brought from another document; a target's own of the same id
        // and other fields stays, the copy gets another id.
        let materials = if same_document {
            BTreeMap::new()
        } else {
            let needed: BTreeSet<String> = source
                .body_attributes
                .iter()
                .filter(|(body, _)| uids.contains_key(&body.feature))
                .flat_map(|(_, a)| {
                    // Its faces' filament materials too (mitcad#5758).
                    a.material
                        .iter()
                        .chain(a.face_materials.values())
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .chain(
                    inside
                        .iter()
                        .filter_map(|c| source.component_materials.get(c).cloned()),
                )
                .collect();
            self.copy_materials(source, &needed, into.is_root())
        };
        for c in &inside {
            if let Some(id) = source.component_materials.get(c) {
                let id = materials.get(id).cloned().unwrap_or_else(|| id.clone());
                self.component_materials.insert(components[c], id);
                // Its appearance (mitcad#1055), when the target has it.
                if let Some(look) = source.component_appearances.get(c) {
                    let look = appearances
                        .get(look)
                        .cloned()
                        .unwrap_or_else(|| look.clone());
                    if self.look(&look).is_some() {
                        self.component_appearances.insert(components[c], look);
                    }
                }
            }
        }
        // Body attributes follow the bodies, face appearances their faces.
        let text: HashMap<String, String> = uids
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let attributes: Vec<_> = source
            .body_attributes
            .iter()
            .filter_map(|(body, attributes)| {
                let feature = uids.get(&body.feature)?;
                let mut attributes = attributes.clone();
                if let Some(id) = attributes.appearance.as_mut()
                    && let Some(mapped) = appearances.get(id)
                {
                    *id = mapped.clone();
                }
                if let Some(id) = attributes.material.as_mut()
                    && let Some(mapped) = materials.get(id)
                {
                    *id = mapped.clone();
                }
                attributes.face_appearances = attributes
                    .face_appearances
                    .into_iter()
                    .map(|(face, appearance)| {
                        let mapped = appearances.get(&appearance).cloned().unwrap_or(appearance);
                        (remap_reference(&face, &text), mapped)
                    })
                    .collect();
                // The faces' filament materials (mitcad#5758).
                attributes.face_materials = attributes
                    .face_materials
                    .into_iter()
                    .map(|(face, material)| {
                        let mapped = materials.get(&material).cloned().unwrap_or(material);
                        (remap_reference(&face, &text), mapped)
                    })
                    .collect();
                for expression in [
                    &mut attributes.appearance_expr,
                    &mut attributes.material_expr,
                    &mut attributes.visible_when,
                ]
                .into_iter()
                .flatten()
                {
                    *expression = params.expression(expression);
                }
                attributes.face_appearance_exprs = attributes
                    .face_appearance_exprs
                    .into_iter()
                    .map(|(face, expression)| {
                        (
                            remap_reference(&face, &text),
                            params.expression(&expression),
                        )
                    })
                    .collect();
                attributes.print_bed_face = attributes
                    .print_bed_face
                    .map(|face| remap_reference(&face, &text));
                // The faces of its print appearance (mitcad#6169).
                attributes.print_appearance = attributes
                    .print_appearance
                    .map(|print| print.renamed(|face| Some(remap_reference(face, &text))));
                Some((BodyUid::new(*feature, body.index), attributes))
            })
            .collect();
        self.body_attributes.extend(attributes);
        // Appearances that follow features' faces (mitcad#5754) follow the
        // copied features.
        for (feature, look) in &source.feature_appearances {
            if let Some(copied) = uids.get(feature) {
                let look = appearances
                    .get(look)
                    .cloned()
                    .unwrap_or_else(|| look.clone());
                self.feature_appearances.insert(*copied, look);
            }
        }
        // Flat Pattern items follow their sheet bodies, split pieces
        // (`F<cut>.b<k>`) included, with the fixed panel's feature mapped
        // (mitcad#125).
        let flat_patterns: Vec<_> = source
            .flat_patterns
            .iter()
            .filter_map(|(body, def)| {
                let feature = uids.get(&body.feature)?;
                let mut def = def.clone();
                if let Some(panel) = uids.get(&def.stationary.feature) {
                    def.stationary.feature = *panel;
                }
                // Its bend order with the bends' features mapped likewise
                // (mitcad#3124).
                for bend in &mut def.bend_order {
                    if let Some(copied) = uids.get(&bend.feature) {
                        bend.feature = *copied;
                    }
                }
                Some((BodyUid::new(*feature, body.index), def))
            })
            .collect();
        self.flat_patterns.extend(flat_patterns);
        Ok((
            into,
            ComponentCopy {
                occurrences,
                features: uids,
                parameters: params.ids,
                results: super::CopiedResults::default(),
            },
        ))
    }

    fn copy_appearances(
        &mut self,
        source: &DocState,
        uids: &HashMap<FeatureUid, FeatureUid>,
        origin: &CopySource<'_>,
    ) -> Result<BTreeMap<String, String>, ModelError> {
        let mut needed: BTreeSet<&str> = source
            .body_attributes
            .iter()
            .filter(|(body, _)| uids.contains_key(&body.feature))
            .flat_map(|(_, attributes)| {
                attributes
                    .appearance
                    .iter()
                    .chain(attributes.face_appearances.values())
                    .map(String::as_str)
            })
            .collect();
        // And those of the copied features' faces (mitcad#5754).
        needed.extend(
            source
                .feature_appearances
                .iter()
                .filter(|(feature, _)| uids.contains_key(feature))
                .map(|(_, look)| look.as_str()),
        );
        let mut ids: BTreeSet<String> = appearance::library()
            .iter()
            .chain(&self.appearances)
            .map(|a| a.id.clone())
            .collect();
        // Undefined target ids must remain undefined too: importing a
        // definition with that id must not recolour an existing body.
        ids.extend(self.body_attributes.values().flat_map(|attributes| {
            attributes
                .appearance
                .iter()
                .chain(attributes.face_appearances.values())
                .cloned()
        }));
        let mut names: BTreeSet<String> = appearance::library()
            .iter()
            .chain(&self.appearances)
            .map(|a| a.name.clone())
            .collect();
        let mut mapped = BTreeMap::new();
        // Images the target embeds already are shared, not copied (mitcad#313).
        let mut images = appearance::embedded_images(&self.appearances);
        for id in needed {
            if appearance::library_appearance(id).is_some() {
                continue;
            }
            let new_id = std::iter::once(id.to_owned())
                .chain((1..).map(|n| format!("{id}_{n}")))
                .find(|id| ids.insert(id.clone()))
                .expect("an unused appearance id exists");
            // Older/imported designs may keep an unknown appearance id.
            // Keep it unresolved instead of binding to a target definition.
            if let Some(appearance) = source.appearances.iter().find(|a| a.id == id) {
                // One brought from the same source before (by a link or an
                // earlier copy, mitcad#1921): equal but for its id and a
                // numbered name. It is found again, not copied a second time.
                let mut resolved = appearance.clone();
                if let Some(texture) = resolved.texture.as_mut() {
                    origin.texture(texture)?;
                }
                let same = |a: &appearance::Appearance| {
                    let mut other = resolved.clone();
                    other.id = a.id.clone();
                    other.name = a.name.clone();
                    *a == other && super::linked_looks::numbered_from(&a.name, &resolved.name)
                };
                if let Some(found) = self.appearances.iter().find(|a| same(a)) {
                    ids.remove(&new_id);
                    mapped.insert(id.to_owned(), found.id.clone());
                    continue;
                }
                let mut copy = resolved;
                copy.id = new_id.clone();
                copy.name = std::iter::once(copy.name.clone())
                    .chain((1..).map(|n| format!("{} ({n})", appearance.name)))
                    .find(|name| names.insert(name.clone()))
                    .expect("an unused appearance name exists");
                if let Some(texture) = copy.texture.as_mut() {
                    appearance::share_images(texture, &mut images);
                }
                self.appearances.push(copy);
            }
            mapped.insert(id.to_owned(), new_id);
        }
        Ok(mapped)
    }

    /// The parameters the copied features use: their own ones copied with
    /// their expressions (the names they refer to follow), others shared
    /// in the same document or brought from another by name.
    pub(super) fn copy_parameters(
        &mut self,
        source: &DocState,
        features: &[&FeatureEntry],
        uids: &HashMap<FeatureUid, FeatureUid>,
        occurrences: &BTreeSet<OccurrenceUid>,
        same_document: bool,
        overrides: &HashMap<ParamId, ParamId>,
    ) -> Result<CopiedParameters, ModelError> {
        let table = source.parameters.table();
        let binding_exprs: Vec<_> = source
            .body_attributes
            .iter()
            .filter(|(body, _)| uids.contains_key(&body.feature))
            .flat_map(|(_, attributes)| {
                attributes
                    .appearance_expr
                    .iter()
                    .chain(&attributes.material_expr)
                    .chain(&attributes.visible_when)
                    .chain(attributes.face_appearance_exprs.values())
            })
            .chain(
                source
                    .bindings
                    .suppressed_when
                    .iter()
                    .filter(|(uid, _)| uids.contains_key(uid))
                    .map(|(_, expression)| expression),
            )
            // The copied occurrences' visibility conditions (mitcad#2695).
            .chain(
                source
                    .bindings
                    .occurrence_visible_when
                    .iter()
                    .filter(|(uid, _)| occurrences.contains(uid))
                    .map(|(_, expression)| expression),
            )
            // The options of a design linked with its components that a
            // copied occurrence places, which may be bound to parameters
            // of this design (mitcad#2695): those parameters come along, so
            // that a component saved as a design reads its link in the
            // same values (mitcad#2781).
            .chain(
                occurrences
                    .iter()
                    .filter_map(|uid| source.assembly.occurrence(*uid))
                    .filter_map(|o| source.assembly.component(o.component))
                    .filter_map(|c| c.link.as_ref()?.tree.as_ref()?.options.as_ref())
                    .flat_map(|options| options.parameters.values()),
            )
            .filter_map(|text| crate::expr::Expr::parse(text).ok())
            .collect();
        let mut independent: BTreeSet<ParamId> = features
            .iter()
            .filter(|f| matches!(f.def, FeatureDef::SheetRules(_)))
            .flat_map(|f| f.def.params())
            .collect();
        let mut rule_params: Vec<_> = independent.iter().copied().collect();
        while let Some(id) = rule_params.pop() {
            if let Some(p) = table.get(id) {
                for dependency in p.dependencies() {
                    if independent.insert(*dependency) {
                        rule_params.push(*dependency);
                    }
                }
            }
        }
        let mut needed: BTreeSet<ParamId> = features
            .iter()
            .flat_map(|f| f.def.params())
            .chain(
                binding_exprs
                    .iter()
                    .flat_map(|expr| expr.references())
                    .filter_map(|name| source.parameters.find(name)),
            )
            .collect();
        let mut todo: Vec<ParamId> = needed.iter().copied().collect();
        while let Some(id) = todo.pop() {
            // An overridden parameter is not copied, nor what it uses.
            if overrides.contains_key(&id) {
                continue;
            }
            if let Some(p) = table.get(id) {
                for d in p.dependencies() {
                    if needed.insert(*d) {
                        todo.push(*d);
                    }
                }
            }
        }
        // The tables the copied expressions look values up in come along
        // from another design (mitcad#667); in the same one they are shared.
        let tables = if same_document {
            HashMap::new()
        } else {
            let used: BTreeSet<&str> = needed
                .iter()
                .filter_map(|id| table.get(*id))
                .flat_map(|p| p.table_references())
                .chain(
                    binding_exprs
                        .iter()
                        .flat_map(|expr| expr.table_references()),
                )
                .map(|(t, _)| t)
                .collect();
            self.bring_tables(source, used)?
        };
        let mut map: HashMap<ParamId, ParamId> = HashMap::new();
        let mut names: HashMap<String, String> = HashMap::new();
        for (from, to) in overrides {
            map.insert(*from, *to);
            if let Some(p) = table.get(*from) {
                names.insert(p.name().to_owned(), self.parameters.name(*to));
            }
        }
        for id in table.evaluation_order() {
            if !needed.contains(&id) || overrides.contains_key(&id) {
                continue;
            }
            let p = table.get(id).expect("in the table");
            let owner = source
                .parameters
                .owner(id)
                .and_then(|o| uids.get(&o))
                .copied();
            if owner.is_none() && same_document && !independent.contains(&id) {
                map.insert(id, id);
                continue;
            }
            let name = if owner.is_some() && is_dimension_name(p.name()) {
                self.parameters.table().unused_name("d")
            } else {
                free_parameter_name(&self.parameters, p.name())
            };
            let expression = super::tables::rename_tables_in(
                &rename_references(p.expression(), p.expr(), &names),
                &tables,
            );
            // Dimensionless parameters can still use implicit lengths or
            // angles, and rounding uses default units too. Keep the source
            // context instead of reinterpreting the same expression here.
            let context = p
                .expression_context()
                .or_else(|| (!same_document).then_some(source.parameters.context()));
            // Its limits come along, their references renamed as the
            // expression's (mitcad#665).
            let mut limits = p.limits().clone();
            for text in [&mut limits.min, &mut limits.max, &mut limits.step]
                .into_iter()
                .flatten()
                .chain(limits.values.iter_mut().flatten())
            {
                if let Some((table, column)) = crate::configurations::column_reference(text) {
                    if let Some(new) = tables.get(table) {
                        *text = format!("{new}.{column}");
                    }
                } else if let Ok(expr) = crate::expr::Expr::parse(text) {
                    *text = super::tables::rename_tables_in(
                        &rename_references(text, &expr, &names),
                        &tables,
                    );
                }
            }
            let mut spec = ParamSpec::user(&name, &expression, p.unit())
                .with_comment(p.comment())
                .with_expression_context(context)
                .with_limits(limits);
            // A copied sketch's driven dimensions keep read-only references
            // (mitcad#231).
            if owner.is_some() && p.kind() == crate::expr::ParamKind::Reference {
                spec.kind = crate::expr::ParamKind::Reference;
            }
            let new = self
                .parameters
                .add(spec, owner)
                .map_err(|e| invalid(format!("parameter {}: {e}", p.name())))?;
            names.insert(p.name().to_owned(), name);
            map.insert(id, new);
        }
        Ok(CopiedParameters {
            ids: map,
            names,
            tables,
        })
    }
}

fn set_flags(target: &mut Occurrence, source: &Occurrence) {
    target.transform = source.transform;
    target.grounded = source.grounded;
    target.visible = source.visible;
    target.transparent = source.transparent;
}

/// `d12` and the like: dimension names, which copies number afresh.
fn is_dimension_name(name: &str) -> bool {
    name.strip_prefix('d')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// `name`, or `name_1`, `name_2`, ... the first one not in use.
fn free_parameter_name(parameters: &crate::parameters::Parameters, name: &str) -> String {
    std::iter::once(name.to_owned())
        .chain((1..).map(|k| format!("{name}_{k}")))
        .find(|n| {
            parameters.find(n).is_none()
                && !crate::expr::is_reserved_name(n)
                && !parameters.tables().is_some_and(|t| t.has_table(n))
        })
        .expect("a free name exists")
}

/// Reference mapping for geometry picked in assembly context. The same
/// component may also be placed outside the copied subtree: a link picked
/// there keeps both that occurrence and its original geometry ids.
struct CopyReferences<'a> {
    source: &'a Assembly,
    destination: &'a Assembly,
    source_path: &'a [OccurrenceUid],
    prefix: &'a [OccurrenceUid],
    occurrences: &'a HashMap<OccurrenceUid, OccurrenceUid>,
    uids: &'a HashMap<FeatureUid, FeatureUid>,
    same_document: bool,
    /// The destination's features before the one being copied.
    before: &'a [Arc<FeatureEntry>],
    /// The components the copy shares rather than copies, with everything
    /// placed in them (mitcad#4905): the occurrences placed in them stay
    /// on the copy's paths as they are.
    kept: &'a BTreeSet<ComponentUid>,
}

impl CopyReferences<'_> {
    /// The targets an automatic cut scope copied from another design keeps
    /// (mitcad#1667): its context, then the other copied components it
    /// could cut there, by path: those placed once, not linked, made
    /// before the cut, and not in `excluded` (the scope's excluded
    /// components, mapped).
    fn copied_targets(
        &self,
        context: &crate::features::extrude_scope::ComponentTarget,
        excluded: &[crate::features::extrude_scope::ComponentTarget],
    ) -> Vec<crate::features::extrude_scope::ComponentTarget> {
        use crate::features::extrude_scope::ComponentTarget;
        let d = self.destination;
        let mut copied: BTreeSet<ComponentUid> = self
            .occurrences
            .values()
            .filter_map(|o| d.occurrence(*o).map(|o| o.component))
            .collect();
        if let Ok(into) = crate::joints::path_component(d, ComponentUid::ROOT, self.prefix) {
            copied.insert(into);
        }
        let linked = |c: ComponentUid| d.component(c).is_some_and(|c| c.link.is_some());
        let mut targets: Vec<ComponentTarget> = copied
            .into_iter()
            .filter(|c| *c != context.component && !linked(*c))
            .filter(|c| {
                d.component(*c)
                    .and_then(|c| c.created_by)
                    .is_none_or(|creator| self.before.iter().any(|f| f.uid == creator))
            })
            .filter_map(|c| {
                let mut paths = d.paths_to(c);
                (paths.len() == 1).then(|| ComponentTarget {
                    component: c,
                    occurrence: OccurrencePath(paths.remove(0)),
                })
            })
            .filter(|t| {
                !excluded.contains(t)
                    && !t
                        .occurrence
                        .0
                        .iter()
                        .filter_map(|o| d.occurrence(*o))
                        .any(|o| linked(o.component))
            })
            .collect();
        targets.sort_by(|a, b| a.occurrence.0.cmp(&b.occurrence.0));
        std::iter::once(context.clone()).chain(targets).collect()
    }

    /// A cut scope of an Extrude, a Revolve or a Hole (mitcad#200;
    /// mitcad#2131, mitcad#2160) as the copy in `component` keeps it: its
    /// context the copy's component, its targets and excluded bodies in
    /// the copied subtree following the copy, the others as they were
    /// (refused when copied into another design).
    fn cut_scope(
        &self,
        original: &crate::features::extrude_scope::CutScope,
        component: ComponentUid,
    ) -> Result<crate::features::extrude_scope::CutScope, ModelError> {
        use crate::features::extrude_scope::{
            BodyTarget, ComponentTarget, MachinedFrame, TargetScope, place_gone,
        };
        // An exclusion of an occurrence the source does not have leaves
        // nothing alone there, so the copy goes without it (mitcad#6250).
        let mut kept = original.clone();
        kept.drop_exclusions_at(&|path| place_gone(self.source, path));
        let original = &kept;
        let target = |t: &ComponentTarget| -> Result<ComponentTarget, ModelError> {
            match self.path(&t.occurrence) {
                Some(path) => Ok(ComponentTarget {
                    component: crate::joints::path_component(
                        self.destination,
                        ComponentUid::ROOT,
                        &path.0,
                    )
                    .map_err(invalid)?,
                    occurrence: path,
                }),
                None if self.same_document => Ok(t.clone()),
                None => Err(invalid(
                    "cannot copy an assembly cut target outside the inserted component",
                )),
            }
        };
        let mut scope = original.clone();
        let source_component = crate::joints::path_component(
            self.source,
            ComponentUid::ROOT,
            &original.context.occurrence.0,
        )
        .map_err(invalid)?;
        if source_component != original.context.component {
            return Err(invalid(
                "cannot copy an assembly cut whose source context no longer resolves",
            ));
        }
        let preferred = self.path(&original.context.occurrence);
        scope.context = ComponentTarget {
            component,
            occurrence: OccurrencePath(
                crate::links::first_path(
                    self.destination,
                    component,
                    preferred.as_ref().map(|p| p.0.as_slice()),
                )
                .map_err(invalid)?,
            ),
        };
        let body_target = |b: &BodyTarget| -> Result<BodyTarget, ModelError> {
            let mapped = target(&ComponentTarget {
                component: b.component,
                occurrence: b.occurrence.clone(),
            })?;
            let body = if self.path(&b.occurrence).is_some() {
                self.body(b.body)
            } else {
                b.body
            };
            Ok(BodyTarget {
                component: mapped.component,
                occurrence: mapped.occurrence,
                body,
            })
        };
        // The bodies an explicit scope cuts by name (mitcad#3230), mapped as
        // the excluded ones are.
        let picked = original
            .picked_bodies()
            .iter()
            .map(body_target)
            .collect::<Result<Vec<_>, ModelError>>()?;
        let bodies = original
            .excluded_bodies()
            .iter()
            .map(body_target)
            .collect::<Result<Vec<_>, ModelError>>()?;
        let targets = original
            .stored_targets()
            .iter()
            .map(target)
            .collect::<Result<Vec<_>, _>>()?;
        // Where the cut lies against each occurrence it machines
        // (mitcad#2131) goes with the occurrence: its copy keeps the
        // material removed where it was on the part.
        scope.frames = original
            .frames
            .iter()
            .map(|f| {
                let mapped = target(&ComponentTarget {
                    component: f.component,
                    occurrence: f.occurrence.clone(),
                })?;
                Ok(MachinedFrame {
                    component: mapped.component,
                    occurrence: mapped.occurrence,
                    transform: f.transform,
                })
            })
            .collect::<Result<Vec<_>, ModelError>>()?;
        scope.targets = match &original.targets {
            // An automatic scope found its targets in the design it was
            // made in (mitcad#1667): copied from another design, it cuts
            // the copied components it could find there, by name, and none
            // of this design's, which it never saw.
            TargetScope::Automatic { .. } if !self.same_document => TargetScope::Explicit {
                included: self.copied_targets(&scope.context, &targets),
                excluded_bodies: bodies,
                bodies: Vec::new(),
            },
            TargetScope::Automatic { .. } => TargetScope::Automatic {
                excluded: targets,
                excluded_bodies: bodies,
            },
            TargetScope::Explicit { .. } => TargetScope::Explicit {
                included: targets,
                excluded_bodies: bodies,
                bodies: picked,
            },
        };
        Ok(scope)
    }

    fn body(&self, body: BodyUid) -> BodyUid {
        BodyUid::new(
            self.uids
                .get(&body.feature)
                .copied()
                .unwrap_or(body.feature),
            body.index,
        )
    }

    /// A root-relative path through the selected source occurrence, with
    /// its prefix replaced by the new copy's and the occurrences below
    /// it mapped. Paths outside that subtree remain external, even if
    /// they end in a copied component.
    fn path(&self, path: &OccurrencePath) -> Option<OccurrencePath> {
        let mut component = ComponentUid::ROOT;
        if !path.0.starts_with(self.source_path) {
            return None;
        }
        for uid in &path.0 {
            let occurrence = self.source.occurrence(*uid)?;
            if occurrence.parent != component {
                return None;
            }
            component = occurrence.component;
        }
        let suffix: Option<Vec<_>> = path.0[self.source_path.len()..]
            .iter()
            .map(|o| {
                self.occurrences.get(o).copied().or_else(|| {
                    self.source
                        .occurrence(*o)
                        .is_some_and(|x| self.kept.contains(&x.parent))
                        .then_some(*o)
                })
            })
            .collect();
        Some(OccurrencePath(
            self.prefix.iter().copied().chain(suffix?).collect(),
        ))
    }

    fn link(
        &self,
        link: &OccurrenceLink,
        component: ComponentUid,
    ) -> Result<(OccurrenceLink, bool), ModelError> {
        let source = self.path(&link.source);
        let internal = source.is_some();
        let target = self.path(&link.target);
        let target = crate::links::first_path(
            self.destination,
            component,
            target.as_ref().map(|p| p.0.as_slice()),
        )
        .map_err(invalid)?;
        Ok((
            OccurrenceLink {
                source: source.unwrap_or_else(|| link.source.clone()),
                target: OccurrencePath(target),
                // A Position (mitcad#3395) is the design's: kept by id.
                position: link.position,
            },
            internal,
        ))
    }

    /// A construction feature's links to datums and sketches of other
    /// components (mitcad#1035, mitcad#1039): as its body links, keyed by
    /// the datum's or sketch's feature.
    fn datum_links(
        &self,
        copy: &mut BTreeMap<FeatureUid, OccurrenceLink>,
        original: &BTreeMap<FeatureUid, OccurrenceLink>,
        component: ComponentUid,
    ) -> Result<(), ModelError> {
        copy.clear();
        for (datum, link) in original {
            let (link, internal) = self.link(link, component)?;
            let mapped = if internal {
                self.uids.get(datum).copied().unwrap_or(*datum)
            } else {
                *datum
            };
            copy.insert(mapped, link);
        }
        Ok(())
    }

    /// The links of sketch profiles of other components (mitcad#3553,
    /// mitcad#3585), in every feature that takes profiles: as a
    /// construction feature's `datum_links`, a sketch picked inside the
    /// copied subtree is its copy's, seen at the copy's occurrence; one
    /// outside it stays the original sketch, with its region, where it was
    /// picked. Either way the link's target is where the copy's component
    /// is seen.
    fn profile_links(
        &self,
        copy: &mut FeatureDef,
        original: &FeatureDef,
        component: ComponentUid,
    ) -> Result<(), ModelError> {
        if original.profile_links().is_empty() {
            return Ok(());
        }
        let mut from = original.clone();
        for (to, from) in copy
            .profile_slots_mut()
            .into_iter()
            .zip(from.profile_slots_mut())
        {
            let Some(link) = from.link.as_ref() else {
                continue;
            };
            let (link, internal) = self.link(link, component)?;
            *to.link = Some(link);
            if !internal {
                *to.sketch = *from.sketch;
                *to.region = from.region.clone();
            }
        }
        Ok(())
    }

    /// A seat's link to another component's shaft (mitcad#578): the copy
    /// keeps the original shaft unless it is copied too.
    fn seat(
        &self,
        copy: &mut Option<crate::features::Seat>,
        original: &Option<crate::features::Seat>,
        component: ComponentUid,
    ) -> Result<(), ModelError> {
        if let (Some(copy), Some(original)) = (copy.as_mut(), original.as_ref())
            && let Some(link) = &original.link
        {
            let (link, internal) = self.link(link, component)?;
            copy.link = Some(link);
            if !internal {
                copy.shaft = original.shaft.clone();
            }
        }
        Ok(())
    }

    fn links(
        &self,
        copy: &mut FeatureDef,
        original: &FeatureDef,
        component: ComponentUid,
    ) -> Result<(), ModelError> {
        // A move's points and axes picked in occurrences (mitcad#699): root
        // paths into the copied subtree follow it, others stay as they were,
        // as Pattern at Points' points do.
        if let (Some(to), Some(from)) = (copy.move_spec_mut(), original.move_spec()) {
            for ((to_ref, to_path), (from_ref, from_path)) in to
                .placed_references_mut()
                .into_iter()
                .zip(from.placed_references())
            {
                if let Some(path) = from_path {
                    match self.path(path) {
                        Some(mapped) => *to_path = Some(mapped),
                        None => {
                            *to_ref = from_ref.clone();
                            *to_path = Some(path.clone());
                        }
                    }
                }
            }
            // The occurrence of the parent a move of occurrences was picked
            // through (mitcad#2307) follows the copied subtree too.
            if let (FeatureDef::MoveOccurrence(to), FeatureDef::MoveOccurrence(from)) =
                (copy, original)
                && let Some(path) = &from.parent_occurrence
            {
                to.parent_occurrence = Some(self.path(path).unwrap_or_else(|| path.clone()));
            }
            return Ok(());
        }
        // An Extrude's, a Revolve's or a Hole's cut scope (mitcad#200;
        // Revolve and Hole since mitcad#2131, mitcad#2160): its places
        // follow the copy.
        if let (Some(to), Some(from)) = (copy.cut_scope_mut(), original.stored_cut_scope()) {
            *to = Some(self.cut_scope(from, component)?);
        }
        self.profile_links(copy, original, component)?;
        // The curves of other components a path runs along (mitcad#5438),
        // as a construction feature's datums.
        if let (Some(to), Some(from)) = (copy.path_links_mut(), original.path_links()) {
            self.datum_links(to, from, component)?;
        }
        match (copy, original) {
            (FeatureDef::PatternAtPoints(copy), FeatureDef::PatternAtPoints(original)) => {
                for (to, from) in copy
                    .targets
                    .iter_mut()
                    .chain(copy.anchor.iter_mut())
                    .zip(original.targets.iter().chain(original.anchor.iter()))
                {
                    if let Some(path) = &from.occurrence {
                        if let Some(mapped) = self.path(path) {
                            to.occurrence = Some(mapped);
                        } else {
                            *to = from.clone();
                        }
                    }
                }
                copy.context = Some(OccurrencePath(
                    crate::links::first_path(self.destination, component, None).map_err(invalid)?,
                ));
                if let (
                    crate::features::PatternObjects::Components { occurrences: to },
                    crate::features::PatternObjects::Components { occurrences: from },
                ) = (&mut copy.objects, &original.objects)
                {
                    *to = from
                        .iter()
                        .map(|p| self.path(p).unwrap_or_else(|| p.clone()))
                        .collect();
                }
                // The copies it released stay released in the copy
                // (mitcad#3657), their keys following.
                for released in &mut copy.released {
                    if let Some(mapped) = self.path(&released.source) {
                        released.source = mapped;
                    }
                    if let Some(target) = &mut released.target
                        && let Some(path) = &target.occurrence
                        && let Some(mapped) = self.path(path)
                    {
                        target.occurrence = Some(mapped);
                    }
                }
            }
            (FeatureDef::Extrude(copy), FeatureDef::Extrude(original)) => {
                // The objects on other components' bodies (mitcad#104):
                // as a sweep's.
                copy.object_links.clear();
                for (body, link) in &original.object_links {
                    let (link, internal) = self.link(link, component)?;
                    let mapped = if internal { self.body(*body) } else { *body };
                    copy.object_links.insert(mapped, link);
                }
            }
            // A revolution's object on another component's body (mitcad#762):
            // as an extrusion's.
            (FeatureDef::Revolve(copy), FeatureDef::Revolve(original)) => {
                copy.object_links.clear();
                for (body, link) in &original.object_links {
                    let (link, internal) = self.link(link, component)?;
                    let mapped = if internal { self.body(*body) } else { *body };
                    copy.object_links.insert(mapped, link);
                }
            }
            (FeatureDef::Combine(copy), FeatureDef::Combine(original)) => {
                let mut tools = HashMap::new();
                copy.tool_links.clear();
                for (tool, link) in &original.tool_links {
                    let (link, internal) = self.link(link, component)?;
                    let mapped = if internal { self.body(*tool) } else { *tool };
                    tools.insert(*tool, mapped);
                    copy.tool_links.insert(mapped, link);
                }
                // Tools in occurrences (mitcad#544): each by its own link.
                copy.tools = original
                    .tools
                    .iter()
                    .map(|tool| match &tool.link {
                        Some(link) => {
                            let (link, internal) = self.link(link, component)?;
                            let body = if internal {
                                self.body(tool.body)
                            } else {
                                tool.body
                            };
                            Ok(CombineTool::linked(body, link))
                        }
                        None => Ok(CombineTool::own(
                            tools
                                .get(&tool.body)
                                .copied()
                                .unwrap_or_else(|| self.body(tool.body)),
                        )),
                    })
                    .collect::<Result<Vec<_>, ModelError>>()?;
            }
            // A sweep's path and guide surfaces on other components' bodies
            // (mitcad#161): the bodies' references are copied as other
            // references are (renamed when the copy has them).
            (FeatureDef::Sweep(copy), FeatureDef::Sweep(original)) => {
                copy.body_links.clear();
                for (body, link) in &original.body_links {
                    let (link, internal) = self.link(link, component)?;
                    let mapped = if internal { self.body(*body) } else { *body };
                    copy.body_links.insert(mapped, link);
                }
            }
            // An Isoparametric Curve's face on another component's body
            // (mitcad#2554): as a sweep's.
            (FeatureDef::IsoparametricCurve(copy), FeatureDef::IsoparametricCurve(original)) => {
                copy.links.clear();
                for (body, link) in &original.links {
                    let (link, internal) = self.link(link, component)?;
                    let mapped = if internal { self.body(*body) } else { *body };
                    copy.links.insert(mapped, link);
                }
            }
            // A Blend Curve's edges on another component's bodies
            // (mitcad#3118): as an Isoparametric Curve's.
            (FeatureDef::BlendCurve(copy), FeatureDef::BlendCurve(original)) => {
                copy.links.clear();
                for (body, link) in &original.links {
                    let (link, internal) = self.link(link, component)?;
                    let mapped = if internal { self.body(*body) } else { *body };
                    copy.links.insert(mapped, link);
                }
            }
            // A Curve on Face's face on another component's body
            // (mitcad#3532): as an Isoparametric Curve's.
            (FeatureDef::CurveOnFace(copy), FeatureDef::CurveOnFace(original)) => {
                copy.links.clear();
                for (body, link) in &original.links {
                    let (link, internal) = self.link(link, component)?;
                    let mapped = if internal { self.body(*body) } else { *body };
                    copy.links.insert(mapped, link);
                }
                // What its ends meet in other components (mitcad#4183), as
                // a construction point's datums.
                self.datum_links(&mut copy.datum_links, &original.datum_links, component)?;
            }
            // A construction plane's faces on other components' bodies
            // (mitcad#196): as a sweep's.
            (FeatureDef::ConstructionPlane(copy), FeatureDef::ConstructionPlane(original)) => {
                copy.links.clear();
                for (body, link) in &original.links {
                    let (link, internal) = self.link(link, component)?;
                    let mapped = if internal { self.body(*body) } else { *body };
                    copy.links.insert(mapped, link);
                }
                self.datum_links(&mut copy.datum_links, &original.datum_links, component)?;
                // Other components' origin datums (mitcad#5112): seen
                // where the copy's component is.
                copy.origin_links.clear();
                for (origin, link) in &original.origin_links {
                    let (link, _) = self.link(link, component)?;
                    copy.origin_links.insert(*origin, link);
                }
            }
            // Axes' and points' faces, edges and vertices on other
            // components' bodies (mitcad#1029): as a plane's.
            (FeatureDef::ConstructionAxis(copy), FeatureDef::ConstructionAxis(original)) => {
                copy.links.clear();
                for (body, link) in &original.links {
                    let (link, internal) = self.link(link, component)?;
                    let mapped = if internal { self.body(*body) } else { *body };
                    copy.links.insert(mapped, link);
                }
                self.datum_links(&mut copy.datum_links, &original.datum_links, component)?;
            }
            (FeatureDef::ConstructionPoint(copy), FeatureDef::ConstructionPoint(original)) => {
                copy.links.clear();
                for (body, link) in &original.links {
                    let (link, internal) = self.link(link, component)?;
                    let mapped = if internal { self.body(*body) } else { *body };
                    copy.links.insert(mapped, link);
                }
                self.datum_links(&mut copy.datum_links, &original.datum_links, component)?;
            }
            // A derive's bodies of other components (mitcad#324): as a
            // combine's tools.
            (FeatureDef::Derive(copy), FeatureDef::Derive(original)) => {
                let mut bodies = HashMap::new();
                copy.links.clear();
                for (body, link) in &original.links {
                    let (link, internal) = self.link(link, component)?;
                    let mapped = if internal { self.body(*body) } else { *body };
                    bodies.insert(*body, mapped);
                    copy.links.insert(mapped, link);
                }
                copy.bodies = original
                    .bodies
                    .iter()
                    .map(|b| bodies.get(b).copied().unwrap_or_else(|| self.body(*b)))
                    .collect();
            }
            // A body transfer between components of the copy (mitcad#465):
            // its bodies are the copies'.
            (FeatureDef::BodyTransfer(copy), FeatureDef::BodyTransfer(original)) => {
                let (link, internal) = self.link(&original.link, component)?;
                copy.link = link;
                if internal {
                    copy.bodies = original.bodies.iter().map(|b| self.body(*b)).collect();
                }
            }
            // A seat on another component's shaft (mitcad#578): as a
            // sketch's plane.
            (FeatureDef::Pulley(copy), FeatureDef::Pulley(original)) => {
                self.seat(&mut copy.seat, &original.seat, component)?;
            }
            (FeatureDef::Gear(copy), FeatureDef::Gear(original)) => {
                self.seat(&mut copy.seat, &original.seat, component)?;
            }
            (FeatureDef::PrintableBearing(copy), FeatureDef::PrintableBearing(original)) => {
                self.seat(&mut copy.seat, &original.seat, component)?;
            }
            // A split's tool bodies of other components: as a sweep's.
            (FeatureDef::SplitBody(copy), FeatureDef::SplitBody(original)) => {
                copy.tool_links.clear();
                for (body, link) in &original.tool_links {
                    let (link, internal) = self.link(link, component)?;
                    let mapped = if internal { self.body(*body) } else { *body };
                    copy.tool_links.insert(mapped, link);
                }
            }
            (FeatureDef::Sketch(copy), FeatureDef::Sketch(original)) => {
                if let Some(link) = &original.plane_link {
                    let (link, internal) = self.link(link, component)?;
                    copy.plane_link = Some(link);
                    if !internal {
                        copy.plane = original.plane.clone();
                    }
                }
                let text = self
                    .uids
                    .iter()
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .collect();
                for (copy, original) in copy.projections.iter_mut().zip(&original.projections) {
                    let internal = if let Some(link) = &original.link {
                        let (link, internal) = self.link(link, component)?;
                        copy.link = Some(link);
                        internal
                    } else {
                        true
                    };
                    copy.source = if let (true, crate::sketch::ProjectionSource::FreeEdge(free)) =
                        (internal, &original.source)
                    {
                        // An open edge of a surface (mitcad#4138): the faces
                        // of its opening the copy's.
                        crate::sketch::ProjectionSource::FreeEdge(Box::new(remap_free_edge(
                            free, &text,
                        )?))
                    } else if internal {
                        // Another sketch's entity (mitcad#904): its sketch's
                        // copy when that is copied too.
                        let remapped = match &original.source {
                            crate::sketch::ProjectionSource::Sketch(_)
                            | crate::sketch::ProjectionSource::Curve(_)
                            | crate::sketch::ProjectionSource::Datum(_) => {
                                remap_text(&original.source.to_string(), &text)
                            }
                            crate::sketch::ProjectionSource::Topo(_)
                            | crate::sketch::ProjectionSource::FreeEdge(_) => {
                                remap_reference(&original.source.to_string(), &text)
                            }
                        };
                        remapped
                            .parse()
                            .map_err(|e| invalid(format!("copy projection: {e}")))?
                    } else {
                        original.source.clone()
                    };
                    copy.body = original
                        .body
                        .map(|b| if internal { self.body(b) } else { b });
                    // The earlier feature's state it is read in (mitcad#998):
                    // that feature's copy when it is copied too.
                    copy.after = original.after.map(|f| {
                        if internal {
                            self.uids.get(&f).copied().unwrap_or(f)
                        } else {
                            f
                        }
                    });
                }
                // The copy's projections with Projection Link off remember
                // no source (mitcad#3836): their geometry stays where it
                // is, as an unlinked projection's.
                copy.unlinked_projections.clear();
            }
            // A Flex item's nodes on other components' geometry
            // (mitcad#1713): as a construction plane's.
            (FeatureDef::Flex(copy), FeatureDef::Flex(original)) => {
                copy.links.clear();
                for (body, link) in &original.links {
                    let (link, internal) = self.link(link, component)?;
                    let mapped = if internal { self.body(*body) } else { *body };
                    copy.links.insert(mapped, link);
                }
                self.datum_links(&mut copy.datum_links, &original.datum_links, component)?;
            }
            // A 3D sketch's points attached to construction points, sketch
            // entities, curves and body geometry (mitcad#5436): the
            // references name the copies when the copy has them, and a
            // source seen through an occurrence keeps its link, mapped as
            // other links are. The source is a definition field named like
            // the text fields the copy leaves alone, so it is mapped here.
            (FeatureDef::SpatialSketch(copy), FeatureDef::SpatialSketch(original)) => {
                let text: HashMap<String, String> = self
                    .uids
                    .iter()
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .collect();
                for (copy, original) in copy.constraints.iter_mut().zip(&original.constraints) {
                    let (
                        crate::sketch::spatial::SpatialConstraintKind::Attach { source, .. },
                        crate::sketch::spatial::SpatialConstraintKind::Attach {
                            source: from, ..
                        },
                    ) = (&mut copy.kind, &original.kind)
                    else {
                        continue;
                    };
                    let (link, internal) = match from.link() {
                        Some(link) => {
                            let (link, internal) = self.link(link, component)?;
                            (Some(link), internal)
                        }
                        None => (None, true),
                    };
                    let mut value =
                        serde_json::to_value(from).map_err(|e| invalid(e.to_string()))?;
                    if internal {
                        remap_value(&mut value, &text);
                    }
                    if let (Some(link), Value::Object(fields)) = (link, &mut value) {
                        fields.insert(
                            "link".to_owned(),
                            serde_json::to_value(link).map_err(|e| invalid(e.to_string()))?,
                        );
                    }
                    *source =
                        serde_json::from_value(value).map_err(|e| invalid(format!("copy: {e}")))?;
                }
            }
            // A primitive on another component's face (mitcad#4306): as a
            // Blend Curve's.
            (copy, original) => {
                if let (Some(to), Some(from)) =
                    (copy.primitive_links_mut(), original.primitive_links())
                {
                    to.clear();
                    for (body, link) in from {
                        let (link, internal) = self.link(link, component)?;
                        let mapped = if internal { self.body(*body) } else { *body };
                        to.insert(mapped, link);
                    }
                }
            }
        }
        Ok(())
    }
}

/// An expression with the references renamed by `names` all at once.
fn rename_references(
    text: &str,
    expr: &crate::expr::Expr,
    names: &HashMap<String, String>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for (name, span) in expr.reference_spans() {
        if let Some(new) = names.get(name) {
            out.push_str(&text[copied..span.start]);
            out.push_str(new);
            copied = span.end;
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// A definition with its parameters and feature references mapped. The
/// references are rewritten in the definition's JSON form, accepting only
/// feature ids, body ids and parsed topological names or region keys. Body-keyed links
/// and projection sources are handled in their typed context above.
pub(super) fn copy_def(
    def: &FeatureDef,
    params: &HashMap<ParamId, ParamId>,
    uids: &HashMap<FeatureUid, FeatureUid>,
) -> Result<FeatureDef, ModelError> {
    let mut slots = Vec::new();
    let marked = def
        .map_params(&mut |_, id: &ParamId| {
            slots.push(*params.get(id).unwrap_or(id));
            Ok::<_, ()>(format!("{PARAM}{}", slots.len() - 1))
        })
        .expect("never fails");
    let mut value = serde_json::to_value(&marked).map_err(|e| invalid(e.to_string()))?;
    let text: HashMap<String, String> = uids
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    remap_value(&mut value, &text);
    let copied: FeatureDef<String> =
        serde_json::from_value(value).map_err(|e| invalid(format!("copy: {e}")))?;
    let mut copied = copied.map_params(&mut |slot, marker: &String| {
        marker
            .strip_prefix(PARAM)
            .and_then(|i| i.parse::<usize>().ok())
            .and_then(|i| slots.get(i).copied())
            .ok_or_else(|| invalid(format!("copy: {slot} lost its parameter")))
    })?;
    copy_measurement_sides(&mut copied, def, &text);
    Ok(copied)
}

/// Renumbering may reverse the canonical faces of an edge. Distances
/// measured on its first face must still refer to that same copied face.
fn copy_measurement_sides(
    copy: &mut FeatureDef,
    original: &FeatureDef,
    uids: &HashMap<String, String>,
) {
    keep_measurement_sides(copy, original, &|face| {
        remap_reference(&face.to_string(), uids)
    });
}

/// [`copy_measurement_sides`] for any renaming: `renamed` gives the text of
/// an old face's new name (Convert to Features, mitcad#1815).
pub(super) fn keep_measurement_sides(
    copy: &mut FeatureDef,
    original: &FeatureDef,
    renamed: &dyn Fn(&FaceName) -> String,
) {
    let edges = |old: &[EdgeName], new: &[EdgeName]| -> (Vec<EdgeName>, Vec<EdgeName>) {
        let (mut kept, mut swapped) = (Vec::new(), Vec::new());
        for (old, new) in old.iter().zip(new) {
            if renamed(&old.faces()[0]) == new.faces()[0].to_string() {
                kept.push(new.clone());
            } else {
                swapped.push(new.clone());
            }
        }
        (kept, swapped)
    };
    match (copy, original) {
        (FeatureDef::Fillet(copy), FeatureDef::Fillet(original)) => {
            for (mut set, old) in std::mem::take(&mut copy.sets)
                .into_iter()
                .zip(&original.sets)
            {
                let mut split = false;
                if set.reference_face.is_none()
                    && matches!(set.size, FilletSizeDef::Asymmetric { .. })
                {
                    let (kept, swapped) = edges(&old.edges, &set.edges);
                    if !swapped.is_empty() {
                        split = true;
                        let mut other = set.clone();
                        other.edges = swapped;
                        other.faces.clear();
                        if let FilletSizeDef::Asymmetric { flip, .. } = &mut other.size {
                            *flip = !*flip;
                        }
                        copy.sets.push(other);
                        set.edges = kept;
                    }
                }
                if !split || !set.edges.is_empty() || !set.faces.is_empty() {
                    copy.sets.push(set);
                }
            }
        }
        (FeatureDef::Chamfer(copy), FeatureDef::Chamfer(original)) => {
            for (mut set, old) in std::mem::take(&mut copy.sets)
                .into_iter()
                .zip(&original.sets)
            {
                let mut split = false;
                if set.reference_face.is_none()
                    && !matches!(set.size, ChamferSizeDef::EqualDistance { .. })
                {
                    let (kept, swapped) = edges(&old.edges, &set.edges);
                    if !swapped.is_empty() {
                        split = true;
                        let mut other = set.clone();
                        other.edges = swapped;
                        other.faces.clear();
                        other.flip = !other.flip;
                        copy.sets.push(other);
                        set.edges = kept;
                    }
                }
                if !split || !set.edges.is_empty() || !set.faces.is_empty() {
                    copy.sets.push(set);
                }
            }
        }
        _ => {}
    }
}

/// Fields of definitions that are texts, not references.
pub(super) const TEXT_FIELDS: [&str; 5] = ["name", "source", "text", "font", "brep"];

fn remap_value(value: &mut Value, uids: &HashMap<String, String>) {
    match value {
        Value::String(s) if !s.starts_with(PARAM) => *s = remap_reference(s, uids),
        Value::Array(items) => {
            for item in items {
                remap_value(item, uids);
            }
        }
        Value::Object(fields) => {
            for (key, item) in fields.iter_mut() {
                if !TEXT_FIELDS.contains(&key.as_str()) {
                    remap_value(item, uids);
                }
            }
        }
        _ => {}
    }
}

/// `geometry` with the copied features' uids in its names, as
/// [`copy_def`] maps the references of the copied definitions (a linked
/// design's kept joint frames, mitcad#1319, name what the copied joints
/// name).
pub(super) fn copy_geometry(
    geometry: &crate::features::GeomRef,
    uids: &HashMap<FeatureUid, FeatureUid>,
) -> crate::features::GeomRef {
    let text: HashMap<String, String> = uids
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let Ok(mut value) = serde_json::to_value(geometry) else {
        return geometry.clone();
    };
    remap_value(&mut value, &text);
    serde_json::from_value(value).unwrap_or_else(|_| geometry.clone())
}

impl DocState {
    /// The features outside the copy that Make Unique made for the
    /// occurrence `through` follow it (mitcad#2705): the joints and the
    /// other features with occurrence paths that lead through the
    /// occurrence name the copy's occurrences and geometry after it
    /// ([`crate::joints::follow_copy`]), as the occurrence places the copy
    /// now. The copy's own features were mapped as they were copied.
    pub(super) fn follow_unique_copy(&mut self, through: OccurrenceUid, copy: &ComponentCopy) {
        let made: BTreeSet<FeatureUid> = copy.features.values().copied().collect();
        let geometry = |g: &crate::features::GeomRef| copy_geometry(g, &copy.features);
        for i in 0..self.features.len() {
            if made.contains(&self.features[i].uid)
                || !crate::joints::leads_through(&self.features[i].def, through)
            {
                continue;
            }
            let mut def = self.features[i].def.clone();
            if crate::joints::follow_copy(
                &mut def,
                through,
                &copy.occurrences,
                &copy.features,
                &geometry,
            ) {
                Arc::make_mut(&mut self.features[i]).def = def;
            }
        }
    }
}

pub(super) fn remap_reference(text: &str, uids: &HashMap<String, String>) -> String {
    if text.parse::<FeatureUid>().is_ok() || text.parse::<BodyUid>().is_ok() {
        return remap_text(text, uids);
    }
    // A derived part's mount frame, `F7:mount(slot_x+_1)` (mitcad#375).
    if crate::features::geom_ref::parse_mount(text).is_ok() {
        return remap_text(text, uids);
    }
    let mapped = TopologyCopy { uids };
    if text.starts_with("r{")
        && let Ok(region) = text.parse::<RegionKey>()
    {
        return mapped.region(&region).to_string();
    }
    if let Ok(name) = text.parse::<TopoName>() {
        return mapped.name(&name).to_string();
    }
    text.to_owned()
}

/// Remap typed names recursively, rebuilding every canonical set/order.
/// Text replacement followed by parsing is insufficient: changing feature
/// ids can reverse both edge-face order and boundary neighbours in a
/// segment end, whose parser deliberately requires canonical ordering.
pub(super) struct TopologyCopy<'a> {
    pub(super) uids: &'a HashMap<String, String>,
}

impl TopologyCopy<'_> {
    fn uid(&self, uid: FeatureUid) -> FeatureUid {
        self.uids
            .get(&uid.to_string())
            .and_then(|s| s.parse().ok())
            .unwrap_or(uid)
    }

    fn curve(&self, curve: &CurveId) -> CurveId {
        match curve {
            CurveId::FaceEdge(boundary) => CurveId::FaceEdge(Box::new(self.boundary(boundary))),
            // Another sketch's curve in a profile of several sketches'
            // (mitcad#3212): that sketch's copy.
            CurveId::SketchCurve { sketch, curve } => CurveId::SketchCurve {
                sketch: self.uid(*sketch),
                curve: *curve,
            },
            // Curve and glyph ids are local to their copied sketch.
            _ => curve.clone(),
        }
    }

    fn boundary(&self, boundary: &FaceBoundaryRef) -> FaceBoundaryRef {
        match boundary {
            FaceBoundaryRef::Named(edge) => FaceBoundaryRef::Named(self.edge(edge)),
            FaceBoundaryRef::Profile { face, segment } => FaceBoundaryRef::Profile {
                face: Box::new(self.face(face)),
                segment: Box::new(self.segment(segment)),
            },
        }
    }

    fn segment(&self, segment: &SegmentKey) -> SegmentKey {
        let curve = self.curve(&segment.curve);
        let mut mapped = match &segment.ends {
            Some(ends) => SegmentKey::with_ends(
                curve,
                ends.0.iter().map(|c| self.curve(c)).collect(),
                ends.1.iter().map(|c| self.curve(c)).collect(),
            ),
            None => SegmentKey::closed(curve),
        };
        mapped.occurrence = segment.occurrence;
        mapped
    }

    fn region(&self, region: &RegionKey) -> RegionKey {
        // A whole text (mitcad#4339): text ids are local to the copied
        // sketch, as glyph contours are.
        if region.text().is_some() {
            return region.clone();
        }
        RegionKey::new(region.segments().map(|s| self.segment(s))).expect("a region has segments")
    }

    pub(super) fn face(&self, face: &FaceName) -> FaceName {
        let mut mapped = face.clone();
        mapped.feature = self.uid(face.feature);
        mapped.key = face.key.as_ref().map(|key| match key {
            RoleKey::Segment(segment) => RoleKey::Segment(self.segment(segment)),
            RoleKey::Region(region) => RoleKey::Region(self.region(region)),
            RoleKey::Edge(edge) => RoleKey::Edge(Box::new(self.edge(edge))),
            RoleKey::Vertex(vertex) => RoleKey::Vertex(Box::new(self.vertex(vertex))),
            // Derived-part source names keep the source document's ids.
            RoleKey::Face(_) if face.role == "part" => key.clone(),
            RoleKey::Face(source) => RoleKey::Face(Box::new(self.face(source))),
            RoleKey::Index(_) => key.clone(),
        });
        mapped
    }

    fn edge(&self, edge: &EdgeName) -> EdgeName {
        let mut mapped = EdgeName::new(self.face(&edge.faces()[0]), self.face(&edge.faces()[1]));
        mapped.index = edge.index;
        mapped
    }

    fn vertex(&self, vertex: &VertexName) -> VertexName {
        let mut mapped = VertexName::new(vertex.faces().iter().map(|f| self.face(f)))
            .expect("a vertex has faces");
        mapped.index = vertex.index;
        mapped
    }

    fn name(&self, name: &TopoName) -> TopoName {
        match name {
            TopoName::Face(face) => TopoName::Face(self.face(face)),
            TopoName::Edge(edge) => TopoName::Edge(self.edge(edge)),
            TopoName::Vertex(vertex) => TopoName::Vertex(self.vertex(vertex)),
        }
    }
}

/// The names in a feature's result under the uids of its copy
/// (mitcad#6081, `recompute/copied.rs`), mapped as [`copy_def`] maps those
/// in its definition.
pub(crate) struct CopyNames {
    uids: HashMap<String, String>,
}

impl CopyNames {
    pub(crate) fn new(uids: &BTreeMap<FeatureUid, FeatureUid>) -> Self {
        Self {
            uids: uids
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
        }
    }

    fn topology(&self) -> TopologyCopy<'_> {
        TopologyCopy { uids: &self.uids }
    }

    /// A name a shape carries: a face's, a free curve's own (`C{…}`) or an
    /// open edge's (`O{…}`). None for a name the model does not write as
    /// the kernel does.
    pub(crate) fn carried(&self, name: &str) -> Option<String> {
        let mapped = self.topology();
        let face = |text: &str| -> Option<String> {
            let parsed: FaceName = text.parse().ok()?;
            (parsed.to_string() == text).then(|| mapped.face(&parsed).to_string())
        };
        if let Some(curve) = name.strip_prefix("C{").and_then(|n| n.strip_suffix('}')) {
            return Some(format!("C{{{}}}", face(curve)?));
        }
        if name.starts_with("O{") {
            let parsed: FaceBoundaryRef = name.parse().ok()?;
            return (parsed.to_string() == name).then(|| mapped.boundary(&parsed).to_string());
        }
        face(name)
    }

    pub(crate) fn edge(&self, edge: &EdgeName) -> EdgeName {
        self.topology().edge(edge)
    }

    /// The feature ids in a message.
    pub(crate) fn text(&self, text: &str) -> String {
        remap_text(text, &self.uids)
    }

    pub(crate) fn place(&self, place: &crate::notice::NoticePlace) -> crate::notice::NoticePlace {
        use crate::notice::NoticePlace;
        let mut copied = place.clone();
        match &mut copied {
            NoticePlace::Face { body, name }
            | NoticePlace::Edge { body, name }
            | NoticePlace::Vertex { body, name } => {
                if let Some(body) = body {
                    *body = remap_reference(body, &self.uids);
                }
                *name = remap_reference(name, &self.uids);
            }
            _ => {}
        }
        copied
    }

    /// A part of a result with the references in its JSON form mapped (not
    /// for one with a reference in a [`TEXT_FIELDS`] field).
    pub(crate) fn json<T: serde::Serialize + serde::de::DeserializeOwned>(
        &self,
        part: &T,
    ) -> Result<T, String> {
        let mut value = serde_json::to_value(part).map_err(|e| e.to_string())?;
        remap_value(&mut value, &self.uids);
        serde_json::from_value(value).map_err(|e| e.to_string())
    }
}

/// A projected open edge of a surface (mitcad#4138) with the faces of its
/// opening named as the copied features' faces.
fn remap_free_edge(
    free: &crate::sketch::free_edge_source::FreeEdgeSource,
    uids: &HashMap<String, String>,
) -> Result<crate::sketch::free_edge_source::FreeEdgeSource, ModelError> {
    let mut copied = free.clone();
    for face in &mut copied.opening.faces {
        let renamed = remap_reference(&face.to_string(), uids);
        *face = match renamed.parse::<TopoName>() {
            Ok(TopoName::Face(renamed)) => renamed,
            _ => {
                return Err(invalid(format!(
                    "copy projection: {renamed} is not the name of a face"
                )));
            }
        };
    }
    Ok(copied)
}

/// Replaces the feature ids `F<n>` in a reference text: an `F` that does
/// not follow a letter, digit or `_`, then digits that no letter, digit or
/// `_` follows.
fn remap_text(text: &str, uids: &HashMap<String, String>) -> String {
    let bytes = text.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut copied = 0;
    while i < bytes.len() {
        // A derived part's face names its source's face in the source's
        // own ids (mitcad#375): `:part(...)` is copied as it is.
        if bytes[i..].starts_with(b":part(") {
            let mut depth = 0usize;
            let mut j = i + ":part".len();
            while j < bytes.len() {
                match bytes[j] {
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 {
                            j += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            i = j;
            continue;
        }
        if bytes[i] == b'F' && (i == 0 || !word(bytes[i - 1])) {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1
                && (j == bytes.len() || !word(bytes[j]))
                && let Some(new) = uids.get(&text[i..j])
            {
                out.push_str(&text[copied..i]);
                out.push_str(new);
                copied = j;
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    out.push_str(&text[copied..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_ids_in_references_are_renamed() {
        let uids: HashMap<String, String> = [("F2", "F9"), ("F3", "F10")]
            .into_iter()
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
            .collect();
        assert_eq!(remap_text("F2", &uids), "F9");
        assert_eq!(remap_text("F2.b0", &uids), "F9.b0");
        assert_eq!(
            remap_text("E{F2:side(c1[c4,c2])|F3:inst1(F2:end(r{c5})#1)}", &uids),
            "E{F9:side(c1[c4,c2])|F10:inst1(F9:end(r{c5})#1)}"
        );
        assert_eq!(remap_text("F23", &uids), "F23");
        assert_eq!(remap_text("XF2", &uids), "XF2");
        assert_eq!(remap_text("F2a", &uids), "F2a");
        assert_eq!(remap_text("r{c1[c4,c2]}", &uids), "r{c1[c4,c2]}");
    }

    #[test]
    fn only_typed_references_are_mapped_and_nested_names_are_canonical() {
        let uids = HashMap::from([
            ("F2".to_owned(), "F9".to_owned()),
            ("F3".to_owned(), "F10".to_owned()),
        ]);
        assert_eq!(remap_reference("F2.b0", &uids), "F9.b0");
        assert_eq!(
            remap_reference("F3:fillet(E{F2:side(c1)|F3:end(r{c1})})", &uids),
            "F10:fillet(E{F10:end(r{c1})|F9:side(c1)})"
        );
        assert_eq!(remap_reference("caption F2", &uids), "caption F2");
        let mut value = serde_json::json!({
            "name": "F2", "source": "F2", "text": "F2", "font": "F2", "brep": "F2",
            "body": "F2.b0", "reference_face": "F2:end(r{c1})",
        });
        remap_value(&mut value, &uids);
        for field in TEXT_FIELDS {
            assert_eq!(value[field], "F2");
        }
        assert_eq!(value["body"], "F9.b0");
        assert_eq!(value["reference_face"], "F9:end(r{c1})");
    }

    #[test]
    fn boundary_region_copies_map_owners_and_resort_nested_neighbours() {
        let uids = HashMap::from([
            ("F2".to_owned(), "F9".to_owned()),
            ("F3".to_owned(), "F10".to_owned()),
        ]);
        let named = "b{E{F2:a|F3:b}}";
        let named_copy = "b{E{F10:b|F9:a}}";
        assert_eq!(
            remap_reference(&format!("r{{{named}}}"), &uids),
            format!("r{{{named_copy}}}")
        );
        let a = "b{O{F2:patch(r{c1})|c1}}";
        let b = "b{O{F3:patch(r{c2})|c2}}";
        let a_copy = "b{O{F9:patch(r{c1})|c1}}";
        let b_copy = "b{O{F10:patch(r{c2})|c2}}";
        let region = format!("r{{c7[{a}+{b},{named}],{a}}}");
        let expected = format!("r{{c7[{b_copy}+{a_copy},{named_copy}],{a_copy}}}");
        assert_eq!(remap_reference(&region, &uids), expected);
        assert!(expected.parse::<RegionKey>().is_ok());
        assert_eq!(
            remap_reference(&format!("F3:end({region})"), &uids),
            format!("F10:end({expected})")
        );
        // A source segment can itself name implicit boundary neighbours.
        let source = format!("b{{O{{F2:patch(r{{c3}})|c5[{a},{named}]}}}}");
        let copied_source = format!("b{{O{{F9:patch(r{{c3}})|c5[{a_copy},{named_copy}]}}}}");
        assert_eq!(
            remap_reference(&format!("r{{{source}}}"), &uids),
            format!("r{{{copied_source}}}")
        );
        // Local curve/glyph ids and references outside the copied set stay.
        assert_eq!(remap_reference("r{c1,t3.g2.c1}", &uids), "r{c1,t3.g2.c1}");
        assert_eq!(
            remap_reference("r{b{O{F20:patch(r{c2})|c2}}}", &uids),
            "r{b{O{F20:patch(r{c2})|c2}}}"
        );
        // A derived-part source keeps its source document's namespace.
        let part = format!("F3:part(F2:end({region}))");
        assert_eq!(
            remap_reference(&part, &uids),
            format!("F10:part(F2:end({region}))")
        );
        assert_eq!(
            remap_reference(&format!("caption {region}"), &uids),
            format!("caption {region}")
        );
    }

    #[test]
    fn copied_profile_consumers_use_the_copied_boundary_owners() {
        let uids = HashMap::from([
            (FeatureUid(2), FeatureUid(9)),
            (FeatureUid(3), FeatureUid(10)),
            (FeatureUid(4), FeatureUid(11)),
        ]);
        for (key, expected) in [
            ("r{b{E{F2:a|F3:b}}}", "r{b{E{F10:b|F9:a}}}"),
            ("r{b{O{F2:patch(r{c1})|c1}}}", "r{b{O{F9:patch(r{c1})|c1}}}"),
        ] {
            let old: FeatureDef<String> = serde_json::from_value(serde_json::json!({
                "type": "extrude", "profiles": [{"sketch": "F4", "region": key}],
                "extent": {"type": "distance", "distance": "d1"}, "operation": "new_body",
            }))
            .unwrap();
            let old = old
                .map_params(&mut |_, _| Ok::<_, ()>(ParamId::from_raw(1)))
                .unwrap();
            let parameters = HashMap::from([(ParamId::from_raw(1), ParamId::from_raw(2))]);
            let FeatureDef::Extrude(copy) = copy_def(&old, &parameters, &uids).unwrap() else {
                panic!("copied an extrusion");
            };
            assert_eq!(copy.profiles[0].sketch, FeatureUid(11));
            assert_eq!(copy.profiles[0].region.to_string(), expected);
            let crate::features::Extent::Distance { distance, .. } = copy.extent else {
                panic!("kept a distance extent");
            };
            assert_eq!(distance, ParamId::from_raw(2));
        }
    }

    #[test]
    fn whole_design_links_to_root_geometry_receive_the_copy_prefix() {
        let source = Assembly::default();
        let mut destination = Assembly::default();
        let copy = destination.create(Some("Copy"), None);
        let occurrence = destination.place(copy, ComponentUid::ROOT, Transform::IDENTITY);
        let prefix = [occurrence];
        let references = CopyReferences {
            source: &source,
            destination: &destination,
            source_path: &[],
            prefix: &prefix,
            occurrences: &HashMap::new(),
            uids: &HashMap::new(),
            same_document: false,
            before: &[],
            kept: &BTreeSet::new(),
        };
        let (link, internal) = references.link(&OccurrenceLink::default(), copy).unwrap();
        assert!(internal);
        assert_eq!(link.source.0, prefix);
        assert_eq!(link.target.0, prefix);
    }

    #[test]
    fn copied_chamfers_keep_distances_on_the_original_faces() {
        use crate::features::{ChamferCorner, ChamferDef, ChamferSetDef};
        let old = FeatureDef::Chamfer(ChamferDef {
            body: "F2.b0".parse().unwrap(),
            sets: vec![ChamferSetDef {
                edges: vec![
                    "E{F2:a|F3:b}".parse().unwrap(),
                    "E{F2:a|F2:b}".parse().unwrap(),
                ],
                faces: Vec::new(),
                all_edges: false,
                size: ChamferSizeDef::TwoDistances {
                    distance1: ParamId::from_raw(1),
                    distance2: ParamId::from_raw(2),
                },
                reference_face: None,
                flip: false,
                tangent_chain: true,
            }],
            corner: ChamferCorner::Chamfer,
            vertices: Vec::new(),
            setbacks: Vec::new(),
        });
        let uids = HashMap::from([
            (FeatureUid(2), FeatureUid(9)),
            (FeatureUid(3), FeatureUid(10)),
        ]);
        let FeatureDef::Chamfer(copy) = copy_def(&old, &HashMap::new(), &uids).unwrap() else {
            panic!("copied a chamfer");
        };
        assert_eq!(copy.sets.len(), 2);
        assert!(copy.sets[0].flip);
        assert_eq!(copy.sets[0].edges[0].to_string(), "E{F10:b|F9:a}");
        assert!(!copy.sets[1].flip);
        assert_eq!(copy.sets[1].edges[0].to_string(), "E{F9:a|F9:b}");
        assert_eq!(copy.sets[0].size, copy.sets[1].size);
    }

    #[test]
    fn copied_fillets_map_reference_faces_vertices_and_asymmetric_sides() {
        let old: FeatureDef<String> = serde_json::from_value(serde_json::json!({
            "type": "fillet", "body": "F2.b0", "sets": [
                {"edges": ["E{F2:a|F3:b}"],
                 "size": {"type": "asymmetric", "distance1": "d1", "distance2": "d2"}},
                {"edges": ["E{F2:a|F3:b}"], "faces": ["F2:a"],
                 "reference_face": "F3:b",
                 "size": {"type": "variable", "start": "d1", "end": "d2",
                          "start_vertex": "V{F2:a|F2:b|F3:c}"}}
            ]
        }))
        .unwrap();
        let old = old
            .map_params(&mut |_, _| Ok::<_, ()>(ParamId::from_raw(1)))
            .unwrap();
        let uids = HashMap::from([
            (FeatureUid(2), FeatureUid(9)),
            (FeatureUid(3), FeatureUid(10)),
        ]);
        let FeatureDef::Fillet(copy) = copy_def(&old, &HashMap::new(), &uids).unwrap() else {
            panic!("copied a fillet");
        };
        assert_eq!(copy.sets.len(), 2);
        assert!(matches!(
            copy.sets[0].size,
            FilletSizeDef::Asymmetric { flip: true, .. }
        ));
        assert_eq!(copy.sets[0].edges[0].to_string(), "E{F10:b|F9:a}");
        assert_eq!(
            copy.sets[1].reference_face.as_ref().unwrap().to_string(),
            "F10:b"
        );
        assert_eq!(copy.sets[1].faces[0].to_string(), "F9:a");
        let FilletSizeDef::Variable { start_vertex, .. } = &copy.sets[1].size else {
            panic!("kept a variable fillet");
        };
        assert_eq!(
            start_vertex.as_ref().unwrap().to_string(),
            "V{F10:c|F9:a|F9:b}"
        );
    }

    #[test]
    fn expressions_rename_all_references_at_once() {
        let mut table = crate::expr::ParameterTable::new(crate::parameters::default_context());
        let unit = crate::expr::Unit::MM;
        table.add(ParamSpec::user("d1", "10 mm", unit)).unwrap();
        table.add(ParamSpec::user("d2", "20 mm", unit)).unwrap();
        let id = table
            .add(ParamSpec::user("d3", "d1 + d2 * 2", unit))
            .unwrap();
        let p = table.get(id).unwrap();
        let names: HashMap<String, String> = [("d1", "d2"), ("d2", "d7")]
            .into_iter()
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
            .collect();
        assert_eq!(
            rename_references(p.expression(), p.expr(), &names),
            "d2 + d7 * 2"
        );
    }

    /// A 3D sketch's Mirror and pattern keep their planes, directions and
    /// axes as JSON (mitcad#5038): copied with the features they name,
    /// they name the copies; the sketch's own ids and frame axes stay.
    #[test]
    fn copied_3d_sketch_patterns_name_the_copied_references() {
        use crate::sketch::spatial_pattern::{SpatialPatternKind, SpatialPatternRef};
        let old: FeatureDef<String> = serde_json::from_value(serde_json::json!({
            "type": "spatial_sketch",
            "patterns": [
                {"id": "k3", "type": "mirror",
                 "plane": {"reference": {"body": "F2.b0", "face": "F2:a"}},
                 "originals": ["c1"]},
                {"id": "k4", "type": "rectangular",
                 "directions": [
                     {"along": {"reference": "F3"}, "count": 2, "distance": "d1"},
                     {"along": {"frame": "z"}, "count": 2, "distance": "d1"}],
                 "originals": ["p1"]},
                {"id": "k5", "type": "circular",
                 "axes": [{"axis": {"reference": {"body": "F2.b0", "edge": "E{F2:a|F3:b}"}},
                           "count": 3, "angle": "d1"}],
                 "originals": ["c1"]}
            ]
        }))
        .unwrap();
        let old = old
            .map_params(&mut |_, _| Ok::<_, ()>(ParamId::from_raw(1)))
            .unwrap();
        let uids = HashMap::from([
            (FeatureUid(2), FeatureUid(9)),
            (FeatureUid(3), FeatureUid(10)),
        ]);
        let FeatureDef::SpatialSketch(copy) = copy_def(&old, &HashMap::new(), &uids).unwrap()
        else {
            panic!("copied a 3D sketch");
        };
        let reference = |r: &SpatialPatternRef| match r {
            SpatialPatternRef::Reference(value) => value.clone(),
            SpatialPatternRef::Frame(axis) => serde_json::json!({"frame": format!("{axis:?}")}),
        };
        let SpatialPatternKind::Mirror { plane } = &copy.patterns[0].kind else {
            panic!("a mirror");
        };
        assert_eq!(
            reference(plane),
            serde_json::json!({"body": "F9.b0", "face": "F9:a"})
        );
        let SpatialPatternKind::Rectangular { directions } = &copy.patterns[1].kind else {
            panic!("a rectangular pattern");
        };
        assert_eq!(reference(&directions[0].along), serde_json::json!("F10"));
        assert!(matches!(directions[1].along, SpatialPatternRef::Frame(_)));
        let SpatialPatternKind::Circular { axes } = &copy.patterns[2].kind else {
            panic!("a circular pattern");
        };
        assert_eq!(
            reference(&axes[0].axis),
            serde_json::json!({"body": "F9.b0", "edge": "E{F10:b|F9:a}"})
        );
        assert_eq!(copy.patterns[0].id.to_string(), "k3");
        assert_eq!(copy.patterns[1].originals[0].to_string(), "p1");
    }
}
