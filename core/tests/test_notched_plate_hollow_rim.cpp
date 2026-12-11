// SPDX-License-Identifier: MIT
// The stress corpus' notched spline plate hollowed and its rim rounded, step
// by step through the model and the real kernel (mitcad#4209, after
// mitcad#3739, mitcad#4043, mitcad#4044 and mitcad#4171).
//
// The steps, with the corpus item's own numbers:
//   F1: an XY sketch with a closed fitted spline through (500, 0),
//       (379, 75.7), (0, 90), (-379, 75.7), (-500, 0), (-329, -65.7),
//       (0, -110), (329, -65.7), closing at (500, 0);
//   F2: its region extruded 1 mm as a new body;
//   F3: a cylinder of 0.48 from z = 0.5 to 1 cut from it, centred on the
//       outline 0.2401 from the closing point, its near side 1e-4 clear of it;
//   F4: Shell, 0.2 inside, the top face removed;
//   F5: Fillet of 0.1 on the rim's outer and inner edges along the outline
//       (the edges the corpus picks at (0, -110, 1) and beside the notch).
// Each step builds without an error; the hollow and the rounded hollow are
// each one valid solid; the hollow's volume is the plain plate's hollow's
// (the notch changes it by far less than 0.5 mm3), and the rounding takes
// what a full round of both rim loops takes, (1 - pi / 4) * 0.1^2 * 2 per mm of
// rim, as on the plain plate's hollow (9.0304 mm3), less the bit the notch's
// unrounded arcs leave.
//
// Where a step fails, the test runs the geometry kernel's own steps on the
// model's body before it, as geometry.port.4171 builds them (the thick solid
// by join with the top removed, -0.2, sharp joins; the rounding with the
// contours stopped at turns and carried across notches), and prints whether
// they build, so that the failure names whether the model's call differs from
// the kernel's construction or the kernel fails on the model's body.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_notched_plate_hollow_rim.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The notched plate's volume (the stress run's record) and the plain
// plate's hollow before and after the rounding (its probe without the notch).
constexpr double kNotchedVolume = 160562.198693;
constexpr double kPlainHollow = 32449.076161;
constexpr double kPlainRoundingTakes = 32449.076161 - 32440.045796;

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

// Runs a command; returns its JSON result (empty when it threw).
std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command failed: %s\n  %s\n", json.c_str(), error.what());
    ++failures;
    return {};
  }
}

// Adds the feature `def`; true when it built without an error (else the
// result is printed under `step`).
bool added(mitcad::Document& document, const char* step, const std::string& def) {
  const std::string result = run(document, R"({"cmd": "add_feature", "def": )" + def + "}");
  const bool ok = contains(result, R"("error":null)");
  if (!ok) {
    std::fprintf(stderr, "%s failed: %s\n", step, result.c_str());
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

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int solids_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool one_valid_solid(const TopoDS_Shape& shape) {
  return !shape.IsNull() && solids_of(shape) == 1 && BRepCheck_Analyzer(shape).IsValid();
}

// The planar face at z = 1 facing up (the plate's top), or -1.
int top_face(const mitcad::geometry::Shape& body) {
  for (int f = 0; f < body.face_count(); ++f) {
    const TopoDS_Face& face = body.face(f);
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    double up = plane.Axis().Direction().Z();
    if (face.Orientation() == TopAbs_REVERSED) {
      up = -up;
    }
    if (up > 0.999 && std::abs(plane.Location().Z() - 1.0) < 1.0e-6) {
      return f;
    }
  }
  return -1;
}

// The edge of `body` lying at z = 1 nearest to `point` (other than `skip`),
// or -1 when none comes within `within`.
int rim_edge_at(const mitcad::geometry::Shape& body, const gp_Pnt& point, double within, int skip = -1) {
  const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(point);
  int best = -1;
  double nearest = within;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (e == skip) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::AddOptimal(body.edge(e), box, false, false);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - 1.0) > 1.0e-5 || std::abs(z1 - 1.0) > 1.0e-5) {
      continue;
    }
    BRepExtrema_DistShapeShape distance(vertex, body.edge(e));
    if (distance.IsDone() && distance.Value() <= nearest) {
      nearest = distance.Value();
      best = e;
    }
  }
  return best;
}

// The kernel's thick solid of `body` with `top` removed, -0.2, sharp joins,
// at `tolerance` (geometry.port.4171's offset), on a copy; null when it
// fails. Prints what it built.
TopoDS_Shape kernel_hollow(const TopoDS_Shape& body, const TopoDS_Face& top, double tolerance) {
  BRepBuilderAPI_Copy copy(body);
  NCollection_List<TopoDS_Shape> removed;
  removed.Append(copy.ModifiedShape(top));
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    maker.MakeThickSolidByJoin(copy.Shape(), removed, -0.2, tolerance, BRepOffset_Skin, false, false,
                               GeomAbs_Intersection);
  } catch (const Standard_Failure& error) {
    std::fprintf(stderr, "  the kernel's offset at tolerance %g raised: %s\n", tolerance, error.what());
    return {};
  }
  if (!maker.IsDone()) {
    std::fprintf(stderr, "  the kernel's offset at tolerance %g failed (error %d)\n", tolerance,
                 static_cast<int>(maker.MakeOffset().Error()));
    return {};
  }
  const TopoDS_Shape hollow = maker.Shape();
  std::fprintf(stderr, "  the kernel's offset at tolerance %g: %d solids, %s, volume %.6f\n", tolerance,
               solids_of(hollow), BRepCheck_Analyzer(hollow).IsValid() ? "valid" : "not valid", volume_of(hollow));
  return hollow;
}

// The kernel's rounding of `edges` of `body` by 0.1, as geometry.port.4171
// (and the model's fillet) builds it, on a copy; prints what it built.
void kernel_rounding(const char* what, const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges) {
  BRepBuilderAPI_Copy copy(body);
  BRepFilletAPI_MakeFillet fillet(copy.Shape());
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(copy.ModifiedShape(edge));
  }
  try {
    fillet.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : edges) {
      const TopoDS_Edge copied = TopoDS::Edge(copy.ModifiedShape(edge));
      if (fillet.Contour(copied) == 0) {
        fillet.Add(0.1, copied);
      }
    }
    fillet.CarryChainsAcrossNotches();
    fillet.Build();
  } catch (const Standard_Failure& error) {
    std::fprintf(stderr, "  the kernel's rounding of %s raised: %s\n", what, error.what());
    return;
  }
  if (!fillet.IsDone()) {
    std::fprintf(stderr, "  the kernel's rounding of %s failed\n", what);
    return;
  }
  const TopoDS_Shape result = fillet.Shape();
  std::fprintf(stderr, "  the kernel's rounding of %s: %d solids, %s, takes %.6f\n", what, solids_of(result),
               BRepCheck_Analyzer(result).IsValid() ? "valid" : "not valid", volume_of(body) - volume_of(result));
}

} // namespace

MITCAD_BUNDLED_TEST(notched_plate_hollow_rim) {
  rust::Box<mitcad::Document> document = mitcad::new_document();
  // F1: the outline.
  const bool sketched = added(*document, "the sketch", R"({"type": "sketch", "plane": "xy", "entities": [
      {"type": "point", "at": [500.0, 0.0], "fixed": true, "id": "p1"},
      {"type": "point", "at": [379.0, 75.7], "fixed": true, "id": "p2"},
      {"type": "point", "at": [0.0, 90.0], "fixed": true, "id": "p3"},
      {"type": "point", "at": [-379.0, 75.7], "fixed": true, "id": "p4"},
      {"type": "point", "at": [-500.0, 0.0], "fixed": true, "id": "p5"},
      {"type": "point", "at": [-329.0, -65.7], "fixed": true, "id": "p6"},
      {"type": "point", "at": [-0.0, -110.0], "fixed": true, "id": "p7"},
      {"type": "point", "at": [329.0, -65.7], "fixed": true, "id": "p8"},
      {"type": "fitted_spline", "points": ["p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8"], "closed": true,
       "id": "c9"}]})");
  CHECK(sketched);
  const std::string region = first_region(*document, "F1");
  CHECK(!region.empty());
  // F2: the plate.
  CHECK(added(*document, "the extrude",
              R"({"type": "extrude", "profiles": [{"sketch": "F1", "region": ")" + region +
                  R"("}], "extent": {"type": "distance", "distance": 1.0}, "operation": "new_body"})"));
  // F3: the notch.
  CHECK(added(*document, "the notch",
              R"({"type": "cylinder", "plane": {"origin": [0.0, 0.0, 0.5], "normal": [0.0, 0.0, 1.0],
                  "x_axis": [1.0, 0.0, 0.0]}, "center": [499.97443718225014, 0.23873292279060757],
                  "diameter": 0.48, "height": 0.5, "operation": "cut", "participants": ["F2.b0"]})"));
  const auto notched = document->body_shape("F2.b0");
  CHECK(notched != nullptr);
  if (!notched) {
    return 1;
  }
  const double notched_volume = mitcad::geometry::volume(*notched);
  std::printf("the notched plate: %.6f mm3\n", notched_volume);
  CHECK(std::abs(notched_volume - kNotchedVolume) < 1.0e-3);
  const int top = top_face(*notched);
  CHECK(top >= 0 && !notched->face_names(top).empty());
  if (top < 0 || notched->face_names(top).empty()) {
    return 1;
  }

  // F4: the hollow.
  const bool hollowed =
      added(*document, "the shell",
            R"({"type": "shell", "body": "F2.b0", "faces": [")" + notched->face_names(top).front() +
                R"("], "inside": 0.2, "outside": 0})");
  CHECK(hollowed);
  if (!hollowed) {
    // The kernel's own offset on the model's notched plate: at the port
    // test's tolerance and at the model's.
    std::fprintf(stderr, "the shell failed; the kernel's offset on the model's notched plate:\n");
    kernel_hollow(notched->occt(), notched->face(top), 1.0e-7);
    kernel_hollow(notched->occt(), notched->face(top), 1.0e-6);
    return 1;
  }
  const auto hollow = document->body_shape("F2.b0");
  CHECK(hollow != nullptr);
  if (!hollow) {
    return 1;
  }
  const double hollow_volume = mitcad::geometry::volume(*hollow);
  std::printf("the hollow: %.6f mm3 (the plain plate's %.6f)\n", hollow_volume, kPlainHollow);
  CHECK(one_valid_solid(hollow->occt()));
  CHECK(std::abs(hollow_volume - kPlainHollow) < 0.5);

  // F5: the rim's outer and inner edges along the outline.
  const int outer = rim_edge_at(*hollow, gp_Pnt(0.0, -110.0, 1.0), 1.0e-5);
  const int inner = rim_edge_at(*hollow, gp_Pnt(0.0, -109.8, 1.0), 1.0e-2, outer);
  CHECK(outer >= 0 && inner >= 0);
  if (outer < 0 || inner < 0) {
    return 1;
  }
  CHECK(!hollow->edge_name(outer).empty() && !hollow->edge_name(inner).empty());
  std::printf("the rim's edges: %s, %s\n", hollow->edge_name(outer).c_str(), hollow->edge_name(inner).c_str());
  const bool rounded = added(*document, "the fillet",
                             R"({"type": "fillet", "body": "F2.b0", "edges": [")" + hollow->edge_name(outer) +
                                 R"(", ")" + hollow->edge_name(inner) + R"("], "radius": 0.1})");
  CHECK(rounded);
  if (!rounded) {
    // The kernel's own rounding on the model's hollow, and on the kernel's
    // own hollow of the model's notched plate (geometry.port.4171's).
    std::fprintf(stderr, "the fillet failed; the kernel's rounding of both loops along the outline:\n");
    const std::vector<TopoDS_Edge> edges{hollow->edge(outer), hollow->edge(inner)};
    kernel_rounding("the model's hollow", hollow->occt(), edges);
    const TopoDS_Shape own = kernel_hollow(notched->occt(), notched->face(top), 1.0e-7);
    if (!own.IsNull()) {
      const mitcad::geometry::Shape named(own);
      const int own_outer = rim_edge_at(named, gp_Pnt(0.0, -110.0, 1.0), 1.0e-5);
      const int own_inner = rim_edge_at(named, gp_Pnt(0.0, -109.8, 1.0), 1.0e-2, own_outer);
      if (own_outer >= 0 && own_inner >= 0) {
        kernel_rounding("the kernel's hollow", own, {named.edge(own_outer), named.edge(own_inner)});
      }
    }
    return 1;
  }
  const auto result = document->body_shape("F2.b0");
  CHECK(result != nullptr);
  if (!result) {
    return 1;
  }
  const double takes = hollow_volume - mitcad::geometry::volume(*result);
  std::printf("the rounded hollow: takes %.6f mm3 (the plain plate's hollow %.6f)\n", takes, kPlainRoundingTakes);
  CHECK(one_valid_solid(result->occt()));
  CHECK(std::abs(takes - kPlainRoundingTakes) < 0.03);
  std::printf("%s\n", failures == 0 ? "S8631's steps build" : "S8631's steps do not all build");
  return failures == 0 ? 0 : 1;
}
