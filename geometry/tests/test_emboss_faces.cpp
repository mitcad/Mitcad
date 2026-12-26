// SPDX-License-Identifier: MIT
// Emboss by projection onto several faces of a body (mitcad#4633, GitHub
// mitcad/Mitcad#1511): a profile projected across the edge between two
// faces of a revolved free-form body.
//
// The body is a gourd: a profile of two interpolated splines that meet
// tangentially at (20, 0, 20), from (18, 0, 0) through (22, 0, 10) to it and
// from it through (14, 0, 32) and (11, 0, 42) to (12, 0, 50), closed by
// lines to the Z axis and revolved a full turn about Z. Its side is two
// faces on surfaces of revolution (F1:lower below z = 20, F1:upper above
// it), its seam in the half plane y = 0, x > 0; the discs at z = 0 and z =
// 50 close it.
//
// The sketch lies on the side plane y = -40 (x along +X, y along +Z); its
// rectangle from (-4, 14) to (4, 26) is projected along +Y onto the side
// facing it, where it crosses the edge at z = 20. On F1:lower alone it is
// refused as falling partly off the face; on both faces it is raised and
// sunk 1 along the faces' normals: one valid solid whose foot lies on both
// faces, whose top lies 1 from them, outside the body when raised and
// inside it when sunk, and which joins with or cuts from the body into one
// valid solid of the volumes added or taken. The body is left as it is.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <limits>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_HArray1.hxx>
#include <Precision.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/emboss.hpp"

namespace {

using namespace mitcad::geometry;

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

int solids(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer e(shape, TopAbs_SOLID); e.More(); e.Next()) {
    ++n;
  }
  return n;
}

// A spline through `points` in the XZ plane (x the radius), leaving the
// first along `start` and reaching the last along `end`. The kernel gives
// the two tangents their lengths, both measured on the parabola through the
// first three points. For the gourd's upper spline of four points the last
// one, at z = 50, is therefore not the length its parameters ask for, and
// the spline bulges a little in its last piece, z = 42 to 50 (mitcad#6812).
// That does not matter here: the profile lies at z = 14 to 26, and every
// check measures from the body's own faces and volume, none from the points
// or from a curve the spline should follow.
TopoDS_Edge spline(const std::vector<gp_Pnt>& points, const gp_Vec& start, const gp_Vec& end) {
  const occ::handle<NCollection_HArray1<gp_Pnt>> poles =
      new NCollection_HArray1<gp_Pnt>(1, static_cast<int>(points.size()));
  for (std::size_t i = 0; i < points.size(); ++i) {
    poles->SetValue(static_cast<int>(i) + 1, points[i]);
  }
  GeomAPI_Interpolate interpolate(poles, false, 1.0e-9);
  interpolate.Load(start, end);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  return BRepBuilderAPI_MakeEdge(interpolate.Curve()).Edge();
}

// The gourd (above) and its faces' names.
struct Gourd {
  TopoDS_Shape solid;
  Shape body;
};

Gourd gourd() {
  // Where the two splines meet, and their common tangent there.
  const gp_Pnt joint(20.0, 0.0, 20.0);
  const gp_Vec turn(-0.3, 0.0, 1.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(spline({gp_Pnt(18.0, 0.0, 0.0), gp_Pnt(22.0, 0.0, 10.0), joint}, gp_Vec(0.4, 0.0, 1.0), turn));
  wire.Add(spline({joint, gp_Pnt(14.0, 0.0, 32.0), gp_Pnt(11.0, 0.0, 42.0), gp_Pnt(12.0, 0.0, 50.0)}, turn,
                  gp_Vec(0.2, 0.0, 1.0)));
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(12.0, 0.0, 50.0), gp_Pnt(0.0, 0.0, 50.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 50.0), gp_Pnt(0.0, 0.0, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(18.0, 0.0, 0.0)).Edge());
  CHECK(wire.IsDone());
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape solid =
      BRepPrimAPI_MakeRevol(profile, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0))).Shape();
  std::vector<Shape::NamedFace> named;
  int sides = 0;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(f.Current(), props);
    const double z = props.CentreOfMass().Z();
    // The discs at z = 0 and z = 50 have no height.
    Bnd_Box extent;
    BRepBndLib::AddOptimal(f.Current(), extent, false, false);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    extent.Get(x0, y0, z0, x1, y1, z1);
    const bool flat = z1 - z0 < 1e-6;
    std::string name;
    if (flat) {
      name = z < 25.0 ? "F1:bottom" : "F1:top";
    } else {
      name = z < 20.0 ? "F1:lower" : "F1:upper";
      ++sides;
    }
    named.push_back({f.Current(), {name}});
  }
  CHECK(sides == 2);
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  return {solid, Shape(solid, named)};
}

// The rectangle from (x, y) of `width` and `height` in the sketch, its sides
// r1c1..r1c4, region r1.
Region rectangle(double x, double y, double width, double height) {
  Region region = rectangle_region(x, y, width, height);
  region.name = "r1";
  int i = 0;
  for (Segment& s : region.loops.front().segments) {
    s.name = "r1c" + std::to_string(++i);
  }
  return region;
}

// The rectangle across the joint, projected along +Y from y = -40.
EmbossProjectSpec across_the_joint(double depth) {
  EmbossProjectSpec spec;
  spec.feature = "F3";
  spec.frame.origin = gp_Pnt(0.0, -40.0, 0.0);
  spec.frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.regions = {rectangle(-4.0, 14.0, 8.0, 12.0)};
  spec.face = "F1:lower";
  spec.more_faces = {"F1:upper"};
  spec.direction = gp_Vec(0.0, 1.0, 0.0);
  spec.depth = depth;
  return spec;
}

// Points inside a face, on a grid of its parameters.
std::vector<gp_Pnt> inner_points(const TopoDS_Face& face) {
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
  const BRepAdaptor_Surface surface(face);
  std::vector<gp_Pnt> points;
  constexpr int kGrid = 10;
  for (int i = 0; i <= kGrid; ++i) {
    for (int j = 0; j <= kGrid; ++j) {
      const gp_Pnt2d uv(u0 + (u1 - u0) * i / kGrid, v0 + (v1 - v0) * j / kGrid);
      if (inside.Perform(uv) == TopAbs_IN) {
        points.push_back(surface.Value(uv.X(), uv.Y()));
      }
    }
  }
  return points;
}

// The distance from a point to the nearer of the gourd's two side surfaces.
double to_side(const Gourd& gourd, const gp_Pnt& point) {
  double nearest = std::numeric_limits<double>::infinity();
  for (const char* name : {"F1:lower", "F1:upper"}) {
    for (const int i : gourd.body.find_faces(name)) {
      GeomAPI_ProjectPointOnSurf projection(point, BRep_Tool::Surface(gourd.body.face(i)));
      if (projection.NbPoints() > 0) {
        nearest = std::min(nearest, projection.LowerDistance());
      }
    }
  }
  return nearest;
}

// On F1:lower alone the rectangle falls partly off the face, as before;
// the message names the profile and the face.
void test_one_face_refuses_the_profile_across_its_edge() {
  const Gourd body = gourd();
  EmbossProjectSpec spec = across_the_joint(1.0);
  spec.more_faces.clear();
  CHECK(test::throws_with([&] { projected_emboss(body.body, spec); }, "the profile r1 falls partly off face F1:lower"));
  // A face the body lacks among the further ones.
  EmbossProjectSpec missing = across_the_joint(1.0);
  missing.more_faces = {"F1:side9"};
  CHECK(test::throws_with([&] { projected_emboss(body.body, missing); }, "no face F1:side9"));
}

// On both faces the rectangle is raised and sunk across their edge.
void test_two_faces_take_the_profile_across_their_edge() {
  const Gourd body = gourd();
  const double before = volume_of(body.solid);
  for (const double depth : {1.0, -1.0}) {
    std::printf("  depth %g\n", depth);
    ShapePtr tool;
    try {
      tool = projected_emboss(body.body, across_the_joint(depth));
    } catch (const std::exception& error) {
      std::printf("  refused: %s\n", error.what());
      CHECK(false);
      continue;
    }
    CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
    CHECK(solids(tool->occt()) == 1);
    for (int i = 1; i <= 4; ++i) {
      CHECK(!tool->find_faces("F3:side(r1c" + std::to_string(i) + ")").empty());
    }
    // The foot on both faces, below and above their edge at z = 20.
    const std::vector<int> feet = tool->find_faces("F3:start(r1)");
    const std::vector<int> tops = tool->find_faces("F3:end(r1)");
    CHECK(feet.size() >= 2 && !tops.empty());
    bool below = false;
    bool above = false;
    double off_side = 0.0;
    double foot_area = 0.0;
    for (const int i : feet) {
      foot_area += area_of(tool->face(i));
      for (const gp_Pnt& p : inner_points(tool->face(i))) {
        off_side = std::max(off_side, to_side(body, p));
        below = below || p.Z() < 19.0;
        above = above || p.Z() > 21.0;
        // Within the rectangle as the direction sees it.
        CHECK(p.X() > -4.0 - 1e-6 && p.X() < 4.0 + 1e-6 && p.Z() > 14.0 - 1e-6 && p.Z() < 26.0 + 1e-6);
        // On the side facing the sketch.
        CHECK(p.Y() < 0.0);
      }
    }
    CHECK(below && above);
    std::printf("  foot off the side by %.3g mm\n", off_side);
    CHECK(off_side < 1e-6);
    // The top the depth from the faces, outside the body when raised and
    // inside it when sunk.
    double off_depth = 0.0;
    int points = 0;
    for (const int i : tops) {
      for (const gp_Pnt& p : inner_points(tool->face(i))) {
        ++points;
        off_depth = std::max(off_depth, std::abs(to_side(body, p) - std::abs(depth)));
        const BRepClass3d_SolidClassifier where(body.solid, p, Precision::Confusion());
        CHECK(where.State() == (depth > 0.0 ? TopAbs_OUT : TopAbs_IN));
      }
    }
    std::printf("  top off the depth by %.3g mm over %d points\n", off_depth, points);
    CHECK(points > 10);
    CHECK(off_depth < 1e-5);
    // About the foot's area by the depth (the side curves gently).
    const double volume = volume_of(tool->occt());
    std::printf("  tool %.4f mm3, foot %.4f mm2\n", volume, foot_area);
    CHECK(std::abs(volume - foot_area * std::abs(depth)) < 0.1 * foot_area * std::abs(depth));
    Bnd_Box box;
    BRepBndLib::AddOptimal(tool->occt(), box, false, false);
    double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
    box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
    CHECK(zmin < 15.0 && zmax > 25.0);
    // Joined with or cut from the body: one valid solid, the volume added
    // or taken.
    const TopoDS_Shape result = depth > 0.0 ? BRepAlgoAPI_Fuse(body.solid, tool->occt()).Shape()
                                            : BRepAlgoAPI_Cut(body.solid, tool->occt()).Shape();
    CHECK(BRepCheck_Analyzer(result).IsValid());
    CHECK(solids(result) == 1);
    const double expected = before + (depth > 0.0 ? volume : -volume);
    std::printf("  body %.4f mm3, result %.4f mm3, expected %.4f\n", before, volume_of(result), expected);
    CHECK(std::abs(volume_of(result) - expected) < 1e-4 * before);
  }
  // The body is left as it is.
  CHECK(std::abs(volume_of(body.solid) - before) < 1e-9 * before);
  CHECK(BRepCheck_Analyzer(body.solid).IsValid());
}

} // namespace

MITCAD_BUNDLED_TEST(emboss_faces) {
  test::guarded("one face refuses the profile across its edge", test_one_face_refuses_the_profile_across_its_edge);
  test::guarded("two faces take the profile across their edge", test_two_faces_take_the_profile_across_their_edge);
  if (test::failures == 0) {
    std::puts("test_emboss_faces: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
