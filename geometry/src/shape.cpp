// SPDX-License-Identifier: MIT
#include "mitcad/geometry/shape.hpp"

#include <algorithm>
#include <cstdint>
#include <map>
#include <unordered_map>
#include <utility>

#include <BRepLib.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Plane.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>

#include "util.hpp"

namespace mitcad::geometry {
namespace {

using AncestorMap =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

const NameList kNoNames;

// The faces each reference matches (name_matches): every name of a face
// and its parts before each '#'. Faces in increasing order.
using ReferenceIndex = std::unordered_map<std::string, std::vector<int>>;

ReferenceIndex index_references(const std::vector<NameList>& face_names) {
  ReferenceIndex index;
  for (std::size_t f = 0; f < face_names.size(); ++f) {
    const int face = static_cast<int>(f);
    const auto add = [&index, face](std::string reference) {
      std::vector<int>& faces = index[std::move(reference)];
      if (faces.empty() || faces.back() != face) {
        faces.push_back(face);
      }
    };
    for (const std::string& name : face_names[f]) {
      add(name);
      for (std::size_t at = name.find('#'); at != std::string::npos; at = name.find('#', at + 1)) {
        add(name.substr(0, at));
      }
    }
  }
  return index;
}

// The edges or vertices (`adjacent`, per face) of the faces a reference
// matches, in increasing order: the only ones whose faces can match a
// set of references that includes it. Trying every edge and vertex of the
// shape for each name instead made naming quadratic: the results of a
// large body's features spent a fifth of their time on it.
std::vector<int> adjacent_to(const ReferenceIndex& index, const std::string& reference,
                             const std::vector<std::vector<int>>& adjacent) {
  std::vector<int> found;
  const auto faces = index.find(reference);
  if (faces == index.end()) {
    return found;
  }
  for (int face : faces->second) {
    const std::vector<int>& near = adjacent[static_cast<std::size_t>(face)];
    found.insert(found.end(), near.begin(), near.end());
  }
  std::sort(found.begin(), found.end());
  found.erase(std::unique(found.begin(), found.end()), found.end());
  return found;
}

// Of several references that a matching edge or vertex must all reach,
// the one whose faces have the fewest of them: the edges between a plate's
// top and each of its thousands of holes were each looked for among all
// the top's edges, quadratic in the holes.
const std::string& fewest_adjacent(const ReferenceIndex& index, const std::vector<std::string>& references,
                                   const std::vector<std::vector<int>>& adjacent) {
  const std::string* best = &references.front();
  std::size_t fewest = SIZE_MAX;
  for (const std::string& reference : references) {
    std::size_t count = 0;
    const auto faces = index.find(reference);
    if (faces != index.end()) {
      for (int face : faces->second) {
        count += adjacent[static_cast<std::size_t>(face)].size();
      }
    }
    if (count < fewest) {
      fewest = count;
      best = &reference;
    }
  }
  return *best;
}

bool on_plane(const TopoDS_Face& face) {
  Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
  if (const Handle(Geom_RectangularTrimmedSurface) trimmed =
          Handle(Geom_RectangularTrimmedSurface)::DownCast(surface);
      !trimmed.IsNull()) {
    surface = trimmed->BasisSurface();
  }
  return !Handle(Geom_Plane)::DownCast(surface).IsNull();
}

// Stores the curves on their planes of the edges of planar faces that have
// none. OCCT does not need them there (BRep_Tool::CurveOnPlane projects
// the 3D curve), but it projects anew on every call: booleans ask for each
// face's UV bounds and classify points on its faces many times, and the
// projections took two fifths of a large design's import. A new shape
// stores them once; edges it shares with earlier shapes have them already.
void store_curves_on_planes(const TopoDS_Shape& shape) {
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face& face = TopoDS::Face(faces.Current());
    if (!on_plane(face)) {
      continue;
    }
    for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
      BRepLib::BuildPCurveForEdgeOnPlane(TopoDS::Edge(edges.Current()), face);
    }
  }
}

} // namespace

Shape::Shape(TopoDS_Shape shape, const std::vector<NamedFace>& faces) : m_shape(std::move(shape)) {
  if (m_shape.IsNull()) {
    return;
  }
  map_faces(faces);
  derive_edge_names();
  derive_vertex_names();
  register_check();
}

Shape::Shape(TopoDS_Shape shape, const std::vector<NamedFace>& faces, DerivedNames derived)
    : m_shape(std::move(shape)) {
  if (m_shape.IsNull()) {
    return;
  }
  map_faces(faces);
  if (!take_derived(derived)) {
    derive_edge_names();
    derive_vertex_names();
  }
  register_check();
}

Shape::Shape(TopoDS_Shape shape, ShapeMap& faces, ShapeMap& edges, ShapeMap& vertices,
             std::vector<NameList> face_names, DerivedNames derived)
    : m_shape(std::move(shape)) {
  if (m_shape.IsNull()) {
    return;
  }
  store_curves_on_planes(m_shape);
  m_faces.Exchange(faces);
  m_edges.Exchange(edges);
  m_vertices.Exchange(vertices);
  if (face_names.size() == static_cast<std::size_t>(m_faces.Extent())) {
    m_faceNames = std::move(face_names);
  } else {
    m_faceNames.resize(static_cast<std::size_t>(m_faces.Extent()));
  }
  sort_face_names();
  if (!take_derived(derived)) {
    derive_edge_names();
    derive_vertex_names();
  }
  register_check();
}

void Shape::map_faces(const std::vector<NamedFace>& faces) {
  store_curves_on_planes(m_shape);
  TopExp::MapShapes(m_shape, TopAbs_FACE, m_faces);
  TopExp::MapShapes(m_shape, TopAbs_EDGE, m_edges);
  TopExp::MapShapes(m_shape, TopAbs_VERTEX, m_vertices);
  m_faceNames.resize(static_cast<std::size_t>(m_faces.Extent()));
  for (const NamedFace& named : faces) {
    const int index = m_faces.FindIndex(named.face);
    if (index > 0) {
      NameList& names = m_faceNames[static_cast<std::size_t>(index - 1)];
      names.insert(names.end(), named.names.begin(), named.names.end());
    }
  }
  sort_face_names();
}

void Shape::sort_face_names() {
  for (NameList& names : m_faceNames) {
    std::sort(names.begin(), names.end());
    names.erase(std::unique(names.begin(), names.end()), names.end());
  }
}

Shape::DerivedNames Shape::derived_names() const {
  DerivedNames derived;
  derived.edge_faces = m_edgeFaces;
  derived.edge_names = m_edgeNames;
  derived.vertex_faces = m_vertexFaces;
  derived.vertex_names = m_vertexNames;
  return derived;
}

void Shape::register_check() {
  if (detail::input_checks.load(std::memory_order_relaxed)) {
    detail::shape_made(*this, m_shape);
    m_checked = true;
  }
}

// Takes names derived for this B-rep when they fit its edges, vertices and
// faces (a face index out of range would be read past the face names).
bool Shape::take_derived(DerivedNames& derived) {
  const auto edges = static_cast<std::size_t>(m_edges.Extent());
  const auto vertices = static_cast<std::size_t>(m_vertices.Extent());
  const int faces = m_faces.Extent();
  const auto face_ok = [faces](int f) { return f >= -1 && f < faces; };
  if (derived.edge_faces.size() != edges || derived.edge_names.size() != edges ||
      derived.vertex_faces.size() != vertices || derived.vertex_names.size() != vertices ||
      (!derived.open_edge_names.empty() && derived.open_edge_names.size() != edges)) {
    return false;
  }
  for (const std::array<int, 2>& pair : derived.edge_faces) {
    if (!face_ok(pair[0]) || !face_ok(pair[1])) {
      return false;
    }
  }
  for (const std::vector<int>& at : derived.vertex_faces) {
    for (int f : at) {
      if (f < 0 || f >= faces) {
        return false;
      }
    }
  }
  m_edgeFaces = std::move(derived.edge_faces);
  m_edgeNames = std::move(derived.edge_names);
  m_vertexFaces = std::move(derived.vertex_faces);
  m_vertexNames = std::move(derived.vertex_names);
  if (std::any_of(derived.open_edge_names.begin(), derived.open_edge_names.end(),
                  [](const NameList& names) { return !names.empty(); })) {
    m_openEdgeNames = std::move(derived.open_edge_names);
  }
  return true;
}

void Shape::set_open_edge_names(const std::vector<NamedOpenEdge>& names) {
  m_openEdgeNames.clear();
  for (const NamedOpenEdge& named : names) {
    const int edge = edge_index(named.edge);
    if (edge < 0 || named.names.empty()) continue;
    if (m_openEdgeNames.empty()) m_openEdgeNames.resize(static_cast<std::size_t>(edge_count()));
    NameList& own = m_openEdgeNames[static_cast<std::size_t>(edge)];
    own.insert(own.end(), named.names.begin(), named.names.end());
    std::sort(own.begin(), own.end());
    own.erase(std::unique(own.begin(), own.end()), own.end());
  }
  name_free_curves();
}

std::string Shape::free_curve(int i) const {
  const std::array<int, 2> pair = m_edgeFaces[static_cast<std::size_t>(i)];
  if (pair[0] >= 0 || pair[1] >= 0) {
    return std::string();
  }
  std::string found;
  for (const std::string& name : open_edge_names(i)) {
    const std::string curve = curve_of_name(name);
    if (curve.empty()) {
      continue;
    }
    // Two own names (two curves an operation made one) name none.
    if (!found.empty() && found != curve) {
      return std::string();
    }
    found = curve;
  }
  return found;
}

void Shape::name_free_curves() {
  std::map<std::string, std::vector<int>> groups;
  for (int i = 0; i < edge_count(); ++i) {
    const std::array<int, 2> pair = m_edgeFaces[static_cast<std::size_t>(i)];
    if (pair[0] >= 0 || pair[1] >= 0) {
      continue;
    }
    m_edgeNames[static_cast<std::size_t>(i)].clear();
    const std::string curve = free_curve(i);
    if (!curve.empty() && !BRep_Tool::Degenerated(edge(i))) {
      groups[curve].push_back(i);
    }
  }
  // Numbered as a reference resolves them (edges_between): among the free
  // curves of the same name, in the geometric edge order.
  for (const auto& [curve, members] : groups) {
    if (members.size() == 1) {
      m_edgeNames[static_cast<std::size_t>(members.front())] = make_edge_name(curve, curve);
      continue;
    }
    const std::vector<int> sorted = sorted_edges(members);
    for (std::size_t k = 0; k < sorted.size(); ++k) {
      m_edgeNames[static_cast<std::size_t>(sorted[k])] = make_edge_name(curve, curve, static_cast<int>(k));
    }
  }
}

std::vector<Shape::NamedOpenEdge> Shape::named_open_edges() const {
  std::vector<NamedOpenEdge> result;
  if (!has_open_edge_names()) return result;
  for (int i = 0; i < edge_count(); ++i) {
    if (!open_edge_names(i).empty()) result.push_back({edge(i), open_edge_names(i)});
  }
  return result;
}

Shape::~Shape() {
  if (m_checked) {
    detail::shape_gone(*this);
  }
}

void Shape::keep_measures_of(const Shape& other) const {
  if (!other.m_shape.IsEqual(m_shape)) {
    return;
  }
  const auto take = [](const auto& from, const auto& to) {
    if (const auto value = from.get()) {
      to.set(*value);
    }
  };
  take(other.m_measured, m_measured);
  take(other.m_bounds, m_bounds);
  take(other.m_enclosingBounds, m_enclosingBounds);
  take(other.m_boundaryIndex, m_boundaryIndex);
  take(other.m_contactFaces, m_contactFaces);
  take(other.m_faceMeasures, m_faceMeasures);
  take(other.m_edgeCurves, m_edgeCurves);
  take(other.m_faceBoxes, m_faceBoxes);
  take(other.m_valid, m_valid);
  take(other.m_displayMeshed, m_displayMeshed);
  take(other.m_displaySection, m_displaySection);
}

const TopoDS_Face& Shape::face(int i) const {
  if (detail::input_checks.load(std::memory_order_relaxed)) {
    detail::shape_read(*this);
  }
  return TopoDS::Face(m_faces(i + 1));
}

const TopoDS_Edge& Shape::edge(int i) const {
  if (detail::input_checks.load(std::memory_order_relaxed)) {
    detail::shape_read(*this);
  }
  return TopoDS::Edge(m_edges(i + 1));
}

const TopoDS_Vertex& Shape::vertex(int i) const {
  if (detail::input_checks.load(std::memory_order_relaxed)) {
    detail::shape_read(*this);
  }
  return TopoDS::Vertex(m_vertices(i + 1));
}

const NameList& Shape::names_of_face(const TopoDS_Shape& face) const {
  const int i = face_index(face);
  return i < 0 ? kNoNames : m_faceNames[static_cast<std::size_t>(i)];
}

std::optional<std::string> Shape::name_of_edge(const TopoDS_Shape& edge) const {
  const int i = edge_index(edge);
  if (i < 0 || m_edgeNames[static_cast<std::size_t>(i)].empty()) {
    return std::nullopt;
  }
  return m_edgeNames[static_cast<std::size_t>(i)];
}

std::optional<std::string> Shape::name_of_vertex(const TopoDS_Shape& vertex) const {
  const int i = vertex_index(vertex);
  if (i < 0 || m_vertexNames[static_cast<std::size_t>(i)].empty()) {
    return std::nullopt;
  }
  return m_vertexNames[static_cast<std::size_t>(i)];
}

void Shape::derive_edge_names() {
  AncestorMap ancestors;
  TopExp::MapShapesAndUniqueAncestors(m_shape, TopAbs_EDGE, TopAbs_FACE, ancestors);
  const auto primary = [this](int f) -> const std::string& {
    static const std::string none;
    return f < 0 || m_faceNames[static_cast<std::size_t>(f)].empty()
               ? none
               : m_faceNames[static_cast<std::size_t>(f)].front();
  };

  const auto count = static_cast<std::size_t>(m_edges.Extent());
  m_edgeFaces.assign(count, {-1, -1});
  m_edgeNames.assign(count, std::string());
  std::vector<std::string> base(count);
  for (int i = 0; i < m_edges.Extent(); ++i) {
    const TopoDS_Edge& e = edge(i);
    if (BRep_Tool::Degenerated(e) || !ancestors.Contains(e)) {
      continue;
    }
    std::vector<int> faces;
    for (const TopoDS_Shape& ancestor : ancestors.FindFromKey(e)) {
      const int f = face_index(ancestor);
      if (f >= 0 && std::find(faces.begin(), faces.end(), f) == faces.end()) {
        faces.push_back(f);
      }
    }
    // Named faces first, by primary name; the edge is named after the first two.
    std::sort(faces.begin(), faces.end(), [&primary](int a, int b) {
      const std::string& pa = primary(a);
      const std::string& pb = primary(b);
      if (pa.empty() != pb.empty()) {
        return !pa.empty();
      }
      return pa != pb ? pa < pb : a < b;
    });
    std::array<int, 2> pair{-1, -1};
    if (faces.size() == 1) {
      pair = {faces[0], BRep_Tool::IsClosed(e, face(faces[0])) ? faces[0] : -1};
    } else if (faces.size() >= 2) {
      pair = {faces[0], faces[1]};
    }
    m_edgeFaces[static_cast<std::size_t>(i)] = pair;
    if (pair[0] >= 0 && pair[1] >= 0 && !primary(pair[0]).empty() && !primary(pair[1]).empty()) {
      base[static_cast<std::size_t>(i)] = make_edge_name(primary(pair[0]), primary(pair[1]));
    }
  }

  std::map<std::string, std::vector<int>> groups;
  for (std::size_t i = 0; i < count; ++i) {
    if (!base[i].empty()) {
      groups[base[i]].push_back(static_cast<int>(i));
    }
  }
  if (groups.empty()) {
    return;
  }
  const ReferenceIndex index = index_references(m_faceNames);
  std::vector<std::vector<int>> face_edges(m_faceNames.size());
  for (std::size_t i = 0; i < count; ++i) {
    const std::array<int, 2> pair = m_edgeFaces[i];
    for (int k = 0; k < 2; ++k) {
      if (pair[k] >= 0 && (k == 0 || pair[1] != pair[0])) {
        face_edges[static_cast<std::size_t>(pair[k])].push_back(static_cast<int>(i));
      }
    }
  }
  for (const auto& [name, members] : groups) {
    const std::array<int, 2> pair = m_edgeFaces[static_cast<std::size_t>(members.front())];
    const std::string& a = primary(pair[0]);
    const std::string& b = primary(pair[1]);
    // Number the edges the way a reference resolves: among all edges between
    // faces matching the two names.
    std::vector<int> candidates;
    for (int j : adjacent_to(index, fewest_adjacent(index, {a, b}, face_edges), face_edges)) {
      if (edge_matches(j, a, b)) {
        candidates.push_back(j);
      }
    }
    if (candidates.size() <= 1) {
      m_edgeNames[static_cast<std::size_t>(members.front())] = name;
      continue;
    }
    const std::vector<int> sorted = sorted_edges(candidates);
    for (int member : members) {
      const auto position = std::find(sorted.begin(), sorted.end(), member) - sorted.begin();
      m_edgeNames[static_cast<std::size_t>(member)] =
          make_edge_name(a, b, static_cast<int>(position));
    }
  }
}

void Shape::derive_vertex_names() {
  AncestorMap ancestors;
  TopExp::MapShapesAndUniqueAncestors(m_shape, TopAbs_VERTEX, TopAbs_FACE, ancestors);
  const auto count = static_cast<std::size_t>(m_vertices.Extent());
  m_vertexFaces.assign(count, {});
  m_vertexNames.assign(count, std::string());
  std::vector<NameList> primaries(count);
  for (int i = 0; i < m_vertices.Extent(); ++i) {
    const TopoDS_Vertex& v = vertex(i);
    if (!ancestors.Contains(v)) {
      continue;
    }
    std::vector<int>& faces = m_vertexFaces[static_cast<std::size_t>(i)];
    bool named = true;
    for (const TopoDS_Shape& ancestor : ancestors.FindFromKey(v)) {
      const int f = face_index(ancestor);
      if (f < 0 || std::find(faces.begin(), faces.end(), f) != faces.end()) {
        continue;
      }
      faces.push_back(f);
      const NameList& names = m_faceNames[static_cast<std::size_t>(f)];
      if (names.empty()) {
        named = false;
      } else {
        primaries[static_cast<std::size_t>(i)].push_back(names.front());
      }
    }
    if (!named || faces.empty()) {
      primaries[static_cast<std::size_t>(i)].clear();
    }
    std::sort(primaries[static_cast<std::size_t>(i)].begin(),
              primaries[static_cast<std::size_t>(i)].end());
  }

  std::map<NameList, std::vector<int>> groups;
  for (std::size_t i = 0; i < count; ++i) {
    if (!primaries[i].empty()) {
      groups[primaries[i]].push_back(static_cast<int>(i));
    }
  }
  if (groups.empty()) {
    return;
  }
  const ReferenceIndex index = index_references(m_faceNames);
  std::vector<std::vector<int>> face_vertices(m_faceNames.size());
  for (std::size_t i = 0; i < count; ++i) {
    for (int f : m_vertexFaces[i]) {
      face_vertices[static_cast<std::size_t>(f)].push_back(static_cast<int>(i));
    }
  }
  for (const auto& [faces, members] : groups) {
    std::vector<int> candidates;
    for (int j : adjacent_to(index, fewest_adjacent(index, faces, face_vertices), face_vertices)) {
      if (vertex_matches(j, faces)) {
        candidates.push_back(j);
      }
    }
    if (candidates.size() <= 1) {
      m_vertexNames[static_cast<std::size_t>(members.front())] = make_vertex_name(faces);
      continue;
    }
    const std::vector<int> sorted = sorted_vertices(candidates);
    for (int member : members) {
      const auto position = std::find(sorted.begin(), sorted.end(), member) - sorted.begin();
      m_vertexNames[static_cast<std::size_t>(member)] =
          make_vertex_name(faces, static_cast<int>(position));
    }
  }
}

bool Shape::edge_matches(int i, const std::string& a, const std::string& b) const {
  const std::array<int, 2> pair = m_edgeFaces[static_cast<std::size_t>(i)];
  if (pair[0] < 0 || pair[1] < 0) {
    return false;
  }
  const NameList& first = m_faceNames[static_cast<std::size_t>(pair[0])];
  const NameList& second = m_faceNames[static_cast<std::size_t>(pair[1])];
  return (face_matches(first, a) && face_matches(second, b)) ||
         (face_matches(first, b) && face_matches(second, a));
}

bool Shape::vertex_matches(int i, const NameList& faces) const {
  const std::vector<int>& at = m_vertexFaces[static_cast<std::size_t>(i)];
  if (at.size() != faces.size()) {
    return false;
  }
  std::vector<bool> used(at.size(), false);
  for (const std::string& reference : faces) {
    bool found = false;
    for (std::size_t k = 0; k < at.size() && !found; ++k) {
      if (!used[k] && face_matches(m_faceNames[static_cast<std::size_t>(at[k])], reference)) {
        used[k] = true;
        found = true;
      }
    }
    if (!found) {
      return false;
    }
  }
  return true;
}

// Edges and vertices are numbered in edge_order and vertex_order
// (mitcad#896), so that rounding noise does not swap ones lying
// symmetrically. Sorted by index first: ones alike in every component keep
// the order of their indices, as before.
std::vector<int> Shape::sorted_edges(std::vector<int> edges) const {
  std::sort(edges.begin(), edges.end());
  std::vector<TopoDS_Shape> shapes;
  shapes.reserve(edges.size());
  for (const int i : edges) {
    shapes.push_back(edge(i));
  }
  std::vector<int> sorted;
  sorted.reserve(edges.size());
  for (const std::size_t k : detail::edge_order(shapes)) {
    sorted.push_back(edges[k]);
  }
  return sorted;
}

std::vector<int> Shape::sorted_vertices(std::vector<int> vertices) const {
  std::sort(vertices.begin(), vertices.end());
  std::vector<TopoDS_Shape> shapes;
  shapes.reserve(vertices.size());
  for (const int i : vertices) {
    shapes.push_back(vertex(i));
  }
  std::vector<int> sorted;
  sorted.reserve(vertices.size());
  for (const std::size_t k : detail::vertex_order(shapes)) {
    sorted.push_back(vertices[k]);
  }
  return sorted;
}

// Below this many faces a reference is matched against every face's names.
constexpr int kIndexedFaces = 64;

std::vector<int> Shape::matching_faces(const std::string& reference) const {
  std::vector<int> matching;
  if (face_count() < kIndexedFaces) {
    for (int i = 0; i < face_count(); ++i) {
      if (face_matches(m_faceNames[static_cast<std::size_t>(i)], reference)) {
        matching.push_back(i);
      }
    }
  } else {
    std::shared_ptr<const FaceIndex> index = m_faceIndex.get().value_or(nullptr);
    if (!index) {
      // The references a name matches (name_matches): the name, and the
      // name up to each '#' in it.
      auto made = std::make_shared<FaceIndex>();
      for (int i = 0; i < face_count(); ++i) {
        for (const std::string& name : m_faceNames[static_cast<std::size_t>(i)]) {
          for (std::size_t end = 0; end <= name.size(); ++end) {
            if (end < name.size() && name[end] != '#') {
              continue;
            }
            std::vector<int>& faces = (*made)[name.substr(0, end)];
            if (faces.empty() || faces.back() != i) {
              faces.push_back(i);
            }
          }
        }
      }
      index = made;
      m_faceIndex.set(index);
    }
    const auto found = index->find(reference);
    if (found != index->end()) {
      matching = found->second;
    }
  }
  return matching;
}

std::vector<int> Shape::find_faces(const std::string& reference) const {
  const std::vector<int> matching = matching_faces(reference);
  // (One face needs no order: its key measures the face.)
  if (matching.size() == 1) {
    return matching;
  }
  // In the order FaceNamer::finish numbers pieces (mitcad#895), so that
  // the first face of a split face's name is its piece #0.
  std::vector<TopoDS_Shape> faces;
  faces.reserve(matching.size());
  for (const int i : matching) {
    faces.push_back(face(i));
  }
  std::vector<int> found;
  found.reserve(matching.size());
  for (const std::size_t k : detail::piece_order(faces)) {
    found.push_back(matching[k]);
  }
  return found;
}

std::vector<int> Shape::edges_between(const std::string& a, const std::string& b) const {
  std::vector<int> candidates;
  if (face_count() < kIndexedFaces) {
    for (int i = 0; i < edge_count(); ++i) {
      if (edge_matches(i, a, b)) {
        candidates.push_back(i);
      }
    }
  } else {
    // An edge between faces that match the two references bounds a face
    // of each: only the edges of the faces of the reference with fewer
    // edges are checked (mitcad#878), in index order as above. (Fewer
    // edges, not fewer faces, mitcad#889: an edge of a hole in a large
    // face named by the large face first checked all its thousands of
    // edges, 0.2 ms per projected edge.)
    std::shared_ptr<const FaceEdges> edges = m_faceEdges.get().value_or(nullptr);
    if (!edges) {
      auto made = std::make_shared<FaceEdges>(static_cast<std::size_t>(face_count()));
      for (int i = 0; i < edge_count(); ++i) {
        const std::array<int, 2> pair = m_edgeFaces[static_cast<std::size_t>(i)];
        for (const int f : pair) {
          if (f >= 0 && ((*made)[static_cast<std::size_t>(f)].empty() ||
                         (*made)[static_cast<std::size_t>(f)].back() != i)) {
            (*made)[static_cast<std::size_t>(f)].push_back(i);
          }
        }
      }
      edges = made;
      m_faceEdges.set(edges);
    }
    const std::vector<int> first = matching_faces(a);
    const std::vector<int> second = matching_faces(b);
    const auto edges_of = [&edges](const std::vector<int>& faces) {
      std::size_t count = 0;
      for (const int f : faces) {
        count += (*edges)[static_cast<std::size_t>(f)].size();
      }
      return count;
    };
    for (const int f : edges_of(first) <= edges_of(second) ? first : second) {
      for (const int i : (*edges)[static_cast<std::size_t>(f)]) {
        if (edge_matches(i, a, b)) {
          candidates.push_back(i);
        }
      }
    }
    std::sort(candidates.begin(), candidates.end());
    candidates.erase(std::unique(candidates.begin(), candidates.end()), candidates.end());
  }
  // A free curve's name is a pair of its own name (mitcad#3441).
  if (a == b && has_open_edge_names()) {
    bool added = false;
    for (int i = 0; i < edge_count(); ++i) {
      if (free_curve(i) == a && !BRep_Tool::Degenerated(edge(i))) {
        candidates.push_back(i);
        added = true;
      }
    }
    if (added) {
      std::sort(candidates.begin(), candidates.end());
      candidates.erase(std::unique(candidates.begin(), candidates.end()), candidates.end());
    }
  }
  return candidates;
}

std::vector<int> Shape::matching_edges(const std::string& reference) const {
  const auto name = parse_composite_name(reference);
  if (!name || name->kind != 'E') {
    return {};
  }
  return edges_between(name->faces[0], name->faces[1]);
}

std::vector<int> Shape::find_edges(const std::string& reference) const {
  const auto name = parse_composite_name(reference);
  if (!name || name->kind != 'E') {
    return {};
  }
  std::vector<int> candidates = sorted_edges(edges_between(name->faces[0], name->faces[1]));
  if (name->index < 0) {
    return candidates;
  }
  if (static_cast<std::size_t>(name->index) >= candidates.size()) {
    return {};
  }
  return {candidates[static_cast<std::size_t>(name->index)]};
}

std::vector<int> Shape::find_vertices(const std::string& reference) const {
  const auto name = parse_composite_name(reference);
  if (!name || name->kind != 'V') {
    return {};
  }
  std::vector<int> candidates;
  for (int i = 0; i < vertex_count(); ++i) {
    if (vertex_matches(i, name->faces)) {
      candidates.push_back(i);
    }
  }
  candidates = sorted_vertices(candidates);
  if (name->index < 0) {
    return candidates;
  }
  if (static_cast<std::size_t>(name->index) >= candidates.size()) {
    return {};
  }
  return {candidates[static_cast<std::size_t>(name->index)]};
}

std::vector<ShapePtr> solids(const Shape& shape) {
  std::vector<std::pair<detail::ShapeKey, ShapePtr>> keyed;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    std::vector<Shape::NamedFace> faces;
    for (TopExp_Explorer f(it.Current(), TopAbs_FACE); f.More(); f.Next()) {
      const NameList& names = shape.names_of_face(f.Current());
      if (!names.empty()) {
        faces.push_back({f.Current(), names});
      }
    }
    auto solid = std::make_shared<Shape>(it.Current(), faces);
    // A solid of a shape the checker found valid is valid (mitcad#855: a
    // later boolean then checks only where it changes it).
    if (shape.checked_valid().value_or(false)) {
      solid->set_checked_valid(true);
    }
    keyed.emplace_back(detail::shape_key(it.Current()), std::move(solid));
  }
  std::stable_sort(keyed.begin(), keyed.end(),
                   [](const auto& a, const auto& b) { return a.first < b.first; });
  std::vector<ShapePtr> result;
  for (auto& entry : keyed) {
    result.push_back(std::move(entry.second));
  }
  return result;
}

} // namespace mitcad::geometry
