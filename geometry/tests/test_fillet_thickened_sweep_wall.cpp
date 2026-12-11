// SPDX-License-Identifier: MIT
// A rounding where two walls of a thickened, stitched extrude-and-sweep
// meet (mitcad#3711, GitHub #1283), the reported chain rebuilt through the
// geometry facade as the model builds it:
//
//   Extrude1  an arc of radius 25 sqrt(2) (chord 50) swept straight 11 as
//             a surface;
//   Sweep2    a piece of the same circle swept along a path that leaves
//             the end of Extrude1's middle line tangentially and bends
//             away from the circle's centre: a two-point fitted spline
//             (natural at its far end) as reported, or two arcs, the
//             reporter's clean case;
//   Stitch2   the two at 0.01 mm;
//   Thicken2  4 mm (both sides, the side the design took being the
//             faces' normals');
//   Fillet1   6 mm on either edge where the wall on Extrude1's free edge
//             meets the wall on Sweep2's side.
//
// Reported: Fillet1 succeeded with an edge whose 3D curve lies up to
// 0.469 mm off its curve on a face beside it (its tolerance 0.703 mm, so
// the checker passed it), and the view drew dark marks at the rounding.
// Every step before Fillet1 is exact (1e-6 mm). The rounding's end at
// each vertex of the edge lies past both skins there, the extruded one and
// the swept one, which meet tangentially along the stitched seam; the
// kernel's fillet grows the skins past their bounds to meet the rounding
// (ChFi3d's intersection at the end). It grew the swept skin's B-spline
// only tangentially (C1), so the extruded skin's arc it then shares lay
// off it by up to 0.46 mm, and on the far side, where the skin is an offset
// of the B-spline, it did not grow it at all and closed the corner with a
// plate up to 2.6 mm off its edges. Port patch 3711 grows them continuous
// in curvature, offsets through their extended basis (0.003 to 0.006 mm
// here). The two-arc sweep's faces are tori, which grow exactly.
// Checked here, after each step: every edge's 3D curve lies within the
// stitch tolerance (0.01 mm) of its curves on its faces (measured exactly,
// as geometry/src/dressup.cpp's widen_inherited_curve_tolerances measures
// it), and the rounding is one valid solid. Each step's largest gap is
// printed, with the edges beyond the tolerance and the faces they lie
// between, and the gap of OCCT's own fillet of the same edge beside
// MitCad's.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <Adaptor3d_CurveOnSurface.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepLib_ValidateEdge.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "../src/dressup_check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "mitcad/geometry/surfaces.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

using EdgeFaces = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// The design's stitch tolerance, which every edge's curves must keep.
constexpr double kGap = 0.01;
// Extrude1's arc: its centre and radius (a chord of 50, 25 deep).
const gp_Pnt kCenter(25.0, 25.0, 0.0);
const double kRadius = 25.0 * std::sqrt(2.0);
// Sweep2's profile: the piece of the circle between these points.
const gp_Pnt kProfileStart(11.803660104740432, -7.800253251595194, 0.0);
const gp_Pnt kProfileEnd(40.05754912620731, -6.988595066239686, 0.0);
// The path: from the middle of the arc, along Extrude1's line onwards (+z,
// Extrude1 runs to -11) and away from the circle's centre (-y), to the
// fitted spline's second point.
const gp_Pnt kPathStart(25.0, 25.0 - 25.0 * std::sqrt(2.0), 0.0);
const gp_Vec kPathRun(0.0, -12.718316120491821, 20.955520829618386);

g::PathCurve curve_named(const std::string& name, const g::ModelCurve& curve) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve = curve;
  return piece;
}

// center + radius (cos t x_axis + sin t (normal x x_axis)), t from first to
// last.
g::ModelCurve arc(const gp_Pnt& center, const gp_Dir& normal, const gp_Dir& x_axis, double radius, double first,
                  double last) {
  g::ModelCurve curve;
  curve.kind = g::ModelCurveKind::Conic;
  curve.center = center;
  curve.normal = normal;
  curve.x_axis = x_axis;
  curve.major = radius;
  curve.minor = radius;
  curve.first = first;
  curve.last = last;
  return curve;
}

// The angle of a point of the circle about its centre, from +x, in [0, 2 pi).
double angle_on_circle(const gp_Pnt& point) {
  const double angle = std::atan2(point.Y() - kCenter.Y(), point.X() - kCenter.X());
  return angle < 0.0 ? angle + 2.0 * kPi : angle;
}

// Extrude1's sketch curve c2: the arc below the chord from (0, 0) to (50, 0).
g::Path extruded_arc() {
  return {curve_named("c2", arc(kCenter, gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), kRadius, 1.25 * kPi, 1.75 * kPi))};
}

// Sweep2's profile c5, on the same circle.
g::Path profile_arc() {
  return {curve_named("c5", arc(kCenter, gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), kRadius, angle_on_circle(kProfileStart),
                                angle_on_circle(kProfileEnd)))};
}

// The reported path: the cubic through the path's two points, tangent to
// +z at its start and natural (no second derivative) at its end, its start
// tangent as long as the chord (a third of it to the first inner pole).
g::Path spline_path() {
  const gp_Pnt p0 = kPathStart;
  const gp_Pnt p3 = kPathStart.Translated(kPathRun);
  const gp_Pnt p1 = p0.Translated(gp_Vec(0.0, 0.0, kPathRun.Magnitude() / 3.0));
  const gp_Pnt p2((p1.XYZ() + p3.XYZ()) / 2.0);
  g::ModelCurve curve;
  curve.kind = g::ModelCurveKind::BSpline;
  curve.degree = 3;
  curve.poles = {p0, p1, p2, p3};
  curve.knots = {0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0};
  return {curve_named("c4", curve)};
}

// The clean case: two arcs from the same start, tangent to +z there and to
// each other, bending the same way to the same end: 30 degrees of radius
// 20, then the arc that reaches the end.
g::Path two_arc_path() {
  const double r1 = 20.0;
  const double turn1 = kPi / 6.0;
  const gp_Pnt p0 = kPathStart;
  const gp_Pnt center1 = p0.Translated(gp_Vec(0.0, -r1, 0.0));
  const gp_Pnt middle = p0.Translated(gp_Vec(0.0, r1 * (std::cos(turn1) - 1.0), r1 * std::sin(turn1)));
  const gp_Vec along(0.0, -std::sin(turn1), std::cos(turn1));
  const gp_Vec inward(0.0, -std::cos(turn1), -std::sin(turn1));
  const gp_Vec rest(middle, kPathStart.Translated(kPathRun));
  const double ahead = rest.Dot(along);
  const double aside = rest.Dot(inward);
  const double turn2 = 2.0 * std::atan2(aside, ahead);
  const double r2 = ahead / std::sin(turn2);
  const gp_Pnt center2 = middle.Translated(r2 * inward);
  return {curve_named("c4", arc(center1, gp_Dir(1, 0, 0), gp_Dir(0, 1, 0), r1, 0.0, turn1)),
          curve_named("c8", arc(center2, gp_Dir(1, 0, 0), gp_Dir(-inward), r2, 0.0, turn2))};
}

// An edge's largest distance between its 3D curve and its curves on its
// faces, its tolerance and the faces it lies between.
struct EdgeGap {
  double deviation = 0.0;
  double tolerance = 0.0;
  std::string faces;
};

std::string face_label(const TopoDS_Shape& face, const g::Shape* named) {
  if (named != nullptr) {
    const int index = named->face_index(face);
    if (index >= 0 && !named->face_names(index).empty()) {
      return named->face_names(index).front();
    }
  }
  return "(unnamed face)";
}

// Every edge's gap, the largest first: measured exactly, as
// widen_inherited_curve_tolerances (geometry/src/dressup.cpp) measures it.
std::vector<EdgeGap> edge_gaps(const TopoDS_Shape& shape, const g::Shape* named) {
  EdgeFaces faces_of;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<EdgeGap> gaps;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces_of.FindKey(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    EdgeGap gap;
    gap.tolerance = BRep_Tool::Tolerance(edge);
    const occ::handle<Adaptor3d_Curve> curve = new BRepAdaptor_Curve(edge);
    for (const TopoDS_Shape& face : faces_of(i)) {
      gap.faces += (gap.faces.empty() ? "" : " | ") + face_label(face, named);
      const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
      for (TopExp_Explorer e(forward, TopAbs_EDGE); e.More(); e.Next()) {
        if (!e.Current().IsSame(edge)) {
          continue;
        }
        double first = 0.0;
        double last = 0.0;
        const occ::handle<Geom2d_Curve> pcurve =
            BRep_Tool::CurveOnSurface(TopoDS::Edge(e.Current()), forward, first, last);
        const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(forward);
        if (pcurve.IsNull() || surface.IsNull()) {
          continue;
        }
        const occ::handle<Adaptor3d_CurveOnSurface> on_surface = new Adaptor3d_CurveOnSurface(
            new Geom2dAdaptor_Curve(pcurve, first, last), new GeomAdaptor_Surface(surface));
        try {
          OCC_CATCH_SIGNALS
          BRepLib_ValidateEdge validate(curve, on_surface, BRep_Tool::SameParameter(edge));
          validate.SetExactMethod(true);
          validate.Process();
          if (validate.IsDone()) {
            gap.deviation = std::max(gap.deviation, validate.GetMaxDistance());
          }
        } catch (const Standard_Failure&) {
          gap.deviation = std::max(gap.deviation, 1.0e9);
        }
      }
    }
    gaps.push_back(gap);
  }
  std::sort(gaps.begin(), gaps.end(), [](const EdgeGap& a, const EdgeGap& b) { return a.deviation > b.deviation; });
  return gaps;
}

// The case being checked (path and side), for the lines a failure prints.
std::string g_case;

// The step's largest gap printed, with the edges beyond the tolerance (the
// first eight) on the error output, so that a failed run's log names the
// step and the faces where the gap first appears; the largest gap.
double report(const std::string& step, const TopoDS_Shape& shape, const g::Shape* named) {
  const std::vector<EdgeGap> gaps = edge_gaps(shape, named);
  const double largest = gaps.empty() ? 0.0 : gaps.front().deviation;
  std::printf("  %s: %zu edges, the largest curve gap %.6f mm\n", step.c_str(), gaps.size(), largest);
  std::size_t shown = 0;
  for (const EdgeGap& gap : gaps) {
    if (gap.deviation <= kGap || shown == 8) {
      break;
    }
    std::fprintf(stderr, "%s: %s: gap %.6f mm, tolerance %.6f mm, between %s\n", g_case.c_str(), step.c_str(),
                 gap.deviation, gap.tolerance, gap.faces.c_str());
    ++shown;
  }
  return largest;
}

double report(const std::string& step, const g::Shape& shape) { return report(step, shape.occt(), &shape); }

bool starts_with(const std::string& text, const std::string& prefix) {
  return text.compare(0, prefix.size(), prefix) == 0;
}

// The names of the edges where the wall on Extrude1's face meets the wall
// on Sweep2's: the edges as long as the wall is thick from the ends of
// Sweep2's profile, between a wall of Extrude1's face and one of Sweep2's
// (a sweep along two arcs has a face per arc, its walls named with the
// piece).
std::vector<std::string> wall_corners(const g::Shape& thick, double thickness) {
  EdgeFaces faces_of;
  TopExp::MapShapesAndUniqueAncestors(thick.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<std::string> names;
  for (int e = 0; e < thick.edge_count(); ++e) {
    const TopoDS_Edge& edge = thick.edge(e);
    const int index = faces_of.FindIndex(edge);
    if (index == 0 || faces_of(index).Extent() != 2 || BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const gp_Pnt first = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt last = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    const auto at_profile_end = [](const gp_Pnt& p) {
      return p.Distance(kProfileStart) < 1.0e-4 || p.Distance(kProfileEnd) < 1.0e-4;
    };
    if (!(at_profile_end(first) || at_profile_end(last)) ||
        std::abs(GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge)) - std::abs(thickness)) > 1.0e-3) {
      continue;
    }
    bool extruded = false;
    bool swept = false;
    for (const TopoDS_Shape& face : faces_of(index)) {
      const std::string name = face_label(face, &thick);
      extruded = extruded || starts_with(name, "F89:wall(F50:side(c2)");
      swept = swept || starts_with(name, "F89:wall(F62:side(c5)");
    }
    if (extruded && swept && !thick.edge_name(e).empty()) {
      names.push_back(thick.edge_name(e));
    }
  }
  return names;
}

int solids_in(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// OCCT's own fillet of the same edge, its largest gap printed beside
// MitCad's (what the kernel gives before MitCad's dressup handles it).
void report_occt_fillet(const g::Shape& thick, const std::string& edge_name) {
  for (int e = 0; e < thick.edge_count(); ++e) {
    if (thick.edge_name(e) != edge_name) {
      continue;
    }
    try {
      OCC_CATCH_SIGNALS
      BRepFilletAPI_MakeFillet occt(thick.occt());
      occt.Add(6.0, thick.edge(e));
      occt.Build();
      if (occt.IsDone()) {
        report("OCCT's own fillet", occt.Shape(), nullptr);
      } else {
        std::printf("  OCCT's own fillet: not done\n");
      }
    } catch (const Standard_Failure& failure) {
      std::printf("  OCCT's own fillet: %s\n", failure.what());
    }
    return;
  }
}

// Where a warning that the rounding hangs past a face lies (mitcad#3986),
// printed: its places; the faces of Thicken2 and of the result within 2 mm
// of its point, each with how far the point lies out of its surface along
// the outward normal at its foot (and how straight over the foot it lies,
// 1 straight); and the edges of the face beside it by their distance from
// the point's foot on its surface.
void print_hang(const g::Shape& thick, const g::Shape& rounded, double radius) {
  const g::detail::DressupFinding found =
      g::detail::dressup_check(thick, rounded, "F92", "fillet", g::detail::DressupSide::Outside, radius);
  std::printf("  the warning: %s\n", found.text.c_str());
  std::string beside;
  gp_Pnt at;
  bool has_point = false;
  int named = 0;
  for (const g::Shape::NotePlace& place : found.places) {
    if (place.kind == g::Shape::NotePlace::Kind::Point) {
      at = gp_Pnt(place.point[0], place.point[1], place.point[2]);
      has_point = true;
      std::printf("    at %.4f %.4f %.4f\n", at.X(), at.Y(), at.Z());
      continue;
    }
    std::printf("    %s\n", place.name.c_str());
    if (++named == 2) {
      beside = place.name;
    }
  }
  if (!has_point) {
    return;
  }
  const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(at).Vertex();
  const g::Shape* shapes[] = {&thick, &rounded};
  const char* labels[] = {"Thicken2", "Fillet1"};
  for (int s = 0; s < 2; ++s) {
    const g::Shape& shape = *shapes[s];
    for (int f = 0; f < shape.face_count(); ++f) {
      const TopoDS_Face& face = shape.face(f);
      BRepExtrema_DistShapeShape to_face(vertex, face);
      if (!to_face.IsDone() || to_face.Value() > 2.0) {
        continue;
      }
      const std::string name = shape.face_names(f).empty() ? "(unnamed)" : shape.face_names(f).front();
      // (A trimmed surface taken whole, as the check takes it.)
      occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
      for (occ::handle<Geom_RectangularTrimmedSurface> trimmed =
               occ::down_cast<Geom_RectangularTrimmedSurface>(surface);
           !trimmed.IsNull(); trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
        surface = trimmed->BasisSurface();
      }
      double out = 0.0;
      double straight = 0.0;
      int type = -1;
      if (!surface.IsNull()) {
        type = static_cast<int>(GeomAdaptor_Surface(surface).GetType());
        GeomAPI_ProjectPointOnSurf projected(at, surface);
        if (projected.NbPoints() == 0) {
          std::printf("    %s face %s: no foot on its surface\n", labels[s],
                      shape.face_names(f).empty() ? "(unnamed)" : shape.face_names(f).front().c_str());
        } else {
          double u = 0.0;
          double v = 0.0;
          projected.LowerDistanceParameters(u, v);
          gp_Pnt p;
          gp_Vec du;
          gp_Vec dv;
          surface->D1(u, v, p, du, dv);
          gp_Vec normal = du.Crossed(dv);
          const gp_Vec off(projected.NearestPoint(), at);
          if (normal.Magnitude() > 1.0e-12 && off.Magnitude() > 1.0e-12) {
            normal.Normalize();
            if (face.Orientation() == TopAbs_REVERSED) {
              normal.Reverse();
            }
            out = off.Dot(normal);
            straight = std::abs(out) / off.Magnitude();
          }
        }
      }
      std::printf("    %s face %s (surface type %d): %.4f mm away, %.4f mm out of its surface (straight %.3f)\n",
                  labels[s], name.c_str(), type, to_face.Value(), out, straight);
    }
  }
  for (const int b : thick.matching_faces(beside)) {
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(thick.face(b));
    if (surface.IsNull()) {
      continue;
    }
    GeomAPI_ProjectPointOnSurf projected(at, surface);
    if (projected.NbPoints() == 0) {
      continue;
    }
    const gp_Pnt foot = projected.NearestPoint();
    std::printf("    the foot on %s: %.4f %.4f %.4f\n", beside.c_str(), foot.X(), foot.Y(), foot.Z());
    const TopoDS_Vertex foot_vertex = BRepBuilderAPI_MakeVertex(foot).Vertex();
    for (TopExp_Explorer e(thick.face(b), TopAbs_EDGE); e.More(); e.Next()) {
      const int edge = thick.edge_index(e.Current());
      BRepExtrema_DistShapeShape to_edge(foot_vertex, e.Current());
      std::printf("      edge %s: %.4f mm from the foot\n", edge >= 0 ? thick.edge_name(edge).c_str() : "(none)",
                  to_edge.IsDone() ? to_edge.Value() : -1.0);
    }
  }
}

// The chain along `path`, thickened by `thickness`, then each wall corner
// rounded 6 on its own.
void check_chain(const char* label, const g::Path& path, double thickness) {
  std::printf("%s, thickened %g:\n", label, thickness);
  g_case = std::string(label) + ", thickened " + std::to_string(thickness);
  const g::ShapePtr extruded = g::extrude_sheet("F50", {extruded_arc()}, gp_Vec(), gp_Dir(0, 0, -1), 11.0, 0.0);
  const g::ShapePtr swept = g::sweep_sheet("F62", {profile_arc()}, path, gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)),
                                           1.0, 0.0, g::SweepOrientation::Perpendicular);
  CHECK(report("Extrude1", *extruded) <= kGap);
  CHECK(report("Sweep2", *swept) <= kGap);
  const g::ShapePtr sewn = g::stitch({swept.get(), extruded.get()}, kGap);
  CHECK(report("Stitch2", *sewn) <= kGap);
  const g::ShapePtr thick = g::thicken("F89", *sewn, thickness, false);
  CHECK(report("Thicken2", *thick) <= kGap);
  CHECK(solids_in(thick->occt()) == 1);
  const std::vector<std::string> corners = wall_corners(*thick, thickness);
  CHECK(corners.size() == 2);
  for (const std::string& corner : corners) {
    std::printf("  Fillet1 6 on %s\n", corner.c_str());
    g_case = std::string(label) + ", thickened " + std::to_string(thickness) + ", rounded on " + corner;
    report_occt_fillet(*thick, corner);
    try {
      const g::ShapePtr rounded = g::fillet("F92", *thick, std::vector<std::string>{corner}, 6.0);
      const double largest = report("Fillet1", *rounded);
      CHECK(largest <= kGap);
      CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
      CHECK(solids_in(rounded->occt()) == 1);
      // No warning that the rounding hangs past the flat wall beside it:
      // its end follows the swept skin the kernel grew over it, which lies
      // farther out than the wall reaches (mitcad#3986).
      for (const std::string& note : rounded->notes()) {
        std::printf("  Fillet1's note: %s\n", note.c_str());
      }
      const bool hangs = std::any_of(rounded->notes().begin(), rounded->notes().end(),
                                     [](const std::string& note) { return note.find("hangs") != std::string::npos; });
      if (hangs) {
        print_hang(*thick, *rounded, 6.0);
      }
      CHECK(!hangs);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "%s, thickened %g, Fillet1 on %s failed: %s\n", label, thickness, corner.c_str(),
                   error.what());
      ++failures;
    }
  }
}

void test_spline_path_one_side() { check_chain("the spline path", spline_path(), 4.0); }
void test_spline_path_other_side() { check_chain("the spline path", spline_path(), -4.0); }
void test_two_arc_path_one_side() { check_chain("two arcs", two_arc_path(), 4.0); }
void test_two_arc_path_other_side() { check_chain("two arcs", two_arc_path(), -4.0); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_thickened_sweep_wall) {
  test::guarded("test_spline_path_one_side", test::test_spline_path_one_side);
  test::guarded("test_spline_path_other_side", test::test_spline_path_other_side);
  test::guarded("test_two_arc_path_one_side", test::test_two_arc_path_one_side);
  test::guarded("test_two_arc_path_other_side", test::test_two_arc_path_other_side);
  if (test::failures == 0) {
    std::puts("test_fillet_thickened_sweep_wall: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
