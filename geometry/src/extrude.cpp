// SPDX-License-Identifier: MIT
#include "mitcad/geometry/extrude.hpp"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <memory>
#include <new>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_GTransform.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Builder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_CurveType.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_GTrsf.hxx>
#include <gp_Mat.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "canonical.hpp"
#include "face_join.hpp"
#include "history.hpp"
#include "mirrored_side.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/query.hpp"
#include "profile_fill.hpp"
#include "sweep.hpp"
#include "touching_profiles.hpp"
#include "union_groups.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

ShapePtr prism(const ExtrudeSpec& spec, const Frame& frame, const Region& region) {
  const ProfileFace profile = make_profile(frame, region);
  BRepPrimAPI_MakePrism maker(profile.face, gp_Vec(spec.direction) * (spec.end - spec.start));
  maker.Build();
  if (!maker.IsDone()) {
    throw std::runtime_error(placed_error("the extrusion of a profile failed", "the extrusion of " + region.name + " failed"));
  }
  detail::FaceNamer namer(maker.Shape());
  for (const auto& [edge, segment] : profile.edges) {
    namer.generated(maker, edge, face_name(spec.feature, "side", segment));
  }
  namer.add(maker.FirstShape(), face_name(spec.feature, "start", region.name));
  namer.add(maker.LastShape(), face_name(spec.feature, "end", region.name));
  namer.finish();
  return namer.shape();
}

} // namespace

namespace {

// Whether MITCAD_BOOLEAN_TRACE asks for the phases of an extrusion on
// standard error, as the booleans' phases (boolean.cpp's tracing): its
// parts made, their grouping, their fuse, the check of the result and the
// join of sides on one surface (mitcad#5889: the outline set of a dense
// nested drawing raised onto a plate took minutes, and the evaluation's
// time alone did not say in which phase).
bool extrude_tracing() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_BOOLEAN_TRACE") != 0 || value == nullptr) {
      return false;
    }
    std::free(value);
    return true;
#else
    return std::getenv("MITCAD_BOOLEAN_TRACE") != nullptr;
#endif
  }();
  return on;
}

// One line of an extrusion's phases ("extrude-trace: parts=… total=…
// parts=s grouping=s …"), written when it ends.
class PhaseLine {
public:
  PhaseLine() : m_start(std::chrono::steady_clock::now()), m_last(m_start) {}
  void mark(const char* phase) {
    const auto now = std::chrono::steady_clock::now();
    m_line += " " + std::string(phase) + "=" + std::to_string(std::chrono::duration<double>(now - m_last).count());
    m_last = now;
  }
  void note(const std::string& text) { m_line += " " + text; }
  ~PhaseLine() {
    const double total = std::chrono::duration<double>(std::chrono::steady_clock::now() - m_start).count();
    std::fprintf(stderr, "extrude-trace: total=%f%s\n", total, m_line.c_str());
  }
  PhaseLine(const PhaseLine&) = delete;
  PhaseLine& operator=(const PhaseLine&) = delete;

private:
  std::string m_line;
  std::chrono::steady_clock::time_point m_start;
  std::chrono::steady_clock::time_point m_last;
};

// Below 90 degrees by a margin; steeper tapers fold the sides over. 85
// degrees itself is allowed (radians, with rounding).
constexpr double kMaxTaper = 85.0 * 3.14159265358979323846 / 180.0 + 1.0e-9;

// One side's distance is > 0; one of two sides may be negative (mitcad#765:
// it ends on the other side's side), never zero.
void check_side(const ExtrudeSide& side, bool two) {
  if (!side.target) {
    if (two) {
      detail::require_finite("extrude distance", side.distance);
      if (side.distance == 0.0) {
        throw std::invalid_argument("extrude distance must not be zero");
      }
    } else {
      detail::require_positive("extrude distance", side.distance);
    }
  }
  detail::require_finite("taper angle", side.taper);
  if (std::abs(side.taper) > kMaxTaper) {
    throw std::invalid_argument("the taper angle must be between -85 and 85 degrees");
  }
  // Each wall's own angle (Taper Edges, mitcad#3910), as the side's.
  if (side.walls) {
    for (const WallTaper& wall : *side.walls) {
      detail::require_finite("taper angle", wall.taper);
      if (std::abs(wall.taper) > kMaxTaper) {
        throw std::invalid_argument("the taper angle must be between -85 and 85 degrees");
      }
    }
  }
}

// The walls of a side leaned one by one (mitcad#3910); null for all walls
// by the side's taper.
const WallTapers* walls_of(const ExtrudeSide& side) {
  return side.walls ? &*side.walls : nullptr;
}

bool same_wall(const std::optional<ThinWall>& a, const std::optional<ThinWall>& b) {
  if (a.has_value() != b.has_value()) {
    return false;
  }
  return !a || (a->location == b->location && a->thickness == b->thickness &&
                 a->thickness2 == b->thickness2);
}


std::vector<detail::SweepFace> profile_faces(const ExtrudeFeatureSpec& spec, const ExtrudeSide& side,
                                             bool merge) {
  if (side.thin) {
    std::vector<detail::SweepFace> faces = detail::wall_faces(spec.feature, spec.frame, spec.regions, *side.thin);
    for (detail::SweepFace& face :
         detail::chain_wall_faces(spec.feature, spec.frame, spec.chains, spec.chain_keys, *side.thin)) {
      faces.push_back(std::move(face));
    }
    return faces;
  }
  // Touching profiles to be one face (a taper): merged as faces, which also
  // joins the edges that continue each other.
  if (merge) {
    return detail::merged(detail::region_faces(spec.feature, spec.frame, spec.regions));
  }
  // Regions that fill others' holes swept as one face (mitcad#6080), its caps
  // named after all of them, as the fuse of their solids names them.
  const detail::FilledRegions filled = detail::filled_regions(spec.regions);
  std::vector<detail::SweepFace> faces = detail::region_faces(spec.feature, spec.frame, filled.regions);
  if (!filled.names.empty()) {
    for (detail::SweepFace& face : faces) {
      NameList names;
      for (const std::string& region : face.regions) {
        const auto all = filled.names.find(region);
        if (all == filled.names.end()) {
          names.push_back(region);
        } else {
          names.insert(names.end(), all->second.begin(), all->second.end());
        }
      }
      face.regions = std::move(names);
    }
  }
  return faces;
}

// Whether a one-sided extrusion up to an object turns round to reach it
// (mitcad#2118): the object lies wholly behind the start along the
// direction and ahead of it the other way, as a face on the far side of a
// wall from the face the sketch lies on (whose normal points out of the
// material) does. The target's offset has no say in it: one longer than the
// way back to the object would put the object ahead and send the extrusion
// away from it (mitcad#6978); in a design saved before that it still has
// (`direction_by_offset`, mitcad#7491). A start on a plane not parallel to
// the sketch or on a curved face keeps its direction.
bool turns_to_target(const ExtrudeFeatureSpec& spec) {
  if (spec.side2 || !spec.side1.target) {
    return false;
  }
  const gp_Dir normal = spec.frame.normal();
  double offset = spec.start_offset;
  if (spec.start) {
    if (spec.start->kind == Target::Kind::Body || detail::is_curved_face(*spec.start)) {
      return false;
    }
    const gp_Pln plane = detail::target_plane(*spec.start, normal);
    if (!plane.Axis().Direction().IsParallel(normal, 1.0e-9)) {
      return false;
    }
    offset = gp_Vec(spec.frame.origin, plane.Location()).Dot(gp_Vec(normal));
  }
  gp_Trsf to_start;
  to_start.SetTranslation(gp_Vec(normal) * offset);
  Bnd_Box start;
  for (const detail::SweepFace& face : profile_faces(spec, spec.side1, false)) {
    start.Add(detail::bounds_of(face.face).Transformed(to_start));
  }
  if (start.IsVoid()) {
    return false;
  }
  // The object where it lies itself, or moved by its offset.
  Target object = *spec.side1.target;
  if (!spec.direction_by_offset) {
    object.offset = 0.0;
  }
  return detail::lies_behind(object, spec.direction, start) &&
         !detail::lies_behind(object, spec.direction.Reversed(), start);
}

// A tapered side along a direction off the face's normal (mitcad#539): the
// profile grows in its plane by t tan(taper) at distance t along `along`,
// each side face ruled from its edge to the edge's offset moved along the
// direction. Built as the taper along the normal to the same height (the
// distance times the cosine c of the direction's angle to the normal, the
// taper's tangent over c) sheared along the direction: the shear keeps the
// profile's plane and moves every plane parallel to it within itself, so
// the planes and cones of the straight taper stay planes and cones. With
// `walls` (mitcad#3910) each listed wall's angle is turned so, the other
// walls left straight.
ShapePtr oblique_taper(const detail::SweepFace& face, double distance, double taper, const gp_Dir& along,
                       const NameList& near, const NameList& far, const WallTapers* walls) {
  const gp_Pln neutral = BRepAdaptor_Surface(face.face).Plane();
  gp_Dir normal = neutral.Axis().Direction();
  if (normal.Dot(along) < 0.0) {
    normal.Reverse();
  }
  const double c = normal.Dot(along);
  const ShapePtr straight = detail::named_prism(face, gp_Vec(normal) * (distance * c), near, far);
  NameList caps = near;
  caps.insert(caps.end(), far.begin(), far.end());
  ShapePtr upright;
  if (walls) {
    WallTapers upright_walls = *walls;
    for (WallTaper& wall : upright_walls) {
      wall.taper = std::atan(std::tan(wall.taper) / c);
    }
    upright = detail::tapered_walls(*straight, neutral, normal, upright_walls, caps);
  } else {
    upright = detail::tapered(*straight, neutral, normal, std::atan(std::tan(taper) / c), caps);
  }
  return detail::sheared_along(*upright, neutral.Location(), normal, along);
}

// One side swept from a face on a start plane parallel to the sketch.
ShapePtr parallel_side(const std::string& feature, const detail::SweepFace& face,
                       const ExtrudeSide& side, const gp_Dir& along, const NameList& near,
                       const NameList& far) {
  if (!side.target) {
    return detail::distance_side(face, side.distance, side.taper, along, near, far, walls_of(side));
  }
  return detail::target_side(feature, face, *side.target, side.taper, along, near, far, walls_of(side));
}

// One side swept from a start plane that is not parallel to the sketch: the
// profile's prism through that plane, cut off behind it.
ShapePtr oblique_side(const std::string& feature, const detail::SweepFace& face, const gp_Pln& start,
                      const ExtrudeSide& side, const gp_Dir& along, const NameList& near,
                      const NameList& far) {
  const gp_Dir normal = start.Axis().Direction();
  const double slope = normal.Dot(along);
  if (std::abs(slope) < 1.0e-6) {
    throw std::invalid_argument("the start plane is parallel to the extrusion direction");
  }
  // Where the plane lies along the sweep over the profile.
  double first = std::numeric_limits<double>::infinity();
  double last = -std::numeric_limits<double>::infinity();
  const Bnd_Box box = detail::bounds_of(face.face);
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  for (int i = 0; i < 8; ++i) {
    const gp_Pnt corner(i & 1 ? x1 : x0, i & 2 ? y1 : y0, i & 4 ? z1 : z0);
    const double t = gp_Vec(corner, start.Location()).Dot(gp_Vec(normal)) / slope;
    first = std::min(first, t);
    last = std::max(last, t);
  }
  Bnd_Box at_start = box;
  at_start.Enlarge(last - first);
  const double extent =
      side.target ? detail::reach(*side.target, along, at_start) + (last - first) : side.distance;
  const double back = first - 1.0;
  const double length = (last + extent + 1.0) - back;

  const std::string behind = face_name(feature, "behind", face.regions.front());
  const std::string unreached = face_name(feature, "unreached", face.regions.front());
  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(along) * back);
  const ShapePtr prism = detail::named_prism(detail::transformed(face, shift), gp_Vec(along) * length,
                                             {behind}, {unreached});
  const Bnd_Box around = detail::bounds_of(prism->occt());
  const ShapePtr past = detail::split_keep(
      *prism, detail::plane_tool(start, around), near,
      [&behind](const Shape& piece) { return !detail::has_face_named(piece, behind); },
      "the extrusion from its start plane");
  if (side.target) {
    const TopoDS_Shape tool = detail::target_tool(*side.target, along, around);
    return detail::trimmed(*past, *side.target, tool, along, near.front(), far, unreached, true);
  }
  // The far cap is the start plane moved by the distance.
  Target end;
  end.plane = gp_Pln(start.Location().Translated(gp_Vec(along) * side.distance), normal);
  return detail::trimmed(*past, end, detail::plane_tool(end.plane, around), along, near.front(), far,
                         unreached);
}

// The parts in one compound with their names, unfinished.
ShapePtr apart(const std::vector<ShapePtr>& parts) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const ShapePtr& part : parts) {
    builder.Add(compound, part->occt());
  }
  detail::FaceNamer namer(compound);
  for (const ShapePtr& part : parts) {
    for (int i = 0; i < part->face_count(); ++i) {
      for (const std::string& name : part->face_names(i)) {
        namer.add(part->face(i), name);
      }
    }
  }
  return namer.shape();
}

// Where an edge of a part lies: its box (with the shapes' tolerances), and
// for a straight edge its ends and how far from the line between them it
// counts as met (the largest of its own and its vertices' tolerances).
struct EdgePlace {
  Bnd_Box box;
  bool straight = false;
  gp_XYZ from;
  gp_XYZ to;
  double reach = 0.0;
};

// Where a shape's edges lie, from the geometry; empty when an edge has no
// box (a degenerated edge), so that the caller keeps the whole shape's box.
std::vector<EdgePlace> edge_places(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  std::vector<EdgePlace> places;
  places.reserve(static_cast<std::size_t>(edges.Extent()));
  for (int i = 1; i <= edges.Extent(); ++i) {
    EdgePlace place;
    BRepBndLib::Add(edges(i), place.box, false);
    if (place.box.IsVoid()) {
      return {};
    }
    place.box.Enlarge(Precision::Confusion());
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    if (BRep_Tool::Degenerated(edge)) {
      places.push_back(place);
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    if (curve.Is3DCurve() && curve.GetType() == GeomAbs_Line && !Precision::IsInfinite(curve.FirstParameter()) &&
        !Precision::IsInfinite(curve.LastParameter())) {
      place.straight = true;
      place.from = curve.Value(curve.FirstParameter()).XYZ();
      place.to = curve.Value(curve.LastParameter()).XYZ();
      place.reach = BRep_Tool::Tolerance(edge);
      for (TopExp_Explorer vertex(edge, TopAbs_VERTEX); vertex.More(); vertex.Next()) {
        place.reach = std::max(place.reach, BRep_Tool::Tolerance(TopoDS::Vertex(vertex.Current())));
      }
    }
    places.push_back(place);
  }
  return places;
}

// The distance of a point from the segment between `from` and `to`.
double point_distance(const gp_XYZ& point, const gp_XYZ& from, const gp_XYZ& to) {
  const gp_XYZ along = to - from;
  const double square = along.SquareModulus();
  const double t = square > 0.0 ? std::clamp((point - from).Dot(along) / square, 0.0, 1.0) : 0.0;
  return (from + along * t - point).Modulus();
}

// The distance between the segments a0 a1 and b0 b1: from an end of one to
// the other, or, where the lines' nearest points lie within both, between
// the lines.
double segment_distance(const gp_XYZ& a0, const gp_XYZ& a1, const gp_XYZ& b0, const gp_XYZ& b1) {
  double distance = std::min({point_distance(a0, b0, b1), point_distance(a1, b0, b1), point_distance(b0, a0, a1),
                              point_distance(b1, a0, a1)});
  const gp_XYZ along_a = a1 - a0;
  const gp_XYZ along_b = b1 - b0;
  const gp_XYZ across = along_a.Crossed(along_b);
  const double square = across.SquareModulus();
  if (square > 0.0) {
    const gp_XYZ between = b0 - a0;
    const double s = between.Crossed(along_b).Dot(across) / square;
    const double t = between.Crossed(along_a).Dot(across) / square;
    if (s >= 0.0 && s <= 1.0 && t >= 0.0 && t <= 1.0) {
      distance = std::min(distance, std::abs(between.Dot(across)) / std::sqrt(square));
    }
  }
  return distance;
}

// Whether two edges may meet: their boxes do, and where both are straight
// they come within their tolerances of each other. (The box of a slanting
// edge is mostly empty: two outlines of a detailed drawing that run beside
// each other, slanting, have edges whose boxes meet everywhere though the
// outlines lie apart, mitcad#6127.)
bool may_meet(const EdgePlace& a, const EdgePlace& b) {
  if (a.box.IsOut(b.box)) {
    return false;
  }
  if (!a.straight || !b.straight) {
    return true;
  }
  return segment_distance(a.from, a.to, b.from, b.to) <= a.reach + b.reach + 2.0 * Precision::Confusion();
}

// Whether an edge of one part may meet an edge of the other: only the edges
// within the other part's box are compared.
bool edges_may_meet(const std::vector<EdgePlace>& a, const Bnd_Box& box_a, const std::vector<EdgePlace>& b,
                    const Bnd_Box& box_b) {
  std::vector<const EdgePlace*> near;
  for (const EdgePlace& edge : b) {
    if (!edge.box.IsOut(box_a)) {
      near.push_back(&edge);
    }
  }
  if (near.empty()) {
    return false;
  }
  for (const EdgePlace& edge : a) {
    if (edge.box.IsOut(box_b)) {
      continue;
    }
    for (const EdgePlace* other : near) {
      if (may_meet(edge, *other)) {
        return true;
      }
    }
  }
  return false;
}

// Whether the faces share no vertex, and so no edge either: faces that each
// have their own topology (region_faces' of separate regions), unlike those
// of one merged face.
bool share_nothing(const std::vector<detail::SweepFace>& faces) {
  ShapeMap earlier;
  for (const detail::SweepFace& face : faces) {
    ShapeMap own;
    TopExp::MapShapes(face.face, TopAbs_VERTEX, own);
    for (int i = 1; i <= own.Extent(); ++i) {
      if (earlier.Contains(own(i))) {
        return false;
      }
    }
    for (int i = 1; i <= own.Extent(); ++i) {
      earlier.Add(own(i));
    }
  }
  return true;
}

// The parts in groups that may touch: a part is in the group of every part
// whose box (with the shapes' tolerances) meets its own, directly or
// through others; the parts of different groups lie apart.
//
// `straight`: the parts are those of an extrusion whose walls all run along
// its direction from one start (no taper, no thin walls), each over its own
// region of the profiles, whose regions share no area. Two such parts touch
// only where their regions' boundaries do, and there their edges on the
// start meet; so parts whose boxes meet but none of whose edges may meet
// (may_meet) lie apart. A detailed drawing's regions nest (an outline round
// the artwork, islands in its holes, mitcad#5889): the outer region's box
// holds every other one, and the boxes alone put all the parts into one
// fuse; the edges' boxes alone still fused some 80 of its 271 parts that
// all lie apart (mitcad#6127).
std::vector<std::vector<std::size_t>> touching_groups(const std::vector<ShapePtr>& parts, bool straight) {
  std::vector<Bnd_Box> boxes;
  boxes.reserve(parts.size());
  for (const ShapePtr& part : parts) {
    Bnd_Box box;
    // From the geometry, never a mesh: a box that holds the whole shape.
    BRepBndLib::Add(part->occt(), box, false);
    box.Enlarge(Precision::Confusion());
    boxes.push_back(box);
  }
  // Where the edges lie, found once a part's box meets another's.
  std::vector<std::optional<std::vector<EdgePlace>>> edges(parts.size());
  const auto edges_of = [&edges, &parts](std::size_t i) -> const std::vector<EdgePlace>& {
    if (!edges[i]) {
      edges[i] = edge_places(parts[i]->occt());
    }
    return *edges[i];
  };
  const auto may_touch = [&](std::size_t i, std::size_t j) {
    if (boxes[i].IsVoid() || boxes[j].IsVoid()) {
      return true;
    }
    if (boxes[i].IsOut(boxes[j])) {
      return false;
    }
    if (!straight) {
      return true;
    }
    const std::vector<EdgePlace>& a = edges_of(i);
    const std::vector<EdgePlace>& b = edges_of(j);
    return a.empty() || b.empty() || edges_may_meet(a, boxes[i], b, boxes[j]);
  };
  std::vector<std::size_t> group(parts.size());
  for (std::size_t i = 0; i < parts.size(); ++i) {
    group[i] = i;
  }
  const auto root = [&group](std::size_t i) {
    while (group[i] != i) {
      group[i] = group[group[i]];
      i = group[i];
    }
    return i;
  };
  for (std::size_t i = 0; i < parts.size(); ++i) {
    for (std::size_t j = i + 1; j < parts.size(); ++j) {
      // (Parts already in one group are not compared again.)
      if (root(i) != root(j) && may_touch(i, j)) {
        group[root(j)] = root(i);
      }
    }
  }
  std::vector<std::vector<std::size_t>> groups;
  std::vector<std::size_t> roots;
  for (std::size_t i = 0; i < parts.size(); ++i) {
    const std::size_t r = root(i);
    const auto at = std::find(roots.begin(), roots.end(), r);
    if (at == roots.end()) {
      roots.push_back(r);
      groups.push_back({i});
    } else {
      groups[static_cast<std::size_t>(at - roots.begin())].push_back(i);
    }
  }
  return groups;
}

// The parts fused, those of profiles apart from each other left apart
// without the fuse (mitcad#2719): the fuse would leave them as they are,
// and with detailed profiles it, its merge of faces and the naming of its
// result took most of the preview's time. Parts that may touch are fused
// as before.
ShapePtr fused_parts(const std::vector<ShapePtr>& parts, bool straight, PhaseLine* trace) {
  const std::vector<std::vector<std::size_t>> groups = touching_groups(parts, straight);
  if (trace != nullptr) {
    trace->note("groups=" + std::to_string(groups.size()));
    trace->mark("grouping");
  }
  if (groups.size() < 2) {
    return detail::fused(parts, "the extrusion");
  }
  std::vector<ShapePtr> pieces;
  pieces.reserve(groups.size());
  for (const std::vector<std::size_t>& group : groups) {
    if (group.size() == 1) {
      pieces.push_back(parts[group.front()]);
      continue;
    }
    std::vector<ShapePtr> members;
    members.reserve(group.size());
    for (const std::size_t i : group) {
      members.push_back(parts[i]);
    }
    pieces.push_back(detail::fused(members, "the extrusion"));
  }
  return apart(pieces);
}

// The parts of an extrusion as one shape. Profiles that touch only at a
// point (a circle touching another profile's curve) make parts that touch
// along a line, which the fuse joins into a shell that cannot be oriented:
// then the parts stay apart, as those of profiles apart from each other do.
ShapePtr joined(const std::vector<ShapePtr>& parts, bool straight, PhaseLine* trace) {
  try {
    const ShapePtr fused = fused_parts(parts, straight, trace);
    if (trace != nullptr) {
      trace->mark("fuse");
    }
    const ShapePtr checked = detail::finished(*fused, "the extrusion");
    if (trace != nullptr) {
      trace->mark("finished");
    }
    // (The sides of touching profiles on one surface joined, which the
    // fuse's exact merge leaves apart when their curves lie a few 1e-7 mm
    // apart: arcs of one circle, mitcad#1261.)
    ShapePtr result = detail::join_same_surfaces_of_parts(checked);
    if (trace != nullptr) {
      trace->mark("same-surfaces");
    }
    return result;
  } catch (const std::runtime_error& error) {
    if (parts.size() < 2 || std::string(error.what()).find("produced an invalid shape") == std::string::npos) {
      throw;
    }
  }
  return detail::finished(*apart(parts), "the extrusion");
}

} // namespace

std::vector<std::vector<std::size_t>> extrude_part_groups(const std::vector<ShapePtr>& parts, bool straight) {
  return touching_groups(parts, straight);
}

namespace detail {

ShapePtr sheared_along(const Shape& upright, const gp_Pnt& origin, const gp_Dir& normal, const gp_Dir& along) {
  const double c = normal.Dot(along);
  // x -> x + ((x - o) . n) (along / c - n), o on the profile's plane.
  const gp_XYZ shift = along.XYZ() / c - normal.XYZ();
  const gp_XYZ n = normal.XYZ();
  gp_GTrsf shear;
  shear.SetVectorialPart(gp_Mat(1.0 + shift.X() * n.X(), shift.X() * n.Y(), shift.X() * n.Z(),
                                shift.Y() * n.X(), 1.0 + shift.Y() * n.Y(), shift.Y() * n.Z(),
                                shift.Z() * n.X(), shift.Z() * n.Y(), 1.0 + shift.Z() * n.Z()));
  shear.SetTranslationPart(shift * -origin.XYZ().Dot(n));
  BRepBuilderAPI_GTransform operation(upright.occt(), shear, true);
  if (!operation.IsDone()) {
    throw std::runtime_error("the taper could not be turned along the extrusion direction");
  }
  FaceNamer namer(operation.Shape());
  for (int i = 0; i < upright.face_count(); ++i) {
    const TopoDS_Shape image = operation.ModifiedShape(upright.face(i));
    for (const std::string& name : upright.face_names(i)) {
      namer.add(image, name);
    }
  }
  require_valid(namer.result(), "the tapered extrusion");
  const ShapePtr sheared = namer.shape();
  // (The shear makes every face a B-spline; its planes and cones back.)
  if (ShapePtr analytic = canonical_dressup(upright, *sheared)) {
    return analytic;
  }
  return sheared;
}

bool leans(double taper, const WallTapers* walls) {
  if (!walls) {
    return taper != 0.0;
  }
  return std::any_of(walls->begin(), walls->end(), [](const WallTaper& wall) { return wall.taper != 0.0; });
}

ShapePtr distance_side(const SweepFace& face, double distance, double taper, const gp_Dir& along,
                       const NameList& near, const NameList& far, const WallTapers* walls) {
  const bool leaned = leans(taper, walls);
  // (A face of a side that leans nothing may be curved: its plane is not
  // asked for.)
  if (!leaned) {
    return named_prism(face, gp_Vec(along) * distance, near, far);
  }
  const gp_Pln neutral = BRepAdaptor_Surface(face.face).Plane();
  // A taper along a direction off the face's normal (mitcad#539).
  if (std::abs(std::abs(neutral.Axis().Direction().Dot(along)) - 1.0) > 1.0e-12) {
    return oblique_taper(face, distance, taper, along, near, far, walls);
  }
  const ShapePtr solid = named_prism(face, gp_Vec(along) * distance, near, far);
  NameList caps = near;
  caps.insert(caps.end(), far.begin(), far.end());
  // Only the walls of Taper Edges' picks (mitcad#3910).
  if (walls) {
    return tapered_walls(*solid, neutral, along, *walls, caps);
  }
  return tapered(*solid, neutral, along, taper, caps);
}

ShapePtr target_side(const std::string& feature, const SweepFace& face, const Target& target, double taper,
                     const gp_Dir& along, const NameList& near, const NameList& far, const WallTapers* walls) {
  // Only a tapered side needs the face's plane: an untapered face may be
  // curved (a body face along a direction, mitcad#2033).
  std::optional<gp_Pln> neutral;
  if (leans(taper, walls)) {
    neutral = BRepAdaptor_Surface(face.face).Plane();
    // A taper along a direction off the sketch normal (mitcad#539).
    if (std::abs(std::abs(neutral->Axis().Direction().Dot(along)) - 1.0) > 1.0e-12) {
      throw std::invalid_argument("unsupported: a taper up to an object along a direction off the sketch normal");
    }
  }
  // Up to a plane parallel to the face, straight to it (mitcad#6080): the
  // prism's far cap lies on the plane, so nothing is swept past it and cut
  // off again (a text's letters up to a plane, each cut off its own prism).
  if (!neutral) {
    if (const std::optional<double> distance = even_reach(target, along, face.face)) {
      return named_prism(face, gp_Vec(along) * *distance, near, far);
    }
  }
  // Past the target, then back to where it is reached.
  const std::string unreached = face_name(feature, "unreached", face.regions.front());
  const double length = reach(target, along, bounds_of(face.face));
  ShapePtr solid = named_prism(face, gp_Vec(along) * length, near, {unreached});
  if (neutral) {
    NameList caps = near;
    caps.push_back(unreached);
    // Only the walls of Taper Edges' picks (mitcad#3910).
    solid = walls ? tapered_walls(*solid, *neutral, along, *walls, caps)
                  : tapered(*solid, *neutral, along, taper, caps);
  }
  const TopoDS_Shape tool = target_tool(target, along, bounds_of(solid->occt()));
  return trimmed(*solid, target, tool, along, near.front(), far, unreached, true);
}

ShapePtr past_other_end(const Shape& solid, const gp_Pln& start, const gp_Dir& along, double distance,
                        const std::string& near, const NameList& cut) {
  const gp_Pln end_plane(start.Location().Translated(gp_Vec(along) * distance), start.Axis().Direction());
  return split_keep(
      solid, plane_tool(end_plane, bounds_of(solid.occt())), cut,
      [&near](const Shape& piece) { return !has_face_named(piece, near); },
      "the extrusion past the other side's end");
}

} // namespace detail

namespace {

// The extrusion with its mirrored side two (ExtrudeSide::mirrored,
// mitcad#6958) resolved: directed towards side one's target, both sides by
// their distance to a parallel plane, or side two up to a slanting plane's
// mirror image. Up to any other target side two stays mirrored, for
// extrude_sides to mirror the solids of side one.
ExtrudeFeatureSpec with_mirrored_side(const ExtrudeFeatureSpec& spec) {
  if (!spec.side1.target) {
    throw std::invalid_argument("only a side up to an object is repeated on the other side");
  }
  if (spec.start && detail::is_curved_face(*spec.start)) {
    throw std::invalid_argument("a symmetric extrusion up to an object cannot start from a curved face");
  }
  const gp_Dir normal = spec.frame.normal();
  Bnd_Box profile;
  for (const detail::SweepFace& face : profile_faces(spec, spec.side1, false)) {
    profile.Add(detail::bounds_of(face.face));
  }
  if (profile.IsVoid()) {
    return spec;
  }
  gp_Pln start(spec.frame.origin.Translated(gp_Vec(normal) * spec.start_offset), normal);
  if (spec.start) {
    start = detail::target_plane(*spec.start, normal);
  }
  if (start.Axis().Direction().IsParallel(normal, 1.0e-9)) {
    // The profile where it starts: moved along the sketch normal, also
    // when the extrusion goes along a direction of its own.
    gp_Trsf to_start;
    to_start.SetTranslation(gp_Vec(normal) *
                            gp_Vec(spec.frame.origin, start.Location()).Dot(gp_Vec(normal)));
    profile = profile.Transformed(to_start);
  }
  const detail::MirroredEnd end = detail::mirrored_end(*spec.side1.target, start, spec.direction, profile);
  ExtrudeFeatureSpec resolved = spec;
  resolved.direction = end.along;
  if (end.distance) {
    resolved.side1.target.reset();
    resolved.side1.distance = *end.distance;
    resolved.side2->distance = *end.distance;
    resolved.side2->mirrored = false;
  } else if (end.target) {
    resolved.side2->target = end.target;
    resolved.side2->mirrored = false;
  }
  return resolved;
}

// Whether the parts of `whole` together are as large as those of `parts`,
// to 1e-5 of it: parts swept from the same area, the ends of both up to the
// same object, are then one solid.
bool as_large(const std::vector<ShapePtr>& whole, const std::vector<ShapePtr>& parts) {
  const auto sum = [](const std::vector<ShapePtr>& shapes) {
    double all = 0.0;
    for (const ShapePtr& shape : shapes) {
      all += volume(*shape);
    }
    return all;
  };
  const double wanted = sum(parts);
  return std::abs(sum(whole) - wanted) <= 1.0e-5 * wanted;
}

// A cap of a side's solid: a face named start, mid or end of a region.
struct SideCap {
  std::size_t solid = 0; // the solid's place among those given
  int face = -1;         // on that solid
  TopoDS_Face shape;
  Bnd_Box box;
};

bool is_cap_name(const std::string& feature, const std::string& name) {
  for (const char* role : {"start(", "mid(", "end("}) {
    const std::string prefix = feature + ":" + role;
    if (name.compare(0, prefix.size(), prefix) == 0) {
      return true;
    }
  }
  return false;
}

std::vector<SideCap> caps_of(const std::string& feature, const std::vector<ShapePtr>& solids) {
  std::vector<SideCap> caps;
  for (std::size_t s = 0; s < solids.size(); ++s) {
    for (int f = 0; f < solids[s]->face_count(); ++f) {
      const NameList& names = solids[s]->face_names(f);
      if (std::none_of(names.begin(), names.end(),
                       [&feature](const std::string& name) { return is_cap_name(feature, name); })) {
        continue;
      }
      SideCap cap;
      cap.solid = s;
      cap.face = f;
      cap.shape = solids[s]->face(f);
      cap.box = detail::bounds_of(cap.shape);
      caps.push_back(std::move(cap));
    }
  }
  return caps;
}

double caps_area(const std::vector<SideCap>& caps) {
  std::vector<TopoDS_Face> faces;
  faces.reserve(caps.size());
  for (const SideCap& cap : caps) {
    faces.push_back(cap.shape);
  }
  return faces_area(faces);
}

// Which of the caps a point inside `cap` lies on; -1 for none.
int cap_under(const SideCap& cap, const std::vector<SideCap>& caps) {
  constexpr double kOnCap = 1.0e-3; // (as far as a split takes faces for one)
  const gp_Pnt point = detail::point_inside_face(cap.shape);
  Bnd_Box around;
  around.Add(point);
  around.Enlarge(kOnCap);
  const TopoDS_Shape vertex = BRepBuilderAPI_MakeVertex(point).Vertex();
  int nearest = -1;
  double least = kOnCap;
  for (std::size_t i = 0; i < caps.size(); ++i) {
    if (caps[i].box.IsOut(around)) {
      continue;
    }
    const BRepExtrema_DistShapeShape distance(vertex, caps[i].shape);
    if (distance.IsDone() && distance.Value() <= least) {
      least = distance.Value();
      nearest = static_cast<int>(i);
    }
  }
  return nearest;
}

// The solids `whole` swept from the outline of touching regions with their
// caps named as the regions' own solids `parts` name them: the outline's
// sweep gives each face it ends at the names of all its regions, also where
// an object ends one region's solid at one face and the next region's at
// another (a step of the object). Each cap gets the names of the parts' caps
// that lie on it: the regions that end there, and the side of the curve
// between two regions where a step of the object lies along it. Empty where
// the caps are not the same places, as large together: a side between the
// regions is then left open that the outline's solid has no name for.
std::vector<ShapePtr> named_by_region(const std::string& feature, const std::vector<ShapePtr>& whole,
                                      const std::vector<ShapePtr>& parts) {
  const std::vector<SideCap> caps = caps_of(feature, whole);
  const std::vector<SideCap> own = caps_of(feature, parts);
  const double wanted = caps_area(own);
  if (std::abs(caps_area(caps) - wanted) > 1.0e-6 * wanted) {
    return {};
  }
  std::vector<NameList> names(caps.size());
  const auto take = [&names, &parts](std::size_t cap, const SideCap& from) {
    const NameList& given = parts[from.solid]->face_names(from.face);
    for (const std::string& name : given) {
      if (std::find(names[cap].begin(), names[cap].end(), name) == names[cap].end()) {
        names[cap].push_back(name);
      }
    }
  };
  for (const SideCap& cap : own) {
    const int on = cap_under(cap, caps);
    if (on < 0) {
      return {};
    }
    take(static_cast<std::size_t>(on), cap);
  }
  // (And from the outline's caps: one the regions' larger caps pass over.)
  for (std::size_t i = 0; i < caps.size(); ++i) {
    const int on = cap_under(caps[i], own);
    if (on < 0) {
      return {};
    }
    take(i, own[static_cast<std::size_t>(on)]);
  }
  std::vector<std::vector<Shape::NamedFace>> faces(whole.size());
  for (std::size_t s = 0; s < whole.size(); ++s) {
    for (int f = 0; f < whole[s]->face_count(); ++f) {
      faces[s].push_back({whole[s]->face(f), whole[s]->face_names(f)});
    }
  }
  for (std::size_t i = 0; i < caps.size(); ++i) {
    NameList& held = faces[caps[i].solid][static_cast<std::size_t>(caps[i].face)].names;
    held.erase(std::remove_if(held.begin(), held.end(),
                              [&](const std::string& name) {
                                return is_cap_name(feature, name) ||
                                       std::find(names[i].begin(), names[i].end(), name) != names[i].end();
                              }),
               held.end());
    held.insert(held.end(), names[i].begin(), names[i].end());
  }
  std::vector<ShapePtr> named;
  named.reserve(whole.size());
  for (std::size_t s = 0; s < whole.size(); ++s) {
    auto solid = std::make_shared<Shape>(whole[s]->occt(), faces[s]);
    solid->copy_notes(*whole[s]);
    named.push_back(std::move(solid));
  }
  return named;
}

// extrude_feature, a mirrored side two resolved.
ShapePtr extrude_sides(const ExtrudeFeatureSpec& spec) {
  if (spec.regions.empty() && spec.chains.empty()) {
    throw std::invalid_argument("no profiles to extrude");
  }
  if (!spec.chains.empty() && !spec.side1.thin) {
    throw std::invalid_argument("only a thin extrusion follows curves");
  }
  if (spec.chain_keys.size() != spec.chains.size()) {
    throw std::invalid_argument("each chain of curves needs its key");
  }
  const bool two = spec.side2.has_value();
  const bool mirrored = two && spec.side2->mirrored;
  check_side(spec.side1, two);
  // The side of two that ends on the other side's side (a negative
  // distance, mitcad#765): 0 or 1, -1 for none.
  int short_side = -1;
  if (two) {
    if (!mirrored) {
      check_side(*spec.side2, two);
    }
    if (spec.side1.thin.has_value() != spec.side2->thin.has_value()) {
      throw std::invalid_argument("both sides of a thin extrusion need a wall");
    }
    const bool short1 = !spec.side1.target && spec.side1.distance < 0.0;
    const bool short2 = !spec.side2->target && spec.side2->distance < 0.0;
    if (short1 && short2) {
      throw std::invalid_argument("both sides of the extrusion end on the other side");
    }
    if (!spec.side1.target && !spec.side2->target && !(spec.side1.distance + spec.side2->distance > 1.0e-7)) {
      throw std::invalid_argument("the two sides of the extrusion overlap: it has no length");
    }
    short_side = short1 ? 0 : short2 ? 1 : -1;
  }
  detail::require_finite("start offset", spec.start_offset);
  const gp_Dir normal = spec.frame.normal();
  if (std::abs(spec.direction.Dot(normal)) < 1.0e-6) {
    throw std::invalid_argument("the extrusion direction lies in the sketch plane");
  }
  return detail::run("extrude", [&] {
    std::optional<PhaseLine> trace;
    if (extrude_tracing()) {
      trace.emplace();
    }
    // The start: a plane parallel to the sketch, an oblique plane, or a
    // curved face the profile is projected onto (mitcad#1848).
    double offset = spec.start_offset;
    std::optional<gp_Pln> oblique;
    if (spec.start && spec.start->kind == Target::Kind::Body) {
      throw std::invalid_argument("an extrusion cannot start from a body");
    }
    // Toward a one-sided extrusion's object (mitcad#2118).
    const gp_Dir direction = turns_to_target(spec) ? spec.direction.Reversed() : spec.direction;
    const bool curved = spec.start && detail::is_curved_face(*spec.start);
    if (spec.start && !curved) {
      const gp_Pln plane = detail::target_plane(*spec.start, normal);
      if (plane.Axis().Direction().IsParallel(normal, 1.0e-9)) {
        offset = gp_Vec(spec.frame.origin, plane.Location()).Dot(gp_Vec(normal));
      } else {
        oblique = plane;
      }
    }
    // (Each wall's own angle too, Taper Edges: mitcad#3910.)
    const bool taper = detail::leans(spec.side1.taper, walls_of(spec.side1)) ||
                       (two && detail::leans(spec.side2->taper, walls_of(*spec.side2)));
    if (oblique && taper) {
      throw std::invalid_argument("a tapered extrusion needs a start plane parallel to the sketch");
    }
    if (curved && taper) {
      throw std::invalid_argument("a tapered extrusion cannot start from a curved face");
    }
    // A curved start is reached along the direction from the profile's
    // side of the face: along the extrusion when the face's middle lies
    // ahead of the sketch plane, else against it. Ahead is measured along
    // the sketch normal, so that a direction off the normal does not mix in
    // where the sketch's origin lies in its plane: a face the projection
    // crosses twice (a whole cylinder) is met where it faces the profile
    // (mitcad#1852).
    gp_Dir scan = direction;
    if (curved) {
      Bnd_Box box;
      for (const TopoDS_Face& face : detail::target_faces(*spec.start)) {
        box.Add(detail::bounds_of(face));
      }
      double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
      box.Get(x0, y0, z0, x1, y1, z1);
      const gp_Pnt middle((x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0);
      const double ahead = gp_Vec(spec.frame.origin, middle).Dot(gp_Vec(normal));
      if (ahead * direction.Dot(normal) < 0.0) {
        scan.Reverse();
      }
    }
    gp_Trsf to_start;
    to_start.SetTranslation(gp_Vec(normal) * offset);

    std::vector<ShapePtr> parts;
    const bool one_prism = !oblique && !curved && !taper && !spec.side1.target &&
                           (!two || (!spec.side2->target && same_wall(spec.side1.thin, spec.side2->thin)));
    if (one_prism) {
      // Both sides in one prism; with two sides the far cap of side one is
      // the start (`startFaces` in .f3d) and the far cap of side two the end
      // (a negative side's end lies on the other side's side: the prism
      // then does not reach the start, mitcad#765).
      const double low = two ? -spec.side2->distance : 0.0;
      const double length = spec.side1.distance - low;
      if (!(length > 1.0e-7)) {
        throw std::invalid_argument("the extrusion has no length");
      }
      gp_Trsf place;
      place.SetTranslation(gp_Vec(normal) * offset + gp_Vec(direction) * low);
      const std::vector<detail::SweepFace> faces = profile_faces(spec, spec.side1, false);
      if (trace) {
        trace->mark("profiles");
      }
      parts.resize(faces.size());
      const auto make = [&](std::size_t k) {
        const detail::SweepFace& face = faces[k];
        const NameList start = detail::cap_names(spec.feature, "start", face);
        const NameList end = detail::cap_names(spec.feature, "end", face);
        parts[k] = detail::named_prism(detail::transformed(face, place), gp_Vec(direction) * length,
                                       two ? end : start, two ? start : end);
      };
      // (The prisms of faces that share nothing beside each other,
      // mitcad#6127.)
      if (faces.size() > 1 && share_nothing(faces)) {
        detail::parallel_jobs(faces.size(), make);
      } else {
        for (std::size_t k = 0; k < faces.size(); ++k) {
          make(k);
        }
      }
    } else {
      // The plane the sides start from.
      const gp_Pln start_plane =
          oblique ? *oblique : gp_Pln(spec.frame.origin.Translated(gp_Vec(normal) * offset), normal);
      // The sides' solids, one for each profile on each side; `given`: the
      // profiles' faces, where they are not the regions' own.
      const auto swept = [&](const std::vector<detail::SweepFace>* given) {
        std::vector<ShapePtr> made;
        // The names of each part's far cap on side one and at the same place
        // on a mirrored side two (mitcad#6958).
        std::vector<std::pair<NameList, NameList>> far_caps;
        for (int k = 0; k < (two ? 2 : 1); ++k) {
          // A side ending on the other side's side has no solid of its own:
          // it cuts the other side's off where it ends (mitcad#765).
          if (k == short_side) {
            continue;
          }
          const ExtrudeSide& side = k == 0 ? spec.side1 : *spec.side2;
          const gp_Dir along = k == 0 ? direction : direction.Reversed();
          if (k == 1 && mirrored) {
            for (std::size_t i = 0; i < far_caps.size(); ++i) {
              made.push_back(detail::mirrored_side(*made[i], start_plane, direction, far_caps[i].first,
                                                   far_caps[i].second));
            }
            continue;
          }
          // Touching profiles taper as one.
          const std::vector<detail::SweepFace> faces = given ? *given : profile_faces(spec, side, taper);
          for (const detail::SweepFace& face : faces) {
            const NameList near = detail::cap_names(spec.feature, two ? "mid" : "start", face);
            const NameList far = detail::cap_names(spec.feature, k == 0 && two ? "start" : "end", face);
            if (mirrored) {
              far_caps.emplace_back(far, detail::cap_names(spec.feature, "end", face));
            }
            if (curved) {
              // From the face, or from where the short side ends, its cap
              // there named as that side's far cap (mitcad#765).
              const bool after_short = short_side >= 0;
              const double from = after_short ? -(short_side == 0 ? spec.side1 : *spec.side2).distance : 0.0;
              const NameList begin =
                  after_short ? detail::cap_names(spec.feature, short_side == 0 ? "start" : "end", face) : near;
              made.push_back(detail::curved_start_side(spec.feature, face, *spec.start, normal, scan, side, along,
                                                       from, begin, far));
              continue;
            }
            ShapePtr part = oblique ? oblique_side(spec.feature, face, *oblique, side, along, near, far)
                                    : parallel_side(spec.feature, detail::transformed(face, to_start),
                                                    side, along, near, far);
            if (short_side >= 0) {
              // The short side's end, named as its far cap.
              const double cut_at = -(short_side == 0 ? spec.side1 : *spec.side2).distance;
              const NameList short_end = detail::cap_names(spec.feature, short_side == 0 ? "start" : "end", face);
              part = detail::past_other_end(*part, start_plane, along, cut_at, near.front(), short_end);
            }
            made.push_back(part);
          }
        }
        return made;
      };
      parts = swept(nullptr);
      // Regions that touch, swept as the one region of their outline
      // (mitcad#7819): the solid is then the one that region gives, with no
      // face between the parts for a fuse to take away and no caps or sides
      // in pieces for its merge to put together. Up to an object that merge
      // had to join pieces of the object's surface (two pieces of a sphere
      // over its pole, their edges along the sphere's seam), and a later
      // draft failed on the body, where the body of the one region drafts.
      // Only where the solid is as large as the regions' own: a region alone
      // may end at a face of the object that the whole outline passes round
      // (an arm of a clamp over that region only), and one that cannot be
      // swept as a whole (an outline that touches itself at a point) is
      // joined from its parts. The caps are named as the regions' own solids
      // name them (named_by_region), so that a reference to one region's end
      // finds the faces that region ends at.
      if (!taper && !spec.side1.thin && spec.regions.size() > 1) {
        try {
          const std::vector<detail::SweepFace> regions = profile_faces(spec, spec.side1, false);
          const std::vector<detail::SweepFace> outlines = detail::touching_joined(spec.feature, regions);
          if (outlines.size() < regions.size()) {
            std::vector<ShapePtr> whole = swept(&outlines);
            if (as_large(whole, parts)) {
              whole = named_by_region(spec.feature, whole, parts);
            } else {
              whole.clear();
            }
            const bool same = !whole.empty();
            if (trace) {
              trace->note("outlines=" + std::to_string(outlines.size()) + (same ? "" : " (not the parts' solid)"));
              trace->mark("outlines");
            }
            if (same) {
              return joined(whole, true, trace ? &*trace : nullptr);
            }
          }
        } catch (const Cancelled&) {
          throw;
        } catch (const std::bad_alloc&) {
          throw;
        } catch (const Standard_OutOfMemory&) {
          throw;
        } catch (const std::exception& error) {
          if (trace) {
            trace->note(std::string("outlines: ") + error.what());
          }
        }
      }
    }
    if (trace) {
      int faces = 0;
      for (const ShapePtr& part : parts) {
        faces += part->face_count();
      }
      trace->note("parts=" + std::to_string(parts.size()) + " faces=" + std::to_string(faces));
      trace->mark("made");
    }
    // Walls along the direction alone: no taper, no thin walls (both
    // sides are thin or neither); touching_groups says why.
    return joined(parts, !taper && !spec.side1.thin.has_value(), trace ? &*trace : nullptr);
  });
}

} // namespace

ShapePtr extrude_feature(const ExtrudeFeatureSpec& spec) {
  if (spec.side2 && spec.side2->mirrored) {
    return extrude_sides(detail::run("extrude", [&] { return with_mirrored_side(spec); }));
  }
  return extrude_sides(spec);
}

ShapePtr extrude(const ExtrudeSpec& spec) {
  if (spec.regions.empty()) {
    throw std::invalid_argument("no profiles to extrude");
  }
  detail::require_finite("extrude start", spec.start);
  detail::require_finite("extrude end", spec.end);
  if (!(spec.end - spec.start > 1.0e-7)) {
    throw std::invalid_argument("the extrusion has no length");
  }
  if (std::abs(spec.direction.Dot(spec.frame.normal())) < 1.0e-6) {
    throw std::invalid_argument("the extrusion direction lies in the sketch plane");
  }
  return detail::run("extrude", [&] {
    Frame frame = spec.frame;
    frame.origin.Translate(gp_Vec(spec.direction) * spec.start);
    std::vector<ShapePtr> prisms;
    for (const Region& region : spec.regions) {
      prisms.push_back(prism(spec, frame, region));
    }
    if (prisms.size() == 1) {
      return prisms.front();
    }

    BRepAlgoAPI_Fuse fuse;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(prisms.front()->occt());
    NCollection_List<TopoDS_Shape> tools;
    for (std::size_t i = 1; i < prisms.size(); ++i) {
      tools.Append(prisms[i]->occt());
    }
    fuse.SetArguments(arguments);
    fuse.SetTools(tools);
    detail::build(fuse);
    if (!fuse.IsDone() || fuse.HasErrors()) {
      throw std::runtime_error("the profiles could not be fused");
    }
    // Merge the coplanar caps of touching profiles.
    fuse.SimplifyResult();
    detail::FaceNamer namer(fuse.Shape());
    for (const ShapePtr& part : prisms) {
      namer.carry(fuse, *part);
    }
    namer.finish();
    detail::require_valid(namer.result(), "the extrusion");
    return namer.shape();
  });
}

} // namespace mitcad::geometry
