// SPDX-License-Identifier: MIT
// One sketch dimension label per offset distance (mitcad#3468, GitHub
// mitcad/Mitcad#1179): an Offset of a rounded rectangle holds its distance
// with four line distances and four lengths across its arcs, which the
// `sketch` query marks with the offset and a rank
// (core/sketch/src/offset_labels.rs). Sketch mode and Show Dimensions draw
// one label for it: its rank 0, or the next drawable one when that cannot
// be drawn. A Two Sides offset draws two (one per side, two offsets), and
// separately authored dimensions on the same parameter each draw their own.
// An offset of an ellipse or a spline has no dimension (mitcad#7206, GitHub
// mitcad/Mitcad#2005): the query's `derived_offset_labels` give one label
// each, drawn beside the dimensions.
#include "UnitTests.hpp"
#include "sketch/SketchModel.hpp"

#include <cstdio>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_offset_labels.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

DimensionData dimension(const char* id, const char* type, const char* offset, int rank) {
  DimensionData d;
  d.id = QString::fromLatin1(id);
  d.type = QString::fromLatin1(type);
  d.parameter = QStringLiteral("d2");
  d.expression = QStringLiteral("2 mm");
  d.measured = 2.0;
  d.offsetLabel = QString::fromLatin1(offset);
  d.offsetRank = rank;
  return d;
}

// The rounded rectangle's Offset k20 (d2 = 2 mm): its line distances k22,
// k25, k28, k31 (ranks 0 to 3) and lengths k24, k27, k30, k33 (ranks 4 to
// 7), in the order the query lists them; then a user's own line distance
// k40 on the same parameter, and the two sides of a Two Sides offset (k50
// and k60, each its own distance).
SketchModel reported() {
  SketchModel model;
  model.uid = QStringLiteral("F2");
  model.dimensions = {
      dimension("k22", "line_distance", "k20", 0), dimension("k24", "length", "k20", 4),
      dimension("k25", "line_distance", "k20", 1), dimension("k27", "length", "k20", 5),
      dimension("k28", "line_distance", "k20", 2), dimension("k30", "length", "k20", 6),
      dimension("k31", "line_distance", "k20", 3), dimension("k33", "length", "k20", 7),
      dimension("k40", "line_distance", "", 0),    dimension("k52", "line_distance", "k50", 0),
      dimension("k54", "length", "k50", 1),        dimension("k62", "line_distance", "k60", 0),
      dimension("k64", "length", "k60", 1),
  };
  return model;
}

// One of the query's `derived_offset_labels`.
QJsonObject derivedLabel(const char* offset, const char* source, const char* copy, const char* parameter,
                         const char* expression, double measured) {
  return {{QStringLiteral("offset"), QString::fromLatin1(offset)},
          {QStringLiteral("source"), QString::fromLatin1(source)},
          {QStringLiteral("copy"), QString::fromLatin1(copy)},
          {QStringLiteral("from"), QJsonArray{0.0, -57.0}},
          {QStringLiteral("to"), QJsonArray{0.0, -57.0 - measured}},
          {QStringLiteral("value"), QString::fromLatin1(parameter)},
          {QStringLiteral("measured"), measured},
          {QStringLiteral("expression"), QString::fromLatin1(expression)},
          {QStringLiteral("comment"), QStringLiteral("Sketch1 offset")}};
}

std::vector<QString> drawnIds(const SketchModel& model, const std::vector<bool>& drawable) {
  const std::vector<bool> drawn = model.drawnDimensions(drawable);
  std::vector<QString> ids;
  for (std::size_t i = 0; i < drawn.size(); ++i) {
    if (drawn[i]) {
      ids.push_back(model.dimensions[i].id);
    }
  }
  return ids;
}

} // namespace

int sketchOffsetLabelsTests() {
  failures = 0;
  const SketchModel model = reported();
  const std::size_t n = model.dimensions.size();
  // All drawable: the offset's label k22, the user's own k40, and one
  // label per side of the Two Sides offset.
  {
    const std::vector<QString> ids = drawnIds(model, std::vector<bool>(n, true));
    CHECK(ids == (std::vector<QString>{QStringLiteral("k22"), QStringLiteral("k40"), QStringLiteral("k52"),
                                       QStringLiteral("k62")}));
  }
  // The label cannot be drawn: the next of its ranks takes its place, one
  // label still.
  {
    std::vector<bool> drawable(n, true);
    drawable[0] = false;
    const std::vector<QString> ids = drawnIds(model, drawable);
    CHECK(ids.size() == 4);
    CHECK(ids.front() == QStringLiteral("k25"));
  }
  // Only a length across an arc can be drawn: it is the label.
  {
    std::vector<bool> drawable(n, false);
    drawable[5] = true; // k30
    const std::vector<QString> ids = drawnIds(model, drawable);
    CHECK(ids == std::vector<QString>{QStringLiteral("k30")});
  }
  // What cannot be drawn is not drawn; a short list draws what it covers.
  CHECK(drawnIds(model, std::vector<bool>(n, false)).empty());
  CHECK(drawnIds(model, std::vector<bool>{true}) == std::vector<QString>{QStringLiteral("k22")});
  // A sketch without offsets draws every drawable dimension.
  {
    SketchModel plain;
    plain.dimensions = {dimension("k1", "length", "", 0), dimension("k2", "length", "", 0)};
    CHECK(plain.drawnDimensions({true, true}) == (std::vector<bool>{true, true}));
    CHECK(plain.drawnDimensions({false, true}) == (std::vector<bool>{false, true}));
  }
  // The reported sketch: an ellipse's Symmetric offset by 7 mm (one label)
  // and a second offset, 5 mm from its outer copy, beside a dimension.
  {
    SketchModel derived;
    derived.dimensions = {dimension("k3", "length", "", 0)};
    derived.addDerivedOffsetLabels(
        {{QStringLiteral("derived_offset_labels"), QJsonArray{derivedLabel("k5", "c3", "c20", "d2", "7 mm", 7.0),
                                                              derivedLabel("k9", "c20", "c60", "d3", "5 mm", 5.0)}}});
    CHECK(drawnIds(derived, {true, true, true}) ==
          (std::vector<QString>{QStringLiteral("k3"), QStringLiteral("k5"), QStringLiteral("k9")}));
    CHECK(drawnIds(derived, {true, false, true}) ==
          (std::vector<QString>{QStringLiteral("k3"), QStringLiteral("k9")}));
    CHECK(derived.dimensions.size() == 3);
    const DimensionData& second = derived.dimensions.back();
    CHECK(second.isDerivedOffset());
    CHECK(!derived.dimensions.front().isDerivedOffset());
    CHECK(second.measured == 5.0);
    CHECK(second.expression == QStringLiteral("5 mm"));
    CHECK(second.parameter == QStringLiteral("d3"));
    CHECK(second.comment == QStringLiteral("Sketch1 offset"));
    CHECK(second.refs == (QStringList{QStringLiteral("c20"), QStringLiteral("c60")}));
    CHECK(second.active && !second.driven && !second.text);
    // A sketch without such offsets gets none.
    SketchModel plain;
    plain.addDerivedOffsetLabels(QJsonObject());
    CHECK(plain.dimensions.empty());
  }
  return failures;
}

MITCAD_UNIT_TEST(sketchOffsetLabelsTests);
