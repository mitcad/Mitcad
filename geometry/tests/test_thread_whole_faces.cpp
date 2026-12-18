// SPDX-License-Identifier: MIT
// A modelled thread's faces whole (ThreadSpec::whole_faces, mitcad#4833):
// the bodies stored in files keep each flank, root and crest of a thread as
// one face over all its turns, where MitCad's thread makes a face a turn.
// With whole_faces the thread joins its pieces (detail::join_surface_pieces
// over the faces named after the thread and the threaded face) and leaves
// the geometry as it was.
//
// Each case is threaded twice, a face a turn and whole: the whole body is
// valid, has fewer faces, the same volume and area (within 1e-7), the same
// centre of mass (within 1e-4 of its size, mitcad#5395), every
// name of the pieces still finds a face (references to a piece keep
// working), and no two of its thread's faces that meet lie on one surface
// (nothing is left to join). Cases: an M10x1.5 6g bolt 20 long at its
// major diameter (free ends: its grooves run out through both; the
// grooves' faces are then one face per flank and one root, the crest the
// rod's face), an M10x1.5 6H thread through a plate bored to its minor
// diameter (an internal one), and a rod with a rounded G 1 thread
// (mitcad#4160, the profile of some of the threads in the reported
// designs), also with its arcs joined (ThreadOptions::join_arcs,
// mitcad#4964; its centre of mass printed, each joined face against its
// pieces, not checked: mitcad#5395; with the probe of mitcad#5398, its
// `probe:` lines printed on every run, passed or failed). The plate's pieces joined as the
// thread joins them, checked before (join_surface_pieces' pieces_checked,
// mitcad#5395), give the faces of the join checked in full.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <set>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <Standard_Real.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>

#include "../analysis/src/face_integral.hpp"
#include "../src/face_join.hpp"
#include "../src/thread_options.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/thread.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

struct Diameters {
  double major;
  double minor;
  double pitch;
};

// M10x1.5 of class 6g and 6H, the middles of their tolerances.
constexpr Diameters k6g{9.85, 8.141, 8.928};
constexpr Diameters k6H{10.198, 8.526, 9.116};
// G 1 (Whitworth, 11 threads per inch).
constexpr Diameters kG1{33.069, 30.291, 31.68};

ThreadSpec spec_of(const std::string& face, double pitch, const Diameters& d) {
  ThreadSpec spec;
  spec.feature = "T";
  spec.faces = {face};
  spec.pitch = pitch;
  spec.major = d.major;
  spec.minor = d.minor;
  spec.pitch_diameter = d.pitch;
  return spec;
}

ShapePtr cylinder(const std::string& feature, double radius, double z0, double z1) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = gp_Pnt(0.0, 0.0, z0);
  spec.a = radius;
  spec.c = z1 - z0;
  return primitive(spec);
}

ShapePtr box(const std::string& feature, double side, double z0, double z1) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Box;
  spec.frame.origin = gp_Pnt(-side / 2.0, -side / 2.0, z0);
  spec.a = side;
  spec.b = side;
  spec.c = z1 - z0;
  return primitive(spec);
}

// The faces with a name of the thread `T` (its grooves' faces and the
// threaded face's pieces: `T:thread(<face>)`, `T:low_thread(<face>)#k`,
// `<face>#k`), by index.
std::vector<int> thread_faces(const Shape& body, const std::string& face) {
  std::vector<int> faces;
  for (int i = 0; i < body.face_count(); ++i) {
    bool named = false;
    for (const std::string& name : body.face_names(i)) {
      named = named || name.rfind("T:", 0) == 0 || name.rfind(face + "#", 0) == 0 || name == face;
    }
    if (named) {
      faces.push_back(i);
    }
  }
  return faces;
}

// The faces named after the thread's grooves only (`T:thread(<face>)`,
// numbered or not).
int groove_faces(const Shape& body, const std::string& face) {
  const std::string groove = "T:thread(" + face + ")";
  int count = 0;
  for (int i = 0; i < body.face_count(); ++i) {
    bool named = false;
    for (const std::string& name : body.face_names(i)) {
      named = named || name == groove || name.rfind(groove + "#", 0) == 0;
    }
    count += named ? 1 : 0;
  }
  return count;
}

// How far the whole body's centre of mass may lie from the body's of a
// face a turn, relative to the cube root of its volume (mitcad#5395): ten
// times tighter than the .f3d import's match of a result with the file's
// history (Sig::matches, 1e-3). With a rounded thread's arcs joined the
// import measured the bodies' centres 0.13 to 0.16 mm apart (6.7e-3) at the
// same volume and area, and both of a design's rounded threads fell back.
constexpr double kCentre = 1.0e-4;

// The probe of mitcad#5398 (printed, not checked): where a joined face and
// its pieces differ, if they do. Each line starts `probe:`.
// - volume: the volume integral about the origin (its mass and first
//   moments) by MitCad's measure (analysis::detail::integrate_face, face by
//   face) and by OCCT's adaptive rule, of the pieces and of the whole face,
//   and the integration's pieces across and along (IntegralCost);
// - surface: the whole face's surface, its natural bounds and the face's
//   (BRepTools::UVBounds), and how far the pieces' surfaces lie from it at
//   the same parameters (5 x 5 points of each piece's bounds);
// - domain: the face's domain on its surface, from its outline (Green's
//   theorem in the parameter plane: its area and centre), of the pieces
//   together and of the whole face;
// - edges: the whole face's outline, each curve on the face against the
//   edge's curve in space (the farthest of 65 points), its ends on the face.
struct Moments {
  double m = 0.0;
  double x = 0.0;
  double y = 0.0;
  double z = 0.0;
  void add(const GProp_GProps& p) {
    const gp_Pnt c = p.CentreOfMass();
    m += p.Mass();
    x += p.Mass() * c.X();
    y += p.Mass() * c.Y();
    z += p.Mass() * c.Z();
  }
};

void print_moments(const char* label, const Moments& a) {
  std::printf("probe:   %s: mass %.9g, moments (%.6f, %.6f, %.6f)\n", label, a.m, a.x, a.y, a.z);
}

// The domain integrals of a face (taken forward) in its parameter plane:
// the area, and the integrals of u and v over it.
void add_domain(const TopoDS_Face& face, double& area, double& su, double& sv) {
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  for (TopExp_Explorer e(forward, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    double f = 0.0, l = 0.0;
    const occ::handle<Geom2d_Curve> c = BRep_Tool::CurveOnSurface(edge, forward, f, l);
    if (c.IsNull()) {
      std::printf("probe:   an edge without a curve on its face\n");
      continue;
    }
    const double sign = edge.Orientation() == TopAbs_REVERSED ? -1.0 : 1.0;
    constexpr int kSteps = 4000;
    for (int k = 0; k <= kSteps; ++k) {
      const double weight = (k == 0 || k == kSteps) ? 1.0 : (k % 2 == 1 ? 4.0 : 2.0);
      gp_Pnt2d p;
      gp_Vec2d d;
      c->D1(f + (l - f) * k / kSteps, p, d);
      const double dv = sign * weight * d.Y() * (l - f) / kSteps / 3.0;
      area += p.X() * dv;
      su += 0.5 * p.X() * p.X() * dv;
      sv += p.X() * p.Y() * dv;
    }
  }
}

void probe_face(const TopoDS_Shape& pieces, const TopoDS_Face& whole) {
  using mitcad::analysis::detail::Integral;
  using mitcad::analysis::detail::IntegralCost;
  using mitcad::analysis::detail::integrate_face;
  const auto own = [](const TopoDS_Shape& faces, IntegralCost& cost) {
    Moments sums;
    for (TopExp_Explorer f(faces, TopAbs_FACE); f.More(); f.Next()) {
      IntegralCost one;
      if (const auto p = integrate_face(TopoDS::Face(f.Current()), gp::Origin(), Integral::Volume, &one)) {
        sums.add(*p);
      }
      cost.across_pieces += one.across_pieces;
      cost.along_pieces += one.along_pieces;
      cost.curves += one.curves;
      cost.boundary_points += one.boundary_points;
    }
    return sums;
  };
  const auto adaptive = [](const TopoDS_Shape& faces) {
    Moments sums;
    for (TopExp_Explorer f(faces, TopAbs_FACE); f.More(); f.Next()) {
      GProp_GProps p;
      BRepGProp::VolumeProperties(f.Current(), p, 1.0e-9);
      sums.add(p);
    }
    return sums;
  };
  IntegralCost cost_pieces, cost_whole;
  const Moments own_pieces = own(pieces, cost_pieces);
  const Moments own_whole = own(whole, cost_whole);
  std::printf("probe: volume integral about the origin\n");
  print_moments("MitCad, the pieces", own_pieces);
  print_moments("MitCad, the whole", own_whole);
  print_moments("adaptive, the pieces", adaptive(pieces));
  print_moments("adaptive, the whole", adaptive(whole));
  std::printf("probe:   MitCad's pieces across x along, curves, boundary points: pieces %zu x %zu, %zu, %zu; "
              "whole %zu x %zu, %zu, %zu\n",
              cost_pieces.across_pieces, cost_pieces.along_pieces, cost_pieces.curves, cost_pieces.boundary_points,
              cost_whole.across_pieces, cost_whole.along_pieces, cost_whole.curves, cost_whole.boundary_points);
  // The surface.
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(whole, location);
  double su0 = 0, su1 = 0, sv0 = 0, sv1 = 0, fu0 = 0, fu1 = 0, fv0 = 0, fv1 = 0;
  surface->Bounds(su0, su1, sv0, sv1);
  BRepTools::UVBounds(whole, fu0, fu1, fv0, fv1);
  const auto spline = occ::down_cast<Geom_BSplineSurface>(surface);
  std::printf("probe: surface %s", surface->DynamicType()->Name());
  if (!spline.IsNull()) {
    bool u_rational = false, v_rational = false;
    for (int i = 1; i <= spline->NbUPoles(); ++i) {
      for (int j = 1; j <= spline->NbVPoles(); ++j) {
        const double wt = spline->Weight(i, j);
        u_rational = u_rational || (i > 1 && std::abs(wt - spline->Weight(i - 1, j)) > 1.0e-12 * wt);
        v_rational = v_rational || (j > 1 && std::abs(wt - spline->Weight(i, j - 1)) > 1.0e-12 * wt);
      }
    }
    std::printf(" degrees %d/%d, knots %d/%d, poles %d/%d, weights varying along u %d, along v %d, periodic %d/%d",
                spline->UDegree(), spline->VDegree(), spline->NbUKnots(), spline->NbVKnots(), spline->NbUPoles(),
                spline->NbVPoles(), u_rational ? 1 : 0, v_rational ? 1 : 0, spline->IsUPeriodic() ? 1 : 0,
                spline->IsVPeriodic() ? 1 : 0);
  }
  std::printf("; bounds u %.9g..%.9g v %.9g..%.9g, the face's u %.9g..%.9g v %.9g..%.9g\n", su0, su1, sv0, sv1, fu0,
              fu1, fv0, fv1);
  double apart = 0.0;
  double pu0 = RealLast(), pu1 = -RealLast(), pv0 = RealLast(), pv1 = -RealLast();
  int other_location = 0;
  for (TopExp_Explorer f(pieces, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& piece = TopoDS::Face(f.Current());
    TopLoc_Location own_location;
    const occ::handle<Geom_Surface> piece_surface = BRep_Tool::Surface(piece, own_location);
    other_location += own_location.IsEqual(location) ? 0 : 1;
    double a0 = 0, a1 = 0, b0 = 0, b1 = 0;
    BRepTools::UVBounds(piece, a0, a1, b0, b1);
    pu0 = std::min(pu0, a0);
    pu1 = std::max(pu1, a1);
    pv0 = std::min(pv0, b0);
    pv1 = std::max(pv1, b1);
    for (int i = 0; i <= 4; ++i) {
      for (int j = 0; j <= 4; ++j) {
        const double u = a0 + (a1 - a0) * i / 4.0;
        const double v = b0 + (b1 - b0) * j / 4.0;
        apart = std::max(apart, piece_surface->Value(u, v).Distance(surface->Value(u, v)));
      }
    }
  }
  std::printf("probe:   the pieces' surfaces at most %.3g mm from it at the same parameters (%d in another place); "
              "their faces' u %.9g..%.9g v %.9g..%.9g\n",
              apart, other_location, pu0, pu1, pv0, pv1);
  // The domain.
  double area_p = 0.0, su_p = 0.0, sv_p = 0.0, area_w = 0.0, su_w = 0.0, sv_w = 0.0;
  for (TopExp_Explorer f(pieces, TopAbs_FACE); f.More(); f.Next()) {
    add_domain(TopoDS::Face(f.Current()), area_p, su_p, sv_p);
  }
  add_domain(whole, area_w, su_w, sv_w);
  std::printf("probe: domain: the pieces' area %.9g, centre (%.9g, %.9g); the whole's area %.9g, centre (%.9g, %.9g)\n",
              area_p, su_p / area_p, sv_p / area_p, area_w, su_w / area_w, sv_w / area_w);
  // The outline.
  const TopoDS_Face forward = TopoDS::Face(whole.Oriented(TopAbs_FORWARD));
  int wires = 0;
  for (TopExp_Explorer wi(forward, TopAbs_WIRE); wi.More(); wi.Next()) {
    ++wires;
  }
  int edges = 0;
  for (TopExp_Explorer e(forward, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    ++edges;
    double f = 0.0, l = 0.0, cf = 0.0, cl = 0.0;
    const occ::handle<Geom2d_Curve> c = BRep_Tool::CurveOnSurface(edge, forward, f, l);
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, cf, cl);
    if (c.IsNull() || curve.IsNull()) {
      std::printf("probe:   edge %d: no curve%s\n", edges, c.IsNull() ? " on the face" : " in space");
      continue;
    }
    double off = 0.0;
    for (int k = 0; k <= 64; ++k) {
      const double t = f + (l - f) * k / 64.0;
      const gp_Pnt2d uv = c->Value(t);
      off = std::max(off, surface->Value(uv.X(), uv.Y()).Transformed(location.Transformation()).Distance(
                              curve->Value(t)));
    }
    const gp_Pnt2d a = c->Value(f);
    const gp_Pnt2d b = c->Value(l);
    // (The first four, and any whose curves lie apart.)
    if (edges <= 4 || off > 1.0e-6) {
      std::printf("probe:   edge %d %s, %s on the face, range %.9g..%.9g (in space %.9g..%.9g), tolerance %.3g, "
                  "curves %.3g mm apart, on the face from (%.9g, %.9g) to (%.9g, %.9g)\n",
                  edges, edge.Orientation() == TopAbs_REVERSED ? "reversed" : "forward", c->DynamicType()->Name(), f,
                  l, cf, cl, BRep_Tool::Tolerance(edge), off, a.X(), a.Y(), b.X(), b.Y());
    }
  }
  std::printf("probe:   %d loops, %d edges\n", wires, edges);
}

// The faces of `whole` named after the thread (`T:...`), each against the
// pieces of `pieces` whose names it holds: their areas and the centres of
// their areas as MitCad measures them (mass_properties of the faces alone),
// and the whole face's by OCCT's adaptive rule as well, so that a face
// measured otherwise than its pieces shows whether its geometry or its
// measure differs (mitcad#5395, for the arcs joined: printed, not checked).
void print_faces_against_pieces(const char* what, const Shape& pieces, const Shape& whole) {
  for (int w = 0; w < whole.face_count(); ++w) {
    const NameList& names = whole.face_names(w);
    if (names.empty() || names.front().rfind("T:", 0) != 0) {
      continue;
    }
    const std::set<std::string> held(names.begin(), names.end());
    BRep_Builder builder;
    TopoDS_Compound own;
    builder.MakeCompound(own);
    int count = 0;
    for (int i = 0; i < pieces.face_count(); ++i) {
      bool in = false;
      for (const std::string& name : pieces.face_names(i)) {
        in = in || held.count(name) != 0;
      }
      if (in) {
        builder.Add(own, pieces.face(i));
        ++count;
      }
    }
    if (count < 2) {
      continue;
    }
    const MassProperties p = mass_properties(Shape(own));
    const MassProperties q = mass_properties(Shape(whole.face(w)));
    GProp_GProps adaptive;
    BRepGProp::SurfaceProperties(whole.face(w), adaptive, 1.0e-9);
    const gp_Pnt c = adaptive.CentreOfMass();
    std::printf("%s: %s, %d pieces: area %.9g at (%.6f, %.6f, %.6f); whole: area %.9g at (%.6f, %.6f, %.6f), "
                "centre %.3g mm off; OCCT's adaptive rule on the whole: area %.9g at (%.6f, %.6f, %.6f)\n",
                what, names.front().c_str(), count, p.area, p.center.X(), p.center.Y(), p.center.Z(), q.area,
                q.center.X(), q.center.Y(), q.center.Z(), p.center.Distance(q.center), adaptive.Mass(), c.X(),
                c.Y(), c.Z());
    probe_face(own, TopoDS::Face(whole.face(w)));
  }
}

// The body threaded a face a turn and whole; the checks above, and the
// centres of mass within kCentre where `centre` (the arcs joined: printed
// with each face against its pieces instead). Returns the whole body's
// groove faces (-1 where it did not build).
int check_whole(const char* what, const Shape& body, ThreadSpec spec, bool centre = true) {
  const std::string& face = spec.faces.front();
  const ShapePtr pieces = modeled_thread(body, spec);
  spec.whole_faces = true;
  const ShapePtr whole = modeled_thread(body, spec);
  CHECK(pieces != nullptr && whole != nullptr);
  if (pieces == nullptr || whole == nullptr) {
    return -1;
  }
  CHECK(BRepCheck_Analyzer(whole->occt()).IsValid());
  CHECK(whole->face_count() < pieces->face_count());
  const MassProperties a = mass_properties(*pieces);
  const MassProperties b = mass_properties(*whole);
  CHECK(std::abs(a.volume - b.volume) <= 1.0e-7 * a.volume);
  CHECK(std::abs(a.area - b.area) <= 1.0e-7 * a.area);
  const double off = a.center.Distance(b.center);
  const double size = std::cbrt(std::abs(a.volume));
  std::printf("%s: centres of mass %.3g mm apart (%.3g of the size)\n", what, off, off / size);
  if (centre) {
    CHECK(off <= kCentre * size);
  } else {
    GProp_GProps pa, pb;
    BRepGProp::VolumeProperties(pieces->occt(), pa, 1.0e-7);
    BRepGProp::VolumeProperties(whole->occt(), pb, 1.0e-7);
    const gp_Pnt ca = pa.CentreOfMass();
    const gp_Pnt cb = pb.CentreOfMass();
    std::printf("probe: %s: MitCad's centres (%.6f, %.6f, %.6f) and (%.6f, %.6f, %.6f); OCCT's adaptive rule: "
                "volumes %.9g and %.9g, centres (%.6f, %.6f, %.6f) and (%.6f, %.6f, %.6f), %.3g mm apart\n",
                what, a.center.X(), a.center.Y(), a.center.Z(), b.center.X(), b.center.Y(), b.center.Z(), pa.Mass(),
                pb.Mass(), ca.X(), ca.Y(), ca.Z(), cb.X(), cb.Y(), cb.Z(), ca.Distance(cb));
    print_faces_against_pieces(what, *pieces, *whole);
  }
  // Every piece's name finds a face of the whole body.
  int lost = 0;
  for (int i = 0; i < pieces->face_count(); ++i) {
    for (const std::string& name : pieces->face_names(i)) {
      lost += whole->matching_faces(name).empty() ? 1 : 0;
    }
  }
  CHECK(lost == 0);
  // Nothing left to join.
  const std::vector<int> faces = thread_faces(*whole, face);
  const ShapePtr again = detail::join_surface_pieces(*whole, faces);
  CHECK(again != nullptr && again->face_count() == whole->face_count());
  const int grooves = groove_faces(*whole, face);
  std::printf("%s: %d faces a turn, %d whole (%d of the grooves), volume %.9g, area %.9g\n", what,
              pieces->face_count(), whole->face_count(), grooves, b.volume, b.area);
  return grooves;
}

void test_bolt_whole() {
  // (The rod at the major diameter: its face is the crest.)
  const ShapePtr rod = cylinder("F1", k6g.major / 2.0, 0.0, 20.0);
  const int grooves = check_whole("M10x1.5 6g bolt", *rod, spec_of("F1:side0", 1.5, k6g));
  // Two flanks and a root, each one face from end to end.
  CHECK(grooves == 3);
}

void test_tapped_plate_whole() {
  const BooleanResult bored =
      boolean(BooleanOp::Cut, {box("F1", 30.0, 0.0, 12.0).get()}, *cylinder("F2", k6H.minor / 2.0, -1.0, 13.0));
  CHECK(bored.pieces.size() == 1);
  if (bored.pieces.size() != 1) {
    return;
  }
  const int grooves = check_whole("M10x1.5 6H through a plate", *bored.pieces.front().shape,
                                  spec_of("F2:side0", 1.5, k6H));
  CHECK(grooves == 3);
}

void test_rounded_whole() {
  const double pitch = 25.4 / 11.0;
  ThreadSpec spec = spec_of("F1:side0", pitch, kG1);
  spec.flank_angle = 27.5 * kPi / 180.0;
  spec.rounding = 0.137329 * pitch;
  const ShapePtr rod = cylinder("F1", kG1.major / 2.0, 0.0, 13.0);
  const int grooves = check_whole("G 1 rounded", *rod, spec);
  // The two flanks each one face; the crests' and the roots' arcs, on
  // rational B-spline surfaces, a face a turn as before (same_surface
  // leaves rational pieces apart: joined with their edges they took a
  // rounded thread on a face sized by offsets past the time the .f3d
  // import gives it, mitcad#4833): 2 flanks and 28 arcs' pieces.
  CHECK(grooves == 30);
}

// The rounded G 1 thread with its arcs joined too (ThreadOptions::join_arcs,
// MITCAD_THREAD_JOIN_ARCS=1, mitcad#4964: the comparison that finds what the
// arcs' join costs): the same checks (valid, the same volume and area as a
// face a turn, every piece's name found, nothing left to join), and the
// crests' and roots' arcs whole as well: far fewer groove faces than the 30
// above.
void test_rounded_arcs_joined() {
  const double pitch = 25.4 / 11.0;
  ThreadSpec spec = spec_of("F1:side0", pitch, kG1);
  spec.flank_angle = 27.5 * kPi / 180.0;
  spec.rounding = 0.137329 * pitch;
  const ShapePtr rod = cylinder("F1", kG1.major / 2.0, 0.0, 13.0);
  detail::ThreadOptions options = detail::thread_options();
  options.join_arcs = true;
  const detail::ThreadOptionsScope scope(options);
  // (Its centre of mass printed, each joined face against its pieces, with
  // the probe's lines, on every run: the import measured it apart from a
  // face a turn's, mitcad#5395; the cause is mitcad#5398's.)
  const int grooves = check_whole("G 1 rounded, arcs joined", *rod, spec, false);
  CHECK(grooves > 0 && grooves <= 8);
}

// The join as the thread makes it, its pieces checked first
// (join_surface_pieces' `pieces_checked`, mitcad#5395: the faces it joins
// checked without crossing their outlines with each other again), against
// the join checked in full: an internal thread's pieces through a plate
// bored to its minor diameter (the crest the bore's wall over every turn,
// as a tapped hole's), the same faces, and the body valid under OCCT's
// whole check.
void test_join_pieces_checked() {
  const BooleanResult bored =
      boolean(BooleanOp::Cut, {box("F1", 30.0, 0.0, 12.0).get()}, *cylinder("F2", k6H.minor / 2.0, -1.0, 13.0));
  CHECK(bored.pieces.size() == 1);
  if (bored.pieces.size() != 1) {
    return;
  }
  const ShapePtr pieces = modeled_thread(*bored.pieces.front().shape, spec_of("F2:side0", 1.5, k6H));
  CHECK(pieces != nullptr);
  if (pieces == nullptr) {
    return;
  }
  CHECK(BRepCheck_Analyzer(pieces->occt()).IsValid());
  const std::vector<int> faces = thread_faces(*pieces, "F2:side0");
  const ShapePtr full = detail::join_surface_pieces(*pieces, faces);
  const ShapePtr checked = detail::join_surface_pieces(*pieces, faces, false, true);
  CHECK(full != nullptr && checked != nullptr);
  if (full == nullptr || checked == nullptr) {
    return;
  }
  CHECK(checked->face_count() < pieces->face_count());
  CHECK(checked->face_count() == full->face_count());
  CHECK(BRepCheck_Analyzer(checked->occt()).IsValid());
  const MassProperties a = mass_properties(*full);
  const MassProperties b = mass_properties(*checked);
  CHECK(std::abs(a.volume - b.volume) <= 1.0e-9 * a.volume);
  std::printf("join with the pieces checked: %d faces a turn, %d joined\n", pieces->face_count(),
              checked->face_count());
}

// ThreadOptions::whole off (MITCAD_THREAD_WHOLE=0, mitcad#4987; tested
// here for mitcad#4964): a thread asked for whole faces keeps a face a
// turn, as one not asked.
void test_whole_faces_off() {
  const ShapePtr rod = cylinder("F1", k6g.major / 2.0, 0.0, 20.0);
  ThreadSpec spec = spec_of("F1:side0", 1.5, k6g);
  const ShapePtr pieces = modeled_thread(*rod, spec);
  detail::ThreadOptions options = detail::thread_options();
  options.whole = false;
  const detail::ThreadOptionsScope scope(options);
  spec.whole_faces = true;
  const ShapePtr kept = modeled_thread(*rod, spec);
  CHECK(pieces != nullptr && kept != nullptr);
  if (pieces != nullptr && kept != nullptr) {
    CHECK(kept->face_count() == pieces->face_count());
    CHECK(groove_faces(*kept, "F1:side0") == groove_faces(*pieces, "F1:side0"));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(thread_whole_faces) {
  test::guarded("test_bolt_whole", test::test_bolt_whole);
  test::guarded("test_tapped_plate_whole", test::test_tapped_plate_whole);
  test::guarded("test_rounded_whole", test::test_rounded_whole);
  test::guarded("test_rounded_arcs_joined", test::test_rounded_arcs_joined);
  test::guarded("test_whole_faces_off", test::test_whole_faces_off);
  test::guarded("test_join_pieces_checked", test::test_join_pieces_checked);
  if (test::failures == 0) {
    std::puts("test_thread_whole_faces: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
