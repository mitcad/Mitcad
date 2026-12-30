// SPDX-License-Identifier: MIT
//! Inserted configurable components shared by their values (mitcad#2691;
//! `docs/parameter-forms.md`, "Inserted configurable components" and
//! "Per-occurrence options"; `docs/configurations.md`, "Inserted
//! components").
//!
//! A component inserted with options (a derived part of a library part or
//! a linked design, `component_options.rs`, or a design linked with its
//! components, `link_tree_options.rs`) is one product of its source: the
//! source at its version in the values its user parameters take. Its
//! [`ProductKey`] is those values (after the row, the values given and the
//! cascade), and the expressions of the values bound to this design's
//! parameters, which are compared by their expressions: a value bound to
//! `Width` follows `Width` even while another component has its number.
//!
//! - An insert in the values of a component the design has places that
//!   component again (`reused`).
//! - `set_component_parameters` with `occurrence` changes one occurrence:
//!   it moves to the component of the new values (one the design has, else
//!   one made as Replace Component makes it, so that what joins to it
//!   stays), and a component left without occurrences goes.
//! - A user parameter of the source marked `per_occurrence` is kept per
//!   occurrence: an occurrence with its own value of it is placed by a
//!   **variant**, a component of its own in those values, so that the value
//!   may drive geometry (an embossed label). The variants of one component
//!   differ only in per-occurrence values; to the user they are one
//!   component: a change of the others changes them all, each keeping its
//!   own per-occurrence values, and the bill of materials counts them in
//!   one row.
//! - The bill of materials counts the occurrences of components with
//!   options by their source and values, leaving the per-occurrence values
//!   out, and by their designation; library parts by their designation
//!   alone where the values differ (`bom_parts.rs`, mitcad#7319).
//! - The `form` query of a component and of a library's component before
//!   it is inserted: the source's form in those values.
//! - A name the model gave such a component follows its values (its
//!   designation or its source's name, and a variant's per-occurrence
//!   values after it); a name the user typed stays.
//! - The Browser shows a component with its variants as one entry
//!   ([`Document::variant_families`], [`Document::per_occurrence_values`],
//!   the `components` query's `variants` and `per_occurrence`).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::component_options::{
    check_change, naming, record_of, recorded_standard, trial_values_in,
};
use super::link_tree_options::{as_inputs, configure_tree, is_bound, option_text, release_texts};
use super::mounts::{Inserted, MountFrame, SourceMount};
use super::timeline_entries::TimelineEntryKind;
use super::{
    ComponentOptions, DocState, Document, Form, InsertOptions, LibraryPart, ModelError,
    OptionsChange, OptionsChanged, ReplaceOptions, ReplaceWith, invalid,
};
use crate::assembly::Occurrence;
use crate::build::{LibrarySourceDef, SourceId};
use crate::expr::{DEFAULT_DECIMALS, ParamKind, format_value};
use crate::features::{FeatureDef, ValueInput};
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::library::{LibraryRef, LibraryRequest};
use crate::modeled_threads::DesignThreads;
use crate::parameters::Parameter;
use crate::part_options::{self, BrokenRule, OptionMove, PartValue};
use crate::transform::Transform;
use mitcad_model_base::internal::values::split_named;

/// What makes an inserted configured component the product it is: its
/// source, the values of the source's user parameters, the expressions
/// of the values bound to this design's parameters, and the values kept
/// per occurrence.
#[derive(Debug, Clone)]
pub(crate) struct ProductKey {
    pub source: SourceId,
    /// Every user parameter of the configured source but those kept per
    /// occurrence: a number (mm or rad) or a text.
    pub values: BTreeMap<String, PartValue>,
    /// The options bound to this design's parameters: their expressions,
    /// as compared ([`compared`]).
    pub bound: BTreeMap<String, String>,
    /// The values of the parameters kept per occurrence.
    pub per_occurrence: BTreeMap<String, PartValue>,
    /// Its threads are modeled (mitcad#6716).
    pub modeled_threads: bool,
}

/// Whether two values are the same: numbers within rounding.
pub(super) fn same_value(a: &PartValue, b: &PartValue) -> bool {
    match (a, b) {
        (PartValue::Number(x), PartValue::Number(y)) => {
            (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0)
        }
        (PartValue::Text(x), PartValue::Text(y)) => x == y,
        _ => false,
    }
}

fn same_values(a: &BTreeMap<String, PartValue>, b: &BTreeMap<String, PartValue>) -> bool {
    a.len() == b.len()
        && a.iter()
            .all(|(name, x)| b.get(name).is_some_and(|y| same_value(x, y)))
}

/// An expression as compared: without a name before it and without
/// spaces.
fn compared(text: &str) -> String {
    let expression = split_named(text).map_or(text, |(_, rest)| rest);
    expression.chars().filter(|c| !c.is_whitespace()).collect()
}

/// A parameter's value as a part takes it.
pub(super) fn part_value(p: &Parameter) -> PartValue {
    match p.text() {
        Some(text) => PartValue::Text(text.to_owned()),
        None => PartValue::Number(p.value()),
    }
}

/// The names of a design's user parameters kept per occurrence
/// (`per_occurrence`).
pub(crate) fn per_occurrence_names(state: &DocState) -> BTreeSet<String> {
    state
        .parameter_forms
        .iter()
        .filter(|(_, form)| form.per_occurrence)
        .filter_map(|(id, _)| state.parameters.get(*id))
        .filter(|p| p.kind() == ParamKind::User)
        .map(|p| p.name().to_owned())
        .collect()
}

/// The per-occurrence values of a configured source as texts, by name: a
/// text as it is, a number in its unit.
fn per_occurrence_values(state: &DocState) -> BTreeMap<String, String> {
    per_occurrence_names(state)
        .into_iter()
        .filter_map(|name| {
            let p = state.parameters.get(state.parameters.find(&name)?)?;
            let text = match p.text() {
                Some(text) => text.to_owned(),
                None => format_value(p.value(), p.unit(), DEFAULT_DECIMALS),
            };
            Some((name, text))
        })
        .collect()
}

/// The per-occurrence values of a configured source as texts, by name, the
/// empty ones left out: what a variant's name shows.
pub(super) fn per_occurrence_texts(state: &DocState) -> Vec<String> {
    per_occurrence_values(state)
        .into_values()
        .filter(|text| !text.trim().is_empty())
        .collect()
}

/// A name the model gives a component with options: `base` (a library
/// part's designation, else its source's name), followed by its
/// per-occurrence values when it is a variant named after them
/// (`Cable box 60 (Shelf A)`).
pub(super) fn with_values(base: &str, per: &[String]) -> String {
    if per.is_empty() {
        base.to_owned()
    } else {
        format!("{base} ({})", per.join(", "))
    }
}

/// The automatic name `name` was given from `old` (a base and the
/// per-occurrence values) and the one `new` gives in its place: the base
/// alone, or the base and the values when the name showed them; with a
/// free name's ` (k)` too (mitcad#2030). None for a name the user typed.
fn automatic_form(
    name: &str,
    old: (&str, &[String]),
    new: (&str, &[String]),
) -> Option<(String, String)> {
    let ((old_base, old_per), (new_base, new_per)) = (old, new);
    if new_base.trim().is_empty() {
        return None;
    }
    let shown = with_values(old_base, old_per);
    if !old_per.is_empty() && crate::build::is_automatic_name(name, &shown) {
        return Some((shown, with_values(new_base, new_per)));
    }
    crate::build::is_automatic_name(name, old_base)
        .then(|| (old_base.to_owned(), new_base.to_owned()))
}

/// The name a component named `name` by the model takes when its values
/// change from `old` to `new` (each a base and the per-occurrence values,
/// [`automatic_form`]), before it is made free; None when the name is the
/// user's own or stays (mitcad#2691: `Cable box 60 (A)` with Width 80 is
/// `Cable box 80 (A)`).
pub(super) fn renamed_after_values(
    name: &str,
    old: (&str, &[String]),
    new: (&str, &[String]),
) -> Option<String> {
    let (from, to) = automatic_form(name, old, new)?;
    (from != to).then_some(to)
}

/// The options of a design's components, each configured once however
/// often it is asked for (mitcad#7018): for one question about all of them
/// (the `components` query), while the design does not change.
#[derive(Default)]
pub struct OptionsOnce(RefCell<BTreeMap<ComponentUid, Option<Rc<ComponentOptions>>>>);

impl OptionsOnce {
    /// [`Document::component_options`], worked out at the first call.
    pub fn of<K: Kernel>(
        &self,
        doc: &Document<K>,
        component: ComponentUid,
    ) -> Option<Rc<ComponentOptions>> {
        if let Some(known) = self.0.borrow().get(&component) {
            return known.clone();
        }
        let options = doc.component_options(component).map(Rc::new);
        self.0.borrow_mut().insert(component, options.clone());
        options
    }
}

/// A component whose source keeps values per occurrence, with its variants
/// (mitcad#2691): what the Browser shows as one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantFamily {
    /// The entry's name: the first component's name without the
    /// per-occurrence values it shows.
    pub name: String,
    /// The component and its variants, in the design's order.
    pub components: Vec<ComponentUid>,
}

impl ProductKey {
    /// The key of the source `source` configured as `configured`, its
    /// values as written `parameters` and the names of those bound to this
    /// design's parameters.
    pub(crate) fn of(
        source: SourceId,
        configured: &DocState,
        parameters: &BTreeMap<String, String>,
        bound: &BTreeSet<String>,
    ) -> Self {
        let per = per_occurrence_names(configured);
        let mut values = BTreeMap::new();
        let mut per_occurrence = BTreeMap::new();
        for p in configured
            .parameters
            .iter()
            .filter(|p| p.kind() == ParamKind::User)
        {
            let name = p.name().to_owned();
            if per.contains(&name) {
                per_occurrence.insert(name, part_value(p));
            } else {
                values.insert(name, part_value(p));
            }
        }
        let bound = bound
            .iter()
            .filter_map(|name| Some((name.clone(), compared(parameters.get(name)?))))
            .collect();
        Self {
            source,
            values,
            bound,
            per_occurrence,
            modeled_threads: false,
        }
    }

    /// The key of the same product with its threads modeled, or not
    /// (mitcad#6716).
    pub(crate) fn with_modeled_threads(mut self, modeled: bool) -> Self {
        self.modeled_threads = modeled;
        self
    }

    /// The same product but for the values kept per occurrence: variants
    /// of one component.
    pub(crate) fn same_product(&self, other: &Self) -> bool {
        self.source == other.source
            && self.modeled_threads == other.modeled_threads
            && self.bound == other.bound
            && same_values(&self.values, &other.values)
    }

    /// The same product in every value.
    pub(crate) fn same(&self, other: &Self) -> bool {
        self.same_product(other) && same_values(&self.per_occurrence, &other.per_occurrence)
    }
}

/// Whether two identities of [`Document::bom_identity`] are the same.
pub(crate) fn same_bom_identity(
    a: &(SourceId, BTreeMap<String, PartValue>),
    b: &(SourceId, BTreeMap<String, PartValue>),
) -> bool {
    a.0 == b.0 && same_values(&a.1, &b.1)
}

/// What a change of options would make of a component: its key, its values
/// as written after the cascade, its row, the cascade's moves and the rule
/// a bound value breaks, and the source configured.
pub(super) struct WouldBe {
    pub key: ProductKey,
    pub parameters: BTreeMap<String, String>,
    pub config: Option<String>,
    pub moves: Vec<OptionMove>,
    pub broken: Option<BrokenRule>,
    pub state: DocState,
}

/// The form of an inserted component with options, or of a library's
/// component before it is inserted (the `form` query with `component` or
/// with `library`, mitcad#2691): its source's form in its values.
#[derive(Debug, Clone)]
pub struct ComponentForm {
    /// The source's form ([`DocState::form`]) in the values.
    pub form: Form,
    /// The values as written, by option: expressions of this design's
    /// parameters or constants (a value the cascade moved as it moved it).
    pub parameters: BTreeMap<String, String>,
    /// The options bound to this design's parameters: the form shows them
    /// driven.
    pub bound: BTreeSet<String>,
    /// The row it starts from (None: the source's default row).
    pub config: Option<String>,
    /// The row its values match, and the designation they give it.
    pub row: Option<String>,
    pub designation: String,
    /// The rule a bound value breaks, or why the source cannot be made.
    pub error: Option<String>,
    /// A library's component: the constants the cascade moved and the rule
    /// a bound value breaks, as `insert_component` would report them.
    pub moves: Vec<OptionMove>,
    pub refused: Option<BrokenRule>,
    /// A library's component: its record (library, version read,
    /// component).
    pub library: Option<LibraryRef>,
    /// An inserted component's variants: the components of the same source
    /// and values but for those kept per occurrence.
    pub variants: Vec<ComponentUid>,
    /// The source's threads in the values, and whether the component has
    /// them modeled (mitcad#6716).
    pub threads: DesignThreads,
    pub modeled_threads: bool,
}

impl<K: Kernel> Document<K> {
    /// The source a component's options are read from: a derived part's
    /// (not a BUILD part's) or a design linked with its components and
    /// options; None for another component. A design linked with chosen
    /// parts in a preset or options (mitcad#3958) has none here: it is
    /// never shared with another insert, which may hold other parts or the
    /// whole design, and has no variants.
    pub(crate) fn options_source(&self, component: ComponentUid) -> Option<SourceId> {
        let c = self.state.assembly.component(component)?;
        if c.build.is_some() || c.link.as_ref().is_some_and(|l| l.parts.is_some()) {
            return None;
        }
        if let Some(part) = self.state.options_part(component) {
            return match self.state.entry(part).map(|e| &e.def) {
                Some(FeatureDef::DerivedPart(def)) => Some(def.source),
                _ => None,
            };
        }
        if c.library.is_some() {
            return None;
        }
        c.link
            .as_ref()?
            .tree
            .as_ref()?
            .options
            .as_ref()
            .map(|o| o.source)
    }

    /// The key of a component with options; None for another component or
    /// one whose source cannot be configured.
    pub(crate) fn product_key(&self, component: ComponentUid) -> Option<ProductKey> {
        let source = self.options_source(component)?;
        let options = self.component_options(component)?;
        let configured = options.configured.as_ref()?;
        Some(
            ProductKey::of(
                source,
                &configured.state,
                &options.parameters,
                &options.bound,
            )
            .with_modeled_threads(options.modeled_threads),
        )
    }

    /// The components with options of `key`'s source, but `except` and
    /// those inside a linked design.
    fn candidates(&self, source: SourceId, except: Option<ComponentUid>) -> Vec<ComponentUid> {
        let a = &self.state.assembly;
        a.components
            .iter()
            .map(|c| c.uid)
            .filter(|uid| Some(*uid) != except && a.linked_in(*uid).is_none())
            .filter(|uid| self.options_source(*uid) == Some(source))
            .collect()
    }

    /// A component of the design that is the product `key` (named `name`
    /// when given), but `except`.
    pub(crate) fn reusable(
        &self,
        key: &ProductKey,
        name: Option<&str>,
        except: Option<ComponentUid>,
    ) -> Option<ComponentUid> {
        self.candidates(key.source, except)
            .into_iter()
            .filter(|uid| name.is_none_or(|name| self.state.assembly.name(*uid) == name))
            .find(|uid| self.product_key(*uid).is_some_and(|k| k.same(key)))
    }

    /// The variants of a component: the other components of its source in
    /// its values but for those kept per occurrence. None when its source
    /// keeps no value per occurrence.
    pub(crate) fn variants(&self, component: ComponentUid) -> Vec<ComponentUid> {
        let Some(key) = self.product_key(component) else {
            return Vec::new();
        };
        if key.per_occurrence.is_empty() {
            return Vec::new();
        }
        self.candidates(key.source, Some(component))
            .into_iter()
            .filter(|uid| self.product_key(*uid).is_some_and(|k| k.same_product(&key)))
            .collect()
    }

    /// The variants of a component with options:
    /// the other components of its source in its values but for those its
    /// source keeps per occurrence, which the user sees as one component.
    pub fn component_variants(&self, component: ComponentUid) -> Vec<ComponentUid> {
        self.variants(component)
    }

    /// The values a component with options keeps per occurrence, as texts
    /// by parameter (a text as it is, a number in its unit; mitcad#2691);
    /// None for a component whose source keeps none per occurrence.
    pub fn per_occurrence_values(
        &self,
        component: ComponentUid,
    ) -> Option<BTreeMap<String, String>> {
        self.per_occurrence_values_in(component, &OptionsOnce::default())
    }

    /// [`Document::per_occurrence_values`] with the options read `once`.
    pub fn per_occurrence_values_in(
        &self,
        component: ComponentUid,
        once: &OptionsOnce,
    ) -> Option<BTreeMap<String, String>> {
        self.options_source(component)?;
        let options = once.of(self, component)?;
        let values = per_occurrence_values(&options.configured.as_ref()?.state);
        (!values.is_empty()).then_some(values)
    }

    /// The per-occurrence values of a component's source now, as its name
    /// shows them; empty for another component.
    pub(super) fn per_occurrence_texts_of(&self, component: ComponentUid) -> Vec<String> {
        self.component_options(component)
            .and_then(|o| o.configured)
            .map(|c| per_occurrence_texts(&c.state))
            .unwrap_or_default()
    }

    /// The components with variants (mitcad#2691), each family once, in
    /// the order of its first component: the Browser shows each as one
    /// entry. Each component's source is configured once.
    pub fn variant_families(&self) -> Vec<VariantFamily> {
        self.variant_families_in(&OptionsOnce::default())
    }

    /// [`Document::variant_families`] with the options read `once`.
    pub fn variant_families_in(&self, once: &OptionsOnce) -> Vec<VariantFamily> {
        let a = &self.state.assembly;
        let linked = a.linked_in_all();
        let mut keyed = Vec::new();
        for c in &a.components {
            if linked.contains_key(&c.uid) || self.options_source(c.uid).is_none() {
                continue;
            }
            let Some(options) = once.of(self, c.uid) else {
                continue;
            };
            let Some(configured) = options.configured.as_ref() else {
                continue;
            };
            let key = ProductKey::of(
                options.source,
                &configured.state,
                &options.parameters,
                &options.bound,
            )
            .with_modeled_threads(options.modeled_threads);
            if key.per_occurrence.is_empty() {
                continue;
            }
            keyed.push((c.uid, key, per_occurrence_texts(&configured.state)));
        }
        let mut families: Vec<(VariantFamily, ProductKey)> = Vec::new();
        for (uid, key, per) in keyed {
            if let Some(found) = families.iter_mut().find(|f| f.1.same_product(&key)) {
                found.0.components.push(uid);
                continue;
            }
            let name = a.name(uid);
            let shown = with_values("", &per);
            let name = if per.is_empty() {
                name
            } else {
                name.strip_suffix(&shown)
                    .filter(|base| !base.trim().is_empty())
                    .map_or_else(|| name.clone(), str::to_owned)
            };
            families.push((
                VariantFamily {
                    name,
                    components: vec![uid],
                },
                key,
            ));
        }
        families
            .into_iter()
            .map(|(family, _)| family)
            .filter(|family| family.components.len() > 1)
            .collect()
    }

    /// What the bill of materials counts a component with options as: its
    /// source and its values but those kept per occurrence (a value bound
    /// to this design's parameters by the value it has). None for another
    /// component.
    pub(crate) fn bom_identity(
        &self,
        component: ComponentUid,
    ) -> Option<(SourceId, BTreeMap<String, PartValue>)> {
        let key = self.product_key(component)?;
        Some((key.source, key.values))
    }

    /// Another occurrence of the component `made` placed as an insert
    /// places it (at the transform, or by a mount frame), in one undo step
    /// `undo`: an insert in the values of a component the design has.
    /// `source` is its design in those values, in which the part's height
    /// above its feet is measured (mitcad#2949).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn place_shared(
        &mut self,
        made: ComponentUid,
        source: &DocState,
        options: &InsertOptions,
        parent: ComponentUid,
        undo: String,
        moves: Vec<OptionMove>,
        broken: Option<BrokenRule>,
    ) -> Result<Inserted, ModelError> {
        // (The parent is editable: neither it nor one of its components.)
        let name = self.state.assembly.name(made);
        // Its mount frames, its own joint origins on them, and those that
        // ride on the components made for a linked design's components
        // (mitcad#4955), each in its coordinates as the design places it.
        let tree = self
            .state
            .assembly
            .component(made)
            .and_then(|c| c.link.as_ref())
            .and_then(|l| l.tree.clone());
        let own: Vec<_> = self
            .frames_under(made)
            .into_iter()
            .filter(|f| {
                f.frame.path.is_empty()
                    || tree.as_ref().is_some_and(|t| {
                        self.state
                            .entry(f.frame.feature)
                            .is_some_and(|e| t.holds(e.component))
                    })
            })
            .collect();
        let frames: Vec<MountFrame> = own.iter().map(|f| f.frame.clone()).collect();
        let a = &self.state.assembly;
        let mut mounts: Vec<SourceMount> = own
            .iter()
            .map(|f| SourceMount {
                spec: f.frame.spec.clone(),
                feature: f.frame.feature,
                frame: f
                    .frame
                    .path
                    .iter()
                    .fold(Transform::IDENTITY, |t, o| {
                        t.after(
                            &a.occurrence(*o)
                                .map_or(Transform::IDENTITY, |x| x.transform),
                        )
                    })
                    .after(&f.local),
                part_height: None,
                inside: None,
            })
            .collect();
        // How high it reaches above its feet (mitcad#2912): measured in its
        // design in these values, as the first insert measured it
        // (mitcad#2949).
        if options.mount.is_some() {
            let file = self
                .state
                .assembly
                .component(made)
                .and_then(|c| c.link.as_ref())
                .map_or_else(|| name.clone(), |link| link.path.clone());
            self.measure_source_feet(source, &file, &mut mounts)?;
        }
        let plan = match &options.mount {
            Some(mount) => Some(self.plan_mount(&mounts, mount, &name)?),
            None => None,
        };
        // A design linked as its one component (mitcad#2429): where the
        // design's root places that one.
        let top = self
            .state
            .assembly
            .component(made)
            .and_then(|c| c.link.as_ref())
            .and_then(|l| l.tree.as_ref())
            .and_then(|t| t.top);
        let dropped = match &top {
            Some(top) => options.transform.after(&top.placement),
            None => options.transform,
        };
        let transform = plan.as_ref().map_or(dropped, |p| p.placement);
        let inserted = self.apply(|state| {
            let occurrence = state.assembly.place(made, parent, transform);
            // Another placement of a linked design whose mechanism can
            // move: Flexible, as a new one is (mitcad#3608).
            state.flexible_by_default(occurrence);
            let joint = match &plan {
                Some(plan) => Some(super::mounts::attach_mount(
                    state, parent, occurrence, &frames, plan,
                )?),
                None => None,
            };
            // Another placement: no feature says when (mitcad#6671); a
            // mount shows as its joint.
            if joint.is_none() {
                let library = state
                    .assembly
                    .component(made)
                    .is_some_and(|c| c.library.is_some());
                let kind = if library {
                    TimelineEntryKind::InsertFromLibrary
                } else {
                    TimelineEntryKind::InsertComponent
                };
                state.record_timeline_entry(state.marker, kind, occurrence);
            }
            let inserted = Inserted {
                component: made,
                occurrence,
                joint,
                frames,
                plan,
                moves,
                broken,
                reused: true,
                others: Vec::new(),
            };
            Ok((undo, inserted))
        })?;
        // What failed in its design (mitcad#7658), as a new one says it.
        self.say_failures(made);
        Ok(inserted)
    }

    /// What `change` would make of `component` (its options `options`):
    /// its values as written changed, configured in its row or the new
    /// one, as the component itself is configured. `refusing`: values that
    /// no row of its source's table has together are refused, as the
    /// command does (mitcad#6281); else the moves say it, as a form shows.
    fn would_be(
        &self,
        component: ComponentUid,
        options: &ComponentOptions,
        change: &OptionsChange,
        refusing: bool,
    ) -> Result<WouldBe, ModelError> {
        let source = self
            .state
            .library_sources
            .get(options.source)
            .ok_or_else(|| {
                invalid(format!(
                    "library source {} is not in the design",
                    options.source
                ))
            })?;
        let label = source.label();
        // A part cut to length with its length an option at any library
        // version, as the component itself is configured (mitcad#5168).
        let design = source
            .state()
            .map_err(|e| invalid(format!("{label}: {e}")))?;
        let mut texts = options.parameters.clone();
        // Its own values that go with the row it would leave (mitcad#6281).
        let given: BTreeSet<String> = change.parameters.keys().cloned().collect();
        release_texts(source, &design, &mut texts, &given, change.config.is_some());
        for (option, value) in &change.parameters {
            match value {
                Some(value) => {
                    texts.insert(option.clone(), option_text(&design, option, value));
                }
                None => {
                    texts.remove(option);
                }
            }
        }
        let config = change.config.clone().or_else(|| options.config.clone());
        let (configured, parameters) = if self.state.options_part(component).is_none() {
            let made = configure_tree(
                &self.state.parameters,
                &design,
                &label,
                config.as_deref(),
                &texts,
            )?;
            (made.configured, made.parameters)
        } else {
            if let Some(row) = &config
                && design.configurations.row(row).is_none()
            {
                return Err(invalid(format!(
                    "{label} has no configuration {row} (its rows: {})",
                    super::library_parts::row_names(&design.configurations)
                )));
            }
            let (values, pinned) =
                trial_values_in(&self.state.parameters, &design, &label, &as_inputs(&texts))?;
            let configured =
                part_options::configure_state(&design, &label, config.as_deref(), &values, &pinned)
                    .map_err(invalid)?;
            let mut parameters = texts;
            for moved in &configured.moves {
                parameters.insert(moved.option.clone(), moved.to_expression.clone());
            }
            (configured, parameters)
        };
        let bound: BTreeSet<String> = parameters
            .iter()
            .filter(|(_, text)| is_bound(text))
            .map(|(name, _)| name.clone())
            .collect();
        if refusing {
            check_change(source, &configured, change, &bound)?;
        }
        let part_options::ConfiguredSource {
            state,
            moves,
            broken,
            ..
        } = configured;
        let modeled_threads = change.modeled_threads.unwrap_or(options.modeled_threads);
        if refusing && change.modeled_threads == Some(true) {
            super::check_modeled_threads(&state, &label)?;
        }
        let key = ProductKey::of(options.source, &state, &parameters, &bound)
            .with_modeled_threads(modeled_threads);
        Ok(WouldBe {
            key,
            parameters,
            config,
            moves,
            broken,
            state,
        })
    }

    /// The replacement Replace Component inserts for an occurrence of
    /// `component` in other values: its library part at its version, in
    /// the row `config`, or its linked file.
    pub(super) fn remade(
        &self,
        component: ComponentUid,
        config: Option<&str>,
    ) -> Result<ReplaceWith, ModelError> {
        let c = self
            .state
            .assembly
            .component(component)
            .ok_or_else(|| invalid(format!("component {component} does not exist")))?;
        match (&c.library, &c.link) {
            (Some(library), _) => Ok(ReplaceWith::Library {
                part: LibraryPart {
                    library: library.library.clone(),
                    url: library.url.clone(),
                    rev: library.rev.clone(),
                    component: library.component.clone(),
                    config: config.map(str::to_owned),
                    standard: library.standard.clone(),
                    part: library.part.as_ref().map(|p| p.id.clone()),
                },
                link: true,
            }),
            (None, Some(link)) => Ok(ReplaceWith::File {
                path: link.path.clone(),
                link: true,
            }),
            (None, None) => Err(invalid(format!(
                "{} is not a library part or a linked design",
                c.name
            ))),
        }
    }

    /// The name of a variant of `component` (its options `options`) in the
    /// values `wanted`, before it is made free: its name without its own
    /// per-occurrence values, followed by the new ones (`Cable box 60 (Shelf
    /// A)`).
    fn variant_name(
        &self,
        component: ComponentUid,
        options: &ComponentOptions,
        wanted: &WouldBe,
    ) -> String {
        let name = self.state.assembly.name(component);
        let old = options
            .configured
            .as_ref()
            .map(|c| per_occurrence_texts(&c.state))
            .unwrap_or_default();
        let base = if old.is_empty() {
            name.as_str()
        } else {
            name.strip_suffix(&format!(" ({})", old.join(", ")))
                .unwrap_or(name.as_str())
        };
        with_values(base, &per_occurrence_texts(&wanted.state))
    }

    /// What the model names a component with options after but for its
    /// per-occurrence values, with its source configured as `state` in the
    /// row `config`: a library part's designation, else what its design
    /// calls it (mitcad#7917), else its source's name (as an insert names
    /// it).
    fn automatic_base(
        &self,
        component: ComponentUid,
        source: SourceId,
        state: &DocState,
        config: Option<&str>,
    ) -> Option<String> {
        let source = self.state.library_sources.get(source)?;
        let library = self
            .state
            .assembly
            .component(component)
            .is_some_and(|c| c.library.is_some());
        if library {
            let combination = part_options::combination(
                state,
                config,
                &naming(source, false, recorded_standard(&self.state, component)),
                &BTreeMap::new(),
            );
            if !combination.designation.is_empty() {
                return Some(combination.designation);
            }
        }
        let base = self.state.source_name_base(component);
        Some(base.unwrap_or(&source.name).to_owned())
    }

    /// The name of the component an occurrence of `component` (its options
    /// `options`) moves to in the values `wanted` (mitcad#2691), before it
    /// is made free: when the model named `component`, the name it gives
    /// those values (`Cable box 60 (Shelf A)` moved to Width 80: `Cable box
    /// 80 (Shelf A)`); None (the insert's own name) for a name the user
    /// typed.
    fn moved_name(
        &self,
        component: ComponentUid,
        options: &ComponentOptions,
        wanted: &WouldBe,
    ) -> Option<String> {
        let configured = options.configured.as_ref()?;
        let old_base = self.automatic_base(
            component,
            options.source,
            &configured.state,
            options.config.as_deref(),
        )?;
        let new_base = self.automatic_base(
            component,
            options.source,
            &wanted.state,
            wanted.config.as_deref(),
        )?;
        let old_per = per_occurrence_texts(&configured.state);
        let new_per = per_occurrence_texts(&wanted.state);
        let name = self.state.assembly.name(component);
        let (_, to) = automatic_form(&name, (&old_base, &old_per), (&new_base, &new_per))?;
        Some(to)
    }

    /// Moves the features of `component` (and the components placed in it)
    /// to before those of `before` when they come after them on the
    /// timeline, so that what joins to `before`'s occurrences can join to
    /// it instead: its features use only one another and parameters.
    fn bring_before(
        &mut self,
        component: ComponentUid,
        before: ComponentUid,
    ) -> Result<(), ModelError> {
        let inside = |state: &DocState, root: ComponentUid| -> BTreeSet<ComponentUid> {
            let mut inside = BTreeSet::from([root]);
            let mut todo = vec![root];
            while let Some(c) = todo.pop() {
                for o in state.assembly.children(c) {
                    if inside.insert(o.component) {
                        todo.push(o.component);
                    }
                }
            }
            inside
        };
        let moved = inside(&self.state, component);
        let old = inside(&self.state, before);
        let features = &self.state.features;
        let first_moved = features.iter().position(|f| moved.contains(&f.component));
        let first_old = features.iter().position(|f| old.contains(&f.component));
        let (Some(from), Some(to)) = (first_moved, first_old) else {
            return Ok(());
        };
        if from < to {
            return Ok(());
        }
        let name = self.state.assembly.name(component);
        self.apply(|state| {
            let (block, mut rest): (Vec<_>, Vec<_>) = std::mem::take(&mut state.features)
                .into_iter()
                .partition(|f| moved.contains(&f.component));
            let tail = rest.split_off(to);
            rest.extend(block);
            rest.extend(tail);
            state.features = rest;
            Ok((format!("Move {name} Earlier"), ()))
        })
    }

    /// Removes a component that no occurrence places (its last one moved to
    /// another component), with its features; None when it is still
    /// placed.
    fn remove_unplaced(
        &mut self,
        component: ComponentUid,
    ) -> Result<Option<ComponentUid>, ModelError> {
        let a = &self.state.assembly;
        if !a.exists(component) || a.occurrences_of(component).next().is_some() {
            return Ok(None);
        }
        let name = a.name(component);
        self.apply(|state| {
            state.delete_components(BTreeSet::from([component]));
            Ok((format!("Delete {name}"), ()))
        })?;
        Ok(Some(component))
    }

    /// The occurrence whose options are to change with those of
    /// `component`; refused when it places another component.
    pub(super) fn own_occurrence(
        &self,
        component: ComponentUid,
        occurrence: OccurrenceUid,
    ) -> Result<&Occurrence, ModelError> {
        let a = &self.state.assembly;
        let o = a
            .occurrence(occurrence)
            .ok_or_else(|| invalid(format!("occurrence {occurrence} does not exist")))?;
        if o.component != component {
            let place = a.occurrence_name(occurrence);
            let name = a.name(component);
            return Err(invalid(format!("{place} is not an occurrence of {name}")));
        }
        Ok(o)
    }

    /// `set_component_parameters` with `occurrence`, and
    /// `set_occurrence_parameters` (`variant`: the new component, when one
    /// is made, is named as a variant): the occurrence moves to the
    /// component of the new values, one the design has or one made as
    /// Replace Component makes it; a component left without occurrences
    /// goes. The only occurrence of a component with no other in the new
    /// values (and not a variant) changes in place. One undo step, `Change
    /// Options of Cable box:2`.
    pub(super) fn set_occurrence_options(
        &mut self,
        change: &OptionsChange,
        occurrence: OccurrenceUid,
        variant: bool,
    ) -> Result<OptionsChanged, ModelError> {
        let component = change.component;
        let o = self.own_occurrence(component, occurrence)?;
        let a = &self.state.assembly;
        let place = a.occurrence_name(occurrence);
        let name = a.name(component);
        if o.pattern.is_some() {
            return Err(invalid(format!(
                "{place} is a copy a Pattern at Points makes: change the options of {name} in \
                 all its places"
            )));
        }
        if a.component(component).is_some_and(|c| c.build.is_some()) {
            return Err(invalid(format!(
                "{name} is a BUILD part: its occurrences share its options"
            )));
        }
        if change.is_empty() {
            return Err(invalid("set_component_parameters: nothing to change"));
        }
        let count = a.occurrences_of(component).count();
        // Chosen parts linked in a preset or options (mitcad#3958): its
        // occurrences share them; another component would link the whole
        // design.
        if a.component(component)
            .and_then(|c| c.link.as_ref())
            .is_some_and(|l| l.parts.is_some())
        {
            if count == 1 && !variant {
                let mut changed = self.set_options_in_place(&OptionsChange {
                    occurrence: None,
                    ..change.clone()
                })?;
                changed.occurrence = Some(occurrence);
                return Ok(changed);
            }
            return Err(invalid(format!(
                "{name} links chosen parts of its design, so its occurrences share its options: \
                 change them for all its occurrences"
            )));
        }
        let options = match self.component_options(component) {
            Some(options) if self.options_source(component).is_some() => options,
            _ => {
                return Err(invalid(format!(
                    "{name} has no options of its own: insert a library part or a linked design \
                     with `parameters`"
                )));
            }
        };
        let wanted = self.would_be(component, &options, change, true)?;
        let target = self.reusable(&wanted.key, None, Some(component));
        if target.is_none() && count == 1 && !variant {
            let mut changed = self.set_options_in_place(&OptionsChange {
                occurrence: None,
                ..change.clone()
            })?;
            changed.occurrence = Some(occurrence);
            return Ok(changed);
        }
        let c = self.state.assembly.component(component);
        let file = c.is_some_and(|c| c.library.is_none());
        // A design not saved yet reads the file from where its insert read
        // it (mitcad#2691).
        let base = c
            .and_then(|c| c.link.as_ref())
            .filter(|_| file)
            .and_then(|link| self.link_folder(&link.path));
        // A new component's name: a variant's, or the one its values give.
        let given = match (target, variant) {
            (Some(_), _) => None,
            (None, true) => Some(self.variant_name(component, &options, &wanted)),
            (None, false) => self.moved_name(component, &options, &wanted),
        };
        let name = given
            .as_deref()
            .map(|given| self.state.free_component_name(given));
        // It is named after its design as this one is (mitcad#7917).
        let naming = self.state.link_naming(component);
        let replace = match target {
            Some(target) => ReplaceOptions {
                occurrence,
                own_values: false,
                all: false,
                with: ReplaceWith::Component(target),
                base: None,
                name: None,
                parameters: None,
                config: None,
                modeled_threads: false,
            },
            None => ReplaceOptions {
                occurrence,
                own_values: true,
                all: false,
                with: self.remade(component, wanted.config.as_deref())?,
                base,
                name,
                parameters: Some(as_inputs(&wanted.parameters)),
                config: if file { wanted.config.clone() } else { None },
                modeled_threads: wanted.key.modeled_threads,
            },
        };
        let label = format!("Change Options of {place}");
        let depth = self.undo_depth();
        // A linked design's component made for the occurrence has its origins
        // hidden or shown as the one it came from (mitcad#7607).
        let there: Option<BTreeSet<ComponentUid>> = (file && target.is_none()).then(|| {
            let components = &self.state.assembly.components;
            components.iter().map(|c| c.uid).collect()
        });
        let (new, removed) = self.as_one_step(|doc| {
            if let Some(target) = target {
                doc.bring_before(target, component)?;
            }
            let replaced = doc.replace_own_options(&replace, None)?;
            if let Some(there) = &there {
                doc.take_origins_setting(component, replaced.component, there);
            }
            if let Some(given) = given.as_deref().filter(|_| file) {
                doc.name_as_variant(replaced.component, naming.as_ref(), given)?;
            }
            let removed = doc.remove_unplaced(component)?;
            Ok((replaced.component, removed))
        })?;
        self.merge_undo(depth, &label);
        let part = self
            .component_options(new)
            .map(|o| o.part)
            .ok_or_else(|| invalid(format!("{} has no options", self.state.assembly.name(new))))?;
        Ok(OptionsChanged {
            component: new,
            part,
            moves: wanted.moves,
            broken: wanted.broken,
            occurrence: Some(occurrence),
            reused: target.is_some(),
            removed,
        })
    }

    /// `set_component_parameters` of a component with variants: the change
    /// made to it and to each variant in place (each keeping its own
    /// per-occurrence values), and the components then in the same values
    /// merged into the first (their occurrences placing it). One undo step.
    pub(super) fn set_family_options(
        &mut self,
        change: &OptionsChange,
        variants: &[ComponentUid],
    ) -> Result<OptionsChanged, ModelError> {
        let name = self.state.assembly.name(change.component);
        let depth = self.undo_depth();
        let changed = self.as_one_step(|doc| {
            let first = doc.set_options_in_place(change)?;
            for variant in variants {
                doc.set_options_in_place(&OptionsChange {
                    component: *variant,
                    occurrence: None,
                    ..change.clone()
                })?;
            }
            let mut family = vec![change.component];
            family.extend(variants.iter().copied());
            doc.merge_same(&family)?;
            Ok(first)
        })?;
        self.merge_undo(depth, &format!("Change Options of {name}"));
        Ok(changed)
    }

    /// Merges the components of `family` that are the same product in
    /// every value into the first of them: the others' occurrences place
    /// it, and they go. Returns those that went.
    fn merge_same(&mut self, family: &[ComponentUid]) -> Result<Vec<ComponentUid>, ModelError> {
        let mut kept: Vec<(ComponentUid, ProductKey)> = Vec::new();
        let mut removed = Vec::new();
        for &component in family {
            let Some(key) = self.product_key(component) else {
                continue;
            };
            let same = kept.iter().find(|(_, k)| k.same(&key)).map(|(uid, _)| *uid);
            let Some(keep) = same else {
                kept.push((component, key));
                continue;
            };
            let Some(occurrence) = self
                .state
                .assembly
                .occurrences_of(component)
                .map(|o| o.uid)
                .next()
            else {
                continue;
            };
            self.bring_before(keep, component)?;
            self.replace_component(&ReplaceOptions {
                occurrence,
                own_values: false,
                all: true,
                with: ReplaceWith::Component(keep),
                base: None,
                name: None,
                parameters: None,
                config: None,
                modeled_threads: false,
            })?;
            removed.push(component);
        }
        Ok(removed)
    }

    /// Sets the values an occurrence keeps of its own
    /// (`set_occurrence_parameters`, mitcad#2691): only the source's user
    /// parameters marked `per_occurrence`; null gives it the component's
    /// row's value again. The occurrence moves to the variant of its
    /// component in those values (one the design has, else a new one,
    /// named after them); a component left without occurrences goes. One
    /// undo step.
    pub fn set_occurrence_parameters(
        &mut self,
        occurrence: OccurrenceUid,
        parameters: &BTreeMap<String, Option<ValueInput>>,
    ) -> Result<OptionsChanged, ModelError> {
        let a = &self.state.assembly;
        let component = a
            .occurrence(occurrence)
            .map(|o| o.component)
            .ok_or_else(|| invalid(format!("occurrence {occurrence} does not exist")))?;
        let name = a.name(component);
        if parameters.is_empty() {
            return Err(invalid("set_occurrence_parameters: nothing to change"));
        }
        let options = self
            .component_options(component)
            .filter(|_| self.options_source(component).is_some())
            .ok_or_else(|| {
                invalid(format!(
                    "{name} has no options: an occurrence keeps values of its own only of a \
                     component inserted with options"
                ))
            })?;
        let source = self
            .state
            .library_sources
            .get(options.source)
            .ok_or_else(|| {
                invalid(format!(
                    "library source {} is not in the design",
                    options.source
                ))
            })?;
        let label = source.label();
        // As its options read it (mitcad#5168).
        let design = source
            .state()
            .map_err(|e| invalid(format!("{label}: {e}")))?;
        let per = per_occurrence_names(&design);
        for option in parameters.keys() {
            if design.parameters.find(option).is_none() {
                return Err(invalid(format!("{label} has no parameter {option}")));
            }
            if !per.contains(option) {
                return Err(invalid(format!(
                    "{option} of {label} is not kept per occurrence: set_component_parameters \
                     changes it for the component (its design marks a parameter per_occurrence)"
                )));
            }
        }
        let change = OptionsChange {
            component,
            parameters: parameters.clone(),
            config: None,
            occurrence: Some(occurrence),
            modeled_threads: None,
        };
        let changed = self.set_occurrence_options(&change, occurrence, true)?;
        // What failed in its source in those values, also when the design
        // had their component (mitcad#7202).
        self.say_failures(changed.component);
        Ok(changed)
    }

    /// The form of an inserted component with options (the `form` query
    /// with `component`): its source's form in its values, its bound
    /// options driven. Refused for a component without options.
    pub fn component_form(&self, component: ComponentUid) -> Result<ComponentForm, ModelError> {
        // A library part linked as its bodies in its row (mitcad#5555).
        if let Some(reference) = self.linked_library_options(component) {
            return self.linked_library_form(reference, &BTreeMap::new(), None);
        }
        let name = self.state.assembly.name(component);
        let options = self.component_options(component).ok_or_else(|| {
            invalid(format!(
                "{name} has no options: insert a library part or a linked design with \
                 `parameters`; the design's own form is the form query without component"
            ))
        })?;
        let configured = options.configured.as_ref().ok_or_else(|| {
            invalid(format!(
                "{name}: {}",
                options
                    .error
                    .clone()
                    .unwrap_or_else(|| "its source cannot be configured".to_owned())
            ))
        })?;
        Ok(ComponentForm {
            form: configured.state.form(),
            threads: options.threads,
            modeled_threads: options.modeled_threads,
            parameters: options.parameters.clone(),
            bound: options.bound.clone(),
            config: options.config.clone(),
            row: options.combination.row.clone(),
            designation: options.combination.designation.clone(),
            error: options.error.clone(),
            moves: Vec::new(),
            refused: None,
            library: None,
            variants: self.variants(component),
        })
    }

    /// [`Document::component_form`] with `parameters` tried instead of the
    /// component's own values (by option: an expression of this design's
    /// parameters or a constant; None: the row's value) and in the row
    /// `config` instead of its own when given: the form the Edit Options
    /// dialog previews. The cascade moves the constants tried (`moves`); a
    /// bound value that breaks a rule is `refused`. Nothing changes.
    pub fn component_form_trying(
        &self,
        component: ComponentUid,
        parameters: &BTreeMap<String, Option<ValueInput>>,
        config: Option<&str>,
    ) -> Result<ComponentForm, ModelError> {
        if parameters.is_empty() && config.is_none() {
            return self.component_form(component);
        }
        if let Some(reference) = self.linked_library_options(component) {
            return self.linked_library_form(reference, parameters, config);
        }
        let name = self.state.assembly.name(component);
        let options = self
            .component_options(component)
            .ok_or_else(|| invalid(format!("{name} has no options")))?;
        let source = self
            .state
            .library_sources
            .get(options.source)
            .ok_or_else(|| {
                invalid(format!(
                    "library source {} is not in the design",
                    options.source
                ))
            })?;
        // A form sends the values it does not change too: they are the
        // component's own, not values given (mitcad#6281).
        let own = |name: &String, value: &Option<ValueInput>| match value {
            Some(ValueInput::Name(text)) => options.parameters.get(name) == Some(text),
            _ => false,
        };
        let change = OptionsChange {
            component,
            parameters: parameters
                .iter()
                .filter(|(name, value)| !own(name, value))
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
            config: config.map(str::to_owned),
            occurrence: None,
            modeled_threads: None,
        };
        let wanted = self.would_be(component, &options, &change, false)?;
        let combination = part_options::combination(
            &wanted.state,
            wanted.config.as_deref(),
            &naming(source, false, recorded_standard(&self.state, component)),
            &BTreeMap::new(),
        );
        let bound = wanted
            .parameters
            .iter()
            .filter(|(_, text)| is_bound(text))
            .map(|(option, _)| option.clone())
            .collect();
        Ok(ComponentForm {
            form: wanted.state.form(),
            threads: self.state.component_threads(component, &wanted.state),
            modeled_threads: options.modeled_threads,
            parameters: wanted.parameters,
            bound,
            config: wanted.config,
            row: combination.row,
            designation: combination.designation,
            error: wanted.broken.as_ref().map(|b| b.text.clone()),
            moves: wanted.moves,
            refused: wanted.broken,
            library: None,
            variants: self.variants(component),
        })
    }

    /// The form of a library's component before it is inserted (the `form`
    /// query with `library` and `values`, mitcad#2691): its design in the
    /// row `part.config` (else its default row) with `values` set as
    /// `insert_component`'s `parameters` would set them (expressions of
    /// this design's parameters or constants; the cascade moves constants,
    /// `moves`; a bound value that breaks a rule is `refused`). Nothing
    /// changes; the client keeps the values and inserts with them.
    pub fn library_form(
        &self,
        part: &LibraryPart,
        values: &BTreeMap<String, ValueInput>,
    ) -> Result<ComponentForm, ModelError> {
        let request = LibraryRequest {
            library: part.library.clone(),
            url: part.url.clone(),
            rev: part.rev.clone(),
            component: part.component.clone(),
        };
        let read = self.library_source(&request).map_err(invalid)?;
        let source = LibrarySourceDef::from_library(SourceId(0), &read).map_err(invalid)?;
        let label = source.label();
        let design = source
            .state()
            .map_err(|e| invalid(format!("{label}: {e}")))?;
        if let Some(row) = &part.config
            && design.configurations.row(row).is_none()
        {
            return Err(invalid(format!(
                "{label} has no configuration {row} (its rows: {})",
                super::library_parts::row_names(&design.configurations)
            )));
        }
        let (tried, pinned) = trial_values_in(&self.state.parameters, &design, &label, values)?;
        let configured =
            part_options::configure_state(&design, &label, part.config.as_deref(), &tried, &pinned)
                .map_err(invalid)?;
        let combination = part_options::combination(
            &configured.state,
            part.config.as_deref(),
            &naming(&source, false, &part.standard),
            &BTreeMap::new(),
        );
        let mut parameters: BTreeMap<String, String> = values
            .iter()
            .map(|(name, value)| (name.clone(), option_text(&design, name, value)))
            .collect();
        for moved in &configured.moves {
            parameters.insert(moved.option.clone(), moved.to_expression.clone());
        }
        Ok(ComponentForm {
            form: configured.state.form(),
            threads: DesignThreads::of(&configured.state),
            modeled_threads: false,
            parameters,
            bound: pinned,
            config: part.config.clone(),
            row: combination.row.clone(),
            designation: combination.designation.clone(),
            error: configured.broken.as_ref().map(|b| b.text.clone()),
            moves: configured.moves.clone(),
            refused: configured.broken.clone(),
            library: Some(record_of(&source, &combination)),
            variants: Vec::new(),
        })
    }
}
