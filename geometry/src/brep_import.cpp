// SPDX-License-Identifier: MIT
#include "mitcad/geometry/brep_import.hpp"

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <functional>
#include <limits>
#include <map>
#include <memory>
#include <mutex>
#include <new>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepCheck.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Wire.hxx>
#include <BRepLib.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_TVertex.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ElCLib.hxx>
#include <ElSLib.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Line.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomPlate_BuildPlateSurface.hxx>
#include <GeomPlate_CurveConstraint.hxx>
#include <GeomPlate_MakeApprox.hxx>
#include <GeomPlate_Surface.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BoundedSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_ElementarySurface.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_Line.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_Plane.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeFix.hxx>
#include <ShapeFix_Edge.hxx>
#include <ShapeFix_Face.hxx>
#include <ShapeFix_Shape.hxx>
#include <ShapeFix_Shell.hxx>
#include <ShapeFix_Solid.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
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
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_TShape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Cone.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Elips.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "mitcad/analysis/common.hpp"
#include "blend_surfaces.hpp"
#include "mitcad/geometry/guard.hpp"
#include "util.hpp"

namespace mitcad::brep {
namespace {

constexpr int kCurveLine = 0;
constexpr int kCurveEllipse = 1;
constexpr int kCurveBSpline = 2;
constexpr int kCurveInterpolated = 3;
constexpr int kCurveOnSurface = 4;
constexpr int kCurveUnknown = 5;

constexpr int kSurfacePlane = 0;
constexpr int kSurfaceCone = 1;
constexpr int kSurfaceSphere = 2;
constexpr int kSurfaceTorus = 3;
constexpr int kSurfaceBSpline = 4;
constexpr int kSurfaceExtrusion = 5;
constexpr int kSurfaceRevolution = 6;
constexpr int kSurfaceRuled = 7;
constexpr int kSurfaceArcSweep = 8;
constexpr int kSurfaceRollingBall = 9;
constexpr int kSurfaceOffset = 10;
constexpr int kSurfaceUnknown = 11;
constexpr int kSurfaceVertexBlend = 12;

constexpr double kPi = 3.14159265358979323846;

// Largest tolerance ShapeFix may give to vertices and edges (mm).
constexpr double kMaxTolerance = 0.5;
// Messages kept per body.
constexpr std::size_t kMaxMessages = 30;

// Where a body's build before healing went, for the import's trace
// (mitcad#4954; kept whether the trace is on or not, a clock read per
// geometry list, blend and face): its curves and its surfaces made, the
// rolling-ball blends walked for them (also those made inside another
// surface or curve: a blend's supports, a contact track's surface), and its
// faces' loops walked (walk_face_curves).
struct BuildClock {
  double curves = 0.0;
  double surfaces = 0.0;
  int blends = 0;
  double blend_seconds = 0.0;
  double loops = 0.0;
  // What the walk's projections took (mitcad#6072), and how many of its
  // loop starts were found from the surface's poles.
  ShapeAnalysis_Surface::StepCounts walk;
  int starts_at_poles = 0;
};
thread_local BuildClock build_clock;
// Whether a rolling-ball blend's walk on this thread is being timed: the
// blends made inside it are counted, their time is in its own.
thread_local bool timing_blend = false;

// Adds to `sum` what this thread's projections onto free-form surfaces took
// while it lives (OCCT port patch 6072).
class CountedSteps {
public:
  explicit CountedSteps(ShapeAnalysis_Surface::StepCounts& sum) : m_sum(sum) {}
  CountedSteps(const CountedSteps&) = delete;
  CountedSteps& operator=(const CountedSteps&) = delete;
  ~CountedSteps() {
    const ShapeAnalysis_Surface::StepCounts& now = ShapeAnalysis_Surface::ThreadStepCounts();
    m_sum.Steps += now.Steps - m_start.Steps;
    m_sum.Near += now.Near - m_start.Near;
    m_sum.NearOnKnotLine += now.NearOnKnotLine - m_start.NearOnKnotLine;
    m_sum.Whole += now.Whole - m_start.Whole;
    m_sum.WholeOnKnotLine += now.WholeOnKnotLine - m_start.WholeOnKnotLine;
    m_sum.WholeAfterNewton += now.WholeAfterNewton - m_start.WholeAfterNewton;
  }

private:
  ShapeAnalysis_Surface::StepCounts& m_sum;
  ShapeAnalysis_Surface::StepCounts m_start = ShapeAnalysis_Surface::ThreadStepCounts();
};

double seconds_since(std::chrono::steady_clock::time_point start) {
  return std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
}

// Counts a rolling-ball blend made and, the outermost one, times it.
class BlendTiming {
public:
  BlendTiming() {
    ++build_clock.blends;
    timing_blend = true;
  }
  BlendTiming(const BlendTiming&) = delete;
  BlendTiming& operator=(const BlendTiming&) = delete;
  ~BlendTiming() {
    if (m_outermost) {
      timing_blend = false;
      build_clock.blend_seconds += seconds_since(m_started);
    }
  }

private:
  bool m_outermost = !timing_blend;
  std::chrono::steady_clock::time_point m_started = std::chrono::steady_clock::now();
};

// Sequential reader of one curve's or surface's slice of the data arrays.
class Reader {
public:
  Reader(const Body& body, const Geometry& g)
      : m_ints(body.ints), m_reals(body.reals), m_ip(g.int_offset), m_iend(g.int_offset + g.int_count),
        m_rp(g.real_offset), m_rend(g.real_offset + g.real_count) {
    if (m_iend > m_ints.size() || m_rend > m_reals.size()) {
      throw std::runtime_error("geometry data outside the body's arrays");
    }
  }

  int integer() {
    if (m_ip >= m_iend) {
      throw std::runtime_error("geometry data too short (integers)");
    }
    return m_ints[m_ip++];
  }

  int count(int max = 10'000'000) {
    const int n = integer();
    if (n < 0 || n > max) {
      throw std::runtime_error("bad count in geometry data");
    }
    return n;
  }

  double real() {
    if (m_rp >= m_rend) {
      throw std::runtime_error("geometry data too short (reals)");
    }
    return m_reals[m_rp++];
  }

  gp_Pnt point() {
    const double x = real();
    const double y = real();
    const double z = real();
    return gp_Pnt(x, y, z);
  }

  gp_Dir dir() {
    const gp_Pnt p = point();
    return gp_Dir(p.X(), p.Y(), p.Z());
  }

private:
  const std::vector<std::int32_t>& m_ints;
  const std::vector<double>& m_reals;
  std::size_t m_ip;
  std::size_t m_iend;
  std::size_t m_rp;
  std::size_t m_rend;
};

Handle(Geom_Surface) make_surface(Reader& in, int kind);

// The depth of make_surface calls on this thread (a blend's supports and
// the surfaces of curves on surfaces are made inside), and why the
// outermost one took a rolling-ball blend's stored approximation for its
// surface (mitcad#622; empty when it did not).
thread_local int surface_depth = 0;
thread_local std::string stored_reason;
// For a rolling-ball blend made as another blend's support (by its surface):
// how to make it walked further along its spine, should the blend on it need
// that (mitcad#2929).
thread_local std::unordered_map<const Geom_Surface*, std::pair<Handle(Geom_Surface), std::function<Handle(Geom_Surface)(bool)>>>
    longer_support;

struct SurfaceDepth {
  SurfaceDepth() { ++surface_depth; }
  ~SurfaceDepth() { --surface_depth; }
  SurfaceDepth(const SurfaceDepth&) = delete;
  SurfaceDepth& operator=(const SurfaceDepth&) = delete;
};

// The start of the report message saying that a surface is a blend's
// stored approximation (read by the importers' reports).
constexpr const char* kStoredApproximation = "stored approximation of surface ";

Handle(Geom_Curve) make_curve(Reader& in, int kind) {
  switch (kind) {
  case kCurveLine: {
    const gp_Pnt origin = in.point();
    const gp_Dir dir = in.dir();
    return new Geom_Line(origin, dir);
  }
  case kCurveEllipse: {
    const gp_Pnt center = in.point();
    const gp_Dir normal = in.dir();
    const gp_Dir major_dir = in.dir();
    const double major = in.real();
    const double minor = in.real();
    const gp_Ax2 ax(center, normal, major_dir);
    if (std::abs(major - minor) <= 1e-12 * std::abs(major)) {
      return new Geom_Circle(ax, major);
    }
    return new Geom_Ellipse(ax, major, minor);
  }
  case kCurveBSpline: {
    const int degree = in.integer();
    const int nk = in.count();
    const int np = in.count();
    const bool rational = in.integer() != 0;
    const bool periodic = in.integer() != 0;
    NCollection_Array1<int> mults(1, nk);
    for (int i = 1; i <= nk; ++i) {
      mults(i) = in.integer();
    }
    NCollection_Array1<double> knots(1, nk);
    for (int i = 1; i <= nk; ++i) {
      knots(i) = in.real();
    }
    NCollection_Array1<gp_Pnt> poles(1, np);
    for (int i = 1; i <= np; ++i) {
      poles(i) = in.point();
    }
    Handle(Geom_BSplineCurve) curve;
    if (rational) {
      NCollection_Array1<double> weights(1, np);
      for (int i = 1; i <= np; ++i) {
        weights(i) = in.real();
      }
      curve = new Geom_BSplineCurve(poles, weights, knots, mults, degree);
    } else {
      curve = new Geom_BSplineCurve(poles, knots, mults, degree);
    }
    // Edges may cross the seam of a periodic curve; make the parameter wrap.
    if (periodic && curve->IsClosed()) {
      curve->SetPeriodic();
    }
    return Handle(Geom_Curve)(curve);
  }
  case kCurveInterpolated: {
    const int n = in.count();
    if (n < 2) {
      throw std::runtime_error("interpolated curve needs two points");
    }
    Handle(NCollection_HArray1<double>) params = new NCollection_HArray1<double>(1, n);
    for (int i = 1; i <= n; ++i) {
      params->SetValue(i, in.real());
    }
    Handle(NCollection_HArray1<gp_Pnt>) points = new NCollection_HArray1<gp_Pnt>(1, n);
    for (int i = 1; i <= n; ++i) {
      points->SetValue(i, in.point());
    }
    GeomAPI_Interpolate interpolate(points, params, false, 1e-9);
    interpolate.Perform();
    if (!interpolate.IsDone()) {
      throw std::runtime_error("curve interpolation failed");
    }
    return Handle(Geom_Curve)(interpolate.Curve());
  }
  case kCurveOnSurface: {
    // A surface the builder makes along a curve in its parameters (a
    // rolling-ball blend's contact tracks, mitcad#621).
    const int surface_kind = in.integer();
    const Handle(Geom_Surface) surface = make_surface(in, surface_kind);
    const int degree = in.integer();
    const int nk = in.count();
    const int np = in.count();
    const bool rational = in.integer() != 0;
    NCollection_Array1<int> mults(1, nk);
    for (int i = 1; i <= nk; ++i) {
      mults(i) = in.integer();
    }
    NCollection_Array1<double> knots(1, nk);
    for (int i = 1; i <= nk; ++i) {
      knots(i) = in.real();
    }
    NCollection_Array1<gp_Pnt2d> poles(1, np);
    for (int i = 1; i <= np; ++i) {
      const double u = in.real();
      const double v = in.real();
      poles(i) = gp_Pnt2d(u, v);
    }
    Handle(Geom2d_BSplineCurve) pcurve;
    if (rational) {
      NCollection_Array1<double> weights(1, np);
      for (int i = 1; i <= np; ++i) {
        weights(i) = in.real();
      }
      pcurve = new Geom2d_BSplineCurve(poles, weights, knots, mults, degree);
    } else {
      pcurve = new Geom2d_BSplineCurve(poles, knots, mults, degree);
    }
    return curve_on_surface(surface, pcurve);
  }
  default:
    throw std::runtime_error("unknown curve kind " + std::to_string(kind));
  }
}

// The ruled surface between two B-spline curves with the same knots:
// S(u, v) = (1 - u) from(v) + u to(v), so du x dv is the natural normal.
Handle(Geom_Surface) make_ruled(const Handle(Geom_Curve)& from, const Handle(Geom_Curve)& to) {
  const Handle(Geom_BSplineCurve) a = Handle(Geom_BSplineCurve)::DownCast(from);
  const Handle(Geom_BSplineCurve) b = Handle(Geom_BSplineCurve)::DownCast(to);
  if (a.IsNull() || b.IsNull() || a->IsRational() || b->IsRational() || a->Degree() != b->Degree() ||
      a->NbPoles() != b->NbPoles() || a->NbKnots() != b->NbKnots()) {
    throw std::runtime_error("ruled surface: the curves are not compatible B-splines");
  }
  const int nk = a->NbKnots();
  NCollection_Array1<double> vknots(1, nk);
  NCollection_Array1<int> vmults(1, nk);
  for (int i = 1; i <= nk; ++i) {
    const double ka = a->Knot(i);
    if (a->Multiplicity(i) != b->Multiplicity(i) || std::abs(ka - b->Knot(i)) > 1e-12 * (1.0 + std::abs(ka))) {
      throw std::runtime_error("ruled surface: the curves have different knots");
    }
    vknots(i) = ka;
    vmults(i) = a->Multiplicity(i);
  }
  const int np = a->NbPoles();
  NCollection_Array2<gp_Pnt> poles(1, 2, 1, np);
  for (int i = 1; i <= np; ++i) {
    poles(1, i) = a->Pole(i);
    poles(2, i) = b->Pole(i);
  }
  NCollection_Array1<double> uknots(1, 2);
  uknots(1) = 0.0;
  uknots(2) = 1.0;
  NCollection_Array1<int> umults(1, 2);
  umults(1) = 2;
  umults(2) = 2;
  return new Geom_BSplineSurface(poles, uknots, vknots, umults, vmults, 1, a->Degree());
}

// Circular arcs through the corresponding points of B-spline curves with
// the same knots: rational quadratic in u (one arc per two spans, knots
// spaced evenly in [0, 1]) with the given weights, the curves' degree in v.
Handle(Geom_Surface) make_arc_sweep(const std::vector<Handle(Geom_Curve)>& sections,
                                    const std::vector<double>& weights) {
  const std::size_t n = sections.size();
  if (n < 3 || n % 2 == 0 || weights.size() != n) {
    throw std::runtime_error("arc sweep: an odd number of sections, at least three, each with a weight");
  }
  std::vector<Handle(Geom_BSplineCurve)> curves;
  for (const Handle(Geom_Curve)& c : sections) {
    const Handle(Geom_BSplineCurve) b = Handle(Geom_BSplineCurve)::DownCast(c);
    if (b.IsNull() || b->IsRational()) {
      throw std::runtime_error("arc sweep: a section is not a polynomial B-spline");
    }
    curves.push_back(b);
  }
  const Handle(Geom_BSplineCurve)& first = curves.front();
  const int nk = first->NbKnots();
  const int np = first->NbPoles();
  NCollection_Array1<double> vknots(1, nk);
  NCollection_Array1<int> vmults(1, nk);
  for (int i = 1; i <= nk; ++i) {
    vknots(i) = first->Knot(i);
    vmults(i) = first->Multiplicity(i);
  }
  for (const Handle(Geom_BSplineCurve)& b : curves) {
    if (b->Degree() != first->Degree() || b->NbPoles() != np || b->NbKnots() != nk) {
      throw std::runtime_error("arc sweep: the sections are not compatible B-splines");
    }
    for (int i = 1; i <= nk; ++i) {
      if (b->Multiplicity(i) != vmults(i) || std::abs(b->Knot(i) - vknots(i)) > 1e-12 * (1.0 + std::abs(vknots(i)))) {
        throw std::runtime_error("arc sweep: the sections have different knots");
      }
    }
  }
  const int nu = static_cast<int>(n);
  NCollection_Array2<gp_Pnt> poles(1, nu, 1, np);
  NCollection_Array2<double> pole_weights(1, nu, 1, np);
  for (int i = 1; i <= nu; ++i) {
    for (int j = 1; j <= np; ++j) {
      poles(i, j) = curves[static_cast<std::size_t>(i - 1)]->Pole(j);
      pole_weights(i, j) = weights[static_cast<std::size_t>(i - 1)];
    }
  }
  const int arcs = (nu - 1) / 2;
  NCollection_Array1<double> uknots(1, arcs + 1);
  NCollection_Array1<int> umults(1, arcs + 1);
  for (int k = 0; k <= arcs; ++k) {
    uknots(k + 1) = static_cast<double>(k) / arcs;
    umults(k + 1) = k == 0 || k == arcs ? 3 : 2;
  }
  return new Geom_BSplineSurface(poles, pole_weights, uknots, vknots, umults, vmults, 2, first->Degree());
}

Handle(Geom_Surface) make_surface(Reader& in, int kind) {
  const SurfaceDepth depth;
  switch (kind) {
  case kSurfacePlane: {
    const gp_Pnt origin = in.point();
    const gp_Dir normal = in.dir();
    const gp_Dir u_dir = in.dir();
    return new Geom_Plane(gp_Ax3(origin, normal, u_dir));
  }
  case kSurfaceCone: {
    const gp_Pnt origin = in.point();
    const gp_Dir axis = in.dir();
    const gp_Dir ref = in.dir();
    const double radius = in.real();
    const double half_angle = in.real();
    const gp_Ax3 frame(origin, axis, ref);
    // A cone whose half angle is zero within the angular precision is the
    // cylinder it parametrizes the same way: a file may keep a thread's
    // cylinder as a cone of 1e-13 rad, its apex 1e14 mm away, on which
    // OCCT's intersections with other faces of revolution about its axis
    // lose their curves (mitcad#389).
    if (std::abs(half_angle) <= Precision::Angular()) {
      return new Geom_CylindricalSurface(frame, radius);
    }
    return new Geom_ConicalSurface(frame, half_angle, radius);
  }
  case kSurfaceSphere: {
    const gp_Pnt center = in.point();
    const gp_Dir axis = in.dir();
    const gp_Dir ref = in.dir();
    return new Geom_SphericalSurface(gp_Ax3(center, axis, ref), in.real());
  }
  case kSurfaceTorus: {
    const gp_Pnt center = in.point();
    const gp_Dir axis = in.dir();
    const gp_Dir ref = in.dir();
    const double major = in.real();
    const double minor = in.real();
    return new Geom_ToroidalSurface(gp_Ax3(center, axis, ref), major, minor);
  }
  case kSurfaceBSpline: {
    const int ud = in.integer();
    const int vd = in.integer();
    const int nuk = in.count();
    const int nvk = in.count();
    const int nu = in.count();
    const int nv = in.count();
    const bool rational = in.integer() != 0;
    const bool u_periodic = in.integer() != 0;
    const bool v_periodic = in.integer() != 0;
    NCollection_Array1<int> umults(1, nuk);
    for (int i = 1; i <= nuk; ++i) {
      umults(i) = in.integer();
    }
    NCollection_Array1<int> vmults(1, nvk);
    for (int i = 1; i <= nvk; ++i) {
      vmults(i) = in.integer();
    }
    NCollection_Array1<double> uknots(1, nuk);
    for (int i = 1; i <= nuk; ++i) {
      uknots(i) = in.real();
    }
    NCollection_Array1<double> vknots(1, nvk);
    for (int i = 1; i <= nvk; ++i) {
      vknots(i) = in.real();
    }
    NCollection_Array2<gp_Pnt> poles(1, nu, 1, nv);
    for (int iu = 1; iu <= nu; ++iu) {
      for (int iv = 1; iv <= nv; ++iv) {
        poles(iu, iv) = in.point();
      }
    }
    Handle(Geom_BSplineSurface) surface;
    if (rational) {
      NCollection_Array2<double> weights(1, nu, 1, nv);
      for (int iu = 1; iu <= nu; ++iu) {
        for (int iv = 1; iv <= nv; ++iv) {
          weights(iu, iv) = in.real();
        }
      }
      surface = new Geom_BSplineSurface(poles, weights, uknots, vknots, umults, vmults, ud, vd);
    } else {
      surface = new Geom_BSplineSurface(poles, uknots, vknots, umults, vmults, ud, vd);
    }
    // A face may cross the seam of a periodic surface (it then has an edge
    // on the seam from one side only), also of one the file keeps closed
    // but not periodic (mitcad#499: left unwrapped, its parameter curves
    // past the seam put the face on the surface's extrapolation, of
    // kilometres); make the parameter wrap.
    if (u_periodic && surface->IsUClosed()) {
      surface->SetUPeriodic();
    }
    if (v_periodic && surface->IsVClosed()) {
      surface->SetVPeriodic();
    }
    return Handle(Geom_Surface)(surface);
  }
  case kSurfaceExtrusion: {
    const gp_Dir dir = in.dir();
    const int curve_kind = in.integer();
    return new Geom_SurfaceOfLinearExtrusion(make_curve(in, curve_kind), dir);
  }
  case kSurfaceRevolution: {
    const gp_Pnt origin = in.point();
    const gp_Dir axis = in.dir();
    const int curve_kind = in.integer();
    return new Geom_SurfaceOfRevolution(make_curve(in, curve_kind), gp_Ax1(origin, axis));
  }
  case kSurfaceRuled: {
    const int from_kind = in.integer();
    const Handle(Geom_Curve) from = make_curve(in, from_kind);
    const int to_kind = in.integer();
    const Handle(Geom_Curve) to = make_curve(in, to_kind);
    return make_ruled(from, to);
  }
  case kSurfaceArcSweep: {
    const int n = in.count(1000);
    std::vector<double> weights(static_cast<std::size_t>(n));
    for (double& w : weights) {
      w = in.real();
    }
    std::vector<Handle(Geom_Curve)> sections;
    for (int i = 0; i < n; ++i) {
      const int section_kind = in.integer();
      sections.push_back(make_curve(in, section_kind));
    }
    return make_arc_sweep(sections, weights);
  }
  case kSurfaceRollingBall: {
    // A rolling-ball blend stored without its approximation (mitcad#621).
    const BlendTiming timing;
    const double radius = in.real();
    const double v0 = in.real();
    const double v1 = in.real();
    const double n0 = in.real();
    const double n1 = in.real();
    BlendSupport supports[2];
    for (BlendSupport& support : supports) {
      const bool is_curve = in.integer() != 0;
      const int support_kind = in.integer();
      if (is_curve) {
        support.curve = make_curve(in, support_kind);
      } else {
        support.surface = make_surface(in, support_kind);
      }
    }
    const int spine_kind = in.integer();
    const Handle(Geom_Curve) spine = make_curve(in, spine_kind);
    // The file's approximation, the surface where OCCT cannot walk the ball
    // (mitcad#622: kept where it is too far off the blend); the report says
    // so, for the surface of a face.
    Handle(Geom_Surface) stored;
    if (in.integer() != 0) {
      const int stored_kind = in.integer();
      stored = make_surface(in, stored_kind);
    }
    // As the support of another blend (or the surface of a curve on it), the
    // ball's surface continued past its contacts (mitcad#2929). The other
    // ball may roll on past this blend's face (walks stopped where their
    // contact reached the support blend's end, the ball a step on still
    // touching it): where the blend on it cannot be walked, its support
    // blends are made again walked a quarter of their faces' extent further
    // each way along their spines and it is walked once more. Only then: a
    // support walked further is approximated differently, which turned a
    // working blend on it 0.05 mm off its sections.
    const auto walked = [&](const BlendSupport (&on)[2]) {
      const Handle(Geom_Surface) s = rolling_ball_surface(on[0], on[1], spine, radius, v0, v1, n0, n1);
      return surface_depth > 1 ? continued_past_contacts(s) : s;
    };
    const auto made = [&] {
      Handle(Geom_Surface) s;
      try {
        s = walked(supports);
      } catch (const std::exception&) {
        const std::exception_ptr first_failure = std::current_exception();
        // A quarter further first, then along their whole spines.
        for (const bool whole : {false, true}) {
          BlendSupport longer[2] = {supports[0], supports[1]};
          bool any = false;
          for (BlendSupport& support : longer) {
            const auto found =
                support.surface.IsNull() ? longer_support.end() : longer_support.find(support.surface.get());
            if (found == longer_support.end()) {
              continue;
            }
            try {
              support.surface = found->second.second(whole);
              any = true;
            } catch (const std::exception&) {
              // that support as it was
            }
          }
          if (!any) {
            continue;
          }
          try {
            s = walked(longer);
            break;
          } catch (const std::exception&) {
            // further, or the first failure
          }
        }
        if (s.IsNull()) {
          std::rethrow_exception(first_failure);
        }
      }
      // Round a closed spine (a circle, an ellipse) a support blend is
      // walked over the extent the face on it touches (mitcad#2929: a
      // blend of 5 round an ellipse, the blend of 10 on it rolling on past
      // the 10 degrees between its vertices): further each way too, short
      // of a whole turn (a turn closes the surface).
      const double period = spine->IsPeriodic() ? spine->Period() : 0.0;
      if (surface_depth > 1 && (period <= 0.0 || v1 - v0 < 0.95 * period)) {
        const BlendSupport own[2] = {supports[0], supports[1]};
        longer_support[s.get()] = {s, [own, spine, radius, v0, v1, n0, n1, period](bool whole) {
          if (period > 0.0) {
            const double most = 0.5 * (0.95 * period - (v1 - v0));
            const double more = std::min(most, whole ? most : 0.25 * (n1 - n0));
            return continued_past_contacts(
                rolling_ball_surface(own[0], own[1], spine, radius, v0 - more, v1 + more, n0, n1));
          }
          const double more = whole ? std::numeric_limits<double>::infinity() : 0.25 * (n1 - n0);
          const double w0 = std::min(v0, std::max(spine->FirstParameter(), n0 - more));
          const double w1 = std::max(v1, std::min(spine->LastParameter(), n1 + more));
          return continued_past_contacts(rolling_ball_surface(own[0], own[1], spine, radius, w0, w1, n0, n1));
        }};
      }
      return s;
    };
    if (stored.IsNull()) {
      return made();
    }
    try {
      return made();
    } catch (const std::exception& e) {
      if (surface_depth == 1) {
        stored_reason = e.what();
      }
      return stored;
    }
  }
  case kSurfaceOffset: {
    // An offset surface stored without its approximation
    // (mitcad_private#198): the basis moved along its normal.
    const double distance = in.real();
    const int basis_kind = in.integer();
    const Handle(Geom_Surface) basis = make_surface(in, basis_kind);
    return new Geom_OffsetSurface(basis, distance);
  }
  default:
    throw std::runtime_error("unknown surface kind " + std::to_string(kind));
  }
}

std::string failure_text(const Standard_Failure& e) {
  const char* text = e.what();
  return text != nullptr && *text != '\0' ? std::string("OCCT: ") + text : std::string("OCCT failure");
}

void note(BuildReport& report, std::string message) {
  if (report.messages.size() < kMaxMessages) {
    report.messages.push_back(std::move(message));
  }
}

// Builds geometry objects, recording failures; null handles for those.
// With `needed`, only those it marks.
template <class Handle, class Make>
std::vector<Handle> build_all(const Body& body, const std::vector<Geometry>& items, const char* what, int& failed,
                              BuildReport& report, Make make, const std::vector<bool>* needed = nullptr) {
  std::vector<Handle> out(items.size());
  for (std::size_t i = 0; i < items.size(); ++i) {
    if (needed != nullptr && !(*needed)[i]) {
      continue;
    }
    try {
      Reader in(body, items[i]);
      out[i] = make(in, items[i].kind, i);
    } catch (const Standard_Failure& e) {
      ++failed;
      note(report, std::string(what) + " " + std::to_string(i) + ": " + failure_text(e));
    } catch (const std::exception& e) {
      ++failed;
      note(report, std::string(what) + " " + std::to_string(i) + ": " + e.what());
    }
  }
  return out;
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> map;
  TopExp::MapShapes(shape, type, map);
  return map.Extent();
}

// BRepCheck problems of the shape and its sub-shapes, counted by kind:
// "EDGE: BRepCheck_InvalidSameParameterFlag x2".
std::vector<std::string> check_problems(const BRepCheck_Analyzer& analyzer, const TopoDS_Shape& shape) {
  std::map<std::string, int> counts;
  const std::pair<TopAbs_ShapeEnum, const char*> kinds[] = {
      {TopAbs_VERTEX, "VERTEX"}, {TopAbs_EDGE, "EDGE"},   {TopAbs_WIRE, "WIRE"},
      {TopAbs_FACE, "FACE"},     {TopAbs_SHELL, "SHELL"}, {TopAbs_SOLID, "SOLID"}};
  auto add = [&](const std::string& kind, const NCollection_List<BRepCheck_Status>& statuses) {
    for (const BRepCheck_Status s : statuses) {
      if (s != BRepCheck_NoError) {
        std::ostringstream text;
        BRepCheck::Print(s, text);
        std::string name = text.str();
        name.erase(std::remove(name.begin(), name.end(), '\n'), name.end());
        ++counts[kind + ": " + name];
      }
    }
  };
  // Faces are named with their surface type.
  auto face_kind = [](const TopoDS_Shape& face) {
    static const char* const names[] = {"plane",  "cylinder",   "cone",      "sphere",    "torus",  "bezier",
                                        "bspline", "revolution", "extrusion", "offset",    "other"};
    const int type = static_cast<int>(BRepAdaptor_Surface(TopoDS::Face(face), false).GetType());
    return std::string("FACE (") + (type >= 0 && type < 11 ? names[type] : "?") + ")";
  };
  for (const auto& [type, kind] : kinds) {
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> map;
    TopExp::MapShapes(shape, type, map);
    for (int i = 1; i <= map.Extent(); ++i) {
      const Handle(BRepCheck_Result)& result = analyzer.Result(map(i));
      if (result.IsNull()) {
        continue;
      }
      const std::string name = type == TopAbs_FACE ? face_kind(map(i)) : std::string(kind);
      add(name, result->Status());
      for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
        const TopoDS_Shape& context = result->ContextualShape();
        add(context.ShapeType() == TopAbs_FACE ? name + " on " + face_kind(context) : name, result->StatusOnShape());
      }
    }
  }
  std::vector<std::string> out;
  for (const auto& [name, n] : counts) {
    out.push_back(name + " x" + std::to_string(n));
  }
  return out;
}

// Edges on circles and ellipses are kept inside the curve's period
// [0, 2 pi]: BRepCheck clips pcurves to it when it looks for intersecting
// wires, so that an edge at negative parameters seemed to cross other
// wires. The range is shifted by whole periods; when the edge then crosses
// the seam, a circle is turned to start at the edge, an ellipse by half a
// turn (its axes must stay). Returns the curve to use (a copy if turned).
Handle(Geom_Curve) normalize_conic(const Handle(Geom_Curve)& curve, double& t0, double& t1) {
  const double period = 2.0 * kPi;
  constexpr double eps = 1e-9;
  const Handle(Geom_Circle) circle = Handle(Geom_Circle)::DownCast(curve);
  const Handle(Geom_Ellipse) ellipse = Handle(Geom_Ellipse)::DownCast(curve);
  if (circle.IsNull() && ellipse.IsNull()) {
    return curve;
  }
  const double shift = std::floor((t0 + eps) / period) * period;
  t0 -= shift;
  t1 -= shift;
  if (t1 <= period + eps) {
    return curve;
  }
  if (!circle.IsNull()) {
    gp_Circ c = circle->Circ();
    c.Rotate(c.Axis(), t0);
    t1 -= t0;
    t0 = 0.0;
    return new Geom_Circle(c);
  }
  if (t0 >= kPi - eps) {
    gp_Elips e = ellipse->Elips();
    e.Rotate(e.Axis(), kPi);
    t0 -= kPi;
    t1 -= kPi;
    return new Geom_Ellipse(e);
  }
  return curve;
}

// The parameter v of a cone's apex, a sphere's pole or a pole of a torus or
// a surface of revolution at `p`, if `p` is one (within `tol`).
bool singular_v(const Handle(Geom_Surface)& surface, const gp_Pnt& p, double tol, double& v) {
  if (const Handle(Geom_ConicalSurface) cone = Handle(Geom_ConicalSurface)::DownCast(surface); !cone.IsNull()) {
    const gp_Cone c = cone->Cone();
    v = -c.RefRadius() / std::sin(c.SemiAngle());
    return c.Apex().Distance(p) <= tol;
  }
  if (const Handle(Geom_SphericalSurface) sphere = Handle(Geom_SphericalSurface)::DownCast(surface);
      !sphere.IsNull()) {
    const gp_Sphere s = sphere->Sphere();
    double u = 0.0;
    ElSLib::Parameters(s, p, u, v);
    v = v >= 0.0 ? kPi / 2 : -kPi / 2;
    return ElSLib::Value(0.0, v, s).Distance(p) <= tol;
  }
  // A pole of a torus whose minor radius is larger than its major one: where
  // its meridian circle meets the axis.
  if (const Handle(Geom_ToroidalSurface) torus = Handle(Geom_ToroidalSurface)::DownCast(surface);
      !torus.IsNull()) {
    const gp_Torus t = torus->Torus();
    if (t.MinorRadius() <= t.MajorRadius() || gp_Lin(t.Axis()).Distance(p) > tol) {
      return false;
    }
    const double height = gp_Vec(t.Location(), p).Dot(gp_Vec(t.Axis().Direction()));
    v = std::atan2(height, -t.MajorRadius());
    return ElSLib::Value(0.0, v, t).Distance(p) <= tol;
  }
  // A pole of a surface of revolution (of a lemon torus): where its
  // meridian meets the axis.
  if (const Handle(Geom_SurfaceOfRevolution) revolution = Handle(Geom_SurfaceOfRevolution)::DownCast(surface);
      !revolution.IsNull()) {
    if (gp_Lin(revolution->Axis()).Distance(p) > tol) {
      return false;
    }
    GeomAPI_ProjectPointOnCurve projection(p, revolution->BasisCurve());
    if (projection.NbPoints() == 0 || projection.LowerDistance() > tol) {
      return false;
    }
    v = projection.LowerDistanceParameter();
    return true;
  }
  return false;
}

// The copy of a pole's parameter v of a surface of revolution or a torus,
// periodic in v, that a face at v_face reaches along its meridian (u = 0)
// without crossing the axis: the one below v_face or the one above it.
double pole_beyond(const Handle(Geom_Surface)& surface, double v, double v_face) {
  gp_Ax1 axis_of;
  if (const Handle(Geom_SurfaceOfRevolution) revolution = Handle(Geom_SurfaceOfRevolution)::DownCast(surface);
      !revolution.IsNull()) {
    axis_of = revolution->Axis();
  } else if (const Handle(Geom_ToroidalSurface) torus = Handle(Geom_ToroidalSurface)::DownCast(surface);
             !torus.IsNull()) {
    axis_of = torus->Torus().Axis();
  } else {
    return v;
  }
  const double period = surface->VPeriod();
  const double below = v + std::floor((v_face - v) / period) * period;
  const gp_Lin axis(axis_of);
  // The side of the axis a meridian point is on, in the meridian's plane.
  const auto side = [&](double t) {
    const gp_Pnt p = surface->Value(0.0, t);
    const gp_Pnt foot = ElCLib::Value(ElCLib::Parameter(axis, p), axis);
    return gp_Vec(foot, p);
  };
  const gp_Vec face_side = side(v_face);
  return side(0.5 * (below + v_face)).Dot(face_side) > 0.0 ? below : below + period;
}

// The distance of p from a curve over [v0, v1] and the curve's parameter
// there: its nearest foot, or an end where that is nearer (a point beyond
// an end has no foot on the curve).
double on_line(const Handle(Geom_Curve)& line, const gp_Pnt& p, double v0, double v1, double& v) {
  double best = line->Value(v0).Distance(p);
  v = v0;
  if (const double d = line->Value(v1).Distance(p); d < best) {
    best = d;
    v = v1;
  }
  GeomAPI_ProjectPointOnCurve foot(p, line, v0, v1);
  if (foot.NbPoints() > 0 && foot.LowerDistance() < best) {
    best = foot.LowerDistance();
    v = foot.LowerDistanceParameter();
  }
  return best;
}

// The edges of a face on a walked rolling-ball surface (a B-spline whose
// iso lines at its first and last u are the ball's contacts with its two
// supports) that run along one of those iso lines, within the import's
// tolerance at every one of 33 points: that line's parameter curve, the
// edge's points' places along it found on the line itself. Where a blend
// narrows to micrometres (an edge running into a floor tangentially), the
// projection of its edges onto the surface is ill-conditioned, their
// curves crossed and healing split the face (mitcad#2929); along the iso
// line the place is not. Edges with a curve on the face already are left.
void contact_iso_curves(const TopoDS_Face& face, const Handle(Geom_Surface)& surface,
                        const std::vector<TopoDS_Edge>& edges, double tol) {
  const Handle(Geom_BSplineSurface) spline = Handle(Geom_BSplineSurface)::DownCast(surface);
  if (spline.IsNull()) {
    return;
  }
  constexpr double kWithin = 0.01;
  constexpr int kSteps = 32;
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  spline->Bounds(u0, u1, v0, v1);
  const double at[2] = {u0, u1};
  const Handle(Geom_Curve) lines[2] = {spline->UIso(u0), spline->UIso(u1)};
  BRep_Builder builder;
  for (const TopoDS_Edge& edge : edges) {
    double a = 0.0;
    double b = 0.0;
    if (BRep_Tool::Degenerated(edge) || !BRep_Tool::CurveOnSurface(edge, face, a, b).IsNull()) {
      continue;
    }
    const Handle(Geom_Curve) curve = BRep_Tool::Curve(edge, a, b);
    if (curve.IsNull() || !(b > a)) {
      continue;
    }
    // The line nearer the edge's middle first.
    int order[2] = {0, 1};
    {
      const gp_Pnt middle = curve->Value(0.5 * (a + b));
      double v = 0.0;
      if (on_line(lines[1], middle, v0, v1, v) < on_line(lines[0], middle, v0, v1, v)) {
        order[0] = 1;
        order[1] = 0;
      }
    }
    for (const int k : order) {
      const Handle(NCollection_HArray1<gp_Pnt2d>) points = new NCollection_HArray1<gp_Pnt2d>(1, kSteps + 1);
      const Handle(NCollection_HArray1<double>) params = new NCollection_HArray1<double>(1, kSteps + 1);
      bool along = true;
      for (int i = 0; i <= kSteps && along; ++i) {
        const double t = a + (b - a) * i / kSteps;
        double v = 0.0;
        if (on_line(lines[k], curve->Value(t), v0, v1, v) > kWithin) {
          along = false;
          break;
        }
        points->SetValue(i + 1, gp_Pnt2d(at[k], v));
        params->SetValue(i + 1, t);
      }
      if (!along) {
        continue;
      }
      Geom2dAPI_Interpolate fit(points, params, false, 1e-12);
      fit.Perform();
      if (!fit.IsDone()) {
        continue;
      }
      builder.UpdateEdge(edge, fit.Curve(), face, tol);
      builder.Range(edge, face, a, b);
      // Healing makes the edge's tolerance hold the curves' distance.
      builder.SameParameter(edge, false);
      builder.SameRange(edge, false);
      break;
    }
  }
}

// A degenerated edge closing the face at a singular point of its surface:
// its pcurve runs along the full u period at that v, so that the face (on
// the side of v_face) lies on its left.
TopoDS_Edge singular_edge(const TopoDS_Face& face, const TopoDS_Vertex& vertex, double v, double v_face,
                          double tol) {
  BRep_Builder builder;
  TopoDS_Edge edge;
  builder.MakeEdge(edge);
  builder.Add(edge, vertex.Oriented(TopAbs_FORWARD));
  builder.Add(edge, vertex.Oriented(TopAbs_REVERSED));
  const bool above = v > v_face;
  const Handle(Geom2d_Line) line =
      new Geom2d_Line(gp_Pnt2d(above ? 2.0 * kPi : 0.0, v), gp_Dir2d(above ? -1.0 : 1.0, 0.0));
  builder.UpdateEdge(edge, line, face, tol);
  builder.Range(edge, 0.0, 2.0 * kPi);
  builder.Degenerated(edge, true);
  return edge;
}

// A side of a B-spline surface's parameter domain that is one point, the
// point `p` (its ends and its middle within `tol` of it): the tip of a dome
// or a spindle stored as a B-spline. `constant_u`: the side is a line of
// constant u (`at`) along v over [lo, hi], else of constant v along u.
struct CollapsedSide {
  bool constant_u = false;
  double at = 0.0;
  double lo = 0.0;
  double hi = 0.0;
};

bool collapsed_side(const Handle(Geom_Surface)& surface, const gp_Pnt& p, double tol, CollapsedSide& side) {
  const Handle(Geom_BSplineSurface) spline = Handle(Geom_BSplineSurface)::DownCast(surface);
  if (spline.IsNull()) {
    return false;
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  spline->Bounds(u0, u1, v0, v1);
  const auto at_p = [&](double u, double v) { return spline->Value(u, v).Distance(p) <= tol; };
  for (const double u : {u0, u1}) {
    if (at_p(u, v0) && at_p(u, 0.5 * (v0 + v1)) && at_p(u, v1)) {
      side = {true, u, v0, v1};
      return true;
    }
  }
  for (const double v : {v0, v1}) {
    if (at_p(u0, v) && at_p(0.5 * (u0 + u1), v) && at_p(u1, v)) {
      side = {false, v, u0, u1};
      return true;
    }
  }
  return false;
}

// A degenerated edge closing the face along a side of its surface that is
// one point: its pcurve runs along the whole side, so that the face (on the
// side of `at_face`, its parameter across the side) lies on its left.
TopoDS_Edge collapsed_side_edge(const TopoDS_Face& face, const TopoDS_Vertex& vertex, const CollapsedSide& side,
                                double at_face, double tol) {
  BRep_Builder builder;
  TopoDS_Edge edge;
  builder.MakeEdge(edge);
  builder.Add(edge, vertex.Oriented(TopAbs_FORWARD));
  builder.Add(edge, vertex.Oriented(TopAbs_REVERSED));
  const bool beyond = side.at > at_face;
  // Along +v the face's side is -u on the left; along -u it is -v.
  Handle(Geom2d_Line) line;
  if (side.constant_u) {
    line = beyond ? new Geom2d_Line(gp_Pnt2d(side.at, side.lo), gp_Dir2d(0.0, 1.0))
                  : new Geom2d_Line(gp_Pnt2d(side.at, side.hi), gp_Dir2d(0.0, -1.0));
  } else {
    line = beyond ? new Geom2d_Line(gp_Pnt2d(side.hi, side.at), gp_Dir2d(-1.0, 0.0))
                  : new Geom2d_Line(gp_Pnt2d(side.lo, side.at), gp_Dir2d(1.0, 0.0));
  }
  builder.UpdateEdge(edge, line, face, tol);
  builder.Range(edge, 0.0, side.hi - side.lo);
  builder.Degenerated(edge, true);
  return edge;
}

// The edges' curves on faces whose surfaces healing searches as a whole
// (mitcad#4954). The stored bodies keep an edge's curve in a face's
// parameters for a tolerant edge alone, so healing projects every edge onto
// each face it bounds that is not a plane. On a cylinder, cone, sphere or
// torus that is a formula per point; on a B-spline, Bezier, extruded or
// offset surface healing starts each edge's projection at a point found by
// a search of a grid over the whole surface (one per edge end, the grid of
// a B-spline surface of hundreds of spans holding tens of thousands of
// points), and only then steps along the edge from point to point. Here
// the face's loops are walked instead, edge after edge: the walk starts
// once per loop with a search and continues from the parameters where the
// previous edge ended, each point found from its neighbour's (healing's own
// step, ShapeAnalysis_Surface::NextValueOfUV, which looks near the point
// before where Newton is not tried or fails, OCCT port patch 6072), at as
// many points as healing takes (ShapeConstruct_ProjectCurveOnSurface: 23, more on a curve
// of many spans), and a curve through them is given to the edge where it
// stays on its points' curve between them within the build's tolerance.
// Edges the walk cannot follow (off the surface, the curve between the
// points straying) are left to healing, as are faces on closed or periodic
// surfaces and on surfaces with singular points, whose seams and poles
// healing's projection treats itself.

// Points along an edge's curve, as healing's projection takes them: 23, or
// more on a B-spline of many spans (each span degree + 1), in steps of 22.
int walk_samples(const Handle(Geom_Curve)& curve, double first, double last) {
  constexpr int kControl = 23;
  int count = kControl;
  Handle(Geom_BSplineCurve) spline = Handle(Geom_BSplineCurve)::DownCast(curve);
  if (spline.IsNull()) {
    const Handle(Geom_TrimmedCurve) trimmed = Handle(Geom_TrimmedCurve)::DownCast(curve);
    if (!trimmed.IsNull()) {
      spline = Handle(Geom_BSplineCurve)::DownCast(trimmed->BasisCurve());
    }
  }
  if (!spline.IsNull()) {
    int spans = 0;
    for (int i = 1; i < spline->NbKnots(); ++i) {
      if (spline->Knot(i + 1) > first && spline->Knot(i) < last) {
        ++spans;
      }
    }
    const int needed = spans * (spline->Degree() + 1);
    while (count < needed && count < 4000) {
      count += kControl - 1;
    }
  }
  return count;
}

// The parameters on the surface of a loop's first point: down to the
// surface from the poles nearest to it (a B-spline's pole lies near the
// surface at its Greville abscissae; reading the poles costs a small part of
// the search of a grid of the whole surface, mitcad#6072), taken where that
// ends within `within` of the point; else by the search of the whole surface.
gp_Pnt2d start_on_surface(const Handle(ShapeAnalysis_Surface)& surface, const gp_Pnt& p, double tol, double within,
                          double& gap) {
  const Handle(Geom_BSplineSurface) spline = Handle(Geom_BSplineSurface)::DownCast(surface->Surface());
  if (!spline.IsNull() && !spline->IsUPeriodic() && !spline->IsVPeriodic()) {
    constexpr std::size_t kStarts = 4;
    std::array<double, kStarts> square{};
    square.fill(std::numeric_limits<double>::infinity());
    std::array<std::pair<int, int>, kStarts> nearest{};
    for (int i = 1; i <= spline->NbUPoles(); ++i) {
      for (int j = 1; j <= spline->NbVPoles(); ++j) {
        double d = spline->Pole(i, j).SquareDistance(p);
        std::pair<int, int> pole{i, j};
        for (std::size_t k = 0; k < kStarts; ++k) {
          if (d < square[k]) {
            std::swap(d, square[k]);
            std::swap(pole, nearest[k]);
          }
        }
      }
    }
    const auto greville = [](const NCollection_Array1<double>& knots, int degree, int pole) {
      double sum = 0.0;
      for (int k = 1; k <= degree; ++k) {
        sum += knots.Value(knots.Lower() + pole - 1 + k);
      }
      return sum / degree;
    };
    const NCollection_Array1<double>& u_knots = spline->UKnotSequence();
    const NCollection_Array1<double>& v_knots = spline->VKnotSequence();
    gp_Pnt2d best;
    double found = std::numeric_limits<double>::infinity();
    for (std::size_t k = 0; k < kStarts && found > tol && std::isfinite(square[k]); ++k) {
      const gp_Pnt2d from(greville(u_knots, spline->UDegree(), nearest[k].first),
                          greville(v_knots, spline->VDegree(), nearest[k].second));
      gp_Pnt2d uv;
      const double d = surface->NearValueOfUV(from, p, tol, uv);
      if (d < found) {
        found = d;
        best = uv;
      }
    }
    if (found <= within) {
      ++build_clock.starts_at_poles;
      gap = found;
      return best;
    }
  }
  const gp_Pnt2d uv = surface->ValueOfUV(p, tol);
  gap = surface->Gap();
  return uv;
}

// The curve on the face of an edge whose 3D curve runs from `start` (its
// parameters on the surface where the walk arrives at the edge's first
// point in the loop, or none) along the loop; `end`: set to where it ends
// in the loop. Null where the walk cannot follow the edge.
Handle(Geom2d_Curve) walked_curve(const TopoDS_Edge& edge, const Handle(ShapeAnalysis_Surface)& surface,
                                  const gp_Pnt2d* start, double tol, gp_Pnt2d& end, bool& ended) {
  ended = false;
  double first = 0.0;
  double last = 0.0;
  const Handle(Geom_Curve) curve = BRep_Tool::Curve(edge, first, last);
  if (curve.IsNull() || !(last > first)) {
    return nullptr;
  }
  // How far a point may lie off the surface (a tolerant edge's curve is
  // another face's), and how far the curve through the points may stray
  // from their curve on the surface between them.
  const double off = std::max(2.0 * BRep_Tool::Tolerance(edge), 10.0 * tol);
  const double stray = tol;
  const bool forward = edge.Orientation() != TopAbs_REVERSED;
  const int n = walk_samples(curve, first, last);
  // The points' curve parameters and their parameters on the surface,
  // walked in the loop's direction.
  std::vector<std::pair<double, gp_Pnt2d>> points(static_cast<std::size_t>(n));
  for (int i = 0; i < n; ++i) {
    points[static_cast<std::size_t>(i)].first = i == n - 1 ? last : first + (last - first) * i / (n - 1);
  }
  double gap = tol;
  // A point found near the one before is taken within a distance the walk's
  // points have anyway: ten times the tolerance, or twice the point
  // before's, at most `off`. The whole surface is searched only where there
  // is none (mitcad#6072).
  const auto taken_within = [off, tol](double before) { return std::min(off, std::max(10.0 * tol, 2.0 * before)); };
  double widest = 0.0;
  for (std::size_t k = 0; k < points.size(); ++k) {
    const std::size_t i = forward ? k : points.size() - 1 - k;
    const gp_Pnt p = curve->Value(points[i].first);
    if (k == 0 && start == nullptr) {
      points[i].second = start_on_surface(surface, p, tol, 10.0 * tol, gap);
    } else {
      const gp_Pnt2d before = k == 0 ? *start : points[forward ? i - 1 : i + 1].second;
      points[i].second = surface->NextValueOfUV(before, p, tol, Precision::Confusion() + 1000.0 * gap,
                                                taken_within(gap));
      gap = surface->Gap();
    }
    // (Negative: not found.)
    if (!(gap >= 0.0 && gap <= off)) {
      return nullptr;
    }
    widest = std::max(widest, gap);
  }
  end = (forward ? points.back() : points.front()).second;
  ended = true;
  // The curve through the points, checked at the middle of each interval
  // against that middle's own parameters on the surface (found from the
  // interval's start); where it strays, the interval's middle becomes a
  // point too (three rounds at most).
  const Handle(Geom_Surface)& s = surface->Surface();
  for (int round = 0; round < 4; ++round) {
    const int count = static_cast<int>(points.size());
    Handle(NCollection_HArray1<gp_Pnt2d>) uv = new NCollection_HArray1<gp_Pnt2d>(1, count);
    Handle(NCollection_HArray1<double>) at = new NCollection_HArray1<double>(1, count);
    for (int i = 0; i < count; ++i) {
      uv->SetValue(i + 1, points[static_cast<std::size_t>(i)].second);
      at->SetValue(i + 1, points[static_cast<std::size_t>(i)].first);
    }
    Geom2dAPI_Interpolate interpolate(uv, at, false, 1e-12);
    interpolate.Perform();
    if (!interpolate.IsDone()) {
      return nullptr;
    }
    const Handle(Geom2d_BSplineCurve) result = interpolate.Curve();
    std::vector<std::pair<double, gp_Pnt2d>> more;
    for (std::size_t i = 0; i + 1 < points.size(); ++i) {
      const double t = 0.5 * (points[i].first + points[i + 1].first);
      const gp_Pnt2d foot =
          surface->NextValueOfUV(points[i].second, curve->Value(t), tol, Precision::Confusion() + 1000.0 * off,
                                 taken_within(widest));
      if (!(surface->Gap() >= 0.0 && surface->Gap() <= off)) {
        return nullptr;
      }
      const gp_Pnt2d q = result->Value(t);
      if (!(s->Value(q.X(), q.Y()).Distance(s->Value(foot.X(), foot.Y())) <= stray)) {
        more.emplace_back(t, foot);
      }
    }
    if (more.empty()) {
      return Handle(Geom2d_Curve)(result);
    }
    if (round == 3 || points.size() + more.size() > 8000) {
      return nullptr;
    }
    points.insert(points.end(), more.begin(), more.end());
    std::sort(points.begin(), points.end(), [](const std::pair<double, gp_Pnt2d>& x,
                                               const std::pair<double, gp_Pnt2d>& y) { return x.first < y.first; });
  }
  return nullptr;
}

} // namespace

// The curves the walk gave the edges of faces, by the faces' content
// (mitcad#6072): a body built again (healed again another way, or the copy
// of it a part's feature history starts from) takes them where its face is
// the same, instead of walking it again.
struct WalkedFaces {
  // The two 64-bit hashes of a face's data and of its edges as built.
  using Key = std::array<std::uint64_t, 2>;
  // What the walk gave the edges of a face's wires, in their order (null
  // where it gave none).
  using Curves = std::vector<Handle(Geom2d_Curve)>;

  std::optional<Curves> find(const Key& key) const {
    const std::lock_guard<std::mutex> lock(m_mutex);
    const auto at = m_faces.find(key);
    return at == m_faces.end() ? std::nullopt : std::optional<Curves>(at->second);
  }

  void keep(const Key& key, Curves curves) {
    const std::lock_guard<std::mutex> lock(m_mutex);
    m_faces.emplace(key, std::move(curves));
  }

private:
  mutable std::mutex m_mutex;
  std::map<Key, Curves> m_faces;
};

std::shared_ptr<WalkedFaces> walked_faces() { return std::make_shared<WalkedFaces>(); }

namespace {

// The keys of the body's faces by their data (reuse::body_keys, below);
// none where a face's data refers to parts that are not there.
std::vector<std::optional<WalkedFaces::Key>> stored_face_keys(const Body& body);

// The face's key in WalkedFaces: its data's, the tolerance walked with, and
// its edges as they were built (their ranges, tolerances and directions,
// whether they have a curve on the face already, and points along them), so
// that a face whose edges its neighbours changed is walked for itself.
WalkedFaces::Key walked_key(const WalkedFaces::Key& stored, const TopoDS_Face& face, double tol) {
  WalkedFaces::Key key = stored;
  const auto add = [&key](double value) {
    std::uint64_t bits = 0;
    if (value != 0.0) {
      std::memcpy(&bits, &value, sizeof bits);
    }
    for (std::size_t k = 0; k < key.size(); ++k) {
      std::uint64_t x = (key[k] ^ bits) + 0x9e3779b97f4a7c15ULL * (k + 1);
      x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9ULL;
      x = (x ^ (x >> 27)) * 0x94d049bb133111ebULL;
      key[k] = x ^ (x >> 31);
    }
  };
  const auto add_point = [&add](const gp_Pnt& p) {
    add(p.X());
    add(p.Y());
    add(p.Z());
  };
  add(tol);
  for (TopoDS_Iterator w(face); w.More(); w.Next()) {
    add(-1.0);
    for (TopoDS_Iterator e(w.Value()); e.More(); e.Next()) {
      if (e.Value().ShapeType() != TopAbs_EDGE) {
        continue;
      }
      const TopoDS_Edge& edge = TopoDS::Edge(e.Value());
      add(edge.Orientation() == TopAbs_REVERSED ? 2.0 : 1.0);
      add(BRep_Tool::Degenerated(edge) ? 2.0 : 1.0);
      add(BRep_Tool::Tolerance(edge));
      double first = 0.0;
      double last = 0.0;
      const Handle(Geom_Curve) curve = BRep_Tool::Curve(edge, first, last);
      add(first);
      add(last);
      if (!curve.IsNull() && last > first && std::isfinite(first) && std::isfinite(last)) {
        constexpr int kPoints = 9;
        for (int i = 0; i < kPoints; ++i) {
          add_point(curve->Value(first + (last - first) * i / (kPoints - 1)));
        }
      }
      double a = 0.0;
      double b = 0.0;
      const Handle(Geom2d_Curve) known = BRep_Tool::CurveOnSurface(edge, face, a, b);
      add(known.IsNull() ? 1.0 : 2.0);
      if (!known.IsNull()) {
        for (const double t : {a, b}) {
          const gp_Pnt2d q = known->Value(t);
          add(q.X());
          add(q.Y());
        }
      }
    }
  }
  return key;
}

// The curves on the face of its wires' edges, in their order: of those that
// had none before the walk (`had`), copies; null for the others.
WalkedFaces::Curves curves_given(const TopoDS_Face& face, const std::vector<bool>& had) {
  WalkedFaces::Curves curves;
  std::size_t index = 0;
  for (TopoDS_Iterator w(face); w.More(); w.Next()) {
    for (TopoDS_Iterator e(w.Value()); e.More(); e.Next()) {
      Handle(Geom2d_Curve) copy;
      if (e.Value().ShapeType() == TopAbs_EDGE && index < had.size() && !had[index]) {
        double a = 0.0;
        double b = 0.0;
        const Handle(Geom2d_Curve) curve = BRep_Tool::CurveOnSurface(TopoDS::Edge(e.Value()), face, a, b);
        if (!curve.IsNull()) {
          copy = Handle(Geom2d_Curve)::DownCast(curve->Copy());
        }
      }
      curves.push_back(copy);
      ++index;
    }
  }
  return curves;
}

// Whether each edge of the face's wires, in their order, has a curve on it.
std::vector<bool> edges_with_curves(const TopoDS_Face& face) {
  std::vector<bool> with;
  for (TopoDS_Iterator w(face); w.More(); w.Next()) {
    for (TopoDS_Iterator e(w.Value()); e.More(); e.Next()) {
      double a = 0.0;
      double b = 0.0;
      with.push_back(e.Value().ShapeType() == TopAbs_EDGE &&
                     !BRep_Tool::CurveOnSurface(TopoDS::Edge(e.Value()), face, a, b).IsNull());
    }
  }
  return with;
}

// Gives the edges of the face's wires the curves of `curves`, copies;
// returns how many.
int give_curves(const TopoDS_Face& face, const WalkedFaces::Curves& curves) {
  BRep_Builder builder;
  int given = 0;
  std::size_t index = 0;
  for (TopoDS_Iterator w(face); w.More(); w.Next()) {
    for (TopoDS_Iterator e(w.Value()); e.More() && index < curves.size(); e.Next(), ++index) {
      if (!curves[index].IsNull()) {
        builder.UpdateEdge(TopoDS::Edge(e.Value()), Handle(Geom2d_Curve)::DownCast(curves[index]->Copy()), face, 0.0);
        ++given;
      }
    }
  }
  return given;
}

// Whether the walk may give the edges of a face on the surface their curves
// on it (above); closed within the tolerance and singular ones it finds out.
bool walkable(const Handle(Geom_Surface)& surface) {
  const GeomAbs_SurfaceType type = GeomAdaptor_Surface(surface).GetType();
  if (type != GeomAbs_BSplineSurface && type != GeomAbs_BezierSurface && type != GeomAbs_SurfaceOfExtrusion &&
      type != GeomAbs_OffsetSurface) {
    return false;
  }
  return !surface->IsUPeriodic() && !surface->IsVPeriodic() && !surface->IsUClosed() && !surface->IsVClosed();
}

// Gives the edges of the (forward) face on `surface`, a walkable one, that
// have no curve on it their curves on it, walking its loops (above);
// returns how many.
int walk_face_curves(const TopoDS_Face& face, const Handle(Geom_Surface)& surface, double tol) {
  int given = 0;
  try {
    const Handle(ShapeAnalysis_Surface) analysis = new ShapeAnalysis_Surface(surface);
    if (analysis->IsUClosed(tol) || analysis->IsVClosed(tol) || analysis->NbSingularities(tol) > 0) {
      return 0;
    }
    BRep_Builder builder;
    for (TopoDS_Iterator w(face); w.More(); w.Next()) {
      if (w.Value().ShapeType() != TopAbs_WIRE) {
        continue;
      }
      std::vector<TopoDS_Edge> edges;
      for (TopoDS_Iterator e(w.Value()); e.More(); e.Next()) {
        if (e.Value().ShapeType() == TopAbs_EDGE) {
          edges.push_back(TopoDS::Edge(e.Value()));
        }
      }
      // A loop running along an edge twice (a seam, a slit) is healing's.
      bool twice = false;
      for (std::size_t a = 0; a < edges.size() && !twice; ++a) {
        for (std::size_t b = a + 1; b < edges.size() && !twice; ++b) {
          twice = edges[a].IsSame(edges[b]);
        }
      }
      if (twice) {
        continue;
      }
      bool at = false;
      gp_Pnt2d where;
      for (const TopoDS_Edge& edge : edges) {
        if (BRep_Tool::Degenerated(edge)) {
          at = false;
          continue;
        }
        const bool forward = edge.Orientation() != TopAbs_REVERSED;
        double a = 0.0;
        double b = 0.0;
        const Handle(Geom2d_Curve) known = BRep_Tool::CurveOnSurface(edge, face, a, b);
        if (!known.IsNull()) {
          where = known->Value(forward ? b : a);
          at = true;
          continue;
        }
        try {
          gp_Pnt2d end;
          bool ended = false;
          const Handle(Geom2d_Curve) walked = walked_curve(edge, analysis, at ? &where : nullptr, tol, end, ended);
          if (!walked.IsNull()) {
            builder.UpdateEdge(edge, walked, face, 0.0);
            ++given;
          }
          at = ended;
          where = end;
        } catch (const Standard_Failure&) {
          at = false;
        }
      }
    }
  } catch (const Standard_Failure&) {
    // The face's other edges are left to healing.
  }
  return given;
}

// The volume by the analysis library's integrals, as the queries report it
// (detail::volume_of in util.hpp is OCCT's own integration).
double analysed_volume_of(const TopoDS_Shape& shape) { return analysis::volume_properties(shape).Mass(); }

// The vertices, edges and faces of a body by their index in its data.
struct Parts {
  std::vector<TopoDS_Vertex> vertices;
  std::vector<TopoDS_Edge> edges;
  // Edges taken as they are (copies of healed ones), per edge of the data:
  // the edges it became (several where healing split it), in its
  // direction; empty where the edge is built.
  std::vector<std::vector<TopoDS_Edge>> chains;
  std::vector<TopoDS_Face> faces;
};

// One edge of a vertex blend's boundary and the face on its other side (null
// where that face is not built).
struct BlendSide {
  TopoDS_Edge edge;
  TopoDS_Face face;
};

// The normal of `face` (as oriented) at the point of its surface nearest to
// `p`; false where the point does not project.
bool face_normal_near(const TopoDS_Face& face, const gp_Pnt& p, gp_Vec& normal) {
  const Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return false;
  }
  GeomAPI_ProjectPointOnSurf projection(p, surface);
  if (projection.NbPoints() == 0) {
    return false;
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  gp_Pnt at;
  gp_Vec du;
  gp_Vec dv;
  surface->D1(u, v, at, du, dv);
  normal = du.Crossed(dv);
  if (normal.Magnitude() < 1.0e-12) {
    return false;
  }
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  return true;
}

// OCCT's plate through the edges of `boundary`, approximated as a B-spline
// (`step`: what it was doing, for a failure). Null where it was not made.
Handle(Geom_BSplineSurface) blend_plate(const std::vector<BlendSide>& boundary, std::string& step) {
  constexpr double kGap = 1.0e-5;
  constexpr int kPoints = 15;
  GeomPlate_BuildPlateSurface plate(3, kPoints, 2, 1.0e-5, kGap, 1.0e-2, 0.1, false);
  for (const BlendSide& side : boundary) {
    double first = 0.0;
    double last = 0.0;
    step = "an edge's curve";
    const Handle(Geom_Curve) curve = BRep_Tool::Curve(side.edge, first, last);
    if (curve.IsNull()) {
      step = "an edge without a curve";
      return {};
    }
    const Handle(GeomAdaptor_Curve) along = new GeomAdaptor_Curve(curve, first, last);
    plate.Add(Handle(GeomPlate_CurveConstraint)(new GeomPlate_CurveConstraint(along, 0, kPoints, kGap)));
  }
  step = "the plate";
  plate.Perform();
  if (!plate.IsDone()) {
    step = "the plate (not done)";
    return {};
  }
  step = "the plate's B-spline";
  const double dmax = std::max(1.0e-4, 10.0 * plate.G0Error());
  GeomPlate_MakeApprox approx(plate.Surface(), kGap, 9, 8, dmax, 0, GeomAbs_C1);
  return approx.Surface();
}

// The surface of a vertex blend the file stores without one (mitcad#3992):
// the n-sided patch where roundings meet, defined by its boundary and the
// faces beside it. Made as OCCT's plate through the face's edges (G0),
// approximated as a B-spline, its normal turned so that the face (reversed
// where `reversed`) faces the way the faces beside it do. Not held tangent
// to those faces: OCCT's plate held along the edges' curves on them failed
// on the corpus design it was made for (a null object inside the plate),
// held at points along them it was not done (spaced along the whole
// boundary, 0.28 mm off the edges), and seeded with the plate through the
// edges it crashed; `why` says how far off the edges and off the faces'
// tangent planes it is. Refused farther off its edges than the import's geometric
// tolerance (0.01 mm). Null, with `why`, when it cannot be made.
Handle(Geom_Surface) vertex_blend_surface(const std::vector<BlendSide>& boundary, bool reversed, std::string& why) {
  constexpr double kMaxGap = 1.0e-2;
  if (boundary.size() < 2) {
    why = "fewer than two edges";
    return {};
  }
  // A point of an edge and the normal there of the face beside it.
  bool oriented = false;
  gp_Pnt probe;
  gp_Vec outward;
  for (const BlendSide& side : boundary) {
    if (side.face.IsNull()) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    const Handle(Geom_Curve) curve = BRep_Tool::Curve(side.edge, first, last);
    if (!oriented && !curve.IsNull()) {
      probe = curve->Value(0.5 * (first + last));
      oriented = face_normal_near(side.face, probe, outward);
    }
  }
  if (!oriented) {
    why = "no face beside it to take its side from";
    return {};
  }
  std::string step;
  const Handle(Geom_BSplineSurface) surface = blend_plate(boundary, step);
  if (surface.IsNull()) {
    why = step + " could not be made";
    return {};
  }
  // How far the plate is from the edges (mm) and from the tangent planes of
  // the faces beside them (rad), sampled along the edges.
  double gap = 0.0;
  double angle = 0.0;
  {
    const Handle(Geom_BSplineSurface)& plate = surface;
    for (const BlendSide& side : boundary) {
      double first = 0.0;
      double last = 0.0;
      const Handle(Geom_Curve) curve = BRep_Tool::Curve(side.edge, first, last);
      if (curve.IsNull()) {
        continue;
      }
      for (int k = 1; k < 8; ++k) {
        const gp_Pnt p = curve->Value(first + (last - first) * k / 8.0);
        GeomAPI_ProjectPointOnSurf on(p, plate);
        if (on.NbPoints() == 0) {
          gap = 1.0;
          continue;
        }
        gap = std::max(gap, on.LowerDistance());
        gp_Vec theirs;
        if (side.face.IsNull() || !face_normal_near(side.face, p, theirs)) {
          continue;
        }
        double u = 0.0;
        double v = 0.0;
        on.LowerDistanceParameters(u, v);
        gp_Pnt at;
        gp_Vec du;
        gp_Vec dv;
        plate->D1(u, v, at, du, dv);
        const gp_Vec mine = du.Crossed(dv);
        if (mine.Magnitude() > 1.0e-12) {
          const double a = mine.Angle(theirs);
          angle = std::max(angle, std::min(a, kPi - a));
        }
      }
    }
  }
  why = std::to_string(boundary.size()) + " edges, the plate through them " + std::to_string(gap) + " mm off them, " +
        std::to_string(angle) + " rad off the tangent planes of the faces beside them";
  if (gap > kMaxGap) {
    return {};
  }
  GeomAPI_ProjectPointOnSurf projection(probe, surface);
  if (projection.NbPoints() == 0) {
    why = "its edges do not lie on the plate";
    return {};
  }
  double u = 0.0;
  double v = 0.0;
  projection.LowerDistanceParameters(u, v);
  gp_Pnt at;
  gp_Vec du;
  gp_Vec dv;
  surface->D1(u, v, at, du, dv);
  // The face's normal is the surface's, reversed where `reversed`.
  const bool along = du.Crossed(dv).Dot(outward) > 0.0;
  if (along == reversed) {
    surface->UReverse();
  }
  return Handle(Geom_Surface)(surface);
}

// Where healing is to put the missing seam of a face on a surface closed
// round its axis (a cylinder, cone, sphere or torus): `turn`, how far (its
// parameter u) to turn the face's copy of the surface, and `cuts`, the
// edges to cut (an edge and its parameter) so that each loop running once
// round the surface has a vertex there. `seam`: the builder puts in the seam
// itself, a segment of the line of constant u along the surface from the
// first cut (on the loop `loops[0]`) to the second (on `loops[1]`).
struct SeamPlan {
  double turn = 0.0;
  std::vector<std::pair<std::uint32_t, double>> cuts;
  bool seam = false;
  std::uint32_t loops[2] = {0, 0};
};

// Healing (ShapeFix's FixMissingSeam) runs a face's missing seam through a
// vertex of its loops that run once round the surface, two of them at one
// u where there are, else the one of least u, and cuts the face along the
// whole line of that u: where a loop crossed the line again (a rim with a
// notch whose side ran along it), the loop was cut there and a sliver of
// the face became a face of its own (mitcad#2929: eight bodies of one
// format's stored parts, all their such vertices where the loops turn).
// A clear angle is one whose line crosses each such loop once and the
// face's other loops not at all, and so do its neighbours a degree either
// side. When healing's vertex is not at a clear angle, the loops are cut
// at the clear angle in the middle of the widest range of them, and the
// surface turned so that the new vertices come first. A band between two
// such loops on a cylinder or a cone gets its seam from the builder instead
// (below). No plan for a face with a seam edge already (an edge twice in
// its loops) or no clear angle (no clear segment for a band).
SeamPlan plan_seam(const Handle(Geom_ElementarySurface)& surface, const Body& body, const Face& f,
                   const std::vector<TopoDS_Edge>& edges) {
  constexpr int kAngles = 720;
  constexpr int kSamples = 32;
  const double period = surface->UPeriod();
  const double step = period / kAngles;
  const gp_Ax3 position = surface->Position();
  const gp_Pnt origin = position.Location();
  const gp_Vec x(position.XDirection());
  const gp_Vec y(position.YDirection());
  const auto angle_of = [&](const gp_Pnt& p) {
    const gp_Vec v(origin, p);
    return std::atan2(v.Dot(y), v.Dot(x));
  };
  const gp_Vec axis(position.Direction());
  // A loop's samples: the unwrapped angle, the edge and its parameter, the
  // height along the axis.
  struct Sample {
    double angle;
    std::uint32_t edge;
    double t;
    double height;
  };
  std::vector<std::vector<Sample>> rounds;
  // Every loop's samples, its index and the round loop it is (or -1).
  struct LoopSamples {
    std::vector<Sample> samples;
    std::uint32_t loop;
    int round;
  };
  std::vector<LoopSamples> all;
  std::vector<bool> valid(kAngles, true);
  std::unordered_set<std::uint32_t> seen;
  std::vector<double> corners;
  for (std::uint32_t l = f.first_loop; l < f.first_loop + f.loop_count && l < body.loops.size(); ++l) {
    const Loop& lp = body.loops[l];
    std::vector<Sample> samples;
    // The index of each edge's last sample.
    std::vector<std::size_t> edge_ends;
    for (std::uint32_t c = lp.first_coedge; c < lp.first_coedge + lp.coedge_count && c < body.coedges.size(); ++c) {
      const Coedge& ce = body.coedges[c];
      if (ce.edge >= edges.size() || edges[ce.edge].IsNull() || !seen.insert(ce.edge).second) {
        return {};
      }
      double t0 = 0.0;
      double t1 = 0.0;
      const Handle(Geom_Curve) curve = BRep_Tool::Curve(edges[ce.edge], t0, t1);
      if (curve.IsNull()) {
        return {};
      }
      // As many samples as the edge's turning round the axis needs, so that
      // its angles unwrap (a helix of twenty turns sampled 33 times turned
      // more than half a turn from one to the next, and its crossings came
      // out wrong): one per twentieth of a radian along its length at its
      // distance from the axis, and more where one still turns more than a
      // quarter of a radian from the last.
      const auto radius_at = [&](double t) {
        const gp_Vec v(origin, curve->Value(t));
        return (v - gp_Vec(axis) * v.Dot(axis)).Magnitude();
      };
      double length = 0.0;
      try {
        length = GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edges[ce.edge]));
      } catch (const Standard_Failure&) {
        length = 0.0;
      }
      const double radius = std::max({radius_at(t0), radius_at(0.5 * (t0 + t1)), radius_at(t1), 1e-6});
      const int n =
          std::clamp(static_cast<int>(std::min(std::ceil(length / (0.05 * radius)), 20000.0)), kSamples, 20000);
      const auto add = [&](double t) {
        const gp_Pnt p = curve->Value(t);
        double a = angle_of(p);
        if (!samples.empty()) {
          a += period * std::round((samples.back().angle - a) / period);
        }
        samples.push_back({a, ce.edge, t, gp_Vec(origin, p).Dot(axis)});
      };
      std::function<void(double, double, int)> between = [&](double ta, double tb, int depth) {
        const double turn =
            std::remainder(angle_of(curve->Value(tb)) - angle_of(curve->Value(ta)), period);
        if (std::abs(turn) <= 0.25 || depth > 12) {
          return;
        }
        const double tm = 0.5 * (ta + tb);
        between(ta, tm, depth + 1);
        add(tm);
        between(tm, tb, depth + 1);
      };
      double previous = 0.0;
      for (int k = 0; k <= n; ++k) {
        const double w = static_cast<double>(k) / n;
        const double t = ce.forward ? t0 + (t1 - t0) * w : t1 + (t0 - t1) * w;
        if (k > 0) {
          between(previous, t, 0);
        }
        add(t);
        previous = t;
      }
      edge_ends.push_back(samples.size() - 1);
    }
    if (samples.size() < 2) {
      continue;
    }
    const bool round = std::abs(samples.back().angle - samples.front().angle) > 0.5 * period;
    std::vector<int> count(kAngles, 0);
    for (std::size_t i = 0; i + 1 < samples.size(); ++i) {
      const double lo = std::min(samples[i].angle, samples[i + 1].angle);
      const double hi = std::max(samples[i].angle, samples[i + 1].angle);
      for (long j = static_cast<long>(std::floor(lo / step)) + 1; j <= static_cast<long>(std::floor(hi / step)); ++j) {
        ++count[static_cast<std::size_t>(((j % kAngles) + kAngles) % kAngles)];
      }
    }
    for (int k = 0; k < kAngles; ++k) {
      if (count[k] != (round ? 1 : 0)) {
        valid[k] = false;
      }
    }
    if (round) {
      // Its vertices' angles in [0, period): each edge's end (one a
      // rounding short of the period at 0, as healing takes it).
      for (const std::size_t i : edge_ends) {
        const double a = samples[i].angle - period * std::floor(samples[i].angle / period);
        corners.push_back(a > period - 1e-9 ? 0.0 : a);
      }
      all.push_back({samples, l, static_cast<int>(rounds.size())});
      rounds.push_back(std::move(samples));
    } else {
      all.push_back({std::move(samples), l, -1});
    }
  }
  if (rounds.empty()) {
    return {};
  }
  // A band between two loops running round a cylinder or a cone: the
  // builder puts in its seam itself (plan.seam), along the surface's straight
  // line at an angle from one loop to the other, so that only that segment
  // need be clear (a line crossing the loops more than once elsewhere, a
  // thread's helices winding twelve times round a shank: healing's seam
  // runs along the whole line and cut such a face into a piece per turn,
  // and where two old vertices sat at one angle healing took them over a
  // pair of cut vertices a rounding apart). A segment: two crossings of the
  // line next to each other along the axis, one on each round loop, the
  // face between them (the face lies between the first crossing and the
  // second, the third and the fourth, ...); the line at an angle where
  // there is one, and at the angles a degree either side, in the middle of
  // the widest range of them.
  const bool straight = !Handle(Geom_CylindricalSurface)::DownCast(surface).IsNull() ||
                        !Handle(Geom_ConicalSurface)::DownCast(surface).IsNull();
  if (rounds.size() == 2 && straight) {
    struct Crossing {
      double height;
      int round;
      std::size_t loop;
      std::size_t i;
      double angle;
    };
    // The segment at angle `a` in [0, period): the crossings on round loop
    // 0 and 1, or none.
    const auto segment_at = [&](double a, Crossing& c0, Crossing& c1) {
      std::vector<Crossing> crossings;
      for (std::size_t n = 0; n < all.size(); ++n) {
        const std::vector<Sample>& s = all[n].samples;
        for (std::size_t i = 0; i + 1 < s.size(); ++i) {
          const double lo = std::min(s[i].angle, s[i + 1].angle);
          const double hi = std::max(s[i].angle, s[i + 1].angle);
          for (double k = std::floor((lo - a) / period) + 1.0; k <= std::floor((hi - a) / period); k += 1.0) {
            const double at = a + k * period;
            const double w = (at - s[i].angle) / (s[i + 1].angle - s[i].angle);
            crossings.push_back({s[i].height + w * (s[i + 1].height - s[i].height), all[n].round, n, i, at});
          }
        }
      }
      if (crossings.size() % 2 != 0) {
        return false;
      }
      std::sort(crossings.begin(), crossings.end(),
                [](const Crossing& p, const Crossing& q) { return p.height < q.height; });
      for (std::size_t j = 0; j + 1 < crossings.size(); j += 2) {
        const Crossing& p = crossings[j];
        const Crossing& q = crossings[j + 1];
        if (p.round >= 0 && q.round >= 0 && p.round != q.round) {
          c0 = p.round == 0 ? p : q;
          c1 = p.round == 0 ? q : p;
          return true;
        }
      }
      return false;
    };
    std::vector<bool> has(kAngles, false);
    Crossing c0{};
    Crossing c1{};
    for (int k = 0; k < kAngles; ++k) {
      has[static_cast<std::size_t>(k)] = segment_at(k * step, c0, c1);
    }
    int best = -1;
    int width = 0;
    for (int k = 0; k < kAngles; ++k) {
      bool ok = true;
      for (int d = -2; d <= 2 && ok; ++d) {
        ok = has[static_cast<std::size_t>((k + d + kAngles) % kAngles)];
      }
      if (!ok) {
        continue;
      }
      int end = k;
      for (bool more = true; more && end < k + kAngles; ) {
        ++end;
        for (int d = -2; d <= 2 && more; ++d) {
          more = has[static_cast<std::size_t>((end + d + kAngles) % kAngles)];
        }
      }
      if (end - k > width) {
        width = end - k;
        best = k;
      }
    }
    if (best < 0) {
      return {};
    }
    const double cut = std::fmod((best + width / 2) * step, period);
    if (!segment_at(cut, c0, c1)) {
      return {};
    }
    // Each crossing found to its edge's parameter.
    SeamPlan plan;
    for (const Crossing* c : {&c0, &c1}) {
      const std::vector<Sample>& s = all[c->loop].samples;
      const Sample& a = s[c->i];
      const Sample& b = s[c->i + 1];
      if (a.edge != b.edge) {
        return {};
      }
      double t0 = 0.0;
      double t1 = 0.0;
      const Handle(Geom_Curve) curve = BRep_Tool::Curve(edges[a.edge], t0, t1);
      double lo = a.t;
      double hi = b.t;
      const double sign = b.angle > a.angle ? 1.0 : -1.0;
      for (int k = 0; k < 60; ++k) {
        const double mid = 0.5 * (lo + hi);
        double m = angle_of(curve->Value(mid));
        m += period * std::round((a.angle - m) / period);
        if ((m - c->angle) * sign < 0.0) {
          lo = mid;
        } else {
          hi = mid;
        }
      }
      plan.cuts.emplace_back(a.edge, 0.5 * (lo + hi));
    }
    plan.seam = true;
    plan.loops[0] = all[c0.loop].loop;
    plan.loops[1] = all[c1.loop].loop;
    plan.turn = cut;
    return plan;
  }
  // An angle valid with its neighbours a degree either side: a loop may run
  // along a line of constant u (a notch's side), where counting its
  // crossings is a matter of rounding.
  std::vector<bool> clear(kAngles, true);
  for (int k = 0; k < kAngles; ++k) {
    for (int d = -2; d <= 2; ++d) {
      clear[static_cast<std::size_t>(k)] =
          clear[static_cast<std::size_t>(k)] && valid[static_cast<std::size_t>((k + d + kAngles) % kAngles)];
    }
  }
  const auto index = [&](double a) {
    return static_cast<std::size_t>((std::lround(a / step) % kAngles + kAngles) % kAngles);
  };
  // Healing's vertex, the one of least u (or of two at one u: any vertex at
  // a clear angle will do for those too).
  if (clear[index(*std::min_element(corners.begin(), corners.end()))]) {
    return {};
  }
  // The middle of the widest run of clear angles, round the period.
  int best = -1;
  int width = 0;
  for (int k = 0; k < kAngles; ++k) {
    if (!clear[static_cast<std::size_t>(k)] || clear[static_cast<std::size_t>((k + kAngles - 1) % kAngles)]) {
      continue;
    }
    int end = k;
    while (end < k + kAngles && clear[static_cast<std::size_t>(end % kAngles)]) {
      ++end;
    }
    if (end - k > width) {
      width = end - k;
      best = k;
    }
  }
  if (best < 0) {
    return {};
  }
  const double cut = (best + width / 2) * step;
  // Each round loop's one crossing of that angle, found to the parameter.
  SeamPlan plan;
  for (const std::vector<Sample>& samples : rounds) {
    for (std::size_t i = 0; i + 1 < samples.size(); ++i) {
      const Sample& a = samples[i];
      const Sample& b = samples[i + 1];
      if (a.edge != b.edge) {
        continue;
      }
      const double target = cut + period * std::floor((std::max(a.angle, b.angle) - cut) / period);
      // (As the crossings were counted: past the lower end, up to the higher;
      // a sample may lie on the angle exactly.)
      if (!(std::min(a.angle, b.angle) < target && target <= std::max(a.angle, b.angle))) {
        continue;
      }
      double t0 = 0.0;
      double t1 = 0.0;
      const Handle(Geom_Curve) curve = BRep_Tool::Curve(edges[a.edge], t0, t1);
      double lo = a.t;
      double hi = b.t;
      const double sign = b.angle > a.angle ? 1.0 : -1.0;
      for (int k = 0; k < 60; ++k) {
        const double mid = 0.5 * (lo + hi);
        double m = angle_of(curve->Value(mid));
        m += period * std::round((a.angle - m) / period);
        if ((m - target) * sign < 0.0) {
          lo = mid;
        } else {
          hi = mid;
        }
      }
      plan.cuts.emplace_back(a.edge, 0.5 * (lo + hi));
      break;
    }
  }
  if (plan.cuts.size() != rounds.size()) {
    return {};
  }
  // Turned so that the new vertices come first, just past u = 0 (far within
  // their tolerance).
  plan.turn = cut - 1e-8;
  return plan;
}

// The seam of a cap on a B-spline surface periodic one way whose side across
// that way is one point, the cap's tip (a point loop there): one loop
// running once round, cut at `edge`'s parameter `t` where the surface's line
// of the closed parameter `at` crosses it; the builder puts in the seam
// itself, that line from the cut to the tip, and the tip's degenerated edge
// (as a sphere's cap is made). Healing's seam runs along the whole line of
// the closed parameter through a vertex: where two of the loop's edges ran
// along that line (mitcad#2929, a dome stored as a B-spline), it cut a
// sliver of no width off the face. `at`: a clear value, whose line, and its
// neighbours a degree either side, cross the loop once; the middle of the
// widest range of them. `winding`: how far the loop runs round in the
// closed parameter, in its order.
struct PoleSeamPlan {
  bool valid = false;
  std::uint32_t loop = 0;
  std::uint32_t edge = 0;
  double t = 0.0;
  double at = 0.0;
  double winding = 0.0;
  CollapsedSide side;
  std::uint32_t tip = 0;
};

PoleSeamPlan plan_pole_seam(const Handle(Geom_BSplineSurface)& spline, const Body& body, const Face& f,
                            const std::vector<TopoDS_Edge>& edges, const std::vector<TopoDS_Vertex>& vertices,
                            double tol) {
  PoleSeamPlan plan;
  if (f.loop_count != 1 || f.point_loop_count != 1 || f.first_point_loop >= body.point_loops.size() ||
      f.first_loop >= body.loops.size()) {
    return plan;
  }
  plan.tip = body.point_loops[f.first_point_loop];
  if (plan.tip >= vertices.size() || !collapsed_side(spline, BRep_Tool::Pnt(vertices[plan.tip]), 10.0 * tol, plan.side)) {
    return plan;
  }
  // The closed way runs along the collapsed side.
  const bool v_closed = plan.side.constant_u;
  if (v_closed ? !spline->IsVPeriodic() : !spline->IsUPeriodic()) {
    return plan;
  }
  const double period = v_closed ? spline->VPeriod() : spline->UPeriod();
  const double origin = plan.side.lo;
  constexpr int kAngles = 720;
  const double step = period / kAngles;
  // The loop's samples: the closed parameter unwrapped, the edge and its
  // parameter; points projected on the surface each from the one before.
  struct Sample {
    double closed;
    std::uint32_t edge;
    double t;
    gp_Pnt2d uv;
  };
  const Handle(ShapeAnalysis_Surface) analysis = new ShapeAnalysis_Surface(spline);
  std::vector<Sample> samples;
  const auto add = [&](std::uint32_t edge, double t, const gp_Pnt& p) {
    const gp_Pnt2d uv = samples.empty() ? analysis->ValueOfUV(p, tol) : analysis->NextValueOfUV(samples.back().uv, p, tol);
    double c = v_closed ? uv.Y() : uv.X();
    if (!samples.empty()) {
      c += period * std::round((samples.back().closed - c) / period);
    }
    samples.push_back({c, edge, t, uv});
  };
  const Loop& lp = body.loops[f.first_loop];
  plan.loop = f.first_loop;
  for (std::uint32_t c = lp.first_coedge; c < lp.first_coedge + lp.coedge_count && c < body.coedges.size(); ++c) {
    const Coedge& ce = body.coedges[c];
    if (ce.edge >= edges.size() || edges[ce.edge].IsNull()) {
      return plan;
    }
    double t0 = 0.0;
    double t1 = 0.0;
    const Handle(Geom_Curve) curve = BRep_Tool::Curve(edges[ce.edge], t0, t1);
    if (curve.IsNull()) {
      return plan;
    }
    // More samples where one turns more than a sixteenth of the period
    // from the last.
    std::function<void(double, double, int)> between = [&](double ta, double tb, int depth) {
      const gp_Pnt2d a = analysis->ValueOfUV(curve->Value(ta), tol);
      const gp_Pnt2d b = analysis->ValueOfUV(curve->Value(tb), tol);
      const double turn = std::remainder((v_closed ? b.Y() - a.Y() : b.X() - a.X()), period);
      if (std::abs(turn) <= period / 16.0 || depth > 10) {
        return;
      }
      const double tm = 0.5 * (ta + tb);
      between(ta, tm, depth + 1);
      add(ce.edge, tm, curve->Value(tm));
      between(tm, tb, depth + 1);
    };
    constexpr int kSamples = 64;
    double previous = 0.0;
    for (int k = 0; k <= kSamples; ++k) {
      const double w = static_cast<double>(k) / kSamples;
      const double t = ce.forward ? t0 + (t1 - t0) * w : t1 + (t0 - t1) * w;
      if (k > 0) {
        between(previous, t, 0);
      }
      add(ce.edge, t, curve->Value(t));
      previous = t;
    }
  }
  if (samples.size() < 2) {
    return plan;
  }
  plan.winding = samples.back().closed - samples.front().closed;
  if (std::abs(plan.winding) < 0.5 * period) {
    return plan;
  }
  std::vector<int> count(kAngles, 0);
  for (std::size_t i = 0; i + 1 < samples.size(); ++i) {
    const double lo = std::min(samples[i].closed, samples[i + 1].closed) - origin;
    const double hi = std::max(samples[i].closed, samples[i + 1].closed) - origin;
    for (long j = static_cast<long>(std::floor(lo / step)) + 1; j <= static_cast<long>(std::floor(hi / step)); ++j) {
      ++count[static_cast<std::size_t>(((j % kAngles) + kAngles) % kAngles)];
    }
  }
  const auto clear = [&](int k) {
    for (int d = -2; d <= 2; ++d) {
      if (count[static_cast<std::size_t>((k + d + kAngles) % kAngles)] != 1) {
        return false;
      }
    }
    return true;
  };
  int best = -1;
  int width = 0;
  for (int k = 0; k < kAngles; ++k) {
    if (!clear(k) || clear((k + kAngles - 1) % kAngles)) {
      continue;
    }
    int end = k;
    while (end < k + kAngles && clear(end % kAngles)) {
      ++end;
    }
    if (end - k > width) {
      width = end - k;
      best = k;
    }
  }
  if (best < 0) {
    return plan;
  }
  const double cut = origin + std::fmod((best + width / 2) * step, period);
  // The loop's crossing of that value, found to its edge's parameter.
  for (std::size_t i = 0; i + 1 < samples.size(); ++i) {
    const Sample& a = samples[i];
    const Sample& b = samples[i + 1];
    const double target = cut + period * std::floor((std::max(a.closed, b.closed) - cut) / period);
    if (a.edge != b.edge || !(std::min(a.closed, b.closed) < target && target <= std::max(a.closed, b.closed))) {
      continue;
    }
    double t0 = 0.0;
    double t1 = 0.0;
    const Handle(Geom_Curve) curve = BRep_Tool::Curve(edges[a.edge], t0, t1);
    double lo = a.t;
    double hi = b.t;
    const double sign = b.closed > a.closed ? 1.0 : -1.0;
    for (int k = 0; k < 60; ++k) {
      const double mid = 0.5 * (lo + hi);
      const gp_Pnt2d uv = analysis->NextValueOfUV(a.uv, curve->Value(mid), tol);
      double m = v_closed ? uv.Y() : uv.X();
      m += period * std::round((a.closed - m) / period);
      if ((m - target) * sign < 0.0) {
        lo = mid;
      } else {
        hi = mid;
      }
    }
    plan.edge = a.edge;
    plan.t = 0.5 * (lo + hi);
    plan.at = target;
    plan.valid = true;
    return plan;
  }
  return plan;
}

// The body's topology from its data. `preset`: parts taken as they are in
// place of building them (null entries are built); `built`: the parts the
// shape is made of; `plan_seams`: the faces (round a closed surface) given
// their seams where healing does not cut them (plan_seam).
TopoDS_Shape build_topology(const Body& body, const BuildOptions& options, BuildReport& report, bool& all_solid,
                            const Parts* preset = nullptr, Parts* built = nullptr,
                            const std::unordered_set<std::size_t>* plan_seams = nullptr) {
  longer_support.clear();
  // Only the geometry of the parts built.
  std::vector<bool> curve_needed;
  std::vector<bool> surface_needed;
  if (preset != nullptr) {
    curve_needed.assign(body.curves.size(), false);
    surface_needed.assign(body.surfaces.size(), false);
    for (std::size_t i = 0; i < body.edges.size(); ++i) {
      if (preset->chains[i].empty() && body.edges[i].curve < curve_needed.size()) {
        curve_needed[body.edges[i].curve] = true;
      }
    }
    for (std::size_t i = 0; i < body.faces.size(); ++i) {
      if (preset->faces[i].IsNull() && body.faces[i].surface < surface_needed.size()) {
        surface_needed[body.faces[i].surface] = true;
      }
    }
  }
  // Curves and surfaces the reader could not decode stay null without
  // counting as failed (the reader's issues say so; mitcad_private#198), and
  // so do their edges and faces.
  auto clock_start = std::chrono::steady_clock::now();
  const auto curves = build_all<Handle(Geom_Curve)>(
      body, body.curves, "curve", report.curves_failed, report,
      [](Reader& in, int kind, std::size_t) {
        return kind == kCurveUnknown ? Handle(Geom_Curve)() : make_curve(in, kind);
      },
      preset != nullptr ? &curve_needed : nullptr);
  build_clock.curves += seconds_since(clock_start);
  clock_start = std::chrono::steady_clock::now();
  const auto unknown_curve = [&body](std::uint32_t curve) {
    return curve < body.curves.size() && body.curves[curve].kind == kCurveUnknown;
  };
  const auto unknown_surface = [&body](std::uint32_t surface) {
    return surface < body.surfaces.size() && body.surfaces[surface].kind == kSurfaceUnknown;
  };
  const auto vertex_blend = [&body](std::uint32_t surface) {
    return surface < body.surfaces.size() && body.surfaces[surface].kind == kSurfaceVertexBlend;
  };
  // (Vertex blends are made from their faces' edges below.)
  auto surfaces = build_all<Handle(Geom_Surface)>(
      body, body.surfaces, "surface", report.surfaces_failed, report,
      [&report](Reader& in, int kind, std::size_t i) {
        if (kind == kSurfaceUnknown || kind == kSurfaceVertexBlend) {
          return Handle(Geom_Surface)();
        }
        stored_reason.clear();
        Handle(Geom_Surface) s = make_surface(in, kind);
        if (!stored_reason.empty()) {
          // Said whatever else the report holds (one per surface).
          report.messages.push_back(kStoredApproximation + std::to_string(i) + ": " + stored_reason);
        }
        return s;
      },
      preset != nullptr ? &surface_needed : nullptr);
  build_clock.surfaces += seconds_since(clock_start);
  const double tol = options.tolerance;
  std::vector<std::optional<WalkedFaces::Key>> face_keys(body.faces.size());
  if (options.fix && options.walked) {
    face_keys = stored_face_keys(body);
  }
  BRep_Builder builder;

  if (body.vertices.size() % 4 != 0) {
    throw std::runtime_error("vertex data is not a multiple of 4 values");
  }
  std::vector<TopoDS_Vertex> vertices(body.vertices.size() / 4);
  for (std::size_t i = 0; i < vertices.size(); ++i) {
    if (preset != nullptr && !preset->vertices[i].IsNull()) {
      vertices[i] = preset->vertices[i];
      continue;
    }
    const double* v = &body.vertices[4 * i];
    builder.MakeVertex(vertices[i], gp_Pnt(v[0], v[1], v[2]), std::max(v[3], tol));
  }

  std::vector<TopoDS_Edge> edges(body.edges.size());
  for (std::size_t i = 0; i < body.edges.size(); ++i) {
    if (preset != nullptr && !preset->chains[i].empty()) {
      continue;
    }
    const Edge& e = body.edges[i];
    if (unknown_curve(e.curve)) {
      continue;
    }
    if (e.curve >= curves.size() || curves[e.curve].IsNull() || e.v0 >= vertices.size() ||
        e.v1 >= vertices.size()) {
      ++report.edges_failed;
      continue;
    }
    try {
      double t0 = e.t0;
      double t1 = e.t1;
      const Handle(Geom_Curve) curve = normalize_conic(curves[e.curve], t0, t1);
      TopoDS_Edge edge;
      builder.MakeEdge(edge, curve, std::max(e.tolerance, tol));
      TopoDS_Vertex v0 = vertices[e.v0];
      TopoDS_Vertex v1 = vertices[e.v1];
      builder.Add(edge, v0.Oriented(TopAbs_FORWARD));
      builder.Add(edge, v1.Oriented(TopAbs_REVERSED));
      builder.Range(edge, t0, t1);
      // Let the vertex tolerances cover the gaps to the curve ends.
      for (const auto& [vertex, t] : {std::pair{v0, t0}, std::pair{v1, t1}}) {
        const double gap = curve->Value(t).Distance(BRep_Tool::Pnt(vertex));
        if (gap > BRep_Tool::Tolerance(vertex)) {
          builder.UpdateVertex(vertex, gap * 1.01);
        }
      }
      edges[i] = edge;
    } catch (const Standard_Failure& ex) {
      ++report.edges_failed;
      note(report, "edge " + std::to_string(i) + ": " + failure_text(ex));
    }
  }

  // Faces round a closed surface whose missing seam healing would put
  // across them: their loops cut where it does not, the cut edges chains of
  // pieces along their curves (in every face that has them), and their
  // surfaces turned (plan_seam), when asked. Not for parts taken as they
  // are.
  std::vector<double> turns(body.faces.size(), 0.0);
  std::vector<std::vector<TopoDS_Edge>> pieces(edges.size());
  // Faces whose seam the builder puts in (plan.seam), and the vertices made
  // where edges are cut (their parameters).
  std::map<std::size_t, SeamPlan> seam_plans;
  std::map<std::size_t, PoleSeamPlan> pole_plans;
  std::map<std::uint32_t, std::vector<std::pair<double, TopoDS_Vertex>>> cut_vertices;
  if (plan_seams != nullptr && preset == nullptr) {
    std::map<std::uint32_t, std::vector<double>> cuts;
    for (std::size_t i = 0; i < body.faces.size(); ++i) {
      const Face& f = body.faces[i];
      if (plan_seams->count(i) == 0 || f.surface >= surfaces.size() || surfaces[f.surface].IsNull()) {
        continue;
      }
      if (const Handle(Geom_BSplineSurface) spline = Handle(Geom_BSplineSurface)::DownCast(surfaces[f.surface]);
          !spline.IsNull()) {
        const PoleSeamPlan plan = plan_pole_seam(spline, body, f, edges, vertices, tol);
        if (plan.valid) {
          pole_plans[i] = plan;
          cuts[plan.edge].push_back(plan.t);
        }
        continue;
      }
      const Handle(Geom_ElementarySurface) round = Handle(Geom_ElementarySurface)::DownCast(surfaces[f.surface]);
      if (round.IsNull() || !round->IsUPeriodic()) {
        continue;
      }
      const SeamPlan plan = plan_seam(round, body, f, edges);
      if (plan.cuts.empty()) {
        continue;
      }
      turns[i] = plan.turn;
      for (const auto& [edge, t] : plan.cuts) {
        cuts[edge].push_back(t);
      }
      if (plan.seam) {
        seam_plans[i] = plan;
      }
    }
    for (auto& [e, ts] : cuts) {
      std::sort(ts.begin(), ts.end());
      ts.erase(std::unique(ts.begin(), ts.end(), [](double a, double b) { return std::abs(a - b) < 1e-12; }),
               ts.end());
      double t0 = 0.0;
      double t1 = 0.0;
      const Handle(Geom_Curve) curve = BRep_Tool::Curve(edges[e], t0, t1);
      const double edge_tol = std::max(body.edges[e].tolerance, tol);
      std::vector<double> at{t0};
      std::vector<TopoDS_Vertex> ends{vertices[body.edges[e].v0]};
      for (const double t : ts) {
        TopoDS_Vertex v;
        builder.MakeVertex(v, curve->Value(t), edge_tol);
        at.push_back(t);
        ends.push_back(v);
        cut_vertices[e].emplace_back(t, v);
      }
      at.push_back(t1);
      ends.push_back(vertices[body.edges[e].v1]);
      for (std::size_t k = 0; k + 1 < at.size(); ++k) {
        TopoDS_Edge piece;
        builder.MakeEdge(piece, curve, edge_tol);
        builder.Add(piece, ends[k].Oriented(TopAbs_FORWARD));
        builder.Add(piece, ends[k + 1].Oriented(TopAbs_REVERSED));
        builder.Range(piece, at[k], at[k + 1]);
        pieces[e].push_back(piece);
      }
    }
  }

  // A loop that runs out along one edge and straight back along the next,
  // the two lying on each other from their shared vertex for a stretch (an
  // intersection running along a cylinder's rim, which bounds the same face,
  // for 17 mm, the face of no width there: mitcad#2929, two faces of one
  // part whose wires crossed themselves). Both edges are cut where they part
  // and the stretch is one edge, the first's piece, for every face: the
  // faces on its other sides meet along it, and in this loop it is run
  // there and back, which the wire then leaves out. Not where an edge is
  // cut already, nor for parts taken as they are.
  if (preset == nullptr) {
    constexpr double kOn = 1e-4; // mm: the two curves the same within it
    constexpr double kStretch = 1.0; // mm: the least stretch on each other
    constexpr int kSamples = 64;
    std::unordered_set<std::uint32_t> slit_edges;
    for (const Face& f : body.faces) {
      for (std::uint32_t l = f.first_loop; l < f.first_loop + f.loop_count && l < body.loops.size(); ++l) {
        const Loop& lp = body.loops[l];
        if (lp.coedge_count < 3) {
          continue;
        }
        for (std::uint32_t k = 0; k < lp.coedge_count; ++k) {
          const std::uint32_t ca = lp.first_coedge + k;
          const std::uint32_t cb = lp.first_coedge + (k + 1) % lp.coedge_count;
          if (cb >= body.coedges.size()) {
            continue;
          }
          const Coedge& a = body.coedges[ca];
          const Coedge& b = body.coedges[cb];
          if (a.edge == b.edge || a.edge >= edges.size() || b.edge >= edges.size() || edges[a.edge].IsNull() ||
              edges[b.edge].IsNull() || !pieces[a.edge].empty() || !pieces[b.edge].empty() ||
              slit_edges.count(a.edge) > 0 || slit_edges.count(b.edge) > 0) {
            continue;
          }
          const Edge& ea = body.edges[a.edge];
          const Edge& eb = body.edges[b.edge];
          const std::uint32_t at_end_of_a = a.forward ? ea.v1 : ea.v0;
          const std::uint32_t at_start_of_b = b.forward ? eb.v0 : eb.v1;
          if (at_end_of_a != at_start_of_b) {
            continue;
          }
          double a0 = 0.0;
          double a1 = 0.0;
          double b0 = 0.0;
          double b1 = 0.0;
          const Handle(Geom_Curve) curve_a = BRep_Tool::Curve(edges[a.edge], a0, a1);
          const Handle(Geom_Curve) curve_b = BRep_Tool::Curve(edges[b.edge], b0, b1);
          if (curve_a.IsNull() || curve_b.IsNull()) {
            continue;
          }
          // Straight back: B leaves the shared vertex the way A came in (their
          // directions along the loop there opposite). Two edges that meet
          // tangentially, one running on from the other (a line from the end
          // of an arc it touches), also lie within kOn of each other for a
          // short stretch beside their vertex, but go on the same way: they
          // are left as they are.
          {
            gp_Pnt pa;
            gp_Vec da;
            curve_a->D1(a.forward ? a1 : a0, pa, da);
            if (!a.forward) {
              da.Reverse();
            }
            gp_Pnt pb;
            gp_Vec db;
            curve_b->D1(b.forward ? b0 : b1, pb, db);
            if (!b.forward) {
              db.Reverse();
            }
            const double na = da.Magnitude();
            const double nb = db.Magnitude();
            if (na <= gp::Resolution() || nb <= gp::Resolution() || da.Dot(db) > -0.5 * na * nb) {
              continue;
            }
          }
          // B's parameter from the shared vertex, the fraction s of its range.
          const auto b_at = [&](double s) { return b.forward ? b0 + s * (b1 - b0) : b1 - s * (b1 - b0); };
          const auto off_a = [&](double s, double& t_on_a) {
            GeomAPI_ProjectPointOnCurve on_a(curve_b->Value(b_at(s)), curve_a, a0, a1);
            if (on_a.NbPoints() == 0) {
              return std::numeric_limits<double>::infinity();
            }
            t_on_a = on_a.LowerDistanceParameter();
            return on_a.LowerDistance();
          };
          double t_on_a = 0.0;
          int last_on = 0;
          for (int j = 1; j < kSamples && off_a(static_cast<double>(j) / kSamples, t_on_a) <= kOn; ++j) {
            last_on = j;
          }
          if (last_on == 0) {
            continue;
          }
          // Where they part, between the last sample on A and the next.
          double lo = static_cast<double>(last_on) / kSamples;
          double hi = static_cast<double>(last_on + 1) / kSamples;
          for (int j = 0; j < 40; ++j) {
            const double mid = 0.5 * (lo + hi);
            (off_a(mid, t_on_a) <= kOn ? lo : hi) = mid;
          }
          off_a(lo, t_on_a);
          const double tb = b_at(lo);
          const gp_Pnt parting = curve_b->Value(tb);
          const double a_vertex = a.forward ? a1 : a0;
          const double a_far = a.forward ? a0 : a1;
          const double stretch = parting.Distance(BRep_Tool::Pnt(vertices[at_end_of_a]));
          // (At least 1 mm: a part's imported body has six joints where a
          // 1 mm spline runs back along a circle for 0.02 to 0.08 mm; its
          // faces build valid as they are, and slit, the body came out
          // 0.004 mm3 off, mitcad#2930.)
          if (stretch < kStretch || std::abs(t_on_a - a_vertex) <= 1e-9 * std::max(1.0, std::abs(a1 - a0)) ||
              std::abs(t_on_a - a_far) <= 1e-9 * std::max(1.0, std::abs(a1 - a0)) ||
              parting.Distance(curve_b->Value(b.forward ? b1 : b0)) < 0.01) {
            continue;
          }
          // The pieces, each edge's in its own order; the stretch A's.
          TopoDS_Vertex p;
          const double edge_tol = std::max({ea.tolerance, eb.tolerance, tol});
          builder.MakeVertex(p, parting, edge_tol);
          const auto cut = [&](std::uint32_t e, const Handle(Geom_Curve)& curve, double t0, double t1, double t) {
            std::vector<TopoDS_Edge> out;
            const TopoDS_Vertex ends[3] = {vertices[body.edges[e].v0], p, vertices[body.edges[e].v1]};
            const double at[3] = {t0, t, t1};
            for (int j = 0; j < 2; ++j) {
              TopoDS_Edge piece;
              builder.MakeEdge(piece, curve, edge_tol);
              builder.Add(piece, ends[j].Oriented(TopAbs_FORWARD));
              builder.Add(piece, ends[j + 1].Oriented(TopAbs_REVERSED));
              builder.Range(piece, at[j], at[j + 1]);
              out.push_back(piece);
            }
            return out;
          };
          std::vector<TopoDS_Edge> pieces_a = cut(a.edge, curve_a, a0, a1, t_on_a);
          std::vector<TopoDS_Edge> pieces_b = cut(b.edge, curve_b, b0, b1, tb);
          // A's stretch is its piece at the shared vertex (its second when A
          // runs forward); B's likewise (its first when B runs forward).
          const TopoDS_Edge& stretch_a = a.forward ? pieces_a[1] : pieces_a[0];
          // A's stretch runs (in A's order) towards the vertex when A runs
          // forward; B's (in B's order) from it when B runs forward: the same
          // way round when exactly one of them is reversed.
          const bool same_way = a.forward != b.forward;
          (b.forward ? pieces_b[0] : pieces_b[1]) =
              same_way ? stretch_a : TopoDS::Edge(stretch_a.Reversed());
          pieces[a.edge] = pieces_a;
          pieces[b.edge] = pieces_b;
          slit_edges.insert(a.edge);
          slit_edges.insert(b.edge);
        }
      }
    }
  }

  std::vector<TopoDS_Face> faces(body.faces.size());
  std::vector<bool> surface_used(surfaces.size(), false);
  // The faces of each edge (for a vertex blend's faces beside it).
  std::vector<std::vector<std::size_t>> edge_faces;
  // Faces on vertex blends stored without their surface (mitcad#3992) are
  // made last, when the faces beside them are built.
  bool blends = false;
  for (const Face& f : body.faces) {
    blends = blends || vertex_blend(f.surface);
  }
  if (blends) {
    edge_faces.resize(body.edges.size());
    for (std::size_t i = 0; i < body.faces.size(); ++i) {
      const Face& f = body.faces[i];
      for (std::uint32_t l = f.first_loop; l < f.first_loop + f.loop_count && l < body.loops.size(); ++l) {
        const Loop& lp = body.loops[l];
        for (std::uint32_t c = lp.first_coedge; c < lp.first_coedge + lp.coedge_count && c < body.coedges.size();
             ++c) {
          if (body.coedges[c].edge < edge_faces.size()) {
            edge_faces[body.coedges[c].edge].push_back(i);
          }
        }
      }
    }
  }
  std::vector<std::size_t> order;
  order.reserve(body.faces.size());
  for (const bool last : {false, true}) {
    for (std::size_t i = 0; i < body.faces.size(); ++i) {
      if (vertex_blend(body.faces[i].surface) == last) {
        order.push_back(i);
      }
    }
  }
  for (const std::size_t i : order) {
    if (preset != nullptr && !preset->faces[i].IsNull()) {
      faces[i] = preset->faces[i];
      continue;
    }
    const Face& f = body.faces[i];
    if (unknown_surface(f.surface)) {
      continue;
    }
    if (vertex_blend(f.surface) && f.surface < surfaces.size()) {
      // The face's edges (the pieces of those taken as they are) with the
      // face on the other side of each.
      std::vector<BlendSide> boundary;
      bool whole = true;
      for (std::uint32_t l = f.first_loop; l < f.first_loop + f.loop_count && l < body.loops.size(); ++l) {
        const Loop& lp = body.loops[l];
        for (std::uint32_t c = lp.first_coedge; c < lp.first_coedge + lp.coedge_count && c < body.coedges.size();
             ++c) {
          const std::uint32_t e = body.coedges[c].edge;
          TopoDS_Face beside;
          if (e < edge_faces.size()) {
            for (const std::size_t other : edge_faces[e]) {
              if (other != i && !faces[other].IsNull()) {
                beside = faces[other];
              }
            }
          }
          if (preset != nullptr && e < preset->chains.size() && !preset->chains[e].empty()) {
            for (const TopoDS_Edge& piece : preset->chains[e]) {
              boundary.push_back({piece, beside});
            }
          } else if (e < edges.size() && !edges[e].IsNull()) {
            boundary.push_back({edges[e], beside});
          } else {
            whole = false;
          }
        }
      }
      std::string why = "some of its edges could not be built";
      Handle(Geom_Surface) made;
      if (whole) {
        try {
          made = vertex_blend_surface(boundary, f.reversed, why);
        } catch (const Standard_Failure& failure) {
          why = failure_text(failure);
        }
      }
      if (made.IsNull()) {
        ++report.faces_failed;
        note(report, "face " + std::to_string(i) + ": its vertex blend could not be made: " + why);
        continue;
      }
      note(report, "face " + std::to_string(i) + ": its vertex blend made, " + why);
      surfaces[f.surface] = made;
    }
    if (f.surface >= surfaces.size() || surfaces[f.surface].IsNull()) {
      ++report.faces_failed;
      continue;
    }
    // Faces on one closed surface get a copy each: an edge's curve on a
    // surface is kept once per surface, and an edge on the seam that two
    // faces share needs it at u (or v) 0 for one and at the period for
    // the other.
    Handle(Geom_Surface) surface = surfaces[f.surface];
    if (surface_used[f.surface] && (surface->IsUClosed() || surface->IsVClosed())) {
      surface = Handle(Geom_Surface)::DownCast(surface->Copy());
    }
    surface_used[f.surface] = true;
    // Turned where its missing seam is to go (plan_seam).
    if (turns[i] != 0.0) {
      const gp_Ax3 position = Handle(Geom_ElementarySurface)::DownCast(surface)->Position();
      surface = Handle(Geom_Surface)::DownCast(surface->Copy());
      // (In a left-handed frame u runs the other way round the axis.)
      surface->Rotate(gp_Ax1(position.Location(), position.Direction()), position.Direct() ? turns[i] : -turns[i]);
    }
    TopoDS_Face face;
    builder.MakeFace(face, surface, tol);
    // No loops on a bounded surface (a B-spline): the whole surface, with
    // its seams. (Healing bounds surfaces periodic both ways so.)
    const bool bounded = !Handle(Geom_BoundedSurface)::DownCast(surface).IsNull();
    if (f.loop_count == 0 && f.point_loop_count == 0 && bounded && !(surface->IsUPeriodic() && surface->IsVPeriodic())) {
      BRepBuilderAPI_MakeFace whole(surface, tol);
      if (whole.IsDone()) {
        face = whole.Face();
      }
    }
    bool complete = true;
    int wires = 0;
    // The seam the builder puts in (plan_seam): the two round loops one wire,
    // each from its cut vertex, joined by the seam there and back; its two
    // curves on the face at u = 0 and at the period (healing orders them).
    std::uint32_t seam_loops[2] = {UINT32_MAX, UINT32_MAX};
    const auto vertex_at = [&](const std::pair<std::uint32_t, double>& cut) {
      for (const auto& [t, v] : cut_vertices[cut.first]) {
        if (std::abs(t - cut.second) <= 1e-9) {
          return v;
        }
      }
      return TopoDS_Vertex();
    };
    // A loop's edges in its order and direction (cut ones as their pieces),
    // from vertex `start`; empty where that is not possible.
    const auto loop_from = [&](std::uint32_t l, const TopoDS_Vertex& start) {
      std::vector<TopoDS_Edge> out;
      const Loop& lp = body.loops[l];
      for (std::uint32_t c = lp.first_coedge; c < lp.first_coedge + lp.coedge_count && c < body.coedges.size(); ++c) {
        const Coedge& ce = body.coedges[c];
        if (ce.edge < pieces.size() && !pieces[ce.edge].empty()) {
          if (ce.forward) {
            out.insert(out.end(), pieces[ce.edge].begin(), pieces[ce.edge].end());
          } else {
            for (auto piece = pieces[ce.edge].rbegin(); piece != pieces[ce.edge].rend(); ++piece) {
              out.push_back(TopoDS::Edge(piece->Reversed()));
            }
          }
        } else if (ce.edge < edges.size() && !edges[ce.edge].IsNull()) {
          out.push_back(TopoDS::Edge(edges[ce.edge].Oriented(ce.forward ? TopAbs_FORWARD : TopAbs_REVERSED)));
        } else {
          return std::vector<TopoDS_Edge>();
        }
      }
      for (std::size_t k = 0; k < out.size(); ++k) {
        if (TopExp::FirstVertex(out[k], true).IsSame(start)) {
          std::rotate(out.begin(), out.begin() + static_cast<std::ptrdiff_t>(k), out.end());
          return out;
        }
      }
      return std::vector<TopoDS_Edge>();
    };
    // A cap's seam the builder puts in (plan_pole_seam): its loop from the
    // cut, the surface's line from there to the tip, the tip's degenerated
    // edge along the closed way, and the line back, one wire.
    bool cap_built = false;
    if (const auto plan = pole_plans.find(i); plan != pole_plans.end()) {
      const PoleSeamPlan& p = plan->second;
      const TopoDS_Vertex cut = vertex_at({p.edge, p.t});
      std::vector<TopoDS_Edge> loop = cut.IsNull() ? std::vector<TopoDS_Edge>() : loop_from(p.loop, cut);
      const Handle(Geom_BSplineSurface) spline = Handle(Geom_BSplineSurface)::DownCast(surface);
      if (!loop.empty() && !spline.IsNull() && p.tip < vertices.size()) {
        const bool v_closed = p.side.constant_u;
        const double period = v_closed ? spline->VPeriod() : spline->UPeriod();
        // The cut's other parameter (across the closed way) and the tip's.
        const Handle(ShapeAnalysis_Surface) analysis = new ShapeAnalysis_Surface(spline);
        const gp_Pnt2d cut_uv = analysis->ValueOfUV(BRep_Tool::Pnt(cut), tol);
        const double from = v_closed ? cut_uv.X() : cut_uv.Y();
        const double to = p.side.at;
        // As built (forward on the surface): a reversed face's loop runs back.
        const double winding = f.reversed ? -p.winding : p.winding;
        if (f.reversed) {
          std::reverse(loop.begin(), loop.end());
          for (TopoDS_Edge& e : loop) {
            e.Reverse();
          }
        }
        // The line at the closed parameter `at`, along the other one; its
        // curve on the face after the loop (at + winding) and before it.
        const Handle(Geom_Curve) line = v_closed ? spline->VIso(p.at) : spline->UIso(p.at);
        const auto across = [&](double closed, double other0, double dir) -> Handle(Geom2d_Curve) {
          return v_closed ? Handle(Geom2d_Curve)(new Geom2d_Line(gp_Pnt2d(other0, closed), gp_Dir2d(dir, 0.0)))
                          : Handle(Geom2d_Curve)(new Geom2d_Line(gp_Pnt2d(closed, other0), gp_Dir2d(0.0, dir)));
        };
        // The edge runs with its curve's parameter: from the cut to the tip
        // where that rises, else from the tip to the cut.
        const bool rising = to > from;
        TopoDS_Edge seam;
        builder.MakeEdge(seam, line, tol);
        builder.Add(seam, (rising ? cut : vertices[p.tip]).Oriented(TopAbs_FORWARD));
        builder.Add(seam, (rising ? vertices[p.tip] : cut).Oriented(TopAbs_REVERSED));
        const Handle(Geom2d_Curve) after = across(p.at + winding, 0.0, 1.0);
        const Handle(Geom2d_Curve) before = across(p.at, 0.0, 1.0);
        // The way from the cut to the tip comes after the loop: forward
        // where the edge rises.
        builder.UpdateEdge(seam, rising ? after : before, rising ? before : after, face, tol);
        builder.Range(seam, std::min(from, to), std::max(from, to));
        // The tip's edge from (tip, at + winding) back to (tip, at).
        TopoDS_Edge tip;
        builder.MakeEdge(tip);
        builder.Add(tip, vertices[p.tip].Oriented(TopAbs_FORWARD));
        builder.Add(tip, vertices[p.tip].Oriented(TopAbs_REVERSED));
        const Handle(Geom2d_Curve) along =
            v_closed ? Handle(Geom2d_Curve)(new Geom2d_Line(gp_Pnt2d(to, p.at + winding),
                                                            gp_Dir2d(0.0, winding > 0.0 ? -1.0 : 1.0)))
                     : Handle(Geom2d_Curve)(new Geom2d_Line(gp_Pnt2d(p.at + winding, to),
                                                            gp_Dir2d(winding > 0.0 ? -1.0 : 1.0, 0.0)));
        builder.UpdateEdge(tip, along, face, tol);
        builder.Range(tip, 0.0, period);
        builder.Degenerated(tip, true);
        TopoDS_Wire wire;
        builder.MakeWire(wire);
        for (const TopoDS_Edge& e : loop) {
          builder.Add(wire, e);
        }
        builder.Add(wire, rising ? seam : TopoDS::Edge(seam.Reversed()));
        builder.Add(wire, tip);
        builder.Add(wire, rising ? TopoDS::Edge(seam.Reversed()) : seam);
        wire.Closed(true);
        builder.Add(face, wire);
        ++wires;
        seam_loops[0] = p.loop;
        cap_built = true;
      }
    }
    if (const auto plan = seam_plans.find(i); plan != seam_plans.end()) {
      const SeamPlan& p = plan->second;
      const TopoDS_Vertex va = p.cuts.size() == 2 ? vertex_at(p.cuts[0]) : TopoDS_Vertex();
      const TopoDS_Vertex vb = p.cuts.size() == 2 ? vertex_at(p.cuts[1]) : TopoDS_Vertex();
      const std::vector<TopoDS_Edge> a = va.IsNull() ? std::vector<TopoDS_Edge>() : loop_from(p.loops[0], va);
      const std::vector<TopoDS_Edge> b = vb.IsNull() ? std::vector<TopoDS_Edge>() : loop_from(p.loops[1], vb);
      const Handle(Geom_CylindricalSurface) cylinder = Handle(Geom_CylindricalSurface)::DownCast(surface);
      const Handle(Geom_ConicalSurface) cone = Handle(Geom_ConicalSurface)::DownCast(surface);
      const gp_Pnt pa = va.IsNull() ? gp_Pnt() : BRep_Tool::Pnt(va);
      const gp_Pnt pb = vb.IsNull() ? gp_Pnt() : BRep_Tool::Pnt(vb);
      if (!a.empty() && !b.empty() && (!cylinder.IsNull() || !cone.IsNull()) && pa.Distance(pb) > tol) {
        double ua = 0.0;
        double sa = 0.0;
        double ub = 0.0;
        double sb = 0.0;
        if (!cylinder.IsNull()) {
          ElSLib::Parameters(cylinder->Cylinder(), pa, ua, sa);
          ElSLib::Parameters(cylinder->Cylinder(), pb, ub, sb);
        } else {
          ElSLib::Parameters(cone->Cone(), pa, ua, sa);
          ElSLib::Parameters(cone->Cone(), pb, ub, sb);
        }
        const double length = pa.Distance(pb);
        const Handle(Geom_Curve) line = new Geom_Line(pa, gp_Dir(gp_Vec(pa, pb)));
        TopoDS_Edge seam;
        builder.MakeEdge(seam, line, tol);
        builder.Add(seam, va.Oriented(TopAbs_FORWARD));
        builder.Add(seam, vb.Oriented(TopAbs_REVERSED));
        const gp_Dir2d along(0.0, sb >= sa ? 1.0 : -1.0);
        const Handle(Geom2d_Curve) at_start = new Geom2d_Line(gp_Pnt2d(0.0, sa), along);
        const Handle(Geom2d_Curve) at_period = new Geom2d_Line(gp_Pnt2d(surface->UPeriod(), sa), along);
        builder.UpdateEdge(seam, at_start, at_period, face, tol);
        builder.Range(seam, 0.0, length);
        std::vector<TopoDS_Edge> sequence(a);
        sequence.push_back(seam);
        sequence.insert(sequence.end(), b.begin(), b.end());
        sequence.push_back(TopoDS::Edge(seam.Reversed()));
        TopoDS_Wire wire;
        builder.MakeWire(wire);
        // (Built forward on the surface: a reversed face's wire runs back.)
        if (f.reversed) {
          for (auto e = sequence.rbegin(); e != sequence.rend(); ++e) {
            builder.Add(wire, e->Reversed());
          }
        } else {
          for (const TopoDS_Edge& e : sequence) {
            builder.Add(wire, e);
          }
        }
        wire.Closed(true);
        builder.Add(face, wire);
        ++wires;
        seam_loops[0] = p.loops[0];
        seam_loops[1] = p.loops[1];
      }
    }
    for (std::uint32_t l = f.first_loop; l < f.first_loop + f.loop_count && l < body.loops.size(); ++l) {
      if (l == seam_loops[0] || l == seam_loops[1]) {
        continue;
      }
      const Loop& lp = body.loops[l];
      TopoDS_Wire wire;
      builder.MakeWire(wire);
      int added = 0;
      // The loop's edges in order, a stretch run there and straight back
      // (one edge, then itself reversed: the slits above) left out.
      std::vector<TopoDS_Edge> in_order;
      const auto take = [&](const TopoDS_Edge& e) {
        if (!in_order.empty() && in_order.back().IsSame(e) && in_order.back().Orientation() != e.Orientation()) {
          in_order.pop_back();
        } else {
          in_order.push_back(e);
        }
      };
      for (std::uint32_t c = lp.first_coedge; c < lp.first_coedge + lp.coedge_count && c < body.coedges.size(); ++c) {
        const Coedge& ce = body.coedges[c];
        const std::vector<TopoDS_Edge>* chain =
            preset != nullptr && ce.edge < preset->chains.size() && !preset->chains[ce.edge].empty()
                ? &preset->chains[ce.edge]
                : (ce.edge < pieces.size() && !pieces[ce.edge].empty() ? &pieces[ce.edge] : nullptr);
        if (chain == nullptr && (ce.edge >= edges.size() || edges[ce.edge].IsNull())) {
          complete = false;
          continue;
        }
        // The face is built forward on its surface and reversed at the end,
        // so its edges are stored relative to the surface normal.
        TopAbs_Orientation o = ce.forward ? TopAbs_FORWARD : TopAbs_REVERSED;
        if (f.reversed) {
          o = TopAbs::Reverse(o);
        }
        if (chain == nullptr) {
          take(TopoDS::Edge(edges[ce.edge].Oriented(o)));
        } else if (o == TopAbs_FORWARD) {
          for (const TopoDS_Edge& piece : *chain) {
            take(piece);
          }
        } else {
          for (auto piece = chain->rbegin(); piece != chain->rend(); ++piece) {
            take(TopoDS::Edge(piece->Reversed()));
          }
        }
        ++added;
      }
      // Round the loop's end to its start too.
      while (in_order.size() > 1 && in_order.front().IsSame(in_order.back()) &&
             in_order.front().Orientation() != in_order.back().Orientation()) {
        in_order.pop_back();
        in_order.erase(in_order.begin());
      }
      if (options.contact_isos && body.surfaces[f.surface].kind == kSurfaceRollingBall) {
        contact_iso_curves(face, surface, in_order, tol);
        // Where two edges on the two contact lines meet at a vertex on a
        // side of the surface that is one point (the blend's section of no
        // length where its contacts meet), a degenerated edge along that
        // side between them.
        const auto ends = [&](const TopoDS_Edge& e, gp_Pnt2d& start, gp_Pnt2d& end) {
          double a = 0.0;
          double b = 0.0;
          const Handle(Geom2d_Curve) pc = BRep_Tool::CurveOnSurface(e, face, a, b);
          if (pc.IsNull()) {
            return false;
          }
          const bool forward = e.Orientation() == TopAbs_FORWARD;
          start = pc->Value(forward ? a : b);
          end = pc->Value(forward ? b : a);
          return true;
        };
        std::vector<TopoDS_Edge> closed;
        const std::size_t count = in_order.size();
        for (std::size_t k = 0; k < count; ++k) {
          const TopoDS_Edge& e = in_order[k];
          closed.push_back(e);
          const TopoDS_Edge& next = in_order[(k + 1) % count];
          gp_Pnt2d s0;
          gp_Pnt2d e0;
          gp_Pnt2d s1;
          gp_Pnt2d e1;
          if (count < 2 || !ends(e, s0, e0) || !ends(next, s1, e1) || e0.Distance(s1) <= 1e-9) {
            continue;
          }
          const TopoDS_Vertex at_end = TopExp::LastVertex(e, true);
          CollapsedSide side;
          if (at_end.IsNull() || !collapsed_side(surface, BRep_Tool::Pnt(at_end), 0.01, side) ||
              side.constant_u || std::abs(e0.Y() - side.at) > 1e-6 || std::abs(s1.Y() - side.at) > 1e-6) {
            continue;
          }
          TopoDS_Edge across;
          builder.MakeEdge(across);
          builder.Add(across, at_end.Oriented(TopAbs_FORWARD));
          builder.Add(across, at_end.Oriented(TopAbs_REVERSED));
          const double du = s1.X() - e0.X();
          builder.UpdateEdge(across, new Geom2d_Line(e0, gp_Dir2d(du > 0.0 ? 1.0 : -1.0, 0.0)), face, tol);
          builder.Range(across, 0.0, std::abs(du));
          builder.Degenerated(across, true);
          closed.push_back(across);
        }
        in_order = closed;
      }
      for (const TopoDS_Edge& e : in_order) {
        builder.Add(wire, e);
      }
      if (added > 0 && !in_order.empty()) {
        wire.Closed(complete);
        builder.Add(face, wire);
        ++wires;
      }
    }
    // A face whose loops all lost every edge would be its whole surface,
    // unbounded on a plane or a cylinder (mitcad#589: a body of such faces
    // came in as a solid of infinite planes): it is not built.
    if (f.loop_count > 0 && wires == 0) {
      ++report.faces_failed;
      note(report, "face " + std::to_string(i) + ": none of its loops could be built");
      continue;
    }
    // Point loops: a degenerated edge at the apex of a cone or the pole of
    // a sphere or of a surface of revolution, or along a side of a B-spline
    // surface that is one point, on the side of the face's other vertices
    // (none where the cap's seam and tip edge are built above).
    for (std::uint32_t k = cap_built ? f.first_point_loop + f.point_loop_count : f.first_point_loop;
         k < f.first_point_loop + f.point_loop_count && k < body.point_loops.size(); ++k) {
      const std::uint32_t vi = body.point_loops[k];
      double v = 0.0;
      double u_face = 0.0;
      double v_face = 0.0;
      bool other = false;
      for (TopExp_Explorer ex(face, TopAbs_VERTEX); ex.More() && !other && vi < vertices.size(); ex.Next()) {
        const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(ex.Current()));
        if (p.Distance(BRep_Tool::Pnt(vertices[vi])) > 10.0 * tol) {
          GeomAPI_ProjectPointOnSurf projection(p, surface);
          if (projection.NbPoints() > 0) {
            projection.LowerDistanceParameters(u_face, v_face);
            other = true;
          }
        }
      }
      // Or a side of a B-spline surface that is one point (a dome's or a
      // spindle's tip, mitcad#2929).
      CollapsedSide side;
      if (other && vi < vertices.size() && collapsed_side(surface, BRep_Tool::Pnt(vertices[vi]), 10.0 * tol, side)) {
        TopoDS_Wire wire;
        builder.MakeWire(wire);
        builder.Add(wire, collapsed_side_edge(face, vertices[vi], side, side.constant_u ? u_face : v_face, tol));
        wire.Closed(true);
        builder.Add(face, wire);
        continue;
      }
      if (!other || !singular_v(surface, BRep_Tool::Pnt(vertices[vi]), 10.0 * tol, v)) {
        note(report, "face " + std::to_string(i) + ": point loop not at a cone apex or a pole");
        continue;
      }
      // On a surface periodic in v (the revolution of a circle) the face
      // reaches the pole along the meridian without crossing the axis.
      if (surface->IsVPeriodic()) {
        v = pole_beyond(surface, v, v_face);
      }
      TopoDS_Wire wire;
      builder.MakeWire(wire);
      builder.Add(wire, singular_edge(face, vertices[vi], v, v_face, tol));
      wire.Closed(true);
      builder.Add(face, wire);
    }
    if (!complete) {
      note(report, "face " + std::to_string(i) + " has edges that could not be built");
    }
    // Its edges' curves on it where healing would search the whole surface
    // for them (mitcad#4954).
    // (Or those it was given when it was walked before, mitcad#6072.)
    if (options.fix && walkable(surface)) {
      const auto walk_start = std::chrono::steady_clock::now();
      const CountedSteps counted(build_clock.walk);
      std::optional<WalkedFaces::Key> key;
      std::optional<WalkedFaces::Curves> before;
      if (options.walked && face_keys[i]) {
        key = walked_key(*face_keys[i], face, tol);
        before = options.walked->find(*key);
      }
      if (before) {
        const int given = give_curves(face, *before);
        report.walked_curves += given;
        report.walked_before += given;
      } else {
        const std::vector<bool> had = key ? edges_with_curves(face) : std::vector<bool>();
        const int given = walk_face_curves(face, surface, tol);
        report.walked_curves += given;
        // (Kept also where it gave none: healing's, as before.)
        if (key) {
          options.walked->keep(*key, curves_given(face, had));
        }
      }
      build_clock.loops += seconds_since(walk_start);
    }
    if (f.reversed) {
      face.Reverse();
    }
    faces[i] = face;
  }

  if (built != nullptr) {
    built->vertices = vertices;
    built->edges = edges;
    built->faces = faces;
    built->chains = preset != nullptr ? preset->chains : pieces;
  }

  // Lumps: solids when all their shells are closed, otherwise shells.
  std::vector<std::vector<TopoDS_Shell>> lump_shells(body.lump_count);
  std::vector<bool> lump_closed(body.lump_count, true);
  for (const Shell& s : body.shells) {
    if (s.lump >= body.lump_count) {
      throw std::runtime_error("shell refers to a missing lump");
    }
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    int added = 0;
    for (std::uint32_t k = s.first_face; k < s.first_face + s.face_count && k < body.shell_faces.size(); ++k) {
      const std::uint32_t fi = body.shell_faces[k];
      if (fi < faces.size() && !faces[fi].IsNull()) {
        builder.Add(shell, faces[fi]);
        ++added;
      } else {
        lump_closed[s.lump] = false;
      }
    }
    if (added == 0) {
      continue;
    }
    shell.Closed(s.closed);
    if (!s.closed) {
      lump_closed[s.lump] = false;
    }
    lump_shells[s.lump].push_back(shell);
  }
  std::vector<TopoDS_Shape> parts;
  all_solid = body.lump_count > 0;
  for (std::uint32_t l = 0; l < body.lump_count; ++l) {
    if (lump_shells[l].empty()) {
      all_solid = false;
      continue;
    }
    if (lump_closed[l]) {
      TopoDS_Solid solid;
      builder.MakeSolid(solid);
      for (const TopoDS_Shell& s : lump_shells[l]) {
        builder.Add(solid, s);
      }
      parts.push_back(solid);
    } else {
      all_solid = false;
      for (const TopoDS_Shell& s : lump_shells[l]) {
        parts.push_back(s);
      }
    }
  }
  if (parts.size() == 1) {
    return parts.front();
  }
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const TopoDS_Shape& p : parts) {
    builder.Add(compound, p);
  }
  return compound;
}

TopoDS_Shape apply_transform(const TopoDS_Shape& shape, const std::vector<double>& m) {
  if (m.empty()) {
    return shape;
  }
  if (m.size() != 12) {
    throw std::runtime_error("transform needs 12 values");
  }
  gp_Trsf trsf;
  trsf.SetValues(m[0], m[1], m[2], m[9], m[3], m[4], m[5], m[10], m[6], m[7], m[8], m[11]);
  return shape.Moved(TopLoc_Location(trsf));
}

// Each face's wires restarted at their longest edge (the same edges in the
// same cyclic order). OCCT tells whether one wire of a face lies inside
// another (BRepCheck_Face, and ShapeFix's orientation of wires) by the
// middle of the first of its edges that is not tiny: a hole whose side
// touches the face's boundary, starting with a short arc at the touching
// point a hair outside it, was taken for lying outside the boundary.
TopoDS_Shape wires_from_longest_edge(const TopoDS_Shape& shape) {
  const Handle(ShapeBuild_ReShape) context = new ShapeBuild_ReShape();
  BRep_Builder builder;
  bool changed = false;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face forward = TopoDS::Face(f.Current().Oriented(TopAbs_FORWARD));
    for (TopExp_Explorer w(forward, TopAbs_WIRE); w.More(); w.Next()) {
      const TopoDS_Wire wire = TopoDS::Wire(w.Current().Oriented(TopAbs_FORWARD));
      std::vector<TopoDS_Edge> edges;
      for (BRepTools_WireExplorer e(wire, forward); e.More(); e.Next()) {
        edges.push_back(e.Current());
      }
      int all = 0;
      for (TopExp_Explorer e(wire, TopAbs_EDGE); e.More(); e.Next()) {
        ++all;
      }
      // (A wire the explorer cannot follow edge by edge stays as it is.)
      if (edges.size() < 2 || static_cast<int>(edges.size()) != all) {
        continue;
      }
      std::size_t best = 0;
      double longest = -1.0;
      for (std::size_t i = 0; i < edges.size(); ++i) {
        const double length =
            BRep_Tool::Degenerated(edges[i]) ? 0.0 : GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edges[i]));
        if (length > longest) {
          longest = length;
          best = i;
        }
      }
      if (best == 0) {
        continue;
      }
      TopoDS_Wire rotated;
      builder.MakeWire(rotated);
      for (std::size_t k = 0; k < edges.size(); ++k) {
        builder.Add(rotated, edges[(best + k) % edges.size()]);
      }
      rotated.Closed(wire.Closed());
      context->Replace(wire, rotated);
      changed = true;
    }
  }
  return changed ? context->Apply(shape) : shape;
}

// Whether the check finds a shell of the shape with a face oriented against
// its neighbours (BRepCheck_BadOrientationOfSubshape on the shell in its
// solid: an edge two of its faces run along the same way, mitcad#5204).
bool has_misoriented_faces(const TopoDS_Shape& shape) {
  const BRepCheck_Analyzer analyzer(shape, true, true);
  for (TopExp_Explorer ex(shape, TopAbs_SHELL); ex.More(); ex.Next()) {
    const Handle(BRepCheck_Result)& result = analyzer.Result(ex.Current());
    if (result.IsNull()) {
      continue;
    }
    for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
      for (const BRepCheck_Status status : result->StatusOnShape()) {
        if (status == BRepCheck_BadOrientationOfSubshape) {
          return true;
        }
      }
    }
  }
  return false;
}

// Orients every solid so that its material is inside; returns the result.
TopoDS_Shape orient_solids(const TopoDS_Shape& shape) {
  if (shape.ShapeType() == TopAbs_SOLID) {
    TopoDS_Solid solid = TopoDS::Solid(shape);
    BRepLib::OrientClosedSolid(solid);
    return solid;
  }
  if (shape.ShapeType() != TopAbs_COMPOUND) {
    return shape;
  }
  BRep_Builder builder;
  TopoDS_Compound out;
  builder.MakeCompound(out);
  for (TopoDS_Iterator it(shape); it.More(); it.Next()) {
    builder.Add(out, orient_solids(it.Value()));
  }
  return out;
}

// OCCT's progress of the build passed on to BuildOptions::progress, each
// time it has advanced by a ten-thousandth of the work (ShapeFix advances
// face by face). It asks to stop once BuildOptions::stopped says so.
class Advance final : public Message_ProgressIndicator {
public:
  Advance(const std::function<void()>& progress, const std::function<bool()>& stopped)
      : m_progress(progress), m_stopped(stopped) {}

protected:
  bool UserBreak() override { return m_stopped && m_stopped(); }

  void Show(const Message_ProgressScope&, const bool) override {
    // (Called under the indicator's lock, never at once.)
    const double position = GetPosition();
    if (position >= m_shown + kStep) {
      m_shown = position;
      m_progress();
    }
  }

private:
  static constexpr double kStep = 1e-4;
  const std::function<void()>& m_progress;
  const std::function<bool()>& m_stopped;
  double m_shown = 0.0;
};

// Whether two wires of a face share a vertex.
bool has_touching_wires(const TopoDS_Shape& shape) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> seen;
    for (TopoDS_Iterator w(f.Current()); w.More(); w.Next()) {
      NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> own;
      TopExp::MapShapes(w.Value(), TopAbs_VERTEX, own);
      for (int i = 1; i <= own.Extent(); ++i) {
        if (seen.Contains(own(i))) {
          return true;
        }
      }
      for (int i = 1; i <= own.Extent(); ++i) {
        seen.Add(own(i));
      }
    }
  }
  return false;
}

// Whether an edge bounds more than two faces of a shell (non-manifold).
bool has_crowded_edges(const TopoDS_Shape& shape) {
  for (TopExp_Explorer s(shape, TopAbs_SHELL); s.More(); s.Next()) {
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
    TopExp::MapShapesAndUniqueAncestors(s.Current(), TopAbs_EDGE, TopAbs_FACE, faces);
    for (int i = 1; i <= faces.Extent(); ++i) {
      if (faces(i).Extent() > 2) {
        return true;
      }
    }
  }
  return false;
}

// ShapeFix's healing of the built shape; `intersecting_wires`: with its
// repair of wires that intersect; `orient_shells`: shells oriented by
// ShapeFix, which splits them at edges of more than two of their faces;
// `context`: set to what it replaced, when given; `keep_wires`: the wires
// kept in the direction they were built in (the model's: each face on
// their left), not reoriented by ShapeFix.
TopoDS_Shape heal(const TopoDS_Shape& shape, const BuildOptions& options, bool intersecting_wires,
                  bool orient_shells, Handle(ShapeBuild_ReShape)* context = nullptr, bool keep_wires = false) {
  Handle(ShapeFix_Shape) fix = new ShapeFix_Shape(shape);
  fix->SetPrecision(options.tolerance);
  fix->SetMaxTolerance(kMaxTolerance);
  // Keep the face orientations of the model, so that the raw volume
  // shows whether they are right; solids are oriented afterwards.
  // (Wires inside a face may still be reoriented.)
  fix->FixShellTool()->FixOrientationMode() = 0;
  fix->FixSolidTool()->FixShellOrientationMode() = 0;
  fix->FixSolidTool()->CreateOpenSolidMode() = false;
  if (!intersecting_wires) {
    fix->FixFaceTool()->FixIntersectingWiresMode() = 0;
  }
  if (orient_shells) {
    fix->FixShellTool()->FixOrientationMode() = 1;
    fix->FixSolidTool()->FixShellOrientationMode() = 1;
  }
  if (keep_wires) {
    fix->FixFaceTool()->FixOrientationMode() = 0;
  }
  occ::handle<Message_ProgressIndicator> advance;
  if (options.progress) {
    advance = new Advance(options.progress, options.stopped);
  }
  fix->Perform(Message_ProgressIndicator::Start(advance));
  if (options.stopped && options.stopped()) {
    // (Healed in part; the build ends without a shape, `build_into`.)
    throw std::runtime_error("the build was stopped");
  }
  geometry::detail::fail_occt_allocation_if_asked("heal");
  if (context != nullptr) {
    *context = fix->Context();
  }
  return fix->Shape();
}

// The shape healed with its wires as built, each then starting at its
// longest edge. ShapeFix reorients the wires of a face it takes for the
// wrong way round, but the builder adds every wire in the model's
// direction, its face on its left. It misjudges a hole whose side touches
// the face's boundary a hair outside it (by about 1e-8 mm): it takes the
// hole for a second boundary and reverses it, and the face's wires nest the
// wrong way once its solid is oriented (mitcad#2929: three bodies). Healed
// with the wires kept, such a face still failed OCCT's check, which tells a
// wire inside another by the middle of its first edge that is not tiny,
// here a short arc at the touching point (wires_from_longest_edge).
TopoDS_Shape heal_keeping_wires(const TopoDS_Shape& shape, const BuildOptions& options) {
  return wires_from_longest_edge(heal(shape, options, true, false, nullptr, true));
}

// The largest tolerance (mm) `widen_cusps` gives a vertex.
constexpr double kMaxCuspTolerance = 0.05;

// Two edges of a loop that leave their shared vertex in the same direction
// (a cusp: an arc tangent to a short arc that turns back along it) stay
// within the tolerance of each other for a while beyond the vertex, and
// OCCT then takes the loop for self-intersecting. The tolerance of such a
// vertex is raised (doubled, up to kMaxCuspTolerance) until its edges no
// longer cross outside it; a vertex whose edges still cross at that
// tolerance keeps its own. The number of vertices raised, and the largest
// tolerance given in `widest`.
int widen_cusps(const TopoDS_Shape& shape, double& widest) {
  NCollection_IndexedDataMap<TopoDS_Shape, double, TopTools_ShapeMapHasher> raised; // vertex -> its own
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
      for (int round = 0; round < 64; ++round) {
        Handle(BRepCheck_Wire) check = new BRepCheck_Wire(TopoDS::Wire(w.Current()));
        TopoDS_Edge e1;
        TopoDS_Edge e2;
        if (check->SelfIntersect(face, e1, e2, false) != BRepCheck_SelfIntersectingWire || e1.IsNull() ||
            e2.IsNull()) {
          break;
        }
        TopoDS_Vertex shared;
        if (!TopExp::CommonVertex(e1, e2, shared)) {
          break;
        }
        const double tolerance = 2.0 * BRep_Tool::Tolerance(shared);
        if (tolerance > kMaxCuspTolerance) {
          // Not a cusp: the vertex keeps its own tolerance.
          if (const double* own = raised.Seek(shared)) {
            Handle(BRep_TVertex)::DownCast(shared.TShape())->Tolerance(*own);
            raised.RemoveKey(shared);
          }
          break;
        }
        if (!raised.Contains(shared)) {
          raised.Add(shared, BRep_Tool::Tolerance(shared));
        }
        BRep_Builder().UpdateVertex(shared, tolerance);
      }
    }
  }
  for (int i = 1; i <= raised.Extent(); ++i) {
    widest = std::max(widest, BRep_Tool::Tolerance(TopoDS::Vertex(raised.FindKey(i))));
  }
  return raised.Extent();
}

} // namespace

// Reusing what the builds of a body's other states healed (mitcad#181).

namespace reuse {

// The content of a part's data: two independent 64-bit hashes.
struct Key {
  std::uint64_t a = 0;
  std::uint64_t b = 0;
  bool operator==(const Key& other) const { return a == other.a && b == other.b; }
};

struct KeyHash {
  std::size_t operator()(const Key& k) const { return static_cast<std::size_t>(k.a ^ (k.b >> 1)); }
};

std::uint64_t mix(std::uint64_t x) {
  x ^= x >> 30;
  x *= 0xbf58476d1ce4e5b9ULL;
  x ^= x >> 27;
  x *= 0x94d049bb133111ebULL;
  x ^= x >> 31;
  return x;
}

class Hasher {
public:
  void add(std::uint64_t v) {
    m_a = mix(m_a ^ v);
    m_b = mix(m_b + v * 0x9e3779b97f4a7c15ULL + 0x632be59bd9b4e019ULL);
  }
  void add(double d) {
    // (The same for 0 and -0.)
    std::uint64_t u = 0;
    if (d != 0.0) {
      std::memcpy(&u, &d, sizeof u);
    }
    add(u);
  }
  void add(const Key& k) {
    add(k.a);
    add(k.b);
  }
  Key key() const { return Key{m_a, m_b}; }

private:
  std::uint64_t m_a = 0xcbf29ce484222325ULL;
  std::uint64_t m_b = 0x84222325cbf29ce4ULL;
};

// The keys of a body's parts by index; a face whose data refers to parts
// that are not there has none (`face_ok`).
struct BodyKeys {
  std::vector<Key> vertices;
  std::vector<Key> edges;
  std::vector<Key> faces;
  std::vector<bool> face_ok;
};

Key geometry_key(const Body& body, const Geometry& g) {
  Hasher h;
  h.add(static_cast<std::uint64_t>(static_cast<std::int64_t>(g.kind)));
  h.add(static_cast<std::uint64_t>(g.int_count));
  for (std::uint32_t i = 0; i < g.int_count && g.int_offset + i < body.ints.size(); ++i) {
    h.add(static_cast<std::uint64_t>(static_cast<std::int64_t>(body.ints[g.int_offset + i])));
  }
  h.add(static_cast<std::uint64_t>(g.real_count));
  for (std::uint32_t i = 0; i < g.real_count && g.real_offset + i < body.reals.size(); ++i) {
    h.add(body.reals[g.real_offset + i]);
  }
  return h.key();
}

BodyKeys body_keys(const Body& body) {
  BodyKeys keys;
  keys.vertices.resize(body.vertices.size() / 4);
  for (std::size_t i = 0; i < keys.vertices.size(); ++i) {
    Hasher h;
    for (int k = 0; k < 4; ++k) {
      h.add(body.vertices[4 * i + k]);
    }
    keys.vertices[i] = h.key();
  }
  std::vector<Key> curves(body.curves.size());
  for (std::size_t i = 0; i < curves.size(); ++i) {
    curves[i] = geometry_key(body, body.curves[i]);
  }
  keys.edges.resize(body.edges.size());
  std::vector<bool> edge_ok(body.edges.size(), true);
  for (std::size_t i = 0; i < body.edges.size(); ++i) {
    const Edge& e = body.edges[i];
    if (e.curve >= curves.size() || e.v0 >= keys.vertices.size() || e.v1 >= keys.vertices.size()) {
      edge_ok[i] = false;
      continue;
    }
    Hasher h;
    h.add(curves[e.curve]);
    h.add(keys.vertices[e.v0]);
    h.add(keys.vertices[e.v1]);
    h.add(e.t0);
    h.add(e.t1);
    h.add(e.tolerance);
    keys.edges[i] = h.key();
  }
  keys.faces.resize(body.faces.size());
  keys.face_ok.assign(body.faces.size(), false);
  for (std::size_t i = 0; i < body.faces.size(); ++i) {
    const Face& f = body.faces[i];
    if (f.surface >= body.surfaces.size()) {
      continue;
    }
    Hasher h;
    h.add(geometry_key(body, body.surfaces[f.surface]));
    h.add(static_cast<std::uint64_t>(f.reversed));
    h.add(static_cast<std::uint64_t>(f.double_sided));
    h.add(static_cast<std::uint64_t>(f.loop_count));
    bool ok = true;
    for (std::uint32_t l = f.first_loop; l < f.first_loop + f.loop_count; ++l) {
      if (l >= body.loops.size()) {
        ok = false;
        break;
      }
      const Loop& lp = body.loops[l];
      h.add(static_cast<std::uint64_t>(lp.coedge_count));
      for (std::uint32_t c = lp.first_coedge; c < lp.first_coedge + lp.coedge_count; ++c) {
        if (c >= body.coedges.size() || body.coedges[c].edge >= keys.edges.size() ||
            !edge_ok[body.coedges[c].edge]) {
          ok = false;
          break;
        }
        h.add(keys.edges[body.coedges[c].edge]);
        h.add(static_cast<std::uint64_t>(body.coedges[c].forward));
      }
    }
    h.add(static_cast<std::uint64_t>(f.point_loop_count));
    for (std::uint32_t k = f.first_point_loop; k < f.first_point_loop + f.point_loop_count; ++k) {
      if (k >= body.point_loops.size() || body.point_loops[k] >= keys.vertices.size()) {
        ok = false;
        break;
      }
      h.add(keys.vertices[body.point_loops[k]]);
    }
    keys.faces[i] = h.key();
    keys.face_ok[i] = ok;
  }
  return keys;
}

// How many times each key occurs.
std::unordered_map<Key, int, KeyHash> counts(const std::vector<Key>& keys) {
  std::unordered_map<Key, int, KeyHash> out;
  out.reserve(keys.size());
  for (const Key& k : keys) {
    ++out[k];
  }
  return out;
}

using TShapes = std::unordered_set<const TopoDS_TShape*>;

// The TShapes of a shape's sub-shapes of a type.
TShapes tshapes(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  TShapes out;
  for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
    out.insert(ex.Current().TShape().get());
  }
  return out;
}

// The edges (of the body's data) and vertices a face's data refers to.
void face_parts(const Body& body, std::size_t face, std::vector<std::uint32_t>& edges,
                std::vector<std::uint32_t>& vertices) {
  const Face& f = body.faces[face];
  for (std::uint32_t l = f.first_loop; l < f.first_loop + f.loop_count && l < body.loops.size(); ++l) {
    const Loop& lp = body.loops[l];
    for (std::uint32_t c = lp.first_coedge; c < lp.first_coedge + lp.coedge_count && c < body.coedges.size(); ++c) {
      const std::uint32_t e = body.coedges[c].edge;
      if (e < body.edges.size()) {
        edges.push_back(e);
        vertices.push_back(body.edges[e].v0);
        vertices.push_back(body.edges[e].v1);
      }
    }
  }
  for (std::uint32_t k = f.first_point_loop; k < f.first_point_loop + f.point_loop_count && k < body.point_loops.size();
       ++k) {
    vertices.push_back(body.point_loops[k]);
  }
}

} // namespace reuse

namespace {

std::vector<std::optional<WalkedFaces::Key>> stored_face_keys(const Body& body) {
  const reuse::BodyKeys keys = reuse::body_keys(body);
  std::vector<std::optional<WalkedFaces::Key>> out(keys.faces.size());
  for (std::size_t i = 0; i < out.size(); ++i) {
    if (keys.face_ok[i]) {
      out[i] = WalkedFaces::Key{keys.faces[i].a, keys.faces[i].b};
    }
  }
  return out;
}

} // namespace

struct Healed {
  // The body built (it keeps the parts below alive).
  TopoDS_Shape shape;
  std::vector<double> transform;
  double tolerance = 0.0;
  // Its faces that healing kept (as built, before the body's transform),
  // and their edges and vertices, by the keys of their data (an edge as
  // the edges healing made of it, in its direction: several where it split
  // it); parts whose key the body has more than once are left out.
  std::unordered_map<reuse::Key, TopoDS_Face, reuse::KeyHash> faces;
  std::unordered_map<reuse::Key, std::vector<TopoDS_Edge>, reuse::KeyHash> edges;
  std::unordered_map<reuse::Key, TopoDS_Vertex, reuse::KeyHash> vertices;
  // The keys of all its faces (for the trace of why few are shared).
  std::unordered_set<reuse::Key, reuse::KeyHash> all_faces;
  // Faces not kept, for the trace: healing split or removed them, they are
  // not in the body, their edges or their vertices are others.
  std::array<int, 6> lost{};
};

namespace {

// What healing put in place of `s` (`context`: what it replaced; null:
// nothing), following replacements of replacements; `s` itself when it was
// kept, null when it was removed.
TopoDS_Shape healed_value(const Handle(ShapeBuild_ReShape)& context, const TopoDS_Shape& s) {
  TopoDS_Shape value = s;
  if (context.IsNull()) {
    return value;
  }
  for (int i = 0; i < 16 && !value.IsNull() && context->IsRecorded(value); ++i) {
    const TopoDS_Shape next = context->Value(value);
    if (next.IsEqual(value)) {
      break;
    }
    value = next;
  }
  return value;
}

// The edges healing made of `piece`, in its direction: itself or what it
// put in its place, or the edges it split it into, in order along it
// (pieces of its curve); none when it removed it or made other edges of it.
std::vector<TopoDS_Edge> healed_pieces(const Handle(ShapeBuild_ReShape)& context, const TopoDS_Edge& piece) {
  const TopoDS_Shape value = healed_value(context, piece);
  if (value.IsNull()) {
    return {};
  }
  if (value.ShapeType() == TopAbs_EDGE) {
    return {TopoDS::Edge(value)};
  }
  TopLoc_Location location;
  double first = 0.0;
  double last = 0.0;
  const Handle(Geom_Curve) curve = BRep_Tool::Curve(piece, location, first, last);
  if (curve.IsNull()) {
    return {};
  }
  std::vector<std::pair<double, TopoDS_Edge>> split;
  for (TopExp_Explorer ex(value, TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
    TopLoc_Location own;
    double from = 0.0;
    double to = 0.0;
    if (BRep_Tool::Curve(edge, own, from, to) != curve || !(own == location)) {
      return {};
    }
    split.emplace_back(from, TopoDS::Edge(edge.Oriented(TopAbs_FORWARD)));
  }
  std::sort(split.begin(), split.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
  std::vector<TopoDS_Edge> out;
  for (const auto& entry : split) {
    out.push_back(entry.second);
  }
  if (piece.Orientation() == TopAbs_REVERSED) {
    std::reverse(out.begin(), out.end());
    for (TopoDS_Edge& edge : out) {
      edge.Reverse();
    }
  }
  return out;
}

// What a body built from `parts` keeps for its other states' builds: the
// faces of its data that healing left one face whose edges are what it made
// of the face's edges (`context`: what it replaced), as they are in the
// healed shape before its solids were oriented (`unoriented`), with their
// edges and vertices; `shape`, the body, keeps them alive.
std::shared_ptr<const Healed> keep_healed(const Body& body, const reuse::BodyKeys& keys, const Parts& parts,
                                          const TopoDS_Shape& unoriented, const TopoDS_Shape& shape,
                                          const Handle(ShapeBuild_ReShape)& context, const BuildOptions& options) {
  auto healed = std::make_shared<Healed>();
  healed->shape = shape;
  healed->transform = body.transform;
  healed->tolerance = options.tolerance;
  healed->all_faces.insert(keys.faces.begin(), keys.faces.end());
  std::unordered_map<const TopoDS_TShape*, TopoDS_Face> in_shape;
  for (TopExp_Explorer ex(unoriented, TopAbs_FACE); ex.More(); ex.Next()) {
    in_shape.emplace(ex.Current().TShape().get(), TopoDS::Face(ex.Current()));
  }
  // What healing made of each edge and vertex of the data (empty, null:
  // nothing usable).
  std::vector<std::vector<TopoDS_Edge>> edges(parts.edges.size());
  for (std::size_t i = 0; i < parts.edges.size(); ++i) {
    std::vector<TopoDS_Edge> pieces;
    if (i < parts.chains.size() && !parts.chains[i].empty()) {
      pieces = parts.chains[i];
    } else if (!parts.edges[i].IsNull()) {
      pieces.push_back(parts.edges[i]);
    } else {
      continue;
    }
    for (const TopoDS_Edge& piece : pieces) {
      const std::vector<TopoDS_Edge> made = healed_pieces(context, piece);
      if (made.empty()) {
        edges[i].clear();
        ++healed->lost[5];
        break;
      }
      edges[i].insert(edges[i].end(), made.begin(), made.end());
    }
    if (edges[i].size() > pieces.size()) {
      ++healed->lost[4];
    }
  }
  std::vector<TopoDS_Shape> vertices(parts.vertices.size());
  for (std::size_t i = 0; i < parts.vertices.size(); ++i) {
    if (!parts.vertices[i].IsNull()) {
      const TopoDS_Shape value = healed_value(context, parts.vertices[i]);
      if (!value.IsNull() && value.ShapeType() == TopAbs_VERTEX) {
        vertices[i] = value;
      }
    }
  }
  const auto face_counts = reuse::counts(keys.faces);
  reuse::TShapes edges_kept;
  reuse::TShapes vertices_kept;
  for (std::size_t i = 0; i < parts.faces.size(); ++i) {
    if (!keys.face_ok[i] || parts.faces[i].IsNull() || face_counts.at(keys.faces[i]) != 1) {
      continue;
    }
    const TopoDS_Shape value = healed_value(context, parts.faces[i]);
    if (value.IsNull() || value.ShapeType() != TopAbs_FACE) {
      ++healed->lost[0];
      continue;
    }
    const auto found = in_shape.find(value.TShape().get());
    if (found == in_shape.end()) {
      ++healed->lost[1];
      continue;
    }
    const TopoDS_Face& face = found->second;
    // Its edges (but the degenerated ones at singular points, which come
    // with the face) are what healing made of its data's edges, and its
    // data's vertices are among its vertices.
    std::vector<std::uint32_t> data_edges;
    std::vector<std::uint32_t> data_vertices;
    reuse::face_parts(body, i, data_edges, data_vertices);
    reuse::TShapes expected;
    bool whole = true;
    for (const std::uint32_t e : data_edges) {
      if (e >= edges.size() || edges[e].empty()) {
        whole = false;
        break;
      }
      for (const TopoDS_Edge& piece : edges[e]) {
        expected.insert(piece.TShape().get());
      }
    }
    // (Nor the seams healing added to a face on a closed surface, which
    // only the face has: thousands of round holes in a body.)
    reuse::TShapes actual;
    for (TopExp_Explorer ex(face, TopAbs_EDGE); whole && ex.More(); ex.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
      const bool own_seam = expected.count(edge.TShape().get()) == 0 && BRep_Tool::IsClosed(edge, face);
      if (!BRep_Tool::Degenerated(edge) && !own_seam) {
        actual.insert(edge.TShape().get());
      }
    }
    if (!whole || actual != expected) {
      ++healed->lost[2];
      continue;
    }
    const reuse::TShapes face_vertices = reuse::tshapes(face, TopAbs_VERTEX);
    for (const std::uint32_t v : data_vertices) {
      if (v >= vertices.size() || vertices[v].IsNull() || face_vertices.count(vertices[v].TShape().get()) == 0) {
        whole = false;
        break;
      }
    }
    if (!whole) {
      ++healed->lost[3];
      continue;
    }
    healed->faces.emplace(keys.faces[i], face);
    edges_kept.insert(expected.begin(), expected.end());
    vertices_kept.insert(face_vertices.begin(), face_vertices.end());
  }
  const auto edge_counts = reuse::counts(keys.edges);
  for (std::size_t i = 0; i < edges.size(); ++i) {
    if (!edges[i].empty() && edge_counts.at(keys.edges[i]) == 1 &&
        std::all_of(edges[i].begin(), edges[i].end(),
                    [&](const TopoDS_Edge& piece) { return edges_kept.count(piece.TShape().get()) > 0; })) {
      healed->edges.emplace(keys.edges[i], edges[i]);
    }
  }
  const auto vertex_counts = reuse::counts(keys.vertices);
  for (std::size_t i = 0; i < vertices.size(); ++i) {
    if (!vertices[i].IsNull() && vertex_counts.at(keys.vertices[i]) == 1 &&
        vertices_kept.count(vertices[i].TShape().get()) > 0) {
      healed->vertices.emplace(keys.vertices[i], TopoDS::Vertex(vertices[i]));
    }
  }
  return healed;
}

// What a build kept, for the report.
std::string kept_text(const Healed& healed) {
  return "kept " + std::to_string(healed.faces.size()) + " faces healed (not: " + std::to_string(healed.lost[0]) +
         " split or removed, " + std::to_string(healed.lost[1]) + " not in the body, " +
         std::to_string(healed.lost[2]) + " other edges, " + std::to_string(healed.lost[3]) +
         " other vertices; edges: " + std::to_string(healed.lost[4]) + " split, " + std::to_string(healed.lost[5]) +
         " not kept)";
}

// The parts of `body` taken from the base that shares the most faces with
// it, as copies (the base's shapes are shared by other builds and the
// replay, and healing the other faces changes the edges and vertices they
// share with them): false when it is less than half of the faces.
bool reused_parts(const Body& body, const reuse::BodyKeys& keys, const BuildOptions& options, Parts& preset,
                  std::vector<bool>& reused, std::string& why) {
  const auto face_counts = reuse::counts(keys.faces);
  const auto edge_counts = reuse::counts(keys.edges);
  const auto vertex_counts = reuse::counts(keys.vertices);
  // A face is taken when its data is the same as a kept face's, and its
  // edges and vertices are kept and once each in this body (so the faces
  // healed here meet it in them).
  const auto takes = [&](const Healed& base, std::size_t i) {
    if (!keys.face_ok[i] || face_counts.at(keys.faces[i]) != 1 || base.faces.count(keys.faces[i]) == 0) {
      return false;
    }
    std::vector<std::uint32_t> edges;
    std::vector<std::uint32_t> vertices;
    reuse::face_parts(body, i, edges, vertices);
    for (const std::uint32_t e : edges) {
      if (edge_counts.at(keys.edges[e]) != 1 || base.edges.count(keys.edges[e]) == 0) {
        return false;
      }
    }
    for (const std::uint32_t v : vertices) {
      if (v >= keys.vertices.size() || vertex_counts.at(keys.vertices[v]) != 1 ||
          base.vertices.count(keys.vertices[v]) == 0) {
        return false;
      }
    }
    return true;
  };
  const Healed* best = nullptr;
  std::vector<bool> best_taken;
  std::size_t best_count = 0;
  for (const auto& base : options.bases) {
    if (!base || base->transform != body.transform || base->tolerance != options.tolerance) {
      continue;
    }
    std::vector<bool> taken(body.faces.size(), false);
    std::size_t count = 0;
    for (std::size_t i = 0; i < body.faces.size(); ++i) {
      if (takes(*base, i)) {
        taken[i] = true;
        ++count;
      }
    }
    if (count > best_count) {
      best = base.get();
      best_taken = std::move(taken);
      best_count = count;
    }
  }
  if (best == nullptr || 2 * best_count < body.faces.size()) {
    // (For the trace: how many have the data of a face of a base, and how
    // many faces that base kept.)
    std::size_t same = 0;
    std::size_t kept = 0;
    for (const auto& base : options.bases) {
      std::size_t n = 0;
      for (const reuse::Key& k : keys.faces) {
        n += base->all_faces.count(k);
      }
      if (n >= same) {
        same = n;
        kept = base->faces.size();
      }
    }
    why = std::to_string(best_count) + " of " + std::to_string(body.faces.size()) + " faces shared (" +
          std::to_string(same) + " the same as a base's, which kept " + std::to_string(kept) + ")";
    return false;
  }
  // The faces taken, copied with their edges and vertices.
  BRep_Builder builder;
  TopoDS_Compound taken;
  builder.MakeCompound(taken);
  for (std::size_t i = 0; i < body.faces.size(); ++i) {
    if (best_taken[i]) {
      builder.Add(taken, best->faces.at(keys.faces[i]));
    }
  }
  BRepBuilderAPI_Copy copy(taken, true, false);
  const reuse::TShapes taken_edges = reuse::tshapes(taken, TopAbs_EDGE);
  const reuse::TShapes taken_vertices = reuse::tshapes(taken, TopAbs_VERTEX);
  preset.faces.assign(body.faces.size(), TopoDS_Face());
  preset.edges.assign(body.edges.size(), TopoDS_Edge());
  preset.chains.assign(body.edges.size(), std::vector<TopoDS_Edge>());
  preset.vertices.assign(keys.vertices.size(), TopoDS_Vertex());
  for (std::size_t i = 0; i < body.faces.size(); ++i) {
    if (best_taken[i]) {
      const TopoDS_Face& face = best->faces.at(keys.faces[i]);
      preset.faces[i] = TopoDS::Face(copy.ModifiedShape(face).Oriented(face.Orientation()));
    }
  }
  // Edges and vertices of the faces taken, also where faces healed here
  // meet them (once in this body, as the base's).
  for (std::size_t i = 0; i < body.edges.size(); ++i) {
    if (edge_counts.at(keys.edges[i]) != 1) {
      continue;
    }
    const auto found = best->edges.find(keys.edges[i]);
    if (found != best->edges.end() &&
        std::all_of(found->second.begin(), found->second.end(),
                    [&](const TopoDS_Edge& piece) { return taken_edges.count(piece.TShape().get()) > 0; })) {
      for (const TopoDS_Edge& piece : found->second) {
        preset.chains[i].push_back(TopoDS::Edge(copy.ModifiedShape(piece).Oriented(piece.Orientation())));
      }
    }
  }
  for (std::size_t i = 0; i < keys.vertices.size(); ++i) {
    if (vertex_counts.at(keys.vertices[i]) != 1) {
      continue;
    }
    const auto found = best->vertices.find(keys.vertices[i]);
    if (found != best->vertices.end() && taken_vertices.count(found->second.TShape().get()) > 0) {
      preset.vertices[i] = TopoDS::Vertex(copy.ModifiedShape(found->second).Oriented(found->second.Orientation()));
    }
  }
  reused = std::move(best_taken);
  return true;
}

} // namespace

namespace {

// ShapeFix's healing as `heal` does it (with its repair of intersecting
// wires), of the faces built here (`fresh`) only: the others are copies of
// faces healed in another state of the body (`reused`). Edges are made
// same-parameter and vertex tolerances fixed on the faces healed here, so
// also where they meet the others.
TopoDS_Shape heal_fresh(const TopoDS_Shape& shape, const BuildOptions& options, const reuse::TShapes& fresh,
                        const reuse::TShapes& reused, Handle(ShapeBuild_ReShape)& context) {
  Handle(ShapeFix_Shape) fix = new ShapeFix_Shape(shape);
  fix->SetPrecision(options.tolerance);
  fix->SetMaxTolerance(kMaxTolerance);
  fix->FixShellTool()->FixOrientationMode() = 0;
  fix->FixSolidTool()->FixShellOrientationMode() = 0;
  fix->FixSolidTool()->CreateOpenSolidMode() = false;
  fix->FixShellTool()->FixFaceMode() = 0;
  fix->FixSameParameterMode() = 0;
  fix->FixVertexTolMode() = 0;
  const Handle(ShapeFix_Face) face_fix = fix->FixFaceTool();
  face_fix->SetContext(fix->Context());
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    if (fresh.count(ex.Current().TShape().get()) == 0) {
      continue;
    }
    face_fix->Init(TopoDS::Face(ex.Current()));
    face_fix->Perform();
    if (options.progress) {
      options.progress();
    }
  }
  fix->Perform();
  geometry::detail::fail_occt_allocation_if_asked("heal");
  const TopoDS_Shape healed = fix->Shape();
  context = fix->Context();
  BRep_Builder builder;
  TopoDS_Compound changed;
  builder.MakeCompound(changed);
  for (TopExp_Explorer ex(healed, TopAbs_FACE); ex.More(); ex.Next()) {
    if (reused.count(ex.Current().TShape().get()) == 0) {
      builder.Add(changed, ex.Current());
    }
  }
  ShapeFix::SameParameter(changed, false);
  const Handle(ShapeFix_Edge) edge_fix = new ShapeFix_Edge;
  for (TopExp_Explorer f(changed, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      edge_fix->FixVertexTolerance(TopoDS::Edge(e.Current()), face);
    }
  }
  return healed;
}

// Builds the body with the faces another state's build healed (mitcad#181):
// false, leaving `result` as it is, when too few faces are shared or the
// result is not a valid solid (the body is then built as a whole).
bool build_reusing(const Body& body, const reuse::BodyKeys& keys, const BuildOptions& options,
                   BuildResult& result) {
  std::string why;
  try {
    Parts preset;
    std::vector<bool> reused;
    const auto t0 = std::chrono::steady_clock::now();
    if (!reused_parts(body, keys, options, preset, reused, why)) {
      note(result.report, "healed as a whole: " + why);
      return false;
    }
    const auto t1 = std::chrono::steady_clock::now();
    BuildResult attempt;
    BuildReport& report = attempt.report;
    Parts parts;
    bool all_solid = false;
    TopoDS_Shape shape = build_topology(body, options, report, all_solid, &preset, &parts);
    if (!all_solid) {
      note(result.report, "healed as a whole: not all solid with the faces shared");
      return false;
    }
    shape = apply_transform(shape, body.transform);
    reuse::TShapes fresh;
    reuse::TShapes taken;
    for (std::size_t i = 0; i < parts.faces.size(); ++i) {
      if (parts.faces[i].IsNull()) {
        continue;
      }
      if (reused[i]) {
        taken.insert(parts.faces[i].TShape().get());
        ++report.reused_faces;
      } else {
        fresh.insert(parts.faces[i].TShape().get());
      }
    }
    const auto t2 = std::chrono::steady_clock::now();
    Handle(ShapeBuild_ReShape) context;
    shape = heal_fresh(shape, options, fresh, taken, context);
    const auto t3 = std::chrono::steady_clock::now();
    if (count_of(shape, TopAbs_SOLID) == 0) {
      note(result.report, "healed as a whole: no solid with the faces shared");
      return false;
    }
    if (const BRepCheck_Analyzer analyzer(shape, true, true); !analyzer.IsValid()) {
      std::string problems;
      for (const std::string& p : check_problems(analyzer, shape)) {
        problems += (problems.empty() ? "" : ", ") + p;
      }
      note(result.report, "healed as a whole: not valid with " + std::to_string(report.reused_faces) +
                              " faces shared (" + problems + ")");
      return false;
    }
    report.solid = true;
    report.valid = true;
    const auto seconds = [](std::chrono::steady_clock::time_point a, std::chrono::steady_clock::time_point b) {
      return std::to_string(std::chrono::duration<double>(b - a).count()).substr(0, 5);
    };
    note(report, "taken in " + seconds(t0, t1) + " s, built in " + seconds(t1, t2) + " s, healed in " +
                     seconds(t2, t3) + " s, checked in " + seconds(t3, std::chrono::steady_clock::now()) + " s");
    const TopoDS_Shape unoriented = shape;
    shape = orient_solids(shape);
    report.built = true;
    attempt.shape = shape;
    if (options.keep) {
      attempt.healed = keep_healed(body, keys, parts, unoriented, shape, context, options);
      note(report, kept_text(*attempt.healed));
    }
    result = std::move(attempt);
    return true;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& e) {
    note(result.report, "healed as a whole: " + failure_text(e));
    return false;
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const std::exception& e) {
    note(result.report, std::string("healed as a whole: ") + e.what());
    return false;
  }
}

// Whether the import's trace is on (MITCAD_IMPORT_TRACE set).
bool build_traced() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_IMPORT_TRACE") != 0 || value == nullptr) {
      return false;
    }
    std::free(value);
    return true;
#else
    return std::getenv("MITCAD_IMPORT_TRACE") != nullptr;
#endif
  }();
  return on;
}

// The edges healing projects onto a surface for their curve on it (the
// built edges carry their 3D curves only: the stored bodies keep a curve
// in a face's parameters for a tolerant edge alone), by the surface's
// kind. Planes need none (OCCT computes it on the fly), cylinders, cones,
// spheres and tori a closed-form projection per point; the others a search
// of the whole surface for a point's first parameters (mitcad#4882). Edges
// the builder gave their curves by walking the faces' loops
// (walk_face_curves, mitcad#4954) are not counted: what is left is what
// healing still projects.
std::string projections_text(const TopoDS_Shape& shape) {
  std::map<std::string, int> counts;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    const GeomAbs_SurfaceType type = BRepAdaptor_Surface(face, false).GetType();
    if (type == GeomAbs_Plane) {
      continue;
    }
    std::string kind;
    switch (type) {
    case GeomAbs_Cylinder:
    case GeomAbs_Cone:
    case GeomAbs_Sphere:
    case GeomAbs_Torus:
      kind = "analytic";
      break;
    case GeomAbs_BSplineSurface:
    case GeomAbs_BezierSurface:
      kind = "spline";
      break;
    case GeomAbs_SurfaceOfExtrusion:
      kind = "extrusion";
      break;
    case GeomAbs_SurfaceOfRevolution:
      kind = "revolution";
      break;
    case GeomAbs_OffsetSurface:
      kind = "offset";
      break;
    default:
      kind = "other";
      break;
    }
    // (The walk leaves the faces on closed or periodic surfaces to healing:
    // counted apart, mitcad#4954.)
    if (kind == "spline" || kind == "extrusion" || kind == "offset") {
      const Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
      if (!surface.IsNull() &&
          (surface->IsUPeriodic() || surface->IsVPeriodic() || surface->IsUClosed() || surface->IsVClosed())) {
        kind = "closed " + kind;
      }
    }
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      double a = 0.0;
      double b = 0.0;
      if (!BRep_Tool::Degenerated(edge) && BRep_Tool::CurveOnSurface(edge, face, a, b).IsNull()) {
        ++counts[kind];
      }
    }
  }
  std::string text;
  for (const auto& [kind, count] : counts) {
    text += (text.empty() ? "" : ", ") + std::to_string(count) + " onto " + kind + " surfaces";
  }
  return text.empty() ? "no projections" : text + " projected";
}

// The largest tolerance of the body's edges as healed, and of the edges of
// its faces on offsets of linear extrusions (mitcad#5259: a shell's inner
// faces made as such offsets, whose edges were kept on approximations up to
// 0.072 mm off them, and healing widened their tolerances to that).
std::string edge_tolerances_text(const TopoDS_Shape& shape) {
  double largest = 0.0;
  for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
    largest = std::max(largest, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
  }
  double on_extrusions = 0.0;
  int faces = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
    if (const Handle(Geom_RectangularTrimmedSurface) trimmed =
            Handle(Geom_RectangularTrimmedSurface)::DownCast(surface);
        !trimmed.IsNull()) {
      surface = trimmed->BasisSurface();
    }
    const Handle(Geom_OffsetSurface) offset = Handle(Geom_OffsetSurface)::DownCast(surface);
    if (offset.IsNull() || Handle(Geom_SurfaceOfLinearExtrusion)::DownCast(offset->BasisSurface()).IsNull()) {
      continue;
    }
    ++faces;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      on_extrusions = std::max(on_extrusions, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
    }
  }
  std::ostringstream text;
  text << "largest edge tolerance " << largest << " mm";
  if (faces > 0) {
    text << ", on " << faces << " offsets of extrusions " << on_extrusions << " mm";
  }
  return text.str();
}

// What a body's build took, step by step: in the build's report
// (BuildReport::steps, mitcad#5286; BuildReport::build_steps in words,
// mitcad#4954), and on stderr when the import's trace is on (mitcad#4882: a
// part's stored bodies took minutes to build, in healing's projections and
// in the volume integrals).
class BuildTrace {
public:
  BuildTrace(std::size_t faces, BuildReport& report)
      : m_on(build_traced()), m_faces(faces), m_report(report), m_steps(report.steps) {}
  BuildTrace(const BuildTrace&) = delete;
  BuildTrace& operator=(const BuildTrace&) = delete;

  bool on() const { return m_on; }

  // The time since the last mark, added to `step`'s.
  void mark(const char* step) {
    const auto now = std::chrono::steady_clock::now();
    const double seconds = std::chrono::duration<double>(now - m_last).count();
    m_last = now;
    for (auto& [name, total] : m_steps) {
      if (name == step) {
        total += seconds;
        return;
      }
    }
    m_steps.emplace_back(step, seconds);
  }

  void note(std::string text) { m_notes.push_back(std::move(text)); }

  ~BuildTrace() {
    std::string text;
    for (const auto& [name, seconds] : m_steps) {
      char line[96];
      std::snprintf(line, sizeof line, "%s%s %.2f s", text.empty() ? "" : ", ", name.c_str(), seconds);
      text += line;
    }
    for (const std::string& n : m_notes) {
      text += "; " + n;
    }
    m_report.build_steps = text;
    if (m_on) {
      // In one write: the C library hands a formatted line to standard error
      // in pieces, and other threads' trace lines came between them.
      const std::string line =
          "brep build trace: a body of " + std::to_string(m_faces) + " stored faces: " + text + "\n";
      std::fwrite(line.data(), 1, line.size(), stderr);
      std::fflush(stderr);
    }
  }

private:
  bool m_on;
  std::size_t m_faces;
  BuildReport& m_report;
  std::chrono::steady_clock::time_point m_last = std::chrono::steady_clock::now();
  std::vector<std::pair<std::string, double>>& m_steps;
  std::vector<std::string> m_notes;
};

// Where the build before healing went (BuildClock), for the trace.
std::string clock_text(const BuildClock& clock) {
  char text[256];
  std::snprintf(text, sizeof text,
                "curves made in %.2f s, surfaces in %.2f s (%d rolling-ball blends walked, %.2f s), faces' loops "
                "walked in %.2f s",
                clock.curves, clock.surfaces, clock.blends, clock.blend_seconds, clock.loops);
  return text;
}

// What the projections of points onto free-form surfaces took, by the walk
// of the faces' loops or by healing (mitcad#6072): the points found from
// the one before, those of them found near it where Newton was not tried or
// failed, and the searches of the whole surface by their reason (`asked`:
// what the others are).
std::string steps_text(const char* whose, const ShapeAnalysis_Surface::StepCounts& counts, const char* asked) {
  char text[400];
  std::snprintf(text, sizeof text,
                "%s: %d points from the one before, %d of them near it without Newton (%d from a knot line of a C0 "
                "surface, %d after Newton failed); %d searches of a whole surface (%d from a knot line of a C0 "
                "surface, %d after Newton failed, %d %s)",
                whose, counts.Steps, counts.Near, counts.NearOnKnotLine, counts.Near - counts.NearOnKnotLine,
                counts.Whole, counts.WholeOnKnotLine, counts.WholeAfterNewton,
                counts.Whole - counts.WholeOnKnotLine - counts.WholeAfterNewton, asked);
  return text;
}

// build_body without its check of the memory.
void build_into(const Body& body, const BuildOptions& asked_options, BuildResult& result) {
  // The faces walked are kept for the body's further builds below, by the
  // caller's memory of them where it gives one (mitcad#6072).
  BuildOptions options = asked_options;
  if (options.fix && !options.walked) {
    options.walked = walked_faces();
  }
  BuildReport& report = result.report;
  BuildTrace trace(body.faces.size(), report);
  build_clock = BuildClock{};
  timing_blend = false;
  try {
    // Large bodies keep and reuse what was healed (mitcad#181).
    const bool reusing = options.fix && !options.measure && body.faces.size() >= options.reuse_min_faces &&
                         (options.keep || !options.bases.empty());
    reuse::BodyKeys keys;
    if (reusing) {
      keys = reuse::body_keys(body);
      if (!options.bases.empty() && build_reusing(body, keys, options, result)) {
        return;
      }
    }
    // Kept for the other states: a valid solid healed once.
    bool keep = reusing && options.keep && body.transform.empty();
    Handle(ShapeBuild_ReShape) context;
    Parts parts;
    // The shape with its solids oriented, where the healing below made it.
    TopoDS_Shape oriented;
    bool all_solid = false;
    // (The parts also tell which faces healing split, below.)
    TopoDS_Shape shape = build_topology(body, options, report, all_solid, nullptr, &parts);
    shape = apply_transform(shape, body.transform);
    trace.mark("built");
    trace.note(clock_text(build_clock));
    if (options.fix) {
      trace.note(std::to_string(report.walked_curves) + " curves on faces walked; " + projections_text(shape));
      if (report.walked_before > 0) {
        trace.note(std::to_string(report.walked_before) + " of the walked curves from the same faces walked before");
      }
      trace.note(steps_text("the walk", build_clock.walk, "for a loop's start") + ", " +
                 std::to_string(build_clock.starts_at_poles) + " starts found from the surface's poles");
      trace.mark("counted");
    }
    if (options.fix) {
      const ShapeAnalysis_Surface::StepCounts walked = build_clock.walk;
      ShapeAnalysis_Surface::StepCounts healing;
      std::optional<CountedSteps> counted(healing);
      // Two of ShapeFix's repairs leave some bodies invalid; they are
      // healed again without them when the first healing leaves them
      // invalid:
      // - Wires of a face that touch at a vertex (a hole touching the
      //   boundary): the repair of intersecting wires puts edges of no
      //   length at the touching point.
      // - Edges of more than two faces of a shell (solids touching along
      //   an edge): keeping the faces' orientation keeps the shell
      //   non-manifold; ShapeFix orients them instead, which splits the
      //   shell, when that keeps the volume.
      const bool touching = has_touching_wires(shape);
      const bool crowded = has_crowded_edges(shape);
      const int built_faces = count_of(shape, TopAbs_FACE);
      Handle(ShapeBuild_ReShape) healed_by;
      shape = heal(shape, options, true, false, &healed_by);
      trace.mark("healed");
      if (keep) {
        context = healed_by;
      }
      // Healing split a face whose missing seam it ran across the face (a
      // loop crossing the seam's line again): the body is built again with
      // those faces' seams where healing does not cut them (plan_seam), and
      // taken when that keeps the faces as built and is valid.
      std::unordered_set<std::size_t> split;
      for (std::size_t i = 0; i < parts.faces.size(); ++i) {
        if (!parts.faces[i].IsNull() &&
            count_of(healed_value(healed_by, apply_transform(parts.faces[i], body.transform)), TopAbs_FACE) > 1) {
          split.insert(i);
        }
      }
      trace.mark("healed again");
      // Each repair below under a step of its own (mitcad#5341: "healed
      // again" took 13-17 s of a valid body's 20 s build, and the report
      // did not say which repair ran).
      if (!split.empty() && count_of(shape, TopAbs_FACE) > built_faces) {
        BuildReport scratch;
        bool unused = false;
        const TopoDS_Shape again = heal(
            apply_transform(build_topology(body, options, scratch, unused, nullptr, nullptr, &split), body.transform),
            options, true, false);
        if (count_of(again, TopAbs_FACE) == built_faces && BRepCheck_Analyzer(again, true, true).IsValid()) {
          shape = again;
          keep = false;
          note(report, "healed again with the seams of faces round closed surfaces where they do not cut them");
        }
        trace.mark("healed again: seams");
      }
      // (The checks run on OCCT's thread pool, mitcad#181: checking a body
      // of 23 000 faces took 37 s on one thread, more than healing it.)
      if (touching || crowded) {
        const bool healed_valid = BRepCheck_Analyzer(shape, true, true).IsValid();
        trace.mark("checked: touching or crowded");
        if (!healed_valid) {
          BuildReport scratch;
          bool unused = false;
          TopoDS_Shape again = apply_transform(build_topology(body, options, scratch, unused), body.transform);
          again = heal(again, options, !touching, crowded);
          const auto solid_volume = [](const TopoDS_Shape& s) {
            return count_of(s, TopAbs_SOLID) > 0 ? std::abs(analysed_volume_of(orient_solids(s))) : 0.0;
          };
          if (BRepCheck_Analyzer(again, true, true).IsValid()) {
            const double before = solid_volume(shape);
            const double after = solid_volume(again);
            if (std::abs(after - before) <= 1e-6 * std::max(before, after)) {
              shape = again;
              keep = false;
              note(report, std::string("healed again") + (touching ? ", wires touching at a vertex kept" : "") +
                               (crowded ? ", shells split at edges of more than two faces" : ""));
            }
          }
          trace.mark("healed again: touching or crowded");
        }
      }
      // Valid as it is kept, its solids oriented (below): orienting a solid
      // can make a face's wires nest the wrong way where ShapeFix took a
      // hole for a second boundary; such a body is healed again keeping its
      // wires as built (heal_keeping_wires).
      const bool solids = all_solid && count_of(shape, TopAbs_SOLID) > 0;
      oriented = solids ? orient_solids(shape) : shape;
      trace.mark("oriented");
      bool valid = BRepCheck_Analyzer(oriented, true, true).IsValid();
      trace.mark("checked");
      if (!valid) {
        BuildReport scratch;
        bool unused = false;
        const TopoDS_Shape again =
            heal_keeping_wires(apply_transform(build_topology(body, options, scratch, unused), body.transform), options);
        const TopoDS_Shape oriented_again = solids ? orient_solids(again) : again;
        if (BRepCheck_Analyzer(oriented_again, true, true).IsValid()) {
          shape = again;
          oriented = oriented_again;
          keep = false;
          valid = true;
          note(report, "healed again with the wires as built");
        }
      }
      // A body with walked blends narrowing to micrometres: built again with
      // their contact edges' curves on the blend faces as the blends' iso
      // lines (contact_iso_curves).
      if (!valid) {
        BuildReport scratch;
        bool unused = false;
        BuildOptions isos = options;
        isos.contact_isos = true;
        const TopoDS_Shape again =
            heal(apply_transform(build_topology(body, isos, scratch, unused), body.transform), options, true, false);
        const TopoDS_Shape oriented_again = solids ? orient_solids(again) : again;
        if (count_of(again, TopAbs_FACE) <= built_faces && BRepCheck_Analyzer(oriented_again, true, true).IsValid()) {
          shape = again;
          oriented = oriented_again;
          keep = false;
          valid = true;
          note(report, "healed again with the blends' contact edges on their iso lines");
        }
      }
      // A face stored the other way round from its neighbours (the shell's
      // check: a sub-shape badly oriented, every face's area as stored):
      // the faces kept as the model gave them, the solid's volume is not
      // its own (a wall of 12 055 mm³ read 15 073, mitcad#5204). Healed
      // again with ShapeFix orienting the faces of each shell alike, taken
      // when that is valid and keeps every face, shell and solid (it splits
      // a shell where it cannot orient it whole).
      if (!valid && has_misoriented_faces(oriented)) {
        const TopoDS_Shape again = heal(shape, options, true, true);
        const TopoDS_Shape oriented_again = solids ? orient_solids(again) : again;
        if (count_of(again, TopAbs_FACE) == count_of(shape, TopAbs_FACE) &&
            count_of(again, TopAbs_SHELL) == count_of(shape, TopAbs_SHELL) &&
            count_of(again, TopAbs_SOLID) == count_of(shape, TopAbs_SOLID) &&
            BRepCheck_Analyzer(oriented_again, true, true).IsValid()) {
          shape = again;
          oriented = oriented_again;
          keep = false;
          valid = true;
          note(report, "healed again with the faces of each shell oriented alike");
        }
      }
      // (The walks of the further builds are the walk's, not healing's.)
      counted.reset();
      healing.Steps -= build_clock.walk.Steps - walked.Steps;
      healing.Near -= build_clock.walk.Near - walked.Near;
      healing.NearOnKnotLine -= build_clock.walk.NearOnKnotLine - walked.NearOnKnotLine;
      healing.Whole -= build_clock.walk.Whole - walked.Whole;
      healing.WholeOnKnotLine -= build_clock.walk.WholeOnKnotLine - walked.WholeOnKnotLine;
      healing.WholeAfterNewton -= build_clock.walk.WholeAfterNewton - walked.WholeAfterNewton;
      trace.note(steps_text("healing", healing, "for an edge's end or another point"));
      if (valid) {
        report.valid = true;
      } else {
        keep = false;
        double widest = 0.0;
        const int cusps = widen_cusps(shape, widest);
        if (cusps > 0) {
          std::ostringstream text;
          text << "tolerance of " << cusps << " vertices at cusps raised, up to " << widest << " mm";
          note(report, text.str());
        }
      }
    }
    trace.mark("healed again");
    if (trace.on()) {
      trace.note(edge_tolerances_text(shape));
    }
    report.solid = all_solid && count_of(shape, TopAbs_SOLID) > 0;
    const TopoDS_Shape unoriented = shape;
    bool area_measured = false;
    if (report.solid) {
      shape = oriented.IsNull() ? orient_solids(shape) : oriented;
      if (options.measure) {
        // The volume before and after the solids are oriented, and the
        // area, from one pass over the faces (each as its own integral
        // gives it, mitcad#4882: three passes took a 225-face body over
        // 30 s), and the centre as geometry::mass_properties takes it, so
        // that the body is not integrated again once built.
        const analysis::BodyMeasures measures = analysis::body_measures(unoriented, shape);
        report.raw_volume = measures.raw_volume.Mass();
        report.volume = measures.volume.Mass();
        report.area = measures.surface.Mass();
        const gp_Pnt centre =
            report.volume > 0.0 ? measures.volume.CentreOfMass() : measures.surface.CentreOfMass();
        report.centre = {centre.X(), centre.Y(), centre.Z()};
        report.has_centre = true;
        area_measured = true;
        trace.mark("measured");
      }
    }
    if (!options.measure) {
      report.built = true;
      result.shape = shape;
      if (keep && report.solid) {
        result.healed = keep_healed(body, keys, parts, unoriented, shape, context, options);
        note(report, kept_text(*result.healed));
      }
      return;
    }
    if (!area_measured) {
      report.area = analysis::surface_properties(shape).Mass();
      trace.mark("measured");
    }
    if (options.box) {
      Bnd_Box box;
      BRepBndLib::AddOptimal(shape, box, false, false);
      if (!box.IsVoid()) {
        box.Get(report.bbox[0], report.bbox[1], report.bbox[2], report.bbox[3], report.bbox[4], report.bbox[5]);
      }
      trace.mark("boxed");
    }
    report.faces = count_of(shape, TopAbs_FACE);
    report.edges = count_of(shape, TopAbs_EDGE);
    report.vertices = count_of(shape, TopAbs_VERTEX);
    // The healed body was checked above as it is here (its solids
    // oriented, `oriented`): valid there, it is not checked again
    // (mitcad#5286: on a body whose faces are exact offset surfaces the
    // check is costly; orienting and checking a 139-face wall with 29 such
    // faces took 5.7 s of its 8 s build).
    // Otherwise, and without healing, the check here gives the report its
    // problems.
    if (!(options.fix && report.valid)) {
      BRepCheck_Analyzer analyzer(shape, true, true);
      report.valid = analyzer.IsValid();
      if (!report.valid) {
        for (std::string& p : check_problems(analyzer, shape)) {
          note(report, "check: " + p);
        }
      }
      trace.mark("checked again");
    }
    report.built = true;
    result.shape = shape;
  } catch (const Standard_OutOfMemory&) {
    report.out_of_memory = true;
  } catch (const std::bad_alloc&) {
    report.out_of_memory = true;
  } catch (const Standard_Failure& e) {
    report.error = failure_text(e);
  } catch (const std::exception& e) {
    report.error = e.what();
  }
}

} // namespace

BuildResult build_body(const Body& body, const BuildOptions& options) {
  // An allocation that failed, also one the healing or the checker caught
  // inside (mitcad#132: they go on, and the checker calls the shape
  // invalid), leaves no body: the caller learns that memory ran out.
  const std::size_t failed = geometry::failed_allocations_in_thread();
  BuildResult result;
  try {
    build_into(body, options, result);
  } catch (const std::bad_alloc&) {
    // (Also while the report was written.)
    result.report.out_of_memory = true;
  }
  if (result.report.out_of_memory || geometry::failed_allocations_in_thread() != failed) {
    result.report.out_of_memory = true;
    result.report.built = false;
    result.report.error = "out of memory";
    result.shape.Nullify();
  }
  return result;
}

} // namespace mitcad::brep
