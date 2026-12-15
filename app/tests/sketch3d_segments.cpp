// SPDX-License-Identifier: MIT
// Control polygon segments of control-point splines in a 3D sketch
// (mitcad#4706, GitHub mitcad/Mitcad#1584): the segments a spline has, and
// the sketch3d commands the palette sends for picked segments (Length,
// Delta X, Angle, Parallel, Perpendicular, Equal, Align X and a design
// axis) with what the selection does not take refused in words; a segment
// dimension's label at the segment's middle.
#include "UnitTests.hpp"
#include "sketch/Sketch3dEdit.hpp"

#include <cmath>
#include <cstdio>

#include <QJsonDocument>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch3d_segments.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

bool same(const Xyz& a, const Xyz& b) {
  return std::abs(a[0] - b[0]) <= 1e-9 && std::abs(a[1] - b[1]) <= 1e-9 && std::abs(a[2] - b[2]) <= 1e-9;
}

// A cubic c5 by the control points p1..p4, a line c6 and a circle c8; a
// driving length of the segment from p2 to p3.
const char* const kSketch = R"({
  "uid": "F2", "name": "3DSketch1", "type": "spatial_sketch", "support": "xy",
  "frame": {"origin": [0, 0, 0], "x_axis": [1, 0, 0], "y_axis": [0, 1, 0], "normal": [0, 0, 1]},
  "points": [
    {"id": "p1", "at": [0, 0, 0]},
    {"id": "p2", "at": [10, 10, 0]},
    {"id": "p3", "at": [22, 10, 4]},
    {"id": "p4", "at": [30, 0, 0]},
    {"id": "p6", "at": [0, -20, 0]},
    {"id": "p7", "at": [10, -20, 0]},
    {"id": "p9", "at": [50, 0, 0]},
    {"id": "p10", "at": [55, 0, 0]}
  ],
  "curves": [
    {"id": "c5", "type": "spline", "degree": 3, "control": ["p1", "p2", "p3", "p4"],
     "geometry": {"degree": 3, "knots": [0, 0, 0, 0, 1, 1, 1, 1], "weights": [],
                  "control_points": [[0, 0, 0], [10, 10, 0], [22, 10, 4], [30, 0, 0]]}},
    {"id": "c6", "type": "line", "start": "p6", "end": "p7", "geometry": {"start": [0, -20, 0], "end": [10, -20, 0]}},
    {"id": "c8", "type": "circle", "center": "p9", "radius": 5, "normal": [0, 0, 1],
     "geometry": {"normal": [0, 0, 1], "radius": 5}}
  ],
  "constraints": [],
  "dimensions": [
    {"id": "k11", "type": "segment_length", "segment": "c5:p2-p3", "value": "d1", "driven": false,
     "expression": "12.6491 mm", "measured": 12.649110640673518}
  ],
  "references": [],
  "evaluated": true,
  "status": {"dof": 15, "fully_constrained": false, "redundant": []}
})";

Sketch3dModel model() { return Sketch3dModel::read(QJsonDocument::fromJson(QByteArray(kSketch)).object()); }

EditSelection selectionOf(const QStringList& segments, const QStringList& curves = {},
                          const QStringList& points = {}) {
  EditSelection s;
  s.segments = segments;
  s.curves = curves;
  s.points = points;
  return s;
}

QJsonObject first(const EditCommand& edit) {
  return edit.commands.isEmpty() ? QJsonObject() : edit.commands.first().toObject();
}

QJsonObject constraintOf(const EditCommand& edit) { return first(edit).value(QStringLiteral("constraint")).toObject(); }

QJsonObject dimensionOf(const EditCommand& edit) { return first(edit).value(QStringLiteral("dimension")).toObject(); }

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

int sketch3dSegmentsTests() {
  const Sketch3dModel m = model();
  const QString sketch = QStringLiteral("F2");

  // The segments: consecutive control points, in order.
  const Sketch3dCurve* spline = m.curve(QStringLiteral("c5"));
  CHECK(spline != nullptr && m.segmentsOf(*spline).size() == 3);
  const auto s = m.segment(QStringLiteral("c5:p2-p3"));
  CHECK(s && s->a == QStringLiteral("p2") && s->b == QStringLiteral("p3"));
  CHECK(s && same(s->from, {10, 10, 0}) && same(s->to, {22, 10, 4}));
  CHECK(!m.segment(QStringLiteral("c5:p3-p2"))); // against the order
  CHECK(!m.segment(QStringLiteral("c5:p1-p3"))); // not next to each other
  CHECK(!m.segment(QStringLiteral("c6:p6-p7"))); // a line has none

  const QStringList middle{QStringLiteral("c5:p2-p3")};
  // Length: the segment alone.
  EditCommand edit = dimensionCommand(m, sketch, Dimension3::Length, selectionOf(middle));
  CHECK(edit.valid());
  CHECK(text(first(edit), "cmd") == QStringLiteral("sketch3d.add_dimension"));
  CHECK(text(dimensionOf(edit), "type") == QStringLiteral("segment_length"));
  CHECK(text(dimensionOf(edit), "segment") == QStringLiteral("c5:p2-p3"));
  // The SKETCH tab's Sketch Dimension makes the same.
  CHECK(text(dimensionOf(autoDimensionCommand(m, sketch, selectionOf(middle))), "type") ==
        QStringLiteral("segment_length"));
  // Delta X: between its two points.
  edit = dimensionCommand(m, sketch, Dimension3::DeltaX, selectionOf(middle));
  CHECK(text(dimensionOf(edit), "type") == QStringLiteral("offset"));
  CHECK(text(dimensionOf(edit), "a") == QStringLiteral("p2") && text(dimensionOf(edit), "b") == QStringLiteral("p3"));
  CHECK(text(dimensionOf(edit), "axis") == QStringLiteral("x"));
  // Length of a segment with a line too is refused in words.
  edit = dimensionCommand(m, sketch, Dimension3::Length, selectionOf(middle, {QStringLiteral("c6")}));
  CHECK(!edit.valid() && edit.problem.contains(QStringLiteral("control polygon segment")));

  // Angle with a line: a driving segment angle.
  edit = dimensionCommand(m, sketch, Dimension3::Angle, selectionOf(middle, {QStringLiteral("c6")}));
  CHECK(text(dimensionOf(edit), "type") == QStringLiteral("segment_angle"));
  CHECK(text(dimensionOf(edit), "to") == QStringLiteral("c6"));
  // Parallel with a line, Perpendicular with a circle's normal.
  edit = relationCommand(m, sketch, Relation3::Parallel, selectionOf(middle, {QStringLiteral("c6")}));
  CHECK(text(first(edit), "cmd") == QStringLiteral("sketch3d.add_constraint"));
  CHECK(text(constraintOf(edit), "type") == QStringLiteral("segment_parallel"));
  CHECK(text(constraintOf(edit), "segment") == QStringLiteral("c5:p2-p3"));
  CHECK(text(constraintOf(edit), "to") == QStringLiteral("c6"));
  edit = relationCommand(m, sketch, Relation3::Perpendicular, selectionOf(middle, {QStringLiteral("c8")}));
  CHECK(text(constraintOf(edit), "type") == QStringLiteral("segment_perpendicular"));
  CHECK(text(constraintOf(edit), "to") == QStringLiteral("c8"));
  // Equal with another segment; not with a circle.
  edit = relationCommand(m, sketch, Relation3::Equal,
                         selectionOf({QStringLiteral("c5:p2-p3"), QStringLiteral("c5:p3-p4")}));
  CHECK(text(constraintOf(edit), "type") == QStringLiteral("segment_equal"));
  CHECK(text(constraintOf(edit), "to") == QStringLiteral("c5:p3-p4"));
  edit = relationCommand(m, sketch, Relation3::Equal, selectionOf(middle, {QStringLiteral("c8")}));
  CHECK(!edit.valid() && !edit.problem.isEmpty());

  // Align X: along the sketch's X, the way the segment runs.
  edit = relationCommand(m, sketch, Relation3::AlignX, selectionOf(middle));
  CHECK(text(constraintOf(edit), "type") == QStringLiteral("segment_align"));
  CHECK(text(constraintOf(edit), "axis") == QStringLiteral("x"));
  CHECK(text(constraintOf(edit), "sense") == QStringLiteral("positive"));
  // With a line selected too: both aligned in one edit.
  edit = relationCommand(m, sketch, Relation3::AlignY, selectionOf(middle, {QStringLiteral("c6")}));
  CHECK(edit.commands.size() == 2);
  CHECK(text(edit.commands.at(1).toObject().value(QStringLiteral("constraint")).toObject(), "type") ==
        QStringLiteral("align"));

  // A relation segments do not take says so; a stale id is no segment.
  edit = relationCommand(m, sketch, Relation3::Coincident, selectionOf(middle));
  CHECK(!edit.valid() && edit.problem.contains(QStringLiteral("control polygon segment")));
  edit = dimensionCommand(m, sketch, Dimension3::Length, selectionOf({QStringLiteral("c5:p1-p3")}));
  CHECK(!edit.valid());

  // The length's label at the segment's middle.
  const std::vector<DimensionLabel> labels = dimensionLabels(m, QStringLiteral("mm"), 1.0, 4);
  CHECK(labels.size() == 1);
  if (labels.size() == 1) {
    CHECK(labels[0].id == QStringLiteral("k11"));
    CHECK(same(labels[0].at, {16, 10, 2}));
    CHECK(labels[0].text.endsWith(QStringLiteral("12.6491 mm")));
  }
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(sketch3dSegmentsTests);
