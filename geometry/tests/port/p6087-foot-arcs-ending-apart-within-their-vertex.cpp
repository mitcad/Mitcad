// SPDX-License-Identifier: MIT
// Port patch 6087 (mitcad#6087): the face merge goes on from one edge to the
// next also where their ends lie apart in the surface's parameters by no
// more than the tolerance of the vertex they meet at.
//
// A chamfer's face on a cone came in two pieces, their foot arcs ending
// 3.6e-4 mm apart at a vertex of tolerance 3.8e-4 mm. The merge took the
// next edge of the merged face's outline only where it starts within a tenth
// of the shortest edge's length in the parameters, and the outline has an
// edge of 1.4e-4 mm, so the two stayed apart where a file has one face. The
// test rebuilds that with two faces of one cylinder, and of one cone, that
// meet along a line up the surface: the one's foot arc ends 1.16e-5 rad
// before the other's starts, the vertex in the middle between them.
// Expected: one valid face with a vertex tolerance just wider than half the
// gap, two faces with one just smaller.
//
// Pieces merged that way leave their neighbour's border as a chain of arcs,
// which the merge of the edges joins (mitcad#6264): on a rounded wedge whose
// strips and two bottom roundings are removed, a corner's sphere and the
// rim's rounding met along two arcs of one circle that end 0.005 mm beside
// the sphere's pole, at a vertex 0.002 mm off that circle and of tolerance
// 0.05 mm. The joined arc was drawn through the vertex's point, tilted off
// the two, and started 0.63 rad round the pole from where they do: the
// sphere's face was not closed. The last test rebuilds that with a
// cylinder in the rounding's place. Expected: a joined arc on the circle of
// the two, both faces valid.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRep_Builder.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kQuarterPi = 0.78539816339744831;
constexpr double kRadius = 31.0;
constexpr double kGap = 1.16e-5;  // between the foot arcs' ends, in radians
constexpr double kShort = 4.5e-6; // the short edge of the outline, in radians
constexpr double kMeet = 0.15;    // where the two faces meet
constexpr double kEnd = 0.5;      // the far end of the second face
constexpr double kHeight = 3.5;   // along the surface's v

// Half the gap between the foot arcs' ends, in mm: what each end needs of
// the vertex's tolerance.
constexpr double kHalfGap = 0.5 * kGap * kRadius;

std::vector<occ::handle<Geom_Surface>> surfaces() {
  std::vector<occ::handle<Geom_Surface>> both;
  both.push_back(new Geom_CylindricalSurface(gp_Ax3(), kRadius));
  both.push_back(new Geom_ConicalSurface(gp_Ax3(), kQuarterPi, kRadius));
  return both;
}

TopoDS_Vertex vertex_at(const occ::handle<Geom_Surface>& surface, double u, double v,
                        double tolerance = 1.0e-7) {
  BRep_Builder builder;
  TopoDS_Vertex vertex;
  builder.MakeVertex(vertex, surface->Value(u, v), tolerance);
  return vertex;
}

// The edge along one of the surface's lines of constant u or v, towards the
// greater parameter.
TopoDS_Edge edge_along(const occ::handle<Geom_Surface>& surface, const TopoDS_Vertex& from,
                       const gp_Pnt2d& start, const TopoDS_Vertex& to, const gp_Pnt2d& end) {
  BRep_Builder builder;
  TopoDS_Edge edge;
  builder.MakeEdge(edge);
  const bool along_u = start.Y() == end.Y();
  const occ::handle<Geom_Curve> curve = along_u ? surface->VIso(start.Y()) : surface->UIso(start.X());
  const occ::handle<Geom2d_Line> line =
      along_u ? new Geom2d_Line(gp_Pnt2d(0.0, start.Y()), gp_Dir2d(1.0, 0.0))
              : new Geom2d_Line(gp_Pnt2d(start.X(), 0.0), gp_Dir2d(0.0, 1.0));
  builder.UpdateEdge(edge, curve, 1.0e-7);
  builder.UpdateEdge(edge, line, surface, TopLoc_Location(), 1.0e-7);
  if (along_u) {
    builder.Range(edge, start.X(), end.X());
  } else {
    builder.Range(edge, start.Y(), end.Y());
  }
  builder.Add(edge, from.Oriented(TopAbs_FORWARD));
  builder.Add(edge, to.Oriented(TopAbs_REVERSED));
  return edge;
}

TopoDS_Face face_of(const occ::handle<Geom_Surface>& surface,
                    const std::vector<TopoDS_Shape>& edges) {
  BRep_Builder builder;
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  for (const TopoDS_Shape& edge : edges) {
    builder.Add(wire, edge);
  }
  wire.Closed(true);
  TopoDS_Face face;
  builder.MakeFace(face, surface, 1.0e-7);
  builder.Add(face, wire);
  return face;
}

// The two faces, meeting at u = kMeet, in one shell; `tolerance` is that of
// the vertex between their foot arcs.
TopoDS_Shell two_pieces(const occ::handle<Geom_Surface>& surface, double tolerance) {
  const TopoDS_Vertex a = vertex_at(surface, 0.0, 0.0);
  const TopoDS_Vertex a_top = vertex_at(surface, 0.0, kHeight);
  const TopoDS_Vertex meet = vertex_at(surface, kMeet - 0.5 * kGap, 0.0, tolerance);
  const TopoDS_Vertex meet_top = vertex_at(surface, kMeet, kHeight);
  const TopoDS_Vertex s0 = vertex_at(surface, 0.3, 0.0);
  const TopoDS_Vertex s1 = vertex_at(surface, 0.3 + kShort, 0.0);
  const TopoDS_Vertex b = vertex_at(surface, kEnd, 0.0);
  const TopoDS_Vertex b_top = vertex_at(surface, kEnd, kHeight);
  const TopoDS_Edge between = edge_along(surface, meet, gp_Pnt2d(kMeet, 0.0), meet_top,
                                         gp_Pnt2d(kMeet, kHeight));
  std::vector<TopoDS_Shape> left;
  left.push_back(edge_along(surface, a, gp_Pnt2d(0.0, 0.0), meet, gp_Pnt2d(kMeet - kGap, 0.0)));
  left.push_back(between);
  left.push_back(edge_along(surface, a_top, gp_Pnt2d(0.0, kHeight), meet_top,
                            gp_Pnt2d(kMeet, kHeight))
                     .Reversed());
  left.push_back(
      edge_along(surface, a, gp_Pnt2d(0.0, 0.0), a_top, gp_Pnt2d(0.0, kHeight)).Reversed());
  std::vector<TopoDS_Shape> right;
  right.push_back(edge_along(surface, meet, gp_Pnt2d(kMeet, 0.0), s0, gp_Pnt2d(0.3, 0.0)));
  right.push_back(edge_along(surface, s0, gp_Pnt2d(0.3, 0.0), s1, gp_Pnt2d(0.3 + kShort, 0.0)));
  right.push_back(edge_along(surface, s1, gp_Pnt2d(0.3 + kShort, 0.0), b, gp_Pnt2d(kEnd, 0.0)));
  right.push_back(edge_along(surface, b, gp_Pnt2d(kEnd, 0.0), b_top, gp_Pnt2d(kEnd, kHeight)));
  right.push_back(edge_along(surface, meet_top, gp_Pnt2d(kMeet, kHeight), b_top,
                             gp_Pnt2d(kEnd, kHeight))
                      .Reversed());
  right.push_back(between.Reversed());
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  builder.Add(shell, face_of(surface, left));
  builder.Add(shell, face_of(surface, right));
  return shell;
}

TopoDS_Shape merged(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  unify.SetLinearTolerance(1.0e-6);
  unify.SetAngularTolerance(1.0e-9);
  unify.SetSafeInputMode(true);
  unify.AllowInternalEdges(false);
  unify.Build();
  return unify.Shape();
}

int faces_of(const TopoDS_Shape& shape) { return port::count_of(shape, TopAbs_FACE); }

// Before the patch: two faces on both surfaces.
void test_foot_arcs_within_the_vertex_are_one_face() {
  for (const occ::handle<Geom_Surface>& surface : surfaces()) {
    const TopoDS_Shell pieces = two_pieces(surface, 1.05 * kHalfGap);
    CHECK(faces_of(pieces) == 2);
    const TopoDS_Shape one = merged(pieces);
    std::fprintf(stderr, "within the vertex: %d faces, area %.6f of %.6f\n", faces_of(one),
                 port::area_of(one), port::area_of(pieces));
    CHECK(faces_of(one) == 1);
    CHECK(port::valid(one));
    CHECK(std::abs(port::area_of(one) - port::area_of(pieces)) < 1.0e-3);
  }
}

// The gap is wider than the vertex: not one outline, with the patch or
// without it.
void test_foot_arcs_past_the_vertex_stay_two_faces() {
  for (const occ::handle<Geom_Surface>& surface : surfaces()) {
    const TopoDS_Shape two = merged(two_pieces(surface, 0.95 * kHalfGap));
    std::fprintf(stderr, "past the vertex: %d faces\n", faces_of(two));
    CHECK(faces_of(two) == 2);
  }
}

// A corner's sphere and the rounding beside it, as the removal left them on
// the wedge (mm and radians).
constexpr double kPi = 3.14159265358979323846;
constexpr double kBall = 10.0;            // the radius of both
constexpr double kSideU = 0.5;            // the sphere's far side, its u
constexpr double kBorderU = 2.161831105;  // the border with the cylinder, its u
constexpr double kFoot = -1.570296202;    // the arcs' ends beside the pole, their v
constexpr double kStrip = -0.000500125;   // where the border's two arcs meet
constexpr double kVertexU = 1.531872876;  // the vertex beside the pole
constexpr double kVertexV = -1.570467328;
constexpr double kVertexTolerance = 0.0514;
constexpr double kReach = 20.0;           // the cylinder's length
constexpr double kFarGap = 1.285e-4;      // between the ends of two edges at its far foot
constexpr double kFarTolerance = 2.0e-3;  // of the vertex there (half the gap is 6.4e-4 mm)

// The circle the sphere and the cylinder touch along; its parameter is the
// sphere's v.
gp_Circ border_circle() {
  const gp_Dir out(std::cos(kBorderU), std::sin(kBorderU), 0.0);
  return gp_Circ(gp_Ax2(gp_Pnt(), out.Crossed(gp_Dir(0.0, 0.0, 1.0)), out), kBall);
}

// The sphere's face and the cylinder's two pieces in one shell. The
// pieces' far foot has its two edges' ends kFarGap apart, so that they are
// merged only as far as the vertex there reaches.
TopoDS_Shell sphere_beside_two_pieces(bool sphere_first) {
  const occ::handle<Geom_Surface> sphere = new Geom_SphericalSurface(gp_Ax3(), kBall);
  // u is the circle's parameter and half a turn, away from the seam; the
  // sphere's side is v > 0.
  const gp_Ax2 at = border_circle().Position();
  const occ::handle<Geom_Surface> cylinder = new Geom_CylindricalSurface(
      gp_Ax3(gp_Pnt(), at.Direction(), at.XDirection().Reversed()), kBall);
  const double foot = kPi + kFoot;
  const double strip = kPi + kStrip;

  const TopoDS_Vertex pole = vertex_at(sphere, kVertexU, kVertexV, kVertexTolerance);
  const TopoDS_Vertex middle = vertex_at(sphere, kBorderU, kStrip);
  const TopoDS_Vertex top = vertex_at(sphere, kBorderU, 0.0);
  const TopoDS_Vertex side = vertex_at(sphere, kSideU, 0.0);
  const TopoDS_Vertex far_foot = vertex_at(cylinder, foot + 0.5 * kFarGap, -kReach, kFarTolerance);
  const TopoDS_Vertex far_middle = vertex_at(cylinder, strip, -kReach);
  const TopoDS_Vertex far_top = vertex_at(cylinder, kPi, -kReach);

  BRep_Builder builder;
  const TopoDS_Edge lower = edge_along(sphere, pole, gp_Pnt2d(kBorderU, kFoot), middle,
                                       gp_Pnt2d(kBorderU, kStrip));
  const TopoDS_Edge upper = edge_along(sphere, middle, gp_Pnt2d(kBorderU, kStrip), top,
                                       gp_Pnt2d(kBorderU, 0.0));
  for (const TopoDS_Edge& arc : {lower, upper}) {
    builder.UpdateEdge(arc, new Geom2d_Line(gp_Pnt2d(kPi, 0.0), gp_Dir2d(1.0, 0.0)), cylinder,
                       TopLoc_Location(), 1.0e-7);
  }
  TopoDS_Edge point; // the pole's degenerated edge
  builder.MakeEdge(point);
  builder.UpdateEdge(point, new Geom2d_Line(gp_Pnt2d(0.0, -0.5 * kPi), gp_Dir2d(1.0, 0.0)), sphere,
                     TopLoc_Location(), 1.0e-7);
  builder.Range(point, kSideU, kBorderU);
  builder.Degenerated(point, true);
  builder.Add(point, pole.Oriented(TopAbs_FORWARD));
  builder.Add(point, pole.Oriented(TopAbs_REVERSED));

  std::vector<TopoDS_Shape> ball;
  ball.push_back(point);
  ball.push_back(lower);
  ball.push_back(upper);
  ball.push_back(edge_along(sphere, side, gp_Pnt2d(kSideU, 0.0), top, gp_Pnt2d(kBorderU, 0.0))
                     .Reversed());
  ball.push_back(edge_along(sphere, pole, gp_Pnt2d(kSideU, kFoot), side, gp_Pnt2d(kSideU, 0.0))
                     .Reversed());

  const TopoDS_Edge between = edge_along(cylinder, far_middle, gp_Pnt2d(strip, -kReach), middle,
                                         gp_Pnt2d(strip, 0.0));
  std::vector<TopoDS_Shape> below;
  below.push_back(edge_along(cylinder, far_foot, gp_Pnt2d(foot + kFarGap, -kReach), far_middle,
                             gp_Pnt2d(strip, -kReach)));
  below.push_back(between);
  below.push_back(lower.Reversed());
  below.push_back(edge_along(cylinder, far_foot, gp_Pnt2d(foot, -kReach), pole, gp_Pnt2d(foot, 0.0))
                      .Reversed());
  std::vector<TopoDS_Shape> above;
  above.push_back(edge_along(cylinder, far_middle, gp_Pnt2d(strip, -kReach), far_top,
                             gp_Pnt2d(kPi, -kReach)));
  above.push_back(edge_along(cylinder, far_top, gp_Pnt2d(kPi, -kReach), top, gp_Pnt2d(kPi, 0.0)));
  above.push_back(upper.Reversed());
  above.push_back(between.Reversed());

  TopoDS_Shell shell;
  builder.MakeShell(shell);
  const TopoDS_Face ball_face = face_of(sphere, ball);
  if (sphere_first) {
    builder.Add(shell, ball_face);
  }
  builder.Add(shell, face_of(cylinder, below));
  builder.Add(shell, face_of(cylinder, above));
  if (!sphere_first) {
    builder.Add(shell, ball_face);
  }
  return shell;
}

// The two arcs of the border join to one on their own circle, whichever
// face the chain is taken from. Before mitcad#6264 the joined arc lay
// 1.9e-3 mm off the circle with the sphere first, and the area changed;
// without the patch the cylinder stays two pieces.
void test_border_arcs_ending_beside_their_vertex_join_on_their_circle() {
  for (const bool sphere_first : {true, false}) {
    const TopoDS_Shell pieces = sphere_beside_two_pieces(sphere_first);
    CHECK(faces_of(pieces) == 3);
    CHECK(port::valid(pieces));
    const TopoDS_Shape joined = merged(pieces);
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>
        faces_at;
    TopExp::MapShapesAndAncestors(joined, TopAbs_EDGE, TopAbs_FACE, faces_at);
    int borders = 0;
    double off = 0.0;
    const gp_Circ circle = border_circle();
    for (int i = 1; i <= faces_at.Extent(); ++i) {
      if (faces_at(i).Extent() != 2) {
        continue;
      }
      ++borders;
      const BRepAdaptor_Curve arc(TopoDS::Edge(faces_at.FindKey(i)));
      for (int k = 0; k <= 8; ++k) {
        const double t = arc.FirstParameter() + (arc.LastParameter() - arc.FirstParameter()) * k / 8.0;
        off = std::max(off, circle.Distance(arc.Value(t)));
      }
    }
    std::fprintf(stderr, "the sphere %s: %d faces, %s, %d border edges at most %.3g mm off their circle\n",
                 sphere_first ? "first" : "last", faces_of(joined),
                 port::valid(joined) ? "valid" : "not valid", borders, off);
    CHECK(faces_of(joined) == 2);
    CHECK(port::valid(joined));
    CHECK(borders == 1);
    CHECK(off < 1.0e-6);
    CHECK(std::abs(port::area_of(joined) - port::area_of(pieces)) < 1.0e-2);
  }
}

} // namespace

MITCAD_PORT_TEST("6087", test_foot_arcs_within_the_vertex_are_one_face);
MITCAD_PORT_TEST("6087", test_foot_arcs_past_the_vertex_stay_two_faces);
MITCAD_PORT_TEST("6087", test_border_arcs_ending_beside_their_vertex_join_on_their_circle);
