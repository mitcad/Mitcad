// SPDX-License-Identifier: MIT
//! Envelopes in the document (mitcad#1271).
//!
//! An Envelope feature added: its body takes the appearance of its source
//! in the same undo step, the first source body that has one set (the
//! listed bodies in their order, else the bodies of the source's component
//! before those of the components placed in it), so that the envelope
//! shows in one colour of the source. Changing the source's appearance
//! later leaves the envelope's as it is. The body is named after its
//! feature (`Envelope1`, `display_names`), which marks it in the browser.
//!
//! A linked component shown by its envelope ([`Document::set_link_envelope`]):
//! its base feature holds one body, the envelope of the linked design's
//! visible bodies, instead of those bodies, so the design neither draws nor
//! keeps their full geometry; the link records the detail size
//! (`ExternalLink::envelope`), and reading the file again when it changed
//! (`update_links`) makes the envelope again. Shown in full again, the base
//! feature takes the file's bodies back.
//!
//! Each occurrence chooses (mitcad#1276): an occurrence of a component
//! placed more than once that is shown otherwise than its component goes
//! into another component linking the same file (`Machine Envelope`, made
//! for it when there is none shown so), so that the components still hold
//! either the design's bodies or one envelope. The occurrence keeps its
//! uid, its placement and its number where it is free; a component left
//! without occurrences goes when nothing else uses it.
//!
//! Joints to the design's faces, edges and vertices keep working
//! (`joints::envelope_side`): an occurrence in a component of its own
//! resolves them in the component whose bodies they name when that one
//! shows the design in full; a component switched to its envelope keeps the
//! frames they had in full (`ExternalLink::frames`) and they use those.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use super::components::{file_label, resolve_path};
use super::design_digest::digest_now;
use super::given_facts::GivenFacts;
use super::linked_component_names::twin_naming;
use super::mounts::SourceMount;
use super::{DocState, Document, ModelError, invalid};
use crate::assembly::{EnvelopeFrame, ExternalLink, LinkPart, LinkTop, LinkTree, TreeEnvelope};
use crate::exchange::ImportBody;
use crate::features::envelope::{Sources, build, check_detail};
use crate::features::{BaseBody, BaseDef, FeatureDef, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// A linked component switched by [`Document::set_link_envelope`].
#[derive(Debug, Clone, PartialEq)]
pub struct LinkEnvelope {
    pub component: ComponentUid,
    /// The detail size its envelope was made with; None when it is shown
    /// in full.
    pub detail: Option<f64>,
    /// False when it was already shown so (nothing changed, no undo step).
    pub changed: bool,
}

impl<K: Kernel> Document<K> {
    /// The appearance the body of a new feature `def` in `component`
    /// takes: an Envelope's source's (see the module docs); None for
    /// other features and a source without one.
    #[doc(hidden)]
    pub fn made_appearance(
        &self,
        def: &FeatureDef<ValueInput>,
        component: ComponentUid,
    ) -> Option<String> {
        let FeatureDef::Envelope(envelope) = def else {
            return None;
        };
        let assembly = &self.state.assembly;
        let at = if envelope.occurrence.is_empty() {
            component
        } else {
            crate::joints::path_component(assembly, component, &envelope.occurrence.0).ok()?
        };
        // Listed: with the bodies the picked faces, edges and vertices are
        // on (mitcad#7911).
        let mut sources: Vec<(bool, BodyUid)> = if envelope.is_listed() {
            envelope.source_bodies().map(|b| (false, b)).collect()
        } else {
            self.bodies_where(|c| c == at || assembly.contains(at, c))
                .iter()
                .map(|b| (self.body_component(b.uid) != Some(at), b.uid))
                .collect()
        };
        // The source's own bodies first, each group in its order.
        sources.sort_by_key(|(nested, _)| *nested);
        // A copy's appearance is its source's too (mitcad#3103).
        sources
            .iter()
            .find_map(|(_, uid)| self.body_appearance(*uid).map(str::to_owned))
    }

    /// The envelope of another design's visible bodies, placed in its
    /// coordinates, as one base-feature body, with the design's mount
    /// frames and the detail size used (None: the default of
    /// [`crate::features::envelope::default_detail`]). The design's
    /// bodies are dropped once the envelope is made.
    pub(super) fn design_envelope(
        &self,
        source: &DocState,
        path: &str,
        detail: Option<f64>,
    ) -> Result<(Vec<BaseBody>, Vec<SourceMount>, f64), ModelError> {
        let (bodies, mounts) = self.design_shapes(source, path)?;
        self.envelope_of(bodies, mounts, path, detail)
    }

    /// [`Document::design_envelope`] of the chosen parts of the design
    /// when `parts` is given (mitcad#2130): the envelope of what the link
    /// holds.
    pub(super) fn design_envelope_chosen(
        &self,
        source: &DocState,
        path: &str,
        detail: Option<f64>,
        parts: Option<&[crate::assembly::LinkPart]>,
    ) -> Result<(Vec<BaseBody>, Vec<SourceMount>, f64), ModelError> {
        let Some(parts) = parts else {
            return self.design_envelope(source, path, detail);
        };
        let shapes = self.design_shapes_chosen(source, path, None, Some(parts))?;
        if shapes.bodies.is_empty() {
            return Err(invalid(format!(
                "the chosen parts of {} have no bodies to show",
                file_label(path)
            )));
        }
        self.envelope_of(shapes.bodies, shapes.mounts, path, detail)
    }

    /// The design's linked bodies again, shown in full (mitcad#1271): the
    /// chosen parts' when the link has them (mitcad#2130).
    fn design_full(
        &self,
        source: &DocState,
        link: &ExternalLink,
    ) -> Result<(Vec<BaseBody>, Vec<SourceMount>), ModelError> {
        match &link.parts {
            Some(parts) => {
                let origin = super::copy::CopySource::Document(None);
                let read = self.chosen_parts(source, &link.path, &origin, parts, None)?;
                Ok((read.bodies, read.mounts))
            }
            None => self.design_parts(source, &link.path),
        }
    }

    /// The envelope of a design's bodies (in its coordinates) as one
    /// base-feature body, with the design's mount frames and the detail
    /// size used.
    pub(super) fn envelope_of(
        &self,
        bodies: Vec<ImportBody<K::Shape>>,
        mounts: Vec<SourceMount>,
        path: &str,
        detail: Option<f64>,
    ) -> Result<(Vec<BaseBody>, Vec<SourceMount>, f64), ModelError> {
        let sources: Sources<K::Shape> = bodies
            .into_iter()
            .map(|body| (body.shape, Transform::IDENTITY))
            .collect();
        let built = build(&self.kernel, &sources, detail)
            .map_err(|e| invalid(format!("{path}: the envelope: {e}")))?;
        drop(sources);
        let envelope = ImportBody {
            name: Some("Envelope".to_owned()),
            color: None,
            shape: built.shape,
            face_colors: Vec::new(),
        };
        Ok((self.base_bodies(&[envelope])?, mounts, built.detail))
    }

    /// Shows the occurrence `occurrence` of a linked component by its
    /// envelope at `detail` (mm; None: the detail size the component, or
    /// another component of the same file, is shown at, else 1 % of the
    /// design's diagonal, at least 5 mm) when `show`, else by the linked
    /// design's bodies again (see the module docs), in one undo step. With
    /// `all`, or when it is the component's only occurrence, the component
    /// itself is switched, every occurrence of it: the file is read again,
    /// from its path against `base` (a directory; None: the design file's),
    /// and its base feature takes the envelope or the bodies with the
    /// file's mount frames. Otherwise only this occurrence changes: it goes
    /// into a component of the same file shown so, one made for it when
    /// there is none. A library part, a design linked with options and a
    /// component that is not linked are refused.
    pub fn set_link_envelope(
        &mut self,
        occurrence: OccurrenceUid,
        show: bool,
        detail: Option<f64>,
        base: Option<&Path>,
        all: bool,
    ) -> Result<LinkEnvelope, ModelError> {
        let placed = self.state.require_occurrence(occurrence)?;
        self.state.editable(placed.parent)?;
        let component = placed.component;
        let name = self.state.assembly.occurrence_name(occurrence);
        let link = self.plain_link(component, &name)?;
        match (show, detail) {
            (true, Some(detail)) => check_detail(detail).map_err(invalid)?,
            (false, Some(_)) => {
                return Err(invalid(
                    "a detail size goes with showing the envelope, not with showing the design \
                     in full",
                ));
            }
            _ => {}
        }
        // Linked with its sketches and construction geometry (mitcad#3537,
        // mitcad#3800): shown in full, as they are.
        if show && link.references.is_some() {
            return Err(invalid(
                "a design linked with its sketches and construction geometry is shown in full; \
                 insert it again to show it by its envelope",
            ));
        }
        if let Some(tree) = link.tree.clone() {
            let occurrences = if all {
                self.state
                    .assembly
                    .occurrences_of(component)
                    .map(|o| o.uid)
                    .collect()
            } else {
                BTreeSet::from([occurrence])
            };
            return self.set_tree_envelope(
                component,
                &name,
                &link,
                tree,
                occurrences,
                show,
                detail,
                base,
            );
        }
        // Shown so already: its own detail size or the component's.
        if (!show && link.envelope.is_none())
            || (show && link.envelope.is_some() && (detail.is_none() || link.envelope == detail))
        {
            return Ok(LinkEnvelope {
                component,
                detail: link.envelope,
                changed: false,
            });
        }
        let siblings = self.link_siblings(component, &link);
        let wanted = if show {
            detail
                .or(link.envelope)
                .or_else(|| siblings.iter().find_map(|(_, e)| *e))
        } else {
            None
        };
        let shown_so = siblings
            .iter()
            .find(|(_, e)| {
                if show {
                    wanted.is_some() && *e == wanted
                } else {
                    e.is_none()
                }
            })
            .map(|(c, _)| *c);
        let alone = self.state.assembly.occurrences_of(component).count() <= 1;
        let plan = match shown_so {
            _ if all => Plan::Switch,
            Some(to) if alone && self.used_only_in(component) => Plan::Move { to, drop: true },
            _ if alone => Plan::Switch,
            Some(to) => Plan::Move { to, drop: false },
            None if show => Plan::Twin,
            None => Plan::Split {
                to: siblings
                    .iter()
                    .find(|(_, e)| *e == link.envelope)
                    .map(|(c, _)| *c),
            },
        };
        let label = if show {
            format!("Show {name} as Envelope")
        } else {
            format!("Show {name} in Full")
        };
        // The joints' frames on the design's geometry while it is shown in
        // full, for the joints to keep (mitcad#1276).
        let frames = match plan {
            Plan::Switch if show && link.envelope.is_none() => {
                crate::joints::envelope_frames(&self.kernel, &self.state, &self.result, component)
            }
            Plan::Switch if show => link.frames.clone(),
            _ => Vec::new(),
        };
        // What the file gives: the component's own bodies (Switch, Split)
        // and those of a component made for the occurrences (Twin, Split);
        // the components that take the file take the design policy of a
        // changed one too (mitcad#6600).
        let mut policy = None;
        let mut read_policy = |text: &str, source: &DocState| -> Result<(), ModelError> {
            let changed = digest_now(&link.digest, text) != link.digest;
            policy = self.policy_to_take(source, component, &link, changed)?;
            Ok(())
        };
        // What another reading left there.
        let _ = self.take_failed_features();
        let (own, made): (Option<LinkParts>, Option<LinkParts>) = match plan {
            Plan::Move { .. } => (None, None),
            Plan::Switch => {
                let (text, source) = self.read_link(&link, base)?;
                read_policy(&text, &source)?;
                let parts = if show {
                    let (bodies, mounts, used) = self.design_envelope_chosen(
                        &source,
                        &link.path,
                        wanted,
                        link.parts.as_deref(),
                    )?;
                    (bodies, mounts, Some(used))
                } else {
                    let (bodies, mounts) = self.design_full(&source, &link)?;
                    (bodies, mounts, None)
                };
                let given = file_facts(&link, &source);
                (Some((parts, digest_now(&link.digest, &text), given)), None)
            }
            Plan::Twin => {
                let (text, source) = self.read_link(&link, base)?;
                read_policy(&text, &source)?;
                let (bodies, mounts, used) = self.design_envelope_chosen(
                    &source,
                    &link.path,
                    wanted,
                    link.parts.as_deref(),
                )?;
                let given = file_facts(&link, &source);
                (
                    None,
                    Some((
                        (bodies, mounts, Some(used)),
                        digest_now(&link.digest, &text),
                        given,
                    )),
                )
            }
            Plan::Split { to } => {
                let (text, source) = self.read_link(&link, base)?;
                read_policy(&text, &source)?;
                let (bodies, mounts) = self.design_full(&source, &link)?;
                let made = match to {
                    Some(_) => None,
                    None => {
                        let (bodies, mounts, used) = self.design_envelope_chosen(
                            &source,
                            &link.path,
                            link.envelope,
                            link.parts.as_deref(),
                        )?;
                        let given = file_facts(&link, &source);
                        Some((
                            (bodies, mounts, Some(used)),
                            digest_now(&link.digest, &text),
                            given,
                        ))
                    }
                };
                let given = file_facts(&link, &source);
                (
                    Some((
                        (bodies, mounts, None),
                        digest_now(&link.digest, &text),
                        given,
                    )),
                    made,
                )
            }
        };
        // What failed in the design, when it was read (mitcad#7200,
        // mitcad#7658).
        let failures = self.take_link_failures(link.parts.as_deref());
        let read = failures.is_some();
        let shown = self.apply(|state| {
            let mut read = Vec::new();
            if let Some(parts) = own {
                state.switch_link(component, &link, parts, frames)?;
                read.push(component);
            }
            let twin = match made {
                Some(parts) => Some(state.add_link_twin(component, &link, parts)?),
                None => None,
            };
            read.extend(twin);
            for component in &read {
                state.keep_link_failures(*component, failures.as_deref());
            }
            if let Some(policy) = &policy {
                state.take_linked_policies(read.into_iter().map(|c| policy.of(c)));
            }
            let now = match plan {
                Plan::Switch => component,
                Plan::Move { to, drop } => {
                    state.move_occurrence_to(occurrence, to);
                    if drop {
                        state.delete_components(std::collections::BTreeSet::from([component]));
                    }
                    to
                }
                Plan::Twin => {
                    let twin = twin.expect("made");
                    state.move_occurrence_to(occurrence, twin);
                    twin
                }
                Plan::Split { to } => {
                    let to = to.or(twin).expect("a component shown by its envelope");
                    let others: Vec<OccurrenceUid> = state
                        .assembly
                        .occurrences_of(component)
                        .map(|o| o.uid)
                        .filter(|o| *o != occurrence)
                        .collect();
                    for other in others {
                        state.move_occurrence_to(other, to);
                    }
                    // Shown in full, it loses the name of a component
                    // made for envelopes.
                    let current = state.assembly.name(component);
                    if unnumbered(&current).ends_with(&format!(" {TWIN_SUFFIX}")) {
                        state.name_by_model(component, plain_name(&current));
                    }
                    component
                }
            };
            let detail = state
                .assembly
                .component(now)
                .and_then(|c| c.link.as_ref())
                .and_then(|l| l.envelope);
            Ok((
                label,
                LinkEnvelope {
                    component: now,
                    detail,
                    changed: true,
                },
            ))
        })?;
        if read {
            self.say_failures(shown.component);
        }
        Ok(shown)
    }

    /// The link of a component that can be shown by its envelope: linked
    /// as it is, not a library part nor a design linked with options.
    fn plain_link(&self, component: ComponentUid, name: &str) -> Result<ExternalLink, ModelError> {
        let def = self
            .state
            .assembly
            .component(component)
            .ok_or_else(|| invalid(format!("component {component} does not exist")))?;
        if def.library.is_some() || self.state.options_part(component).is_some() {
            return Err(invalid(format!(
                "{name} is a library part or a design linked with options; only a design linked \
                 as it is can be shown by its envelope"
            )));
        }
        def.link.clone().ok_or_else(|| {
            invalid(format!(
                "{name} is not a linked component; only a linked design can be shown by its \
                 envelope"
            ))
        })
    }

    /// A linked tree's display changes without moving occurrences to
    /// different components. Parent relationships and flexible values
    /// still use the same occurrence paths and joint IDs.
    #[allow(clippy::too_many_arguments)]
    fn set_tree_envelope(
        &mut self,
        component: ComponentUid,
        name: &str,
        link: &ExternalLink,
        mut tree: LinkTree,
        occurrences: BTreeSet<OccurrenceUid>,
        show: bool,
        detail: Option<f64>,
        base: Option<&Path>,
    ) -> Result<LinkEnvelope, ModelError> {
        let currently = |uid| tree.envelope(uid).map(|e| e.detail);
        let wanted = if show {
            detail
                .or_else(|| occurrences.iter().find_map(|uid| currently(*uid)))
                .or_else(|| tree.envelopes.first().map(|e| e.detail))
        } else {
            None
        };
        if (!show || wanted.is_some()) && occurrences.iter().all(|uid| currently(*uid) == wanted) {
            return Ok(LinkEnvelope {
                component,
                detail: wanted,
                changed: false,
            });
        }
        let reuse =
            wanted.and_then(|detail| tree.envelopes.iter().position(|e| e.detail == detail));
        // What another reading left there.
        let _ = self.take_failed_features();
        let prepared = if show && reuse.is_none() {
            let (_, source) = self.read_link(link, base)?;
            // In its options when it has them (mitcad#2695).
            let source = self.tree_design_in_options(&tree, source);
            let (bodies, detail) = self.tree_envelope(
                &source,
                &link.path,
                wanted,
                link.parts.as_deref(),
                tree.top.as_ref(),
            )?;
            Some((bodies, detail))
        } else {
            None
        };
        let label = if show {
            format!("Show {name} as Envelope")
        } else {
            format!("Show {name} in Full")
        };
        // What failed in the design, when it was read (mitcad#7200,
        // mitcad#7658).
        let failures = self.take_link_failures(link.parts.as_deref());
        let read = failures.is_some();
        let shown = self.apply(|state| {
            for envelope in &mut tree.envelopes {
                envelope.occurrences.retain(|id| {
                    !occurrences.contains(id) && state.assembly.occurrence(*id).is_some()
                });
            }
            let detail = if let Some(index) = reuse {
                let envelope = &mut tree.envelopes[index];
                envelope.occurrences.extend(occurrences);
                Some(envelope.detail)
            } else if let Some((bodies, detail)) = prepared {
                let feature = state
                    .add_feature_in(
                        &FeatureDef::Base(BaseDef {
                            source: Some(file_label(&link.path)),
                            ..BaseDef::new(bodies)
                        }),
                        None,
                        component,
                    )?
                    .uid;
                tree.envelopes.push(TreeEnvelope {
                    detail,
                    feature,
                    occurrences,
                });
                Some(detail)
            } else {
                None
            };
            // Keep referenced envelope bodies for relations made while an
            // envelope was shown. Without references, they are disposable.
            let unused: BTreeSet<_> = tree
                .envelopes
                .iter()
                .filter(|e| {
                    e.occurrences.is_empty()
                        && state.dependents(&BTreeSet::from([e.feature])).is_empty()
                })
                .map(|e| e.feature)
                .collect();
            tree.envelopes.retain(|e| !unused.contains(&e.feature));
            if !unused.is_empty() {
                state.remove_features(&unused);
            }
            if let Some(link) = state
                .assembly
                .component_mut(component)
                .and_then(|c| c.link.as_mut())
            {
                link.tree = Some(tree);
            }
            state.keep_link_failures(component, failures.as_deref());
            Ok((
                label,
                LinkEnvelope {
                    component,
                    detail,
                    changed: true,
                },
            ))
        })?;
        if read {
            self.say_failures(shown.component);
        }
        Ok(shown)
    }

    /// Refreshes existing tree envelopes in place with the newly read
    /// source or a different choice of linked parts; `top`: the design's
    /// one component the link stands for as it is read now (mitcad#2429).
    pub(super) fn read_tree_envelopes(
        &self,
        source: &DocState,
        path: &str,
        parts: Option<&[LinkPart]>,
        tree: &LinkTree,
        top: Option<&LinkTop>,
    ) -> Result<Vec<(FeatureUid, Vec<BaseBody>)>, ModelError> {
        tree.envelopes
            .iter()
            .map(|envelope| {
                let (bodies, _) =
                    self.tree_envelope(source, path, Some(envelope.detail), parts, top)?;
                Ok((envelope.feature, bodies))
            })
            .collect()
    }

    /// [`Document::design_envelope_chosen`] of a design linked with its
    /// components: its body and the detail size used, in the coordinates
    /// of the design's one component when the link stands for that
    /// (mitcad#2429), else of its root.
    fn tree_envelope(
        &self,
        source: &DocState,
        path: &str,
        detail: Option<f64>,
        parts: Option<&[LinkPart]>,
        top: Option<&LinkTop>,
    ) -> Result<(Vec<BaseBody>, f64), ModelError> {
        // At rest, as the tree is read (mitcad#2695, mitcad#2902).
        let (posed, _, _) = super::link_tree::rest_pose(self, source, path)?;
        let source = &posed;
        let Some(top) = top.filter(|t| !t.placement.is_identity()) else {
            let (bodies, _, used) = self.design_envelope_chosen(source, path, detail, parts)?;
            return Ok((bodies, used));
        };
        let shapes = self.design_shapes_chosen(source, path, None, parts)?;
        if shapes.bodies.is_empty() {
            return Err(invalid(format!(
                "{} has no bodies to show",
                file_label(path)
            )));
        }
        let into = crate::assembly::inverse(&top.placement);
        let bodies = shapes
            .bodies
            .into_iter()
            .map(|mut body| {
                body.shape = self
                    .kernel
                    .transform_shape(&body.shape, &into, None)
                    .map_err(|e| invalid(format!("{path}: {e}")))?;
                Ok(body)
            })
            .collect::<Result<Vec<_>, ModelError>>()?;
        let (bodies, _, used) = self.envelope_of(bodies, Vec::new(), path, detail)?;
        Ok((bodies, used))
    }

    /// The other components that link the same file as it is, each with
    /// the detail size it is shown at (None: in full), in the order they
    /// were made.
    fn link_siblings(
        &self,
        component: ComponentUid,
        link: &ExternalLink,
    ) -> Vec<(ComponentUid, Option<f64>)> {
        self.state
            .assembly
            .components
            .iter()
            .filter(|c| c.uid != component && c.library.is_none())
            .filter(|c| self.state.options_part(c.uid).is_none())
            .filter_map(|c| {
                let other = c.link.as_ref()?;
                // The same parts of it (mitcad#2130).
                (other.path == link.path
                    && other.tree.is_none()
                    && crate::assembly::same_parts(other.parts.as_deref(), link.parts.as_deref()))
                .then_some((c.uid, other.envelope))
            })
            .collect()
    }

    /// Whether nothing outside the component uses its features (its bodies
    /// named by joints or features of other components), so that it can go
    /// once its last occurrence went into another component of the file.
    fn used_only_in(&self, component: ComponentUid) -> bool {
        let own: std::collections::BTreeSet<FeatureUid> = self
            .state
            .features
            .iter()
            .filter(|f| f.component == component)
            .map(|f| f.uid)
            .collect();
        self.state.dependents(&own).iter().all(|f| {
            self.state
                .entry(*f)
                .is_none_or(|e| e.component == component)
        })
    }

    /// The linked design's text and state, read again from its path
    /// against `base` (a directory; None: the design file's).
    pub(super) fn read_link(
        &self,
        link: &ExternalLink,
        base: Option<&Path>,
    ) -> Result<(String, DocState), ModelError> {
        // A design not saved yet: the folder its insert read it from
        // (mitcad#2691).
        let base = base
            .map(Path::to_path_buf)
            .or_else(|| self.source_directory())
            .or_else(|| self.link_folder(&link.path));
        let resolved = std::path::absolute(resolve_path(&link.path, base.as_deref()))
            .map_err(|e| invalid(format!("cannot resolve {}: {e}", link.path)))?;
        let text = std::fs::read_to_string(&resolved)
            .map_err(|e| invalid(format!("cannot read {}: {e}", link.path)))?;
        // A board's design is built from its file (mitcad#2648).
        if let Some(options) = &link.board {
            let read = self
                .read_board(&resolved, options)
                .map_err(|e| invalid(format!("{}: {e}", link.path)))?;
            return Ok((text, read.design.state));
        }
        let (source, _) = crate::file::load_state_at(&text, &resolved)
            .map_err(|e| invalid(format!("{}: {e}", link.path)))?;
        Ok((text, source))
    }
}

/// How [`Document::set_link_envelope`] shows an occurrence.
#[derive(Debug, Clone, Copy)]
enum Plan {
    /// The component itself switched, every occurrence of it.
    Switch,
    /// The occurrence moved into another component of the same file shown
    /// so; `drop`: the component it leaves goes (it was its last one).
    Move { to: ComponentUid, drop: bool },
    /// The occurrence moved into a new component of the same file shown by
    /// its envelope.
    Twin,
    /// The component (shown by its envelope) shown in full, its other
    /// occurrences moved into a component of the file shown at its detail
    /// size: `to`, or a new one.
    Split { to: Option<ComponentUid> },
}

/// What the file gives a component: its bodies, mount frames and detail
/// size (None: in full), with the file's digest, and the purchased items
/// (mitcad#2950) and flow data (mitcad#7193) of the component.
type LinkParts = (
    (Vec<BaseBody>, Vec<SourceMount>, Option<f64>),
    String,
    GivenFacts,
);

/// The purchased items a design linked as one base feature lists, as its
/// file gives them (mitcad#2941), with its flow data: every one of the
/// design's, chosen parts none. An envelope stands for the same design, so a component shown by
/// it, or made for occurrences shown by it, lists them too (mitcad#2950).
fn file_facts(link: &ExternalLink, source: &DocState) -> GivenFacts {
    match link.parts {
        Some(_) => GivenFacts::default(),
        None => source.whole_facts(),
    }
}

/// The end of the name of a component made for occurrences shown by their
/// envelope (`Machine Envelope`).
const TWIN_SUFFIX: &str = "Envelope";

/// A component's name without what made it unique (` (2)`) and without
/// [`TWIN_SUFFIX`]: `Machine` of `Machine Envelope (1)`.
fn plain_name(name: &str) -> &str {
    let name = unnumbered(name);
    match name.strip_suffix(TWIN_SUFFIX) {
        Some(rest) if rest.ends_with(' ') && !rest.trim().is_empty() => rest.trim_end(),
        _ => name,
    }
}

/// A name without the number that made it unique (` (2)`).
fn unnumbered(name: &str) -> &str {
    let name = name.trim_end();
    match name.rfind(" (") {
        Some(open)
            if name.ends_with(')')
                && open + 3 < name.len()
                && name[open + 2..name.len() - 1]
                    .chars()
                    .all(|c| c.is_ascii_digit()) =>
        {
            &name[..open]
        }
        _ => name,
    }
}

impl DocState {
    /// Gives the first body of the feature `made` the appearance
    /// [`Document::made_appearance`] found, if any.
    #[doc(hidden)]
    pub fn take_appearance(&mut self, made: FeatureUid, appearance: Option<&str>) {
        if let Some(appearance) = appearance {
            self.body_attributes
                .entry(BodyUid::new(made, 0))
                .or_default()
                .appearance = Some(appearance.to_owned());
        }
    }

    /// A linked component's base feature takes the bodies (the envelope or
    /// the design's), its mount frames follow the file (mitcad#525), and
    /// its link takes the digest, the detail size and the joints' frames.
    fn switch_link(
        &mut self,
        component: ComponentUid,
        link: &ExternalLink,
        parts: LinkParts,
        frames: Vec<EnvelopeFrame>,
    ) -> Result<(), ModelError> {
        let ((bodies, mounts, envelope), digest, given) = parts;
        super::mounts::update_linked_mounts(self, component, &mounts)?;
        let position = self.require(link.feature)?;
        let mut entry = (*self.features[position]).clone();
        if let FeatureDef::Base(base) = &mut entry.def {
            base.bodies = bodies;
        }
        self.features[position] = Arc::new(entry);
        // As the file is saved (mitcad#8165).
        self.linked_through.remove(&component);
        // The file read again: its purchased items now (mitcad#2950).
        if let Some(c) = self.assembly.component_mut(component) {
            c.take_given(given);
        }
        if let Some(l) = self
            .assembly
            .component_mut(component)
            .and_then(|c| c.link.as_mut())
        {
            l.digest = digest;
            l.envelope = envelope;
            l.frames = frames;
        }
        Ok(())
    }

    /// A new component linking the same file as `of` (mitcad#1276), shown
    /// so (`parts`), for occurrences of `of` shown otherwise than `of`
    /// itself: named after it (`Machine Envelope`), with its policy, its
    /// base feature right after that of `of` in the timeline and its mount
    /// frames. Not placed anywhere yet.
    fn add_link_twin(
        &mut self,
        of: ComponentUid,
        link: &ExternalLink,
        parts: LinkParts,
    ) -> Result<ComponentUid, ModelError> {
        let ((bodies, mounts, envelope), digest, given) = parts;
        let named = |name: &str| format!("{} {TWIN_SUFFIX}", plain_name(name));
        let name = self.free_component_name(&named(&self.assembly.name(of)));
        let made = self.assembly.create(Some(&name), None);
        let policy = self.assembly.policy(of);
        self.assembly.set_policy(made, policy);
        let base = BaseDef {
            source: Some(file_label(&link.path)),
            ..BaseDef::new(bodies)
        };
        let added = self.add_feature_in(&FeatureDef::Base(base), None, made)?;
        let from = self.require(added.uid)?;
        let after = self.require(link.feature)? + 1;
        if after < from {
            let entry = self.features.remove(from);
            self.features.insert(after, entry);
        }
        super::mounts::add_linked_mounts(self, made, &mounts)?;
        self.assembly.component_mut(made).expect("made").link = Some(ExternalLink {
            path: link.path.clone(),
            digest,
            feature: added.uid,
            envelope,
            frames: Vec::new(),
            // Shown in full later, its next `update_links` gives its bodies
            // their materials (mitcad#1923) and grain directions.
            looks: false,
            grain: false,
            given: Vec::new(),
            // The same parts of the design (mitcad#2130).
            parts: link.parts.clone(),
            unlinked: Vec::new(),
            tree: None,
            board: None,
            references: None,
            // It has the policy of `of` (mitcad#6600).
            policy: link.policy,
            overlaps: link.overlaps.clone(),
            masses: link.masses.clone(),
            failures: link.failures.clone(),
            // It follows the design's name when `of` does (mitcad#7917).
            naming: twin_naming(link, named),
        });
        // The design's purchased items, as `of` lists them (mitcad#2950).
        self.assembly
            .component_mut(made)
            .expect("made")
            .take_given(given);
        Ok(made)
    }

    /// Places the occurrence's component by `to` instead, keeping its
    /// number unless `to` has an occurrence of that number.
    fn move_occurrence_to(&mut self, occurrence: OccurrenceUid, to: ComponentUid) {
        let Some(number) = self.assembly.occurrence(occurrence).map(|o| o.number) else {
            return;
        };
        let taken: Vec<u32> = self.assembly.occurrences_of(to).map(|o| o.number).collect();
        let number = if taken.contains(&number) {
            taken.iter().max().copied().unwrap_or(0) + 1
        } else {
            number
        };
        if let Some(o) = self.assembly.occurrence_mut(occurrence) {
            o.component = to;
            o.number = number;
        }
    }
}
