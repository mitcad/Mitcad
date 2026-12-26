// SPDX-License-Identifier: MIT
// Port patch 3576: a spline plate with a notch beside the closing point of its
// outline offset inward as a whole, the cavity of a closed hollow
// (mitcad#3576, after mitcad#3443).
//
// The plate of p3443: 1 mm thick, its outline the clamped cubic B-spline
// MitCad's sketch solver makes of the closed fitted spline through (500, 0),
// (379, 75.7), (0, 90), (-379, 75.7), (-500, 0), (-329, -65.7), (0, -110),
// (329, -65.7), closing at (500, 0), where the prism's side has its seam: a
// closed B-spline that is not periodic. A notch (a cylinder of 0.24, from
// z = 0.5 to 1) centred on the outline beside the closing point, at the
// stress corpus' two places (its near side 0.00001 and 0.0001 from it). The
// top's outline is then two edges: a long one from the notch's far side round
// the plate to the closing point, and one a hair's breadth long from there to
// the notch. Offset by -0.24 with sharp joins (MitCad's closed Shell of 0.24
// takes this offset out of the body), undrafted and, at the nearer place,
// with the side drafted 3 degrees either way.
//
// The top's offset (z = 0.76) cuts the side's offset in a closed section
// from the side offset's seam point (y = -0.024). The notch walls' offset (a
// cylinder of 0.48) crosses it at y = -0.199 and 0.620, the seam point
// between them. The long edge's image ran from the crossing at 0.620 round
// the plate to the seam point, past the other crossing; the short edge's
// image, from the seam point to the crossing at -0.199, ran the other way
// over it: it turned over, the short edge vanishing inside the notch walls'
// offset. The top's loop was not built and the offset failed. Port patch
// 2800 merges two such pieces on a periodic curve, keeping the shorter one;
// the section here is closed but not periodic, and the piece holding the
// other's far end is the longer one. Now the long edge's image ends at the
// crossing at -0.199 and the short one's leaves the faces.
//
// The result is one valid solid, the same as the cavity built by hand (the
// plate without the notch, drafted alike, offset alike, less a cylinder of
// 0.48 about the notch's axis from z = 0.26 up) in boxes 10 across round the
// outline, and undrafted at the notch its volume in the box too (drafted outward, with
// the drafted side periodic since port patch 3459, the floor's image was kept only
// since the arcs over its edge are judged by their middle in length, mitcad#3626:
// before, a valid solid of two faces); its faces lie 0.24 from the
// body's, none nearer; and the closed hollow (the body less it) is one valid
// solid. (Drafted, the booleans of the plain plate's cavity with a box at its
// seam are not reliable: a box cut of that valid solid gave nothing in DRAW.)

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double kPi = 3.14159265358979323846;

// The plate's outline (as p2979's): end multiplicities 4, inner ones 1.
TopoDS_Face outline_face() {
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
  return BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
}

// The first solid of a shape (a boolean's result is a compound; the offset
// makes a solid of a solid only, as MitCad offsets each solid).
TopoDS_Shape solid_of(const TopoDS_Shape& shape) {
  TopExp_Explorer s(shape, TopAbs_SOLID);
  return s.More() ? s.Current() : TopoDS_Shape();
}

// The side: of the faces that are not planes (the side and the notch's
// wall), the one of the largest area.
TopoDS_Face side_of(const TopoDS_Shape& shape) {
  TopoDS_Face side;
  double      largest = 0.0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(f.Current()), false).GetType() == GeomAbs_Plane) {
      continue;
    }
    const double area = port::area_of(f.Current());
    if (area > largest) {
      largest = area;
      side    = TopoDS::Face(f.Current());
    }
  }
  return side;
}

// The side drafted by `degrees` about z = 0, pulled along +Z (0: as it is).
TopoDS_Shape drafted(const TopoDS_Shape& body, double degrees) {
  if (degrees == 0.0) {
    return body;
  }
  const TopoDS_Face side = side_of(body);
  if (side.IsNull()) {
    return TopoDS_Shape();
  }
  BRepOffsetAPI_DraftAngle draft(body);
  draft.Add(side, gp::DZ(), degrees * kPi / 180.0, gp_Pln(gp::Origin(), gp::DZ()));
  if (!draft.AddDone()) {
    return TopoDS_Shape();
  }
  return port::built(draft, "draft");
}

// The offset by -0.24 with sharp joins; a null shape when it fails.
TopoDS_Shape offset_inside(const TopoDS_Shape& body) {
  BRepOffsetAPI_MakeOffsetShape maker;
  try {
    OCC_CATCH_SIGNALS
    maker.PerformByJoin(body, -0.24, 1e-7, BRepOffset_Skin, false, false, GeomAbs_Intersection, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "offset: %s\n", failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone()) {
    return TopoDS_Shape();
  }
  return maker.Shape();
}

// The least distance between the faces of a and those of b (as compounds of
// faces: between solids one inside the other it would be 0).
double faces_apart(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRep_Builder    builder;
  TopoDS_Compound faces[2];
  for (int k = 0; k < 2; ++k) {
    builder.MakeCompound(faces[k]);
    for (TopExp_Explorer f(k == 0 ? a : b, TopAbs_FACE); f.More(); f.Next()) {
      builder.Add(faces[k], f.Current());
    }
  }
  BRepExtrema_DistShapeShape distance(faces[0], faces[1]);
  return distance.IsDone() ? distance.Value() : -1.0;
}

// The volume of a boolean's result, the boolean checked: one that fails
// gives no shape, whose volume of 0 would pass for no difference.
double volume_checked(BRepAlgoAPI_BooleanOperation& op, TopoDS_Shape* result = nullptr) {
  const bool done = op.IsDone() && !op.HasErrors();
  CHECK(done);
  if (done && result != nullptr) {
    *result = op.Shape();
  }
  return done ? port::volume_of(op.Shape()) : 1e300;
}

// What of a and b inside the box 10 by 10 about (x, y), from z = -0.5 up 2,
// lies in one and not the other: both at most 1e-6, and the two volumes
// within 1e-3 (a layer thinner than the faces' tolerances is no difference
// to the cut). With `by_volume`, only the two volumes in the box, within
// 1e-6: at the notch, where the two share faces cut at the side's seam, the
// boolean of a less b fails (it gave the whole of each, 15.4 mm3, for
// volumes 4e-8 apart).
void check_same_near(const char* what, const TopoDS_Shape& a, const TopoDS_Shape& b, double x, double y,
                     bool by_volume = false) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(x - 5.0, y - 5.0, -0.5), 10.0, 10.0, 2.0).Shape();
  TopoDS_Shape       pa, pb;
  BRepAlgoAPI_Common in_a(a, box), in_b(b, box);
  const double       va = volume_checked(in_a, &pa);
  const double       vb = volume_checked(in_b, &pb);
  if (pa.IsNull() || pb.IsNull()) {
    std::printf("%s: no common part with the box\n", what);
    return;
  }
  CHECK(va > 1.0);
  if (by_volume) {
    std::printf("%s: %.9f here, %.9f by hand\n", what, va, vb);
    CHECK(std::abs(va - vb) < 1e-6);
    return;
  }
  BRepAlgoAPI_Cut a_less_b(pa, pb), b_less_a(pb, pa);
  const double    ab = volume_checked(a_less_b);
  const double    ba = volume_checked(b_less_a);
  std::printf("%s: %.9f here, %.9f by hand, differences %.3g and %.3g\n", what, va, vb, ab, ba);
  CHECK(std::abs(va - vb) < 1e-3);
  CHECK(std::abs(ab) < 1e-6 && std::abs(ba) < 1e-6);
}

void test_closed_offset_with_the_notch_beside_the_seam() {
  const TopoDS_Shape plate = BRepPrimAPI_MakePrism(outline_face(), gp_Vec(0.0, 0.0, 1.0)).Shape();
  // The notch's axis at the two places, its near side 0.00001 and 0.0001
  // from the closing point. The drafted side has the nearer one alone: what
  // the drafts guard (its offset periodic, port patch 3459) failed at both
  // places alike.
  const double places[][2] = {{499.97444745265375, 0.2386435107175422}, {499.97443718225014, 0.23873292279060757}};
  for (const double degrees : {0.0, 3.0, -3.0}) {
    const TopoDS_Shape plain = solid_of(drafted(plate, degrees));
    CHECK(!plain.IsNull() && port::valid(plain));
    const TopoDS_Shape plain_cavity = plain.IsNull() ? TopoDS_Shape() : offset_inside(plain);
    CHECK(!plain_cavity.IsNull());
    for (const auto& place : places) {
      if (degrees != 0.0 && &place != &places[0]) {
        continue;
      }
      std::printf("the notch at (%.8f, %.8f), the side drafted %g degrees\n", place[0], place[1], degrees);
      const TopoDS_Shape notch =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(place[0], place[1], 0.5), gp::DZ()), 0.24, 0.5).Shape();
      const TopoDS_Shape body = solid_of(drafted(solid_of(BRepAlgoAPI_Cut(plate, notch).Shape()), degrees));
      CHECK(!body.IsNull() && port::valid(body));
      if (body.IsNull() || plain_cavity.IsNull()) {
        continue;
      }
      const TopoDS_Shape cavity = offset_inside(body);
      const bool         one    = !cavity.IsNull() && port::valid(cavity) && port::count_of(cavity, TopAbs_SOLID) == 1;
      std::printf("  the offset: %s\n", one ? "one valid solid" : "not one valid solid");
      CHECK(one);
      if (!one) {
        continue;
      }
      // The cavity by hand: the plain plate's, less the notch walls' offset.
      const TopoDS_Shape walls_of_notch =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(place[0], place[1], 0.26), gp::DZ()), 0.48, 0.6).Shape();
      const TopoDS_Shape by_hand = BRepAlgoAPI_Cut(plain_cavity, walls_of_notch).Shape();
      if (degrees == 0.0) {
        // (Drafted, the booleans of the plain plate's cavity with a box at
        // its seam are not reliable: there the faces' distance tells.)
        check_same_near("  at the notch", cavity, by_hand, 500.0, 0.0, true);
      }
      const double points[][2] = {{379.0, 75.7}, {0.0, -110.0}};
      for (const auto& point : points) {
        char what[64];
        std::snprintf(what, sizeof(what), "  at (%g, %g)", point[0], point[1]);
        check_same_near(what, cavity, by_hand, point[0], point[1]);
      }
      // Every face of the cavity 0.24 from the body's faces (none nearer:
      // nothing of it runs past the notch walls' offset).
      const double apart = faces_apart(cavity, body);
      std::printf("  the cavity's faces %.9f from the body's\n", apart);
      CHECK(std::abs(apart - 0.24) < 1e-6);
      // The closed hollow: the body less the cavity.
      const TopoDS_Shape hollow = BRepAlgoAPI_Cut(body, cavity).Shape();
      const bool         whole  = port::valid(hollow) && port::count_of(hollow, TopAbs_SOLID) == 1;
      std::printf("  the hollow: %s\n", whole ? "one valid solid" : "not one valid solid");
      CHECK(whole);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("3576", test_closed_offset_with_the_notch_beside_the_seam);
