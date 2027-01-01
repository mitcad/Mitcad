// SPDX-License-Identifier: MIT
#include "crease_ends.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <set>

#include <BOPAlgo_ArgumentAnalyzer.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_IntCS.hxx>
#include <GeomAPI_IntSS.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomConvert.hxx>
#include <GeomFill.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Message_ProgressRange.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeFix_Edge.hxx>
#include <ShapeFix_Shell.hxx>
#include <ShapeFix_Wire.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

using Users = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;
using Shapes = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

// Faces whose normals are this far apart (radians) meet at a sharp crease:
// what the kernel's offset takes for one (ChFi3d::IsTangentFaces).
constexpr double kSharp = 0.1;
// Faces folded back onto each other but for this angle have no corner.
constexpr double kFolded = 0.01;
// The cosine up to which a free edge crosses a crease at a right angle.
constexpr double kSquare = 1.0e-5;
// How far the kernel's edges may lie from where the exact ones are (mm).
constexpr double kSamePlace = 1.0e-5;

bool is_plane(const TopoDS_Face& face) { return BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Plane; }

// The face's normal, its orientation applied, at an edge's parameter.
std::optional<gp_Dir> normal_at(const TopoDS_Face& face, const TopoDS_Edge& edge, double t) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (curve.IsNull() || surface.IsNull()) {
    return std::nullopt;
  }
  const gp_Pnt2d uv = curve->Value(t);
  gp_Pnt p;
  gp_Vec du;
  gp_Vec dv;
  surface->D1(uv.X(), uv.Y(), p, du, dv);
  gp_Vec normal = du.Crossed(dv);
  if (normal.Magnitude() <= 1.0e-12) {
    return std::nullopt;
  }
  return gp_Dir(face.Orientation() == TopAbs_REVERSED ? normal.Reversed() : normal);
}

// The edge's unit direction at its vertex, along its curve.
std::optional<gp_Dir> direction_at(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  gp_Pnt p;
  gp_Vec along;
  BRepAdaptor_Curve(edge).D1(BRep_Tool::Parameter(vertex, edge), p, along);
  if (along.Magnitude() <= 1.0e-12) {
    return std::nullopt;
  }
  return gp_Dir(along);
}

// The edge as the face holds it.
TopoDS_Edge edge_in(const TopoDS_Face& face, const TopoDS_Edge& edge) {
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    if (it.Current().IsSame(edge)) {
      return TopoDS::Edge(it.Current());
    }
  }
  return {};
}

std::optional<CreaseCrossing> crossing_at(const TopoDS_Vertex& vertex, const std::vector<TopoDS_Edge>& free,
                                          const TopoDS_Edge& crease, const Users& faces_of) {
  CreaseCrossing crossing;
  crossing.vertex = vertex;
  crossing.at = BRep_Tool::Pnt(vertex);
  const NCollection_List<TopoDS_Shape>& sides = faces_of.FindFromKey(crease);
  const std::optional<gp_Dir> along = direction_at(crease, vertex);
  if (!along) {
    return std::nullopt;
  }
  crossing.along = *along;
  crossing.square = true;
  for (int i = 0; i < 2; ++i) {
    crossing.free[i] = free[static_cast<std::size_t>(i)];
    crossing.face[i] = TopoDS::Face(faces_of.FindFromKey(crossing.free[i]).First());
    if (!crossing.face[i].IsSame(sides.First()) && !crossing.face[i].IsSame(sides.Last())) {
      return std::nullopt;
    }
    const std::optional<gp_Dir> normal = normal_at(crossing.face[i], crease, BRep_Tool::Parameter(vertex, crease));
    const std::optional<gp_Dir> leaves = direction_at(crossing.free[i], vertex);
    if (!normal || !leaves) {
      return std::nullopt;
    }
    crossing.normal[i] = *normal;
    // The face lies to the left of its edges, seen against its normal.
    gp_Dir into = normal->Crossed(*along);
    if (edge_in(crossing.face[i], crease).Orientation() == TopAbs_REVERSED) {
      into.Reverse();
    }
    crossing.into[i] = into;
    crossing.square = crossing.square && std::abs(leaves->Dot(*along)) <= kSquare;
  }
  if (crossing.face[0].IsSame(crossing.face[1])) {
    return std::nullopt;
  }
  const double angle = crossing.normal[0].Angle(crossing.normal[1]);
  if (angle < kSharp || angle > 3.14159265358979323846 - kFolded) {
    return std::nullopt;
  }
  return crossing;
}

// A face of the solid other than `not_this` that holds the edge.
TopoDS_Face other_face(const Users& faces_of, const TopoDS_Edge& edge, const TopoDS_Face& not_this) {
  if (faces_of.Contains(edge)) {
    for (const TopoDS_Shape& face : faces_of.FindFromKey(edge)) {
      if (!face.IsSame(not_this)) {
        return TopoDS::Face(face);
      }
    }
  }
  return {};
}

bool ends_at(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(edge, first, last);
  return first.IsSame(vertex) || last.IsSame(vertex);
}

TopoDS_Vertex other_end(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(edge, first, last);
  return first.IsSame(vertex) ? last : first;
}

// 0 where the edge starts at the vertex, 1 where it ends there.
int end_at(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
  return TopExp::FirstVertex(TopoDS::Edge(edge.Oriented(TopAbs_FORWARD))).IsSame(vertex) ? 0 : 1;
}

TopoDS_Vertex vertex_at(const gp_Pnt& p) {
  TopoDS_Vertex vertex;
  BRep_Builder().MakeVertex(vertex, p, Precision::Confusion());
  return vertex;
}

TopoDS_Edge edge_between(const occ::handle<Geom_Curve>& curve, const TopoDS_Vertex& a, double ta,
                         const TopoDS_Vertex& b, double tb) {
  TopoDS_Edge edge;
  BRep_Builder builder;
  builder.MakeEdge(edge, curve, Precision::Confusion());
  const bool ahead = ta < tb;
  builder.Add(edge, (ahead ? a : b).Oriented(TopAbs_FORWARD));
  builder.Add(edge, (ahead ? b : a).Oriented(TopAbs_REVERSED));
  builder.Range(edge, std::min(ta, tb), std::max(ta, tb));
  return edge;
}

// Gives an edge its curve on a face that is no plane; false where it has none.
bool put_on(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  ShapeFix_Edge fix;
  double first = 0.0;
  double last = 0.0;
  if (BRep_Tool::CurveOnSurface(edge, face, first, last).IsNull()) {
    fix.FixAddPCurve(edge, face, false, Precision::Confusion());
    if (BRep_Tool::CurveOnSurface(edge, face, first, last).IsNull()) {
      return false;
    }
  }
  BRep_Builder().SameParameter(edge, false);
  fix.FixSameParameter(edge);
  return true;
}

// A face on the surface within one loop of edges.
TopoDS_Face bounded(const occ::handle<Geom_Surface>& surface, std::vector<TopoDS_Edge> edges) {
  if (surface.IsNull()) {
    return {};
  }
  BRep_Builder builder;
  TopoDS_Face face;
  builder.MakeFace(face, surface, Precision::Confusion());
  const bool plane = !occ::down_cast<Geom_Plane>(surface).IsNull();
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  TopoDS_Edge next = TopoDS::Edge(edges.front().Oriented(TopAbs_FORWARD));
  const TopoDS_Vertex start = TopExp::FirstVertex(next);
  TopoDS_Vertex at = TopExp::LastVertex(next);
  edges.erase(edges.begin());
  while (true) {
    if (!plane && !put_on(next, face)) {
      return {};
    }
    builder.Add(wire, next);
    const auto found = std::find_if(edges.begin(), edges.end(), [&](const TopoDS_Edge& e) { return ends_at(e, at); });
    if (found == edges.end()) {
      break;
    }
    next = TopoDS::Edge(found->Oriented(end_at(*found, at) == 0 ? TopAbs_FORWARD : TopAbs_REVERSED));
    at = other_end(*found, at);
    edges.erase(found);
  }
  if (!edges.empty() || !at.IsSame(start)) {
    return {};
  }
  wire.Closed(true);
  TopoDS_Face trial = TopoDS::Face(face.EmptyCopied());
  builder.Add(trial, wire);
  if (BRepTopAdaptor_FClass2d(trial, Precision::PConfusion()).PerformInfinitePoint() == TopAbs_IN) {
    builder.Add(face, wire.Reversed());
    return face;
  }
  return trial;
}

// The solid that the faces bound, each turned outward; null where they do
// not close or it is not sound, `why` then says what is wrong.
TopoDS_Solid solid_of(const std::vector<TopoDS_Face>& faces, std::string& why) {
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  for (const TopoDS_Face& face : faces) {
    builder.Add(shell, face);
  }
  ShapeFix_Shell oriented;
  oriented.FixFaceOrientation(shell);
  shell = oriented.Shell();
  if (shell.IsNull() || oriented.NbShells() > 1 || !BRep_Tool::IsClosed(shell)) {
    why = "the faces at the creases do not close";
    return {};
  }
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  if (!BRepLib::OrientClosedSolid(solid)) {
    why = "the faces at the creases bound no solid";
    return {};
  }
  BRepLib::UpdateTolerances(solid, false);
  if (const std::optional<CheckFinding> finding = check_finding(solid)) {
    why = "the solid with its ends across the creases is not sound" + finding->text;
    return {};
  }
  return solid;
}

// An edge from a vertex on a crease, in the plane halfway between the two
// faces, by its distance from the crease there (`away` from it).
class Departure {
public:
  Departure(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex, const gp_Dir& away)
      : m_start(BRep_Tool::Pnt(vertex)), m_away(away) {
    double first = 0.0;
    double last = 0.0;
    m_curve = BRep_Tool::Curve(edge, first, last);
    const bool ahead = end_at(edge, vertex) == 0;
    m_from = ahead ? first : last;
    m_to = ahead ? last : first;
  }

  const occ::handle<Geom_Curve>& curve() const { return m_curve; }
  double from() const { return m_from; }
  double to() const { return m_to; }
  double depth(double t) const { return gp_Vec(m_start, m_curve->Value(t)).Dot(gp_Vec(m_away)); }

  // Whether it leads away from the crease all along.
  bool leaves() const {
    double before = depth(m_from);
    for (int k = 1; k <= 64; ++k) {
      const double now = depth(m_from + (m_to - m_from) * k / 64.0);
      if (now <= before) {
        return false;
      }
      before = now;
    }
    return true;
  }

  // The parameter at a distance from the crease (where it leaves()).
  double at_depth(double wanted) const {
    double low = m_from;
    double high = m_to;
    for (int k = 0; k < 60; ++k) {
      const double middle = (low + high) / 2;
      (depth(middle) < wanted ? low : high) = middle;
    }
    return (low + high) / 2;
  }

private:
  occ::handle<Geom_Curve> m_curve;
  gp_Pnt m_start;
  gp_Dir m_away;
  double m_from = 0.0;
  double m_to = 0.0;
};

// The parameters on both edges where they cross on their way from the crease,
// the nearest first; none where one of them turns back to it.
std::vector<std::pair<double, double>> crossings_of(const Departure& a, const Departure& b, const gp_Dir& along) {
  std::vector<std::pair<double, double>> found;
  if (!a.leaves() || !b.leaves()) {
    return found;
  }
  const auto apart = [&](double depth) {
    return gp_Vec(b.curve()->Value(b.at_depth(depth)), a.curve()->Value(a.at_depth(depth))).Dot(gp_Vec(along));
  };
  constexpr int kSteps = 200;
  const double deepest = std::min(a.depth(a.to()), b.depth(b.to()));
  double shallow = deepest / kSteps;
  double before = apart(shallow);
  for (int k = 2; k < kSteps; ++k) {
    const double deep = deepest * k / kSteps;
    const double now = apart(deep);
    if (before * now < 0.0) {
      double low = shallow;
      double high = deep;
      for (int i = 0; i < 50; ++i) {
        const double middle = (low + high) / 2;
        (apart(middle) * before > 0.0 ? low : high) = middle;
      }
      found.emplace_back(a.at_depth((low + high) / 2), b.at_depth((low + high) / 2));
    }
    if (now != 0.0) {
      before = now;
      shallow = deep;
    }
  }
  return found;
}

// Whether two edges between the same vertices are the same line in space.
bool same_way(const TopoDS_Edge& a, const TopoDS_Edge& b) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> other = BRep_Tool::Curve(b, first, last);
  const BRepAdaptor_Curve curve(a);
  for (int k = 1; k < 8; ++k) {
    const gp_Pnt p = curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 8.0);
    const GeomAPI_ProjectPointOnCurve foot(p, other, first, last);
    if (foot.NbPoints() == 0 || foot.LowerDistance() > kSamePlace) {
      return false;
    }
  }
  return true;
}

// The work on one solid.
class Ends {
public:
  Ends(const TopoDS_Shape& sheet, const TopoDS_Shape& solid, double wall, WallSurfaces& surfaces)
      : m_solid(solid), m_wall(wall), m_surfaces(surfaces) {
    TopExp::MapShapes(sheet, TopAbs_FACE, m_sheet_faces);
    TopExp::MapShapes(sheet, TopAbs_EDGE, m_sheet_edges);
    TopExp::MapShapesAndUniqueAncestors(solid, TopAbs_EDGE, TopAbs_FACE, m_faces_of);
  }

  std::optional<CreaseEnds> make(const std::vector<CreaseCrossing>& crossings, std::string& why) {
    m_why = &why;
    std::vector<Corner> corners;
    for (const CreaseCrossing& crossing : crossings) {
      std::optional<Corner> corner = corner_of(crossing);
      if (!corner) {
        return std::nullopt;
      }
      corners.push_back(std::move(*corner));
    }
    choose_exact_walls(corners);
    for (Corner& corner : corners) {
      const CreaseCrossing& c = corner.crossing;
      // Walls on planes that cross the crease at right angles meet there as
      // they are, and inside a crease such walls are cut exactly.
      const bool planes = is_plane(corner.wall[0]) && is_plane(corner.wall[1]);
      if (corner.outside) {
        if (!(planes && c.square) && !cap(corner)) {
          return std::nullopt;
        }
      } else if (!planes && corner.mitred && !mitre(corner)) {
        return std::nullopt;
      }
    }
    if (m_walls.empty()) {
      CreaseEnds same;
      same.solid = m_solid;
      return same;
    }
    for (auto& [index, wall] : m_walls) {
      if (!rebuild_wall(index, wall)) {
        return std::nullopt;
      }
    }
    if (!rebuild_far_faces()) {
      return std::nullopt;
    }
    return assembled();
  }

private:
  struct Corner {
    CreaseCrossing crossing;
    bool outside = false;    // the wall goes to the crease's outside
    bool mitred = false;     // the walls end exactly in the plane halfway between the faces
    TopoDS_Face wall[2];     // the kernel's walls on the free edges
    TopoDS_Edge side[2];     // their ends here, from the vertex to
    TopoDS_Vertex reach[2];  // these vertices of the free edges' offsets
    TopoDS_Edge far_edge[2]; // the offsets
    TopoDS_Face beyond[2];      // and the faces' offsets
    TopoDS_Edge far_crease;  // the crease's offset
    TopoDS_Face gap;         // the kernel's face between the two ends, where they are apart
    std::vector<TopoDS_Edge> gap_edges; // its edge on the crease's offset
  };
  // A wall to make anew: its free edge, the kernel's face, the offset and the
  // edges at its two ends.
  struct Wall {
    TopoDS_Face kernels;
    TopoDS_Face face;
    TopoDS_Edge far_edge;
    std::vector<TopoDS_Edge> side[2]; // each from the free edge to the offset
  };
  // New ends of an edge of the kernel's solid.
  struct Trim {
    TopoDS_Vertex vertex[2];
    double at[2] = {0.0, 0.0};
    TopoDS_Edge made;
  };

  std::nullopt_t refuse(const std::string& what) {
    *m_why = what;
    return std::nullopt;
  }

  int number(const TopoDS_Edge& edge) const { return m_sheet_edges.FindIndex(edge); }

  std::optional<Corner> corner_of(const CreaseCrossing& c) {
    Corner corner;
    corner.crossing = c;
    corner.outside = m_wall * c.normal[0].Dot(c.into[1]) < 0.0;
    for (int i = 0; i < 2; ++i) {
      if (!m_faces_of.Contains(c.free[i])) {
        return refuse("a free edge is not in the kernel's solid");
      }
      for (const TopoDS_Shape& face : m_faces_of.FindFromKey(c.free[i])) {
        if (!m_sheet_faces.Contains(face)) {
          corner.wall[i] = TopoDS::Face(face);
        }
      }
      if (corner.wall[i].IsNull()) {
        return refuse("a free edge has no wall");
      }
      for (TopExp_Explorer it(corner.wall[i], TopAbs_EDGE); it.More(); it.Next()) {
        if (!it.Current().IsSame(c.free[i]) && ends_at(TopoDS::Edge(it.Current()), c.vertex)) {
          corner.side[i] = TopoDS::Edge(it.Current());
        }
      }
      if (corner.side[i].IsNull()) {
        return refuse("a wall has no end at the crease");
      }
      corner.reach[i] = other_end(corner.side[i], c.vertex);
      for (TopExp_Explorer it(corner.wall[i], TopAbs_EDGE); it.More(); it.Next()) {
        if (!it.Current().IsSame(corner.side[i]) && ends_at(TopoDS::Edge(it.Current()), corner.reach[i])) {
          corner.far_edge[i] = TopoDS::Edge(it.Current());
        }
      }
      if (corner.far_edge[i].IsNull()) {
        return refuse("a wall has no edge along the offset");
      }
      corner.beyond[i] = other_face(m_faces_of, corner.far_edge[i], corner.wall[i]);
      if (corner.beyond[i].IsNull()) {
        return refuse("a face has no offset beside its wall");
      }
    }
    if (corner.beyond[0].IsSame(corner.beyond[1])) {
      return refuse("the offsets of a crease's faces are one face");
    }
    for (TopExp_Explorer it(corner.beyond[0], TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if ((ends_at(edge, corner.reach[0]) || ends_at(edge, corner.reach[1])) &&
          other_face(m_faces_of, edge, corner.beyond[0]).IsSame(corner.beyond[1])) {
        corner.far_crease = edge;
      }
    }
    if (corner.far_crease.IsNull()) {
      return refuse("the offsets of a crease's faces do not meet at its end");
    }
    for (const TopoDS_Edge& edge :
         {c.free[0], c.free[1], corner.far_edge[0], corner.far_edge[1], corner.far_crease}) {
      double first = 0.0;
      double last = 0.0;
      if (BRep_Tool::Curve(edge, first, last).IsNull()) {
        return refuse("an edge at a crease has no curve in space");
      }
    }
    if (!corner.reach[0].IsSame(corner.reach[1])) {
      corner.gap = other_face(m_faces_of, corner.side[0], corner.wall[0]);
      if (corner.gap.IsNull() || !other_face(m_faces_of, corner.side[1], corner.wall[1]).IsSame(corner.gap)) {
        return refuse("the walls at a crease are not joined by one face");
      }
      for (TopExp_Explorer it(corner.gap, TopAbs_EDGE); it.More(); it.Next()) {
        if (!it.Current().IsSame(corner.side[0]) && !it.Current().IsSame(corner.side[1])) {
          corner.gap_edges.push_back(TopoDS::Edge(it.Current()));
        }
      }
    }
    return corner;
  }

  // Which corners inside a crease get exact ends. A wall that is a plane is
  // exact as it is; another is exact where its face is a plane, unless its
  // end at another corner stays the kernel's straight one, which does not lie
  // on the exact wall.
  void choose_exact_walls(std::vector<Corner>& corners) {
    for (Corner& corner : corners) {
      corner.mitred = !corner.outside && is_plane(corner.crossing.face[0]) && is_plane(corner.crossing.face[1]);
    }
    for (bool changed = true; changed;) {
      changed = false;
      for (Corner& corner : corners) {
        if (corner.outside) {
          continue;
        }
        const CreaseCrossing& c = corner.crossing;
        if (!corner.mitred) {
          for (int i = 0; i < 2; ++i) {
            if (!is_plane(corner.wall[i])) {
              changed = m_straight.insert(number(c.free[i])).second || changed;
            }
          }
        } else if (m_straight.count(number(c.free[0])) != 0 || m_straight.count(number(c.free[1])) != 0) {
          corner.mitred = false;
          changed = true;
        }
      }
    }
  }

  Wall& wall_on(const Corner& corner, int i) {
    Wall& wall = m_walls[number(corner.crossing.free[i])];
    wall.kernels = corner.wall[i];
    wall.face = corner.crossing.face[i];
    wall.far_edge = corner.far_edge[i];
    return wall;
  }

  void set_side(const Corner& corner, int i, const std::vector<TopoDS_Edge>& side) {
    wall_on(corner, i).side[end_at(corner.crossing.free[i], corner.crossing.vertex)] = side;
  }

  void trim(const TopoDS_Edge& edge, int end, const TopoDS_Vertex& vertex, double at) {
    if (!m_trims.Contains(edge)) {
      m_trims.Add(edge, Trim());
    }
    Trim& trim = m_trims.ChangeFromKey(edge);
    trim.vertex[end] = vertex;
    trim.at[end] = at;
  }

  // The corner on the outside of a crease: the walls end on the normals, and
  // a flat face square to the crease closes the corner.
  bool cap(Corner& corner) {
    const CreaseCrossing& c = corner.crossing;
    const gp_Pln across(c.at, c.along);
    const occ::handle<Geom_Plane> plane = new Geom_Plane(across);
    // Where the crease's offset runs through that plane.
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> crease = BRep_Tool::Curve(corner.far_crease, first, last);
    const int end = end_at(corner.far_crease, corner.reach[0]) == 0 || end_at(corner.far_crease, corner.reach[1]) == 0
                        ? 0
                        : 1;
    GeomAPI_IntCS cut(crease, plane);
    double nearest = std::numeric_limits<double>::max();
    double at = 0.0;
    gp_Pnt tip;
    for (int k = 1; cut.IsDone() && k <= cut.NbPoints(); ++k) {
      double u = 0.0;
      double v = 0.0;
      double t = 0.0;
      cut.Parameters(k, u, v, t);
      if (cut.Point(k).Distance(c.at) < nearest) {
        nearest = cut.Point(k).Distance(c.at);
        tip = cut.Point(k);
        at = t;
      }
    }
    if (nearest > 1.0e3 * std::abs(m_wall)) {
      refuse("the crease's offset does not reach the plane across its end");
      return false;
    }
    const TopoDS_Vertex corner_vertex = vertex_at(tip);
    trim(corner.far_crease, end, corner_vertex, at);
    std::vector<TopoDS_Edge> bounds;
    for (int i = 0; i < 2; ++i) {
      const gp_Pnt over = c.at.Translated(gp_Vec(c.normal[i]) * m_wall);
      const TopoDS_Edge& far_edge = corner.far_edge[i];
      const double t = BRep_Tool::Parameter(c.vertex, c.free[i]);
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(far_edge, first, last);
      if (t < curve->FirstParameter() - Precision::PConfusion() || t > curve->LastParameter() + Precision::PConfusion() ||
          curve->Value(t).Distance(over) > kSamePlace) {
        refuse("a free edge's offset does not run over the edge's end");
        return false;
      }
      const TopoDS_Vertex vertex = vertex_at(over);
      trim(far_edge, end_at(far_edge, corner.reach[i]), vertex, t);
      const TopoDS_Edge side = BRepBuilderAPI_MakeEdge(c.vertex, vertex);
      set_side(corner, i, {side});
      const TopoDS_Edge top = across_far_face(corner.beyond[i], plane, vertex, corner_vertex);
      if (top.IsNull()) {
        refuse("a face's offset does not reach the corner");
        return false;
      }
      m_added_to.push_back({far_edge, corner.beyond[i], top, vertex});
      bounds.push_back(side);
      bounds.push_back(top);
    }
    for (const TopoDS_Edge& edge : corner.gap_edges) {
      m_dropped.Add(edge);
    }
    if (!corner.gap.IsNull()) {
      m_removed.Add(corner.gap);
    }
    return add_end(plane, bounds);
  }

  bool add_end(const occ::handle<Geom_Plane>& plane, const std::vector<TopoDS_Edge>& bounds) {
    const TopoDS_Face face = bounded(plane, bounds);
    if (face.IsNull()) {
      refuse("the end across a crease is not closed");
      return false;
    }
    m_ends.push_back(face);
    return true;
  }

  // The edge from `a` to `b` where the plane cuts the face's surface.
  TopoDS_Edge across_far_face(const TopoDS_Face& face, const occ::handle<Geom_Plane>& plane, const TopoDS_Vertex& a,
                              const TopoDS_Vertex& b) const {
    if (is_plane(face)) {
      return BRepBuilderAPI_MakeEdge(a, b);
    }
    const gp_Pnt pa = BRep_Tool::Pnt(a);
    const gp_Pnt pb = BRep_Tool::Pnt(b);
    const GeomAPI_IntSS cut(BRep_Tool::Surface(face), plane, Precision::Confusion());
    for (int k = 1; cut.IsDone() && k <= cut.NbLines(); ++k) {
      const occ::handle<Geom_Curve>& line = cut.Line(k);
      const GeomAPI_ProjectPointOnCurve at_a(pa, line);
      const GeomAPI_ProjectPointOnCurve at_b(pb, line);
      if (at_a.NbPoints() == 0 || at_b.NbPoints() == 0 || at_a.LowerDistance() > kSamePlace ||
          at_b.LowerDistance() > kSamePlace) {
        continue;
      }
      double ta = at_a.LowerDistanceParameter();
      double tb = at_b.LowerDistanceParameter();
      // The short way round a closed curve.
      if (line->IsPeriodic() && std::abs(ta - tb) > line->Period() / 2) {
        (ta < tb ? ta : tb) += line->Period();
      }
      return edge_between(line, a, ta, b, tb);
    }
    return {};
  }

  // The corner on the inside of a crease of two planes: each wall ends where
  // it runs through the plane halfway between them.
  bool mitre(Corner& corner) {
    const CreaseCrossing& c = corner.crossing;
    const gp_Vec halfway(gp_Vec(c.normal[0]) - gp_Vec(c.normal[1]));
    TopoDS_Edge ends[2];
    for (int i = 0; i < 2; ++i) {
      if (is_plane(corner.wall[i])) {
        ends[i] = corner.side[i];
        continue;
      }
      // Each point of the free edge moved along the normal up to that plane:
      // an affine map, which a spline's poles take exactly.
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(c.free[i], first, last);
      const double from = BRep_Tool::Parameter(c.vertex, c.free[i]);
      const double to = BRep_Tool::Parameter(corner.reach[i], corner.far_edge[i]);
      if (std::abs(to - from) <= Precision::PConfusion() || std::min(from, to) < first - Precision::PConfusion() ||
          std::max(from, to) > last + Precision::PConfusion()) {
        refuse("a free edge's offset is not cut within the edge at the inside of a crease");
        return false;
      }
      const occ::handle<Geom_BSplineCurve> end = GeomConvert::CurveToBSplineCurve(
          new Geom_TrimmedCurve(curve, std::min(from, to), std::max(from, to)), Convert_QuasiAngular);
      const gp_Vec normal(c.normal[i]);
      for (int k = 1; k <= end->NbPoles(); ++k) {
        const gp_Pnt pole = end->Pole(k);
        end->SetPole(k, pole.Translated(normal * (-gp_Vec(c.at, pole).Dot(halfway) / normal.Dot(halfway))));
      }
      // From the crease's vertex itself, not from within its tolerance: the two
      // ends can leave it so close together that they would cross beside it.
      end->SetPole(from < to ? 1 : end->NbPoles(), c.at);
      if (end->Value(to).Distance(BRep_Tool::Pnt(corner.reach[i])) > kSamePlace) {
        refuse("a wall does not end at its offset's end on the inside of a crease");
        return false;
      }
      ends[i] = edge_between(end, c.vertex, from, corner.reach[i], to);
    }
    std::vector<TopoDS_Edge> chains[2] = {{ends[0]}, {ends[1]}};
    if (corner.reach[0].IsSame(corner.reach[1]) && same_way(ends[0], ends[1])) {
      chains[1] = chains[0];
    } else {
      split_where_they_cross(corner, gp_Dir(halfway), ends, chains);
      if (!corner.gap.IsNull()) {
        m_removed.Add(corner.gap);
      }
      // One face from the crease to the first crossing, and from each to the
      // next: a single loop over a crossing would cut itself.
      const occ::handle<Geom_Plane> plane = new Geom_Plane(c.at, gp_Dir(halfway));
      for (std::size_t k = 0; k < chains[0].size(); ++k) {
        std::vector<TopoDS_Edge> bounds = {chains[0][k], chains[1][k]};
        if (k + 1 == chains[0].size()) {
          bounds.insert(bounds.end(), corner.gap_edges.begin(), corner.gap_edges.end());
        }
        if (!add_end(plane, bounds)) {
          return false;
        }
      }
    }
    set_side(corner, 0, chains[0]);
    set_side(corner, 1, chains[1]);
    return true;
  }

  // Cuts the two walls' ends on the inside of a crease where they cross each
  // other on the way from the crease to the offsets.
  static void split_where_they_cross(const Corner& corner, const gp_Dir& halfway, const TopoDS_Edge (&ends)[2],
                                     std::vector<TopoDS_Edge> (&chains)[2]) {
    const CreaseCrossing& c = corner.crossing;
    gp_Dir away = c.along.Crossed(halfway);
    if (gp_Vec(c.at, BRep_Tool::Pnt(corner.reach[0])).Dot(gp_Vec(away)) < 0.0) {
      away.Reverse();
    }
    const Departure departures[2] = {Departure(ends[0], c.vertex, away), Departure(ends[1], c.vertex, away)};
    const std::vector<std::pair<double, double>> crossings = crossings_of(departures[0], departures[1], c.along);
    if (crossings.empty()) {
      return;
    }
    chains[0].clear();
    chains[1].clear();
    TopoDS_Vertex from = c.vertex;
    double at[2] = {departures[0].from(), departures[1].from()};
    for (const auto& [on_first, on_second] : crossings) {
      const TopoDS_Vertex vertex = vertex_at(departures[0].curve()->Value(on_first));
      chains[0].push_back(edge_between(departures[0].curve(), from, at[0], vertex, on_first));
      chains[1].push_back(edge_between(departures[1].curve(), from, at[1], vertex, on_second));
      from = vertex;
      at[0] = on_first;
      at[1] = on_second;
    }
    for (int i = 0; i < 2; ++i) {
      chains[i].push_back(edge_between(departures[i].curve(), from, at[i], corner.reach[i], departures[i].to()));
    }
  }

  // The edge with its new ends, or as it is.
  TopoDS_Edge trimmed(const TopoDS_Edge& edge) {
    if (!m_trims.Contains(edge)) {
      return edge;
    }
    Trim& trim = m_trims.ChangeFromKey(edge);
    if (trim.made.IsNull()) {
      const TopoDS_Edge forward = TopoDS::Edge(edge.Oriented(TopAbs_FORWARD));
      double range[2] = {0.0, 0.0};
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(forward, range[0], range[1]);
      TopoDS_Vertex ends[2];
      TopExp::Vertices(forward, ends[0], ends[1]);
      for (int k = 0; k < 2; ++k) {
        if (!trim.vertex[k].IsNull()) {
          ends[k] = trim.vertex[k];
          range[k] = trim.at[k];
        }
      }
      if (range[1] - range[0] <= Precision::PConfusion()) {
        refuse("nothing is left of an edge between two creases");
        return {};
      }
      trim.made = edge_between(curve, ends[0], range[0], ends[1], range[1]);
    }
    return trim.made;
  }

  bool rebuild_wall(int index, Wall& wall) {
    const TopoDS_Edge free = TopoDS::Edge(m_sheet_edges.FindKey(index).Oriented(TopAbs_FORWARD));
    TopoDS_Vertex ends[2];
    TopExp::Vertices(free, ends[0], ends[1]);
    const TopoDS_Edge far_edge = trimmed(wall.far_edge);
    if (far_edge.IsNull()) {
      return false;
    }
    bool on_normals = true;
    for (int k = 0; k < 2; ++k) {
      if (!wall.side[k].empty()) {
        continue;
      }
      TopoDS_Edge kept;
      for (TopExp_Explorer it(wall.kernels, TopAbs_EDGE); it.More(); it.Next()) {
        if (!it.Current().IsSame(free) && ends_at(TopoDS::Edge(it.Current()), ends[k])) {
          kept = TopoDS::Edge(it.Current());
        }
      }
      if (kept.IsNull()) {
        refuse("a wall has no end away from the crease");
        return false;
      }
      wall.side[k] = {kept};
      const TopoDS_Vertex reach = other_end(kept, ends[k]);
      on_normals = on_normals && std::abs(BRep_Tool::Parameter(reach, wall.far_edge) -
                                          BRep_Tool::Parameter(ends[k], free)) <= 1.0e-7;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(free, first, last);
    occ::handle<Geom_Surface> surface;
    if (is_plane(wall.kernels)) {
      surface = new Geom_Plane(BRepAdaptor_Surface(wall.kernels).Plane());
    } else if (is_plane(wall.face) && on_normals) {
      occ::handle<Geom_Surface>& shared = m_surfaces[index];
      if (shared.IsNull()) {
        const std::optional<gp_Dir> normal = normal_at(wall.face, free, first);
        if (!normal) {
          refuse("a face has no normal at its free edge");
          return false;
        }
        shared = new Geom_SurfaceOfLinearExtrusion(curve, *normal);
      }
      surface = shared;
    } else {
      double far_first = 0.0;
      double far_last = 0.0;
      const occ::handle<Geom_Curve> far_curve = BRep_Tool::Curve(far_edge, far_first, far_last);
      surface = GeomFill::Surface(new Geom_TrimmedCurve(curve, first, last),
                                  new Geom_TrimmedCurve(far_curve, far_first, far_last));
    }
    std::vector<TopoDS_Edge> bounds = {free, far_edge};
    bounds.insert(bounds.end(), wall.side[0].begin(), wall.side[0].end());
    bounds.insert(bounds.end(), wall.side[1].begin(), wall.side[1].end());
    const TopoDS_Face face = bounded(surface, bounds);
    if (face.IsNull()) {
      refuse("a wall at a crease does not close");
      return false;
    }
    m_replaced.push_back({wall.kernels, face});
    m_removed.Add(wall.kernels);
    return true;
  }

  // The offsets of the faces with their edges' new ends.
  bool rebuild_far_faces() {
    Shapes changed;
    for (int i = 1; i <= m_trims.Extent(); ++i) {
      for (const TopoDS_Shape& face : m_faces_of.FindFromKey(m_trims.FindKey(i))) {
        if (!m_removed.Contains(face)) {
          changed.Add(face);
        }
      }
    }
    BRep_Builder builder;
    for (int i = 1; i <= changed.Extent(); ++i) {
      const TopoDS_Face old = TopoDS::Face(changed.FindKey(i));
      const TopoDS_Face forward = TopoDS::Face(old.Oriented(TopAbs_FORWARD));
      const bool plane = is_plane(old);
      TopoDS_Face fresh = TopoDS::Face(forward.EmptyCopied());
      for (TopoDS_Iterator w(forward); w.More(); w.Next()) {
        TopoDS_Wire wire;
        builder.MakeWire(wire);
        std::vector<TopoDS_Edge> made;
        for (TopoDS_Iterator e(w.Value()); e.More(); e.Next()) {
          const TopoDS_Edge& edge = TopoDS::Edge(e.Value());
          if (m_dropped.Contains(edge)) {
            continue;
          }
          const TopoDS_Edge now = trimmed(edge);
          if (now.IsNull()) {
            return false;
          }
          std::vector<TopoDS_Edge> before;
          std::vector<TopoDS_Edge> after;
          for (const Added& added : m_added_to) {
            if (!added.beside.IsSame(edge) || !added.face.IsSame(old)) {
              continue;
            }
            // From the wall's corner to the crease's where the loop leaves
            // the free edge's offset there, else the other way.
            const TopoDS_Edge now_ahead = TopoDS::Edge(now.Oriented(edge.Orientation()));
            const bool leaves = TopExp::LastVertex(now_ahead, true).IsSame(added.from);
            const bool ahead = end_at(added.edge, added.from) == 0;
            (leaves ? after : before)
                .push_back(TopoDS::Edge(added.edge.Oriented(leaves == ahead ? TopAbs_FORWARD : TopAbs_REVERSED)));
          }
          for (const TopoDS_Edge& b : before) {
            made.push_back(b);
          }
          made.push_back(TopoDS::Edge(now.Oriented(edge.Orientation())));
          for (const TopoDS_Edge& a : after) {
            made.push_back(a);
          }
        }
        for (const TopoDS_Edge& edge : made) {
          if (!plane && !put_on(edge, fresh)) {
            refuse("an edge does not lie on a face's offset");
            return false;
          }
          builder.Add(wire, edge);
        }
        wire.Orientation(w.Value().Orientation());
        wire.Closed(true);
        if (!plane) {
          ShapeFix_Wire shifted(TopoDS::Wire(wire.Oriented(TopAbs_FORWARD)), fresh, Precision::Confusion());
          shifted.FixReorder();
          shifted.FixShifted();
        }
        builder.Add(fresh, wire);
      }
      fresh.Orientation(old.Orientation());
      m_replaced.push_back({old, fresh});
      m_removed.Add(old);
    }
    return true;
  }

  std::optional<CreaseEnds> assembled() {
    std::vector<TopoDS_Face> faces;
    for (TopExp_Explorer it(m_solid, TopAbs_FACE); it.More(); it.Next()) {
      if (!m_removed.Contains(it.Current())) {
        faces.push_back(TopoDS::Face(it.Current()));
      }
    }
    for (const auto& [old, fresh] : m_replaced) {
      faces.push_back(fresh);
    }
    faces.insert(faces.end(), m_ends.begin(), m_ends.end());
    CreaseEnds ends;
    ends.solid = solid_of(faces, *m_why);
    if (ends.solid.IsNull()) {
      return std::nullopt;
    }
    ends.replaced = m_replaced;
    ends.added = m_ends;
    return ends;
  }

  // An edge that joins an offset face's loop beside another edge of it.
  struct Added {
    TopoDS_Edge beside;
    TopoDS_Face face;
    TopoDS_Edge edge;
    TopoDS_Vertex from; // its end on `beside`
  };

  const TopoDS_Shape& m_solid;
  double m_wall;
  WallSurfaces& m_surfaces;
  std::string* m_why = nullptr;
  Shapes m_sheet_faces;
  Shapes m_sheet_edges;
  Users m_faces_of;
  std::set<int> m_straight; // free edges whose wall keeps a straight end at a crease
  std::map<int, Wall> m_walls;
  NCollection_IndexedDataMap<TopoDS_Shape, Trim, TopTools_ShapeMapHasher> m_trims;
  std::vector<Added> m_added_to;
  Shapes m_dropped;
  Shapes m_removed;
  std::vector<std::pair<TopoDS_Face, TopoDS_Face>> m_replaced;
  std::vector<TopoDS_Face> m_ends;
};

// Whether the two parts of a wall lie on one surface and can be one face.
bool share_surface(const TopoDS_Face& a, const TopoDS_Face& b) {
  if (is_plane(a) && is_plane(b)) {
    const gp_Pln plane = BRepAdaptor_Surface(a, false).Plane();
    for (TopExp_Explorer it(b, TopAbs_VERTEX); it.More(); it.Next()) {
      if (plane.Distance(BRep_Tool::Pnt(TopoDS::Vertex(it.Current()))) > Precision::Confusion()) {
        return false;
      }
    }
    return true;
  }
  TopLoc_Location at_a;
  TopLoc_Location at_b;
  const occ::handle<Geom_Surface> of_a = BRep_Tool::Surface(a, at_a);
  const occ::handle<Geom_Surface> of_b = BRep_Tool::Surface(b, at_b);
  return of_a == of_b && at_a.IsIdentity() && at_b.IsIdentity();
}

bool one_loop(const TopoDS_Face& face) {
  int loops = 0;
  for (TopoDS_Iterator it(face); it.More(); it.Next()) {
    ++loops;
  }
  return loops == 1;
}

// The walls on the two sides of one sheet, joined along it. Each side's solid
// stands on a copy of its own of the sheet, with the same numbers: what they
// share is known, and nothing has to be intersected.
class Joint {
public:
  Joint(const SheetSide& front, const SheetSide& back, std::string& why) : m_why(why) {
    const SheetSide* sides[2] = {&front, &back};
    for (int k = 0; k < 2; ++k) {
      TopExp::MapShapes(sides[k]->sheet, TopAbs_FACE, m_faces[k]);
      TopExp::MapShapes(sides[k]->sheet, TopAbs_EDGE, m_edges[k]);
      TopExp::MapShapes(sides[k]->sheet, TopAbs_VERTEX, m_vertices[k]);
      TopExp::MapShapes(sides[k]->solid, TopAbs_FACE, m_solid[k]);
      TopExp::MapShapesAndUniqueAncestors(sides[k]->solid, TopAbs_EDGE, TopAbs_FACE, m_faces_of[k]);
    }
    TopExp::MapShapesAndUniqueAncestors(front.sheet, TopAbs_EDGE, TopAbs_FACE, m_sheet_faces_of);
  }

  std::optional<JoinedSides> make() {
    if (!find_free_edges() || !take_outer_faces()) {
      return std::nullopt;
    }
    for (const int number : m_free) {
      merge_over(number);
    }
    for (const int number : m_merged_over) {
      TopoDS_Vertex ends[2];
      TopExp::Vertices(edge(0, number), ends[0], ends[1]);
      straighten(ends[0]);
      straighten(ends[1]);
    }
    std::vector<TopoDS_Face> faces;
    JoinedSides joined;
    for (const Outer& outer : m_outer) {
      if (!outer.merged) {
        faces.push_back(outer.now);
        joined.faces.push_back({outer.side, outer.was, outer.now});
      }
    }
    for (const Merge& merge : m_merges) {
      const TopoDS_Face face = bounded(BRep_Tool::Surface(merge.front.now), merge.edges);
      if (face.IsNull()) {
        m_why = "the two parts of a wall make no face";
        return std::nullopt;
      }
      faces.push_back(face);
      joined.faces.push_back({merge.front.side, merge.front.was, face});
    }
    joined.solid = solid_of(faces, m_why);
    if (joined.solid.IsNull()) {
      return std::nullopt;
    }
    return joined;
  }

private:
  // A face of a side's solid that the joined one keeps.
  struct Outer {
    int side = 0;
    TopoDS_Face was;
    TopoDS_Face now; // on the front's copy of the sheet
    bool merged = false;
  };
  // Two parts of a wall, made one face within these edges.
  struct Merge {
    Outer front;
    std::vector<TopoDS_Edge> edges;
  };

  bool refuse(const std::string& what) {
    m_why = what;
    return false;
  }

  TopoDS_Edge edge(int side, int number) const {
    return TopoDS::Edge(m_edges[side].FindKey(number).Oriented(TopAbs_FORWARD));
  }

  // The sheet's free edges, once both sides are known to hold the same sheet.
  bool find_free_edges() {
    if (m_faces[0].Extent() != m_faces[1].Extent() || m_edges[0].Extent() != m_edges[1].Extent() ||
        m_vertices[0].Extent() != m_vertices[1].Extent()) {
      return refuse("the two sides do not stand on one sheet");
    }
    for (int k = 0; k < 2; ++k) {
      for (int i = 1; i <= m_faces[k].Extent(); ++i) {
        if (!m_solid[k].Contains(m_faces[k].FindKey(i))) {
          return refuse("a side's solid does not hold a face of the sheet");
        }
      }
    }
    for (int i = 1; i <= m_vertices[0].Extent(); ++i) {
      if (BRep_Tool::Pnt(TopoDS::Vertex(m_vertices[0].FindKey(i)))
              .Distance(BRep_Tool::Pnt(TopoDS::Vertex(m_vertices[1].FindKey(i)))) > kSamePlace) {
        return refuse("the sheets of the two sides have other corners");
      }
    }
    for (int i = 1; i <= m_edges[0].Extent(); ++i) {
      const TopoDS_Edge front = edge(0, i);
      const NCollection_List<TopoDS_Shape>& faces = m_sheet_faces_of.FindFromKey(front);
      if (faces.Extent() != 1 || BRep_Tool::Degenerated(front) ||
          BRep_Tool::IsClosed(front, TopoDS::Face(faces.First()))) {
        continue;
      }
      if (!run_alike(front, edge(1, i))) {
        return refuse("the sheets of the two sides have other free edges");
      }
      m_free.push_back(i);
    }
    return true;
  }

  // Whether two edges have the same curve at the same parameters.
  static bool run_alike(const TopoDS_Edge& a, const TopoDS_Edge& b) {
    double first[2] = {0.0, 0.0};
    double last[2] = {0.0, 0.0};
    const occ::handle<Geom_Curve> of_a = BRep_Tool::Curve(a, first[0], last[0]);
    const occ::handle<Geom_Curve> of_b = BRep_Tool::Curve(b, first[1], last[1]);
    if (of_a.IsNull() || of_b.IsNull() || std::abs(first[0] - first[1]) > Precision::PConfusion() ||
        std::abs(last[0] - last[1]) > Precision::PConfusion()) {
      return false;
    }
    for (int k = 0; k <= 4; ++k) {
      const double t = first[0] + (last[0] - first[0]) * k / 4.0;
      if (of_a->Value(t).Distance(of_b->Value(t)) > kSamePlace) {
        return false;
      }
    }
    return true;
  }

  // The faces of both solids but the sheet's own, those of the back on the
  // front's free edges and vertices.
  bool take_outer_faces() {
    const occ::handle<BRepTools_ReShape> onto_front = new BRepTools_ReShape();
    for (int i = 1; i <= m_vertices[0].Extent(); ++i) {
      onto_front->Replace(m_vertices[1].FindKey(i).Oriented(TopAbs_FORWARD),
                          m_vertices[0].FindKey(i).Oriented(TopAbs_FORWARD));
    }
    for (const int number : m_free) {
      const TopoDS_Edge back = edge(1, number);
      if (!m_faces_of[0].Contains(edge(0, number)) || !m_faces_of[1].Contains(back)) {
        return refuse("a side's solid does not hold a free edge of the sheet");
      }
      for (const TopoDS_Shape& face : m_faces_of[1].FindFromKey(back)) {
        if (!m_faces[1].Contains(face) && !carry_curve(back, edge(0, number), TopoDS::Face(face))) {
          return refuse("a free edge has no curve on its wall");
        }
      }
      onto_front->Replace(back, edge(0, number));
    }
    for (int k = 0; k < 2; ++k) {
      for (int i = 1; i <= m_solid[k].Extent(); ++i) {
        const TopoDS_Face face = TopoDS::Face(m_solid[k].FindKey(i));
        if (m_faces[k].Contains(face)) {
          continue;
        }
        const TopoDS_Shape now = k == 0 ? TopoDS_Shape(face) : onto_front->Apply(face);
        if (now.IsNull() || now.ShapeType() != TopAbs_FACE) {
          return refuse("a face of the back does not go onto the front's edges");
        }
        m_outer.push_back({k, face, TopoDS::Face(now), false});
      }
    }
    return true;
  }

  // Gives an edge the curve that its twin has on the face.
  static bool carry_curve(const TopoDS_Edge& from, const TopoDS_Edge& to, const TopoDS_Face& face) {
    if (is_plane(face)) {
      return true;
    }
    double first = 0.0;
    double last = 0.0;
    TopLoc_Location at;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, at);
    if (!BRep_Tool::CurveOnSurface(to, surface, at, first, last).IsNull()) {
      return true;
    }
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(from, surface, at, first, last);
    if (curve.IsNull()) {
      return false;
    }
    BRep_Builder().UpdateEdge(to, curve, surface, at, BRep_Tool::Tolerance(from));
    return true;
  }

  // The side's wall on a free edge, by its place among the outer faces; -1
  // where it is a part of another merged one already.
  int wall_on(int side, const TopoDS_Edge& free) const {
    for (std::size_t i = 0; i < m_outer.size(); ++i) {
      const Outer& outer = m_outer[i];
      if (outer.side == side && !outer.merged && !edge_in(outer.was, free).IsNull()) {
        return static_cast<int>(i);
      }
    }
    return -1;
  }

  // Makes the walls on a free edge one where they lie on one surface.
  void merge_over(int number) {
    const TopoDS_Edge free = edge(0, number);
    if (TopExp::FirstVertex(free).IsSame(TopExp::LastVertex(free))) {
      return; // walls all round keep their own seams
    }
    const int front = wall_on(0, free);
    const int back = wall_on(1, edge(1, number));
    if (front < 0 || back < 0) {
      return;
    }
    Outer& a = m_outer[static_cast<std::size_t>(front)];
    Outer& b = m_outer[static_cast<std::size_t>(back)];
    if (!one_loop(a.now) || !one_loop(b.now) || !share_surface(a.now, b.now)) {
      return;
    }
    Merge merge;
    Shapes seen;
    for (const TopoDS_Face& part : {a.now, b.now}) {
      for (TopExp_Explorer it(part, TopAbs_EDGE); it.More(); it.Next()) {
        if (it.Current().IsSame(free)) {
          continue;
        }
        if (seen.Contains(it.Current())) {
          return; // the parts meet at more than the free edge
        }
        seen.Add(it.Current());
        merge.edges.push_back(TopoDS::Edge(it.Current()));
      }
    }
    a.merged = true;
    b.merged = true;
    merge.front = a;
    m_merges.push_back(merge);
    m_merged_over.push_back(number);
  }

  // Where the free edge that ended at the vertex is gone and two straight
  // edges are left there in one line, makes them one.
  void straighten(const TopoDS_Vertex& vertex) {
    Shapes there;
    for (const Outer& outer : m_outer) {
      if (outer.merged) {
        continue;
      }
      for (TopExp_Explorer it(outer.now, TopAbs_VERTEX); it.More(); it.Next()) {
        if (it.Current().IsSame(vertex)) {
          return; // a face that stays as it is ends here
        }
      }
    }
    for (const Merge& merge : m_merges) {
      for (const TopoDS_Edge& e : merge.edges) {
        if (ends_at(e, vertex)) {
          there.Add(e);
        }
      }
    }
    if (there.Extent() != 2) {
      return;
    }
    const TopoDS_Edge a = TopoDS::Edge(there.FindKey(1));
    const TopoDS_Edge b = TopoDS::Edge(there.FindKey(2));
    if (BRepAdaptor_Curve(a).GetType() != GeomAbs_Line || BRepAdaptor_Curve(b).GetType() != GeomAbs_Line) {
      return;
    }
    const TopoDS_Vertex from = other_end(a, vertex);
    const TopoDS_Vertex to = other_end(b, vertex);
    const gp_Pnt start = BRep_Tool::Pnt(from);
    const gp_Pnt middle = BRep_Tool::Pnt(vertex);
    const gp_Pnt end = BRep_Tool::Pnt(to);
    const double length = start.Distance(end);
    if (length <= Precision::Confusion() || gp_Vec(start, middle).Dot(gp_Vec(middle, end)) <= 0.0) {
      return;
    }
    const gp_Lin line(start, gp_Dir(gp_Vec(start, end)));
    if (line.Distance(middle) > Precision::Confusion()) {
      return;
    }
    const TopoDS_Edge whole = edge_between(new Geom_Line(line), from, 0.0, to, length);
    for (Merge& merge : m_merges) {
      const std::size_t before = merge.edges.size();
      merge.edges.erase(std::remove_if(merge.edges.begin(), merge.edges.end(),
                                       [&](const TopoDS_Edge& e) { return e.IsSame(a) || e.IsSame(b); }),
                        merge.edges.end());
      if (merge.edges.size() != before) {
        merge.edges.push_back(whole);
      }
    }
  }

  std::string& m_why;
  Shapes m_faces[2]; // the sheet's, on each side
  Shapes m_edges[2];
  Shapes m_vertices[2];
  Shapes m_solid[2]; // the faces of each side's solid
  Users m_faces_of[2];
  Users m_sheet_faces_of;
  std::vector<int> m_free; // numbers of the sheet's free edges
  std::vector<int> m_merged_over;
  std::vector<Outer> m_outer;
  std::vector<Merge> m_merges;
};

// The normal of a flat face, its orientation applied.
gp_Dir flat_normal(const TopoDS_Face& face) {
  const gp_Pln plane = BRepAdaptor_Surface(face, false).Plane();
  const gp_Dir normal = plane.XAxis().Direction().Crossed(plane.YAxis().Direction());
  return face.Orientation() == TopAbs_REVERSED ? normal.Reversed() : normal;
}

// From a point that all the planes with these normals go through to where
// their offsets by `wall` meet; none where they do not meet in one point (or,
// two different normals only, along one line: then square to it).
std::optional<gp_Vec> to_offsets(const std::vector<gp_Dir>& normals, double wall) {
  const gp_Vec a(normals.front());
  gp_Vec b = a;
  for (const gp_Dir& normal : normals) {
    if (gp_Vec(normal).Dot(a) < b.Dot(a)) {
      b = gp_Vec(normal);
    }
  }
  const double folded = 1.0 + a.Dot(b);
  if (folded < 1.0 - std::cos(kFolded)) {
    return std::nullopt;
  }
  gp_Vec to = (a + b) * (wall / folded);
  gp_Vec third;
  double widest = 1.0e-6;
  for (const gp_Dir& normal : normals) {
    const double volume = a.Crossed(b).Dot(gp_Vec(normal));
    if (std::abs(volume) > widest) {
      widest = std::abs(volume);
      third = gp_Vec(normal);
    }
  }
  if (third.Magnitude() > 0.5) {
    to = (b.Crossed(third) + third.Crossed(a) + a.Crossed(b)) * (wall / a.Crossed(b).Dot(third));
  }
  for (const gp_Dir& normal : normals) {
    if (std::abs(to.Dot(gp_Vec(normal)) - wall) > Precision::Confusion()) {
      return std::nullopt;
    }
  }
  return to;
}

// The sheet's edges at a vertex of its boundary and the faces between them, on
// the way from the one free edge there to the other: face k lies between the
// edges k and k + 1. Empty where the faces there are not one fan.
struct Fan {
  std::vector<TopoDS_Edge> edges;
  std::vector<TopoDS_Face> faces;
};

Fan fan_at(const TopoDS_Vertex& vertex, const NCollection_List<TopoDS_Shape>& edges, const Users& faces_of) {
  std::vector<TopoDS_Edge> there;
  Fan fan;
  int free = 0;
  for (const TopoDS_Shape& shape : edges) {
    const TopoDS_Edge& edge = TopoDS::Edge(shape);
    const NCollection_List<TopoDS_Shape>& faces = faces_of.FindFromKey(edge);
    TopoDS_Vertex ends[2];
    TopExp::Vertices(edge, ends[0], ends[1]);
    if (BRep_Tool::Degenerated(edge) || ends[0].IsSame(ends[1]) || faces.Extent() > 2 ||
        (faces.Extent() == 1 && BRep_Tool::IsClosed(edge, TopoDS::Face(faces.First())))) {
      return {};
    }
    there.push_back(edge);
    if (faces.Extent() == 1) {
      ++free;
      fan.edges.assign(1, edge);
      fan.faces.assign(1, TopoDS::Face(faces.First()));
    }
  }
  if (free != 2) {
    return {};
  }
  while (true) {
    const TopoDS_Face& face = fan.faces.back();
    TopoDS_Edge next;
    for (const TopoDS_Edge& edge : there) {
      if (!edge.IsSame(fan.edges.back()) && !edge_in(face, edge).IsNull()) {
        if (!next.IsNull()) {
          return {};
        }
        next = edge;
      }
    }
    if (next.IsNull() || !ends_at(next, vertex)) {
      return {};
    }
    fan.edges.push_back(next);
    const TopoDS_Face beyond = other_face(faces_of, next, face);
    if (beyond.IsNull()) {
      break;
    }
    if (fan.edges.size() > there.size()) {
      return {};
    }
    fan.faces.push_back(beyond);
  }
  return fan.edges.size() == there.size() ? fan : Fan();
}

// The solid over a sheet of flat faces, made face by face: each face's offset
// lies in its plane moved by the wall, each wall is its free edge moved along
// the face's normal, and what lies between them at the creases and corners is
// flat. Nothing of it is searched for but where a curved free edge comes as
// far from a crease as the offsets there meet.
class Flat {
public:
  Flat(const TopoDS_Shape& sheet, double wall, WallSurfaces& surfaces, std::string& why)
      : m_wall(wall), m_surfaces(surfaces), m_why(why) {
    TopExp::MapShapes(sheet, TopAbs_FACE, m_faces);
    TopExp::MapShapes(sheet, TopAbs_EDGE, m_edges);
    TopExp::MapShapesAndUniqueAncestors(sheet, TopAbs_EDGE, TopAbs_FACE, m_faces_of);
    TopExp::MapShapesAndUniqueAncestors(sheet, TopAbs_VERTEX, TopAbs_EDGE, m_edges_of);
  }

  std::optional<FlatWall> make() {
    for (int i = 1; i <= m_faces.Extent(); ++i) {
      if (!is_plane(TopoDS::Face(m_faces.FindKey(i)))) {
        m_why = "a face is not flat";
        return std::nullopt;
      }
    }
    m_over.resize(static_cast<std::size_t>(m_edges.Extent()));
    for (int i = 1; i <= m_edges_of.Extent(); ++i) {
      if (!take_vertex(TopoDS::Vertex(m_edges_of.FindKey(i)), m_edges_of(i))) {
        return std::nullopt;
      }
    }
    FlatWall made;
    std::vector<TopoDS_Face> faces;
    for (int i = 1; i <= m_edges.Extent(); ++i) {
      const TopoDS_Edge edge = TopoDS::Edge(m_edges.FindKey(i).Oriented(TopAbs_FORWARD));
      const NCollection_List<TopoDS_Shape>& of = m_faces_of.FindFromKey(edge);
      const TopoDS_Face& face = TopoDS::Face(of.First());
      if (of.Extent() == 2) {
        if (!over_inner_edge(edge)) {
          return std::nullopt;
        }
        continue;
      }
      const TopoDS_Face wall = wall_on(edge, face);
      if (wall.IsNull()) {
        return std::nullopt;
      }
      made.walls.emplace_back(face, wall);
      faces.push_back(wall);
    }
    for (int i = 1; i <= m_faces.Extent(); ++i) {
      const TopoDS_Face& face = TopoDS::Face(m_faces.FindKey(i));
      const TopoDS_Face over = offset_of(face);
      if (over.IsNull()) {
        return std::nullopt;
      }
      made.offsets.emplace_back(face, over);
      faces.push_back(face);
      faces.push_back(over);
    }
    faces.insert(faces.end(), m_ends.begin(), m_ends.end());
    made.ends = m_ends;
    made.solid = solid_of(faces, m_why);
    if (made.solid.IsNull()) {
      return std::nullopt;
    }
    // Walls that run into each other away from the corners.
    BOPAlgo_ArgumentAnalyzer crossing;
    crossing.SetShape1(made.solid);
    crossing.ArgumentTypeMode() = true;
    crossing.SelfInterMode() = true;
    crossing.SmallEdgeMode() = false;
    interruptible([&](const Message_ProgressRange& range) { crossing.Perform(range); });
    if (crossing.HasErrors() || crossing.HasFaulty()) {
      m_why = "the walls cross each other";
      return std::nullopt;
    }
    return made;
  }

private:
  // The offset of an edge of the sheet, and between which vertices it runs:
  // `at` is a free edge's parameter there. `side` leads from the end of a free
  // edge to its offset's.
  struct Over {
    TopoDS_Vertex vertex[2];
    double at[2] = {0.0, 0.0};
    std::vector<TopoDS_Edge> side[2];
    TopoDS_Edge edge;
  };
  // How a face ends at one side of a corner inside its creases: where on the
  // offset, and the way there from the corner.
  struct End {
    gp_Pnt tip;
    double at = 0.0;
    TopoDS_Vertex vertex;
    std::vector<TopoDS_Edge> way;
  };

  bool refuse(const std::string& what) {
    m_why = what;
    return false;
  }

  Over& offset_at(const TopoDS_Edge& edge) {
    return m_over[static_cast<std::size_t>(m_edges.FindIndex(edge)) - 1];
  }

  void set_end(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex, const TopoDS_Vertex& far, double at,
               const std::vector<TopoDS_Edge>& side = {}) {
    Over& there = offset_at(edge);
    const int end = end_at(edge, vertex);
    there.vertex[end] = far;
    there.at[end] = at;
    there.side[end] = side;
  }

  // The edge joins the loop of the face's offset over the vertex.
  void add_to(const TopoDS_Face& face, const TopoDS_Vertex& vertex, const TopoDS_Edge& edge) {
    m_added[{m_faces.FindIndex(face), m_edges_of.FindIndex(vertex)}].push_back(edge);
  }

  // The edge's unit direction away from its vertex.
  static std::optional<gp_Dir> leaving(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
    std::optional<gp_Dir> along = direction_at(edge, vertex);
    if (along && end_at(edge, vertex) == 1) {
      along->Reverse();
    }
    return along;
  }

  // The direction in the face square to its edge at the vertex, into the face.
  static gp_Dir into_face(const TopoDS_Face& face, const TopoDS_Edge& edge, const TopoDS_Vertex& vertex,
                          const gp_Dir& leaves) {
    // The face lies to the left of its edges, seen against its normal.
    const gp_Dir left = flat_normal(face).Crossed(leaves);
    const bool ahead = edge_in(face, edge).Orientation() == TopAbs_FORWARD;
    return ahead == (end_at(edge, vertex) == 0) ? left : left.Reversed();
  }

  bool take_vertex(const TopoDS_Vertex& vertex, const NCollection_List<TopoDS_Shape>& edges) {
    const gp_Pnt at = BRep_Tool::Pnt(vertex);
    std::vector<gp_Dir> normals;
    int free = 0;
    for (const TopoDS_Shape& shape : edges) {
      const TopoDS_Edge& edge = TopoDS::Edge(shape);
      const NCollection_List<TopoDS_Shape>& faces = m_faces_of.FindFromKey(edge);
      double first = 0.0;
      double last = 0.0;
      if (BRep_Tool::Degenerated(edge) || BRep_Tool::Curve(edge, first, last).IsNull()) {
        return refuse("an edge has no curve in space");
      }
      if (faces.Extent() > 2 || (faces.Extent() == 1 && BRep_Tool::IsClosed(edge, TopoDS::Face(faces.First())))) {
        return refuse("an edge has not one face or two");
      }
      if (BRepAdaptor_Curve(edge).Value(BRep_Tool::Parameter(vertex, edge)).Distance(at) > kSamePlace) {
        return refuse("an edge ends beside its vertex");
      }
      TopoDS_Vertex ends[2];
      TopExp::Vertices(edge, ends[0], ends[1]);
      if (ends[0].IsSame(ends[1]) && edges.Extent() != 1) {
        return refuse("a closed edge meets others");
      }
      free += faces.Extent() == 1 ? 1 : 0;
      for (const TopoDS_Shape& face : faces) {
        const gp_Pln plane = BRepAdaptor_Surface(TopoDS::Face(face), false).Plane();
        if (plane.Distance(at) > kSamePlace) {
          return refuse("a vertex lies beside a face");
        }
        normals.push_back(flat_normal(TopoDS::Face(face)));
      }
    }
    if (edges.Extent() == 1) {
      // One closed edge: a hole's (its wall comes whole) or one between two
      // faces of a plane.
      const TopoDS_Edge& edge = TopoDS::Edge(edges.First());
      if (free == 0) {
        const TopoDS_Vertex far = vertex_at(at.Translated(gp_Vec(normals.front()) * m_wall));
        for (int end = 0; end < 2; ++end) {
          offset_at(edge).vertex[end] = far;
        }
      }
      return true;
    }
    const bool flat = std::all_of(normals.begin(), normals.end(), [&](const gp_Dir& normal) {
      return gp_Vec(normal).Subtracted(gp_Vec(normals.front())).Magnitude() * std::abs(m_wall) <=
             Precision::Confusion();
    });
    if (free == 0 || flat) {
      const std::optional<gp_Vec> to = to_offsets(normals, m_wall);
      if (!to) {
        return refuse("the offsets of the faces round a corner meet in no point");
      }
      if (free != 0 && fan_at(vertex, edges, m_faces_of).edges.empty()) {
        return refuse("the faces at a corner are not one fan");
      }
      const TopoDS_Vertex far = vertex_at(at.Translated(*to));
      std::vector<TopoDS_Edge> side;
      if (free != 0) {
        side = {BRepBuilderAPI_MakeEdge(vertex, far)};
      }
      for (const TopoDS_Shape& shape : edges) {
        const TopoDS_Edge& edge = TopoDS::Edge(shape);
        set_end(edge, vertex, far, BRep_Tool::Parameter(vertex, edge),
                m_faces_of.FindFromKey(edge).Extent() == 1 ? side : std::vector<TopoDS_Edge>());
      }
      return true;
    }
    return take_corner(vertex, at, fan_at(vertex, edges, m_faces_of));
  }

  // A vertex of the boundary where one crease ends, or more.
  bool take_corner(const TopoDS_Vertex& vertex, const gp_Pnt& at, const Fan& fan) {
    if (fan.edges.empty()) {
      return refuse("the faces at a corner are not one fan");
    }
    const std::size_t creases = fan.faces.size() - 1;
    std::vector<gp_Dir> leaves;
    std::vector<gp_Dir> normals;
    for (const TopoDS_Edge& edge : fan.edges) {
      const std::optional<gp_Dir> direction = leaving(edge, vertex);
      if (!direction) {
        return refuse("an edge at a corner has no direction");
      }
      leaves.push_back(*direction);
    }
    for (const TopoDS_Face& face : fan.faces) {
      normals.push_back(flat_normal(face));
    }
    int outside = 0;
    for (std::size_t k = 1; k <= creases; ++k) {
      const double angle = normals[k - 1].Angle(normals[k]);
      if (angle < kSharp || angle > 3.14159265358979323846 - kFolded) {
        return refuse("faces at a corner meet at no sharp crease");
      }
      outside += m_wall * normals[k - 1].Dot(into_face(fan.faces[k], fan.edges[k], vertex, leaves[k])) < 0.0 ? 1 : 0;
      // Between two creases less than half a turn.
      if (k < creases && leaves[k + 1].Dot(into_face(fan.faces[k], fan.edges[k], vertex, leaves[k])) < kSquare) {
        return refuse("a face at a corner turns back between two creases");
      }
    }
    if (outside != 0 && outside != static_cast<int>(creases)) {
      return refuse("creases at a corner fold to both sides");
    }
    if (outside == 0) {
      return inside_corner(vertex, at, fan, leaves, normals);
    }
    if (creases == 1 && BRepAdaptor_Curve(fan.edges[0]).GetType() == GeomAbs_Line &&
        BRepAdaptor_Curve(fan.edges[2]).GetType() == GeomAbs_Line && std::abs(leaves[0].Dot(leaves[1])) <= kSquare &&
        std::abs(leaves[2].Dot(leaves[1])) <= kSquare) {
      return square_corner(vertex, at, fan, leaves, normals);
    }
    return outside_corner(vertex, at, fan, leaves, normals);
  }

  // Two walls in one plane square to the crease: they meet on the line from
  // the crease to its offset.
  bool square_corner(const TopoDS_Vertex& vertex, const gp_Pnt& at, const Fan& fan, const std::vector<gp_Dir>& leaves,
                     const std::vector<gp_Dir>& normals) {
    const std::optional<gp_Vec> to = to_offsets(normals, m_wall);
    if (!to) {
      return refuse("the offsets of a crease's faces do not meet");
    }
    const TopoDS_Vertex far = vertex_at(at.Translated(*to));
    const TopoDS_Edge side = BRepBuilderAPI_MakeEdge(vertex, far);
    set_end(fan.edges[1], vertex, far, 0.0);
    for (const std::size_t k : {std::size_t(0), std::size_t(2)}) {
      const double past = to->Dot(gp_Vec(leaves[k]));
      set_end(fan.edges[k], vertex, far,
              BRep_Tool::Parameter(vertex, fan.edges[k]) + (end_at(fan.edges[k], vertex) == 0 ? past : -past), {side});
    }
    return true;
  }

  // Outside its creases: each wall ends on its face's normal, and over each
  // crease a flat face square to it closes the corner between the normals.
  bool outside_corner(const TopoDS_Vertex& vertex, const gp_Pnt& at, const Fan& fan, const std::vector<gp_Dir>& leaves,
                      const std::vector<gp_Dir>& normals) {
    const std::size_t creases = fan.faces.size() - 1;
    std::vector<TopoDS_Vertex> over_face;
    std::vector<TopoDS_Edge> side;
    for (const gp_Dir& normal : normals) {
      over_face.push_back(vertex_at(at.Translated(gp_Vec(normal) * m_wall)));
      side.push_back(BRepBuilderAPI_MakeEdge(vertex, over_face.back()));
    }
    for (std::size_t k = 1; k <= creases; ++k) {
      const std::optional<gp_Vec> to = to_offsets({normals[k - 1], normals[k]}, m_wall);
      if (!to) {
        return refuse("the offsets of a crease's faces do not meet");
      }
      const TopoDS_Vertex tip = vertex_at(at.Translated(*to));
      const TopoDS_Edge before = BRepBuilderAPI_MakeEdge(over_face[k - 1], tip);
      const TopoDS_Edge after = BRepBuilderAPI_MakeEdge(tip, over_face[k]);
      set_end(fan.edges[k], vertex, tip, 0.0);
      add_to(fan.faces[k - 1], vertex, before);
      add_to(fan.faces[k], vertex, after);
      if (!add_end(new Geom_Plane(at, leaves[k]), {side[k - 1], before, after, side[k]})) {
        return false;
      }
    }
    set_end(fan.edges.front(), vertex, over_face.front(), BRep_Tool::Parameter(vertex, fan.edges.front()),
            {side.front()});
    set_end(fan.edges.back(), vertex, over_face.back(), BRep_Tool::Parameter(vertex, fan.edges.back()), {side.back()});
    return true;
  }

  // Inside its creases: each wall ends in the plane halfway between the faces
  // of its crease, a face between two creases on the line where the two
  // planes halfway meet, and flat faces in those planes close the rest.
  bool inside_corner(const TopoDS_Vertex& vertex, const gp_Pnt& at, const Fan& fan, const std::vector<gp_Dir>& leaves,
                     const std::vector<gp_Dir>& normals) {
    const std::size_t creases = fan.faces.size() - 1;
    std::vector<End> ends(creases + 1);
    for (std::size_t k = 0; k <= creases; ++k) {
      End& end = ends[k];
      if (k == 0 || k == creases) {
        const std::size_t crease = k == 0 ? 1 : creases;
        if (!cut_free_edge(fan.edges[k == 0 ? 0 : creases + 1], vertex, at, normals[k],
                           normals[k == 0 ? 1 : creases - 1],
                           into_face(fan.faces[k], fan.edges[crease], vertex, leaves[crease]), end)) {
          return false;
        }
      } else {
        const std::optional<gp_Vec> to = to_offsets({normals[k - 1], normals[k], normals[k + 1]}, m_wall);
        if (!to) {
          return refuse("the offsets of the faces at a corner meet in no point");
        }
        end.tip = at.Translated(*to);
      }
      const bool with_last = k > 0 && end.tip.Distance(ends[k - 1].tip) <= Precision::Confusion();
      end.vertex = with_last ? ends[k - 1].vertex : vertex_at(end.tip);
      if (end.way.empty()) {
        end.way = {BRepBuilderAPI_MakeEdge(vertex, end.vertex)};
      } else {
        // (the curve is known, its vertices only now)
        double first = 0.0;
        double last = 0.0;
        const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(end.way.front(), first, last);
        const double from = BRep_Tool::Parameter(vertex, fan.edges[k == 0 ? 0 : creases + 1]);
        end.way = {edge_between(curve, vertex, from, end.vertex, end.at)};
      }
      if (with_last && same_way(end.way.front(), ends[k - 1].way.front())) {
        end.way = ends[k - 1].way;
      }
    }
    // How far each face's end lies along a crease from the corner.
    const auto along = [&](std::size_t face, std::size_t crease) {
      return gp_Vec(at, ends[face].tip).Dot(gp_Vec(leaves[crease]));
    };
    for (std::size_t k = 1; k < creases; ++k) {
      if (along(k - 1, k) < along(k, k) - Precision::Confusion() &&
          along(k + 1, k + 1) < along(k, k + 1) - Precision::Confusion()) {
        return refuse("the walls on both sides of a face at the inside of a corner cross each other");
      }
    }
    for (std::size_t k = 1; k <= creases; ++k) {
      if (!close_inside(vertex, at, fan, k, leaves[k], normals, ends)) {
        return false;
      }
    }
    set_end(fan.edges.front(), vertex, ends.front().vertex, ends.front().at, ends.front().way);
    set_end(fan.edges.back(), vertex, ends.back().vertex, ends.back().at, ends.back().way);
    return true;
  }

  // Where a free edge's offset meets the offset of the face beyond the crease
  // (`into` leads away from it), and unless the edge is straight the wall's
  // way there: each point of the edge moved along the normal up to the plane
  // halfway between the faces.
  bool cut_free_edge(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex, const gp_Pnt& at, const gp_Dir& normal,
                     const gp_Dir& other, const gp_Dir& into, End& end) {
    const std::optional<gp_Vec> to = to_offsets({normal, other}, m_wall);
    if (!to) {
      return refuse("the offsets of a crease's faces do not meet");
    }
    const double off = to->Dot(gp_Vec(into));
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    const double from = BRep_Tool::Parameter(vertex, edge);
    const bool ahead = end_at(edge, vertex) == 0;
    GeomAPI_IntCS cut(curve, new Geom_Plane(at.Translated(gp_Vec(into) * off), into));
    double nearest = std::numeric_limits<double>::max();
    for (int k = 1; cut.IsDone() && k <= cut.NbPoints(); ++k) {
      double u = 0.0;
      double v = 0.0;
      double t = 0.0;
      cut.Parameters(k, u, v, t);
      const double gone = ahead ? t - from : from - t;
      if (gone > Precision::PConfusion() && gone < nearest && t >= first - Precision::PConfusion() &&
          t <= last + Precision::PConfusion()) {
        nearest = gone;
        end.at = t;
      }
    }
    if (nearest == std::numeric_limits<double>::max()) {
      return refuse("a free edge's offset is not cut within the edge at the inside of a crease");
    }
    end.tip = curve->Value(end.at).Translated(gp_Vec(normal) * m_wall);
    if (BRepAdaptor_Curve(edge).GetType() == GeomAbs_Line) {
      return true;
    }
    const gp_Vec halfway(gp_Vec(normal) - gp_Vec(other));
    const occ::handle<Geom_BSplineCurve> way = GeomConvert::CurveToBSplineCurve(
        new Geom_TrimmedCurve(curve, std::min(from, end.at), std::max(from, end.at)), Convert_QuasiAngular);
    for (int k = 1; k <= way->NbPoles(); ++k) {
      const gp_Pnt pole = way->Pole(k);
      way->SetPole(k, pole.Translated(gp_Vec(normal) * (-gp_Vec(at, pole).Dot(halfway) / gp_Vec(normal).Dot(halfway))));
    }
    way->SetPole(ahead ? 1 : way->NbPoles(), at);
    way->SetPole(ahead ? way->NbPoles() : 1, end.tip);
    end.way = {edge_between(way, vertex, from, vertex_at(end.tip), end.at)};
    return true;
  }

  // The flat faces in the plane halfway between crease k's faces, from the way
  // of the one face's end to the other's, and the end of the crease's offset.
  bool close_inside(const TopoDS_Vertex& vertex, const gp_Pnt& at, const Fan& fan, std::size_t k, const gp_Dir& crease,
                    const std::vector<gp_Dir>& normals, std::vector<End>& ends) {
    End& a = ends[k - 1];
    End& b = ends[k];
    const double apart = gp_Vec(a.tip, b.tip).Dot(gp_Vec(crease));
    set_end(fan.edges[k], vertex, apart > 0.0 ? b.vertex : a.vertex, 0.0);
    if (a.way.front().IsSame(b.way.front())) {
      return true;
    }
    const gp_Dir halfway(gp_Vec(normals[k - 1]) - gp_Vec(normals[k]));
    gp_Dir away = crease.Crossed(halfway);
    if (gp_Vec(at, a.tip).Dot(gp_Vec(away)) < 0.0) {
      away.Reverse();
    }
    const Departure departures[2] = {Departure(a.way.front(), vertex, away), Departure(b.way.front(), vertex, away)};
    if (!departures[0].leaves() || !departures[1].leaves()) {
      return refuse("a free edge turns back to a crease at its inside");
    }
    const std::vector<std::pair<double, double>> crossings = crossings_of(departures[0], departures[1], crease);
    if (!crossings.empty()) {
      if (ends.size() != 2) {
        return refuse("the ends of two faces at the inside of a corner cross each other");
      }
      std::vector<TopoDS_Edge> ways[2];
      TopoDS_Vertex from = vertex;
      double gone[2] = {departures[0].from(), departures[1].from()};
      for (const auto& [on_first, on_second] : crossings) {
        const TopoDS_Vertex cross = vertex_at(departures[0].curve()->Value(on_first));
        ways[0].push_back(edge_between(departures[0].curve(), from, gone[0], cross, on_first));
        ways[1].push_back(edge_between(departures[1].curve(), from, gone[1], cross, on_second));
        from = cross;
        gone[0] = on_first;
        gone[1] = on_second;
      }
      ways[0].push_back(edge_between(departures[0].curve(), from, gone[0], a.vertex, departures[0].to()));
      ways[1].push_back(edge_between(departures[1].curve(), from, gone[1], b.vertex, departures[1].to()));
      a.way = ways[0];
      b.way = ways[1];
    }
    const occ::handle<Geom_Plane> plane = new Geom_Plane(at, halfway);
    for (std::size_t part = 0; part < a.way.size(); ++part) {
      std::vector<TopoDS_Edge> bounds = {a.way[part], b.way[part]};
      if (part + 1 == a.way.size() && !a.vertex.IsSame(b.vertex)) {
        // The face that reaches further along the crease ends on this one too.
        const TopoDS_Edge step = BRepBuilderAPI_MakeEdge(a.vertex, b.vertex);
        add_to(fan.faces[apart > 0.0 ? k - 1 : k], vertex, step);
        bounds.push_back(step);
      }
      if (!add_end(plane, bounds)) {
        return false;
      }
    }
    return true;
  }

  bool add_end(const occ::handle<Geom_Plane>& plane, const std::vector<TopoDS_Edge>& bounds) {
    const TopoDS_Face face = bounded(plane, bounds);
    if (face.IsNull()) {
      return refuse("the end across a crease is not closed");
    }
    m_ends.push_back(face);
    return true;
  }

  // The edge moved along the face's normal by the wall.
  occ::handle<Geom_Curve> moved(const TopoDS_Edge& edge, const TopoDS_Face& face) const {
    double first = 0.0;
    double last = 0.0;
    return occ::down_cast<Geom_Curve>(
        BRep_Tool::Curve(edge, first, last)->Translated(gp_Vec(flat_normal(face)) * m_wall));
  }

  // The straight edge between the ends of an edge's offset, where that still
  // runs the same way.
  bool straight_over(const TopoDS_Edge& edge, Over& there) {
    const gp_Vec along(BRep_Tool::Pnt(there.vertex[0]), BRep_Tool::Pnt(there.vertex[1]));
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    const gp_Vec before(curve->Value(first), curve->Value(last));
    if (along.Dot(before) <= 0.0 || along.Magnitude() <= kSamePlace ||
        along.Crossed(before).Magnitude() > kSamePlace * before.Magnitude()) {
      return refuse("nothing is left of an edge between two corners");
    }
    there.edge = BRepBuilderAPI_MakeEdge(there.vertex[0], there.vertex[1]);
    return true;
  }

  bool over_inner_edge(const TopoDS_Edge& edge) {
    Over& there = offset_at(edge);
    double first = 0.0;
    double last = 0.0;
    BRep_Tool::Range(edge, first, last);
    const occ::handle<Geom_Curve> curve = moved(edge, TopoDS::Face(m_faces_of.FindFromKey(edge).First()));
    if (curve->Value(first).Distance(BRep_Tool::Pnt(there.vertex[0])) <= Precision::Confusion() &&
        curve->Value(last).Distance(BRep_Tool::Pnt(there.vertex[1])) <= Precision::Confusion()) {
      there.edge = edge_between(curve, there.vertex[0], first, there.vertex[1], last);
      return true;
    }
    const gp_Pnt start = BRepAdaptor_Curve(edge).Value(first);
    const gp_Pnt end = BRepAdaptor_Curve(edge).Value(last);
    if (start.Distance(end) <= kSamePlace) {
      return refuse("a closed edge between two faces is no part of one plane");
    }
    const gp_Lin line(start, gp_Dir(gp_Vec(start, end)));
    for (int k = 1; k < 8; ++k) {
      if (line.Distance(BRepAdaptor_Curve(edge).Value(first + (last - first) * k / 8.0)) > kSamePlace) {
        return refuse("a curved edge between two faces does not end over its corners");
      }
    }
    return straight_over(edge, there);
  }

  // The wall on a free edge, and the edge's offset.
  TopoDS_Face wall_on(const TopoDS_Edge& edge, const TopoDS_Face& face) {
    Over& there = offset_at(edge);
    const gp_Dir normal = flat_normal(face);
    TopoDS_Vertex ends[2];
    TopExp::Vertices(edge, ends[0], ends[1]);
    if (ends[0].IsSame(ends[1])) {
      BRepPrimAPI_MakePrism whole(edge, gp_Vec(normal) * m_wall);
      there.edge = TopoDS::Edge(whole.LastShape());
      TopoDS_Face wall;
      for (TopExp_Explorer it(whole.Shape(), TopAbs_FACE); it.More(); it.Next()) {
        wall = TopoDS::Face(it.Current());
      }
      if (wall.IsNull() || there.edge.IsNull()) {
        refuse("a closed free edge has no wall");
      }
      return wall;
    }
    occ::handle<Geom_Surface> surface;
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    const BRepAdaptor_Curve kind(edge);
    if (kind.GetType() == GeomAbs_Line) {
      if (!straight_over(edge, there)) {
        return {};
      }
      const gp_Lin line = kind.Line();
      surface = new Geom_Plane(line.Location(), line.Direction().Crossed(normal));
    } else {
      if (there.at[1] - there.at[0] <= Precision::PConfusion()) {
        refuse("nothing is left of an edge between two corners");
        return {};
      }
      there.edge = edge_between(moved(edge, face), there.vertex[0], there.at[0], there.vertex[1], there.at[1]);
      occ::handle<Geom_Surface>& shared = m_surfaces[m_edges.FindIndex(edge)];
      if (shared.IsNull()) {
        shared = extruded(kind, curve, normal);
      }
      surface = shared;
    }
    std::vector<TopoDS_Edge> bounds = {edge, there.edge};
    bounds.insert(bounds.end(), there.side[0].begin(), there.side[0].end());
    bounds.insert(bounds.end(), there.side[1].begin(), there.side[1].end());
    const TopoDS_Face wall = bounded(surface, bounds);
    if (wall.IsNull()) {
      refuse("a wall does not close");
    }
    return wall;
  }

  // The surface that the curve leaves moved along the normal; no closed one
  // closes within the edge.
  static occ::handle<Geom_Surface> extruded(const BRepAdaptor_Curve& kind, const occ::handle<Geom_Curve>& curve,
                                            const gp_Dir& normal) {
    if (kind.GetType() == GeomAbs_Circle) {
      const gp_Circ circle = kind.Circle();
      const gp_Pnt middle = kind.Value((kind.FirstParameter() + kind.LastParameter()) / 2);
      return new Geom_CylindricalSurface(gp_Ax3(circle.Location(), normal, gp_Dir(gp_Vec(middle, circle.Location()))),
                                         circle.Radius());
    }
    if (curve->IsPeriodic()) {
      return new Geom_SurfaceOfLinearExtrusion(
          new Geom_TrimmedCurve(curve, kind.FirstParameter(), kind.LastParameter()), normal);
    }
    return new Geom_SurfaceOfLinearExtrusion(curve, normal);
  }

  // The face's offset: its plane moved, within the offsets of its edges and
  // what the corners added.
  TopoDS_Face offset_of(const TopoDS_Face& face) {
    BRep_Builder builder;
    TopoDS_Face offset;
    const occ::handle<Geom_Surface> surface = new Geom_Plane(
        BRepAdaptor_Surface(face, false).Plane().Translated(gp_Vec(flat_normal(face)) * m_wall));
    builder.MakeFace(offset, surface, Precision::Confusion());
    for (TopoDS_Iterator w(face.Oriented(TopAbs_FORWARD)); w.More(); w.Next()) {
      if (w.Value().ShapeType() != TopAbs_WIRE) {
        continue;
      }
      std::vector<TopoDS_Edge> edges;
      Shapes corners;
      Shapes seen;
      for (TopoDS_Iterator e(w.Value()); e.More(); e.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(e.Value());
        if (seen.Contains(edge) || (edge.Orientation() != TopAbs_FORWARD && edge.Orientation() != TopAbs_REVERSED)) {
          refuse("a face lies on both sides of an edge");
          return {};
        }
        seen.Add(edge);
        edges.push_back(TopoDS::Edge(offset_at(edge).edge.Oriented(edge.Orientation())));
        for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
          corners.Add(v.Current());
        }
      }
      for (int i = 1; i <= corners.Extent(); ++i) {
        const auto added = m_added.find({m_faces.FindIndex(face), m_edges_of.FindIndex(corners.FindKey(i))});
        if (added != m_added.end()) {
          edges.insert(edges.end(), added->second.begin(), added->second.end());
        }
      }
      TopoDS_Wire wire;
      builder.MakeWire(wire);
      TopoDS_Edge next = edges.front();
      const TopoDS_Vertex start = TopExp::FirstVertex(next, true);
      TopoDS_Vertex at = TopExp::LastVertex(next, true);
      edges.erase(edges.begin());
      builder.Add(wire, next);
      while (!edges.empty()) {
        const auto found =
            std::find_if(edges.begin(), edges.end(), [&](const TopoDS_Edge& e) { return ends_at(e, at); });
        if (found == edges.end()) {
          break;
        }
        next = TopoDS::Edge(found->Oriented(end_at(*found, at) == 0 ? TopAbs_FORWARD : TopAbs_REVERSED));
        at = other_end(*found, at);
        edges.erase(found);
        builder.Add(wire, next);
      }
      if (!edges.empty() || !at.IsSame(start)) {
        refuse("a face's offset does not close");
        return {};
      }
      wire.Closed(true);
      wire.Orientation(w.Value().Orientation());
      builder.Add(offset, wire);
    }
    return offset;
  }

  double m_wall;
  WallSurfaces& m_surfaces;
  std::string& m_why;
  Shapes m_faces;
  Shapes m_edges;
  Users m_faces_of;
  Users m_edges_of; // the edges at each vertex
  std::vector<Over> m_over;
  std::map<std::pair<int, int>, std::vector<TopoDS_Edge>> m_added; // by the numbers of face and vertex
  std::vector<TopoDS_Face> m_ends;
};

} // namespace

std::vector<CreaseCrossing> crease_crossings(const TopoDS_Shape& sheet) {
  Users faces_of;
  Users edges_of;
  TopExp::MapShapesAndUniqueAncestors(sheet, TopAbs_EDGE, TopAbs_FACE, faces_of);
  TopExp::MapShapesAndUniqueAncestors(sheet, TopAbs_VERTEX, TopAbs_EDGE, edges_of);
  std::vector<CreaseCrossing> crossings;
  for (int i = 1; i <= edges_of.Extent(); ++i) {
    std::vector<TopoDS_Edge> free;
    std::vector<TopoDS_Edge> inner;
    for (const TopoDS_Shape& shape : edges_of(i)) {
      const TopoDS_Edge& edge = TopoDS::Edge(shape);
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const NCollection_List<TopoDS_Shape>& faces = faces_of.FindFromKey(edge);
      const bool seam = faces.Extent() == 1 && BRep_Tool::IsClosed(edge, TopoDS::Face(faces.First()));
      (faces.Extent() == 1 && !seam ? free : inner).push_back(edge);
    }
    if (free.size() != 2 || inner.size() != 1 || faces_of.FindFromKey(inner.front()).Extent() != 2) {
      continue;
    }
    if (std::optional<CreaseCrossing> crossing =
            crossing_at(TopoDS::Vertex(edges_of.FindKey(i)), free, inner.front(), faces_of)) {
      crossings.push_back(std::move(*crossing));
    }
  }
  return crossings;
}

bool crosses_obliquely(const std::vector<CreaseCrossing>& crossings) {
  return std::any_of(crossings.begin(), crossings.end(), [](const CreaseCrossing& c) { return !c.square; });
}

std::optional<CreaseEnds> with_crease_ends(const TopoDS_Shape& sheet, const TopoDS_Shape& solid, double wall,
                                           const std::vector<CreaseCrossing>& crossings, WallSurfaces& surfaces,
                                           std::string& why) {
  try {
    return Ends(sheet, solid, wall, surfaces).make(crossings, why);
  } catch (const Standard_Failure& failure) {
    why = std::string("the kernel: ") + failure.what();
    return std::nullopt;
  }
}

std::optional<JoinedSides> joined_sides(const SheetSide& front, const SheetSide& back, std::string& why) {
  try {
    return Joint(front, back, why).make();
  } catch (const Standard_Failure& failure) {
    why = std::string("the kernel: ") + failure.what();
    return std::nullopt;
  }
}

bool ends_creases_at_a_corner(const TopoDS_Shape& sheet) {
  Users faces_of;
  Users edges_of;
  TopExp::MapShapesAndUniqueAncestors(sheet, TopAbs_EDGE, TopAbs_FACE, faces_of);
  TopExp::MapShapesAndUniqueAncestors(sheet, TopAbs_VERTEX, TopAbs_EDGE, edges_of);
  for (int i = 1; i <= edges_of.Extent(); ++i) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(edges_of.FindKey(i));
    if (edges_of(i).Extent() < 4) {
      continue;
    }
    const Fan fan = fan_at(vertex, edges_of(i), faces_of);
    if (fan.edges.empty()) {
      continue;
    }
    bool sharp = true;
    for (std::size_t k = 1; k < fan.faces.size() && sharp; ++k) {
      const double at = BRep_Tool::Parameter(vertex, fan.edges[k]);
      const std::optional<gp_Dir> before = normal_at(fan.faces[k - 1], fan.edges[k], at);
      const std::optional<gp_Dir> after = normal_at(fan.faces[k], fan.edges[k], at);
      sharp = before && after && before->Angle(*after) >= kSharp;
    }
    const auto oblique = [&](std::size_t free, std::size_t crease) {
      const std::optional<gp_Dir> a = direction_at(fan.edges[free], vertex);
      const std::optional<gp_Dir> b = direction_at(fan.edges[crease], vertex);
      return a && b && std::abs(a->Dot(*b)) > kSquare;
    };
    if (sharp && (oblique(0, 1) || oblique(fan.edges.size() - 1, fan.edges.size() - 2))) {
      return true;
    }
  }
  return false;
}

std::optional<FlatWall> flat_wall(const TopoDS_Shape& sheet, double wall, WallSurfaces& surfaces, std::string& why) {
  try {
    return Flat(sheet, wall, surfaces, why).make();
  } catch (const Standard_Failure& failure) {
    why = std::string("the kernel: ") + failure.what();
    return std::nullopt;
  }
}

} // namespace mitcad::geometry::detail
