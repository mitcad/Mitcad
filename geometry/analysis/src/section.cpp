// SPDX-License-Identifier: MIT
#include "mitcad/analysis/section.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <limits>
#include <string>
#include <utility>
#include <vector>

#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Curve.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <OSD_Exception.hxx>
#include <OSD_Signal.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <NCollection_Array1.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>

#include "convert.hpp"
#include "failed_pairs.hpp"
#include "left_beyond.hpp"
#include "mesh_section.hpp"

namespace mitcad::analysis {

namespace {

// Builds the boolean of `object` with `tool` without changing either: the
// shape is a body of the model, which other results share.
void build_keeping_inputs(BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& object,
                          const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects;
  objects.Append(object);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.Build();
}

// Why a section or a clip is refused whose boolean lost the curve where a
// plane cuts one of the shape's faces (mitcad#6115): OCCT calls that a
// warning and goes on, and what it gave could lack faces or be empty.
constexpr const char* kCrossingLost = "the plane could not be intersected with one of the faces";

// Why a clip is refused whose boolean reported nothing and left material
// beyond the plane (mitcad#6830): the body came back whole, and Section
// Analysis showed it uncut without a word, whichever side was cut away.
constexpr const char* kNotCut = "the cut left material beyond the plane";

gp_Dir direction(const Plane& plane) {
  const gp_Vec normal(plane.normal.x, plane.normal.y, plane.normal.z);
  if (normal.Magnitude() <= gp::Resolution()) {
    throw Error("the section plane needs a non-zero normal");
  }
  return gp_Dir(normal);
}

// The shape's box; an empty shape cannot be sectioned.
Bounds box_of(const TopoDS_Shape& shape) {
  const Bounds box = bounds(shape);
  if (box.empty) {
    throw Error("cannot section an empty shape");
  }
  return box;
}

// A strip's direction in the plane (its part along the normal left out).
gp_Dir strip_direction(const Plane& plane, const Strip& strip) {
  const gp_Vec normal(direction(plane));
  gp_Vec along(strip.along.x, strip.along.y, strip.along.z);
  along -= normal * along.Dot(normal);
  if (along.Magnitude() <= gp::Resolution()) {
    throw Error("the section strip needs a direction in the plane");
  }
  if (!(std::isfinite(strip.from) && std::isfinite(strip.to) && strip.from < strip.to)) {
    throw Error("the section strip needs a width");
  }
  return gp_Dir(along);
}

// A region's axes in the plane: u (its part along the normal left out) and
// normal x u (mitcad#3519).
std::pair<gp_Dir, gp_Dir> region_axes(const Plane& plane, const Region& region) {
  const gp_Dir normal = direction(plane);
  gp_Vec u(region.u_axis.x, region.u_axis.y, region.u_axis.z);
  u -= gp_Vec(normal) * u.Dot(gp_Vec(normal));
  if (u.Magnitude() <= gp::Resolution()) {
    throw Error("the section region needs a direction in the plane");
  }
  const gp_Dir along(u);
  return {along, normal.Crossed(along)};
}

// Whether the segments a-b and c-d of a region meet (touching included).
bool segments_meet(const std::array<double, 2>& a, const std::array<double, 2>& b, const std::array<double, 2>& c,
                   const std::array<double, 2>& d) {
  constexpr double kEps = 1e-12;
  const auto orient = [](const std::array<double, 2>& p, const std::array<double, 2>& q,
                         const std::array<double, 2>& r) {
    return (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
  };
  const auto on = [](const std::array<double, 2>& p, const std::array<double, 2>& q, const std::array<double, 2>& r) {
    return r[0] >= std::min(p[0], q[0]) - kEps && r[0] <= std::max(p[0], q[0]) + kEps &&
           r[1] >= std::min(p[1], q[1]) - kEps && r[1] <= std::max(p[1], q[1]) + kEps;
  };
  const double o1 = orient(a, b, c);
  const double o2 = orient(a, b, d);
  const double o3 = orient(c, d, a);
  const double o4 = orient(c, d, b);
  if (((o1 > kEps && o2 < -kEps) || (o1 < -kEps && o2 > kEps)) &&
      ((o3 > kEps && o4 < -kEps) || (o3 < -kEps && o4 > kEps))) {
    return true;
  }
  return (std::abs(o1) <= kEps && on(a, b, c)) || (std::abs(o2) <= kEps && on(a, b, d)) ||
         (std::abs(o3) <= kEps && on(c, d, a)) || (std::abs(o4) <= kEps && on(c, d, b));
}

// The region's corners checked: at least three, enclosing an area, its
// sides not crossing.
void check_region(const Region& region) {
  const std::vector<std::array<double, 2>>& p = region.corners;
  const std::size_t n = p.size();
  if (n < 3) {
    throw Error("the section region needs at least three corners");
  }
  double area = 0.0;
  for (std::size_t i = 0; i < n; ++i) {
    const std::array<double, 2>& a = p[i];
    const std::array<double, 2>& b = p[(i + 1) % n];
    if (!(std::isfinite(a[0]) && std::isfinite(a[1]))) {
      throw Error("the section region's corners are points");
    }
    area += a[0] * b[1] - b[0] * a[1];
  }
  for (std::size_t i = 0; i < n; ++i) {
    for (std::size_t j = i + 1; j < n; ++j) {
      if (j == i + 1 || (i == 0 && j == n - 1)) {
        continue;
      }
      if (segments_meet(p[i], p[(i + 1) % n], p[j], p[(j + 1) % n])) {
        throw Error("the section region's boundary crosses itself");
      }
    }
  }
  if (std::abs(area) < 1e-9) {
    throw Error("the section region encloses no area");
  }
}

// A region side's start and end in (u, v) (mitcad#3589).
std::array<double, 2> side_point(const RegionSide& side, bool end) {
  if (side.kind == RegionSide::Kind::Arc) {
    const double a = end ? side.start + side.sweep : side.start;
    return {side.center[0] + side.radius * std::cos(a), side.center[1] + side.radius * std::sin(a)};
  }
  if (side.points.empty()) {
    throw Error("the section region's side has no points");
  }
  return end ? side.points.back() : side.points.front();
}

// The wire of a region's own sides (mitcad#3589): each side an edge from
// the vertex where it starts to the one where the next starts, a vertex's
// tolerance the gap between the two sides' ends it joins (at most
// kRegionJoin), so that the edges share their vertices exactly.
TopoDS_Wire region_sides_wire(const Plane& plane, const Region& region, const gp_Dir& u, const gp_Dir& v) {
  const gp_Pnt origin = detail::pnt(plane.origin);
  const gp_Dir normal = direction(plane);
  const auto at = [&](const std::array<double, 2>& p) {
    return origin.Translated(gp_Vec(u) * p[0] + gp_Vec(v) * p[1]);
  };
  const std::vector<RegionSide>& sides = region.sides;
  const std::size_t n = sides.size();
  BRep_Builder builder;
  std::vector<TopoDS_Vertex> vertices(n);
  for (std::size_t k = 0; k < n; ++k) {
    const std::array<double, 2> start = side_point(sides[k], false);
    const std::array<double, 2> before = side_point(sides[(k + n - 1) % n], true);
    const double gap = std::hypot(start[0] - before[0], start[1] - before[1]);
    if (!(gap <= kRegionJoin)) {
      throw Error("the section region's sides do not join");
    }
    builder.MakeVertex(vertices[k], at(start), std::max(Precision::Confusion(), 1.5 * gap));
  }
  BRepBuilderAPI_MakeWire wire;
  for (std::size_t k = 0; k < n; ++k) {
    const RegionSide& side = sides[k];
    const TopoDS_Vertex& from = vertices[k];
    const TopoDS_Vertex& to = vertices[(k + 1) % n];
    TopoDS_Edge edge;
    if (side.kind == RegionSide::Kind::Line) {
      BRepBuilderAPI_MakeEdge made(from, to);
      if (!made.IsDone()) {
        throw Error("the section region's line could not be made");
      }
      edge = made.Edge();
    } else if (side.kind == RegionSide::Kind::Arc) {
      if (!(side.radius > 0.0) || side.sweep == 0.0) {
        throw Error("the section region's arc has no size");
      }
      const Handle(Geom_Curve) circle = new Geom_Circle(gp_Ax2(at(side.center), normal, u), side.radius);
      // The circle's parameters run from u towards v; a clockwise arc is
      // made the other way and turned round.
      const bool ccw = side.sweep > 0.0;
      const double low = ccw ? side.start : side.start + side.sweep;
      const double high = ccw ? side.start + side.sweep : side.start;
      BRepBuilderAPI_MakeEdge made(circle, ccw ? from : to, ccw ? to : from, low, high);
      if (!made.IsDone()) {
        throw Error("the section region's arc could not be made");
      }
      edge = made.Edge();
      if (!ccw) {
        edge.Reverse();
      }
    } else {
      if (side.points.size() != 4) {
        throw Error("the section region's curve needs four points");
      }
      NCollection_Array1<gp_Pnt> poles(1, 4);
      for (int i = 0; i < 4; ++i) {
        poles.SetValue(i + 1, at(side.points[static_cast<std::size_t>(i)]));
      }
      const Handle(Geom_Curve) curve = new Geom_BezierCurve(poles);
      BRepBuilderAPI_MakeEdge made(curve, from, to, 0.0, 1.0);
      if (!made.IsDone()) {
        throw Error("the section region's curve could not be made");
      }
      edge = made.Edge();
    }
    wire.Add(edge);
    if (!wire.IsDone()) {
      throw Error("the section region's sides could not be joined");
    }
  }
  return wire.Wire();
}

// The region as a face in the plane (mitcad#3519); along its own sides
// when it has them (mitcad#3589).
TopoDS_Face region_face(const Plane& plane, const Region& region) {
  check_region(region);
  const auto [u, v] = region_axes(plane, region);
  const gp_Pnt origin = detail::pnt(plane.origin);
  if (!region.sides.empty()) {
    const TopoDS_Wire wire = region_sides_wire(plane, region, u, v);
    BRepBuilderAPI_MakeFace face(gp_Pln(origin, direction(plane)), wire, true);
    if (!face.IsDone()) {
      throw Error("the section region could not be made a face");
    }
    return face.Face();
  }
  BRepBuilderAPI_MakePolygon polygon;
  for (const std::array<double, 2>& c : region.corners) {
    polygon.Add(origin.Translated(gp_Vec(u) * c[0] + gp_Vec(v) * c[1]));
  }
  polygon.Close();
  if (!polygon.IsDone()) {
    throw Error("the section region's corners could not be joined");
  }
  // Inside: the face is the area the wire bounds, whichever way it runs.
  BRepBuilderAPI_MakeFace face(gp_Pln(origin, direction(plane)), polygon.Wire(), true);
  if (!face.IsDone()) {
    throw Error("the section region could not be made a face");
  }
  return face.Face();
}

// A square face in the plane, centred where the plane meets the line from
// the box centre along the normal, large enough to cover the box; with a
// strip, the part of it within the strip (a null face when the strip
// misses it, mitcad#2479); with a region, the region (mitcad#3519).
// `distance` is the signed distance of the box centre from the plane.
TopoDS_Face cover(const Bounds& box, const Plane& plane, double& size, double& distance,
                  const Strip* strip = nullptr, const Region* region = nullptr) {
  const Vec3 extent = box.size();
  size = std::sqrt(extent.x * extent.x + extent.y * extent.y + extent.z * extent.z) + 1.0;
  const gp_Dir normal = direction(plane);
  const gp_Pnt center(0.5 * (box.min.x + box.max.x), 0.5 * (box.min.y + box.max.y),
                      0.5 * (box.min.z + box.max.z));
  distance = gp_Vec(detail::pnt(plane.origin), center).Dot(gp_Vec(normal));
  const gp_Pnt on_plane = center.Translated(gp_Vec(normal) * -distance);
  if (region != nullptr) {
    return region_face(plane, *region);
  }
  if (strip == nullptr) {
    return BRepBuilderAPI_MakeFace(gp_Pln(on_plane, normal), -size, size, -size, size).Face();
  }
  // The face's u runs along the strip from where the box centre meets the
  // plane; the strip's ends measure from the plane's origin.
  const gp_Dir along = strip_direction(plane, *strip);
  const double shift = gp_Vec(detail::pnt(plane.origin), on_plane).Dot(gp_Vec(along));
  const double low = std::max(strip->from - shift, -size);
  const double high = std::min(strip->to - shift, size);
  if (!(low < high)) {
    return TopoDS_Face();
  }
  return BRepBuilderAPI_MakeFace(gp_Pln(gp_Ax3(on_plane, normal, along)), low, high, -size, size).Face();
}

// An empty compound: what a cut leaves of a shape that goes as a whole.
TopoDS_Shape nothing() {
  TopoDS_Compound none;
  BRep_Builder().MakeCompound(none);
  return none;
}

} // namespace

PlaneReach plane_reach(const Bounds& box, const Plane& plane) {
  const gp_Vec normal(direction(plane));
  PlaneReach reach;
  if (box.empty) {
    return reach;
  }
  // Along each axis the nearer and the farther end of the box.
  const gp_Pnt origin = detail::pnt(plane.origin);
  const double low[3] = {box.min.x, box.min.y, box.min.z};
  const double high[3] = {box.max.x, box.max.y, box.max.z};
  const double at[3] = {origin.X(), origin.Y(), origin.Z()};
  const double n[3] = {normal.X(), normal.Y(), normal.Z()};
  for (int i = 0; i < 3; ++i) {
    const double a = (low[i] - at[i]) * n[i];
    const double b = (high[i] - at[i]) * n[i];
    reach.min += std::min(a, b);
    reach.max += std::max(a, b);
  }
  return reach;
}

ClipSide clip_side(const Bounds& box, const Plane& plane) {
  const PlaneReach reach = plane_reach(box, plane);
  if (box.empty) {
    return ClipSide::Cut;
  }
  // Behind first: a face lying on the plane stays (a sheet in the plane).
  if (reach.max <= Precision::Confusion()) {
    return ClipSide::Kept;
  }
  if (reach.min >= -Precision::Confusion()) {
    return ClipSide::Removed;
  }
  return ClipSide::Cut;
}

namespace {

// The curves of a section not yet built.
TopoDS_Shape section_curves(BRepAlgoAPI_Section& curves) {
  curves.Approximation(true);
  // The shape is a body of the model, which other results share: the
  // booleans here leave its sub-shapes as they are.
  curves.SetNonDestructive(true);
  curves.Build();
  if (detail::crossing_lost(curves.GetReport())) {
    throw Error(std::string("the section could not be computed: ") + kCrossingLost);
  }
  if (!curves.IsDone() || curves.HasErrors()) {
    throw Error("the section could not be computed");
  }
  return curves.Shape();
}

// section, section_within and section_in_region: the whole plane, the
// strip of it or the region of it.
Section section_of(const TopoDS_Shape& shape, const Plane& plane, const Strip* strip,
                   const Region* region = nullptr) {
  if (shape.IsNull()) {
    throw Error("cannot section a null shape");
  }
  const bool limited = strip != nullptr || region != nullptr;
  if (detail::mesh_only(shape)) {
    if (strip != nullptr) {
      throw Error("a section limited to a strip cuts bodies with surfaces only");
    }
    if (region != nullptr) {
      throw Error("a section limited to a region cuts bodies with surfaces only");
    }
    return detail::mesh_section(shape, plane);
  }
  Section result;
  TopoDS_Face band;
  if (limited) {
    double size = 0.0;
    double distance = 0.0;
    band = cover(box_of(shape), plane, size, distance, strip, region);
    if (band.IsNull()) {
      // The strip misses the shape.
      result.curves = nothing();
      result.faces = nothing();
      return result;
    }
  }
  if (limited) {
    BRepAlgoAPI_Section curves(shape, band, false);
    result.curves = section_curves(curves);
  } else {
    BRepAlgoAPI_Section curves(shape, gp_Pln(detail::pnt(plane.origin), direction(plane)), false);
    result.curves = section_curves(curves);
  }
  for (TopExp_Explorer it(result.curves, TopAbs_EDGE); it.More(); it.Next()) {
    ++result.edge_count;
  }
  GProp_GProps linear;
  BRepGProp::LinearProperties(result.curves, linear);
  result.length = linear.Mass();

  const TopoDS_Shape solids = oriented_solids(shape);
  if (!TopExp_Explorer(solids, TopAbs_SOLID).More()) {
    return result;
  }
  double size = 0.0;
  double distance = 0.0;
  const TopoDS_Face disk = cover(box_of(solids), plane, size, distance, strip, region);
  if (disk.IsNull()) {
    result.faces = nothing();
    return result;
  }
  // The part of the plane (of the strip, of the region) inside the solids,
  // holes included.
  BRepAlgoAPI_Common common;
  build_keeping_inputs(common, disk, solids);
  if (detail::crossing_lost(common.GetReport())) {
    throw Error(std::string("the section faces could not be computed: ") + kCrossingLost);
  }
  if (!common.IsDone() || common.HasErrors()) {
    throw Error("the section faces could not be computed");
  }
  result.faces = common.Shape();
  for (TopExp_Explorer it(result.faces, TopAbs_FACE); it.More(); it.Next()) {
    ++result.face_count;
  }
  result.hole_count = detail::count_holes(result.faces);
  result.area = surface_properties(result.faces).Mass();
  return result;
}

} // namespace

Section section(const TopoDS_Shape& shape, const Plane& plane) { return section_of(shape, plane, nullptr); }

Section section_within(const TopoDS_Shape& shape, const Plane& plane, const Strip& strip) {
  return section_of(shape, plane, &strip);
}

Section section_in_region(const TopoDS_Shape& shape, const Plane& plane, const Region& region) {
  return section_of(shape, plane, nullptr, &region);
}

namespace {

// The fuzzy value of ClipAttempt::Fuzzy: this many times the shape's
// largest tolerance, at most kMostFuzzy (mm).
constexpr double kFuzzyFactor = 10.0;
constexpr double kMostFuzzy = 0.01;

// The largest tolerance of the shape's vertices, edges and faces, at least
// Precision::Confusion().
double largest_tolerance(const TopoDS_Shape& shape) {
  double most = Precision::Confusion();
  for (TopExp_Explorer it(shape, TopAbs_VERTEX); it.More(); it.Next()) {
    most = std::max(most, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
  }
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    most = std::max(most, BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
  }
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    most = std::max(most, BRep_Tool::Tolerance(TopoDS::Face(it.Current())));
  }
  return most;
}

double clip_fuzzy(const TopoDS_Shape& shape) {
  return std::min(kMostFuzzy, kFuzzyFactor * largest_tolerance(shape));
}

// The plane moved by `by` along its normal.
Plane moved(const Plane& plane, double by) {
  const gp_Dir normal = direction(plane);
  Plane result = plane;
  result.origin = {plane.origin.x + by * normal.X(), plane.origin.y + by * normal.Y(),
                   plane.origin.z + by * normal.Z()};
  return result;
}

// What clip gives for a shape it keeps whole (`kept`) or removes whole,
// with `faces` what became of each face.
TopoDS_Shape whole(const TopoDS_Shape& shape, bool kept, std::vector<ClippedFace>* faces) {
  if (faces) {
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> own;
    TopExp::MapShapes(shape, TopAbs_FACE, own);
    faces->clear();
    for (int i = 1; i <= own.Extent(); ++i) {
      ClippedFace face{own(i), {}};
      if (kept) {
        face.pieces.push_back(face.face);
      }
      faces->push_back(std::move(face));
    }
  }
  return kept ? shape : nothing();
}

// The shape cut by the slab from the plane over the whole shape (its box
// `box`) on the normal side, with the fuzzy value (0: none), and with
// `faces` what became of each face; Error when the boolean fails. With a
// strip, the slab is the strip's prism (mitcad#2479); with a region, the
// region's (mitcad#3519). With `parts`, its edges and vertices that are
// others in the result (ClipReport::parts). Error too when the whole slab
// left some of the shape beyond the plane, farther than the tolerances the
// boolean worked with (mitcad#6830).
TopoDS_Shape cut_at(const TopoDS_Shape& shape, const Bounds& box, const Plane& plane, double fuzzy,
                    std::vector<ClippedFace>* faces, std::vector<ClippedPart>* parts, const Strip* strip,
                    const Region* region) {
  double size = 0.0;
  double distance = 0.0;
  const TopoDS_Face disk = cover(box, plane, size, distance, strip, region);
  if (disk.IsNull()) {
    // The strip misses the shape: nothing goes.
    return whole(shape, true, faces);
  }
  // A slab from the plane over the whole shape on the normal side.
  const double depth = std::abs(distance) + size;
  const TopoDS_Shape removed =
      BRepPrimAPI_MakePrism(disk, gp_Vec(direction(plane)) * depth).Shape();
  BRepAlgoAPI_Cut cut;
  if (fuzzy > 0.0) {
    cut.SetFuzzyValue(fuzzy);
  }
  build_keeping_inputs(cut, shape, removed);
  if (detail::crossing_lost(cut.GetReport())) {
    throw Error(kCrossingLost);
  }
  if (!cut.IsDone() || cut.HasErrors()) {
    throw Error("the boolean failed");
  }
  const TopoDS_Shape& result = cut.Shape();
  if (strip == nullptr && region == nullptr &&
      detail::left_beyond(result, plane, kFuzzyFactor * largest_tolerance(result) + fuzzy)) {
    throw Error(kNotCut);
  }
  if (faces) {
    // Each face's images; a face the cut leaves as it is is its own.
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> kept;
    TopExp::MapShapes(result, TopAbs_FACE, kept);
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> own;
    TopExp::MapShapes(shape, TopAbs_FACE, own);
    faces->clear();
    for (int i = 1; i <= own.Extent(); ++i) {
      ClippedFace face{own(i), {}};
      if (!cut.IsDeleted(face.face)) {
        for (const TopoDS_Shape& image : cut.Modified(face.face)) {
          if (image.ShapeType() == TopAbs_FACE && kept.Contains(image)) {
            face.pieces.push_back(image);
          }
        }
        if (face.pieces.empty() && kept.Contains(face.face)) {
          face.pieces.push_back(face.face);
        }
      }
      faces->push_back(std::move(face));
    }
  }
  if (parts) {
    parts->clear();
    for (const TopAbs_ShapeEnum type : {TopAbs_EDGE, TopAbs_VERTEX}) {
      NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> kept;
      TopExp::MapShapes(result, type, kept);
      NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> own;
      TopExp::MapShapes(shape, type, own);
      for (int i = 1; i <= own.Extent(); ++i) {
        ClippedPart part{own(i), {}};
        for (const TopoDS_Shape& image : cut.Modified(part.part)) {
          if (image.ShapeType() == type && kept.Contains(image)) {
            part.pieces.push_back(image);
          }
        }
        if (!part.pieces.empty()) {
          parts->push_back(std::move(part));
        }
      }
    }
  }
  return result;
}

// One attempt on a shape with surfaces whose box is `box`.
TopoDS_Shape attempt_clip(const TopoDS_Shape& shape, const Bounds& box, const Plane& plane, ClipAttempt attempt,
                          std::vector<ClippedFace>* faces, ClipReport* report, const Strip* strip = nullptr,
                          const Region* region = nullptr) {
  double fuzzy = 0.0;
  double shift = 0.0;
  if (attempt == ClipAttempt::Fuzzy) {
    fuzzy = clip_fuzzy(shape);
  } else if (attempt == ClipAttempt::Moved) {
    shift = kClipShift;
  }
  try {
    // The plane moves along its normal: the strip's ends and the region's
    // corners stay where they are along it.
    TopoDS_Shape result =
        cut_at(shape, box, shift != 0.0 ? moved(plane, shift) : plane, fuzzy, faces,
               report ? &report->parts : nullptr, strip, region);
    if (report) {
      report->attempt = attempt;
      report->fuzzy = fuzzy;
      report->shift = shift;
    }
    return result;
  } catch (const OSD_Exception&) {
    // A crash inside OCCT (its signal handlers' exceptions) is not tried
    // again, nor memory that ran out: the caller reports them (mitcad#392).
    throw;
  } catch (const OSD_Signal&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& failure) {
    const char* message = failure.what();
    throw Error(message != nullptr && *message != '\0' ? message : "the boolean failed");
  }
}

const char* attempt_name(ClipAttempt attempt) {
  switch (attempt) {
  case ClipAttempt::Plain:
    return "plain cut";
  case ClipAttempt::Fuzzy:
    return "fuzzy cut";
  case ClipAttempt::Moved:
    return "plane moved";
  }
  return "cut";
}

} // namespace

TopoDS_Shape clip_by(const TopoDS_Shape& shape, const Plane& plane, ClipAttempt attempt,
                     std::vector<ClippedFace>* faces) {
  if (shape.IsNull()) {
    throw Error("cannot clip a null shape");
  }
  try {
    return attempt_clip(shape, box_of(shape), plane, attempt, faces, nullptr);
  } catch (const Error& error) {
    throw Error(std::string("the shape could not be clipped (") + attempt_name(attempt) + ": " + error.what() + ")");
  }
}

namespace {

// What clip_within does with a shape whose box is `box`: clip_side's
// answer for the plane, and a box wholly outside the strip is kept, one
// within it is removed only when it lies on the normal side.
ClipSide strip_side(const Bounds& box, const Plane& plane, const Strip& strip) {
  const ClipSide side = clip_side(box, plane);
  if (box.empty || side == ClipSide::Kept) {
    return side;
  }
  const gp_Dir along = strip_direction(plane, strip);
  Plane across;
  across.origin = plane.origin;
  across.normal = {along.X(), along.Y(), along.Z()};
  const PlaneReach reach = plane_reach(box, across);
  if (reach.max <= strip.from + Precision::Confusion() || reach.min >= strip.to - Precision::Confusion()) {
    return ClipSide::Kept;
  }
  const bool within =
      reach.min >= strip.from - Precision::Confusion() && reach.max <= strip.to + Precision::Confusion();
  return side == ClipSide::Removed && within ? ClipSide::Removed : ClipSide::Cut;
}

// What clip_in_region does with a shape whose box is `box` (mitcad#3519):
// clip_side's answer for the plane, and a box wholly beside the region's
// box in the plane is kept; any other is cut.
ClipSide region_side(const Bounds& box, const Plane& plane, const Region& region) {
  const ClipSide side = clip_side(box, plane);
  if (box.empty || side == ClipSide::Kept) {
    return side;
  }
  const auto [u, v] = region_axes(plane, region);
  for (int k = 0; k < 2; ++k) {
    const gp_Dir& axis = k == 0 ? u : v;
    Plane across;
    across.origin = plane.origin;
    across.normal = {axis.X(), axis.Y(), axis.Z()};
    const PlaneReach reach = plane_reach(box, across);
    double low = std::numeric_limits<double>::infinity();
    double high = -std::numeric_limits<double>::infinity();
    const std::size_t i = static_cast<std::size_t>(k);
    for (const std::array<double, 2>& c : region.corners) {
      low = std::min(low, c[i]);
      high = std::max(high, c[i]);
    }
    // Curved sides within their control points or their whole circles
    // (mitcad#3589), which the points along them may not reach.
    for (const RegionSide& bound : region.sides) {
      if (bound.kind == RegionSide::Kind::Arc) {
        low = std::min(low, bound.center[i] - bound.radius);
        high = std::max(high, bound.center[i] + bound.radius);
      }
      for (const std::array<double, 2>& c : bound.points) {
        low = std::min(low, c[i]);
        high = std::max(high, c[i]);
      }
    }
    if (reach.max <= low + Precision::Confusion() || reach.min >= high - Precision::Confusion()) {
      return ClipSide::Kept;
    }
  }
  return ClipSide::Cut;
}

// clip, clip_within and clip_in_region: the half-space beyond the whole
// plane, or the strip's or the region's prism of it; `known`, when not
// null, the shape's box as the caller has it (clip_in_box), else it is
// measured here.
TopoDS_Shape clip_of(const TopoDS_Shape& shape, const Plane& plane, const Strip* strip,
                     std::vector<ClippedFace>* faces, ClipReport* report, const Bounds* known = nullptr,
                     const Region* region = nullptr) {
  if (shape.IsNull()) {
    throw Error("cannot clip a null shape");
  }
  if (report) {
    *report = ClipReport{};
  }
  if (region != nullptr) {
    // A region that is no closed boundary fails at once, not in every
    // attempt.
    check_region(*region);
    region_axes(plane, *region);
  }
  if (detail::mesh_only(shape)) {
    if (strip != nullptr) {
      throw Error("a section limited to a strip cuts bodies with surfaces only");
    }
    if (region != nullptr) {
      throw Error("a section limited to a region cuts bodies with surfaces only");
    }
    return detail::mesh_clip(shape, plane, faces);
  }
  const Bounds box = known != nullptr && !known->empty ? *known : box_of(shape);
  // A shape the plane does not reach is kept or removed as a whole without
  // a boolean (mitcad#438): Section Analysis clips every body shown, and
  // most lie on one side.
  const ClipSide side = region != nullptr  ? region_side(box, plane, *region)
                        : strip != nullptr ? strip_side(box, plane, *strip)
                                           : clip_side(box, plane);
  if (side != ClipSide::Cut) {
    return whole(shape, side == ClipSide::Kept, faces);
  }
  // The attempts in turn (mitcad#1230): a plane along the seams and edges
  // of a revolved body's profile made the plain boolean fail, and the body
  // was shown whole.
  std::string failed;
  for (const ClipAttempt attempt : {ClipAttempt::Plain, ClipAttempt::Fuzzy, ClipAttempt::Moved}) {
    try {
      TopoDS_Shape result = attempt_clip(shape, box, plane, attempt, faces, report, strip, region);
      if (report) {
        report->failed = failed;
      }
      return result;
    } catch (const Error& error) {
      failed += std::string(failed.empty() ? "" : "; ") + attempt_name(attempt) + ": " + error.what();
    }
  }
  throw Error("the shape could not be clipped (" + failed + ")");
}

} // namespace

TopoDS_Shape clip(const TopoDS_Shape& shape, const Plane& plane, std::vector<ClippedFace>* faces,
                  ClipReport* report) {
  return clip_of(shape, plane, nullptr, faces, report);
}

TopoDS_Shape clip_in_box(const TopoDS_Shape& shape, const Bounds& box, const Plane& plane,
                         std::vector<ClippedFace>* faces, ClipReport* report) {
  return clip_of(shape, plane, nullptr, faces, report, &box);
}

TopoDS_Shape clip_within(const TopoDS_Shape& shape, const Plane& plane, const Strip& strip, ClipReport* report) {
  return clip_of(shape, plane, &strip, nullptr, report);
}

TopoDS_Shape clip_in_region(const TopoDS_Shape& shape, const Plane& plane, const Region& region,
                            ClipReport* report) {
  return clip_of(shape, plane, nullptr, nullptr, report, nullptr, &region);
}

} // namespace mitcad::analysis
