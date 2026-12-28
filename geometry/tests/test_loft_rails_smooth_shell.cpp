// SPDX-License-Identifier: MIT
// Shell, Thicken and Offset Face of a solid loft through three closed
// spline sections along four rails (mitcad#5670, GitHub mitcad/Mitcad#1776),
// through the geometry facade as the model builds it.
//
// The reported design: a fuselage-like loft (Tangent Edges Merge) through
// three closed fitted splines about 10 x 9, 32 x 30 and 10.5 x 9 mm at
// 1, 71.5 and 243 mm along its axis, each through four points, and four
// spline rails through those points (top and bottom, and the two sides).
// The rails split each section into four pieces, so the side was four
// faces, each on a surface of its own. Where the sections run on smoothly
// through the rails, the faces beside a rail met at a crease that grows
// from nothing at the sections to its largest between them (the pieces'
// derivatives across the rail stood in a different ratio in each section,
// and the stretch between neighbouring rails turned each side its own
// way), and Shell Inside 1 mm Sharp with one end removed ran into the
// kernel's time limit (300 s). The loft now eases the pieces across such
// rails, stretches the section without slope at them and joins the faces
// into pieces of one surface (geometry/src/loft_skin.cpp, ease_rail_seams,
// rail_share, joined_sides). The side's knot at the middle section, where
// the blend between the sections stays still, now comes out once within
// the bends' fit: within 1e-7 mm it stayed, and the side's surfaces were
// C0 by their knots, which the kernel's offset refuses.
//
// The parts (one ctest each, geometry/tests/bundled/
// test_loft_rails_smooth_shell.cmake):
// - four_rails_loft: a valid solid of six faces, the four side faces
//   tangent to each other along the rails within 1e-6 rad (between the
//   sections too), pieces of one surface closing on itself and C1, and every
//   rail on the loft within 1e-5 mm. Its ctest traces the side faces
//   (MITCAD_TRACE_LOFT_SIDES): how the pieces were eased, why faces did
//   not join or close, and the surfaces the faces got.
// - four_rails_shell_inside_sharp: the reported case, Inside 1 mm, Sharp,
//   Tangent Chain on, the first section's end removed: a valid single
//   solid of the kept faces' area times the wall, without a note, well
//   within the time limit.
// - four_rails_thicken_offset: the same loft as a surface thickened 1 mm
//   symmetric, and the solid loft's side faces moved 0.5 mm out by Offset
//   Face: each a valid single solid of the volume its area gives, within
//   kOtherSeconds each. The side moved 0.5 mm in is a known failure
//   (docs/development.md, "Known failures in geometry tests"): refused in
//   words.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <exception>
#include <functional>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/surfaces.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

using EdgeFaces = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

const char* const kLoft = "F9";
const char* const kRegion = "r{c5}";

// The places of the sections along the loft's axis (z), and each
// section's half width (the sides' x), top and bottom (y), as the
// reported design's profiles have them.
struct Station {
  double z;
  double side;
  double top;
  double bottom;
};

const std::vector<Station> kStations{
    {1.0, 5.194314608284486, 4.034792182502991, -5.081926390165695},
    {71.5, 16.10662657262088, 20.171395685737817, -9.860356584414719},
    {243.0, 5.271484904603089, 3.616450896179337, -5.430782581808612},
};

// A closed cubic spline through the section's four points (a side, the
// top, the other side, the bottom), parameterised by chord length, as a
// sketch's closed fitted spline.
g::Region section_outline(const Station& station) {
  const std::vector<gp_Pnt2d> points{{station.side, 0.0}, {0.0, station.top}, {-station.side, 0.0},
                                     {0.0, station.bottom}};
  const int n = static_cast<int>(points.size());
  occ::handle<NCollection_HArray1<gp_Pnt2d>> through = new NCollection_HArray1<gp_Pnt2d>(1, n);
  // A periodic interpolation takes one parameter more than points.
  occ::handle<NCollection_HArray1<double>> at = new NCollection_HArray1<double>(1, n + 1);
  double length = 0.0;
  for (int i = 0; i < n; ++i) {
    through->SetValue(i + 1, points[static_cast<std::size_t>(i)]);
    if (i > 0) {
      length += points[static_cast<std::size_t>(i)].Distance(points[static_cast<std::size_t>(i - 1)]);
    }
    at->SetValue(i + 1, length);
  }
  at->SetValue(n + 1, length + points.back().Distance(points.front()));
  Geom2dAPI_Interpolate interpolate(through, at, true, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const occ::handle<Geom2d_BSplineCurve> curve = interpolate.Curve();
  g::Segment spline;
  spline.name = "c5";
  spline.kind = g::SegmentKind::BSpline;
  spline.degree = curve->Degree();
  spline.periodic = curve->IsPeriodic();
  for (int i = 1; i <= curve->NbPoles(); ++i) {
    spline.poles.push_back(curve->Pole(i));
  }
  for (int i = 1; i <= curve->NbKnots(); ++i) {
    spline.knots.push_back(curve->Knot(i));
    spline.multiplicities.push_back(curve->Multiplicity(i));
  }
  spline.start = spline.end = curve->Value(curve->FirstParameter());
  g::Region region;
  region.name = kRegion;
  region.loops.push_back(g::Loop{{spline}});
  return region;
}

// A cubic spline rail through the points, parameterised by chord length.
g::Path rail_through(const std::string& name, const std::vector<gp_Pnt>& points) {
  const int n = static_cast<int>(points.size());
  occ::handle<NCollection_HArray1<gp_Pnt>> through = new NCollection_HArray1<gp_Pnt>(1, n);
  occ::handle<NCollection_HArray1<double>> at = new NCollection_HArray1<double>(1, n);
  double length = 0.0;
  for (int i = 0; i < n; ++i) {
    through->SetValue(i + 1, points[static_cast<std::size_t>(i)]);
    if (i > 0) {
      length += points[static_cast<std::size_t>(i)].Distance(points[static_cast<std::size_t>(i - 1)]);
    }
    at->SetValue(i + 1, length);
  }
  GeomAPI_Interpolate interpolate(through, at, false, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const occ::handle<Geom_BSplineCurve> curve = interpolate.Curve();
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::BSpline;
  piece.curve.degree = curve->Degree();
  for (int i = 1; i <= curve->NbPoles(); ++i) {
    piece.curve.poles.push_back(curve->Pole(i));
  }
  const NCollection_Array1<double>& knots = curve->KnotSequence();
  for (int i = knots.Lower(); i <= knots.Upper(); ++i) {
    piece.curve.knots.push_back(knots(i));
  }
  piece.curve.first = curve->FirstParameter();
  piece.curve.last = curve->LastParameter();
  piece.curve.closed = false;
  return {piece};
}

// The rails' points: through each section's points, a little beyond the
// first and last section (beyond the sections a rail is not used), and a
// point or two between the sections, shaped as the reported design's.
std::vector<gp_Pnt> top_points() {
  return {{0, 3.95, 0},
          {0, kStations[0].top, kStations[0].z},
          {0, 12.0, 30.0},
          {0, 18.8, 55.0},
          {0, kStations[1].top, kStations[1].z},
          {0, 17.9, 110.0},
          {0, 9.0, 184.0},
          {0, kStations[2].top, kStations[2].z},
          {0, 3.55, 245.0}};
}

std::vector<gp_Pnt> bottom_points() {
  return {{0, -5.05, 0},
          {0, kStations[0].bottom, kStations[0].z},
          {0, -9.2, 41.0},
          {0, kStations[1].bottom, kStations[1].z},
          {0, -8.4, 150.0},
          {0, kStations[2].bottom, kStations[2].z},
          {0, -5.4, 245.0}};
}

std::vector<gp_Pnt> side_points(double sign) {
  return {{sign * 5.1, 0, 0},
          {sign * kStations[0].side, 0, kStations[0].z},
          {sign * 13.6, 0, 35.0},
          {sign * kStations[1].side, 0, kStations[1].z},
          {sign * 11.2, 0, 160.0},
          {sign * kStations[2].side, 0, kStations[2].z},
          {sign * 5.21, 0, 245.0}};
}

// The loft as the model builds the reported one: three profiles, Tangent
// Edges Merge, a new body (or a surface), along four rails (top, bottom,
// the two sides).
g::LoftSpec loft_spec(bool solid) {
  g::LoftSpec spec;
  spec.feature = kLoft;
  for (const Station& station : kStations) {
    g::LoftSection section;
    section.frame.origin = gp_Pnt(0, 0, station.z);
    section.region = section_outline(station);
    spec.sections.push_back(section);
  }
  spec.merge_tangent = true;
  spec.solid = solid;
  spec.rails.push_back(rail_through("c1", top_points()));
  spec.rails.push_back(rail_through("c13", bottom_points()));
  spec.rails.push_back(rail_through("c2", side_points(-1.0)));
  spec.rails.push_back(rail_through("c10", side_points(1.0)));
  return spec;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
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

bool is_side(const g::Shape& shape, int index) {
  const std::vector<std::string>& names = shape.face_names(index);
  return std::any_of(names.begin(), names.end(),
                     [](const std::string& n) { return n.rfind(std::string(kLoft) + ":side(", 0) == 0; });
}

// The unit normal of the face's surface at its point nearest p.
gp_Vec normal_at(const TopoDS_Face& face, const gp_Pnt& p) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  GeomAPI_ProjectPointOnSurf projection(p, surface);
  if (projection.NbPoints() == 0) {
    return gp_Vec(0, 0, 0);
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  gp_Pnt on;
  gp_Vec su;
  gp_Vec sv;
  surface->D1(u, v, on, su, sv);
  const gp_Vec n = su.Crossed(sv);
  return n.Magnitude() > 1.0e-12 ? n.Normalized() : gp_Vec(0, 0, 0);
}

// The largest angle between the side faces' tangent planes along the
// edges two side faces share: nine points along each, between the
// sections too. -1 where no edge is shared.
double worst_crease(const g::Shape& loft) {
  EdgeFaces edge_faces;
  TopExp::MapShapesAndAncestors(loft.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  const auto side_face = [&](const TopoDS_Shape& face) {
    for (int index = 0; index < loft.face_count(); ++index) {
      if (loft.face(index).IsSame(face)) {
        return is_side(loft, index);
      }
    }
    return false;
  };
  double worst = -1.0;
  for (int e = 1; e <= edge_faces.Extent(); ++e) {
    const NCollection_List<TopoDS_Shape>& faces = edge_faces(e);
    if (faces.Extent() != 2 || !side_face(faces.First()) || !side_face(faces.Last()) ||
        faces.First().IsSame(faces.Last())) {
      continue;
    }
    const BRepAdaptor_Curve curve(TopoDS::Edge(edge_faces.FindKey(e)));
    for (int k = 1; k <= 9; ++k) {
      const gp_Pnt p =
          curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 10.0);
      const gp_Vec a = normal_at(TopoDS::Face(faces.First()), p);
      const gp_Vec b = normal_at(TopoDS::Face(faces.Last()), p);
      if (a.Magnitude() < 0.5 || b.Magnitude() < 0.5) {
        worst = std::max(worst, kPi);
        continue;
      }
      const double angle = a.Angle(b);
      worst = std::max(worst, std::min(angle, kPi - angle));
    }
  }
  return worst;
}

// From the loft's faces (not its solid, which holds the points inside it).
double distance_to_faces(const g::Shape& shape, const gp_Pnt& p) {
  const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(p).Vertex();
  double nearest = 1.0e9;
  for (int index = 0; index < shape.face_count(); ++index) {
    BRepExtrema_DistShapeShape extrema(vertex, shape.face(index));
    if (extrema.IsDone()) {
      nearest = std::min(nearest, extrema.Value());
    }
  }
  return nearest;
}

// A rail's point at height z (on the rail's curve, between the sections).
gp_Pnt rail_point_at(const g::Path& rail, double z) {
  const g::ModelCurve& c = rail.front().curve;
  // Rebuild the curve and find z along it by bisection (z rises along it).
  NCollection_Array1<gp_Pnt> poles(1, static_cast<int>(c.poles.size()));
  for (std::size_t i = 0; i < c.poles.size(); ++i) {
    poles(static_cast<int>(i) + 1) = c.poles[i];
  }
  std::vector<double> distinct;
  std::vector<int> mults;
  for (const double knot : c.knots) {
    if (!distinct.empty() && std::abs(knot - distinct.back()) <= 1.0e-12) {
      ++mults.back();
    } else {
      distinct.push_back(knot);
      mults.push_back(1);
    }
  }
  NCollection_Array1<double> knots(1, static_cast<int>(distinct.size()));
  NCollection_Array1<int> multiplicities(1, static_cast<int>(distinct.size()));
  for (std::size_t i = 0; i < distinct.size(); ++i) {
    knots(static_cast<int>(i) + 1) = distinct[i];
    multiplicities(static_cast<int>(i) + 1) = mults[i];
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, knots, multiplicities, c.degree);
  double a = curve->FirstParameter();
  double b = curve->LastParameter();
  for (int k = 0; k < 100; ++k) {
    const double m = (a + b) / 2;
    if (curve->Value(m).Z() < z) {
      a = m;
    } else {
      b = m;
    }
  }
  return curve->Value((a + b) / 2);
}

// A refusal a person can read: words, none of the kernel's own names. A
// placed error (`[placed: {"message":…,"detail":…,"places":…}]`) is read
// by its message; its detail, for the trace, may name the kernel's error.
bool in_words(const std::string& refusal) {
  const std::size_t detail = refusal.find("\"detail\":");
  const std::string message = detail == std::string::npos ? refusal : refusal.substr(0, detail);
  return !message.empty() && message.find("Standard_") == std::string::npos &&
         message.find("BRepOffset_") == std::string::npos && message.find("StdFail") == std::string::npos;
}

// The time the thicken and each move may take (s): half the time limit of a
// feature's rebuild (300 s), on a loaded check machine.
constexpr double kOtherSeconds = 150.0;

// Runs `build`, timing it, within `seconds`: the result, or null with the
// error in `refusal`.
g::ShapePtr timed(const std::string& what, const std::function<g::ShapePtr()>& build, double seconds,
                  std::string& refusal) {
  const auto started = std::chrono::steady_clock::now();
  g::ShapePtr result;
  try {
    result = build();
  } catch (const std::exception& error) {
    refusal = error.what();
  }
  const double took = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
  std::printf("%s: %s in %.1f s\n", what.c_str(), result ? "built" : ("refused: " + refusal).c_str(), took);
  CHECK(took < seconds);
  return result;
}

// Runs `build`: a valid single solid, within `seconds`. The result, or null
// (a failed check).
g::ShapePtr built(const std::string& what, const std::function<g::ShapePtr()>& build, double seconds) {
  std::string refusal;
  const g::ShapePtr result = timed(what, build, seconds, refusal);
  CHECK(result != nullptr);
  if (!result) {
    return nullptr;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(count(result->occt(), TopAbs_SOLID) == 1);
  std::printf("%s: volume %.6f mm3, %d faces\n", what.c_str(), volume_of(result->occt()), result->face_count());
  for (const std::string& note : result->notes()) {
    std::printf("%s: note: %s\n", what.c_str(), note.c_str());
  }
  return result;
}

g::ShapePtr build_loft() {
  g::ShapePtr loft;
  try {
    loft = g::loft(loft_spec(true));
  } catch (const std::exception& error) {
    std::printf("the loft along four rails: %s\n", error.what());
  }
  CHECK(loft != nullptr);
  if (loft) {
    CHECK(BRepCheck_Analyzer(loft->occt()).IsValid());
    CHECK(count(loft->occt(), TopAbs_SOLID) == 1);
  }
  return loft;
}

g::ShellSpec shell_spec(double inside, double outside, bool rounded) {
  g::ShellSpec spec;
  spec.faces = {g::face_name(kLoft, "start", kRegion)};
  spec.inside = inside;
  spec.outside = outside;
  spec.tangent_chain = true;
  spec.rounded = rounded;
  return spec;
}

// Shells the loft with its first section's end removed: a valid single
// solid whose volume is the kept faces' area times the wall within 7 %.
// (The side is some 12 mm in radius, so a wall of 1 mm inside is about 4 %
// smaller and one outside as much larger; 0.9 or 1.1 mm is out of it.)
g::ShapePtr check_shell(const std::string& what, const g::Shape& loft, double inside, double outside, bool rounded,
                        double seconds) {
  const g::ShapePtr shell =
      built(what, [&] { return g::shell("F10", loft, shell_spec(inside, outside, rounded)); }, seconds);
  if (!shell) {
    return nullptr;
  }
  double kept = area_of(loft.occt());
  for (const int removed : loft.find_faces(g::face_name(kLoft, "start", kRegion))) {
    kept -= area_of(loft.face(removed));
  }
  const double share = volume_of(shell->occt()) / (kept * (inside + outside));
  std::printf("%s: %.4f of the kept faces' area %.4f mm2 times the wall\n", what.c_str(), share, kept);
  CHECK(share > 0.93 && share < 1.07);
  return shell;
}

void four_rails_loft() {
  const g::ShapePtr loft = build_loft();
  if (!loft) {
    return;
  }
  // Four side faces (the rails split each section in four) and two caps,
  // the side faces named after the sections' edge.
  CHECK(loft->face_count() == 6);
  int sides = 0;
  for (int index = 0; index < loft->face_count(); ++index) {
    if (is_side(*loft, index)) {
      ++sides;
    }
  }
  CHECK(sides == 4);
  CHECK(loft->find_faces(g::face_name(kLoft, "start", kRegion)).size() == 1);
  CHECK(loft->find_faces(g::face_name(kLoft, "end", kRegion)).size() == 1);
  // Tangent along the rails, between the sections too.
  const double crease = worst_crease(*loft);
  std::printf("four rails: the side faces meet along the rails at most %.3g rad apart\n", crease);
  CHECK(crease >= 0.0 && crease <= 1.0e-6);
  // Pieces of one surface closing on itself round the sections.
  for (int index = 0; index < loft->face_count(); ++index) {
    if (!is_side(*loft, index)) {
      continue;
    }
    const occ::handle<Geom_BSplineSurface> surface =
        occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(loft->face(index)));
    CHECK(!surface.IsNull());
    if (!surface.IsNull()) {
      CHECK(surface->IsUPeriodic());
      // C1 at least by its knots, also through the middle section, where
      // the blend's knot is lowered within the bends' fit: the kernel's
      // offset refuses a C0 surface (BRepOffset_C0Geometry).
      CHECK(surface->Continuity() != GeomAbs_C0);
      // Few poles round it: every section's piece of a face is fitted by
      // one number of spans, so their knots add nothing to each other. The
      // shells' times follow the pole count: 1399 poles round it, from
      // pieces fitted with knots of their own, made Shell three to seven
      // times slower than the some 300 of the four faces before the easing.
      std::printf("four rails: the side's surface has %d x %d poles\n", surface->NbUPoles(),
                  surface->NbVPoles());
      CHECK(surface->NbUPoles() < 600);
    }
  }
  // The rails still lie on the loft.
  const g::LoftSpec spec = loft_spec(true);
  for (const g::Path& rail : spec.rails) {
    for (const double z : {10.0, 40.0, 71.5, 120.0, 200.0, 240.0}) {
      const double off = distance_to_faces(*loft, rail_point_at(rail, z));
      std::printf("rail at z = %.1f: %.3g mm off the loft\n", z, off);
      CHECK(off <= 1.0e-5);
    }
  }
}

void four_rails_shell_inside_sharp() {
  const g::ShapePtr loft = build_loft();
  if (!loft) {
    return;
  }
  const double before = volume_of(loft->occt());
  const g::ShapePtr shell = check_shell("four rails, Shell Inside 1 mm Sharp", *loft, 1.0, 0.0, false, 100.0);
  if (shell) {
    CHECK(shell->notes().empty());
  }
  // The loft is left as it was.
  CHECK(near(volume_of(loft->occt()), before, 1e-9));
}

void four_rails_thicken_offset() {
  g::ShapePtr sheet;
  try {
    sheet = g::loft(loft_spec(false));
  } catch (const std::exception& error) {
    std::printf("the surface loft along four rails: %s\n", error.what());
  }
  CHECK(sheet != nullptr);
  if (sheet) {
    // The volume between a surface of area A and its offsets by t / 2 to
    // either side is t A but for a t^3 term (a few mm3 of some 17 000).
    const double area = area_of(sheet->occt());
    const g::ShapePtr symmetric = built("four rails, Thicken 1 mm symmetric",
                                        [&] { return g::thicken("F10", *sheet, 1.0, true); }, kOtherSeconds);
    std::printf("four rails, the sheet: area %.6f mm2\n", area);
    if (symmetric) {
      // (The symmetric wall comes out 0.9e-3 larger than half the sum of
      // the walls to one side each: hence the limit.)
      CHECK_NEAR_TOL(volume_of(symmetric->occt()), area, 2e-3);
    }
  }
  const g::ShapePtr loft = build_loft();
  if (!loft) {
    return;
  }
  std::vector<std::string> sides;
  for (int index = 0; index < loft->face_count(); ++index) {
    if (is_side(*loft, index)) {
      sides.push_back(loft->face_names(index).front());
    }
  }
  CHECK(!sides.empty());
  if (sides.empty()) {
    return;
  }
  // The loft grows by the side's area times 0.5 mm, some 2 % more for its
  // curvature.
  const double before = volume_of(loft->occt());
  double side_area = 0.0;
  for (int index = 0; index < loft->face_count(); ++index) {
    if (is_side(*loft, index)) {
      side_area += area_of(loft->face(index));
    }
  }
  const g::ShapePtr out = built("four rails, Offset Face of a side face 0.5 mm out (Tangent Chain)",
                                [&] { return g::offset_faces("F10", *loft, {sides.front()}, 0.5, true); },
                                kOtherSeconds);
  if (out) {
    const double share = (volume_of(out->occt()) - before) / (0.5 * side_area);
    std::printf("four rails, the side 0.5 mm out: %.4f of its area %.4f mm2 times 0.5 mm\n", share, side_area);
    CHECK(share > 0.97 && share < 1.07);
  }
  // A known failure: the geometry kernel's offset leaves gaps between the
  // body's faces, so the side cannot be moved in (no ticket of its own).
  const char* const inwards = "four rails, Offset Face of the side 0.5 mm in";
  std::string refusal;
  const g::ShapePtr in =
      timed(inwards, [&] { return g::offset_faces("F10", *loft, sides, -0.5, false); }, kOtherSeconds, refusal);
  if (!in) {
    CHECK(in_words(refusal));
    std::printf("%s: known failure (the kernel's offset does not close up)\n", inwards);
    return;
  }
  const double share = (before - volume_of(in->occt())) / (0.5 * side_area);
  const bool right = BRepCheck_Analyzer(in->occt()).IsValid() && count(in->occt(), TopAbs_SOLID) == 1 &&
                     share > 0.93 && share < 1.03;
  std::fprintf(stderr, "%s: %s: %.4f of the side's area times 0.5 mm taken off\n", inwards,
               right ? "unexpected pass: check it as the one 0.5 mm out in the change that fixed it"
                     : "a wrong body instead of a refusal",
               share);
  CHECK(in == nullptr);
}

struct Part {
  const char* name;
  void (*run)();
};

const std::vector<Part> kParts{
    {"four_rails_loft", four_rails_loft},
    {"four_rails_shell_inside_sharp", four_rails_shell_inside_sharp},
    {"four_rails_thicken_offset", four_rails_thicken_offset},
};

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(loft_rails_smooth_shell) {
  const std::vector<std::string> args(argv + 1, argv + argc);
  bool known = args.empty();
  for (const test::Part& part : test::kParts) {
    known = known || (args.size() == 1 && args[0] == part.name);
  }
  if (!known) {
    std::fprintf(stderr, "usage: test_loft_rails_smooth_shell [PART]; the parts:");
    for (const test::Part& part : test::kParts) {
      std::fprintf(stderr, " %s", part.name);
    }
    std::fprintf(stderr, "\n");
    return 2;
  }
  for (const test::Part& part : test::kParts) {
    if (args.empty() || args[0] == part.name) {
      test::guarded(part.name, part.run);
    }
  }
  if (test::failures == 0) {
    std::puts("test_loft_rails_smooth_shell: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
