// SPDX-License-Identifier: MIT
#include "straight_run_dressup.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <map>
#include <optional>
#include <set>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/naming.hpp"

namespace mitcad::geometry::detail {
namespace {

// Directions within this of square or parallel count as such.
constexpr double kSquare = 1.0e-7;
// Planes this close (mm) through a point of one count as one.
constexpr double kSamePlane = 1.0e-6;
// The line leaves the body through the plane at a run's end at least this
// steeply (the cosine of its angle to the plane's normal): a plane it runs
// along nearly parallel would cut the bevel off far past the vertex.
constexpr double kOpen = 0.05;
// How far into a face from the line its side is probed (mm).
constexpr double kProbe = 1.0e-3;
// The cutting tool ends this share of the distance past the planes at the
// run's ends, so that none of its faces lies in a face of the body.
constexpr double kCapMargin = 0.1;

// A selected straight edge between two planes.
struct LineEdge {
  std::array<int, 2> faces{-1, -1};
  std::array<int, 2> vertices{-1, -1};
  gp_Pnt middle;
  gp_Dir direction;
};

std::optional<LineEdge> line_edge(const Shape& body, int edge) {
  const TopoDS_Edge& e = body.edge(edge);
  if (BRep_Tool::Degenerated(e)) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve curve(e);
  if (curve.GetType() != GeomAbs_Line) {
    return std::nullopt;
  }
  const std::array<int, 2> faces = body.edge_faces(edge);
  if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1] || !face_plane(body.face(faces[0])) ||
      !face_plane(body.face(faces[1]))) {
    return std::nullopt;
  }
  TopoDS_Vertex a;
  TopoDS_Vertex b;
  TopExp::Vertices(e, a, b);
  if (a.IsNull() || b.IsNull() || a.IsSame(b)) {
    return std::nullopt;
  }
  LineEdge line;
  line.faces = faces;
  line.vertices = {body.vertex_index(a), body.vertex_index(b)};
  const gp_Pnt start = BRep_Tool::Pnt(a);
  const gp_Pnt end = BRep_Tool::Pnt(b);
  if (line.vertices[0] < 0 || line.vertices[1] < 0 || !(start.Distance(end) > Precision::Confusion())) {
    return std::nullopt;
  }
  line.middle = gp_Pnt((start.XYZ() + end.XYZ()) * 0.5);
  line.direction = gp_Dir(gp_Vec(start, end));
  return line;
}

// A plane face along a line on its boundary: its normal out of the
// material and the direction into the face from the line, square to it.
struct Side {
  gp_Pln plane;
  gp_Dir normal;
  gp_Dir into;
};

std::optional<Side> side_of(const Shape& body, int face, const gp_Pnt& at, const gp_Dir& line) {
  const std::optional<gp_Pln> plane = face_plane(body.face(face));
  if (!plane) {
    return std::nullopt;
  }
  const gp_Dir normal = plane->Axis().Direction();
  if (std::abs(normal.Dot(line)) > kSquare) {
    return std::nullopt;
  }
  const gp_Dir across = normal.Crossed(line);
  for (const double sign : {1.0, -1.0}) {
    const gp_Pnt inside = at.Translated(gp_Vec(across) * (sign * kProbe));
    if (BRepClass_FaceClassifier(body.face(face), inside, Precision::Confusion()).State() == TopAbs_IN) {
      return Side{*plane, normal, sign > 0.0 ? across : across.Reversed()};
    }
  }
  return std::nullopt;
}

bool same(const gp_Dir& a, const gp_Dir& b) { return a.Dot(b) > 1.0 - kSquare; }

bool same_plane(const gp_Pln& a, const gp_Pln& b) {
  return same(a.Axis().Direction(), b.Axis().Direction()) &&
         std::abs(gp_Vec(a.Location(), b.Location()).Dot(gp_Vec(a.Axis().Direction()))) < kSamePlane;
}

// The body's edges at a vertex.
std::vector<int> edges_at(const Shape& body, int vertex) {
  std::vector<int> found;
  for (int e = 0; e < body.edge_count(); ++e) {
    TopoDS_Vertex a;
    TopoDS_Vertex b;
    TopExp::Vertices(body.edge(e), a, b);
    if ((!a.IsNull() && body.vertex_index(a) == vertex) || (!b.IsNull() && body.vertex_index(b) == vertex)) {
      found.push_back(e);
    }
  }
  return found;
}

// The run along the chain of `chain` (in order, from vertex `first` to
// vertex `last`) on the plane `side`, as the header describes it; none
// where the chain is no such run.
std::optional<StraightRun> run_of(const Shape& body, const std::vector<int>& owner,
                                  const std::map<int, LineEdge>& lines, const std::vector<int>& chain, int side,
                                  int first, int last, double distance) {
  const auto other = [&](int e) {
    const LineEdge& line = lines.at(e);
    return line.faces[0] == side ? line.faces[1] : line.faces[0];
  };
  const gp_Pnt start = BRep_Tool::Pnt(body.vertex(first));
  const gp_Pnt end = BRep_Tool::Pnt(body.vertex(last));
  if (!(start.Distance(end) > Precision::Confusion())) {
    return std::nullopt;
  }
  const gp_Dir t(gp_Vec(start, end));
  const LineEdge& head = lines.at(chain.front());
  const std::optional<Side> s = side_of(body, side, head.middle, t);
  const std::optional<Side> p = side_of(body, other(chain.front()), head.middle, t);
  if (!s || !p) {
    return std::nullopt;
  }
  // The S-P edges convex: each face runs into the material side of the
  // other.
  if (!(gp_Vec(p->into).Dot(gp_Vec(s->normal)) < -kSquare && gp_Vec(s->into).Dot(gp_Vec(p->normal)) < -kSquare)) {
    return std::nullopt;
  }
  int wedges = 0;
  int named = -1;
  for (const int e : chain) {
    const LineEdge& line = lines.at(e);
    // Every edge on the one line.
    const gp_Vec off(start, line.middle);
    if ((off - gp_Vec(t) * off.Dot(gp_Vec(t))).Magnitude() > kSamePlane * std::max(1.0, off.Magnitude())) {
      return std::nullopt;
    }
    const std::optional<Side> here = side_of(body, side, line.middle, t);
    const std::optional<Side> beside = side_of(body, other(e), line.middle, t);
    if (!here || !beside || !same(here->into, s->into)) {
      return std::nullopt;
    }
    if (same_plane(beside->plane, p->plane)) {
      if (!same(beside->into, p->into)) {
        return std::nullopt;
      }
      if (named < 0 || e < named) {
        named = e;
      }
      continue;
    }
    // A wedge: convex, and narrower than the corner between S and P.
    if (!(gp_Vec(beside->into).Dot(gp_Vec(s->normal)) < -kSquare &&
          gp_Vec(s->into).Dot(gp_Vec(beside->normal)) < -kSquare &&
          s->into.Dot(beside->into) > s->into.Dot(p->into) + kSquare)) {
      return std::nullopt;
    }
    ++wedges;
  }
  // The first and last edges lie on P; at least one wedge between.
  if (wedges == 0 || !same_plane(*face_plane(body.face(other(chain.front()))), p->plane) ||
      !same_plane(*face_plane(body.face(other(chain.back()))), p->plane) || body.edge_name(named).empty()) {
    return std::nullopt;
  }
  StraightRun run;
  run.edges = chain;
  run.set = owner[static_cast<std::size_t>(chain.front())];
  run.distance = distance;
  run.name = body.edge_name(named);
  run.start = start;
  run.end = end;
  run.side_normal = s->normal;
  run.side_into = s->into;
  run.end_normal = p->normal;
  run.end_into = p->into;
  // Each end: a vertex of S, the end edge's piece of P and one plane more,
  // which the line leaves the body through; three edges, not all bevelled.
  const std::array<int, 2> ends{first, last};
  const std::array<int, 2> end_edges{chain.front(), chain.back()};
  for (std::size_t i = 0; i < 2; ++i) {
    const std::vector<int>& faces = body.vertex_faces(ends[i]);
    if (faces.size() != 3) {
      return std::nullopt;
    }
    int cap = -1;
    for (const int f : faces) {
      if (f != side && f != other(end_edges[i])) {
        cap = cap < 0 ? f : -2;
      }
    }
    if (cap < 0) {
      return std::nullopt;
    }
    const std::optional<gp_Pln> plane = face_plane(body.face(cap));
    const gp_Dir out = i == 0 ? t.Reversed() : t;
    if (!plane || !(plane->Axis().Direction().Dot(out) > kOpen)) {
      return std::nullopt;
    }
    run.caps[i] = *plane;
    const std::vector<int> at = edges_at(body, ends[i]);
    if (at.size() != 3) {
      return std::nullopt;
    }
    int bevelled = 0;
    for (const int e : at) {
      if (e < static_cast<int>(owner.size()) && owner[static_cast<std::size_t>(e)] >= 0) {
        ++bevelled;
      }
    }
    if (bevelled == 3) {
      return std::nullopt;
    }
  }
  return run;
}

// The run's bevel as a solid to cut away: the bevel's section (its legs
// `distance` on S and P), closed outside the body, swept along the line and
// cut off a little past the planes at its ends. Its face in the bevel's
// plane is named `name`, the others `other`. Null where it cannot be made.
ShapePtr tool_of(const StraightRun& run, const std::string& name, const std::string& other) {
  const double d = run.distance;
  const gp_Vec a = gp_Vec(run.side_into) * d;
  const gp_Vec b = gp_Vec(run.end_into) * d;
  const gp_Vec ns(run.side_normal);
  const gp_Vec np(run.end_normal);
  const std::array<gp_Vec, 5> section{a, b, b + np * d, (ns + np) * d, a + ns * d};
  double reach = 0.0;
  for (const gp_Vec& v : section) {
    reach = std::max(reach, v.Magnitude());
  }
  const gp_Dir t(gp_Vec(run.start, run.end));
  const double length = run.start.Distance(run.end);
  std::array<double, 2> past{};
  for (std::size_t i = 0; i < 2; ++i) {
    const gp_Dir out = i == 0 ? t.Reversed() : t;
    past[i] = reach / run.caps[i].Axis().Direction().Dot(out) + reach;
  }
  const gp_Pnt origin = run.start.Translated(gp_Vec(t) * -past[0]);
  BRepBuilderAPI_MakePolygon polygon;
  for (const gp_Vec& v : section) {
    polygon.Add(origin.Translated(v));
  }
  polygon.Close();
  if (!polygon.IsDone()) {
    return nullptr;
  }
  const BRepBuilderAPI_MakeFace face(polygon.Wire(), true);
  if (!face.IsDone()) {
    return nullptr;
  }
  BRepPrimAPI_MakePrism prism(face.Face(), gp_Vec(t) * (length + past[0] + past[1]));
  prism.Build();
  if (!prism.IsDone()) {
    return nullptr;
  }
  TopoDS_Shape sweep = prism.Shape();
  for (std::size_t i = 0; i < 2; ++i) {
    // A box past the plane at this end, moved out a little.
    const gp_Dir outward = run.caps[i].Axis().Direction();
    const gp_Pnt at = (i == 0 ? run.start : run.end).Translated(gp_Vec(outward) * (kCapMargin * d));
    const double size = 2.0 * (past[i] + reach);
    const gp_Ax2 frame(at, outward);
    const gp_Pnt corner =
        at.Translated(gp_Vec(frame.XDirection()) * -size + gp_Vec(frame.YDirection()) * -size);
    const TopoDS_Shape box =
        BRepPrimAPI_MakeBox(gp_Ax2(corner, outward, frame.XDirection()), 2.0 * size, 2.0 * size, size).Shape();
    BRepAlgoAPI_Cut cut(sweep, box);
    if (!cut.IsDone() || cut.HasErrors()) {
      return nullptr;
    }
    sweep = cut.Shape();
  }
  int solids = 0;
  for (TopExp_Explorer it(sweep, TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  if (solids != 1) {
    return nullptr;
  }
  // The bevel's plane: through the leg's end on S, square to the line and
  // to the bevel's chord.
  const gp_Vec chord = b - a;
  if (!(chord.Magnitude() > Precision::Confusion())) {
    return nullptr;
  }
  const gp_Dir across(chord.Crossed(gp_Vec(t)));
  const gp_Pnt on = run.start.Translated(a);
  std::vector<Shape::NamedFace> faces;
  int bevels = 0;
  for (TopExp_Explorer it(sweep, TopAbs_FACE); it.More(); it.Next()) {
    const std::optional<gp_Pln> plane = face_plane(TopoDS::Face(it.Current()));
    const bool bevel = plane && std::abs(plane->Axis().Direction().Dot(across)) > 1.0 - kSquare &&
                       std::abs(gp_Vec(on, plane->Location()).Dot(gp_Vec(across))) < kSamePlane * std::max(1.0, d);
    bevels += bevel ? 1 : 0;
    faces.push_back({it.Current(), {bevel ? name : other}});
  }
  if (bevels != 1) {
    return nullptr;
  }
  return std::make_shared<Shape>(sweep, faces);
}

} // namespace

std::vector<StraightRun> straight_runs(const Shape& body, const std::vector<int>& owner,
                                       const std::vector<double>& distances) {
  std::map<int, LineEdge> lines;
  for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    const int s = owner[static_cast<std::size_t>(e)];
    if (s < 0 || s >= static_cast<int>(distances.size()) || !(distances[static_cast<std::size_t>(s)] > 0.0)) {
      continue;
    }
    if (std::optional<LineEdge> line = line_edge(body, e)) {
      lines.emplace(e, *line);
    }
  }
  std::vector<StraightRun> runs;
  if (lines.size() < 3) {
    return runs;
  }
  std::set<int> sides;
  for (const auto& [e, line] : lines) {
    sides.insert(line.faces[0]);
    sides.insert(line.faces[1]);
  }
  std::set<int> taken;
  for (const int side : sides) {
    // The selected straight edges on this plane, by vertex.
    std::map<int, std::vector<int>> at;
    std::vector<int> on;
    for (const auto& [e, line] : lines) {
      if (line.faces[0] == side || line.faces[1] == side) {
        on.push_back(e);
        at[line.vertices[0]].push_back(e);
        at[line.vertices[1]].push_back(e);
      }
    }
    if (on.size() < 3) {
      continue;
    }
    // The edge that continues `e` straight on at vertex `v`, of its set.
    const auto next = [&](int e, int v) {
      const std::vector<int>& here = at[v];
      if (here.size() != 2) {
        return -1;
      }
      const int o = here[0] == e ? here[1] : here[0];
      if (owner[static_cast<std::size_t>(o)] != owner[static_cast<std::size_t>(e)] ||
          std::abs(lines.at(e).direction.Dot(lines.at(o).direction)) < 1.0 - kSquare) {
        return -1;
      }
      return o;
    };
    std::set<int> seen;
    for (const int e : on) {
      if (seen.count(e) != 0) {
        continue;
      }
      // Walked both ways from the edge.
      std::vector<int> chain{e};
      std::set<int> in{e};
      std::array<int, 2> ends{};
      std::array<std::vector<int>, 2> walked;
      for (std::size_t w = 0; w < 2; ++w) {
        int edge = e;
        int vertex = lines.at(e).vertices[w];
        for (int o = next(edge, vertex); o >= 0 && in.count(o) == 0; o = next(edge, vertex)) {
          in.insert(o);
          walked[w].push_back(o);
          const LineEdge& line = lines.at(o);
          vertex = line.vertices[0] == vertex ? line.vertices[1] : line.vertices[0];
          edge = o;
        }
        ends[w] = vertex;
      }
      seen.insert(in.begin(), in.end());
      chain.assign(walked[0].rbegin(), walked[0].rend());
      chain.push_back(e);
      chain.insert(chain.end(), walked[1].begin(), walked[1].end());
      if (chain.size() < 3) {
        continue;
      }
      const int set = owner[static_cast<std::size_t>(e)];
      std::optional<StraightRun> run =
          run_of(body, owner, lines, chain, side, ends[0], ends[1], distances[static_cast<std::size_t>(set)]);
      if (!run) {
        continue;
      }
      for (const int edge : run->edges) {
        if (!taken.insert(edge).second) {
          return {}; // an edge in two runs
        }
      }
      runs.push_back(std::move(*run));
    }
  }
  return runs;
}

ShapePtr cut_straight_runs(const std::string& feature, const Shape& bevelled, const std::vector<StraightRun>& runs) {
  if (runs.empty()) {
    return nullptr;
  }
  const std::string other = face_name(feature, "run_tool");
  std::vector<ShapePtr> tools;
  for (const StraightRun& run : runs) {
    ShapePtr tool = tool_of(run, face_name(feature, "chamfer", run.name), other);
    if (!tool) {
      return nullptr;
    }
    tools.push_back(std::move(tool));
  }
  ShapePtr cutter = tools.front();
  if (tools.size() > 1) {
    NCollection_List<TopoDS_Shape> first;
    NCollection_List<TopoDS_Shape> rest;
    for (const ShapePtr& tool : tools) {
      (first.IsEmpty() ? first : rest).Append(tool->occt());
    }
    BRepAlgoAPI_Fuse fuse;
    fuse.SetArguments(first);
    fuse.SetTools(rest);
    fuse.SetRunParallel(false);
    fuse.Build();
    if (!fuse.IsDone() || fuse.HasErrors()) {
      return nullptr;
    }
    FaceNamer namer(fuse.Shape());
    for (const ShapePtr& tool : tools) {
      namer.carry(fuse, *tool);
    }
    namer.finish();
    cutter = namer.shape();
  }
  const BooleanResult made = boolean(BooleanOp::Cut, {&bevelled}, *cutter);
  if (made.pieces.size() != 1 || made.touched.empty() || !made.touched.front()) {
    return nullptr;
  }
  const ShapePtr result = made.pieces.front().shape;
  // The tool's other faces lie outside the body: none is left; every
  // run's bevel is.
  for (int f = 0; f < result->face_count(); ++f) {
    if (face_matches(result->face_names(f), other)) {
      return nullptr;
    }
  }
  for (const StraightRun& run : runs) {
    const std::string name = face_name(feature, "chamfer", run.name);
    bool held = false;
    for (int f = 0; f < result->face_count() && !held; ++f) {
      held = face_matches(result->face_names(f), name);
    }
    if (!held) {
      return nullptr;
    }
  }
  if (!BRepCheck_Analyzer(result->occt(), true, true).IsValid()) {
    return nullptr;
  }
  return result;
}

} // namespace mitcad::geometry::detail
