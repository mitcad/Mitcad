// SPDX-License-Identifier: MIT
#include "mitcad/geometry/boolean.hpp"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <memory>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string>
#include <thread>
#include <utility>
#include <vector>

#include <BOPAlgo_Alerts.hxx>
#include <BOPAlgo_GlueEnum.hxx>
#include <Message_Alert.hxx>
#include <Message_Report.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepGProp_Face.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRepTools_Modification.hxx>
#include <BRepTools_Modifier.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_BoundSortBox.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <ElSLib.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_ElementarySurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom2d_Curve.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_HSequence.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_FreeBounds.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeFix_Face.hxx>
#include <Standard_DomainError.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_AlertWithShape.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>
#include <gp_XYZ.hxx>

#include "ball_contact.hpp"
#include "canonical.hpp"
#include "cut_away.hpp"
#include "face_join.hpp"
#include "far_features.hpp"
#include "history.hpp"
#include "invalid_result.hpp"
#include "local_boolean.hpp"
#include "measured_distance.hpp"
#include "moved_seams.hpp"
#include "mitcad/analysis/common.hpp"
#include "mitcad/geometry/contact.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/query.hpp"
#include "sphere_poles.hpp"
#include "sweep.hpp"
#include "union_groups.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// Edges the operation leaves inside faces of its result, bounding nothing:
// an edge of one operand lying on a face of the other (a sweep's edge along
// a bore's cylinder, which OCCT's fuse keeps in the merged face as an
// internal edge, mitcad#1371). Bodies stored in the files have none, and a
// later fillet over such a face gives self-intersecting wires. A face whose
// internal edges bound no face of the result loses them (BRepTools::
// RemoveInternals, in place: the face stays the same shape, so the history
// and the names hold); an internal edge that also bounds a face, where two
// bodies touch along a line, stays. The result is made of copies of the
// operands, so no operand changes. Returns how many faces lost some.
int remove_internal_edges(const TopoDS_Shape& result) {
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> bounding;
  std::vector<TopoDS_Shape>                              faces;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> seen;
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    bool internal = false;
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      if (e.Current().Orientation() == TopAbs_INTERNAL) {
        internal = true;
      } else if (e.Current().Orientation() != TopAbs_EXTERNAL) {
        bounding.Add(e.Current());
      }
    }
    if (internal && seen.Add(f.Current())) {
      faces.push_back(f.Current());
    }
  }
  int count = 0;
  for (TopoDS_Shape& face : faces) {
    bool bounds = false;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More() && !bounds; e.Next()) {
      bounds = e.Current().Orientation() == TopAbs_INTERNAL && bounding.Contains(e.Current());
    }
    if (!bounds) {
      BRepTools::RemoveInternals(face);
      ++count;
    }
  }
  return count;
}

// Two curves of an edge on one surface closer than this (in the surface's
// parameters) lie on each other (single_curve_seams).
constexpr double kSameCurve = 1.0e-7;

// (mitcad#3982) Edges of the result whose two curves on a face's surface
// lie on each other get one curve there. OCCT's merge after the operation
// (SimplifyResult, ShapeUpgrade_UnifySameDomain) leaves them: where a face
// on a periodic surface is bounded along its seam line from one side only
// (a web whose flat face is tangent to a tube's cylinder there, joined
// along it), the operation keeps the pieces of the seam line as edges with
// a curve at u = 0 and one at the period, which the face uses once; the
// merge joins the pieces into one edge and gives it the same curve twice, a
// seam of no width. OCCT then took the edge for the face's seam, and the
// face's sections with other faces were lost along it: every later cut of
// the tube removed nothing (the cut "does not cut into any participant
// body"), its section with a plane across it was empty. A seam whose curves
// lie a period apart stays. In place, as remove_internal_edges (the result
// is made of copies of the operands, so no operand changes). Returns how
// many edges changed.
//
// (mitcad#4417) An edge the face uses once (it bounds the face from one
// side only) but stores two curves on, a period apart, gets the one curve
// of its use: a cylinder or a drafted cylinder's cone cut flat along the
// line of its seam down to a step, the face's seam left below the step.
// The cut keeps the piece of the seam line above the step, which bounds the
// side from one side only, with both of the seam's curves. The checker
// passes that, but OCCT's rounding took the piece for a seam: a fillet of
// the edge between the top and the cut face, ending on the side at that
// piece, came out invalid at any radius (the cut of its end on the side a
// period away from the face's outline, the piece above it left as a face
// of its own). Where another face on the same surface uses the edge too,
// each face has one of the curves, and both stay.
//
// Not where the face has another edge at the same place (both ends and the
// middle within the edges' tolerances): such a pair is a seam split into two
// edges, one for each side, and the side the other edge bounds is still part
// of the face. And not where the two faces meet tangentially along the edge
// (their normals within a degree, a smooth edge): on the strips design of
// core.fillet_web_reported, bosses joined by a web whose arc sides run
// tangentially into the bosses' sides, the join leaves such edges (three,
// one at each boss), and with one curve each the rounding of the strips
// between the bosses went another way: one built where it was refused, one
// ran past the kernel's time limit instead of being refused within a few
// seconds with its places. The edge of mitcad#4417 is a sharp one (the cut
// face meets the side at a right angle). Such edges keep their two curves
// a period apart as the boolean made them.
//
// (mitcad#4024) A tangent edge used once whose two curves lie on each other
// is still a seam of no width (mitcad#3982) and gets one curve: the edge of
// mitcad#3982 is exactly such an edge (the web's flat face tangent to the
// tube's cylinder along its seam line), and leaving every tangent edge as
// the boolean made it brought the seam of no width back, so the cut through
// the tube below the arm removed nothing again.
struct SeamReport {
  int lone = 0;             // edges used once that got the one curve of their use
  int smooth = 0;           // edges used once left as they were: the faces tangent there
  int smooth_no_width = 0;  // tangent edges used once whose curves lie on each other: one curve
  std::string described;    // each edge used once, for MITCAD_BOOLEAN_TRACE
};
int single_curve_seams(const TopoDS_Shape& result, SeamReport& report);

// Whether MITCAD_BOOLEAN_TRACE is set (defined below).
bool tracing();

// The 3D ends and middle of an edge (single_curve_seams).
struct EdgePoints {
  gp_Pnt first;
  gp_Pnt middle;
  gp_Pnt last;
};

EdgePoints points_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  return {curve.Value(first), curve.Value(0.5 * (first + last)), curve.Value(last)};
}

// Whether `face` has an edge other than `edge` at the same place as it.
bool edge_alongside(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  EdgePoints here;
  try {
    OCC_CATCH_SIGNALS
    here = points_of(edge);
  } catch (const Standard_Failure&) {
    return true;
  }
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge other = TopoDS::Edge(e.Current());
    if (other.IsSame(edge) || BRep_Tool::Degenerated(other)) {
      continue;
    }
    const double within = BRep_Tool::Tolerance(edge) + BRep_Tool::Tolerance(other) + Precision::Confusion();
    EdgePoints there;
    try {
      OCC_CATCH_SIGNALS
      there = points_of(other);
    } catch (const Standard_Failure&) {
      continue;
    }
    const bool ends = (here.first.Distance(there.first) <= within && here.last.Distance(there.last) <= within) ||
                      (here.first.Distance(there.last) <= within && here.last.Distance(there.first) <= within);
    if (ends && here.middle.Distance(there.middle) <= within) {
      return true;
    }
  }
  return false;
}

// The unit normal of `face`'s surface at the middle of `edge` (its curve on
// the face as `edge` is oriented), and the point there; none where the
// edge has no curve on the face or the surface no normal there.
std::optional<std::pair<gp_Dir, gp_Pnt>> normal_at_middle(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  try {
    OCC_CATCH_SIGNALS
    double first = 0.0, last = 0.0;
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (curve.IsNull()) {
      return std::nullopt;
    }
    const gp_Pnt2d uv = curve->Value(0.5 * (first + last));
    const BRepAdaptor_Surface surface(face, false);
    gp_Pnt point;
    gp_Vec du, dv;
    surface.D1(uv.X(), uv.Y(), point, du, dv);
    const gp_Vec normal = du.Crossed(dv);
    if (normal.Magnitude() <= gp::Resolution()) {
      return std::nullopt;
    }
    return std::make_pair(gp_Dir(normal), point);
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

// The angle in degrees (0 to 90) between the surfaces of `face` and of the
// other faces that use `edge` at its middle, the largest one; none where it
// cannot be measured.
std::optional<double> angle_along(const TopoDS_Edge& edge, const TopoDS_Face& face,
                                  const NCollection_List<TopoDS_Shape>& faces) {
  const auto here = normal_at_middle(edge, face);
  if (!here) {
    return std::nullopt;
  }
  std::optional<double> largest;
  for (const TopoDS_Shape& other : faces) {
    if (other.IsSame(face)) {
      continue;
    }
    const auto there = normal_at_middle(edge, TopoDS::Face(other.Oriented(TopAbs_FORWARD)));
    if (!there) {
      return std::nullopt;
    }
    const double sine = std::min(1.0, gp_Vec(here->first).Crossed(gp_Vec(there->first)).Magnitude());
    const double degrees = std::asin(sine) * 57.29577951308232;
    largest = largest ? std::max(*largest, degrees) : degrees;
  }
  return largest;
}

int single_curve_seams(const TopoDS_Shape& result, SeamReport& report) {
  int count = 0;
  report = SeamReport();
  BRep_Builder builder;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(result, TopAbs_EDGE, TopAbs_FACE, faces_of);
  // Whether a face other than `face` on its surface uses `edge`.
  const auto shared_on_surface = [&](const TopoDS_Edge& edge, const TopoDS_Face& face) {
    const int index = faces_of.FindIndex(edge);
    if (index == 0) {
      return false;
    }
    TopLoc_Location location;
    const occ::handle<Geom_Surface>& surface = BRep_Tool::Surface(face, location);
    for (const TopoDS_Shape& other : faces_of(index)) {
      if (other.IsSame(face)) {
        continue;
      }
      TopLoc_Location other_location;
      const occ::handle<Geom_Surface>& other_surface = BRep_Tool::Surface(TopoDS::Face(other), other_location);
      if (other_surface == surface && other_location.IsEqual(location)) {
        return true;
      }
    }
    return false;
  };
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    if (!faces.Add(f.Current())) {
      continue;
    }
    const TopoDS_Face face = TopoDS::Face(f.Current().Oriented(TopAbs_FORWARD));
    // How often the face uses each edge, and the use of each one used once.
    NCollection_DataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> uses;
    NCollection_DataMap<TopoDS_Shape, TopoDS_Shape, TopTools_ShapeMapHasher> used_as;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      int* seen = uses.ChangeSeek(e.Current());
      if (seen != nullptr) {
        ++*seen;
      } else {
        uses.Bind(e.Current(), 1);
        used_as.Bind(e.Current(), e.Current());
      }
    }
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(e.Current().Oriented(TopAbs_FORWARD));
      if (!edges.Add(edge) || BRep_Tool::Degenerated(edge) || !BRep_Tool::IsClosed(edge, face)) {
        continue;
      }
      // Whether the edge's two curves on the face lie on each other (a seam
      // of no width, mitcad#3982).
      double first = 0.0, last = 0.0, other_first = 0.0, other_last = 0.0;
      const occ::handle<Geom2d_Curve> one = BRep_Tool::CurveOnSurface(edge, face, first, last);
      const occ::handle<Geom2d_Curve> other =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), face, other_first, other_last);
      bool no_width = !one.IsNull() && !other.IsNull();
      for (const double t : {0.0, 0.5, 1.0}) {
        if (!no_width) {
          break;
        }
        const double at = first + t * (last - first);
        no_width = one->Value(at).Distance(other->Value(at)) <= kSameCurve;
      }
      const TopoDS_Shape& use = used_as.Find(e.Current());
      if (uses.Find(e.Current()) == 1 &&
          (use.Orientation() == TopAbs_FORWARD || use.Orientation() == TopAbs_REVERSED) &&
          !shared_on_surface(edge, face) && !edge_alongside(edge, face)) {
        const int index = faces_of.FindIndex(edge);
        const std::optional<double> angle =
            index > 0 ? angle_along(TopoDS::Edge(use), face, faces_of(index)) : std::optional<double>();
        const bool smooth = !angle || *angle < 1.0;
        if (tracing()) {
          const auto middle = normal_at_middle(TopoDS::Edge(use), face);
          char line[240];
          std::snprintf(line, sizeof line, " [lone seam edge at (%.4f %.4f %.4f), surface %d, faces %d, %s %s]",
                        middle ? middle->second.X() : 0.0, middle ? middle->second.Y() : 0.0,
                        middle ? middle->second.Z() : 0.0, static_cast<int>(BRepAdaptor_Surface(face, false).GetType()),
                        index > 0 ? faces_of(index).Extent() : 0,
                        angle ? (std::to_string(*angle) + " degrees").c_str() : "angle unknown",
                        !smooth ? "one curve" : (no_width ? "no width, one curve" : "left"));
          report.described += line;
        }
        if (smooth) {
          // (mitcad#4024) A tangent edge keeps two curves a period apart,
          // but a seam of no width still gets one curve, below.
          if (!no_width) {
            ++report.smooth;
            continue;
          }
          ++report.smooth_no_width;
        } else {
          double own_first = 0.0, own_last = 0.0;
          const occ::handle<Geom2d_Curve> own =
              BRep_Tool::CurveOnSurface(TopoDS::Edge(use), face, own_first, own_last);
          if (own.IsNull()) {
            continue;
          }
          builder.UpdateEdge(edge, occ::down_cast<Geom2d_Curve>(own->Copy()), face, BRep_Tool::Tolerance(edge));
          builder.Range(edge, face, own_first, own_last);
          ++count;
          ++report.lone;
          continue;
        }
      }
      if (!no_width) {
        continue;
      }
      builder.UpdateEdge(edge, one, face, BRep_Tool::Tolerance(edge));
      builder.Range(edge, face, first, last);
      ++count;
    }
  }
  return count;
}

// Shapes closer than this touch.
constexpr double kContact = 1.0e-6;
// A tool this close to a body (and no closer than kContact) still joins it:
// the file's geometry carries a few nanometres of noise.
constexpr double kNearContact = 1.0e-5;

// The distance within which the touch measuring below (touches) counts shapes as
// touching: kContact, or a ContactScope's (kNearContact, or the distance
// shapes_touch_within asks about). Per thread: the
// import runs booleans of several definitions at once.
thread_local double t_contact = kContact;

class ContactScope {
public:
  explicit ContactScope(double contact) : m_before(t_contact) { t_contact = contact; }
  ~ContactScope() { t_contact = m_before; }
  ContactScope(const ContactScope&) = delete;
  ContactScope& operator=(const ContactScope&) = delete;

private:
  double m_before;
};

// Whether MITCAD_BOOLEAN_TRACE asks for a line per operation on standard
// error: the operands' face counts and the time of each phase (the copy,
// taking far features out, OCCT's boolean, the face merge, naming, the
// checker, putting the features back). It shows where a design's booleans
// spend their time (mitcad#247) without a profiler.
bool tracing() {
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

// Whether MITCAD_BOOLEAN_TRACE=steps asks for a "boolean-trace-step:" line
// at once as each phase of an operation ends and as the kernel's boolean
// enters each of its steps (mitcad#6179): a run stopped from outside, or
// one that does not return, then ends with the step it stood in.
bool tracing_steps() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_BOOLEAN_TRACE") != 0 || value == nullptr) {
      return false;
    }
    const bool steps = std::string(value) == "steps";
    std::free(value);
    return steps;
#else
    const char* value = std::getenv("MITCAD_BOOLEAN_TRACE");
    return value != nullptr && std::string(value) == "steps";
#endif
  }();
  return on;
}

// Whether an operation's phases are timed: for its line (tracing()), or
// with the import's trace (MITCAD_IMPORT_TRACE), which gets the line of an
// operation that a cancel or a time limit was to stop and that ran for
// kLongStopped or longer (mitcad#6179: the trace's cut of a design's final
// wall by the stored one ran 110 s although its limit was 4 s, and nothing
// said in which step).
bool timing_phases() {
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
  return on || tracing();
}

// A shape as BREP text on standard error, a line each, so that a failure an
// import's trace shows can be repeated in OCCT alone (mitcad#6282).
void trace_brep_text(const TopoDS_Shape& shape) {
  std::ostringstream brep;
  BRepTools::Write(shape, brep);
  std::istringstream lines(brep.str());
  for (std::string line; std::getline(lines, line);) {
    std::fprintf(stderr, "boolean-trace: brep| %s\n", line.c_str());
  }
}

// The operands of a boolean that widened its result's edges, as BREP text,
// where they are small; the first two such operations of a process.
void trace_widened_operands(const std::vector<TopoDS_Shape>& inputs) {
  if (!timing_phases()) {
    return;
  }
  int faces = 0;
  for (const TopoDS_Shape& input : inputs) {
    for (TopExp_Explorer face(input, TopAbs_FACE); face.More(); face.Next()) {
      ++faces;
    }
  }
  static std::atomic<int> written{0};
  if (faces > 100 || written.fetch_add(1) >= 2) {
    return;
  }
  for (std::size_t i = 0; i < inputs.size(); ++i) {
    std::fprintf(stderr, "boolean-trace: operand %zu of %zu of a boolean that widened its result's edges\n", i + 1,
                 inputs.size());
    trace_brep_text(inputs[i]);
  }
}

// Seconds: a stopped operation this long is told in the import's trace, and
// the steps of a kernel's boolean this long in its operation's line.
constexpr double kLongStopped = 1.0;

// The folder MITCAD_BOOLEAN_DUMP names, empty when it names none: each
// operation's operands and result are written there as BREP files, to run
// the same operation again in DRAW (mitcad#4015: a cut of an import's replay
// whose result changed with 1e-10 mm differences of its target).
std::string dump_folder() {
  static const std::string folder = [] {
    std::string named;
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_BOOLEAN_DUMP") == 0 && value != nullptr) {
      named = value;
      std::free(value);
    }
#else
    if (const char* value = std::getenv("MITCAD_BOOLEAN_DUMP")) {
      named = value;
    }
#endif
    return named;
  }();
  return folder;
}

// Writes `shape` as `<stamp>-<index>-<what>.brep` into dump_folder(): the
// stamp is the process's first dump's time, so that runs writing into one
// folder keep their files apart.
void dump_shape(int index, const std::string& what, const TopoDS_Shape& shape) {
  static const std::string stamp = std::to_string(
      std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::system_clock::now().time_since_epoch())
          .count());
  const std::string path = dump_folder() + "/boolean-" + stamp + "-" + std::to_string(index) + "-" + what + ".brep";
  const bool written = !shape.IsNull() && BRepTools::Write(shape, path.c_str());
  if (tracing()) {
    std::fprintf(stderr, "boolean-trace: %s %s\n", written ? "wrote" : "could not write", path.c_str());
  }
}

// The operands of an operation, dumped (dump_folder()); returns the
// operation's number for its result's dump, or -1 when nothing is dumped.
int dump_operands(const char* name, const std::vector<const Shape*>& targets, const Shape& tool) {
  if (dump_folder().empty()) {
    return -1;
  }
  static std::atomic<int> count{0};
  const int index = ++count;
  for (std::size_t i = 0; i < targets.size(); ++i) {
    dump_shape(index, std::string(name) + "-target" + std::to_string(i), targets[i]->occt());
  }
  dump_shape(index, std::string(name) + "-tool", tool.occt());
  // (mitcad#5717) All of them in one compound too, the tool last: a file
  // of its own each shares nothing with the others, while the operands
  // often share curves and surfaces (an extrusion of a body's face), and
  // a join of such operands can come out otherwise than one of separate
  // copies.
  BRep_Builder builder;
  TopoDS_Compound together;
  builder.MakeCompound(together);
  for (const Shape* target : targets) {
    builder.Add(together, target->occt());
  }
  builder.Add(together, tool.occt());
  dump_shape(index, std::string(name) + "-operands", together);
  return index;
}

// The phases of one operation, traced when it ends (timing_phases()). The
// first phase that ended with a cancel asked for says so: a long phase
// after it, or that one itself, is one that ran on past the cancel.
class PhaseTrace {
public:
  explicit PhaseTrace(std::string what)
      : m_what(std::move(what)), m_start(std::chrono::steady_clock::now()), m_last(m_start) {
    step("begun");
  }
  void mark(const char* phase) {
    if (!timing_phases()) {
      return;
    }
    const auto now = std::chrono::steady_clock::now();
    m_line += " " + std::string(phase) + "=" +
              std::to_string(std::chrono::duration<double>(now - m_last).count());
    m_last = now;
    if (!m_cancelled && cancel_requested()) {
      m_cancelled = true;
      m_line += " (cancel asked for by then)";
    }
    step(std::string(phase) + " ended");
  }
  void note(const std::string& text) {
    if (timing_phases()) {
      m_line += " " + text;
    }
  }
  // `words` at once, with the seconds since the operation began
  // (tracing_steps()).
  void step(const std::string& words) const {
    if (tracing_steps()) {
      std::fprintf(stderr, "boolean-trace-step: %s: %s, %.3f s after it began\n", m_what.c_str(), words.c_str(),
                   seconds());
      std::fflush(stderr);
    }
  }
  ~PhaseTrace() {
    if (!timing_phases()) {
      return;
    }
    mark("rest");
    const double total = seconds();
    if (tracing() || (m_cancelled && total >= kLongStopped)) {
      std::fprintf(stderr, "boolean-trace: %s total=%f%s\n", m_what.c_str(), total, m_line.c_str());
    }
  }
  PhaseTrace(const PhaseTrace&) = delete;
  PhaseTrace& operator=(const PhaseTrace&) = delete;

private:
  double seconds() const {
    return std::chrono::duration<double>(std::chrono::steady_clock::now() - m_start).count();
  }

  bool m_cancelled = false;
  std::string m_what;
  std::string m_line;
  std::chrono::steady_clock::time_point m_start;
  std::chrono::steady_clock::time_point m_last;
};

const char* operation_name(BooleanOp op) {
  switch (op) {
  case BooleanOp::Join:
    return "join";
  case BooleanOp::Cut:
    return "cut";
  case BooleanOp::Intersect:
    return "intersect";
  }
  return "boolean";
}

// (mitcad#5717) Where the vertex of `shape` with the largest tolerance
// lies, and how many edges meet there, for a trace note: a stretched
// vertex (detail::stretched_vertex) is then found on the bodies.
std::string widest_vertex_note(const TopoDS_Shape& shape) {
  TopoDS_Vertex widest;
  double largest = -1.0;
  for (TopExp_Explorer it(shape, TopAbs_VERTEX); it.More(); it.Next()) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(it.Current());
    const double tolerance = BRep_Tool::Tolerance(vertex);
    if (tolerance > largest) {
      largest = tolerance;
      widest = vertex;
    }
  }
  if (widest.IsNull()) {
    return "no vertex";
  }
  int edges = 0;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    for (TopExp_Explorer v(it.Current(), TopAbs_VERTEX); v.More(); v.Next()) {
      if (v.Current().IsSame(widest)) {
        ++edges;
        break;
      }
    }
  }
  const gp_Pnt at = BRep_Tool::Pnt(widest);
  char text[160];
  std::snprintf(text, sizeof(text), "widest-vertex=(%.4f,%.4f,%.4f) tolerance=%.6g edge-uses=%d", at.X(), at.Y(),
                at.Z(), largest, edges);
  return text;
}

Bnd_Box box_of(const Shape& shape) {
  Bnd_Box box;
  BRepBndLib::Add(shape.occt(), box);
  return box;
}

// The tight box of the shape's geometry, without its triangulations and
// tolerances (lost_reach's second look).
Bnd_Box tight_box_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  return box;
}

// Whether the box `inner` reaches past the box `outer` by more than
// `slack` on a side.
bool reaches_past(const Bnd_Box& inner, const Bnd_Box& outer, double slack) {
  if (inner.IsVoid()) {
    return false;
  }
  if (outer.IsVoid()) {
    return true;
  }
  double a[6];
  double b[6];
  inner.Get(a[0], a[1], a[2], a[3], a[4], a[5]);
  outer.Get(b[0], b[1], b[2], b[3], b[4], b[5]);
  for (int k = 0; k < 3; ++k) {
    if (a[k] < b[k] - slack || a[k + 3] > b[k + 3] + slack) {
      return true;
    }
  }
  return false;
}

// How far a body may reach past the union that joins it before the union
// is taken to have left part of it out (mm, mitcad#2384): far above the
// noise of tight boxes and of a caller's fuzzy join, far below a lost arm.
constexpr double kReachSlack = 1.0e-2;

// Above this edge count, a planar trim witness is cheaper than measuring
// every face/face distance near the tool (notably caps with many holes).
constexpr int kPlanarEdges = 64;

// A shape's faces with their boxes (enlarged by kContact).
struct FaceBoxes {
  double contactTolerance = t_contact;
  std::vector<std::pair<TopoDS_Shape, Bnd_Box>> faces;
  // The edges of each face (as its wires use them).
  std::vector<int> edges;
  std::vector<std::pair<std::size_t, gp_Pln>> planes;

  explicit FaceBoxes(const TopoDS_Shape& shape, bool use_triangulation = true) {
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
      Bnd_Box box;
      BRepBndLib::Add(it.Current(), box, use_triangulation);
      box.Enlarge(t_contact);
      faces.emplace_back(it.Current(), box);
      int count = 0;
      for (TopExp_Explorer edge(it.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
        ++count;
      }
      edges.push_back(count);
      if (!use_triangulation && count >= kPlanarEdges) {
        const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()), false);
        if (surface.GetType() == GeomAbs_Plane) {
          planes.emplace_back(faces.size() - 1, surface.Plane());
        }
      }
    }
  }

  // The edges of the marked faces.
  int edges_of(const std::vector<bool>& marks) const {
    int count = 0;
    for (std::size_t i = 0; i < faces.size(); ++i) {
      count += marks[i] ? edges[i] : 0;
    }
    return count;
  }

  // The faces (of those marked in `among`, else of all) that come within
  // kContact of a box.
  std::vector<bool> near(const Bnd_Box& box, const std::vector<bool>& among = {}) const {
    std::vector<bool> marks(faces.size(), false);
    for (std::size_t i = 0; i < faces.size(); ++i) {
      marks[i] = (among.empty() || among[i]) && !faces[i].second.IsOut(box);
    }
    return marks;
  }

  // The marked faces as a compound.
  TopoDS_Shape compound(const std::vector<bool>& marks) const {
    BRep_Builder builder;
    TopoDS_Compound found;
    builder.MakeCompound(found);
    for (std::size_t i = 0; i < faces.size(); ++i) {
      if (marks[i]) {
        builder.Add(found, faces[i].first);
      }
    }
    return found;
  }
};

std::shared_ptr<const FaceBoxes> contact_faces(const Shape& shape) {
  auto faces = std::static_pointer_cast<const FaceBoxes>(shape.kept_contact_faces());
  if (!faces || faces->contactTolerance != t_contact) {
    // Geometry-only bounds stay conservative when preview/display mesh
    // quality changes. No mutable triangulation is retained by this index.
    faces = std::make_shared<const FaceBoxes>(shape.occt(), false);
    shape.keep_contact_faces(faces);
  }
  return faces;
}

bool any_marked(const std::vector<bool>& marks) {
  return std::find(marks.begin(), marks.end(), true) != marks.end();
}

// Whether two shapes come within `limit` of each other (true when that
// cannot be measured). They are measured together with two vertices a
// little more than `limit` apart, far from both: OCCT's distance measures
// only the pairs of vertices, edges and faces whose boxes are nearer than
// the nearest pair found so far, and its first pairs are vertices, so the
// edges and faces whose boxes are farther apart than `limit` are left out
// (they were measured curve to curve while the shapes' vertices were far
// apart, seconds for the faces of a large body near a tool).
bool within(const TopoDS_Shape& a, const TopoDS_Shape& b, double limit) {
  Bnd_Box box;
  BRepBndLib::Add(a, box);
  BRepBndLib::Add(b, box);
  if (box.IsVoid()) {
    return true;
  }
  const gp_Pnt high = box.CornerMax();
  const double away = box.CornerMin().Distance(high) + limit + 1.0;
  const gp_Pnt start(high.X() + away, high.Y() + away, high.Z() + away);
  const gp_Pnt end(start.X() + limit + t_contact, start.Y(), start.Z());
  BRep_Builder builder;
  TopoDS_Compound with_a;
  builder.MakeCompound(with_a);
  builder.Add(with_a, a);
  builder.Add(with_a, BRepBuilderAPI_MakeVertex(start).Vertex());
  TopoDS_Compound with_b;
  builder.MakeCompound(with_b);
  builder.Add(with_b, b);
  builder.Add(with_b, BRepBuilderAPI_MakeVertex(end).Vertex());
  detail::Interrupt interrupt;
  BRepExtrema_DistShapeShape measure(with_a, with_b, Extrema_ExtFlag_MINMAX, Extrema_ExtAlgo_Grad,
                                     interrupt.range());
  throw_if_cancelled();
  return !measure.IsDone() || measure.Value() <= limit;
}

// Whether something inside `box` may come within kContact of `faces`: not
// when the faces are farther from the box's centre than half its diagonal
// and kContact. The distance of a point is quick to measure, that of two
// sets of faces is not (curve-to-curve distances between all their
// edges): measuring every copy of a 90-copy pattern against the faces
// near it took over a minute, though most were millimetres away.
bool may_reach(const Bnd_Box& box, const TopoDS_Shape& faces) {
  const gp_Pnt low = box.CornerMin();
  const gp_Pnt high = box.CornerMax();
  const gp_Pnt centre((low.XYZ() + high.XYZ()) / 2.0);
  return within(BRepBuilderAPI_MakeVertex(centre).Vertex(), faces,
                low.Distance(high) / 2.0 + t_contact);
}

// The faces of `from` (of those marked in `among`) that may come within
// kContact of faces of `to` (of those marked in `to_among`): faces of `to`
// are near their box, and may_reach does not rule them out.
std::vector<bool> reaching(const FaceBoxes& from, const std::vector<bool>& among,
                           const FaceBoxes& to, const std::vector<bool>& to_among) {
  std::vector<bool> kept(from.faces.size(), false);
  for (std::size_t i = 0; i < from.faces.size(); ++i) {
    if (!among[i]) {
      continue;
    }
    const Bnd_Box& box = from.faces[i].second;
    const std::vector<bool> near = to.near(box, to_among);
    kept[i] = any_marked(near) && may_reach(box, to.compound(near));
  }
  return kept;
}

// Whether faces of `part` come within kContact of faces of `a`. Only the
// faces of each that may reach the other's are measured (reaching: the
// faces of a large body are mostly small, those of a tool often not).
bool faces_touch(const FaceBoxes& a, const TopoDS_Shape& part, const Bnd_Box& part_box,
                 const Bnd_Box& box_a) {
  const std::vector<bool> near_a = a.near(part_box);
  if (!any_marked(near_a) || !may_reach(part_box, a.compound(near_a))) {
    return false;
  }
  const FaceBoxes faces(part);
  const std::vector<bool> kept = reaching(faces, faces.near(box_a), a, near_a);
  if (!any_marked(kept)) {
    return false;
  }
  const std::vector<bool> kept_a = reaching(a, near_a, faces, kept);
  if (!any_marked(kept_a)) {
    return false;
  }
  return within(a.compound(kept_a), faces.compound(kept), t_contact);
}

// A point of a shape (its first vertex), if it has one.
std::optional<gp_Pnt> some_point(const TopoDS_Shape& shape) {
  TopExp_Explorer vertex(shape, TopAbs_VERTEX);
  if (!vertex.More()) {
    return std::nullopt;
  }
  return BRep_Tool::Pnt(TopoDS::Vertex(vertex.Current()));
}

// Classifies points against the solids of a shape (each classifier set up
// once: on a large body that is the costly part).
class Inside {
public:
  explicit Inside(const TopoDS_Shape& shape) : m_shape(shape) {}

  bool operator()(const gp_Pnt& point) { return state(point) == TopAbs_IN; }

  // IN when the point is inside a solid, else ON when it is on the boundary
  // of one (within kContact, or within the tolerance of a vertex or edge
  // there), else OUT.
  TopAbs_State state(const gp_Pnt& point) {
    if (m_classifiers.empty()) {
      for (TopExp_Explorer solid(m_shape, TopAbs_SOLID); solid.More(); solid.Next()) {
        m_classifiers.push_back(std::make_unique<BRepClass3d_SolidClassifier>(solid.Current()));
      }
    }
    TopAbs_State found = TopAbs_OUT;
    for (const auto& classifier : m_classifiers) {
      classifier->Perform(point, t_contact);
      if (classifier->State() == TopAbs_IN) {
        return TopAbs_IN;
      }
      if (classifier->State() == TopAbs_ON) {
        found = TopAbs_ON;
      }
    }
    return found;
  }

private:
  TopoDS_Shape m_shape;
  std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>> m_classifiers;
};

// Vertices of a tool part tried by vertex_touches.
constexpr int kProbedVertices = 32;
// Edges of the faces near a tool part from which its vertices are tried
// first (vertex_touches): below it measuring faces is as quick.
constexpr int kManyEdges = 1000;
// A planar face with many hole wires makes a face/face distance costly.
// A few tool vertices can instead prove contact by a plane distance and
// OCCT's trim classification; a miss proves nothing and keeps the fallback.
constexpr int kPlanarVertices = 4;

bool planar_vertex_touches(const TopoDS_Shape& part, const Bnd_Box& box_a, const FaceBoxes& faces_a) {
  if (faces_a.planes.empty()) { return false; }
  ShapeMap seen;
  int probed = 0;
  for (TopExp_Explorer vertex(part, TopAbs_VERTEX); vertex.More() && probed < kPlanarVertices; vertex.Next()) {
    const int before = seen.Extent();
    if (seen.Add(vertex.Current()) <= before) { continue; }
    ++probed;
    const gp_Pnt point = BRep_Tool::Pnt(TopoDS::Vertex(vertex.Current()));
    if (box_a.IsOut(point)) { continue; }
    for (const auto& [index, plane] : faces_a.planes) {
      const auto& candidate = faces_a.faces[index];
      if (candidate.second.IsOut(point)) { continue; }
      const TopoDS_Face& face = TopoDS::Face(candidate.first);
      if (plane.Distance(point) > t_contact) { continue; }
      double u = 0, v = 0;
      ElSLib::Parameters(plane, point, u, v);
      const BRepClass_FaceClassifier classification(face, gp_Pnt2d(u, v), Precision::PConfusion());
      // Strictly inside the trim: a point near an edge/vertex with a larger
      // stored tolerance is left to the existing exact distance check.
      if (classification.State() == TopAbs_IN) { return true; }
    }
  }
  return false;
}

// Whether a vertex of `part` shows that it touches the shape `a` (its
// classifier `inside_a`, its faces `faces_a`): a vertex inside a solid of
// it, or on its boundary within kContact (measured: the classifier also
// says ON within the tolerances of the shape's vertices and edges). Either
// means the distance faces_touch measures is within kContact, or the part
// lies inside `a`, so touches gives true without measuring faces: on a
// body with thousands of faces (a plate with a large pattern of holes),
// whose large faces come near every face of a tool, measuring took
// minutes. False says nothing. Only the first kProbedVertices vertices in
// `a`'s box are tried.
bool vertex_touches(const TopoDS_Shape& part, const Bnd_Box& box_a, Inside& inside_a,
                    const FaceBoxes& faces_a) {
  ShapeMap seen;
  int probed = 0;
  for (TopExp_Explorer it(part, TopAbs_VERTEX); it.More() && probed < kProbedVertices; it.Next()) {
    const int before = seen.Extent();
    if (seen.Add(it.Current()) <= before) {
      continue;
    }
    const gp_Pnt point = BRep_Tool::Pnt(TopoDS::Vertex(it.Current()));
    if (box_a.IsOut(point)) {
      continue;
    }
    ++probed;
    const TopAbs_State state = inside_a.state(point);
    if (state == TopAbs_IN) {
      return true;
    }
    if (state == TopAbs_ON) {
      Bnd_Box around;
      around.Add(point);
      around.Enlarge(t_contact);
      const std::vector<bool> near = faces_a.near(around);
      if (any_marked(near) && within(it.Current(), faces_a.compound(near), t_contact)) {
        return true;
      }
    }
  }
  return false;
}

// Whether the shapes touch or overlap: a solid inside the other counts.
// Each solid of `b` (a tool may be many copies) is measured against only
// the faces of `a` near it (faces_touch): the distance of a large body to
// a pattern's tool as a whole took over a minute. When those faces have
// kManyEdges edges or more, the solid's vertices are tried first
// (vertex_touches).
bool touches(const Shape& a, const Shape& b) {
  Bnd_Box box_a = box_of(a);
  box_a.Enlarge(t_contact);
  std::shared_ptr<const FaceBoxes> faces_a;
  Inside inside_a(a.occt());
  std::vector<TopoDS_Shape> parts;
  for (TopExp_Explorer solid(b.occt(), TopAbs_SOLID); solid.More(); solid.Next()) {
    parts.push_back(solid.Current());
  }
  if (parts.empty()) {
    parts.push_back(b.occt());
  }
  for (const TopoDS_Shape& part : parts) {
    Bnd_Box box;
    BRepBndLib::Add(part, box);
    box.Enlarge(t_contact);
    if (box.IsOut(box_a)) {
      continue;
    }
    if (!faces_a) {
      faces_a = contact_faces(a);
    }
    const bool crowded = faces_a->edges_of(faces_a->near(box)) >= kManyEdges;
    if (planar_vertex_touches(part, box_a, *faces_a) ||
        (crowded && vertex_touches(part, box_a, inside_a, *faces_a)) ||
        faces_touch(*faces_a, part, box, box_a)) {
      return true;
    }
    // Apart at their boundaries: one inside the other, or apart.
    const std::optional<gp_Pnt> in_part = some_point(part);
    if (in_part && !box_a.IsOut(*in_part) && inside_a(*in_part)) {
      return true;
    }
    const std::optional<gp_Pnt> in_a = some_point(a.occt());
    if (in_a && !box.IsOut(*in_a) && Inside(part)(*in_a)) {
      return true;
    }
  }
  return false;
}

// Points overlaps tries on the faces of a shape: a grid of kOverlapGrid by
// kOverlapGrid over each face's parameters, of at most kOverlapPoints
// points that lie on faces in the other shape's box (each is classified
// against that shape, which on a large body is the costly part).
constexpr int kOverlapGrid = 5;
constexpr std::size_t kOverlapPoints = 256;

// Points inside the other shape that overlaps measures (two distances to
// a shape's faces each) before it gives up on one direction.
constexpr int kOverlapProbes = 8;

// The most workers that classify overlaps' points side by side, each with
// a classifier of its own (mitcad#5043), and how many points each takes of
// a chunk: points classified past the last probe cost time and change
// nothing.
constexpr int kOverlapWorkers = 8;
constexpr std::size_t kOverlapChunk = 4;

// The volume of a ball of radius 1 (4 pi / 3).
constexpr double kBallVolume = 4.18879020478639098462;

// The faces of a shape as a compound: what a point's distance to the
// shape's boundary is measured to (to a solid, OCCT's distance of a point
// inside it is 0).
TopoDS_Compound faces_of(const TopoDS_Shape& shape) {
  BRep_Builder builder;
  TopoDS_Compound faces;
  builder.MakeCompound(faces);
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    builder.Add(faces, it.Current());
  }
  return faces;
}

// The distance of a point to `faces`; 0 when it cannot be measured.
double distance_to(const gp_Pnt& point, detail::DistanceTo& faces) {
  detail::Interrupt interrupt;
  const BRepExtrema_DistShapeShape& measure = faces.measure(point, interrupt.range());
  throw_if_cancelled();
  return measure.IsDone() && measure.NbSolution() > 0 ? measure.Value() : 0.0;
}

double distance_to(const gp_Pnt& point, const TopoDS_Shape& faces) {
  detail::DistanceTo to_faces(faces, Extrema_ExtFlag_MIN);
  return distance_to(point, to_faces);
}

// (mitcad#4589) The part of a face's parameter range [u1, u2] x [v1, v2]
// whose points may lie in `box`, the range narrowed to it where the
// surface's parameters are distances along fixed directions: both on a
// plane (the box's corners projected on its X and Y directions bound the
// part of the plane in the box), the one along the axis on a cylinder.
// Other surfaces keep their whole range. False where nothing of the range
// is left. The grid of common_ball then lies where the other shape can be:
// over a whole face, its 5 x 5 points stepped past a common volume much
// smaller than the face (a cutter 2 mm across crossing a slab 2 mm thick
// 600 mm along its 1000 mm sides showed no point inside the other, though
// they hold 8 mm3 in common), and an overlap the kernel's cut missed was
// taken for a cut that removes no material.
bool narrowed_to(const TopoDS_Face& face, const Bnd_Box& box, double& u1, double& u2, double& v1, double& v2) {
  if (box.IsVoid()) {
    return false;
  }
  double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  const gp_Pnt corners[8] = {gp_Pnt(xmin, ymin, zmin), gp_Pnt(xmax, ymin, zmin), gp_Pnt(xmin, ymax, zmin),
                             gp_Pnt(xmax, ymax, zmin), gp_Pnt(xmin, ymin, zmax), gp_Pnt(xmax, ymin, zmax),
                             gp_Pnt(xmin, ymax, zmax), gp_Pnt(xmax, ymax, zmax)};
  // The range of the corners' distances from `origin` along `along`.
  const auto spread = [&corners](const gp_Pnt& origin, const gp_Dir& along, double& first, double& last) {
    first = Precision::Infinite();
    last = -Precision::Infinite();
    for (const gp_Pnt& corner : corners) {
      const double at = gp_Vec(origin, corner).Dot(gp_Vec(along));
      first = std::min(first, at);
      last = std::max(last, at);
    }
  };
  const BRepAdaptor_Surface surface(face, false);
  double low = 0.0;
  double high = 0.0;
  switch (surface.GetType()) {
  case GeomAbs_Plane: {
    // ElSLib::PlaneParameters: u along the plane's X, v along its Y.
    const gp_Ax3 frame = surface.Plane().Position();
    spread(frame.Location(), frame.XDirection(), low, high);
    u1 = std::max(u1, low);
    u2 = std::min(u2, high);
    spread(frame.Location(), frame.YDirection(), low, high);
    v1 = std::max(v1, low);
    v2 = std::min(v2, high);
    return u1 <= u2 && v1 <= v2;
  }
  case GeomAbs_Cylinder: {
    // ElSLib::CylinderParameters: v along the axis.
    const gp_Ax3 frame = surface.Cylinder().Position();
    spread(frame.Location(), frame.Direction(), low, high);
    v1 = std::max(v1, low);
    v2 = std::min(v2, high);
    return v1 <= v2;
  }
  default:
    return true;
  }
}

// Whether `from` and `into` hold more than `least` (mm3) of material in
// common, shown by a ball inside both: a point p of a face of `from` lies
// inside `into` (`into_inside`), d from its faces; q, d/2 inside `from`
// along the face's inward normal, lies inside `from` (`from_inside`), t
// from its faces. The ball about q of radius min(d/2, t) lies inside both
// (q is at least d/2 from the faces of `into`), and its volume is a lower
// bound of what they have in common. The points are taken on a grid over
// the part of each face's parameters that may lie in the box of `into`
// (narrowed_to, mitcad#4589), those inside the face's boundary; at most
// kOverlapProbes of those inside `into` are measured. A tool dipping a
// micrometre into a face holds less than the billionth of the body in
// common with it and shows no such ball (its cut, where the kernel makes
// it, is a change all the same: target_changed).
bool common_ball(const TopoDS_Shape& from, Inside& from_inside, const TopoDS_Shape& into,
                 const Bnd_Box& into_box, Inside& into_inside, double least) {
  // The points tried, in order: on the grids of the faces of `from`, in the
  // box of `into`, inside the face's boundary; at most kOverlapPoints.
  struct Tried {
    gp_Pnt point;
    gp_Vec outward;
  };
  std::vector<Tried> points;
  // An error in finding them is thrown where the points taken one after
  // another would have come to it.
  std::exception_ptr unfound;
  try {
    for (TopExp_Explorer it(from, TopAbs_FACE); it.More() && points.size() < kOverlapPoints; it.Next()) {
      const TopoDS_Face face = TopoDS::Face(it.Current());
      Bnd_Box face_box;
      BRepBndLib::Add(face, face_box, false);
      if (face_box.IsOut(into_box)) {
        continue;
      }
      double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
      BRepTools::UVBounds(face, u1, u2, v1, v2);
      if (!narrowed_to(face, into_box, u1, u2, v1, v2)) {
        continue;
      }
      BRepGProp_Face normals(face);
      for (int i = 0; i < kOverlapGrid && points.size() < kOverlapPoints; ++i) {
        for (int j = 0; j < kOverlapGrid && points.size() < kOverlapPoints; ++j) {
          const double u = u1 + (u2 - u1) * (i + 0.5) / kOverlapGrid;
          const double v = v1 + (v2 - v1) * (j + 0.5) / kOverlapGrid;
          gp_Pnt point;
          gp_Vec outward;
          normals.Normal(u, v, point, outward);
          if (into_box.IsOut(point)) {
            continue;
          }
          const BRepClass_FaceClassifier on_face(face, gp_Pnt2d(u, v), Precision::PConfusion());
          if (on_face.State() != TopAbs_IN) {
            continue;
          }
          points.push_back({point, outward});
        }
      }
    }
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    unfound = std::current_exception();
  }
  // Where each point lies in `into`, worked out side by side a chunk of
  // points at a time (mitcad#5043: the overlap check of a pattern's three
  // copies, an emboss with its rounding, on a vase whose faces are a
  // revolved spline, its offset and a rounding, took about 40 seconds at
  // each glued join, about three quarters of a script round trip's time), each
  // worker with a classifier of its own (the first with `into_inside`) and
  // the caller's contact distance, and read in the points' order: the
  // probes, the result and an error where classifying a point failed are
  // those of the points taken one after another. A pole of a face has no
  // normal: its point is not classified.
  const std::size_t count = points.size();
  const std::size_t workers = std::min(
      count, static_cast<std::size_t>(std::clamp(static_cast<int>(std::thread::hardware_concurrency()), 1,
                                                 kOverlapWorkers)));
  std::vector<TopAbs_State> states(count, TopAbs_UNKNOWN);
  std::vector<std::exception_ptr> errors(count);
  std::vector<std::unique_ptr<Inside>> own(workers);
  const auto classify = [&](Inside& inside, std::size_t k) {
    if (points[k].outward.Magnitude() <= 1.0e-12) {
      return;
    }
    try {
      states[k] = inside.state(points[k].point);
    } catch (...) {
      errors[k] = std::current_exception();
    }
  };
  std::size_t classified = 0;
  int probes = 0;
  std::optional<detail::DistanceTo> from_faces;
  std::optional<detail::DistanceTo> into_faces;
  for (std::size_t k = 0; k < count && probes < kOverlapProbes; ++k) {
    if (k == classified) {
      if (workers < 2) {
        classify(into_inside, k);
        classified = k + 1;
      } else {
        const std::size_t first = classified;
        const std::size_t last = std::min(count, first + workers * kOverlapChunk);
        // (The contact distance the classifiers take is this thread's.)
        const double contact = t_contact;
        detail::parallel_jobs(workers, [&](std::size_t w) {
          const ContactScope scope(contact);
          if (w > 0 && !own[w]) {
            own[w] = std::make_unique<Inside>(into);
          }
          Inside& inside = w == 0 ? into_inside : *own[w];
          for (std::size_t q = first + w; q < last; q += workers) {
            classify(inside, q);
          }
        });
        classified = last;
      }
    }
    const Tried& tried = points[k];
    const double length = tried.outward.Magnitude();
    if (length <= 1.0e-12) {
      continue; // (a pole of the face has no normal)
    }
    if (errors[k]) {
      std::rethrow_exception(errors[k]);
    }
    if (states[k] != TopAbs_IN) {
      continue;
    }
    ++probes;
    if (!into_faces) {
      into_faces.emplace(faces_of(into), Extrema_ExtFlag_MIN);
    }
    const double half = 0.5 * distance_to(tried.point, *into_faces);
    const gp_Pnt centre = tried.point.Translated(tried.outward * (-half / length));
    if (half <= 0.0 || from_inside.state(centre) != TopAbs_IN) {
      continue;
    }
    if (!from_faces) {
      from_faces.emplace(faces_of(from), Extrema_ExtFlag_MIN);
    }
    const double radius = std::min(half, distance_to(centre, *from_faces));
    if (kBallVolume * radius * radius * radius > least) {
      return true;
    }
  }
  if (unfound && probes < kOverlapProbes) {
    std::rethrow_exception(unfound);
  }
  return false;
}

// Whether the shape has a solid (not a sheet or a set of faces only).
bool has_solid(const Shape& shape) { return TopExp_Explorer(shape.occt(), TopAbs_SOLID).More(); }

// (mitcad#2860) Whether the target and the tool hold material in common,
// more than the billionth of the target's box: a ball inside both
// (common_ball), from a
// point of the tool's faces inside the target or of the target's inside
// the tool. True proves it; false says only that no point tried showed it.
// Shapes that only touch (a face on a face, an edge on a face), or overlap
// by less than that, do not.
bool overlaps(const Shape& target, const Shape& tool) {
  const Bnd_Box target_box = box_of(target);
  const Bnd_Box tool_box = box_of(tool);
  if (target_box.IsVoid() || tool_box.IsVoid() || target_box.IsOut(tool_box)) {
    return false;
  }
  double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
  target_box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  const double least = 1.0e-9 * std::max(1.0, (xmax - xmin) * (ymax - ymin) * (zmax - zmin));
  Inside inside_target(target.occt());
  Inside inside_tool(tool.occt());
  return common_ball(tool.occt(), inside_tool, target.occt(), target_box, inside_target, least) ||
         common_ball(target.occt(), inside_target, tool.occt(), tool_box, inside_tool, least);
}

// Whether `point` lies inside a solid of the classifiers' tool or within
// `reach` of its boundary, `tool_faces` (to faces_of the tool). (mitcad#5505)
// The classifier's tolerance does not make every point that near the
// boundary ON: six vertices of a stored body at its tapped bores' rims,
// 0.00014 mm outside the replay's body (the stored bores 0.0001 mm wider),
// came out OUT with a tolerance of 0.01 mm, and a cut that rightly left
// nothing of the stored body was refused as a loss of its faces. A point
// the classifiers put outside is measured to the tool's faces; one that
// cannot be measured is not within reach.
bool within_reach(std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>>& tool_solids,
                  detail::DistanceTo& tool_faces, const gp_Pnt& point, double reach) {
  for (const auto& classifier : tool_solids) {
    classifier->Perform(point, reach);
    if (classifier->State() == TopAbs_IN || classifier->State() == TopAbs_ON) {
      return true;
    }
  }
  detail::Interrupt interrupt;
  const BRepExtrema_DistShapeShape& measure = tool_faces.measure(point, interrupt.range());
  throw_if_cancelled();
  return measure.IsDone() && measure.NbSolution() > 0 && measure.Value() <= reach;
}

// The middle of a face's parameter box, where it lies in the face.
std::optional<gp_Pnt> face_middle(const TopoDS_Face& face) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const gp_Pnt2d middle((u0 + u1) / 2.0, (v0 + v1) / 2.0);
  if (BRepTopAdaptor_FClass2d(face, Precision::PConfusion()).Perform(middle) != TopAbs_IN) {
    return std::nullopt;
  }
  return BRepAdaptor_Surface(face).Value(middle.X(), middle.Y());
}

} // namespace

// (mitcad#2979) A cut that leaves nothing of a target that does not lie
// within its tool lost the target's faces (a notch 0.48 mm across at the
// point where a periodic spline plate's side closes, 0.00002 mm clear of
// that seam: no piece of the 160562 mm3 plate was left, and the 0.09 mm3
// tool was taken for one that swallows it). The volumes alone allowed only
// the integrals' noise (1e-6 of the larger of 1 and the tool's volume):
// the trace's cut of an imported design's final body stored in the file by
// the replay's (mitcad#5280), bodies within 0.0007 mm of each other, the
// file's 3753.0638 mm3 and the replay's 3753.0592 mm3 (1.24e-6 more), left
// nothing, rightly, and was refused as a loss of the body's faces. The
// target may now hold more than the tool by a film of kCutAwayReach over
// its surface, its vertices and face middles then within that of the tool.
// (mitcad#6337) Its steps are traced and ask for the cancel between them and
// before each point: the classifications ask nothing themselves.
bool detail::lies_within(const Shape& target, const Shape& tool) {
  if (!has_solid(target)) {
    return true; // faces only: nothing to measure; OCCT's result stands
  }
  if (!has_solid(tool)) {
    return false;
  }
  PhaseTrace trace("enclosed-in-tool");
  const double room = volume(tool);
  const MassProperties held = mass_properties(target);
  trace.mark("volumes");
  const double noise = 1.0e-6 * std::max(1.0, std::abs(room));
  const double excess = held.volume - room;
  if (excess > noise + kCutAwayReach * held.area) {
    return false;
  }
  Inside inside_tool(tool.occt());
  for (TopExp_Explorer solid(target.occt(), TopAbs_SOLID); solid.More(); solid.Next()) {
    throw_if_cancelled();
    const gp_Pnt inner = detail::interior_point(solid.Current());
    trace.mark("inner-point");
    throw_if_cancelled();
    if (inside_tool.state(inner) == TopAbs_OUT) {
      return false;
    }
    trace.mark("classified");
  }
  if (excess <= noise) {
    return true;
  }
  // More than the noise: the target reaches past the tool nowhere by more
  // than kCutAwayReach (a fin of little volume standing out of it does).
  std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>> tool_solids;
  for (TopExp_Explorer solid(tool.occt(), TopAbs_SOLID); solid.More(); solid.Next()) {
    tool_solids.push_back(std::make_unique<BRepClass3d_SolidClassifier>(solid.Current()));
  }
  detail::DistanceTo tool_faces(faces_of(tool.occt()), Extrema_ExtFlag_MIN);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(target.occt(), TopAbs_VERTEX, vertices);
  for (int i = 1; i <= vertices.Extent(); ++i) {
    throw_if_cancelled();
    if (!within_reach(tool_solids, tool_faces, BRep_Tool::Pnt(TopoDS::Vertex(vertices(i))), kCutAwayReach)) {
      return false;
    }
  }
  trace.mark("vertices");
  for (TopExp_Explorer face(target.occt(), TopAbs_FACE); face.More(); face.Next()) {
    throw_if_cancelled();
    const std::optional<gp_Pnt> middle = face_middle(TopoDS::Face(face.Current()));
    if (middle && !within_reach(tool_solids, tool_faces, *middle, kCutAwayReach)) {
      return false;
    }
  }
  return true;
}

namespace {

// (mitcad#4039) Whether a cut's result keeps a solid that lies inside the
// tool: a solid whose tight box (its geometry's, without tolerances) lies
// within the tool's, within kReachSlack, and a point inside it lies inside
// the tool. A cut keeps nothing of the tool's inside, so such a result is
// wrong: the kernel did not find where the tool's faces lie on the
// target's (within micrometres, not within its own tolerance), split the
// target there and took material inside the tool for a solid of its own
// beside the rest. A cut of a cap whose tool's walls were sketched on the
// cap's earlier walls (curves projected from their edges, the walls about
// 1.4e-6 mm off the tool's) kept 302 mm3 of the 622 mm3 the tool takes
// away as a second body, bounded by the tool's own start, end and side
// faces, the edges between them widened to a tolerance of 1.84 mm. The
// solid's box with its tolerances, shrunk by its largest vertex tolerance,
// is looked at first against the tool's box with its tolerances: one that
// reaches past it by more than the slack does not lie within the tool, and
// no tight box is made of it (of a large body's every face) nor of the
// tool.
bool keeps_inside_of_tool(const TopoDS_Shape& result, const TopoDS_Shape& tool) {
  if (!TopExp_Explorer(tool, TopAbs_SOLID).More()) {
    return false;
  }
  Bnd_Box loose_tool_box;
  BRepBndLib::Add(tool, loose_tool_box);
  if (loose_tool_box.IsVoid()) {
    return false;
  }
  std::optional<Bnd_Box> tool_box;
  std::optional<Inside> inside_tool;
  for (TopExp_Explorer solid(result, TopAbs_SOLID); solid.More(); solid.Next()) {
    double tolerance = 0.0;
    for (TopExp_Explorer vertex(solid.Current(), TopAbs_VERTEX); vertex.More(); vertex.Next()) {
      tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(vertex.Current())));
    }
    Bnd_Box box;
    BRepBndLib::Add(solid.Current(), box);
    if (box.IsVoid() || reaches_past(box, loose_tool_box, kReachSlack + tolerance)) {
      continue;
    }
    if (!tool_box) {
      tool_box = tight_box_of(tool);
    }
    const Bnd_Box tight = tight_box_of(solid.Current());
    if (tight.IsVoid() || reaches_past(tight, *tool_box, kReachSlack)) {
      continue;
    }
    if (!inside_tool) {
      inside_tool.emplace(tool);
    }
    if (inside_tool->state(detail::interior_point(solid.Current())) == TopAbs_IN) {
      return true;
    }
  }
  return false;
}

// (mitcad#2979) Whether a piece of a boolean's result encloses negative
// volume: a solid whose shells are all holes (the hollow of a plate alone,
// its outer shell lost where a cut met the plate's side). No operation
// makes one; beyond the integrals' noise (1e-9 of the larger of 1 and the
// piece's box) it is wrong. The shape keeps the measure with its area and
// centre, from the same pass over its faces: a body made is measured next
// anyway, and with the volume alone taken here every face was integrated
// twice (mitcad#7336).
bool encloses_negative_volume(const Shape& piece) {
  if (!has_solid(piece)) {
    return false;
  }
  const Bnd_Box box = box_of(piece);
  double bound = 1.0;
  if (!box.IsVoid()) {
    double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
    box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
    bound = std::max(1.0, (xmax - xmin) * (ymax - ymin) * (zmax - zmin));
  }
  return volume(piece) < -1.0e-9 * bound;
}

// (mitcad#2969) How far a point of a cut's result must lie from the
// target's faces to be off its boundary (mm): ten times the kernel's
// confusion distance, so that a tool whose face lies on the target's within
// the kernel's tolerance changes nothing, while a cut a micrometre deep does.
constexpr double kOffBoundary = 1.0e-6;

// The points off_boundary tries on a face: a grid of kChangeGrid by
// kChangeGrid over the face's parameters, those inside its boundary.
constexpr int kChangeGrid = 4;

// Whether a point lies farther than `limit` from the faces of `faces`: only
// the faces whose boxes come within `limit` of it are measured (none, and it
// is off them).
bool off_faces(const gp_Pnt& point, const FaceBoxes& faces, double limit) {
  Bnd_Box around;
  around.Add(point);
  around.Enlarge(limit);
  const std::vector<bool> near = faces.near(around);
  if (!any_marked(near)) {
    return true;
  }
  return distance_to(point, faces.compound(near)) > limit;
}

// Whether a point of `face` (of a grid over its parameters, inside its
// boundary) lies farther from the faces of `faces` than `limit` and twice
// the tolerance of the face and its vertices (where the kernel took the
// face to lie).
bool off_boundary(const TopoDS_Face& face, const FaceBoxes& faces, double limit) {
  double tolerance = BRep_Tool::Tolerance(face);
  for (TopExp_Explorer it(face, TopAbs_VERTEX); it.More(); it.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
  }
  const double reach = std::max(limit, 2.0 * tolerance);
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const BRepAdaptor_Surface surface(face, false);
  for (int i = 0; i < kChangeGrid; ++i) {
    for (int j = 0; j < kChangeGrid; ++j) {
      throw_if_cancelled();
      const double u = u1 + (u2 - u1) * (i + 0.5) / kChangeGrid;
      const double v = v1 + (v2 - v1) * (j + 0.5) / kChangeGrid;
      const BRepClass_FaceClassifier on_face(face, gp_Pnt2d(u, v), Precision::PConfusion());
      if (on_face.State() != TopAbs_IN) {
        continue;
      }
      if (off_faces(surface.Value(u, v), faces, reach)) {
        return true;
      }
    }
  }
  return false;
}

// Whether the one piece a cut or an intersection left of a target is the
// target changed. `seen` is the copy of the target the operation worked on,
// whose faces the piece shares where it kept them; `slack` is the fuzzy
// value the operation ran with (0 for an exact one).
//
// A volume that changed by more than 1e-9 relative decides at once. The
// difference is measured on the faces the two do not share, the piece's and
// the target's reversed, in one integral (together they bound what
// changed): on a large body most faces stay the target's, and measuring
// both bodies whole took a fifth of the time of the features that cut them.
//
// (mitcad#2969) Below that, the faces the cut added or modified decide, not
// the volume: the target changed when a point of a face of the piece that
// is not the target's lies off the target's faces, or a point of a face of
// the target the piece lost lies off the piece's faces, by more than
// kOffBoundary (and the fuzzy value and the faces' tolerances). A tool that
// only touches the target splits and rejoins its faces where they were; a
// real cut, however small against the body, leaves a face where the
// target had material. A box cutting a cap 0.00025 mm high (a flat 1 mm
// across) off a sphere 1000 mm across removes 1e-4 mm3, 2e-13 of the
// sphere: that was taken for no change, and the box for a tool that does
// not reach the body.
bool target_changed(const Shape& target, const TopoDS_Shape& seen, const Shape& piece, double slack = 0.0) {
  ShapeMap own;
  std::vector<TopoDS_Shape> faces;
  for (TopExp_Explorer it(seen, TopAbs_FACE); it.More(); it.Next()) {
    // A face used twice (by two shells) is listed once; its second use in
    // the piece counts as added, and lies on the target's faces.
    if (own.Add(it.Current()) > static_cast<int>(faces.size())) {
      faces.push_back(it.Current());
    }
  }
  std::vector<bool> kept(faces.size(), false);
  std::vector<TopoDS_Face> added;
  BRep_Builder builder;
  TopoDS_Compound change;
  builder.MakeCompound(change);
  for (TopExp_Explorer it(piece.occt(), TopAbs_FACE); it.More(); it.Next()) {
    const int index = own.FindIndex(it.Current());
    const auto at = static_cast<std::size_t>(index - 1);
    if (index > 0 && !kept[at] && faces[at].Orientation() == it.Current().Orientation()) {
      kept[at] = true;
    } else {
      builder.Add(change, it.Current());
      added.push_back(TopoDS::Face(it.Current()));
    }
  }
  std::vector<TopoDS_Face> lost;
  for (std::size_t i = 0; i < faces.size(); ++i) {
    if (!kept[i]) {
      builder.Add(change, faces[i].Reversed());
      lost.push_back(TopoDS::Face(faces[i]));
    }
  }
  if (added.empty() && lost.empty()) {
    return false; // the target's faces as they were
  }
  if (target.measured() && piece.measured()) {
    const double before = volume(target);
    if (std::abs(volume(piece) - before) > 1.0e-9 * std::max(1.0, before)) {
      return true;
    }
  } else {
    const double difference = std::abs(analysis::volume_properties(change).Mass());
    // The limit is 1e-9 of the larger of 1 and the target's volume, which
    // its box bounds.
    const Bnd_Box box = box_of(target);
    if (difference > 1.0e-9 && !box.IsVoid()) {
      double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
      box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
      const double bound = (xmax - xmin) * (ymax - ymin) * (zmax - zmin);
      if (difference > 1.0e-9 * std::max(1.0, bound)) {
        return true;
      }
    }
  }
  const double limit = std::max(kOffBoundary, slack);
  const std::shared_ptr<const FaceBoxes> before = contact_faces(target);
  for (const TopoDS_Face& face : added) {
    if (off_boundary(face, *before, limit)) {
      return true;
    }
  }
  const std::shared_ptr<const FaceBoxes> after = contact_faces(piece);
  for (const TopoDS_Face& face : lost) {
    if (off_boundary(face, *after, limit)) {
      return true;
    }
  }
  return false;
}

// Whether a piece of a join holds less volume than a target it merged
// (`seen`, the copy of the target the operation worked on): a union never
// does, so such a result is wrong (mitcad#964: OCCT's exact union of a
// pad's tool whose cylindrical face lies on a cylindrical face of the
// body that the body's earlier face merge made one face, partly beside
// the tool, came out with the tool's overlap with the body taken away).
// The difference is measured on the faces the two do not share, as
// target_changed does; the limit, 1e-6 of the larger of 1 and the
// target's box, stays above the integration's noise.
bool loses_volume(const Shape& target, const TopoDS_Shape& seen, const Shape& piece) {
  ShapeMap own;
  std::vector<TopoDS_Shape> faces;
  for (TopExp_Explorer it(seen, TopAbs_FACE); it.More(); it.Next()) {
    if (own.Add(it.Current()) <= static_cast<int>(faces.size())) {
      own.Clear();
      faces.clear();
      break; // a face used twice (by two shells): both measured whole
    }
    faces.push_back(it.Current());
  }
  std::vector<bool> kept(faces.size(), false);
  BRep_Builder builder;
  TopoDS_Compound change;
  builder.MakeCompound(change);
  for (TopExp_Explorer it(piece.occt(), TopAbs_FACE); it.More(); it.Next()) {
    const int index = faces.empty() ? 0 : own.FindIndex(it.Current());
    const auto at = static_cast<std::size_t>(index - 1);
    if (index > 0 && !kept[at] && faces[at].Orientation() == it.Current().Orientation()) {
      kept[at] = true;
    } else {
      builder.Add(change, it.Current());
    }
  }
  if (faces.empty()) {
    for (TopExp_Explorer it(seen, TopAbs_FACE); it.More(); it.Next()) {
      builder.Add(change, it.Current().Reversed());
    }
  }
  for (std::size_t i = 0; i < faces.size(); ++i) {
    if (!kept[i]) {
      builder.Add(change, faces[i].Reversed());
    }
  }
  const double added = analysis::volume_properties(change).Mass();
  const Bnd_Box box = box_of(target);
  double bound = 1.0;
  if (!box.IsVoid()) {
    double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
    box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
    bound = std::max(1.0, (xmax - xmin) * (ymax - ymin) * (zmax - zmin));
  }
  return added < -1.0e-6 * bound;
}

// (mitcad#5621) A point inside each solid of a join's tool: its centre of
// mass where that lies inside it (a solid whose centre lies outside it, a
// ring or a bent bar, gives none, so it is never taken for left out).
std::vector<gp_Pnt> tool_solid_points(const TopoDS_Shape& tool) {
  std::vector<gp_Pnt> points;
  for (TopExp_Explorer it(tool, TopAbs_SOLID); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(it.Current(), props);
    if (props.Mass() <= Precision::Confusion()) {
      continue;
    }
    const gp_Pnt centre = props.CentreOfMass();
    const BRepClass3d_SolidClassifier classifier(it.Current(), centre, Precision::Confusion());
    if (classifier.State() == TopAbs_IN) {
      points.push_back(centre);
    }
  }
  return points;
}

// Whether points lie in or on one solid. The classifier is made at the first
// point and kept: making it goes through every face of the solid, which for
// each of a pattern's 1071 tool solids against a body of 4 300 faces was most
// of the join's time (mitcad#6282).
class HeldPoints {
public:
  explicit HeldPoints(const TopoDS_Shape& shape) : m_shape(shape) {}

  bool holds(const gp_Pnt& point) {
    throw_if_cancelled();
    if (!m_classifier) {
      m_classifier = std::make_unique<BRepClass3d_SolidClassifier>(m_shape);
    }
    m_classifier->Perform(point, Precision::Confusion());
    return m_classifier->State() != TopAbs_OUT;
  }

private:
  TopoDS_Shape m_shape;
  std::unique_ptr<BRepClass3d_SolidClassifier> m_classifier;
};

// (mitcad#4015) How far behind a face of a cut's result, against its
// outward normal, the result's material is looked for (mm): far above the
// kernel's confusion distance and the fuzzy values that join faces lying
// on each other, far below any wall a body is made with.
constexpr double kBehindFace = 1.0e-4;

// (mitcad#4015) Whether a cut's result has a face that bounds no material:
// a face the cut made (none of `before`, the faces of its operands as they
// were) behind which, a little inside along the face's inward normal
// (kBehindFace), no point of a grid over the face's parameters inside its
// boundary lies inside or on the solid the face bounds. A cut leaves such a
// face where it keeps a face of the tool and a face of the target lying on
// each other as a wall of no thickness in the space it cut away: a cut of
// the wall between two pockets, whose profile's sides lie on the pockets'
// walls and one of them turned by 1.3 micrometres at one end (an imported
// design's projected outline, which the file's own modeller takes as lying
// on the walls), kept the wall's two faces, or a piece of the wall as a
// solid of its own with its faces doubled in the body, depending on
// 1e-10 mm differences of the body; the volume was right, the faces not.
//
// Only faces that can bound no material are looked at, and cheaply. Such a
// face is one with another face of its solid lying on it, its other side
// or a face of the other operand kept beside it (the wall of no
// thickness): faces on planes, cylinders, cones, spheres and tori, where
// the operands' faces lie on each other and the distance to a surface is
// exact. A made face on a free-form surface (a thread's helical flanks) is
// not looked at, nor such a face as the one lying on it. And a point behind
// a face can lie outside its solid only where another face of the solid
// lies within kBehindFace of it, so a point is classified in its solid only
// where SolidFaces::near finds one (its box holds the point, the point's
// foot on its surface is that near and lies in the face); everywhere else
// it has the material the face bounds, as the classifier finds in a closed
// solid. The first form of this check classified a point behind every face
// a cut made, and the next took every face on the same surface as near
// (the pieces of a thread's flank share one): a rod's thousand thread
// faces took a thread test from a minute and a half past ten.
bool on_elementary_surface(const TopoDS_Face& face) {
  switch (BRepAdaptor_Surface(face, false).GetType()) {
  case GeomAbs_Plane:
  case GeomAbs_Cylinder:
  case GeomAbs_Cone:
  case GeomAbs_Sphere:
  case GeomAbs_Torus:
    return true;
  default:
    return false;
  }
}

class SolidFaces {
public:
  explicit SolidFaces(const TopoDS_Shape& solid) {
    for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
      faces_.push_back(TopoDS::Face(it.Current()));
    }
    elementary_.assign(faces_.size(), kUnknown);
  }

  const std::vector<TopoDS_Face>& faces() const { return faces_; }

  bool elementary(std::size_t index) {
    if (elementary_[index] == kUnknown) {
      elementary_[index] = on_elementary_surface(faces_[index]) ? kYes : kNo;
    }
    return elementary_[index] == kYes;
  }

  // Whether a face of the solid on an elementary surface other than
  // faces()[self] (its other side, a face used twice, counts as other)
  // lies within `reach` of `point`: its box holds the point, the point's
  // foot on its surface is no farther, and the foot lies in the face (or no
  // foot was found).
  bool near(std::size_t self, const gp_Pnt& point, double reach) {
    if (!sorter_) {
      index();
    }
    if (indexed_.empty()) {
      return false;
    }
    Bnd_Box around;
    around.Add(point);
    around.Enlarge(reach);
    for (const int found : sorter_->Compare(around)) {
      if (found < 1 || static_cast<std::size_t>(found) > indexed_.size()) {
        continue;
      }
      const std::size_t other = indexed_[static_cast<std::size_t>(found - 1)];
      if (other == self) {
        continue;
      }
      const TopoDS_Face& face = faces_[other];
      const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
      if (surface.IsNull()) {
        continue;
      }
      const double tolerance = BRep_Tool::Tolerance(face);
      const GeomAPI_ProjectPointOnSurf foot(point, surface);
      if (foot.NbPoints() == 0) {
        return true;
      }
      if (foot.LowerDistance() > reach + tolerance) {
        continue;
      }
      const BRepClass_FaceClassifier in_face(face, foot.NearestPoint(), tolerance);
      if (in_face.State() != TopAbs_OUT) {
        return true;
      }
    }
    return false;
  }

private:
  static constexpr signed char kUnknown = -1;
  static constexpr signed char kNo = 0;
  static constexpr signed char kYes = 1;

  void index() {
    for (std::size_t i = 0; i < faces_.size(); ++i) {
      if (elementary(i)) {
        indexed_.push_back(i);
      }
    }
    sorter_ = std::make_unique<Bnd_BoundSortBox>();
    if (indexed_.empty()) {
      return;
    }
    const int count = static_cast<int>(indexed_.size());
    occ::handle<NCollection_HArray1<Bnd_Box>> boxes = new NCollection_HArray1<Bnd_Box>(1, count);
    Bnd_Box all;
    for (int i = 0; i < count; ++i) {
      const TopoDS_Face& face = faces_[indexed_[static_cast<std::size_t>(i)]];
      Bnd_Box box;
      BRepBndLib::Add(face, box, false);
      box.Enlarge(BRep_Tool::Tolerance(face));
      boxes->SetValue(i + 1, box);
      all.Add(box);
    }
    sorter_->Initialize(all, boxes);
  }

  std::vector<TopoDS_Face> faces_;
  std::vector<signed char> elementary_;
  std::vector<std::size_t> indexed_;
  std::unique_ptr<Bnd_BoundSortBox> sorter_;
};

bool bounds_no_material(const TopoDS_Shape& result, const ShapeMap& before) {
  for (TopExp_Explorer solid(result, TopAbs_SOLID); solid.More(); solid.Next()) {
    std::unique_ptr<BRepClass3d_SolidClassifier> inside;
    SolidFaces faces(solid.Current());
    for (std::size_t index = 0; index < faces.faces().size(); ++index) {
      const TopoDS_Face& face = faces.faces()[index];
      if (before.Contains(face) || !faces.elementary(index)) {
        continue;
      }
      double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
      BRepTools::UVBounds(face, u1, u2, v1, v2);
      BRepGProp_Face normals(face);
      int tried = 0;
      bool material = false;
      for (int i = 0; i < kChangeGrid && !material; ++i) {
        for (int j = 0; j < kChangeGrid && !material; ++j) {
          throw_if_cancelled();
          const double u = u1 + (u2 - u1) * (i + 0.5) / kChangeGrid;
          const double v = v1 + (v2 - v1) * (j + 0.5) / kChangeGrid;
          const BRepClass_FaceClassifier on_face(face, gp_Pnt2d(u, v), Precision::PConfusion());
          if (on_face.State() != TopAbs_IN) {
            continue;
          }
          gp_Pnt point;
          gp_Vec outward;
          normals.Normal(u, v, point, outward);
          const double length = outward.Magnitude();
          if (length <= 1.0e-12) {
            continue; // (a pole of the face has no normal)
          }
          ++tried;
          const gp_Pnt behind = point.Translated(outward * (-kBehindFace / length));
          if (!faces.near(index, behind, 2.0 * kBehindFace)) {
            material = true;
            break;
          }
          if (!inside) {
            inside = std::make_unique<BRepClass3d_SolidClassifier>(solid.Current());
          }
          inside->Perform(behind, Precision::Confusion());
          material = inside->State() != TopAbs_OUT;
        }
      }
      if (tried > 0 && !material) {
        return true;
      }
    }
  }
  return false;
}

std::unique_ptr<BRepAlgoAPI_BooleanOperation> make_operation(BooleanOp op) {
  switch (op) {
  case BooleanOp::Join:
    return std::make_unique<BRepAlgoAPI_Fuse>();
  case BooleanOp::Cut:
    return std::make_unique<BRepAlgoAPI_Cut>();
  case BooleanOp::Intersect:
    return std::make_unique<BRepAlgoAPI_Common>();
  }
  throw std::invalid_argument("unknown boolean operation");
}

// Builds the kernel's boolean so that a cancel request stops it
// (detail::build). Where its phases are timed, one that ran for
// kLongStopped or longer adds to `trace` its own steps by their time
// (detail::StepWatch) and, once a cancel was asked for, when the kernel last
// went on, when it answered the cancel and when it came back: a long time
// between two of those is a stretch that asked nothing (mitcad#6179).
void build_traced(BRepAlgoAPI_BooleanOperation& operation, PhaseTrace& trace) {
  if (!timing_phases()) {
    detail::build(operation);
    return;
  }
  // (Without the steps' lines only the last, StepWatch::finish's, is kept.)
  std::string last;
  detail::StepWatch steps(
      [&](const std::string& line) {
        last = line;
        trace.step("the kernel's boolean " + line);
      },
      0.25, tracing_steps() ? 100000 : 0);
  detail::BreakWatch breaks;
  const auto told = [&](const char* outcome) {
    const double back = breaks.elapsed();
    steps.finish(outcome);
    if (back < kLongStopped) {
      return;
    }
    trace.note("the kernel's boolean " + last);
    if (cancel_requested()) {
      char text[200];
      if (breaks.first_broken() >= 0.0) {
        std::snprintf(text, sizeof text,
                      "(the cancel: last went on at %.3f s of it, answered at %.3f s, came back at %.3f s)",
                      breaks.last_unbroken(), breaks.first_broken(), back);
      } else {
        std::snprintf(text, sizeof text,
                      "(the cancel: last went on at %.3f s of it, not asked again, came back at %.3f s)",
                      breaks.last_unbroken(), back);
      }
      trace.note(text);
    }
  };
  try {
    detail::interruptible([&](const Message_ProgressRange& range) { operation.Build(range); }, &breaks, &steps);
  } catch (const Cancelled&) {
    told("stopped by the cancel");
    throw;
  } catch (...) {
    told("failed");
    throw;
  }
  told("ended");
}

// (mitcad#5992) Whether a face of the tool lies on the very surface object
// of a target's face, one that closes on itself: a piece cut out of a body
// keeps the surfaces of the body's faces, as the rest of the body does. An
// edge holds one curve on a surface (two only as a seam), so an edge where
// the two meet, one edge of the result, has the curve of one of them, and
// OCCT takes it for the other's too (BOPAlgo_PaveFiller::MakePCurves passes
// an edge by that has a curve on the face's surface). Where the join of the
// faces on one surface has moved the rest's curves by a whole turn after
// the cut, the piece put back had one edge a turn away from its others: its
// outline did not close, and the join was refused.
bool on_surfaces_of_targets(const std::vector<std::pair<const Shape*, int>>& targets, const Shape& tool) {
  const auto surface_of = [](const TopoDS_Face& face) {
    TopLoc_Location location;
    return BRep_Tool::Surface(face, location);
  };
  std::vector<occ::handle<Geom_Surface>> closed;
  for (int i = 0; i < tool.face_count(); ++i) {
    const occ::handle<Geom_Surface> surface = surface_of(tool.face(i));
    if (surface.IsNull()) {
      continue;
    }
    const auto trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(surface);
    const occ::handle<Geom_Surface> whole = trimmed.IsNull() ? surface : trimmed->BasisSurface();
    if (whole->IsUPeriodic() || whole->IsVPeriodic()) {
      closed.push_back(surface);
    }
  }
  if (closed.empty()) {
    return false;
  }
  for (const auto& entry : targets) {
    for (int i = 0; i < entry.first->face_count(); ++i) {
      if (std::find(closed.begin(), closed.end(), surface_of(entry.first->face(i))) != closed.end()) {
        return true;
      }
    }
  }
  return false;
}

// `shape` on surfaces and curves of its own (on_surfaces_of_targets): exact
// copies, the same geometry, with its names. Null where it cannot be copied
// face by face.
ShapePtr on_own_surfaces(const Shape& shape) {
  BRepBuilderAPI_Copy copy(shape.occt(), true, false);
  if (!copy.IsDone()) {
    return nullptr;
  }
  // (The copy has the original's faces and edges in the same order.)
  ShapeMap faces;
  ShapeMap edges;
  TopExp::MapShapes(copy.Shape(), TopAbs_FACE, faces);
  TopExp::MapShapes(copy.Shape(), TopAbs_EDGE, edges);
  if (faces.Extent() != shape.face_count() || edges.Extent() != shape.edge_count()) {
    return nullptr;
  }
  std::vector<Shape::NamedFace> names;
  for (int i = 0; i < shape.face_count(); ++i) {
    if (!shape.face_names(i).empty()) {
      names.push_back({faces(i + 1), shape.face_names(i)});
    }
  }
  const ShapePtr own = std::make_shared<Shape>(copy.Shape(), names);
  if (shape.has_open_edge_names()) {
    std::vector<Shape::NamedOpenEdge> open;
    for (int i = 0; i < shape.edge_count(); ++i) {
      if (!shape.open_edge_names(i).empty()) {
        open.push_back({edges(i + 1), shape.open_edge_names(i)});
      }
    }
    own->set_open_edge_names(open);
  }
  own->set_unified(shape.unified());
  own->copy_notes(shape);
  if (shape.checked_valid().value_or(false)) {
    own->set_checked_valid(true);
  }
  return own;
}

// Runs the operation of the tagged targets with the tool and names the
// result. It works on a copy of them (InputCopy, all copied together): the
// inputs are cached results, the result shares the sub-shapes the boolean
// kept with them, and the face merge after it (SimplifyResult, OCCT's
// ShapeUpgrade_UnifySameDomain, also in the safe input mode the
// non-destructive boolean asks for) gives the edges of the faces it merges
// p-curves on the merged face's surface in place (T0e, input_check.hpp).
// `seen` (if given) gets the copies of the targets, whose faces the result
// shares where it kept them. `unused` (if given) tells whether OCCT warned
// that it left pieces of the result unused (detail::leaves_pieces_unused).
// An exact operation that fails or whose result is invalid is made again on
// the targets with the seams the tool comes near moved away from it
// (moved_seams.hpp, mitcad#3678) before it refuses, and an invalid one, where
// that does not help and the tool lies on surfaces of the targets
// (on_surfaces_of_targets, mitcad#5992), with the tool on surfaces of its
// own; `seams_moved` marks such a second run. `glue` asks OCCT's gluing of shifted shapes
// (BOPAlgo_GlueShift: no section curves of face pairs, only edges and
// vertices intersected), for a join of solids that only touch (glued_join
// in merged_boolean checks that the result is their union).
detail::FaceNamer run_operation(BooleanOp op, const std::vector<std::pair<const Shape*, int>>& targets,
                                const Shape& tool, int tool_tag, bool simplify = true,
                                std::vector<TopoDS_Shape>* seen = nullptr, bool reduce = true,
                                bool* split = nullptr, double fuzzy = 0.0, bool* lost = nullptr,
                                bool* unused = nullptr, bool seams_moved = false, bool glue = false) {
  PhaseTrace trace(std::string(operation_name(op)));
  // (mitcad#3678) The operation on the targets whose faces that go round
  // an axis have their seams moved away from the tool (a Circular Pattern
  // of an emboss and its rounding on a revolved vase: the copy whose foot
  // lay on the vase's face across that face's seam left the join invalid,
  // "the tool body runs along a curved face of the body right on its
  // seam"; the face is the same with its seam elsewhere). None where no
  // seam moves, or the operation fails there too: the first failure then
  // stands, in its own words.
  const auto with_seams_moved = [&]() -> std::optional<detail::FaceNamer> {
    if (seams_moved || fuzzy > 0.0) {
      return std::nullopt;
    }
    std::vector<ShapePtr> moved;
    std::vector<std::pair<const Shape*, int>> again;
    for (const auto& [target, tag] : targets) {
      ShapePtr away = detail::seams_moved_from(*target, tool);
      again.emplace_back(away ? away.get() : target, tag);
      if (away) {
        moved.push_back(std::move(away));
      }
    }
    if (moved.empty()) {
      return std::nullopt;
    }
    trace.note("seams moved=" + std::to_string(moved.size()));
    try {
      return run_operation(op, again, tool, tool_tag, true, seen, reduce, split, 0.0, lost, unused, true, glue);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception&) {
      // (OCCT's Standard_Failure is a std::exception too.)
      trace.note("seams moved: failed too");
      return std::nullopt;
    }
  };
  // (mitcad#5992) The same operation with the tool on surfaces of its own
  // (on_surfaces_of_targets): each side's faces then keep their own curves
  // for the edges where they meet. None where the tool shares no closed
  // surface with a target, or the operation fails there too.
  const auto with_own_surfaces = [&]() -> std::optional<detail::FaceNamer> {
    if (seams_moved || fuzzy > 0.0 || !on_surfaces_of_targets(targets, tool)) {
      return std::nullopt;
    }
    try {
      const ShapePtr own = on_own_surfaces(tool);
      if (!own) {
        return std::nullopt;
      }
      trace.note("the tool on surfaces of its own");
      return run_operation(op, targets, *own, tool_tag, true, seen, reduce, split, 0.0, lost, unused, true, glue);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception&) {
      trace.note("the tool on surfaces of its own: failed too");
      return std::nullopt;
    }
  };
  if (timing_phases()) {
    std::string faces;
    for (const auto& target : targets) {
      faces += std::to_string(target.first->face_count()) + ",";
    }
    trace.note("targets=" + faces + " tool=" + std::to_string(tool.face_count()) +
               " simplify=" + std::to_string(simplify) + " reduce=" + std::to_string(reduce));
  }
  std::vector<TopoDS_Shape> inputs;
  for (const auto& target : targets) {
    inputs.push_back(target.first->occt());
  }
  inputs.push_back(tool.occt());
  const detail::InputCopy copy(inputs);
  // (mitcad#4925) The faces of the targets the checker found valid, with
  // their edges' curves on them as the operation gets them: the face merge
  // after it writes such curves in place, also on faces it leaves as they
  // were (detail::FaceCurves), which are then checked as changed ones.
  std::vector<std::optional<detail::FaceCurves>> curves_before(targets.size());
  for (std::size_t i = 0; i < targets.size(); ++i) {
    if (targets[i].first->checked_valid().value_or(false)) {
      curves_before[i].emplace(copy.shape(i));
    }
  }
  // (mitcad#5491) The same of a tool the checker found valid: its faces the
  // result keeps as they were need no check either.
  std::optional<detail::FaceCurves> tool_curves;
  if (tool.checked_valid().value_or(false)) {
    tool_curves.emplace(copy.shape(targets.size()));
  }
  trace.mark("copy");
  // A single target's holes away from the tool sit out the operation
  // (far_features.hpp): on a perforated body it then works on the faces
  // near the tool with only their nearby holes.
  std::optional<detail::FarFeatures> far;
  if (reduce && targets.size() == 1 && op != BooleanOp::Intersect) {
    far = detail::FarFeatures::split(copy.shape(0), box_of(tool), targets.front().first->unified());
  }
  trace.mark("far");
  if (far) {
    trace.note("holes=" + std::to_string(far->holes()));
  }
  const auto operation = make_operation(op);
  NCollection_List<TopoDS_Shape> arguments;
  for (std::size_t i = 0; i < targets.size(); ++i) {
    arguments.Append(far ? far->reduced() : copy.shape(i));
  }
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(copy.shape(targets.size()));
  operation->SetArguments(arguments);
  operation->SetTools(tools);
  if (fuzzy > 0.0) {
    operation->SetFuzzyValue(fuzzy);
  }
  if (glue) {
    operation->SetGlue(BOPAlgo_GlueShift);
    trace.note("glue");
  }
  // As before T0e: OCCT copies the sub-shapes whose tolerances it widens.
  operation->SetNonDestructive(true);
  // The face and edge pairs are intersected on all cores: booleans were
  // most of the import's time on large designs, on one core. (Oriented
  // boxes, SetUseOBB, changed a corpus result: a hole cut left an extra
  // edge, and the hole no longer matched the stored history.)
  operation->SetRunParallel(true);
  // The solids are not inverted (bodies are oriented, the stored ones when
  // they are built): OCCT's check of each one builds a point classifier of
  // all its faces, on one thread (mitcad#181: on bodies of 3 000–5 000 faces
  // most of a pattern's cut, 30 s of it).
  operation->SetCheckInverted(false);
  build_traced(*operation, trace);
  trace.mark("bop");
  if (!operation->IsDone() || operation->HasErrors()) {
    if (std::optional<detail::FaceNamer> away = with_seams_moved()) {
      return std::move(*away);
    }
    detail::trace_failed_boolean(*operation);
    throw std::runtime_error("the boolean operation failed");
  }
  if (tracing()) {
    // (mitcad#7254) What the kernel warned of, whatever the caller asks: a
    // join that gave its target back without the tool said nothing here.
    for (const occ::handle<Message_Alert>& alert : operation->GetReport()->GetAlerts(Message_Warning)) {
      trace.note(std::string("warning=") + alert->DynamicType()->Name());
    }
  }
  if (unused != nullptr) {
    *unused = false;
    for (const occ::handle<Message_Alert>& alert : operation->GetReport()->GetAlerts(Message_Warning)) {
      *unused = *unused || detail::leaves_pieces_unused(alert);
    }
    if (*unused) {
      trace.note("pieces left unused");
    }
  }
  // Faces the solids of the result could not be built with (a face split
  // wrongly where curves meet tangentially, edges a few micrometres apart
  // that were not taken as one): the result lacks them. Or faces the
  // result has inside its solids that its operands did not have (pieces
  // of a tool put inside the body, where the pieces of the body they bound
  // were not taken out): mitcad#235.
  if (lost != nullptr) {
    const auto internal_faces = [](const TopoDS_Shape& shape) {
      int count = 0;
      for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
        count += it.Current().Orientation() == TopAbs_INTERNAL ? 1 : 0;
      }
      return count;
    };
    int before = 0;
    for (const TopoDS_Shape& input : inputs) {
      before += internal_faces(input);
    }
    // Faces of the result outside its solids: a join that left the tool's
    // faces loose beside the target, which it gives back as it was
    // (mitcad#235).
    const auto loose_faces = [](const TopoDS_Shape& shape) {
      ShapeMap in_solids;
      for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
        TopExp::MapShapes(it.Current(), TopAbs_FACE, in_solids);
      }
      for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
        if (!in_solids.Contains(it.Current())) {
          return true;
        }
      }
      return false;
    };
    // A cut whose result has edges inside its faces that its operands did
    // not have: OCCT lost the section of a face pair it could not resolve
    // and left the pieces it had as internal edges (mitcad#2094: a drilled
    // hole ending on the axis of a passage of its own diameter, the two
    // cylinders' axes 0.0097 mm apart, cut nothing, or the whole hole as if
    // the passage were not there, as a valid solid). A join keeps such
    // edges where an edge of one operand lies on a face of the other
    // (remove_internal_edges), so only a cut's are counted.
    const auto internal_edges = [](const TopoDS_Shape& shape) {
      int count = 0;
      for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
        for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
          count += e.Current().Orientation() == TopAbs_INTERNAL ? 1 : 0;
        }
      }
      return count;
    };
    const bool new_internal_edges = op == BooleanOp::Cut && [&] {
      int edges_before = 0;
      for (const TopoDS_Shape& input : inputs) {
        edges_before += internal_edges(input);
      }
      return internal_edges(operation->Shape()) > edges_before;
    }();
    *lost = operation->HasWarning(STANDARD_TYPE(BOPAlgo_AlertSolidBuilderUnusedFaces)) ||
            internal_faces(operation->Shape()) > before || loose_faces(operation->Shape()) || new_internal_edges;
    if (*lost) {
      trace.note(new_internal_edges ? "internal edges of a cut" : "unused or internal faces");
    }
    // (mitcad#4039) A cut that kept a solid inside its tool lost the
    // section where the tool's faces lie on the target's
    // (keeps_inside_of_tool).
    if (!*lost && op == BooleanOp::Cut && keeps_inside_of_tool(operation->Shape(), tool.occt())) {
      *lost = true;
      trace.note("a solid inside the tool kept by a cut");
    }
    // (mitcad#4249) A result with a vertex whose tolerance is out of all
    // proportion to the operands (detail::stretched_vertex: corners far
    // apart joined into one, which the checker passes) lost the sections
    // there too; the callers retry it as they do a cut or join that lost
    // a section, and boolean() refuses it where no retry helps.
    if (!*lost) {
      if (const double stretched = detail::stretched_vertex(operation->Shape(), inputs, fuzzy); stretched > 0.0) {
        *lost = true;
        trace.note("a vertex stretched to " + std::to_string(stretched) +
                   (tracing() ? " " + widest_vertex_note(operation->Shape()) : std::string()) +
                   " fuzzy=" + std::to_string(fuzzy));
      }
    }
  }
  // Merge the coplanar faces and collinear edges the operation leaves behind.
  // The history then includes the merge.
  if (simplify) {
    try {
      operation->SimplifyResult();
    } catch (const Standard_DomainError&) {
      // The merge can fail on a result the operation made, as it can break
      // one (below): OCCT's merge joining B-spline faces (GitHub
      // mitcad/Mitcad#674, mitcad#2538: a tab joined into a shelled bowl
      // whose rounding and the rib ends replaced onto it lie on one
      // continued surface) approximates a surface that closes on itself and
      // is not periodic by a periodic B-spline, then trims the surface it
      // started from to that period, past its bounds ("V parameters out of
      // range"; port patch 2623 trims the periodic B-spline instead,
      // mitcad#2623). The result then keeps the faces as the operation left
      // them, as where the merge breaks it; boolean() joins those on one
      // plane, cylinder, cone, sphere or torus afterwards.
      trace.note("the merge failed");
      return run_operation(op, targets, tool, tool_tag, false, seen, reduce, split, fuzzy, lost, unused,
                           seams_moved, glue);
    }
  }
  if (const int faces = remove_internal_edges(operation->Shape()); faces > 0) {
    trace.note("internal edges removed from " + std::to_string(faces) + " faces");
  }
  SeamReport seams;
  const int single = single_curve_seams(operation->Shape(), seams);
  if (single > 0 || seams.smooth > 0) {
    trace.note("seams made single on " + std::to_string(single) + " edges (" + std::to_string(seams.lone) +
               " used once with a curve a period apart; " + std::to_string(seams.smooth_no_width) +
               " used once with the same curve twice, the faces tangent there; " + std::to_string(seams.smooth) +
               " such left a period apart, the faces tangent there)" + seams.described);
  }
  trace.mark("unify");
  // (mitcad#4015) A cut whose result has a face it made that bounds no
  // material (bounds_no_material: a wall of no thickness left in the space
  // it cut away, where faces of the tool and the target lie on each other
  // within a micrometre) lost that space's classification too; the callers
  // retry it as they do a cut that lost a section. Faces kept from the
  // tool count as made: only the targets' faces as they were are passed by.
  if (lost != nullptr && op == BooleanOp::Cut && !*lost) {
    ShapeMap before;
    for (const TopoDS_Shape& argument : arguments) {
      TopExp::MapShapes(argument, TopAbs_FACE, before);
    }
    if (bounds_no_material(operation->Shape(), before)) {
      *lost = true;
      trace.note("faces bounding no material");
    }
    trace.mark("behind");
  }
  detail::FaceNamer namer(operation->Shape());
  for (const auto& [target, tag] : targets) {
    if (far) {
      namer.carry(*operation, *target, [&](const TopoDS_Shape& face) { return far->stand_in(copy.of(face)); },
                  tag);
    } else {
      namer.carry(*operation, *target, copy, tag);
    }
  }
  namer.carry(*operation, tool, copy, tool_tag);
  if (!far) {
    namer.finish();
  }
  trace.mark("names");
  // A cut that leaves its target as it was (no face of it modified or
  // removed, the merge included) is not checked: its result is the target's
  // faces as they were, which the caller finds unchanged (target_changed)
  // and leaves alone (mitcad#181: checking a large body that a through-all
  // cut's tool passed by took 20–30 s).
  const bool untouched = op == BooleanOp::Cut && targets.size() == 1 && [&] {
    for (const TopoDS_Shape& argument : arguments) {
      for (TopExp_Explorer it(argument, TopAbs_FACE); it.More(); it.Next()) {
        if (operation->IsDeleted(it.Current()) || !operation->Modified(it.Current()).IsEmpty()) {
          return false;
        }
      }
    }
    return true;
  }();
  // The faces of the targets OCCT's checker found valid, as the operation
  // got them: the result's faces that are still theirs need no check
  // (is_valid_where_changed). Not those whose edges' curves on them the
  // merge wrote anew in place (mitcad#4925: a seam's two curves swapped on
  // a tube's side it left as it was).
  ShapeMap kept;
  bool targets_valid = true;
  int rewritten = 0;
  for (std::size_t i = 0; i < targets.size(); ++i) {
    if (!curves_before[i]) {
      targets_valid = false;
      continue;
    }
    rewritten += curves_before[i]->add_kept(kept);
  }
  // (mitcad#5491) A tool the checker found valid gives its faces too, as
  // the result holds them where it keeps them: a cut turns them over. (Only
  // with every target found valid: otherwise the whole result is checked,
  // and a target's own faults are told apart as below.) A pattern's copies
  // of a tapped hole with its thread's faces whole over all the turns, cut
  // as one tool, had each copy's crest checked again in full, its two long
  // helices intersected with each other; the copies are found valid where
  // they are made (a union, a boolean's pieces) and only moved since.
  if (targets_valid && tool_curves) {
    ShapeMap from_tool;
    rewritten += tool_curves->add_kept(from_tool);
    for (int k = 1; k <= from_tool.Extent(); ++k) {
      kept.Add(op == BooleanOp::Cut ? from_tool(k).Reversed() : from_tool(k));
    }
    trace.note("tool faces found valid=" + std::to_string(from_tool.Extent()));
  }
  if (rewritten > 0) {
    trace.note("faces with curves rewritten=" + std::to_string(rewritten));
  }
  trace.mark("kept");
  // (mitcad#4512) A target the checker had not found valid (a stored body
  // of an imported design with faults of its own: slivers a revolve left
  // along a cavity, whose outlines cross themselves) passes its faults on
  // to the result where the operation leaves its faces alone. A result
  // whose only faults are such inherited ones (detail::inherited_faults_only:
  // the targets' own faces and edges, unchanged, rejected there too, with
  // only the targets' faces beside them) is as good as its targets: it is
  // taken, and kept as not found valid. Faults of a face the operation made
  // or changed, or of the shell or solid as a whole, still refuse it.
  bool inherited = false;
  const auto inherited_only = [&]() {
    if (targets_valid) {
      return false;
    }
    BRep_Builder builder;
    TopoDS_Compound as_given;
    builder.MakeCompound(as_given);
    for (std::size_t i = 0; i < targets.size(); ++i) {
      builder.Add(as_given, copy.shape(i));
    }
    inherited = detail::inherited_faults_only(namer.result(), as_given, ShapeMap());
    if (inherited) {
      trace.note("only faults of the targets");
    }
    return inherited;
  };
  // What the checker saw, for the trace: the faces where the result changed
  // (and the solids of several shells it checked as solids), or the whole
  // result and why (util.hpp: a target the checker had not found valid, a
  // non-manifold edge, ...).
  detail::WhereChanged report;
  const bool valid_after_merge = !simplify || untouched ||
                                 detail::is_valid_where_changed(namer.result(), kept, &report) || inherited_only();
  trace.mark("check");
  if (simplify && !untouched) {
    trace.note(report.whole != nullptr
                   ? std::string("checked=whole-") + report.whole
                   : "checked=" + std::to_string(report.faces) + "-faces" +
                         (report.nearby > 0 ? "(" + std::to_string(report.nearby) + "-near)" : std::string()) +
                         (report.solids > 0 ? "+" + std::to_string(report.solids) + "-solids" : std::string()));
  }
  if (!valid_after_merge) {
    // The merge can break a result the operation made valid (a join of a
    // corpus design: its merged faces made a shell that cannot be
    // oriented); then the result keeps the faces as the operation left
    // them. (The trace says so: mitcad#5052's test of the reported design
    // wants no such remake, the merge's joins kept.)
    trace.note("the merge broke the result: made again without the merge");
    return run_operation(op, targets, tool, tool_tag, false, seen, reduce, split, fuzzy, lost, unused,
                         seams_moved, glue);
  }
  if (!simplify && !untouched) {
    // A refusal says why in words (mitcad#3157, invalid_result.hpp).
    const detail::ExplainInvalid explain = [&](const detail::CheckFinding& finding) {
      detail::InvalidCause cause = detail::invalid_boolean_cause(finding, namer.result(), inputs, fuzzy);
      if (cause.widened) {
        trace_widened_operands(inputs);
      }
      return cause;
    };
    // Where neither the seams moved (with_seams_moved) nor the tool on
    // surfaces of its own (with_own_surfaces) helps, the refusal is the
    // first result's, in its words.
    std::exception_ptr refused;
    try {
      detail::require_valid_where_changed(namer.result(), kept, "the boolean operation", &report, explain);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::runtime_error&) {
      if (!inherited_only()) {
        refused = std::current_exception();
      }
    }
    if (refused) {
      if (std::optional<detail::FaceNamer> away = with_seams_moved()) {
        return std::move(*away);
      }
      if (std::optional<detail::FaceNamer> apart = with_own_surfaces()) {
        return std::move(*apart);
      }
      std::rethrow_exception(refused);
    }
    trace.note(report.whole != nullptr
                   ? std::string("checked=whole-") + report.whole
                   : "checked=" + std::to_string(report.faces) + "-faces" +
                         (report.nearby > 0 ? "(" + std::to_string(report.nearby) + "-near)" : std::string()));
  }
  trace.mark("check2");
  // Checked, or the targets as they were (a cut that left them alone); not
  // a result taken with its targets' faults.
  namer.set_valid((!untouched || targets_valid) && !inherited);
  if (split != nullptr) {
    // Whether a face of a target became several.
    *split = false;
    for (const auto& [target, tag] : targets) {
      for (int i = 0; i < target->face_count() && !*split; ++i) {
        const TopoDS_Shape face = far ? far->stand_in(copy.of(target->face(i))) : copy.of(target->face(i));
        int images = 0;
        if (!face.IsNull()) {
          for (const TopoDS_Shape& image : operation->Modified(face)) {
            images += namer.contains(image) ? 1 : 0;
          }
        }
        *split = images > 1;
      }
    }
  }
  if (seen != nullptr) {
    seen->clear();
    for (std::size_t i = 0; i < targets.size(); ++i) {
      seen->push_back(copy.shape(i));
    }
  }
  namer.set_unified(simplify);
  trace.mark("split");
  if (!far) {
    return namer;
  }
  // The holes back in the faces that took their faces' place: the checker
  // saw the result without them, and they are as they were (apart from the
  // tool, and from the faces it changed).
  const std::optional<detail::FarFeatures::Restored> restored = far->restore(operation->Shape(), *operation);
  trace.mark("restore");
  if (!restored) {
    return run_operation(op, targets, tool, tool_tag, simplify, seen, false, split, fuzzy, lost, nullptr,
                         seams_moved, glue);
  }
  ShapeMap replaced;
  for (const auto& entry : restored->replaced) {
    replaced.Add(entry.first);
  }
  detail::FaceNamer whole(restored->shape);
  whole.adopt(namer, [&](const TopoDS_Shape& face) {
    const int index = replaced.FindIndex(face);
    return index > 0 ? restored->replaced[static_cast<std::size_t>(index - 1)].second : TopoDS_Shape();
  });
  const auto& [target, tag] = targets.front();
  for (int i = 0; i < target->face_count(); ++i) {
    const TopoDS_Shape face = copy.of(target->face(i));
    if (far->stand_in(face).IsNull()) {
      whole.add(face, target->face_names(i), tag);
    }
  }
  whole.finish();
  trace.mark("rename");
  whole.set_unified(simplify);
  // As valid as the result the checker saw: the holes are as they were.
  whole.set_valid((!untouched || targets_valid) && !inherited);
  return whole;
}


// Tools of at least twice this many solids are cut tile by tile, about
// this many solids at a time (tiled_cut): smaller tiles make more cuts,
// each redoing the work that grows with the body's size; larger ones
// bring back the quadratic work. Measured on one loaded machine: a plate
// with 4900 holes 41 s in one cut, 20 s by 150, 18 s by 300, 12 s by 600;
// the wall of a tube with 1225 holes (curved faces, where the parallel
// intersections dominate) 26 s in one cut, 14 s by 76, 12 s by 300, 17 s
// by 600.
constexpr std::size_t kTile = 300;
constexpr std::size_t kTiled = 2 * kTile;

// The tool's solids in groups of nearby ones: split at the median of the
// longer side of their boxes until a group has at most `size`.
void group_solids(std::vector<std::pair<gp_Pnt, int>>& solids, std::size_t begin, std::size_t end,
                  std::size_t size, std::vector<std::vector<int>>& groups) {
  if (end - begin <= size) {
    groups.emplace_back();
    for (std::size_t i = begin; i < end; ++i) {
      groups.back().push_back(solids[i].second);
    }
    return;
  }
  Bnd_Box box;
  for (std::size_t i = begin; i < end; ++i) {
    box.Add(solids[i].first);
  }
  double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  const double extent[3] = {xmax - xmin, ymax - ymin, zmax - zmin};
  const int axis = extent[0] >= extent[1] ? (extent[0] >= extent[2] ? 0 : 2) : (extent[1] >= extent[2] ? 1 : 2);
  const std::size_t middle = begin + (end - begin) / 2;
  std::nth_element(solids.begin() + static_cast<std::ptrdiff_t>(begin),
                   solids.begin() + static_cast<std::ptrdiff_t>(middle),
                   solids.begin() + static_cast<std::ptrdiff_t>(end),
                   [axis](const auto& a, const auto& b) { return a.first.Coord(axis + 1) < b.first.Coord(axis + 1); });
  group_solids(solids, begin, middle, size, groups);
  group_solids(solids, middle, end, size, groups);
}

// A cut with a tool of many solids apart from each other (a pattern's
// copies) as several cuts, each with the solids of one region: OCCT's
// boolean and checker take time quadratic in the holes of a face, and each
// region's cut sees only the holes near it (far_features.hpp). The same
// result as one cut, as long as no face of the target splits into pieces
// (their numbers would follow the order of the cuts) and the target stays
// one solid; otherwise none (the caller cuts at once). Its solid, and
// whether the target changed (`changed`). A cancel request stops it
// between the cuts too.
std::optional<std::vector<detail::FaceNamer::Piece>> tiled_cut(const Shape& target, int tag, const Shape& tool,
                                                               int tool_tag, bool& changed) {
  std::vector<TopoDS_Shape> parts;
  for (TopExp_Explorer it(tool.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    parts.push_back(it.Current());
  }
  if (parts.size() < kTiled || !detail::far_features_enabled()) {
    return std::nullopt;
  }
  int target_solids = 0;
  for (TopExp_Explorer it(target.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++target_solids;
  }
  if (target_solids != 1) {
    return std::nullopt;
  }
  // The solids must be apart: boxes sorted along x, each against those
  // that start before it ends.
  std::vector<std::pair<Bnd_Box, int>> boxes;
  for (std::size_t i = 0; i < parts.size(); ++i) {
    Bnd_Box box;
    BRepBndLib::Add(parts[i], box);
    box.Enlarge(kContact);
    if (box.IsVoid()) {
      return std::nullopt;
    }
    boxes.emplace_back(box, static_cast<int>(i));
  }
  std::sort(boxes.begin(), boxes.end(),
            [](const auto& a, const auto& b) { return a.first.CornerMin().X() < b.first.CornerMin().X(); });
  for (std::size_t i = 0; i < boxes.size(); ++i) {
    const double end = boxes[i].first.CornerMax().X();
    for (std::size_t j = i + 1; j < boxes.size() && boxes[j].first.CornerMin().X() <= end; ++j) {
      if (!boxes[i].first.IsOut(boxes[j].first)) {
        return std::nullopt;
      }
    }
  }
  std::vector<std::pair<gp_Pnt, int>> centres;
  for (const auto& [box, i] : boxes) {
    centres.emplace_back(gp_Pnt((box.CornerMin().XYZ() + box.CornerMax().XYZ()) / 2.0), i);
  }
  std::vector<std::vector<int>> groups;
  group_solids(centres, 0, centres.size(), kTile, groups);

  changed = false;
  std::vector<detail::FaceNamer::Piece> current;
  BRep_Builder builder;
  for (const std::vector<int>& group : groups) {
    throw_if_cancelled();
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    std::vector<Shape::NamedFace> names;
    for (int i : group) {
      builder.Add(compound, parts[static_cast<std::size_t>(i)]);
      for (TopExp_Explorer f(parts[static_cast<std::size_t>(i)], TopAbs_FACE); f.More(); f.Next()) {
        names.push_back({f.Current(), tool.names_of_face(f.Current())});
      }
    }
    const Shape tile(compound, names);
    const Shape& from = current.empty() ? target : *current.front().shape;
    std::vector<TopoDS_Shape> seen;
    bool split = false;
    std::vector<detail::FaceNamer::Piece> solids =
        run_operation(BooleanOp::Cut, {{&from, tag}}, tile, tool_tag, true, &seen, true, &split).pieces();
    if (split || solids.size() != 1) {
      return std::nullopt;
    }
    changed = changed || target_changed(from, seen.front(), *solids.front().shape);
    current = std::move(solids);
  }
  return current;
}

// Whether a face of a cylinder or cone has a seam that steps: seam edges
// (on the face twice) that do not all run along one line of the surface
// across its periodic direction (two faces merged whose seams lay a quarter
// turn apart, joined by an arc of the circle between them used twice).
bool steps_its_seam(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Cylinder && surface.GetType() != GeomAbs_Cone) {
    return false;
  }
  std::optional<double> at;
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (!BRep_Tool::IsClosed(edge, face)) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (pcurve.IsNull()) {
      return false;
    }
    const gp_Pnt2d a = pcurve->Value(first);
    const gp_Pnt2d b = pcurve->Value(last);
    // Along the surface's line, u fixed (either of the seam's two sides).
    const double u = std::remainder(a.X(), surface.UPeriod());
    if (std::abs(a.X() - b.X()) > Precision::PConfusion() ||
        (at && std::abs(std::remainder(u - *at, surface.UPeriod())) > Precision::PConfusion())) {
      return true;
    }
    at = u;
  }
  return false;
}

// A copy of a target whose cylindrical and conical faces with a stepping
// seam (steps_its_seam) are rebuilt with one straight seam through a vertex
// of their boundary, the boundary edge it crosses split there in the
// neighbouring faces too, the faces' names kept; null when none steps
// (mitcad#235: OCCT's cut of a coil's helix removed nothing from the bore
// of such a face, and gave the file's state from the rebuilt one).
ShapePtr reseamed(const Shape& target) {
  std::vector<TopoDS_Face> stepping;
  for (int f = 0; f < target.face_count(); ++f) {
    if (steps_its_seam(target.face(f))) {
      stepping.push_back(target.face(f));
    }
  }
  if (stepping.empty()) {
    return nullptr;
  }
  // On a copy: healing adds p-curves to the edges it keeps.
  const ShapePtr copy = detail::working_copy(target);
  const Shape& own = *copy;
  stepping.clear();
  for (int f = 0; f < own.face_count(); ++f) {
    if (steps_its_seam(own.face(f))) {
      stepping.push_back(own.face(f));
    }
  }
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<ShapeBuild_ReShape> reshape = new ShapeBuild_ReShape;
    BRep_Builder builder;
    for (const TopoDS_Face& face : stepping) {
      // The face's boundary without its seams, as closed wires.
      const occ::handle<NCollection_HSequence<TopoDS_Shape>> edges = new NCollection_HSequence<TopoDS_Shape>;
      std::vector<TopoDS_Edge> boundary;
      for (TopExp_Explorer it(face.Oriented(TopAbs_FORWARD), TopAbs_EDGE); it.More(); it.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
        if (!BRep_Tool::IsClosed(edge, face)) {
          edges->Append(edge);
          boundary.push_back(edge);
        }
      }
      const occ::handle<NCollection_HSequence<TopoDS_Shape>> wires =
          ShapeAnalysis_FreeBounds::ConnectEdgesToWires(edges, Precision::Confusion(), false);
      if (wires.IsNull() || wires->IsEmpty()) {
        return nullptr;
      }
      BRepBuilderAPI_MakeFace make(BRep_Tool::Surface(face), TopoDS::Wire(wires->Value(1)), true);
      for (int w = 2; w <= wires->Length(); ++w) {
        make.Add(TopoDS::Wire(wires->Value(w)));
      }
      if (!make.IsDone()) {
        return nullptr;
      }
      // Shape healing adds the seam and splits the edge it crosses.
      ShapeFix_Face fix(make.Face());
      fix.FixOrientationMode() = 1;
      fix.FixMissingSeamMode() = 1;
      fix.Perform();
      TopoDS_Face rebuilt = fix.Face();
      // A boundary edge the face no longer has: its pieces in the face,
      // everywhere.
      for (const TopoDS_Edge& old : boundary) {
        bool kept = false;
        for (TopExp_Explorer it(rebuilt, TopAbs_EDGE); it.More() && !kept; it.Next()) {
          kept = it.Current().IsSame(old);
        }
        if (kept) {
          continue;
        }
        TopoDS_Compound pieces;
        builder.MakeCompound(pieces);
        int count = 0;
        for (TopExp_Explorer it(rebuilt, TopAbs_EDGE); it.More(); it.Next()) {
          const TopoDS_Edge& piece = TopoDS::Edge(it.Current());
          if (BRep_Tool::IsClosed(piece, rebuilt) ||
              std::any_of(boundary.begin(), boundary.end(), [&](const TopoDS_Edge& e) { return e.IsSame(piece); })) {
            continue;
          }
          const BRepAdaptor_Curve curve(piece);
          const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
          BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(middle).Vertex(), old);
          if (distance.IsDone() && distance.Value() <= 1.0e-6) {
            builder.Add(pieces, piece.Oriented(TopAbs_FORWARD));
            ++count;
          }
        }
        if (count == 0) {
          return nullptr;
        }
        reshape->Replace(old.Oriented(TopAbs_FORWARD), pieces);
      }
      rebuilt.Orientation(TopAbs_FORWARD);
      reshape->Replace(face.Oriented(TopAbs_FORWARD), rebuilt);
    }
    const TopoDS_Shape result = reshape->Apply(own.occt());
    if (result.IsNull() || !BRepCheck_Analyzer(result, true, true).IsValid()) {
      return nullptr;
    }
    detail::FaceNamer namer(result);
    namer.carry(*reshape->History(), own);
    namer.finish();
    namer.set_valid(true); // checked above
    return namer.shape();
  } catch (const Standard_Failure&) {
    return nullptr;
  }
}

// A copy of a target whose faces with a seam edge on a cylinder, cone,
// sphere or torus, the seam edge within the tool's box, bounded by lines
// and circles only, are rebuilt on
// their surface turned about its axis so that its seam lies opposite the
// tool's middle: the face's boundary without its seam, the seam added by
// shape healing where the turned surface closes, the boundary edges it
// crosses split there in the neighbouring faces too, the faces' names
// kept (as reseamed does). Null when no face is such or the rebuilt body
// does not check valid. (mitcad#2930: a bar's pocket cut whose wall ran
// along a round end's seam came out invalid, OCCT taking the seam for an
// edge on the tool's face; with the seam away from the pocket it cuts.)
ShapePtr seams_moved_from(const Shape& target, const Shape& tool) {
  Bnd_Box tool_box = box_of(tool);
  if (tool_box.IsVoid()) {
    return nullptr;
  }
  const gp_Pnt middle((tool_box.CornerMin().XYZ() + tool_box.CornerMax().XYZ()) / 2.0);
  tool_box.Enlarge(1.0e-4);
  const auto seam_near_tool = [&](const TopoDS_Face& face) {
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (!BRep_Tool::Degenerated(edge) && BRep_Tool::IsClosed(edge, face)) {
        Bnd_Box edge_box;
        BRepBndLib::Add(edge, edge_box);
        if (!edge_box.IsOut(tool_box)) {
          return true;
        }
      }
    }
    return false;
  };
  const ShapePtr copy = detail::working_copy(target);
  const Shape& own = *copy;
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<ShapeBuild_ReShape> reshape = new ShapeBuild_ReShape;
    BRep_Builder builder;
    int moved = 0;
    for (int f = 0; f < own.face_count(); ++f) {
      const TopoDS_Face& face = own.face(f);
      const occ::handle<Geom_ElementarySurface> surface =
          occ::down_cast<Geom_ElementarySurface>(BRep_Tool::Surface(face));
      if (surface.IsNull() || !surface->IsUPeriodic() || !seam_near_tool(face)) {
        continue;
      }
      // Only a face bounded by lines and circles, whose curves on the
      // turned surface healing finds exactly (a countersink's cone bounded
      // by a spline section came out 0.085 mm off).
      bool exact = true;
      for (TopExp_Explorer it(face, TopAbs_EDGE); it.More() && exact; it.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        const GeomAbs_CurveType type = BRepAdaptor_Curve(edge).GetType();
        exact = type == GeomAbs_Line || type == GeomAbs_Circle;
      }
      if (!exact) {
        continue;
      }
      // The surface turned so that its seam lies opposite the tool's
      // middle, seen from its axis.
      gp_Ax3 position = surface->Position();
      gp_Vec out(position.Location(), middle);
      out -= gp_Vec(position.Direction()) * out.Dot(gp_Vec(position.Direction()));
      if (out.Magnitude() <= Precision::Confusion()) {
        continue;
      }
      position.SetXDirection(gp_Dir(-out));
      const occ::handle<Geom_ElementarySurface> turned = occ::down_cast<Geom_ElementarySurface>(surface->Copy());
      turned->SetPosition(position);
      // The face's boundary without its seams, as closed wires.
      const occ::handle<NCollection_HSequence<TopoDS_Shape>> edges = new NCollection_HSequence<TopoDS_Shape>;
      std::vector<TopoDS_Edge> boundary;
      for (TopExp_Explorer it(face.Oriented(TopAbs_FORWARD), TopAbs_EDGE); it.More(); it.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
        if (!BRep_Tool::IsClosed(edge, face)) {
          edges->Append(edge);
          boundary.push_back(edge);
        }
      }
      const occ::handle<NCollection_HSequence<TopoDS_Shape>> wires =
          ShapeAnalysis_FreeBounds::ConnectEdgesToWires(edges, Precision::Confusion(), false);
      if (wires.IsNull() || wires->IsEmpty()) {
        return nullptr;
      }
      BRepBuilderAPI_MakeFace make(turned, TopoDS::Wire(wires->Value(1)), true);
      for (int w = 2; w <= wires->Length(); ++w) {
        make.Add(TopoDS::Wire(wires->Value(w)));
      }
      if (!make.IsDone()) {
        return nullptr;
      }
      // Shape healing adds the seam and splits the edges it crosses.
      ShapeFix_Face fix(make.Face());
      fix.FixOrientationMode() = 1;
      fix.FixMissingSeamMode() = 1;
      fix.Perform();
      TopoDS_Face rebuilt = fix.Face();
      for (const TopoDS_Edge& old : boundary) {
        bool kept = false;
        for (TopExp_Explorer it(rebuilt, TopAbs_EDGE); it.More() && !kept; it.Next()) {
          kept = it.Current().IsSame(old);
        }
        if (kept) {
          continue;
        }
        TopoDS_Compound pieces;
        builder.MakeCompound(pieces);
        int count = 0;
        for (TopExp_Explorer it(rebuilt, TopAbs_EDGE); it.More(); it.Next()) {
          const TopoDS_Edge& piece = TopoDS::Edge(it.Current());
          if (BRep_Tool::IsClosed(piece, rebuilt) ||
              std::any_of(boundary.begin(), boundary.end(), [&](const TopoDS_Edge& e) { return e.IsSame(piece); })) {
            continue;
          }
          const BRepAdaptor_Curve curve(piece);
          const gp_Pnt mid = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
          BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(mid).Vertex(), old);
          if (distance.IsDone() && distance.Value() <= 1.0e-6) {
            builder.Add(pieces, piece.Oriented(TopAbs_FORWARD));
            ++count;
          }
        }
        if (count == 0) {
          return nullptr;
        }
        reshape->Replace(old.Oriented(TopAbs_FORWARD), pieces);
      }
      rebuilt.Orientation(TopAbs_FORWARD);
      reshape->Replace(face.Oriented(TopAbs_FORWARD), rebuilt);
      ++moved;
    }
    if (moved == 0) {
      return nullptr;
    }
    const TopoDS_Shape result = reshape->Apply(own.occt());
    if (result.IsNull() || !BRepCheck_Analyzer(result, true, true).IsValid()) {
      return nullptr;
    }
    detail::FaceNamer namer(result);
    namer.carry(*reshape->History(), own);
    namer.finish();
    namer.set_valid(true); // checked above
    return namer.shape();
  } catch (const Standard_Failure&) {
    return nullptr;
  }
}

// Faces whose surfaces turned_seams turns about their axes: each face's
// surface turned (in the face's local frame) and how far along u its old
// parameters lie from the new ones (new(u, v) = old(u + shift, v)), so that
// its pcurves move by -shift along u and the face stays exactly where it is.
class TurnedSeams : public BRepTools_Modification {
public:
  struct Turn {
    occ::handle<Geom_Surface> surface;
    double shift = 0.0;
  };
  NCollection_DataMap<TopoDS_Shape, Turn, TopTools_ShapeMapHasher> faces;

  bool NewSurface(const TopoDS_Face& F, occ::handle<Geom_Surface>& S, TopLoc_Location& L, double& Tol,
                  bool& RevWires, bool& RevFace) override {
    const Turn* turn = faces.Seek(F);
    if (turn == nullptr) {
      return false;
    }
    BRep_Tool::Surface(F, L);
    S = turn->surface;
    Tol = BRep_Tool::Tolerance(F);
    RevWires = false;
    RevFace = false;
    return true;
  }

  bool NewCurve(const TopoDS_Edge&, occ::handle<Geom_Curve>&, TopLoc_Location&, double&) override { return false; }

  bool NewPoint(const TopoDS_Vertex&, gp_Pnt&, double&) override { return false; }

  bool NewCurve2d(const TopoDS_Edge& E, const TopoDS_Face& F, const TopoDS_Edge&, const TopoDS_Face&,
                  occ::handle<Geom2d_Curve>& C, double& Tol) override {
    const Turn* turn = faces.Seek(F);
    if (turn == nullptr) {
      return false;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> old = BRep_Tool::CurveOnSurface(E, F, first, last);
    if (old.IsNull()) {
      return false;
    }
    C = occ::down_cast<Geom2d_Curve>(old->Translated(gp_Vec2d(-turn->shift, 0.0)));
    Tol = BRep_Tool::Tolerance(E);
    return !C.IsNull();
  }

  bool NewParameter(const TopoDS_Vertex&, const TopoDS_Edge&, double&, double&) override { return false; }

  GeomAbs_Shape Continuity(const TopoDS_Edge& E, const TopoDS_Face& F1, const TopoDS_Face& F2, const TopoDS_Edge&,
                           const TopoDS_Face&, const TopoDS_Face&) override {
    return BRep_Tool::Continuity(E, F1, F2);
  }
};

// A copy of a target whose faces near `tool` that lie on a surface closed
// round an axis (a cylinder, cone, sphere or torus), have no seam edge and
// yet reach across the surface's seam (where u starts again: a rod's side
// that a groove from end to end left without the seam edge, which the face
// merge then took away), have that surface turned about its axis so that
// its seam lies opposite the tool's middle, their pcurves moved along u to
// match: the same faces, exactly, parameterized from elsewhere, with their
// names. Null when no face is such or a turned face does not check valid.
// (mitcad#2849: OCCT's cut of a half-turn coil whose groove crossed such a
// rod side's seam halfway along lost a piece of the section curves there,
// left them inside the face and removed nothing; on arm64 and x86-64 at
// other crossings. The cut of the same faces turned found them whole.)
ShapePtr seams_turned_from(const Shape& target, const Shape& tool) {
  const Bnd_Box tool_box = box_of(tool);
  if (tool_box.IsVoid()) {
    return nullptr;
  }
  const gp_Pnt middle((tool_box.CornerMin().XYZ() + tool_box.CornerMax().XYZ()) / 2.0);
  try {
    OCC_CATCH_SIGNALS
    const occ::handle<TurnedSeams> modification = new TurnedSeams();
    std::vector<int> changed;
    for (int f = 0; f < target.face_count(); ++f) {
      const TopoDS_Face& face = target.face(f);
      Bnd_Box face_box;
      BRepBndLib::Add(face, face_box);
      if (face_box.IsOut(tool_box)) {
        continue;
      }
      TopLoc_Location location;
      const occ::handle<Geom_ElementarySurface> surface =
          occ::down_cast<Geom_ElementarySurface>(BRep_Tool::Surface(face, location));
      if (surface.IsNull() || !surface->IsUPeriodic()) {
        continue;
      }
      bool seam = false;
      for (TopExp_Explorer it(face, TopAbs_EDGE); it.More() && !seam; it.Next()) {
        seam = BRep_Tool::IsClosed(TopoDS::Edge(it.Current()), face);
      }
      if (seam) {
        continue;
      }
      // The surface's seam through the face: a whole period within its u.
      const double period = surface->UPeriod();
      double u0 = 0.0;
      double u1 = 0.0;
      double v0 = 0.0;
      double v1 = 0.0;
      BRepTools::UVBounds(face, u0, u1, v0, v1);
      const double next = std::ceil(u0 / period + Precision::PConfusion()) * period;
      if (next >= u1 - Precision::PConfusion()) {
        continue;
      }
      // Opposite the tool's middle, seen from the axis.
      gp_Ax3 position = surface->Position();
      const gp_Pnt local = middle.Transformed(location.Transformation().Inverted());
      gp_Vec out(position.Location(), local);
      out -= gp_Vec(position.Direction()) * out.Dot(gp_Vec(position.Direction()));
      if (out.Magnitude() <= Precision::Confusion()) {
        continue;
      }
      position.SetXDirection(gp_Dir(-out));
      const occ::handle<Geom_ElementarySurface> turned = occ::down_cast<Geom_ElementarySurface>(surface->Copy());
      turned->SetPosition(position);
      // new(u, v) = old(u + shift, v), checked over the face.
      const double v = (v0 + v1) / 2.0;
      GeomAPI_ProjectPointOnSurf at(turned->Value(0.0, v), surface);
      if (at.NbPoints() == 0 || at.LowerDistance() > Precision::Confusion()) {
        continue;
      }
      double shift = 0.0;
      double v_at = 0.0;
      at.LowerDistanceParameters(shift, v_at);
      bool same = std::abs(v_at - v) <= Precision::PConfusion();
      for (int i = 0; i <= 4 && same; ++i) {
        for (int j = 0; j <= 4 && same; ++j) {
          const double u = u0 + (u1 - u0) * i / 4.0;
          const double w = v0 + (v1 - v0) * j / 4.0;
          same = turned->Value(u - shift, w).Distance(surface->Value(u, w)) <= Precision::Confusion();
        }
      }
      if (!same) {
        continue;
      }
      // A named Turn, not a braced list: GCC 13 (the Linux release's build
      // root) finds no Bind overload for the braced list.
      TurnedSeams::Turn turn;
      turn.surface = turned;
      turn.shift = shift;
      modification->faces.Bind(face, turn);
      changed.push_back(f);
    }
    if (changed.empty()) {
      return nullptr;
    }
    BRepTools_Modifier modifier(target.occt(), modification);
    if (!modifier.IsDone()) {
      return nullptr;
    }
    for (const int f : changed) {
      if (!BRepCheck_Analyzer(modifier.ModifiedShape(target.face(f))).IsValid()) {
        return nullptr;
      }
    }
    std::vector<Shape::NamedFace> named;
    named.reserve(static_cast<std::size_t>(target.face_count()));
    for (int f = 0; f < target.face_count(); ++f) {
      named.push_back({modifier.ModifiedShape(target.face(f)), target.face_names(f)});
    }
    auto out = std::make_shared<Shape>(modifier.ModifiedShape(target.occt()), named);
    if (out->face_count() != target.face_count()) {
      return nullptr;
    }
    out->set_unified(target.unified());
    out->copy_notes(target);
    return out;
  } catch (const Standard_Failure&) {
    return nullptr;
  }
}

// The fuzzy values a boolean tries from `start` up to `reach` (at least
// `start`), smallest first: `start`, then 3 and 10 times each power of ten
// above it below `reach`, then `reach` (mitcad#298). The smallest that
// works moves the least geometry. A join's start from kNearContact
// (fuzzy_steps).
std::vector<double> fuzzy_steps_from(double start, double reach) {
  std::vector<double> steps;
  for (double decade = start; decade < reach; decade *= 10.0) {
    steps.push_back(decade);
    if (3.0 * decade < reach) {
      steps.push_back(3.0 * decade);
    }
  }
  steps.push_back(std::max(reach, start));
  return steps;
}

std::vector<double> fuzzy_steps(double reach) { return fuzzy_steps_from(kNearContact, reach); }

// The edges of a shape shorter than kNearContact between two vertices of
// their own: what a join leaves where it keeps two vertices of its operands
// apart that lie within the noise of the file's geometry of each other. A
// boss whose profile runs into a wall tangentially, its line's end found a
// micrometre along the wall from the tangent edge already there, left a
// strip of the wall that wide between the two halves of the boss's
// cylinder, its ends edges of 1.2 µm (mitcad#326).
int tiny_edges(const TopoDS_Shape& shape) {
  ShapeMap seen;
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    const int before = seen.Extent();
    if (seen.Add(it.Current()) <= before) {
      continue;
    }
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    if (first.IsNull() || last.IsNull() || first.IsSame(last) ||
        BRep_Tool::Pnt(first).Distance(BRep_Tool::Pnt(last)) >= kNearContact) {
      continue;
    }
    BRepAdaptor_Curve curve(edge);
    if (GCPnts_AbscissaPoint::Length(curve) < kNearContact) {
      ++count;
    }
  }
  return count;
}

// (mitcad#5207) The planar faces of a shape narrower than kNearContact
// (twice their area over their boundary's length): what a join leaves of
// the tool's cap where the cap's edge runs a few nanometres outside the
// target's face it lies on. A shell extruded from a sketch on a band's end
// face, its outer arc projected from the band's circle 0.69 nm wider than
// that circle, kept a half ring of its start face that wide all along the
// band's rim (1.2e-4 mm2 over 342 mm of edges), its two arcs crossing
// each other once the view meshed them. Its edges are long: tiny_edges
// does not see it.
int thin_faces(const TopoDS_Shape& shape) {
  ShapeMap seen;
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const int before = seen.Extent();
    if (seen.Add(it.Current()) <= before) {
      continue;
    }
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
      continue;
    }
    GProp_GProps boundary;
    BRepGProp::LinearProperties(face, boundary);
    const double length = boundary.Mass();
    if (!(length > 0.0)) {
      continue;
    }
    GProp_GProps surface;
    BRepGProp::SurfaceProperties(face, surface);
    if (2.0 * std::abs(surface.Mass()) < kNearContact * length) {
      ++count;
    }
  }
  return count;
}

// (mitcad#4392) Below this sine of the angle between them, a cylinder's
// axis counts as parallel to a plane or to another cylinder's axis, for a
// contact along a line.
constexpr double kTangentAxisSine = 1.0e-6;

// (mitcad#4868) Whether the solid a plane or cylinder face bounds holds the
// point `point`, judged by the face's surface and its outward normal (the
// face's orientation), not by the face's bounds: behind a plane; inside a
// cylinder's radius where the face's material lies inside it (a rod),
// outside where it lies outside (a hole, the concave end of a fin). None
// for other surfaces and where the face has no normal at the middle of its
// parameters.
std::optional<bool> material_side_holds(const TopoDS_Face& face, const BRepAdaptor_Surface& surface,
                                        const gp_Pnt& point) {
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  BRepGProp_Face normals(face);
  gp_Pnt on;
  gp_Vec normal;
  normals.Normal(0.5 * (u1 + u2), 0.5 * (v1 + v2), on, normal);
  if (normal.Magnitude() <= 1.0e-12) {
    return std::nullopt;
  }
  if (surface.GetType() == GeomAbs_Plane) {
    return gp_Vec(on, point).Dot(normal) < 0.0;
  }
  if (surface.GetType() == GeomAbs_Cylinder) {
    const gp_Cylinder cylinder = surface.Cylinder();
    const gp_Vec along(cylinder.Axis().Direction());
    gp_Vec radial(cylinder.Location(), on);
    radial -= along * radial.Dot(along);
    if (radial.Magnitude() <= 1.0e-12) {
      return std::nullopt;
    }
    const bool material_inside = radial.Dot(normal) > 0.0;
    const bool inside = gp_Lin(cylinder.Axis()).Distance(point) < cylinder.Radius();
    return inside == material_inside;
  }
  return std::nullopt;
}

// (mitcad#4868) Where a plane and a cylinder whose axis runs parallel to it
// cross (the axis nearer the plane than the radius): the middle of the lens
// between the plane and the cylinder, on the plane's side away from the
// axis. None where they do not cross.
std::optional<gp_Pnt> plane_cylinder_lens(const gp_Pln& plane, const gp_Cylinder& cylinder) {
  const gp_Vec normal(plane.Axis().Direction());
  const gp_Pnt centre = cylinder.Location();
  const double signed_distance = gp_Vec(plane.Location(), centre).Dot(normal);
  const double radius = cylinder.Radius();
  if (!(std::abs(signed_distance) < radius) || signed_distance == 0.0) {
    return std::nullopt;
  }
  const gp_Vec towards = normal * (signed_distance > 0.0 ? -1.0 : 1.0);
  const double depth = radius - std::abs(signed_distance);
  return centre.Translated(normal * -signed_distance + towards * (0.5 * depth));
}

// (mitcad#4868) Where two cylinders with parallel axes `apart` cross, outside
// each other (`outside`: the axes' distance below the radii added) or one
// through the other (the axes' distance above the radii's difference): the
// middle of the lens between them, on the line between the axes. None where
// they do not cross.
std::optional<gp_Pnt> cylinders_lens(const gp_Cylinder& one, const gp_Cylinder& two, bool outside) {
  const gp_Vec along(one.Axis().Direction());
  gp_Vec across(one.Location(), two.Location());
  across -= along * across.Dot(along);
  const double apart = across.Magnitude();
  if (apart <= 1.0e-12) {
    return std::nullopt;
  }
  across /= apart;
  const double r1 = one.Radius();
  const double r2 = two.Radius();
  double from_one = 0.0;
  if (outside) {
    if (!(apart < r1 + r2)) {
      return std::nullopt;
    }
    // From the second's near side to the first's far side.
    from_one = 0.5 * ((apart - r2) + r1);
  } else {
    if (!(apart > std::abs(r1 - r2))) {
      return std::nullopt;
    }
    // The smaller one's part outside the larger one.
    from_one = r1 >= r2 ? 0.5 * (r1 + apart + r2) : 0.5 * (apart - r1 - r2);
  }
  return one.Location().Translated(across * from_one);
}

// (mitcad#4392) How far two faces lie apart at a contact along a line: a
// plane and a cylinder whose axis runs parallel to it (the axis's distance
// from the plane less the radius), or two cylinders with parallel axes
// apart (their axes' distance less the radii added, outside each other, or
// subtracted, one inside the other), as a positive number whether they
// part or overlap there. Negative for other faces, and where the gap is
// not more than the two faces' tolerances (OCCT takes them as tangent
// there: one section line) or more than `within`.
//
// (mitcad#4868) Negative too where the two surfaces cross and the lens
// between their section lines lies in neither face's solid: a groove the
// two bodies leave between them, not a contact along a line. A join with a
// fuzzy value of the gap fills it, material that neither body has: a fin
// whose end is a chord of a circle (a flat face 1.5 mm wide), joined beside
// a fin whose end lies on that circle, left a groove 6.3 µm deep and 1.5 mm
// wide between them that the file keeps (a face of 90 mm² and the groove's
// end); filled, the join was 0.38 mm³ larger and the file's flat face
// 0.625 mm from the result's faces. Where the lens lies in both solids (a
// rod through a cap's plane, mitcad#4392's case) or in one, the gap stays.
double tangent_gap(const TopoDS_Face& a, const TopoDS_Face& b, double within) {
  const BRepAdaptor_Surface sa(a, false);
  const BRepAdaptor_Surface sb(b, false);
  const auto plane_cylinder = [](const gp_Pln& plane, const gp_Cylinder& cylinder) {
    const gp_Dir& normal = plane.Axis().Direction();
    if (std::abs(normal.Dot(cylinder.Axis().Direction())) > kTangentAxisSine) {
      return -1.0;
    }
    return std::abs(plane.Distance(cylinder.Location()) - cylinder.Radius());
  };
  double gap = -1.0;
  std::optional<gp_Pnt> lens;
  if (sa.GetType() == GeomAbs_Plane && sb.GetType() == GeomAbs_Cylinder) {
    gap = plane_cylinder(sa.Plane(), sb.Cylinder());
    lens = plane_cylinder_lens(sa.Plane(), sb.Cylinder());
  } else if (sa.GetType() == GeomAbs_Cylinder && sb.GetType() == GeomAbs_Plane) {
    gap = plane_cylinder(sb.Plane(), sa.Cylinder());
    lens = plane_cylinder_lens(sb.Plane(), sa.Cylinder());
  } else if (sa.GetType() == GeomAbs_Cylinder && sb.GetType() == GeomAbs_Cylinder) {
    const gp_Cylinder one = sa.Cylinder();
    const gp_Cylinder two = sb.Cylinder();
    if (one.Axis().Direction().XYZ().CrossMagnitude(two.Axis().Direction().XYZ()) > kTangentAxisSine) {
      return -1.0;
    }
    const double apart = gp_Lin(one.Axis()).Distance(two.Location());
    // Coaxial cylinders lie on each other or apart all round: no line.
    if (apart <= within) {
      return -1.0;
    }
    const double outside = std::abs(apart - (one.Radius() + two.Radius()));
    const double through = std::abs(apart - std::abs(one.Radius() - two.Radius()));
    gap = std::min(outside, through);
    lens = cylinders_lens(one, two, outside <= through);
  }
  if (gap <= BRep_Tool::Tolerance(a) + BRep_Tool::Tolerance(b) || gap > within) {
    return -1.0;
  }
  if (lens) {
    const std::optional<bool> in_a = material_side_holds(a, sa, *lens);
    const std::optional<bool> in_b = material_side_holds(b, sb, *lens);
    if (in_a && in_b && !*in_a && !*in_b) {
      return -1.0;
    }
  }
  return gap;
}

// (mitcad#4392) The largest gap (tangent_gap) of a contact along a line
// between a face of `tool` and a face of a target whose boxes come within
// `within` of each other; 0 where there is none.
double tangent_contact_gap(const std::vector<std::pair<const Shape*, int>>& targets, const Shape& tool,
                           double within) {
  const std::shared_ptr<const FaceBoxes> tool_faces = contact_faces(tool);
  std::vector<std::pair<TopoDS_Face, Bnd_Box>> candidates;
  Bnd_Box reach;
  for (const auto& [face, box] : tool_faces->faces) {
    const GeomAbs_SurfaceType type = BRepAdaptor_Surface(TopoDS::Face(face), false).GetType();
    if (type != GeomAbs_Plane && type != GeomAbs_Cylinder) {
      continue;
    }
    Bnd_Box wide = box;
    wide.Enlarge(within);
    candidates.emplace_back(TopoDS::Face(face), wide);
    reach.Add(wide);
  }
  double largest = 0.0;
  if (candidates.empty()) {
    return largest;
  }
  for (const auto& entry : targets) {
    const std::shared_ptr<const FaceBoxes> target_faces = contact_faces(*entry.first);
    for (const auto& [face, box] : target_faces->faces) {
      throw_if_cancelled();
      if (box.IsOut(reach)) {
        continue;
      }
      for (const auto& [own, own_box] : candidates) {
        if (!own_box.IsOut(box)) {
          largest = std::max(largest, tangent_gap(own, TopoDS::Face(face), within));
        }
      }
    }
  }
  return largest;
}

// A point inside a face (the middle of its parameters, else the first
// point of a 4 by 4 grid over them inside its boundary) with the face's
// outward normal there; none where no such point has a normal.
struct FaceProbe {
  TopoDS_Face face;
  gp_Pnt point;
  gp_Vec normal;
};
std::optional<FaceProbe> probe_face(const TopoDS_Face& face) {
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  BRepGProp_Face normals(face);
  for (int k = -1; k < kChangeGrid * kChangeGrid; ++k) {
    const double fu = k < 0 ? 0.5 : (k / kChangeGrid + 0.5) / kChangeGrid;
    const double fv = k < 0 ? 0.5 : (k % kChangeGrid + 0.5) / kChangeGrid;
    const double u = u1 + (u2 - u1) * fu;
    const double v = v1 + (v2 - v1) * fv;
    const BRepClass_FaceClassifier on_face(face, gp_Pnt2d(u, v), Precision::PConfusion());
    if (on_face.State() != TopAbs_IN) {
      continue;
    }
    FaceProbe probe{face, gp_Pnt(), gp_Vec()};
    normals.Normal(u, v, probe.point, probe.normal);
    if (probe.normal.Magnitude() > 1.0e-12) {
      return probe;
    }
  }
  return std::nullopt;
}

// (mitcad#4039) Whether a piece of a cut keeps a wall thinner than `within`
// along the tool: two of its faces that lie on the tool's faces (`faces`,
// in the box `box`; a point inside each face within `within` of them) and on
// each other (that point of one within `within` of a point inside the
// other, not on its boundary), their outward normals there opposite. A cut
// whose tool's faces lie on the body's faces only within an importer's
// tolerance keeps such walls where the faces do not lie on each other
// within the fuzzy value it ran with: a cap's cut whose walls were
// sketched on a fillet and a side of the cap kept both, 1.6e-4 mm apart,
// with a fuzzy value of 1e-5 mm. Only the faces near the tool are looked
// at.
bool thin_wall_along_tool(const TopoDS_Shape& piece, const TopoDS_Shape& faces, Bnd_Box box, double within) {
  box.Enlarge(within);
  detail::DistanceTo to_faces(faces, Extrema_ExtFlag_MIN);
  std::vector<FaceProbe> along;
  for (TopExp_Explorer it(piece, TopAbs_FACE); it.More(); it.Next()) {
    throw_if_cancelled();
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    Bnd_Box face_box;
    BRepBndLib::Add(face, face_box);
    if (face_box.IsOut(box)) {
      continue;
    }
    const std::optional<FaceProbe> probe = probe_face(face);
    if (probe && !box.IsOut(probe->point) && distance_to(probe->point, to_faces) <= within) {
      along.push_back(*probe);
    }
  }
  for (const FaceProbe& a : along) {
    const TopoDS_Vertex at = BRepBuilderAPI_MakeVertex(a.point).Vertex();
    for (const FaceProbe& b : along) {
      if (a.face.IsSame(b.face)) {
        continue;
      }
      Bnd_Box b_box;
      BRepBndLib::Add(b.face, b_box);
      b_box.Enlarge(within);
      if (b_box.IsOut(a.point)) {
        continue;
      }
      detail::Interrupt interrupt;
      BRepExtrema_DistShapeShape measure(at, b.face, Extrema_ExtFlag_MIN, Extrema_ExtAlgo_Grad, interrupt.range());
      throw_if_cancelled();
      if (!measure.IsDone() || measure.NbSolution() == 0 || measure.Value() > within ||
          measure.SupportTypeShape2(1) != BRepExtrema_IsInFace) {
        continue;
      }
      double u = 0.0, v = 0.0;
      measure.ParOnFaceS2(1, u, v);
      gp_Pnt point;
      gp_Vec normal;
      BRepGProp_Face(b.face).Normal(u, v, point, normal);
      if (normal.Magnitude() > 1.0e-12 && a.normal.Dot(normal) < -0.5 * a.normal.Magnitude() * normal.Magnitude()) {
        return true;
      }
    }
  }
  return false;
}

// (mitcad#5072) The largest fuzzy value a join tries to take in two faces
// that lie on each other (slit_along_tool): ten times kNearContact, so
// that a fuzzy value never fills a groove that is part of the design.
constexpr double kSlitFuzzy = 10.0 * kNearContact;

// (mitcad#5072) Points inside a planar face for slit_along_tool: the
// probe's (probe_face: the middle of its parameters or a 4 x 4 grid over
// them), then, for each of its first 16 edges, the point 1e-3 mm off the
// edge's middle into the face (the plane's parameters are lengths). A
// face that is a narrow ring misses the grid: the start face of an
// extrusion of a wall outline 0.9 mm wide, 346.65 mm² in a box of
// 103.5 x 83 mm, had no probe point.
std::vector<gp_Pnt> slit_points(const TopoDS_Face& face) {
  constexpr double kInward = 1.0e-3;
  constexpr int kEdges = 16;
  std::vector<gp_Pnt> points;
  if (const std::optional<FaceProbe> probe = probe_face(face)) {
    points.push_back(probe->point);
  }
  const BRepAdaptor_Surface surface(face, false);
  int edges = 0;
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More() && edges < kEdges; it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    ++edges;
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (curve.IsNull()) {
      continue;
    }
    gp_Pnt2d middle;
    gp_Vec2d tangent;
    curve->D1(0.5 * (first + last), middle, tangent);
    if (tangent.Magnitude() < 1.0e-12) {
      continue;
    }
    const gp_Vec2d across = gp_Vec2d(-tangent.Y(), tangent.X()).Normalized() * kInward;
    for (const gp_Vec2d& side : {across, -across}) {
      const gp_Pnt2d uv = middle.Translated(side);
      const BRepClass_FaceClassifier on_face(face, uv, Precision::PConfusion());
      if (on_face.State() == TopAbs_IN) {
        points.push_back(surface.Value(uv.X(), uv.Y()));
        break;
      }
    }
  }
  return points;
}

// (mitcad#5072) Whether a piece of a join keeps two planar faces near the
// tool (`box`) that lie on each other: their outward normals opposite, the
// planes no more than kNearContact apart across the first face (their
// angle times its size, and the other plane's distance from its middle;
// a sketch solved within the file's noise tilts a wall's plane by 1e-9
// rad, and the planes' origins lie far apart), a point inside one of them
// (slit_points) within kNearContact of a point inside the other, and that
// point within kNearContact of the tool's faces `faces`. A join
// within an importer's tolerance keeps such faces where the tool's face
// and the target's lie on each other only within the file's noise: an
// extrusion started on a wall kept its start face and the whole wall
// 3.9e-7 mm apart inside the joined body, where the file's wall loses the
// start face's area. The other face is any planar face of the piece near
// the tool: the wall, far larger than the tool, has its own inner point
// far from it. Faces that only come near each other (a chord's flat face
// beside a cylinder, a groove 6.3 µm deep that the design keeps,
// mitcad#4868) or parallel faces farther apart are not such faces.
// `trace` (when tracing) notes each pair of planar faces facing each other
// within 1e-3 mm that is not taken, and the test it failed.
bool slit_along_tool(const TopoDS_Shape& piece, const TopoDS_Shape& faces, Bnd_Box box,
                     PhaseTrace* trace = nullptr) {
  box.Enlarge(kNearContact);
  // The planar faces near the tool with their planes, outward normals (the
  // surface's normal, the other way on a reversed face), middles (the box's
  // centre put on the plane) and sizes (the box's diagonal); a point inside
  // one is found only for the pairs the planes allow.
  struct Planar {
    TopoDS_Face face;
    gp_Pln plane;
    gp_Dir normal;
    Bnd_Box box;
    gp_Pnt middle;
    double size;
  };
  const auto note = [&](const char* why, double sine, double gap) {
    if (trace != nullptr && tracing()) {
      char text[160];
      std::snprintf(text, sizeof text, "slit pair not taken (%s): angle %.3g gap %.3g", why, sine, gap);
      trace->note(text);
    }
  };
  std::vector<Planar> planar;
  for (TopExp_Explorer it(piece, TopAbs_FACE); it.More(); it.Next()) {
    throw_if_cancelled();
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    Bnd_Box face_box;
    BRepBndLib::Add(face, face_box);
    if (face_box.IsOut(box)) {
      continue;
    }
    const gp_Ax3 frame = surface.Plane().Position();
    gp_Dir normal = frame.XDirection().Crossed(frame.YDirection());
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    double size = 0.0;
    gp_Pnt middle = frame.Location();
    if (!face_box.IsVoid()) {
      size = std::sqrt(face_box.SquareExtent());
      middle = gp_Pnt(0.5 * (face_box.CornerMin().XYZ() + face_box.CornerMax().XYZ()));
      const gp_Vec along_normal(normal);
      middle.Translate(along_normal * -along_normal.Dot(gp_Vec(frame.Location(), middle)));
    }
    const gp_Pln plane = surface.Plane();
    face_box.Enlarge(kNearContact);
    planar.push_back(Planar{face, plane, normal, face_box, middle, size});
  }
  detail::DistanceTo to_faces(faces, Extrema_ExtFlag_MIN);
  for (const Planar& a : planar) {
    // The points inside `a` (slit_points) and whether each lies along the
    // tool, found once for the first pair the planes allow.
    std::optional<std::vector<gp_Pnt>> points;
    std::vector<std::optional<bool>> along;
    for (const Planar& b : planar) {
      if (a.face.IsSame(b.face) || a.normal.Dot(b.normal) > 0.0 || a.box.IsOut(b.box)) {
        continue;
      }
      const double sine = a.normal.XYZ().CrossMagnitude(b.normal.XYZ());
      const double gap = b.plane.Distance(a.middle);
      if (sine > 1.0e-3 || gap > 1.0e-3) {
        continue;
      }
      if (sine * a.size > kNearContact || gap > kNearContact) {
        note("planes apart", sine, gap);
        continue;
      }
      if (!points) {
        points = slit_points(a.face);
        along.assign(points->size(), std::nullopt);
      }
      // What the points failed at, for the trace: none in the other face's
      // box, none of those along the tool, none of those on the other face.
      bool in_box = false;
      bool on_tool = false;
      for (std::size_t k = 0; k < points->size(); ++k) {
        const gp_Pnt& point = (*points)[k];
        if (b.box.IsOut(point)) {
          continue;
        }
        in_box = true;
        if (!along[k]) {
          along[k] = distance_to(point, to_faces) <= kNearContact;
        }
        if (!*along[k]) {
          continue;
        }
        on_tool = true;
        const TopoDS_Vertex at = BRepBuilderAPI_MakeVertex(point).Vertex();
        detail::Interrupt interrupt;
        BRepExtrema_DistShapeShape measure(at, b.face, Extrema_ExtFlag_MIN, Extrema_ExtAlgo_Grad,
                                           interrupt.range());
        throw_if_cancelled();
        if (measure.IsDone() && measure.NbSolution() > 0 && measure.Value() <= kNearContact &&
            measure.SupportTypeShape2(1) == BRepExtrema_IsInFace) {
          return true;
        }
      }
      note(points->empty() ? "no point inside"
           : !in_box       ? "no point in the other face's box"
           : !on_tool      ? "not along the tool"
                           : "no point on the other face",
           sine, gap);
    }
  }
  return false;
}

// A cut of one target within a tolerance (mitcad#235), for an importer
// whose bodies match a file's only within its geometric tolerance: where
// the exact cut fails (an error, an invalid result, faces the result's
// solids could not be built with, which the result then lacks, or pieces
// of the tool left inside the body: section edges of a stored body's
// neighbouring faces that end micrometres apart, where the tool lies on a
// face of the body, or edges left inside its faces where a section was
// lost, mitcad#2094, or a solid inside the tool kept, mitcad#4039), it is
// retried with the smallest fuzzy value up to `within` (fuzzy_steps) that
// gives a valid result of all its faces and keeps no wall thinner than
// `within` along the tool (thin_wall_along_tool, mitcad#4039; where every
// such value keeps one, the smallest that gives a valid result of all its
// faces). A cut that works exactly stays exact; where no fuzzy value works,
// the exact cut's result or error stands. `seen` gets the copy of the
// target the result was made from, `fuzzy` the fuzzy value it was made with
// (0 for the exact cut).
std::vector<detail::FaceNamer::Piece> cut_within(const Shape& target, int tag, const Shape& tool, int tool_tag,
                                                 double within, std::vector<TopoDS_Shape>& seen, PhaseTrace& trace,
                                                 double& fuzzy) {
  fuzzy = 0.0;
  bool lost = false;
  std::optional<std::vector<detail::FaceNamer::Piece>> exact;
  std::exception_ptr failure;
  try {
    exact = run_operation(BooleanOp::Cut, {{&target, tag}}, tool, tool_tag, true, &seen, true, nullptr, 0.0, &lost)
                .pieces();
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    failure = std::current_exception();
  }
  if (exact && !lost) {
    return *exact;
  }
  // (mitcad#4039) The first fuzzy result that lost nothing but keeps a wall
  // thinner than `within` along the tool (thin_wall_along_tool): taken
  // where no larger fuzzy value up to `within` leaves no such wall.
  struct Fit {
    std::vector<detail::FaceNamer::Piece> pieces;
    std::vector<TopoDS_Shape> seen;
    double step;
  };
  std::optional<Fit> first_fit;
  std::optional<TopoDS_Compound> tool_faces;
  const Bnd_Box tool_box = box_of(tool);
  for (const double step : fuzzy_steps(within)) {
    std::vector<TopoDS_Shape> fuzzy_seen;
    bool fuzzy_lost = false;
    try {
      std::vector<detail::FaceNamer::Piece> pieces =
          run_operation(BooleanOp::Cut, {{&target, tag}}, tool, tool_tag, true, &fuzzy_seen, true, nullptr, step,
                        &fuzzy_lost)
              .pieces();
      if (!fuzzy_lost) {
        if (!tool_faces) {
          tool_faces = faces_of(tool.occt());
        }
        const bool thin = std::any_of(pieces.begin(), pieces.end(), [&](const detail::FaceNamer::Piece& piece) {
          return thin_wall_along_tool(piece.shape->occt(), *tool_faces, tool_box, within);
        });
        if (!thin) {
          trace.note("cut fuzzy=" + std::to_string(step));
          seen = std::move(fuzzy_seen);
          fuzzy = step;
          return pieces;
        }
        trace.note("thin wall fuzzy=" + std::to_string(step));
        if (!first_fit) {
          first_fit = Fit{std::move(pieces), std::move(fuzzy_seen), step};
        }
      }
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
    }
  }
  if (first_fit) {
    trace.note("cut fuzzy=" + std::to_string(first_fit->step));
    seen = std::move(first_fit->seen);
    fuzzy = first_fit->step;
    return std::move(first_fit->pieces);
  }
  if (exact) {
    return *exact;
  }
  std::rethrow_exception(failure);
}

} // namespace

// The contacts of a new Extrude's tool (contact.cpp, mitcad#289).
bool detail::shapes_touch(const Shape& a, const Shape& b) { return touches(a, b); }

// Whether a join's piece left apart touches the target's (contact.cpp,
// mitcad#6061).
bool detail::shapes_touch_within(const Shape& a, const Shape& b, double distance) {
  const ContactScope scope(distance);
  return touches(a, b);
}

// The proof that a cut or an intersection the kernel left without the
// common material is wrong (mitcad#2860, mitcad#4589), for its tests.
bool detail::shapes_overlap(const Shape& target, const Shape& tool) { return overlaps(target, tool); }

bool detail::comes_loose(const Shape& target, const Shape& piece, const Shape& tool, double reach) {
  int solids = 0;
  for (TopExp_Explorer it(target.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  if (solids != 1 || shapes_touch_within(piece, tool, reach)) {
    return false;
  }
  // The faces of each shell reached from its first one over edges between
  // two faces.
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(target.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  for (TopExp_Explorer shell(target.occt(), TopAbs_SHELL); shell.More(); shell.Next()) {
    ShapeMap all;
    TopExp::MapShapes(shell.Current(), TopAbs_FACE, all);
    if (all.IsEmpty()) {
      continue;
    }
    ShapeMap reached;
    reached.Add(all(1));
    for (int i = 1; i <= reached.Extent(); ++i) {
      const TopoDS_Shape face = reached(i);
      for (TopExp_Explorer edge(face, TopAbs_EDGE); edge.More(); edge.Next()) {
        const NCollection_List<TopoDS_Shape>& around = faces_of.FindFromKey(edge.Current());
        if (around.Extent() != 2) {
          continue;
        }
        for (const TopoDS_Shape& next : around) {
          reached.Add(next);
        }
      }
    }
    if (reached.Extent() < all.Extent()) {
      return false;
    }
  }
  return true;
}

namespace {

// (mitcad#3678) The join of solids that only touch, made by OCCT's gluing
// of shifted shapes (run_operation's `glue`: the faces' edges and vertices
// are intersected, no section curves of face pairs), and kept only where
// it is their union: one valid piece holding the tool and every target, no
// target holding material in common with the tool (overlaps: no ball
// inside both), and the piece of their volumes added up (within 1e-6, the
// integrals' noise as lies_within takes it: the reported vase's three
// copies, their rounding bands tangent to its spline face, came to 0.32
// mm3 of 438337). None otherwise. The copies of an emboss and its
// rounding that Optimized joins to a revolved vase (the material the
// features added) stand on the vase's spline face with the rounding's band
// tangent to it along the foot: the exact join left no solid at all (its
// section of the band and the face, tangent along a curve, is lost), where
// the copies merely touch the vase. A pattern built once glues its copies
// of added material this way first (glued_join, mitcad#3815). `apart`
// (glued_join's) leaves out the search for material in common.
std::optional<std::vector<detail::FaceNamer::Piece>> glued_union(
    const std::vector<std::pair<const Shape*, int>>& joined, const Shape& tool, int tool_tag, PhaseTrace& trace,
    bool apart = false) {
  std::vector<detail::FaceNamer::Piece> solids;
  try {
    solids = run_operation(BooleanOp::Join, joined, tool, tool_tag, true, nullptr, false, nullptr, 0.0, nullptr,
                           nullptr, false, true)
                 .pieces();
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception&) {
    trace.note("glued join failed");
    return std::nullopt;
  }
  trace.mark("glued");
  if (solids.size() != 1 || solids.front().sources.count(tool_tag) == 0 ||
      !std::all_of(joined.begin(), joined.end(),
                   [&](const auto& entry) { return solids.front().sources.count(entry.second) > 0; })) {
    trace.note("glued join: not one piece of them all");
    return std::nullopt;
  }
  for (const auto& entry : joined) {
    if (!apart && overlaps(*entry.first, tool)) {
      trace.note("glued join: the tool overlaps a target");
      return std::nullopt;
    }
  }
  trace.mark("overlaps");
  double expected = volume(tool);
  for (const auto& entry : joined) {
    expected += volume(*entry.first);
  }
  const double got = volume(*solids.front().shape);
  if (!(std::abs(got - expected) <= 1.0e-6 * std::max(1.0, std::abs(expected)))) {
    trace.note("glued join: volume " + std::to_string(got) + " of " + std::to_string(expected));
    return std::nullopt;
  }
  trace.mark("volumes");
  trace.note("glued join");
  return solids;
}

// The operation's pieces as OCCT's merge after it leaves them (boolean
// below joins what that leaves of faces on one surface). `made_locally`
// gets the pieces the local cut made (local_boolean_named).
// (mitcad#5777) `first_fuzzy` (fuzzy_first_join): a single target's join is
// first made with that fuzzy value and without the face merge, not exactly.
BooleanResult merged_boolean(BooleanOp op, const std::vector<const Shape*>& targets, const Shape& tool,
                             double within, std::vector<const Shape*>& made_locally, double first_fuzzy = 0.0) {
  for (const Shape* target : targets) {
    detail::require_surfaces(target->occt(), operation_name(op));
  }
  detail::require_surfaces(tool.occt(), operation_name(op));
  return detail::run(operation_name(op), [&] {
    PhaseTrace trace(std::string("whole-") + operation_name(op) + " targets=" + std::to_string(targets.size()));
    BooleanResult result;
    result.touched.assign(targets.size(), false);
    const Bnd_Box tool_box = box_of(tool);
    const int tool_tag = static_cast<int>(targets.size());
    const auto to_pieces = [tool_tag](const std::vector<detail::FaceNamer::Piece>& solids) {
      std::vector<BooleanPiece> pieces;
      for (const detail::FaceNamer::Piece& piece : solids) {
        BooleanPiece out{piece.shape, {}};
        for (int source : piece.sources) {
          if (source != tool_tag) {
            out.sources.push_back(static_cast<std::size_t>(source));
          }
        }
        pieces.push_back(std::move(out));
      }
      return pieces;
    };
    const auto pieces_of = [&](const detail::FaceNamer& namer) { return to_pieces(namer.pieces()); };

    if (op == BooleanOp::Join) {
      // (mitcad#6209) Balls that only touch their targets: nothing to
      // intersect, each body as it was (its faces no join merges).
      if (std::optional<BooleanResult> touching = detail::balls_touching(targets, tool, kContact)) {
        trace.note("balls touching=" + std::to_string(touching->pieces.size()));
        for (const BooleanPiece& piece : touching->pieces) {
          made_locally.push_back(piece.shape.get());
        }
        return std::move(*touching);
      }
      // How far a tool that touches nothing reaches: kNearContact, or the
      // caller's tolerance (mitcad#298).
      const double reach = std::max(kNearContact, within);
      // The join of `joined` with a fuzzy value: the first of `steps` from
      // `from` on that gives a result (a valid one: run_operation checks
      // it); the last failure when none does.
      const auto fuzzy_join = [&](const std::vector<std::pair<const Shape*, int>>& joined, double from) {
        const std::vector<double> steps = fuzzy_steps(reach);
        for (std::size_t s = 0; s < steps.size(); ++s) {
          if (steps[s] < from) {
            continue;
          }
          try {
            detail::FaceNamer namer =
                run_operation(op, joined, tool, tool_tag, true, nullptr, false, nullptr, steps[s]);
            trace.note("fuzzy=" + std::to_string(steps[s]));
            return namer;
          } catch (const Cancelled&) {
            throw;
          } catch (...) {
            if (s + 1 == steps.size()) {
              throw;
            }
          }
        }
        return run_operation(op, joined, tool, tool_tag, true, nullptr, false, nullptr, reach);
      };
      // Within a tolerance, an exact join that leaves more edges of zero
      // length (tiny_edges) than its operands had, `allowed`, is tried again
      // with the smallest fuzzy value that leaves no more than they had: the
      // fuzzy value merges the vertices that lie within it of each other
      // (mitcad#326). None when no fuzzy value does; the exact join stays.
      const auto operands_tiny = [&](const std::vector<std::pair<const Shape*, int>>& joined) {
        int count = tiny_edges(tool.occt());
        for (const auto& entry : joined) {
          count += tiny_edges(entry.first->occt());
        }
        return count;
      };
      const auto without_tiny_edges =
          [&](const std::vector<std::pair<const Shape*, int>>& joined,
              int allowed) -> std::optional<std::vector<detail::FaceNamer::Piece>> {
        for (const double step : fuzzy_steps(reach)) {
          std::vector<detail::FaceNamer::Piece> solids;
          try {
            solids = run_operation(op, joined, tool, tool_tag, true, nullptr, false, nullptr, step).pieces();
          } catch (const Cancelled&) {
            throw;
          } catch (...) {
            continue;
          }
          int count = 0;
          for (const detail::FaceNamer::Piece& piece : solids) {
            count += tiny_edges(piece.shape->occt());
          }
          if (count <= allowed) {
            trace.note("tiny edges fuzzy=" + std::to_string(step));
            return solids;
          }
        }
        return std::nullopt;
      };
      // Whether a piece of a join holds less volume than a target it merged
      // (loses_volume, mitcad#964); `copies` are the copies of `joined`'s
      // targets the operation worked on, in its order.
      const auto lost_volume = [&](const std::vector<detail::FaceNamer::Piece>& solids,
                                   const std::vector<std::pair<const Shape*, int>>& joined,
                                   const std::vector<TopoDS_Shape>& copies) {
        if (copies.size() != joined.size()) {
          return false;
        }
        for (const detail::FaceNamer::Piece& piece : solids) {
          if (piece.sources.count(tool_tag) == 0) {
            continue;
          }
          for (std::size_t k = 0; k < joined.size(); ++k) {
            if (piece.sources.count(joined[k].second) > 0 &&
                loses_volume(*joined[k].first, copies[k], *piece.shape)) {
              return true;
            }
          }
        }
        return false;
      };
      // (mitcad#5207) Within a tolerance, an exact join that leaves more
      // planar faces narrower than kNearContact (thin_faces) than its
      // operands had, `allowed`, is tried again with the smallest fuzzy
      // value whose result loses no face or volume, holds every target with
      // the tool and leaves no more of them: the fuzzy value takes the
      // tool's cap edge that far outside the target's face onto that face's
      // edge. None when no fuzzy value does; the exact join stays.
      const auto operands_thin = [&](const std::vector<std::pair<const Shape*, int>>& joined) {
        int count = thin_faces(tool.occt());
        for (const auto& entry : joined) {
          count += thin_faces(entry.first->occt());
        }
        return count;
      };
      const auto without_thin_faces =
          [&](const std::vector<std::pair<const Shape*, int>>& joined,
              int allowed) -> std::optional<std::vector<detail::FaceNamer::Piece>> {
        for (const double step : fuzzy_steps(reach)) {
          std::vector<TopoDS_Shape> copies;
          std::vector<detail::FaceNamer::Piece> solids;
          bool fuzzy_lost = false;
          try {
            solids = run_operation(op, joined, tool, tool_tag, true, &copies, false, nullptr, step, &fuzzy_lost)
                         .pieces();
          } catch (const Cancelled&) {
            throw;
          } catch (...) {
            continue;
          }
          const bool merges_all = std::all_of(joined.begin(), joined.end(), [&](const auto& entry) {
            return std::any_of(solids.begin(), solids.end(), [&](const detail::FaceNamer::Piece& piece) {
              return piece.sources.count(tool_tag) > 0 && piece.sources.count(entry.second) > 0;
            });
          });
          if (fuzzy_lost || !merges_all || lost_volume(solids, joined, copies)) {
            continue;
          }
          int count = 0;
          for (const detail::FaceNamer::Piece& piece : solids) {
            count += thin_faces(piece.shape->occt());
          }
          trace.note("thin faces fuzzy=" + std::to_string(step) + " thin=" + std::to_string(count) +
                     " allowed=" + std::to_string(allowed));
          if (count <= allowed) {
            return solids;
          }
        }
        return std::nullopt;
      };
      // A join that lost volume is wrong whatever the tolerance: it is
      // tried again with the smallest fuzzy value (fuzzy_steps, from
      // kNearContact) whose result merges every target with the tool and
      // loses none. None when no fuzzy value does; the exact join stays.
      const auto without_volume_loss = [&](const std::vector<std::pair<const Shape*, int>>& joined)
          -> std::optional<std::vector<detail::FaceNamer::Piece>> {
        for (const double step : fuzzy_steps(reach)) {
          std::vector<TopoDS_Shape> copies;
          std::vector<detail::FaceNamer::Piece> solids;
          try {
            solids = run_operation(op, joined, tool, tool_tag, true, &copies, false, nullptr, step).pieces();
          } catch (const Cancelled&) {
            throw;
          } catch (...) {
            continue;
          }
          const bool merges_all = std::all_of(joined.begin(), joined.end(), [&](const auto& entry) {
            return std::any_of(solids.begin(), solids.end(), [&](const detail::FaceNamer::Piece& piece) {
              return piece.sources.count(tool_tag) > 0 && piece.sources.count(entry.second) > 0;
            });
          });
          if (merges_all && !lost_volume(solids, joined, copies)) {
            trace.note("lost volume fuzzy=" + std::to_string(step));
            return solids;
          }
        }
        return std::nullopt;
      };
      // (mitcad#5621) Whether a join left out a solid of its tool: a point
      // inside the tool solid (tool_solid_points) that lies outside every
      // target `joined` lies outside every piece of the result too. A union
      // holds all of its tool. OCCT's exact union of an extrusion's four
      // blocks with a body dropped one block whole (warning of edges too
      // small): its side lay 1.8e-4 mm off a wall of the body and 7e-7 mm
      // off the edge where a step 0.00018 mm wide below that wall meets a
      // chamfer (faces the file's own body has), and the result was the
      // body with the other three blocks, valid and smaller by the block's
      // 626 mm3; with a fuzzy value of 1e-4 mm it is the file's. A tool
      // solid whose point lies in a target is left to lost_volume.
      const std::vector<gp_Pnt> tool_points = within > 0.0 ? tool_solid_points(tool.occt()) : std::vector<gp_Pnt>{};
      const auto drops_tool = [&](const std::vector<detail::FaceNamer::Piece>& solids,
                                  const std::vector<std::pair<const Shape*, int>>& joined) {
        std::vector<HeldPoints> targets_hold;
        targets_hold.reserve(joined.size());
        for (const auto& entry : joined) {
          targets_hold.emplace_back(entry.first->occt());
        }
        std::vector<HeldPoints> pieces_hold;
        pieces_hold.reserve(solids.size());
        for (const detail::FaceNamer::Piece& piece : solids) {
          if (piece.shape) {
            pieces_hold.emplace_back(piece.shape->occt());
          }
        }
        return std::any_of(tool_points.begin(), tool_points.end(), [&](const gp_Pnt& point) {
          const auto holds = [&](HeldPoints& solid) { return solid.holds(point); };
          return std::none_of(targets_hold.begin(), targets_hold.end(), holds) &&
                 std::none_of(pieces_hold.begin(), pieces_hold.end(), holds);
        });
      };
      // (mitcad#5717) Whether a piece of an exact join holding the tool has
      // a vertex detail::stretched_vertex finds stretched, with boolean()'s
      // reach (before the face merge, which the kernel's stretched corners
      // come before: the merge is not run twice on every join).
      const auto stretched_exact = [&](const std::vector<detail::FaceNamer::Piece>& solids,
                                       const std::vector<std::pair<const Shape*, int>>& joined) {
        std::vector<TopoDS_Shape> operands{tool.occt()};
        for (const auto& entry : joined) {
          operands.push_back(entry.first->occt());
        }
        for (const detail::FaceNamer::Piece& piece : solids) {
          if (piece.sources.count(tool_tag) == 0 || !piece.shape) {
            continue;
          }
          const double stretched = detail::stretched_vertex(piece.shape->occt(), operands,
                                                            std::max(within, detail::kUnusedReach));
          if (stretched > 0.0) {
            trace.note("exact join's vertex stretched to " + std::to_string(stretched));
            return true;
          }
        }
        return false;
      };
      // A join that left out a solid of its tool (drops_tool) is tried
      // again with the smallest fuzzy value up to the tolerance whose result
      // merges every target with the tool, loses no face or volume and
      // holds the whole tool: the fuzzy value takes the tool's side onto
      // the face it lies that close to. None when no fuzzy value does; the
      // exact join stays.
      const auto holding_tool = [&](const std::vector<std::pair<const Shape*, int>>& joined)
          -> std::optional<std::vector<detail::FaceNamer::Piece>> {
        for (const double step : fuzzy_steps(reach)) {
          std::vector<TopoDS_Shape> copies;
          std::vector<detail::FaceNamer::Piece> solids;
          bool fuzzy_lost = false;
          try {
            solids = run_operation(op, joined, tool, tool_tag, true, &copies, false, nullptr, step, &fuzzy_lost)
                         .pieces();
          } catch (const Cancelled&) {
            throw;
          } catch (...) {
            continue;
          }
          const bool merges_all = std::all_of(joined.begin(), joined.end(), [&](const auto& entry) {
            return std::any_of(solids.begin(), solids.end(), [&](const detail::FaceNamer::Piece& piece) {
              return piece.sources.count(tool_tag) > 0 && piece.sources.count(entry.second) > 0;
            });
          });
          if (fuzzy_lost || !merges_all || lost_volume(solids, joined, copies) || drops_tool(solids, joined)) {
            continue;
          }
          trace.note("tool held fuzzy=" + std::to_string(step));
          return solids;
        }
        return std::nullopt;
      };
      // (mitcad#3678) The join of solids that only touch, glued
      // (glued_union).
      const auto glued_join = [&](const std::vector<std::pair<const Shape*, int>>& joined) {
        return glued_union(joined, tool, tool_tag, trace);
      };
      // (mitcad#4392) Within a tolerance, a face of the tool that touches a
      // face of a target along a line, the two a little more than their
      // tolerances apart or overlapping there but within `within`
      // (tangent_contact_gap): the exact join works the contact out as two
      // section lines and keeps the band between them as faces of their
      // own, where the file's join has the line. A sweep's end cap on a
      // plane tangent to a rod of radius 8 whose top the replay's earlier
      // items left 5.9 µm above that plane kept a strip of the cap 0.0195 mm
      // wide (2 sqrt(2 · 8 · 5.9e-6)) and a sliver of a side. The join is
      // made again with the smallest fuzzy value from that gap on that gives
      // a valid result of all its faces holding the targets, and taken where
      // it has as many solids as the exact join (`exact`) with fewer faces
      // (the band gone into the line); none otherwise, and the exact join
      // stands.
      const auto along_tangent_line =
          [&](const std::vector<std::pair<const Shape*, int>>& joined,
              const std::vector<detail::FaceNamer::Piece>& exact)
          -> std::optional<std::vector<detail::FaceNamer::Piece>> {
        if (within <= 0.0) {
          return std::nullopt;
        }
        const double gap = tangent_contact_gap(joined, tool, within);
        trace.note("tangent contact gap=" + std::to_string(gap));
        if (!(gap > 0.0)) {
          return std::nullopt;
        }
        const auto faces_of = [](const std::vector<detail::FaceNamer::Piece>& pieces) {
          int faces = 0;
          for (const detail::FaceNamer::Piece& piece : pieces) {
            faces += piece.shape->face_count();
          }
          return faces;
        };
        for (const double step : fuzzy_steps(reach)) {
          if (step < gap) {
            continue;
          }
          bool fuzzy_lost = false;
          std::vector<detail::FaceNamer::Piece> solids;
          try {
            solids = run_operation(op, joined, tool, tool_tag, true, nullptr, false, nullptr, step, &fuzzy_lost)
                         .pieces();
          } catch (const Cancelled&) {
            throw;
          } catch (...) {
            continue;
          }
          const bool holds = std::any_of(solids.begin(), solids.end(), [&](const detail::FaceNamer::Piece& piece) {
            return std::any_of(piece.sources.begin(), piece.sources.end(),
                               [&](int source) { return source != tool_tag; });
          });
          trace.note("tangent contact fuzzy=" + std::to_string(step) + " solids=" + std::to_string(solids.size()) +
                     " faces=" + std::to_string(faces_of(solids)) + " exact solids=" + std::to_string(exact.size()) +
                     " faces=" + std::to_string(faces_of(exact)) + (fuzzy_lost ? " lost" : "") +
                     (holds ? "" : " not holding"));
          if (fuzzy_lost || !holds) {
            continue;
          }
          if (solids.size() == exact.size() && faces_of(solids) < faces_of(exact)) {
            trace.note("tangent contact gap=" + std::to_string(gap) + " fuzzy=" + std::to_string(step));
            return solids;
          }
          return std::nullopt;
        }
        return std::nullopt;
      };
      // (mitcad#5072) Within a tolerance, a piece holding the tool that
      // keeps two planar faces on each other, opposite and no more than
      // kNearContact apart, one along the tool (slit_along_tool): a face
      // of the tool and the target's face it was to lie on, kept apart
      // where they lie on each other only within the file's noise. An
      // extrusion started on a wall kept its start face (346.65 mm²) and
      // the whole wall 3.9e-7 mm apart inside the joined body, where the
      // file's join leaves the wall without the start face's area. The
      // join is made again with the smallest fuzzy value up to kSlitFuzzy
      // that gives a valid result of all its faces holding the targets,
      // with as many solids as the exact join (`exact`) and no such faces;
      // none otherwise, and the exact join stands. A groove the design
      // keeps (mitcad#4868) has no such faces and is not filled.
      std::optional<TopoDS_Compound> join_tool_faces;
      const auto keeps_slit = [&](const std::vector<detail::FaceNamer::Piece>& pieces) {
        return std::any_of(pieces.begin(), pieces.end(), [&](const detail::FaceNamer::Piece& piece) {
          if (piece.sources.count(tool_tag) == 0) {
            return false;
          }
          if (!join_tool_faces) {
            join_tool_faces = faces_of(tool.occt());
          }
          return slit_along_tool(piece.shape->occt(), *join_tool_faces, tool_box, &trace);
        });
      };
      const auto without_slit =
          [&](const std::vector<std::pair<const Shape*, int>>& joined,
              const std::vector<detail::FaceNamer::Piece>& exact)
          -> std::optional<std::vector<detail::FaceNamer::Piece>> {
        if (within <= 0.0 || !keeps_slit(exact)) {
          return std::nullopt;
        }
        trace.note("slit along the tool");
        for (const double step : fuzzy_steps(std::min(reach, kSlitFuzzy))) {
          bool fuzzy_lost = false;
          std::vector<detail::FaceNamer::Piece> solids;
          try {
            solids = run_operation(op, joined, tool, tool_tag, true, nullptr, false, nullptr, step, &fuzzy_lost)
                         .pieces();
          } catch (const Cancelled&) {
            throw;
          } catch (...) {
            trace.note("slit fuzzy=" + std::to_string(step) + " failed");
            continue;
          }
          const bool holds = std::any_of(solids.begin(), solids.end(), [&](const detail::FaceNamer::Piece& piece) {
            return std::any_of(piece.sources.begin(), piece.sources.end(),
                               [&](int source) { return source != tool_tag; });
          });
          if (fuzzy_lost || !holds || solids.size() != exact.size() || keeps_slit(solids)) {
            trace.note("slit fuzzy=" + std::to_string(step) + " not taken:" + (fuzzy_lost ? " lost" : "") +
                       (holds ? "" : " not holding") + " solids=" + std::to_string(solids.size()) + "/" +
                       std::to_string(exact.size()));
            continue;
          }
          trace.note("slit fuzzy=" + std::to_string(step));
          return solids;
        }
        return std::nullopt;
      };
      // (mitcad#2384) Whether the pieces of a join that hold the tool do
      // not reach as far as the tool or a target they merged, by more than
      // kReachSlack (or four times the caller's tolerance): a union reaches
      // at least as far as each body it joins in every direction (a body's
      // farthest point lies on the union's boundary, or inside another body
      // that reaches farther). The geometry kernel's union of a loft with
      // its mirror image (GitHub mitcad/Mitcad#641) kept the loft alone:
      // the section of the two sides ended 4 micrometres short of the point
      // where they share their tangent plane, so the mirror image's side
      // was not cut there and was classified inside the loft as a whole. A
      // valid solid of the loft's volume, merged with the tool by the faces
      // they share, which the volume check (lost_volume) cannot tell from
      // the union. The boxes OCCT keeps are looked at first; a body that
      // reaches past them is measured again with tight boxes.
      const auto lost_reach = [&](const std::vector<detail::FaceNamer::Piece>& solids,
                                  const std::vector<std::pair<const Shape*, int>>& joined) {
        std::vector<const Shape*> operands{&tool};
        std::vector<TopoDS_Shape> holding;
        Bnd_Box held;
        for (const detail::FaceNamer::Piece& piece : solids) {
          if (piece.sources.count(tool_tag) == 0) {
            continue;
          }
          holding.push_back(piece.shape->occt());
          held.Add(box_of(*piece.shape));
          for (const auto& [target, i] : joined) {
            if (piece.sources.count(i) > 0 && std::find(operands.begin(), operands.end(), target) == operands.end()) {
              operands.push_back(target);
            }
          }
        }
        if (holding.empty()) {
          return false;
        }
        const double slack = std::max(kReachSlack, 4.0 * within);
        std::vector<const Shape*> past;
        for (const Shape* operand : operands) {
          if (reaches_past(operand == &tool ? tool_box : box_of(*operand), held, slack)) {
            past.push_back(operand);
          }
        }
        if (past.empty()) {
          return false;
        }
        Bnd_Box tight;
        for (const TopoDS_Shape& shape : holding) {
          tight.Add(tight_box_of(shape));
        }
        return std::any_of(past.begin(), past.end(), [&](const Shape* operand) {
          return reaches_past(tight_box_of(operand->occt()), tight, slack);
        });
      };
      // A join whose pieces lost reach (lost_reach) is wrong: it fails in
      // words rather than leave out part of a body without a word.
      const auto refuse_lost_reach = [] {
        throw std::runtime_error(
            "the join leaves out part of a body it joins: the geometry kernel's union does not reach as far as the "
            "body (where their faces meet tangentially, the kernel may not find where they cross)");
      };
      // Only the targets the tool touches: fusing all of them would also
      // merge targets that overlap each other but not the tool.
      std::vector<std::pair<const Shape*, int>> near;
      Bnd_Box join_box = tool_box;
      join_box.Enlarge(reach);
      for (std::size_t i = 0; i < targets.size(); ++i) {
        if (!join_box.IsOut(box_of(*targets[i]))) {
          near.emplace_back(targets[i], static_cast<int>(i));
        }
      }
      if (near.empty()) {
        return result;
      }
      // One target near the tool is fused with it first, and the result
      // tells whether they touch: when a solid of it holds the target with
      // the tool, that union is the join and nothing needs measuring.
      // Several targets near the tool are measured first (touches) and only
      // those touched are fused: fusing all of them took many times as long
      // as the join itself (a large body and four small ones near the tool:
      // 9 s instead of 0.5 s), and when the tool touched two of them the
      // result could not tell, so they were fused again.
      if (near.size() == 1) {
        std::vector<detail::FaceNamer::Piece> solids;
        std::vector<TopoDS_Shape> copies;
        try {
          // (mitcad#5777) A caller's first fuzzy value (fuzzy_first_join): the
          // join made as without_volume_loss makes it with that value once
          // the merge broke it (no merge, no holes set aside), the run the
          // exact try and the merged one came to.
          if (first_fuzzy > 0.0) {
            trace.note("first fuzzy=" + std::to_string(first_fuzzy));
            solids = run_operation(op, near, tool, tool_tag, false, &copies, false, nullptr, first_fuzzy).pieces();
          } else {
            solids = run_operation(op, near, tool, tool_tag, true, &copies).pieces();
          }
        } catch (const Cancelled&) {
          throw;
        } catch (...) {
          // Measured below; the union then fails again if it must.
          solids.clear();
        }
        const int target = near.front().second;
        // A target the tool swallows has no face left: measured below.
        const auto merges = [&](const std::vector<detail::FaceNamer::Piece>& pieces) {
          return std::any_of(pieces.begin(), pieces.end(), [&](const auto& piece) {
            return piece.sources.count(tool_tag) > 0 && piece.sources.count(target) > 0;
          });
        };
        const bool merged = merges(solids);
        // (Traced, mitcad#6127: some 8 s of a dense drawing's raise passed
        // here, in none of the phases the trace named.)
        trace.mark("one-target");
        if (merged && lost_volume(solids, near, copies)) {
          if (std::optional<std::vector<detail::FaceNamer::Piece>> fuzzy = without_volume_loss(near)) {
            solids = std::move(*fuzzy);
          }
        }
        trace.mark("lost-volume");
        if (merged && lost_reach(solids, near)) {
          refuse_lost_reach();
        }
        trace.mark("lost-reach");
        if (merged && within > 0.0) {
          int count = 0;
          for (const detail::FaceNamer::Piece& piece : solids) {
            count += tiny_edges(piece.shape->occt());
          }
          const int allowed = operands_tiny(near);
          if (count > allowed) {
            std::optional<std::vector<detail::FaceNamer::Piece>> fuzzy = without_tiny_edges(near, allowed);
            if (fuzzy && merges(*fuzzy)) {
              solids = std::move(*fuzzy);
            }
          }
          // (mitcad#5207) A face of the tool's cap left nanometres wide.
          int thin = 0;
          for (const detail::FaceNamer::Piece& piece : solids) {
            thin += thin_faces(piece.shape->occt());
          }
          if (thin > 0) {
            const int thin_allowed = operands_thin(near);
            if (thin > thin_allowed) {
              std::optional<std::vector<detail::FaceNamer::Piece>> fuzzy = without_thin_faces(near, thin_allowed);
              if (fuzzy && merges(*fuzzy)) {
                solids = std::move(*fuzzy);
              }
            }
          }
          trace.mark("small-parts");
          // (mitcad#4392) A contact along a line within the tolerance.
          std::optional<std::vector<detail::FaceNamer::Piece>> along = along_tangent_line(near, solids);
          if (along && merges(*along)) {
            solids = std::move(*along);
          }
          trace.mark("tangent");
          // (mitcad#5072) A slit along the tool within the tolerance.
          std::optional<std::vector<detail::FaceNamer::Piece>> closed = without_slit(near, solids);
          if (closed && merges(*closed)) {
            solids = std::move(*closed);
          }
          trace.mark("slit");
          // (mitcad#5621) A solid of the tool left out.
          if (drops_tool(solids, near)) {
            if (std::optional<std::vector<detail::FaceNamer::Piece>> held = holding_tool(near)) {
              solids = std::move(*held);
            }
          }
          trace.mark("tool-held");
        }
        // (mitcad#5717) An exact join with a corner boolean() refuses as
        // stretched (detail::stretched_vertex) where the tool only touches
        // the target: the join made again by gluing (glued_join, OCCT's
        // gluing of shapes that only touch: no section curves of face
        // pairs), taken only where it is their union. A spout extruded from
        // a loft's start face (a circle of radius 9), its side and the
        // loft's B-spline side meeting along that circle only, got a section
        // curve of that circle 18 mm off it (the kernel's face/face
        // intersection of the two surfaces where both end), and the closing
        // vertex of that curve grew to 13.9 mm; glued, the two make one
        // valid solid of both volumes with every tolerance 1e-7. Where the
        // tool overlaps the target the gluing is not their union and the
        // exact join stands, refused as before. (mitcad#5788) Port patch
        // 5788 mends that spout's section (the walking line's end on the
        // spout's closed, non-periodic side took the far end of its range),
        // and its exact join is no longer stretched; the gluing stays for
        // other corners the check refuses.
        if (merged && stretched_exact(solids, near)) {
          if (std::optional<std::vector<detail::FaceNamer::Piece>> glued = glued_join(near)) {
            trace.note("stretched exact join: glued");
            solids = std::move(*glued);
          }
        }
        if (merged) {
          for (const detail::FaceNamer::Piece& piece : solids) {
            if (piece.sources.count(tool_tag) == 0) {
              continue; // a solid the tool does not reach, as it was
            }
            BooleanPiece out{piece.shape, {}};
            for (int source : piece.sources) {
              if (source != tool_tag) {
                out.sources.push_back(static_cast<std::size_t>(source));
                result.touched[static_cast<std::size_t>(source)] = true;
              }
            }
            result.pieces.push_back(std::move(out));
          }
          return result;
        }
      }
      trace.mark("first");
      std::vector<std::pair<const Shape*, int>> joined;
      for (const auto& [target, i] : near) {
        if (touches(*target, tool)) {
          joined.emplace_back(target, i);
          result.touched[static_cast<std::size_t>(i)] = true;
        }
      }
      trace.mark("touches");
      if (joined.empty()) {
        // Geometry the file stores differs from the model's by a few
        // nanometres (a circle projected from an edge into a sketch is
        // that far off the edge's own circle): a tool that far from a body
        // joins it, as the file's own join does. The targets within
        // kNearContact are fused with a fuzzy value that wide (the faces
        // between them are not reduced), and a target joins where the tool
        // merged with it. This is the failure path only (no target touched
        // within kContact), and tools farther away are as untouched as
        // before. A caller's tolerance (`within`, mitcad#298) widens this
        // to bodies that match a file's within it: each target is fused
        // with the smallest fuzzy value (fuzzy_steps) that merges it.
        std::vector<std::pair<const Shape*, int>> close;
        {
          const ContactScope scope(reach);
          for (const auto& [target, i] : near) {
            if (touches(*target, tool)) {
              close.emplace_back(target, i);
            }
          }
        }
        double fuzzy = kNearContact;
        for (const auto& entry : close) {
          const Shape* const target = entry.first;
          const int i = entry.second;
          for (const double step : fuzzy_steps(reach)) {
            if (step < fuzzy && step < reach) {
              continue;
            }
            std::vector<detail::FaceNamer::Piece> solids;
            try {
              solids =
                  run_operation(op, {{target, i}}, tool, tool_tag, true, nullptr, false, nullptr, step).pieces();
            } catch (const Cancelled&) {
              throw;
            } catch (...) {
              continue;
            }
            const bool merged = std::any_of(solids.begin(), solids.end(), [&](const auto& piece) {
              return piece.sources.count(tool_tag) > 0 && piece.sources.count(i) > 0;
            });
            if (merged) {
              joined.emplace_back(target, i);
              result.touched[static_cast<std::size_t>(i)] = true;
              fuzzy = std::max(fuzzy, step);
              break;
            }
          }
        }
        trace.note("near-contact fuzzy=" + std::to_string(fuzzy));
        if (joined.empty()) {
          return result;
        }
        result.pieces = pieces_of(fuzzy_join(joined, fuzzy));
        return result;
      }
      if (within <= 0.0) {
        std::vector<TopoDS_Shape> copies;
        std::vector<detail::FaceNamer::Piece> solids =
            run_operation(op, joined, tool, tool_tag, true, &copies).pieces();
        // A join of targets the tool touches that gives no solid at all is
        // wrong as one that lost volume is (mitcad#1273: a nut inside a
        // threaded carriage, micrometres from the thread's vertices).
        if (solids.empty() || lost_volume(solids, joined, copies)) {
          if (std::optional<std::vector<detail::FaceNamer::Piece>> fuzzy = without_volume_loss(joined)) {
            solids = std::move(*fuzzy);
          }
        }
        if (solids.empty()) {
          if (std::optional<std::vector<detail::FaceNamer::Piece>> glued = glued_join(joined)) {
            solids = std::move(*glued);
          }
        }
        if (solids.empty()) {
          throw std::runtime_error("the join gave an empty result");
        }
        if (lost_reach(solids, joined)) {
          refuse_lost_reach();
        }
        result.pieces = to_pieces(solids);
        return result;
      }
      // Within a tolerance (mitcad#298), for bodies that match a file's
      // only within it: an exact join that fails (its result invalid, where
      // the operands meet within that noise) is retried with the smallest
      // fuzzy value that gives a valid result.
      std::vector<BooleanPiece> exact;
      bool lost = false;
      std::vector<TopoDS_Shape> exact_copies;
      std::vector<detail::FaceNamer::Piece> exact_solids;
      try {
        exact_solids =
            run_operation(op, joined, tool, tool_tag, true, &exact_copies, true, nullptr, 0.0, &lost).pieces();
        exact = to_pieces(exact_solids);
      } catch (const Cancelled&) {
        throw;
      } catch (...) {
        trace.note("exact join failed: fuzzy");
        result.pieces = pieces_of(fuzzy_join(joined, 0.0));
        return result;
      }
      if (!lost && lost_volume(exact_solids, joined, exact_copies)) {
        if (std::optional<std::vector<detail::FaceNamer::Piece>> fuzzy = without_volume_loss(joined)) {
          result.pieces = to_pieces(*fuzzy);
          return result;
        }
      }
      // (mitcad#5621) A solid of the tool left out.
      if (!lost && drops_tool(exact_solids, joined)) {
        if (std::optional<std::vector<detail::FaceNamer::Piece>> held = holding_tool(joined)) {
          result.pieces = to_pieces(*held);
          return result;
        }
      }
      if (!lost && lost_reach(exact_solids, joined)) {
        refuse_lost_reach();
      }
      // An exact join that could not build its solids of all the faces
      // (OCCT cannot orient them and leaves faces unused: no solid at all,
      // where the tool lies on a face of the body and its sides meet the
      // body's faces micrometres apart, mitcad#235) is retried with the
      // smallest fuzzy value that builds a solid of the targets and the
      // tool with every face; where none does, the exact result stands.
      const auto holds_targets = [](const std::vector<BooleanPiece>& pieces) {
        return std::any_of(pieces.begin(), pieces.end(),
                           [](const BooleanPiece& piece) { return !piece.sources.empty(); });
      };
      if (lost || !holds_targets(exact)) {
        for (const double step : fuzzy_steps(reach)) {
          bool fuzzy_lost = false;
          std::vector<BooleanPiece> pieces;
          try {
            pieces = pieces_of(
                run_operation(op, joined, tool, tool_tag, true, nullptr, false, nullptr, step, &fuzzy_lost));
          } catch (const Cancelled&) {
            throw;
          } catch (...) {
            continue;
          }
          if (!fuzzy_lost && holds_targets(pieces)) {
            trace.note("lost faces fuzzy=" + std::to_string(step));
            result.pieces = std::move(pieces);
            return result;
          }
        }
      }
      // A tool solid the exact join leaves on its own that comes within
      // the tolerance of a target (it touches the target only along an
      // edge, its face a few micrometres off the target's) joins it too:
      // the targets near such solids are fused with the smallest fuzzy
      // value that merges every one of them. Solids farther away stay
      // apart, and a join that merged everything is the exact one.
      int strays = 0;
      int close_strays = 0;
      std::vector<std::pair<const Shape*, int>> fused = joined;
      {
        const ContactScope scope(reach);
        for (const BooleanPiece& piece : exact) {
          if (!piece.sources.empty()) {
            continue;
          }
          ++strays;
          bool close = false;
          for (const auto& [target, i] : near) {
            if (touches(*target, *piece.shape)) {
              close = true;
              const bool listed = std::any_of(fused.begin(), fused.end(),
                                              [i = i](const auto& entry) { return entry.second == i; });
              if (!listed) {
                fused.emplace_back(target, i);
              }
            }
          }
          close_strays += close ? 1 : 0;
        }
      }
      trace.mark("strays");
      if (close_strays > 0) {
        for (const double step : fuzzy_steps(reach)) {
          std::vector<BooleanPiece> pieces;
          bool fuzzy_lost = false;
          try {
            pieces = pieces_of(
                run_operation(op, fused, tool, tool_tag, true, nullptr, false, nullptr, step, &fuzzy_lost));
          } catch (const Cancelled&) {
            throw;
          } catch (...) {
            continue;
          }
          const int left = static_cast<int>(std::count_if(
              pieces.begin(), pieces.end(), [](const BooleanPiece& piece) { return piece.sources.empty(); }));
          // (Not a result that lost the targets' solids or faces.)
          if (left <= strays - close_strays && !fuzzy_lost && holds_targets(pieces)) {
            trace.note("strays fuzzy=" + std::to_string(step));
            for (const auto& entry : fused) {
              result.touched[static_cast<std::size_t>(entry.second)] = true;
            }
            result.pieces = std::move(pieces);
            return result;
          }
        }
      }
      // (mitcad#4392) A contact along a line within the tolerance
      // (along_tangent_line).
      if (std::optional<std::vector<detail::FaceNamer::Piece>> fuzzy = along_tangent_line(joined, exact_solids)) {
        result.pieces = to_pieces(*fuzzy);
        return result;
      }
      // (mitcad#5072) A slit along the tool within the tolerance
      // (without_slit).
      if (std::optional<std::vector<detail::FaceNamer::Piece>> fuzzy = without_slit(joined, exact_solids)) {
        result.pieces = to_pieces(*fuzzy);
        return result;
      }
      int count = 0;
      for (const BooleanPiece& piece : exact) {
        count += tiny_edges(piece.shape->occt());
      }
      const int allowed = operands_tiny(joined);
      if (count > allowed) {
        if (const std::optional<std::vector<detail::FaceNamer::Piece>> fuzzy = without_tiny_edges(joined, allowed)) {
          result.pieces = to_pieces(*fuzzy);
          return result;
        }
      }
      // (mitcad#5207) A face of the tool's cap left nanometres wide.
      int thin = 0;
      for (const BooleanPiece& piece : exact) {
        thin += thin_faces(piece.shape->occt());
      }
      if (thin > 0) {
        const int thin_allowed = operands_thin(joined);
        if (thin > thin_allowed) {
          if (const std::optional<std::vector<detail::FaceNamer::Piece>> fuzzy =
                  without_thin_faces(joined, thin_allowed)) {
            result.pieces = to_pieces(*fuzzy);
            return result;
          }
        }
      }
      result.pieces = std::move(exact);
      return result;
    }

    for (std::size_t i = 0; i < targets.size(); ++i) {
      if (tool_box.IsOut(box_of(*targets[i]))) {
        continue;
      }
      // (mitcad#3167) A small tool cut into a body of many faces (a hole
      // into a rod threaded over a metre, about 16 000 faces) splits only
      // the body's faces near it (local_boolean_named): the operation on
      // the whole body, its face merge and its checks took longer than the
      // thread itself. The faces it did not reach stay as they are, so
      // nothing of them is merged or checked again. Where it cannot be
      // done so, the cut below runs on the whole body.
      if (op == BooleanOp::Cut && within <= 0.0 && targets[i]->face_count() >= detail::local_cut_faces()) {
        if (const ShapePtr near =
                detail::local_boolean_named(*targets[i], tool, detail::LocalOperation::Cut, "the cut")) {
          trace.note("local cut");
          made_locally.push_back(near.get());
          result.touched[i] = true;
          result.pieces.push_back({near, {i}});
          continue;
        }
      }
      if (op == BooleanOp::Cut) {
        bool changed = false;
        if (const auto tiled = tiled_cut(*targets[i], static_cast<int>(i), tool, tool_tag, changed)) {
          if (changed) {
            result.touched[i] = true;
            for (const detail::FaceNamer::Piece& piece : *tiled) {
              result.pieces.push_back({piece.shape, {i}});
            }
          }
          continue;
        }
      }
      std::vector<TopoDS_Shape> seen;
      std::vector<detail::FaceNamer::Piece> solids;
      // The fuzzy value the operation was made with (0 for an exact one).
      double fuzzy = 0.0;
      if (op == BooleanOp::Cut && within > 0.0) {
        // (mitcad#2930) A cut within a tolerance that comes out invalid
        // because its tool runs along a face's seam is made again on the
        // target with those faces' seams moved opposite the tool
        // (seams_moved_from). (Not the exact operation: there a part's cut
        // so retried came out 0.085 mm off the stored body its own failure
        // path had given.)
        try {
          solids = cut_within(*targets[i], static_cast<int>(i), tool, tool_tag, within, seen, trace, fuzzy);
        } catch (const std::runtime_error& error) {
          const ShapePtr moved = std::string(error.what()).find("right on its seam") != std::string::npos
                                     ? seams_moved_from(*targets[i], tool)
                                     : nullptr;
          if (!moved) {
            throw;
          }
          trace.note("seams moved");
          seen.clear();
          solids = cut_within(*moved, static_cast<int>(i), tool, tool_tag, within, seen, trace, fuzzy);
        }
      } else {
        bool unused = false;
        // (mitcad#2756) A cut also tells whether it lost the section of a
        // face pair (run_operation's `lost`: faces its solids could not be
        // built with, faces or edges left inside the result that its
        // operands did not have), as the importer's cut within a tolerance
        // does (cut_within, mitcad#2094).
        bool lost = false;
        bool* const lost_out = op == BooleanOp::Cut ? &lost : nullptr;
        solids = run_operation(op, {{targets[i], static_cast<int>(i)}}, tool, tool_tag, true, &seen, true, nullptr,
                               0.0, lost_out, &unused)
                     .pieces();
        // (mitcad#1278) An operation OCCT left pieces of unused is wrong
        // whatever the tolerance, as a join is (pattern.cpp's union): two
        // copies of a plate whose side walls lie 1e-4 mm apart, one cut by
        // the other, came out whole and as nothing, and their intersection
        // empty. It is made again with the smallest fuzzy value from
        // kUnusedStart up to kUnusedReach (or the caller's tolerance) that
        // leaves nothing unused; where none does, the exact one stands.
        // So is a cut that lost a section (mitcad#2756): a Circular Pattern
        // of two crossing triangular coil cuts on one diameter, whose groove
        // bottoms touch tangentially where they cross, kept a diagonal
        // segment of a groove in the body without a word; the fuzzy cut
        // taken is the first that neither leaves pieces unused nor loses a
        // section.
        if (unused || lost) {
          for (const double step : fuzzy_steps_from(detail::kUnusedStart, std::max(within, detail::kUnusedReach))) {
            std::vector<TopoDS_Shape> fuzzy_seen;
            std::vector<detail::FaceNamer::Piece> fuzzy_solids;
            bool fuzzy_unused = false;
            bool fuzzy_lost = false;
            try {
              fuzzy_solids = run_operation(op, {{targets[i], static_cast<int>(i)}}, tool, tool_tag, true,
                                           &fuzzy_seen, false, nullptr, step, lost_out ? &fuzzy_lost : nullptr,
                                           &fuzzy_unused)
                                 .pieces();
            } catch (const Cancelled&) {
              throw;
            } catch (...) {
              continue;
            }
            if (!fuzzy_unused && !fuzzy_lost) {
              trace.note("unused pieces fuzzy=" + std::to_string(step));
              solids = std::move(fuzzy_solids);
              seen = std::move(fuzzy_seen);
              fuzzy = step;
              break;
            }
          }
          // (mitcad#2849) Where no fuzzy value helps either, the exact
          // operation on the target with the seams of its faces that reach
          // across them without a seam edge turned away from the tool
          // (seams_turned_from): the cut of a coil crossing a rod side's
          // seam lost the section there, and found it on the turned faces.
          if (fuzzy == 0.0) {
            if (const ShapePtr turned = seams_turned_from(*targets[i], tool)) {
              std::vector<TopoDS_Shape> turned_seen;
              std::vector<detail::FaceNamer::Piece> turned_solids;
              bool turned_unused = false;
              bool turned_lost = false;
              try {
                turned_solids = run_operation(op, {{turned.get(), static_cast<int>(i)}}, tool, tool_tag, true,
                                              &turned_seen, true, nullptr, 0.0, lost_out ? &turned_lost : nullptr,
                                              &turned_unused)
                                    .pieces();
              } catch (const Cancelled&) {
                throw;
              } catch (...) {
                turned_seen.clear();
              }
              if (!turned_seen.empty() && !turned_unused && !turned_lost) {
                trace.note("seams turned");
                solids = std::move(turned_solids);
                seen = std::move(turned_seen);
              }
            }
          }
        }
      }
      // A cut's single piece that is the target's boundary as it was is the
      // target unchanged (a tool touching a face shares the face but removes
      // nothing; target_changed); no piece
      // at all is a target cut away completely, or one the tool of an
      // intersection does not reach. An intersection's piece is its result
      // whatever its volume: one equal to the whole target is a target
      // lying wholly inside the tool, and the intersection is the target,
      // with its names (mitcad#1534; a tool touching only a face leaves no
      // piece of an intersection).
      bool changed = solids.empty() ? op == BooleanOp::Cut : solids.size() > 1;
      trace.mark("op");
      if (solids.size() == 1) {
        changed = op == BooleanOp::Intersect ||
                  target_changed(*targets[i], seen.front(), *solids.front().shape, fuzzy);
      }
      trace.mark("volume");
      // A cut that removes nothing from a target with a stepping seam
      // (reseamed) is tried on the target rebuilt with straight seams.
      if (!changed && op == BooleanOp::Cut) {
        if (const ShapePtr straight = reseamed(*targets[i])) {
          std::vector<TopoDS_Shape> straight_seen;
          double straight_fuzzy = 0.0;
          std::vector<detail::FaceNamer::Piece> straight_solids =
              within > 0.0 ? cut_within(*straight, static_cast<int>(i), tool, tool_tag, within, straight_seen, trace,
                                        straight_fuzzy)
                           : run_operation(op, {{straight.get(), static_cast<int>(i)}}, tool, tool_tag, true,
                                           &straight_seen)
                                 .pieces();
          const bool straight_changed =
              straight_solids.size() != 1 ||
              target_changed(*straight, straight_seen.front(), *straight_solids.front().shape, straight_fuzzy);
          if (straight_changed) {
            trace.note("reseamed");
            solids = std::move(straight_solids);
            changed = true;
          }
        }
      }
      // (mitcad#2860) A cut that removes nothing, or an intersection that
      // keeps nothing, of solids that hold material in common (overlaps: a
      // point of one's faces lies inside the other) lost the section of
      // their faces: the kernel did not find where they cross, left the
      // faces whole and classified each one inside or outside the other
      // as a whole. Two bowls revolved from one spline profile about
      // perpendicular axes, their apexes (each face's pole) at one point,
      // their walls crossing on a loop through it: the cut left the target
      // as it was (and Combine took the tool away), the intersection was
      // empty ("do not intersect"). Such an operation is made again with
      // the smallest fuzzy value from kUnusedStart up to kUnusedReach (or
      // the caller's tolerance) that changes the target, leaves nothing
      // unused and loses no section, as an operation that left pieces
      // unused is (above); where none does, it fails in words rather than
      // give a result without the common material. A cut within a
      // tolerance (the importer's, cut_within) keeps its own retries.
      // (The bowls themselves combine right since OCCT port patch 2934,
      // mitcad#2934: the section was found, but a line's end at one wall's
      // pole got an arbitrary angle and that wall was split wrongly.)
      const bool missed = op == BooleanOp::Cut ? !changed : solids.empty();
      if (missed && within <= 0.0 && has_solid(*targets[i]) && has_solid(tool) && overlaps(*targets[i], tool)) {
        trace.note("overlapping bodies left as they were");
        bool found = false;
        for (const double step : fuzzy_steps_from(detail::kUnusedStart, detail::kUnusedReach)) {
          std::vector<TopoDS_Shape> fuzzy_seen;
          std::vector<detail::FaceNamer::Piece> fuzzy_solids;
          bool fuzzy_unused = false;
          bool fuzzy_lost = false;
          try {
            fuzzy_solids = run_operation(op, {{targets[i], static_cast<int>(i)}}, tool, tool_tag, true,
                                         &fuzzy_seen, false, nullptr, step, &fuzzy_lost, &fuzzy_unused)
                               .pieces();
          } catch (const Cancelled&) {
            throw;
          } catch (...) {
            continue;
          }
          const bool took =
              op == BooleanOp::Cut
                  ? fuzzy_solids.size() != 1 ||
                        target_changed(*targets[i], fuzzy_seen.front(), *fuzzy_solids.front().shape, step)
                  : !fuzzy_solids.empty();
          if (took && !fuzzy_unused && !fuzzy_lost) {
            trace.note("overlap fuzzy=" + std::to_string(step));
            solids = std::move(fuzzy_solids);
            changed = true;
            found = true;
            break;
          }
        }
        // (mitcad#4589) Said with what to do (a Combine's tool body or an
        // Extrude's profile, whatever cuts here): moved, turned or resized
        // a little, its faces cross the target's elsewhere. The operation
        // fails, so the caller changes no body (Combine keeps its tools).
        if (!found) {
          throw std::runtime_error(
              op == BooleanOp::Cut
                  ? "the cut removes nothing though the bodies overlap: the geometry kernel did not find where "
                    "their faces cross; move, turn or resize the cutting shape a little and try again"
                  : "the intersection is empty though the bodies overlap: the geometry kernel did not find where "
                    "their faces cross; move, turn or resize one of the bodies a little and try again");
        }
      }
      // (mitcad#2979) A cut that leaves no piece of a target is taken as the
      // target cut away completely only where the target lies within the
      // tool (lies_within); otherwise it lost the target's faces, and fails
      // in words rather than take the body away.
      if (op == BooleanOp::Cut && solids.empty() && !detail::lies_within(*targets[i], tool)) {
        trace.note("no piece of a target the tool does not enclose");
        throw std::runtime_error(
            "the cut leaves nothing of a body that the tool does not enclose: the geometry kernel lost the "
            "body's faces where the tool meets them");
      }
      // (mitcad#7895) A piece without a face of the tool that does not touch
      // it either came off where the cut is not (comes_loose): the result is
      // wrong however valid its pieces are, and the cut fails in words.
      if (op == BooleanOp::Cut && solids.size() > 1) {
        for (const detail::FaceNamer::Piece& piece : solids) {
          if (piece.sources.count(tool_tag) == 0 &&
              detail::comes_loose(*targets[i], *piece.shape, tool, std::max(kNearContact, within))) {
            trace.note("a piece came off away from the tool");
            throw std::runtime_error(
                "the cut takes the body apart where the cutting shape does not reach: the geometry kernel lost "
                "faces that hold the body together; move, turn or resize the cutting shape a little and try again");
          }
        }
      }
      if (!changed) {
        continue;
      }
      result.touched[i] = true;
      for (const detail::FaceNamer::Piece& piece : solids) {
        result.pieces.push_back({piece.shape, {i}});
      }
    }
    return result;
  });
}

// (mitcad#4392) `shape` with its faces on spindle tori built as surfaces of
// revolution put on those tori (detail::spindle_tori) and the faces on one
// surface joined, where two faces on surfaces of revolution meet along an
// edge and the join leaves fewer faces; none otherwise. A sweep along an
// arc tighter than its profile is deep has such faces (mitcad#4048), and
// its mirror image joined to it meets them along the mirror plane on the
// same tori: the face merges after the boolean (OCCT's, and
// join_same_surfaces, of planes, cylinders, cones, spheres and tori) know
// no surface of revolution, and left both halves of each such face where
// the file has one.
ShapePtr spindle_tori_joined(const ShapePtr& shape) {
  using Ancestors = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;
  Ancestors ancestors;
  TopExp::MapShapesAndAncestors(shape->occt(), TopAbs_EDGE, TopAbs_FACE, ancestors);
  const auto revolution = [](const TopoDS_Shape& face) {
    return BRepAdaptor_Surface(TopoDS::Face(face), false).GetType() == GeomAbs_SurfaceOfRevolution;
  };
  bool meet = false;
  for (int i = 1; i <= ancestors.Extent() && !meet; ++i) {
    const NCollection_List<TopoDS_Shape>& faces = ancestors(i);
    meet = faces.Extent() == 2 && !faces.First().IsSame(faces.Last()) && revolution(faces.First()) &&
           revolution(faces.Last());
  }
  if (!meet) {
    return nullptr;
  }
  const ShapePtr tori = detail::spindle_tori(*shape);
  if (!tori) {
    return nullptr;
  }
  const ShapePtr joined = detail::join_same_surfaces(tori);
  if (!joined || joined->face_count() >= shape->face_count()) {
    return nullptr;
  }
  // Back on surfaces of revolution of the same parameters: the kernel's
  // projection onto a spindle torus misses the nearest point of its outer
  // part (the body's deviation from the file's measured 1 mm on it).
  return detail::spindle_revolutions(*joined);
}

// boolean_from (below) on the bodies as they are given.
BooleanResult boolean_as_given(BooleanOp op, const std::vector<const Shape*>& targets, const Shape& tool,
                               double within, double first_fuzzy) {
  std::vector<const Shape*> made_locally;
  const int dumped = dump_operands(operation_name(op), targets, tool);
  BooleanResult result = merged_boolean(op, targets, tool, within, made_locally, first_fuzzy);
  // OCCT's merge after the operation is exact without a fuzzy value: the
  // faces of one surface whose pieces lie a few 1e-7 mm apart (the arcs of
  // a solved sketch's circle, a cut's wall going on from a rim) it leaves
  // apart, as it does all the faces where its merge broke the result
  // (run_operation). They are joined here, keeping all their names
  // (mitcad#1261).
  return detail::run(operation_name(op), [&] {
    // (Traced, mitcad#3167: after a local cut into a threaded rod of
    // 16 000 faces a pattern's step still ran out of time, and the trace
    // ended with the cut.)
    PhaseTrace trace(std::string("after-") + operation_name(op) + " pieces=" + std::to_string(result.pieces.size()));
    for (BooleanPiece& piece : result.pieces) {
      // (A piece the local cut made keeps the body's faces away from the
      // tool as they were, each of the body's shells closed again round
      // its own faces with every edge between two faces of opposite
      // directions: it cannot have turned inside out, and integrating the
      // volume of a body of thousands of faces is not done for nothing.)
      const bool local =
          std::find(made_locally.begin(), made_locally.end(), piece.shape.get()) != made_locally.end();
      trace.note(std::string(local ? "local" : "whole") + "-faces=" + std::to_string(piece.shape->face_count()));
      if (local) {
        // (mitcad#3628) Only what the local cut changed: the faces it kept
        // are its target's as they were, which the join over the whole
        // body went through again after every hole of a pattern (18 to
        // 24 s each on a rod threaded over a metre).
        ShapeMap kept;
        for (const std::size_t t : piece.sources) {
          if (t < targets.size() && targets[t] != nullptr) {
            TopExp::MapShapes(targets[t]->occt(), TopAbs_FACE, kept);
          }
        }
        detail::JoinNearCounts counts;
        piece.shape = detail::join_same_surfaces_near(piece.shape, kept, &counts);
        trace.note("groups=" + std::to_string(counts.groups) + " near-groups=" + std::to_string(counts.near_groups) +
                   " near-seams=" + std::to_string(counts.seams));
      } else {
        piece.shape = detail::join_same_surfaces(piece.shape);
        // (mitcad#4392) Halves of a face on a spindle torus.
        if (ShapePtr tori = spindle_tori_joined(piece.shape)) {
          trace.note("spindle tori joined=" + std::to_string(piece.shape->face_count() - tori->face_count()));
          piece.shape = std::move(tori);
        }
      }
      trace.mark("join");
      // (mitcad#2979) Never a body of negative volume.
      if (!local && encloses_negative_volume(*piece.shape)) {
        throw std::runtime_error(
            "the result would be a body turned inside out (only the walls of its hollow): the geometry kernel "
            "lost the body's outer faces where the tool meets them");
      }
      trace.mark("volume");
      // (mitcad#4249) Never a body with corners far apart joined into one
      // (detail::stretched_vertex), which the checker passes: the retries
      // with a fuzzy value (run_operation's `lost`) did not mend it. The
      // fuzzy values those try reach kUnusedReach or the caller's
      // tolerance.
      if (!local) {
        std::vector<TopoDS_Shape> operands{tool.occt()};
        for (const std::size_t t : piece.sources) {
          if (t < targets.size() && targets[t] != nullptr) {
            operands.push_back(targets[t]->occt());
          }
        }
        if (const double stretched = detail::stretched_vertex(piece.shape->occt(), operands,
                                                              std::max(within, detail::kUnusedReach));
            stretched > 0.0) {
          trace.note("a vertex stretched to " + std::to_string(stretched) +
                     (tracing() ? " " + widest_vertex_note(piece.shape->occt()) : std::string()));
          // (mitcad#5717) The refused piece is dumped too, beside the
          // operands, for the OCCT lab.
          if (dumped >= 0) {
            dump_shape(dumped, std::string(operation_name(op)) + "-refused", piece.shape->occt());
          }
          throw std::runtime_error(
              "the result would join corners that lie far apart into one: the geometry kernel stretched a corner "
              "where the tool meets the body far beyond the bodies' sizes");
        }
      }
      trace.mark("stretch");
    }
    if (dumped >= 0) {
      BRep_Builder builder;
      TopoDS_Compound pieces;
      builder.MakeCompound(pieces);
      for (const BooleanPiece& piece : result.pieces) {
        builder.Add(pieces, piece.shape->occt());
      }
      dump_shape(dumped, std::string(operation_name(op)) + "-result", pieces);
    }
    return result;
  });
}

// boolean(), a single target's join first made with `first_fuzzy` where it
// is above 0 (fuzzy_first_join, mitcad#5777).
//
// (mitcad#7156) A tool whose ball lies on a ball of a body, each closed
// along another line (a circular pattern's copies of a ball and its rods,
// joined to their original): the operation is made with the coincident
// spheres on one parametrization (detail::coincident_spheres_on_one_axis),
// the same solids; where it fails so, on the bodies as they are given.
BooleanResult boolean_from(BooleanOp op, const std::vector<const Shape*>& targets, const Shape& tool, double within,
                           double first_fuzzy) {
  std::vector<const Shape*> shapes = targets;
  shapes.push_back(&tool);
  const std::vector<ShapePtr> turned =
      detail::run(operation_name(op), [&] { return detail::coincident_spheres_on_one_axis(shapes); });
  if (turned.empty()) {
    return boolean_as_given(op, targets, tool, within, first_fuzzy);
  }
  std::vector<const Shape*> used = targets;
  for (std::size_t i = 0; i < targets.size(); ++i) {
    if (turned[i]) {
      used[i] = turned[i].get();
    }
  }
  if (tracing()) {
    std::fprintf(stderr, "boolean-trace: %s: coincident spheres of the bodies are put on one axis\n",
                 operation_name(op));
  }
  const std::size_t allocations = failed_allocations_in_thread();
  try {
    return boolean_as_given(op, used, turned.back() ? *turned.back() : tool, within, first_fuzzy);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception& failure) {
    throw_if_cancelled();
    if (failed_allocations_in_thread() != allocations) {
      throw;
    }
    if (tracing()) {
      std::fprintf(stderr, "boolean-trace: %s with the spheres on one axis failed: %s\n", operation_name(op),
                   failure.what());
    }
  }
  return boolean_as_given(op, targets, tool, within, first_fuzzy);
}

} // namespace

namespace detail {

void trace_failed_boolean(BRepAlgoAPI_BooleanOperation& operation) {
  if (!timing_phases()) {
    return;
  }
  const occ::handle<Message_Report>& report = operation.GetReport();
  if (report.IsNull()) {
    return;
  }
  for (const Message_Gravity gravity : {Message_Fail, Message_Warning}) {
    for (const occ::handle<Message_Alert>& alert : report->GetAlerts(gravity)) {
      std::string shapes;
      bool few = false;
      const occ::handle<TopoDS_AlertWithShape> with = occ::down_cast<TopoDS_AlertWithShape>(alert);
      if (!with.IsNull() && !with->GetShape().IsNull()) {
        int faces = 0;
        for (TopExp_Explorer face(with->GetShape(), TopAbs_FACE); face.More(); face.Next()) {
          ++faces;
        }
        int edges = 0;
        for (TopExp_Explorer edge(with->GetShape(), TopAbs_EDGE); edge.More(); edge.Next()) {
          ++edges;
        }
        shapes = ": " + std::to_string(faces) + " faces, " + std::to_string(edges) + " edges";
        few = faces <= 2 && edges <= 12;
        Bnd_Box box;
        BRepBndLib::Add(with->GetShape(), box, false);
        if (!box.IsVoid() && !box.IsOpen()) {
          const gp_Pnt low = box.CornerMin();
          const gp_Pnt high = box.CornerMax();
          char text[200];
          std::snprintf(text, sizeof text, " in (%.4f, %.4f, %.4f) to (%.4f, %.4f, %.4f)", low.X(), low.Y(), low.Z(),
                        high.X(), high.Y(), high.Z());
          shapes += text;
        }
      }
      std::fprintf(stderr, "boolean-trace: the kernel's boolean failed: %s %s%s\n",
                   gravity == Message_Fail ? "error" : "warning", alert->DynamicType()->Name(), shapes.c_str());
      // The shapes themselves as BREP text, a line each, where they are a
      // face or two (the edge and the face an edge's curve was not found
      // on): with them the failure can be repeated in OCCT alone. The first
      // two of a process, as an import tries many definitions.
      static std::atomic<int> written{0};
      if (few && written.fetch_add(1) < 2) {
        trace_brep_text(with->GetShape());
      }
    }
  }
}

} // namespace detail

BooleanResult boolean(BooleanOp op, const std::vector<const Shape*>& targets, const Shape& tool,
                      double within) {
  return boolean_from(op, targets, tool, within, 0.0);
}

BooleanResult fuzzy_first_join(const Shape& body, const Shape& tool, double fuzzy) {
  // (None above 0: boolean()'s exact join.)
  return boolean_from(BooleanOp::Join, {&body}, tool, 0.0, fuzzy > 0.0 ? fuzzy : 0.0);
}

std::optional<BooleanResult> glued_join(const Shape& body, const Shape& tool, bool apart) {
  detail::require_surfaces(body.occt(), "glued join");
  detail::require_surfaces(tool.occt(), "glued join");
  return detail::run("glued join", [&]() -> std::optional<BooleanResult> {
    PhaseTrace trace("glued-join");
    const std::vector<std::pair<const Shape*, int>> joined{{&body, 0}};
    std::optional<std::vector<detail::FaceNamer::Piece>> solids = glued_union(joined, tool, 1, trace, apart);
    if (!solids) {
      return std::nullopt;
    }
    BooleanResult result;
    result.touched = {true};
    for (const detail::FaceNamer::Piece& piece : *solids) {
      // (As boolean joins what OCCT's merge leaves of faces on one
      // surface.)
      result.pieces.push_back({detail::join_same_surfaces(piece.shape), {0}});
    }
    trace.mark("same_surfaces");
    return std::optional<BooleanResult>(std::move(result));
  });
}

ShapePtr own_surfaces(const Shape& shape) {
  return detail::run("own surfaces", [&] {
    ShapePtr own = on_own_surfaces(shape);
    if (!own) {
      throw std::runtime_error("the body could not be copied face by face");
    }
    return own;
  });
}

} // namespace mitcad::geometry
