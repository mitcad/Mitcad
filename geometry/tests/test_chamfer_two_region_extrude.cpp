// SPDX-License-Identifier: MIT
// A start-face chamfer on the extrusion of two adjoining sketch regions
// (mitcad#2858, GitHub mitcad/Mitcad#912).
//
// The sketch: a circle of radius 12 about (14, 4); an arc of radius 9 about
// (0, -9) from (0, 0) to (-9, -9); an arc of radius 5 about (-3, 4) from
// (0, 0) to (2, 4), where it touches the circle from outside (tangent); a
// line from (-9, -9) to (14, -8), the circle's lowest point, which it meets
// at 2.5 degrees. The circle is cut at (2, 4) and (14, -8) into its lower
// left quarter and the rest (270 degrees); the regions are the disc (both
// pieces) and the area between the arcs, the quarter and the line. Both
// extruded 10 together are one solid of six faces and twelve edges, its
// outline the line, the 270-degree arc, the small arc (going on from the
// big circle tangentially at (2, 4)) and the arc of radius 9.
//
// The same solid is the extrusion of one region: the line, the arcs and an
// arc of the circle from (14, -8) round to (2, 4), as the sketch gives it
// when the circle's quarter is left out. The bottom (start) face picked
// for an equal distance chamfer of 1 with its tangent chain is to give the
// same valid, closed body either way: the same volume and faces.
//
// The sketch's regions give the circle's rest as the circle's parameters
// 3 pi / 2 to 3 pi; the one region's arc runs from -pi / 2 to pi. OCCT's
// edge maker moves both to 3 pi / 2 to 3 pi: the profiles' edges are the
// same. The chamfer gave a face with a self-intersecting wire on both
// constructions: OCCT met the two bevels at the reflex corner (0, 0) (the
// convex arc of radius 9 and the concave arc of radius 5) at the far one of
// their contact circles' two crossings, depending on the order of the
// edges; the report's working control had its edges in another order. Port
// patch 2858 lets the vertex decide (geometry.port.2858 tests every order
// with OCCT's chamfer alone).
//
// The edge along the arc of radius 9 chamfered alone, at 1 and 2, failed to
// compute: at (0, 0) the radius 5 arc's wall never meets the bevel's contact
// on the bottom face, and the kernel's chamfer had no cap for that end. Port
// patch 2933 closes the bevel at its section through the vertex
// (arc_edge_alone; geometry.port.2933 with OCCT's chamfer alone).
//
// Run with `--probe` it prints, for the two constructions, MitCad's and
// OCCT's alone (the prisms fused, or the faces fused into one first), the
// body's tolerances, its bottom face's edges and whether the chamfer
// (MitCad's and OCCT's alone) builds a valid body.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kHeight = 10.0;
constexpr double kChamfer = 1.0;
// The volume before the chamfer (the report's figure, mm3).
constexpr double kVolume = 5678.180675978708;

const char* const kDisc = "r{c10[c9,c11],c10[c11,c9]}";
const char* const kBetween = "r{c8[c9,c11],c9[c8,c10],c10[c9,c11],c11[c8,c10]}";
const char* const kOne = "r{c8[c9,c11],c9[c8,c10],c10[c11,c9],c11[c8,c10]}";

Segment arc(const std::string& name, double cx, double cy, double radius, double from, double to) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Arc;
  s.center = gp_Pnt2d(cx, cy);
  s.radius = radius;
  s.start_angle = from;
  s.end_angle = to;
  return s;
}

Segment line(const std::string& name, const gp_Pnt2d& a, const gp_Pnt2d& b) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = a;
  s.end = b;
  return s;
}

// The circle's pieces as the sketch's regions give them: the circle's
// parameter from 0 at (26, 4), the quarter from pi to 3 pi / 2 and the rest
// on from 3 pi / 2 to 3 pi, past the circle's start.
Segment quarter() { return arc("c10[c9,c11]", 14.0, 4.0, 12.0, kPi, 1.5 * kPi); }
Segment rest() { return arc("c10[c11,c9]", 14.0, 4.0, 12.0, 1.5 * kPi, 3.0 * kPi); }

// The arcs and the line: the sketch's arcs from their start point's angle.
Segment big_arc() { return arc("c8[c9,c11]", 0.0, -9.0, 9.0, 0.5 * kPi, kPi); }
Segment small_arc() { return arc("c9[c8,c10]", -3.0, 4.0, 5.0, std::atan2(-4.0, 3.0), 0.0); }
Segment bottom_line() { return line("c11[c8,c10]", gp_Pnt2d(-9.0, -9.0), gp_Pnt2d(14.0, -8.0)); }

Region disc() {
  Region region;
  region.name = kDisc;
  Loop loop;
  loop.segments = {quarter(), rest()};
  region.loops.push_back(loop);
  return region;
}

Region between() {
  Region region;
  region.name = kBetween;
  Loop loop;
  loop.segments = {bottom_line(), quarter(), small_arc(), big_arc()};
  region.loops.push_back(loop);
  return region;
}

// The one region of the sketch without the circle's quarter: the circle's
// arc from (14, -8) to (2, 4) counter-clockwise, its angles as the sketch's
// arc has them (-pi / 2 to pi).
Region one_region() {
  Region region;
  region.name = kOne;
  Loop loop;
  const Segment outer = arc("c10[c11,c9]", 14.0, 4.0, 12.0, -0.5 * kPi, kPi);
  loop.segments = {bottom_line(), outer, small_arc(), big_arc()};
  region.loops.push_back(loop);
  return region;
}

ShapePtr extruded(const std::vector<Region>& regions) {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions = regions;
  spec.side1.distance = kHeight;
  return extrude_feature(spec);
}

ShapePtr chamfered(const Shape& body, const std::string& start_face) {
  ChamferSet set;
  set.faces = {start_face};
  set.spec.type = ChamferType::EqualDistance;
  set.spec.distance = kChamfer;
  set.tangent_chain = true;
  return chamfer("F3", body, {set});
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// One solid, valid by OCCT's checker (its shell closed).
bool valid_solid(const TopoDS_Shape& shape) {
  return !shape.IsNull() && count(shape, TopAbs_SOLID) == 1 && BRepCheck_Analyzer(shape).IsValid();
}

int named(const Shape& shape, const std::string& name) {
  int n = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const NameList& names = shape.face_names(i);
    n += std::find(names.begin(), names.end(), name) != names.end() ? 1 : 0;
  }
  return n;
}

std::string start_name(const char* region) { return std::string("F2:start(") + region + ")"; }

// Both constructions: one valid solid of six faces and the report's volume;
// the bottom face's chamfer valid, the same body either way.
void two_regions_and_one() {
  const ShapePtr two = extruded({disc(), between()});
  const ShapePtr one = extruded({one_region()});
  for (const ShapePtr& body : {two, one}) {
    CHECK(valid_solid(body->occt()));
    CHECK(count(body->occt(), TopAbs_FACE) == 6);
    CHECK_NEAR_TOL(volume_of(body->occt()), kVolume, 1e-8);
  }
  // The joined caps carry both regions' names; the pick is the second's.
  CHECK(named(*two, start_name(kBetween)) == 1);
  CHECK(named(*two, start_name(kDisc)) == 1);

  // Each chamfer on its own, so that a failure says which construction.
  const auto bevel = [](const char* what, const Shape& body, const std::string& face) -> ShapePtr {
    try {
      return chamfered(body, face);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "the chamfer of the %s failed: %s\n", what, error.what());
      ++failures;
      return nullptr;
    }
  };
  const ShapePtr one_bevelled = bevel("one region", *one, start_name(kOne));
  const ShapePtr two_bevelled = bevel("two regions", *two, start_name(kBetween));
  if (one_bevelled == nullptr || two_bevelled == nullptr) {
    return;
  }
  CHECK(valid_solid(two_bevelled->occt()));
  CHECK(valid_solid(one_bevelled->occt()));
  // Bevels along the bottom face's edges, the same either way.
  CHECK(count(two_bevelled->occt(), TopAbs_FACE) == count(one_bevelled->occt(), TopAbs_FACE));
  CHECK(count(one_bevelled->occt(), TopAbs_FACE) > 6);
  const double removed = kVolume - volume_of(one_bevelled->occt());
  CHECK(removed > 0.0);
  CHECK_NEAR_TOL(volume_of(two_bevelled->occt()), volume_of(one_bevelled->occt()), 1e-7);
}

// --- the arc of radius 9 alone (mitcad#2933) --------------------------------

// The wedge an equal distance chamfer d of the radius 9 arc's bottom edge
// takes away, from the section through (0, 0) (the angle pi / 2 about
// (0, -9)) to the line's wall: at the distance rho from the arc's axis
// (9 - d to 9) the bevel stands rho - (9 - d) above the bottom, and the
// wedge runs from pi / 2 to the angle where the line's wall cuts that
// circle (the material lies above the line, 23 rho sin(phi) - rho cos(phi)
// > 9). Simpson's rule.
double arc_wedge(double d) {
  const double alpha = std::atan2(1.0, 23.0);
  const double root = std::sqrt(530.0);
  const double a = 9.0 - d;
  const double b = 9.0;
  const int n = 2000;
  const double h = (b - a) / n;
  double sum = 0.0;
  for (int i = 0; i <= n; ++i) {
    const double rho = a + i * h;
    const double phi = alpha + kPi - std::asin(std::min(1.0, 9.0 / (rho * root)));
    const double f = (rho - a) * (phi - 0.5 * kPi) * rho;
    const double w = (i == 0 || i == n) ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
    sum += w * f;
  }
  return sum * h / 3.0;
}

// The name of the body's bottom edge along the arc of radius 9 (its middle
// at 3 pi / 4 about (0, -9)); empty unless there is one.
std::string arc_edge_name(const Shape& body) {
  const gp_Pnt middle(9.0 * std::cos(0.75 * kPi), -9.0 + 9.0 * std::sin(0.75 * kPi), 0.0);
  std::string name;
  int found = 0;
  for (int i = 0; i < body.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(body.edge(i));
    if (curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(middle) < 1e-6) {
      name = body.edge_name(i);
      ++found;
    }
  }
  return found == 1 ? name : std::string();
}

// The radius 9 arc's bottom edge chamfered alone at 1 and 2 on both
// constructions. At (0, 0), a reflex corner, the radius 5 arc's wall
// curves back over the bevel and never meets its contact on the bottom face
// (radius 8 or 7): the kernel's chamfer failed to compute there. Port patch
// 2933 closes the bevel at its section through the vertex: one valid solid
// of eight faces, no note, the body less the wedge from that section to the
// line's wall.
void arc_edge_alone() {
  const ShapePtr two = extruded({disc(), between()});
  const ShapePtr one = extruded({one_region()});
  for (const ShapePtr& body : {two, one}) {
    const std::string edge = arc_edge_name(*body);
    CHECK(!edge.empty());
    if (edge.empty()) {
      continue;
    }
    for (const double d : {1.0, 2.0}) {
      ChamferSet set;
      set.edges = {edge};
      set.spec.type = ChamferType::EqualDistance;
      set.spec.distance = d;
      ShapePtr result;
      try {
        result = chamfer("F3", *body, {set});
      } catch (const std::exception& error) {
        std::fprintf(stderr, "the chamfer %g of the arc's edge failed: %s\n", d, error.what());
        ++failures;
        continue;
      }
      CHECK(valid_solid(result->occt()));
      CHECK(count(result->occt(), TopAbs_FACE) == 8);
      CHECK(result->notes().empty());
      CHECK_NEAR_TOL(volume_of(result->occt()), kVolume - arc_wedge(d), 2e-6);
    }
  }
}

// --- the probe -------------------------------------------------------------

double largest_tolerance(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  double most = 0.0;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    if (type == TopAbs_VERTEX) {
      most = std::max(most, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
    } else if (type == TopAbs_EDGE) {
      most = std::max(most, BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
    } else {
      most = std::max(most, BRep_Tool::Tolerance(TopoDS::Face(it.Current())));
    }
  }
  return most;
}

// The body's planar face at z = 0.
TopoDS_Face bottom_face(const TopoDS_Shape& body) {
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z()) < 1e-6 &&
        std::abs(surface.Plane().Axis().Direction().Z()) > 0.999) {
      return face;
    }
  }
  return TopoDS_Face();
}

void describe(const char* what, const TopoDS_Shape& body) {
  std::printf("  %s: valid %d, solids %d, faces %d, edges %d, volume %.9f\n", what,
              BRepCheck_Analyzer(body).IsValid() ? 1 : 0, count(body, TopAbs_SOLID), count(body, TopAbs_FACE),
              count(body, TopAbs_EDGE), volume_of(body));
  std::printf("    largest tolerance: vertex %.3g, edge %.3g, face %.3g\n", largest_tolerance(body, TopAbs_VERTEX),
              largest_tolerance(body, TopAbs_EDGE), largest_tolerance(body, TopAbs_FACE));
  const TopoDS_Face bottom = bottom_face(body);
  if (bottom.IsNull()) {
    std::printf("    no bottom face\n");
    return;
  }
  std::printf("    bottom face %s, tolerance %.3g\n", bottom.Orientation() == TopAbs_FORWARD ? "forward" : "reversed",
              BRep_Tool::Tolerance(bottom));
  for (TopExp_Explorer it(bottom, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(it.Current());
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    double f2 = 0.0;
    double l2 = 0.0;
    const bool has_pcurve = !BRep_Tool::CurveOnSurface(edge, bottom, f2, l2).IsNull();
    std::printf("    edge type %d %s [%.12g, %.12g] (%.6f, %.6f) to (%.6f, %.6f), tolerance %.3g, pcurve %d [%.12g, "
                "%.12g]\n",
                static_cast<int>(curve.GetType()), edge.Orientation() == TopAbs_FORWARD ? "fwd" : "rev",
                curve.FirstParameter(), curve.LastParameter(), a.X(), a.Y(), b.X(), b.Y(),
                BRep_Tool::Tolerance(edge), has_pcurve ? 1 : 0, f2, l2);
    for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
      const TopoDS_Vertex vertex = TopoDS::Vertex(v.Current());
      const gp_Pnt p = BRep_Tool::Pnt(vertex);
      std::printf("      vertex (%.9f, %.9f, %.9f) tolerance %.3g\n", p.X(), p.Y(), p.Z(),
                  BRep_Tool::Tolerance(vertex));
    }
  }
}

// OCCT's chamfer alone on every edge of the bottom face.
void occt_chamfer(const char* what, const TopoDS_Shape& body) {
  const TopoDS_Face bottom = bottom_face(body);
  if (bottom.IsNull()) {
    std::printf("  %s: OCCT chamfer: no bottom face\n", what);
    return;
  }
  try {
    OCC_CATCH_SIGNALS
    BRepFilletAPI_MakeChamfer maker(body);
    for (TopExp_Explorer it(bottom, TopAbs_EDGE); it.More(); it.Next()) {
      maker.Add(kChamfer, TopoDS::Edge(it.Current()));
    }
    maker.Build();
    if (!maker.IsDone()) {
      std::printf("  %s: OCCT chamfer not done\n", what);
      return;
    }
    describe((std::string(what) + ": OCCT chamfer").c_str(), maker.Shape());
  } catch (const Standard_Failure& failure) {
    std::printf("  %s: OCCT chamfer failed: %s\n", what, failure.what());
  }
}

// The faces of a result OCCT's checker rejects: surface type, edges, box.
void invalid_faces(const TopoDS_Shape& result) {
  for (TopExp_Explorer it(result, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    if (BRepCheck_Analyzer(face).IsValid()) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::Add(face, box, false);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    std::printf("      invalid face: surface %d, edges %d, box (%.4f, %.4f, %.4f) to (%.4f, %.4f, %.4f)\n",
                static_cast<int>(BRepAdaptor_Surface(face).GetType()), count(face, TopAbs_EDGE), x0, y0, z0, x1,
                y1, z1);
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
      const gp_Pnt a = curve.Value(curve.FirstParameter());
      const gp_Pnt b = curve.Value(curve.LastParameter());
      std::printf("        edge type %d (%.5f, %.5f, %.5f) to (%.5f, %.5f, %.5f), tolerance %.3g\n",
                  static_cast<int>(curve.GetType()), a.X(), a.Y(), a.Z(), b.X(), b.Y(), b.Z(),
                  BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
    }
  }
}

// OCCT's chamfer alone on every subset of the bottom face's edges, at
// several sizes: which edges together make the invalid face.
void occt_subsets(const char* what, const TopoDS_Shape& body) {
  const TopoDS_Face bottom = bottom_face(body);
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer it(bottom, TopAbs_EDGE); it.More(); it.Next()) {
    edges.push_back(TopoDS::Edge(it.Current()));
  }
  std::printf("  %s: OCCT chamfer on subsets of the %d bottom edges (bit k = edge k as listed above)\n", what,
              static_cast<int>(edges.size()));
  for (const double size : {0.5, 1.0, 2.0}) {
    for (unsigned mask = 1; mask < (1u << edges.size()); ++mask) {
      std::string verdict;
      TopoDS_Shape result;
      try {
        OCC_CATCH_SIGNALS
        BRepFilletAPI_MakeChamfer maker(body);
        for (std::size_t k = 0; k < edges.size(); ++k) {
          if ((mask >> k) & 1u) {
            maker.Add(size, edges[k]);
          }
        }
        maker.Build();
        if (!maker.IsDone()) {
          verdict = "not done";
        } else {
          result = maker.Shape();
          verdict = BRepCheck_Analyzer(result).IsValid() ? "valid" : "INVALID";
        }
      } catch (const Standard_Failure& failure) {
        verdict = std::string("failed: ") + failure.what();
      }
      std::printf("    size %.1f, edges mask %u: %s\n", size, mask, verdict.c_str());
      if (verdict == "INVALID") {
        invalid_faces(result);
      }
    }
  }
}

void mitcad_chamfer(const char* what, const Shape& body, const std::string& face) {
  try {
    const ShapePtr result = chamfered(body, face);
    describe((std::string(what) + ": MitCad chamfer").c_str(), result->occt());
    for (const std::string& note : result->notes()) {
      std::printf("    note: %s\n", note.c_str());
    }
  } catch (const std::exception& error) {
    std::printf("  %s: MitCad chamfer failed: %s\n", what, error.what());
  }
}

TopoDS_Shape prism_of(const TopoDS_Face& face) {
  BRepPrimAPI_MakePrism maker(face, gp_Vec(0.0, 0.0, kHeight));
  maker.Build();
  return maker.Shape();
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b, bool simplify) {
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(a);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(b);
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.Build();
  if (simplify) {
    fuse.SimplifyResult();
  }
  return fuse.Shape();
}

void probe_model(const char* what, const std::vector<Region>& regions, const std::string& face) {
  std::printf("%s (MitCad's extrusion)\n", what);
  try {
    const ShapePtr body = extruded(regions);
    describe("extruded", body->occt());
    mitcad_chamfer("extruded", *body, face);
    occt_chamfer("extruded", body->occt());
    occt_subsets("extruded", body->occt());
  } catch (const std::exception& error) {
    std::printf("  extrusion failed: %s\n", error.what());
  }
}

void probe_occt(const char* what, const std::vector<Region>& regions) {
  std::printf("%s (OCCT alone)\n", what);
  try {
    const Frame frame;
    std::vector<TopoDS_Face> faces;
    for (const Region& region : regions) {
      faces.push_back(make_profile(frame, region).face);
    }
    if (faces.size() == 1) {
      const TopoDS_Shape body = prism_of(faces.front());
      describe("prism", body);
      occt_chamfer("prism", body);
      occt_subsets("prism", body);
      return;
    }
    describe("prisms fused, not simplified", fused(prism_of(faces[0]), prism_of(faces[1]), false));
    const TopoDS_Shape prisms = fused(prism_of(faces[0]), prism_of(faces[1]), true);
    describe("prisms fused, simplified", prisms);
    occt_chamfer("prisms fused, simplified", prisms);
    occt_subsets("prisms fused, simplified", prisms);
    const TopoDS_Shape face = fused(faces[0], faces[1], true);
    TopoDS_Face merged;
    int merged_faces = 0;
    for (TopExp_Explorer it(face, TopAbs_FACE); it.More(); it.Next()) {
      merged = TopoDS::Face(it.Current());
      ++merged_faces;
    }
    if (merged_faces != 1) {
      std::printf("  faces fused: %d faces\n", merged_faces);
      return;
    }
    const TopoDS_Shape body = prism_of(merged);
    describe("faces fused, then the prism", body);
    occt_chamfer("faces fused, then the prism", body);
  } catch (const std::exception& error) {
    // OCCT's failures too (Standard_Failure is a std::exception).
    std::printf("  failed: %s\n", error.what());
  }
}

void probe() {
  probe_model("two regions", {disc(), between()}, start_name(kBetween));
  probe_model("one region", {one_region()}, start_name(kOne));
  probe_occt("two regions", {disc(), between()});
  probe_occt("one region", {one_region()});
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(chamfer_two_region_extrude) {
  if (argc > 1 && std::strcmp(argv[1], "--probe") == 0) {
    test::probe();
    return 0;
  }
  test::guarded("two_regions_and_one", test::two_regions_and_one);
  test::guarded("arc_edge_alone", test::arc_edge_alone);
  if (test::failures == 0) {
    std::printf("chamfer_two_region_extrude: all checks passed\n");
  }
  return test::failures == 0 ? 0 : 1;
}
