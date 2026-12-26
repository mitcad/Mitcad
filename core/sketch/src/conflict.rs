// SPDX-License-Identifier: MIT
//! Conflicting constraints in words (mitcad#1566, `docs/ui-conventions.md`
//! "Messages and severity"): a sketch that does not solve because its
//! constraints and dimensions contradict each other says so by what the
//! user sees, the constraint's type and the entities it is on, a
//! dimension's value, never by the ids (`k5`, `p15`), which the user sees
//! nowhere. Fixed entities are summarised as "projected geometry" (or
//! "fixed geometry" when none of them is projected), never listed one by
//! one.
//!
//! - [`sentence`]: a sketch whose solve fails, every user item of the
//!   conflict ("conflicting constraints: the Equal between two lines, the
//!   2.00 mm distance and 3 more can't all hold with projected geometry");
//!   the solve's error.
//! - [`blocked`]: an edit refused for a conflict, naming the constraints
//!   and dimensions that block it ("the Equal between two lines can't hold
//!   with the fillet"); `SketchEdit` finds them.
//!
//! What a person reads of them is one whole message for each case
//! (mitcad#3159, `docs/translations.md`), so that it is translated as one:
//! counts of the items ("conflicting constraints: 3 constraints and
//! dimensions can't all hold with projected geometry"), a message for each
//! kind of constraint and dimension ([`redundant`], [`partly`]) or of
//! change ([`Change`]: "the fillet can't hold with other constraints of
//! the sketch (in conflict: 1)"), never an English phrase put in as a
//! value; the items themselves are painted. The sentences above, which
//! name them, are the text's detail for agents and the log.
//! - [`trailer`] and [`split`]: the blocking items' ids for agents, the log
//!   and the application, on a last line of an edit's refusal
//!   (`[conflicts: k5, k7]`, `[conflicts: none]`), which the application
//!   takes off the message it shows and paints those items in the view.

use std::collections::BTreeSet;

use super::pattern::{Binding, BindingKind};
use super::solve::{DimensionInput, SolverItem};
use super::{Constraint, ConstraintKind, ConstraintUid, Entity, EntityKind, Ref};

/// What the words are made of: the sketch's entities, constraints, the
/// dimensions solved (with their values) and the bindings of its patterns
/// and offsets.
#[derive(Clone, Copy)]
pub struct Context<'a> {
    pub entities: &'a [Entity],
    pub constraints: &'a [Constraint],
    pub dimensions: &'a [DimensionInput<'a>],
    pub bindings: &'a [Binding],
}

/// The start of the last line that lists an edit's blocking items.
pub const TRAILER: &str = "\n[conflicts: ";

/// How many items a message names before it counts the rest ("and 3
/// more").
const NAMED: usize = 3;

/// The ids of the blocking items as the last line of a refusal:
/// `\n[conflicts: k5, k7]`, `\n[conflicts: none]` when only fixed geometry
/// and the edit's own constraints conflict.
pub fn trailer(ids: &[ConstraintUid]) -> String {
    let listed: Vec<String> = ids.iter().map(ToString::to_string).collect();
    let listed = if listed.is_empty() {
        "none".to_owned()
    } else {
        listed.join(", ")
    };
    format!("{TRAILER}{listed}]")
}

/// A refusal's message without its [`trailer`], and the ids the trailer
/// lists (empty for `none`); None when the text has no trailer (no
/// conflict).
pub fn split(text: &str) -> (&str, Option<Vec<String>>) {
    let Some(at) = text.rfind(TRAILER) else {
        return (text, None);
    };
    let Some(listed) = text[at + TRAILER.len()..].strip_suffix(']') else {
        return (text, None);
    };
    let ids = if listed == "none" {
        Vec::new()
    } else {
        listed.split(", ").map(str::to_owned).collect()
    };
    (&text[..at], Some(ids))
}

/// What a sketch edit does, as a refusal for a conflict names it
/// (mitcad#1566): its words for agents ([`Change::words`], "the fillet")
/// and, for a person, one whole message for each change and case
/// (mitcad#3159, [`blocked`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Change {
    Fillet,
    Chamfer,
    Trim,
    Extension,
    Split,
    Offset,
    Mirror,
    Pattern,
    NewConstraint,
    NewDimension,
    /// A dimension's new value.
    NewValue,
    /// A driven dimension made driving.
    DrivingDimension,
    EqualSpacing,
    Fix,
    /// Constraints or dimensions activated.
    Activated,
    Move,
    Scale,
    BlendCurve,
    EquationCurve,
    Airfoil,
    /// A spline's end tangent.
    Tangent,
    AutoConstrain,
    /// The coordinates of drawn points written as expressions.
    CoordinateExpressions,
    /// Any other edit.
    #[default]
    Other,
}

impl Change {
    /// The change in words, as agents read it: "the fillet", "the new
    /// dimension".
    pub fn words(self) -> &'static str {
        match self {
            Change::Fillet => "the fillet",
            Change::Chamfer => "the chamfer",
            Change::Trim => "the trim",
            Change::Extension => "the extension",
            Change::Split => "the split",
            Change::Offset => "the offset",
            Change::Mirror => "the mirror",
            Change::Pattern => "the pattern",
            Change::NewConstraint => "the new constraint",
            Change::NewDimension => "the new dimension",
            Change::NewValue => "the new value",
            Change::DrivingDimension => "the driving dimension",
            Change::EqualSpacing => "the equal spacing",
            Change::Fix => "the fix",
            Change::Activated => "the activated constraints",
            Change::Move => "the move",
            Change::Scale => "the scale",
            Change::BlendCurve => "the blend curve",
            Change::EquationCurve => "the equation curve",
            Change::Airfoil => "the airfoil",
            Change::Tangent => "the tangent",
            Change::AutoConstrain => "Auto Constrain",
            Change::CoordinateExpressions => "the coordinates written as expressions",
            Change::Other => "the change",
        }
    }

    /// Blocked by `n` of the sketch's own constraints and dimensions, a
    /// person's whole message (the count after a colon).
    fn against_items(self, n: usize) -> String {
        match self {
            Change::Fillet => {
                format!(
                    "the fillet can't hold with other constraints of the sketch (in conflict: {n})"
                )
            }
            Change::Chamfer => {
                format!(
                    "the chamfer can't hold with other constraints of the sketch (in conflict: {n})"
                )
            }
            Change::Trim => {
                format!(
                    "the trim can't hold with other constraints of the sketch (in conflict: {n})"
                )
            }
            Change::Extension => format!(
                "the extension can't hold with other constraints of the sketch (in conflict: {n})"
            ),
            Change::Split => {
                format!(
                    "the split can't hold with other constraints of the sketch (in conflict: {n})"
                )
            }
            Change::Offset => {
                format!(
                    "the offset can't hold with other constraints of the sketch (in conflict: {n})"
                )
            }
            Change::Mirror => {
                format!(
                    "the mirror can't hold with other constraints of the sketch (in conflict: {n})"
                )
            }
            Change::Pattern => format!(
                "the pattern can't hold with other constraints of the sketch (in conflict: {n})"
            ),
            Change::NewConstraint => format!(
                "the new constraint can't hold with other constraints of the sketch (in conflict: \
                 {n})"
            ),
            Change::NewDimension => format!(
                "the new dimension can't hold with other constraints of the sketch (in conflict: \
                 {n})"
            ),
            Change::NewValue => format!(
                "the new value can't hold with other constraints of the sketch (in conflict: {n})"
            ),
            Change::DrivingDimension => format!(
                "the driving dimension can't hold with other constraints of the sketch (in \
                 conflict: {n})"
            ),
            Change::EqualSpacing => format!(
                "the equal spacing can't hold with other constraints of the sketch (in conflict: \
                 {n})"
            ),
            Change::Fix => {
                format!(
                    "the fix can't hold with other constraints of the sketch (in conflict: {n})"
                )
            }
            Change::Activated => format!(
                "the activated constraints can't hold with other constraints of the sketch (in \
                 conflict: {n})"
            ),
            Change::Move => {
                format!(
                    "the move can't hold with other constraints of the sketch (in conflict: {n})"
                )
            }
            Change::Scale => {
                format!(
                    "the scale can't hold with other constraints of the sketch (in conflict: {n})"
                )
            }
            Change::BlendCurve => format!(
                "the blend curve can't hold with other constraints of the sketch (in conflict: {n})"
            ),
            Change::EquationCurve => format!(
                "the equation curve can't hold with other constraints of the sketch (in conflict: \
                 {n})"
            ),
            Change::Airfoil => format!(
                "the airfoil can't hold with other constraints of the sketch (in conflict: {n})"
            ),
            Change::Tangent => format!(
                "the tangent can't hold with other constraints of the sketch (in conflict: {n})"
            ),
            Change::AutoConstrain => format!(
                "Auto Constrain can't hold with other constraints of the sketch (in conflict: {n})"
            ),
            Change::CoordinateExpressions => format!(
                "the coordinates written as expressions can't hold with other constraints of the \
                 sketch (in conflict: {n})"
            ),
            Change::Other => {
                format!(
                    "the change can't hold with other constraints of the sketch (in conflict: {n})"
                )
            }
        }
    }

    /// Blocked by projected geometry alone, a person's whole message.
    fn against_projected(self) -> &'static str {
        match self {
            Change::Fillet => "the fillet can't hold with projected geometry",
            Change::Chamfer => "the chamfer can't hold with projected geometry",
            Change::Trim => "the trim can't hold with projected geometry",
            Change::Extension => "the extension can't hold with projected geometry",
            Change::Split => "the split can't hold with projected geometry",
            Change::Offset => "the offset can't hold with projected geometry",
            Change::Mirror => "the mirror can't hold with projected geometry",
            Change::Pattern => "the pattern can't hold with projected geometry",
            Change::NewConstraint => "the new constraint can't hold with projected geometry",
            Change::NewDimension => "the new dimension can't hold with projected geometry",
            Change::NewValue => "the new value can't hold with projected geometry",
            Change::DrivingDimension => "the driving dimension can't hold with projected geometry",
            Change::EqualSpacing => "the equal spacing can't hold with projected geometry",
            Change::Fix => "the fix can't hold with projected geometry",
            Change::Activated => "the activated constraints can't hold with projected geometry",
            Change::Move => "the move can't hold with projected geometry",
            Change::Scale => "the scale can't hold with projected geometry",
            Change::BlendCurve => "the blend curve can't hold with projected geometry",
            Change::EquationCurve => "the equation curve can't hold with projected geometry",
            Change::Airfoil => "the airfoil can't hold with projected geometry",
            Change::Tangent => "the tangent can't hold with projected geometry",
            Change::AutoConstrain => "Auto Constrain can't hold with projected geometry",
            Change::CoordinateExpressions => {
                "the coordinates written as expressions can't hold with projected geometry"
            }
            Change::Other => "the change can't hold with projected geometry",
        }
    }

    /// Blocked by fixed geometry alone (none of it projected), a person's
    /// whole message.
    fn against_fixed(self) -> &'static str {
        match self {
            Change::Fillet => "the fillet can't hold with fixed geometry",
            Change::Chamfer => "the chamfer can't hold with fixed geometry",
            Change::Trim => "the trim can't hold with fixed geometry",
            Change::Extension => "the extension can't hold with fixed geometry",
            Change::Split => "the split can't hold with fixed geometry",
            Change::Offset => "the offset can't hold with fixed geometry",
            Change::Mirror => "the mirror can't hold with fixed geometry",
            Change::Pattern => "the pattern can't hold with fixed geometry",
            Change::NewConstraint => "the new constraint can't hold with fixed geometry",
            Change::NewDimension => "the new dimension can't hold with fixed geometry",
            Change::NewValue => "the new value can't hold with fixed geometry",
            Change::DrivingDimension => "the driving dimension can't hold with fixed geometry",
            Change::EqualSpacing => "the equal spacing can't hold with fixed geometry",
            Change::Fix => "the fix can't hold with fixed geometry",
            Change::Activated => "the activated constraints can't hold with fixed geometry",
            Change::Move => "the move can't hold with fixed geometry",
            Change::Scale => "the scale can't hold with fixed geometry",
            Change::BlendCurve => "the blend curve can't hold with fixed geometry",
            Change::EquationCurve => "the equation curve can't hold with fixed geometry",
            Change::Airfoil => "the airfoil can't hold with fixed geometry",
            Change::Tangent => "the tangent can't hold with fixed geometry",
            Change::AutoConstrain => "Auto Constrain can't hold with fixed geometry",
            Change::CoordinateExpressions => {
                "the coordinates written as expressions can't hold with fixed geometry"
            }
            Change::Other => "the change can't hold with fixed geometry",
        }
    }

    /// Blocked by nothing but what it adds itself (a fillet's tangents
    /// against its radius), a person's whole message.
    fn alone(self) -> &'static str {
        match self {
            Change::Fillet => "the fillet can't hold",
            Change::Chamfer => "the chamfer can't hold",
            Change::Trim => "the trim can't hold",
            Change::Extension => "the extension can't hold",
            Change::Split => "the split can't hold",
            Change::Offset => "the offset can't hold",
            Change::Mirror => "the mirror can't hold",
            Change::Pattern => "the pattern can't hold",
            Change::NewConstraint => "the new constraint can't hold",
            Change::NewDimension => "the new dimension can't hold",
            Change::NewValue => "the new value can't hold",
            Change::DrivingDimension => "the driving dimension can't hold",
            Change::EqualSpacing => "the equal spacing can't hold",
            Change::Fix => "the fix can't hold",
            Change::Activated => "the activated constraints can't hold",
            Change::Move => "the move can't hold",
            Change::Scale => "the scale can't hold",
            Change::BlendCurve => "the blend curve can't hold",
            Change::EquationCurve => "the equation curve can't hold",
            Change::Airfoil => "the airfoil can't hold",
            Change::Tangent => "the tangent can't hold",
            Change::AutoConstrain => "Auto Constrain can't hold",
            Change::CoordinateExpressions => "the coordinates written as expressions can't hold",
            Change::Other => "the change can't hold",
        }
    }

    /// Implied in full by the others (mitcad#1774, [`implied`]), a
    /// person's whole message (mitcad#3303).
    fn implied_in_full(self) -> &'static str {
        match self {
            Change::Fillet => {
                "the fillet would over-constrain the sketch: it takes no freedom away, the others \
                 already fix all it constrains"
            }
            Change::Chamfer => {
                "the chamfer would over-constrain the sketch: it takes no freedom away, the others \
                 already fix all it constrains"
            }
            Change::Trim => {
                "the trim would over-constrain the sketch: it takes no freedom away, the others \
                 already fix all it constrains"
            }
            Change::Extension => {
                "the extension would over-constrain the sketch: it takes no freedom away, the \
                 others already fix all it constrains"
            }
            Change::Split => {
                "the split would over-constrain the sketch: it takes no freedom away, the others \
                 already fix all it constrains"
            }
            Change::Offset => {
                "the offset would over-constrain the sketch: it takes no freedom away, the others \
                 already fix all it constrains"
            }
            Change::Mirror => {
                "the mirror would over-constrain the sketch: it takes no freedom away, the others \
                 already fix all it constrains"
            }
            Change::Pattern => {
                "the pattern would over-constrain the sketch: it takes no freedom away, the others \
                 already fix all it constrains"
            }
            Change::NewConstraint => {
                "the new constraint would over-constrain the sketch: it takes no freedom away, the \
                 others already fix all it constrains"
            }
            Change::NewDimension => {
                "the new dimension would over-constrain the sketch: it takes no freedom away, the \
                 others already fix all it constrains (it can be added as a driven dimension)"
            }
            Change::NewValue => {
                "the new value would over-constrain the sketch: it takes no freedom away, the \
                 others already fix all it constrains"
            }
            Change::DrivingDimension => {
                "the driving dimension would over-constrain the sketch: it takes no freedom away, \
                 the others already fix all it constrains (it can stay a driven dimension)"
            }
            Change::EqualSpacing => {
                "the equal spacing would over-constrain the sketch: it takes no freedom away, the \
                 others already fix all it constrains"
            }
            Change::Fix => {
                "the fix would over-constrain the sketch: it takes no freedom away, the others \
                 already fix all it constrains"
            }
            Change::Activated => {
                "the activated constraints would over-constrain the sketch: they take no freedom \
                 away, the others already fix all they constrain"
            }
            Change::Move => {
                "the move would over-constrain the sketch: it takes no freedom away, the others \
                 already fix all it constrains"
            }
            Change::Scale => {
                "the scale would over-constrain the sketch: it takes no freedom away, the others \
                 already fix all it constrains"
            }
            Change::BlendCurve => {
                "the blend curve would over-constrain the sketch: it takes no freedom away, the \
                 others already fix all it constrains"
            }
            Change::EquationCurve => {
                "the equation curve would over-constrain the sketch: it takes no freedom away, the \
                 others already fix all it constrains"
            }
            Change::Airfoil => {
                "the airfoil would over-constrain the sketch: it takes no freedom away, the others \
                 already fix all it constrains"
            }
            Change::Tangent => {
                "the tangent would over-constrain the sketch: it takes no freedom away, the others \
                 already fix all it constrains"
            }
            Change::AutoConstrain => {
                "Auto Constrain would over-constrain the sketch: it takes no freedom away, the \
                 others already fix all it constrains"
            }
            Change::CoordinateExpressions => {
                "the coordinates written as expressions would over-constrain the sketch: they \
                 take no freedom away, the others already fix all they constrain"
            }
            Change::Other => {
                "the change would over-constrain the sketch: it takes no freedom away, the others \
                 already fix all it constrains"
            }
        }
    }
}

/// An edit the others imply in full (mitcad#1774,
/// `SketchEdit::require_needed`): it raises the redundant count and takes
/// no freedom away. A person reads one whole message for the change
/// (mitcad#3303), agents and the log the sentence that names it in words
/// ("the new constraint would over-constrain the sketch: …").
pub fn implied(change: Change) -> String {
    crate::said(
        change.implied_in_full(),
        format!(
            "{} would over-constrain the sketch: it takes no freedom away, the others already \
             fix all it constrains (a dimension can be added as driven)",
            change.words()
        ),
    )
}

/// The fixed entities of a conflict (mitcad#1566): projected geometry
/// when one of them is projected, else fixed geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixed {
    Projected,
    Fixed,
}

impl Fixed {
    /// In words: "projected geometry", "fixed geometry".
    pub fn words(self) -> &'static str {
        match self {
            Fixed::Projected => "projected geometry",
            Fixed::Fixed => "fixed geometry",
        }
    }
}

/// The kind of a constraint or dimension, which a person's whole message
/// names (mitcad#3148, #3159): the constraint's type, the dimension's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Coincident,
    Horizontal,
    Vertical,
    Parallel,
    Perpendicular,
    Collinear,
    Tangent,
    Curvature,
    Equal,
    Concentric,
    Midpoint,
    Symmetry,
    EqualSpacing,
    HorizontalDistance,
    VerticalDistance,
    Length,
    Angle,
    Radius,
    Diameter,
    ArcLength,
    MajorRadius,
    MinorRadius,
    Spacing,
    Distance,
}

/// The entity's noun, singular and plural: "a projected line", "projected
/// lines".
fn noun(e: Option<&Entity>) -> (String, String) {
    let Some(e) = e else {
        return ("an entity".to_owned(), "entities".to_owned());
    };
    let (one, many) = if e.axis.is_some() {
        ("axis", "axes")
    } else {
        match &e.kind {
            EntityKind::Point { .. } => ("point", "points"),
            EntityKind::Line { .. } => ("line", "lines"),
            EntityKind::Circle { .. } => ("circle", "circles"),
            EntityKind::Arc { .. } => ("arc", "arcs"),
            EntityKind::Ellipse { .. } => ("ellipse", "ellipses"),
            EntityKind::EllipticalArc { .. } => ("elliptical arc", "elliptical arcs"),
            EntityKind::Spline { .. } | EntityKind::FittedSpline { .. } => ("spline", "splines"),
            EntityKind::Conic { .. } => ("conic", "conics"),
        }
    };
    let (one, many) = if e.reference {
        (format!("projected {one}"), format!("projected {many}"))
    } else {
        (one.to_owned(), many.to_owned())
    };
    let article = if one.starts_with(|c: char| "aeiou".contains(c)) {
        "an"
    } else {
        "a"
    };
    (format!("{article} {one}"), many)
}

impl Context<'_> {
    fn entity(&self, r: Ref) -> Option<&Entity> {
        self.entities.iter().find(|e| e.id == r.uid())
    }

    /// The entities in words: "a line", "two lines", "a point and a
    /// circle", "4 points".
    fn things(&self, refs: &[Ref]) -> String {
        // A handle's tip as a spline handle (mitcad#6707).
        let nouns: Vec<(String, String)> = refs
            .iter()
            .map(|r| match r {
                Ref::Tip(_) => ("a spline handle".to_owned(), "spline handles".to_owned()),
                _ => noun(self.entity(*r)),
            })
            .collect();
        match nouns.as_slice() {
            [] => String::new(),
            [(one, _)] => one.clone(),
            [(a, many), (b, _)] if a == b => format!("two {many}"),
            [(a, _), (b, _)] => format!("{a} and {b}"),
            [(_, many), rest @ ..] if rest.iter().all(|(_, m)| m == many) => {
                format!("{} {many}", nouns.len())
            }
            _ => format!("{} entities", nouns.len()),
        }
    }

    /// A constraint in words: "the Equal between two lines", "the
    /// Horizontal on a line", "the Symmetry between two points about a
    /// line".
    fn constraint(&self, kind: &ConstraintKind) -> String {
        use ConstraintKind as K;
        let name = match kind {
            K::Coincident { .. } => "Coincident",
            K::Horizontal { .. } | K::HorizontalPoints { .. } => "Horizontal",
            K::Vertical { .. } | K::VerticalPoints { .. } => "Vertical",
            K::Parallel { .. } => "Parallel",
            K::Perpendicular { .. } => "Perpendicular",
            K::Collinear { .. } => "Collinear",
            K::Tangent { .. } => "Tangent",
            K::Smooth { .. } => "Curvature",
            K::Equal { .. } => "Equal",
            K::Concentric { .. } => "Concentric",
            K::Midpoint { .. } => "Midpoint",
            K::Symmetric { .. } => "Symmetry",
            K::EqualSpacing { .. } => "Equal Spacing",
            // On tangent handles of fit point splines (mitcad#3619).
            K::HandleHorizontal { .. } => "Horizontal",
            K::HandleVertical { .. } => "Vertical",
            K::HandleParallel { .. } => "Parallel",
            K::HandlePerpendicular { .. } => "Perpendicular",
            K::HandleEqual { .. } => "Equal",
            // On control polygon segments (mitcad#4706).
            K::SegmentHorizontal { .. } => "Horizontal",
            K::SegmentVertical { .. } => "Vertical",
            K::SegmentParallel { .. } => "Parallel",
            K::SegmentPerpendicular { .. } => "Perpendicular",
            K::SegmentEqual { .. } => "Equal",
            K::SegmentCoincident { .. } => "Coincident",
            K::SegmentMidpoint { .. } => "Midpoint",
            K::SegmentCollinear { .. } => "Collinear",
            // On tangent handles (mitcad#6707).
            K::HandleCollinear { .. } => "Collinear",
            K::HandleTangent { .. } => "Tangent",
        };
        // A handle is named as one (mitcad#3619): "the Horizontal on a
        // spline handle", "the Parallel between a spline handle and a line".
        match kind {
            // A control polygon segment as one (mitcad#4706): "the
            // Horizontal on a control polygon segment", "the Equal between
            // a control polygon segment and a line".
            K::SegmentHorizontal { .. } | K::SegmentVertical { .. } => {
                return format!("the {name} on a control polygon segment");
            }
            K::SegmentParallel { to, .. }
            | K::SegmentPerpendicular { to, .. }
            | K::SegmentEqual { to, .. }
            | K::SegmentCollinear { to, .. } => {
                return match to {
                    crate::polygon_segments::SegmentTo::Segment(_) => {
                        format!("the {name} between two control polygon segments")
                    }
                    crate::polygon_segments::SegmentTo::Curve(line) => format!(
                        "the {name} between a control polygon segment and {}",
                        noun(self.entity(Ref::Curve(*line))).0
                    ),
                };
            }
            // "the Coincident between a control polygon segment and a point"
            // (mitcad#6573).
            K::SegmentCoincident { point, .. } => {
                return format!(
                    "the {name} between a control polygon segment and {}",
                    self.things(&[*point])
                );
            }
            K::SegmentMidpoint { point, .. } => {
                return format!(
                    "the {name} between a control polygon segment and {}",
                    noun(self.entity(Ref::Point(*point))).0
                );
            }
            K::HandleHorizontal { .. } | K::HandleVertical { .. } => {
                return format!("the {name} on a spline handle");
            }
            K::HandleTangent { curve, .. } => {
                return format!(
                    "the {name} between a spline handle and {}",
                    noun(self.entity(Ref::Curve(*curve))).0
                );
            }
            K::HandleParallel { to, .. }
            | K::HandlePerpendicular { to, .. }
            | K::HandleCollinear { to, .. }
            | K::HandleEqual { b: to, .. } => {
                return match to {
                    crate::spline_handles::HandleTo::Handle(_) => {
                        format!("the {name} between two spline handles")
                    }
                    crate::spline_handles::HandleTo::Line(line) => format!(
                        "the {name} between a spline handle and {}",
                        noun(self.entity(Ref::Curve(*line))).0
                    ),
                };
            }
            _ => {}
        }
        let refs: Vec<Ref> = match kind {
            // The curves, not the point a tangent applies at.
            K::Tangent { a, b, .. } | K::Smooth { a, b, .. } => {
                if a == b {
                    vec![Ref::Curve(*a)]
                } else {
                    vec![Ref::Curve(*a), Ref::Curve(*b)]
                }
            }
            K::Symmetric { a, b, axis, .. } => {
                // A line, or a centre point (mitcad#3394).
                let about = match axis {
                    Ref::Mid(_) => format!("the midpoint of {}", noun(self.entity(*axis)).0),
                    _ => self.things(&[*axis]),
                };
                return format!(
                    "the {name} between {} about {about}",
                    self.things(&[*a, *b])
                );
            }
            K::EqualSpacing { anchors, .. } => anchors.clone(),
            other => other.operands(),
        };
        let things = self.things(&refs);
        match refs.len() {
            0 => format!("the {name}"),
            1 => format!("the {name} on {things}"),
            2 => format!("the {name} between {things}"),
            _ => format!("the {name} of {things}"),
        }
    }

    /// A dimension in words, with its value: "the 2.00 mm distance", "the
    /// 45.00° angle".
    fn dimension(&self, d: &DimensionInput<'_>) -> String {
        let what = dimension_word(d);
        match d.value {
            Some(v) if what == "angle" => format!("the {:.2}° {what}", v.to_degrees()),
            Some(v) => format!("the {v:.2} mm {what}"),
            None => format!("the {what}"),
        }
    }

    /// A pattern's or an offset's own constraints, by its bindings.
    fn owner(&self, id: ConstraintUid) -> Option<String> {
        let mut bindings = self.bindings.iter().filter(|b| b.owner == id).peekable();
        bindings.peek()?;
        // A block instance's (mitcad#2110): its distance from base to tip.
        if self
            .bindings
            .iter()
            .any(|b| b.owner == id && matches!(b.kind, BindingKind::Distance { .. }))
        {
            return Some("the block instance".to_owned());
        }
        let pattern = bindings.any(|b| {
            matches!(
                b.kind,
                BindingKind::Translated { .. }
                    | BindingKind::Rotated { .. }
                    | BindingKind::TurnedDirection { .. }
                    | BindingKind::MovedOut { .. }
                    | BindingKind::TurnedVector { .. }
                    | BindingKind::Slid { .. }
                    | BindingKind::RadiusStep { .. }
            )
        });
        Some(if pattern { "the pattern" } else { "the offset" }.to_owned())
    }

    /// A constraint, dimension, pattern or offset in words, with the order
    /// it is named in: constraints between curves first, then dimensions,
    /// then coincidences and tangencies, then patterns and offsets. None
    /// for an id the sketch does not have.
    fn phrase(&self, id: ConstraintUid) -> Option<(u8, String)> {
        if let Some(c) = self.constraints.iter().find(|c| c.id == id) {
            let incidence = matches!(
                c.kind,
                ConstraintKind::Coincident { .. }
                    | ConstraintKind::Tangent { .. }
                    | ConstraintKind::Smooth { .. }
                    | ConstraintKind::Midpoint { .. }
                    | ConstraintKind::SegmentCoincident { .. }
                    | ConstraintKind::SegmentMidpoint { .. }
                    | ConstraintKind::HandleTangent { .. }
            );
            return Some((if incidence { 2 } else { 0 }, self.constraint(&c.kind)));
        }
        if let Some(d) = self.dimensions.iter().find(|d| d.id == id) {
            return Some((1, self.dimension(d)));
        }
        self.owner(id).map(|o| (3, o))
    }

    /// The items in words, in the order they are named.
    fn phrases(&self, ids: &[ConstraintUid]) -> Vec<String> {
        let mut found: Vec<(u8, usize, String)> = ids
            .iter()
            .enumerate()
            .filter_map(|(i, id)| self.phrase(*id).map(|(rank, words)| (rank, i, words)))
            .collect();
        found.sort();
        found.into_iter().map(|(_, _, words)| words).collect()
    }

    /// The kind of a constraint or dimension of the sketch; None for an
    /// id it does not have (a pattern's or an offset's own).
    fn kind(&self, id: ConstraintUid) -> Option<Kind> {
        use ConstraintKind as K;
        if let Some(c) = self.constraints.iter().find(|c| c.id == id) {
            return Some(match &c.kind {
                K::Coincident { .. } => Kind::Coincident,
                K::Horizontal { .. } | K::HorizontalPoints { .. } => Kind::Horizontal,
                K::Vertical { .. } | K::VerticalPoints { .. } => Kind::Vertical,
                K::Parallel { .. } => Kind::Parallel,
                K::Perpendicular { .. } => Kind::Perpendicular,
                K::Collinear { .. } => Kind::Collinear,
                K::Tangent { .. } => Kind::Tangent,
                K::Smooth { .. } => Kind::Curvature,
                K::Equal { .. } => Kind::Equal,
                K::Concentric { .. } => Kind::Concentric,
                K::Midpoint { .. } => Kind::Midpoint,
                K::Symmetric { .. } => Kind::Symmetry,
                K::EqualSpacing { .. } => Kind::EqualSpacing,
                // On tangent handles (mitcad#3619).
                K::HandleHorizontal { .. } => Kind::Horizontal,
                K::HandleVertical { .. } => Kind::Vertical,
                K::HandleParallel { .. } => Kind::Parallel,
                K::HandlePerpendicular { .. } => Kind::Perpendicular,
                K::HandleEqual { .. } => Kind::Equal,
                // On control polygon segments (mitcad#4706).
                K::SegmentHorizontal { .. } => Kind::Horizontal,
                K::SegmentVertical { .. } => Kind::Vertical,
                K::SegmentParallel { .. } => Kind::Parallel,
                K::SegmentPerpendicular { .. } => Kind::Perpendicular,
                K::SegmentEqual { .. } => Kind::Equal,
                K::SegmentCoincident { .. } => Kind::Coincident,
                K::SegmentMidpoint { .. } => Kind::Midpoint,
                K::SegmentCollinear { .. } => Kind::Collinear,
                // On tangent handles (mitcad#6707).
                K::HandleCollinear { .. } => Kind::Collinear,
                K::HandleTangent { .. } => Kind::Tangent,
            });
        }
        let d = self.dimensions.iter().find(|d| d.id == id)?;
        Some(match dimension_word(d) {
            "horizontal distance" => Kind::HorizontalDistance,
            "vertical distance" => Kind::VerticalDistance,
            "length" | "handle length" | "segment length" => Kind::Length,
            "angle" => Kind::Angle,
            "radius" => Kind::Radius,
            "diameter" => Kind::Diameter,
            "arc length" => Kind::ArcLength,
            "major radius" => Kind::MajorRadius,
            "minor radius" => Kind::MinorRadius,
            "spacing" => Kind::Spacing,
            _ => Kind::Distance,
        })
    }
}

/// A dimension's kind in a word or two: "distance", "arc length".
fn dimension_word(d: &DimensionInput<'_>) -> &'static str {
    match d.kind.type_name() {
        "horizontal_distance" => "horizontal distance",
        "vertical_distance" => "vertical distance",
        "length" => "length",
        // An arc's sweep is an angle too (mitcad#3389).
        "angle" | "arc_angle" => "angle",
        // A tangent handle's (mitcad#3619).
        "handle_length" => "handle length",
        "handle_angle" => "angle",
        // A control polygon segment's (mitcad#4706).
        "segment_length" => "segment length",
        "segment_angle" => "angle",
        "radius" => "radius",
        "diameter" | "linear_diameter" => "diameter",
        "arc_length" => "arc length",
        "major_radius" => "major radius",
        "minor_radius" => "minor radius",
        "spacing" => "spacing",
        _ => "distance",
    }
}

/// The phrases joined, the first [`NAMED`] of them and the count of the
/// rest: "a, b, c and 4 more".
fn listed(phrases: &[String]) -> String {
    let mut parts: Vec<String> = phrases.iter().take(NAMED).cloned().collect();
    if phrases.len() > NAMED {
        parts.push(format!("{} more", phrases.len() - NAMED));
    }
    match parts.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The constraints, dimensions, patterns and offsets of a conflict, each
/// once, in its order.
pub fn user_items(items: &[SolverItem]) -> Vec<ConstraintUid> {
    let mut seen = BTreeSet::new();
    items
        .iter()
        .filter_map(|item| match item {
            SolverItem::Constraint(id) if seen.insert(*id) => Some(*id),
            _ => None,
        })
        .collect()
}

/// The fixed entities of a conflict: [`Fixed::Projected`] when one of them
/// is projected, else [`Fixed::Fixed`]; None without any.
pub fn fixed(ctx: &Context<'_>, items: &[SolverItem]) -> Option<Fixed> {
    let fixed: Vec<Option<&Entity>> = items
        .iter()
        .filter_map(|item| match item {
            SolverItem::Fixed(r) => Some(ctx.entity(*r)),
            SolverItem::Constraint(_) => None,
        })
        .collect();
    if fixed.is_empty() {
        None
    } else if fixed.iter().any(|e| e.is_some_and(|e| e.reference)) {
        Some(Fixed::Projected)
    } else {
        Some(Fixed::Fixed)
    }
}

/// A sketch whose constraints contradict each other (mitcad#1566): for a
/// person one whole message for the number of its constraints, dimensions,
/// patterns and offsets and the fixed geometry they cannot hold with
/// (mitcad#3159: "conflicting constraints: 3 constraints and dimensions
/// can't all hold with projected geometry"; the solve's `conflicts` paint
/// them), for agents each of them in words (the first few named, the rest
/// counted) as the detail.
pub fn sentence(ctx: &Context<'_>, items: &[SolverItem]) -> String {
    let phrases = ctx.phrases(&user_items(items));
    let fixed = fixed(ctx, items);
    let list = listed(&phrases);
    let verb = if phrases.len() == 1 {
        "can't hold"
    } else {
        "can't all hold"
    };
    let detail = match (phrases.is_empty(), fixed) {
        (true, Some(fixed)) => format!(
            "conflicting constraints: the {} contradicts itself",
            fixed.words()
        ),
        (true, None) => "conflicting constraints".to_owned(),
        (false, Some(fixed)) => {
            format!(
                "conflicting constraints: {list} {verb} with {}",
                fixed.words()
            )
        }
        (false, None) => format!("conflicting constraints: {list} {verb}"),
    };
    crate::said(failed(phrases.len(), fixed), detail)
}

/// [`sentence`] as a person reads it: one whole message for none, one and
/// several items (the count a plural template's) and the fixed geometry.
fn failed(n: usize, fixed: Option<Fixed>) -> String {
    let plural_count = n;
    match (n, fixed) {
        (0, Some(Fixed::Projected)) => {
            "conflicting constraints: the projected geometry contradicts itself".to_owned()
        }
        (0, Some(Fixed::Fixed)) => {
            "conflicting constraints: the fixed geometry contradicts itself".to_owned()
        }
        (0, None) => "conflicting constraints".to_owned(),
        (1, Some(Fixed::Projected)) => {
            "conflicting constraints: a constraint or dimension can't hold with projected geometry"
                .to_owned()
        }
        (1, Some(Fixed::Fixed)) => {
            "conflicting constraints: a constraint or dimension can't hold with fixed geometry"
                .to_owned()
        }
        (1, None) => "conflicting constraints: a constraint or dimension can't hold".to_owned(),
        (_, Some(Fixed::Projected)) => format!(
            "conflicting constraints: {plural_count} constraints and dimensions can't all hold \
             with projected geometry"
        ),
        (_, Some(Fixed::Fixed)) => format!(
            "conflicting constraints: {plural_count} constraints and dimensions can't all hold \
             with fixed geometry"
        ),
        (_, None) => format!(
            "conflicting constraints: {plural_count} constraints and dimensions can't all hold"
        ),
    }
}

/// A redundant constraint or dimension in words (mitcad#1774): what follows
/// from what, "the Coincident between a point and a projected point follows
/// from the Tangent between a line and an arc, the 15.95 mm distance and 2
/// more". `set` is the dependent set it is in (itself included); the same
/// phrase twice is named once. None for an id the sketch does not have.
pub fn follows(ctx: &Context<'_>, item: ConstraintUid, set: &[SolverItem]) -> Option<String> {
    let (_, what) = ctx.phrase(item)?;
    let others: Vec<ConstraintUid> = user_items(set).into_iter().filter(|k| *k != item).collect();
    let mut phrases: Vec<String> = Vec::new();
    for phrase in ctx.phrases(&others) {
        if !phrases.contains(&phrase) {
            phrases.push(phrase);
        }
    }
    if let Some(fixed) = fixed(ctx, set) {
        phrases.push(format!("the {}", fixed.words()));
    }
    Some(if phrases.is_empty() {
        format!("{what} follows from the others")
    } else {
        format!("{what} follows from {}", listed(&phrases))
    })
}

/// A redundant constraint or dimension as a person reads it (mitcad#3148):
/// one whole message for each kind of constraint and dimension, so that
/// it is translated as one ("Redundant: the Coincident follows from the
/// others"); the entities it is on say which one (the caller paints them),
/// and [`follows`] says from what, for agents. None for an id the sketch
/// does not have (a pattern's or an offset's own).
pub fn redundant(ctx: &Context<'_>, item: ConstraintUid) -> Option<&'static str> {
    Some(match ctx.kind(item)? {
        Kind::Coincident => "Redundant: the Coincident follows from the others",
        Kind::Horizontal => "Redundant: the Horizontal follows from the others",
        Kind::Vertical => "Redundant: the Vertical follows from the others",
        Kind::Parallel => "Redundant: the Parallel follows from the others",
        Kind::Perpendicular => "Redundant: the Perpendicular follows from the others",
        Kind::Collinear => "Redundant: the Collinear follows from the others",
        Kind::Tangent => "Redundant: the Tangent follows from the others",
        Kind::Curvature => "Redundant: the Curvature follows from the others",
        Kind::Equal => "Redundant: the Equal follows from the others",
        Kind::Concentric => "Redundant: the Concentric follows from the others",
        Kind::Midpoint => "Redundant: the Midpoint follows from the others",
        Kind::Symmetry => "Redundant: the Symmetry follows from the others",
        Kind::EqualSpacing => "Redundant: the Equal Spacing follows from the others",
        Kind::HorizontalDistance => "Redundant: the horizontal distance follows from the others",
        Kind::VerticalDistance => "Redundant: the vertical distance follows from the others",
        Kind::Length => "Redundant: the length follows from the others",
        Kind::Angle => "Redundant: the angle follows from the others",
        Kind::Radius => "Redundant: the radius follows from the others",
        Kind::Diameter => "Redundant: the diameter follows from the others",
        Kind::ArcLength => "Redundant: the arc length follows from the others",
        Kind::MajorRadius => "Redundant: the major radius follows from the others",
        Kind::MinorRadius => "Redundant: the minor radius follows from the others",
        Kind::Spacing => "Redundant: the spacing follows from the others",
        Kind::Distance => "Redundant: the distance follows from the others",
    })
}

/// A redundant constraint or dimension that still takes `taken` degrees of
/// freedom away (mitcad#1992, `SketchDef::freedom_taken`). Information, not
/// a warning: it changed the sketch. A person reads one whole message for
/// its kind and for one or several degrees of freedom (mitcad#3159: "the
/// Symmetry partly repeats the others; it still removes one degree of
/// freedom"; the notice's target paints it), agents the detail in words
/// ("the Symmetry between two points about an axis partly repeats the
/// others; …"). None for an id the sketch does not have (a pattern's or an
/// offset's own).
pub fn partly(ctx: &Context<'_>, item: ConstraintUid, taken: usize) -> Option<String> {
    let kind = ctx.kind(item)?;
    let (_, what) = ctx.phrase(item)?;
    let detail = if taken == 1 {
        format!("{what} partly repeats the others; it still removes one degree of freedom")
    } else {
        format!("{what} partly repeats the others; it still removes {taken} degrees of freedom")
    };
    let said = if taken == 1 {
        partly_one(kind).to_owned()
    } else {
        partly_several(kind, taken)
    };
    Some(crate::said(said, detail))
}

/// [`partly`] as a person reads it, one degree of freedom taken away.
fn partly_one(kind: Kind) -> &'static str {
    match kind {
        Kind::Coincident => {
            "the Coincident partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Horizontal => {
            "the Horizontal partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Vertical => {
            "the Vertical partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Parallel => {
            "the Parallel partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Perpendicular => {
            "the Perpendicular partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Collinear => {
            "the Collinear partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Tangent => {
            "the Tangent partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Curvature => {
            "the Curvature partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Equal => {
            "the Equal partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Concentric => {
            "the Concentric partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Midpoint => {
            "the Midpoint partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Symmetry => {
            "the Symmetry partly repeats the others; it still removes one degree of freedom"
        }
        Kind::EqualSpacing => {
            "the Equal Spacing partly repeats the others; it still removes one degree of freedom"
        }
        Kind::HorizontalDistance => {
            "the horizontal distance partly repeats the others; it still removes one degree of \
             freedom"
        }
        Kind::VerticalDistance => {
            "the vertical distance partly repeats the others; it still removes one degree of \
             freedom"
        }
        Kind::Length => {
            "the length partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Angle => {
            "the angle partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Radius => {
            "the radius partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Diameter => {
            "the diameter partly repeats the others; it still removes one degree of freedom"
        }
        Kind::ArcLength => {
            "the arc length partly repeats the others; it still removes one degree of freedom"
        }
        Kind::MajorRadius => {
            "the major radius partly repeats the others; it still removes one degree of freedom"
        }
        Kind::MinorRadius => {
            "the minor radius partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Spacing => {
            "the spacing partly repeats the others; it still removes one degree of freedom"
        }
        Kind::Distance => {
            "the distance partly repeats the others; it still removes one degree of freedom"
        }
    }
}

/// [`partly`] as a person reads it, several degrees of freedom taken away
/// (the count a plural template's).
fn partly_several(kind: Kind, taken: usize) -> String {
    let plural_count = taken;
    match kind {
        Kind::Coincident => format!(
            "the Coincident partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Horizontal => format!(
            "the Horizontal partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Vertical => format!(
            "the Vertical partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Parallel => format!(
            "the Parallel partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Perpendicular => format!(
            "the Perpendicular partly repeats the others; it still removes {plural_count} degrees \
             of freedom"
        ),
        Kind::Collinear => format!(
            "the Collinear partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Tangent => format!(
            "the Tangent partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Curvature => format!(
            "the Curvature partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Equal => format!(
            "the Equal partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Concentric => format!(
            "the Concentric partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Midpoint => format!(
            "the Midpoint partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Symmetry => format!(
            "the Symmetry partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::EqualSpacing => format!(
            "the Equal Spacing partly repeats the others; it still removes {plural_count} degrees \
             of freedom"
        ),
        Kind::HorizontalDistance => format!(
            "the horizontal distance partly repeats the others; it still removes {plural_count} \
             degrees of freedom"
        ),
        Kind::VerticalDistance => format!(
            "the vertical distance partly repeats the others; it still removes {plural_count} \
             degrees of freedom"
        ),
        Kind::Length => format!(
            "the length partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Angle => format!(
            "the angle partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Radius => format!(
            "the radius partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Diameter => format!(
            "the diameter partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::ArcLength => format!(
            "the arc length partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::MajorRadius => format!(
            "the major radius partly repeats the others; it still removes {plural_count} degrees \
             of freedom"
        ),
        Kind::MinorRadius => format!(
            "the minor radius partly repeats the others; it still removes {plural_count} degrees \
             of freedom"
        ),
        Kind::Spacing => format!(
            "the spacing partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
        Kind::Distance => format!(
            "the distance partly repeats the others; it still removes {plural_count} degrees of \
             freedom"
        ),
    }
}

/// An edit refused for a conflict (mitcad#1566). A person reads one whole
/// message for `change` and the case (mitcad#3159): blocked by the
/// sketch's own constraints and dimensions, counted after a colon ("the
/// fillet can't hold with other constraints of the sketch (in conflict:
/// 1)"; the application paints them), or without any by the fixed geometry
/// it cannot hold with ("the new dimension can't hold with fixed
/// geometry"). Agents read in the detail the constraints and dimensions
/// that block it in words, the first few named and the rest counted ("the
/// Equal between two lines can't hold with the fillet").
pub fn blocked(
    ctx: &Context<'_>,
    blockers: &[ConstraintUid],
    change: Change,
    fixed: Option<Fixed>,
) -> String {
    let phrases = ctx.phrases(blockers);
    if phrases.is_empty() {
        let (said, detail) = match fixed {
            Some(fixed) => (
                match fixed {
                    Fixed::Projected => change.against_projected(),
                    Fixed::Fixed => change.against_fixed(),
                },
                format!("{} can't hold with {}", change.words(), fixed.words()),
            ),
            None => (change.alone(), format!("{} can't hold", change.words())),
        };
        return crate::said(said, detail);
    }
    crate::said(
        change.against_items(phrases.len()),
        format!("{} can't hold with {}", listed(&phrases), change.words()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::EntityUid;
    use mitcad_model_base::notice::FeatureError;

    fn line(id: u32, start: u32, end: u32) -> Entity {
        Entity::new(
            EntityUid(id),
            EntityKind::Line {
                start: EntityUid(start),
                end: EntityUid(end),
                centerline: false,
            },
        )
    }

    /// A solve that fails tells the conflict in words; its ids are the
    /// status' `conflicts`.
    #[test]
    fn a_failed_solve_says_what_cannot_hold_without_ids() {
        let mut a = Entity::point(EntityUid(1), [0.0, 0.0]);
        let mut b = Entity::point(EntityUid(2), [10.0, 0.0]);
        a.fixed = true;
        b.fixed = true;
        let entities = vec![a, b, line(3, 1, 2)];
        let constraints = vec![Constraint::new(
            ConstraintUid(1),
            ConstraintKind::Vertical { line: EntityUid(3) },
        )];
        let error = crate::solve::solve(&entities, &constraints, &[])
            .expect_err("a vertical line between two fixed points side by side");
        // A person reads one whole message (mitcad#3159), agents which one.
        let said = FeatureError::from_text(&error.message);
        assert_eq!(
            said.message,
            "conflicting constraints: a constraint or dimension can't hold with fixed geometry"
        );
        assert_eq!(
            said.agent_text(),
            "conflicting constraints: the Vertical on a line can't hold with fixed geometry"
        );
        let items: Vec<SolverItem> = error.status.conflicts.concat();
        assert!(
            items.contains(&SolverItem::Constraint(ConstraintUid(1))),
            "{items:?}"
        );
    }

    #[test]
    fn a_trailer_is_split_off_its_message() {
        let text = format!(
            "the Equal between two lines can't hold with the fillet{}",
            trailer(&[ConstraintUid(5), ConstraintUid(7)])
        );
        let (message, ids) = split(&text);
        assert_eq!(
            message,
            "the Equal between two lines can't hold with the fillet"
        );
        assert_eq!(ids, Some(vec!["k5".to_owned(), "k7".to_owned()]));
        assert_eq!(
            split(&format!("x{}", trailer(&[]))),
            ("x", Some(Vec::new()))
        );
        assert_eq!(split("no conflict"), ("no conflict", None));
    }

    #[test]
    fn constraints_and_dimensions_are_named_by_what_the_user_sees() {
        let mut projected = line(9, 7, 8);
        projected.reference = true;
        projected.fixed = true;
        let entities = vec![
            Entity::point(EntityUid(1), [0.0, 0.0]),
            Entity::point(EntityUid(2), [10.0, 0.0]),
            line(3, 1, 2),
            Entity::point(EntityUid(4), [0.0, 5.0]),
            Entity::point(EntityUid(5), [10.0, 5.0]),
            line(6, 4, 5),
            Entity::point(EntityUid(7), [0.0, -5.0]),
            Entity::point(EntityUid(8), [10.0, -5.0]),
            projected,
        ];
        let constraints = vec![
            Constraint::new(
                ConstraintUid(1),
                ConstraintKind::Equal {
                    a: EntityUid(3),
                    b: EntityUid(6),
                },
            ),
            Constraint::new(
                ConstraintUid(2),
                ConstraintKind::Horizontal { line: EntityUid(3) },
            ),
        ];
        let kind = super::super::DimensionKind::LineDistance {
            a: EntityUid(6),
            b: EntityUid(9),
        };
        let dimensions = [DimensionInput {
            id: ConstraintUid(3),
            kind: &kind,
            value: Some(2.0),
        }];
        let ctx = Context {
            entities: &entities,
            constraints: &constraints,
            dimensions: &dimensions,
            bindings: &[],
        };
        let items = [
            SolverItem::Fixed(Ref::Curve(EntityUid(9))),
            SolverItem::Constraint(ConstraintUid(3)),
            SolverItem::Constraint(ConstraintUid(1)),
            SolverItem::Constraint(ConstraintUid(2)),
        ];
        let text = FeatureError::from_text(&sentence(&ctx, &items));
        assert_eq!(
            text.agent_text(),
            "conflicting constraints: the Equal between two lines, the Horizontal on a line \
             and the 2.00 mm distance can't all hold with projected geometry"
        );
        // A person's whole message counts them (mitcad#3159).
        assert_eq!(
            text.message,
            "conflicting constraints: 3 constraints and dimensions can't all hold with projected \
             geometry"
        );
        assert_eq!(fixed(&ctx, &items), Some(Fixed::Projected));
        let refused = FeatureError::from_text(&blocked(
            &ctx,
            &[ConstraintUid(1)],
            Change::Fillet,
            fixed(&ctx, &items),
        ));
        assert_eq!(
            refused.agent_text(),
            "the Equal between two lines can't hold with the fillet"
        );
        assert_eq!(
            refused.message,
            "the fillet can't hold with other constraints of the sketch (in conflict: 1)"
        );
        // Without the sketch's own: the message alone, no detail.
        assert_eq!(
            blocked(&ctx, &[], Change::NewDimension, Some(Fixed::Projected)),
            "the new dimension can't hold with projected geometry"
        );
        assert_eq!(
            blocked(&ctx, &[], Change::Fillet, None),
            "the fillet can't hold"
        );
    }

    /// The three messages a person reads take no English word as a value
    /// (mitcad#3159): a whole message for each kind of change, of
    /// constraint and dimension, and the counts as numbers; what they are
    /// about only in the agents' detail.
    #[test]
    fn a_person_reads_whole_messages_without_words_put_in() {
        let entities = vec![
            Entity::point(EntityUid(1), [0.0, 0.0]),
            Entity::point(EntityUid(2), [10.0, 0.0]),
            line(3, 1, 2),
            Entity::point(EntityUid(4), [0.0, 5.0]),
            Entity::point(EntityUid(5), [10.0, 5.0]),
            line(6, 4, 5),
        ];
        let constraints = vec![
            Constraint::new(
                ConstraintUid(1),
                ConstraintKind::Symmetric {
                    a: Ref::Point(EntityUid(1)),
                    b: Ref::Point(EntityUid(2)),
                    axis: Ref::Curve(EntityUid(6)),
                    radii: true,
                    centres: true,
                },
            ),
            Constraint::new(
                ConstraintUid(2),
                ConstraintKind::Horizontal { line: EntityUid(3) },
            ),
            // About a centre point (mitcad#3394).
            Constraint::new(
                ConstraintUid(4),
                ConstraintKind::Symmetric {
                    a: Ref::Point(EntityUid(2)),
                    b: Ref::Point(EntityUid(5)),
                    axis: Ref::Point(EntityUid(1)),
                    radii: true,
                    centres: true,
                },
            ),
        ];
        let kind = super::super::DimensionKind::Radius {
            curve: EntityUid(6),
        };
        let dimensions = [DimensionInput {
            id: ConstraintUid(3),
            kind: &kind,
            value: Some(4.0),
        }];
        let ctx = Context {
            entities: &entities,
            constraints: &constraints,
            dimensions: &dimensions,
            bindings: &[],
        };
        // A partly redundant item: one message for its kind, for one and
        // for several degrees of freedom.
        let one = FeatureError::from_text(&partly(&ctx, ConstraintUid(1), 1).unwrap());
        assert_eq!(
            one.message,
            "the Symmetry partly repeats the others; it still removes one degree of freedom"
        );
        assert_eq!(
            one.agent_text(),
            "the Symmetry between two points about a line partly repeats the others; it still \
             removes one degree of freedom"
        );
        let centre = FeatureError::from_text(&partly(&ctx, ConstraintUid(4), 1).unwrap());
        assert_eq!(
            centre.message,
            "the Symmetry partly repeats the others; it still removes one degree of freedom"
        );
        assert_eq!(
            centre.agent_text(),
            "the Symmetry between two points about a point partly repeats the others; it still \
             removes one degree of freedom"
        );
        let two = FeatureError::from_text(&partly(&ctx, ConstraintUid(3), 2).unwrap());
        assert_eq!(
            two.message,
            "the radius partly repeats the others; it still removes 2 degrees of freedom"
        );
        assert!(partly(&ctx, ConstraintUid(9), 1).is_none());
        // A failed solve of one or several items, or of fixed geometry
        // alone.
        let failed = |items: &[SolverItem]| FeatureError::from_text(&sentence(&ctx, items));
        assert_eq!(
            failed(&[SolverItem::Constraint(ConstraintUid(2))]).message,
            "conflicting constraints: a constraint or dimension can't hold"
        );
        let both = failed(&[
            SolverItem::Constraint(ConstraintUid(2)),
            SolverItem::Constraint(ConstraintUid(3)),
        ]);
        assert_eq!(
            both.message,
            "conflicting constraints: 2 constraints and dimensions can't all hold"
        );
        assert_eq!(
            both.agent_text(),
            "conflicting constraints: the Horizontal on a line and the 4.00 mm radius can't all \
             hold"
        );
        assert_eq!(
            failed(&[SolverItem::Fixed(Ref::Point(EntityUid(1)))]).message,
            "conflicting constraints: the fixed geometry contradicts itself"
        );
        // A blocked edit: the change's own whole message, the count after a
        // colon.
        let refused = FeatureError::from_text(&blocked(
            &ctx,
            &[ConstraintUid(2), ConstraintUid(3)],
            Change::Activated,
            None,
        ));
        assert_eq!(
            refused.message,
            "the activated constraints can't hold with other constraints of the sketch (in \
             conflict: 2)"
        );
        assert_eq!(
            refused.agent_text(),
            "the Horizontal on a line and the 4.00 mm radius can't hold with the activated \
             constraints"
        );
        assert_eq!(
            blocked(&ctx, &[], Change::AutoConstrain, Some(Fixed::Fixed)),
            "Auto Constrain can't hold with fixed geometry"
        );
        // With its trailer, the application's split: the message, then the
        // ids.
        let text = format!(
            "{}{}",
            blocked(&ctx, &[ConstraintUid(2)], Change::Move, None),
            trailer(&[ConstraintUid(2)])
        );
        let (message, ids) = split(&text);
        assert_eq!(
            FeatureError::from_text(message).message,
            "the move can't hold with other constraints of the sketch (in conflict: 1)"
        );
        assert_eq!(ids, Some(vec!["k2".to_owned()]));
    }

    /// An edit the others imply in full (mitcad#3303): a person reads one
    /// whole message for the change, without its words put in as a value;
    /// agents the sentence that names the change.
    #[test]
    fn an_implied_edit_is_one_whole_message_for_its_change() {
        let refused = FeatureError::from_text(&implied(Change::NewConstraint));
        assert_eq!(
            refused.message,
            "the new constraint would over-constrain the sketch: it takes no freedom away, the \
             others already fix all it constrains"
        );
        assert_eq!(
            refused.agent_text(),
            "the new constraint would over-constrain the sketch: it takes no freedom away, the \
             others already fix all it constrains (a dimension can be added as driven)"
        );
        assert_eq!(
            FeatureError::from_text(&implied(Change::NewDimension)).message,
            "the new dimension would over-constrain the sketch: it takes no freedom away, the \
             others already fix all it constrains (it can be added as a driven dimension)"
        );
        assert_eq!(
            FeatureError::from_text(&implied(Change::CoordinateExpressions)).message,
            "the coordinates written as expressions would over-constrain the sketch: they take \
             no freedom away, the others already fix all they constrain"
        );
        // Each change its own message, none the generic one but the
        // generic change's.
        let all = [
            Change::Fillet,
            Change::Chamfer,
            Change::Trim,
            Change::Extension,
            Change::Split,
            Change::Offset,
            Change::Mirror,
            Change::Pattern,
            Change::NewConstraint,
            Change::NewDimension,
            Change::NewValue,
            Change::DrivingDimension,
            Change::EqualSpacing,
            Change::Fix,
            Change::Activated,
            Change::Move,
            Change::Scale,
            Change::BlendCurve,
            Change::EquationCurve,
            Change::Airfoil,
            Change::Tangent,
            Change::AutoConstrain,
            Change::CoordinateExpressions,
            Change::Other,
        ];
        let messages: BTreeSet<&str> = all.iter().map(|c| c.implied_in_full()).collect();
        assert_eq!(messages.len(), all.len());
        for change in all {
            assert!(
                change.implied_in_full().starts_with(change.words()),
                "{change:?}"
            );
        }
    }
}
