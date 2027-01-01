// SPDX-License-Identifier: MIT
#include "bridge/wall_rays.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <exception>
#include <functional>
#include <limits>
#include <memory>
#include <numeric>
#include <stdexcept>
#include <unordered_map>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepGProp_Face.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ElCLib.hxx>
#include <Extrema_GenLocateExtSS.hxx>
#include <Extrema_POnSurf.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Surface.hxx>
#include <IntCurvesFace_Intersector.hxx>
#include <OSD_Parallel.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad_bridge/kernel/wall_rays.h"

namespace mitcad::bridge {
namespace {

constexpr std::uint8_t kPlane = 0;
constexpr std::uint8_t kCurved = 1;
constexpr std::uint8_t kMesh = 2;

constexpr std::uint8_t kWall = 0;
constexpr std::uint8_t kNoWall = 1;
constexpr std::uint8_t kMissed = 2;

// The intersector's tolerance, as the segment crossings' (analysis.cpp).
constexpr double kTolerance = 1e-7;
// A ray leaves nothing nearer than this to its start (mm): the face it
// starts on.
constexpr double kLeast = 1e-6;
// Faces whose normals are within 40 degrees are one surface to the mesh's
// rays too (print_analysis.rs, SMOOTH_COS).
constexpr double kSmooth = 0.766044443118978;
// So many rays are worth a thread.
constexpr std::size_t kRaysPerThread = 256;

struct KnownFace {
  TopoDS_Face face;
  Bnd_Box box;
  std::uint8_t kind = kMesh;
};

// What the rays ask of a face, made when one first does.
struct FaceTools {
  explicit FaceTools(const TopoDS_Face& face)
      : crossings(face, kTolerance), oriented(face), surface(new ShapeAnalysis_Surface(BRep_Tool::Surface(face))) {}

  IntCurvesFace_Intersector crossings;
  BRepGProp_Face oriented;
  Handle(ShapeAnalysis_Surface) surface;
};

// The tools of one thread: OCCT's classifier of a face's wires is not safe to
// ask from two at once.
struct Lane {
  std::unordered_map<std::size_t, std::unique_ptr<FaceTools>> tools;
};

gp_Pnt point_of(const std::array<double, 3>& p) { return gp_Pnt(p[0], p[1], p[2]); }

std::array<double, 3> xyz(const gp_Pnt& p) { return {p.X(), p.Y(), p.Z()}; }

WallRayFound nothing(std::uint8_t state) {
  WallRayFound found{};
  found.state = state;
  return found;
}

// A point of a face with the face's outward unit normal there.
struct OnFace {
  gp_Pnt2d uv;
  gp_Pnt point;
  gp_Vec outward;
};

// The unit normal at `at.uv`, and the point; false where the face has none.
bool set_normal(const FaceTools& tools, OnFace& at) {
  // BRepGProp_Face reverses the normal of a reversed face.
  tools.oriented.Normal(at.uv.X(), at.uv.Y(), at.point, at.outward);
  const double length = at.outward.Magnitude();
  if (!(length > gp::Resolution())) {
    return false;
  }
  at.outward.Divide(length);
  return true;
}

// The point of the face nearest to `beside`; false where that is outside the
// face's boundary (the mesh's chord of a hollow edge) or has no normal.
bool on_face(FaceTools& tools, const gp_Pnt& beside, OnFace& at) {
  at.uv = tools.surface->ValueOfUV(beside, kTolerance);
  return tools.crossings.ClassifyUVPoint(at.uv) != TopAbs_OUT && set_normal(tools, at);
}

// Where a ray leaves.
struct Exit {
  double along = std::numeric_limits<double>::infinity();
  std::size_t face = 0;
  gp_Pnt point;
  gp_Vec outward;
};

} // namespace

struct WallRays::State {
  std::vector<KnownFace> faces;
  bool outside = false;
  bool solid = false;
  // Longer than any ray in the body.
  double whole = 0.0;
  std::vector<std::unique_ptr<Lane>> lanes;

  FaceTools& tools(Lane& lane, std::size_t face) const {
    std::unique_ptr<FaceTools>& kept = lane.tools[face];
    if (!kept) {
      kept = std::make_unique<FaceTools>(faces[face].face);
    }
    return *kept;
  }

  // Takes the first place on `face` where `line` leaves, if that is before
  // `exit`.
  void leave(Lane& lane, std::size_t face, const gp_Lin& line, double length, Exit& exit) const {
    if (faces[face].kind == kMesh || faces[face].box.IsOut(line)) {
      return;
    }
    FaceTools& on = tools(lane, face);
    on.crossings.Perform(line, kLeast, length);
    if (!on.crossings.IsDone()) {
      return;
    }
    for (int i = 1; i <= on.crossings.NbPnt(); ++i) {
      const double along = on.crossings.WParameter(i);
      if (along <= kLeast || along >= exit.along) {
        continue;
      }
      OnFace at;
      at.uv = gp_Pnt2d(on.crossings.UParameter(i), on.crossings.VParameter(i));
      if (!set_normal(on, at)) {
        continue;
      }
      const double leaving = at.outward.Dot(gp_Vec(line.Direction())) * (outside ? -1.0 : 1.0);
      if (leaving <= 1e-9) {
        continue;
      }
      exit.along = along;
      exit.face = face;
      exit.point = on.crossings.Pnt(i);
      exit.outward = at.outward;
    }
  }

  WallRayFound wall(Lane& lane, const WallRayProbe& probe) const {
    OnFace start;
    const gp_Pnt beside = point_of(probe.from);
    const gp_Pnt beyond = point_of(probe.to);
    if (!on_face(tools(lane, probe.face), beside, start)) {
      return nothing(kNoWall);
    }
    const gp_Lin line(start.point, gp_Dir(outside ? start.outward : start.outward.Reversed()));
    const double told = beside.Distance(beyond);
    Exit exit;
    leave(lane, probe.exit, line, told + probe.within + 1.0, exit);
    // Not where the mesh's ray left: another face may be before it, or the
    // ray may miss that face beside its boundary.
    if (!(std::abs(exit.along - told) <= probe.within)) {
      for (std::size_t face = 0; face < faces.size(); ++face) {
        leave(lane, face, line, whole, exit);
      }
    }
    if (!std::isfinite(exit.along)) {
      return nothing(solid && !outside ? kMissed : kNoWall);
    }
    if (exit.face != probe.exit) {
      // Across an edge from where the mesh's ray left (a rim beside the wall)
      // it measures the edge, which the mesh's test for that has not seen.
      OnFace expected;
      if (!on_face(tools(lane, probe.exit), beyond, expected) || expected.outward.Dot(exit.outward) < kSmooth) {
        return nothing(kNoWall);
      }
    }
    WallRayFound found = nothing(kWall);
    found.distance = exit.along;
    found.from = xyz(start.point);
    found.to = xyz(exit.point);
    return found;
  }

  // `uv` in the parameters' range of a face on a periodic surface.
  static gp_Pnt2d in_range(const BRepAdaptor_Surface& surface, gp_Pnt2d uv) {
    if (surface.IsUPeriodic()) {
      const double first = surface.FirstUParameter();
      uv.SetX(ElCLib::InPeriod(uv.X(), first, first + surface.UPeriod()));
    }
    if (surface.IsVPeriodic()) {
      const double first = surface.FirstVParameter();
      uv.SetY(ElCLib::InPeriod(uv.Y(), first, first + surface.VPeriod()));
    }
    return uv;
  }

  WallRayFound narrow(Lane& lane, const WallRayProbe& probe) const {
    FaceTools& one = tools(lane, probe.face);
    FaceTools& other = tools(lane, probe.exit);
    const gp_Pnt from = point_of(probe.from);
    const gp_Pnt to = point_of(probe.to);
    const double told = from.Distance(to);
    const BRepAdaptor_Surface first(faces[probe.face].face);
    const BRepAdaptor_Surface second(faces[probe.exit].face);
    const gp_Pnt2d a = in_range(first, one.surface->ValueOfUV(from, kTolerance));
    const gp_Pnt2d b = in_range(second, other.surface->ValueOfUV(to, kTolerance));
    try {
      const Extrema_GenLocateExtSS nearest(first, second, a.X(), a.Y(), b.X(), b.Y(), 1e-10, 1e-10);
      if (!nearest.IsDone()) {
        return nothing(kNoWall);
      }
      OnFace start;
      double u = 0.0;
      double v = 0.0;
      nearest.PointOnS1().Parameter(u, v);
      start.uv = gp_Pnt2d(u, v);
      nearest.PointOnS2().Parameter(u, v);
      const gp_Pnt end = nearest.PointOnS2().Value();
      if (!set_normal(one, start) || one.crossings.ClassifyUVPoint(start.uv) == TopAbs_OUT ||
          other.crossings.ClassifyUVPoint(gp_Pnt2d(u, v)) == TopAbs_OUT) {
        return nothing(kNoWall);
      }
      // It is a ray along the normal as any other, shorter than the one it
      // was looked for from and beside it. (Where the two surfaces meet, the
      // distance is least too, and 0.)
      const gp_Vec across(start.point, end);
      const double length = across.Magnitude();
      const double along = across.Dot(start.outward) * (outside ? 1.0 : -1.0);
      if (!(length < told) || length < told / 2.0 || length - along > 1e-9 * length ||
          start.point.Distance(from) > probe.within) {
        return nothing(kNoWall);
      }
      WallRayFound found = nothing(kWall);
      found.distance = length;
      found.from = xyz(start.point);
      found.to = xyz(end);
      return found;
    } catch (const Standard_Failure&) {
      return nothing(kNoWall);
    }
  }

  // `work` for each probe, on as many threads as they are worth; the probes
  // of a pair of faces come to one thread, which alone sets those faces up.
  rust::Vec<WallRayFound> each(rust::Slice<const WallRayProbe> probes,
                               const std::function<WallRayFound(Lane&, const WallRayProbe&)>& work) {
    const std::size_t count = probes.size();
    std::vector<std::size_t> order(count);
    std::iota(order.begin(), order.end(), std::size_t{0});
    for (const WallRayProbe& probe : probes) {
      if (probe.face >= faces.size() || probe.exit >= faces.size() || faces[probe.face].kind == kMesh ||
          faces[probe.exit].kind == kMesh) {
        throw std::invalid_argument("a ray of a face without a surface");
      }
    }
    std::stable_sort(order.begin(), order.end(), [&probes](std::size_t a, std::size_t b) {
      return std::make_pair(probes[a].exit, probes[a].face) < std::make_pair(probes[b].exit, probes[b].face);
    });
    const std::size_t threads = std::min<std::size_t>(
        static_cast<std::size_t>(std::max(1, OSD_Parallel::NbLogicalProcessors())), count / kRaysPerThread + 1);
    while (lanes.size() < threads) {
      lanes.push_back(std::make_unique<Lane>());
    }
    std::vector<WallRayFound> found(count);
    std::vector<std::exception_ptr> errors(threads);
    OSD_Parallel::For(
        0, static_cast<int>(threads),
        [&](int thread) {
          const auto t = static_cast<std::size_t>(thread);
          try {
            // (A crash inside OCCT on this thread is an error too.)
            OCC_CATCH_SIGNALS
            for (std::size_t i = t * count / threads; i < (t + 1) * count / threads; ++i) {
              found[order[i]] = work(*lanes[t], probes[order[i]]);
            }
          } catch (...) {
            errors[t] = std::current_exception();
          }
        },
        threads < 2);
    for (const std::exception_ptr& error : errors) {
      if (error) {
        // What a thread left half way is not kept.
        lanes.clear();
        std::rethrow_exception(error);
      }
    }
    rust::Vec<WallRayFound> out;
    out.reserve(count);
    for (const WallRayFound& one : found) {
      out.push_back(one);
    }
    return out;
  }
};

WallRays::WallRays(const geometry::Shape& shape, bool outside) : state_(std::make_unique<State>()) {
  state_->outside = outside;
  state_->solid = TopExp_Explorer(shape.occt(), TopAbs_SOLID).More();
  Bnd_Box all;
  state_->faces.reserve(static_cast<std::size_t>(shape.face_count()));
  for (int i = 0; i < shape.face_count(); ++i) {
    KnownFace known;
    known.face = shape.face(i);
    if (!BRep_Tool::Surface(known.face).IsNull()) {
      known.kind = BRepAdaptor_Surface(known.face, false).GetType() == GeomAbs_Plane ? kPlane : kCurved;
      // From the surface and the edges' curves, not a display mesh
      // (mitcad#4263).
      BRepBndLib::Add(known.face, known.box, false);
      all.Add(known.box);
    }
    state_->faces.push_back(std::move(known));
  }
  state_->whole = all.IsVoid() ? 1.0 : 2.0 * std::sqrt(all.SquareExtent()) + 1.0;
}

WallRays::~WallRays() = default;

rust::Vec<std::uint8_t> WallRays::faces() const {
  rust::Vec<std::uint8_t> out;
  out.reserve(state_->faces.size());
  for (const KnownFace& known : state_->faces) {
    out.push_back(known.kind);
  }
  return out;
}

rust::Vec<WallRayFound> WallRays::walls(rust::Slice<const WallRayProbe> probes) const {
  rust::Vec<WallRayFound> out;
  geometry::run_operation("wall thickness", [&] {
    out = state_->each(probes, [this](Lane& lane, const WallRayProbe& probe) { return state_->wall(lane, probe); });
  });
  return out;
}

rust::Vec<WallRayFound> WallRays::narrowest(rust::Slice<const WallRayProbe> probes) const {
  rust::Vec<WallRayFound> out;
  geometry::run_operation("wall thickness", [&] {
    out = state_->each(probes, [this](Lane& lane, const WallRayProbe& probe) { return state_->narrow(lane, probe); });
  });
  return out;
}

std::unique_ptr<WallRays> wall_rays(const geometry::Shape& shape, bool outside) {
  std::unique_ptr<WallRays> rays;
  geometry::run_operation("wall thickness", [&] { rays = std::make_unique<WallRays>(shape, outside); });
  return rays;
}

} // namespace mitcad::bridge
