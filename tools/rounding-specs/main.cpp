// SPDX-License-Identifier: MIT
// mitcad-rounding-specs: one rounding spec of the .f3d corpora (mitcad#107,
// mitcad#1398) run again through the dressup (geometry/src/dressup.cpp, as
// the import runs it) and compared with the history's stored body after
// it. tools/f3d-rounding-specs-index.py --run drives it, one process per
// spec; core/import/docs/rounding-specs.md describes the whole.
//
//   mitcad-rounding-specs --input SHAPE [--after SHAPE] [--names-from SHAPE] [--locate]
//       [--describe] [--chains] [--around R] fillet|chamfer
//       [--corners rolling|setback|chamfer|miter|blend]
//       (--set KIND A B [chain|no-chain] [--edge NAME]... [--face NAME]...
//        [--reference FACE] [--flip])...
//   mitcad-rounding-specs --input SHAPE --new-faces SHAPE
//
// SHAPE files are the kernel's stored-result bytes (the dressup dump's
// .shape files, with the input's face names). KIND is a fillet's
// `constant` (A the radius) or `chord_length` (A the width), or a chamfer's
// `equal_distance` (A), `two_distances` (A, B) or `distance_angle` (A, B
// the angle in radians). Prints `key: value` lines:
//   result: MATCH | NEAR | OFF | INVALID | FAIL
//   error: the dressup's error (FAIL)
//   faces, file_faces, change, file_change, relative: the result's faces
//     and the stored body's, the volume each removes or adds from the
//     input (mm³) and how far apart (relative to the file's change)
// MATCH: valid, the file's face count, the change within 1e-6 of the
// file's; NEAR: valid, the change within 1e-3; OFF: valid, further;
// INVALID: OCCT's checker refuses the result. Exit status 0 when it ran.
// --describe first prints the selected edges, their faces and the other
// faces at their vertices (each surface's kind and radii, `concave` where
// it bends away from the material), to class a spec by its geometry.
// --chains prints the edges the dressup's own tangent chain adds and, at
// each end of the chain and each turn in it (its edges meeting at an
// angle), the edges there: their angle to the chain's edge and the angle
// between their faces at their start, middle and end (mitcad#1435).
// --around R prints the faces within R of the selected edges (each
// surface's kind, a plane's outward normal and offset, a cylinder's or
// cone's axis, the face's box) and the edges within R (kind, length, ends,
// faces), to rebuild a case's neighbourhood as a synthetic test
// (mitcad#5077).
// --names-from SHAPE takes the --edge names on SHAPE and selects on the
// input the edge at the same place (mitcad#2722): its box's centre and
// size and its length nearest to those of the named edge, printed with how
// far off it is (`placed:` lines). An input whose faces have no names (a
// history state the file stores) gets the names `F99:import(<face>)` for
// the run, so that a dressup of the replay's body can be run on the file's
// own state. --locate prints only those lines, and runs nothing.
// --new-faces SHAPE prints the faces of the input that SHAPE has not at
// the same place (by their surface's kind and their boxes, within 0.01 mm)
// and the box around them, and runs nothing (no type or set is needed):
// where one history state differs from the one before it (mitcad#2722).

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <exception>
#include <fstream>
#include <initializer_list>
#include <memory>
#include <numeric>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Builder.hxx>
#include <TopoDS_Compound.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Geom2d_Curve.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/persist.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/tangent_chain.hpp"

namespace {

namespace g = mitcad::geometry;

constexpr const char* kUsage =
    "usage: mitcad-rounding-specs --input SHAPE [--after SHAPE] [--names-from SHAPE] [--locate]\n"
    "         [--describe] [--chains] [--around R] fillet|chamfer\n"
    "         [--corners rolling|setback|chamfer|miter|blend]\n"
    "         (--set KIND A B [chain|no-chain] [--edge NAME]... [--face NAME]...\n"
    "          [--reference FACE] [--flip])...\n"
    "       mitcad-rounding-specs --input SHAPE --new-faces SHAPE\n";

struct UsageError : std::runtime_error {
  using std::runtime_error::runtime_error;
};

g::ShapePtr read_shape(const std::string& path) {
  std::ifstream in(path, std::ios::binary);
  if (!in) {
    throw std::runtime_error("cannot read " + path);
  }
  std::ostringstream bytes;
  bytes << in.rdbuf();
  const std::string data = bytes.str();
  g::ShapePtr shape = g::deserialize_shape(data);
  if (!shape) {
    throw std::runtime_error("not a shape: " + path);
  }
  return shape;
}

int face_count(const g::Shape& shape) {
  return shape.face_count();
}

double number(const std::string& text) {
  std::size_t used = 0;
  const double value = std::stod(text, &used);
  if (used != text.size()) {
    throw UsageError("not a number: " + text);
  }
  return value;
}

struct Set {
  std::string kind;
  double a = 0.0;
  double b = 0.0;
  bool chain = true;
  std::vector<std::string> edges;
  std::vector<std::string> faces;
  std::string reference;
  bool flip = false;
};

struct Spec {
  std::string input;
  std::string after;
  std::string names_from;
  std::string new_faces;
  std::string type;
  std::string corners;
  std::vector<Set> sets;
  bool describe = false;
  bool chains = false;
  bool locate = false;
  // (--around R: the faces and edges within R of the selected edges.)
  double around = 0.0;
};

Spec parse(const std::vector<std::string>& args) {
  Spec spec;
  const auto value = [&](std::size_t& i) -> const std::string& {
    if (i + 1 >= args.size()) {
      throw UsageError(args[i] + " needs a value");
    }
    return args[++i];
  };
  for (std::size_t i = 0; i < args.size(); ++i) {
    const std::string& arg = args[i];
    if (arg == "--input") {
      spec.input = value(i);
    } else if (arg == "--after") {
      spec.after = value(i);
    } else if (arg == "--names-from") {
      spec.names_from = value(i);
    } else if (arg == "--new-faces") {
      spec.new_faces = value(i);
    } else if (arg == "--locate") {
      spec.locate = true;
    } else if (arg == "--corners") {
      spec.corners = value(i);
    } else if (arg == "--set") {
      if (i + 4 >= args.size()) {
        throw UsageError("--set needs KIND A B chain|no-chain");
      }
      Set set;
      set.kind = args[i + 1];
      set.a = number(args[i + 2]);
      set.b = number(args[i + 3]);
      set.chain = args[i + 4] != "no-chain";
      spec.sets.push_back(set);
      i += 4;
    } else if (arg == "--edge" || arg == "--face" || arg == "--reference" || arg == "--flip") {
      if (spec.sets.empty()) {
        throw UsageError(arg + " before --set");
      }
      Set& set = spec.sets.back();
      if (arg == "--edge") {
        set.edges.push_back(value(i));
      } else if (arg == "--face") {
        set.faces.push_back(value(i));
      } else if (arg == "--reference") {
        set.reference = value(i);
      } else {
        set.flip = true;
      }
    } else if (arg == "--chains") {
      spec.chains = true;
    } else if (arg == "--describe") {
      spec.describe = true;
    } else if (arg == "--around") {
      spec.around = number(value(i));
    } else if (arg == "fillet" || arg == "chamfer") {
      spec.type = arg;
    } else {
      throw UsageError("unknown argument " + arg);
    }
  }
  if (spec.input.empty() || (spec.new_faces.empty() && (spec.type.empty() || spec.sets.empty()))) {
    throw UsageError("an input, a type and a set are needed");
  }
  return spec;
}

// A face's surface, short: its kind and radii, `concave` where its
// normal points towards its axis (a cylinder, cone, sphere or torus whose
// material lies outside the circle: a hole, a pocket's corner, a fillet of
// an inside edge).
std::string surface_of(const TopoDS_Face& face) {
  BRepAdaptor_Surface s(face, false);
  char text[160];
  const bool reversed = face.Orientation() == TopAbs_REVERSED;
  switch (s.GetType()) {
  case GeomAbs_Plane:
    return "plane";
  case GeomAbs_Cylinder: {
    const bool outward = s.Cylinder().Direct() != reversed;
    std::snprintf(text, sizeof text, "cylinder r %.4g%s", s.Cylinder().Radius(), outward ? "" : " concave");
    return text;
  }
  case GeomAbs_Cone:
    std::snprintf(text, sizeof text, "cone r %.4g half-angle %.4g deg", s.Cone().RefRadius(),
                  s.Cone().SemiAngle() * 57.29577951308232);
    return text;
  case GeomAbs_Sphere: {
    const bool outward = s.Sphere().Direct() != reversed;
    std::snprintf(text, sizeof text, "sphere r %.4g%s", s.Sphere().Radius(), outward ? "" : " concave");
    return text;
  }
  case GeomAbs_Torus: {
    const bool outward = s.Torus().Direct() != reversed;
    std::snprintf(text, sizeof text, "torus R %.4g r %.4g%s", s.Torus().MajorRadius(), s.Torus().MinorRadius(),
                  outward ? "" : " concave");
    return text;
  }
  case GeomAbs_BSplineSurface:
    return "bspline";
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

std::string face_text(const g::Shape& body, int f) {
  if (f < 0) {
    return "-";
  }
  const g::NameList& names = body.face_names(f);
  return "f" + std::to_string(f) + " " + surface_of(body.face(f)) + " (" +
         (names.empty() ? std::string("unnamed") : names.front()) + ")";
}

// The selected edges, their faces and the other faces at their vertices.
void describe(const Spec& spec, const g::Shape& body) {
  std::vector<int> faces_seen;
  std::vector<int> edges;
  for (const Set& s : spec.sets) {
    for (const std::string& name : s.edges) {
      const std::vector<int> found = body.find_edges(name);
      if (found.empty()) {
        std::printf("edge not found: %s\n", name.c_str());
      }
      edges.insert(edges.end(), found.begin(), found.end());
    }
  }
  for (const int e : edges) {
    const TopoDS_Edge& edge = body.edge(e);
    const std::array<int, 2> at = body.edge_faces(e);
    std::printf("edge e%d %s length %.4g\n  face %s\n  face %s\n", e,
                BRepAdaptor_Curve(edge).GetType() == GeomAbs_Line ? "line" : "curve",
                GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge)), face_text(body, at[0]).c_str(),
                face_text(body, at[1]).c_str());
    faces_seen.push_back(at[0]);
    faces_seen.push_back(at[1]);
  }
  for (const int e : edges) {
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(body.edge(e), first, last);
    for (const TopoDS_Vertex& v : {first, last}) {
      const int vi = body.vertex_index(v);
      if (vi < 0) {
        continue;
      }
      const gp_Pnt p = BRep_Tool::Pnt(v);
      for (const int f : body.vertex_faces(vi)) {
        if (std::find(faces_seen.begin(), faces_seen.end(), f) != faces_seen.end()) {
          continue;
        }
        faces_seen.push_back(f);
        std::printf("at vertex v%d (%.4f, %.4f, %.4f): face %s\n", vi, p.X(), p.Y(), p.Z(),
                    face_text(body, f).c_str());
      }
    }
  }
}

// A face's surface with where it lies (--around): a plane's normal and
// offset along it, a cylinder's or cone's axis.
std::string placed_surface(const TopoDS_Face& face) {
  const BRepAdaptor_Surface s(face, false);
  char text[200];
  const bool reversed = face.Orientation() == TopAbs_REVERSED;
  if (s.GetType() == GeomAbs_Plane) {
    gp_Dir n = s.Plane().Axis().Direction();
    if (reversed) {
      n.Reverse();
    }
    const gp_Pnt o = s.Plane().Location();
    const double offset = n.X() * o.X() + n.Y() * o.Y() + n.Z() * o.Z();
    std::snprintf(text, sizeof text, "plane out (%.6f, %.6f, %.6f) offset %.6f", n.X(), n.Y(), n.Z(), offset);
    return text;
  }
  if (s.GetType() == GeomAbs_Cylinder || s.GetType() == GeomAbs_Cone) {
    const gp_Ax1 axis = s.GetType() == GeomAbs_Cylinder ? s.Cylinder().Axis() : s.Cone().Axis();
    const gp_Pnt o = axis.Location();
    const gp_Dir d = axis.Direction();
    std::snprintf(text, sizeof text, "%s axis (%.6f, %.6f, %.6f) along (%.6f, %.6f, %.6f)",
                  surface_of(face).c_str(), o.X(), o.Y(), o.Z(), d.X(), d.Y(), d.Z());
    return text;
  }
  return surface_of(face);
}

std::string crease(const g::Shape& body, int edge);

// The faces and edges within `reach` of the selected edges (--around,
// mitcad#5077): each face's surface, where it lies and its box; each edge's
// kind, length, ends and faces, to rebuild a case's neighbourhood.
void around(const Spec& spec, const g::Shape& body, double reach) {
  BRep_Builder builder;
  TopoDS_Compound picked;
  builder.MakeCompound(picked);
  for (const Set& s : spec.sets) {
    for (const std::string& name : s.edges) {
      for (const int e : body.find_edges(name)) {
        builder.Add(picked, body.edge(e));
        std::printf("selected e%d %s\n", e, body.edge_name(e).c_str());
      }
    }
  }
  const auto near = [&](const TopoDS_Shape& shape) {
    BRepExtrema_DistShapeShape distance(shape, picked);
    return distance.IsDone() && distance.Value() <= reach;
  };
  for (int f = 0; f < body.face_count(); ++f) {
    const TopoDS_Face& face = body.face(f);
    if (!near(face)) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::AddOptimal(face, box, false, false);
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    const g::NameList& names = body.face_names(f);
    std::printf("around f%d %s box (%.4f, %.4f, %.4f) - (%.4f, %.4f, %.4f) (%s)\n", f, placed_surface(face).c_str(), x0,
                y0, z0, x1, y1, z1, names.empty() ? "unnamed" : names.front().c_str());
  }
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = body.edge(e);
    if (BRep_Tool::Degenerated(edge) || !near(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    const gp_Pnt m = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    const std::array<int, 2> at = body.edge_faces(e);
    std::printf("around e%d %s length %.6f (%.6f, %.6f, %.6f) - mid (%.6f, %.6f, %.6f) - (%.6f, %.6f, %.6f) faces f%d f%d "
                "crease %s\n",
                e, curve.GetType() == GeomAbs_Line ? "line" : (curve.GetType() == GeomAbs_Circle ? "circle" : "curve"),
                GCPnts_AbscissaPoint::Length(curve), a.X(), a.Y(), a.Z(), m.X(), m.Y(), m.Z(), b.X(), b.Y(), b.Z(),
                at[0], at[1], crease(body, e).c_str());
  }
}

// The unit tangent of an edge at one of its vertices, pointing away from
// it (zero where the curve has no direction there).
gp_Vec tangent_away(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  const BRepAdaptor_Curve curve(edge);
  const bool at_first = TopExp::FirstVertex(edge).IsSame(vertex);
  gp_Pnt point;
  gp_Vec d;
  curve.D1(at_first ? curve.FirstParameter() : curve.LastParameter(), point, d);
  if (d.Magnitude() <= 1e-12) {
    return gp_Vec();
  }
  d.Normalize();
  return at_first ? d : -d;
}

// The angle between the faces of an edge (their outward normals) at its
// start, middle and end, in radians.
std::string crease(const g::Shape& body, int edge) {
  const std::array<int, 2> faces = body.edge_faces(edge);
  if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1]) {
    return "-";
  }
  std::string out;
  for (const double t : {0.0, 0.5, 1.0}) {
    gp_Vec n[2];
    for (int k = 0; k < 2; ++k) {
      const TopoDS_Face& face = body.face(faces[k]);
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(body.edge(edge), face, first, last);
      if (pcurve.IsNull()) {
        return "-";
      }
      const gp_Pnt2d uv = pcurve->Value(first + (last - first) * t);
      BRepLProp_SLProps props(BRepAdaptor_Surface(face, false), uv.X(), uv.Y(), 1, 1e-9);
      if (!props.IsNormalDefined()) {
        return "-";
      }
      n[k] = gp_Vec(props.Normal());
      if (face.Orientation() == TopAbs_REVERSED) {
        n[k].Reverse();
      }
    }
    char text[32];
    std::snprintf(text, sizeof text, "%s%.4g", out.empty() ? "" : " ", n[0].Angle(n[1]));
    out += text;
  }
  return out;
}

// The edges the dressup's own tangent chain adds to the selection, and at
// each end of the chain and each turn in it the edges there: their angle
// to the chain's edge (0 where one runs straight on from the other) and
// their faces' crease (crease()).
void chains(const Spec& spec, const g::Shape& body) {
  std::vector<int> selected;
  for (const Set& s : spec.sets) {
    for (const std::string& name : s.edges) {
      for (const int e : body.find_edges(name)) {
        selected.push_back(e);
      }
    }
  }
  std::vector<int> grown = selected;
  for (const std::vector<int>& chain : g::edge_tangent_chains(body)) {
    const bool touches = std::any_of(chain.begin(), chain.end(), [&](int e) {
      return std::find(selected.begin(), selected.end(), e) != selected.end();
    });
    for (const int e : chain) {
      if (touches && std::find(grown.begin(), grown.end(), e) == grown.end()) {
        grown.push_back(e);
        std::printf("chain adds e%d %s\n", e, body.edge_name(e).c_str());
      }
    }
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_at;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
  const auto in_chain = [&](int i) { return std::find(grown.begin(), grown.end(), i) != grown.end(); };
  for (const int e : grown) {
    for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(body.edge(e)), TopExp::LastVertex(body.edge(e))}) {
      const NCollection_List<TopoDS_Shape>& at = edges_at.FindFromKey(vertex);
      const gp_Vec away = tangent_away(body.edge(e), vertex);
      const auto angle_to = [&](int i) {
        const gp_Vec other = tangent_away(body.edge(i), vertex);
        return away.Magnitude() > 0.5 && other.Magnitude() > 0.5 ? away.Angle(-other) : -1.0;
      };
      // A chain's end, or a turn within it (an edge of the chain at an
      // angle there, listed from the lower edge number).
      bool end = true;
      bool turn = false;
      for (const TopoDS_Shape& o : at) {
        const int i = body.edge_index(o);
        if (i != e && in_chain(i)) {
          end = false;
          turn = turn || (i > e && angle_to(i) > 1e-2);
        }
      }
      if (!end && !turn) {
        continue;
      }
      const gp_Pnt p = BRep_Tool::Pnt(vertex);
      std::printf("chain %s at e%d v%d (%.5f, %.5f, %.5f)\n", end ? "end" : "turn", e, body.vertex_index(vertex),
                  p.X(), p.Y(), p.Z());
      for (const TopoDS_Shape& o : at) {
        const int i = body.edge_index(o);
        if (i == e || i < 0 || BRep_Tool::Degenerated(TopoDS::Edge(o))) {
          continue;
        }
        const std::array<int, 2> fe = body.edge_faces(e);
        const std::array<int, 2> fo = body.edge_faces(i);
        const bool shares = fe[0] == fo[0] || fe[0] == fo[1] || fe[1] == fo[0] || fe[1] == fo[1];
        std::printf("  e%d %s: angle %.6g%s%s, faces at %s\n", i, body.edge_name(i).c_str(), angle_to(i),
                    shares ? ", shares a face" : "", in_chain(i) ? ", in the chain" : "", crease(body, i).c_str());
      }
    }
  }
}

// Where an edge lies, independent of where its curve starts (a circle's
// seam may be elsewhere on another body): its tight box and its length.
struct EdgePlace {
  gp_Pnt centre;
  gp_Vec size;
  double length = 0.0;
};

EdgePlace place_of(const TopoDS_Edge& edge) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(edge, box, false, false);
  EdgePlace place;
  if (box.IsVoid()) {
    return place;
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  place.centre = gp_Pnt((x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0);
  place.size = gp_Vec(x1 - x0, y1 - y0, z1 - z0);
  place.length = GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge));
  return place;
}

// How far apart two places are, in mm: the centres', the sizes' and the
// lengths' differences together.
double place_distance(const EdgePlace& a, const EdgePlace& b) {
  return a.centre.Distance(b.centre) + (a.size - b.size).Magnitude() + std::abs(a.length - b.length);
}

// The input with names on its faces, where none of them has one (a
// history state the file stores): `F99:import(<face index>)`.
g::ShapePtr named(const g::ShapePtr& input) {
  for (int f = 0; f < input->face_count(); ++f) {
    if (!input->face_names(f).empty()) {
      return input;
    }
  }
  std::vector<g::Shape::NamedFace> faces;
  for (int f = 0; f < input->face_count(); ++f) {
    faces.push_back({input->face(f), {"F99:import(" + std::to_string(f) + ")"}});
  }
  return std::make_shared<g::Shape>(input->occt(), faces);
}

// The sets' edges named on `from` selected on `body` at the same places
// (--names-from): each name replaced by the name of the body's edge whose
// place is nearest, printed with how far off it is.
void select_by_place(Spec& spec, const g::Shape& from, const g::Shape& body) {
  std::vector<EdgePlace> places;
  places.reserve(static_cast<std::size_t>(body.edge_count()));
  for (int e = 0; e < body.edge_count(); ++e) {
    places.push_back(BRep_Tool::Degenerated(body.edge(e)) ? EdgePlace{} : place_of(body.edge(e)));
  }
  for (Set& s : spec.sets) {
    for (std::string& name : s.edges) {
      const std::vector<int> found = from.find_edges(name);
      if (found.empty()) {
        std::printf("placed: %s not on the names' shape\n", name.c_str());
        continue;
      }
      const EdgePlace want = place_of(from.edge(found.front()));
      int best = -1;
      double off = 0.0;
      for (int e = 0; e < body.edge_count(); ++e) {
        if (places[static_cast<std::size_t>(e)].length <= 0.0) {
          continue;
        }
        const double d = place_distance(want, places[static_cast<std::size_t>(e)]);
        if (best < 0 || d < off) {
          best = e;
          off = d;
        }
      }
      std::printf("placed: %s at (%.4f, %.4f, %.4f) length %.4f -> e%d %s off %.6g mm\n", name.c_str(),
                  want.centre.X(), want.centre.Y(), want.centre.Z(), want.length, best,
                  best < 0 ? "-" : body.edge_name(best).c_str(), off);
      if (best >= 0) {
        name = body.edge_name(best);
      }
    }
  }
}

// The faces of `body` that `before` has not at the same place (the same
// kind of surface, both box corners within 0.01 mm) and the box around
// them (--new-faces): where a history state differs from the one before.
void print_new_faces(const g::Shape& body, const g::Shape& before) {
  const auto boxes = [](const g::Shape& s) {
    std::vector<int> all(static_cast<std::size_t>(s.face_count()));
    std::iota(all.begin(), all.end(), 0);
    return g::face_bounding_boxes(s, all);
  };
  const auto kinds = [](const g::Shape& s) {
    std::vector<std::string> out;
    for (int f = 0; f < s.face_count(); ++f) {
      out.push_back(surface_of(s.face(f)));
    }
    return out;
  };
  const std::vector<g::BoundingBox> mine = boxes(body);
  const std::vector<g::BoundingBox> old = boxes(before);
  const std::vector<std::string> my_kinds = kinds(body);
  const std::vector<std::string> old_kinds = kinds(before);
  Bnd_Box all;
  int count = 0;
  for (std::size_t i = 0; i < mine.size(); ++i) {
    const g::BoundingBox& b = mine[i];
    if (b.empty) {
      continue;
    }
    bool found = false;
    for (std::size_t j = 0; j < old.size() && !found; ++j) {
      found = !old[j].empty && old_kinds[j] == my_kinds[i] && b.min.Distance(old[j].min) <= 0.01 &&
              b.max.Distance(old[j].max) <= 0.01;
    }
    if (found) {
      continue;
    }
    ++count;
    all.Add(b.min);
    all.Add(b.max);
    std::printf("new face f%zu %s box (%.4f, %.4f, %.4f) - (%.4f, %.4f, %.4f)\n", i, my_kinds[i].c_str(),
                b.min.X(), b.min.Y(), b.min.Z(), b.max.X(), b.max.Y(), b.max.Z());
  }
  std::printf("new faces: %d of %d (the state before has %d)\n", count, body.face_count(), before.face_count());
  if (!all.IsVoid()) {
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    all.Get(x0, y0, z0, x1, y1, z1);
    std::printf("new faces box: (%.4f, %.4f, %.4f) - (%.4f, %.4f, %.4f)\n", x0, y0, z0, x1, y1, z1);
  }
}

g::ShapePtr run(const Spec& spec, const g::Shape& body) {
  const std::string feature = "S";
  if (spec.type == "fillet") {
    std::vector<g::FilletSet> sets;
    for (const Set& s : spec.sets) {
      g::FilletSet set;
      set.edges = s.edges;
      set.faces = s.faces;
      set.tangent_chain = s.chain;
      if (s.kind == "constant") {
        set.size = g::FilletSize::Constant;
        set.radius = s.a;
      } else if (s.kind == "chord_length") {
        set.size = g::FilletSize::ChordLength;
        set.chord = s.a;
      } else {
        throw UsageError("fillet size " + s.kind + " is not run here");
      }
      sets.push_back(set);
    }
    return g::fillet(feature, body, sets, spec.corners != "setback");
  }
  std::vector<g::ChamferSet> sets;
  for (const Set& s : spec.sets) {
    g::ChamferSet set;
    set.edges = s.edges;
    set.faces = s.faces;
    set.tangent_chain = s.chain;
    set.spec.reference_face = s.reference;
    set.spec.flip = s.flip;
    if (s.kind == "equal_distance") {
      set.spec.type = g::ChamferType::EqualDistance;
      set.spec.distance = s.a;
    } else if (s.kind == "two_distances") {
      set.spec.type = g::ChamferType::TwoDistances;
      set.spec.distance = s.a;
      set.spec.distance2 = s.b;
    } else if (s.kind == "distance_angle") {
      set.spec.type = g::ChamferType::DistanceAngle;
      set.spec.distance = s.a;
      set.spec.angle = s.b;
    } else {
      throw UsageError("chamfer size " + s.kind + " is not run here");
    }
    sets.push_back(set);
  }
  g::ChamferCorner corner = g::ChamferCorner::Chamfer;
  if (spec.corners == "miter") {
    corner = g::ChamferCorner::Miter;
  } else if (spec.corners == "blend") {
    corner = g::ChamferCorner::Blend;
  }
  return g::chamfer(feature, body, sets, corner);
}

} // namespace

int main(int argc, char** argv) {
  const std::vector<std::string> args(argv + 1, argv + argc);
  Spec spec;
  try {
    spec = parse(args);
  } catch (const std::exception& e) {
    std::fprintf(stderr, "%s\n%s", e.what(), kUsage);
    return 2;
  }
  try {
    g::ShapePtr input = read_shape(spec.input);
    if (!spec.new_faces.empty()) {
      print_new_faces(*input, *read_shape(spec.new_faces));
      return 0;
    }
    if (!spec.names_from.empty()) {
      input = named(input);
      select_by_place(spec, *read_shape(spec.names_from), *input);
      if (spec.locate) {
        return 0;
      }
    }
    if (spec.describe) {
      describe(spec, *input);
    }
    if (spec.chains) {
      chains(spec, *input);
    }
    if (spec.around > 0.0) {
      around(spec, *input, spec.around);
    }
    g::ShapePtr result;
    try {
      result = run(spec, *input);
    } catch (const UsageError&) {
      throw;
    } catch (const std::exception& e) {
      std::printf("result: FAIL\nerror: %s\n", e.what());
      return 0;
    }
    if (!result) {
      std::printf("result: FAIL\nerror: no result\n");
      return 0;
    }
    const double before = g::volume(*input);
    const double change = g::volume(*result) - before;
    std::printf("faces: %d\nchange: %.9g\n", face_count(*result), change);
    const bool valid = BRepCheck_Analyzer(result->occt()).IsValid();
    if (spec.after.empty()) {
      std::printf("result: %s\n", valid ? "BUILT" : "INVALID");
      return 0;
    }
    const g::ShapePtr after = read_shape(spec.after);
    const double file_change = g::volume(*after) - before;
    const double relative = std::abs(change - file_change) / std::max(std::abs(file_change), 1e-9);
    const int file_faces = face_count(*after);
    std::printf("file_faces: %d\nfile_change: %.9g\nrelative: %.3g\n", file_faces, file_change, relative);
    const char* verdict = "OFF";
    if (!valid) {
      verdict = "INVALID";
    } else if (relative <= 1e-6 && face_count(*result) == file_faces) {
      verdict = "MATCH";
    } else if (relative <= 1e-3) {
      verdict = "NEAR";
    }
    std::printf("result: %s\n", verdict);
    return 0;
  } catch (const UsageError& e) {
    std::fprintf(stderr, "%s\n%s", e.what(), kUsage);
    return 2;
  } catch (const std::exception& e) {
    std::fprintf(stderr, "%s\n", e.what());
    return 1;
  }
}
