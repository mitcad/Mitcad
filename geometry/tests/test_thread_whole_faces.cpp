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
// mitcad#4964; its centre of mass checked as the others' since mitcad#5398,
// after the probe's `probe:` lines, each joined face against its pieces,
// printed on every run, passed or failed). The plate's pieces joined as the
// thread joins them, checked before (join_surface_pieces' pieces_checked,
// mitcad#5395), give the faces of the join checked in full. Blind holes cut
// beside the plate's whole thread into the face it starts from are valid
// under OCCT's whole check, the check where they changed counting the faces
// it checked only as neighbours (mitcad#5491).

#include <algorithm>
#include <cmath>
#include <cstddef>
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
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>
#include <gp_XYZ.hxx>

#include "../analysis/src/face_integral.hpp"
#include "../src/face_join.hpp"
#include "../src/thread_options.hpp"
#include "../src/util.hpp"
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
// same volume and area, and both of a design's rounded threads fell back;
// the arcs joined are checked with it too (mitcad#5398).
constexpr double kCentre = 1.0e-4;

// The probe of mitcad#5398 (printed; the body's centre checked after it):
// where a joined face and its pieces differ, if they do. Each line starts
// `probe:`.
// - volume: the volume integral about the origin (its mass and first
//   moments) by MitCad's measure (analysis::detail::integrate_face, face by
//   face) and by OCCT's adaptive rule, of the pieces and of the whole face,
//   MitCad's also with the direction across forced to u and to v (its
//   integration across or along at fault, if one direction alone differs),
//   and the integration's pieces across and along, the faces integrated
//   across u and the boundary points clamped to the face's bounds
//   (IntegralCost);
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
  using mitcad::analysis::detail::Across;
  using mitcad::analysis::detail::Integral;
  using mitcad::analysis::detail::IntegralCost;
  using mitcad::analysis::detail::integrate_face;
  // (`across_u` counts the faces integrated across u, `clamped` adds up.)
  const auto own = [](const TopoDS_Shape& faces, IntegralCost& cost, Across across = Across::Auto) {
    Moments sums;
    for (TopExp_Explorer f(faces, TopAbs_FACE); f.More(); f.Next()) {
      IntegralCost one;
      if (const auto p = integrate_face(TopoDS::Face(f.Current()), gp::Origin(), Integral::Volume, &one, across)) {
        sums.add(*p);
      }
      cost.across_pieces += one.across_pieces;
      cost.along_pieces += one.along_pieces;
      cost.curves += one.curves;
      cost.boundary_points += one.boundary_points;
      cost.evaluations += one.across_u ? 1 : 0;
      cost.clamped += one.clamped;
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
  // The same measure with the direction across forced (mitcad#5398): where
  // only one direction differs from the adaptive rule, that direction's
  // integration is at fault.
  IntegralCost ignored;
  print_moments("MitCad across u, the pieces", own(pieces, ignored, Across::U));
  print_moments("MitCad across u, the whole", own(whole, ignored, Across::U));
  print_moments("MitCad across v, the pieces", own(pieces, ignored, Across::V));
  print_moments("MitCad across v, the whole", own(whole, ignored, Across::V));
  std::printf("probe:   MitCad's pieces across x along, curves, boundary points, faces across u, points clamped: "
              "pieces %zu x %zu, %zu, %zu, %zu, %zu; whole %zu x %zu, %zu, %zu, %zu, %zu\n",
              cost_pieces.across_pieces, cost_pieces.along_pieces, cost_pieces.curves, cost_pieces.boundary_points,
              cost_pieces.evaluations, cost_pieces.clamped, cost_whole.across_pieces, cost_whole.along_pieces,
              cost_whole.curves, cost_whole.boundary_points, cost_whole.evaluations, cost_whole.clamped);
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
// measure differs (mitcad#5395, for the arcs joined: printed, each face not
// checked; the body's centre is, mitcad#5398).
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

// The point the analysis library takes a body's integrals about: the mean
// of its vertices (reference_point, analysis/src/common.cpp).
gp_Pnt vertex_mean(const TopoDS_Shape& shape) {
  gp_XYZ sum(0.0, 0.0, 0.0);
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_VERTEX); it.More(); it.Next()) {
    sum += BRep_Tool::Pnt(TopoDS::Vertex(it.Current())).XYZ();
    ++count;
  }
  return gp_Pnt(count > 0 ? sum / count : sum);
}

// MitCad's volume integrals of the faces of `faces` about `at`, as mass and
// first moments about the origin (each face's centre times its mass): a
// closed body's totals are the same about any point.
Moments volume_moments(const TopoDS_Shape& faces, const gp_Pnt& at) {
  using mitcad::analysis::detail::Integral;
  using mitcad::analysis::detail::integrate_face;
  Moments sums;
  for (TopExp_Explorer f(faces, TopAbs_FACE); f.More(); f.Next()) {
    if (const auto p = integrate_face(TopoDS::Face(f.Current()), at, Integral::Volume)) {
      sums.add(*p);
    }
  }
  return sums;
}

// Each edge of a face: its curve on the face (stored, or made anew from the
// curve in space as OCCT does on a plane), the farthest of 65 points of it
// from the curve in space, its range and its ends on the face.
void print_edges(const char* label, const TopoDS_Face& face) {
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(forward, location);
  int edges = 0;
  for (TopExp_Explorer e(forward, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    ++edges;
    double f = 0.0, l = 0.0, cf = 0.0, cl = 0.0;
    bool stored = false;
    const occ::handle<Geom2d_Curve> c = BRep_Tool::CurveOnSurface(edge, forward, f, l, &stored);
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, cf, cl);
    if (c.IsNull() || curve.IsNull() || surface.IsNull()) {
      std::printf("probe:     %s edge %d: no curve%s\n", label, edges, c.IsNull() ? " on the face" : " in space");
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
    std::printf("probe:     %s edge %d %s, %s on the face (%s), range %.9g..%.9g (in space %.9g..%.9g), tolerance "
                "%.3g, curves %.3g mm apart, on the face from (%.9g, %.9g) to (%.9g, %.9g)\n",
                label, edges, edge.Orientation() == TopAbs_REVERSED ? "reversed" : "forward",
                c->DynamicType()->Name(), stored ? "stored" : "made anew", f, l, cf, cl, BRep_Tool::Tolerance(edge),
                off, a.X(), a.Y(), b.X(), b.Y());
  }
}

// Every face of `whole` (the end faces too, mitcad#5398's second probe)
// against the pieces holding its names: MitCad's volume integrals about the
// origin and about the whole body's vertex mean, and the bodies' totals
// about the origin and about each body's vertex mean. A face that differs
// has its edges and its pieces' printed. Where the totals differ only about
// the vertex means, the faces do not close (an edge's curves on its two
// faces bound different regions); where one face differs, its region does.
void print_all_faces(const char* what, const Shape& pieces, const Shape& whole) {
  const gp_Pnt at_pieces = vertex_mean(pieces.occt());
  const gp_Pnt at_whole = vertex_mean(whole.occt());
  std::printf("probe: %s, every face: vertex means (%.9g, %.9g, %.9g) of the pieces' body, (%.9g, %.9g, %.9g) of "
              "the whole\n",
              what, at_pieces.X(), at_pieces.Y(), at_pieces.Z(), at_whole.X(), at_whole.Y(), at_whole.Z());
  const struct {
    const char* label;
    gp_Pnt at;
  } points[] = {{"the origin", gp::Origin()},
                {"the pieces' vertex mean", at_pieces},
                {"the whole's vertex mean", at_whole}};
  for (const auto& point : points) {
    const Moments p = volume_moments(pieces.occt(), point.at);
    const Moments w = volume_moments(whole.occt(), point.at);
    std::printf("probe:   totals about %s: pieces mass %.9g, moments (%.6f, %.6f, %.6f); whole mass %.9g, moments "
                "(%.6f, %.6f, %.6f)\n",
                point.label, p.m, p.x, p.y, p.z, w.m, w.x, w.y, w.z);
  }
  for (int w = 0; w < whole.face_count(); ++w) {
    const NameList& names = whole.face_names(w);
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
    const TopoDS_Face face = TopoDS::Face(whole.face(w));
    TopLoc_Location location;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
    double worst = 0.0;
    std::printf("probe:   face %d %s (%s, %s), %d pieces:", w, names.empty() ? "(no name)" : names.front().c_str(),
                surface.IsNull() ? "no surface" : surface->DynamicType()->Name(),
                face.Orientation() == TopAbs_REVERSED ? "reversed" : "forward", count);
    for (const gp_Pnt& at : {gp::Origin(), at_whole}) {
      const Moments a = volume_moments(own, at);
      const Moments b = volume_moments(face, at);
      worst = std::max({worst, std::abs(a.m - b.m), std::abs(a.x - b.x), std::abs(a.y - b.y), std::abs(a.z - b.z)});
      std::printf(" %s mass %.9g against %.9g, moments differ by (%.6f, %.6f, %.6f);",
                  at.IsEqual(gp::Origin(), 0.0) ? "about the origin" : "about the whole's vertex mean", a.m, b.m,
                  b.x - a.x, b.y - a.y, b.z - a.z);
    }
    std::printf("\n");
    if (worst > 1.0e-2) {
      print_edges("whole", face);
      int k = 0;
      for (TopExp_Explorer f(own, TopAbs_FACE); f.More() && k < 8; f.Next(), ++k) {
        const std::string label = "piece " + std::to_string(k + 1);
        print_edges(label.c_str(), TopoDS::Face(f.Current()));
      }
    }
  }
}

// The body threaded a face a turn and whole; the checks above, and the
// centres of mass within kCentre. With `probe` (the arcs joined) each face
// is printed against its pieces first (mitcad#5398), and the centres are
// checked after those lines, so that a failure's last lines are the probe's.
// Returns the whole body's groove faces (-1 where it did not build).
int check_whole(const char* what, const Shape& body, ThreadSpec spec, bool probe = false) {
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
  if (probe) {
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
    print_all_faces(what, *pieces, *whole);
    // (The probe's lines before the check's, as the output is piped.)
    std::fflush(stdout);
  }
  if (off > kCentre * size) {
    std::fprintf(stderr, "%s: the whole body's centre of mass lies %.3g mm from the pieces' (%.3g of the size)\n", what,
                 off, off / size);
  }
  CHECK(off <= kCentre * size);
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
  // (Its arcs a face a turn, as MITCAD_THREAD_JOIN_ARCS=0 leaves them,
  // whatever the environment says; joined, the default since mitcad#5517,
  // the next test's case.)
  detail::ThreadOptions options = detail::thread_options();
  options.join_arcs = false;
  const detail::ThreadOptionsScope scope(options);
  const int grooves = check_whole("G 1 rounded", *rod, spec);
  // The two flanks each one face; the crests' and the roots' arcs, on
  // rational B-spline surfaces, a face a turn (same_surface leaves rational
  // pieces apart without `rational`): 2 flanks and 28 arcs' pieces.
  CHECK(grooves == 30);
}

// The rounded G 1 thread with its arcs joined too (ThreadOptions::join_arcs,
// mitcad#4964, the default since mitcad#5517): the same checks (valid, the
// same volume and area as a face a turn, the same centre of mass within
// kCentre, every piece's name found, nothing left to join), and the crests'
// and roots' arcs whole as well: 2 flanks, 4 arcs and the crest's cylinder,
// against the 30 groove faces above. Its centre lay 0.0115 mm (5.3e-4 of
// the size) off a face a turn's while the measure left out the helix's
// knots: the arcs, joined over all their turns, were integrated along the
// helix in one piece, wrong about any point off the axis (mitcad#5398).
void test_rounded_arcs_joined() {
  const double pitch = 25.4 / 11.0;
  ThreadSpec spec = spec_of("F1:side0", pitch, kG1);
  spec.flank_angle = 27.5 * kPi / 180.0;
  spec.rounding = 0.137329 * pitch;
  const ShapePtr rod = cylinder("F1", kG1.major / 2.0, 0.0, 13.0);
  detail::ThreadOptions options = detail::thread_options();
  options.join_arcs = true;
  const detail::ThreadOptionsScope scope(options);
  // (Each joined face against its pieces, the probe's lines, on every run,
  // before its centre of mass is checked, mitcad#5395 and mitcad#5398.)
  const int grooves = check_whole("G 1 rounded, arcs joined", *rod, spec, true);
  CHECK(grooves == 7);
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

// A blind hole's tool beside the plate's bore: a cylinder of `radius` on
// the axis through (x, 0), from z0 to z1.
ShapePtr cylinder_at(const std::string& feature, double x, double radius, double z0, double z1) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = gp_Pnt(x, 0.0, z0);
  spec.a = radius;
  spec.c = z1 - z0;
  return primitive(spec);
}

// (mitcad#5491) Cuts into the face a tapped hole's thread whole over all its
// turns starts from (a second tapped hole on the same face, a pattern's
// copies of it): the boolean checks where its result changed, and the
// thread's faces there, kept as they were, meet the changed top at a
// vertex. They are checked as the checker checks them but for whether
// their outlines cross (the crest's two long helices, intersected with each
// other again, took a second at every such cut). The results are valid
// under OCCT's whole check, and the check counts faces it checked only as
// such neighbours. A tool the checker found valid gives its faces the
// result keeps as they were (a blind hole's bottom, turned over in the
// cut): more faces among the neighbours.
void test_cut_beside_whole_thread() {
  const BooleanResult bored =
      boolean(BooleanOp::Cut, {box("F1", 30.0, 0.0, 12.0).get()}, *cylinder("F2", k6H.minor / 2.0, -1.0, 13.0));
  CHECK(bored.pieces.size() == 1);
  if (bored.pieces.size() != 1) {
    return;
  }
  ThreadSpec spec = spec_of("F2:side0", 1.5, k6H);
  spec.whole_faces = true;
  const ShapePtr threaded = modeled_thread(*bored.pieces.front().shape, spec);
  CHECK(threaded != nullptr);
  if (threaded == nullptr) {
    return;
  }
  CHECK(threaded->checked_valid().value_or(false));
  CHECK(groove_faces(*threaded, "F2:side0") == 3);

  // A blind hole beside the bore, its tool not checked.
  const ShapePtr plain_tool = cylinder_at("F3", 9.0, 2.0, 6.0, 13.0);
  const detail::ChecksWhereChanged before = detail::checks_where_changed();
  const BooleanResult plain = boolean(BooleanOp::Cut, {threaded.get()}, *plain_tool);
  const detail::ChecksWhereChanged after = detail::checks_where_changed();
  CHECK(plain.pieces.size() == 1);
  if (plain.pieces.size() != 1) {
    return;
  }
  CHECK(BRepCheck_Analyzer(plain.pieces.front().shape->occt()).IsValid());
  CHECK(plain.pieces.front().shape->face_count() == threaded->face_count() + 2);
  CHECK(after.checks > before.checks);
  const std::size_t near_plain = after.nearby - before.nearby;
  const std::size_t faces_plain = after.faces - before.faces;
  CHECK(near_plain > 0);
  CHECK(static_cast<int>(faces_plain) < plain.pieces.front().shape->face_count());

  // The same hole on the other side of the bore, its tool found valid.
  const ShapePtr valid_tool = cylinder_at("F3", -9.0, 2.0, 6.0, 13.0);
  valid_tool->set_checked_valid(true);
  const detail::ChecksWhereChanged before_valid = detail::checks_where_changed();
  const BooleanResult valid = boolean(BooleanOp::Cut, {threaded.get()}, *valid_tool);
  const detail::ChecksWhereChanged after_valid = detail::checks_where_changed();
  CHECK(valid.pieces.size() == 1);
  if (valid.pieces.size() != 1) {
    return;
  }
  CHECK(BRepCheck_Analyzer(valid.pieces.front().shape->occt()).IsValid());
  CHECK(valid.pieces.front().shape->face_count() == threaded->face_count() + 2);
  const std::size_t near_valid = after_valid.nearby - before_valid.nearby;
  CHECK(near_valid > near_plain);
  std::printf("cuts beside the whole thread: %zu faces checked, %zu of them as neighbours (tool found valid: %zu)\n",
              faces_plain, near_plain, near_valid);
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
  test::guarded("test_cut_beside_whole_thread", test::test_cut_beside_whole_thread);
  if (test::failures == 0) {
    std::puts("test_thread_whole_faces: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
