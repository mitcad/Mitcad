// SPDX-License-Identifier: MIT
// The 3D mouse's Orbit center Selection (mitcad#4007, GitHub
// mitcad/Mitcad#1359, view/SpaceMouseOrbitCenter.hpp): one selected point
// is the centre itself; a face's, an edge's or a body's box gives its
// middle; several picks give the middle of their combined box (a point
// among them as a point); nothing usable (no pick, a box that is not
// finite) gives none, and Object mode then turns about the model's middle.
// Which kinds take part: faces, edges, points, bodies, components and
// sketch curves, not planes, axes, profiles, sketches or features. And the
// setting's names, default and save.
#include "UnitTests.hpp"

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <limits>
#include <optional>
#include <vector>

#include <QSettings>
#include <QString>
#include <QTemporaryDir>

#include <gp_Pnt.hxx>

#include "framework/Selection.hpp"
#include "view/SpaceMouseNavigation.hpp"
#include "view/SpaceMouseOrbitCenter.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "space_mouse_orbit_center.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

using mitcad::SpaceMouseOrbitPick;
using mitcad::SpaceMouseSelectionCenter;

SpaceMouseOrbitPick point(double x, double y, double z) {
  SpaceMouseOrbitPick pick;
  pick.point = true;
  pick.low = gp_Pnt(x, y, z);
  pick.high = pick.low;
  return pick;
}

SpaceMouseOrbitPick box(const gp_Pnt& low, const gp_Pnt& high) {
  SpaceMouseOrbitPick pick;
  pick.low = low;
  pick.high = high;
  return pick;
}

bool at(const std::optional<SpaceMouseSelectionCenter>& center, double x, double y, double z) {
  return center && center->center.Distance(gp_Pnt(x, y, z)) < 1e-9;
}

void centerTests() {
  using mitcad::spaceMouseSelectionCenter;
  // Nothing selected with a place: none (the model's middle then).
  CHECK(!spaceMouseSelectionCenter({}));
  // One point, away from the middle of anything: itself.
  const auto corner = spaceMouseSelectionCenter({point(200.0, 0.0, 40.0)});
  CHECK(at(corner, 200.0, 0.0, 40.0) && corner->point && corner->picks == 1);
  // A face's box (a placed occurrence's top, 150..170 x 150..170 at z 50):
  // its middle, not a point.
  const auto face = spaceMouseSelectionCenter({box(gp_Pnt(150.0, 150.0, 50.0), gp_Pnt(170.0, 170.0, 50.0))});
  CHECK(at(face, 160.0, 160.0, 50.0) && !face->point && face->picks == 1);
  // An edge along Y at x 200, z 40.
  const auto edge = spaceMouseSelectionCenter({box(gp_Pnt(200.0, 0.0, 40.0), gp_Pnt(200.0, 200.0, 40.0))});
  CHECK(at(edge, 200.0, 100.0, 40.0));
  // A body's box given with its corners the other way round.
  const auto body = spaceMouseSelectionCenter({box(gp_Pnt(170.0, 170.0, 50.0), gp_Pnt(150.0, 150.0, 40.0))});
  CHECK(at(body, 160.0, 160.0, 45.0));
  // Several picks: the middle of their combined box, a point among them
  // as a point (not used as it is).
  const auto several =
      spaceMouseSelectionCenter({point(200.0, 0.0, 40.0), box(gp_Pnt(150.0, 150.0, 50.0), gp_Pnt(170.0, 170.0, 50.0))});
  CHECK(at(several, 175.0, 85.0, 45.0) && !several->point && several->picks == 2);
  const auto twoPoints = spaceMouseSelectionCenter({point(0.0, 0.0, 0.0), point(10.0, 20.0, 30.0)});
  CHECK(at(twoPoints, 5.0, 10.0, 15.0) && !twoPoints->point && twoPoints->picks == 2);
  // A pick that is not finite takes no part; with nothing else, none.
  const double nan = std::numeric_limits<double>::quiet_NaN();
  const double inf = std::numeric_limits<double>::infinity();
  CHECK(!spaceMouseSelectionCenter({box(gp_Pnt(nan, 0.0, 0.0), gp_Pnt(1.0, 1.0, 1.0))}));
  const auto kept = spaceMouseSelectionCenter({box(gp_Pnt(-inf, 0.0, 0.0), gp_Pnt(1.0, 1.0, 1.0)), point(4.0, 5.0, 6.0)});
  CHECK(at(kept, 4.0, 5.0, 6.0) && kept->point && kept->picks == 1);
}

void kindTests() {
  using mitcad::SelectKind;
  using mitcad::spaceMouseOrbitPickable;
  for (const SelectKind kind : {SelectKind::Face, SelectKind::Edge, SelectKind::Vertex, SelectKind::Body,
                                SelectKind::Component, SelectKind::SketchCurve, SelectKind::SketchPoint,
                                SelectKind::Point}) {
    CHECK(spaceMouseOrbitPickable(kind));
  }
  for (const SelectKind kind : {SelectKind::None, SelectKind::Plane, SelectKind::Axis, SelectKind::Profile,
                                SelectKind::Sketch, SelectKind::Feature, SelectKind::SketchConstraint,
                                SelectKind::SketchDimension}) {
    CHECK(!spaceMouseOrbitPickable(kind));
  }
}

void settingTests() {
  using namespace mitcad;
  CHECK(SpaceMouseSettings().orbitCenter == SpaceMouseOrbitCenter::Model);
  for (const SpaceMouseOrbitCenter center : {SpaceMouseOrbitCenter::Model, SpaceMouseOrbitCenter::Selection}) {
    CHECK(spaceMouseOrbitCenterFromId(QLatin1String(spaceMouseOrbitCenterId(center))) == center);
  }
  CHECK(spaceMouseOrbitCenterFromId(QStringLiteral("somewhere")) == SpaceMouseOrbitCenter::Model);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  if (!directory.isValid()) {
    return;
  }
  QSettings store(directory.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);
  SpaceMouseSettings loaded;
  loadSpaceMouseSettings(store, loaded);
  CHECK(loaded.orbitCenter == SpaceMouseOrbitCenter::Model); // settings from before it
  SpaceMouseSettings chosen;
  chosen.orbitCenter = SpaceMouseOrbitCenter::Selection;
  saveSpaceMouseSettings(store, chosen);
  CHECK(store.value(QStringLiteral("view/spaceMouseOrbitCenter")).toString() == QStringLiteral("selection"));
  loadSpaceMouseSettings(store, loaded);
  CHECK(loaded.orbitCenter == SpaceMouseOrbitCenter::Selection && loaded.mode == SpaceMouseMode::Object);
}

} // namespace

int spaceMouseOrbitCenterTests() {
  centerTests();
  kindTests();
  settingTests();
  return failures;
}
MITCAD_UNIT_TEST(spaceMouseOrbitCenterTests);
