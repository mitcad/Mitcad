// SPDX-License-Identifier: MIT
#pragma once

// Snapping of the cursor in sketch mode: to points (line
// ends, centres, the origin), midpoints, quadrants, intersections, onto
// curves and optionally to a grid; with a tool's switch on, also to body
// vertices and the midpoints of body edges in the sketch plane (mitcad#258),
// which the sketch's own geometry wins ties against; onto the sketch's x
// and y axes (mitcad#948); onto the extensions of the lines the pointer
// rested on and where they meet (mitcad#2035); to the centres of circular
// body edges and onto where the sketch plane cuts the bodies (mitcad#2324);
// level or plumb with the points the pointer rested on (mitcad#4282);
// onto the control polygon segments of Control Point Splines and to their
// middles, as onto lines (mitcad#6573).
// Tolerances are in screen
// pixels, so snapping feels the same at any zoom.

#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <QJsonObject>

#include <QPointF>
#include <QSet>
#include <QString>
#include <QStringList>

#include "BodyGeometry.hpp"
#include "SketchModel.hpp"

namespace mitcad::sketch {

struct Snap {
  // BodyVertex, BodyMidpoint: a body vertex or the middle of a body edge in
  // the sketch plane (`bodyItem`), projected only when a point is placed
  // there (mitcad#258). BodyOnEdge: any point along a body edge in the
  // plane, likewise (mitcad#1967). BodyEdgeCenter: the centre of a body's
  // circular or arc edge, in the plane or projected onto it (mitcad#2324).
  // BodySection, BodySectionVertex, BodySectionCenter: a point on a curve
  // where the sketch plane cuts a body, an end of one, the centre of a
  // circle or arc of it (mitcad#2324; `bodyItem` the section curve, with
  // its face as source), projected as the face's section when a point is
  // placed there. Aligned: level or plumb with an acquired point, or both
  // (mitcad#4282; `level`, `plumb`). Placed: an exact place worked out from
  // other points (mitcad#8194: From, Mid Between 2 Points), which nothing
  // holds and no inference moves.
  enum class Kind {
    None,
    Grid,
    Point,
    Center,
    Origin,
    Midpoint,
    Quadrant,
    Intersection,
    OnCurve,
    BodyVertex,
    BodyMidpoint,
    BodyOnEdge,
    BodyEdgeCenter,
    BodySection,
    BodySectionVertex,
    BodySectionCenter,
    Aligned,
    Placed,
  };

  Kind kind = Kind::None;
  V2 at;          // the snapped position
  QString point;  // Point, Center: the point (Origin: the origin's point, if any)
  QString curve;  // Center: its circle; Midpoint, Quadrant, OnCurve, Intersection: the curve
  QString curve2; // Intersection: the other curve
  // Midpoint, OnCurve: `curve` is a control polygon segment of a Control
  // Point Spline (`c7:p3-p4`, mitcad#6573), no curve of the sketch: a point
  // placed there is held on the segment or at its middle (segmentHold).
  bool segment = false;
  // OnCurve onto the sketch's x or y axis (mitcad#948): "x" or "y"; `curve`
  // is the line the model made for it, or its pick id (axisPick()) while
  // the sketch lacks it, which the action that places a point there makes
  // (SketchOp::constrain).
  QString axis;
  QPointF screen; // where the cursor was
  BodyItem bodyItem; // the body snaps: the vertex, the edge or the section curve
  // On an acquired line's extension, beyond its ends (mitcad#2035):
  // OnCurve onto the endless line of `curve` (a line); Intersection where
  // the endless line of `curve` (`extended`) meets that of `curve2`
  // (`extended2`) or crosses `curve2` itself. When only one of them is
  // extended, it is `curve`.
  bool extended = false;
  bool extended2 = false;
  // Point, Center: the point is projected geometry (mitcad#3182, GitHub
  // mitcad/Mitcad#1103). A new curve does not share it: it gets a point of
  // its own held on it by a Coincident, as at a body vertex, so deleting
  // the projected point leaves the curve.
  bool projected = false;
  // Level or plumb with a point acquired by resting the pointer on it
  // (mitcad#4282): `level` the point the snapped position is level with (on
  // its horizontal guide), `plumb` the one it is plumb with (on its
  // vertical guide); both where one's guide crosses the other's. Kind
  // Aligned when that is all; OnCurve where a guide crosses a curve near
  // the cursor (`curve`). originPick() for an acquired origin the sketch
  // has no point for; the midpoint id (SketchModel::midpointId, `c4:mid`)
  // for an acquired midpoint of a line or an arc (mitcad#5755), which the
  // Horizontal and Vertical of two points take as their point. trackPick()
  // for a Temporary Track Point at no point of the sketch (mitcad#8194),
  // which lies at `trackAt` and holds nothing.
  QString level;
  QString plumb;
  V2 trackAt;
  // The keys held at a press a tool gets (mitcad#2090: Shift at the click
  // that adds a constraint replaces what blocks it); none otherwise.
  Qt::KeyboardModifiers modifiers = Qt::NoModifier;
  // Grid: the pointer's own place in the sketch before it was rounded to
  // the grid (mitcad#5638), where the drawing tools test the directions
  // they infer. Onto a sketch axis: the place on it before that rounding.
  V2 unrounded;

  // On existing geometry (a new point there gets a constraint).
  bool onGeometry() const { return kind != Kind::None && kind != Kind::Grid; }
  // Onto a curve, a body edge or a section curve anywhere along it, not at
  // a point of it.
  bool alongCurve() const {
    return kind == Kind::OnCurve || kind == Kind::BodyOnEdge || kind == Kind::BodySection;
  }
  // Onto a body vertex or edge, or where the plane cuts a body (projected
  // when a point is placed there).
  bool onBody() const {
    return kind == Kind::BodyVertex || kind == Kind::BodyMidpoint || kind == Kind::BodyOnEdge ||
           kind == Kind::BodyEdgeCenter || onSection();
  }
  // Where the sketch plane cuts a body (mitcad#2324).
  bool onSection() const {
    return kind == Kind::BodySection || kind == Kind::BodySectionVertex || kind == Kind::BodySectionCenter;
  }
  // At an existing point, which a new curve can share.
  bool atPoint() const { return kind == Kind::Point || kind == Kind::Center; }
  // At an existing point a new curve takes as its own: not a projected one
  // (mitcad#3182).
  bool sharesPoint() const { return atPoint() && !projected; }
  // On a line's extension, or where one meets another curve (mitcad#2035).
  bool onExtension() const { return extended || extended2; }
  // On an acquired point's horizontal or vertical guide (mitcad#4282).
  bool aligned() const { return !level.isEmpty() || !plumb.isEmpty(); }
  // The pointer's own place in the sketch (mitcad#5638): before the grid's
  // rounding, the snapped place otherwise.
  V2 pointerAt() const { return kind == Kind::Grid ? unrounded : at; }
  QString describe() const;
};

struct SnapSettings {
  const SketchModel* model = nullptr;
  std::function<QPointF(const V2&)> toScreen;
  bool grid = true;
  double gridStep = 1.0; // mm
  // Points and curves left out, and with them the control polygon segments
  // (mitcad#6573) of a spline or at a control point among them; a single
  // segment by its id in `skipCurves`.
  QSet<QString> skipPoints;
  QSet<QString> skipCurves;
  // Body vertices, edge midpoints and edges to snap to (mitcad#258,
  // mitcad#1967): a tool's switch (SketchTool::bodySnaps), on for every
  // drawing tool; none when null. Of the items out of the plane
  // (mitcad#866) only the centres of circles and arcs (BodyEdgeCenter,
  // mitcad#2324).
  const BodyGeometry* body = nullptr;
  // The curves where the sketch plane cuts the visible bodies (mitcad#2324),
  // with `body`: points on them, their ends and the centres of circles and
  // arcs, with the body snaps' ranks and tolerances; the sketch's own
  // geometry and the body's edges and vertices win ties. None when null.
  const BodyGeometry* section = nullptr;
  // The sketch's x and y axes as lines across the view to snap onto
  // (mitcad#948), with the curves' tolerance; the sketch's own geometry and
  // the origin win ties. On for every tool that snaps.
  bool axes = false;
  // The lines acquired by resting the pointer on them (mitcad#2035), at
  // most two (the first two that are lines of the model are taken): their
  // endless lines beyond their ends as curves to snap onto, with the
  // curves' tolerance; where two of them meet, and where one crosses
  // another curve near the cursor, as intersections. The sketch's own
  // points, curves, midpoints and intersections win ties. Only with
  // `extensions` on (the palette's Snap to line extensions; off while
  // Shift or Alt is held).
  QStringList acquired;
  bool extensions = false;
  // The points acquired by resting the pointer on them (mitcad#4282), at
  // most two (the first two that are points of the model, originPick()
  // for the origin, or the midpoint ids of lines and arcs of the model,
  // mitcad#5755, at the curve's middle as it is now; a midpoint of a curve
  // in `skipCurves` is left out, as a point in `skipPoints`): each one's
  // horizontal and vertical line through it as
  // guides to snap onto, with the curves' tolerance; where one's
  // horizontal guide crosses the other's vertical one, and where a guide
  // crosses a curve near the cursor, with the special points' tolerance.
  // The sketch's own points, curves, midpoints and intersections, the
  // line extensions and the axes win ties. Along a guide the point keeps
  // to the grid while grid snapping is on, as along an axis. Only with
  // `alignment` on (the palette's Snap to point alignment; off while
  // Shift or Alt is held).
  QStringList alignPoints;
  bool alignment = false;
  // The object snaps that do not run, by their names in the Object snap menu
  // (SnapChoices.hpp, mitcad#8194): left out before the ranking, so the next
  // target near the cursor can win. The grid and the alignment guides are no
  // object snaps.
  QSet<QString> off;
  // The Temporary Track Point (mitcad#8194): guides through `track` as
  // through an acquired point, also with `alignment` off. `trackId` is the
  // id of the point of the sketch there, as in `alignPoints`; empty: none.
  std::optional<V2> track;
  QString trackId;
};

// What Snap::level and Snap::plumb name for a Temporary Track Point at no
// point of the sketch.
QString trackPick();

// Whether one of the object snaps `snap` stands for runs, `off` being those
// that do not (SnapSettings::off). A point of the sketch is an endpoint where
// an open curve ends, a center, the origin, or both; a point that is none of
// them (a Point, a spline's fit point) is a node. True for a place that is
// no object snap: free, on the grid, on a guide.
bool snapRuns(const SketchModel& model, const Snap& snap, const QSet<QString>& off);

// The snapped position for the cursor at `screen`, where `raw` is the
// cursor's point on the sketch plane.
Snap snap(const SnapSettings& settings, const V2& raw, const QPointF& screen);

// The dashed guides of a snap onto a line's extension (mitcad#2035): for
// each extended line of `snap`, from that line's end nearer the snapped
// point to the point. Empty for any other snap.
std::vector<std::pair<V2, V2>> extensionGuides(const SketchModel& model, const Snap& snap);

// The dashed guides of a snap level or plumb with an acquired point
// (mitcad#4282): from each point `snap` is aligned with to the snapped
// point. Empty for any other snap.
std::vector<std::pair<V2, V2>> alignmentGuides(const SketchModel& model, const Snap& snap);

// The sketch axes a point placed where `snap` went lies on (mitcad#948):
// "x" or "y" onto that axis; "xy" at the origin (its snap, or the point the
// sketch has there); at an existing point, those the sketch holds it on
// (SketchModel::pointAxes). Empty elsewhere.
QString axesAt(const SketchModel& model, const Snap& snap);

// The places a point placed where `snap` went is at, as a tutorial's guide
// step names them (mitcad#2440, guidePointPlaces() in
// tutorials/GuideStep.hpp), the most particular first: "origin" (its snap,
// or a point the sketch has there), "x_axis" and "y_axis" (onto an axis, a
// point held on it, the origin), "center" and "point" (a point of the
// sketch, the origin's too), "midpoint", "quadrant", "intersection",
// "extension" (onto a line's extension, or where one meets a curve),
// "curve" (along a curve of the sketch), "alignment" (level or plumb
// with an acquired point, also after "curve" where a guide crosses one), "body_vertex", "body_midpoint",
// "body_edge", "body_center", "body_section", "grid", and "free" for none.
QStringList snapPlaces(const SketchModel& model, const Snap& snap);

// The constraint that holds `point` on the axis `snap` went onto
// (mitcad#948): coincident with the axis's entity, which `entity` gives for
// the snap's curve (SketchOp::axisInput: the line the sketch has, or one
// made now in the action's undo step). None when the entity was refused,
// and without asking for it when the snap is not onto an axis or there is
// no point to hold: hovering or a refused action makes no axis.
std::optional<QJsonObject> axisHold(const QString& point, const Snap& snap,
                                    const std::function<QString(const QString&)>& entity);

// The constraint that holds `point` on the control polygon segment `snap`
// went onto, or at its middle (mitcad#6573): `segment_coincident` or
// `segment_midpoint`. None for any other snap, without a point, and for
// one of the segment's own control points.
std::optional<QJsonObject> segmentHold(const QString& point, const Snap& snap);

// `snap` for a point the command put at `place` instead of at the snapped
// position (a centre point arc's end, which the click only gives the
// direction of, mitcad#7597): as it is where the point landed there; moved
// to `place` when it went anywhere along a curve (Snap::alongCurve) and
// `place` lies on that curve too, within 1e-6 mm: the curve, the body edge
// or section curve within its extent, the sketch axis, or for a line's
// extension the endless line. A guide it was on (Snap::level and plumb)
// does not go with it. None for any other place: a point, a midpoint, a
// quadrant or a crossing the point missed holds nothing.
std::optional<Snap> snapHeldAt(const SketchModel& model, const Snap& snap, const V2& place);

// --- What a drawing tool adds automatically (mitcad#1024). The tools add
// these through SketchOp::addAuto, which the model accepts only when the
// geometry already satisfies them, the others do not imply them and the
// solve moves nothing (`sketch.add_constraint` with `auto`).

// "horizontal" or "vertical" when the line from `a` to `b` lies exactly
// along that axis (within 1e-9 mm), else empty.
QString axisAlignment(const V2& a, const V2& b);

// The constraints that keep `point` at the quadrant of a circle, arc or
// ellipse where `snap` put it: coincident with the curve, and level with
// its centre point (`horizontal_points`) at the left and right quadrants
// or plumb with it (`vertical_points`) at the top and bottom ones, as the
// snap said (an ellipse turned off the axes: the coincident only). Empty
// for any other snap.
std::vector<QJsonObject> quadrantHold(const SketchModel& model, const QString& point, const Snap& snap);

// Where a line from `from` touches a circle or arc of the sketch, the
// nearest such point within `tolerance` mm of `cursor`: an
// OnCurve snap onto that curve at the touching point, for the line tool's
// tangent inference. None when no touching point is that near; a circle
// `from` lies on or inside has none. `skip`: curves left out.
std::optional<Snap> tangentTouch(const SketchModel& model, const V2& from, const V2& cursor, double tolerance,
                                 const QSet<QString>& skip = QSet<QString>());

// The tangents the line or arc `curve` already satisfies at its ends:
// where an end lies on a circle or arc of the sketch (or on a line, for an
// arc) and the two run the same way there (`{"type": "tangent", "a":
// other, "b": curve}`). Curves already tangent to it, the sketch's axes
// and the curve's own centre are left out.
std::vector<QJsonObject> tangentCandidates(const SketchModel& model, const QString& curve);

// A constraint for the log: its type and entities ("tangent c3 c5",
// "coincident p7 on c2").
QString constraintText(const QJsonObject& constraint);

// Why the model refused an automatic constraint, from its message: what
// follows "auto constraint k7: " (`redundant`, `conflict: …`, `moves p3
// by 1.2e-02 mm`), else the whole message.
QString autoConstraintReason(const QString& error);

// --- An end snapped onto a sketch line with an inferred direction
// (mitcad#2771, GitHub mitcad/Mitcad#846).

// Where the line from `from` through `toward` (the line tool's inferred
// direction: level, plumb, parallel, perpendicular or tangent, `toward` on
// it near the cursor) crosses the sketch line `snap` went onto: that snap
// moved to the crossing, where the end is held on the line (Coincident)
// and the direction is met exactly, so both automatic constraints apply.
// A control polygon segment (mitcad#6573) counts as a line. None for any
// other snap (a point, the sketch axes, a line's extension, a
// curve other than a line, a guide crossing one), when the two run parallel, when the crossing
// lies off the segment, behind `from` or farther than `tolerance` mm from
// the snapped position. The crossing lies exactly on the direction: for a
// level or plumb one, its y or x is `from`'s.
std::optional<Snap> alignedLineSnap(const SketchModel& model, const Snap& snap, const V2& from, const V2& toward,
                                    double tolerance);

// --- An end snapped onto an acquired point's guide with an inferred
// direction (mitcad#7599, GitHub mitcad/Mitcad#2053).

// Where the line from `from` through `toward` (as in alignedLineSnap)
// crosses the one guide `snap` is on: that snap moved to the crossing,
// where the end is both on the guide (its x or y exactly the acquired
// point's) and on the direction (for a level or plumb one, its y or x
// exactly `from`'s), so both automatic constraints apply. None for a snap
// that is not on exactly one guide and nothing else (two guides, a guide
// across a curve, any other snap), when the direction runs along the
// guide, and when the crossing lies behind `from` or farther than
// `tolerance` mm from the snapped position.
std::optional<Snap> alignedGuideSnap(const Snap& snap, const V2& from, const V2& toward, double tolerance);

} // namespace mitcad::sketch
