// SPDX-License-Identifier: MIT
//! Punch (mitcad#3121): forms of a small built-in library (louver, dimple,
//! knockout, lance, flanged hole) placed at points of a flat panel of a
//! sheet. This module holds what a sheet's state keeps of a punch (in its
//! panel's chart, so that the forms follow the panel through unfolds and
//! edits) and the forms' plane geometry: their sections, their footprints
//! on the panel and what the Flat Pattern draws of them.
//! `folded/punch.rs` builds and checks them on the sheet.
//!
//! **The form's frame.** Every form is described in a frame of its own at
//! its point: `u` along the form's length (the panel's direction at the
//! punch's angle), `v` across it (a quarter turn counter-clockwise from
//! `u`, seen from the side the form stands out of) and `w` out of that
//! side, the material lying between `w = -t` and `w = 0`. The sizes are
//! measured on the side the form stands out of.
//!
//! | Form | Sizes | The form |
//! |---|---|---|
//! | `louver` | length, width, height, open side | a hood rising across the width from its closed side to the height at its open side, where it is sheared open; its ends ramp down to the panel at 45 degrees along the length |
//! | `dimple` | diameter, depth, draft, bend radius | a round emboss: the face leaves its plane at the diameter, its wall slants in by the draft from square to the face, its top is flat, its bends have the bend radius (inside) |
//! | `knockout` | diameter, tabs, tab width, slot | a ring of slots `slot` wide around a disc of the diameter, interrupted by the tabs that hold the disc |
//! | `lance` | length, width, height | a bridge sheared along both long sides and raised by the height, its ends ramping at 45 degrees; a height below the thickness is a half-shear |
//! | `flanged_hole` | diameter, height, draft | a hole of the diameter at the top of a collar of the sheet's thickness standing the height out of the face, the collar slanting out by the draft (a countersunk form) |
//!
//! Each surface of a form is the other's offset by the thickness, so the
//! sheet keeps its thickness: the form's material lies between the
//! standing surface's curve and its offset. The louver's and the lance's
//! corners are sharp (the offset of a corner a mitre); the dimple's bends
//! are round, as a bead's (`bead.rs`).
//!
//! **Forms of the user's own** (mitcad#3265, [`PunchShape::Component`]):
//! a component's tool body, standing on its XY plane and rising along its
//! Z axis, is the form's outside in its frame (`u` its X, `v` its Y, `w`
//! its Z), pressed into the sheet with the sheet's thickness as a dimple
//! is; an optional cutting body is cut as it is
//! (`folded/punch.rs` `component_tools`). The shape keeps the bodies and
//! the box the form covers on its face; the punch keeps the outline the
//! Flat Pattern draws of it ([`SheetPunch::outline`]).

use std::f64::consts::{FRAC_PI_2, TAU};

use serde::{Deserialize, Serialize};

use super::bead::{Piece, add2, cross2, left2, right_half, rounded, scale2, sub2, unit2};
use super::{Isometry2, PanelId, SheetReferenceSide};
use crate::ids::BodyUid;
use crate::profile::SegmentGeometry;

/// The forms of the built-in library.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PunchForm {
    #[default]
    Louver,
    Dimple,
    Knockout,
    Lance,
    FlangedHole,
    /// A form of the user's own: a component's tool body (mitcad#3265).
    Component,
}

/// How the Flat Pattern (and its DXF) draws a punch's forms.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PunchFlat {
    /// The form's outline on the face and its inner lines (creases, the
    /// top of a dimple, the slots of a knockout, a flanged hole's hole).
    #[default]
    Formed,
    /// Only the outer outline of what the form covers on the face.
    Footprint,
    /// Only a cross at each point, along the form's axes.
    Mark,
}

/// The side of a louver that is sheared open, seen from the side it stands
/// out of, looking along its length.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PunchSide {
    #[default]
    Left,
    Right,
}

/// A form's resolved sizes, mm and radians.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "form", rename_all = "snake_case")]
pub enum PunchShape {
    Louver {
        length: f64,
        width: f64,
        height: f64,
        open_side: PunchSide,
    },
    Dimple {
        diameter: f64,
        depth: f64,
        draft: f64,
        radius: f64,
    },
    Knockout {
        diameter: f64,
        tabs: u32,
        tab_width: f64,
        slot: f64,
    },
    Lance {
        length: f64,
        width: f64,
        height: f64,
    },
    FlangedHole {
        diameter: f64,
        height: f64,
        draft: f64,
    },
    /// A form of the user's own (mitcad#3265): the tool body pressed in
    /// and the cutting body cut, bodies of a component read in that
    /// component's coordinates, and the box the form covers on its face in
    /// its frame (`min`, `max`: the tool's box grown by the thickness and
    /// the cutting body's box, `u` and `v`), its footprint.
    Component {
        tool: BodyUid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cutter: Option<BodyUid>,
        min: [f64; 2],
        max: [f64; 2],
    },
}

/// A punch as the sheet keeps it ([`super::SheetOverlayKind::Punch`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetPunch {
    /// The flat panel its forms are on.
    pub panel: PanelId,
    /// The panel's surface the forms stand out of (their sizes are
    /// measured on it).
    pub side: SheetReferenceSide,
    /// The forms' points in the panel's chart.
    pub points: Vec<[f64; 2]>,
    /// The forms' `u` and `v` axes in the panel's chart (unit vectors; `v`
    /// is `u` turned a quarter counter-clockwise seen from `side`).
    pub u_axis: [f64; 2],
    pub v_axis: [f64; 2],
    pub shape: PunchShape,
    pub flat: PunchFlat,
    /// How far every form keeps clear of the panel's bends.
    pub clearance: f64,
    pub thickness: f64,
    /// A form of the user's own (mitcad#3265): its outline on the face in
    /// its frame (where the tool body meets the face, and the cutting
    /// body's cut), which the Flat Pattern draws as the form formed; empty
    /// for the built-in forms, and when the outline could not be read (the
    /// footprint is drawn then).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<SegmentGeometry>,
}

/// A louver's and a lance's ends: their run along the length per height
/// (45 degrees).
pub const RAMP_RUN: f64 = 1.0;

/// The most tabs of a knockout.
pub const MAX_TABS: u32 = 12;

/// A dimple's section in its frame's `(s, w)` half plane (`s` from its axis):
/// the standing surface's curve from the axis to the lip and the other
/// surface's, a thickness below it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DimpleSection {
    pub face_half: Vec<Piece>,
    pub other_half: Vec<Piece>,
    /// Where both surfaces leave their planes, from the axis.
    pub half: f64,
    /// Where the flat top ends, from the axis.
    pub top: f64,
}

/// A louver's or a lance's section across (`s` along `v`, the open side of
/// a louver at `+s`) and along (`s` along `u`): the standing surface's
/// curve and the other surface's, a thickness below it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HoodSection {
    pub across: Vec<Piece>,
    pub across_other: Vec<Piece>,
    pub along: Vec<Piece>,
    pub along_other: Vec<Piece>,
}

const DIMPLE_TOO_TIGHT: &str = "the dimple's bends do not fit in its size: make it wider or \
                                deeper, or its bend radius smaller";

impl PunchShape {
    pub fn form(&self) -> PunchForm {
        match self {
            PunchShape::Louver { .. } => PunchForm::Louver,
            PunchShape::Dimple { .. } => PunchForm::Dimple,
            PunchShape::Knockout { .. } => PunchForm::Knockout,
            PunchShape::Lance { .. } => PunchForm::Lance,
            PunchShape::FlangedHole { .. } => PunchForm::FlangedHole,
            PunchShape::Component { .. } => PunchForm::Component,
        }
    }

    /// Whether the form stands out of its side (a knockout only cuts).
    pub fn stands_out(&self) -> bool {
        !matches!(self, PunchShape::Knockout { .. })
    }

    /// What is wrong with the sizes for a sheet `t` thick, in words.
    pub(crate) fn check(&self, t: f64) -> Result<(), String> {
        if !(t.is_finite() && t > 0.0) {
            return Err("a punch needs a sheet of positive thickness".into());
        }
        match *self {
            PunchShape::Dimple { .. } => self.dimple(t).map(|_| ()),
            PunchShape::Louver { .. } | PunchShape::Lance { .. } => self.hood(t).map(|_| ()),
            PunchShape::Knockout {
                diameter,
                tabs,
                tab_width,
                slot,
            } => {
                if !(diameter > 0.0 && tab_width > 0.0 && slot > 0.0) {
                    return Err(
                        "a knockout needs a diameter, a tab width and a slot above zero".into(),
                    );
                }
                if !(1..=MAX_TABS).contains(&tabs) {
                    return Err("a knockout has one to twelve tabs".into());
                }
                if tabs as f64 * tab_angle(diameter, tab_width) >= TAU - 1e-3 {
                    return Err(
                        "the knockout's tabs leave no room for its slots: use fewer or narrower \
                         tabs"
                            .into(),
                    );
                }
                Ok(())
            }
            PunchShape::FlangedHole {
                diameter,
                height,
                draft,
            } => {
                if !(diameter > 0.0 && height > 0.0) {
                    return Err("a flanged hole needs a diameter and a height above zero".into());
                }
                check_draft(draft)
            }
            PunchShape::Component { min, max, .. } => {
                if (0..2).all(|k| min[k].is_finite() && max[k].is_finite() && max[k] > min[k]) {
                    Ok(())
                } else {
                    Err(COMPONENT_EMPTY.into())
                }
            }
        }
    }

    /// The dimple's section for a sheet `t` thick; [`DimpleSection`].
    pub(crate) fn dimple(&self, t: f64) -> Result<DimpleSection, String> {
        let PunchShape::Dimple {
            diameter,
            depth,
            draft,
            radius,
        } = *self
        else {
            return Err(UNMADE.into());
        };
        if !(diameter > 0.0 && depth > 0.0) {
            return Err("a dimple needs a diameter and a depth above zero".into());
        }
        if !(radius.is_finite() && radius > 0.0) {
            return Err("a dimple's bend radius must be above zero".into());
        }
        check_draft(draft)?;
        dimple_profile(self, t)
    }

    /// The louver's or the lance's section; [`HoodSection`].
    pub(crate) fn hood(&self, t: f64) -> Result<HoodSection, String> {
        let (length, width, height, louver) = match *self {
            PunchShape::Louver {
                length,
                width,
                height,
                ..
            } => (length, width, height, true),
            PunchShape::Lance {
                length,
                width,
                height,
            } => (length, width, height, false),
            _ => return Err(UNMADE.into()),
        };
        if !(length > 0.0 && width > 0.0 && height > 0.0) {
            return Err(if louver {
                "a louver needs a length, a width and a height above zero".into()
            } else {
                "a lance needs a length, a width and a height above zero".into()
            });
        }
        let (l, w, h) = (length / 2.0, width / 2.0, height);
        let run = RAMP_RUN * h;
        if l - run <= 1e-6 {
            return Err(if louver {
                "a louver needs a length of more than twice its height".into()
            } else {
                "a lance needs a length of more than twice its height".into()
            });
        }
        let small = "the form is too small for the sheet's thickness: make it larger";
        // Along: the ends ramp up to the height.
        let far = length + width + height + t + 10.0;
        let along_face = [[-l, 0.0], [-l + run, h], [l - run, h], [l, 0.0]];
        let along_other = offset_below(
            &[
                [-l - far, 0.0],
                [-l, 0.0],
                [-l + run, h],
                [l - run, h],
                [l, 0.0],
                [l + far, 0.0],
            ],
            t,
        )
        .ok_or(small)?;
        // Across: a louver rises from its closed side to the height at its
        // open side; a lance is raised whole.
        let (across, across_other) = if louver {
            let face = Piece::Line {
                a: [-w, 0.0],
                b: [w, h],
            };
            let lowered = face.offset(t, -1.0);
            let (a, b) = match lowered {
                Piece::Line { a, b } => (a, b),
                Piece::Arc { .. } => return Err(UNMADE.into()),
            };
            let at = |s: f64| a[1] + (b[1] - a[1]) * (s - a[0]) / (b[0] - a[0]);
            let at_z = |z: f64| a[0] + (b[0] - a[0]) * (z - a[1]) / (b[1] - a[1]);
            // From where it meets the other surface's plane to the open side.
            let start = [at_z(-t), -t];
            let end = [w, at(w)];
            if end[1] <= OPENING {
                return Err(
                    "a louver this low does not open: make it higher than the sheet is thick"
                        .into(),
                );
            }
            (vec![face], vec![Piece::Line { a: start, b: end }])
        } else {
            (
                vec![Piece::Line {
                    a: [-w, h],
                    b: [w, h],
                }],
                vec![Piece::Line {
                    a: [-w, h - t],
                    b: [w, h - t],
                }],
            )
        };
        Ok(HoodSection {
            across,
            across_other,
            along: lines(&along_face),
            along_other: lines(&along_other),
        })
    }

    /// The radius about its point the form reaches on its face.
    pub(crate) fn reach(&self, t: f64) -> Result<f64, String> {
        Ok(match *self {
            PunchShape::Louver { length, width, .. } | PunchShape::Lance { length, width, .. } => {
                (length / 2.0).hypot(width / 2.0)
            }
            PunchShape::Dimple { .. } => self.dimple(t)?.half,
            PunchShape::Knockout { diameter, slot, .. } => diameter / 2.0 + slot,
            PunchShape::FlangedHole { .. } => self.collar(t)?.reach,
            PunchShape::Component { min, max, .. } => {
                let u = min[0].abs().max(max[0].abs());
                let v = min[1].abs().max(max[1].abs());
                u.hypot(v)
            }
        })
    }

    /// A flanged hole's collar; [`Collar`].
    pub(crate) fn collar(&self, t: f64) -> Result<Collar, String> {
        let PunchShape::FlangedHole {
            diameter,
            height,
            draft,
        } = *self
        else {
            return Err(UNMADE.into());
        };
        check_draft(draft)?;
        let tan = draft.tan();
        let hole = diameter / 2.0;
        let wall = t / draft.cos();
        let inner = move |w: f64| hole + (height - w) * tan;
        Ok(Collar {
            hole,
            height,
            tan,
            wall,
            base: inner(0.0) + wall,
            reach: (inner(0.0) + wall).max(inner(-t)),
        })
    }

    /// The outer outline of what the form covers on its face, in its frame
    /// (`u`, `v`).
    pub(crate) fn footprint(&self, t: f64) -> Result<Vec<SegmentGeometry>, String> {
        Ok(match *self {
            PunchShape::Louver { length, width, .. } | PunchShape::Lance { length, width, .. } => {
                rectangle(length / 2.0, width / 2.0)
            }
            PunchShape::Dimple { .. }
            | PunchShape::Knockout { .. }
            | PunchShape::FlangedHole { .. } => vec![circle(self.reach(t)?)],
            PunchShape::Component { min, max, .. } => box_outline(min, max),
        })
    }

    /// The form's outline and inner lines on its face, in its frame.
    pub(crate) fn formed(&self, t: f64) -> Result<Vec<SegmentGeometry>, String> {
        Ok(match *self {
            PunchShape::Louver {
                length,
                width,
                height,
                ..
            }
            | PunchShape::Lance {
                length,
                width,
                height,
            } => {
                let (l, w) = (length / 2.0, width / 2.0);
                let crease = l - RAMP_RUN * height;
                let mut out = rectangle(l, w);
                for u in [-crease, crease] {
                    out.push(SegmentGeometry::Line {
                        start: [u, -w],
                        end: [u, w],
                    });
                }
                out
            }
            PunchShape::Dimple { .. } => {
                let section = self.dimple(t)?;
                let mut out = vec![circle(section.half)];
                if section.top > 1e-6 {
                    out.push(circle(section.top));
                }
                out
            }
            PunchShape::Knockout { .. } => knockout_slots(self)?
                .iter()
                .flatten()
                .map(Piece::geometry)
                .collect(),
            PunchShape::FlangedHole { diameter, .. } => {
                let collar = self.collar(t)?;
                vec![circle(collar.base), circle(diameter / 2.0)]
            }
            // Its outline is the punch's (`SheetPunch::drawn`); the
            // footprint where there is none.
            PunchShape::Component { .. } => self.footprint(t)?,
        })
    }

    /// A cross at the point along the form's axes.
    pub(crate) fn mark(&self, t: f64) -> Result<Vec<SegmentGeometry>, String> {
        let m = (self.reach(t)? / 2.0).min(2.5);
        Ok(vec![
            SegmentGeometry::Line {
                start: [-m, 0.0],
                end: [m, 0.0],
            },
            SegmentGeometry::Line {
                start: [0.0, -m],
                end: [0.0, m],
            },
        ])
    }

    /// What the Flat Pattern draws of the form, in its frame.
    pub(crate) fn drawn(&self, flat: PunchFlat, t: f64) -> Result<Vec<SegmentGeometry>, String> {
        match flat {
            PunchFlat::Formed => self.formed(t),
            PunchFlat::Footprint => self.footprint(t),
            PunchFlat::Mark => self.mark(t),
        }
    }
}

/// A flanged hole's collar in its frame's `(s, w)` half plane: the hole's
/// radius at the top, how high the top stands, how much the collar slants
/// out per height, the wall's width across (the thickness over the
/// draft's cosine), where the collar's outside meets the face and how far
/// the form reaches on the face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Collar {
    pub hole: f64,
    pub height: f64,
    pub tan: f64,
    pub wall: f64,
    pub base: f64,
    pub reach: f64,
}

impl Collar {
    /// The hole's radius at `w`.
    pub(crate) fn inner(&self, w: f64) -> f64 {
        self.hole + (self.height - w) * self.tan
    }
}

/// What went wrong where a form's own construction cannot go on.
pub(crate) const UNMADE: &str = "the punched form could not be made";

/// A form of a component that covers nothing on its face.
pub(crate) const COMPONENT_EMPTY: &str = "the form's tool body covers nothing on the face: model it standing on its component's XY \
     plane, rising along its Z axis";

/// How high a louver's opening must at least be.
const OPENING: f64 = 0.01;

fn check_draft(draft: f64) -> Result<(), String> {
    if draft.is_finite() && (0.0..FRAC_PI_2 - 1e-3).contains(&draft) {
        Ok(())
    } else {
        Err("a form's draft must be at least 0 and less than 90 degrees".into())
    }
}

/// The angle a knockout's tab takes on the disc's rim.
fn tab_angle(diameter: f64, tab_width: f64) -> f64 {
    tab_width / (diameter / 2.0)
}

/// The dimple's section for a sheet `t` thick ([`DimpleSection`]): the
/// standing surface's curve (lips and top corners rounded, every bend of
/// the inside radius `radius`) and its offset by `t` into the material.
pub(crate) fn dimple_profile(shape: &PunchShape, t: f64) -> Result<DimpleSection, String> {
    let PunchShape::Dimple {
        diameter,
        depth,
        draft,
        radius,
    } = *shape
    else {
        return Err(UNMADE.into());
    };
    let (h, d, r) = (diameter / 2.0, depth, radius);
    let run = d * draft.tan();
    if h - run <= 1e-9 {
        return Err(
            "a dimple this deep needs a larger diameter or less draft: its top has no width".into(),
        );
    }
    // The material lies below the standing surface: right of its curve
    // travelling along +s. A corner turning towards it has the surface on
    // its outside.
    let material = -1.0;
    let bend = |turn: f64| if turn == material { r + t } else { r };
    let far = diameter + d + r + t + 10.0;
    let face = rounded(
        &[
            [-h - far, 0.0],
            [-h, 0.0],
            [-h + run, d],
            [h - run, d],
            [h, 0.0],
            [h + far, 0.0],
        ],
        &|_, turn| bend(turn),
    )
    .map_err(|_| DIMPLE_TOO_TIGHT.to_owned())?;
    let face_half = right_half(&face).map_err(|_| DIMPLE_TOO_TIGHT.to_owned())?;
    let other_half: Vec<Piece> = face_half.iter().map(|p| p.offset(t, material)).collect();
    for p in &other_half {
        if let Piece::Arc { r, .. } = p
            && *r <= 1e-9
        {
            return Err(
                "the dimple is too small for the sheet's thickness: make it wider or less deep"
                    .into(),
            );
        }
    }
    let half = face_half.last().ok_or(UNMADE)?.end()[0];
    let top = match face_half.first() {
        Some(Piece::Line { b, .. }) if (b[1] - d).abs() < 1e-9 => b[0],
        _ => 0.0,
    };
    Ok(DimpleSection {
        face_half,
        other_half,
        half,
        top,
    })
}

/// A knockout's slots in its frame: each a closed loop of an outer arc, a
/// line in, an inner arc back and the line out (implied by closing).
pub(crate) fn knockout_slots(shape: &PunchShape) -> Result<Vec<Vec<Piece>>, String> {
    let PunchShape::Knockout {
        diameter,
        tabs,
        tab_width,
        slot,
    } = *shape
    else {
        return Err(UNMADE.into());
    };
    let (inner, outer) = (diameter / 2.0, diameter / 2.0 + slot);
    let tab = tab_angle(diameter, tab_width);
    let n = tabs.max(1);
    let step = TAU / n as f64;
    let polar = |r: f64, a: f64| [r * a.cos(), r * a.sin()];
    let mut out = Vec::new();
    for k in 0..n {
        let from = k as f64 * step + tab / 2.0;
        let sweep = step - tab;
        let to = from + sweep;
        out.push(vec![
            Piece::Arc {
                c: [0.0, 0.0],
                r: outer,
                start: from,
                sweep,
            },
            Piece::Line {
                a: polar(outer, to),
                b: polar(inner, to),
            },
            Piece::Arc {
                c: [0.0, 0.0],
                r: inner,
                start: to,
                sweep: -sweep,
            },
            Piece::Line {
                a: polar(inner, from),
                b: polar(outer, from),
            },
        ]);
    }
    Ok(out)
}

/// A polyline as line pieces.
fn lines(points: &[[f64; 2]]) -> Vec<Piece> {
    points
        .windows(2)
        .map(|p| Piece::Line { a: p[0], b: p[1] })
        .collect()
}

/// A polyline running along `+s` moved `t` below itself (to its right):
/// each line parallel, the corners mitred; the first and last vertices only
/// give directions. None where a line of it would turn back.
fn offset_below(points: &[[f64; 2]], t: f64) -> Option<Vec<[f64; 2]>> {
    let shifted: Vec<([f64; 2], [f64; 2])> = points
        .windows(2)
        .map(|p| {
            let u = unit2(sub2(p[1], p[0]));
            let n = scale2(left2(u), -t);
            (add2(p[0], n), u)
        })
        .collect();
    let mut out = Vec::new();
    for pair in shifted.windows(2) {
        let ((a, u), (b, v)) = (pair[0], pair[1]);
        let det = cross2(u, v);
        if det.abs() < 1e-12 {
            return None;
        }
        let k = cross2(sub2(b, a), v) / det;
        out.push(add2(a, scale2(u, k)));
    }
    // Each line keeps its direction.
    for (i, w) in out.windows(2).enumerate() {
        let u = shifted[i + 1].1;
        if (sub2(w[1], w[0])[0] * u[0] + sub2(w[1], w[0])[1] * u[1]) <= 1e-9 {
            return None;
        }
    }
    Some(out)
}

fn rectangle(l: f64, w: f64) -> Vec<SegmentGeometry> {
    box_outline([-l, -w], [l, w])
}

/// The outline of the box from `min` to `max`, counter-clockwise.
fn box_outline(min: [f64; 2], max: [f64; 2]) -> Vec<SegmentGeometry> {
    let corners = [min, [max[0], min[1]], max, [min[0], max[1]]];
    (0..4)
        .map(|i| SegmentGeometry::Line {
            start: corners[i],
            end: corners[(i + 1) % 4],
        })
        .collect()
}

fn circle(radius: f64) -> SegmentGeometry {
    SegmentGeometry::Circle {
        center: [0.0, 0.0],
        radius,
        start: 0.0,
    }
}

impl SheetPunch {
    /// The map from the frame of the form at `point` to the panel's chart.
    pub(crate) fn frame_at(&self, point: [f64; 2]) -> Isometry2 {
        Isometry2 {
            origin: point,
            x_axis: self.u_axis,
            y_axis: self.v_axis,
        }
    }

    /// Each form's footprint as a closed polyline in the panel's chart.
    pub(crate) fn footprints(&self) -> Result<Vec<Vec<[f64; 2]>>, String> {
        let local = self.shape.footprint(self.thickness)?;
        let mut out = Vec::new();
        for p in &self.points {
            let map = self.frame_at(*p);
            let mut polygon = Vec::new();
            for g in &local {
                polygon.extend(sampled(g).into_iter().map(|q| map.point(q)));
            }
            out.push(polygon);
        }
        Ok(out)
    }

    /// What the Flat Pattern draws of the punch, in the panel's chart: a
    /// form of a component formed is its outline, when it has one.
    pub(crate) fn drawn(&self) -> Result<Vec<SegmentGeometry>, String> {
        let local = match (&self.shape, self.flat) {
            (PunchShape::Component { .. }, PunchFlat::Formed) if !self.outline.is_empty() => {
                self.outline.clone()
            }
            _ => self.shape.drawn(self.flat, self.thickness)?,
        };
        let mut out = Vec::new();
        for p in &self.points {
            let map = self.frame_at(*p);
            out.extend(local.iter().map(|g| super::bead::mapped_geometry(g, map)));
        }
        Ok(out)
    }
}

/// Points along a line or circle of a footprint (a circle every 5
/// degrees), its end left to the next piece.
fn sampled(g: &SegmentGeometry) -> Vec<[f64; 2]> {
    match *g {
        SegmentGeometry::Line { start, .. } => vec![start],
        SegmentGeometry::Circle { center, radius, .. } => (0..72)
            .map(|k| {
                let a = TAU * k as f64 / 72.0;
                [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
            })
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
#[path = "punch_tests.rs"]
mod tests;
