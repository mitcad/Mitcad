// SPDX-License-Identifier: MIT
// Vertex chamfers (mitcad#3943): each corner qualified and measured on the
// body as given, every corner's tetrahedron checked against the body and
// the other corners before any is cut, then all of them cut at once with
// the library's boolean and the result checked (vertex_chamfer.hpp).

#include "mitcad/geometry/vertex_chamfer.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <initializer_list>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ChFi3d.hxx>
#include <ChFiDS_TypeOfConcavity.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/naming.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

using Ancestors = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// The least room (mm) a cut leaves to the far end of an edge, to another
// corner's cut and to the body's other faces and edges; widened to twice
// the tolerances of the vertices and edges at a corner where they are
// wider. Closer counts as reaching them.
constexpr double kClearance = 1.0e-6;
// As the library's other callers of ChFi3d::DefineConnectType.
constexpr double kSinTolerance = 1.0e-4;

std::string length_text(double value) {
  char text[64];
  std::snprintf(text, sizeof text, "%.9g", value);
  return text;
}

// A corner as the body has it, with its cut.
struct Corner {
  // The vertex's name in the body (the given one where the body's faces
  // there have no names).
  std::string vertex;
  int index = -1;
  gp_Pnt apex;
  std::array<int, 3> edges{-1, -1, -1};
  std::array<double, 3> lengths{};
  std::array<double, 3> distances{};
  std::array<gp_Pnt, 3> points;
  std::array<int, 3> faces{-1, -1, -1};
  double clearance = kClearance;
  double volume = 0.0;
  double area = 0.0;
  TopoDS_Solid tetrahedron;
  Bnd_Box box;

  bool has_edge(int edge) const { return std::find(edges.begin(), edges.end(), edge) != edges.end(); }
  bool has_face(int face) const { return std::find(faces.begin(), faces.end(), face) != faces.end(); }

  // Whether a point lies inside the tetrahedron or within `margin` of it
  // across a face (a convex solid: on the inner side of each face's plane).
  bool holds(const gp_Pnt& point, double margin) const {
    const std::array<gp_Pnt, 4> corners{apex, points[0], points[1], points[2]};
    // Each face's three corners, then the corner opposite it.
    static constexpr std::size_t kFaces[4][4] = {{1, 2, 3, 0}, {0, 2, 3, 1}, {0, 1, 3, 2}, {0, 1, 2, 3}};
    for (const auto& f : kFaces) {
      const gp_Vec normal = gp_Vec(corners[f[0]], corners[f[1]]).Crossed(gp_Vec(corners[f[0]], corners[f[2]]));
      const double size = normal.Magnitude();
      if (!(size > 0.0)) {
        return false;
      }
      const double opposite = normal.Dot(gp_Vec(corners[f[0]], corners[f[3]])) / size;
      double at = normal.Dot(gp_Vec(corners[f[0]], point)) / size;
      if (opposite < 0.0) {
        at = -at;
      }
      if (at < -margin) {
        return false;
      }
    }
    return true;
  }
};

std::string edge_name_of(const Shape& body, int edge) { return edge < 0 ? std::string() : body.edge_name(edge); }

std::string face_name_of(const Shape& body, int face) {
  const NameList& names = body.face_names(face);
  return names.empty() ? std::string() : names.front();
}

// The body is one valid closed solid whose every edge lies between two
// faces (a seam between its face and itself).
void require_closed_solid(const Shape& body, const std::string& vertex) {
  const std::string at = " (the vertex chamfer at " + vertex + ")";
  int solids = 0;
  for (TopExp_Explorer s(body.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  if (solids != 1) {
    throw std::runtime_error(placed_error(
        "a vertex chamfer needs a body that is one closed solid",
        (solids == 0 ? std::string("the body is not a solid") : "the body has " + std::to_string(solids) + " solids") +
            at,
        {vertex_place(vertex)}));
  }
  for (TopExp_Explorer s(body.occt(), TopAbs_SHELL); s.More(); s.Next()) {
    if (!BRep_Tool::IsClosed(s.Current())) {
      throw std::runtime_error(placed_error("a vertex chamfer needs a closed body; this one is open",
                                            "the body's shell is open" + at, {vertex_place(vertex)}));
    }
  }
  Ancestors faces_of;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces_of.FindKey(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const NCollection_List<TopoDS_Shape>& faces = faces_of.FindFromIndex(i);
    if (faces.Extent() == 2 || (faces.Extent() == 1 && BRep_Tool::IsClosed(edge, TopoDS::Face(faces.First())))) {
      continue;
    }
    const std::string name = body.name_of_edge(edge).value_or(std::string());
    throw std::runtime_error(placed_error(
        faces.Extent() < 2 ? "a vertex chamfer needs a closed body; an edge of this one is open"
                           : "a vertex chamfer needs a body whose every edge lies between two faces",
        "edge " + name + " has " + std::to_string(faces.Extent()) + " faces" + at,
        {vertex_place(vertex), edge_place(name)}));
  }
  const std::optional<bool> known = body.checked_valid();
  const bool valid = known ? *known : detail::is_valid(body.occt());
  if (!known) {
    body.set_checked_valid(valid);
  }
  if (!valid) {
    throw std::runtime_error(
        placed_error("a vertex chamfer needs a valid body; the geometry kernel finds this one invalid",
                     "the body is not valid" + at, {vertex_place(vertex)}));
  }
}

// The convexity of an edge between two faces: 1 convex, 0 concave, -1
// neither (the faces meet smoothly, or it could not be told).
int convexity(const TopoDS_Edge& edge, const TopoDS_Face& a, const TopoDS_Face& b) {
  try {
    OCC_CATCH_SIGNALS
    const ChFiDS_TypeOfConcavity type = ChFi3d::DefineConnectType(edge, a, b, kSinTolerance, false);
    return type == ChFiDS_Convex ? 1 : type == ChFiDS_Concave ? 0 : -1;
  } catch (const Standard_Failure&) {
    return -1;
  }
}

// The tetrahedron V P1 P2 P3 as a solid, its faces sewn from triangles that
// share their corners exactly.
TopoDS_Solid tetrahedron(const gp_Pnt& v, const std::array<gp_Pnt, 3>& p) {
  const auto triangle = [](const gp_Pnt& a, const gp_Pnt& b, const gp_Pnt& c) {
    BRepBuilderAPI_MakePolygon polygon(a, b, c, true);
    return BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face();
  };
  BRepBuilderAPI_Sewing sewing(kClearance);
  sewing.Add(triangle(p[0], p[1], p[2]));
  sewing.Add(triangle(v, p[0], p[1]));
  sewing.Add(triangle(v, p[1], p[2]));
  sewing.Add(triangle(v, p[2], p[0]));
  sewing.Perform();
  TopoDS_Shell shell;
  int shells = 0;
  for (TopExp_Explorer e(sewing.SewedShape(), TopAbs_SHELL); e.More(); e.Next()) {
    shell = TopoDS::Shell(e.Current());
    ++shells;
  }
  if (shells != 1) {
    throw std::runtime_error("the vertex chamfer's cut could not be built");
  }
  BRepBuilderAPI_MakeSolid maker(shell);
  if (!maker.IsDone()) {
    throw std::runtime_error("the vertex chamfer's cut could not be built");
  }
  TopoDS_Solid solid = maker.Solid();
  BRepLib::OrientClosedSolid(solid);
  return solid;
}

// A corner of the body qualified and measured, with its cut.
Corner qualified(const Shape& body, const VertexChamferCorner& given, const Ancestors& edges_at,
                 const Ancestors& faces_at) {
  Corner corner;
  const std::string& reference = given.vertex;
  const std::vector<int> found = reference.empty() ? std::vector<int>() : body.find_vertices(reference);
  if (found.empty()) {
    throw std::runtime_error(placed_error("the body has no such vertex", "the body has no vertex " + reference, {vertex_place(reference)}));
  }
  if (found.size() > 1) {
    throw std::runtime_error(placed_error("the vertex's name stands for several vertices of the body",
           "vertex " + reference + " stands for " + std::to_string(found.size()) + " vertices",
           {vertex_place(reference)}));
  }
  corner.index = found.front();
  corner.vertex = body.vertex_name(corner.index).empty() ? reference : body.vertex_name(corner.index);
  const std::string& name = corner.vertex;
  const TopoDS_Vertex& vertex = body.vertex(corner.index);
  corner.apex = BRep_Tool::Pnt(vertex);
  double tolerance = BRep_Tool::Tolerance(vertex);

  // Its edges.
  std::vector<int> edges;
  if (edges_at.Contains(vertex)) {
    for (const TopoDS_Shape& shape : edges_at.FindFromKey(vertex)) {
      const int index = body.edge_index(shape);
      if (index >= 0 && std::find(edges.begin(), edges.end(), index) == edges.end()) {
        edges.push_back(index);
      }
    }
  }
  for (const int edge : edges) {
    if (BRep_Tool::Degenerated(body.edge(edge))) {
      throw std::runtime_error(placed_error("a vertex chamfer needs edges of some length at the corner; an edge there has none",
             "edge " + edge_name_of(body, edge) + " at vertex " + name + " is degenerate",
             {vertex_place(name), edge_place(edge_name_of(body, edge))}));
    }
  }
  if (edges.size() != 3) {
    throw std::runtime_error(placed_error("a vertex chamfer needs a corner where exactly three edges meet; " + std::to_string(edges.size()) +
               " edges meet at this vertex",
           std::to_string(edges.size()) + " edges meet at vertex " + name, {vertex_place(name)}));
  }
  for (std::size_t k = 0; k < 3; ++k) {
    const int index = edges[k];
    const TopoDS_Edge& edge = body.edge(index);
    const std::string edge_name = edge_name_of(body, index);
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() != GeomAbs_Line) {
      throw std::runtime_error(placed_error("a vertex chamfer needs straight edges at the corner; an edge there is curved",
             "edge " + edge_name + " at vertex " + name + " is not straight", {vertex_place(name), edge_place(edge_name)}));
    }
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    if (first.IsNull() || last.IsNull() || first.IsSame(last)) {
      throw std::runtime_error(placed_error("a vertex chamfer needs edges that run from the corner to another vertex; an edge there does not",
             "edge " + edge_name + " at vertex " + name + " is closed or has an open end", {vertex_place(name), edge_place(edge_name)}));
    }
    const TopoDS_Vertex& far = first.IsSame(vertex) ? last : first;
    const gp_Pnt end = BRep_Tool::Pnt(far);
    corner.edges[k] = index;
    corner.lengths[k] = corner.apex.Distance(end);
    tolerance = std::max({tolerance, BRep_Tool::Tolerance(edge), BRep_Tool::Tolerance(far)});
    if (!(corner.lengths[k] > kClearance)) {
      throw std::runtime_error(placed_error("a vertex chamfer needs edges of some length at the corner; an edge there has none",
             "edge " + edge_name + " at vertex " + name + " has no length", {vertex_place(name), edge_place(edge_name)}));
    }
  }
  corner.clearance = std::max(kClearance, 2.0 * tolerance);

  // Its faces.
  std::vector<int> faces;
  if (faces_at.Contains(vertex)) {
    for (const TopoDS_Shape& shape : faces_at.FindFromKey(vertex)) {
      const int index = body.face_index(shape);
      if (index >= 0 && std::find(faces.begin(), faces.end(), index) == faces.end()) {
        faces.push_back(index);
      }
    }
  }
  if (faces.size() != 3) {
    throw std::runtime_error(placed_error("a vertex chamfer needs a corner where exactly three faces meet; " + std::to_string(faces.size()) +
               " faces meet at this vertex",
           std::to_string(faces.size()) + " faces meet at vertex " + name, {vertex_place(name)}));
  }
  for (std::size_t k = 0; k < 3; ++k) {
    corner.faces[k] = faces[k];
    if (BRepAdaptor_Surface(body.face(faces[k])).GetType() != GeomAbs_Plane) {
      const std::string face = face_name_of(body, faces[k]);
      throw std::runtime_error(placed_error("a vertex chamfer needs flat faces at the corner; a face there is curved",
             "face " + face + " at vertex " + name + " is not planar", {vertex_place(name), face_place(face)}));
    }
  }
  // Each edge between two of the faces, each pair of faces along one edge.
  std::vector<std::array<int, 2>> pairs;
  for (const int index : corner.edges) {
    std::array<int, 2> pair = body.edge_faces(index);
    if (pair[0] < 0 || pair[1] < 0 || pair[0] == pair[1] || !corner.has_face(pair[0]) || !corner.has_face(pair[1])) {
      const std::string edge_name = edge_name_of(body, index);
      throw std::runtime_error(placed_error("a vertex chamfer needs each edge at the corner to lie between two of its faces",
             "edge " + edge_name + " at vertex " + name + " does not lie between two of the corner's faces",
             {vertex_place(name), edge_place(edge_name)}));
    }
    std::sort(pair.begin(), pair.end());
    if (std::find(pairs.begin(), pairs.end(), pair) != pairs.end()) {
      throw std::runtime_error(placed_error("a vertex chamfer needs each two faces at the corner to meet along one of its edges",
             "two edges at vertex " + name + " lie between the same faces", {vertex_place(name)}));
    }
    pairs.push_back(pair);
  }
  // An outside corner: every edge convex.
  std::vector<ErrorPlace> inside{vertex_place(name)};
  std::string inside_names;
  for (const int index : corner.edges) {
    const std::array<int, 2> pair = body.edge_faces(index);
    const int convex = convexity(body.edge(index), body.face(pair[0]), body.face(pair[1]));
    const std::string edge_name = edge_name_of(body, index);
    if (convex < 0) {
      throw std::runtime_error(placed_error("a vertex chamfer needs sharp edges at the corner; the faces at an edge there meet smoothly",
             "the faces at edge " + edge_name + " at vertex " + name + " meet smoothly", {vertex_place(name), edge_place(edge_name)}));
    }
    if (convex == 0) {
      inside.push_back(edge_place(edge_name));
      inside_names += (inside_names.empty() ? "" : ", ") + edge_name;
    }
  }
  if (inside.size() == 4) {
    throw std::runtime_error(placed_error("a vertex chamfer needs an outside corner; this is an inside corner",
           "every edge at vertex " + name + " is concave: an inside corner", inside));
  }
  if (inside.size() > 1) {
    throw std::runtime_error(placed_error("a vertex chamfer needs an outside corner; this corner has an inside edge",
           "a mixed corner at vertex " + name + ": concave edge(s) " + inside_names, inside));
  }

  // The distances, by edge.
  std::array<bool, 3> given_for{false, false, false};
  if (given.edges.empty()) {
    corner.distances = {given.distance, given.distance, given.distance};
    given_for = {true, true, true};
  } else {
    for (const VertexChamferEdge& entry : given.edges) {
      const std::vector<int> named = entry.edge.empty() ? std::vector<int>() : body.find_edges(entry.edge);
      int k = -1;
      for (std::size_t j = 0; j < 3; ++j) {
        if (std::find(named.begin(), named.end(), corner.edges[j]) != named.end()) {
          k = static_cast<int>(j);
        }
      }
      if (k < 0) {
        throw std::runtime_error(placed_error("a distance names an edge that does not meet the vertex",
               "edge " + entry.edge + " is not an edge at vertex " + name, {vertex_place(name), edge_place(entry.edge)}));
      }
      const std::size_t j = static_cast<std::size_t>(k);
      if (given_for[j]) {
        throw std::runtime_error(placed_error("an edge at the vertex is given two distances", "edge " + entry.edge + " at vertex " + name + " is listed twice",
               {vertex_place(name), edge_place(entry.edge)}));
      }
      given_for[j] = true;
      corner.distances[j] = entry.distance;
    }
    if (given.edges.size() != 3) {
      throw std::runtime_error(placed_error("Three Distances needs one distance for each of the vertex's three edges",
             std::to_string(given.edges.size()) + " distances given at vertex " + name, {vertex_place(name)}));
    }
  }
  for (std::size_t k = 0; k < 3; ++k) {
    const std::string edge_name = edge_name_of(body, corner.edges[k]);
    const double d = corner.distances[k];
    if (!std::isfinite(d) || !(d > 0.0)) {
      throw std::runtime_error(placed_error("a vertex chamfer's distance must be a length greater than zero",
             "distance " + length_text(d) + " along edge " + edge_name + " at vertex " + name,
             {vertex_place(name), edge_place(edge_name)}));
    }
    if (d > corner.lengths[k] - corner.clearance) {
      throw std::runtime_error(placed_error("a vertex chamfer's distance must end inside its edge; this one reaches the edge's other end",
             "distance " + length_text(d) + " along edge " + edge_name + " at vertex " + name + " (" + length_text(corner.lengths[k]) +
                 " mm long)",
             {vertex_place(name), edge_place(edge_name)}));
    }
    const gp_Pnt end = BRep_Tool::Pnt(TopExp::FirstVertex(body.edge(corner.edges[k])).IsSame(vertex)
                                          ? TopExp::LastVertex(body.edge(corner.edges[k]))
                                          : TopExp::FirstVertex(body.edge(corner.edges[k])));
    corner.points[k] = corner.apex.Translated(gp_Vec(corner.apex, end) * (d / corner.lengths[k]));
  }
  const gp_Vec a(corner.apex, corner.points[0]);
  const gp_Vec b(corner.apex, corner.points[1]);
  const gp_Vec c(corner.apex, corner.points[2]);
  corner.volume = std::abs(a.Dot(b.Crossed(c))) / 6.0;
  corner.area = 0.5 * gp_Vec(corner.points[0], corner.points[1])
                          .Crossed(gp_Vec(corner.points[0], corner.points[2]))
                          .Magnitude();
  if (!(corner.volume > corner.clearance * corner.clearance * corner.clearance)) {
    throw std::runtime_error(placed_error("a vertex chamfer needs a corner whose edges do not lie in one plane",
           "the edges at vertex " + name + " lie in one plane", {vertex_place(name)}));
  }
  corner.tetrahedron = tetrahedron(corner.apex, corner.points);
  BRepBndLib::Add(corner.tetrahedron, corner.box, false);
  corner.box.Enlarge(corner.clearance);
  return corner;
}

// Whether the corner's cut reaches the shape (a face or an edge of the
// body): within the clearance of it, or holding a vertex of it.
bool reaches(const Corner& corner, const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::Add(shape, box, false);
  if (corner.box.IsOut(box)) {
    return false;
  }
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (corner.holds(BRep_Tool::Pnt(TopoDS::Vertex(v.Current())), corner.clearance)) {
      return true;
    }
  }
  BRepExtrema_DistShapeShape distance(corner.tetrahedron, shape);
  if (!distance.IsDone() || distance.NbSolution() < 1) {
    throw std::runtime_error(placed_error("whether the vertex chamfer stays clear of the body's other faces could not be told",
           "no distance from the cut at vertex " + corner.vertex, {vertex_place(corner.vertex)}));
  }
  return distance.Value() < corner.clearance;
}

// The cut reaches no face of the body but the corner's three and no edge
// but its three.
void require_local(const Shape& body, const Corner& corner) {
  const std::string said = "the vertex chamfer reaches past the faces at the corner";
  for (int face = 0; face < body.face_count(); ++face) {
    if (corner.has_face(face) || !reaches(corner, body.face(face))) {
      continue;
    }
    const std::string name = face_name_of(body, face);
    throw std::runtime_error(placed_error(said, "the vertex chamfer at " + corner.vertex + " reaches face " + name,
           {vertex_place(corner.vertex), face_place(name)}));
  }
  // The edges of the other faces were looked at with them.
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    const std::array<int, 2> pair = body.edge_faces(edge);
    if (corner.has_edge(edge) || BRep_Tool::Degenerated(body.edge(edge)) || !corner.has_face(pair[0]) ||
        !corner.has_face(pair[1]) || !reaches(corner, body.edge(edge))) {
      continue;
    }
    const std::string name = edge_name_of(body, edge);
    throw std::runtime_error(placed_error(said, "the vertex chamfer at " + corner.vertex + " reaches edge " + name,
           {vertex_place(corner.vertex), edge_place(name)}));
  }
}

// Two corners' cuts stay apart: on an edge they share they leave room
// between them, and elsewhere they do not meet.
void require_apart(const Shape& body, const Corner& a, const Corner& b) {
  const double clearance = std::max(a.clearance, b.clearance);
  for (std::size_t i = 0; i < 3; ++i) {
    for (std::size_t j = 0; j < 3; ++j) {
      if (a.edges[i] != b.edges[j]) {
        continue;
      }
      if (a.distances[i] + b.distances[j] > a.lengths[i] - clearance) {
        const std::string edge = edge_name_of(body, a.edges[i]);
        throw std::runtime_error(placed_error("the vertex chamfers at the two ends of an edge take up its whole length",
               "the vertex chamfers at " + a.vertex + " and " + b.vertex + " take " + length_text(a.distances[i]) +
                   " + " + length_text(b.distances[j]) + " of edge " + edge + " (" + length_text(a.lengths[i]) +
                   " mm long)",
               {vertex_place(a.vertex), vertex_place(b.vertex), edge_place(edge)}));
      }
    }
  }
  if (a.box.IsOut(b.box)) {
    return;
  }
  BRepExtrema_DistShapeShape distance(a.tetrahedron, b.tetrahedron);
  if (!distance.IsDone() || distance.NbSolution() < 1 || distance.Value() < clearance) {
    throw std::runtime_error(placed_error("two vertex chamfers meet", "the vertex chamfers at " + a.vertex + " and " + b.vertex + " meet",
           {vertex_place(a.vertex), vertex_place(b.vertex)}));
  }
}

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

ShapePtr cut_corners(const std::string& feature, const Shape& body, const std::vector<VertexChamferCorner>& given) {
  if (given.empty()) {
    throw std::runtime_error("a vertex chamfer needs a vertex");
  }
  detail::require_surfaces(body.occt(), "vertex chamfer");
  require_closed_solid(body, given.front().vertex);
  Ancestors edges_at;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
  Ancestors faces_at;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_FACE, faces_at);

  std::vector<Corner> corners;
  corners.reserve(given.size());
  for (const VertexChamferCorner& one : given) {
    Corner corner = qualified(body, one, edges_at, faces_at);
    for (const Corner& before : corners) {
      if (before.index == corner.index) {
        throw std::runtime_error(placed_error("a vertex is listed twice", "vertex " + corner.vertex + " is listed twice",
               {vertex_place(corner.vertex)}));
      }
    }
    corners.push_back(std::move(corner));
  }
  for (const Corner& corner : corners) {
    require_local(body, corner);
  }
  for (std::size_t i = 0; i < corners.size(); ++i) {
    for (std::size_t j = i + 1; j < corners.size(); ++j) {
      require_apart(body, corners[i], corners[j]);
    }
  }

  // The cuts as one tool, each triangle named after its vertex.
  std::vector<TopoDS_Shape> solids;
  std::vector<Shape::NamedFace> named;
  for (const Corner& corner : corners) {
    solids.push_back(corner.tetrahedron);
    for (TopExp_Explorer f(corner.tetrahedron, TopAbs_FACE); f.More(); f.Next()) {
      bool at_apex = false;
      for (TopExp_Explorer v(f.Current(), TopAbs_VERTEX); v.More(); v.Next()) {
        at_apex = at_apex || BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(corner.apex) < kClearance;
      }
      if (!at_apex) {
        named.push_back({f.Current(), {face_name(feature, "vertex", corner.vertex)}});
      }
    }
  }
  const Shape tool(detail::compound_or_single(solids), named);
  const BooleanResult cut = boolean(BooleanOp::Cut, {&body}, tool);
  const std::string all = [&corners] {
    std::string text;
    for (const Corner& corner : corners) {
      text += (text.empty() ? "" : ", ") + corner.vertex;
    }
    return text;
  }();
  std::vector<ErrorPlace> every;
  for (const Corner& corner : corners) {
    every.push_back(vertex_place(corner.vertex));
  }
  if (cut.pieces.size() != 1 || cut.touched.empty() || !cut.touched.front()) {
    throw std::runtime_error(placed_error("the vertex chamfer does not leave one closed solid",
           "the cut at " + all + " left " + std::to_string(cut.pieces.size()) + " pieces", every));
  }
  ShapePtr result = cut.pieces.front().shape;
  int solids_left = 0;
  for (TopExp_Explorer s(result->occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids_left;
  }
  bool closed = solids_left == 1;
  for (TopExp_Explorer s(result->occt(), TopAbs_SHELL); closed && s.More(); s.Next()) {
    closed = BRep_Tool::IsClosed(s.Current());
  }
  if (!closed || !detail::is_valid(result->occt())) {
    throw std::runtime_error(placed_error("the vertex chamfer does not leave one valid closed solid",
           "the cut at " + all + " left an invalid or open result", every));
  }
  // Each corner's whole triangle, one face.
  for (const Corner& corner : corners) {
    const std::string name = face_name(feature, "vertex", corner.vertex);
    const std::vector<int> faces = result->find_faces(name);
    bool whole = faces.size() == 1;
    if (whole) {
      const NameList& names = result->face_names(faces.front());
      whole = std::find(names.begin(), names.end(), name) != names.end();
    }
    const double perimeter = corner.points[0].Distance(corner.points[1]) +
                             corner.points[1].Distance(corner.points[2]) +
                             corner.points[2].Distance(corner.points[0]);
    if (whole) {
      whole = std::abs(area_of(result->face(faces.front())) - corner.area) <= corner.clearance * perimeter;
    }
    if (!whole) {
      throw std::runtime_error(placed_error("the vertex chamfer's new face is missing or is not the whole triangle",
             "the face " + name + " is missing, split or not the whole triangle", {vertex_place(corner.vertex)}));
    }
  }
  // Nothing but the tetrahedra removed.
  double removed = 0.0;
  for (const Corner& corner : corners) {
    removed += corner.volume;
  }
  const double before = detail::closed_volume_of(body.occt());
  const double after = detail::closed_volume_of(result->occt());
  if (std::abs(before - removed - after) > 1.0e-7 * std::max(1.0, std::abs(before)) + 1.0e-6) {
    throw std::runtime_error(placed_error("the vertex chamfer removed other material than the corners",
           "the cut at " + all + " removed " + length_text(before - after) + " mm3 instead of " +
               length_text(removed),
           every));
  }
  return result;
}

} // namespace

ShapePtr vertex_chamfer(const std::string& feature, const Shape& body,
                        const std::vector<VertexChamferCorner>& corners) {
  return detail::run("vertex chamfer", [&] { return cut_corners(feature, body, corners); });
}

} // namespace mitcad::geometry
