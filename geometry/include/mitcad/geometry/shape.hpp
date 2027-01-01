// SPDX-License-Identifier: MIT
#pragma once

// Immutable B-rep results with persistent face names. Faces carry the names
// the creating operation gave them and that later operations carried through
// their history (see naming.hpp); edge and vertex names are derived from the
// faces that meet there when the shape is constructed.
//
// A Shape is immutable once made, and its own data may be read from several
// threads at once (the model computes on a worker thread, docs/
// architecture.md); what it remembers of itself (measured(), bounds()) is
// kept behind a lock. The TopoDS shape underneath shares sub-shapes with
// other results. The library's operations read it on several threads at
// once (the .f3d import's workers, mitcad#95): they never change their
// inputs (input_check.hpp), and those whose OCCT algorithms write into
// their inputs' sub-shapes work on copies (history.hpp, InputCopy); OCCT's
// builders still set bookkeeping flags (free, modified) on the sub-shapes
// they put into a new shape, which nothing reads. Triangulating it (the
// view) writes into its faces: not while another thread computes with it.

#include <algorithm>
#include <array>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#include <NCollection_IndexedMap.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Trsf.hxx>

#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/naming.hpp"

namespace mitcad::geometry {

using ShapeMap = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

// A value a const object works out once and keeps, which threads may read
// and set at the same time. A copy takes the value and a lock of its own.
template <class T>
class LazyValue {
public:
  LazyValue() = default;
  LazyValue(const LazyValue& other) : m_value(other.get()) {}
  LazyValue& operator=(const LazyValue& other) {
    if (this != &other) {
      std::optional<T> value = other.get();
      const std::lock_guard<std::mutex> lock(m_mutex);
      m_value = std::move(value);
    }
    return *this;
  }
  ~LazyValue() = default;

  std::optional<T> get() const {
    const std::lock_guard<std::mutex> lock(m_mutex);
    return m_value;
  }
  // Threads that work the value out at once all set the same value.
  void set(const T& value) const {
    const std::lock_guard<std::mutex> lock(m_mutex);
    m_value = value;
  }
  // The value, which is not kept any more: for one thread to go on with.
  std::optional<T> take() const {
    const std::lock_guard<std::mutex> lock(m_mutex);
    return std::exchange(m_value, std::nullopt);
  }

private:
  mutable std::mutex m_mutex;
  mutable std::optional<T> m_value;
};

// A LazyValue of the one object that worked it out: a copy of the object
// starts without it (what depends on the names, which a copy may have
// others of).
template <class T>
class OwnLazyValue : public LazyValue<T> {
public:
  OwnLazyValue() = default;
  OwnLazyValue(const OwnLazyValue&) : LazyValue<T>() {}
  OwnLazyValue& operator=(const OwnLazyValue& other) {
    if (this != &other) {
      this->set(T());
    }
    return *this;
  }
  ~OwnLazyValue() = default;
};

class Shape {
public:
  struct NamedFace {
    TopoDS_Shape face;
    NameList names;
  };

  // Exact source-profile provenance for an edge of a newly made shape.
  // Separate from canonical two-face edge names: several names preserve
  // an ambiguous history instead of guessing which source survived. A
  // free curve (an edge that bounds no face) may carry its own name here
  // instead (naming.hpp's make_curve_name, mitcad#3441), which gives it
  // its canonical name; operations carry it as they carry the others.
  struct NamedOpenEdge {
    TopoDS_Shape edge;
    NameList names;
  };

  // What the names of the faces give the edges and vertices: each edge's
  // two faces and name, each vertex's faces and name, in TopExp order, as
  // a shape works them out when it is made (persist.cpp keeps them with a
  // stored shape, mitcad#841).
  struct DerivedNames {
    std::vector<std::array<int, 2>> edge_faces;
    std::vector<std::string> edge_names;
    std::vector<std::vector<int>> vertex_faces;
    std::vector<std::string> vertex_names;
    std::vector<NameList> open_edge_names;
  };

  // Faces of `shape` that are not listed have no name. Listed faces that are
  // not part of the shape are ignored.
  explicit Shape(TopoDS_Shape shape, const std::vector<NamedFace>& faces = {});
  // The same shape with the edge and vertex names it was given (`derived`,
  // what a Shape of the same B-rep and face names worked out) instead of
  // working them out again; when their counts do not match the shape's
  // edges and vertices they are worked out.
  Shape(TopoDS_Shape shape, const std::vector<NamedFace>& faces, DerivedNames derived);
  // The same with the shape's faces, edges and vertices mapped already
  // (TopExp::MapShapes of `shape`; the maps are taken, left empty) and the
  // faces' names by face index (`face_names[i]` the names of face(i)),
  // which spares mapping the shape again and looking each face up
  // (persist.cpp, mitcad#887); names of another count than the faces
  // name none.
  Shape(TopoDS_Shape shape, ShapeMap& faces, ShapeMap& edges, ShapeMap& vertices,
        std::vector<NameList> face_names, DerivedNames derived);
  // The edge and vertex names this shape worked out (or was given), for a
  // Shape of the same B-rep, or of a copy of it with the same structure
  // (working_copy), with the same face names (mitcad#2719); without the
  // open edge names, which are set apart.
  DerivedNames derived_names() const;
  Shape(const Shape&) = default;
  Shape(Shape&&) = default;
  Shape& operator=(const Shape&) = default;
  Shape& operator=(Shape&&) = default;
  ~Shape();

  // Reads of the B-rep are the input check's (input_check.hpp).
  const TopoDS_Shape& occt() const {
    if (detail::input_checks.load(std::memory_order_relaxed)) {
      detail::shape_read(*this);
    }
    return m_shape;
  }

  // Faces, edges and vertices in TopExp order, 0-based.
  int face_count() const { return m_faces.Extent(); }
  const TopoDS_Face& face(int i) const;
  // Sorted; empty for an unnamed face.
  const NameList& face_names(int i) const { return m_faceNames[static_cast<std::size_t>(i)]; }

  int edge_count() const { return m_edges.Extent(); }
  const TopoDS_Edge& edge(int i) const;
  // Empty when a face at the edge has no name.
  const std::string& edge_name(int i) const { return m_edgeNames[static_cast<std::size_t>(i)]; }
  const NameList& open_edge_names(int i) const {
    static const NameList empty;
    return m_openEdgeNames.empty() ? empty : m_openEdgeNames[static_cast<std::size_t>(i)];
  }
  bool has_open_edge_names() const { return !m_openEdgeNames.empty(); }
  std::vector<NamedOpenEdge> named_open_edges() const;
  // Construction metadata of a fresh output only; never called on an
  // operation's input. Unmapped edges remain without provenance. The free
  // curves among the edges are named after their own names (mitcad#3441).
  void set_open_edge_names(const std::vector<NamedOpenEdge>& names);
  // The faces at edge i, the one with the smaller primary name first (the
  // face a two-distance chamfer measures its first distance on); -1 when
  // missing. Both are the same face for a seam.
  std::array<int, 2> edge_faces(int i) const { return m_edgeFaces[static_cast<std::size_t>(i)]; }

  int vertex_count() const { return m_vertices.Extent(); }
  const TopoDS_Vertex& vertex(int i) const;
  const std::string& vertex_name(int i) const {
    return m_vertexNames[static_cast<std::size_t>(i)];
  }
  // The faces at vertex i, in the order the vertex's names list them.
  const std::vector<int>& vertex_faces(int i) const { return m_vertexFaces[static_cast<std::size_t>(i)]; }

  // Index of a sub-shape of this shape, or -1.
  int face_index(const TopoDS_Shape& face) const { return m_faces.FindIndex(face) - 1; }
  int edge_index(const TopoDS_Shape& edge) const { return m_edges.FindIndex(edge) - 1; }
  int vertex_index(const TopoDS_Shape& vertex) const { return m_vertices.FindIndex(vertex) - 1; }

  // Names of a face of this shape; empty when unnamed or not a face of it.
  const NameList& names_of_face(const TopoDS_Shape& face) const;
  // Derived names; null when unnamed or not part of this shape.
  std::optional<std::string> name_of_edge(const TopoDS_Shape& edge) const;
  std::optional<std::string> name_of_vertex(const TopoDS_Shape& vertex) const;

  // Sub-shapes a reference resolves to (see naming.hpp), in a deterministic
  // geometric order. An edge reference without "#k" resolves to every edge
  // between matching faces.
  std::vector<int> find_faces(const std::string& reference) const;
  std::vector<int> find_edges(const std::string& reference) const;
  std::vector<int> find_vertices(const std::string& reference) const;
  // The faces whose names match a reference, in index order: what
  // find_faces finds without its geometric order, which measures every
  // face when several match (63 pieces of a modelled thread, mitcad#1464).
  // For whether a reference resolves, and to how many faces.
  std::vector<int> matching_faces(const std::string& reference) const;
  // The edges between the faces an edge reference names, its "#k" left
  // aside, in index order: find_edges without the order it numbers them
  // by, which measures every one.
  std::vector<int> matching_edges(const std::string& reference) const;
  // The vertices where faces matching a vertex reference's faces meet, its
  // "#k" left aside, in index order: find_vertices without the order it
  // numbers them by. A large shape goes through the vertices of the faces
  // its first face reference names, not every vertex (mitcad#5736: a pick
  // test asked about each of a body's thousands of vertices, and each
  // lookup compared every vertex's faces).
  std::vector<int> matching_vertices(const std::string& reference) const;
  // Whether an edge or vertex reference resolves to a sub-shape of this
  // shape: find_edges or find_vertices is not empty, found without the
  // geometric order, which measures each candidate (mitcad#5736).
  bool resolves_edge(const std::string& reference) const;
  bool resolves_vertex(const std::string& reference) const;

  // The faces, edges and vertices as they were before a join's face merge made
  // faces of different bodies one, by the names the faces had then
  // (mitcad#8151, W-663, W-768). A design saved while such a merge failed names
  // a place by faces that are one face now, or by the number of a piece that is
  // none any more, and today's names can fit two places there, or none. For a
  // reference that finds nothing by today's names alone.
  struct FormerPlace {
    // The face, edge or vertex of this shape that holds it; -1 for one that
    // is gone. The merge can have made that of several: this is `part` (from
    // 0) of `parts`, and the same one as then where `parts` is 1.
    int index = -1;
    int part = 0;
    int parts = 1;
    // The "#k" an edge or vertex had among those between the same faces; -1
    // for none.
    int number = -1;
    // Its faces, as indices in FormerNames::names: a face's own, the two of an
    // edge, those of a vertex.
    std::vector<int> faces;
  };
  struct FormerNames {
    std::shared_ptr<const std::vector<NameList>> names; // of each face then
    std::vector<FormerPlace> faces;
    std::vector<FormerPlace> edges;
    std::vector<FormerPlace> vertices;
  };
  using FormerLayers = std::vector<std::shared_ptr<const FormerNames>>;
  // One for each such merge the shape comes from, the oldest first; empty for
  // a shape without one. Kept with a stored shape.
  const FormerLayers& former_names() const { return m_former; }
  // What a reference meant there: the index is -1 where it meant nothing or
  // several, or something that is gone. `joined` are those of its faces that
  // are pieces ("#k") of a face known to be one again: such a piece that was
  // none before the merge either stands for the whole face it was then (the
  // reported F57:start(...)#1). Not for other names with a number, which can
  // mean another face than the one without it (a turned sweep's ends).
  struct FormerFound {
    int index = -1;
    int part = 0;
    int parts = 0;
    // Which of the merges (in former_names) counted the parts.
    int merge = 0;
  };
  FormerFound former_face(const std::string& reference) const;
  FormerFound former_edge(const std::string& reference) const;
  int former_vertex(const std::string& reference, const NameList& joined = {}) const;
  // Construction metadata of a fresh output only: the layers of a shape of the
  // same structure (a stored one, one moved by a location), or one more.
  void set_former_names(FormerLayers layers) { m_former = std::move(layers); }
  void add_former_names(std::shared_ptr<const FormerNames> names);
  // The same from the shape this one was made of, whatever of it is still
  // there (detail::names_carried): by a merge of faces alone, or with `count`
  // by any operation.
  void take_former_names(const Shape& other, bool count = false);

  // Volume, area and centre {volume, area, x, y, z} once query.cpp's
  // mass_properties has measured them; the shape never changes, and the
  // accurate integration of curved faces is costly.
  // A shape and its rigid copies (share_measures) measure alike: once one
  // of them is measured the others answer from it, the centre moved along.
  std::optional<std::array<double, 5>> measured() const;
  void set_measured(const std::array<double, 5>& values) const;
  // The volume of a body not measured since an operation changed it, as its
  // changes since the last measure add up, and the largest it had since then
  // (mitcad#8037: a body of many holes was integrated whole after each cut
  // only to see that it is not turned inside out). For such a check alone:
  // the volume that is reported is always mass_properties'.
  std::optional<std::array<double, 2>> volume_by_changes() const { return m_volumeByChanges.get(); }
  void keep_volume_by_changes(const std::array<double, 2>& values) const { m_volumeByChanges.set(values); }
  // Makes this shape, just made as `source` moved by the rigid `motion`,
  // share the volume, area and centre with it, whichever is measured first
  // (mitcad#6594: each of the 62 copies of a patterned body of curved faces
  // was measured anew). Only while no other thread has this shape.
  void share_measures(const Shape& source, const gp_Trsf& motion);
  // The bounding box {xmin, ymin, zmin, xmax, ymax, zmax} once query.cpp's
  // bounding_box has computed it: the optimal box of curved faces is
  // costly, and extrusions through all ask for the bodies' boxes again
  // and again.
  std::optional<std::array<double, 6>> bounds() const { return m_bounds.get(); }
  void set_bounds(const std::array<double, 6>& values) const { m_bounds.set(values); }
  // The box that holds the shape once query.cpp's enclosing_box has made
  // it (mitcad#1656: the sketch Dimension tool tests every body of an
  // assembly against its plane with it, again for each tool).
  std::optional<std::array<double, 6>> enclosing_bounds() const { return m_enclosingBounds.get(); }
  void set_enclosing_bounds(const std::array<double, 6>& values) const { m_enclosingBounds.set(values); }
  // What the bridge's boundary distances keep of the shape between calls
  // (its faces' projections, costly to set up, and asked for again and
  // again by the .f3d import); null until the first call. The kept object
  // has a lock of its own.
  std::shared_ptr<void> boundary_index() const { return m_boundaryIndex.get().value_or(nullptr); }
  void set_boundary_index(std::shared_ptr<void> index) const { m_boundaryIndex.set(std::move(index)); }

  // The body's volume and surface integrals as far as they are made
  // (analysis::BodyIntegrals, which this library does not name; the
  // bridge's measure and properties, mitcad#7910): a measurement stopped
  // part way goes on from there, and a body measured once answers at once.
  // Taken out by the thread that measures and kept again after it, so that
  // no two threads have them at once and a crash of the kernel in between
  // leaves none; null then and until the first time. A copy of the Shape
  // starts without them.
  std::shared_ptr<void> take_integrals() const { return m_integrals.take().value_or(nullptr); }
  void keep_integrals(std::shared_ptr<void> integrals) const { m_integrals.set(std::move(integrals)); }
  // The sums of those integrals, once a body has them all, for the shape and
  // its rigid copies (share_measures, mitcad#8051: each copy of a pattern was
  // integrated anew), whichever is measured first. `motion` moves the one
  // that was measured to this one. The type is the analysis library's.
  struct SharedIntegrals {
    std::shared_ptr<const void> sums;
    gp_Trsf motion;
  };
  std::optional<SharedIntegrals> shared_integrals() const;
  // Tells which shapes have those sums in common: the same for a shape and
  // its rigid copies.
  const void* integrals_in_common() const { return m_commonIntegrals.get(); }
  void share_integrals(std::shared_ptr<const void> sums) const;

  // The shape's box turned by a rotation (row-major) about the origin, once
  // placed_bounding_box (transform.hpp) has made it, for an assembly's
  // turned components (mitcad#8051); none for another rotation. The last
  // 1024 rotations are kept.
  std::optional<std::array<double, 6>> turned_bounds(const std::array<double, 9>& turn) const;
  void keep_turned_bounds(const std::array<double, 9>& turn, const std::array<double, 6>& box) const;

  // Contact preparation belongs to this immutable geometry and location,
  // never to a tool/distance or an operation answer. Bounds and planes use the
  // geometry, independent of triangulation quality, keyed also by contact
  // tolerance (ordinary and near-contact joins).
  std::shared_ptr<const void> kept_contact_faces() const { return m_contactFaces.get().value_or(nullptr); }
  void keep_contact_faces(std::shared_ptr<const void> faces) const { m_contactFaces.set(std::move(faces)); }

  // Each face's surface kind and area (query.cpp's face_infos), once
  // measured: the .f3d import asks for the faces of the same large body
  // again and again (an extrusion's face lookups on a body of 5 000 faces
  // measured every face's area dozens of times); null until then.
  struct FaceMeasure {
    std::string surface;
    double area = 0.0;
  };
  using FaceMeasures = std::vector<FaceMeasure>;
  std::shared_ptr<const FaceMeasures> face_measures() const { return m_faceMeasures.get().value_or(nullptr); }
  void set_face_measures(std::shared_ptr<const FaceMeasures> measures) const {
    m_faceMeasures.set(std::move(measures));
  }

  // Each named edge's middle (query.hpp's edge_middles) and each edge's
  // curve (datum.hpp's edge_geometries), once worked out: the .f3d import
  // asks for the edges of the same large bodies before every rounding and
  // sketch (mitcad#119: bodies of 60 000 edges measured edge by edge each
  // time). Null until then; the types are those of query.hpp and
  // datum.hpp, which name this header.
  std::shared_ptr<const void> kept_edge_middles() const { return m_edgeMiddles.get().value_or(nullptr); }
  void keep_edge_middles(std::shared_ptr<const void> middles) const { m_edgeMiddles.set(std::move(middles)); }
  std::shared_ptr<const void> kept_edge_curves() const { return m_edgeCurves.get().value_or(nullptr); }
  void keep_edge_curves(std::shared_ptr<const void> curves) const { m_edgeCurves.set(std::move(curves)); }

  // Boxes {xmin, ymin, zmin, xmax, ymax, zmax} that hold each face, in face
  // order (query.hpp's face_boxes), once worked out; null until then.
  using FaceBoxes = std::vector<std::array<double, 6>>;
  std::shared_ptr<const FaceBoxes> kept_face_boxes() const { return m_faceBoxes.get().value_or(nullptr); }
  void keep_face_boxes(std::shared_ptr<const FaceBoxes> boxes) const { m_faceBoxes.set(std::move(boxes)); }

  // The last wrap of the shape (wrap_body.cpp): its extent in the wrap's
  // frame and the wrapped body, so that OK after a preview of the same wrap
  // does not bend the body again (mitcad#7461). Null until then, and in a
  // copy of the Shape. The type is wrap_body.cpp's.
  std::shared_ptr<const void> kept_wrap() const { return m_wrap.get().value_or(nullptr); }
  void keep_wrap(std::shared_ptr<const void> wrap) const { m_wrap.set(std::move(wrap)); }

  // The shape's openings and which of them each edge lies on (surfaces.hpp's
  // open_boundary_index), once worked out: the view names a free edge by its
  // opening at every pick, and a body of 3 663 free edges had all its 574
  // openings worked out again for each of them under the pointer
  // (mitcad#8048). Null until then, and in a copy of the Shape. The type is
  // surfaces.hpp's.
  std::shared_ptr<const void> kept_openings() const { return m_openings.get().value_or(nullptr); }
  void keep_openings(std::shared_ptr<const void> openings) const { m_openings.set(std::move(openings)); }

  // Whether OCCT's checker finds the shape valid, once something asked
  // (transforms check their input once instead of every copy they make).
  std::optional<bool> checked_valid() const { return m_valid.get(); }
  void set_checked_valid(bool valid) const { m_valid.set(valid); }

  // Whether a meshing of every face for display ran to its end on another
  // thread (the view's meshes, made at the end of a job, mitcad#398). A
  // face it left without a triangulation is one OCCT's mesher fails on;
  // the view then draws the faces that have one and never meshes the shape
  // again itself: meshing such a face again can take without end, and the
  // view would do it on the UI thread (mitcad#589).
  bool display_meshed() const { return m_displayMeshed.get().value_or(false); }
  void set_display_meshed() const { m_displayMeshed.set(true); }

  // Whether a preview's meshing for display left faces of the shape without
  // a triangulation, for their time or a cancel (mitcad#7825). Not meshed to
  // the end, so the next job meshes it; until then the view does not mesh
  // it itself: such a face can take as long there, on the UI thread.
  bool display_unfinished() const { return m_displayUnfinished.get().value_or(false); }
  void set_display_unfinished() const { m_displayUnfinished.set(true); }

  // The interactive preview tier of the view's meshes (mitcad#635): a
  // preview's body is drawn through a stand-in, an independent_copy of it
  // meshed for interactive previews on the model's thread, and the body's
  // own faces stay without triangulations until the job that meshes it at
  // the view's final quality, so the two qualities never share a face and
  // nothing the view reads is meshed again on another thread. The body
  // holds its stand-in weakly (whoever draws it keeps it), the stand-in
  // its body weakly too.
  std::shared_ptr<Shape> display_stand_in() const {
    return m_displayStandIn.get().value_or(std::weak_ptr<Shape>()).lock();
  }
  void set_display_stand_in(const std::shared_ptr<Shape>& stand_in) const { m_displayStandIn.set(stand_in); }
  // On a stand-in: the body it is drawn for, and that its meshes are the
  // interactive tier's.
  bool display_interactive() const { return m_standInFor.get().has_value(); }
  std::shared_ptr<Shape> stand_in_for() const {
    return m_standInFor.get().value_or(std::weak_ptr<Shape>()).lock();
  }
  void set_stand_in_for(const std::shared_ptr<Shape>& shape) const { m_standInFor.set(shape); }

  // The size of the section of a body swept along a route (a Flex item,
  // mitcad#1713), which the view meshes it by (io::MeshOptions::section);
  // 0 for any other shape. keep_measures_of takes it, an independent_copy
  // does not.
  double display_section() const { return m_displaySection.get().value_or(0.0); }
  void set_display_section(double size) const { m_displaySection.set(size); }

  // Section Analysis' copy of the shape (mitcad#3086): an independent_copy
  // with copies of the shape's meshes, made once on the thread that owns
  // the shape (the bridge's prepare of the section worker's rounds) and
  // kept with it, so that a new distance does not copy every body it cuts
  // on the UI thread again. Nothing writes into it after it is made: each
  // round clips a copy of its own of it (section_source()), whose new
  // faces it meshes. Null until the first section, and for a Shape copied
  // and given another B-rep since (the copy is kept with the B-rep it was
  // made of); independent_copy and keep_measures_of do not take it.
  std::shared_ptr<Shape> kept_section_copy() const {
    const std::optional<std::pair<TopoDS_Shape, std::shared_ptr<Shape>>> kept = m_sectionCopy.get();
    return kept && kept->first.IsEqual(m_shape) ? kept->second : nullptr;
  }
  void keep_section_copy(std::shared_ptr<Shape> copy) const {
    m_sectionCopy.set(std::make_pair(m_shape, std::move(copy)));
  }
  // Lets the kept copy go (mitcad#4530: no section is shown any more, and
  // a large assembly kept a copy of every body a plane had reached, with
  // its meshes); the next section copies the body again. A round that
  // still reads the copy holds it until it ends.
  void drop_section_copy() const { m_sectionCopy.set(std::make_pair(m_shape, std::shared_ptr<Shape>())); }
  // On such a copy: that it is one, read only.
  bool section_source() const { return m_sectionSource.get().value_or(false); }
  void set_section_source() const { m_sectionSource.set(true); }
  // The largest tolerance of the shape's vertices, edges and faces, once
  // worked out: Section Analysis asks it of every body at every distance
  // (mitcad#8164). None until then, and for a Shape copied and given another
  // B-rep since.
  std::optional<double> kept_tolerance() const {
    const std::optional<std::pair<TopoDS_Shape, double>> kept = m_tolerance.get();
    return kept && kept->first.IsEqual(m_shape) ? std::optional<double>(kept->second) : std::nullopt;
  }
  void keep_tolerance(double tolerance) const { m_tolerance.set(std::make_pair(m_shape, tolerance)); }
  // On what a section's plane left of a shape (the bridge's clips): for
  // each face, the index of the face of the clipped shape it is a piece of,
  // -1 for a cap (mitcad#6956: the selection's fill is drawn from the
  // pieces, whose triangles the view draws, not from the whole face's).
  // Empty on any other shape.
  const std::vector<int>& clipped_from() const { return m_clippedFrom; }
  // Construction metadata of a fresh clip only.
  void set_clipped_from(std::vector<int> faces) { m_clippedFrom = std::move(faces); }
  // On such a shape: names its edges and vertices (by index, empty for none)
  // as those of the clipped shape they are pieces of, in place of the names
  // derived from its own faces, whose numbers ("#k") count the pieces
  // (mitcad#6991: a pick on the clip refers to the clipped shape). Several
  // pieces of one edge have its one name; find_edges and find_vertices
  // resolve the names on the clipped shape, not here. Lists of other lengths
  // than the shape's edges and vertices change nothing. Construction
  // metadata of a fresh clip only.
  void set_clipped_names(std::vector<std::string> edges, std::vector<std::string> vertices);

  // Takes what was worked out of `other`, a Shape of the same B-rep (the
  // same TopoDS_Shape, with other face names), that does not depend on
  // face names: the measures, the box, the face measures and boxes, the
  // edges' curves, the boundary index, the checker's verdict (mitcad#244)
  // whether it was meshed for display (or left unfinished by a preview) and
  // its section for display. Edge
  // middles and the face index carry names; they are
  // worked out anew.
  void keep_measures_of(const Shape& other) const;

  // Whether the shape is a boolean's result with its coplanar faces and
  // collinear edges merged (OCCT's ShapeUpgrade_UnifySameDomain): what is
  // left unmerged in it stays so in the merge after a later boolean
  // (far_features.hpp). Not kept in stored results.
  bool unified() const { return m_unified; }
  void set_unified(bool unified) { m_unified = unified; }

  // Faces, by one of their names each, that lie on one surface and meet
  // but stay apart in the join of faces on one surface
  // (join_same_surfaces): the pieces of one chamfer that the geometry
  // kernel walked apart and the walked faces' conversion put on one cone,
  // each keeping the name the chamfer gave it (canonical_walked,
  // mitcad#4927). Carried with the notes (copy_notes); not kept in stored
  // shapes.
  void keep_apart(const std::string& a, const std::string& b) { m_keptApart.push_back({a, b}); }
  bool kept_apart(int a, int b) const {
    if (m_keptApart.empty() || a < 0 || b < 0 || a >= face_count() || b >= face_count()) {
      return false;
    }
    const auto named = [this](int f, const std::string& name) {
      const NameList& names = face_names(f);
      return std::find(names.begin(), names.end(), name) != names.end();
    };
    for (const std::array<std::string, 2>& pair : m_keptApart) {
      if ((named(a, pair[0]) && named(b, pair[1])) || (named(a, pair[1]) && named(b, pair[0]))) {
        return true;
      }
    }
    return false;
  }

  // A place a note is about (mitcad#1327): a face, an edge or a vertex of
  // the shape by its name, or a point in the shape's coordinates. The model
  // gives them as the warning notice's places, and the application paints
  // them in the view while the pointer is over the warning.
  struct NotePlace {
    enum class Kind { Face, Edge, Vertex, Point };
    Kind kind = Kind::Point;
    std::string name; // (Face, Edge, Vertex)
    std::array<double, 3> point{}; // (Point)

    static NotePlace of(Kind kind, std::string name) {
      NotePlace place;
      place.kind = kind;
      place.name = std::move(name);
      return place;
    }
    static NotePlace at(double x, double y, double z) {
      NotePlace place;
      place.point = {x, y, z};
      return place;
    }
  };

  // What is wrong with the shape the operation made, although it is kept
  // (a fillet's corner that folds back on itself); the model shows them as
  // warnings. Each with its places (none for a note added without).
  const std::vector<std::string>& notes() const { return m_notes; }
  const std::vector<std::vector<NotePlace>>& note_places() const { return m_notePlaces; }
  void add_note(std::string note, std::vector<NotePlace> places = {}) {
    m_notes.push_back(std::move(note));
    m_notePlaces.push_back(std::move(places));
  }
  // What is worth knowing of how it was built but needs no action (a
  // fillet made 0.1 % smaller than asked, mitcad#1106); the model shows
  // them as information, in the feature's details.
  const std::vector<std::string>& infos() const { return m_infos; }
  void add_info(std::string info) { m_infos.push_back(std::move(info)); }
  // What the command's panel points out while it is open, with its places,
  // but the user accepts with the result (mitcad#1914: a fillet's tangent
  // chain that stops where other sharp edges meet, its edges left sharp):
  // the model gives them as information notices that mark nothing once the
  // feature is accepted. Not kept in stored shapes (the model keeps them
  // with the feature's result).
  const std::vector<std::string>& remarks() const { return m_remarks; }
  const std::vector<std::vector<NotePlace>>& remark_places() const { return m_remarkPlaces; }
  void add_remark(std::string remark, std::vector<NotePlace> places = {}) {
    m_remarks.push_back(std::move(remark));
    m_remarkPlaces.push_back(std::move(places));
  }
  // The other shape's notes, infos and remarks added to this one's, and
  // the faces it keeps apart (keep_apart).
  void copy_notes(const Shape& other) {
    m_keptApart.insert(m_keptApart.end(), other.m_keptApart.begin(), other.m_keptApart.end());
    // (Places kept beside their notes: one list per note.)
    m_notePlaces.resize(m_notes.size());
    m_notes.insert(m_notes.end(), other.m_notes.begin(), other.m_notes.end());
    for (std::size_t k = 0; k < other.m_notes.size(); ++k) {
      m_notePlaces.push_back(k < other.m_notePlaces.size() ? other.m_notePlaces[k] : std::vector<NotePlace>());
    }
    m_infos.insert(m_infos.end(), other.m_infos.begin(), other.m_infos.end());
    m_remarkPlaces.resize(m_remarks.size());
    m_remarks.insert(m_remarks.end(), other.m_remarks.begin(), other.m_remarks.end());
    for (std::size_t k = 0; k < other.m_remarks.size(); ++k) {
      m_remarkPlaces.push_back(k < other.m_remarkPlaces.size() ? other.m_remarkPlaces[k]
                                                               : std::vector<NotePlace>());
    }
  }

private:
  void map_faces(const std::vector<NamedFace>& faces);
  void sort_face_names();
  void register_check();
  bool take_derived(DerivedNames& derived);
  void derive_edge_names();
  void derive_vertex_names();
  // The names of the free curves that carry a name of their own
  // (naming.hpp's make_curve_name, mitcad#3441), from the open edge names.
  void name_free_curves();
  // The <curve> of edge i's own name when it is a free curve that has one;
  // empty otherwise.
  std::string free_curve(int i) const;
  bool edge_matches(int i, const std::string& a, const std::string& b) const;
  // The edges between faces matching `a` and `b`, in index order; for a
  // == b also the free curves whose own name matches it (mitcad#3441).
  std::vector<int> edges_between(const std::string& a, const std::string& b) const;
  bool vertex_matches(int i, const NameList& faces) const;
  // The vertices that match a vertex name's faces (vertex_matches), in
  // index order; through m_faceVertices on a large shape.
  std::vector<int> vertices_at(const NameList& faces) const;
  std::vector<int> sorted_edges(std::vector<int> edges) const;
  std::vector<int> sorted_vertices(std::vector<int> vertices) const;

  TopoDS_Shape m_shape;
  ShapeMap m_faces;
  ShapeMap m_edges;
  ShapeMap m_vertices;
  std::vector<NameList> m_faceNames;
  std::vector<std::array<int, 2>> m_edgeFaces;
  std::vector<std::string> m_edgeNames;
  std::vector<NameList> m_openEdgeNames;
  std::vector<std::vector<int>> m_vertexFaces;
  std::vector<std::string> m_vertexNames;
  FormerLayers m_former; // former_names()
  LazyValue<std::array<double, 5>> m_measured;
  LazyValue<std::array<double, 2>> m_volumeByChanges; // volume_by_changes()
  // The measures shared by a shape and its rigid copies, in the coordinates
  // of the first of them, and the motion from those to this shape's.
  std::shared_ptr<LazyValue<std::array<double, 5>>> m_common = std::make_shared<LazyValue<std::array<double, 5>>>();
  gp_Trsf m_fromCommon;
  // The sums of the integrals shared alike, with the measured shape's motion
  // from the common coordinates (share_integrals()).
  std::shared_ptr<LazyValue<SharedIntegrals>> m_commonIntegrals = std::make_shared<LazyValue<SharedIntegrals>>();
  LazyValue<std::array<double, 6>> m_bounds;
  struct TurnedBounds {
    std::array<double, 9> turn;
    std::array<double, 6> box;
  };
  LazyValue<std::shared_ptr<const std::vector<TurnedBounds>>> m_turnedBounds; // turned_bounds()
  LazyValue<std::array<double, 6>> m_enclosingBounds;
  LazyValue<std::shared_ptr<void>> m_boundaryIndex;
  OwnLazyValue<std::shared_ptr<void>> m_integrals; // take_integrals()
  LazyValue<std::shared_ptr<const void>> m_contactFaces;
  LazyValue<std::shared_ptr<const FaceMeasures>> m_faceMeasures;
  LazyValue<std::shared_ptr<const void>> m_edgeMiddles;
  LazyValue<std::shared_ptr<const void>> m_edgeCurves;
  LazyValue<std::shared_ptr<const FaceBoxes>> m_faceBoxes;
  OwnLazyValue<std::shared_ptr<const void>> m_wrap;
  OwnLazyValue<std::shared_ptr<const void>> m_openings;
  LazyValue<bool> m_valid;
  LazyValue<bool> m_displayMeshed;
  LazyValue<bool> m_displayUnfinished;
  LazyValue<std::weak_ptr<Shape>> m_displayStandIn;
  LazyValue<std::weak_ptr<Shape>> m_standInFor;
  LazyValue<double> m_displaySection;
  LazyValue<std::pair<TopoDS_Shape, std::shared_ptr<Shape>>> m_sectionCopy;
  LazyValue<bool> m_sectionSource;
  LazyValue<std::pair<TopoDS_Shape, double>> m_tolerance; // kept_tolerance()
  std::vector<int> m_clippedFrom; // clipped_from()
  // A large shape's faces by each reference that matches one of their
  // names (naming.hpp: the name, or the name before a "#k"), made the
  // first time a face is looked for (mitcad#181: finding faces one by one
  // on a body of 23 000 faces scanned every face's names each time).
  using FaceIndex = std::unordered_map<std::string, std::vector<int>>;
  LazyValue<std::shared_ptr<const FaceIndex>> m_faceIndex;
  // A large shape's edges of each face (from m_edgeFaces), made the first
  // time an edge is looked for: find_edges goes through the edges of the
  // faces its reference names instead of every edge (mitcad#878: a sketch
  // projecting 5 000 edges of a large body took 3 s, each edge's name
  // compared with every edge's faces).
  using FaceEdges = std::vector<std::vector<int>>;
  LazyValue<std::shared_ptr<const FaceEdges>> m_faceEdges;
  // A large shape's vertices of each face (from m_vertexFaces), made the
  // first time a vertex is looked for (mitcad#5736), as m_faceEdges.
  LazyValue<std::shared_ptr<const FaceEdges>> m_faceVertices;
  bool m_unified = false;
  std::vector<std::array<std::string, 2>> m_keptApart;
  std::vector<std::string> m_notes;
  std::vector<std::vector<NotePlace>> m_notePlaces;
  std::vector<std::string> m_infos;
  std::vector<std::string> m_remarks;
  std::vector<std::vector<NotePlace>> m_remarkPlaces;
  // Registered with the input check when made.
  bool m_checked = false;
};

using ShapePtr = std::shared_ptr<Shape>;

// The result of an operation on `from`, with what is left there of the names
// from before a join's merge (Shape::former_names) where it lost them on its
// way (a fillet or shell is built again and mended in many ways); the result
// itself where there are none.
ShapePtr with_former_names(const ShapePtr& result, const Shape& from);

// The solids of a shape, each with its faces' names, in a deterministic
// geometric order.
std::vector<ShapePtr> solids(const Shape& shape);

// A copy of the shape that shares no sub-shape with it: its faces, edges
// and vertices in new sub-shapes, in the same order and with the same
// names, on the same curves and surfaces, without meshes (the copy the
// operations whose OCCT algorithms write into their inputs work on). For
// work on another thread whose results are meshed there while the shape's
// own sub-shapes may be read or meshed elsewhere (Section Analysis' clips
// off the UI thread, mitcad#438).
ShapePtr independent_copy(const Shape& shape);

// Copies of several shapes that share no sub-shape with them, made
// together: what the shapes share among themselves (a body used twice, a
// face of two bodies) their copies share alike, so that a file written from
// the copies has the structure of one written from the shapes. A mesh
// body's triangles are copied too (it has no surfaces to mesh again), the
// meshes of faces on surfaces are not. For an export on another thread
// while the shapes are read and meshed here (Export on Save, mitcad#7241).
std::vector<ShapePtr> independent_copies(const std::vector<ShapePtr>& shapes);

} // namespace mitcad::geometry
