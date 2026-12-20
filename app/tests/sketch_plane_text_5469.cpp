// SPDX-License-Identifier: MIT
// What a sketch on a coordinate system lies on, in words (mitcad#5469,
// cloud report #2115): sketchPlaneText names the frame's YZ or XZ plane
// for the own frame Create Sketch stores for a pick of the triad's X or Y
// line ("On: YZ plane of CoordinateSystem1"), the coordinate system alone
// for its XY (no own frame) and for any other own frame, and a
// construction plane's sketch with the same frame by the plane's name only.
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "framework/Selection.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures5469 = 0;

void check5469(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_plane_text_5469.cpp:%d: check failed: %s\n", line, expression);
    ++failures5469;
  }
}

#define CHECK_5469(expr) check5469((expr), #expr, __LINE__)

mitcad::DocumentSnapshot::Feature feature5469(const char* uid, const char* name, const char* type) {
  mitcad::DocumentSnapshot::Feature made;
  made.uid = QString::fromLatin1(uid);
  made.name = QString::fromLatin1(name);
  made.type = QString::fromLatin1(type);
  made.component = QStringLiteral("C0");
  return made;
}

// A sketch on `plane` with the own frame of these axes (none when empty).
QJsonObject sketchWithFrame(const char* plane, const QJsonArray& x, const QJsonArray& y) {
  QJsonObject definition{{QStringLiteral("type"), QStringLiteral("sketch")},
                         {QStringLiteral("plane"), QString::fromLatin1(plane)}};
  if (!x.isEmpty()) {
    definition.insert(QStringLiteral("frame"), QJsonObject{{QStringLiteral("origin"), QJsonArray{0.0, 0.0, 0.0}},
                                                           {QStringLiteral("x_axis"), x},
                                                           {QStringLiteral("y_axis"), y}});
  }
  return definition;
}

} // namespace

int sketchPlaneTextCoordinateSystemTests() {
  mitcad::DocumentSnapshot snapshot;
  mitcad::DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  snapshot.components.append(root);
  snapshot.features.append(feature5469("F1", "CoordinateSystem1", "coordinate_system"));
  snapshot.features.append(feature5469("F2", "Plane1", "construction_plane"));
  snapshot.features.append(feature5469("F3", "Sketch1", "sketch"));
  const auto text = [&snapshot](const QJsonObject& definition) {
    return mitcad::sketchPlaneText(definition, QStringLiteral("F3"), snapshot).text;
  };
  const QJsonArray none;
  const QJsonArray x{1.0, 0.0, 0.0};
  const QJsonArray y{0.0, 1.0, 0.0};
  const QJsonArray z{0.0, 0.0, 1.0};

  // The frame's XY: no own frame.
  CHECK_5469(text(sketchWithFrame("F1", none, none)) == QStringLiteral("On: CoordinateSystem1"));
  // The triad's X line: x along the frame's Y, y along its Z.
  CHECK_5469(text(sketchWithFrame("F1", y, z)) == QStringLiteral("On: YZ plane of CoordinateSystem1"));
  // The triad's Y line: x along the frame's X, y along its Z.
  CHECK_5469(text(sketchWithFrame("F1", x, z)) == QStringLiteral("On: XZ plane of CoordinateSystem1"));
  // Another own frame (an older upright turn) names the coordinate system
  // alone.
  CHECK_5469(text(sketchWithFrame("F1", QJsonArray{0.0, -1.0, 0.0}, x)) == QStringLiteral("On: CoordinateSystem1"));
  // A construction plane's sketch with the same frame: the plane's name.
  CHECK_5469(text(sketchWithFrame("F2", y, z)) == QStringLiteral("On: Plane1"));
  return failures5469;
}
MITCAD_UNIT_TEST(sketchPlaneTextCoordinateSystemTests);
