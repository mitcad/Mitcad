// SPDX-License-Identifier: MIT
//! What a wing and its structure are given as, every value resolved: the
//! contract between the features that read a definition's parameters and
//! the geometry here. `docs/wings.md` says what each value means.

use mitcad_sketch::airfoil::{AirfoilProfile, TrailingEdge};

/// The point of the chord a value that names none is about.
pub const QUARTER: f64 = 0.25;

/// One of the wing's two surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    Upper,
    Lower,
}

/// One end of a panel.
#[derive(Debug, Clone, PartialEq)]
pub struct Station {
    pub name: String,
    pub chord: f64,
    /// Against the root plane's x axis; positive raises the leading edge.
    pub incidence: f64,
    /// The point of the chord the incidence turns it about, 0 to 1.
    pub pivot_ratio: f64,
    pub profile: AirfoilProfile<f64>,
    pub trailing_edge: TrailingEdge<f64>,
}

/// How a panel's chord goes from its inner end's to its outer end's.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum ChordLaw {
    /// Evenly along the span.
    #[default]
    Linear,
    /// Along an arc of an ellipse whose axis is the panel's wider end:
    /// `docs/wings.md`, "Chord distribution".
    Elliptical {
        /// Where on the arc the inner and the outer end are, each 0 (the
        /// wide end) to 1 and different: what a part of a split panel has.
        /// None: the whole arc, from the wider end to the narrower one.
        arc: Option<[f64; 2]>,
    },
}

/// A panel and the station at its outer end.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelSpec {
    /// Of its id: 2 of `p2`.
    pub number: u32,
    pub name: String,
    /// Along z, greater than zero.
    pub span: f64,
    pub sweep: f64,
    /// The point of the chord whose line has the sweep.
    pub sweep_reference_ratio: f64,
    pub dihedral: f64,
    pub chord_law: ChordLaw,
    pub outer: Station,
}

/// How the wing ends after its last station; the extensions come on top of
/// the panels' spans. Defaults are already filled in.
///
/// `alignment`: the point of the chord whose line, gone on from the last
/// panel as seen from above, the tip's end lies on; None: it is not aligned
/// (`docs/wings.md`, "Tip alignment").
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum TipSpec {
    #[default]
    Flat,
    Beveled {
        /// Of the point that reaches farthest.
        extension: f64,
        /// Of the end about the chord; positive: the upper edge is longer.
        rotation: f64,
    },
    /// None: half the greatest thickness, a half circle there.
    Rounded { extension: Option<f64> },
    Elliptical {
        extension: f64,
        /// Not used with an alignment.
        termination_ratio: f64,
        alignment: Option<f64>,
        offset: f64,
        height: f64,
    },
    Raked {
        extension: f64,
        /// Of the quarter chord's line; with an alignment, of the aligned point's
        /// line against that line gone on straight.
        sweep: f64,
        alignment: Option<f64>,
        chord_ratio: f64,
        height: f64,
        rotation: f64,
        leading_edge_radius: f64,
        trailing_edge_radius: f64,
    },
    Pointed {
        extension: f64,
        /// Not used with an alignment.
        termination_ratio: f64,
        alignment: Option<f64>,
        offset: f64,
        height: f64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct WingSpec {
    pub root: Station,
    /// From the root outwards, one or more.
    pub panels: Vec<PanelSpec>,
    pub tip: TipSpec,
}

/// A place between two stations: a share of the way or a distance along z.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Along {
    Ratio(f64),
    Distance(f64),
}

/// An end of a panel that ribs of two panels can share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Boundary {
    Root,
    /// The outer end of the last chosen panel.
    Tip,
    /// The outer end of the panel with this number.
    Panel(u32),
}

/// Where in its group a rib comes from: what stays the same when others
/// come and go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RibOrigin {
    Boundary(Boundary),
    /// The rib `n`, from 1, inside the stretch that starts with `panel`.
    Inside {
        panel: u32,
        n: u32,
    },
    /// An extra rib, or one of the positions, by its number.
    Extra(u32),
}

/// Which rib: `r1:p1.3`, `r1:root`, `r1:x2`, `r1:p1+`, `r1:p1.3:m`.
/// Displayed and parsed in that form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RibKey {
    /// The group's number: 1 of `r1`.
    pub group: u32,
    pub origin: RibOrigin,
    /// The outer one of a doubled pair.
    pub second: bool,
    /// On the mirrored half only.
    pub mirrored: bool,
}

/// Where a rib is inside its stretch: what an override of it and one that
/// leaves it out keep, so that neither goes over to another rib unnoticed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Within {
    /// The number of intervals of the stretch.
    pub of: u32,
    /// The boundaries at the stretch's ends, from the root: the root, or a
    /// panel, whose outer end it is. The last one's is no [`Boundary::Tip`]
    /// here.
    pub between: [Boundary; 2],
    /// The rib's place from the stretch's start, of its length.
    pub share: f64,
}

/// What a definition says of a rib beside its key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Given {
    /// Nothing: the key as it reads now.
    Key,
    /// Only the number of intervals: the key as it reads now, when that is
    /// their number.
    Of(u32),
    Within(Within),
}

/// A rib that a definition names.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RibRef {
    pub key: RibKey,
    pub given: Given,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Distribution {
    /// This many in a stretch, its ends among them; two or more.
    Count(u32),
    Spacing(f64),
    MaxSpacing(f64),
    /// By number; each at a place of the whole stretch.
    Positions(Vec<(u32, Along)>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtraRib {
    pub number: u32,
    /// The panel's number.
    pub panel: u32,
    pub at: Along,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Orientation {
    /// Parallel to the root's plane.
    Root,
    /// Square to the panel's quarter chord line.
    Span,
    /// Square to the straight spar with this number.
    Spar(u32),
    /// Turned about y from the root's plane; positive: the trailing edge
    /// goes outwards.
    Angle(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RibMode {
    #[default]
    Flat,
    Conforming,
}

/// What a rib is made to: a group's, with an override's laid over it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RibShape {
    pub thickness: f64,
    pub mode: RibMode,
    pub orientation: Orientation,
    /// The part of the chord it has: 0 and 1 for a whole rib.
    pub chord_start_ratio: f64,
    pub chord_end_ratio: f64,
    pub leading_edge_setback: f64,
    pub trailing_edge_setback: f64,
    /// Square to the wing's surface.
    pub upper_allowance: f64,
    pub lower_allowance: f64,
    /// All round, on top of the allowances.
    pub clearance: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RibGroup {
    pub number: u32,
    /// The numbers of its panels; empty: every one the structure has.
    pub panels: Vec<u32>,
    pub distribution: Distribution,
    pub root_rib: bool,
    pub tip_rib: bool,
    pub boundary_ribs: bool,
    pub doubled: Vec<Boundary>,
    pub double_gap: f64,
    pub start_offset: f64,
    pub end_offset: f64,
    /// Ribs that are not made.
    pub exclude: Vec<RibRef>,
    pub extra: Vec<ExtraRib>,
    pub shape: RibShape,
}

/// A spar's section in the plane square to its axis: `width` along the
/// chord, `height` up, before its rotation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SparSection {
    Rod {
        diameter: f64,
    },
    Tube {
        diameter: f64,
        wall: f64,
    },
    Rectangle {
        width: f64,
        height: f64,
    },
    /// Hollow; a square one has equal sides.
    RectangularTube {
        width: f64,
        height: f64,
        wall: f64,
    },
    /// Against the envelope's upper or lower surface.
    Cap {
        side: Side,
        width: f64,
        thickness: f64,
    },
    /// From the envelope's lower surface to its upper one, less the margins.
    Web {
        thickness: f64,
        lower_margin: f64,
        upper_margin: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SparEnd {
    /// The panel's number.
    pub panel: u32,
    pub at: Along,
    /// On the chord, from the leading edge.
    pub chord: Along,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VerticalReference {
    Chord,
    Camber,
    /// Halfway between the two surfaces.
    #[default]
    Middle,
    Upper,
    Lower,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SparPath {
    Straight,
    PerPanel,
    Follow {
        sweep: bool,
        dihedral: bool,
        twist: bool,
    },
    /// The points of a curve in the wing's own coordinates, close enough
    /// together to be its line; the caller has the curve itself.
    Custom(Vec<[f64; 3]>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CutoutKind {
    #[default]
    Hole,
    SlotAbove,
    SlotBelow,
    RecessUpper,
    RecessLower,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cutout {
    pub kind: CutoutKind,
    /// On every side of the member.
    pub clearance: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SparSpec {
    pub number: u32,
    pub section: SparSection,
    pub start: SparEnd,
    pub end: SparEnd,
    pub reference: VerticalReference,
    /// Upwards from the reference.
    pub offset: f64,
    /// About its axis; positive raises the edge towards the leading edge.
    pub rotation: f64,
    pub path: SparPath,
    pub cutout: Cutout,
}
