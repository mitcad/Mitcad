// SPDX-License-Identifier: MIT
//! Construction planes, axes and points as sketch references (mitcad#3238):
//! Project of a construction point (the point where it falls on the
//! sketch's plane) or axis (a guide line along it, or a point where it is
//! normal to the plane), and Intersect of a construction plane (a guide
//! line where it crosses the sketch's plane) or axis (the point where it
//! crosses it), as [`crate::sketch::datum_project`] makes them. Guide lines
//! are construction geometry: they guide dimensions and constraints and
//! bound no profile. Linked, the projection follows the datum
//! ([`crate::sketch::ProjectionSource::Datum`]) whenever the construction
//! feature changes; unlinked, the curves stay where they were made.

use super::{Document, ModelError, Projecting, ProjectionTarget, invalid};
use crate::ids::{FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::notice::FeatureError;
use crate::sketch::ProjectionSource;
use crate::sketch::datum_project::{DatumSource, datum_curves, placed};
use crate::sketch::edit::EditReport;
use crate::sketch::project::SourceCurves;

/// A refusal a person reads as `shown`, in words, and agents read as
/// `detail`, with the features' names and ids (mitcad#1612).
fn told(shown: &str, detail: String) -> ModelError {
    invalid(FeatureError::new(shown).with_detail(detail).text())
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait DatumProjectionsCommands<K: Kernel> {
    /// Projects the construction plane, axis or point `source` into
    /// `sketch` (Project), or with `section` intersects it with the
    /// sketch's plane (Intersect); see the module documentation. A
    /// construction feature comes before the sketch in the timeline, in the
    /// sketch's component, or in another component through the link of
    /// `occurrence` (seen at `context`), as another component's geometry
    /// is projected. Refused, in words, where the datum gives nothing on
    /// the plane: a plane projected, a point intersected, a plane parallel
    /// to the sketch's or on it, an axis parallel to it. Guide lines are
    /// always construction geometry; `construction` (mitcad#2786) is the
    /// sketch's Construction mode, which points ignore.
    #[allow(clippy::too_many_arguments)]
    fn project_datum(
        &mut self,
        sketch: FeatureUid,
        source: DatumSource,
        linked: bool,
        section: bool,
        occurrence: Option<&[OccurrenceUid]>,
        context: Option<&[OccurrenceUid]>,
        construction: bool,
    ) -> Result<EditReport, ModelError>;
}

impl<K: Kernel> DatumProjectionsCommands<K> for Document<K> {
    #[allow(clippy::too_many_arguments)]
    fn project_datum(
        &mut self,
        sketch: FeatureUid,
        source: DatumSource,
        linked: bool,
        section: bool,
        occurrence: Option<&[OccurrenceUid]>,
        context: Option<&[OccurrenceUid]>,
        construction: bool,
    ) -> Result<EditReport, ModelError> {
        let fail = |e: String| invalid(format!("projection of {source}: {e}"));
        let target = self.projection_target(sketch, occurrence, context, &fail)?;
        let (datum, named) = match source {
            DatumSource::Origin(origin) => (origin.datum(), origin.display_name().to_owned()),
            DatumSource::Feature(uid) => {
                let at = self.state.require(uid)?;
                let entry = &self.state.features[at];
                let named = format!("{} ({uid})", entry.name);
                if crate::features::construction::datum_kind(&entry.def).is_none() {
                    return Err(told(
                        "only a construction plane, axis or point can be used here",
                        format!("{named} is not a construction plane, axis or point"),
                    ));
                }
                let target_entry = &self.state.features[target.position];
                if at > target.position {
                    return Err(told(
                        "the construction feature comes after the sketch in the timeline; only \
                         one before the sketch can be used",
                        format!(
                            "{named} comes after {} ({sketch}) in the timeline",
                            target_entry.name
                        ),
                    ));
                }
                if entry.component != target.from {
                    let assembly = &self.state.assembly;
                    return Err(told(
                        "the construction feature is in another component: pick it where an \
                         occurrence of that component shows it",
                        format!(
                            "{named} is in {}, not in {}",
                            assembly.name(entry.component),
                            assembly.name(target.from)
                        ),
                    ));
                }
                let datum = self.datum(uid).ok_or_else(|| {
                    told(
                        "the construction feature has no result at the timeline marker",
                        format!("{named} has no datum at the timeline marker"),
                    )
                })?;
                (datum, named)
            }
        };
        let ProjectionTarget {
            frame,
            link,
            to_sketch,
            moved,
            ..
        } = target;
        // In the sketch's component's coordinates, where its frame is.
        let datum = match &to_sketch {
            Some(t) => placed(datum, t),
            None => datum,
        };
        let curves = datum_curves(&datum, &frame, section).map_err(|refusal| {
            told(
                refusal.message(),
                format!("{named} on {sketch}: {}", refusal.message()),
            )
        })?;
        let groups = vec![SourceCurves {
            source: Some(ProjectionSource::Datum(source)),
            chain: Vec::new(),
            curves,
            outline: false,
        }];
        // Guide lines are construction geometry whatever the mode: they
        // bound no profile.
        let guides = groups[0]
            .curves
            .iter()
            .any(crate::sketch::datum_project::is_guide);
        self.push_projections(
            sketch,
            &frame,
            groups,
            None,
            Projecting {
                body: None,
                link,
                linked,
                section,
                automatic: false,
                label: if section {
                    "Section Curves to {sketch}"
                } else {
                    "Project to {sketch}"
                },
                construction: construction || guides,
                moved,
            },
        )
    }
}
