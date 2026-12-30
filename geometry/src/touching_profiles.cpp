// SPDX-License-Identifier: MIT
#include "touching_profiles.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <map>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepLProp_CLProps.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_CurveType.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>

#include "history.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

// Two pieces of one sketch curve meeting at a vertex continue each other
// when their tangents there lie within this (radians): the curve was cut
// there, not turned.
constexpr double kPieceAngle = 1.0e-6;
// ... and their curvatures there within this of each other (relative, and
// absolute below 1/mm): the two sides of a cut of one spline agree to
// rounding, two splines of a letter's outline meeting smoothly (a font's
// quadratic pieces) differ by far more.
constexpr double kPieceCurvature = 1.0e-5;

// The sketch curve the wall named `name` grows from: of
// "<feature>:side(<segment>)" the segment's curve (t24.g6.c0 of
// t24.g6.c0[c19,c20]#1, c3 of c3[c1,c2]); empty for any other name. A face
// edge's curve, b{...}, keeps the brackets inside its braces.
std::string side_curve(const std::string& feature, const std::string& name) {
  const std::string prefix = feature + ":side(";
  if (name.size() <= prefix.size() + 1 || name.compare(0, prefix.size(), prefix) != 0 || name.back() != ')') {
    return {};
  }
  const std::string segment = name.substr(prefix.size(), name.size() - prefix.size() - 1);
  int depth = 0;
  for (std::size_t i = 0; i < segment.size(); ++i) {
    const char c = segment[i];
    if (c == '{') {
      ++depth;
    } else if (c == '}') {
      --depth;
    } else if (depth == 0 && (c == '[' || c == '#')) {
      return segment.substr(0, i);
    }
  }
  return segment;
}

using VertexEdges = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// The merged face of regions that touched (mitcad#5615) with the pieces of
// one sketch curve that now meet end to end joined into one edge: where a
// curve between the regions crossed a curve round them (the projected rim
// of a cone across a letter), the letter's outline was cut in two there;
// with the curve between them gone, the outline runs on as the sketch
// draws it, and its wall is one face, not two. Only a vertex where exactly
// two edges meet, two pieces of the same curve (other names) whose
// tangents and curvatures continue each other, goes (OCCT's
// ShapeUpgrade_UnifySameDomain on edges, the pieces' B-splines
// concatenated); the joints between the parts of one piece (a letter's
// splines) stay, as the outline is drawn. A loop of pieces of one closed
// curve keeps one vertex, where its edge starts and ends. Each joined edge
// carries the names of all its pieces.
SweepFace joined_pieces(const std::string& feature, const SweepFace& face) {
  // The names and the curves of each edge.
  ShapeMap named;
  std::vector<std::set<std::string>> names;
  std::vector<std::set<std::string>> curves;
  for (const auto& [edge, name] : face.edges) {
    const std::size_t index = static_cast<std::size_t>(named.Add(edge));
    if (index > curves.size()) {
      names.resize(index);
      curves.resize(index);
    }
    names[index - 1].insert(name);
    curves[index - 1].insert(side_curve(feature, name));
  }
  const auto curve_of = [&](const TopoDS_Shape& edge) -> std::string {
    const int index = named.FindIndex(edge);
    if (index == 0) {
      return {};
    }
    const std::set<std::string>& of = curves[static_cast<std::size_t>(index - 1)];
    return of.size() == 1 ? *of.begin() : std::string();
  };
  // Two pieces of the curve, not two parts of one piece: a piece of a
  // letter's outline is drawn as several parts (its splines), all named
  // after the piece, and the walls of the parts stay apart as they are
  // drawn.
  const auto other_pieces = [&](const TopoDS_Shape& a, const TopoDS_Shape& b) {
    const std::set<std::string>& one = names[static_cast<std::size_t>(named.FindIndex(a) - 1)];
    const std::set<std::string>& two = names[static_cast<std::size_t>(named.FindIndex(b) - 1)];
    return std::none_of(one.begin(), one.end(), [&two](const std::string& n) { return two.count(n) > 0; });
  };
  // Cut from one curve where they meet, not two of its parts joined there
  // (a cut a hair's breadth past a joint of a letter's splines moves to the
  // joint): the curvature runs on, as on the two sides of a cut of one
  // spline, where two splines of a letter's outline meeting there turn
  // apart in it, if not in their tangents.
  const auto cut_there = [](const TopoDS_Edge& a, const TopoDS_Edge& b, const TopoDS_Vertex& at) {
    const BRepAdaptor_Curve ca(a);
    const BRepAdaptor_Curve cb(b);
    if (ca.GetType() == GeomAbs_Line && cb.GetType() == GeomAbs_Line) {
      return true;
    }
    BRepLProp_CLProps pa(ca, BRep_Tool::Parameter(at, a), 2, 1.0e-9);
    BRepLProp_CLProps pb(cb, BRep_Tool::Parameter(at, b), 2, 1.0e-9);
    if (!pa.IsTangentDefined() || !pb.IsTangentDefined()) {
      return false;
    }
    const double ka = std::abs(pa.Curvature());
    const double kb = std::abs(pb.Curvature());
    return std::abs(ka - kb) <= kPieceCurvature * std::max(1.0, std::max(ka, kb));
  };
  VertexEdges vertex_edges;
  TopExp::MapShapesAndUniqueAncestors(face.face, TopAbs_VERTEX, TopAbs_EDGE, vertex_edges);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> keep;
  ShapeMap joins;
  for (int v = 1; v <= vertex_edges.Extent(); ++v) {
    const NCollection_List<TopoDS_Shape>& edges = vertex_edges(v);
    bool join = edges.Extent() == 2 && !edges.First().IsSame(edges.Last()) &&
                !BRep_Tool::Degenerated(TopoDS::Edge(edges.First())) &&
                !BRep_Tool::Degenerated(TopoDS::Edge(edges.Last()));
    if (join) {
      const std::string curve = curve_of(edges.First());
      join = !curve.empty() && curve == curve_of(edges.Last()) && other_pieces(edges.First(), edges.Last()) &&
             cut_there(TopoDS::Edge(edges.First()), TopoDS::Edge(edges.Last()),
                       TopoDS::Vertex(vertex_edges.FindKey(v)));
    }
    if (join) {
      joins.Add(vertex_edges.FindKey(v));
    } else {
      keep.Add(vertex_edges.FindKey(v));
    }
  }
  if (joins.IsEmpty()) {
    return face;
  }
  for (TopExp_Explorer w(face.face, TopAbs_WIRE); w.More(); w.Next()) {
    TopoDS_Shape first;
    bool all = true;
    for (TopExp_Explorer v(w.Current(), TopAbs_VERTEX); v.More() && all; v.Next()) {
      if (first.IsNull()) {
        first = v.Current();
      }
      all = joins.Contains(v.Current());
    }
    if (all && !first.IsNull()) {
      keep.Add(first);
    }
  }
  ShapeUpgrade_UnifySameDomain unify(face.face, true, false, true);
  unify.KeepShapes(keep);
  unify.SetAngularTolerance(kPieceAngle);
  unify.Build();
  TopoDS_Face joined;
  int faces = 0;
  for (TopExp_Explorer f(unify.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    joined = TopoDS::Face(f.Current());
    ++faces;
  }
  if (faces != 1) {
    throw std::runtime_error("the pieces of the profiles' curves could not be joined");
  }
  ShapeMap after;
  TopExp::MapShapes(joined, TopAbs_EDGE, after);
  SweepFace result{joined, {}, face.regions};
  const occ::handle<BRepTools_History> history = unify.History();
  for (const auto& [edge, name] : face.edges) {
    NCollection_List<TopoDS_Shape> images = history->Modified(edge);
    if (images.IsEmpty() && !history->IsRemoved(edge)) {
      images.Append(edge);
    }
    for (const TopoDS_Shape& image : images) {
      const int index = after.FindIndex(image);
      if (index > 0) {
        result.edges.emplace_back(TopoDS::Edge(after(index)), name);
      }
    }
  }
  return result;
}

} // namespace

std::vector<SweepFace> touching_joined(const std::string& feature, std::vector<SweepFace> faces) {
  if (faces.size() < 2) {
    return faces;
  }
  // Faces sharing an edge's name share that piece of a curve.
  std::vector<std::size_t> group(faces.size());
  for (std::size_t i = 0; i < group.size(); ++i) {
    group[i] = i;
  }
  const auto root = [&group](std::size_t i) {
    while (group[i] != i) {
      group[i] = group[group[i]];
      i = group[i];
    }
    return i;
  };
  std::map<std::string, std::size_t> owner;
  bool touching = false;
  for (std::size_t i = 0; i < faces.size(); ++i) {
    for (const auto& edge : faces[i].edges) {
      const auto found = owner.emplace(edge.second, i);
      const std::size_t a = root(i);
      const std::size_t b = root(found.first->second);
      if (a != b) {
        group[std::max(a, b)] = std::min(a, b);
        touching = true;
      }
    }
  }
  if (!touching) {
    return faces;
  }
  std::vector<SweepFace> result;
  for (std::size_t i = 0; i < faces.size(); ++i) {
    if (root(i) != i) {
      continue;
    }
    std::vector<SweepFace> together;
    for (std::size_t j = i; j < faces.size(); ++j) {
      if (root(j) == i) {
        together.push_back(faces[j]);
      }
    }
    if (together.size() == 1) {
      result.push_back(std::move(together.front()));
      continue;
    }
    // Merged with the edges left as they are: the fuse's own joining would
    // join every two edges whose tangents continue, the splines a letter's
    // outline is drawn with as well; joined_pieces joins only the cut ones.
    for (const SweepFace& whole : merged(together, false)) {
      result.push_back(joined_pieces(feature, whole));
    }
  }
  return result;
}

} // namespace mitcad::geometry::detail
