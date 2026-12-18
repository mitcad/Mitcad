// SPDX-License-Identifier: MIT
// A chamfer of a top's edges, Tangent Chain off, where a notch's sides run
// on smoothly past the top into the edges between the notch's walls and the
// rim's rounding (mitcad#3780): a cylinder of radius 60, 240 high, its
// top's rim rounded 6, a square notch 14 wide and 60 deep with its back at
// y = 46, the rim's edge and the notch's sides chamfered 2 across the top
// and 1 down (reference face the top). The geometry kernel's contours stop
// at the sides' ends (port patch 3780), and at the vertex on the rounding's
// tangent edge the side's bevel and the rim's meet: one valid solid with a
// chamfer face of each side and the rim's faces named as the rim's bevel
// alone names them, the volume taken away exactly the rim's bevel alone
// less, past the notch's back, the region above each side's bevel plane.
// The rim's bevel, walked by the kernel in two pieces at the seam, comes
// out as two faces on one cone (mitcad#4927).

#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cone.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::ChamferSet;
using mitcad::geometry::ChamferType;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

constexpr double kRadius = 60.0;
constexpr double kHeight = 240.0;
constexpr double kRound = 6.0;
constexpr double kHalf = 7.0;  // the notch's half width
constexpr double kBack = 46.0; // the notch's back
constexpr double kAcross = 2.0;
constexpr double kDown = 1.0;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

int solids_of(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// Faces of the shape with a name that starts with `prefix`.
int faces_named(const Shape& shape, const std::string& prefix) {
  int n = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.compare(0, prefix.size(), prefix) == 0) {
        ++n;
        break;
      }
    }
  }
  return n;
}

// The notched body: the cylinder with its top's rim rounded, then the notch.
TopoDS_Shape notched() {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(gp_Ax2(gp::Origin(), gp::DZ()), kRadius, kHeight).Shape();
  BRepFilletAPI_MakeFillet rim(cylinder);
  for (TopExp_Explorer it(cylinder, TopAbs_EDGE); it.More(); it.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(it.Current()));
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::abs(middle.Z() - kHeight) < 1e-6 && rim.Contour(TopoDS::Edge(it.Current())) == 0) {
      rim.Add(kRound, TopoDS::Edge(it.Current()));
    }
  }
  rim.Build();
  if (!rim.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-kHalf, kBack, 180.0), 2.0 * kHalf, 14.0, 60.0).Shape();
  return BRepAlgoAPI_Cut(rim.Shape(), notch).Shape();
}

// The name of the body's planar face at the top.
std::string top_face(const Shape& body) {
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z() - kHeight) < 1e-6 &&
        std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - 1e-9 && !body.face_names(f).empty()) {
      return body.face_names(f).front();
    }
  }
  return std::string();
}

// The names of the top's edges: the rim's arcs (`arcs`) or the notch's
// sides, by their middle points.
std::vector<std::string> top_edges(const Shape& body, bool arcs) {
  std::vector<std::string> names;
  for (int i = 0; i < body.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(body.edge(i));
    const gp_Pnt m = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::abs(m.Z() - kHeight) > 1e-6) {
      continue;
    }
    const bool arc = std::abs(std::hypot(m.X(), m.Y()) - (kRadius - kRound)) < 1e-3;
    const bool side = !arc && std::abs(std::abs(m.X()) - kHalf) < 1e-6;
    if ((arcs && arc) || (!arcs && side)) {
      names.push_back(body.edge_name(i));
    }
  }
  return names;
}

// The region above a side's bevel plane, on the side's side of its wall,
// past the notch's back (sign: +1 for the side at x = 7).
TopoDS_Shape wedge(double sign) {
  const double x0 = sign * kHalf, x1 = sign * (kHalf + kAcross), x2 = sign * (kHalf + kAcross + 40.0 * kAcross / kDown);
  BRepBuilderAPI_MakePolygon section(gp_Pnt(x0, kBack, kHeight - kDown), gp_Pnt(x1, kBack, kHeight),
                                     gp_Pnt(x2, kBack, kHeight + 40.0), gp_Pnt(x0, kBack, kHeight + 40.0), true);
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(section.Wire()).Face(), gp_Vec(0.0, 40.0, 0.0)).Shape();
}

ChamferSet set_of(const std::vector<std::string>& edges, const std::string& top) {
  ChamferSet set;
  set.edges = edges;
  set.spec.type = ChamferType::TwoDistances;
  set.spec.distance = kAcross;
  set.spec.distance2 = kDown;
  set.spec.reference_face = top;
  set.tangent_chain = false;
  return set;
}

void test_rim_and_sides_without_their_chain() {
  const TopoDS_Shape shape = notched();
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    return;
  }
  const ShapePtr body = import_body(shape, "F1", 0);
  const std::string top = top_face(*body);
  const std::vector<std::string> arcs = top_edges(*body, true);
  const std::vector<std::string> sides = top_edges(*body, false);
  CHECK(!top.empty());
  CHECK(arcs.size() == 2); // (split at the cylinder's seam)
  CHECK(sides.size() == 2);
  ShapePtr rim;
  ShapePtr result;
  try {
    rim = mitcad::geometry::chamfer("F4", *body, std::vector<ChamferSet>{set_of(arcs, top)});
    std::vector<std::string> all = arcs;
    all.insert(all.end(), sides.begin(), sides.end());
    result = mitcad::geometry::chamfer("F4", *body, std::vector<ChamferSet>{set_of(all, top)});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the chamfer failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(mitcad::geometry::detail::is_valid(result->occt()));
  CHECK(solids_of(result->occt()) == 1);
  // The rim's bevel is named as the rim's bevel alone names it: the two
  // arcs (split at the seam) are one contour, whose two pieces carry the
  // contour's first arc's name (#0 and #1) and none the other's. Where a
  // name differs, the faces' names of the feature in both results, for the
  // log.
  bool named = true;
  int rim_faces = 0;
  for (const std::string& edge : arcs) {
    const int here = faces_named(*result, "F4:chamfer(" + edge + ")");
    const int alone = faces_named(*rim, "F4:chamfer(" + edge + ")");
    std::fprintf(stderr, "arc %s: %d faces named after it (rim alone: %d)\n", edge.c_str(), here, alone);
    named = named && here == alone;
    rim_faces += here;
    CHECK(here == alone);
  }
  CHECK(rim_faces == 2);
  // The rim's bevel between the top and the rounding is a cone about the
  // cylinder's axis; the kernel walked it in two pieces at the seam
  // (B-splines). Both pieces come out on one cone, still two faces with
  // the names above (mitcad#4927): their apexes within 1e-6 mm and their
  // semi-angles within 1e-9 rad of each other (one surface to the join of
  // faces on one surface, which leaves them apart).
  std::vector<gp_Cone> cones;
  for (int f = 0; f < result->face_count(); ++f) {
    bool piece = false;
    for (const std::string& name : result->face_names(f)) {
      for (const std::string& edge : arcs) {
        const std::string prefix = "F4:chamfer(" + edge + ")";
        piece = piece || name.compare(0, prefix.size(), prefix) == 0;
      }
    }
    if (!piece) {
      continue;
    }
    const BRepAdaptor_Surface surface(result->face(f));
    std::fprintf(stderr, "rim bevel piece %d: surface type %d\n", f, static_cast<int>(surface.GetType()));
    CHECK(surface.GetType() == GeomAbs_Cone);
    if (surface.GetType() != GeomAbs_Cone) {
      continue;
    }
    const gp_Cone cone = surface.Cone();
    std::fprintf(stderr, "rim bevel piece %d: apex %.9f %.9f %.9f, semi-angle %.12f\n", f, cone.Apex().X(),
                 cone.Apex().Y(), cone.Apex().Z(), cone.SemiAngle());
    CHECK(cone.Axis().Direction().IsParallel(gp::DZ(), 1e-6));
    CHECK(gp_Lin(cone.Axis()).Distance(gp::Origin()) < 1e-6);
    cones.push_back(cone);
  }
  CHECK(cones.size() == 2);
  if (cones.size() == 2) {
    CHECK(cones[0].Apex().Distance(cones[1].Apex()) < 1e-6);
    CHECK(std::abs(std::abs(cones[0].SemiAngle()) - std::abs(cones[1].SemiAngle())) < 1e-9);
  }
  for (const std::string& edge : sides) {
    std::fprintf(stderr, "side %s: %d faces named after it\n", edge.c_str(),
                 faces_named(*result, "F4:chamfer(" + edge + ")"));
    named = named && faces_named(*result, "F4:chamfer(" + edge + ")") == 1;
    CHECK(faces_named(*result, "F4:chamfer(" + edge + ")") == 1);
  }
  if (!named) {
    for (const auto& [what, dumped] : {std::pair<const char*, const Shape*>{"result", result.get()},
                                       std::pair<const char*, const Shape*>{"rim alone", rim.get()}}) {
      for (int f = 0; f < dumped->face_count(); ++f) {
        std::string names;
        for (const std::string& name : dumped->face_names(f)) {
          names += " " + name;
        }
        if (names.find("F4:") != std::string::npos) {
          std::fprintf(stderr, "%s face %d:%s\n", what, f, names.c_str());
        }
      }
    }
  }
  // The rim's bevel alone less the sides' wedges.
  const TopoDS_Shape exact = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(rim->occt(), wedge(1.0)).Shape(), wedge(-1.0)).Shape();
  const double volume = volume_of(body->occt());
  const double taken = volume - volume_of(result->occt());
  const double want = volume - volume_of(exact);
  std::fprintf(stderr, "taken %.6f, exact %.6f\n", taken, want);
  CHECK(std::abs(taken - want) <= 1e-4 * want);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_selected_end_beside_rounded_rim) {
  test::guarded("test_rim_and_sides_without_their_chain", test::test_rim_and_sides_without_their_chain);
  if (test::failures == 0) {
    std::puts("test_chamfer_selected_end_beside_rounded_rim: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
