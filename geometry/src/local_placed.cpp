// SPDX-License-Identifier: MIT
// One tool's local boolean placed at the tool's copies (mitcad#6079,
// local_boolean.hpp): the threads of many alike holes intersect the grooves
// of the first one with the body, the others take the faces that gave.
#include "local_boolean.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepTools.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ElSLib.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf2d.hxx>
#include <gp_Vec2d.hxx>

#include "history.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

// How far apart (mm) the points of two sub-shapes may lie for one to be the
// other moved: the kernel's own measure of the same point.
const double kSamePoint = Precision::Confusion();
// How far apart two edges' or surfaces' parameters may lie.
constexpr double kSameParameter = 1.0e-9;

using ShapeToShape = NCollection_DataMap<TopoDS_Shape, TopoDS_Shape, TopTools_ShapeMapHasher>;
using Uses = NCollection_IndexedDataMap<TopoDS_Shape, std::array<int, 2>, TopTools_ShapeMapHasher>;
using EdgeFaces =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// The counterparts of the tool's edges and vertices at a copy, each forward.
struct Counterparts {
  ShapeToShape edges;
  ShapeToShape vertices;
};

bool same_point(const gp_Pnt& from, const gp_Pnt& to, const gp_Trsf& move) {
  return from.Transformed(move).Distance(to) <= kSamePoint;
}

// Whether edge `to` is edge `from` moved: its curve at the same parameters,
// between its vertices.
bool same_edge(const TopoDS_Edge& from, const TopoDS_Edge& to, const gp_Trsf& move) {
  const TopoDS_Edge a = TopoDS::Edge(from.Oriented(TopAbs_FORWARD));
  const TopoDS_Edge b = TopoDS::Edge(to.Oriented(TopAbs_FORWARD));
  if (BRep_Tool::Degenerated(a) != BRep_Tool::Degenerated(b)) {
    return false;
  }
  TopoDS_Vertex a_first, a_last, b_first, b_last;
  TopExp::Vertices(a, a_first, a_last);
  TopExp::Vertices(b, b_first, b_last);
  if (a_first.IsNull() || a_last.IsNull() || b_first.IsNull() || b_last.IsNull() ||
      a_first.IsSame(a_last) != b_first.IsSame(b_last) ||
      !same_point(BRep_Tool::Pnt(a_first), BRep_Tool::Pnt(b_first), move) ||
      !same_point(BRep_Tool::Pnt(a_last), BRep_Tool::Pnt(b_last), move)) {
    return false;
  }
  if (BRep_Tool::Degenerated(a)) {
    return true;
  }
  double af = 0, al = 0, bf = 0, bl = 0;
  const occ::handle<Geom_Curve> ca = BRep_Tool::Curve(a, af, al);
  const occ::handle<Geom_Curve> cb = BRep_Tool::Curve(b, bf, bl);
  if (ca.IsNull() || cb.IsNull() || std::abs(af - bf) > kSameParameter || std::abs(al - bl) > kSameParameter) {
    return false;
  }
  constexpr int kSamples = 8;
  for (int k = 0; k <= kSamples; ++k) {
    const double t = af + (al - af) * k / kSamples;
    if (!same_point(ca->Value(t), cb->Value(t), move)) {
      return false;
    }
  }
  return true;
}

// The point of an elementary surface nearest to `p`; nothing for the other
// kinds.
std::optional<gp_Pnt> nearest_on(const BRepAdaptor_Surface& surface, const gp_Pnt& p) {
  double u = 0, v = 0;
  switch (surface.GetType()) {
  case GeomAbs_Plane:
    ElSLib::Parameters(surface.Plane(), p, u, v);
    return ElSLib::Value(u, v, surface.Plane());
  case GeomAbs_Cylinder:
    ElSLib::Parameters(surface.Cylinder(), p, u, v);
    return ElSLib::Value(u, v, surface.Cylinder());
  case GeomAbs_Cone:
    ElSLib::Parameters(surface.Cone(), p, u, v);
    return ElSLib::Value(u, v, surface.Cone());
  case GeomAbs_Sphere:
    ElSLib::Parameters(surface.Sphere(), p, u, v);
    return ElSLib::Value(u, v, surface.Sphere());
  case GeomAbs_Torus:
    ElSLib::Parameters(surface.Torus(), p, u, v);
    return ElSLib::Value(u, v, surface.Torus());
  default:
    return std::nullopt;
  }
}

// Whether face `to` lies on the surface of face `from` moved: points over
// `from`'s part of it, on the elementary surface, or at the same parameters
// of any other.
bool same_surface(const TopoDS_Face& from, const TopoDS_Face& to, const gp_Trsf& move) {
  const BRepAdaptor_Surface a(from, false);
  const BRepAdaptor_Surface b(to, false);
  if (a.GetType() != b.GetType()) {
    return false;
  }
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(from, u0, u1, v0, v1);
  constexpr int kSteps = 4;
  for (int i = 0; i <= kSteps; ++i) {
    for (int j = 0; j <= kSteps; ++j) {
      const double u = u0 + (u1 - u0) * i / kSteps;
      const double v = v0 + (v1 - v0) * j / kSteps;
      const gp_Pnt p = a.Value(u, v).Transformed(move);
      const gp_Pnt q = nearest_on(b, p).value_or(b.Value(u, v));
      if (p.Distance(q) > kSamePoint) {
        return false;
      }
    }
  }
  return true;
}

std::vector<TopoDS_Edge> edges_of(const TopoDS_Shape& face) {
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    edges.push_back(TopoDS::Edge(e.Current()));
  }
  return edges;
}

// Pairs the edges `from` with edges of `to`, each the other moved and
// running the same way round, into `pairs`. False where one has none.
bool pair_edges(const std::vector<TopoDS_Edge>& from, const std::vector<TopoDS_Edge>& to, const gp_Trsf& move,
                Counterparts& pairs, std::vector<bool>& used) {
  used.assign(to.size(), false);
  for (const TopoDS_Edge& edge : from) {
    bool found = false;
    for (std::size_t j = 0; j < to.size() && !found; ++j) {
      if (used[j] || edge.Orientation() != to[j].Orientation() ||
          (pairs.edges.IsBound(edge) && !pairs.edges.Find(edge).IsSame(to[j])) || !same_edge(edge, to[j], move)) {
        continue;
      }
      used[j] = true;
      found = true;
      pairs.edges.Bind(edge, to[j].Oriented(TopAbs_FORWARD));
      TopoDS_Vertex a_first, a_last, b_first, b_last;
      TopExp::Vertices(TopoDS::Edge(edge.Oriented(TopAbs_FORWARD)), a_first, a_last);
      TopExp::Vertices(TopoDS::Edge(to[j].Oriented(TopAbs_FORWARD)), b_first, b_last);
      pairs.vertices.Bind(a_first, b_first.Oriented(TopAbs_FORWARD));
      pairs.vertices.Bind(a_last, b_last.Oriented(TopAbs_FORWARD));
    }
    if (!found) {
      return false;
    }
  }
  return true;
}

// Whether face `to` is face `from` moved: the same surface, the same edges
// running the same way round (so the material on the same side).
bool same_face(const TopoDS_Face& from, const TopoDS_Face& to, const gp_Trsf& move, Counterparts& pairs) {
  const std::vector<TopoDS_Edge> a = edges_of(from);
  const std::vector<TopoDS_Edge> b = edges_of(to);
  if (a.size() != b.size() || !same_surface(from, to, move)) {
    return false;
  }
  Counterparts found = pairs;
  std::vector<bool> used;
  if (!pair_edges(a, b, move, found, used)) {
    return false;
  }
  pairs = found;
  return true;
}

// Where a tool can meet the body: within the box of its faces, which are
// bounded by their surfaces' poles, and within its reach.
struct Reach {
  Bnd_Box tool;
  Bnd_Box all;

  bool out(const Bnd_Box& box) const { return box.IsOut(tool) || box.IsOut(all); }
};

// A shape's faces and edges with their boxes.
struct Boxed {
  explicit Boxed(const TopoDS_Shape& shape) {
    TopExp::MapShapes(shape, TopAbs_FACE, faces);
    TopExp::MapShapes(shape, TopAbs_EDGE, edges);
    for (int i = 1; i <= faces.Extent(); ++i) {
      face_boxes.push_back(box_of(faces(i)));
    }
    for (int i = 1; i <= edges.Extent(); ++i) {
      edge_boxes.push_back(box_of(edges(i)));
    }
  }

  static Bnd_Box box_of(const TopoDS_Shape& shape) {
    Bnd_Box box;
    BRepBndLib::Add(shape, box, false);
    return box;
  }

  TopoDS_Face face(int index) const { return TopoDS::Face(faces(index + 1)); }

  // The face's edges in a tool's reach.
  std::vector<TopoDS_Edge> edges_near(int index, const Reach& reach) const {
    std::vector<TopoDS_Edge> found;
    for (const TopoDS_Edge& edge : edges_of(faces(index + 1))) {
      if (!reach.out(edge_boxes[static_cast<std::size_t>(edges.FindIndex(edge) - 1)])) {
        found.push_back(edge);
      }
    }
    return found;
  }

  ShapeMap faces;
  ShapeMap edges;
  std::vector<Bnd_Box> face_boxes;
  std::vector<Bnd_Box> edge_boxes;
};

// A face near the tool that its boolean left alone.
struct LeftAlone {
  TopoDS_Face face;
  std::vector<TopoDS_Edge> near_edges;
};

// A face the boolean changed only within its outline (mitcad#6091): the
// block's top that alike holes share, its edge at one hole cut by the
// grooves that run out through it. Some of its wires stay, the others gave
// way to new ones.
struct Outline {
  // The body's face and the one the boolean made of it.
  TopoDS_Face face;
  TopoDS_Face made;
  // The edges of the wires that went, oriented as in the face.
  std::vector<TopoDS_Edge> gone;
  // The face's edges in the tool's reach.
  std::vector<TopoDS_Edge> near_edges;
  // The new wires, oriented as in `made`.
  std::vector<TopoDS_Wire> wires;
};

// What the tool's boolean did, to be placed at its copies.
struct Pattern {
  // The body's faces it took, but for those of `outlines`.
  std::vector<TopoDS_Face> taken;
  std::vector<Outline> outlines;
  std::vector<LeftAlone> left_alone;
  // The faces it made, each with the one of `taken` it is a piece of (-1:
  // the tool's), and after them the wires of `outlines`, in their order.
  TopoDS_Compound made;
  std::vector<int> origins;
  // The edges and vertices those share with the body's other faces, which
  // stay: there the copies' faces join the body.
  std::vector<TopoDS_Edge> rim;
  std::vector<TopoDS_Vertex> rim_vertices;
  // The faces it made, but for those of `outlines`: they lie in the tool's
  // reach, apart from the copies'.
  ShapeMap own;
};

std::vector<TopoDS_Wire> wires_of(const TopoDS_Shape& face) {
  std::vector<TopoDS_Wire> wires;
  for (TopoDS_Iterator it(face); it.More(); it.Next()) {
    if (it.Value().ShapeType() == TopAbs_WIRE) {
      wires.push_back(TopoDS::Wire(it.Value()));
    }
  }
  return wires;
}

// What the boolean changed of `face`, of which it made `made` alone: which
// wires went and which are new. Nothing where no wire stays, or where an
// edge of those is a seam of the face: the face is then placed whole.
std::optional<Outline> outline_of(const TopoDS_Face& face, const TopoDS_Face& made) {
  Outline outline;
  outline.face = face;
  outline.made = made;
  ShapeMap before;
  ShapeMap after;
  TopExp::MapShapes(face, TopAbs_EDGE, before);
  TopExp::MapShapes(made, TopAbs_EDGE, after);
  ShapeMap in_new_wires;
  for (const TopoDS_Wire& wire : wires_of(made)) {
    const std::vector<TopoDS_Edge> edges = edges_of(wire);
    if (std::all_of(edges.begin(), edges.end(), [&](const TopoDS_Edge& e) { return before.Contains(e); })) {
      continue;
    }
    if (std::any_of(edges.begin(), edges.end(), [&](const TopoDS_Edge& e) { return BRep_Tool::IsClosed(e, made); })) {
      return std::nullopt;
    }
    outline.wires.push_back(wire);
    TopExp::MapShapes(wire, TopAbs_EDGE, in_new_wires);
  }
  bool stays = false;
  for (const TopoDS_Wire& wire : wires_of(face)) {
    const std::vector<TopoDS_Edge> edges = edges_of(wire);
    if (std::all_of(edges.begin(), edges.end(),
                    [&](const TopoDS_Edge& e) { return after.Contains(e) && !in_new_wires.Contains(e); })) {
      stays = true;
      continue;
    }
    if (std::any_of(edges.begin(), edges.end(), [&](const TopoDS_Edge& e) { return BRep_Tool::IsClosed(e, face); })) {
      return std::nullopt;
    }
    outline.gone.insert(outline.gone.end(), edges.begin(), edges.end());
  }
  if (!stays || outline.gone.empty()) {
    return std::nullopt;
  }
  return outline;
}

std::optional<Pattern> pattern_of(const Shape& body, const Reach& reach, const LocalPieces& pieces) {
  Pattern pattern;
  const Boxed boxed(body.occt());
  // The pieces made of each of the body's faces, and where each lies in
  // `pattern.taken` (kOutline: in `pattern.outlines`).
  constexpr int kStays = -1;
  constexpr int kOutline = -2;
  std::vector<int> taken_at(static_cast<std::size_t>(boxed.faces.Extent()), kStays);
  std::vector<std::vector<TopoDS_Face>> made_of(taken_at.size());
  for (const LocalPiece& piece : pieces.made) {
    if (piece.origin >= 0) {
      made_of[static_cast<std::size_t>(piece.origin)].push_back(piece.face);
    }
  }
  for (const int index : pieces.taken) {
    const std::vector<TopoDS_Face>& own = made_of[static_cast<std::size_t>(index)];
    if (own.size() == 1) {
      if (std::optional<Outline> outline = outline_of(boxed.face(index), own.front())) {
        outline->near_edges = boxed.edges_near(index, reach);
        pattern.outlines.push_back(std::move(*outline));
        taken_at[static_cast<std::size_t>(index)] = kOutline;
        continue;
      }
    }
    taken_at[static_cast<std::size_t>(index)] = static_cast<int>(pattern.taken.size());
    pattern.taken.push_back(boxed.face(index));
  }
  for (const int index : pieces.near_kept) {
    pattern.left_alone.push_back({boxed.face(index), boxed.edges_near(index, reach)});
  }
  std::vector<TopoDS_Shape> made;
  for (const LocalPiece& piece : pieces.made) {
    const int origin = piece.origin < 0 ? -1 : taken_at[static_cast<std::size_t>(piece.origin)];
    if (piece.origin >= 0 && origin == kOutline) {
      continue;
    }
    if (piece.origin >= 0 && origin < 0) {
      return std::nullopt;
    }
    made.push_back(piece.face);
    pattern.origins.push_back(origin);
  }
  if (made.empty()) {
    return std::nullopt;
  }
  for (const Outline& outline : pattern.outlines) {
    made.insert(made.end(), outline.wires.begin(), outline.wires.end());
  }
  pattern.made = compound_of(made);
  TopExp::MapShapes(pattern.made, TopAbs_FACE, pattern.own);
  ShapeMap staying_edges;
  ShapeMap staying_vertices;
  for (int i = 0; i < boxed.faces.Extent(); ++i) {
    if (taken_at[static_cast<std::size_t>(i)] == kStays) {
      TopExp::MapShapes(boxed.faces(i + 1), TopAbs_EDGE, staying_edges);
      TopExp::MapShapes(boxed.faces(i + 1), TopAbs_VERTEX, staying_vertices);
    }
  }
  // (Of a face changed within its outline the other wires stay.)
  for (const Outline& outline : pattern.outlines) {
    for (const TopoDS_Wire& wire : wires_of(outline.made)) {
      if (std::none_of(outline.wires.begin(), outline.wires.end(),
                       [&](const TopoDS_Wire& changed) { return changed.IsSame(wire); })) {
        TopExp::MapShapes(wire, TopAbs_EDGE, staying_edges);
        TopExp::MapShapes(wire, TopAbs_VERTEX, staying_vertices);
      }
    }
  }
  ShapeMap edges;
  ShapeMap vertices;
  TopExp::MapShapes(pattern.made, TopAbs_EDGE, edges);
  TopExp::MapShapes(pattern.made, TopAbs_VERTEX, vertices);
  for (int i = 1; i <= edges.Extent(); ++i) {
    if (staying_edges.Contains(edges(i))) {
      pattern.rim.push_back(TopoDS::Edge(edges(i)));
    }
  }
  for (int i = 1; i <= vertices.Extent(); ++i) {
    if (staying_vertices.Contains(vertices(i))) {
      pattern.rim_vertices.push_back(TopoDS::Vertex(vertices(i)));
    }
  }
  return pattern;
}

// An edge or a vertex of the body at a copy and the one that replaces it,
// both forward.
struct Replaced {
  TopoDS_Shape old;
  TopoDS_Shape now;
};

// A face of the body changed within its outline at a copy: the wires it
// loses there and those it gets.
struct Reoutlined {
  int face = -1;
  std::vector<TopoDS_Wire> gone;
  std::vector<TopoDS_Wire> wires;
};

// The pattern at one copy.
struct Placement {
  // Why it is not placed; empty where it is.
  std::string refused = "failed";
  // The body's faces it takes, in the order of Pattern::taken.
  std::vector<int> taken;
  // The body's faces it changes within their outlines, in the order of
  // Pattern::outlines.
  std::vector<Reoutlined> outlines;
  // Its faces, in the order of Pattern::origins.
  std::vector<TopoDS_Face> made;
  std::vector<Replaced> edges;
  std::vector<Replaced> vertices;
};

// The counterpart of a face changed within its outline: face `index` of the
// body where it lies on that face's surface moved (the same face, where the
// tool and the copy share it) and has the wires that went, moved, and the
// same edges near the copy as the face near the tool.
std::optional<Reoutlined> same_outline(const Outline& outline, const Boxed& body, int index, const Reach& reach,
                                       const gp_Trsf& move, Counterparts& pairs) {
  const TopoDS_Face face = body.face(index);
  const std::vector<TopoDS_Edge> near_edges = body.edges_near(index, reach);
  if (near_edges.size() != outline.near_edges.size() || !same_surface(outline.face, face, move)) {
    return std::nullopt;
  }
  Counterparts found = pairs;
  std::vector<bool> used;
  if (!pair_edges(outline.gone, edges_of(face), move, found, used) ||
      !pair_edges(outline.near_edges, near_edges, move, found, used)) {
    return std::nullopt;
  }
  ShapeMap gone;
  for (const TopoDS_Edge& edge : outline.gone) {
    gone.Add(found.edges.Find(edge));
  }
  Reoutlined at;
  at.face = index;
  for (const TopoDS_Wire& wire : wires_of(face)) {
    const std::vector<TopoDS_Edge> edges = edges_of(wire);
    const auto going =
        std::count_if(edges.begin(), edges.end(), [&](const TopoDS_Edge& e) { return gone.Contains(e); });
    if (going == 0) {
      continue;
    }
    if (static_cast<std::size_t>(going) != edges.size()) {
      return std::nullopt;
    }
    at.gone.push_back(wire);
  }
  pairs = found;
  return at;
}

// Gives the edges of a face's new wires at a copy (`moved` tells an edge's
// copy) their curves on the body's face there: those on the face at the
// tool, moved over the surface's parameters as the curves of an edge that
// went tell. Checked at points of each edge; false where they do not lie on
// it.
template <class Moved>
bool curves_on(const Outline& outline, const TopoDS_Face& face, const Counterparts& pairs, const Moved& moved) {
  constexpr int kSamples = 8;
  const TopoDS_Edge& from = outline.gone.front();
  double f0 = 0, l0 = 0, f1 = 0, l1 = 0;
  const occ::handle<Geom2d_Curve> a = BRep_Tool::CurveOnSurface(from, outline.face, f0, l0);
  const occ::handle<Geom2d_Curve> b = BRep_Tool::CurveOnSurface(TopoDS::Edge(pairs.edges.Find(from)), face, f1, l1);
  if (a.IsNull() || b.IsNull()) {
    return false;
  }
  // From the edge's first point to the farthest of the others.
  const gp_Pnt2d start = a->Value(f0);
  double at = f0;
  for (int k = 1; k <= kSamples; ++k) {
    const double t = f0 + (l0 - f0) * k / kSamples;
    if (start.Distance(a->Value(t)) > start.Distance(a->Value(at))) {
      at = t;
    }
  }
  const gp_Vec2d along(start, a->Value(at));
  const gp_Vec2d along_there(b->Value(f0), b->Value(at));
  if (along.Magnitude() <= kSameParameter || along_there.Magnitude() <= kSameParameter) {
    return false;
  }
  gp_Trsf2d turn;
  turn.SetRotation(start, along.Angle(along_there));
  gp_Trsf2d over;
  over.SetTranslation(gp_Vec2d(start, b->Value(f0)));
  over.Multiply(turn);
  TopLoc_Location location;
  const occ::handle<Geom_Surface> stored = BRep_Tool::Surface(face, location);
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  for (const TopoDS_Wire& wire : outline.wires) {
    for (const TopoDS_Edge& edge : edges_of(wire)) {
      const TopoDS_Edge now = moved(edge);
      double first = 0, last = 0, c0 = 0, c1 = 0;
      const occ::handle<Geom2d_Curve> on = BRep_Tool::CurveOnSurface(edge, outline.made, first, last);
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(now, c0, c1);
      if (on.IsNull() || curve.IsNull()) {
        return false;
      }
      const occ::handle<Geom2d_Curve> there = occ::down_cast<Geom2d_Curve>(on->Transformed(over));
      for (int k = 0; k <= kSamples; ++k) {
        const double t = first + (last - first) * k / kSamples;
        const gp_Pnt2d uv = there->Value(t);
        if (surface->Value(uv.X(), uv.Y()).Distance(curve->Value(t)) > kSamePoint + BRep_Tool::Tolerance(now)) {
          return false;
        }
      }
      BRep_Builder().UpdateEdge(now, there, stored, location, BRep_Tool::Tolerance(now));
    }
  }
  return true;
}

// Whether a face near a copy that the pattern does not take is out of the
// copy's reach, as a face the tool left alone is out of the tool's: that
// face moved, whole (the turns of the grooves' batch before, mitcad#6091),
// or on its surface moved with the same edges near the copy, one of them
// the rim, so that both cover the same part of the surface there.
bool left_alone_too(const Boxed& body, int index, const Reach& reach, const Pattern& pattern, const gp_Trsf& move,
                    const ShapeMap& rim) {
  const TopoDS_Face face = body.face(index);
  if (std::any_of(pattern.left_alone.begin(), pattern.left_alone.end(), [&](const LeftAlone& other) {
        Counterparts pairs;
        return same_face(other.face, face, move, pairs);
      })) {
    return true;
  }
  const std::vector<TopoDS_Edge> near_edges = body.edges_near(index, reach);
  if (std::none_of(near_edges.begin(), near_edges.end(),
                   [&](const TopoDS_Edge& edge) { return rim.Contains(edge); })) {
    return false;
  }
  return std::any_of(pattern.left_alone.begin(), pattern.left_alone.end(), [&](const LeftAlone& other) {
    if (other.near_edges.size() != near_edges.size() || !same_surface(other.face, face, move)) {
      return false;
    }
    Counterparts pairs;
    std::vector<bool> used;
    return pair_edges(other.near_edges, near_edges, move, pairs, used);
  });
}

// The pattern moved to a copy, where the body there is the body at the tool
// moved. `body` holds the tool's own boolean already.
Placement place(const Boxed& body, const Pattern& pattern, const PlacedCopy& copy) {
  Placement placement;
  const Reach reach{local_tool_box(copy.tool), copy.reach};
  std::vector<int> near_faces;
  for (std::size_t i = 0; i < body.face_boxes.size(); ++i) {
    if (!reach.out(body.face_boxes[i]) && !pattern.own.Contains(body.faces(static_cast<int>(i) + 1))) {
      near_faces.push_back(static_cast<int>(i));
    }
  }
  Counterparts pairs;
  for (const TopoDS_Face& face : pattern.taken) {
    const auto found = std::find_if(near_faces.begin(), near_faces.end(), [&](int index) {
      return std::find(placement.taken.begin(), placement.taken.end(), index) == placement.taken.end() &&
             same_face(face, body.face(index), copy.move, pairs);
    });
    if (found == near_faces.end()) {
      placement.refused = "other-faces";
      return placement;
    }
    placement.taken.push_back(*found);
  }
  const auto changed = [&](int index) {
    return std::find(placement.taken.begin(), placement.taken.end(), index) != placement.taken.end() ||
           std::any_of(placement.outlines.begin(), placement.outlines.end(),
                       [&](const Reoutlined& other) { return other.face == index; });
  };
  for (const Outline& outline : pattern.outlines) {
    std::optional<Reoutlined> found;
    for (std::size_t i = 0; i < near_faces.size() && !found; ++i) {
      if (!changed(near_faces[i])) {
        found = same_outline(outline, body, near_faces[i], reach, copy.move, pairs);
      }
    }
    if (!found) {
      placement.refused = "other-outline";
      return placement;
    }
    placement.outlines.push_back(std::move(*found));
  }
  ShapeMap rim;
  for (const TopoDS_Edge& edge : pattern.rim) {
    if (!pairs.edges.IsBound(edge)) {
      placement.refused = "rim";
      return placement;
    }
    rim.Add(pairs.edges.Find(edge));
  }
  for (const TopoDS_Vertex& vertex : pattern.rim_vertices) {
    if (!pairs.vertices.IsBound(vertex)) {
      placement.refused = "rim";
      return placement;
    }
  }
  for (const int index : near_faces) {
    if (!changed(index) && !left_alone_too(body, index, reach, pattern, copy.move, rim)) {
      placement.refused = "near-face";
      return placement;
    }
  }
  // (Copies of their own, curves and surfaces too: the rim's get the curves
  // on the body's faces below.)
  BRepBuilderAPI_Transform moved(pattern.made, copy.move, true);
  if (!moved.IsDone()) {
    placement.refused = "move";
    return placement;
  }
  own_pcurves(moved.Shape());
  std::vector<TopoDS_Wire> wires;
  for (TopoDS_Iterator it(moved.Shape()); it.More(); it.Next()) {
    if (it.Value().ShapeType() == TopAbs_WIRE) {
      wires.push_back(TopoDS::Wire(it.Value()));
    } else {
      placement.made.push_back(TopoDS::Face(it.Value()));
    }
  }
  std::size_t outline_wires = 0;
  for (const Outline& outline : pattern.outlines) {
    outline_wires += outline.wires.size();
  }
  if (placement.made.size() != pattern.origins.size() || wires.size() != outline_wires) {
    placement.refused = "move";
    return placement;
  }
  auto next = wires.begin();
  for (std::size_t i = 0; i < pattern.outlines.size(); ++i) {
    const Outline& outline = pattern.outlines[i];
    Reoutlined& at = placement.outlines[i];
    for (std::size_t w = 0; w < outline.wires.size(); ++w) {
      at.wires.push_back(*next++);
    }
    const TopoDS_Face face = body.face(at.face);
    const auto copy_of = [&](const TopoDS_Edge& edge) {
      return TopoDS_Edge(TopoDS::Edge(moved.ModifiedShape(edge).Oriented(TopAbs_FORWARD)));
    };
    // (On a plane the kernel works out the curves an edge does not have.)
    if (!curves_on(outline, face, pairs, copy_of) &&
        BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
      placement.refused = "outline-curves";
      return placement;
    }
  }
  for (const TopoDS_Edge& edge : pattern.rim) {
    placement.edges.push_back({pairs.edges.Find(edge), moved.ModifiedShape(edge).Oriented(TopAbs_FORWARD)});
  }
  for (const TopoDS_Vertex& vertex : pattern.rim_vertices) {
    placement.vertices.push_back({pairs.vertices.Find(vertex), moved.ModifiedShape(vertex).Oriented(TopAbs_FORWARD)});
  }
  placement.refused.clear();
  return placement;
}

// Gives the edge that replaces `old` the curve `old` has on a face of the
// body that stays: both run through the same points at the same parameters
// (same_edge). False where it cannot.
bool take_curve_on(const TopoDS_Edge& now, const TopoDS_Edge& old, const TopoDS_Face& face) {
  if (BRep_Tool::IsClosed(old, face)) {
    return false;
  }
  double first = 0, last = 0;
  bool stored = false;
  const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(old, face, first, last, &stored);
  if (curve.IsNull()) {
    return false;
  }
  if (stored) {
    TopLoc_Location location;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
    BRep_Builder().UpdateEdge(now, occ::down_cast<Geom2d_Curve>(curve->Copy()), surface, location,
                              BRep_Tool::Tolerance(old));
  }
  return true;
}

// A face of the body with the wires that go left out and the new ones in
// their place, on its own surface.
TopoDS_Face with_wires(const TopoDS_Face& face, const std::vector<const Reoutlined*>& changes) {
  BRep_Builder builder;
  TopoDS_Face made = TopoDS::Face(face.EmptyCopied());
  builder.NaturalRestriction(made, false);
  ShapeMap gone;
  for (const Reoutlined* change : changes) {
    for (const TopoDS_Wire& wire : change->gone) {
      gone.Add(wire);
    }
  }
  // (The builder takes the parts as the face is oriented and located.)
  for (TopoDS_Iterator it(face); it.More(); it.Next()) {
    if (!gone.Contains(it.Value())) {
      builder.Add(made, it.Value());
    }
  }
  for (const Reoutlined* change : changes) {
    for (const TopoDS_Wire& wire : change->wires) {
      builder.Add(made, wire);
    }
  }
  return made;
}

// Whether every edge of the faces has one face on each side.
bool closed(const std::vector<TopoDS_Shape>& faces) {
  Uses uses;
  for (const TopoDS_Shape& face : faces) {
    for (const TopoDS_Edge& edge : edges_of(face)) {
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      if (edge.Orientation() != TopAbs_FORWARD && edge.Orientation() != TopAbs_REVERSED) {
        return false;
      }
      const int index = uses.Contains(edge) ? uses.FindIndex(edge) : uses.Add(edge, std::array<int, 2>{0, 0});
      uses.ChangeFromIndex(index)[edge.Orientation() == TopAbs_FORWARD ? 0 : 1] += 1;
    }
  }
  for (int i = 1; i <= uses.Extent(); ++i) {
    if (uses.FindFromIndex(i) != std::array<int, 2>{1, 1}) {
      return false;
    }
  }
  return true;
}

// `body` with the placements that are not refused in it; null where that is
// no closed, valid solid of one shell.
ShapePtr with_placements(const Shape& body, const Boxed& boxed, std::vector<Placement>& placements,
                         const std::vector<int>& origins, const std::vector<PlacedCopy>& copies) {
  int solids = 0;
  int shells = 0;
  for (TopExp_Explorer s(body.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  for (TopExp_Explorer s(body.occt(), TopAbs_SHELL); s.More(); s.Next()) {
    ++shells;
  }
  if (solids != 1 || shells != 1) {
    return nullptr;
  }
  // The faces they take, and the edges and vertices they replace: no two
  // the same ones.
  std::vector<bool> taken(static_cast<std::size_t>(boxed.faces.Extent()), false);
  // The changes within each face's outline: several copies', at apart wires.
  std::vector<std::vector<const Reoutlined*>> outlined(taken.size());
  ShapeMap gone_wires;
  ShapeMap replaced;
  for (Placement& p : placements) {
    if (!p.refused.empty()) {
      continue;
    }
    const bool shared =
        std::any_of(p.taken.begin(), p.taken.end(),
                    [&](int i) {
                      return taken[static_cast<std::size_t>(i)] || !outlined[static_cast<std::size_t>(i)].empty();
                    }) ||
        std::any_of(p.outlines.begin(), p.outlines.end(),
                    [&](const Reoutlined& o) {
                      return taken[static_cast<std::size_t>(o.face)] ||
                             std::any_of(o.gone.begin(), o.gone.end(),
                                         [&](const TopoDS_Wire& w) { return gone_wires.Contains(w); });
                    }) ||
        std::any_of(p.edges.begin(), p.edges.end(), [&](const Replaced& r) { return replaced.Contains(r.old); }) ||
        std::any_of(p.vertices.begin(), p.vertices.end(),
                    [&](const Replaced& r) { return replaced.Contains(r.old); });
    if (shared) {
      p.refused = "shared-faces";
      continue;
    }
    for (const int i : p.taken) {
      taken[static_cast<std::size_t>(i)] = true;
    }
    for (const Reoutlined& o : p.outlines) {
      outlined[static_cast<std::size_t>(o.face)].push_back(&o);
      for (const TopoDS_Wire& wire : o.gone) {
        gone_wires.Add(wire);
      }
    }
    for (const std::vector<Replaced>* list : {&p.edges, &p.vertices}) {
      for (const Replaced& r : *list) {
        replaced.Add(r.old);
      }
    }
  }
  // The rims joined to the faces that stay: each keeps its surface and gets
  // the placed faces' edges and vertices in place of its own.
  EdgeFaces faces_at;
  TopExp::MapShapesAndAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_at);
  occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
  BRep_Builder builder;
  std::vector<TopoDS_Shape> to_check;
  for (const Placement& p : placements) {
    if (!p.refused.empty()) {
      continue;
    }
    ShapeMap rim;
    for (const Replaced& r : p.edges) {
      const TopoDS_Edge old = TopoDS::Edge(r.old);
      const TopoDS_Edge now = TopoDS::Edge(r.now);
      for (const TopoDS_Shape& face : faces_at.FindFromKey(old)) {
        if (!taken[static_cast<std::size_t>(boxed.faces.FindIndex(face) - 1)] &&
            !take_curve_on(now, old, TopoDS::Face(face))) {
          return nullptr;
        }
      }
      builder.UpdateEdge(now, BRep_Tool::Tolerance(old));
      reshape->Replace(old, now);
      rim.Add(now);
    }
    for (const Replaced& r : p.vertices) {
      const TopoDS_Vertex old = TopoDS::Vertex(r.old);
      const TopoDS_Vertex now = TopoDS::Vertex(r.now);
      builder.UpdateVertex(now, BRep_Tool::Tolerance(old) + BRep_Tool::Pnt(old).Distance(BRep_Tool::Pnt(now)));
      reshape->Replace(old, now);
    }
    for (const TopoDS_Face& face : p.made) {
      const std::vector<TopoDS_Edge> edges = edges_of(face);
      if (std::any_of(edges.begin(), edges.end(), [&](const TopoDS_Edge& e) { return rim.Contains(e); })) {
        to_check.push_back(face);
      }
    }
  }
  // The result's faces, each with the body's face whose names it has, or
  // the copy whose name.
  struct Named {
    int face = -1;
    int copy = -1;
  };
  std::vector<TopoDS_Shape> faces;
  std::vector<Named> named;
  for (TopExp_Explorer f(body.occt(), TopAbs_FACE); f.More(); f.Next()) {
    const int index = boxed.faces.FindIndex(f.Current()) - 1;
    if (taken[static_cast<std::size_t>(index)]) {
      continue;
    }
    TopoDS_Shape face = f.Current();
    const std::vector<const Reoutlined*>& changes = outlined[static_cast<std::size_t>(index)];
    if (!changes.empty()) {
      face = with_wires(TopoDS::Face(face), changes);
    }
    ShapeMap own;
    TopExp::MapShapes(face, TopAbs_EDGE, own);
    TopExp::MapShapes(face, TopAbs_VERTEX, own);
    bool touched = false;
    for (int i = 1; i <= own.Extent() && !touched; ++i) {
      touched = replaced.Contains(own(i));
    }
    if (touched) {
      face = reshape->Apply(face);
      if (face.IsNull() || face.ShapeType() != TopAbs_FACE) {
        return nullptr;
      }
    }
    if (touched || !changes.empty()) {
      to_check.push_back(face);
    }
    faces.push_back(face);
    named.push_back({index, -1});
  }
  for (std::size_t c = 0; c < placements.size(); ++c) {
    const Placement& p = placements[c];
    if (!p.refused.empty()) {
      continue;
    }
    for (std::size_t i = 0; i < p.made.size(); ++i) {
      faces.push_back(p.made[i]);
      named.push_back(origins[i] < 0 ? Named{-1, static_cast<int>(c)}
                                     : Named{p.taken[static_cast<std::size_t>(origins[i])], -1});
    }
  }
  // Closed, and the faces along the rims valid (the others are the tool's
  // own, moved, or the body's as they were).
  if (!closed(faces) || (!to_check.empty() && !is_valid(compound_of(to_check)))) {
    return nullptr;
  }
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  for (const TopoDS_Shape& face : faces) {
    builder.Add(shell, face);
  }
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  FaceNamer namer(compound_of({solid}));
  for (std::size_t i = 0; i < faces.size(); ++i) {
    if (named[i].copy >= 0) {
      namer.add(faces[i], copies[static_cast<std::size_t>(named[i].copy)].name);
      continue;
    }
    for (const std::string& name : body.face_names(named[i].face)) {
      namer.add(faces[i], name);
    }
  }
  return namer.shape_with_face_names();
}

} // namespace

std::optional<PlacedResult> local_boolean_placed(const Shape& body, const NamedTool& tool, const Bnd_Box& reach,
                                                 const std::vector<PlacedCopy>& copies, LocalOperation operation,
                                                 const SideBySide& side_by_side) {
  const std::optional<LocalPieces> pieces = local_boolean_pieces(body, tool, operation);
  if (!pieces) {
    return std::nullopt;
  }
  PlacedResult result{pieces->shape, std::vector<bool>(copies.size(), false), std::string()};
  // (Where the kernel fails at the copies the tool's own boolean stands,
  // and the caller applies each copy.)
  try {
    const std::optional<Pattern> pattern = pattern_of(body, Reach{local_tool_box(tool.shape), reach}, *pieces);
    if (!pattern) {
      result.refused = "pattern";
      return result;
    }
    const Boxed boxed(pieces->shape->occt());
    std::vector<Placement> placements(copies.size());
    side_by_side(copies.size(), [&](std::size_t c) { placements[c] = place(boxed, *pattern, copies[c]); });
    throw_if_cancelled();
    const auto placed = [](const Placement& p) { return p.refused.empty(); };
    if (std::any_of(placements.begin(), placements.end(), placed)) {
      const ShapePtr shape = with_placements(*pieces->shape, boxed, placements, pattern->origins, copies);
      if (!shape) {
        result.refused = "result";
        return result;
      }
      result.shape = shape;
    }
    for (std::size_t c = 0; c < copies.size(); ++c) {
      result.placed[c] = placed(placements[c]);
      if (!result.placed[c] && result.refused.empty()) {
        result.refused = placements[c].refused;
      }
    }
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    return PlacedResult{pieces->shape, std::vector<bool>(copies.size(), false), "failed"};
  }
  return result;
}

} // namespace mitcad::geometry::detail
