// SPDX-License-Identifier: MIT
// Port patch 6423, its third part: the face merge (ShapeUpgrade_UnifySameDomain)
// joins two pieces of one torus whatever the error of their 2D curves. It
// compared the faces' normals at the middle of the edge between them within
// 1e-12 rad, each taken where that face's own 2D curve puts the point. The
// curves lie off the edge by up to its tolerance, so the pieces of a rounding,
// on equal tori of their own, were joined or left apart by chance: one face
// more on a ring's rim rounded over eight slot mouths, once the curves had other
// last digits (f3d.slow_designs in the bundle check). Every other surface keeps
// the limit: joined the same way, the bottoms of the crossing grooves of a knurl
// gave a wrong body (cli.circular_pattern_crossing_coils in the bundle check).

#include <cstdio>

#include <BRep_Builder.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTolerance = 1e-6;

using Surface = occ::handle<Geom_Surface>;

Surface torus(double tube) { return new Geom_ToroidalSurface(gp_Ax3(), 20.0, tube); }
Surface cylinder() { return new Geom_CylindricalSurface(gp_Ax3(), 25.0); }

TopoDS_Edge edge_between(const occ::handle<Geom_Curve>& curve, const TopoDS_Vertex& start, const TopoDS_Vertex& end,
                         double first, double last) {
  BRep_Builder builder;
  TopoDS_Edge  edge;
  builder.MakeEdge(edge, curve, kTolerance);
  builder.Add(edge, start.Oriented(TopAbs_FORWARD));
  builder.Add(edge, end.Oriented(TopAbs_REVERSED));
  builder.Range(edge, first, last);
  return edge;
}

// Two pieces of a surface of revolution about Z, from 0 to 1 along it, one from
// 0.5 to 1.5 rad round it and one on to 2.5, the edge between them shared. The
// second lies on a surface of its own, its 2D curve of that edge `off` rad
// beside it; with `folded` it faces the other way.
TopoDS_Shell two_pieces(const Surface& first, const Surface& second, double off, bool folded) {
  constexpr double      kAt[3]      = {0.5, 1.5, 2.5};
  const Surface         surfaces[2] = {first, second};
  const TopLoc_Location here;
  BRep_Builder          builder;
  TopoDS_Vertex         vertices[2][3];
  TopoDS_Edge           across[3];
  TopoDS_Edge           round[2][2];
  for (int j = 0; j < 2; ++j) {
    for (int i = 0; i < 3; ++i) {
      builder.MakeVertex(vertices[j][i], first->Value(kAt[i], j), kTolerance);
    }
  }
  for (int i = 0; i < 3; ++i) {
    across[i] = edge_between(first->UIso(kAt[i]), vertices[0][i], vertices[1][i], 0.0, 1.0);
  }
  for (int j = 0; j < 2; ++j) {
    for (int k = 0; k < 2; ++k) {
      round[j][k] = edge_between(first->VIso(j), vertices[j][k], vertices[j][k + 1], kAt[k], kAt[k + 1]);
    }
  }
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  for (int k = 0; k < 2; ++k) {
    const double left = kAt[k] + (k == 1 ? off : 0.0);
    builder.UpdateEdge(across[k], new Geom2d_Line(gp_Pnt2d(left, 0.0), gp_Dir2d(0.0, 1.0)), surfaces[k], here,
                       kTolerance);
    builder.UpdateEdge(across[k + 1], new Geom2d_Line(gp_Pnt2d(kAt[k + 1], 0.0), gp_Dir2d(0.0, 1.0)), surfaces[k],
                       here, kTolerance);
    for (int j = 0; j < 2; ++j) {
      builder.UpdateEdge(round[j][k], new Geom2d_Line(gp_Pnt2d(0.0, j), gp_Dir2d(1.0, 0.0)), surfaces[k], here,
                         kTolerance);
    }
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    builder.Add(wire, round[0][k]);
    builder.Add(wire, across[k + 1]);
    builder.Add(wire, round[1][k].Reversed());
    builder.Add(wire, across[k].Reversed());
    wire.Closed(true);
    TopoDS_Face face;
    builder.MakeFace(face, surfaces[k], here, 1e-7);
    builder.Add(face, wire);
    builder.Add(shell, folded && k == 1 ? face.Reversed() : face);
  }
  return shell;
}

int faces_merged(const TopoDS_Shell& shell) {
  CHECK(port::valid(shell));
  ShapeUpgrade_UnifySameDomain unify(shell, true, true, true);
  unify.SetAngularTolerance(1e-12);
  unify.Build();
  CHECK(port::valid(unify.Shape()));
  return port::count_of(unify.Shape(), TopAbs_FACE);
}

// Two pieces of a torus of radii 20 and 5, the 2D curve exact, and off by 2e-8
// rad, half the edge's tolerance in space.
void test_pieces_of_one_torus_joined() {
  for (const double off : {0.0, 2e-8, -2e-8}) {
    const int faces = faces_merged(two_pieces(torus(5.0), torus(5.0), off, false));
    std::printf("two pieces of a torus, a 2D curve %g rad off: %d faces\n", off, faces);
    CHECK(faces == 1);
  }
}

// Faces that fold back on each other, and faces on two tori, stay two.
void test_folded_and_other_tori_stay_apart() {
  for (const double off : {0.0, 2e-8}) {
    const int folded = faces_merged(two_pieces(torus(5.0), torus(5.0), off, true));
    const int other  = faces_merged(two_pieces(torus(5.0), torus(5.0 + 5e-7), off, false));
    std::printf("2D curve %g rad off: %d faces folded back, %d on tubes 5e-7 mm apart\n", off, folded, other);
    CHECK(folded == 2);
    CHECK(other == 2);
  }
}

// Two pieces of a cylinder of radius 25: joined where the 2D curve is exact,
// left apart where it is off, as OCCT has it.
void test_pieces_of_a_cylinder_keep_the_limit() {
  const int exact = faces_merged(two_pieces(cylinder(), cylinder(), 0.0, false));
  const int off   = faces_merged(two_pieces(cylinder(), cylinder(), 2e-8, false));
  std::printf("two pieces of a cylinder: %d faces, %d with a 2D curve 2e-8 rad off\n", exact, off);
  CHECK(exact == 1);
  CHECK(off == 2);
}

} // namespace

MITCAD_PORT_TEST("6423", test_pieces_of_one_torus_joined);
MITCAD_PORT_TEST("6423", test_folded_and_other_tori_stay_apart);
MITCAD_PORT_TEST("6423", test_pieces_of_a_cylinder_keep_the_limit);
