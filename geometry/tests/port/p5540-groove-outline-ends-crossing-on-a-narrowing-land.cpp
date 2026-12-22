// SPDX-License-Identifier: MIT
// Port patch 5540 (mitcad#5540): two roundings whose ends reach past each
// other across a narrowing face, both ending on one face beyond, the
// outlines of two neighbouring grooves on a handle's side with the land
// between them narrower at the handle's top than the two roundings'
// contacts are wide. Each end's corner is first made as if the other
// rounding were not there; the two contacts on the land cross at X. The
// patch cuts the two by each other from X: each end piece's contact on the
// land ends at X, the two blends' intersection R bounds them from X up to
// Y, where it meets the top face (where both ends' cuts on the top cross),
// and each end is its cut on the top from Y on. It also lets such an end
// stop on the seam of its face: there the walks are split, both contacts
// reaching the seam at X, and the corner's check of the cuts made before
// it on the top face (OneCorner: "fillets have too big radiuses") no
// longer takes the other end's cut, which crosses its own, for a fault.
//
// The body: a cylinder of radius 8 (z 1 to 30), two grooves at 30 and 90
// degrees, each the inside of a cone whose axis lies 12 from the handle's,
// from z = 20 (radius 5.5) widening upwards (6.49 at z = 35), open at the
// top. The land between them narrows to about 0.65 at the top; its two
// edges rounded with 0.8 cross on its middle line (60 degrees) at z 27.49.
// With the side's seam away from the land the roundings meet as before
// the patch (the two corners on the top share their point there). With
// the seam on the land's middle line, where the two contacts cross, the
// fillet failed before the patch ("fillets have too big radiuses"); now it
// is the same body: valid, free of self-interferences, the edge R on the
// land's middle plane from z 27.49 to the top, the volume removed the
// same to 1e-6 (0.687258).
//
// The ends of the replay case (5536-handle-outline-rounding, six grooves,
// each end's cut running over the neighbour's chamfer and rounding: the
// corner kind made by PerformIntersectionAtEnd) are the OCCT lab's case
// 5540-groove-outline-ends-crossing-on-a-land and the design's row.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BOPAlgo_ArgumentAnalyzer.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The angle (degrees, 0 to 360) of a point about the handle's axis.
double polar(const gp_Pnt& p) {
  const double a = std::atan2(p.Y(), p.X()) * 180.0 / kPi;
  return a < 0.0 ? a + 360.0 : a;
}

// The handle with its side's seam at `seam` degrees and the two grooves.
TopoDS_Shape handle(double seam) {
  const double s = seam * kPi / 180.0;
  TopoDS_Shape body =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 1), gp::DZ(), gp_Dir(std::cos(s), std::sin(s), 0)), 8.0, 29.0)
      .Shape();
  for (const double g : {30.0, 90.0}) {
    const double a = g * kPi / 180.0;
    const TopoDS_Shape cone =
      BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(12.0 * std::cos(a), 12.0 * std::sin(a), 20.0), gp::DZ()), 5.5, 6.49, 15.0)
        .Shape();
    BRepAlgoAPI_Cut cut(body, cone);
    CHECK(cut.IsDone());
    if (!cut.IsDone()) {
      return TopoDS_Shape();
    }
    body = cut.Shape();
  }
  return body;
}

// The land's two edges: the edges of the side (the cylinder of radius 8)
// from the floor of the grooves to the top, between 45 and 75 degrees, but
// its seam.
std::vector<TopoDS_Edge> land_edges(const TopoDS_Shape& body, double seam) {
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() != GeomAbs_Cylinder || std::abs(surface.Cylinder().Radius() - 8.0) > 1e-9) {
      continue;
    }
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      TopoDS_Vertex      first, last;
      TopExp::Vertices(edge, first, last);
      if (first.IsNull() || last.IsNull()) {
        continue;
      }
      const gp_Pnt p = BRep_Tool::Pnt(first), q = BRep_Tool::Pnt(last);
      const gp_Pnt m((p.XYZ() + q.XYZ()) / 2.0);
      if (std::abs(p.Z() - q.Z()) > 9.0 && polar(m) > 45.0 && polar(m) < 75.0 && std::abs(polar(m) - seam) > 1.0) {
        bool known = false;
        for (const TopoDS_Edge& k : edges) {
          known = known || k.IsSame(edge);
        }
        if (!known) {
          edges.push_back(edge);
        }
      }
    }
  }
  return edges;
}

// The edges above the grooves' floor whose two vertices lie on the land's
// middle plane (60 degrees).
int middle_edges(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(shape, TopAbs_EDGE, all);
  int count = 0;
  for (int i = 1; i <= all.Extent(); ++i) {
    TopoDS_Vertex first, last;
    TopExp::Vertices(TopoDS::Edge(all(i)), first, last);
    if (first.IsNull() || last.IsNull()) {
      continue;
    }
    bool on = true;
    for (const TopoDS_Vertex& v : {first, last}) {
      const gp_Pnt p = BRep_Tool::Pnt(v);
      on = on && std::abs(polar(p) - 60.0) < 0.05 && p.Z() > 20.0;
    }
    count += on ? 1 : 0;
  }
  return count;
}

bool free_of_self_interferences(const TopoDS_Shape& shape) {
  BOPAlgo_ArgumentAnalyzer analyzer;
  analyzer.SetShape1(shape);
  analyzer.SelfInterMode() = true;
  analyzer.Perform();
  return !analyzer.HasFaulty();
}

void test_groove_outline_ends_crossing_on_the_land() {
  double removed[2] = {0.0, 0.0};
  const double seams[2] = {240.0, 60.0};
  for (int i = 0; i < 2; ++i) {
    std::printf("  the side's seam at %.0f degrees\n", seams[i]);
    const TopoDS_Shape body = handle(seams[i]);
    CHECK(port::valid(body));
    const std::vector<TopoDS_Edge> land = land_edges(body, seams[i]);
    CHECK(land.size() == 2);
    if (land.size() != 2) {
      continue;
    }
    const TopoDS_Shape rounded = port::rounded(body, land, 0.8);
    CHECK(port::valid(rounded));
    if (!port::valid(rounded)) {
      continue;
    }
    CHECK(port::count_of(rounded, TopAbs_SOLID) == 1);
    CHECK(free_of_self_interferences(rounded));
    // The two roundings meet on the land's middle line: R, from where
    // their contacts cross up to the top face.
    CHECK(middle_edges(rounded) == 1);
    removed[i] = port::volume_of(body) - port::volume_of(rounded);
    CHECK_NEAR_TOL(removed[i], 0.687258, 1e-5);
  }
  // The seam on the land changes nothing of the body.
  CHECK_NEAR_TOL(removed[0], removed[1], 1e-6);
}

// A shaft of radius 2.4 from z = 2.5 with a flange of two 45 degree
// chamfers up to radius 2.9 and back, a cylindrical band `band` high
// between them, cut by the plane y = -1 (the geometry suite's
// flanged_shaft, mitcad#299).
TopoDS_Shape flanged_shaft(double band) {
  BRepBuilderAPI_MakePolygon profile;
  profile.Add(gp_Pnt(0, 0, 2.5));
  profile.Add(gp_Pnt(2.4, 0, 2.5));
  profile.Add(gp_Pnt(2.4, 0, 9.5));
  profile.Add(gp_Pnt(2.9, 0, 10.0));
  if (band > 0) {
    profile.Add(gp_Pnt(2.9, 0, 10.0 + band));
  }
  profile.Add(gp_Pnt(2.4, 0, 10.5 + band));
  profile.Add(gp_Pnt(0, 0, 10.5 + band));
  profile.Close();
  const TopoDS_Shape turned = BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(profile.Wire(), true).Face(),
                                                    gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)))
                                .Shape();
  const TopoDS_Shape cutter = BRepPrimAPI_MakeBox(gp_Pnt(-5, -1, 0), gp_Pnt(5, 5, 15)).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Cut(turned, cutter).Shape(), true, true, true);
  unify.Build();
  return unify.Shape();
}

void test_ends_at_a_strip_half_a_micrometre_wide() {
  // The flanged shaft's outline on its cut face rounded with 0.2: with a
  // band 0.0005 high the two roundings beside it end at its two vertices,
  // their contacts crossing on the cut face. Those are no ends reaching
  // past each other across a face (their vertices lie within ten times
  // the approximation tolerance): the fillet fails there as before the
  // patch, and MitCad's dressup merges the band into the one edge the
  // design has. Without the band the fillet builds. Also at the finer
  // approximation tolerances the dressup tries (kFinerWalk 1e-5 and kTight
  // 1e-6 in geometry/src/dressup.cpp): there ten times the tolerance lies
  // below the band, and the end pieces' width keeps the two ends one vertex
  // (the bundle check of dev-1167 built the band there, its faces not the
  // body's without the band).
  struct Params {
    const char* name;
    double      p[6];
  };
  const Params params[3] = {{"the defaults", {1.0e-2, 1.0e-4, 1.0e-5, 1.0e-4, 1.0e-5, 1.0e-3}},
                            {"finer walk", {1.0e-2, 1.0e-4, 1.0e-6, 1.0e-5, 1.0e-6, 1.0e-4}},
                            {"tight", {1.0e-3, 1.0e-7, 1.0e-9, 1.0e-6, 1.0e-8, 1.0e-5}}};
  for (int i = 0; i < 6; ++i) {
    const Params& set  = params[i / 2];
    const double  band = i % 2 == 0 ? 0.0 : 5e-4;
    const TopoDS_Shape body = flanged_shaft(band);
    const std::vector<TopoDS_Edge> outline = port::edges_where(body, [](const gp_Pnt& m) {
      return std::abs(m.Y() + 1.0) < 1e-6 && m.Z() > 2.6;
    });
    std::vector<TopoDS_Edge> edges;
    for (const TopoDS_Edge& edge : outline) {
      TopoDS_Vertex first, last;
      TopExp::Vertices(edge, first, last);
      if (!first.IsNull() && !last.IsNull() && BRep_Tool::Pnt(first).Distance(BRep_Tool::Pnt(last)) > 0.01) {
        edges.push_back(edge);
      }
    }
    std::printf("  %s, band %g: %d edges\n", set.name, band, static_cast<int>(edges.size()));
    CHECK(edges.size() == 7);
    BRepFilletAPI_MakeFillet fillet(body);
    fillet.SetParams(set.p[0], set.p[1], set.p[2], set.p[3], set.p[4], set.p[5]);
    for (const TopoDS_Edge& edge : edges) {
      fillet.Add(0.2, edge);
    }
    bool built = false;
    try {
      OCC_CATCH_SIGNALS
      fillet.Build();
      built = fillet.IsDone();
    } catch (const Standard_Failure&) {
      built = false;
    }
    if (band > 0) {
      CHECK(!built);
    } else {
      CHECK(built && port::valid(fillet.Shape()));
    }
  }
}

} // namespace

MITCAD_PORT_TEST("5540", test_groove_outline_ends_crossing_on_the_land);
MITCAD_PORT_TEST("5540", test_ends_at_a_strip_half_a_micrometre_wide);
