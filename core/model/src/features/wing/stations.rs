// SPDX-License-Identifier: MIT
//! A wing's definition as the evaluated wing takes it (mitcad#7196): what
//! may stand together in one, what a section that leaves something out has,
//! and which halves and bodies there are. docs/wings.md "The Wing
//! definition".

use mitcad_vec3::{add, scale};
use mitcad_wing::{
    ChordLaw, EndProfile, GuidedSpec, PanelSpec, Station, TipSpec, Transition, WingSpec,
    WingletSpec,
};

use super::panel::{MIN_SPAN, NO_SPAN, QUARTER};
use super::{
    ChordDistribution, PanelTransition, SectionId, SectionProfile, TipAlignment, TipGeometry,
    TipProfile, WingBodies, WingDef, WingSection, WingSymmetry, Wingtip,
};
use crate::profile::SketchFrame;
use crate::sketch::airfoil::AirfoilProfile;

/// What the root's station is called when the definition names it nothing.
pub const ROOT_NAME: &str = "Root";

/// A half of the wing: the side of the root's plane it is on, and whether
/// it is the second one of a wing that has both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Half {
    /// Its span runs against the normal of the root's plane.
    pub against: bool,
    /// Its faces have the mirrored half's names, its bodies the numbers.
    pub mirrored: bool,
}

impl Half {
    /// A direction of the wing's own coordinates (x along the root's chord,
    /// y up, z outwards) on this half, the root's plane in `frame`.
    pub fn direction(self, frame: &SketchFrame, [x, y, z]: [f64; 3]) -> [f64; 3] {
        let outwards = if self.against { -z } else { z };
        add(
            add(scale(frame.x_axis, x), scale(frame.y_axis, y)),
            scale(frame.normal(), outwards),
        )
    }

    /// A point of the wing's own coordinates on this half.
    pub fn point(self, frame: &SketchFrame, at: [f64; 3]) -> [f64; 3] {
        add(frame.origin, self.direction(frame, at))
    }
}

/// What a panel without a name is called.
pub fn panel_name(id: SectionId) -> String {
    format!("Panel {}", id.number())
}

/// What a station without a name is called.
pub fn station_name(id: SectionId) -> String {
    format!("Station {}", id.number())
}

impl<P> WingDef<P> {
    /// The fields that stand together, whatever their values are.
    pub(super) fn check_form(&self) -> Result<(), String> {
        let single = self.span.is_some()
            || self.tip_chord.is_some()
            || self.sweep_angle.is_some()
            || self.dihedral_angle.is_some()
            || self.twist_angle.is_some()
            || self.tip_profile.is_some();
        if self.sections.is_empty() {
            if self.span.is_none() {
                return Err("a wing needs a span, or sections with spans of their own".to_owned());
            }
        } else if single {
            return Err(
                "a wing has either the span, tip and angles of a single panel or a list of \
                 sections, not both"
                    .to_owned(),
            );
        }
        for (i, section) in self.sections.iter().enumerate() {
            if self.sections[..i].iter().any(|s| s.id == section.id) {
                return Err("two sections of the wing have the same id".to_owned());
            }
            if section.incidence_angle.is_some() && section.twist_angle.is_some() {
                return Err(
                    "a wing's section has either an incidence or a twist, not both: each of them \
                     alone sets the angle of its station"
                        .to_owned(),
                );
            }
            if let ChordDistribution::Elliptical {
                start_ratio,
                end_ratio,
            } = &section.chord_distribution
                && start_ratio.is_some() != end_ratio.is_some()
            {
                return Err(
                    "an elliptical chord distribution has both a start and an end ratio or \
                     neither of them: together they say which part of the ellipse the panel has"
                        .to_owned(),
                );
            }
        }
        let elliptical = |section: &WingSection<P>| {
            matches!(
                section.chord_distribution,
                ChordDistribution::Elliptical { .. }
            )
        };
        if self
            .sections
            .windows(2)
            .any(|w| !w[0].transition.is_break() && w.iter().any(elliptical))
        {
            return Err(
                "a panel with an elliptical chord distribution has its own course: choose a break \
                 between it and its neighbor, or a linear chord distribution"
                    .to_owned(),
            );
        }
        if let Some((Some(_), true)) = self.wingtip.as_deref().map(Wingtip::alignment) {
            return Err(
                "a wingtip has either an alignment or a tip point on the chord, not both: each of \
                 them alone places the tip's end"
                    .to_owned(),
            );
        }
        if self.bodies == WingBodies::Halves && self.symmetry != WingSymmetry::Both {
            return Err(
                "only a wing with both halves can have a body for each half: choose both halves \
                 or one joined body"
                    .to_owned(),
            );
        }
        if self.several_bodies() && !self.operation.makes_bodies() {
            return Err(
                "separate bodies of a wing are for a new body or a new component: one joined body \
                 is joined to, cut from or intersected with others"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// Whether it asks for more than the one joined solid.
    pub(super) fn several_bodies(&self) -> bool {
        self.bodies != WingBodies::Joined || self.separate_tip()
    }

    /// Whether the wingtip is a body of its own.
    pub(super) fn separate_tip(&self) -> bool {
        self.wingtip.as_ref().is_some_and(|tip| tip.separate_body())
    }

    /// Whether it is what a wing was before it had sections: one panel with
    /// a flat end on one side, which the kernel lofts. (Its chord has no
    /// distribution but the linear one: that is a section's.)
    pub(super) fn is_single_panel(&self) -> bool {
        self.sections.is_empty()
            && self
                .wingtip
                .as_ref()
                .is_none_or(|tip| matches!(**tip, Wingtip::Flat))
            && self.symmetry != WingSymmetry::Both
            && self.bodies == WingBodies::Joined
    }
}

impl<P: Clone> WingDef<P> {
    /// Its sections from the root outwards; those of a single panel in the
    /// old fields are the one section [`SectionId::FIRST`]. None without a
    /// span.
    pub fn all_sections(&self) -> Option<Vec<WingSection<P>>> {
        if !self.sections.is_empty() {
            return Some(self.sections.clone());
        }
        let span = self.span.clone()?;
        Some(vec![WingSection {
            sweep_angle: self.sweep_angle.clone(),
            dihedral_angle: self.dihedral_angle.clone(),
            chord: self.tip_chord.clone(),
            twist_angle: self.twist_angle.clone(),
            // Without a tip profile the root's: for the first section the
            // station before is the root.
            profile: self
                .tip_profile
                .clone()
                .map_or(SectionProfile::Previous, SectionProfile::Own),
            ..WingSection::new(SectionId::FIRST, span)
        }])
    }
}

impl ChordDistribution<f64> {
    /// As the evaluated wing takes it. (Of the two ratios both are there or
    /// neither: `WingDef::check_form`.)
    fn law(&self) -> ChordLaw {
        match self {
            Self::Linear => ChordLaw::Linear,
            Self::Elliptical {
                start_ratio,
                end_ratio,
            } => ChordLaw::Elliptical {
                arc: start_ratio.zip(*end_ratio).map(|(start, end)| [start, end]),
            },
        }
    }
}

impl WingDef<f64> {
    /// Its halves in the order of their bodies. The sections have to be
    /// ones [`WingDef::spec`] takes.
    pub fn halves(&self) -> Vec<Half> {
        let first = self.sections.first().map(|section| section.span);
        let against = first.or(self.span).is_some_and(|span| span < 0.0);
        let half = |against, mirrored| Half { against, mirrored };
        match self.symmetry {
            WingSymmetry::Half => vec![half(against, false)],
            WingSymmetry::Mirrored => vec![half(!against, false)],
            WingSymmetry::Both => vec![half(against, false), half(!against, true)],
        }
    }

    /// The wing the values give, in the root plane's coordinates, every
    /// value that is left out filled in. A wingtip that is made of curves or
    /// a profile of the design is not in it: the wing ends with its last
    /// station.
    pub fn spec(&self) -> Result<WingSpec, String> {
        self.spec_with(None)
    }

    /// The same with the curves and the profile of the wingtip.
    pub fn spec_with(&self, geometry: Option<&TipGeometry>) -> Result<WingSpec, String> {
        self.check_form()?;
        let sections = self.all_sections().ok_or(NO_SPAN)?;
        let last = sections.len() - 1;
        let against = sections
            .iter()
            .map(|section| section.span)
            .find(|span| span.abs() >= MIN_SPAN)
            .is_some_and(|span| span < 0.0);
        let pivot = self.twist_axis_ratio.unwrap_or(QUARTER);
        let root = Station {
            name: self
                .root_name
                .clone()
                .unwrap_or_else(|| ROOT_NAME.to_owned()),
            chord: self.root_chord,
            incidence: self.incidence_angle.unwrap_or(0.0),
            pivot_ratio: pivot,
            profile: (*self.root_profile).clone(),
            trailing_edge: self.trailing_edge.clone(),
        };
        let mut before = root.clone();
        let mut panels = Vec::with_capacity(sections.len());
        for (i, section) in sections.into_iter().enumerate() {
            let chord_law = match section.transition {
                PanelTransition::Tangent if i < last => ChordLaw::Joined(Transition::Tangent),
                PanelTransition::Smooth if i < last => ChordLaw::Joined(Transition::Smooth),
                _ => section.chord_distribution.law(),
            };
            let span = section.span;
            // One too short has no side: the evaluated wing refuses it and
            // names its panel.
            if span.abs() >= MIN_SPAN && (span < 0.0) != against {
                return Err(
                    "all panels of a wing run to the same side: their spans are either all \
                     positive or all negative"
                        .to_owned(),
                );
            }
            let outer = Station {
                name: section
                    .station_name
                    .unwrap_or_else(|| station_name(section.id)),
                chord: section.chord.unwrap_or(before.chord),
                incidence: section
                    .incidence_angle
                    .unwrap_or_else(|| before.incidence + section.twist_angle.unwrap_or(0.0)),
                pivot_ratio: section.twist_axis_ratio.unwrap_or(pivot),
                profile: match section.profile {
                    SectionProfile::Previous => before.profile,
                    SectionProfile::Root => root.profile.clone(),
                    SectionProfile::Own(profile) => *profile,
                },
                trailing_edge: section
                    .trailing_edge
                    .unwrap_or_else(|| root.trailing_edge.clone()),
            };
            panels.push(PanelSpec {
                number: section.id.number(),
                name: section.name.unwrap_or_else(|| panel_name(section.id)),
                span: span.abs(),
                sweep: section.sweep_angle.unwrap_or(0.0),
                sweep_reference_ratio: section.sweep_reference_ratio.unwrap_or(QUARTER),
                dihedral: section.dihedral_angle.unwrap_or(0.0),
                chord_law,
                outer: outer.clone(),
            });
            before = outer;
        }
        let tip = self.tip_spec(before.chord, geometry);
        Ok(WingSpec { root, panels, tip })
    }

    /// The airfoil at a wingtip's end; the inner None: the last station's.
    /// None: it is drawn in a sketch, and `geometry` does not have it.
    fn end_profile(
        &self,
        profile: &TipProfile<f64>,
        geometry: Option<&TipGeometry>,
    ) -> Option<Option<EndProfile>> {
        let own: &AirfoilProfile<f64> = match profile {
            TipProfile::Previous => return Some(None),
            TipProfile::Root => &self.root_profile,
            TipProfile::Own(profile) => profile,
            TipProfile::Sketch(_) => geometry?.profile.as_ref()?,
        };
        Some(Some(EndProfile {
            profile: own.clone(),
            trailing_edge: self.trailing_edge.clone(),
        }))
    }

    /// The wingtip on a last station of the chord `chord`, with the
    /// defaults of docs/wings.md.
    fn tip_spec(&self, chord: f64, geometry: Option<&TipGeometry>) -> TipSpec {
        let angle = |value: Option<f64>, degrees: f64| value.unwrap_or(degrees.to_radians());
        match self.wingtip.as_deref() {
            None | Some(Wingtip::Flat) => TipSpec::Flat,
            Some(Wingtip::Guided { profile, .. }) => {
                let guides = geometry.and_then(|geometry| geometry.guides.clone());
                match guides.zip(self.end_profile(profile, geometry)) {
                    Some(([leading, trailing], end)) => TipSpec::Guided(Box::new(GuidedSpec {
                        leading,
                        trailing,
                        end,
                    })),
                    None => TipSpec::Flat,
                }
            }
            Some(Wingtip::Winglet {
                height,
                cant_angle,
                sweep_angle,
                toe_angle,
                chord: own,
                profile,
                twist_angle,
                junction_radius,
                ..
            }) => match self.end_profile(profile, geometry) {
                Some(end) => TipSpec::Winglet(Box::new(WingletSpec {
                    height: height.unwrap_or(chord),
                    cant: angle(*cant_angle, 90.0),
                    sweep: angle(*sweep_angle, 30.0),
                    toe: angle(*toe_angle, 0.0),
                    chord: own.unwrap_or(0.5 * chord),
                    twist: angle(*twist_angle, 0.0),
                    junction_radius: junction_radius.unwrap_or(0.15 * chord),
                    end,
                })),
                None => TipSpec::Flat,
            },
            Some(Wingtip::Beveled {
                extension,
                rotation_angle,
                ..
            }) => TipSpec::Beveled {
                extension: extension.unwrap_or(0.1 * chord),
                rotation: angle(*rotation_angle, 30.0),
            },
            Some(Wingtip::Rounded { extension, .. }) => TipSpec::Rounded {
                extension: *extension,
            },
            Some(Wingtip::Elliptical {
                extension,
                termination_ratio,
                alignment,
                offset,
                height,
                ..
            }) => TipSpec::Elliptical {
                extension: extension.unwrap_or(0.25 * chord),
                termination_ratio: termination_ratio.unwrap_or(0.5),
                alignment: alignment.as_ref().map(TipAlignment::ratio),
                offset: offset.unwrap_or(0.0),
                height: height.unwrap_or(0.0),
            },
            Some(Wingtip::Raked {
                extension,
                sweep_angle,
                alignment,
                chord_ratio,
                height,
                rotation_angle,
                leading_edge_radius,
                trailing_edge_radius,
                ..
            }) => TipSpec::Raked {
                extension: extension.unwrap_or(0.25 * chord),
                // Along the line it is aligned to, else swept.
                sweep: angle(*sweep_angle, if alignment.is_some() { 0.0 } else { 45.0 }),
                alignment: alignment.as_ref().map(TipAlignment::ratio),
                chord_ratio: chord_ratio.unwrap_or(0.5),
                height: height.unwrap_or(0.0),
                rotation: angle(*rotation_angle, 0.0),
                leading_edge_radius: leading_edge_radius.unwrap_or(0.0),
                trailing_edge_radius: trailing_edge_radius.unwrap_or(0.0),
            },
            Some(Wingtip::Pointed {
                extension,
                termination_ratio,
                alignment,
                offset,
                height,
                ..
            }) => TipSpec::Pointed {
                extension: extension.unwrap_or(0.5 * chord),
                termination_ratio: termination_ratio.unwrap_or(0.5),
                alignment: alignment.as_ref().map(TipAlignment::ratio),
                offset: offset.unwrap_or(0.0),
                height: height.unwrap_or(0.0),
            },
        }
    }
}

/// The evaluated wing's input of a definition whose values `value` reads:
/// parameters, their names or numbers. For the wing itself and for what
/// takes it as its source.
pub fn spec<P>(
    def: &WingDef<P>,
    value: &mut dyn FnMut(&P) -> Result<f64, String>,
) -> Result<WingSpec, String> {
    def.map_params(&mut |_, item| value(item))?.spec()
}
