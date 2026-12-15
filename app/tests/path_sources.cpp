// SPDX-License-Identifier: MIT
// Several picks as one path (mitcad#4568, MitCad Cloud feedback report 1802;
// commands/PathSources): the reported spring's Path, a sketch arc, a Blend
// Curve and a Helix Curve picked together, in either order, is refused with
// the same next step, to join them with Composite Curve, and no ids in the
// words; so are two curve features, curves of two sketches and edges of two
// bodies in an input that takes curve features (Sweep's Guide Rail, Pipe,
// Pattern on Path, a plane along a path all ask pathOf with
// PathPicks::CurveFeatures). One pick, curves of one sketch, edges of one
// body and one curve feature pass. An input of sketch curves alone
// (Intersection Curve's curves, a surface's Profiles, Router Edge) keeps its
// own instruction, "Select curves of one sketch.", whichever curve came
// first, and never names Composite Curve.
#include "UnitTests.hpp"
#include "commands/PathSources.hpp"
#include "framework/Selection.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "path_sources.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::Selection;
using mitcad::SelectionItem;
using mitcad::SelectKind;
using mitcad::cmd::isOneSourcePath;
using mitcad::cmd::mixedPathProblem;
using mitcad::cmd::PathPicks;

SelectionItem sketchCurve(const QString& sketch, const QString& curve, const QString& type = QStringLiteral("arc")) {
  return {SelectKind::SketchCurve, sketch, curve, type};
}

SelectionItem edge(const QString& body, const QString& name) {
  return {SelectKind::Edge, body, name, QStringLiteral("line")};
}

// The reported design's picks: Sketch1's arc, BlendCurve1 and HelixCurve1.
const SelectionItem kArc = sketchCurve(QStringLiteral("F2"), QStringLiteral("c1"));
const SelectionItem kBlend = mitcad::featureCurveItem(QStringLiteral("F4"));
const SelectionItem kHelix = mitcad::featureCurveItem(QStringLiteral("F3"));

// Whether the text says to join with Composite Curve and pick the one curve,
// without the picks' ids.
bool namesCompositeCurve(const QString& text) {
  return text.contains(QStringLiteral("Composite Curve")) && text.contains(QStringLiteral("pick that one curve")) &&
         !text.contains(QStringLiteral("F2")) && !text.contains(QStringLiteral("F3")) &&
         !text.contains(QStringLiteral("F4")) && !text.contains(QStringLiteral("c1"));
}

void reportedSpringTests() {
  const QString arcFirst = mixedPathProblem({kArc, kBlend, kHelix}, PathPicks::CurveFeatures);
  CHECK(namesCompositeCurve(arcFirst));
  // The curve features first (the second refusal before mitcad#4568), and
  // the helix first: the same words.
  CHECK(mixedPathProblem({kBlend, kHelix, kArc}, PathPicks::CurveFeatures) == arcFirst);
  CHECK(mixedPathProblem({kHelix, kArc, kBlend}, PathPicks::CurveFeatures) == arcFirst);
  CHECK(mixedPathProblem({kBlend, kArc}, PathPicks::CurveFeatures) == arcFirst);
  CHECK(!isOneSourcePath({kArc, kBlend, kHelix}));
  // The arc alone, and each curve feature alone, are a path.
  CHECK(mixedPathProblem({kArc}, PathPicks::CurveFeatures).isEmpty());
  CHECK(mixedPathProblem({kBlend}, PathPicks::CurveFeatures).isEmpty());
  CHECK(mixedPathProblem({kHelix}, PathPicks::CurveFeatures).isEmpty());
}

void curveFeatureInputTests() {
  const QString join = mixedPathProblem({kArc, kBlend}, PathPicks::CurveFeatures);
  // Several curve features.
  CHECK(mixedPathProblem({kBlend, kHelix}, PathPicks::CurveFeatures) == join);
  // The same curve feature twice is no one source either: the picks are
  // whole curves.
  CHECK(mixedPathProblem({kHelix, kHelix}, PathPicks::CurveFeatures) == join);
  // Curves of two sketches, in either order.
  const SelectionItem other = sketchCurve(QStringLiteral("F7"), QStringLiteral("c3"), QStringLiteral("line"));
  CHECK(mixedPathProblem({kArc, other}, PathPicks::CurveFeatures) == join);
  CHECK(mixedPathProblem({other, kArc}, PathPicks::CurveFeatures) == join);
  // Edges of two bodies, and a sketch curve with an edge.
  const SelectionItem a = edge(QStringLiteral("F8.b0"), QStringLiteral("E{F8:top|F8:side0}"));
  const SelectionItem b = edge(QStringLiteral("F9.b0"), QStringLiteral("E{F9:top|F9:side0}"));
  CHECK(mixedPathProblem({a, b}, PathPicks::CurveFeatures) == join);
  CHECK(mixedPathProblem({a, kArc}, PathPicks::CurveFeatures) == join);
  CHECK(mixedPathProblem({kArc, a}, PathPicks::CurveFeatures) == join);
  CHECK(mixedPathProblem({a, kBlend}, PathPicks::CurveFeatures) == join);
  // One source passes: curves of one sketch, edges of one body, one pick.
  const SelectionItem leg = sketchCurve(QStringLiteral("F2"), QStringLiteral("c4"), QStringLiteral("line"));
  CHECK(mixedPathProblem({kArc, leg}, PathPicks::CurveFeatures).isEmpty());
  CHECK(mixedPathProblem({leg, kArc}, PathPicks::CurveFeatures).isEmpty());
  const SelectionItem a2 = edge(QStringLiteral("F8.b0"), QStringLiteral("E{F8:top|F8:side1}"));
  CHECK(mixedPathProblem({a, a2}, PathPicks::CurveFeatures).isEmpty());
  CHECK(isOneSourcePath({a, a2}));
  CHECK(mixedPathProblem({}, PathPicks::CurveFeatures).isEmpty());
}

void sketchOnlyInputTests() {
  // Curves of two sketches where only sketch curves are taken: the
  // input's own instruction, in either order, without Composite Curve.
  const SelectionItem other = sketchCurve(QStringLiteral("F7"), QStringLiteral("c3"), QStringLiteral("line"));
  const QString text = mixedPathProblem({kArc, other}, PathPicks::OneSource);
  CHECK(text == QStringLiteral("Select curves of one sketch."));
  CHECK(mixedPathProblem({other, kArc}, PathPicks::OneSource) == text);
  CHECK(!text.contains(QStringLiteral("Composite Curve")));
  const SelectionItem leg = sketchCurve(QStringLiteral("F2"), QStringLiteral("c4"), QStringLiteral("line"));
  CHECK(mixedPathProblem({kArc, leg}, PathPicks::OneSource).isEmpty());
  // Edges of two bodies: edges of one body.
  const SelectionItem a = edge(QStringLiteral("F8.b0"), QStringLiteral("E{F8:top|F8:side0}"));
  const SelectionItem b = edge(QStringLiteral("F9.b0"), QStringLiteral("E{F9:top|F9:side0}"));
  CHECK(mixedPathProblem({a, b}, PathPicks::OneSource) == QStringLiteral("Select edges of one body."));
  // A sketch curve with an edge, either first: curves of one sketch.
  CHECK(mixedPathProblem({a, kArc}, PathPicks::OneSource) == text);
  CHECK(mixedPathProblem({kArc, a}, PathPicks::OneSource) == text);
}

} // namespace

int pathSourcesTests() {
  failures = 0;
  reportedSpringTests();
  curveFeatureInputTests();
  sketchOnlyInputTests();
  return failures;
}
MITCAD_UNIT_TEST(pathSourcesTests);
