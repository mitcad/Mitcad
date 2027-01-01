// SPDX-License-Identifier: MIT
#include "mitcad/geometry/shape.hpp"

#include <algorithm>
#include <cstdint>
#include <map>
#include <optional>
#include <string_view>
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
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "former_names.hpp"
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

// The faces' first names as numbers, the same name one number
// (mitcad#5608): the edges and vertices are grouped and matched by the
// names of their faces without comparing, hashing or copying those names
// again for each of them. A face named after a long outline has a name of
// kilobytes (an extrusion's end faces, named after a region of hundreds of
// curves, 13 kB each): on a body of 800 faces, the names of the edges and
// vertices round those faces, worked out by their names, took most of a
// rounding's try and a third of a boolean's. A face without names has no
// number (-1). The names are the faces' own, `face_names` outlives this.
class PrimaryNames {
public:
  explicit PrimaryNames(const std::vector<NameList>& face_names) : m_ids(face_names.size(), -1) {
    std::unordered_map<std::string_view, int> ids;
    for (std::size_t f = 0; f < face_names.size(); ++f) {
      if (face_names[f].empty()) {
        continue;
      }
      const std::string& name = face_names[f].front();
      const auto added = ids.emplace(std::string_view(name), static_cast<int>(m_names.size()));
      if (added.second) {
        m_names.push_back(&name);
      }
      m_ids[f] = added.first->second;
    }
  }

  int id(int face) const { return face < 0 ? -1 : m_ids[static_cast<std::size_t>(face)]; }
  const std::string& name(int id) const { return *m_names[static_cast<std::size_t>(id)]; }
  std::size_t count() const { return m_names.size(); }

private:
  std::vector<int> m_ids;
  std::vector<const std::string*> m_names;
};

// The faces each first name matches as a reference (`index`'s, in
// increasing order), by the name's number; null where none does. Each name
// is looked up once.
std::vector<const std::vector<int>*> matched_faces(const ReferenceIndex& index, const PrimaryNames& names) {
  std::vector<const std::vector<int>*> matched(names.count(), nullptr);
  for (std::size_t id = 0; id < names.count(); ++id) {
    const auto found = index.find(names.name(static_cast<int>(id)));
    if (found != index.end()) {
      matched[id] = &found->second;
    }
  }
  return matched;
}

// Whether a reference's faces (matched_faces) hold `face`: whether the
// face's names match the reference (face_matches), as index_references
// lists every name and its parts before each '#'.
bool holds(const std::vector<int>* faces, int face) {
  return faces != nullptr && std::binary_search(faces->begin(), faces->end(), face);
}

// The edges or vertices (`adjacent`, per face) of the faces a reference
// matches (`faces`, matched_faces'), in increasing order: the only ones
// whose faces can match a set of references that includes it. Trying every
// edge and vertex of the shape for each name instead made naming
// quadratic: the results of a large body's features spent a fifth of their
// time on it.
std::vector<int> adjacent_to(const std::vector<int>* faces, const std::vector<std::vector<int>>& adjacent) {
  std::vector<int> found;
  if (faces == nullptr) {
    return found;
  }
  for (int face : *faces) {
    const std::vector<int>& near = adjacent[static_cast<std::size_t>(face)];
    found.insert(found.end(), near.begin(), near.end());
  }
  std::sort(found.begin(), found.end());
  found.erase(std::unique(found.begin(), found.end()), found.end());
  return found;
}

// Of several references that a matching edge or vertex must all reach
// (each by its faces, matched_faces'), the one whose faces have the fewest
// of them: the edges between a plate's top and each of its thousands of
// holes were each looked for among all the top's edges, quadratic in the
// holes.
const std::vector<int>* fewest_adjacent(const std::vector<const std::vector<int>*>& references,
                                        const std::vector<std::vector<int>>& adjacent) {
  const std::vector<int>* best = references.front();
  std::size_t fewest = SIZE_MAX;
  for (const std::vector<int>* faces : references) {
    std::size_t count = 0;
    if (faces != nullptr) {
      for (int face : *faces) {
        count += adjacent[static_cast<std::size_t>(face)].size();
      }
    }
    if (count < fewest) {
      fewest = count;
      best = faces;
    }
  }
  return best;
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

// Whether a vertex at the faces `at` (indices in `face_names`) is one where
// faces matching each of the references meet, each a face of its own.
bool corner_matches(const std::vector<NameList>& face_names, const std::vector<int>& at, const NameList& faces) {
  if (at.size() != faces.size()) {
    return false;
  }
  std::vector<bool> used(at.size(), false);
  for (const std::string& reference : faces) {
    bool found = false;
    for (std::size_t k = 0; k < at.size() && !found; ++k) {
      if (!used[k] && face_matches(face_names[static_cast<std::size_t>(at[k])], reference)) {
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

void Shape::set_clipped_names(std::vector<std::string> edges, std::vector<std::string> vertices) {
  if (edges.size() != m_edgeNames.size() || vertices.size() != m_vertexNames.size()) {
    return;
  }
  m_edgeNames = std::move(edges);
  m_vertexNames = std::move(vertices);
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

namespace {

// The measures {volume, area, x, y, z} of the shape moved by `motion`.
std::array<double, 5> moved_measures(const std::array<double, 5>& values, const gp_Trsf& motion) {
  const gp_Pnt centre = gp_Pnt(values[2], values[3], values[4]).Transformed(motion);
  return {values[0], values[1], centre.X(), centre.Y(), centre.Z()};
}

} // namespace

std::optional<std::array<double, 5>> Shape::measured() const {
  if (const auto own = m_measured.get()) {
    return own;
  }
  const auto common = m_common ? m_common->get() : std::nullopt;
  if (!common) {
    return std::nullopt;
  }
  const std::array<double, 5> values = moved_measures(*common, m_fromCommon);
  m_measured.set(values);
  return values;
}

void Shape::set_measured(const std::array<double, 5>& values) const {
  m_measured.set(values);
  if (m_common) {
    m_common->set(moved_measures(values, m_fromCommon.Inverted()));
  }
}

void Shape::share_measures(const Shape& source, const gp_Trsf& motion) {
  if (!source.m_common || !source.m_commonIntegrals) {
    return;
  }
  m_common = source.m_common;
  m_commonIntegrals = source.m_commonIntegrals;
  m_fromCommon = motion * source.m_fromCommon;
}

std::optional<Shape::SharedIntegrals> Shape::shared_integrals() const {
  std::optional<SharedIntegrals> found = m_commonIntegrals ? m_commonIntegrals->get() : std::nullopt;
  if (found) {
    found->motion = m_fromCommon * found->motion.Inverted();
  }
  return found;
}

void Shape::share_integrals(std::shared_ptr<const void> sums) const {
  if (sums && m_commonIntegrals && !m_commonIntegrals->get()) {
    m_commonIntegrals->set({std::move(sums), m_fromCommon});
  }
}

std::optional<std::array<double, 6>> Shape::turned_bounds(const std::array<double, 9>& turn) const {
  if (const auto kept = m_turnedBounds.get(); kept && *kept) {
    for (const TurnedBounds& one : **kept) {
      if (one.turn == turn) {
        return one.box;
      }
    }
  }
  return std::nullopt;
}

void Shape::keep_turned_bounds(const std::array<double, 9>& turn, const std::array<double, 6>& box) const {
  constexpr std::size_t kMost = 1024;
  const auto kept = m_turnedBounds.get();
  auto boxes = kept && *kept ? std::make_shared<std::vector<TurnedBounds>>(**kept)
                             : std::make_shared<std::vector<TurnedBounds>>();
  if (boxes->size() >= kMost) {
    boxes->erase(boxes->begin());
  }
  boxes->push_back({turn, box});
  // (Of two threads that add one at once, one's is made again when asked for.)
  m_turnedBounds.set(std::move(boxes));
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
  take(other.m_volumeByChanges, m_volumeByChanges);
  take(other.m_bounds, m_bounds);
  take(other.m_turnedBounds, m_turnedBounds);
  take(other.m_enclosingBounds, m_enclosingBounds);
  take(other.m_boundaryIndex, m_boundaryIndex);
  take(other.m_contactFaces, m_contactFaces);
  take(other.m_faceMeasures, m_faceMeasures);
  take(other.m_edgeCurves, m_edgeCurves);
  take(other.m_faceBoxes, m_faceBoxes);
  take(other.m_valid, m_valid);
  take(other.m_displayMeshed, m_displayMeshed);
  take(other.m_displayUnfinished, m_displayUnfinished);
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
  // (The first names by number, mitcad#5608: the same name, the same number.)
  const PrimaryNames primaries(m_faceNames);

  const auto count = static_cast<std::size_t>(m_edges.Extent());
  m_edgeFaces.assign(count, {-1, -1});
  m_edgeNames.assign(count, std::string());
  // The edges that a name is worked out for, by the numbers of their two
  // faces' first names (the smaller first): the edges whose names are the
  // same before they are numbered (make_edge_name of the two names).
  std::map<std::pair<int, int>, std::vector<int>> groups;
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
    std::sort(faces.begin(), faces.end(), [&primary, &primaries](int a, int b) {
      const std::string& pa = primary(a);
      const std::string& pb = primary(b);
      if (pa.empty() != pb.empty()) {
        return !pa.empty();
      }
      // (The same name by its number: not compared again.)
      if (pa.empty() || primaries.id(a) == primaries.id(b)) {
        return a < b;
      }
      return pa < pb;
    });
    std::array<int, 2> pair{-1, -1};
    if (faces.size() == 1) {
      pair = {faces[0], BRep_Tool::IsClosed(e, face(faces[0])) ? faces[0] : -1};
    } else if (faces.size() >= 2) {
      pair = {faces[0], faces[1]};
    }
    m_edgeFaces[static_cast<std::size_t>(i)] = pair;
    if (pair[0] >= 0 && pair[1] >= 0 && !primary(pair[0]).empty() && !primary(pair[1]).empty()) {
      const int a = primaries.id(pair[0]);
      const int b = primaries.id(pair[1]);
      groups[{std::min(a, b), std::max(a, b)}].push_back(i);
    }
  }
  if (groups.empty()) {
    return;
  }
  const ReferenceIndex index = index_references(m_faceNames);
  const std::vector<const std::vector<int>*> matched = matched_faces(index, primaries);
  std::vector<std::vector<int>> face_edges(m_faceNames.size());
  for (std::size_t i = 0; i < count; ++i) {
    const std::array<int, 2> pair = m_edgeFaces[i];
    for (int k = 0; k < 2; ++k) {
      if (pair[k] >= 0 && (k == 0 || pair[1] != pair[0])) {
        face_edges[static_cast<std::size_t>(pair[k])].push_back(static_cast<int>(i));
      }
    }
  }
  for (const auto& group : groups) {
    const std::vector<int>& members = group.second;
    const std::array<int, 2> pair = m_edgeFaces[static_cast<std::size_t>(members.front())];
    const std::string& a = primary(pair[0]);
    const std::string& b = primary(pair[1]);
    const std::vector<int>* on_a = matched[static_cast<std::size_t>(primaries.id(pair[0]))];
    const std::vector<int>* on_b = matched[static_cast<std::size_t>(primaries.id(pair[1]))];
    // Number the edges the way a reference resolves: among all edges between
    // faces matching the two names (edge_matches, by the faces the names
    // match).
    std::vector<int> candidates;
    for (int j : adjacent_to(fewest_adjacent({on_a, on_b}, face_edges), face_edges)) {
      const std::array<int, 2> at = m_edgeFaces[static_cast<std::size_t>(j)];
      if (at[0] >= 0 && at[1] >= 0 &&
          ((holds(on_a, at[0]) && holds(on_b, at[1])) || (holds(on_b, at[0]) && holds(on_a, at[1])))) {
        candidates.push_back(j);
      }
    }
    if (candidates.size() <= 1) {
      m_edgeNames[static_cast<std::size_t>(members.front())] = make_edge_name(a, b);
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
  // (The first names by number, mitcad#5608: the same name, the same number.)
  const PrimaryNames primaries(m_faceNames);
  const auto count = static_cast<std::size_t>(m_vertices.Extent());
  m_vertexFaces.assign(count, {});
  m_vertexNames.assign(count, std::string());
  // The vertices that a name is worked out for, by the numbers of their
  // faces' first names, sorted (one number for each face, as many times as
  // faces have the name): the vertices whose names are the same before
  // they are numbered.
  std::map<std::vector<int>, std::vector<int>> groups;
  for (int i = 0; i < m_vertices.Extent(); ++i) {
    const TopoDS_Vertex& v = vertex(i);
    if (!ancestors.Contains(v)) {
      continue;
    }
    std::vector<int>& faces = m_vertexFaces[static_cast<std::size_t>(i)];
    std::vector<int> ids;
    bool named = true;
    for (const TopoDS_Shape& ancestor : ancestors.FindFromKey(v)) {
      const int f = face_index(ancestor);
      if (f < 0 || std::find(faces.begin(), faces.end(), f) != faces.end()) {
        continue;
      }
      faces.push_back(f);
      if (m_faceNames[static_cast<std::size_t>(f)].empty()) {
        named = false;
      } else {
        ids.push_back(primaries.id(f));
      }
    }
    if (!named || ids.empty()) {
      continue;
    }
    std::sort(ids.begin(), ids.end());
    groups[ids].push_back(i);
  }
  if (groups.empty()) {
    return;
  }
  const ReferenceIndex index = index_references(m_faceNames);
  const std::vector<const std::vector<int>*> matched = matched_faces(index, primaries);
  std::vector<std::vector<int>> face_vertices(m_faceNames.size());
  for (std::size_t i = 0; i < count; ++i) {
    for (int f : m_vertexFaces[i]) {
      face_vertices[static_cast<std::size_t>(f)].push_back(static_cast<int>(i));
    }
  }
  for (const auto& group : groups) {
    const std::vector<int>& members = group.second;
    // The first names in their order as names (sorted), as the references
    // are matched (vertex_matches) and the name is made.
    std::vector<int> by_name = group.first;
    std::stable_sort(by_name.begin(), by_name.end(), [&primaries](int a, int b) {
      return a != b && primaries.name(a) < primaries.name(b);
    });
    std::vector<const std::vector<int>*> references;
    references.reserve(by_name.size());
    for (const int id : by_name) {
      references.push_back(matched[static_cast<std::size_t>(id)]);
    }
    const auto names = [&primaries, &by_name] {
      NameList faces;
      faces.reserve(by_name.size());
      for (const int id : by_name) {
        faces.push_back(primaries.name(id));
      }
      return faces;
    };
    std::vector<int> candidates;
    for (int j : adjacent_to(fewest_adjacent(references, face_vertices), face_vertices)) {
      // (vertex_matches by the faces the names match: each name a face of
      // its own, in their order.)
      const std::vector<int>& at = m_vertexFaces[static_cast<std::size_t>(j)];
      if (at.size() != references.size()) {
        continue;
      }
      std::vector<char> used(at.size(), 0);
      bool all = true;
      for (const std::vector<int>* reference : references) {
        bool found = false;
        for (std::size_t k = 0; k < at.size() && !found; ++k) {
          if (used[k] == 0 && holds(reference, at[k])) {
            used[k] = 1;
            found = true;
          }
        }
        if (!found) {
          all = false;
          break;
        }
      }
      if (all) {
        candidates.push_back(j);
      }
    }
    if (candidates.size() <= 1) {
      m_vertexNames[static_cast<std::size_t>(members.front())] = make_vertex_name(names());
      continue;
    }
    const NameList faces = names();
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
  return corner_matches(m_faceNames, m_vertexFaces[static_cast<std::size_t>(i)], faces);
}

namespace {

// The faces of a reference as a layer of former names has them: `joined`
// pieces that were none then as the whole face, where one has that very name
// and none is a piece of it; none where that does not hold.
std::optional<NameList> faces_then(const std::vector<NameList>& former, NameList faces, const NameList& joined) {
  for (std::string& face : faces) {
    const auto there = [&face](const NameList& names) { return face_matches(names, face); };
    if (std::find(joined.begin(), joined.end(), face) == joined.end() ||
        std::any_of(former.begin(), former.end(), there)) {
      continue;
    }
    face.erase(std::min(face.rfind('#'), face.size()));
    if (std::count_if(former.begin(), former.end(), there) != 1 ||
        std::none_of(former.begin(), former.end(), [&face](const NameList& names) {
          return std::find(names.begin(), names.end(), face) != names.end();
        })) {
      return std::nullopt;
    }
  }
  return faces;
}

// Whether the faces `at` have just the names `faces` as their first ones: "#k"
// counts the edges or vertices between the faces that those match.
bool first_names_are(const std::vector<NameList>& former, const std::vector<int>& at, NameList faces) {
  NameList first;
  for (const int f : at) {
    const NameList& names = former[static_cast<std::size_t>(f)];
    first.push_back(names.empty() ? std::string() : names.front());
  }
  std::sort(first.begin(), first.end());
  std::sort(faces.begin(), faces.end());
  return first == faces;
}

// What `faces`, with the "#k" `number` (-1 for none), meant in the newest layer
// that has it.
Shape::FormerFound found_then(const Shape::FormerLayers& layers, std::vector<Shape::FormerPlace> Shape::FormerNames::*list,
                              const NameList& faces, int number, const NameList& joined) {
  for (auto layer = layers.rbegin(); layer != layers.rend(); ++layer) {
    const std::vector<NameList>& former = *(*layer)->names;
    const std::optional<NameList> asked = faces_then(former, faces, joined);
    if (!asked) {
      continue;
    }
    const Shape::FormerPlace* found = nullptr;
    for (const Shape::FormerPlace& place : (**layer).*list) {
      if (!corner_matches(former, place.faces, *asked) ||
          (number >= 0 && (place.number != number || !first_names_are(former, place.faces, *asked)))) {
        continue;
      }
      if (found != nullptr) {
        return {};
      }
      found = &place;
    }
    if (found != nullptr) {
      const int merge = static_cast<int>(std::distance(layer, layers.rend())) - 1;
      return found->index < 0 ? Shape::FormerFound{}
                              : Shape::FormerFound{found->index, found->part, found->parts, merge};
    }
  }
  return {};
}

} // namespace

Shape::FormerFound Shape::former_face(const std::string& reference) const {
  return found_then(m_former, &FormerNames::faces, {reference}, -1, {});
}

Shape::FormerFound Shape::former_edge(const std::string& reference) const {
  const auto name = parse_composite_name(reference);
  return name && name->kind == 'E' ? found_then(m_former, &FormerNames::edges, name->faces, name->index, {})
                                   : FormerFound{};
}

int Shape::former_vertex(const std::string& reference, const NameList& joined) const {
  const auto name = parse_composite_name(reference);
  return name && name->kind == 'V' ? found_then(m_former, &FormerNames::vertices, name->faces, name->index, joined).index
                                   : -1;
}

void Shape::add_former_names(std::shared_ptr<const FormerNames> names) {
  if (names) {
    m_former.push_back(std::move(names));
  }
}

void Shape::take_former_names(const Shape& other, bool count) {
  FormerLayers layers;
  for (const std::shared_ptr<const FormerNames>& former : other.m_former) {
    if (std::shared_ptr<const FormerNames> carried = detail::names_carried(*former, other, *this, count)) {
      layers.push_back(std::move(carried));
    }
  }
  m_former = std::move(layers);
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

std::vector<int> Shape::vertices_at(const NameList& faces) const {
  std::vector<int> candidates;
  if (face_count() < kIndexedFaces || faces.empty()) {
    for (int i = 0; i < vertex_count(); ++i) {
      if (vertex_matches(i, faces)) {
        candidates.push_back(i);
      }
    }
    return candidates;
  }
  // A vertex that matches has a face matching each of the references, the
  // first one too: only the vertices of the faces that match it are
  // checked (mitcad#5736), in index order as above.
  std::shared_ptr<const FaceEdges> vertices = m_faceVertices.get().value_or(nullptr);
  if (!vertices) {
    auto made = std::make_shared<FaceEdges>(static_cast<std::size_t>(face_count()));
    for (int i = 0; i < vertex_count(); ++i) {
      for (const int f : m_vertexFaces[static_cast<std::size_t>(i)]) {
        if (f < 0 || f >= face_count()) {
          continue;
        }
        std::vector<int>& of = (*made)[static_cast<std::size_t>(f)];
        if (of.empty() || of.back() != i) {
          of.push_back(i);
        }
      }
    }
    vertices = made;
    m_faceVertices.set(vertices);
  }
  for (const int f : matching_faces(faces.front())) {
    for (const int i : (*vertices)[static_cast<std::size_t>(f)]) {
      if (vertex_matches(i, faces)) {
        candidates.push_back(i);
      }
    }
  }
  std::sort(candidates.begin(), candidates.end());
  candidates.erase(std::unique(candidates.begin(), candidates.end()), candidates.end());
  return candidates;
}

std::vector<int> Shape::matching_vertices(const std::string& reference) const {
  const auto name = parse_composite_name(reference);
  if (!name || name->kind != 'V') {
    return {};
  }
  return vertices_at(name->faces);
}

// What find_edges and find_vertices find, counted: their geometric order
// only numbers the candidates, so "#k" resolves when there are more than k.
bool Shape::resolves_edge(const std::string& reference) const {
  const auto name = parse_composite_name(reference);
  if (!name || name->kind != 'E') {
    return false;
  }
  const std::size_t count = edges_between(name->faces[0], name->faces[1]).size();
  return name->index < 0 ? count > 0 : static_cast<std::size_t>(name->index) < count;
}

bool Shape::resolves_vertex(const std::string& reference) const {
  const auto name = parse_composite_name(reference);
  if (!name || name->kind != 'V') {
    return false;
  }
  const std::size_t count = vertices_at(name->faces).size();
  return name->index < 0 ? count > 0 : static_cast<std::size_t>(name->index) < count;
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
  std::vector<int> candidates = sorted_vertices(vertices_at(name->faces));
  if (name->index < 0) {
    return candidates;
  }
  if (static_cast<std::size_t>(name->index) >= candidates.size()) {
    return {};
  }
  return {candidates[static_cast<std::size_t>(name->index)]};
}

ShapePtr with_former_names(const ShapePtr& result, const Shape& from) {
  if (!result || from.former_names().empty() || !result->former_names().empty()) {
    return result;
  }
  // (Another Shape: the result may be one that a cache keeps.)
  auto named = std::make_shared<Shape>(*result);
  named->take_former_names(from, true);
  return named;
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
