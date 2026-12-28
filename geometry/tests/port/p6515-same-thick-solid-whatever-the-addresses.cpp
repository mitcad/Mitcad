// SPDX-License-Identifier: MIT
// Port patch 6515 (mitcad#6515, follow-up of mitcad#6437): the same body gives
// the same thick solid where a removed face is met only tangentially or has
// steps, and the same offset of a planar body with complete intersection,
// whatever the addresses of its faces and edges in memory.
//
// Maps of shapes give their keys in the order of the keys' addresses, which
// differ from run to run. Copies of one body, all kept, have other addresses
// each, so offsets of them in one process differ as those of several runs do
// (port test 6437). Here twelve copies of each body give one result: the same
// faces and edges at the same places (in whatever order the result lists
// them), valid and of the right volume. The bodies:
// - port test 4166's block, its top edges rounded 4, with a notch across a
//   rounded edge, 2 inside with the top removed, sharp joins: the top is met
//   only tangentially, and the offsets of the notch's three walls cross it.
//   With the back wall at y 17.6 and at 17.0, as there;
// - planar prisms of OCCT's own offset tests (offset/shape_type_i_c I4,
//   I5 and O8), outside, sharp joins with complete intersection: faces of
//   their notches vanish within the offset.
//
// No body is known whose result the order changed at the places of this
// patch: the test guards them, and is not one that fails without it.

#include <cmath>
#include <cstdio>
#include <functional>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepGProp.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr int kCopies = 12;

// How a body is offset: with the one face `removed` is true for left out (a
// thick solid), or whole when that is empty.
struct Offset {
  double value;
  double tolerance;
  bool complete;
  GeomAbs_JoinType join;
  std::function<bool(const TopoDS_Face&)> removed;
};

// Whether a face lies in the plane z = `z`.
std::function<bool(const TopoDS_Face&)> plane_at(double z) {
  return [z](const TopoDS_Face& face) {
    const BRepAdaptor_Surface surface(face);
    return surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 0.5 &&
           std::abs(surface.Plane().Location().Z() - z) < 1e-6;
  };
}

// A face or an edge of a result: its centre, and its area or length.
struct Place {
  gp_Pnt centre;
  double size;
};

std::vector<Place> places_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  std::vector<Place> places;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(shape, kind, all);
  for (int i = 1; i <= all.Extent(); ++i) {
    if (kind == TopAbs_EDGE && BRep_Tool::Degenerated(TopoDS::Edge(all(i)))) {
      continue;
    }
    GProp_GProps props;
    if (kind == TopAbs_FACE) {
      BRepGProp::SurfaceProperties(all(i), props);
    } else {
      BRepGProp::LinearProperties(all(i), props);
    }
    places.push_back({props.CentreOfMass(), props.Mass()});
  }
  return places;
}

// Whether each place of `a` is one of `b`, each of those taken once.
bool same(const std::vector<Place>& a, std::vector<Place> b) {
  if (a.size() != b.size()) {
    return false;
  }
  for (const Place& place : a) {
    bool found = false;
    for (size_t i = 0; i < b.size() && !found; ++i) {
      if (place.centre.Distance(b[i].centre) < 1e-4 && std::abs(place.size - b[i].size) < 1e-4) {
        b[i] = b.back();
        b.pop_back();
        found = true;
      }
    }
    if (!found) {
      return false;
    }
  }
  return true;
}

// The body offset; null where it is not done.
TopoDS_Shape offset_of(const TopoDS_Shape& body, const Offset& offset) {
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(body, offset.value, offset.tolerance, BRepOffset_Skin, offset.complete, false, offset.join);
    if (!offset.removed) {
      maker.MakeOffsetShape();
    } else {
      int removed = 0;
      for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
        const TopoDS_Face& face = TopoDS::Face(f.Current());
        if (offset.removed(face)) {
          maker.AddFace(face);
          ++removed;
        }
      }
      CHECK(removed == 1);
      maker.MakeThickSolid();
    }
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the offset raised '%s'\n", failure.what());
    return TopoDS_Shape();
  }
  return maker.IsDone() ? maker.Shape() : TopoDS_Shape();
}

// Copies of the body, none given back before the last is made, each offset:
// one result, valid and of the volume `expected` (within `relative` of it).
void check_one_result(const char* what, const TopoDS_Shape& body, const Offset& offset, double expected,
                      double relative) {
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  std::vector<TopoDS_Shape> copies;
  for (int i = 0; i < kCopies; ++i) {
    copies.push_back(BRepBuilderAPI_Copy(body).Shape());
  }
  std::vector<Place> faces, edges;
  int others = 0;
  for (int i = 0; i < kCopies; ++i) {
    const TopoDS_Shape made = offset_of(copies[i], offset);
    if (made.IsNull()) {
      std::fprintf(stderr, "%s: copy %d not done\n", what, i + 1);
      CHECK(!made.IsNull());
      return;
    }
    if (i == 0) {
      faces = places_of(made, TopAbs_FACE);
      edges = places_of(made, TopAbs_EDGE);
      const double volume = std::abs(port::volume_of(made));
      std::printf("%s: %zu faces, %zu edges, %.6f mm3 (expected %.6f)\n", what, faces.size(), edges.size(), volume,
                  expected);
      CHECK(port::valid(made));
      CHECK(std::abs(volume - expected) <= relative * expected);
    } else if (!same(faces, places_of(made, TopAbs_FACE)) || !same(edges, places_of(made, TopAbs_EDGE))) {
      ++others;
    }
  }
  if (others > 0) {
    std::fprintf(stderr, "%s: %d of %d copies gave another result than the first\n", what, others, kCopies);
  }
  CHECK(others == 0);
}

// The body with its edges in the plane z = 25 rounded 4.
TopoDS_Shape rounded_top(const TopoDS_Shape& body) {
  return port::rounded(
      body, port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z() - 25.0) < 1e-6; }), 4.0);
}

void test_top_met_only_tangentially_sharp() {
  const Offset inside = {-2.0, 1e-6, false, GeomAbs_Intersection, plane_at(25.0)};
  const TopoDS_Shape plain = rounded_top(BRepPrimAPI_MakeBox(gp_Pnt(-30, -20, 0), 60, 40, 25).Shape());
  CHECK(!plain.IsNull());
  if (plain.IsNull()) {
    return;
  }
  // The notch, 4.8 wide and 12.5 deep, by its back wall's y, with the volume
  // of the wall worked out in port test 4166.
  const auto check_notched = [&](const char* what, double back, double expected) {
    const TopoDS_Shape cut =
        BRepAlgoAPI_Cut(plain, BRepPrimAPI_MakeBox(gp_Pnt(-2.4, back, 12.5), 4.8, 22.4 - back, 12.5).Shape()).Shape();
    const TopExp_Explorer solid(cut, TopAbs_SOLID);
    CHECK(solid.More());
    if (solid.More()) {
      check_one_result(what, solid.Current(), inside, expected, 1e-6);
    }
  };
  check_notched("the notched block, back wall 17.6", 17.6, 13963.823387);
  check_notched("the notched block, back wall 17.0", 17.0, 14005.021549);
}

// The outline (x, z pairs) in the plane y = 0 extruded along y.
TopoDS_Shape prism_of(const std::vector<double>& outline, double depth) {
  BRepBuilderAPI_MakePolygon polygon;
  for (size_t i = 0; i + 1 < outline.size(); i += 2) {
    polygon.Add(gp_Pnt(outline[i], 0.0, outline[i + 1]));
  }
  polygon.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(polygon.Wire()).Face(), gp_Vec(0.0, depth, 0.0)).Shape();
}

void test_planar_bodies_with_complete_intersection() {
  // A bar wider at the top, 5 deep, with a notch in the top whose mouth is
  // narrower than its floor: 1 wide at z 3 and 3 at z 1. Offset by d its
  // section is the bar's without the notch, z -d to 3 + d and
  // 5 + 4 z / 3 + 2 d sqrt(13) / 3 wide there, less the triangle left of the
  // notch behind its closed mouth, its base and height 3 - d - d sqrt(5)
  // (nothing left at 1.2).
  const TopoDS_Shape bar = prism_of({0, 0, 5, 0, 7, 3, 3, 3, 4, 1, 1, 1, 2, 3, -2, 3}, 5.0);
  const double left = 2.4 - 0.6 * std::sqrt(5.0);
  check_one_result("the undercut notch, 0.6", bar, {0.6, 1e-7, true, GeomAbs_Intersection, {}},
                   6.2 * (4.2 * (5.0 + 0.4 * std::sqrt(13.0)) + 8.4 - 0.5 * left * left), 1e-6);
  check_one_result("the undercut notch, 1.2", bar, {1.2, 1e-7, true, GeomAbs_Intersection, {}},
                   7.4 * (5.4 * (5.0 + 0.8 * std::sqrt(13.0)) + 10.8), 1e-6);
  // A block 10 deep, 5 high and from x 6 on 7, with a pointed slot between
  // the two heights. Offset by 3 the slot is gone: a section of 16 x 11 with
  // 10 x 2 on it, 16 deep.
  const TopoDS_Shape block = prism_of({0, 0, 10, 0, 10, 7, 6, 7, 6, 3, 5, 5, 0, 5}, 10.0);
  check_one_result("the pointed slot, 3", block, {3.0, 1e-7, true, GeomAbs_Intersection, {}},
                   16.0 * (16.0 * 11.0 + 10.0 * 2.0), 1e-6);
}

} // namespace

MITCAD_PORT_TEST("6515", test_top_met_only_tangentially_sharp);
MITCAD_PORT_TEST("6515", test_planar_bodies_with_complete_intersection);
