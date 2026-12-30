// SPDX-License-Identifier: MIT
#include "mitcad/geometry/item_origin.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <limits>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "mitcad/geometry/naming.hpp"

namespace mitcad::geometry {
namespace {

using Kind = ItemOrigin::Kind;

ItemOrigin origin_of(Kind kind, std::string name = {}) {
  ItemOrigin origin;
  origin.kind = kind;
  origin.name = std::move(name);
  return origin;
}

// The item found on the body before: the same name, or another.
ItemOrigin found_as(const std::string& name, const std::string& before) {
  if (before.empty()) {
    return origin_of(Kind::Lost);
  }
  return origin_of(before == name ? Kind::Same : Kind::Modified, before);
}

// Where no one item is told: the name as it is when the body before
// resolves it (a reference to several items there, as a definition may
// hold one), none otherwise.
ItemOrigin as_named(bool resolves, const std::string& name) {
  return resolves ? origin_of(Kind::Same, name) : origin_of(Kind::Lost);
}

// A face name without its last piece number "#k"; empty when it ends in
// none (a "#k" inside its key, an edge's, is not one).
std::string whole_of(const std::string& name) {
  const std::size_t hash = name.rfind('#');
  if (hash == std::string::npos || hash + 1 >= name.size() ||
      !std::all_of(name.begin() + static_cast<std::ptrdiff_t>(hash + 1), name.end(),
                   [](char c) { return c >= '0' && c <= '9'; })) {
    return {};
  }
  return name.substr(0, hash);
}

// A face of the result on the body before, by name: the narrowest name
// the body before has (the name itself, or the face it is a piece of, a
// split's "#k" taken off one after another) and the widest (with every
// piece of that face the body before has). Both empty when the body before
// has no such face: the feature made it.
struct FaceBefore {
  std::string narrow;
  std::string wide;
};

FaceBefore face_before(const Shape& before, const std::string& name) {
  FaceBefore found;
  for (std::string current = name; !current.empty(); current = whole_of(current)) {
    if (!before.matching_faces(current).empty()) {
      if (found.narrow.empty()) {
        found.narrow = current;
      }
      found.wide = current;
    } else if (!found.narrow.empty()) {
      break;
    }
  }
  return found;
}

// A point inside a face: the cell centre of a grid of its parameters that
// falls in it nearest to the parameters' middle, or that middle.
gp_Pnt inner_point(const TopoDS_Face& face) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const BRepAdaptor_Surface surface(face, false);
  const double um = 0.5 * (u0 + u1);
  const double vm = 0.5 * (v0 + v1);
  if (!(u1 > u0) || !(v1 > v0)) {
    return surface.Value(um, vm);
  }
  BRepTopAdaptor_FClass2d inside(face, Precision::PConfusion());
  constexpr int kCells = 7;
  std::optional<gp_Pnt2d> best;
  double closest = std::numeric_limits<double>::infinity();
  for (int i = 0; i < kCells; ++i) {
    for (int j = 0; j < kCells; ++j) {
      const gp_Pnt2d uv(u0 + (u1 - u0) * (i + 0.5) / kCells, v0 + (v1 - v0) * (j + 0.5) / kCells);
      const double off = uv.SquareDistance(gp_Pnt2d(um, vm));
      if (off < closest && inside.Perform(uv) == TopAbs_IN) {
        closest = off;
        best = uv;
      }
    }
  }
  return best ? surface.Value(best->X(), best->Y()) : surface.Value(um, vm);
}

gp_Pnt middle(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

// The distance from `at` to a box: none inside it.
double box_distance(const Bnd_Box& box, const gp_Pnt& at) {
  if (box.IsVoid()) {
    return 0.0;
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  const auto off = [](double value, double low, double high) {
    return value < low ? low - value : (value > high ? value - high : 0.0);
  };
  return gp_Pnt(off(at.X(), x0, x1), off(at.Y(), y0, y1), off(at.Z(), z0, z1)).Distance(gp_Pnt(0.0, 0.0, 0.0));
}

// Of the candidates (index, sub-shape of the body before), the index of
// the one nearest to `at` when it is nearer than every other; -1 otherwise.
// The candidates are measured nearest box first, and one whose box lies
// farther than the second nearest found so far is not measured: it can be
// neither (the 63 pieces of a modelled thread's face, mitcad#1464).
int nearest(const std::vector<std::pair<int, TopoDS_Shape>>& candidates, const gp_Pnt& at) {
  std::vector<std::pair<double, std::size_t>> boxes;
  boxes.reserve(candidates.size());
  for (std::size_t k = 0; k < candidates.size(); ++k) {
    Bnd_Box box;
    BRepBndLib::Add(candidates[k].second, box);
    boxes.emplace_back(box_distance(box, at), k);
  }
  std::sort(boxes.begin(), boxes.end());
  const TopoDS_Vertex point = BRepBuilderAPI_MakeVertex(at).Vertex();
  int best = -1;
  double first = std::numeric_limits<double>::infinity();
  double second = std::numeric_limits<double>::infinity();
  for (const auto& [bound, k] : boxes) {
    if (bound > second) {
      break;
    }
    BRepExtrema_DistShapeShape distance(point, candidates[k].second);
    if (!distance.IsDone()) {
      continue;
    }
    const double value = distance.Value();
    if (value < first) {
      second = first;
      first = value;
      best = candidates[k].first;
    } else if (value < second) {
      second = value;
    }
  }
  return best >= 0 && second - first > Precision::Confusion() ? best : -1;
}

// The face of the body before that `face` (a face of the result) lies on,
// at a point inside it and at the ends, quarters and middle of its edges,
// within the faces' tolerances; -1 for none or where two are as near. The
// feature left the face in place, or cut it short, but named it anew: a
// sheet body's result names the wall an Extrude cut (`F67:side(c9)`) by the
// sheet's curve (`F3:sheet_side0(F67:sheet_curve(0))`, mitcad#7820). A face
// the feature made (a rounding, a flange's wall) lies on none.
int face_lying_on(const Shape& before, const TopoDS_Face& face) {
  std::vector<std::pair<int, TopoDS_Shape>> candidates;
  for (int f = 0; f < before.face_count(); ++f) {
    candidates.emplace_back(f, before.face(f));
  }
  if (candidates.empty()) {
    return -1;
  }
  const gp_Pnt inner = inner_point(face);
  const int found = nearest(candidates, inner);
  if (found < 0) {
    return -1;
  }
  const TopoDS_Face& there = before.face(found);
  const double own =
      std::max({10.0 * Precision::Confusion(), BRep_Tool::Tolerance(face), BRep_Tool::Tolerance(there)});
  const auto lies = [&there](const gp_Pnt& point, double tolerance) {
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), there);
    return distance.IsDone() && distance.Value() <= tolerance;
  };
  if (!lies(inner, own)) {
    return -1;
  }
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double length = curve.LastParameter() - first;
    const double tolerance = std::max(own, BRep_Tool::Tolerance(edge));
    for (const double at : {0.0, 0.25, 0.5, 0.75, 1.0}) {
      if (!lies(curve.Value(first + length * at), tolerance)) {
        return -1;
      }
    }
  }
  return found;
}

// Faces are looked up by matching_faces, not find_faces: which face, not
// the order of several, is asked, and the order measures every one.
ItemOrigin face_origin(const Shape& before, const Shape* after, const std::string& name) {
  const std::vector<int> mine = after != nullptr ? after->matching_faces(name) : std::vector<int>();
  // A face the feature left as it was is the same face on the body before.
  if (mine.size() == 1) {
    const int same = before.face_index(after->face(mine.front()));
    if (same >= 0 && !before.face_names(same).empty()) {
      return found_as(name, before.face_names(same).front());
    }
  }
  const FaceBefore face = face_before(before, name);
  if (face.narrow.empty()) {
    if (mine.size() == 1) {
      const int found = face_lying_on(before, after->face(mine.front()));
      if (found >= 0 && !before.face_names(found).empty()) {
        return found_as(name, before.face_names(found).front());
      }
    }
    return origin_of(Kind::Made);
  }
  const std::vector<int> wide = before.matching_faces(face.wide);
  int found = wide.size() == 1 ? wide.front() : -1;
  if (found < 0 && mine.size() == 1) {
    std::vector<std::pair<int, TopoDS_Shape>> candidates;
    for (const int f : wide) {
      candidates.emplace_back(f, before.face(f));
    }
    found = nearest(candidates, inner_point(after->face(mine.front())));
  }
  if (found < 0) {
    const std::vector<int> narrow = before.matching_faces(face.narrow);
    found = narrow.size() == 1 ? narrow.front() : -1;
  }
  if (found < 0) {
    return as_named(!before.matching_faces(name).empty(), name);
  }
  const NameList& names = before.face_names(found);
  return found_as(name, names.empty() ? std::string() : names.front());
}

// Of the edges of the body before that bound one of `faces` (face
// indices there), the one `edge` (an edge of the result) lies on, at its
// ends, quarters and middle, within the edges' tolerances; -1 for none or
// where two are as near. The feature left the edge in place but renamed a
// face beside it: a face joined with another on the same surface carries
// one of their names (mitcad#3827: a plate's end face flush with a side of
// the body it was joined to), so its edges are named between other faces
// than on the body before.
// With `every_face`, every edge of the body before is a candidate
// (edge_origin, mitcad#5463).
int edge_lying_on(const Shape& before, const std::vector<int>& faces, const TopoDS_Edge& edge,
                  const bool every_face = false) {
  std::vector<std::pair<int, TopoDS_Shape>> candidates;
  for (int e = 0; e < before.edge_count(); ++e) {
    const std::array<int, 2> sides = before.edge_faces(e);
    if (every_face ||
        std::any_of(faces.begin(), faces.end(), [&sides](int f) { return f == sides[0] || f == sides[1]; })) {
      candidates.emplace_back(e, before.edge(e));
    }
  }
  if (candidates.empty()) {
    return -1;
  }
  const BRepAdaptor_Curve curve(edge);
  const int found = nearest(candidates, middle(edge));
  if (found < 0) {
    return -1;
  }
  const TopoDS_Edge& there = before.edge(found);
  const double tolerance =
      std::max({10.0 * Precision::Confusion(), BRep_Tool::Tolerance(edge), BRep_Tool::Tolerance(there)});
  for (const double at : {0.0, 0.25, 0.5, 0.75, 1.0}) {
    const gp_Pnt point = curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * at);
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), there);
    if (!distance.IsDone() || distance.Value() > tolerance) {
      return -1;
    }
  }
  return found;
}

ItemOrigin edge_origin(const Shape& before, const Shape* after, const std::string& name) {
  const std::optional<CompositeName> parsed = parse_composite_name(name);
  if (!parsed || parsed->kind != 'E' || parsed->faces.size() != 2) {
    return origin_of(Kind::Lost);
  }
  const std::vector<int> mine = after != nullptr ? after->find_edges(name) : std::vector<int>();
  // An edge the feature left as it was is the same edge on the body before.
  if (mine.size() == 1) {
    const int same = before.edge_index(after->edge(mine.front()));
    if (same >= 0 && !before.edge_name(same).empty()) {
      return found_as(name, before.edge_name(same));
    }
  }
  const FaceBefore a = face_before(before, parsed->faces[0]);
  const FaceBefore b = face_before(before, parsed->faces[1]);
  if (a.narrow.empty() || b.narrow.empty()) {
    // A face beside it the body before does not have by name: the feature
    // made it, or it named the body's faces anew. A sheet body's result
    // names its walls by the sheet's curves (`F3:sheet_side0(F67:sheet_curve(0))`)
    // where the body before has the cut's own names (`F67:side(c9[c12,c10])`),
    // so over a Chamfer's preview every edge of the walls was taken as the
    // preview's own and the next item the input takes, a face, was picked
    // (mitcad#5463). An edge lying on an edge of the body before, at its
    // ends, quarters and middle (edge_lying_on), is that edge, left in place
    // or cut short; one the feature made (a chamfer's or a rounding's edge)
    // lies on none.
    if (mine.size() == 1) {
      const int found = edge_lying_on(before, {}, after->edge(mine.front()), true);
      if (found >= 0) {
        return found_as(name, before.edge_name(found));
      }
    }
    return origin_of(Kind::Made);
  }
  // (Which edges, not their order: matching_edges.)
  const std::vector<int> wide = before.matching_edges(make_edge_name(a.wide, b.wide));
  int found = wide.size() == 1 ? wide.front() : -1;
  if (found < 0 && wide.size() > 1 && mine.size() == 1) {
    std::vector<std::pair<int, TopoDS_Shape>> candidates;
    for (const int e : wide) {
      candidates.emplace_back(e, before.edge(e));
    }
    found = nearest(candidates, middle(after->edge(mine.front())));
  }
  if (found < 0 && !wide.empty()) {
    // As the name gives it: between its faces' narrowest names, by its "#k".
    const std::vector<int> narrow = before.find_edges(make_edge_name(a.narrow, b.narrow, parsed->index));
    found = narrow.size() == 1 ? narrow.front() : -1;
  }
  const bool resolves = !before.find_edges(name).empty();
  if (found < 0 && wide.empty() && !resolves && mine.size() == 1) {
    // No edge between its faces before: one of them is a face joined
    // with another (edge_lying_on), the edge one of the body before's
    // edges of either face.
    std::vector<int> faces = before.matching_faces(a.wide);
    const std::vector<int> other = before.matching_faces(b.wide);
    faces.insert(faces.end(), other.begin(), other.end());
    found = edge_lying_on(before, faces, after->edge(mine.front()));
  }
  if (found < 0) {
    return as_named(resolves, name);
  }
  return found_as(name, before.edge_name(found));
}

ItemOrigin vertex_origin(const Shape& before, const Shape* after, const std::string& name) {
  const std::optional<CompositeName> parsed = parse_composite_name(name);
  if (!parsed || parsed->kind != 'V' || parsed->faces.empty()) {
    return origin_of(Kind::Lost);
  }
  const std::vector<int> mine = after != nullptr ? after->find_vertices(name) : std::vector<int>();
  // A vertex the feature left as it was is the same vertex on the body before.
  if (mine.size() == 1) {
    const int same = before.vertex_index(after->vertex(mine.front()));
    if (same >= 0 && !before.vertex_name(same).empty()) {
      return found_as(name, before.vertex_name(same));
    }
  }
  NameList narrow_faces;
  NameList wide_faces;
  for (const std::string& face : parsed->faces) {
    const FaceBefore found = face_before(before, face);
    if (found.narrow.empty()) {
      // A face named anew (face_lying_on): the vertex of the body before
      // at the same place, which none the feature made is.
      if (mine.size() == 1) {
        const TopoDS_Vertex& vertex = after->vertex(mine.front());
        const gp_Pnt at = BRep_Tool::Pnt(vertex);
        for (int v = 0; v < before.vertex_count(); ++v) {
          const TopoDS_Vertex& there = before.vertex(v);
          const double tolerance =
              std::max({10.0 * Precision::Confusion(), BRep_Tool::Tolerance(vertex), BRep_Tool::Tolerance(there)});
          if (BRep_Tool::Pnt(there).Distance(at) <= tolerance && !before.vertex_name(v).empty()) {
            return found_as(name, before.vertex_name(v));
          }
        }
      }
      return origin_of(Kind::Made);
    }
    narrow_faces.push_back(found.narrow);
    wide_faces.push_back(found.wide);
  }
  const std::vector<int> wide = before.find_vertices(make_vertex_name(wide_faces));
  int found = wide.size() == 1 ? wide.front() : -1;
  if (found < 0 && wide.size() > 1 && mine.size() == 1) {
    std::vector<std::pair<int, TopoDS_Shape>> candidates;
    for (const int v : wide) {
      candidates.emplace_back(v, before.vertex(v));
    }
    found = nearest(candidates, BRep_Tool::Pnt(after->vertex(mine.front())));
  }
  if (found < 0 && !wide.empty()) {
    const std::vector<int> narrow = before.find_vertices(make_vertex_name(narrow_faces, parsed->index));
    found = narrow.size() == 1 ? narrow.front() : -1;
  }
  if (found < 0) {
    return as_named(!before.find_vertices(name).empty(), name);
  }
  return found_as(name, before.vertex_name(found));
}

} // namespace

ItemOrigin item_origin(const Shape& before, const Shape* after, char kind, const std::string& name) {
  try {
    OCC_CATCH_SIGNALS
    switch (kind) {
    case 'F':
      return face_origin(before, after, name);
    case 'E':
      return edge_origin(before, after, name);
    case 'V':
      return vertex_origin(before, after, name);
    default:
      return origin_of(Kind::Lost);
    }
  } catch (const Standard_Failure&) {
    return origin_of(Kind::Lost);
  }
}

} // namespace mitcad::geometry
