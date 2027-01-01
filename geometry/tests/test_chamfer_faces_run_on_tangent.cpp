// SPDX-License-Identifier: MIT
// Chamfer along an edge that stops at a vertex though its two faces run on
// past it nearly tangent (mitcad#6388): a flat face beside a ruled one, the
// edge split short of the wall they end at, and a ball and a cylinder whose
// two crossing curves come close at the waist. The kernel's bevel ran on past
// the vertex: refused, or a body that is not valid. It ends there, closed by
// a flat face across the edge, or is refused in words where that face does
// not fit. A bevel that reaches past the wall beyond the vertex goes on past
// the narrow face there at its full size, cut by the wall, where MitCad
// builds it so.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>

#include "bevel_run_on_tangent.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(shape, kind, all);
  return all.Extent();
}

// The body with its faces named N1, N2, ...
ShapePtr named_body(const run_on::Body& body) {
  std::vector<Shape::NamedFace> faces;
  int                           count = 0;
  for (TopExp_Explorer f(body.shape, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++count)}});
  }
  return std::make_shared<Shape>(body.shape, faces);
}

// The body's edges through the points `on` (every piece of the part to
// chamfer), by name, chamfered at an equal distance.
std::vector<ChamferSet> set_of(const Shape& named, const std::vector<gp_Pnt>& on, bool chain, double distance) {
  ChamferSet set;
  set.spec.distance = distance;
  set.tangent_chain = chain;
  for (const gp_Pnt& p : on) {
    const TopoDS_Edge edge = run_on::edge_at(named.occt(), p);
    std::string       found;
    for (int e = 0; !edge.IsNull() && e < named.edge_count(); ++e) {
      if (named.edge(e).IsSame(edge)) {
        found = named.edge_name(e);
      }
    }
    CHECK(!found.empty());
    set.edges.push_back(found);
  }
  return {set};
}

// The chamfer built: valid, the volume changed by the sections' (see
// bevel_run_on_tangent.hpp). With Tangent Chain off it ends at each of the
// body's ends in a flat face named after the feature and the vertex; with it
// on (`chain`) it runs on over them, and has no such face.
void check_chamfer(const char* name, const run_on::Body& body, const std::vector<gp_Pnt>& on, bool chain,
                   bool concave, double distance, double unit, double bent) {
  CHECK(!body.shape.IsNull());
  if (body.shape.IsNull()) {
    return;
  }
  const ShapePtr named  = named_body(body);
  const double   before = volume_of(body.shape);
  const double   wanted = (concave ? 1.0 : -1.0) * distance * distance * unit;
  const ShapePtr result = chamfer("F2", *named, set_of(*named, on, chain, distance));
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const double change  = volume_of(result->occt()) - before;
  int          corners = 0;
  for (int f = 0; f < result->face_count(); ++f) {
    CHECK(!result->face_names(f).empty());
    for (const std::string& face : result->face_names(f)) {
      corners += face.rfind("F2:corner(", 0) == 0 ? 1 : 0;
    }
  }
  std::printf("%s, distance %g, Tangent Chain %s: volume changed by %.4f mm^3 (sections: %.4f), %d faces, %d at the "
              "ends\n",
              name, distance, chain ? "on" : "off", change, wanted, count_of(result->occt(), TopAbs_FACE), corners);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(count_of(result->occt(), TopAbs_SOLID) == 1);
  CHECK(corners == (chain ? 0 : static_cast<int>(body.ends.size())));
  for (const gp_Pnt& end : body.ends) {
    CHECK(run_on::vertex_at(result->occt(), end).IsNull() == chain);
  }
  CHECK(std::abs(change - wanted) <= bent * std::abs(wanted));
}

// The chamfer refused, in words that say what is wrong.
void check_refused(const char* name, const run_on::Body& body, const std::vector<gp_Pnt>& on, double distance) {
  CHECK(!body.shape.IsNull());
  if (body.shape.IsNull()) {
    return;
  }
  const ShapePtr named = named_body(body);
  std::string    said;
  try {
    const ShapePtr result = chamfer("F2", *named, set_of(*named, on, false, distance));
    std::printf("%s, distance %g: built, %s\n", name, distance,
                result && BRepCheck_Analyzer(result->occt()).IsValid() ? "valid" : "not valid");
  } catch (const std::exception& error) {
    said = error.what();
    std::printf("%s, distance %g: %s\n", name, distance, said.c_str());
  }
  CHECK(said.find("run on past that vertex nearly tangent") != std::string::npos);
  CHECK(said.find("make the bevel narrower") != std::string::npos);
}

// The chamfer wider than the flat face beside the edge's end, which reaches
// past the wall at x = 6: built past that face's far edge at its full size and
// cut by the wall, still ending at the vertex. (Run on past the vertex to the
// wall it would add, or on the convex body take away, 3.5739 mm^3 at the
// distance 2, not 3.5224.)
void check_past_the_wall(const char* name, const run_on::Body& body, bool concave, double end,
                         double distance) {
  CHECK(!body.shape.IsNull());
  if (body.shape.IsNull()) {
    return;
  }
  const ShapePtr named  = named_body(body);
  const double   before = volume_of(body.shape);
  const double   wanted = (concave ? 1.0 : -1.0) * run_on::flat_bevel_volume(end, distance);
  const ShapePtr result = chamfer("F2", *named, set_of(*named, {body.middle}, false, distance));
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const double change  = volume_of(result->occt()) - before;
  int          corners = 0;
  std::string  names;
  for (int f = 0; f < result->face_count(); ++f) {
    CHECK(!result->face_names(f).empty());
    for (const std::string& face : result->face_names(f)) {
      corners += face.rfind("F2:corner(", 0) == 0 ? 1 : 0;
      names += " " + face;
    }
  }
  double farthest = -1.0;
  for (TopExp_Explorer v(result->occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    farthest = std::max(farthest, BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).X());
  }
  std::printf("%s, distance %g, past the wall: volume changed by %.4f mm^3 (the bevel's: %.4f), farthest x %.6f, %d "
              "at the ends, faces:%s\n",
              name, distance, change, wanted, farthest, corners, names.c_str());
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(count_of(result->occt(), TopAbs_SOLID) == 1);
  CHECK(corners == 1);
  CHECK(!run_on::vertex_at(result->occt(), run_on::on_parabola(end)).IsNull());
  CHECK(farthest <= run_on::kLength + 1.0e-5);
  CHECK(std::abs(change - wanted) <= 0.005);
}

// With Tangent Chain on: a valid solid, or an error in words.
void check_never_invalid(const char* name, const run_on::Body& body, const std::vector<gp_Pnt>& on, double distance) {
  CHECK(!body.shape.IsNull());
  if (body.shape.IsNull()) {
    return;
  }
  const ShapePtr named = named_body(body);
  try {
    const ShapePtr result = chamfer("F2", *named, set_of(*named, on, true, distance));
    CHECK(result != nullptr && BRepCheck_Analyzer(result->occt()).IsValid());
    std::printf("%s, distance %g, Tangent Chain on: built\n", name, distance);
  } catch (const std::exception& error) {
    std::printf("%s, distance %g, Tangent Chain on: %s\n", name, distance, error.what());
    CHECK(std::string(error.what()).find("chamfer") != std::string::npos);
  }
}

void test_chamfer_stops_before_a_wall() {
  const double unit = run_on::flat_bevel_section(5.5);
  for (const bool concave : {true, false}) {
    const run_on::Body body = run_on::flat_and_ruled(concave, 5.5);
    const char* const  name = concave ? "flat, concave" : "flat, convex";
    for (const bool chain : {true, false}) {
      check_chamfer(name, body, {body.middle}, chain, concave, 0.5, unit, 0.15);
    }
    check_past_the_wall(name, body, concave, 5.5, 2.0);
  }
}

void test_chamfer_stops_at_the_waist_of_two_crossing_curves() {
  const double unit = run_on::waist_bevel_section(0.3, 0.3);
  for (const bool concave : {true, false}) {
    const run_on::Body body = run_on::ball_and_cylinder(concave, 0.3, 0.3);
    // (The seams cut the part to chamfer in two, mirrored in y = 0.)
    const std::vector<gp_Pnt> on   = {body.middle, gp_Pnt(body.middle.X(), -body.middle.Y(), body.middle.Z())};
    const char* const         name = concave ? "ball and cylinder joined" : "ball and cylinder in common";
    check_chamfer(name, body, on, false, concave, 0.2, unit, 0.1);
    check_refused(name, body, on, 1.0);
    // (With Tangent Chain on the bevel goes all the way round. At 0.5 its
    // contact folds at the waist, where the edge's radius is 0.3.)
    check_never_invalid(name, body, on, 0.5);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_faces_run_on_tangent) {
  test::guarded("test_chamfer_stops_before_a_wall", test::test_chamfer_stops_before_a_wall);
  test::guarded("test_chamfer_stops_at_the_waist_of_two_crossing_curves",
                test::test_chamfer_stops_at_the_waist_of_two_crossing_curves);
  if (test::failures == 0) {
    std::puts("test_chamfer_faces_run_on_tangent: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
