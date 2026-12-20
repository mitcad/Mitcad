// SPDX-License-Identifier: MIT
// Straight curve features as lines, points and sketch circles for frames
// (mitcad#5478, MitCad Cloud report #2114): the Construct group's Line
// inputs (Plane at Angle, Plane Through Two Edges, Plane Through Edge and
// Point, Axis Through Edge, Point Through Two Edges, Point at Edge and
// Plane) take a curve feature's curve as the view, the Browser and the
// timeline pick it, besides axes, straight edges and sketch lines;
// Coordinate System's Z, X and Y Axis and Move/Copy's frame axes also take
// points (vertices, construction and sketch points), sketch circles and
// arcs of 2D and 3D sketches and curve features' curves; its Origin a
// sketch circle's center. A feature that makes no curve, clicked on the
// timeline, is refused in words. A curve pick is written as the model's
// `{"feature": "F4"}` and an edit panel loads that back as the same pick.
#include "UnitTests.hpp"
#include "commands/FramePicks.hpp"
#include "framework/Selection.hpp"

#include <cstdio>

#include <QJsonObject>
#include <QJsonValue>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "frame_picks.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::SelectionItem;
using mitcad::SelectKind;
namespace cmd = mitcad::cmd;

SelectionItem item(SelectKind kind, const char* owner, const char* name, const char* geometry) {
  return {kind, QString::fromLatin1(owner), QString::fromLatin1(name), QString::fromLatin1(geometry)};
}

const SelectionItem kCurve = mitcad::featureCurveItem(QStringLiteral("F4"));
// A feature clicked on the timeline that makes no curve (a construction
// point's row picks its point instead; an Extrude's picks the feature).
const SelectionItem kExtrude = item(SelectKind::Feature, "F7", "", "");
const SelectionItem kAxis = item(SelectKind::Axis, "z", "", "axis");
const SelectionItem kStraightEdge = item(SelectKind::Edge, "F2.b0", "E{a|b}", "line");
const SelectionItem kRim = item(SelectKind::Edge, "F2.b0", "E{c|d}", "circle");
const SelectionItem kSpline = item(SelectKind::Edge, "F2.b0", "E{e|f}", "other");
const SelectionItem kSketchLine = item(SelectKind::SketchCurve, "F6", "c1", "line");
const SelectionItem kSketchCircle = item(SelectKind::SketchCurve, "F6", "c2", "circle");
const SelectionItem kSpatialArc = item(SelectKind::SketchCurve, "F9", "c3", "arc");
const SelectionItem kSketchSpline = item(SelectKind::SketchCurve, "F6", "c4", "spline");
const SelectionItem kVertex = item(SelectKind::Vertex, "F2.b0", "V{a|b|c}", "point");
const SelectionItem kPoint = item(SelectKind::Point, "F1", "", "point");
const SelectionItem kSketchPoint = item(SelectKind::SketchPoint, "F9", "p1", "point");
const SelectionItem kPlane = item(SelectKind::Plane, "xy", "", "plane");
const SelectionItem kTop = item(SelectKind::Face, "F2.b0", "F2:end(r{c1})", "plane");
const SelectionItem kHole = item(SelectKind::Face, "F2.b0", "F2:side(c1)", "cylinder");
const SelectionItem kBall = item(SelectKind::Face, "F2.b0", "F3:side(c1)", "sphere");
const SelectionItem kBody = item(SelectKind::Body, "F2.b0", "", "");

void lineInputs() {
  // The filter offers features; a curve feature's curve is taken.
  CHECK(cmd::kLineInputKinds.testFlag(SelectKind::Feature));
  CHECK(cmd::isLineInputItem(kCurve));
  // As before: an axis, a straight edge, a sketch line.
  CHECK(cmd::isLineInputItem(kAxis));
  CHECK(cmd::isLineInputItem(kStraightEdge));
  CHECK(cmd::isLineInputItem(kSketchLine));
  CHECK(!cmd::isLineInputItem(kRim));
  CHECK(!cmd::isLineInputItem(kSketchCircle));
  CHECK(!cmd::isLineInputItem(kVertex));
  // A feature that makes no curve: refused, in words.
  CHECK(!cmd::isLineInputItem(kExtrude));
  CHECK(!cmd::notACurveFeature(kExtrude).isEmpty());
  CHECK(cmd::notACurveFeature(kCurve).isEmpty());
  CHECK(cmd::notACurveFeature(kStraightEdge).isEmpty());
}

void frameDirections() {
  for (const SelectKind kind : {SelectKind::Point, SelectKind::Vertex, SelectKind::SketchPoint, SelectKind::Feature,
                                SelectKind::SketchCurve, SelectKind::Edge, SelectKind::Face, SelectKind::Plane,
                                SelectKind::Axis}) {
    CHECK(cmd::kFrameDirectionKinds.testFlag(kind));
  }
  // New: points, sketch circles and arcs (2D and 3D), curve features.
  CHECK(cmd::isFrameDirection(kVertex));
  CHECK(cmd::isFrameDirection(kPoint));
  CHECK(cmd::isFrameDirection(kSketchPoint));
  CHECK(cmd::isFrameDirection(kSketchCircle));
  CHECK(cmd::isFrameDirection(kSpatialArc));
  CHECK(cmd::isFrameDirection(kCurve));
  // As before: axes, straight and circular edges, sketch lines, planes,
  // planar faces and faces of revolution.
  CHECK(cmd::isFrameDirection(kAxis));
  CHECK(cmd::isFrameDirection(kStraightEdge));
  CHECK(cmd::isFrameDirection(kRim));
  CHECK(cmd::isFrameDirection(kSketchLine));
  CHECK(cmd::isFrameDirection(kPlane));
  CHECK(cmd::isFrameDirection(kTop));
  CHECK(cmd::isFrameDirection(kHole));
  // Not: other curves and faces, bodies, features without a curve.
  CHECK(!cmd::isFrameDirection(kSpline));
  CHECK(!cmd::isFrameDirection(kSketchSpline));
  CHECK(!cmd::isFrameDirection(kBall));
  CHECK(!cmd::isFrameDirection(kBody));
  CHECK(!cmd::isFrameDirection(kExtrude));
}

void frameOrigins() {
  CHECK(cmd::kFrameOriginKinds.testFlag(SelectKind::SketchCurve));
  CHECK(cmd::isFrameOrigin(kVertex));
  CHECK(cmd::isFrameOrigin(kPoint));
  CHECK(cmd::isFrameOrigin(kSketchPoint));
  CHECK(cmd::isFrameOrigin(kRim));
  // A sketch circle's or arc's center (mitcad#5478).
  CHECK(cmd::isFrameOrigin(kSketchCircle));
  CHECK(cmd::isFrameOrigin(kSpatialArc));
  CHECK(!cmd::isFrameOrigin(kStraightEdge));
  CHECK(!cmd::isFrameOrigin(kSketchLine));
  CHECK(!cmd::isFrameOrigin(kCurve));
  CHECK(!cmd::isFrameOrigin(kPlane));
}

void writtenAndLoaded() {
  // Written as the model's `{"feature"}`, loaded back as the same pick.
  const QJsonValue written = kCurve.reference();
  CHECK(written.isObject());
  CHECK(written.toObject() == (QJsonObject{{QStringLiteral("feature"), QStringLiteral("F4")}}));
  const auto loaded = cmd::curveFeatureItemOf(written);
  CHECK(loaded.has_value());
  if (loaded) {
    CHECK(*loaded == kCurve);
    CHECK(mitcad::isFeatureCurve(*loaded));
    CHECK(cmd::isLineInputItem(*loaded));
    CHECK(cmd::isFrameDirection(*loaded));
  }
  // Another feature stays its uid; no other reference is a curve's.
  CHECK(kExtrude.reference() == QJsonValue(QStringLiteral("F7")));
  CHECK(!cmd::curveFeatureItemOf(kExtrude.reference()).has_value());
  CHECK(!cmd::curveFeatureItemOf(kStraightEdge.reference()).has_value());
  CHECK(!cmd::curveFeatureItemOf(QJsonObject{{QStringLiteral("feature"), QStringLiteral("F4")},
                                             {QStringLiteral("type"), QStringLiteral("construction")}})
              .has_value());
}

int framePicksTests() {
  failures = 0;
  lineInputs();
  frameDirections();
  frameOrigins();
  writtenAndLoaded();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(framePicksTests);
