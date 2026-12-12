// SPDX-License-Identifier: MIT
// Port patch 2457 (mitcad#2457, GitHub mitcad/Mitcad#678; this test
// mitcad#3044): the offset's enlarged face of a spindle torus stops at the
// torus' apexes, and an offset whose unwinding keeps no shell is not done.
//
// At the port's tip the reported body's offset (the cli test
// cli.offset_face_shell_roundings_reported) closes without this patch too:
// the later patch 2631 keeps the intersection piece nearest to the edge, so
// the second meeting round the apex no longer matters there. These tests
// take the patch's two changes one by one, each of which only this patch
// makes.
//
// 1. The offset intersects enlarged copies of the offset faces
//    (BRepOffset_Tool::EnLargeFace, called by BRepOffset_Inter3d with the
//    defaults used here). A face on a periodic surface is enlarged by a
//    tenth of the rest of the period on each side. A spindle torus (its
//    major radius R smaller than its minor radius r) meets itself at two
//    apexes on its axis, where R + r cos(v) = 0; past an apex its surface
//    runs on into the torus' other part. Without the patch the enlarged face
//    of the reported body's spindle torus (R 0.6, r 1.4, the quarter v from
//    3pi/2 to 2pi) ran 0.028 rad past the apex at
//    v = 2pi - acos(-R / r) = 4.26948, to 4.24115. With it the enlarged face
//    stops at the apex, as a cone's stops at its apex, and the iso there is
//    a degenerated edge. Expected:
//    - the outer quarter: v from the apex 4.26948 (not 4.24115) to
//      2pi + 0.15 pi = 6.75442, a valid face with one degenerated edge (none
//      without the patch);
//    - a band of the inner part, v from 2.2 to 3.0: v from the apex at
//      acos(-R / r) = 2.01371 (not 1.65168) to 3.54832, one degenerated
//      edge;
//    - the outer quarter on the torus' offset surface by 0.2 (minor radius
//      1.6): v from its apex 2pi - acos(-0.6 / 1.6) = 4.32800 (not 4.24115);
//    - the boundary: a ring torus (R 2, r 1, no apexes) enlarged as before,
//      v from 1.35 pi = 4.24115.
// 2. Where the unwinding of the offset's shells (SelectShells) keeps no
//    shell, MakeOffsetShape reported success with a null shape; it is now
//    not done, with BRepOffset_UnknownError. Expected not done with that
//    error (done with a null shape without the patch):
//    - a plate 10 x 10 x 1, its top moved 2 mm down (past its bottom), every
//      other face at 0 (Skin, the intersection join);
//    - OCCT's own offset case shape_type_i/B8 (a torus of radii 10 and 10
//      over v from 0 to 45 degrees offset 1 mm outward, complete
//      intersection) was the second such case. Since port patch 4307 (later
//      in the chain, mitcad#4307) the offset of a face on such a torus (its
//      minor radius not below its major one) is the torus of the offset
//      minor radius rather than a general offset surface, and this offset
//      keeps its shell and builds: it is to be done, a valid solid of the
//      exact volume (mitcad#4387), the region between z = -1 and
//      1 + 10 sin(45 degrees) inside the torus of minor radius 11, by
//      Pappus 11 463.134 (11 463.10 in the OCCT lab's DRAW check). Never
//      done with a null shape; the plate stays the case of the unwinding
//      keeping no shell.

#include <cmath>
#include <cstdio>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepOffset_Error.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepOffset_Tool.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRepTools.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax3.hxx>

#include "port_test.hpp"

namespace {

struct Enlarged {
  bool done = false;
  TopoDS_Face face;
  double v_first = 0.0;
  double v_last = 0.0;
};

// The face of `surface` over u from 0 to pi/2 and v from v1 to v2,
// enlarged as the offset enlarges it.
Enlarged enlarged(const occ::handle<Geom_Surface>& surface, double v1, double v2, const char* what) {
  Enlarged result;
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(surface, 0.0, 0.5 * test::kPi, v1, v2, 1e-7).Face();
  // EnLargeFace returns whether it changed the surface's geometry (never for
  // a torus, whose enlargement stays on the same surface), not whether it
  // made the face: the face it gives back is the result.
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_Tool::EnLargeFace(face, result.face, true, true);
    result.done = !result.face.IsNull();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: EnLargeFace raised '%s'\n", what, failure.what());
    result.done = false;
  }
  if (!result.done) {
    std::fprintf(stderr, "%s: EnLargeFace gave no face\n", what);
    result.done = false;
    return result;
  }
  double u_first = 0.0;
  double u_last = 0.0;
  BRepTools::UVBounds(result.face, u_first, u_last, result.v_first, result.v_last);
  return result;
}

void check_v(const Enlarged& e, double v_first, double v_last, const char* what) {
  CHECK(e.done);
  if (!e.done) {
    return;
  }
  if (std::abs(e.v_first - v_first) > 1e-6 || std::abs(e.v_last - v_last) > 1e-6) {
    std::fprintf(stderr, "%s: enlarged over v from %.5f to %.5f, expected %.5f to %.5f\n", what, e.v_first, e.v_last,
                 v_first, v_last);
  }
  CHECK(std::abs(e.v_first - v_first) <= 1e-6);
  CHECK(std::abs(e.v_last - v_last) <= 1e-6);
}

int degenerated_edges(const TopoDS_Shape& face) {
  int count = 0;
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    if (BRep_Tool::Degenerated(TopoDS::Edge(edges.Current()))) {
      ++count;
    }
  }
  return count;
}

// The spindle torus of the reported body: major radius 0.6, minor 1.4.
occ::handle<Geom_ToroidalSurface> spindle() { return new Geom_ToroidalSurface(gp_Ax3(), 0.6, 1.4); }

void test_spindle_torus_outer_quarter_stops_at_the_apex() {
  const double apex = 2.0 * test::kPi - std::acos(-0.6 / 1.4);
  const Enlarged e = enlarged(spindle(), 1.5 * test::kPi, 2.0 * test::kPi, "the outer quarter");
  check_v(e, apex, 2.15 * test::kPi, "the outer quarter");
  if (e.done) {
    CHECK(port::valid(e.face));
    CHECK(degenerated_edges(e.face) == 1);
  }
}

void test_spindle_torus_inner_band_stops_at_the_apex() {
  const double apex = std::acos(-0.6 / 1.4);
  const Enlarged e = enlarged(spindle(), 2.2, 3.0, "the inner band");
  check_v(e, apex, 3.0 + 0.1 * (2.0 * test::kPi - 0.8), "the inner band");
  if (e.done) {
    CHECK(port::valid(e.face));
    CHECK(degenerated_edges(e.face) == 1);
  }
}

void test_offset_spindle_torus_stops_at_its_own_apex() {
  const occ::handle<Geom_Surface> offset = new Geom_OffsetSurface(spindle(), 0.2);
  const double apex = 2.0 * test::kPi - std::acos(-0.6 / 1.6);
  const Enlarged e = enlarged(offset, 1.5 * test::kPi, 2.0 * test::kPi, "the offset quarter");
  check_v(e, apex, 2.15 * test::kPi, "the offset quarter");
}

void test_ring_torus_enlarged_as_before() {
  const occ::handle<Geom_Surface> ring = new Geom_ToroidalSurface(gp_Ax3(), 2.0, 1.0);
  const Enlarged e = enlarged(ring, 1.5 * test::kPi, 2.0 * test::kPi, "the ring torus");
  check_v(e, 1.35 * test::kPi, 2.15 * test::kPi, "the ring torus");
  if (e.done) {
    CHECK(degenerated_edges(e.face) == 0);
  }
}

// Runs the offset; expects it not done with BRepOffset_UnknownError.
void check_not_done(BRepOffset_MakeOffset& maker, const char* what) {
  try {
    OCC_CATCH_SIGNALS
    maker.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", what, failure.what());
    CHECK(false);
    return;
  }
  if (maker.IsDone()) {
    std::fprintf(stderr, "%s: the offset done, its shape %s\n", what, maker.Shape().IsNull() ? "null" : "not null");
  } else if (maker.Error() != BRepOffset_UnknownError) {
    std::fprintf(stderr, "%s: the offset not done: error %d\n", what, static_cast<int>(maker.Error()));
  }
  CHECK(!maker.IsDone());
  CHECK(maker.Error() == BRepOffset_UnknownError);
}

void test_plate_top_moved_past_its_bottom_not_done() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(10, 10, 1).Shape();
  TopoDS_Face top;
  for (TopExp_Explorer faces(plate, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face& face = TopoDS::Face(faces.Current());
    double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
    BRepTools::UVBounds(face, u1, u2, v1, v2);
    const gp_Pnt middle = BRep_Tool::Surface(face)->Value(0.5 * (u1 + u2), 0.5 * (v1 + v2));
    if (std::abs(middle.Z() - 1.0) < 1e-9) {
      top = face;
    }
  }
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  BRepOffset_MakeOffset maker;
  maker.Initialize(plate, 0.0, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
  maker.SetOffsetOnFace(top, -2.0);
  check_not_done(maker, "the plate");
}

// The torus band's offset on a general offset surface kept no shell (not
// done). On the exact torus of the offset minor radius (patch 4307, later in
// the chain, mitcad#4307) it keeps its shell: done, a valid solid of the
// exact volume. Done with a null shape, as without this patch, is wrong.
void test_torus_band_offset_done_since_4307() {
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(10.0, 10.0, 0.0, 0.25 * test::kPi).Shape();
  BRepOffset_MakeOffset maker;
  maker.Initialize(torus, 1.0, 1e-7, BRepOffset_Skin, true, false, GeomAbs_Intersection, false, false);
  try {
    OCC_CATCH_SIGNALS
    maker.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the torus band: the offset raised '%s'\n", failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::fprintf(stderr, "the torus band: the offset not done: error %d\n", static_cast<int>(maker.Error()));
    return;
  }
  const TopoDS_Shape& result = maker.Shape();
  if (result.IsNull()) {
    std::fprintf(stderr, "the torus band: the offset done, its shape null\n");
    CHECK(false);
    return;
  }
  // Pappus: pi times the integral of (10 + sqrt(121 - z^2))^2 over z from -1
  // to 1 + 10 sin(45 degrees).
  const double expected = 11463.134;
  const double volume = std::abs(port::volume_of(result));
  if (std::abs(volume - expected) > 1e-4 * expected) {
    std::fprintf(stderr, "the torus band: the offset done, volume %.3f, expected %.3f\n", volume, expected);
  }
  CHECK(port::valid(result));
  CHECK(std::abs(volume - expected) <= 1e-4 * expected);
}

} // namespace

MITCAD_PORT_TEST("2457", test_spindle_torus_outer_quarter_stops_at_the_apex);
MITCAD_PORT_TEST("2457", test_spindle_torus_inner_band_stops_at_the_apex);
MITCAD_PORT_TEST("2457", test_offset_spindle_torus_stops_at_its_own_apex);
MITCAD_PORT_TEST("2457", test_ring_torus_enlarged_as_before);
MITCAD_PORT_TEST("2457", test_plate_top_moved_past_its_bottom_not_done);
MITCAD_PORT_TEST("2457", test_torus_band_offset_done_since_4307);
