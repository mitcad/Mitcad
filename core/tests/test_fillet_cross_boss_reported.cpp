// SPDX-License-Identifier: MIT
// The rounding of a cross boss's base whose top touches a rounded rim, on
// the reporter's own design of MitCad Cloud report 1663 (mitcad#4337),
// through the model and the real kernel: `cloud-1663/` under
// MITCAD_MITCAD_REPORTED (never committed), the design (SHA-256 4d15e2fb...)
// unpacked from its archive by tests/fillet-cross-boss-reported-test.cmake
// and given as the first argument; skipped without it.
//
// The design: Body1 (F2.b0), two bosses of radius 20 about x = -30 and 30
// joined by a waist whose sides are arcs of radius 40 tangent to them, all 30
// high (Extrude1, F2), its top rim rounded 6 all round (Fillet1, F3, Tangent
// Chain), shelled 3 thick open at the bottom (Shell1, F6), the bosses' holes
// of radius 11 cut (Extrude2, F7). A cross boss of radius 13 (Sketch3 on
// Plane1, Extrude3, F10) runs along y about z = 17 from the plane 20 off the
// middle up to the waist's outer wall (To Object, the rim's rounding with
// its adjacent faces), so that its top line touches the top face where the
// rim's rounding leaves it. Its junction with the wall is one tangent chain
// round under the boss and up over the rim's rounding on both sides of the
// boss, whose two ends meet at the vertex where the boss, both pieces of the
// rim's rounding and the top face touch tangentially.
//
// The reporter's Fillet of that junction, radius 3 (the drawing's R3 at the
// boss's base), one edge picked with Tangent Chain, was refused in 0.86.0
// ("TopOpeBRepDS_DataStructure::Point; the fillet is wider than the face
// beside its edge ..."): the kernel's fillet of a chain whose two ends meet
// at one vertex took that vertex as its first end twice, which the OCCT
// port's patch 4147 (mitcad#4147, first in 0.87.0) mends. Checked here, a
// Fillet2 of radius 3 added at the end of the timeline:
//   - the whole junction, each half of it (x < 0, x > 0) and each of its
//     edges picked alone (Tangent Chain: the whole junction): built, never
//     refused; Body1 one valid closed solid that gains material; the
//     junction's edges all rounded away by one connected strip of faces,
//     none reaching farther from the junction's edges than a ball of the
//     radius can touch; every pick the same material as the whole junction,
//     no more than a square of the radius's side along the junction.
//   - a refusal, if one came back, would say its cause first in words, never
//     the kernel's class name (a "Name::Member") before it.
// On a failure (or with `--probe` after the design) the test prints its
// diagnosis: the junction's edges with the angles between their faces at
// their vertices, the kernel's fillet alone and MitCad's fillet of them,
// each face made with its surface, area, reach and neighbours (with
// MITCAD_PROBE_OUT naming a folder, the bodies as .brep).

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <string>
#include <system_error>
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
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

using mitcad::geometry::NameList;
using mitcad::geometry::Shape;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_fillet_cross_boss_reported.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;
// The reporter's rounding (the drawing's R3) and the design's timeline: nine
// features, Extrude3 (the cross boss) the last.
constexpr double kRadius = 3.0;
constexpr int kFeatures = 9;
const char* const kBody = "F2.b0";
const char* const kFillet = "F20";
const char* const kFilletName = "Fillet2";
// The cross boss's side, and the prefixes of the wall's faces it meets:
// Extrude1's sides and Fillet1's rounding of the rim.
const char* const kBoss = "F10:side(";
const char* const kWallFaces[] = {"F2:", "F3:"};
// (Where the boss meets the wall square, the ball touches each face one
// radius from the edge; up on the rim, where the two faces turn towards each
// other, a little farther. A face run on past its edge's end reaches
// farther.)
constexpr double kReach = 2.5 * kRadius;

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

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

bool starts_with(const std::string& text, const std::string& prefix) { return text.rfind(prefix, 0) == 0; }

std::string read_text(const std::filesystem::path& path) {
  std::ifstream in(path, std::ios::binary);
  return std::string(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
}

// The JSON string value after `"key":` in `text` as it is written there
// (escapes kept), or empty.
std::string string_field(const std::string& text, const std::string& key) {
  const std::string marker = "\"" + key + "\":\"";
  const std::size_t at = text.find(marker);
  if (at == std::string::npos) {
    return {};
  }
  std::string value;
  for (std::size_t i = at + marker.size(); i < text.size(); ++i) {
    if (text[i] == '\\' && i + 1 < text.size()) {
      value += text[i];
      value += text[++i];
      continue;
    }
    if (text[i] == '"') {
      break;
    }
    value += text[i];
  }
  return value;
}

// The timeline's entry of the feature named `name`, or empty.
std::string timeline_entry(const mitcad::Document& document, const std::string& name) {
  const std::string timeline(document.query(R"({"query": "timeline"})"));
  const std::size_t at = timeline.find("\"name\":\"" + name + "\"");
  if (at == std::string::npos) {
    return {};
  }
  std::size_t begin = at;
  int depth = 0;
  while (begin > 0) {
    --begin;
    if (timeline[begin] == '}') {
      ++depth;
    } else if (timeline[begin] == '{' && depth-- == 0) {
      break;
    }
  }
  depth = 0;
  for (std::size_t i = begin; i < timeline.size(); ++i) {
    depth += timeline[i] == '{' ? 1 : timeline[i] == '}' ? -1 : 0;
    if (depth == 0) {
      return timeline.substr(begin, i - begin + 1);
    }
  }
  return timeline.substr(begin);
}

bool built(const std::string& entry) {
  return contains(entry, R"("status":"ok")") || contains(entry, R"("status":"warning")");
}

// Runs a command; its failure is printed and counted.
bool run(mitcad::Document& document, const std::string& command) {
  try {
    document.command(command);
    return true;
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command refused: %s\n  %s\n", command.c_str(), error.what());
    ++failures;
    return false;
  }
}

int solids_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
    ++count;
  }
  return count;
}

bool closed_shells(const TopoDS_Shape& shape) {
  bool any = false;
  for (TopExp_Explorer ex(shape, TopAbs_SHELL); ex.More(); ex.Next()) {
    any = true;
    if (!BRep_Tool::IsClosed(ex.Current())) {
      return false;
    }
  }
  return any;
}

bool named(const Shape& body, int face, const std::string& prefix) {
  const NameList& names = body.face_names(face);
  return std::any_of(names.begin(), names.end(), [&](const std::string& n) { return starts_with(n, prefix); });
}

std::string first_name(const Shape& body, int face) {
  const NameList& names = body.face_names(face);
  return names.empty() ? std::string("(unnamed)") : names.front();
}

gp_Pnt middle_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

bool wall_face(const Shape& body, int face) {
  return std::any_of(std::begin(kWallFaces), std::end(kWallFaces),
                     [&](const char* prefix) { return named(body, face, prefix); });
}

// The junction's edges: between the cross boss's side and a face of the
// wall or the rim's rounding; `half` -1 the half at x <= 0, +1 at x > 0, 0
// both.
std::vector<int> junction(const Shape& body, int half) {
  std::vector<int> out;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (BRep_Tool::Degenerated(body.edge(e))) {
      continue;
    }
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1]) {
      continue;
    }
    const bool a = named(body, faces[0], kBoss);
    const bool b = named(body, faces[1], kBoss);
    if (a == b || !wall_face(body, a ? faces[1] : faces[0])) {
      continue;
    }
    const double x = middle_of(body.edge(e)).X();
    if ((half > 0 && x <= 0.0) || (half < 0 && x > 0.0)) {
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

double length_of(const Shape& body, const std::vector<int>& edges) {
  double length = 0.0;
  for (const int e : edges) {
    GProp_GProps props;
    BRepGProp::LinearProperties(body.edge(e), props);
    length += props.Mass();
  }
  return length;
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
// junction's edges.
void print_made_faces(const Shape& result, const std::string& prefix, const TopoDS_Shape& edges) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(result.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  for (int f = 0; f < result.face_count(); ++f) {
    if (!named(result, f, prefix)) {
      continue;
    }
    const TopoDS_Face& face = result.face(f);
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    const gp_Pnt centre = props.CentreOfMass();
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
    std::printf("      face %d %s: %s, area %.4f, centre (%.3f, %.3f, %.3f), reaches %.4f mm; beside%s\n", f,
                first_name(result, f).c_str(), surface_type(face), props.Mass(), centre.X(), centre.Y(), centre.Z(),
                reach_of(face, edges), beside.c_str());
  }
}

// Prints the junction's edges and, at each of their vertices, the angle
// between the two faces' normals there (0 where they touch tangentially:
// the rounding vanishes).
void print_junction(const Shape& body, const std::vector<int>& edges) {
  for (const int e : edges) {
    const TopoDS_Edge& edge = body.edge(e);
    GProp_GProps props;
    BRepGProp::LinearProperties(edge, props);
    const std::array<int, 2> faces = body.edge_faces(e);
    std::printf("    edge %d %s, length %.4f, tolerance %.2g, between %s and %s\n", e, body.edge_name(e).c_str(),
                props.Mass(), BRep_Tool::Tolerance(edge), first_name(body, faces[0]).c_str(),
                first_name(body, faces[1]).c_str());
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    for (const TopoDS_Vertex& v : {first, last}) {
      if (v.IsNull()) {
        continue;
      }
      const gp_Pnt p = BRep_Tool::Pnt(v);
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
void print_kernel_alone(const Shape& body, const std::vector<int>& edges, const TopoDS_Shape& junction_edges) {
  try {
    BRepFilletAPI_MakeFillet maker(body.occt());
    for (const int e : edges) {
      maker.Add(kRadius, body.edge(e));
    }
    maker.Build();
    if (!maker.IsDone()) {
      std::printf("    kernel alone: not done\n");
      return;
    }
    GProp_GProps before;
    BRepGProp::VolumeProperties(body.occt(), before);
    GProp_GProps after;
    BRepGProp::VolumeProperties(maker.Shape(), after);
    std::printf("    kernel alone: %d contour(s), %s, %d solid(s), adds %.6f\n", maker.NbContours(),
                BRepCheck_Analyzer(maker.Shape()).IsValid() ? "valid" : "invalid", solids_of(maker.Shape()),
                after.Mass() - before.Mass());
    for (const int e : edges) {
      for (const TopoDS_Shape& image : maker.Generated(body.edge(e))) {
        if (image.ShapeType() != TopAbs_FACE) {
          continue;
        }
        GProp_GProps props;
        BRepGProp::SurfaceProperties(image, props);
        const gp_Pnt centre = props.CentreOfMass();
        std::printf("      from edge %d: %s, area %.4f, centre (%.3f, %.3f, %.3f), reaches %.4f mm, %s\n", e,
                    surface_type(TopoDS::Face(image)), props.Mass(), centre.X(), centre.Y(), centre.Z(),
                    reach_of(TopoDS::Face(image), junction_edges),
                    BRepCheck_Analyzer(image).IsValid() ? "valid" : "invalid");
      }
    }
    write_brep(maker.Shape(), "junction-kernel");
  } catch (const Standard_Failure& failure) {
    std::printf("    kernel alone: %s\n", failure.what());
  }
}

// MitCad's fillet of the edges (the geometry library's, as Fillet2 calls
// it), printed: its validity, the material it adds, its notes and every
// face it makes.
void print_mitcad(const Shape& body, const std::vector<int>& edges, const TopoDS_Shape& junction_edges) {
  try {
    const mitcad::geometry::ShapePtr result =
        mitcad::geometry::fillet(kFillet, body, names_of(body, edges), kRadius);
    if (!result) {
      std::printf("    MitCad: no result\n");
      return;
    }
    std::printf("    MitCad: %s, %d solid(s), adds %.6f, %zu note(s)\n",
                BRepCheck_Analyzer(result->occt()).IsValid() ? "valid" : "invalid", solids_of(result->occt()),
                mitcad::geometry::volume(*result) - mitcad::geometry::volume(body), result->notes().size());
    for (const std::string& note : result->notes()) {
      std::printf("      note: %s\n", note.c_str());
    }
    print_made_faces(*result, std::string(kFillet) + ":", junction_edges);
    write_brep(result->occt(), "junction-mitcad");
  } catch (const std::exception& failure) {
    std::printf("    MitCad: %s\n", failure.what());
  }
}

// The diagnosis on the body before the rounding: the junction's edges, the
// kernel's fillet alone and MitCad's.
void diagnose(const Shape& before) {
  std::printf("diagnosis (radius %.1f):\n", kRadius);
  write_brep(before.occt(), "before");
  const std::vector<int> edges = junction(before, 0);
  std::printf("  the junction: %zu edge(s)\n", edges.size());
  if (edges.empty()) {
    return;
  }
  const TopoDS_Compound junction_edges = compound_of(before, edges);
  print_junction(before, edges);
  print_kernel_alone(before, edges, junction_edges);
  print_mitcad(before, edges, junction_edges);
}

// What one state of Fillet2 made of Body1.
struct Outcome {
  bool built = false;
  bool valid = false;
  bool closed = false;
  int solids = 0;
  double volume = 0.0;
  double reach = 0.0;
  // The rounding's faces and how many connected strips they form.
  int faces = 0;
  int strips = 0;
  // Junction edges left unrounded in the body.
  int left = 0;
  std::string error;
};

// The connected groups among `faces` of `body` (faces sharing an edge).
int strips_of(const Shape& body, const std::vector<int>& faces) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<int> group(faces.size(), -1);
  int groups = 0;
  for (std::size_t start = 0; start < faces.size(); ++start) {
    if (group[start] >= 0) {
      continue;
    }
    group[start] = groups;
    std::vector<std::size_t> open{start};
    while (!open.empty()) {
      const std::size_t at = open.back();
      open.pop_back();
      for (TopExp_Explorer x(body.face(faces[at]), TopAbs_EDGE); x.More(); x.Next()) {
        const int i = faces_of.FindIndex(x.Current());
        if (i <= 0) {
          continue;
        }
        for (const TopoDS_Shape& g : faces_of(i)) {
          const int index = body.face_index(g);
          for (std::size_t k = 0; k < faces.size(); ++k) {
            if (faces[k] == index && group[k] < 0) {
              group[k] = groups;
              open.push_back(k);
            }
          }
        }
      }
    }
    ++groups;
  }
  return groups;
}

// Body1 after the timeline with Fillet2 in its current state, measured:
// its rounding's faces against `junction_edges` (the junction's edges in the
// body before it), and which of `rounded` (their names) are left in the
// body.
Outcome measure(const mitcad::Document& document, const TopoDS_Shape& junction_edges,
                const std::vector<std::string>& rounded) {
  Outcome out;
  const std::string entry = timeline_entry(document, kFilletName);
  out.built = built(entry);
  if (!out.built) {
    out.error = string_field(entry, "error");
    if (out.error.empty()) {
      out.error = entry;
    }
    return out;
  }
  const auto body = document.body_shape(kBody);
  if (!body) {
    out.built = false;
    out.error = "no Body1";
    return out;
  }
  out.valid = BRepCheck_Analyzer(body->occt()).IsValid();
  out.closed = closed_shells(body->occt());
  out.solids = solids_of(body->occt());
  out.volume = mitcad::geometry::volume(*body);
  std::vector<int> made;
  const std::string prefix = std::string(kFillet) + ":";
  for (int f = 0; f < body->face_count(); ++f) {
    if (!named(*body, f, prefix)) {
      continue;
    }
    out.reach = std::max(out.reach, reach_of(body->face(f), junction_edges));
    made.push_back(f);
  }
  out.faces = static_cast<int>(made.size());
  out.strips = strips_of(*body, made);
  for (int e = 0; e < body->edge_count(); ++e) {
    if (std::find(rounded.begin(), rounded.end(), body->edge_name(e)) != rounded.end()) {
      ++out.left;
    }
  }
  return out;
}

void print_outcome(const Outcome& o, const std::string& what, double base) {
  if (!o.built) {
    std::printf("%s: refused: %s\n", what.c_str(), o.error.c_str());
    return;
  }
  std::printf("%s: %s, %s, %d solid(s), adds %.6f, %d face(s) (%d strip(s)), reaches %.4f mm, %d junction edge(s) "
              "left\n",
              what.c_str(), o.valid ? "valid" : "invalid", o.closed ? "closed" : "open", o.solids, o.volume - base,
              o.faces, o.strips, o.reach, o.left);
}

// The checks on one rounding: built (never refused; a refusal's words name
// its cause, never the kernel's class first), one valid closed solid
// gaining material, the junction's edges all rounded away by one connected
// strip of faces, none beyond the reach of the junction's edges.
void check_outcome(const Outcome& o, const std::string& what) {
  if (!o.built) {
    std::fprintf(stderr, "%s: Fillet2 is refused: %s\n", what.c_str(), o.error.c_str());
    ++failures;
    const std::string words = o.error.substr(0, o.error.find('\n'));
    if (words.find("::") != std::string::npos && words.find("::") < words.find("(the geometry kernel")) {
      std::fprintf(stderr, "%s: the refusal's words name the kernel before the cause: %s\n", what.c_str(),
                   words.c_str());
      ++failures;
    }
    return;
  }
  CHECK(o.valid);
  CHECK(o.closed);
  CHECK(o.solids == 1);
  CHECK(o.left == 0);
  CHECK(o.faces > 0);
  CHECK(o.strips == 1);
  if (!(o.reach <= kReach)) {
    std::fprintf(stderr, "%s: a face of the rounding reaches %.4f mm from the junction's edges (at most %.4f)\n",
                 what.c_str(), o.reach, kReach);
    ++failures;
  }
}

std::string quoted_list(const std::vector<std::string>& names) {
  std::string out = "[";
  for (const std::string& name : names) {
    out += (out.size() > 1 ? ", \"" : "\"") + name + "\"";
  }
  return out + "]";
}

std::string fillet_def(const std::vector<std::string>& edges) {
  return std::string(R"({"type": "fillet", "body": ")") + kBody + R"(", "edges": )" + quoted_list(edges) +
         R"(, "radius": 3})";
}

// The material two roundings add agrees.
bool agrees(double a, double b) { return std::abs(a - b) <= 1.0e-2 * std::max(std::abs(a), std::abs(b)) + 0.05; }

} // namespace

MITCAD_BUNDLED_TEST_ARGS(fillet_cross_boss_reported) {
  // (Found by tests/fillet-cross-boss-reported-test.cmake.)
  const std::filesystem::path design = argc > 1 ? std::filesystem::path(argv[1]) : std::filesystem::path();
  probe = argc > 2 && std::string(argv[2]) == "--probe";
  std::error_code missing;
  if (design.empty() || !std::filesystem::is_regular_file(design, missing)) {
    std::puts("fillet cross boss reported: skipped (no design given)");
    return 0;
  }
  const std::string text = read_text(design);
  for (const char* marker : {R"("name": "Extrude3")", R"("uid": "F10")", R"("name": "Shell1")"}) {
    if (!contains(text, marker)) {
      std::printf("fillet cross boss reported: skipped (%s holds no %s)\n", design.filename().string().c_str(),
                  marker);
      return 0;
    }
  }
  rust::Box<mitcad::Document> document = mitcad::load_document(text);
  if (!run(*document, R"({"cmd": "recompute"})") ||
      !run(*document, R"({"cmd": "set_marker", "position": )" + std::to_string(kFeatures) + "}")) {
    return 1;
  }
  // Every feature of the design built as saved.
  for (const char* name : {"Extrude1", "Fillet1", "Shell1", "Extrude2", "Extrude3"}) {
    const std::string entry = timeline_entry(*document, name);
    if (!built(entry)) {
      std::fprintf(stderr, "%s is not built: %s\n", name, entry.c_str());
      ++failures;
    }
  }

  // Body1 before the rounding: the junction, each half of it.
  const auto before = document->body_shape(kBody);
  CHECK(before != nullptr);
  if (!before) {
    return 1;
  }
  CHECK(BRepCheck_Analyzer(before->occt()).IsValid());
  const double base = mitcad::geometry::volume(*before);
  const std::vector<int> all_edges = junction(*before, 0);
  const std::vector<int> left_edges = junction(*before, -1);
  const std::vector<int> right_edges = junction(*before, 1);
  const std::vector<std::string> all = names_of(*before, all_edges);
  const double length = length_of(*before, all_edges);
  const double left_length = length_of(*before, left_edges);
  const double right_length = length_of(*before, right_edges);
  std::printf("the junction: %zu edge(s), %.4f mm (x < 0: %zu, %.4f mm; x > 0: %zu, %.4f mm)\n", all.size(), length,
              left_edges.size(), left_length, right_edges.size(), right_length);
  CHECK(all.size() >= 2);
  CHECK(!left_edges.empty());
  CHECK(!right_edges.empty());
  CHECK(left_edges.size() + right_edges.size() == all_edges.size());
  const TopoDS_Compound all_compound = compound_of(*before, all_edges);
  if (failures != 0 || all_edges.empty() || left_edges.empty() || right_edges.empty()) {
    diagnose(*before);
    return 1;
  }

  // The rounding, added at the end of the timeline for the whole junction,
  // then edited to each half and to each edge alone (Tangent Chain: each
  // rounds the whole junction).
  struct Case {
    std::string what;
    std::vector<std::string> edges;
  };
  std::vector<Case> cases = {{"the whole junction", all},
                             {"the half at x < 0", names_of(*before, left_edges)},
                             {"the half at x > 0", names_of(*before, right_edges)}};
  for (const int e : all_edges) {
    cases.push_back({"the edge " + before->edge_name(e) + " alone", {before->edge_name(e)}});
  }
  std::vector<double> adds;
  bool added = false;
  for (const Case& c : cases) {
    const std::string command =
        added ? std::string(R"({"cmd": "edit_feature", "uid": ")") + kFillet + R"(", "def": )" + fillet_def(c.edges) +
                    "}"
              : std::string(R"({"cmd": "add_feature", "uid": ")") + kFillet + R"(", "name": ")" + kFilletName +
                    R"(", "def": )" + fillet_def(c.edges) + "}";
    if (!run(*document, command)) {
      if (!added) {
        diagnose(*before);
        return 1;
      }
      continue;
    }
    added = true;
    const Outcome o = measure(*document, all_compound, all);
    print_outcome(o, c.what, base);
    check_outcome(o, c.what);
    if (!o.built) {
      continue;
    }
    const double gained = o.volume - base;
    adds.push_back(gained);
    // Material added, no more than a square of the radius's side along the
    // whole junction (the rounding's section is less than that where the
    // faces meet at a right angle or more).
    CHECK(gained > 0.0);
    CHECK(gained < kRadius * kRadius * length);
  }
  // Every pick rounds the whole junction: the same material each time.
  CHECK(adds.size() == cases.size());
  for (const double a : adds) {
    if (!adds.empty() && !agrees(a, adds.front())) {
      std::fprintf(stderr, "a pick adds %.6f, the whole junction %.6f\n", a, adds.front());
      ++failures;
    }
  }

  if (failures != 0 || probe) {
    diagnose(*before);
  }
  if (failures == 0) {
    std::puts("fillet cross boss reported: the junction rounded with 3 by every pick, one valid solid, no face "
              "beyond its edges");
  }
  return failures == 0 ? 0 : 1;
}
