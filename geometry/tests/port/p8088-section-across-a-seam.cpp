// SPDX-License-Identifier: MIT
// Port patch 8088 (mitcad#8088): the section of two bent pipes that crosses a
// seam. A pipe follows half a circle, its seam along its inner side; a thinner
// one arrives there as a quarter circle, so that the seam runs through the
// middle of their section. Of the section only the lines on one side of the
// seam were found where the mesh from which the walks start had no point on
// the other: the unions were two solids or not closed, the cuts and the
// sections lacked a part.
//
// Each is compared with the same bodies whose seam lies on the outer side,
// away from the section: the same solid.
//
// - The reported sizes, the thin pipe near the end of the thick one, half off
//   it, and a little further in, where its whole section is on it: wrong
//   before.
// - Thicker pipes, at either end: wrong before.
// - The thin pipe at the very end and in the middle: right before too.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHalfTurn = 3.14159265358979323846;

struct Pipes {
  double thick_path; // the radius of the path's circle
  double thick;      // the pipe's own
  double thin_path;
  double thin;
  double at;    // the thin pipe's place on the thick one's path, an angle
  int    faces; // of the union
};

// A disc of radius r about `at`, square to `along`, turned about `axis`: a
// bent pipe whose seam starts in the direction `seam` from `at`.
TopoDS_Shape bent(const gp_Pnt& at, const gp_Dir& along, const gp_Dir& seam, double r, const gp_Ax1& axis,
                  double angle) {
  const gp_Circ     circle(gp_Ax2(at, along, seam), r);
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(circle).Edge();
  const TopoDS_Face disc = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  return BRepPrimAPI_MakeRevol(disc, axis, angle).Shape();
}

// The thick pipe, its seam on the inner side (-1) or the outer one (1).
TopoDS_Shape thick_pipe(const Pipes& pipes, double seam) {
  return bent(gp_Pnt(pipes.thick_path, 0.0, pipes.thin_path), gp_Dir(0.0, 1.0, 0.0), gp_Dir(seam, 0.0, 0.0),
              pipes.thick, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), kHalfTurn);
}

// The thin one, up and then straight out to the thick one's path.
TopoDS_Shape thin_pipe(const Pipes& pipes) {
  const TopoDS_Shape first =
    bent(gp_Pnt(pipes.thick_path - pipes.thin_path, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0), pipes.thin,
         gp_Ax1(gp_Pnt(pipes.thick_path, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0)), 0.5 * kHalfTurn);
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), pipes.at);
  return BRepBuilderAPI_Transform(first, turn, true).Shape();
}

double length_of(const TopoDS_Shape& edges) {
  GProp_GProps props;
  BRepGProp::LinearProperties(edges, props);
  return props.Mass();
}

void check_pipes(const Pipes& pipes) {
  const TopoDS_Shape through = thick_pipe(pipes, -1.0);
  const TopoDS_Shape away    = thick_pipe(pipes, 1.0);
  const TopoDS_Shape thin    = thin_pipe(pipes);

  const TopoDS_Shape joined  = BRepAlgoAPI_Fuse(through, thin).Shape();
  const double       more    = port::volume_of(joined) - port::volume_of(BRepAlgoAPI_Fuse(away, thin).Shape());
  const TopoDS_Shape cut     = BRepAlgoAPI_Cut(through, thin).Shape();
  const double       left    = port::volume_of(cut) - port::volume_of(BRepAlgoAPI_Cut(away, thin).Shape());
  const double       longer  = length_of(BRepAlgoAPI_Section(through, thin).Shape()) -
                        length_of(BRepAlgoAPI_Section(away, thin).Shape());
  std::printf("pipes %g and %g at %.4f: union %d solids, %d faces, volume off by %.1e; cut %d solids, off by %.1e; "
              "section off by %.1e\n",
              pipes.thick, pipes.thin, pipes.at, port::count_of(joined, TopAbs_SOLID),
              port::count_of(joined, TopAbs_FACE), more, port::count_of(cut, TopAbs_SOLID), left, longer);
  CHECK(port::valid(joined) && port::count_of(joined, TopAbs_SOLID) == 1);
  CHECK(port::count_of(joined, TopAbs_FACE) == pipes.faces);
  CHECK(std::abs(more) < 1e-6);
  CHECK(port::valid(cut) && port::count_of(cut, TopAbs_SOLID) == 1);
  CHECK(std::abs(left) < 1e-6);
  CHECK(std::abs(longer) < 1e-6);
}

void test_section_across_the_seam_near_the_end() {
  check_pipes({2.65, 0.075, 2.3, 0.05, kHalfTurn - 0.01, 6});
  check_pipes({2.65, 0.075, 2.3, 0.05, kHalfTurn - 0.03, 5});
}

void test_section_across_the_seam_of_thicker_pipes() {
  check_pipes({5.0, 0.2, 2.0, 0.1, kHalfTurn, 6});
  check_pipes({5.0, 0.2, 2.0, 0.1, 0.0, 6});
}

void test_section_across_the_seam_found_before() {
  check_pipes({2.65, 0.075, 2.3, 0.05, kHalfTurn, 6});
  check_pipes({2.65, 0.075, 2.3, 0.05, 0.5 * kHalfTurn, 5});
}

} // namespace

MITCAD_PORT_TEST("8088", test_section_across_the_seam_near_the_end);
MITCAD_PORT_TEST("8088", test_section_across_the_seam_of_thicker_pipes);
MITCAD_PORT_TEST("8088", test_section_across_the_seam_found_before);
