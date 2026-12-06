// SPDX-License-Identifier: MIT
// Shell of a loft that leaves a wide section straight up and reaches a small
// round one leaning in (mitcad#3457, GitHub #1167), through the geometry
// facade as the model builds it.
//
// The reported loft: from a circle 50 across, 40 mm up, down to a rectangle
// 80 x 60 with its corners rounded to 12 on XY, Tangent Edges Merge, the
// rectangle's end a Direction condition at 0 degrees, weight 1. Its side is
// one face on a periodic B-spline surface, upright at the rectangle and
// arriving at the circle leaning in by up to some 45 degrees (the far end's
// rule, loft_skin.cpp far_end). Shell 2 mm Inside, Sharp, with Tangent
// Chain, removing the rectangle's end alone failed in 0.80.0 with the
// geometry kernel's text "GeomAdaptor_Surface::EvalD0: evaluation failed"
// (an evaluation of the side's offset surface, where the circle's end, kept,
// is joined to it); removing both ends (the reporter's saved Shell1) built
// there. On dev both build by the kernel's own offset; this test keeps them
// so (the walls of the reported case and its two-opening volume, 18 553.9
// mm3, the design's stored pieces').
//
// Each case is a valid single solid of positive volume without a note,
// made by the kernel's own offset (not the cavity Shell falls back on);
// every face of it but the rims lies at 0 or 2 mm from the loft within
// 1e-6 mm (1e-4 where the nearest point of the loft is on an edge); the
// removed ends are open (only a rim lies in their planes), the kept circle
// end has its inside 2 mm below it; the volume lies between twice the area
// of the inside of the wall and twice the area of its outside; the side and
// its inside keep their names (F4:side(c2), F5:offset(F4:side(c2))), which
// the design's later features refer to.

#include <cmath>
#include <cstdio>
#include <exception>
#include <optional>
#include <set>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepExtrema_SupportType.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_ShapeDivideContinuity.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kWall = 1.0e-6; // mm
// Where the nearest point of the loft is on an edge of it (the kernel's
// approximations along the joins).
constexpr double kJoin = 1.0e-4; // mm
constexpr double kThickness = 2.0;
constexpr double kTop = 40.0;

const char* const kCircle = "r{c2}";
const char* const kRectangle = "r{c1,c15,c2,c19,c3,c23,c4,c11}";

// The volume on a copy whose faces are split where their surfaces are less
// than C2 (the merged side's offset is integrated far off whole,
// mitcad#2271).
double volume_of(const TopoDS_Shape& shape) {
  ShapeUpgrade_ShapeDivideContinuity divide(BRepBuilderAPI_Copy(shape).Shape());
  divide.SetBoundaryCriterion(GeomAbs_C2);
  divide.SetPCurveCriterion(GeomAbs_C0);
  divide.SetSurfaceCriterion(GeomAbs_C2);
  divide.Perform();
  const TopoDS_Shape split = divide.Result();
  GProp_GProps props;
  BRepGProp::VolumeProperties(split.IsNull() ? shape : split, props);
  return props.Mass();
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

g::Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

g::Segment quarter(const std::string& name, double cx, double cy, double radius, double from) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Arc;
  s.center = gp_Pnt2d(cx, cy);
  s.radius = radius;
  s.start_angle = from;
  s.end_angle = from + kPi / 2;
  return s;
}

g::LoftSection section(const g::Frame& frame, const g::Region& region) {
  g::LoftSection s;
  s.frame = frame;
  s.region = region;
  return s;
}

// The reported loft (the first section the circle at the top, the last the
// rounded rectangle on XY with the Direction end).
g::LoftSpec reported_loft() {
  g::Segment circle;
  circle.name = "c2";
  circle.kind = g::SegmentKind::Circle;
  circle.center = gp_Pnt2d(0, 0);
  circle.radius = 25.0;
  g::Region top;
  top.name = kCircle;
  top.loops.push_back(g::Loop{{circle}});
  // 80 x 60, its corners rounded to 12, counter-clockwise from its lower
  // side as the sketch draws it.
  g::Region bottom;
  bottom.name = kRectangle;
  bottom.loops.push_back(g::Loop{{line("c1", -28, -30, 28, -30), quarter("c15", 28, -18, 12, -kPi / 2),
                                  line("c2", 40, -18, 40, 18), quarter("c19", 28, 18, 12, 0.0),
                                  line("c3", 28, 30, -28, 30), quarter("c23", -28, 18, 12, kPi / 2),
                                  line("c4", -40, 18, -40, -18), quarter("c11", -28, -18, 12, kPi)}});
  g::Frame upper;
  upper.origin = gp_Pnt(0, 0, kTop);
  g::LoftSpec spec;
  spec.feature = "F4";
  spec.sections = {section(upper, top), section(g::Frame(), bottom)};
  spec.end.kind = g::LoftEnd::Kind::Direction;
  spec.end.angle = 0.0;
  spec.end.weight = 1.0;
  spec.merge_tangent = true;
  return spec;
}

// The kernel's own offset of (a copy of) the body with the faces `removed`
// open, as Shell first asks it (before the cavity); none when it is not
// done or raises (said).
std::optional<TopoDS_Shape> kernel_offset(const char* what, const g::Shape& body,
                                          const std::vector<std::string>& removed, bool rounded) {
  try {
    BRepBuilderAPI_Copy copy(body.occt());
    NCollection_List<TopoDS_Shape> closing;
    for (const std::string& name : removed) {
      for (const int f : body.find_faces(name)) {
        const NCollection_List<TopoDS_Shape>& images = copy.Modified(body.face(f));
        if (!images.IsEmpty()) {
          closing.Append(images.First());
        }
      }
    }
    BRepOffsetAPI_MakeThickSolid maker;
    maker.MakeThickSolidByJoin(copy.Shape(), closing, -kThickness, 1.0e-6, BRepOffset_Skin, false, false,
                               rounded ? GeomAbs_Arc : GeomAbs_Intersection, false);
    if (!maker.IsDone()) {
      std::printf("%s: the kernel's offset is not done\n", what);
      return std::nullopt;
    }
    return maker.Shape();
  } catch (const Standard_Failure& failure) {
    std::printf("%s: the kernel's offset raised %s\n", what, failure.what());
    return std::nullopt;
  }
}

// The faces of `shape` lying in the plane z = `z`, their area.
double area_in_plane(const g::Shape& shape, double z) {
  double area = 0.0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const BRepAdaptor_Surface surface(shape.face(i));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (plane.Axis().Direction().IsParallel(gp::DZ(), 1.0e-9) && std::abs(plane.Location().Z() - z) <= kWall) {
      area += area_of(shape.face(i));
    }
  }
  return area;
}

double area_named(const g::Shape& shape, const std::string& name) {
  double area = 0.0;
  for (const int f : shape.find_faces(name)) {
    area += area_of(shape.face(f));
  }
  return area;
}

// Every face of the shell, but those in the planes of the removed ends
// (`rims`, z values), lies 0 or 2 mm from the loft at up to five points
// of it; some face lies 2 mm from it.
void check_walls(const char* what, const g::Shape& loft, const g::Shape& shell, const std::vector<double>& rims) {
  BRep_Builder builder;
  TopoDS_Compound loft_faces;
  builder.MakeCompound(loft_faces);
  for (int i = 0; i < loft.face_count(); ++i) {
    builder.Add(loft_faces, loft.face(i));
  }
  bool at_thickness = false;
  int measured = 0;
  for (int i = 0; i < shell.face_count(); ++i) {
    const TopoDS_Face& face = shell.face(i);
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = surface.Plane();
      bool rim = false;
      for (const double z : rims) {
        rim = rim || (plane.Axis().Direction().IsParallel(gp::DZ(), 1.0e-9) &&
                      std::abs(plane.Location().Z() - z) <= kWall);
      }
      if (rim) {
        continue;
      }
    }
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    for (const auto& [su, sv] : {std::pair{0.5, 0.5}, {0.3, 0.3}, {0.7, 0.3}, {0.3, 0.7}, {0.7, 0.7}}) {
      const gp_Pnt2d uv(u0 + (u1 - u0) * su, v0 + (v1 - v0) * sv);
      if (BRepClass_FaceClassifier(face, uv, 1.0e-7).State() != TopAbs_IN) {
        continue;
      }
      BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(surface.Value(uv.X(), uv.Y())).Vertex(),
                                          loft_faces);
      CHECK(distance.IsDone());
      if (!distance.IsDone()) {
        continue;
      }
      ++measured;
      bool at_edge = false;
      for (int s = 1; s <= distance.NbSolution(); ++s) {
        at_edge = at_edge || distance.SupportTypeShape2(s) != BRepExtrema_IsInFace;
      }
      const double tolerance = at_edge ? kJoin : kWall;
      const bool on = std::abs(distance.Value()) <= tolerance;
      const bool inside = std::abs(distance.Value() - kThickness) <= tolerance;
      at_thickness = at_thickness || inside;
      if (!on && !inside) {
        std::printf("%s: a face of the shell lies %.9f from the loft (nearest %s)\n", what, distance.Value(),
                    at_edge ? "an edge of it" : "inside a face of it");
        CHECK(false);
      }
    }
  }
  CHECK(measured > 0);
  CHECK(at_thickness);
}

// The loft shelled 2 mm Inside, Sharp, with Tangent Chain, the ends
// `removed` (start, end) open.
void check_shell(const char* what, const g::ShapePtr& loft, bool remove_start) {
  const std::string start = g::face_name("F4", "start", kCircle);
  const std::string end = g::face_name("F4", "end", kRectangle);
  std::vector<std::string> removed = {end};
  if (remove_start) {
    removed.push_back(start);
  }
  const double before = volume_of(loft->occt());
  const double circle_area = area_named(*loft, start);
  const double rectangle_area = area_named(*loft, end);
  CHECK(circle_area > 0.0);
  CHECK(rectangle_area > 0.0);
  g::ShellSpec spec;
  spec.faces = removed;
  spec.inside = kThickness;
  spec.tangent_chain = true;
  spec.rounded = false;
  g::ShapePtr result;
  try {
    result = g::shell("F5", *loft, spec);
  } catch (const std::exception& error) {
    std::printf("%s: %s\n", what, error.what());
  }
  CHECK(result != nullptr);
  // The kernel's own offset builds it (not the cavity).
  const std::optional<TopoDS_Shape> kernel = kernel_offset(what, *loft, removed, false);
  CHECK(kernel && BRepCheck_Analyzer(*kernel).IsValid());
  if (!result) {
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(count(result->occt(), TopAbs_SOLID) == 1);
  CHECK(result->notes().empty());
  CHECK(near(volume_of(loft->occt()), before, 1e-9));
  // The rectangle's end open: only the rim, 2 mm wide round its outline,
  // lies in its plane.
  const double bottom = area_in_plane(*result, 0.0);
  std::printf("%s: %d faces, %.6f mm2 in the rectangle's plane of its end's %.6f\n", what, result->face_count(),
              bottom, rectangle_area);
  CHECK(bottom > 0.0);
  CHECK(bottom < 0.2 * rectangle_area);
  const double top = area_in_plane(*result, kTop);
  const double below = area_in_plane(*result, kTop - kThickness);
  std::printf("%s: %.6f mm2 in the circle's plane of its end's %.6f, %.6f mm2 2 mm below it\n", what, top,
              circle_area, below);
  if (remove_start) {
    CHECK(top > 0.0);
    CHECK(top < 0.3 * circle_area);
    CHECK(below == 0.0);
    check_walls(what, *loft, *result, {0.0, kTop});
  } else {
    // The circle's end kept, its inside 2 mm below it, smaller.
    CHECK(near(top, circle_area, 1e-6));
    CHECK(below > 0.5 * circle_area);
    CHECK(below < circle_area);
    CHECK(near(area_named(*result, start), circle_area, 1e-6));
    CHECK(near(area_named(*result, g::face_name("F5", "offset", start)), below, 1e-6));
    check_walls(what, *loft, *result, {0.0});
  }
  // The side and its inside keep their names.
  const std::string side = g::face_name("F4", "side", "c2");
  CHECK(!result->find_faces(side).empty());
  CHECK(!result->find_faces(g::face_name("F5", "offset", side)).empty());
  // The wall 2 mm thick: its volume between twice the area of its inside and
  // twice the area of its outside.
  double outside = 0.0;
  double inside = 0.0;
  for (int i = 0; i < result->face_count(); ++i) {
    for (const std::string& name : result->face_names(i)) {
      if (name.rfind("F4:", 0) == 0) {
        outside += area_of(result->face(i));
        break;
      }
      if (name.rfind("F5:offset(", 0) == 0) {
        inside += area_of(result->face(i));
        break;
      }
    }
  }
  const double volume = volume_of(result->occt());
  std::printf("%s: volume %.6f of the loft's %.6f, the wall's outside %.6f mm2, its inside %.6f mm2\n", what,
              volume, before, outside, inside);
  CHECK(volume > 0.0);
  CHECK(inside > 0.0);
  CHECK(volume >= kThickness * inside * (1.0 - 1e-6));
  CHECK(volume <= kThickness * outside * (1.0 + 1e-6));
}

void test_reported_loft() {
  g::ShapePtr loft;
  try {
    loft = g::loft(reported_loft());
  } catch (const std::exception& error) {
    std::printf("the loft: %s\n", error.what());
  }
  CHECK(loft != nullptr);
  if (!loft) {
    return;
  }
  CHECK(BRepCheck_Analyzer(loft->occt()).IsValid());
  CHECK(count(loft->occt(), TopAbs_SOLID) == 1);
  // Merged, the side is one face.
  CHECK(loft->find_faces(g::face_name("F4", "side", "c2")).size() == 1);
  CHECK(loft->face_count() == 3);
  // The reported settings: the rectangle's end alone removed.
  check_shell("the rectangle's end removed", loft, false);
  // The saved Shell1: both ends removed.
  check_shell("both ends removed", loft, true);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_loft_direction_end) {
  test::guarded("test_reported_loft", test::test_reported_loft);
  if (test::failures == 0) {
    std::puts("test_shell_loft_direction_end: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
