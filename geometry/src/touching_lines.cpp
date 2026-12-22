// SPDX-License-Identifier: MIT
#include "touching_lines.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepLib.hxx>
#include <BRepTools_History.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pnt.hxx>

#include "history.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

// The edges of `shape` some face bounds (an occurrence neither internal
// nor external).
ShapeMap bounding_edges(const TopoDS_Shape& shape) {
  ShapeMap bounding;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const TopAbs_Orientation orientation = e.Current().Orientation();
      if (orientation == TopAbs_FORWARD || orientation == TopAbs_REVERSED) {
        bounding.Add(e.Current());
      }
    }
  }
  return bounding;
}

// The face's internal edges that `bounding` holds (touching lines).
std::vector<TopoDS_Edge> touching_lines_of(const TopoDS_Face& face, const ShapeMap& bounding) {
  std::vector<TopoDS_Edge> lines;
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    if (e.Current().Orientation() == TopAbs_INTERNAL && bounding.Contains(e.Current())) {
      lines.push_back(TopoDS::Edge(e.Current()));
    }
  }
  return lines;
}

// A copy of the face (its surface, orientation and wires) without the
// edges `left_out`, with each of `added` as an internal edge in a wire of
// its own. The wires keep their edges.
TopoDS_Face rebuilt_face(const TopoDS_Face& face, const ShapeMap& left_out, const std::vector<TopoDS_Edge>& added) {
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  TopoDS_Face made = TopoDS::Face(forward.EmptyCopied());
  BRep_Builder builder;
  // (Each wire and edge as the face and the wire hold it: its own
  // orientation and location, not composed with theirs.)
  for (TopoDS_Iterator w(forward, false, false); w.More(); w.Next()) {
    if (w.Value().ShapeType() != TopAbs_WIRE) {
      continue;
    }
    const TopoDS_Wire& wire = TopoDS::Wire(w.Value());
    TopoDS_Wire kept;
    builder.MakeWire(kept);
    int count = 0;
    for (TopoDS_Iterator e(wire, false, false); e.More(); e.Next()) {
      if (left_out.Contains(e.Value()) && e.Value().Orientation() == TopAbs_INTERNAL) {
        continue;
      }
      builder.Add(kept, e.Value());
      ++count;
    }
    if (count == 0) {
      continue;
    }
    kept.Orientation(wire.Orientation());
    kept.Location(wire.Location());
    kept.Closed(wire.Closed());
    builder.Add(made, kept);
  }
  for (const TopoDS_Edge& edge : added) {
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    builder.Add(wire, edge.Oriented(TopAbs_INTERNAL));
    builder.Add(made, wire);
  }
  made.Orientation(face.Orientation());
  return made;
}

// Whether the point lies within `tolerance` of the shape.
bool near_shape(const gp_Pnt& point, const TopoDS_Shape& shape, double tolerance) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  return distance.IsDone() && distance.Value() <= tolerance;
}

// Whether the edge runs along `line` and lies in `face`: its ends and its
// middle within the tolerances of both.
bool along_in(const TopoDS_Edge& edge, const TopoDS_Edge& line, const TopoDS_Face& face) {
  if (BRep_Tool::Degenerated(edge)) {
    return false;
  }
  const BRepAdaptor_Curve curve(edge);
  const double tolerance = BRep_Tool::Tolerance(edge) + std::max(BRep_Tool::Tolerance(line), BRep_Tool::Tolerance(face)) +
                           Precision::Confusion();
  for (const double t : {0.0, 0.5, 1.0}) {
    const gp_Pnt p = curve.Value(curve.FirstParameter() + t * (curve.LastParameter() - curve.FirstParameter()));
    if (!near_shape(p, line, tolerance) || !near_shape(p, face, tolerance)) {
      return false;
    }
  }
  return true;
}

} // namespace

std::optional<TouchingApart> touching_lines_apart(const Shape& input) {
  const ShapeMap bounding = bounding_edges(input.occt());
  std::vector<int> hosts;
  for (int f = 0; f < input.face_count(); ++f) {
    if (!touching_lines_of(input.face(f), bounding).empty()) {
      hosts.push_back(f);
    }
  }
  if (hosts.empty()) {
    return std::nullopt;
  }
  try {
    OCC_CATCH_SIGNALS
    const ShapePtr own = working_copy(input);
    const ShapeMap own_bounding = bounding_edges(own->occt());
    const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
    const occ::handle<BRepTools_History> history = new BRepTools_History();
    TouchingApart apart;
    for (const int f : hosts) {
      const TopoDS_Face& face = own->face(f);
      const std::vector<TopoDS_Edge> lines = touching_lines_of(face, own_bounding);
      ShapeMap left_out;
      for (const TopoDS_Edge& line : lines) {
        left_out.Add(line);
        apart.lines.push_back({line, own->face_names(f).empty() ? std::string() : own->face_names(f).front()});
      }
      const TopoDS_Face bare = rebuilt_face(face, left_out, {});
      reshape->Replace(face, bare);
      history->AddModified(face, bare);
    }
    const TopoDS_Shape result = reshape->Apply(own->occt());
    FaceNamer namer(result);
    namer.carry(*history, *own);
    namer.set_unified(input.unified());
    apart.body = namer.shape();
    apart.body->copy_notes(input);
    apart.edges.assign(static_cast<std::size_t>(input.edge_count()), -1);
    for (int e = 0; e < input.edge_count(); ++e) {
      const int at = apart.body->edge_index(own->edge(e));
      apart.edges[static_cast<std::size_t>(e)] = at;
      if (at >= 0 && !input.edge_name(e).empty() && !apart.body->edge_name(at).empty() &&
          input.edge_name(e) != apart.body->edge_name(at)) {
        apart.names.renames[apart.body->edge_name(at)] = UnsplitNames::Rename{input.edge_name(e), -1};
      }
    }
    for (int v = 0; v < input.vertex_count(); ++v) {
      const int at = apart.body->vertex_index(own->vertex(v));
      if (at >= 0 && !input.vertex_name(v).empty() && !apart.body->vertex_name(at).empty() &&
          input.vertex_name(v) != apart.body->vertex_name(at)) {
        apart.names.renames[apart.body->vertex_name(at)] = UnsplitNames::Rename{input.vertex_name(v), -1};
      }
    }
    return apart;
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

namespace {
// Whether MITCAD_DRESSUP_TRACE is set (not empty): contours_meet_touching_lines
// says then what it decided and why.
bool touching_trace_on() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_DRESSUP_TRACE") != 0 || value == nullptr) {
      return false;
    }
    const bool set = value[0] != '\0';
    std::free(value);
    return set;
#else
    const char* value = std::getenv("MITCAD_DRESSUP_TRACE");
    return value != nullptr && value[0] != '\0';
#endif
  }();
  return on;
}

bool traced_meeting(bool meets, std::size_t lines, std::size_t edges, const char* why) {
  if (touching_trace_on()) {
    std::fprintf(stderr, "dressup-trace: touching lines: %zu in the body, %zu edges to dress: %s %s\n", lines, edges,
                 meets ? "on the body apart," : "on the body as it is,", why);
  }
  return meets;
}
} // namespace

bool contours_meet_touching_lines(const Shape& input, const std::vector<int>& edges) {
  const ShapeMap bounding = bounding_edges(input.occt());
  ShapeMap ends;
  ShapeMap holding;
  std::size_t lines = 0;
  for (int f = 0; f < input.face_count(); ++f) {
    for (const TopoDS_Edge& line : touching_lines_of(input.face(f), bounding)) {
      ++lines;
      holding.Add(input.face(f));
      TopoDS_Vertex first;
      TopoDS_Vertex last;
      TopExp::Vertices(line, first, last);
      for (const TopoDS_Vertex& vertex : {first, last}) {
        if (!vertex.IsNull()) {
          ends.Add(vertex);
        }
      }
    }
  }
  if (lines == 0) {
    return false;
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(input.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  // (An edge that ends where a line does, or one of whose faces holds a
  // line: the dressup changes that face.)
  const auto meets = [&](const TopoDS_Edge& edge) {
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    if ((!first.IsNull() && ends.Contains(first)) || (!last.IsNull() && ends.Contains(last))) {
      return true;
    }
    const int at = faces_of.FindIndex(edge);
    if (at > 0) {
      for (const TopoDS_Shape& face : faces_of.FindFromIndex(at)) {
        if (holding.Contains(face)) {
          return true;
        }
      }
    }
    return false;
  };
  for (const int e : edges) {
    if (e < 0 || e >= input.edge_count()) {
      return traced_meeting(true, lines, edges.size(), "an edge not in the body");
    }
    if (meets(input.edge(e))) {
      return traced_meeting(true, lines, edges.size(), "an edge at a line or along a face holding one");
    }
  }
  // The kernel's contours from the edges, laid out as its dressup does
  // (ChFi3d_Builder::PerformElement on each edge added: the edges that run
  // on tangentially, and those at each vertex they pass, looked at for
  // their two faces); nothing is built. A refusal of any kind counts as
  // meeting a line, as the dressup took it before; so does a contour's
  // edge that meets one as above.
  try {
    OCC_CATCH_SIGNALS
    BRepFilletAPI_MakeFillet contours(input.occt());
    ride_as_asked(contours);
    for (const int e : edges) {
      contours.Add(1.0, input.edge(e));
    }
    for (int c = 1; c <= contours.NbContours(); ++c) {
      for (int k = 1; k <= contours.NbEdges(c); ++k) {
        if (meets(contours.Edge(c, k))) {
          return traced_meeting(true, lines, edges.size(), "a contour's edge at a line or along a face holding one");
        }
      }
    }
    return traced_meeting(false, lines, edges.size(), "no edge or contour reaches a line");
  } catch (const Standard_Failure& failure) {
    return traced_meeting(true, lines, edges.size(), failure.what());
  }
}

ShapePtr with_touching_lines(const ShapePtr& result, const TouchingApart& apart) {
  if (!result || apart.lines.empty()) {
    return result;
  }
  try {
    OCC_CATCH_SIGNALS
    const ShapePtr own = working_copy(*result);
    own_pcurves(own->occt());
    // The edges of the result to put inside each face (by index).
    std::vector<std::pair<int, std::vector<TopoDS_Edge>>> inside;
    for (const TouchingApart::Line& line : apart.lines) {
      if (line.face.empty()) {
        continue;
      }
      for (int f = 0; f < own->face_count(); ++f) {
        const NameList& names = own->face_names(f);
        if (std::find(names.begin(), names.end(), line.face) == names.end()) {
          continue;
        }
        const TopoDS_Face& face = own->face(f);
        if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
          return result;
        }
        ShapeMap own_edges;
        TopExp::MapShapes(face, TopAbs_EDGE, own_edges);
        for (int e = 0; e < own->edge_count(); ++e) {
          const TopoDS_Edge& edge = own->edge(e);
          if (own_edges.Contains(edge) || !along_in(edge, line.edge, face)) {
            continue;
          }
          auto at = std::find_if(inside.begin(), inside.end(), [f](const auto& entry) { return entry.first == f; });
          if (at == inside.end()) {
            inside.emplace_back(f, std::vector<TopoDS_Edge>());
            at = inside.end() - 1;
          }
          if (std::none_of(at->second.begin(), at->second.end(),
                           [&edge](const TopoDS_Edge& added) { return added.IsSame(edge); })) {
            at->second.push_back(edge);
          }
        }
      }
    }
    if (inside.empty()) {
      return result;
    }
    // (mitcad#5052) The copy's faces with their edges' curves on them
    // before the faces are rebuilt (the edges put inside get curves on the
    // rebuilt faces in place): a face whose curves changed is checked as a
    // changed one (FaceCurves).
    const FaceCurves curves_before(own->occt());
    const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
    const occ::handle<BRepTools_History> history = new BRepTools_History();
    for (const auto& [f, edges] : inside) {
      const TopoDS_Face& face = own->face(f);
      const TopoDS_Face made = rebuilt_face(face, ShapeMap(), edges);
      for (const TopoDS_Edge& edge : edges) {
        BRepLib::BuildPCurveForEdgeOnPlane(edge, TopoDS::Face(made.Oriented(TopAbs_FORWARD)));
      }
      reshape->Replace(face, made);
      history->AddModified(face, made);
    }
    const TopoDS_Shape shape = reshape->Apply(own->occt());
    ShapeMap kept;
    curves_before.add_kept(kept);
    if (!is_valid_where_changed(shape, kept)) {
      return result;
    }
    FaceNamer namer(shape);
    namer.carry(*history, *own);
    namer.set_unified(result->unified());
    const ShapePtr made = namer.shape();
    made->copy_notes(*result);
    return made;
  } catch (const Standard_Failure&) {
    return result;
  }
}

} // namespace mitcad::geometry::detail
