// SPDX-License-Identifier: MIT
#include "mitcad/geometry/drawing.hpp"

#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <iterator>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <stdexcept>
#include <functional>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#include <Adaptor3d_Curve.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Curve2d.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepLib.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_TangentialDeflection.hxx>
#include <Extrema_ExtPC.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomConvert.hxx>
#include <GeomConvert_ApproxCurve.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Line.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <HLRAlgo_BiPoint.hxx>
#include <HLRAlgo_EdgeIterator.hxx>
#include <HLRAlgo_EdgesBlock.hxx>
#include <HLRAlgo_PolyAlgo.hxx>
#include <HLRAlgo_PolyShellData.hxx>
#include <HLRAlgo_Projector.hxx>
#include <HLRAlgo_WiresBlock.hxx>
#include <HLRBRep.hxx>
#include <HLRBRep_Algo.hxx>
#include <HLRBRep_Data.hxx>
#include <HLRBRep_EdgeData.hxx>
#include <HLRBRep_FaceData.hxx>
#include <HLRBRep_FaceIterator.hxx>
#include <HLRBRep_HLRToShape.hxx>
#include <HLRBRep_PolyAlgo.hxx>
#include <HLRBRep_PolyHLRToShape.hxx>
#include <HLRBRep_ShapeBounds.hxx>
#include <IMeshTools_Parameters.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <OSD_Parallel.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "mitcad/analysis/section.hpp"
#include "drawing_outline.hpp"
#include "drawing_section_path.hpp"
#include "hlr_short_parts.hpp"
#include "mesh_shadow.hpp"
#include "mitcad/geometry/trimmed_box.hpp"
#include "mitcad/geometry/smooth_seams.hpp"
#include "proximity.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "thread_break.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kTurn = 2.0 * kPi;

// --- The trace (mitcad#962) ----------------------------------------------------

// MITCAD_DRAWING_TRACE: a "drawing-trace:" line per projected view on
// standard error, with the parts' faces and edges and the milliseconds of
// each phase. Its value may also ask for more work, done only to measure:
// "compare" times the other algorithm on the same parts (its lines thrown
// away), "parts" projects each part alone with the exact algorithm, "edges"
// prints the exact algorithm's flags on each face's edges (trace_hlr_edges).
// "phases" (mitcad#3296) also prints a line as each phase ends, so that a
// projection that does not finish (a crash OCCT's handlers turn into an
// error jumps back past the view's line) shows the phase it was in: the one
// after the last line. "rounds" (mitcad#4961) prints how the quick path drew
// each run of a round edge (EdgeCurves::trace_round). "exact" (mitcad#5633)
// projects every view the exact algorithm takes (neither in the polygonal
// style nor of mesh bodies) with it where the quick path would be taken,
// slow as it may be: its lines, to set beside the quick path's of the same
// view in another run. "drawn" alone (mitcad#6056, the lines each sheet
// draws, printed by the model) leaves out the notes on where outlines end in
// the open, whose search over every hidden line and extra lines along the
// view cost a view of many bodies time no user waits for.
struct TraceMode {
  bool on = false;
  bool compare = false;
  bool parts = false;
  bool edges = false;
  bool phases = false;
  bool rounds = false;
  bool exact = false;
  bool open_ends = false;
};

const TraceMode& trace_mode() {
  static const TraceMode mode = [] {
    TraceMode m;
    std::string text;
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_DRAWING_TRACE") != 0 || value == nullptr) {
      return m;
    }
    text = value;
    std::free(value);
#else
    const char* value = std::getenv("MITCAD_DRAWING_TRACE");
    if (value == nullptr) {
      return m;
    }
    text = value;
#endif
    m.on = true;
    m.compare = text.find("compare") != std::string::npos;
    m.parts = text.find("parts") != std::string::npos;
    m.edges = text.find("edges") != std::string::npos;
    m.phases = text.find("phases") != std::string::npos;
    m.rounds = text.find("rounds") != std::string::npos;
    m.exact = text.find("exact") != std::string::npos;
    m.open_ends = text != "drawn";
    return m;
  }();
  return mode;
}

using Clock = std::chrono::steady_clock;

// Runs job(k) for each k below `count` on OCCT's threads (mitcad#1997: a
// view of hundreds of parts boxed or meshed one part after another took
// seconds on one core); once all have run, the first failure in the order
// of k is thrown as it was, so that a projection falls back as it did
// when its parts were taken in turn. Each job works on parts of its own, and
// asks for the caller's cancel request (mitcad#8169).
template <class Job> void for_each_part(std::size_t count, const Job& job) {
  std::vector<std::exception_ptr> errors(count);
  const CancelSource* const source = cancel_source();
  OSD_Parallel::For(
      0, static_cast<int>(count),
      [&](int i) {
        const auto k = static_cast<std::size_t>(i);
        try {
          std::optional<CancelScope> scope;
          if (source != nullptr) {
            scope.emplace(*source);
          }
          throw_if_cancelled();
          job(k);
        } catch (...) {
          errors[k] = std::current_exception();
        }
      },
      count < 2);
  for (const std::exception_ptr& error : errors) {
    if (error) {
      std::rethrow_exception(error);
    }
  }
}

std::string milliseconds(Clock::duration time) {
  char text[32];
  std::snprintf(text, sizeof text, "%.1f", std::chrono::duration<double, std::milli>(time).count());
  return text;
}

// The phases of one projection, printed when it finishes (trace_mode()).
class ViewTrace {
public:
  explicit ViewTrace(std::string what)
      : m_on(trace_mode().on), m_what(std::move(what)), m_start(Clock::now()), m_last(m_start) {
    if (m_on && trace_mode().phases) {
      std::fprintf(stderr, "drawing-trace: %s started\n", m_what.c_str());
      std::fflush(stderr);
    }
  }
  ~ViewTrace() {
    try {
      finish();
    } catch (...) {
      // A trace line that could not be printed.
    }
  }
  ViewTrace(const ViewTrace&) = delete;
  ViewTrace& operator=(const ViewTrace&) = delete;

  bool on() const { return m_on; }
  void mark(const char* phase) {
    if (!m_on) {
      return;
    }
    const Clock::time_point now = Clock::now();
    m_line += std::string(" ") + phase + "=" + milliseconds(now - m_last);
    if (trace_mode().phases) {
      std::fprintf(stderr, "drawing-trace: %s phase %s=%s ms%s\n", m_what.c_str(), phase,
                   milliseconds(now - m_last).c_str(), m_noted.c_str());
      std::fflush(stderr);
      m_noted.clear();
    }
    m_last = now;
  }
  void note(const std::string& text) {
    if (m_on) {
      m_line += " " + text;
      if (trace_mode().phases) {
        m_noted += " " + text;
      }
    }
  }
  // Prints the line (once).
  void finish() {
    if (!m_on) {
      return;
    }
    m_on = false;
    std::fprintf(stderr, "drawing-trace: %s total=%s ms%s\n", m_what.c_str(),
                 milliseconds(Clock::now() - m_start).c_str(), m_line.c_str());
    std::fflush(stderr);
  }

private:
  bool m_on;
  std::string m_what;
  std::string m_line;
  std::string m_noted; // the notes since the last phase line ("phases")
  Clock::time_point m_start;
  Clock::time_point m_last;
};

// The parts' faces (planes, other analytic surfaces and free-form ones:
// B-splines, sweeps, offsets) and edges (on lines and conics, or on other
// curves: B-splines, Bézier curves, offsets), for the trace and the
// choice of the quick path.
struct PartCounts {
  std::size_t parts = 0;
  long planes = 0;
  long analytic = 0;
  long freeform = 0;
  long conic_edges = 0;
  long curve_edges = 0;

  long faces() const { return planes + analytic + freeform; }
};

// Whether an edge on a curve of this type is on a line or a conic (the
// exact algorithm's cheap edges), not on a B-spline, a Bézier curve, an
// offset or another curve.
bool line_or_conic(GeomAbs_CurveType type) {
  switch (type) {
  case GeomAbs_Line:
  case GeomAbs_Circle:
  case GeomAbs_Ellipse:
  case GeomAbs_Hyperbola:
  case GeomAbs_Parabola:
    return true;
  default:
    return false;
  }
}

PartCounts count_parts(const std::vector<TopoDS_Shape>& parts) {
  PartCounts c;
  c.parts = parts.size();
  for (const TopoDS_Shape& part : parts) {
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
    TopExp::MapShapes(part, TopAbs_FACE, faces);
    for (int i = 1; i <= faces.Extent(); ++i) {
      const BRepAdaptor_Surface surface(TopoDS::Face(faces(i)), false);
      switch (surface.GetType()) {
      case GeomAbs_Plane:
        ++c.planes;
        break;
      case GeomAbs_Cylinder:
      case GeomAbs_Cone:
      case GeomAbs_Sphere:
      case GeomAbs_Torus:
        ++c.analytic;
        break;
      default:
        ++c.freeform;
        break;
      }
    }
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    TopExp::MapShapes(part, TopAbs_EDGE, edges);
    for (int i = 1; i <= edges.Extent(); ++i) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      if (line_or_conic(BRepAdaptor_Curve(edge).GetType())) {
        ++c.conic_edges;
      } else {
        ++c.curve_edges;
      }
    }
  }
  return c;
}

std::string describe(const PartCounts& c) {
  return "parts=" + std::to_string(c.parts) + " faces=" + std::to_string(c.faces()) +
         " (planes=" + std::to_string(c.planes) + " analytic=" + std::to_string(c.analytic) +
         " freeform=" + std::to_string(c.freeform) + ") edges=" + std::to_string(c.conic_edges + c.curve_edges) +
         " (conics=" + std::to_string(c.conic_edges) + " curves=" + std::to_string(c.curve_edges) + ")";
}

std::string shape_counts(const std::vector<TopoDS_Shape>& parts) { return describe(count_parts(parts)); }

// The view's 2D coordinates of a model point.
struct ViewFrame {
  gp_Dir x;
  gp_Dir y;

  Point2 project(const gp_Pnt& p) const {
    const gp_Vec v(p.XYZ());
    return {v.Dot(gp_Vec(x)), v.Dot(gp_Vec(y))};
  }
};

analysis::Plane analysis_plane(const DrawingSection& section) {
  analysis::Plane plane;
  plane.origin = {section.origin.X(), section.origin.Y(), section.origin.Z()};
  plane.normal = {section.normal.X(), section.normal.Y(), section.normal.Z()};
  return plane;
}

analysis::Strip analysis_strip(const DrawingSectionBound& bound) {
  analysis::Strip strip;
  strip.along = {bound.along.X(), bound.along.Y(), bound.along.Z()};
  strip.from = bound.from;
  strip.to = bound.to;
  return strip;
}

// A shape as a section view shows it: what lies on the plane's normal side
// taken away, within the bound when it has one (mitcad#2479).
TopoDS_Shape section_clip(const TopoDS_Shape& shape, const DrawingSection& section,
                          const std::optional<DrawingSectionBound>& bound) {
  return bound ? analysis::clip_within(shape, analysis_plane(section), analysis_strip(*bound))
               : analysis::clip(shape, analysis_plane(section));
}

// What of a shape lies no more than `depth` behind the section's plane
// (mitcad#6983), within the bound when it has one: the rest of a section
// view with a depth goes.
TopoDS_Shape depth_clip(const TopoDS_Shape& shape, const DrawingSection& section,
                        const std::optional<DrawingSectionBound>& bound, double depth) {
  if (shape.IsNull() || !TopExp_Explorer(shape, TopAbs_FACE).More()) {
    return shape;
  }
  // The far side of the plane `depth` behind goes, as section_clip takes
  // the near side of the cutting plane.
  const DrawingSection behind{section.origin.Translated(gp_Vec(section.normal) * -depth), section.normal.Reversed()};
  return section_clip(shape, behind, bound);
}

// Whether a shape the section leaves whole lies wholly where the section
// takes material away, so that nothing of it is left to see (mitcad#3228):
// a ball not sectioned in one view of a sheet that lies in front of another
// view's plane. Its box wholly on the kept side needs no clip; otherwise
// what section_clip leaves of it tells.
bool wholly_taken_away(const TopoDS_Shape& shape, const DrawingSection& section,
                       const std::optional<DrawingSectionBound>& bound) {
  Bnd_Box box;
  BRepBndLib::Add(shape, box, false);
  if (box.IsVoid()) {
    return false;
  }
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  const gp_Vec normal(section.normal);
  bool beyond = false;
  for (int k = 0; k < 8 && !beyond; ++k) {
    const gp_Pnt corner((k & 1) != 0 ? x1 : x0, (k & 2) != 0 ? y1 : y0, (k & 4) != 0 ? z1 : z0);
    beyond = gp_Vec(section.origin, corner).Dot(normal) > 0.0;
  }
  if (!beyond) {
    return false;
  }
  const TopoDS_Shape kept = section_clip(shape, section, bound);
  return kept.IsNull() || !TopExp_Explorer(kept, TopAbs_EDGE).More();
}

double normalized_angle(double a) {
  a = std::fmod(a, kTurn);
  if (a < 0.0) {
    a += kTurn;
  }
  if (a > kTurn - 1e-12) {
    a = 0.0;
  }
  return a;
}

// Points along a curve within the deflection, in its own direction.
std::vector<gp_Pnt> sample(const Adaptor3d_Curve& curve, double first, double last, double deflection) {
  std::vector<gp_Pnt> points;
  const GCPnts_TangentialDeflection sampler(curve, first, last, 0.1, deflection, 2);
  for (int i = 1; i <= sampler.NbPoints(); ++i) {
    points.push_back(sampler.Value(i));
  }
  if (points.size() < 2) {
    points = {curve.Value(first), curve.Value(last)};
  }
  return points;
}

// Points along a curve within the deflection (sample), each piece between
// two of them looked at in its middle and halved while the curve lies
// farther than the deflection from it there (mitcad#4961). The tangential
// sampler steps by the curve's derivatives: where a projection's derivative
// all but vanishes (an edge turning back on itself in the view) it can step
// past the turn, and the points left out the curve's end beyond it.
std::vector<gp_Pnt> sample_checked(const Adaptor3d_Curve& curve, double first, double last, double deflection) {
  std::vector<double> at;
  const GCPnts_TangentialDeflection sampler(curve, first, last, 0.1, deflection, 2);
  for (int i = 1; i <= sampler.NbPoints(); ++i) {
    at.push_back(sampler.Parameter(i));
  }
  if (at.size() < 2) {
    at = {first, last};
  }
  // How far p lies from the segment a-b.
  const auto off = [](const gp_Pnt& p, const gp_Pnt& a, const gp_Pnt& b) {
    const gp_Vec ab(a, b);
    const gp_Vec ap(a, p);
    const double length = ab.SquareMagnitude();
    const double t = length > 0.0 ? std::min(std::max(ap.Dot(ab) / length, 0.0), 1.0) : 0.0;
    return ap.Subtracted(ab.Multiplied(t)).Magnitude();
  };
  struct Span {
    double from;
    double to;
    gp_Pnt a;
    gp_Pnt b;
    int depth;
  };
  // At most this many halvings of one piece, and points added in all.
  constexpr int kDepth = 12;
  constexpr std::size_t kAdded = 4096;
  std::vector<gp_Pnt> points{curve.Value(at.front())};
  std::size_t added = 0;
  std::vector<Span> todo;
  gp_Pnt a = points.front();
  for (std::size_t k = 0; k + 1 < at.size(); ++k) {
    const gp_Pnt b = curve.Value(at[k + 1]);
    todo.push_back({at[k], at[k + 1], a, b, 0});
    while (!todo.empty()) {
      const Span s = todo.back();
      todo.pop_back();
      const double middle = 0.5 * (s.from + s.to);
      const gp_Pnt m = curve.Value(middle);
      if (s.depth < kDepth && added < kAdded && off(m, s.a, s.b) > deflection) {
        ++added;
        // The first half first: the points stay in the curve's order.
        todo.push_back({middle, s.to, m, s.b, s.depth + 1});
        todo.push_back({s.from, middle, s.a, m, s.depth + 1});
        continue;
      }
      points.push_back(s.b);
    }
    a = b;
  }
  return points;
}

// A curve approximated as a B-spline lies within this of it (mm), ten times
// what the approximation is asked for: one that misses more is not used.
constexpr double kSplineError = 1.0e-5;

// A projected curve other than a line or a circle as a B-spline (mitcad#853):
// a B-spline or a Bézier curve as itself, cut to the edge's range, any other
// (an ellipse, an offset curve, ...) approximated within 1e-6 mm. Null when
// it cannot be.
occ::handle<Geom_BSplineCurve> as_bspline(const BRepAdaptor_Curve& curve, double first, double last) {
  try {
    occ::handle<Geom_BSplineCurve> spline;
    if (curve.GetType() == GeomAbs_BSplineCurve) {
      spline = occ::handle<Geom_BSplineCurve>::DownCast(curve.BSpline()->Copy());
    } else if (curve.GetType() == GeomAbs_BezierCurve) {
      spline = GeomConvert::CurveToBSplineCurve(curve.Bezier());
    } else {
      GeomConvert_ApproxCurve approx(curve.Trim(first, last, 1e-9), 1e-6, GeomAbs_C2, 64, 9);
      // (A result that misses the tolerance is one too, mitcad#7052.)
      const bool usable = approx.HasResult() && approx.MaxError() <= kSplineError;
      return usable ? approx.Curve() : occ::handle<Geom_BSplineCurve>();
    }
    if (spline.IsNull()) {
      return spline;
    }
    if (spline->IsPeriodic()) {
      spline->SetNotPeriodic();
    }
    if (first > spline->FirstParameter() + 1e-12 || last < spline->LastParameter() - 1e-12) {
      spline->Segment(first, last);
    }
    return spline;
  } catch (const Standard_Failure&) {
    return occ::handle<Geom_BSplineCurve>();
  }
}

// A drawn curve as the B-spline `spline` of the view's plane (its poles'
// x and y; mitcad#853).
void set_spline(DrawnCurve& drawn, const Geom_BSplineCurve& spline) {
  drawn.type = DrawnCurve::Type::Spline;
  drawn.degree = spline.Degree();
  drawn.poles.clear();
  drawn.weights.clear();
  drawn.knots.clear();
  for (int i = 1; i <= spline.NbPoles(); ++i) {
    const gp_Pnt p = spline.Pole(i);
    drawn.poles.push_back({p.X(), p.Y()});
  }
  if (spline.IsRational()) {
    for (int i = 1; i <= spline.NbPoles(); ++i) {
      drawn.weights.push_back(spline.Weight(i));
    }
  }
  const auto& knots = spline.KnotSequence();
  for (int i = knots.Lower(); i <= knots.Upper(); ++i) {
    drawn.knots.push_back(knots(i));
  }
}

// One edge of a projection: its curve lies in the view's plane (x, y, 0).
void add_projected(const TopoDS_Edge& edge, bool visible, DrawnKind kind, double deflection, DrawnView& view) {
  if (BRep_Tool::Degenerated(edge)) {
    return;
  }
  BRepAdaptor_Curve curve(edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  if (!(last > first)) {
    return;
  }
  DrawnCurve drawn;
  drawn.visible = visible;
  drawn.kind = kind;
  const auto flat = [](const gp_Pnt& p) { return Point2{p.X(), p.Y()}; };
  switch (curve.GetType()) {
  case GeomAbs_Line: {
    drawn.type = DrawnCurve::Type::Line;
    drawn.points = {flat(curve.Value(first)), flat(curve.Value(last))};
    if (std::hypot(drawn.points[1][0] - drawn.points[0][0], drawn.points[1][1] - drawn.points[0][1]) <
        Precision::Confusion()) {
      return;
    }
    break;
  }
  case GeomAbs_Circle: {
    const gp_Circ circle = curve.Circle();
    drawn.type = DrawnCurve::Type::Arc;
    drawn.center = flat(circle.Location());
    drawn.radius = circle.Radius();
    const double sweep = last - first;
    if (sweep >= kTurn - 1e-9) {
      drawn.start = 0.0;
      drawn.end = kTurn;
      break;
    }
    const gp_Pnt a = curve.Value(first);
    const gp_Pnt b = curve.Value(last);
    // The parameter runs counter-clockwise in the view when the circle's
    // axis points to the eye (+Z of the view's plane).
    const gp_Pnt from = circle.Axis().Direction().Z() > 0.0 ? a : b;
    drawn.start = normalized_angle(std::atan2(from.Y() - drawn.center[1], from.X() - drawn.center[0]));
    drawn.end = drawn.start + sweep;
    break;
  }
  default: {
    drawn.type = DrawnCurve::Type::Polyline;
    for (const gp_Pnt& p : sample(curve, first, last, deflection)) {
      drawn.points.push_back(flat(p));
    }
    // The curve itself too, as a B-spline (mitcad#853): cut sheets write
    // it as it is.
    const occ::handle<Geom_BSplineCurve> spline = as_bspline(curve, first, last);
    if (!spline.IsNull()) {
      set_spline(drawn, *spline);
    }
    break;
  }
  }
  view.curves.push_back(std::move(drawn));
}

void add_compound(const TopoDS_Shape& compound, bool visible, DrawnKind kind, double deflection, DrawnView& view) {
  if (compound.IsNull()) {
    return;
  }
  for (TopExp_Explorer it(compound, TopAbs_EDGE); it.More(); it.Next()) {
    add_projected(TopoDS::Edge(it.Current()), visible, kind, deflection, view);
  }
}

// --- The polygonal algorithm's lines as lines and arcs (mitcad#962) -----------

using Segment = std::array<Point2, 2>;

double cross2(const Point2& a, const Point2& b) { return a[0] * b[1] - a[1] * b[0]; }
double dot2(const Point2& a, const Point2& b) { return a[0] * b[0] + a[1] * b[1]; }
Point2 minus2(const Point2& a, const Point2& b) { return {a[0] - b[0], a[1] - b[1]}; }

// Whether the points from `from` to `to` lie within `tolerance` of the
// segment between the two, in order along it.
bool on_line(const std::vector<Point2>& points, std::size_t from, std::size_t to, double tolerance) {
  const Point2 d = minus2(points[to], points[from]);
  const double length = std::hypot(d[0], d[1]);
  if (length < 1e-12) {
    return false;
  }
  const Point2 u{d[0] / length, d[1] / length};
  double before = 0.0;
  for (std::size_t k = from + 1; k < to; ++k) {
    const Point2 v = minus2(points[k], points[from]);
    const double along = dot2(v, u);
    if (std::abs(cross2(u, v)) > tolerance || along < before - tolerance || along > length + tolerance) {
      return false;
    }
    before = std::max(before, along);
  }
  return true;
}

struct Circle {
  Point2 center{0.0, 0.0};
  double radius = 0.0;
};

// The circle nearest the points from `from` to `to` (algebraic least
// squares: x² + y² + Dx + Ey + F = 0), unless they lie on a line or nearly:
// a circle 50 times larger than the points' span, the distance between the
// first and the last point, or `span` when it is given (points whose ends
// lie close together, an edge seen almost closed, mitcad#4961).
bool fit_circle(const std::vector<Point2>& points, std::size_t from, std::size_t to, Circle& circle,
                double span = -1.0) {
  // About the first point, for precision.
  const Point2 o = points[from];
  double sxx = 0.0, sxy = 0.0, syy = 0.0, sx = 0.0, sy = 0.0, sxz = 0.0, syz = 0.0, sz = 0.0;
  double n = 0.0;
  for (std::size_t k = from; k <= to; ++k) {
    const double x = points[k][0] - o[0];
    const double y = points[k][1] - o[1];
    const double z = x * x + y * y;
    sxx += x * x;
    sxy += x * y;
    syy += y * y;
    sx += x;
    sy += y;
    sxz += x * z;
    syz += y * z;
    sz += z;
    n += 1.0;
  }
  // [sxx sxy sx; sxy syy sy; sx sy n] (D, E, F) = -(sxz, syz, sz), by
  // Cramer's rule.
  const auto det3 = [](double a, double b, double c, double d, double e, double f, double g, double h, double i) {
    return a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
  };
  const double det = det3(sxx, sxy, sx, sxy, syy, sy, sx, sy, n);
  if (!(std::abs(det) > 0.0) || !std::isfinite(det)) {
    return false;
  }
  const double d = det3(-sxz, sxy, sx, -syz, syy, sy, -sz, sy, n) / det;
  const double e = det3(sxx, -sxz, sx, sxy, -syz, sy, sx, -sz, n) / det;
  const double f = det3(sxx, sxy, -sxz, sxy, syy, -syz, sx, sy, -sz) / det;
  const double r2 = (d * d + e * e) / 4.0 - f;
  if (!std::isfinite(r2) || r2 <= 0.0) {
    return false;
  }
  circle.center = {o[0] - d / 2.0, o[1] - e / 2.0};
  circle.radius = std::sqrt(r2);
  // A circle much larger than the points' span is a line.
  const Point2 ends = minus2(points[to], points[from]);
  const double chord = span > 0.0 ? span : std::hypot(ends[0], ends[1]);
  return std::isfinite(circle.radius) && (chord < 1e-12 || circle.radius < 50.0 * chord);
}

// The circle through the points `from` and `to` nearest the points between
// (mitcad#4961), so that an arc fitted to a run of a chain ends exactly at
// the chain's points and the next piece starts where it ends: fitted freely,
// each arc ended up to the tolerance off its run's ends, and neighbouring
// arcs of one chain neither met nor shared a tangent. Its centre lies on
// the two points' perpendicular bisector, at the distance s from their
// middle m that solves |p - m|² - h² = 2 s (p - m)·n for the points between
// in the least squares (h half their distance, n the bisector's direction).
// False when the points lie on a line or nearly (a circle much larger than
// the points' extent).
bool fit_circle_through(const std::vector<Point2>& points, std::size_t from, std::size_t to, Circle& circle) {
  const Point2& a = points[from];
  const Point2& b = points[to];
  const Point2 d = minus2(b, a);
  const double chord = std::hypot(d[0], d[1]);
  if (!(chord > 1e-12)) {
    return false;
  }
  const Point2 middle{0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])};
  const Point2 n{-d[1] / chord, d[0] / chord};
  const double h2 = 0.25 * chord * chord;
  double sab = 0.0;
  double sbb = 0.0;
  double extent = chord;
  for (std::size_t k = from + 1; k < to; ++k) {
    const Point2 v = minus2(points[k], middle);
    const double lhs = dot2(v, v) - h2;
    const double rhs = 2.0 * dot2(v, n);
    sab += lhs * rhs;
    sbb += rhs * rhs;
    const Point2 w = minus2(points[k], a);
    extent = std::max(extent, std::hypot(w[0], w[1]));
  }
  if (!(sbb > 0.0)) {
    return false;
  }
  const double s = sab / sbb;
  circle.center = {middle[0] + s * n[0], middle[1] + s * n[1]};
  circle.radius = std::sqrt(h2 + s * s);
  return std::isfinite(circle.radius) && circle.radius < 50.0 * extent;
}

// Whether the points from `from` to `to` follow an arc of one circle within
// `tolerance`, turning one way, at most once round; `sweep` is the signed
// angle they turn through. Each segment lies within it of the arc too: its
// ends' distance from the circle and the arc's sagitta over it together
// (mitcad#1671: apart, each within the tolerance, a short line next to an
// arc was taken into it, the arc twice the tolerance from the line).
// `through_ends`: the circle passes through the first and the last point
// (fit_circle_through), else it is the one nearest them all.
bool on_arc(const std::vector<Point2>& points, std::size_t from, std::size_t to, double tolerance, Circle& circle,
            double& sweep, bool through_ends = false) {
  if (!(through_ends ? fit_circle_through(points, from, to, circle) : fit_circle(points, from, to, circle))) {
    return false;
  }
  const auto off = [&](std::size_t k) {
    const Point2 v = minus2(points[k], circle.center);
    return std::abs(std::hypot(v[0], v[1]) - circle.radius);
  };
  for (std::size_t k = from; k <= to; ++k) {
    if (off(k) > tolerance) {
      return false;
    }
  }
  double total = 0.0;
  int turning = 0;
  for (std::size_t k = from; k < to; ++k) {
    const Point2 a = minus2(points[k], circle.center);
    const Point2 b = minus2(points[k + 1], circle.center);
    const double delta = std::atan2(cross2(a, b), dot2(a, b));
    const int sign = delta > 0.0 ? 1 : (delta < 0.0 ? -1 : 0);
    if (sign == 0 || (turning != 0 && sign != turning)) {
      return false;
    }
    turning = sign;
    if (std::max(off(k), off(k + 1)) + circle.radius * (1.0 - std::cos(delta / 2.0)) > tolerance) {
      return false;
    }
    total += delta;
  }
  if (std::abs(total) > kTurn + 1e-9) {
    return false;
  }
  sweep = total;
  return true;
}

// Chains of segments joined end to end: through the points where exactly
// two of them meet; a closed one ends at its first point.
struct Chain {
  std::vector<Point2> points;
  bool closed = false;
};

// How near two ends of segments lie, in x and in y, to be one point also
// where the grid of chains_of rounds them apart: copies of one point worked
// out twice (a plate's two faces seen square) differ by rounding only.
constexpr double kSamePoint = 2.5e-8;

// Segments shorter than `shortest` only join their two ends into one point:
// of a chord running along the one that hides it, a rounding error off it,
// the polygonal algorithm leaves such a piece seen at its end (its parameters
// along a chord are told apart to a hundred millionth), which taken for a
// chord broke the runs there or turned them back (mitcad#6790).
std::vector<Chain> chains_of(const std::vector<Segment>& segments, double shortest = 0.0) {
  using Key = std::pair<long long, long long>;
  const auto key_of = [](const Point2& p) { return Key{std::llround(p[0] * 1e7), std::llround(p[1] * 1e7)}; };
  std::map<Key, std::size_t> ids;
  std::vector<Point2> nodes;
  std::vector<std::vector<std::size_t>> at; // the segments at each node
  std::vector<std::array<std::size_t, 2>> ends;
  std::set<std::pair<std::size_t, std::size_t>> seen;
  const auto node_of = [&](const Point2& p) {
    const Key key = key_of(p);
    const auto found = ids.find(key);
    if (found != ids.end()) {
      return found->second;
    }
    // A copy of the point just over the border of the cell (mitcad#6790):
    // taken for another point, two copies of an arc made a loop of the
    // pieces between the points they share, which was drawn as a whole
    // circle.
    const auto beside = [&](int axis, long long cell) {
      const double off = p[static_cast<std::size_t>(axis)] - static_cast<double>(cell) * 1e-7;
      return off > 0.5e-7 - kSamePoint ? 1 : (off < kSamePoint - 0.5e-7 ? -1 : 0);
    };
    const int dx = beside(0, key.first);
    const int dy = beside(1, key.second);
    for (const std::array<int, 2>& step : {std::array<int, 2>{dx, 0}, std::array<int, 2>{0, dy},
                                          std::array<int, 2>{dx, dy}}) {
      if (step[0] == 0 && step[1] == 0) {
        continue;
      }
      const auto copy = ids.find(Key{key.first + step[0], key.second + step[1]});
      if (copy != ids.end() && std::abs(nodes[copy->second][0] - p[0]) <= kSamePoint &&
          std::abs(nodes[copy->second][1] - p[1]) <= kSamePoint) {
        return copy->second;
      }
    }
    ids.emplace(key, nodes.size());
    nodes.push_back(p);
    at.emplace_back();
    return nodes.size() - 1;
  };
  const auto is_short = [&](const Segment& segment) {
    return std::hypot(segment[1][0] - segment[0][0], segment[1][1] - segment[0][1]) < shortest;
  };
  // The point each node is joined into by short segments, itself without;
  // the chords' ends are taken first, so that a joined point is one of them.
  std::vector<std::size_t> joined;
  const auto root = [&](std::size_t n) {
    while (n < joined.size() && joined[n] != n) {
      n = joined[n];
    }
    return n;
  };
  if (shortest > 0.0) {
    for (const bool pieces : {false, true}) {
      for (const Segment& segment : segments) {
        if (is_short(segment) != pieces) {
          continue;
        }
        const std::size_t a = node_of(segment[0]);
        const std::size_t b = node_of(segment[1]);
        while (joined.size() < nodes.size()) {
          joined.push_back(joined.size());
        }
        if (pieces) {
          const std::size_t one = root(a);
          const std::size_t other = root(b);
          joined[std::max(one, other)] = std::min(one, other);
        }
      }
    }
  }
  for (const Segment& segment : segments) {
    if (is_short(segment)) {
      continue;
    }
    const std::size_t a = root(node_of(segment[0]));
    const std::size_t b = root(node_of(segment[1]));
    // Points and segments given twice once.
    if (a == b || !seen.insert({std::min(a, b), std::max(a, b)}).second) {
      continue;
    }
    at[a].push_back(ends.size());
    at[b].push_back(ends.size());
    ends.push_back({a, b});
  }
  std::vector<bool> used(ends.size(), false);
  const auto walk = [&](std::size_t start, std::size_t first) {
    Chain chain;
    chain.points.push_back(nodes[start]);
    std::size_t node = start;
    std::size_t segment = first;
    for (;;) {
      used[segment] = true;
      node = ends[segment][0] == node ? ends[segment][1] : ends[segment][0];
      chain.points.push_back(nodes[node]);
      if (at[node].size() != 2) {
        break;
      }
      const std::size_t next = at[node][0] == segment ? at[node][1] : at[node][0];
      if (used[next]) {
        break;
      }
      segment = next;
    }
    chain.closed = node == start && chain.points.size() > 3;
    return chain;
  };
  std::vector<Chain> chains;
  for (std::size_t n = 0; n < nodes.size(); ++n) {
    if (at[n].size() == 2) {
      continue;
    }
    for (const std::size_t s : at[n]) {
      if (!used[s]) {
        chains.push_back(walk(n, s));
      }
    }
  }
  // The rest are loops.
  for (std::size_t s = 0; s < ends.size(); ++s) {
    if (!used[s]) {
      chains.push_back(walk(ends[s][0], s));
    }
  }
  return chains;
}

// A loop from a sharp corner, or from the end of its longest chord when
// it has none. On a rounded outline the largest turn is inside a round
// corner: starting there splits that arc across the ends of the chain.
void from_sharpest_corner(std::vector<Point2>& loop) {
  const std::size_t n = loop.size() - 1; // the last point is the first
  std::size_t best = 0;
  double sharpest = -1.0;
  std::size_t after_longest = 0;
  double longest = -1.0;
  for (std::size_t k = 0; k < n; ++k) {
    const Point2 in = minus2(loop[k], loop[(k + n - 1) % n]);
    const Point2 out = minus2(loop[(k + 1) % n], loop[k]);
    const double length_squared = dot2(out, out);
    if (length_squared > longest) {
      longest = length_squared;
      after_longest = (k + 1) % n;
    }
    const double turn = std::abs(std::atan2(cross2(in, out), dot2(in, out)));
    if (turn > sharpest) {
      sharpest = turn;
      best = k;
    }
  }
  // The triangulation turns at most pi/6 between chords of a round edge.
  // As in the polyline fitting below, a turn over 0.6 is a sharp corner.
  if (sharpest <= 0.6) {
    best = after_longest;
  }
  const auto corner = loop.begin() + static_cast<std::ptrdiff_t>(best);
  std::vector<Point2> rotated(corner, loop.begin() + static_cast<std::ptrdiff_t>(n));
  rotated.insert(rotated.end(), loop.begin(), corner);
  rotated.push_back(rotated.front());
  loop = std::move(rotated);
}

// A chain as lines, arcs and polylines (fit_segments).
void add_fitted(Chain chain, bool visible, DrawnKind kind, double tolerance, std::vector<DrawnCurve>& out) {
  std::vector<Point2>& points = chain.points;
  const auto curve = [&](DrawnCurve::Type type) {
    DrawnCurve c;
    c.visible = visible;
    c.kind = kind;
    c.type = type;
    return c;
  };
  const auto add_arc = [&](const Circle& circle, double sweep, const Point2& first, const Point2& last) {
    DrawnCurve c = curve(DrawnCurve::Type::Arc);
    c.center = circle.center;
    c.radius = circle.radius;
    if (std::abs(sweep) > kTurn - 1e-6) {
      c.start = 0.0;
      c.end = kTurn;
    } else {
      // Counter-clockwise: from the first point when the chain turns that
      // way, else from the last.
      const Point2 from = minus2(sweep > 0.0 ? first : last, circle.center);
      c.start = normalized_angle(std::atan2(from[1], from[0]));
      c.end = c.start + std::abs(sweep);
    }
    out.push_back(std::move(c));
  };
  if (points.size() < 2) {
    return;
  }
  if (chain.closed) {
    Circle circle;
    double sweep = 0.0;
    if (points.size() > 4 && on_arc(points, 0, points.size() - 1, tolerance, circle, sweep) &&
        std::abs(sweep) > kTurn - 1e-6) {
      add_arc(circle, sweep, points.front(), points.back());
      return;
    }
    from_sharpest_corner(points);
  }
  // Single segments, drawn as polylines broken at corners sharper than the
  // triangulation turns between its chords (a polygon's sides are lines).
  std::vector<Point2> loose;
  const auto piece = [&](std::size_t from, std::size_t to) {
    if (to == from + 1) {
      DrawnCurve c = curve(DrawnCurve::Type::Line);
      c.points = {loose[from], loose[to]};
      out.push_back(std::move(c));
    } else {
      DrawnCurve c = curve(DrawnCurve::Type::Polyline);
      c.points.assign(loose.begin() + static_cast<std::ptrdiff_t>(from),
                      loose.begin() + static_cast<std::ptrdiff_t>(to) + 1);
      out.push_back(std::move(c));
    }
  };
  const auto flush = [&] {
    constexpr double kCorner = 0.6; // radians
    std::size_t start = 0;
    for (std::size_t k = 1; k < loose.size(); ++k) {
      bool corner = k + 1 == loose.size();
      if (!corner) {
        const Point2 in = minus2(loose[k], loose[k - 1]);
        const Point2 onward = minus2(loose[k + 1], loose[k]);
        corner = std::abs(std::atan2(cross2(in, onward), dot2(in, onward))) > kCorner;
      }
      if (corner) {
        piece(start, k);
        start = k;
      }
    }
    loose.clear();
  };
  const std::size_t last = points.size() - 1;
  std::size_t i = 0;
  while (i < last) {
    std::size_t line_end = i + 1;
    while (line_end < last && on_line(points, i, line_end + 1, tolerance)) {
      ++line_end;
    }
    // An arc of three segments at least.
    std::size_t arc_end = i;
    Circle circle;
    double sweep = 0.0;
    for (std::size_t j = i + 3; j <= last; ++j) {
      Circle longer;
      double turned = 0.0;
      // Through the run's ends, so that the pieces meet (mitcad#4961).
      if (!on_arc(points, i, j, tolerance, longer, turned, true)) {
        break;
      }
      arc_end = j;
      circle = longer;
      sweep = turned;
    }
    if (arc_end > line_end) {
      flush();
      add_arc(circle, sweep, points[i], points[arc_end]);
      i = arc_end;
    } else if (line_end > i + 1) {
      flush();
      DrawnCurve c = curve(DrawnCurve::Type::Line);
      c.points = {points[i], points[line_end]};
      out.push_back(std::move(c));
      i = line_end;
    } else {
      if (loose.empty()) {
        loose.push_back(points[i]);
      }
      loose.push_back(points[i + 1]);
      ++i;
    }
  }
  flush();
}

std::vector<DrawnCurve> fitted(const std::vector<Segment>& segments, bool visible, DrawnKind kind, double tolerance) {
  std::vector<DrawnCurve> out;
  for (Chain& chain : chains_of(segments)) {
    add_fitted(std::move(chain), visible, kind, tolerance, out);
  }
  return out;
}

// How much farther than the triangulation the polygonal algorithm's drawn
// lines may lie from the edges: they are fitted within this many times its
// deviation.
constexpr double kFitted = 1.5;

// The deviation the quick path's triangulation may have: a 2000th of the
// shapes' size (the diagonal of their box), 0.06 mm on a 120 mm assembly,
// a tenth of a thin line at the scale a sheet shows such a view; at most
// that which keeps the drawn lines within the view's own deviation
// (DrawingViewSpec::quick_deviation, from its scale on the sheet:
// mitcad#1671, where a 2000th of a 6 m frame, 3 mm, showed as crooked
// lines and squared corners in an enlarged view of it); at least the
// view's deflection.
double quick_deflection(const std::vector<TopoDS_Shape>& parts, const DrawingViewSpec& spec) {
  // A loose box, for speed: only its size's order matters here.
  Bnd_Box box;
  for (const TopoDS_Shape& part : parts) {
    BRepBndLib::Add(part, box);
  }
  const double size = box.IsVoid() ? 1.0 : std::sqrt(box.SquareExtent());
  double deviation = size * 5e-4;
  if (spec.quick_deviation > 0.0) {
    deviation = std::min(deviation, spec.quick_deviation / kFitted);
  }
  return std::max(spec.deflection, deviation);
}

// The angle the polygonal algorithm's triangulation may turn through
// between two chords of a curve, and between two triangles across a
// curved face: the view's (DrawingViewSpec::quick_chord_angle, coarser on
// a view reduced on its sheet, mitcad#2014), at most a twelfth of a turn
// so that a round edge stays an arc to the fitting (a whole circle five
// points at least, a quarter of one three chords), at least the full size
// one.
double quick_chord_angle(const DrawingViewSpec& spec) {
  const double angle = spec.quick_chord_angle;
  if (!std::isfinite(angle) || angle <= 0.0) {
    return 0.2;
  }
  return std::min(std::max(angle, 0.2), kPi / 6.0);
}

// Whether the exact algorithm is slow on the parts, so that a view takes
// the quick path:
// - on free-form faces: not planes, cylinders, cones, spheres or tori
//   (mitcad#962: a modelled thread's took seconds alone);
// - on many edges that are not lines or conics against many faces
//   (mitcad#1033): its hiding tests every edge against the faces, and an
//   edge on a B-spline (where two cylinders or a cone and a cylinder meet,
//   as a body read from STEP has hundreds) costs it about a hundred times
//   one on a line or a circle. Its work grows as the edges times the faces:
//   a shaft of 963 analytic faces with 320 radial holes (as many B-spline
//   edges) took 8.3 s to hide in a debug build where the quick path took
//   1.7 s, 4 times the holes 16 times the time; a plate of 1508 analytic
//   faces whose 3013 edges are all lines and circles 1.6 s, where the
//   quick path was the slower one (5.4 s). The limit lets the exact
//   algorithm work about a second in a debug build, a fraction of that in
//   a release one.
constexpr double kExactWorkLimit = 50000.0;
// What an edge on a line or a conic weighs against one on another curve.
constexpr double kConicEdgeWeight = 1.0 / 256.0;

double exact_work(const PartCounts& c) {
  return static_cast<double>(c.faces()) *
         (static_cast<double>(c.curve_edges) + kConicEdgeWeight * static_cast<double>(c.conic_edges));
}

bool exact_is_slow(const PartCounts& c) { return c.freeform > 0 || exact_work(c) > kExactWorkLimit; }

void add_counts(PartCounts& to, const PartCounts& c) {
  to.parts += c.parts;
  to.planes += c.planes;
  to.analytic += c.analytic;
  to.freeform += c.freeform;
  to.conic_edges += c.conic_edges;
  to.curve_edges += c.curve_edges;
}

// --- The quick path body by body (mitcad#1671) ----------------------------------

// How far two outlines must overlap before one shape can hide the other's
// lines: shapes that only touch in the view (a tube standing on a plate,
// seen from its end) cannot.
constexpr double kOverlap = 1e-3;

// A shape's box in the view's coordinates: around its box's corners.
struct ViewBox {
  bool empty = true;
  double x0 = 0.0;
  double y0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;

  bool overlaps(const ViewBox& other) const {
    return !empty && !other.empty && std::min(x1, other.x1) - std::max(x0, other.x0) > kOverlap &&
           std::min(y1, other.y1) - std::max(y0, other.y0) > kOverlap;
  }
};

// `tight`: the box of the shape's trimmed faces themselves, not of their
// tolerances (or B-splines' poles) or their surfaces beyond their
// boundaries (mitcad#2020), so that shapes that only touch do not overlap;
// else a quicker, looser box around them, for speed where a box that holds
// the shape is enough.
ViewBox view_box(const TopoDS_Shape& part, const ViewFrame& frame, bool tight) {
  Bnd_Box box;
  if (tight) {
    box = trimmed_box(part);
  } else {
    BRepBndLib::Add(part, box, false);
  }
  ViewBox out;
  if (box.IsVoid()) {
    return out;
  }
  double xmin = 0.0, ymin = 0.0, zmin = 0.0, xmax = 0.0, ymax = 0.0, zmax = 0.0;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  for (int k = 0; k < 8; ++k) {
    const Point2 p = frame.project(gp_Pnt((k & 1) ? xmax : xmin, (k & 2) ? ymax : ymin, (k & 4) ? zmax : zmin));
    if (out.empty) {
      out = {false, p[0], p[1], p[0], p[1]};
      continue;
    }
    out.x0 = std::min(out.x0, p[0]);
    out.y0 = std::min(out.y0, p[1]);
    out.x1 = std::max(out.x1, p[0]);
    out.y1 = std::max(out.y1, p[1]);
  }
  return out;
}

// --- Edges whose lines lie on each other in the view (mitcad#2871) --------------

// The exact algorithm intersects the lines of the view's edges with each
// other, and where the lines of two edges on curves other than lines and
// conics lie on each other along a stretch it works the whole stretch over
// as a contact of the two: a pair costs it far more than a crossing. Few
// such pairs it takes in its stride (a cross hole's two halves seen square
// to the plane they mirror each other in); many make it slow whatever the
// faces and edges count: in a reported railing seen along its posts, the
// edges where the handrail's notches meet the posts lie on the posts' round
// faces, which are seen edge on, and its notches' edges and the posts' own
// cut edges all lie on the posts' circles in the view, several pairs at
// each post; its front view ran past the kernel's 300 s limit, though with
// about a hundred faces and 26 edges on B-splines its edge work stays far
// below kExactWorkLimit. mitcad#1033's columns of cross-drilled posts
// behind each other, their hole edges on each other, took the exact
// algorithm 297 s too.

// Points along an edge's line in the view: 2 * kOverlapChords + 1, evenly
// in its parameter; the even ones end its chords, the odd ones are their
// middles (for each chord's sagitta).
constexpr int kOverlapChords = 64;

// An edge's points looked for on another edge's line: at the eighths of its
// parameter range, without its ends (two edges that meet share them).
constexpr int kOverlapSpots = 8;

// How many of them must lie on the other line for the two to lie on each
// other: two, so that lines that only cross at one of them do not.
constexpr int kOverlapOn = 2;

// How near a point must come to the other edge's line, beyond the sagitta
// of the chord standing for it there, to lie on it: a hundredth of a
// millimetre. The lines of edges on one face seen edge on lie on each other
// within the edges' approximation (an intersection curve's B-spline lies
// on its surfaces within its tolerance, micrometres), and lines that near
// each other are as hard for the exact algorithm as lines on each other.
constexpr double kCoincident = 1e-2;

// The pairs of edges whose lines lie on each other above which the exact
// algorithm is slow on the parts: a few more than a symmetrical part's
// halves give (a cross-drilled post seen square to its hole, as
// test_drawing's "the quick path for curved edges" keeps exact: a pair or
// two).
constexpr long kOverlapPairLimit = 8;

// An edge's line in the view: its points (kOverlapChords chords and their
// middles), each chord's sagitta and its box with them.
struct ViewCurve {
  std::size_t part = 0;
  std::vector<Point2> points;
  std::vector<double> sag;
  ViewBox box;
};

// The distance in the view's plane from `p` to the segment from `a` to `b`.
double distance_to_segment(const Point2& p, const Point2& a, const Point2& b) {
  const double dx = b[0] - a[0];
  const double dy = b[1] - a[1];
  const double length2 = dx * dx + dy * dy;
  double t = 0.0;
  if (length2 > 0.0) {
    t = std::clamp(((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length2, 0.0, 1.0);
  }
  return std::hypot(p[0] - (a[0] + t * dx), p[1] - (a[1] + t * dy));
}

// The lines in the view of the part's edges on curves other than lines and
// conics; an edge whose line is a point in the view (shorter than
// kCoincident each way) is left out.
std::vector<ViewCurve> view_curves(const TopoDS_Shape& part, std::size_t index, const ViewFrame& frame) {
  std::vector<ViewCurve> out;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(part, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    try {
      const BRepAdaptor_Curve curve(edge);
      if (line_or_conic(curve.GetType())) {
        continue;
      }
      const double first = curve.FirstParameter();
      const double last = curve.LastParameter();
      if (Precision::IsInfinite(first) || Precision::IsInfinite(last) || !(last > first)) {
        continue;
      }
      ViewCurve c;
      c.part = index;
      constexpr int kPoints = 2 * kOverlapChords + 1;
      c.points.reserve(kPoints);
      for (int k = 0; k < kPoints; ++k) {
        const double t = first + (last - first) * static_cast<double>(k) / static_cast<double>(kPoints - 1);
        c.points.push_back(frame.project(curve.Value(t)));
      }
      double reach = 0.0;
      c.sag.reserve(kOverlapChords);
      for (int k = 0; k < kOverlapChords; ++k) {
        const auto at = static_cast<std::size_t>(2 * k);
        const double sag = distance_to_segment(c.points[at + 1], c.points[at], c.points[at + 2]);
        c.sag.push_back(sag);
        reach = std::max(reach, sag);
      }
      ViewBox& box = c.box;
      box = {false, c.points[0][0], c.points[0][1], c.points[0][0], c.points[0][1]};
      for (const Point2& p : c.points) {
        box.x0 = std::min(box.x0, p[0]);
        box.y0 = std::min(box.y0, p[1]);
        box.x1 = std::max(box.x1, p[0]);
        box.y1 = std::max(box.y1, p[1]);
      }
      if (box.x1 - box.x0 < kCoincident && box.y1 - box.y0 < kCoincident) {
        continue;
      }
      const double grow = reach + kCoincident;
      box.x0 -= grow;
      box.y0 -= grow;
      box.x1 += grow;
      box.y1 += grow;
      out.push_back(std::move(c));
    } catch (const Standard_Failure&) {
      // An edge whose curve cannot be evaluated: left out.
    }
  }
  return out;
}

// Whether `a`'s line lies on `b`'s along a stretch: kOverlapOn of its
// spots lie on b's line, within kCoincident beyond the sagitta of b's chord
// there.
bool lies_on(const ViewCurve& a, const ViewCurve& b) {
  int on = 0;
  for (int s = 1; s < kOverlapSpots && on < kOverlapOn; ++s) {
    const Point2& p = a.points[static_cast<std::size_t>(2 * kOverlapChords * s / kOverlapSpots)];
    if (p[0] < b.box.x0 || p[0] > b.box.x1 || p[1] < b.box.y0 || p[1] > b.box.y1) {
      continue;
    }
    for (int k = 0; k < kOverlapChords; ++k) {
      const auto at = static_cast<std::size_t>(2 * k);
      if (distance_to_segment(p, b.points[at], b.points[at + 2]) <= b.sag[static_cast<std::size_t>(k)] + kCoincident) {
        ++on;
        break;
      }
    }
  }
  return on >= kOverlapOn;
}

// The pairs of edges on curves other than lines and conics whose lines lie
// on each other in the view, and the parts with an edge in such a pair
// (true at their indices). Past kOverlapPairLimit pairs the exact algorithm
// is slow on the parts (`slow`); from then on only pairs that would mark a
// part not yet marked are looked at.
struct Overlaps {
  long pairs = 0;
  std::vector<bool> parts;

  bool slow() const { return pairs > kOverlapPairLimit; }
};

Overlaps overlapping_edges(const std::vector<TopoDS_Shape>& parts, const ViewFrame& frame) {
  Overlaps out;
  out.parts.assign(parts.size(), false);
  // Each part's edges sampled on its own thread.
  std::vector<std::vector<ViewCurve>> each(parts.size());
  for_each_part(parts.size(), [&](std::size_t i) { each[i] = view_curves(parts[i], i, frame); });
  std::vector<ViewCurve> all;
  for (std::vector<ViewCurve>& curves : each) {
    for (ViewCurve& c : curves) {
      all.push_back(std::move(c));
    }
  }
  // Swept along the view's x: only lines whose boxes overlap are compared.
  std::sort(all.begin(), all.end(), [](const ViewCurve& a, const ViewCurve& b) { return a.box.x0 < b.box.x0; });
  for (std::size_t i = 0; i < all.size(); ++i) {
    throw_if_cancelled();
    const ViewCurve& a = all[i];
    for (std::size_t j = i + 1; j < all.size() && all[j].box.x0 <= a.box.x1; ++j) {
      const ViewCurve& b = all[j];
      if (b.box.y0 > a.box.y1 || b.box.y1 < a.box.y0) {
        continue;
      }
      if (out.slow() && out.parts[a.part] && out.parts[b.part]) {
        continue;
      }
      if (lies_on(a, b) || lies_on(b, a)) {
        ++out.pairs;
        out.parts[a.part] = true;
        out.parts[b.part] = true;
      }
    }
  }
  return out;
}

// Which parts a view on the quick path projects exactly (true at their
// indices): none of those on which the exact algorithm is slow alone, nor any part
// whose box in the view overlaps one of the parts the quick path takes,
// so that every line one part can hide of another is hidden by one
// algorithm; and none when the exact algorithm is slow on the rest
// together. The two algorithms then draw their parts apart. Where edges'
// lines lie on each other past the limit (`overlaps`, mitcad#2871), every
// part with such an edge counts as slow alone.
std::vector<bool> exact_parts(const std::vector<TopoDS_Shape>& parts, const std::vector<PartCounts>& counts,
                              const Overlaps& overlaps, const ViewFrame& frame) {
  const std::size_t n = parts.size();
  std::vector<bool> exact(n, true);
  std::vector<std::size_t> queue;
  for (std::size_t i = 0; i < n; ++i) {
    if (exact_is_slow(counts[i]) || (overlaps.slow() && overlaps.parts[i])) {
      exact[i] = false;
      queue.push_back(i);
    }
  }
  if (queue.empty() || queue.size() == n) {
    return std::vector<bool>(n, false);
  }
  // Each part's box on its own thread: the tight ones take OCCT's search
  // for each curved face's extremes (mitcad#1997: 10 s for 884 parts).
  std::vector<ViewBox> boxes(n);
  for_each_part(n, [&](std::size_t i) { boxes[i] = view_box(parts[i], frame, exact[i]); });
  while (!queue.empty()) {
    const std::size_t q = queue.back();
    queue.pop_back();
    for (std::size_t i = 0; i < n; ++i) {
      if (exact[i] && boxes[q].overlaps(boxes[i])) {
        exact[i] = false;
        queue.push_back(i);
      }
    }
  }
  PartCounts rest;
  bool any = false;
  for (std::size_t i = 0; i < n; ++i) {
    if (exact[i]) {
      add_counts(rest, counts[i]);
      any = true;
    }
  }
  if (!any || exact_is_slow(rest)) {
    return std::vector<bool>(n, false);
  }
  return exact;
}

template <class T> std::vector<T> picked(const std::vector<T>& items, const std::vector<bool>& which, bool value) {
  std::vector<T> out;
  for (std::size_t i = 0; i < items.size(); ++i) {
    if (which[i] == value) {
      out.push_back(items[i]);
    }
  }
  return out;
}

// The algorithm's lines (its compounds, made when they are asked for:
// "extract" in the trace), then each as a drawn curve ("convert"): fitted
// (add_polygonal) when `tolerance` is given. With several shapes loaded,
// each shape's lines are asked for on their own, so that every drawn curve
// knows its shape (`sources`: each loaded shape's index among those the
// view was given; mitcad#1112); the algorithm keeps each shape's edges
// together, so this costs no more than asking for all at once.
// --- The polygonal algorithm's hidden pieces of the outer contour (mitcad#2612)

// Whether points of the view's plane lie outside every shape of the view: a
// line along the view through the point meets none of their faces. Each
// shape's faces are loaded for that when a point first falls in its box in
// the view; a mesh body's box counts as covered (its faces have no
// surfaces to meet). The lines ask only the faces whose own boxes they pass
// through (detail::BoundaryRays, mitcad#6056). Before, every face of a shape
// whose box holds the point was asked, a free-form one by its whole
// surface's polyhedron: in a reported tube's view from the side that was
// 2.2 of the view's 2.3 seconds.
class OuterSpace {
public:
  // `deviation`: how far the shapes' triangulation deviates from their faces, 0
  // where it is not to be used (covered).
  OuterSpace(const std::vector<TopoDS_Shape>& shapes, const gp_Dir& toward_eye, const gp_Dir& x_axis,
             double deviation = 0.0)
      : eye_(toward_eye), x_(x_axis), y_(toward_eye.Crossed(x_axis)), deviation_(deviation) {
    double nearest = -1e300;
    double farthest = 1e300;
    for (std::size_t i = 0; i < shapes.size(); ++i) {
      const TopoDS_Shape& shape = shapes[i];
      Bnd_Box box;
      // Around the faces themselves, not their triangles, which may lie
      // inside them.
      BRepBndLib::Add(shape, box, false);
      if (box.IsVoid()) {
        continue;
      }
      double xmin = 0.0, ymin = 0.0, zmin = 0.0, xmax = 0.0, ymax = 0.0, zmax = 0.0;
      box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
      Part part;
      part.shape = shape;
      part.index = static_cast<int>(i);
      part.mesh = detail::has_mesh_faces(shape);
      part.low = gp_XYZ(xmin, ymin, zmin);
      part.high = gp_XYZ(xmax, ymax, zmax);
      for (int k = 0; k < 8; ++k) {
        const gp_XYZ corner((k & 1) ? xmax : xmin, (k & 2) ? ymax : ymin, (k & 4) ? zmax : zmin);
        const double u = corner.Dot(x_.XYZ());
        const double v = corner.Dot(y_.XYZ());
        const double w = corner.Dot(eye_.XYZ());
        part.x0 = std::min(part.x0, u);
        part.y0 = std::min(part.y0, v);
        part.x1 = std::max(part.x1, u);
        part.y1 = std::max(part.y1, v);
        nearest = std::max(nearest, w);
        farthest = std::min(farthest, w);
        part.w1 = std::max(part.w1, w);
      }
      parts_.push_back(std::move(part));
    }
    front_ = nearest + 1.0;
    depth_ = nearest - farthest + 2.0;
  }

  bool outside(const Point2& p) { return clear(p, front_ - depth_); }

  // Whether the point surely lies on a shape in the view, by the shapes'
  // triangles (detail::MeshShadow, mitcad#8169), which costs no line: then
  // outside() is false. False says nothing. A shape's triangles are laid out
  // once kLinesFirst lines have asked it: a view with few such points is done
  // before.
  bool covered(const Point2& p) {
    if (!(deviation_ > 0.0)) {
      return false;
    }
    for (Part& part : parts_) {
      if (part.mesh || part.lines < kLinesFirst || p[0] < part.x0 || p[0] > part.x1 || p[1] < part.y0 ||
          p[1] > part.y1) {
        continue;
      }
      if (!part.shadow) {
        part.shadow = std::make_unique<detail::MeshShadow>(part.shape, x_, y_, deviation_);
      }
      if (part.shadow->covers(p[0], p[1])) {
        return true;
      }
    }
    return false;
  }

  // What a line along the view met first in front of a point (the trace).
  struct Met {
    double distance = -1.0;  // how far in front of the point; -1 where not known (a mesh body's box)
    bool own = false;        // on the face given as the point's own
    double square = -1.0;    // the cosine of the angle between the line and that face's normal there
    bool on_edge = false;    // the ray intersection took the point as on the face's boundary
    int passed = 0;          // points passed over as beside their faces (within their edges' tolerance only)
    double tolerance = -1.0; // the largest tolerance of the edges of the face met (or of the last passed over)
    TopoDS_Face face;        // the face met
    gp_Pnt at;               // where
  };

  // The point of the view's plane at `depth` in the model's space.
  gp_Pnt point(const Point2& p, double depth) const {
    return gp_Pnt(x_.XYZ() * p[0] + y_.XYZ() * p[1] + eye_.XYZ() * depth);
  }

  // The index of the shape a face is of, -1 where none (the trace).
  int part_of(const TopoDS_Face& face) const {
    for (std::size_t i = 0; i < parts_.size(); ++i) {
      for (TopExp_Explorer e(parts_[i].shape, TopAbs_FACE); e.More(); e.Next()) {
        if (e.Current().IsSame(face)) {
          return static_cast<int>(i);
        }
      }
    }
    return -1;
  }

  // Whether the line along the view from the point of the view's plane at
  // `depth` (along the view toward the eye) on toward the eye meets no face
  // of the shapes: nothing lies in front of that point (mitcad#5633). Points
  // where it meets the face `own` (when given) within `touch` in front of
  // the point are passed over: the line touches that face there. So are
  // points the ray intersection takes as on a face's boundary only because
  // they lie within its edges' tolerance (it counts those as on the face):
  // the face, bounded by its edges, does not reach the line. Where something
  // is met, `met` (when given) tells what.
  bool clear_in_front(const Point2& p, double depth, const TopoDS_Face* own = nullptr, double touch = 0.0,
                      Met* met = nullptr) {
    return clear(p, depth, true, own, touch, met);
  }

  // Whether the box of the shape of index `own` (among those given) meets
  // the box of another shape: only there can one lie inside the other.
  bool overlaps_other(int own) const {
    const Part* mine = nullptr;
    for (const Part& part : parts_) {
      if (part.index == own) {
        mine = &part;
      }
    }
    if (mine == nullptr) {
      return false;
    }
    for (const Part& part : parts_) {
      if (&part != mine && !part.mesh && part.low.X() <= mine->high.X() && mine->low.X() <= part.high.X() &&
          part.low.Y() <= mine->high.Y() && mine->low.Y() <= part.high.Y() && part.low.Z() <= mine->high.Z() &&
          mine->low.Z() <= part.high.Z()) {
        return true;
      }
    }
    return false;
  }

  // Whether a face of a shape other than the one of index `own` lies in
  // front of the model point `p`, of a shape whose box holds `p`: where two
  // shapes overlap, a point of one inside the other (mitcad#5771). The line
  // along the view from `p` toward the eye must pass through such a face
  // inside its boundary, more than `touch` in front of `p` and not along it
  // (within kGrazing): a line that meets a face only at `p` itself (a face
  // resting on another), across its edge or along it (the face's outline)
  // touches the shape there and does not go behind it.
  bool behind_other(const gp_Pnt& p, int own, double touch) {
    const Point2 q{p.XYZ().Dot(x_.XYZ()), p.XYZ().Dot(y_.XYZ())};
    const double depth = p.XYZ().Dot(eye_.XYZ());
    for (Part& part : parts_) {
      if (part.index == own || part.mesh || p.X() < part.low.X() || p.X() > part.high.X() ||
          p.Y() < part.low.Y() || p.Y() > part.high.Y() || p.Z() < part.low.Z() || p.Z() > part.high.Z()) {
        continue;
      }
      try {
        if (!part.rays) {
          part.rays = std::make_unique<detail::BoundaryRays>(part.shape, Precision::Confusion());
        }
        part.rays->Perform(gp_Lin(point(q, front_), eye_.Reversed()), 0.0, front_ - depth);
        if (!part.rays->IsDone()) {
          continue;
        }
        for (int k = 1; k <= part.rays->NbPnt(); ++k) {
          const double distance = front_ - depth - part.rays->WParameter(k);
          if (distance <= touch || part.rays->State(k) != TopAbs_IN) {
            continue;
          }
          gp_Pnt at;
          gp_Vec du;
          gp_Vec dv;
          BRepAdaptor_Surface(part.rays->Face(k), false)
              .D1(part.rays->UParameter(k), part.rays->VParameter(k), at, du, dv);
          const gp_Vec normal = du.Crossed(dv);
          const double length = normal.Magnitude();
          if (length > 0.0 && std::abs(normal.Dot(gp_Vec(eye_))) >= kGrazing * length) {
            return true;
          }
        }
      } catch (const Standard_Failure&) {
        // Not known to lie behind it: as the algorithm drew it.
      }
    }
    return false;
  }

private:
  // The least cosine of the angle between a line along the view and the
  // normal of a face it meets for behind_other to take the face as lying in
  // front of the point, not along the line (about one degree off it).
  static constexpr double kGrazing = 0.02;

  // `bounded`: whether points within a face's edges' tolerance but outside
  // its edges are passed over (clear_in_front).
  bool clear(const Point2& p, double depth, bool bounded = false, const TopoDS_Face* own = nullptr,
             double touch = 0.0, Met* met = nullptr) {
    if (met != nullptr) {
      *met = Met{};
    }
    for (Part& part : parts_) {
      if (p[0] < part.x0 || p[0] > part.x1 || p[1] < part.y0 || p[1] > part.y1 || part.w1 <= depth) {
        continue;
      }
      if (part.mesh) {
        return false;
      }
      try {
        if (!part.rays) {
          part.rays = std::make_unique<detail::BoundaryRays>(part.shape, Precision::Confusion());
        }
        const gp_Pnt origin(x_.XYZ() * p[0] + y_.XYZ() * p[1] + eye_.XYZ() * front_);
        const gp_Lin line(origin, eye_.Reversed());
        if (!bounded && own == nullptr && met == nullptr) {
          // Any face met will do: those behind the first are not asked.
          ++part.lines;
          part.rays->PerformNearest(line, 0.0, front_ - depth);
          if (!part.rays->IsDone() || part.rays->NbPnt() > 0) {
            return false;
          }
          continue;
        }
        part.rays->Perform(line, 0.0, front_ - depth);
        if (!part.rays->IsDone()) {
          return false;
        }
        // The points come sorted along the line: the last is the nearest to
        // the point tested.
        for (int k = part.rays->NbPnt(); k >= 1; --k) {
          const double distance = front_ - depth - part.rays->WParameter(k);
          const TopoDS_Face& face = part.rays->Face(k);
          const bool on_own = own != nullptr && face.IsSame(*own);
          if (on_own && distance <= touch) {
            continue;
          }
          const bool on_edge = part.rays->State(k) == TopAbs_ON;
          if (bounded && on_edge &&
              within(face).Perform(gp_Pnt2d(part.rays->UParameter(k), part.rays->VParameter(k))) == TopAbs_OUT) {
            if (met != nullptr) {
              ++met->passed;
              met->tolerance = largest_tolerance(face);
            }
            continue;
          }
          if (met != nullptr) {
            met->distance = distance;
            met->own = on_own;
            met->on_edge = on_edge;
            met->tolerance = largest_tolerance(face);
            gp_Pnt at;
            gp_Vec du;
            gp_Vec dv;
            BRepAdaptor_Surface(face, false).D1(part.rays->UParameter(k), part.rays->VParameter(k), at, du, dv);
            const gp_Vec normal = du.Crossed(dv);
            const double length = normal.Magnitude();
            met->square = length > 0.0 ? std::abs(normal.Dot(gp_Vec(eye_))) / length : -1.0;
            met->face = face;
            met->at = at;
          }
          return false;
        }
      } catch (const Standard_Failure&) {
        return false;
      }
    }
    return true;
  }

  // The face's own bounds, to the parameters' confusion (no edge
  // tolerance), made when first needed.
  BRepTopAdaptor_FClass2d& within(const TopoDS_Face& face) {
    std::unique_ptr<BRepTopAdaptor_FClass2d>& made =
        within_[{face.TShape().get(), static_cast<int>(face.Orientation())}];
    if (!made) {
      made = std::make_unique<BRepTopAdaptor_FClass2d>(face, Precision::PConfusion());
    }
    return *made;
  }

  static double largest_tolerance(const TopoDS_Face& face) {
    double largest = BRep_Tool::Tolerance(face);
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      largest = std::max(largest, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
    }
    return largest;
  }

  struct Part {
    TopoDS_Shape shape;
    int index = -1; // among the shapes given
    bool mesh = false;
    gp_XYZ low;  // its box in the model's space
    gp_XYZ high;
    double x0 = 1e300;
    double y0 = 1e300;
    double x1 = -1e300;
    double y1 = -1e300;
    double w1 = -1e300; // the depth of its box's corner nearest the eye
    std::unique_ptr<detail::BoundaryRays> rays;
    int lines = 0; // cast at it by outside()
    std::unique_ptr<detail::MeshShadow> shadow;
  };
  static constexpr int kLinesFirst = 16;
  gp_Dir eye_;
  gp_Dir x_;
  gp_Dir y_;
  double front_ = 0.0; // a depth in front of every shape
  double depth_ = 0.0; // from there through all of them
  double deviation_ = 0.0;
  std::vector<Part> parts_;
  std::map<std::pair<const void*, int>, std::unique_ptr<BRepTopAdaptor_FClass2d>> within_;
};

// A point of the view's plane as a key, on a grid of a millionth of a
// millimetre: the algorithm gives the points where two of its segments
// meet the same coordinates in both.
using PointKey = std::pair<long long, long long>;

PointKey key_of(const Point2& p) { return {std::llround(p[0] * 1e6), std::llround(p[1] * 1e6)}; }

struct PointKeyHash {
  std::size_t operator()(const PointKey& k) const noexcept {
    const std::size_t a = std::hash<long long>()(k.first);
    return a ^ (std::hash<long long>()(k.second) + 0x9e3779b9U + (a << 6) + (a >> 2));
  }
};

// --- The polygonal algorithm's lines of round edges as those edges (mitcad#4961)

// How far a segment's ends may lie off the chord they are a piece of (the
// algorithm cuts its lines out of its chords where they go out of sight).
constexpr double kOnChord = 1e-6;

// How near a line or a circle every point of an edge's projection lies when
// the edge is drawn as one.
constexpr double kExactlyOn = 1e-6;

// How near a circle, as a share of the triangulation's deviation, every
// point of the projection of an edge that is not a circle lies when the edge
// is drawn as arcs of it: the drawn lines' tolerance (kFitted), within which
// its chords were fitted as arcs before (a railing's notch edges on its
// posts' circles lie within a few micrometres of them).
constexpr double kOnCircleShare = kFitted;

// How near a fitted line's end lies to a run's end for both to be one point
// (the algorithm gives a round face's outline and the edge it ends on the
// same point where the edge goes out of sight).
constexpr double kSameEnd = 1e-4;

PointKey end_cell(double x, double y) {
  return {static_cast<long long>(std::floor(x / (2.0 * kSameEnd))),
          static_cast<long long>(std::floor(y / (2.0 * kSameEnd)))};
}

// The polygonal algorithm's segments traced back to the edges whose chords
// they are pieces of, and each run of a round edge's segments drawn as that
// edge's own projected curve between the run's ends (mitcad#4961), as the
// exact path draws it (add_projected): a circle seen square as an arc, any
// other round edge (a circle seen at an angle, an ellipse, a B-spline) as
// the B-spline of its projection. Fitted to lines and arcs, a circle seen at
// an angle became arcs of several circles that neither met nor shared a
// tangent, and a slot's round end, which no one circle fits, chords with
// corners.
//
// An edge is known by its index among the edges of the shapes as loaded (as
// in keep_true_polygonal_outlines), a segment by the chord of a round edge
// (not a line) it lies on, found by the chord's ends in the view's plane.
// The chords' points are the algorithm's points of the triangulation on the
// edge, in the model's coordinates; projected as HLRBRep_PolyHLRToShape
// projects them, they are the very points its lines start and end at.
//
// A run's ends: where the run ends on a point of the triangulation (an end of
// the edge, where the next edge's run starts), the curve is made to end
// exactly there; where it goes out of sight inside a chord, at the curve's
// point nearest it, where the run on the other side of that point (hidden or
// seen) starts too. A run whose ends or middle do not lie on the edge's
// projection within the drawn lines' tolerance, an edge whose projection is
// a straight line (a circle seen edge on too), and an edge without a curve
// are fitted as before (add_fitted).
class EdgeCurves {
public:
  // `deflection`: the view's (DrawingViewSpec::deflection);
  // `mesh_deviation`: the triangulation's (quick_deflection), at least as
  // coarse.
  EdgeCurves(HLRBRep_PolyAlgo& algo, const std::vector<TopoDS_Shape>& loaded, double deflection,
             double mesh_deviation);

  // The index of the round edge the segment is a piece of a chord of; -1
  // when it is none.
  int edge_of(const Segment& segment) const;

  // The chain, a run of segments of the edge, drawn as the edge's own curve
  // into `out`; false when it is not (nothing added).
  bool draw(int edge, const std::vector<Point2>& points, bool closed, bool visible, DrawnKind kind,
            double tolerance, std::vector<DrawnCurve>& out);

  // Whether a drawn run ended away from its chain point (draw); `p` then
  // where the run drawn ends when it is (within kSameEnd) such a point, else
  // `p` itself. The lines fitted after the runs (the outlines inside round
  // faces, the runs draw left) end where the runs drawn do.
  bool any_moved() const { return !moved_.empty(); }
  Point2 moved(const Point2& p) const;

private:
  enum class Mode { Unknown, Fitted, Arc, Curve };
  // A run's end point and where the curve drawn for it ends.
  struct Moved {
    Point2 from;
    Point2 to;
  };
  struct Edge {
    Mode mode = Mode::Unknown;
    int chords = 0;
    // The edge's curve in the view's coordinates (its projection: x, y).
    occ::handle<Geom_Curve> curve;
    double first = 0.0;
    double last = 0.0;
    bool closed = false;
    double tolerance = 0.0;
    // Points of the projection at even steps of the parameter.
    std::vector<double> at;
    std::vector<Point2> points;
    Circle circle; // Mode::Arc: the projection's circle
    // Mode::Arc: the projection is that circle exactly (a circle seen
    // square), not only within the triangulation's deviation of it.
    bool exact = false;
  };
  struct Chord {
    Point2 a;
    Point2 b;
    int edge;
  };
  struct Piece {
    double from = 0.0;
    double to = 0.0;
    const Point2* start = nullptr; // the run's point the piece is to start at exactly
    const Point2* end = nullptr;
  };

  Edge& prepare(int index);
  double nearest(const Edge& e, const Point2& p, double& distance) const;
  bool on_node(int index, const Point2& p) const;
  bool covers(const Edge& e, const std::vector<Point2>& run, double reach) const;
  bool add_arc(const Edge& e, const std::vector<Point2>& points, bool closed, double reach, DrawnCurve drawn,
               std::vector<DrawnCurve>& out, std::vector<Moved>& ends) const;
  bool add_curve(const Edge& e, int index, const std::vector<Point2>& points, bool closed, double tolerance,
                 double reach, const DrawnCurve& drawn, std::vector<DrawnCurve>& out,
                 std::vector<Moved>& ends) const;
  void record(const Moved& m);
  void trace_round(int index, const Edge& e, const std::vector<Point2>& points, bool closed, bool visible,
                   double tolerance, bool done, const std::vector<DrawnCurve>& out, std::size_t before,
                   const std::vector<Moved>& ends) const;

  // The view's deviation, to which the B-splines drawn are sampled.
  double deflection_;
  // The triangulation's deviation (quick_deflection), within which an edge's
  // projection on a circle is drawn as arcs of it (kOnCircleShare).
  double mesh_deviation_;
  gp_Trsf to_view_;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges_;
  std::vector<Edge> info_;
  std::vector<Chord> chords_;
  std::unordered_map<PointKey, std::vector<std::size_t>, PointKeyHash> at_;
  // Moved ends by cells of 2 kSameEnd, each in every cell its kSameEnd
  // round it touches.
  std::unordered_map<PointKey, std::vector<Moved>, PointKeyHash> moved_;
  // The chords by the cells (cell_ wide) their boxes touch; those across
  // many cells in long_.
  PointKey chord_cell(double x, double y) const;
  double cell_ = 0.0;
  std::unordered_map<PointKey, std::vector<std::size_t>, PointKeyHash> cells_;
  std::vector<std::size_t> long_;
};

// Whether a run going from a to b turns straight back there, on to c: the
// end of the shorter of the two segments lies on the other. Copies of an
// edge that share a point do (mitcad#6790).
bool turns_back(const Point2& a, const Point2& b, const Point2& c) {
  const Point2 u = minus2(a, b);
  const Point2 v = minus2(c, b);
  return dot2(u, v) > 0.0 &&
         std::abs(cross2(u, v)) <= kOnChord * std::max(std::hypot(u[0], u[1]), std::hypot(v[0], v[1]));
}

bool turns_back(const std::vector<Point2>& run) {
  for (std::size_t k = 1; k + 1 < run.size(); ++k) {
    if (turns_back(run[k - 1], run[k], run[k + 1])) {
      return true;
    }
  }
  return false;
}

// The run in pieces between the points where it turns straight back; a
// closed one from the first of them.
std::vector<Chain> split_where_it_turns_back(const Chain& chain) {
  std::vector<Point2> run = chain.points;
  if (chain.closed) {
    const std::size_t n = run.size() - 1; // the last point is the first
    for (std::size_t k = 0; k < n; ++k) {
      if (turns_back(run[(k + n - 1) % n], run[k], run[(k + 1) % n])) {
        run.pop_back();
        std::rotate(run.begin(), run.begin() + static_cast<std::ptrdiff_t>(k), run.end());
        const Point2 first = run.front();
        run.push_back(first);
        break;
      }
    }
  }
  std::vector<Chain> pieces;
  std::size_t start = 0;
  for (std::size_t k = 1; k < run.size(); ++k) {
    if (k + 1 == run.size() || turns_back(run[k - 1], run[k], run[k + 1])) {
      Chain piece;
      piece.points.assign(run.begin() + static_cast<std::ptrdiff_t>(start),
                          run.begin() + static_cast<std::ptrdiff_t>(k) + 1);
      pieces.push_back(std::move(piece));
      start = k;
    }
  }
  return pieces;
}

// Whether an edge has a curve other than a straight line.
bool round_edge(const TopoDS_Edge& edge) {
  if (BRep_Tool::Degenerated(edge)) {
    return false;
  }
  double first = 0.0;
  double last = 0.0;
  TopLoc_Location location;
  occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
  for (occ::handle<Geom_TrimmedCurve> t = occ::handle<Geom_TrimmedCurve>::DownCast(curve); !t.IsNull();
       t = occ::handle<Geom_TrimmedCurve>::DownCast(curve)) {
    curve = t->BasisCurve();
  }
  return !curve.IsNull() && occ::handle<Geom_Line>::DownCast(curve).IsNull();
}

EdgeCurves::EdgeCurves(HLRBRep_PolyAlgo& algo, const std::vector<TopoDS_Shape>& loaded, double deflection,
                       double mesh_deviation)
    : deflection_(deflection), mesh_deviation_(mesh_deviation), to_view_(algo.Projector().Transformation()) {
  const occ::handle<HLRAlgo_PolyAlgo>& data = algo.Algo();
  if (data.IsNull()) {
    return;
  }
  BRep_Builder builder;
  TopoDS_Compound all;
  builder.MakeCompound(all);
  for (const TopoDS_Shape& shape : loaded) {
    builder.Add(all, shape);
  }
  TopExp::MapShapes(all, TopAbs_EDGE, edges_);
  info_.resize(static_cast<std::size_t>(edges_.Extent()) + 1);
  std::vector<signed char> is_round(info_.size(), -1);
  NCollection_Array1<occ::handle<HLRAlgo_PolyShellData>>& shells = data->ChangePolyShell();
  for (int s = shells.Lower(); s <= shells.Upper(); ++s) {
    if (shells.Value(s).IsNull()) {
      continue;
    }
    for (NCollection_List<HLRAlgo_BiPoint>::Iterator it(shells.ChangeValue(s)->Edges()); it.More(); it.Next()) {
      HLRAlgo_BiPoint& chord = it.ChangeValue();
      const int index = chord.Indices().ShapeIndex;
      // A line inside a face (its outline) is on no edge.
      if (chord.IntLine() || index < 1 || index > edges_.Extent()) {
        continue;
      }
      const std::size_t i = static_cast<std::size_t>(index);
      if (is_round[i] < 0) {
        is_round[i] = round_edge(TopoDS::Edge(edges_.FindKey(index))) ? 1 : 0;
      }
      if (is_round[i] == 0) {
        continue;
      }
      gp_XYZ a = chord.Points().Pnt1;
      gp_XYZ b = chord.Points().Pnt2;
      to_view_.Transforms(a);
      to_view_.Transforms(b);
      const Chord c{{a.X(), a.Y()}, {b.X(), b.Y()}, index};
      at_[key_of(c.a)].push_back(chords_.size());
      at_[key_of(c.b)].push_back(chords_.size());
      chords_.push_back(c);
      ++info_[i].chords;
    }
  }
  // The chords by the cells their boxes touch, for the pieces of a chord
  // between two points where it goes out of sight and back (neither end on
  // a chord's end); cells twice the chords' mean length.
  if (chords_.empty()) {
    return;
  }
  double total = 0.0;
  for (const Chord& c : chords_) {
    total += std::hypot(c.b[0] - c.a[0], c.b[1] - c.a[1]);
  }
  cell_ = 2.0 * total / static_cast<double>(chords_.size());
  if (!(cell_ > 0.0) || !std::isfinite(cell_)) {
    cell_ = 0.0;
    return;
  }
  for (std::size_t n = 0; n < chords_.size(); ++n) {
    const Chord& c = chords_[n];
    const PointKey low = chord_cell(std::min(c.a[0], c.b[0]), std::min(c.a[1], c.b[1]));
    const PointKey high = chord_cell(std::max(c.a[0], c.b[0]), std::max(c.a[1], c.b[1]));
    if ((high.first - low.first + 1) * (high.second - low.second + 1) > 256) {
      long_.push_back(n);
      continue;
    }
    for (long long x = low.first; x <= high.first; ++x) {
      for (long long y = low.second; y <= high.second; ++y) {
        cells_[{x, y}].push_back(n);
      }
    }
  }
}

PointKey EdgeCurves::chord_cell(double x, double y) const {
  return {static_cast<long long>(std::floor(x / cell_)), static_cast<long long>(std::floor(y / cell_))};
}

int EdgeCurves::edge_of(const Segment& segment) const {
  if (chords_.empty()) {
    return -1;
  }
  const auto contains = [&](const Chord& c) {
    const Point2 d = minus2(c.b, c.a);
    const double length = std::hypot(d[0], d[1]);
    if (!(length > 0.0)) {
      return false;
    }
    for (const Point2& p : segment) {
      const Point2 v = minus2(p, c.a);
      const double along = dot2(v, d) / length;
      if (std::abs(cross2(d, v)) / length > kOnChord || along < -kOnChord || along > length + kOnChord) {
        return false;
      }
    }
    return true;
  };
  // The cell of an end first, then those beside it (a point on a cell's
  // border may round either way).
  for (int pass = 0; pass < 2; ++pass) {
    for (const Point2& p : segment) {
      const PointKey k = key_of(p);
      for (long long dx = -1; dx <= 1; ++dx) {
        for (long long dy = -1; dy <= 1; ++dy) {
          if ((pass == 0) != (dx == 0 && dy == 0)) {
            continue;
          }
          const auto found = at_.find({k.first + dx, k.second + dy});
          if (found == at_.end()) {
            continue;
          }
          for (const std::size_t c : found->second) {
            if (contains(chords_[c])) {
              return chords_[c].edge;
            }
          }
        }
      }
    }
  }
  // A piece inside a chord: the chords whose boxes touch the cell of its
  // middle, which lies on the chord.
  if (cell_ > 0.0) {
    const Point2 middle{0.5 * (segment[0][0] + segment[1][0]), 0.5 * (segment[0][1] + segment[1][1])};
    const auto found = cells_.find(chord_cell(middle[0], middle[1]));
    if (found != cells_.end()) {
      for (const std::size_t c : found->second) {
        if (contains(chords_[c])) {
          return chords_[c].edge;
        }
      }
    }
    for (const std::size_t c : long_) {
      if (contains(chords_[c])) {
        return chords_[c].edge;
      }
    }
  }
  return -1;
}

bool EdgeCurves::on_node(int index, const Point2& p) const {
  const PointKey k = key_of(p);
  for (long long dx = -1; dx <= 1; ++dx) {
    for (long long dy = -1; dy <= 1; ++dy) {
      const auto found = at_.find({k.first + dx, k.second + dy});
      if (found == at_.end()) {
        continue;
      }
      for (const std::size_t c : found->second) {
        const Chord& chord = chords_[c];
        if (chord.edge == index && (std::hypot(chord.a[0] - p[0], chord.a[1] - p[1]) <= kOnChord ||
                                    std::hypot(chord.b[0] - p[0], chord.b[1] - p[1]) <= kOnChord)) {
          return true;
        }
      }
    }
  }
  return false;
}

void EdgeCurves::record(const Moved& m) {
  const double shift = std::hypot(m.to[0] - m.from[0], m.to[1] - m.from[1]);
  if (!(shift > 0.0)) {
    return;
  }
  // The first run's end at a point stays (the runs of one edge on both
  // sides of a point end at the same parameter).
  const PointKey own = end_cell(m.from[0], m.from[1]);
  const auto there = moved_.find(own);
  if (there != moved_.end()) {
    for (const Moved& other : there->second) {
      if (std::hypot(other.from[0] - m.from[0], other.from[1] - m.from[1]) <= kSameEnd) {
        return;
      }
    }
  }
  std::vector<PointKey> cells;
  for (const double dx : {-kSameEnd, kSameEnd}) {
    for (const double dy : {-kSameEnd, kSameEnd}) {
      const PointKey k = end_cell(m.from[0] + dx, m.from[1] + dy);
      if (std::find(cells.begin(), cells.end(), k) == cells.end()) {
        cells.push_back(k);
      }
    }
  }
  for (const PointKey& k : cells) {
    moved_[k].push_back(m);
  }
}

Point2 EdgeCurves::moved(const Point2& p) const {
  const auto found = moved_.find(end_cell(p[0], p[1]));
  if (found == moved_.end()) {
    return p;
  }
  const Moved* best = nullptr;
  double nearest = kSameEnd;
  for (const Moved& m : found->second) {
    const double d = std::hypot(m.from[0] - p[0], m.from[1] - p[1]);
    if (d <= nearest) {
      nearest = d;
      best = &m;
    }
  }
  return best != nullptr ? best->to : p;
}

// The edge's projection looked at once: a line (fitted), a circle (drawn as
// arcs) or another curve (drawn as B-splines), and points along it to find
// a parameter by (nearest). Mode::Fitted where any of it fails.
EdgeCurves::Edge& EdgeCurves::prepare(int index) {
  Edge& e = info_[static_cast<std::size_t>(index)];
  if (e.mode != Mode::Unknown) {
    return e;
  }
  e.mode = Mode::Fitted;
  try {
    const TopoDS_Edge& edge = TopoDS::Edge(edges_.FindKey(index));
    TopLoc_Location location;
    double first = 0.0;
    double last = 0.0;
    occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
    if (curve.IsNull() || !(last > first)) {
      return e;
    }
    for (occ::handle<Geom_TrimmedCurve> t = occ::handle<Geom_TrimmedCurve>::DownCast(curve); !t.IsNull();
         t = occ::handle<Geom_TrimmedCurve>::DownCast(curve)) {
      curve = t->BasisCurve();
    }
    e.curve = occ::handle<Geom_Curve>::DownCast(curve->Transformed(to_view_.Multiplied(location.Transformation())));
    if (e.curve.IsNull()) {
      return e;
    }
    e.first = first;
    e.last = last;
    TopoDS_Vertex v1;
    TopoDS_Vertex v2;
    TopExp::Vertices(edge, v1, v2);
    e.closed = !v1.IsNull() && v1.IsSame(v2);
    e.tolerance = BRep_Tool::Tolerance(edge);
    const int steps = std::min(std::max(2 * e.chords + 8, 16), 256);
    for (int k = 0; k <= steps; ++k) {
      const double t = first + (last - first) * k / steps;
      const gp_Pnt p = e.curve->Value(t);
      e.at.push_back(t);
      e.points.push_back({p.X(), p.Y()});
    }
    // A straight line in the view (a straight B-spline, a circle seen edge
    // on): fitted, as lines, when it is straight within the drawn lines'
    // tolerance (kOnCircleShare of the triangulation's deviation), as its
    // chords were fitted. A free-form circle seen edge on is not straight
    // within a micrometre, and its projection runs to one end and back over
    // itself; drawn as a B-spline, at its ends the projection's derivative
    // all but vanishes (mitcad#4961: a bearing's edge in a view from above
    // at 1:2 and 1:5 lost the last 7 mm before its end).
    const double fitting = std::max(kExactlyOn, kOnCircleShare * mesh_deviation_);
    const Point2 origin = e.points.front();
    Point2 farthest = origin;
    double reach = 0.0;
    for (const Point2& p : e.points) {
      const double d = std::hypot(p[0] - origin[0], p[1] - origin[1]);
      if (d > reach) {
        reach = d;
        farthest = p;
      }
    }
    if (!(reach > kExactlyOn)) {
      return e;
    }
    // A circle in the view: arcs, as add_projected draws a circle seen
    // square, about its own centre (however little of it the edge is); a
    // B-spline's too, as the triangulation's chords were fitted (the circle
    // nearest its points, when they all lie on it, below).
    const occ::handle<Geom_Circle> exact = occ::handle<Geom_Circle>::DownCast(e.curve);
    if (!exact.IsNull() && std::abs(exact->Axis().Direction().Z()) >= 1.0 - 1e-12) {
      const gp_Pnt center = exact->Location();
      e.circle.center = {center.X(), center.Y()};
      e.circle.radius = exact->Radius();
      e.exact = true;
      e.mode = Mode::Arc;
      return e;
    }
    const Point2 u{(farthest[0] - origin[0]) / reach, (farthest[1] - origin[1]) / reach};
    bool straight = true;
    for (const Point2& p : e.points) {
      straight = straight && std::abs(cross2(u, minus2(p, origin))) <= fitting;
    }
    if (straight) {
      return e;
    }
    // Not a circle but on one (a notch's B-spline edge on a tube's round,
    // seen along the tube, an approximation of the intersection): within the
    // drawn lines' tolerance, as the arcs fitted to its chords drew it. Its
    // span is the farthest of its points from the first, not its ends'
    // distance: a projection that runs almost round has its ends close
    // together.
    const double on_circle = fitting;
    Circle circle;
    if (fit_circle(e.points, 0, e.points.size() - 1, circle, reach)) {
      bool on = true;
      for (const Point2& p : e.points) {
        on = on && std::abs(std::hypot(p[0] - circle.center[0], p[1] - circle.center[1]) - circle.radius) <=
                       on_circle;
      }
      if (on) {
        e.circle = circle;
        e.mode = Mode::Arc;
        return e;
      }
    }
    e.mode = Mode::Curve;
  } catch (const Standard_Failure&) {
    e.mode = Mode::Fitted;
  }
  return e;
}

// The parameter of the edge's projection nearest the point, and the distance
// between them in the view: from the nearest of the points along it, by
// Newton's steps between the points beside that one.
double EdgeCurves::nearest(const Edge& e, const Point2& p, double& distance) const {
  std::size_t best = 0;
  double best_squared = 1e300;
  for (std::size_t k = 0; k < e.points.size(); ++k) {
    const Point2 v = minus2(e.points[k], p);
    const double squared = dot2(v, v);
    if (squared < best_squared) {
      best_squared = squared;
      best = k;
    }
  }
  const double low = e.at[best > 0 ? best - 1 : 0];
  const double high = e.at[std::min(best + 1, e.at.size() - 1)];
  double t = e.at[best];
  for (int step = 0; step < 16; ++step) {
    gp_Pnt q;
    gp_Vec d1;
    gp_Vec d2;
    e.curve->D2(t, q, d1, d2);
    const double ex = q.X() - p[0];
    const double ey = q.Y() - p[1];
    const double slope = ex * d1.X() + ey * d1.Y();
    const double bend = d1.X() * d1.X() + d1.Y() * d1.Y() + ex * d2.X() + ey * d2.Y();
    if (!(bend > 0.0)) {
      break;
    }
    const double next = std::min(std::max(t - slope / bend, low), high);
    const bool done = std::abs(next - t) <= 1e-14 * (1.0 + std::abs(t));
    t = next;
    if (done) {
      break;
    }
  }
  const gp_Pnt q = e.curve->Value(t);
  distance = std::hypot(q.X() - p[0], q.Y() - p[1]);
  if (distance > std::sqrt(best_squared)) {
    distance = std::sqrt(best_squared);
    t = e.at[best];
  }
  return t;
}

// A run of a circle in the view as an arc of it: from the angle of its first
// point round to that of its last (each at the circle's point on the line
// from the centre through it), the way the run turns; a closed run whole
// when it goes round the circle. A run that turns back over itself, closed or
// open, once over the angle its points cover, from the least to the greatest:
// two copies of the arc in the view (mitcad#6790), or a closed edge lying on
// part of the circle (mitcad#6952: a hole's edge where it leaves through a
// round, seen along the round, runs out over an arc and back over it).
// An open run of an edge only near a circle on the circle through its ends.
bool EdgeCurves::add_arc(const Edge& e, const std::vector<Point2>& points, bool closed, double reach,
                         DrawnCurve drawn, std::vector<DrawnCurve>& out, std::vector<Moved>& ends) const {
  Circle c = e.circle;
  // An edge only near a circle (not Edge::exact): an open run as an arc of
  // the circle through the run's two ends, so that it ends exactly where the
  // next piece starts (another edge's B-spline, a fitted line, the run on the
  // other side of where the edge goes out of sight). On the edge's own
  // circle its ends lay up to the triangulation's deviation off those
  // points: in an isometric view, steps of 5 to 8 micrometres to the next
  // edge. The circle nearest the run's points between, when its radius is
  // the edge's within the reach; else the one of the edge's radius, its
  // centre on the side of the edge's centre.
  const bool through_ends = !e.exact && !closed;
  if (through_ends) {
    if (turns_back(points)) {
      return false; // its ends do not span it (split_where_it_turns_back)
    }
    const bool nearest = points.size() >= 3 && fit_circle_through(points, 0, points.size() - 1, c) &&
                         std::abs(c.radius - e.circle.radius) <= reach;
    if (!nearest) {
      const Point2 d = minus2(points.back(), points.front());
      const double chord = std::hypot(d[0], d[1]);
      const double half = 0.5 * chord;
      if (!(chord > 1e-12) || !(e.circle.radius > half)) {
        return false;
      }
      const Point2 middle{0.5 * (points.front()[0] + points.back()[0]),
                          0.5 * (points.front()[1] + points.back()[1])};
      const Point2 n{-d[1] / chord, d[0] / chord};
      const double s = std::sqrt(e.circle.radius * e.circle.radius - half * half);
      const double side = dot2(minus2(e.circle.center, middle), n) < 0.0 ? -1.0 : 1.0;
      c.center = {middle[0] + side * s * n[0], middle[1] + side * s * n[1]};
      c.radius = e.circle.radius;
    }
  }
  for (const Point2& p : points) {
    if (std::abs(std::hypot(p[0] - c.center[0], p[1] - c.center[1]) - c.radius) > reach) {
      return false;
    }
  }
  drawn.type = DrawnCurve::Type::Arc;
  drawn.center = c.center;
  drawn.radius = c.radius;
  // The angles the run passes, from its first point's, and the points where
  // they are least and greatest: the run's ends when it goes one way.
  double at = 0.0;
  double low = 0.0;
  double high = 0.0;
  std::size_t lowest = 0;
  std::size_t highest = 0;
  for (std::size_t k = 0; k + 1 < points.size(); ++k) {
    const Point2 a = minus2(points[k], c.center);
    const Point2 b = minus2(points[k + 1], c.center);
    at += std::atan2(cross2(a, b), dot2(a, b));
    if (at < low) {
      low = at;
      lowest = k + 1;
    } else if (at > high) {
      high = at;
      highest = k + 1;
    }
  }
  const double sweep = high - low;
  if (!(sweep > 0.0)) {
    return false;
  }
  // An end on the circle (already there when the circle passes through it).
  const auto end_at = [&](const Point2& p) {
    const Point2 v = minus2(p, c.center);
    const double length = std::hypot(v[0], v[1]);
    if (!through_ends && length > 0.0) {
      ends.push_back({p, {c.center[0] + c.radius * v[0] / length, c.center[1] + c.radius * v[1] / length}});
    }
  };
  // Back at its first point a closed run has turned a whole number of times:
  // once round the centre, or not at all.
  if (closed && (std::abs(at) > 0.5 * kTurn || sweep >= kTurn - 1e-6)) {
    drawn.start = 0.0;
    drawn.end = kTurn;
  } else {
    if (sweep > kTurn + 1e-9) {
      return false;
    }
    const Point2 from = minus2(points[lowest], c.center);
    drawn.start = normalized_angle(std::atan2(from[1], from[0]));
    drawn.end = drawn.start + std::min(sweep, kTurn);
    if (closed) {
      // The lines that end where the edge turns back (a hole's outlines) end
      // on the arc's ends.
      end_at(points[lowest]);
      end_at(points[highest]);
    }
  }
  if (!closed) {
    end_at(points.front());
    end_at(points.back());
  }
  out.push_back(std::move(drawn));
  return true;
}

// Whether the run passes within `reach` of every point looked at along the
// edge's projection: a closed run that goes out and back over a piece of the
// edge (mitcad#6790) does not.
bool EdgeCurves::covers(const Edge& e, const std::vector<Point2>& run, double reach) const {
  for (const Point2& p : e.points) {
    bool reached = false;
    for (std::size_t k = 0; k + 1 < run.size() && !reached; ++k) {
      const Point2 d = minus2(run[k + 1], run[k]);
      const Point2 v = minus2(p, run[k]);
      const double squared = dot2(d, d);
      const double t = squared > 0.0 ? std::min(std::max(dot2(v, d) / squared, 0.0), 1.0) : 0.0;
      reached = std::hypot(v[0] - t * d[0], v[1] - t * d[1]) <= reach;
    }
    if (!reached) {
      return false;
    }
  }
  return true;
}

// A run of another round edge as the B-spline of its projection between
// the parameters of its ends: on an edge that is not closed between the
// two; on a closed one the way round that passes its middle point, in two
// pieces that meet at the edge's ends where it runs over them and the curve
// is not periodic; a closed run the whole edge, when it goes all along it
// (covers). Its points (the line an
// export draws, what picks measure) at the drawn lines' `tolerance`, as the
// lines fitted on this path are within it: at the view's own deviation, far
// finer on a large assembly, each round edge seen at an angle held hundreds
// of points, all measured by a pick near it (mitcad#4961). Each span between
// two of them is checked in its middle (sample_checked).
bool EdgeCurves::add_curve(const Edge& e, int index, const std::vector<Point2>& points, bool closed,
                           double tolerance, double reach, const DrawnCurve& drawn, std::vector<DrawnCurve>& out,
                           std::vector<Moved>& ends) const {
  const double period = e.last - e.first;
  std::vector<Piece> pieces;
  if (closed) {
    if (!e.closed || !covers(e, points, 2.0 * reach)) {
      return false;
    }
    pieces.push_back({e.first, e.last, nullptr, nullptr});
  } else {
    if (turns_back(points)) {
      // Its ends do not span it; on a closed edge the way round between them
      // would be nearly the whole edge (split_where_it_turns_back).
      return false;
    }
    const Point2& a = points.front();
    const Point2& b = points.back();
    const Point2 middle = points.size() >= 3 ? points[points.size() / 2]
                                             : Point2{0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])};
    double da = 0.0;
    double db = 0.0;
    double dm = 0.0;
    const double ta = nearest(e, a, da);
    const double tb = nearest(e, b, db);
    const double tm = nearest(e, middle, dm);
    if (da > reach || db > reach || dm > reach) {
      return false;
    }
    const double slack = 1e-9 * period;
    if (!e.closed) {
      const bool forward = ta <= tb;
      const double low = forward ? ta : tb;
      const double high = forward ? tb : ta;
      if (!(high - low > slack) || tm < low - slack || tm > high + slack) {
        return false;
      }
      pieces.push_back({low, high, forward ? &a : &b, forward ? &b : &a});
    } else {
      const auto wrap = [&](double x) {
        double r = std::fmod(x, period);
        if (r < 0.0) {
          r += period;
        }
        return r;
      };
      const double oa = wrap(ta - e.first);
      const double ob = wrap(tb - e.first);
      const double to_b = wrap(ob - oa);
      const bool forward = wrap(wrap(tm - e.first) - oa) <= to_b;
      const double start = forward ? oa : ob;
      const double length = forward ? to_b : wrap(oa - ob);
      if (!(length > slack)) {
        return false;
      }
      const Point2* from = forward ? &a : &b;
      const Point2* to = forward ? &b : &a;
      const double s = e.first + start;
      const double t = s + length;
      if (t <= e.last + slack) {
        pieces.push_back({s, std::min(t, e.last), from, to});
      } else if (e.curve->IsPeriodic()) {
        pieces.push_back({s, t, from, to});
      } else {
        pieces.push_back({s, e.last, from, nullptr});
        pieces.push_back({e.first, t - period, nullptr, to});
      }
    }
  }
  std::vector<DrawnCurve> made;
  for (const Piece& piece : pieces) {
    if (!(piece.to > piece.from)) {
      return false;
    }
    occ::handle<Geom_BSplineCurve> spline;
    const occ::handle<Geom_TrimmedCurve> trimmed = new Geom_TrimmedCurve(e.curve, piece.from, piece.to);
    try {
      spline = GeomConvert::CurveToBSplineCurve(trimmed);
    } catch (const Standard_Failure&) {
      spline.Nullify();
    }
    if (spline.IsNull()) {
      // An offset curve or another that converts only within a tolerance.
      GeomConvert_ApproxCurve approx(trimmed, 1e-6, GeomAbs_C2, 64, 9);
      if (approx.HasResult() && approx.MaxError() <= kSplineError) {
        spline = approx.Curve();
      }
    }
    if (spline.IsNull()) {
      return false;
    }
    if (spline->IsPeriodic()) {
      spline->SetNotPeriodic();
    }
    // Its projection: the poles in the view's plane (a parallel projection
    // keeps the weights and knots).
    for (int i = 1; i <= spline->NbPoles(); ++i) {
      const gp_Pnt p = spline->Pole(i);
      spline->SetPole(i, gp_Pnt(p.X(), p.Y(), 0.0));
    }
    // Ends on the triangulation's points where the run ends on one: where
    // the next edge's run starts. Where it goes out of sight on a chord the
    // edge's own point, at the parameter both runs there end at; the lines
    // fitted from that point start there (moved).
    std::vector<Moved> piece_ends;
    const auto snap = [&](const Point2* p, int pole) {
      if (p == nullptr) {
        return true;
      }
      if (!on_node(index, *p)) {
        const gp_Pnt q = spline->Pole(pole);
        piece_ends.push_back({*p, {q.X(), q.Y()}});
        return true;
      }
      const gp_Pnt q = spline->Pole(pole);
      if (std::hypot(q.X() - (*p)[0], q.Y() - (*p)[1]) > reach) {
        return false;
      }
      spline->SetPole(pole, gp_Pnt((*p)[0], (*p)[1], 0.0));
      return true;
    };
    if (!snap(piece.start, 1) || !snap(piece.end, spline->NbPoles())) {
      return false;
    }
    DrawnCurve c = drawn;
    set_spline(c, *spline);
    const GeomAdaptor_Curve adaptor(spline);
    const double along = std::max(deflection_, tolerance);
    for (const gp_Pnt& p : sample_checked(adaptor, adaptor.FirstParameter(), adaptor.LastParameter(), along)) {
      c.points.push_back({p.X(), p.Y()});
    }
    made.push_back(std::move(c));
    ends.insert(ends.end(), piece_ends.begin(), piece_ends.end());
  }
  for (DrawnCurve& c : made) {
    out.push_back(std::move(c));
  }
  return true;
}

// MITCAD_DRAWING_TRACE=rounds (mitcad#4961): a line per run of a round edge
// on the quick path: the view's direction, the edge's mode, the run's ends
// and box, the edge's own ends, each curve drawn for it (its box; an arc's circle and angles) and
// the ends it moved, all in the view's coordinates, so that a line drawn
// wrong or missing is traced to the run that drew it.
void EdgeCurves::trace_round(int index, const Edge& e, const std::vector<Point2>& points, bool closed,
                             bool visible, double tolerance, bool done, const std::vector<DrawnCurve>& out,
                             std::size_t before, const std::vector<Moved>& ends) const {
  static const char* const modes[] = {"unknown", "fitted", "arc", "curve"};
  const auto box = [](const std::vector<Point2>& at) {
    double lo[2] = {1e300, 1e300};
    double hi[2] = {-1e300, -1e300};
    for (const Point2& p : at) {
      for (int k = 0; k < 2; ++k) {
        lo[k] = std::min(lo[k], p[static_cast<std::size_t>(k)]);
        hi[k] = std::max(hi[k], p[static_cast<std::size_t>(k)]);
      }
    }
    char text[128];
    std::snprintf(text, sizeof text, "%.4f,%.4f,%.4f,%.4f", lo[0], lo[1], hi[0], hi[1]);
    return std::string(text);
  };
  const gp_XYZ toward = to_view_.VectorialPart().Row(3);
  char text[512];
  std::snprintf(text, sizeof text,
                "drawing-trace: round view=%.3f,%.3f,%.3f edge=%d mode=%s exact=%d edge_closed=%d run_closed=%d "
                "seen=%d points=%u from=%.4f,%.4f to=%.4f,%.4f box=%s tolerance=%.4f edge_tolerance=%.3g drawn=%d",
                toward.X(), toward.Y(), toward.Z(), index, modes[static_cast<std::size_t>(e.mode)], e.exact ? 1 : 0,
                e.closed ? 1 : 0, closed ? 1 : 0, visible ? 1 : 0, static_cast<unsigned>(points.size()),
                points.front()[0], points.front()[1], points.back()[0], points.back()[1], box(points).c_str(),
                tolerance, e.tolerance, done ? 1 : 0);
  std::string line = text;
  // The edge's own ends in the view: a run that ends on one ends where the
  // edge does (at a vertex), not where it goes out of sight.
  if (!e.points.empty()) {
    std::snprintf(text, sizeof text, " edge_from=%.4f,%.4f edge_to=%.4f,%.4f", e.points.front()[0],
                  e.points.front()[1], e.points.back()[0], e.points.back()[1]);
    line += text;
  }
  for (std::size_t k = before; k < out.size(); ++k) {
    const DrawnCurve& c = out[k];
    if (c.type == DrawnCurve::Type::Arc) {
      std::snprintf(text, sizeof text, " arc=%.4f,%.4f,%.4f,%.6f,%.6f", c.center[0], c.center[1], c.radius, c.start,
                    c.end);
    } else {
      std::snprintf(text, sizeof text, " curve=%u:%s", static_cast<unsigned>(c.points.size()),
                    box(c.points).c_str());
    }
    line += text;
  }
  for (const Moved& m : ends) {
    std::snprintf(text, sizeof text, " moved=%.4f,%.4f>%.4f,%.4f", m.from[0], m.from[1], m.to[0], m.to[1]);
    line += text;
  }
  std::fprintf(stderr, "%s\n", line.c_str());
}

bool EdgeCurves::draw(int index, const std::vector<Point2>& points, bool closed, bool visible, DrawnKind kind,
                      double tolerance, std::vector<DrawnCurve>& out) {
  if (index < 1 || static_cast<std::size_t>(index) >= info_.size() || points.size() < 2) {
    return false;
  }
  try {
    const Edge& e = prepare(index);
    // The chords' points lie on the edge (within its tolerance), the points
    // where a run goes out of sight on a chord within the triangulation's
    // deviation of it.
    const double reach = tolerance + 2.0 * e.tolerance + 1e-6;
    DrawnCurve drawn;
    drawn.visible = visible;
    drawn.kind = kind;
    std::vector<Moved> ends;
    const std::size_t before = out.size();
    bool done = false;
    if (e.mode == Mode::Arc) {
      done = add_arc(e, points, closed, reach, drawn, out, ends);
    } else if (e.mode == Mode::Curve) {
      done = add_curve(e, index, points, closed, tolerance, reach, drawn, out, ends);
    }
    if (done) {
      for (const Moved& m : ends) {
        record(m);
      }
    }
    if (trace_mode().rounds) {
      trace_round(index, e, points, closed, visible, tolerance, done, out, before, ends);
    }
    return done;
  } catch (const Standard_Failure&) {
    // Fitted, as before.
  }
  return false;
}

// A compound of the polygonal algorithm's lines: its straight segments in
// the view's plane, each with the round edge it is a piece of (-1 for none,
// EdgeCurves::edge_of), and any other edge as it is.
struct CompoundLines {
  std::vector<Segment> segments;
  std::vector<int> edges;
  std::vector<TopoDS_Edge> others;
};

CompoundLines lines_of(const TopoDS_Shape& compound, const EdgeCurves* curves) {
  CompoundLines out;
  if (compound.IsNull()) {
    return out;
  }
  for (TopExp_Explorer it(compound, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() != GeomAbs_Line) {
      out.others.push_back(edge);
      continue;
    }
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    const Segment segment{Point2{a.X(), a.Y()}, Point2{b.X(), b.Y()}};
    out.segments.push_back(segment);
    out.edges.push_back(curves != nullptr ? curves->edge_of(segment) : -1);
  }
  return out;
}

// One kind of the polygonal algorithm's lines of one shape, seen or hidden;
// `shown`: drawn (hidden lines only with the view's hidden edges).
struct PolygonalLines {
  CompoundLines lines;
  bool visible = true;
  DrawnKind kind = DrawnKind::Sharp;
  int source = -1;
  bool shown = true;
};

// Whether the set holds the point's key or one beside it.
bool holds(const std::set<PointKey>& keys, const Point2& p) {
  const PointKey k = key_of(p);
  for (long long dx = -1; dx <= 1; ++dx) {
    for (long long dy = -1; dy <= 1; ++dy) {
      if (keys.count({k.first + dx, k.second + dy}) != 0) {
        return true;
      }
    }
  }
  return false;
}

// The hidden pieces of the view's outer contour moved to the seen lines
// (mitcad#2612). The polygonal algorithm hides a segment behind the plane
// of any triangle in front of it beyond a tolerance of a hundred millionth
// of the shapes' size, leaving out only the triangles the segment is a side
// of: where the outline runs from one face over to the next across a smooth
// edge (from a tube onto the fillet between two tubes, in a Y tube's
// isometric view), the next face's triangles, all but edge on there, lie
// in front of short pieces of it, and the outer contour was drawn broken,
// pieces of it hidden. Nothing can hide the outer contour: a chain of hidden
// sharp or outline segments between two seen lines (both its ends where a
// seen segment ends) is drawn seen segment by segment where lines along the
// view `shift` beside the segment's ends and middle, all on one side, meet
// no face of the shapes (OuterSpace), as they do only beyond the outer
// contour. A chain behind something in front of it stays hidden: the lines
// on both sides meet that. A hidden line that only comes near the contour
// stays hidden but within `shift` of it (the bottom circle of an upright
// tube in an isometric view, past the point where it touches the tube's
// outline: drawn seen, it stopped a tenth of a millimetre inside the
// outline, where a line from the middle of each segment alone had found
// free space). Returns the segments moved.
void move_to_seen(std::vector<PolygonalLines>& all, const std::vector<std::vector<bool>>& moved);

int see_outer_contour(std::vector<PolygonalLines>& all, OuterSpace& space, double shift) {
  std::set<PointKey> seen_ends;
  for (const PolygonalLines& l : all) {
    if (l.visible) {
      for (const Segment& s : l.lines.segments) {
        seen_ends.insert(key_of(s[0]));
        seen_ends.insert(key_of(s[1]));
      }
    }
  }
  struct Ref {
    std::size_t lines;
    std::size_t index;
  };
  std::vector<Ref> hidden;
  std::map<PointKey, std::vector<std::size_t>> at;
  for (std::size_t i = 0; i < all.size(); ++i) {
    const PolygonalLines& l = all[i];
    if (l.visible || l.kind == DrawnKind::Smooth) {
      continue;
    }
    for (std::size_t k = 0; k < l.lines.segments.size(); ++k) {
      at[key_of(l.lines.segments[k][0])].push_back(hidden.size());
      at[key_of(l.lines.segments[k][1])].push_back(hidden.size());
      hidden.push_back({i, k});
    }
  }
  if (hidden.empty() || seen_ends.empty()) {
    return 0;
  }
  // The chains: the hidden segments joined where they meet.
  std::vector<std::size_t> parent(hidden.size());
  for (std::size_t h = 0; h < hidden.size(); ++h) {
    parent[h] = h;
  }
  const auto root = [&](std::size_t h) {
    while (parent[h] != h) {
      parent[h] = parent[parent[h]];
      h = parent[h];
    }
    return h;
  };
  for (const auto& [key, refs] : at) {
    for (std::size_t r = 1; r < refs.size(); ++r) {
      parent[root(refs[r])] = root(refs[0]);
    }
  }
  // Each chain's ends (points of one segment of it only) and those where
  // a seen segment ends.
  std::map<std::size_t, std::pair<int, int>> ends;
  for (std::size_t h = 0; h < hidden.size(); ++h) {
    const Segment& s = all[hidden[h].lines].lines.segments[hidden[h].index];
    for (const Point2& p : s) {
      if (at[key_of(p)].size() != 1) {
        continue;
      }
      std::pair<int, int>& e = ends[root(h)];
      ++e.first;
      e.second += holds(seen_ends, p) ? 1 : 0;
    }
  }
  std::vector<std::vector<bool>> moved(all.size());
  for (std::size_t i = 0; i < all.size(); ++i) {
    moved[i].assign(all[i].lines.segments.size(), false);
  }
  int count = 0;
  for (std::size_t h = 0; h < hidden.size(); ++h) {
    throw_if_cancelled();
    const auto e = ends.find(root(h));
    if (e == ends.end() || e->second.first != 2 || e->second.second != 2) {
      continue;
    }
    const Segment& s = all[hidden[h].lines].lines.segments[hidden[h].index];
    const double dx = s[1][0] - s[0][0];
    const double dy = s[1][1] - s[0][1];
    const double length = std::hypot(dx, dy);
    if (length <= 0.0) {
      continue;
    }
    const Point2 middle{0.5 * (s[0][0] + s[1][0]), 0.5 * (s[0][1] + s[1][1])};
    const Point2 across{-dy / length * shift, dx / length * shift};
    // Its ends and middle, all beside free space on one side: a hidden line
    // that only comes near the contour (a circle running on behind a
    // tube's outline from where it touches it) is no part of it.
    bool on_contour = false;
    for (const double side : {1.0, -1.0}) {
      std::array<Point2, 3> beside{s[0], middle, s[1]};
      for (Point2& p : beside) {
        p = {p[0] + side * across[0], p[1] + side * across[1]};
      }
      // (One of them surely on a shape is enough, before any line is cast.)
      on_contour = on_contour ||
                   (std::none_of(beside.begin(), beside.end(), [&](const Point2& p) { return space.covered(p); }) &&
                    std::all_of(beside.begin(), beside.end(), [&](const Point2& p) { return space.outside(p); }));
    }
    if (on_contour) {
      moved[hidden[h].lines][hidden[h].index] = true;
      ++count;
    }
  }
  if (count == 0) {
    return 0;
  }
  move_to_seen(all, moved);
  return count;
}

// The hidden segments flagged in `moved` (by lines and segment) moved to the
// seen lines of their kind and shape, so that they are fitted together with
// the seen segments they join (mitcad#2976): apart, each hidden piece of the
// contour became a curve of its own, a few tenths of a millimetre long
// between two seen ones, and a sheet leaves out lines shorter than its pen
// is wide.
void move_to_seen(std::vector<PolygonalLines>& all, const std::vector<std::vector<bool>>& moved) {
  const std::size_t before = all.size();
  for (std::size_t i = 0; i < before; ++i) {
    std::vector<Segment> kept;
    std::vector<Segment> seen;
    std::vector<int> kept_edges;
    std::vector<int> seen_edges;
    for (std::size_t k = 0; k < all[i].lines.segments.size(); ++k) {
      (moved[i][k] ? seen : kept).push_back(all[i].lines.segments[k]);
      (moved[i][k] ? seen_edges : kept_edges).push_back(all[i].lines.edges[k]);
    }
    if (seen.empty()) {
      continue;
    }
    all[i].lines.segments = std::move(kept);
    all[i].lines.edges = std::move(kept_edges);
    std::size_t to = all.size();
    for (std::size_t j = 0; j < before; ++j) {
      if (all[j].visible && all[j].kind == all[i].kind && all[j].source == all[i].source) {
        to = j;
        break;
      }
    }
    if (to == all.size()) {
      PolygonalLines lines;
      lines.visible = true;
      lines.kind = all[i].kind;
      lines.source = all[i].source;
      all.push_back(std::move(lines));
    }
    std::vector<Segment>& into = all[to].lines.segments;
    into.insert(into.end(), seen.begin(), seen.end());
    std::vector<int>& into_edges = all[to].lines.edges;
    into_edges.insert(into_edges.end(), seen_edges.begin(), seen_edges.end());
  }
}

// --- The polygonal algorithm's outlines hidden past where they end in the open (mitcad#5633)

// Segments of the view's plane by the square cells of a grid they pass
// through (each segment listed in the cells of points along it at most half
// a cell apart, so that one passing within a cell of a point is found in the
// cells within two of the point's).
class SegmentGrid {
public:
  explicit SegmentGrid(double cell) : cell_(cell > kOnChord ? cell : kOnChord) {}

  void add(std::size_t index, const Point2& a, const Point2& b) {
    const double length = std::hypot(b[0] - a[0], b[1] - a[1]);
    const long long steps = static_cast<long long>(std::ceil(2.0 * length / cell_));
    PointKey last{0, 0};
    for (long long k = 0; k <= steps; ++k) {
      const double t = steps == 0 ? 0.0 : static_cast<double>(k) / static_cast<double>(steps);
      const PointKey c = cell_of({a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t});
      if (k > 0 && c == last) {
        continue;
      }
      cells_[c].push_back(index);
      last = c;
    }
  }

  // The segments listed in the cells within `reach` cells of the point's (a
  // segment may come more than once).
  template <class Visit> void around(const Point2& p, long long reach, const Visit& visit) const {
    const PointKey c = cell_of(p);
    for (long long dx = -reach; dx <= reach; ++dx) {
      for (long long dy = -reach; dy <= reach; ++dy) {
        const auto it = cells_.find({c.first + dx, c.second + dy});
        if (it == cells_.end()) {
          continue;
        }
        for (const std::size_t index : it->second) {
          visit(index);
        }
      }
    }
  }

private:
  PointKey cell_of(const Point2& p) const {
    return {static_cast<long long>(std::floor(p[0] / cell_)), static_cast<long long>(std::floor(p[1] / cell_))};
  }

  double cell_;
  std::unordered_map<PointKey, std::vector<std::size_t>, PointKeyHash> cells_;
};

// How far off one of the algorithm's outline segments a point of a line it
// gave may lie and still be a point of that segment (its lines are cut out
// of those segments, kOnChord).
constexpr double kOnOutline = kOnChord;

// How far the view's true outline on a face may lie from the point the
// polygonal algorithm put on it: the length of its outline segment there
// (the triangle the point lies in is about that wide) and this many
// triangulation deviations more.
constexpr double kTrueOutlineReach = 10.0;

// Newton steps taken toward the true outline from that point, and how near
// square to the view the face's normal comes there (the cosine of its
// angle with the view: well under a micrometre off the outline).
constexpr int kTrueOutlineSteps = 30;
constexpr double kSquareToView = 1e-9;

// How far beside a point of the view's true outline (in the model's
// millimetres, in the view's plane, on the side its face does not cover) a
// line along the view is cast to tell whether anything lies in front of the
// point: well clear of where the ray intersection takes a line as touching
// the face (a hundredth of a micrometre), well inside any drawn width.
constexpr double kBesideOutline = 1e-3;

// The polygonal algorithm's outlines inside faces (its segments flagged as
// internal lines, their points in the model's coordinates, each of one face)
// for the lines it cut out of them, and the view's true outline on the face
// that each point of those lines stands for. The algorithm puts an outline's
// points on the face where the parameters between two corners of a triangle
// interpolate the sign change of the normal's component along the view, not
// where the normal is square to the view: on the side turned away, the face
// itself may lie in front of the point. The segments are read from the
// algorithm when first asked for; a face's surface when first needed.
class OutlinePoints {
public:
  // `loaded`: the shapes as loaded into `algo`, in that order (its faces are
  // known by their index among the faces of a compound of them,
  // HLRBRep_PolyAlgo::Update); `deflection`: the triangulation's deviation.
  OutlinePoints(HLRBRep_PolyAlgo& algo, const std::vector<TopoDS_Shape>& loaded, const gp_Dir& toward_eye,
                const gp_Dir& x_axis, double cell, double deflection)
      : algo_(algo), loaded_(loaded), eye_(toward_eye), x_(x_axis), y_(toward_eye.Crossed(x_axis)), grid_(cell),
        deflection_(deflection) {}

  // The point of the view's true outline that the point `t` (0 to 1) along a
  // segment of a line the algorithm gave along its outlines stands for: in
  // the view's plane (`at`) and its depth along the view toward the eye.
  // Found on the face of the outline segment the line's segment is a piece
  // of (both its ends on it; the one farthest from the eye where more are),
  // from the face's point nearest the algorithm's, by Newton's steps on the
  // normal's component along the view. False where there is none: no such
  // segment, a face without a surface, no point square to the view within
  // the reach (kTrueOutlineReach), or one outside the face. `outside`: the
  // direction in the view's plane, square to the outline, to the side the
  // face does not cover there (it bends away from the line along the view
  // that touches it at the point toward the other side). `on`: the face.
  bool on_true_outline(const Segment& s, double t, Point2& at, double& depth, Point2& outside,
                       const TopoDS_Face*& on) {
    std::size_t index = 0;
    double t0 = 0.0;
    double t1 = 0.0;
    if (!find(s, index, t0, t1)) {
      return false;
    }
    const Outline& o = outlines_[index];
    const gp_XYZ given = o.p[0] + (o.p[1] - o.p[0]) * (t0 + (t1 - t0) * t);
    Face* f = face(o.face);
    if (f == nullptr) {
      return false;
    }
    try {
      f->project.Perform(gp_Pnt(given));
      if (!f->project.IsDone() || f->project.NbPoints() < 1) {
        return false;
      }
      double u = 0.0;
      double v = 0.0;
      f->project.LowerDistanceParameters(u, v);
      for (int k = 0;; ++k) {
        double g = 0.0;
        double gu = 0.0;
        double gv = 0.0;
        if (!slope(*f, u, v, g, gu, gv)) {
          return false;
        }
        if (std::abs(g) <= kSquareToView) {
          break;
        }
        const double length2 = gu * gu + gv * gv;
        if (k == kTrueOutlineSteps || !(length2 > 0.0)) {
          return false;
        }
        u = std::clamp(u - g * gu / length2, f->u0, f->u1);
        v = std::clamp(v - g * gv / length2, f->v0, f->v1);
      }
      gp_Pnt point;
      gp_Vec du;
      gp_Vec dv;
      gp_Vec duu;
      gp_Vec dvv;
      gp_Vec duv;
      f->surface->D2(u, v, point, du, dv, duu, dvv, duv);
      const gp_XYZ p = point.XYZ();
      if ((p - given).Modulus() > (o.p[1] - o.p[0]).Modulus() + kTrueOutlineReach * deflection_ ||
          f->inside->Perform(gp_Pnt2d(u, v)) == TopAbs_OUT) {
        return false;
      }
      // The view's direction lies in the face's tangent plane there: as
      // a * du + b * dv, and how the face bends along it (its second
      // derivative that way along the normal): the face lies on the side of
      // the normal it bends to.
      const double guu = du.Dot(du);
      const double guv = du.Dot(dv);
      const double gvv = dv.Dot(dv);
      const double det = guu * gvv - guv * guv;
      if (!(det > 0.0)) {
        return false;
      }
      const gp_Vec e(eye_);
      const double eu = e.Dot(du);
      const double ev = e.Dot(dv);
      const double a = (gvv * eu - guv * ev) / det;
      const double b = (guu * ev - guv * eu) / det;
      const gp_Vec normal = du.Crossed(dv);
      const double bend = (duu * (a * a) + duv * (2.0 * a * b) + dvv * (b * b)).Dot(normal);
      const gp_Vec away = normal * (bend > 0.0 ? -1.0 : 1.0);
      const double ox = away.Dot(gp_Vec(x_));
      const double oy = away.Dot(gp_Vec(y_));
      const double length = std::hypot(ox, oy);
      if (!(length > 0.0)) {
        return false;
      }
      at = {p.Dot(x_.XYZ()), p.Dot(y_.XYZ())};
      depth = p.Dot(eye_.XYZ());
      outside = {ox / length, oy / length};
      on = &f->face;
      return true;
    } catch (const Standard_Failure&) {
      return false;
    }
  }

  double deflection() const { return deflection_; }

  // The outline segments read (for the trace).
  std::size_t size() {
    read();
    return outlines_.size();
  }

private:
  struct Outline {
    Point2 a;
    Point2 b;
    gp_XYZ p[2];
    int face = 0;
  };

  struct Face {
    TopoDS_Face face;
    occ::handle<Geom_Surface> surface;
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    GeomAPI_ProjectPointOnSurf project;
    std::unique_ptr<BRepTopAdaptor_FClass2d> inside;
  };

  // The outline segment `s` is a piece of, and where along it its ends lie.
  bool find(const Segment& s, std::size_t& index, double& t0, double& t1) {
    read();
    bool found = false;
    double farthest = 0.0;
    grid_.around(s[0], 1, [&](std::size_t i) {
      const Outline& o = outlines_[i];
      double a = 0.0;
      double b = 0.0;
      if (!on(o, s[0], a) || !on(o, s[1], b)) {
        return;
      }
      const double depth = (o.p[0] + (o.p[1] - o.p[0]) * (0.5 * (a + b))).Dot(eye_.XYZ());
      if (!found || depth < farthest) {
        index = i;
        t0 = a;
        t1 = b;
        farthest = depth;
        found = true;
      }
    });
    return found;
  }

  // The face of index `index` with its surface, or null for one without.
  Face* face(int index) {
    if (!faces_read_) {
      faces_read_ = true;
      BRep_Builder builder;
      TopoDS_Compound all;
      builder.MakeCompound(all);
      for (const TopoDS_Shape& shape : loaded_) {
        builder.Add(all, shape);
      }
      TopExp::MapShapes(all, TopAbs_FACE, face_map_);
    }
    const auto known = faces_.find(index);
    if (known != faces_.end()) {
      return known->second.get();
    }
    std::unique_ptr<Face>& made = faces_[index];
    if (index < 1 || index > face_map_.Extent()) {
      return nullptr;
    }
    try {
      const TopoDS_Face& f = TopoDS::Face(face_map_.FindKey(index));
      TopLoc_Location location;
      if (BRep_Tool::Surface(f, location).IsNull()) {
        return nullptr; // a mesh body's face
      }
      auto out = std::make_unique<Face>();
      out->face = f;
      out->surface = BRep_Tool::Surface(f);
      BRepTools::UVBounds(f, out->u0, out->u1, out->v0, out->v1);
      out->project.Init(out->surface, out->u0, out->u1, out->v0, out->v1);
      out->inside = std::make_unique<BRepTopAdaptor_FClass2d>(f, Precision::PConfusion());
      made = std::move(out);
    } catch (const Standard_Failure&) {
      made.reset();
    }
    return made.get();
  }

  // The component of the face's unit normal along the view at (u, v), and
  // its derivatives in u and v (by differences over a millionth of the
  // face's parameter range).
  bool slope(const Face& f, double u, double v, double& g, double& gu, double& gv) const {
    const auto along = [&](double pu, double pv, double& out) {
      gp_Pnt point;
      gp_Vec du;
      gp_Vec dv;
      f.surface->D1(pu, pv, point, du, dv);
      const gp_Vec n = du.Crossed(dv);
      const double length = n.Magnitude();
      if (length <= 1e-12 * std::max(1.0, du.Magnitude() * dv.Magnitude())) {
        return false;
      }
      out = n.Dot(gp_Vec(eye_)) / length;
      return true;
    };
    const double hu = 1e-6 * std::max(f.u1 - f.u0, 1e-9);
    const double hv = 1e-6 * std::max(f.v1 - f.v0, 1e-9);
    const double ua = std::max(u - hu, f.u0);
    const double ub = std::min(u + hu, f.u1);
    const double va = std::max(v - hv, f.v0);
    const double vb = std::min(v + hv, f.v1);
    double g_ua = 0.0;
    double g_ub = 0.0;
    double g_va = 0.0;
    double g_vb = 0.0;
    if (!along(u, v, g) || !along(ua, v, g_ua) || !along(ub, v, g_ub) || !along(u, va, g_va) ||
        !along(u, vb, g_vb) || !(ub > ua) || !(vb > va)) {
      return false;
    }
    gu = (g_ub - g_ua) / (ub - ua);
    gv = (g_vb - g_va) / (vb - va);
    return true;
  }

  void read() {
    if (read_) {
      return;
    }
    read_ = true;
    const occ::handle<HLRAlgo_PolyAlgo>& data = algo_.Algo();
    if (data.IsNull()) {
      return;
    }
    NCollection_Array1<occ::handle<HLRAlgo_PolyShellData>>& shells = data->ChangePolyShell();
    for (int s = shells.Lower(); s <= shells.Upper(); ++s) {
      if (shells.Value(s).IsNull()) {
        continue;
      }
      for (NCollection_List<HLRAlgo_BiPoint>::Iterator it(shells.ChangeValue(s)->Edges()); it.More(); it.Next()) {
        HLRAlgo_BiPoint& segment = it.ChangeValue();
        if (!segment.IntLine()) {
          continue;
        }
        const gp_XYZ& p1 = segment.Points().Pnt1;
        const gp_XYZ& p2 = segment.Points().Pnt2;
        Outline o;
        o.a = {p1.Dot(x_.XYZ()), p1.Dot(y_.XYZ())};
        o.b = {p2.Dot(x_.XYZ()), p2.Dot(y_.XYZ())};
        o.p[0] = p1;
        o.p[1] = p2;
        o.face = segment.Indices().ShapeIndex; // the face's index (HLRBRep_PolyAlgo::InsertOnOutLine)
        grid_.add(outlines_.size(), o.a, o.b);
        outlines_.push_back(o);
      }
    }
  }

  // Whether `p` lies on the outline segment, and where along it (0 to 1).
  static bool on(const Outline& o, const Point2& p, double& t) {
    const double dx = o.b[0] - o.a[0];
    const double dy = o.b[1] - o.a[1];
    const double length2 = dx * dx + dy * dy;
    if (distance_to_segment(p, o.a, o.b) > kOnOutline) {
      return false;
    }
    t = length2 > 0.0 ? std::clamp(((p[0] - o.a[0]) * dx + (p[1] - o.a[1]) * dy) / length2, 0.0, 1.0) : 0.0;
    return true;
  }

  HLRBRep_PolyAlgo& algo_;
  const std::vector<TopoDS_Shape>& loaded_;
  gp_Dir eye_;
  gp_Dir x_;
  gp_Dir y_;
  SegmentGrid grid_;
  double deflection_;
  std::vector<Outline> outlines_;
  bool read_ = false;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> face_map_;
  bool faces_read_ = false;
  std::map<int, std::unique_ptr<Face>> faces_;
};

// The least cosine of the angle by which a hidden outline may turn, from one
// segment to the next, from the seen one whose end it goes on from, and
// still be followed as that outline going on: 60 degrees, more than the
// triangulation's chords turn (at most 30 degrees, quick_chord_angle), less
// than where the outline doubles back at a cusp.
constexpr double kOutlineGoesOn = 0.5;

// Where along the hidden segment at which such an outline stops something
// first lies in front of it: looked for at this many points along it, then
// between the last clear one and the next by halving this many times (a
// thousandth of the segment).
constexpr int kClearSamples = 8;
constexpr int kClearHalvings = 7;

// The hidden pieces of outlines that go on from where a seen outline ends in
// the open drawn seen as far as nothing lies in front of them (mitcad#5633).
// A face's outline seen ends where it goes behind something, whose line then
// passes through its end, or where the face turns away from the eye beyond
// it (a cusp, on a saddle-shaped face, where the outline doubles back hidden
// behind the face itself). The polygonal algorithm puts an outline's points
// on the face off its true outline (OutlinePoints), and hides them behind
// any triangle in front of them: where the point lies on the side the face
// turns away to, the face's own triangles toward the eye do, and the outline
// is hidden where the true one is seen. The top of a caster's housing in the
// isometric views from below had its outline hidden 5.9 and 12 mm short of
// the grease nipple it goes behind, where the exact algorithm draws it seen,
// and it ended in the open with no line there (there, the faces themselves
// lie in front of the algorithm's outline points too). see_outer_contour
// does not reach it where it runs inside the view's contour or on behind a
// part in front.
//
// From the end of each seen outline segment that ends where no other seen
// line comes within `shift` (its own outline's segments aside) and a hidden
// outline goes on from it, turning by less than kOutlineGoesOn, the hidden
// outline is followed segment by segment, each drawn seen where nothing lies
// in front of the true outline's points its ends and middle stand for (a
// line along the view from a triangulation's deviation in front of each,
// toward the eye, meets no face of the shapes): behind a part in front or
// past a cusp, where the face itself comes in front, something does. It
// stops at the first segment that is not, cut where something first comes in
// front, where the outline turns more, where no true outline point is found,
// and where the hidden outline ends or branches. Returns the segments moved.
// `why` (the trace): a note for each hidden outline's end on a seen line's
// end, with what was done there or why not.
int see_open_outline_ends(std::vector<PolygonalLines>& all, OuterSpace& space, OutlinePoints& points,
                          double shift, std::vector<std::string>* why = nullptr) {
  const auto tell = [&](const Point2& p, const std::string& what) {
    if (why != nullptr) {
      char text[64];
      std::snprintf(text, sizeof text, "open-end=%.4f,%.4f:", p[0], p[1]);
      why->push_back(text + what);
    }
  };
  struct Ref {
    std::size_t lines;
    std::size_t index;
  };
  // The hidden outline segments and where they meet.
  std::vector<Ref> hidden;
  std::map<PointKey, std::vector<std::size_t>> at;
  for (std::size_t i = 0; i < all.size(); ++i) {
    const PolygonalLines& l = all[i];
    if (l.visible || l.kind != DrawnKind::Outline) {
      continue;
    }
    for (std::size_t k = 0; k < l.lines.segments.size(); ++k) {
      at[key_of(l.lines.segments[k][0])].push_back(hidden.size());
      at[key_of(l.lines.segments[k][1])].push_back(hidden.size());
      hidden.push_back({i, k});
    }
  }
  if (why != nullptr) {
    why->push_back("open-ends-hidden=" + std::to_string(hidden.size()));
  }
  if (hidden.empty()) {
    return 0;
  }
  // The seen segments and where they end.
  std::vector<Segment> seen;
  std::vector<bool> seen_outline;
  std::map<PointKey, std::vector<std::size_t>> seen_at;
  for (const PolygonalLines& l : all) {
    if (!l.visible) {
      continue;
    }
    for (const Segment& s : l.lines.segments) {
      seen_at[key_of(s[0])].push_back(seen.size());
      seen_at[key_of(s[1])].push_back(seen.size());
      seen.push_back(s);
      seen_outline.push_back(l.kind == DrawnKind::Outline);
    }
  }
  const auto ending_at = [&](const Point2& p) {
    std::vector<std::size_t> out;
    const PointKey k = key_of(p);
    for (long long dx = -1; dx <= 1; ++dx) {
      for (long long dy = -1; dy <= 1; ++dy) {
        const auto it = seen_at.find({k.first + dx, k.second + dy});
        if (it != seen_at.end()) {
          out.insert(out.end(), it->second.begin(), it->second.end());
        }
      }
    }
    std::sort(out.begin(), out.end());
    out.erase(std::unique(out.begin(), out.end()), out.end());
    return out;
  };
  const auto segment_of = [&](std::size_t h) -> const Segment& {
    return all[hidden[h].lines].lines.segments[hidden[h].index];
  };
  // The trace: each seen outline's end that meets no other seen segment's
  // end, with how far the nearest hidden outline segment and its nearest end
  // are.
  if (why != nullptr) {
    for (std::size_t j = 0; j < seen.size(); ++j) {
      if (!seen_outline[j]) {
        continue;
      }
      for (const Point2& q : seen[j]) {
        if (ending_at(q).size() != 1) {
          continue;
        }
        double to_end = 1e300;
        double to_segment = 1e300;
        for (std::size_t h = 0; h < hidden.size(); ++h) {
          const Segment& s = segment_of(h);
          to_end = std::min({to_end, std::hypot(s[0][0] - q[0], s[0][1] - q[1]),
                             std::hypot(s[1][0] - q[0], s[1][1] - q[1])});
          to_segment = std::min(to_segment, distance_to_segment(q, s[0], s[1]));
        }
        char text[80];
        std::snprintf(text, sizeof text, "seen-outline-end(hidden-end=%.6f,hidden=%.6f)", to_end, to_segment);
        tell(q, text);
      }
    }
  }
  // The direction from `from` to the other end of the segment, false for one
  // too short to have one.
  const auto direction = [](const Segment& s, const PointKey& from, Point2& d) {
    const Point2& a = key_of(s[0]) == from ? s[0] : s[1];
    const Point2& b = key_of(s[0]) == from ? s[1] : s[0];
    const double length = std::hypot(b[0] - a[0], b[1] - a[1]);
    if (length <= kOnOutline) {
      return false;
    }
    d = {(b[0] - a[0]) / length, (b[1] - a[1]) / length};
    return true;
  };
  // Where the walks start: a hidden outline's end (a point of one of its
  // segments only) on the end of one seen outline segment alone, going on
  // from it.
  struct Start {
    std::size_t hidden;
    Point2 at;
    Point2 way;
  };
  std::vector<Start> starts;
  for (std::size_t h = 0; h < hidden.size(); ++h) {
    const Segment& s = segment_of(h);
    for (const Point2& p : s) {
      const std::size_t meeting = at[key_of(p)].size();
      const std::vector<std::size_t> ending = ending_at(p);
      if (meeting != 1) {
        if (!ending.empty()) {
          tell(p, "hidden-meeting=" + std::to_string(meeting));
        }
        continue;
      }
      if (ending.size() != 1 || !seen_outline[ending[0]]) {
        if (!ending.empty()) {
          tell(p, "seen-ending=" + std::to_string(ending.size()) + (seen_outline[ending[0]] ? "" : "-not-outline"));
        }
        continue;
      }
      const Segment& before = seen[ending[0]];
      // The seen segment's way into its end, the hidden one's on from it.
      const bool at_second = std::hypot(before[1][0] - p[0], before[1][1] - p[1]) <=
                             std::hypot(before[0][0] - p[0], before[0][1] - p[1]);
      Point2 into{0.0, 0.0};
      Point2 on{0.0, 0.0};
      if (!direction(before, key_of(at_second ? before[0] : before[1]), into)) {
        tell(p, "seen-too-short");
        continue;
      }
      if (!direction(s, key_of(p), on)) {
        tell(p, "hidden-too-short");
        continue;
      }
      if (into[0] * on[0] + into[1] * on[1] < kOutlineGoesOn) {
        char text[32];
        std::snprintf(text, sizeof text, "turns=%.3f", into[0] * on[0] + into[1] * on[1]);
        tell(p, text);
        continue;
      }
      starts.push_back({h, p, on});
    }
  }
  if (starts.empty()) {
    return 0;
  }
  // The seen lines by where they pass, to tell an end in the open.
  SegmentGrid grid(shift);
  for (std::size_t j = 0; j < seen.size(); ++j) {
    grid.add(j, seen[j][0], seen[j][1]);
  }
  const auto in_open = [&](const Start& start) {
    // The seen outline's own segments within `shift` of its end.
    std::set<std::size_t> own;
    std::vector<Point2> todo{start.at};
    while (!todo.empty()) {
      const Point2 q = todo.back();
      todo.pop_back();
      for (const std::size_t j : ending_at(q)) {
        if (!seen_outline[j] || !own.insert(j).second) {
          continue;
        }
        const Segment& s = seen[j];
        const bool first = std::hypot(s[0][0] - q[0], s[0][1] - q[1]) <= std::hypot(s[1][0] - q[0], s[1][1] - q[1]);
        const Point2& other = first ? s[1] : s[0];
        if (std::hypot(other[0] - start.at[0], other[1] - start.at[1]) <= shift) {
          todo.push_back(other);
        }
      }
    }
    bool open = true;
    grid.around(start.at, 2, [&](std::size_t j) {
      if (open && own.count(j) == 0 && distance_to_segment(start.at, seen[j][0], seen[j][1]) <= shift) {
        open = false;
      }
    });
    if (!open) {
      char text[48];
      std::snprintf(text, sizeof text, "seen-line-near(own=%zu,shift=%.4f)", own.size(), shift);
      tell(start.at, text);
    }
    return open;
  };
  // Whether nothing lies in front of the point of the view's true outline
  // that the point `t` (0 to 1) along a hidden segment stands for: a line
  // along the view just beside it (kBesideOutline), on the side its face
  // does not cover, from its depth on toward the eye meets no face but its
  // own within a triangulation's deviation in front. (A line through the
  // point touches its face there, and the ray intersection may give such a
  // touch a little in front of the point; one farther beside it may meet a
  // face that lies beside the outline without covering it.)
  const auto beside = [](const Point2& fold, const Point2& outside, double by) {
    return Point2{fold[0] + outside[0] * by, fold[1] + outside[1] * by};
  };
  const auto clear_at = [&](const Segment& s, double t) {
    Point2 fold{0.0, 0.0};
    Point2 outside{0.0, 0.0};
    double depth = 0.0;
    const TopoDS_Face* on = nullptr;
    return points.on_true_outline(s, t, fold, depth, outside, on) &&
           space.clear_in_front(beside(fold, outside, kBesideOutline), depth, on, points.deflection());
  };
  // Whether nothing lies in front of a hidden segment: at its ends and middle.
  const auto clear = [&](const Segment& s) { return clear_at(s, 0.0) && clear_at(s, 0.5) && clear_at(s, 1.0); };
  // What a line met (the trace): the type of the face's surface, the index of
  // its shape and of the outline face's, whether the two faces share an
  // edge, how far the outline's point lies from that face's surface, and how
  // far the point met lies from the outline face's surface and from the
  // edges of its own face.
  const auto describe = [&](const OuterSpace::Met& m, const TopoDS_Face* on, const gp_Pnt& fold3) {
    if (m.face.IsNull() || on == nullptr) {
      return std::string("[unknown]");
    }
    int type = -1;
    bool next_to = false;
    double fold_to = -1.0;
    double hit_to_own = -1.0;
    double hit_to_edge = -1.0;
    try {
      type = static_cast<int>(BRepAdaptor_Surface(m.face, false).GetType());
      for (TopExp_Explorer a(m.face, TopAbs_EDGE); a.More() && !next_to; a.Next()) {
        for (TopExp_Explorer b(*on, TopAbs_EDGE); b.More(); b.Next()) {
          if (a.Current().IsSame(b.Current())) {
            next_to = true;
            break;
          }
        }
      }
      const auto to_surface = [](const gp_Pnt& p, const TopoDS_Face& f) {
        GeomAPI_ProjectPointOnSurf onto(p, BRep_Tool::Surface(f));
        return onto.IsDone() && onto.NbPoints() > 0 ? onto.LowerDistance() : -1.0;
      };
      fold_to = to_surface(fold3, m.face);
      hit_to_own = to_surface(m.at, *on);
      double nearest = 1e300;
      for (TopExp_Explorer e(m.face, TopAbs_EDGE); e.More(); e.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        const BRepAdaptor_Curve curve(edge);
        const Extrema_ExtPC extrema(m.at, curve);
        if (extrema.IsDone()) {
          for (int i = 1; i <= extrema.NbExt(); ++i) {
            nearest = std::min(nearest, std::sqrt(extrema.SquareDistance(i)));
          }
        }
        nearest = std::min({nearest, m.at.Distance(curve.Value(curve.FirstParameter())),
                            m.at.Distance(curve.Value(curve.LastParameter()))});
      }
      hit_to_edge = nearest < 1e300 ? nearest : -1.0;
    } catch (const Standard_Failure&) {
      // what was found so far
    }
    char text[160];
    std::snprintf(text, sizeof text, "[type=%d,part=%d/%d,next=%d,fold-to=%.4f,hit-to-own=%.4f,hit-to-edge=%.4f]",
                  type, space.part_of(m.face), space.part_of(*on), next_to ? 1 : 0, fold_to, hit_to_own,
                  hit_to_edge);
    return std::string(text);
  };
  // Why a hidden segment is not clear (the trace): at its start, middle and
  // end, how far the true outline lies from it in the view and whether
  // anything is in front, or that no true outline point was found.
  const auto explain = [&](const Segment& s) {
    std::string out;
    for (const double t : {0.0, 0.5, 1.0}) {
      Point2 fold{0.0, 0.0};
      Point2 outside{0.0, 0.0};
      double depth = 0.0;
      const TopoDS_Face* on = nullptr;
      if (!points.on_true_outline(s, t, fold, depth, outside, on)) {
        out += "[none]";
        continue;
      }
      const Point2 given{s[0][0] + (s[1][0] - s[0][0]) * t, s[0][1] + (s[1][1] - s[0][1]) * t};
      // The true outline's offset from the segment, the side its face does
      // not cover (along the segment's normal: positive to its left), and
      // what a line just beside it meets, and one a triangulation's
      // deviation beside it: how far in front, whether on the outline's own
      // face, and the cosine of the angle with that face's normal there.
      OuterSpace::Met near_met;
      const bool open_near = space.clear_in_front(beside(fold, outside, kBesideOutline), depth, on,
                                                  points.deflection(), &near_met);
      OuterSpace::Met wide_met;
      const bool open_wide = space.clear_in_front(beside(fold, outside, points.deflection()), depth, on,
                                                  points.deflection(), &wide_met);
      const double sx = s[1][0] - s[0][0];
      const double sy = s[1][1] - s[0][1];
      const double span = std::hypot(sx, sy);
      const double left = span > 0.0 ? (outside[1] * sx - outside[0] * sy) / span : 0.0;
      // Also whether the point met was taken as on its face's boundary, how
      // many were passed over as beside their faces, and the largest edge
      // tolerance of the face met (or passed over).
      char text[320];
      std::snprintf(text, sizeof text,
                    "[off=%.4f,side=%.2f,clear=%d,front=%.4f,own=%d,square=%.4f,edge=%d,passed=%d,tol=%.4f,"
                    "wide-clear=%d,wide-front=%.4f,wide-own=%d,wide-square=%.4f,wide-edge=%d,wide-passed=%d,"
                    "wide-tol=%.4f]",
                    std::hypot(fold[0] - given[0], fold[1] - given[1]), left, open_near ? 1 : 0, near_met.distance,
                    near_met.own ? 1 : 0, near_met.square, near_met.on_edge ? 1 : 0, near_met.passed,
                    near_met.tolerance, open_wide ? 1 : 0, wide_met.distance, wide_met.own ? 1 : 0,
                    wide_met.square, wide_met.on_edge ? 1 : 0, wide_met.passed, wide_met.tolerance);
      out += text;
      if (!open_near) {
        out += describe(near_met, on, space.point(fold, depth));
      }
    }
    return out;
  };
  std::vector<std::vector<bool>> moved(all.size());
  for (std::size_t i = 0; i < all.size(); ++i) {
    moved[i].assign(all[i].lines.segments.size(), false);
  }
  int count = 0;
  // The piece of a hidden segment from `from` up to where something first
  // lies in front of it drawn seen: the segment cut there, its piece before
  // the cut added to its lines as one moved (so that the outline ends where
  // it goes behind what is in front of it, not a chord short of it).
  const auto see_clear_piece = [&](std::size_t h, const PointKey& from) {
    const Segment s = segment_of(h);
    const bool forward = key_of(s[0]) == from;
    const auto along = [&](double u) { return forward ? u : 1.0 - u; };
    if (!clear_at(s, along(0.0))) {
      return;
    }
    int k = 1;
    while (k <= kClearSamples && clear_at(s, along(static_cast<double>(k) / kClearSamples))) {
      ++k;
    }
    if (k > kClearSamples) {
      return; // clear at every point looked at (not where clear() failed): left hidden
    }
    double lo = static_cast<double>(k - 1) / kClearSamples;
    double hi = static_cast<double>(k) / kClearSamples;
    for (int i = 0; i < kClearHalvings; ++i) {
      const double mid = 0.5 * (lo + hi);
      (clear_at(s, along(mid)) ? lo : hi) = mid;
    }
    if (lo <= 0.0) {
      return;
    }
    const double t = along(lo);
    const Point2 cut{s[0][0] + (s[1][0] - s[0][0]) * t, s[0][1] + (s[1][1] - s[0][1]) * t};
    const Ref ref = hidden[h];
    CompoundLines& lines = all[ref.lines].lines;
    const int edge = ref.index < lines.edges.size() ? lines.edges[ref.index] : -1;
    lines.segments[ref.index] = forward ? Segment{cut, s[1]} : Segment{s[0], cut};
    lines.segments.push_back(forward ? Segment{s[0], cut} : Segment{cut, s[1]});
    lines.edges.resize(lines.segments.size() - 1, -1);
    lines.edges.push_back(edge);
    moved[ref.lines].push_back(true);
    ++count;
  };
  for (const Start& start : starts) {
    throw_if_cancelled();
    if (!in_open(start)) {
      continue;
    }
    std::size_t h = start.hidden;
    PointKey from = key_of(start.at);
    Point2 way = start.way;
    int walked = 0;
    std::string stop;
    for (;;) {
      const Segment s = segment_of(h);
      Point2 on{0.0, 0.0};
      if (moved[hidden[h].lines][hidden[h].index]) {
        stop = "met-moved";
        break;
      }
      if (direction(s, from, on)) {
        if (way[0] * on[0] + way[1] * on[1] < kOutlineGoesOn) {
          stop = "turned";
          break;
        }
        way = on;
      }
      if (!clear(s)) {
        if (why != nullptr) {
          // (Trace notes hold no ';': a CMake test splits its lines at them.)
          stop = "not-clear(" + explain(s) + ")";
          // At the open end itself: a face other than the outline's own lies
          // in front of the true outline there, by the exact geometry, so the
          // outline really goes behind something at that end (the test holds
          // the end to it rather than to the exact path's, mitcad#5633).
          Point2 fold{0.0, 0.0};
          Point2 outside{0.0, 0.0};
          double depth = 0.0;
          const TopoDS_Face* face = nullptr;
          OuterSpace::Met met;
          if (walked == 0 && points.on_true_outline(s, key_of(s[0]) == from ? 0.0 : 1.0, fold, depth, outside, face) &&
              !space.clear_in_front(beside(fold, outside, kBesideOutline), depth, face, points.deflection(), &met) &&
              met.distance >= 0.0 && !met.own && !met.face.IsNull()) {
            char text[64];
            std::snprintf(text, sizeof text, "covered(front=%.4f,other-shape=%d)", met.distance,
                          space.part_of(met.face) != space.part_of(*face) ? 1 : 0);
            tell(start.at, text);
          }
        }
        const int before = count;
        see_clear_piece(h, from);
        stop += count > before ? ",cut" : ",not-cut";
        break;
      }
      moved[hidden[h].lines][hidden[h].index] = true;
      ++count;
      ++walked;
      const PointKey next = key_of(s[0]) == from ? key_of(s[1]) : key_of(s[0]);
      const auto refs = at.find(next);
      if (next == from || refs == at.end() || refs->second.size() != 2) {
        stop = "hidden-ends(" + std::to_string(refs == at.end() ? 0 : refs->second.size()) + ")";
        break;
      }
      h = refs->second[0] == h ? refs->second[1] : refs->second[0];
      from = next;
    }
    tell(start.at, "walked=" + std::to_string(walked) + "," + stop);
  }
  // The trace: each segment drawn seen, by its ends (mitcad#5771: set
  // beside the exact algorithm's lines of the view).
  if (why != nullptr) {
    for (std::size_t i = 0; i < all.size(); ++i) {
      for (std::size_t k = 0; k < moved[i].size() && k < all[i].lines.segments.size(); ++k) {
        if (moved[i][k]) {
          const Segment& s = all[i].lines.segments[k];
          char text[96];
          std::snprintf(text, sizeof text, "open-moved=%.4f,%.4f,%.4f,%.4f", s[0][0], s[0][1], s[1][0], s[1][1]);
          why->push_back(text);
        }
      }
    }
  }
  if (count > 0) {
    move_to_seen(all, moved);
  }
  return count;
}

// The polygonal algorithm's lines as drawn curves: the segments of each
// round edge (`curves`) run by run as the edge's own curve (mitcad#4961),
// the other segments and runs it does not draw fitted, any other edge as it
// is.
void add_polygonal_lines(const CompoundLines& lines, bool visible, DrawnKind kind, double deflection,
                         double tolerance, EdgeCurves* curves, DrawnView& view) {
  for (const TopoDS_Edge& edge : lines.others) {
    add_projected(edge, visible, kind, deflection, view);
  }
  std::vector<Segment> rest;
  std::map<int, std::vector<Segment>> of_edge;
  for (std::size_t k = 0; k < lines.segments.size(); ++k) {
    const int edge = curves != nullptr && k < lines.edges.size() ? lines.edges[k] : -1;
    (edge > 0 ? of_edge[edge] : rest).push_back(lines.segments[k]);
  }
  std::vector<Chain> left;
  for (auto& [edge, segments] : of_edge) {
    for (Chain& chain : chains_of(segments, kOnChord)) {
      if (curves->draw(edge, chain.points, chain.closed, visible, kind, tolerance, view.curves)) {
        continue;
      }
      // A run over two copies of the edge, out over one and back over the
      // other, piece by piece (mitcad#6790); fitted whole when none is drawn.
      std::vector<Chain> pieces = split_where_it_turns_back(chain);
      std::vector<Chain> not_drawn;
      if (pieces.size() > 1) {
        for (Chain& piece : pieces) {
          if (!curves->draw(edge, piece.points, false, visible, kind, tolerance, view.curves)) {
            not_drawn.push_back(std::move(piece));
          }
        }
      }
      if (pieces.size() < 2 || not_drawn.size() == pieces.size()) {
        left.push_back(std::move(chain));
      } else {
        std::move(not_drawn.begin(), not_drawn.end(), std::back_inserter(left));
      }
    }
  }
  // The rest from where the runs drawn end: a round face's outline ends
  // where the edge it meets goes out of sight, which its runs drawn end at
  // on the edge, not on the chord.
  const bool move = curves != nullptr && curves->any_moved();
  for (Chain& chain : left) {
    if (move) {
      for (Point2& p : chain.points) {
        p = curves->moved(p);
      }
    }
    add_fitted(std::move(chain), visible, kind, tolerance, view.curves);
  }
  if (move) {
    for (Segment& s : rest) {
      s[0] = curves->moved(s[0]);
      s[1] = curves->moved(s[1]);
    }
  }
  for (DrawnCurve& c : fitted(rest, visible, kind, tolerance)) {
    view.curves.push_back(std::move(c));
  }
}

// `outer` (the polygonal algorithm's lines, with `tolerance`): the hidden
// pieces of the outer contour drawn seen (see_outer_contour, `shift` beside
// them); the hidden sharp and outline lines are then asked for also
// without the view's hidden edges. `curves`: the round edges' runs drawn as
// their own curves (EdgeCurves, mitcad#4961). `points` (with `outer`): the
// hidden pieces of outlines going on from where a seen one ends in the open
// drawn seen as far as nothing lies in front of them (see_open_outline_ends).
template <class Output>
void collect(Output& out, const std::vector<TopoDS_Shape>& loaded, const std::vector<std::size_t>& sources,
             const DrawingViewSpec& spec, DrawnView& view, ViewTrace& trace, double tolerance = 0.0,
             OuterSpace* outer = nullptr, double shift = 0.0, EdgeCurves* curves = nullptr,
             OutlinePoints* points = nullptr) {
  struct Lines {
    TopoDS_Shape compound;
    bool visible;
    DrawnKind kind;
    int source;
    bool shown;
  };
  std::vector<Lines> lines;
  const bool apart = loaded.size() > 1;
  const std::size_t count = apart ? loaded.size() : 1;
  const bool repair = outer != nullptr && tolerance > 0.0;
  for (std::size_t i = 0; i < count; ++i) {
    const int source = i < sources.size() ? static_cast<int>(sources[i]) : -1;
    if (apart) {
      const TopoDS_Shape& shape = loaded[i];
      lines.push_back({out.VCompound(shape), true, DrawnKind::Sharp, source, true});
      lines.push_back({out.OutLineVCompound(shape), true, DrawnKind::Outline, source, true});
      if (spec.smooth) {
        lines.push_back({out.Rg1LineVCompound(shape), true, DrawnKind::Smooth, source, true});
      }
      if (spec.hidden || repair) {
        lines.push_back({out.HCompound(shape), false, DrawnKind::Sharp, source, spec.hidden});
        lines.push_back({out.OutLineHCompound(shape), false, DrawnKind::Outline, source, spec.hidden});
      }
      if (spec.hidden && spec.smooth) {
        lines.push_back({out.Rg1LineHCompound(shape), false, DrawnKind::Smooth, source, true});
      }
      continue;
    }
    lines.push_back({out.VCompound(), true, DrawnKind::Sharp, source, true});
    lines.push_back({out.OutLineVCompound(), true, DrawnKind::Outline, source, true});
    if (spec.smooth) {
      lines.push_back({out.Rg1LineVCompound(), true, DrawnKind::Smooth, source, true});
    }
    if (spec.hidden || repair) {
      lines.push_back({out.HCompound(), false, DrawnKind::Sharp, source, spec.hidden});
      lines.push_back({out.OutLineHCompound(), false, DrawnKind::Outline, source, spec.hidden});
    }
    if (spec.hidden && spec.smooth) {
      lines.push_back({out.Rg1LineHCompound(), false, DrawnKind::Smooth, source, true});
    }
  }
  trace.mark("extract");
  if (tolerance > 0.0) {
    std::vector<PolygonalLines> all;
    for (const Lines& l : lines) {
      all.push_back({lines_of(l.compound, curves), l.visible, l.kind, l.source, l.shown});
    }
    if (repair) {
      const int moved = see_outer_contour(all, *outer, shift);
      trace.mark("contour");
      if (trace.on()) {
        trace.note("contour-segments-seen=" + std::to_string(moved));
      }
      if (points != nullptr) {
        std::vector<std::string> why;
        const int going_on = see_open_outline_ends(all, *outer, *points, shift,
                                                   trace.on() && trace_mode().open_ends ? &why : nullptr);
        trace.mark("open-ends");
        if (trace.on()) {
          trace.note("open-outline-segments-seen=" + std::to_string(going_on) +
                     " open-ends-outlines=" + std::to_string(points->size()));
          for (const std::string& w : why) {
            trace.note(w);
          }
        }
      }
    }
    for (const PolygonalLines& l : all) {
      if (!l.shown) {
        continue;
      }
      const std::size_t before = view.curves.size();
      throw_if_cancelled();
      add_polygonal_lines(l.lines, l.visible, l.kind, spec.deflection, tolerance, curves, view);
      for (std::size_t c = before; c < view.curves.size(); ++c) {
        view.curves[c].source = l.source;
      }
    }
  } else {
    for (const Lines& l : lines) {
      if (!l.shown) {
        continue;
      }
      const std::size_t before = view.curves.size();
      add_compound(l.compound, l.visible, l.kind, spec.deflection, view);
      for (std::size_t c = before; c < view.curves.size(); ++c) {
        view.curves[c].source = l.source;
      }
    }
  }
  trace.mark("convert");
  trace.note("lines=" + std::to_string(view.curves.size()));
}

// The largest angle between the faces at an edge, in radians, at which
// the hidden-line removal takes the edge for one where they meet smoothly
// (mitcad#1438): about 0.06 degrees, a kink no drawing can show.
constexpr double kTangentAngle = 1e-3;

// The continuity of the edges between two faces encoded on `copy`, a copy
// of a shape to project, never on the shape itself (mitcad#1438). The
// hidden-line removal sorts an edge by the continuity stored on it: one
// between faces meeting tangentially (a fillet's boundary) or on one
// surface (a face split in two, a seam) is drawn only with the view's
// tangent edges, or not at all, but edges made by fillets, booleans or
// imports mostly carry none and were drawn as sharp edges. Edges already
// encoded keep theirs, except that a smooth one is told apart from one
// within a surface (raise_smooth_edges); those OCCT's encoding leaves
// without any are taken by their faces' normals (encode_tangent_edges).
// Mesh bodies (faces without surfaces) stay as they are.
void encode_tangent_edges(TopoDS_Shape& copy);
void raise_smooth_edges(TopoDS_Shape& copy);
bool is_seam(const TopoDS_Edge& edge, const TopoDS_Face& face);

void encode_regularity(TopoDS_Shape& copy) {
  if (detail::has_mesh_faces(copy)) {
    return;
  }
  BRepLib::EncodeRegularity(copy, kTangentAngle);
  encode_tangent_edges(copy);
  raise_smooth_edges(copy);
}

// The outward normal of the face at the point `uv` of its surface (as the
// face faces); false where the surface has none (a degenerate point).
bool face_normal(const BRepAdaptor_Surface& surface, const TopoDS_Face& face, const gp_Pnt2d& uv, gp_Dir& normal) {
  gp_Pnt point;
  gp_Vec du;
  gp_Vec dv;
  surface.D1(uv.X(), uv.Y(), point, du, dv);
  const gp_Vec cross = du.Crossed(dv);
  if (cross.Magnitude() <= 1e-9 * std::max(1.0, du.Magnitude() * dv.Magnitude())) {
    return false;
  }
  normal = gp_Dir(cross);
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  return true;
}

// Whether two faces meet tangentially all along the edge between them,
// as the drawings take it (reference/drawing-views.md, mitcad#1438): their normals within
// kTangentAngle of each other at points along it, each face's normal at the
// edge's own place on it (`side1` and `side2`: the edge as it lies in each
// face, the two sides of a seam). Points where a face has no normal (where a
// fillet runs out to a point) are passed over; at least half must have one.
bool tangent_all_along(const TopoDS_Edge& side1, const TopoDS_Face& face1, const TopoDS_Edge& side2,
                       const TopoDS_Face& face2) {
  const BRepAdaptor_Curve2d on1(side1, face1);
  const BRepAdaptor_Curve2d on2(side2, face2);
  const BRepAdaptor_Surface surface1(face1, false);
  const BRepAdaptor_Surface surface2(face2, false);
  const double first = on1.FirstParameter();
  const double last = on1.LastParameter();
  if (!(last > first)) {
    return false;
  }
  constexpr int kPoints = 32;
  int compared = 0;
  for (int k = 1; k < kPoints; ++k) {
    const double t = first + (last - first) * k / kPoints;
    gp_Dir n1;
    gp_Dir n2;
    if (!face_normal(surface1, face1, on1.Value(t), n1) || !face_normal(surface2, face2, on2.Value(t), n2)) {
      continue;
    }
    if (n1.Angle(n2) > kTangentAngle) {
      return false;
    }
    ++compared;
  }
  return 2 * compared >= kPoints - 1;
}

// The edges OCCT's encoding leaves without a continuity (C0) whose faces
// meet tangentially all along them (tangent_all_along), encoded G1 on the
// copy (mitcad#2447); a seam whose face meets itself so, CN (drawn never).
// OCCT's test (BRepLib::ContinuityOfFaces) compares a derivative of each
// face across the edge, taken square to the edge in each face's own
// parameters rather than in space: on a fillet whose boundary runs
// slantwise through its surface's parameters (a free-form fillet where two
// tori meet) those point different ways within the one tangent plane, and
// faces whose normals agree within 0.02 degrees were taken as meeting at an
// angle, their edge drawn as a sharp one where the fillet had not stored G1
// on it (half of a fillet's boundary in a reported drawing).
void encode_tangent_edges(TopoDS_Shape& copy) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapesAndUniqueAncestors(copy, TopAbs_EDGE, TopAbs_FACE, faces);
  BRep_Builder builder;
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces.FindKey(i));
    const NCollection_List<TopoDS_Shape>& around = faces.FindFromIndex(i);
    if (BRep_Tool::Degenerated(edge) || around.IsEmpty() || around.Extent() > 2) {
      continue;
    }
    const TopoDS_Face& first = TopoDS::Face(around.First());
    const TopoDS_Face& second = TopoDS::Face(around.Last());
    const bool seam = around.Extent() == 1;
    if (seam && !is_seam(edge, first)) {
      continue;
    }
    // A face without a surface (mitcad#3047): nothing to sample, and its
    // empty adaptor would be read unchecked. The edge keeps what it carries.
    if (!has_surface(first) || !has_surface(second)) {
      continue;
    }
    try {
      if (BRep_Tool::Continuity(edge, first, second) > GeomAbs_C0) {
        continue;
      }
      TopoDS_Edge side1 = edge;
      TopoDS_Edge side2 = edge;
      if (seam) {
        side1.Orientation(TopAbs_FORWARD);
        side2.Orientation(TopAbs_REVERSED);
      }
      if (tangent_all_along(side1, first, side2, second)) {
        builder.Continuity(edge, first, second, seam ? GeomAbs_CN : GeomAbs_G1);
      }
    } catch (const Standard_Failure&) {
      // The edge keeps what it carries.
    }
  }
}

// Whether the edge lies twice in the face, once each way: the face's seam.
bool is_seam(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  bool forward = false;
  bool reversed = false;
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    if (it.Current().IsSame(edge)) {
      const TopAbs_Orientation o = it.Current().Orientation();
      forward = forward || o == TopAbs_FORWARD;
      reversed = reversed || o == TopAbs_REVERSED;
    }
  }
  return forward && reversed;
}

// The smooth edges (G1 or C1 stored on them) that lie within a surface,
// encoded as such on the copy (mitcad#2447). The builders that encode the
// edges they make store G1 on smooth ones without telling a seam or an
// edge within one surface apart: a sweep stores G1 on the seam of its
// closed section's faces (a tube's cylinders and tori; OCCT's
// BRepFill_Sweep), so that seam was drawn as a tangent edge, and the
// encoding above keeps what an edge carries. A seam where the face meets
// itself tangentially is drawn never (CN); an edge between two faces is
// encoded as its faces' continuity found as for an edge without any
// (G2 and up within one surface or where the curvature runs on, never
// drawn), and keeps its G1 otherwise, also where that finds less.
void raise_smooth_edges(TopoDS_Shape& copy) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapesAndUniqueAncestors(copy, TopAbs_EDGE, TopAbs_FACE, faces);
  BRep_Builder builder;
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces.FindKey(i));
    const NCollection_List<TopoDS_Shape>& around = faces.FindFromIndex(i);
    if (BRep_Tool::Degenerated(edge) || around.IsEmpty() || around.Extent() > 2) {
      continue;
    }
    const TopoDS_Face& first = TopoDS::Face(around.First());
    const TopoDS_Face& second = TopoDS::Face(around.Last());
    const bool seam = around.Extent() == 1;
    if (seam && !is_seam(edge, first)) {
      continue;
    }
    // OCCT's BRepLib::ContinuityOfFaces reads both surfaces unchecked
    // (mitcad#3047): an edge of a face without one keeps what it carries.
    if (!has_surface(first) || !has_surface(second)) {
      continue;
    }
    try {
      const GeomAbs_Shape stored = BRep_Tool::Continuity(edge, first, second);
      if (stored < GeomAbs_G1 || stored >= GeomAbs_G2) {
        continue;
      }
      GeomAbs_Shape found = GeomAbs_CN;
      if (!seam) {
        found = BRepLib::ContinuityOfFaces(edge, first, second, kTangentAngle);
      }
      if (found >= GeomAbs_G2) {
        builder.Continuity(edge, first, second, found);
      }
    } catch (const Standard_Failure&) {
      // The edge keeps what it carries.
    }
  }
}

// The edges of a sheet metal body where a cut's wall crosses a bend's
// tangent line (mitcad#5431, GitHub #1724), drawn as tangent edges. A
// sheet is built from charts (sheet_chart.cpp): a bend's chart is laid on
// its cylinder by the neutral radius and its wall ruled between the inside
// and the outside surface, a panel's chart is flat. Where a cut's curve
// crosses the tangent line at a slant, the bend's wall turns from the
// panel's by the inside radius over the neutral one on the inside surface
// and by the outside one over it on the outside (about 10 degrees for a
// bend of radius t, K 0.44, crossed at 45 degrees), so the two walls meet
// at a kink across the thickness, drawn as a sharp edge with the view's
// tangent edges off, where the curve itself runs on smoothly. The sheet
// construction names each wall after its chart curve, the same curve on
// both sides of the tangent line (`<feature>:sheet_bend_side<slot>(<curve>)`
// in the bend, `<feature>:sheet_side<slot>(<curve>)` in the panel): an edge
// between a bend's wall and a panel's wall of one curve is such a
// crossing. A corner of a cut that lies on the tangent line is an edge
// between two curves' walls and stays sharp, as does every edge of a body
// without such walls. The continuity is encoded on the projection's copy
// only, never on the body (Fillet's and Chamfer's tangent chains read it).

// A sheet chart's wall: a bend's or a panel's, and the chart curve it is
// made along.
struct SheetWall {
  bool bend = false;
  std::string curve;
};

// The wall a face name names, unwrapping the names of copies (a pattern's
// or a mirror's instance `F9:inst1(F4:sheet_side0(...))`, a derived
// component's `F7:part(...)`); empty for any other face.
std::optional<SheetWall> sheet_wall(const std::string& name) {
  const std::size_t colon = name.find(':');
  if (colon == std::string::npos) {
    return std::nullopt;
  }
  const std::size_t open = name.find('(', colon);
  if (open == std::string::npos) {
    return std::nullopt;
  }
  std::size_t close = std::string::npos;
  int depth = 0;
  for (std::size_t k = open; k < name.size(); ++k) {
    if (name[k] == '(') {
      ++depth;
    } else if (name[k] == ')' && --depth == 0) {
      close = k;
      break;
    }
  }
  if (close == std::string::npos || (close + 1 < name.size() && name[close + 1] != '#')) {
    return std::nullopt;
  }
  const std::string role = name.substr(colon + 1, open - colon - 1);
  const std::string argument = name.substr(open + 1, close - open - 1);
  const auto slot_after = [&role](const std::string& prefix) {
    return role.size() > prefix.size() && role.compare(0, prefix.size(), prefix) == 0 &&
           std::all_of(role.begin() + static_cast<std::ptrdiff_t>(prefix.size()), role.end(),
                       [](char c) { return c >= '0' && c <= '9'; });
  };
  if (!argument.empty() && slot_after("sheet_bend_side")) {
    return SheetWall{true, argument};
  }
  if (!argument.empty() && slot_after("sheet_side")) {
    return SheetWall{false, argument};
  }
  return sheet_wall(argument);
}

// An edge where a sheet's wall crosses a bend's tangent line, with the
// surfaces of the two walls (without their placement).
struct SheetSeam {
  TopoDS_Edge edge;
  std::array<occ::handle<Geom_Surface>, 2> surfaces;
};

// The edges of the body between a bend's wall and a panel's wall made
// along one chart curve; none for a body without both.
std::vector<SheetSeam> sheet_seams(const Shape& shape) {
  std::vector<SheetSeam> seams;
  const int count = shape.face_count();
  std::vector<std::vector<SheetWall>> walls(static_cast<std::size_t>(count));
  bool bends = false;
  bool panels = false;
  for (int f = 0; f < count; ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (std::optional<SheetWall> wall = sheet_wall(name)) {
        if (wall->bend) {
          bends = true;
        } else {
          panels = true;
        }
        walls[static_cast<std::size_t>(f)].push_back(std::move(*wall));
      }
    }
  }
  if (!bends || !panels) {
    return seams;
  }
  const auto one_curve = [&walls](int a, int b) {
    for (const SheetWall& first : walls[static_cast<std::size_t>(a)]) {
      for (const SheetWall& second : walls[static_cast<std::size_t>(b)]) {
        if (first.bend != second.bend && first.curve == second.curve) {
          return true;
        }
      }
    }
    return false;
  };
  for (int e = 0; e < shape.edge_count(); ++e) {
    const std::array<int, 2> faces = shape.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1] || !one_curve(faces[0], faces[1])) {
      continue;
    }
    SheetSeam seam;
    seam.edge = shape.edge(e);
    for (int side = 0; side < 2; ++side) {
      TopLoc_Location placed;
      seam.surfaces[static_cast<std::size_t>(side)] = BRep_Tool::Surface(shape.face(faces[side]), placed);
    }
    if (!seam.surfaces[0].IsNull() && !seam.surfaces[1].IsNull() && seam.surfaces[0] != seam.surfaces[1]) {
      seams.push_back(std::move(seam));
    }
  }
  return seams;
}

// The distance from the point to the edge's curve.
double distance_to(const BRepAdaptor_Curve& curve, const gp_Pnt& point) {
  double best = std::min(point.Distance(curve.Value(curve.FirstParameter())),
                         point.Distance(curve.Value(curve.LastParameter())));
  Extrema_ExtPC extrema(point, curve);
  if (extrema.IsDone()) {
    for (int k = 1; k <= extrema.NbExt(); ++k) {
      best = std::min(best, std::sqrt(extrema.SquareDistance(k)));
    }
  }
  return best;
}

// Whether the edge lies along the seam: the seam itself, or the piece of
// it a section's or a local section's cut left.
bool along_seam(const TopoDS_Edge& edge, const TopoDS_Edge& seam) {
  const double tolerance =
      std::max(1.0e-5, 2.0 * std::max(BRep_Tool::Tolerance(edge), BRep_Tool::Tolerance(seam)));
  const BRepAdaptor_Curve on(edge);
  const BRepAdaptor_Curve along(seam);
  const double first = on.FirstParameter();
  const double last = on.LastParameter();
  for (const double at : {0.0, 0.5, 1.0}) {
    if (distance_to(along, on.Value(first + (last - first) * at)) > tolerance) {
      return false;
    }
  }
  return true;
}

// The part as it is projected, with the edges along the seams (of the
// body the part is of, or what a section left of it) encoded G1 on a copy
// of its topology (its geometry shared): the encoding of the projection
// (encode_regularity) keeps them, and they are drawn as tangent edges. The
// part itself when it has none.
TopoDS_Shape with_smooth_sheet_seams(const TopoDS_Shape& part, const std::vector<SheetSeam>& seams) {
  if (seams.empty() || part.IsNull() || detail::has_mesh_faces(part)) {
    return part;
  }
  TopoDS_Shape copy = BRepBuilderAPI_Copy(part, false, false).Shape();
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapesAndUniqueAncestors(copy, TopAbs_EDGE, TopAbs_FACE, faces);
  BRep_Builder builder;
  bool encoded = false;
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces.FindKey(i));
    const NCollection_List<TopoDS_Shape>& around = faces.FindFromIndex(i);
    if (BRep_Tool::Degenerated(edge) || around.Extent() != 2) {
      continue;
    }
    const TopoDS_Face& first = TopoDS::Face(around.First());
    const TopoDS_Face& second = TopoDS::Face(around.Last());
    try {
      if (BRep_Tool::Continuity(edge, first, second) > GeomAbs_C0) {
        continue;
      }
      TopLoc_Location placed;
      const occ::handle<Geom_Surface> one = BRep_Tool::Surface(first, placed);
      const occ::handle<Geom_Surface> other = BRep_Tool::Surface(second, placed);
      for (const SheetSeam& seam : seams) {
        const bool same = (one == seam.surfaces[0] && other == seam.surfaces[1]) ||
                          (one == seam.surfaces[1] && other == seam.surfaces[0]);
        if (same && along_seam(edge, seam.edge)) {
          builder.Continuity(edge, first, second, GeomAbs_G1);
          encoded = true;
          break;
        }
      }
    } catch (const Standard_Failure&) {
      // The edge keeps what it carries.
    }
  }
  return encoded ? copy : part;
}

const char* surface_kind(const TopoDS_Face& face) {
  switch (BRepAdaptor_Surface(face, false).GetType()) {
  case GeomAbs_Plane:
    return "plane";
  case GeomAbs_Cylinder:
    return "cylinder";
  case GeomAbs_Cone:
    return "cone";
  case GeomAbs_Sphere:
    return "sphere";
  case GeomAbs_Torus:
    return "torus";
  case GeomAbs_BSplineSurface:
    return "bspline";
  default:
    return "other";
  }
}

// MITCAD_DRAWING_TRACE=edges (mitcad#2447): the exact algorithm's flags on
// each face's smooth edges and those along its outline after hiding, one
// "drawing-trace: hlr" line each: the
// face (its surface, seen from behind, seen edge on), the edge (its start,
// middle and end), smooth (G1 and up stored on it: rg1; G2 and up: rgn),
// and whether the face's outline runs along it (outline: the algorithm
// draws such an edge as a sharp one even when it is smooth), an outline
// inside the face (internal) or an iso line.
void trace_hlr_edges(const HLRBRep_Algo& algo) {
  const occ::handle<HLRBRep_Data> data = algo.DataStructure();
  if (data.IsNull()) {
    return;
  }
  for (int f = 1; f <= data->NbFaces(); ++f) {
    HLRBRep_FaceData& fd = data->FDataArray().ChangeValue(f);
    const TopoDS_Face& face = TopoDS::Face(data->FaceMap()(f));
    HLRBRep_FaceIterator it;
    for (it.InitEdge(fd); it.MoreEdge(); it.NextEdge()) {
      const int ie = it.Edge();
      const HLRBRep_EdgeData& ed = data->EDataArray().Value(ie);
      const TopoDS_Edge& edge = TopoDS::Edge(data->EdgeMap()(ie));
      // The smooth ones and those along an outline only.
      if (BRep_Tool::Degenerated(edge) || (!ed.Rg1Line() && !it.OutLine())) {
        continue;
      }
      try {
        const BRepAdaptor_Curve curve(edge);
        const double t0 = curve.FirstParameter();
        const double t1 = curve.LastParameter();
        const gp_Pnt a = curve.Value(t0);
        const gp_Pnt m = curve.Value((t0 + t1) / 2.0);
        const gp_Pnt b = curve.Value(t1);
        std::fprintf(stderr,
                     "drawing-trace: hlr face %d %s back=%d side=%d edge %d (%.3f, %.3f, %.3f) (%.3f, %.3f, %.3f) "
                     "(%.3f, %.3f, %.3f) rg1=%d rgn=%d outline=%d internal=%d iso=%d\n",
                     f, surface_kind(face), fd.Back() ? 1 : 0, fd.Side() ? 1 : 0, ie, a.X(), a.Y(), a.Z(), m.X(),
                     m.Y(), m.Z(), b.X(), b.Y(), b.Z(), ed.Rg1Line() ? 1 : 0, ed.RgNLine() ? 1 : 0,
                     it.OutLine() ? 1 : 0, it.Internal() ? 1 : 0, it.IsoLine() ? 1 : 0);
      } catch (const Standard_Failure&) {
        std::fprintf(stderr, "drawing-trace: hlr face %d edge %d: no curve\n", f, ie);
      }
    }
  }
  std::fflush(stderr);
}

// How far from square to the view a face's normal may be along an edge its
// outline runs along: |normal . view direction|, about half a degree.
constexpr double kOutlineSlack = 1e-2;

// Whether the face's normal is square to the view (within `slack`) at
// points all along the edge, as it is where the face's outline runs along
// it; points where the face has no normal are passed over.
bool square_to_view_along(const TopoDS_Edge& edge, const TopoDS_Face& face, const gp_Vec& eye, double slack) {
  const BRepAdaptor_Curve2d on(edge, face);
  const BRepAdaptor_Surface surface(face, false);
  const double first = on.FirstParameter();
  const double last = on.LastParameter();
  constexpr int kPoints = 10;
  for (int k = 1; k < kPoints; ++k) {
    gp_Dir normal;
    if (face_normal(surface, face, on.Value(first + (last - first) * k / kPoints), normal) &&
        std::abs(gp_Vec(normal).Dot(eye)) > slack) {
      return false;
    }
  }
  return true;
}

// How far from square to the view a face's normal may be all along a smooth
// edge for the edge to be taken as the face's outline where OCCT's contour
// search left it out (mitcad#2539): |normal . view direction|, about 0.006
// degrees. Farther off, the outline runs inside one of the faces, clear of
// the edge, where the contour search finds it.
constexpr double kOnOutlineSlack = 1e-4;

// How near an outline line inside a face must run to the edge, across the
// view (in the view's plane), for the edge to count as drawn by it.
constexpr double kOutlineDrawn = 1e-3;

// Whether outline lines inside the faces (`outlines`, the contour search's
// lines) run along the edge in the view: points along it lie within
// kOutlineDrawn of one of them, measured in the view's plane.
bool drawn_by_outlines(const TopoDS_Edge& edge, const std::vector<TopoDS_Edge>& outlines, const gp_Vec& eye) {
  if (outlines.empty()) {
    return false;
  }
  const BRepAdaptor_Curve curve(edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  constexpr int kPoints = 8;
  for (int k = 1; k < kPoints; ++k) {
    const gp_Pnt p = curve.Value(first + (last - first) * k / kPoints);
    bool close_by = false;
    for (const TopoDS_Edge& outline : outlines) {
      double a = 0.0;
      double b = 0.0;
      const occ::handle<Geom_Curve> line = BRep_Tool::Curve(outline, a, b);
      if (line.IsNull()) {
        continue;
      }
      GeomAPI_ProjectPointOnCurve projection(p, line, a, b);
      if (projection.NbPoints() == 0) {
        continue;
      }
      gp_Vec off(p, projection.NearestPoint());
      off.Subtract(eye.Multiplied(off.Dot(eye)));
      if (off.Magnitude() <= kOutlineDrawn) {
        close_by = true;
        break;
      }
    }
    if (!close_by) {
      return false;
    }
  }
  return true;
}

// Use the same visible intervals as the exact outline extractor. A
// contour that projects along a boundary but is hidden cannot stand in
// for the visible boundary.
void append_visible_parts(HLRBRep_EdgeData& data, const TopoDS_Edge& edge, std::vector<TopoDS_Edge>& parts) {
  HLRAlgo_EdgeStatus& status = data.Status();
  if (status.AllVisible()) {
    parts.push_back(edge);
    return;
  }
  HLRAlgo_EdgeIterator it;
  for (it.InitVisible(status); it.MoreVisible(); it.NextVisible()) {
    double first, last;
    float first_tolerance, last_tolerance;
    it.Visible(first, first_tolerance, last, last_tolerance);
    try {
      const TopoDS_Edge part = HLRBRep::MakeEdge3d(data.Geometry(), first, last);
      if (!part.IsNull()) {
        parts.push_back(part);
      }
    } catch (const Standard_Failure&) {
      // No usable outline segment on this interval.
    }
  }
}

// The outline flag set on smooth edges that lie on their faces' outline
// where OCCT's contour search left it off (mitcad#2539), before hiding, as
// that search sets it on an outline along a face's boundary. The view draws
// a smooth edge (G1 and up stored on it, or encoded by encode_regularity)
// only with its tangent edges unless it is flagged so: a shaft whose round
// face is split in two halves along its length (as many imported bodies
// are), or whose seam runs, along the view's outline, lost those outline
// lines in a reported view of an assembly, wholly or in parts, the contour
// search finding the outline neither on the boundary nor inside either half
// when it lies on the boundary within rounding (an occurrence's placement).
// The flag is set where the face's normal is square to the view all along
// the edge (within kOnOutlineSlack) and no outline line the search found
// inside the edge's faces runs along it already.
void flag_missed_outlines(const HLRBRep_Algo& algo, const gp_Dir& toward_eye, bool visible_only = false) {
  const occ::handle<HLRBRep_Data> data = algo.DataStructure();
  if (data.IsNull()) {
    return;
  }
  const gp_Vec eye(toward_eye);
  const int face_count = data->NbFaces();
  // Each face's outline lines inside it, and the faces along each edge.
  std::vector<std::vector<TopoDS_Edge>> inside(static_cast<std::size_t>(face_count) + 1);
  std::vector<std::vector<int>> faces_at(static_cast<std::size_t>(data->NbEdges()) + 1);
  for (int f = 1; f <= face_count; ++f) {
    const occ::handle<HLRAlgo_WiresBlock>& wires = data->FDataArray().ChangeValue(f).Wires();
    if (wires.IsNull()) {
      continue;
    }
    for (int w = 1; w <= wires->NbWires(); ++w) {
      const occ::handle<HLRAlgo_EdgesBlock>& block = wires->Wire(w);
      if (block.IsNull()) {
        continue;
      }
      for (int k = 1; k <= block->NbEdges(); ++k) {
        const int ie = block->Edge(k);
        if (block->IsoLine(k) || ie < 1 || ie > data->NbEdges()) {
          continue;
        }
        if (block->Internal(k)) {
          const TopoDS_Edge& outline = TopoDS::Edge(data->EdgeMap()(ie));
          auto& parts = inside[static_cast<std::size_t>(f)];
          if (visible_only) {
            append_visible_parts(data->EDataArray().ChangeValue(ie), outline, parts);
          } else {
            parts.push_back(outline);
          }
        } else {
          faces_at[static_cast<std::size_t>(ie)].push_back(f);
        }
      }
    }
  }
  for (int f = 1; f <= face_count; ++f) {
    HLRBRep_FaceData& fd = data->FDataArray().ChangeValue(f);
    const occ::handle<HLRAlgo_WiresBlock>& wires = fd.Wires();
    if (wires.IsNull()) {
      continue;
    }
    const TopoDS_Face& face = TopoDS::Face(data->FaceMap()(f));
    for (int w = 1; w <= wires->NbWires(); ++w) {
      const occ::handle<HLRAlgo_EdgesBlock>& block = wires->Wire(w);
      if (block.IsNull()) {
        continue;
      }
      for (int k = 1; k <= block->NbEdges(); ++k) {
        const int ie = block->Edge(k);
        if (block->OutLine(k) || block->Internal(k) || block->IsoLine(k) || ie < 1 || ie > data->NbEdges()) {
          continue;
        }
        HLRBRep_EdgeData& ed = data->EDataArray().ChangeValue(ie);
        if (!ed.Rg1Line() || ed.Vertical() || (visible_only && ed.Status().AllHidden())) {
          continue;
        }
        TopoDS_Edge edge = TopoDS::Edge(data->EdgeMap()(ie));
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        edge.Orientation(block->Orientation(k));
        try {
          if (!square_to_view_along(edge, face, eye, kOnOutlineSlack)) {
            continue;
          }
          std::vector<TopoDS_Edge> outlines;
          for (const int g : faces_at[static_cast<std::size_t>(ie)]) {
            const std::vector<TopoDS_Edge>& found = inside[static_cast<std::size_t>(g)];
            outlines.insert(outlines.end(), found.begin(), found.end());
          }
          std::vector<TopoDS_Edge> parts;
          if (visible_only) {
            append_visible_parts(ed, edge, parts);
          } else {
            parts.push_back(edge);
          }
          if (std::any_of(parts.begin(), parts.end(), [&](const TopoDS_Edge& part) {
                return !drawn_by_outlines(part, outlines, eye);
              })) {
            block->OutLine(k, true);
          }
        } catch (const Standard_Failure&) {
          // The flag stays as the algorithm set it.
        }
      }
    }
  }
}

// The exact algorithm's outline flags on smooth edges, kept where they are
// true (mitcad#2447). OCCT's contour search on a face takes some of its
// boundary edges for its outline (an outline on its restriction), and the
// algorithm draws a smooth edge so flagged as a sharp one, with or without
// the view's tangent edges: in a reported drawing the boundary of the
// free-form fillet where two tori meet was flagged on both its faces seen
// from above and on the fillet seen from the side, the faces' normals up
// to 0.74 off square to the view along it, and drawn as a sharp edge. The
// flag stays on a smooth edge along which the face's normal is square to
// the view, as along the circle where a torus meets a cylinder seen end on
// (the outline of both); on the others it is cleared, and they are drawn
// as the smooth edges they are. Sharp edges are drawn as sharp ones anyway.
void keep_true_outlines(const HLRBRep_Algo& algo, const gp_Dir& toward_eye) {
  const occ::handle<HLRBRep_Data> data = algo.DataStructure();
  if (data.IsNull()) {
    return;
  }
  const gp_Vec eye(toward_eye);
  for (int f = 1; f <= data->NbFaces(); ++f) {
    HLRBRep_FaceData& fd = data->FDataArray().ChangeValue(f);
    const occ::handle<HLRAlgo_WiresBlock>& wires = fd.Wires();
    if (wires.IsNull()) {
      continue;
    }
    const TopoDS_Face& face = TopoDS::Face(data->FaceMap()(f));
    for (int w = 1; w <= wires->NbWires(); ++w) {
      const occ::handle<HLRAlgo_EdgesBlock>& block = wires->Wire(w);
      if (block.IsNull()) {
        continue;
      }
      for (int k = 1; k <= block->NbEdges(); ++k) {
        if (!block->OutLine(k)) {
          continue;
        }
        const int ie = block->Edge(k);
        if (!data->EDataArray().Value(ie).Rg1Line()) {
          continue;
        }
        TopoDS_Edge edge = TopoDS::Edge(data->EdgeMap()(ie));
        edge.Orientation(block->Orientation(k));
        try {
          if (!square_to_view_along(edge, face, eye, kOutlineSlack)) {
            block->OutLine(k, false);
          }
        } catch (const Standard_Failure&) {
          // The flag stays as the algorithm set it.
        }
      }
    }
  }
}

// Points along each seen piece at which hide_inside_others looks for a face
// of another shape in front, then how many times it halves the step between
// a point with none and one with one to find where the piece goes behind it
// (a thousandth of the step).
constexpr int kInsideSamples = 32;
constexpr int kInsideHalvings = 10;

// How far in front of a point a face of another shape must lie to hide it
// there (hide_inside_others): the import's geometric tolerance (mitcad#224),
// so that a face resting on another does not hide the other's edges.
constexpr double kInsideTouch = 0.01;

// The seen pieces of the exact algorithm's lines that run inside another,
// overlapping shape hidden where a face of that shape lies in front of them
// (mitcad#5771). The algorithm changes an edge's visibility only where its
// projection crosses a line of the face hiding it, and takes each piece
// between such crossings as seen or hidden as a whole by one point of it
// (HLRBRep_Hider::Hide, HLRBRep_Data::Classify): it takes the shapes for
// ones that do not overlap. Where two components overlap, an edge or an
// outline of one that goes into the other goes behind the other's face
// with no line crossing it in the view, and was drawn seen behind that face
// (a caster's housing outline going into a neighbouring component's round
// face, 5.85 and 11.97 mm on, in two isometric views). Only the shapes whose
// boxes meet another's are looked at, and on them only the points inside
// another's box (OuterSpace::behind_other): kInsideSamples points along each
// seen piece, the stretch from where the first is behind to where the last
// is, each end found by halving, hidden. Returns the stretches hidden;
// `tested` counts the points looked at.
int hide_inside_others(HLRBRep_Algo& algo, const std::vector<TopoDS_Shape>& loaded, const gp_Dir& toward_eye,
                       const gp_Dir& x_axis, int& tested) {
  tested = 0;
  if (loaded.size() < 2) {
    return 0;
  }
  const occ::handle<HLRBRep_Data> data = algo.DataStructure();
  if (data.IsNull()) {
    return 0;
  }
  OuterSpace space(loaded, toward_eye, x_axis);
  int hidden = 0;
  const int shapes = std::min(algo.NbShapes(), static_cast<int>(loaded.size()));
  for (int s = 1; s <= shapes; ++s) {
    const int own = s - 1;
    if (!space.overlaps_other(own)) {
      continue;
    }
    int v1 = 0;
    int v2 = 0;
    int e1 = 0;
    int e2 = 0;
    int f1 = 0;
    int f2 = 0;
    algo.ShapeBounds(s).Bounds(v1, v2, e1, e2, f1, f2);
    for (int e = std::max(e1, 1); e <= e2 && e <= data->NbEdges(); ++e) {
      throw_if_cancelled();
      HLRBRep_EdgeData& ed = data->EDataArray().ChangeValue(e);
      HLRAlgo_EdgeStatus& status = ed.Status();
      if (ed.Vertical() || status.AllHidden()) {
        continue;
      }
      // The seen pieces as they are before any is hidden.
      std::vector<std::array<double, 2>> pieces;
      for (int k = 1; k <= status.NbVisiblePart(); ++k) {
        double a = 0.0;
        double b = 0.0;
        float ta = 0.0F;
        float tb = 0.0F;
        status.VisiblePart(k, a, ta, b, tb);
        if (b > a) {
          pieces.push_back({a, b});
        }
      }
      const HLRBRep_Curve& curve = ed.Geometry();
      for (const std::array<double, 2>& piece : pieces) {
        const double a = piece[0];
        const double b = piece[1];
        const auto at = [&](double t) {
          ++tested;
          try {
            return space.behind_other(curve.Value3D(t), own, kInsideTouch);
          } catch (const Standard_Failure&) {
            return false;
          }
        };
        const auto parameter = [&](int k) { return a + (b - a) * static_cast<double>(k) / kInsideSamples; };
        std::array<bool, kInsideSamples + 1> behind{};
        for (int k = 0; k <= kInsideSamples; ++k) {
          behind[static_cast<std::size_t>(k)] = at(parameter(k));
        }
        int k = 0;
        while (k <= kInsideSamples) {
          if (!behind[static_cast<std::size_t>(k)]) {
            ++k;
            continue;
          }
          int last = k;
          while (last < kInsideSamples && behind[static_cast<std::size_t>(last) + 1]) {
            ++last;
          }
          double from = a;
          double to = b;
          if (k > 0) {
            double clear = parameter(k - 1);
            double covered = parameter(k);
            for (int i = 0; i < kInsideHalvings; ++i) {
              const double mid = 0.5 * (clear + covered);
              (at(mid) ? covered : clear) = mid;
            }
            from = covered;
          }
          if (last < kInsideSamples) {
            double covered = parameter(last);
            double clear = parameter(last + 1);
            for (int i = 0; i < kInsideHalvings; ++i) {
              const double mid = 0.5 * (clear + covered);
              (at(mid) ? covered : clear) = mid;
            }
            to = covered;
          }
          if (to > from) {
            status.Hide(from, 0.0F, to, 0.0F, false, false);
            ++hidden;
          }
          k = last + 1;
        }
      }
    }
  }
  return hidden;
}

void project_exact(const std::vector<TopoDS_Shape>& parts, const std::vector<std::size_t>& sources,
                   const HLRAlgo_Projector& projector, const DrawingViewSpec& spec, DrawnView& view,
                   ViewTrace& trace) {
  occ::handle<HLRBRep_Algo> algo = new HLRBRep_Algo();
  // Copies of the shapes' topology (their geometry shared) with the edges'
  // continuity encoded: each shape's lines are asked for by its copy.
  std::vector<TopoDS_Shape> loaded;
  for (const TopoDS_Shape& part : parts) {
    TopoDS_Shape copy = BRepBuilderAPI_Copy(part, false, false).Shape();
    encode_regularity(copy);
    algo->Add(copy);
    loaded.push_back(copy);
  }
  algo->Projector(projector);
  trace.mark("load");
  {
    // (Left early by a cancel, the algorithm has no data or unfinished ones:
    // nothing of it is read.)
    const detail::BreakOnThisThread stops;
    algo->Update();
    throw_if_cancelled();
    trace.mark("update");
    flag_missed_outlines(*algo, spec.toward_eye);
    algo->Hide();
    throw_if_cancelled();
  }
  trace.mark("hide");
  int tested = 0;
  const int inside = hide_inside_others(*algo, loaded, spec.toward_eye, spec.x_axis, tested);
  trace.mark("inside");
  if (trace.on()) {
    trace.note("inside-others-hidden=" + std::to_string(inside) + " inside-others-tested=" + std::to_string(tested));
  }
  // Before the lines are extracted: a round edge's seen or hidden part of no
  // length would be drawn as a whole circle (mitcad#6790).
  const int joined = detail::join_short_parts(*algo);
  if (trace.on()) {
    trace.note("short-parts-joined=" + std::to_string(joined));
  }
  flag_missed_outlines(*algo, spec.toward_eye, true);
  throw_if_cancelled();
  keep_true_outlines(*algo, spec.toward_eye);
  throw_if_cancelled();
  if (trace_mode().edges) {
    trace_hlr_edges(*algo);
  }
  HLRBRep_HLRToShape out(algo);
  collect(out, loaded, sources, spec, view, trace);
}

// The parameter of the curve's point nearest `p` (an end of the curve when
// no extremum is nearer) and the distance between them.
double nearest_parameter(const BRepAdaptor_Curve& curve, const gp_Pnt& p, double& distance) {
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  double t = first;
  double best = p.SquareDistance(curve.Value(first));
  const double at_last = p.SquareDistance(curve.Value(last));
  if (at_last < best) {
    best = at_last;
    t = last;
  }
  const Extrema_ExtPC extrema(p, curve, first, last);
  if (extrema.IsDone()) {
    for (int i = 1; i <= extrema.NbExt(); ++i) {
      if (extrema.SquareDistance(i) < best) {
        best = extrema.SquareDistance(i);
        t = extrema.Point(i).Parameter();
      }
    }
  }
  distance = std::sqrt(best);
  return t;
}

// How far apart the outward normals of the two faces at a smooth edge may
// be at a point and still be taken for the one normal they share there: a
// face running out to a point may have one there that points anywhere.
constexpr double kNormalsAgree = 0.05;

// Steps from a point of a smooth edge toward its middle in which
// EdgeFaces::normal looks for the nearest point where its faces agree.
constexpr int kAgreeSteps = 32;

// A smooth edge's faces (one for a seam), each with the edge on it, for
// their normals along the edge; `first` and `last` its parameters.
struct EdgeFaces {
  int count = 0;
  double first = 0.0;
  double last = 0.0;
  TopoDS_Face face[2];
  BRepAdaptor_Curve2d on[2];
  BRepAdaptor_Surface surface[2];

  // The faces' normals at parameter t of the edge (has[i] false where face
  // i has none) and whether they are the one normal they share there.
  bool both(double t, gp_Dir n[2], bool has[2]) const {
    has[0] = false;
    has[1] = false;
    for (int i = 0; i < count; ++i) {
      has[i] = face_normal(surface[i], face[i], on[i].Value(t), n[i]);
    }
    return has[0] && has[1] && n[0].Angle(n[1]) <= kNormalsAgree;
  }

  // The faces' outward normal at parameter t of the edge: the one they
  // share there, or one face's where the other has none (a fillet running
  // out to a point). Where both have one and they disagree (next to the
  // point where a fillet runs out, whose normal there may point anywhere
  // while its neighbour's runs on smoothly), the one nearer the normal they
  // share at the nearest point toward the edge's middle where they agree
  // (mitcad#2510: on a fillet's boundary running along the view's outline
  // up to its tip, the chords there were taken off the outline); false
  // where none has one or no such point is found.
  bool normal(double t, gp_Dir& out) const {
    gp_Dir n[2];
    bool has[2] = {false, false};
    if (both(t, n, has)) {
      out = n[0];
      return true;
    }
    if (has[0] != has[1]) {
      out = has[0] ? n[0] : n[1];
      return true;
    }
    if (!has[0]) {
      return false;
    }
    const double middle = 0.5 * (first + last);
    for (int k = 1; k <= kAgreeSteps; ++k) {
      gp_Dir m[2];
      bool there[2] = {false, false};
      if (both(t + (middle - t) * k / kAgreeSteps, m, there)) {
        out = n[0].Angle(m[0]) <= n[1].Angle(m[0]) ? n[0] : n[1];
        return true;
      }
    }
    return false;
  }
};

// Points checked along each chord the polygonal algorithm flags as outline
// on a smooth edge: its ends and the points between.
constexpr int kChordPoints = 4;

// The polygonal algorithm's outline flags on chords of smooth edges, kept
// where the faces' normal along the chord comes within the triangulation's
// angle of square to the view (mitcad#2510), as keep_true_outlines keeps
// the exact algorithm's. That algorithm flags a chord of an edge as outline
// where the triangles beside it on its two faces face opposite ways, and
// draws a smooth edge so flagged as a sharp one. Where the view's outline
// crosses the edge, the triangles there do, and the chord or two beside the
// crossing are drawn as a part of the outline; but where a fillet runs out
// to a point, its last triangles are slivers whose way is that of their
// other corners, and chords next to the tip were drawn as short lines (0.3
// to 0.4 mm, seen and hidden) that are neither an outline nor a sharp edge.
// There the faces' shared normal is off square to the view by more than the
// triangulation's angle; their flag is cleared, and they are drawn as the
// smooth edges they are (with the view's tangent edges only).
//
// The other way round (mitcad#2612, as flag_missed_outlines for the exact
// algorithm): where the view's outline runs along a smooth edge, the
// triangles beside it need not face opposite ways, and the outline the
// algorithm finds inside the faces stops short of the edge. Where a fillet
// runs out to a point on the outline (a Y tube's crotch seen from the side,
// its fillet's boundaries along the tubes' outline for the last half
// millimetre), that piece of the outer contour was left out of the view
// without tangent edges and drawn thin with them. A chord without the flag
// gets it where the faces' normal is square to the view (within
// kOutlineSlack, about half a degree: the outline then lies on the edge
// within far less than the triangulation's deviation) at its ends and the
// points between, so that it is drawn as the outline it is.
//
// The chords are the algorithm's segments on edges (HLRAlgo_BiPoint, their
// points in the model's coordinates), found before it hides them; an edge
// is known by its index among the edges of the shapes as loaded, in a
// compound in the order loaded (HLRBRep_PolyAlgo::Update).
//
// A flagged chord is told by its own edge's normal however far from the edge
// its points lie (mitcad#7031). To turn over a triangle that faces another
// way than its corners' normals, the algorithm pushes a corner across the
// view, one on an edge too (HLRBRep_PolyAlgo::CheckFrBackTriangles). Beside
// a tip, whose slivers face any way, it pushed an edge's points 0.17 mm off
// it, and the chords there, taken for ones of no edge, kept the flag the
// same slivers had given them: a line of 0.8 mm in a hollowed Y tube's view.
// Since port patch 7426 (mitcad#7426) such slivers push nothing, and an
// edge's point stays pushed only where that turned its triangles over. A
// chord without the flag gets it only where its points lie on the edge:
// pushed off it, it is no line along the outline.
struct OutlineFlags {
  int cleared = 0;
  int set = 0;
};

// Points along a smooth edge at which its faces' normal is looked at to
// tell whether the view's outline may run along it anywhere.
constexpr int kEdgePoints = 32;

// How far from square to the view the faces' normal may be at every one of
// those points and the edge still have a chord on the outline: about 11
// degrees, more than the normal turns between two of the points on a
// fillet or a tube.
constexpr double kNearOutline = 0.2;

OutlineFlags keep_true_polygonal_outlines(HLRBRep_PolyAlgo& algo, const std::vector<TopoDS_Shape>& loaded,
                                          const gp_Dir& toward_eye, double angle, double deflection) {
  OutlineFlags result;
  const occ::handle<HLRAlgo_PolyAlgo>& data = algo.Algo();
  if (data.IsNull()) {
    return result;
  }
  BRep_Builder builder;
  TopoDS_Compound all;
  builder.MakeCompound(all);
  for (const TopoDS_Shape& shape : loaded) {
    builder.Add(all, shape);
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(all, TopAbs_EDGE, edges);
  // The chords of each smooth edge, by its index.
  std::map<int, std::vector<HLRAlgo_BiPoint*>> chords;
  NCollection_Array1<occ::handle<HLRAlgo_PolyShellData>>& shells = data->ChangePolyShell();
  for (int s = shells.Lower(); s <= shells.Upper(); ++s) {
    if (shells.Value(s).IsNull()) {
      continue;
    }
    for (NCollection_List<HLRAlgo_BiPoint>::Iterator it(shells.ChangeValue(s)->Edges()); it.More(); it.Next()) {
      HLRAlgo_BiPoint& chord = it.ChangeValue();
      const int index = chord.Indices().ShapeIndex;
      if (chord.IntLine() || !chord.Rg1Line() || index < 1 || index > edges.Extent()) {
        continue;
      }
      chords[index].push_back(&chord);
    }
  }
  if (chords.empty()) {
    return result;
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapesAndUniqueAncestors(all, TopAbs_EDGE, TopAbs_FACE, faces);
  const gp_Vec eye(toward_eye);
  const double band = std::max(std::sin(angle), kOutlineSlack);
  for (const auto& [index, of_edge] : chords) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges.FindKey(index));
    const NCollection_List<TopoDS_Shape>* around = faces.Seek(edge);
    double first = 0.0;
    double last = 0.0;
    if (around == nullptr || around->IsEmpty() || BRep_Tool::Degenerated(edge) ||
        BRep_Tool::Curve(edge, first, last).IsNull()) {
      continue;
    }
    try {
      const BRepAdaptor_Curve curve(edge);
      EdgeFaces sides;
      sides.first = curve.FirstParameter();
      sides.last = curve.LastParameter();
      bool mesh = false;
      for (NCollection_List<TopoDS_Shape>::Iterator it(*around); it.More() && sides.count < 2; it.Next()) {
        const TopoDS_Face& face = TopoDS::Face(it.Value());
        TopLoc_Location location;
        if (BRep_Tool::Surface(face, location).IsNull()) {
          mesh = true; // a mesh body's face: no surface to take normals on
          break;
        }
        sides.face[sides.count] = face;
        sides.on[sides.count].Initialize(edge, face);
        sides.surface[sides.count].Initialize(face, false);
        ++sides.count;
      }
      if (mesh) {
        continue;
      }
      // The points of a chord the algorithm has not pushed off its edge lie
      // on it within the triangulation's deviation (its ends on it).
      const double reach = 10.0 * deflection + 2.0 * BRep_Tool::Tolerance(edge) + 1e-6;
      // Chords without the flag: only on an edge whose faces come near
      // square to the view somewhere along it.
      bool near_outline = false;
      for (int k = 0; k <= kEdgePoints && !near_outline; ++k) {
        gp_Dir normal;
        near_outline = sides.normal(sides.first + (sides.last - sides.first) * k / kEdgePoints, normal) &&
                       std::abs(gp_Vec(normal).Dot(eye)) <= kNearOutline;
      }
      for (HLRAlgo_BiPoint* chord : of_edge) {
        if (chord->OutLine() || !near_outline) {
          continue;
        }
        const gp_XYZ& a = chord->Points().Pnt1;
        const gp_XYZ& b = chord->Points().Pnt2;
        bool on = true;
        for (int k = 0; k <= kChordPoints && on; ++k) {
          const gp_Pnt p(a + (b - a) * (static_cast<double>(k) / kChordPoints));
          double distance = 0.0;
          const double t = nearest_parameter(curve, p, distance);
          gp_Dir normal;
          on = distance <= reach && sides.normal(t, normal) && std::abs(gp_Vec(normal).Dot(eye)) <= kOutlineSlack;
        }
        if (on) {
          chord->OutLine(true);
          ++result.set;
        }
      }
      for (HLRAlgo_BiPoint* chord : of_edge) {
        if (!chord->OutLine()) {
          continue;
        }
        const gp_XYZ& a = chord->Points().Pnt1;
        const gp_XYZ& b = chord->Points().Pnt2;
        bool keep = false;
        for (int k = 0; k <= kChordPoints && !keep; ++k) {
          const gp_Pnt p(a + (b - a) * (static_cast<double>(k) / kChordPoints));
          double distance = 0.0; // any: the chord may be pushed off its edge
          const double t = nearest_parameter(curve, p, distance);
          // No normal found (the two faces' normals opposite all the way to
          // the edge's middle, as on a face the modelling left the wrong way
          // round, mitcad#2583): the flag stays as the algorithm set it.
          gp_Dir normal;
          keep = !sides.normal(t, normal) || std::abs(gp_Vec(normal).Dot(eye)) <= band;
        }
        if (!keep) {
          chord->OutLine(false);
          ++result.cleared;
        }
      }
    } catch (const Standard_Failure&) {
      // The edge's flags stay as the algorithm set them.
    }
  }
  return result;
}

// How far beside a hidden piece of a polygonal line the lines along the
// view that tell whether it lies on the outer contour pass, in times the
// triangulation's deviation (mitcad#2612): beyond the contour, from which
// the algorithm's outline lies at most that deviation inward, and close
// enough that a hidden line coming near the contour is drawn seen only
// where it lies on it within less than a drawn line's deviation.
constexpr double kContourShift = 2.0;

// The polygonal algorithm works on triangles: of copies of the shapes, so
// that the shapes themselves stay as they are. The triangulation deviates
// at most quick_deflection from the surfaces (their faces meshed in
// parallel), and its lines are fitted within one and a half times that
// (mitcad#962).
void project_polygonal(const std::vector<TopoDS_Shape>& parts, const std::vector<std::size_t>& sources,
                       const HLRAlgo_Projector& projector, const DrawingViewSpec& spec, DrawnView& view,
                       ViewTrace& trace) {
  const double deflection = quick_deflection(parts, spec);
  const double angle = quick_chord_angle(spec);
  if (trace.on()) {
    char text[64];
    std::snprintf(text, sizeof text, "deflection=%.4g angle=%.3g", deflection, angle);
    trace.note(text);
  }
  occ::handle<HLRBRep_PolyAlgo> algo = new HLRBRep_PolyAlgo();
  // The copies as loaded: each shape's lines are asked for by its copy.
  // Each part is copied and meshed on its own thread (mitcad#1997: one
  // part after another, a view of 884 parts meshed for 8 s); the copies
  // share no geometry, and each is meshed as it was alone.
  std::vector<TopoDS_Shape> loaded(parts.size());
  for_each_part(parts.size(), [&](std::size_t i) {
    const TopoDS_Shape& part = parts[i];
    const bool mesh = detail::has_mesh_faces(part);
    TopoDS_Shape copy = BRepBuilderAPI_Copy(part, true, mesh).Shape();
    if (!mesh) {
      encode_regularity(copy);
      IMeshTools_Parameters parameters;
      parameters.Deflection = deflection;
      parameters.Angle = angle;
      parameters.Relative = false;
      parameters.InParallel = true;
      detail::Interrupt interrupt;
      const BRepMesh_IncrementalMesh mesher(copy, parameters, interrupt.range());
      throw_if_cancelled();
    }
    loaded[i] = copy;
  });
  for (const TopoDS_Shape& copy : loaded) {
    algo->Load(copy);
  }
  trace.mark("mesh");
  algo->Projector(projector);
  {
    const detail::BreakOnThisThread stops;
    algo->Update();
  }
  throw_if_cancelled();
  trace.mark("update");
  const OutlineFlags flags = detail::polygonal_true_outlines()
                                 ? keep_true_polygonal_outlines(*algo, loaded, spec.toward_eye, angle, deflection)
                                 : OutlineFlags{};
  trace.mark("outlines");
  if (trace.on()) {
    trace.note("outline-chords-cleared=" + std::to_string(flags.cleared) +
               " outline-chords-set=" + std::to_string(flags.set));
  }
  HLRBRep_PolyHLRToShape out;
  {
    const detail::BreakOnThisThread stops;
    out.Update(algo);
  }
  throw_if_cancelled();
  trace.mark("hide");
  // The round edges' chords, to draw their runs as the edges' own curves
  // (mitcad#4961).
  EdgeCurves curves(*algo, loaded, spec.deflection, deflection);
  throw_if_cancelled();
  trace.mark("edges");
  // The outer contour's hidden pieces drawn seen (mitcad#2612), tested by
  // lines along the view kContourShift times the triangulation's deviation
  // beside them: beyond the contour, which the algorithm's lines follow
  // within that deviation.
  // The hidden pieces of outlines going on from where a seen one ends in
  // the open drawn seen as far as nothing lies in front of them
  // (mitcad#5633), tested by lines along the view from the points of the
  // true outline on their faces.
  if (detail::polygonal_true_outlines()) {
    OuterSpace outer(loaded, spec.toward_eye, spec.x_axis, deflection);
    OutlinePoints points(*algo, loaded, spec.toward_eye, spec.x_axis, kContourShift * deflection, deflection);
    collect(out, loaded, sources, spec, view, trace, kFitted * deflection, &outer, kContourShift * deflection,
            &curves, &points);
  } else {
    collect(out, loaded, sources, spec, view, trace, kFitted * deflection, nullptr, 0.0, &curves);
  }
}

// MITCAD_DRAWING_TRACE=compare: the time of the algorithm the view did not
// use, on the same parts; its lines are thrown away.
void trace_other(bool exact_used, const std::vector<TopoDS_Shape>& parts, const std::vector<std::size_t>& indices,
                 const HLRAlgo_Projector& projector, const DrawingViewSpec& spec) {
  ViewTrace trace(exact_used ? "compare polygonal" : "compare exact");
  DrawnView scratch;
  try {
    if (exact_used) {
      project_polygonal(parts, indices, projector, spec, scratch, trace);
    } else {
      project_exact(parts, indices, projector, spec, scratch, trace);
    }
  } catch (const Standard_Failure&) {
    trace.note("failed");
  } catch (const std::exception&) {
    trace.note("failed");
  }
}

// MITCAD_DRAWING_TRACE=parts: each part alone with the exact algorithm, its
// index the shape's among those the view was given.
void trace_parts(const std::vector<TopoDS_Shape>& parts, const std::vector<std::size_t>& indices,
                 const HLRAlgo_Projector& projector, const DrawingViewSpec& spec) {
  for (std::size_t i = 0; i < parts.size(); ++i) {
    const std::vector<TopoDS_Shape> one{parts[i]};
    const std::vector<std::size_t> its{indices[i]};
    ViewTrace trace("part " + std::to_string(indices[i]));
    trace.note(shape_counts(one));
    trace.mark("count");
    DrawnView scratch;
    try {
      project_exact(one, its, projector, spec, scratch, trace);
    } catch (const Standard_Failure&) {
      trace.note("failed");
    } catch (const std::exception&) {
      trace.note("failed");
    }
  }
}

// The loops of a section's faces in view coordinates, each with `source`:
// the shape's index among those projected (mitcad#3135).
void add_cut_faces(const analysis::Section& cut, const ViewFrame& frame, double deflection, int source,
                   DrawnView& view);

// The loops of the faces where the plane cuts the shape (within the
// bound when it has one, mitcad#2479), in view coordinates, each with
// `source`: the shape's index among those projected (mitcad#3135).
void add_cuts(const TopoDS_Shape& shape, const DrawingSection& section,
              const std::optional<DrawingSectionBound>& bound, const ViewFrame& frame, double deflection,
              int source, DrawnView& view) {
  const analysis::Section cut = bound ? analysis::section_within(shape, analysis_plane(section), analysis_strip(*bound))
                                      : analysis::section(shape, analysis_plane(section));
  add_cut_faces(cut, frame, deflection, source, view);
}

// A cut of a shape in a cross-section (mitcad#3892): the sides of the
// faces where a plane cuts it, or the curves where the plane meets its
// faces when it cuts no solid, as the view sees them, seen and sharp, each
// with `source`; with `faces`, the faces as cut faces. They lie in a plane
// square to the eye: nothing hides them. A cut of a leg of a cutting line
// of more than one leg (mitcad#4013) lies in its own plane, parallel to the
// others or turned into the first's.
void add_cross_section_cut(const analysis::Section& cut, const gp_Ax2& axes, const ViewFrame& frame,
                           double deflection, int source, bool faces, DrawnView& view) {
  if (faces) {
    add_cut_faces(cut, frame, deflection, source, view);
  }
  // The cut faces' sides where the plane cuts solids (also where a strip
  // ends inside them), else the curves where it meets the faces (a surface
  // body, a mesh whose triangles do not close).
  bool solid = false;
  if (!cut.faces.IsNull()) {
    const TopExp_Explorer any(cut.faces, TopAbs_FACE);
    solid = any.More();
  }
  const TopoDS_Shape& outline = solid ? cut.faces : cut.curves;
  if (outline.IsNull()) {
    return;
  }
  // Into the view's axes, so that its x and y are the view's
  // (add_projected's curves lie in the view's plane); a location only.
  gp_Trsf into;
  into.SetTransformation(gp_Ax3(axes));
  const TopoDS_Shape seen = outline.Moved(TopLoc_Location(into));
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(seen, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const std::size_t before = view.curves.size();
    add_projected(TopoDS::Edge(edges(i)), true, DrawnKind::Sharp, deflection, view);
    for (std::size_t k = before; k < view.curves.size(); ++k) {
      view.curves[k].source = source;
    }
  }
}

// A shape in a cross-section (mitcad#3892): where the plane cuts it
// (within the bound when it has one), as add_cross_section_cut draws it.
// The shape is not changed.
void add_cross_section(const TopoDS_Shape& shape, const DrawingSection& section,
                       const std::optional<DrawingSectionBound>& bound, const gp_Ax2& axes, const ViewFrame& frame,
                       double deflection, int source, bool faces, DrawnView& view) {
  const analysis::Section cut = bound ? analysis::section_within(shape, analysis_plane(section), analysis_strip(*bound))
                                      : analysis::section(shape, analysis_plane(section));
  add_cross_section_cut(cut, axes, frame, deflection, source, faces, view);
}

// The front of the shapes seen along the view (mitcad#3519): the greatest
// distance of their points towards the eye from the plane through the
// origin square to it, their tight box in the view's axes; 0 when they are
// empty.
double view_front(const std::vector<ShapePtr>& shapes, const gp_Ax2& axes) {
  gp_Trsf into;
  into.SetTransformation(gp_Ax3(axes));
  const TopLoc_Location seen(into);
  Bnd_Box box;
  for (const ShapePtr& shape : shapes) {
    if (!shape || shape->occt().IsNull()) {
      continue;
    }
    const TopoDS_Shape moved = shape->occt().Moved(seen);
    if (detail::has_mesh_faces(moved)) {
      BRepBndLib::Add(moved, box, true);
    } else {
      BRepBndLib::AddOptimal(moved, box, false, false);
    }
  }
  if (box.IsVoid()) {
    return 0.0;
  }
  double xmin = 0.0;
  double ymin = 0.0;
  double zmin = 0.0;
  double xmax = 0.0;
  double ymax = 0.0;
  double zmax = 0.0;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  return zmax;
}

// A local section's plane, `depth` behind the front, facing the eye, and
// its boundary as a region of that plane (the view's x its u, the view's y
// its v; mitcad#3519).
std::pair<analysis::Plane, analysis::Region> local_cut(const DrawingLocalCut& local, const gp_Ax2& axes,
                                                       double front) {
  const gp_Dir& eye = axes.Direction();
  // Through a model reference's level when one sets it (mitcad#3854).
  const double at = local.level ? *local.level : front - local.depth;
  analysis::Plane plane;
  plane.origin = {eye.X() * at, eye.Y() * at, eye.Z() * at};
  plane.normal = {eye.X(), eye.Y(), eye.Z()};
  analysis::Region region;
  region.u_axis = {axes.XDirection().X(), axes.XDirection().Y(), axes.XDirection().Z()};
  for (const Point2& p : local.boundary) {
    region.corners.push_back({p[0], p[1]});
  }
  // Its own sides (mitcad#3589): the cut follows them exactly.
  for (const DrawingBoundarySide& side : local.sides) {
    const std::vector<double>& x = side.values;
    analysis::RegionSide made;
    if (side.kind == DrawingBoundarySide::Kind::Arc) {
      if (x.size() != 5) {
        throw std::invalid_argument("a local section's arc needs its center, radius and angles");
      }
      made.kind = analysis::RegionSide::Kind::Arc;
      made.center = {x[0], x[1]};
      made.radius = x[2];
      made.start = x[3];
      made.sweep = x[4];
    } else {
      const std::size_t count = side.kind == DrawingBoundarySide::Kind::Line ? 4 : 8;
      if (x.size() != count) {
        throw std::invalid_argument("a local section's side has the wrong number of points");
      }
      made.kind = side.kind == DrawingBoundarySide::Kind::Line ? analysis::RegionSide::Kind::Line
                                                               : analysis::RegionSide::Kind::Bezier;
      for (std::size_t k = 0; k + 1 < count; k += 2) {
        made.points.push_back({x[k], x[k + 1]});
      }
    }
    region.sides.push_back(std::move(made));
  }
  return {plane, region};
}

void add_cut_faces(const analysis::Section& cut, const ViewFrame& frame, double deflection, int source,
                   DrawnView& view) {
  if (cut.faces.IsNull()) {
    return;
  }
  for (TopExp_Explorer faces(cut.faces, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face face = TopoDS::Face(faces.Current());
    CutFace loops;
    for (TopExp_Explorer wires(face, TopAbs_WIRE); wires.More(); wires.Next()) {
      std::vector<Point2> loop;
      for (BRepTools_WireExplorer edges(TopoDS::Wire(wires.Current()), face); edges.More(); edges.Next()) {
        const TopoDS_Edge& edge = edges.Current();
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        const BRepAdaptor_Curve curve(edge);
        std::vector<gp_Pnt> points = sample(curve, curve.FirstParameter(), curve.LastParameter(), deflection);
        if (edge.Orientation() == TopAbs_REVERSED) {
          std::reverse(points.begin(), points.end());
        }
        for (const gp_Pnt& p : points) {
          const Point2 q = frame.project(p);
          if (loop.empty() || std::hypot(q[0] - loop.back()[0], q[1] - loop.back()[1]) > 1e-9) {
            loop.push_back(q);
          }
        }
      }
      if (loop.size() > 2 &&
          std::hypot(loop.front()[0] - loop.back()[0], loop.front()[1] - loop.back()[1]) <= 1e-9) {
        loop.pop_back();
      }
      if (loop.size() > 2) {
        loops.push_back(std::move(loop));
      }
    }
    if (!loops.empty()) {
      view.cuts.push_back(std::move(loops));
      view.cut_sources.push_back(source);
    }
  }
}

// --- Round holes -----------------------------------------------------------

constexpr double kAxisTolerance = 1e-6;

// An axis line in a canonical form: its direction's first non-zero
// component of (z, y, x) positive, through the foot of the origin.
struct Line {
  gp_Dir direction;
  gp_Pnt foot;

  static Line of(const gp_Ax1& axis) {
    gp_Dir d = axis.Direction();
    const double key = std::abs(d.Z()) > 1e-9 ? d.Z() : (std::abs(d.Y()) > 1e-9 ? d.Y() : d.X());
    if (key < 0.0) {
      d.Reverse();
    }
    const gp_Vec v(axis.Location().XYZ());
    const gp_Pnt foot(axis.Location().XYZ() - d.XYZ() * v.Dot(gp_Vec(d)));
    return {d, foot};
  }

  bool same(const Line& other) const {
    return direction.IsParallel(other.direction, 1e-9) && foot.Distance(other.foot) < kAxisTolerance;
  }
  double at(const gp_Pnt& p) const { return gp_Vec(foot, p).Dot(gp_Vec(direction)); }
  gp_Pnt point(double t) const { return foot.Translated(gp_Vec(direction) * t); }
  double distance(const gp_Pnt& p) const {
    const gp_Pnt on = point(at(p));
    return on.Distance(p);
  }
};

// A coaxial cylinder or cone with the material outside it: the faces of one
// surface over one range along the axis.
struct Wall {
  bool cone = false;
  double low = 0.0;  // along the line
  double high = 0.0;
  double radius_low = 0.0;
  double radius_high = 0.0;
  double span = 0.0; // the angle the faces cover together
  double half_angle = 0.0; // a cone's
  int face = -1;     // the first face
};

struct Axis {
  Line line;
  std::vector<Wall> walls;
};

// Whether the material lies outside the surface at the face's middle.
bool material_outside(const TopoDS_Face& face, const Line& line) {
  const BRepAdaptor_Surface surface(face);
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  gp_Pnt point;
  gp_Vec du;
  gp_Vec dv;
  surface.D1((u0 + u1) / 2.0, (v0 + v1) / 2.0, point, du, dv);
  const gp_Vec cross = du.Crossed(dv);
  if (cross.Magnitude() < Precision::Confusion()) {
    return false;
  }
  gp_Dir normal(cross);
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  const gp_Vec radial(line.point(line.at(point)), point);
  return radial.Dot(gp_Vec(normal)) < 0.0;
}

std::vector<Axis> hole_walls(const Shape& shape) {
  std::vector<Axis> axes;
  for (int i = 0; i < shape.face_count(); ++i) {
    const TopoDS_Face& face = shape.face(i);
    const BRepAdaptor_Surface surface(face);
    const GeomAbs_SurfaceType type = surface.GetType();
    if (type != GeomAbs_Cylinder && type != GeomAbs_Cone) {
      continue;
    }
    const gp_Ax1 axis = type == GeomAbs_Cylinder ? surface.Cylinder().Axis() : surface.Cone().Axis();
    const Line line = Line::of(axis);
    if (!material_outside(face, line)) {
      continue;
    }
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    Wall wall;
    wall.cone = type == GeomAbs_Cone;
    wall.span = u1 - u0;
    wall.face = i;
    const gp_Pnt a = surface.Value(u0, v0);
    const gp_Pnt b = surface.Value(u0, v1);
    double ta = line.at(a);
    double tb = line.at(b);
    double ra = line.distance(a);
    double rb = line.distance(b);
    if (ta > tb) {
      std::swap(ta, tb);
      std::swap(ra, rb);
    }
    wall.low = ta;
    wall.high = tb;
    wall.radius_low = ra;
    wall.radius_high = rb;
    if (wall.cone) {
      wall.half_angle = std::abs(surface.Cone().SemiAngle());
    }
    auto found = std::find_if(axes.begin(), axes.end(), [&](const Axis& other) { return other.line.same(line); });
    if (found == axes.end()) {
      axes.push_back(Axis{line, {}});
      found = axes.end() - 1;
    }
    // The pieces of a split surface over the same range are one wall.
    auto same = std::find_if(found->walls.begin(), found->walls.end(), [&](const Wall& other) {
      return other.cone == wall.cone && std::abs(other.low - wall.low) < kAxisTolerance &&
             std::abs(other.high - wall.high) < kAxisTolerance &&
             std::abs(other.radius_low - wall.radius_low) < kAxisTolerance &&
             std::abs(other.radius_high - wall.radius_high) < kAxisTolerance;
    });
    if (same != found->walls.end()) {
      same->span += wall.span;
    } else {
      found->walls.push_back(wall);
    }
  }
  for (Axis& axis : axes) {
    axis.walls.erase(std::remove_if(axis.walls.begin(), axis.walls.end(),
                                    [](const Wall& w) { return w.span < kTurn - 1e-6; }),
                     axis.walls.end());
  }
  return axes;
}

// Whether material lies on the line within `reach` beyond `end` along
// `outward`.
bool closed_beyond(const std::vector<TopoDS_Shape>& solids, const gp_Pnt& end, const gp_Dir& outward, double reach) {
  constexpr int kSteps = 16;
  std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>> classifiers;
  for (const TopoDS_Shape& solid : solids) {
    classifiers.push_back(std::make_unique<BRepClass3d_SolidClassifier>(solid));
  }
  for (int k = 1; k <= kSteps; ++k) {
    const gp_Pnt p = end.Translated(gp_Vec(outward) * (reach * k / kSteps));
    for (const auto& classifier : classifiers) {
      classifier->Perform(p, Precision::Confusion());
      if (classifier->State() == TopAbs_IN) {
        return true;
      }
    }
  }
  return false;
}

// What lies on one side of a drilled wall: a counterbore or a countersink
// meeting it end to end, and where the hole then ends.
struct Side {
  const Wall* wider = nullptr;
  double end = 0.0; // along the line
  bool closed = false;
};

Side side_of(const Axis& axis, const Wall& drill, bool high, const std::vector<bool>& used,
             const std::vector<TopoDS_Shape>& solids) {
  Side side;
  const double at = high ? drill.high : drill.low;
  const double radius = high ? drill.radius_high : drill.radius_low;
  side.end = at;
  for (std::size_t i = 0; i < axis.walls.size(); ++i) {
    const Wall& w = axis.walls[i];
    if (&w == &drill || used[i]) {
      continue;
    }
    const double meet = high ? w.low : w.high;
    const double meet_radius = high ? w.radius_low : w.radius_high;
    const double outer_radius = high ? w.radius_high : w.radius_low;
    if (std::abs(meet - at) > kAxisTolerance) {
      continue;
    }
    // A wider cylinder (a counterbore, its floor between them) or a cone
    // widening from the wall (a countersink).
    const bool wider = w.cone ? std::abs(meet_radius - radius) < 1e-4 && outer_radius > radius + 1e-6
                              : meet_radius > radius + 1e-6;
    if (wider) {
      side.wider = &w;
      side.end = high ? w.high : w.low;
      break;
    }
  }
  gp_Dir outward = axis.line.direction;
  if (!high) {
    outward.Reverse();
  }
  side.closed = closed_beyond(solids, axis.line.point(side.end), outward, 4.0 * radius);
  return side;
}

} // namespace

DrawnView project_view(const std::vector<ShapePtr>& shapes, const DrawingViewSpec& spec) {
  // The faces a cross-section along a path cuts of the shapes it leaves
  // whole (mitcad#4032): drawn by their outlines, not hatched, yet their
  // transitions draw no line across them either.
  std::vector<CutFace> unhatched;
  DrawnView drawn = detail::run("drawing view", [&] {
    if (std::abs(spec.toward_eye.Dot(spec.x_axis)) > 1e-9) {
      throw std::invalid_argument("a view's x axis must be at right angles to its direction");
    }
    const gp_Ax2 axes(gp::Origin(), spec.toward_eye, spec.x_axis);
    const ViewFrame frame{axes.XDirection(), axes.YDirection()};
    const HLRAlgo_Projector projector(axes);
    const TraceMode& mode = trace_mode();
    ViewTrace trace("view");
    if (trace.on()) {
      char eye[96];
      std::snprintf(eye, sizeof eye, "eye=(%.3f,%.3f,%.3f)", spec.toward_eye.X(), spec.toward_eye.Y(),
                    spec.toward_eye.Z());
      trace.note(std::string(eye) + " exact=" + (spec.exact ? "1" : "0") + " hidden=" + (spec.hidden ? "1" : "0") +
                 " smooth=" + (spec.smooth ? "1" : "0") + " section=" + (spec.section ? "1" : "0"));
    }
    DrawnView view;
    std::vector<TopoDS_Shape> parts;
    std::vector<std::size_t> indices; // of the parts among the shapes: the curves' sources
    bool meshes = false;
    // The view's local sections (mitcad#3519): their planes measured from
    // the front of all the shapes.
    std::vector<std::pair<analysis::Plane, analysis::Region>> locals;
    if (!spec.section && !spec.local_cuts.empty()) {
      const double front = view_front(shapes, axes);
      for (const DrawingLocalCut& local : spec.local_cuts) {
        if (!(local.depth > 0.0)) {
          throw std::invalid_argument("a local section's depth must be more than zero");
        }
        locals.push_back(local_cut(local, axes, front));
      }
      if (trace.on()) {
        char at[64];
        std::snprintf(at, sizeof at, " local=%zu front=%.4f", locals.size(), front);
        trace.note(at);
      }
    }
    for (std::size_t i = 0; i < shapes.size(); ++i) {
      throw_if_cancelled();
      const ShapePtr& shape = shapes[i];
      if (!shape) {
        continue;
      }
      TopoDS_Shape part = shape->occt();
      // A shape the section leaves whole is drawn in its outline
      // (mitcad#3135), unless it lies wholly on the side the section takes
      // away, where a cut one would be gone too (mitcad#3228).
      const bool uncut = std::find(spec.uncut.begin(), spec.uncut.end(), i) != spec.uncut.end();
      if (spec.section && spec.cross_section && spec.section_path) {
        // A cross-section along a cutting line of more than one leg
        // (mitcad#4013): each leg's cut faces within its stretch (an
        // aligned section's second turned into the first's plane), no part
        // projected; a shape the section leaves whole by its outlines
        // there, not hatched. The lines its transitions draw across the
        // cut go below (drop_transition_lines), on a shape left whole too
        // (mitcad#4032): its faces' loops are kept aside for that.
        const section_path::PathCut cut =
            section_path::cut(part, *spec.section, *spec.section_path, std::nullopt, true, false);
        for (const analysis::Section& faces : cut.cuts) {
          add_cross_section_cut(faces, axes, frame, spec.deflection, static_cast<int>(i), !uncut, view);
          if (uncut) {
            DrawnView loops;
            add_cut_faces(faces, frame, spec.deflection, static_cast<int>(i), loops);
            unhatched.insert(unhatched.end(), loops.cuts.begin(), loops.cuts.end());
          }
        }
        continue;
      }
      if (spec.section && spec.cross_section) {
        // A cross-section (mitcad#3892): what lies in the plane alone, no
        // part projected; a shape the section leaves whole by its outline
        // in the plane, not hatched.
        add_cross_section(part, *spec.section, spec.section_bound, axes, frame, spec.deflection,
                          static_cast<int>(i), !uncut, view);
        continue;
      }
      if (spec.section && spec.section_path && !uncut) {
        // A cutting line of more than one leg (mitcad#3954): each leg's
        // cut, an aligned section's others turned into the first's plane.
        section_path::PathCut cut =
            section_path::cut(part, *spec.section, *spec.section_path, spec.section_depth, true);
        part = cut.kept;
        for (const analysis::Section& faces : cut.cuts) {
          add_cut_faces(faces, frame, spec.deflection, static_cast<int>(i), view);
        }
      } else if (spec.section && spec.section_path) {
        // Left whole, unless nothing of it is left where the path cuts.
        const TopoDS_Shape left =
            section_path::cut(part, *spec.section, *spec.section_path, std::nullopt, false).kept;
        if (left.IsNull() || !TopExp_Explorer(left, TopAbs_EDGE).More()) {
          continue;
        }
        if (spec.section_depth) {
          part = section_path::within_depth(part, *spec.section, *spec.section_path, *spec.section_depth);
        }
      } else if (spec.section && !uncut) {
        part = section_clip(part, *spec.section, spec.section_bound);
        if (spec.section_depth) {
          part = depth_clip(part, *spec.section, spec.section_bound, *spec.section_depth);
        }
        add_cuts(shape->occt(), *spec.section, spec.section_bound, frame, spec.deflection, static_cast<int>(i),
                 view);
      } else if (spec.section) {
        // Left whole, unless it lies wholly in front; what lies beyond the
        // section's depth goes of it too (mitcad#6983).
        if (wholly_taken_away(part, *spec.section, spec.section_bound)) {
          continue;
        }
        if (spec.section_depth) {
          part = depth_clip(part, *spec.section, spec.section_bound, *spec.section_depth);
        }
      } else if (!locals.empty() && !uncut && !detail::has_mesh_faces(part)) {
        // Each local section cuts what lies inside its boundary in front
        // of its plane, and its plane's faces there are cut faces. Their
        // boundaries do not overlap: each one's faces are those of the
        // shape as it is.
        // A shape a local section does not reach is kept as it is
        // (analysis::clip_in_region), and has no faces of its plane.
        for (const auto& [plane, region] : locals) {
          const TopoDS_Shape clipped = analysis::clip_in_region(part, plane, region);
          if (!clipped.IsSame(part)) {
            add_cut_faces(analysis::section_in_region(shape->occt(), plane, region), frame, spec.deflection,
                          static_cast<int>(i), view);
          }
          part = clipped;
        }
      }
      bool empty = true;
      for (TopExp_Explorer it(part, TopAbs_EDGE); it.More(); it.Next()) {
        empty = false;
        break;
      }
      if (part.IsNull() || empty) {
        continue;
      }
      meshes = meshes || detail::has_mesh_faces(part);
      // A sheet's walls where a cut crosses a bend's tangent line drawn as
      // tangent edges (mitcad#5431), also what a section left of them.
      part = with_smooth_sheet_seams(part, sheet_seams(*shape));
      parts.push_back(part);
      indices.push_back(i);
    }
    trace.mark("prepare");
    if (parts.empty()) {
      return view;
    }
    // The quick path where the exact algorithm is slow (mitcad#962,
    // mitcad#1033), for the parts that need it (mitcad#1671).
    bool quick = false;
    std::vector<PartCounts> each;
    Overlaps overlaps;
    if (spec.exact && spec.quick && !meshes) {
      PartCounts counts;
      for (const TopoDS_Shape& part : parts) {
        each.push_back(count_parts(std::vector<TopoDS_Shape>{part}));
        add_counts(counts, each.back());
      }
      if (trace.on()) {
        char work[48];
        std::snprintf(work, sizeof work, " work=%.0f", exact_work(counts));
        trace.note(describe(counts) + work);
        trace.mark("count");
      }
      // Edges whose lines lie on each other in the view (mitcad#2871).
      overlaps = overlapping_edges(parts, frame);
      if (trace.on()) {
        trace.note("overlapping-pairs=" + std::to_string(overlaps.pairs) + (overlaps.slow() ? "+" : ""));
        trace.mark("overlaps");
      }
      quick = exact_is_slow(counts) || overlaps.slow();
      if (quick && mode.exact) {
        // The trace asks for the exact algorithm's lines (mitcad#5633).
        quick = false;
        trace.note("quick-path-off");
      }
    } else if (trace.on()) {
      trace.note(shape_counts(parts));
      trace.mark("count");
    }
    if (quick) {
      // The parts the exact algorithm can take on their own, apart from
      // those the quick path takes.
      const std::vector<bool> exact = exact_parts(parts, each, overlaps, frame);
      trace.mark("split");
      if (std::find(exact.begin(), exact.end(), true) != exact.end()) {
        DrawnView split = view;
        try {
          project_exact(picked(parts, exact, true), picked(indices, exact, true), projector, spec, split, trace);
          project_polygonal(picked(parts, exact, false), picked(indices, exact, false), projector, spec, split,
                            trace);
          split.polygonal = true;
          trace.note("result=split exact-parts=" +
                     std::to_string(std::count(exact.begin(), exact.end(), true)) +
                     " quick-parts=" + std::to_string(std::count(exact.begin(), exact.end(), false)));
          trace.finish();
          return split;
        } catch (const Standard_Failure&) {
          // All parts on the quick path below.
          trace.mark("failed");
          trace.note("split-failed");
        }
      }
    }
    if (spec.exact && !meshes && !quick) {
      DrawnView exact = view;
      try {
        project_exact(parts, indices, projector, spec, exact, trace);
        trace.note("result=exact");
        trace.finish();
        if (mode.compare) {
          trace_other(true, parts, indices, projector, spec);
        }
        if (mode.parts) {
          trace_parts(parts, indices, projector, spec);
        }
        return exact;
      } catch (const Standard_Failure&) {
        // The polygonal algorithm below.
        trace.mark("failed");
        trace.note("exact-failed");
      }
    }
    project_polygonal(parts, indices, projector, spec, view, trace);
    view.polygonal = true;
    trace.note(quick ? "result=quick" : "result=polygonal");
    trace.finish();
    if (mode.compare && !meshes) {
      trace_other(false, parts, indices, projector, spec);
    }
    if (mode.parts && !meshes) {
      trace_parts(parts, indices, projector, spec);
    }
    return view;
  });
  // A path's transitions draw no line across the cut (mitcad#3954), nor
  // across a cross-section's unhatched faces (mitcad#4032).
  section_path::drop_transition_lines(drawn, spec, unhatched);
  return drawn;
}

std::vector<DrawnCurve> fit_segments(const std::vector<std::array<Point2, 2>>& segments, double tolerance) {
  return fitted(segments, true, DrawnKind::Sharp, tolerance);
}

std::vector<RoundHole> round_holes(const Shape& shape) {
  return detail::run("round holes", [&] {
    std::vector<TopoDS_Shape> solids;
    for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
      solids.push_back(it.Current());
    }
    std::vector<RoundHole> holes;
    if (solids.empty()) {
      return holes;
    }
    for (const Axis& axis : hole_walls(shape)) {
      // The narrowest cylinders first: each is a drilled wall unless a
      // narrower one took it as its counterbore.
      std::vector<std::size_t> order(axis.walls.size());
      for (std::size_t i = 0; i < order.size(); ++i) {
        order[i] = i;
      }
      std::sort(order.begin(), order.end(), [&](std::size_t a, std::size_t b) {
        return axis.walls[a].radius_low < axis.walls[b].radius_low;
      });
      std::vector<bool> used(axis.walls.size(), false);
      for (const std::size_t i : order) {
        const Wall& drill = axis.walls[i];
        if (used[i] || drill.cone) {
          continue;
        }
        const Side low = side_of(axis, drill, false, used, solids);
        const Side high = side_of(axis, drill, true, used, solids);
        if (low.closed && high.closed) {
          continue; // a cavity inside the body
        }
        used[i] = true;
        // The side it opens to: the open one; of a hole open at both ends
        // the side of its counterbore or countersink, else the high end
        // (towards +Z, +Y or +X).
        bool from_high = !high.closed;
        if (!low.closed && !high.closed) {
          from_high = high.wider != nullptr || low.wider == nullptr;
        }
        const Side& open = from_high ? high : low;
        const Side& other = from_high ? low : high;
        RoundHole hole;
        const NameList& names = shape.face_names(drill.face);
        hole.face = names.empty() ? std::string() : names.front();
        hole.opening = axis.line.point(open.end);
        hole.direction = from_high ? axis.line.direction.Reversed() : axis.line.direction;
        hole.diameter = 2.0 * drill.radius_low;
        hole.through = !other.closed;
        const double bottom = from_high ? drill.low : drill.high;
        hole.depth = std::abs(open.end - bottom);
        if (open.wider != nullptr) {
          const Wall& wide = *open.wider;
          used[static_cast<std::size_t>(&wide - axis.walls.data())] = true;
          if (wide.cone) {
            hole.csink_diameter = 2.0 * std::max(wide.radius_low, wide.radius_high);
            hole.csink_angle = 2.0 * wide.half_angle;
          } else {
            hole.cbore_diameter = 2.0 * wide.radius_low;
            hole.cbore_depth = wide.high - wide.low;
          }
        }
        holes.push_back(hole);
      }
    }
    std::sort(holes.begin(), holes.end(), [](const RoundHole& a, const RoundHole& b) {
      const auto key = [](const RoundHole& h) {
        return std::array<long long, 4>{std::llround(h.opening.X() * 1e6), std::llround(h.opening.Y() * 1e6),
                                        std::llround(h.opening.Z() * 1e6), std::llround(h.diameter * 1e6)};
      };
      return key(a) < key(b);
    });
    return holes;
  });
}

namespace detail {

namespace {
std::atomic<bool>& true_outlines_switch() {
  static std::atomic<bool> on{true};
  return on;
}
} // namespace

bool polygonal_true_outlines() { return true_outlines_switch().load(); }

void set_polygonal_true_outlines(bool on) { true_outlines_switch().store(on); }

} // namespace detail

} // namespace mitcad::geometry
