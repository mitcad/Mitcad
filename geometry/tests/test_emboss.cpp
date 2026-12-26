// SPDX-License-Identifier: MIT
// Emboss: profiles wrapped onto cylinders (mitcad#458). Volumes are
// analytic: a region of area A in the sketch, wrapped onto the cylinder of
// radius r and grown radially to R, is A |R^2 - r^2| / (2 r). Profiles
// projected onto a sphere, a B-spline face and a plane (mitcad#1091).
// Tapers on a cylinder, a cone, a plane and a sphere (mitcad#1547).
// Sketch planes tangent to a cone (mitcad#5404).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <stdexcept>
#include <utility>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Precision.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>

#include "../src/emboss_projection.hpp"
#include "check.hpp"
#include "mitcad/geometry/emboss.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/split.hpp"
#include "mitcad/geometry/tool.hpp"
#include "mitcad/geometry/text.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "bundled_test.hpp"

namespace {

using namespace mitcad::geometry;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int solids(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer e(shape, TopAbs_SOLID); e.More(); e.Next()) {
    ++n;
  }
  return n;
}

// A rectangle with named sides c1..c4 and the region name r1.
Region rectangle(double x, double y, double width, double height, const std::string& name = "r1") {
  Region region = rectangle_region(x, y, width, height);
  region.name = name;
  int i = 0;
  for (Segment& s : region.loops.front().segments) {
    s.name = name + "c" + std::to_string(++i);
  }
  return region;
}

double wrapped_volume(double area, double r, double to) { return area * std::abs(to * to - r * r) / (2.0 * r); }

// The sketch plane tangent to the cylinder of radius 10 about Z at +Y, its
// x along -X (so that s runs along it) and y along Z.
EmbossWrapSpec spec_on_y(const std::vector<Region>& regions, double to) {
  EmbossWrapSpec spec;
  spec.feature = "F5";
  spec.frame.origin = gp_Pnt(0.0, 10.0, 0.0);
  spec.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.regions = regions;
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  spec.radius = 10.0;
  spec.to_radius = to;
  return spec;
}

void test_a_rectangle_raised_and_sunk() {
  for (const double to : {11.0, 9.0}) {
    const ShapePtr tool = wrapped_emboss(spec_on_y({rectangle(-2.0, 5.0, 4.0, 5.0)}, to));
    CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
    CHECK(solids(tool->occt()) == 1);
    CHECK_NEAR(volume_of(tool->occt()), wrapped_volume(20.0, 10.0, to));
    CHECK_NEAR(mass_properties(*tool).volume, wrapped_volume(20.0, 10.0, to));
    CHECK(tool->find_faces("F5:start(r1)").size() == 1);
    CHECK(tool->find_faces("F5:end(r1)").size() == 1);
    for (int i = 1; i <= 4; ++i) {
      CHECK(tool->find_faces("F5:side(r1c" + std::to_string(i) + ")").size() == 1);
    }
    // Joined to or cut from the rod (radius 10, 20 long): its volume grows
    // or shrinks by the tool's.
    const TopoDS_Shape rod = BRepPrimAPI_MakeCylinder(10.0, 20.0).Shape();
    const double before = volume_of(rod);
    if (to > 10.0) {
      BRepAlgoAPI_Fuse fuse(rod, tool->occt());
      CHECK(fuse.IsDone() && BRepCheck_Analyzer(fuse.Shape()).IsValid());
      CHECK_NEAR(volume_of(fuse.Shape()) - before, 21.0);
    } else {
      BRepAlgoAPI_Cut cut(rod, tool->occt());
      CHECK(cut.IsDone() && BRepCheck_Analyzer(cut.Shape()).IsValid());
      CHECK_NEAR(before - volume_of(cut.Shape()), 19.0);
    }
    // The tool lies about +Y (s = 0 under the sketch's middle), within the
    // profile's heights.
    Bnd_Box box;
    BRepBndLib::Add(tool->occt(), box);
    double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
    box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
    CHECK(std::abs(xmin + xmax) < 1e-6 && ymin > 8.5 && zmin > 4.9 && zmax < 10.1);
  }
}

void test_curves_holes_and_a_rotated_axis() {
  // A circle (a B-spline on the cylinder) and a rectangle with a hole, on
  // a cylinder of radius 10 about X through (123, -456, 789).
  const gp_Pnt origin(123.0, -456.0, 789.0);
  Region holed = rectangle(-2.0, 5.0, 4.0, 5.0, "r2");
  Region hole = rectangle(-1.0, 6.0, 2.0, 3.0, "h");
  holed.loops.push_back(hole.loops.front());
  Region circle = circle_region(6.0, 7.5, 1.5);
  circle.name = "r3";
  circle.loops.front().segments.front().name = "c9";
  for (const double to : {11.0, 9.0}) {
    EmbossWrapSpec spec;
    spec.feature = "F7";
    spec.frame.origin = origin.Translated(gp_Vec(0.0, 10.0, 0.0));
    spec.frame.x_axis = gp_Dir(0.0, 0.0, 1.0);
    spec.frame.y_axis = gp_Dir(1.0, 0.0, 0.0);
    spec.regions = {holed, circle};
    spec.axis = gp_Ax1(origin, gp_Dir(1.0, 0.0, 0.0));
    spec.radius = 10.0;
    spec.to_radius = to;
    const ShapePtr tool = wrapped_emboss(spec);
    CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
    CHECK(solids(tool->occt()) == 2);
    const double area = 20.0 - 6.0 + test::kPi * 1.5 * 1.5;
    CHECK_NEAR_TOL(mass_properties(*tool).volume, wrapped_volume(area, 10.0, to), 1e-6);
    CHECK(tool->find_faces("F7:side(c9)").size() == 1);
    CHECK(tool->find_faces("F7:end(r3)").size() == 1);
    CHECK(tool->find_faces("F7:side(hc1)").size() == 1);
  }
}

void test_a_bore_and_a_sketch_off_the_cylinder() {
  // Raised into a bore of radius 10 (towards the axis) from a sketch plane
  // 30 away from it: lengths are the cylinder's, wherever the sketch lies.
  EmbossWrapSpec spec = spec_on_y({rectangle(-2.0, 5.0, 4.0, 5.0)}, 9.5);
  spec.frame.origin = gp_Pnt(0.0, 30.0, 0.0);
  const ShapePtr tool = wrapped_emboss(spec);
  CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
  CHECK_NEAR(mass_properties(*tool).volume, wrapped_volume(20.0, 10.0, 9.5));
  // Every point of the tool lies on the +Y side.
  Bnd_Box box;
  BRepBndLib::Add(tool->occt(), box);
  double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  CHECK(ymin > 9.0);
  CHECK(zmin > 4.9 && zmax < 10.1);
}

// The glyph outlines of a text (the bundled font, `height` mm high from a
// baseline at y) as regions, one per letter, its counters as holes, named
// r_<letter>; `left` the letters' flat extents along x.
std::vector<Region> text_regions(const std::string& text, double height, double x, double y,
                                 std::vector<std::pair<double, double>>& extents) {
  const TextOutlines outlines = text_outlines("", false, false, text);
  std::vector<Region> regions;
  double pen = 0.0;
  for (std::size_t k = 0; k < outlines.glyphs.size(); ++k) {
    const GlyphOutline& glyph = outlines.glyphs[k];
    std::vector<Loop> loops;
    std::vector<double> areas;
    std::vector<std::vector<gp_Pnt2d>> samples;
    double low = 1e300;
    double high = -1e300;
    int piece_number = 0;
    for (const auto& contour : glyph.contours) {
      Loop loop;
      std::vector<gp_Pnt2d> points;
      for (const auto& piece : contour) {
        std::vector<gp_Pnt2d> placed;
        for (const gp_Pnt2d& p : piece) {
          placed.emplace_back(x + (pen + p.X()) * height, y + p.Y() * height);
        }
        Segment s;
        s.name = text.substr(k, 1) + std::to_string(++piece_number);
        if (placed.size() == 2) {
          s.kind = SegmentKind::Line;
          s.start = placed[0];
          s.end = placed[1];
        } else {
          s.kind = SegmentKind::BSpline;
          s.degree = static_cast<int>(placed.size()) - 1;
          s.poles = placed;
          s.knots = {0.0, 1.0};
          s.multiplicities = {s.degree + 1, s.degree + 1};
        }
        loop.segments.push_back(s);
        // Points along the piece (de Casteljau) for its extent and area.
        for (int i = 0; i < 64; ++i) {
          std::vector<gp_Pnt2d> q = placed;
          const double t = i / 64.0;
          for (std::size_t n = q.size() - 1; n > 0; --n) {
            for (std::size_t j = 0; j < n; ++j) {
              q[j] = gp_Pnt2d(q[j].X() + t * (q[j + 1].X() - q[j].X()), q[j].Y() + t * (q[j + 1].Y() - q[j].Y()));
            }
          }
          points.push_back(q[0]);
          low = std::min(low, q[0].X());
          high = std::max(high, q[0].X());
        }
      }
      double area = 0.0;
      for (std::size_t i = 0; i < points.size(); ++i) {
        const gp_Pnt2d& p = points[i];
        const gp_Pnt2d& q = points[(i + 1) % points.size()];
        area += p.X() * q.Y() - q.X() * p.Y();
      }
      loops.push_back(loop);
      areas.push_back(area / 2.0);
      samples.push_back(points);
    }
    pen += glyph.advance;
    if (loops.empty()) {
      continue;
    }
    // The largest contour bounds the letter; the others are its counters.
    std::size_t outer = 0;
    for (std::size_t i = 1; i < areas.size(); ++i) {
      if (std::abs(areas[i]) > std::abs(areas[outer])) {
        outer = i;
      }
    }
    Region region;
    region.name = "r_" + text.substr(k, 1);
    region.loops.push_back(loops[outer]);
    for (std::size_t i = 0; i < loops.size(); ++i) {
      if (i != outer) {
        region.loops.push_back(loops[i]);
      }
    }
    regions.push_back(region);
    extents.emplace_back(low, high);
  }
  return regions;
}

// mitcad#473: "ABC" wrapped onto a cylinder 30 mm across and raised 1 mm.
// The letters' outer faces lie on the cylinder of radius 16, and each
// letter spans the angle of its flat width over the radius 15.
void test_text_wrapped_on_a_cylinder() {
  std::vector<std::pair<double, double>> extents;
  const std::vector<Region> regions = text_regions("ABC", 10.0, -10.0, 5.0, extents);
  CHECK(regions.size() == 3);
  EmbossWrapSpec spec;
  spec.feature = "F5";
  spec.frame.origin = gp_Pnt(0.0, 15.0, 0.0);
  spec.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.regions = regions;
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  spec.radius = 15.0;
  spec.to_radius = 16.0;
  const ShapePtr tool = wrapped_emboss(spec);
  CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
  CHECK(solids(tool->occt()) == 3);
  for (std::size_t k = 0; k < regions.size(); ++k) {
    const std::string& name = regions[k].name;
    const std::vector<int> tops = tool->find_faces("F5:end(" + name + ")");
    CHECK(tops.size() == 1);
    if (tops.size() != 1) {
      continue;
    }
    const TopoDS_Face top = tool->face(tops.front());
    const BRepAdaptor_Surface surface(top);
    CHECK(surface.GetType() == GeomAbs_Cylinder);
    // Points of the face's edges: on the cylinder of radius 16 within
    // 1e-4 mm, and their angles from +Y (s along -X) span the letter.
    double low = 1e300;
    double high = -1e300;
    double worst = 0.0;
    for (TopExp_Explorer e(top, TopAbs_EDGE); e.More(); e.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
      for (int i = 0; i <= 256; ++i) {
        const gp_Pnt p = curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 256.0);
        worst = std::max(worst, std::abs(std::hypot(p.X(), p.Y()) - 16.0));
        const double angle = std::atan2(-p.X(), p.Y());
        low = std::min(low, angle);
        high = std::max(high, angle);
      }
    }
    CHECK(worst < 1e-4);
    const double flat = (extents[k].second - extents[k].first) / 15.0;
    if (std::abs((high - low) - flat) > 1e-4) {
      std::printf("letter %s: angular width %.7f, flat width over the radius %.7f\n", name.c_str(), high - low, flat);
    }
    CHECK(std::abs((high - low) - flat) < 1e-4);
    // And where: the letter's middle at its flat middle's angle.
    const double middle = (extents[k].first + extents[k].second) / 2.0 / 15.0;
    CHECK(std::abs((high + low) / 2.0 - middle) < 1e-4);
  }
}

// mitcad#473: a rectangle developed onto a cone and raised along its
// normals. The cone of half angle 30 degrees about Z, its apex at the
// origin, opening upwards; the sketch beside it at the height 20 (radius
// 20 tan 30). Raised by 1: every point of the top face lies 1 off the
// cone; the face's area is the rectangle's scaled by the offset cone's
// spread at that distance, and the volume about the rectangle's area by
// the depth.
void test_a_rectangle_developed_on_a_cone() {
  const double angle = test::kPi / 6.0;
  const double r0 = 20.0 * std::tan(angle);
  EmbossWrapSpec spec;
  spec.feature = "F6";
  spec.frame.origin = gp_Pnt(0.0, r0, 20.0);
  spec.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.regions = {rectangle(-3.0, -2.0, 6.0, 4.0)};
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  spec.radius = r0;
  spec.to_radius = r0 + 1.0;
  spec.half_angle = angle;
  for (const double offset : {1.0, -1.0}) {
    spec.to_radius = r0 + offset;
    const ShapePtr tool = wrapped_emboss(spec);
    CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
    CHECK(solids(tool->occt()) == 1);
    CHECK(tool->find_faces("F6:end(r1)").size() == 1);
    CHECK(tool->find_faces("F6:side(r1c1)").size() == 1);
    // The bottom face lies on the cone: area 24 (a development keeps
    // areas), the volume about 24 by the depth.
    const std::vector<int> bottom = tool->find_faces("F6:start(r1)");
    CHECK(bottom.size() == 1);
    if (!bottom.empty()) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(tool->face(bottom.front()), props);
      CHECK_NEAR_TOL(props.Mass(), 24.0, 1e-6);
    }
    const double volume = volume_of(tool->occt());
    CHECK(std::abs(volume - 24.0) < 24.0 * 0.15);
    // Points of the top face's edges: 1 from the cone.
    const std::vector<int> top = tool->find_faces("F6:end(r1)");
    double worst = 0.0;
    if (!top.empty()) {
      for (TopExp_Explorer e(tool->face(top.front()), TopAbs_EDGE); e.More(); e.Next()) {
        const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
        for (int i = 0; i <= 64; ++i) {
          const gp_Pnt p = curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 64.0);
          // Distance from the cone z = r / tan(angle): (r cos - z sin).
          const double distance = std::hypot(p.X(), p.Y()) * std::cos(angle) - p.Z() * std::sin(angle);
          worst = std::max(worst, std::abs(distance - offset));
        }
      }
    }
    CHECK(worst < 1e-6);
  }
  EmbossWrapSpec past = spec;
  past.regions = {rectangle(-3.0, -60.0, 6.0, 4.0)};
  past.to_radius = r0 + 1.0;
  CHECK(test::throws_with([&] { wrapped_emboss(past); }, "apex"));
}

// mitcad#5404: the frame of a plane tangent to the cone of half angle
// `angle` about Z (its apex at the origin, opening upwards) along the
// generator in the XZ plane on the +X side: the origin on that generator
// at the height 20, y up the generator, x round the cone (+Y), so that the
// normal x × y = (cos, 0, -sin) points out of the cone.
Frame tangent_frame(double angle) {
  Frame frame;
  frame.origin = gp_Pnt(20.0 * std::tan(angle), 0.0, 20.0);
  frame.x_axis = gp_Dir(0.0, 1.0, 0.0);
  frame.y_axis = gp_Dir(std::sin(angle), 0.0, std::cos(angle));
  return frame;
}

double surface_area(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// The cone's point (half angle `angle` about Z, apex at the origin) where
// the development laid against it along the generator at +X, rho0 from
// the apex, puts the flat point (s, t): turned by atan2(s, t + rho0) /
// sin(angle) about Z towards +Y, hypot(s, t + rho0) from the apex.
gp_Pnt developed_point(double angle, double rho0, double s, double t) {
  const double rho = std::hypot(s, t + rho0);
  const double turn = std::atan2(s, t + rho0) / std::sin(angle);
  const double r = rho * std::sin(angle);
  return gp_Pnt(r * std::cos(turn), r * std::sin(turn), rho * std::cos(angle));
}

// mitcad#5404: a rectangle on a plane tangent to a cone, raised and sunk.
// The plane is the cone's development along the generator it touches: the
// foot keeps the rectangle's area (24) and its edges' lengths along the
// generator (4) and round the cone (6), its corners lie where the
// development rolled onto the cone along that generator puts them, and
// the top lies the depth off the cone. The same plane with its normal
// into the cone is taken too, and a plane at another slant is refused.
void test_a_rectangle_on_a_plane_tangent_to_a_cone() {
  const double angle = test::kPi / 6.0;
  const double r0 = 20.0 * std::tan(angle);
  const double rho0 = 20.0 / std::cos(angle);
  EmbossWrapSpec spec;
  spec.feature = "F8";
  spec.frame = tangent_frame(angle);
  spec.regions = {rectangle(-3.0, -2.0, 6.0, 4.0)};
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  spec.radius = r0;
  spec.half_angle = angle;
  std::vector<gp_Pnt> corners;
  for (const double s : {-3.0, 3.0}) {
    for (const double t : {-2.0, 2.0}) {
      corners.push_back(developed_point(angle, rho0, s, t));
    }
  }
  for (const double offset : {1.0, -1.0}) {
    spec.to_radius = r0 + offset;
    const ShapePtr tool = wrapped_emboss(spec);
    CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
    CHECK(solids(tool->occt()) == 1);
    CHECK(tool->find_faces("F8:end(r1)").size() == 1);
    const std::vector<int> bottom = tool->find_faces("F8:start(r1)");
    CHECK(bottom.size() == 1);
    if (bottom.empty()) {
      continue;
    }
    const TopoDS_Face& foot = tool->face(bottom.front());
    CHECK_NEAR_TOL(surface_area(foot), 24.0, 1e-6);
    std::vector<double> lengths;
    for (TopExp_Explorer e(foot, TopAbs_EDGE); e.More(); e.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
      lengths.push_back(GCPnts_AbscissaPoint::Length(curve));
    }
    std::sort(lengths.begin(), lengths.end());
    CHECK(lengths.size() == 4);
    if (lengths.size() == 4) {
      CHECK_NEAR_TOL(lengths[0], 4.0, 1e-5);
      CHECK_NEAR_TOL(lengths[1], 4.0, 1e-5);
      CHECK_NEAR_TOL(lengths[2], 6.0, 1e-5);
      CHECK_NEAR_TOL(lengths[3], 6.0, 1e-5);
    }
    double worst_corner = 0.0;
    int vertices = 0;
    for (TopExp_Explorer v(foot, TopAbs_VERTEX); v.More(); v.Next()) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
      double nearest = 1e9;
      for (const gp_Pnt& corner : corners) {
        nearest = std::min(nearest, p.Distance(corner));
      }
      worst_corner = std::max(worst_corner, nearest);
      ++vertices;
    }
    CHECK(vertices >= 4);
    CHECK(worst_corner < 1e-6);
    // Points of the top face's edges: the depth from the cone.
    const std::vector<int> top = tool->find_faces("F8:end(r1)");
    double worst = 0.0;
    if (!top.empty()) {
      for (TopExp_Explorer e(tool->face(top.front()), TopAbs_EDGE); e.More(); e.Next()) {
        const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
        for (int i = 0; i <= 64; ++i) {
          const gp_Pnt p =
              curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 64.0);
          const double distance = std::hypot(p.X(), p.Y()) * std::cos(angle) - p.Z() * std::sin(angle);
          worst = std::max(worst, std::abs(distance - offset));
        }
      }
    }
    CHECK(worst < 1e-6);
  }
  // The same plane seen from inside the cone (its normal into it): the
  // profiles lie on the same place of the cone, mirrored on it.
  EmbossWrapSpec inside = spec;
  inside.to_radius = r0 + 1.0;
  inside.frame.x_axis = gp_Dir(0.0, -1.0, 0.0);
  const ShapePtr seen = wrapped_emboss(inside);
  CHECK(BRepCheck_Analyzer(seen->occt()).IsValid());
  const std::vector<int> foot = seen->find_faces("F8:start(r1)");
  CHECK(foot.size() == 1);
  if (!foot.empty()) {
    CHECK_NEAR_TOL(surface_area(seen->face(foot.front())), 24.0, 1e-6);
  }
  // A plane through the same generator at 45 degrees to the axis's
  // normal plane meets the cone of 30 degrees: neither parallel to its
  // axis nor tangent to it.
  EmbossWrapSpec slanted = inside;
  slanted.frame = tangent_frame(test::kPi / 4.0);
  slanted.frame.origin = spec.frame.origin;
  CHECK(test::throws_with([&] { wrapped_emboss(slanted); }, "parallel to its axis or tangent to the cone"));
}

void test_refusals() {
  EmbossWrapSpec across = spec_on_y({rectangle(-2.0, 5.0, 4.0, 5.0)}, 11.0);
  across.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0));
  CHECK(test::throws_with([&] { wrapped_emboss(across); }, "parallel to its axis"));
  const EmbossWrapSpec wide = spec_on_y({rectangle(-40.0, 5.0, 80.0, 5.0)}, 11.0);
  CHECK(test::throws_with([&] { wrapped_emboss(wide); }, "wider than its circumference"));
  const EmbossWrapSpec flat = spec_on_y({rectangle(-2.0, 5.0, 4.0, 5.0)}, 10.0);
  CHECK(test::throws_with([&] { wrapped_emboss(flat); }, "no depth"));
}

// --- Projection onto any face (mitcad#1091)

// Points inside a face: a grid over its parameters, those inside it.
std::vector<gp_Pnt> inner_points(const TopoDS_Face& face) {
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
  const BRepAdaptor_Surface surface(face);
  std::vector<gp_Pnt> points;
  constexpr int kGrid = 12;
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

// The one face of a tool a name gives.
TopoDS_Face face_named(const Shape& tool, const std::string& name) {
  const std::vector<int> found = tool.find_faces(name);
  CHECK(found.size() == 1);
  return found.empty() ? TopoDS_Face() : tool.face(found.front());
}

double area_of(const TopoDS_Face& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// A ball of radius 20 about the origin (the sphere's poles on Z, its seam
// on +X), its face named F1:side0.
Shape ball() {
  const TopoDS_Shape solid = BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, 0.0), 20.0).Shape();
  const TopExp_Explorer face(solid, TopAbs_FACE);
  return Shape(solid, {{face.Current(), {"F1:side0"}}});
}

// The spec of a sketch on XY (normal +Z) projected along +Z onto `face`.
EmbossProjectSpec projection_on_xy(const std::vector<Region>& regions, const std::string& face, double depth) {
  EmbossProjectSpec spec;
  spec.feature = "F3";
  spec.regions = regions;
  spec.face = face;
  spec.direction = gp_Vec(0.0, 0.0, 1.0);
  spec.depth = depth;
  return spec;
}

// A square projected onto the ball along +Z from the XY plane through its
// centre (the upper half, the nearest ahead) and raised or sunk 1 along the
// sphere's normals: the top lies on the sphere of radius 21 (or 19), the
// bottom on the ball over the square, and the walls along the radii, so
// the volume is the bottom's solid angle (its area / 20^2) times
// |R^3 - 20^3| / 3. Off the pole and the seam, and over the pole.
void test_a_square_projected_onto_a_sphere() {
  const Shape body = ball();
  for (const double depth : {1.0, -1.0}) {
    const ShapePtr tool = projected_emboss(body, projection_on_xy({rectangle(3.0, 3.0, 6.0, 6.0)}, "F1:side0", depth));
    CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
    CHECK(solids(tool->occt()) == 1);
    for (int i = 1; i <= 4; ++i) {
      CHECK(tool->find_faces("F3:side(r1c" + std::to_string(i) + ")").size() == 1);
    }
    const TopoDS_Face bottom = face_named(*tool, "F3:start(r1)");
    const TopoDS_Face top = face_named(*tool, "F3:end(r1)");
    const std::vector<gp_Pnt> on_ball = inner_points(bottom);
    const std::vector<gp_Pnt> over = inner_points(top);
    CHECK(on_ball.size() > 10 && over.size() > 10);
    double worst = 0.0;
    for (const gp_Pnt& p : on_ball) {
      worst = std::max(worst, std::abs(p.Distance(gp::Origin()) - 20.0));
      CHECK(p.Z() > 0.0 && p.X() > 3.0 - 1e-6 && p.X() < 9.0 + 1e-6 && p.Y() > 3.0 - 1e-6 && p.Y() < 9.0 + 1e-6);
    }
    for (const gp_Pnt& p : over) {
      worst = std::max(worst, std::abs(p.Distance(gp::Origin()) - (20.0 + depth)));
    }
    CHECK(worst < 1e-6);
    const double outer = depth > 0.0 ? 21.0 : 20.0;
    const double inner = depth > 0.0 ? 20.0 : 19.0;
    const double shell = area_of(bottom) / 400.0 * (std::pow(outer, 3) - std::pow(inner, 3)) / 3.0;
    CHECK_NEAR_TOL(volume_of(tool->occt()), shell, 1e-5);
    // Joined to the ball (raised) or cut from it (sunk).
    const double before = volume_of(body.occt());
    if (depth > 0.0) {
      BRepAlgoAPI_Fuse fuse(body.occt(), tool->occt());
      CHECK(fuse.IsDone() && BRepCheck_Analyzer(fuse.Shape()).IsValid());
      CHECK_NEAR_TOL(volume_of(fuse.Shape()) - before, shell, 1e-5);
    } else {
      BRepAlgoAPI_Cut cut(body.occt(), tool->occt());
      CHECK(cut.IsDone() && BRepCheck_Analyzer(cut.Shape()).IsValid());
      CHECK_NEAR_TOL(before - volume_of(cut.Shape()), shell, 1e-5);
    }
  }
  // Over the pole (the seam runs through the square: walls may come in
  // pieces).
  const ShapePtr pole = projected_emboss(body, projection_on_xy({rectangle(-5.0, -5.0, 10.0, 10.0)}, "F1:side0", 1.0));
  CHECK(BRepCheck_Analyzer(pole->occt()).IsValid());
  CHECK(solids(pole->occt()) == 1);
  CHECK(!pole->find_faces("F3:side(r1c2)").empty());
  double worst = 0.0;
  for (const gp_Pnt& p : inner_points(face_named(*pole, "F3:end(r1)"))) {
    worst = std::max(worst, std::abs(p.Distance(gp::Origin()) - 21.0));
  }
  CHECK(worst < 1e-6);
  // Bounds: the top reaches the pole of the sphere of radius 21.
  Bnd_Box box;
  BRepBndLib::AddOptimal(pole->occt(), box, false, false);
  double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  CHECK(std::abs(zmax - 21.0) < 1e-5);
}

// A bump: a B-spline face over [-20, 20] x [-20, 20], 6 high in the middle,
// its normal up; named F1:bump.
occ::handle<Geom_BSplineSurface> bump_surface() {
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 4);
  for (int i = 1; i <= 4; ++i) {
    for (int j = 1; j <= 4; ++j) {
      const bool middle = (i == 2 || i == 3) && (j == 2 || j == 3);
      poles(i, j) = gp_Pnt(-20.0 + 40.0 * (i - 1) / 3.0, -20.0 + 40.0 * (j - 1) / 3.0, middle ? 6.0 : 0.0);
    }
  }
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 1.0;
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities(1) = 4;
  multiplicities(2) = 4;
  return new Geom_BSplineSurface(poles, knots, knots, multiplicities, multiplicities, 3, 3);
}

Shape bump() {
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(bump_surface(), Precision::Confusion()).Face();
  return Shape(face, {{face, {"F1:bump"}}});
}

// A square projected onto the bump along +Z and raised 1 along its
// normals: every point of the top lies 1 from the bump, the bottom on it
// over the square.
void test_a_square_projected_onto_a_bspline_face() {
  const Shape body = bump();
  const occ::handle<Geom_BSplineSurface> surface = bump_surface();
  const ShapePtr tool = projected_emboss(body, projection_on_xy({rectangle(-3.0, -3.0, 6.0, 6.0)}, "F1:bump", 1.0));
  CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
  CHECK(solids(tool->occt()) == 1);
  for (int i = 1; i <= 4; ++i) {
    CHECK(tool->find_faces("F3:side(r1c" + std::to_string(i) + ")").size() == 1);
  }
  const std::vector<gp_Pnt> on_bump = inner_points(face_named(*tool, "F3:start(r1)"));
  const std::vector<gp_Pnt> over = inner_points(face_named(*tool, "F3:end(r1)"));
  CHECK(on_bump.size() > 10 && over.size() > 10);
  double worst = 0.0;
  for (const gp_Pnt& p : on_bump) {
    GeomAPI_ProjectPointOnSurf projection(p, surface);
    CHECK(projection.NbPoints() > 0);
    if (projection.NbPoints() > 0) {
      worst = std::max(worst, projection.LowerDistance());
    }
    CHECK(p.X() > -3.0 - 1e-6 && p.X() < 3.0 + 1e-6 && p.Y() > -3.0 - 1e-6 && p.Y() < 3.0 + 1e-6);
  }
  for (const gp_Pnt& p : over) {
    GeomAPI_ProjectPointOnSurf projection(p, surface);
    CHECK(projection.NbPoints() > 0);
    if (projection.NbPoints() > 0) {
      worst = std::max(worst, std::abs(projection.LowerDistance() - 1.0));
    }
    // Above the bump.
    CHECK(p.Z() > 1.0);
  }
  CHECK(worst < 1e-6);
  // The volume about the bottom's area by the depth.
  const double bottom = area_of(face_named(*tool, "F3:start(r1)"));
  CHECK(std::abs(volume_of(tool->occt()) - bottom) < 0.05 * bottom);
}

// Along a direction off the sketch normal: a 4 x 4 square at the origin of
// XY projected along (1, 0, 1) onto the top of a box 10 high lands 10
// further along X; raised 1 along the top's normal (straight up).
void test_a_direction_shifts_the_projection() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -20.0, 0.0), 40.0, 40.0, 10.0).Shape();
  TopoDS_Face top;
  for (TopExp_Explorer f(box, TopAbs_FACE); f.More(); f.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(f.Current(), props);
    if (std::abs(props.CentreOfMass().Z() - 10.0) < 1e-9) {
      top = TopoDS::Face(f.Current());
    }
  }
  CHECK(!top.IsNull());
  const Shape body(box, {{top, {"F1:top"}}});
  EmbossProjectSpec spec = projection_on_xy({rectangle(0.0, 0.0, 4.0, 4.0)}, "F1:top", 1.0);
  for (const bool slanted : {false, true}) {
    spec.direction = slanted ? gp_Vec(1.0, 0.0, 1.0) : gp_Vec(0.0, 0.0, 1.0);
    const ShapePtr tool = projected_emboss(body, spec);
    CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
    CHECK_NEAR(volume_of(tool->occt()), 16.0);
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face_named(*tool, "F3:start(r1)"), props);
    CHECK_NEAR(props.Mass(), 16.0);
    const gp_Pnt centre = props.CentreOfMass();
    const double x = slanted ? 12.0 : 2.0;
    CHECK(std::abs(centre.X() - x) < 1e-6 && std::abs(centre.Y() - 2.0) < 1e-6 && std::abs(centre.Z() - 10.0) < 1e-6);
    Bnd_Box bounds;
    BRepBndLib::AddOptimal(tool->occt(), bounds, false, false);
    double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
    bounds.Get(xmin, ymin, zmin, xmax, ymax, zmax);
    CHECK(std::abs(xmin - (x - 2.0)) < 1e-6 && std::abs(xmax - (x + 2.0)) < 1e-6);
    CHECK(std::abs(zmin - 10.0) < 1e-6 && std::abs(zmax - 11.0) < 1e-6);
  }
}

// mitcad#1154: along a slanted direction "nearest ahead of the sketch
// plane" is measured along the direction's lines. A 6 x 6 square on XY
// about (-45, 0) projected along (1, 0, 1) onto a ball of radius 20 about
// (-30, 0, 30): the line from the square's middle meets the ball's
// underside at z = 10.5 and its top at z = 34.5, both ahead of the plane,
// so the emboss stands on the underside, below the ball's centre (a
// measure along the direction alone put the underside behind the plane
// and the top ahead, and built it on the top). Raised 1 along the
// sphere's normals, the walls along its radii: the volume is the bottom's
// solid angle times (21^3 - 20^3) / 3.
void test_a_slanted_direction_takes_the_near_side_of_a_ball() {
  const gp_Pnt centre(-30.0, 0.0, 30.0);
  const TopoDS_Shape solid = BRepPrimAPI_MakeSphere(centre, 20.0).Shape();
  const TopExp_Explorer ball_face(solid, TopAbs_FACE);
  const Shape body(solid, {{ball_face.Current(), {"F1:side0"}}});
  EmbossProjectSpec spec = projection_on_xy({rectangle(-48.0, -3.0, 6.0, 6.0)}, "F1:side0", 1.0);
  spec.direction = gp_Vec(1.0, 0.0, 1.0);
  const ShapePtr tool = projected_emboss(body, spec);
  CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
  CHECK(solids(tool->occt()) == 1);
  const TopoDS_Face bottom = face_named(*tool, "F3:start(r1)");
  GProp_GProps props;
  BRepGProp::SurfaceProperties(bottom, props);
  CHECK(props.CentreOfMass().Z() < 30.0);
  // Every point of the bottom on the ball, on its underside.
  const std::vector<gp_Pnt> on_ball = inner_points(bottom);
  CHECK(on_ball.size() > 10);
  double worst = 0.0;
  for (const gp_Pnt& p : on_ball) {
    worst = std::max(worst, std::abs(p.Distance(centre) - 20.0));
    CHECK(p.Z() < 30.0);
  }
  CHECK(worst < 1e-6);
  for (int i = 1; i <= 4; ++i) {
    CHECK(!tool->find_faces("F3:side(r1c" + std::to_string(i) + ")").empty());
  }
  const double shell = area_of(bottom) / 400.0 * (std::pow(21.0, 3) - std::pow(20.0, 3)) / 3.0;
  CHECK_NEAR_TOL(volume_of(tool->occt()), shell, 1e-5);
  Bnd_Box bounds;
  BRepBndLib::AddOptimal(tool->occt(), bounds, false, false);
  double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
  bounds.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  CHECK(zmax < 30.0);
}

// mitcad#1154: a point inside a face whose inside the grid over its
// parameters misses: a strip 0.01 wide along two edges of a 10 x 10 square
// (an L), every grid point at least 0.5 from its edges. The point lies in
// the strip, inside the face, and the normal is the plane's.
void test_a_point_inside_a_sliver() {
  BRepBuilderAPI_MakePolygon polygon;
  polygon.Add(gp_Pnt(0.0, 0.0, 0.0));
  polygon.Add(gp_Pnt(10.0, 0.0, 0.0));
  polygon.Add(gp_Pnt(10.0, 0.01, 0.0));
  polygon.Add(gp_Pnt(0.01, 0.01, 0.0));
  polygon.Add(gp_Pnt(0.01, 10.0, 0.0));
  polygon.Add(gp_Pnt(0.0, 10.0, 0.0));
  polygon.Close();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(gp_Pln(gp::XOY()), polygon.Wire(), true).Face();
  gp_Pnt point;
  gp_Vec normal;
  CHECK(detail::inner_point(face, point, normal));
  CHECK(std::abs(point.Z()) < 1e-6);
  const bool in_strip = point.X() > -1e-6 && point.Y() > -1e-6 && point.X() < 10.0 + 1e-6 && point.Y() < 10.0 + 1e-6 &&
                        (point.X() < 0.01 + 1e-6 || point.Y() < 0.01 + 1e-6);
  CHECK(in_strip);
  // The plane's parameters are its x and y.
  BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
  CHECK(inside.Perform(gp_Pnt2d(point.X(), point.Y())) == TopAbs_IN);
  CHECK(std::abs(std::abs(normal.Z()) - 1.0) < 1e-6);
}

// Profiles that fall partly off the face, or past where it turns away from
// the direction, or miss it, are refused with their region named; the
// direction must cross the sketch plane.
void test_projection_refusals() {
  const Shape sphere = ball();
  CHECK(test::throws_with(
      [&] { projected_emboss(sphere, projection_on_xy({rectangle(15.0, -5.0, 10.0, 10.0)}, "F1:side0", 1.0)); },
      "the profile r1 falls partly off face F1:side0"));
  CHECK(test::throws_with(
      [&] { projected_emboss(sphere, projection_on_xy({rectangle(30.0, 30.0, 6.0, 6.0)}, "F1:side0", 1.0)); },
      "the profile r1 misses face F1:side0"));
  const Shape surface = bump();
  CHECK(test::throws_with(
      [&] { projected_emboss(surface, projection_on_xy({rectangle(17.0, -3.0, 6.0, 6.0)}, "F1:bump", 1.0)); },
      "the profile r1 falls partly off face F1:bump"));
  EmbossProjectSpec sideways = projection_on_xy({rectangle(3.0, 3.0, 6.0, 6.0)}, "F1:side0", 1.0);
  sideways.direction = gp_Vec(1.0, 0.0, 0.0);
  CHECK(test::throws_with([&] { projected_emboss(sphere, sideways); }, "lies in the sketch plane"));
  CHECK(test::throws_with(
      [&] { projected_emboss(sphere, projection_on_xy({rectangle(3.0, 3.0, 6.0, 6.0)}, "F1:side9", 1.0)); },
      "no face F1:side9"));
}


// The refusal of a wrapped emboss whose narrowing taper closes the whole
// profile (region r1) before its depth (mitcad#3868): the message a person
// reads asks for a smaller Depth or a Taper Angle closer to zero, without
// the region's name, which the detail keeps with the top's collapse.
constexpr const char* kClosesBeforeDepth = "the taper closes the whole profile before the emboss reaches its Depth; "
                                           "make the Depth smaller or the Taper Angle closer to zero";

template <typename F>
bool closes_before_depth(F&& f) {
  try {
    f();
  } catch (const std::exception& error) {
    const std::string text = error.what();
    const std::string said = error_message(text);
    if (said == kClosesBeforeDepth && said.find("r1") == std::string::npos &&
        text.find("the taper collapses the profile r1") != std::string::npos) {
      return true;
    }
    std::fprintf(stderr, "unexpected error: %s\n", text.c_str());
    return false;
  }
  std::fprintf(stderr, "no error, expected: %s\n", kClosesBeforeDepth);
  return false;
}

// Tapers (mitcad#1547). The 10 x 10 square about the sketch's origin on a
// plane tangent to a cylinder of radius 25 about Z at +Y, raised 45 to the
// radius 70: at 0 its top is 10 * 70 / 25 = 28 wide around the axis and 10
// along it; a taper t moves the top's edges d = 45 tan(t) outwards within
// the top cylinder, so the top is 28 + 2 d by 10 + 2 d (positive widens,
// as an extrusion's taper).
EmbossWrapSpec tapered_square(double taper) {
  EmbossWrapSpec spec;
  spec.feature = "F5";
  spec.frame.origin = gp_Pnt(0.0, 25.0, 0.0);
  spec.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.regions = {rectangle(-5.0, -5.0, 10.0, 10.0)};
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  spec.radius = 25.0;
  spec.to_radius = 70.0;
  spec.taper = taper;
  return spec;
}

// The volume between a patch of the cylinder of radius r (half angle a0
// about the axis, half height h0) and one of the cylinder R > r (a1, h1),
// joined by the planes through the axis-parallel edges and ruled walls
// between the arcs by the arcs' angles, by the divergence theorem (V = 1/3
// of the flux of the position through the faces). A ruled face S = (1 - v)
// B(s) + v T(s) contributes 1/6 of the integral of det[B, B', T] +
// det[B, T', T] over s.
double patch_volume(double r, double a0, double h0, double R, double a1, double h1) {
  const double top = R * (2.0 * a1 * R) * (2.0 * h1) / 3.0;
  const double foot = -r * (2.0 * a0 * r) * (2.0 * h0) / 3.0;
  const double planes = -2.0 / 3.0 * r * R * std::sin(a1 - a0) * (h0 + h1);
  // Gauss-Legendre on 64 pieces of s in [-1, 1].
  static constexpr double kNodes[4] = {-0.8611363115940526, -0.3399810435848563, 0.3399810435848563,
                                       0.8611363115940526};
  static constexpr double kWeights[4] = {0.3478548451374538, 0.6521451548625461, 0.6521451548625461,
                                         0.3478548451374538};
  const auto det = [](const gp_Vec& a, const gp_Vec& b, const gp_Vec& c) { return a.Dot(b.Crossed(c)); };
  double ruled = 0.0;
  constexpr int kPieces = 64;
  for (int i = 0; i < kPieces; ++i) {
    for (int k = 0; k < 4; ++k) {
      const double s = -1.0 + 2.0 * (i + (kNodes[k] + 1.0) / 2.0) / kPieces;
      const gp_Vec b(r * std::cos(a0 * s), r * std::sin(a0 * s), h0);
      const gp_Vec db(-r * a0 * std::sin(a0 * s), r * a0 * std::cos(a0 * s), 0.0);
      const gp_Vec t(R * std::cos(a1 * s), R * std::sin(a1 * s), h1);
      const gp_Vec dt(-R * a1 * std::sin(a1 * s), R * a1 * std::cos(a1 * s), 0.0);
      ruled += kWeights[k] * (det(b, db, t) + det(b, dt, t)) * (2.0 / kPieces) / 2.0;
    }
  }
  // Two such walls, at the top and the bottom of the square alike.
  return top + foot + planes + 2.0 * std::abs(ruled) / 6.0;
}

// The volume of the wrapped 10 x 10 square tapered as above (the foot's
// half width w and half height h on the cylinder r, the top on R, its edges
// moved by `shift`).
double tapered_volume(double r, double R, double w, double h, double shift) {
  const double a = w / r;
  const double moved = (w * R / r + shift) / R;
  return r < R ? patch_volume(r, a, h, R, moved, h + shift) : patch_volume(R, moved, h + shift, r, a, h);
}

void test_a_tapered_square_on_a_cylinder() {
  // -10 degrees collapses the square along the axis (10 - 2 * 45 tan(10
  // deg) < 0): test_taper_refusals; -5 narrows it.
  for (const double degrees : {0.0, 10.0, -5.0}) {
    const double taper = degrees * test::kPi / 180.0;
    const double shift = 45.0 * std::tan(taper);
    const ShapePtr tool = wrapped_emboss(tapered_square(taper));
    CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
    CHECK(solids(tool->occt()) == 1);
    CHECK(tool->find_faces("F5:start(r1)").size() == 1);
    for (int i = 1; i <= 4; ++i) {
      CHECK(tool->find_faces("F5:side(r1c" + std::to_string(i) + ")").size() == 1);
    }
    // The top's edges: two arcs around the axis, two lines along it.
    double around = 0.0;
    double along = 0.0;
    double arc_length = 0.0;
    double line_length = 0.0;
    int arcs = 0;
    int lines = 0;
    for (TopExp_Explorer e(face_named(*tool, "F5:end(r1)"), TopAbs_EDGE); e.More(); e.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
      const gp_Pnt a = curve.Value(curve.FirstParameter());
      const gp_Pnt b = curve.Value(curve.LastParameter());
      const double length = GCPnts_AbscissaPoint::Length(curve);
      if (std::abs(a.Z() - b.Z()) < 1e-9) {
        around = std::max(around, std::abs(length - (28.0 + 2.0 * shift)));
        arc_length = length;
        ++arcs;
      } else {
        along = std::max(along, std::abs(length - (10.0 + 2.0 * shift)));
        line_length = length;
        ++lines;
      }
    }
    std::printf("taper %+.0f deg: top %.9f around (%.9f), %.9f along (%.9f); volume %.9f (%.9f)\n", degrees,
                arc_length, 28.0 + 2.0 * shift, line_length, 10.0 + 2.0 * shift, volume_of(tool->occt()),
                tapered_volume(25.0, 70.0, 5.0, 5.0, shift));
    CHECK(arcs == 2 && lines == 2);
    CHECK(around < 1e-6);
    CHECK(along < 1e-6);
    // At 0 the volume is the untapered one, A (R^2 - r^2) / (2 r).
    if (degrees == 0.0) {
      CHECK_NEAR(volume_of(tool->occt()), wrapped_volume(100.0, 25.0, 70.0));
    }
    CHECK_NEAR(volume_of(tool->occt()), tapered_volume(25.0, 70.0, 5.0, 5.0, shift));
    // Sunk 20 into the rod (to the radius 5): the floor 2 + 2 d' by
    // 10 + 2 d' (d' = 20 tan(t)), a positive taper widening it too; -10
    // degrees closes it (2 - 2 * 3.5).
    if (degrees < 0.0) {
      EmbossWrapSpec closed = tapered_square(taper);
      closed.to_radius = 5.0;
      CHECK(closes_before_depth([&] { wrapped_emboss(closed); }));
      continue;
    }
    EmbossWrapSpec sunk = tapered_square(taper);
    sunk.to_radius = 5.0;
    const ShapePtr pocket = wrapped_emboss(sunk);
    CHECK(BRepCheck_Analyzer(pocket->occt()).IsValid());
    const double floor_shift = 20.0 * std::tan(taper);
    CHECK_NEAR(volume_of(pocket->occt()), tapered_volume(25.0, 5.0, 5.0, 5.0, floor_shift));
  }
}

// A taper on a cone (half angle 30 degrees): the top's edges lie on the
// top cone, a widening taper adds volume and a narrowing one takes it.
void test_a_tapered_rectangle_on_a_cone() {
  const double angle = test::kPi / 6.0;
  const double r0 = 20.0 * std::tan(angle);
  EmbossWrapSpec spec;
  spec.feature = "F6";
  spec.frame.origin = gp_Pnt(0.0, r0, 20.0);
  spec.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.regions = {rectangle(-3.0, -2.0, 6.0, 4.0)};
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  spec.radius = r0;
  spec.to_radius = r0 + 2.0;
  spec.half_angle = angle;
  const double plain = volume_of(wrapped_emboss(spec)->occt());
  for (const double degrees : {15.0, -15.0}) {
    spec.taper = degrees * test::kPi / 180.0;
    const ShapePtr tool = wrapped_emboss(spec);
    CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
    CHECK(solids(tool->occt()) == 1);
    const double volume = volume_of(tool->occt());
    CHECK(degrees > 0.0 ? volume > plain * 1.05 : volume < plain * 0.95);
    double worst = 0.0;
    for (TopExp_Explorer e(face_named(*tool, "F6:end(r1)"), TopAbs_EDGE); e.More(); e.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
      for (int i = 0; i <= 64; ++i) {
        const gp_Pnt p = curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 64.0);
        const double distance = std::hypot(p.X(), p.Y()) * std::cos(angle) - p.Z() * std::sin(angle);
        worst = std::max(worst, std::abs(distance - 2.0));
      }
    }
    // The top's area: the rectangle stretched around the axis by the top
    // cone's larger distance from its apex (k = (rho0 + 2 cot(30 deg)) /
    // rho0, rho0 = 2 r0) and moved by m = 2 tan(t) on the development:
    // near (6 k + 2 m)(4 + 2 m).
    const double m = 2.0 * std::tan(spec.taper);
    const double k = (2.0 * r0 + 2.0 / std::tan(angle)) / (2.0 * r0);
    const double area = area_of(face_named(*tool, "F6:end(r1)"));
    std::printf("on the cone %+.0f deg: volume %.6f (untapered %.6f), top %.6f (near %.6f), %.3g off the top cone\n",
                degrees, volume, plain, area, (6.0 * k + 2.0 * m) * (4.0 + 2.0 * m), worst);
    CHECK(worst < 1e-6);
    CHECK(std::abs(area - (6.0 * k + 2.0 * m) * (4.0 + 2.0 * m)) < 0.03 * area);
  }
  // Along the generators the rectangle's 4 narrows by 2 m (mitcad#3868):
  // at -40 degrees to 4 - 4 tan(40 deg) = 0.64, at -60 degrees past
  // nothing (4 - 4 tan(60 deg) < 0), which the same refusal as on a
  // cylinder asks to change.
  spec.taper = -40.0 * test::kPi / 180.0;
  const ShapePtr narrow = wrapped_emboss(spec);
  CHECK(BRepCheck_Analyzer(narrow->occt()).IsValid());
  CHECK(solids(narrow->occt()) == 1);
  CHECK(narrow->find_faces("F6:end(r1)").size() == 1);
  spec.taper = -60.0 * test::kPi / 180.0;
  CHECK(closes_before_depth([&] { wrapped_emboss(spec); }));
}

// The reported case of GitHub mitcad/Mitcad#1341 (mitcad#3868): an
// equilateral triangle of 15 mm sides, its base around the axis, wrapped
// onto a cylinder of radius 50 and raised with a narrowing taper. The top
// lies at the radius 50 + d whatever the angle (the Depth is radial). On
// the top's development the triangle is stretched around the axis by k =
// (50 + d) / 50 and its edges move in by d tan(t); its inradius (its area
// over half its perimeter) reaches d tan(t) at d = 4.515 mm for 45
// degrees and 8.047 mm for 30, past which nothing of the profile is left
// at the top: refused, asking for a smaller Depth or a Taper Angle closer
// to zero. (A planar extrusion of the triangle with -45 degrees closes at
// its inradius, 4.330 mm.)
void test_the_reported_triangle_reaches_its_depth() {
  const double h = 7.5 * std::sqrt(3.0);
  Loop loop;
  const gp_Pnt2d corners[3] = {gp_Pnt2d(-7.5, 0.0), gp_Pnt2d(7.5, 0.0), gp_Pnt2d(0.0, h)};
  for (int i = 0; i < 3; ++i) {
    Segment side;
    side.name = "r1c" + std::to_string(i + 1);
    side.start = corners[i];
    side.end = corners[(i + 1) % 3];
    loop.segments.push_back(side);
  }
  Region triangle;
  triangle.name = "r1";
  triangle.loops.push_back(loop);
  struct Case {
    double degrees;
    double depth;
    bool builds;
  };
  for (const Case& c : {Case{-45.0, 4.5, true}, Case{-45.0, 4.51, true}, Case{-45.0, 4.52, false},
                        Case{-45.0, 4.55, false}, Case{-30.0, 5.0, true}, Case{-30.0, 8.0, true},
                        Case{-30.0, 8.1, false}}) {
    EmbossWrapSpec spec;
    spec.feature = "F5";
    spec.frame.origin = gp_Pnt(0.0, 50.0, 0.0);
    spec.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
    spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
    spec.regions = {triangle};
    spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
    spec.radius = 50.0;
    spec.to_radius = 50.0 + c.depth;
    spec.taper = c.degrees * test::kPi / 180.0;
    if (!c.builds) {
      std::printf("the reported triangle at %+.0f deg, %.2f mm: refused\n", c.degrees, c.depth);
      CHECK(closes_before_depth([&] { wrapped_emboss(spec); }));
      continue;
    }
    const ShapePtr tool = wrapped_emboss(spec);
    CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
    CHECK(solids(tool->occt()) == 1);
    CHECK(tool->find_faces("F5:start(r1)").size() == 1);
    for (int i = 1; i <= 3; ++i) {
      CHECK(tool->find_faces("F5:side(r1c" + std::to_string(i) + ")").size() == 1);
    }
    // The top: on the radius 50 + d, the full Depth above the face.
    const TopoDS_Face top = face_named(*tool, "F5:end(r1)");
    double worst = 0.0;
    double highest = 0.0;
    if (!top.IsNull()) {
      for (TopExp_Explorer e(top, TopAbs_EDGE); e.More(); e.Next()) {
        const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
        for (int i = 0; i <= 16; ++i) {
          const gp_Pnt p =
              curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 16.0);
          const double radius = std::hypot(p.X(), p.Y());
          worst = std::max(worst, std::abs(radius - (50.0 + c.depth)));
          highest = std::max(highest, radius);
        }
      }
    }
    std::printf("the reported triangle at %+.0f deg, %.2f mm: top at the radius %.9f, %.3g off, area %.6g\n",
                c.degrees, c.depth, highest, worst, top.IsNull() ? 0.0 : area_of(top));
    CHECK(!top.IsNull() && area_of(top) > 0.0);
    CHECK(worst < 1e-6);
  }
}

// Curves and letters tapered on a cylinder of radius 15 raised to 16: a
// circle (its top a circle of the moved radius on the development), a
// rectangle with a hole, and the letters "ABC": valid solids, more volume
// widened and less narrowed, named as without the taper.
void test_curves_and_letters_tapered() {
  std::vector<std::pair<double, double>> extents;
  std::vector<Region> regions = text_regions("ABC", 10.0, -10.0, 5.0, extents);
  Region holed = rectangle(-36.0, 5.0, 6.0, 6.0, "r2");
  Region hole = rectangle(-34.0, 7.0, 2.0, 2.0, "h");
  holed.loops.push_back(hole.loops.front());
  Region circle = circle_region(34.0, 8.0, 2.0);
  circle.name = "r3";
  circle.loops.front().segments.front().name = "c9";
  regions.push_back(holed);
  regions.push_back(circle);
  EmbossWrapSpec spec;
  spec.feature = "F5";
  spec.frame.origin = gp_Pnt(0.0, 15.0, 0.0);
  spec.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.regions = regions;
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  spec.radius = 15.0;
  spec.to_radius = 16.0;
  const double plain = volume_of(wrapped_emboss(spec)->occt());
  // Short edges of the letters' outlines drop out where the moved edges'
  // corners pass each other (the B's at 5 degrees outwards).
  for (const double degrees : {5.0, -5.0, 20.0, -10.0}) {
    spec.taper = degrees * test::kPi / 180.0;
    const ShapePtr tool = wrapped_emboss(spec);
    CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
    CHECK(solids(tool->occt()) == 5);
    const double volume = volume_of(tool->occt());
    std::printf("curves and letters %+.0f deg: volume %.6f (untapered %.6f)\n", degrees, volume, plain);
    CHECK(degrees > 0.0 ? volume > plain : volume < plain);
    for (const char* name : {"F5:end(r_A)", "F5:end(r_B)", "F5:end(r_C)", "F5:end(r2)", "F5:end(r3)", "F5:side(c9)",
                             "F5:side(hc1)"}) {
      CHECK(tool->find_faces(name).size() == 1);
    }
    // The circle's top: on the top's development the circle stretched
    // around the axis to an ellipse of half axes 2 * 16 / 15 and 2, moved
    // out by d = tan(t): its area pi a b + d P + pi d^2 (P its perimeter,
    // by Ramanujan's formula, closer than 1e-9 at this shape), within the
    // 1e-5 the fitted curves and the area's integration keep.
    const double a = 2.0 * 16.0 / 15.0;
    const double b = 2.0;
    const double h = (a - b) * (a - b) / ((a + b) * (a + b));
    const double perimeter = test::kPi * (a + b) * (1.0 + 3.0 * h / (10.0 + std::sqrt(4.0 - 3.0 * h)));
    const double d = std::tan(spec.taper);
    GProp_GProps top;
    BRepGProp::SurfaceProperties(face_named(*tool, "F5:end(r3)"), top, 1.0e-10);
    CHECK_NEAR_TOL(top.Mass(), test::kPi * a * b + d * perimeter + test::kPi * d * d, 1e-5);
  }
}

// The top face of a 40 x 40 x 10 box about the Z axis, named F1:top.
Shape box_with_top() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -20.0, 0.0), 40.0, 40.0, 10.0).Shape();
  TopoDS_Face top;
  for (TopExp_Explorer f(box, TopAbs_FACE); f.More(); f.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(f.Current(), props);
    if (std::abs(props.CentreOfMass().Z() - 10.0) < 1e-9) {
      top = TopoDS::Face(f.Current());
    }
  }
  CHECK(!top.IsNull());
  return Shape(box, {{top, {"F1:top"}}});
}

// A 10 x 10 square projected onto a box's top and raised or sunk 5 with a
// taper of 5 degrees either way: a frustum of the square and the square
// grown by 5 tan(t) on each side (positive widens), as an extrusion of it
// with that taper.
void test_a_tapered_square_projected_onto_a_plane() {
  const Shape body = box_with_top();
  for (const double depth : {5.0, -5.0}) {
    for (const double degrees : {5.0, -5.0}) {
      EmbossProjectSpec spec = projection_on_xy({rectangle(-5.0, -5.0, 10.0, 10.0)}, "F1:top", depth);
      spec.taper = degrees * test::kPi / 180.0;
      const ShapePtr tool = projected_emboss(body, spec);
      CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
      CHECK(solids(tool->occt()) == 1);
      const double side = 10.0 + 2.0 * 5.0 * std::tan(spec.taper);
      const double frustum = 5.0 / 3.0 * (100.0 + side * side + 10.0 * side);
      std::printf("projected %+.0f deg, depth %+.0f: volume %.9f (frustum %.9f)\n", degrees, depth,
                  volume_of(tool->occt()), frustum);
      CHECK_NEAR(volume_of(tool->occt()), frustum);
      CHECK_NEAR(area_of(face_named(*tool, "F3:end(r1)")), side * side);
      CHECK_NEAR(area_of(face_named(*tool, "F3:start(r1)")), 100.0);
      for (int i = 1; i <= 4; ++i) {
        CHECK(!tool->find_faces("F3:side(r1c" + std::to_string(i) + ")").empty());
      }
    }
  }
}

// Letters projected onto a box's top and raised 1 with a taper either way:
// valid solids, named as without it, more volume widened and less
// narrowed (short edges of the outlines drop out where they must).
void test_letters_projected_and_tapered() {
  const Shape body = box_with_top();
  std::vector<std::pair<double, double>> extents;
  EmbossProjectSpec spec = projection_on_xy(text_regions("ABC", 10.0, -15.0, -5.0, extents), "F1:top", 1.0);
  const double plain = volume_of(projected_emboss(body, spec)->occt());
  for (const double degrees : {5.0, -5.0}) {
    spec.taper = degrees * test::kPi / 180.0;
    const ShapePtr tool = projected_emboss(body, spec);
    CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
    CHECK(solids(tool->occt()) == 3);
    const double volume = volume_of(tool->occt());
    std::printf("letters projected %+.0f deg: volume %.6f (untapered %.6f)\n", degrees, volume, plain);
    CHECK(degrees > 0.0 ? volume > plain : volume < plain);
    for (const char* name : {"F3:end(r_A)", "F3:end(r_B)", "F3:end(r_C)", "F3:start(r_B)"}) {
      CHECK(!tool->find_faces(name).empty());
    }
  }
}

// A square projected onto a ball and raised 1 with a taper: a valid solid
// on the sphere's normals, more volume with a widening taper.
void test_a_tapered_square_projected_onto_a_sphere() {
  const Shape body = ball();
  EmbossProjectSpec spec = projection_on_xy({rectangle(-3.0, -3.0, 6.0, 6.0)}, "F1:side0", 1.0);
  const double plain = volume_of(projected_emboss(body, spec)->occt());
  for (const double degrees : {20.0, -20.0}) {
    spec.taper = degrees * test::kPi / 180.0;
    const ShapePtr tool = projected_emboss(body, spec);
    CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
    CHECK(solids(tool->occt()) == 1);
    const double volume = volume_of(tool->occt());
    std::printf("on the ball %+.0f deg: volume %.9f (untapered %.9f)\n", degrees, volume, plain);
    CHECK(degrees > 0.0 ? volume > plain : volume < plain);
    CHECK(tool->find_faces("F3:end(r1)").size() == 1);
  }
}

// A taper that leans the walls in until the top would cross itself fails
// naming the region; one beyond a right angle is refused.
void test_taper_refusals() {
  // 45 tan(10 deg) = 7.9 mm in from each side of the square's 10 mm along
  // the axis, and 255 mm at 80 degrees.
  for (const double degrees : {-10.0, -80.0}) {
    CHECK(closes_before_depth([&] { wrapped_emboss(tapered_square(degrees * test::kPi / 180.0)); }));
  }
  CHECK(test::throws_with([] { wrapped_emboss(tapered_square(test::kPi / 2.0)); }, "taper angle"));
  // 5 tan(60 deg) = 8.7 mm in from each side of the projected 10 mm square.
  const Shape body = box_with_top();
  EmbossProjectSpec spec = projection_on_xy({rectangle(-5.0, -5.0, 10.0, 10.0)}, "F1:top", 5.0);
  spec.taper = -60.0 * test::kPi / 180.0;
  CHECK(test::throws_with([&] { projected_emboss(body, spec); }, "the taper collapses the profile r1"));
}
} // namespace

// Sketch curves of a cylinder's development laid onto it as ruled bands
// (mitcad#1768): a line once around it is a closed annulus, a line along it
// a radial rectangle; the ring's band splits the rod's side in two.
Segment line_segment(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::Line;
  segment.start = gp_Pnt2d(x0, y0);
  segment.end = gp_Pnt2d(x1, y1);
  return segment;
}

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

void test_curves_laid_onto_a_cylinder() {
  WrappedCurvesSpec spec;
  spec.feature = "F7";
  spec.frame.origin = gp_Pnt(0.0, 10.0, 0.0);
  spec.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  spec.radius = 10.0;
  spec.inner = -0.5;
  spec.outer = 0.5;
  const double around = 10.0 * test::kPi;
  spec.curves = {line_segment("c1", -around, 5.0, around, 5.0), line_segment("c2", 3.0, 2.0, 3.0, 8.0),
                 line_segment("c3", 0.0, 1.0, 20.0, 4.0)};
  const ShapePtr bands = wrapped_curves(spec);
  CHECK(bands->face_count() == 3);
  for (const char* name : {"F7:band(c1)", "F7:band(c2)", "F7:band(c3)"}) {
    const std::vector<int> found = bands->find_faces(name);
    CHECK(found.size() == 1);
    if (found.empty()) {
      continue;
    }
    CHECK(BRepCheck_Analyzer(bands->face(found.front())).IsValid());
  }
  // The ring: an annulus at z = 5 from radius 9.5 to 10.5; the line along
  // the axis: 1 across and 6 long.
  const std::vector<int> ring = bands->find_faces("F7:band(c1)");
  if (!ring.empty()) {
    CHECK_NEAR_TOL(area_of(bands->face(ring.front())), test::kPi * (10.5 * 10.5 - 9.5 * 9.5), 1e-6);
    Bnd_Box box;
    BRepBndLib::Add(bands->face(ring.front()), box);
    double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
    box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
    CHECK(std::abs(zmin - 5.0) < 1e-6 && std::abs(zmax - 5.0) < 1e-6);
  }
  const std::vector<int> along = bands->find_faces("F7:band(c2)");
  if (!along.empty()) {
    CHECK_NEAR_TOL(area_of(bands->face(along.front())), 6.0, 1e-6);
  }
  // The rod of radius 10 and height 20, its side split by the ring.
  const TopoDS_Shape rod = BRepPrimAPI_MakeCylinder(10.0, 20.0).Shape();
  std::vector<Shape::NamedFace> named;
  for (TopExp_Explorer e(rod, TopAbs_FACE); e.More(); e.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(e.Current()));
    std::string name = "F1:side";
    if (surface.GetType() == GeomAbs_Plane) {
      name = surface.Plane().Location().Z() > 10.0 ? "F1:top" : "F1:bottom";
    }
    named.push_back({e.Current(), {name}});
  }
  const Shape body(rod, named);
  spec.curves = {line_segment("c1", -around, 5.0, around, 5.0)};
  const ShapePtr split = split_faces("F8", body, {"F1:side"}, Tool::of_body(wrapped_curves(spec)), false);
  CHECK(split->face_count() == 4);
  CHECK_NEAR(volume_of(split->occt()), test::kPi * 100.0 * 20.0);
}

// A square of a cylinder's development drawn across the side's seam
// (mitcad#1853): Split Face makes one face of it, not the two halves on
// either side of the seam OCCT's split leaves, and keeps the square's own
// edges; a square off the seam splits the same way.
void test_a_square_across_the_seam_splits_out_one_face() {
  // The rod of radius 10 and height 20 (its seam at +X, angle 0).
  const TopoDS_Shape rod = BRepPrimAPI_MakeCylinder(10.0, 20.0).Shape();
  std::vector<Shape::NamedFace> named;
  for (TopExp_Explorer e(rod, TopAbs_FACE); e.More(); e.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(e.Current()));
    std::string name = "F1:side";
    if (surface.GetType() == GeomAbs_Plane) {
      name = surface.Plane().Location().Z() > 10.0 ? "F1:top" : "F1:bottom";
    }
    named.push_back({e.Current(), {name}});
  }
  const Shape body(rod, named);
  // The sketch's origin at +Y, its x axis round the rod to -X: the seam at
  // x = -5 pi (a quarter turn back).
  WrappedCurvesSpec spec;
  spec.feature = "F7";
  spec.frame.origin = gp_Pnt(0.0, 10.0, 0.0);
  spec.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  spec.radius = 10.0;
  spec.inner = -0.5;
  spec.outer = 0.5;
  const auto square = [](double x0, double y0, double side) {
    return std::vector<Segment>{line_segment("c1", x0, y0, x0 + side, y0),
                                line_segment("c2", x0 + side, y0, x0 + side, y0 + side),
                                line_segment("c3", x0 + side, y0 + side, x0, y0 + side),
                                line_segment("c4", x0, y0 + side, x0, y0)};
  };
  const double seam = -5.0 * test::kPi;
  for (const double x0 : {seam - 2.0, 4.0}) {
    spec.curves = square(x0, 8.0, 5.0);
    const ShapePtr split = split_faces("F8", body, {"F1:side"}, Tool::of_body(wrapped_curves(spec)), false);
    // The top, the bottom, the side round the square and the square.
    CHECK(split->face_count() == 4);
    CHECK_NEAR(volume_of(split->occt()), test::kPi * 100.0 * 20.0);
    CHECK(BRepCheck_Analyzer(split->occt()).IsValid());
    // The square's face: 25 mm^2 (a cylinder's development keeps areas),
    // the side round it the rest.
    std::vector<double> areas;
    for (const int f : split->find_faces("F1:side")) {
      areas.push_back(area_of(split->face(f)));
    }
    std::sort(areas.begin(), areas.end());
    CHECK(areas.size() == 2);
    if (areas.size() == 2) {
      CHECK_NEAR_TOL(areas[0], 25.0, 1e-6);
      CHECK_NEAR_TOL(areas[1], 2.0 * test::kPi * 10.0 * 20.0 - 25.0, 1e-6);
    }
  }
}

// A ring about a cone's apex in its development is a closed band around
// the cone (mitcad#1768).
void test_curves_laid_onto_a_cone() {
  const double angle = test::kPi / 6.0;
  const double r0 = 20.0 * std::tan(angle);
  const double rho0 = 20.0 / std::cos(angle);
  WrappedCurvesSpec spec;
  spec.feature = "F7";
  spec.frame.origin = gp_Pnt(0.0, r0, 20.0);
  spec.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  spec.radius = r0;
  spec.half_angle = angle;
  spec.inner = -0.5;
  spec.outer = 0.5;
  // The arc about the apex's image (0, -rho0) through the origin: half a
  // turn of the development, once around the cone.
  Segment ring;
  ring.name = "c1";
  ring.kind = SegmentKind::Arc;
  ring.center = gp_Pnt2d(0.0, -rho0);
  ring.radius = rho0;
  ring.start_angle = 0.0;
  ring.end_angle = test::kPi;
  // A generator: a line through the apex's image.
  spec.curves = {ring, line_segment("c2", 0.0, -5.0, 0.0, 5.0)};
  const ShapePtr bands = wrapped_curves(spec);
  CHECK(bands->face_count() == 2);
  for (const char* name : {"F7:band(c1)", "F7:band(c2)"}) {
    const std::vector<int> found = bands->find_faces(name);
    CHECK(found.size() == 1);
    if (!found.empty()) {
      CHECK(BRepCheck_Analyzer(bands->face(found.front())).IsValid());
    }
  }
  // The generator's band: 10 along the cone, 1 across it.
  const std::vector<int> generator = bands->find_faces("F7:band(c2)");
  if (!generator.empty()) {
    CHECK_NEAR_TOL(area_of(bands->face(generator.front())), 10.0, 1e-6);
  }
  // The ring's band passes through the sketch's origin, the cone's point
  // at height 20, once around the cone: the points of its edges lie on the
  // ring of radius r0 at height 20 moved 0.5 along the cone's normals
  // either way. (Measured on the edges: the band's box, taken from its
  // B-spline surface's poles, is wider.)
  const std::vector<int> found = bands->find_faces("F7:band(c1)");
  if (!found.empty()) {
    double low = 1e9;
    double high = -1e9;
    double worst = 0.0;
    for (TopExp_Explorer e(bands->face(found.front()), TopAbs_EDGE); e.More(); e.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
      for (int i = 0; i <= 64; ++i) {
        const gp_Pnt p = curve.Value(curve.FirstParameter() +
                                     (curve.LastParameter() - curve.FirstParameter()) * i / 64.0);
        // Along the normal from the ring: (r - r0) cos + (z - 20) (-sin)
        // is the offset, the part along the generator none.
        const double dr = std::hypot(p.X(), p.Y()) - r0;
        const double dz = p.Z() - 20.0;
        const double along = dr * std::sin(angle) + dz * std::cos(angle);
        worst = std::max(worst, std::abs(along));
        const double offset = dr * std::cos(angle) - dz * std::sin(angle);
        low = std::min(low, offset);
        high = std::max(high, offset);
      }
    }
    CHECK(worst < 1e-6);
    CHECK(std::abs(low + 0.5) < 1e-6 && std::abs(high - 0.5) < 1e-6);
    // Its area: the band of width 1 across a cone's normals about the ring,
    // the circumference at its middle, 2 pi r0, by 1.
    CHECK_NEAR_TOL(area_of(bands->face(found.front())), 2.0 * test::kPi * r0, 1e-6);
  }
}

// mitcad#5404: curves on a plane tangent to a cone are laid onto it as the
// development along the generator it touches: a line up the generator is
// a band 10 along it and 1 across, on that generator; a line round the
// cone ends where the development puts its ends, 0.5 off the cone either
// way. A plane at another slant is refused.
void test_curves_on_a_plane_tangent_to_a_cone() {
  const double angle = test::kPi / 6.0;
  const double r0 = 20.0 * std::tan(angle);
  const double rho0 = 20.0 / std::cos(angle);
  WrappedCurvesSpec spec;
  spec.feature = "F9";
  spec.frame = tangent_frame(angle);
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  spec.radius = r0;
  spec.half_angle = angle;
  spec.inner = -0.5;
  spec.outer = 0.5;
  spec.curves = {line_segment("c1", 0.0, -5.0, 0.0, 5.0), line_segment("c2", -4.0, 2.0, 4.0, 2.0)};
  const ShapePtr bands = wrapped_curves(spec);
  CHECK(bands->face_count() == 2);
  const std::vector<int> generator = bands->find_faces("F9:band(c1)");
  CHECK(generator.size() == 1);
  if (!generator.empty()) {
    const TopoDS_Face& band = bands->face(generator.front());
    CHECK(BRepCheck_Analyzer(band).IsValid());
    CHECK_NEAR_TOL(area_of(band), 10.0, 1e-6);
    // On the generator's plane y = 0, between 15 and 25 from the apex
    // along the cone (rho0 = 23.09), 0.5 off it either way.
    double worst = 0.0;
    for (TopExp_Explorer v(band, TopAbs_VERTEX); v.More(); v.Next()) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
      const double along = p.X() * std::sin(angle) + p.Z() * std::cos(angle);
      const double off = p.X() * std::cos(angle) - p.Z() * std::sin(angle);
      const double nearest_end = std::min(std::abs(along - (rho0 - 5.0)), std::abs(along - (rho0 + 5.0)));
      worst = std::max({worst, std::abs(p.Y()), nearest_end, std::abs(std::abs(off) - 0.5)});
    }
    CHECK(worst < 1e-6);
  }
  const std::vector<int> round = bands->find_faces("F9:band(c2)");
  CHECK(round.size() == 1);
  if (!round.empty()) {
    const TopoDS_Face& band = bands->face(round.front());
    CHECK(BRepCheck_Analyzer(band).IsValid());
    // Its ends: the developed points of (-4, 2) and (4, 2) moved 0.5 along
    // the cone's normals there, out and in.
    std::vector<gp_Pnt> ends;
    for (const double s : {-4.0, 4.0}) {
      const gp_Pnt at = developed_point(angle, rho0, s, 2.0);
      const double turn = std::atan2(at.Y(), at.X());
      const gp_Vec normal(std::cos(angle) * std::cos(turn), std::cos(angle) * std::sin(turn), -std::sin(angle));
      for (const double off : {-0.5, 0.5}) {
        ends.push_back(at.Translated(normal * off));
      }
    }
    double worst = 0.0;
    int vertices = 0;
    for (TopExp_Explorer v(band, TopAbs_VERTEX); v.More(); v.Next()) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
      double nearest = 1e9;
      for (const gp_Pnt& end : ends) {
        nearest = std::min(nearest, p.Distance(end));
      }
      worst = std::max(worst, nearest);
      ++vertices;
    }
    CHECK(vertices >= 4);
    CHECK(worst < 1e-6);
  }
  WrappedCurvesSpec slanted = spec;
  slanted.frame = tangent_frame(test::kPi / 4.0);
  slanted.frame.origin = spec.frame.origin;
  CHECK(test::throws_with([&] { wrapped_curves(slanted); }, "parallel to the face's axis or tangent to the cone"));
}

void test_curves_refused() {
  WrappedCurvesSpec spec;
  spec.feature = "F7";
  spec.frame.origin = gp_Pnt(0.0, 10.0, 0.0);
  spec.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  spec.radius = 10.0;
  spec.inner = -0.5;
  spec.outer = 0.5;
  const auto refused = [](const WrappedCurvesSpec& s) {
    try {
      wrapped_curves(s);
    } catch (const std::invalid_argument&) {
      return true;
    }
    return false;
  };
  // No curves; a band of no width; one that reaches the axis.
  CHECK(refused(spec));
  spec.curves = {line_segment("c1", 0.0, 0.0, 1.0, 1.0)};
  WrappedCurvesSpec flat = spec;
  flat.outer = flat.inner;
  CHECK(refused(flat));
  WrappedCurvesSpec deep = spec;
  deep.inner = -10.0;
  CHECK(refused(deep));
}

namespace {

// A cubic Bezier piece of a profile, its poles in sketch coordinates.
Segment cubic_segment(const std::string& name, const std::vector<gp_Pnt2d>& poles) {
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::BSpline;
  segment.degree = 3;
  segment.poles = poles;
  segment.knots = {0.0, 1.0};
  segment.multiplicities = {4, 4};
  return segment;
}

// mitcad#5615: a letter-like region, an arch c1 over a base line c2, cut
// in two by a line c3 from the base up to the arch's top, both halves
// selected (as a text's letters are where other curves of the sketch cross
// them). Wrapped onto a cone from a plane tangent to it and onto a
// cylinder, raised and sunk, the halves are the whole region: the arch's
// two pieces make one wall carrying both pieces' names, the base's two
// pieces one wall, the line between them none, and the tool is the whole
// region's, face for face (the foot, the top and two walls) and in volume.
// Where the cut falls on a joint of the splines a curve is drawn with, the
// joint stays.
void test_a_letter_cut_in_two_wraps_whole() {
  // The arch from (-3, 0) over (0, 3) to (3, 0), halved at (0, 3) by de
  // Casteljau's construction; each piece runs the way its curve does.
  Region whole;
  whole.name = "r_whole";
  whole.loops.push_back(Loop{{cubic_segment("c1", {{-3.0, 0.0}, {-3.0, 4.0}, {3.0, 4.0}, {3.0, 0.0}}),
                              line_segment("c2", 3.0, 0.0, -3.0, 0.0)}});
  Region left;
  left.name = "r_left";
  left.loops.push_back(Loop{{cubic_segment("c1[c2,c3]", {{-3.0, 0.0}, {-3.0, 2.0}, {-1.5, 3.0}, {0.0, 3.0}}),
                             line_segment("c3[c2,c1]", 0.0, 0.0, 0.0, 3.0),
                             line_segment("c2[c3,c1]", 0.0, 0.0, -3.0, 0.0)}});
  Region right;
  right.name = "r_right";
  right.loops.push_back(Loop{{cubic_segment("c1[c3,c2]", {{0.0, 3.0}, {1.5, 3.0}, {3.0, 2.0}, {3.0, 0.0}}),
                              line_segment("c2[c1,c3]", 3.0, 0.0, 0.0, 0.0),
                              line_segment("c3[c2,c1]", 0.0, 0.0, 0.0, 3.0)}});
  const auto compare = [&](EmbossWrapSpec spec, const char* where) {
    spec.feature = "F8";
    spec.regions = {whole};
    const ShapePtr one = wrapped_emboss(spec);
    spec.regions = {left, right};
    const ShapePtr halves = wrapped_emboss(spec);
    const double volume = volume_of(halves->occt());
    const double expected = volume_of(one->occt());
    std::printf("a letter cut in two %s: %d faces (whole: %d), volume %.9f (whole: %.9f)\n", where,
                halves->face_count(), one->face_count(), volume, expected);
    CHECK(BRepCheck_Analyzer(halves->occt()).IsValid());
    CHECK(solids(halves->occt()) == 1);
    CHECK(one->face_count() == 4);
    CHECK(halves->face_count() == 4);
    CHECK(expected > 1.0);
    CHECK_NEAR_TOL(volume, expected, 1e-6);
    const std::vector<int> arch = halves->find_faces("F8:side(c1[c2,c3])");
    CHECK(arch.size() == 1);
    CHECK(arch == halves->find_faces("F8:side(c1[c3,c2])"));
    const std::vector<int> base = halves->find_faces("F8:side(c2[c3,c1])");
    CHECK(base.size() == 1);
    CHECK(base == halves->find_faces("F8:side(c2[c1,c3])"));
    CHECK(halves->find_faces("F8:side(c3[c2,c1])").empty());
    const std::vector<int> foot = halves->find_faces("F8:start(r_left)");
    CHECK(foot.size() == 1);
    CHECK(foot == halves->find_faces("F8:start(r_right)"));
  };
  const double angle = test::kPi / 6.0;
  const double r0 = 20.0 * std::tan(angle);
  EmbossWrapSpec cone;
  cone.frame = tangent_frame(angle);
  cone.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  cone.radius = r0;
  cone.half_angle = angle;
  cone.to_radius = r0 + 1.0;
  compare(cone, "raised on a cone");
  cone.to_radius = r0 - 1.0;
  compare(cone, "sunk into a cone");
  compare(spec_on_y({}, 11.0), "raised on a cylinder");
  compare(spec_on_y({}, 9.0), "sunk into a cylinder");

  // An arch drawn as two splines of one curve (as a letter's outline is),
  // meeting at (0, 3) with one tangent but other curvatures, cut there by
  // c3: its two walls stay apart, as the whole region's (two parts named
  // c1) are, while the base's pieces still join; five faces either way.
  Region drawn;
  drawn.name = "r_whole";
  drawn.loops.push_back(Loop{{cubic_segment("c1", {{-3.0, 0.0}, {-3.0, 2.0}, {-1.0, 3.0}, {0.0, 3.0}}),
                              cubic_segment("c1", {{0.0, 3.0}, {2.0, 3.0}, {3.0, 2.0}, {3.0, 0.0}}),
                              line_segment("c2", 3.0, 0.0, -3.0, 0.0)}});
  Region drawn_left = left;
  drawn_left.loops.front().segments.front() =
      cubic_segment("c1[c2,c3]", {{-3.0, 0.0}, {-3.0, 2.0}, {-1.0, 3.0}, {0.0, 3.0}});
  Region drawn_right = right;
  drawn_right.loops.front().segments.front() =
      cubic_segment("c1[c3,c2]", {{0.0, 3.0}, {2.0, 3.0}, {3.0, 2.0}, {3.0, 0.0}});
  cone.feature = "F8";
  cone.regions = {drawn};
  const ShapePtr one = wrapped_emboss(cone);
  cone.regions = {drawn_left, drawn_right};
  const ShapePtr halves = wrapped_emboss(cone);
  std::printf("an arch of two splines cut at their joint: %d faces (whole: %d)\n", halves->face_count(),
              one->face_count());
  CHECK(BRepCheck_Analyzer(halves->occt()).IsValid());
  CHECK(one->face_count() == 5);
  CHECK(halves->face_count() == 5);
  CHECK_NEAR_TOL(volume_of(halves->occt()), volume_of(one->occt()), 1e-6);
  const std::vector<int> first = halves->find_faces("F8:side(c1[c2,c3])");
  const std::vector<int> second = halves->find_faces("F8:side(c1[c3,c2])");
  CHECK(first.size() == 1);
  CHECK(second.size() == 1);
  CHECK(first != second);
  const std::vector<int> base = halves->find_faces("F8:side(c2[c3,c1])");
  CHECK(base.size() == 1);
  CHECK(base == halves->find_faces("F8:side(c2[c1,c3])"));
}

} // namespace

MITCAD_BUNDLED_TEST(emboss) {
  test::guarded("a rectangle raised and sunk", test_a_rectangle_raised_and_sunk);
  test::guarded("curves, holes and a rotated axis", test_curves_holes_and_a_rotated_axis);
  test::guarded("a bore and a sketch off the cylinder", test_a_bore_and_a_sketch_off_the_cylinder);
  test::guarded("refusals", test_refusals);
  test::guarded("text wrapped on a cylinder", test_text_wrapped_on_a_cylinder);
  test::guarded("a rectangle developed on a cone", test_a_rectangle_developed_on_a_cone);
  test::guarded("a rectangle on a plane tangent to a cone", test_a_rectangle_on_a_plane_tangent_to_a_cone);
  test::guarded("a square projected onto a sphere", test_a_square_projected_onto_a_sphere);
  test::guarded("a square projected onto a B-spline face", test_a_square_projected_onto_a_bspline_face);
  test::guarded("a direction shifts the projection", test_a_direction_shifts_the_projection);
  test::guarded("projection refusals", test_projection_refusals);
  test::guarded("a slanted direction takes the near side of a ball",
                test_a_slanted_direction_takes_the_near_side_of_a_ball);
  test::guarded("a point inside a sliver", test_a_point_inside_a_sliver);
  test::guarded("a tapered square on a cylinder", test_a_tapered_square_on_a_cylinder);
  test::guarded("a tapered rectangle on a cone", test_a_tapered_rectangle_on_a_cone);
  test::guarded("curves and letters tapered", test_curves_and_letters_tapered);
  test::guarded("a tapered square projected onto a plane", test_a_tapered_square_projected_onto_a_plane);
  test::guarded("a tapered square projected onto a sphere", test_a_tapered_square_projected_onto_a_sphere);
  test::guarded("letters projected and tapered", test_letters_projected_and_tapered);
  test::guarded("taper refusals", test_taper_refusals);
  test::guarded("curves laid onto a cylinder", test_curves_laid_onto_a_cylinder);
  test::guarded("curves laid onto a cone", test_curves_laid_onto_a_cone);
  test::guarded("curves on a plane tangent to a cone", test_curves_on_a_plane_tangent_to_a_cone);
  test::guarded("curves refused", test_curves_refused);
  test::guarded("a square across the seam splits out one face", test_a_square_across_the_seam_splits_out_one_face);
  test::guarded("the reported triangle reaches its depth", test_the_reported_triangle_reaches_its_depth);
  test::guarded("a letter cut in two wraps whole", test_a_letter_cut_in_two_wraps_whole);
  if (test::failures == 0) {
    std::puts("test_emboss: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
