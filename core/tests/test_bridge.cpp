// SPDX-License-Identifier: MIT
// End-to-end check of the C++ -> Rust model -> C++/OCCT chain without the
// UI: JSON commands in, shapes and names out.

#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cmath>
#include <condition_variable>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <functional>
#include <iterator>
#include <memory>
#include <mutex>
#include <optional>
#include <set>
#include <string>
#include <system_error>
#include <thread>
#include <utility>
#include <vector>

#ifndef _WIN32
#include <unistd.h>
#endif

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_PointsToBSplineSurface.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array2.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "bridge/analysis.hpp"
#include "bridge/memory.hpp"
#include "bridge/point_clouds.hpp"
#include "bridge/surface_quality.hpp"
#include "mitcad_bridge/kernel/analysis.h"
#include "mitcad_bridge/kernel/surface_quality.h"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad_bridge/kernel/exception_probe.h"
#include "mitcad_bridge/lib.h"
#include "mitcad_bridge/memory.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"
#include "test_time_scale.hpp"

// The Rust panic hook's sink and a test panic (core/ffi/src/panic_note.rs).
extern "C" void mitcad_set_panic_sink(void (*sink)(const char* message, std::size_t length));
extern "C" void mitcad_test_panic_note();

namespace {

constexpr double kPi = 3.14159265358979323846;
int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_bridge.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool near(double a, double b) { return std::abs(a - b) <= 1e-6 * std::max(1.0, std::abs(b)); }

// Removed by a fillet of radius r along one straight edge, per unit length.
double fillet_loss(double r) { return r * r - kPi * r * r / 4.0; }

bool contains(const std::string& text, const std::string& part) {
  return text.find(part) != std::string::npos;
}

template <class F>
bool throws_with(F&& f, const char* text) {
  try {
    f();
  } catch (const rust::Error& error) {
    if (contains(error.what(), text)) {
      return true;
    }
    std::fprintf(stderr, "unexpected error: %s\n", error.what());
    return false;
  }
  std::fprintf(stderr, "no error, expected: %s\n", text);
  return false;
}

// Runs a command; returns its JSON result.
std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command failed: %s\n  %s\n", json.c_str(), error.what());
    ++failures;
    return {};
  }
}

double body_volume(const mitcad::Document& document, const char* uid = "F2.b0") {
  const auto body = document.body_shape(uid);
  return body ? mitcad::geometry::volume(*body) : -1.0;
}

int body_count(const mitcad::Document& document) {
  const std::string bodies(document.query(R"({"query": "bodies"})"));
  int count = 0;
  for (std::size_t at = bodies.find("\"uid\""); at != std::string::npos;
       at = bodies.find("\"uid\"", at + 1)) {
    ++count;
  }
  return count;
}

// The straight vertical edge standing at (x, y), or a null edge.
TopoDS_Edge vertical_edge_at(const TopoDS_Shape& shape, double x, double y) {
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    if (std::abs(a.X() - x) < 1e-6 && std::abs(a.Y() - y) < 1e-6 && std::abs(b.X() - x) < 1e-6 &&
        std::abs(b.Y() - y) < 1e-6 && std::abs(a.Z() - b.Z()) > 1) {
      return edge;
    }
  }
  return TopoDS_Edge();
}

bool has_sharp_vertical_edge_at(const mitcad::Document& document, double x, double y,
                                const char* uid = "F2.b0") {
  const auto body = document.body_shape(uid);
  return body && !vertical_edge_at(body->occt(), x, y).IsNull();
}

const std::string kRectangle = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
// The vertical edge at corner 1 (x + width, y) of a rectangle extruded by `feature`.
std::string corner1(const std::string& feature) {
  return "E{" + feature + ":side(c1[c4,c2])|" + feature + ":side(c2[c1,c3])}";
}

std::string extrude(const std::string& sketch, const std::string& region, double distance,
                    const std::string& operation, const std::string& participants = "[]") {
  return R"({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": ")" + sketch +
         R"(", "region": ")" + region + R"("}], "extent": {"type": "distance", "distance": )" +
         std::to_string(distance) + R"(}, "operation": ")" + operation +
         R"(", "participants": )" + participants + "}}";
}

std::string fillet(const std::string& edges, double radius, const std::string& body = "F2.b0") {
  return R"({"cmd": "add_feature", "def": {"type": "fillet", "body": ")" + body +
         R"(", "edges": [)" + edges + R"(], "radius": )" + std::to_string(radius) + "}}";
}

std::string quoted(const std::string& text) { return "\"" + text + "\""; }

std::string set(const std::string& name, double value) {
  return R"({"cmd": "set_parameter", "name": ")" + name + R"(", "value": )" +
         std::to_string(value) + "}";
}

std::string sketch_rectangle(const std::string& sketch, double x, double y, double w, double h) {
  return R"({"cmd": "sketch.add_rectangle", "sketch": ")" + sketch + R"(", "corner": [)" +
         std::to_string(x) + "," + std::to_string(y) + R"(], "width": )" + std::to_string(w) +
         R"(, "height": )" + std::to_string(h) + "}";
}

std::string sketch_circle(const std::string& sketch, double x, double y, double d) {
  return R"({"cmd": "sketch.add_circle", "sketch": ")" + sketch + R"(", "center": [)" +
         std::to_string(x) + "," + std::to_string(y) + R"(], "diameter": )" + std::to_string(d) +
         "}";
}

void test_block_fillet_and_dimension_change() {
  auto document = mitcad::new_demo_document(); // Sketch1 (F1), Extrude1 (F2), Body1
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 20.0));

  // The UI names a picked edge through the body shape.
  const auto body = document->body_shape("F2.b0");
  const auto name = body->name_of_edge(vertical_edge_at(body->occt(), 60, 0));
  CHECK(name && *name == corner1("F2"));

  const double r = 3;
  const double removed = fillet_loss(r) * 20.0;
  CHECK(contains(run(*document, fillet(quoted(corner1("F2")), r)), R"("uid":"F3")"));
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 20.0 - removed));

  // Widen the sketch: the fillet moves with corner 1 to x = 80.
  CHECK(contains(run(*document, set("d1", 80)), R"("recomputed":3)"));
  CHECK(near(body_volume(*document), 80.0 * 40.0 * 20.0 - removed));
  CHECK(!has_sharp_vertical_edge_at(*document, 80, 0));
  CHECK(has_sharp_vertical_edge_at(*document, 0, 0));
  CHECK(has_sharp_vertical_edge_at(*document, 80, 40));
  CHECK(contains(std::string(document->query(R"({"query": "parameters"})")),
                 R"({"comment":"Fillet1 radius","dependencies":[],"expression":"3 mm","favorite":false,)"
                 R"("kind":"model","name":"d4","number_text":"3","owner":"F3","published":false,)"
                 R"("shown_expression":"3","table_dependencies":[],"text":"3 mm","type":"number","unit":"mm",)"
                 R"("value":3.0})"));

  // A failing fillet keeps the unfilleted body: the ball is too large to
  // touch either face inside the 80 x 40 block, even rolling on a far edge.
  const std::string failed = run(*document, set("d4", 150));
  CHECK(contains(failed, R"("error":"Fillet1: )") && contains(failed, "fillet"));
  CHECK(near(body_volume(*document), 80.0 * 40.0 * 20.0));
  // Undo brings the working fillet back from the cache.
  CHECK(contains(run(*document, R"({"cmd": "undo"})"), R"("recomputed":0)"));
  CHECK(near(body_volume(*document), 80.0 * 40.0 * 20.0 - removed));

  // Wider than the 40 mm face (mitcad#121): the ball touches the front and
  // rolls on the far edge at (80, 40), the 40 mm face vanishes. Its centre
  // lies 50 behind the front, L = sqrt(2400) left of x = 80; the section
  // taken away is the integral of 50 - sqrt(2500 - u^2) over [0, L].
  const std::string wide = run(*document, set("d4", 50));
  CHECK(contains(wide, R"("error":null)"));
  const double l = std::sqrt(2400.0);
  const double cut = 50.0 * l - 0.5 * (10.0 * l + 2500.0 * std::asin(l / 50.0));
  CHECK(near(body_volume(*document), 80.0 * 40.0 * 20.0 - cut * 20.0));
  CHECK(!has_sharp_vertical_edge_at(*document, 80, 0));
  CHECK(has_sharp_vertical_edge_at(*document, 80, 40));
  CHECK(has_sharp_vertical_edge_at(*document, 0, 0));
  CHECK(has_sharp_vertical_edge_at(*document, 80.0 - l, 0)); // where the rounding leaves the front
  const auto rounded = document->body_shape("F2.b0");
  int faces = 0;
  for (TopExp_Explorer it(rounded->occt(), TopAbs_FACE); it.More(); it.Next()) {
    ++faces;
  }
  CHECK(faces == 6); // the rounding in place of the 40 mm face
}

// A classic: a block with a boss joined onto it, a fillet on a boss
// edge, then the boss changes size and the fillet follows.
void test_join_boss_fillet_follows_the_boss() {
  auto document = mitcad::new_demo_document(); // d1, d2, d3
  run(*document, R"({"cmd": "sketch.create"})"); // F3
  run(*document, sketch_rectangle("F3", 10, 10, 20, 10)); // d4, d5
  // From the sketch plane through the block: 10 mm stand above its top.
  run(*document, extrude("F3", kRectangle, 30, "join", R"(["F2.b0"])")); // F4, d6
  CHECK(body_count(*document) == 1);
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 20.0 + 20.0 * 10.0 * 10.0));

  // Pick the boss's vertical edge at corner 1 (30, 10), as the UI does.
  const auto body = document->body_shape("F2.b0");
  const auto name = body->name_of_edge(vertical_edge_at(body->occt(), 30, 10));
  CHECK(name && *name == corner1("F4"));
  // The edges where the boss meets the block's top have names too.
  CHECK(body->find_edges("E{F2:end(" + kRectangle + ")|F4:side(c2[c1,c3])}").size() == 1);

  const double r = 2;
  run(*document, fillet(quoted(corner1("F4")), r)); // F5, d7
  CHECK(near(body_volume(*document),
             60.0 * 40.0 * 20.0 + 20.0 * 10.0 * 10.0 - fillet_loss(r) * 10.0));
  CHECK(!has_sharp_vertical_edge_at(*document, 30, 10));

  // Widen the boss: the fillet moves with corner 1 to x = 40.
  CHECK(contains(run(*document, set("d4", 30)), R"("recomputed":3)")); // F3, F4, F5
  CHECK(near(body_volume(*document),
             60.0 * 40.0 * 20.0 + 30.0 * 10.0 * 10.0 - fillet_loss(r) * 10.0));
  CHECK(!has_sharp_vertical_edge_at(*document, 40, 10));
  CHECK(has_sharp_vertical_edge_at(*document, 10, 10));
  CHECK(has_sharp_vertical_edge_at(*document, 40, 20));

  // Raise the boss: the fillet runs along the taller edge.
  CHECK(contains(run(*document, set("d6", 35)), R"("recomputed":2)"));
  CHECK(near(body_volume(*document),
             60.0 * 40.0 * 20.0 + 30.0 * 10.0 * 15.0 - fillet_loss(r) * 15.0));

  // A second fillet on the same body rounds the boss's back top edge.
  const std::string top = "E{F4:end(" + kRectangle + ")|F4:side(c3[c2,c4])}";
  run(*document, fillet(quoted(top), 1)); // F6
  const std::string timeline(document->query(R"({"query": "timeline"})"));
  CHECK(!contains(timeline, R"("status":"error")"));
  CHECK(body_volume(*document) < 60.0 * 40.0 * 20.0 + 30.0 * 10.0 * 15.0 - fillet_loss(r) * 15.0);

  // Undo removes the second fillet, then the change of d6.
  run(*document, R"({"cmd": "undo"})");
  run(*document, R"({"cmd": "undo"})");
  CHECK(near(body_volume(*document),
             60.0 * 40.0 * 20.0 + 30.0 * 10.0 * 10.0 - fillet_loss(r) * 10.0));
}

void test_cut_hole_lost_edge_and_split_body() {
  auto document = mitcad::new_demo_document();
  run(*document, R"({"cmd": "sketch.create"})"); // F3
  run(*document, sketch_circle("F3", 30, 20, 10)); // d4
  run(*document, extrude("F3", "r{c1}", 30, "cut", R"(["F2.b0"])")); // F4, d5
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 20.0 - kPi * 25.0 * 20.0));
  // The rim of the hole can be rounded: its edge has a name.
  run(*document, fillet(quoted("E{F2:end(" + kRectangle + ")|F4:side(c1)}"), 1)); // F5
  CHECK(!contains(std::string(document->query(R"({"query": "timeline"})")), R"("status":"error")"));
  for (int i = 0; i < 4; ++i) {
    run(*document, R"({"cmd": "undo"})");
  }
  CHECK(std::string(document->query(R"({"query": "document"})")).find(R"("features":2)") !=
        std::string::npos);

  // A notch into the front face, away from corner 1 at (60, 0).
  run(*document, R"({"cmd": "sketch.create"})"); // F3
  run(*document, sketch_rectangle("F3", 45, -5, 5, 10)); // d4, d5
  run(*document, extrude("F3", kRectangle, 30, "cut", R"(["F2.b0"])")); // F4, d6
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 20.0 - 5.0 * 5.0 * 20.0));
  run(*document, fillet(quoted(corner1("F2")), 2)); // F5, d7
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 20.0 - 5.0 * 5.0 * 20.0 - fillet_loss(2) * 20));

  // Widening the notch past the corner removes the filleted edge.
  const std::string lost = run(*document, set("d4", 20));
  CHECK(contains(lost, "Fillet1: edge " + corner1("F2") + " no longer exists after Extrude2"));
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 20.0 - 15.0 * 5.0 * 20.0));

  // A notch through the whole depth splits the body in two:
  // the left piece keeps the body, the right one is a new body of the cut.
  run(*document, set("d4", 5));
  run(*document, set("d5", 60));
  CHECK(body_count(*document) == 2);
  CHECK(near(body_volume(*document, "F2.b0"), 45.0 * 40.0 * 20.0));
  CHECK(near(body_volume(*document, "F4.b0"), 10.0 * 40.0 * 20.0));
  CHECK(contains(std::string(document->query(R"({"query": "bodies"})")),
                 R"({"kind":"solid","name":"Body2","uid":"F4.b0"})"));
  // The fillet's corner is on the new body now, so the fillet fails.
  CHECK(contains(std::string(document->query(R"({"query": "timeline"})")), "no longer exists"));
}

void test_chamfer_intersect_and_several_profiles() {
  auto document = mitcad::new_demo_document();
  const std::string top_front = "E{F2:end(" + kRectangle + ")|F2:side(c1[c4,c2])}";
  run(*document, R"({"cmd": "add_feature", "def": {"type": "chamfer", "body": "F2.b0", "edges": [")" +
                     top_front + R"("], "size": {"type": "equal_distance", "distance": 2}}})");
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 20.0 - 2.0 * 2.0 / 2.0 * 60.0));
  run(*document, R"({"cmd": "undo"})");

  // Two profiles of one sketch extruded at once make two bodies.
  run(*document, R"({"cmd": "sketch.create"})"); // F3
  run(*document, sketch_circle("F3", 100, 0, 10)); // c1, centre p2
  run(*document, sketch_circle("F3", 130, 0, 10)); // c3, centre p4
  run(*document, R"({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c1}"}, {"sketch": "F3", "region": "r{c3}"}], "extent": {"type": "symmetric", "distance": 5}, "operation": "new_body"}})");
  CHECK(body_count(*document) == 3);
  CHECK(near(body_volume(*document, "F4.b1"), kPi * 25.0 * 10.0));

  // Intersect keeps the part of the block inside a cylinder.
  run(*document, R"({"cmd": "sketch.create"})"); // F5
  run(*document, sketch_circle("F5", 30, 20, 10));
  run(*document, extrude("F5", "r{c1}", 10, "intersect", R"(["F2.b0"])"));
  CHECK(near(body_volume(*document), kPi * 25.0 * 10.0));
}

// The name of the edge of the body whose middle lies at p (empty for none).
std::string edge_name_at(const mitcad::Document& document, const gp_Pnt& p, const char* uid = "F2.b0") {
  const auto body = document.body_shape(uid);
  if (!body) {
    return {};
  }
  for (TopExp_Explorer it(body->occt(), TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    if (curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p) < 1e-6) {
      const auto name = body->name_of_edge(edge);
      return name ? *name : std::string();
    }
  }
  return {};
}

// A chamfer wider than the face beside its edge (mitcad#1232): the demo
// block (60 x 40 x 20, its width `width`) with a slot cut through it, a
// rectangle x 19..59, y 10..30 with its corners rounded 5, so that its
// right side leaves a wall 1 thick at the block's width 60. The slot's top
// rim, a closed tangent chain of lines and arcs, chamfered from its right
// side by `size`: along that side, the middle of the chain, the chamfer is
// wider than the wall's top, which vanishes, the chamfer cut by the block's
// side. Returns the document.
rust::Box<mitcad::Document> slot_chamfered(double width, const std::string& size) {
  rust::Box<mitcad::Document> document = mitcad::new_demo_document();
  run(*document, set("d1", width));
  run(*document, R"({"cmd": "sketch.create"})"); // F3
  run(*document, sketch_rectangle("F3", 19, 10, 40, 20));
  run(*document, extrude("F3", kRectangle, 20, "cut", R"(["F2.b0"])")); // F4
  run(*document, R"({"cmd": "sketch.fillet", "sketch": "F3", "curves": ["c1", "c2", "c3", "c4"], "radius": 5})");
  const std::string edge = edge_name_at(*document, gp_Pnt(59, 20, 20));
  CHECK(!edge.empty());
  const std::string added =
      run(*document, R"({"cmd": "add_feature", "def": {"type": "chamfer", "body": "F2.b0", "sets": [{"edges": [")" +
                         edge + R"("], "size": )" + size + R"x(, "reference_face": "F2:end()x" + kRectangle +
                         R"x()", "tangent_chain": true}]}})x"); // F5
  if (!contains(added, R"("error":null)")) {
    std::fprintf(stderr, "chamfer over a narrow wall (width %g, %s): %s\n", width, size.c_str(), added.c_str());
  }
  CHECK(contains(added, R"("error":null)"));
  return document;
}

void test_chamfer_over_a_narrow_wall() {
  const std::string sizes[] = {
      R"({"type": "equal_distance", "distance": 2})",
      R"({"type": "two_distances", "distance1": 2.5, "distance2": 1.5})",
      R"({"type": "distance_angle", "distance": 2, "angle": 0.5235987755982988})",
  };
  for (const std::string& size : sizes) {
    // The chamfer of the narrow wall is that of the block 10 wider, the
    // wall's top wide enough, less what lies past the narrow block's side.
    const auto narrow = slot_chamfered(60, size);
    const auto wide = slot_chamfered(70, size);
    const auto bevelled = narrow->body_shape("F2.b0");
    const auto reference = wide->body_shape("F2.b0");
    CHECK(bevelled && reference);
    if (!bevelled || !reference) {
      continue;
    }
    const TopoDS_Shape past = BRepPrimAPI_MakeBox(gp_Pnt(60, -10, -10), gp_Pnt(100, 50, 30)).Shape();
    const double expected =
        mitcad::geometry::volume(*reference) -
        mitcad::geometry::volume(mitcad::geometry::Shape(BRepAlgoAPI_Common(reference->occt(), past).Shape()));
    if (!near(body_volume(*narrow), expected)) {
      std::fprintf(stderr, "chamfer over a narrow wall (%s): %.9f, expected %.9f\n", size.c_str(),
                   body_volume(*narrow), expected);
    }
    CHECK(near(body_volume(*narrow), expected));
    CHECK(bevelled->notes().empty() && bevelled->infos().empty());
    // The wall's top is gone along the chain's middle edge: no face of the
    // top comes near the middle of the wall's top.
    const TopoDS_Shape middle = BRepBuilderAPI_MakeVertex(gp_Pnt(59.5, 20, 20)).Vertex();
    double top_left = 1e300;
    for (int f = 0; f < bevelled->face_count(); ++f) {
      for (const std::string& name : bevelled->face_names(f)) {
        if (name.rfind("F2:end(", 0) == 0) {
          top_left = std::min(top_left, BRepExtrema_DistShapeShape(bevelled->face(f), middle).Value());
        }
      }
    }
    CHECK(top_left > 1.0);
    int chamfer_faces = 0;
    for (int f = 0; f < bevelled->face_count(); ++f) {
      for (const std::string& name : bevelled->face_names(f)) {
        chamfer_faces += name.rfind("F5:chamfer(", 0) == 0 ? 1 : 0;
      }
    }
    CHECK(chamfer_faces >= 1);
  }
}

void test_preview_and_profile_handles() {
  auto document = mitcad::new_demo_document();
  run(*document, R"({"cmd": "sketch.create"})"); // F3
  run(*document, sketch_circle("F3", 30, 20, 10));
  const auto profile = document->profile_shape("F3", "r{c1}");
  CHECK(profile && near(mitcad::geometry::mass_properties(*profile).area, kPi * 25.0));
  CHECK(!document->profile_shape("F3", "r{c9}"));
  // What the face is built from, hashed (mitcad#2719): the same while the
  // region stays, another once its circle is larger (its diameter, d4:
  // the circle's centre is fixed, so a move leaves it where it is), the
  // first again after an undo, empty for a region that is not there.
  const std::string stamp(document->profile_stamp("F3", "r{c1}"));
  CHECK(!stamp.empty());
  CHECK(std::string(document->profile_stamp("F3", "r{c1}")) == stamp);
  CHECK(std::string(document->profile_stamp("F3", "r{c9}")).empty());
  run(*document, set("d4", 12));
  const std::string larger(document->profile_stamp("F3", "r{c1}"));
  CHECK(!larger.empty() && larger != stamp);
  run(*document, R"({"cmd": "undo"})");
  CHECK(std::string(document->profile_stamp("F3", "r{c1}")) == stamp);

  const std::string cut = extrude("F3", "r{c1}", 30, "cut", R"(["F2.b0"])");
  const std::string report(document->preview(cut));
  CHECK(contains(report, R"("status":"ok")"));
  const auto previewed = document->preview_body_shape("F2.b0");
  CHECK(previewed && near(mitcad::geometry::volume(*previewed), 48000.0 - kPi * 25.0 * 20.0));
  CHECK(document->preview_tool_shape() != nullptr);
  CHECK(near(body_volume(*document), 48000.0));
  // Committing the previewed command takes its result from the cache.
  CHECK(contains(run(*document, cut), R"("recomputed":0)"));
  CHECK(near(body_volume(*document), 48000.0 - kPi * 25.0 * 20.0));
  CHECK(!document->preview_body_shape("F2.b0"));
}

void test_rejected_commands() {
  auto document = mitcad::new_demo_document();
  CHECK(throws_with([&] { document->command(sketch_rectangle("F1", 0, 0, 0, 5)); },
                    "a dimension's value must be greater than zero"));
  CHECK(throws_with([&] { document->command(extrude("F1", kRectangle, 0, "new_body")); },
                    "extrude distance must not be zero"));
  CHECK(throws_with([&] { document->command(fillet("", 1)); }, "no edges selected"));
  CHECK(throws_with([&] { document->command(set("missing", 1)); }, "unknown parameter"));
  CHECK(throws_with([&] { document->command(extrude("F2", kRectangle, 5, "join")); },
                    "Extrude1 (F2) is not a sketch"));
  CHECK(throws_with([&] { document->command(extrude("F1", kRectangle, 5, "cut", R"(["F7.b0"])")); },
                    "feature F7 does not exist"));
  CHECK(throws_with([&] { document->command(fillet(quoted("E{F2:side(c1)}"), 1)); },
                    "invalid name"));
  CHECK(throws_with([&] { document->query(R"({"query": "nothing"})"); }, "invalid query"));
  CHECK(std::string(document->query(R"({"query": "document"})")).find(R"("features":2)") !=
        std::string::npos);
}

// The version 1 design file example of V0: a block with a boss joined
// onto it, a hole cut through it, and a fillet on the block's corner 1 and
// the boss's corner 1.
const char* const kDesignFile = R"({
  "format": "mitcad",
  "version": 1,
  "parameters": [
    { "name": "d1", "value": 60.0, "comment": "Sketch1 width" },
    { "name": "d2", "value": 40.0, "comment": "Sketch1 height" },
    { "name": "d3", "value": 20.0, "comment": "Extrude1 distance" },
    { "name": "d4", "value": 20.0, "comment": "Sketch2 width" },
    { "name": "d5", "value": 10.0, "comment": "Sketch2 height" },
    { "name": "d6", "value": 10.0, "comment": "Sketch2 diameter" },
    { "name": "d7", "value": 30.0, "comment": "Extrude2 distance" },
    { "name": "d8", "value": 30.0, "comment": "Extrude3 distance" },
    { "name": "d9", "value": 2.0, "comment": "Fillet1 radius" }
  ],
  "features": [
    { "type": "sketch", "name": "Sketch1", "shapes": [
      { "type": "rectangle", "corner": [0.0, 0.0], "width": "d1", "height": "d2" }
    ] },
    { "type": "extrude", "name": "Extrude1", "sketch": "Sketch1", "profile": 0,
      "distance": "d3", "operation": "new_body" },
    { "type": "sketch", "name": "Sketch2", "shapes": [
      { "type": "rectangle", "corner": [10.0, 10.0], "width": "d4", "height": "d5" },
      { "type": "circle", "center": [45.0, 20.0], "diameter": "d6" }
    ] },
    { "type": "extrude", "name": "Extrude2", "sketch": "Sketch2", "profile": 0,
      "distance": "d7", "operation": "join", "body": "Extrude1" },
    { "type": "extrude", "name": "Extrude3", "sketch": "Sketch2", "profile": 1,
      "distance": "d8", "operation": "cut", "body": "Extrude1" },
    { "type": "fillet", "name": "Fillet1", "body": "Extrude1", "edges": [
      { "extrude": "Extrude1", "role": "side", "index": 1 },
      { "extrude": "Extrude2", "role": "side", "index": 1 }
    ], "radius": "d9" }
  ]
})";

// Block, boss of width `boss` and 10 mm above the block, the 10 mm hole and
// the two fillets: 20 mm along the block's corner, 10 mm along the boss's.
double example_volume(double boss) {
  return 60.0 * 40.0 * 20.0 + boss * 10.0 * 10.0 - kPi * 5.0 * 5.0 * 20.0 -
         fillet_loss(2.0) * (20.0 + 10.0);
}

void test_design_file_load_and_recompute() {
  auto document = mitcad::load_document(kDesignFile);
  CHECK(body_count(*document) == 0); // nothing computed yet
  const std::string first = run(*document, R"({"cmd": "recompute"})");
  CHECK(contains(first, R"("recomputed":6)") && contains(first, R"("error":null)"));
  CHECK(body_count(*document) == 1);
  CHECK(near(body_volume(*document), example_volume(20.0)));
  CHECK(!has_sharp_vertical_edge_at(*document, 60, 0));
  CHECK(!has_sharp_vertical_edge_at(*document, 30, 10));
  CHECK(has_sharp_vertical_edge_at(*document, 0, 0));
  CHECK(has_sharp_vertical_edge_at(*document, 10, 10));

  // The loaded model stays parametric: the boss fillet follows corner 1.
  CHECK(contains(run(*document, set("d4", 25)), R"("recomputed":4)"));
  CHECK(near(body_volume(*document), example_volume(25.0)));
  CHECK(!has_sharp_vertical_edge_at(*document, 35, 10));
  CHECK(has_sharp_vertical_edge_at(*document, 35, 20));

  // Saved as version 2; loading it again gives the same file and geometry.
  const std::string json(document->to_json());
  CHECK(contains(json, R"("version": 2)"));
  auto reloaded = mitcad::load_document(json);
  CHECK(std::string(reloaded->to_json()) == json);
  run(*reloaded, R"({"cmd": "recompute"})");
  CHECK(near(body_volume(*reloaded), example_volume(25.0)));

  // Rolled back for an edit, the file can still be written with the marker
  // the edit restores (autosave): the marker at the end is left out.
  run(*reloaded, R"({"cmd": "set_marker", "position": 2})");
  CHECK(contains(std::string(reloaded->to_json()), R"("marker": 2)"));
  CHECK(std::string(reloaded->to_json_with_marker(6)) == json);
}

void test_report() {
  auto document = mitcad::new_demo_document();
  const std::string text(document->report(false));
  CHECK(contains(text, "F2 Extrude1 (extrude): ok"));
  CHECK(contains(text, "Body1 (F2.b0): volume 48000.000 mm3, area 8800.000 mm2, 6 faces, 12 edges"));
  CHECK(contains(text, "bounding box [0.000, 0.000, 0.000] - [60.000, 40.000, 20.000]"));
  const std::string json(document->report(true));
  CHECK(contains(json, R"("volume": 48000.0)"));
}

void test_design_file_errors() {
  CHECK(throws_with([] { mitcad::load_document("{"); }, "not valid JSON"));
  CHECK(throws_with([] { mitcad::load_document(R"({"format": "step"})"); },
                    "not a MitCad design file"));
  CHECK(throws_with([] { mitcad::load_document(R"({"format": "mitcad", "version": 4})"); },
                    "newer than this MitCad"));

  const auto edited = [](const std::string& from, const std::string& to) {
    std::string json(kDesignFile);
    json.replace(json.find(from), from.size(), to);
    return json;
  };
  CHECK(throws_with([&] { mitcad::load_document(edited(R"("d9" })", R"("r1" })")); },
                    "features[5] (Fillet1): parameter r1 does not exist"));
  // A body is its new body extrude, not the join into it.
  const std::string cutIntoJoin =
      edited(R"("cut", "body": "Extrude1")", R"("cut", "body": "Extrude2")");
  CHECK(throws_with([&] { mitcad::load_document(cutIntoJoin); },
                    "features[4] (Extrude3): Extrude2 is not a new_body extrude"));
}

// Construction geometry and analysis shapes for display (F5).
void test_datums_and_analysis_shapes() {
  rust::Box<mitcad::Document> document = mitcad::new_demo_document();
  const std::string top = "F2:end(" + kRectangle + ")";
  run(*document, R"({"cmd": "add_feature", "def": {"type": "construction_plane", "definition":
      {"type": "offset", "plane": {"body": "F2.b0", "face": ")" +
                     top + R"("}, "distance": 5}}})");
  CHECK(contains(std::string(document->query(R"({"query": "datum", "uid": "F3"})")),
                 R"("origin":[0.0,0.0,25.0])"));
  const auto plane = document->analysis_shape(R"({"shape": "datum", "uid": "F3", "size": 10})");
  CHECK(plane && plane->occt().ShapeType() == TopAbs_FACE);
  CHECK(plane && near(mitcad::geometry::mass_properties(*plane).area, 100.0));
  const auto axis = document->analysis_shape(R"({"shape": "datum", "uid": "z"})");
  CHECK(axis && axis->occt().ShapeType() == TopAbs_EDGE);
  const auto section = document->analysis_shape(
      R"({"shape": "section", "plane": {"origin": [0, 0, 10], "normal": [0, 0, 1]}, "body": "F2.b0"})");
  CHECK(section && near(mitcad::geometry::mass_properties(*section).area, 2400.0));
  // The clip keeps the side against the normal: y < 20.
  const auto clipped = document->analysis_shape(
      R"({"shape": "clip", "plane": {"origin": [0, 20, 0], "normal": [0, 1, 0]}, "body": "F2.b0"})");
  CHECK(clipped && near(mitcad::geometry::volume(*clipped), 24000.0));
  // What is left keeps the body's names, so picks on the clipped view refer
  // to the body; the cap has none (mitcad#233).
  const auto unnamed = [](const mitcad::geometry::Shape& shape) {
    int count = 0;
    for (int i = 0; i < shape.face_count(); ++i) {
      count += shape.face_names(i).empty() ? 1 : 0;
    }
    return count;
  };
  CHECK(clipped && clipped->find_faces(top).size() == 1 && unnamed(*clipped) == 1);
  // On the top face's plane nothing is cut: every face keeps its name.
  const auto touching = document->analysis_shape(
      R"({"shape": "clip", "plane": {"origin": [0, 0, 20], "normal": [0, 0, 1]}, "body": "F2.b0"})");
  CHECK(touching && touching->find_faces(top).size() == 1 && unnamed(*touching) == 0);
  const auto above = document->analysis_shape(R"({"shape": "section", "plane": "F3", "body": "F2.b0"})");
  CHECK(!above);
  CHECK(throws_with([&] { document->analysis_shape(R"({"shape": "datum", "uid": "F2"})"); },
                    "Extrude1 (F2) has no datum at the timeline marker"));
  // A body without a material has no mass (mitcad#1817); steel as the
  // design's default material gives it one.
  const std::string bare(document->analysis(R"({"query": "properties"})", false));
  CHECK(contains(bare, "Body1 (F2.b0): no material"));
  CHECK(contains(bare, "no mass: 1 without a material"));
  run(*document, R"({"cmd": "set_component_material", "component": "C0", "material": "steel"})");
  const std::string text(document->analysis(R"({"query": "properties"})", false));
  CHECK(contains(text, "Body1 (F2.b0): Steel, density 7.85 g/cm3"));
  CHECK(contains(text, "mass 0.376800 kg"));
}

// A world section must clip each local body before its usual placement.
// Rotated nested occurrences catch both missing and double transforms.
void test_section_occurrence_coordinates() {
  auto document = mitcad::new_document();
  run(*document, R"({"cmd":"create_component","name":"Assembly","transform":{"translation":[0,0,100]}})");
  run(*document, R"({"cmd":"create_component","name":"Block","transform":{
      "rotation":{"axis":[0,1,0],"angle":1.5707963267948966}}})");
  run(*document, R"({"cmd":"sketch.create"})");
  run(*document, R"({"cmd":"sketch.add_rectangle","sketch":"F1","corner":[0,0],"width":20,"height":20})");
  run(*document, extrude("F1", kRectangle, 10, "new_body"));
  run(*document, R"({"cmd":"activate_component","component":"C0"})");
  run(*document, R"({"cmd":"copy_occurrence","occurrence":"Assembly:1","transform":{"translation":[30,0,100]}})");
  for (const char* path : {"O1/O2", "O3/O2"}) {
    for (int sign : {1, -1}) {
      const std::string request = std::string(R"({"plane":{"origin":[0,0,90],"normal":[0,0,)") +
          std::to_string(sign) + R"(]},"body":"F2.b0","occurrence":")" + path + "\"";
      const auto clipped = document->analysis_shape("{\"shape\":\"clip\"," + request.substr(1) + "}");
      CHECK(clipped && near(mitcad::geometry::volume(*clipped), 2000.0));
      if (clipped) {
        // World z = 100 - local x: the kept half changes sides, in place.
        const auto box = mitcad::geometry::bounding_box(*clipped);
        CHECK(!box.empty && near(box.min.X(), sign == 1 ? 10.0 : 0.0));
        CHECK(!box.empty && near(box.max.X(), sign == 1 ? 20.0 : 10.0));
        CHECK(!box.empty && near(box.min.Z(), 0.0) && near(box.max.Z(), 10.0));
      }
      const auto cap = document->analysis_shape("{\"shape\":\"section\"," + request.substr(1) + "}");
      CHECK(cap && near(mitcad::geometry::mass_properties(*cap).area, 200.0));
    }
  }
  // A plane outside the body legitimately retains all or none of it.
  const auto all = document->analysis_shape(R"({"shape":"clip","plane":{
      "origin":[0,0,110],"normal":[0,0,1]},"body":"F2.b0","occurrence":"O1/O2"})");
  const auto none = document->analysis_shape(R"({"shape":"clip","plane":{
      "origin":[0,0,110],"normal":[0,0,-1]},"body":"F2.b0","occurrence":"O1/O2"})");
  CHECK(all && near(mitcad::geometry::volume(*all), 4000.0));
  CHECK(none && near(mitcad::geometry::volume(*none), 0.0));
  CHECK(near(body_volume(*document), 4000.0));
  // Existing callers without occurrence still get component-local planes.
  const auto legacy = document->analysis_shape(R"({"shape":"clip","plane":{
      "origin":[10,0,0],"normal":[1,0,0]},"body":"F2.b0"})");
  CHECK(legacy && near(mitcad::geometry::volume(*legacy), 2000.0));
  CHECK(throws_with([&] { document->analysis_shape(R"({"shape":"clip","plane":"xy",
      "body":"F2.b0","occurrence":"O1"})"); }, "does not own body"));
  const std::string query = R"({"query":"section","world":true,"plane":{"origin":[0,0,90],"normal":[0,0,1]}})";
  const auto area = [&] {
    const std::string result(document->query(query));
    // JSON object keys are sorted, so the first area is the total.
    const auto at = result.find("\"area\":");
    return at == std::string::npos ? -1.0 : std::strtod(result.c_str() + at + 7, nullptr);
  };
  CHECK(near(area(), 400.0));
  run(*document, R"({"cmd":"set_occurrence_visible","occurrence":"Assembly:2","visible":false})");
  CHECK(near(area(), 200.0));
  run(*document, R"({"cmd":"undo"})");
  CHECK(near(area(), 400.0));
}

// Section Analysis clips every body shown at once, on all cores
// (mitcad#438): a body behind the plane is its own shape (the view keeps it
// drawn as it is), one in front has no faces, one across is clipped as on
// its own, and a body that cannot be clipped has its error without
// stopping the others. The world section measures them all at once.
void test_clips_together() {
  auto document = mitcad::new_document();
  // Blocks of 20 x 20 x 10 at x = 0, 30 and 60 (F2.b0, F4.b0, F6.b0).
  for (int i = 0; i < 3; ++i) {
    const std::string sketch = "F" + std::to_string(2 * i + 1);
    run(*document, R"({"cmd":"sketch.create"})");
    run(*document, R"({"cmd":"sketch.add_rectangle","sketch":")" + sketch + R"(","corner":[)" +
                       std::to_string(30 * i) + R"(,0],"width":20,"height":20})");
    run(*document, extrude(sketch, kRectangle, 10, "new_body"));
  }
  const auto unnamed = [](const mitcad::geometry::Shape& shape) {
    int count = 0;
    for (int i = 0; i < shape.face_count(); ++i) {
      count += shape.face_names(i).empty() ? 1 : 0;
    }
    return count;
  };
  const auto clipOne = [&](const std::string& plane, const char* body) {
    return document->analysis_shape(R"({"shape":"clip","plane":)" + plane + R"(,"body":")" + body + "\"}");
  };
  const auto clipAll = [&](const std::string& plane, const std::string& bodies) {
    return document->analysis_clips(R"({"plane":)" + plane + R"(,"bodies":[)" + bodies + "]}");
  };

  // At x = 40: F2.b0 behind, F4.b0 across, F6.b0 in front; F9.b0 is none.
  const std::string at40 = R"({"origin":[40,0,0],"normal":[1,0,0]})";
  const auto clips = clipAll(at40, R"({"body":"F2.b0"},{"body":"F4.b0"},{"body":"F9.b0"},{"body":"F6.b0"})");
  CHECK(clips->count() == 4);
  CHECK(clips->shape(0) && clips->shape(0) == document->body_shape("F2.b0"));
  CHECK(clipOne(at40, "F2.b0") == document->body_shape("F2.b0"));
  CHECK(std::string(clips->error(0)).empty());
  const auto across = clips->shape(1);
  const auto alone = clipOne(at40, "F4.b0");
  CHECK(across && alone && near(mitcad::geometry::volume(*across), 2000.0) &&
        near(mitcad::geometry::volume(*alone), 2000.0));
  CHECK(across && alone && across->face_count() == alone->face_count() && unnamed(*across) == 1 &&
        unnamed(*alone) == 1);
  CHECK(!clips->shape(2) && contains(std::string(clips->error(2)), "F9.b0"));
  const auto front = clips->shape(3);
  CHECK(front && !TopExp_Explorer(front->occt(), TopAbs_FACE).More());
  const auto frontAlone = clipOne(at40, "F6.b0");
  CHECK(frontAlone && !TopExp_Explorer(frontAlone->occt(), TopAbs_FACE).More());

  // At y = 5 the plane crosses all three: each clipped together as alone.
  const std::string at5 = R"({"origin":[0,5,0],"normal":[0,1,0]})";
  const auto all = clipAll(at5, R"({"body":"F2.b0"},{"body":"F4.b0"},{"body":"F6.b0"})");
  CHECK(all->count() == 3);
  const char* uids[] = {"F2.b0", "F4.b0", "F6.b0"};
  for (std::size_t i = 0; i < 3 && i < all->count(); ++i) {
    const auto together = all->shape(i);
    const auto single = clipOne(at5, uids[i]);
    CHECK(together && single && near(mitcad::geometry::volume(*together), 1000.0) &&
          near(mitcad::geometry::volume(*single), 1000.0));
    CHECK(together && single && together->face_count() == single->face_count() &&
          unnamed(*together) == unnamed(*single));
    if (together) {
      const auto box = mitcad::geometry::bounding_box(*together);
      CHECK(!box.empty && near(box.min.X(), 30.0 * static_cast<double>(i)) && near(box.max.Y(), 5.0));
    }
  }
  CHECK(throws_with([&] { clipAll(at5, R"({"uid":"F2.b0"})"); }, "uid"));

  // The world section at x = 40 meets F4.b0 only: 20 x 10 mm. (JSON
  // object keys are sorted, so the first area is the total.)
  const std::string world(document->query(R"({"query":"section","world":true,"plane":)" + at40 + "}"));
  const auto at = world.find("\"area\":");
  CHECK(at != std::string::npos && near(std::strtod(world.c_str() + at + 7, nullptr), 200.0));
}

// The first "area" of a section answer: the total (JSON object keys are
// sorted); -1 without one.
double total_area(const std::string& answer) {
  const auto at = answer.find("\"area\":");
  return at == std::string::npos ? -1.0 : std::strtod(answer.c_str() + at + 7, nullptr);
}

// The TShapes of a shape's faces, edges and vertices.
std::set<const void*> sub_shapes(const TopoDS_Shape& shape) {
  std::set<const void*> found;
  for (const TopAbs_ShapeEnum type : {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX}) {
    for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
      found.insert(it.Current().TShape().get());
    }
  }
  return found;
}

// Section Analysis off the UI thread (mitcad#438): clips and the section
// query prepared from the document and worked out on another thread,
// without it, give what the document gave when they were prepared, also
// after it changed. What the other thread reads is detached when they are
// prepared: a body the plane crosses as a copy that shares no face, edge
// or vertex with it, with its names (the view may mesh the body meanwhile),
// one the plane passes as itself with its box kept; a body clipped comes
// back as what is left of its copy, one left whole as its own shape. A stop
// asked of the running thread's geometry makes the clips not started by
// then fail as cancelled.
void test_prepared_section_analysis() {
  auto document = mitcad::new_document();
  // Blocks of 20 x 20 x 10 at x = 0, 30 and 60 (F2.b0, F4.b0, F6.b0).
  for (int i = 0; i < 3; ++i) {
    const std::string sketch = "F" + std::to_string(2 * i + 1);
    run(*document, R"({"cmd":"sketch.create"})");
    run(*document, R"({"cmd":"sketch.add_rectangle","sketch":")" + sketch + R"(","corner":[)" +
                       std::to_string(30 * i) + R"(,0],"width":20,"height":20})");
    run(*document, extrude(sketch, kRectangle, 10, "new_body"));
  }
  const auto unnamed = [](const mitcad::geometry::Shape& shape) {
    int count = 0;
    for (int i = 0; i < shape.face_count(); ++i) {
      count += shape.face_names(i).empty() ? 1 : 0;
    }
    return count;
  };
  const std::string at5 = R"({"origin":[0,5,0],"normal":[0,1,0]})";
  const std::string at40 = R"({"origin":[40,0,0],"normal":[1,0,0]})";
  const std::string sectionAt5 = R"({"query":"section","world":true,"plane":)" + at5 + "}";
  const auto cuts = document->prepare_clips(R"({"plane":)" + at5 +
                                            R"(,"bodies":[{"body":"F2.b0"},{"body":"F9.b0"},{"body":"F6.b0"}]})");
  // F2.b0 lies behind x = 40: left whole.
  const auto whole = document->prepare_clips(R"({"plane":)" + at40 + R"(,"bodies":[{"body":"F2.b0"}]})");
  const auto section = document->prepare_query(sectionAt5);
  const double now = total_area(std::string(document->query(sectionAt5)));
  CHECK(near(now, 600.0));
  const auto single = document->analysis_shape(R"({"shape":"clip","plane":)" + at5 + R"(,"body":"F6.b0"})");
  const auto body = document->body_shape("F6.b0");

  // What the other thread reads is detached when it is prepared: the
  // bodies the plane crosses as copies that share no face, edge or vertex
  // with them; the one it passes as the body itself, whose kept box alone
  // its clip reads.
  const char* crossed[] = {"F2.b0", nullptr, "F6.b0"};
  for (std::size_t i = 0; i < 3; ++i) {
    const auto input = cuts->input(i);
    if (crossed[i] == nullptr) {
      CHECK(!input && !cuts->detached(i)); // F9.b0: an error
      continue;
    }
    const auto own = document->body_shape(crossed[i]);
    CHECK(input && own && cuts->detached(i) && input != own);
    if (input && own) {
      const std::set<const void*> parts = sub_shapes(own->occt());
      int shared = 0;
      for (const void* part : sub_shapes(input->occt())) {
        shared += parts.count(part) != 0 ? 1 : 0;
      }
      CHECK(shared == 0);
      CHECK(input->face_count() == own->face_count() && unnamed(*input) == unnamed(*own));
    }
  }
  const auto passed = whole->input(0);
  CHECK(passed && !whole->detached(0) && passed == document->body_shape("F2.b0"));
  CHECK(passed && passed->bounds().has_value());
  CHECK(throws_with([&] { document->prepare_query(R"({"query":"properties"})"); }, "prepared query"));

  // The last block is taken back: what was prepared still has it.
  run(*document, R"({"cmd": "undo"})");
  CHECK(!document->body_shape("F6.b0"));
  CHECK(near(total_area(std::string(document->query(sectionAt5))), 400.0));

  std::optional<rust::Box<mitcad::ClippedBodies>> clipped;
  std::optional<rust::Box<mitcad::ClippedBodies>> kept;
  std::string answer;
  std::thread worker([&] {
    clipped.emplace(cuts->run());
    kept.emplace(whole->run());
    try {
      answer = std::string(section->run());
    } catch (const rust::Error& error) {
      answer = error.what();
    }
  });
  worker.join();
  CHECK(near(total_area(answer), now));
  CHECK(clipped && (*clipped)->count() == 3);
  if (clipped && (*clipped)->count() == 3) {
    CHECK((*clipped)->shape(0) && near(mitcad::geometry::volume(*(*clipped)->shape(0)), 1000.0));
    CHECK(!(*clipped)->shape(1) && contains(std::string((*clipped)->error(1)), "F9.b0"));
    const auto last = (*clipped)->shape(2);
    CHECK(last && single && near(mitcad::geometry::volume(*last), 1000.0));
    CHECK(last && single && last->face_count() == single->face_count() && unnamed(*last) == unnamed(*single) &&
          unnamed(*last) == 1);
    if (last && body) {
      const std::set<const void*> own = sub_shapes(body->occt());
      int shared = 0;
      for (const void* part : sub_shapes(last->occt())) {
        shared += own.count(part) != 0 ? 1 : 0;
      }
      CHECK(shared == 0);
      // The single clip keeps the faces the cut leaves as they are.
      int keeps = 0;
      for (const void* part : sub_shapes(single->occt())) {
        keeps += own.count(part) != 0 ? 1 : 0;
      }
      CHECK(keeps > 0);
    }
  }
  CHECK(kept && (*kept)->count() == 1 && (*kept)->shape(0) == document->body_shape("F2.b0"));

  // Stopped before they start: every clip fails as cancelled.
  mitcad::geometry::CancelFlag stop;
  stop.cancel();
  std::optional<rust::Box<mitcad::ClippedBodies>> stopped;
  std::thread stopping([&] {
    const mitcad::geometry::CancelScope scope(stop);
    stopped.emplace(cuts->run());
  });
  stopping.join();
  CHECK(stopped && (*stopped)->count() == 3);
  if (stopped && (*stopped)->count() == 3) {
    CHECK(!(*stopped)->shape(0) && contains(std::string((*stopped)->error(0)), "cancel"));
    CHECK(!(*stopped)->shape(2) && contains(std::string((*stopped)->error(2)), "cancel"));
  }
}

// Says to stop once it was asked `answers` times.
class StopAfter final : public mitcad::geometry::CancelSource {
public:
  explicit StopAfter(int answers) : m_answers(answers) {}
  bool cancel_requested() const noexcept override { return ++m_asked > m_answers; }
  int asked() const { return m_asked; }

private:
  int m_answers;
  mutable std::atomic<int> m_asked{0};
};

// The measure of a body stops where the thread's operations are asked to
// (mitcad#7910: the selection card's reads held every menu until the whole
// body was measured), and the next one goes on with the faces left.
void test_body_measure_stopped_goes_on() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(30.0, 20.0, 10.0).Shape();
  const auto measure = [](const mitcad::geometry::Shape& body, const StopAfter& source) {
    const mitcad::geometry::CancelScope scope(source);
    return mitcad::bridge::analysis_measure(body, rust::Str());
  };
  constexpr int kNever = 1000000;
  const StopAfter none(kNever);
  const auto whole = measure(mitcad::geometry::Shape(block), none);
  CHECK(near(whole.volume, 6000.0) && near(whole.area, 2200.0));

  const mitcad::geometry::Shape body(block);
  const StopAfter soon(none.asked() / 2);
  std::string error;
  try {
    measure(body, soon);
  } catch (const std::exception& e) {
    error = e.what();
  }
  CHECK(contains(error, "cancel"));
  const StopAfter rest(kNever);
  const auto found = measure(body, rest);
  CHECK(rest.asked() < none.asked());
  CHECK(found.volume == whole.volume && found.area == whole.area);
}

// Section Analysis' copies of the bodies kept (mitcad#3086): a body the
// plane crosses is copied once, with copies of its meshes, and each later
// distance's round reads that copy instead of a new one made on the UI
// thread. Each round clips a copy of its own of it: what it leaves shares
// no face, edge or vertex with the kept copy, the body or another round's,
// and the faces the plane leaves as they are keep their meshes.
void test_section_copies_kept() {
  auto document = mitcad::new_document();
  run(*document, R"({"cmd":"sketch.create"})");
  run(*document, R"({"cmd":"sketch.add_rectangle","sketch":"F1","corner":[0,0],"width":20,"height":20})");
  run(*document, extrude("F1", kRectangle, 10, "new_body"));
  const auto body = document->body_shape("F2.b0");
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  // Meshed as the view meshes the bodies it shows.
  BRepMesh_IncrementalMesh(body->occt(), 0.1);
  const auto across = [](int y) {
    return R"({"plane":{"origin":[0,)" + std::to_string(y) + R"(,0],"normal":[0,1,0]},"bodies":[{"body":"F2.b0"}]})";
  };
  const auto at5 = document->prepare_clips(across(5));
  const auto at15 = document->prepare_clips(across(15));
  const auto copy = at5->input(0);
  CHECK(copy && at5->detached(0) && at15->detached(0) && copy == at15->input(0) && copy != body);
  if (copy) {
    int meshed = 0;
    for (TopExp_Explorer it(copy->occt(), TopAbs_FACE); it.More(); it.Next()) {
      TopLoc_Location location;
      meshed += BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location).IsNull() ? 0 : 1;
    }
    CHECK(meshed == copy->face_count());
  }
  std::optional<rust::Box<mitcad::ClippedBodies>> left5;
  std::optional<rust::Box<mitcad::ClippedBodies>> left15;
  std::thread worker([&] {
    left5.emplace(at5->run());
    left15.emplace(at15->run());
  });
  worker.join();
  const auto five = left5 && (*left5)->count() == 1 ? (*left5)->shape(0) : nullptr;
  const auto fifteen = left15 && (*left15)->count() == 1 ? (*left15)->shape(0) : nullptr;
  CHECK(five && near(mitcad::geometry::volume(*five), 1000.0));
  CHECK(fifteen && near(mitcad::geometry::volume(*fifteen), 3000.0));
  if (!five || !fifteen || !copy) {
    return;
  }
  const auto shared = [](const TopoDS_Shape& a, const TopoDS_Shape& b) {
    const std::set<const void*> parts = sub_shapes(b);
    int count = 0;
    for (const void* part : sub_shapes(a)) {
      count += parts.count(part) != 0 ? 1 : 0;
    }
    return count;
  };
  CHECK(shared(five->occt(), copy->occt()) == 0);
  CHECK(shared(five->occt(), body->occt()) == 0);
  CHECK(shared(five->occt(), fifteen->occt()) == 0);
  // The face at y = 0, which the plane leaves as it is, has its mesh.
  int meshed = 0;
  for (TopExp_Explorer it(five->occt(), TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    meshed += BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location).IsNull() ? 0 : 1;
  }
  CHECK(meshed > 0);
  // Prepared again: the same kept copy.
  CHECK(document->prepare_clips(across(7))->input(0) == copy);
}

// A body an assembly places many times, cut by one round (mitcad#8164): it
// is copied once for all its placements, also in the first section, and the
// placements the plane cuts alike get one clip, which the view then meshes
// once. Another place on the body is another clip; one taken away is the
// same empty shape at every distance, one the plane passes its own shape.
// The totals count every placement.
void test_repeated_bodies_cut_once() {
  auto document = mitcad::new_document();
  // Blocks of 20 x 20 x 10 (F2.b0): O1 and O2 in one row, O3 7 mm back,
  // O4 beyond the plane y = 5 and O5 behind it.
  run(*document, R"({"cmd":"create_component","name":"Block"})");
  run(*document, R"({"cmd":"sketch.create"})");
  run(*document, R"({"cmd":"sketch.add_rectangle","sketch":"F1","corner":[0,0],"width":20,"height":20})");
  run(*document, extrude("F1", kRectangle, 10, "new_body"));
  run(*document, R"({"cmd":"activate_component","component":"C0"})");
  for (const char* place : {"[30.1,0,0.7]", "[60,-7,0]", "[90,100,0]", "[120,-50,0]"}) {
    run(*document, std::string(R"({"cmd":"copy_occurrence","occurrence":"Block:1","transform":{"translation":)") +
                       place + "}}");
  }
  const auto body = document->body_shape("F2.b0");
  CHECK(body && !body->kept_section_copy());
  const auto across = [](int y) {
    std::string request = R"({"plane":{"origin":[0,)" + std::to_string(y) + R"(,0],"normal":[0,1,0]},"bodies":[)";
    for (int i = 1; i <= 5; ++i) {
      request += std::string(i > 1 ? "," : "") + R"({"body":"F2.b0","occurrence":"O)" + std::to_string(i) + "\"}";
    }
    return request + "]}";
  };
  const auto at5 = document->prepare_clips(across(5));
  const auto copy = at5->input(0);
  CHECK(copy && at5->detached(0) && copy != body && at5->input(1) == copy && at5->input(2) == copy);
  CHECK(!at5->detached(3) && at5->input(3) == body && !at5->detached(4) && at5->input(4) == body);
  const auto left5 = at5->run();
  const auto left4 = document->prepare_clips(across(4))->run();
  CHECK(left5->count() == 5 && left4->count() == 5);
  if (left5->count() != 5 || left4->count() != 5) {
    return;
  }
  for (std::size_t i = 0; i < 5; ++i) {
    CHECK(left5->shape(i) && std::string(left5->error(i)).empty());
  }
  CHECK(left5->shape(0) == left5->shape(1) && left5->shape(0) != left5->shape(2));
  CHECK(left5->shape(0) && near(mitcad::geometry::volume(*left5->shape(0)), 1000.0));
  CHECK(left5->shape(2) && near(mitcad::geometry::volume(*left5->shape(2)), 2400.0));
  CHECK(left5->shape(3) && !TopExp_Explorer(left5->shape(3)->occt(), TopAbs_FACE).More());
  CHECK(left5->shape(3) == left4->shape(3) && left5->shape(0) != left4->shape(0));
  CHECK(left5->shape(4) == body);
  CHECK(near(total_area(std::string(document->query(
                 R"({"query":"section","world":true,"plane":{"origin":[0,5,0],"normal":[0,1,0]}})"))),
             600.0));
}

// Background computation (P7): a document computed on another thread.

// A thread that runs one job at a time and hands the document back, as the
// application's worker does (app/framework/ModelWorker.hpp).
class TestWorker {
public:
  TestWorker() : m_thread([this] { loop(); }) {}
  ~TestWorker() {
    {
      const std::lock_guard<std::mutex> lock(m_mutex);
      m_stop = true;
    }
    m_wake.notify_all();
    m_thread.join();
  }
  TestWorker(const TestWorker&) = delete;
  TestWorker& operator=(const TestWorker&) = delete;

  void start(std::function<void()> job) {
    {
      const std::lock_guard<std::mutex> lock(m_mutex);
      m_job = std::move(job);
      m_done = false;
    }
    m_wake.notify_all();
  }

  void wait() {
    std::unique_lock<std::mutex> lock(m_mutex);
    m_wake.wait(lock, [this] { return m_done; });
  }

  std::thread::id id() const { return m_thread.get_id(); }

private:
  void loop() {
    std::unique_lock<std::mutex> lock(m_mutex);
    for (;;) {
      m_wake.wait(lock, [this] { return m_stop || m_job; });
      if (m_stop) {
        return;
      }
      std::function<void()> job = std::move(m_job);
      m_job = nullptr;
      lock.unlock();
      job();
      lock.lock();
      m_done = true;
      m_wake.notify_all();
    }
  }

  std::mutex m_mutex;
  std::condition_variable m_wake;
  std::function<void()> m_job;
  bool m_done = true;
  bool m_stop = false;
  std::thread m_thread; // last: it starts when the rest is ready
};

// A recompute on another thread reports its progress here; a cancel from
// here stops it with the model's error, and the document stays as it was,
// ready for the next computation.
void test_job_cancelled_from_another_thread() {
  auto document = mitcad::load_document(kDesignFile); // 6 features, none computed
  const rust::Box<mitcad::JobControl> control = mitcad::new_job_control();
  control->set_test_delay(200); // each evaluation takes 200 ms longer
  document->attach_job(*control);
  std::string error;
  std::thread worker([&] {
    try {
      document->command(R"({"cmd": "recompute"})");
    } catch (const rust::Error& e) {
      error = e.what();
    }
  });
  // Cancel while the second feature is evaluated: the first is kept.
  const auto start = std::chrono::steady_clock::now();
  while (control->progress().evaluated < 1 &&
         std::chrono::steady_clock::now() - start < std::chrono::seconds(60)) {
    std::this_thread::sleep_for(std::chrono::milliseconds(2));
  }
  std::this_thread::sleep_for(std::chrono::milliseconds(50));
  const mitcad::JobProgress progress = control->progress();
  CHECK(progress.position == 1 && progress.total == 6 && progress.evaluated == 1);
  CHECK(std::string(progress.feature) == "Extrude1" && !progress.cancelled);
  control->cancel();
  worker.join();
  CHECK(error == "the computation was canceled");
  CHECK(control->is_cancelled() && control->progress().cancelled);
  CHECK(control->progress().evaluated == 1);
  document->detach_job();
  CHECK(body_count(*document) == 0); // nothing taken
  // Without the job: the feature evaluated before the cancel is cached.
  CHECK(contains(run(*document, R"({"cmd": "recompute"})"), R"("recomputed":5)"));
  CHECK(near(body_volume(*document), example_volume(20.0)));
}

// A cancel stops a long kernel operation inside it (P7e): a modelled thread
// (OCCT's sweeps and boolean cut, seconds in a debug build) cancelled while
// it is evaluated fails the command within a second, and what it stopped
// short is not cached: the edit without the job evaluates and cuts it.
void test_kernel_operation_cancelled_inside() {
  auto document = mitcad::new_document();
  run(*document, R"({"cmd": "sketch.create"})");
  run(*document, sketch_circle("F1", 0, 0, 10));
  run(*document, extrude("F1", "r{c1}", 20, "new_body"));
  const std::string thread =
      R"j({"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
          "thread": {"designation": "M10x1.5", "class": "6g"})j";
  run(*document, R"({"cmd": "add_feature", "def": )" + thread + "}}");
  const double rod = kPi * 25.0 * 20.0;
  CHECK(near(body_volume(*document), rod));
  const std::string modelled = R"({"cmd": "edit_feature", "uid": "F3", "def": )" + thread +
                               R"(, "modeled": true}})";

  const rust::Box<mitcad::JobControl> control = mitcad::new_job_control();
  document->attach_job(*control);
  std::string error;
  std::thread worker([&] {
    try {
      document->command(modelled);
    } catch (const rust::Error& e) {
      error = e.what();
    }
  });
  const auto start = std::chrono::steady_clock::now();
  while (std::string(control->progress().feature) != "Thread1" &&
         std::chrono::steady_clock::now() - start < std::chrono::seconds(60)) {
    std::this_thread::sleep_for(std::chrono::milliseconds(2));
  }
  std::this_thread::sleep_for(std::chrono::milliseconds(300));
  const auto requested = std::chrono::steady_clock::now();
  control->cancel();
  worker.join();
  const double after =
      std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - requested).count();
  std::printf("test_bridge: the modelled thread stopped %.0f ms after the cancel\n", after);
  CHECK(error == "the computation was canceled");
  CHECK(mitcad::test_time::within(after / 1000.0, 1.0, "stopping the modelled thread after the cancel"));
  document->detach_job();
  CHECK(near(body_volume(*document), rod)); // still cosmetic

  const std::string result = run(*document, modelled);
  CHECK(contains(result, R"("error":null)"));
  CHECK(std::abs(body_volume(*document) - 1302.830611500115) < 1e-3 * 1302.830611500115);
}

// Waits until the kernel calls a cancel or the time limit gave up have
// returned (mitcad#1917), so that the process ends with none running.
void wait_for_abandoned_calls() {
  const auto start = std::chrono::steady_clock::now();
  while (mitcad::abandoned_imports() > 0 && std::chrono::steady_clock::now() - start < std::chrono::seconds(30)) {
    std::this_thread::sleep_for(std::chrono::milliseconds(20));
  }
  CHECK(mitcad::abandoned_imports() == 0);
}

// A fillet whose kernel call does not return (a test hang, deaf to every
// cancel, as OCCT's fillet that never looked at its progress range,
// mitcad#1917): a cancel fails the command within a second, the document
// stays as it was; without the job the kernel's time limit fails the
// feature in words, and the document goes on (a later change computes).
void test_kernel_call_given_up() {
  auto document = mitcad::new_demo_document(); // d3: the extrusion's height
  run(*document, fillet(quoted(corner1("F2")), 2)); // d4: the fillet's radius
  const double before = body_volume(*document);
  mitcad::set_test_kernel_hang(3.0);

  const rust::Box<mitcad::JobControl> control = mitcad::new_job_control();
  document->attach_job(*control);
  std::string error;
  std::thread worker([&] {
    try {
      document->command(set("d4", 3));
    } catch (const rust::Error& e) {
      error = e.what();
    }
  });
  const auto start = std::chrono::steady_clock::now();
  while (std::string(control->progress().feature) != "Fillet1" &&
         std::chrono::steady_clock::now() - start < std::chrono::seconds(60)) {
    std::this_thread::sleep_for(std::chrono::milliseconds(2));
  }
  std::this_thread::sleep_for(std::chrono::milliseconds(300));
  const auto requested = std::chrono::steady_clock::now();
  control->cancel();
  worker.join();
  const double after =
      std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - requested).count();
  std::printf("test_bridge: the hanging fillet was given up %.0f ms after the cancel\n", after);
  CHECK(error == "the computation was canceled");
  // Not scaled for a slower machine: the hang's 3 s must not fit in it.
  CHECK(after < 1000);
  CHECK(mitcad::abandoned_imports() >= 1);
  document->detach_job();
  CHECK(near(body_volume(*document), before));

  // The time limit, without a job.
  const double limit = mitcad::kernel_time_limit();
  mitcad::set_kernel_time_limit(1.0);
  const auto timed = std::chrono::steady_clock::now();
  std::string result;
  try {
    result = std::string(document->command(set("d4", 3)));
  } catch (const rust::Error& e) {
    result = e.what();
  }
  std::printf("test_bridge: at the time limit: %.300s\n", result.c_str());
  const double took =
      std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - timed).count();
  std::printf("test_bridge: the hanging fillet failed after %.0f ms at the time limit\n", took);
  CHECK(contains(result, "the geometry kernel did not finish within 1 s"));
  CHECK(took < 2500);
  mitcad::set_test_kernel_hang(0.0);
  mitcad::set_kernel_time_limit(limit);
  // The document goes on: another radius computes.
  CHECK(contains(run(*document, set("d4", 2.5)), R"("error":null)"));
  wait_for_abandoned_calls();
}

// The other kernel calls that may not return (mitcad#1922), one of each
// family: a shell and an offset face (OCCT's offset), a coil (a helical
// sweep without a progress range), a deleted face (OCCT's defeaturing
// heals the body), a tapered Extrude Cut (the steps that lean its tool's
// walls, mitcad#4673) and a Move Face of two faces (mitcad#8153). With the
// test hang (deaf to every cancel), a Cancel rejects the feature's command
// within a second and the body stays as it was; at the kernel's time limit
// the feature fails in words and keeps the body (but the tapered extrusion
// and the Move Face, given up on a cancel only, compute). That failure is
// the feature's result, kept in the cache for its inputs (mitcad#1917), so
// without the hang the feature computes once its inputs changed: the block
// 25 high, the coil's pitch 12.
void test_kernel_calls_given_up_by_family() {
  struct Case {
    const char* name; // the feature's name while it computes
    std::string add;  // its add_feature
    std::string again; // the same with other inputs, after the block's height changed
    bool on_cancel_only = false; // never given up at the time limit
  };
  const std::string top = "F2:end(" + kRectangle + ")";
  const std::vector<Case> cases = {
      {"Shell1", R"({"cmd": "add_feature", "def": {"type": "shell", "body": "F2.b0", "faces": [")" + top +
                     R"("], "inside": 2}})",
       ""},
      {"OffsetFace1", R"({"cmd": "add_feature", "def": {"type": "offset_face", "body": "F2.b0", "faces": [")" +
                          top + R"("], "distance": 5}})",
       ""},
      {"Coil1", R"({"cmd": "add_feature", "def": {"type": "coil", "plane": "xy", "center": [0, 100],)"
                R"( "diameter": 40, "helix": {"type": "revolutions_and_pitch", "revolutions": 3, "pitch": 10},)"
                R"( "section_size": 4, "operation": "new_body"}})",
                R"({"cmd": "add_feature", "def": {"type": "coil", "plane": "xy", "center": [0, 100],)"
                R"( "diameter": 40, "helix": {"type": "revolutions_and_pitch", "revolutions": 3, "pitch": 12},)"
                R"( "section_size": 4, "operation": "new_body"}})"},
      // The rounding of the vertical edge at corner 1 (Fillet1, F3), deleted.
      {"DeleteFace1", R"({"cmd": "add_feature", "def": {"type": "delete_face", "body": "F2.b0", "faces": [")" +
                          std::string("F3:fillet(") + corner1("F2") + ")\"]}}",
       ""},
      // A tapered Extrude Cut (mitcad#4673, GitHub mitcad/Mitcad#1625): the
      // block's own rectangle 5 mm up into it, its walls leaned in by
      // 0.1 rad; the tapered tool's call is given up on the cancel (not at
      // the time limit, below), the untapered extrusions' run on the
      // evaluation's thread as before.
      {"Extrude2", R"({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": ")" +
                       kRectangle +
                       R"("}], "extent": {"type": "distance", "distance": 5, "taper": -0.1}, "operation": "cut",)"
                       R"( "participants": ["F2.b0"]}})",
       "", true},
      // Two faces moved at once (mitcad#8153, GitHub mitcad/Mitcad#2156): the
      // block's top and its side at x = 60, 5 mm up. Given up on the cancel
      // only, as the tapered extrusion.
      {"MoveFace1", R"({"cmd": "add_feature", "def": {"type": "move_face", "body": "F2.b0", "faces": [")" + top +
                        R"j(", "F2:side(c2[c1,c3])"], "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 5}}})j",
       "", true},
  };
  const double limit = mitcad::kernel_time_limit();
  for (const Case& c : cases) {
    auto document = mitcad::new_demo_document(); // 60 x 40 x 20
    if (std::string(c.name) == "DeleteFace1") {
      run(*document, fillet(quoted(corner1("F2")), 2));
    }
    const double before = body_volume(*document);
    mitcad::set_test_kernel_hang(3.0);

    // A cancel.
    const rust::Box<mitcad::JobControl> control = mitcad::new_job_control();
    document->attach_job(*control);
    std::string error;
    std::thread worker([&] {
      try {
        document->command(c.add);
      } catch (const rust::Error& e) {
        error = e.what();
      }
    });
    const auto start = std::chrono::steady_clock::now();
    while (std::string(control->progress().feature) != c.name &&
           std::chrono::steady_clock::now() - start < std::chrono::seconds(60)) {
      std::this_thread::sleep_for(std::chrono::milliseconds(2));
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(300));
    const auto requested = std::chrono::steady_clock::now();
    control->cancel();
    worker.join();
    const double after =
        std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - requested).count();
    std::printf("test_bridge: the hanging %s was given up %.0f ms after the cancel\n", c.name, after);
    CHECK(error == "the computation was canceled");
    CHECK(after < 1000);
    document->detach_job();
    CHECK(near(body_volume(*document), before));

    // The time limit, without a job.
    mitcad::set_kernel_time_limit(1.0);
    const auto timed = std::chrono::steady_clock::now();
    std::string result;
    try {
      result = std::string(document->command(c.add));
    } catch (const rust::Error& e) {
      result = e.what();
    }
    const double took =
        std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - timed).count();
    if (c.on_cancel_only) {
      // A tapered extrusion is given up on a cancel only, never at the
      // time limit: valid ones of long outlines take minutes (mitcad#2881),
      // so this one waits out the hang and computes. So does a Move Face,
      // and the call given up before it, which returned meanwhile, changed
      // nothing: the block is moved once.
      std::printf("test_bridge: the hanging %s computed after %.0f ms past the time limit\n", c.name, took);
      CHECK(contains(result, R"("error":null)"));
      CHECK(took >= 2900);
      const double made = body_volume(*document);
      CHECK(std::string(c.name) == "MoveFace1" ? near(made, before + 60.0 * 40.0 * 5.0) : made < before);
    } else {
      std::printf("test_bridge: the hanging %s failed after %.0f ms at the time limit\n", c.name, took);
      CHECK(contains(result, std::string("\"name\":\"") + c.name + "\""));
      CHECK(contains(result, "the geometry kernel did not finish within 1 s"));
      CHECK(took < 2500);
      CHECK(near(body_volume(*document), before));
    }
    mitcad::set_test_kernel_hang(0.0);
    mitcad::set_kernel_time_limit(limit);

    // Without the hang the feature computes on other inputs.
    run(*document, R"({"cmd": "undo"})");
    run(*document, set("d3", 25));
    const std::string computed = run(*document, c.again.empty() ? c.add : c.again);
    if (!contains(computed, R"("error":null)")) {
      std::fprintf(stderr, "%s without the hang: %.400s\n", c.name, computed.c_str());
    }
    CHECK(contains(computed, R"("error":null)"));
  }
  wait_for_abandoned_calls();
}

void set_env(const char* name, const char* value);
void unset_env(const char* name);

// A Shell whose offset the geometry kernel refused and whose cavity then runs
// past the kernel's time limit (mitcad#7098, a planter's Shell that showed
// its spinner for minutes): given up at the limit it fails with why the
// offset failed, not only with the time; without the refusal the same shell
// computes.
void test_shell_given_up_says_why() {
  auto document = mitcad::new_demo_document(); // 60 x 40 x 20
  const double before = body_volume(*document);
  const auto shell = [](int wall) {
    return R"({"cmd": "add_feature", "def": {"type": "shell", "body": "F2.b0", "faces": ["F2:end()" + kRectangle +
           R"~()"], "inside": )~" + std::to_string(wall) + "}}";
  };
  const double limit = mitcad::kernel_time_limit();
  mitcad::set_kernel_time_limit(1.0);
  set_env("MITCAD_TEST_OCCT_REFUSES", "shell offset, cavity hangs");
  std::string result;
  try {
    result = std::string(document->command(shell(2)));
  } catch (const rust::Error& e) {
    result = e.what();
  }
  unset_env("MITCAD_TEST_OCCT_REFUSES");
  mitcad::set_kernel_time_limit(limit);
  std::printf("test_bridge: the shell given up in its cavity: %.600s\n", result.c_str());
  CHECK(contains(result, "the geometry kernel cannot join the offsets of the faces into the inside of the wall"));
  CHECK(near(body_volume(*document), before));
  run(*document, R"({"cmd": "undo"})");
  CHECK(contains(run(*document, shell(3)), R"("error":null)"));
  CHECK(body_volume(*document) < before);
  wait_for_abandoned_calls();
}

// Booleans whose kernel call does not look for the cancel (mitcad#6181: a
// cut of two nearly coincident bodies ran on for 110 s): an Extrude's Cut
// and Join and a Combine's cut and join. With the booleans' test hang (deaf
// to every cancel) a Cancel rejects each command within a second and the
// document is as it was. At the kernel's time limit a boolean does not fail
// (one that takes minutes still computes): a Combine that waits past the
// limit computes. Without the hang each command computes.
void test_booleans_given_up() {
  struct Case {
    const char* name; // the feature's name while it computes
    std::string add;  // its add_feature
    double volume;    // the block's, once it computed
  };
  const auto combine = [](const char* operation) {
    return std::string(R"({"cmd": "add_feature", "def": {"type": "combine", "target": "F2.b0", "tools": ["F4.b0"],)"
                       R"( "operation": ")") +
           operation + R"("}})";
  };
  const double block = 60.0 * 40.0 * 20.0;
  // The second box, 20 x 40 x 10, overlaps the block over 10 x 40 x 10.
  const double common = 10.0 * 40.0 * 10.0;
  const double box = 20.0 * 40.0 * 10.0;
  const std::string participants = R"(["F2.b0"])";
  const std::vector<Case> cases = {
      {"Extrude3", extrude("F3", kRectangle, 10, "cut", participants), block - common},
      {"Extrude3", extrude("F3", kRectangle, 10, "join", participants), block + box - common},
      {"Combine1", combine("cut"), block - common},
      {"Combine1", combine("join"), block + box - common},
  };
  const auto timeline = [](const mitcad::Document& document) {
    return std::string(document.query(R"({"query": "timeline"})"));
  };
  const double limit = mitcad::kernel_time_limit();
  for (const Case& c : cases) {
    auto document = mitcad::new_demo_document(); // F1, F2: 60 x 40 x 20
    run(*document, R"({"cmd": "sketch.create"})");
    run(*document, sketch_rectangle("F3", 50, 0, 20, 40));
    run(*document, extrude("F3", kRectangle, 10, "new_body")); // F4
    const std::string before = timeline(*document);
    CHECK(near(body_volume(*document), block));
    CHECK(near(body_volume(*document, "F4.b0"), box));

    mitcad::set_test_boolean_hang(3.0);
    const rust::Box<mitcad::JobControl> control = mitcad::new_job_control();
    document->attach_job(*control);
    std::string error;
    std::thread worker([&] {
      try {
        document->command(c.add);
      } catch (const rust::Error& e) {
        error = e.what();
      }
    });
    const auto start = std::chrono::steady_clock::now();
    while (std::string(control->progress().feature) != c.name &&
           std::chrono::steady_clock::now() - start < std::chrono::seconds(60)) {
      std::this_thread::sleep_for(std::chrono::milliseconds(2));
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(300));
    const auto requested = std::chrono::steady_clock::now();
    control->cancel();
    worker.join();
    const double after =
        std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - requested).count();
    std::printf("test_bridge: the hanging boolean of %s was given up %.0f ms after the cancel\n", c.name, after);
    CHECK(error == "the computation was canceled");
    // Not scaled for a slower machine: the hang's 3 s must not fit in it.
    CHECK(after < 1000);
    CHECK(mitcad::abandoned_imports() >= 1);
    document->detach_job();
    mitcad::set_test_boolean_hang(0.0);
    CHECK(timeline(*document) == before);
    CHECK(near(body_volume(*document), block));
    CHECK(near(body_volume(*document, "F4.b0"), box));

    // The last one waits past the kernel's time limit first, and computes.
    const bool past_the_limit = &c == &cases.back();
    if (past_the_limit) {
      mitcad::set_kernel_time_limit(0.2);
      mitcad::set_test_boolean_hang(0.6);
    }
    const std::string computed = run(*document, c.add);
    mitcad::set_test_boolean_hang(0.0);
    mitcad::set_kernel_time_limit(limit);
    if (!contains(computed, R"("error":null)")) {
      std::fprintf(stderr, "%s without the cancel: %.400s\n", c.name, computed.c_str());
    }
    CHECK(contains(computed, R"("error":null)"));
    CHECK(near(body_volume(*document), c.volume));
  }
  wait_for_abandoned_calls();
}

// Check Geometry's kernel calls are given up too (mitcad#7139, GitHub
// mitcad/Mitcad#2008: a check went on for over 20 minutes after its Cancel).
// OCCT's own checks stop at the cancel by themselves (mitcad#7907,
// geometry.geometry_check); here a call that does not. With the test hang
// (deaf to every cancel) the job's Cancel ends the query within a second with the
// cancel alone; one cancelled before it calls no kernel; a job that is not
// cancelled answers as the query without one, for one body and for two.
void test_geometry_check_given_up() {
  auto document = mitcad::new_demo_document(); // F1, F2: 60 x 40 x 20
  run(*document, R"({"cmd": "sketch.create"})");
  run(*document, sketch_rectangle("F3", 50, 0, 20, 40));
  run(*document, extrude("F3", kRectangle, 10, "new_body")); // F4
  const auto timeline = [&document] { return std::string(document->query(R"({"query": "timeline"})")); };
  const std::string before = timeline();
  const std::string one = R"({"query": "check_geometry", "bodies": ["F2.b0"]})";
  const std::string two = R"({"query": "check_geometry", "bodies": ["F2.b0", "F4.b0"]})";
  for (const std::string& request : {one, two}) {
    const std::string plain(document->query(request));
    CHECK(contains(plain, R"("findings":[])"));

    mitcad::set_test_kernel_hang(3.0);
    const rust::Box<mitcad::JobControl> control = mitcad::new_job_control();
    document->attach_job(*control);
    std::atomic<bool> started{false};
    std::string error;
    std::thread worker([&] {
      started = true;
      try {
        document->query(request);
      } catch (const rust::Error& e) {
        error = e.what();
      }
    });
    while (!started) {
      std::this_thread::yield();
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(300));
    const auto requested = std::chrono::steady_clock::now();
    control->cancel();
    worker.join();
    const double after =
        std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - requested).count();
    std::printf("test_bridge: the hanging geometry check was given up %.0f ms after the cancel\n", after);
    CHECK(error == "the computation was canceled");
    // Not scaled for a slower machine: the hang's 3 s must not fit in it.
    CHECK(after < 1000);
    CHECK(mitcad::abandoned_imports() >= 1);

    // The job is cancelled already: no kernel call is made (one would be
    // given up too, one more running).
    const auto given_up = mitcad::abandoned_imports();
    std::string again;
    try {
      document->query(request);
    } catch (const rust::Error& e) {
      again = e.what();
    }
    CHECK(again == "the computation was canceled");
    CHECK(mitcad::abandoned_imports() <= given_up);
    document->detach_job();
    mitcad::set_test_kernel_hang(0.0);

    // A job of its own, not cancelled.
    const rust::Box<mitcad::JobControl> next = mitcad::new_job_control();
    document->attach_job(*next);
    CHECK(std::string(document->query(request)) == plain);
    document->detach_job();
  }
  CHECK(timeline() == before);
  wait_for_abandoned_calls();
}

// A modelled thread's call is given up too (mitcad#2887): its grooves are
// OCCT's pipe shell along the helix, which does not look at its progress
// range, so a cancel during the sweep waited for the whole call (seconds
// on a loaded host). With the test hang (deaf to every cancel) a Cancel
// rejects the edit that models the thread within a second and the rod
// stays as it was; at the kernel's time limit the feature fails in words;
// without the hang the edit models the thread.
void test_modelled_thread_given_up() {
  auto document = mitcad::new_document();
  run(*document, R"({"cmd": "sketch.create"})");
  run(*document, sketch_circle("F1", 0, 0, 10));
  run(*document, extrude("F1", "r{c1}", 20, "new_body"));
  const std::string thread =
      R"j({"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
          "thread": {"designation": "M10x1.5", "class": "6g"})j";
  run(*document, R"({"cmd": "add_feature", "def": )" + thread + "}}");
  const double rod = kPi * 25.0 * 20.0;
  CHECK(near(body_volume(*document), rod));
  const std::string modelled = R"({"cmd": "edit_feature", "uid": "F3", "def": )" + thread +
                               R"(, "modeled": true}})";
  const double limit = mitcad::kernel_time_limit();
  mitcad::set_test_kernel_hang(3.0);

  // A cancel.
  const rust::Box<mitcad::JobControl> control = mitcad::new_job_control();
  document->attach_job(*control);
  std::string error;
  std::thread worker([&] {
    try {
      document->command(modelled);
    } catch (const rust::Error& e) {
      error = e.what();
    }
  });
  const auto start = std::chrono::steady_clock::now();
  while (std::string(control->progress().feature) != "Thread1" &&
         std::chrono::steady_clock::now() - start < std::chrono::seconds(60)) {
    std::this_thread::sleep_for(std::chrono::milliseconds(2));
  }
  std::this_thread::sleep_for(std::chrono::milliseconds(300));
  const auto requested = std::chrono::steady_clock::now();
  control->cancel();
  worker.join();
  const double after =
      std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - requested).count();
  std::printf("test_bridge: the hanging modelled thread was given up %.0f ms after the cancel\n", after);
  CHECK(error == "the computation was canceled");
  // Not scaled for a slower machine: the hang's 3 s must not fit in it.
  CHECK(after < 1000);
  CHECK(mitcad::abandoned_imports() >= 1);
  document->detach_job();
  CHECK(near(body_volume(*document), rod)); // still cosmetic

  // The time limit, without a job.
  mitcad::set_kernel_time_limit(1.0);
  const auto timed = std::chrono::steady_clock::now();
  std::string result;
  try {
    result = std::string(document->command(modelled));
  } catch (const rust::Error& e) {
    result = e.what();
  }
  const double took =
      std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - timed).count();
  std::printf("test_bridge: the hanging modelled thread failed after %.0f ms at the time limit\n", took);
  CHECK(contains(result, R"("name":"Thread1")"));
  CHECK(contains(result, "the geometry kernel did not finish within 1 s"));
  CHECK(took < 2500);
  CHECK(near(body_volume(*document), rod));
  mitcad::set_test_kernel_hang(0.0);
  mitcad::set_kernel_time_limit(limit);

  // Without the hang a thread is modelled: the failure at the limit is the
  // result kept for those inputs (mitcad#1917), so the edit is undone and
  // the thread modelled in another tolerance class.
  run(*document, R"({"cmd": "undo"})");
  const std::string other = R"j({"cmd": "edit_feature", "uid": "F3", "def": {"type": "thread",
      "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}], "thread": {"designation": "M10x1.5", "class": "4h"},
      "modeled": true}})j";
  const std::string computed = run(*document, other);
  if (!contains(computed, R"("error":null)")) {
    std::fprintf(stderr, "the modelled thread without the hang: %.400s\n", computed.c_str());
  }
  CHECK(contains(computed, R"("error":null)"));
  CHECK(body_volume(*document) < rod - 100.0);
  wait_for_abandoned_calls();
}

// Jobs handed back and forth between two threads, as the application hands
// its document to its worker and back: every result is right, and this
// thread measures the shapes the jobs made. It holds the last result's
// shape while the next job runs, and measures it only when the job is back:
// the job's fillet shares its faces and edges, and OCCT's algorithms set
// flags on the sub-shapes of their inputs (ThreadSanitizer reports reads
// of them meanwhile).
void test_jobs_handed_between_threads() {
  auto document = mitcad::new_demo_document(); // d3: the extrusion's height
  run(*document, fillet(quoted(corner1("F2")), 2)); // d4: the fillet's radius
  TestWorker workers[2];
  CHECK(workers[0].id() != workers[1].id());
  double height = 20.0;
  double radius = 2.0;
  std::shared_ptr<mitcad::geometry::Shape> last = document->body_shape("F2.b0");
  double last_volume = 60.0 * 40.0 * height - fillet_loss(radius) * height;
  double last_height = height;
  for (int i = 0; i < 50; ++i) {
    // Even jobs change the height (all is computed again), odd ones the
    // radius (the fillet only, on the cached extrusion).
    if (i % 2 == 0) {
      height = 21.0 + (i / 2) % 7; // never the value it has
    } else {
      radius = 1.0 + 0.25 * ((i / 2) % 5);
    }
    const std::string command = i % 2 == 0 ? set("d3", height) : set("d4", radius);
    const rust::Box<mitcad::JobControl> control = mitcad::new_job_control();
    document->attach_job(*control);
    std::string result;
    std::string error;
    TestWorker& worker = workers[i % 2];
    worker.start([&] {
      try {
        result = std::string(document->command(command));
      } catch (const rust::Error& e) {
        error = e.what();
      }
    });
    worker.wait();
    document->detach_job();
    // The last result's shape, held here meanwhile, is as it was.
    const double measured = mitcad::geometry::volume(*last);
    const mitcad::geometry::BoundingBox box = mitcad::geometry::bounding_box(*last);
    CHECK(near(measured, last_volume));
    CHECK(!box.empty && near(box.max.Z() - box.min.Z(), last_height));
    CHECK(error.empty() && contains(result, R"("error":null)"));
    CHECK(control->progress().position == 3 && control->progress().total == 3);
    last = document->body_shape("F2.b0");
    last_volume = 60.0 * 40.0 * height - fillet_loss(radius) * height;
    last_height = height;
    CHECK(last && near(mitcad::geometry::volume(*last), last_volume));
  }
  // The document is this thread's again.
  CHECK(contains(run(*document, R"({"cmd": "undo"})"), R"("error":null)"));
}

// Remote repositories (P12 remote): the git program's version, a clone that
// is refused before git runs, and the control of a remote operation.
void test_remote_bridge() {
  const std::string info(mitcad::git_info(false));
  CHECK(contains(info, R"("minimum":"2.34")"));
  const rust::Box<mitcad::SyncControl> control = mitcad::new_sync_control();
  CHECK(!control->is_cancelled() && control->progress().percent == -1);
  const std::string refused(
      mitcad::clone_project("https://user:s3cret@example.invalid/x.git", "remote-bridge-clone", *control, false));
  CHECK(contains(refused, R"("class":"invalid_url")") && !contains(refused, "s3cret"));
  CHECK(throws_with([&] { mitcad::clone_project("ext::sh -c id", "remote-bridge-clone", *control, true); },
                    "remote helpers"));
  // A sync's answer as text, its failure too.
  const std::string stopped(mitcad::describe_remote(
      "sync", R"({"case": "replay", "branch": "main", "upstream": "origin/main", "ahead": 1, "behind": 1,
                 "error": {"class": "conflict", "message": "a file changed both here and on the remote"}})"));
  CHECK(contains(stopped, "Sync stopped: a file changed both here and on the remote\n"));
  CHECK(throws_with([&] { mitcad::describe_remote("sync", "not json"); }, "not a JSON answer"));
  control->cancel();
  CHECK(control->is_cancelled() && control->progress().cancelled);
  if (contains(info, R"("error":null)")) {
    // git is there: a cancelled control runs nothing.
    const std::string cancelled(
        mitcad::clone_project("https://example.invalid/x.git", "remote-bridge-clone", *control, false));
    CHECK(contains(cancelled, R"("class":"cancelled")"));
  }
}

// The positions of a sketch's points ("at": [x, y]) in the sketch query.
std::vector<std::array<double, 2>> sketch_points(const mitcad::Document& document, const std::string& uid) {
  const std::string json(document.query(R"({"query": "sketch", "uid": ")" + uid + "\"}"));
  std::vector<std::array<double, 2>> out;
  const std::string key = R"("at":[)";
  for (std::size_t at = json.find(key); at != std::string::npos; at = json.find(key, at + 1)) {
    char* end = nullptr;
    const double x = std::strtod(json.c_str() + at + key.size(), &end);
    const double y = std::strtod(end + 1, nullptr);
    out.push_back({x, y});
  }
  return out;
}

bool has_point(const std::vector<std::array<double, 2>>& points, double x, double y) {
  for (const auto& p : points) {
    if (std::abs(p[0] - x) < 1e-6 && std::abs(p[1] - y) < 1e-6) {
      return true;
    }
  }
  return false;
}

// Project with Projection Link, as the application sends it (mitcad#40): a
// vertical edge and the top face of the block into a sketch on XZ (sketch
// y is -Z). When the block's sketch dimension or its extrude distance
// changes, the projected entities follow, by their topological names.
void test_linked_projection_follows_its_source() {
  auto document = mitcad::new_demo_document(); // d1 = 60, d2 = 40, d3 = 20
  run(*document, R"({"cmd": "sketch.create", "plane": "xz"})"); // F3
  run(*document, R"({"cmd": "sketch.project", "sketch": "F3", "source": ")" + corner1("F2") +
                     R"(", "body": "F2.b0", "linked": true})");
  const std::string top = "F2:end(" + kRectangle + ")";
  run(*document, R"({"cmd": "sketch.project", "sketch": "F3", "source": ")" + top +
                     R"(", "body": "F2.b0", "linked": true})");
  auto points = sketch_points(*document, "F3");
  CHECK(has_point(points, 60, 0) && has_point(points, 60, -20) && has_point(points, 0, -20));
  CHECK(!has_point(points, 80, 0));
  CHECK(contains(run(*document, set("d1", 80)), R"("error":null)"));
  points = sketch_points(*document, "F3");
  CHECK(has_point(points, 80, 0) && has_point(points, 80, -20) && has_point(points, 0, -20));
  CHECK(!has_point(points, 60, 0) && !has_point(points, 60, -20));
  CHECK(contains(run(*document, set("d3", 30)), R"("error":null)"));
  points = sketch_points(*document, "F3");
  CHECK(has_point(points, 80, 0) && has_point(points, 80, -30) && has_point(points, 0, -30));
  CHECK(!has_point(points, 80, -20));
}

// How many times `part` is in `text`.
int occurrences(const std::string& text, const std::string& part) {
  int count = 0;
  for (std::size_t at = text.find(part); at != std::string::npos; at = text.find(part, at + 1)) {
    ++count;
  }
  return count;
}

// Project of a cylinder's side face (mitcad#1265, as reported): a 200 mm
// extruded circle of radius 31.6 standing on XY, its side face projected
// with Projection Link into a sketch on XZ (sketch y is -Z), is the
// rectangle it is seen as: the circles seen edge on and both silhouettes,
// no seam line inside it. It follows a change of the circle's diameter.
void test_a_cylinders_side_face_projects_as_its_outline() {
  auto document = mitcad::new_document();
  run(*document, R"({"cmd": "sketch.create"})");                                  // F1
  run(*document, sketch_circle("F1", 0, 0, 63.2));                                // c1, d1
  run(*document, extrude("F1", "r{c1}", 200, "new_body"));                        // F2
  run(*document, R"({"cmd": "sketch.create", "plane": "xz"})");                   // F3
  run(*document,
      R"json({"cmd": "sketch.project", "sketch": "F3", "source": "F2:side(c1)", "body": "F2.b0", "linked": true})json");
  const auto check_rectangle = [&document](double r) {
    const std::string json(document->query(R"({"query": "sketch", "uid": "F3"})"));
    CHECK(occurrences(json, R"("type":"line")") == 4);
    CHECK(occurrences(json, R"("type":"circle")") == 0);
    CHECK(contains(json, R"("outline":true)"));
    CHECK(contains(json, R"("warnings":[])"));
    const auto points = sketch_points(*document, "F3");
    CHECK(points.size() == 4);
    CHECK(has_point(points, r, 0) && has_point(points, -r, 0));
    CHECK(has_point(points, r, -200) && has_point(points, -r, -200));
  };
  check_rectangle(31.6);
  CHECK(contains(run(*document, set("d1", 80)), R"("error":null)"));
  check_rectangle(40.0);
}

// Distances from a body's faces (the .f3d import's fillet edge guesses):
// zero on a spline face (projected from the nearest point of its grid) and
// on an extruded side face, at most 1e-5 for a point 2e-6 off a face, the
// distance for one farther off.
void test_boundary_distances_on_spline_faces() {
  NCollection_Array2<gp_Pnt> heights(1, 8, 1, 8);
  for (int i = 1; i <= 8; ++i) {
    for (int j = 1; j <= 8; ++j) {
      heights(i, j) = gp_Pnt(2.0 * i, 2.0 * j, 0.5 * std::sin(i) * std::cos(0.7 * j));
    }
  }
  const Handle(Geom_BSplineSurface) wave = GeomAPI_PointsToBSplineSurface(heights).Surface();
  const TopoDS_Face top = BRepBuilderAPI_MakeFace(wave, 1e-7);
  const mitcad::geometry::Shape body(BRepPrimAPI_MakePrism(top, gp_Vec(0.0, 0.0, -5.0)).Shape());
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  wave->Bounds(u0, u1, v0, v1);
  std::vector<double> points;
  const auto add = [&](const gp_Pnt& p) { points.insert(points.end(), {p.X(), p.Y(), p.Z()}); };
  // On the spline at a few places, 2e-6 and 0.3 above it, and on a side.
  const std::array<std::array<double, 2>, 3> at{{{0.3, 0.6}, {0.55, 0.2}, {0.8, 0.85}}};
  for (const auto& [s, t] : at) {
    gp_Pnt p;
    gp_Vec du;
    gp_Vec dv;
    wave->D1(u0 + s * (u1 - u0), v0 + t * (v1 - v0), p, du, dv);
    const gp_Vec normal = du.Crossed(dv).Normalized();
    add(p);
    add(p.Translated(normal * 2e-6));
    add(p.Translated(normal * 0.3));
  }
  add(wave->Value(0.5 * (u0 + u1), v0).Translated(gp_Vec(0.0, 0.0, -2.0)));
  for (int pass = 0; pass < 2; ++pass) {
    // (The second pass reads the distances kept with the shape.)
    const rust::Vec<double> d = mitcad::bridge::analysis_boundary_distances(
        body, rust::Slice<const double>(points.data(), points.size()));
    CHECK(d.size() == 10);
    for (std::size_t k = 0; k < 3; ++k) {
      CHECK(d[3 * k] == 0.0);
      CHECK(d[3 * k + 1] <= 1e-5);
      CHECK(std::abs(d[3 * k + 2] - 0.3) < 0.05);
    }
    CHECK(d[9] <= 1e-6);
  }
}

// The boundary distances on a plate of many holes (mitcad#60): every
// edge's middle is on the boundary, points off the faces have the
// distance OCCT's distance query measures, and a point above the top face
// has its nearest point and normal there unless it is over a hole.
void test_boundary_distances_of_a_plate_with_holes() {
  TopoDS_Shape plate = BRepPrimAPI_MakeBox(20.0, 20.0, 2.0).Shape();
  for (int i = 0; i < 4; ++i) {
    for (int j = 0; j < 4; ++j) {
      const gp_Ax2 axis(gp_Pnt(3.0 + 4.5 * i, 3.0 + 4.5 * j, -1.0), gp::DZ());
      plate = BRepAlgoAPI_Cut(plate, BRepPrimAPI_MakeCylinder(axis, 1.0, 4.0).Shape()).Shape();
    }
  }
  const mitcad::geometry::Shape body(plate);
  std::vector<double> points;
  const auto add = [&](const gp_Pnt& p) { points.insert(points.end(), {p.X(), p.Y(), p.Z()}); };
  for (int i = 0; i < body.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(body.edge(i));
    add(curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())));
  }
  const std::size_t middles = points.size() / 3;
  // Off the faces: on a hole's axis, above the plate, beyond a corner,
  // inside the material, beside a hole's rim above it.
  const std::vector<gp_Pnt> off{gp_Pnt(3.0, 3.0, 1.0), gp_Pnt(10.0, 10.0, 3.5), gp_Pnt(-1.0, -2.0, 4.0),
                                gp_Pnt(5.25, 5.25, 1.0), gp_Pnt(3.5, 3.0, 2.3)};
  for (const gp_Pnt& p : off) {
    add(p);
  }
  const rust::Vec<double> d =
      mitcad::bridge::analysis_boundary_distances(body, rust::Slice<const double>(points.data(), points.size()));
  CHECK(d.size() == points.size() / 3);
  for (std::size_t k = 0; k < middles; ++k) {
    CHECK(d[k] <= 1e-6);
  }
  BRep_Builder builder;
  TopoDS_Compound faces;
  builder.MakeCompound(faces);
  for (int i = 0; i < body.face_count(); ++i) {
    builder.Add(faces, body.face(i));
  }
  for (std::size_t k = 0; k < off.size(); ++k) {
    BRepExtrema_DistShapeShape occt(BRepBuilderAPI_MakeVertex(off[k]).Vertex(), faces);
    CHECK(occt.IsDone() && std::abs(d[middles + k] - occt.Value()) < 1e-7);
  }
  // The top face: the plane z = 2 facing up.
  int top = -1;
  for (int i = 0; i < body.face_count(); ++i) {
    Bnd_Box box;
    BRepBndLib::Add(body.face(i), box);
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - 2.0) < 1e-3 && std::abs(z1 - 2.0) < 1e-3) {
      top = i;
    }
  }
  CHECK(top >= 0);
  std::array<double, 3> point{};
  std::array<double, 3> normal{};
  // Beside a hole's rim, and exactly over it (on the boundary).
  CHECK(mitcad::bridge::analysis_face_point(body, {top}, {4.5, 3.0, 2.7}, point, normal));
  CHECK(std::abs(point[0] - 4.5) < 1e-9 && std::abs(point[2] - 2.0) < 1e-9 && normal[2] > 1.0 - 1e-9);
  CHECK(mitcad::bridge::analysis_face_point(body, {top}, {4.0, 3.0, 2.0}, point, normal));
  CHECK(std::abs(point[0] - 4.0) < 1e-9 && normal[2] > 1.0 - 1e-9);
  // Over the hole: OCCT's distance query finds the rim.
  CHECK(!mitcad::bridge::analysis_face_point(body, {top}, {3.2, 3.0, 2.5}, point, normal));
}

// The boundary distances of points off free-form faces (mitcad#442): a
// wavy spline of many knot spans (a projection let go after each call, as
// a stored thread's flanks) on a prism whose sides are extruded curves.
// Each point is measured as OCCT's distance query measures it, from the
// faces' grids kept with the shape: the query itself (a search over the
// whole surface and a classifier set up anew, for every point) is not run.
void test_boundary_distances_off_free_form_faces() {
  constexpr int kU = 160;
  constexpr int kV = 12;
  NCollection_Array2<gp_Pnt> heights(1, kU, 1, kV);
  for (int i = 1; i <= kU; ++i) {
    for (int j = 1; j <= kV; ++j) {
      heights(i, j) = gp_Pnt(0.5 * i, 2.0 * j, 1.5 * std::sin(0.15 * i) * std::cos(0.4 * j));
    }
  }
  GeomAPI_PointsToBSplineSurface interpolation;
  interpolation.Interpolate(heights);
  const Handle(Geom_BSplineSurface) wave = interpolation.Surface();
  CHECK(static_cast<double>(wave->NbUKnots() * wave->UDegree()) * 44.0 > 20000.0);
  const TopoDS_Face top = BRepBuilderAPI_MakeFace(wave, 1e-7);
  const mitcad::geometry::Shape body(BRepPrimAPI_MakePrism(top, gp_Vec(0.0, 0.0, -5.0)).Shape());
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  wave->Bounds(u0, u1, v0, v1);
  std::vector<gp_Pnt> off;
  // Above the spline and inside the body under it, near and farther; beside
  // the sides and beyond the corners; far above the waves (as near to
  // several crests).
  for (const double s : {0.07, 0.31, 0.55, 0.78, 0.96}) {
    for (const double t : {0.15, 0.5, 0.9}) {
      gp_Pnt p;
      gp_Vec du;
      gp_Vec dv;
      wave->D1(u0 + s * (u1 - u0), v0 + t * (v1 - v0), p, du, dv);
      const gp_Vec normal = du.Crossed(dv).Normalized();
      for (const double h : {1e-3, 0.05, 0.4, -0.05, 2.5}) {
        off.push_back(p.Translated(normal * h));
      }
    }
  }
  for (const gp_Pnt& p : {gp_Pnt(-0.3, 10.0, -2.0), gp_Pnt(40.0, -0.4, -1.0), gp_Pnt(81.0, 25.0, 0.5),
                          gp_Pnt(-1.0, -1.0, 3.0), gp_Pnt(40.0, 12.0, 30.0)}) {
    off.push_back(p);
  }
  std::vector<double> points;
  for (const gp_Pnt& p : off) {
    points.insert(points.end(), {p.X(), p.Y(), p.Z()});
  }
  BRep_Builder builder;
  TopoDS_Compound faces;
  builder.MakeCompound(faces);
  for (int i = 0; i < body.face_count(); ++i) {
    builder.Add(faces, body.face(i));
  }
  const std::size_t searches = mitcad::bridge::analysis_whole_face_searches();
  // Half the points in each call: the spline's projection is let go between.
  const std::size_t half = 3 * (off.size() / 2);
  const rust::Vec<double> first =
      mitcad::bridge::analysis_boundary_distances(body, rust::Slice<const double>(points.data(), half));
  const rust::Vec<double> second = mitcad::bridge::analysis_boundary_distances(
      body, rust::Slice<const double>(points.data() + half, points.size() - half));
  CHECK(first.size() + second.size() == off.size());
  CHECK(mitcad::bridge::analysis_whole_face_searches() == searches);
  for (std::size_t k = 0; k < off.size(); ++k) {
    const double d = k < first.size() ? first[k] : second[k - first.size()];
    BRepExtrema_DistShapeShape occt(BRepBuilderAPI_MakeVertex(off[k]).Vertex(), faces);
    CHECK(occt.IsDone() && std::abs(d - occt.Value()) < 1e-6);
  }
}

// The boundary distances of a shape with a face whose surface was removed
// (mitcad#2294: its projection was set up on the null surface and the
// process crashed): the other faces measure, and a point only that face
// could measure has the infinite distance.
void test_boundary_distances_without_a_surface() {
  TopoDS_Shape box = BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape();
  // The top face (z = 10) loses its surface; its edges keep their curves.
  TopoDS_Face top;
  for (TopExp_Explorer it(box, TopAbs_FACE); it.More(); it.Next()) {
    Bnd_Box face_box;
    BRepBndLib::Add(it.Current(), face_box);
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    face_box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - 10.0) < 1e-3 && std::abs(z1 - 10.0) < 1e-3) {
      top = TopoDS::Face(it.Current());
    }
  }
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  BRep_Builder builder;
  builder.UpdateFace(top, Handle(Geom_Surface)(), TopLoc_Location(), BRep_Tool::Tolerance(top));
  CHECK(BRep_Tool::Surface(top).IsNull());
  const mitcad::geometry::Shape body(box);
  // On the bottom face, under it, on an edge of the top face (a side
  // face's edge too), above the top face (nearest the side faces' top
  // edges), in the middle of the top face (5 from each side face).
  const std::vector<double> points{5.0, 5.0, 0.0,  5.0, 5.0, -2.0, 5.0, 0.0, 10.0,
                                   5.0, 5.0, 12.0, 5.0, 5.0, 10.0};
  const rust::Vec<double> d =
      mitcad::bridge::analysis_boundary_distances(body, rust::Slice<const double>(points.data(), points.size()));
  CHECK(d.size() == 5);
  if (d.size() == 5) {
    CHECK(d[0] <= 1e-9);
    CHECK(std::abs(d[1] - 2.0) < 1e-7);
    CHECK(d[2] <= 1e-6);
    CHECK(std::abs(d[3] - std::sqrt(29.0)) < 1e-7);
    CHECK(std::abs(d[4] - 5.0) < 1e-7);
  }
  // The face point query leaves the face to the distance query.
  std::array<double, 3> point{};
  std::array<double, 3> normal{};
  CHECK(!mitcad::bridge::analysis_face_point(body, {body.face_index(top)}, {5.0, 5.0, 12.0}, point, normal));
  // The face alone: nothing measures.
  const mitcad::geometry::Shape face(top);
  const rust::Vec<double> alone =
      mitcad::bridge::analysis_boundary_distances(face, rust::Slice<const double>(points.data(), 3));
  CHECK(alone.size() == 1 && std::isinf(alone[0]));
}

// A Rust panic's message reaches the application's sink (mitcad#62),
// before the hook that prints it.
std::string g_panic_note;

void note_panic(const char* message, std::size_t length) { g_panic_note.assign(message, length); }

void test_panic_note() {
  mitcad_set_panic_sink(&note_panic);
  mitcad_test_panic_note();
  CHECK(contains(g_panic_note, "Rust panic: panicked at "));
  CHECK(contains(g_panic_note, "panic_note.rs:"));
  CHECK(contains(g_panic_note, "panic for a test of the note"));
}

// A file reader the application runs in its own process (mitcad#922): a
// panic of the DXF reader in the dxf_info query (forced by the test hook
// MITCAD_TEST_PARSER_PANIC, which names the file) is the query's error,
// with the panic's message, not an abort at the bridge; this process lives
// on, and the same query answers once the reader is well again.
void test_reader_panic_is_an_error() {
  const std::string path = "test_bridge_reader_panic.dxf"; // (in the test's working folder)
  {
    std::ofstream file(path, std::ios::binary);
    file << "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n0\n0\nENDSEC\n0\nEOF\n";
  }
  const std::string query = R"({"query": "dxf_info", "path": ")" + path + "\"}";
  auto document = mitcad::new_document();
  g_panic_note.clear();
#ifdef _WIN32
  _putenv_s("MITCAD_TEST_PARSER_PANIC", path.c_str());
#else
  setenv("MITCAD_TEST_PARSER_PANIC", path.c_str(), 1);
#endif
  CHECK(throws_with([&] { (void)document->query(query); },
                    "test_bridge_reader_panic.dxf: the file's reader failed (an internal error): a test panic in "
                    "the reader of test_bridge_reader_panic.dxf (MITCAD_TEST_PARSER_PANIC)"));
  // The panic hook still ran: a crash report would have its message.
  CHECK(contains(g_panic_note, "MITCAD_TEST_PARSER_PANIC"));
#ifdef _WIN32
  _putenv_s("MITCAD_TEST_PARSER_PANIC", "");
#else
  unsetenv("MITCAD_TEST_PARSER_PANIC");
#endif
  try {
    const std::string answer(document->query(query));
    CHECK(contains(answer, "\"entities\""));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "dxf_info after the panic failed: %s\n", error.what());
    ++failures;
  }
  std::remove(path.c_str());
}

// Where segments cross a body's faces (the .f3d import's thread angles,
// mitcad#68): a 10 mm block with a hole of radius 2 at (3, 7).
// Each crossing once (also on an edge two faces share), in order, entering
// the material or leaving it; none for a segment inside or outside.
void test_segment_crossings() {
  const TopoDS_Shape hole = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(3, 7, -1), gp::DZ()), 2.0, 12.0).Shape();
  const mitcad::geometry::Shape body(BRepAlgoAPI_Cut(BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape(), hole).Shape());
  const auto crossings = [&](std::array<double, 6> segment) {
    const rust::Vec<double> c =
        mitcad::bridge::analysis_segment_crossings(body, rust::Slice<const double>(segment.data(), segment.size()));
    return std::vector<double>(c.begin(), c.end());
  };
  const auto same = [](const std::vector<double>& a, const std::vector<double>& b) {
    if (a.size() != b.size()) {
      return false;
    }
    for (std::size_t i = 0; i < a.size(); ++i) {
      if (std::abs(a[i] - b[i]) > 1e-7) {
        return false;
      }
    }
    return true;
  };
  // Across the hole: in at x 0, out at 1, in at 5, out at 10.
  CHECK(same(crossings({-1, 7, 5, 11, 7, 5}), {1.0 / 12, -1, 2.0 / 12, 1, 6.0 / 12, -1, 11.0 / 12, 1}));
  // The other way round.
  CHECK(same(crossings({11, 7, 5, -1, 7, 5}), {1.0 / 12, -1, 6.0 / 12, 1, 10.0 / 12, -1, 11.0 / 12, 1}));
  // Through two vertical edges of the block, past the hole.
  CHECK(same(crossings({-1, -1, 2, 11, 11, 2}), {1.0 / 12, -1, 11.0 / 12, 1}));
  // Within the material, and in the hole.
  CHECK(crossings({1, 1, 1, 1, 1, 9}).empty());
  CHECK(crossings({3, 7, 0, 3, 7, 10}).empty());
}

// A body meshed for display (as every body in the window is): a face's box
// is its geometry's, not its mesh's, whose corners lie inside a curve. A
// cylinder of radius 75.55 meshed coarsely, a probe straight down 0.05 mm
// inside it at an angle between the mesh's corners still meets its top
// (the contour side check on a customer's bend, 2026-12-12).
void test_segment_crossings_of_a_meshed_body() {
  TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp::DZ()), 75.55, 7.5).Shape();
  BRepMesh_IncrementalMesh(cylinder, 0.5, false, 0.5);
  const mitcad::geometry::Shape body(cylinder);
  int met = 0;
  for (int k = 0; k < 360; ++k) {
    const double a = k * M_PI / 180.0 + 0.0123;
    const double r = 75.55 - 0.05;
    std::array<double, 6> segment{r * std::cos(a), r * std::sin(a), 7.55, r * std::cos(a), r * std::sin(a), -1.0};
    const rust::Vec<double> c =
        mitcad::bridge::analysis_segment_crossings(body, rust::Slice<const double>(segment.data(), segment.size()));
    met += !c.empty() && c[1] < 0.0 ? 1 : 0;
  }
  CHECK(met == 360);
}

void set_env(const char* name, const char* value) {
#ifdef _WIN32
  _putenv_s(name, value);
#else
  setenv(name, value, 1);
#endif
}

// Removes an environment variable (on Windows a variable set empty is
// removed).
void unset_env(const char* name) {
#ifdef _WIN32
  _putenv_s(name, "");
#else
  unsetenv(name);
#endif
}

// What `run` writes to standard error (the model's trace lines), written
// to standard error again afterwards. None where it is not captured: on
// Windows (where the model writes to the console's handle, not to the C
// library's descriptor 2), or without a temporary file.
std::optional<std::string> standard_error_of(const std::function<void()>& run) {
#ifdef _WIN32
  run();
  return std::nullopt;
#else
  std::fflush(stderr);
  std::FILE* file = std::tmpfile();
  const int saved = file == nullptr ? -1 : dup(2);
  if (saved < 0 || dup2(fileno(file), 2) < 0) {
    if (saved >= 0) {
      close(saved);
    }
    if (file != nullptr) {
      std::fclose(file);
    }
    run();
    return std::nullopt;
  }
  run();
  std::fflush(stderr);
  dup2(saved, 2);
  close(saved);
  std::rewind(file);
  std::string text;
  char buffer[4096];
  std::size_t read = 0;
  while ((read = std::fread(buffer, 1, sizeof buffer, file)) > 0) {
    text.append(buffer, read);
  }
  std::fclose(file);
  std::fputs(text.c_str(), stderr);
  return text;
#endif
}

// An allocation that fails inside a kernel operation (std::bad_alloc, as
// MITCAD_TEST_OCCT_OUT_OF_MEMORY makes one) is that operation's error, which
// says it ran out of memory (mitcad#80), and the document goes on; and the
// process's memory against its limits.
void test_out_of_memory_in_an_operation() {
  auto document = mitcad::new_demo_document();
  set_env("MITCAD_TEST_OCCT_OUT_OF_MEMORY", "fillet");
  std::string failed;
  try {
    failed = std::string(document->command(fillet(quoted(corner1("F2")), 3)));
  } catch (const rust::Error& error) {
    failed = error.what();
  }
  set_env("MITCAD_TEST_OCCT_OUT_OF_MEMORY", "");
  CHECK(contains(failed, "fillet: out of memory"));
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 20.0));
  run(*document, R"({"cmd": "undo"})");
  CHECK(contains(run(*document, fillet(quoted(corner1("F2")), 3)), R"("uid":"F)"));
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 20.0 - fillet_loss(3) * 20.0));

  const mitcad::bridge::MemoryUse memory = mitcad::bridge::memory_use();
  CHECK(memory.resident > 0);
  CHECK(memory.limit > 0);
  CHECK(memory.used > 0 && memory.used <= memory.limit);
  CHECK(!memory.limit_kind.empty());
}

// A cgroup's memory files in a fake cgroup v2 tree (mitcad#1339): its limit
// (memory.max, bytes or "max"), what it uses (memory.current) and its page
// cache (memory.stat).
void write_cgroup(const std::filesystem::path& dir, const std::string& max, std::uint64_t current,
                  std::uint64_t cache) {
  std::filesystem::create_directories(dir);
  std::ofstream(dir / "memory.max") << max << "\n";
  std::ofstream(dir / "memory.current") << current << "\n";
  std::ofstream(dir / "memory.stat") << "anon " << current - cache << "\nactive_file " << cache / 2
                                      << "\ninactive_file " << cache - cache / 2 << "\n";
}

// The memory guard's cgroup limit in a fake tree (mitcad#1339): a slice of
// 36 GiB shared by other jobs, the import's process in a scope of its own
// below it. A small import under a full slice is not low on memory (the
// share at which the import gives items up, f3d_import.rs's MEMORY_LOW, is
// 0.85; it drops caches from MEMORY_TIGHT, 0.70); one that grows past its
// share still is; and the report says whose memory it was.
void test_memory_guard_in_a_shared_slice() {
  constexpr std::uint64_t kGiB = std::uint64_t{1} << 30;
  constexpr double kTight = 0.70;
  constexpr double kLow = 0.85;
  const auto share = [](const mitcad::bridge::CgroupMemory& m) {
    return m.limit == 0 ? 0.0 : static_cast<double>(m.used) / static_cast<double>(m.limit);
  };
  const std::filesystem::path root =
      std::filesystem::temp_directory_path() /
      ("mitcad-test-cgroup-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
  const std::filesystem::path slice = root / "user.slice" / "jobs.slice";
  const std::filesystem::path scope = slice / "run-1.scope";
  // A line of cgroup v1 first, which does not count.
  const std::string self = "1:name=systemd:/elsewhere\n0::/user.slice/jobs.slice/run-1.scope\n";
  const std::string tree = root.string();
  write_cgroup(root / "user.slice", "max", 40 * kGiB, 2 * kGiB);

  // Other jobs hold the slice: 34.5 GiB, 1 GiB of it page cache. The
  // import holds 1 GiB in its scope (no limit there).
  write_cgroup(slice, std::to_string(36 * kGiB), 34 * kGiB + kGiB / 2, kGiB);
  write_cgroup(scope, "max", kGiB + kGiB / 8, kGiB / 8);
  {
    const auto small = mitcad::bridge::cgroup_memory(tree, self, kGiB);
    CHECK(share(small) < kTight);
    CHECK(small.used == kGiB && small.limit == 18 * kGiB);
    CHECK(small.kind == "half of a parent cgroup's memory limit of 36.0 GiB, shared with other processes "
                        "using 32.5 GiB");
    // As measured before: the slice's usage against its limit.
    CHECK(static_cast<double>(33 * kGiB + kGiB / 2) / static_cast<double>(36 * kGiB) >= kLow);
  }
  // The import grows past its share: 16 GiB of the 33.5 GiB in use.
  {
    const auto grown = mitcad::bridge::cgroup_memory(tree, self, 16 * kGiB);
    CHECK(share(grown) >= kLow);
    CHECK(contains(grown.kind, "shared with other processes using 17.5 GiB"));
  }
  // Most of the slice's usage is the import's own: the usage counts.
  {
    const auto own = mitcad::bridge::cgroup_memory(tree, self, 20 * kGiB);
    CHECK(share(own) >= kLow);
    CHECK(own.used == 33 * kGiB + kGiB / 2 && own.limit == 36 * kGiB);
    CHECK(own.kind == "a parent cgroup's memory limit, mostly the process's own memory");
  }

  // A limit on the import's own scope: 5.5 GiB of 6 GiB, the process's own
  // 5 GiB; tighter than the slice's (the slice now nearly empty).
  write_cgroup(slice, std::to_string(36 * kGiB), 8 * kGiB, kGiB);
  write_cgroup(scope, std::to_string(6 * kGiB), 6 * kGiB, kGiB / 2);
  {
    const auto own = mitcad::bridge::cgroup_memory(tree, self, 5 * kGiB);
    CHECK(share(own) >= kLow);
    CHECK(own.limit == 6 * kGiB);
    CHECK(own.kind == "its own cgroup's memory limit, mostly the process's own memory");
  }
  // The scope shared with other processes (5.5 GiB of it theirs): the
  // import's 0.5 GiB against half the scope's limit.
  {
    const auto scoped = mitcad::bridge::cgroup_memory(tree, self, kGiB / 2);
    CHECK(share(scoped) < kTight);
    CHECK(scoped.limit == 3 * kGiB);
    CHECK(scoped.kind == "half of its own cgroup's memory limit of 6.0 GiB, shared with other processes "
                         "using 5.0 GiB");
  }

  // Without a cgroup v2 line or a limit: none.
  CHECK(mitcad::bridge::cgroup_memory(tree, "1:name=systemd:/x\n", kGiB).limit == 0);
  CHECK(mitcad::bridge::cgroup_memory(tree, "0::/user.slice\n", kGiB).limit == 0);
  // The decision alone.
  CHECK(mitcad::bridge::cgroup_pressure(10 * kGiB, 0, kGiB, true).limit == 0);
  CHECK(mitcad::bridge::cgroup_pressure(10 * kGiB, 12 * kGiB, 5 * kGiB, false).used == 10 * kGiB);
  CHECK(mitcad::bridge::cgroup_pressure(10 * kGiB, 12 * kGiB, 5 * kGiB - 1, false).used == 5 * kGiB - 1);

  std::error_code ignored;
  std::filesystem::remove_all(root, ignored);
}

// Windows' commit limit with its page files grown (mitcad#7468), from the
// reported computer's figures and those at the edges.
void test_commit_limit_of_growing_page_files() {
  using mitcad::bridge::page_file_growth;
  constexpr std::uint64_t kMiB = std::uint64_t{1} << 20;
  constexpr std::uint64_t kGiB = std::uint64_t{1} << 30;
  constexpr std::uint64_t kRam = 64 * kGiB;
  using Settings = std::vector<std::wstring>;
  const auto file = [](wchar_t volume, std::uint64_t size, std::uint64_t volume_size, std::uint64_t free) {
    mitcad::bridge::PageFile made;
    made.volume = volume;
    made.size = size;
    made.volume_size = volume_size;
    made.volume_free = free;
    return made;
  };
  const auto c = file(L'C', 71277 * kMiB, 2000 * kGiB, 1055 * kGiB);
  const Settings fixed{L"c:\\pagefile.sys 64000 128000"};
  const std::uint64_t grows = (128000 - 71277) * kMiB;
  CHECK(page_file_growth(fixed, {c}, kRam) == grows);
  // Managed by the system: three times the memory, or an eighth of the disk.
  for (const wchar_t* const managed : {L"C:\\pagefile.sys 0 0", L"?:\\pagefile.sys"}) {
    CHECK(page_file_growth(Settings{managed}, {c}, kRam) == 192 * kGiB - c.size);
    CHECK(page_file_growth(Settings{managed}, {file(L'C', 8 * kGiB, 480 * kGiB, 200 * kGiB)}, kRam) == 52 * kGiB);
    CHECK(page_file_growth(Settings{managed}, {file(L'C', kGiB, 480 * kGiB, 200 * kGiB)}, kGiB) == 3 * kGiB);
  }
  // A nearly full disk: up to its last 1 GiB.
  CHECK(page_file_growth(fixed, {file(L'C', c.size, 2000 * kGiB, 3 * kGiB)}, kRam) == 2 * kGiB);
  CHECK(page_file_growth(fixed, {file(L'C', c.size, 2000 * kGiB, kGiB / 2)}, kRam) == std::uint64_t{0});
  // Two page files, the second at its maximum; then managed by the system.
  const auto d = file(L'D', 4096 * kMiB, 80 * kGiB, 40 * kGiB);
  CHECK(page_file_growth(Settings{fixed[0], L"D:\\pagefile.sys 4096 4096"}, {c, d}, kRam) == grows);
  CHECK(page_file_growth(Settings{fixed[0], L"D:\\pagefile.sys 0 0"}, {c, d}, kRam) == grows + 6 * kGiB);
  // No page file; one the setting does not name; a setting not read.
  CHECK(page_file_growth(Settings{}, {}, kRam) == std::uint64_t{0});
  CHECK(page_file_growth(fixed, {d}, kRam) == std::uint64_t{0});
  CHECK(!page_file_growth(std::nullopt, {c}, kRam));

  // The process's room: 1 GiB now, the rest once the file has grown.
  const std::uint64_t total = 129 * kGiB;
  const std::uint64_t limit = 130 * kGiB;
  const auto room = mitcad::bridge::commit_room(kGiB, total, limit, grows);
  CHECK(room.left == kGiB + grows && room.now == limit && room.most == limit + grows);
  const auto unread = mitcad::bridge::commit_room(kGiB, total, limit, std::nullopt);
  CHECK(unread.left == kGiB && unread.now == limit && unread.most == 0);
  // A job's limit keeps the process below what the system has left.
  CHECK(mitcad::bridge::commit_room(kGiB, 100 * kGiB, limit, grows).left == kGiB);
}

// Live updates (mitcad#89): the hub's commands and events through the
// bridge, a connection's thread reporting a broker that cannot be reached,
// TLS set up with the system's root certificates, and a read of the events
// on another thread ended by close.
void test_live_hub() {
  const rust::Box<mitcad::LiveHub> hub = mitcad::new_live_hub();
  CHECK(contains(std::string(hub->command(R"({"cmd": "status"})")), R"("connections":[])"));
  CHECK(contains(std::string(hub->events(0)), R"("events":[])"));
  CHECK(throws_with(
      [&] {
        hub->command(R"({"cmd": "connect", "broker": "mqtt://127.0.0.1:9", "user": "u",
                         "password": "secret", "session": "01234567-89ab-cdef-0123-456789abcdef"})");
      },
      "only over TLS"));
  CHECK(throws_with([&] { hub->command(R"({"cmd": "dance"})"); }, "unknown live command"));
  // Nothing listens on port 9 here: the connection goes offline.
  const std::string subscribed(hub->command(
      R"({"cmd": "subscribe", "broker": "mqtt://127.0.0.1:9", "session": "01234567-89ab-cdef-0123-456789abcdef",
          "project": "0123456789abcdef0123456789abcdef01234567"})"));
  CHECK(contains(subscribed, R"("connection":"c1")"));
  bool offline = false;
  const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(30);
  while (!offline && std::chrono::steady_clock::now() < deadline) {
    const std::string events(hub->events(500));
    offline = contains(events, R"("state":"offline")");
  }
  CHECK(offline);
  // TLS: the system's root certificates are read (Windows' and macOS'
  // certificate stores through their libraries) before connecting.
  const std::string test(hub->command(R"({"cmd": "test", "broker": "mqtts://127.0.0.1:9", "timeout_ms": 2000})"));
  CHECK(contains(test, R"("ok":false)") && contains(test, R"("tls":true)"));
  CHECK(contains(test, R"("step":"connect")"));
  // A blocking read on another thread ends when the hub closes. Events of
  // the connection's retries may come first (on Windows a refused connect
  // takes a while), so the reader reads until it sees the hub closed.
  std::string closed;
  std::thread reader([&] {
    for (int reads = 0; reads < 1000 && !contains(closed, R"("closed":true)"); ++reads) {
      closed = std::string(hub->events(60000));
    }
  });
  std::this_thread::sleep_for(std::chrono::milliseconds(100));
  const auto closing = std::chrono::steady_clock::now();
  hub->command(R"({"cmd": "close"})");
  reader.join();
  CHECK(contains(closed, R"("closed":true)"));
  const double close_seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - closing).count();
  CHECK(mitcad::test_time::within(close_seconds, 10.0, "the read's end after the hub closed"));
}

// The block of the demo document after a circular pattern x6 (about the
// block's middle) of four join or cut extrudes of 2 x 2 squares through
// it, 3, 8, 13 and 18 mm from the middle: its volume, its faces (names
// and areas) and its edge names.
struct PatternedBlock {
  double volume = -1.0;
  std::vector<std::pair<std::string, double>> faces;
  std::vector<std::string> edges;
};

PatternedBlock patterned_block(const std::string& operation, const std::string& compute) {
  auto document = mitcad::new_demo_document(); // F1, F2
  std::string features;
  for (int i = 0; i < 4; ++i) {
    const std::string sketch = "F" + std::to_string(3 + 2 * i);
    run(*document, R"({"cmd": "sketch.create"})");
    run(*document, sketch_rectangle(sketch, 33.0 + 5.0 * i, 19.0, 2.0, 2.0));
    run(*document, extrude(sketch, kRectangle, 30, operation, R"(["F2.b0"])"));
    features += (i > 0 ? "," : "") + quoted("F" + std::to_string(4 + 2 * i));
  }
  const std::string pattern =
      run(*document, R"({"cmd": "add_feature", "def": {"type": "circular_pattern", "objects": )"
                     R"({"type": "features", "features": [)" +
                         features +
                         R"(]}, "axis": {"origin": [30, 20, 0], "direction": [0, 0, 1]}, )"
                         R"("quantity": 6, "angle": 6.283185307179586, "compute": ")" +
                         compute + R"("}})");
  CHECK(contains(pattern, R"("uid":"F11")"));
  CHECK(!contains(std::string(document->query(R"({"query": "timeline"})")), R"("status":"error")"));
  PatternedBlock block;
  const auto body = document->body_shape("F2.b0");
  if (!body) {
    std::fprintf(stderr, "test_bridge.cpp: no body F2.b0 after the pattern (%s, %s)\n", operation.c_str(),
                 compute.c_str());
    ++failures;
    return block;
  }
  block.volume = mitcad::geometry::volume(*body);
  for (int i = 0; i < body->face_count(); ++i) {
    std::string names;
    for (const std::string& name : body->face_names(i)) {
      names += name + ";";
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body->face(i), props);
    block.faces.emplace_back(names, props.Mass());
  }
  std::sort(block.faces.begin(), block.faces.end());
  for (int i = 0; i < body->edge_count(); ++i) {
    block.edges.push_back(body->edge_name(i));
  }
  std::sort(block.edges.begin(), block.edges.end());
  return block;
}

// mitcad#855: a pattern of join features (and of cut features) whose
// copies stay apart is applied in one boolean, which gives the body the
// features give one after another (MITCAD_NO_PATTERN_RUNS=1): the same
// volume, faces with the same names and areas, and edge names; and leaves
// its input shapes as they were (the input check).
void test_pattern_of_features_in_one_boolean() {
  mitcad::geometry::clear_input_changes();
  mitcad::geometry::enable_input_checks(true);
  for (const char* operation : {"join", "cut"}) {
    // Each square 2 x 2, 10 mm above the block or 20 mm through it.
    const double volume = 60.0 * 40.0 * 20.0 + (std::string(operation) == "join" ? 1.0 : -2.0) * 24 * 40.0;
    for (const char* compute : {"adjust", "identical"}) {
      set_env("MITCAD_NO_PATTERN_RUNS", "");
      const PatternedBlock together = patterned_block(operation, compute);
      set_env("MITCAD_NO_PATTERN_RUNS", "1");
      const PatternedBlock one_by_one = patterned_block(operation, compute);
      set_env("MITCAD_NO_PATTERN_RUNS", "");
      CHECK(near(together.volume, volume));
      CHECK(near(one_by_one.volume, volume));
      CHECK(together.faces.size() == one_by_one.faces.size());
      bool same = together.faces.size() == one_by_one.faces.size();
      for (std::size_t i = 0; same && i < together.faces.size(); ++i) {
        same = together.faces[i].first == one_by_one.faces[i].first &&
               near(together.faces[i].second, one_by_one.faces[i].second);
        if (!same) {
          std::fprintf(stderr, "%s %s: face %s (%f) against %s (%f)\n", operation, compute,
                       together.faces[i].first.c_str(), together.faces[i].second,
                       one_by_one.faces[i].first.c_str(), one_by_one.faces[i].second);
        }
      }
      CHECK(same);
      CHECK(together.edges == one_by_one.edges);
    }
  }
  const std::vector<std::string> changes = mitcad::geometry::input_changes();
  for (const std::string& change : changes) {
    std::fprintf(stderr, "input changed: %s\n", change.c_str());
  }
  CHECK(changes.empty());
  mitcad::geometry::enable_input_checks(false);
  mitcad::geometry::clear_input_changes();
}

// mitcad#2694: patterns of identical copies built once.

// A body's volume, faces (names and areas, sorted) and edge names, as
// patterned_block measures them.
PatternedBlock measured_body(const mitcad::Document& document, const char* uid) {
  PatternedBlock block;
  const auto body = document.body_shape(uid);
  if (!body) {
    std::fprintf(stderr, "test_bridge.cpp: no body %s\n", uid);
    ++failures;
    return block;
  }
  block.volume = mitcad::geometry::volume(*body);
  for (int i = 0; i < body->face_count(); ++i) {
    std::string names;
    for (const std::string& name : body->face_names(i)) {
      names += name + ";";
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body->face(i), props);
    block.faces.emplace_back(names, props.Mass());
  }
  std::sort(block.faces.begin(), block.faces.end());
  for (int i = 0; i < body->edge_count(); ++i) {
    block.edges.push_back(body->edge_name(i));
  }
  std::sort(block.edges.begin(), block.edges.end());
  return block;
}

// Whether two bodies are the same: the volume within 1e-6 (relative), the
// same faces by name with the same areas, the same edge names.
bool same_body(const PatternedBlock& a, const PatternedBlock& b, const char* what) {
  bool same = near(a.volume, b.volume) && a.faces.size() == b.faces.size() && a.edges == b.edges;
  if (!same) {
    std::fprintf(stderr, "%s: volume %f against %f, %zu faces against %zu, edges %s\n", what, a.volume,
                 b.volume, a.faces.size(), b.faces.size(), a.edges == b.edges ? "alike" : "differ");
  }
  for (std::size_t i = 0; same && i < a.faces.size(); ++i) {
    same = a.faces[i].first == b.faces[i].first && near(a.faces[i].second, b.faces[i].second);
    if (!same) {
      std::fprintf(stderr, "%s: face %s (%f) against %s (%f)\n", what, a.faces[i].first.c_str(),
                   a.faces[i].second, b.faces[i].first.c_str(), b.faces[i].second);
    }
  }
  return same;
}

// The edges of a rectangle c1..c4 extruded by `feature` where they meet
// face `face`, as a JSON list's items.
std::string rim_edges(const std::string& face, const std::string& feature) {
  std::string edges;
  for (const char* side : {"c1[c4,c2]", "c2[c1,c3]", "c3[c2,c4]", "c4[c3,c1]"}) {
    edges += (edges.empty() ? "" : ",") + quoted("E{" + face + "|" + feature + ":side(" + side + ")}");
  }
  return edges;
}

std::string grid_pattern(const std::string& features, int columns, int rows, double pitch,
                         const std::string& compute) {
  return R"({"type": "rectangular_pattern", "objects": {"type": "features", "features": [)" + features +
         R"(]}, "direction1": {"axis": "x", "quantity": )" + std::to_string(columns) +
         R"(, "distance": )" + std::to_string(pitch) + R"(}, "direction2": {"axis": "y", "quantity": )" +
         std::to_string(rows) + R"(, "distance": )" + std::to_string(pitch) +
         R"(}, "distance_type": "spacing", "compute": ")" + compute + R"(", "cell_names": true})";
}

// A plate of `columns` x `rows` cells of 42 mm, 8 mm thick (Extrude1, F2),
// with a 32 x 32 socket 5 mm deep cut into its top in the first cell
// (Sketch2 on the top, F3; Extrude2, F4) and its rim chamfered 1 mm
// (Chamfer1, F5), patterned over `pattern_columns` x `pattern_rows` cells
// (RectangularPattern1, F6). The seconds the pattern took.
double socket_plate(mitcad::Document& document, int columns, int rows, int pattern_columns, int pattern_rows,
                    const std::string& compute) {
  const std::string top = "F2:end(" + kRectangle + ")";
  run(document, R"({"cmd": "sketch.create"})"); // F1
  run(document, sketch_rectangle("F1", 0, 0, 42.0 * columns, 42.0 * rows));
  run(document, extrude("F1", kRectangle, 8, "new_body")); // F2
  run(document, R"({"cmd": "sketch.create", "plane": {"face": ")" + top + R"(", "body": "F2.b0"}})"); // F3
  run(document, sketch_rectangle("F3", 5, 5, 32, 32));
  run(document, R"({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": ")" +
                    kRectangle +
                    R"("}], "extent": {"type": "distance", "distance": 5}, "flip": true, "operation": "cut"}})"); // F4
  run(document, R"({"cmd": "add_feature", "def": {"type": "chamfer", "body": "F2.b0", "edges": [)" +
                    rim_edges(top, "F4") + R"(], "size": {"type": "equal_distance", "distance": 1}}})"); // F5
  const auto start = std::chrono::steady_clock::now();
  run(document, R"({"cmd": "add_feature", "def": )" +
                    grid_pattern(R"("F4", "F5")", pattern_columns, pattern_rows, 42, compute) + "}"); // F6
  const std::chrono::duration<double> took = std::chrono::steady_clock::now() - start;
  CHECK(!contains(std::string(document.query(R"({"query": "timeline"})")), R"("status":"error")"));
  return took.count();
}

// A plate of 6 x 6 cells of 30 mm, 5 mm thick (F2), with a boss Ø16 5 mm
// high joined to its top in the first cell (Sketch2 on the top, F3;
// Extrude2, F4), a hole Ø6 3 mm deep into the boss's top (Sketch3, F5;
// Extrude3, F6), the boss's and the hole's top edges chamfered 0.5 mm
// (Chamfer1, F7), patterned over all cells (RectangularPattern1, F8). The
// seconds the pattern took.
double boss_plate(mitcad::Document& document, const std::string& compute) {
  const std::string top = "F2:end(" + kRectangle + ")";
  run(document, R"({"cmd": "sketch.create"})"); // F1
  run(document, sketch_rectangle("F1", 0, 0, 180, 180));
  run(document, extrude("F1", kRectangle, 5, "new_body")); // F2
  run(document, R"({"cmd": "sketch.create", "plane": {"face": ")" + top + R"(", "body": "F2.b0"}})"); // F3
  run(document, sketch_circle("F3", 15, 15, 16));
  run(document, extrude("F3", "r{c1}", 5, "join")); // F4
  run(document, R"json({"cmd": "sketch.create", "plane": {"face": "F4:end(r{c1})", "body": "F2.b0"}})json"); // F5
  run(document, sketch_circle("F5", 15, 15, 6));
  run(document, R"json({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "r{c1}"}], "extent": {"type": "distance", "distance": 3}, "flip": true, "operation": "cut"}})json"); // F6
  run(document, R"json({"cmd": "add_feature", "def": {"type": "chamfer", "body": "F2.b0", "edges": ["E{F4:end(r{c1})|F4:side(c1)}", "E{F4:end(r{c1})|F6:side(c1)}"], "size": {"type": "equal_distance", "distance": 0.5}}})json"); // F7
  const auto start = std::chrono::steady_clock::now();
  run(document, R"({"cmd": "add_feature", "def": )" + grid_pattern(R"("F4", "F6", "F7")", 6, 6, 30, compute) +
                    "}"); // F8
  const std::chrono::duration<double> took = std::chrono::steady_clock::now() - start;
  CHECK(!contains(std::string(document.query(R"({"query": "timeline"})")), R"("status":"error")"));
  return took.count();
}

// mitcad#2694: a grid of chamfered sockets cut into a plate (7 x 6, and 10
// x 10 since mitcad#2815) and of chamfered bosses with holes joined to one
// (6 x 6) built once gives the body the copies built one by one give
// (MITCAD_NO_PATTERN_COPY_ONCE=1): the same volume, faces with the same
// names and areas, and edge names; a 10 x 10 grid of the sockets removes
// 100 times what one socket does. The seconds each build took are printed
// (no limit checked here), and, with MITCAD_BOOLEAN_TRACE set for the
// model's side, each build-once's line from copy_once.rs: the seconds of
// its stages, and why where it built the copies one by one after all
// (mitcad#2815). Where standard error is captured (not on Windows), the
// sockets and the bosses keep the copies built once (a build-once that
// gives up after its work and builds the copies one by one takes both
// times; the sockets' did until mitcad#2888, their copies' faces had no
// names).
void test_identical_copies_built_once() {
  mitcad::geometry::clear_input_changes();
  mitcad::geometry::enable_input_checks(true);
  set_env("MITCAD_BOOLEAN_TRACE", "1");
  set_env("MITCAD_NO_PATTERN_COPY_ONCE", "");
  // Whether a build-once's trace (where standard error is captured) says
  // it kept the copies built once: its line says why where it did not.
  const auto kept_once = [](const std::optional<std::string>& trace, const char* what) {
    if (trace && !contains(*trace, "built once and combined")) {
      std::fprintf(stderr, "%s: the copies were built one by one (the trace above says why)\n", what);
      return false;
    }
    return true;
  };
  auto once = mitcad::new_document();
  double once_seconds = 0.0;
  const std::optional<std::string> once_trace =
      standard_error_of([&] { once_seconds = socket_plate(*once, 7, 6, 7, 6, "adjust"); });
  // The removed material keeps the socket's face names, so its copies are
  // named for their cells and the result is kept (mitcad#2888).
  CHECK(kept_once(once_trace, "7 x 6 sockets"));
  set_env("MITCAD_NO_PATTERN_COPY_ONCE", "1");
  auto one_by_one = mitcad::new_document();
  const double one_by_one_seconds = socket_plate(*one_by_one, 7, 6, 7, 6, "adjust");
  set_env("MITCAD_NO_PATTERN_COPY_ONCE", "");
  std::fprintf(stderr, "7 x 6 chamfered sockets: %.2f s built once, %.2f s one by one\n", once_seconds,
               one_by_one_seconds);
  const PatternedBlock sockets = measured_body(*once, "F2.b0");
  CHECK(same_body(sockets, measured_body(*one_by_one, "F2.b0"), "7 x 6 sockets"));
  // Each socket removes the same: 32 x 32 x 5 and its chamfer.
  const double plate = 42.0 * 7 * 42.0 * 6 * 8;
  const double socket = (plate - sockets.volume) / 42.0;
  CHECK(socket > 32.0 * 32.0 * 5.0 && socket < 34.0 * 34.0 * 5.0);

  auto large = mitcad::new_document();
  double large_seconds = 0.0;
  const std::optional<std::string> large_trace =
      standard_error_of([&] { large_seconds = socket_plate(*large, 10, 10, 10, 10, "adjust"); });
  CHECK(kept_once(large_trace, "10 x 10 sockets"));
  set_env("MITCAD_NO_PATTERN_COPY_ONCE", "1");
  auto large_one_by_one = mitcad::new_document();
  const double large_one_by_one_seconds = socket_plate(*large_one_by_one, 10, 10, 10, 10, "adjust");
  set_env("MITCAD_NO_PATTERN_COPY_ONCE", "");
  std::fprintf(stderr, "10 x 10 chamfered sockets: %.2f s built once, %.2f s one by one\n", large_seconds,
               large_one_by_one_seconds);
  CHECK(near(body_volume(*large), 42.0 * 10 * 42.0 * 10 * 8 - 100.0 * socket));
  // Compared in full, as the 7 x 6 grid (mitcad#2815).
  CHECK(same_body(measured_body(*large, "F2.b0"), measured_body(*large_one_by_one, "F2.b0"), "10 x 10 sockets"));

  auto bosses = mitcad::new_document();
  double bosses_seconds = 0.0;
  const std::optional<std::string> bosses_trace =
      standard_error_of([&] { bosses_seconds = boss_plate(*bosses, "identical"); });
  CHECK(kept_once(bosses_trace, "6 x 6 bosses"));
  set_env("MITCAD_NO_PATTERN_COPY_ONCE", "1");
  auto bosses_one_by_one = mitcad::new_document();
  const double bosses_one_by_one_seconds = boss_plate(*bosses_one_by_one, "identical");
  set_env("MITCAD_NO_PATTERN_COPY_ONCE", "");
  std::fprintf(stderr, "6 x 6 chamfered bosses with holes: %.2f s built once, %.2f s one by one\n",
               bosses_seconds, bosses_one_by_one_seconds);
  CHECK(same_body(measured_body(*bosses, "F2.b0"), measured_body(*bosses_one_by_one, "F2.b0"),
                  "6 x 6 bosses"));
  unset_env("MITCAD_BOOLEAN_TRACE");

  const std::vector<std::string> changes = mitcad::geometry::input_changes();
  for (const std::string& change : changes) {
    std::fprintf(stderr, "input changed: %s\n", change.c_str());
  }
  CHECK(changes.empty());
  mitcad::geometry::enable_input_checks(false);
  mitcad::geometry::clear_input_changes();
}

// The centre of the faces named `name` (a face of several pieces: of all),
// or NaN without one.
gp_Pnt face_centre(const mitcad::Document& document, const std::string& name) {
  const double none = std::nan("");
  const auto body = document.body_shape("F2.b0");
  if (!body) return gp_Pnt(none, none, none);
  GProp_GProps all;
  bool found = false;
  for (int i = 0; i < body->face_count(); ++i) {
    for (const std::string& face : body->face_names(i)) {
      if (face == name || face.rfind(name + "#", 0) == 0) {
        GProp_GProps props;
        BRepGProp::SurfaceProperties(body->face(i), props);
        all.Add(props);
        found = true;
        break;
      }
    }
  }
  return found ? all.CentreOfMass() : gp_Pnt(none, none, none);
}

// mitcad#2694: a pocket cut into the floor of copy (2, 1) of a 3 x 2 grid
// of sockets stays in that copy when the grid becomes 4 x 3: the copy's
// faces are named by its cell (`F6:copy2.1(…)`), not by its element number.
void test_pocket_in_a_grid_copy_survives_new_counts() {
  auto document = mitcad::new_document();
  socket_plate(*document, 7, 6, 3, 2, "adjust");
  const std::string floor = "F6:copy2.1(F4:end(" + kRectangle + "))";
  // Copy (2, 1) lies 84 mm along x and 42 along y from the socket at
  // (21, 21).
  const gp_Pnt at = face_centre(*document, floor);
  CHECK(std::abs(at.X() - 105.0) < 1e-6 && std::abs(at.Y() - 63.0) < 1e-6);
  run(*document, R"({"cmd": "sketch.create", "plane": {"face": ")" + floor + R"(", "body": "F2.b0"}})"); // F7
  run(*document, sketch_circle("F7", 105, 63, 10));
  run(*document, R"({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F7", "region": "r{c1}"}], "extent": {"type": "distance", "distance": 2}, "flip": true, "operation": "cut"}})"); // F8
  const gp_Pnt hole = face_centre(*document, "F8:side(c1)");
  CHECK(std::abs(hole.X() - 105.0) < 1e-6 && std::abs(hole.Y() - 63.0) < 1e-6);
  run(*document, R"({"cmd": "edit_feature", "uid": "F6", "def": )" +
                     grid_pattern(R"("F4", "F5")", 4, 3, 42, "adjust") + "}");
  const std::string timeline(document->query(R"({"query": "timeline"})"));
  CHECK(!contains(timeline, R"("status":"error")"));
  const gp_Pnt moved = face_centre(*document, "F8:side(c1)");
  CHECK(std::abs(moved.X() - 105.0) < 1e-6 && std::abs(moved.Y() - 63.0) < 1e-6);
  // The new row's copies by their cells too.
  CHECK(!std::isnan(face_centre(*document, "F6:copy3.2(F4:end(" + kRectangle + "))").X()));
}

// C++ exceptions under a bridge call, thrown outside any geometry operation
// (mitcad#937): each reaches Rust as the kernel's error through the
// bridges' trycatch (core/cpp/bridge/trycatch.hpp), and the process goes
// on. An OCCT exception keeps its message, or names its type without one;
// an object that is no std::exception, which cxx's own trycatch would let
// end the process, is an error too.
void test_exceptions_across_the_bridge() {
  const auto probe = [](const char* kind, const char* message) {
    return std::string(mitcad::bridge::bridge_exception_probe(kind, message));
  };
  CHECK(probe("occt", "an OCCT failure outside an operation") == "Err: an OCCT failure outside an operation");
  CHECK(probe("occt-empty", "") == "Err: OCCT exception Standard_ConstructionError");
  CHECK(probe("std", "a standard exception") == "Err: a standard exception");
  CHECK(probe("other", "") == "Err: unknown C++ exception");
  CHECK(probe("none", "") == "Ok");
  // Still alive: a later bridge call works as before.
  CHECK(probe("occt", "again") == "Err: again");
}

// The end pieces of a modelled thread (mitcad#1231): a revolved body with
// a bore 8 mm across and an M10x1.5 thread modelled in it, 4 mm in from
// its high end down to its low mouth (its length follows the profile's
// height d2), with an end chamfer at the mouth (its `end`; the thread's
// start, 4 mm in, ends flat). Chamfer1 chamfers the edge where the thread
// meets the plain rest of the bore, Fillet1 rounds an edge of that
// chamfer. A change of the profile's height gives the thread more turns or
// fewer: the end's pieces are counted from the end, so the chamfer and the
// fillet keep working with their references as they are. A design that
// names the end piece by its number along the thread (as designs saved
// before name it) finds the edge again, with a notice. With end chamfers
// asked for at both ends, the start inside the bore runs out along its
// chamfer's cone (mitcad#1300), and its end pieces keep their names too.
const std::string kBore = "F2:side(c4[c3,c1])";

rust::Box<mitcad::Document> threaded_bore(const char* chamfer = "end") {
  auto document = mitcad::new_document();
  run(*document, R"({"cmd": "sketch.create"})");
  run(*document, sketch_rectangle("F1", 4.0, 0, 6.0, 20)); // d1 width, d2 height
  run(*document, R"j({"cmd": "add_feature", "def": {"type": "revolve", "profiles": [{"sketch": "F1", "region": ")j" +
                     kRectangle + R"j("}], "axis": "y", "extent": {"type": "full"}, "operation": "new_body"}})j");
  run(*document, R"j({"cmd": "add_feature", "def": {"type": "thread", "faces": [{"body": "F2.b0", "face": ")j" + kBore +
                     R"j("}], "thread": {"designation": "M10x1.5", "class": "6H"}, "modeled": true,
                     "length": "d2 - 4 mm", "offset": 4, "chamfer": ")j" +
                     std::string(chamfer) + R"j("}})j");
  return document;
}

// The document as a design file written before mitcad#1300 holds it: its
// thread without `ends`, which opening reads as the flat ends threads had
// then.
rust::Box<mitcad::Document> as_saved_before(const mitcad::Document& document) {
  std::string json(document.to_json());
  bool found = false;
  for (const char* field : {R"("ends": "run_out")", R"("ends":"run_out")"}) {
    const std::size_t at = json.find(field);
    const std::size_t comma = at == std::string::npos ? std::string::npos : json.rfind(',', at);
    if (comma == std::string::npos) {
      continue;
    }
    json.erase(comma, at + std::string(field).size() - comma);
    found = true;
    break;
  }
  CHECK(found);
  return mitcad::load_document(json);
}

// Chamfer1 (F4) on `chamfered` and Fillet1 (F5) on `filleted`.
void chamfer_and_fillet(mitcad::Document& document, const std::string& chamfered, const std::string& filleted) {
  run(document, R"({"cmd": "add_feature", "def": {"type": "chamfer", "body": "F2.b0", "edges": [)" + quoted(chamfered) +
                    R"(], "size": {"type": "equal_distance", "distance": 0.15}}})");
  run(document, fillet(quoted(filleted), 0.05));
}

// The timeline entry of a feature (its text), or "" when there is none.
std::string timeline_entry(const mitcad::Document& document, const std::string& name) {
  const std::string timeline(document.query(R"({"query": "timeline"})"));
  const std::size_t at = timeline.find("\"name\":\"" + name + "\"");
  if (at == std::string::npos) {
    return {};
  }
  // The entry's braces around its name.
  std::size_t begin = at;
  int depth = 0;
  while (begin > 0) {
    --begin;
    if (timeline[begin] == '}') {
      ++depth;
    } else if (timeline[begin] == '{' && depth-- == 0) {
      break;
    }
  }
  depth = 0;
  for (std::size_t i = begin; i < timeline.size(); ++i) {
    depth += timeline[i] == '{' ? 1 : timeline[i] == '}' ? -1 : 0;
    if (depth == 0) {
      return timeline.substr(begin, i - begin + 1);
    }
  }
  return timeline.substr(begin);
}

// Whether a timeline entry's notices name this face, edge or vertex as one
// of their places (mitcad#1327).
bool has_place(const std::string& entry, const std::string& name) {
  return contains(entry, "\"name\":\"" + name + "\"");
}

bool feature_ok(const mitcad::Document& document, const std::string& name) {
  const std::string entry = timeline_entry(document, name);
  if (!contains(entry, R"("status":"ok")")) {
    std::fprintf(stderr, "  %s: %s\n", name.c_str(), entry.c_str());
    return false;
  }
  return true;
}

// mitcad#2033: a stepped block's lower top extruded up to the higher step's
// top (To Selected Face) and joined: one level body. It follows the block
// made higher and the step made higher. A face's extrusion through all.
void test_face_extruded_up_to_a_face_of_its_own_body() {
  auto document = mitcad::new_demo_document();           // F1, F2: 60 x 40 x 20, d1-d3
  run(*document, R"({"cmd": "sketch.create"})");          // F3
  run(*document, sketch_rectangle("F3", 30, 0, 30, 40));  // d4, d5
  run(*document, extrude("F3", kRectangle, 30, "join", R"(["F2.b0"])")); // F4, d6
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 20.0 + 30.0 * 40.0 * 10.0));
  const std::string lower = "F2:end(" + kRectangle + ")";
  const std::string higher = "F4:end(" + kRectangle + ")";
  run(*document, R"({"cmd": "add_feature", "def": {"type": "extrude", "profile_face": {"body": "F2.b0", "face": ")" +
                     lower + R"("}, "extent": {"type": "to_object", "object": {"type": "face", "body": "F2.b0", "face": ")" +
                     higher + R"("}}, "operation": "join"}})"); // F5
  CHECK(!contains(std::string(document->query(R"({"query": "timeline"})")), R"("status":"error")"));
  CHECK(body_count(*document) == 1);
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 30.0));
  const auto level = document->body_shape("F2.b0");
  Bnd_Box box;
  BRepBndLib::AddOptimal(level->occt(), box, false, false);
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  CHECK(std::abs(z1 - 30.0) < 1e-6);

  // The block 25 high: the lower top rises, the body stays level.
  run(*document, set("d3", 25));
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 30.0));
  // The step 35 high: the extrusion follows its top.
  run(*document, set("d6", 35));
  CHECK(near(body_volume(*document), 60.0 * 40.0 * 35.0));

  // Through all: a block's top into it as a new body reaches past the
  // block's far side (its depth 20, by a quarter and 1 mm more).
  auto block = mitcad::new_demo_document();
  run(*block, R"({"cmd": "add_feature", "def": {"type": "extrude", "profile_face": {"body": "F2.b0", "face": ")" +
                  lower + R"("}, "extent": {"type": "through_all"}, "flip": true, "operation": "new_body"}})"); // F3
  CHECK(body_count(*block) == 2);
  CHECK(near(body_volume(*block, "F3.b0"), 60.0 * 40.0 * 26.0));
}

// mitcad#2127: a join whose tool solid merges with no body (one that
// touches a body only along a line, which cannot make one solid with it,
// or a profile of several away from the bodies) makes it a body of its
// own, and the feature says so in its warnings, in the preview too.
void test_join_apart_warns() {
  const std::string apart = "a part of the joined shape touches the bodies at most along an edge or at a point, "
                            "so it became a body of its own";
  const double cylinder = kPi * 25.0 * 20.0;
  // Two cylinders 10 across, their centres `gap` apart: the second joined
  // to the first. The demo block lies far from them.
  const auto cylinders = [&](double gap) {
    rust::Box<mitcad::Document> document = mitcad::new_demo_document();
    run(*document, R"({"cmd": "sketch.create"})"); // F3
    run(*document, sketch_circle("F3", 100, 0, 10));
    run(*document, extrude("F3", "r{c1}", 20, "new_body")); // F4
    run(*document, R"({"cmd": "sketch.create"})"); // F5
    run(*document, sketch_circle("F5", 100 + gap, 0, 10));
    const std::string join = extrude("F5", "r{c1}", 20, "join", R"(["F4.b0"])");
    const std::string report(document->preview(join));
    CHECK(contains(report, R"("status":"ok")"));
    const bool previewed = contains(report, apart);
    run(*document, join); // F6
    return std::make_pair(std::move(document), previewed);
  };

  // In line contact: the second cylinder is a body of its own, said.
  {
    auto [document, previewed] = cylinders(10);
    CHECK(previewed);
    CHECK(body_count(*document) == 3);
    CHECK(near(body_volume(*document, "F4.b0"), cylinder));
    const std::string timeline(document->query(R"({"query": "timeline"})"));
    CHECK(contains(timeline, apart));
    CHECK(!contains(timeline, R"("status":"error")"));
  }
  // Overlapping: one body, nothing said.
  {
    auto [document, previewed] = cylinders(8);
    CHECK(!previewed);
    CHECK(body_count(*document) == 2);
    CHECK(body_volume(*document, "F4.b0") > 1.5 * cylinder);
    CHECK(!contains(std::string(document->query(R"({"query": "timeline"})")), apart));
  }
  // Two profiles joined to the block, one away from it: the block takes
  // the boss, the other profile is a new body, said.
  {
    auto document = mitcad::new_demo_document();
    run(*document, R"({"cmd": "sketch.create"})"); // F3
    run(*document, sketch_rectangle("F3", 10, 10, 20, 10)); // c1..c4
    run(*document, sketch_circle("F3", 100, 20, 10)); // c9
    const std::string join =
        R"({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": ")" +
        kRectangle + R"("}, {"sketch": "F3", "region": "r{c9}"}], "extent": {"type": "distance", "distance": 30}, "operation": "join", "participants": ["F2.b0"]}})";
    const std::string report(document->preview(join));
    CHECK(contains(report, R"("status":"ok")"));
    CHECK(contains(report, apart));
    run(*document, join); // F4
    CHECK(body_count(*document) == 2);
    CHECK(near(body_volume(*document), 60.0 * 40.0 * 20.0 + 20.0 * 10.0 * 10.0));
    CHECK(contains(std::string(document->query(R"({"query": "timeline"})")), apart));
  }
  // A pattern of a cylinder joined in line contact, on the first one's left
  // (mitcad#6209: a bearing's balls touch their grooves along arcs, and the
  // copies of the first were left out without a word): the copy on its right
  // touches it too and is a body, said. The two copies 9 up from them only
  // come near it and are left out, as they are one by one.
  {
    auto [document, previewed] = cylinders(-10);
    CHECK(previewed);
    const auto said = [&apart](const std::string& timeline) {
      int count = 0;
      for (std::size_t at = timeline.find(apart); at != std::string::npos; at = timeline.find(apart, at + 1)) {
        ++count;
      }
      return count;
    };
    const int before = said(std::string(document->query(R"({"query": "timeline"})")));
    run(*document, R"({"cmd": "add_feature", "def": {"type": "rectangular_pattern", )"
                   R"("objects": {"type": "features", "features": ["F6"]}, )"
                   R"("direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 2, "distance": 20}, )"
                   R"("direction2": {"axis": {"type": "origin", "axis": "y"}, "quantity": 2, "distance": 9}, )"
                   R"("distance_type": "spacing"}})"); // F7
    const std::string timeline(document->query(R"({"query": "timeline"})"));
    CHECK(!contains(timeline, R"("status":"error")"));
    CHECK(body_count(*document) == 4);
    CHECK(near(body_volume(*document, "F4.b0"), cylinder));
    CHECK(near(body_volume(*document, "F7.b0"), cylinder));
    CHECK(said(timeline) > before);
  }
}

// The names of the body's faces that hold one starting with `prefix`, on
// standard error: what a check of a missing name finds instead.
void print_faces_named(const mitcad::geometry::Shape& body, const std::string& prefix) {
  for (int i = 0; i < body.face_count(); ++i) {
    const auto& names = body.face_names(i);
    if (std::none_of(names.begin(), names.end(), [&](const std::string& name) { return name.rfind(prefix, 0) == 0; })) {
      continue;
    }
    std::string line = "test_bridge: face";
    for (const std::string& name : names) {
      line += " " + name;
    }
    std::fprintf(stderr, "%s\n", line.c_str());
  }
}

void test_thread_end_pieces_keep_their_names() {
  const std::string end = "E{" + kBore + "|F3:high_thread(" + kBore + ")#0}";
  const std::string chamfer_face = "F4:chamfer(" + end + ")#0";
  {
    auto document = threaded_bore();
    CHECK(feature_ok(*document, "Thread1"));
    // One edge between the bore and the thread, at the thread's high end,
    // named after the end's first piece; the mouth's end its first piece
    // from the low end, by the chamfer's cone.
    const auto threaded = document->body_shape("F2.b0");
    CHECK(threaded->find_edges(end).size() == 1);
    CHECK(!threaded->find_faces("F3:low_thread(" + kBore + ")#0").empty());
    chamfer_and_fillet(*document, end, "E{" + kBore + "|" + chamfer_face + "}");
    double previous = body_volume(*document);
    for (const double height : {23.0, 17.0, 21.5}) {
      CHECK(contains(run(*document, set("d2", height)), R"("error":null)"));
      for (const char* name : {"Thread1", "Chamfer1", "Fillet1"}) {
        CHECK(feature_ok(*document, name));
      }
      // The same end piece's edge, now with another number along the
      // thread, was chamfered and rounded.
      const auto body = document->body_shape("F2.b0");
      CHECK(body->find_edges(end).empty());
      CHECK(!body->find_faces(chamfer_face).empty());
      CHECK(!body->find_faces("F5:fillet(E{" + kBore + "|" + chamfer_face + "})").empty());
      if (body->find_faces("F5:fillet(E{" + kBore + "|" + chamfer_face + "})").empty()) {
        print_faces_named(*body, "F4:");
        print_faces_named(*body, "F5:");
        print_faces_named(*body, kBore);
      }
      const double volume = body_volume(*document);
      CHECK(std::abs(volume - previous) > 1.0);
      previous = volume;
    }
  }
  {
    // As saved before: the end piece by its number along the thread (#50
    // of the 50 pieces from #50 to #99, at the high end), the chamfer's
    // face after it.
    const std::string saved = "E{" + kBore + "|F3:thread(" + kBore + ")#50}";
    auto document = threaded_bore();
    chamfer_and_fillet(*document, saved, "E{" + kBore + "|F4:chamfer(" + saved + ")#0}");
    // The number still names the end piece: the chamfer as it was. The
    // chamfer's face is named after the end's name: the fillet finds it
    // with a notice.
    CHECK(feature_ok(*document, "Chamfer1"));
    CHECK(contains(timeline_entry(*document, "Fillet1"), R"("status":"warning")"));
    // The notice says it was found, the names in its places (mitcad#1327:
    // no topological names in a notice's message).
    CHECK(contains(timeline_entry(*document, "Fillet1"), " found again "));
    CHECK(has_place(timeline_entry(*document, "Fillet1"), "E{" + kBore + "|" + chamfer_face + "}"));
    // 58 pieces (#58 to #115): #50 is none of them; 42 (#42 to #83): #50
    // lies in the middle. The end's edge either way, with a notice.
    for (const double height : {23.0, 17.0}) {
      CHECK(contains(run(*document, set("d2", height)), R"("error":null)"));
      CHECK(contains(timeline_entry(*document, "Chamfer1"), R"("status":"warning")"));
      CHECK(contains(timeline_entry(*document, "Chamfer1"), " found again "));
      CHECK(has_place(timeline_entry(*document, "Chamfer1"), saved));
      CHECK(has_place(timeline_entry(*document, "Chamfer1"), end));
      CHECK(contains(timeline_entry(*document, "Fillet1"), R"("status":"warning")"));
      const auto body = document->body_shape("F2.b0");
      CHECK(!body->find_faces("F4:chamfer(" + end + ")").empty());
      CHECK(!body->find_faces("F5:fillet(E{" + kBore + "|" + chamfer_face + "})").empty());
    }
  }
  {
    // A design saved before mitcad#1300 with chamfers asked for at both
    // ends: its thread keeps the flat start it had (the start inside the
    // bore got no chamfer then), and the chamfer and the fillet on it keep
    // their references, the chamfer's face its piece number, at every
    // height.
    auto document = as_saved_before(*threaded_bore("both"));
    CHECK(contains(run(*document, R"({"cmd": "recompute"})"), R"("error":null)"));
    CHECK(feature_ok(*document, "Thread1"));
    CHECK(document->body_shape("F2.b0")->find_edges(end).size() == 1);
    CHECK(contains(std::string(document->to_json()), R"("ends": "flat")"));
    chamfer_and_fillet(*document, end, "E{" + kBore + "|" + chamfer_face + "}");
    CHECK(feature_ok(*document, "Fillet1"));
    double previous = body_volume(*document);
    for (const double height : {23.0, 17.0, 21.5}) {
      CHECK(contains(run(*document, set("d2", height)), R"("error":null)"));
      for (const char* name : {"Thread1", "Chamfer1", "Fillet1"}) {
        CHECK(feature_ok(*document, name));
      }
      const auto body = document->body_shape("F2.b0");
      CHECK(body->find_edges(end).empty());
      CHECK(!body->find_faces(chamfer_face).empty());
      CHECK(!body->find_faces("F5:fillet(E{" + kBore + "|" + chamfer_face + "})").empty());
      const double volume = body_volume(*document);
      CHECK(std::abs(volume - previous) > 1.0);
      previous = volume;
    }
  }
  {
    // Chamfers asked for at both ends: the start runs out along its cone
    // (mitcad#1300). The cone's edge with the bore is still the end
    // piece's, by the same name at every height; the chamfer on it is one
    // piece there.
    const std::string runout_face = "F4:chamfer(" + end + ")";
    auto document = threaded_bore("both");
    CHECK(feature_ok(*document, "Thread1"));
    CHECK(document->body_shape("F2.b0")->find_edges(end).size() == 1);
    chamfer_and_fillet(*document, end, "E{" + kBore + "|" + runout_face + "}");
    for (const double height : {23.0, 17.0, 21.5}) {
      CHECK(contains(run(*document, set("d2", height)), R"("error":null)"));
      for (const char* name : {"Thread1", "Chamfer1", "Fillet1"}) {
        CHECK(feature_ok(*document, name));
      }
      const auto body = document->body_shape("F2.b0");
      CHECK(!body->find_faces(runout_face).empty());
      CHECK(!body->find_faces("F5:fillet(E{" + kBore + "|" + runout_face + "})").empty());
    }
  }
}

// The string values of `key` in a JSON text, in order (`"key":"value"`).
std::vector<std::string> string_values(const std::string& text, const std::string& key) {
  std::vector<std::string> values;
  const std::string marker = "\"" + key + "\":\"";
  for (std::size_t at = text.find(marker); at != std::string::npos; at = text.find(marker, at + 1)) {
    const std::size_t start = at + marker.size();
    const std::size_t end = text.find('"', start);
    if (end == std::string::npos) {
      break;
    }
    values.push_back(text.substr(start, end - start));
  }
  return values;
}

std::string read_text(const std::filesystem::path& path) {
  std::ifstream in(path, std::ios::binary);
  return std::string(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
}

// Assembly cuts (mitcad#2131): a welded frame of two linked plates, 40 x 40
// x 5 mm each, the second on top of the first, drilled at assembly level
// with one hole of 10 mm through both. Each plate's occurrence is machined
// there only: its piece has the plate's volume less the hole's, the
// linked bodies keep theirs, and the plates' design files stay as written.
void test_assembly_cut_through_two_linked_plates() {
  const std::filesystem::path dir =
      std::filesystem::temp_directory_path() /
      ("mitcad-bridge-2131-" +
       std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
  std::filesystem::create_directories(dir);
  const std::filesystem::path plates[2] = {dir / "plate-a.mitcad", dir / "plate-b.mitcad"};
  std::string written[2];
  for (int i = 0; i < 2; ++i) {
    auto plate = mitcad::new_document();
    run(*plate, R"({"cmd": "sketch.create"})"); // F1
    run(*plate, sketch_rectangle("F1", 0, 0, 40, 40));
    run(*plate, extrude("F1", kRectangle, 5, "new_body")); // F2
    CHECK(near(body_volume(*plate), 40.0 * 40.0 * 5.0));
    plate->save_design(plates[i].string(), "single");
    written[i] = read_text(plates[i]);
    CHECK(!written[i].empty());
  }
  auto frame = mitcad::new_document();
  std::string components[2];
  std::string occurrences[2];
  std::string definitions[2];
  for (int i = 0; i < 2; ++i) {
    const std::string inserted =
        run(*frame, R"({"cmd": "insert_component", "link": true, "path": )" + quoted(plates[i].generic_string()) +
                        R"(, "transform": {"translation": [0, 0, )" + std::to_string(5 * i) + "]}}");
    const auto component = string_values(inserted, "component");
    const auto occurrence = string_values(inserted, "occurrence");
    CHECK(!component.empty() && !occurrence.empty());
    if (component.empty() || occurrence.empty()) {
      return;
    }
    components[i] = component.front();
    occurrences[i] = occurrence.front();
    // The definition's body: the first body uid the reply lists.
    const std::size_t at = inserted.find("\"bodies\":[\"");
    CHECK(at != std::string::npos);
    if (at == std::string::npos) {
      return;
    }
    const std::size_t start = at + std::string("\"bodies\":[\"").size();
    definitions[i] = inserted.substr(start, inserted.find('"', start) - start);
  }
  const auto sketch = string_values(run(*frame, R"({"cmd": "sketch.create"})"), "uid");
  CHECK(!sketch.empty());
  if (sketch.empty()) {
    return;
  }
  run(*frame, sketch_circle(sketch.front(), 20, 20, 10));
  const std::string cut =
      R"({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": ")" + sketch.front() +
      R"(", "region": "r{c1}"}], "extent": {"type": "distance", "distance": 10}, "operation": "cut",)"
      R"( "cut_scope": {"context": {"component": "C0", "occurrence": ""}, "targets": {"type": "explicit",)"
      R"( "included": [{"component": ")" + components[0] + R"(", "occurrence": ")" + occurrences[0] +
      R"("}, {"component": ")" + components[1] + R"(", "occurrence": ")" + occurrences[1] + R"("}]}}}})";
  run(*frame, cut);
  CHECK(!contains(std::string(frame->query(R"({"query": "timeline"})")), R"("status":"error")"));
  // Each occurrence shows a piece of its own, drilled.
  const std::string instances(frame->query(R"({"query": "instances"})"));
  const double machined = 40.0 * 40.0 * 5.0 - kPi * 5.0 * 5.0 * 5.0;
  int pieces = 0;
  for (std::size_t at = instances.find("\"machined_from\""); at != std::string::npos;
       at = instances.find("\"machined_from\"", at + 1)) {
    const std::size_t object = instances.rfind('{', at);
    const auto body = string_values(instances.substr(object, at - object), "body");
    CHECK(!body.empty());
    if (!body.empty()) {
      CHECK(near(body_volume(*frame, body.front().c_str()), machined));
      ++pieces;
    }
  }
  CHECK(pieces == 2);
  // The linked bodies keep the plates' volume, and the plates' files are
  // as they were written, also after the frame is saved.
  for (int i = 0; i < 2; ++i) {
    CHECK(near(body_volume(*frame, definitions[i].c_str()), 40.0 * 40.0 * 5.0));
  }
  frame->save_design((dir / "frame.mitcad").string(), "single");
  for (int i = 0; i < 2; ++i) {
    CHECK(read_text(plates[i]) == written[i]);
  }
  std::error_code ignored;
  std::filesystem::remove_all(dir, ignored);
}

// Standard base64 with padding, for a command's `data`.
std::string base64_of(const std::string& bytes) {
  static const char* const digits = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  std::string out;
  for (std::size_t i = 0; i < bytes.size(); i += 3) {
    const std::size_t left = std::min<std::size_t>(3, bytes.size() - i);
    std::uint32_t n = 0;
    for (std::size_t k = 0; k < 3; ++k) {
      n = (n << 8) | (k < left ? static_cast<unsigned char>(bytes[i + k]) : 0U);
    }
    for (std::size_t k = 0; k < 4; ++k) {
      out += k <= left ? digits[(n >> (18 - 6 * k)) & 63U] : '=';
    }
  }
  return out;
}

// The number after `"key":` in a JSON text, NaN when it has none.
double json_number(const std::string& text, const std::string& key) {
  const std::size_t at = text.find("\"" + key + "\":");
  if (at == std::string::npos) {
    return std::nan("");
  }
  return std::strtod(text.c_str() + at + key.size() + 3, nullptr);
}

// Point Cloud Deviation with the kernel (mitcad#2240): points on the demo
// block's faces (60 x 40 x 20) moved 0.5 mm out of the material on three
// faces and 0.3 mm into it on the other three give those distances, signed,
// within 1e-6 mm; the exact nearest points of a box's faces.
void test_point_cloud_deviation_of_a_block() {
  auto document = mitcad::new_demo_document();
  std::string xyz;
  int outside = 0;
  int inside = 0;
  const auto add = [&xyz](double x, double y, double z) {
    char line[96];
    std::snprintf(line, sizeof line, "%.6f %.6f %.6f\n", x, y, z);
    xyz += line;
  };
  for (int i = 1; i < 5; ++i) {
    for (int j = 1; j < 4; ++j) {
      add(12.0 * i, 10.0 * j, 20.5); // top, out
      add(12.0 * i, 10.0 * j, 0.3);  // bottom, in
      add(12.0 * i, -0.5, 5.0 * j);  // front, out
      add(12.0 * i, 39.7, 5.0 * j);  // back, in
      outside += 2;
      inside += 2;
    }
  }
  for (int j = 1; j < 4; ++j) {
    for (int k = 1; k < 4; ++k) {
      add(60.5, 10.0 * j, 5.0 * k); // right, out
      add(0.3, 10.0 * j, 5.0 * k);  // left, in
      ++outside;
      ++inside;
    }
  }
  const std::string inserted = run(*document, R"({"cmd": "insert_point_cloud", "file_name": "scan.xyz", "data": ")" +
                                                  base64_of(xyz) + R"("})");
  CHECK(contains(inserted, R"("name":"PointCloud1")"));
  std::string answer;
  try {
    answer = std::string(document->query(
        R"({"query": "point_cloud_deviation", "cloud": "PointCloud1", "body": "F2.b0", "tolerance": 0.4})"));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "point_cloud_deviation failed: %s\n", error.what());
    ++failures;
    return;
  }
  const double n = outside + inside;
  CHECK(std::abs(json_number(answer, "mean_signed_mm") - (0.5 * outside - 0.3 * inside) / n) < 1e-6);
  CHECK(std::abs(json_number(answer, "mean_abs_mm") - (0.5 * outside + 0.3 * inside) / n) < 1e-6);
  CHECK(std::abs(json_number(answer, "max_abs_mm") - 0.5) < 1e-6);
  CHECK(std::abs(json_number(answer, "min_mm") + 0.3) < 1e-6);
  CHECK(json_number(answer, "outside") == outside);
  CHECK(json_number(answer, "inside") == inside);
  CHECK(json_number(answer, "within_tolerance") == inside);
  CHECK(contains(answer, R"("signed":true)"));
  CHECK(contains(answer, R"("closest":)"));

  // The nearest points of a box's faces, inside and outside it.
  const mitcad::geometry::Shape box(BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape());
  const std::array<double, 6> points{5.0, 5.0, 0.3, 12.0, 5.0, 5.0};
  const rust::Vec<double> nearest = mitcad::bridge::boundary_nearest(
      box, rust::Slice<const rust::String>(), rust::Slice<const double>(points.data(), points.size()));
  CHECK(nearest.size() == 8);
  if (nearest.size() == 8) {
    CHECK(std::abs(nearest[0] - 0.3) < 1e-9);
    CHECK(std::abs(nearest[3]) < 1e-9);
    CHECK(std::abs(nearest[4] - 2.0) < 1e-9);
    CHECK(std::abs(nearest[5] - 10.0) < 1e-9);
  }
}

// Minimum Radius with the kernel (mitcad#2518): the demo block (60 x 40 x
// 20) reports no radius while its faces are planes; with roundings of 2, 5
// and 10 mm on three of its vertical edges the smallest radius is 2 mm, on
// the 2 mm rounding at corner 1 (60, 0), and a limit of 4 mm marks that
// face alone, a quarter of a cylinder of radius 2 and 20 mm high.
void test_minimum_radius_of_a_filleted_block() {
  auto document = mitcad::new_demo_document();
  const auto ask = [&document](const char* json) {
    try {
      return std::string(document->query(json));
    } catch (const rust::Error& error) {
      std::fprintf(stderr, "min_radius_analysis failed: %s\n", error.what());
      ++failures;
      return std::string();
    }
  };
  const char* const request =
      R"({"query": "min_radius_analysis", "bodies": ["F2.b0"], "limit": 4, "triangles": false})";
  const std::string flat = ask(request);
  CHECK(contains(flat, R"("smallest":null)"));
  CHECK(json_number(flat, "under_count") == 0.0);

  run(*document, fillet(quoted(corner1("F2")), 2.0));
  run(*document, fillet(quoted("E{F2:side(c2[c1,c3])|F2:side(c3[c2,c4])}"), 5.0));
  run(*document, fillet(quoted("E{F2:side(c3[c2,c4])|F2:side(c4[c3,c1])}"), 10.0));
  const std::string rounded = ask(request);
  CHECK(std::abs(json_number(rounded, "smallest") - 2.0) < 1e-6);
  CHECK(json_number(rounded, "under_count") == 1.0);
  CHECK(std::abs(json_number(rounded, "under_area") - 20.0 * kPi) < 1e-3);
  // Where: on the 2 mm rounding.
  std::array<double, 3> at{std::nan(""), std::nan(""), std::nan("")};
  const std::size_t found = rounded.find("\"at\":[");
  if (found != std::string::npos) {
    const char* p = rounded.c_str() + found + 6;
    for (double& coordinate : at) {
      char* end = nullptr;
      coordinate = std::strtod(p, &end);
      p = *end == ',' ? end + 1 : end;
    }
  }
  CHECK(at[0] > 58.0 - 1e-6 && at[0] < 60.0 + 1e-6);
  CHECK(at[1] > -1e-6 && at[1] < 2.0 + 1e-6);
  CHECK(at[2] > -1e-6 && at[2] < 20.0 + 1e-6);
  // A limit of 6 mm marks the 5 mm rounding too, 11 mm all three; a
  // planar side face picked alone has no radius.
  CHECK(json_number(ask(R"({"query": "min_radius_analysis", "bodies": ["F2.b0"], "limit": 6, "triangles": false})"),
                    "under_count") == 2.0);
  CHECK(json_number(ask(R"({"query": "min_radius_analysis", "bodies": ["F2.b0"], "limit": 11, "triangles": false})"),
                    "under_count") == 3.0);
  const std::string side =
      ask(R"j({"query": "min_radius_analysis", "faces": [{"body": "F2.b0", "face": "F2:side(c4[c3,c1])"}]})j");
  CHECK(contains(side, R"("smallest":null)"));
  CHECK(json_number(side, "faces") == 1.0);
}

// A rigid transform as 4 rows of 4.
using Placement = std::array<std::array<double, 4>, 4>;

// The innermost JSON object of `text` around the offset `at` (strings
// skipped), or "".
std::string object_around(const std::string& text, std::size_t at) {
  std::vector<std::size_t> open;
  bool in_string = false;
  for (std::size_t i = 0; i < text.size(); ++i) {
    const char c = text[i];
    if (in_string) {
      if (c == '\\') {
        ++i;
      } else if (c == '"') {
        in_string = false;
      }
      continue;
    }
    if (c == '"') {
      in_string = true;
    } else if (c == '{') {
      open.push_back(i);
    } else if (c == '}') {
      if (open.empty()) {
        return {};
      }
      const std::size_t start = open.back();
      open.pop_back();
      // Objects close innermost first: the first one around `at`.
      if (start <= at && at < i) {
        return text.substr(start, i - start + 1);
      }
    }
  }
  return {};
}

// The object of `text` holding `marker` (its first one), or "".
std::string object_with(const std::string& text, const std::string& marker) {
  const std::size_t at = text.find(marker);
  return at == std::string::npos ? std::string() : object_around(text, at);
}

// The `transform` (4 rows of 4) of a JSON object.
std::optional<Placement> transform_of(const std::string& object) {
  const std::string key = "\"transform\":";
  const std::size_t at = object.find(key);
  if (at == std::string::npos) {
    return std::nullopt;
  }
  Placement m{};
  const char* p = object.c_str() + at + key.size();
  for (int k = 0; k < 16; ++k) {
    while (*p == '[' || *p == ']' || *p == ',' || *p == ' ') {
      ++p;
    }
    char* end = nullptr;
    const double value = std::strtod(p, &end);
    if (end == p) {
      return std::nullopt;
    }
    m[static_cast<std::size_t>(k / 4)][static_cast<std::size_t>(k % 4)] = value;
    p = end;
  }
  return m;
}

// `b` in the coordinates of `a` (both rigid): a⁻¹ · b.
Placement relative_to(const Placement& a, const Placement& b) {
  Placement r{};
  for (std::size_t i = 0; i < 3; ++i) {
    for (std::size_t j = 0; j < 3; ++j) {
      for (std::size_t k = 0; k < 3; ++k) {
        r[i][j] += a[k][i] * b[k][j];
      }
    }
    for (std::size_t k = 0; k < 3; ++k) {
      r[i][3] += a[k][i] * (b[k][3] - a[k][3]);
    }
  }
  r[3][3] = 1.0;
  return r;
}

// How far apart two placements are, in millimetres: the translations'
// difference and the rotations' over 100 mm (the reported parts' size).
double placement_gap(const Placement& a, const Placement& b) {
  double gap = 0.0;
  for (std::size_t i = 0; i < 3; ++i) {
    for (std::size_t j = 0; j < 3; ++j) {
      gap = std::max(gap, 100.0 * std::abs(a[i][j] - b[i][j]));
    }
    gap = std::max(gap, std::abs(a[i][3] - b[i][3]));
  }
  return gap;
}

std::string placement_text(const Placement& m) {
  std::string text;
  for (std::size_t i = 0; i < 3; ++i) {
    char row[160];
    std::snprintf(row, sizeof row, "[%.9f %.9f %.9f %.9f]", m[i][0], m[i][1], m[i][2], m[i][3]);
    text += row;
  }
  return text;
}

// Where a body is placed in the design (the `instances` query; a body
// placed once).
std::optional<Placement> body_placement(const mitcad::Document& document, const std::string& body) {
  const std::string instances(document.query(R"({"query": "instances", "hidden": true})"));
  return transform_of(object_with(instances, "\"body\":\"" + body + "\""));
}

// GitHub #530 (mitcad#2221, follow-up of mitcad#2199), on the reporter's
// design (never committed): `github-530/` under MITCAD_MITCAD_REPORTED,
// the design of 5629413 bytes with the occurrences and joints below.
// A sled (O1, its body F34.b0) is held by Joint1 (rigid) on the root's
// box; an optocoupler board (O4, F38.b0) by Joint2 (rigid, 90 degrees,
// -1.8 mm) on the sled; screws of the same component (O25 to O28, their
// mount frame the joint origin F69) wait unjoined above the box. The
// report: a Rigid joint from a screw's frame to a hole of the sled, its
// preview and the joint added, turned the board over into the sled.
// Each preview, and the joint added, must leave the board where it is on
// the sled (to 1e-6 mm), the sled where it is in the box, and place the
// screw. On a failure the joints' frames and the preview's placements are
// printed: the first joint that no longer holds where it held.
// An environment variable's value, empty when it is not set (_dupenv_s on
// Windows, where std::getenv is deprecated under /W4).
std::string env_value(const char* name) {
#ifdef _WIN32
  char* value = nullptr;
  std::size_t size = 0;
  if (_dupenv_s(&value, &size, name) != 0 || value == nullptr) {
    return {};
  }
  std::string text(value);
  free(value);
  return text;
#else
  const char* value = std::getenv(name);
  return value != nullptr ? std::string(value) : std::string();
#endif
}

void test_reported_screw_joint_keeps_earlier_joint() {
  const std::string reported = env_value("MITCAD_MITCAD_REPORTED");
  const std::filesystem::path folder =
      !reported.empty() ? std::filesystem::path(reported) / "github-530" : std::filesystem::path();
  std::filesystem::path design;
  std::error_code error;
  if (!folder.empty() && std::filesystem::is_directory(folder, error)) {
    for (const auto& entry : std::filesystem::directory_iterator(folder, error)) {
      if (entry.path().extension() == ".mitcad" && entry.is_regular_file(error) &&
          entry.file_size(error) == std::uintmax_t{5629413}) {
        design = entry.path();
      }
    }
  }
  if (design.empty()) {
    std::puts("test_bridge: reported screw joint (GitHub #530): skipped (no design under "
              "MITCAD_MITCAD_REPORTED/github-530)");
    return;
  }
  const std::string text = read_text(design);
  for (const char* marker : {R"("uid": "O25")", R"("uid": "F39")", R"("uid": "F69")"}) {
    if (!contains(text, marker)) {
      std::printf("test_bridge: reported screw joint (GitHub #530): skipped (%s holds no %s)\n",
                  design.filename().string().c_str(), marker);
      return;
    }
  }
  auto document = mitcad::load_document(text);
  run(*document, R"({"cmd": "recompute"})");
  for (const char* joint : {"Joint1", "Joint2"}) {
    CHECK(feature_ok(*document, joint));
  }
  const std::string joints_before(document->query(R"({"query": "joints"})"));
  const auto sled = body_placement(*document, "F34.b0");
  const auto board = body_placement(*document, "F38.b0");
  CHECK(sled && board);
  if (!sled || !board) {
    return;
  }
  const Placement on_sled = relative_to(*sled, *board);

  // The joints' frames and the placements, printed when a check fails.
  const auto explain = [&](const std::string& what, const std::string& report) {
    std::fprintf(stderr, "  %s\n", what.c_str());
    const std::string joints_now(document->query(R"({"query": "joints"})"));
    for (const char* joint : {"Joint1", "Joint2"}) {
      const std::string marker = std::string("\"name\":\"") + joint + "\"";
      std::fprintf(stderr, "  %s before: %s\n  %s now: %s\n", joint,
                   object_with(joints_before, marker).c_str(), joint,
                   object_with(joints_now, marker).c_str());
    }
    if (!report.empty()) {
      const std::size_t at = report.find("\"placements\":");
      std::fprintf(stderr, "  preview: %s\n",
                   at == std::string::npos ? report.substr(0, 400).c_str()
                                           : report.substr(at, 2000).c_str());
    }
  };
  // The board on the sled and the sled in the box as `sled_now` and
  // `board_now` place them.
  const auto stays = [&](const std::string& when, const Placement& sled_now,
                         const Placement& board_now, const std::string& report) {
    const double sled_gap = placement_gap(*sled, sled_now);
    const double board_gap = placement_gap(on_sled, relative_to(sled_now, board_now));
    CHECK(sled_gap <= 1e-6);
    CHECK(board_gap <= 1e-6);
    if (sled_gap > 1e-6 || board_gap > 1e-6) {
      explain(when + ": the sled moved " + std::to_string(sled_gap) + " mm, the board on it " +
                  std::to_string(board_gap) + " mm\n  board on the sled before: " +
                  placement_text(on_sled) + "\n  after: " +
                  placement_text(relative_to(sled_now, board_now)),
              report);
    }
  };

  // Holes of the sled: a circular edge of an insert and one of the sled's
  // own body.
  std::vector<std::string> holes;
  for (const char* body : {"F34.b1", "F34.b0"}) {
    const std::string edges(document->query(std::string(R"({"query": "edges", "body": ")") + body +
                                            R"(", "curve": "circle"})"));
    const auto names = string_values(edges, "name");
    CHECK(!names.empty());
    if (!names.empty()) {
      holes.push_back(std::string(R"({"occurrence": "O1", "geometry": {"body": ")") + body +
                      R"(", "edge": ")" + names.front() + R"("}})");
    }
  }
  const std::string screw = R"({"occurrence": "O25", "geometry": "F69"})";
  for (const std::string& hole : holes) {
    const std::string report(document->preview(
        R"({"cmd": "add_feature", "def": {"type": "joint", "kind": "rigid", "a": )" + screw +
        R"(, "b": )" + hole + R"(, "flip": true}})"));
    CHECK(contains(report, R"("status":"ok")"));
    // The screw goes to the hole; the sled and the board stay unless
    // listed, and then as the preview places them.
    CHECK(contains(report, R"("path":"O25")"));
    const auto placed = [&](const char* path, const Placement& before) {
      const auto moved = transform_of(object_with(report, std::string("\"path\":\"") + path + "\""));
      return moved ? *moved : before;
    };
    stays("preview to " + hole, placed("O1", *sled), placed("O4", *board), report);
  }
  if (holes.empty()) {
    return;
  }

  // Added: the screw placed, Joint1 and Joint2 still holding, the board
  // where it was on the sled.
  const std::string added = run(*document, R"({"cmd": "add_joint", "kind": "rigid", "a": )" + screw +
                                               R"(, "b": )" + holes.front() +
                                               R"(, "flip": true, "name": "ScrewJoint"})");
  CHECK(feature_ok(*document, "ScrewJoint"));
  const std::string joints_after(document->query(R"({"query": "joints"})"));
  for (const char* joint : {"Joint1", "Joint2", "ScrewJoint"}) {
    const std::string entry = object_with(joints_after, std::string("\"name\":\"") + joint + "\"");
    CHECK(contains(entry, R"("solved":true)"));
  }
  const auto sled_after = body_placement(*document, "F34.b0");
  const auto board_after = body_placement(*document, "F38.b0");
  CHECK(sled_after && board_after);
  if (sled_after && board_after) {
    stays("added (" + added.substr(0, 200) + ")", *sled_after, *board_after, std::string());
  }
}

// mitcad#2381 (GitHub #648): a cup with a flange, its pocket's floor
// replaced onto the flange's outside face under it, or onto a plane past
// it. The wall between goes: a through-hole with no face across the
// opening, the body closed, its volume the cup's without the floor.
void test_replaced_floor_opens_a_through_hole() {
  // The flange 90 across and 6 thick (F2), the cup 60 across up to z = 30
  // (F4), its pocket 40 across from the open end down to z = 6 (F6).
  const auto cup = [] {
    auto document = mitcad::new_document();
    run(*document, R"({"cmd": "sketch.create"})"); // F1
    run(*document, sketch_circle("F1", 0, 0, 90));
    run(*document, extrude("F1", "r{c1}", 6, "new_body")); // F2
    run(*document, R"({"cmd": "sketch.create"})"); // F3
    run(*document, sketch_circle("F3", 0, 0, 60));
    run(*document, R"({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c1}"}], "start": {"type": "offset", "offset": 6}, "extent": {"type": "distance", "distance": 24}, "operation": "join", "participants": ["F2.b0"]}})"); // F4
    run(*document, R"({"cmd": "sketch.create"})"); // F5
    run(*document, sketch_circle("F5", 0, 0, 40));
    run(*document, R"({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F5", "region": "r{c1}"}], "start": {"type": "offset", "offset": 6}, "extent": {"type": "distance", "distance": 30}, "operation": "cut", "participants": ["F2.b0"]}})"); // F6
    return document;
  };
  // The name of the body's planar face whose centre is on the axis at
  // height z and whose area is `area`; empty when there is none.
  const auto face_at = [](const mitcad::Document& document, double z, double area) {
    const auto body = document.body_shape("F2.b0");
    for (int i = 0; body && i < body->face_count(); ++i) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(body->face(i), props);
      const gp_Pnt centre = props.CentreOfMass();
      if (near(props.Mass(), area) && centre.Distance(gp_Pnt(0, 0, z)) < 1e-6 &&
          !body->face_names(i).empty()) {
        return body->face_names(i).front();
      }
    }
    return std::string();
  };
  const double flange = kPi * 45.0 * 45.0 * 6.0;
  const double wall = kPi * (30.0 * 30.0 - 20.0 * 20.0) * 24.0;
  const double through = flange + wall - kPi * 20.0 * 20.0 * 6.0;

  const auto first = cup();
  CHECK(near(body_volume(*first), flange + wall));
  const std::string floor = face_at(*first, 6.0, kPi * 400.0);
  const std::string bottom = face_at(*first, 0.0, kPi * 45.0 * 45.0);
  CHECK(!floor.empty() && !bottom.empty());
  if (floor.empty() || bottom.empty()) {
    return;
  }
  const std::string onto_bottom = R"({"body": "F2.b0", "face": )" + quoted(bottom) + "}";
  const std::string targets[] = {
      // The flange's outside face, a face of the body itself.
      onto_bottom,
      // A plane 4 mm past it.
      R"({"type": "plane", "origin": [0, 0, -4], "normal": [0, 0, 1]})",
  };
  for (const std::string& target : targets) {
    auto document = cup();
    run(*document, R"({"cmd": "add_feature", "def": {"type": "replace_face", "body": "F2.b0", "faces": [)" +
                       quoted(floor) + R"(], "target": )" + target + R"(, "tangent_chain": false}})"); // F7
    const std::string timeline(document->query(R"({"query": "timeline"})"));
    CHECK(!contains(timeline, R"("status":"error")"));
    if (contains(timeline, R"("status":"error")")) {
      std::fprintf(stderr, "replace onto %s: %s\n", target.c_str(), timeline.c_str());
    }
    CHECK(body_count(*document) == 1);
    CHECK(near(body_volume(*document), through));
    const auto body = document->body_shape("F2.b0");
    CHECK(body != nullptr);
    if (!body) {
      continue;
    }
    // Closed: valid, every shell without free edges.
    CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
    int shells = 0;
    for (TopExp_Explorer it(body->occt(), TopAbs_SHELL); it.More(); it.Next()) {
      ++shells;
      CHECK(BRep_Tool::IsClosed(it.Current()));
    }
    CHECK(shells == 1);
    // Nothing across the opening: the hole's axis keeps the pocket's
    // radius from the body at every height, through the flange too.
    for (const double z : {0.0, 2.0, 4.0, 6.0, 18.0, 30.0}) {
      BRepExtrema_DistShapeShape measure(BRepBuilderAPI_MakeVertex(gp_Pnt(0, 0, z)).Vertex(),
                                         body->occt());
      CHECK(measure.IsDone() && std::abs(measure.Value() - 20.0) < 1e-6);
    }
    // The floor is gone, and no replaced face is left in its place.
    CHECK(body->find_faces(floor).empty());
    CHECK(body->find_faces("F7:replace(" + floor + ")").empty());
  }
}

// The point `[x, y, z]` after `"key":[` in a JSON text, looked for from
// `from` on; none when it has none.
std::optional<gp_Vec> json_triple(const std::string& text, const std::string& key, std::size_t from) {
  const std::string open = "\"" + key + "\":[";
  const std::size_t at = text.find(open, from);
  if (at == std::string::npos) {
    return std::nullopt;
  }
  const char* p = text.c_str() + at + open.size();
  std::array<double, 3> values{};
  for (double& value : values) {
    char* end = nullptr;
    value = std::strtod(p, &end);
    if (end == p) {
      return std::nullopt;
    }
    p = end;
    while (*p == ',' || *p == ' ') {
      ++p;
    }
  }
  return gp_Vec(values[0], values[1], values[2]);
}

// A sketch's frame as the sketch query gives it: its origin and normal.
struct SketchPlace {
  gp_Pnt origin;
  gp_Vec normal;
};

std::optional<SketchPlace> sketch_place(const mitcad::Document& document, const std::string& uid) {
  const std::string json(document.query(R"({"query": "sketch", "uid": ")" + uid + "\"}"));
  const std::size_t frame = json.find("\"frame\":{");
  if (frame == std::string::npos) {
    return std::nullopt;
  }
  const auto origin = json_triple(json, "origin", frame);
  const auto x = json_triple(json, "x_axis", frame);
  const auto y = json_triple(json, "y_axis", frame);
  if (!origin || !x || !y) {
    return std::nullopt;
  }
  return SketchPlace{gp_Pnt(origin->XYZ()), x->Crossed(*y)};
}

// The planes of the planar faces of body F2.b0 that the name finds (every
// piece of a split face), each with its area.
std::vector<std::pair<gp_Pln, double>> face_planes(const mitcad::Document& document, const std::string& name) {
  std::vector<std::pair<gp_Pln, double>> planes;
  const auto body = document.body_shape("F2.b0");
  if (!body) {
    return planes;
  }
  for (const int f : body->find_faces(name)) {
    const TopoDS_Face& face = body->face(f);
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    planes.emplace_back(surface.Plane(), props.Mass());
  }
  return planes;
}

// Whether the sketch lies in the plane: its origin on it, its normal along
// the plane's normal.
bool lies_in(const SketchPlace& place, const gp_Pln& plane) {
  return plane.Distance(place.origin) < 1e-6 && place.normal.Magnitude() > 0.5 &&
         std::abs(std::abs(gp_Dir(place.normal).Dot(plane.Axis().Direction())) - 1.0) < 1e-9;
}

// A sketch on a drafted face follows the face when the draft's fixed plane
// moves to an offset plane, and when its angle or pull direction changes,
// and Redefine Sketch Plane takes the drafted face (mitcad#2351, GitHub
// mitcad/Mitcad#622). A face that an edit of the draft splits into pieces
// that do not lie in one plane takes the sketch on its largest piece, and
// a piece of a face no longer split the whole face; both say so.
void test_sketch_on_a_drafted_face_follows_the_draft() {
  auto document = mitcad::new_demo_document(); // Sketch1 (F1, 60 x 40), Extrude1 (F2, 20 mm)
  const std::string side = "F2:side(c2[c1,c3])"; // x = 60
  const std::string top = "F2:end(" + kRectangle + ")";
  // Plane1 (F3): 20 mm along the XZ plane's normal (+y), before the draft.
  const auto plane1 = [](double distance) {
    return R"({"type": "construction_plane", "definition": {"type": "offset", "plane": "xz", "distance": )" +
           std::to_string(distance) + "}}";
  };
  run(*document, R"({"cmd": "add_feature", "def": )" + plane1(20) + "}");
  const auto draft = [&side](const std::string& plane, const std::string& angle, const std::string& more) {
    return R"({"type": "draft", "body": "F2.b0", "faces": [")" + side + R"("], "plane": ")" + plane +
           R"(", "angle": ")" + angle + "\"" + more + "}";
  };
  const auto edit_draft = [&](const std::string& def) {
    return run(*document, R"({"cmd": "edit_feature", "uid": "F4", "def": )" + def + "}");
  };
  // Draft1 (F4): the side 5 degrees about the XZ plane, leaning in towards +y.
  run(*document, R"({"cmd": "add_feature", "def": )" + draft("xz", "5 deg", "") + "}");
  // Sketch2 (F5) on the drafted side, a circle on it.
  run(*document, R"({"cmd": "sketch.create", "plane": {"face": ")" + side + R"(", "body": "F2.b0"}})");
  run(*document, sketch_circle("F5", -15, -10, 6));
  const auto on_face = [&](const std::string& face, const char* what) {
    const auto place = sketch_place(*document, "F5");
    const auto planes = face_planes(*document, face);
    const bool ok = place && planes.size() == 1 && lies_in(*place, planes.front().first);
    if (!ok) {
      std::fprintf(stderr, "  %s: Sketch2 does not lie on %s (%zu planar faces)\n", what, face.c_str(),
                   planes.size());
    }
    return ok;
  };
  // The sketch query, whose `warnings` hold the evaluation's (a face name
  // has brackets of its own, so the whole answer is searched).
  const auto sketch_warnings = [&]() { return std::string(document->query(R"({"query": "sketch", "uid": "F5"})")); };
  const auto not_failed = [&](const std::string& name) {
    const std::string entry = timeline_entry(*document, name);
    if (entry.empty() || contains(entry, R"("status":"error")")) {
      std::fprintf(stderr, "  %s: %s\n", name.c_str(), entry.c_str());
      return false;
    }
    return true;
  };
  // The frame's origin is the design origin's foot on the face's plane:
  // 60 cos(a) + p sin(a) from it, for the side turned by a about y = p.
  const auto from_origin = [&]() {
    const auto place = sketch_place(*document, "F5");
    return place ? place->origin.Distance(gp_Pnt(0, 0, 0)) : -1.0;
  };
  const double a = 5.0 * kPi / 180.0;
  CHECK(feature_ok(*document, "Draft1"));
  CHECK(feature_ok(*document, "Sketch2"));
  CHECK(on_face(side, "about XZ"));
  CHECK(near(from_origin(), 60.0 * std::cos(a)));

  // The fixed plane moved to Plane1, 20 mm on: the side turns about y = 20
  // and the sketch moves with it.
  edit_draft(draft("F3", "5 deg", ""));
  CHECK(feature_ok(*document, "Draft1"));
  CHECK(feature_ok(*document, "Sketch2"));
  CHECK(on_face(side, "about Plane1"));
  CHECK(near(from_origin(), 60.0 * std::cos(a) + 20.0 * std::sin(a)));
  // Another angle, and the pull direction flipped (the side leans out).
  edit_draft(draft("F3", "8 deg", ""));
  CHECK(feature_ok(*document, "Sketch2"));
  CHECK(on_face(side, "8 degrees"));
  edit_draft(draft("F3", "8 deg", R"(, "flip": true)"));
  CHECK(feature_ok(*document, "Draft1"));
  CHECK(feature_ok(*document, "Sketch2"));
  CHECK(on_face(side, "flipped"));

  // Redefine Sketch Plane takes the drafted face: the sketch onto the top
  // and back onto the drafted side.
  run(*document, R"({"cmd": "sketch.redefine_plane", "sketch": "F5", "plane": {"face": ")" + top +
                     R"(", "body": "F2.b0"}})");
  CHECK(on_face(top, "redefined onto the top"));
  run(*document, R"({"cmd": "sketch.redefine_plane", "sketch": "F5", "plane": {"face": ")" + side +
                     R"(", "body": "F2.b0"}})");
  CHECK(feature_ok(*document, "Sketch2"));
  CHECK(on_face(side, "redefined onto the drafted side"));

  // Symmetric about Plane1 at y = 12: the side is split there into two
  // pieces that lean away from it, 12 and 28 mm wide. The sketch on the
  // whole side lies on the larger and says so.
  run(*document, R"({"cmd": "edit_feature", "uid": "F3", "def": )" + plane1(12) + "}");
  edit_draft(draft("F3", "5 deg", R"(, "symmetric": true)"));
  CHECK(feature_ok(*document, "Draft1"));
  CHECK(not_failed("Sketch2"));
  CHECK(contains(sketch_warnings(), "is split into 2 pieces that do not lie in one plane; the sketch lies on "
                                    "the largest"));
  const auto pieces = face_planes(*document, side);
  CHECK(pieces.size() == 2);
  if (pieces.size() == 2) {
    const gp_Pln& larger = pieces[0].second > pieces[1].second ? pieces[0].first : pieces[1].first;
    const auto place = sketch_place(*document, "F5");
    CHECK(place && lies_in(*place, larger));
  }

  // The sketch moved onto a piece; the draft one-sided again: the piece's
  // whole face takes the sketch, which says so.
  run(*document, R"({"cmd": "sketch.redefine_plane", "sketch": "F5", "plane": {"face": ")" + side +
                     R"(#0", "body": "F2.b0"}})");
  CHECK(feature_ok(*document, "Sketch2"));
  CHECK(on_face(side + "#0", "on a piece"));
  edit_draft(draft("F3", "5 deg", ""));
  CHECK(feature_ok(*document, "Draft1"));
  CHECK(not_failed("Sketch2"));
  CHECK(contains(sketch_warnings(), "is no longer split; the sketch lies on the whole face"));
  CHECK(on_face(side, "on the whole face again"));
}

// A sketch's frame as the sketch query gives it: its origin and axes.
struct SketchAxes {
  gp_Pnt origin;
  gp_Vec x;
  gp_Vec y;

  gp_Pnt point(double u, double v) const { return origin.Translated(x * u + y * v); }
  gp_Vec normal() const { return x.Crossed(y); }
};

// The `sketch` query's frame, or with `query` "sketch3d" a 3D sketch's
// (mitcad#2465).
std::optional<SketchAxes> sketch_axes(const mitcad::Document& document, const std::string& uid,
                                      const std::string& query = "sketch") {
  const std::string json(document.query(R"({"query": ")" + query + R"(", "uid": ")" + uid + "\"}"));
  const std::size_t frame = json.find("\"frame\":{");
  if (frame == std::string::npos) {
    return std::nullopt;
  }
  const auto origin = json_triple(json, "origin", frame);
  const auto x = json_triple(json, "x_axis", frame);
  const auto y = json_triple(json, "y_axis", frame);
  if (!origin || !x || !y) {
    return std::nullopt;
  }
  return SketchAxes{gp_Pnt(origin->XYZ()), *x, *y};
}

// The design text without the frames its face sketches were placed with
// (mitcad#2409): the design as saved before them. Counts what it took out.
std::string without_placed_frames(std::string json, int& taken) {
  taken = 0;
  for (std::size_t at = json.find("\"placed\""); at != std::string::npos; at = json.find("\"placed\"", at)) {
    // The key's object, to its closing brace.
    std::size_t close = json.find('{', at);
    for (int depth = 0; close < json.size(); ++close) {
      depth += json[close] == '{' ? 1 : json[close] == '}' ? -1 : 0;
      if (depth == 0) {
        break;
      }
    }
    // From the comma before the key (the face's name comes first).
    std::size_t from = at;
    while (from > 0 && json[from - 1] != ',') {
      --from;
    }
    if (from == 0 || close >= json.size()) {
      break;
    }
    json.erase(from - 1, close + 2 - from);
    at = from - 1;
    ++taken;
  }
  return json;
}

// A sketch on a drafted side face keeps its place on the face when the
// draft's pull direction flips or its angle changes sign (mitcad#2409,
// follow-up of mitcad#2351): the frame it was placed with turns with the
// face about the draft's hinge, where the default frame of a face facing
// near +X would turn half a turn and put the circle off the face. A design
// saved before keeps the default frame.
void test_sketch_on_a_drafted_face_keeps_its_place() {
  auto document = mitcad::new_demo_document(); // Sketch1 (F1, 60 x 40), Extrude1 (F2, 20 mm)
  const std::string side = "F2:side(c2[c1,c3])"; // x = 60, y 0..40, z 0..20
  const auto draft = [&side](const std::string& angle, const std::string& more) {
    return R"({"type": "draft", "body": "F2.b0", "faces": [")" + side + R"("], "plane": "xz", "angle": ")" + angle +
           "\"" + more + "}";
  };
  const auto edit_draft = [&](const std::string& def) {
    return run(*document, R"({"cmd": "edit_feature", "uid": "F3", "def": )" + def + "}");
  };
  // Draft1 (F3): the side 5 degrees about the XZ plane: its hinge is the
  // line x = 60, y = 0 (the fixed plane's section of the side).
  run(*document, R"({"cmd": "add_feature", "def": )" + draft("5 deg", "") + "}");
  // Sketch2 (F4) on the drafted side.
  run(*document, R"({"cmd": "sketch.create", "plane": {"face": ")" + side + R"(", "body": "F2.b0"}})");
  CHECK(feature_ok(*document, "Draft1"));
  CHECK(feature_ok(*document, "Sketch2"));
  // The plane keeps the frame it was placed with.
  const std::string sketch(document->query(R"({"query": "sketch", "uid": "F4"})"));
  CHECK(contains(sketch, R"("placed":{"origin":)"));
  const auto placed = sketch_axes(*document, "F4");
  CHECK(placed.has_value());
  if (!placed) {
    return;
  }
  // An off-centre circle on it, about (60, 26, 13) on the face, whichever
  // way the frame's axes point.
  const gp_Vec normal = placed->normal();
  const gp_Vec offset(placed->origin, gp_Pnt(60.0, 26.0, 13.0));
  const gp_Vec along = offset - normal * offset.Dot(normal);
  const double u = std::round(along.Dot(placed->x) * 1000.0) / 1000.0;
  const double v = std::round(along.Dot(placed->y) * 1000.0) / 1000.0;
  run(*document, sketch_circle("F4", u, v, 6));
  CHECK(feature_ok(*document, "Sketch2"));
  const gp_Pnt centre = placed->point(u, v);
  // On the side, within it: the circle lies on the face.
  const auto inside = [](const gp_Pnt& p) {
    return p.Y() > 3.0 && p.Y() < 37.0 && p.Z() > 3.0 && p.Z() < 17.0 && std::abs(p.X() - 60.0) < 6.0;
  };
  CHECK(inside(centre));
  // Where the tilt about the hinge takes the centre: turned about z through
  // (60, 0) by the angle from the placed frame's normal to the new one.
  const auto tilted = [&](const gp_Vec& normal) {
    const gp_Vec n0 = placed->normal();
    const double angle = std::atan2(n0.Crossed(normal).Z(), n0.Dot(normal));
    const double dx = centre.X() - 60.0;
    const double dy = centre.Y();
    return gp_Pnt(60.0 + dx * std::cos(angle) - dy * std::sin(angle), dx * std::sin(angle) + dy * std::cos(angle),
                  centre.Z());
  };
  const auto keeps_its_place = [&](const char* what) {
    const auto now = sketch_axes(*document, "F4");
    if (!now || !feature_ok(*document, "Draft1") || !feature_ok(*document, "Sketch2")) {
      std::fprintf(stderr, "  %s: no frame\n", what);
      return false;
    }
    const gp_Pnt at = now->point(u, v);
    const gp_Pnt expected = tilted(now->normal());
    const bool ok = at.Distance(expected) < 0.01 && inside(at) && now->x.Dot(placed->x) > 0.9;
    if (!ok) {
      std::fprintf(stderr, "  %s: centre (%.4f, %.4f, %.4f), expected (%.4f, %.4f, %.4f)\n", what, at.X(), at.Y(),
                   at.Z(), expected.X(), expected.Y(), expected.Z());
    }
    return ok;
  };
  CHECK(keeps_its_place("placed"));

  // The pull direction flipped: the side leans the other way, the circle
  // stays on it, turned about the hinge.
  edit_draft(draft("5 deg", R"(, "flip": true)"));
  CHECK(keeps_its_place("flipped"));
  // The angle's sign changed instead, and another angle.
  edit_draft(draft("-5 deg", ""));
  CHECK(keeps_its_place("negative angle"));
  edit_draft(draft("8 deg", ""));
  CHECK(keeps_its_place("8 degrees"));
  // Back as it was placed: where it was.
  edit_draft(draft("5 deg", ""));
  const auto back = sketch_axes(*document, "F4");
  CHECK(back && back->point(u, v).Distance(centre) < 1e-6);

  // A design saved before mitcad#2409 (no placed frame) opens with the
  // sketch where it was, and keeps the default frame: it gets no placed
  // frame by opening or by an edit, and the flip turns it as before.
  int taken = 0;
  const std::string old = without_placed_frames(std::string(document->to_json()), taken);
  CHECK(taken == 1);
  auto opened = mitcad::load_document(old);
  run(*opened, R"({"cmd": "recompute"})");
  const auto reopened = sketch_axes(*opened, "F4");
  CHECK(reopened && reopened->point(u, v).Distance(centre) < 1e-6);
  run(*opened, R"({"cmd": "edit_feature", "uid": "F3", "def": )" + draft("5 deg", R"(, "flip": true)") + "}");
  CHECK(feature_ok(*opened, "Sketch2"));
  const auto turned = sketch_axes(*opened, "F4");
  CHECK(turned && turned->x.Dot(placed->x) < -0.9);
  CHECK(!contains(std::string(opened->to_json()), "\"placed\""));
}

// The first point of a 3D sketch where the solve put it, in the
// component's coordinates (the `sketch3d` query's `position`).
std::optional<gp_Pnt> spatial_point(const mitcad::Document& document, const std::string& uid) {
  const std::string json(document.query(R"({"query": "sketch3d", "uid": ")" + uid + "\"}"));
  const std::size_t points = json.find("\"points\":[");
  if (points == std::string::npos) {
    return std::nullopt;
  }
  const auto at = json_triple(json, "position", points);
  if (!at) {
    return std::nullopt;
  }
  return gp_Pnt(at->XYZ());
}

// A 3D sketch created on a drafted side face keeps its place on the face
// (mitcad#2465, follow-up of mitcad#2409): sketch3d.create stores the
// face's frame in the support, which turns with the face about the draft's
// hinge when the pull direction flips or the angle changes sign, where the
// default frame of a face facing near +X would turn half a turn and put
// the point off the face. A 3D sketch saved before keeps the default frame.
void test_spatial_sketch_on_a_drafted_face_keeps_its_place() {
  auto document = mitcad::new_demo_document(); // Sketch1 (F1, 60 x 40), Extrude1 (F2, 20 mm)
  const std::string side = "F2:side(c2[c1,c3])"; // x = 60, y 0..40, z 0..20
  const auto draft = [&side](const std::string& angle, const std::string& more) {
    return R"({"type": "draft", "body": "F2.b0", "faces": [")" + side + R"("], "plane": "xz", "angle": ")" + angle +
           "\"" + more + "}";
  };
  const auto edit_draft = [&](const std::string& def) {
    return run(*document, R"({"cmd": "edit_feature", "uid": "F3", "def": )" + def + "}");
  };
  // Draft1 (F3): the side 5 degrees about the XZ plane, hinged on the line
  // x = 60, y = 0.
  run(*document, R"({"cmd": "add_feature", "def": )" + draft("5 deg", "") + "}");
  // 3DSketch1 (F4) created on the drafted side: its support keeps the
  // frame it was created with.
  const std::string created =
      run(*document, R"({"cmd": "sketch3d.create", "support": {"face": ")" + side + R"(", "body": "F2.b0"}})");
  CHECK(contains(created, R"("uid":"F4")"));
  CHECK(feature_ok(*document, "Draft1"));
  CHECK(feature_ok(*document, "3DSketch1"));
  const std::string sketch(document->query(R"({"query": "sketch3d", "uid": "F4"})"));
  CHECK(contains(sketch, R"("placed":{"origin":)"));
  const auto placed = sketch_axes(*document, "F4", "sketch3d");
  CHECK(placed.has_value());
  if (!placed) {
    return;
  }
  // A fixed point on the side, about (60, 26, 13), off its middle,
  // whichever way the frame's axes point.
  const gp_Vec normal = placed->normal();
  const gp_Vec offset(placed->origin, gp_Pnt(60.0, 26.0, 13.0));
  const gp_Vec along = offset - normal * offset.Dot(normal);
  const double u = std::round(along.Dot(placed->x) * 1000.0) / 1000.0;
  const double v = std::round(along.Dot(placed->y) * 1000.0) / 1000.0;
  run(*document, R"({"cmd": "sketch3d.add_point", "sketch": "F4", "at": [)" + std::to_string(u) + "," +
                     std::to_string(v) + R"(,0], "fixed": true})");
  CHECK(feature_ok(*document, "3DSketch1"));
  const gp_Pnt point = placed->point(u, v);
  const auto solved = spatial_point(*document, "F4");
  CHECK(solved && solved->Distance(point) < 1e-6);
  const auto inside = [](const gp_Pnt& p) {
    return p.Y() > 3.0 && p.Y() < 37.0 && p.Z() > 3.0 && p.Z() < 17.0 && std::abs(p.X() - 60.0) < 6.0;
  };
  CHECK(inside(point));
  // Where the tilt about the hinge takes the point: turned about z through
  // (60, 0) by the angle from the placed frame's normal to the new one.
  const auto tilted = [&](const gp_Vec& normal) {
    const gp_Vec n0 = placed->normal();
    const double angle = std::atan2(n0.Crossed(normal).Z(), n0.Dot(normal));
    const double dx = point.X() - 60.0;
    const double dy = point.Y();
    return gp_Pnt(60.0 + dx * std::cos(angle) - dy * std::sin(angle), dx * std::sin(angle) + dy * std::cos(angle),
                  point.Z());
  };
  const auto keeps_its_place = [&](const char* what) {
    const auto now = sketch_axes(*document, "F4", "sketch3d");
    const auto at = spatial_point(*document, "F4");
    if (!now || !at || !feature_ok(*document, "Draft1") || !feature_ok(*document, "3DSketch1")) {
      std::fprintf(stderr, "  %s: no frame or point\n", what);
      return false;
    }
    const gp_Pnt expected = tilted(now->normal());
    const bool ok = at->Distance(expected) < 0.01 && inside(*at) && now->x.Dot(placed->x) > 0.9;
    if (!ok) {
      std::fprintf(stderr, "  %s: point (%.4f, %.4f, %.4f), expected (%.4f, %.4f, %.4f)\n", what, at->X(), at->Y(),
                   at->Z(), expected.X(), expected.Y(), expected.Z());
    }
    return ok;
  };
  CHECK(keeps_its_place("placed"));

  // The pull direction flipped, the angle's sign changed, another angle:
  // the point stays on the side, turned about the hinge.
  edit_draft(draft("5 deg", R"(, "flip": true)"));
  CHECK(keeps_its_place("flipped"));
  edit_draft(draft("-5 deg", ""));
  CHECK(keeps_its_place("negative angle"));
  edit_draft(draft("8 deg", ""));
  CHECK(keeps_its_place("8 degrees"));
  edit_draft(draft("5 deg", ""));
  const auto back = spatial_point(*document, "F4");
  CHECK(back && back->Distance(point) < 1e-6);

  // A 3D sketch saved without the frame opens unchanged and keeps the
  // default frame: it gets none by opening or by an edit, and the flip
  // turns it half a turn as before.
  int taken = 0;
  const std::string old = without_placed_frames(std::string(document->to_json()), taken);
  CHECK(taken == 1);
  auto opened = mitcad::load_document(old);
  run(*opened, R"({"cmd": "recompute"})");
  const auto reopened = spatial_point(*opened, "F4");
  CHECK(reopened && reopened->Distance(point) < 1e-6);
  run(*opened, R"({"cmd": "edit_feature", "uid": "F3", "def": )" + draft("5 deg", R"(, "flip": true)") + "}");
  CHECK(feature_ok(*opened, "3DSketch1"));
  const auto turned = sketch_axes(*opened, "F4", "sketch3d");
  CHECK(turned && turned->x.Dot(placed->x) < -0.9);
  CHECK(!contains(std::string(opened->to_json()), "\"placed\""));
}

// The surface quality analyses' samples (mitcad#2517): each vertex's
// principal curvatures, the larger first, `expected` for the vertices
// `where` takes (by the vertex and its outward normal); how many were
// checked, -1 when one is off by more than 1e-6 or has none.
template <class Where>
int curvatures_are(const mitcad::bridge::SurfaceSampleMesh& mesh, std::array<double, 2> expected, Where where) {
  int checked = 0;
  const std::size_t count =
      std::min({mesh.vertices.size() / 3, mesh.normals.size() / 3, mesh.curvatures.size() / 2});
  for (std::size_t v = 0; v < count; ++v) {
    const gp_Pnt p(mesh.vertices[3 * v], mesh.vertices[3 * v + 1], mesh.vertices[3 * v + 2]);
    const gp_Vec n(mesh.normals[3 * v], mesh.normals[3 * v + 1], mesh.normals[3 * v + 2]);
    if (!where(p, n)) {
      continue;
    }
    const double k1 = mesh.curvatures[2 * v];
    const double k2 = mesh.curvatures[2 * v + 1];
    if (!(std::abs(k1 - expected[0]) < 1e-6 && std::abs(k2 - expected[1]) < 1e-6)) {
      std::fprintf(stderr, "curvature at (%g, %g, %g): %g, %g; expected %g, %g\n", p.X(), p.Y(), p.Z(), k1, k2,
                   expected[0], expected[1]);
      return -1;
    }
    ++checked;
  }
  return checked;
}

// Surface quality analyses (mitcad#2517) with the kernel: the principal
// curvatures at the mesh vertices of a ball (1/R both ways, its poles
// too), a shaft (1/R round it, none along it), the plane ends and a box's
// faces (zero), and a bore through a block (hollow: -1/R), signed positive
// where a face bulges outwards, with outward normals; iso curves trimmed
// to their faces (the block's top crossed by the bore gives two pieces of
// a curve across it), with a ball's normal curvature 1/R along every one;
// and the surface_analysis query's zebra stripes and iso curves on the demo
// block (60 x 40 x 20), logged counts.
void test_surface_quality_of_known_surfaces() {
  const rust::Slice<const rust::String> all;
  const auto samples = [&all](const TopoDS_Shape& occt) {
    const mitcad::geometry::Shape shape(occt);
    return mitcad::bridge::surface_samples(shape, all, 0.01, 0.2, 0);
  };
  const auto anywhere = [](const gp_Pnt&, const gp_Vec&) { return true; };

  // A ball of radius 5: 0.2 both ways everywhere, normals out of it.
  const mitcad::bridge::SurfaceSampleMesh ball = samples(BRepPrimAPI_MakeSphere(5.0).Shape());
  CHECK(ball.vertices.size() > 30 && ball.curvatures.size() * 3 == ball.vertices.size() * 2);
  CHECK(curvatures_are(ball, {0.2, 0.2}, anywhere) == static_cast<int>(ball.vertices.size() / 3));
  bool outward = true;
  for (std::size_t v = 0; 3 * v + 2 < ball.vertices.size(); ++v) {
    const gp_Vec p(ball.vertices[3 * v], ball.vertices[3 * v + 1], ball.vertices[3 * v + 2]);
    const gp_Vec n(ball.normals[3 * v], ball.normals[3 * v + 1], ball.normals[3 * v + 2]);
    outward = outward && n.Dot(p) > 0.999 * p.Magnitude();
  }
  CHECK(outward);

  // A shaft of radius 4: 0.25 round it and none along it on its side, zero
  // on its plane ends.
  const mitcad::bridge::SurfaceSampleMesh shaft = samples(BRepPrimAPI_MakeCylinder(4.0, 10.0).Shape());
  const auto side = [](const gp_Pnt&, const gp_Vec& n) { return std::abs(n.Z()) < 1e-6; };
  const auto ends = [](const gp_Pnt&, const gp_Vec& n) { return std::abs(std::abs(n.Z()) - 1.0) < 1e-6; };
  CHECK(curvatures_are(shaft, {0.25, 0.0}, side) > 10);
  CHECK(curvatures_are(shaft, {0.0, 0.0}, ends) > 10);
  CHECK(shaft.face_triangles.size() == 3);

  // A box: zero everywhere; a bore of radius 4 through a block: hollow.
  CHECK(curvatures_are(samples(BRepPrimAPI_MakeBox(10.0, 20.0, 30.0).Shape()), {0.0, 0.0}, anywhere) > 0);
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(20.0, 20.0, 10.0).Shape();
  const TopoDS_Shape tool =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10.0, 10.0, -1.0), gp_Dir(0.0, 0.0, 1.0)), 4.0, 12.0).Shape();
  BRepAlgoAPI_Cut cut(block, tool);
  CHECK(cut.IsDone());
  const TopoDS_Shape bored = cut.Shape();
  const auto bore = [](const gp_Pnt& p, const gp_Vec& n) {
    return std::abs(n.Z()) < 1e-6 && std::abs(std::hypot(p.X() - 10.0, p.Y() - 10.0) - 4.0) < 1e-3;
  };
  CHECK(curvatures_are(samples(bored), {0.0, -0.25}, bore) > 10);

  // Iso curves: a box's faces give two whole curves each per count; the
  // bored block's top and bottom have curves broken by the bore.
  const mitcad::geometry::Shape box(BRepPrimAPI_MakeBox(10.0, 20.0, 30.0).Shape());
  const mitcad::bridge::IsoCurveSet boxed = mitcad::bridge::face_isocurves(box, all, 3, 0.01);
  CHECK(boxed.counts.size() == 6 * 2 * 3);
  CHECK(boxed.points.size() == boxed.normals.size() && boxed.curvatures.size() * 3 == boxed.points.size());
  const mitcad::geometry::Shape bored_shape(bored);
  const mitcad::bridge::IsoCurveSet broken = mitcad::bridge::face_isocurves(bored_shape, all, 1, 0.01);
  CHECK(broken.counts.size() > static_cast<std::size_t>(bored_shape.face_count()) * 2);
  // A ball's every curve bends 1/R along it, where it has a normal.
  const mitcad::geometry::Shape sphere(BRepPrimAPI_MakeSphere(5.0).Shape());
  const mitcad::bridge::IsoCurveSet round = mitcad::bridge::face_isocurves(sphere, all, 2, 0.01);
  CHECK(round.counts.size() == 4);
  int bent = 0;
  for (const double k : round.curvatures) {
    if (std::isfinite(k)) {
      CHECK(std::abs(k - 0.2) < 1e-6);
      ++bent;
    }
  }
  CHECK(bent > 20);

  // The query on the demo block: three stripes from +Z, 30 % of each dark,
  // make its top (0°) and bottom (180°) dark and its sides (90°, half way
  // through a stripe) light; two curves each way per face.
  auto document = mitcad::new_demo_document();
  std::string zebra;
  std::string isocurves;
  try {
    zebra = std::string(document->query(
        R"({"query": "surface_analysis", "analysis": {"type": "zebra", "bodies": ["F2.b0"], "stripes": 3, "width": 0.3}, "geometry": false})"));
    isocurves = std::string(document->query(
        R"({"query": "surface_analysis", "analysis": {"type": "isocurve", "bodies": ["F2.b0"], "count": 2}, "geometry": false})"));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "surface_analysis failed: %s\n", error.what());
    ++failures;
    return;
  }
  std::printf("surface quality: zebra dark %g mm^2 (%g triangles), light %g mm^2 (%g triangles); %g iso curves of "
              "%g points\n",
              json_number(zebra, "dark_area"), json_number(zebra, "dark_triangles"), json_number(zebra, "light_area"),
              json_number(zebra, "light_triangles"), json_number(isocurves, "curves"),
              json_number(isocurves, "points"));
  CHECK(std::abs(json_number(zebra, "dark_area") - 2.0 * 60.0 * 40.0) < 1e-6);
  CHECK(std::abs(json_number(zebra, "light_area") - 2.0 * (60.0 + 40.0) * 20.0) < 1e-6);
  CHECK(json_number(zebra, "dark_triangles") >= 4);
  CHECK(json_number(isocurves, "curves") == 6 * 2 * 2);
  CHECK(json_number(isocurves, "points") >= 6 * 2 * 2 * 2);
}

// mitcad#7005: a body as a feature found it, so that what the feature picked
// on it can be shown after the feature took it away.
void test_body_as_a_feature_found_it() {
  const auto document = slot_chamfered(60, R"({"type": "equal_distance", "distance": 2})");
  const auto before = document->body_shape_before("F5", "F2.b0");
  CHECK(before != nullptr);
  if (!before) {
    return;
  }
  // The slot's rim, sharp there and chamfered in the body now.
  const gp_Pnt rim(59, 20, 20);
  const auto has_edge_at = [&rim](const mitcad::geometry::Shape& shape) {
    for (TopExp_Explorer it(shape.occt(), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      if (curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(rim) < 1e-6) {
        return true;
      }
    }
    return false;
  };
  const auto now = document->body_shape("F2.b0");
  CHECK(now && !has_edge_at(*now));
  CHECK(has_edge_at(*before));
  CHECK(now && mitcad::geometry::volume(*before) > mitcad::geometry::volume(*now));
  // Before the slot was cut: the whole block.
  const auto block = document->body_shape_before("F4", "F2.b0");
  CHECK(block && near(mitcad::geometry::volume(*block), 60.0 * 40.0 * 20.0));
  // Not there yet, and nothing the design has.
  CHECK(!document->body_shape_before("F2", "F2.b0"));
  CHECK(!document->body_shape_before("F9", "F2.b0"));
  CHECK(!document->body_shape_before("F5", "F9.b0"));
  CHECK(!document->body_shape_before("", ""));
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(bridge) {
  // One test by its name (`test_bridge thread-ends`), else all.
  if (argc > 1 && std::string(argv[1]) == "thread-ends") {
    test_thread_end_pieces_keep_their_names();
    return failures == 0 ? 0 : 1;
  }
  if (argc > 1 && std::string(argv[1]) == "memory-guard") {
    test_memory_guard_in_a_shared_slice();
    test_commit_limit_of_growing_page_files();
    return failures == 0 ? 0 : 1;
  }
  if (argc > 1 && std::string(argv[1]) == "screw-joint-530") {
    test_reported_screw_joint_keeps_earlier_joint();
    return failures == 0 ? 0 : 1;
  }
  if (argc > 1 && std::string(argv[1]) == "drafted-face-2351") {
    test_sketch_on_a_drafted_face_follows_the_draft();
    return failures == 0 ? 0 : 1;
  }
  if (argc > 1 && std::string(argv[1]) == "drafted-face-2409") {
    test_sketch_on_a_drafted_face_keeps_its_place();
    return failures == 0 ? 0 : 1;
  }
  if (argc > 1 && std::string(argv[1]) == "drafted-face-2465") {
    test_spatial_sketch_on_a_drafted_face_keeps_its_place();
    return failures == 0 ? 0 : 1;
  }
  if (argc > 1 && std::string(argv[1]) == "min-radius-2518") {
    test_minimum_radius_of_a_filleted_block();
    return failures == 0 ? 0 : 1;
  }
  test_block_fillet_and_dimension_change();
  test_join_boss_fillet_follows_the_boss();
  test_cut_hole_lost_edge_and_split_body();
  test_chamfer_intersect_and_several_profiles();
  test_chamfer_over_a_narrow_wall();
  test_preview_and_profile_handles();
  test_rejected_commands();
  test_design_file_load_and_recompute();
  test_report();
  test_design_file_errors();
  test_datums_and_analysis_shapes();
  test_section_occurrence_coordinates();
  test_clips_together();
  test_prepared_section_analysis();
  test_section_copies_kept();
  test_repeated_bodies_cut_once();
  test_body_measure_stopped_goes_on();
  test_job_cancelled_from_another_thread();
  test_jobs_handed_between_threads();
  test_kernel_operation_cancelled_inside();
  test_kernel_call_given_up();
  test_kernel_calls_given_up_by_family();
  test_modelled_thread_given_up();
  test_shell_given_up_says_why();
  test_booleans_given_up();
  test_geometry_check_given_up(); // mitcad#7139
  test_remote_bridge();
  test_linked_projection_follows_its_source();
  test_a_cylinders_side_face_projects_as_its_outline();
  test_boundary_distances_on_spline_faces();
  test_boundary_distances_of_a_plate_with_holes();
  test_boundary_distances_off_free_form_faces();
  test_panic_note();
  test_reader_panic_is_an_error();
  test_segment_crossings();
  test_segment_crossings_of_a_meshed_body();
  test_out_of_memory_in_an_operation();
  test_memory_guard_in_a_shared_slice();
  test_commit_limit_of_growing_page_files();
  test_live_hub();
  test_pattern_of_features_in_one_boolean();
  test_exceptions_across_the_bridge();
  test_thread_end_pieces_keep_their_names();
  test_face_extruded_up_to_a_face_of_its_own_body();
  test_join_apart_warns();
  test_assembly_cut_through_two_linked_plates();
  test_point_cloud_deviation_of_a_block();
  test_reported_screw_joint_keeps_earlier_joint();
  test_boundary_distances_without_a_surface();
  test_sketch_on_a_drafted_face_follows_the_draft();
  test_sketch_on_a_drafted_face_keeps_its_place();
  test_replaced_floor_opens_a_through_hole();
  test_spatial_sketch_on_a_drafted_face_keeps_its_place();
  test_minimum_radius_of_a_filleted_block();
  test_surface_quality_of_known_surfaces(); // mitcad#2517
  test_identical_copies_built_once(); // mitcad#2694
  test_pocket_in_a_grid_copy_survives_new_counts(); // mitcad#2694
  test_body_as_a_feature_found_it(); // mitcad#7005

  if (failures == 0) {
    std::puts("test_bridge: all checks passed");
  }
  return failures == 0 ? 0 : 1;
}
