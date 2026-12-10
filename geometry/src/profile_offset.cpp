// SPDX-License-Identifier: MIT
// Profile offsets (mitcad#3211): sketch regions offset in their sketch plane
// for a solid Extrude or Revolve. The region's face is offset as a thin
// wall's along a profile is (sweep.cpp, offset_outlines: OCCT's wire offset
// with sharp corners), and each outline read back as a loop of segments
// named after the segments they come from.

#include "mitcad/geometry/profile_offset.hpp"

#include <cmath>
#include <cstddef>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>

#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomConvert.hxx>
#include <GeomConvert_ApproxCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Conic.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Line.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Circ.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/cancel.hpp"
#include "sweep.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kTwoPi = 6.28318530717958647692;
// How far a curve other than a line or a circle may lie from its exact
// offset (an offset of a B-spline or an ellipse is no curve of its kind).
constexpr double kTolerance = 1.0e-6;

const char* const kCannot = "the profile offset cannot be made at this distance: try a smaller one";
const char* const kNothingLeft =
    "the inward profile offset is larger than the profile allows: nothing of it would be left";
const char* const kSplit =
    "the inward profile offset splits a profile into separate pieces: use a smaller offset, or select "
    "the pieces' areas in the sketch as profiles of their own";

// A point of the frame's plane in sketch coordinates.
gp_Pnt2d flat(const Frame& frame, const gp_Pnt& p) {
  const gp_Vec v(frame.origin, p);
  return gp_Pnt2d(v.Dot(gp_Vec(frame.x_axis)), v.Dot(gp_Vec(frame.y_axis)));
}

double angle_of(const gp_Pnt2d& center, const gp_Pnt2d& p) {
  return std::atan2(p.Y() - center.Y(), p.X() - center.X());
}

// A B-spline of the frame's plane in sketch coordinates: the frame's map
// is affine, so its poles mapped are the curve mapped.
Segment spline_segment(const Frame& frame, const occ::handle<Geom_BSplineCurve>& spline) {
  Segment s;
  s.kind = SegmentKind::BSpline;
  s.degree = spline->Degree();
  s.periodic = spline->IsPeriodic();
  for (int i = 1; i <= spline->NbPoles(); ++i) {
    s.poles.push_back(flat(frame, spline->Pole(i)));
    if (spline->IsRational()) {
      s.weights.push_back(spline->Weight(i));
    }
  }
  for (int i = 1; i <= spline->NbKnots(); ++i) {
    s.knots.push_back(spline->Knot(i));
    s.multiplicities.push_back(spline->Multiplicity(i));
  }
  return s;
}

// The edge, which lies in the frame's plane, as a segment in sketch
// coordinates: a line or a circle exactly, an arc counter-clockwise about
// the sketch normal; any other curve as a B-spline, exact for a conic or a
// spline, within kTolerance of an offset curve.
Segment edge_segment(const Frame& frame, const TopoDS_Edge& edge) {
  TopLoc_Location location;
  double first = 0.0;
  double last = 0.0;
  occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
  if (curve.IsNull()) {
    throw std::invalid_argument(kCannot);
  }
  if (!location.IsIdentity()) {
    curve = occ::down_cast<Geom_Curve>(curve->Transformed(location.Transformation()));
  }
  occ::handle<Geom_Curve> basis = curve;
  while (const auto trimmed = occ::down_cast<Geom_TrimmedCurve>(basis)) {
    basis = trimmed->BasisCurve();
  }
  Segment s;
  if (!occ::down_cast<Geom_Line>(basis).IsNull()) {
    s.kind = SegmentKind::Line;
    s.start = flat(frame, basis->Value(first));
    s.end = flat(frame, basis->Value(last));
    return s;
  }
  if (const auto circle = occ::down_cast<Geom_Circle>(basis)) {
    const gp_Circ c = circle->Circ();
    s.center = flat(frame, c.Location());
    s.radius = c.Radius();
    const gp_Pnt2d a = flat(frame, basis->Value(first));
    const gp_Pnt2d b = flat(frame, basis->Value(last));
    if (last - first >= kTwoPi - 1.0e-9) {
      s.kind = SegmentKind::Circle;
      s.rotation = angle_of(s.center, a);
      return s;
    }
    s.kind = SegmentKind::Arc;
    const bool counter_clockwise = c.Axis().Direction().Dot(frame.normal()) > 0.0;
    s.start_angle = angle_of(s.center, counter_clockwise ? a : b);
    s.end_angle = angle_of(s.center, counter_clockwise ? b : a);
    return s;
  }
  const occ::handle<Geom_TrimmedCurve> piece = new Geom_TrimmedCurve(basis, first, last);
  occ::handle<Geom_BSplineCurve> spline;
  if (!occ::down_cast<Geom_BSplineCurve>(basis).IsNull() || !occ::down_cast<Geom_BezierCurve>(basis).IsNull() ||
      !occ::down_cast<Geom_Conic>(basis).IsNull()) {
    spline = GeomConvert::CurveToBSplineCurve(piece);
  } else {
    GeomConvert_ApproxCurve approximation(piece, kTolerance, GeomAbs_C2, 200, 9);
    if (approximation.HasResult()) {
      spline = approximation.Curve();
    }
  }
  if (spline.IsNull()) {
    throw std::invalid_argument(kCannot);
  }
  return spline_segment(frame, spline);
}

// One region offset (see offset_regions).
Region offset_region(const Frame& frame, const Region& region, double distance) {
  const ProfileFace profile = make_profile(frame, region);
  // The segment name of each edge of the face.
  ShapeMap named;
  std::vector<std::string> names;
  for (const auto& [edge, name] : profile.edges) {
    if (named.FindIndex(edge) == 0) {
      named.Add(edge);
      names.push_back(name);
    }
  }
  const detail::OffsetArea area = detail::offset_area(profile.face, distance, kSplit);
  // The face edge an offset edge comes from, if any.
  const auto source_of = [&](const TopoDS_Shape& edge) -> std::optional<TopoDS_Shape> {
    const int index = area.offset_edges.FindIndex(edge);
    if (index <= 0) {
      return std::nullopt;
    }
    return area.origin[static_cast<std::size_t>(index - 1)];
  };
  // Each outline as a loop of segments in order around it, each named
  // after the segment its edge comes from; an edge the offset made of no
  // edge of the face (none is expected) after the one before it.
  const auto loop_of = [&](const TopoDS_Wire& wire) {
    Loop loop;
    std::vector<bool> unnamed;
    for (BRepTools_WireExplorer e(wire); e.More(); e.Next()) {
      Segment segment = edge_segment(frame, e.Current());
      const auto source = source_of(e.Current());
      const int index = source ? named.FindIndex(*source) : 0;
      unnamed.push_back(index <= 0);
      if (index > 0) {
        segment.name = names[static_cast<std::size_t>(index - 1)];
      }
      loop.segments.push_back(std::move(segment));
    }
    const std::size_t count = loop.segments.size();
    for (std::size_t pass = 0; pass < 2; ++pass) {
      for (std::size_t i = 0; i < count; ++i) {
        const std::size_t before = (i + count - 1) % count;
        if (unnamed[i] && !unnamed[before]) {
          loop.segments[i].name = loop.segments[before].name;
          unnamed[i] = false;
        }
      }
    }
    for (const bool missing : unnamed) {
      if (missing) {
        throw std::invalid_argument(kCannot);
      }
    }
    return loop;
  };
  Region result;
  result.name = region.name;
  result.loops.push_back(loop_of(area.outer));
  for (const TopoDS_Wire& hole : area.holes) {
    result.loops.push_back(loop_of(hole));
  }
  return result;
}

} // namespace

namespace detail {

OffsetArea offset_area(const TopoDS_Face& face, double distance, const char* split) {
  std::vector<TopoDS_Wire> loops{BRepTools::OuterWire(face)};
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
    if (!w.Current().IsSame(loops.front())) {
      loops.push_back(TopoDS::Wire(w.Current()));
    }
  }
  // The loop each edge of the face lies on.
  ShapeMap loop_edges;
  std::vector<int> edge_loop;
  for (std::size_t i = 0; i < loops.size(); ++i) {
    for (TopExp_Explorer e(loops[i], TopAbs_EDGE); e.More(); e.Next()) {
      if (loop_edges.FindIndex(e.Current()) == 0) {
        loop_edges.Add(e.Current());
        edge_loop.push_back(static_cast<int>(i));
      }
    }
  }
  OffsetArea area;
  std::vector<std::pair<int, TopoDS_Wire>> outlines;
  try {
    outlines = offset_outlines(face, loops, distance, area.offset_edges, area.origin);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error&) {
    throw std::invalid_argument(distance < 0.0 ? kNothingLeft : kCannot);
  } catch (const Standard_Failure&) {
    throw std::invalid_argument(distance < 0.0 ? kNothingLeft : kCannot);
  }
  // An outline with an edge of the outer loop is the outer one; holes that
  // run into the outline as the inward offset grows them become part of
  // it, holes that run into each other one hole.
  std::vector<TopoDS_Wire> outer;
  for (const auto& outline : outlines) {
    std::set<int> from;
    for (TopExp_Explorer e(outline.second, TopAbs_EDGE); e.More(); e.Next()) {
      const int offset = area.offset_edges.FindIndex(e.Current());
      if (offset <= 0) {
        continue;
      }
      const int index = loop_edges.FindIndex(area.origin[static_cast<std::size_t>(offset - 1)]);
      if (index > 0) {
        from.insert(edge_loop[static_cast<std::size_t>(index - 1)]);
      }
    }
    if (from.count(0) > 0) {
      outer.push_back(outline.second);
    } else {
      area.holes.push_back(outline.second);
    }
  }
  if (outer.empty()) {
    throw std::invalid_argument(distance < 0.0 ? kNothingLeft : kCannot);
  }
  if (outer.size() > 1) {
    throw std::invalid_argument(split);
  }
  area.outer = outer.front();
  return area;
}

} // namespace detail

std::vector<Region> offset_regions(const Frame& frame, const std::vector<Region>& regions, double distance) {
  if (!std::isfinite(distance)) {
    throw std::invalid_argument("the profile offset is not a number");
  }
  if (distance == 0.0) {
    return regions;
  }
  std::vector<Region> result;
  result.reserve(regions.size());
  for (const Region& region : regions) {
    throw_if_cancelled();
    result.push_back(offset_region(frame, region, distance));
  }
  return result;
}

} // namespace mitcad::geometry
