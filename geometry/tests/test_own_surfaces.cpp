// SPDX-License-Identifier: MIT
// A body on surfaces of its own (own_surfaces, mitcad#7449). A piece fitted
// to a body by cutting it with that body has the body's very surface objects
// on the faces the cut made; a fillet weld's bead cut so by two pipes then
// had the whole pipe in common with each. Cut by such a copy it shares none,
// and lies on the same faces.
//
// A collar round a pipe, over the line where the pipe's surface closes: a
// disc of radius 33 and 10 high, cut by the pipe of radius 30. The two only
// touch, all round: nothing in common, the join one body of both volumes,
// neither changed by a cut with the other.

#include <cmath>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Surface.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/analysis/interference.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"

namespace {

namespace g = mitcad::geometry;

g::ShapePtr cylinder(const char* feature, double radius, double z, double height) {
  g::Frame frame;
  frame.origin = gp_Pnt(0.0, 0.0, z);
  return g::primitive({feature, frame, g::PrimitiveKind::Cylinder, radius, 0.0, height});
}

// Whether a face of `a` has the very surface object of a face of `b`.
bool share_a_surface(const g::Shape& a, const g::Shape& b) {
  TopLoc_Location location;
  for (int i = 0; i < a.face_count(); ++i) {
    const occ::handle<Geom_Surface> one = BRep_Tool::Surface(a.face(i), location);
    for (int j = 0; j < b.face_count(); ++j) {
      if (one == BRep_Tool::Surface(b.face(j), location)) {
        return true;
      }
    }
  }
  return false;
}

void test_a_copy_is_the_body_on_surfaces_of_its_own() {
  const g::ShapePtr pipe = cylinder("F1", 30.0, 0.0, 100.0);
  const g::ShapePtr own = g::own_surfaces(*pipe);
  CHECK(share_a_surface(*pipe, *pipe));
  CHECK(!share_a_surface(*own, *pipe));
  CHECK(own->face_count() == pipe->face_count());
  CHECK(own->edge_count() == pipe->edge_count());
  for (int i = 0; i < pipe->face_count() && i < own->face_count(); ++i) {
    CHECK(own->face_names(i) == pipe->face_names(i));
  }
  CHECK(std::abs(g::volume(*own) - g::volume(*pipe)) <= 1.0e-9 * g::volume(*pipe));
  CHECK(BRepCheck_Analyzer(own->occt()).IsValid());
}

// Whether a cut of `body` by `tool`, which only touches it, leaves it whole.
bool left_whole(const g::Shape& body, const g::Shape& tool) {
  const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {&body}, tool);
  if (cut.pieces.empty()) {
    return !cut.touched.at(0);
  }
  return cut.pieces.size() == 1 &&
         std::abs(g::volume(*cut.pieces.front().shape) - g::volume(body)) <= 1.0e-7 * g::volume(body);
}

void test_a_collar_fitted_to_a_pipe_only_touches_it() {
  const g::ShapePtr pipe = cylinder("F1", 30.0, 0.0, 100.0);
  const g::ShapePtr disc = cylinder("F2", 33.0, 45.0, 10.0);
  const g::BooleanResult fitted = g::boolean(g::BooleanOp::Cut, {disc.get()}, *g::own_surfaces(*pipe));
  CHECK(fitted.pieces.size() == 1);
  if (fitted.pieces.size() != 1) {
    return;
  }
  const g::Shape& collar = *fitted.pieces.front().shape;
  const double volume = g::volume(collar);
  const double expected = test::kPi * (33.0 * 33.0 - 30.0 * 30.0) * 10.0;
  CHECK(std::abs(volume - expected) <= 1.0e-7 * expected);
  CHECK(!share_a_surface(collar, *pipe));
  CHECK(mitcad::analysis::interferences({pipe->occt(), collar.occt()}).empty());
  const g::BooleanResult joined = g::boolean(g::BooleanOp::Join, {pipe.get()}, collar);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() == 1) {
    const g::Shape& both = *joined.pieces.front().shape;
    const double sum = g::volume(*pipe) + volume;
    CHECK(BRepCheck_Analyzer(both.occt()).IsValid());
    CHECK(std::abs(g::volume(both) - sum) <= 1.0e-7 * sum);
  }
  CHECK(left_whole(*pipe, collar));
  CHECK(left_whole(collar, *pipe));
}

} // namespace

MITCAD_BUNDLED_TEST(own_surfaces) {
  test_a_copy_is_the_body_on_surfaces_of_its_own();
  test_a_collar_fitted_to_a_pipe_only_touches_it();
  return test::failures == 0 ? 0 : 1;
}
