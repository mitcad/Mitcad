// SPDX-License-Identifier: MIT
// The rounding where a cross cylinder meets a rounded web (GitHub
// mitcad/Mitcad#1421, mitcad#4091).
//
// The part as the reporter's pictures show it (no design file came with
// the report): two round bosses with through holes, joined by a waisted
// web, all in one extrusion 24 high (F1) whose top rim is rounded (F2); a
// cylinder of radius 10 with a through hole crosses the web, its axis
// along y, square to the bosses' axes, 14 up (F3 joined, F4 cut), so that
// its top line touches the web's top plane and its bottom lies 4 above the
// web's bottom. Its junction with the web is a curve on each side of the
// web (y > 0, y < 0), a tangent chain round under the cylinder whose two
// ends meet at the point where the cylinder's top touches the web's flat
// top, a V on the web's rounded rim; the cylinder's seam splits it once.
//
// On the reporter's part the rounding of such a junction came out with a
// face running on past its edge's end as a flap beside the web, a notch
// cut under it, while the other side of the cylinder came out right.
// Checked here (F5, the junction rounded, on either side and picked by each
// of its edges): never a flap, and never refused: one valid closed solid
// whose faces stay within their reach of the junction's edges, the same
// material on either side by the part's symmetry about y = 0. (The
// kernel's fillet of that chain, whose two ends meet at the vertex where
// four faces touch tangentially, threw until the OCCT port's patch 4147,
// mitcad#4147: the stripe's two ends at one vertex were taken as its first
// end twice.) The same part with the cylinder touching the web's bottom
// too (radius 12 about the middle): the ball cannot pass under the
// cylinder there; each side and each half is refused in words or built
// without a flap (a half rounded alone is rounded on along its tangent
// chain, so it is measured from the whole junction on its side).
// On a failure the test prints its diagnosis: the junction's edges and the
// angles between their faces at their vertices, the kernel's fillet alone
// beside MitCad's, and each face made with its reach and neighbours.
//
// `--probe` sweeps the rim's radius and the rounding's radius on the
// reporter's part, with the cylinder touching the bottom too and with its
// top below the web's as controls, with the bottom rim sharp and rounded,
// and prints for each
// the junction's edges, the kernel's fillet alone and MitCad's: whether
// each is valid, the material added, and every face made with its surface,
// its neighbours and how far it reaches from the junction's edges (with
// MITCAD_PROBE_OUT naming a folder, the inputs and results as .brep).

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kBoss       = 30.0; // the bosses' centres at x = -30 and 30
constexpr double kBossRadius = 20.0;
constexpr double kWaistY     = 40.0; // the waist's arcs about (0, -40) and (0, 40)
constexpr double kWaistR     = 30.0; // tangent to the bosses: the web 20 wide at x = 0
constexpr double kHeight     = 24.0;
constexpr double kHole       = 11.0; // the bosses' holes
constexpr double kCrossHole  = 6.0;  // the cross cylinder's hole
constexpr double kCrossHalf  = 20.0; // the cross cylinder runs from y = -20 to 20

bool probe = false;

std::string env(const char* name) {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  std::string out;
  if (_dupenv_s(&value, &length, name) == 0 && value != nullptr) {
    out = value;
    std::free(value);
  }
  return out;
#else
  const char* value = std::getenv(name);
  return value != nullptr ? std::string(value) : std::string();
#endif
}

Segment arc(const std::string& name, double cx, double cy, double radius, double from, double to) {
  Segment s;
  s.name        = name;
  s.kind        = SegmentKind::Arc;
  s.center      = gp_Pnt2d(cx, cy);
  s.radius      = radius;
  s.start_angle = from;
  s.end_angle   = to;
  return s;
}

Segment circle(const std::string& name, double cx, double cy, double radius) {
  Segment s;
  s.name   = name;
  s.kind   = SegmentKind::Circle;
  s.center = gp_Pnt2d(cx, cy);
  s.radius = radius;
  return s;
}

// The web's outline: the bosses' arcs and the waist's, tangent where they
// meet, with the bosses' holes; extruded 24 up from the xy plane.
ShapePtr web_prism() {
  // The angle at the right boss's centre from its +x direction to where
  // it meets the upper waist arc, and at the left boss's (mirrored).
  const double right = std::atan2(kWaistY, -kBoss);
  const double left  = std::atan2(kWaistY, kBoss);
  // The upper waist arc runs from -(pi - left) to -left about its centre
  // (0, 40), the lower one from left to pi - left about (0, -40): each
  // ends on the line to a boss's centre.
  Region region;
  region.name = "r{c1,c2,c3,c4,c5,c6}";
  Loop outer;
  outer.segments.push_back(arc("c1", kBoss, 0.0, kBossRadius, -right, right));
  outer.segments.push_back(arc("c2", 0.0, kWaistY, kWaistR, -(kPi - left), -left));
  outer.segments.push_back(arc("c3", -kBoss, 0.0, kBossRadius, left, 2.0 * kPi - left));
  outer.segments.push_back(arc("c4", 0.0, -kWaistY, kWaistR, left, kPi - left));
  region.loops.push_back(outer);
  Loop right_hole;
  right_hole.segments.push_back(circle("c5", kBoss, 0.0, kHole));
  region.loops.push_back(right_hole);
  Loop left_hole;
  left_hole.segments.push_back(circle("c6", -kBoss, 0.0, kHole));
  region.loops.push_back(left_hole);

  ExtrudeFeatureSpec spec;
  spec.feature         = "F1";
  spec.frame.origin    = gp_Pnt(0.0, 0.0, 0.0);
  spec.frame.x_axis    = gp_Dir(1.0, 0.0, 0.0);
  spec.frame.y_axis    = gp_Dir(0.0, 1.0, 0.0);
  spec.direction       = spec.frame.normal();
  spec.regions         = {region};
  spec.side1.distance  = kHeight;
  return extrude_feature(spec);
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1.0e-12, true);
  return props.Mass();
}

int solids_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

gp_Pnt middle_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

// The web's outer rim edges at height z (the bosses' holes left out).
std::vector<std::string> rim_edges(const Shape& body, double z) {
  std::vector<std::string> out;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = body.edge(e);
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const gp_Pnt middle = middle_of(edge);
    if (std::abs(middle.Z() - z) > 1.0e-6) {
      continue;
    }
    const double from_boss = std::min(gp_Pnt(kBoss, 0.0, z).Distance(middle), gp_Pnt(-kBoss, 0.0, z).Distance(middle));
    if (from_boss < kHole + 1.0) {
      continue;
    }
    out.push_back(body.edge_name(e));
  }
  return out;
}

// A cylinder along y about (0, y, axis), from y = -half to half (its seam
// at x = radius).
ShapePtr cross_cylinder(const std::string& feature, double radius, double axis, double half) {
  ExtrudeFeatureSpec spec;
  spec.feature        = feature;
  spec.frame.origin   = gp_Pnt(0.0, 0.0, 0.0);
  spec.frame.x_axis   = gp_Dir(1.0, 0.0, 0.0);
  spec.frame.y_axis   = gp_Dir(0.0, 0.0, 1.0); // the sketch normal -y
  spec.direction      = spec.frame.normal();
  Region region       = circle_region(0.0, axis, radius);
  region.loops[0].segments[0].name = "c1";
  region.name                      = "r{c1}";
  spec.regions        = {region};
  spec.side1.distance = half;
  ExtrudeSide other;
  other.distance = half;
  spec.side2     = other;
  return extrude_feature(spec);
}

// The reporter's part as the pictures show it: the cross cylinder's top
// touches the web's top, its bottom lies above the web's bottom.
struct Part {
  double rim = 5.0;     // the web's top rim rounding
  bool bottom = false;  // the bottom rim rounded too
  double cross = 10.0;  // the cross cylinder's radius
  double axis = 14.0;   // the height of its axis
};

// The cross cylinder touching the web's top and its bottom too.
Part touching_both() {
  Part part;
  part.cross = 0.5 * kHeight;
  part.axis  = 0.5 * kHeight;
  return part;
}

// The part: the web, its rim rounded, the cross cylinder joined and its
// hole cut.
ShapePtr make_part(const Part& part) {
  ShapePtr body = web_prism();
  CHECK(body != nullptr);
  if (!body) {
    return nullptr;
  }
  std::vector<std::string> rim = rim_edges(*body, kHeight);
  if (part.bottom) {
    const std::vector<std::string> bottom = rim_edges(*body, 0.0);
    rim.insert(rim.end(), bottom.begin(), bottom.end());
  }
  CHECK(!rim.empty());
  body = fillet("F2", *body, rim, part.rim);
  const ShapePtr cylinder = cross_cylinder("F3", part.cross, part.axis, kCrossHalf);
  const BooleanResult joined = boolean(BooleanOp::Join, {body.get()}, *cylinder);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return nullptr;
  }
  const ShapePtr hole = cross_cylinder("F4", kCrossHole, part.axis, kCrossHalf + 5.0);
  const ShapePtr with_cylinder = joined.pieces.front().shape;
  const BooleanResult cut = boolean(BooleanOp::Cut, {with_cylinder.get()}, *hole);
  CHECK(cut.pieces.size() == 1);
  return cut.pieces.size() == 1 ? cut.pieces.front().shape : nullptr;
}

bool starts_with(const std::string& text, const std::string& prefix) {
  return text.compare(0, prefix.size(), prefix) == 0;
}

bool named(const Shape& body, int face, const std::string& prefix) {
  const NameList& names = body.face_names(face);
  return std::any_of(names.begin(), names.end(), [&](const std::string& n) { return starts_with(n, prefix); });
}

std::string first_name(const Shape& body, int face) {
  const NameList& names = body.face_names(face);
  return names.empty() ? std::string("(unnamed)") : names.front();
}

// The junction's edges: between the cross cylinder's side and a face of the
// web or its rim; `side` +1 the side at y > 0, -1 at y < 0; `half` -1 the
// half at x < 0, +1 at x > 0, 0 both.
std::vector<int> junction(const Shape& body, int side, int half) {
  std::vector<int> out;
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1]) {
      continue;
    }
    const bool a = named(body, faces[0], "F3:side(");
    const bool b = named(body, faces[1], "F3:side(");
    if (a == b) {
      continue;
    }
    const int other = a ? faces[1] : faces[0];
    if (!named(body, other, "F1:") && !named(body, other, "F2:")) {
      continue;
    }
    const gp_Pnt middle = middle_of(body.edge(e));
    if (middle.Y() * side <= 0.0 || (half != 0 && middle.X() * half <= 0.0)) {
      continue;
    }
    out.push_back(e);
  }
  return out;
}

std::vector<std::string> names_of(const Shape& body, const std::vector<int>& edges) {
  std::vector<std::string> out;
  for (const int e : edges) {
    out.push_back(body.edge_name(e));
  }
  return out;
}

TopoDS_Compound compound_of(const Shape& body, const std::vector<int>& edges) {
  TopoDS_Compound compound;
  BRep_Builder builder;
  builder.MakeCompound(compound);
  for (const int e : edges) {
    builder.Add(compound, body.edge(e));
  }
  return compound;
}

double distance_to(const TopoDS_Shape& to, const gp_Pnt& point) {
  BRepExtrema_DistShapeShape between(BRepBuilderAPI_MakeVertex(point).Vertex(), to);
  return between.IsDone() ? between.Value() : 0.0;
}

// The farthest a face reaches from the edges: points along its edges and
// on a grid of its parameters inside it.
double reach_of(const TopoDS_Face& face, const TopoDS_Shape& edges) {
  double farthest = 0.0;
  for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    for (int i = 0; i <= 8; ++i) {
      const double t = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 8.0;
      farthest = std::max(farthest, distance_to(edges, curve.Value(t)));
    }
  }
  const BRepAdaptor_Surface surface(face);
  const double u0 = surface.FirstUParameter();
  const double u1 = surface.LastUParameter();
  const double v0 = surface.FirstVParameter();
  const double v1 = surface.LastVParameter();
  if (!std::isfinite(u0) || !std::isfinite(u1) || !std::isfinite(v0) || !std::isfinite(v1)) {
    return farthest;
  }
  for (int i = 1; i < 10; ++i) {
    for (int j = 1; j < 10; ++j) {
      const gp_Pnt2d uv(u0 + (u1 - u0) * i / 10.0, v0 + (v1 - v0) * j / 10.0);
      BRepClass_FaceClassifier inside(face, uv, 1.0e-7);
      if (inside.State() != TopAbs_IN) {
        continue;
      }
      farthest = std::max(farthest, distance_to(edges, surface.Value(uv.X(), uv.Y())));
    }
  }
  return farthest;
}

const char* surface_type(const TopoDS_Face& face) {
  switch (BRepAdaptor_Surface(face).GetType()) {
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
  case GeomAbs_SurfaceOfRevolution:
    return "revolution";
  case GeomAbs_SurfaceOfExtrusion:
    return "extrusion";
  case GeomAbs_OffsetSurface:
    return "offset";
  default:
    return "other";
  }
}

void write_brep(const TopoDS_Shape& shape, const std::string& name) {
  const std::string folder = env("MITCAD_PROBE_OUT");
  if (!folder.empty()) {
    BRepTools::Write(shape, (folder + "/" + name + ".brep").c_str());
  }
}

// The faces of `result` whose names start with `prefix` (the rounding's
// own), printed with their surfaces, neighbours and reach from the
// junction's edges; returns the farthest reach.
double print_made_faces(const Shape& result, const std::string& prefix, const TopoDS_Shape& edges) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(result.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  double farthest = 0.0;
  for (int f = 0; f < result.face_count(); ++f) {
    if (!named(result, f, prefix)) {
      continue;
    }
    const TopoDS_Face& face = result.face(f);
    const double reach = reach_of(face, edges);
    farthest = std::max(farthest, reach);
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    std::string beside;
    for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
      const int i = faces_of.FindIndex(x.Current());
      if (i <= 0) {
        continue;
      }
      for (const TopoDS_Shape& g : faces_of(i)) {
        if (g.IsSame(face)) {
          continue;
        }
        const int index = result.face_index(g);
        const std::string name = index >= 0 ? first_name(result, index) : std::string("?");
        if (beside.find(name) == std::string::npos) {
          beside += " " + name;
        }
      }
    }
    std::printf("      face %d %s: %s, area %.4f, reaches %.4f mm; beside%s\n", f, first_name(result, f).c_str(),
                surface_type(face), props.Mass(), reach, beside.c_str());
  }
  return farthest;
}

// Prints the junction's edges and, at each of their vertices, the angle
// between the two faces' normals there (0 where they touch tangentially:
// the rounding vanishes).
void print_junction(const Shape& body, const std::vector<int>& edges) {
  for (const int e : edges) {
    const TopoDS_Edge& edge = body.edge(e);
    GProp_GProps props;
    BRepGProp::LinearProperties(edge, props);
    std::printf("    edge %d %s, length %.4f, tolerance %.2g\n", e, body.edge_name(e).c_str(), props.Mass(),
                BRep_Tool::Tolerance(edge));
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    for (const TopoDS_Vertex& v : {first, last}) {
      if (v.IsNull()) {
        continue;
      }
      const gp_Pnt p = BRep_Tool::Pnt(v);
      const std::array<int, 2> faces = body.edge_faces(e);
      double angle = -1.0;
      try {
        gp_Vec normals[2];
        for (int k = 0; k < 2; ++k) {
          const TopoDS_Face& face = body.face(faces[static_cast<std::size_t>(k)]);
          const BRepAdaptor_Surface surface(face);
          const gp_Pnt2d uv = BRep_Tool::Parameters(v, face);
          gp_Pnt at;
          gp_Vec du;
          gp_Vec dv;
          surface.D1(uv.X(), uv.Y(), at, du, dv);
          normals[k] = du.Crossed(dv);
        }
        if (normals[0].Magnitude() > 0.0 && normals[1].Magnitude() > 0.0) {
          angle = normals[0].Angle(normals[1]) * 180.0 / kPi;
        }
      } catch (const Standard_Failure&) {
        angle = -1.0;
      }
      std::printf("      vertex (%.4f, %.4f, %.4f), tolerance %.2g, faces' normals %.3f deg apart (or its "
                  "supplement)\n",
                  p.X(), p.Y(), p.Z(), BRep_Tool::Tolerance(v), angle);
    }
  }
}

// The kernel's fillet alone of the edges, printed.
void print_kernel_alone(const Shape& body, const std::vector<int>& edges, double radius,
                        const TopoDS_Shape& junction_edges, const std::string& tag) {
  try {
    BRepFilletAPI_MakeFillet maker(body.occt());
    for (const int e : edges) {
      maker.Add(radius, body.edge(e));
    }
    maker.Build();
    if (!maker.IsDone()) {
      std::printf("    kernel alone: not done\n");
      return;
    }
    double farthest = 0.0;
    int made = 0;
    std::string faces;
    for (const int e : edges) {
      for (const TopoDS_Shape& image : maker.Generated(body.edge(e))) {
        if (image.ShapeType() == TopAbs_FACE) {
          ++made;
          const double reach = reach_of(TopoDS::Face(image), junction_edges);
          farthest = std::max(farthest, reach);
          GProp_GProps props;
          BRepGProp::SurfaceProperties(image, props);
          char line[200];
          std::snprintf(line, sizeof line, "      from edge %d: %s, area %.4f, reaches %.4f mm, %s\n", e,
                        surface_type(TopoDS::Face(image)), props.Mass(), reach,
                        BRepCheck_Analyzer(image).IsValid() ? "valid" : "invalid");
          faces += line;
        }
      }
    }
    std::printf("    kernel alone: %d contour(s), %s, %d solid(s), adds %.6f, %d face(s) made, reaching %.4f mm\n",
                maker.NbContours(), BRepCheck_Analyzer(maker.Shape()).IsValid() ? "valid" : "invalid",
                solids_of(maker.Shape()), volume_of(maker.Shape()) - volume_of(body.occt()), made, farthest);
    std::printf("%s", faces.c_str());
    write_brep(maker.Shape(), tag + "-kernel");
  } catch (const Standard_Failure& failure) {
    std::printf("    kernel alone: %s\n", failure.what());
  }
}

struct Rounded {
  bool built = false;
  bool valid = false;
  int solids = 0;
  double adds = 0.0;
  double reach = 0.0;
  std::size_t notes = 0;
  std::size_t infos = 0;
  std::string error;
};

// MitCad's fillet of the edges, its faces' reach measured from the edges
// `measured` (without them, the edges rounded): an edge picked alone is
// rounded with its whole tangent chain (Tangent Chain), so its rounding is
// measured from that chain, not from the picked edge alone.
Rounded round_junction(const Shape& body, const std::vector<int>& edges, double radius, const std::string& tag,
                       bool print, const std::vector<int>& measured = {}) {
  Rounded out;
  const TopoDS_Compound junction_edges = compound_of(body, measured.empty() ? edges : measured);
  try {
    const ShapePtr result = fillet("F5", body, names_of(body, edges), radius);
    out.built  = result != nullptr;
    if (!result) {
      return out;
    }
    out.valid  = BRepCheck_Analyzer(result->occt()).IsValid();
    out.solids = solids_of(result->occt());
    out.adds   = volume_of(result->occt()) - volume_of(body.occt());
    out.notes  = result->notes().size();
    out.infos  = result->infos().size();
    if (print) {
      std::printf("    MitCad: %s, %d solid(s), adds %.6f, %zu note(s), %zu info(s)\n",
                  out.valid ? "valid" : "invalid", out.solids, out.adds, out.notes, out.infos);
      for (const std::string& note : result->notes()) {
        std::printf("      note: %s\n", note.c_str());
      }
      write_brep(result->occt(), tag + "-mitcad");
    }
    out.reach = print ? print_made_faces(*result, "F5:", junction_edges) : 0.0;
    if (!print) {
      for (int f = 0; f < result->face_count(); ++f) {
        if (named(*result, f, "F5:")) {
          out.reach = std::max(out.reach, reach_of(result->face(f), junction_edges));
        }
      }
    }
  } catch (const std::exception& failure) {
    out.error = failure.what();
    if (print) {
      std::printf("    MitCad: %s\n", failure.what());
    }
  }
  return out;
}

// The checks on one rounding of the junction: one valid closed solid that
// adds material, its faces within `reach` of the junction's edges.
void check_rounded(const Rounded& r, double reach, const char* what) {
  if (!r.error.empty()) {
    std::fprintf(stderr, "%s: %s\n", what, r.error.c_str());
    ++failures;
    return;
  }
  CHECK(r.built);
  CHECK(r.valid);
  CHECK(r.solids == 1);
  CHECK(r.adds > 0.0);
  if (!(r.reach <= reach)) {
    std::fprintf(stderr, "%s: a face of the rounding reaches %.4f mm from the junction's edges (at most %.4f)\n",
                 what, r.reach, reach);
    ++failures;
  }
}

// On a failure: for each side and half, the junction's edges with the
// angles between their faces at their vertices, the kernel's fillet alone
// (whether it already runs a face past the junction's edges) and MitCad's,
// every face it makes with its reach and neighbours, or its refusal.
void diagnose(const Shape& part, double radius, const char* what) {
  std::printf("diagnosis (%s, radius %.1f):\n", what, radius);
  for (const int side : {1, -1}) {
    for (const int half : {0, -1, 1}) {
      if (side < 0 && half != 0) {
        continue;
      }
      const std::vector<int> edges = junction(part, side, half);
      std::printf("  side %s, %s: %zu edge(s)\n", side > 0 ? "y > 0" : "y < 0",
                  half == 0 ? "both halves" : half < 0 ? "half x < 0" : "half x > 0", edges.size());
      if (edges.empty()) {
        continue;
      }
      if (half == 0) {
        print_junction(part, edges);
      }
      print_kernel_alone(part, edges, radius, compound_of(part, edges), std::string("diagnosis"));
      round_junction(part, edges, radius, std::string("diagnosis"), true);
    }
  }
  // Each edge of the junction at y > 0 picked alone (Tangent Chain), its
  // faces measured from the whole junction on that side.
  const std::vector<int> chain = junction(part, 1, 0);
  for (const int e : chain) {
    std::printf("  side y > 0, picked by its edge %s:\n", part.edge_name(e).c_str());
    round_junction(part, {e}, radius, std::string("diagnosis-pick"), true, chain);
  }
}

constexpr double kRadius = 2.0;
// (The ball's contact lies at most about 1.6 times its radius from the
// edge where the cylinder meets the waist's side at its steepest; a face
// run on past its edge's end reaches farther.)
constexpr double kReach = 2.5 * kRadius;

// A refusal's words a person reads (its first line): no name of the
// geometry kernel's own (a class's, "Name::Member").
void check_words(const Rounded& r, const char* what) {
  const std::string words = r.error.substr(0, r.error.find('\n'));
  if (words.find("::") != std::string::npos || words.empty()) {
    std::fprintf(stderr, "%s: the refusal's words name the kernel: %s\n", what, words.c_str());
    ++failures;
  }
}

// The reporter's part (rim 5, the cross cylinder's top touching the web's
// top, its bottom above the web's bottom), its junction on either side
// rounded with 2: one tangent chain from the point where the cylinder's top
// touches the web's rounded rim, round under the cylinder and back to that
// point, the rounding vanishing at both its ends there. Where the chain
// ends, the cylinder, both pieces of the rim's rounding and the web's top
// all touch tangentially, and the rounding vanishes into that vertex from
// both ends of the chain (the kernel's fillet of it threw there until the
// OCCT port's patch 4147, mitcad#4147). Each side, and each edge picked
// (Tangent Chain, its rounding measured from the whole chain on its side,
// which it rounds), is built: valid, no face beyond the junction's edges,
// the same material on either side; never refused, never a flap. (A
// refusal is a failure here: check_rounded.)
void test_junction_rounded() {
  const ShapePtr part = make_part(Part{});
  CHECK(part != nullptr);
  if (!part) {
    return;
  }
  CHECK(BRepCheck_Analyzer(part->occt()).IsValid());
  const int before = failures;
  std::vector<double> sides;
  for (const int side : {1, -1}) {
    const std::vector<int> edges = junction(*part, side, 0);
    CHECK(!edges.empty());
    const Rounded r = round_junction(*part, edges, kRadius, std::string(), false);
    const char* what = side > 0 ? "the junction at y > 0" : "the junction at y < 0";
    check_rounded(r, kReach, what);
    if (r.error.empty()) {
      sides.push_back(r.adds);
    }
  }
  CHECK(sides.size() == 2);
  if (sides.size() == 2) {
    CHECK_NEAR_TOL(sides[1], sides[0], 1.0e-3);
  }
  // (Each edge picked alone rounds its tangent chain, the whole junction
  // on that side: measured from all of it, round_junction.)
  const std::vector<int> chain = junction(*part, 1, 0);
  for (const int e : chain) {
    const Rounded r = round_junction(*part, {e}, kRadius, std::string(), false, chain);
    const std::string what = "the junction at y > 0 picked by its edge " + part->edge_name(e);
    check_rounded(r, kReach, what.c_str());
    if (!r.error.empty()) {
      continue;
    }
    if (!sides.empty() && sides[0] > 0.0) {
      CHECK_NEAR_TOL(r.adds, sides[0], 1.0e-3);
    }
  }
  if (failures > before) {
    diagnose(*part, kRadius, "rim 5, the cross cylinder's top touching the web's top, its bottom above the web's");
  }
}

// The cross cylinder touching the web's bottom too (radius 12 about the
// web's middle): under the cylinder's lowest line the ball between the
// cylinder and the web's side would touch the side below the web's bottom
// face, so the junction cannot be rounded there. A half of it rounded
// alone is rounded on along its tangent chain past the half's end, round
// under the cylinder (measured from the half's own edges, its face reaches
// 19 mm; from the whole junction on its side, a little over 3 mm). Either
// side, either half: refused in words, or a valid body with no face beyond
// the whole junction's edges on its side, never a flap.
void test_touching_bottom_never_a_flap() {
  const ShapePtr part = make_part(touching_both());
  CHECK(part != nullptr);
  if (!part) {
    return;
  }
  const int before = failures;
  for (const int side : {1, -1}) {
    for (const int half : {0, -1, 1}) {
      const std::vector<int> edges = junction(*part, side, half);
      CHECK(!edges.empty());
      if (edges.empty()) {
        continue;
      }
      const Rounded r = round_junction(*part, edges, kRadius, std::string(), false, junction(*part, side, 0));
      if (!r.error.empty()) {
        std::printf("  side %d, half %d: refused: %.200s\n", side, half, r.error.c_str());
        check_words(r, "the junction of the cylinder touching the bottom");
        continue;
      }
      std::printf("  side %d, half %d: built, reaching %.4f mm from the junction's edges\n", side, half, r.reach);
      check_rounded(r, kReach, "the junction of the cylinder touching the bottom");
    }
  }
  if (failures > before) {
    diagnose(*part, kRadius, "rim 5, the cross cylinder touching the web's top and bottom");
  }
}

// ---- The probe (`--probe`) ----

void probe_one(const Part& part, double radius) {
  char tag[96];
  std::snprintf(tag, sizeof tag, "rim%.1f-%s-cross%.1f-at%.1f-r%.1f", part.rim, part.bottom ? "both" : "top",
                part.cross, part.axis, radius);
  std::printf("%s\n", tag);
  ShapePtr body;
  try {
    body = make_part(part);
  } catch (const std::exception& failure) {
    std::printf("  part not built: %s\n", failure.what());
    return;
  }
  if (!body) {
    std::printf("  part not built\n");
    return;
  }
  std::printf("  part: %d faces, %d edges, %s\n", body->face_count(), body->edge_count(),
              BRepCheck_Analyzer(body->occt()).IsValid() ? "valid" : "invalid");
  write_brep(body->occt(), std::string(tag) + "-part");
  for (const int side : {1, -1}) {
    for (const int half : {0, -1, 1}) {
      const std::vector<int> edges = junction(*body, side, half);
      std::printf("  side %s, %s: %zu edge(s)\n", side > 0 ? "y > 0" : "y < 0",
                  half == 0 ? "both halves" : half < 0 ? "half x < 0" : "half x > 0", edges.size());
      if (edges.empty()) {
        continue;
      }
      const std::string case_tag = std::string(tag) + (side > 0 ? "-front" : "-back") +
                                   (half == 0 ? "" : half < 0 ? "-left" : "-right");
      if (half == 0) {
        print_junction(*body, edges);
      }
      const TopoDS_Compound junction_edges = compound_of(*body, edges);
      print_kernel_alone(*body, edges, radius, junction_edges, case_tag);
      round_junction(*body, edges, radius, case_tag, true);
    }
  }
}

// The reporter's part (the cylinder's top touching the web's top) with
// either bottom; the cylinder touching the bottom too, and one below the
// top as a control.
void probe_sweep() {
  for (const bool bottom : {false, true}) {
    for (const double rim : {3.0, 5.0, 7.0}) {
      for (const double radius : {1.0, 2.0, 4.0}) {
        probe_one(Part{rim, bottom, 10.0, 14.0}, radius);
      }
    }
    probe_one(Part{5.0, bottom, 12.0, 12.0}, 2.0);
    probe_one(Part{5.0, bottom, 10.0, 13.5}, 2.0);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(fillet_cross_cylinder_web) {
  for (int i = 1; i < argc; ++i) {
    if (std::strcmp(argv[i], "--probe") == 0) {
      test::probe = true;
    }
  }
  if (test::probe) {
    test::guarded("probe_sweep", test::probe_sweep);
    return 0;
  }
  test::guarded("test_junction_rounded", test::test_junction_rounded);
  test::guarded("test_touching_bottom_never_a_flap", test::test_touching_bottom_never_a_flap);
  if (test::failures == 0) {
    std::puts("test_fillet_cross_cylinder_web: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
