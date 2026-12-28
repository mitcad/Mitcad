// SPDX-License-Identifier: MIT
// An edge rounded over a concave crease between flat faces (mitcad#6526).
//
// A block 20 x 20 x 20 under z = 0 with a pad on the whole of its top, the
// pad's four sides leaning out by 15 degrees, 10 high. The block's upright
// edge at (20, 20) goes on at the vertex V = (20, 20, 0) as the pad's edge,
// 20.7 degrees off its direction; the block's and the pad's sides meet along
// the crease z = 0. Both edges are rounded with 3. Four sharp edges meet at
// V, and the geometry kernel closes such a corner with a surface filled
// between the two roundings' ends, here a fifth of a millimetre wide and
// folded over itself.
//
// The block and the pad's planes run on past the crease are two wedges whose
// union is the body at V, and the rounded body is the union of the two
// rounded wedges: the two cylinders meet on the ellipse where they cross,
// and on either side of it a short arc is left where the block's cylinder
// is cut by the pad's side. The volume taken is the two edges' roundings,
// each its section times the edge's length, but for the little by which the
// one wedge fills the other's at the crease (kFilled).

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeWedge.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kSide = 20.0;
constexpr double kPad = 10.0;
constexpr double kRadius = 3.0;
const double kLean = 15.0 * kPi / 180.0;
// What the two rounded wedges together hold more than each rounded by
// itself on its own side of the crease (integrated by sections, mm3).
constexpr double kFilled = 0.0105;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

// (The pad a wedge along z: its sides planes. A loft of its outlines has
// flat sides on B-spline surfaces, whose corner stays the kernel's.)
TopoDS_Shape block_with_pad() {
  const TopoDS_Shape block =
      BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, -kSide), gp_Pnt(kSide, kSide, 0.0)).Shape();
  const double out = kPad * std::tan(kLean);
  // The wedge's own y runs along z, its x along y and its z along x.
  const gp_Ax2 axes(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0));
  const TopoDS_Shape pad =
      BRepPrimAPI_MakeWedge(axes, kSide, kPad, kSide, -out, -out, kSide + out, kSide + out).Shape();
  return BRepAlgoAPI_Fuse(block, pad).Shape();
}

gp_Pnt middle_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

// The names of the edges whose middle is one of the points.
std::vector<std::string> edges_at(const Shape& body, const std::vector<gp_Pnt>& points) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const gp_Pnt middle = middle_of(body.edge(e));
    if (std::any_of(points.begin(), points.end(), [&middle](const gp_Pnt& p) { return p.Distance(middle) < 1e-6; })) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

bool named(const Shape& body, int face, const std::string& start) {
  const NameList& names = body.face_names(face);
  return std::any_of(names.begin(), names.end(), [&start](const std::string& n) { return n.rfind(start, 0) == 0; });
}

void test_roundings_meet_over_a_crease() {
  const ShapePtr body = import_body(block_with_pad(), "F1", 0);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(body->face_count() == 10);
  for (int f = 0; f < body->face_count(); ++f) {
    CHECK(BRepAdaptor_Surface(body->face(f), false).GetType() == GeomAbs_Plane);
  }
  const double half_out = 0.5 * kPad * std::tan(kLean);
  const std::vector<std::string> edges =
      edges_at(*body, {gp_Pnt(kSide, kSide, -0.5 * kSide), gp_Pnt(kSide + half_out, kSide + half_out, 0.5 * kPad)});
  CHECK(edges.size() == 2);
  if (edges.size() != 2) {
    return;
  }
  const ShapePtr rounded = fillet("F2", *body, edges, kRadius);
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  int corners = 0;
  int cylinders = 0;
  for (int f = 0; f < rounded->face_count(); ++f) {
    corners += named(*rounded, f, "F2:corner(") ? 1 : 0;
    cylinders += named(*rounded, f, "F2:fillet(") ? 1 : 0;
  }
  // The edge between the two roundings, and the short arcs beside it.
  // (The one may come in two pieces, where a cylinder's seam lies on it.)
  int meeting = 0;
  double met = 0.0;
  int arcs = 0;
  double off = 0.0;
  for (int e = 0; e < rounded->edge_count(); ++e) {
    const std::array<int, 2> faces = rounded->edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0) {
      continue;
    }
    const bool first = named(*rounded, faces[0], "F2:fillet(");
    const bool second = named(*rounded, faces[1], "F2:fillet(");
    const BRepAdaptor_Curve curve(rounded->edge(e));
    if (first && second) {
      ++meeting;
      met += GCPnts_AbscissaPoint::Length(curve);
      for (const int f : faces) {
        const BRepAdaptor_Surface surface(rounded->face(f), false);
        CHECK(surface.GetType() == GeomAbs_Cylinder);
        if (surface.GetType() != GeomAbs_Cylinder) {
          continue;
        }
        const gp_Lin axis(surface.Cylinder().Axis());
        for (int k = 0; k <= 8; ++k) {
          const gp_Pnt p = curve.Value(curve.FirstParameter() +
                                       (curve.LastParameter() - curve.FirstParameter()) * k / 8.0);
          off = std::max(off, std::abs(axis.Distance(p) - kRadius));
        }
      }
    } else if ((first || second) && std::abs(middle_of(rounded->edge(e)).Z()) < 0.1 &&
               GCPnts_AbscissaPoint::Length(curve) < 1.0) {
      ++arcs;
    }
  }
  // Each edge's rounding: the section between the faces' angle and the
  // circle, times the edge's length.
  const double taken = volume_of(body->occt()) - volume_of(rounded->occt());
  const double angle = kPi - std::acos(std::pow(std::sin(kLean), 2));
  const double upper = kRadius * kRadius * (1.0 / std::tan(0.5 * angle) - 0.5 * (kPi - angle)) * kPad *
                       std::sqrt(1.0 + 2.0 * std::pow(std::tan(kLean), 2));
  const double lower = kRadius * kRadius * (1.0 - 0.25 * kPi) * kSide;
  std::printf("  rounded: %d faces, %d roundings, %d patches, %d edges between them (%.4f long, %.2g off a cylinder), "
              "%d arcs, taken %.4f (the two edges' %.4f)\n",
              rounded->face_count(), cylinders, corners, meeting, met, off, arcs, taken, upper + lower);
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  CHECK(corners == 0);
  CHECK(cylinders == 2);
  CHECK(rounded->face_count() == 12);
  CHECK(meeting == 1 || meeting == 2);
  // (As long as on the design this was found on, 4.595 there with 3.048.)
  CHECK(std::abs(met - 4.595 * kRadius / 3.048) <= 0.01);
  CHECK(off <= 1e-5);
  CHECK(arcs == 2);
  CHECK(std::abs(taken - (upper + lower - kFilled)) <= 0.003);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_crease_mitre) {
  test::guarded("test_roundings_meet_over_a_crease", test::test_roundings_meet_over_a_crease);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all checks passed\n");
  return 0;
}
