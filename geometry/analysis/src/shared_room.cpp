// SPDX-License-Identifier: MIT
#include "shared_room.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <BOPAlgo_Builder.hxx>
#include <BOPDS_Curve.hxx>
#include <BOPDS_DS.hxx>
#include <BOPDS_Interf.hxx>
#include <BOPDS_PaveBlock.hxx>
#include <BOPTools_AlgoTools3D.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepExtrema_SupportType.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Extrema_ExtFlag.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Curve.hxx>
#include <IntCurvesFace_Intersector.hxx>
#include <NCollection_DynamicArray.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

namespace mitcad::analysis::detail {

namespace {

// Two faces whose normals are this close to parallel (the length of their
// sum or difference) meet tangentially: beside such a line there may be no
// room between them.
constexpr double kTangent = 1.0e-3;

// The points of a whole face lie in the middles of a grid of this many
// cells each way; odd, so that a face symmetric about its middle line (a
// ring's innermost circle) has points on it.
constexpr int kGrid = 3;

// A point whose way to its nearest place on the boundary is this close to
// square to the normal there (the cosine) lies on neither side of it.
constexpr double kBeside = 1.0e-2;

// A line that crosses a face this flat (the cosine of its angle with the
// normal) does not tell on which side it goes on.
constexpr double kGrazing = 0.05;

// The directions of the lines through a point, one after another until one
// tells: skew to the axes, along which most faces and edges run, and to each
// other.
constexpr std::array<std::array<double, 3>, 6> kLines{{{0.267, 0.535, 0.802},
                                                       {-0.802, 0.267, 0.535},
                                                       {0.535, -0.802, 0.267},
                                                       {-0.371, -0.557, 0.743},
                                                       {0.743, -0.371, -0.557},
                                                       {-0.557, 0.743, -0.371}}};

// The surface's unit normal at (u, v); none at a singular point.
bool unit_normal(const BRepAdaptor_Surface& surface, double u, double v, gp_Vec& normal) {
  gp_Pnt point;
  gp_Vec du;
  gp_Vec dv;
  surface.D1(u, v, point, du, dv);
  normal = du.Crossed(dv);
  const double size = normal.Magnitude();
  if (size <= 1.0e-12 * (1.0 + du.SquareMagnitude() + dv.SquareMagnitude())) {
    return false;
  }
  normal.Divide(size);
  return true;
}

// The surface's unit normal where the face passes `point`, which lies on
// `edge` at `at`: by the edge's curve in the face where it has one there
// (within `near_by` of the point), else by a projection, which searches the
// whole of a free-form surface for every point.
bool unit_normal_at(const TopoDS_Face& face, const TopoDS_Edge& edge, double at, const gp_Pnt& point, double near_by,
                    const occ::handle<IntTools_Context>& context, gp_Vec& normal) {
  const BRepAdaptor_Surface surface(face, false);
  double from = 0.0;
  double to = 0.0;
  const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, from, to);
  if (!curve.IsNull()) {
    const gp_Pnt2d uv = curve->Value(at);
    if (surface.Value(uv.X(), uv.Y()).Distance(point) <= near_by) {
      return unit_normal(surface, uv.X(), uv.Y(), normal);
    }
  }
  GeomAPI_ProjectPointOnSurf& projection = context->ProjPS(face);
  projection.Perform(point);
  if (!projection.IsDone() || projection.NbPoints() < 1) {
    return false;
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  return unit_normal(surface, u, v, normal);
}

class SharedRoom {
public:
  SharedRoom(const RoomBody& a, const RoomBody& b, BOPAlgo_Builder& boolean, double depth,
             const std::function<bool()>& stop)
      : m_a(a), m_b(b), m_boolean(boolean), m_depth(depth), m_stop(stop) {}

  bool found() {
    if (beside_a_section_edge()) {
      return true;
    }
    return under_a_face(m_a, m_b) || under_a_face(m_b, m_a);
  }

private:
  // Whether the point lies inside both bodies. `first` is asked first: the
  // body the point is likelier to lie outside of. The nearest places, slow
  // to find, are looked for only where the lines say it lies inside both.
  bool in_both(const gp_Pnt& point, const RoomBody& first, const RoomBody& second) {
    if (first.box.IsOut(point) || second.box.IsOut(point)) {
      return false;
    }
    const std::optional<std::size_t> in_first = first.inside.solid_at(point, m_depth);
    if (!in_first) {
      return false;
    }
    const std::optional<std::size_t> in_second = second.inside.solid_at(point, m_depth);
    return in_second && first.inside.well_inside(*in_first, point, m_depth) &&
           second.inside.well_inside(*in_second, point, m_depth);
  }

  // Faces that cross leave room on the inner side of both, in the wedge
  // between them. The boolean's own faces may be turned over against the
  // solids', so each of the four wedges is asked.
  bool beside_a_section_edge() {
    BOPDS_DS* const store = m_boolean.PDS();
    if (store == nullptr) {
      return false;
    }
    const NCollection_DynamicArray<BOPDS_InterfFF>& pairs = store->InterfFF();
    for (int i = 0; i < pairs.Length(); ++i) {
      if (m_stop()) {
        return false;
      }
      int first = -1;
      int second = -1;
      pairs(i).Indices(first, second);
      const NCollection_DynamicArray<BOPDS_Curve>& curves = pairs(i).Curves();
      for (int j = 0; j < curves.Length(); ++j) {
        for (const occ::handle<BOPDS_PaveBlock>& block : curves(j).PaveBlocks()) {
          int edge = -1;
          if (!block->HasEdge(edge)) {
            continue;
          }
          if (beside(TopoDS::Edge(store->Shape(edge)), TopoDS::Face(store->Shape(first)),
                     TopoDS::Face(store->Shape(second)))) {
            return true;
          }
        }
      }
    }
    return false;
  }

  bool beside(const TopoDS_Edge& edge, const TopoDS_Face& one, const TopoDS_Face& other) {
    double from = 0.0;
    double to = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, from, to);
    if (curve.IsNull()) {
      return false;
    }
    // Off the middle, where a seam or a symmetric body's edge may lie.
    constexpr std::array<double, 2> kAt{0.29, 0.62};
    for (const double at : kAt) {
      const double t = from + (to - from) * at;
      const gp_Pnt point = curve->Value(t);
      gp_Vec n1;
      gp_Vec n2;
      if (!unit_normal_at(one, edge, t, point, m_depth, m_context, n1) ||
          !unit_normal_at(other, edge, t, point, m_depth, m_context, n2)) {
        continue;
      }
      for (const gp_Vec& between : {n1 + n2, n1 - n2}) {
        // At a step s along `between` each face lies s * size / 2 away.
        const double size = between.Magnitude();
        if (size < kTangent) {
          continue;
        }
        const gp_Vec step = between * (4.0 * m_depth / (size * size));
        if (in_both(point.Translated(step), m_a, m_b) || in_both(point.Translated(-step), m_a, m_b)) {
          return true;
        }
      }
    }
    return false;
  }

  bool under_a_face(const RoomBody& body, const RoomBody& other) {
    const std::vector<Bnd_Box>& boxes = body.inside.face_boxes();
    const std::vector<Bnd_Box>& other_boxes = other.inside.face_boxes();
    std::size_t index = 0;
    for (TopExp_Explorer faces(body.solids, TopAbs_FACE); faces.More(); faces.Next()) {
      if (m_stop()) {
        return false;
      }
      const TopoDS_Face& face = TopoDS::Face(faces.Current());
      const Bnd_Box& box = boxes[index++];
      if (box.IsOut(other.box)) {
        continue;
      }
      const BRepAdaptor_Surface surface(face, false);
      const bool turned = face.Orientation() == TopAbs_REVERSED;
      const NCollection_List<TopoDS_Shape>* const pieces = m_boolean.Images().Seek(face);
      if (pieces == nullptr) {
        if (under_inner_point(face, surface, turned, body, other, body.inside.context())) {
          return true;
        }
        // Where no face of the other body comes near, the whole face lies
        // on one side of it, as the inner point does.
        const bool meets = std::any_of(other_boxes.begin(), other_boxes.end(),
                                       [&box](const Bnd_Box& other_box) { return !box.IsOut(other_box); });
        if (meets &&
            (under_grid(face, surface, turned, body, other) || under_seams(face, surface, turned, body, other))) {
          return true;
        }
        continue;
      }
      for (const TopoDS_Shape& piece : *pieces) {
        if (under_inner_point(TopoDS::Face(piece), surface, turned, body, other, m_context)) {
          return true;
        }
      }
    }
    return false;
  }

  // `surface` and `turned` are the body's face's, of which `piece` is a part.
  bool under_inner_point(const TopoDS_Face& piece, const BRepAdaptor_Surface& surface, bool turned,
                         const RoomBody& body, const RoomBody& other, const occ::handle<IntTools_Context>& context) {
    gp_Pnt point;
    gp_Pnt2d at;
    return BOPTools_AlgoTools3D::PointInFace(piece, point, at, context) == 0 &&
           under(surface, turned, at.X(), at.Y(), body, other);
  }

  bool under_grid(const TopoDS_Face& face, const BRepAdaptor_Surface& surface, bool turned, const RoomBody& body,
                  const RoomBody& other) {
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    const occ::handle<IntTools_Context>& context = body.inside.context();
    context->UVBounds(face, u0, u1, v0, v1);
    for (int i = 0; i < kGrid; ++i) {
      for (int j = 0; j < kGrid; ++j) {
        const double u = u0 + (u1 - u0) * (i + 0.5) / kGrid;
        const double v = v0 + (v1 - v0) * (j + 0.5) / kGrid;
        if (!other.box.IsOut(surface.Value(u, v)) && context->IsPointInFace(face, gp_Pnt2d(u, v)) &&
            under(surface, turned, u, v, body, other)) {
          return true;
        }
      }
    }
    return false;
  }

  // Along the seams, which lie between the grid's points: a ring's
  // innermost circle may be one.
  bool under_seams(const TopoDS_Face& face, const BRepAdaptor_Surface& surface, bool turned, const RoomBody& body,
                   const RoomBody& other) {
    for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
      if (BRep_Tool::Degenerated(edge) || !BRep_Tool::IsClosed(edge, face)) {
        continue;
      }
      double from = 0.0;
      double to = 0.0;
      const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, from, to);
      if (curve.IsNull()) {
        continue;
      }
      for (int i = 0; i < kGrid; ++i) {
        const gp_Pnt2d at = curve->Value(from + (to - from) * (i + 0.5) / kGrid);
        if (!other.box.IsOut(surface.Value(at.X(), at.Y())) &&
            under(surface, turned, at.X(), at.Y(), body, other)) {
          return true;
        }
      }
    }
    return false;
  }

  // Whether the point under the body's face at (u, v) lies inside both: the
  // other body is asked first, as the point is under the body's own face.
  bool under(const BRepAdaptor_Surface& surface, bool turned, double u, double v, const RoomBody& body,
             const RoomBody& other) {
    gp_Vec outward;
    if (!unit_normal(surface, u, v, outward)) {
      return false;
    }
    if (turned) {
      outward.Reverse();
    }
    return in_both(surface.Value(u, v).Translated(outward * (-2.0 * m_depth)), other, body);
  }

  const RoomBody& m_a;
  const RoomBody& m_b;
  BOPAlgo_Builder& m_boolean;
  double m_depth;
  const std::function<bool()>& m_stop;
  // For the pair's own pieces; a body's faces have theirs (PointsInside).
  occ::handle<IntTools_Context> m_context = new IntTools_Context;
};

} // namespace

class PointsInside::Solid {
public:
  explicit Solid(const TopoDS_Shape& solid) : m_solid(solid) {
    TopExp::MapShapesAndAncestors(solid, TopAbs_EDGE, TopAbs_FACE, m_faces_of);
    // The faces alone: a point inside a solid is at no distance from it.
    TopoDS_Compound boundary;
    BRep_Builder builder;
    builder.MakeCompound(boundary);
    for (TopExp_Explorer faces(solid, TopAbs_FACE); faces.More(); faces.Next()) {
      builder.Add(boundary, faces.Current());
      FaceLines face;
      face.face = TopoDS::Face(faces.Current());
      // (Over its surface, not a mesh of it: a line that misses the box
      // misses the face.)
      BRepBndLib::Add(face.face, face.box, false);
      m_box.Add(face.box);
      m_faces.push_back(std::move(face));
    }
    if (!m_box.IsVoid() && !m_box.IsOpen()) {
      m_through = 2.0 * std::sqrt(m_box.SquareExtent()) + 1.0;
    }
    m_nearest.SetFlag(Extrema_ExtFlag_MIN);
    m_nearest.LoadS2(boundary);
  }

  // The classifier only where none of the lines tells: it sets up a search
  // over the whole of each free-form surface it asks, for every point (up
  // to a thousand places along a worm's thread, tens of milliseconds).
  bool by_line(const gp_Pnt& point, double depth) {
    if (m_box.IsVoid() || m_box.IsOut(point)) {
      return false;
    }
    for (const std::array<double, 3>& d : kLines) {
      const Told told = along(gp_Lin(point, gp_Dir(d[0], d[1], d[2])), depth);
      if (told != Told::Nothing) {
        return told == Told::Inside;
      }
    }
    ++m_classified;
    if (!m_classifier) {
      m_classifier = std::make_unique<BRepClass3d_SolidClassifier>(m_solid);
    }
    m_classifier->Perform(point, depth);
    return m_classifier->State() == TopAbs_IN;
  }

  int classified() const { return m_classified; }
  int measured() const { return m_measured; }

  bool by_nearest(const gp_Pnt& point, double depth) {
    ++m_measured;
    m_nearest.LoadS1(BRepBuilderAPI_MakeVertex(point).Vertex());
    if (!m_nearest.Perform() || !m_nearest.IsDone()) {
      return false;
    }
    const double distance = m_nearest.Value();
    if (!(distance > depth)) {
      return false;
    }
    bool inner = false;
    for (int i = 1; i <= m_nearest.NbSolution(); ++i) {
      const gp_Pnt& foot = m_nearest.PointOnShape2(i);
      if (foot.Distance(point) > distance + Precision::Confusion()) {
        continue;
      }
      const gp_Vec way = gp_Vec(foot, point) / distance;
      const TopoDS_Shape support = m_nearest.SupportOnShape2(i);
      Side side = Side::Unknown;
      if (m_nearest.SupportTypeShape2(i) == BRepExtrema_IsInFace) {
        double u = 0.0;
        double v = 0.0;
        m_nearest.ParOnFaceS2(i, u, v);
        side = side_of(TopoDS::Face(support), u, v, way);
      } else if (m_nearest.SupportTypeShape2(i) == BRepExtrema_IsOnEdge) {
        double at = 0.0;
        m_nearest.ParOnEdgeS2(i, at);
        side = side_of_edge(TopoDS::Edge(support), at, way);
      }
      if (side == Side::Outer) {
        return false;
      }
      inner = inner || side == Side::Inner;
    }
    return inner;
  }

private:
  // What a line through a point tells of it; Near: the boundary lies within
  // the depth asked of it.
  enum class Told { Nothing, Inside, Outside, Near };

  // A face with what finds its crossings with lines, made when a line first
  // comes to its box and kept.
  struct FaceLines {
    TopoDS_Face face;
    Bnd_Box box;
    occ::handle<IntCurvesFace_Intersector> crossings;
  };

  // By the whole line through the body, both ways from the point: its
  // crossings must enter and leave the body in turn, the first entering and
  // the last leaving, so that a crossing missed or found twice shows and the
  // line tells nothing. Nor does it where it grazes a face or meets an edge.
  // (Asked from the point on, a free-form face just beyond it may be missed:
  // its crossings are looked for on a mesh of it first.)
  Told along(const gp_Lin& line, double depth) {
    if (!(m_through > 0.0)) {
      return Told::Nothing;
    }
    m_crossings.clear();
    bool clear = true;
    for (FaceLines& of : m_faces) {
      if (of.box.IsOut(line)) {
        continue;
      }
      if (of.crossings.IsNull()) {
        of.crossings = new IntCurvesFace_Intersector(of.face, Precision::Confusion());
      }
      of.crossings->Perform(line, -m_through, m_through);
      if (!of.crossings->IsDone()) {
        return Told::Nothing;
      }
      for (int i = 1; i <= of.crossings->NbPnt(); ++i) {
        const double at = of.crossings->WParameter(i);
        if (std::abs(at) <= depth) {
          return Told::Near;
        }
        gp_Vec outward;
        if (of.crossings->State(i) != TopAbs_IN ||
            !unit_normal(BRepAdaptor_Surface(of.face, false), of.crossings->UParameter(i),
                         of.crossings->VParameter(i), outward)) {
          clear = false;
          continue;
        }
        const double out = outward.Dot(gp_Vec(line.Direction()));
        if (std::abs(out) < kGrazing) {
          clear = false;
          continue;
        }
        m_crossings.push_back({at, (out > 0.0) != (of.face.Orientation() == TopAbs_REVERSED)});
      }
    }
    if (!clear) {
      return Told::Nothing;
    }
    std::sort(m_crossings.begin(), m_crossings.end(),
              [](const Crossing& a, const Crossing& b) { return a.at < b.at; });
    bool in = false;
    bool inside = false;
    for (const Crossing& crossing : m_crossings) {
      if (crossing.leaves != in) {
        return Told::Nothing;
      }
      in = !in;
      if (crossing.at < 0.0) {
        inside = in;
      }
    }
    if (in) {
      return Told::Nothing;
    }
    return inside ? Told::Inside : Told::Outside;
  }

  enum class Side { Unknown, Inner, Outer };

  // The side of the face at (u, v) the unit vector `way` leads to.
  static Side side_of(const TopoDS_Face& face, double u, double v, const gp_Vec& way) {
    gp_Vec outward;
    if (!unit_normal(BRepAdaptor_Surface(face, false), u, v, outward)) {
      return Side::Unknown;
    }
    const double out = face.Orientation() == TopAbs_REVERSED ? -way.Dot(outward) : way.Dot(outward);
    return out > kBeside ? Side::Outer : out < -kBeside ? Side::Inner : Side::Unknown;
  }

  // The same at an edge (a seam, or an edge between faces): the inner side
  // of one of its faces and the outer side of none. Beside an outer edge an
  // outside point is on the outer side of a face at least.
  Side side_of_edge(const TopoDS_Edge& edge, double at, const gp_Vec& way) const {
    const NCollection_List<TopoDS_Shape>* const faces = m_faces_of.Seek(edge);
    if (faces == nullptr) {
      return Side::Unknown;
    }
    Side side = Side::Unknown;
    for (const TopoDS_Shape& shape : *faces) {
      const TopoDS_Face& face = TopoDS::Face(shape);
      double from = 0.0;
      double to = 0.0;
      const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, from, to);
      if (curve.IsNull()) {
        return Side::Unknown;
      }
      const gp_Pnt2d uv = curve->Value(at);
      const Side here = side_of(face, uv.X(), uv.Y(), way);
      if (here == Side::Outer) {
        return Side::Outer;
      }
      if (here == Side::Inner) {
        side = Side::Inner;
      }
    }
    return side;
  }

  // Where the line crosses the boundary, and whether it leaves the body.
  struct Crossing {
    double at;
    bool leaves;
  };

  TopoDS_Shape m_solid;
  std::vector<FaceLines> m_faces;
  Bnd_Box m_box;
  double m_through = 0.0; // past the body from any point in its box; 0: unbounded
  std::vector<Crossing> m_crossings;
  std::unique_ptr<BRepClass3d_SolidClassifier> m_classifier;
  int m_classified = 0;
  int m_measured = 0;
  BRepExtrema_DistShapeShape m_nearest;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> m_faces_of;
};

PointsInside::PointsInside(const TopoDS_Shape& solids) : m_shape(solids), m_context(new IntTools_Context) {}
PointsInside::PointsInside(PointsInside&& other) noexcept = default;
PointsInside::~PointsInside() = default;

void PointsInside::make() {
  if (m_made) {
    return;
  }
  m_made = true;
  for (TopExp_Explorer solids(m_shape, TopAbs_SOLID); solids.More(); solids.Next()) {
    m_solids.push_back(std::make_unique<Solid>(solids.Current()));
  }
}

std::optional<std::size_t> PointsInside::solid_at(const gp_Pnt& point, double depth) {
  make();
  for (std::size_t i = 0; i < m_solids.size(); ++i) {
    if (m_solids[i]->by_line(point, depth)) {
      return i;
    }
  }
  return std::nullopt;
}

bool PointsInside::well_inside(std::size_t solid, const gp_Pnt& point, double depth) {
  make();
  return m_solids.at(solid)->by_nearest(point, depth);
}

bool PointsInside::holds(const gp_Pnt& point, double depth) {
  const std::optional<std::size_t> solid = solid_at(point, depth);
  return solid && well_inside(*solid, point, depth);
}

const std::vector<Bnd_Box>& PointsInside::face_boxes() {
  if (!m_boxed) {
    m_boxed = true;
    for (TopExp_Explorer faces(m_shape, TopAbs_FACE); faces.More(); faces.Next()) {
      Bnd_Box box;
      BRepBndLib::Add(faces.Current(), box);
      m_boxes.push_back(box);
    }
  }
  return m_boxes;
}

int PointsInside::classified() const {
  int count = 0;
  for (const std::unique_ptr<Solid>& solid : m_solids) {
    count += solid->classified();
  }
  return count;
}

int PointsInside::measured() const {
  int count = 0;
  for (const std::unique_ptr<Solid>& solid : m_solids) {
    count += solid->measured();
  }
  return count;
}

bool share_room(const RoomBody& a, const RoomBody& b, BOPAlgo_Builder& boolean, double depth,
                const std::function<bool()>& stop) {
  return SharedRoom(a, b, boolean, depth, stop).found();
}

} // namespace mitcad::analysis::detail
