// SPDX-License-Identifier: MIT
// Offset Face of a flat face with a feature at its outer edge (mitcad#2981):
// the moved face is where the distance puts it and keeps its feature; a body
// whose moved face is elsewhere is never returned.
//
// - A sphere 50 across about the origin with its top cut away at Z = 15
//   (a flat 40 across), a boss 4.8 across and 4.8 high on the flat whose
//   side overhangs the flat's edge by 1e-6 mm; the flat moved out 2.4 mm.
//   The offset returned the whole uncut sphere (top at Z = 25, the boss
//   gone) and succeeded. Wanted: the flat at Z = 17.4 with the boss on it.
// - A 2 mm extrusion of a closed periodic cubic spline through eight
//   points, a notch 0.29 across and 1 mm deep centred on the top face's
//   edge 0.0001 mm clear of the spline's closing point; the top moved out
//   0.8 mm. The offset returned a body whose top was at the notch's floor
//   (Z = 1) and succeeded. Wanted: the top at Z = 2.8 with the notch.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_HArray1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

ShapePtr one_piece(BooleanOp op, const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(op, {&target}, tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// Whether the result has faces named `name` (or its pieces "#k"), every one
// planar, square to Z and at height `z`.
bool flat_at(const Shape& shape, const std::string& name, double z) {
  int found = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    bool named = false;
    for (const std::string& n : shape.face_names(f)) {
      named = named || n == name || n.rfind(name + "#", 0) == 0;
    }
    if (!named) {
      continue;
    }
    ++found;
    const BRepAdaptor_Surface surface(shape.face(f));
    if (surface.GetType() != GeomAbs_Plane) {
      return false;
    }
    const gp_Pln plane = surface.Plane();
    if (std::abs(std::abs(plane.Axis().Direction().Z()) - 1.0) > 1e-9 ||
        std::abs(plane.Location().Z() - z) > 1e-6) {
      return false;
    }
  }
  return found > 0;
}

// The faces named `name` (or its pieces "#k").
std::vector<int> faces_holding(const Shape& shape, const std::string& name) {
  std::vector<int> faces;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& n : shape.face_names(f)) {
      if (n == name || n.rfind(name + "#", 0) == 0) {
        faces.push_back(f);
        break;
      }
    }
  }
  return faces;
}

// A face's area, integrated adaptively (its edges are splines).
double face_area(const TopoDS_Face& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props, 1e-10);
  return props.Mass();
}

// The area of the faces named `name`.
double area_of(const Shape& shape, const std::string& name) {
  double area = 0.0;
  for (const int f : faces_holding(shape, name)) {
    area += face_area(shape.face(f));
  }
  return area;
}

// Points inside the face on a grid of `count` along each parameter.
std::vector<gp_Pnt> grid_in(const TopoDS_Face& face, int count) {
  std::vector<gp_Pnt> points;
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const BRepAdaptor_Surface surface(face);
  BRepTopAdaptor_FClass2d classifier(face, 1e-9);
  for (int i = 0; i < count; ++i) {
    for (int j = 0; j < count; ++j) {
      const gp_Pnt2d uv(u1 + (u2 - u1) * (i + 0.5) / count, v1 + (v2 - v1) * (j + 0.5) / count);
      if (classifier.Perform(uv) == TopAbs_IN) {
        points.push_back(surface.Value(uv.X(), uv.Y()));
      }
    }
  }
  return points;
}

// Whether every face that is not flat stands square to Z (its normal
// level at a grid of points).
bool sides_vertical(const Shape& shape) {
  for (int f = 0; f < shape.face_count(); ++f) {
    const TopoDS_Face& face = shape.face(f);
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane) {
      continue;
    }
    double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
    BRepTools::UVBounds(face, u1, u2, v1, v2);
    for (int i = 0; i < 9; ++i) {
      for (int j = 0; j < 9; ++j) {
        gp_Pnt point;
        gp_Vec du, dv;
        surface.D1(u1 + (u2 - u1) * (i + 0.5) / 9, v1 + (v2 - v1) * (j + 0.5) / 9, point, du, dv);
        const gp_Vec normal = du.Crossed(dv);
        if (normal.Magnitude() > 1e-12 && std::abs(normal.Z()) > 1e-7 * normal.Magnitude()) {
          return false;
        }
      }
    }
  }
  return true;
}

// Points of the faces named `name` between the heights.
std::vector<gp_Pnt> points_of(const Shape& shape, const std::string& name, double low, double high) {
  std::vector<gp_Pnt> points;
  for (const int f : faces_holding(shape, name)) {
    for (const gp_Pnt& point : grid_in(shape.face(f), 16)) {
      if (point.Z() >= low && point.Z() <= high) {
        points.push_back(point);
      }
    }
  }
  return points;
}

// How far the point is from the faces named `name` (infinite where there
// are none).
double distance_to_faces(const Shape& shape, const std::string& name, const gp_Pnt& point) {
  BRep_Builder builder;
  TopoDS_Compound faces;
  builder.MakeCompound(faces);
  bool any = false;
  for (const int f : faces_holding(shape, name)) {
    builder.Add(faces, shape.face(f));
    any = true;
  }
  if (!any) {
    return 1e100;
  }
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), faces);
  return distance.IsDone() && distance.NbSolution() > 0 ? distance.Value() : 1e100;
}

// The volume of a body whose faces are flat or square to Z, from its flat
// faces alone: the sum of each one's height times its area, signed by the
// way it faces (the divergence of (0, 0, z) is 1; the other faces add
// nothing).
double volume_of_prism(const Shape& shape) {
  double volume = 0.0;
  for (int f = 0; f < shape.face_count(); ++f) {
    const TopoDS_Face& face = shape.face(f);
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    double up = plane.Position().Direct() ? plane.Axis().Direction().Z() : -plane.Axis().Direction().Z();
    if (face.Orientation() == TopAbs_REVERSED) {
      up = -up;
    }
    volume += up * plane.Location().Z() * face_area(face);
  }
  return volume;
}

ShapePtr offset_or_null(const Shape& body, const std::string& face, double distance) {
  try {
    return offset_faces("F4", body, {face}, distance);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the offset failed: %s\n", error.what());
    return nullptr;
  }
}

void test_flat_of_a_cut_sphere_with_a_boss_at_its_edge() {
  PrimitiveSpec ball;
  ball.feature = "F1";
  ball.kind = PrimitiveKind::Sphere;
  ball.a = 25.0;
  PrimitiveSpec cutter;
  cutter.feature = "F2";
  cutter.kind = PrimitiveKind::Box;
  cutter.frame.origin = gp_Pnt(-26.0, -26.0, 15.0);
  cutter.a = 52.0;
  cutter.b = 52.0;
  cutter.c = 25.0;
  PrimitiveSpec boss;
  boss.feature = "F3";
  boss.kind = PrimitiveKind::Cylinder;
  boss.frame.origin = gp_Pnt(17.600001, 0.0, 15.0);
  boss.a = 2.4;
  boss.c = 4.8;
  ShapePtr body = one_piece(BooleanOp::Cut, *primitive(ball), *primitive(cutter));
  CHECK(body != nullptr);
  if (body) {
    body = one_piece(BooleanOp::Join, *body, *primitive(boss));
  }
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(flat_at(*body, "F2:bottom", 15.0));
  const ShapePtr moved = offset_or_null(*body, "F2:bottom", 2.4);
  CHECK(moved != nullptr);
  if (!moved) {
    return;
  }
  const TopoDS_Shape& solid = moved->occt();
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  // The flat at Z = 17.4, not the uncut sphere (top at Z = 25).
  CHECK(flat_at(*moved, "F2:bottom", 17.4));
  CHECK(in_solid(solid, gp_Pnt(0.0, 0.0, 17.3)));
  CHECK(!in_solid(solid, gp_Pnt(0.0, 0.0, 17.5)));
  CHECK(!in_solid(solid, gp_Pnt(0.0, 0.0, 24.0)));
  // The boss on it.
  CHECK(in_solid(solid, gp_Pnt(16.0, 0.0, 19.0)));
  const double volume = volume_of(solid);
  std::printf("cut sphere with a boss: %.1f mm3\n", volume);
  CHECK(volume > volume_of(body->occt()));
  CHECK(volume < 65000.0);
}

// The closed periodic cubic through the eight points, as a sketch segment
// c9 of region r{c9}.
Region spline_outline() {
  const double xy[8][2] = {{2.0, 0.0},    {1.51, 1.14},  {0.0, 1.35},  {-1.51, 1.14},
                           {-2.0, 0.0},   {-1.31, -0.986}, {0.0, -1.65}, {1.31, -0.986}};
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, 8);
  for (int i = 0; i < 8; ++i) {
    points->SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
  }
  GeomAPI_Interpolate interpolate(points, true, 1e-9);
  interpolate.Perform();
  const occ::handle<Geom_BSplineCurve> curve = interpolate.Curve();
  Segment segment;
  segment.name = "c9";
  segment.kind = SegmentKind::BSpline;
  segment.degree = curve->Degree();
  segment.periodic = true;
  for (int i = 1; i <= curve->NbPoles(); ++i) {
    segment.poles.emplace_back(curve->Pole(i).X(), curve->Pole(i).Y());
  }
  for (int i = 1; i <= curve->NbKnots(); ++i) {
    segment.knots.push_back(curve->Knot(i));
    segment.multiplicities.push_back(curve->Multiplicity(i));
  }
  Region region;
  region.name = "r{c9}";
  region.loops.push_back(Loop{{segment}});
  return region;
}

void test_top_of_a_spline_extrusion_with_a_notch_at_its_edge() {
  ExtrudeSpec extrusion;
  extrusion.feature = "F2";
  extrusion.regions = {spline_outline()};
  extrusion.start = 0.0;
  extrusion.end = 2.0;
  ShapePtr body = mitcad::geometry::extrude(extrusion);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const gp_Pnt notch(2.007462231883512, 0.14477370938287512, 1.0);
  PrimitiveSpec cutter;
  cutter.feature = "F3";
  cutter.kind = PrimitiveKind::Cylinder;
  cutter.frame.origin = notch;
  cutter.a = 0.145;
  cutter.c = 1.0;
  body = one_piece(BooleanOp::Cut, *body, *primitive(cutter));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string top = "F2:end(r{c9})";
  CHECK(flat_at(*body, top, 2.0));
  const ShapePtr moved = offset_or_null(*body, top, 0.8);
  CHECK(moved != nullptr);
  if (!moved) {
    return;
  }
  const TopoDS_Shape& solid = moved->occt();
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  // The top at Z = 2.8, not at the notch's floor (Z = 1).
  CHECK(flat_at(*moved, top, 2.8));
  CHECK(in_solid(solid, gp_Pnt(0.0, 0.0, 2.7)));
  CHECK(!in_solid(solid, gp_Pnt(0.0, 0.0, 2.9)));
  // The notch kept: its inner half (towards the middle) is empty above its
  // floor.
  CHECK(!in_solid(solid, gp_Pnt(notch.X() - 0.07, notch.Y(), 1.5)));
  CHECK(in_solid(solid, gp_Pnt(notch.X() - 0.07, notch.Y(), 0.5)));
  // The sides stay square to the top and run on up through the outline as
  // it was: a point of the side at Z 1.1 to 1.9 lies on the moved side 0.8
  // higher and at Z 2.4 (the notch's walls run up with the top).
  CHECK(sides_vertical(*body));
  CHECK(sides_vertical(*moved));
  const std::vector<gp_Pnt> along = points_of(*body, "F2:side(c9)", 1.1, 1.9);
  CHECK(along.size() >= 10);
  for (const gp_Pnt& point : along) {
    for (const double z : {point.Z() + 0.8, 2.4}) {
      CHECK(distance_to_faces(*moved, "F2:side(c9)", gp_Pnt(point.X(), point.Y(), z)) < 1e-5);
    }
  }
  // The body grown by the top's area (the outline less the notch's half,
  // about 9.36 mm2) times 0.8. The volumes from the flat faces alone (the
  // sides are square to them): the kernel's measure of the whole body
  // integrates the spline side too coarsely (2.3 % low on both bodies).
  const double top_area = area_of(*body, top);
  const double before = volume_of_prism(*body);
  const double after = volume_of_prism(*moved);
  std::printf("spline extrusion with a notch: %.6f mm3, before %.6f, top %.6f mm2\n", after, before, top_area);
  CHECK(top_area > 8.5);
  CHECK_NEAR_TOL(after - before, 0.8 * top_area, 1e-5);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(offset_face_feature_at_edge) {
  test::guarded("test_flat_of_a_cut_sphere_with_a_boss_at_its_edge",
                test::test_flat_of_a_cut_sphere_with_a_boss_at_its_edge);
  test::guarded("test_top_of_a_spline_extrusion_with_a_notch_at_its_edge",
                test::test_top_of_a_spline_extrusion_with_a_notch_at_its_edge);
  if (test::failures == 0) {
    std::puts("test_offset_face_feature_at_edge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
