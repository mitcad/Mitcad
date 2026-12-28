// SPDX-License-Identifier: MIT
//! STEP assemblies as components (mitcad#1274): a file whose assembly
//! places parts comes in as a component per distinct part, holding the
//! part's bodies once in its own coordinates, with an occurrence per
//! instance, and a sub-assembly as a component whose occurrences are
//! placed in it. Repeated parts so share their B-rep in memory, in the
//! design file and in the display meshes, which the kernel's
//! [`Kernel::read_file_structure`] gives once per part. A file without
//! such an assembly, or the choice of one base feature, imports as
//! [`Document::import_file`] does.

use std::io::Read;

use serde::{Deserialize, Serialize};

use super::{
    BaseInput, BodyKind, FileAnnotations, FileRead, ImportAssembly, ImportBody, ImportPart,
    Imported, ImportedAnnotations, ReadOptions, check_unit, file_name, invalid,
};
use crate::document::{Document, ModelError};
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::{Kernel, KernelError};
use crate::step_annotations::AnnotatedFile;
use crate::transform::Transform;

/// How [`Document::import_file_structured`] brings a file's assembly in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportStructure {
    /// Components and occurrences when the file has an assembly structure,
    /// else one base feature (the default).
    #[default]
    Components,
    /// One base feature: every placed copy of a part a body of its own,
    /// where the file places it.
    Base,
}

/// A component an import made for a part or an assembly of the file.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedComponent {
    pub component: ComponentUid,
    pub name: String,
    /// Its occurrences, in the order they were placed.
    pub occurrences: Vec<OccurrenceUid>,
    /// The base feature holding a part's bodies (None for an assembly).
    pub feature: Option<Imported>,
}

/// The result of [`Document::import_file_structured`].
#[derive(Debug, Clone, PartialEq)]
pub enum ImportedFile {
    /// One base feature, as [`Document::import_file`] makes it.
    Base(Imported),
    /// The file's assembly as components.
    Components {
        components: Vec<ImportedComponent>,
        /// What the import left out (empty parts and bodies, placements
        /// that could not be made).
        warnings: Vec<String>,
        /// The base feature of bodies the import put straight into the
        /// component it imported into, beside the components (a glTF
        /// file's meshes outside its components, mitcad#1826).
        loose: Option<Imported>,
    },
}

/// The component an import made to hold what the file brought, placed once
/// in the active component at the identity (mitcad#1629): the base feature
/// of a part file, or the top instances of an assembly, are in it.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportWrapper {
    pub component: ComponentUid,
    /// The file's name without its extension, made unique (`bracket (1)`).
    pub name: String,
    pub occurrence: OccurrenceUid,
}

/// Whether a file at `path` is of the formats an import wraps in a
/// component by default (mitcad#1629): STEP, IGES and BRep, glTF
/// (mitcad#1826), whose node trees are components too, and `.serp`
/// (mitcad#1870), by the extension.
fn wrapped_format(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            [
                "step", "stp", "iges", "igs", "brep", "brp", "glb", "gltf", "serp",
            ]
            .iter()
            .any(|known| e.eq_ignore_ascii_case(known))
        })
}

/// The name of the component an import wraps the file in: the file's name
/// without directories and its extension (`bracket` for
/// `/models/bracket.step`).
fn wrapper_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_stem()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("Import")
        .to_owned()
}

/// The entity of STEP files that places a part or an assembly in another.
const ASSEMBLY_ENTITY: &[u8] = b"NEXT_ASSEMBLY_USAGE_OCCURRENCE";

/// What says that a STEP file has 3D annotations as data (mitcad#7236): the
/// entities of dimensions' values, datums and geometric tolerances
/// (`FLATNESS_TOLERANCE(`), and the name of a note's words.
const ANNOTATION_ENTITIES: [&[u8]; 4] = [
    b"DIMENSIONAL_CHARACTERISTIC_REPRESENTATION",
    b"DATUM_FEATURE",
    b"_TOLERANCE(",
    b"semantic text",
];

/// What a STEP file has that an import can be asked about
/// ([`step_contents`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StepContents {
    /// Its product structure places parts at least twice.
    pub assembly: bool,
    /// It has annotations as data (mitcad#7236).
    pub annotations: bool,
}

/// Whether the file at `path` is a STEP file whose product structure
/// places parts at least twice (two or more assembly usages), and whether
/// it has annotations as data, read as text without the kernel: what lets
/// an application offer the choice of [`ImportStructure`] and of the
/// annotations before the import. Other files: neither.
pub fn step_contents(path: &str) -> Result<StepContents, ModelError> {
    let mut contents = StepContents::default();
    let step = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("step") || e.eq_ignore_ascii_case("stp"));
    if !step {
        return Ok(contents);
    }
    let mut file =
        std::fs::File::open(path).map_err(|e| invalid(format!("cannot read {path}: {e}")))?;
    let longest = ANNOTATION_ENTITIES
        .iter()
        .map(|entity| entity.len())
        .fold(ASSEMBLY_ENTITY.len(), usize::max);
    let mut buffer = vec![0u8; 1 << 20];
    // The end of the block before, so that a name across blocks is found.
    let mut filled = 0;
    let mut usages = 0;
    loop {
        let read = file
            .read(&mut buffer[filled..])
            .map_err(|e| invalid(format!("cannot read {path}: {e}")))?;
        let end = filled + read;
        // Every place a name starts at that lies whole in the block, or in
        // what is left of the file; the others wait for the next block.
        let starts = if read == 0 {
            end
        } else {
            end.saturating_sub(longest - 1)
        };
        for at in 0..starts {
            // The names' first letters: most places start none.
            if !matches!(buffer[at], b'N' | b'D' | b'_' | b's') {
                continue;
            }
            let rest = &buffer[at..end];
            usages += usize::from(rest.starts_with(ASSEMBLY_ENTITY));
            contents.annotations = contents.annotations
                || ANNOTATION_ENTITIES
                    .iter()
                    .any(|entity| rest.starts_with(entity));
        }
        contents.assembly = usages >= 2;
        if read == 0 || (contents.assembly && contents.annotations) {
            return Ok(contents);
        }
        buffer.copy_within(starts..end, 0);
        filled = end - starts;
    }
}

/// [`step_contents`]' `assembly`.
pub fn file_has_assembly(path: &str) -> Result<bool, ModelError> {
    step_contents(path).map(|contents| contents.assembly)
}

/// What placing the parts keeps track of.
struct Placing<S> {
    parts: Vec<ImportPart<S>>,
    /// Whether a part has bodies, or places a part that has.
    filled: Vec<bool>,
    /// The component made for each part, and the index of its entry in
    /// `made`.
    components: Vec<Option<(ComponentUid, usize)>>,
    made: Vec<ImportedComponent>,
    /// Each entry's part.
    made_parts: Vec<usize>,
    warnings: Vec<String>,
}

/// The deepest nesting of assemblies placed.
const MAX_DEPTH: usize = 64;

/// Whether part `index` has bodies or places one that has (memoised in
/// `filled`, `None` while unknown).
fn filled_part<S>(
    parts: &[ImportPart<S>],
    kept: &[usize],
    filled: &mut [Option<bool>],
    index: usize,
    depth: usize,
) -> bool {
    if let Some(known) = filled[index] {
        return known;
    }
    if depth > MAX_DEPTH {
        return false;
    }
    // A cycle reads as empty while it is followed.
    filled[index] = Some(false);
    let has = kept[index] > 0
        || parts[index]
            .instances
            .iter()
            .any(|i| i.part < parts.len() && filled_part(parts, kept, filled, i.part, depth + 1));
    filled[index] = Some(has);
    has
}

fn part_name<S>(part: &ImportPart<S>, index: usize) -> String {
    match part.name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => format!("part {index}"),
    }
}

impl<K: Kernel> Document<K> {
    /// Imports a STEP, IGES, BRep, STL, OBJ, glTF or 3MF file: with
    /// [`ImportStructure::Components`] a STEP file whose assembly places
    /// parts comes in as components and occurrences (one component per
    /// distinct part with its bodies once, an occurrence per instance,
    /// sub-assemblies as components placed in theirs; placed in the active
    /// component), every other file, and every file with
    /// [`ImportStructure::Base`], as one base feature
    /// ([`Document::import_file`]; `name` names it). One undo step
    /// (`Import <file>`).
    pub fn import_file_structured(
        &mut self,
        path: &str,
        options: &ReadOptions,
        name: Option<&str>,
        structure: ImportStructure,
    ) -> Result<ImportedFile, ModelError> {
        self.import_file_in(path, options, name, structure, false, false)
            .map(|(imported, ..)| imported)
    }

    /// [`Document::import_file_structured`] wrapped in a new component
    /// named after the file (mitcad#1629): the component is placed once in
    /// the active component at the identity, and the base feature, or the
    /// assembly's top instances, go into it. A name already used gets a
    /// suffix (`bracket (1)`). One undo step with the import.
    pub fn import_file_wrapped(
        &mut self,
        path: &str,
        options: &ReadOptions,
        name: Option<&str>,
        structure: ImportStructure,
    ) -> Result<(ImportedFile, ImportWrapper), ModelError> {
        let (imported, wrapper, _) =
            self.import_file_in(path, options, name, structure, true, false)?;
        let wrapper = wrapper.ok_or_else(|| invalid("the import made no component"))?;
        Ok((imported, wrapper))
    }

    /// [`Document::import_file_structured`], or with `wrap`
    /// [`Document::import_file_wrapped`], with the 3D annotations that a
    /// STEP AP242 file has as data (mitcad#7236): on the bodies imported,
    /// not in the design yet. The API adds them, which measures what they
    /// are about.
    pub fn import_file_annotated(
        &mut self,
        path: &str,
        options: &ReadOptions,
        name: Option<&str>,
        structure: ImportStructure,
        wrap: bool,
    ) -> Result<(ImportedFile, Option<ImportWrapper>, ImportedAnnotations), ModelError> {
        self.import_file_in(path, options, name, structure, wrap, true)
    }

    /// Where a part's annotations go in the design: the bodies its base
    /// feature made of the file's (`kept` of them, the others were
    /// empty), and the occurrence that places them first.
    fn annotation_host(
        &self,
        feature: FeatureUid,
        kept: &[bool],
    ) -> (Vec<Option<BodyUid>>, Option<OccurrencePath>) {
        let mut next = 0;
        let bodies: Vec<Option<BodyUid>> = kept
            .iter()
            .map(|kept| {
                kept.then(|| {
                    next += 1;
                    BodyUid::new(feature, next - 1)
                })
            })
            .collect();
        let occurrence = bodies
            .iter()
            .flatten()
            .next()
            .and_then(|body| self.body_component(*body))
            .filter(|component| *component != ComponentUid::ROOT)
            .and_then(|component| self.assembly().paths_to(component).into_iter().next())
            .map(OccurrencePath);
        (bodies, occurrence)
    }

    /// Whether each body has geometry, as the import keeps them.
    fn bodies_kept(&self, bodies: &[ImportBody<K::Shape>]) -> Vec<bool> {
        bodies
            .iter()
            .map(|body| {
                self.kernel()
                    .body_kind(&body.shape)
                    .is_ok_and(|kind| kind != BodyKind::Empty)
            })
            .collect()
    }

    /// Whether `import_file` wraps the file at `path` in a new component
    /// unless told otherwise (mitcad#1629): a STEP, IGES or BRep file
    /// imported into a design that already has content (a feature or a
    /// component). An empty design, such as one a file is opened as or a
    /// new design with its empty Component1, takes the file as it is.
    pub fn import_wraps_by_default(&self, path: &str) -> bool {
        wrapped_format(path) && self.has_content()
    }

    /// Whether the design has a feature (a sketch too) or a component; a
    /// new design's empty Component1 is none ([`Document::new_design`]).
    pub fn has_content(&self) -> bool {
        self.features().next().is_some()
            || !(self.assembly().is_empty() || self.is_new_design_assembly())
    }

    /// Makes the component an import wraps the file in (mitcad#1629),
    /// placed in the active component at the identity.
    pub(crate) fn add_import_wrapper(&mut self, path: &str) -> Result<ImportWrapper, ModelError> {
        let parent = self.active_component();
        let (component, occurrence) =
            self.add_component(Some(&wrapper_name(path)), parent, Transform::IDENTITY)?;
        Ok(ImportWrapper {
            component,
            name: self.assembly().name(component),
            occurrence,
        })
    }

    /// Undoes the steps after the first `depth` (a failed import), as one
    /// and not kept for Redo. Without the document's monitor: the cancel
    /// that made the import fail (the user's, the memory guard's) would
    /// stop this too and leave the import's steps there (mitcad#6775).
    pub(crate) fn undo_back_to(&mut self, depth: usize) {
        let monitor = self.monitor().cloned();
        self.set_monitor(None);
        let label = self.undo_label().unwrap_or_default().to_owned();
        self.merge_undo(depth, &label);
        while self.undo_depth() > depth && matches!(self.try_undo_dropping(), Ok(Some(_))) {}
        self.set_monitor(monitor);
    }

    /// The import of [`Document::import_file_structured`], with `wrap` in
    /// a new component ([`Document::import_file_wrapped`]), with
    /// `annotated` the file's annotations
    /// ([`Document::import_file_annotated`]).
    fn import_file_in(
        &mut self,
        path: &str,
        options: &ReadOptions,
        name: Option<&str>,
        structure: ImportStructure,
        wrap: bool,
        annotated: bool,
    ) -> Result<(ImportedFile, Option<ImportWrapper>, ImportedAnnotations), ModelError> {
        check_unit(options)?;
        let bare = |(imported, wrapper)| (imported, wrapper, ImportedAnnotations::default());
        // glTF files (mitcad#1826): read by the model, their node trees as
        // components whatever `structure` says (their unit is the metre).
        if super::gltf_import::is_gltf_path(path) {
            return self.import_gltf(path, name, wrap).map(bare);
        }
        // .serp files (mitcad#1870): read by the model, their blocks as
        // components whatever `structure` says.
        if super::serp_import::is_serp_path(path) {
            return self.import_serp(path, name, wrap).map(bare);
        }
        // 3MF files (mitcad#2156): read by the model, a part placed more
        // than once as a component whatever `structure` says (their unit is
        // the file's).
        if super::threemf_import::is_3mf_path(path) {
            return self.import_3mf(path, name, wrap).map(bare);
        }
        let keep = structure == ImportStructure::Components;
        // Stopped inside by the command's monitor (mitcad#2032): a STEP
        // file's transfer stops once the memory guard or the user cancels.
        let AnnotatedFile {
            read,
            annotations,
            pictures_only,
            left_out,
        } = self.read_stoppable(|kernel| {
            let read = if annotated {
                kernel.read_annotated_file(path, options, keep)
            } else {
                kernel
                    .read_file_structure(path, options, keep)
                    .map(AnnotatedFile::bare)
            };
            match read {
                Err(KernelError::Unsupported(_)) => kernel
                    .read_file(path, options)
                    .map(FileRead::Bodies)
                    .map(AnnotatedFile::bare),
                read => read,
            }
        })?;
        let annotations = FileAnnotations {
            annotations,
            pictures_only,
            left_out,
        };
        match read {
            FileRead::Bodies(bodies) => {
                let kept = self.bodies_kept(&bodies);
                let (imported, wrapper) = self.import_read_bodies(path, bodies, name, wrap)?;
                let host = self.annotation_host(imported.feature.uid, &kept);
                let annotations = self.imported_annotations(annotations, &[host]);
                Ok((ImportedFile::Base(imported), wrapper, annotations))
            }
            FileRead::Assembly(assembly) => {
                let kept: Vec<Vec<bool>> = assembly
                    .parts
                    .iter()
                    .map(|part| self.bodies_kept(&part.bodies))
                    .collect();
                let (imported, wrapper, made_parts) = self.import_assembly(path, assembly, wrap)?;
                let mut hosts = vec![(Vec::new(), None); kept.len()];
                if let ImportedFile::Components { components, .. } = &imported {
                    for (component, part) in components.iter().zip(made_parts) {
                        if let Some(feature) = &component.feature {
                            hosts[part] = self.annotation_host(feature.feature.uid, &kept[part]);
                        }
                    }
                }
                let annotations = self.imported_annotations(annotations, &hosts);
                Ok((imported, wrapper, annotations))
            }
        }
    }

    /// The parts of a file's assembly as components (see
    /// [`Document::import_file_structured`]), with `wrap` placed in a new
    /// component named after the file; nothing stays of a failed import.
    /// Also each component's part.
    fn import_assembly(
        &mut self,
        path: &str,
        assembly: ImportAssembly<K::Shape>,
        wrap: bool,
    ) -> Result<(ImportedFile, Option<ImportWrapper>, Vec<usize>), ModelError> {
        let ImportAssembly { mut parts, roots } = assembly;
        let count = parts.len();
        let mut warnings = Vec::new();
        // Empty bodies (a part without geometry) are left out, as in
        // `import_file`.
        let mut kept = Vec::with_capacity(count);
        for (p, part) in parts.iter_mut().enumerate() {
            let named = part_name(part, p);
            let mut bodies = Vec::with_capacity(part.bodies.len());
            for (i, body) in std::mem::take(&mut part.bodies).into_iter().enumerate() {
                let kind = self
                    .kernel()
                    .body_kind(&body.shape)
                    .map_err(|e| invalid(format!("{named}: body {i}: {e}")))?;
                if kind == BodyKind::Empty {
                    warnings.push(format!("{named}: body {i} is empty: left out"));
                } else {
                    bodies.push(body);
                }
            }
            kept.push(bodies.len());
            part.bodies = bodies;
        }
        let mut known = vec![None; count];
        for p in 0..count {
            filled_part(&parts, &kept, &mut known, p, 0);
        }
        let filled: Vec<bool> = known.into_iter().map(|k| k == Some(true)).collect();
        let placed: Vec<_> = roots
            .into_iter()
            .filter(|r| r.part < count && filled[r.part])
            .collect();
        if placed.is_empty() {
            return Err(invalid(format!(
                "{path} has only empty parts ({count}): nothing to import"
            )));
        }
        for (p, part) in parts.iter().enumerate() {
            if kept[p] == 0 && part.instances.is_empty() {
                warnings.push(format!("{} is empty: left out", part_name(part, p)));
            }
        }

        let source = file_name(path);
        let label = format!("Import {source}");
        let depth = self.undo_depth();
        let mut placing = Placing {
            parts,
            filled,
            components: vec![None; count],
            made: Vec::new(),
            made_parts: Vec::new(),
            warnings,
        };
        let wrapper = self.taken_back_if_failed(|doc| {
            let wrapper = if wrap {
                Some(doc.add_import_wrapper(path)?)
            } else {
                None
            };
            let parent = wrapper
                .as_ref()
                .map_or_else(|| doc.active_component(), |w| w.component);
            doc.place_parts(&mut placing, &placed, parent, &source, &label)?;
            doc.merge_undo(depth, &label);
            Ok::<_, ModelError>(wrapper)
        })?;
        Ok((
            ImportedFile::Components {
                components: placing.made,
                warnings: placing.warnings,
                loose: None,
            },
            wrapper,
            placing.made_parts,
        ))
    }

    /// Places the root instances and what they place, then adds the
    /// parts' bodies as one base feature per component.
    fn place_parts(
        &mut self,
        placing: &mut Placing<K::Shape>,
        roots: &[super::ImportInstance],
        parent: ComponentUid,
        source: &str,
        label: &str,
    ) -> Result<(), ModelError> {
        for root in roots {
            self.place_part(placing, root.part, parent, root.transform, 0)?;
        }
        let mut inputs = Vec::new();
        let mut owners = Vec::new();
        for (entry, &part) in placing.made_parts.iter().enumerate() {
            let bodies: Vec<ImportBody<K::Shape>> = std::mem::take(&mut placing.parts[part].bodies);
            if bodies.is_empty() {
                continue;
            }
            inputs.push(BaseInput {
                source: Some(source.to_owned()),
                component: Some(placing.made[entry].component),
                ..BaseInput::new(bodies)
            });
            owners.push(entry);
        }
        if inputs.is_empty() {
            return Ok(());
        }
        // The bodies' colours as their appearances (mitcad#2423).
        let added = self.add_base_features_with(label, inputs, true)?;
        for (entry, imported) in owners.into_iter().zip(added) {
            // What the bodies' and the faces' colours could not do
            // (mitcad#2423, mitcad#2313).
            placing.warnings.extend(imported.warnings.iter().cloned());
            placing.made[entry].feature = Some(imported);
        }
        Ok(())
    }

    /// Places part `index` in `parent`: a new component the first time
    /// (with what it places), an occurrence of that one after.
    fn place_part(
        &mut self,
        placing: &mut Placing<K::Shape>,
        index: usize,
        parent: ComponentUid,
        transform: Transform,
        depth: usize,
    ) -> Result<(), ModelError> {
        let name = part_name(&placing.parts[index], index);
        if depth > MAX_DEPTH {
            placing
                .warnings
                .push(format!("{name}: assemblies nested too deeply: left out"));
            return Ok(());
        }
        if let Some((component, entry)) = placing.components[index] {
            match self.add_occurrence(component, parent, transform) {
                Ok(occurrence) => placing.made[entry].occurrences.push(occurrence),
                // An assembly that contains itself.
                Err(e) => placing.warnings.push(format!("{name}: {e}")),
            }
            return Ok(());
        }
        let file_name = placing.parts[index].name.clone();
        let (component, occurrence) =
            self.add_component(file_name.as_deref(), parent, transform)?;
        let entry = placing.made.len();
        placing.components[index] = Some((component, entry));
        placing.made.push(ImportedComponent {
            component,
            name: self.assembly().name(component),
            occurrences: vec![occurrence],
            feature: None,
        });
        placing.made_parts.push(index);
        let instances = placing.parts[index].instances.clone();
        for instance in instances {
            if instance.part < placing.parts.len() && placing.filled[instance.part] {
                self.place_part(
                    placing,
                    instance.part,
                    component,
                    instance.transform,
                    depth + 1,
                )?;
            }
        }
        Ok(())
    }
}
