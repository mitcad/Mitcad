// SPDX-License-Identifier: MIT
// Port patch 5271: two roundings whose contacts on a face cross near the end
// of one of them are no ride; the check that the contacts pass each other
// all along looks at the contacts' ends too (mitcad#5271, an arm's end in a
// reported design).
//
// The arm: its outline in the xz plane (0,0) (8.1,0) (10,1.9) (10,8.1)
// (8.1,10) (0,10), 50 long along y: the top and bottom edges along x = 10
// chamfered with 1.9. The top chamfer's foot (its edge with the side x =
// 10) is rounded with 2. Then the end face y = 50's outline but its edge at
// x = 0 is rounded with 3, the top's edge given first: the top, the top
// chamfer, the foot rounding, the side, the bottom chamfer and the bottom.
// The foot rounding is tighter than the ball, so the chain of the chamfer,
// the foot rounding and the side is split there (port patch 4702), and the
// chamfer's piece is a stripe of its own. Its contact on the end face runs
// from the foot's ball's contact D = (7, 50, k - 7) on past the top's
// corner and crosses the top rounding's contact (z = 7) at X = (k - 7, 50,
// 7), k = 18.1 - 3 sqrt 2, within the first twentieth of its length.
// Without the patch the pair was taken as a ride, the ride failed and the
// whole rounding with it.
//
// Checks: the rounding is built, valid and closed, with six faces more than
// before (five cylinders of radius 3 along the outline's straight edges
// and the foot's vertex blend), vertices at X and D, and the volume it
// takes away (49.27 in the OCCT lab).

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_Map.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

bool closed(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> uses;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const TopAbs_Orientation o = e.Current().Orientation();
      if (BRep_Tool::Degenerated(TopoDS::Edge(e.Current())) || o == TopAbs_INTERNAL || o == TopAbs_EXTERNAL) {
        continue;
      }
      const int i = uses.FindIndex(e.Current());
      if (i == 0) {
        uses.Add(e.Current(), 1);
      } else {
        ++uses(i);
      }
    }
  }
  for (int i = 1; i <= uses.Extent(); ++i) {
    if (uses(i) != 2) {
      return false;
    }
  }
  return true;
}

// The edges of the shape (each once) whose middle passes the test.
template <class Test> std::vector<TopoDS_Edge> edges_at(const TopoDS_Shape& shape, Test test) {
  std::vector<TopoDS_Edge>                               out;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> seen;
  for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
    if (!seen.Add(e.Current())) {
      continue;
    }
    const BRepAdaptor_Curve c(TopoDS::Edge(e.Current()));
    if (test(c.Value(0.5 * (c.FirstParameter() + c.LastParameter())))) {
      out.push_back(TopoDS::Edge(e.Current()));
    }
  }
  return out;
}

// The edges rounded with radius as MitCad's roundings are: the chains
// stopping where their edges turn, carried across notches; the contours in
// the order of the edges.
TopoDS_Shape round_edges(const TopoDS_Shape& shape, const std::vector<TopoDS_Edge>& edges, double radius) {
  BRepFilletAPI_MakeFillet                               fillet(shape);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (const TopoDS_Edge& e : edges) {
    selected.Add(e);
  }
  fillet.StopChainsAtTurns(selected);
  for (const TopoDS_Edge& e : edges) {
    if (fillet.Contour(e) == 0) {
      fillet.Add(radius, e);
    }
  }
  fillet.CarryChainsAcrossNotches();
  try {
    fillet.Build();
  } catch (const Standard_Failure& failure) {
    std::printf("the rounding threw: %s\n", failure.what());
    return TopoDS_Shape();
  }
  if (!fillet.IsDone()) {
    std::printf("the rounding failed: %d faulty contours, %d faulty vertices\n",
                fillet.NbFaultyContours(),
                fillet.NbFaultyVertices());
    return TopoDS_Shape();
  }
  return fillet.Shape();
}

// The arm with its top chamfer's foot rounded with 2.
TopoDS_Shape arm() {
  BRepBuilderAPI_MakePolygon outline;
  for (const auto& p : {gp_Pnt(0., 0., 0.),
                        gp_Pnt(8.1, 0., 0.),
                        gp_Pnt(10., 0., 1.9),
                        gp_Pnt(10., 0., 8.1),
                        gp_Pnt(8.1, 0., 10.),
                        gp_Pnt(0., 0., 10.)}) {
    outline.Add(p);
  }
  outline.Close();
  const TopoDS_Shape prism =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0., 50., 0.)).Shape();
  return round_edges(prism,
                     edges_at(prism,
                              [](const gp_Pnt& m) {
                                return std::abs(m.X() - 10.) < 1e-6 && std::abs(m.Z() - 8.1) < 1e-6 && m.Y() > 1.
                                       && m.Y() < 49.;
                              }),
                     2.);
}

bool has_vertex_at(const TopoDS_Shape& shape, const gp_Pnt& p, double tol) {
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(p) <= tol) {
      return true;
    }
  }
  return false;
}

void test_contacts_crossing_near_an_end_are_no_ride() {
  const TopoDS_Shape shape = arm();
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  // The end face's outline but its edge at x = 0, the top's edge first.
  std::vector<TopoDS_Edge> edges =
    edges_at(shape, [](const gp_Pnt& m) { return std::abs(m.Y() - 50.) < 1e-6 && std::abs(m.Z() - 10.) < 1e-6; });
  for (const TopoDS_Edge& e : edges_at(shape, [](const gp_Pnt& m) {
         return std::abs(m.Y() - 50.) < 1e-6 && m.X() > 1e-3 && std::abs(m.Z() - 10.) > 1e-6;
       })) {
    edges.push_back(e);
  }
  std::printf("the end face's outline: %d edges\n", static_cast<int>(edges.size()));
  CHECK(edges.size() == 6);
  const TopoDS_Shape result = round_edges(shape, edges, 3.);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(closed(result));
  const int before = port::count_of(shape, TopAbs_FACE);
  const int after  = port::count_of(result, TopAbs_FACE);
  int       cylinders = 0;
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface s(TopoDS::Face(f.Current()));
    if (s.GetType() == GeomAbs_Cylinder && std::abs(s.Cylinder().Radius() - 3.) < 1e-6) {
      ++cylinders;
    }
  }
  const double removed = port::volume_of(shape) - port::volume_of(result);
  std::printf("faces %d (before %d), %d cylinders of radius 3, %.4f mm3 taken away\n",
              after,
              before,
              cylinders,
              removed);
  CHECK(after == before + 6);
  CHECK(cylinders == 5);
  // (49.268 here, 49.27 as DRAW prints the volumes; the arm's end on the
  // reported design took 49.27 too.)
  CHECK(std::abs(removed - 49.268) < 0.01); // mm3
  const double k = 18.1 - 3. * std::sqrt(2.);
  CHECK(has_vertex_at(result, gp_Pnt(k - 7., 50., 7.), 1e-4));
  CHECK(has_vertex_at(result, gp_Pnt(7., 50., k - 7.), 1e-4));
}

} // namespace

MITCAD_PORT_TEST("5271", test_contacts_crossing_near_an_end_are_no_ride);
