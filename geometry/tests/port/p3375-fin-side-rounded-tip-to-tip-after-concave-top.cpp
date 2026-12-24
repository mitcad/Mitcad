// SPDX-License-Identifier: MIT
// Port patch 3375: a contour runs on through a vertex where only its two
// edges meet, both between the same two faces (mitcad#3375). There is no
// third face there to end a stripe on: stopped at such a vertex, the corner
// fails ("Failed to find edge"). Without the patch the contour stops there
// where the two faces come tangent at the vertex and the edges turn by more
// than the angular tolerance (OCCT's own tangency test), or by more than it
// with StopChainsAtTurns.
//
// The body: a cylinder of radius 25 (z 18.432 to 47.361), its top edge
// rounded with 5, and a fin on its side, a cylinder of radius 5.18535 about
// an axis 20.353 from the nut's, 18 degrees off x, bulging 0.538 out, from
// z 21.432 to its top at 41.432 (a lens 0.538 wide). The top's inner
// (concave) edge is rounded with 2 as MitCad rounds it: the ball, wider than
// the top, rolls on the top's far edge and leaves an end face at each tip,
// which meets the fin's side along two edges at a vertex where only these
// two faces meet, tangent there (the edges turn by about 0.01 rad). The
// convex edge that rounding leaves along the fin's side, rounded with 1.25
// and 1.5 as MitCad rounds it: one contour of 5 edges from tip to tip, valid
// (in the OCCT lab, case 3375-fin-convex-after-concave: 0.05344 and
// 0.07224 mm3 taken away). Without the patch the contour holds 3 edges and
// the corner fails at the vertex near one tip. With 2 the last section's
// contacts lie on edges of no common face: the side's edge with the nut's
// cylinder and the end face's edge with the concave rounding. The second
// patch of 3375 (3375-chfi3d-blend-end-cut-by-the-face-beyond-its-contact-
// edge) ends the rounding there by the cylinder's cut and along that edge,
// the cylinder grown up to both: valid, 12 faces, 0.11556 mm3 taken away
// (in the lab before that patch: built, not valid). On this body (the
// cylinders placed, where the lab case moves them) the end face's wire at
// the second tip still crossed itself: near the vertex where the edges
// turn, the guide bends faster than the ball moves and the contact's curve
// looped 4 um across. The same patch computes such a stripe again with its
// guide eased there. (Not 1: on this body the end's corner on the nut's
// cylinder leaves that face's wire crossing itself, an unorientable face
// (the usual corner of one face at the end, which the patches do not
// change; valid on the lab case's body, 0.03673 mm3 taken away).)

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepTools.hxx>
#include <Bnd_Box.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

const double kFinRadius = 5.18535;
const double kFinAxis = 25.538 - kFinRadius;
const double kFinAngle = 18.0 * test::kPi / 180.0;
const double kTop = 41.432;

double length_of(const TopoDS_Edge& edge) {
  return GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge));
}

// The distance of p from the fin's axis.
double from_fin_axis(const gp_Pnt& p) {
  return std::hypot(p.X() - kFinAxis * std::cos(kFinAngle), p.Y() - kFinAxis * std::sin(kFinAngle));
}

// The nut with its rounded top edge and the fin on its side.
TopoDS_Shape nut_with_fin() {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 18.432), gp::DZ()), 25.0, 28.929);
  const std::vector<TopoDS_Edge> top_circle =
      port::edges_where(cylinder, [](const gp_Pnt& p) { return p.Z() > 47.0; });
  CHECK(top_circle.size() == 1);
  const TopoDS_Shape nut = port::rounded(cylinder, top_circle, 5.0);
  CHECK(port::valid(nut));
  const gp_Pnt foot(kFinAxis * std::cos(kFinAngle), kFinAxis * std::sin(kFinAngle), kTop - 20.0);
  // (Its seam inside the nut.)
  const gp_Dir inward(-std::cos(kFinAngle), -std::sin(kFinAngle), 0.0);
  const TopoDS_Shape fin = BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ(), inward), kFinRadius, 20.0);
  BRepAlgoAPI_Fuse fuse(nut, fin);
  CHECK(fuse.IsDone());
  if (!fuse.IsDone()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape(), true, true, false);
  unify.Build();
  return unify.Shape();
}

// Where a shape is not valid: each sub-shape's BRepCheck statuses (on
// itself and in the shapes it lies in) with the middle of its box.
void print_faults(const TopoDS_Shape& shape) {
  BRepCheck_Analyzer analyzer(shape);
  const TopAbs_ShapeEnum kinds[6] = {TopAbs_VERTEX, TopAbs_EDGE, TopAbs_WIRE, TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID};
  for (const TopAbs_ShapeEnum kind : kinds) {
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
    TopExp::MapShapes(shape, kind, all);
    for (int i = 1; i <= all.Extent(); ++i) {
      const occ::handle<BRepCheck_Result>& result = analyzer.Result(all(i));
      if (result.IsNull()) {
        continue;
      }
      Bnd_Box box;
      BRepBndLib::Add(all(i), box);
      double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
      if (!box.IsVoid()) {
        box.Get(x0, y0, z0, x1, y1, z1);
      }
      for (const BRepCheck_Status status : result->Status()) {
        if (status != BRepCheck_NoError) {
          std::printf("fault: kind %d #%d status %d at (%.4f %.4f %.4f)\n", static_cast<int>(kind), i,
                      static_cast<int>(status), 0.5 * (x0 + x1), 0.5 * (y0 + y1), 0.5 * (z0 + z1));
        }
      }
      for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
        for (const BRepCheck_Status status : result->StatusOnShape()) {
          if (status != BRepCheck_NoError) {
            std::printf("fault: kind %d #%d status %d in a %d at (%.4f %.4f %.4f)\n", static_cast<int>(kind), i,
                        static_cast<int>(status), static_cast<int>(result->ContextualShape().ShapeType()),
                        0.5 * (x0 + x1), 0.5 * (y0 + y1), 0.5 * (z0 + z1));
          }
        }
      }
    }
  }
}

// Writes a shape as BREP into the folder MITCAD_PORT_3375_DUMP names, if
// any (for the OCCT lab).
void dump(const TopoDS_Shape& shape, const char* name) {
  std::string folder;
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_PORT_3375_DUMP") == 0 && value != nullptr) {
    folder = value;
    std::free(value);
  }
#else
  if (const char* value = std::getenv("MITCAD_PORT_3375_DUMP")) {
    folder = value;
  }
#endif
  if (!folder.empty() && !shape.IsNull()) {
    const std::string path = folder + "/" + name;
    std::printf("written %s: %d\n", path.c_str(), BRepTools::Write(shape, path.c_str()) ? 1 : 0);
  }
}

struct Rounding {
  TopoDS_Shape shape;
  int contour_edges = 0;
};

// The edge rounded with radius r as MitCad rounds it: contours stopped at
// turns, the edge passed through, carried across notches.
Rounding rounded_as_mitcad(const TopoDS_Shape& body, const TopoDS_Edge& edge, double r) {
  BRepFilletAPI_MakeFillet maker(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  selected.Add(edge);
  maker.StopChainsAtTurns(selected);
  maker.Add(r, edge);
  maker.CarryChainsAcrossNotches();
  Rounding rounding;
  rounding.contour_edges = maker.NbContours() == 1 ? maker.NbEdges(1) : 0;
  rounding.shape = port::built(maker, "fillet");
  return rounding;
}

void test_fin_side_rounded_tip_to_tip_after_its_concave_top() {
  const TopoDS_Shape body = nut_with_fin();
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  // The fin top's inner edge: the arc of radius 25 at the top's height.
  const std::vector<TopoDS_Edge> inner = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - kTop) < 1e-6 && std::abs(std::hypot(p.X(), p.Y()) - 25.0) < 1e-6;
  });
  CHECK(inner.size() == 1);
  if (inner.size() != 1) {
    return;
  }
  const Rounding concave = rounded_as_mitcad(body, inner.front(), 2.0);
  CHECK(port::valid(concave.shape));
  if (concave.shape.IsNull()) {
    return;
  }
  // The edge the concave rounding leaves along the fin's side: the longest
  // edge on the side's cylinder at the top's height.
  TopoDS_Edge side_edge;
  double longest = 0.0;
  for (const TopoDS_Edge& edge : port::edges_where(concave.shape, [](const gp_Pnt& p) {
         return std::abs(p.Z() - kTop) < 1e-6 && std::abs(from_fin_axis(p) - kFinRadius) < 1e-6;
       })) {
    const double length = length_of(edge);
    if (length > longest) {
      longest = length;
      side_edge = edge;
    }
  }
  std::printf("side edge %.4f\n", longest);
  CHECK_NEAR_TOL(longest, 3.5891, 1e-3);
  if (side_edge.IsNull()) {
    return;
  }
  dump(concave.shape, "concave.brep");
  const double before = port::volume_of(concave.shape);
  const double taken[3] = {0.05344, 0.07224, 0.11556};
  const double radii[3] = {1.25, 1.5, 2.0};
  const char* const names[3] = {"convex_1.25.brep", "convex_1.5.brep", "convex_2.brep"};
  for (int i = 0; i < 3; ++i) {
    const Rounding convex = rounded_as_mitcad(concave.shape, side_edge, radii[i]);
    std::printf("radius %.2f: contour of %d edges\n", radii[i], convex.contour_edges);
    CHECK(convex.contour_edges == 5);
    CHECK(port::valid(convex.shape));
    if (convex.shape.IsNull()) {
      continue;
    }
    if (!port::valid(convex.shape)) {
      std::printf("radius %.2f: not valid\n", radii[i]);
      print_faults(convex.shape);
      dump(convex.shape, names[i]);
    }
    const double change = before - port::volume_of(convex.shape);
    std::printf("radius %.2f: %.5f taken away\n", radii[i], change);
    CHECK_NEAR_TOL(change, taken[i], 5e-4);
    if (i == 2) {
      // (Port patch 3375-chfi3d-blend-end-cut-by-the-face-beyond-its-
      // contact-edge: each end cut by the nut's cylinder and run along the
      // concave rounding's edge with the end face, the cylinder grown up to
      // both; 12 faces, as at 1.25 and 1.5, the end's edges a few
      // micrometres off the faces they join.)
      const int faces = port::count_of(convex.shape, TopAbs_FACE);
      const double tolerance = port::max_tolerance(convex.shape);
      std::printf("radius 2: %d faces, tolerance %.6f\n", faces, tolerance);
      CHECK(faces == 12);
      CHECK(tolerance < 0.01);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("3375", test_fin_side_rounded_tip_to_tip_after_its_concave_top);
