// SPDX-License-Identifier: MIT
#pragma once

// Measure's sketch curves (mitcad#3702, GitHub mitcad/Mitcad#1227;
// app/COMMANDS.md "Measure's sketch curves, chains and coordinates"): what
// Measure reads of a sketch curve the view shows, the frame its positions
// and directions are shown in (Design or the sketch's own), and the order
// of a chain or a loop of curves joined end to end.
//
// Plain Qt Core and OCCT's shapes, without the model or the view:
// commands/InspectCommands builds the panel's rows from them, the unit test
// tests/measure_curves.cpp checks them.

#include <array>
#include <optional>
#include <vector>

#include <QString>
#include <QStringList>

#include <TopoDS_Shape.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

namespace mitcad {

// The coordinates Measure shows positions and directions in: the design's
// (identity), or a sketch's own (its frame where the sketch's occurrence
// places it: origin, X, Y and its normal as Z).
struct MeasureFrame {
  gp_Trsf toShown; // from the design into the shown coordinates
  bool sketch = false;
  // A point of the design in the shown coordinates.
  gp_Pnt point(const gp_Pnt& p) const { return p.Transformed(toShown); }
  // A direction of the design in the shown coordinates: turned, never
  // moved.
  gp_Vec direction(const gp_Vec& v) const { return v.Transformed(toShown); }
  // The shown frame's unit X, Y and Z in the design.
  std::array<gp_Vec, 3> axes() const;
};

// A sketch's frame, where `placement` (an occurrence's; identity in the
// root) puts the frame given in its component's coordinates by its origin,
// X axis and normal. Design (identity) when the axes make no frame.
MeasureFrame sketchMeasureFrame(const gp_Pnt& origin, const gp_Vec& xAxis, const gp_Vec& normal,
                                const gp_Trsf& placement);

// What a curve is, for its rows.
enum class MeasureCurveKind {
  Line,     // a straight edge
  Circle,   // a circle or a circular arc
  Ellipse,  // an ellipse or an elliptical arc
  Spline,   // a B-spline or a Bezier curve
  Other,    // another smooth curve (a conic, an offset)
  Polyline, // several edges in a row: a curve laid on a face, a helix
};

// A curve's facts in the design, read off the shape the view shows. Its
// Start and End follow its own parameter (the sketch's start to end,
// whatever way its edge is oriented); a polyline's follow its edges' order.
struct MeasureCurveFacts {
  MeasureCurveKind kind = MeasureCurveKind::Other;
  bool closed = false; // ends where it starts (a full circle, a closed spline)
  double length = 0.0;
  // An open curve's ends.
  std::optional<gp_Pnt> start;
  std::optional<gp_Pnt> end;
  // A smooth open curve's unit tangents at its ends, along Start to End
  // (the one arriving at End too); none where the curve stands still there.
  std::optional<gp_Dir> startDirection;
  std::optional<gp_Dir> endDirection;
  // A circle's or an ellipse's centre and axis; a circle's radius, an
  // ellipse's major and minor radius.
  gp_Pnt center;
  gp_Dir axis;
  double radius = 0.0;
  double majorRadius = 0.0;
  double minorRadius = 0.0;
  // A circular arc's sweep (radians, from its trim; a whole turn for a
  // full circle).
  double sweep = 0.0;
};

// The facts of a shape the view shows for a curve: one edge, or edges in a
// row (a wire: a polyline). None for a point, a face or no shape.
std::optional<MeasureCurveFacts> measureCurveFacts(const TopoDS_Shape& shape);

// A line's angle in a 2D sketch: counterclockwise from the sketch's +X as
// seen from its +Z, in degrees in [0, 360), of its direction in the
// sketch's coordinates (`local`); 0 for a direction with no X and Y.
double sketchLineAngle(const gp_Vec& local);

// The circle a shape stands for (a circular edge, or edges that all lie on
// one circle): Center distance between two such picks. None for anything
// else, so that no arbitrary edge of a compound is taken.
std::optional<gp_Circ> circleOf(const TopoDS_Shape& shape);

// A curve of a chain by its end points' identities (a sketch's point ids).
struct MeasureChainLink {
  QString curve;
  QString start;
  QString end;
};

// A chain's curves in order along it: `loop` when it closes on itself
// (every end shared by two of its curves), else open from `start` to `end`
// (the point ids of its free ends), oriented so that the picked curve is
// passed from its own start to its end. `ordered` is false when the curves
// are no single path or loop by their ends' identities (a branch, a gap):
// then `curves` are as given.
struct MeasureChainOrder {
  QStringList curves;
  bool ordered = false;
  bool loop = false;
  QString start;
  QString end;
};
MeasureChainOrder orderMeasureChain(const std::vector<MeasureChainLink>& links, const QString& picked);

// A 3D sketch's curve as the chain rule reads it: its end points' ids
// (none for a closed curve), whether it is construction geometry, and
// whether it joins others at all (lines, arcs, elliptical arcs and open
// splines; not a reference curve).
struct MeasureSpatialCurve {
  QString curve;
  QString start;
  QString end;
  bool construction = false;
  bool joins = false;
};

// The curves of a 3D sketch chained to `picked` through shared end points
// where exactly two joining curves of its construction kind meet; it stops
// at a branch (more than two curves at a point), and curves whose ends only
// lie at the same place, or cross, do not join. `picked` first, then the
// others as found; `picked` alone when it joins nothing.
QStringList spatialMeasureChain(const std::vector<MeasureSpatialCurve>& curves, const QString& picked);

} // namespace mitcad
