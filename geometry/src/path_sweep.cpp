// SPDX-License-Identifier: MIT
#include "mitcad/geometry/path_sweep.hpp"

#include <algorithm>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <gp_Vec2d.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <cmath>
#include <cstdio>
#include <functional>
#include <limits>
#include <new>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Ax2.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <ElCLib.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>
#include <BRepBndLib.hxx>
#include <BRepFill_Edge3DLaw.hxx>
#include <BRepFill_ShapeLaw.hxx>
#include <BRepFill_Sweep.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <BRepLib_MakeFace.hxx>
#include <BRep_Builder.hxx>
#include <GeomFill_LocationLaw.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_HArray2.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_Map.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <gp_Mat.hxx>
#include <Message_ProgressRange.hxx>
#include <ShapeFix_Solid.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepOffsetAPI_MakePipe.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <BRepBuilderAPI_GTransform.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <TopoDS_Vertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepLib.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <Geom2d_Line.hxx>
#include <gp.hxx>
#include <TopLoc_Location.hxx>
#include <NCollection_Array1.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <GC_MakeSegment2d.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <NCollection_HArray1.hxx>
#include <Precision.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_GTrsf.hxx>
#include <gp_Trsf.hxx>

#include "canonical.hpp"
#include "bend_reach.hpp"
#include "coil_names.hpp"
#include "exact_pipe_sides.hpp"
#include "framed_copies.hpp"
#include "helix_brep.hpp"
#include "history.hpp"
#include "measured_distance.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "pipe_folds.hpp"
#include "shared_tip_sweep.hpp"
#include "space_map.hpp"
#include "spine.hpp"
#include "sweep.hpp"
#include "util.hpp"
#include "varied_folds.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "mitcad/geometry/surfaces.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kTwoPi = 6.28318530717958647692;
constexpr double kPi = kTwoPi / 2.0;

using detail::NamedWire;
using detail::PipeMode;
using detail::RiseLaw;
using detail::Spine;

// The part of a spine a sweep covers, from the point `at` (arc length)
// `extent1` of the rest of it on and `extent2` back (of the whole length on
// a closed spine), and the names of the caps at its start and end.
struct Range {
  double from = 0.0;
  double to = 0.0;
  bool around = false;   // once round a closed spine: no caps
  bool at_start = true;  // `at` is the start of the part
  // (mitcad#4681) Whether the part's first and last points are ends of the
  // sweep: a run of a path with corners swept on its own has no caps
  // where it meets the next run.
  bool first_cap = true;
  bool last_cap = true;
};

// (mitcad#6993) The place `at` of the profile on the path within the part
// `range` covers: on a closed path a part that runs on over the path's start
// is measured from before the start (`range.from` negative), and so is a
// profile before it.
double place_in_part(const Range& range, const Spine& spine, double at) {
  const double length = spine.length();
  return spine.closed() && at > range.to + 1e-9 * std::max(1.0, length) ? at - length : at;
}

Range swept_range(const Spine& spine, double at, double extent1, double extent2) {
  for (const double extent : {extent1, extent2}) {
    if (!(extent >= 0.0 && extent <= 1.0)) {
      throw std::invalid_argument("a fraction of the path must be between 0 and 1");
    }
  }
  const double length = spine.length();
  const double tolerance = 1e-9 * std::max(1.0, length);
  Range range;
  if (spine.closed()) {
    if (extent1 + extent2 > 1.0 + 1e-9) {
      throw std::invalid_argument("on a closed path the fractions add up to at most 1");
    }
    range.from = at - extent2 * length;
    range.to = at + extent1 * length;
    range.around = extent1 + extent2 >= 1.0 - 1e-9;
    if (range.around && (at <= tolerance || at >= length - tolerance)) {
      range.from = 0.0;
      range.to = length;
    }
    while (range.to > length + tolerance) {
      range.from -= length;
      range.to -= length;
    }
  } else {
    range.from = at - extent2 * at;
    range.to = at + extent1 * (length - at);
  }
  if (range.to - range.from <= tolerance) {
    throw std::invalid_argument("the sweep covers none of the path");
  }
  range.at_start = std::abs(place_in_part(range, spine, at) - range.from) <= tolerance;
  return range;
}

// The names of the caps at the start and the end of the swept part: start
// at the profile when it starts the part, else (two sides, or the profile
// at the end) start at the end of side one.
std::pair<NameList, NameList> cap_order(const Range& range, const NameList& start, const NameList& end) {
  if (range.around) {
    return {{}, {}};
  }
  std::pair<NameList, NameList> caps = range.at_start ? std::pair{start, end} : std::pair{end, start};
  if (!range.first_cap) {
    caps.first.clear();
  }
  if (!range.last_cap) {
    caps.second.clear();
  }
  return caps;
}

Bnd_Box box_of(const std::vector<detail::SweepFace>& faces) {
  Bnd_Box box;
  for (const detail::SweepFace& face : faces) {
    box.Add(detail::bounds_of(face.face));
  }
  return box;
}

gp_Pnt center_of(const Bnd_Box& box) {
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return gp_Pnt((x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0);
}

// Crossings of the profile's plane this near the profiles alike are equally
// near (a micrometre).
constexpr double kEquallyNear = 1.0e-3;

// The arc length of the profile on the path (mitcad#2836): where the path
// crosses the profile's plane nearest to the profiles themselves (their
// faces; 0 inside them), the first along the path of crossings equally
// near (a helix through a profile taller than its pitch, or passing beside
// it on either side, crosses the plane twice as near; the middle of the
// profiles' bounds would choose between them by the profile's shape), or
// the path's point nearest to the middle of the profiles' bounds where it
// does not cross the plane.
// `profiles`: a compound of them, `middle` the middle of their bounds.
// `closing`: also the crossing where a closed path closes (Spine::crossings).
double shape_on_path(const Spine& path, const gp_Pln& plane, const TopoDS_Shape& profiles, const gp_Pnt& middle,
                     bool closing = true) {
  const std::vector<double> found = path.crossings(plane, 1e-9 * std::max(1.0, path.length()), closing);
  if (found.empty()) {
    return path.nearest(middle);
  }
  if (found.size() == 1) {
    return found.front();
  }
  std::vector<double> gaps;
  detail::DistanceTo to_profiles(profiles);
  for (const double s : found) {
    const BRepExtrema_DistShapeShape& distance = to_profiles.measure(path.point(s));
    gaps.push_back(distance.IsDone() && distance.NbSolution() > 0 ? distance.Value() : path.point(s).Distance(middle));
  }
  const double least = *std::min_element(gaps.begin(), gaps.end());
  for (std::size_t i = 0; i < found.size(); ++i) {
    if (gaps[i] <= least + kEquallyNear) {
      return found[i];
    }
  }
  return found.front();
}

double profile_on_path(const Spine& path, const gp_Pln& plane, const std::vector<detail::SweepFace>& faces,
                       bool closing = true) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const detail::SweepFace& face : faces) {
    builder.Add(compound, face.face);
  }
  return shape_on_path(path, plane, compound, center_of(box_of(faces)), closing);
}

// A profile's place on the path, at the path's end where it lies at that
// end within the modelling tolerance.
double snapped_to_end(const Spine& path, double at) {
  if (path.point(at).Distance(path.point(0.0)) <= Precision::Confusion() && at <= path.length() / 2.0) {
    return 0.0;
  }
  if (path.point(at).Distance(path.point(path.length())) <= Precision::Confusion() && at >= path.length() / 2.0) {
    return path.length();
  }
  return at;
}

// (mitcad#7741) The part of a whole closed path in a plane as a sweep of a
// design from before MitCad 0.97 covers it (SweepSpec::older_start): then the
// crossing with the profile's plane where such a path closes was missed
// (mitcad#6896) and the part started at the next one, so that the path was
// cut there and each side was two faces. `range` is the part from the profile
// at the path's start; it stays where no crossing was missed.
Range older_range(const SweepSpec& spec, const Range& range, const Spine& path, const gp_Pln& plane,
                  const std::vector<detail::SweepFace>& faces) {
  const bool plain = spec.orientation == SweepOrientation::Perpendicular && spec.twist == 0.0 && spec.taper == 0.0 &&
                     spec.scale == 1.0 && spec.rail.empty() && spec.rail2.empty() && spec.guide.empty();
  if (!plain || !range.around || range.from != 0.0 || !path.plane_normal()) {
    return range;
  }
  const double next = snapped_to_end(path, profile_on_path(path, plane, faces, false));
  return next > 0.0 && next < path.length() ? swept_range(path, next, spec.extent1, spec.extent2) : range;
}

// The farthest point of the profiles' outer loops from `center`.
double reach(const std::vector<detail::SweepFace>& faces, const gp_Pnt& center) {
  double farthest = 0.0;
  for (const detail::SweepFace& face : faces) {
    for (TopExp_Explorer e(face.face, TopAbs_EDGE); e.More(); e.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
      for (int i = 0; i <= 32; ++i) {
        const double t = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 32.0;
        farthest = std::max(farthest, curve.Value(t).Distance(center));
      }
    }
  }
  return farthest;
}

// A copy of the loop moved by the transformation, with its edges' names.
NamedWire moved(const NamedWire& loop, const gp_GTrsf& transformation, bool affine) {
  NamedWire result;
  if (!affine) {
    BRepBuilderAPI_Transform transform(loop.wire, transformation.Trsf(), true);
    result.wire = TopoDS::Wire(transform.Shape());
    for (const auto& [edge, name] : loop.edges) {
      result.edges.emplace_back(TopoDS::Edge(transform.ModifiedShape(edge)), name);
    }
    return result;
  }
  BRepBuilderAPI_GTransform transform(loop.wire, transformation, true);
  result.wire = TopoDS::Wire(transform.Shape());
  for (const auto& [edge, name] : loop.edges) {
    result.edges.emplace_back(TopoDS::Edge(transform.ModifiedShape(edge)), name);
  }
  return result;
}

// The face's loops offset in its plane by `distance` (positive: away from the
// material, so that the outline grows and a hole closes in), each with its
// edges' names; a taper leans every side by this much per unit of the path.
// `loops` are the face's loops as detail::face_loops gives them. Throws
// kTaperCloses where the offset closes a loop or changes the loops.
constexpr const char* kTaperCloses = "the taper closes the profile before the end of the sweep";

std::vector<NamedWire> offset_loops(const TopoDS_Face& face, const std::vector<NamedWire>& loops, double distance) {
  BRepOffsetAPI_MakeOffset offset(face, GeomAbs_Intersection);
  offset.Perform(distance);
  if (!offset.IsDone() || offset.Shape().IsNull()) {
    throw std::invalid_argument(kTaperCloses);
  }
  std::vector<NamedWire> result;
  for (const NamedWire& loop : loops) {
    NamedWire moved_loop;
    for (const auto& [edge, name] : loop.edges) {
      for (const TopoDS_Shape& image : offset.Generated(edge)) {
        if (image.ShapeType() == TopAbs_EDGE) {
          moved_loop.edges.emplace_back(TopoDS::Edge(image), name);
        }
      }
    }
    if (moved_loop.edges.size() < loop.edges.size()) {
      throw std::invalid_argument(kTaperCloses);
    }
    for (TopExp_Explorer w(offset.Shape(), TopAbs_WIRE); w.More() && moved_loop.wire.IsNull(); w.Next()) {
      for (TopExp_Explorer e(w.Current(), TopAbs_EDGE); e.More(); e.Next()) {
        if (e.Current().IsSame(moved_loop.edges.front().first)) {
          moved_loop.wire = TopoDS::Wire(w.Current());
          break;
        }
      }
    }
    if (moved_loop.wire.IsNull()) {
      throw std::invalid_argument(kTaperCloses);
    }
    result.push_back(std::move(moved_loop));
  }
  return result;
}

// A sweep that turns or sizes its profile along the path: copies of the
// profile placed along the part, lofted. The path must be smooth.
struct Variation {
  double twist = 0.0;
  double taper = 0.0;
  double scale = 1.0; // at the ends of the swept part (mitcad#464)
  std::optional<Spine> rail;
  std::optional<Spine> rail2; // a second rail (mitcad#464)
  ProfileScaling scaling = ProfileScaling::Scale;
  RailPoint point = RailPoint::Fraction; // mitcad#469
  const Spine* path = nullptr; // the whole path, for the rail's fractions
  double from = 0.0;           // where the part starts on it
  double swept = 0.0;          // the whole swept length the twist runs over (0: the part's)
  // (mitcad#4115) A point at the far end of the part from the profile, which
  // lies at one end of it: the profile shrinks to it in proportion to the
  // length run, and the last section is the point. One loop only.
  std::optional<gp_Pnt> tip;
  // (mitcad#4681) How far along the path the profile's copy given to the
  // part already lies from the profile itself (a later run of a path with
  // corners): the taper's offset starts at that much times its tangent.
  double carried = 0.0;
  // (mitcad#6957) Where the profile's copies in the path's bends are noted,
  // for the refusal of a sweep that is not built; null: nowhere.
  std::vector<detail::SectionInBend>* sections = nullptr;
  // (mitcad#7054) Where it is noted that the sweep passes through itself in
  // the solid built, in a bend, between the copies too, or elsewhere; and that
  // one that passes through itself was built in pieces; null: nowhere.
  std::optional<detail::BendFold>* fold = nullptr;
  bool* resolved = nullptr;
  // (mitcad#7561) Where it is noted how far the copies reach from the path;
  // null: nowhere.
  std::optional<double>* widest = nullptr;
  // (mitcad#8093) Where the walls of open curves are gathered, to look for where
  // they pass through each other; null: nowhere.
  detail::WallTriangles* walls = nullptr;
};

// The smallest turn of the tangent where a path's edges meet that a taper
// takes as a corner (mitcad#4681): as the pipe's mitres (port patch 1662);
// through a smaller kink the copies of the profile are lofted on.
constexpr double kCornerTurn = 1.0e-4;

// (mitcad#8093) A jump of the path's curvature inside one of its curves cuts a
// run where it changes the way a point of the profile runs by more than this
// (radians, or as a share of its speed); a spline fitted to a smooth curve has
// small ones at its knots, which the loft follows. No run between such places
// is shorter than this share of the part.
constexpr double kBendJump = 0.01;
constexpr double kShortestRun = 1.0e-4;

// (mitcad#8093) A run that bends: how far (radians) the path turns at most from
// one copy to the next for a profile close to it, the fewest and the most
// copies, and by how much the step from copy to copy changes at most from one
// step to the next.
constexpr double kBendStep = kPi / 18.0;
constexpr int kFewestInBends = 16;
constexpr int kMostInBends = 240;
constexpr double kStepChange = 0.1;

// (mitcad#8093) Where the curvature of the spine's curve `i` jumps, as arc
// lengths along it: at a knot of a spline that is only tangent-continuous
// there (a fit point with a tangent of its own, whose knot is doubled), for a
// profile that reaches `reach` from the path. The loft through the copies on
// both sides swings there as at a joint of two curves. A corner is left out,
// as there.
std::vector<double> bend_jumps(const Spine& spine, int i, double reach) {
  const Spine::EdgeCurve edge = spine.edge_curve(i);
  const GeomAdaptor_Curve curve(edge.curve, edge.first, edge.last);
  if (curve.GetType() != GeomAbs_BSplineCurve) {
    return {};
  }
  const occ::handle<Geom_BSplineCurve> spline = curve.BSpline();
  const double slack = Precision::PConfusion();
  // (A copy's step beside the profile's reach: the path's own points swing too.)
  const double arm = reach + spine.edge_length(i) / kFewestInBends;
  std::vector<double> jumps;
  for (int k = 2; k < spline->NbKnots(); ++k) {
    const double knot = spline->Knot(k);
    if (knot <= edge.first + slack || knot >= edge.last - slack ||
        spline->Multiplicity(k) < spline->Degree() - 1) {
      continue;
    }
    gp_Pnt point;
    std::vector<gp_Vec> ways;
    std::vector<gp_Vec> bends;
    for (const int span : {k - 1, k}) {
      gp_Vec d1;
      gp_Vec d2;
      spline->LocalD2(knot, span, span + 1, point, d1, d2);
      const double speed = d1.Magnitude();
      if (speed > Precision::Confusion()) {
        ways.push_back(d1 / speed);
        bends.push_back((d2 - d1 * (d2.Dot(d1) / (speed * speed))) / (speed * speed));
      }
    }
    if (ways.size() == 2 && ways[0].Angle(ways[1]) <= kCornerTurn &&
        (bends[1] - bends[0]).Magnitude() * arm > kBendJump) {
      jumps.push_back(edge.forward ? GCPnts_AbscissaPoint::Length(curve, edge.first, knot)
                                   : GCPnts_AbscissaPoint::Length(curve, knot, edge.last));
    }
  }
  std::sort(jumps.begin(), jumps.end());
  return jumps;
}

// (mitcad#8093) Whether the kernel's smooth loft runs a cubic from each of
// `copies` sections to the next. It takes the first spline, by its spans and
// then by its degree up to 8, of continuous curvature that has as many poles
// as there are sections, and the cubic only where the poles pass by that
// number. A spline of degree 5 to 8 with a knot at every few sections alone
// swings between them where the path bends (27 copies, but not 25 or 31).
bool lofted_cubically(std::size_t copies) {
  for (std::size_t spans = 1;; ++spans) {
    for (std::size_t degree = 2; degree <= 8; ++degree) {
      const std::size_t poles = degree + 1 + (spans - 1) * (degree - 2);
      if (poles == copies) {
        return false;
      }
      if (poles > copies) {
        return true;
      }
    }
  }
}

// (mitcad#8093) An arc of a circle bends evenly: even copies follow it, the path
// turning by at most this (radians) from one to the next.
constexpr double kArcStep = kPi / 12.0;

// (mitcad#8093) How far (radians) the path turns from `from` to `to` where it
// runs along arcs of circles alone; none for any other run.
std::optional<double> turn_along_arcs(const Spine& spine, double from, double to) {
  std::optional<double> turned;
  for (int i = 0; i < spine.edge_count(); ++i) {
    const double start = std::max(from, spine.edge_start(i));
    const double end = std::min(to, spine.edge_start(i) + spine.edge_length(i));
    if (end - start <= 1e-9 * std::max(1.0, spine.length())) {
      continue;
    }
    const std::optional<gp_Circ> circle = spine.edge_circle(i);
    if (!circle) {
      return std::nullopt;
    }
    turned = turned.value_or(0.0) + (end - start) / circle->Radius();
  }
  return turned;
}

// (mitcad#8093) The arc lengths of the copies along a run from `from` to `to`
// that bends, both ends among them, and `s0`, the profile's own, where it lies
// inside; none for a run that does not bend. A point of the profile `h` towards
// or away from the center of a bend of curvature k moves by 1 - k h or 1 + k h
// times the path's step, so the steps are as long as the bend and the profile's
// `reach` allow at each place (kBendStep), change little from one to the next,
// which the loft through them follows, and are no longer than those of `fewest`
// even ones. There are as many as the loft runs a cubic through, and no more than
// `most` for the bends.
std::vector<double> bend_stations(const Spine& spine, double from, double to, double s0, double reach, int fewest,
                                  int most) {
  // How many copies per length each place asks for.
  std::vector<double> places;
  std::vector<double> wanted;
  double tightest = 0.0;
  for (int i = 0; i < spine.edge_count(); ++i) {
    const double start = std::max(from, spine.edge_start(i));
    const double end = std::min(to, spine.edge_start(i) + spine.edge_length(i));
    if (end - start <= 1e-9 * std::max(1.0, spine.length())) {
      continue;
    }
    const GeomAdaptor_Curve curve(spine.edge_curve(i).curve);
    const int spans = curve.GetType() == GeomAbs_BSplineCurve ? curve.BSpline()->NbKnots() - 1 : 1;
    const int looks = std::clamp(std::max(128, 8 * std::min(spans, 2048)), 16,
                                 std::max(16, 16384 / spine.edge_count()));
    const std::optional<gp_Circ> circle = spine.edge_circle(i);
    for (int k = 0; k <= looks; ++k) {
      // (Just inside: at a jump of the curvature this run's own.)
      const double share = std::clamp(static_cast<double>(k) / looks, 1e-6, 1.0 - 1e-6);
      const double s = start + (end - start) * share;
      double curvature = 0.0;
      if (circle) {
        curvature = 1.0 / circle->Radius();
      } else if (!spine.edge_straight(i)) {
        if (const std::optional<std::pair<double, gp_Dir>> bend = spine.edge_bend(i, s - spine.edge_start(i))) {
          curvature = bend->first;
        }
      }
      tightest = std::max(tightest, curvature);
      places.push_back(k == 0 ? start : k == looks ? end : s);
      wanted.push_back(curvature * (1.0 + reach * curvature) / kBendStep);
    }
  }
  if (places.empty() || tightest * (to - from) <= 1e-3) {
    return {};
  }
  const double even = std::max(fewest, kFewestInBends) / (to - from);
  for (double& w : wanted) {
    w = std::max(w, even);
  }
  for (std::size_t i = 1; i < wanted.size(); ++i) {
    wanted[i] = std::max(wanted[i], wanted[i - 1] / (1.0 + wanted[i - 1] * (places[i] - places[i - 1]) * kStepChange));
  }
  for (std::size_t i = wanted.size() - 1; i-- > 0;) {
    wanted[i] = std::max(wanted[i], wanted[i + 1] / (1.0 + wanted[i + 1] * (places[i + 1] - places[i]) * kStepChange));
  }
  std::vector<double> passed{0.0};
  for (std::size_t i = 1; i < places.size(); ++i) {
    passed.push_back(passed.back() + (wanted[i] + wanted[i - 1]) / 2.0 * (places[i] - places[i - 1]));
  }
  const double slack = 1e-9 * std::max(1.0, spine.length());
  int steps = static_cast<int>(std::ceil(std::min<double>(passed.back(), most) - 1e-6));
  for (;; ++steps) {
    std::vector<double> stations{from};
    std::size_t i = 1;
    for (int k = 1; k < steps; ++k) {
      const double share = passed.back() * k / steps;
      while (i + 1 < passed.size() && passed[i] < share) {
        ++i;
      }
      const double step = passed[i] - passed[i - 1];
      stations.push_back(places[i - 1] + (step > 0.0 ? (share - passed[i - 1]) / step : 0.0) * (places[i] - places[i - 1]));
    }
    stations.push_back(to);
    if (s0 > from + slack && s0 < to - slack) {
      // The profile's own place in place of the nearest copy's, or beside an end.
      std::size_t nearest = 0;
      for (std::size_t j = 1; j < stations.size(); ++j) {
        if (std::abs(stations[j] - s0) < std::abs(stations[nearest] - s0)) {
          nearest = j;
        }
      }
      if (nearest > 0 && nearest + 1 < stations.size()) {
        stations[nearest] = s0;
      } else {
        stations.insert(nearest == 0 ? stations.begin() + 1 : stations.end() - 1, s0);
      }
    }
    if (lofted_cubically(stations.size())) {
      return stations;
    }
  }
}

// (mitcad#5468) Where a varied sweep's part of the path is cut into runs
// lofted each on its own: its ends, and each place where two of its curves
// meet without a corner (their tangents within kCornerTurn) but bend
// differently there (a line and an arc, arcs of other radii or in other
// planes; the curvature vectors apart by more than a thousandth of the
// larger). There the swept walls lose their continuous curvature (with a
// twist they even turn a little), and the copies' points change their
// spacing at once: one smooth loft through all the copies overshoots
// between those on either side, a dent and a crease near the place (a
// twisted drop along a line, arcs in two planes and a line). Each run is
// smooth, its copies' points evenly spaced, and its loft follows it. A
// corner stays inside its run, rounded over as before.
// (mitcad#8093) Inside a curve too, where its curvature jumps (bend_jumps).
// `reach`: how far the profile reaches from the path.
std::vector<double> run_ends(const Spine& spine, double reach) {
  const double length = spine.length();
  const double inside = 1e-9 * std::max(1.0, length);
  const auto bend = [&spine](int i, double local) {
    const std::optional<std::pair<double, gp_Dir>> found = spine.edge_bend(i, local);
    return found ? gp_Vec(found->second) * found->first : gp_Vec(0.0, 0.0, 0.0);
  };
  std::vector<double> ends{0.0};
  for (int i = 0; i < spine.edge_count(); ++i) {
    const double s = spine.edge_start(i);
    if (i > 0 && s > ends.back() + inside && s < length - inside) {
      const double before_length = spine.edge_length(i - 1);
      if (spine.edge_tangent(i - 1, before_length).Angle(spine.edge_tangent(i, 0.0)) <= kCornerTurn) {
        const gp_Vec before = bend(i - 1, before_length);
        const gp_Vec after = bend(i, 0.0);
        const double jump = (after - before).Magnitude();
        if (jump > 1e-3 * std::max(before.Magnitude(), after.Magnitude()) && jump * length > 1e-6) {
          ends.push_back(s);
        }
      }
    }
    for (const double local : bend_jumps(spine, i, reach)) {
      if (s + local > ends.back() + kShortestRun * length && s + local < length - kShortestRun * length) {
        ends.push_back(s + local);
      }
    }
  }
  ends.push_back(length);
  return ends;
}

// How many copies a run of a varied sweep has at most, but for its bends
// (kMostInBends) and its twist: (mitcad#8200, W-776) a twist that needs more has
// a copy per
// kTwistStep (radians), however far it turns. A run that needs more copies than
// a loft runs through well is cut evenly. A twist past the last limit (radians,
// 1000 turns) is refused, as core/model-base's KernelError lists it for the
// translations.
constexpr int kMostCopies = 120;
constexpr double kTwistStep = kPi / 36.0;
constexpr int kMostInLoft = 2160;
constexpr double kMostTwist = 1000.0 * kTwoPi;
constexpr const char* kTwistTooFar = "the Twist Angle of a sweep must lie between -360000 and 360000 deg";

// The runs' ends with those runs cut that need more than kMostInLoft copies, at
// `per_length` copies per length.
std::vector<double> cut_for_twist(const std::vector<double>& ends, double per_length) {
  std::vector<double> cut{ends.front()};
  for (std::size_t r = 0; r + 1 < ends.size(); ++r) {
    const double run = ends[r + 1] - ends[r];
    const int parts = std::max(1, static_cast<int>(std::ceil(run * per_length / kMostInLoft - 1.0e-6)));
    for (int k = 1; k < parts; ++k) {
      cut.push_back(ends[r] + run * k / parts);
    }
    cut.push_back(ends[r + 1]);
  }
  return cut;
}

// (mitcad#7388) A guide rail that does not run beside the path: it misses a
// plane square to the path, or meets the path. sweep_of asks then whether
// the two are a pair that ends in a common point (shared_tip_sweep).
class RailNotBesidePath : public std::invalid_argument {
public:
  using std::invalid_argument::invalid_argument;
};

// The rail's points at the stations by the plane rule (mitcad#469; see
// SweepSpec): where it crosses each station's plane square to the path.
// `frames` are the stations' frames (z along the path), `k0` the
// profile's station, `length` the part's length (for the message).
std::vector<gp_Pnt> plane_points(const Spine& rail, const std::vector<gp_Ax3>& frames,
                                 const std::vector<double>& stations, std::size_t k0, double length,
                                 double path_length) {
  const double tolerance = std::max(1e-3, 1e-6 * path_length);
  const double rail_length = rail.length();
  const double slack = 1e-9 * std::max(1.0, rail_length);
  const auto crossings = [&](std::size_t i) {
    return rail.crossings(gp_Pln(frames[i].Location(), frames[i].Direction()), tolerance);
  };
  const auto missing = [&](std::size_t i) {
    const long percent = length > 0.0 ? std::lround(100.0 * stations[i] / length) : 0;
    return RailNotBesidePath("the guide rail does not reach the plane square to the path " +
                             std::to_string(percent) +
                             "% of the way along the swept part; it must run beside all of it");
  };
  std::vector<gp_Pnt> points(frames.size());
  // At the profile: the crossing nearest to the path.
  const std::vector<double> first = crossings(k0);
  if (first.empty()) {
    throw missing(k0);
  }
  const gp_Pnt p0 = frames[k0].Location();
  double start = first.front();
  for (const double s : first) {
    if (rail.point(s).Distance(p0) < rail.point(start).Distance(p0)) {
      start = s;
    }
  }
  points[k0] = rail.point(start);
  // The way the rail runs with the path there (onwards from its nearer
  // end where it crosses square to the path).
  const double along = gp_Vec(rail.tangent(start)).Dot(gp_Vec(frames[k0].Direction()));
  const int way = std::abs(along) > 1e-9 ? (along > 0.0 ? 1 : -1) : (start <= rail_length / 2.0 ? 1 : -1);
  // Station by station from the profile, each way: the first crossing on
  // from the last one.
  const auto walk = [&](int step, int sense) {
    double cursor = start;
    for (long i = static_cast<long>(k0) + step; i >= 0 && i < static_cast<long>(frames.size()); i += step) {
      const std::size_t at = static_cast<std::size_t>(i);
      double best = std::numeric_limits<double>::infinity();
      double next = cursor;
      for (const double s : crossings(at)) {
        double ahead = sense * (s - cursor);
        if (rail.closed()) {
          ahead = std::fmod(std::fmod(ahead, rail_length) + rail_length, rail_length);
          if (ahead > rail_length - slack) {
            ahead -= rail_length;
          }
        }
        if (ahead >= -slack && ahead < best) {
          best = ahead;
          next = s;
        }
      }
      if (!std::isfinite(best)) {
        throw missing(at);
      }
      cursor = next;
      points[at] = rail.point(cursor);
    }
  };
  walk(1, way);
  walk(-1, -way);
  return points;
}

// (mitcad#7054) Whether the pieces of a sweep joined into one solid hold less
// than the sweep in one piece encloses: that counts what it sweeps over twice
// where it passes through itself, the pieces' union once. (Measured as every
// reported volume, query.hpp: OCCT's fixed rule, detail::volume_of, takes as
// few as 8 points along a whole slanted edge and across the whole face from
// it, and gave a tapered sweep of 15365 mm3 round a loop 10630.)
bool holds_less(const Shape& united, const Shape& whole) {
  return volume(united) < volume(whole) * (1.0 - 1.0e-5);
}

// (mitcad#7054) The last look at a sweep or pipe, `where` its place: a solid
// that folds through itself so far that it is turned inside out over most of
// its extent is valid too, and is refused. (The finished shape is given: it
// keeps its measures, and is not measured again for the model. Measuring
// takes seconds along a long spline, so a sweep that is known not to fold is
// not: surely_forwards, mitcad#7561.)
void refuse_inside_out(const Shape& shape, const char* what, const gp_Pnt& where) {
  if (!(volume(shape) > 0.0)) {
    throw std::runtime_error(detail::crossing_refusal(what, "the solid is turned inside out", where));
  }
}

// (mitcad#7054) The pieces joined into one sound solid that holds the largest
// of them and no more than all of them; throws where they do not make one.
ShapePtr united_pieces(const std::vector<ShapePtr>& pieces) {
  const ShapePtr united = detail::fused(pieces, "the sweep", false);
  int solids = 0;
  for (TopExp_Explorer s(united->occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  double largest = 0.0;
  double all = 0.0;
  for (const ShapePtr& piece : pieces) {
    const double part = volume(*piece);
    largest = std::max(largest, part);
    all += part;
  }
  const double held = volume(*united);
  if (solids != 1 || !detail::is_valid(united->occt()) || !(held > 0.0) || held < largest * (1.0 - 1.0e-6) ||
      held > all * (1.0 + 1.0e-6)) {
    throw std::runtime_error("the sweep: its pieces do not make one sound solid");
  }
  return united;
}

// (mitcad#7054) A sweep that may pass through itself, swept in one piece by
// `whole`: `pieces` of it, cut so that none does, joined into one solid where
// they overlap, noted in `resolved`; where they only come near each other the
// sweep in one piece, as anywhere else. `proven`: it is known to pass through
// itself, near `where`; then, when the pieces do not join, the sweep in one
// piece is given with that noted in `fold` (detail::keep_folded says it).
ShapePtr resolved_in_pieces(const std::function<ShapePtr()>& whole,
                            const std::function<std::vector<ShapePtr>()>& pieces, bool proven, const gp_Pnt& where,
                            bool* resolved, std::optional<detail::BendFold>* fold) {
  ShapePtr united;
  try {
    OCC_CATCH_SIGNALS
    united = united_pieces(pieces());
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    throw_if_cancelled();
  } catch (const std::exception& error) {
    throw_if_cancelled();
    if (std::string(error.what()).find("out of memory") != std::string::npos) {
      throw;
    }
  }
  if (!united && proven) {
    if (fold != nullptr) {
      detail::note_fold(*fold, detail::BendFold{where, std::nullopt});
    }
    const ShapePtr one = whole();
    refuse_inside_out(*one, "the sweep", where);
    return one;
  }
  if (!proven) {
    const ShapePtr one = whole();
    if (!united || !one || !holds_less(*united, *one)) {
      return one;
    }
  }
  if (resolved != nullptr) {
    *resolved = true;
  }
  return united;
}

// Where a varied sweep places copies of its profile along a part of its
// path, for the solid sweep's loops and a surface sweep's open chains
// (mitcad#6975) alike.
struct Copies {
  std::vector<double> stations;     // the copies' arc lengths along the part
  std::vector<std::size_t> cuts;    // the stations where the lofted runs end (run_ends)
  std::vector<gp_GTrsf> placements; // the profile moved to each station
  std::vector<gp_Ax3> frames;       // the path's frames there (mitcad#7054)
  std::vector<double> angles;       // how far the profile is turned in them
  bool affine = false;              // a placement stretches
  double s0 = 0.0;                  // the profile's own arc length along the part
  std::size_t k0 = 0;               // and its station
  std::optional<std::size_t> tip;   // the point's station (mitcad#4115)
};

// Copies of the profile, whose edges are `edges`, along the part.
Copies placed_copies(const TopoDS_Wire& part, double at, const Variation& variation, const Range& range,
                     const std::vector<TopoDS_Edge>& edges) {
  const Spine spine(part);
  const double length = spine.length();
  const double s0 = std::clamp(at - range.from, 0.0, length);
  // The copies along each run (run_ends, mitcad#5468), evenly spaced: 8 per
  // curve or one per 5 degrees of twist, whichever is more (and 8 per curve
  // of a rail), for the run's share of the part; the runs' ends are copies
  // of their own. (One run: the whole part, as before.)
  // (mitcad#8093) A run that bends has them where its bends and the profile's
  // reach, as large as it grows, ask for them (bend_stations); one along arcs
  // of circles alone has even ones (turn_along_arcs).
  const double grown = variation.rail || variation.tip ? 1.0 : std::max(1.0, variation.scale);
  const double widened = variation.taper > 0.0 ? (variation.carried + length) * std::tan(variation.taper) : 0.0;
  const double reach = detail::reach_within(edges, spine.point(s0)) * grown + widened;
  std::vector<double> ends = run_ends(spine, reach);
  // (mitcad#8200) How many copies per length the twist asks for. (W-776) Only a
  // run that needs more than kMostCopies for it gets them: any other keeps the
  // copies it always had, as designs hold such solids. The twist runs over the
  // whole swept length, of which a side of a creased sweep is a part.
  if (std::abs(variation.twist) > kMostTwist * (1.0 + 1.0e-12)) {
    throw std::invalid_argument(kTwistTooFar);
  }
  const double turning = variation.swept > 0.0 ? variation.swept : length;
  const double per_length = std::abs(variation.twist) / turning / kTwistStep;
  ends = cut_for_twist(ends, per_length);
  std::vector<double> stations{0.0};
  for (std::size_t r = 0; r + 1 < ends.size(); ++r) {
    const double from = ends[r];
    const double to = ends[r + 1];
    const double share = (to - from) / length;
    int curves = 0;
    for (int i = 0; i < spine.edge_count(); ++i) {
      const double middle = spine.edge_start(i) + spine.edge_length(i) / 2.0;
      if (middle > from && middle < to) {
        ++curves;
      }
    }
    int segments = 8 * std::max(curves, 1);
    segments = std::max(segments, static_cast<int>(std::ceil(std::abs(variation.twist) * share / (kPi / 36.0))));
    if (variation.rail) {
      segments = std::max(segments, static_cast<int>(std::ceil(8.0 * variation.rail->edge_count() * share)));
    }
    if (variation.rail2) {
      segments = std::max(segments, static_cast<int>(std::ceil(8.0 * variation.rail2->edge_count() * share)));
    }
    if (range.around) {
      // (mitcad#8102) Round a whole closed path one curve can turn all the way
      // round: one copy per 5 degrees of the path's own turn as well.
      constexpr int kLooks = 256;
      double turned = 0.0;
      gp_Dir before = spine.tangent(from);
      for (int k = 1; k <= kLooks; ++k) {
        const gp_Dir here = spine.tangent(from + (to - from) * k / kLooks);
        turned += before.Angle(here);
        before = here;
      }
      segments = std::max(segments, static_cast<int>(std::ceil(turned / (kPi / 36.0) - 1.0e-6)));
    }
    segments = std::clamp(segments, 8, kMostCopies);
    int most_in_bends = kMostInBends;
    if (const int twisted = static_cast<int>(std::ceil((to - from) * per_length - 1.0e-6)); twisted > kMostCopies) {
      segments = twisted;
      most_in_bends += twisted;
    }
    if (const std::optional<double> turned = turn_along_arcs(spine, from, to)) {
      // Even copies follow an arc however far the profile reaches. Closer ones
      // would only change the solid of a sweep that folds in the bend, and
      // designs hold such solids.
      segments = std::max(segments, static_cast<int>(std::ceil(*turned / kArcStep - 1.0e-6)));
      const auto sections = [&](int steps) {
        // (The profile's own place is one more where it lies between two.)
        const double place = (s0 - from) / (to - from) * steps;
        const bool between = place > 0.0 && place < steps && std::abs(place - std::round(place)) > 1.0e-6;
        return static_cast<std::size_t>(steps) + (between ? 2U : 1U);
      };
      while (segments > 8 && !lofted_cubically(sections(segments))) {
        ++segments;
      }
    } else if (const std::vector<double> bent = bend_stations(spine, from, to, s0, reach, segments, most_in_bends);
               !bent.empty()) {
      stations.insert(stations.end(), bent.begin() + 1, bent.end());
      continue;
    }
    for (int i = 1; i <= segments; ++i) {
      stations.push_back(i == segments ? to : from + (to - from) * i / segments);
    }
  }
  stations.push_back(s0);
  std::sort(stations.begin(), stations.end());
  stations.erase(std::unique(stations.begin(), stations.end(),
                             [length](double a, double b) { return b - a <= 1e-9 * std::max(1.0, length); }),
                 stations.end());
  std::size_t k0 = 0;
  for (std::size_t i = 0; i < stations.size(); ++i) {
    if (std::abs(stations[i] - s0) < std::abs(stations[k0] - s0)) {
      k0 = i;
    }
  }
  stations[k0] = s0;
  // The stations where the runs end, in order (the first and the last
  // station among them).
  std::vector<std::size_t> cuts;
  for (const double end : ends) {
    std::size_t nearest = 0;
    for (std::size_t i = 0; i < stations.size(); ++i) {
      if (std::abs(stations[i] - end) < std::abs(stations[nearest] - end)) {
        nearest = i;
      }
    }
    if (cuts.empty() || nearest > cuts.back()) {
      cuts.push_back(nearest);
    }
  }
  cuts.front() = 0;
  if (cuts.size() < 2) {
    cuts.push_back(stations.size() - 1);
  }
  cuts.back() = stations.size() - 1;
  const gp_Dir t0 = spine.tangent(s0);
  const std::optional<gp_Dir> plane = spine.plane_normal();
  const gp_Dir n0 = plane ? plane->Crossed(t0) : detail::any_normal(t0);
  const std::vector<gp_Ax3> frames = detail::follow_frames(spine, s0, n0, stations);

  // The rail's direction (at right angles to the path) and distance at each
  // station; with two rails (mitcad#464) the first rail's point (in the
  // station's plane) and the way across to the second, square to the path.
  std::vector<gp_Vec> towards(stations.size());
  std::vector<gp_Pnt> anchors(stations.size());
  if (variation.rail) {
    const double path_length = variation.path->length();
    // The rails' points: by the plane rule (mitcad#469) where they cross
    // the stations' planes, else at the stations' fractions of the path.
    std::vector<gp_Pnt> on_rail;
    std::vector<gp_Pnt> on_rail2;
    if (variation.point == RailPoint::Plane) {
      on_rail = plane_points(*variation.rail, frames, stations, k0, length, path_length);
      if (variation.rail2) {
        on_rail2 = plane_points(*variation.rail2, frames, stations, k0, length, path_length);
      }
    } else {
      for (std::size_t i = 0; i < stations.size(); ++i) {
        double s = variation.from + stations[i];
        if (variation.path->closed()) {
          s = std::fmod(std::fmod(s, path_length) + path_length, path_length);
        }
        const double fraction = std::clamp(s / path_length, 0.0, 1.0);
        on_rail.push_back(variation.rail->point(fraction * variation.rail->length()));
        if (variation.rail2) {
          on_rail2.push_back(variation.rail2->point(fraction * variation.rail2->length()));
        }
      }
    }
    for (std::size_t i = 0; i < stations.size(); ++i) {
      const gp_Pnt q = on_rail[i];
      const gp_Dir t = frames[i].Direction();
      gp_Vec v(frames[i].Location(), q);
      v -= gp_Vec(t) * v.Dot(gp_Vec(t));
      if (variation.rail2) {
        anchors[i] = frames[i].Location().Translated(v);
        v = gp_Vec(q, on_rail2[i]);
        v -= gp_Vec(t) * v.Dot(gp_Vec(t));
        if (v.Magnitude() <= Precision::Confusion()) {
          throw std::invalid_argument("the guide rails meet; they must run apart");
        }
      } else if (v.Magnitude() <= Precision::Confusion()) {
        throw RailNotBesidePath("the guide rail meets the path; it must run beside it");
      }
      towards[i] = v;
    }
  }
  // The end scale (mitcad#464): from 1 at the profile to `scale` at each end
  // of the swept part, in proportion to the length run.
  // (mitcad#4115) To a point: from 1 to 0 at the far end, the point's station.
  const double target = variation.tip ? 0.0 : variation.scale;
  const std::size_t tip_station = k0 == 0 ? stations.size() - 1 : 0;
  const auto at_tip = [&](std::size_t i) { return variation.tip.has_value() && i == tip_station && i != k0; };
  const auto end_scale = [&](std::size_t i) {
    const double run = stations[i] - s0;
    const double side = run >= 0.0 ? length - s0 : s0;
    return side > 0.0 ? 1.0 + (target - 1.0) * std::abs(run) / side : 1.0;
  };
  const auto angle_of = [&](std::size_t i) {
    const gp_Vec n(frames[i].XDirection());
    const gp_Vec t(frames[i].Direction());
    return std::atan2(n.Crossed(towards[i]).Dot(t), n.Dot(towards[i]));
  };
  std::vector<gp_GTrsf> placements;
  std::vector<double> angles;
  bool affine = false;
  for (std::size_t i = 0; i < stations.size(); ++i) {
    const gp_Pnt p = frames[i].Location();
    const gp_Dir t = frames[i].Direction();
    gp_Trsf move;
    move.SetDisplacement(frames[k0], frames[i]);
    double angle = variation.twist * (stations[i] - s0) / (variation.swept > 0.0 ? variation.swept : length);
    double scale = variation.rail ? 1.0 : end_scale(i);
    if (variation.rail) {
      double turn = angle_of(i) - angle_of(k0);
      turn = std::remainder(turn, kTwoPi);
      angle = turn;
      if (variation.scaling != ProfileScaling::None) {
        scale = towards[i].Magnitude() / towards[k0].Magnitude();
      }
    }
    // (A rail's angle is within half a turn: on from the copy before.)
    angles.push_back(variation.rail && !angles.empty()
                         ? angles.back() + std::remainder(angle - angles.back(), kTwoPi)
                         : angle);
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(p, t), angle);
    gp_Trsf rigid = turn.Multiplied(move);
    // Sizes about the path, or with two rails the profile moves with the
    // first rail and sizes about it.
    gp_Pnt center = p;
    if (variation.rail2) {
      gp_Trsf shift;
      shift.SetTranslation(anchors[k0].Transformed(rigid), anchors[i]);
      rigid = shift.Multiplied(rigid);
      center = anchors[i];
    }
    gp_GTrsf placement(rigid);
    // (The point's station has no copy of the profile: mitcad#4115.)
    if (std::abs(scale - 1.0) > 1e-12 && !at_tip(i)) {
      if (variation.rail && variation.scaling == ProfileScaling::Stretch) {
        gp_GTrsf stretch;
        stretch.SetAffinity(gp_Ax2(center, gp_Dir(towards[i])), scale);
        placement = stretch.Multiplied(placement);
        affine = true;
      } else {
        gp_Trsf grow;
        grow.SetScale(center, scale);
        placement = gp_GTrsf(grow.Multiplied(rigid));
      }
    }
    placements.push_back(placement);
  }
  Copies copies;
  copies.stations = std::move(stations);
  copies.cuts = std::move(cuts);
  copies.placements = std::move(placements);
  copies.frames = frames;
  copies.angles = std::move(angles);
  copies.affine = affine;
  copies.s0 = s0;
  copies.k0 = k0;
  if (variation.tip && tip_station != k0) {
    copies.tip = tip_station;
  }
  return copies;
}

// How far a taper has moved the outline out at a station of the copies.
double lean_at(const Variation& variation, const Copies& copies, std::size_t i) {
  return variation.taper != 0.0
             ? (variation.carried + std::abs(copies.stations[i] - copies.s0)) * std::tan(variation.taper)
             : 0.0;
}

// (Below: the solid inside walls, and caps, sewn where they meet.)
ShapePtr closed_round(const std::vector<ShapePtr>& walls);

ShapePtr lofted_sweep(const SweepSpec& spec, const std::vector<detail::SweepFace>& faces,
                      const TopoDS_Wire& part, double at, const Variation& variation,
                      const Range& range) {
  const Spine spine(part);
  std::vector<TopoDS_Edge> profile;
  for (const detail::SweepFace& face : faces) {
    for (const auto& named : face.edges) {
      profile.push_back(named.first);
    }
  }
  const Copies copies = placed_copies(part, at, variation, range, profile);
  const std::vector<std::size_t>& cuts = copies.cuts;
  const auto at_tip = [&copies](std::size_t i) { return copies.tip && *copies.tip == i; };
  std::vector<ShapePtr> parts;
  for (const detail::SweepFace& face : faces) {
    const auto caps = cap_order(range, detail::cap_names(spec.feature, "start", face),
                                detail::cap_names(spec.feature, "end", face));
    const std::vector<NamedWire> loops = detail::face_loops(face.face, face.edges);
    // The profile at every station: moved, and with a taper offset first (each
    // side leans out by the angle, as an extrusion's does, so a square stays
    // a square and a circle becomes a cone).
    std::vector<std::vector<NamedWire>> at_station(copies.stations.size());
    for (std::size_t i = 0; i < copies.stations.size(); ++i) {
      const double lean = lean_at(variation, copies, i);
      const std::vector<NamedWire> shaped =
          std::abs(lean) > Precision::Confusion() ? offset_loops(face.face, loops, lean) : loops;
      for (const NamedWire& loop : shaped) {
        at_station[i].push_back(i == copies.k0 ? loop : moved(loop, copies.placements[i], copies.affine));
      }
      if (variation.sections != nullptr && !at_tip(i)) {
        detail::add_section(*variation.sections, spine, copies.stations[i], at_station[i]);
      }
    }
    if (variation.tip && loops.size() != 1) {
      throw std::invalid_argument("a sweep to a point takes a profile without holes");
    }
    // (mitcad#7054) Where the copies of the outline run into each other the
    // sweep passes through itself, which the finished solid's check does not
    // tell. In a bend whose center they reach past no cut helps: it is built in
    // one piece, and detail::keep_folded says so or refuses it.
    detail::ProfileCopies outline;
    outline.spine = &spine;
    outline.stations = copies.stations;
    outline.frames = copies.frames;
    outline.angles = copies.angles;
    outline.own = copies.k0;
    outline.normal = BRepAdaptor_Surface(face.face).Plane().Axis().Direction();
    for (std::size_t i = 0; i < copies.stations.size(); ++i) {
      outline.edges.push_back(at_tip(i) ? std::vector<TopoDS_Edge>{} : detail::loop_edges({at_station[i].front()}));
    }
    if (variation.widest != nullptr) {
      *variation.widest = std::max(variation.widest->value_or(0.0), detail::widest_reach(outline));
    }
    const std::optional<detail::BendFold> fold = detail::fold_in_bend(outline);
    if (fold && variation.fold != nullptr) {
      detail::note_fold(*variation.fold, *fold);
    }
    // Run by run (mitcad#5468), each run's loft from the copy where the run
    // before it ends; the caps at the part's ends, the walls of the runs'
    // faces fused (`#k` pieces of each face's name).
    const auto lofted = [&](std::size_t first, std::size_t last) {
      const bool opens = first == cuts.front();
      const bool closes = last == cuts.back();
      std::vector<ShapePtr> solids;
      for (std::size_t l = 0; l < loops.size(); ++l) {
        std::vector<TopoDS_Shape> sections;
        for (std::size_t i = first; i <= last; ++i) {
          // (mitcad#4115) The point at its station.
          if (at_tip(i)) {
            sections.push_back(BRepBuilderAPI_MakeVertex(*variation.tip).Vertex());
          } else {
            sections.push_back(at_station[i][l].wire);
          }
        }
        // The run's first section's own edges carry the names of the faces
        // swept; its last one's where a point is first (mitcad#4115: the
        // profile's, with one run).
        const NamedWire& named = at_station[at_tip(first) ? last : first][l];
        solids.push_back(detail::through_sections(sections, named, l == 0 && opens ? caps.first : NameList{},
                                                  l == 0 && closes ? caps.second : NameList{}, false, false));
      }
      return detail::with_holes(solids.front(), {solids.begin() + 1, solids.end()}, "the sweep");
    };
    // (mitcad#8093) Runs that turn back in a bend cross themselves, and the
    // union of such solids can lose one of them: their walls are sewn into one
    // solid instead, with the caps at the part's ends.
    if (fold && cuts.size() > 2) {
      std::vector<ShapePtr> closed;
      for (std::size_t l = 0; l < loops.size(); ++l) {
        std::vector<ShapePtr> sheets;
        for (std::size_t r = 0; r + 1 < cuts.size(); ++r) {
          std::vector<TopoDS_Shape> sections;
          for (std::size_t i = cuts[r]; i <= cuts[r + 1]; ++i) {
            sections.push_back(at_tip(i) ? TopoDS_Shape(BRepBuilderAPI_MakeVertex(*variation.tip).Vertex())
                                         : TopoDS_Shape(at_station[i][l].wire));
          }
          const NamedWire& named = at_station[at_tip(cuts[r]) ? cuts[r + 1] : cuts[r]][l];
          sheets.push_back(
              detail::through_sections(sections, named, NameList{}, NameList{}, false, false, false));
        }
        for (const bool start : {true, false}) {
          const std::size_t i = start ? cuts.front() : cuts.back();
          if (at_tip(i)) {
            continue;
          }
          BRepBuilderAPI_MakeFace cap(at_station[i][l].wire, true);
          if (!cap.IsDone()) {
            throw std::runtime_error("the sweep: an end could not be closed");
          }
          const std::vector<Shape::NamedFace> end{
              {cap.Face(), l == 0 ? (start ? caps.first : caps.second) : NameList{}}};
          sheets.push_back(std::make_shared<Shape>(cap.Face(), end));
        }
        closed.push_back(closed_round(sheets));
      }
      const ShapePtr one = detail::with_holes(closed.front(), {closed.begin() + 1, closed.end()}, "the sweep");
      refuse_inside_out(*one, "the sweep", fold->at);
      parts.push_back(one);
      continue;
    }
    for (std::size_t r = 0; r + 1 < cuts.size(); ++r) {
      const std::size_t first = cuts[r];
      const std::size_t last = cuts[r + 1];
      // (mitcad#7054) One run turned inside out can be hidden in what the runs
      // hold together.
      const auto in_one_piece = [&](const gp_Pnt& where) {
        const ShapePtr one = lofted(first, last);
        refuse_inside_out(*one, "the sweep", where);
        parts.push_back(one);
      };
      if (fold) {
        in_one_piece(fold->at);
        continue;
      }
      // (mitcad#7054) A run that comes back to itself: in pieces, each lofted
      // through the same copies, joined into one solid.
      const detail::CopyCrossings crossings = detail::crossings_between(outline, first, last);
      if (crossings.neighbours) {
        if (variation.fold != nullptr) {
          detail::note_fold(*variation.fold, detail::BendFold{crossings.at, std::nullopt});
        }
        in_one_piece(crossings.at);
        continue;
      }
      if (crossings.cuts.empty()) {
        parts.push_back(lofted(first, last));
        continue;
      }
      const auto pieces = [&] {
        std::vector<ShapePtr> made;
        std::size_t from = first;
        for (const std::size_t to : crossings.cuts) {
          made.push_back(lofted(from, to));
          from = to;
        }
        made.push_back(lofted(from, last));
        return made;
      };
      parts.push_back(resolved_in_pieces([&] { return lofted(first, last); }, pieces, crossings.proven, crossings.at,
                                         variation.resolved, variation.fold));
    }
  }
  return detail::fused(parts, "the sweep");
}

// A taper alone, the part of the path `length` long and the profile `s0`
// along it, as an extrusion's taper from the profile each way along
// `along` (the walls leaning by the angle per unit of the path, as above),
// whose topology events detail::distance_side resolves: the part from the
// profile to the part's end and the part back to its start, fused; the
// caps named as the sweep's. Null when neither has a length, and where the
// whole profile closes before an end (a convex one the extrusion ends in a
// pyramid, or one it refuses): that stays the sweep's own refusal, the
// only failure (mitcad#1851). `origin`: the profile's point on the path.
ShapePtr taper_extrusions(const SweepSpec& spec, const std::vector<detail::SweepFace>& faces, double length,
                          double s0, const gp_Pnt& origin, const gp_Dir& along, double taper, const Range& range) {
  const double inside = 1e-9 * std::max(1.0, length);
  std::vector<ShapePtr> parts;
  try {
    for (const detail::SweepFace& face : faces) {
      // The caps at the path's first and last points (cap_order).
      const auto caps = cap_order(range, detail::cap_names(spec.feature, "start", face),
                                  detail::cap_names(spec.feature, "end", face));
      if (length - s0 > inside) {
        parts.push_back(detail::distance_side(face, length - s0, taper, along,
                                              s0 <= inside ? caps.first : NameList{}, caps.second));
      }
      if (s0 > inside) {
        parts.push_back(detail::distance_side(face, s0, taper, along.Reversed(),
                                              length - s0 > inside ? NameList{} : caps.second, caps.first));
      }
    }
  } catch (const std::invalid_argument&) {
    return nullptr; // (the whole profile closes: the sweep's own refusal)
  }
  if (parts.empty()) {
    return nullptr;
  }
  const ShapePtr whole = detail::fused(parts, "the sweep");
  double ahead = -std::numeric_limits<double>::infinity();
  double behind = -std::numeric_limits<double>::infinity();
  for (TopExp_Explorer v(whole->occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    const double s = gp_Vec(origin, BRep_Tool::Pnt(TopoDS::Vertex(v.Current()))).Dot(gp_Vec(along));
    ahead = std::max(ahead, s);
    behind = std::max(behind, -s);
  }
  const double slack = std::max(1e-6, 1e-7 * length);
  if ((length - s0 > inside && ahead < length - s0 - slack) || (s0 > inside && behind < s0 - slack)) {
    return nullptr;
  }
  return whole;
}

// Whether the variation is a taper alone.
bool taper_alone(const Variation& variation) {
  return variation.taper != 0.0 && variation.twist == 0.0 && variation.scale == 1.0 && !variation.rail &&
         !variation.rail2;
}

// A taper alone along a straight path whose walls meet or vanish on the
// way (mitcad#1851): the copies lofted above end there, as the profile's
// offset changes its loops ("the taper closes the profile before the end
// of the sweep"). Along a line the sweep is an extrusion's taper from the
// profile each way (taper_extrusions). Null unless the part of the path is
// one line and the variation a taper only, from the profile itself (no
// taper carried on from an earlier run, mitcad#4681).
ShapePtr straight_taper_sweep(const SweepSpec& spec, const std::vector<detail::SweepFace>& faces,
                              const TopoDS_Wire& part, double at, const Variation& variation, const Range& range) {
  if (!taper_alone(variation) || variation.carried != 0.0) {
    return nullptr;
  }
  const Spine spine(part);
  int edges = 0;
  bool line = true;
  for (TopExp_Explorer e(part, TopAbs_EDGE); e.More(); e.Next()) {
    ++edges;
    line = line && BRepAdaptor_Curve(TopoDS::Edge(e.Current())).GetType() == GeomAbs_Line;
  }
  if (edges != 1 || !line) {
    return nullptr;
  }
  const double length = spine.length();
  const double s0 = std::clamp(at - range.from, 0.0, length);
  return taper_extrusions(spec, faces, length, s0, spine.point(s0), spine.tangent(s0), variation.taper, range);
}

// The frames along a smooth part of a path at its arc lengths
// (mitcad#1854), as lofted_sweep places its copies of the profile
// (detail::follow_frames: on a planar path the frame keeps its angle to
// the plane's normal, else it turns least), smooth in the arc length
// within each edge: an edge's arc length is taken to its curve's parameter
// through a table of the two interpolated (a line's and a circle's in
// proportion), a twisted path's frame's x direction through the
// interpolated directions at stations along it. Past the part's ends the
// frames run on straight along its end tangents.
class PathFrames {
public:
  PathFrames(const Spine& spine, double s0, const gp_Dir& normal) : m_length(spine.length()) {
    for (int i = 0; i < spine.edge_count(); ++i) {
      const Spine::EdgeCurve edge = spine.edge_curve(i);
      Piece piece;
      piece.curve = edge.curve;
      piece.first = edge.first;
      piece.last = edge.last;
      piece.forward = edge.forward;
      piece.start = spine.edge_start(i);
      piece.length = spine.edge_length(i);
      const GeomAdaptor_Curve adaptor(edge.curve, edge.first, edge.last);
      if (adaptor.GetType() != GeomAbs_Line && adaptor.GetType() != GeomAbs_Circle) {
        // The arc length at evenly spaced parameters, its last scaled to
        // the edge's length, and the parameter interpolated through them.
        constexpr int kSamples = 128;
        std::vector<double> lengths(kSamples + 1, 0.0);
        const auto u_at = [&](int k) {
          const double f = static_cast<double>(k) / kSamples;
          return edge.forward ? edge.first + f * (edge.last - edge.first) : edge.last - f * (edge.last - edge.first);
        };
        for (int k = 1; k <= kSamples; ++k) {
          const double a = std::min(u_at(k - 1), u_at(k));
          const double b = std::max(u_at(k - 1), u_at(k));
          lengths[static_cast<std::size_t>(k)] =
              lengths[static_cast<std::size_t>(k - 1)] + GCPnts_AbscissaPoint::Length(adaptor, a, b);
        }
        const double total = lengths.back();
        if (!(total > 0.0)) {
          throw std::invalid_argument("the path has no length");
        }
        const occ::handle<NCollection_HArray1<gp_Pnt2d>> points =
            new NCollection_HArray1<gp_Pnt2d>(1, kSamples + 1);
        const occ::handle<NCollection_HArray1<double>> params = new NCollection_HArray1<double>(1, kSamples + 1);
        for (int k = 0; k <= kSamples; ++k) {
          points->SetValue(k + 1, gp_Pnt2d(u_at(k), 0.0));
          params->SetValue(k + 1, lengths[static_cast<std::size_t>(k)] * piece.length / total);
        }
        Geom2dAPI_Interpolate interpolate(points, params, false, 1.0e-12);
        interpolate.Perform();
        if (!interpolate.IsDone()) {
          throw std::invalid_argument("the path's arc length could not be followed");
        }
        piece.parameter = interpolate.Curve();
      }
      m_pieces.push_back(piece);
    }
    if (m_pieces.empty()) {
      throw std::invalid_argument("the path has no length");
    }
    m_plane = spine.plane_normal();
    if (m_plane) {
      // As follow_frames: the frame's angle to the plane's normal kept.
      const gp_Dir t0 = tangent(s0);
      m_across = gp_Vec(normal).Dot(gp_Vec(m_plane->Crossed(t0)));
      m_up = gp_Vec(normal).Dot(gp_Vec(*m_plane));
      return;
    }
    constexpr int kStations = 256;
    std::vector<double> stations;
    for (int k = 0; k <= kStations; ++k) {
      stations.push_back(m_length * k / kStations);
    }
    const std::vector<gp_Ax3> frames = detail::follow_frames(spine, s0, normal, stations);
    const occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, kStations + 1);
    const occ::handle<NCollection_HArray1<double>> params = new NCollection_HArray1<double>(1, kStations + 1);
    for (int k = 0; k <= kStations; ++k) {
      points->SetValue(k + 1, gp_Pnt(frames[static_cast<std::size_t>(k)].XDirection().XYZ()));
      params->SetValue(k + 1, stations[static_cast<std::size_t>(k)]);
    }
    GeomAPI_Interpolate interpolate(points, params, false, 1.0e-12);
    interpolate.Perform();
    if (!interpolate.IsDone()) {
      throw std::invalid_argument("the path's frames could not be followed");
    }
    m_normals = interpolate.Curve();
  }

  // The frame at arc length s: at the path's point, z along its tangent.
  gp_Ax3 at(double s) const {
    const double inside = std::clamp(s, 0.0, m_length);
    gp_Pnt p;
    const gp_Dir t = tangent(inside, &p);
    p.Translate(gp_Vec(t) * (s - inside));
    gp_Vec x;
    if (m_plane) {
      x = gp_Vec(m_plane->Crossed(t)) * m_across + gp_Vec(*m_plane) * m_up;
    } else {
      x = gp_Vec(m_normals->Value(inside).XYZ());
      x -= gp_Vec(t) * x.Dot(gp_Vec(t));
    }
    return gp_Ax3(p, t, gp_Dir(x));
  }

  // The arc lengths where the part's edges meet.
  std::vector<double> joints() const {
    std::vector<double> result;
    for (std::size_t i = 1; i < m_pieces.size(); ++i) {
      result.push_back(m_pieces[i].start);
    }
    return result;
  }

  // Whether the tangent turns where the edges meet (the path is not
  // smooth).
  bool kinked() const {
    for (std::size_t i = 1; i < m_pieces.size(); ++i) {
      const Piece& before = m_pieces[i - 1];
      const Piece& after = m_pieces[i];
      if (!tangent_of(before, before.length).IsParallel(tangent_of(after, 0.0), 1.0e-6) ||
          tangent_of(before, before.length).Dot(tangent_of(after, 0.0)) < 0.0) {
        return true;
      }
    }
    return false;
  }

private:
  struct Piece {
    occ::handle<Geom_Curve> curve;
    double first = 0.0;
    double last = 0.0;
    bool forward = true;
    double start = 0.0;
    double length = 0.0;
    occ::handle<Geom2d_Curve> parameter; // of the arc length; null: in proportion
  };

  static double parameter_of(const Piece& piece, double local) {
    if (piece.parameter.IsNull()) {
      const double f = piece.length > 0.0 ? local / piece.length : 0.0;
      return piece.forward ? piece.first + f * (piece.last - piece.first) : piece.last - f * (piece.last - piece.first);
    }
    return piece.parameter->Value(local).X();
  }

  static gp_Dir tangent_of(const Piece& piece, double local, gp_Pnt* point = nullptr) {
    gp_Pnt p;
    gp_Vec v;
    piece.curve->D1(parameter_of(piece, local), p, v);
    if (v.Magnitude() <= gp::Resolution()) {
      throw std::invalid_argument("the path has no direction at a point");
    }
    if (point != nullptr) {
      *point = p;
    }
    return piece.forward ? gp_Dir(v) : gp_Dir(v.Reversed());
  }

  gp_Dir tangent(double s, gp_Pnt* point = nullptr) const {
    std::size_t i = 0;
    while (i + 1 < m_pieces.size() && m_pieces[i + 1].start <= s) {
      ++i;
    }
    const Piece& piece = m_pieces[i];
    return tangent_of(piece, std::clamp(s - piece.start, 0.0, piece.length), point);
  }

  std::vector<Piece> m_pieces;
  double m_length = 0.0;
  std::optional<gp_Dir> m_plane;
  double m_across = 1.0; // the frame's x along plane x tangent
  double m_up = 0.0;     // and along the plane's normal
  occ::handle<Geom_Curve> m_normals;
};

// (mitcad#7054) Where to cut a part of a path so that no piece of it comes
// back near itself, from the profile (at arc length `s0`) on: a place of the
// path within two reaches of the profile of one it has turned away from by
// most of half a turn (a piece that turns less, its bends wider than the
// reach, does not come back to itself). None where the path does not.
std::vector<double> returning_places(const PathFrames& frames, double s0, double length, double reach) {
  constexpr int kStations = 256;
  constexpr double kTurnedAway = 2.5;
  std::vector<gp_Ax3> at;
  std::vector<double> turned;
  for (int k = 0; k <= kStations; ++k) {
    at.push_back(frames.at(length * k / kStations));
    turned.push_back(k == 0 ? 0.0 : turned.back() + at[at.size() - 2].Direction().Angle(at.back().Direction()));
  }
  std::vector<double> places;
  std::size_t start = 0;
  for (std::size_t k = 1; k + 1 < at.size(); ++k) {
    for (std::size_t i = start; i < k; ++i) {
      if (turned[k + 1] - turned[i] >= kTurnedAway &&
          at[i].Location().Distance(at[k + 1].Location()) < 2.0 * reach) {
        places.push_back(length * static_cast<double>(k) / kStations - s0);
        start = k;
        break;
      }
    }
  }
  return places;
}

// A taper alone along a curved path whose walls meet or vanish on the way
// (mitcad#1854): the taper's extrusions built straight along the tangent
// at the profile, by the part's length each way (taper_extrusions, where
// the events are resolved), and bent along the path (space_map.hpp): a
// point of them in the profile's frame there, (x, y, z) with z = zp + a
// (zp the profile plane's z at (x, y), a how far it lies along the
// extrusion), goes to (x, y, zp) in the path's frame a further along it:
// the copy of the profile at each place along the path, offset by the
// taper there, as lofted_sweep places it. The caps lie on planes (the
// profile's plane moved rigidly). A path of several edges is bent piece by
// piece (each piece's slab of the extrusions between the planes parallel
// to the profile where the edges meet) and the pieces fused, as the bend
// turns there where the path's curvature changes. Null unless the
// variation is a taper only, the path smooth and open, and the bend one to
// one (the profile reaching less far from the path than its centres of
// curvature); null too for a taper carried on from an earlier run
// (mitcad#4681).
ShapePtr curved_taper_sweep(const SweepSpec& spec, const std::vector<detail::SweepFace>& faces,
                            const TopoDS_Wire& part, double at, const Variation& variation, const Range& range) {
  if (!taper_alone(variation) || variation.carried != 0.0 || range.around || faces.empty()) {
    return nullptr;
  }
  const Spine spine(part);
  const double length = spine.length();
  const double s0 = std::clamp(at - range.from, 0.0, length);
  const gp_Dir t0 = spine.tangent(s0);
  const std::optional<gp_Dir> plane = spine.plane_normal();
  const gp_Dir n0 = plane ? plane->Crossed(t0) : detail::any_normal(t0);
  std::optional<PathFrames> frames;
  try {
    OCC_CATCH_SIGNALS
    frames.emplace(spine, s0, n0);
  } catch (const std::invalid_argument&) {
    return nullptr;
  } catch (const Standard_Failure&) {
    return nullptr;
  }
  if (frames->kinked()) {
    return nullptr;
  }
  const gp_Ax3 start = frames->at(s0);
  const gp_Pnt o0 = start.Location();
  const gp_Vec x0(start.XDirection());
  const gp_Vec y0(start.YDirection());
  const gp_Vec z0(start.Direction());
  // The profile's plane.
  const gp_Vec normal(spec.frame.normal());
  const double tilt = normal.Dot(z0);
  if (std::abs(tilt) < 1.0e-6) {
    return nullptr;
  }
  const double offset = normal.Dot(gp_Vec(spec.frame.origin, o0));
  // The point's coordinates in the profile's frame, and the plane's z there.
  struct Local {
    double x = 0.0;
    double y = 0.0;
    double zp = 0.0;
    double a = 0.0;
  };
  const auto local = [=](const gp_Pnt& p) {
    const gp_Vec d(o0, p);
    Local l;
    l.x = d.Dot(x0);
    l.y = d.Dot(y0);
    l.zp = -(offset + l.x * normal.Dot(x0) + l.y * normal.Dot(y0)) / tilt;
    l.a = d.Dot(z0) - l.zp;
    return l;
  };
  // (Any failure of the straight taper, the whole profile closing among
  // them, leaves the sweep's own refusal.)
  ShapePtr straight;
  try {
    straight = taper_extrusions(spec, faces, length, s0, start.Location(), start.Direction(), variation.taper,
                                range);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception& error) {
    if (std::string(error.what()).find("out of memory") != std::string::npos) {
      throw;
    }
    return nullptr;
  }
  if (!straight || straight->occt().IsNull()) {
    return nullptr;
  }
  // One to one: the profile's farthest reach from the path, times how fast
  // the frame turns, below 1 (with room).
  const Bnd_Box box = detail::bounds_of(straight->occt());
  double xmin = 0.0, ymin = 0.0, zmin = 0.0, xmax = 0.0, ymax = 0.0, zmax = 0.0;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  double reach = 0.0;
  for (const double x : {xmin, xmax}) {
    for (const double y : {ymin, ymax}) {
      for (const double z : {zmin, zmax}) {
        const Local l = local(gp_Pnt(x, y, z));
        reach = std::max(reach, std::abs(l.x) + std::abs(l.y) + std::abs(l.zp));
      }
    }
  }
  double turn = 0.0;
  constexpr int kSamples = 256;
  gp_Ax3 previous = frames->at(0.0);
  for (int k = 1; k <= kSamples; ++k) {
    const gp_Ax3 next = frames->at(length * k / kSamples);
    const double step = length / kSamples;
    turn = std::max({turn, gp_Vec(previous.XDirection()).Subtracted(gp_Vec(next.XDirection())).Magnitude() / step,
                     gp_Vec(previous.YDirection()).Subtracted(gp_Vec(next.YDirection())).Magnitude() / step,
                     gp_Vec(previous.Direction()).Subtracted(gp_Vec(next.Direction())).Magnitude() / step});
    previous = next;
  }
  if (!(reach * turn < 0.9)) {
    return nullptr;
  }
  const detail::SpaceMap bend = [=, &frames](const gp_Pnt& p) {
    const Local l = local(p);
    const gp_Ax3 f = frames->at(s0 + l.a);
    return f.Location()
        .Translated(gp_Vec(f.XDirection()) * l.x)
        .Translated(gp_Vec(f.YDirection()) * l.y)
        .Translated(gp_Vec(f.Direction()) * l.zp);
  };
  // A face parallel to the profile lies where a is the same: the bend moves
  // it rigidly, from the profile's frame to the path's frame a further on
  // less a along its z.
  const double near = 1.0e-9 * std::max(1.0, length);
  const detail::LaidFaces caps = [=, &frames](const TopoDS_Face& face) -> std::optional<detail::LaidFace> {
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane ||
        !surface.Plane().Axis().Direction().IsParallel(gp_Dir(normal), 1.0e-9)) {
      return std::nullopt;
    }
    const double a = local(surface.Plane().Location()).a;
    const gp_Ax3 f = frames->at(s0 + a);
    const gp_Ax3 moved(f.Location().Translated(gp_Vec(f.Direction()) * -a), f.Direction(), f.XDirection());
    gp_Trsf rigid;
    rigid.SetDisplacement(start, moved);
    const occ::handle<Geom_Surface> placed = BRep_Tool::Surface(face);
    if (placed.IsNull()) {
      return std::nullopt;
    }
    return detail::LaidFace{occ::down_cast<Geom_Surface>(placed->Transformed(rigid)), {}};
  };
  const double tolerance = 1.0e-7 * std::max(1.0, std::sqrt(box.SquareExtent()));
  // Where the edges meet, the slabs between the planes there.
  std::vector<double> joints;
  for (const double joint : frames->joints()) {
    const double a = joint - s0;
    if (a > -s0 + near && a < length - s0 - near) {
      joints.push_back(a);
    }
  }
  const double wide = 2.0 * std::sqrt(box.SquareExtent()) + 1.0;
  const auto bent_between = [&](std::vector<double> cuts) -> ShapePtr {
    if (cuts.empty()) {
      return detail::mapped_solid(*straight, bend, caps, tolerance);
    }
    cuts.insert(cuts.begin(), -s0 - wide);
    cuts.push_back(length - s0 + wide);
    std::vector<ShapePtr> pieces;
    for (std::size_t i = 0; i + 1 < cuts.size(); ++i) {
      // The slab: a large face of the profile's plane moved a = cuts[i] along
      // the extrusion, swept to a = cuts[i + 1].
      // (Its middle where the middle of the extrusions' box falls on it.)
      const gp_Pnt on = spec.frame.origin.Translated(z0 * cuts[i]);
      const gp_Pnt middle((xmin + xmax) / 2.0, (ymin + ymax) / 2.0, (zmin + zmax) / 2.0);
      const gp_Pln base(middle.Translated(normal * -normal.Dot(gp_Vec(on, middle))), gp_Dir(normal));
      const TopoDS_Face face = BRepBuilderAPI_MakeFace(base, -wide, wide, -wide, wide).Face();
      BRepPrimAPI_MakePrism slab(face, z0 * (cuts[i + 1] - cuts[i]));
      slab.Build();
      if (!slab.IsDone()) {
        return nullptr;
      }
      BRepAlgoAPI_Common common;
      NCollection_List<TopoDS_Shape> arguments;
      arguments.Append(straight->occt());
      NCollection_List<TopoDS_Shape> tools;
      tools.Append(slab.Shape());
      common.SetArguments(arguments);
      common.SetTools(tools);
      common.SetNonDestructive(true);
      detail::build(common);
      if (!common.IsDone() || common.HasErrors() || common.Shape().IsNull()) {
        return nullptr;
      }
      detail::FaceNamer namer(common.Shape());
      namer.carry(common, *straight);
      const ShapePtr cut = namer.shape();
      if (!(detail::volume_of(cut->occt()) > 0.0)) {
        continue;
      }
      const ShapePtr bent = detail::mapped_solid(*cut, bend, caps, tolerance);
      if (!bent) {
        return nullptr;
      }
      pieces.push_back(bent);
    }
    if (pieces.empty()) {
      return nullptr;
    }
    if (pieces.size() == 1) {
      return pieces.front();
    }
    // The pieces meet on the same planes, their edges there within the
    // bend's tolerance of each other.
    for (const double fuzzy : {0.0, 10.0 * tolerance}) {
      try {
        const ShapePtr joined = detail::fused(pieces, "the sweep", true, fuzzy);
        if (joined && !joined->occt().IsNull() && detail::is_valid(joined->occt())) {
          return joined;
        }
      } catch (const Cancelled&) {
        throw;
      } catch (const std::runtime_error& error) {
        if (std::string(error.what()).find("out of memory") != std::string::npos) {
          throw;
        }
      }
    }
    return nullptr;
  };
  // (mitcad#7054) Where a curve of the path comes back near itself its bend
  // can pass through itself: cut there as well, and the pieces' union taken
  // where they overlap. (Between the curves the union does it already.)
  const std::vector<double> returns = returning_places(*frames, s0, length, reach);
  if (returns.empty()) {
    return bent_between(joints);
  }
  const ShapePtr whole = bent_between(joints);
  if (!whole) {
    return nullptr;
  }
  std::vector<double> all = joints;
  for (const double a : returns) {
    if (std::none_of(joints.begin(), joints.end(), [&](double b) { return std::abs(a - b) <= 1.0e-6 * length; })) {
      all.push_back(a);
    }
  }
  std::sort(all.begin(), all.end());
  const ShapePtr united = bent_between(all);
  if (!united || !holds_less(*united, *whole)) {
    return united ? whole : nullptr;
  }
  if (variation.resolved != nullptr) {
    *variation.resolved = true;
  }
  return united;
}

ShapePtr varied_sweep(const SweepSpec& spec, const std::vector<detail::SweepFace>& faces,
                      const TopoDS_Wire& part, double at, const Variation& variation, const Range& range);

// (mitcad#4681) The messages of a taper along a path with corners, as
// core/model-base's KernelError lists them for the translations.
constexpr const char* kTaperTurnsBack =
    "the Taper Angle cannot be carried round a corner where the path turns back on itself";
constexpr const char* kTaperRunsNotJoined =
    "the Taper Angle could not be carried round the corners of the path: the swept runs between them could not "
    "be joined";
// (mitcad#4681) A taper with the parallel orientation, and one that closes
// the profile where how far along the path cannot be told.
constexpr const char* kTaperParallel =
    "a Taper Angle is not taken with the Parallel orientation, which keeps the profile's direction along the "
    "path: set Orientation to Perpendicular or the Taper Angle to 0";
constexpr const char* kTaperClosesSomewhere =
    "the Taper Angle closes the profile, or a part of it, before the end of the sweep; make the Taper Angle "
    "closer to zero or the path shorter";

// (mitcad#4681) How far along the path from the profile a narrowing taper
// closes it (or a part of it), or a widening one a hole or a notch of it:
// where the profile's offset by that far times the taper's tangent first
// fails (offset_loops, as the copies along the path are offset), to a
// millionth of the profile's size. None where no offset within the
// profile's size fails.
std::optional<double> closing_run(const std::vector<detail::SweepFace>& faces, double taper) {
  const double slope = std::tan(std::abs(taper));
  if (!(slope > 0.0)) {
    return std::nullopt;
  }
  const double way = taper < 0.0 ? -1.0 : 1.0;
  std::optional<double> nearest;
  for (const detail::SweepFace& face : faces) {
    const std::vector<NamedWire> loops = detail::face_loops(face.face, face.edges);
    const auto holds = [&](double distance) {
      try {
        OCC_CATCH_SIGNALS
        offset_loops(face.face, loops, way * distance);
        return true;
      } catch (const std::invalid_argument&) {
        return false;
      } catch (const Standard_Failure&) {
        return false;
      }
    };
    const Bnd_Box box = detail::bounds_of(face.face);
    double high = (box.IsVoid() ? 0.0 : std::sqrt(box.SquareExtent())) + 1.0;
    if (holds(high)) {
      continue;
    }
    double low = 0.0;
    for (int i = 0; i < 64 && high - low > 1.0e-6 * high; ++i) {
      const double middle = (low + high) / 2.0;
      if (holds(middle)) {
        low = middle;
      } else {
        high = middle;
      }
    }
    const double run = high / slope;
    if (!nearest || run < *nearest) {
      nearest = run;
    }
  }
  return nearest;
}

// A length or another number in words: up to `decimals` decimals, no trailing
// zeros.
std::string length_text(double value, int decimals = 3) {
  char text[64];
  std::snprintf(text, sizeof text, "%.*f", decimals, value);
  std::string out = text;
  while (!out.empty() && out.back() == '0') {
    out.pop_back();
  }
  if (!out.empty() && out.back() == '.') {
    out.pop_back();
  }
  return out == "-0" ? "0" : out;
}

// (mitcad#4681) The refusal of a taper that closes the profile (or, wider,
// a hole or notch of it) before the end of the sweep, with how far along
// the path from the profile it does (closing_run); the texts as
// core/model-base's KernelError lists them for the translations.
std::string taper_closes_message(const std::vector<detail::SweepFace>& faces, double taper) {
  std::optional<double> run;
  try {
    run = closing_run(faces, taper);
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    run.reset();
  }
  if (!run) {
    return kTaperClosesSomewhere;
  }
  const std::string at = length_text(*run);
  if (taper < 0.0) {
    return "the narrowing Taper Angle closes the profile, or a part of it, " + at +
           " mm along the path from it, before the end of the sweep; make the Taper Angle closer to zero or the "
           "path shorter";
  }
  return "the widening Taper Angle closes a hole or a notch of the profile " + at +
         " mm along the path from it, before the end of the sweep; make the Taper Angle closer to zero or the "
         "path shorter";
}

// The faces moved rigidly, each edge with its names.
std::vector<detail::SweepFace> moved_faces(const std::vector<detail::SweepFace>& faces, const gp_Trsf& move) {
  std::vector<detail::SweepFace> result;
  for (const detail::SweepFace& face : faces) {
    BRepBuilderAPI_Transform transform(face.face, move, true);
    detail::SweepFace copy;
    copy.face = TopoDS::Face(transform.Shape());
    for (const auto& [edge, name] : face.edges) {
      copy.edges.emplace_back(TopoDS::Edge(transform.ModifiedShape(edge)), name);
    }
    copy.regions = face.regions;
    result.push_back(std::move(copy));
  }
  return result;
}

// (mitcad#4681) One side of a corner's mitre: the section there (the
// faces' loops offset by `lean`, as the taper has them at the corner) run
// straight on along `along` by `run_on`, and the part of that on the side
// of the mitre plane through `corner` that `mitre` points away from. Its
// sides are named after the profile's edges; no caps. Null where none of
// it lies on that side. `reach`: how far the section reaches from the
// corner.
ShapePtr mitre_half(const std::vector<detail::SweepFace>& faces, double lean, const gp_Dir& along,
                    const gp_Pnt& corner, const gp_Dir& mitre, double run_on, double reach) {
  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(along) * run_on);
  std::vector<ShapePtr> prisms;
  for (const detail::SweepFace& face : faces) {
    const std::vector<NamedWire> loops = detail::face_loops(face.face, face.edges);
    const std::vector<NamedWire> shaped =
        std::abs(lean) > Precision::Confusion() ? offset_loops(face.face, loops, lean) : loops;
    std::vector<ShapePtr> solids;
    for (const NamedWire& loop : shaped) {
      BRepBuilderAPI_Transform moved_on(loop.wire, shift, true);
      const std::vector<TopoDS_Shape> sections{loop.wire, moved_on.Shape()};
      solids.push_back(detail::through_sections(sections, loop, NameList{}, NameList{}, true, false));
    }
    if (solids.empty()) {
      continue;
    }
    prisms.push_back(detail::with_holes(solids.front(), {solids.begin() + 1, solids.end()}, "the sweep"));
  }
  if (prisms.empty()) {
    return nullptr;
  }
  const ShapePtr prism = detail::fused(prisms, "the sweep");
  // The half of space on the far side of the mitre plane from `mitre`.
  const double wide = 2.0 * (run_on + reach) + 1.0;
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(gp_Pln(corner, mitre), -wide, wide, -wide, wide).Face();
  BRepPrimAPI_MakePrism half(base, gp_Vec(mitre) * -wide);
  half.Build();
  if (!half.IsDone()) {
    throw std::runtime_error(kTaperRunsNotJoined);
  }
  BRepAlgoAPI_Common common;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(prism->occt());
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(half.Shape());
  common.SetArguments(arguments);
  common.SetTools(tools);
  common.SetNonDestructive(true);
  detail::build(common);
  if (!common.IsDone() || common.HasErrors() || common.Shape().IsNull()) {
    throw std::runtime_error(kTaperRunsNotJoined);
  }
  if (!(detail::volume_of(common.Shape()) > 0.0)) {
    return nullptr;
  }
  detail::FaceNamer namer(common.Shape());
  namer.carry(common, *prism);
  return namer.shape();
}

// The runs and corners of a part of a path whose edges meet at corners, as a
// taper is carried along it from the profile at one end of the part
// (mitcad#4681; open curves likewise, mitcad#7216).
struct TaperRun {
  double from = 0.0; // along the part
  double to = 0.0;
  double near_end = 0.0; // the end towards the profile, and the other
  double far_end = 0.0;
  gp_Trsf placed; // takes the profile to its copy at near_end
};

// The corner at a run's far end.
struct TaperCorner {
  gp_Pnt point;
  gp_Dir into; // the way the sweep runs into the corner, and out of it
  gp_Dir out;
  double turn = 0.0;  // the angle between them
  double along = 0.0; // how far along the path from the profile
  gp_Trsf there;      // takes the profile to its copy before the turn
  gp_Trsf rotation;   // the turn
  gp_Dir mitre;       // the normal of the plane halving the corner
};

struct CorneredPart {
  double s0 = 0.0;
  std::vector<TaperRun> runs;       // from the profile on
  std::vector<TaperCorner> corners; // corners[k] between runs k and k + 1
};

// None where the part has no corners or the profile (at `s0` along it) is at
// neither end. At a corner the copy turns with the path about the axis
// square to both tangents (the least turn), so its frame runs on as the
// frames along a smooth run do.
std::optional<CorneredPart> cornered_part(const Spine& spine, double s0) {
  const double length = spine.length();
  const double inside = 1e-9 * std::max(1.0, length);
  struct Bend {
    double s = 0.0;
    gp_Dir before;
    gp_Dir after;
  };
  std::vector<Bend> bends;
  for (int i = 1; i < spine.edge_count(); ++i) {
    const gp_Dir before = spine.edge_tangent(i - 1, spine.edge_length(i - 1));
    const gp_Dir after = spine.edge_tangent(i, 0.0);
    const double s = spine.edge_start(i);
    if (before.Angle(after) > kCornerTurn && s > inside && s < length - inside) {
      bends.push_back({s, before, after});
    }
  }
  const bool forward = s0 <= inside;
  if (bends.empty() || (!forward && s0 < length - inside)) {
    return std::nullopt;
  }
  std::vector<double> bounds{0.0};
  for (const Bend& bend : bends) {
    bounds.push_back(bend.s);
  }
  bounds.push_back(length);
  const std::size_t count = bounds.size() - 1;
  const gp_Dir t0 = spine.tangent(s0);
  const gp_Ax3 profile_frame(spine.point(s0), t0, detail::any_normal(t0));
  CorneredPart part;
  part.s0 = s0;
  // The copy of the profile's frame where the run starts (from the
  // profile's side), carried along the runs and turned at the corners.
  gp_Ax3 frame = profile_frame;
  for (std::size_t k = 0; k < count; ++k) {
    const std::size_t r = forward ? k : count - 1 - k;
    TaperRun run;
    run.from = bounds[r];
    run.to = bounds[r + 1];
    run.near_end = forward ? run.from : run.to;
    run.far_end = forward ? run.to : run.from;
    run.placed.SetDisplacement(profile_frame, frame);
    part.runs.push_back(run);
    if (k + 1 == count) {
      break;
    }
    // The frame carried to the run's far end, at the corner.
    const Spine run_spine(spine.part(run.from, run.to));
    frame = detail::follow_frames(run_spine, run.near_end - run.from, frame.XDirection(), {run.far_end - run.from})
                .front();
    const Bend& bend = bends[forward ? r : r - 1];
    TaperCorner corner;
    corner.into = forward ? bend.before : bend.after.Reversed();
    corner.out = forward ? bend.after : bend.before.Reversed();
    corner.turn = corner.into.Angle(corner.out);
    if (corner.turn > kPi - 1.0e-3) {
      throw std::invalid_argument(kTaperTurnsBack);
    }
    corner.point = frame.Location();
    corner.along = std::abs(run.far_end - s0);
    corner.there.SetDisplacement(profile_frame, frame);
    corner.rotation.SetRotation(gp_Ax1(corner.point, corner.into.Crossed(corner.out)), corner.turn);
    corner.mitre = gp_Dir(gp_Vec(corner.into) + gp_Vec(corner.out));
    part.corners.push_back(corner);
    frame = frame.Transformed(corner.rotation);
  }
  return part;
}

// The farthest corner of the shape's bounds from `point`.
double bounds_reach(const TopoDS_Shape& shape, const gp_Pnt& point) {
  const Bnd_Box box = detail::bounds_of(shape);
  double xmin = 0.0, ymin = 0.0, zmin = 0.0, xmax = 0.0, ymax = 0.0, zmax = 0.0;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  double farthest = 0.0;
  for (const double x : {xmin, xmax}) {
    for (const double y : {ymin, ymax}) {
      for (const double z : {zmin, zmax}) {
        farthest = std::max(farthest, point.Distance(gp_Pnt(x, y, z)));
      }
    }
  }
  return farthest;
}

// How far a section that reaches `reach` from a corner runs on along a
// tangent there to be past the plane halving the corner everywhere.
double mitre_run_on(double reach, double turn) { return reach * (1.0 + std::tan(turn / 2.0)) + 1.0; }

// A taper alone along a path whose edges meet at corners (mitcad#4681),
// where lofted_sweep, made for a smooth path, would round the corners over
// and the retries for a closing taper decline: each smooth run between the
// corners is swept on its own (varied_sweep), from a copy of the profile
// placed where the run starts and offset by the taper so far (the taper
// carried on from the run before), and the runs and the mitres between
// them fused. At a corner the copy turns with the path (cornered_part);
// the mitre is the section at the corner run straight on along each tangent
// to the plane that halves the corner, as the plain sweep's mitred corners
// (the section keeps its size across the corner, as the path's length does
// not grow there). The runs' caps where they meet have no names. The profile
// lies at one end of the part (with the profile inside it sweep() sweeps each
// side on its own). Null unless the variation is a taper only and the part
// has corners. (Open curves: add_cornered_walls.)
ShapePtr cornered_taper_sweep(const SweepSpec& spec, const std::vector<detail::SweepFace>& faces,
                              const TopoDS_Wire& part, double at, const Variation& variation, const Range& range) {
  if (!taper_alone(variation) || variation.carried != 0.0 || range.around || faces.empty()) {
    return nullptr;
  }
  const Spine spine(part);
  const double length = spine.length();
  const std::optional<CorneredPart> cornered = cornered_part(spine, std::clamp(at - range.from, 0.0, length));
  if (!cornered) {
    return nullptr;
  }
  const double slope = std::tan(variation.taper);
  const Bnd_Box profile_box = box_of(faces);
  const double size = profile_box.IsVoid() ? 0.0 : std::sqrt(profile_box.SquareExtent());
  const double inside = 1e-9 * std::max(1.0, length);
  std::vector<ShapePtr> parts;
  for (std::size_t k = 0; k < cornered->runs.size(); ++k) {
    const TaperRun& along = cornered->runs[k];
    Variation run = variation;
    run.carried = std::abs(along.near_end - cornered->s0);
    run.from = variation.from + along.from;
    Range run_range = range;
    run_range.from = range.from + along.from;
    run_range.to = range.from + along.to;
    run_range.first_cap = range.first_cap && along.from <= inside;
    run_range.last_cap = range.last_cap && along.to >= length - inside;
    parts.push_back(varied_sweep(spec, k == 0 ? faces : moved_faces(faces, along.placed),
                                 spine.part(along.from, along.to), range.from + along.near_end, run, run_range));
    if (k == cornered->corners.size()) {
      break;
    }
    // The section at the corner, before and after the turn, each run on to
    // the plane halving the corner.
    const TaperCorner& corner = cornered->corners[k];
    const std::vector<detail::SweepFace> before = moved_faces(faces, corner.there);
    const std::vector<detail::SweepFace> after = moved_faces(before, corner.rotation);
    const double lean = corner.along * slope;
    double reach = 0.0;
    for (const detail::SweepFace& face : before) {
      reach = std::max(reach, bounds_reach(face.face, corner.point));
    }
    reach += std::abs(lean);
    const double run_on = mitre_run_on(reach, corner.turn);
    if (ShapePtr half = mitre_half(before, lean, corner.into, corner.point, corner.mitre, run_on, reach)) {
      parts.push_back(half);
    }
    if (ShapePtr half =
            mitre_half(after, lean, corner.out.Reversed(), corner.point, corner.mitre.Reversed(), run_on, reach)) {
      parts.push_back(half);
    }
  }
  // The runs and the mitres meet on the same planes, their edges there
  // within the loft's tolerance of each other.
  const double tolerance = 1.0e-7 * std::max(1.0, size + length);
  for (const double fuzzy : {0.0, 10.0 * tolerance}) {
    try {
      const ShapePtr joined = detail::fused(parts, "the sweep", true, fuzzy);
      if (joined && !joined->occt().IsNull() && detail::is_valid(joined->occt())) {
        return joined;
      }
    } catch (const Cancelled&) {
      throw;
    } catch (const std::runtime_error& error) {
      if (std::string(error.what()).find("out of memory") != std::string::npos) {
        throw;
      }
    }
  }
  throw std::runtime_error(kTaperRunsNotJoined);
}

ShapePtr varied_sweep(const SweepSpec& spec, const std::vector<detail::SweepFace>& faces,
                      const TopoDS_Wire& part, double at, const Variation& variation,
                      const Range& range) {
  // (mitcad#4681) A taper along a path with corners: run by run.
  if (ShapePtr cornered = cornered_taper_sweep(spec, faces, part, at, variation, range)) {
    return cornered;
  }
  try {
    return lofted_sweep(spec, faces, part, at, variation, range);
  } catch (const std::invalid_argument& error) {
    if (std::string(error.what()).find(kTaperCloses) == std::string::npos) {
      throw;
    }
    if (ShapePtr straight = straight_taper_sweep(spec, faces, part, at, variation, range)) {
      return straight;
    }
    if (ShapePtr curved = curved_taper_sweep(spec, faces, part, at, variation, range)) {
      return curved;
    }
    throw;
  }
}

// The arc lengths inside the spine where its tangent turns through the
// plane at right angles to `normal`: where the spine's distance along
// `normal` stops growing or shrinking (a turn back, or an inflection).
std::vector<double> turns(const Spine& spine, const gp_Dir& normal) {
  const double length = spine.length();
  const double snap = std::max(1e-9 * std::max(1.0, length), Precision::Confusion());
  const auto along = [&](double s) { return gp_Vec(spine.tangent(s)).Dot(gp_Vec(normal)); };
  const double flat = 1e-9;
  const int count = 64 * spine.edge_count();
  std::vector<double> found;
  double last = 0.0;  // the last sample off the plane
  double value = 0.0; // and its value
  for (int i = 0; i <= count; ++i) {
    const double s = length * i / count;
    const double v = along(s);
    if (std::abs(v) <= flat) {
      continue;
    }
    if (value != 0.0 && (v < 0.0) != (value < 0.0)) {
      double a = last;
      double b = s;
      for (int k = 0; k < 100 && b - a > 1e-13 * std::max(1.0, length); ++k) {
        const double m = (a + b) / 2.0;
        const double vm = along(m);
        if (std::abs(vm) > flat && (vm < 0.0) == (value < 0.0)) {
          a = m;
        } else {
          b = m;
        }
      }
      const double turn = (a + b) / 2.0;
      if (turn > snap && turn < length - snap && (found.empty() || turn - found.back() > snap)) {
        found.push_back(turn);
      }
    }
    last = s;
    value = v;
  }
  return found;
}

// The parallel orientation: the profile moved along the part without
// turning. Where the part turns back through the profile's plane its copies
// would pass through the sweep's own sides, so the part is swept in pieces
// between those places, each moving one way along the profile's normal,
// and the pieces are fused. A piece ending where the part turns back keeps
// its cap there, named turn(<region>).
ShapePtr parallel_sweep(const SweepSpec& spec, const std::vector<detail::SweepFace>& faces,
                        const TopoDS_Wire& part, const PipeMode& mode, double at, const Range& range) {
  const Spine spine(part);
  const double length = spine.length();
  const double s0 = std::clamp(at - range.from, 0.0, length);
  const gp_Dir normal = spec.frame.normal();
  std::vector<double> ends{0.0};
  for (const double turn : turns(spine, normal)) {
    ends.push_back(turn);
  }
  ends.push_back(length);
  std::vector<ShapePtr> parts;
  for (const detail::SweepFace& face : faces) {
    const auto [first, last] = cap_order(range, detail::cap_names(spec.feature, "start", face),
                                         detail::cap_names(spec.feature, "end", face));
    const NameList turn = detail::cap_names(spec.feature, "turn", face);
    const std::vector<NamedWire> loops = detail::face_loops(face.face, face.edges);
    for (std::size_t k = 0; k + 1 < ends.size(); ++k) {
      const double a = ends[k];
      const double b = ends[k + 1];
      const bool whole = ends.size() == 2;
      // A piece that keeps within the profile's plane adds nothing.
      if (!whole && std::abs(gp_Vec(spine.point(a), spine.point(b)).Dot(gp_Vec(normal))) <=
                        Precision::Confusion()) {
        continue;
      }
      const TopoDS_Wire piece = whole ? part : spine.part(a, b);
      // The profile moved to the piece: where it is, else the piece's
      // middle, which only one place of the piece lies level with.
      const double place = s0 >= a && s0 <= b ? s0 : (a + b) / 2.0;
      gp_Trsf move;
      move.SetTranslation(spine.point(s0), spine.point(place));
      const gp_GTrsf transformation(move);
      const auto loop = [&](std::size_t l) {
        return place == s0 ? loops[l] : moved(loops[l], transformation, false);
      };
      const ShapePtr outer = detail::pipe_shell(loop(0), piece, mode, k == 0 ? first : turn,
                                                k + 2 == ends.size() ? last : turn);
      std::vector<ShapePtr> holes;
      for (std::size_t l = 1; l < loops.size(); ++l) {
        holes.push_back(detail::pipe_shell(loop(l), piece, mode, {}, {}));
      }
      parts.push_back(detail::with_holes(outer, holes, "the sweep"));
    }
  }
  return detail::fused(parts, "the sweep");
}

// How far a path may be from the guide surface it lies on, mm.
constexpr double kOnGuide = 1.0e-4;

// How far the curve that gives a path beside its guide surfaces their
// normal runs from the path (mm; mitcad#161).
constexpr double kBesideGuide = 1.0;

// The tolerance of the swept surfaces (`detail::pipe_shell`'s default), mm.
constexpr double kPipeTolerance = 1.0e-4;

// The tolerance of a sweep along a Frenet, auxiliary or constant binormal
// frame (mitcad#539), mm: OCCT's confusion, as fine as the pipes of those
// modes that `.FCStd` files store (at 1e-4 a bar turned by an auxiliary
// spine held 800.0015 of its 800 mm³, 1.9e-6 of it too much).
constexpr double kFramedTolerance = 1.0e-7;

// How far the tangent of a closed path in no plane must keep from the axis
// the path winds round (the sine of the angle between them) for a section
// with corners to keep its angle to that axis all round (mitcad#2863).
constexpr double kWindingClearance = 0.2;

// How far (radians) a closed path turns at most where its curves meet and
// where it closes.
double greatest_turn(const Spine& spine) {
  double turn = 0.0;
  const int edges = spine.edge_count();
  for (int i = 0; i < edges; ++i) {
    const gp_Dir out = spine.edge_tangent(i, spine.edge_length(i));
    const gp_Dir in = spine.edge_tangent((i + 1) % edges, 0.0);
    turn = std::max(turn, out.Angle(in));
  }
  return turn;
}

// (mitcad#2863) The axis a whole closed path in no plane winds round: the
// direction of the loop's vector area (half the sum of p x dp over it),
// where the path is smooth where its curves meet (and where it closes) and
// its tangent keeps clear of that axis all round (kWindingClearance). Swept
// with the axis as a fixed binormal (`binormal_support`), each frame
// depends on the tangent alone (the tangent, the level normal axis x
// tangent and the axis made square to the tangent), so a section with
// corners comes back to itself where the path closes and its sides meet
// there; along the corrected Frenet frame it comes back turned about the
// path. None for any other path.
std::optional<gp_Dir> winding_axis(const Spine& spine) {
  const double length = spine.length();
  if (!spine.closed() || spine.plane_normal() || length <= Precision::Confusion()) {
    return std::nullopt;
  }
  if (greatest_turn(spine) > detail::kBinormalKink) {
    return std::nullopt;
  }
  constexpr std::size_t kStations = 1024;
  std::vector<gp_XYZ> points;
  points.reserve(kStations);
  gp_XYZ centre(0.0, 0.0, 0.0);
  for (std::size_t i = 0; i < kStations; ++i) {
    points.push_back(spine.point(length * static_cast<double>(i) / static_cast<double>(kStations)).XYZ());
    centre += points.back();
  }
  centre /= static_cast<double>(kStations);
  gp_XYZ area(0.0, 0.0, 0.0);
  for (std::size_t i = 0; i < kStations; ++i) {
    area += (points[i] - centre).Crossed(points[(i + 1) % kStations] - centre);
  }
  // (A loop that encloses next to nothing round any axis: a figure of eight.)
  if (area.Modulus() <= 1.0e-6 * length * length) {
    return std::nullopt;
  }
  const gp_Dir axis(area);
  for (std::size_t i = 0; i < kStations; ++i) {
    const gp_Dir tangent = spine.tangent(length * (static_cast<double>(i) + 0.5) / static_cast<double>(kStations));
    if (gp_Vec(tangent).Crossed(gp_Vec(axis)).Magnitude() < kWindingClearance) {
      return std::nullopt;
    }
  }
  return axis;
}

// A second method for circles about a whole closed path in no plane, where
// the sweep along the corrected Frenet frame is unsound: that frame can come
// back turned about the path where it closes. A circle about the path sweeps
// the same solid along any frame, so frames that close there are taken.
// `whole` sweeps the circles, lying at the path's start, along a wire with a
// mode. Empty for a path it has no method for. `path` outlives the result.
std::function<ShapePtr()> closing_circles(const Path& curves, const Spine& path,
                                          const std::function<ShapePtr(const TopoDS_Wire&, const PipeMode&)>& whole) {
  if (curves.size() == 1 && curves.front().curve.kind == ModelCurveKind::BSpline) {
    // The corrected frame can return rotated at the seam of a spatial
    // spline. The Frenet frame changes the seam's orientation without
    // changing the circular cross-section.
    return [&path, whole] {
      PipeMode frenet;
      frenet.kind = PipeMode::Kind::ClosedCircularFrenet;
      return whole(path.wire(), frenet);
    };
  }
  if (curves.size() > 1) {
    // (mitcad#6788) The same round a loop in several pieces (a crossing
    // cut where it runs over a face's seam). Their curvatures agree only
    // within their approximation where they meet, so the Frenet frame can
    // come back turned as well. The frames square to the axis the loop
    // winds round, as a section with corners has (mitcad#2863), depend on
    // the tangent alone, which the pieces share there.
    return [&path, whole] {
      const std::optional<gp_Dir> winding = winding_axis(path);
      if (!winding) {
        throw std::runtime_error("the closed path winds round no axis");
      }
      TopoDS_Wire carrier;
      PipeMode level_mode;
      level_mode.kind = PipeMode::Kind::Support;
      level_mode.support = detail::binormal_support(path.wire(), *winding, carrier);
      level_mode.check_fit = true;
      return whole(carrier, level_mode);
    };
  }
  return {};
}

// (mitcad#6896) The profiles of a sweep round a whole closed path carried
// from arc length `at` along it, where they lie, to its start, when each of
// their loops is a circle about the path within `tolerance` (its centre and
// its rim); none for any other profile. Such circles sweep the same solid
// from either point. None either where the path turns a corner, one that
// moves the rims by more than `tolerance`: such a sweep is built in pieces
// at its corners (pipe_folds.hpp).
std::optional<std::vector<detail::SweptProfile>> circles_at_start(const std::vector<detail::SweptProfile>& profiles,
                                                                  const Spine& path, double at, double tolerance) {
  const gp_Pnt centre = path.point(at);
  const gp_Dir tangent = path.tangent(at);
  const gp_Dir along = path.tangent(0.0);
  const gp_Ax3 start(path.point(0.0), along, detail::any_normal(along));
  const double half_turn = std::tan(greatest_turn(path) / 2.0);
  std::vector<detail::SweptProfile> carried;
  for (const detail::SweptProfile& profile : profiles) {
    detail::SweptProfile at_start;
    at_start.first = profile.first;
    at_start.last = profile.last;
    for (const NamedWire& loop : profile.loops) {
      TopExp_Explorer edges(loop.wire, TopAbs_EDGE);
      if (!edges.More()) {
        return std::nullopt;
      }
      const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
      edges.Next();
      if (edges.More() || curve.GetType() != GeomAbs_Circle) {
        return std::nullopt;
      }
      const gp_Circ rim = curve.Circle();
      const double lean = gp_Vec(rim.Axis().Direction()).Crossed(gp_Vec(tangent)).Magnitude() * rim.Radius();
      if (rim.Location().Distance(centre) > tolerance || lean > tolerance || rim.Radius() * half_turn > tolerance) {
        return std::nullopt;
      }
      gp_Trsf motion;
      motion.SetDisplacement(gp_Ax3(rim.Position()), start);
      at_start.loops.push_back(moved(loop, gp_GTrsf(motion), false));
    }
    carried.push_back(at_start);
  }
  return carried;
}

// The faces of a sweep's guide surfaces (every piece of each name).
std::vector<TopoDS_Face> guide_faces(const std::vector<GuideFace>& guide) {
  std::vector<TopoDS_Face> faces;
  for (const GuideFace& g : guide) {
    if (!g.body) {
      throw std::invalid_argument("a guide surface's body is missing");
    }
    const std::vector<int> found = g.body->find_faces(g.face);
    if (found.empty()) {
      throw std::invalid_argument(
          face_error(g.face, "a guide surface does not exist", "guide surface " + g.face + " does not exist"));
    }
    for (const int i : found) {
      faces.push_back(g.body->face(i));
    }
  }
  return faces;
}

// Guided sweeps that pass over themselves (mitcad#161).

// Where a sweep of sections reaching `reach` from the spine passes over
// itself (a thread's profile taller than its pitch, swept along the
// thread): the arc lengths that cut the spine into pieces none of which
// comes back within two reaches of itself, {0, length} when it does not.
std::vector<double> overlap_cuts(const Spine& spine, double reach) {
  const double length = spine.length();
  if (reach <= 0.0 || length <= 4.0 * reach) {
    return {0.0, length};
  }
  const double step = std::max(std::min(reach / 2.0, length / 16.0), length / 4000.0);
  const int n = static_cast<int>(std::ceil(length / step));
  std::vector<gp_Pnt> points;
  for (int i = 0; i <= n; ++i) {
    points.push_back(spine.point(length * i / n));
  }
  // The shortest stretch of the spine between two points farther apart
  // along it than four reaches but within two reaches of each other.
  double shortest = length;
  for (int i = 0; i <= n; ++i) {
    for (int j = i + 1; j <= n; ++j) {
      const double along = length * (j - i) / n;
      if (along > 4.0 * reach && along < shortest && points[i].Distance(points[j]) < 2.0 * reach) {
        shortest = along;
      }
    }
  }
  if (shortest >= length) {
    return {0.0, length};
  }
  // (Pieces shorter than that stretch: as few as there can be.)
  const int pieces = static_cast<int>(std::ceil(length / (0.9 * shortest)));
  std::vector<double> cuts;
  for (int k = 0; k <= pieces; ++k) {
    cuts.push_back(length * k / pieces);
  }
  return cuts;
}

// Guided sweeps along a helix (mitcad#2836).

// How far a path may run from a helix to be swept as one, mm (the swept
// surfaces' tolerance).
constexpr double kOnHelix = 1.0e-4;
// How far (radians) the frame of the guide surfaces' normal may turn from
// the frame the screw motion carries along, for the sweep to be that
// motion: the profile's points move less than a thousandth of their
// distance from the path. (A thread's B-spline flank gave its normal
// 1.6e-4 rad off along a crest: 0.9 micrometres at the profile's reach.)
constexpr double kScrewFrame = 1.0e-3;
// The turns of a piece of a sweep along a helix that passes over itself,
// at most (as the helix feature's pieces, kSpineTurns: every face winds
// less than half way round the axis, which the booleans fusing the pieces
// need).
constexpr double kHelixPiece = 1.0 / 3.0;

// A helix: the point at arc length s of a path is its point at 0 turned
// `turn` s radians about `axis` (right hand; negative for a left-handed
// helix) and moved `rise` s along it.
struct PathHelix {
  gp_Ax1 axis;
  double radius = 0.0;
  double turn = 0.0;
  double rise = 0.0;
};

// The screw motion of the helix from arc length `from` to `to`.
gp_Trsf helix_motion(const PathHelix& helix, double from, double to) {
  gp_Trsf turn;
  turn.SetRotation(helix.axis, helix.turn * (to - from));
  gp_Trsf rise;
  rise.SetTranslation(gp_Vec(helix.axis.Direction()) * (helix.rise * (to - from)));
  return rise * turn;
}

// The helix the path runs along within `tolerance`, if it does (a helix
// of any pitch, a circle's arc too): the tangents of a helix all make one
// angle with its axis, so the differences between them lie square to it;
// its points seen along the axis lie on a circle about it, and their
// turn and rise grow in proportion to the arc length.
std::optional<PathHelix> path_helix(const Spine& spine, double tolerance) {
  const double length = spine.length();
  const int n = std::max(256, 64 * spine.edge_count());
  std::vector<gp_Pnt> points;
  std::vector<gp_Vec> tangents;
  for (int i = 0; i <= n; ++i) {
    const double s = length * i / n;
    points.push_back(spine.point(s));
    tangents.emplace_back(spine.tangent(s));
  }
  const gp_Vec& t0 = tangents.front();
  std::size_t far = 0;
  for (std::size_t i = 1; i < tangents.size(); ++i) {
    if ((tangents[i] - t0).Magnitude() > (tangents[far] - t0).Magnitude()) {
      far = i;
    }
  }
  const gp_Vec spread = tangents[far] - t0;
  if (spread.Magnitude() < 1.0e-3) {
    return std::nullopt;
  }
  gp_Vec across;
  for (const gp_Vec& t : tangents) {
    const gp_Vec normal = spread.Crossed(t - t0);
    if (normal.Magnitude() > across.Magnitude()) {
      across = normal;
    }
  }
  if (across.Magnitude() < 1.0e-6) {
    return std::nullopt;
  }
  gp_Dir axis(across);
  if (t0.Dot(gp_Vec(axis)) < 0.0) {
    axis.Reverse();
  }
  const double slope = t0.Dot(gp_Vec(axis));
  for (const gp_Vec& t : tangents) {
    if (std::abs(t.Dot(gp_Vec(axis)) - slope) > 1.0e-4) {
      return std::nullopt;
    }
  }
  // The circle through the points seen along the axis (least squares of
  // x^2 + y^2 + d x + e y + f = 0).
  const gp_Dir e1 = detail::any_normal(axis);
  const gp_Dir e2 = axis.Crossed(e1);
  const gp_Pnt origin = points.front();
  gp_Mat normal_matrix(0, 0, 0, 0, 0, 0, 0, 0, 0);
  gp_XYZ right(0, 0, 0);
  for (const gp_Pnt& p : points) {
    const gp_Vec v(origin, p);
    const gp_XYZ row(v.Dot(gp_Vec(e1)), v.Dot(gp_Vec(e2)), 1.0);
    const double b = -(row.X() * row.X() + row.Y() * row.Y());
    for (int r = 1; r <= 3; ++r) {
      for (int c = 1; c <= 3; ++c) {
        normal_matrix.SetValue(r, c, normal_matrix.Value(r, c) + row.Coord(r) * row.Coord(c));
      }
    }
    right += row * b;
  }
  if (std::abs(normal_matrix.Determinant()) <= gp::Resolution()) {
    return std::nullopt;
  }
  const gp_XYZ solved = right.Multiplied(normal_matrix.Inverted());
  const double cx = -solved.X() / 2.0;
  const double cy = -solved.Y() / 2.0;
  const double squared = cx * cx + cy * cy - solved.Z();
  if (squared <= 0.0) {
    return std::nullopt;
  }
  PathHelix helix;
  helix.radius = std::sqrt(squared);
  const gp_Pnt center = origin.Translated(gp_Vec(e1) * cx + gp_Vec(e2) * cy);
  helix.axis = gp_Ax1(center, axis);
  // The turn about the axis (unwrapped) and the rise along it.
  double angle = 0.0;
  double previous = 0.0;
  for (std::size_t i = 0; i < points.size(); ++i) {
    const gp_Vec v(center, points[i]);
    const double now = std::atan2(v.Dot(gp_Vec(e2)), v.Dot(gp_Vec(e1)));
    if (i > 0) {
      angle += std::remainder(now - previous, kTwoPi);
    }
    previous = now;
  }
  helix.turn = angle / length;
  helix.rise = gp_Vec(points.front(), points.back()).Dot(gp_Vec(axis)) / length;
  for (std::size_t i = 0; i < points.size(); ++i) {
    const double s = length * static_cast<double>(i) / n;
    if (points[i].Distance(points.front().Transformed(helix_motion(helix, 0.0, s))) > tolerance) {
      return std::nullopt;
    }
  }
  return helix;
}

// How far the pieces' swept sides may lie from the analytic surfaces they
// are taken as, mm (the pieces' approximation tolerance; the helix
// feature's kSweepExact).
constexpr double kScrewExact = 1.0e-6;
// The fuzzy value of the pieces' fuse, mm: the caps at the ends have their
// edges on the cylinders the next turn's sides lie on, which the exact fuse
// resolved now into a valid solid, now into a cap whose wire crossed
// itself, as the swept path came in a micrometre apart.
constexpr double kScrewFuzzy = 1.0e-5;

// The pieces of a sweep along a helix fused into one solid, the face pairs
// intersected on all cores. The faces of one surface stay apart: merged,
// the turns' sides on one cylinder became one face winding round the axis
// several times, which does not check valid.
ShapePtr fused_turns(const std::vector<ShapePtr>& parts) {
  if (parts.size() == 1) {
    return parts.front();
  }
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(parts.front()->occt());
  NCollection_List<TopoDS_Shape> tools;
  for (std::size_t i = 1; i < parts.size(); ++i) {
    tools.Append(parts[i]->occt());
  }
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.SetRunParallel(true);
  fuse.SetFuzzyValue(kScrewFuzzy);
  detail::build(fuse);
  if (!fuse.IsDone() || fuse.HasErrors()) {
    throw std::runtime_error("the sweep: the turns could not be fused");
  }
  detail::FaceNamer namer(fuse.Shape());
  for (const ShapePtr& part : parts) {
    namer.carry(fuse, *part);
  }
  return namer.shape();
}

// The guided sweep along a helix whose guide surfaces turn with it (screw
// surfaces about its axis: a thread's flank guiding a sweep along the
// thread): every frame that the screw motion carries along moves the
// profile alike, so the sweep is the profile moved by the screw motion
// (mitcad#2836). Where it passes over itself it is built as the helix
// feature's overlapping turns are: in pieces of at most kHelixPiece turns
// along the exact helix, each from the profile moved by the motion to its
// start, with the axis as the fixed binormal, and the pieces fused. (Swept
// in pieces along the path with the guide surfaces' normal, each piece
// fitted on its own, the turns over each other lay on their cylinders a
// fraction of a micrometre apart, and a thread's six turns took 230 s to
// fuse into an invalid solid.) `at`: the profile's arc length along the
// path; `first`, `last`: the caps' names by face.
ShapePtr screwed_sweep(const PathHelix& helix, const Spine& path, double at,
                       const std::vector<detail::SweepFace>& faces,
                       const std::vector<std::pair<NameList, NameList>>& caps) {
  const double length = path.length();
  const double turns = std::abs(helix.turn) * length / kTwoPi;
  const int count = std::max(1, static_cast<int>(std::ceil(turns / kHelixPiece - 1.0e-9)));
  const gp_Dir axis = helix.axis.Direction();
  // On the unrolled cylinder the helix is a line: `turn` radians and
  // `rise` mm per mm of the path.
  const gp_Vec2d slope(helix.turn, helix.rise);
  const gp_Pnt start = path.point(0.0);
  const gp_Vec offset(helix.axis.Location(), start);
  const double height = offset.Dot(gp_Vec(axis));
  const gp_Vec radial = offset - gp_Vec(axis) * height;
  if (radial.Magnitude() <= Precision::Confusion()) {
    throw std::invalid_argument("the helix of the path has no radius");
  }
  const gp_Ax3 axes(helix.axis.Location().Translated(gp_Vec(axis) * height), axis, gp_Dir(radial));
  const occ::handle<Geom_Surface> surface = new Geom_CylindricalSurface(axes, helix.radius);
  const occ::handle<Geom2d_Line> line = new Geom2d_Line(gp_Pnt2d(0.0, 0.0), gp_Dir2d(slope));
  PipeMode mode;
  mode.kind = PipeMode::Kind::Binormal;
  mode.binormal = axis;
  std::vector<ShapePtr> parts;
  for (int k = 0; k < count; ++k) {
    const double from = length * k / count;
    const double to = length * (k + 1) / count;
    BRepBuilderAPI_MakeEdge edge(line, surface, from * slope.Magnitude(), to * slope.Magnitude());
    if (!edge.IsDone()) {
      throw std::runtime_error("the helix of the path could not be built");
    }
    TopoDS_Edge piece = edge.Edge();
    const int samples = std::max(32, static_cast<int>(std::ceil(turns / count * 32.0)));
    BRepLib::BuildCurves3d(piece, 1.0e-7, GeomAbs_C1, 14, samples);
    const TopoDS_Wire spine = BRepBuilderAPI_MakeWire(piece).Wire();
    const gp_GTrsf motion(helix_motion(helix, at, from));
    for (std::size_t f = 0; f < faces.size(); ++f) {
      const std::vector<NamedWire> loops = detail::face_loops(faces[f].face, faces[f].edges);
      const ShapePtr outer =
          detail::pipe_shell(moved(loops.front(), motion, false), spine, mode, k == 0 ? caps[f].first : NameList{},
                             k == count - 1 ? caps[f].second : NameList{}, 1.0e-6);
      std::vector<ShapePtr> holes;
      for (std::size_t l = 1; l < loops.size(); ++l) {
        holes.push_back(detail::pipe_shell(moved(loops[l], motion, false), spine, mode, {}, {}, 1.0e-6));
      }
      ShapePtr part = detail::with_holes(outer, holes, "the sweep");
      // Sides that straight edges along the axis sweep: exact cylinders,
      // the same surface in every turn they overlap (as B-splines each
      // turn's lay apart within the sweep's tolerance, which the fuse
      // intersected as nearly coincident surfaces).
      if (ShapePtr analytic = detail::canonical_dressup(Shape(TopoDS_Shape()), *part, kScrewExact)) {
        part = analytic;
      }
      parts.push_back(part);
    }
  }
  return fused_turns(parts);
}

// How a pipe shell follows guide surfaces along a piece of a path
// (mitcad#157, mitcad#161): their normal where the path lies on them, else
// a curve beside it along their normal; `spine`: the piece as the pipe
// shell takes it.
PipeMode guide_mode(const TopoDS_Wire& piece, const std::vector<TopoDS_Face>& support, TopoDS_Wire& spine) {
  PipeMode mode;
  if (detail::lies_on_faces(piece, support, kOnGuide)) {
    TopoDS_Compound under;
    spine = detail::on_faces(piece, support, kOnGuide, under);
    mode.kind = PipeMode::Kind::Support;
    mode.support = under;
  } else {
    spine = piece;
    mode.kind = PipeMode::Kind::Auxiliary;
    mode.auxiliary = detail::normal_spine(piece, support, kBesideGuide);
  }
  detail::allow_turns(mode, detail::frame_turns(Spine(spine)), detail::kTurnsFit);
  return mode;
}

TopoDS_Compound together(const std::vector<TopoDS_Face>& faces) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const TopoDS_Face& face : faces) {
    builder.Add(compound, face);
  }
  return compound;
}

// The perpendicular sweep along guide surfaces (mitcad#157): the frames
// follow the faces' normal, on a path on them (whose curves carry their
// curves on the faces they lie on) or beside them (their normal at the
// points nearest to it, mitcad#161). A sweep that passes over itself is
// swept in pieces, each section placed by the frames where its piece
// starts, and the pieces are fused. `at`: the profile's arc length along
// `part`. (mitcad#7059) Where the profile folds in a bend it is built in
// pieces there, noted in `resolved`, or in one piece where that is sound, the
// fold noted in `fold`, or refused.
ShapePtr guided_sweep(const SweepSpec& spec, const std::vector<detail::SweepFace>& faces,
                      const TopoDS_Wire& part, double at, const Range& range, bool& resolved,
                      std::optional<detail::BendFold>& fold) {
  const std::vector<TopoDS_Face> support = guide_faces(spec.guide);
  const TopoDS_Compound compound = together(support);
  const Spine whole(part);
  const double s0 = std::clamp(at, 0.0, whole.length());
  const std::vector<double> cuts =
      range.around ? std::vector<double>{0.0, whole.length()} : overlap_cuts(whole, reach(faces, whole.point(s0)));
  detail::DistanceTo to_support(compound);
  // The frame of the tangent and the faces' normal at an arc length.
  const auto frame = [&](double s) {
    const gp_Pnt p = whole.point(s);
    const gp_Dir t = whole.tangent(s);
    const std::optional<gp_Dir> n = detail::guide_normal(compound, to_support, p);
    if (!n) {
      throw std::invalid_argument("the guide surface's normal is not found beside the path");
    }
    const gp_Vec across = gp_Vec(*n) - gp_Vec(t) * n->Dot(t);
    if (across.Magnitude() <= 1.0e-6) {
      throw std::invalid_argument("the path runs along the guide surface's normal");
    }
    return gp_Ax3(p, t, gp_Dir(across));
  };
  // Passing over itself along a helix whose guide surfaces turn with it:
  // the screw motion (mitcad#2836), when the faces' normal keeps its place
  // in the frame the motion carries along wherever it is looked at.
  if (cuts.size() > 2) {
    if (const std::optional<PathHelix> helix = path_helix(whole, kOnHelix)) {
      const gp_Dir normal = frame(s0).XDirection();
      constexpr int kStations = 24;
      bool screwed = true;
      for (int i = 0; i <= kStations && screwed; ++i) {
        const double s = whole.length() * i / kStations;
        const double angle = normal.Transformed(helix_motion(*helix, s0, s)).Angle(frame(s).XDirection());
        screwed = angle <= kScrewFrame;
      }
      if (screwed) {
        std::vector<std::pair<NameList, NameList>> caps;
        for (const detail::SweepFace& face : faces) {
          // (mitcad#7059) Past the helix's axis the profile runs backwards.
          const std::optional<detail::BendFold> back = detail::fold_of(detail::moved_profile(
              whole, s0, [&](double s) { return helix_motion(*helix, s0, s); },
              detail::face_loops(face.face, face.edges), kPipeTolerance));
          if (back) {
            detail::note_fold(fold, *back);
          }
          caps.push_back(cap_order(range, detail::cap_names(spec.feature, "start", face),
                                   detail::cap_names(spec.feature, "end", face)));
        }
        return screwed_sweep(*helix, whole, s0, faces, caps);
      }
    }
  }
  std::vector<ShapePtr> parts;
  for (const detail::SweepFace& face : faces) {
    const auto [first, last] = cap_order(range, detail::cap_names(spec.feature, "start", face),
                                         detail::cap_names(spec.feature, "end", face));
    const std::vector<NamedWire> loops = detail::face_loops(face.face, face.edges);
    for (std::size_t k = 0; k + 1 < cuts.size(); ++k) {
      const double a = cuts[k];
      const double b = cuts[k + 1];
      const bool whole_part = cuts.size() == 2;
      TopoDS_Wire spine;
      const PipeMode mode = guide_mode(whole_part ? part : whole.part(a, b), support, spine);
      // The sections where the piece starts, unless the profile is on it.
      const bool here = s0 >= a && s0 <= b;
      gp_Trsf move;
      if (!here) {
        move.SetDisplacement(frame(s0), frame(a));
      }
      detail::SweptProfile profile;
      for (const NamedWire& loop : loops) {
        profile.loops.push_back(here ? loop : moved(loop, gp_GTrsf(move), false));
      }
      profile.first = k == 0 ? first : NameList{};
      profile.last = k + 2 == cuts.size() ? last : NameList{};
      const auto in_one_piece = [&] {
        const ShapePtr outer = detail::pipe_shell(profile.loops.front(), spine, mode, profile.first, profile.last);
        std::vector<ShapePtr> holes;
        for (std::size_t l = 1; l < profile.loops.size(); ++l) {
          holes.push_back(detail::pipe_shell(profile.loops[l], spine, mode, {}, {}));
        }
        return detail::with_holes(outer, holes, "the sweep");
      };
      const Spine swept(spine);
      detail::FoldedSweep folded;
      folded.spine = &swept;
      folded.at = std::clamp(here ? s0 - a : 0.0, 0.0, swept.length());
      folded.around = range.around;
      folded.mode = mode;
      folded.tolerance = kPipeTolerance;
      folded.tell_folds = !spec.bends_warned;
      const detail::UnfoldedSweep unfolded = detail::swept_resolving_folds(folded, {profile}, in_one_piece);
      resolved = resolved || unfolded.resolved;
      if (unfolded.fold) {
        detail::note_fold(fold, *unfolded.fold);
      }
      parts.push_back(unfolded.shape);
    }
  }
  if (cuts.size() == 2) {
    return detail::fused(parts, "the sweep");
  }
  // Pieces of a sweep that passes over itself: the sides of turns over each
  // other lie on one surface, swept apart within the pipe's tolerance
  // (exactly, the boolean left the overlaps twice), and keep their faces
  // apart (merging the swept faces of neighbouring pieces made invalid
  // faces).
  return detail::fused(parts, "the sweep", false, kPipeTolerance);
}

} // namespace

namespace {

// A planar face of a body as a sweep's profile (mitcad#543): a copy of the
// face (the sweep shares nothing with the body), its edges named after the
// body's (an edge without a name by its index among the face's edges), its
// caps keyed by the stored reference; `frame` becomes the face's plane, its
// normal the face's outward one.
detail::SweepFace profile_face_of(const SweepSpec& spec, Frame& frame) {
  const Shape& body = *spec.profile_body;
  const std::vector<int> found = body.find_faces(spec.profile_face);
  if (found.empty()) {
    throw std::invalid_argument(no_face_error(spec.profile_face));
  }
  if (found.size() > 1) {
    throw std::invalid_argument(face_error(
        spec.profile_face, "the face is in " + std::to_string(found.size()) + " pieces; a sweep takes one face",
        spec.profile_face + " names " + std::to_string(found.size()) + " faces; a sweep takes one face"));
  }
  const TopoDS_Face& face = body.face(found.front());
  TopLoc_Location location;
  if (BRep_Tool::Surface(face, location).IsNull()) {
    const std::string why = " has no surface (a mesh body's triangles): a sweep takes a planar face";
    throw std::invalid_argument(face_error(spec.profile_face, "the face" + why, "face " + spec.profile_face + why));
  }
  const BRepAdaptor_Surface surface(face);
  if (surface.GetType() != GeomAbs_Plane) {
    const std::string why = " is not planar: a sweep takes a planar face";
    throw std::invalid_argument(face_error(spec.profile_face, "the face" + why, "face " + spec.profile_face + why));
  }
  const detail::InputCopy copy(face);
  detail::SweepFace profile{TopoDS::Face(copy.shape()), {}, {spec.profile_key}};
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(face, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    const std::optional<std::string> name = body.name_of_edge(edge);
    profile.edges.emplace_back(TopoDS::Edge(copy.of(edge)),
                               face_name(spec.feature, "side", name ? *name : std::to_string(i - 1)));
  }
  const gp_Pln plane = surface.Plane();
  gp_Dir normal = plane.Axis().Direction();
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  frame.origin = plane.Location();
  frame.x_axis = plane.XAxis().Direction();
  frame.y_axis = normal.Crossed(frame.x_axis);
  return profile;
}

// Sweeps to points (mitcad#4115).

// How far a point that is a profile may lie from its end of the path, mm
// (the model's check, sweep.rs).
constexpr double kTipReach = 0.01;

// What tipped_pipe throws where OCCT's pipe shell is not made (as
// detail::kNotSwept, mitcad#6957).
constexpr const char* kNotSweptToPoint = "the profile could not be swept to the point along the path";

// One side of a sweep to a point: the loop along `spine` from the profile,
// at the spine's start (`at_start`) or at its end, to the point `tip` at its
// other end, as a loft's point section along a centre line: OCCT's pipe
// shell through the loop and the point, in `mode`. Sides named after the
// loop's edges, the cap at the profile `cap`; none at the point.
ShapePtr tipped_pipe(const NamedWire& loop, const TopoDS_Wire& spine, const PipeMode& mode, const gp_Pnt& tip,
                     bool at_start, const NameList& cap, double tolerance) {
  BRepOffsetAPI_MakePipeShell pipe(spine);
  pipe.SetTolerance(tolerance, tolerance, 1.0e-2);
  detail::set_mode(pipe, mode);
  const TopoDS_Vertex point = BRepBuilderAPI_MakeVertex(tip).Vertex();
  if (at_start) {
    pipe.Add(loop.wire, false, false);
    pipe.Add(point, false, false);
  } else {
    pipe.Add(point, false, false);
    pipe.Add(loop.wire, false, false);
  }
  detail::build(pipe);
  if (!pipe.IsDone()) {
    throw std::runtime_error(kNotSweptToPoint);
  }
  if (mode.fit_within > 0.0 && !(pipe.ErrorOnSurface() <= mode.fit_within)) {
    throw std::runtime_error(detail::kTooManyTurns);
  }
  if (!pipe.MakeSolid()) {
    throw std::runtime_error("the profile swept to the point does not close into a solid");
  }
  detail::FaceNamer namer(detail::oriented_solid(pipe.Shape(), "the sweep"));
  for (const auto& [edge, name] : loop.edges) {
    namer.generated(pipe, edge, name);
  }
  detail::name_caps(namer, at_start ? pipe.FirstShape() : pipe.LastShape(), cap);
  return namer.shape();
}

// (mitcad#6957) What a sweep or pipe that is not built is refused with:
// where its profile and its path's start lie (once they are known), and the
// copies of a varied sweep's profile in the path's bends.
struct Attempt {
  std::optional<gp_Pnt> profile;
  std::optional<gp_Pnt> start;
  std::vector<detail::SectionInBend> sections;
  // (mitcad#7054) Where the sweep passes through itself in the solid
  // built, and whether one that does was built in pieces.
  std::optional<detail::BendFold> fold;
  bool resolved = false;
  // (mitcad#7561) How far a varied sweep's copies reach from the path.
  std::optional<double> widest;
};

// (mitcad#7561) How many times wider than the profile's reach every bend of a
// path must be for its sweep not to be measured: the solid's surfaces only
// follow the profile, a varied one's between its copies.
constexpr double kClearBends = 2.0;

// (mitcad#7561) Whether the sweep of `faces` along `part` is known to run
// forwards all along, so that its solid cannot be turned inside out
// (refuse_inside_out). A profile whose plane is square to the path goes on
// through it by 1 - k h, k the path's curvature and h how far a point reaches
// towards the bend's center, however it turns about the path or is sized;
// any profile that nothing turns goes on along a straight path too, and one
// moved without turning along a path that runs one way through its plane.
// `at`: the profile's arc length on `path`; `varied`: the sweep is lofted
// through copies, whose reach the attempt has noted.
bool surely_forwards(const SweepSpec& spec, const std::vector<detail::SweepFace>& faces, const TopoDS_Wire& part,
                     const Spine& path, double at, bool varied, const Attempt& attempt) {
  if (attempt.fold) {
    return false;
  }
  const Spine spine(part);
  if (spec.orientation == SweepOrientation::Parallel) {
    return detail::runs_one_way(spine, spec.frame.normal());
  }
  const bool turned = varied || spec.frenet || !spec.auxiliary.empty() || !spec.guide.empty();
  if (!turned && detail::bends_wider_than(spine, std::numeric_limits<double>::infinity())) {
    return true;
  }
  // (About a constant binormal the profile leaves the plane square to the path.)
  if (spec.constant_binormal || (varied && !attempt.widest)) {
    return false;
  }
  std::vector<TopoDS_Edge> edges;
  for (const detail::SweepFace& face : faces) {
    const std::vector<TopoDS_Edge> own = detail::loop_edges(detail::face_loops(face.face, face.edges));
    edges.insert(edges.end(), own.begin(), own.end());
  }
  const double widest = varied ? *attempt.widest : detail::reach_within(edges, path.point(at));
  return detail::bends_wider_than(spine, kClearBends * widest) && detail::square_to(edges, path.tangent(at));
}

// (mitcad#6957) Notes the copies of a profile narrowed to a point at the far
// end of the part of the path from it, `at_start` when the profile lies at
// the part's start, in the part's bends (tipped_pipe's sections: carried
// along without twisting and shrunk in proportion to the length run).
void note_tipped(std::vector<detail::SectionInBend>& sections, const NamedWire& loop, const Spine& part,
                 bool at_start) {
  constexpr int kStations = 32;
  const double length = part.length();
  std::vector<double> stations;
  for (int k = 0; k < kStations; ++k) {
    const double run = length * k / kStations;
    stations.push_back(at_start ? run : length - run);
  }
  const std::vector<gp_Ax3> frames =
      detail::follow_frames(part, stations.front(), detail::any_normal(part.tangent(stations.front())), stations);
  for (std::size_t i = 0; i < stations.size(); ++i) {
    gp_Trsf move;
    move.SetDisplacement(frames.front(), frames[i]);
    gp_Trsf shrink;
    shrink.SetScale(frames[i].Location(), 1.0 - static_cast<double>(i) / kStations);
    detail::add_section(sections, part, stations[i], {moved(loop, gp_GTrsf(shrink.Multiplied(move)), false)});
  }
}

// A sweep with points as profiles (mitcad#4115, SweepSpec::start_tip and
// end_tip): each side of the profile swept on its own, a side with a point
// narrowed to it (tipped_pipe, or with a twist the profile's copies lofted
// to it), the sides fused. `at` is the profile's arc length on `path`,
// `range` the swept part.
ShapePtr tipped_sweep(const SweepSpec& spec, const std::vector<detail::SweepFace>& faces, const Spine& path,
                      double at, const Range& range, Attempt& attempt) {
  if (!spec.rail.empty() || !spec.guide.empty() || spec.taper != 0.0 || spec.scale != 1.0) {
    throw std::invalid_argument(
        "a sweep to a point takes no taper, end scale, guide rail or guide surfaces: the point sizes the profile");
  }
  if (path.closed()) {
    throw std::invalid_argument("a point can only be a profile at an end of the path, and a closed path has none");
  }
  const double length = path.length();
  for (const auto& [tip, end] : {std::pair{spec.start_tip, 0.0}, std::pair{spec.end_tip, length}}) {
    if (tip && tip->Distance(path.point(end)) > kTipReach) {
      throw std::invalid_argument("a point can only be a profile at an end of the path");
    }
  }
  if (faces.size() != 1 || detail::face_loops(faces.front().face, faces.front().edges).size() != 1) {
    throw std::invalid_argument("a sweep to a point takes one profile without holes");
  }
  const double slack = 1e-9 * std::max(1.0, length);
  const bool after = range.to - at > slack;
  const bool before = at - range.from > slack;
  if ((spec.end_tip && !after) || (spec.start_tip && !before)) {
    throw std::invalid_argument("a point can only be a profile at the end of the path away from the profile");
  }
  if ((spec.end_tip && range.to < length - slack) || (spec.start_tip && range.from > slack)) {
    throw std::invalid_argument("a sweep to a point covers the whole path on the point's side");
  }
  const bool twisted = spec.twist != 0.0;
  const int frames = int(spec.frenet) + int(!spec.auxiliary.empty()) + int(spec.constant_binormal.has_value());
  const bool framed = frames > 0;
  if (frames > 1) {
    throw std::invalid_argument(
        "a sweep follows the Frenet frame, an auxiliary curve or a constant binormal, not both");
  }
  if (twisted && spec.orientation == SweepOrientation::Parallel) {
    throw std::invalid_argument(
        "unsupported: twists, tapers, end scales and guide rails with parallel orientation");
  }
  if (twisted && (framed || spec.binormal)) {
    throw std::invalid_argument(
        "unsupported: a Frenet or auxiliary frame or a fixed binormal with twists, tapers, guide rails or guide "
        "surfaces");
  }
  if ((framed || spec.binormal) && spec.orientation == SweepOrientation::Parallel) {
    throw std::invalid_argument(
        "unsupported: a Frenet or auxiliary frame or a fixed binormal with parallel orientation");
  }
  const double tolerance = framed ? kFramedTolerance : kPipeTolerance;
  // The frame of a side, as the sweep's own (sweep() below); `spine` the
  // part, or along a fixed binormal the part on its support.
  const auto mode_of = [&](const TopoDS_Wire& part, TopoDS_Wire& spine) {
    spine = part;
    PipeMode mode;
    if (spec.orientation == SweepOrientation::Parallel) {
      mode.kind = PipeMode::Kind::Fixed;
      mode.fixed = gp_Ax2(path.point(at), path.tangent(at));
      return mode;
    }
    mode = detail::perpendicular_mode(path, spec.path);
    if (spec.binormal) {
      mode.kind = PipeMode::Kind::Support;
      mode.support = detail::binormal_support(part, *spec.binormal, spine);
    } else if (spec.frenet) {
      mode.kind = PipeMode::Kind::Frenet;
    } else if (!spec.auxiliary.empty()) {
      mode.kind = PipeMode::Kind::Auxiliary;
      mode.auxiliary = detail::path_wire(spec.auxiliary);
      mode.curvilinear = spec.curvilinear;
    } else if (spec.constant_binormal) {
      mode.kind = PipeMode::Kind::Binormal;
      mode.binormal = *spec.constant_binormal;
    } else if (mode.kind == PipeMode::Kind::CorrectedFrenet) {
      if (const std::optional<PipeMode> carried = detail::carried_mode(Spine(part))) {
        mode = *carried;
      }
    }
    return mode;
  };
  const detail::SweepFace& face = faces.front();
  const NamedWire loop = detail::face_loops(face.face, face.edges).front();
  const NameList start_names = detail::cap_names(spec.feature, "start", face);
  const NameList end_names = detail::cap_names(spec.feature, "end", face);
  const bool both = after && before;
  // (mitcad#7059) The copies of the profile as the side's frame places them,
  // shrunk to the point in proportion to the length run (`narrowed`): whether
  // they fold in a bend, noted in the attempt.
  const auto look_for_folds = [&](const TopoDS_Wire& spine, const PipeMode& mode, bool onwards, bool narrowed) {
    const Spine side(spine);
    const double run = side.length();
    const auto size = [run, onwards](double s) { return std::clamp(onwards ? 1.0 - s / run : s / run, 0.0, 1.0); };
    const std::optional<detail::BendFold> back = detail::fold_of(detail::framed_profile(
        side, onwards ? 0.0 : run, mode, {loop}, tolerance, narrowed ? detail::SizeAlong(size) : detail::SizeAlong()));
    if (back) {
      detail::note_fold(attempt.fold, *back);
    }
    return back.has_value();
  };
  std::vector<ShapePtr> sides;
  for (const bool onwards : {true, false}) {
    if (onwards ? !after : !before) {
      continue;
    }
    const double from = onwards ? at : range.from;
    const double to = onwards ? range.to : at;
    const std::optional<gp_Pnt>& tip = onwards ? spec.end_tip : spec.start_tip;
    // The caps as a sweep's (cap_order): with the profile inside the swept
    // part start ends side one and end side two; with one side, start at
    // the profile.
    const NameList& at_profile = both && onwards ? end_names : start_names;
    const NameList far_cap = tip ? NameList{} : (both && onwards ? start_names : end_names);
    const TopoDS_Wire part = path.part(from, to);
    if (twisted) {
      Variation variation;
      variation.twist = spec.twist;
      variation.path = &path;
      variation.from = from;
      variation.swept = range.to - range.from;
      variation.tip = tip;
      variation.sections = &attempt.sections;
      variation.fold = &attempt.fold;
      variation.resolved = &attempt.resolved;
      variation.widest = &attempt.widest;
      Range side;
      side.from = from;
      side.to = to;
      side.at_start = onwards && !before;
      sides.push_back(lofted_sweep(spec, faces, part, at, variation, side));
      continue;
    }
    TopoDS_Wire spine;
    PipeMode mode = mode_of(part, spine);
    detail::allow_turns(mode, detail::frame_turns(Spine(spine)), detail::kTurnsFit);
    bool folds = false;
    if (tip) {
      // (mitcad#7065) Along a lone helix the frame turns about the helix's
      // axis, not as note_tipped() carries the profile.
      const bool screwed = !framed && mode.kind == PipeMode::Kind::Binormal && !Spine(spine).plane_normal();
      if (spec.orientation == SweepOrientation::Perpendicular && !framed && !spec.binormal && !screwed) {
        note_tipped(attempt.sections, loop, Spine(part), onwards);
        // (mitcad#7054) Past the center of a bend the sides fold through each
        // other, which the finished solid's check does not tell.
        const std::optional<detail::BendReach> bend = detail::reached_bend(attempt.sections);
        if (bend && bend->reach > bend->radius + detail::kAxisTouch) {
          detail::note_fold(attempt.fold, detail::BendFold{bend->at, bend});
          folds = true;
        }
      }
      // (mitcad#7069) A profile that leans to the path runs backwards before it
      // reaches the center of a bend, which its copies tell.
      const Spine side(spine);
      const bool leans = spec.orientation == SweepOrientation::Perpendicular &&
                         !detail::square_to(detail::loop_edges({loop}), side.tangent(onwards ? 0.0 : side.length()));
      if (framed || spec.binormal || screwed || leans) {
        folds = look_for_folds(spine, mode, onwards, true) || folds;
      }
      sides.push_back(tipped_pipe(loop, spine, mode, *tip, onwards, at_profile, tolerance));
    } else {
      if (spec.orientation == SweepOrientation::Perpendicular) {
        folds = look_for_folds(spine, mode, onwards, false);
      }
      sides.push_back(onwards ? detail::pipe_shell(loop, spine, mode, at_profile, far_cap, tolerance)
                              : detail::pipe_shell(loop, spine, mode, far_cap, at_profile, tolerance));
    }
    // (mitcad#7054) One side turned inside out can be hidden in what the two
    // hold together.
    if (folds) {
      refuse_inside_out(*sides.back(), "the sweep", attempt.fold->at);
    }
  }
  if (sides.empty()) {
    throw std::invalid_argument("the sweep covers none of the path");
  }
  return sides.size() == 1 ? sides.front() : detail::fused(sides, "the sweep");
}

// The sweep's angles and end scale, in their ranges.
void check_numbers(const SweepSpec& spec) {
  detail::require_finite("twist angle", spec.twist);
  detail::require_finite("taper angle", spec.taper);
  if (std::abs(spec.taper) >= kPi / 2.0) {
    throw std::invalid_argument("the taper angle must be less than 90 degrees");
  }
  if (!(spec.scale >= 0.01 && spec.scale <= 100.0)) {
    throw std::invalid_argument("the sweep's end scale must be between 0.01 and 100");
  }
}

// What a sweep's options ask for, checked against each other.
struct SweepOptions {
  bool guided = false;     // by a guide rail
  bool on_surface = false; // by guide surfaces
  bool varied = false;     // the profile's copies turned or sized (Variation)
};

// (mitcad#8102) The refusals of a sweep that varies its profile round a whole
// closed path, where the last copy cannot come back onto the first; a twist
// can (closed_twist_sweep, closed_twist_walls, twist_refusal). The texts as core/model-base's KernelError lists them for the translations.
constexpr const char* kVariedRoundClosedPath =
    "unsupported: tapers, end scales and guide rails round a whole closed path";
constexpr const char* kTwistClosesAtCorner =
    "round a whole closed path the Twist Angle needs a path that runs on smoothly at the profile; the path has a "
    "corner there: move the profile to another place on the path";

SweepOptions checked_options(const SweepSpec& spec, const Range& range) {
  SweepOptions options;
  options.guided = !spec.rail.empty();
  options.on_surface = !spec.guide.empty();
  if (options.on_surface && options.guided) {
    throw std::invalid_argument("a sweep takes a guide rail or guide surfaces, not both");
  }
  if (options.on_surface && spec.orientation == SweepOrientation::Parallel) {
    throw std::invalid_argument("unsupported: guide surfaces with parallel orientation");
  }
  if (!spec.rail2.empty() && !options.guided) {
    throw std::invalid_argument("a second guide rail needs a first one");
  }
  if (spec.scale != 1.0 && (options.guided || options.on_surface)) {
    throw std::invalid_argument("an end scale is not taken with guide rails or guide surfaces");
  }
  options.varied =
      !options.on_surface && (options.guided || spec.twist != 0.0 || spec.taper != 0.0 || spec.scale != 1.0);
  if (options.varied && spec.orientation == SweepOrientation::Parallel) {
    // (mitcad#4681) The Taper Angle in words of the panel.
    if (spec.taper != 0.0 && !options.guided) {
      throw std::invalid_argument(kTaperParallel);
    }
    throw std::invalid_argument("unsupported: twists, tapers, end scales and guide rails with parallel orientation");
  }
  // (mitcad#8102) A twist can bring the last copy back onto the first.
  if (range.around && (options.guided || (options.varied && (spec.taper != 0.0 || spec.scale != 1.0)))) {
    throw std::invalid_argument(kVariedRoundClosedPath);
  }
  return options;
}

// How the sweep's rails, or else its twist, taper and end scale, vary its
// profile along the part of `path` (which must outlive the result).
Variation variation_of(const SweepSpec& spec, const Spine& path, const Range& range) {
  Variation variation;
  if (!spec.rail.empty()) {
    variation.rail.emplace(detail::path_wire(spec.rail));
    if (!spec.rail2.empty()) {
      variation.rail2.emplace(detail::path_wire(spec.rail2));
    }
    variation.scaling = spec.scaling;
    variation.point = spec.rail_point;
  } else {
    variation.twist = spec.twist;
    variation.taper = spec.taper;
    variation.scale = spec.scale;
  }
  variation.path = &path;
  variation.from = range.from;
  return variation;
}

// Whether the variation leaves a crease at a profile inside the part: an
// end scale both ways from it (mitcad#464), or a taper (mitcad#4681), grows
// the profile away from it on either side, which one smooth loft through
// all the copies would round over. Each side is then swept from the profile
// on its own.
bool creased(const Variation& variation, const Spine& path, double at, const Range& range) {
  const double inside = 1e-9 * std::max(1.0, path.length());
  return (variation.scale != 1.0 || variation.taper != 0.0) && at - range.from > inside && range.to - at > inside;
}

// A profile given as a planar face whose place on the path is known
// (mitcad#6975: a closed chain of a surface sweep's curves).
struct GivenProfile {
  detail::SweepFace face;
  double at = 0.0;
};

// The place `at` on the path within the swept part, which on a closed path
// may start before the path's start.
double within(const Range& range, const Spine& path, double at) {
  return path.closed() && at > range.to + 1e-9 * std::max(1.0, path.length()) ? at - path.length() : at;
}

// `build` run, its bare failures explained: where a copy of the profile
// reaches the center of a bend, the refusal says so with the numbers
// (detail::bend_refusal), and where the sweep passes through itself elsewhere
// it says that; else OCCT's failure that says no reason
// (kNotSwept) gets the profile's place and the path's start.
ShapePtr explained(const char* what, const Attempt& attempt, const std::function<ShapePtr()>& build) {
  try {
    return build();
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error& error) {
    const std::string text = error.what();
    // (The Taper Angle's refusals say their own reason.)
    if (text.find("Taper Angle") == std::string::npos && text.find("out of memory") == std::string::npos) {
      const std::optional<detail::BendReach> bend = detail::worse(
          detail::reached_bend(attempt.sections), attempt.fold ? attempt.fold->bend : std::nullopt);
      if (bend) {
        throw std::runtime_error(detail::bend_refusal(what, "the profile", *bend, error_message(text)));
      }
      if (attempt.fold) {
        throw std::runtime_error(detail::fold_refusal(what, "the profile", *attempt.fold, error_message(text)));
      }
    }
    if ((text != detail::kNotSwept && text != kNotSweptToPoint) || !attempt.profile || !attempt.start) {
      throw;
    }
    const auto at = [](const gp_Pnt& p) {
      char point[128];
      std::snprintf(point, sizeof point, "(%.6g, %.6g, %.6g)", p.X(), p.Y(), p.Z());
      return std::string(point);
    };
    throw std::runtime_error(with_detail(
        text,
        " (the profile meets the path at " + at(*attempt.profile) + ", the path starts at " + at(*attempt.start) + ")",
        {point_place(*attempt.profile), point_place(*attempt.start)}));
  }
}

// (mitcad#8102) How near (mm) the last copy of a profile twisted round a whole
// closed path must come to the first, and how far apart the walls' ends may
// then lie to be sewn there: that and the lofts' tolerance.
constexpr double kTurnsOnto = 5.0e-6;
constexpr double kClosesRound = 1.0e-5;

// The finest symmetry about the path (turns of 1/360 of a round) that a
// profile is looked at for to say which angles turn it onto itself.
constexpr int kMostTurns = 360;

// (mitcad#8102) The curves of a profile's outline, for which points lie on it.
class OutlineCurves {
public:
  explicit OutlineCurves(const std::vector<TopoDS_Edge>& edges) {
    for (const TopoDS_Edge& edge : edges) {
      Piece piece;
      piece.curve = BRep_Tool::Curve(edge, piece.first, piece.last);
      if (piece.curve.IsNull()) {
        throw std::runtime_error("an edge of the profile has no curve");
      }
      BRepBndLib::Add(edge, piece.box);
      piece.box.Enlarge(kTurnsOnto);
      m_pieces.push_back(piece);
    }
  }

  // The curve's parameter where the point lies on edge `i`, if it does.
  std::optional<double> place_on(std::size_t i, const gp_Pnt& point) const {
    const Piece& piece = m_pieces[i];
    if (piece.box.IsOut(point)) {
      return std::nullopt;
    }
    std::optional<double> found;
    double nearest = kTurnsOnto;
    const auto take = [&](double parameter, double distance) {
      if (distance <= nearest) {
        nearest = distance;
        found = parameter;
      }
    };
    take(piece.first, point.Distance(piece.curve->Value(piece.first)));
    take(piece.last, point.Distance(piece.curve->Value(piece.last)));
    const GeomAPI_ProjectPointOnCurve feet(point, piece.curve, piece.first, piece.last);
    for (int k = 1; k <= feet.NbPoints(); ++k) {
      take(feet.Parameter(k), feet.Distance(k));
    }
    return found;
  }

  bool holds(const gp_Pnt& point) const {
    for (std::size_t i = 0; i < m_pieces.size(); ++i) {
      if (place_on(i, point)) {
        return true;
      }
    }
    return false;
  }

private:
  struct Piece {
    occ::handle<Geom_Curve> curve;
    double first = 0.0;
    double last = 0.0;
    Bnd_Box box;
  };
  std::vector<Piece> m_pieces;
};

// Whether the motion takes the outline's edges onto the outline (`curves`, of
// the same edges): so all of it, as no motion takes a curve onto a part of it.
bool turned_onto(const std::vector<TopoDS_Edge>& edges, const OutlineCurves& curves, const gp_Trsf& motion) {
  for (const TopoDS_Edge& edge : edges) {
    const BRepAdaptor_Curve curve(edge);
    const bool plain = curve.GetType() == GeomAbs_Line || curve.GetType() == GeomAbs_Circle;
    const int steps = plain ? 6 : 12 * std::max(1, curve.NbIntervals(GeomAbs_CN));
    const double first = curve.FirstParameter();
    const double run = curve.LastParameter() - first;
    for (int k = 0; k <= steps; ++k) {
      if (!curves.holds(curve.Value(first + run * k / steps).Transformed(motion))) {
        return false;
      }
    }
  }
  return true;
}

// Whether the loop is a circle about the axis (whole, or in arcs): it is the
// same however it is turned about the path.
bool circle_about(const NamedWire& loop, const gp_Ax1& axis) {
  const std::vector<TopoDS_Edge> edges = detail::loop_edges({loop});
  for (const TopoDS_Edge& edge : edges) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() != GeomAbs_Circle) {
      return false;
    }
    const gp_Circ rim = curve.Circle();
    const double lean =
        gp_Vec(rim.Axis().Direction()).Crossed(gp_Vec(axis.Direction())).Magnitude() * rim.Radius();
    if (rim.Location().Distance(axis.Location()) > kTurnsOnto || lean > kTurnsOnto) {
      return false;
    }
  }
  return !edges.empty();
}

// Whether every loop of the profiles is a circle about the path at `at`: a
// twist changes nothing then.
bool circles_about_path(const std::vector<detail::SweepFace>& faces, const Spine& path, double at) {
  const gp_Ax1 axis(path.point(at), path.tangent(at));
  for (const detail::SweepFace& face : faces) {
    for (const NamedWire& loop : detail::face_loops(face.face, face.edges)) {
      if (!circle_about(loop, axis)) {
        return false;
      }
    }
  }
  return true;
}

// (mitcad#8102) The refusal of a twist round a whole closed path that does not
// bring the profile back onto itself, with the angles that do: those of the
// profile's own symmetry, less the angle `carried` that the path itself turns
// the profile by in one round (none for a path in a plane). Then the one
// nearest to the twist is named. The texts as core/model-base's KernelError
// lists them for the translations.
std::string twist_refusal(int symmetry, double carried, double twist) {
  const double step = kTwoPi / symmetry;
  const auto degrees = [](double angle) { return length_text(angle * 360.0 / kTwoPi, 6); };
  const std::string lead = "round a whole closed path the Twist Angle must turn the profile onto itself: for this ";
  if (carried == 0.0) {
    return lead + "profile a multiple of " + degrees(step) + " deg";
  }
  const double nearest = std::round((twist + carried) / step) * step - carried;
  return lead + "profile and path " + degrees(nearest) + " deg, or a multiple of " + degrees(step) +
         " deg more or less";
}

// (mitcad#8102) The whole closed path once round from the profile's place `at`.
Range once_round(const Spine& path, double at) {
  const double length = path.length();
  const double slack = 1e-9 * std::max(1.0, length);
  const bool at_end = at <= slack || at >= length - slack;
  Range range;
  range.from = at_end ? 0.0 : at - length;
  range.to = at_end ? length : at;
  range.around = true;
  range.at_start = true;
  return range;
}

// (mitcad#8102) How the last copy of a profile swept with a twist once round a
// whole closed path lies on the first.
struct ClosingTurn {
  double turned = 0.0; // the twist and the path's own turn in one round
  gp_Trsf once;        // that turn about the path at the profile, whole turns left out
  int order = 1;       // after so many rounds each point is back where it was
};

// The closing turn of the outline's `edges` through the `copies`, for a solid
// sweep and a surface sweep's walls (mitcad#8200). `closes`: whether the walls
// close where a motion takes the last copy so onto the first. Throws where the
// twist does not close them, the turn of the path's frames in one round counted
// in.
ClosingTurn closing_turn(const std::vector<TopoDS_Edge>& edges, const Copies& copies, double twist,
                         const std::function<bool(const gp_Trsf&)>& closes) {
  const gp_Ax3& from = copies.frames.front();
  const gp_Ax3& to = copies.frames.back();
  const gp_Ax1 axis(from.Location(), from.Direction());
  const double reach = detail::reach_within(edges, axis.Location());
  if (from.Direction().Angle(to.Direction()) * reach > kTurnsOnto) {
    throw std::invalid_argument(kTwistClosesAtCorner);
  }
  const gp_Vec x0(from.XDirection());
  const gp_Vec x1(to.XDirection());
  double carried = std::atan2(x0.Crossed(x1).Dot(gp_Vec(from.Direction())), x0.Dot(x1));
  if (std::abs(carried) * reach <= kTurnsOnto) {
    carried = 0.0;
  }
  ClosingTurn closing;
  closing.turned = twist + carried;
  if (!closes(copies.placements.back().Trsf())) {
    int symmetry = kMostTurns;
    for (; symmetry > 1; --symmetry) {
      gp_Trsf turn;
      turn.SetRotation(axis, kTwoPi / symmetry);
      if (closes(turn)) {
        break;
      }
    }
    throw std::invalid_argument(twist_refusal(symmetry, carried, twist));
  }
  // The turn as a fraction of whole turns.
  for (;; ++closing.order) {
    const double shares = std::round(closing.turned * closing.order / kTwoPi);
    if (std::abs(closing.turned - shares * kTwoPi / closing.order) * reach <= kTurnsOnto) {
      closing.once.SetRotation(axis, std::remainder(shares * kTwoPi / closing.order, kTwoPi));
      return closing;
    }
    if (closing.order > 10 * kMostTurns) {
      throw std::runtime_error("the sweep: the profile's turn onto itself could not be told");
    }
  }
}

// The corners of the outline's edges and all the places the closing turn takes
// them to, round after round.
std::vector<gp_Pnt> turned_corners(const std::vector<TopoDS_Edge>& edges, const ClosingTurn& closing) {
  std::vector<gp_Pnt> corners;
  const auto known = [&corners](const gp_Pnt& point) {
    return std::any_of(corners.begin(), corners.end(),
                       [&point](const gp_Pnt& corner) { return corner.Distance(point) <= 2.0 * kTurnsOnto; });
  };
  for (const TopoDS_Edge& edge : edges) {
    for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
      const gp_Pnt corner = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
      if (!known(corner)) {
        corners.push_back(corner);
      }
    }
  }
  const std::size_t most = corners.size() * static_cast<std::size_t>(closing.order);
  for (std::size_t i = 0; i < corners.size() && corners.size() < most; ++i) {
    const gp_Pnt next = corners[i].Transformed(closing.once);
    if (!known(next)) {
      corners.push_back(next);
    }
  }
  return corners;
}

// The loop with its edges cut at those of the points that lie on them away from
// their ends, each piece with its edge's name; the loop itself where none does.
NamedWire cut_at(const NamedWire& loop, const std::vector<gp_Pnt>& points) {
  constexpr double kApart = 2.0 * kTurnsOnto;
  struct Cut {
    TopoDS_Edge edge;
    occ::handle<Geom_Curve> curve;
    std::vector<double> at;
  };
  std::vector<Cut> cuts;
  bool any = false;
  for (BRepTools_WireExplorer it(loop.wire); it.More(); it.Next()) {
    Cut cut;
    cut.edge = it.Current();
    double first = 0.0;
    double last = 0.0;
    cut.curve = BRep_Tool::Curve(cut.edge, first, last);
    const OutlineCurves own({cut.edge});
    std::vector<double> inside;
    for (const gp_Pnt& point : points) {
      const std::optional<double> place = own.place_on(0, point);
      if (place && point.Distance(cut.curve->Value(first)) > kApart &&
          point.Distance(cut.curve->Value(last)) > kApart) {
        inside.push_back(*place);
      }
    }
    std::sort(inside.begin(), inside.end());
    cut.at.push_back(first);
    for (const double place : inside) {
      if (cut.at.size() == 1 || cut.curve->Value(place).Distance(cut.curve->Value(cut.at.back())) > kApart) {
        cut.at.push_back(place);
        any = true;
      }
    }
    cut.at.push_back(last);
    cuts.push_back(std::move(cut));
  }
  if (!any) {
    return loop;
  }
  BRepBuilderAPI_MakeWire wire;
  NamedWire result;
  for (const Cut& cut : cuts) {
    const bool back = cut.edge.Orientation() == TopAbs_REVERSED;
    const std::size_t count = cut.at.size() - 1;
    for (std::size_t k = 0; k < count; ++k) {
      TopoDS_Edge piece = cut.edge;
      if (count > 1) {
        const std::size_t j = back ? count - 1 - k : k;
        BRepBuilderAPI_MakeEdge maker(cut.curve, cut.at[j], cut.at[j + 1]);
        if (!maker.IsDone()) {
          throw std::runtime_error("an edge of the profile could not be cut where the twist turns its corners to");
        }
        piece = maker.Edge();
        if (back) {
          piece.Reverse();
        }
      }
      wire.Add(piece);
      if (!wire.IsDone()) {
        throw std::runtime_error("the profile's edges, cut where the twist turns its corners to, do not join up");
      }
      for (const auto& [edge, name] : loop.edges) {
        if (edge.IsSame(cut.edge)) {
          result.edges.emplace_back(wire.Edge(), name);
        }
      }
    }
  }
  result.wire = wire.Wire();
  if (!BRep_Tool::IsClosed(result.wire)) {
    throw std::runtime_error("the profile's edges, cut where the twist turns its corners to, do not join up");
  }
  return result;
}

// The solids inside walls that run round a whole closed path, sewn run to run
// and where the last ends on the first; throws where they do not close.
ShapePtr closed_round(const std::vector<ShapePtr>& walls) {
  std::vector<const Shape*> sheets;
  sheets.reserve(walls.size());
  for (const ShapePtr& wall : walls) {
    sheets.push_back(wall.get());
  }
  const ShapePtr sewn = stitch(sheets, kClosesRound);
  std::vector<TopoDS_Shape> parts;
  if (sewn->occt().ShapeType() == TopAbs_COMPOUND) {
    for (TopoDS_Iterator it(sewn->occt()); it.More(); it.Next()) {
      parts.push_back(it.Value());
    }
  } else {
    parts.push_back(sewn->occt());
  }
  // The sewing gives a wall of one face that closes on itself (a round hole's
  // after whole turns) as that face without a shell, and stitch makes solids
  // of shells alone.
  bool alone = false;
  for (TopoDS_Shape& part : parts) {
    if (part.ShapeType() != TopAbs_FACE) {
      continue;
    }
    BRep_Builder builder;
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    builder.Add(shell, part);
    if (BRep_Tool::IsClosed(shell)) {
      part = detail::oriented_solid(shell, "the sweep");
      alone = true;
    }
  }
  const bool solids = std::all_of(parts.begin(), parts.end(),
                                  [](const TopoDS_Shape& part) { return part.ShapeType() == TopAbs_SOLID; });
  if (parts.empty() || !solids) {
    // How many edges stayed open tells a failed sewing from a missing shell.
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
    TopExp::MapShapesAndUniqueAncestors(sewn->occt(), TopAbs_EDGE, TopAbs_FACE, faces);
    int open = 0;
    for (int i = 1; i <= faces.Extent(); ++i) {
      const TopoDS_Edge edge = TopoDS::Edge(faces.FindKey(i));
      if (faces(i).Extent() == 1 && !BRep_Tool::Degenerated(edge) &&
          !BRep_Tool::IsClosed(edge, TopoDS::Face(faces(i).First()))) {
        ++open;
      }
    }
    throw std::runtime_error("the sweep: its walls do not close round the path (" +
                             std::to_string(sewn->face_count()) + " faces, " + std::to_string(open) + " open edges)");
  }
  if (!alone) {
    return sewn;
  }
  std::vector<Shape::NamedFace> named;
  for (int f = 0; f < sewn->face_count(); ++f) {
    named.push_back({sewn->face(f), sewn->face_names(f)});
  }
  return std::make_shared<Shape>(detail::compound_or_single(parts), named);
}

// (mitcad#8200) Whether a motion that takes the outline's edges onto the
// outline (`curves`, of the same edges) takes them along it the way they run.
// Walls that close on curves turned end for end (a line through the path after
// half a turn) are a sheet with one side only, which no surface body is.
bool keeps_way(const std::vector<TopoDS_Edge>& edges, const OutlineCurves& curves, const gp_Trsf& motion) {
  const auto way_at = [](const TopoDS_Edge& edge, double parameter) {
    gp_Pnt point;
    gp_Vec way;
    BRepAdaptor_Curve(edge).D1(parameter, point, way);
    return edge.Orientation() == TopAbs_REVERSED ? way.Reversed() : way;
  };
  return std::all_of(edges.begin(), edges.end(), [&](const TopoDS_Edge& edge) {
    // (Off the middle, where curves that cross themselves evenly cross.)
    const BRepAdaptor_Curve curve(edge);
    const double place = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * 0.37;
    const gp_Pnt point = curve.Value(place).Transformed(motion);
    const gp_Vec way = way_at(edge, place).Transformed(motion);
    for (std::size_t i = 0; i < edges.size(); ++i) {
      const std::optional<double> there = curves.place_on(i, point);
      if (there && way.Dot(way_at(edges[i], *there)) > 0.0) {
        return true;
      }
    }
    return false;
  });
}

// (mitcad#8102) A sweep with a twist once round a whole closed path (`at`: the
// profile's place on it): copies of the profile from its own place on along the
// path, lofted run by run as lofted_sweep's, whose last copy lies on the first,
// where the walls are sewn. It has no caps, and each wall runs into the one its
// segment is turned onto. Throws where the twist does not turn the profile onto
// itself, the turn of the path's frames in one round counted in.
ShapePtr closed_twist_sweep(const SweepSpec& spec, const std::vector<detail::SweepFace>& faces, const Spine& path,
                            double at, Attempt& attempt) {
  // Once round from the profile, wherever the Distances part the path: the
  // solid is the same, and the walls are cut at the profile alone.
  const Range range = once_round(path, at);
  const TopoDS_Wire part = path.part(range.from, range.to);
  const Spine spine(part);
  const Variation variation = variation_of(spec, path, range);
  std::vector<TopoDS_Edge> profile;
  for (const detail::SweepFace& face : faces) {
    for (const auto& named : face.edges) {
      profile.push_back(named.first);
    }
  }
  const Copies copies = placed_copies(part, range.from, variation, range, profile);
  const std::size_t last = copies.stations.size() - 1;
  const gp_Ax3& from = copies.frames.front();
  const gp_Ax1 axis(from.Location(), from.Direction());

  // The profile's loops, by face; those that are circles about the path stay
  // as they are whatever the twist.
  std::vector<std::vector<NamedWire>> loops;
  std::vector<std::vector<bool>> circles;
  std::vector<TopoDS_Edge> edges;
  for (const detail::SweepFace& face : faces) {
    loops.push_back(detail::face_loops(face.face, face.edges));
    circles.emplace_back();
    for (const NamedWire& loop : loops.back()) {
      circles.back().push_back(circle_about(loop, axis));
      if (!circles.back().back()) {
        const std::vector<TopoDS_Edge> own = detail::loop_edges({loop});
        edges.insert(edges.end(), own.begin(), own.end());
      }
    }
  }

  // Whether the last copy lies on the first.
  const OutlineCurves curves(edges);
  const ClosingTurn closing = closing_turn(edges, copies, variation.twist, [&](const gp_Trsf& motion) {
    return turned_onto(edges, curves, motion);
  });
  const double turned = closing.turned;
  const int order = closing.order;
  const gp_Trsf& once = closing.once;
  // Each edge must end on a whole edge: they are cut where the turn takes the
  // outline's corners (an ellipse, whose one vertex goes to its other end).
  if (order > 1) {
    const std::vector<gp_Pnt> corners = turned_corners(edges, closing);
    for (std::size_t f = 0; f < loops.size(); ++f) {
      for (std::size_t l = 0; l < loops[f].size(); ++l) {
        if (!circles[f][l]) {
          loops[f][l] = cut_at(loops[f][l], corners);
        }
      }
    }
  }

  // The faces that the turn takes onto each other make one solid together: its
  // walls close after several rounds.
  std::vector<std::size_t> group(faces.size());
  for (std::size_t f = 0; f < faces.size(); ++f) {
    group[f] = f;
  }
  for (std::size_t f = 0; f < faces.size() && order > 1; ++f) {
    const BRepAdaptor_Curve curve(detail::loop_edges({loops[f].front()}).front());
    const gp_Pnt next = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0).Transformed(once);
    for (std::size_t g = 0; g < faces.size(); ++g) {
      if (g != f && OutlineCurves(detail::loop_edges({loops[g].front()})).holds(next)) {
        const std::size_t joined = group[g];
        const std::size_t kept = group[f];
        std::replace(group.begin(), group.end(), joined, kept);
        break;
      }
    }
  }

  // The copies, by face, station and loop.
  std::vector<std::vector<std::vector<NamedWire>>> placed(faces.size());
  for (std::size_t f = 0; f < faces.size(); ++f) {
    placed[f].push_back(loops[f]);
    for (std::size_t i = 1; i <= last; ++i) {
      std::vector<NamedWire> copy;
      for (std::size_t l = 0; l < loops[f].size(); ++l) {
        gp_Trsf motion = copies.placements[i].Trsf();
        if (circles[f][l]) {
          // (Turned back evenly, so that its vertices come back too.)
          gp_Trsf back;
          back.SetRotation(axis, -turned * copies.stations[i] / spine.length());
          motion = motion.Multiplied(back);
        }
        copy.push_back(moved(loops[f][l], gp_GTrsf(motion), false));
      }
      placed[f].push_back(std::move(copy));
    }
    for (std::size_t i = 0; i <= last; ++i) {
      detail::add_section(attempt.sections, spine, copies.stations[i], placed[f][i]);
    }
  }

  const auto walls = [&](std::size_t f, std::size_t l, std::size_t first, std::size_t end, bool solid) {
    std::vector<TopoDS_Shape> sections;
    for (std::size_t i = first; i <= end; ++i) {
      sections.push_back(placed[f][i][l].wire);
    }
    return detail::through_sections(sections, placed[f][first][l], NameList{}, NameList{}, false, false, solid);
  };
  std::vector<ShapePtr> results;
  for (std::size_t g = 0; g < faces.size(); ++g) {
    std::vector<std::size_t> members;
    for (std::size_t f = 0; f < faces.size(); ++f) {
      if (group[f] == g) {
        members.push_back(f);
      }
    }
    if (members.empty()) {
      continue;
    }
    // Where the copies run into each other, as lofted_sweep looks at it.
    std::vector<std::size_t> cuts = copies.cuts;
    std::optional<detail::BendFold> fold;
    bool proven = false;
    std::optional<gp_Pnt> where;
    for (const std::size_t f : members) {
      detail::ProfileCopies outline;
      outline.spine = &spine;
      outline.stations = copies.stations;
      outline.frames = copies.frames;
      outline.angles = copies.angles;
      outline.own = 0;
      outline.normal = BRepAdaptor_Surface(faces[f].face).Plane().Axis().Direction();
      outline.around = true;
      for (std::size_t i = 0; i <= last; ++i) {
        outline.edges.push_back(detail::loop_edges({placed[f][i].front()}));
      }
      attempt.widest = std::max(attempt.widest.value_or(0.0), detail::widest_reach(outline));
      std::optional<detail::BendFold> found = detail::fold_in_bend(outline);
      if (!found) {
        const detail::CopyCrossings crossings = detail::crossings_between(outline, 0, last);
        if (crossings.neighbours) {
          found = detail::BendFold{crossings.at, std::nullopt};
        } else if (!crossings.cuts.empty()) {
          cuts.insert(cuts.end(), crossings.cuts.begin(), crossings.cuts.end());
          if (!where || (crossings.proven && !proven)) {
            where = crossings.at;
          }
          proven = proven || crossings.proven;
        }
      }
      if (found) {
        detail::note_fold(attempt.fold, *found);
        fold = found;
      }
    }
    const auto whole = [&] {
      std::vector<ShapePtr> outer;
      std::vector<ShapePtr> holes;
      for (const std::size_t f : members) {
        for (std::size_t l = 0; l < loops[f].size(); ++l) {
          for (std::size_t r = 0; r + 1 < copies.cuts.size(); ++r) {
            (l == 0 ? outer : holes).push_back(walls(f, l, copies.cuts[r], copies.cuts[r + 1], false));
          }
        }
      }
      const ShapePtr closed = closed_round(outer);
      return holes.empty() ? closed : detail::with_holes(closed, {closed_round(holes)}, "the sweep");
    };
    if (fold || !where) {
      results.push_back(whole());
      continue;
    }
    // The path comes back to itself on the way: in pieces, joined where they
    // cross and at the profile.
    std::sort(cuts.begin(), cuts.end());
    cuts.erase(std::unique(cuts.begin(), cuts.end()), cuts.end());
    const auto pieces = [&] {
      std::vector<ShapePtr> made;
      for (const std::size_t f : members) {
        for (std::size_t r = 0; r + 1 < cuts.size(); ++r) {
          std::vector<ShapePtr> solids;
          for (std::size_t l = 0; l < loops[f].size(); ++l) {
            solids.push_back(walls(f, l, cuts[r], cuts[r + 1], true));
          }
          made.push_back(detail::with_holes(solids.front(), {solids.begin() + 1, solids.end()}, "the sweep"));
        }
      }
      return made;
    };
    results.push_back(resolved_in_pieces(whole, pieces, proven, *where, &attempt.resolved, &attempt.fold));
  }
  return detail::fused(results, "the sweep");
}

// The sweep of the spec's profiles, or of the `given` one alone (its pieces
// not numbered and the solid not checked yet). `attempt` is filled in as far
// as it gets, for `explained`. With a twist, a taper, an end scale or guide rails
// it is lofted along the path (varied_sweep), twisted round a whole closed path
// made by closed_twist_sweep, circles about the path as without the twist; else it
// is swept by the kernel in the frames of `mode`, in pieces where it passes
// through itself (swept_resolving_folds, which is told of a path that is one
// helix, whose turns may touch).
ShapePtr sweep_of(const SweepSpec& requested, const GivenProfile* given, Attempt& attempt) {
  // (A body face as the profile, mitcad#543, sets the frame to its plane.)
  SweepSpec spec = requested;
  if (spec.regions.empty() && !spec.profile_body && given == nullptr) {
    throw std::invalid_argument("no profiles to sweep");
  }
  if (spec.profile_body && (spec.twist != 0.0 || spec.taper != 0.0 || spec.scale != 1.0 || !spec.rail.empty() ||
                            !spec.rail2.empty() || !spec.guide.empty())) {
    throw std::invalid_argument(
        "unsupported: a sweep of a body face with twists, tapers, end scales, guide rails or guide surfaces");
  }
  check_numbers(spec);
  return detail::run("sweep", [&] {
    const std::vector<detail::SweepFace> faces =
        given != nullptr    ? std::vector<detail::SweepFace>{given->face}
        : spec.profile_body ? std::vector<detail::SweepFace>{profile_face_of(spec, spec.frame)}
                            : detail::merged(detail::region_faces(spec.feature, spec.frame, spec.regions));
    const Spine path(detail::path_wire(spec.path));
    const gp_Pln plane(spec.frame.origin, spec.frame.normal());
    double at = given != nullptr ? given->at : snapped_to_end(path, profile_on_path(path, plane, faces));
    attempt.profile = path.point(at);
    attempt.start = path.point(0.0);
    Range range = swept_range(path, at, spec.extent1, spec.extent2);
    if (given != nullptr) {
      at = within(range, path, at);
    } else if (spec.older_start && at == 0.0) {
      range = older_range(spec, range, path, plane, faces);
    }
    // Points as profiles (mitcad#4115): the sides of the profile on their
    // own, narrowed to the points.
    if (spec.start_tip || spec.end_tip) {
      const ShapePtr narrowed = tipped_sweep(spec, faces, path, at, range, attempt);
      const ShapePtr tipped = detail::finished(*narrowed, "the sweep");
      if (!surely_forwards(spec, faces, path.part(range.from, range.to), path, at, spec.twist != 0.0, attempt)) {
        refuse_inside_out(*tipped, "the sweep", path.point(at));
      }
      if (attempt.fold) {
        detail::keep_folded(*tipped, "the sweep", "the profile", *attempt.fold);
      }
      if (attempt.resolved) {
        tipped->add_info(detail::kFoldsResolved);
      }
      return tipped;
    }
    // From here on the profile's place is measured as the part is
    // (mitcad#6993), `on_path` its place on the path itself.
    const double on_path = at;
    at = place_in_part(range, path, at);
    const TopoDS_Wire part = path.part(range.from, range.to);
    const SweepOptions options = checked_options(spec, range);
    const bool on_surface = options.on_surface;
    const bool varied = options.varied;
    // A fixed binormal (mitcad#397) only for a plain perpendicular sweep.
    if (spec.binormal && (varied || on_surface || spec.orientation == SweepOrientation::Parallel)) {
      throw std::invalid_argument(
          "unsupported: a fixed binormal with twists, tapers, guide rails, guide surfaces or parallel orientation");
    }
    // A Frenet or auxiliary frame (mitcad#539), likewise.
    const int frames = int(spec.frenet) + int(!spec.auxiliary.empty()) + int(spec.constant_binormal.has_value());
    const bool framed = frames > 0;
    if (frames > 1) {
      throw std::invalid_argument(
          "a sweep follows the Frenet frame, an auxiliary curve or a constant binormal, not both");
    }
    if (framed && (varied || on_surface || spec.binormal || spec.orientation == SweepOrientation::Parallel)) {
      throw std::invalid_argument(
          "unsupported: a Frenet or auxiliary frame with twists, tapers, guide rails, guide surfaces, a fixed "
          "binormal or parallel orientation");
    }
    if (spec.binormal) {
      detail::require_binormal_frames(part, *spec.binormal);
    }
    // (mitcad#8102) Twisted round a whole closed path; circles about the path
    // are swept as without the twist, which changes nothing about them.
    const bool twisted_round = varied && range.around && !circles_about_path(faces, path, on_path);
    const bool lofted = varied && !range.around;
    ShapePtr result;
    bool resolved = false;
    // (mitcad#4681) A taper that closes the profile is refused with how far
    // along the path it does.
    const auto tapered = [&](const std::function<ShapePtr()>& build) {
      try {
        return build();
      } catch (const std::invalid_argument& error) {
        if (spec.taper == 0.0 || std::string(error.what()) != kTaperCloses) {
          throw;
        }
        throw std::invalid_argument(taper_closes_message(faces, spec.taper));
      }
    };
    // (mitcad#7388) A straight path and one rail from the profile's outline
    // to a common end, where the planes square to the path do not serve: the
    // profile in planes parallel to its own. Null for any other sweep, whose
    // refusal stands. (Not for a surface sweep's chain, `given`.)
    const auto to_shared_tip = [&]() -> ShapePtr {
      const double length = path.length();
      const double slack = 1e-9 * std::max(1.0, length);
      const bool at_start = at <= slack;
      if (given != nullptr || spec.rail_point != RailPoint::Plane || spec.scaling != ProfileScaling::Scale ||
          spec.rail.empty() || !spec.rail2.empty() || faces.size() != 1 || (!at_start && at < length - slack)) {
        return nullptr;
      }
      return detail::shared_tip_sweep(faces.front(), spec.frame.normal(), path, at_start,
                                      Spine(detail::path_wire(spec.rail)),
                                      at_start ? range.to : length - range.from,
                                      detail::cap_names(spec.feature, "start", faces.front()),
                                      detail::cap_names(spec.feature, "end", faces.front()));
    };
    if (twisted_round) {
      result = closed_twist_sweep(spec, faces, path, on_path, attempt);
      resolved = attempt.resolved;
    } else if (lofted) {
      Variation variation = variation_of(spec, path, range);
      variation.sections = &attempt.sections;
      variation.fold = &attempt.fold;
      variation.resolved = &attempt.resolved;
      variation.widest = &attempt.widest;
      if (creased(variation, path, at, range)) {
        // Each side is swept from the profile and the two are fused; the far
        // ends keep their caps (start beyond the profile, end before it).
        variation.swept = range.to - range.from;
        std::vector<ShapePtr> sides;
        for (const auto& [from, to] : {std::pair{at, range.to}, std::pair{range.from, at}}) {
          Range side;
          side.from = from;
          side.to = to;
          side.at_start = false;
          variation.from = from;
          const TopoDS_Wire side_part = path.part(from, to);
          sides.push_back(tapered([&] { return varied_sweep(spec, faces, side_part, at, variation, side); }));
        }
        result = detail::fused(sides, "the sweep");
      } else {
        try {
          result = tapered([&] { return varied_sweep(spec, faces, part, at, variation, range); });
        } catch (const RailNotBesidePath&) {
          result = to_shared_tip();
          if (!result) {
            throw;
          }
        }
      }
      resolved = attempt.resolved;
    } else if (spec.orientation == SweepOrientation::Parallel) {
      PipeMode mode;
      mode.kind = PipeMode::Kind::Fixed;
      mode.fixed = gp_Ax2(path.point(on_path), path.tangent(on_path));
      detail::allow_turns(mode, detail::frame_turns(Spine(part)), detail::kTurnsFit);
      result = parallel_sweep(spec, faces, part, mode, at, range);
    } else {
      if (on_surface) {
        result = guided_sweep(spec, faces, part, at - range.from, range, resolved, attempt.fold);
      } else {
        PipeMode mode = detail::perpendicular_mode(path, spec.path);
        TopoDS_Wire spine = part;
        if (spec.binormal) {
          mode.kind = PipeMode::Kind::Support;
          mode.support = detail::binormal_support(part, *spec.binormal, spine);
        } else if (spec.frenet) {
          mode.kind = PipeMode::Kind::Frenet;
        } else if (!spec.auxiliary.empty()) {
          mode.kind = PipeMode::Kind::Auxiliary;
          mode.auxiliary = detail::path_wire(spec.auxiliary);
          mode.curvilinear = spec.curvilinear;
        } else if (spec.constant_binormal) {
          mode.kind = PipeMode::Kind::Binormal;
          mode.binormal = *spec.constant_binormal;
        } else if (mode.kind == PipeMode::Kind::CorrectedFrenet && !range.around) {
          // (mitcad#3489) Along a smooth path in no plane that runs straight
          // at a point (a Blend Curve's straight end), where the Frenet
          // frame is not defined, the frames carried along the swept part
          // without twisting, as a varied sweep's: the corrected Frenet
          // frame jumps there and the profile could not be swept.
          if (const std::optional<PipeMode> carried = detail::carried_mode(Spine(part))) {
            mode = *carried;
          } else if (circles_about_path(faces, path, on_path)) {
            // (mitcad#8094) As a round pipe: the same solid in any frame.
            mode.discrete = detail::normal_turns_over(Spine(part));
          }
        }
        // (mitcad#7890) Pieces for the turns of the path, a Helix Curve's.
        detail::allow_turns(mode, detail::frame_turns(Spine(spine)), detail::kTurnsFit);
        const double tolerance = framed ? kFramedTolerance : kPipeTolerance;
        std::vector<detail::SweptProfile> profiles;
        for (const detail::SweepFace& face : faces) {
          const auto [first, last] = cap_order(range, detail::cap_names(spec.feature, "start", face),
                                               detail::cap_names(spec.feature, "end", face));
          profiles.push_back({detail::face_loops(face.face, face.edges), first, last});
        }
        const auto swept_along = [&](const std::vector<detail::SweptProfile>& sections, const TopoDS_Wire& along,
                                     const PipeMode& frame) {
          std::vector<ShapePtr> parts;
          for (const detail::SweptProfile& profile : sections) {
            const std::vector<NamedWire>& loops = profile.loops;
            const ShapePtr outer =
                detail::pipe_shell(loops.front(), along, frame, profile.first, profile.last, tolerance);
            std::vector<ShapePtr> holes;
            for (std::size_t l = 1; l < loops.size(); ++l) {
              holes.push_back(detail::pipe_shell(loops[l], along, frame, {}, {}, tolerance));
            }
            // (Along an auxiliary curve, a Flex item's frames, the holes'
            // sides lie inside the outer sides all along: joined without a
            // boolean, which took minutes at the framed tolerance.)
            parts.push_back(frame.kind == PipeMode::Kind::Auxiliary
                                ? detail::with_holes_joined(outer, holes, profile.first, profile.last, "the sweep")
                                : detail::with_holes(outer, holes, "the sweep"));
          }
          return detail::fused(parts, "the sweep");
        };
        const auto whole = [&] { return swept_along(profiles, spine, mode); };
        // (mitcad#6896) Where that is unsound round a whole closed path in
        // no plane, circles about the path are swept as a circular pipe is:
        // from the path's start, with frames that close there.
        std::optional<std::vector<detail::SweptProfile>> circles;
        std::function<ShapePtr()> closing;
        if (range.around && mode.kind == PipeMode::Kind::CorrectedFrenet) {
          circles = circles_at_start(profiles, path, at, tolerance);
        }
        if (circles) {
          closing = closing_circles(spec.path, path, [&](const TopoDS_Wire& along, const PipeMode& frame) {
            return swept_along(*circles, along, frame);
          });
        }
        detail::UnfoldedSweep closed;
        std::function<ShapePtr()> close_circles;
        if (closing) {
          close_circles = [&] {
            // (Looked at for folds here too: profiles that are circles about
            // the path only within the tolerance were not looked at before.)
            detail::FoldedSweep tube;
            tube.spine = &path;
            tube.around = true;
            tube.mode = mode;
            tube.tolerance = tolerance;
            tube.what = "the sweep";
            tube.tell_folds = !spec.bends_warned;
            closed = detail::swept_resolving_folds(tube, *circles, closing);
            return closed.shape;
          };
        }
        // (mitcad#1697) Where the sweep passes through itself, in pieces.
        const Spine swept(spine);
        detail::FoldedSweep folded;
        folded.spine = &swept;
        folded.at = std::clamp(at - range.from, 0.0, swept.length());
        folded.around = range.around;
        folded.mode = mode;
        folded.tolerance = tolerance;
        folded.what = "the sweep";
        folded.tell_folds = !spec.bends_warned;
        folded.asked_binormal = spec.constant_binormal.has_value();
        // (mitcad#8169) As perpendicular_mode sweeps along a helix alone.
        if (const ModelCurve& curve = spec.path.front().curve;
            spec.path.size() == 1 && curve.kind == ModelCurveKind::Helix && mode.kind == PipeMode::Kind::Binormal &&
            !folded.asked_binormal) {
          folded.screw = detail::Screw{gp_Ax1(curve.center, curve.normal), std::abs(curve.minor)};
        }
        const detail::UnfoldedSweep unfolded =
            detail::swept_resolving_folds(folded, profiles, whole, close_circles);
        result = unfolded.shape;
        const bool from_closed = closed.shape && closed.shape == result;
        resolved = unfolded.resolved || (closed.resolved && from_closed);
        // (mitcad#7065) Given in one piece although it passes through itself.
        for (const std::optional<detail::BendFold>& fold : {unfolded.fold, from_closed ? closed.fold : std::nullopt}) {
          if (fold) {
            detail::note_fold(attempt.fold, *fold);
          }
        }
        // (mitcad#5958) The sides along the path's lines and arcs on their
        // exact surfaces (cylinders, tori, planes, cones): in the carried
        // and corrected Frenet modes OCCT approximates them as B-splines.
        std::vector<NamedWire> loops;
        for (const detail::SweptProfile& profile : profiles) {
          loops.insert(loops.end(), profile.loops.begin(), profile.loops.end());
        }
        if (ShapePtr exact = detail::exact_piece_sides(*result, swept, folded.at, loops, mode, tolerance)) {
          result = exact;
        }
      }
    }
    if (given != nullptr) {
      // (mitcad#7065) Its walls say so too (swept_walls).
      if (attempt.fold) {
        refuse_inside_out(*result, "the sweep", attempt.fold->at);
      }
      return result;
    }
    ShapePtr done = detail::finished(*result, "the sweep");
    if (!spec.caller_measures && !surely_forwards(spec, faces, part, path, on_path, lofted || twisted_round, attempt)) {
      refuse_inside_out(*done, "the sweep", path.point(on_path));
    }
    // (mitcad#7054) A sweep that passes through itself says so.
    if (attempt.fold) {
      detail::keep_folded(*done, "the sweep", "the profile", *attempt.fold);
    }
    if (resolved) {
      done->add_info(detail::kFoldsResolved);
    }
    return done;
  });
}

// Surface sweeps of chains of curves with a sweep's options (mitcad#6975).

// (mitcad#6975) The refusal of a taper of open curves with no side to lean
// to, as core/model-base's KernelError lists it for the translations.
constexpr const char* kTaperNoSide =
    "the Taper Angle has no side to lean the open curves to: they run straight through the path; move them beside "
    "the path or sweep a closed profile";

// How far apart the ends of two lofted runs or of two swept sides may lie to
// be sewn: ten times the lofts' tolerance, twice the pipes'.
constexpr double kRunsMeet = 1.0e-5;
constexpr double kSidesMeet = 2.0 * kPipeTolerance;

// A chain's loop, its edges named after the walls they sweep, and what its
// taper offsets: the chain itself in its plane, and which side of it
// (looking against the plane's normal, along the chain) is outwards.
struct SheetChain {
  const detail::SweptChain* curves = nullptr;
  NamedWire loop;
  gp_Pln plane;
  bool outward_left = false;
};

// The side of an open chain that a widening taper leans it to: away from the
// area between the chain and the straight line that joins its ends, the
// side its walls lean to as walls of the profile closed so; for a chain
// that bounds none (a line, or bends that weigh even), away from the path's
// point `on_path`.
bool leans_left(const detail::SweptChain& chain, const gp_Pln& plane, const gp_Pnt& on_path) {
  const Spine run(chain.wire);
  const gp_Pnt origin = run.point(0.0);
  const gp_Vec x(plane.XAxis().Direction());
  const gp_Vec normal(plane.Axis().Direction());
  const gp_Vec y = normal.Crossed(x);
  const int samples = 256 * run.edge_count();
  double area = 0.0; // twice the area, counter-clockwise about the normal
  double size = 0.0;
  gp_Vec2d before(0.0, 0.0);
  for (int i = 1; i <= samples; ++i) {
    const gp_Vec d(origin, run.point(run.length() * i / samples));
    const gp_Vec2d here(d.Dot(x), d.Dot(y));
    area += before.Crossed(here);
    size = std::max(size, here.Magnitude());
    before = here;
  }
  if (std::abs(area) > 1.0e-6 * size * size) {
    return area < 0.0;
  }
  const double foot = run.nearest(on_path);
  const double side = normal.Dot(gp_Vec(run.tangent(foot)).Crossed(gp_Vec(run.point(foot), on_path)));
  if (std::abs(side) <= Precision::Confusion()) {
    throw std::invalid_argument(kTaperNoSide);
  }
  return side < 0.0;
}

// The chain moved out by `lean` in its plane (in where negative), its walls'
// names on its edges.
NamedWire leaned(const SheetChain& chain, double lean) {
  try {
    OCC_CATCH_SIGNALS
    detail::SweptChain moved_out = detail::offset_chain(chain.plane, *chain.curves, std::abs(lean),
                                                        (lean > 0.0) == chain.outward_left);
    NamedWire result;
    result.wire = moved_out.wire;
    for (std::size_t i = 0; i < moved_out.edges.size(); ++i) {
      result.edges.emplace_back(moved_out.edges[i].first, chain.loop.edges[i].second);
    }
    return result;
  } catch (const Cancelled&) {
    throw;
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const std::exception& error) {
    if (std::string(error.what()).find("out of memory") != std::string::npos) {
      throw;
    }
    throw std::invalid_argument(kTaperClosesSomewhere);
  }
}

// Sheets of one chain sewn along the edges where they meet, their pieces of
// a wall numbered.
ShapePtr sewn(const std::vector<ShapePtr>& sheets, double tolerance) {
  if (sheets.empty()) {
    throw std::invalid_argument("the sweep covers none of the path");
  }
  if (sheets.size() == 1) {
    return sheets.front();
  }
  std::vector<const Shape*> parts;
  parts.reserve(sheets.size());
  for (const ShapePtr& sheet : sheets) {
    parts.push_back(sheet.get());
  }
  return stitch(parts, tolerance);
}

// Adds the walls through a chain's copies along the spine to `runs`, run by
// run as lofted_sweep's. `around`: once round a closed path, the last copy on
// the first.
void add_walls_through(std::vector<ShapePtr>& runs, const SheetChain& chain, const Spine& spine,
                       const Copies& copies, const Variation& variation, bool around) {
  const std::vector<TopoDS_Edge> own = detail::loop_edges({chain.loop});
  std::vector<NamedWire> at_station;
  at_station.reserve(copies.stations.size());
  for (std::size_t i = 0; i < copies.stations.size(); ++i) {
    const double lean = lean_at(variation, copies, i);
    const NamedWire shaped = std::abs(lean) > Precision::Confusion() ? leaned(chain, lean) : chain.loop;
    at_station.push_back(i == copies.k0 ? shaped : moved(shaped, copies.placements[i], copies.affine));
  }
  // (mitcad#8093) Where the copies turn back in a bend, as the solid sweep's
  // (lofted_sweep), and the walls between them for where they meet.
  detail::ProfileCopies outline;
  outline.spine = &spine;
  outline.stations = copies.stations;
  outline.frames = copies.frames;
  outline.angles = copies.angles;
  outline.own = copies.k0;
  outline.normal = detail::normal_of_curves(own, chain.plane, copies.frames[copies.k0].Direction());
  outline.around = around;
  for (const NamedWire& copy : at_station) {
    outline.edges.push_back(detail::loop_edges({copy}));
  }
  if (variation.fold != nullptr) {
    if (const std::optional<detail::BendFold> fold = detail::fold_in_bend(outline)) {
      detail::note_fold(*variation.fold, *fold);
    }
  }
  if (variation.walls != nullptr) {
    variation.walls->add(outline);
  }
  for (std::size_t r = 0; r + 1 < copies.cuts.size(); ++r) {
    std::vector<TopoDS_Shape> sections;
    for (std::size_t i = copies.cuts[r]; i <= copies.cuts[r + 1]; ++i) {
      sections.push_back(at_station[i].wire);
    }
    runs.push_back(
        detail::through_sections(sections, at_station[copies.cuts[r]], NameList{}, NameList{}, false, false, false));
  }
}

// Adds the walls through a chain's copies along the part to `runs`, run by
// run as lofted_sweep's.
void add_lofted_walls(std::vector<ShapePtr>& runs, const SheetChain& chain, const TopoDS_Wire& part, double at,
                      const Variation& variation, const Range& range) {
  const Copies copies = placed_copies(part, at, variation, range, detail::loop_edges({chain.loop}));
  add_walls_through(runs, chain, Spine(part), copies, variation, false);
}

// (mitcad#8093) Notes in `fold` where the walls pass through themselves away
// from the bends, unless a fold is known already.
void note_crossing(const detail::WallTriangles& walls, std::optional<detail::BendFold>* fold) {
  if (fold == nullptr || *fold) {
    return;
  }
  if (const std::optional<gp_Pnt> at = walls.crossing()) {
    detail::note_fold(*fold, detail::BendFold{*at, std::nullopt});
  }
}

// A taper of an open chain round the corners of the path (mitcad#7216), by the
// laws of cornered_taper_sweep: each run between corners swept on its own, the
// taper carried on, and the corner's section run on along each tangent to the
// plane halving the corner. A solid's runs are fused there; a chain's walls
// are cut by that plane instead, each run's kept up to it. Outside the corner
// both sides end on the same section. Inside it the plane meets the runs
// before and after the corner's section, by how far the point lies inside, so
// one side has leaned less and the other more: between the two sections lies a
// step in the plane, a planar face of each curve.

// Edges by the chain's curve whose wall they bound.
using CurveEdges = std::vector<std::vector<TopoDS_Edge>>;

// The chain moved rigidly; `curves` holds its curves for the result.
SheetChain moved_chain(const SheetChain& chain, const gp_Trsf& move, detail::SweptChain& curves) {
  BRepBuilderAPI_Transform transform(chain.loop.wire, move, true);
  curves.wire = TopoDS::Wire(transform.Shape());
  curves.edges.clear();
  SheetChain result;
  for (std::size_t i = 0; i < chain.curves->edges.size(); ++i) {
    const auto& [edge, curve] = chain.curves->edges[i];
    const TopoDS_Edge image = TopoDS::Edge(transform.ModifiedShape(edge).Oriented(edge.Orientation()));
    curves.edges.emplace_back(image, curve);
    result.loop.edges.emplace_back(image, chain.loop.edges[i].second);
  }
  result.loop.wire = curves.wire;
  result.curves = &curves;
  result.plane = chain.plane.Transformed(move);
  result.outward_left = chain.outward_left;
  return result;
}

// The place in the chain of the curve that swept the face, from the number
// add_cornered_walls names the walls by ("<number>", "#k" for a piece).
std::size_t curve_of(const Shape& walls, int face) {
  if (walls.face_names(face).empty()) {
    throw std::runtime_error(kTaperRunsNotJoined);
  }
  return static_cast<std::size_t>(std::stoul(walls.face_names(face).front()));
}

// The walls of a corner's section run on from it, and the points where they
// end, all past the plane halving the corner.
struct RunOn {
  ShapePtr walls;
  std::vector<gp_Pnt> beyond;
};

RunOn run_on_walls(const NamedWire& section, const gp_Vec& way) {
  gp_Trsf shift;
  shift.SetTranslation(way);
  BRepBuilderAPI_Transform moved_on(section.wire, shift, true);
  RunOn result;
  result.walls = detail::through_sections({section.wire, moved_on.Shape()}, section, NameList{}, NameList{}, true,
                                          false, false);
  for (TopExp_Explorer v(moved_on.Shape(), TopAbs_VERTEX); v.More(); v.Next()) {
    result.beyond.push_back(BRep_Tool::Pnt(TopoDS::Vertex(v.Current())));
  }
  return result;
}

// A corner's mitre for a chain.
struct ChainMitre {
  RunOn ahead; // the section before the turn, run on out of the corner
  RunOn back;  // and the one after the turn, run back
  gp_Pln plane;
  // The plane as faces that part along the lines where the two sections'
  // planes meet it. On such a line a run's walls go over into the section run
  // on, so both sides are cut there, and the steps begin at their ends.
  std::vector<TopoDS_Face> faces;
};

ChainMitre chain_mitre(const SheetChain& chain, const TaperCorner& corner, double slope) {
  ChainMitre mitre;
  detail::SweptChain curves_before;
  detail::SweptChain curves_after;
  const SheetChain before = moved_chain(chain, corner.there, curves_before);
  const SheetChain after = moved_chain(before, corner.rotation, curves_after);
  const double lean = corner.along * slope;
  const auto shaped = [lean](const SheetChain& placed) {
    return std::abs(lean) > Precision::Confusion() ? leaned(placed, lean) : placed.loop;
  };
  const NamedWire section_before = shaped(before);
  const NamedWire section_after = shaped(after);
  const double reach = bounds_reach(section_before.wire, corner.point) + bounds_reach(section_after.wire, corner.point);
  const double run_on = mitre_run_on(reach, corner.turn);
  mitre.ahead = run_on_walls(section_before, gp_Vec(corner.into) * run_on);
  mitre.back = run_on_walls(section_after, gp_Vec(corner.out) * -run_on);
  mitre.plane = gp_Pln(corner.point, corner.mitre);
  const gp_Vec x(mitre.plane.XAxis().Direction());
  const gp_Vec y(mitre.plane.YAxis().Direction());
  // The lines through the corner's point by their angles in the plane, each
  // both ways; the same line once.
  constexpr double kSameLine = 1.0e-6;
  std::vector<double> lines;
  for (const gp_Pln& section : {before.plane, after.plane}) {
    const gp_Vec line = gp_Vec(section.Axis().Direction()).Crossed(gp_Vec(corner.mitre));
    if (line.Magnitude() <= kSameLine) {
      continue; // the section lies in the mitre plane
    }
    double angle = std::atan2(line.Dot(y), line.Dot(x));
    angle = angle < 0.0 ? angle + kPi : angle;
    const bool known = std::any_of(lines.begin(), lines.end(), [angle](double other) {
      const double apart = std::abs(angle - other);
      return std::min(apart, std::abs(kPi - apart)) <= kSameLine;
    });
    if (!known) {
      lines.push_back(angle);
    }
  }
  if (lines.empty()) {
    lines.push_back(0.0);
  }
  std::sort(lines.begin(), lines.end());
  const std::size_t count = lines.size();
  for (std::size_t i = 0; i < count; ++i) {
    lines.push_back(lines[i] + kPi);
  }
  lines.push_back(lines.front() + kTwoPi);
  // Wide enough for the walls within the corner, which a narrowing taper has
  // larger before it, and no wider: a run that bends may meet the plane again.
  const double wide = 2.5 * run_on / std::max(0.1, 1.0 - std::abs(slope) * std::tan(corner.turn / 2.0));
  for (std::size_t i = 0; i + 1 < lines.size(); ++i) {
    BRepBuilderAPI_MakePolygon outline;
    outline.Add(corner.point);
    const int steps = std::max(1, static_cast<int>(std::ceil((lines[i + 1] - lines[i]) / (kPi / 4.0) - 1.0e-9)));
    for (int s = 0; s <= steps; ++s) {
      const double angle = lines[i] + (lines[i + 1] - lines[i]) * s / steps;
      outline.Add(corner.point.Translated((x * std::cos(angle) + y * std::sin(angle)) * wide));
    }
    outline.Close();
    BRepBuilderAPI_MakeFace face(mitre.plane, outline.Wire(), true);
    if (!face.IsDone()) {
      throw std::runtime_error(kTaperRunsNotJoined);
    }
    mitre.faces.push_back(face.Face());
  }
  return mitre;
}

// How near the points of an edge lie to a mitre plane it was cut by, and how
// near the ends of edges that follow each other.
constexpr double kOnMitre = 1.0e-5;

bool on_plane(const TopoDS_Edge& edge, const gp_Pln& plane) {
  if (BRep_Tool::Degenerated(edge)) {
    return false;
  }
  const BRepAdaptor_Curve curve(edge);
  for (int i = 0; i <= 4; ++i) {
    const double u = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / 4.0;
    if (plane.Distance(curve.Value(u)) > kOnMitre) {
      return false;
    }
  }
  return true;
}

// The walls of a run up to a corner's mitre plane: split by its faces, without
// the pieces past it, which are those joined to the walls' end at `beyond`
// other than over the plane. `cut`: the edges in the plane where the kept
// walls end, by curve. `held`: edges of a cut made before, followed into the
// result; where one is lost the run is too short for the walls to pass both
// corners. Throws kTaperRunsNotJoined.
ShapePtr trimmed(const ShapePtr& walls, const ChainMitre& mitre, const std::vector<gp_Pnt>& beyond, CurveEdges& cut,
                 CurveEdges* held) {
  BRepAlgoAPI_Splitter splitter;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(walls->occt());
  NCollection_List<TopoDS_Shape> tools;
  for (const TopoDS_Face& face : mitre.faces) {
    tools.Append(face);
  }
  splitter.SetArguments(arguments);
  splitter.SetTools(tools);
  splitter.SetNonDestructive(true);
  detail::build(splitter);
  if (!splitter.IsDone() || splitter.HasErrors() || splitter.Shape().IsNull()) {
    throw std::runtime_error(kTaperRunsNotJoined);
  }
  detail::FaceNamer namer(splitter.Shape());
  namer.carry(splitter, *walls);
  const ShapePtr split = namer.shape();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  std::vector<std::vector<int>> faces_at; // of an edge
  std::vector<std::vector<int>> edges_of; // of a face, not in the plane
  std::vector<bool> in_plane;             // of an edge
  std::vector<int> open;                  // faces past the plane still to walk on from
  std::vector<bool> past(static_cast<std::size_t>(split->face_count()), false);
  for (int f = 0; f < split->face_count(); ++f) {
    edges_of.emplace_back();
    for (TopExp_Explorer e(split->face(f), TopAbs_EDGE); e.More(); e.Next()) {
      const int known = edges.Extent();
      const int index = edges.Add(e.Current());
      if (index > known) {
        faces_at.emplace_back();
        in_plane.push_back(on_plane(TopoDS::Edge(e.Current()), mitre.plane));
      }
      const auto place = static_cast<std::size_t>(index - 1);
      if (std::find(faces_at[place].begin(), faces_at[place].end(), f) == faces_at[place].end()) {
        faces_at[place].push_back(f);
      }
      if (!in_plane[place]) {
        edges_of.back().push_back(index - 1);
      }
    }
    for (TopExp_Explorer v(split->face(f), TopAbs_VERTEX); v.More() && !past[static_cast<std::size_t>(f)]; v.Next()) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
      if (std::any_of(beyond.begin(), beyond.end(),
                      [&p](const gp_Pnt& end) { return end.Distance(p) <= 10.0 * kRunsMeet; })) {
        past[static_cast<std::size_t>(f)] = true;
        open.push_back(f);
      }
    }
  }
  while (!open.empty()) {
    const int f = open.back();
    open.pop_back();
    for (const int e : edges_of[static_cast<std::size_t>(f)]) {
      for (const int next : faces_at[static_cast<std::size_t>(e)]) {
        if (!past[static_cast<std::size_t>(next)]) {
          past[static_cast<std::size_t>(next)] = true;
          open.push_back(next);
        }
      }
    }
  }
  BRep_Builder builder;
  TopoDS_Compound kept;
  builder.MakeCompound(kept);
  for (int f = 0; f < split->face_count(); ++f) {
    if (!past[static_cast<std::size_t>(f)]) {
      builder.Add(kept, split->face(f));
    }
  }
  for (std::size_t e = 0; e < faces_at.size(); ++e) {
    if (!in_plane[e] || faces_at[e].size() != 2) {
      continue;
    }
    const bool first_past = past[static_cast<std::size_t>(faces_at[e][0])];
    if (first_past != past[static_cast<std::size_t>(faces_at[e][1])]) {
      cut.at(curve_of(*split, faces_at[e][first_past ? 1 : 0]))
          .push_back(TopoDS::Edge(edges(static_cast<int>(e) + 1)));
    }
  }
  // The plane has to cut every curve's wall.
  if (std::any_of(cut.begin(), cut.end(), [](const std::vector<TopoDS_Edge>& of) { return of.empty(); })) {
    throw std::runtime_error(kTaperRunsNotJoined);
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> kept_edges;
  TopExp::MapShapes(kept, TopAbs_EDGE, kept_edges);
  if (held != nullptr) {
    for (std::vector<TopoDS_Edge>& of : *held) {
      for (TopoDS_Edge& edge : of) {
        const NCollection_List<TopoDS_Shape> images = splitter.Modified(edge);
        if (images.Extent() == 1) {
          edge = TopoDS::Edge(images.First());
        }
        if (images.Extent() > 1 || !kept_edges.Contains(edge)) {
          throw std::runtime_error(kTaperRunsNotJoined);
        }
      }
    }
  }
  detail::FaceNamer kept_namer(kept);
  for (int f = 0; f < split->face_count(); ++f) {
    if (!past[static_cast<std::size_t>(f)]) {
      kept_namer.add(split->face(f), std::to_string(curve_of(*split, f)));
    }
  }
  return kept_namer.shape();
}

// Edges that follow each other, end to end: edge i from points[i] to
// points[i + 1].
struct CutPath {
  std::vector<TopoDS_Edge> edges;
  std::vector<gp_Pnt> points;
};

std::pair<gp_Pnt, gp_Pnt> ends_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return {curve.Value(curve.FirstParameter()), curve.Value(curve.LastParameter())};
}

// One curve's cut edges in order. Throws kTaperRunsNotJoined where they are
// not one path.
CutPath path_of(std::vector<TopoDS_Edge> edges) {
  CutPath path;
  const auto [first, last] = ends_of(edges.front());
  path.edges.push_back(edges.front());
  path.points = {first, last};
  edges.erase(edges.begin());
  while (!edges.empty()) {
    bool found = false;
    for (std::size_t i = 0; i < edges.size() && !found; ++i) {
      const auto [a, b] = ends_of(edges[i]);
      for (const auto& [from, to] : {std::pair{a, b}, std::pair{b, a}}) {
        if (from.Distance(path.points.back()) <= kOnMitre) {
          path.edges.push_back(edges[i]);
          path.points.push_back(to);
          found = true;
        } else if (from.Distance(path.points.front()) <= kOnMitre) {
          path.edges.insert(path.edges.begin(), edges[i]);
          path.points.insert(path.points.begin(), to);
          found = true;
        }
        if (found) {
          edges.erase(edges.begin() + static_cast<std::ptrdiff_t>(i));
          break;
        }
      }
    }
    if (!found) {
      throw std::runtime_error(kTaperRunsNotJoined);
    }
  }
  return path;
}

// Whether the edges a0 to a1 of `a` lie on the edges b0 to b1 of `b`.
bool same_line(const CutPath& a, std::size_t a0, std::size_t a1, const CutPath& b, std::size_t b0, std::size_t b1) {
  for (std::size_t i = a0; i < a1; ++i) {
    const BRepAdaptor_Curve curve(a.edges[i]);
    for (int k = 1; k <= 3; ++k) {
      const double u = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 4.0;
      const TopoDS_Vertex point = BRepBuilderAPI_MakeVertex(curve.Value(u)).Vertex();
      double least = std::numeric_limits<double>::infinity();
      for (std::size_t j = b0; j < b1; ++j) {
        BRepExtrema_DistShapeShape distance(point, b.edges[j]);
        if (distance.IsDone() && distance.NbSolution() > 0) {
          least = std::min(least, distance.Value());
        }
      }
      if (least > kOnMitre) {
        return false;
      }
    }
  }
  return true;
}

// The step in the mitre plane between the edges a0 to a1 of one side's cut and
// b0 to b1 of the other's, closed by a line at an end where the two lie apart.
ShapePtr step_face(const gp_Pln& plane, const CutPath& a, std::size_t a0, std::size_t a1, const CutPath& b,
                   std::size_t b0, std::size_t b1, const std::string& name) {
  // Round the step: each side from one point to the next, by an edge's own
  // curve or (null) a line.
  struct Side {
    TopoDS_Edge edge;
    gp_Pnt from;
    gp_Pnt to;
  };
  std::vector<Side> sides;
  for (std::size_t i = a0; i < a1; ++i) {
    sides.push_back({a.edges[i], a.points[i], a.points[i + 1]});
  }
  if (a.points[a1].Distance(b.points[b1]) > kOnMitre) {
    sides.push_back({TopoDS_Edge(), a.points[a1], b.points[b1]});
  }
  for (std::size_t i = b1; i > b0; --i) {
    sides.push_back({b.edges[i - 1], b.points[i], b.points[i - 1]});
  }
  if (b.points[b0].Distance(a.points[a0]) > kOnMitre) {
    sides.push_back({TopoDS_Edge(), b.points[b0], a.points[a0]});
  }
  BRep_Builder builder;
  // One vertex where a side ends and the next begins, over both points.
  std::vector<TopoDS_Vertex> starts(sides.size());
  for (std::size_t i = 0; i < sides.size(); ++i) {
    const gp_Pnt& end = sides[i].to;
    const gp_Pnt& start = sides[(i + 1) % sides.size()].from;
    const gp_Pnt middle((end.XYZ() + start.XYZ()) / 2.0);
    builder.MakeVertex(starts[(i + 1) % sides.size()], middle,
                       Precision::Confusion() + 0.51 * end.Distance(start));
  }
  BRepBuilderAPI_MakeWire wire;
  for (std::size_t i = 0; i < sides.size(); ++i) {
    const TopoDS_Vertex& from = starts[i];
    const TopoDS_Vertex& to = starts[(i + 1) % sides.size()];
    if (sides[i].edge.IsNull()) {
      wire.Add(BRepBuilderAPI_MakeEdge(from, to).Edge());
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(sides[i].edge, first, last);
    if (curve.IsNull()) {
      throw std::runtime_error(kTaperRunsNotJoined);
    }
    const bool forward = curve->Value(first).Distance(sides[i].from) <= curve->Value(last).Distance(sides[i].from);
    BRepBuilderAPI_MakeEdge edge(curve, forward ? from : to, forward ? to : from, first, last);
    if (!edge.IsDone()) {
      throw std::runtime_error(kTaperRunsNotJoined);
    }
    wire.Add(forward ? edge.Edge() : TopoDS::Edge(edge.Edge().Reversed()));
  }
  if (!wire.IsDone()) {
    throw std::runtime_error(kTaperRunsNotJoined);
  }
  BRepBuilderAPI_MakeFace face(plane, wire.Wire(), true);
  if (!face.IsDone() || !detail::is_valid(face.Face())) {
    throw std::runtime_error(kTaperRunsNotJoined);
  }
  detail::FaceNamer namer(face.Face());
  namer.add(face.Face(), name);
  return namer.shape();
}

// Adds the steps of one curve between the cuts of the two sides of a corner:
// none where they lie on each other, a face between each two points where they
// meet (or their ends) where they lie apart.
void add_steps(std::vector<ShapePtr>& runs, const gp_Pln& plane, const std::vector<TopoDS_Edge>& before,
               const std::vector<TopoDS_Edge>& after, const std::string& name) {
  const CutPath a = path_of(before);
  CutPath b = path_of(after);
  const double as_is = a.points.front().Distance(b.points.front()) + a.points.back().Distance(b.points.back());
  const double turned = a.points.front().Distance(b.points.back()) + a.points.back().Distance(b.points.front());
  if (turned < as_is) {
    std::reverse(b.edges.begin(), b.edges.end());
    std::reverse(b.points.begin(), b.points.end());
  }
  std::size_t a0 = 0;
  std::size_t b0 = 0;
  const auto step = [&](std::size_t a1, std::size_t b1) {
    const bool apart = !same_line(a, a0, a1, b, b0, b1) || !same_line(b, b0, b1, a, a0, a1);
    if (apart) {
      if (a1 == a0 || b1 == b0) {
        throw std::runtime_error(kTaperRunsNotJoined);
      }
      runs.push_back(step_face(plane, a, a0, a1, b, b0, b1, name));
    }
    a0 = a1;
    b0 = b1;
  };
  for (std::size_t i = 0; i < a.points.size(); ++i) {
    for (std::size_t j = b0; j < b.points.size(); ++j) {
      if (a.points[i].Distance(b.points[j]) <= kOnMitre) {
        step(i, j);
        break;
      }
    }
  }
  step(a.edges.size(), b.edges.size());
}

// Adds the walls of an open chain along the part to `runs`, cut at its
// corners, and the steps there.
void add_cornered_walls(std::vector<ShapePtr>& runs, const SheetChain& chain, const Spine& spine,
                        const CorneredPart& cornered, const Variation& variation, const Range& range) {
  // The walls named by their curves' places, as one name may be in the chain
  // twice.
  const std::size_t curves = chain.loop.edges.size();
  SheetChain numbered = chain;
  for (std::size_t i = 0; i < curves; ++i) {
    numbered.loop.edges[i].second = std::to_string(i);
  }
  const double slope = std::tan(variation.taper);
  std::vector<ChainMitre> mitres;
  mitres.reserve(cornered.corners.size());
  for (const TaperCorner& corner : cornered.corners) {
    mitres.push_back(chain_mitre(numbered, corner, slope));
  }
  CurveEdges before; // the cut at the end of the run before
  for (std::size_t k = 0; k < cornered.runs.size(); ++k) {
    const TaperRun& along = cornered.runs[k];
    detail::SweptChain placed_curves;
    const SheetChain placed = k == 0 ? numbered : moved_chain(numbered, along.placed, placed_curves);
    Variation run = variation;
    run.carried = std::abs(along.near_end - cornered.s0);
    run.from = variation.from + along.from;
    Range run_range = range;
    run_range.from = range.from + along.from;
    run_range.to = range.from + along.to;
    // (Each run on its own: inside a corner the walls of two runs cross before
    // they are cut there.)
    detail::WallTriangles own_walls;
    run.walls = &own_walls;
    std::vector<ShapePtr> pieces;
    if (k > 0) {
      pieces.push_back(mitres[k - 1].back.walls);
    }
    add_lofted_walls(pieces, placed, spine.part(along.from, along.to), range.from + along.near_end, run, run_range);
    note_crossing(own_walls, variation.fold);
    if (k < mitres.size()) {
      pieces.push_back(mitres[k].ahead.walls);
    }
    ShapePtr walls = sewn(pieces, kRunsMeet);
    CurveEdges end(curves);
    if (k < mitres.size()) {
      walls = trimmed(walls, mitres[k], mitres[k].ahead.beyond, end, nullptr);
    }
    if (k > 0) {
      CurveEdges start(curves);
      walls = trimmed(walls, mitres[k - 1], mitres[k - 1].back.beyond, start, k < mitres.size() ? &end : nullptr);
      for (std::size_t i = 0; i < curves; ++i) {
        add_steps(runs, mitres[k - 1].plane, before[i], start[i], chain.loop.edges[i].second);
      }
    }
    detail::FaceNamer namer(walls->occt());
    for (int f = 0; f < walls->face_count(); ++f) {
      namer.add(walls->face(f), chain.loop.edges.at(curve_of(*walls, f)).second);
    }
    runs.push_back(namer.shape());
    before = std::move(end);
  }
}

// Refuses walls round corners that did not come out as one sound sheet, as
// the solid sweep refuses runs that do not fuse to a valid body.
void require_one_sheet(const TopoDS_Shape& sheet) {
  int shells = 0;
  for (TopExp_Explorer it(sheet, TopAbs_SHELL); it.More(); it.Next()) {
    ++shells;
  }
  const bool loose = TopExp_Explorer(sheet, TopAbs_FACE, TopAbs_SHELL).More();
  if (shells != 1 || loose || !detail::is_valid(sheet)) {
    throw std::runtime_error(kTaperRunsNotJoined);
  }
}

// The walls of a chain turned with the normal of guide surfaces (guide_mode),
// along `piece` from the chain on.
ShapePtr guided_walls(const SheetChain& chain, const TopoDS_Wire& piece, const std::vector<TopoDS_Face>& support) {
  TopoDS_Wire spine;
  const PipeMode mode = guide_mode(piece, support, spine);
  BRepOffsetAPI_MakePipeShell pipe(spine);
  pipe.SetTolerance(kPipeTolerance, kPipeTolerance, 1.0e-2);
  detail::set_mode(pipe, mode);
  // Mitred from a turn of 1e-4 rad on, as the pipes' mitres (port patch 1662).
  pipe.SetTransitionMode(BRepBuilderAPI_RightCorner, 1.0e-4);
  pipe.Add(chain.loop.wire, false, false);
  detail::build(pipe);
  if (!pipe.IsDone()) {
    throw std::runtime_error("the curves could not be swept along the path");
  }
  if (mode.fit_within > 0.0 && !(pipe.ErrorOnSurface() <= mode.fit_within)) {
    throw std::runtime_error(detail::kTooManyTurns);
  }
  detail::FaceNamer namer(pipe.Shape());
  for (const auto& [edge, name] : chain.loop.edges) {
    namer.generated(pipe, edge, name);
  }
  return namer.shape();
}

// (mitcad#8200) The walls of a chain once round a whole closed path as one
// sheet, sewn run to run and where the last copies end on the first ones, the
// chain's own `edges`; throws where they do not close there.
ShapePtr closed_sheet(const std::vector<ShapePtr>& walls, const std::vector<TopoDS_Edge>& edges) {
  std::vector<const Shape*> sheets;
  sheets.reserve(walls.size());
  for (const ShapePtr& wall : walls) {
    sheets.push_back(wall.get());
  }
  const ShapePtr joined = stitch(sheets, kClosesRound);
  // An edge left open at the chain's place lies on the chain all along.
  const OutlineCurves chain(edges);
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapesAndUniqueAncestors(joined->occt(), TopAbs_EDGE, TopAbs_FACE, faces);
  int open = 0;
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Edge edge = TopoDS::Edge(faces.FindKey(i));
    if (faces(i).Extent() != 1 || BRep_Tool::Degenerated(edge) ||
        BRep_Tool::IsClosed(edge, TopoDS::Face(faces(i).First()))) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double run = curve.LastParameter() - first;
    if (chain.holds(curve.Value(first + run * 0.25)) && chain.holds(curve.Value(first + run * 0.5)) &&
        chain.holds(curve.Value(first + run * 0.75))) {
      ++open;
    }
  }
  int pieces = 0;
  for (TopExp_Explorer it(joined->occt(), TopAbs_SHELL); it.More(); it.Next()) {
    ++pieces;
  }
  for (TopExp_Explorer it(joined->occt(), TopAbs_FACE, TopAbs_SHELL); it.More(); it.Next()) {
    ++pieces;
  }
  if (open > 0 || pieces != 1) {
    throw std::runtime_error("the sweep: its walls do not close round the path (" +
                             std::to_string(joined->face_count()) + " faces, " + std::to_string(open) +
                             " open edges)");
  }
  if (joined->occt().ShapeType() == TopAbs_SHELL) {
    return joined;
  }
  // The sewing gives a wall of one face that closes on itself as that face
  // without a shell, and the walls of a closed chain as a solid.
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  std::vector<Shape::NamedFace> named;
  for (TopExp_Explorer it(joined->occt(), TopAbs_FACE); it.More(); it.Next()) {
    builder.Add(shell, it.Current());
    named.push_back({it.Current(), joined->names_of_face(it.Current())});
  }
  shell.Closed(BRep_Tool::IsClosed(shell));
  return std::make_shared<Shape>(shell, named);
}

// (mitcad#8200) The walls of a chain that bounds no area with a twist once round
// a whole closed path, by the laws of the solid sweep (closed_twist_sweep):
// copies of the chain from its own place on, whose last lies on the first, where
// the walls are sewn. Refused in the solid sweep's words where the twist does
// not take the chain onto itself the way it runs.
ShapePtr closed_twist_walls(const SweepSpec& spec, SheetChain chain, const Spine& path, double at,
                            std::optional<detail::BendFold>& fold) {
  const Range range = once_round(path, at);
  const TopoDS_Wire part = path.part(range.from, range.to);
  const std::vector<TopoDS_Edge> edges = detail::loop_edges({chain.loop});
  detail::WallTriangles walls;
  Variation variation = variation_of(spec, path, range);
  variation.fold = &fold;
  variation.walls = &walls;
  const Copies copies = placed_copies(part, range.from, variation, range, edges);
  const OutlineCurves curves(edges);
  const ClosingTurn closing = closing_turn(edges, copies, variation.twist, [&](const gp_Trsf& motion) {
    return turned_onto(edges, curves, motion) && keeps_way(edges, curves, motion);
  });
  if (closing.order > 1) {
    chain.loop = cut_at(chain.loop, turned_corners(edges, closing));
  }
  std::vector<ShapePtr> runs;
  add_walls_through(runs, chain, Spine(part), copies, variation, true);
  note_crossing(walls, &fold);
  return closed_sheet(runs, edges);
}

// The walls of one chain that bounds no area (an open one), by the laws of
// the solid sweep: its copies placed and lofted alike (placed_copies), or
// turned with the guide surfaces' normal; a taper alone round corners of the
// path as cornered_taper_sweep's (add_cornered_walls). `place`: the chains'
// place on the path.
// (mitcad#8093) `fold`: where it is noted that they pass through themselves.
ShapePtr open_walls(const SweepSpec& spec, const detail::SweptChain& curves, const Spine& path, double place,
                    std::optional<detail::BendFold>& fold) {
  const Range range = swept_range(path, place, spec.extent1, spec.extent2);
  const double at = within(range, path, place);
  const SweepOptions options = checked_options(spec, range);
  SheetChain chain;
  chain.curves = &curves;
  chain.plane = gp_Pln(gp_Ax3(spec.frame.origin, spec.frame.normal(), spec.frame.x_axis));
  chain.loop.wire = curves.wire;
  for (const auto& [edge, curve] : curves.edges) {
    chain.loop.edges.emplace_back(edge, face_name(spec.feature, "side", curve));
  }
  if (options.varied && range.around) {
    return closed_twist_walls(spec, chain, path, place, fold);
  }
  if (!options.varied) {
    const std::vector<TopoDS_Face> support = guide_faces(spec.guide);
    // The path from the curves on, and back from them reversed: each pipe
    // shell starts at the curves.
    const double inside = 1e-9 * std::max(1.0, path.length());
    std::vector<ShapePtr> sides;
    if (range.to - at > inside) {
      sides.push_back(guided_walls(chain, path.part(at, range.to), support));
    }
    if (at - range.from > inside) {
      sides.push_back(guided_walls(chain, TopoDS::Wire(path.part(range.from, at).Reversed()), support));
    }
    return sewn(sides, kSidesMeet);
  }
  Variation variation = variation_of(spec, path, range);
  detail::WallTriangles walls;
  variation.fold = &fold;
  variation.walls = &walls;
  const TopoDS_Wire part = path.part(range.from, range.to);
  if (variation.taper != 0.0) {
    if (BRep_Tool::IsClosed(curves.wire)) {
      throw std::invalid_argument("a closed chain of curves does not bound an area; it may cross itself");
    }
    chain.outward_left = leans_left(curves, chain.plane, path.point(place));
  }
  std::vector<ShapePtr> runs;
  bool cornered = false;
  const auto add_walls = [&](const TopoDS_Wire& along, const Range& covered) {
    if (taper_alone(variation)) {
      const Spine spine(along);
      if (const std::optional<CorneredPart> corners =
              cornered_part(spine, std::clamp(at - covered.from, 0.0, spine.length()))) {
        add_cornered_walls(runs, chain, spine, *corners, variation, covered);
        cornered = true;
        return;
      }
    }
    add_lofted_walls(runs, chain, along, at, variation, covered);
  };
  const auto sheet = [&] {
    note_crossing(walls, &fold);
    ShapePtr joined = sewn(runs, kRunsMeet);
    if (cornered) {
      require_one_sheet(joined->occt());
    }
    return joined;
  };
  if (!creased(variation, path, at, range)) {
    add_walls(part, range);
    return sheet();
  }
  variation.swept = range.to - range.from;
  for (const auto& [from, to] : {std::pair{at, range.to}, std::pair{range.from, at}}) {
    Range side;
    side.from = from;
    side.to = to;
    side.at_start = false;
    variation.from = from;
    add_walls(path.part(from, to), side);
  }
  return sheet();
}

// The area a closed chain bounds in the sweep's plane as a profile, its
// edges named after the walls they sweep; none for an open chain, one that
// leaves the plane or one that crosses itself.
std::optional<detail::SweepFace> area_of_chain(const SweepSpec& spec, const detail::SweptChain& chain) {
  if (!BRep_Tool::IsClosed(chain.wire)) {
    return std::nullopt;
  }
  const gp_Pln plane(gp_Ax3(spec.frame.origin, spec.frame.normal(), spec.frame.x_axis));
  constexpr int kSamples = 16;
  for (const auto& [edge, curve_name] : chain.edges) {
    const BRepAdaptor_Curve curve(edge);
    for (int i = 0; i <= kSamples; ++i) {
      const double u =
          curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / static_cast<double>(kSamples);
      if (plane.Distance(curve.Value(u)) > 1.0e-5) {
        return std::nullopt;
      }
    }
  }
  BRepBuilderAPI_MakeFace area(plane, chain.wire, true);
  if (!area.IsDone() || !BRepCheck_Analyzer(area.Face()).IsValid()) {
    return std::nullopt;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> on_face;
  TopExp::MapShapes(area.Face(), TopAbs_EDGE, on_face);
  detail::SweepFace face{area.Face(), {}, {chain.edges.front().second}};
  for (const auto& [edge, curve_name] : chain.edges) {
    const int index = on_face.FindIndex(edge);
    if (index > 0) {
      face.edges.emplace_back(TopoDS::Edge(on_face(index)), face_name(spec.feature, "side", curve_name));
    }
  }
  return face;
}

} // namespace

ShapePtr sweep(const SweepSpec& spec) {
  Attempt attempt;
  return explained("the sweep", attempt, [&] { return sweep_of(spec, nullptr, attempt); });
}

namespace detail {

std::vector<ShapePtr> swept_walls(const SweepSpec& spec, const std::vector<SweptChain>& chains) {
  check_numbers(spec);
  if (chains.empty()) {
    throw std::invalid_argument("no curves to sweep");
  }
  const Spine path(path_wire(spec.path));
  std::vector<std::optional<SweepFace>> areas;
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const SweptChain& chain : chains) {
    areas.push_back(area_of_chain(spec, chain));
    builder.Add(compound, areas.back() ? TopoDS_Shape(areas.back()->face) : TopoDS_Shape(chain.wire));
  }
  // One place for all the chains, as a sweep's profiles have.
  const gp_Pln plane(spec.frame.origin, spec.frame.normal());
  const double at = snapped_to_end(path, shape_on_path(path, plane, compound, center_of(bounds_of(compound))));
  std::vector<ShapePtr> walls;
  for (std::size_t i = 0; i < chains.size(); ++i) {
    if (areas[i]) {
      // A closed chain is a profile: the solid sweep's walls.
      const GivenProfile given{*areas[i], at};
      Attempt attempt;
      walls.push_back(explained("the sweep", attempt, [&] {
        const ShapePtr swept = sweep_of(spec, &given, attempt);
        ShapePtr sheet = open_faces(*swept, spec.feature, {"start", "end"});
        if (attempt.fold) {
          note_folded(*sheet, "the sweep", "the profile", *attempt.fold);
        }
        return sheet;
      }));
    } else {
      // (mitcad#8093) An open one's walls too say where they fold.
      Attempt attempt;
      walls.push_back(explained("the sweep", attempt, [&] {
        return run("surface sweep", [&] {
          const ShapePtr sheet = open_walls(spec, chains[i], path, at, attempt.fold);
          if (attempt.fold) {
            if (!is_valid(sheet->occt())) {
              throw std::runtime_error("its walls are not a sound sheet");
            }
            note_folded(*sheet, "the sweep", "the profile", *attempt.fold);
          }
          return sheet;
        });
      }));
    }
  }
  return walls;
}

} // namespace detail

namespace {

// A regular section about `center` in the plane at right angles to
// `normal`: a circle of radius `radius`, or a polygon with its corners on
// that circle, the first at `angle` from `x` (counter-clockwise about the
// normal). Edges are named <feature>:<role><i> in order.
NamedWire section(const std::string& feature, const std::string& role, const gp_Pnt& center,
                  const gp_Dir& normal, const gp_Dir& x, double radius, int corners, double angle) {
  NamedWire wire;
  if (corners == 0) {
    const TopoDS_Edge edge =
        BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(center, normal, x), radius)).Edge();
    wire.wire = BRepBuilderAPI_MakeWire(edge).Wire();
    wire.edges.emplace_back(edge, face_name(feature, role + "0"));
    return wire;
  }
  const gp_Dir y = normal.Crossed(x);
  std::vector<gp_Pnt> points;
  for (int i = 0; i < corners; ++i) {
    const double a = angle + kTwoPi * i / corners;
    points.push_back(center.Translated(gp_Vec(x) * (radius * std::cos(a)) + gp_Vec(y) * (radius * std::sin(a))));
  }
  BRepBuilderAPI_MakeWire maker;
  for (int i = 0; i < corners; ++i) {
    const TopoDS_Edge edge =
        BRepBuilderAPI_MakeEdge(points[static_cast<std::size_t>(i)],
                                points[static_cast<std::size_t>((i + 1) % corners)])
            .Edge();
    maker.Add(edge);
    wire.edges.emplace_back(maker.Edge(), face_name(feature, role + std::to_string(i)));
  }
  wire.wire = maker.Wire();
  return wire;
}

ShapePtr pipe_attempt(const PipeSpec& spec, Attempt& attempt) {
  detail::require_positive("pipe section size", spec.size);
  detail::require_finite("pipe wall thickness", spec.thickness);
  // The radius of the circle round the section: half the circle's size,
  // the square's side over the root of two, two thirds of the triangle's
  // height (mitcad#25: the volumes of the variant models).
  double radius = spec.size / 2.0;
  // The circle inside the section, and what the wall takes off the
  // circle round it.
  double inside = radius;
  double shrink = spec.thickness;
  int corners = 0;
  double angle = 0.0;
  switch (spec.section) {
  case PipeSection::Circular:
    break;
  case PipeSection::Square:
    radius = spec.size / std::sqrt(2.0);
    inside = radius / std::sqrt(2.0);
    shrink = spec.thickness * std::sqrt(2.0);
    corners = 4;
    angle = kPi / 4.0;
    break;
  case PipeSection::Triangular:
    radius = 2.0 * spec.size / 3.0;
    inside = radius / 2.0;
    shrink = 2.0 * spec.thickness;
    corners = 3;
    break;
  }
  if (spec.thickness < 0.0 || spec.thickness >= inside) {
    throw std::invalid_argument("the pipe's wall must be thinner than " + std::to_string(inside));
  }
  return detail::run("pipe", [&] {
    const Spine path(detail::path_wire(spec.path));
    Range range;
    if (path.closed()) {
      range = swept_range(path, 0.0, spec.extent1, spec.extent2);
    } else {
      if (spec.extent2 != 0.0) {
        throw std::invalid_argument("only a pipe along a closed path runs backwards");
      }
      range = swept_range(path, 0.0, spec.extent1, 0.0);
    }
    attempt.profile = path.point(0.0);
    attempt.start = path.point(0.0);
    const TopoDS_Wire part = path.part(range.from, range.to);
    PipeMode mode = detail::perpendicular_mode(path, spec.path);
    // (mitcad#2863) A section with corners round a whole closed path in no
    // plane keeps its angle to the axis the path winds round (a fixed
    // binormal along the spine's copy, `binormal_support`), so that it
    // comes back to itself where the path closes; the corrected Frenet
    // frame can come back turned about the path there, its sides then not
    // meeting the start's. A circle about the path closes along any frame
    // (mitcad#2718, below).
    TopoDS_Wire spine = part;
    std::optional<gp_Dir> axis;
    if (range.around && spec.section != PipeSection::Circular && mode.kind == PipeMode::Kind::CorrectedFrenet) {
      axis = winding_axis(path);
      if (axis) {
        mode.kind = PipeMode::Kind::Support;
        mode.support = detail::binormal_support(part, *axis, spine);
      }
    }
    // (mitcad#3489) Along a smooth open part in no plane that runs straight
    // at a point, the frames carried along it without twisting, as a
    // sweep's.
    if (!range.around && mode.kind == PipeMode::Kind::CorrectedFrenet) {
      if (const std::optional<PipeMode> carried = detail::carried_mode(Spine(part))) {
        mode = *carried;
      } else if (spec.section == PipeSection::Circular) {
        // (mitcad#8094) A circle about the path: the same solid in any frame.
        mode.discrete = detail::normal_turns_over(Spine(part));
      }
    }
    // (mitcad#7890) Pieces for the turns of the path, as a sweep's.
    detail::allow_turns(mode, detail::frame_turns(Spine(spine)), detail::kTurnsFit);
    const gp_Pnt start = path.point(0.0);
    const gp_Dir tangent = path.tangent(0.0);
    const std::optional<gp_Dir> plane = path.plane_normal();
    // A square's sides follow the path's plane, or the level normal
    // axis x tangent round a closed path winding round the axis.
    const std::optional<gp_Dir> level = axis ? axis : plane;
    const gp_Dir x = level ? level->Crossed(tangent) : detail::any_normal(tangent);
    gp_Pnt center = start;
    if (spec.section == PipeSection::Triangular) {
      // A corner points along the path's plane normal (round a closed path
      // winding round an axis, along the axis made square to the path;
      // along x without either) and the path passes through the middle of
      // the height: the circle's centre lies a sixth of the height towards
      // the base.
      const gp_Dir apex = axis ? tangent.Crossed(x) : plane ? *plane : x;
      if (level) {
        angle = kPi / 2.0;
      }
      center = start.Translated(gp_Vec(apex) * (-spec.size / 6.0));
    }
    const NamedWire outer = section(spec.feature, "side", center, tangent, x, radius, corners, angle);
    const auto caps =
        cap_order(range, {face_name(spec.feature, "start")}, {face_name(spec.feature, "end")});
    const auto& first = caps.first;
    const auto& last = caps.second;
    detail::SweptProfile profile;
    profile.loops.push_back(outer);
    if (spec.thickness > 0.0) {
      profile.loops.push_back(section(spec.feature, "inner", center, tangent, x, radius - shrink, corners, angle));
    }
    profile.first = first;
    profile.last = last;
    // (Along the spine's copy whose curves lie on the support's faces round
    // a closed path winding round an axis, else along the part itself.)
    const auto whole = [&](const TopoDS_Wire& along, const PipeMode& frame) {
      ShapePtr result = detail::pipe_shell(outer, along, frame, first, last, kPipeTolerance, spec.corners);
      if (profile.loops.size() > 1) {
        const ShapePtr inner = detail::pipe_shell(profile.loops[1], along, frame, {}, {}, kPipeTolerance, spec.corners);
        result = detail::with_holes(result, {inner}, "the pipe");
      }
      return result;
    };
    // (mitcad#1697) Where the pipe passes through itself, in pieces.
    const Spine swept(part);
    detail::FoldedSweep folded;
    folded.spine = &swept;
    folded.at = std::clamp(-range.from, 0.0, swept.length());
    folded.around = range.around;
    folded.mode = mode;
    folded.tolerance = kPipeTolerance;
    folded.corners = spec.corners;
    folded.what = "the pipe";
    folded.profile = "its section";
    // (Where the first sweep is unsound, frames that close round the path.)
    std::function<ShapePtr()> close_circular_spline;
    if (range.around && spec.section == PipeSection::Circular && mode.kind == PipeMode::Kind::CorrectedFrenet) {
      close_circular_spline = closing_circles(spec.path, path, whole);
    }
    const detail::UnfoldedSweep result =
        detail::swept_resolving_folds(folded, {profile}, [&] { return whole(spine, mode); }, close_circular_spline);
    // (mitcad#5958) The sides along the path's lines and arcs on their
    // exact surfaces, as a sweep's.
    ShapePtr built = result.shape;
    if (ShapePtr exact = detail::exact_piece_sides(*built, swept, folded.at, profile.loops, mode, kPipeTolerance)) {
      built = exact;
    }
    ShapePtr done = detail::finished(*built, "the pipe");
    // (mitcad#7561) Not where the section, square to the path, stays clear of
    // the center of every bend.
    if (!spec.caller_measures &&
        !detail::bends_wider_than(swept, kClearBends * detail::reach_within(detail::loop_edges({outer}), start))) {
      refuse_inside_out(*done, "the pipe", swept.point(0.0));
    }
    if (result.resolved) {
      done->add_info(detail::kFoldsResolved);
    }
    return done;
  });
}

} // namespace

ShapePtr pipe(const PipeSpec& spec) {
  Attempt attempt;
  return explained("the pipe", attempt, [&] { return pipe_attempt(spec, attempt); });
}

namespace {

// The path of a widening helix of the construction `freecad`
// (HelixSweepSpec::growth with HelixSweepSpec::freecad): a spiral on
// a cone's surface of revolution, in one piece, its axis the reference
// axis and its start towards the profiles' centre `center` (seen across
// the profile plane's normal), a hundred times as far, so that following
// its Frenet frame moves the profiles nearly as a screw motion widening by
// the growth.
//
// With HelixSweepSpec::freecad_0_21 (mitcad#2818) it is the same
// spiral in one edge per turn, raised by 10000 times the profiles' centre's
// offset along the reference axis from its base less `lowered` (the
// auxiliary spine is that spiral with `lowered` 1, so 10000 lower: with
// the same fraction of its length taken, only the direction along the
// axis counts), where the one with `freecad` alone is
// raised by 10000 times the base's offset (a narrowing helix's: the centre's
// from the base) and in one piece.
TopoDS_Wire widening_path(const HelixSweepSpec& spec, const gp_Pnt& center, double lowered = 0.0) {
  const bool old = spec.freecad_0_21;
  const double period = old ? 1.0 : 1000.0;
  const gp_Dir travel = spec.axis.Direction();
  const gp_Dir axis = spec.flip ? travel.Reversed() : travel;
  const gp_Pnt base = spec.axis.Location();
  const gp_Dir normal = spec.frame.normal();
  gp_Vec start = gp_Vec(axis).Crossed(gp_Vec(normal));
  if (start.Magnitude() < Precision::Confusion()) {
    start = gp_Vec(normal).Crossed(gp_Vec(1.0, 2.0, 3.0));
    if (start.Magnitude() < Precision::Confusion()) {
      start = gp_Vec(normal).Crossed(gp_Vec(3.0, 2.0, 1.0));
    }
  }
  const gp_Dir start_dir(start);
  const gp_XYZ a = axis.XYZ();
  const gp_XYZ s = start_dir.XYZ();
  const double offset = 100.0 * (center.XYZ().Dot(s) - base.XYZ().Dot(s));
  double radius = std::abs(offset);
  const bool turned = offset < 0.0;
  const double height = spec.pitch * spec.revolutions;
  const double shift =
      old ? 10000.0 * (center.XYZ().Dot(a) - base.XYZ().Dot(a) - lowered)
          : 10000.0 * std::abs((spec.growth <= 0.0 ? 1.0 : 0.0) * center.XYZ().Dot(a) - base.XYZ().Dot(a));
  if (radius < Precision::Confusion()) {
    radius = 1000.0;
  }
  const double top = radius + spec.revolutions * spec.growth;
  // The spiral on the surface of revolution of the line from (radius, 0, 0)
  // to (top, 0, height): one segment of the parameter plane.
  NCollection_Array1<gp_Pnt> poles(1, 2);
  poles(1) = gp_Pnt(radius, 0.0, 0.0);
  poles(2) = gp_Pnt(top, 0.0, height);
  const occ::handle<Geom_BezierCurve> meridian = new Geom_BezierCurve(poles);
  const occ::handle<Geom_Surface> surface =
      new Geom_SurfaceOfRevolution(meridian, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()));
  const double periods = spec.revolutions / period;
  const double full = std::floor(periods);
  const double part = periods - full;
  gp_Vec2d direction((spec.left_handed ? -1.0 : 1.0) * period * 2.0 * kPi, 1.0 / periods);
  gp_Pnt2d begin(0.0, 0.0);
  BRepBuilderAPI_MakeWire wire;
  for (int i = 0; i < static_cast<int>(full); ++i) {
    const gp_Pnt2d end = begin.Translated(direction);
    const occ::handle<Geom2d_TrimmedCurve> segment = GC_MakeSegment2d(begin, end);
    wire.Add(BRepBuilderAPI_MakeEdge(segment, surface).Edge());
    begin = end;
  }
  if (part > Precision::Confusion()) {
    direction.Scale(part);
    const occ::handle<Geom2d_TrimmedCurve> segment = GC_MakeSegment2d(begin, begin.Translated(direction));
    wire.Add(BRepBuilderAPI_MakeEdge(segment, surface).Edge());
  }
  TopoDS_Wire path = wire.Wire();
  BRepLib::BuildCurves3d(path, Precision::Confusion() * 1.0e-6 * (radius + top), GeomAbs_C1, 14, 10000);
  // Into place: raised by the shift, turned over when reversed, turned
  // half round when the profiles are on the other side, then onto the axis.
  const gp_Pnt origin(0.0, 0.0, 0.0);
  gp_Trsf move;
  if (shift != 0.0) {
    move.SetTranslation(gp_Vec(0.0, 0.0, shift));
    path.Move(TopLoc_Location(move));
  }
  if (spec.flip) {
    move.SetRotation(gp_Ax1(origin, gp::DX()), kPi);
    path.Move(TopLoc_Location(move));
  }
  if (turned) {
    move.SetRotation(gp_Ax1(origin, gp::DZ()), kPi);
    path.Move(TopLoc_Location(move));
  }
  move.SetTransformation(gp_Ax3(origin, gp::DZ(), gp::DX()), gp_Ax3(base, axis, start_dir));
  path.Move(TopLoc_Location(move).Inverted());
  return path;
}

// A region's face (holes and all) swept along the path by its Frenet
// frame: sides named after the face's edges, caps `first` and `last`.
ShapePtr frenet_pipe(const detail::SweepFace& face, const TopoDS_Wire& path, const NameList& first,
                     const NameList& last) {
  BRepOffsetAPI_MakePipe pipe(path, face.face, GeomFill_IsFrenet, false);
  detail::build(pipe);
  if (!pipe.IsDone()) {
    throw std::runtime_error("the profile could not be swept along the helix");
  }
  // The last step of this construction: the solid fixed (which may reorient
  // its shell and rebuild it); the faces stay.
  TopoDS_Shape result = detail::oriented_solid(pipe.Shape(), "the helix");
  ShapeFix_Solid fixer;
  fixer.Init(TopoDS::Solid(result));
  if (fixer.Perform()) {
    result = fixer.Solid();
  }
  detail::FaceNamer namer(result);
  for (const auto& [edge, name] : face.edges) {
    namer.generated(pipe, edge, name);
  }
  detail::name_caps(namer, pipe.FirstShape(), first);
  detail::name_caps(namer, pipe.LastShape(), last);
  return namer.shape();
}

// A region's face swept along the path with the auxiliary spine `guide`
// taken at the same fraction of its length (HelixSweepSpec::freecad_0_21,
// mitcad#2818: the frame's normal towards the spiral lowered along the
// axis): each loop on its own at a tolerance of
// 1e-7 with transformed transitions, the holes then cut from the outer
// loop's solid. Sides named after the face's edges, caps `first` and `last`.
ShapePtr guided_pipe(const detail::SweepFace& face, const TopoDS_Wire& path, const TopoDS_Wire& guide,
                     const NameList& first, const NameList& last) {
  const std::vector<detail::NamedWire> loops = detail::face_loops(face.face, face.edges);
  if (loops.empty()) {
    throw std::runtime_error("the profile has no outline to sweep along the helix");
  }
  ShapePtr outer;
  std::vector<ShapePtr> holes;
  for (std::size_t i = 0; i < loops.size(); ++i) {
    BRepOffsetAPI_MakePipeShell pipe(path);
    pipe.SetTolerance(Precision::Confusion());
    pipe.SetTransitionMode(BRepBuilderAPI_Transformed);
    pipe.SetMode(guide, true, BRepFill_NoContact);
    pipe.Add(loops[i].wire, false, false);
    detail::build(pipe);
    if (!pipe.IsDone()) {
      throw std::runtime_error("the profile could not be swept along the helix");
    }
    if (!pipe.MakeSolid()) {
      throw std::runtime_error("the profile swept along the helix does not close into a solid");
    }
    detail::FaceNamer namer(detail::oriented_solid(pipe.Shape(), "the helix"));
    for (const auto& [edge, name] : loops[i].edges) {
      namer.generated(pipe, edge, name);
    }
    if (i == 0) {
      detail::name_caps(namer, pipe.FirstShape(), first);
      detail::name_caps(namer, pipe.LastShape(), last);
      outer = namer.shape();
    } else {
      holes.push_back(namer.shape());
    }
  }
  return holes.empty() ? outer : detail::with_holes(outer, holes, "the helix");
}

// The motion of Mitcad's widening helix (HelixSweepSpec::growth, mitcad#83):
// at the fraction u of the way a point X goes to
// base + R(u angle) (X - base + u growth out) + u rise axis, R the turn
// about the axis: a screw motion whose profiles also move out along `out`,
// the direction from the axis towards them at the start.
//
// With ends (HelixSweepSpec, mitcad#235) the rise is not in proportion to
// the turn: `ends` gives the rise at each angle (detail::RiseLaw), and the
// growth follows the rise.
struct GrowingScrew {
  gp_Pnt base;
  gp_Dir axis;
  gp_Dir out;
  double angle = 0.0;  // the whole turn, signed about `axis`
  double rise = 0.0;   // along the axis
  double growth = 0.0; // along `out`
  // Ends: the rise by the angle; the growth is then `growth` per `rise`.
  std::optional<RiseLaw> ends;
  // The part of the motion a sweep covers (fractions of the whole): turns
  // that pass through each other are swept in pieces.
  double from = 0.0;
  double to = 1.0;
};

// The cross product with `a` as a matrix (K x = a x x).
gp_Mat cross_matrix(const gp_Dir& a) {
  return gp_Mat(0.0, -a.Z(), a.Y(), a.Z(), 0.0, -a.X(), -a.Y(), a.X(), 0.0);
}

// The motion as a location law of a sweep along any curve: the curve's
// parameter is spread evenly over the motion (only its domain counts).
class GrowingScrewLaw : public GeomFill_LocationLaw {
public:
  explicit GrowingScrewLaw(const GrowingScrew& screw) : m_screw(screw) {
    m_k = cross_matrix(screw.axis);
    m_k2 = m_k * m_k;
    m_trans.SetIdentity();
  }

  bool SetCurve(const occ::handle<Adaptor3d_Curve>& curve) override {
    m_curve = curve;
    m_first = curve->FirstParameter();
    m_last = curve->LastParameter();
    m_from = m_first;
    m_to = m_last;
    return m_last > m_first;
  }
  const occ::handle<Adaptor3d_Curve>& GetCurve() const override { return m_curve; }
  void SetTrsf(const gp_Mat& transformation) override { m_trans = transformation; }
  occ::handle<GeomFill_LocationLaw> Copy() const override {
    occ::handle<GrowingScrewLaw> copy = new GrowingScrewLaw(m_screw);
    if (!m_curve.IsNull()) {
      copy->SetCurve(m_curve);
    }
    copy->SetTrsf(m_trans);
    return copy;
  }

  bool D0(const double t, gp_Mat& m, gp_Vec& v) override {
    gp_Mat dm, d2m;
    gp_Vec dv, d2v;
    evaluate(t, 0, m, v, dm, dv, d2m, d2v);
    return true;
  }
  bool D0(const double t, gp_Mat& m, gp_Vec& v, NCollection_Array1<gp_Pnt2d>&) override { return D0(t, m, v); }
  bool D1(const double t, gp_Mat& m, gp_Vec& v, gp_Mat& dm, gp_Vec& dv, NCollection_Array1<gp_Pnt2d>&,
          NCollection_Array1<gp_Vec2d>&) override {
    gp_Mat d2m;
    gp_Vec d2v;
    evaluate(t, 1, m, v, dm, dv, d2m, d2v);
    return true;
  }
  bool D2(const double t, gp_Mat& m, gp_Vec& v, gp_Mat& dm, gp_Vec& dv, gp_Mat& d2m, gp_Vec& d2v,
          NCollection_Array1<gp_Pnt2d>&, NCollection_Array1<gp_Vec2d>&, NCollection_Array1<gp_Vec2d>&) override {
    evaluate(t, 2, m, v, dm, dv, d2m, d2v);
    return true;
  }

  // With ends the motion is C1 where its pieces meet (the rise's second
  // derivative jumps there).
  int NbIntervals(const GeomAbs_Shape shape) const override {
    return static_cast<int>(inner_breaks(shape).size()) + 1;
  }
  void Intervals(NCollection_Array1<double>& t, const GeomAbs_Shape shape) const override {
    t(t.Lower()) = m_first;
    int i = t.Lower() + 1;
    for (const double at : inner_breaks(shape)) {
      t(i++) = at;
    }
    t(i) = m_last;
  }
  void SetInterval(const double first, const double last) override {
    m_from = first;
    m_to = last;
  }
  void GetInterval(double& first, double& last) const override {
    first = m_from;
    last = m_to;
  }
  void GetDomain(double& first, double& last) const override {
    first = m_first;
    last = m_last;
  }
  double GetMaximalNorm() override { return 1.0; }
  void GetAverageLaw(gp_Mat& m, gp_Vec& v) override {
    m = gp_Mat(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    v = gp_Vec(0.0, 0.0, 0.0);
    for (int i = 0; i <= 10; ++i) {
      gp_Mat mi;
      gp_Vec vi;
      D0(m_from + (m_to - m_from) * i / 10.0, mi, vi);
      m += mi;
      v += vi;
    }
    m.Divide(11.0);
    v /= 11.0;
  }

private:
  // The curve's parameters inside its domain where the motion is only C1
  // (the pieces of the rise law meet), for a continuity `shape` above that.
  std::vector<double> inner_breaks(const GeomAbs_Shape shape) const {
    std::vector<double> out;
    if (!m_screw.ends || shape < GeomAbs_C2) {
      return out;
    }
    const double total = m_screw.ends->total();
    const double share = m_screw.to - m_screw.from;
    for (const double at : m_screw.ends->breaks()) {
      const double f = at / total;
      if (f > m_screw.from && f < m_screw.to) {
        out.push_back(m_first + (f - m_screw.from) / share * (m_last - m_first));
      }
    }
    return out;
  }

  // M, V and their derivatives by the curve's parameter up to `order`.
  void evaluate(double t, int order, gp_Mat& m, gp_Vec& v, gp_Mat& dm, gp_Vec& dv, gp_Mat& d2m,
                gp_Vec& d2v) const {
    // The curve's domain covers the fractions `from` to `to` of the motion:
    // `span` is what the whole would take.
    const double span = (m_last - m_first) / (m_screw.to - m_screw.from);
    const double u = m_screw.from + (t - m_first) / span;
    const double phi = u * m_screw.angle;
    const double c = std::cos(phi);
    const double s = std::sin(phi);
    gp_Mat identity;
    identity.SetIdentity();
    // R = I + sin K + (1 - cos) K^2, R' = cos K + sin K^2, R'' = -sin K + cos K^2.
    const gp_Mat r = identity + m_k.Multiplied(s) + m_k2.Multiplied(1.0 - c);
    // The rise z and the growth g along `out` and their derivatives by t:
    // in proportion to the turn, or with ends by the rise law (the growth
    // following the rise).
    double z = u * m_screw.rise;
    double dz = m_screw.rise / span;
    double d2z = 0.0;
    double g = u * m_screw.growth;
    double dg = m_screw.growth / span;
    double d2g = 0.0;
    if (m_screw.ends) {
      const double total = m_screw.ends->total();
      const double per_t = total / span;
      m_screw.ends->at(u * total, z, dz, d2z);
      dz *= per_t;
      d2z *= per_t * per_t;
      const double ratio = m_screw.rise != 0.0 ? m_screw.growth / m_screw.rise : 0.0;
      g = ratio * z;
      dg = ratio * dz;
      d2g = ratio * d2z;
    }
    // V = base + R w + z axis, w = g out - base.
    const gp_XYZ out = m_screw.out.XYZ();
    const gp_XYZ w = out * g - m_screw.base.XYZ();
    const gp_XYZ up = m_screw.axis.XYZ();
    m = r * m_trans;
    v = gp_Vec(m_screw.base.XYZ() + w.Multiplied(r) + up * z);
    if (order < 1) {
      return;
    }
    const double dphi = m_screw.angle / span; // dphi / dt
    const gp_Mat r1 = m_k.Multiplied(c) + m_k2.Multiplied(s);
    dm = r1.Multiplied(dphi) * m_trans;
    dv = gp_Vec(w.Multiplied(r1) * dphi + (out * dg).Multiplied(r) + up * dz);
    if (order < 2) {
      return;
    }
    const gp_Mat r2 = m_k.Multiplied(-s) + m_k2.Multiplied(c);
    d2m = r2.Multiplied(dphi * dphi) * m_trans;
    d2v = gp_Vec(w.Multiplied(r2) * (dphi * dphi) + (out * dg).Multiplied(r1) * (2.0 * dphi) +
                 (out * d2g).Multiplied(r) + up * d2z);
  }

  GrowingScrew m_screw;
  gp_Mat m_k;
  gp_Mat m_k2;
  gp_Mat m_trans;
  occ::handle<Adaptor3d_Curve> m_curve;
  double m_first = 0.0;
  double m_last = 1.0;
  double m_from = 0.0;
  double m_to = 1.0;
};

// Whether the first edge of the face runs the same way in it as in the
// face of `shell` that also has it.
bool same_way(const TopoDS_Face& face, const TopoDS_Shape& shell) {
  TopExp_Explorer e(face, TopAbs_EDGE);
  if (!e.More()) {
    return false;
  }
  const TopoDS_Shape edge = e.Current();
  for (TopExp_Explorer f(shell, TopAbs_FACE); f.More(); f.Next()) {
    for (TopExp_Explorer other(f.Current(), TopAbs_EDGE); other.More(); other.Next()) {
      if (other.Current().IsSame(edge)) {
        return other.Current().Orientation() == edge.Orientation();
      }
    }
  }
  return false;
}

// A loop of a profile moved by the motion into a solid: the sides named
// after its edges, the caps `first` at the profile and `last` at the end.
ShapePtr screwed_loop(const NamedWire& loop, const GrowingScrew& screw, double revolutions, const NameList& first,
                      const NameList& last) {
  // The law's curve: the axis, as long as the rise.
  const TopoDS_Edge line =
      BRepBuilderAPI_MakeEdge(screw.base, screw.base.Translated(gp_Vec(screw.axis) * (screw.rise != 0.0 ? screw.rise : 1.0))).Edge();
  const TopoDS_Wire path = BRepBuilderAPI_MakeWire(line).Wire();
  const occ::handle<BRepFill_ShapeLaw> section = new BRepFill_ShapeLaw(loop.wire, true);
  const occ::handle<BRepFill_LocationLaw> location = new BRepFill_Edge3DLaw(path, new GrowingScrewLaw(screw));
  BRepFill_Sweep sweep(section, location, true);
  sweep.SetTolerance(1.0e-6, 1.0e-6, 1.0e-5, 1.0e-2);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> reversed;
  NCollection_DataMap<TopoDS_Shape, occ::handle<NCollection_HArray2<TopoDS_Shape>>, TopTools_ShapeMapHasher> tapes;
  NCollection_DataMap<TopoDS_Shape, occ::handle<NCollection_HArray2<TopoDS_Shape>>, TopTools_ShapeMapHasher> rails;
  const int segments = std::max(30, static_cast<int>(std::ceil(revolutions * 16.0)));
  sweep.Build(reversed, tapes, rails, BRepFill_Modified, GeomAbs_C2, GeomFill_Location, 11, segments);
  throw_if_cancelled();
  if (!sweep.IsDone()) {
    throw std::runtime_error("the profile could not be swept along the helix");
  }
  // The caps: the section's edges at the start and at the end, filled.
  const occ::handle<NCollection_HArray2<TopoDS_Shape>> sections = sweep.Sections();
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  for (TopExp_Explorer f(sweep.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    builder.Add(shell, f.Current());
  }
  std::vector<TopoDS_Face> caps;
  for (const int column : {sections->LowerCol(), sections->UpperCol()}) {
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    for (int i = 1; i <= section->NbLaw(); ++i) {
      const TopoDS_Shape& edge = sections->Value(i, column);
      if (!edge.IsNull() && edge.ShapeType() == TopAbs_EDGE) {
        builder.Add(wire, edge);
      }
    }
    wire.Closed(true);
    BRepLib_MakeFace cap(wire, true);
    if (!cap.IsDone()) {
      throw std::runtime_error("the helix's ends could not be closed");
    }
    // Oriented as the sides: each shared edge runs opposite ways in the two.
    TopoDS_Face face = cap.Face();
    if (same_way(face, sweep.Shape())) {
      face.Reverse();
    }
    caps.push_back(face);
    builder.Add(shell, face);
  }
  TopoDS_Shape closed = detail::oriented_solid(shell, "the helix");
  // A profile wound the other way gives a solid turned inside out.
  GProp_GProps volume;
  BRepGProp::VolumeProperties(closed, volume);
  if (volume.Mass() < 0.0) {
    closed.Reverse();
  }
  detail::FaceNamer namer(closed);
  const occ::handle<NCollection_HArray2<TopoDS_Shape>> faces = sweep.SubShape();
  for (int i = 1; i <= section->NbLaw(); ++i) {
    const TopoDS_Edge& edge = section->Edge(i);
    for (const auto& [named, name] : loop.edges) {
      if (named.IsSame(edge)) {
        for (int j = faces->LowerCol(); j <= faces->UpperCol(); ++j) {
          const TopoDS_Shape& face = faces->Value(i, j);
          if (!face.IsNull() && face.ShapeType() == TopAbs_FACE) {
            namer.add(face, name);
          }
        }
      }
    }
  }
  for (const std::string& name : first) {
    namer.add(caps.front(), name);
  }
  for (const std::string& name : last) {
    namer.add(caps.back(), name);
  }
  return namer.shape();
}

// Mitcad's widening helix (mitcad#83): each region moved by the growing
// screw motion; a profile that the narrowing would take across the axis
// fails.
// Whether the helix has ends (HelixSweepSpec, mitcad#235).
bool has_ends(const HelixSweepSpec& spec) {
  return spec.start_flat > 0.0 || spec.start_transition > 0.0 || spec.end_transition > 0.0 || spec.end_flat > 0.0;
}

// The pieces of a helix seamed a third of a turn apart (kShiftedPiece), the
// first seam `shift` turns from the start (HelixSweepSpec::piece_shift,
// mitcad#235): the turns from the start where each piece begins, and the
// whole `turns` at the end. A last piece shorter than kShortestPiece is
// joined to the one before it.
constexpr double kShiftedPiece = 1.0 / 3.0;
constexpr double kShortestPiece = 0.05;

std::vector<double> shifted_cuts(double turns, double shift) {
  std::vector<double> cuts{0.0};
  for (double at = shift; at < turns - kShortestPiece; at += kShiftedPiece) {
    cuts.push_back(at);
  }
  cuts.push_back(turns);
  return cuts;
}

// The growing screw motion of Mitcad's helix (its turn, rise and growth;
// with ends by the rise law), without its way `out`, and the whole turns it
// makes (`turns`: with ends more than the revolutions). Shared by the
// solid helix and the surface helix of curves (mitcad#1797).
GrowingScrew helix_screw(const HelixSweepSpec& spec, double& turns) {
  GrowingScrew screw;
  screw.base = spec.axis.Location();
  screw.axis = spec.axis.Direction();
  screw.angle = (spec.left_handed ? -1.0 : 1.0) * kTwoPi * spec.revolutions;
  screw.rise = spec.pitch * spec.revolutions;
  screw.growth = spec.growth * spec.revolutions;
  turns = spec.revolutions;
  if (has_ends(spec)) {
    RiseLaw law;
    law.per_radian = spec.pitch / kTwoPi;
    law.start_flat = spec.start_flat;
    law.start_transition = spec.start_transition;
    law.middle = kTwoPi * spec.revolutions;
    law.end_transition = spec.end_transition;
    law.end_flat = spec.end_flat;
    double z = 0.0;
    double dz = 0.0;
    double d2z = 0.0;
    law.at(law.total(), z, dz, d2z);
    screw.angle = (spec.left_handed ? -1.0 : 1.0) * law.total();
    screw.rise = z;
    screw.growth = spec.growth * z / spec.pitch;
    screw.ends = law;
    turns = law.total() / kTwoPi;
  }
  return screw;
}

// The least rise of a rise law over one turn (mitcad#235): how close along
// the axis a turn comes to the one before it, sampled; infinite for a law
// of a turn or less. A profile at least as tall passes through the turn
// beside it. Shared by the helix and the coil (mitcad#3361).
double least_turn_rise(const RiseLaw& law) {
  double least = std::numeric_limits<double>::infinity();
  const int steps = 720;
  for (int i = 0; i <= steps && law.total() > kTwoPi; ++i) {
    const double phi = (law.total() - kTwoPi) * i / steps;
    double a = 0, b = 0, da = 0, db = 0, d2a = 0, d2b = 0;
    law.at(phi, a, da, d2a);
    law.at(phi + kTwoPi, b, db, d2b);
    least = std::min(least, b - a);
  }
  return least;
}

// (Below, beside the coil's: a loop with flat ends built with its sides
// along the axis on their cylinders, and such sides of a swept solid put on
// them, mitcad#7961.)
ShapePtr brep_with_ends(const NamedWire& loop, const GrowingScrew& screw, const NameList& first,
                        const NameList& last);
ShapePtr with_axial_sides(const ShapePtr& shape, const std::vector<NamedWire>& loops, const GrowingScrew& screw);

ShapePtr growing_helix(const HelixSweepSpec& spec, const std::vector<detail::SweepFace>& faces) {
  double turns = spec.revolutions;
  GrowingScrew screw = helix_screw(spec, turns);
  // Out: from the axis towards the profiles' centre, else across the
  // profile plane's normal (profiles centred on the axis).
  const gp_Vec offset(screw.base, center_of(box_of(faces)));
  const gp_Vec radial = offset - gp_Vec(screw.axis) * offset.Dot(gp_Vec(screw.axis));
  const gp_Vec across = gp_Vec(screw.axis).Crossed(gp_Vec(spec.frame.normal()));
  if (radial.Magnitude() > Precision::Confusion()) {
    screw.out = gp_Dir(radial);
  } else if (across.Magnitude() > Precision::Confusion()) {
    screw.out = gp_Dir(across);
  } else {
    screw.out = detail::any_normal(screw.axis);
  }
  if (screw.growth < 0.0) {
    // The profiles' nearest point to the axis along `out` at the end.
    gp_Trsf local;
    local.SetTransformation(gp_Ax3(screw.base, screw.axis, screw.out));
    Bnd_Box box;
    for (const detail::SweepFace& face : faces) {
      BRepBndLib::AddOptimal(BRepBuilderAPI_Transform(face.face, local, true).Shape(), box, false, false);
    }
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (x0 + screw.growth <= Precision::Confusion()) {
      throw std::invalid_argument("the helix narrows into its axis; make it narrow less or turn less");
    }
  }
  // Turns that pass through each other (a profile taller along the axis
  // than the rise over a turn, as on a flat end, mitcad#235) make a tool
  // that passes through itself, which the booleans cannot use: it is swept
  // in pieces of at most a third of a turn, and they are fused.
  int pieces = 1;
  if (screw.ends) {
    gp_Trsf local;
    local.SetTransformation(gp_Ax3(screw.base, screw.axis, screw.out));
    Bnd_Box box;
    for (const detail::SweepFace& face : faces) {
      BRepBndLib::AddOptimal(BRepBuilderAPI_Transform(face.face, local, true).Shape(), box, false, false);
    }
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    const double tall = z1 - z0;
    if (tall >= least_turn_rise(*screw.ends) - Precision::Confusion()) {
      pieces = std::max(1, static_cast<int>(std::ceil(turns * 3.0 - 1.0e-9)));
    }
  }
  // Shifted seams (HelixSweepSpec::piece_shift): the pieces' turns.
  const bool shifted = spec.piece_shift > 0.0;
  const std::vector<double> cuts = shifted ? shifted_cuts(turns, spec.piece_shift) : std::vector<double>{};
  if (shifted) {
    pieces = static_cast<int>(cuts.size()) - 1;
  }
  std::vector<ShapePtr> parts;
  std::vector<NamedWire> all_loops;
  for (const detail::SweepFace& face : faces) {
    const std::vector<NamedWire> loops = detail::face_loops(face.face, face.edges);
    for (int p = 0; p < pieces; ++p) {
      GrowingScrew piece = screw;
      double piece_turns = turns / pieces;
      if (shifted) {
        const std::size_t at = static_cast<std::size_t>(p);
        piece.from = cuts[at] / turns;
        piece.to = p == pieces - 1 ? 1.0 : cuts[at + 1] / turns;
        piece_turns = cuts[at + 1] - cuts[at];
      } else {
        piece.from = static_cast<double>(p) / pieces;
        piece.to = static_cast<double>(p + 1) / pieces;
      }
      const auto moved = [&](const NamedWire& loop, const NameList& first, const NameList& last) {
        ShapePtr exact = pieces == 1 ? brep_with_ends(loop, screw, first, last) : nullptr;
        return exact ? exact : screwed_loop(loop, piece, piece_turns, first, last);
      };
      const ShapePtr outer =
          moved(loops.front(), p == 0 ? detail::cap_names(spec.feature, "start", face) : NameList{},
                p == pieces - 1 ? detail::cap_names(spec.feature, "end", face) : NameList{});
      std::vector<ShapePtr> holes;
      for (std::size_t l = 1; l < loops.size(); ++l) {
        holes.push_back(moved(loops[l], {}, {}));
      }
      parts.push_back(detail::with_holes(outer, holes, "the helix"));
    }
    all_loops.insert(all_loops.end(), loops.begin(), loops.end());
  }
  const ShapePtr helix = detail::finished(*detail::fused(parts, "the helix"), "the helix");
  return pieces > 1 ? with_axial_sides(helix, all_loops, screw) : helix;
}

// Helices whose profile has a straight side on a cylinder of a body about
// the axis (mitcad#60). The side sweeps a band on that cylinder, coincident
// with the body's face but only approximately the same surface, and OCCT's
// booleans gave invalid results or lost faces. Two things make them work:
//
// - The helix is swept along a spine of edges of at most a third of a turn
//   each, so that every face of the tool winds less than half way round the
//   axis: the intersections with the body's coaxial faces are then single
//   arcs, which the booleans find reliably (one face winding several turns
//   is what they failed on, with or without the coincident band). The
//   shape is the same.
// - A side on a cylinder as long as the pitch makes the turns touch along
//   an edge on the cylinder, which no boolean resolves. Such a side is
//   moved off the cylinder, away from the profile, by kOffCylinder and
//   drawn in by as much at each end; its ends are joined by straight lines
//   to the neighbouring sides where those are kCornerDepth deep into the
//   profile. The sliver added lies where the boolean changes nothing (in
//   the void beyond the face a cut's profile lies on, in the material
//   behind the face a join's profile lies on), and the turns keep a strip of
//   the cylinder about twice kOffCylinder wide between them.
constexpr double kOffCylinder = 1.0e-4;
constexpr double kCornerDepth = 1.0e-3;
constexpr double kSpineTurns = 1.0 / 3.0;
// How close to a cylinder a side counts as on it (mm): thread profiles are
// often drawn a fraction of a micrometre off the cylinder they are cut
// into, which the booleans fail on as they do on sides exactly on it.
constexpr double kOnCylinder = 1.0e-3;
// How far the helix's swept sides may lie from the analytic surfaces they
// are taken as (the pipe's approximation tolerance, 1e-6 mm).
constexpr double kSweepExact = 1.0e-6;

// A cylinder of a body about the axis: its radius and its extent along
// the axis (from the axis' location).
struct AxialCylinder {
  double radius = 0.0;
  double from = 0.0;
  double to = 0.0;
};

// The cylindrical faces of the bodies about the axis.
std::vector<AxialCylinder> axial_cylinders(const std::vector<ShapePtr>& bodies, const gp_Ax1& axis) {
  std::vector<AxialCylinder> cylinders;
  const gp_Lin line(axis);
  for (const ShapePtr& body : bodies) {
    if (!body) {
      continue;
    }
    for (TopExp_Explorer f(body->occt(), TopAbs_FACE); f.More(); f.Next()) {
      const TopoDS_Face& face = TopoDS::Face(f.Current());
      const BRepAdaptor_Surface surface(face, false);
      if (surface.GetType() != GeomAbs_Cylinder) {
        continue;
      }
      const gp_Cylinder cylinder = surface.Cylinder();
      const gp_Ax1 own = cylinder.Axis();
      if (!own.Direction().IsParallel(axis.Direction(), 1.0e-6) || line.Distance(own.Location()) > 1.0e-4) {
        continue;
      }
      double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
      BRepTools::UVBounds(face, u0, u1, v0, v1);
      const double base = gp_Vec(axis.Location(), own.Location()).Dot(gp_Vec(axis.Direction()));
      const double way = own.Direction().Dot(axis.Direction());
      cylinders.push_back({cylinder.Radius(), base + std::min(v0, v1) * way, base + std::max(v0, v1) * way});
      if (cylinders.back().from > cylinders.back().to) {
        std::swap(cylinders.back().from, cylinders.back().to);
      }
    }
  }
  return cylinders;
}

// An edge of a loop in the loop's order, with its ends in that order.
struct LoopEdge {
  TopoDS_Edge edge;
  std::string name;
  gp_Pnt first;
  gp_Pnt last;
  bool on_cylinder = false;
  bool touching = false; // on a cylinder and as long as the pitch
  // The bodies' cylinders it lies on (touching sides).
  std::vector<AxialCylinder> cylinders;
};

// A side moved off a cylinder (kOffCylinder): the cylinder's radius, the
// way it was moved (towards the axis or away from it), the extents along
// the axis of the bodies' faces on that cylinder, the side's name, the
// direction from the axis to it and where it starts along the axis.
struct MovedSide {
  double radius = 0.0;
  bool inwards = false;
  std::vector<AxialCylinder> extents;
  std::string name;
  gp_Dir out;
  double low = 0.0;
  // The side in the profile's loop, and the way across it away from the
  // profile.
  TopoDS_Edge edge;
  gp_Dir away;
};

// The edge cut back from its end `at_last` (in the loop's order) to where
// it is kCornerDepth deep beyond the plane through `corner` across `into`
// (the profile's side of a side on a cylinder), and that point; at most
// half of it is cut, and nothing comes back when it does not get at least
// twice kOffCylinder deep in that half.
std::optional<std::pair<TopoDS_Edge, gp_Pnt>> cut_back(const LoopEdge& e, bool at_last, const gp_Pnt& corner,
                                                       const gp_Dir& into) {
  const BRepAdaptor_Curve curve(e.edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  const double length = GCPnts_AbscissaPoint::Length(curve);
  // The loop runs the edge's way unless the edge is reversed.
  const bool from_last = at_last != (e.edge.Orientation() == TopAbs_REVERSED);
  const auto depth = [&](double u) { return gp_Vec(corner, curve.Value(u)).Dot(gp_Vec(into)); };
  std::optional<double> found;
  constexpr int kSteps = 40;
  for (int k = 1; k <= kSteps && !found; ++k) {
    const double s = 0.5 * length * k / kSteps;
    GCPnts_AbscissaPoint at(curve, from_last ? -s : s, from_last ? last : first);
    if (!at.IsDone()) {
      return std::nullopt;
    }
    const double d = depth(at.Parameter());
    if (d >= kCornerDepth || (k == kSteps && d >= 2.0 * kOffCylinder)) {
      found = at.Parameter();
    }
  }
  if (!found) {
    return std::nullopt;
  }
  const double u = *found;
  double curve_first = 0, curve_last = 0;
  const occ::handle<Geom_Curve> geometry = BRep_Tool::Curve(e.edge, curve_first, curve_last);
  if (geometry.IsNull()) {
    return std::nullopt;
  }
  BRepBuilderAPI_MakeEdge made(geometry, from_last ? first : u, from_last ? u : last);
  if (!made.IsDone()) {
    return std::nullopt;
  }
  TopoDS_Edge edge = made.Edge();
  edge.Orientation(e.edge.Orientation());
  return std::make_pair(edge, curve.Value(u));
}

// The loop of `face` with its sides on the cylinders that are as long as
// the pitch moved off them (see kOffCylinder); the loop itself when there
// are none. `on_cylinder` is set when any side lies on a cylinder. `rise`
// is the helix's travel along the axis. The sides moved are added to
// `moved_sides`; `touching` is set when any side is as long as the pitch.
NamedWire off_cylinders(const NamedWire& loop, const TopoDS_Face& face, const gp_Ax1& axis, double pitch,
                        double rise, const std::vector<AxialCylinder>& cylinders, bool& on_cylinder,
                        std::vector<MovedSide>& moved_sides, bool& touching) {
  const gp_Lin line(axis);
  const gp_Vec along(axis.Direction());
  std::vector<LoopEdge> edges;
  bool any = false;
  for (BRepTools_WireExplorer w(loop.wire); w.More(); w.Next()) {
    LoopEdge e;
    e.edge = w.Current();
    for (const auto& [named, name] : loop.edges) {
      if (named.IsSame(e.edge)) {
        e.name = name;
      }
    }
    e.first = BRep_Tool::Pnt(TopExp::FirstVertex(e.edge, true));
    e.last = BRep_Tool::Pnt(TopExp::LastVertex(e.edge, true));
    const BRepAdaptor_Curve curve(e.edge);
    const gp_Vec side(e.first, e.last);
    const double length = side.Magnitude();
    if (curve.GetType() == GeomAbs_Line && length > 10.0 * kOffCylinder &&
        std::abs(std::abs(side.Dot(along)) - length) <= 1.0e-9 * length) {
      const double radius = line.Distance(e.first);
      const double t0 = gp_Vec(axis.Location(), e.first).Dot(along);
      const double t1 = gp_Vec(axis.Location(), e.last).Dot(along);
      const double low = std::min(t0, t1);
      const double high = std::max(t0, t1) + rise;
      for (const AxialCylinder& c : cylinders) {
        if (std::abs(c.radius - radius) <= kOnCylinder && c.from < high - 1.0e-6 && c.to > low + 1.0e-6) {
          e.on_cylinder = true;
          e.touching = length >= pitch - 1.0e-6;
          e.cylinders.push_back(c);
        }
      }
    } else if (curve.GetType() == GeomAbs_Circle) {
      // An arc in a plane through the axis that touches a cylinder: its
      // point nearest to or farthest from the axis on it.
      const gp_Circ circle = curve.Circle();
      const gp_Pnt center = circle.Location();
      const gp_Vec off_axis = gp_Vec(axis.Location(), center) - along * gp_Vec(axis.Location(), center).Dot(along);
      const bool in_plane = std::abs(gp_Vec(circle.Axis().Direction()).Dot(along)) < 1.0e-9 &&
                            std::abs(gp_Vec(circle.Axis().Direction()).Dot(gp_Vec(axis.Location(), center))) < 1.0e-7;
      if (in_plane && off_axis.Magnitude() > Precision::Confusion()) {
        const gp_Vec out = off_axis.Normalized();
        const double t = gp_Vec(axis.Location(), center).Dot(along);
        for (const double sign : {-1.0, 1.0}) {
          const gp_Pnt touch = center.Translated(out * (sign * circle.Radius()));
          double u = ElCLib::Parameter(circle, touch);
          const double first = curve.FirstParameter();
          while (u < first) {
            u += kTwoPi;
          }
          const double radius = off_axis.Magnitude() + sign * circle.Radius();
          for (const AxialCylinder& c : cylinders) {
            if (u <= curve.LastParameter() + 1.0e-9 && std::abs(c.radius - radius) <= kOnCylinder &&
                c.from < t + rise && c.to > t) {
              e.on_cylinder = true;
            }
          }
        }
      }
    }
    on_cylinder = on_cylinder || e.on_cylinder;
    any = any || e.touching;
    touching = touching || e.touching;
    edges.push_back(e);
  }
  if (!any || edges.size() < 3) {
    return loop;
  }
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Plane) {
    return loop;
  }
  const gp_Dir plane_normal = surface.Plane().Axis().Direction();
  const std::size_t n = edges.size();
  // Each side's direction away from the profile (across it in the
  // profile's plane, to the side the face is not on), and its neighbours
  // cut back: the edges and their new ends.
  std::vector<gp_Dir> away(n);
  std::vector<TopoDS_Edge> trimmed(n);
  std::vector<std::optional<gp_Pnt>> new_first(n), new_last(n);
  std::vector<MovedSide> sides;
  for (std::size_t i = 0; i < n; ++i) {
    const LoopEdge& e = edges[i];
    if (!e.touching) {
      continue;
    }
    const std::size_t before = (i + n - 1) % n;
    const std::size_t after = (i + 1) % n;
    if (edges[before].touching || edges[after].touching) {
      return loop;
    }
    const gp_Vec side(e.first, e.last);
    const gp_Vec across = gp_Vec(plane_normal).Crossed(side);
    if (across.Magnitude() < 1.0e-9 * side.Magnitude()) {
      return loop;
    }
    away[i] = gp_Dir(across);
    const gp_Pnt probe = e.first.Translated(side / 2.0 + gp_Vec(away[i]) * kOffCylinder);
    if (BRepClass_FaceClassifier(face, probe, Precision::Confusion()).State() == TopAbs_IN) {
      away[i].Reverse();
    }
    const auto a = cut_back(edges[before], true, e.first, away[i].Reversed());
    const auto b = cut_back(edges[after], false, e.last, away[i].Reversed());
    // (A side between two such sides is left as it is.)
    if (!a || !b || !trimmed[before].IsNull() || !trimmed[after].IsNull()) {
      return loop;
    }
    trimmed[before] = a->first;
    new_last[before] = a->second;
    trimmed[after] = b->first;
    new_first[after] = b->second;
    const gp_Vec from_axis = gp_Vec(axis.Location(), e.first) - along * gp_Vec(axis.Location(), e.first).Dot(along);
    if (from_axis.Magnitude() <= Precision::Confusion()) {
      return loop;
    }
    const double low =
        std::min(gp_Vec(axis.Location(), e.first).Dot(along), gp_Vec(axis.Location(), e.last).Dot(along));
    sides.push_back({line.Distance(e.first), gp_Vec(away[i]).Dot(from_axis) < 0.0, e.cylinders, e.name,
                     gp_Dir(from_axis), low, e.edge, away[i]});
  }
  BRepBuilderAPI_MakeWire wire;
  NamedWire moved;
  const auto add = [&](const TopoDS_Edge& edge, const std::string& name) {
    wire.Add(edge);
    if (!wire.IsDone()) {
      return false;
    }
    if (!name.empty()) {
      moved.edges.emplace_back(wire.Edge(), name);
    }
    return true;
  };
  const auto segment = [](const gp_Pnt& a, const gp_Pnt& b) { return BRepBuilderAPI_MakeEdge(a, b).Edge(); };
  for (std::size_t i = 0; i < n; ++i) {
    const LoopEdge& e = edges[i];
    if (!e.touching) {
      if (!add(trimmed[i].IsNull() ? e.edge : trimmed[i], e.name)) {
        return loop;
      }
      continue;
    }
    const gp_Vec u = gp_Vec(e.first, e.last).Normalized();
    const gp_Vec out = gp_Vec(away[i]) * kOffCylinder;
    const gp_Pnt a = e.first.Translated(out + u * kOffCylinder);
    const gp_Pnt b = e.last.Translated(out - u * kOffCylinder);
    const gp_Pnt from = *new_last[(i + n - 1) % n];
    const gp_Pnt to = *new_first[(i + 1) % n];
    if (!add(segment(from, a), e.name) || !add(segment(a, b), e.name) || !add(segment(b, to), e.name)) {
      return loop;
    }
  }
  if (!wire.IsDone() || !BRep_Tool::IsClosed(wire.Wire())) {
    return loop;
  }
  moved.wire = wire.Wire();
  moved_sides.insert(moved_sides.end(), sides.begin(), sides.end());
  return moved;
}

// How far the shapes reach along the axis (from its location): false when
// there is nothing.
bool axial_range(const std::vector<TopoDS_Shape>& shapes, const gp_Ax1& axis, double& from, double& to) {
  gp_Trsf local;
  local.SetTransformation(gp_Ax3(axis.Location(), axis.Direction()));
  Bnd_Box box;
  for (const TopoDS_Shape& shape : shapes) {
    if (!shape.IsNull()) {
      BRepBndLib::AddOptimal(BRepBuilderAPI_Transform(shape, local, true).Shape(), box, false, false);
    }
  }
  if (box.IsVoid()) {
    return false;
  }
  double x0 = 0, y0 = 0, x1 = 0, y1 = 0;
  box.Get(x0, y0, from, x1, y1, to);
  return true;
}

// The helix with the slivers of its sides moved off the cylinders
// (kOffCylinder) cut back to the cylinder beyond the extents of the bodies'
// faces on it, where the bodies reach. A sliver lies in the void beyond the
// face (a cut's) or in the material behind it (a join's) only along the
// face: past a blind bore's bottom it cut a slot 0.1 um thick into the
// material there (a thread running out into a bore's bottom, mitcad#235),
// and past a shoulder of a rod it joined a skin 0.1 um thick to it. Beyond
// the faces the sides lie on the cylinder, where none of the bodies' faces
// coincides with them, and the turns stay apart there by the corners cut
// back. The helix turns `sign` (+1 or -1) about the axis and rises `pitch`
// a turn. `helix` is returned when there is nothing to cut back, and when
// the cut does not leave one valid solid smaller than it. The shells reach
// `far` beyond the cylinder and `near` into the profile's side; with
// `everywhere` they run over the whole helix less the faces, not only
// where the bodies reach (a core beyond the faces, see helix_brep, would be
// joined to the bodies where it lies outside them). `failed` (if given) is
// set when there was something to cut back and the cut did not do it.
ShapePtr slivers_within_faces(const ShapePtr& helix, const std::vector<MovedSide>& sides, const gp_Ax1& axis,
                              double pitch, double sign, const std::vector<ShapePtr>& bodies,
                              double far = 10.0 * kOffCylinder, double near = 0.0, bool everywhere = false,
                              bool* failed = nullptr) {
  if (sides.empty()) {
    return helix;
  }
  double z0 = 0, z1 = 0, b0 = 0, b1 = 0;
  std::vector<TopoDS_Shape> body_shapes;
  for (const ShapePtr& body : bodies) {
    if (body) {
      body_shapes.push_back(body->occt());
    }
  }
  if (!axial_range({helix->occt()}, axis, z0, z1) || !axial_range(body_shapes, axis, b0, b1)) {
    return helix;
  }
  // The shells about the cylinders, `far` beyond them (by default ten
  // times as wide as the slivers' reach) and `near` into the profile's side,
  // over the helix's and the bodies' extent less the faces'.
  const double low = everywhere ? z0 - 1.0 : std::max(z0, b0) - 1.0;
  const double high = everywhere ? z1 + 1.0 : std::min(z1, b1) + 1.0;
  NCollection_List<TopoDS_Shape> tools;
  std::vector<std::pair<TopoDS_Shape, std::string>> shells;
  for (const MovedSide& side : sides) {
    std::vector<std::pair<double, double>> along;
    for (const AxialCylinder& c : side.extents) {
      along.emplace_back(c.from, c.to);
    }
    std::sort(along.begin(), along.end());
    std::vector<std::pair<double, double>> gaps;
    double at = low;
    for (const auto& [from, to] : along) {
      if (from > at + Precision::Confusion()) {
        gaps.emplace_back(at, std::min(from, high));
      }
      at = std::max(at, to);
    }
    if (high > at + Precision::Confusion()) {
      gaps.emplace_back(at, high);
    }
    const double inner = side.inwards ? side.radius - far : side.radius - near;
    const double outer = side.inwards ? side.radius + near : side.radius + far;
    for (const auto& [from, to] : gaps) {
      if (to <= z0 || from >= z1 || (!everywhere && (to <= b0 || from >= b1))) {
        continue;
      }
      // The shell's seam half a turn from where its ends inside the helix
      // cross the strips between the turns: OCCT's cut built no solid
      // where the seam crossed the same piece of the helix's faces as such
      // an end (the faces split there not used).
      std::vector<double> crossings;
      for (const double end : {from, to}) {
        if (end > z0 && end < z1) {
          const double turns = (end - side.low) / pitch;
          crossings.push_back(kTwoPi * (turns - std::floor(turns)));
        }
      }
      double seam = kPi;
      if (crossings.size() == 1) {
        seam = crossings.front() + kPi;
      } else if (crossings.size() == 2) {
        // Halfway round from both, on the side farther from them.
        const double a = std::min(crossings[0], crossings[1]);
        const double b = std::max(crossings[0], crossings[1]);
        seam = b - a <= kPi ? (a + b) / 2.0 + kPi : (a + b) / 2.0;
      }
      gp_Ax2 place(axis.Location().Translated(gp_Vec(axis.Direction()) * from), axis.Direction(), side.out);
      place.Rotate(axis, sign * seam);
      BRepAlgoAPI_Cut ring(BRepPrimAPI_MakeCylinder(place, outer, to - from).Shape(),
                           BRepPrimAPI_MakeCylinder(place, inner, to - from).Shape());
      if (!ring.IsDone() || ring.HasErrors()) {
        return helix;
      }
      tools.Append(ring.Shape());
      shells.emplace_back(ring.Shape(), side.name);
    }
  }
  if (tools.IsEmpty()) {
    return helix;
  }
  BRepAlgoAPI_Cut cut;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(helix->occt());
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  cut.SetNonDestructive(true);
  detail::build(cut);
  if (!cut.IsDone() || cut.HasErrors() || cut.HasWarnings()) {
    if (failed != nullptr) {
      *failed = true;
    }
    return helix;
  }
  int solids = 0;
  for (TopExp_Explorer s(cut.Shape(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  GProp_GProps before;
  GProp_GProps after;
  BRepGProp::VolumeProperties(helix->occt(), before, 1.0e-9);
  BRepGProp::VolumeProperties(cut.Shape(), after, 1.0e-9);
  // (A cut that removes nothing had nothing to cut back, but for the core
  // beyond the faces, which every gap across the helix meets.)
  const bool removed = after.Mass() < before.Mass() - 1.0e-9 * std::max(1.0, before.Mass());
  if (solids != 1 || !removed || !detail::is_valid(cut.Shape())) {
    if (failed != nullptr && (removed || solids != 1 || everywhere)) {
      *failed = true;
    }
    return helix;
  }
  detail::FaceNamer namer(cut.Shape());
  namer.carry(cut, *helix);
  // The faces the cut leaves on the cylinders are the sides'.
  for (const auto& [shell, name] : shells) {
    for (TopExp_Explorer f(shell, TopAbs_FACE); f.More(); f.Next()) {
      NCollection_List<TopoDS_Shape> pieces = cut.Modified(f.Current());
      if (pieces.IsEmpty()) {
        pieces.Append(f.Current());
      }
      for (const TopoDS_Shape& piece : pieces) {
        if (namer.contains(piece) && !namer.named(piece) && !name.empty()) {
          namer.add(piece, name);
        }
      }
    }
  }
  return namer.shape();
}

// A helix whose profile has a side on a cylinder of the bodies about the
// axis, built as a B-rep whose faces each run all the turns
// (detail::screwed_brep), as the bodies stored in files keep threads
// (mitcad#235): the sweep in pieces left a thread's run-out past a body's
// end face in many small faces, some of them slivers, that a later union
// could not take. A side as long as the pitch (`sides`, at most one) makes
// the turns meet in one edge there, as the stored bodies have them (the
// sweep moved that side 0.1 um off the cylinder instead, which left a strip
// of it 0.2 um wide between the turns that no rounding of the crest could
// take). The solid then holds a core beyond that side, out to `depth` and twice that at its middle (a fifth of the
// room to the next cylinder of the bodies beyond it, at most a tenth of the
// pitch), so that the turns join along the core's faces; along the bodies'
// faces on that cylinder the core lies where the boolean changes nothing.
// Beyond those faces the core is cut away (slivers_within_faces), over the
// whole helix (a join keeps what lies outside the bodies), and the turns
// meet in an edge there too. The faces are split every kSpineTurns, the
// pieces sharing their surface: the booleans meet faces that wind less than
// half a turn, and the merge after them makes each face whole again.
ShapePtr helix_brep(const HelixSweepSpec& spec, const detail::SweepFace& face,
                    const std::vector<AxialCylinder>& cylinders, const std::vector<MovedSide>& sides) {
  const NamedWire loop = detail::face_loops(face.face, face.edges).front();
  std::optional<detail::MeetingSide> meeting;
  double depth = 0.0;
  if (!sides.empty() && spec.revolutions > 1.0 + 1.0e-9) {
    const MovedSide& side = sides.front();
    // The room beyond the side: to the axis, and to the bodies' other
    // cylinders beyond it along its extent.
    double room = side.inwards ? side.radius : std::numeric_limits<double>::infinity();
    const double top = side.low + spec.pitch * (spec.revolutions + 1.0);
    for (const AxialCylinder& c : cylinders) {
      const double gap = side.inwards ? side.radius - c.radius : c.radius - side.radius;
      if (gap > kOnCylinder && c.from < top && c.to > side.low) {
        room = std::min(room, gap);
      }
    }
    depth = std::min(0.1 * spec.pitch, 0.2 * room);
    meeting = detail::MeetingSide{side.edge, side.away, depth};
  }
  ShapePtr helix =
      detail::screwed_brep(loop, spec.axis, spec.pitch, spec.revolutions, spec.left_handed,
                           detail::cap_names(spec.feature, "start", face), detail::cap_names(spec.feature, "end", face),
                           meeting, kSpineTurns);
  if (meeting) {
    bool failed = false;
    helix = slivers_within_faces(helix, sides, spec.axis, spec.pitch, spec.left_handed ? -1.0 : 1.0, spec.bodies,
                                 3.0 * depth, 0.0, true, &failed);
    if (failed) {
      throw std::runtime_error("the helix's core beyond the bodies' faces could not be cut away");
    }
  }
  return detail::finished(*helix, "the helix");
}

// How far the faces reach along the axis.
double axial_extent(const std::vector<detail::SweepFace>& faces, const gp_Ax1& axis) {
  gp_Trsf local;
  local.SetTransformation(gp_Ax3(axis.Location(), axis.Direction()));
  Bnd_Box box;
  for (const detail::SweepFace& face : faces) {
    BRepBndLib::AddOptimal(BRepBuilderAPI_Transform(face.face, local, true).Shape(), box, false, false);
  }
  if (box.IsVoid()) {
    return 0.0;
  }
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return z1 - z0;
}

// How far a coil's sides that straight edges along its axis sweep may lie
// from their cylinders, mm: the sweep's approximation (1e-6, screwed_loop)
// with room to spare.
constexpr double kCoilExact = 1.0e-5;

// The coil `shape`, `loop` moved by `screw`, with the sides that the loop's
// straight edges along the axis sweep on their exact cylinders (mitcad#2756):
// such a side is a patch of the cylinder about the axis through the edge,
// which the sweep approximates as a B-spline surface. Where the grooves of
// two coil cuts cross on one cylinder (a knurl: both sections on one
// diameter), OCCT's booleans met two such approximations lying on each
// other, and rounding decided each crossing, on arm64 otherwise than on
// x86-64 (the cuts kept groove material at some of them); the same exact
// cylinder in both is one surface to them, as a thread's sides are
// (exact_sides). The sides
// keep their names, edges and the edges' curves, and their pcurves are
// lines on the unrolled cylinder (exact_surfaces). Only a screw motion (no
// growth: a cone's or a spiral's side is no cylinder) of less than a turn
// (a side winding further would close round its cylinder). Null when there
// is no such side or it cannot be made exact.
ShapePtr exact_axial_sides(const Shape& shape, const NamedWire& loop, const GrowingScrew& screw) {
  const double turned = std::abs(screw.angle) * (screw.to - screw.from);
  if (screw.growth != 0.0 || screw.ends || turned >= kTwoPi - 1.0e-6) {
    return nullptr;
  }
  const gp_Lin axis(screw.base, screw.axis);
  std::vector<detail::ExactSurface> sides;
  for (const auto& [edge, name] : loop.edges) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() != GeomAbs_Line) {
      continue;
    }
    const gp_Pnt p0 = curve.Value(curve.FirstParameter());
    const gp_Pnt p1 = curve.Value(curve.LastParameter());
    const gp_Vec along(p0, p1);
    if (along.Magnitude() <= Precision::Confusion() || !gp_Dir(along).IsParallel(screw.axis, 1.0e-9)) {
      continue;
    }
    // The radius of the edge's ends (equal but for rounding: the same in
    // every coil of the same diameter and section on the same axis).
    const double radius = (axis.Distance(p0) + axis.Distance(p1)) / 2.0;
    if (radius <= Precision::Confusion()) {
      continue;
    }
    // The one face the edge sweeps.
    int index = -1;
    int count = 0;
    for (int i = 0; i < shape.face_count(); ++i) {
      const NameList& names = shape.face_names(i);
      if (std::find(names.begin(), names.end(), name) != names.end()) {
        index = i;
        ++count;
      }
    }
    if (count != 1) {
      continue;
    }
    // The cylinder's seam opposite the face's middle, through none of it
    // (it winds less than a turn).
    const TopoDS_Face& face = shape.face(index);
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const gp_Pnt middle = BRepAdaptor_Surface(face, false).Value((u0 + u1) / 2.0, (v0 + v1) / 2.0);
    const gp_Vec offset(screw.base, middle);
    const gp_Vec radial = offset - gp_Vec(screw.axis) * offset.Dot(gp_Vec(screw.axis));
    if (radial.Magnitude() <= Precision::Confusion()) {
      continue;
    }
    const gp_Ax3 frame(screw.base, screw.axis, gp_Dir(-radial));
    sides.push_back({index, new Geom_CylindricalSurface(frame, radius)});
  }
  if (sides.empty()) {
    return nullptr;
  }
  ShapePtr exact = detail::exact_surfaces(shape, sides, kCoilExact);
  if (!exact || !detail::is_valid(exact->occt())) {
    return nullptr;
  }
  return exact;
}

// Whether a straight edge of the loop runs along the axis, off it: a side
// the screw motion sweeps on a cylinder about the axis.
bool has_axial_side(const NamedWire& loop, const gp_Ax1& axis) {
  const gp_Lin line(axis);
  for (const auto& [edge, name] : loop.edges) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() != GeomAbs_Line) {
      continue;
    }
    const gp_Pnt p0 = curve.Value(curve.FirstParameter());
    const gp_Pnt p1 = curve.Value(curve.LastParameter());
    const gp_Vec along(p0, p1);
    if (along.Magnitude() > Precision::Confusion() && gp_Dir(along).IsParallel(axis.Direction(), 1.0e-9) &&
        line.Distance(p0) > Precision::Confusion()) {
      return true;
    }
  }
  return false;
}

// Whether a straight edge of the loop lies on the axis: the screw motion
// slides it along itself, it sweeps no surface.
bool has_edge_on_axis(const NamedWire& loop, const gp_Ax1& axis) {
  const gp_Lin line(axis);
  return std::any_of(loop.edges.begin(), loop.edges.end(), [&](const auto& named) {
    const BRepAdaptor_Curve curve(named.first);
    return curve.GetType() == GeomAbs_Line &&
           line.Distance(curve.Value(curve.FirstParameter())) <= Precision::Confusion() &&
           line.Distance(curve.Value(curve.LastParameter())) <= Precision::Confusion();
  });
}

// The loop moved by the screw motion with flat ends as one B-rep whose
// faces each run all the turns, as swept, its sides along the axis on their
// exact cylinders (mitcad#7961, detail::screwed_brep): swept, such a side is
// a B-spline up to 1e-6 mm off its cylinder, more than the faces' tolerance,
// and a ring of the same radius joined to the end crossed it at every wave
// (mitcad#7894). For turns that do not overlap. Null where the loop is swept
// instead: with a growth (no side is a cylinder), without a side along the
// axis or with an edge on it, a closed curve, and with a flat part that has
// no transition (the motion has a corner there) or a part too short for the
// kernel's knots.
ShapePtr brep_with_ends(const NamedWire& loop, const GrowingScrew& screw, const NameList& first,
                        const NameList& last) {
  const gp_Ax1 axis(screw.base, screw.axis);
  if (!screw.ends || screw.growth != 0.0 || loop.edges.size() < 2 || !has_axial_side(loop, axis) ||
      has_edge_on_axis(loop, axis)) {
    return nullptr;
  }
  const RiseLaw& law = *screw.ends;
  if ((law.start_flat > 0.0 && law.start_transition <= 0.0) || (law.end_flat > 0.0 && law.end_transition <= 0.0)) {
    return nullptr;
  }
  for (const double part : {law.start_flat, law.start_transition, law.middle, law.end_transition, law.end_flat}) {
    if (part > 0.0 && part < 1.0e-6) {
      return nullptr;
    }
  }
  return detail::screwed_brep(loop, axis, law.per_radian * kTwoPi, law.middle / kTwoPi, screw.angle < 0.0, first,
                              last, std::nullopt, 0.0, 7, law);
}

// The solid swept from the loops in pieces and fused, with the faces that
// their straight edges along the axis sweep on their exact cylinders
// (mitcad#7961: end turns that overlap; exact_axial_sides is for a coil in
// one piece). Such a face is known by its surface: all of it at an edge's
// distance from the axis, within the sweep's approximation. The faces keep
// their names and number. The solid as it is when there is no such face or
// the kernel does not take them all.
ShapePtr with_axial_sides(const ShapePtr& shape, const std::vector<NamedWire>& loops, const GrowingScrew& screw) {
  if (screw.growth != 0.0) {
    return shape;
  }
  const gp_Lin axis(screw.base, screw.axis);
  std::vector<double> radii;
  for (const NamedWire& loop : loops) {
    for (const auto& [edge, name] : loop.edges) {
      const BRepAdaptor_Curve curve(edge);
      if (curve.GetType() != GeomAbs_Line) {
        continue;
      }
      const gp_Pnt p0 = curve.Value(curve.FirstParameter());
      const gp_Pnt p1 = curve.Value(curve.LastParameter());
      const gp_Vec along(p0, p1);
      const double radius = (axis.Distance(p0) + axis.Distance(p1)) / 2.0;
      if (along.Magnitude() > Precision::Confusion() && gp_Dir(along).IsParallel(screw.axis, 1.0e-9) &&
          radius > Precision::Confusion()) {
        radii.push_back(radius);
      }
    }
  }
  std::vector<detail::ExactSurface> sides;
  for (int i = 0; i < shape->face_count() && !radii.empty(); ++i) {
    const TopoDS_Face& face = shape->face(i);
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() != GeomAbs_BSplineSurface) {
      continue;
    }
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    double nearest = std::numeric_limits<double>::infinity();
    double farthest = 0.0;
    constexpr int kGrid = 6;
    for (int a = 0; a <= kGrid; ++a) {
      for (int b = 0; b <= kGrid; ++b) {
        const double distance =
            axis.Distance(surface.Value(u0 + (u1 - u0) * a / kGrid, v0 + (v1 - v0) * b / kGrid));
        nearest = std::min(nearest, distance);
        farthest = std::max(farthest, distance);
      }
    }
    const auto radius = std::find_if(radii.begin(), radii.end(), [&](double r) {
      return r - nearest <= kCoilExact && farthest - r <= kCoilExact;
    });
    if (radius != radii.end()) {
      sides.push_back({i, new Geom_CylindricalSurface(gp_Ax3(screw.base, screw.axis), *radius)});
    }
  }
  if (sides.empty()) {
    if (!radii.empty() && detail::sweep_tracing()) {
      std::fprintf(stderr, "sweep-trace: the sides along the axis left as swept: no face lies within %.3g mm of its cylinder\n",
                   kCoilExact);
    }
    return shape;
  }
  std::string refused;
  ShapePtr exact = detail::exact_surfaces(*shape, sides, kCoilExact, &refused);
  if (exact && detail::is_valid(exact->occt())) {
    return exact;
  }
  if (detail::sweep_tracing()) {
    std::fprintf(stderr, "sweep-trace: the sides along the axis left as swept: on their cylinders, %s\n",
                 exact ? "the body does not check valid" : refused.c_str());
  }
  return shape;
}

// The coil with the whole names of its sides beside their own
// (detail::with_whole_sides).
ShapePtr with_whole_names(const Shape& coil, const std::string& feature, bool in_pieces) {
  std::vector<Shape::NamedFace> faces;
  for (int i = 0; i < coil.face_count(); ++i) {
    if (!coil.face_names(i).empty()) {
      faces.push_back({coil.face(i), detail::with_whole_sides(feature, coil.face_names(i), in_pieces)});
    }
  }
  const auto named = std::make_shared<Shape>(coil.occt(), faces);
  named->copy_notes(coil);
  if (coil.checked_valid().value_or(false)) {
    named->set_checked_valid(true);
  }
  return named;
}

} // namespace

// How far a circular coil's section may be wider than its pitch for its turns
// to count as touching, mm: the least that lengths are told apart by.
constexpr double kTurnsTouch = 1.0e-6;

// A coil: the section lies in the plane through the axis and the start
// direction and moves by a screw motion (the helix's: it turns about the
// axis and rises, and a cone's or a spiral's section also moves out), so
// that its volume is the section's area times the turns of its centroid
// (mitcad#25: the volumes of the variant models). The size is the circle's
// diameter, the square's side or the triangle's height (its radial extent);
// the section is positioned by its radial extent.
ShapePtr coil(const CoilSpec& spec) {
  detail::require_positive("coil diameter", spec.diameter);
  detail::require_positive("coil revolutions", spec.revolutions);
  detail::require_positive("coil pitch", spec.pitch);
  detail::require_positive("coil section size", spec.size);
  detail::require_finite("coil angle", spec.angle);
  if (std::abs(spec.angle) >= kPi / 2.0) {
    throw std::invalid_argument("the coil's angle must be less than 90 degrees");
  }
  if (spec.spiral && spec.angle != 0.0) {
    throw std::invalid_argument("a spiral coil has no angle");
  }
  // Flat ends (mitcad#3361), as the helix's (mitcad#235).
  bool ends = false;
  for (const double end : {spec.start_flat, spec.start_transition, spec.end_transition, spec.end_flat}) {
    detail::require_finite("coil end angle", end);
    if (end < 0.0) {
      throw std::invalid_argument("the coil's end angles must not be negative");
    }
    ends = ends || end > 0.0;
  }
  if (ends && spec.spiral) {
    throw std::invalid_argument("a spiral coil has no flat ends");
  }
  if (spec.start_flat >= kTwoPi - Precision::Angular() || spec.end_flat >= kTwoPi - Precision::Angular()) {
    throw std::invalid_argument("the coil's flat end must be less than a full turn, or it lies on itself");
  }
  const bool cut_back = spec.start_setback != 0.0 || spec.end_setback != 0.0;
  if (!(spec.start_setback >= 0.0 && spec.end_setback >= 0.0)) {
    throw std::invalid_argument("the coil's setbacks must not be negative");
  }
  // The section's corners on a circle of radius r about its centre, the
  // first at `angle` from the way out, and how far it reaches out of the
  // coil (`out`), into it (`in`) and along the axis (`along`, half).
  double r = spec.size / 2.0;
  int corners = 0;
  double angle = 0.0;
  double out = r;
  double in = r;
  double along = r;
  switch (spec.section) {
  case CoilSection::Circular:
    break;
  case CoilSection::Square:
    corners = 4;
    angle = kPi / 4.0;
    r = spec.size / std::sqrt(2.0);
    out = in = along = spec.size / 2.0;
    break;
  case CoilSection::TriangularExternal:
    corners = 3;
    r = 2.0 * spec.size / 3.0;
    out = r;
    in = r / 2.0;
    along = r * std::sqrt(3.0) / 2.0;
    break;
  case CoilSection::TriangularInternal:
    corners = 3;
    angle = kPi;
    r = 2.0 * spec.size / 3.0;
    out = r / 2.0;
    in = r;
    along = r * std::sqrt(3.0) / 2.0;
    break;
  }
  // The radius of the section's centre: its radial extent centred on the
  // diameter, or touching it from inside or outside.
  double radius = spec.diameter / 2.0 + (in - out) / 2.0;
  if (spec.position == CoilPosition::Inside) {
    radius = spec.diameter / 2.0 - out;
  } else if (spec.position == CoilPosition::Outside) {
    radius = spec.diameter / 2.0 + in;
  }
  if (radius - in <= Precision::Confusion()) {
    throw std::invalid_argument("the coil's section reaches its axis; make the diameter larger");
  }
  // With ends the rise follows the rise law: the turns at the full pitch,
  // and half a pitch per turn of each transition.
  std::optional<RiseLaw> law;
  double rise = spec.spiral ? 0.0 : spec.revolutions * spec.pitch;
  double turns = spec.revolutions;
  if (ends) {
    RiseLaw l;
    l.per_radian = spec.pitch / kTwoPi;
    l.start_flat = spec.start_flat;
    l.start_transition = spec.start_transition;
    l.middle = kTwoPi * spec.revolutions;
    l.end_transition = spec.end_transition;
    l.end_flat = spec.end_flat;
    double dz = 0.0;
    double d2z = 0.0;
    l.at(l.total(), rise, dz, d2z);
    turns = l.total() / kTwoPi;
    law = l;
  }
  if (spec.spiral) {
    if (spec.pitch <= out + in) {
      throw std::invalid_argument("the spiral's pitch is smaller than its section, so its turns overlap");
    }
  } else {
    // The section lies in a plane through the axis, where the turns beside it
    // are its copies one pitch on: circles as wide as the pitch touch in one
    // point there, the turns along one line, and nothing overlaps
    // (mitcad#8169; within kTurnsTouch of rounding). Square sections would
    // share a side, triangles a corner that is an edge of both; the turns
    // beside a flat end rise by less than the pitch.
    const bool may_touch = spec.section == CoilSection::Circular && !ends;
    if (may_touch ? spec.pitch < 2.0 * along - kTurnsTouch : spec.pitch <= 2.0 * along) {
      throw std::invalid_argument("the coil's pitch is smaller than its section, so its turns overlap");
    }
    if (radius + rise * std::tan(spec.angle) - in <= Precision::Confusion()) {
      throw std::invalid_argument("the coil's angle narrows it into its axis");
    }
  }
  // The part of the turns that the setbacks leave (mitcad#8169).
  const double from = spec.start_setback / (kTwoPi * turns);
  const double to = 1.0 - spec.end_setback / (kTwoPi * turns);
  if (to - from <= Precision::Angular()) {
    throw std::invalid_argument("the coil's setbacks leave nothing of it");
  }
  // With the names its faces had before they were built in pieces
  // (mitcad#7056): a coil of the sections that are, also where it is swept
  // whole (`in_pieces` false), so that a reference keeps its name when the
  // coil's size changes how it is built.
  const auto named = [&spec, corners](const ShapePtr& shape, bool in_pieces) {
    return spec.whole_names && corners > 0 ? with_whole_names(*shape, spec.feature, in_pieces) : shape;
  };
  return detail::run("coil", [&] {
    const gp_Pnt origin = spec.frame.origin;
    const gp_Dir axis = spec.frame.normal();
    const gp_Dir x = spec.frame.x_axis;
    GrowingScrew screw;
    screw.base = origin;
    screw.axis = axis;
    screw.out = x;
    screw.angle = (spec.clockwise ? -1.0 : 1.0) * kTwoPi * turns;
    screw.rise = rise;
    // With ends the growth follows the rise (GrowingScrewLaw): a cone's
    // flat parts keep their radius.
    screw.growth = spec.spiral ? spec.revolutions * spec.pitch : rise * std::tan(spec.angle);
    screw.ends = law;
    // In the plane through the axis: the way out is the section's x and
    // the axis its y.
    const gp_Dir normal = gp_Dir(gp_Vec(x).Crossed(gp_Vec(axis)));
    const gp_Pnt center = origin.Translated(gp_Vec(x) * radius);
    const NamedWire profile = section(spec.feature, "side", center, normal, x, r, corners, angle);
    // A coil of a turn or more that neither grows nor has flat ends, whose
    // section has a side along the axis (a square's inner and outer sides,
    // a triangle's flat side): built as one B-rep whose faces each run all
    // the turns (detail::screwed_brep, as the helix feature's and a
    // thread's), such a side on its exact cylinder about the axis
    // (mitcad#4461). The sweep made it a B-spline within 1e-6 mm of the
    // cylinder, which a coil of a turn or more kept (exact_axial_sides takes
    // less than a turn); a later cut's exact cylinder of the same radius
    // and axis then stayed a face of its own beside it where the bodies
    // stored in files have one face. The faces are split every
    // kSpineTurns, the pieces sharing their surface (as the helix
    // feature's): the booleans meet faces that wind less than half a turn,
    // and the merge after them makes each face whole again.
    if (!law && !cut_back && screw.growth == 0.0 && std::abs(screw.angle) >= kTwoPi - 1.0e-6 &&
        has_axial_side(profile, gp_Ax1(origin, axis))) {
      const ShapePtr exact =
          detail::screwed_brep(profile, gp_Ax1(origin, axis), spec.pitch, turns, spec.clockwise,
                               NameList{face_name(spec.feature, "start")}, NameList{face_name(spec.feature, "end")},
                               std::nullopt, kSpineTurns);
      return named(detail::finished(*exact, "the coil"), true);
    }
    // End turns that pass through the turn beside them (a section taller
    // along the axis than the least rise over a turn, as next to a flat
    // part) make a solid that passes through itself: it is swept in pieces
    // of at most a third of a turn, and they are fused (as the helix's,
    // mitcad#235).
    int pieces = 1;
    if (law && 2.0 * along >= least_turn_rise(*law) - Precision::Confusion()) {
      pieces = std::max(1, static_cast<int>(std::ceil(turns * (to - from) * 3.0 - 1.0e-9)));
    }
    if (pieces == 1 && !cut_back) {
      if (const ShapePtr exact = brep_with_ends(profile, screw, NameList{face_name(spec.feature, "start")},
                                                NameList{face_name(spec.feature, "end")})) {
        return named(detail::finished(*exact, "the coil"), false);
      }
    }
    std::vector<ShapePtr> parts;
    for (int p = 0; p < pieces; ++p) {
      GrowingScrew piece = screw;
      piece.from = from + (to - from) * p / pieces;
      piece.to = p == pieces - 1 ? to : from + (to - from) * (p + 1) / pieces;
      parts.push_back(screwed_loop(profile, piece, turns * (to - from) / pieces,
                                   p == 0 ? NameList{face_name(spec.feature, "start")} : NameList{},
                                   p == pieces - 1 ? NameList{face_name(spec.feature, "end")} : NameList{}));
    }
    ShapePtr result = pieces == 1 ? parts.front() : detail::fused(parts, "the coil");
    // A coil swept in one piece may put the sides its section's straight
    // edges along the axis sweep on exact cylinders (0.81.0 on macOS).
    if (pieces == 1) {
      if (ShapePtr exact = exact_axial_sides(*result, profile, screw)) {
        result = exact;
      }
    }
    result = detail::finished(*result, "the coil");
    return named(pieces > 1 || cut_back ? with_axial_sides(result, {profile}, screw) : result, false);
  });
}

namespace detail {

// A wire moved by Mitcad's helix motion into the faces it sweeps (the
// surface helix of curves with a growth or ends, mitcad#1797): the solid
// helix's screw (helix_screw), out from the axis towards the wire's middle,
// as one sweep without caps (a surface may pass through itself, so it
// needs no pieces).
ScrewedWire screwed_wire(const TopoDS_Wire& wire, const HelixSweepSpec& spec) {
  double turns = spec.revolutions;
  GrowingScrew screw = helix_screw(spec, turns);
  Bnd_Box extent;
  BRepBndLib::Add(wire, extent);
  if (extent.IsVoid()) {
    throw std::invalid_argument("surface helix: a chain has no extent");
  }
  // Out: from the axis towards the wire's middle, else across the plane of
  // the axis and the wire's extent (a wire centred on the axis).
  const gp_Vec offset(screw.base, center_of(extent));
  const gp_Vec radial = offset - gp_Vec(screw.axis) * offset.Dot(gp_Vec(screw.axis));
  if (radial.Magnitude() > Precision::Confusion()) {
    screw.out = gp_Dir(radial);
  } else {
    screw.out = any_normal(screw.axis);
  }
  if (screw.growth < 0.0) {
    // The wire's nearest point to the axis along `out` at the end.
    gp_Trsf local;
    local.SetTransformation(gp_Ax3(screw.base, screw.axis, screw.out));
    Bnd_Box box;
    BRepBndLib::AddOptimal(BRepBuilderAPI_Transform(wire, local, true).Shape(), box, false, false);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (x0 + screw.growth <= Precision::Confusion()) {
      throw std::invalid_argument("the helix narrows into its axis; make it narrow less or turn less");
    }
  }
  // The law's curve: the axis, as long as the rise (as screwed_loop's).
  const TopoDS_Edge line =
      BRepBuilderAPI_MakeEdge(screw.base,
                              screw.base.Translated(gp_Vec(screw.axis) * (screw.rise != 0.0 ? screw.rise : 1.0)))
          .Edge();
  const TopoDS_Wire path = BRepBuilderAPI_MakeWire(line).Wire();
  const occ::handle<BRepFill_ShapeLaw> section = new BRepFill_ShapeLaw(wire, true);
  const occ::handle<BRepFill_LocationLaw> location = new BRepFill_Edge3DLaw(path, new GrowingScrewLaw(screw));
  BRepFill_Sweep sweep(section, location, true);
  sweep.SetTolerance(1.0e-6, 1.0e-6, 1.0e-5, 1.0e-2);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> reversed;
  NCollection_DataMap<TopoDS_Shape, occ::handle<NCollection_HArray2<TopoDS_Shape>>, TopTools_ShapeMapHasher> tapes;
  NCollection_DataMap<TopoDS_Shape, occ::handle<NCollection_HArray2<TopoDS_Shape>>, TopTools_ShapeMapHasher> rails;
  const int segments = std::max(30, static_cast<int>(std::ceil(turns * 16.0)));
  sweep.Build(reversed, tapes, rails, BRepFill_Modified, GeomAbs_C2, GeomFill_Location, 11, segments);
  throw_if_cancelled();
  if (!sweep.IsDone()) {
    throw std::runtime_error("the curves could not be moved along the helix");
  }
  ScrewedWire result;
  result.shape = sweep.Shape();
  const occ::handle<NCollection_HArray2<TopoDS_Shape>> faces = sweep.SubShape();
  for (int i = 1; i <= section->NbLaw(); ++i) {
    std::vector<TopoDS_Shape> swept;
    for (int j = faces->LowerCol(); j <= faces->UpperCol(); ++j) {
      const TopoDS_Shape& face = faces->Value(i, j);
      if (!face.IsNull() && face.ShapeType() == TopAbs_FACE) {
        swept.push_back(face);
      }
    }
    result.faces.emplace_back(section->Edge(i), std::move(swept));
  }
  return result;
}

} // namespace detail

ShapePtr helix_sweep(const HelixSweepSpec& spec) {
  if (spec.regions.empty()) {
    throw std::invalid_argument("no profiles to turn along the helix");
  }
  detail::require_positive("helix pitch", spec.pitch);
  detail::require_positive("helix revolutions", spec.revolutions);
  detail::require_finite("helix growth", spec.growth);
  for (const double end : {spec.start_flat, spec.start_transition, spec.end_transition, spec.end_flat}) {
    detail::require_finite("helix end angle", end);
    if (end < 0.0) {
      throw std::invalid_argument("the helix's end angles must not be negative");
    }
  }
  if (has_ends(spec) && spec.freecad) {
    throw std::invalid_argument("a helix with flat ends is built by Mitcad's construction, not along a far spiral");
  }
  detail::require_finite("helix piece shift", spec.piece_shift);
  if (spec.piece_shift < 0.0 || spec.piece_shift >= kShiftedPiece) {
    throw std::invalid_argument("the helix's piece shift must be at least 0 and less than a third of a turn");
  }
  return detail::run("helix", [&] {
    const std::vector<detail::SweepFace> faces =
        detail::merged(detail::region_faces(spec.feature, spec.frame, spec.regions));
    if ((spec.growth != 0.0 || has_ends(spec)) && !spec.freecad) {
      return growing_helix(spec, faces);
    }
    if (spec.growth != 0.0) {
      const gp_Pnt center = center_of(box_of(faces));
      const TopoDS_Wire spine = widening_path(spec, center);
      std::vector<ShapePtr> parts;
      if (spec.freecad_0_21) {
        // `freecad_0_21` (mitcad#2818): along the spiral, its frame's normal
        // towards the same spiral lowered along the axis.
        const TopoDS_Wire guide = widening_path(spec, center, 1.0);
        for (const detail::SweepFace& face : faces) {
          parts.push_back(guided_pipe(face, spine, guide, detail::cap_names(spec.feature, "start", face),
                                      detail::cap_names(spec.feature, "end", face)));
        }
      } else {
        for (const detail::SweepFace& face : faces) {
          parts.push_back(frenet_pipe(face, spine, detail::cap_names(spec.feature, "start", face),
                                      detail::cap_names(spec.feature, "end", face)));
        }
      }
      return detail::finished(*detail::fused(parts, "the helix"), "the helix");
    }
    // A helix through the profiles' centre: with the axis as the fixed
    // binormal every helix of the axis and pitch moves the profiles alike
    // (each place along it is the start turned and raised).
    const gp_Dir axis = spec.axis.Direction();
    const gp_Vec offset(spec.axis.Location(), center_of(box_of(faces)));
    const double along = offset.Dot(gp_Vec(axis));
    const gp_Vec radial = offset - gp_Vec(axis) * along;
    double radius = radial.Magnitude();
    gp_Dir x = detail::any_normal(axis);
    if (radius > Precision::Confusion()) {
      x = gp_Dir(radial);
    } else {
      radius = 1.0;
    }
    // On any plane: the profile is placed at the path's start (PipeMode::place).
    // The wider path starts off a tilted profile's plane, and OCCT's own choice,
    // the path's crossing of the plane nearest to the profile, could be another
    // turn's.
    if (radius < detail::kSteepHelix * spec.pitch / kTwoPi) {
      radius = spec.pitch / kTwoPi;
    }
    gp_Ax3 axes(spec.axis.Location().Translated(gp_Vec(axis) * along), axis, x);
    if (spec.left_handed) {
      axes.YReverse();
    }
    // On the unrolled cylinder the helix is a line: a turn rises a pitch.
    const occ::handle<Geom_Surface> surface = new Geom_CylindricalSurface(axes, radius);
    const gp_Vec2d direction(kTwoPi, spec.pitch);
    const occ::handle<Geom2d_Line> line = new Geom2d_Line(gp_Pnt2d(0.0, 0.0), gp_Dir2d(direction));
    // Sides on the bodies' cylinders (see kSpineTurns and kOffCylinder).
    const std::vector<AxialCylinder> cylinders = axial_cylinders(spec.bodies, spec.axis);
    std::vector<std::vector<NamedWire>> face_loops;
    bool on_cylinder = false;
    std::vector<MovedSide> moved_sides;
    bool touching = false;
    for (const detail::SweepFace& face : faces) {
      std::vector<NamedWire> loops = detail::face_loops(face.face, face.edges);
      if (!cylinders.empty()) {
        for (NamedWire& loop : loops) {
          loop = off_cylinders(loop, face.face, spec.axis, spec.pitch, spec.pitch * spec.revolutions, cylinders,
                               on_cylinder, moved_sides, touching);
        }
      }
      face_loops.push_back(std::move(loops));
    }
    // Turns that overlap (profiles longer along the axis than the pitch)
    // make a tool that passes through itself, which the booleans cannot
    // use: it is swept in pieces of at most kSpineTurns, none of which
    // meets itself, and they are fused.
    const bool overlapping = axial_extent(faces, spec.axis) > spec.pitch + 1.0e-6;
    // One edge, else edges of at most kSpineTurns each; with shifted seams
    // (HelixSweepSpec::piece_shift) always edges of kSpineTurns, the first
    // `piece_shift` long.
    const bool shifted = spec.piece_shift > 0.0;
    // A single profile of corners (no closed curve) with a side on a
    // cylinder of the bodies: built as a B-rep whose faces run all the turns
    // (helix_brep); a side as long as the pitch makes its turns meet. The
    // booleans on such faces sample, project and merge only the parts of the
    // faces they work on (OCCT port 0591 to 0593).
    const bool cornered = faces.size() == 1 && face_loops.front().size() == 1 &&
                          face_loops.front().front().edges.size() >= 2;
    if (on_cylinder && !overlapping && !shifted && cornered &&
        (moved_sides.empty() || (touching && moved_sides.size() == 1 && spec.revolutions > 1.0 + 1.0e-9))) {
      return helix_brep(spec, faces.front(), cylinders, moved_sides);
    }
    // (mitcad#7894) Such a profile with a side along the axis, no body's
    // cylinder there: the same B-rep, that side on its exact cylinder. The
    // sweep made it a B-spline that weaves about the cylinder by up to its
    // tolerance (kSweepExact, 1e-6 mm), more than the faces' own 1e-7 mm. A
    // body joined later whose cylinder has that radius and axis (a ring on a
    // rectangular spring's end) crossed it at every wave: the boolean split
    // the edges there into dozens of pieces and joined nothing. A coil has
    // exact sides since mitcad#4461; its faces are in pieces of kSpineTurns,
    // and the references saved to them before had to be mended (mitcad#7056),
    // so here each side stays one face over all the turns, as swept. Helices
    // of degree 7, as a thread's grooves: at most some 20 spans a turn where
    // the cubic ones have 180 and more, as near the screw motion (1e-7 mm).
    if (!on_cylinder && !overlapping && !shifted && cornered &&
        has_axial_side(face_loops.front().front(), spec.axis) &&
        !has_edge_on_axis(face_loops.front().front(), spec.axis)) {
      return detail::finished(
          *detail::screwed_brep(face_loops.front().front(), spec.axis, spec.pitch, spec.revolutions, spec.left_handed,
                                detail::cap_names(spec.feature, "start", faces.front()),
                                detail::cap_names(spec.feature, "end", faces.front()), std::nullopt, 0.0, 7),
          "the helix");
    }
    const std::vector<double> cuts = shifted ? shifted_cuts(spec.revolutions, spec.piece_shift) : std::vector<double>{};
    const int count = shifted ? static_cast<int>(cuts.size()) - 1
                      : on_cylinder || overlapping
                          ? std::max(1, static_cast<int>(std::ceil(spec.revolutions / kSpineTurns - 1.0e-9)))
                          : 1;
    // The turns where piece k starts.
    const auto turns_at = [&](int k) {
      return shifted ? cuts[static_cast<std::size_t>(k)] : spec.revolutions * k / count;
    };
    // A helix swept in pieces for the bodies' booleans has the sides that
    // straight sides along the axis sweep as cylinders: the sweep gives
    // them B-spline surfaces within its tolerance (kSweepExact) of their
    // cylinders, which later booleans there meet as approximations (a cut
    // across a thread beside its root's cylinder removed 0.02 mm^3 instead
    // of the file's 4.6, mitcad#235). Pieces span less than a turn, so each
    // such side is a patch of its cylinder.
    const auto exact_sides = [&](ShapePtr shape) {
      if (cylinders.empty() || count < 2) {
        return shape;
      }
      if (ShapePtr analytic = detail::canonical_dressup(Shape(TopoDS_Shape()), *shape, kSweepExact)) {
        return analytic;
      }
      return shape;
    };
    // The pieces fused, the slivers cut back beyond the bodies' faces and
    // the sides made exact.
    const auto helix_of = [&](const std::vector<ShapePtr>& pieces) {
      const ShapePtr fused = slivers_within_faces(detail::fused(pieces, "the helix"), moved_sides, spec.axis,
                                                  spec.pitch, spec.left_handed ? -1.0 : 1.0, spec.bodies);
      return exact_sides(detail::finished(*fused, "the helix"));
    };
    const double length = spec.revolutions * direction.Magnitude();
    // The helix between two lengths along it, `piece_turns` turns.
    const auto helix_edge = [&](double from, double to, double piece_turns) {
      BRepBuilderAPI_MakeEdge helix(line, surface, from, to);
      if (!helix.IsDone()) {
        throw std::runtime_error("the helix could not be built");
      }
      TopoDS_Edge edge = helix.Edge();
      const int samples = std::max(32, static_cast<int>(std::ceil(piece_turns * 32.0)));
      BRepLib::BuildCurves3d(edge, 1.0e-7, GeomAbs_C1, 14, samples);
      return edge;
    };
    BRepBuilderAPI_MakeWire spine_wire;
    std::vector<TopoDS_Edge> spine_edges;
    for (int k = 0; k < count; ++k) {
      const double from = shifted ? turns_at(k) * direction.Magnitude() : length * k / count;
      const double to =
          shifted ? (k == count - 1 ? length : turns_at(k + 1) * direction.Magnitude()) : length * (k + 1) / count;
      const double piece_turns = shifted ? turns_at(k + 1) - turns_at(k) : spec.revolutions / count;
      const TopoDS_Edge edge = helix_edge(from, to, piece_turns);
      spine_wire.Add(edge);
      spine_edges.push_back(edge);
    }
    const TopoDS_Wire spine = spine_wire.Wire();
    PipeMode mode;
    mode.kind = PipeMode::Kind::Binormal;
    mode.binormal = axis;
    // The mode with the profile at the start of the path.
    const auto from_start = [&mode](const TopoDS_Wire& path) {
      PipeMode placed = mode;
      TopoDS_Vertex last;
      TopExp::Vertices(path, placed.place, last);
      return placed;
    };
    std::vector<ShapePtr> parts;
    if (overlapping) {
      // Each piece from the profiles moved by the screw motion to its start.
      const double sign = spec.left_handed ? -1.0 : 1.0;
      for (int k = 0; k < count; ++k) {
        const double turns = turns_at(k);
        gp_Trsf turn;
        turn.SetRotation(spec.axis, sign * kTwoPi * turns);
        gp_Trsf rise;
        rise.SetTranslation(gp_Vec(axis) * (spec.pitch * turns));
        const gp_GTrsf screw(rise * turn);
        const TopoDS_Wire piece = BRepBuilderAPI_MakeWire(spine_edges[static_cast<std::size_t>(k)]).Wire();
        const PipeMode placed = from_start(piece);
        for (std::size_t f = 0; f < faces.size(); ++f) {
          const detail::SweepFace& face = faces[f];
          const std::vector<NamedWire>& loops = face_loops[f];
          const ShapePtr outer = detail::pipe_shell(
              moved(loops.front(), screw, false), piece, placed,
              k == 0 ? detail::cap_names(spec.feature, "start", face) : NameList{},
              k == count - 1 ? detail::cap_names(spec.feature, "end", face) : NameList{}, 1.0e-6);
          std::vector<ShapePtr> holes;
          for (std::size_t l = 1; l < loops.size(); ++l) {
            holes.push_back(detail::pipe_shell(moved(loops[l], screw, false), piece, placed, {}, {}, 1.0e-6));
          }
          parts.push_back(detail::with_holes(outer, holes, "the helix"));
        }
      }
      return helix_of(parts);
    }
    // Pieces for all the turns of the longest edge of the spine.
    const bool many_turns = detail::allow_turns(mode, spec.revolutions / count, detail::kHelixFit);
    const PipeMode placed = from_start(spine);
    // A loop swept along the helix. Where many turns of it cannot be swept
    // and one can, the helix's length is what is wrong (mitcad#7887).
    const auto swept = [&](const NamedWire& loop, const NameList& first, const NameList& last) {
      try {
        return detail::pipe_shell(loop, spine, placed, first, last, 1.0e-6);
      } catch (const Cancelled&) {
        throw;
      } catch (const std::exception& error) {
        const std::string text = error.what();
        if (!many_turns || (text != detail::kNotSwept && text != detail::kTooManyTurns)) {
          throw;
        }
      }
      try {
        const TopoDS_Wire turn = BRepBuilderAPI_MakeWire(helix_edge(0.0, direction.Magnitude(), 1.0)).Wire();
        detail::pipe_shell(loop, turn, from_start(turn), {}, {}, 1.0e-6);
      } catch (const Cancelled&) {
        throw;
      } catch (...) {
        throw_if_cancelled();
        throw std::runtime_error(detail::kNotSwept);
      }
      throw std::runtime_error(detail::kHelixTooLong);
    };
    for (std::size_t f = 0; f < faces.size(); ++f) {
      const detail::SweepFace& face = faces[f];
      const std::vector<NamedWire>& loops = face_loops[f];
      const ShapePtr outer = swept(loops.front(), detail::cap_names(spec.feature, "start", face),
                                   detail::cap_names(spec.feature, "end", face));
      std::vector<ShapePtr> holes;
      for (std::size_t l = 1; l < loops.size(); ++l) {
        holes.push_back(swept(loops[l], {}, {}));
      }
      parts.push_back(detail::with_holes(outer, holes, "the helix"));
    }
    return helix_of(parts);
  });
}

} // namespace mitcad::geometry
