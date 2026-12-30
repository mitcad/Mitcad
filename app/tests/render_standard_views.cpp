// SPDX-License-Identifier: MIT
// The standard views fitted to the bodies (mitcad#5432,
// render::fittedCamera and render::standardViewAxes): moved out of
// mitcad-cli render so that the Render workspace's Render All Shots shares
// them, and giving `mitcad-cli render --view` the cameras it gave before:
// along the View menu's directions, the eye four bounding-sphere radii from
// the box's centre, orthographic, half the height the radius with a 5 %
// margin (a portrait image fits the width), about the origin with a radius
// of 50 mm when there is no box. And which bodies an image of a design in
// several groups is rendered about (render::frameGroup, mitcad#7852), and the
// place that render is made about where they are far from the design's origin
// (render::originOf, mitcad#7853).
#include "UnitTests.hpp"
#include "render/RenderBatch.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>

#include <BRepPrimAPI_MakeBox.hxx>
#include <Bnd_Box.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "render_standard_views.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool sameAs(double a, double b) { return std::abs(a - b) < 1e-9 * std::max(1.0, std::abs(b)); }

bool sameAs(const std::array<double, 3>& a, const std::array<double, 3>& b) {
  return sameAs(a[0], b[0]) && sameAs(a[1], b[1]) && sameAs(a[2], b[2]);
}

// Two 10 mm parts 2 m above each other in a portrait image of the lower one:
// the upper one counts when the image shows it, which its height decides.
void frameGroupTests() {
  using mitcad::render::Camera;
  using mitcad::render::frameGroup;
  const std::vector<Bnd_Box> groups = {Bnd_Box(gp_Pnt(0, 0, 0), gp_Pnt(10, 10, 10)),
                                       Bnd_Box(gp_Pnt(0, 0, 2000), gp_Pnt(10, 10, 2010))};
  const QSize size(1000, 2000);
  for (const bool perspective : {false, true}) {
    Camera camera;
    camera.eye = {5, -5000, 0};
    camera.target = {5, 0, 0};
    camera.perspective = perspective;
    camera.aspect = 0.5;
    camera.halfHeight = 1900.0;
    Camera one = camera;
    frameGroup(one, size, groups);
    CHECK(one.bounds && sameAs(one.bounds->low, {0, 0, 0}) && sameAs(one.bounds->high, {10, 10, 10}));
    CHECK(sameAs(one.eye, camera.eye) && sameAs(one.target, camera.target));
    Camera both = camera;
    both.halfHeight = 2100.0;
    frameGroup(both, size, groups);
    CHECK(both.bounds && sameAs(both.bounds->high, {10, 10, 2010}));
    frameGroup(camera, size, {groups.front()});
    CHECK(!camera.bounds); // one group: as ever
  }
}

std::array<double, 3> vectorOf(const QJsonValue& value) {
  const QJsonArray array = value.toArray();
  return {array.at(0).toDouble(), array.at(1).toDouble(), array.at(2).toDouble()};
}

// A 10 mm cube far from the design's origin, placed there or modelled there:
// as the worker gets it, in floats, its corners are 5 mm about the origin of
// the render; the camera, the ground and the lights moved with it. Near the
// design's origin nothing is moved.
void farOriginTests() {
  using namespace mitcad::render;
  gp_Trsf away;
  away.SetTranslation(gp_Vec(2.6e10, 0, 0));
  SceneBody placed;
  placed.name = "placed";
  placed.shape = BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape();
  placed.placement = away;
  SceneBody modelled;
  modelled.name = "modelled";
  modelled.shape = BRepPrimAPI_MakeBox(gp_Pnt(0, 1.0e8, 0), 10.0, 10.0, 10.0).Shape();
  for (const SceneBody& body : {placed, modelled}) {
    const SceneUpdate scene = sceneOf({body});
    const Origin origin = originOf(Camera(), sceneBox(scene));
    CHECK(std::abs(origin[0] + origin[1] - (body.name == "placed" ? 2.6e10 : 1.0e8) - 10.0) < 1e-3);
    const QJsonArray sent = sceneCommand(scene, QString(), origin)
                                .value(QStringLiteral("bodies"))
                                .toArray()
                                .at(0)
                                .toObject()
                                .value(QStringLiteral("transform"))
                                .toArray();
    CHECK(sent.size() == 12);
    double low = 1e9;
    double high = -1e9;
    const std::vector<float>& positions = scene.meshes.front().second.positions;
    for (std::size_t i = 0; i < positions.size(); ++i) {
      // Neither cube is turned.
      const float at = positions[i] + static_cast<float>(sent.at(static_cast<int>(i % 3) * 4 + 3).toDouble());
      low = std::min(low, static_cast<double>(at));
      high = std::max(high, static_cast<double>(at));
    }
    CHECK(std::abs(low + 5.0) < 1e-3 && std::abs(high - 5.0) < 1e-3);
  }

  const Origin origin{2.6e10, 0.0, 100.0};
  Camera camera;
  camera.eye = {2.6e10, -50.0, 100.0};
  camera.target = {2.6e10, 0.0, 100.0};
  camera.bounds = ViewBounds{{2.6e10 - 5.0, -5.0, 95.0}, {2.6e10 + 5.0, 5.0, 105.0}};
  CHECK(sameAs(originOf(camera, Bnd_Box()), origin));
  const QJsonObject view = viewAbout(finalView(camera, QSize(100, 100)), origin);
  CHECK(sameAs(vectorOf(view.value(QStringLiteral("eye"))), {0.0, -50.0, 0.0}));
  CHECK(sameAs(vectorOf(view.value(QStringLiteral("target"))), {0.0, 0.0, 0.0}));
  CHECK(sameAs(vectorOf(view.value(QStringLiteral("bounds")).toObject().value(QStringLiteral("max"))), {5.0, 5.0, 5.0}));

  const QJsonArray position{2.6e10, 0.0, 300.0};
  const QJsonObject settings{
      {QStringLiteral("ground"), QJsonObject{{QStringLiteral("height"), 90.0}}},
      {QStringLiteral("lights"),
       QJsonArray{QJsonObject{{QStringLiteral("space"), QStringLiteral("world")}, {QStringLiteral("position"), position}},
                  QJsonObject{{QStringLiteral("space"), QStringLiteral("camera")}, {QStringLiteral("position"), position}}}}};
  const QJsonObject moved = environmentAbout(settings, origin);
  CHECK(sameAs(moved.value(QStringLiteral("ground")).toObject().value(QStringLiteral("height")).toDouble(), -10.0));
  const QJsonArray lights = moved.value(QStringLiteral("lights")).toArray();
  CHECK(sameAs(vectorOf(lights.at(0).toObject().value(QStringLiteral("position"))), {0.0, 0.0, 200.0}));
  CHECK(sameAs(vectorOf(lights.at(1).toObject().value(QStringLiteral("position"))), {2.6e10, 0.0, 300.0}));

  const Origin none = originOf(Camera(), Bnd_Box(gp_Pnt(0, 0, 0), gp_Pnt(5000, 10, 10)));
  CHECK(none == Origin{});
  CHECK(environmentAbout(settings, none) == settings);
}

} // namespace

int renderStandardViewsTests() {
  failures = 0;
  using mitcad::render::Camera;
  using mitcad::render::fittedCamera;
  using mitcad::render::standardViewAxes;

  // The View menu's directions (from the eye to the design) and ups.
  gp_Dir direction;
  gp_Dir up;
  CHECK(standardViewAxes(QStringLiteral("front"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(0, 1, 0), 1e-12) && up.IsEqual(gp_Dir(0, 0, 1), 1e-12));
  CHECK(standardViewAxes(QStringLiteral("back"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(0, -1, 0), 1e-12) && up.IsEqual(gp_Dir(0, 0, 1), 1e-12));
  CHECK(standardViewAxes(QStringLiteral("left"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(1, 0, 0), 1e-12) && up.IsEqual(gp_Dir(0, 0, 1), 1e-12));
  CHECK(standardViewAxes(QStringLiteral("right"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(-1, 0, 0), 1e-12) && up.IsEqual(gp_Dir(0, 0, 1), 1e-12));
  CHECK(standardViewAxes(QStringLiteral("top"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(0, 0, -1), 1e-12) && up.IsEqual(gp_Dir(0, 1, 0), 1e-12));
  CHECK(standardViewAxes(QStringLiteral("bottom"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(0, 0, 1), 1e-12) && up.IsEqual(gp_Dir(0, -1, 0), 1e-12));
  CHECK(standardViewAxes(QStringLiteral("iso"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(-1, 1, -1), 1e-12) && up.IsEqual(gp_Dir(0, 0, 1), 1e-12));
  CHECK(!standardViewAxes(QStringLiteral("Front"), direction, up));
  CHECK(!standardViewAxes(QStringLiteral("home"), direction, up));

  // A box of 60 x 80 x 0 mm about (10, 20, 5): radius 50 mm.
  Bnd_Box box;
  box.Update(-20.0, -20.0, 5.0, 40.0, 60.0, 5.0);
  box.SetGap(0.0);
  const double radius = std::sqrt(box.SquareExtent()) / 2.0;
  CHECK(sameAs(radius, 50.0));
  standardViewAxes(QStringLiteral("front"), direction, up);
  const Camera front = fittedCamera(direction, up, box, 16.0 / 9.0);
  CHECK(sameAs(front.target, {10.0, 20.0, 5.0}));
  CHECK(sameAs(front.eye, {10.0, 20.0 - 200.0, 5.0}));
  CHECK(sameAs(front.up, {0.0, 0.0, 1.0}));
  CHECK(!front.perspective);
  CHECK(sameAs(front.aspect, 16.0 / 9.0));
  CHECK(sameAs(front.halfHeight, 50.0 * 1.05));
  // Top: from above, Y up on the image.
  standardViewAxes(QStringLiteral("top"), direction, up);
  const Camera top = fittedCamera(direction, up, box, 1.0);
  CHECK(sameAs(top.eye, {10.0, 20.0, 5.0 + 200.0}));
  CHECK(sameAs(top.up, {0.0, 1.0, 0.0}));
  // A portrait image fits the width.
  const Camera portrait = fittedCamera(direction, up, box, 0.5);
  CHECK(sameAs(portrait.halfHeight, 50.0 * 1.05 * 2.0));
  // The isometric view: along the normalized diagonal.
  standardViewAxes(QStringLiteral("iso"), direction, up);
  const Camera iso = fittedCamera(direction, up, box, 1.0);
  const double step = 200.0 / std::sqrt(3.0);
  CHECK(sameAs(iso.eye, {10.0 + step, 20.0 - step, 5.0 + step}));
  // No box: about the origin, radius 50 mm.
  standardViewAxes(QStringLiteral("right"), direction, up);
  const Camera empty = fittedCamera(direction, up, Bnd_Box(), 1.0);
  CHECK(sameAs(empty.target, {0.0, 0.0, 0.0}));
  CHECK(sameAs(empty.eye, {200.0, 0.0, 0.0}));
  CHECK(sameAs(empty.halfHeight, 50.0 * 1.05));
  frameGroupTests();
  farOriginTests();
  return failures;
}
MITCAD_UNIT_TEST(renderStandardViewsTests);
