// SPDX-License-Identifier: MIT
// Offset Face and Press Pull (Continue: Offset) of a stepped bore's
// cylindrical land, through the model and the real kernel (mitcad#4617,
// a follow-up report: "the offset produced no solid" for 0.375 mm with
// Tangent Chain on or off).
//
// The part: a bush 60 across and 120 long about the Y axis, its bore 36
// across over 25 at each end (the lands), narrowing by a 45-degree taper
// 3 long to 30 across between them. Built two ways:
//   revolved: one Revolve of the bush's half section (F1, F2);
//   cut:      a Revolve of the full section (F1, F2), the bore's half
//             section revolved as a cut (F3, F4).
// Optionally threaded as reported: an M40x3-6H cosmetic Thread 20 long
// on each land (Modeled off, not full length, offset 0, no chamfer, no
// undercut). Press Pull with Continue set to Offset and Offset Face both
// add the same `offset_face` feature (app/commands/FilletCommands.cpp
// pressPullCommand, app/commands/FaceCommands.cpp offsetFaceCommand), so
// one feature definition stands for both commands; Tangent Chain on or
// off as `tangent_chain`.
//
// Parts (one ctest each): <revolved|cut>_<plain|threaded>_<alone|chain>.
// Each moves the lower land by -0.375 mm (into the material: the bore
// grows to 36.75) and by +0.375 mm (out of it: the bore shrinks to 35.25)
// and checks, each on a fresh document:
// - the cosmetic threads leave the body as it was (the same volume) and
//   the land keeps its names (no thread metadata in the geometry, the
//   same face identity);
// - the offset adds without an error one valid solid;
// - every face named as the land is a cylinder about Y of radius
//   18 - distance from Y = 0 to 25 + distance, where it meets the taper;
// - the lower taper stays on its cone (45 degrees, its wide end now at
//   that radius and height), the upper land and taper are untouched;
// - the body's volume changes by the ring the land sweeps and the piece of
//   the taper's cone it gains or loses.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_stepped_bore_offset.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;
constexpr double kOuter = 30.0;   // the bush's radius
constexpr double kLength = 120.0; // along Y
constexpr double kLand = 18.0;    // the lands' radius (36 across)
constexpr double kMiddle = 15.0;  // the narrow bore's radius
constexpr double kLandLength = 25.0;
constexpr double kTaper = kLand - kMiddle; // the taper's length along Y (45 degrees)
constexpr double kStep = 0.375;            // the offset asked for
// How near a radius or a height is to the one expected (mm).
constexpr double kNear = 1.0e-4;

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command failed: %s\n  %s\n", json.c_str(), error.what());
    ++failures;
    return {};
  }
}

// Adds the feature; true when it built without an error.
bool added(mitcad::Document& document, const std::string& step, const std::string& def) {
  const std::string result = run(document, R"({"cmd": "add_feature", "def": )" + def + "}");
  const bool ok = contains(result, R"("error":null)");
  if (!ok) {
    std::fprintf(stderr, "%s failed: %s\n", step.c_str(), result.c_str());
  }
  return ok;
}

// The sketch's first region (the profiles query's `region`).
std::string first_region(mitcad::Document& document, const char* sketch) {
  std::string result;
  try {
    result = std::string(document.query(std::string(R"({"query": "profiles", "sketch": ")") + sketch + "\"}"));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "the profiles query failed: %s\n", error.what());
    ++failures;
    return {};
  }
  const std::string key = R"("region":")";
  const std::size_t at = result.find(key);
  if (at == std::string::npos) {
    std::fprintf(stderr, "sketch %s has no region: %s\n", sketch, result.c_str());
    ++failures;
    return {};
  }
  const std::size_t from = at + key.size();
  return result.substr(from, result.find('"', from) - from);
}

// A closed polygon sketch on XY (x the radius, y along the axis): points
// p1..pn and lines c(n+1)..c(2n) from each point to the next (curves,
// points and texts share one id numbering).
std::string polygon_sketch(const std::vector<std::pair<double, double>>& points) {
  std::string entities;
  const std::size_t n = points.size();
  for (std::size_t i = 0; i < n; ++i) {
    entities += (i == 0 ? "" : ", ") + std::string(R"({"type": "point", "at": [)") +
                std::to_string(points[i].first) + ", " + std::to_string(points[i].second) + R"(], "id": "p)" +
                std::to_string(i + 1) + R"("})";
  }
  for (std::size_t i = 0; i < n; ++i) {
    entities += R"(, {"type": "line", "id": "c)" + std::to_string(n + i + 1) + R"(", "start": "p)" +
                std::to_string(i + 1) + R"(", "end": "p)" + std::to_string((i + 1) % n + 1) + R"("})";
  }
  return R"({"type": "sketch", "plane": "xy", "entities": [)" + entities + "]}";
}

std::string revolve(const char* sketch, const std::string& region, const char* operation) {
  return R"({"type": "revolve", "profiles": [{"sketch": ")" + std::string(sketch) + R"(", "region": ")" + region +
         R"("}], "axis": "y", "extent": {"type": "full"}, "operation": ")" + operation + R"("})";
}

// The bore's profile from the lower end up (x the radius, y along Y).
std::vector<std::pair<double, double>> bore_profile() {
  return {{kLand, 0.0},
          {kLand, kLandLength},
          {kMiddle, kLandLength + kTaper},
          {kMiddle, kLength - kLandLength - kTaper},
          {kLand, kLength - kLandLength},
          {kLand, kLength}};
}

// The bush with its stepped bore as body F2.b0: revolved from its half
// section, or cut from a full one.
bool bush(mitcad::Document& document, bool cut) {
  if (!cut) {
    std::vector<std::pair<double, double>> section = {{kOuter, 0.0}, {kOuter, kLength}};
    std::vector<std::pair<double, double>> bore = bore_profile();
    section.insert(section.end(), bore.rbegin(), bore.rend());
    if (!added(document, "the sketch", polygon_sketch(section))) {
      return false;
    }
    return added(document, "the revolve", revolve("F1", first_region(document, "F1"), "new_body"));
  }
  if (!added(document, "the full sketch",
             polygon_sketch({{0.0, 0.0}, {kOuter, 0.0}, {kOuter, kLength}, {0.0, kLength}})) ||
      !added(document, "the full revolve", revolve("F1", first_region(document, "F1"), "new_body"))) {
    return false;
  }
  std::vector<std::pair<double, double>> bore = {{0.0, 0.0}};
  const std::vector<std::pair<double, double>> walls = bore_profile();
  bore.insert(bore.end(), walls.begin(), walls.end());
  bore.emplace_back(0.0, kLength);
  return added(document, "the bore's sketch", polygon_sketch(bore)) &&
         added(document, "the bore's cut", revolve("F3", first_region(document, "F3"), "cut"));
}

// A face's tight bounds along Y: {lowest, highest}.
std::pair<double, double> y_range(const mitcad::geometry::Shape& body, int face) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(body.face(face), box, false, false);
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return {y0, y1};
}

bool along_y(const gp_Ax1& axis) {
  return axis.Direction().IsParallel(gp_Dir(0.0, 1.0, 0.0), 1.0e-9) &&
         std::hypot(axis.Location().X(), axis.Location().Z()) < kNear;
}

// The faces of the body on a cylinder about Y of radius `radius` that lie
// between `from` and `to` along Y.
std::vector<int> cylinders(const mitcad::geometry::Shape& body, double radius, double from, double to) {
  std::vector<int> found;
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() != GeomAbs_Cylinder || !along_y(surface.Cylinder().Axis()) ||
        std::abs(surface.Cylinder().Radius() - radius) > kNear) {
      continue;
    }
    const auto [y0, y1] = y_range(body, f);
    if (y0 > from - kNear && y1 < to + kNear) {
      found.push_back(f);
    }
  }
  return found;
}

// The faces of the body on a cone about Y that lie between `from` and `to`.
std::vector<int> cones(const mitcad::geometry::Shape& body, double from, double to) {
  std::vector<int> found;
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() != GeomAbs_Cone || !along_y(surface.Cone().Axis())) {
      continue;
    }
    const auto [y0, y1] = y_range(body, f);
    if (y0 > from - kNear && y1 < to + kNear) {
      found.push_back(f);
    }
  }
  return found;
}

// Whether one of the face's names is `name` or a piece of it (`name#k`).
bool named(const mitcad::geometry::Shape& body, int face, const std::string& name) {
  for (const std::string& own : body.face_names(face)) {
    if (own == name || own.rfind(name + "#", 0) == 0) {
      return true;
    }
  }
  return false;
}

std::vector<int> faces_named(const mitcad::geometry::Shape& body, const std::string& name) {
  std::vector<int> found;
  for (int f = 0; f < body.face_count(); ++f) {
    if (named(body, f, name)) {
      found.push_back(f);
    }
  }
  return found;
}

// The first name of the one face found; empty (a failure) otherwise.
std::string only_name(const mitcad::geometry::Shape& body, const std::vector<int>& faces, const char* what) {
  if (faces.size() != 1 || body.face_names(faces.front()).empty()) {
    std::fprintf(stderr, "%s: %zu faces found, not one named face\n", what, faces.size());
    ++failures;
    return {};
  }
  return body.face_names(faces.front()).front();
}

// Every face of the body with its surface, its extent along Y and its
// first name, for a failure's log.
void describe(const mitcad::geometry::Shape& body, const std::string& what) {
  std::fprintf(stderr, "%s: the result's %d faces:\n", what.c_str(), body.face_count());
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    double radius = 0.0;
    if (surface.GetType() == GeomAbs_Cylinder) {
      radius = surface.Cylinder().Radius();
    } else if (surface.GetType() == GeomAbs_Cone) {
      radius = surface.Cone().RefRadius();
    }
    const auto [y0, y1] = y_range(body, f);
    std::fprintf(stderr, "  face %d: surface type %d, radius %.6f, Y %.6f to %.6f, %s\n", f,
                 static_cast<int>(surface.GetType()), radius, y0, y1,
                 body.face_names(f).empty() ? "(no name)" : body.face_names(f).front().c_str());
  }
}

// The volume the body gains when the lower land (radius r, length L along
// Y up to the 45-degree taper) moves `distance` out of the material: its
// radius becomes R = r - distance and it meets the taper's cone at
// L + distance. The bore's air changes by pi (R^2 (L + d) - r^2 L) and by
// the piece of the cone between L and L + d, pi (R^3 - r^3) / 3.
double gained(double distance) {
  const double r = kLand;
  const double big_r = kLand - distance;
  const double air = kPi * (big_r * big_r * (kLandLength + distance) - r * r * kLandLength +
                            (big_r * big_r * big_r - r * r * r) / 3.0);
  return -air;
}

// A cosmetic M40x3-6H Thread 20 long on the face, from the end `location`.
std::string thread(const std::string& face, const char* location) {
  return R"({"type": "thread", "faces": [{"body": "F2.b0", "face": ")" + face +
         R"("}], "thread": {"designation": "M40x3", "class": "6H"}, "length": 20, "offset": 0, "location": ")" +
         location + R"("})";
}

void checked_result(const mitcad::geometry::Shape& result, const std::string& what, const std::string& land,
                    const std::string& taper, const std::string& upper, const std::string& upper_taper,
                    double distance, double made_volume);

void offset_land(const std::string& part, bool cut, bool threaded, bool chain, double distance) {
  const std::string what = part + " " + (distance < 0.0 ? "enlarged" : "narrowed");
  rust::Box<mitcad::Document> document = mitcad::new_document();
  CHECK(bush(*document, cut));
  const auto made = document->body_shape("F2.b0");
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const double made_volume = mitcad::geometry::volume(*made);
  const std::string land = only_name(*made, cylinders(*made, kLand, 0.0, kLandLength), "the lower land");
  const std::string upper = only_name(*made, cylinders(*made, kLand, kLength - kLandLength, kLength), "the upper land");
  const std::string taper = only_name(*made, cones(*made, kLandLength, kLandLength + kTaper), "the lower taper");
  const std::string upper_taper =
      only_name(*made, cones(*made, kLength - kLandLength - kTaper, kLength - kLandLength), "the upper taper");
  if (land.empty() || upper.empty() || taper.empty() || upper_taper.empty()) {
    return;
  }
  if (threaded) {
    CHECK(added(*document, what + ": the lower thread", thread(land, "low_end")));
    CHECK(added(*document, what + ": the upper thread", thread(upper, "high_end")));
    const auto with_threads = document->body_shape("F2.b0");
    CHECK(with_threads != nullptr);
    if (!with_threads) {
      return;
    }
    // Cosmetic threads: the same body, the lands with their names.
    CHECK(std::abs(mitcad::geometry::volume(*with_threads) - made_volume) < 1.0e-6 * made_volume);
    CHECK(faces_named(*with_threads, land) == cylinders(*with_threads, kLand, 0.0, kLandLength));
    CHECK(faces_named(*with_threads, upper) == cylinders(*with_threads, kLand, kLength - kLandLength, kLength));
  }
  const std::string def = R"({"type": "offset_face", "body": "F2.b0", "faces": [")" + land +
                          R"("], "distance": )" + std::to_string(distance) +
                          (chain ? R"(, "tangent_chain": true})" : "}");
  const bool offset = added(*document, what + ": the offset", def);
  CHECK(offset);
  const auto body = document->body_shape("F2.b0");
  CHECK(body != nullptr);
  if (!offset || !body) {
    return;
  }
  const int failed_before = failures;
  checked_result(*body, what, land, taper, upper, upper_taper, distance, made_volume);
  if (failures > failed_before) {
    describe(*body, what);
  }
}

// The checks of the body after the offset of the lower land (offset_land).
void checked_result(const mitcad::geometry::Shape& result, const std::string& what, const std::string& land,
                    const std::string& taper, const std::string& upper, const std::string& upper_taper,
                    double distance, double made_volume) {
  const mitcad::geometry::Shape* const body = &result;
  int solids = 0;
  for (TopExp_Explorer it(body->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());

  // The land at its new radius, up to where it meets the taper.
  const double radius = kLand - distance;
  const double meets = kLandLength + distance;
  const std::vector<int> lands = faces_named(*body, land);
  CHECK(!lands.empty());
  for (const int f : lands) {
    const BRepAdaptor_Surface surface(body->face(f));
    const bool on = surface.GetType() == GeomAbs_Cylinder && along_y(surface.Cylinder().Axis()) &&
                    std::abs(surface.Cylinder().Radius() - radius) <= kNear;
    const auto [y0, y1] = y_range(*body, f);
    if (!on || std::abs(y0) > kNear || std::abs(y1 - meets) > kNear) {
      std::fprintf(stderr, "%s: a face of the land (type %d) spans Y %.6f to %.6f, not a cylinder of radius %.6f "
                   "from 0 to %.6f\n",
                   what.c_str(), static_cast<int>(surface.GetType()), y0, y1, radius, meets);
    }
    CHECK(on);
    CHECK(std::abs(y0) <= kNear);
    CHECK(std::abs(y1 - meets) <= kNear);
  }
  CHECK(cylinders(*body, radius, 0.0, meets) == lands);

  // The taper on its cone from the land's new end to the narrow bore.
  const std::vector<int> tapers = faces_named(*body, taper);
  CHECK(!tapers.empty());
  for (const int f : tapers) {
    const BRepAdaptor_Surface surface(body->face(f));
    CHECK(surface.GetType() == GeomAbs_Cone);
    if (surface.GetType() == GeomAbs_Cone) {
      CHECK(along_y(surface.Cone().Axis()));
      CHECK(std::abs(std::abs(surface.Cone().SemiAngle()) - kPi / 4.0) < 1.0e-9);
      // Its apex stays where it was: the taper's line reaches the axis at
      // Y = L + r.
      CHECK(std::abs(surface.Cone().Apex().Y() - (kLandLength + kLand)) < kNear);
    }
    const auto [y0, y1] = y_range(*body, f);
    CHECK(std::abs(y0 - meets) <= kNear);
    CHECK(std::abs(y1 - (kLandLength + kTaper)) <= kNear);
  }

  // The other end as it was.
  CHECK(faces_named(*body, upper) == cylinders(*body, kLand, kLength - kLandLength, kLength));
  CHECK(!faces_named(*body, upper).empty());
  CHECK(faces_named(*body, upper_taper) == cones(*body, kLength - kLandLength - kTaper, kLength - kLandLength));

  const double volume = mitcad::geometry::volume(*body);
  const double expected = made_volume + gained(distance);
  std::printf("%s: bush %.6f mm3, offset %.6f mm3, expected %.6f mm3\n", what.c_str(), made_volume, volume, expected);
  CHECK(std::abs(volume - expected) < 1.0e-6 * made_volume);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(stepped_bore_offset) {
  const std::string part = argc > 1 ? argv[1] : "";
  bool known = false;
  for (const bool cut : {false, true}) {
    for (const bool threaded : {false, true}) {
      for (const bool chain : {false, true}) {
        const std::string name = std::string(cut ? "cut" : "revolved") + (threaded ? "_threaded" : "_plain") +
                                 (chain ? "_chain" : "_alone");
        if (name != part) {
          continue;
        }
        known = true;
        offset_land(name, cut, threaded, chain, -kStep);
        offset_land(name, cut, threaded, chain, kStep);
      }
    }
  }
  if (!known) {
    std::fprintf(stderr, "usage: stepped_bore_offset <revolved|cut>_<plain|threaded>_<alone|chain>\n");
    return 2;
  }
  return failures == 0 ? 0 : 1;
}
