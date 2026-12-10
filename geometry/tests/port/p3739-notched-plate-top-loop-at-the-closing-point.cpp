// SPDX-License-Identifier: MIT
// Port patch 3739: the top loop of a notched spline plate rounded and
// chamfered with the notch at the closing point of its outline (mitcad#3739,
// after mitcad#3172, mitcad#3443 and mitcad#3576).
//
// The plate of p3172: 1 mm thick, its outline the clamped cubic B-spline
// MitCad's sketch solver makes of the closed fitted spline through (500, 0),
// (379, 75.7), (0, 90), (-379, 75.7), (-500, 0), (-329, -65.7), (0, -110),
// (329, -65.7), closing at (500, 0), where the prism's side has its seam: a
// closed B-spline that is not periodic. A notch (a cylinder of 0.24, from
// z = 0.5 to 1) centred on the outline beside the closing point, its near
// side 2e-5 or 1e-4 from it (the stress corpus' places). The top's outer loop
// is then the outline from the notch's far side round to the closing point,
// a sliver from there to the notch, and the notch's edge.
//
// The rim's walk ended on the side's seam a sliver (4e-5 or 2e-4 along the
// spine) short of the notch's wall, and the piece from the seam to the wall,
// shorter than any step, dragged: the fillet and the chamfer failed. The
// seam and the wall's edge lie within the tolerance there: now they are one
// boundary. The walked piece is carried on over the sliver to the wall's
// edge by its own surface, crossing the seam inside its end piece; the join
// over the notch (port patch 2970) walks across the seam on a periodic copy
// of the side (the clamped closed curve with its closing knot at the
// multiplicity of its degree, the same geometry), its piece to the notch's
// wall ending on the seam and the wall's edge at one vertex.
//
// Each result is one valid solid. Near the notch it is the plate's dressup
// less the notch: the volumes in boxes about the notch above its floor agree
// within 1e-5 with the plate's dressup less the notch at the 1e-4 place (8e-5
// from the other, a difference of some 1e-6 mm3). Booleans of these bodies
// are not reliable where the notch's floor meets the seam (the notched body
// itself has a vertex there 1e-4 from the seam, its tolerance 0.0019): the
// boxes start above the floor, and where a box's common comes out empty that
// comparison is skipped and said so.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Map.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The plate (as p3172's).
TopoDS_Shape plate() {
  const double knots[] = {0, 0.06880783975396905, 0.2516492871986325, 0.43449073464329596, 0.503298574397265,
                          0.59161088756643943, 0.75164928719863255, 0.91168768683082557, 1};
  const double poles[][2] = {{500, 2.6175130485686526e-17},
                             {497.57717286550189, 24.408742026855318},
                             {271.28641300038203, 141.15679919328019},
                             {-2.0187205634984714e-14, 52.830877387892812},
                             {-271.28641300038191, 141.15679919328022},
                             {-576.99031436478583, -16.562130973217403},
                             {-236.44921176585279, -84.621695498091256},
                             {-1.7661388911768267e-13, -126.35390207682782},
                             {236.44921176585305, -84.621695498091242},
                             {503.1096088675597, -31.327716109804115},
                             {500, 2.6175130485686526e-17}};
  const int                  nk = static_cast<int>(sizeof(knots) / sizeof(knots[0]));
  const int                  np = static_cast<int>(sizeof(poles) / sizeof(poles[0]));
  NCollection_Array1<double> k(1, nk);
  NCollection_Array1<int>    m(1, nk);
  for (int i = 1; i <= nk; ++i) {
    k(i) = knots[i - 1];
    m(i) = (i == 1 || i == nk) ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> p(1, np);
  for (int i = 1; i <= np; ++i) {
    p(i) = gp_Pnt(poles[i - 1][0], poles[i - 1][1], 0.0);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(p, k, m, 3);
  const TopoDS_Edge                    edge  = BRepBuilderAPI_MakeEdge(curve).Edge();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
}

// The notch's axis at the two places: its centre on the outline 0.24002 and
// 0.2401 (straight) from the closing point, its near side 2e-5 and 1e-4 from
// it.
const double kPlaces[][2] = {{499.97444603994489, 0.23865580974597073}, {499.9744369103895, 0.23873528949353512}};

TopoDS_Shape notch(int place) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(kPlaces[place][0], kPlaces[place][1], 0.5), gp::DZ()), 0.24, 0.5)
    .Shape();
}

std::vector<TopoDS_Edge> edges_at(const TopoDS_Shape& shape, double h) {
  return port::edges_where(shape, [h](const gp_Pnt& mid) { return std::abs(mid.Z() - h) < 1e-9; });
}

TopoDS_Face face_at(const TopoDS_Shape& shape, double h) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    double  x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    BRepBndLib::Add(f.Current(), box);
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - h) < 1e-6 && std::abs(z1 - h) < 1e-6) {
      return TopoDS::Face(f.Current());
    }
  }
  return TopoDS_Face();
}

// The rounding as MitCad builds it (geometry/src/dressup.cpp): the contours
// stopped where the given edges turn, carried across notches.
TopoDS_Shape rounded(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double r) {
  BRepFilletAPI_MakeFillet                               fillet(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  fillet.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (fillet.Contour(edge) == 0) {
      fillet.Add(r, edge);
    }
  }
  fillet.CarryChainsAcrossNotches();
  return port::built(fillet, "fillet");
}

// The chamfer as MitCad builds it: d1 on `face`, d2 on the edges' other
// faces, contours stopped where the edges turn, tangent edges taken.
TopoDS_Shape chamfered(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, const TopoDS_Face& face,
                       double d1, double d2) {
  BRepFilletAPI_MakeChamfer                              chamfer(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  chamfer.StopChainsAtTurns(given);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(d1, d2, edge, face);
    }
  }
  return port::built(chamfer, "chamfer");
}

bool one_valid_solid(const char* what, const TopoDS_Shape& result) {
  const bool ok = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("%s: %s\n", what, ok ? "one valid solid" : "not one valid solid");
  CHECK(ok);
  return ok;
}

// The volume of a shape in the box d across about (x, y), from z = 0.55 to
// 1.55 (above the notch's floor); negative where the common is empty.
double volume_in_box(const TopoDS_Shape& shape, double x, double y, double d) {
  const TopoDS_Shape box  = BRepPrimAPI_MakeBox(gp_Pnt(x - 0.5 * d, y - 0.5 * d, 0.55), d, d, 1.0).Shape();
  const TopoDS_Shape part = BRepAlgoAPI_Common(shape, box).Shape();
  return port::count_of(part, TopAbs_SOLID) == 0 ? -1.0 : port::volume_of(part);
}

// The result at each place against the plate's dressup less the notch at
// the 1e-4 place (at the 2e-5 place that cut is itself one of the booleans
// that fail: the chamfer's came out 0.0127 mm3 large in the 6 mm box).
void check_as_the_plate_less_the_notch(const char*         what,
                                       const TopoDS_Shape  results[2],
                                       const TopoDS_Shape& plain) {
  const double x = kPlaces[1][0], y = kPlaces[1][1];
  int          compared = 0;
  for (int place = 0; place < 2; ++place) {
    for (const double d : {6.0, 2.0, 1.0}) {
      const double v = volume_in_box(results[place], x, y, d);
      for (const int ref : {1}) {
        const double vr = volume_in_box(BRepAlgoAPI_Cut(plain, notch(ref)).Shape(), x, y, d);
        if (v < 0.0 || vr < 0.0) {
          std::printf("%s, the notch at place %d, box %g: no common (%g, %g against place %d)\n", what, place, d,
                      v, vr, ref);
          continue;
        }
        std::printf("%s, the notch at place %d, box %g: %.9f, the plate's less the notch at place %d %.9f\n",
                    what, place, d, v, ref, vr);
        CHECK(std::abs(v - vr) < 1e-5);
        ++compared;
      }
    }
  }
  CHECK(compared > 0);
}

void test_top_loop_rounded_with_the_notch_at_the_closing_point() {
  const TopoDS_Shape flat  = plate();
  const TopoDS_Shape plain = rounded(flat, edges_at(flat, 1.0), 0.28);
  if (!one_valid_solid("the plate rounded", plain)) {
    return;
  }
  TopoDS_Shape results[2];
  for (int place = 0; place < 2; ++place) {
    const TopoDS_Shape             notched = BRepAlgoAPI_Cut(flat, notch(place)).Shape();
    const std::vector<TopoDS_Edge> loop    = edges_at(notched, 1.0);
    std::printf("the notch at place %d: the top loop of %d edges\n", place, static_cast<int>(loop.size()));
    CHECK(loop.size() == 3);
    results[place] = rounded(notched, loop, 0.28);
    if (!one_valid_solid("  rounded 0.28", results[place])) {
      return;
    }
  }
  check_as_the_plate_less_the_notch("rounded", results, plain);
}

void test_top_loop_chamfered_with_the_notch_at_the_closing_point() {
  const TopoDS_Shape flat     = plate();
  const TopoDS_Face  flat_top = face_at(flat, 1.0);
  CHECK(!flat_top.IsNull());
  if (flat_top.IsNull()) {
    return;
  }
  const TopoDS_Shape plain = chamfered(flat, edges_at(flat, 1.0), flat_top, 0.4, 0.2);
  if (!one_valid_solid("the plate chamfered", plain)) {
    return;
  }
  TopoDS_Shape results[2];
  for (int place = 0; place < 2; ++place) {
    const TopoDS_Shape             notched = BRepAlgoAPI_Cut(flat, notch(place)).Shape();
    const std::vector<TopoDS_Edge> loop    = edges_at(notched, 1.0);
    const TopoDS_Face              top     = face_at(notched, 1.0);
    CHECK(loop.size() == 3 && !top.IsNull());
    if (loop.size() != 3 || top.IsNull()) {
      return;
    }
    results[place] = chamfered(notched, loop, top, 0.4, 0.2);
    if (!one_valid_solid("  chamfered 0.4 across, 0.2 down", results[place])) {
      return;
    }
  }
  check_as_the_plate_less_the_notch("chamfered", results, plain);
}

} // namespace

MITCAD_PORT_TEST("3739", test_top_loop_rounded_with_the_notch_at_the_closing_point);
MITCAD_PORT_TEST("3739", test_top_loop_chamfered_with_the_notch_at_the_closing_point);
