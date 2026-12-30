// SPDX-License-Identifier: MIT
//! Wing (mitcad#6185; reference/solid-features.md "Wing"): a solid wing
//! panel from a root and a tip airfoil, without a sketch, a plane or a loft
//! made for it. The airfoils are the shared definition of
//! `docs/airfoils.md`; the panel's numbers are [`panel`]'s.
//!
//! It is placed as the primitives are ([`super::primitive`]): on a plane at
//! `center`, or by picked geometry (`at`). There lies the root's quarter
//! chord. The plane's x axis runs along the root's chord towards the
//! trailing edge, its y axis up through the section, and the span along its
//! normal, against it when negative: the same panel mirrored in the root's
//! plane, the other hand.
//!
//! The solid is the kernel's loft ([`Kernel::loft`]) through the panel's
//! sections, all parallel to the root. They have the same curves on the same
//! knots, matched at the leading edge and at the ends of the trailing edge,
//! so that equal parameters are joined. The result is checked: its faces
//! are the panel's five (four with a sharp trailing edge), and its volume is
//! the panel's own.
//!
//! That is a wing of one panel with a flat end on one side. One with more
//! sections, a wingtip, both halves or separate bodies (mitcad#7196,
//! docs/wings.md) is made of the surfaces of the evaluated wing
//! (`mitcad_wing`, by [`stations`]), sewn by [`shell`].
//!
//! Faces: `upper`, `lower`, `trailing_edge` (not of a sharp one), `root` and
//! `tip`, whatever the values are, so that what a later feature refers to
//! stays through every change of size, angle and profile. The other panels'
//! and the mirrored half's have a key ([`shell`]).

/// The panel's checked values and the sections of its loft.
mod panel;
/// Sections, wingtips, halves and bodies in a definition.
mod parts;
/// The edits of a definition's sections.
pub mod sections;
/// The solids of a wing that is no single panel.
mod shell;
/// The definition as the evaluated wing takes it.
mod stations;
/// Guide curves and drawn profiles of a wingtip.
mod tip_geometry;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use mitcad_model_base::segments::NamedSegment;
use mitcad_vec3::{add, scale};
use mitcad_wing::Wing;

use super::extrude::{check_profiles, profile_references};
use super::face_refs::kernel_error;
use super::geom_ref::GeomRef;
use super::mapping::map_params;
use super::place_at::{PlaceAt, map_at};
use super::primitive::{Common, Coord, check_point, map_center, origin};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, Operation,
    References, ToolUse,
};
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::{Kernel, KernelError};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SketchFrame};
use crate::sketch::airfoil::{AirfoilProfile, AirfoilSection, TrailingEdge};
use crate::sweeps::{LoftEnd, LoftSection, LoftSpec};
use crate::topo::{FaceName, RegionKey, SegmentKey};
use panel::Panel;
pub use parts::{
    ChordDistribution, PanelTransition, SectionId, SectionProfile, TipAlignment, TipProfile,
    WingBodies, WingSection, WingSymmetry, Wingtip,
};
pub(crate) use shell::{body_name, body_numbers};
pub use stations::{Half, ROOT_NAME, panel_name, spec, station_name};
pub(crate) use tip_geometry::whole_spec;
pub use tip_geometry::{TipGeometry, drawn_profile, guide_points};

fn map_sections<P, Q, E>(
    sections: &[WingSection<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<WingSection<Q>>, E> {
    sections
        .iter()
        .map(|section| section.map_params(f))
        .collect()
}

/// A flat end is what a wing without a wingtip has: it is not kept.
fn map_wingtip<P, Q, E>(
    wingtip: &Option<Box<Wingtip<P>>>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<Box<Wingtip<Q>>>, E> {
    match wingtip.as_deref() {
        None | Some(Wingtip::Flat) => Ok(None),
        Some(tip) => tip.map_params(f).map(|tip| Some(Box::new(tip))),
    }
}

/// The trailing edge of a definition that names none.
fn standard<P>() -> TrailingEdge<P> {
    TrailingEdge::Standard
}

fn map_root_profile<P, Q, E>(
    profile: &AirfoilProfile<P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Box<AirfoilProfile<Q>>, E> {
    profile.map_params("root_profile", f).map(Box::new)
}

fn map_tip_profile<P, Q, E>(
    profile: &Option<Box<AirfoilProfile<P>>>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<Box<AirfoilProfile<Q>>>, E> {
    profile
        .as_ref()
        .map(|p| p.map_params("tip_profile", f).map(Box::new))
        .transpose()
}

fn map_trailing_edge<P, Q, E>(
    edge: &TrailingEdge<P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<TrailingEdge<Q>, E> {
    edge.map_params("trailing_edge", f)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WingDef<P = ParamId> {
    /// The root's plane; none with `at`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<GeomRef>,
    /// The root's quarter chord, in plane coordinates.
    #[serde(default = "origin")]
    pub center: [Coord<P>; 2],
    /// From the root to the tip along the plane's normal, against it when
    /// negative: the projected span, not the length along the panel. Of a
    /// single panel, as the tip's chord, profile and the angles but the
    /// incidence: a wing with `sections` has none of them.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub span: Option<P>,
    pub root_chord: P,
    /// Left out: the root's chord.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub tip_chord: Option<P>,
    /// Of the quarter chord line, seen square to the root's chord; positive
    /// moves the tip towards the trailing edge.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub sweep_angle: Option<P>,
    /// Of the quarter chord line, seen along the chord; positive raises the
    /// tip.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub dihedral_angle: Option<P>,
    /// Of the root's chord against the plane's x axis; positive raises the
    /// leading edge.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub incidence_angle: Option<P>,
    /// The tip's incidence less the root's, growing evenly along the span;
    /// negative is washout.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub twist_angle: Option<P>,
    /// The point of each chord that the incidence and the twist turn it
    /// about, from the leading edge; left out: 0.25.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub twist_axis_ratio: Option<P>,
    /// Boxed, as the tip's: the enum of all the definitions stays small
    /// (clippy large_enum_variant).
    pub root_profile: Box<AirfoilProfile<P>>,
    /// Left out: the root's profile.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub tip_profile: Option<Box<AirfoilProfile<P>>>,
    /// Of every station that has none of its own; a custom thickness is the same along the span.
    #[serde(
        default = "standard",
        skip_serializing_if = "TrailingEdge::is_standard"
    )]
    pub trailing_edge: TrailingEdge<P>,
    pub operation: Operation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<BodyUid>,
    /// Placed by picked geometry instead of `plane` and `center`
    /// (`place_at.rs`).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub at: Option<PlaceAt<P>>,
    /// Bodies of other components that the plane's face is on, as a
    /// primitive's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
    /// What the root's station is called.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_name: Option<String>,
    /// The panels from the root outwards (mitcad#7196); empty for a wing
    /// whose single panel is in the fields above.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<WingSection<P>>,
    /// None: a flat end.
    #[serde(
        default = "Default::default",
        deserialize_with = "parts::read_wingtip",
        skip_serializing_if = "Option::is_none"
    )]
    pub wingtip: Option<Box<Wingtip<P>>>,
    #[serde(default, skip_serializing_if = "WingSymmetry::is_default")]
    pub symmetry: WingSymmetry,
    #[serde(default, skip_serializing_if = "WingBodies::is_default")]
    pub bodies: WingBodies,
}

impl<P> WingDef<P> {
    pub const TYPE: &'static str = "wing";
    pub const BASE_NAME: &'static str = "Wing";

    map_params! {
        WingDef {
            plane: clone,
            center: with(map_center),
            span: option,
            root_chord: param,
            tip_chord: option,
            sweep_angle: option,
            dihedral_angle: option,
            incidence_angle: option,
            twist_angle: option,
            twist_axis_ratio: option,
            root_profile: with(map_root_profile),
            tip_profile: with(map_tip_profile),
            trailing_edge: with(map_trailing_edge),
            operation: copy,
            participants: clone,
            at: with(map_at),
            links: clone,
            root_name: clone,
            sections: with(map_sections),
            wingtip: with(map_wingtip),
            symmetry: copy,
            bodies: copy,
        }
    }
}

impl WingDef {
    fn common(&self) -> Common<'_> {
        Common {
            what: "wing",
            plane: self.plane.as_ref(),
            at: self.at.as_ref(),
            point: &self.center,
            operation: self.operation,
            participants: &self.participants,
            links: &self.links,
        }
    }
}

impl WingDef<f64> {
    /// The evaluated wing, refused in the words the feature refuses the
    /// values with: also for a single panel, whose loft takes less twist
    /// than the evaluated wing's faces do. `geometry`: what a wingtip is made
    /// of beside its values ([`Wingtip::needs_geometry`]); without it the
    /// wing is looked at as far as its last station.
    pub fn evaluated(&self, geometry: Option<&TipGeometry>) -> Result<Wing, String> {
        self.check_form()?;
        if self.is_single_panel() {
            Panel::new(self)?;
            Wing::new(&self.spec()?)
        } else {
            shell::checked(self, geometry)
        }
    }
}

impl FeatureInfo for WingDef {
    fn references(&self) -> References {
        let mut references = self.common().references();
        if let Some(tip) = self.wingtip.as_deref() {
            for path in tip.guides().into_iter().flatten() {
                path.add_references(&mut references);
            }
            if let Some(profile) = tip.sketch_profile() {
                profile_references(std::slice::from_ref(profile), &mut references);
            }
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        self.common().check(ctx)?;
        if let Some(tip) = self.wingtip.as_deref() {
            for path in tip.guides().into_iter().flatten() {
                path.check(ctx)?;
            }
            if let Some(profile) = tip.sketch_profile() {
                if profile.link.is_some() {
                    return Err(
                        "the end profile of a wingtip is drawn in a sketch of the wing's own \
                         component"
                            .to_owned(),
                    );
                }
                check_profiles(ctx, std::slice::from_ref(profile))?;
            }
        }
        self.check_form()
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_point("wing", &self.center, value)?;
        let values = self.map_params(&mut |_, id| Ok::<f64, String>(value(*id)))?;
        if self.is_single_panel() {
            Panel::new(&values).map(|_| ())
        } else {
            shell::checked(&values, None).map(|_| ())
        }
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn new_component(&self) -> bool {
        self.operation == Operation::NewComponent
    }

    fn tool_use(&self) -> Option<ToolUse> {
        Some(self.common().tool_use())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::by_operation(self.operation, &self.participants)
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for WingDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        // A face of another component's body to stand on, as a primitive's.
        ctx.geom_links.clone_from(&self.links);
        let values = self.map_params(&mut |_, id| ctx.param(*id))?;
        let common = self.common();
        if !values.is_single_panel() {
            values.check_form()?;
            let frame = common.frame(ctx)?;
            let geometry = self.tip_geometry(ctx, &frame)?;
            let parts = shell::parts(&values, geometry.as_ref())?;
            let output = if self.several_bodies() {
                shell::bodies(ctx, &frame, &parts)
            } else {
                let tool = shell::solid(ctx.kernel, ctx.uid, &frame, &parts[0])?;
                common.evaluate(ctx, tool)
            };
            return output.map(|output| placed(output, frame));
        }
        let panel = Panel::new(&values)?;
        let frame = common.frame(ctx)?;
        let tool = solid(ctx.kernel, ctx.uid, &frame, &panel)?;
        common
            .evaluate(ctx, tool)
            .map(|output| placed(output, frame))
    }
}

/// The result with where the root lies, for what is made in the wing.
fn placed<S>(mut output: FeatureOutput<S>, frame: SketchFrame) -> FeatureOutput<S> {
    output.extras.wing_frame = Some(frame);
    output
}

/// A section's outline from the leading edge as the kernel's profile region,
/// its curves numbered by what they are, the same in every section.
fn region(segments: Vec<NamedSegment>) -> Result<ProfileRegion, String> {
    let count = segments.len();
    // The curves' numbers only join the outline up; the faces are renamed.
    let id = |i: usize| -> Result<EntityUid, String> {
        u32::try_from(i % count + 1)
            .map(EntityUid)
            .map_err(|e| e.to_string())
    };
    let segments: Vec<ProfileSegment> = segments
        .into_iter()
        .enumerate()
        .map(|(i, segment)| {
            Ok::<_, String>(ProfileSegment {
                key: SegmentKey::between(id(i)?, id(i + count - 1)?, id(i + 1)?),
                geometry: segment.geometry,
            })
        })
        .collect::<Result<_, _>>()?;
    let key = RegionKey::new(segments.iter().map(|s| s.key.clone()))
        .ok_or("the wing's section has no outline")?;
    Ok(ProfileRegion {
        key,
        loops: vec![ProfileLoop { segments }],
    })
}

/// The panel's solid with its root in `frame`, its faces named after
/// `feature`.
fn solid<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    frame: &SketchFrame,
    panel: &Panel,
) -> Result<K::Shape, String> {
    let sections: Vec<AirfoilSection> = panel
        .shares
        .iter()
        .map(|share| panel.section(*share))
        .collect::<Result<_, _>>()?;
    let frames: Vec<SketchFrame> = panel
        .shares
        .iter()
        .map(|share| SketchFrame {
            origin: add(frame.origin, scale(frame.normal(), panel.span * share)),
            ..*frame
        })
        .collect();
    let regions: Vec<ProfileRegion> = sections
        .iter()
        .map(|section| region(section.segments()))
        .collect::<Result<_, _>>()?;
    // The points that belong together on every section: the leading edge and
    // the trailing edge's corners.
    let mut corners = vec![
        Vec::new();
        if sections[0].trailing_edge.is_some() {
            3
        } else {
            2
        }
    ];
    for (section, frame) in sections.iter().zip(&frames) {
        let ends = match section.trailing_edge {
            Some([lower, upper]) => vec![section.leading_edge, lower, upper],
            None => {
                let end = section.upper.control[section.upper.control.len() - 1];
                vec![section.leading_edge, end]
            }
        };
        for (corner, point) in corners.iter_mut().zip(ends) {
            corner.push(frame.point(point));
        }
    }
    let shape = kernel
        .loft(&LoftSpec {
            feature,
            sections: frames
                .iter()
                .zip(&regions)
                .map(|(frame, region)| LoftSection::Region {
                    frame: *frame,
                    region,
                })
                .collect(),
            ruled: false,
            closed: false,
            solid: true,
            centerline: None,
            rails: Vec::new(),
            start: LoftEnd::default(),
            end: LoftEnd::default(),
            centerline_frame: None,
            centerline_parallel: false,
            merge_tangent_edges: false,
            start_face: None,
            end_face: None,
            reverse_pairing: false,
            keep_opening: false,
            matches: corners,
            perpendicular_at: Vec::new(),
        })
        .map_err(kernel_error)?;
    // By what each face is, not by the curves' numbers.
    let (first, last) = (&regions[0], &regions[regions.len() - 1]);
    let mut names: Vec<(FaceName, FaceName)> = first.loops[0]
        .segments
        .iter()
        .zip(sections[0].outline())
        .map(|(segment, (edge, _))| {
            (
                FaceName::side(feature, segment.key.clone()),
                FaceName::new(feature, edge.name(), None),
            )
        })
        .collect();
    names.push((
        FaceName::start(feature, first.key.clone()),
        FaceName::new(feature, "root", None),
    ));
    names.push((
        FaceName::end(feature, last.key.clone()),
        FaceName::new(feature, "tip", None),
    ));
    let shape = kernel
        .rename_faces(&shape, "", &names)
        .map_err(kernel_error)?;
    check_solid(
        kernel,
        &shape,
        names.into_iter().map(|(_, name)| name),
        panel.volume()?,
        panel.volume_tolerance()?,
        "the wing's solid does not match its sections: change the twist, the chords or the \
         profiles",
    )?;
    Ok(shape)
}

/// The solid is the wing: its faces are the named ones, each once, and its
/// volume is `volume` within `tolerance`. Else the error is `wrong`.
fn check_solid<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    names: impl IntoIterator<Item = FaceName>,
    volume: f64,
    tolerance: f64,
    wrong: &str,
) -> Result<(), String> {
    let mut faces: Vec<String> = kernel
        .faces(shape)
        .map_err(kernel_error)?
        .into_iter()
        .map(|face| face.names.join(" "))
        .collect();
    let mut wanted: Vec<String> = names.into_iter().map(|name| name.to_string()).collect();
    faces.sort_unstable();
    wanted.sort_unstable();
    if faces != wanted {
        return Err(wrong.to_owned());
    }
    match kernel.mass_properties(shape) {
        Ok(found) if (found.volume - volume).abs() <= tolerance => Ok(()),
        Ok(_) => Err(wrong.to_owned()),
        // A kernel that measures nothing (the model tests').
        Err(KernelError::Unsupported(_)) => Ok(()),
        Err(e) => Err(kernel_error(e)),
    }
}
