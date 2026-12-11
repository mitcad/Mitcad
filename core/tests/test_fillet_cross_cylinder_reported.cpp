// SPDX-License-Identifier: MIT
// The rounding where a cross cylinder meets a rounded web, on the reporter's
// own design of GitHub mitcad/Mitcad#1421 (mitcad#4242, a follow-up of
// mitcad#4091), through the model and the real kernel: `github-1421/` under
// MITCAD_MITCAD_REPORTED (never committed), the design (SHA-256
// 12a9839d...) found by tests/fillet-cross-cylinder-reported-test.cmake and
// given as the first argument; skipped without it.
//
// The design: Body1 (F2.b0), two bosses of radius 20 about x = -30 and 30
// joined by a waisted web whose sides are arcs of radius 40 about
// (0, -51.96) and (0, 51.96) (Sketch1's c12 and c10, the web 23.9 wide at
// x = 0), all 30 high (Extrude1, F2), its top rim rounded 6 all round
// (Fillet1, F4, Tangent Chain), shelled 3 thick open at the bottom (Shell1,
// F3). A cylinder of radius 13 with a hole of radius 8 (Sketch2, Extrude3,
// F7) crosses the web along y about z = 17, so that its top touches the
// web's top plane and its bottom lies 4 above the web's bottom; its pieces
// outside the web (SplitBody1, F13) are joined to Body1 (Combine1, F8).
// Where such a stub meets the web, the junction is a curve on each side of
// the web (y > 0 beside c10, y < 0 beside c12): round under the cylinder
// on the web's side and up over the rounded rim to the point where the
// cylinder's top touches the web's flat top, where the curve's two ends
// meet. The design holds the reporter's rounding of that junction:
// Fillet2 (F14), radius 3 (d16), one edge picked beside c12, Tangent Chain.
//
// On the reporter's screen the rounding of such a junction ran a face on
// past its edge's end as a flap beside the web, a notch cut under it, while
// the other side of the cylinder came out right. Checked here, the radius
// 3 of the reporter's Fillet2 each time:
//   - the design as saved: Fillet2 built, Body1 one valid closed solid, its
//     rounding the whole junction on the side of its edge;
//   - Fillet2 edited to the junction's edges on either side alone and on
//     both sides: built, never refused; Body1 one valid closed solid that
//     gains material; the junction's edges all rounded away; on each side
//     the rounding's faces one connected strip along the junction, none
//     reaching farther from the junction's edges than a ball of the radius
//     can touch (no flap); the same material on either side (the design is
//     symmetric about y = 0, so a flap or notch on one side shows), both
//     sides together the sum of the two.
// On a failure (or with `--probe` after the design) the test prints its
// diagnosis: for each side the junction's edges with the angles between
// their faces at their vertices, the kernel's fillet alone and MitCad's
// fillet of them, each face made with its surface, area, reach and
// neighbours (with MITCAD_PROBE_OUT naming a folder, the bodies as .brep).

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
    std::fprintf(stderr, "test_fillet_cross_cylinder_reported.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;
// The reporter's Fillet2 (F14, its radius d16) and where it stands in the
// timeline: the tenth feature, after Combine1, before Sketch3, Extrude4
// (suppressed) and Extrude2 (the bosses' holes).
constexpr double kRadius = 3.0;
constexpr int kBeforeFillet = 9;
constexpr int kFeatures = 13;
const char* const kBody = "F2.b0";
const char* const kFillet = "F14";
const char* const kFilletName = "Fillet2";
// The cross cylinder's outer side, and the prefixes of the web's faces it
// meets: Extrude1's side and top, Fillet1's rounding of the rim.
const char* const kCylinder = "F7:side(c1)";
const char* const kWebFaces[] = {"F2:", "F4:"};
// (Where the cylinder meets the web's side square, the ball touches each
// face one radius from the edge; up on the rim, where the two faces turn
// towards each other, a little farther. A face run on past its edge's end
// reaches farther.)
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

bool web_face(const Shape& body, int face) {
  return std::any_of(std::begin(kWebFaces), std::end(kWebFaces),
                     [&](const char* prefix) { return named(body, face, prefix); });
}

// The junction's edges on one side: between the cross cylinder's outer side
// and a face of the web or its rounded rim; `side` +1 the side at y > 0
// (beside c10), -1 at y < 0 (beside c12).
std::vector<int> junction(const Shape& body, int side) {
  std::vector<int> out;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (BRep_Tool::Degenerated(body.edge(e))) {
      continue;
    }
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1]) {
      continue;
    }
    const bool a = named(body, faces[0], kCylinder);
    const bool b = named(body, faces[1], kCylinder);
    if (a == b || !web_face(body, a ? faces[1] : faces[0])) {
      continue;
    }
    if (middle_of(body.edge(e)).Y() * side <= 0.0) {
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

gp_Pnt centre_of(const TopoDS_Face& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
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
void print_kernel_alone(const Shape& body, const std::vector<int>& edges, const TopoDS_Shape& junction_edges,
                        const std::string& tag) {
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
    write_brep(maker.Shape(), tag + "-kernel");
  } catch (const Standard_Failure& failure) {
    std::printf("    kernel alone: %s\n", failure.what());
  }
}

// MitCad's fillet of the edges (the geometry library's, as Fillet2 calls
// it), printed: its validity, the material it adds, its notes and every
// face it makes.
void print_mitcad(const Shape& body, const std::vector<int>& edges, const TopoDS_Shape& junction_edges,
                  const std::string& tag) {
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
    write_brep(result->occt(), tag + "-mitcad");
  } catch (const std::exception& failure) {
    std::printf("    MitCad: %s\n", failure.what());
  }
}

// The diagnosis on the body before Fillet2: for each side the junction's
// edges, the kernel's fillet alone and MitCad's.
void diagnose(const Shape& before) {
  std::printf("diagnosis (radius %.1f):\n", kRadius);
  write_brep(before.occt(), "before");
  for (const int side : {1, -1}) {
    const std::vector<int> edges = junction(before, side);
    std::printf("  side %s: %zu edge(s)\n", side > 0 ? "y > 0" : "y < 0", edges.size());
    if (edges.empty()) {
      continue;
    }
    const TopoDS_Compound junction_edges = compound_of(before, edges);
    const std::string tag = side > 0 ? "side-plus" : "side-minus";
    print_junction(before, edges);
    print_kernel_alone(before, edges, junction_edges, tag);
    print_mitcad(before, edges, junction_edges, tag);
  }
}

// What one state of Fillet2 made of Body1.
struct Outcome {
  bool built = false;
  bool valid = false;
  bool closed = false;
  int solids = 0;
  double volume = 0.0;
  double reach = 0.0;
  // For each side (y > 0, y < 0): the rounding's faces and how many
  // connected strips they form.
  std::array<int, 2> faces{{0, 0}};
  std::array<int, 2> strips{{0, 0}};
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
// its rounding's faces against `junction_edges` (the junction's edges that
// Fillet2 rounds, in the body before it), and which of `rounded` (their
// names) are left in the body.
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
  }
  const auto body = document.body_shape(kBody);
  if (!body) {
    out.built = false;
    out.error += " (no Body1)";
    return out;
  }
  out.valid = BRepCheck_Analyzer(body->occt()).IsValid();
  out.closed = closed_shells(body->occt());
  out.solids = solids_of(body->occt());
  out.volume = mitcad::geometry::volume(*body);
  std::array<std::vector<int>, 2> made;
  const std::string prefix = std::string(kFillet) + ":";
  for (int f = 0; f < body->face_count(); ++f) {
    if (!named(*body, f, prefix)) {
      continue;
    }
    out.reach = std::max(out.reach, reach_of(body->face(f), junction_edges));
    made[centre_of(body->face(f)).Y() > 0.0 ? std::size_t{0} : std::size_t{1}].push_back(f);
  }
  for (std::size_t s = 0; s < 2; ++s) {
    out.faces[s] = static_cast<int>(made[s].size());
    out.strips[s] = strips_of(*body, made[s]);
  }
  for (int e = 0; e < body->edge_count(); ++e) {
    if (std::find(rounded.begin(), rounded.end(), body->edge_name(e)) != rounded.end()) {
      ++out.left;
    }
  }
  return out;
}

void print_outcome(const Outcome& o, const char* what, double base) {
  if (!o.built) {
    std::printf("%s: refused: %s\n", what, o.error.c_str());
    return;
  }
  std::printf("%s: %s, %s, %d solid(s), adds %.6f, faces y>0 %d (%d strip(s)), y<0 %d (%d strip(s)), reaches "
              "%.4f mm, %d junction edge(s) left\n",
              what, o.valid ? "valid" : "invalid", o.closed ? "closed" : "open", o.solids, o.volume - base,
              o.faces[0], o.strips[0], o.faces[1], o.strips[1], o.reach, o.left);
}

// The checks on one rounding: built (never refused), one valid closed
// solid gaining material, the junction's edges all rounded away, on each
// side rounded one connected strip of faces and none beyond the reach of
// the junction's edges.
void check_outcome(const Outcome& o, const char* what, bool plus, bool minus) {
  if (!o.built) {
    std::fprintf(stderr, "%s: Fillet2 is refused: %s\n", what, o.error.c_str());
    ++failures;
    return;
  }
  CHECK(o.valid);
  CHECK(o.closed);
  CHECK(o.solids == 1);
  CHECK(o.left == 0);
  CHECK((o.faces[0] > 0) == plus);
  CHECK((o.faces[1] > 0) == minus);
  CHECK(!plus || o.strips[0] == 1);
  CHECK(!minus || o.strips[1] == 1);
  if (!(o.reach <= kReach)) {
    std::fprintf(stderr, "%s: a face of the rounding reaches %.4f mm from the junction's edges (at most %.4f)\n",
                 what, o.reach, kReach);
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

std::string edit_command(const std::vector<std::string>& edges) {
  return std::string(R"({"cmd": "edit_feature", "uid": ")") + kFillet +
         R"(", "def": {"type": "fillet", "body": ")" + kBody + R"(", "edges": )" + quoted_list(edges) +
         R"(, "radius": 3}})";
}

std::vector<std::string> both(std::vector<std::string> a, const std::vector<std::string>& b) {
  a.insert(a.end(), b.begin(), b.end());
  return a;
}

// The material two roundings add agrees (the design's symmetry, or a sum).
bool agrees(double a, double b) { return std::abs(a - b) <= 1.0e-2 * std::max(std::abs(a), std::abs(b)) + 0.05; }

} // namespace

MITCAD_BUNDLED_TEST_ARGS(fillet_cross_cylinder_reported) {
  // (Found by tests/fillet-cross-cylinder-reported-test.cmake.)
  const std::filesystem::path design = argc > 1 ? std::filesystem::path(argv[1]) : std::filesystem::path();
  probe = argc > 2 && std::string(argv[2]) == "--probe";
  std::error_code missing;
  if (design.empty() || !std::filesystem::is_regular_file(design, missing)) {
    std::puts("fillet cross cylinder reported: skipped (no design given)");
    return 0;
  }
  const std::string text = read_text(design);
  for (const char* marker : {R"("name": "Fillet2")", R"("uid": "F14")", R"("name": "Combine1")"}) {
    if (!contains(text, marker)) {
      std::printf("fillet cross cylinder reported: skipped (%s holds no %s)\n", design.filename().string().c_str(),
                  marker);
      return 0;
    }
  }
  rust::Box<mitcad::Document> document = mitcad::load_document(text);
  if (!run(*document, R"({"cmd": "recompute"})")) {
    return 1;
  }

  // Body1 before Fillet2 (the marker before it): the junction on each side.
  if (!run(*document, R"({"cmd": "set_marker", "position": )" + std::to_string(kBeforeFillet) + "}")) {
    return 1;
  }
  const auto before = document->body_shape(kBody);
  CHECK(before != nullptr);
  if (!before) {
    return 1;
  }
  CHECK(BRepCheck_Analyzer(before->occt()).IsValid());
  bool rounded_already = false;
  for (int f = 0; f < before->face_count(); ++f) {
    rounded_already = rounded_already || named(*before, f, std::string(kFillet) + ":");
  }
  CHECK(!rounded_already);
  const std::vector<int> plus_edges = junction(*before, 1);
  const std::vector<int> minus_edges = junction(*before, -1);
  const std::vector<std::string> plus = names_of(*before, plus_edges);
  const std::vector<std::string> minus = names_of(*before, minus_edges);
  const double plus_length = length_of(*before, plus_edges);
  const double minus_length = length_of(*before, minus_edges);
  std::printf("the junction: %zu edge(s) at y > 0 (%.4f mm), %zu at y < 0 (%.4f mm)\n", plus.size(), plus_length,
              minus.size(), minus_length);
  CHECK(!plus.empty());
  CHECK(!minus.empty());
  CHECK(std::abs(plus_length - minus_length) <= 1.0e-3 * std::max(plus_length, minus_length));
  const TopoDS_Compound plus_compound = compound_of(*before, plus_edges);
  const TopoDS_Compound minus_compound = compound_of(*before, minus_edges);
  std::vector<int> all_edges = plus_edges;
  all_edges.insert(all_edges.end(), minus_edges.begin(), minus_edges.end());
  const TopoDS_Compound all_compound = compound_of(*before, all_edges);
  if (failures != 0 || plus.empty() || minus.empty()) {
    diagnose(*before);
    return 1;
  }

  // The reporter's edge (in Fillet2 as saved): one of the junction's at
  // y < 0, beside c12.
  const std::string saved_edge = "E{F2:side(c12[c8,c1])|F7:side(c1)#2}#0";
  const bool saved_minus = std::find(minus.begin(), minus.end(), saved_edge) != minus.end();
  if (!saved_minus) {
    std::fprintf(stderr, "the saved Fillet2's edge %s is not among the junction's edges at y < 0\n",
                 saved_edge.c_str());
    ++failures;
  }

  // Body1 without Fillet2 at the end of the timeline: what the roundings
  // add to.
  if (!run(*document, R"({"cmd": "set_marker", "position": )" + std::to_string(kFeatures) + "}") ||
      !run(*document, std::string(R"({"cmd": "suppress_feature", "uid": ")") + kFillet + "\"}")) {
    return 1;
  }
  const auto base_body = document->body_shape(kBody);
  CHECK(base_body != nullptr);
  const double base = base_body ? mitcad::geometry::volume(*base_body) : 0.0;
  if (!run(*document,
           std::string(R"({"cmd": "suppress_feature", "uid": ")") + kFillet + R"(", "suppressed": false})")) {
    return 1;
  }

  // The design as saved: the reporter's Fillet2, rounding the whole
  // junction at y < 0 (Tangent Chain).
  const Outcome saved = measure(*document, minus_compound, minus);
  print_outcome(saved, "as saved (one edge at y < 0, Tangent Chain)", base);
  check_outcome(saved, "as saved", false, true);
  CHECK(saved.volume - base > 0.0);

  // Fillet2 edited to either side's junction alone and to both.
  struct Case {
    const char* what;
    std::vector<std::string> edges;
    const TopoDS_Compound* reach_from;
    bool plus;
    bool minus;
  };
  const Case cases[] = {{"the junction at y > 0", plus, &plus_compound, true, false},
                        {"the junction at y < 0", minus, &minus_compound, false, true},
                        {"the junction on both sides", both(plus, minus), &all_compound, true, true}};
  std::vector<double> adds;
  for (const Case& c : cases) {
    if (!run(*document, edit_command(c.edges))) {
      adds.push_back(0.0);
      continue;
    }
    const Outcome o = measure(*document, *c.reach_from, c.edges);
    print_outcome(o, c.what, base);
    check_outcome(o, c.what, c.plus, c.minus);
    const double added = o.built ? o.volume - base : 0.0;
    adds.push_back(added);
    // Material added, no more than a square of the radius's side along
    // the whole junction rounded (the rounding's section is less than that
    // where the faces meet at a right angle or more).
    const double length = (c.plus ? plus_length : 0.0) + (c.minus ? minus_length : 0.0);
    CHECK(added > 0.0);
    CHECK(added < 2.0 * kRadius * kRadius * length);
  }
  // The same material on either side (the design is symmetric about
  // y = 0), both sides the sum of the two, and the saved rounding of one
  // edge the whole junction on its side.
  CHECK(adds.size() == 3);
  if (adds.size() == 3) {
    CHECK(agrees(adds[0], adds[1]));
    CHECK(agrees(adds[2], adds[0] + adds[1]));
    CHECK(agrees(saved.volume - base, adds[1]));
  }

  if (failures != 0 || probe) {
    diagnose(*before);
  }
  if (failures == 0) {
    std::puts("fillet cross cylinder reported: the junction rounded with 3 on either side and on both, one valid "
              "solid, no face beyond its edges");
  }
  return failures == 0 ? 0 : 1;
}
