// SPDX-License-Identifier: MIT
// A body combined of a cylinder, a sphere, a loft and a plate, shelled
// inside with its round top and its slanted bottom open (mitcad#5367, a
// report whose shell failed with both shell types: Sharp said the inside
// walls at a corner do not meet, Rounded that the offset faces do not
// close up).
//
// The body, rebuilt after the report's pictures (no file came with it):
// - F1, a cylinder of radius 14 along z from z = 10 to 50 (its top, the
//   round face, removed);
// - F2, a sphere of radius 17 about (2, 0, 10), off the cylinder's axis:
//   the cylinder's bottom lies inside it, its side runs into the sphere in a
//   crease, and the sphere bulges past the cylinder on +x;
// - F3, a loft with Tangent Edges merged from a circle of radius 13 at
//   z = 6 about (2, 0, 6), inside the sphere, down to a slanted rounded
//   rectangle 48 x 30 (corners 6) about (8, 0, -22) on a plane tilted 30
//   degrees about y: where the loft leaves the sphere it does so at a
//   shallow angle on +x, a narrow concave notch;
// - F4, a plate 1.5 thick under the loft's slanted end, 1.5 wider all round
//   (corners 7.5): along the edge where the loft meets the plate a step
//   (the plate's top, a ring 1.5 wide) and the plate's sides 1.5 high, both
//   narrower than a 2 mm wall; the plate's bottom is removed.
//
// Wanted, for an inside wall of 2 mm Rounded: one valid closed solid, both
// faces open (the points just inside the top's and the bottom's middles and
// the sphere's centre are in the cavity, a point in the middle of the
// cylinder's wall is in the wall), the wall between 60 % and 125 % of the
// kept faces' area times the thickness, the inside of the wall named after
// the feature. For 1 mm Sharp the same, or refused in words where a corner
// has no corner of the inside walls to meet in, saying that the Rounded
// shell type rounds it (the user guide's rule).
//
// At 2 mm the step lies 1.5 from the removed bottom, nearer than the wall:
// the geometry kernel's wall comes out closed over the opening there (or,
// Rounded with Tangent Chain on, not valid), and the cavity is built
// instead. The usual 5 by 5 grid of samples over the step's bounds missed
// the step (a ring 1.5 wide on a plate 51 across), so the cavity took it
// for a face like any other: the removed faces went out by a quarter of the
// wall, which put the step's offset exactly in the moved bottom's plane,
// and the cavity's offset failed (the bundle check's trace, mitcad#5367).
// Measured on a denser grid (samples_even_narrow), the step lies under the
// removed bottom: it goes deeper and the bottom further out. Where the
// offset still fails, the cavity leaves the step with the plate's sides
// beside it solid (detail::narrow_beside_concave_edges), as the user guide
// says of parts no thicker than the wall. The bundle check's next trace:
// the cavity's offset failed with the step under the opening, and with the
// part left solid too, while the kernel's wall of the whole body was built
// (only closed over the opening by the step). Last, the kernel's wall of the
// body without the part (detail::without_narrow_parts) is built and the
// part, solid, joined to it (faceops.cpp, wall_with_narrow_parts_solid).
//
// Where a shell fails, its trace (MITCAD_SHELL_TRACE, kept in memory) and
// the body's faces are printed, so that the check's log shows which face
// stopped it.

#include <cmath>
#include <cstdio>
#include <exception>
#include <set>
#include <stdexcept>
#include <string>
#include <vector>

#include <algorithm>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;
using g::ShapePtr;

// The slanted plane of the loft's end and the plate: tilted 30 degrees
// about y, its normal pointing up into the loft.
g::Frame slanted() {
  const double tilt = kPi / 6.0;
  g::Frame frame;
  frame.origin = gp_Pnt(8.0, 0.0, -22.0);
  frame.x_axis = gp_Dir(std::cos(tilt), 0.0, std::sin(tilt));
  frame.y_axis = gp_Dir(0.0, 1.0, 0.0);
  return frame;
}

g::Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

g::Segment arc(const std::string& name, double cx, double cy, double radius, double from, double to) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Arc;
  s.center = gp_Pnt2d(cx, cy);
  s.radius = radius;
  s.start_angle = from;
  s.end_angle = to;
  return s;
}

// A rectangle 2 hx by 2 hy about the frame's origin with its corners
// rounded with r, counter-clockwise from its bottom line, its curves
// c<first> to c<first + 7>.
g::Region rounded_rectangle(int first, double hx, double hy, double r) {
  std::vector<std::string> names;
  for (int k = 0; k < 8; ++k) {
    names.push_back("c" + std::to_string(first + k));
  }
  const auto key = [&](int k) {
    return names[static_cast<std::size_t>(k)] + "[" + names[static_cast<std::size_t>((k + 7) % 8)] + "," +
           names[static_cast<std::size_t>((k + 1) % 8)] + "]";
  };
  g::Region region;
  region.loops.emplace_back();
  auto& segments = region.loops.front().segments;
  segments.push_back(line(key(0), -hx + r, -hy, hx - r, -hy));
  segments.push_back(arc(key(1), hx - r, -hy + r, r, -kPi / 2.0, 0.0));
  segments.push_back(line(key(2), hx, -hy + r, hx, hy - r));
  segments.push_back(arc(key(3), hx - r, hy - r, r, 0.0, kPi / 2.0));
  segments.push_back(line(key(4), hx - r, hy, -hx + r, hy));
  segments.push_back(arc(key(5), -hx + r, hy - r, r, kPi / 2.0, kPi));
  segments.push_back(line(key(6), -hx, hy - r, -hx, -hy + r));
  segments.push_back(arc(key(7), -hx + r, -hy + r, r, kPi, 1.5 * kPi));
  region.name = "r{";
  for (int k = 0; k < 8; ++k) {
    region.name += (k == 0 ? "" : ",") + key(k);
  }
  region.name += "}";
  return region;
}

g::Region circle(const std::string& name, double radius) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Circle;
  s.center = gp_Pnt2d(0.0, 0.0);
  s.radius = radius;
  g::Region region;
  region.loops.push_back(g::Loop{{s}});
  region.name = "r{" + name + "}";
  return region;
}

// The plate's region (its bottom, the removed face, is start(<it>)).
g::Region plate_region() { return rounded_rectangle(21, 25.5, 16.5, 7.5); }

// The one piece of `target` joined with `tool`, or null.
ShapePtr joined(const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const g::BooleanResult result = g::boolean(g::BooleanOp::Join, {target.get()}, *tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// The four solids the body is joined from (see the top).
struct Parts {
  ShapePtr cylinder;
  ShapePtr sphere;
  ShapePtr loft;
  ShapePtr plate;
};

std::string loft_end_region_name() { return rounded_rectangle(11, 24.0, 15.0, 6.0).name; }

Parts parts() {
  g::PrimitiveSpec cylinder;
  cylinder.feature = "F1";
  cylinder.frame.origin = gp_Pnt(0.0, 0.0, 10.0);
  cylinder.kind = g::PrimitiveKind::Cylinder;
  cylinder.a = 14.0;
  cylinder.c = 40.0;
  g::PrimitiveSpec sphere;
  sphere.feature = "F2";
  sphere.frame.origin = gp_Pnt(2.0, 0.0, 10.0);
  sphere.kind = g::PrimitiveKind::Sphere;
  sphere.a = 17.0;
  g::LoftSpec loft;
  loft.feature = "F3";
  g::LoftSection start;
  start.frame.origin = gp_Pnt(2.0, 0.0, 6.0);
  start.region = circle("c1", 13.0);
  g::LoftSection end;
  end.frame = slanted();
  end.region = rounded_rectangle(11, 24.0, 15.0, 6.0);
  loft.sections = {start, end};
  loft.merge_tangent = true;
  g::ExtrudeSpec plate;
  plate.feature = "F4";
  plate.frame = slanted();
  plate.regions = {plate_region()};
  plate.direction = slanted().normal();
  plate.start = -1.5;
  plate.end = 0.0;
  return Parts{g::primitive(cylinder), g::primitive(sphere), g::loft(loft), g::extrude(plate)};
}

// The combined body (see the top), or null.
ShapePtr combined_body() {
  try {
    g::PrimitiveSpec cylinder;
    cylinder.feature = "F1";
    cylinder.frame.origin = gp_Pnt(0.0, 0.0, 10.0);
    cylinder.kind = g::PrimitiveKind::Cylinder;
    cylinder.a = 14.0;
    cylinder.c = 40.0;
    g::PrimitiveSpec sphere;
    sphere.feature = "F2";
    sphere.frame.origin = gp_Pnt(2.0, 0.0, 10.0);
    sphere.kind = g::PrimitiveKind::Sphere;
    sphere.a = 17.0;
    g::LoftSpec loft;
    loft.feature = "F3";
    g::LoftSection start;
    start.frame.origin = gp_Pnt(2.0, 0.0, 6.0);
    start.region = circle("c1", 13.0);
    g::LoftSection end;
    end.frame = slanted();
    end.region = rounded_rectangle(11, 24.0, 15.0, 6.0);
    loft.sections = {start, end};
    loft.merge_tangent = true;
    g::ExtrudeSpec plate;
    plate.feature = "F4";
    plate.frame = slanted();
    plate.regions = {plate_region()};
    plate.direction = slanted().normal();
    plate.start = -1.5;
    plate.end = 0.0;
    ShapePtr body = joined(g::primitive(cylinder), g::primitive(sphere));
    body = joined(body, g::loft(loft));
    body = joined(body, g::extrude(plate));
    CHECK(body != nullptr);
    if (body) {
      CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
    }
    return body;
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the body could not be built: %s\n", error.what());
    CHECK(false);
  }
  return nullptr;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return std::abs(props.Mass());
}

// One valid solid whose shells are closed.
bool closed_solid(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1 && BRepCheck_Analyzer(shape).IsValid();
}

bool named(const g::Shape& shape, int face, const std::string& name) {
  for (const std::string& held : shape.face_names(face)) {
    if (held == name) {
      return true;
    }
  }
  return false;
}

bool holds_face_starting(const g::Shape& shape, const std::string& start) {
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.compare(0, start.size(), start) == 0) {
        return true;
      }
    }
  }
  return false;
}

std::vector<std::string> removed_faces() { return {"F1:top", g::face_name("F4", "start", plate_region().name)}; }

// The area of the faces of `body` but the removed ones.
double kept_area(const g::Shape& body) {
  const std::vector<std::string> open = removed_faces();
  double area = 0.0;
  for (int f = 0; f < body.face_count(); ++f) {
    if (named(body, f, open[0]) || named(body, f, open[1])) {
      continue;
    }
    area += area_of(body.face(f));
  }
  return area;
}

const char* surface_kind(const TopoDS_Face& face) {
  switch (BRepAdaptor_Surface(face, false).GetType()) {
  case GeomAbs_Plane:
    return "plane";
  case GeomAbs_Cylinder:
    return "cylinder";
  case GeomAbs_Cone:
    return "cone";
  case GeomAbs_Sphere:
    return "sphere";
  case GeomAbs_Torus:
    return "torus";
  case GeomAbs_BSplineSurface:
    return "B-spline";
  default:
    return "other";
  }
}

// The body's faces, printed once, for a failure's log.
void print_faces(const g::Shape& body) {
  static bool printed = false;
  if (printed) {
    return;
  }
  printed = true;
  std::printf("the body: %d faces\n", body.face_count());
  for (int f = 0; f < body.face_count(); ++f) {
    const g::NameList& names = body.face_names(f);
    std::printf("  face %d %s, area %.6f: %s\n", f, surface_kind(body.face(f)), area_of(body.face(f)),
                names.empty() ? "(unnamed)" : names.front().c_str());
  }
}

TopAbs_State state_of(const TopoDS_Shape& solid, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(solid, point, 1e-7);
  return classifier.State();
}

// The shell of `body` (`wall` inside, the top and the plate's bottom
// removed), or null with its error in `error`; its trace printed where it
// failed.
ShapePtr shelled(const char* label, const g::Shape& body, double wall, bool rounded, std::string& error) {
  g::ShellSpec spec;
  spec.faces = removed_faces();
  spec.inside = wall;
  spec.rounded = rounded;
  const g::detail::ShellTraceCapture trace;
  ShapePtr result;
  try {
    result = g::shell("F5", body, spec);
  } catch (const std::invalid_argument& refused) {
    error = std::string("refused before the offset: ") + refused.what();
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  if (!result || !closed_solid(result->occt())) {
    print_faces(body);
    std::printf("%s: %s\n", label, result ? "not one valid closed solid" : error.c_str());
    const std::vector<std::string> lines = trace.lines();
    std::printf("%s: its shell trace (%zu lines)\n", label, lines.size());
    for (const std::string& line : lines) {
      std::printf("%s trace: %s\n", label, line.c_str());
    }
    std::fflush(stdout);
  }
  return result;
}

// The checks of a wall that was built (see the top).
void check_wall(const char* label, const g::Shape& body, const g::Shape& result, double wall) {
  CHECK(closed_solid(result.occt()));
  for (const std::string& note : result.notes()) {
    std::printf("%s: note: %s\n", label, note.c_str());
  }
  const double volume = volume_of(result.occt());
  const double outside = kept_area(body) * wall;
  std::printf("%s: wall %.6f, kept area times the wall %.6f\n", label, volume, outside);
  CHECK(volume > 0.6 * outside);
  CHECK(volume < 1.25 * outside);
  CHECK(holds_face_starting(result, "F5:offset("));
  // Open at the top and at the bottom, hollow inside.
  const gp_Dir up = slanted().normal();
  const gp_Pnt bottom = slanted().origin.Translated(gp_Vec(up) * 2.5);
  const gp_Pnt top(0.0, 0.0, 47.0);
  const gp_Pnt centre(2.0, 0.0, 10.0);
  const gp_Pnt in_wall(14.0 - 0.5 * wall, 0.0, 35.0);
  CHECK(state_of(result.occt(), top) == TopAbs_OUT);
  CHECK(state_of(result.occt(), bottom) == TopAbs_OUT);
  CHECK(state_of(result.occt(), centre) == TopAbs_OUT);
  CHECK(state_of(result.occt(), in_wall) == TopAbs_IN);
}

// The probe printed where the 2 mm Rounded shell fails (mitcad#5367, the
// bundle check's second failure): the cavity's inward offset failed with
// BRepOffset_Error 1 even with the plate's rim left solid. Each line names
// an inward offset of the body or of some of its parts, which faces go out
// or deeper, and whether the geometry kernel builds it; then the loft's
// tightest curvature and every edge's angle, so that the log shows which
// faces stop the offset.
struct FaceOffset {
  TopoDS_Face face;
  double offset;
};

void probe_offset(const std::string& what, const TopoDS_Shape& shape, double wall, GeomAbs_JoinType join,
                  const std::vector<FaceOffset>& faces) {
  std::string said;
  try {
    TopoDS_Shape solid = shape;
    TopExp_Explorer first(shape, TopAbs_SOLID);
    if (first.More()) {
      solid = first.Current();
    }
    BRepOffset_MakeOffset maker;
    maker.Initialize(solid, -wall, 1.0e-6, BRepOffset_Skin, false, false, join, false, false);
    for (const FaceOffset& f : faces) {
      maker.SetOffsetOnFace(f.face, f.offset);
    }
    maker.MakeOffsetShape();
    if (!maker.IsDone() || maker.Shape().IsNull()) {
      said = "fails, BRepOffset_Error " + std::to_string(static_cast<int>(maker.Error()));
    } else {
      char made[128];
      std::snprintf(made, sizeof made, "%s, volume %.6f", BRepCheck_Analyzer(maker.Shape()).IsValid() ? "valid" : "NOT valid",
                    volume_of(maker.Shape()));
      said = made;
    }
  } catch (const Standard_Failure& failure) {
    said = std::string("raised ") + failure.what();
  } catch (...) {
    said = "raised";
  }
  std::printf("probe: %s, %g inside, %s: %s\n", what.c_str(), wall, join == GeomAbs_Arc ? "Arc" : "Intersection",
              said.c_str());
  std::fflush(stdout);
}

TopoDS_Face face_named(const g::Shape* named_in, const std::string& name) {
  if (named_in) {
    for (int f = 0; f < named_in->face_count(); ++f) {
      if (named(*named_in, f, name)) {
        return named_in->face(f);
      }
    }
  }
  return TopoDS_Face();
}

void probe_curvature(const char* what, const TopoDS_Face& face) {
  BRepAdaptor_Surface surface(face);
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  double convex = 1.0e100;
  double concave = 1.0e100;
  gp_Pnt convex_at;
  gp_Pnt concave_at;
  const int n = 60;
  for (int i = 0; i <= n; ++i) {
    for (int j = 0; j <= n; ++j) {
      const double u = u0 + (u1 - u0) * i / n;
      const double v = v0 + (v1 - v0) * j / n;
      if (BRepClass_FaceClassifier(face, gp_Pnt2d(u, v), 1.0e-7).State() == TopAbs_OUT) {
        continue;
      }
      BRepLProp_SLProps props(surface, u, v, 2, 1.0e-9);
      if (!props.IsCurvatureDefined()) {
        continue;
      }
      for (const double k0 : {props.MaxCurvature(), props.MinCurvature()}) {
        // Negative bends away from the outward normal: convex.
        const double k = face.Orientation() == TopAbs_REVERSED ? -k0 : k0;
        if (std::abs(k) < 1.0e-12) {
          continue;
        }
        const double r = 1.0 / std::abs(k);
        if (k < 0.0 && r < convex) {
          convex = r;
          convex_at = props.Value();
        }
        if (k > 0.0 && r < concave) {
          concave = r;
          concave_at = props.Value();
        }
      }
    }
  }
  std::printf("probe: %s: tightest convex radius %.4f at (%.3f, %.3f, %.3f), tightest concave radius %.4f at "
              "(%.3f, %.3f, %.3f)\n",
              what, convex, convex_at.X(), convex_at.Y(), convex_at.Z(), concave, concave_at.X(), concave_at.Y(),
              concave_at.Z());
}

gp_Vec outward_normal(const TopoDS_Face& face, const gp_Pnt2d& uv) {
  BRepAdaptor_Surface surface(face, false);
  gp_Pnt p;
  gp_Vec du;
  gp_Vec dv;
  surface.D1(uv.X(), uv.Y(), p, du, dv);
  gp_Vec n = du.Crossed(dv);
  if (n.Magnitude() < 1.0e-12) {
    return gp_Vec();
  }
  n.Normalize();
  return face.Orientation() == TopAbs_REVERSED ? -n : n;
}

// Each edge between two faces: their indices, the angle between the faces'
// outward normals along it (smallest and largest of 21 points) and whether
// the edge is convex or concave at its middle.
void probe_edges(const g::Shape& body) {
  const auto index_of = [&](const TopoDS_Shape& face) {
    for (int f = 0; f < body.face_count(); ++f) {
      if (body.face(f).IsSame(face)) {
        return f;
      }
    }
    return -1;
  };
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edge_faces;
  TopExp::MapShapesAndAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  for (int e = 1; e <= edge_faces.Extent(); ++e) {
    const NCollection_List<TopoDS_Shape>& faces = edge_faces(e);
    if (faces.Extent() != 2 || faces.First().IsSame(faces.Last())) {
      continue;
    }
    const TopoDS_Face f1 = TopoDS::Face(faces.First());
    const TopoDS_Face f2 = TopoDS::Face(faces.Last());
    TopoDS_Edge in_f1;
    for (TopExp_Explorer it(f1, TopAbs_EDGE); it.More(); it.Next()) {
      if (it.Current().IsSame(edge_faces.FindKey(e))) {
        in_f1 = TopoDS::Edge(it.Current());
        break;
      }
    }
    if (in_f1.IsNull() || BRep_Tool::Degenerated(in_f1)) {
      continue;
    }
    TopoDS_Edge in_f2 = in_f1;
    for (TopExp_Explorer it(f2, TopAbs_EDGE); it.More(); it.Next()) {
      if (it.Current().IsSame(in_f1)) {
        in_f2 = TopoDS::Edge(it.Current());
        break;
      }
    }
    double a1 = 0.0, b1 = 0.0, a2 = 0.0, b2 = 0.0;
    const Handle(Geom2d_Curve) c1 = BRep_Tool::CurveOnSurface(in_f1, f1, a1, b1);
    const Handle(Geom2d_Curve) c2 = BRep_Tool::CurveOnSurface(in_f2, f2, a2, b2);
    if (c1.IsNull() || c2.IsNull()) {
      continue;
    }
    BRepAdaptor_Curve curve(in_f1);
    double least = 180.0;
    double most = 0.0;
    const char* kind = "?";
    for (int k = 0; k <= 20; ++k) {
      const double t = a1 + (b1 - a1) * k / 20.0;
      const double t2 = a2 + (b2 - a2) * k / 20.0;
      const gp_Vec n1 = outward_normal(f1, c1->Value(t));
      const gp_Vec n2 = outward_normal(f2, c2->Value(t2));
      if (n1.Magnitude() < 0.5 || n2.Magnitude() < 0.5) {
        continue;
      }
      const double angle = n1.Angle(n2) * 180.0 / kPi;
      least = std::min(least, angle);
      most = std::max(most, angle);
      if (k == 10) {
        gp_Pnt p;
        gp_Vec tangent;
        curve.D1(t, p, tangent);
        if (in_f1.Orientation() == TopAbs_REVERSED) {
          tangent.Reverse();
        }
        // Into f1 from the edge: n1 x t; convex where f2's normal points
        // away from it.
        kind = n2.Dot(n1.Crossed(tangent)) < 0.0 ? "convex" : "concave";
      }
    }
    std::printf("probe: edge %d between faces %d and %d: %s at its middle, angle %.3f to %.3f degrees, length %.4f\n",
                e, index_of(f1), index_of(f2), kind, least, most, GCPnts_AbscissaPoint::Length(curve));
  }
}

void probe_rounded_2(const g::Shape& body) {
  static bool probed = false;
  if (probed) {
    return;
  }
  probed = true;
  const TopoDS_Face top = face_named(&body, "F1:top");
  const TopoDS_Face bottom = face_named(&body, removed_faces()[1]);
  const TopoDS_Face step = face_named(&body, g::face_name("F4", "end", plate_region().name));
  std::printf("probe: top %s, bottom %s, step %s\n", top.IsNull() ? "missing" : "found",
              bottom.IsNull() ? "missing" : "found", step.IsNull() ? "missing" : "found");
  probe_edges(body);
  for (int f = 0; f < body.face_count(); ++f) {
    if (BRepAdaptor_Surface(body.face(f), false).GetType() == GeomAbs_BSplineSurface) {
      probe_curvature(("face " + std::to_string(f)).c_str(), body.face(f));
    }
  }
  // The whole body closed, and with its openings one at a time.
  for (const double wall : {1.0, 2.0}) {
    probe_offset("the body closed", body.occt(), wall, GeomAbs_Arc, {});
  }
  probe_offset("the body closed", body.occt(), 2.0, GeomAbs_Intersection, {});
  probe_offset("the body, top out 0.5", body.occt(), 2.0, GeomAbs_Arc, {{top, 0.5}});
  probe_offset("the body, bottom out 1.5, step in 2.5", body.occt(), 2.0, GeomAbs_Arc, {{bottom, 1.5}, {step, -2.5}});
  probe_offset("the body, bottom out 1.5", body.occt(), 2.0, GeomAbs_Arc, {{bottom, 1.5}});
  probe_offset("the body, bottom out 2.5", body.occt(), 2.0, GeomAbs_Arc, {{bottom, 2.5}});
  probe_offset("the body, top out 1.5, bottom out 1.5, step in 2.5 (the cavity)", body.occt(), 2.0, GeomAbs_Arc,
               {{top, 1.5}, {bottom, 1.5}, {step, -2.5}});
  probe_offset("the body, top out 1.5, bottom out 1.5, step in 2.5 (the cavity)", body.occt(), 2.0,
               GeomAbs_Intersection, {{top, 1.5}, {bottom, 1.5}, {step, -2.5}});
  probe_offset("the body, top out 1.0, bottom out 1.0, step in 1.5 (the cavity at 1 mm)", body.occt(), 1.0,
               GeomAbs_Arc, {{top, 1.0}, {bottom, 1.0}, {step, -1.5}});
  // The parts and some of them joined, closed.
  const Parts p = parts();
  if (!p.cylinder || !p.sphere || !p.loft || !p.plate) {
    std::printf("probe: the parts could not be built\n");
    return;
  }
  const ShapePtr cylinder_sphere = joined(p.cylinder, p.sphere);
  const ShapePtr sphere_loft = joined(p.sphere, p.loft);
  const ShapePtr loft_plate = joined(p.loft, p.plate);
  const ShapePtr without_plate = joined(cylinder_sphere, p.loft);
  for (const double wall : {1.0, 2.0}) {
    probe_offset("the loft alone, closed", p.loft->occt(), wall, GeomAbs_Arc, {});
    probe_offset("the cylinder and the sphere, closed", cylinder_sphere->occt(), wall, GeomAbs_Arc, {});
    probe_offset("the sphere and the loft, closed", sphere_loft->occt(), wall, GeomAbs_Arc, {});
    probe_offset("the loft and the plate, closed", loft_plate->occt(), wall, GeomAbs_Arc, {});
    probe_offset("the body without the plate, closed", without_plate->occt(), wall, GeomAbs_Arc, {});
  }
  if (sphere_loft) {
    for (int f = 0; f < sphere_loft->face_count(); ++f) {
      if (BRepAdaptor_Surface(sphere_loft->face(f), false).GetType() == GeomAbs_BSplineSurface) {
        probe_curvature("the sphere and the loft's B-spline face", sphere_loft->face(f));
      }
    }
  }
  if (without_plate) {
    const TopoDS_Face its_top = face_named(without_plate.get(), "F1:top");
    const TopoDS_Face its_end =
        face_named(without_plate.get(), g::face_name("F3", "end", loft_end_region_name()));
    std::printf("probe: without the plate: top %s, the loft's end %s\n", its_top.IsNull() ? "missing" : "found",
                its_end.IsNull() ? "missing" : "found");
    probe_offset("the body without the plate, top and the loft's end out 0.5", without_plate->occt(), 2.0,
                 GeomAbs_Arc, {{its_top, 0.5}, {its_end, 0.5}});
    probe_offset("the body without the plate, the loft's end out 0.5", without_plate->occt(), 2.0, GeomAbs_Arc,
                 {{its_end, 0.5}});
  }
  std::fflush(stdout);
}

void test_rounded_2() {
  const ShapePtr body = combined_body();
  if (!body) {
    return;
  }
  const double wall = 2.0;
  const char* const label = "rounded 2 mm";
  std::string error;
  const ShapePtr result = shelled(label, *body, wall, true, error);
  if (!result) {
    probe_rounded_2(*body);
  }
  CHECK(result != nullptr);
  if (result) {
    check_wall(label, *body, *result, wall);
  }
}

void test_sharp_1() {
  const ShapePtr body = combined_body();
  if (!body) {
    return;
  }
  const double wall = 1.0;
  const char* const label = "sharp 1 mm";
  std::string error;
  const ShapePtr result = shelled(label, *body, wall, false, error);
  if (result) {
    check_wall(label, *body, *result, wall);
    return;
  }
  // Refused only where a corner's inside walls do not meet, in words, with
  // the Rounded shell type said to build it.
  const std::string said = g::error_message(error);
  std::printf("%s: refused: %s\n", label, said.c_str());
  CHECK(said.find("inside walls that do not meet there") != std::string::npos &&
        said.find("Rounded shell type") != std::string::npos);
}

// (mitcad#6070) The body without its narrow parts asked for by two cavities
// while a CavityMemory lives, as a refused Sharp shell and its question
// whether Rounded builds the wall ask for it: the second is given the
// answer of the first, the same body as without a memory. Asked for twice by
// one cavity, it is worked out twice.
void test_narrow_parts_kept() {
  const ShapePtr body = combined_body();
  if (!body) {
    return;
  }
  const std::vector<std::string> open = removed_faces();
  std::set<int> removed;
  for (int f = 0; f < body->face_count(); ++f) {
    for (const std::string& name : body->face_names(f)) {
      if (std::find(open.begin(), open.end(), name) != open.end()) {
        removed.insert(f);
      }
    }
  }
  CHECK(removed.size() == open.size());
  const g::detail::NarrowParts afresh = g::detail::without_narrow_parts(*body, removed, 2.0);
  CHECK(afresh.shape != nullptr);
  g::detail::CavityMemory memory;
  const g::detail::NarrowParts first = g::detail::without_narrow_parts(*body, removed, 2.0);
  CHECK(memory.removals() == 1);
  CHECK(memory.known_removals() == 0);
  memory.next_cavity();
  const g::detail::NarrowParts again = g::detail::without_narrow_parts(*body, removed, 2.0);
  CHECK(memory.removals() == 1);
  CHECK(memory.known_removals() == 1);
  g::detail::CavityMemory one_cavity;
  g::detail::without_narrow_parts(*body, removed, 2.0);
  g::detail::without_narrow_parts(*body, removed, 2.0);
  CHECK(one_cavity.removals() == 2);
  CHECK(one_cavity.known_removals() == 0);
  CHECK(!memory.crashed());
  if (!afresh.shape || !first.shape || !again.shape) {
    CHECK(false);
    return;
  }
  CHECK(again.shape->occt().IsSame(first.shape->occt()));
  CHECK(again.removed == first.removed);
  CHECK(again.parts == first.parts);
  CHECK(first.shape->face_count() == afresh.shape->face_count());
  CHECK(first.removed == afresh.removed);
  CHECK(first.parts == afresh.parts);
  const double volume = volume_of(afresh.shape->occt());
  std::printf("without the narrow parts: %.6f mm3, kept %.6f mm3\n", volume, volume_of(again.shape->occt()));
  CHECK(std::abs(volume_of(again.shape->occt()) - volume) <= 1.0e-9 * volume);
}

// (mitcad#6070) The body without its narrow parts with how much it changes
// left for later, as the kernel's wall without them asks for it: the same
// body and parts, and the answer is the one given at once. A body that
// changes by more than its parts may hold is not the body without them.
void test_narrow_parts_measured_later() {
  const ShapePtr body = combined_body();
  if (!body) {
    return;
  }
  const std::vector<std::string> open = removed_faces();
  std::set<int> removed;
  for (int f = 0; f < body->face_count(); ++f) {
    for (const std::string& name : body->face_names(f)) {
      if (std::find(open.begin(), open.end(), name) != open.end()) {
        removed.insert(f);
      }
    }
  }
  const g::detail::NarrowParts at_once = g::detail::without_narrow_parts(*body, removed, 2.0);
  g::detail::NarrowParts later = g::detail::without_narrow_parts(*body, removed, 2.0, false);
  CHECK(at_once.shape != nullptr);
  CHECK(later.shape != nullptr);
  if (!at_once.shape || !later.shape) {
    return;
  }
  CHECK(later.parts == at_once.parts);
  CHECK(later.removed == at_once.removed);
  CHECK(later.allowed == at_once.allowed);
  CHECK(later.allowed > 0.0);
  const double volume = volume_of(at_once.shape->occt());
  const double changed = std::abs(volume_of(body->occt()) - volume);
  std::printf("the narrow parts: %.6f mm3 of the %.6f allowed\n", changed, later.allowed);
  CHECK(std::abs(volume_of(later.shape->occt()) - volume) <= 1.0e-9 * volume);
  CHECK(g::detail::narrow_parts_gone(*body, later));
  CHECK(changed > 0.01);
  later.allowed = 0.1 * changed;
  CHECK(!g::detail::narrow_parts_gone(*body, later));
  CHECK(!g::detail::narrow_parts_gone(*body, g::detail::NarrowParts()));
}

// (mitcad#6807) Which narrow faces beside a concave edge a 2 mm Sharp wall
// runs past whole. The combined body's step (1.5 wide, the plate's sides
// turning down from its outer edge): it does, and nothing keeps an inside
// there. The long sides of a plate 2 thick whose loft leans out over them (6
// in 18) and in over the short ones and the corners, the plate's bottom
// removed (as in the body of cli.shell_offset_family_reported): it does
// not, their inside runs on through the opening and up into the corner with
// the loft's; with the bottom kept it turns away from them there, and the
// wall, as thick as the plate, runs past them.
void test_passed_by_sharp_wall() {
  const ShapePtr combined = combined_body();
  if (!combined) {
    return;
  }
  const auto indices = [](const g::Shape& body, const std::vector<std::string>& names) {
    std::set<int> found;
    for (int f = 0; f < body.face_count(); ++f) {
      for (const std::string& name : names) {
        if (named(body, f, name)) {
          found.insert(f);
        }
      }
    }
    return found;
  };
  const std::set<int> open = indices(*combined, removed_faces());
  CHECK(open.size() == 2);
  const std::set<int> step = indices(*combined, {g::face_name("F4", "end", plate_region().name)});
  CHECK(step.size() == 1);
  const std::vector<int> narrow_faces = g::detail::narrow_beside_concave_edges(*combined, open, 2.0);
  const std::vector<int> passed = g::detail::passed_by_sharp_wall(*combined, open, narrow_faces, 2.0);
  for (const int f : step) {
    CHECK(std::find(narrow_faces.begin(), narrow_faces.end(), f) != narrow_faces.end());
    CHECK(std::find(passed.begin(), passed.end(), f) != passed.end());
  }

  const g::Region outline = rounded_rectangle(1, 32.0, 13.0, 4.0);
  g::ExtrudeSpec plate;
  plate.feature = "F1";
  plate.regions = {outline};
  plate.end = 2.0;
  g::LoftSpec loft;
  loft.feature = "F2";
  g::LoftSection foot;
  foot.frame.origin = gp_Pnt(0.0, 0.0, 2.0);
  foot.region = outline;
  g::LoftSection top;
  top.frame.origin = gp_Pnt(0.0, 0.0, 20.0);
  top.region = rounded_rectangle(11, 24.0, 19.0, 4.0);
  loft.sections = {foot, top};
  loft.merge_tangent = true;
  const ShapePtr standing = joined(g::extrude(plate), g::loft(loft));
  if (!standing) {
    CHECK(false);
    return;
  }
  const std::set<int> bottom = indices(*standing, {g::face_name("F1", "start", outline.name)});
  CHECK(bottom.size() == 1);
  const std::vector<int> sides = g::detail::narrow_beside_concave_edges(*standing, bottom, 2.0);
  CHECK(sides.size() == 2);
  CHECK(g::detail::passed_by_sharp_wall(*standing, bottom, sides, 2.0).empty());
  CHECK(g::detail::passed_by_sharp_wall(*standing, {}, sides, 2.0) == sides);
}

} // namespace
} // namespace test

// One part per ctest: `rounded_2`, `sharp_1`, `narrow_parts_kept` or
// `passed_by_sharp_wall`; none runs them all.
MITCAD_BUNDLED_TEST_ARGS(shell_combined_sphere_loft_plate) {
  mitcad::geometry::catch_occt_crashes();
  const std::string part = argc > 1 ? argv[1] : "";
  if (part.empty() || part == "rounded_2") {
    test::guarded("test_rounded_2", test::test_rounded_2);
  }
  if (part.empty() || part == "sharp_1") {
    test::guarded("test_sharp_1", test::test_sharp_1);
  }
  if (part.empty() || part == "narrow_parts_kept") {
    test::guarded("test_narrow_parts_kept", test::test_narrow_parts_kept);
    test::guarded("test_narrow_parts_measured_later", test::test_narrow_parts_measured_later);
  }
  if (part.empty() || part == "passed_by_sharp_wall") {
    test::guarded("test_passed_by_sharp_wall", test::test_passed_by_sharp_wall);
  }
  if (!part.empty() && part != "rounded_2" && part != "sharp_1" && part != "narrow_parts_kept" &&
      part != "passed_by_sharp_wall") {
    std::fprintf(stderr, "unknown part %s (rounded_2, sharp_1, narrow_parts_kept or passed_by_sharp_wall)\n",
                 part.c_str());
    return 2;
  }
  if (test::failures == 0) {
    std::puts("test_shell_combined_sphere_loft_plate: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
