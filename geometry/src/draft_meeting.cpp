// SPDX-License-Identifier: MIT
#include "draft_meeting.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <limits>
#include <numeric>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepTools.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ElCLib.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax3.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "face_select.hpp"
#include "history.hpp"

namespace mitcad::geometry::detail {
namespace {

using Ancestors = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// mm: how far from the cap's plane, and from each other, the sides' meetings
// may lie and still be one meeting at the cap.
constexpr double kMeet = 1.0e-6;
// mm: a crossing of two edges of an outline by less is rounding.
constexpr double kCrossing = 1.0e-9;

constexpr const char* kNoMeeting =
    "draft failed; the drafted faces meet at the face opposite, and could not be carried on to where they meet";

// The points x with n . x = d, n a unit vector out of the material.
struct Plane {
  gp_XYZ n;
  double d = 0.0;
};

// A face that sides close over, its outline in order: edge i runs from
// corner i to corner i + 1 and has side i across it; lateral i leaves corner
// i between the sides i - 1 and i.
struct Cap {
  int face = -1;
  // A corner of the cap. The planes, points and heights below are taken from
  // it, for their digits.
  gp_XYZ origin;
  // The cap's normal, away from the laterals.
  gp_XYZ up;
  std::vector<int> edges;
  std::vector<int> sides;
  std::vector<int> laterals;
  std::vector<TopoDS_Vertex> corners;
  std::vector<Plane> planes; // the sides'
  // 1 where side i's outline runs along up x n, -1 where against it.
  std::vector<double> turns;
  // How far below the cap the sides hold nothing but the laterals.
  double depth = 0.0;
  // The cap has inner loops too.
  bool holed = false;
};

std::size_t before(std::size_t i, std::size_t count) { return (i + count - 1) % count; }

gp_XYZ point_of(const TopoDS_Vertex& vertex) { return BRep_Tool::Pnt(vertex).XYZ(); }

// The greatest height of the edge over `origin` along `up`.
double highest(const TopoDS_Edge& edge, const gp_XYZ& origin, const gp_XYZ& up) {
  if (BRepAdaptor_Curve(edge).GetType() == GeomAbs_Line) {
    double top = -std::numeric_limits<double>::infinity();
    for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
      top = std::max(top, up.Dot(point_of(TopoDS::Vertex(v.Current())) - origin));
    }
    return top;
  }
  gp_Trsf into_frame;
  into_frame.SetTransformation(gp_Ax3(gp_Pnt(origin), gp_Dir(up)));
  Bnd_Box box;
  BRepBndLib::AddOptimal(edge.Moved(TopLoc_Location(into_frame)), box, false, false);
  if (box.IsVoid()) {
    return std::numeric_limits<double>::infinity();
  }
  double xmin = 0.0, ymin = 0.0, zmin = 0.0, xmax = 0.0, ymax = 0.0, zmax = 0.0;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  return zmax;
}

// The face as a cap; none where it is no such face.
std::optional<Cap> cap_of(const Shape& body, int index, const Ancestors& vertex_edges) {
  const TopoDS_Face& face = body.face(index);
  const std::optional<gp_Pln> level = face_plane(face);
  if (!level) {
    return std::nullopt;
  }
  int loops = 0;
  for (TopoDS_Iterator w(face); w.More(); w.Next()) {
    if (w.Value().ShapeType() != TopAbs_WIRE) {
      return std::nullopt;
    }
    ++loops;
  }
  const TopoDS_Wire outline = BRepTools::OuterWire(face);
  if (outline.IsNull()) {
    return std::nullopt;
  }
  Cap cap;
  cap.face = index;
  cap.holed = loops > 1;
  std::size_t held = 0;
  for (TopoDS_Iterator e(outline); e.More(); e.Next()) {
    ++held;
  }
  for (BRepTools_WireExplorer e(outline, face); e.More(); e.Next()) {
    cap.edges.push_back(body.edge_index(e.Current()));
  }
  const std::size_t count = cap.edges.size();
  if (count < 3 || count != held) {
    return std::nullopt;
  }
  // The corners and the sides.
  for (std::size_t i = 0; i < count; ++i) {
    const int edge = cap.edges[i];
    const int last = cap.edges[before(i, count)];
    TopoDS_Vertex corner;
    if (edge < 0 || last < 0 || BRepAdaptor_Curve(body.edge(edge)).GetType() != GeomAbs_Line ||
        !TopExp::CommonVertex(body.edge(last), body.edge(edge), corner)) {
      return std::nullopt;
    }
    cap.corners.push_back(corner);
    const std::array<int, 2> at = body.edge_faces(edge);
    const int side = at[0] == index ? at[1] : at[0];
    if (side < 0 || side == index || (at[0] != index && at[1] != index)) {
      return std::nullopt;
    }
    cap.sides.push_back(side);
  }
  cap.origin = point_of(cap.corners.front());
  for (const int side : cap.sides) {
    const std::optional<gp_Pln> plane = face_plane(body.face(side));
    if (!plane) {
      return std::nullopt;
    }
    const gp_XYZ n = plane->Axis().Direction().XYZ();
    cap.planes.push_back({n, n.Dot(plane->Location().XYZ() - cap.origin)});
  }
  // The laterals, all to one side of the cap.
  const gp_XYZ normal = level->Axis().Direction().XYZ();
  double away = 0.0;
  cap.depth = std::numeric_limits<double>::infinity();
  for (std::size_t i = 0; i < count; ++i) {
    const NCollection_List<TopoDS_Shape>* around = vertex_edges.Seek(cap.corners[i]);
    if (around == nullptr || around->Extent() != 3) {
      return std::nullopt;
    }
    int lateral = -1;
    for (const TopoDS_Shape& edge : *around) {
      const int e = body.edge_index(edge);
      if (e != cap.edges[i] && e != cap.edges[before(i, count)]) {
        lateral = e;
      }
    }
    if (lateral < 0 || BRepAdaptor_Curve(body.edge(lateral)).GetType() != GeomAbs_Line) {
      return std::nullopt;
    }
    const std::array<int, 2> at = body.edge_faces(lateral);
    const int one = cap.sides[before(i, count)];
    const int other = cap.sides[i];
    if (one == other || !((at[0] == one && at[1] == other) || (at[0] == other && at[1] == one))) {
      return std::nullopt;
    }
    cap.laterals.push_back(lateral);
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(body.edge(lateral), first, last);
    if (first.IsNull() || last.IsNull() || first.IsSame(last)) {
      return std::nullopt;
    }
    const TopoDS_Vertex& beyond = first.IsSame(cap.corners[i]) ? last : first;
    const double height = normal.Dot(point_of(beyond) - point_of(cap.corners[i]));
    if (std::abs(height) <= 4.0 * kMeet || height * away < 0.0) {
      return std::nullopt;
    }
    away = height;
    cap.depth = std::min(cap.depth, std::abs(height));
  }
  cap.up = away > 0.0 ? normal.Reversed() : normal;
  // What else the sides hold: their other edges, holes in them.
  std::set<int> own(cap.edges.begin(), cap.edges.end());
  own.insert(cap.laterals.begin(), cap.laterals.end());
  for (const int side : std::set<int>(cap.sides.begin(), cap.sides.end())) {
    for (TopExp_Explorer e(body.face(side), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (own.count(body.edge_index(edge)) == 0 && !BRep_Tool::Degenerated(edge)) {
        cap.depth = std::min(cap.depth, -highest(edge, cap.origin, cap.up));
      }
    }
  }
  if (!(cap.depth > 4.0 * kMeet)) {
    return std::nullopt;
  }
  for (std::size_t i = 0; i < count; ++i) {
    const gp_XYZ run = point_of(cap.corners[(i + 1) % count]) - point_of(cap.corners[i]);
    cap.turns.push_back(run.Dot(cap.up.Crossed(cap.planes[i].n)) < 0.0 ? -1.0 : 1.0);
  }
  return cap;
}

// The side's plane turned about its line in `hinge` until its normal n makes
// n . pull = sin(angle), as the kernel's draft turns it; none where it has
// no such line or cannot lean so far about it.
std::optional<Plane> turned(const Plane& side, const gp_Pln& hinge, const gp_XYZ& origin, const gp_XYZ& pull,
                            double angle) {
  const gp_XYZ h = hinge.Axis().Direction().XYZ();
  const double at = h.Dot(hinge.Location().XYZ() - origin);
  gp_XYZ line = side.n.Crossed(h);
  const double across = line.SquareModulus();
  if (across < 1.0e-18) {
    return std::nullopt;
  }
  // The line's point nearest the origin.
  const gp_XYZ point = (h.Crossed(line) * side.d + line.Crossed(side.n) * at) / across;
  line /= std::sqrt(across);
  gp_XYZ leaning = pull - line * line.Dot(pull);
  const double length = leaning.Modulus();
  if (length < 1.0e-9) {
    return std::nullopt;
  }
  leaning /= length;
  const double sine = std::sin(angle) / length;
  if (std::abs(sine) >= 1.0) {
    return std::nullopt;
  }
  const gp_XYZ aside = line.Crossed(leaning) * std::sqrt((1.0 - sine) * (1.0 + sine));
  const gp_XYZ one = leaning * sine + aside;
  const gp_XYZ other = leaning * sine - aside;
  const gp_XYZ n = one.Dot(side.n) >= other.Dot(side.n) ? one : other;
  return Plane{n, n.Dot(point)};
}

// The cap's sides as the draft tilts them.
std::optional<std::vector<Plane>> tilted_sides(const Cap& cap, const DraftHinges& hinges, const gp_Dir& pull,
                                               double angle) {
  std::vector<Plane> sides = cap.planes;
  for (std::size_t i = 0; i < sides.size(); ++i) {
    const auto hinge = hinges.find(cap.sides[i]);
    if (hinge == hinges.end()) {
      continue;
    }
    const std::optional<Plane> plane = turned(sides[i], hinge->second, cap.origin, pull.XYZ(), angle);
    if (!plane) {
      return std::nullopt;
    }
    sides[i] = *plane;
  }
  return sides;
}

// Where a corner of the outline lies in the cap's plane, and how it moves
// for each mm that plane is raised.
struct Corner {
  gp_XYZ at;
  gp_XYZ move;
};

std::optional<std::vector<Corner>> corners_of(const Cap& cap, const std::vector<Plane>& sides) {
  std::vector<Corner> corners;
  for (std::size_t i = 0; i < sides.size(); ++i) {
    const Plane& a = sides[before(i, sides.size())];
    const Plane& b = sides[i];
    const gp_XYZ line = a.n.Crossed(b.n);
    const double rise = cap.up.Dot(line);
    if (std::abs(rise) < 1.0e-9) {
      return std::nullopt;
    }
    corners.push_back({(b.n.Crossed(cap.up) * a.d + cap.up.Crossed(a.n) * b.d) / rise, line / rise});
  }
  return corners;
}

// Whether the segments a-b and c-d of the outline cross, beyond rounding.
bool cross(const gp_XYZ& up, const gp_XYZ& a, const gp_XYZ& b, const gp_XYZ& c, const gp_XYZ& d) {
  // 1 and -1 for the sides of the line through p and q, 0 on it.
  const auto side = [&up](const gp_XYZ& p, const gp_XYZ& q, const gp_XYZ& x) {
    const gp_XYZ run = q - p;
    const double area = up.Dot(run.Crossed(x - p));
    return std::abs(area) <= kCrossing * run.Modulus() ? 0 : (area > 0.0 ? 1 : -1);
  };
  return side(a, b, c) * side(a, b, d) < 0 && side(c, d, a) * side(c, d, b) < 0;
}

// Whether the sides still leave an outline `height` above the cap (below it
// where negative): every edge of it running its own way, no two crossing.
bool open_at(const Cap& cap, const std::vector<Plane>& sides, double height) {
  const std::optional<std::vector<Corner>> corners = corners_of(cap, sides);
  if (!corners) {
    return false;
  }
  const std::size_t count = corners->size();
  std::vector<gp_XYZ> points;
  for (const Corner& corner : *corners) {
    points.push_back(corner.at + corner.move * height);
  }
  for (std::size_t i = 0; i < count; ++i) {
    const gp_XYZ along = cap.up.Crossed(sides[i].n) * cap.turns[i];
    if (!((points[(i + 1) % count] - points[i]).Dot(along) > 0.0)) {
      return false;
    }
  }
  for (std::size_t i = 0; i < count; ++i) {
    for (std::size_t j = i + 2; j < count; ++j) {
      if ((j + 1) % count != i &&
          cross(cap.up, points[i], points[i + 1], points[j], points[(j + 1) % count])) {
        return false;
      }
    }
  }
  return true;
}

// Where the sides close over the cap: nothing of its outline is left.
struct Meeting {
  // Each point where they do, from the cap's origin.
  std::vector<gp_XYZ> places;
  // The place each corner of the outline goes to.
  std::vector<int> corner;
  // The places each edge of the outline runs through, from its start to its
  // end: one for an edge that shrinks to a point, else the ridge's.
  std::vector<std::vector<int>> through;
  // How far the sides' own lines lie from the places.
  double off = 0.0;
};

// The meeting of the sides `height` above the cap, within `tolerance`. The
// outline there is folded onto itself: corners that coincide are one place,
// and each stretch of an edge between two places is run once each way, by
// the two sides that make the ridge there. The meeting's own height is the
// one that brings those corners and edges nearest together (they move
// straight as the plane is raised): with an angle off in its last digits the
// sides meet that far from the cap.
std::optional<Meeting> meeting_at(const Cap& cap, const std::vector<Plane>& sides, double height, double tolerance) {
  const std::optional<std::vector<Corner>> corners = corners_of(cap, sides);
  if (!corners) {
    return std::nullopt;
  }
  const std::size_t count = corners->size();
  std::vector<gp_XYZ> points;
  double fastest = 0.0;
  for (const Corner& corner : *corners) {
    points.push_back(corner.at + corner.move * height);
    fastest = std::max(fastest, corner.move.Modulus());
  }
  // What two corners' distance may be here that is none at the meeting.
  const double reach = tolerance * (1.0 + 2.0 * fastest);

  std::vector<std::size_t> group(count);
  std::iota(group.begin(), group.end(), std::size_t{0});
  for (std::size_t i = 0; i < count; ++i) {
    for (std::size_t j = i + 1; j < count; ++j) {
      if (group[i] != group[j] && (points[i] - points[j]).Modulus() <= reach) {
        // (Copies: the group changes under them.)
        const std::size_t joined = group[i];
        const std::size_t taken = group[j];
        std::replace(group.begin(), group.end(), taken, joined);
      }
    }
  }
  Meeting meeting;
  std::vector<std::size_t> first; // a corner of each place
  for (std::size_t i = 0; i < count; ++i) {
    std::size_t place = 0;
    while (place < first.size() && group[first[place]] != group[i]) {
      ++place;
    }
    if (place == first.size()) {
      first.push_back(i);
    }
    meeting.corner.push_back(static_cast<int>(place));
  }
  if (first.size() == count) {
    return std::nullopt;
  }

  // What is nothing at the meeting: a distance and how it grows with height.
  std::vector<std::pair<gp_XYZ, gp_XYZ>> gaps;
  for (std::size_t i = 0; i < count; ++i) {
    const std::size_t of = first[static_cast<std::size_t>(meeting.corner[i])];
    if (of != i) {
      gaps.emplace_back(points[i] - points[of], (*corners)[i].move - (*corners)[of].move);
    }
  }
  std::map<std::pair<int, int>, int> runs;
  for (std::size_t i = 0; i < count; ++i) {
    const int from = meeting.corner[i];
    const int to = meeting.corner[(i + 1) % count];
    std::vector<int> through{from};
    if (from != to) {
      const std::size_t start = first[static_cast<std::size_t>(from)];
      const gp_XYZ run = points[first[static_cast<std::size_t>(to)]] - points[start];
      const double length = run.Modulus();
      const gp_XYZ along = run / length;
      std::vector<std::pair<double, int>> between;
      for (std::size_t place = 0; place < first.size(); ++place) {
        const int p = static_cast<int>(place);
        const gp_XYZ to_place = points[first[place]] - points[start];
        const double at = to_place.Dot(along);
        const gp_XYZ aside = to_place - along * at;
        if (p == from || p == to || at <= 0.0 || at >= length || aside.Modulus() > reach) {
          continue;
        }
        between.emplace_back(at, p);
        const gp_XYZ move = (*corners)[first[place]].move - (*corners)[start].move;
        gaps.emplace_back(aside, move - along * move.Dot(along));
      }
      std::sort(between.begin(), between.end());
      for (const auto& place : between) {
        through.push_back(place.second);
      }
      through.push_back(to);
      for (std::size_t k = 1; k < through.size(); ++k) {
        ++runs[{through[k - 1], through[k]}];
      }
    }
    meeting.through.push_back(std::move(through));
  }
  for (const auto& run : runs) {
    const auto back = runs.find({run.first.second, run.first.first});
    if (run.second != 1 || back == runs.end() || back->second != 1) {
      return std::nullopt;
    }
  }

  double against = 0.0;
  double speed = 0.0;
  for (const auto& gap : gaps) {
    against += gap.first.Dot(gap.second);
    speed += gap.second.SquareModulus();
  }
  if (speed < 1.0e-18) {
    return std::nullopt;
  }
  const double shift = -against / speed;
  if (std::abs(shift) > tolerance) {
    return std::nullopt;
  }
  for (const auto& gap : gaps) {
    meeting.off = std::max(meeting.off, (gap.first + gap.second * shift).Modulus());
  }
  if (meeting.off > tolerance) {
    return std::nullopt;
  }
  std::vector<int> shared(first.size(), 0);
  meeting.places.assign(first.size(), gp_XYZ(0.0, 0.0, 0.0));
  for (std::size_t i = 0; i < count; ++i) {
    const auto place = static_cast<std::size_t>(meeting.corner[i]);
    meeting.places[place] += points[i] + (*corners)[i].move * shift;
    ++shared[place];
  }
  for (std::size_t place = 0; place < shared.size(); ++place) {
    meeting.places[place] /= shared[place];
  }
  return meeting;
}

TopoDS_Vertex vertex_at(const gp_XYZ& point, double tolerance) {
  TopoDS_Vertex vertex;
  BRep_Builder().MakeVertex(vertex, gp_Pnt(point), tolerance);
  return vertex;
}

// The edge along `line` from one vertex to the other.
TopoDS_Edge edge_along(gp_Lin line, const TopoDS_Vertex& from, const TopoDS_Vertex& to, double tolerance) {
  if (ElCLib::Parameter(line, BRep_Tool::Pnt(from)) > ElCLib::Parameter(line, BRep_Tool::Pnt(to))) {
    line.Reverse();
  }
  const double start = ElCLib::Parameter(line, BRep_Tool::Pnt(from));
  const double end = ElCLib::Parameter(line, BRep_Tool::Pnt(to));
  if (!(end - start > Precision::Confusion())) {
    throw std::runtime_error(kNoMeeting);
  }
  BRep_Builder builder;
  TopoDS_Edge edge;
  const occ::handle<Geom_Line> curve = new Geom_Line(line);
  builder.MakeEdge(edge, curve, tolerance);
  builder.Add(edge, from.Oriented(TopAbs_FORWARD));
  builder.Add(edge, to.Oriented(TopAbs_REVERSED));
  builder.Range(edge, start, end);
  return edge;
}

TopoDS_Edge edge_between(const TopoDS_Vertex& from, const TopoDS_Vertex& to, double tolerance) {
  const gp_Vec run(BRep_Tool::Pnt(from), BRep_Tool::Pnt(to));
  if (!(run.Magnitude() > Precision::Confusion())) {
    throw std::runtime_error(kNoMeeting);
  }
  return edge_along(gp_Lin(BRep_Tool::Pnt(from), gp_Dir(run)), from, to, tolerance);
}

TopoDS_Edge forward(const TopoDS_Edge& edge) { return TopoDS::Edge(edge.Oriented(TopAbs_FORWARD)); }

// Whether the cap's edge i, as it is stored, starts at corner i.
bool starts_at_corner(const Shape& body, const Cap& cap, std::size_t i) {
  return TopExp::FirstVertex(forward(body.edge(cap.edges[i]))).IsSame(cap.corners[i]);
}

// Has the cap's laterals end at `ends` (one for each corner) instead.
void move_laterals(BRepTools_ReShape& reshape, const Shape& body, const Cap& cap,
                   const std::vector<TopoDS_Vertex>& ends) {
  for (std::size_t i = 0; i < cap.laterals.size(); ++i) {
    const TopoDS_Edge lateral = forward(body.edge(cap.laterals[i]));
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(lateral, first, last);
    const gp_Lin line = BRepAdaptor_Curve(lateral).Line();
    const double own = BRep_Tool::Tolerance(lateral);
    reshape.Replace(lateral, first.IsSame(cap.corners[i]) ? edge_along(line, ends[i], last, own)
                                                          : edge_along(line, first, ends[i], own));
  }
}

// The body after the changes, its faces under their names and `mark` on the
// face `marked`; `images`: the body's faces in it, -1 for one taken away.
ShapePtr reshaped(BRepTools_ReShape& reshape, const Shape& body, const TopoDS_Shape& marked, const std::string& mark,
                  std::vector<int>& images) {
  const TopoDS_Shape result = reshape.Apply(body.occt());
  if (result.IsNull()) {
    throw std::runtime_error(kNoMeeting);
  }
  FaceNamer namer(result);
  std::vector<TopoDS_Shape> faces;
  for (int i = 0; i < body.face_count(); ++i) {
    faces.push_back(reshape.Value(body.face(i)));
    if (faces.back().IsNull() || !namer.contains(faces.back())) {
      continue;
    }
    for (const std::string& name : body.face_names(i)) {
      namer.add(faces.back(), name);
    }
  }
  if (!marked.IsNull()) {
    namer.add(marked, mark);
  }
  const ShapePtr shape = namer.shape();
  images.clear();
  for (const TopoDS_Shape& face : faces) {
    images.push_back(face.IsNull() ? -1 : shape->face_index(face));
  }
  return shape;
}

// The body with the cap lowered halfway to what else its sides hold, along
// the sides as they are; the lowered cap also has the name `mark`.
ShapePtr lowered(const Shape& body, const Cap& cap, const std::string& mark, std::vector<int>& images) {
  const double height = -cap.depth / 2.0;
  const std::size_t count = cap.edges.size();
  double tolerance = std::max(Precision::Confusion(), BRep_Tool::Tolerance(body.face(cap.face)));
  for (std::size_t i = 0; i < count; ++i) {
    tolerance = std::max({tolerance, BRep_Tool::Tolerance(body.edge(cap.edges[i])),
                          BRep_Tool::Tolerance(body.edge(cap.laterals[i]))});
  }
  std::vector<TopoDS_Vertex> ends;
  for (std::size_t i = 0; i < count; ++i) {
    const gp_Lin line = BRepAdaptor_Curve(body.edge(cap.laterals[i])).Line();
    const gp_XYZ along = line.Direction().XYZ();
    const double run = (height - cap.up.Dot(line.Location().XYZ() - cap.origin)) / cap.up.Dot(along);
    ends.push_back(vertex_at(line.Location().XYZ() + along * run, tolerance));
  }
  const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
  move_laterals(*reshape, body, cap, ends);
  std::map<int, TopoDS_Edge> edges;
  for (std::size_t i = 0; i < count; ++i) {
    const TopoDS_Vertex& next = ends[(i + 1) % count];
    const TopoDS_Edge edge = starts_at_corner(body, cap, i) ? edge_between(ends[i], next, tolerance)
                                                            : edge_between(next, ends[i], tolerance);
    reshape->Replace(forward(body.edge(cap.edges[i])), edge);
    edges.emplace(cap.edges[i], edge);
  }
  // The cap on its plane moved down, its outline of the new edges.
  const TopoDS_Face& old = body.face(cap.face);
  const gp_Pln plane =
      BRepAdaptor_Surface(old, false).Plane().Translated(gp_Vec(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(cap.up * height)));
  BRep_Builder builder;
  TopoDS_Face face;
  const occ::handle<Geom_Plane> surface = new Geom_Plane(plane);
  builder.MakeFace(face, surface, BRep_Tool::Tolerance(old));
  for (TopoDS_Iterator w(old.Oriented(TopAbs_FORWARD)); w.More(); w.Next()) {
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    for (TopoDS_Iterator e(w.Value().Oriented(TopAbs_FORWARD)); e.More(); e.Next()) {
      const auto edge = edges.find(body.edge_index(e.Value()));
      if (edge == edges.end()) {
        throw std::runtime_error(kNoMeeting);
      }
      builder.Add(wire, edge->second.Oriented(e.Value().Orientation()));
    }
    wire.Closed(true);
    builder.Add(face, wire.Oriented(w.Value().Orientation()));
  }
  face.Orientation(old.Orientation());
  reshape->Replace(old, face);
  return reshaped(*reshape, body, face, mark, images);
}

// The body with the cap taken away and its sides carried on to their
// meeting.
ShapePtr closed_over(const Shape& body, const Cap& cap, const Meeting& meeting) {
  // The places lie on the sides' planes and on the laterals' lines as near
  // as those meet.
  double off = meeting.off;
  double widest = Precision::Confusion();
  for (std::size_t i = 0; i < cap.laterals.size(); ++i) {
    const gp_XYZ place = meeting.places[static_cast<std::size_t>(meeting.corner[i])] + cap.origin;
    off = std::max(off, BRepAdaptor_Curve(body.edge(cap.laterals[i])).Line().Distance(gp_Pnt(place)));
    widest = std::max(widest, BRep_Tool::Tolerance(body.edge(cap.laterals[i])));
  }
  if (off > 10.0 * kMeet) {
    throw std::runtime_error(kNoMeeting);
  }
  const double tolerance = std::max(widest, 2.0 * off);
  std::vector<TopoDS_Vertex> places;
  for (const gp_XYZ& place : meeting.places) {
    places.push_back(vertex_at(place + cap.origin, tolerance));
  }
  std::vector<TopoDS_Vertex> ends;
  for (const int place : meeting.corner) {
    ends.push_back(places[static_cast<std::size_t>(place)]);
  }
  const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
  move_laterals(*reshape, body, cap, ends);
  // The ridge's edges, each shared by the two sides that run along it.
  std::map<std::pair<int, int>, TopoDS_Edge> ridge;
  BRep_Builder builder;
  for (std::size_t i = 0; i < cap.edges.size(); ++i) {
    std::vector<int> through = meeting.through[i];
    if (!starts_at_corner(body, cap, i)) {
      std::reverse(through.begin(), through.end());
    }
    std::vector<TopoDS_Edge> pieces;
    for (std::size_t k = 1; k < through.size(); ++k) {
      const int from = std::min(through[k - 1], through[k]);
      const int to = std::max(through[k - 1], through[k]);
      TopoDS_Edge& edge = ridge[{from, to}];
      if (edge.IsNull()) {
        edge = edge_between(places[static_cast<std::size_t>(from)], places[static_cast<std::size_t>(to)], tolerance);
      }
      pieces.push_back(TopoDS::Edge(edge.Oriented(from == through[k - 1] ? TopAbs_FORWARD : TopAbs_REVERSED)));
    }
    const TopoDS_Edge old = forward(body.edge(cap.edges[i]));
    if (pieces.empty()) {
      reshape->Remove(old);
    } else if (pieces.size() == 1) {
      reshape->Replace(old, pieces.front());
    } else {
      TopoDS_Compound run;
      builder.MakeCompound(run);
      for (const TopoDS_Edge& piece : pieces) {
        builder.Add(run, piece);
      }
      reshape->Replace(old, run);
    }
  }
  reshape->Remove(body.face(cap.face));
  std::vector<int> images;
  return reshaped(*reshape, body, TopoDS_Shape(), std::string(), images);
}

Ancestors edges_at_vertices(const Shape& body) {
  Ancestors edges;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges);
  return edges;
}

// The faces that stay beside the tilted ones, those of them that are caps.
std::vector<Cap> caps_beside(const Shape& body, const DraftHinges& hinges) {
  std::set<int> beside;
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> at = body.edge_faces(e);
    if (at[0] < 0 || at[1] < 0 || (hinges.count(at[0]) > 0) == (hinges.count(at[1]) > 0)) {
      continue;
    }
    beside.insert(hinges.count(at[0]) > 0 ? at[1] : at[0]);
  }
  std::vector<Cap> caps;
  if (beside.empty()) {
    return caps;
  }
  const Ancestors vertex_edges = edges_at_vertices(body);
  for (const int face : beside) {
    if (std::optional<Cap> cap = cap_of(body, face, vertex_edges)) {
      caps.push_back(std::move(*cap));
    }
  }
  return caps;
}

// The degrees of an angle rounded down to what a person types: a
// ten-thousandth. `itself`: the angle fits too, not only smaller ones.
double rounded_down(double angle, bool itself) {
  constexpr double kSteps = 1.0e4;
  // (A whole number of steps to rounding is that number.)
  constexpr double kRounding = 1.0e-5;
  const double steps = std::abs(angle) * 180.0 / 3.14159265358979323846 * kSteps;
  return (itself ? std::floor(steps + kRounding) : std::ceil(steps - kRounding) - 1.0) / kSteps;
}

} // namespace

DraftHinges draft_hinges(const Shape& body, const std::vector<int>& faces, const std::vector<gp_Pln>& neutrals) {
  Ancestors edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  DraftHinges hinges;
  for (std::size_t i = 0; i < faces.size(); ++i) {
    if (hinges.count(faces[i]) > 0) {
      continue;
    }
    for (const int face : tangent_closure(body, {faces[i]}, edge_faces)) {
      hinges.emplace(face, neutrals[i]);
    }
  }
  return hinges;
}

std::optional<ShapePtr> draft_to_meeting(const Shape& body, const std::vector<int>& faces, const DraftHinges& hinges,
                                         const gp_Dir& pull, double angle, const DraftOf& draft) {
  std::vector<int> closing;
  for (const Cap& cap : caps_beside(body, hinges)) {
    if (cap.holed) {
      continue;
    }
    const std::optional<std::vector<Plane>> sides = tilted_sides(cap, hinges, pull, angle);
    if (sides && open_at(cap, *sides, -cap.depth / 2.0) && meeting_at(cap, *sides, 0.0, kMeet)) {
      closing.push_back(cap.face);
    }
  }
  if (closing.empty()) {
    return std::nullopt;
  }
  // The body with those faces lowered, each found again after the draft by a
  // name of its own, which goes with it.
  std::vector<int> own = faces;
  std::vector<std::string> marks;
  std::vector<double> raised;
  ShapePtr low;
  for (std::size_t k = 0; k < closing.size(); ++k) {
    const Shape& from = low ? *low : body;
    const std::optional<Cap> cap = cap_of(from, closing[k], edges_at_vertices(from));
    if (!cap) {
      throw std::runtime_error(kNoMeeting);
    }
    marks.push_back("closing:" + std::to_string(k));
    raised.push_back(cap->depth / 2.0);
    std::vector<int> images;
    low = lowered(from, *cap, marks.back(), images);
    for (std::vector<int>* const indices : {&own, &closing}) {
      for (int& face : *indices) {
        face = images[static_cast<std::size_t>(face)];
        if (face < 0) {
          throw std::runtime_error(kNoMeeting);
        }
      }
    }
  }
  ShapePtr made = draft(*low, own);
  for (std::size_t k = 0; k < marks.size(); ++k) {
    int face = -1;
    for (int i = 0; i < made->face_count() && face < 0; ++i) {
      const NameList& names = made->face_names(i);
      if (std::find(names.begin(), names.end(), marks[k]) != names.end()) {
        face = i;
      }
    }
    const std::optional<Cap> cap =
        face < 0 ? std::nullopt : cap_of(*made, face, edges_at_vertices(*made));
    // (Twice the distance: the kernel's planes round otherwise than those the
    // meeting was found with.)
    const std::optional<Meeting> meeting =
        cap ? meeting_at(*cap, cap->planes, raised[k], 2.0 * kMeet) : std::nullopt;
    if (!meeting) {
      throw std::runtime_error(kNoMeeting);
    }
    made = closed_over(*made, *cap, *meeting);
  }
  return made;
}

std::optional<SidesMeetTooSoon> sides_meet_too_soon(const Shape& body, const DraftHinges& hinges, const gp_Dir& pull,
                                                    double angle) {
  std::optional<SidesMeetTooSoon> worst;
  double least = std::numeric_limits<double>::infinity();
  bool closes = false;
  for (const Cap& cap : caps_beside(body, hinges)) {
    const auto open = [&](double share) {
      const std::optional<std::vector<Plane>> sides = tilted_sides(cap, hinges, pull, angle * share);
      return sides && open_at(cap, *sides, 0.0);
    };
    const std::optional<std::vector<Plane>> asked = tilted_sides(cap, hinges, pull, angle);
    if (!asked || open_at(cap, *asked, 0.0) || meeting_at(cap, *asked, 0.0, kMeet)) {
      continue;
    }
    // The share of the angle where the outline closes, between one that
    // leaves it open and one that does not. (A face whose outline is lost at
    // any angle is not what this angle is too steep for.)
    constexpr double kSmall = 1.0e-3;
    if (!open(kSmall)) {
      continue;
    }
    double fits = kSmall;
    double fails = 1.0;
    for (int step = 0; step < 60; ++step) {
      const double middle = (fits + fails) / 2.0;
      (open(middle) ? fits : fails) = middle;
    }
    const std::optional<std::vector<Plane>> sides = tilted_sides(cap, hinges, pull, angle * fits);
    const bool whole = sides && meeting_at(cap, *sides, 0.0, kMeet);
    // Two faces that allow the same angle: the one that vanishes at it.
    const bool alike = std::abs(fits - least) <= 1.0e-9;
    if (alike ? closes || !whole : fits > least) {
      continue;
    }
    least = fits;
    closes = whole;
    const double largest = rounded_down(angle * fits, whole && !cap.holed);
    worst = SidesMeetTooSoon{cap.face, largest > 0.0 ? std::optional<double>(largest) : std::nullopt};
  }
  return worst;
}

} // namespace mitcad::geometry::detail
