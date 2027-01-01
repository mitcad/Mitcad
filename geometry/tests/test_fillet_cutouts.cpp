// SPDX-License-Identifier: MIT
// Roundings that run over cut-outs or protrusions of their faces
// (mitcad#311): a pole of radius 35.1 under a flange bevelled at 45
// degrees, ten flats cut into the pole whose tops lie 0.3 below the edge
// between the bevel and the pole. A rounding of that edge with radius 0.9
// touches the pole 0.373 below the edge (r tan 22.5 degrees), over each
// flat below its top: OCCT's rolling ball failed there. The bodies stored in
// .f3d files keep the rounding on the pole's surface across the flats, one
// torus round the whole edge, trimmed by the flats' tops, which grow out to
// meet it: the rounding of the pole without the flats, with the flats cut
// from it afterwards. With the port's patches 0500 and 0501 (mitcad#237)
// OCCT builds that itself. The same with lugs standing out of a face, which
// the dressup builds with the lugs cleared and joined again; also a rib with a
// rounded end, which lies on no one side of its end's cylinders (mitcad#8056).

#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Poly_Triangulation.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax1.hxx>
#include <gp_Trsf.hxx>

#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr int kFlats = 10;
constexpr double kPole = 35.1;   // the pole's radius
constexpr double kEdge = 1.1;    // the height of the edge rounded
constexpr double kTop = 0.8;     // the flats' tops
constexpr double kFlat = 33.645; // the flats' distance from the axis

// The pole with its bevelled flange: a revolved section.
TopoDS_Shape pole() {
  BRepBuilderAPI_MakePolygon section;
  section.Add(gp_Pnt(0, 0, -3));
  section.Add(gp_Pnt(kPole, 0, -3));
  section.Add(gp_Pnt(kPole, 0, kEdge));
  section.Add(gp_Pnt(kPole + 0.5, 0, kEdge + 0.5));
  section.Add(gp_Pnt(0, 0, kEdge + 0.5));
  section.Close();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(section.Wire()).Face();
  return BRepPrimAPI_MakeRevol(face, gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1))).Shape();
}

// The flats cut from a shape: chords of the pole from the bottom to kTop.
TopoDS_Shape without_flats(TopoDS_Shape shape) {
  for (int k = 0; k < kFlats; ++k) {
    const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(kFlat, -12, -2.66), gp_Pnt(40, 12, kTop)).Shape();
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 2.0 * kPi * (k + 0.5) / kFlats);
    shape = BRepAlgoAPI_Cut(shape, BRepBuilderAPI_Transform(box, turn).Shape()).Shape();
  }
  return shape;
}

// The edge between the bevel (a cone) and the pole (a cylinder).
TopoDS_Edge bevel_edge(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    const NCollection_List<TopoDS_Shape>& faces = faces_of(i);
    if (faces.Extent() != 2) {
      continue;
    }
    const GeomAbs_SurfaceType a = BRepAdaptor_Surface(TopoDS::Face(faces.First())).GetType();
    const GeomAbs_SurfaceType b = BRepAdaptor_Surface(TopoDS::Face(faces.Last())).GetType();
    if ((a == GeomAbs_Cone && b == GeomAbs_Cylinder) || (a == GeomAbs_Cylinder && b == GeomAbs_Cone)) {
      return TopoDS::Edge(faces_of.FindKey(i));
    }
  }
  return TopoDS_Edge();
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The body with its faces named as an imported body's.
ShapePtr named(const TopoDS_Shape& shape) {
  std::vector<Shape::NamedFace> faces;
  int k = 0;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    faces.push_back({ex.Current(), {"F1:import(" + std::to_string(++k) + ")"}});
  }
  return std::make_shared<Shape>(shape, faces);
}

TopoDS_Shape unify(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain merge(shape);
  merge.Build();
  return merge.Shape();
}

std::string edge_name(const Shape& body, const TopoDS_Edge& edge) { return body.edge_name(body.edge_index(edge)); }

void test_rounding_over_flats_is_the_poles_with_the_flats_cut_again() {
  const ShapePtr body = named(without_flats(pole()));
  const std::string bevel = edge_name(*body, bevel_edge(body->occt()));
  CHECK(!bevel.empty());
  const ShapePtr rounded = fillet("F2", *body, {bevel}, 0.9);
  CHECK(detail::is_valid(rounded->occt()));
  // The geometry kernel builds it itself (port patches 0500 and 0501,
  // mitcad#237: the torus cut round each flat), with no note.
  CHECK(rounded->notes().empty());
  // The pole rounded without the flats, the flats cut from it after.
  const TopoDS_Shape plain = pole();
  BRepFilletAPI_MakeFillet whole(plain);
  whole.Add(0.9, bevel_edge(plain));
  whole.Build();
  CHECK(whole.IsDone());
  const TopoDS_Shape expected = without_flats(whole.Shape());
  CHECK(std::abs(volume_of(rounded->occt()) - volume_of(expected)) < 1.0e-6 * volume_of(expected));
  int faces = 0;
  for (TopExp_Explorer ex(expected, TopAbs_FACE); ex.More(); ex.Next()) {
    ++faces;
  }
  CHECK(rounded->face_count() == faces);
  // One torus round the whole edge, the flats' tops grown out to it and
  // named as before.
  CHECK(faces_named(*rounded, "F2:fillet(" + bevel + ")") == 1);
  int unnamed = 0;
  for (int f = 0; f < rounded->face_count(); ++f) {
    unnamed += rounded->face_names(f).empty() ? 1 : 0;
  }
  CHECK(unnamed == 0);
}

// The other way round, as in the design the case comes from (a bore with
// lugs standing into it): a wall whose face is bevelled at its top edge,
// two lugs standing out of the face up to 0.3 below the bevel's edge. The
// rounding of the (convex) edge with radius 0.9 touches the face 0.373 below
// the edge, over each lug's top: the bodies stored in .f3d files round the
// face as if the lugs were not there and keep the lugs, their tops grown
// out to the rounding.
TopoDS_Shape wall() {
  BRepBuilderAPI_MakePolygon section;
  section.Add(gp_Pnt(0, 0, -3));
  section.Add(gp_Pnt(0, 20, -3));
  section.Add(gp_Pnt(0, 20, kEdge + 0.5));
  section.Add(gp_Pnt(0, 0.5, kEdge + 0.5));
  section.Add(gp_Pnt(0, 0, kEdge));
  section.Close();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(section.Wire()).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(60, 0, 0)).Shape();
}

// The lugs: blocks on the wall's face from the bottom to kTop, reaching
// into the wall (so that, joined to a rounded wall, they fill it up to
// their tops).
TopoDS_Shape with_lugs(const TopoDS_Shape& shape) {
  TopoDS_Shape joined = shape;
  for (const double x : {10.0, 35.0}) {
    joined = BRepAlgoAPI_Fuse(joined, BRepPrimAPI_MakeBox(gp_Pnt(x, -1.5, -3), gp_Pnt(x + 15, 1, kTop)).Shape())
                 .Shape();
  }
  return unify(joined);
}

// The edge between the wall's face (y = 0) and its bevel.
TopoDS_Edge wall_edge(const TopoDS_Shape& shape) {
  for (TopExp_Explorer ex(shape, TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
    const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    if (std::abs(a.Y()) < 1e-9 && std::abs(b.Y()) < 1e-9 && std::abs(a.Z() - kEdge) < 1e-9 &&
        std::abs(b.Z() - kEdge) < 1e-9) {
      return edge;
    }
  }
  return TopoDS_Edge();
}

void test_rounding_over_lugs_is_the_faces_with_the_lugs_joined_again() {
  const ShapePtr body = named(with_lugs(wall()));
  const std::string bevel = edge_name(*body, wall_edge(body->occt()));
  CHECK(!bevel.empty());
  const ShapePtr rounded = fillet("F2", *body, {bevel}, 0.9);
  CHECK(detail::is_valid(rounded->occt()));
  // (Built with the lugs cleared and put back: no note on how, mitcad#1327.)
  CHECK(rounded->notes().empty());
  // The face rounded without the lugs, the lugs joined to it after.
  const TopoDS_Shape plain = wall();
  BRepFilletAPI_MakeFillet whole(plain);
  whole.Add(0.9, wall_edge(plain));
  whole.Build();
  CHECK(whole.IsDone());
  const TopoDS_Shape expected = with_lugs(whole.Shape());
  CHECK(std::abs(volume_of(rounded->occt()) - volume_of(expected)) < 1.0e-6 * volume_of(expected));
  int faces = 0;
  for (TopExp_Explorer ex(expected, TopAbs_FACE); ex.More(); ex.Next()) {
    ++faces;
  }
  CHECK(rounded->face_count() == faces);
  CHECK(faces_named(*rounded, "F2:fillet(" + bevel + ")") == 1);
  int unnamed = 0;
  for (int f = 0; f < rounded->face_count(); ++f) {
    unnamed += rounded->face_names(f).empty() ? 1 : 0;
  }
  CHECK(unnamed == 0);
}

// A rib standing on a round plate (mitcad#8056): the plate of radius 36 and 4
// high, the rib 11.49 wide, its end 0.46 or 0.66 inside the plate's rim. A
// rounding of the rim with 1 touches the plate's top 1 inside the rim, under
// the rib's end: it is the plate's own, one torus all round, and the rib is
// kept, its sides grown down to it.
constexpr double kPlate = 36.0;
constexpr double kPlateTop = 4.0;
constexpr double kRibHalf = 5.746354247443805; // half the rib's width
constexpr double kRibEnd = 6.0;                // its end's roundings, wider than that half

// How far out along -X the rib's end lies.
double rib_tip(double back) { return -std::sqrt(kPlate * kPlate - kRibHalf * kRibHalf) + back; }

// The rib from z = `from` to `to`: its end square, or rounded, two arcs that
// meet on its middle line at the end's plane.
TopoDS_Shape rib(double tip, bool rounded, double from, double to) {
  const double across = kRibEnd - kRibHalf;
  const double centre = tip + std::sqrt(kRibEnd * kRibEnd - across * across);
  const double end = std::acos(across / kRibEnd);
  const auto on_arc = [&](double side, double turn) {
    return gp_Pnt(centre - kRibEnd * std::sin(turn), side * (kRibEnd * std::cos(turn) - across), from);
  };
  const gp_Pnt one(rounded ? centre : tip, kRibHalf, from);
  const gp_Pnt other(rounded ? centre : tip, -kRibHalf, from);
  const gp_Pnt back_one(-4, kRibHalf, from);
  const gp_Pnt back_other(-4, -kRibHalf, from);
  BRepBuilderAPI_MakeWire outline;
  outline.Add(BRepBuilderAPI_MakeEdge(back_one, one).Edge());
  if (rounded) {
    const gp_Pnt middle(tip, 0, from);
    outline.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(one, on_arc(1, 0.5 * end), middle).Value()).Edge());
    outline.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(middle, on_arc(-1, 0.5 * end), other).Value()).Edge());
  } else {
    outline.Add(BRepBuilderAPI_MakeEdge(one, other).Edge());
  }
  outline.Add(BRepBuilderAPI_MakeEdge(other, back_other).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(back_other, back_one).Edge());
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(0, 0, to - from)).Shape();
}

// A post behind the rib, joined to it from 0.2 above the plate on: the two are
// one piece of material with two feet, the post's far inside the rounding.
TopoDS_Shape post() {
  BRepBuilderAPI_MakePolygon profile;
  for (const auto& [x, z] : {std::pair(-4.5, 4.2), std::pair(-3.0, 4.2), std::pair(-3.0, 4.0), std::pair(0.0, 4.0),
                             std::pair(0.0, 18.0), std::pair(-4.5, 18.0)}) {
    profile.Add(gp_Pnt(x, -3, z));
  }
  profile.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile.Wire()).Face(), gp_Vec(0, 6, 0)).Shape();
}

// The names of the edges whose middle `is_one` takes.
template <class IsOne>
std::vector<std::string> edges_with_middle(const Shape& body, IsOne&& is_one) {
  std::vector<std::string> found;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (BRep_Tool::Degenerated(body.edge(e))) {
      continue;
    }
    const BRepAdaptor_Curve curve(body.edge(e));
    if (is_one(curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())))) {
      found.push_back(body.edge_name(e));
    }
  }
  return found;
}

// `body`'s rim rounded with 1 is the plate's rounding with the rib of `tip`,
// up to z = `top`, joined again, and the post `behind` it where there is one.
// Its vertices are narrower than `widest`.
void check_rim_under_rib(const Shape& body, double tip, double top, const TopoDS_Shape& behind = TopoDS_Shape(),
                         double widest = 1.0e-3) {
  const auto on_rim = [](const gp_Pnt& p) {
    return std::abs(p.Z() - kPlateTop) < 1e-6 && std::abs(std::hypot(p.X(), p.Y()) - kPlate) < 1e-6;
  };
  const std::vector<std::string> rim = edges_with_middle(body, on_rim);
  CHECK(rim.size() == 1 && !rim.front().empty());
  if (rim.size() != 1) {
    return;
  }
  const ShapePtr rounded = fillet("F3", body, rim, 1.0);
  CHECK(detail::is_valid(rounded->occt()));
  CHECK(rounded->notes().empty());
  const TopoDS_Shape plain = BRepPrimAPI_MakeCylinder(kPlate, kPlateTop).Shape();
  BRepFilletAPI_MakeFillet whole(plain);
  for (TopExp_Explorer ex(plain, TopAbs_EDGE); ex.More(); ex.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(ex.Current()));
    if (on_rim(curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())))) {
      whole.Add(1.0, TopoDS::Edge(ex.Current()));
      break;
    }
  }
  whole.Build();
  CHECK(whole.IsDone());
  TopoDS_Shape joined = BRepAlgoAPI_Fuse(whole.Shape(), rib(tip, true, 2.0, top)).Shape();
  if (!behind.IsNull()) {
    joined = BRepAlgoAPI_Fuse(joined, behind).Shape();
  }
  const TopoDS_Shape expected = unify(joined);
  int faces = 0;
  for (TopExp_Explorer ex(expected, TopAbs_FACE); ex.More(); ex.Next()) {
    ++faces;
  }
  const double volume = volume_of(rounded->occt());
  std::printf("rim under a rib, its tip at %.4f, %.4g high: %d faces of %d, volume %.6f of %.6f, tolerance %.3g\n", tip,
              top - kPlateTop, rounded->face_count(), faces, volume, volume_of(expected),
              BRep_Tool::MaxTolerance(rounded->occt(), TopAbs_VERTEX));
  CHECK(std::abs(volume - volume_of(expected)) < 1.0e-6 * volume_of(expected));
  CHECK(rounded->face_count() == faces);
  CHECK(faces_named(*rounded, "F3:fillet(" + rim.front() + ")") == 1);
  // Small also from a wide vertex on the plate: the rounding takes the plate's
  // top away there, and the rib's edges end on the rounding below it, where
  // nothing needs that width. (`widest`: a vertex elsewhere that needs more.)
  CHECK(BRep_Tool::MaxTolerance(rounded->occt(), TopAbs_VERTEX) < widest);
  CHECK(BRep_Tool::MaxTolerance(rounded->occt(), TopAbs_EDGE) < 1.0e-3);
  // (Last: the mesh is kept in the body.) The wall under the rib had none.
  const BRepMesh_IncrementalMesh mesh(rounded->occt(), 0.1);
  int without_triangles = 0;
  for (int f = 0; f < rounded->face_count(); ++f) {
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> triangles = BRep_Tool::Triangulation(rounded->face(f), location);
    if (triangles.IsNull() || triangles->NbTriangles() == 0) {
      std::printf("no triangles on face %d\n", f);
      ++without_triangles;
    }
  }
  CHECK(without_triangles == 0);
}

// The rib's end rounded as drawn: higher than the rounding reaches and lower,
// the arcs' corner 0.46 and 0.66 inside the rim.
void test_rim_under_a_ribs_rounded_end() {
  for (const double back : {0.0, 0.2}) {
    for (const double top : {17.0, 4.5}) {
      const TopoDS_Shape plate = BRepPrimAPI_MakeCylinder(kPlate, kPlateTop).Shape();
      const ShapePtr body = named(BRepAlgoAPI_Fuse(plate, rib(rib_tip(back), true, kPlateTop, top)).Shape());
      check_rim_under_rib(*body, rib_tip(back), top);
    }
  }
  const TopoDS_Shape plate = BRepPrimAPI_MakeCylinder(kPlate, kPlateTop).Shape();
  const TopoDS_Shape ribbed = BRepAlgoAPI_Fuse(plate, rib(rib_tip(0.0), true, kPlateTop, 17.0)).Shape();
  check_rim_under_rib(*named(BRepAlgoAPI_Fuse(ribbed, post()).Shape()), rib_tip(0.0), 17.0, post());
}

// The reported way: the rib's end square, its two upright edges rounded with 6,
// which meet on the end's middle line, then the rim. The kernel left the ends
// of those two roundings a vertex tolerance of 0.4 mm where their edges meet.
void test_rim_under_a_ribs_end_rounded_before() {
  const double tip = rib_tip(0.2);
  const TopoDS_Shape plate = BRepPrimAPI_MakeCylinder(kPlate, kPlateTop).Shape();
  const ShapePtr body = named(BRepAlgoAPI_Fuse(plate, rib(tip, false, kPlateTop, 17.0)).Shape());
  const std::vector<std::string> upright = edges_with_middle(*body, [&](const gp_Pnt& p) {
    return std::abs(p.X() - tip) < 1e-6 && std::abs(std::abs(p.Y()) - kRibHalf) < 1e-6;
  });
  CHECK(upright.size() == 2);
  const ShapePtr ended = fillet("F2", *body, upright, kRibEnd);
  const double widest = BRep_Tool::MaxTolerance(ended->occt(), TopAbs_VERTEX);
  std::printf("a rib's end rounded: vertex tolerance %.3g\n", widest);
  CHECK(widest < 1.0e-3);
  check_rim_under_rib(*ended, tip, 17.0);
}

// The rib's end as drawn, the vertex between its two arcs on the plate wider
// than its edges need, as a file or an earlier feature can bring it: at 0.4 it
// nearly reaches the rim (0.46 off). The rounding is the same body as from the
// exact vertex, and the body given keeps its vertex.
void test_rim_under_a_ribs_end_from_a_wide_vertex() {
  for (const double back : {0.0, 0.2}) {
    for (const double wide : {0.02, 0.03, 0.4}) {
      const double tip = rib_tip(back);
      const TopoDS_Shape plate = BRepPrimAPI_MakeCylinder(kPlate, kPlateTop).Shape();
      const TopoDS_Shape ribbed = BRepAlgoAPI_Fuse(plate, rib(tip, true, kPlateTop, 17.0)).Shape();
      TopoDS_Vertex foot;
      for (TopExp_Explorer ex(ribbed, TopAbs_VERTEX); ex.More(); ex.Next()) {
        if (BRep_Tool::Pnt(TopoDS::Vertex(ex.Current())).Distance(gp_Pnt(tip, 0, kPlateTop)) < 1e-6) {
          foot = TopoDS::Vertex(ex.Current());
        }
      }
      CHECK(!foot.IsNull());
      if (foot.IsNull()) {
        continue;
      }
      BRep_Builder().UpdateVertex(foot, wide);
      std::printf("the rib's foot has a vertex tolerance of %.3g\n", wide);
      const ShapePtr body = named(ribbed);
      check_rim_under_rib(*body, tip, 17.0);
      CHECK(BRep_Tool::Tolerance(foot) == wide);
    }
  }
}

// The same rib with a block on the plate far behind it, whose top corner has a
// vertex 0.4 wide and in need of it: it stands 0.05 off its edges' ends. That
// width stays, and it is no measure for what the rounding of the rim meets at
// the rib's foot, whether the foot's vertex is wide too or not.
void test_rim_under_a_rib_with_a_wide_corner_far_off() {
  for (const double wide : {0.0, 0.4}) {
    const double tip = rib_tip(0.0);
    const TopoDS_Shape plate = BRepPrimAPI_MakeCylinder(kPlate, kPlateTop).Shape();
    const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(5, -3, kPlateTop), gp_Pnt(10, 3, 17)).Shape();
    const TopoDS_Shape ribbed =
        BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(plate, rib(tip, true, kPlateTop, 17.0)).Shape(), block).Shape();
    TopoDS_Vertex foot;
    TopoDS_Vertex corner;
    for (TopExp_Explorer ex(ribbed, TopAbs_VERTEX); ex.More(); ex.Next()) {
      const gp_Pnt at = BRep_Tool::Pnt(TopoDS::Vertex(ex.Current()));
      if (at.Distance(gp_Pnt(tip, 0, kPlateTop)) < 1e-6) {
        foot = TopoDS::Vertex(ex.Current());
      } else if (at.Distance(gp_Pnt(10, 3, 17)) < 1e-6) {
        corner = TopoDS::Vertex(ex.Current());
      }
    }
    CHECK(!foot.IsNull() && !corner.IsNull());
    if (foot.IsNull() || corner.IsNull()) {
      continue;
    }
    BRep_Builder().UpdateVertex(corner, gp_Pnt(10, 3, 17.05), 0.4);
    if (wide > 0.0) {
      BRep_Builder().UpdateVertex(foot, wide);
    }
    std::printf("a corner far off is 0.4 wide, the rib's foot has a vertex tolerance of %.3g\n",
                BRep_Tool::Tolerance(foot));
    const ShapePtr body = named(ribbed);
    CHECK(detail::is_valid(body->occt()));
    check_rim_under_rib(*body, tip, 17.0, block, 0.41);
  }
}

} // namespace

void fillet_cutout_tests() {
  guarded("test_rounding_over_flats_is_the_poles_with_the_flats_cut_again",
          test_rounding_over_flats_is_the_poles_with_the_flats_cut_again);
  guarded("test_rounding_over_lugs_is_the_faces_with_the_lugs_joined_again",
          test_rounding_over_lugs_is_the_faces_with_the_lugs_joined_again);
  guarded("test_rim_under_a_ribs_rounded_end", test_rim_under_a_ribs_rounded_end);
  guarded("test_rim_under_a_ribs_end_rounded_before", test_rim_under_a_ribs_end_rounded_before);
  guarded("test_rim_under_a_ribs_end_from_a_wide_vertex", test_rim_under_a_ribs_end_from_a_wide_vertex);
  guarded("test_rim_under_a_rib_with_a_wide_corner_far_off", test_rim_under_a_rib_with_a_wide_corner_far_off);
}

} // namespace test
