// SPDX-License-Identifier: MIT
// The join of faces on one surface (join_same_surfaces) joins the two
// halves of a full round on a lip round an axis (mitcad#5255). A ring's
// lip 1 thick, its end rounded with 0.5 along both its edges, is used up:
// the geometry kernel builds two quarter tori of one axis, each closed
// round the axis (its seam), meeting along the circle in the middle of the
// lip's end, where the bodies the files store have one half torus. That
// circle is the torus's outer equator, where its parameter round the tube
// starts again: OCCT's merge left the two apart, also with the closed
// faces cut in two first, and an imported ring kept 10 faces against the
// file's 9. The band join (joined_bands) now takes such pieces on a torus
// as it takes those on a cylinder: one face made from the two rims, its
// seam put in by the healing.
//
// The ring is a profile revolved a whole turn round z: a wall from radius
// 15 to 20 and 10 high with a lip out to 21.5 between heights 4.5 and 5.5,
// its end two quarter circles of radius 0.5 about (21, 5) that meet at
// (21.5, 5), each revolved into a quarter torus. Both named as pieces of
// one fillet: joined into one torus face holding both names, its area
// theirs, valid, the volume the same, one face fewer. And the same with
// the lip reaching inwards from the wall, its end at the torus's inner
// equator.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

using namespace mitcad::geometry;

namespace {

constexpr double kRadius = 0.5;  // the full round's, half the lip's thickness
constexpr double kMiddle = 5.0;  // the lip's middle height
constexpr double kInner = 15.0;  // the wall's radii
constexpr double kOuter = 20.0;
constexpr double kHigh = 10.0;   // the wall's height
constexpr double kReach = 1.5;   // how far the lip reaches out of the wall

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

gp_Pnt centre(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

bool on_torus(const TopoDS_Shape& face) {
  return BRepAdaptor_Surface(TopoDS::Face(face)).GetType() == GeomAbs_Torus;
}

// A point of the profile (in the plane y = 0) at radius r and height z.
gp_Pnt at(double r, double z) {
  return gp_Pnt(r, 0.0, z);
}

// The ring with its lip reaching out of the wall's outer side, or with
// `inwards` out of its inner side. The quarter tori are named
// F9:fillet(E{R:lip|R:under}) and F9:fillet(E{R:lip|R:over}), the other
// faces R:f<k>.
ShapePtr ring(bool inwards) {
  const double s = std::sqrt(0.5);
  // (The wall's side the lip leaves, the side it reaches to, and the way.)
  const double way = inwards ? -1.0 : 1.0;
  const double side = inwards ? kInner : kOuter;
  const double centre_r = side + way * (kReach - kRadius);
  const double tip = side + way * kReach;
  const double low = kMiddle - kRadius;
  const double high = kMiddle + kRadius;
  BRepBuilderAPI_MakeWire profile;
  const auto line = [&profile](const gp_Pnt& a, const gp_Pnt& b) {
    profile.Add(BRepBuilderAPI_MakeEdge(a, b).Edge());
  };
  const auto arc = [&profile](const gp_Pnt& a, const gp_Pnt& m, const gp_Pnt& b) {
    const occ::handle<Geom_TrimmedCurve> curve = GC_MakeArcOfCircle(a, m, b).Value();
    profile.Add(BRepBuilderAPI_MakeEdge(curve).Edge());
  };
  // (Round the profile: the wall's foot, the side the lip leaves up to
  // the lip, the lip's underside, its end's two quarter circles, its top,
  // the side on up, the wall's top, its other side down.)
  const double other = inwards ? kOuter : kInner;
  line(at(other, 0.0), at(side, 0.0));
  line(at(side, 0.0), at(side, low));
  line(at(side, low), at(centre_r, low));
  arc(at(centre_r, low), at(centre_r + way * kRadius * s, kMiddle - kRadius * s), at(tip, kMiddle));
  arc(at(tip, kMiddle), at(centre_r + way * kRadius * s, kMiddle + kRadius * s), at(centre_r, high));
  line(at(centre_r, high), at(side, high));
  line(at(side, high), at(side, kHigh));
  line(at(side, kHigh), at(other, kHigh));
  line(at(other, kHigh), at(other, 0.0));
  CHECK(profile.IsDone());
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(profile.Wire(), true).Face();
  BRepPrimAPI_MakeRevol revolve(section, gp_Ax1(gp::Origin(), gp::DZ()));
  CHECK(revolve.IsDone());
  const TopoDS_Shape body = revolve.Shape();
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    std::string name = "R:f" + std::to_string(k++);
    if (on_torus(it.Current())) {
      name = centre(it.Current()).Z() < kMiddle ? "F9:fillet(E{R:lip|R:under})" : "F9:fillet(E{R:lip|R:over})";
    }
    names.push_back({it.Current(), {name}});
  }
  return std::make_shared<Shape>(body, names);
}

std::vector<int> tori(const Shape& shape) {
  std::vector<int> out;
  for (int f = 0; f < shape.face_count(); ++f) {
    if (on_torus(shape.face(f))) {
      out.push_back(f);
    }
  }
  return out;
}

bool holds(const Shape& shape, int face, const std::string& name) {
  const NameList& names = shape.face_names(face);
  return std::find(names.begin(), names.end(), name) != names.end();
}

void check_joined(bool inwards) {
  std::printf("a full round's halves on a lip reaching %s\n", inwards ? "inwards" : "outwards");
  const ShapePtr body = ring(inwards);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const std::vector<int> pieces = tori(*body);
  CHECK(pieces.size() == 2);
  if (pieces.size() != 2) {
    return;
  }
  const double pieces_area = area_of(body->face(pieces[0])) + area_of(body->face(pieces[1]));
  const double before = volume_of(body->occt());
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  CHECK(joined->face_count() == body->face_count() - 1);
  const std::vector<int> round = tori(*joined);
  CHECK(round.size() == 1);
  if (round.size() != 1) {
    return;
  }
  CHECK(holds(*joined, round.front(), "F9:fillet(E{R:lip|R:under})"));
  CHECK(holds(*joined, round.front(), "F9:fillet(E{R:lip|R:over})"));
  CHECK_NEAR(area_of(joined->face(round.front())), pieces_area);
  CHECK_NEAR(volume_of(joined->occt()), before);
}

} // namespace

MITCAD_BUNDLED_TEST(join_full_round_ring) {
  check_joined(false);
  check_joined(true);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("test_join_full_round_ring: all checks passed\n");
  return 0;
}
