// SPDX-License-Identifier: MIT
// The 2 mm rounding where a rib's top meets the cylindrical hub, on either
// side of the XZ plane, on the reporter's design of MitCad Cloud report
// #2191 (mitcad#5706), through the model and the real kernel:
// `cloud-2191/` under MITCAD_MITCAD_REPORTED (never committed), the design
// (SHA-256 b97d2b8d..., or the report's archive cf4e206c...) found by
// tests/fillet-rib-hub-reported-test.cmake and given as the first argument;
// skipped without it.
//
// The design: Body1 (F4.b0), a yoke drawn on XZ (Extrude1, F4: legs down to
// z = -40, its top the arc c3 of radius 24 about the y axis), extruded 10
// either way of the XZ plane and drafted (Draft1), a slot cut through its
// top 6.295 either way of the plane (Extrude2, F21, drafted by Draft2), so
// that the top stands as a rib on either side of the slot; the hub, a
// cylinder of radius 13 about z (Extrude3, F23), joined through it; the
// bore and the opening under the arc cut (Extrude4, Extrude5); then the
// roundings Fillet1 to Fillet7 (F26 to F31, F39), each 2 mm or a full
// round. Where a rib's top (the arc's face, F4:side(c3...)) meets the hub
// (F23:side(c3)) there is a junction on each side of the plane (y > 0 and
// y < 0) on each side of the hub (x > 0 and x < 0). The design ends at
// the reporter's Fillet8 (F43), 2 mm (d20), one edge of such a junction
// picked; the panel's Fillet with the same values on the junction across
// the XZ plane (the same x side, the other y side) was refused on the
// reporter's screen in 0.93.0 ("the fillet is wider than the face beside
// its edge ... (and 1 more such face)").
//
// Checked, the radius 2 of Fillet8 each time, a junction's edge picked as
// the panel picks it (one edge, Tangent Chain, Rolling Ball):
//   - the design as saved: Fillet8 built, Body1 valid and closed, the
//     junction on its side rounded away;
//   - after it, a Fillet of the junction across the plane, previewed and
//     added: preview and commit agree, both built; the design written and
//     opened again keeps both;
//   - with the marker after Fillet7: Fillet8 edited to the junction across
//     the plane alone, then a Fillet of the saved pick's junction after it
//     (the other order), previewed and added, reopened;
//   - each time Body1 valid and closed with as many solids as before, the
//     junction's edges on the rounded side all gone, material added (no
//     more than a square of the radius along the junction); the two orders
//     the same material; and where Body1 before Fillet8 agrees with its
//     reflection about the XZ plane in a box round each junction (the
//     earlier roundings alike on both sides), the rounded sides agree with
//     each other's reflection there too (volume and centre of the section).
// On a failure (or with `--probe` after the design) the test prints its
// diagnosis: the earlier roundings' faces by quarter (x and y side), for
// each junction its edges, the faces at their vertices, the faces beside
// the pick with their edges' distances from it, the kernel's fillet alone
// of the pick (its contours, the status of each) and MitCad's, and the
// sections across the plane (with MITCAD_PROBE_OUT naming a folder, the
// bodies as .brep).

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <limits>
#include <string>
#include <system_error>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Curve.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeFix_Edge.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>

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
    std::fprintf(stderr, "test_fillet_rib_hub_reported.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The reporter's Fillet8 (F43, radius d20 = 2) and where it stands in the
// timeline: the eighteenth and last feature, after Fillet7 (F39).
constexpr double kRadius = 2.0;
constexpr int kBeforeFillet8 = 17;
constexpr int kFeatures = 18;
const char* const kBody = "F4.b0";
const char* const kFillet8 = "F43";
// The Fillet this test adds after Fillet8 (the junction left).
const char* const kAdded = "F5706";
// Fillet8's edge as saved: on one junction between the hub and a rib's top.
const char* const kSavedEdge = "E{F23:side(c3)#0|F4:side(c3[c10,c13])#1#1}#0";
// The hub's outer side and the rib's top (the arc's face), the two faces of
// a junction's edges.
const char* const kHub = "F23:side(c3)";
const char* const kRibTop = "F4:side(c3[c10,c13])";
// The roundings before Fillet8, for the diagnosis.
const char* const kEarlier[][2] = {{"F26:", "Fillet1"}, {"F27:", "Fillet2"}, {"F28:", "Fillet3"},
                                   {"F29:", "Fillet4"}, {"F30:", "Fillet5"}, {"F31:", "Fillet6"},
                                   {"F39:", "Fillet7"}};
// How far round a junction's edges the sections across the plane reach.
constexpr double kSectionMargin = 3.0 * kRadius;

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

// The timeline's entry of the feature whose uid is `uid`, or empty.
std::string timeline_entry(const mitcad::Document& document, const std::string& uid) {
  const std::string timeline(document.query(R"({"query": "timeline"})"));
  const std::size_t at = timeline.find("\"uid\":\"" + uid + "\"");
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

std::string error_of(const std::string& entry) {
  const std::string error = string_field(entry, "error");
  return error.empty() ? entry : error;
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

bool set_marker(mitcad::Document& document, int position) {
  return run(document, R"({"cmd": "set_marker", "position": )" + std::to_string(position) + "}");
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
  if (face < 0) {
    return false;
  }
  const NameList& names = body.face_names(face);
  return std::any_of(names.begin(), names.end(), [&](const std::string& n) { return starts_with(n, prefix); });
}

std::string first_name(const Shape& body, int face) {
  if (face < 0) {
    return "(none)";
  }
  const NameList& names = body.face_names(face);
  return names.empty() ? std::string("(unnamed)") : names.front();
}

gp_Pnt middle_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

gp_Pnt mirrored(const gp_Pnt& p) { return gp_Pnt(p.X(), -p.Y(), p.Z()); }

double length_of(const TopoDS_Shape& edge) {
  GProp_GProps props;
  BRepGProp::LinearProperties(edge, props);
  return props.Mass();
}

// A side of the XZ plane on one side of the hub: the signs of x and y.
struct Side {
  int x = 0;
  int y = 0;
};

std::string side_text(const Side& side) {
  return std::string(side.x > 0 ? "x > 0" : "x < 0") + ", " + (side.y > 0 ? "y > 0" : "y < 0");
}

// Whether edge `e` lies between the hub's side and a rib's top.
bool junction_edge(const Shape& body, int e) {
  if (BRep_Tool::Degenerated(body.edge(e))) {
    return false;
  }
  const std::array<int, 2> faces = body.edge_faces(e);
  if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1]) {
    return false;
  }
  return (named(body, faces[0], kHub) && named(body, faces[1], kRibTop)) ||
         (named(body, faces[1], kHub) && named(body, faces[0], kRibTop));
}

// The junction's edges on one side.
std::vector<int> junction(const Shape& body, const Side& side) {
  std::vector<int> out;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (!junction_edge(body, e)) {
      continue;
    }
    const gp_Pnt middle = middle_of(body.edge(e));
    if (middle.X() * side.x > 0.0 && middle.Y() * side.y > 0.0) {
      out.push_back(e);
    }
  }
  return out;
}

// The junction edge whose middle lies nearest `point` (-1 without one),
// that distance in `distance`.
int nearest_junction_edge(const Shape& body, const gp_Pnt& point, double& distance) {
  int best = -1;
  distance = std::numeric_limits<double>::infinity();
  for (int e = 0; e < body.edge_count(); ++e) {
    if (!junction_edge(body, e)) {
      continue;
    }
    const double d = middle_of(body.edge(e)).Distance(point);
    if (d < distance) {
      distance = d;
      best = e;
    }
  }
  return best;
}

double distance_between(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  try {
    BRepExtrema_DistShapeShape between(a, b);
    return between.IsDone() ? between.Value() : -1.0;
  } catch (const Standard_Failure&) {
    return -1.0;
  }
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

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

gp_Pnt centre_of_face(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

// A box round a junction's edges (their bounds grown by kSectionMargin) and
// its reflection about the XZ plane.
struct Box {
  gp_Pnt low;
  gp_Pnt high;
  bool empty = true;
};

Box box_round(const Shape& body, const std::vector<int>& edges) {
  Bnd_Box bounds;
  for (const int e : edges) {
    BRepBndLib::Add(body.edge(e), bounds);
  }
  Box out;
  if (bounds.IsVoid()) {
    return out;
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  bounds.Get(x0, y0, z0, x1, y1, z1);
  out.low = gp_Pnt(x0 - kSectionMargin, y0 - kSectionMargin, z0 - kSectionMargin);
  out.high = gp_Pnt(x1 + kSectionMargin, y1 + kSectionMargin, z1 + kSectionMargin);
  out.empty = false;
  return out;
}

Box mirrored(const Box& box) {
  Box out = box;
  out.low.SetY(-box.high.Y());
  out.high.SetY(-box.low.Y());
  return out;
}

// The part of a body inside a box: its volume and centre.
struct Section {
  bool made = false;
  double volume = 0.0;
  gp_Pnt centre;
};

Section section_of(const TopoDS_Shape& body, const Box& box, const std::string& tag) {
  Section out;
  if (box.empty) {
    return out;
  }
  try {
    const TopoDS_Shape cube = BRepPrimAPI_MakeBox(box.low, box.high).Shape();
    BRepAlgoAPI_Common common(body, cube);
    if (!common.IsDone()) {
      return out;
    }
    GProp_GProps props;
    BRepGProp::VolumeProperties(common.Shape(), props);
    out.made = true;
    out.volume = props.Mass();
    out.centre = props.CentreOfMass();
    if (probe && !tag.empty()) {
      write_brep(common.Shape(), tag);
    }
  } catch (const Standard_Failure&) {
    out.made = false;
  }
  return out;
}

// Two sections agree under the reflection about the XZ plane: the same
// volume and mirrored centres, within modelling tolerance.
bool mirror_agrees(const Section& a, const Section& b) {
  if (!a.made || !b.made) {
    return false;
  }
  const double volume = std::max(std::abs(a.volume), std::abs(b.volume));
  return std::abs(a.volume - b.volume) <= 1.0e-3 * volume + 1.0e-3 && a.centre.Distance(mirrored(b.centre)) <= 1.0e-2;
}

// What a rounding changed on a body, for the record: the volume it filled and
// the volume it took away, each with its centre, from fuzzy booleans of the
// body after and before it (a body built on the chains turned has its faces
// rebuilt on the same surfaces, which a boolean without a fuzzy value takes
// for other faces), integrated to a relative error of 1e-6.
struct Change {
  bool made = false;
  double filled = 0.0;
  gp_Pnt filled_at;
  double taken = 0.0;
  gp_Pnt taken_at;
};

double precise_volume(const TopoDS_Shape& shape, gp_Pnt& centre) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1.0e-6);
  const double mass = props.Mass();
  centre = std::abs(mass) > 1.0e-12 ? props.CentreOfMass() : gp_Pnt();
  return mass;
}

// `from` less `less`, the boolean with a fuzzy value of 1e-5.
bool fuzzy_cut(const TopoDS_Shape& from, const TopoDS_Shape& less, TopoDS_Shape& result) {
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(from);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(less);
  BRepAlgoAPI_Cut cut;
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  cut.SetFuzzyValue(1.0e-5);
  cut.Build();
  if (!cut.IsDone()) {
    return false;
  }
  result = cut.Shape();
  return true;
}

Change change_of(const TopoDS_Shape& before, const TopoDS_Shape& after) {
  Change out;
  try {
    TopoDS_Shape filled;
    TopoDS_Shape taken;
    if (!fuzzy_cut(after, before, filled) || !fuzzy_cut(before, after, taken)) {
      return out;
    }
    out.filled = precise_volume(filled, out.filled_at);
    out.taken = precise_volume(taken, out.taken_at);
    out.made = true;
  } catch (const Standard_Failure&) {
    out.made = false;
  }
  return out;
}

void print_change(const char* what, const Change& c) {
  if (!c.made) {
    std::printf("  %s: the change not measured (a boolean failed)\n", what);
    return;
  }
  std::printf("  %s: fills %.6f at (%.4f, %.4f, %.4f), takes away %.6f at (%.4f, %.4f, %.4f), net %.6f\n", what,
              c.filled, c.filled_at.X(), c.filled_at.Y(), c.filled_at.Z(), c.taken, c.taken_at.X(), c.taken_at.Y(),
              c.taken_at.Z(), c.filled - c.taken);
}

// A rounding's own faces on a body (those named by its feature, `prefix`
// such as "F43:"), on one side of the XZ plane: their area, integrated to a
// relative error of 1e-7, and the area's centre, with each face's for the
// record. The mirror image of a rounding is judged by these: they belong to
// the rounding alone, while the difference of two whole-body volumes carries
// the integration error of every face of the body, and a boolean between a
// body and one built on its chains turned matches faces only fuzzily.
struct Rounding {
  int faces = 0;
  double area = 0.0;
  gp_Pnt centre;
  std::vector<std::pair<double, gp_Pnt>> each;
};

Rounding rounding_of(const Shape& body, const std::string& prefix, bool positive_y) {
  Rounding out;
  gp_XYZ moment(0.0, 0.0, 0.0);
  for (int f = 0; f < body.face_count(); ++f) {
    if (!named(body, f, prefix)) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body.face(f), props, 1.0e-7);
    const double area = props.Mass();
    if (area <= 0.0) {
      continue;
    }
    const gp_Pnt c = props.CentreOfMass();
    if ((c.Y() > 0.0) != positive_y) {
      continue;
    }
    ++out.faces;
    out.area += area;
    moment += area * c.XYZ();
    out.each.emplace_back(area, c);
  }
  if (out.area > 0.0) {
    out.centre = gp_Pnt(moment / out.area);
  }
  std::sort(out.each.begin(), out.each.end(),
            [](const std::pair<double, gp_Pnt>& a, const std::pair<double, gp_Pnt>& b) { return a.first > b.first; });
  return out;
}

void print_rounding(const char* what, const Rounding& r) {
  std::printf("  %s: %d face(s), area %.6f at (%.4f, %.4f, %.4f)\n", what, r.faces, r.area, r.centre.X(),
              r.centre.Y(), r.centre.Z());
  for (const auto& face : r.each) {
    std::printf("    face area %.6f at (%.4f, %.4f, %.4f)\n", face.first, face.second.X(), face.second.Y(),
                face.second.Z());
  }
}

// Two roundings agree under the reflection about the XZ plane: the same area
// of their faces, its centre mirrored.
bool roundings_mirror(const Rounding& a, const Rounding& b) {
  if (a.faces == 0 || b.faces == 0) {
    return false;
  }
  return std::abs(a.area - b.area) <= 1.0e-3 * std::max(a.area, b.area) + 1.0e-4 &&
         a.centre.Distance(mirrored(b.centre)) <= 1.0e-2;
}

// How far faces are from their reflection about the XZ plane: points sampled
// on the faces of `from` inside `box` (those named with `prefix`, or all where
// it is empty; a 5 x 5 grid in each face's parameter range, the points inside
// the face), mirrored, and their distance to the faces of `to` near the
// mirrored box. The largest distance, where it is and on which face.
struct Deviation {
  int points = 0;
  double most = 0.0;
  gp_Pnt at;
  std::string face;
};

// Points closer than this to their reflection count as mirror-equal: well
// below the 0.1 % a rounding's mirror image is compared with, above the
// tolerance of the input's vertices (about 1e-5 mm here).
constexpr double kMirrorTolerance = 1.0e-4;

// A rounding is the other side's reflection when its faces lie on the other
// side's rounded body, mirrored, within this: the geometric tolerance MitCad
// uses by default (0.01 mm), well above the kernel's approximation of a
// rounding's surfaces (a few micrometres at a corner patch), well below any
// difference of shape a 2 mm rounding could show. How the kernel splits the
// rounding into faces near a tangent end may differ between the sides; that
// changes the faces' areas, not the body's shape, so the areas are printed
// for the record only.
constexpr double kResultMirrorTolerance = 1.0e-2;

Bnd_Box bounds_of(const Box& box) {
  Bnd_Box out;
  out.Update(box.low.X(), box.low.Y(), box.low.Z(), box.high.X(), box.high.Y(), box.high.Z());
  return out;
}

Deviation mirror_deviation(const Shape& from, const Box& box, const std::string& prefix, const Shape& to) {
  Deviation out;
  if (box.empty) {
    return out;
  }
  const Bnd_Box within = bounds_of(box);
  Bnd_Box around = bounds_of(mirrored(box));
  around.Enlarge(kRadius);
  TopoDS_Compound targets;
  BRep_Builder builder;
  builder.MakeCompound(targets);
  for (int f = 0; f < to.face_count(); ++f) {
    Bnd_Box face_bounds;
    BRepBndLib::Add(to.face(f), face_bounds);
    if (!face_bounds.IsOut(around)) {
      builder.Add(targets, to.face(f));
    }
  }
  try {
    BRepExtrema_DistShapeShape distance;
    distance.LoadS2(targets);
    constexpr int kGrid = 5;
    for (int f = 0; f < from.face_count(); ++f) {
      if (!prefix.empty() && !named(from, f, prefix)) {
        continue;
      }
      const TopoDS_Face& face = from.face(f);
      Bnd_Box face_bounds;
      BRepBndLib::Add(face, face_bounds);
      if (face_bounds.IsOut(within)) {
        continue;
      }
      const BRepAdaptor_Surface surface(face);
      double u0 = 0.0;
      double u1 = 0.0;
      double v0 = 0.0;
      double v1 = 0.0;
      BRepTools::UVBounds(face, u0, u1, v0, v1);
      for (int i = 0; i < kGrid; ++i) {
        for (int j = 0; j < kGrid; ++j) {
          const gp_Pnt2d uv(u0 + (u1 - u0) * (i + 0.5) / kGrid, v0 + (v1 - v0) * (j + 0.5) / kGrid);
          const BRepClass_FaceClassifier inside(face, uv, Precision::PConfusion());
          if (inside.State() != TopAbs_IN) {
            continue;
          }
          const gp_Pnt p = surface.Value(uv.X(), uv.Y());
          if (within.IsOut(p)) {
            continue;
          }
          distance.LoadS1(BRepBuilderAPI_MakeVertex(mirrored(p)).Vertex());
          if (!distance.Perform() || distance.NbSolution() == 0) {
            continue;
          }
          ++out.points;
          if (distance.Value() > out.most) {
            out.most = distance.Value();
            out.at = p;
            out.face = first_name(from, f);
          }
        }
      }
    }
  } catch (const Standard_Failure& failure) {
    std::printf("  (the mirror distance not measured: %s)\n", failure.what());
  }
  return out;
}

void print_deviation(const char* what, const Deviation& d) {
  std::printf("  %s: %d point(s), the farthest %.6f mm from the reflection at (%.4f, %.4f, %.4f) on %s\n", what,
              d.points, d.most, d.at.X(), d.at.Y(), d.at.Z(), d.face.empty() ? "(none)" : d.face.c_str());
}

void print_sections(const char* what, const Section& a, const Section& b) {
  std::printf("  %s: %s %.6f at (%.4f, %.4f, %.4f), across the plane %s %.6f at (%.4f, %.4f, %.4f): %s\n", what,
              a.made ? "section" : "no section", a.volume, a.centre.X(), a.centre.Y(), a.centre.Z(),
              b.made ? "section" : "no section", b.volume, b.centre.X(), b.centre.Y(), b.centre.Z(),
              mirror_agrees(a, b) ? "they agree mirrored" : "they differ");
}

// What a state of the design made of Body1.
struct Outcome {
  bool built = false;
  bool valid = false;
  bool closed = false;
  int solids = 0;
  double volume = 0.0;
  // Junction edges left on each rounded side.
  int left = 0;
  std::string error;
};

Outcome measure(const mitcad::Document& document, const std::vector<std::string>& uids,
                const std::vector<Side>& rounded) {
  Outcome out;
  out.built = true;
  for (const std::string& uid : uids) {
    const std::string entry = timeline_entry(document, uid);
    if (!built(entry)) {
      out.built = false;
      out.error += (out.error.empty() ? "" : "; ") + uid + ": " + error_of(entry);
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
  for (const Side& side : rounded) {
    out.left += static_cast<int>(junction(*body, side).size());
  }
  return out;
}

void print_outcome(const Outcome& o, const char* what, double base) {
  if (!o.built) {
    std::printf("%s: refused: %s\n", what, o.error.c_str());
    return;
  }
  std::printf("%s: %s, %s, %d solid(s), adds %.6f, %d junction edge(s) left on the rounded side(s)\n", what,
              o.valid ? "valid" : "invalid", o.closed ? "closed" : "open", o.solids, o.volume - base, o.left);
}

// The checks on a rounding: built (never refused), Body1 valid and closed
// with its solids, the junctions rounded away, material added within a
// square of the radius along the junctions.
void check_outcome(const Outcome& o, const char* what, int solids, double base, double length) {
  if (!o.built) {
    std::fprintf(stderr, "%s: the rounding is refused: %s\n", what, o.error.c_str());
    ++failures;
    return;
  }
  CHECK(o.valid);
  CHECK(o.closed);
  CHECK(o.solids == solids);
  CHECK(o.left == 0);
  const double added = o.volume - base;
  CHECK(added > 0.0);
  CHECK(added < 2.0 * kRadius * kRadius * length);
}

std::string quoted(const std::string& name) {
  std::string out = "\"";
  for (const char c : name) {
    if (c == '"' || c == '\\') {
      out += '\\';
    }
    out += c;
  }
  return out + "\"";
}

// The panel's Fillet of one picked edge: Constant, 2 mm, Tangent (G1),
// weight 1, Tangent Chain, Rolling Ball (its short form, as
// app/commands/FilletCommands.cpp sends it).
// The preview of an add_feature takes no uid (the panel previews the
// definition alone); the commit gives the new feature its uid.
std::string add_command(const std::string& edge, bool with_uid = true) {
  return std::string(R"({"cmd": "add_feature", )") + (with_uid ? std::string(R"("uid": ")") + kAdded + "\", " : "") +
         R"("def": {"type": "fillet", "body": ")" + kBody + R"(", "edges": [)" + quoted(edge) + R"(], "radius": 2}})";
}

std::string edit_command(const std::string& edge) {
  return std::string(R"({"cmd": "edit_feature", "uid": ")") + kFillet8 + R"(", "def": {"type": "fillet", "body": ")" +
         kBody + R"(", "edges": [)" + quoted(edge) + R"(], "radius": "d20"}})";
}

rust::Box<mitcad::Document> opened(const std::string& text) {
  rust::Box<mitcad::Document> document = mitcad::load_document(text);
  run(*document, R"({"cmd": "recompute"})");
  return document;
}

// The command previewed, then committed; preview and commit agree (both
// built with the same body, or both refused). Whether the preview built.
bool previewed_and_committed(mitcad::Document& document, const std::string& previewed, const std::string& command,
                             const char* what) {
  std::string preview;
  std::string preview_error;
  try {
    preview = std::string(document.preview(previewed));
  } catch (const rust::Error& error) {
    preview_error = error.what();
  }
  const bool preview_ok = preview_error.empty() && contains(preview, R"("status":"ok")");
  if (preview_error.empty() && !preview_ok) {
    preview_error = error_of(preview);
  }
  double preview_volume = -1.0;
  if (preview_ok) {
    const auto shape = document.preview_body_shape(kBody);
    CHECK(shape != nullptr);
    if (shape) {
      preview_volume = mitcad::geometry::volume(*shape);
    }
  }
  document.clear_preview();
  if (!run(document, command)) {
    return preview_ok;
  }
  const std::string entry = timeline_entry(document, kAdded);
  const bool commit_ok = built(entry);
  const auto body = document.body_shape(kBody);
  const double volume = body ? mitcad::geometry::volume(*body) : -1.0;
  std::printf("%s: preview %s, commit %s\n", what,
              preview_ok ? ("built " + std::to_string(preview_volume)).c_str()
                         : ("refused: " + preview_error).c_str(),
              commit_ok ? ("built " + std::to_string(volume)).c_str() : ("refused: " + error_of(entry)).c_str());
  if (preview_ok != commit_ok) {
    std::fprintf(stderr, "%s: the preview and the commit disagree\n", what);
    ++failures;
  }
  if (preview_ok && commit_ok) {
    CHECK(std::abs(volume - preview_volume) <= 1.0e-6 * std::max(1.0, volume));
  }
  return preview_ok;
}

// The design written and opened again: the features built, Body1 as it was.
void check_reopened(const mitcad::Document& document, const std::vector<std::string>& uids, const char* what) {
  const auto body = document.body_shape(kBody);
  const double volume = body ? mitcad::geometry::volume(*body) : -1.0;
  rust::Box<mitcad::Document> again = opened(std::string(document.to_json()));
  bool all = true;
  for (const std::string& uid : uids) {
    const std::string entry = timeline_entry(*again, uid);
    if (!built(entry)) {
      std::fprintf(stderr, "%s, reopened: %s is not built: %s\n", what, uid.c_str(), error_of(entry).c_str());
      ++failures;
      all = false;
    }
  }
  const auto reopened = again->body_shape(kBody);
  CHECK(reopened != nullptr);
  if (reopened && all) {
    const double after = mitcad::geometry::volume(*reopened);
    std::printf("%s, reopened: built, Body1 %.6f (before %.6f)\n", what, after, volume);
    CHECK(std::abs(after - volume) <= 1.0e-6 * std::max(1.0, volume));
    CHECK(BRepCheck_Analyzer(reopened->occt()).IsValid());
  }
}

// ---- The diagnosis ----

// The earlier roundings' faces: their area in each quarter (x and y side).
void print_earlier(const Shape& body) {
  std::printf("  earlier roundings, face area by quarter (x>0 y>0, x>0 y<0, x<0 y>0, x<0 y<0):\n");
  for (const auto& feature : kEarlier) {
    std::array<double, 4> area{{0.0, 0.0, 0.0, 0.0}};
    std::array<int, 4> count{{0, 0, 0, 0}};
    for (int f = 0; f < body.face_count(); ++f) {
      if (!named(body, f, feature[0])) {
        continue;
      }
      const gp_Pnt c = centre_of_face(body.face(f));
      const std::size_t q = (c.X() > 0.0 ? 0U : 2U) + (c.Y() > 0.0 ? 0U : 1U);
      area[q] += area_of(body.face(f));
      ++count[q];
    }
    std::printf("    %s (%s): %.4f (%d), %.4f (%d), %.4f (%d), %.4f (%d)\n", feature[1], feature[0], area[0],
                count[0], area[1], count[1], area[2], count[2], area[3], count[3]);
  }
}

// The faces at a vertex of `body`, by name.
std::string faces_at(const Shape& body, const TopoDS_Vertex& vertex) {
  const int v = body.vertex_index(vertex);
  if (v < 0) {
    return " ?";
  }
  std::string out;
  for (const int f : body.vertex_faces(v)) {
    out += " " + first_name(body, f);
  }
  return out;
}

void print_junction(const Shape& body, const std::vector<int>& edges) {
  for (const int e : edges) {
    const TopoDS_Edge& edge = body.edge(e);
    const std::array<int, 2> faces = body.edge_faces(e);
    const gp_Pnt m = middle_of(edge);
    std::printf("    edge %d %s, length %.4f, middle (%.4f, %.4f, %.4f), tolerance %.2g, between %s and %s\n", e,
                body.edge_name(e).c_str(), length_of(edge), m.X(), m.Y(), m.Z(), BRep_Tool::Tolerance(edge),
                first_name(body, faces[0]).c_str(), first_name(body, faces[1]).c_str());
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    for (const TopoDS_Vertex& v : {first, last}) {
      if (v.IsNull()) {
        continue;
      }
      const gp_Pnt p = BRep_Tool::Pnt(v);
      std::printf("      vertex (%.4f, %.4f, %.4f), tolerance %.2g, faces:%s\n", p.X(), p.Y(), p.Z(),
                  BRep_Tool::Tolerance(v), faces_at(body, v).c_str());
    }
  }
}

// The faces beside the pick: each with its edges and their distance from
// the pick (a far edge within the rounding's reach makes the face narrow).
void print_beside(const Shape& body, int pick) {
  const std::array<int, 2> faces = body.edge_faces(pick);
  for (const int f : faces) {
    if (f < 0) {
      continue;
    }
    const TopoDS_Face& face = body.face(f);
    std::printf("    beside: face %d %s, %s, area %.4f\n", f, first_name(body, f).c_str(), surface_type(face),
                area_of(face));
    for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
      const int e = body.edge_index(x.Current());
      if (e < 0 || e == pick || BRep_Tool::Degenerated(TopoDS::Edge(x.Current()))) {
        continue;
      }
      const std::array<int, 2> across = body.edge_faces(e);
      const int other = across[0] == f ? across[1] : across[0];
      std::printf("      edge %d %s, length %.4f, %.4f from the pick, to %s\n", e, body.edge_name(e).c_str(),
                  length_of(x.Current()), distance_between(x.Current(), body.edge(pick)),
                  first_name(body, other).c_str());
    }
  }
}

// The kernel's fillet alone of the pick: its contours (the tangent chain
// it propagates), each one's edges and status.
void print_kernel_alone(const Shape& body, int pick, const std::string& tag) {
  try {
    BRepFilletAPI_MakeFillet maker(body.occt());
    maker.Add(kRadius, body.edge(pick));
    for (int c = 1; c <= maker.NbContours(); ++c) {
      std::printf("    kernel contour %d: %d edge(s):", c, maker.NbEdges(c));
      for (int i = 1; i <= maker.NbEdges(c); ++i) {
        const int e = body.edge_index(maker.Edge(c, i));
        std::printf(" %s", e >= 0 ? body.edge_name(e).c_str() : "?");
      }
      std::printf("\n");
    }
    maker.Build();
    if (!maker.IsDone()) {
      std::printf("    kernel alone: not done; %d faulty contour(s), %d faulty vertex(es), %s\n",
                  maker.NbFaultyContours(), maker.NbFaultyVertices(),
                  maker.HasResult() ? "a partial result" : "no partial result");
      for (int c = 1; c <= maker.NbContours(); ++c) {
        std::printf("      contour %d: status %d, %d computed surface(s)\n", c, static_cast<int>(maker.StripeStatus(c)),
                    maker.NbComputedSurfaces(c));
      }
      return;
    }
    GProp_GProps before;
    BRepGProp::VolumeProperties(body.occt(), before);
    GProp_GProps after;
    BRepGProp::VolumeProperties(maker.Shape(), after);
    std::printf("    kernel alone: %s, %d solid(s), adds %.6f\n",
                BRepCheck_Analyzer(maker.Shape()).IsValid() ? "valid" : "invalid", solids_of(maker.Shape()),
                after.Mass() - before.Mass());
    write_brep(maker.Shape(), tag + "-kernel");
  } catch (const Standard_Failure& failure) {
    std::printf("    kernel alone: %s\n", failure.what());
  }
}

// The edge of `shape` whose middle lies nearest `point` (null without one).
TopoDS_Edge nearest_edge(const TopoDS_Shape& shape, const gp_Pnt& point, double& distance) {
  TopoDS_Edge best;
  distance = std::numeric_limits<double>::infinity();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const double d = middle_of(edge).Distance(point);
    if (d < distance) {
      distance = d;
      best = edge;
    }
  }
  return best;
}

// One kernel fillet of `edge` on `shape` at `radius`, in words: built
// (valid or not) or where it stopped (the stripe's status, the failure's
// kind, the computed surfaces), and the spine's first edge and ends.
std::string kernel_try(const TopoDS_Shape& shape, const TopoDS_Edge& edge, double radius) {
  char text[512];
  try {
    BRepFilletAPI_MakeFillet maker(shape);
    maker.Add(radius, edge);
    if (maker.NbContours() < 1) {
      return "no contour";
    }
    const gp_Pnt first = BRep_Tool::Pnt(maker.FirstVertex(1));
    const gp_Pnt last = BRep_Tool::Pnt(maker.LastVertex(1));
    const gp_Pnt start = middle_of(maker.Edge(1, 1));
    maker.Build();
    std::string outcome;
    if (maker.IsDone()) {
      outcome = BRepCheck_Analyzer(maker.Shape()).IsValid() ? "built, valid" : "built, invalid";
    } else {
      std::snprintf(text, sizeof text, "not done (status %d, failure kind %d, failed contour %d, %d surface(s))",
                    static_cast<int>(maker.StripeStatus(1)), static_cast<int>(maker.Failure()),
                    maker.FailedContour(), maker.NbComputedSurfaces(1));
      outcome = text;
    }
    std::snprintf(text, sizeof text,
                  "%s; %d edge(s), the spine from (%.4f, %.4f, %.4f) to (%.4f, %.4f, %.4f), its first edge's middle "
                  "(%.4f, %.4f, %.4f)",
                  outcome.c_str(), maker.NbEdges(1), first.X(), first.Y(), first.Z(), last.X(), last.Y(), last.Z(),
                  start.X(), start.Y(), start.Z());
    return text;
  } catch (const Standard_Failure& failure) {
    return std::string("exception: ") + failure.what();
  }
}

// The kernel's fillet of the pick tried other ways, to tell a side or
// order dependency from the geometry: each edge of the chain added as the
// first (the spine runs from the added edge's start), the radius scanned,
// the body reflected about the XZ plane (the pick's image), and the body
// with its split faces and edges merged (ShapeUpgrade_UnifySameDomain).
void print_kernel_tries(const Shape& body, int pick) {
  std::vector<TopoDS_Edge> chain;
  try {
    BRepFilletAPI_MakeFillet maker(body.occt());
    maker.Add(kRadius, body.edge(pick));
    for (int i = 1; maker.NbContours() >= 1 && i <= maker.NbEdges(1); ++i) {
      chain.push_back(maker.Edge(1, i));
    }
  } catch (const Standard_Failure& failure) {
    std::printf("    kernel tries: %s\n", failure.what());
    return;
  }
  for (const TopoDS_Edge& edge : chain) {
    const int e = body.edge_index(edge);
    const gp_Pnt m = middle_of(edge);
    // The share of its length up to the middle of its parameters (a half
    // for an evenly parametrised curve).
    const BRepAdaptor_Curve curve(edge);
    const double whole = GCPnts_AbscissaPoint::Length(curve, curve.FirstParameter(), curve.LastParameter());
    const double share =
        whole > 0.0 ? GCPnts_AbscissaPoint::Length(curve, curve.FirstParameter(),
                                                   0.5 * (curve.FirstParameter() + curve.LastParameter())) /
                          whole
                    : 0.5;
    std::printf("    kernel, the chain added by edge %d (middle %.4f, %.4f, %.4f, length share at the middle "
                "parameter %.4f): %s\n",
                e, m.X(), m.Y(), m.Z(), share, kernel_try(body.occt(), edge, kRadius).c_str());
  }
  for (const double radius : {0.5, 1.0, 1.5, 1.8, 1.9, 1.95, 2.0, 2.05, 2.2, 2.5}) {
    std::printf("    kernel, radius %.2f: %s\n", radius, kernel_try(body.occt(), body.edge(pick), radius).c_str());
  }
  const gp_Pnt at = middle_of(body.edge(pick));
  try {
    gp_Trsf reflection;
    reflection.SetMirror(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0)));
    BRepBuilderAPI_Transform reflect(body.occt(), reflection, true);
    if (reflect.IsDone()) {
      double off = 0.0;
      const TopoDS_Edge image = nearest_edge(reflect.Shape(), mirrored(at), off);
      std::printf("    kernel on the body reflected about the XZ plane, the pick's image (%.4f off): %s\n", off,
                  image.IsNull() ? "none" : kernel_try(reflect.Shape(), image, kRadius).c_str());
    }
  } catch (const Standard_Failure& failure) {
    std::printf("    kernel on the reflected body: %s\n", failure.what());
  }
  try {
    ShapeUpgrade_UnifySameDomain unify(body.occt(), true, true, false);
    unify.Build();
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
    TopExp::MapShapes(unify.Shape(), TopAbs_FACE, faces);
    double off = 0.0;
    const TopoDS_Edge same = nearest_edge(unify.Shape(), at, off);
    std::printf("    kernel on the body with split faces merged (%d faces, was %d), the pick (%.4f off): %s\n",
                faces.Extent(), body.face_count(), off,
                same.IsNull() ? "none" : kernel_try(unify.Shape(), same, kRadius).c_str());
  } catch (const Standard_Failure& failure) {
    std::printf("    kernel on the merged body: %s\n", failure.what());
  }
}

// `shape` with `edges` rebuilt on their curves running the other way (the
// faces using them reversed: the same geometry), their curves on the faces
// projected again, as the fillet's way from the chains' other ends does
// (mitcad#5706). Null where an edge cannot be rebuilt.
TopoDS_Shape turned(const TopoDS_Shape& shape, const std::vector<TopoDS_Edge>& edges) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
  const occ::handle<ShapeBuild_ReShape> reshape = new ShapeBuild_ReShape;
  for (const TopoDS_Edge& given : edges) {
    const TopoDS_Edge edge = TopoDS::Edge(given.Oriented(TopAbs_FORWARD));
    const int found = faces_of.FindIndex(edge);
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    TopoDS_Vertex from, to;
    TopExp::Vertices(edge, from, to);
    if (found == 0 || curve.IsNull() || from.IsNull() || to.IsNull()) {
      return TopoDS_Shape();
    }
    BRepBuilderAPI_MakeEdge make(curve->Reversed(), to, from, curve->ReversedParameter(last),
                                 curve->ReversedParameter(first));
    if (!make.IsDone()) {
      return TopoDS_Shape();
    }
    TopoDS_Edge rebuilt = make.Edge();
    ShapeFix_Edge fix;
    for (NCollection_List<TopoDS_Shape>::Iterator it(faces_of(found)); it.More(); it.Next()) {
      fix.FixAddPCurve(rebuilt, TopoDS::Face(it.Value()), false, Precision::Confusion());
    }
    fix.FixSameParameter(rebuilt);
    BRep_Builder().UpdateEdge(rebuilt, std::max(BRep_Tool::Tolerance(rebuilt), BRep_Tool::Tolerance(edge)));
    reshape->Replace(edge, rebuilt.Reversed());
  }
  return reshape->Apply(shape);
}

// The kernel's fillet of the pick on the body with the pick turned, and
// with the pick's whole chain turned: whether it builds from the chain's
// other end.
void print_turned_tries(const Shape& body, int pick) {
  const gp_Pnt at = middle_of(body.edge(pick));
  std::vector<TopoDS_Edge> chain;
  try {
    BRepFilletAPI_MakeFillet maker(body.occt());
    maker.Add(kRadius, body.edge(pick));
    for (int i = 1; maker.NbContours() >= 1 && i <= maker.NbEdges(1); ++i) {
      chain.push_back(maker.Edge(1, i));
    }
  } catch (const Standard_Failure& failure) {
    std::printf("    kernel on turned bodies: %s\n", failure.what());
    return;
  }
  const std::vector<std::pair<const char*, std::vector<TopoDS_Edge>>> cases = {
      {"the pick", {body.edge(pick)}}, {"the pick's chain", chain}};
  for (const auto& [what, edges] : cases) {
    try {
      const TopoDS_Shape shape = turned(body.occt(), edges);
      if (shape.IsNull()) {
        std::printf("    kernel with %s turned: not rebuilt\n", what);
        continue;
      }
      double off = 0.0;
      const TopoDS_Edge same = nearest_edge(shape, at, off);
      std::printf("    kernel with %s turned (body %s, the pick %.4f off): %s\n", what,
                  BRepCheck_Analyzer(shape).IsValid() ? "valid" : "invalid", off,
                  same.IsNull() ? "none" : kernel_try(shape, same, kRadius).c_str());
    } catch (const Standard_Failure& failure) {
      std::printf("    kernel with %s turned: %s\n", what, failure.what());
    }
  }
}

void print_mitcad(const Shape& body, int pick, const std::string& tag) {
  try {
    const mitcad::geometry::ShapePtr result =
        mitcad::geometry::fillet(kAdded, body, std::vector<std::string>{body.edge_name(pick)}, kRadius);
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
    write_brep(result->occt(), tag + "-mitcad");
  } catch (const std::exception& failure) {
    std::printf("    MitCad: %s\n", failure.what());
  }
}

// The diagnosis on a body (before Fillet8, or after it): the earlier
// roundings by quarter, and for each of the two junctions across the plane
// its edges, the pick's neighbours, the kernel's and MitCad's fillet.
void diagnose(const Shape& body, const char* what, const std::string& tag, const Side& saved, const gp_Pnt& pick_at) {
  std::printf("diagnosis on Body1 %s (radius %.1f):\n", what, kRadius);
  write_brep(body.occt(), tag);
  print_earlier(body);
  const Side across{saved.x, -saved.y};
  for (const Side& side : {saved, across}) {
    const std::vector<int> edges = junction(body, side);
    std::printf("  the junction at %s%s: %zu edge(s)\n", side_text(side).c_str(),
                side.y == saved.y ? " (the saved pick's side)" : " (across the XZ plane)", edges.size());
    print_junction(body, edges);
    double distance = 0.0;
    const int pick = nearest_junction_edge(body, side.y == saved.y ? pick_at : mirrored(pick_at), distance);
    if (pick < 0 || std::find(edges.begin(), edges.end(), pick) == edges.end()) {
      std::printf("    no pick on this side\n");
      continue;
    }
    std::printf("    the pick: edge %d %s (%.4f from the place)\n", pick, body.edge_name(pick).c_str(), distance);
    const std::string side_tag = tag + (side.y > 0 ? "-yplus" : "-yminus");
    print_beside(body, pick);
    print_kernel_alone(body, pick, side_tag);
    print_kernel_tries(body, pick);
    print_turned_tries(body, pick);
    print_mitcad(body, pick, side_tag);
  }
  const Box box = box_round(body, junction(body, saved));
  if (!box.empty) {
    print_sections("sections round the saved pick's junction",
                   section_of(body.occt(), box, tag + "-section-saved"),
                   section_of(body.occt(), mirrored(box), tag + "-section-across"));
  }
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(fillet_rib_hub_reported) {
  // (Found by tests/fillet-rib-hub-reported-test.cmake.)
  const std::filesystem::path design = argc > 1 ? std::filesystem::path(argv[1]) : std::filesystem::path();
  probe = argc > 2 && std::string(argv[2]) == "--probe";
  std::error_code missing;
  if (design.empty() || !std::filesystem::is_regular_file(design, missing)) {
    std::puts("fillet rib hub reported: skipped (no design given)");
    return 0;
  }
  const std::string text = read_text(design);
  for (const char* marker : {R"("name": "Fillet8")", R"("uid": "F43")", R"("name": "Fillet7")"}) {
    if (!contains(text, marker)) {
      std::printf("fillet rib hub reported: skipped (%s holds no %s)\n", design.filename().string().c_str(), marker);
      return 0;
    }
  }

  // ---- The design as saved, and Body1 before Fillet8 ----
  rust::Box<mitcad::Document> saved_doc = opened(text);
  if (!set_marker(*saved_doc, kBeforeFillet8)) {
    return 1;
  }
  const auto before = saved_doc->body_shape(kBody);
  CHECK(before != nullptr);
  if (!before) {
    return 1;
  }
  CHECK(BRepCheck_Analyzer(before->occt()).IsValid());
  const double base = mitcad::geometry::volume(*before);
  const int solids = solids_of(before->occt());
  // The saved pick, and the side of its junction.
  const std::vector<int> found = before->find_edges(kSavedEdge);
  CHECK(found.size() == 1);
  if (found.empty() || !junction_edge(*before, found.front())) {
    std::fprintf(stderr, "Fillet8's edge %s is not found between the hub and a rib's top before Fillet8\n",
                 kSavedEdge);
    return 1;
  }
  const int saved_pick = found.front();
  const gp_Pnt pick_at = middle_of(before->edge(saved_pick));
  const Side saved_side{pick_at.X() > 0.0 ? 1 : -1, pick_at.Y() > 0.0 ? 1 : -1};
  const Side across_side{saved_side.x, -saved_side.y};
  const std::vector<int> saved_junction = junction(*before, saved_side);
  const std::vector<int> across_junction = junction(*before, across_side);
  double saved_length = 0.0;
  for (const int e : saved_junction) {
    saved_length += length_of(before->edge(e));
  }
  double across_length = 0.0;
  for (const int e : across_junction) {
    across_length += length_of(before->edge(e));
  }
  // The pick across the plane: the junction edge at the saved pick's
  // middle mirrored.
  double off = 0.0;
  const int across_pick = nearest_junction_edge(*before, mirrored(pick_at), off);
  std::printf("before Fillet8: the saved pick %s at %s, its junction %zu edge(s) (%.4f mm); across the plane "
              "%zu edge(s) (%.4f mm), the pick there %s, %.4f from the mirrored place\n",
              kSavedEdge, side_text(saved_side).c_str(), saved_junction.size(), saved_length,
              across_junction.size(), across_length, across_pick >= 0 ? before->edge_name(across_pick).c_str() : "-",
              off);
  CHECK(!across_junction.empty());
  CHECK(across_pick >= 0 && std::find(across_junction.begin(), across_junction.end(), across_pick) !=
                               across_junction.end());
  CHECK(off <= 0.05);
  CHECK(std::abs(saved_length - across_length) <= 1.0e-3 * std::max(saved_length, across_length) + 1.0e-3);
  if (failures != 0 || across_pick < 0) {
    diagnose(*before, "before Fillet8", "before-fillet8", saved_side, pick_at);
    return 1;
  }
  const std::string across_name = before->edge_name(across_pick);
  // Body1 before Fillet8 round the two junctions, against its reflection:
  // whether the earlier roundings are alike on both sides there.
  const Box saved_box = box_round(*before, saved_junction);
  const Box across_box = mirrored(saved_box);
  const Section input_saved = section_of(before->occt(), saved_box, "");
  const Section input_across = section_of(before->occt(), across_box, "");
  const bool symmetric_input = mirror_agrees(input_saved, input_across);
  print_sections("before Fillet8, round the junctions", input_saved, input_across);
  if (!symmetric_input) {
    std::printf("  (Body1 before Fillet8 differs from its reflection round the junctions: the earlier roundings "
                "are not alike on both sides, so the rounded sides are not compared mirrored)\n");
  }
  // Closer: how far Body1's faces round each junction are from their
  // reflection. A rounding meets the faces at its chain's ends; where they
  // are not each other's reflection, neither are the roundings' ends.
  const Deviation input_saved_off = mirror_deviation(*before, saved_box, "", *before);
  const Deviation input_across_off = mirror_deviation(*before, across_box, "", *before);
  print_deviation("before Fillet8, the faces round the saved pick's junction mirrored", input_saved_off);
  print_deviation("before Fillet8, the faces round the junction across the plane mirrored", input_across_off);
  const bool mirrored_input = symmetric_input && input_saved_off.points > 0 && input_across_off.points > 0 &&
                              std::max(input_saved_off.most, input_across_off.most) <= kMirrorTolerance;
  if (symmetric_input && !mirrored_input) {
    std::printf("  (Body1 before Fillet8 is not its reflection round the junctions within %.6f mm: the roundings' "
                "faces are compared for the record only)\n",
                kMirrorTolerance);
  }

  // ---- The design as saved: Fillet8 built, its junction rounded ----
  if (!set_marker(*saved_doc, kFeatures)) {
    return 1;
  }
  const Outcome as_saved = measure(*saved_doc, {kFillet8}, {saved_side});
  print_outcome(as_saved, "as saved (Fillet8 on the saved pick)", base);
  check_outcome(as_saved, "as saved", solids, base, saved_length);
  const auto saved_body = saved_doc->body_shape(kBody);
  Section saved_alone;
  if (saved_body) {
    saved_alone = section_of(saved_body->occt(), saved_box, "");
  }

  // ---- After Fillet8: the junction across the plane, previewed and added ----
  {
    const auto at_end = saved_doc->body_shape(kBody);
    double distance = 0.0;
    const int pick = at_end ? nearest_junction_edge(*at_end, mirrored(pick_at), distance) : -1;
    if (pick < 0 || distance > 0.05) {
      std::fprintf(stderr, "after Fillet8: no junction edge at the saved pick mirrored (%.4f off)\n", distance);
      ++failures;
    } else {
      previewed_and_committed(*saved_doc, add_command(at_end->edge_name(pick), false),
                              add_command(at_end->edge_name(pick)), "after Fillet8, the junction across the plane");
      const Outcome both = measure(*saved_doc, {kFillet8, kAdded}, {saved_side, across_side});
      print_outcome(both, "Fillet8, then the junction across the plane", base);
      check_outcome(both, "Fillet8, then the junction across the plane", solids, base, saved_length + across_length);
      const auto body = saved_doc->body_shape(kBody);
      if (both.built && body) {
        const Section s = section_of(body->occt(), saved_box, "");
        const Section a = section_of(body->occt(), across_box, "");
        print_sections("both rounded, round the junctions", s, a);
        if (symmetric_input) {
          CHECK(mirror_agrees(s, a));
        }
        check_reopened(*saved_doc, {kFillet8, kAdded}, "Fillet8, then the junction across the plane");
      }
    }
  }
  const auto first_order = saved_doc->body_shape(kBody);
  const double first_order_volume = first_order ? mitcad::geometry::volume(*first_order) : -1.0;

  // ---- The other order: Fillet8 edited to the junction across the plane
  // alone, then the saved pick's junction after it ----
  rust::Box<mitcad::Document> other = opened(text);
  if (set_marker(*other, kFeatures) && run(*other, edit_command(across_name))) {
    const Outcome alone = measure(*other, {kFillet8}, {across_side});
    print_outcome(alone, "Fillet8 on the junction across the plane alone", base);
    check_outcome(alone, "Fillet8 on the junction across the plane alone", solids, base, across_length);
    const auto body = other->body_shape(kBody);
    if (alone.built && body) {
      const Section a = section_of(body->occt(), across_box, "");
      print_sections("each side alone, round its junction", saved_alone, a);
      // Each side's rounding on its own: its faces (see Rounding), and for
      // the record what it filled and took away (see Change).
      const std::string fillet8_faces = std::string(kFillet8) + ":";
      const Rounding saved_rounding = saved_body ? rounding_of(*saved_body, fillet8_faces, true) : Rounding{};
      const Rounding across_rounding = rounding_of(*body, fillet8_faces, false);
      print_rounding("Fillet8 on the saved pick, its faces", saved_rounding);
      print_rounding("Fillet8 on the junction across the plane alone, its faces", across_rounding);
      print_change("Fillet8 on the saved pick", saved_body ? change_of(before->occt(), saved_body->occt()) : Change{});
      print_change("Fillet8 on the junction across the plane alone", change_of(before->occt(), body->occt()));
      std::printf("  the roundings' faces, area and centre mirrored: %s (for the record: the kernel may split a "
                  "rounding into faces differently near a tangent end)\n",
                  roundings_mirror(saved_rounding, across_rounding) ? "alike" : "differ");
      // Each rounding's faces, and every face round each junction, against
      // the other side's rounded body, mirrored: the shapes, whatever faces
      // they are split into.
      Deviation saved_on_across;
      Deviation across_on_saved;
      Deviation saved_round_on_across;
      Deviation across_round_on_saved;
      if (saved_body) {
        saved_on_across = mirror_deviation(*saved_body, saved_box, fillet8_faces, *body);
        across_on_saved = mirror_deviation(*body, across_box, fillet8_faces, *saved_body);
        saved_round_on_across = mirror_deviation(*saved_body, saved_box, "", *body);
        across_round_on_saved = mirror_deviation(*body, across_box, "", *saved_body);
        print_deviation("Fillet8 on the saved pick, its faces against the other side's rounding mirrored",
                        saved_on_across);
        print_deviation("Fillet8 across the plane, its faces against the saved pick's rounding mirrored",
                        across_on_saved);
        print_deviation("the faces round the saved pick's rounded junction against the other side mirrored",
                        saved_round_on_across);
        print_deviation("the faces round the rounded junction across the plane against the saved side mirrored",
                        across_round_on_saved);
      }
      if (symmetric_input) {
        CHECK(mirror_agrees(saved_alone, a));
      }
      // The roundings are each other's reflection where the faces they meet
      // are (mirrored_input); elsewhere their ends meet other faces.
      if (mirrored_input) {
        CHECK(static_cast<bool>(saved_body));
        for (const Deviation* d :
             {&saved_on_across, &across_on_saved, &saved_round_on_across, &across_round_on_saved}) {
          CHECK(d->points > 0 && d->most <= kResultMirrorTolerance);
        }
      }
      double distance = 0.0;
      const int pick = nearest_junction_edge(*body, pick_at, distance);
      if (pick < 0 || distance > 0.05) {
        std::fprintf(stderr, "after Fillet8 across the plane: no junction edge at the saved pick (%.4f off)\n",
                     distance);
        ++failures;
      } else {
        previewed_and_committed(*other, add_command(body->edge_name(pick), false), add_command(body->edge_name(pick)),
                                "after Fillet8 across the plane, the saved pick's junction");
        const Outcome both = measure(*other, {kFillet8, kAdded}, {saved_side, across_side});
        print_outcome(both, "the junction across the plane, then the saved pick's", base);
        check_outcome(both, "the junction across the plane, then the saved pick's", solids, base,
                      saved_length + across_length);
        if (both.built) {
          CHECK(std::abs(both.volume - first_order_volume) <= 1.0e-3 * std::abs(both.volume - base) + 1.0e-3);
          check_reopened(*other, {kFillet8, kAdded}, "the junction across the plane, then the saved pick's");
        }
      }
    }
  }

  if (failures != 0 || probe) {
    diagnose(*before, "before Fillet8", "before-fillet8", saved_side, pick_at);
    if (saved_body) {
      diagnose(*saved_body, "after Fillet8", "after-fillet8", saved_side, pick_at);
    }
  }
  if (failures == 0) {
    std::puts("fillet rib hub reported: the junction on either side of the XZ plane rounded with 2 mm in either "
              "order, preview and commit agree, kept on reopening");
  }
  return failures == 0 ? 0 : 1;
}
