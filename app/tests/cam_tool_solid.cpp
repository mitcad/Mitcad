// SPDX-License-Identifier: MIT
// Simulate's tool as solids (cam/CamToolSolid.hpp, S4a): a milling tool's
// flutes and shank apart with its holder of the holder library above the
// stick-out (or the spindle nose), the holder left out when asked, a lathe
// tool's insert and holder as slabs, a polygon that is not convex
// triangulated whole, a holder of the user's own drawn from its mesh
// (TL6b), and the log's words.
#include "UnitTests.hpp"
#include "cam/CamToolSolid.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_tool_solid.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::cam::SolidPart;
using mitcad::cam::ToolSolid;

QJsonArray pts(std::initializer_list<std::pair<double, double>> list) {
  QJsonArray out;
  for (const auto& [a, b] : list) {
    out.append(QJsonArray{a, b});
  }
  return out;
}

// The lowest and highest Z of a part's vertices, and the largest
// distance from the Z axis.
struct Range {
  double low = 1e9;
  double high = -1e9;
  double radius = 0.0;
};
Range range(const SolidPart& part) {
  Range r;
  for (int v = 0; v < part.vertices(); ++v) {
    const auto k = static_cast<std::size_t>(v) * 3;
    r.low = std::min(r.low, static_cast<double>(part.points[k + 2]));
    r.high = std::max(r.high, static_cast<double>(part.points[k + 2]));
    r.radius = std::max(r.radius, static_cast<double>(std::hypot(part.points[k], part.points[k + 1])));
  }
  return r;
}

bool near(double a, double b) { return std::abs(a - b) < 1e-4; }

// A 10 mm flat end mill, flutes 22, stick-out 40, in a BT40-ER32-70.
QJsonObject mill(bool withHolder) {
  QJsonObject body{{"kind", "mill"},
                   {"profile", pts({{0, 0}, {5, 0}, {5, 40}, {0, 40}})},
                   {"flute_length", 22.0},
                   {"stick_out", 40.0}};
  if (withHolder) {
    body.insert("holder", QJsonObject{{"name", "BT40-ER32-70"},
                                      {"profile", pts({{0, 0}, {25, 0}, {25, 36.5}, {31.5, 43}, {31.5, 70}, {0, 70}})}});
  } else {
    body.insert("spindle", QJsonObject{{"diameter", 100.0}, {"length", 80.0}});
  }
  return body;
}

void millTests() {
  const ToolSolid solid = mitcad::cam::toolSolid(mill(true), true);
  CHECK(solid.parts.size() == 3);
  CHECK(solid.parts[0].kind == SolidPart::Kind::Flutes);
  CHECK(solid.parts[1].kind == SolidPart::Kind::Shank);
  CHECK(solid.parts[2].kind == SolidPart::Kind::Holder);
  const Range flutes = range(solid.parts[0]);
  CHECK(near(flutes.low, 0.0) && near(flutes.high, 22.0) && near(flutes.radius, 5.0));
  const Range shank = range(solid.parts[1]);
  CHECK(near(shank.low, 22.0) && near(shank.high, 40.0));
  const Range holder = range(solid.parts[2]);
  CHECK(near(holder.low, 40.0) && near(holder.high, 110.0) && near(holder.radius, 31.5));
  CHECK(solid.log(QStringLiteral("Pocket 1")) ==
        QStringLiteral("CAM tool solid: Pocket 1: mill, flutes, shank, holder (BT40-ER32-70), %1 triangles")
            .arg(solid.triangleCount()));

  // Without a library holder: the spindle nose above the stick-out.
  const ToolSolid nose = mitcad::cam::toolSolid(mill(false), true);
  CHECK(nose.parts.size() == 3 && nose.parts[2].kind == SolidPart::Kind::Spindle);
  const Range spindle = range(nose.parts[2]);
  CHECK(near(spindle.low, 40.0) && near(spindle.high, 120.0) && near(spindle.radius, 50.0));

  // The holder left out: the cutter alone.
  CHECK(mitcad::cam::toolSolid(mill(true), false).parts.size() == 2);
  // No body (a grooving tool's null): nothing.
  CHECK(mitcad::cam::toolSolid(QJsonObject{}, true).empty());
  CHECK(mitcad::cam::toolSolid(QJsonObject{}, true).log(QStringLiteral("Groove 1")) ==
        QStringLiteral("CAM tool solid: Groove 1: none"));
}

void latheTests() {
  const QJsonObject body{{"kind", "turn"},
                         {"outline", QJsonObject{{"insert", pts({{0, 0}, {6, 0}, {6, 6}, {0, 6}})},
                                                 {"holder", pts({{6, 0}, {30, 0}, {30, 25}, {6, 25}})}}},
                         {"inside", false},
                         {"thickness", 4.76},
                         {"holder_size", 25.0}};
  const ToolSolid solid = mitcad::cam::toolSolid(body, true);
  CHECK(solid.parts.size() == 2);
  CHECK(solid.parts[0].kind == SolidPart::Kind::Insert);
  CHECK(solid.parts[1].kind == SolidPart::Kind::LatheHolder);
  // A square slab: two faces of two triangles and four sides of two.
  CHECK(solid.parts[0].triangleCount() == 12);
  // Its depth along Y: the insert's thickness.
  double low = 1e9;
  double high = -1e9;
  for (int v = 0; v < solid.parts[0].vertices(); ++v) {
    low = std::min(low, static_cast<double>(solid.parts[0].points[static_cast<std::size_t>(v) * 3 + 1]));
    high = std::max(high, static_cast<double>(solid.parts[0].points[static_cast<std::size_t>(v) * 3 + 1]));
  }
  CHECK(near(high - low, 4.76));
  // The holder hidden: the insert alone (as ECAM can show it).
  const ToolSolid insert = mitcad::cam::toolSolid(body, false);
  CHECK(insert.parts.size() == 1 && insert.parts[0].kind == SolidPart::Kind::Insert);
}

void polygonTests() {
  // An L of six corners, clockwise: n - 2 triangles on each face.
  const SolidPart l = mitcad::cam::extrudedPart({{0, 0}, {0, 2}, {1, 2}, {1, 1}, {2, 1}, {2, 0}}, 1.0);
  CHECK(l.triangleCount() == 2 * 4 + 6 * 2);
  // Every side normal points away from the L's inside: the edge on X = 0
  // outward along -X.
  bool outward = false;
  for (int v = 0; v < l.vertices(); ++v) {
    const auto k = static_cast<std::size_t>(v) * 3;
    if (near(l.points[k], 0.0) && near(l.normals[k], -1.0)) {
      outward = true;
    }
  }
  CHECK(outward);
  // A point repeated, inside the outline and closing it, makes no side:
  // the same L, every vertex with a normal.
  const SolidPart repeated =
      mitcad::cam::extrudedPart({{0, 0}, {0, 2}, {0, 2}, {1, 2}, {1, 1}, {2, 1}, {2, 0}, {0, 0}, {0, 0}}, 1.0);
  CHECK(repeated.triangleCount() == l.triangleCount());
  bool normals = !repeated.normals.empty();
  for (std::size_t k = 0; k + 2 < repeated.normals.size(); k += 3) {
    normals = normals && std::hypot(repeated.normals[k], repeated.normals[k + 1], repeated.normals[k + 2]) > 0.99f;
  }
  CHECK(normals);
}

void ownHolderTests() {
  // A holder of the user's own (TL6b): a square 20 mm across, 30 high, as a
  // mesh of two triangles per side sharing its corners; the outline too.
  QJsonArray vertices;
  for (const double h : {0.0, 30.0}) {
    for (const auto& [x, y] : {std::pair{10.0, 10.0}, {-10.0, 10.0}, {-10.0, -10.0}, {10.0, -10.0}}) {
      vertices.append(x);
      vertices.append(y);
      vertices.append(h);
    }
  }
  QJsonArray triangles;
  for (int k = 0; k < 4; ++k) {
    const int a = k;
    const int b = (k + 1) % 4;
    for (const int i : {a, b, b + 4, a, b + 4, a + 4}) {
      triangles.append(i);
    }
  }
  QJsonObject body = mill(true);
  body.insert("holder", QJsonObject{{"name", "Square"},
                                    {"own", true},
                                    {"profile", pts({{0, 0}, {14.2, 0}, {14.2, 30}, {0, 30}})},
                                    {"mesh", QJsonObject{{"vertices", vertices}, {"triangles", triangles}}}});
  const ToolSolid solid = mitcad::cam::toolSolid(body, true);
  CHECK(solid.parts.size() == 3 && solid.parts[2].kind == SolidPart::Kind::Holder);
  CHECK(solid.parts[2].triangleCount() == 8);
  const Range holder = range(solid.parts[2]);
  CHECK(near(holder.low, 40.0) && near(holder.high, 70.0) && near(holder.radius, std::hypot(10.0, 10.0)));
  // The shared corners' normals point out, between their sides'.
  const SolidPart& part = solid.parts[2];
  CHECK(part.normals[0] > 0.1f && part.normals[1] > 0.1f && near(part.normals[2], 0.0));
  CHECK(solid.log(QStringLiteral("Face 1")).contains(QStringLiteral("holder (Square), ")));
  // A mesh that cannot be read: its outline instead.
  body.insert("holder", QJsonObject{{"name", "Square"},
                                    {"profile", pts({{0, 0}, {14.2, 0}, {14.2, 30}, {0, 30}})},
                                    {"mesh", QJsonObject{{"vertices", vertices}, {"triangles", QJsonArray{0, 1, 99}}}}});
  const Range outline = range(mitcad::cam::toolSolid(body, true).parts[2]);
  CHECK(near(outline.radius, 14.2));
}

} // namespace

int camToolSolidTests() {
  failures = 0;
  millTests();
  latheTests();
  polygonTests();
  ownHolderTests();
  return failures;
}
MITCAD_UNIT_TEST(camToolSolidTests);
