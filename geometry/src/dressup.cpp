// SPDX-License-Identifier: MIT
#include "mitcad/geometry/dressup.hpp"

#include <algorithm>
#include <array>
#include <atomic>
#include <cctype>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <functional>
#include <initializer_list>
#include <iterator>
#include <limits>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BOPAlgo_GlueEnum.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepBndLib.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ChFi3d.hxx>
#include <ElCLib.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_IntSS.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Law_BSpFunc.hxx>
#include <Law_BSpline.hxx>
#include <Law_Interpolate.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <Precision.hxx>
#include <Adaptor3d_CurveOnSurface.hxx>
#include <Approx_CurvilinearParameter.hxx>
#include <BRepLib_ValidateEdge.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_Surface.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeFix_Edge.hxx>
#include <ShapeFix_Shape.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopAbs_State.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Mat.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "blend.hpp"
#include "canonical.hpp"
#include "chain_jogs.hpp"
#include "cored_dressup.hpp"
#include "corner.hpp"
#include "corner_past_end.hpp"
#include "cutouts.hpp"
#include "dressup_check.hpp"
#include "dressup_crossing.hpp"
#include "dressup_wall.hpp"
#include "dressup_groups.hpp"
#include "dressup_strips.hpp"
#include "dressup_words.hpp"
#include "touching_lines.hpp"
#include "edge_corner_split.hpp"
#include "end_face_dressup.hpp"
#include "ending_roundings.hpp"
#include "emboss_projection.hpp"
#include "face_join.hpp"
#include "face_select.hpp"
#include "full_round.hpp"
#include "g2_corner.hpp"
#include "groove_end.hpp"
#include "history.hpp"
#include "invalid_result.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "mitred_dressup.hpp"
#include "narrow_faces.hpp"
#include "node_dressup.hpp"
#include "one_point_edge.hpp"
#include "protrusion_in_band.hpp"
#include "proximity.hpp"
#include "remnant_patch.hpp"
#include "ring_dressup.hpp"
#include "rolled_past.hpp"
#include "rolled_rim.hpp"
#include "runout_dressup.hpp"
#include "straight_run_dressup.hpp"
#include "util.hpp"
#include "vanishing_split.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kHalfPi = 1.57079632679489661923;
// Tolerance on the angle across an edge that a chord length depends on.
constexpr double kAngleTolerance = 1.0e-4;
// OCCT fails where a rounding or bevel takes a neighbouring face away
// exactly: a radius as large as the face is wide (a full round), a chamfer
// as wide as a step. Imported designs often do that, so a failed dressup is
// built again with its sizes this much smaller, which leaves a strip of
// 1e-3 of the size where the face was (far below any tolerance of the
// part). A strip of 1e-4 is too thin: OCCT corrupted its memory on one of
// the corpus' fillets with it.
constexpr double kShrink = 1.0 - 1.0e-3;
// The narrowest strip a chamfer keeps where, at its exact size, it goes past
// a narrow face and leaves a strip of that face beside it (mitcad#5849): set
// by chamfer_keeping_strips for an importer's replay; 0 otherwise, every
// such strip taken away with the face (mitcad#1783).
thread_local double t_kept_strip = 0.0;
// OCCT's fillet parameters (BRepFilletAPI_MakeFillet::SetParams: angular
// tolerance, tolerance of the spine, 2d tolerance, approximation
// tolerances in 3d and 2d, deflection) for a second try where the defaults
// (1e-2, 1e-4, 1e-5, 1e-4, 1e-5, 1e-3) fail: with the defaults OCCT finds no
// start for the rolling ball along some edges where the faces fold back
// sharply (mitcad#107; along a knife edge, faces meeting at 0 degrees, the
// port's patch 1770 starts the ball where it fits, mitcad#1984).
constexpr double kTight[6] = {1.0e-3, 1.0e-7, 1.0e-9, 1.0e-6, 1.0e-8, 1.0e-5};
// An edge shorter than this (ten times the default spine and approximation
// tolerance, 1e-4) is short for OCCT's fillet at its defaults: a loop of
// edges rounded round a notch 0.00001 from a block's corner, the loop's
// piece between the corner and the notch that long, builds a face whose
// wire is not closed at the defaults, and so does one of 0.0001; with a
// piece of 0.001 it builds. kTight leave the short piece the room the
// defaults leave that construction scaled 100 or 1000 times, which builds
// (mitcad#4371).
constexpr double kShortEdge = 1.0e-3;
// OCCT's fillet parameters for a second try where the defaults leave a
// contour's rounding twisted (ChFiDS_TwistedSurface): the defaults with the
// approximation tolerances and the deflection ten times finer, so that the
// walk between the two faces takes shorter steps. At the defaults a step
// can land where the section turns back on the previous one, which the
// kernel takes for a twisted surface although the rounding has none: a
// plate's underside rounded with 10 where it meets the conical feet of
// bosses and the roundings of 3 round the plate's outline at their sides
// failed so at two of the four feet, and built with these at all four
// (mitcad#4481).
constexpr double kFinerWalk[6] = {1.0e-2, 1.0e-4, 1.0e-6, 1.0e-5, 1.0e-6, 1.0e-4};
// The angle between the faces' normals across a knife edge: more than
// about 172 degrees (they fold back on each other).
constexpr double kKnife = 3.0;

// Whether a shape is closed solids only: at least one solid, every face in
// one, every shell of them closed (each edge between two faces).
bool closed_solids(const TopoDS_Shape& shape) {
  int solids = 0;
  int faces_in_solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
    for (TopExp_Explorer face(solid.Current(), TopAbs_FACE); face.More(); face.Next()) {
      ++faces_in_solids;
    }
  }
  int faces = 0;
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    ++faces;
  }
  return solids > 0 && faces == faces_in_solids;
}

// A dressup of a closed solid must leave closed solids (mitcad#1182: a
// chamfer's result that healing made a valid open shell turned the body
// into a surface body without a word): throws when `result` is not.
void require_closed(const TopoDS_Shape& input, const TopoDS_Shape& result, const char* role) {
  if (closed_solids(input) && !closed_solids(result)) {
    throw std::runtime_error(std::string("the ") + role +
                             " would leave the body open: the geometry kernel's result is not a closed solid");
  }
}

// Whether a shell of `shape` has a gap that shape healing cannot close: an
// edge that one face of the shell uses and no other, longer than the small
// edges healing may take out (a hundred times its and its vertices'
// tolerances, and a tenth of a micrometre). Healing reorients faces,
// repairs their wires and adds p-curves; it joins no two faces and adds no
// face, so it never closes such a shell (mitcad#3038: on a rounding of 90
// over a three-walled notch the kernel's open shell took healing 20 to 70
// seconds before the same refusal).
bool has_open_gap(const TopoDS_Shape& shape) {
  for (TopExp_Explorer shell(shape, TopAbs_SHELL); shell.More(); shell.Next()) {
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> single;
    for (TopExp_Explorer it(shell.Current(), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge) || edge.Orientation() == TopAbs_INTERNAL ||
          edge.Orientation() == TopAbs_EXTERNAL) {
        continue;
      }
      if (!single.Add(edge)) {
        single.Remove(edge);
      }
    }
    for (NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>::Iterator it(single); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Key());
      double tolerance = BRep_Tool::Tolerance(edge);
      for (TopoDS_Iterator v(edge); v.More(); v.Next()) {
        if (v.Value().ShapeType() == TopAbs_VERTEX) {
          tolerance += BRep_Tool::Tolerance(TopoDS::Vertex(v.Value()));
        }
      }
      GProp_GProps props;
      BRepGProp::LinearProperties(edge, props);
      if (props.Mass() > 100.0 * tolerance + 1.0e-4) {
        return true;
      }
    }
  }
  return false;
}

// A dressup of a closed solid whose result the geometry kernel left open
// (mitcad#1819: a band that takes a narrow face away ends on that face's
// continuation where the face beyond does not reach, and the kernel leaves
// the gap): a failure like the kernel's own, so that the ways round it are
// tried (the narrow faces continued, over_narrow_faces); where none builds
// and a face beside the edges is narrower than the band, the error says so
// in words instead of this text.
class OpenResult : public std::runtime_error {
public:
  explicit OpenResult(const char* role)
      : std::runtime_error(std::string("the ") + role +
                           " would leave the body open: the geometry kernel's result is not a closed solid") {}
};

// A dressup refused outright (mitcad#3479): what the geometry kernel built
// at the size asked is malformed (refuse_runaway_edges), so no other way
// of building it may stand in for it, and none is tried. The ways round a
// failure (the 0.1 % smaller retry, the rings, the body split at edge
// corners or vanishing points, the edges in groups or passes, the faces
// beyond continued) catch an attempt's errors and try the next; this one
// is thrown as a Cancelled, which every one of them passes on as it must a
// cancel request, so that it ends the whole operation at once. The
// outermost fillet() or chamfer() gives it as the std::invalid_argument of
// its words (refusals_in_words); its what() is those words.
class Refused : public Cancelled {
public:
  explicit Refused(std::string text) : m_text(std::move(text)) {}
  const char* what() const noexcept override { return m_text.c_str(); }

private:
  std::string m_text;
};

// A rounding that the geometry kernel failed to build where it folds over
// itself round a bend tighter than it, and that no way round a failure can
// build there (refuse_at_fold, mitcad#6054). Thrown as a Cancelled, as
// Refused is, so that every way round a failure passes it on; the outermost
// fillet() gives it as the failure it is, in rounding_past_bend's words.
class RoundingFolds : public Cancelled {
public:
  const char* what() const noexcept override { return "fillet failed; the rounding folds over itself at a tight bend"; }
};

// Set while a fillet() or chamfer() runs on this thread: the outermost one
// turns a Refused into the std::invalid_argument of its words, the ones it
// calls (a body split, a full round's sets, a chamfer's corner tries) pass
// it on.
thread_local bool t_dressup_running = false;

// `run` (the outermost fillet() or chamfer() of this thread, run again
// with t_dressup_running set): its refusal (Refused) as the
// std::invalid_argument of its words, every other outcome as it comes.
template <class Run>
ShapePtr refusals_in_words(Run&& run) {
  struct Running {
    Running() { t_dressup_running = true; }
    ~Running() { t_dressup_running = false; }
    Running(const Running&) = delete;
    Running& operator=(const Running&) = delete;
  } running;
  try {
    return run();
  } catch (const Refused& refused) {
    throw std::invalid_argument(refused.what());
  }
}

// `run` (a fillet's build), an exception of the geometry kernel's own
// (Standard_Failure) that escapes it given as the std::runtime_error
// "<role>: <its text>", as the operation's guard (util.hpp's run) would
// give it, so that the ways round a failure that catch those, and the
// cause the fillet looks for, run on it too (mitcad#5447: "fillet:
// TopoDS_Builder::Add" went past them to the panel as it came). An
// allocation that failed under it and a cancel pass as they are, for the
// guard to say so.
template <class Run>
ShapePtr kernel_failure_as_error(const char* role, Run&& run) {
  const std::size_t failed = failed_allocations_in_thread();
  try {
    return run();
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& failure) {
    if (failed_allocations_in_thread() != failed) {
      throw;
    }
    throw_if_cancelled();
    const char* text = failure.what();
    throw std::runtime_error(std::string(role) + ": " +
                             (text != nullptr && *text != '\0' ? std::string(text)
                                                               : std::string(failure.ExceptionType())));
  }
}

// `run` (the outermost fillet() or chamfer(), `role` "fillet" or
// "chamfer"), its refusal that the result would be open where no way round
// builds and no narrow face explains it (require_closed, OpenResult: the
// kernel's own words, without places) placed at what was picked: the
// edges and the faces of `sets` (mitcad#3776: a web's top strip picked as
// a face, its outer edge running tangentially into a boss's foot, refused
// with no place to look at). The message stays as it is (its start tells
// the import a failure of the kernel's result, mitcad#1336).
template <class Set, class Run>
ShapePtr open_results_placed(const char* role, const std::vector<Set>& sets, Run&& run) {
  try {
    return run();
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error& error) {
    const std::string text = error.what();
    const std::string open = std::string("the ") + role + " would leave the body open";
    if (text.compare(0, open.size(), open) != 0 || text.find(kPlacedTail) != std::string::npos) {
      throw;
    }
    std::vector<ErrorPlace> places;
    std::string edges;
    std::string faces;
    for (const Set& set : sets) {
      for (const std::string& edge : set.edges) {
        edges += (edges.empty() ? "" : ", ") + edge;
        places.push_back(edge_place(edge));
      }
      for (const std::string& face : set.faces) {
        faces += (faces.empty() ? "" : ", ") + face;
        places.push_back(face_place(face));
      }
    }
    if (places.empty()) {
      throw;
    }
    const std::string rest = text.substr(std::string("the ").size() + std::strlen(role));
    throw std::runtime_error(placed_error(
        text,
        "the " + std::string(role) + (edges.empty() ? std::string() : " of edges " + edges) +
            (faces.empty() ? std::string() : std::string(edges.empty() ? " of faces " : " and faces ") + faces) + rest,
        places));
  }
}

// Twice a face's area over the length of its boundary: a strip's width.
double face_width(const TopoDS_Face& face) {
  GProp_GProps area;
  BRepGProp::SurfaceProperties(face, area);
  double boundary = 0.0;
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    if (!BRep_Tool::Degenerated(TopoDS::Edge(ex.Current()))) {
      GProp_GProps length;
      BRepGProp::LinearProperties(ex.Current(), length);
      boundary += length.Mass();
    }
  }
  return boundary > 0.0 ? 2.0 * area.Mass() / boundary : 0.0;
}

// A face on a torus that passes through its own axis (its major radius no
// larger than its minor one) with a hole narrower than a strip (its major
// radius below `narrow`): the corner piece of a rounding as round as the
// corner it goes round, built 0.1 % smaller, nearly a sphere doubled over
// itself. OCCT's defeaturing grows it by the strips' extent into the
// whole torus, whose inner and outer sheets lie a strip's width apart, and
// its intersections with that did not end (mitcad#3973: up to 14 s in one
// edge-face and over 500 s in one face-face intersection without a cancel
// check). A torus with a wider hole is grown as before.
bool passes_through_its_axis(const TopoDS_Face& face, double narrow) {
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Torus) {
    return false;
  }
  const gp_Torus torus = surface.Torus();
  return torus.MajorRadius() < torus.MinorRadius() + Precision::Confusion() && torus.MajorRadius() < narrow;
}

// The folder MITCAD_DEFEATURING_DUMP names, empty when it names none: each
// removal of a dressup's strips or remnants by the geometry kernel's
// defeaturing writes its body and the faces it removes there as BREP files,
// to run the same removal in DRAW or the OCCT lab (mitcad#4956: a removal
// that ran on without end once a port patch grew more faces).
std::string defeaturing_dump_folder() {
  static const std::string folder = [] {
    std::string named;
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_DEFEATURING_DUMP") == 0 && value != nullptr) {
      named = value;
      std::free(value);
    }
#else
    if (const char* value = std::getenv("MITCAD_DEFEATURING_DUMP")) {
      named = value;
    }
#endif
    return named;
  }();
  return folder;
}

// Writes `body` and `faces` (one compound) as
// `defeaturing-<stamp>-<n>-<what>-body.brep` and `…-faces.brep` into
// defeaturing_dump_folder(), the stamp the process's first dump's time, and
// names them on stderr before the removal runs: the last one named is the
// one that did not end.
void dump_defeaturing(const char* what, const TopoDS_Shape& body, const NCollection_List<TopoDS_Shape>& faces) {
  if (defeaturing_dump_folder().empty()) {
    return;
  }
  static const std::string stamp = std::to_string(
      std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::system_clock::now().time_since_epoch())
          .count());
  static int count = 0;
  const std::string base =
      defeaturing_dump_folder() + "/defeaturing-" + stamp + "-" + std::to_string(++count) + "-" + what;
  TopoDS_Compound removed;
  BRep_Builder builder;
  builder.MakeCompound(removed);
  for (const TopoDS_Shape& face : faces) {
    builder.Add(removed, face);
  }
  const bool written = BRepTools::Write(body, (base + "-body.brep").c_str()) &&
                       BRepTools::Write(removed, (base + "-faces.brep").c_str());
  std::fprintf(stderr, "defeaturing-dump: %s %s-{body,faces}.brep\n", written ? "wrote" : "could not write",
               base.c_str());
  std::fflush(stderr);
}

} // namespace

// The strips of a dressup built 0.1 % smaller, removed (dressup_strips.hpp,
// mitcad#1106): the faces of the smaller one narrower than twice (1 -
// kShrink) of `contact` (a strip's width; mitcad#1150: a fillet across a
// sharp angle touches its faces far beyond its radius) and not in the
// input, beside a face the dressup made, removed by OCCT's defeaturing,
// which extends the faces round each strip to meet. The dressup's faces
// then meet the faces beyond the strips at one edge, as at the exact size,
// and take the strips' names, as a face the dressup takes away gives its
// names to the dressup's face there (name_consumed_faces). A connected
// group of strips with more than kMostFacesBesideStrips faces beside it
// stays (mitcad#1337: the defeaturing intersects all of them, grown by the
// group's extent), and so does a group beside a face on a torus that passes
// through its own axis with a hole narrower than a strip
// (passes_through_its_axis, mitcad#3973: grown into the whole torus, it is
// a surface the defeaturing's intersections do not end on).
detail::Strips detail::strips_to_remove(const Shape& smaller, const Shape& input, double contact) {
  const double narrow = 2.0 * (1.0 - kShrink) * contact;
  const int face_count = smaller.face_count();
  Strips out;
  // The faces beside each face, across its edges (one pass over the edges:
  // the body may have thousands of faces).
  std::vector<std::vector<int>>& beside = out.beside;
  beside.resize(static_cast<std::size_t>(face_count));
  {
    const detail::EdgeFaces edge_faces(smaller);
    for (int e = 0; e < smaller.edge_count(); ++e) {
      const std::vector<int> faces = edge_faces.at(e);
      if (faces.size() == 2 && faces[0] != faces[1]) {
        beside[static_cast<std::size_t>(faces[0])].push_back(faces[1]);
        beside[static_cast<std::size_t>(faces[1])].push_back(faces[0]);
      }
    }
    for (std::vector<int>& faces : beside) {
      std::sort(faces.begin(), faces.end());
      faces.erase(std::unique(faces.begin(), faces.end()), faces.end());
    }
  }
  // The dressup's faces: those whose names the input has not.
  std::vector<char>& made = out.made;
  made.assign(static_cast<std::size_t>(face_count), 0);
  for (int f = 0; f < face_count; ++f) {
    const NameList& names = smaller.face_names(f);
    made[static_cast<std::size_t>(f)] = !names.empty() && input.find_faces(names.front()).empty() ? 1 : 0;
  }
  // The strips: faces of the input's beside a face the dressup made, narrow
  // where they were wide (only those beside a made face are measured).
  std::vector<char> strip(static_cast<std::size_t>(face_count), 0);
  std::vector<int> strip_faces;
  for (int f = 0; f < face_count; ++f) {
    const NameList& names = smaller.face_names(f);
    const std::vector<int>& around = beside[static_cast<std::size_t>(f)];
    if (names.empty() || made[static_cast<std::size_t>(f)] != 0 ||
        std::none_of(around.begin(), around.end(), [&made](int g) { return made[static_cast<std::size_t>(g)] != 0; }) ||
        !(face_width(smaller.face(f)) < narrow)) {
      continue;
    }
    bool was_wide = false;
    for (const int g : input.find_faces(names.front())) {
      was_wide = was_wide || face_width(input.face(g)) >= 2.0 * narrow;
    }
    if (was_wide) {
      strip[static_cast<std::size_t>(f)] = 1;
      strip_faces.push_back(f);
    }
  }
  // The connected groups of strips (OCCT's defeaturing removes each as one
  // feature) and the faces beside each: a group with too many stays.
  std::vector<char> grouped(static_cast<std::size_t>(face_count), 0);
  for (const int first : strip_faces) {
    if (grouped[static_cast<std::size_t>(first)] != 0) {
      continue;
    }
    std::vector<int> group = {first};
    grouped[static_cast<std::size_t>(first)] = 1;
    std::set<int> around;
    for (std::size_t k = 0; k < group.size(); ++k) {
      for (const int g : beside[static_cast<std::size_t>(group[k])]) {
        if (strip[static_cast<std::size_t>(g)] == 0) {
          around.insert(g);
        } else if (grouped[static_cast<std::size_t>(g)] == 0) {
          grouped[static_cast<std::size_t>(g)] = 1;
          group.push_back(g);
        }
      }
    }
    if (static_cast<int>(around.size()) > kMostFacesBesideStrips ||
        std::any_of(around.begin(), around.end(),
                    [&smaller, narrow](int g) { return passes_through_its_axis(smaller.face(g), narrow); })) {
      out.left.insert(out.left.end(), group.begin(), group.end());
      continue;
    }
    out.faces.insert(out.faces.end(), group.begin(), group.end());
  }
  return out;
}

ShapePtr detail::without_strips(const Shape& smaller, const Shape& input, double contact) {
  const Strips found = strips_to_remove(smaller, input, contact);
  if (found.faces.empty()) {
    return nullptr;
  }
  NCollection_List<TopoDS_Shape> strips;
  for (const int f : found.faces) {
    strips.Append(smaller.face(f));
  }
  try {
    OCC_CATCH_SIGNALS
    BRepAlgoAPI_Defeaturing defeaturing;
    defeaturing.SetShape(smaller.occt());
    defeaturing.AddFacesToRemove(strips);
    defeaturing.SetRunParallel(false);
    defeaturing.SetToFillHistory(true);
    dump_defeaturing("strips", smaller.occt(), strips);
    // (Stopped on a cancel request, its progress shown to the source: an
    // import's watchdog sees it is not stuck.)
    detail::build(defeaturing);
    if (!defeaturing.IsDone() || defeaturing.HasWarnings()) {
      return nullptr;
    }
    const TopoDS_Shape whole = defeaturing.Shape();
    int solids = 0;
    for (TopExp_Explorer ex(whole, TopAbs_SOLID); ex.More(); ex.Next()) {
      ++solids;
    }
    const double before = detail::volume_of(smaller.occt());
    // (A valid open shell is no result for a closed body, mitcad#2276.)
    if (solids != 1 || !BRepCheck_Analyzer(whole, true, true).IsValid() ||
        (closed_solids(smaller.occt()) && !closed_solids(whole)) ||
        std::abs(detail::volume_of(whole) - before) > 1.0e-4 * std::abs(before)) {
      return nullptr;
    }
    const occ::handle<BRepTools_History> history = defeaturing.History();
    detail::FaceNamer namer(whole);
    namer.carry(*history, smaller);
    // Each strip's names to the images of the dressup's faces beside it.
    for (const int f : found.faces) {
      for (const int other : found.beside[static_cast<std::size_t>(f)]) {
        if (found.made[static_cast<std::size_t>(other)] == 0) {
          continue;
        }
        const TopoDS_Shape& face = smaller.face(other);
        if (history->IsRemoved(face)) {
          continue;
        }
        NCollection_List<TopoDS_Shape> images = history->Modified(face);
        if (images.IsEmpty()) {
          images.Append(face);
        }
        for (const TopoDS_Shape& image : images) {
          if (namer.contains(image)) {
            namer.add(image, smaller.face_names(f), -1);
          }
        }
      }
    }
    namer.finish();
    namer.set_valid(true);
    ShapePtr out = namer.shape();
    out->copy_notes(smaller);
    return out;
  } catch (const Standard_Failure&) {
    return nullptr;
  }
}

namespace {

// Whether `made`, a chamfer of `input` built at its exact size past a narrow
// face, keeps the strips it leaves beside its bevels (mitcad#5849): in an
// importer's replay (t_kept_strip set by chamfer_keeping_strips), where it
// leaves strips without_strips would take away (strips_to_remove, `contact`
// the chamfer's largest distance) and every one of them is at least
// t_kept_strip wide. Those strips are the exact geometry's: a face 3.00009
// mm wide beside a chamfer of 3 mm keeps 0.00009 mm of it, and the file the
// replay follows keeps it as a face (the reported design of mitcad#5849,
// whose later cut of a hairline slit beside it then meets the strip's level
// as in the file). Strips narrower than that are rounding left by the
// replay's own faces and go as before.
bool keeps_strips(const Shape& made, const Shape& input, double contact) {
  if (!(t_kept_strip > 0.0)) {
    return false;
  }
  const detail::Strips found = detail::strips_to_remove(made, input, contact);
  if (found.faces.empty()) {
    return false;
  }
  return std::all_of(found.faces.begin(), found.faces.end(),
                     [&made](int f) { return face_width(made.face(f)) >= t_kept_strip; });
}

} // namespace

namespace {

// Runs `attempt` with the sizes as given (scale 1), then, when it fails
// (not for invalid arguments), with the sizes scaled by kShrink, without
// the strips that leaves (without_strips; `input` the body it dresses,
// `contact()` how far from its edges it touches its faces at most, asked
// only then) and with an info saying it is that much smaller (mitcad#1106:
// 0.1 % is no reason for a warning). Where a strip stays (the faces round
// it cannot be grown to meet, or too many lie beside it), a warning instead
// that says so, the strips painted (mitcad#1783). Throws the first error
// when both fail. `what`: "fillet" or "chamfer".
template <class Contact, class Attempt>
ShapePtr with_shrink_retry(const char* what, const Shape& input, Contact&& contact, Attempt&& attempt) {
  std::exception_ptr first;
  try {
    OCC_CATCH_SIGNALS
    return attempt(1.0);
  } catch (const std::invalid_argument&) {
    throw;
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    first = std::current_exception();
  }
  try {
    OCC_CATCH_SIGNALS
    ShapePtr smaller = attempt(kShrink);
    const double reach = contact();
    const detail::Strips strips = detail::strips_to_remove(*smaller, input, reach);
    std::vector<int> staying = strips.left;
    ShapePtr whole = strips.faces.empty() ? nullptr : detail::without_strips(*smaller, input, reach);
    if (!whole) {
      staying.insert(staying.end(), strips.faces.begin(), strips.faces.end());
    }
    std::vector<Shape::NotePlace> places;
    for (const int f : staying) {
      const NameList& names = smaller->face_names(f);
      if (!names.empty()) {
        places.push_back(Shape::NotePlace::of(Shape::NotePlace::Kind::Face, names.front()));
      }
    }
    if (whole) {
      smaller = whole;
    }
    if (staying.empty()) {
      smaller->add_info(std::string("the ") + what +
                        " is built 0.1 % smaller than asked: at its exact size it takes a face away, "
                        "which the geometry kernel cannot build");
    } else {
      smaller->add_note(std::string("the ") + what +
                            " is built 0.1 % smaller than asked and leaves a sliver of a face it should take "
                            "away: at its exact size the geometry kernel cannot build it",
                        std::move(places));
    }
    return smaller;
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
  }
  std::rethrow_exception(first);
}

std::string describe_edge(const Shape& body, int edge) {
  const std::string& name = body.edge_name(edge);
  return name.empty() ? "an unnamed edge" : "edge " + name;
}

// An error about edges of the body (mitcad#1612): `said` in plain words for
// the person, `named` with their names (describe_edge) for agents, the
// edges painted.
std::string edges_error(const Shape& body, std::initializer_list<int> edges, const std::string& said,
                        const std::string& named) {
  std::vector<ErrorPlace> places;
  for (const int edge : edges) {
    if (edge >= 0 && edge < body.edge_count()) {
      places.push_back(edge_place(body.edge_name(edge)));
    }
  }
  return placed_error(said, named, places);
}

// The set (index) each selected edge of the body belongs to; -1 for edges
// no set selects. An edge may be in one set only.
template <class Set>
std::vector<int> select_edges(const Shape& body, const std::vector<Set>& sets) {
  if (sets.empty()) {
    throw std::invalid_argument("no edges selected");
  }
  std::vector<int> owner(static_cast<std::size_t>(body.edge_count()), -1);
  for (std::size_t s = 0; s < sets.size(); ++s) {
    for (int edge : detail::resolve_edges(body, sets[s].edges, sets[s].faces)) {
      int& set = owner[static_cast<std::size_t>(edge)];
      if (set >= 0 && set != static_cast<int>(s)) {
        throw std::invalid_argument(edges_error(body, {edge}, "an edge is in two edge sets",
                                                describe_edge(body, edge) + " is in two edge sets"));
      }
      set = static_cast<int>(s);
    }
  }
  return owner;
}

// Checks the contours OCCT built from the selected edges: a contour is the
// tangent chain of its edges. Every edge in it must come from one set, and
// an edge no set selects is only allowed when that set follows tangent
// chains. Returns the set of each contour.
template <class Set>
std::vector<int> check_contours(const BRepFilletAPI_LocalOperation& maker, const Shape& body,
                                const std::vector<Set>& sets, const std::vector<int>& owner) {
  std::vector<int> contour_sets;
  for (int ic = 1; ic <= maker.NbContours(); ++ic) {
    int set = -1;
    int unselected = -1;
    int seed = -1;
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      const int edge = body.edge_index(maker.Edge(ic, ie));
      const int own = edge < 0 ? -1 : owner[static_cast<std::size_t>(edge)];
      if (own < 0) {
        unselected = edge;
      } else if (set < 0) {
        set = own;
        seed = edge;
      } else if (own != set) {
        throw std::invalid_argument(edges_error(
            body, {edge, seed}, "unsupported: an edge continues the tangent chain of an edge from another edge set",
            "unsupported: " + describe_edge(body, edge) + " continues the tangent chain of " +
                describe_edge(body, seed) + " from another edge set"));
      }
    }
    if (set >= 0 && unselected >= 0 && !sets[static_cast<std::size_t>(set)].tangent_chain) {
      const std::string why = "; without a tangent chain only the selected edges would be rounded, but the "
                              "geometry kernel's chain goes on into it";
      throw std::invalid_argument(edges_error(
          body, {seed, unselected}, "unsupported: a selected edge continues tangentially into an edge not selected" + why,
          "unsupported: " + describe_edge(body, seed) + " continues tangentially into " +
              describe_edge(body, unselected) + why));
    }
    contour_sets.push_back(set);
  }
  return contour_sets;
}

// The body's edges the sets own in the order the sets list them (each
// set's edge names in turn), then the others (the edges of the faces named,
// those the tangent chains added, the pieces merged on a working copy whose
// names no longer resolve, and those no set owns) in the body's order.
template <class Set>
std::vector<int> seed_order(const Shape& body, const std::vector<Set>& sets, const std::vector<int>& owner) {
  std::vector<int> order;
  std::vector<char> placed(static_cast<std::size_t>(body.edge_count()), 0);
  for (std::size_t s = 0; s < sets.size(); ++s) {
    std::vector<int> listed;
    for (const std::string& name : sets[s].edges) {
      const std::vector<int> found = body.find_edges(name);
      listed.insert(listed.end(), found.begin(), found.end());
    }
    for (int edge : listed) {
      if (edge < 0 || edge >= body.edge_count()) {
        continue;
      }
      char& done = placed[static_cast<std::size_t>(edge)];
      if (owner[static_cast<std::size_t>(edge)] == static_cast<int>(s) && done == 0) {
        done = 1;
        order.push_back(edge);
      }
    }
  }
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    if (placed[static_cast<std::size_t>(edge)] == 0) {
      order.push_back(edge);
    }
  }
  return order;
}

// A tangent (G1) set whose tangency weight is not 1 (mitcad#4862): its
// cross-section is the conic through the rolling ball's contact points,
// tangent to both faces, whose middle weight is the weight times that of
// the circular arc (blend.hpp); built on the bevels of a chamfer at the
// contact distance, as asymmetric and G2 sets are. At weight 1 it is the
// rolling ball itself, as at a weight of 0 or less: a tangent set's weight
// not given (callers that predate the weighted conic pass 0).
bool weighted(const FilletSet& set) {
  return !set.curvature && set.size != FilletSize::Asymmetric && set.size != FilletSize::FullRound &&
         set.weight > 0.0 && set.weight != 1.0;
}

// A set whose cross-section is not the rolling ball's circle besides an
// asymmetric one: curvature continuous or weighted.
bool shaped(const FilletSet& set) { return set.curvature || weighted(set); }

// Whether a set's selection grows by Mitcad's own tangent chains
// (detail::follow_tangent_chains, mitcad#224). A variable radius runs along
// OCCT's chain, and asymmetric, G2 and weighted sets are built per chain
// (see dressup.hpp): those keep OCCT's chain alone.
bool follows_own_chain(const FilletSet& set) {
  return set.tangent_chain && !shaped(set) &&
         (set.size == FilletSize::Constant || set.size == FilletSize::ChordLength);
}

bool follows_own_chain(const ChamferSet& set) { return set.tangent_chain; }

// Set while with_own_chains builds the selection grown by Mitcad's own
// tangent chains: the input's edges the sets selected themselves. A
// rounding runs on past a sliver that ends at the vertex between two
// collinear edges (port patch 4480, mitcad#4480) only from and into those:
// a chain that reaches such a vertex past the selection stops there, where
// other sharp edges meet, and the fillet remarks the edges left sharp
// (mitcad#1914) rather than taking the next edge, which a later feature
// may round on its own. Null outside such a build.
thread_local const NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>* t_selected_themselves = nullptr;

class SelectedThemselvesScope {
public:
  explicit SelectedThemselvesScope(const NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& edges)
      : m_previous(t_selected_themselves) {
    t_selected_themselves = &edges;
  }
  ~SelectedThemselvesScope() { t_selected_themselves = m_previous; }
  SelectedThemselvesScope(const SelectedThemselvesScope&) = delete;
  SelectedThemselvesScope& operator=(const SelectedThemselvesScope&) = delete;

private:
  const NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>* m_previous;
};

// Set while with_own_chains builds the selection grown by Mitcad's own
// tangent chains: an error there gives way to the build of the selection
// alone and its words are never read, so a chamfer's error there builds no
// whole chamfers with the other corner types for them (mitcad#4875).
thread_local bool t_error_gives_way = false;

class ErrorGivesWayScope {
public:
  ErrorGivesWayScope() : m_previous(t_error_gives_way) { t_error_gives_way = true; }
  ~ErrorGivesWayScope() { t_error_gives_way = m_previous; }
  ErrorGivesWayScope(const ErrorGivesWayScope&) = delete;
  ErrorGivesWayScope& operator=(const ErrorGivesWayScope&) = delete;

private:
  bool m_previous;
};

// Set when a bevel (bevel()) of the chamfer this thread builds met a
// vertex where the bevelled edges of two contours or more meet, three
// edges or more in all (corner_vertices), whatever its corner type: the
// only place a corner type shapes anything. Where none of a chamfer's
// bevels met one, every corner type builds that chamfer alike, step by
// step, and fails alike, so its error builds no whole chamfers with the
// other corner types for its words (mitcad#4875: an at-corner try past the
// narrow faces left the body open, and its words built the whole chamfer
// twice more, about 9 s each, to fail the same way). Each
// chamfer_unexplained starts it afresh and hands what its bevels met on to
// its caller (CornerShapedScope).
thread_local bool t_corner_shaped = false;

class CornerShapedScope {
public:
  CornerShapedScope() : m_previous(t_corner_shaped) { t_corner_shaped = false; }
  ~CornerShapedScope() { t_corner_shaped = m_previous || t_corner_shaped; }
  CornerShapedScope(const CornerShapedScope&) = delete;
  CornerShapedScope& operator=(const CornerShapedScope&) = delete;

private:
  bool m_previous;
};

// How many whole chamfers the errors of chamfers on this thread built with
// another corner type for their words (detail::corner_type_tries).
thread_local int t_corner_type_tries = 0;

// Inside a SelectedThemselvesScope: the maker's contours roll on past a
// sliver (port patch 4480) only between edges of `selected` (its edges for
// StopChainsAtTurns) that the sets selected themselves. Edges of another
// body than the scope's (a working copy) are none of them.
void roll_on_past_slivers_only_as_selected(BRepFilletAPI_MakeFillet& maker,
                                           const NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& selected) {
  if (t_selected_themselves == nullptr) {
    return;
  }
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> own;
  for (NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>::Iterator it(selected); it.More(); it.Next()) {
    if (t_selected_themselves->Contains(it.Key())) {
      own.Add(it.Key());
    }
  }
  maker.RollOnPastSliversInto(own);
}

// Builds the dressup (`build`, of the selection of each edge: its set, -1
// for none) with Mitcad's own tangent chains of the sets added
// (detail::follow_tangent_chains, mitcad#224); where that fails, as before
// with the geometry kernel's chains alone (OCCT cannot round some chains it
// does not follow itself: two contours that meet end to end at a vertex
// where other sharp edges meet). Remarked only where the result lacks
// some of the edges that continue the chains, still sharp in it
// (mitcad#1327: how it was built is no warning), with those edges as the
// remark's places: no warning either (mitcad#1914), the panel points it
// out while it is open.
template <class Set, class Build>
ShapePtr with_own_chains(const char* what, const Shape& input, const std::vector<Set>& sets,
                         const std::vector<int>& owner, Build&& build) {
  std::vector<char> follows;
  for (const Set& set : sets) {
    follows.push_back(follows_own_chain(set) ? 1 : 0);
  }
  std::vector<int> grown = owner;
  if (detail::follow_tangent_chains(input, grown, follows) == 0) {
    return build(owner);
  }
  // (Past a sliver ending at a chain's vertex only between edges selected
  // themselves, port patch 4480: see t_selected_themselves.)
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> themselves;
  for (int e = 0; e < input.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    if (owner[static_cast<std::size_t>(e)] >= 0) {
      themselves.Add(input.edge(e));
    }
  }
  try {
    OCC_CATCH_SIGNALS
    const SelectedThemselvesScope scope(themselves);
    // (Its error is not read: ErrorGivesWayScope, mitcad#4875.)
    const ErrorGivesWayScope gives_way;
    return build(grown);
  } catch (const RoundingFolds&) {
    // (Folded somewhere along the grown chains, mitcad#6054: the kernel's
    // own chains may stop before the fold.)
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
  }
  ShapePtr result = build(owner);
  // The edges the chains were to take on that the result still has.
  std::vector<Shape::NotePlace> sharp;
  for (int e = 0; e < input.edge_count() && e < static_cast<int>(grown.size()); ++e) {
    if (grown[static_cast<std::size_t>(e)] < 0 || owner[static_cast<std::size_t>(e)] >= 0) {
      continue;
    }
    const std::string& name = input.edge_name(e);
    if (!name.empty() && !result->find_edges(name).empty()) {
      sharp.push_back(Shape::NotePlace::of(Shape::NotePlace::Kind::Edge, name));
    }
  }
  if (!sharp.empty()) {
    const std::size_t count = sharp.size();
    result->add_remark(std::string("The ") + what + "'s tangent chain stops where other sharp edges meet: " +
                           (count == 1 ? std::string("an edge that continues it is")
                                       : std::to_string(count) + " edges that continue it are") +
                           " left sharp.",
                       std::move(sharp));
  }
  return result;
}

// Vertices where rounded edges of at least two contours meet, three or more
// edges in all: the corners a corner type (rolling ball or setback) shapes.
std::vector<TopoDS_Shape> corner_vertices(const BRepFilletAPI_LocalOperation& maker) {
  std::map<int, std::pair<std::set<int>, int>> at; // vertex -> (contours, edges)
  ShapeMap vertices;
  for (int ic = 1; ic <= maker.NbContours(); ++ic) {
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      ShapeMap ends;
      TopExp::MapShapes(maker.Edge(ic, ie), TopAbs_VERTEX, ends);
      for (int k = 1; k <= ends.Extent(); ++k) {
        const int v = vertices.Add(ends(k));
        at[v].first.insert(ic);
        ++at[v].second;
      }
    }
  }
  std::vector<TopoDS_Shape> corners;
  for (const auto& [v, use] : at) {
    if (use.first.size() >= 2 && use.second >= 3) {
      corners.push_back(vertices(v));
    }
  }
  return corners;
}

// A dressup's result that BRepCheck rejects, repaired by shape healing
// with its names, or null. On imported bodies (.f3d bodies, with tolerances
// up to 0.05 mm) OCCT at times builds the rounding right but turns the
// solid inside out or leaves a small defect in a wire; healing repairs
// those. Only a repair that keeps the volume near the body's (within a
// quarter) is taken: a dressup changes it little, a wrong repair a lot.
//
// Where healing the whole result gives nothing valid, and every fault the
// checker finds in what it gave lies in faces the dressup left as they
// were in the body (healing broke one of those, not the dressup's own), only
// the faces the dressup made or changed are healed, their changes to their
// edges and vertices carried into the faces beside them, and the faces it
// left stay as they are (mitcad#5839). A chamfer whose contact touches an
// arc of its face at one point (a rib standing out of a cylinder by just
// the chamfer's distance) leaves that face pinched there and an end vertex
// off its edges, which healing repairs (the face split in two at the point,
// as the design's file has it), but on the same body healing reversed the
// outer wire of a flat face far from the chamfer, one that runs into a slit
// 0.00009 mm wide, and the result was invalid. Where the faults lie in the
// dressup's own faces, nothing is healed, as before: in bundle checks that
// healed the changed faces there too, the crease rounding of
// geometry.fillet_crease_two_walls came out valid but 0.17 mm3 off, where
// the fillet's later ways build it exactly.
ShapeMap faulty_parts(const TopoDS_Shape& shape);

// Whether every fault the checker finds in `fixed`, the whole of `named`
// healed (its replacements in `history`), lies in the image of a face of
// `named` outside `changed` (one the dressup left as it was), never in the
// image of a changed face nor on one of its edges, and there is one.
bool only_in_left_faces(const TopoDS_Shape& fixed, const BRepTools_History& history, const Shape& named,
                        const std::vector<int>& changed) {
  const auto add_images = [&](const TopoDS_Shape& face, ShapeMap& images, TopAbs_ShapeEnum parts) {
    if (history.IsRemoved(face)) {
      return;
    }
    NCollection_List<TopoDS_Shape> modified = history.Modified(face);
    if (modified.IsEmpty()) {
      modified.Append(face);
    }
    for (const TopoDS_Shape& image : modified) {
      TopExp::MapShapes(image, TopAbs_FACE, images);
      if (parts != TopAbs_FACE) {
        TopExp::MapShapes(image, parts, images);
      }
    }
  };
  std::vector<bool> is_changed(static_cast<std::size_t>(named.face_count()), false);
  ShapeMap made;
  for (const int i : changed) {
    is_changed[static_cast<std::size_t>(i)] = true;
    add_images(named.face(i), made, TopAbs_EDGE);
  }
  ShapeMap left;
  for (int i = 0; i < named.face_count(); ++i) {
    if (!is_changed[static_cast<std::size_t>(i)]) {
      add_images(named.face(i), left, TopAbs_FACE);
    }
  }
  const ShapeMap faulty = faulty_parts(fixed);
  if (faulty.IsEmpty()) {
    return false;
  }
  for (int p = 1; p <= faulty.Extent(); ++p) {
    const TopoDS_Shape& part = faulty(p);
    if (made.Contains(part) || (part.ShapeType() == TopAbs_FACE && !left.Contains(part))) {
      return false;
    }
  }
  return true;
}

ShapePtr healed(const Shape& result, const Shape& body) {
  try {
    OCC_CATCH_SIGNALS
    // The result's faces that are the body's own, by their numbers (a
    // working copy keeps them, detail::working_copy).
    ShapeMap body_faces;
    TopExp::MapShapes(body.occt(), TopAbs_FACE, body_faces);
    std::vector<int> changed;
    for (int i = 0; i < result.face_count(); ++i) {
      if (!body_faces.Contains(result.face(i))) {
        changed.push_back(i);
      }
    }
    // Set by the whole result's healing where its result is invalid only in
    // faces the dressup left as they were.
    bool broke_left_faces = false;
    const auto heal = [&](bool changed_only) -> ShapePtr {
      // Healing adds p-curves to edges and widens tolerances in place, and
      // the faces the dressup left are the body's (input_check.hpp); it moves
      // p-curves in place too (detail::own_pcurves).
      const ShapePtr copy = detail::working_copy(result);
      detail::own_pcurves(copy->occt());
      const Shape& named = *copy;
      TopoDS_Shape part = named.occt();
      if (changed_only) {
        TopoDS_Compound faces;
        BRep_Builder builder;
        builder.MakeCompound(faces);
        for (const int i : changed) {
          builder.Add(faces, named.face(i));
        }
        part = faces;
      }
      ShapeFix_Shape fix(part);
      detail::interruptible([&](const Message_ProgressRange& range) { fix.Perform(range); });
      // (The changed faces' replacements, and those of their edges and
      // vertices, applied to the whole result.)
      const TopoDS_Shape fixed = changed_only ? fix.Context()->Apply(named.occt()) : fix.Shape();
      if (fixed.IsNull()) {
        return nullptr;
      }
      if (!BRepCheck_Analyzer(fixed, true, true).IsValid()) {
        if (!changed_only && !changed.empty()) {
          broke_left_faces = only_in_left_faces(fixed, *fix.Context()->History(), named, changed);
        }
        return nullptr;
      }
      // A valid open shell is no repair of a closed solid (mitcad#1182).
      if (closed_solids(body.occt()) && !closed_solids(fixed)) {
        return nullptr;
      }
      const double before = detail::volume_of(body.occt());
      const double after = detail::volume_of(fixed);
      if (!(after > 0.0) || std::abs(after - before) > 0.25 * std::abs(before)) {
        return nullptr;
      }
      detail::FaceNamer namer(fixed);
      namer.carry(*fix.Context()->History(), named);
      namer.carry_by_surface(named, "healed dressup");
      // Faces the healing rebuilt that neither its history nor their surfaces
      // name (a rounding's face at a pocket's corner, mitcad#1118): the names
      // of the face of the result they lie in.
      namer.carry_by_containment(named, 1.0e-6);
      namer.finish();
      namer.set_valid(true); // checked above
      return namer.shape();
    };
    if (ShapePtr repaired = heal(false)) {
      return repaired;
    }
    if (broke_left_faces && static_cast<int>(changed.size()) < result.face_count()) {
      return heal(true);
    }
    return nullptr;
  } catch (const Standard_Failure&) {
    return nullptr;
  }
}

// The faces and edges of a shape that OCCT's checker rejects (a wire's
// problem counts for its face), in any context.
ShapeMap faulty_parts(const TopoDS_Shape& shape) {
  BRepCheck_Analyzer analyzer(shape, true, true);
  ShapeMap faulty;
  const auto bad = [](const NCollection_List<BRepCheck_Status>& statuses) {
    for (const BRepCheck_Status s : statuses) {
      if (s != BRepCheck_NoError) {
        return true;
      }
    }
    return false;
  };
  const auto check = [&](const TopoDS_Shape& part, const TopoDS_Shape& owner) {
    const occ::handle<BRepCheck_Result>& result = analyzer.Result(part);
    if (result.IsNull()) {
      return;
    }
    bool faults = bad(result->Status());
    for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
      faults = faults || bad(result->StatusOnShape());
    }
    if (faults) {
      faulty.Add(owner);
    }
  };
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    check(f.Current(), f.Current());
    for (TopExp_Explorer w(f.Current(), TopAbs_WIRE); w.More(); w.Next()) {
      check(w.Current(), f.Current());
    }
  }
  for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
    check(e.Current(), e.Current());
  }
  return faulty;
}

// The error `what` of a dressup's result that OCCT's checker rejects, with
// where it is faulty (mitcad#1253): "; the fault lies in a face the fillet
// made", the faces the dressup made (<feature>:…) that the checker rejects
// painted, and for agents the first of them by name ("the corner of the
// fillet at V{…}", mitcad#1612), with how many more; `what` as it is when
// none is. Only the made faces are checked again: on a large body the
// whole check takes about as long as the dressup.
std::string with_faulty_where(const std::string& what, const Shape& result, const std::string& feature,
                              const char* role) {
  try {
    OCC_CATCH_SIGNALS
    const std::string prefix = feature + ":";
    BRep_Builder builder;
    TopoDS_Compound made_faces;
    builder.MakeCompound(made_faces);
    for (int f = 0; f < result.face_count(); ++f) {
      const NameList& names = result.face_names(f);
      if (!names.empty() && names.front().compare(0, prefix.size(), prefix) == 0) {
        builder.Add(made_faces, result.face(f));
      }
    }
    const ShapeMap faulty = faulty_parts(made_faces);
    std::vector<std::string> where;
    std::vector<ErrorPlace> places;
    for (int i = 1; i <= faulty.Extent(); ++i) {
      const int f = faulty(i).ShapeType() == TopAbs_FACE ? result.face_index(faulty(i)) : -1;
      if (f >= 0) {
        where.push_back(detail::made_face(result.face_names(f).front(), feature, role, false));
        places.push_back(face_place(result.face_names(f).front()));
      }
    }
    if (where.empty()) {
      return what;
    }
    const std::size_t more = where.size() - 1;
    const std::string others =
        more == 0 ? std::string()
                  : " (and in " + std::to_string(more) + " more " + (more == 1 ? "face" : "faces") + ")";
    return placed_error(what + "; the fault lies in a face the " + role + " made" + others,
                        what + "; the fault lies in " + where.front() + others, places);
  } catch (const Standard_Failure&) {
    return what;
  }
}

} // namespace

// (util.hpp) A faulty edge next to a face the operation made or changed is
// not inherited: an edge's fault is measured against every face it bounds,
// and must lie away from the operation's work. A face it should have
// changed (`touched`) but holds unchanged leaves the work unfinished. A
// faulty face of the input left as it was is inherited whatever lies
// beside it (mitcad#5263): OCCT's checker finds a face's faults in the face
// itself (its outline crossing itself, its wires' orientation) and marks it
// for a faulty edge of its, and such an edge is held to its neighbours
// here. A rounding ending at the corners of slivers whose outlines cross
// themselves (0.0172, 0.0228 and 0.1499 mm², a stored body's own) was
// refused for them, the slivers as they were and beside the spline face
// the rounding rebuilt.
bool detail::inherited_faults_only(const TopoDS_Shape& result, const TopoDS_Shape& input, const ShapeMap& touched) {
  const ShapeMap now = faulty_parts(result);
  if (now.IsEmpty()) {
    return false;
  }
  const ShapeMap before = faulty_parts(input);
  ShapeMap kept; // the input's faces in the result
  TopExp::MapShapes(input, TopAbs_FACE, kept);
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(result, TopAbs_EDGE, TopAbs_FACE, faces_of);
  for (int i = 1; i <= now.Extent(); ++i) {
    const TopoDS_Shape& part = now(i);
    if (!before.Contains(part) || touched.Contains(part)) {
      return false;
    }
    if (part.ShapeType() == TopAbs_FACE) {
      continue;
    }
    for (TopExp_Explorer e(part, TopAbs_EDGE); e.More(); e.Next()) {
      const int index = faces_of.FindIndex(e.Current());
      if (index == 0) {
        continue;
      }
      for (const TopoDS_Shape& next : faces_of(index)) {
        if (!kept.Contains(next)) {
          return false;
        }
      }
    }
  }
  return true;
}

// (util.hpp)
int detail::widen_inherited_curve_tolerances(const TopoDS_Shape& result, const TopoDS_Shape& input) {
  using EdgeFaces =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;
  // The largest distance between the edge's 3D curve and its curves on its
  // faces, as OCCT's checker measures it (but exactly, not at sample points).
  const auto deviation_of = [](const TopoDS_Edge& edge, const EdgeFaces& faces_of) {
    double deviation = 0.0;
    const int index = faces_of.FindIndex(edge);
    if (index == 0) {
      return deviation;
    }
    const occ::handle<Adaptor3d_Curve> curve = new BRepAdaptor_Curve(edge);
    for (const TopoDS_Shape& face : faces_of(index)) {
      for (TopExp_Explorer e(face.Oriented(TopAbs_FORWARD), TopAbs_EDGE); e.More(); e.Next()) {
        if (!e.Current().IsSame(edge)) {
          continue;
        }
        const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
        double first = 0.0, last = 0.0;
        const occ::handle<Geom2d_Curve> pcurve =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(e.Current()), forward, first, last);
        const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(forward);
        if (pcurve.IsNull() || surface.IsNull()) {
          continue;
        }
        const occ::handle<Adaptor3d_CurveOnSurface> on_surface = new Adaptor3d_CurveOnSurface(
          new Geom2dAdaptor_Curve(pcurve, first, last), new GeomAdaptor_Surface(surface));
        BRepLib_ValidateEdge validate(curve, on_surface, BRep_Tool::SameParameter(edge));
        validate.SetExactMethod(true);
        validate.Process();
        if (validate.IsDone()) {
          deviation = std::max(deviation, validate.GetMaxDistance());
        }
      }
    }
    return deviation;
  };
  std::map<const Geom_Curve*, TopoDS_Edge> input_curves;
  ShapeMap input_edges;
  TopExp::MapShapes(input, TopAbs_EDGE, input_edges);
  for (int i = 1; i <= input_edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(input_edges(i));
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    if (!curve.IsNull()) {
      input_curves.emplace(curve.get(), edge);
    }
  }
  EdgeFaces result_faces, input_faces;
  TopExp::MapShapesAndAncestors(result, TopAbs_EDGE, TopAbs_FACE, result_faces);
  BRep_Builder builder;
  int widened = 0;
  for (int i = 1; i <= result_faces.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(result_faces.FindKey(i));
    if (input_edges.Contains(edge) || BRep_Tool::Degenerated(edge)) {
      continue;
    }
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    const auto source = curve.IsNull() ? input_curves.end() : input_curves.find(curve.get());
    if (source == input_curves.end()) {
      continue;
    }
    const double deviation = deviation_of(edge, result_faces);
    if (deviation <= BRep_Tool::Tolerance(edge)) {
      continue;
    }
    if (input_faces.IsEmpty()) {
      TopExp::MapShapesAndAncestors(input, TopAbs_EDGE, TopAbs_FACE, input_faces);
    }
    if (deviation <= deviation_of(source->second, input_faces) + Precision::Confusion()) {
      builder.UpdateEdge(edge, deviation);
      ++widened;
    }
  }
  return widened;
}

namespace {

// Set while a dressup is tried again another way (dress): a result OCCT's
// checker rejects is then not healed. Healing keeps a repair within a
// quarter of the volume, too loose to take a second way's result on trust.
thread_local bool t_retry = false;

class RetryScope {
public:
  RetryScope() { t_retry = true; }
  ~RetryScope() { t_retry = false; }
  RetryScope(const RetryScope&) = delete;
  RetryScope& operator=(const RetryScope&) = delete;
};

// Set while a fillet rounds a body whose edges were split where their
// roundings vanish (mitcad#2300): its own fillets split nothing again.
thread_local bool t_vanishing_split = false;

class VanishingSplitScope {
public:
  VanishingSplitScope() : m_previous(t_vanishing_split) { t_vanishing_split = true; }
  ~VanishingSplitScope() { t_vanishing_split = m_previous; }
  VanishingSplitScope(const VanishingSplitScope&) = delete;
  VanishingSplitScope& operator=(const VanishingSplitScope&) = delete;

private:
  bool m_previous;
};

// Set while a fillet or chamfer works on a body whose creased faces were
// split at the corners inside its edges (mitcad#2736): its own fillets and
// chamfers split nothing again.
thread_local bool t_corner_split = false;

class CornerSplitScope {
public:
  CornerSplitScope() : m_previous(t_corner_split) { t_corner_split = true; }
  ~CornerSplitScope() { t_corner_split = m_previous; }
  CornerSplitScope(const CornerSplitScope&) = delete;
  CornerSplitScope& operator=(const CornerSplitScope&) = delete;

private:
  bool m_previous;
};

// Set while a fillet with sets without a tangent chain is tried with the
// geometry kernel's own ends (mitcad#2972): its contours stop at the ends
// of those sets' edges also where the next edge continues them smoothly
// (port patch 2972), and the rounding ends there, cut by the face beyond;
// the build over the kernel's whole chain (over_partial_chains) is not
// made inside it.
thread_local bool t_kernel_ends = false;

// How many fillet() calls of this thread are running inside each other (the
// split bodies', full rounds', whole chains', the kernel's own ends', the
// rest after foot corners): the rounding past an end face (mitcad#3595) is
// tried by the outermost only, once for a fillet that fails, never again
// for each of its inner tries (bundle-dev-526: the .f3d import's candidate
// definitions of a reported design's fillet ran out of their time).
thread_local int t_fillet_depth = 0;

// Set by the outermost fillet() (mitcad#4507): whether the fillet's own
// selection, as given and before any tangent chain takes on more edges,
// holds an edge shorter than kShortEdge that is not one point
// (short_selected_edge). Only then does dress() take OCCT's tighter
// tolerances for a short edge (mitcad#4371), on whichever body a way of
// the fillet builds on. False outside a fillet.
thread_local bool t_short_selected = false;
// Set by the outermost fillet() too (mitcad#4855): whether an edge that
// meets the fillet's own selection as given at one of its edges' vertices,
// itself not selected, is shorter than kShortEdge and not one point
// (short_edge_beside). Only then does dress() take the tighter tolerances
// for such an edge beside a selected one. False outside a fillet.
thread_local bool t_short_beside = false;

class ShortSelectedScope {
public:
  ShortSelectedScope(bool short_selected, bool short_beside)
      : m_previous(t_short_selected), m_previous_beside(t_short_beside) {
    t_short_selected = short_selected;
    t_short_beside = short_beside;
  }
  ~ShortSelectedScope() {
    t_short_selected = m_previous;
    t_short_beside = m_previous_beside;
  }
  ShortSelectedScope(const ShortSelectedScope&) = delete;
  ShortSelectedScope& operator=(const ShortSelectedScope&) = delete;

private:
  bool m_previous;
  bool m_previous_beside;
};

class FilletDepthScope {
public:
  FilletDepthScope() { ++t_fillet_depth; }
  ~FilletDepthScope() { --t_fillet_depth; }
  FilletDepthScope(const FilletDepthScope&) = delete;
  FilletDepthScope& operator=(const FilletDepthScope&) = delete;
};

// How many fillets and chamfers are being built, one inside another (a
// fillet's inner tries, a chamfer within a fillet's way): the walked faces
// are put on their analytic surfaces within the walk's tolerance
// (canonical_walked, mitcad#4834) only on the outermost one's result. An
// inner result is built on further by the kernel, which is given the faces
// as it walked them (and the recognition is not paid for on every inner
// try, within an import's time share for each candidate definition).
thread_local int t_dressup_depth = 0;

class DressupDepthScope {
public:
  DressupDepthScope() { ++t_dressup_depth; }
  ~DressupDepthScope() { --t_dressup_depth; }
  DressupDepthScope(const DressupDepthScope&) = delete;
  DressupDepthScope& operator=(const DressupDepthScope&) = delete;
};

// Set while a weighted fillet builds the rolling ball fillet whose blends
// it re-cuts with the conics (weighted_fillet's second pass,
// detail::reweight_blends): that result keeps the faces the kernel walked
// as it walked them, as an inner fillet's does (t_dressup_depth), for the
// re-cut reads each blend's walk from its B-spline. Put on their surfaces
// first (canonical_walked), a ring's closed blend became its torus and the
// re-cut refused it as no walked blend (mitcad#5133, after mitcad#4927).
thread_local bool t_walked_kept = false;

class WalkedKeptScope {
public:
  WalkedKeptScope() : m_previous(t_walked_kept) { t_walked_kept = true; }
  ~WalkedKeptScope() { t_walked_kept = m_previous; }
  WalkedKeptScope(const WalkedKeptScope&) = delete;
  WalkedKeptScope& operator=(const WalkedKeptScope&) = delete;

private:
  bool m_previous;
};

// The setbacks asked for at listed corners of the fillet or chamfer this
// thread builds (mitcad#3952), set by its outermost fillet() or chamfer():
// every way it is built (a group of edges, a split body, the 0.1 % smaller
// retry) sets those corners back by them in place of the worked-out ones.
// Null outside such a fillet or chamfer.
thread_local const std::vector<CornerSetback>* t_asked_setbacks = nullptr;

class AskedSetbacksScope {
public:
  explicit AskedSetbacksScope(const std::vector<CornerSetback>& asked) : m_previous(t_asked_setbacks) {
    t_asked_setbacks = asked.empty() ? nullptr : &asked;
  }
  ~AskedSetbacksScope() { t_asked_setbacks = m_previous; }
  AskedSetbacksScope(const AskedSetbacksScope&) = delete;
  AskedSetbacksScope& operator=(const AskedSetbacksScope&) = delete;

private:
  const std::vector<CornerSetback>* m_previous;
};

// Set while a rounding the kernel's walk left twisted at its default
// tolerances is built again with kFinerWalk (round_edges, mitcad#4481):
// its own tries use them and are not walked finer again.
thread_local bool t_finer_walk = false;

// Set while a ContactLineRidesScope lives on this thread (mitcad#5622).
thread_local bool t_contact_line_rides = false;

class FinerWalkScope {
public:
  FinerWalkScope() : m_previous(t_finer_walk) { t_finer_walk = true; }
  ~FinerWalkScope() { t_finer_walk = m_previous; }
  FinerWalkScope(const FinerWalkScope&) = delete;
  FinerWalkScope& operator=(const FinerWalkScope&) = delete;

private:
  bool m_previous;
};

// Whether MITCAD_DRESSUP_TRIES is set (not empty): TryTime writes its lines
// then (mitcad#4855).
bool tries_trace_on() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_DRESSUP_TRIES") != 0 || value == nullptr) {
      return false;
    }
    const bool set = value[0] != '\0';
    std::free(value);
    return set;
#else
    const char* value = std::getenv("MITCAD_DRESSUP_TRIES");
    return value != nullptr && value[0] != '\0';
#endif
  }();
  return on;
}

// Whether MITCAD_DRESSUP_TRIES is `starts`: TryTime then also writes a
// line when a try begins and at the steps it notes (TryTime::step), at
// once, so that a try that never ends still shows where it runs
// (mitcad#5380: a gear's rounding ran on with no try ended, and no stack
// sample could be taken where the process could not be attached to).
bool tries_starts_on() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_DRESSUP_TRIES") != 0 || value == nullptr) {
      return false;
    }
    const bool set = std::strcmp(value, "starts") == 0;
    std::free(value);
    return set;
#else
    const char* value = std::getenv("MITCAD_DRESSUP_TRIES");
    return value != nullptr && std::strcmp(value, "starts") == 0;
#endif
  }();
  return on;
}

// The folder MITCAD_DRESSUP_DUMP names, empty when it names none
// (mitcad#4993): the outermost fillet's input is written there, to run the
// same rounding again in DRAW on the body the import or the model gave it.
std::string dressup_dump_folder() {
  static const std::string folder = [] {
    std::string named;
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_DRESSUP_DUMP") == 0 && value != nullptr) {
      named = value;
      std::free(value);
    }
#else
    if (const char* value = std::getenv("MITCAD_DRESSUP_DUMP")) {
      named = value;
    }
#endif
    return named;
  }();
  return folder;
}

// Whether the fillet of `feature` is written (dump_fillet_input): every one
// without MITCAD_DRESSUP_DUMP_ONLY, else those it names (feature ids
// separated by commas, e.g. `F152,F153`).
bool dressup_dump_feature(const std::string& feature) {
  static const std::vector<std::string> only = [] {
    std::string named;
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_DRESSUP_DUMP_ONLY") == 0 && value != nullptr) {
      named = value;
      std::free(value);
    }
#else
    if (const char* value = std::getenv("MITCAD_DRESSUP_DUMP_ONLY")) {
      named = value;
    }
#endif
    std::vector<std::string> ids;
    std::size_t from = 0;
    while (from <= named.size()) {
      const std::size_t comma = std::min(named.find(',', from), named.size());
      if (comma > from) {
        ids.push_back(named.substr(from, comma - from));
      }
      from = comma + 1;
    }
    return ids;
  }();
  return only.empty() || std::find(only.begin(), only.end(), feature) != only.end();
}

// With MITCAD_DRESSUP_DUMP: the body of an outermost fillet written as
// `fillet-<stamp>-<n>-<feature>.brep`, and beside it a DRAW script of the
// same name (`.tcl`) that restores it, numbers its edges (`explode b e`,
// the order of TopExp::MapShapes) and rounds each constant set's edges
// with OCCT's own fillet (`blend`); a set of another size is listed in a
// comment. A "dressup-dump:" line on standard error names the files. The
// selection is resolved as the fillet resolves it; one that does not
// resolve is not written (the fillet refuses it in words).
void dump_fillet_input(const std::string& feature, const Shape& body, const std::vector<FilletSet>& sets) {
  const std::string folder = dressup_dump_folder();
  if (folder.empty() || !dressup_dump_feature(feature)) {
    return;
  }
  std::vector<int> owner;
  try {
    owner = select_edges(body, sets);
  } catch (...) {
    return;
  }
  static const std::string stamp = std::to_string(
      std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::system_clock::now().time_since_epoch())
          .count());
  static std::atomic<int> count{0};
  std::string name;
  for (const char c : feature) {
    name += std::isalnum(static_cast<unsigned char>(c)) != 0 ? c : '_';
  }
  const std::string base = folder + "/fillet-" + stamp + "-" + std::to_string(++count) + "-" + name;
  const std::string brep = base + ".brep";
  if (!BRepTools::Write(body.occt(), brep.c_str())) {
    std::fprintf(stderr, "dressup-dump: could not write %s\n", brep.c_str());
    return;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> numbered;
  TopExp::MapShapes(body.occt(), TopAbs_EDGE, numbered);
  std::string script = "# fillet " + feature + " (mitcad#4993: MITCAD_DRESSUP_DUMP)\nrestore " + brep +
                       " b\nexplode b e\n";
  for (std::size_t s = 0; s < sets.size(); ++s) {
    char radius[32];
    std::snprintf(radius, sizeof radius, "%.17g", sets[s].radius);
    std::string edges;
    std::string pairs;
    for (std::size_t e = 0; e < owner.size(); ++e) {
      if (owner[e] == static_cast<int>(s)) {
        const std::string edge = "b_" + std::to_string(numbered.FindIndex(body.edge(static_cast<int>(e))));
        edges += " " + edge;
        pairs += std::string(" ") + radius + " " + edge;
      }
    }
    if (sets[s].size == FilletSize::Constant) {
      // (A radius before each edge: `blend result shape r1 e1 r2 e2 ...`.)
      script += "blend r" + std::to_string(s) + " b" + pairs + "\ncheckshape r" + std::to_string(s) + "\n";
    } else {
      script += "# set " + std::to_string(s) + " (not constant, first size " + radius + "):" + edges + "\n";
    }
  }
  const std::string tcl = base + ".tcl";
  if (std::FILE* file = std::fopen(tcl.c_str(), "w")) {
    std::fputs(script.c_str(), file);
    std::fclose(file);
  }
  std::fprintf(stderr, "dressup-dump: fillet %s: wrote %s and %s\n", feature.c_str(), brep.c_str(), tcl.c_str());
}

// With MITCAD_DRESSUP_DUMP: a weighted fillet's rolling ball result, before
// the re-cut with the conics (weighted_fillet, mitcad#5074), written as
// `fillet-rolled-<stamp>-<n>-<feature>.brep` beside the inputs, so that a
// re-cut that fails can be run again on the body it was given.
void dump_rolled_result(const std::string& feature, const Shape& rolled) {
  const std::string folder = dressup_dump_folder();
  if (folder.empty() || !dressup_dump_feature(feature)) {
    return;
  }
  static const std::string stamp = std::to_string(
      std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::system_clock::now().time_since_epoch())
          .count());
  static std::atomic<int> count{0};
  std::string name;
  for (const char c : feature) {
    name += std::isalnum(static_cast<unsigned char>(c)) != 0 ? c : '_';
  }
  const std::string brep = folder + "/fillet-rolled-" + stamp + "-" + std::to_string(++count) + "-" + name + ".brep";
  if (!BRepTools::Write(rolled.occt(), brep.c_str())) {
    std::fprintf(stderr, "dressup-dump: could not write %s\n", brep.c_str());
    return;
  }
  std::fprintf(stderr, "dressup-dump: fillet %s: its rolling ball result before the re-cut: wrote %s\n",
               feature.c_str(), brep.c_str());
}

// The fewest seconds a kernel fillet build takes to be written with
// MITCAD_DRESSUP_DUMP (dump_kernel_build): MITCAD_DRESSUP_DUMP_BUILDS, 0
// (none written) when it is not set or not a positive number.
double dressup_dump_builds() {
  static const double least = [] {
    std::string named;
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_DRESSUP_DUMP_BUILDS") == 0 && value != nullptr) {
      named = value;
      std::free(value);
    }
#else
    if (const char* value = std::getenv("MITCAD_DRESSUP_DUMP_BUILDS")) {
      named = value;
    }
#endif
    char* end = nullptr;
    const double parsed = std::strtod(named.c_str(), &end);
    return named.empty() || end == named.c_str() || !(parsed > 0.0) ? 0.0 : parsed;
  }();
  return least;
}

// One edge given to a kernel fillet build, in the order it was added
// (dump_kernel_build): its index in the body, and its constant radius, or
// a negative one for an edge of another size (variable, spline).
struct BuildEdge {
  int edge;
  double radius;
};

// With MITCAD_DRESSUP_DUMP and MITCAD_DRESSUP_DUMP_BUILDS (mitcad#5461):
// one kernel fillet build of round_edges (a foot corners' pass, a retry)
// that took at least that many seconds (`seconds`, ending as `outcome`
// says), written as it was given to the kernel, to run and time that very
// build in the OCCT lab: the body (which the build does not change) as
// `build-<stamp>-<n>-<feature>-<edges>.brep` and beside it a DRAW script
// of the same name (`.tcl`) that restores it from its own folder, numbers
// its edges (`explode b e`) and builds the rounding as MitCad does
// (`mitcadblend`: the contours stopped at the given edges' turns and
// carried across notches) with the edges in the order they were added,
// timed (`dchrono`). What `mitcadblend` does not set (tight or finer walks,
// the kernel's ends, vanishing ends, slivers rolled on past, edges of other
// sizes) is listed in comments. A "dressup-dump:" line on standard error
// names the files.
void dump_kernel_build(const std::string& feature, const Shape& body, const std::vector<BuildEdge>& added,
                       const std::string& notes, double seconds, const std::string& outcome) {
  const double least = dressup_dump_builds();
  if (least <= 0.0 || seconds < least) {
    return;
  }
  const std::string folder = dressup_dump_folder();
  if (folder.empty() || !dressup_dump_feature(feature)) {
    return;
  }
  static const std::string stamp = std::to_string(
      std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::system_clock::now().time_since_epoch())
          .count());
  static std::atomic<int> count{0};
  std::string name;
  for (const char c : feature) {
    name += std::isalnum(static_cast<unsigned char>(c)) != 0 ? c : '_';
  }
  const std::string base = folder + "/build-" + stamp + "-" + std::to_string(++count) + "-" + name + "-" +
                           std::to_string(added.size());
  const std::string brep = base + ".brep";
  if (!BRepTools::Write(body.occt(), brep.c_str())) {
    std::fprintf(stderr, "dressup-dump: could not write %s\n", brep.c_str());
    return;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> numbered;
  TopExp::MapShapes(body.occt(), TopAbs_EDGE, numbered);
  std::string pairs;
  std::string other;
  for (const BuildEdge& given : added) {
    const std::string edge = "b_" + std::to_string(numbered.FindIndex(body.edge(given.edge)));
    if (given.radius > 0.0) {
      char radius[32];
      std::snprintf(radius, sizeof radius, "%.17g", given.radius);
      pairs += std::string(" ") + radius + " " + edge;
    } else {
      other += " " + edge;
    }
  }
  char took[64];
  std::snprintf(took, sizeof took, "%.3f", seconds);
  std::string script = "# kernel fillet build of " + feature + ", " + std::to_string(added.size()) + " edges, " +
                       outcome + " in " + took + " s (mitcad#5461: MITCAD_DRESSUP_DUMP_BUILDS)\n";
  if (!notes.empty()) {
    script += "# not set by mitcadblend:" + notes + "\n";
  }
  if (!other.empty()) {
    script += "# edges of other sizes, left out:" + other + "\n";
  }
  const std::string file_name = brep.substr(brep.find_last_of("/\\") + 1);
  script += "pload MODELING\nrestore " + file_name + " b\nexplode b e\ndchrono t -restart\nmitcadblend r b" + pairs +
            "\ndchrono t -stop -counter kernel_build\ncheckshape r\n";
  const std::string tcl = base + ".tcl";
  if (std::FILE* file = std::fopen(tcl.c_str(), "w")) {
    std::fputs(script.c_str(), file);
    std::fclose(file);
  }
  std::fprintf(stderr, "dressup-dump: fillet %s: a kernel build of %zu edges, %s in %s s: wrote %s and %s\n",
               feature.c_str(), added.size(), outcome.c_str(), took, brep.c_str(), tcl.c_str());
}

// How many TryTime scopes of this thread are open, for the lines' indent.
thread_local int t_try_depth = 0;

class TryTime;
// The innermost TryTime of this thread that is timing (mark_try).
thread_local TryTime* t_innermost_try = nullptr;

// With MITCAD_DRESSUP_TRIES: a "dressup-tries:" line on standard error when
// a try of a fillet or chamfer ends (the whole outermost fillet or chamfer,
// each way dress() takes, each kernel rounding or bevel), indented by how
// deep it runs inside other tries, with how it ended (returned, or left by
// an exception, "(cancelled)" where the operation's cancel was asked for
// then, mitcad#5376), what it noted on the way (`mark`: the kernel's build and
// how it ended) and its time (mitcad#4855: three CLI tests of reported and
// imported designs grew from about a minute to four, and nothing said which
// tries of which rounding or bevel took the time). Nothing is written, and
// nothing is timed, without the variable.
class TryTime {
public:
  TryTime(const std::string& feature, std::string what) : m_on(tries_trace_on()) {
    if (m_on) {
      m_feature = feature;
      m_what = std::move(what);
      m_exceptions = std::uncaught_exceptions();
      m_start = std::chrono::steady_clock::now();
      if (tries_starts_on()) {
        std::fprintf(stderr, "dressup-tries-start: %*s%s %s\n", 2 * t_try_depth, "", m_feature.c_str(),
                     m_what.c_str());
        std::fflush(stderr);
      }
      ++t_try_depth;
      m_outer = t_innermost_try;
      t_innermost_try = this;
    }
  }
  ~TryTime() {
    if (!m_on) {
      return;
    }
    t_innermost_try = m_outer;
    --t_try_depth;
    // (Left while the operation's cancel was asked for: noticed it here,
    // mitcad#5376.)
    const char* how = std::uncaught_exceptions() <= m_exceptions ? "returned"
                      : cancel_requested()                      ? "left by an exception (cancelled)"
                                                                : "left by an exception";
    std::fprintf(stderr, "dressup-tries: %*s%s %s: %s%s in %.3f s\n", 2 * t_try_depth, "", m_feature.c_str(),
                 m_what.c_str(), how, m_marks.c_str(), elapsed());
  }
  TryTime(const TryTime&) = delete;
  TryTime& operator=(const TryTime&) = delete;

  bool on() const { return m_on; }

  // `words` with the time since the try began, in the try's line.
  void mark(const std::string& words) {
    if (m_on) {
      char at[32];
      std::snprintf(at, sizeof at, " at %.3f s", elapsed());
      m_marks += "; " + words + at;
    }
  }

  // With MITCAD_DRESSUP_TRIES=starts: a line at once that the try reached
  // the step `words` (tries_starts_on).
  void step(const std::string& words) const {
    if (m_on && tries_starts_on()) {
      std::fprintf(stderr, "dressup-tries-step: %*s%s %s: %s at %.3f s\n", 2 * (t_try_depth - 1), "",
                   m_feature.c_str(), m_what.c_str(), words.c_str(), elapsed());
      std::fflush(stderr);
    }
  }

private:
  double elapsed() const { return std::chrono::duration<double>(std::chrono::steady_clock::now() - m_start).count(); }

  bool m_on;
  std::string m_feature;
  std::string m_what;
  std::string m_marks;
  int m_exceptions = 0;
  std::chrono::steady_clock::time_point m_start;
  TryTime* m_outer = nullptr;
};

// `words` with the time since it began in the line of the innermost try
// that is timed (TryTime::mark), for the steps of a helper that has no try
// of its own (mitcad#4855: a rounding's 4.9 s ending it where it ran past a
// chain's end, its steps not told apart). Nothing without
// MITCAD_DRESSUP_TRIES.
void mark_try(const std::string& words) {
  if (t_innermost_try != nullptr) {
    t_innermost_try->mark(words);
  }
}

// The number of edges `owner` selects, for TryTime's words.
std::string selected_count(const std::vector<int>& owner) {
  return std::to_string(std::count_if(owner.begin(), owner.end(), [](int s) { return s >= 0; })) + " edges";
}

// The setback asked for at a vertex (its name), or none.
std::optional<double> asked_setback(const std::string& vertex) {
  if (t_asked_setbacks != nullptr) {
    for (const CornerSetback& asked : *t_asked_setbacks) {
      if (asked.vertex == vertex) {
        return asked.distance;
      }
    }
  }
  return std::nullopt;
}

class KernelEndsScope {
public:
  KernelEndsScope() : m_previous(t_kernel_ends) { t_kernel_ends = true; }
  ~KernelEndsScope() { t_kernel_ends = m_previous; }
  KernelEndsScope(const KernelEndsScope&) = delete;
  KernelEndsScope& operator=(const KernelEndsScope&) = delete;

private:
  bool m_previous;
};

// Set while over_partial_chains dresses the body with the material past
// the crease planes taken off (mitcad#3743): the dressup on that body does
// not try those planes again.
thread_local bool t_crease_ends = false;

class CreaseEndsScope {
public:
  CreaseEndsScope() : m_previous(t_crease_ends) { t_crease_ends = true; }
  ~CreaseEndsScope() { t_crease_ends = m_previous; }
  CreaseEndsScope(const CreaseEndsScope&) = delete;
  CreaseEndsScope& operator=(const CreaseEndsScope&) = delete;

private:
  bool m_previous;
};

// A fillet or chamfer of edges with a corner inside them (mitcad#2736,
// edge_corner_split.hpp): `build` (the dressup itself) made on the body
// whose creased faces are split there, each piece of such an edge in its
// edge's set, and its result's faces and its errors named after the
// input's edges (a piece's bevel or rounding `<feature>:chamfer(<edge>)#k`,
// k its place along the edge, as vanishing_split.hpp names them); where
// that fails, `build` on the input as it is, and where that fails too the
// split body's error. Null where no selected edge has such a corner or
// the split cannot be made; the dressup then goes on with the input as it
// is.
template <class Set, class Build>
ShapePtr over_edge_corners(const std::string& feature, const Shape& input, const std::vector<Set>& sets,
                           Build&& build) {
  if (t_corner_split) {
    return nullptr;
  }
  std::vector<int> owner;
  try {
    owner = select_edges(input, sets);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception&) {
    return nullptr; // the dressup names what is wrong with the selection
  }
  std::optional<detail::CornerSplit> split = detail::split_at_edge_corners(input, owner, sets.size());
  if (!split) {
    return nullptr;
  }
  std::vector<Set> on_split = sets;
  for (std::size_t s = 0; s < on_split.size(); ++s) {
    on_split[s].edges = split->edges[s];
    on_split[s].faces.clear();
  }
  const CornerSplitScope scope;
  // Where the split body fails, the input as it is, so that what the
  // kernel built before is built still; else the split body's error.
  const auto unsplit = [&]() -> ShapePtr {
    try {
      return build(input, sets);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception&) {
      return nullptr;
    }
  };
  try {
    return detail::with_unsplit_names(build(*split->body, on_split), split->names, feature);
  } catch (const Refused& refused) {
    // (Refused on the split body: the input as it is not tried, mitcad#3479.)
    throw Refused(detail::with_unsplit_names(refused.what(), split->names));
  } catch (const Cancelled&) {
    throw;
  } catch (const std::invalid_argument& error) {
    const std::string text = detail::with_unsplit_names(error.what(), split->names);
    if (ShapePtr plain = unsplit()) {
      return plain;
    }
    throw std::invalid_argument(text);
  } catch (const std::runtime_error& error) {
    const std::string text = detail::with_unsplit_names(error.what(), split->names);
    if (text.find("out of memory") == std::string::npos) {
      if (ShapePtr plain = unsplit()) {
        return plain;
      }
    }
    throw std::runtime_error(text);
  }
}

// Set while over_straight_runs bevels the other edges, which hold no run.
thread_local bool t_straight_runs = false;

// (mitcad#4224) A chamfer whose equal-distance sets hold straight runs of
// edges across wedges (straight_run_dressup.hpp): the other selected edges
// bevelled by `build` (the chamfer itself), then each run's one bevel cut
// away along its whole line. Null where there is no run, the other edges
// do not build or the runs cannot be cut; the chamfer then goes on as
// usual (the kernel's own error stands where it fails).
template <class Build>
ShapePtr over_straight_runs(const std::string& feature, const Shape& input, const std::vector<ChamferSet>& sets,
                            Build&& build) {
  if (t_straight_runs) {
    return nullptr;
  }
  std::vector<int> owner;
  try {
    owner = select_edges(input, sets);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception&) {
    return nullptr; // the chamfer names what is wrong with the selection
  }
  std::vector<double> distances;
  for (const ChamferSet& set : sets) {
    distances.push_back(set.spec.type == ChamferType::EqualDistance ? set.spec.distance : 0.0);
  }
  const std::vector<detail::StraightRun> runs = detail::straight_runs(input, owner, distances);
  if (runs.empty()) {
    return nullptr;
  }
  std::vector<char> in_run(owner.size(), 0);
  for (const detail::StraightRun& run : runs) {
    for (const int e : run.edges) {
      in_run[static_cast<std::size_t>(e)] = 1;
    }
  }
  // The other edges, by their names, each in its set.
  std::vector<ChamferSet> rest;
  for (std::size_t s = 0; s < sets.size(); ++s) {
    ChamferSet set = sets[s];
    set.edges.clear();
    set.faces.clear();
    for (std::size_t e = 0; e < owner.size(); ++e) {
      if (owner[e] == static_cast<int>(s) && in_run[e] == 0) {
        const std::string& name = input.edge_name(static_cast<int>(e));
        if (name.empty()) {
          return nullptr;
        }
        set.edges.push_back(name);
      }
    }
    if (!set.edges.empty()) {
      rest.push_back(std::move(set));
    }
  }
  ShapePtr bevelled;
  if (!rest.empty()) {
    struct Guard {
      Guard() { t_straight_runs = true; }
      ~Guard() { t_straight_runs = false; }
      Guard(const Guard&) = delete;
      Guard& operator=(const Guard&) = delete;
    } guard;
    try {
      bevelled = build(input, rest);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception&) {
      return nullptr;
    }
    if (!bevelled) {
      return nullptr;
    }
  }
  return detail::cut_straight_runs(feature, bevelled ? *bevelled : input, runs);
}

// (mitcad#4111) A fillet or chamfer of a body with lines where it touches
// itself held inside faces as internal edges (touching_lines.hpp: two
// triangular prisms joined onto a block, their walls meeting in a corner
// on the block's end face, the corner's line inside that face): OCCT's
// dressup takes an edge of more than two faces for none it can round
// ("ChFi3d_Builder:only 2 faces", at the selected corner or wherever a
// contour passes its vertex), so `build` (the dressup itself) works on the
// body with those lines left out of the faces that hold them, the walls
// meeting in an edge of their own, the selected edges named as there; its
// result's new faces and its errors are named after the input's edges, and
// what is left of the lines goes back into their faces. Null where the
// body holds no such line, or the dressup's edges and its contours from
// them meet none (detail::contours_meet_touching_lines, mitcad#4363); the
// dressup then goes on with the input as it is.
template <class Set, class Build>
ShapePtr over_touching_lines(const std::string& feature, const Shape& input, const std::vector<Set>& sets,
                             Build&& build) {
  std::optional<detail::TouchingApart> apart = detail::touching_lines_apart(input);
  if (!apart) {
    return nullptr;
  }
  std::vector<int> owner;
  try {
    owner = select_edges(input, sets);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception&) {
    return nullptr; // the dressup names what is wrong with the selection
  }
  // (mitcad#4363) Only where the dressup reaches such a line: elsewhere the
  // body as it is (a design's rounding of a pocket's corners far from a
  // slot whose end touches a rounded corner's band from inside: on the
  // body apart, the band's two pieces, which the line bounds, were joined
  // after the rounding and the line lost).
  std::vector<int> selected;
  for (int e = 0; e < input.edge_count(); ++e) {
    if (owner[static_cast<std::size_t>(e)] >= 0) {
      selected.push_back(e);
    }
  }
  if (!detail::contours_meet_touching_lines(input, selected)) {
    return nullptr;
  }
  std::vector<Set> on_apart = sets;
  for (Set& set : on_apart) {
    set.edges.clear();
    set.faces.clear();
  }
  for (int e = 0; e < input.edge_count(); ++e) {
    const int set = owner[static_cast<std::size_t>(e)];
    if (set < 0) {
      continue;
    }
    const int at = apart->edges[static_cast<std::size_t>(e)];
    if (at < 0 || apart->body->edge_name(at).empty()) {
      return nullptr;
    }
    on_apart[static_cast<std::size_t>(set)].edges.push_back(apart->body->edge_name(at));
  }
  try {
    const ShapePtr made = detail::with_unsplit_names(build(*apart->body, on_apart), apart->names, feature);
    return detail::with_touching_lines(made, *apart);
  } catch (const Refused& refused) {
    throw Refused(detail::with_unsplit_names(refused.what(), apart->names));
  } catch (const Cancelled&) {
    throw;
  } catch (const OpenResult&) {
    throw;
  } catch (const std::invalid_argument& error) {
    const std::string text = detail::with_unsplit_names(error.what(), apart->names);
    if (text == error.what()) {
      throw;
    }
    throw std::invalid_argument(text);
  } catch (const std::runtime_error& error) {
    const std::string text = detail::with_unsplit_names(error.what(), apart->names);
    if (text == error.what()) {
      throw;
    }
    throw std::runtime_error(text);
  }
}

// Set while a dressup builds on the body without the jogs in its chains
// (over_chain_jogs): none is looked for again there.
thread_local bool t_chain_jogs = false;

// With MITCAD_DRESSUP_TRACE, a line saying why the dressup does not build
// over the jogs (mitcad#5169).
void chain_jogs_trace(const std::string& what) {
  if (detail::chamfer_trace_on()) {
    detail::trace_line("chain jogs: " + what);
  }
}

// (mitcad#5169) A fillet or chamfer whose chains break at a jog: a face no
// wider than a micrometre across the rim, with an edge that short there,
// the rim's edges on its two sides running on into each other
// (chain_jogs.hpp: a drawing's outline closed a hundredth of a micrometre
// short of its start, extruded into a pocket; the chain stopped at the
// jog on both sides, and the geometry kernel could not end the rounding
// against a face that thin, at any radius). `build` (the dressup itself)
// works on the body without those faces (narrow_faces.hpp, sewn within
// the jog's size), the selected edges named as there: the faces keep
// their names, so the edges between them do too, and the chain runs on
// round the whole rim. Its errors are the dressup's on that body. Null
// where the chains meet no jog, or a selected edge has no name of its own
// on that body; the dressup then goes on with the input as it is.
template <class Set, class Build>
ShapePtr over_chain_jogs(const Shape& input, const std::vector<Set>& sets, Build&& build) {
  if (t_chain_jogs) {
    return nullptr;
  }
  chain_jogs_trace("looked for in the chains of " + std::to_string(sets.size()) + " sets on a body of " +
                   std::to_string(input.edge_count()) + " edges");
  std::vector<int> owner;
  try {
    owner = select_edges(input, sets);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception& error) {
    chain_jogs_trace(std::string("the selection does not resolve: ") + error.what());
    return nullptr; // the dressup names what is wrong with the selection
  }
  std::vector<char> runs_on;
  for (const Set& set : sets) {
    runs_on.push_back(set.tangent_chain ? 1 : 0);
  }
  ShapeMap jogs;
  ShapePtr cleared;
  try {
    OCC_CATCH_SIGNALS
    std::vector<int> chain = owner;
    detail::follow_tangent_chains(input, chain, runs_on);
    jogs = detail::chain_jog_faces(input, chain, runs_on);
    if (jogs.IsEmpty()) {
      chain_jogs_trace("none in the chains");
      return nullptr;
    }
    int taken = 0;
    cleared = detail::without_narrow_faces(input, jogs, ShapeMap(), detail::kChainJog, taken, std::string());
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure& failure) {
    chain_jogs_trace(std::string("the geometry kernel failed taking them out: ") +
                     (failure.what() ? failure.what() : ""));
    return nullptr;
  } catch (const std::exception& error) {
    chain_jogs_trace(std::string("taking them out failed: ") + error.what());
    return nullptr;
  }
  if (!cleared) {
    chain_jogs_trace("taking them out left no body");
    return nullptr;
  }
  // The jogs' own edges go with them.
  ShapeMap gone;
  for (int i = 1; i <= jogs.Extent(); ++i) {
    TopExp::MapShapes(jogs(i), TopAbs_EDGE, gone);
  }
  std::vector<Set> on_cleared = sets;
  for (Set& set : on_cleared) {
    set.edges.clear();
    set.faces.clear();
  }
  for (int e = 0; e < input.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    const int set = owner[static_cast<std::size_t>(e)];
    if (set < 0 || gone.Contains(input.edge(e))) {
      continue;
    }
    const std::string& name = input.edge_name(e);
    if (name.empty() || cleared->find_edges(name).size() != 1) {
      chain_jogs_trace("the selected edge " + (name.empty() ? "#" + std::to_string(e) : name) + " is " +
                       std::to_string(name.empty() ? 0 : cleared->find_edges(name).size()) +
                       " edges of the body without the jogs, not one");
      return nullptr;
    }
    on_cleared[static_cast<std::size_t>(set)].edges.push_back(name);
  }
  struct Guard {
    Guard() { t_chain_jogs = true; }
    ~Guard() { t_chain_jogs = false; }
    Guard(const Guard&) = delete;
    Guard& operator=(const Guard&) = delete;
  } guard;
  return build(*cleared, on_cleared);
}

// Whether edge `a` runs along edge `b`: its ends and its middle lie on b
// within their tolerances.
bool runs_along(const TopoDS_Edge& a, const TopoDS_Edge& b) {
  if (BRep_Tool::Degenerated(a) || BRep_Tool::Degenerated(b)) {
    return false;
  }
  const BRepAdaptor_Curve curve(a);
  const double tolerance = BRep_Tool::Tolerance(a) + BRep_Tool::Tolerance(b) + Precision::Confusion();
  for (const double t : {0.0, 0.5, 1.0}) {
    const gp_Pnt p = curve.Value(curve.FirstParameter() + t * (curve.LastParameter() - curve.FirstParameter()));
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), b);
    if (!distance.IsDone() || distance.Value() > tolerance) {
      return false;
    }
  }
  return true;
}

// A face of the body that the rounding or chamfer of one of its edges
// consumed, where the blend's contact runs along the face's far edge (a
// face exactly as wide as the contact distance, or a blend rolling on that
// edge, mitcad#121), lives on in the blend's face: it now meets the faces
// beyond in the old edges. The blend's face also takes the consumed face's
// names, so that those edges keep their names (a later rounding of the
// same item, one tangent chain at a time, still finds them). Only a face
// at the edges of one contour is named so; a blend that runs onto the face
// beyond touches none of the face's edges and takes no names.
void name_consumed_faces(BRepFilletAPI_LocalOperation& maker, const Shape& body, detail::FaceNamer& namer) {
  ShapeMap contours;
  for (int ic = 1; ic <= maker.NbContours(); ++ic) {
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      contours.Add(maker.Edge(ic, ie));
    }
  }
  for (int f = 0; f < body.face_count(); ++f) {
    const TopoDS_Face& face = body.face(f);
    if (body.face_names(f).empty() || !maker.IsDeleted(face)) {
      continue;
    }
    int contour = 0;
    std::vector<TopoDS_Edge> at;   // the contours' edges of the face
    std::vector<TopoDS_Edge> rest; // its other edges
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (!contours.Contains(edge)) {
        rest.push_back(edge);
        continue;
      }
      const int ic = maker.Contour(edge);
      contour = (contour == 0 || contour == ic) ? ic : -1;
      at.push_back(edge);
    }
    if (contour <= 0) {
      continue;
    }
    for (const TopoDS_Edge& edge : at) {
      for (const TopoDS_Shape& image : maker.Generated(edge)) {
        if (image.ShapeType() != TopAbs_FACE || !namer.contains(image)) {
          continue;
        }
        bool along = false;
        for (TopExp_Explorer e(image, TopAbs_EDGE); e.More() && !along; e.Next()) {
          for (const TopoDS_Edge& old : rest) {
            if (runs_along(TopoDS::Edge(e.Current()), old)) {
              along = true;
              break;
            }
          }
        }
        if (along) {
          namer.add(image, body.face_names(f), -1);
        }
      }
    }
  }
}

// Faces of the result still without a name after the history and the
// body's surfaces named the others: faces of the dressup that OCCT's
// history gives no contour edge (a rounding of an edge at a pocket's
// corners, its stripe's ends rebuilt where its ball rolled on the far edge
// of a face it takes away, mitcad#1118). Each is named after the named
// contour edge nearest it, as the faces generated from that edge are, where
// no face holds that edge's dressup name yet (a face the history gave the
// name keeps it whole).
void name_after_nearest_edge(BRepFilletAPI_LocalOperation& maker, const std::string& feature, const char* role,
                             const Shape& body, detail::FaceNamer& namer) {
  ShapeMap faces;
  TopExp::MapShapes(maker.Shape(), TopAbs_FACE, faces);
  std::set<std::string> held;
  for (int ic = 1; ic <= maker.NbContours(); ++ic) {
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      if (const auto name = body.name_of_edge(maker.Edge(ic, ie))) {
        const std::string dressup = face_name(feature, role, *name);
        if (namer.holds(dressup)) {
          held.insert(dressup);
        }
      }
    }
  }
  // The named contour edges in the contours' order, with their boxes.
  struct Named {
    TopoDS_Edge edge;
    std::string name;
    Bnd_Box box;
  };
  std::vector<Named> named;
  for (int ic = 1; ic <= maker.NbContours(); ++ic) {
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      if (const auto name = body.name_of_edge(maker.Edge(ic, ie))) {
        Named n{maker.Edge(ic, ie), *name, Bnd_Box()};
        BRepBndLib::Add(n.edge, n.box);
        named.push_back(std::move(n));
      }
    }
  }
  for (int f = 1; f <= faces.Extent(); ++f) {
    if (namer.named(faces(f))) {
      continue;
    }
    // The edges by the distance of their boxes from the face's: an edge
    // whose box lies farther than the nearest edge found so far is not
    // nearer (an exact distance between a free-form face and every edge
    // took a minute on a fillet of 60 edges with a few such faces,
    // mitcad#1987). The first in the contours' order wins a tie, as when
    // every edge was measured.
    Bnd_Box face_box;
    BRepBndLib::Add(faces(f), face_box);
    std::vector<std::pair<double, std::size_t>> order;
    for (std::size_t k = 0; k < named.size(); ++k) {
      order.emplace_back(face_box.IsVoid() || named[k].box.IsVoid() ? 0.0 : face_box.Distance(named[k].box), k);
    }
    std::sort(order.begin(), order.end());
    std::optional<std::size_t> nearest;
    double distance = 0.0;
    for (const auto& [lower, k] : order) {
      if (nearest && lower > distance) {
        break;
      }
      try {
        OCC_CATCH_SIGNALS
        BRepExtrema_DistShapeShape between(faces(f), named[k].edge);
        if (between.IsDone() &&
            (!nearest || between.Value() < distance || (between.Value() == distance && k < *nearest))) {
          nearest = k;
          distance = between.Value();
        }
      } catch (const Standard_Failure&) {
      }
    }
    if (nearest && held.count(face_name(feature, role, named[*nearest].name)) == 0) {
      namer.add(faces(f), face_name(feature, role, named[*nearest].name));
    }
  }
}

// A dressup's result with an edge whose tolerance ran away (mitcad#3066,
// GitHub mitcad/Mitcad#1066): the geometry kernel can build a corner where
// its roundings meet with an edge between two of its pieces that lies far
// off their faces. A 10 mm capital A 1 mm tall, its top rounded at 0.25 mm
// (where the roundings of the short arcs at its inner apex meet): an edge
// 1.4 mm long with a tolerance of 3.8e9 mm, its two faces' areas computed
// as 1e14 mm2 and the body's volume as -1.5e15 mm3. OCCT's checker accepts
// it, and the view's meshing then works on those faces without end (the
// preview waited 78 s for a Cancel; at 0.2 mm the same corner is built
// right and meshes in milliseconds). Such an edge is one whose tolerance
// is larger than the whole input (its box's diagonal) and than ten times
// the input's largest tolerance, which no rounding or bevel of the input
// needs. The result is refused in words, with a smaller size to try, the
// faces beside the edge painted: thrown as Refused, which ends the whole
// operation at once (mitcad#3479; the ways round a failure, the smaller
// retry, the rings, the split bodies and the passes that catch an
// attempt's errors, would only stand in for the dressup asked for, and
// took their time to do so) and reaches the caller as a
// std::invalid_argument.
void refuse_runaway_edges(const Shape& result, const Shape& input, const char* role) {
  double across = 0.0;
  double limit = 0.0;
  try {
    OCC_CATCH_SIGNALS
    Bnd_Box box;
    BRepBndLib::Add(input.occt(), box, false);
    if (box.IsVoid()) {
      return;
    }
    across = std::sqrt(box.SquareExtent());
    limit = std::max({across, 10.0 * BRep_Tool::MaxTolerance(input.occt(), TopAbs_EDGE),
                      10.0 * BRep_Tool::MaxTolerance(input.occt(), TopAbs_VERTEX)});
  } catch (const Standard_Failure&) {
    return;
  }
  ShapeMap edges;
  TopExp::MapShapes(result.occt(), TopAbs_EDGE, edges);
  int runaway = 0;
  double worst = 0.0;
  TopoDS_Shape worst_edge;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const double tolerance = BRep_Tool::Tolerance(TopoDS::Edge(edges(i)));
    if (tolerance > limit) {
      ++runaway;
      if (tolerance > worst) {
        worst = tolerance;
        worst_edge = edges(i);
      }
    }
  }
  if (runaway == 0) {
    return;
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(result.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<ErrorPlace> places;
  std::vector<std::string> beside;
  const int index = faces_of.FindIndex(worst_edge);
  if (index > 0) {
    ShapeMap seen;
    for (const TopoDS_Shape& face : faces_of(index)) {
      const int f = result.face_index(face);
      if (f < 0 || seen.Contains(face) || result.face_names(f).empty()) {
        continue;
      }
      seen.Add(face);
      places.push_back(face_place(result.face_names(f).front()));
      beside.push_back(result.face_names(f).front());
    }
  }
  const bool chamfer = std::strcmp(role, "chamfer") == 0;
  const std::string what = chamfer ? "bevel" : "rounding";
  const std::string size_word = chamfer ? "distance" : "radius";
  char numbers[96];
  std::snprintf(numbers, sizeof numbers, "a tolerance of %.2e mm where the body is %.3f mm across", worst, across);
  std::string faces_text;
  for (const std::string& name : beside) {
    faces_text += (faces_text.empty() ? "; between " : " and ") + name;
  }
  const std::string more = runaway > 1 ? " (" + std::to_string(runaway - 1) + " more such edges)" : std::string();
  throw Refused(
      std::string(role) + " failed; " +
      placed_error("at this size the geometry kernel builds the " + what +
                       " malformed: where the pieces of a corner meet, their edge lies far off their faces. "
                       "Try a smaller " +
                       size_word,
                   "the " + what + " has an edge between two of its pieces with " + numbers + more + faces_text,
                   places));
}

// Names the result of a fillet or chamfer: the faces generated from every
// edge of the contours (the tangent chains included) and their vertices.
ShapePtr name_result(BRepFilletAPI_LocalOperation& maker, const std::string& feature,
                     const char* role, const Shape& body) {
  detail::FaceNamer namer(maker.Shape());
  namer.carry(maker, body);
  ShapeMap vertices;
  ShapeMap touched; // the faces at the contours' edges
  const detail::EdgeFaces edge_faces(body);
  for (int ic = 1; ic <= maker.NbContours(); ++ic) {
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      const TopoDS_Edge& edge = maker.Edge(ic, ie);
      if (const auto name = body.name_of_edge(edge)) {
        namer.generated(maker, edge, face_name(feature, role, *name));
      }
      TopExp::MapShapes(edge, TopAbs_VERTEX, vertices);
      const int index = body.edge_index(edge);
      if (index >= 0) {
        for (const int f : edge_faces.at(index)) {
          touched.Add(body.face(f));
        }
      }
    }
  }
  for (int v = 1; v <= vertices.Extent(); ++v) {
    if (const auto name = body.name_of_vertex(vertices(v))) {
      namer.generated(maker, vertices(v), face_name(feature, "corner", *name));
    }
  }
  // The faces generated from an edge of the body outside the contours: port
  // patch 1380 splits a concave contour at an arc of its chain tighter than
  // the ball, and the corner it closes there with the arc's own ball, rolled
  // on between the roundings, is generated from the arc's edge. Unnamed, the
  // corner's edges were unnamed too, and a later sketch's curves along them
  // found no edge to follow (mitcad#1397).
  for (int i = 0; i < body.edge_count(); ++i) {
    const TopoDS_Edge& edge = body.edge(i);
    if (body.edge_name(i).empty() || maker.Contour(edge) != 0 || maker.Generated(edge).IsEmpty()) {
      continue;
    }
    namer.generated(maker, edge, face_name(feature, role, body.edge_name(i)));
  }
  name_consumed_faces(maker, body, namer);
  namer.carry_by_surface(body, role);
  name_after_nearest_edge(maker, feature, role, body, namer);
  namer.finish();
  // An edge far off its faces, refused (mitcad#3066). (On the result with
  // its faces' names only, which is all the check reads: the names of its
  // edges and vertices are worked out once, for the shape returned. Worked
  // out here too, for a shape thrown away, they were a third of a
  // rounding's try on a body of 800 faces, mitcad#5608.)
  refuse_runaway_edges(*namer.shape_with_face_names(), body, role);
  // Vertex tolerances OCCT inflated far beyond what the vertices' edges need
  // (detail::inflated_vertices, mitcad#235) are cut down to it: a result
  // valid with them so is the result; one that is not hid a defect at its
  // corners behind them (an edge ending off its vertex, faces that cannot
  // be oriented), which the booleans after it fail on.
  if (detail::inflated_vertices(namer.result(), false) > 0) {
    const ShapePtr tightened = detail::working_copy(*namer.shape());
    detail::inflated_vertices(tightened->occt(), true);
    if (!BRepCheck_Analyzer(tightened->occt(), true, true).IsValid()) {
      throw std::runtime_error(std::string(role) +
                               " failed; the geometry kernel leaves a corner of the rounding open, its gap hidden "
                               "by a vertex tolerance");
    }
    tightened->set_checked_valid(true);
    require_closed(body.occt(), tightened->occt(), role);
    return tightened;
  }
  // A dressup about as small as the geometry's tolerances: OCCT gives the
  // vertices where its contours stop the tolerance of its usual sizes (a
  // bevel of 0.00002 stopped at its edge's ends, port patch 3780: its end
  // vertices 0.0001, five times its width, where their edges need 1e-7).
  // Such a tolerance swallows a face at the vertex, and the operations after
  // it fail there (a shell's wall: with the rounding beside the bevel taken
  // away, its edges' tolerances grew to twice the bevel's width and the
  // offset failed, mitcad#4463). It is
  // cut down to what the edges need (detail::vertices_wider_than_their_faces)
  // where the result is valid so; else the result stays as OCCT made it.
  if (detail::vertices_wider_than_their_faces(namer.result(), false) > 0) {
    const ShapePtr tightened = detail::working_copy(*namer.shape());
    detail::vertices_wider_than_their_faces(tightened->occt(), true);
    if (BRepCheck_Analyzer(tightened->occt(), true, true).IsValid()) {
      tightened->set_checked_valid(true);
      require_closed(body.occt(), tightened->occt(), role);
      return tightened;
    }
  }
  // One check of a valid result: on a large body BRepCheck takes about as
  // long as the fillet itself (on OCCT's thread pool, mitcad#181). Where the
  // body was found valid, only where the result changed it
  // (detail::is_valid_where_changed, as a boolean's result is checked): the
  // faces the dressup left alone are the body's own. A body with a modelled
  // thread's faces whole over all its turns had them checked again on each
  // rounding after it, their long curves intersected with each other: most
  // of a rounding's time (a design of twelve threads, 0.90.0's release
  // check). Where the faces the result has are not the body's (or the shells
  // are not plain), it checks the whole result as before.
  ShapeMap body_faces;
  if (body.checked_valid().value_or(false)) {
    TopExp::MapShapes(body.occt(), TopAbs_FACE, body_faces);
  }
  const auto result_valid = [&] {
    return body_faces.IsEmpty() ? BRepCheck_Analyzer(namer.result(), true, true).IsValid()
                                : detail::is_valid_where_changed(namer.result(), body_faces);
  };
  bool valid = result_valid();
  if (!valid && detail::widen_inherited_curve_tolerances(namer.result(), body.occt()) > 0) {
    valid = result_valid();
  }
  if (valid) {
    // Found valid: a boolean on it checks only what it changes
    // (detail::is_valid_where_changed).
    namer.set_valid(true);
  } else if (!detail::inherited_faults_only(namer.result(), body.occt(), touched)) {
    // (A result with a gap healing cannot close is refused at once, below,
    // as left open.)
    if (!t_retry && !(closed_solids(body.occt()) && has_open_gap(namer.result()))) {
      if (ShapePtr repaired = healed(*namer.shape(), body)) {
        return repaired;
      }
    }
    // (An open result says so.)
    require_closed(body.occt(), namer.result(), role);
    // Throws with the problem, and where it lies (mitcad#1253), the
    // checker's finding in words (mitcad#4417: the bare "fillet produced
    // an invalid shape" did not say what was wrong).
    try {
      if (const std::optional<detail::CheckFinding> finding = detail::check_finding(namer.result())) {
        throw std::runtime_error(detail::invalid_error(role, *finding, [](const detail::CheckFinding& found) {
          return detail::invalid_result_cause(found);
        }));
      }
    } catch (const Cancelled&) {
      throw;
    } catch (const std::runtime_error& error) {
      throw std::runtime_error(with_faulty_where(error.what(), *namer.shape(), feature, role));
    }
  }
  require_closed(body.occt(), namer.result(), role);
  return namer.shape();
}

// After a contour stopped where its edges turn (port patch 0180), the face
// beyond the crease grows along its edge up to where it cuts the rounding,
// and OCCT keeps the vertex where the contour stopped between the two
// pieces of that edge. The roundings in the files have one edge there: the
// pieces are joined (ShapeUpgrade_UnifySameDomain on edges, every other
// vertex kept; it joins lines and circles, and with `splines` also two
// splines that continue each other, concatenated into one), the faces
// keeping their names.
ShapePtr join_at_turn_stops(const ShapePtr& rounded,
                            const NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& stops,
                            bool splines = false) {
  if (stops.IsEmpty()) {
    return rounded;
  }
  ShapeMap vertices;
  TopExp::MapShapes(rounded->occt(), TopAbs_VERTEX, vertices);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> keep;
  bool any = false;
  for (int v = 1; v <= vertices.Extent(); ++v) {
    if (stops.Contains(vertices(v))) {
      any = true;
    } else {
      keep.Add(vertices(v));
    }
  }
  if (!any) {
    return rounded;
  }
  ShapeUpgrade_UnifySameDomain unify(rounded->occt(), true, false, splines);
  unify.KeepShapes(keep);
  unify.Build();
  ShapeMap edges;
  TopExp::MapShapes(unify.Shape(), TopAbs_EDGE, edges);
  if (edges.Extent() == rounded->edge_count()) {
    return rounded;
  }
  detail::FaceNamer namer(unify.Shape());
  namer.carry(*unify.History(), *rounded);
  namer.carry_by_surface(*rounded, "dressup joined at turn stops");
  namer.finish();
  if (const std::optional<bool> valid = rounded->checked_valid()) {
    namer.set_valid(*valid);
  }
  ShapePtr joined = namer.shape();
  joined->copy_notes(*rounded);
  return joined;
}

// Where OCCT's chamfer is made of pieces on one surface (cut by the faces
// beyond over a gap or up to its ends, port patches 0650 and 0671), its
// contacts along the pieces meet at vertices of their own, two edges each
// between the same two faces. The chamfers in the files have one edge there
// (and OCCT's later roundings of the edges beside them fail at those
// vertices): the result's vertices that are not the input's and where only
// two edges meet, for join_at_turn_stops to join. Contacts on a face beyond
// a narrow one are splines (a fin's side strip under its top's chamfer,
// whose transition piece meets the strip in two edges where the files have
// one; the ball of a later rounding rolling on the strip's edge took the
// short one for the edge it rolls on, and the corner at the strip's end
// left the piece out, mitcad#1388): they are concatenated.
NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> piece_vertices(const Shape& result, const Shape& input) {
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> pieces;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_of;
  TopExp::MapShapesAndUniqueAncestors(result.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_of);
  ShapeMap old;
  TopExp::MapShapes(input.occt(), TopAbs_VERTEX, old);
  for (int v = 1; v <= edges_of.Extent(); ++v) {
    if (edges_of(v).Extent() != 2 || old.Contains(edges_of.FindKey(v))) {
      continue;
    }
    const TopoDS_Vertex& vertex = TopoDS::Vertex(edges_of.FindKey(v));
    const gp_Pnt p = BRep_Tool::Pnt(vertex);
    bool at_old = false;
    for (int o = 1; o <= old.Extent() && !at_old; ++o) {
      at_old = BRep_Tool::Pnt(TopoDS::Vertex(old(o))).Distance(p) <= BRep_Tool::Tolerance(vertex);
    }
    if (!at_old) {
      pieces.Add(vertex);
    }
  }
  return pieces;
}

// The two faces of a body edge; throws for a free edge.
std::pair<int, int> edge_face_pair(const Shape& body, int edge) {
  const std::vector<int> faces = detail::faces_at_edge(body, edge);
  if (faces.size() != 2) {
    throw std::invalid_argument(edges_error(body, {edge}, "an edge does not lie between two faces",
                                            describe_edge(body, edge) + " does not lie between two faces"));
  }
  return {faces[0], faces[1]};
}

// The fillet radius whose rounding is `chord` wide across the edge: with an
// angle a between the faces' normals, r = c / (2 sin(a / 2)).
double chord_radius(const Shape& body, int edge, double chord) {
  const auto [a, b] = edge_face_pair(body, edge);
  const TopoDS_Edge& e = body.edge(edge);
  const double angle = detail::normal_angle(e, body.face(a), body.face(b));
  for (const double t : {0.1, 0.9}) {
    if (std::abs(detail::normal_angle(e, body.face(a), body.face(b), t) - angle) >
        kAngleTolerance) {
      throw std::invalid_argument(edges_error(
          body, {edge}, "unsupported: a chord length fillet on an edge where the angle between the faces varies",
          "unsupported: a chord length fillet on " + describe_edge(body, edge) +
              ", where the angle between the faces varies"));
    }
  }
  if (angle < 1.0e-3) {
    throw std::invalid_argument(edges_error(body, {edge}, "an edge joins its faces tangentially",
                                            describe_edge(body, edge) + " joins its faces tangentially"));
  }
  return chord / (2.0 * std::sin(angle / 2.0));
}

// A spline radius (mitcad#464): degree 1 to 3, 2 to 100 positive control
// radii, its knots rising from 0 to 1, each end repeated degree + 1 times.
void check_spline(const FilletSet& set) {
  const std::size_t n = set.radii.size();
  if (n < 2 || n > 100 || set.knots.size() < n + 2 || set.knots.size() > n + 4 ||
      set.knots.size() - n - 1 >= n) {
    throw std::invalid_argument("a spline radius has degree 1 to 3 and 2 to 100 control radii, and as "
                                "many knots as both and one more");
  }
  const std::size_t degree = set.knots.size() - n - 1;
  for (std::size_t i = 0; i < set.knots.size(); ++i) {
    const double k = set.knots[i];
    const bool end = i <= degree || i + degree + 1 >= set.knots.size();
    if (!std::isfinite(k) || (i > 0 && k < set.knots[i - 1]) ||
        (end && k != (i <= degree ? 0.0 : 1.0))) {
      throw std::invalid_argument("the knots of a spline radius rise from 0 to 1, each end repeated "
                                  "degree + 1 times");
    }
  }
  for (const double radius : set.radii) {
    detail::require_positive("fillet control radius", radius);
  }
}

void check_fillet_set(const FilletSet& set) {
  switch (set.size) {
  case FilletSize::Constant:
    detail::require_positive("fillet radius", set.radius);
    break;
  case FilletSize::ChordLength:
    detail::require_positive("fillet chord length", set.chord);
    break;
  case FilletSize::Variable: {
    // A zero end narrows the rounding to a point on the edge there
    // (mitcad#3798); the mid radii stay above zero.
    for (const auto& [what, radius] : {std::pair<const char*, double>{"start", set.radius},
                                       std::pair<const char*, double>{"end", set.radius2}}) {
      if (!(radius >= 0.0) || !std::isfinite(radius)) {
        throw std::invalid_argument(std::string("a variable fillet's ") + what + " radius must not be negative");
      }
    }
    if (set.radius == 0.0 && set.radius2 == 0.0 && set.mid.empty()) {
      throw std::invalid_argument(
          "a variable fillet with a start and end radius of zero needs a mid radius above zero");
    }
    double last = 0.0;
    for (const auto& [position, radius] : set.mid) {
      if (!(position > last && position < 1.0)) {
        throw std::invalid_argument("the mid radius positions must increase between 0 and 1");
      }
      detail::require_positive("fillet mid radius", radius);
      last = position;
    }
    break;
  }
  case FilletSize::Asymmetric:
    detail::require_positive("fillet distance", set.radius);
    detail::require_positive("second fillet distance", set.radius2);
    break;
  case FilletSize::Spline:
    check_spline(set);
    break;
  case FilletSize::FullRound:
    // (Its radius is worked out on the body before, full_round.hpp.)
    break;
  }
  if (shaped(set) && !(set.weight >= 0.1 && set.weight <= 2.0)) {
    throw std::invalid_argument("the tangency weight must be between 0.1 and 2");
  }
}

// The radius at an abscissa of a smooth law through (abscissa, radius)
// points, level at both ends: the interpolation OCCT makes of the radii
// along a spine (ChFiDS_FilSpine with Law_Interpol), so that radii set at
// further abscissae from it leave the law as it is. With a `period` (the
// length of a closed chain, mitcad#2972) the law is periodic and C1 all
// round, as OCCT's own law over a closed spine: the points, in increasing
// abscissa within one period, go round to the first again a period on.
class RadiusLaw {
public:
  explicit RadiusLaw(const std::vector<gp_Pnt2d>& points, double period = 0.0) : m_period(period) {
    const int n = static_cast<int>(points.size());
    const bool periodic = period > 0.0;
    occ::handle<NCollection_HArray1<double>> values = new NCollection_HArray1<double>(1, n);
    occ::handle<NCollection_HArray1<double>> parameters =
        new NCollection_HArray1<double>(1, periodic ? n + 1 : n);
    for (int i = 0; i < n; ++i) {
      parameters->SetValue(i + 1, points[static_cast<std::size_t>(i)].X());
      values->SetValue(i + 1, points[static_cast<std::size_t>(i)].Y());
    }
    if (periodic) {
      m_first = points.front().X();
      parameters->SetValue(n + 1, m_first + period);
    }
    Law_Interpolate interpolation(values, parameters, periodic, Precision::Confusion());
    if (!periodic) {
      interpolation.Load(0.0, 0.0);
    }
    interpolation.Perform();
    if (!interpolation.IsDone()) {
      throw std::runtime_error("the radii of a variable fillet could not be interpolated");
    }
    m_law = interpolation.Curve();
  }

  double operator()(double abscissa) const {
    if (m_period > 0.0) {
      // Into the law's own period.
      abscissa = m_first + std::fmod(std::fmod(abscissa - m_first, m_period) + m_period, m_period);
    }
    return m_law->Value(abscissa);
  }

private:
  occ::handle<Law_BSpline> m_law;
  double m_period = 0.0;
  double m_first = 0.0;
};

// The natural cubic spline through (abscissa, radius) points, abscissae
// increasing (mitcad#3687): C2, with no bend at the first and the last
// point, straight through two points. A cubic B-spline law with a simple
// knot at each point.
occ::handle<Law_BSpline> natural_radius_law(const std::vector<gp_Pnt2d>& points) {
  const std::size_t n = points.size();
  if (n < 2) {
    throw std::invalid_argument("a variable radius needs two radii");
  }
  std::vector<double> h(n - 1);
  for (std::size_t i = 0; i + 1 < n; ++i) {
    h[i] = points[i + 1].X() - points[i].X();
    if (!(h[i] > Precision::Confusion())) {
      throw std::invalid_argument("the radii of a variable fillet must lie apart along the chain");
    }
  }
  // The second derivatives at the points: zero at the ends, the inner ones
  // from the tridiagonal system of a C2 cubic spline (Thomas' algorithm).
  std::vector<double> bend(n, 0.0);
  if (n > 2) {
    const std::size_t inner = n - 2;
    std::vector<double> diagonal(inner);
    std::vector<double> right(inner);
    for (std::size_t k = 0; k < inner; ++k) {
      const std::size_t i = k + 1;
      diagonal[k] = 2.0 * (h[i - 1] + h[i]);
      right[k] = 6.0 * ((points[i + 1].Y() - points[i].Y()) / h[i] - (points[i].Y() - points[i - 1].Y()) / h[i - 1]);
    }
    for (std::size_t k = 1; k < inner; ++k) {
      const double factor = h[k] / diagonal[k - 1];
      diagonal[k] -= factor * h[k];
      right[k] -= factor * right[k - 1];
    }
    for (std::size_t k = inner; k-- > 0;) {
      const double next = k + 1 < inner ? bend[k + 2] : 0.0;
      bend[k + 1] = (right[k] - h[k + 1] * next) / diagonal[k];
    }
  }
  // Each span a cubic Bezier from its values and end slopes, the spans
  // joined at triple knots; the knots then made simple (the law is C2 there).
  const int spans = static_cast<int>(n - 1);
  NCollection_Array1<double> poles(1, 3 * spans + 1);
  NCollection_Array1<double> knots(1, static_cast<int>(n));
  NCollection_Array1<int> multiplicities(1, static_cast<int>(n));
  for (std::size_t i = 0; i < n; ++i) {
    knots(static_cast<int>(i) + 1) = points[i].X();
    multiplicities(static_cast<int>(i) + 1) = i == 0 || i + 1 == n ? 4 : 3;
  }
  for (std::size_t i = 0; i + 1 < n; ++i) {
    const double y0 = points[i].Y();
    const double y1 = points[i + 1].Y();
    const double chord = (y1 - y0) / h[i];
    const double slope0 = chord - h[i] * (2.0 * bend[i] + bend[i + 1]) / 6.0;
    const double slope1 = chord + h[i] * (bend[i] + 2.0 * bend[i + 1]) / 6.0;
    const int at = 3 * static_cast<int>(i) + 1;
    poles(at) = y0;
    poles(at + 1) = y0 + slope0 * h[i] / 3.0;
    poles(at + 2) = y1 - slope1 * h[i] / 3.0;
    poles(at + 3) = y1;
  }
  occ::handle<Law_BSpline> law = new Law_BSpline(poles, knots, multiplicities, 3);
  for (int k = 2; k < law->NbKnots(); ++k) {
    // (A knot that does not go keeps the same law, only with more poles.)
    law->RemoveKnot(k, 1, Precision::Confusion());
  }
  return law;
}

// The largest radius of the natural law through a variable set's radii
// (it may rise past them between two of them): the law of the relative
// position is the chain's law scaled along it.
double natural_largest_radius(const FilletSet& set) {
  std::vector<gp_Pnt2d> points{{0.0, set.radius}};
  for (const auto& [position, radius] : set.mid) {
    points.emplace_back(position, radius);
  }
  points.emplace_back(1.0, set.radius2);
  const occ::handle<Law_BSpline> law = natural_radius_law(points);
  double largest = 0.0;
  constexpr int kSamples = 256;
  for (int k = 0; k <= kSamples; ++k) {
    largest = std::max(largest, law->Value(static_cast<double>(k) / kSamples));
  }
  for (const gp_Pnt2d& point : points) {
    largest = std::max(largest, point.Y());
  }
  return largest;
}

// Whether a variable set narrows to a point at an end of its chain: its
// start or end radius zero (mitcad#3798).
bool zero_end(const FilletSet& set) {
  return set.size == FilletSize::Variable && (set.radius == 0.0 || set.radius2 == 0.0);
}

// A radius law of a set with a zero end (mitcad#3798) keeps at or above
// zero between `from` and `to`: a smooth law through a zero and the radii
// beside it can swing below zero between them, where no ball rolls.
void require_law_not_negative(const std::function<double(double)>& law, double from, double to) {
  constexpr int kSamples = 512;
  for (int k = 0; k <= kSamples; ++k) {
    if (law(from + (to - from) * k / kSamples) < -Precision::Confusion()) {
      throw std::invalid_argument("the variable radius would drop below zero between the radii given: move "
                                  "the mid radii away from the zero end or make them more alike");
    }
  }
}

// Gives the geometry kernel the radii along edge j of contour ic, whose
// span of the spine's abscissa is [a, b]: the law `radius` at the edge's
// ends, the law's points `law` (abscissa, radius) that fall inside it and,
// `dense`, the law at sixteenths of the edge besides (a law with a zero end,
// mitcad#3798: the kernel's own interpolation through fewer points swings
// below zero beside the zero). As fractions of the edge, increasing.
template <class Radius>
void set_edge_radii(BRepFilletAPI_MakeFillet& maker, int ic, int j, const Radius& radius,
                    const std::vector<gp_Pnt2d>& law, double a, double b, bool dense) {
  if (!(b - a > Precision::Confusion())) {
    return;
  }
  std::vector<gp_Pnt2d> points{{0.0, radius(a)}};
  for (const gp_Pnt2d& point : law) {
    if (point.X() > a + Precision::Confusion() && point.X() < b - Precision::Confusion()) {
      points.emplace_back((point.X() - a) / (b - a), point.Y());
    }
  }
  if (dense) {
    constexpr int kSamples = 16;
    const std::size_t given = points.size();
    for (int k = 1; k < kSamples; ++k) {
      const double u = static_cast<double>(k) / kSamples;
      // (Not right beside a point of the law.)
      const bool apart = std::none_of(points.begin(), points.begin() + static_cast<std::ptrdiff_t>(given),
                                      [u](const gp_Pnt2d& p) { return std::abs(p.X() - u) < 0.25 / kSamples; });
      if (apart) {
        points.emplace_back(u, radius(a + u * (b - a)));
      }
    }
    std::sort(points.begin(), points.end(), [](const gp_Pnt2d& p, const gp_Pnt2d& q) { return p.X() < q.X(); });
  }
  points.emplace_back(1.0, radius(b));
  NCollection_Array1<gp_Pnt2d> array(1, static_cast<int>(points.size()));
  for (std::size_t k = 0; k < points.size(); ++k) {
    array(static_cast<int>(k) + 1) = points[k];
  }
  maker.SetRadius(array, ic, j);
}

// The radii of a variable set's closed chain (mitcad#2972): the start and
// the end radius meet at the start (the set's start vertex, else OCCT's
// first vertex of the spine), the mid radii at their fractions of the
// chain's length from there in the spine's direction; the law is periodic.
// Its points are given to OCCT per edge, at the edge's ends and the radii
// that fall on it: over a closed spine OCCT interpolates them periodically.
void add_closed_variable(BRepFilletAPI_MakeFillet& maker, const Shape& body, const FilletSet& set, int ic,
                         double scale) {
  const double r1 = set.radius * scale;
  const double r2 = set.radius2 * scale;
  if (std::abs(r1 - r2) > Precision::Confusion() * std::max(1.0, scale)) {
    // (A zero at the start: the rounding narrows to a point there, so the
    // radius on both sides of it is zero, mitcad#3798.)
    if (set.mid.empty() && set.start_vertex.empty() && !zero_end(set)) {
      return; // (OCCT's law from the start round to it, as before)
    }
    throw std::invalid_argument("around a closed chain the start and end radii meet at the same point and "
                                "must be equal");
  }
  const int edges = maker.NbEdges(ic);
  const double length = maker.Length(ic);
  if (!(length > Precision::Confusion())) {
    throw std::invalid_argument("the edges' chain has no length");
  }
  // Each edge's abscissae along the spine: its start and end, the last
  // edge's end the spine's length (its vertex is the spine's first).
  std::vector<std::pair<double, double>> spans;
  for (int j = 1; j <= edges; ++j) {
    const TopoDS_Edge& edge = maker.Edge(ic, j);
    double a = maker.Abscissa(ic, TopExp::FirstVertex(edge));
    double b = maker.Abscissa(ic, TopExp::LastVertex(edge));
    if (j == edges) {
      a = std::max(a, b);
      b = length;
    } else if (a > b) {
      std::swap(a, b);
    }
    spans.emplace_back(a, b);
  }
  double start = 0.0;
  if (!set.start_vertex.empty()) {
    const std::vector<int> found = body.find_vertices(set.start_vertex);
    if (found.size() != 1) {
      throw std::invalid_argument(placed_error("the body has no such start vertex",
                                              "the body has no vertex " + set.start_vertex));
    }
    const TopoDS_Shape& vertex = body.vertex(found.front());
    bool on_chain = false;
    for (int j = 1; j <= edges && !on_chain; ++j) {
      const TopoDS_Edge& edge = maker.Edge(ic, j);
      if (TopExp::FirstVertex(edge).IsSame(vertex)) {
        start = spans[static_cast<std::size_t>(j - 1)].first;
        on_chain = true;
      } else if (TopExp::LastVertex(edge).IsSame(vertex)) {
        start = j == edges ? 0.0 : spans[static_cast<std::size_t>(j - 1)].second;
        on_chain = true;
      }
    }
    if (!on_chain) {
      throw std::invalid_argument(placed_error("the start vertex is not on the edges' chain",
                                              "vertex " + set.start_vertex + " is not on the edges' chain",
                                              {vertex_place(set.start_vertex)}));
    }
  }
  if (set.mid.empty()) {
    return; // (one radius all round)
  }
  // The law's points within one period, in increasing abscissa.
  std::vector<gp_Pnt2d> law{{start, r1}};
  for (const auto& [position, radius] : set.mid) {
    law.emplace_back(std::fmod(start + position * length, length), radius * scale);
  }
  std::sort(law.begin(), law.end(), [](const gp_Pnt2d& p, const gp_Pnt2d& q) { return p.X() < q.X(); });
  if (zero_end(set)) {
    // A zero at the start (mitcad#3798): the law level there from both
    // sides, the smooth law from the start round to it level at both ends
    // (a periodic one through a zero has a slope there, so it drops below
    // zero on one side), given densely.
    std::vector<gp_Pnt2d> along{{0.0, 0.0}};
    for (const auto& [position, radius] : set.mid) {
      along.emplace_back(position * length, radius * scale);
    }
    along.emplace_back(length, 0.0);
    const RadiusLaw level(along);
    const auto radius = [&level, start, length](double s) {
      return std::max(0.0, level(std::fmod(std::fmod(s - start, length) + length, length)));
    };
    require_law_not_negative([&level](double s) { return level(s); }, 0.0, length);
    for (int j = 1; j <= edges; ++j) {
      const auto [a, b] = spans[static_cast<std::size_t>(j - 1)];
      set_edge_radii(maker, ic, j, radius, law, a, b, true);
    }
    return;
  }
  const RadiusLaw radius(law, length);
  for (int j = 1; j <= edges; ++j) {
    const auto [a, b] = spans[static_cast<std::size_t>(j - 1)];
    set_edge_radii(maker, ic, j, radius, law, a, b, false);
  }
}

// A closed chain of several edges with a zero start radius (mitcad#3798),
// its contour stopped at its start, where the rounding vanishes (port
// patch 3798): an open spine from that vertex round to it, the law level
// at both ends through the mid radii at their fractions of its length,
// given densely.
void add_vanishing_loop(BRepFilletAPI_MakeFillet& maker, const FilletSet& set, int ic, double scale) {
  const int edges = maker.NbEdges(ic);
  const double length = maker.Length(ic);
  if (!(length > Precision::Confusion())) {
    throw std::invalid_argument("the edges' chain has no length");
  }
  const TopoDS_Vertex seam = maker.FirstVertex(ic);
  std::vector<gp_Pnt2d> law{{0.0, set.radius * scale}};
  for (const auto& [position, radius] : set.mid) {
    law.emplace_back(position * length, radius * scale);
  }
  law.emplace_back(length, set.radius2 * scale);
  const RadiusLaw level(law);
  require_law_not_negative([&level](double s) { return level(s); }, 0.0, length);
  const auto radius = [&level](double s) { return std::max(0.0, level(s)); };
  for (int j = 1; j <= edges; ++j) {
    // (The seam is both the spine's first and last vertex: the first
    // edge's span starts at 0, the last one's ends at the length.)
    const TopoDS_Edge& edge = maker.Edge(ic, j);
    std::vector<double> ends;
    for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
      if (!vertex.IsSame(seam)) {
        ends.push_back(maker.Abscissa(ic, vertex));
      }
    }
    if (j == 1) {
      ends.push_back(0.0);
    }
    if (j == edges) {
      ends.push_back(length);
    }
    if (ends.size() != 2) {
      throw std::runtime_error("a rounding stopped where it vanishes has a chain of unexpected edges");
    }
    set_edge_radii(maker, ic, j, radius, law, std::min(ends[0], ends[1]), std::max(ends[0], ends[1]), true);
  }
}

// The end of a variable set's selected edges' chain where its radius is
// zero (mitcad#3850: Tangent Chain off, only the start or the end radius
// zero, no start vertex), the chain's two ends `ends`: the geometry
// kernel's start of that chain where the start radius is zero, else its
// end, as its contour from edge `e` runs stopped at both ends (port patch
// 3798) besides the stops `vanishing`. The contour is made for that and
// removed again (also on a null answer: where that contour does not run
// from one of the ends to the other). The maker's stops are then `both`'s.
TopoDS_Vertex zero_end_of_chain(BRepFilletAPI_MakeFillet& maker, const FilletSet& set, const TopoDS_Edge& e,
                                double r1, double r2, const std::vector<TopoDS_Vertex>& ends,
                                const NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& vanishing) {
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> both(vanishing);
  for (const TopoDS_Vertex& end : ends) {
    both.Add(end);
  }
  maker.Remove(e);
  maker.StopChainsAtVanishingEnds(both);
  maker.Add(r1, r2, e);
  const int ic = maker.Contour(e);
  TopoDS_Vertex zero;
  if (ic > 0 && !maker.FirstVertex(ic).IsSame(maker.LastVertex(ic))) {
    zero = set.radius == 0.0 ? maker.FirstVertex(ic) : maker.LastVertex(ic);
    if (std::none_of(ends.begin(), ends.end(), [&zero](const TopoDS_Vertex& end) { return end.IsSame(zero); })) {
      zero.Nullify();
    }
  }
  maker.Remove(e);
  return zero;
}

// Adds a variable radius set's contour from edge `e`: the radius from the
// start (the set's start vertex, else the spine's first vertex) to the end
// of the whole chain, through the mid radii at their fractions of its length.
//
// `vanishing`: the vertices where the maker's contours stop as the rounding
// vanishes there (StopChainsAtVanishingEnds, port patch 3798, mitcad#3798);
// a closed chain of several edges whose radius is zero at its start adds
// its start and is added again, stopped there. `unknown_start`: the two
// ends of the set's selected edges' chain where it has one zero end, no
// start vertex and no tangent chain (vanishing_ends, mitcad#3850), else
// empty: where the contour runs on past them, the end that is the
// kernel's start (a zero start radius) or end (a zero end radius) is added
// to `vanishing` and the contour added again, stopped there.
void add_variable(BRepFilletAPI_MakeFillet& maker, const Shape& body, const FilletSet& set,
                  const TopoDS_Edge& e, double scale,
                  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& vanishing,
                  const std::vector<TopoDS_Vertex>& unknown_start) {
  const double r1 = set.radius * scale;
  const double r2 = set.radius2 * scale;
  maker.Add(r1, r2, e);
  int ic = maker.Contour(e);
  if (unknown_start.size() == 2) {
    const TopoDS_Vertex first = maker.FirstVertex(ic);
    const TopoDS_Vertex last = maker.LastVertex(ic);
    const bool between = !first.IsSame(last) && ((first.IsSame(unknown_start[0]) && last.IsSame(unknown_start[1])) ||
                                                 (first.IsSame(unknown_start[1]) && last.IsSame(unknown_start[0])));
    if (!between) {
      // (The contour runs on past an end of the selected edges, where the
      // next edge continues them smoothly: which of their ends is the
      // kernel's start shows on their own contour, stopped at both ends.
      // The zero end then stops the contour as a start vertex would.)
      const TopoDS_Vertex zero = zero_end_of_chain(maker, set, e, r1, r2, unknown_start, vanishing);
      if (!zero.IsNull()) {
        vanishing.Add(zero);
      }
      maker.StopChainsAtVanishingEnds(vanishing);
      maker.Add(r1, r2, e);
      ic = maker.Contour(e);
      if (!zero.IsNull() && !(set.radius == 0.0 ? maker.FirstVertex(ic) : maker.LastVertex(ic)).IsSame(zero)) {
        throw std::invalid_argument("the variable rounding's edges run the other way once it stops where its "
                                    "radius is 0: pick a Start Vertex to say which end the Radius is at");
      }
    }
  }
  if (maker.FirstVertex(ic).IsSame(maker.LastVertex(ic)) && zero_end(set) && maker.ClosedAndTangent(ic) &&
      maker.NbEdges(ic) > 1) {
    // (The walk of a closed contour starts beside its start and cannot pass
    // the point of zero radius there to come round to it: the contour is
    // stopped there instead, an open one from it round to it.)
    if (std::abs(r1 - r2) > Precision::Confusion() * std::max(1.0, scale)) {
      throw std::invalid_argument("around a closed chain the start and end radii meet at the same point and "
                                  "must be equal");
    }
    TopoDS_Vertex seam = maker.FirstVertex(ic);
    if (!set.start_vertex.empty()) {
      const std::vector<int> found = body.find_vertices(set.start_vertex);
      if (found.size() != 1) {
        throw std::invalid_argument(placed_error("the body has no such start vertex",
                                                "the body has no vertex " + set.start_vertex));
      }
      seam = TopoDS::Vertex(body.vertex(found.front()));
      bool on_chain = false;
      for (int j = 1; j <= maker.NbEdges(ic) && !on_chain; ++j) {
        on_chain = TopExp::FirstVertex(maker.Edge(ic, j)).IsSame(seam) ||
                   TopExp::LastVertex(maker.Edge(ic, j)).IsSame(seam);
      }
      if (!on_chain) {
        throw std::invalid_argument(placed_error("the start vertex is not on the edges' chain",
                                                "vertex " + set.start_vertex + " is not on the edges' chain",
                                                {vertex_place(set.start_vertex)}));
      }
    }
    maker.Remove(e);
    vanishing.Add(seam);
    maker.StopChainsAtVanishingEnds(vanishing);
    maker.Add(r1, r2, e);
    ic = maker.Contour(e);
    if (!maker.ClosedAndTangent(ic) && maker.FirstVertex(ic).IsSame(seam) && maker.LastVertex(ic).IsSame(seam)) {
      add_vanishing_loop(maker, set, ic, scale);
      return;
    }
  }
  if (maker.FirstVertex(ic).IsSame(maker.LastVertex(ic))) {
    add_closed_variable(maker, body, set, ic, scale);
    return;
  }
  bool reversed = false;
  if (!set.start_vertex.empty()) {
    const std::vector<int> start = body.find_vertices(set.start_vertex);
    if (start.size() != 1) {
      throw std::invalid_argument(placed_error("the body has no such start vertex",
                                              "the body has no vertex " + set.start_vertex));
    }
    const TopoDS_Shape& vertex = body.vertex(start.front());
    reversed = maker.LastVertex(ic).IsSame(vertex);
    if (!reversed && !maker.FirstVertex(ic).IsSame(vertex)) {
      throw std::invalid_argument(placed_error(
          "the start vertex is not an end of the edges' chain",
          "vertex " + set.start_vertex + " is not an end of the edges' chain", {vertex_place(set.start_vertex)}));
    }
  }
  // (OCCT's own law of two radii along one edge is not straight, so the
  // natural law, straight then, goes as a law of its own below.)
  if (maker.NbEdges(ic) == 1 && set.mid.empty() && !set.natural) {
    if (reversed) {
      // The law runs from the spine's first vertex; start from the other end.
      maker.Remove(e);
      maker.Add(r2, r1, e);
    }
    return;
  }
  // The radii along the spine (abscissa from its first vertex).
  const double length = maker.Length(ic);
  std::vector<gp_Pnt2d> law{{0.0, r1}};
  for (const auto& [position, radius] : set.mid) {
    law.emplace_back(position * length, radius * scale);
  }
  law.emplace_back(length, r2);
  if (reversed) {
    for (gp_Pnt2d& point : law) {
      point.SetX(length - point.X());
    }
    std::reverse(law.begin(), law.end());
  }
  if (set.natural) {
    // The natural spline of the radii as one law of the spine's abscissa
    // (port patch 0920), as a spline radius is given (add_spline).
    const double from = maker.Abscissa(ic, maker.FirstVertex(ic));
    for (gp_Pnt2d& point : law) {
      point.SetX(from + point.X());
    }
    const occ::handle<Law_BSpline> curve = natural_radius_law(law);
    if (zero_end(set)) {
      require_law_not_negative([&curve](double s) { return curve->Value(s); }, from, from + length);
    }
    maker.SetRadius(occ::handle<Law_Function>(new Law_BSpFunc(curve, from, from + length)), ic, 1);
    return;
  }
  const RadiusLaw law_of(law);
  if (zero_end(set)) {
    require_law_not_negative([&law_of](double s) { return law_of(s); }, 0.0, length);
  }
  // (At and above zero: a zero end is exactly zero, mitcad#3798.)
  const auto radius = [&law_of](double s) { return std::max(0.0, law_of(s)); };
  // OCCT takes radii per edge of the spine, at fractions of the edge: each
  // edge gets the law at its ends and the radii that fall on it (and, with
  // a zero end, the law between them).
  for (int j = 1; j <= maker.NbEdges(ic); ++j) {
    const TopoDS_Edge& edge = maker.Edge(ic, j);
    double a = maker.Abscissa(ic, TopExp::FirstVertex(edge));
    double b = maker.Abscissa(ic, TopExp::LastVertex(edge));
    if (a > b) {
      std::swap(a, b);
    }
    set_edge_radii(maker, ic, j, radius, law, a, b, zero_end(set));
  }
}

// Adds a spline radius set's contour from edge `e` (mitcad#464): the radius
// the set's B-spline of the position along the whole chain, by arc length
// from the start (the set's start vertex, else the spine's first vertex),
// given to OCCT as a law of the spine's abscissa (port patch 0920).
void add_spline(BRepFilletAPI_MakeFillet& maker, const Shape& body, const FilletSet& set,
                const TopoDS_Edge& e, double scale) {
  maker.Add(set.radii.front() * scale, e);
  const int ic = maker.Contour(e);
  if (maker.FirstVertex(ic).IsSame(maker.LastVertex(ic))) {
    throw std::invalid_argument("unsupported: a spline radius around a closed chain");
  }
  bool reversed = false;
  if (!set.start_vertex.empty()) {
    const std::vector<int> start = body.find_vertices(set.start_vertex);
    if (start.size() != 1) {
      throw std::invalid_argument(placed_error("the body has no such start vertex",
                                              "the body has no vertex " + set.start_vertex));
    }
    const TopoDS_Shape& vertex = body.vertex(start.front());
    reversed = maker.LastVertex(ic).IsSame(vertex);
    if (!reversed && !maker.FirstVertex(ic).IsSame(vertex)) {
      throw std::invalid_argument(placed_error(
          "the start vertex is not an end of the edges' chain",
          "vertex " + set.start_vertex + " is not an end of the edges' chain", {vertex_place(set.start_vertex)}));
    }
  }
  std::vector<double> knots = set.knots;
  std::vector<double> radii = set.radii;
  if (reversed) {
    for (double& knot : knots) {
      knot = 1.0 - knot;
    }
    std::reverse(knots.begin(), knots.end());
    std::reverse(radii.begin(), radii.end());
  }
  // OCCT's knots are distinct, with multiplicities; along the spine's
  // abscissa from its first vertex.
  const double from = maker.Abscissa(ic, maker.FirstVertex(ic));
  const double length = maker.Length(ic);
  std::vector<double> distinct;
  std::vector<int> multiplicities;
  for (const double knot : knots) {
    if (!distinct.empty() && knot <= distinct.back()) {
      ++multiplicities.back();
    } else {
      distinct.push_back(knot);
      multiplicities.push_back(1);
    }
  }
  NCollection_Array1<double> poles(1, static_cast<int>(radii.size()));
  for (std::size_t i = 0; i < radii.size(); ++i) {
    poles(static_cast<int>(i) + 1) = radii[i] * scale;
  }
  NCollection_Array1<double> knot_values(1, static_cast<int>(distinct.size()));
  NCollection_Array1<int> knot_multiplicities(1, static_cast<int>(distinct.size()));
  for (std::size_t i = 0; i < distinct.size(); ++i) {
    knot_values(static_cast<int>(i) + 1) = from + distinct[i] * length;
    knot_multiplicities(static_cast<int>(i) + 1) = multiplicities[i];
  }
  const int degree = static_cast<int>(set.knots.size() - set.radii.size() - 1);
  occ::handle<Law_BSpline> curve = new Law_BSpline(poles, knot_values, knot_multiplicities, degree);
  maker.SetRadius(occ::handle<Law_Function>(new Law_BSpFunc(curve, from, from + length)), ic, 1);
}

// Setback corners of fillets stop the roundings this many times their
// largest radius from the vertex (MitCad's convention until K89): past the
// rolling ball's corner.
constexpr double kSetback = 1.5;

// Blend corners of chamfers stop the bevels twice their largest distance
// from the vertex, the patch between them meeting them at an angle: the
// corner the .f3d files store (mitcad#3693: three 2 mm bevels of a block
// corner stop 4 mm from it, a plane across them).
constexpr double kBlendSetback = 2.0;

// The largest radius a set rounds an edge of the body with.
double largest_radius(const Shape& body, const FilletSet& set, int edge) {
  switch (set.size) {
  case FilletSize::Constant:
  case FilletSize::FullRound: // (its radius worked out already)
    return set.radius;
  case FilletSize::ChordLength:
    return edge < 0 ? set.chord : chord_radius(body, edge, set.chord);
  case FilletSize::Variable: {
    if (set.natural) {
      return natural_largest_radius(set);
    }
    double largest = std::max(set.radius, set.radius2);
    for (const auto& mid : set.mid) {
      largest = std::max(largest, mid.second);
    }
    return largest;
  }
  case FilletSize::Asymmetric:
    return std::max(set.radius, set.radius2);
  case FilletSize::Spline:
    // The B-spline keeps within its control radii.
    return set.radii.empty() ? 0.0 : *std::max_element(set.radii.begin(), set.radii.end());
  }
  return set.radius;
}

// The largest distance a chamfer set bevels a face to.
double largest_distance(const ChamferSpec& spec) {
  switch (spec.type) {
  case ChamferType::EqualDistance:
    return spec.distance;
  case ChamferType::TwoDistances:
    return std::max(spec.distance, spec.distance2);
  case ChamferType::DistanceAngle:
    return spec.distance * std::max(1.0, std::tan(spec.angle));
  }
  return spec.distance;
}

// The largest size of the sets: a radius, a chord, a distance.
double largest_size(const std::vector<FilletSet>& sets) {
  double size = 0.0;
  for (const FilletSet& set : sets) {
    size = std::max({size, set.radius, set.radius2, set.chord});
    for (const auto& point : set.mid) {
      size = std::max(size, point.second);
    }
    for (const double radius : set.radii) {
      size = std::max(size, radius);
    }
  }
  return size;
}

double largest_size(const std::vector<ChamferSet>& sets) {
  double size = 0.0;
  for (const ChamferSet& set : sets) {
    size = std::max(size, largest_distance(set.spec));
  }
  return size;
}

// The largest ratio of a set's two chamfer distances (1 for equal ones).
double steepness(const std::vector<ChamferSet>& sets) {
  double ratio = 1.0;
  for (const ChamferSet& set : sets) {
    const ChamferSpec& spec = set.spec;
    double a = spec.distance;
    double b = spec.distance;
    if (spec.type == ChamferType::TwoDistances) {
      b = spec.distance2;
    } else if (spec.type == ChamferType::DistanceAngle) {
      b = spec.distance * std::tan(spec.angle);
    }
    if (a > 0.0 && b > 0.0) {
      ratio = std::max(ratio, std::max(a, b) / std::min(a, b));
    }
  }
  return ratio;
}

// The distance from a point to the curve an edge lies on: a line's or a
// circle's whole curve (a stripe's end past the edge's vertex stays within
// the contact of it), else the edge itself.
double distance_to_curve_of(const TopoDS_Edge& edge, const gp_Pnt& point) {
  const BRepAdaptor_Curve curve(edge);
  if (curve.GetType() == GeomAbs_Line) {
    return curve.Line().Distance(point);
  }
  if (curve.GetType() == GeomAbs_Circle) {
    const gp_Circ circle = curve.Circle();
    const gp_Vec from(circle.Location(), point);
    const double axial = from.Dot(gp_Vec(circle.Axis().Direction()));
    const double radial = std::sqrt(std::max(0.0, from.SquareMagnitude() - axial * axial));
    return std::hypot(axial, radial - circle.Radius());
  }
  BRepExtrema_DistShapeShape between(BRepBuilderAPI_MakeVertex(point).Vertex(), edge);
  return between.IsDone() ? between.Value() : 0.0;
}

// A face a dressup made, with its bounding box (from its geometry, so that
// it holds the whole face: the distance to it never exceeds the face's).
struct MadeFace {
  TopoDS_Face face;
  Bnd_Box box;
};

// The faces a dressup (`maker` done) made from the contours' edges, oriented
// as in its result.
std::vector<MadeFace> dressup_faces(BRepFilletAPI_LocalOperation& maker, const ShapeMap& contour_edges) {
  ShapeMap generated;
  for (int i = 1; i <= contour_edges.Extent(); ++i) {
    for (const TopoDS_Shape& image : maker.Generated(contour_edges(i))) {
      if (image.ShapeType() == TopAbs_FACE) {
        generated.Add(image);
      }
    }
  }
  std::vector<MadeFace> faces;
  if (generated.IsEmpty()) {
    return faces;
  }
  ShapeMap seen;
  for (TopExp_Explorer x(maker.Shape(), TopAbs_FACE); x.More(); x.Next()) {
    if (generated.Contains(x.Current()) && !seen.Contains(x.Current())) {
      seen.Add(x.Current());
      MadeFace made{TopoDS::Face(x.Current()), Bnd_Box()};
      BRepBndLib::Add(made.face, made.box, false);
      faces.push_back(made);
    }
  }
  return faces;
}

// Whether `points` of a face a dressup took away lie where its own new faces
// (`made`) took the material away: each point within `depth` of the nearest
// of them and on its outer side (outside the rounding's ball or the bevel),
// so that the face lay between the new faces and the edges dressed. Such a
// face was consumed under the dressup (a strip and an earlier rounding of a
// tip narrower than the ball, which rolls over both onto the face beyond,
// mitcad#4029); a face the ball or bevel passes through (a wall under a
// strip, its points inside the ball, mitcad#1953) is not. (A new face whose
// box lies farther than `depth`, or than the nearest face found so far, is
// not measured: the check runs on every result the kernel builds, among them
// the many tried on mitcad#2228's wave-shaped band.)
bool consumed_under(const std::vector<gp_Pnt>& points, const std::vector<MadeFace>& made, double depth,
                    double tolerance) {
  if (points.empty() || made.empty()) {
    return false;
  }
  for (const gp_Pnt& point : points) {
    Bnd_Box at_point;
    at_point.Add(point);
    TopoDS_Vertex vertex;
    double best = -1.0;
    bool outside = false;
    for (const MadeFace& m : made) {
      if (!m.box.IsVoid()) {
        const double lower = m.box.Distance(at_point);
        if (lower > depth + tolerance || (best >= 0.0 && lower >= best)) {
          continue;
        }
      }
      if (vertex.IsNull()) {
        vertex = BRepBuilderAPI_MakeVertex(point).Vertex();
      }
      const TopoDS_Face& face = m.face;
      BRepExtrema_DistShapeShape between(vertex, face);
      if (!between.IsDone() || between.NbSolution() < 1) {
        continue;
      }
      const double d = between.Value();
      if (best >= 0.0 && d >= best) {
        continue;
      }
      const gp_Pnt foot = between.PointOnShape2(1);
      const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
      if (surface.IsNull()) {
        continue;
      }
      GeomAPI_ProjectPointOnSurf on(foot, surface);
      if (!on.IsDone() || on.NbPoints() < 1) {
        continue;
      }
      double u = 0.0;
      double v = 0.0;
      on.LowerDistanceParameters(u, v);
      gp_Pnt at;
      gp_Vec du;
      gp_Vec dv;
      surface->D1(u, v, at, du, dv);
      gp_Vec normal = du.Crossed(dv);
      if (normal.Magnitude() <= gp::Resolution()) {
        continue;
      }
      normal.Normalize();
      if (face.Orientation() == TopAbs_REVERSED) {
        normal.Reverse();
      }
      best = d;
      outside = gp_Vec(foot, point).Dot(normal) >= -tolerance;
    }
    if (best < 0.0 || best > depth + tolerance || !outside) {
      return false;
    }
  }
  return true;
}

// A fillet or chamfer (`role`) that the geometry kernel built (`maker`
// done) but that took away whole a face beyond its reach: a face of the
// body that touches none of the contours' edges, not even at a vertex, and
// reaches farther from all of them than the dressup touches its faces
// (`contact` of a contour's edge: its size times what the angle between
// its faces makes of it). A rounding or bevel takes away only faces within
// its section, a narrow face beside its edge and what lies between it and
// the contact lines; one that takes away a face beyond rode on faces past
// the ones it was to dress, the material between gone with it (mitcad#1953:
// a strip 2 wide closed off by a face at 45 degrees, rounded along its
// outer wall with a radius between 2 and 3, came back valid with the wall
// under the strip gone and the floor's edge beyond rounded instead). The
// failure in words, the edge nearest the face and its faces as places,
// the face and the distances in the detail; else empty. Never for an edge
// whose faces fold back on each other (no finite contact), nor for a face
// consumed under the dressup's own new faces (consumed_under: its points
// beyond the reach on their outer side, within the reach of them;
// mitcad#4029).
template <class Contact>
std::string took_face_beyond_reach(BRepFilletAPI_LocalOperation& maker, const Shape& body, const char* role,
                                   Contact&& contact) {
  ShapeMap contour_edges;
  ShapeMap contour_vertices;
  double reach = 0.0;
  for (int ic = 1; ic <= maker.NbContours(); ++ic) {
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      const TopoDS_Edge& edge = maker.Edge(ic, ie);
      const double c = contact(ic, edge);
      if (!(c > 0.0) || !std::isfinite(c)) {
        return {};
      }
      reach = std::max(reach, c);
      contour_edges.Add(edge);
      TopExp::MapShapes(edge, TopAbs_VERTEX, contour_vertices);
    }
  }
  if (contour_edges.IsEmpty()) {
    return {};
  }
  const double tolerance = 1.0e-6 * std::max(1.0, reach);
  std::vector<MadeFace> made; // the dressup's own new faces, once needed
  bool made_found = false;
  for (int f = 0; f < body.face_count(); ++f) {
    const TopoDS_Face& face = body.face(f);
    if (!maker.IsDeleted(face)) {
      continue;
    }
    bool touches = false;
    for (TopExp_Explorer v(face, TopAbs_VERTEX); v.More() && !touches; v.Next()) {
      touches = contour_vertices.Contains(v.Current());
    }
    if (touches) {
      continue;
    }
    double farthest = 0.0;
    int nearest_edge = 0;
    std::vector<gp_Pnt> beyond_reach; // the face's points farther than the reach
    for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(x.Current()));
      const double t0 = curve.FirstParameter();
      const double t1 = curve.LastParameter();
      if (!std::isfinite(t0) || !std::isfinite(t1)) {
        continue;
      }
      for (const double t : {0.0, 0.25, 0.5, 0.75, 1.0}) {
        const gp_Pnt point = curve.Value(t0 + t * (t1 - t0));
        double nearest = -1.0;
        int at = 0;
        for (int i = 1; i <= contour_edges.Extent(); ++i) {
          const double d = distance_to_curve_of(TopoDS::Edge(contour_edges(i)), point);
          if (nearest < 0.0 || d < nearest) {
            nearest = d;
            at = i;
          }
        }
        if (nearest > farthest) {
          farthest = nearest;
          nearest_edge = at;
        }
        if (nearest > reach + tolerance) {
          beyond_reach.push_back(point);
        }
      }
    }
    if (!(farthest > reach + tolerance)) {
      continue;
    }
    // (A face the dressup consumed under its own new faces: mitcad#4029.)
    if (!made_found) {
      made = dressup_faces(maker, contour_edges);
      made_found = true;
    }
    if (consumed_under(beyond_reach, made, reach, tolerance)) {
      continue;
    }
    const int e = body.edge_index(TopoDS::Edge(contour_edges(nearest_edge)));
    const std::string name = e >= 0 ? body.edge_name(e) : std::string();
    std::vector<ErrorPlace> places;
    if (!name.empty()) {
      places.push_back(edge_place(name));
      for (const int g : body.edge_faces(e)) {
        if (g >= 0 && !body.face_names(g).empty()) {
          places.push_back(face_place(body.face_names(g).front()));
        }
      }
    }
    const NameList& names = body.face_names(f);
    if (!names.empty()) {
      places.push_back(face_place(names.front()));
    }
    const std::string what = std::strcmp(role, "fillet") == 0 ? "rounding" : "bevel";
    const std::string said = "the " + what + " is too large for the face beside its edge: the geometry kernel " +
                             "runs it onto faces beyond and takes away a face out of its reach";
    const auto number = [](double value) {
      char text[32];
      std::snprintf(text, sizeof text, "%.6g", value);
      return std::string(text);
    };
    const std::string face_named = names.empty() ? std::string("an unnamed face") : "face " + names.front();
    return placed_error(said,
                        said + " (" + face_named + ", reaching " + number(farthest) + " mm from " +
                            (name.empty() ? std::string("an unnamed edge") : "edge " + name) + ", while the " +
                            what + " touches its faces at most " + number(reach) + " mm from its edges)",
                        places);
  }
  return {};
}

// Why OCCT's fillet did not build the corner at its first faulty vertex
// (port patch 0330, mitcad#323): which corner (a rounding's end, two or
// more roundings meeting) and why, from the computation's exception. The
// text always names a vertex: the import then tries more edges, which can
// end a rounding at a vertex. (The chamfer's maker tells the same since
// port patch 3385; chamfer_failure says "bevel" for "rounding".)
template <class Maker>
std::string corner_failure(const Maker& maker) {
  std::string what;
  switch (maker.FailedCorner(1)) {
  case ChFi3d_Builder::Corner_End:
  case ChFi3d_Builder::Corner_EndMitred:
    what = "cannot end the rounding at a vertex";
    break;
  case ChFi3d_Builder::Corner_EndMoreSurfdata:
    what = "cannot end the rounding at a vertex where its last pieces lie on different faces";
    break;
  case ChFi3d_Builder::Corner_EndAtIntersection:
    what = "cannot end the rounding at a vertex where more than three sharp edges meet";
    break;
  case ChFi3d_Builder::Corner_Two:
    what = "cannot join the roundings of two edges at a vertex";
    break;
  case ChFi3d_Builder::Corner_Three:
    what = "cannot join the roundings of three edges at a vertex";
    break;
  case ChFi3d_Builder::Corner_More:
    what = "cannot join the roundings at a vertex where " + std::to_string(maker.FailedCornerBlends(1)) +
           " roundings and " + std::to_string(maker.FailedCornerEdges(1)) + " sharp edges meet";
    break;
  case ChFi3d_Builder::Corner_Singular:
    what = "cannot join the roundings that end in points at a vertex";
    break;
  case ChFi3d_Builder::Corner_None:
    what = "cannot end or join the rounding at a vertex";
    break;
  }
  // The corner computation's exceptions, by their messages (OCCT's own
  // and the port's), as causes.
  static const std::pair<const char*, const char*> causes[] = {
      {"bouchon non ecrit", "the rounding's end does not meet the face at the end"},
      {"cap not written", "the rounding's end does not meet the face at the end"},
      {"fillets have too big radiuses",
       "where the rounding cuts the face at the end, it crosses another rounding's contact on that face"},
      {"echec calcul intersection", "the rounding's surface and the face at the end do not intersect"},
      {"does not cross the face at the end", "the edge beside the end does not cross the face at the end"},
      {"the max number of faces reached",
       "the walk round the vertex along the faces at the end does not come back to the rounding"},
      {"pb intersection Face", "the rounding does not intersect a face at the end"},
      {"Failed to find edge", "two faces met round the vertex share no edge"},
      {"Failed to find element", "a face round the vertex has no other edge at it"},
      {"Failed to get p-curve", "an edge at the vertex has no curve on a face the corner takes it on"},
      {"no parameters on surface", "an edge at the vertex has no curve on a face the corner takes it on"},
      {"NULL face", "the two roundings end on no common face"},
      {"corner not computed", "the pieces of the rounding at its end are not as the corner needs"},
      {"U1 == U2", "a curve of the corner has no length"},
      {"no point on arc", "the rounding's contact does not reach the edge at the vertex"},
      {"ProjLib", "a curve of the corner does not project onto a face"},
      {"SIGSEGV", "the corner's computation crashed (caught)"},
      {"ACCESS_VIOLATION", "the corner's computation crashed (caught)"},
      {"a knife edge running on along its line",
       "an edge where two faces meet tangentially (a knife edge) runs on along its line into an edge whose "
       "faces meet at an angle, and the rounding's ball jumps there from two radii into the wedge to the "
       "corner, which the geometry kernel cannot round across"},
      // (A chamfer's free end at a cut that breaks its edge's loop, port
      // patch 3972, mitcad#3972.)
      {"runs on past the wall of the cut it ends at",
       "the bevel is wider than the cut it ends at reaches into the face beside it, so the cut's wall cannot "
       "end it; chamfer the edges past the cut as well, or make the bevel narrower"},
  };
  const std::string message = maker.FailedCornerMessage(1).ToCString();
  std::string cause = message.empty() ? "the corner's computation gives no result"
                                      : "the corner's computation fails (" + message + ")";
  for (const auto& [key, text] : causes) {
    if (message.find(key) != std::string::npos) {
      cause = text;
      break;
    }
  }
  std::string more;
  if (maker.NbFaultyVertices() > 1) {
    more = " (and at " + std::to_string(maker.NbFaultyVertices() - 1) + " more vertices)";
  }
  return "the geometry kernel " + what + more + ": " + cause;
}

// Whether a corner of the fillet failed for want of an edge's curve on a
// face round its vertex (OCCT's "Failed to get p-curve" or "no parameters
// on surface", which corner_failure names so): at the default tolerances
// the corner's computation can miss a curve that it finds at kTight
// (round_edges, mitcad#4481).
bool missing_corner_curve(const BRepFilletAPI_MakeFillet& maker) {
  for (int k = 1; k <= maker.NbFaultyVertices(); ++k) {
    const std::string message = maker.FailedCornerMessage(k).ToCString();
    if (message.find("Failed to get p-curve") != std::string::npos ||
        message.find("no parameters on surface") != std::string::npos) {
      return true;
    }
  }
  return false;
}

// Why OCCT's fillet did not build, from where it stopped (port patch 0320,
// mitcad#322): a contour's rounding (no start, its walk, a twisted surface,
// another failure), roundings of contours that overlap, cross or intersect
// each other, or a corner. The import's report names it; a text that names
// no vertex marks a failure along the edges (the import's retries rely on
// that). The person reads "along an edge", the contour's edges painted;
// agents read the edge's name (mitcad#1612).
std::string fillet_failure_along(const BRepFilletAPI_MakeFillet& maker, const std::string& along);

// (mitcad#5884) With MITCAD_DRESSUP_TRACE: what lies round a vertex where
// the geometry kernel's corner failed, as "corner at <vertex>:" lines: the
// kernel's own message, each edge at the vertex (its length, tolerance,
// the faces it bounds and their continuity across it) and each face there
// (its surface, how many of its edges meet the vertex, the vertex's
// parameters on it, and on a B-spline surface its degrees, poles, range
// and the knots inside it where the surface is only continuous, not
// smooth). The corner counts the edges at its vertex to choose how it ends
// a rounding there; a face made of pieces joined on one surface keeps a
// knot where they met. Each vertex and message once a process, at most 40.
void trace_failed_corner(const Shape& body, const TopoDS_Vertex& vertex, const std::string& message) {
  if (!detail::chamfer_trace_on() || vertex.IsNull()) {
    return;
  }
  const int v = body.vertex_index(vertex);
  const std::string name =
      v >= 0 && !body.vertex_name(v).empty() ? body.vertex_name(v) : std::string("an unnamed vertex");
  {
    static std::mutex mutex;
    static std::set<std::string> seen;
    const std::lock_guard<std::mutex> lock(mutex);
    if (seen.size() >= 40 || !seen.insert(name + "\n" + message).second) {
      return;
    }
  }
  const auto number = [](double value) {
    char text[32];
    std::snprintf(text, sizeof text, "%.6g", value);
    return std::string(text);
  };
  const auto face_name = [&body](int f) {
    return f >= 0 && !body.face_names(f).empty() ? body.face_names(f).front() : std::string("an unnamed face");
  };
  const std::string head = "corner at " + name + ": ";
  detail::trace_line(head + "the kernel's message: " + (message.empty() ? std::string("none") : message));
  std::set<int> faces_at;
  int count = 0;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = body.edge(e);
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    if (!first.IsSame(vertex) && !last.IsSame(vertex)) {
      continue;
    }
    ++count;
    std::string line =
        head + "an edge at it: " + (body.edge_name(e).empty() ? "#" + std::to_string(e) : body.edge_name(e));
    if (BRep_Tool::Degenerated(edge)) {
      line += ": degenerated";
    } else {
      GProp_GProps props;
      BRepGProp::LinearProperties(edge, props);
      line += ": length " + number(props.Mass());
    }
    line += ", tolerance " + number(BRep_Tool::Tolerance(edge));
    if (first.IsSame(last)) {
      line += ", closed";
    }
    const std::array<int, 2> faces = body.edge_faces(e);
    line += ", between " + face_name(faces[0]) + " and " + face_name(faces[1]);
    if (faces[0] >= 0 && faces[1] >= 0) {
      faces_at.insert(faces[0]);
      faces_at.insert(faces[1]);
      if (faces[0] == faces[1]) {
        line += ", a seam";
      } else {
        static const char* const continuity[] = {"C0", "G1", "C1", "G2", "C2", "C3", "CN"};
        const int c = static_cast<int>(BRep_Tool::Continuity(edge, body.face(faces[0]), body.face(faces[1])));
        line += std::string(", continuity ") + (c >= 0 && c <= 6 ? continuity[c] : "unknown");
      }
    }
    detail::trace_line(line);
  }
  detail::trace_line(head + std::to_string(count) + " edges, " + std::to_string(faces_at.size()) +
                     " faces, the vertex's tolerance " + number(BRep_Tool::Tolerance(vertex)));
  static const char* const kinds[] = {"plane", "cylinder",   "cone",      "sphere", "torus", "Bezier surface",
                                      "B-spline surface", "revolution", "extrusion", "offset", "other surface"};
  for (const int f : faces_at) {
    const TopoDS_Face& face = body.face(f);
    std::string line = head + "a face at it: " + face_name(f) + ": ";
    const int type = static_cast<int>(BRepAdaptor_Surface(face, false).GetType());
    line += type >= 0 && type <= 10 ? kinds[type] : "other surface";
    int at = 0;
    for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
      TopoDS_Vertex a;
      TopoDS_Vertex b;
      TopExp::Vertices(TopoDS::Edge(x.Current()), a, b);
      if (a.IsSame(vertex) || b.IsSame(vertex)) {
        ++at;
      }
    }
    line += ", " + std::to_string(at) + " of its edges at the vertex, tolerance " + number(BRep_Tool::Tolerance(face));
    try {
      OCC_CATCH_SIGNALS
      const gp_Pnt2d uv = BRep_Tool::Parameters(vertex, face);
      line += ", the vertex at u " + number(uv.X()) + " v " + number(uv.Y());
    } catch (const Standard_Failure&) {
      line += ", the vertex has no parameters on it";
    }
    const occ::handle<Geom_BSplineSurface> spline = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(face));
    if (!spline.IsNull()) {
      double u0 = 0.0;
      double u1 = 0.0;
      double v0 = 0.0;
      double v1 = 0.0;
      spline->Bounds(u0, u1, v0, v1);
      line += ", degrees " + std::to_string(spline->UDegree()) + "/" + std::to_string(spline->VDegree()) +
              ", poles " + std::to_string(spline->NbUPoles()) + "x" + std::to_string(spline->NbVPoles()) +
              (spline->IsURational() || spline->IsVRational() ? ", rational" : "") + ", u " + number(u0) + ".." +
              number(u1) + ", v " + number(v0) + ".." + number(v1);
      std::string joints;
      for (int i = 2; i < spline->NbUKnots(); ++i) {
        if (spline->UMultiplicity(i) >= spline->UDegree()) {
          joints += " u " + number(spline->UKnot(i)) + " (" + std::to_string(spline->UMultiplicity(i)) + " times)";
        }
      }
      for (int i = 2; i < spline->NbVKnots(); ++i) {
        if (spline->VMultiplicity(i) >= spline->VDegree()) {
          joints += " v " + number(spline->VKnot(i)) + " (" + std::to_string(spline->VMultiplicity(i)) + " times)";
        }
      }
      line += joints.empty() ? std::string(", smooth inside its range") : ", only continuous at" + joints;
    }
    detail::trace_line(line);
  }
}

// The text `along(where)` gives (where: " along an edge" or the edge's
// name), with the failed contour's edges and the faulty corners' vertices
// as its places: fillet_failure's and chamfer_failure's.
template <class Maker, class Along>
std::string placed_failure(const Maker& maker, const Shape& body, Along&& along) {
  const int ic = maker.FailedContour();
  std::string said;
  std::string named;
  std::vector<ErrorPlace> places;
  if (ic > 0 && maker.NbEdges(ic) > 0) {
    const int edge = body.edge_index(maker.Edge(ic, 1));
    said = " along an edge";
    named = " along " + (edge >= 0 ? describe_edge(body, edge) : std::string("an edge"));
    for (int k = 1; k <= maker.NbEdges(ic); ++k) {
      const int on = body.edge_index(maker.Edge(ic, k));
      if (on >= 0) {
        places.push_back(edge_place(body.edge_name(on)));
      }
    }
    if (maker.NbEdges(ic) > 1) {
      const std::string more = " (and " + std::to_string(maker.NbEdges(ic) - 1) + " more edges of its chain)";
      said += more;
      named += more;
    }
  }
  // A corner's failure at its vertices (mitcad#1988).
  if (maker.Failure() == ChFi3d_Builder::Failure_Corner) {
    for (int k = 1; k <= maker.NbFaultyVertices(); ++k) {
      const int v = body.vertex_index(maker.FaultyVertex(k));
      if (v >= 0 && !body.vertex_name(v).empty()) {
        places.push_back(vertex_place(body.vertex_name(v)));
      }
      // (What lies round it, for the trace: mitcad#5884.)
      trace_failed_corner(body, maker.FaultyVertex(k), maker.FailedCornerMessage(k).ToCString());
    }
  }
  if (places.empty()) {
    return along(said);
  }
  return placed_error(along(said), along(named), places);
}

// (mitcad#5890) A walk between two faces that stopped part of the way
// (Failure_Walk), said so that the person reads which faces are meant and
// where: the edge of the failed contour where the walk stopped (the one
// nearest the point the geometry kernel says the walk got to, WalkStop of
// port patch 5890; the contour's first edge where it says none) painted
// first, then the contour's other edges, the two faces meeting at that edge
// and the point. The person reads "the two faces that meet at the edge
// there" and sees them painted, agents read the edges' and faces' names
// and the point. Names no vertex, as placed_failure's text: a failure
// along the edges (the import's retries rely on that). `blend`: "rounding"
// or "bevel". None for other failures and where no contour failed.
template <class Maker>
std::optional<std::string> walk_failure(const Maker& maker, const Shape& body, const std::string& blend) {
  const int ic = maker.FailedContour();
  if (maker.Failure() != ChFi3d_Builder::Failure_Walk || ic <= 0 || maker.NbEdges(ic) <= 0) {
    return std::nullopt;
  }
  gp_Pnt stop;
  bool stopped = false;
  int at = -1;
  try {
    OCC_CATCH_SIGNALS
    stopped = maker.WalkStop(stop);
    double nearest = std::numeric_limits<double>::infinity();
    for (int k = 1; stopped && k <= maker.NbEdges(ic); ++k) {
      const int on = body.edge_index(maker.Edge(ic, k));
      if (on < 0) {
        continue;
      }
      BRepExtrema_DistShapeShape between(BRepBuilderAPI_MakeVertex(stop).Vertex(), body.edge(on));
      if (between.IsDone() && between.NbSolution() > 0 && between.Value() < nearest) {
        nearest = between.Value();
        at = on;
      }
    }
  } catch (const Standard_Failure&) {
    stopped = false;
    at = -1;
  }
  const int head = body.edge_index(maker.Edge(ic, 1));
  if (at < 0) {
    at = head;
  }
  std::vector<ErrorPlace> places;
  if (at >= 0) {
    places.push_back(edge_place(body.edge_name(at)));
  }
  for (int k = 1; k <= maker.NbEdges(ic); ++k) {
    const int on = body.edge_index(maker.Edge(ic, k));
    if (on >= 0 && on != at) {
      places.push_back(edge_place(body.edge_name(on)));
    }
  }
  const auto face_word = [](const NameList& names) {
    return names.empty() ? std::string("an unnamed face") : "face " + names.front();
  };
  std::vector<std::string> faces;
  std::vector<std::string> face_words;
  if (at >= 0) {
    for (const int f : detail::faces_at_edge(body, at)) {
      const NameList& names = body.face_names(f);
      const std::string face = names.empty() ? std::string() : names.front();
      if (!face.empty() && std::find(faces.begin(), faces.end(), face) == faces.end()) {
        faces.push_back(face);
        face_words.push_back(face_word(names));
        places.push_back(face_place(face));
      }
    }
  }
  const auto number = [](double value) {
    char text[32];
    std::snprintf(text, sizeof text, "%g", value);
    return std::string(text);
  };
  if (stopped) {
    places.push_back(point_place(stop));
  }
  std::string more;
  if (maker.NbEdges(ic) > 1) {
    more = " (and " + std::to_string(maker.NbEdges(ic) - 1) + " more edges of its chain)";
  }
  std::string said = "the " + blend + " along the painted edge" + more + " stops part of the way";
  std::string named = "the " + blend + " along " + (head >= 0 ? describe_edge(body, head) : std::string("an edge")) +
                      more + " stops part of the way";
  if (stopped) {
    said += " at the marked point: the geometry kernel could not keep the " + blend +
            " between the two faces that meet at the edge there";
    named += " on " + (at >= 0 ? describe_edge(body, at) : std::string("an edge")) + " at (" + number(stop.X()) +
             ", " + number(stop.Y()) + ", " + number(stop.Z()) + "): the geometry kernel could not keep the " + blend +
             " between ";
  } else {
    said += ": the geometry kernel could not keep the " + blend + " between the two faces that meet at that edge";
    named += ": the geometry kernel could not keep the " + blend + " between ";
  }
  if (face_words.size() == 2) {
    named += face_words[0] + " and " + face_words[1] + ", which meet ";
  } else {
    named += "the two faces that meet ";
  }
  named += stopped ? std::string("there") : "at " + (at >= 0 ? describe_edge(body, at) : std::string("that edge"));
  return placed_error(said, named, places);
}

// The angle (radians) at which selected edges `convex` and `concave` of
// the body meet at `vertex` on the face between them (`face`), where that
// face comes to a corner of under 90 degrees there: their directions away
// from the vertex less than 90 degrees apart, and a point between them a
// little way in lying on the face (not a face wrapping round the other
// way). None elsewhere, for an edge closed on the vertex, and where the
// geometry kernel cannot tell.
std::optional<double> sharp_corner_between(const Shape& body, int convex, int concave, int face,
                                           const TopoDS_Vertex& vertex) {
  const gp_Pnt at = BRep_Tool::Pnt(vertex);
  // Each edge's direction away from the vertex, and how far its middle
  // lies from it (the step in is a part of the nearer one).
  gp_Vec away[2];
  double reach = 0.0;
  const int edges[2] = {convex, concave};
  for (int i = 0; i < 2; ++i) {
    const TopoDS_Edge& edge = body.edge(edges[i]);
    const TopoDS_Vertex first = TopExp::FirstVertex(edge);
    const TopoDS_Vertex last = TopExp::LastVertex(edge);
    if (first.IsNull() || last.IsNull() || first.IsSame(last)) {
      return std::nullopt;
    }
    const BRepAdaptor_Curve curve(edge);
    const bool starts = first.IsSame(vertex);
    gp_Pnt on;
    gp_Vec d1;
    curve.D1(starts ? curve.FirstParameter() : curve.LastParameter(), on, d1);
    if (d1.Magnitude() <= gp::Resolution()) {
      return std::nullopt;
    }
    away[i] = starts ? d1.Normalized() : d1.Reversed().Normalized();
    const double middle = at.Distance(curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())));
    reach = i == 0 ? middle : std::min(reach, middle);
  }
  const double angle = away[0].Angle(away[1]);
  // (A right angle, in radians.)
  constexpr double kRightAngle = 1.57079632679489661923;
  if (!(angle < kRightAngle) || !(reach > Precision::Confusion())) {
    return std::nullopt;
  }
  const gp_Vec between = away[0] + away[1];
  if (between.Magnitude() <= gp::Resolution()) {
    return std::nullopt;
  }
  const gp_Pnt in = at.Translated(between.Normalized() * (0.05 * reach));
  const BRepClass_FaceClassifier classifier(body.face(face), in, Precision::Confusion());
  if (classifier.State() != TopAbs_IN) {
    return std::nullopt;
  }
  return angle;
}

// A corner the geometry kernel failed at (Failure_Corner) where the
// dressups (`what`: "rounding" or "bevel") of a convex selected edge and of
// a concave one meet at a vertex on the face between them, which comes to
// a sharp corner there (under 90 degrees): the foot of material standing
// on the face (the concave edge) reaches the face's edge (the convex one)
// at a small angle, as where a boss stands at a plate's rim, overhanging it
// by a hair (the stress corpus's plate with a boss at its outline's closing
// point, its rim and the boss's foot chamfered or rounded, mitcad#3385:
// 11 degrees at one end of the rim, the boss's foot tangent to it at the
// other). Within that corner the face is narrower than the dressups reach
// along it, and the convex edge's dressup takes away the material the
// concave edge's adds: no dressups of these sizes join there (each of them
// alone can build: the MCP's one-at-a-time trial found both of the stress
// item's roundings building alone). This is a correct refusal, not a
// corner the kernel should learn: neither order of the two (the material
// added, then cut by the convex dressup; or cut, then filled) is the
// dressups asked for. The refusal says so in words, the edges, the face
// and the vertex its places, the kernel's own words in the detail; none
// elsewhere (the corner's words of corner_failure), and where the geometry
// kernel cannot tell. Of several such vertices, the one of the widest
// corner.
std::string as_bevel(std::string text);

// The words of opposed_sharp_corner's refusal that worded_failure keeps
// before a narrow face's words (mitcad#3776).
constexpr const char* kOpposedCorner = " at a vertex where a convex edge and a concave edge meet ";

template <class Maker>
std::optional<std::string> opposed_sharp_corner(const Maker& maker, const Shape& body, const std::string& what) {
  if (maker.Failure() != ChFi3d_Builder::Failure_Corner) {
    return std::nullopt;
  }
  try {
    OCC_CATCH_SIGNALS
    struct Found {
      int convex = -1;
      int concave = -1;
      int face = -1;
      double angle = -1.0;
      TopoDS_Vertex vertex;
    };
    std::optional<Found> found;
    for (int k = 1; k <= maker.NbFaultyVertices(); ++k) {
      const TopoDS_Vertex vertex = maker.FaultyVertex(k);
      if (vertex.IsNull()) {
        continue;
      }
      // The selected edges at the vertex, convex and concave, with their
      // faces.
      std::vector<std::pair<int, std::vector<int>>> convex;
      std::vector<std::pair<int, std::vector<int>>> concave;
      for (int ic = 1; ic <= maker.NbContours(); ++ic) {
        for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
          const TopoDS_Edge& e = maker.Edge(ic, ie);
          if (!TopExp::FirstVertex(e).IsSame(vertex) && !TopExp::LastVertex(e).IsSame(vertex)) {
            continue;
          }
          const int edge = body.edge_index(e);
          if (edge < 0) {
            continue;
          }
          const std::vector<int> faces = detail::faces_at_edge(body, edge);
          if (faces.size() != 2 || faces[0] == faces[1]) {
            continue;
          }
          const ChFiDS_TypeOfConcavity type =
              ChFi3d::DefineConnectType(body.edge(edge), body.face(faces[0]), body.face(faces[1]), 1.0e-4, false);
          if (type == ChFiDS_Convex) {
            convex.emplace_back(edge, faces);
          } else if (type == ChFiDS_Concave) {
            concave.emplace_back(edge, faces);
          }
        }
      }
      for (const auto& [a, a_faces] : convex) {
        for (const auto& [c, c_faces] : concave) {
          for (const int f : a_faces) {
            if (std::find(c_faces.begin(), c_faces.end(), f) == c_faces.end()) {
              continue;
            }
            const std::optional<double> angle = sharp_corner_between(body, a, c, f, vertex);
            if (angle && (!found || *angle > found->angle)) {
              found = Found{a, c, f, *angle, vertex};
            }
          }
        }
      }
    }
    if (!found) {
      return std::nullopt;
    }
    char degrees[32];
    // (In degrees.)
    std::snprintf(degrees, sizeof degrees, "%.1f", found->angle * 57.29577951308232);
    // (Edges meeting at a tangent, the face ending in a cusp between them:
    // "tangentially", not "at 0.0 degrees", mitcad#3776: a web's outer edge
    // running tangentially into a boss standing on the web's top.)
    const bool tangent = std::string(degrees) == "0.0";
    const std::string meet = tangent ? std::string("tangentially") : "at " + std::string(degrees) + " degrees";
    const std::string plural = what + "s";
    const std::string said =
        "cannot join the " + plural + kOpposedCorner + meet +
        " on the face between them (material standing on the face reaches its edge there): within that "
        "sharp corner the face is narrower than the " +
        plural + " reach along it, and the one " + what + " would take away the material the other adds";
    const NameList& face_names = body.face_names(found->face);
    const std::string kernel = what == "bevel" ? as_bevel(corner_failure(maker)) : corner_failure(maker);
    std::vector<ErrorPlace> places{edge_place(body.edge_name(found->convex)),
                                   edge_place(body.edge_name(found->concave))};
    if (!face_names.empty()) {
      places.push_back(face_place(face_names.front()));
    }
    const int v = body.vertex_index(found->vertex);
    if (v >= 0 && !body.vertex_name(v).empty()) {
      places.push_back(vertex_place(body.vertex_name(v)));
    }
    return placed_error(said,
                        "the " + plural + " of " + describe_edge(body, found->convex) + " (convex) and " +
                            describe_edge(body, found->concave) + " (concave) cannot be joined where they meet " +
                            meet + " on " +
                            (face_names.empty() ? std::string("an unnamed face") : "face " + face_names.front()) +
                            ", narrower within that corner than they reach along it; the one " + what +
                            " would take away the material the other adds (the geometry kernel: " + kernel + ")",
                        places);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    return std::nullopt;
  } catch (const std::exception&) {
    return std::nullopt;
  }
}

// The surface of `face` (of `body`, as it lies in the solid) offset by
// `distance` towards the side its rounding's ball lies on (into the
// material where `inside`, out of it else), where that offset is a plane,
// a cylinder or a sphere whose radius is larger than `distance`; null else.
occ::handle<Geom_Surface> ball_centres_surface(const TopoDS_Face& face, double distance, bool inside) {
  // (Untrimmed: the meeting is looked for on the whole surfaces, so that a
  // meeting outside a trimmed one's bounds is not taken for none.)
  const auto untrimmed = [](occ::handle<Geom_Surface> s) {
    while (!s.IsNull() && s->IsKind(STANDARD_TYPE(Geom_RectangularTrimmedSurface))) {
      s = occ::down_cast<Geom_RectangularTrimmedSurface>(s)->BasisSurface();
    }
    return s;
  };
  const occ::handle<Geom_Surface> surface = untrimmed(BRep_Tool::Surface(face));
  if (surface.IsNull()) {
    return {};
  }
  const GeomAdaptor_Surface basis(surface);
  switch (basis.GetType()) {
  case GeomAbs_Plane:
    break;
  case GeomAbs_Cylinder:
    if (!(basis.Cylinder().Radius() > distance)) {
      return {};
    }
    break;
  case GeomAbs_Sphere:
    if (!(basis.Sphere().Radius() > distance)) {
      return {};
    }
    break;
  default:
    return {};
  }
  // (The surface's normal points out of the material on a face lying
  // forward in the solid.)
  const bool forward = face.Orientation() == TopAbs_FORWARD;
  const double offset = inside == forward ? -distance : distance;
  const occ::handle<Geom_OffsetSurface> moved = new Geom_OffsetSurface(surface, offset, true);
  const occ::handle<Geom_Surface> equivalent = untrimmed(moved->Surface());
  if (equivalent.IsNull()) {
    return {};
  }
  const GeomAbs_SurfaceType type = GeomAdaptor_Surface(equivalent).GetType();
  return type == basis.GetType() ? equivalent : occ::handle<Geom_Surface>();
}

// A rounding the geometry kernel failed along a contour (`maker`'s failed
// contour, of one radius) that has an edge of its chain where no ball of
// the radius touches both faces anywhere: the surfaces of the ball's
// centres beside the two faces (each face's surface offset by the radius
// into the material at a convex edge, out of it at a concave one) do not
// meet (mitcad#3796: a hinge barrel's end rim, rounded with 0.8, its tangent
// chain grown through a small rounding of the knuckle notch's inner corner
// onto the notch side's edge with the barrel; the notch's side 2 mm from
// the barrel's axis, the barrel's radius 3.5: a ball touching both is at
// most (3.5 - 2) / 2 = 0.75). The refusal stands; it says so in words, the
// edge first among its places, instead of the kernel's "computation fails".
// Only where both offsets are planes, cylinders or spheres, whose meeting
// the kernel computes exactly (so a meeting it does not find is none); none
// elsewhere, and where the geometry kernel cannot tell.
std::optional<std::string> no_ball_fits(const BRepFilletAPI_MakeFillet& maker, const Shape& body) {
  const int ic = maker.FailedContour();
  if (ic <= 0 || maker.NbEdges(ic) <= 0) {
    return std::nullopt;
  }
  try {
    OCC_CATCH_SIGNALS
    // (Queries; BRepFilletAPI_MakeFillet does not declare them const.)
    auto& asked = const_cast<BRepFilletAPI_MakeFillet&>(maker);
    if (!asked.IsConstant(ic)) {
      return std::nullopt;
    }
    const double radius = asked.Radius(ic);
    if (!(radius > Precision::Confusion())) {
      return std::nullopt;
    }
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      const int edge = body.edge_index(maker.Edge(ic, ie));
      if (edge < 0) {
        continue;
      }
      const std::vector<int> faces = detail::faces_at_edge(body, edge);
      if (faces.size() != 2 || faces[0] == faces[1]) {
        continue;
      }
      const ChFiDS_TypeOfConcavity type =
          ChFi3d::DefineConnectType(body.edge(edge), body.face(faces[0]), body.face(faces[1]), 1.0e-4, false);
      if (type != ChFiDS_Convex && type != ChFiDS_Concave) {
        continue;
      }
      const bool inside = type == ChFiDS_Convex;
      const occ::handle<Geom_Surface> first = ball_centres_surface(body.face(faces[0]), radius, inside);
      const occ::handle<Geom_Surface> second = ball_centres_surface(body.face(faces[1]), radius, inside);
      if (first.IsNull() || second.IsNull()) {
        continue;
      }
      const GeomAPI_IntSS meeting(first, second, Precision::Confusion());
      if (!meeting.IsDone() || meeting.NbLines() > 0) {
        continue;
      }
      const int head = body.edge_index(maker.Edge(ic, 1));
      std::string said = " along an edge";
      std::string named = " along " + (head >= 0 ? describe_edge(body, head) : std::string("an edge"));
      if (maker.NbEdges(ic) > 1) {
        const std::string more = " (and " + std::to_string(maker.NbEdges(ic) - 1) + " more edges of its chain)";
        said += more;
        named += more;
      }
      std::vector<ErrorPlace> places{edge_place(body.edge_name(edge))};
      for (int k = 1; k <= maker.NbEdges(ic); ++k) {
        const int on = body.edge_index(maker.Edge(ic, k));
        if (on >= 0 && on != edge) {
          places.push_back(edge_place(body.edge_name(on)));
        }
      }
      char size[32];
      std::snprintf(size, sizeof size, "%g", radius);
      const NameList& first_names = body.face_names(faces[0]);
      const NameList& second_names = body.face_names(faces[1]);
      const auto face_word = [](const NameList& names) {
        return names.empty() ? std::string("an unnamed face") : "face " + names.front();
      };
      return placed_error("the rounding" + said +
                              " is too large: on one of its edges no ball of the radius touches both faces, "
                              "which lie too close together there for it",
                          "the rounding" + named + " is too large: on " + describe_edge(body, edge) +
                              " no ball of radius " + size + " touches both " + face_word(first_names) + " and " +
                              face_word(second_names) + ", which lie too close together there for it",
                          places);
    }
  } catch (const Standard_Failure&) {
    return std::nullopt;
  } catch (const std::exception&) {
    return std::nullopt;
  }
  return std::nullopt;
}

std::string fillet_failure(const BRepFilletAPI_MakeFillet& maker, const Shape& body) {
  // A convex and a concave rounding meeting in a sharp corner of the face
  // between them (mitcad#3385).
  if (std::optional<std::string> opposed = opposed_sharp_corner(maker, body, "rounding")) {
    return *opposed;
  }
  // An edge of the failed chain where no ball of the radius touches both
  // faces (mitcad#3796).
  if (std::optional<std::string> no_ball = no_ball_fits(maker, body)) {
    return *no_ball;
  }
  // A walk that stopped part of the way: where, and between which faces
  // (mitcad#5890).
  if (std::optional<std::string> walk = walk_failure(maker, body, "rounding")) {
    return *walk;
  }
  return placed_failure(maker, body, [&maker](const std::string& where) { return fillet_failure_along(maker, where); });
}

// The words of a refusal that the result would be open (`kernel`, the words
// of OpenResult or require_closed, `role` "fillet" or "chamfer") where a
// convex and a concave selected edge (`owner`) meet at a vertex on the face
// between them in a sharp corner or tangentially in a cusp
// (sharp_corner_between), as opposed_sharp_corner says them where the
// geometry kernel fails at that corner: their dressups (`what`: "rounding"
// or "bevel") do not join there, the face narrower within that corner than
// they reach along it. The message keeps the refusal's start (the import
// reads it, mitcad#1336); the edges, the face and the vertex are its
// places, the kernel's words in the detail. Of several such vertices, the
// one of the widest corner. None where there is no such vertex.
std::optional<std::string> open_at_opposed_corner_words(const char* role, const std::string& what,
                                                        const Shape& body, const std::vector<int>& owner,
                                                        const std::string& kernel) {
  // The selected edges with two faces, convex or concave.
  std::map<int, std::pair<ChFiDS_TypeOfConcavity, std::vector<int>>> kinds;
  for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    if (owner[static_cast<std::size_t>(e)] < 0 || BRep_Tool::Degenerated(body.edge(e))) {
      continue;
    }
    const std::vector<int> faces = detail::faces_at_edge(body, e);
    if (faces.size() != 2 || faces[0] == faces[1]) {
      continue;
    }
    const ChFiDS_TypeOfConcavity type =
        ChFi3d::DefineConnectType(body.edge(e), body.face(faces[0]), body.face(faces[1]), 1.0e-4, false);
    if (type == ChFiDS_Convex || type == ChFiDS_Concave) {
      kinds[e] = {type, faces};
    }
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_of;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_of);
  struct Found {
    int convex = -1;
    int concave = -1;
    int face = -1;
    double angle = -1.0;
    TopoDS_Vertex vertex;
  };
  std::optional<Found> found;
  for (const auto& [a, a_kind] : kinds) {
    if (a_kind.first != ChFiDS_Convex) {
      continue;
    }
    for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(body.edge(a)), TopExp::LastVertex(body.edge(a))}) {
      const int index = vertex.IsNull() ? 0 : edges_of.FindIndex(vertex);
      if (index == 0) {
        continue;
      }
      for (const TopoDS_Shape& other : edges_of(index)) {
        const int c = body.edge_index(other);
        const auto at = kinds.find(c);
        if (c < 0 || c == a || at == kinds.end() || at->second.first != ChFiDS_Concave) {
          continue;
        }
        for (const int f : a_kind.second) {
          const std::vector<int>& c_faces = at->second.second;
          if (std::find(c_faces.begin(), c_faces.end(), f) == c_faces.end()) {
            continue;
          }
          const std::optional<double> angle = sharp_corner_between(body, a, c, f, vertex);
          if (angle && (!found || *angle > found->angle)) {
            found = Found{a, c, f, *angle, vertex};
          }
        }
      }
    }
  }
  if (!found) {
    return std::nullopt;
  }
  char degrees[32];
  // (In degrees.)
  std::snprintf(degrees, sizeof degrees, "%.1f", found->angle * 57.29577951308232);
  const bool tangent = std::string(degrees) == "0.0";
  const std::string meet = tangent ? std::string("tangentially") : "at " + std::string(degrees) + " degrees";
  const std::string plural = what + "s";
  const std::string said =
      "the " + std::string(role) + " would leave the body open: the " + plural + " do not join" + kOpposedCorner +
      meet +
      " on the face between them (material standing on the face reaches its edge there): within that sharp "
      "corner the face is narrower than the " +
      plural + " reach along it, and the one " + what + " would take away the material the other adds";
  const NameList& face_names = body.face_names(found->face);
  std::vector<ErrorPlace> places{edge_place(body.edge_name(found->convex)), edge_place(body.edge_name(found->concave))};
  if (!face_names.empty()) {
    places.push_back(face_place(face_names.front()));
  }
  const int v = body.vertex_index(found->vertex);
  if (v >= 0 && !body.vertex_name(v).empty()) {
    places.push_back(vertex_place(body.vertex_name(v)));
  }
  return placed_error(said,
                      "the " + std::string(role) + " would leave the body open: the " + plural + " of " +
                          describe_edge(body, found->convex) + " (convex) and " +
                          describe_edge(body, found->concave) + " (concave) do not join where they meet " + meet +
                          " on " +
                          (face_names.empty() ? std::string("an unnamed face") : "face " + face_names.front()) +
                          ", narrower within that corner than they reach along it; the one " + what +
                          " would take away the material the other adds (the geometry kernel: " +
                          error_message(kernel) + ")",
                      places);
}

// `run` (the outermost fillet() or chamfer()), its refusal that the result
// would be open (without places) said as the corner where a convex and a
// concave selected edge meet on the face between them, where there is one
// (open_at_opposed_corner_words, mitcad#3817: a web's top strip picked as a
// face, its outer edge running tangentially into a boss's foot, where the
// boss's seam cuts the foot in two beside the cusp: the kernel's result is
// open there, and with the seam moved away it is a face crossing itself).
// Other refusals pass as they are.
template <class Set, class Run>
ShapePtr open_at_opposed_corner(const char* role, const std::string& what, const Shape& body,
                                const std::vector<Set>& sets, Run&& run) {
  try {
    return run();
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error& error) {
    const std::string text = error.what();
    const std::string open = std::string("the ") + role + " would leave the body open";
    if (text.compare(0, open.size(), open) != 0 || text.find(kPlacedTail) != std::string::npos) {
      throw;
    }
    std::optional<std::string> said;
    try {
      OCC_CATCH_SIGNALS
      said = open_at_opposed_corner_words(role, what, body, select_edges(body, sets), text);
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
      said.reset();
    }
    if (!said) {
      throw;
    }
    throw std::runtime_error(*said);
  }
}

// The ends of the selected edges' chains of the variable sets without their
// tangent chain where the radius is zero (mitcad#3798), where the rounding
// vanishes in a point: both ends of a set whose start and end radius are
// zero; one end, the start vertex or the other end of a chain of two ends,
// where only the start or the end radius is. Without a start vertex the
// geometry kernel's start is not known before its contour is made: such a
// set's two ends go to `unknown` (by set) instead, for add_variable
// (mitcad#3850). `owner`: each edge's set (select_edges).
NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>
vanishing_ends(const Shape& body, const std::vector<FilletSet>& sets, const std::vector<int>& owner,
               std::vector<std::vector<TopoDS_Vertex>>& unknown) {
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> out;
  unknown.assign(sets.size(), std::vector<TopoDS_Vertex>());
  for (std::size_t s = 0; s < sets.size(); ++s) {
    const FilletSet& set = sets[s];
    if (set.tangent_chain || !zero_end(set)) {
      continue;
    }
    // The vertices of the set's edges, each with how many of them it ends.
    std::vector<std::pair<TopoDS_Vertex, int>> count;
    for (int edge = 0; edge < body.edge_count(); ++edge) {
      if (owner[static_cast<std::size_t>(edge)] != static_cast<int>(s)) {
        continue;
      }
      for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(body.edge(edge)), TopExp::LastVertex(body.edge(edge))}) {
        const auto found = std::find_if(count.begin(), count.end(),
                                        [&vertex](const auto& c) { return c.first.IsSame(vertex); });
        if (found == count.end()) {
          count.emplace_back(vertex, 1);
        } else {
          ++found->second;
        }
      }
    }
    std::vector<TopoDS_Vertex> ends;
    for (const auto& [vertex, n] : count) {
      if (n == 1) {
        ends.push_back(vertex);
      }
    }
    if (set.radius == 0.0 && set.radius2 == 0.0) {
      for (const TopoDS_Vertex& vertex : ends) {
        out.Add(vertex);
      }
      continue;
    }
    if (ends.size() != 2) {
      continue;
    }
    if (set.start_vertex.empty()) {
      unknown[s] = ends;
      continue;
    }
    const std::vector<int> start = body.find_vertices(set.start_vertex);
    if (start.size() != 1) {
      continue;
    }
    const TopoDS_Shape& vertex = body.vertex(start.front());
    const int at = ends[0].IsSame(vertex) ? 0 : ends[1].IsSame(vertex) ? 1 : -1;
    if (at >= 0) {
      out.Add(ends[static_cast<std::size_t>(set.radius == 0.0 ? at : 1 - at)]);
    }
  }
  return out;
}

// The failure of a contour of a variable set with a zero start or end
// radius (mitcad#3798), in words, at the contour's edges: the rounding
// narrows to a point there, which the geometry kernel could not build
// between these faces. `contour_sets`: each contour's set (check_contours).
// Empty for other failures.
std::string zero_end_failure(const BRepFilletAPI_MakeFillet& maker, const Shape& body,
                             const std::vector<FilletSet>& sets, const std::vector<int>& contour_sets) {
  const int ic = maker.FailedContour();
  const std::size_t c = static_cast<std::size_t>(ic - 1);
  if (ic < 1 || c >= contour_sets.size() || contour_sets[c] < 0 ||
      !zero_end(sets[static_cast<std::size_t>(contour_sets[c])])) {
    return std::string();
  }
  return placed_failure(maker, body, [](const std::string& where) {
    return "the variable rounding" + where +
           " could not narrow to a point where its radius is zero: give that end a radius above zero";
  });
}

// fillet_failure's text with `along` (" along an edge") where it names the
// contour.
std::string fillet_failure_along(const BRepFilletAPI_MakeFillet& maker, const std::string& along) {
  switch (maker.Failure()) {
  case ChFi3d_Builder::Failure_NoStart:
    return "the geometry kernel finds no start for the rounding" + along +
           ": no ball of the radius touches both faces there";
  case ChFi3d_Builder::Failure_Walk:
    // (Said with the stop point and the faces by walk_failure, mitcad#5890.)
    return "the rounding" + along +
           " stops part of the way: the geometry kernel could not keep the rounding between the two faces that meet " +
           (along.empty() ? "at its edges" : "at that edge");
  case ChFi3d_Builder::Failure_WalkOnEdge:
    return "the rounding" + along +
           " stops part of the way where it rolls on an edge of a neighbouring face";
  case ChFi3d_Builder::Failure_Twisted:
    return "the rounding's surface" + along + " twists: the radius is larger than a face's curvature there";
  case ChFi3d_Builder::Failure_Stripe:
    return "the geometry kernel's computation of the rounding" + along + " fails";
  case ChFi3d_Builder::Failure_Overlap:
    return "the roundings of two edges overlap on the face between them" +
           (along.empty() ? std::string() : " (one" + along + ")") +
           ", and the geometry kernel cannot run them across that face";
  case ChFi3d_Builder::Failure_Crossing:
    return "the contacts of two roundings cross on a face" +
           (along.empty() ? std::string() : " (one" + along + ")") +
           ", and the geometry kernel cannot cut them by each other";
  case ChFi3d_Builder::Failure_Intersecting:
    return "the rounding" + along + " and the rounding of another edge intersect each other";
  case ChFi3d_Builder::Failure_Corner:
    return corner_failure(maker);
  case ChFi3d_Builder::Failure_PartialCorner:
    return "the geometry kernel builds the corner at a vertex where the roundings meet only in part";
  case ChFi3d_Builder::Failure_NoResult:
    return "the geometry kernel computes the roundings but cannot rebuild the body with them";
  case ChFi3d_Builder::Failure_None:
    break;
  }
  return maker.NbFaultyVertices() > 0 ? corner_failure(maker) : "the radius may be too large for the edges";
}

// The text with each "rounding" a "bevel" (the corner's words, made for
// the fillet, for the chamfer).
std::string as_bevel(std::string text) {
  static const std::string rounding = "rounding";
  static const std::string bevel = "bevel";
  for (std::size_t at = text.find(rounding); at != std::string::npos; at = text.find(rounding, at + bevel.size())) {
    text.replace(at, rounding.size(), bevel);
  }
  return text;
}

// The chamfer's fillet_failure_along: where OCCT's chamfer stopped (port
// patch 3385 tells it, as patches 0320 and 0330 the fillet's), the bevel
// that could not be built along an edge, bevels of contours that overlap,
// cross or intersect each other, or a corner (mitcad#3385). Without a
// record, the old guess.
std::string chamfer_failure_along(const BRepFilletAPI_MakeChamfer& maker, const std::string& along) {
  switch (maker.Failure()) {
  case ChFi3d_Builder::Failure_NoStart:
    return "the geometry kernel finds no start for the bevel" + along +
           ": the bevel at its distances does not fit between the two faces there";
  case ChFi3d_Builder::Failure_Walk:
    // (Said with the stop point and the faces by walk_failure, mitcad#5890.)
    return "the bevel" + along +
           " stops part of the way: the geometry kernel could not keep the bevel between the two faces that meet " +
           (along.empty() ? "at its edges" : "at that edge");
  case ChFi3d_Builder::Failure_WalkOnEdge:
    return "the bevel" + along + " stops part of the way where it reaches an edge of a neighbouring face";
  case ChFi3d_Builder::Failure_Twisted:
    return "the bevel's surface" + along + " twists";
  case ChFi3d_Builder::Failure_Stripe:
    return "the geometry kernel's computation of the bevel" + along + " fails";
  case ChFi3d_Builder::Failure_Overlap:
    return "the bevels of two edges overlap on the face between them" +
           (along.empty() ? std::string() : " (one" + along + ")") +
           ", and the geometry kernel cannot run them across that face";
  case ChFi3d_Builder::Failure_Crossing:
    return "the contacts of two bevels cross on a face" +
           (along.empty() ? std::string() : " (one" + along + ")") +
           ", and the geometry kernel cannot cut them by each other";
  case ChFi3d_Builder::Failure_Intersecting:
    return "the bevel" + along + " and the bevel of another edge intersect each other";
  case ChFi3d_Builder::Failure_Corner:
    return as_bevel(corner_failure(maker));
  case ChFi3d_Builder::Failure_PartialCorner:
    return "the geometry kernel builds the corner at a vertex where the bevels meet only in part";
  case ChFi3d_Builder::Failure_NoResult:
    return "the geometry kernel computes the bevels but cannot rebuild the body with them";
  case ChFi3d_Builder::Failure_None:
    break;
  }
  return maker.NbFaultyVertices() > 0 ? as_bevel(corner_failure(maker)) : "the distance may be too large for the edges";
}

std::string chamfer_failure(const BRepFilletAPI_MakeChamfer& maker, const Shape& body) {
  // A convex and a concave bevel meeting in a sharp corner of the face
  // between them (mitcad#3385).
  if (std::optional<std::string> opposed = opposed_sharp_corner(maker, body, "bevel")) {
    return *opposed;
  }
  // A walk that stopped part of the way: where, and between which faces
  // (mitcad#5890).
  if (std::optional<std::string> walk = walk_failure(maker, body, "bevel")) {
    return *walk;
  }
  return placed_failure(maker, body,
                        [&maker](const std::string& where) { return chamfer_failure_along(maker, where); });
}

// Where OCCT's fillet failed because the roundings of a convex and a
// concave edge overlap on the face between them (a step narrower than the
// two roundings are wide; OCCT runs two overlapping roundings over the face
// as one only where both are convex or both concave): the selected edges of
// the concave contours of such pairs, which the convex roundings come
// before. Empty where the failure is another one.
std::vector<int> concave_after_convex(const BRepFilletAPI_MakeFillet& maker, const Shape& body,
                                      const std::vector<int>& owner) {
  std::vector<int> later;
  if (maker.Failure() != ChFi3d_Builder::Failure_Overlap) {
    return later;
  }
  // The failed contours: whether convex (1), concave (0) or neither (-1)
  // all along, and the faces of their edges.
  struct Failed {
    int contour = 0;
    int kind = -1;
    std::set<int> faces;
  };
  std::vector<Failed> failed;
  for (int i = 1; i <= maker.NbFaultyContours(); ++i) {
    Failed f;
    f.contour = maker.FaultyContour(i);
    for (int ie = 1; ie <= maker.NbEdges(f.contour); ++ie) {
      const int edge = body.edge_index(maker.Edge(f.contour, ie));
      if (edge < 0) {
        f.kind = -2;
        break;
      }
      const auto [a, b] = edge_face_pair(body, edge);
      const ChFiDS_TypeOfConcavity type =
          ChFi3d::DefineConnectType(body.edge(edge), body.face(a), body.face(b), 1.0e-4, false);
      const int kind = type == ChFiDS_Convex ? 1 : type == ChFiDS_Concave ? 0 : -2;
      f.kind = (ie == 1 || f.kind == kind) ? kind : -2;
      f.faces.insert(a);
      f.faces.insert(b);
    }
    failed.push_back(f);
  }
  std::set<int> deferred;
  for (const Failed& concave : failed) {
    if (concave.kind != 0) {
      continue;
    }
    for (const Failed& convex : failed) {
      if (convex.kind == 1 && std::any_of(concave.faces.begin(), concave.faces.end(),
                                          [&](int f) { return convex.faces.count(f) > 0; })) {
        deferred.insert(concave.contour);
        break;
      }
    }
  }
  // A concave contour that meets a deferred one at a vertex where they
  // join (a corner of the two) comes after the convex roundings too: built
  // before them, its blend's end would take a part of the deferred one's
  // edge away, and the deferred one would then end against that blend
  // (a block's foot rounded along its side and along the wall behind,
  // mitcad#1987).
  const auto contour_kind = [&](int ic) {
    int kind = -1;
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      const int edge = body.edge_index(maker.Edge(ic, ie));
      if (edge < 0) {
        return -2;
      }
      const auto [a, b] = edge_face_pair(body, edge);
      const ChFiDS_TypeOfConcavity type =
          ChFi3d::DefineConnectType(body.edge(edge), body.face(a), body.face(b), 1.0e-4, false);
      const int k = type == ChFiDS_Convex ? 1 : type == ChFiDS_Concave ? 0 : -2;
      if (ie > 1 && k != kind) {
        return -2;
      }
      kind = k;
    }
    return kind;
  };
  const auto ends_of = [&](int ic) {
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> ends;
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      ends.Add(TopExp::FirstVertex(maker.Edge(ic, ie)));
      ends.Add(TopExp::LastVertex(maker.Edge(ic, ie)));
    }
    return ends;
  };
  if (!deferred.empty()) {
    std::set<int> joined;
    for (const int ic : deferred) {
      const auto ends = ends_of(ic);
      for (int other = 1; other <= maker.NbContours(); ++other) {
        if (deferred.count(other) > 0 || contour_kind(other) != 0) {
          continue;
        }
        bool meets = false;
        for (int ie = 1; ie <= maker.NbEdges(other) && !meets; ++ie) {
          meets = ends.Contains(TopExp::FirstVertex(maker.Edge(other, ie))) ||
                  ends.Contains(TopExp::LastVertex(maker.Edge(other, ie)));
        }
        if (meets) {
          joined.insert(other);
        }
      }
    }
    deferred.insert(joined.begin(), joined.end());
  }
  for (const int ic : deferred) {
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      const int edge = body.edge_index(maker.Edge(ic, ie));
      if (edge >= 0 && owner[static_cast<std::size_t>(edge)] >= 0) {
        later.push_back(edge);
      }
    }
  }
  return later;
}

// Where OCCT's fillet failed because the roundings of two chains overlap on
// a face between them (Failure_Overlap) and concave_after_convex finds no
// convex and concave pair to part them: the selected edges of the last
// failed contour, which comes after the others, where it shares no vertex
// with any other contour (two chains apart, the overlap only where their
// roundings meet on a face: a fin's top rounded with 0.5 along its outer
// and its inner sides, its arms 2 wide running down to the plate, where
// both roundings take the arms' sides away, mitcad#1926). Empty where the
// failure is another one or the chains meet.
std::vector<int> overlap_apart(const BRepFilletAPI_MakeFillet& maker, const Shape& body,
                               const std::vector<int>& owner) {
  std::vector<int> later;
  if (maker.Failure() != ChFi3d_Builder::Failure_Overlap || maker.NbFaultyContours() < 2) {
    return later;
  }
  const int last = maker.FaultyContour(maker.NbFaultyContours());
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> ends;
  for (int ie = 1; ie <= maker.NbEdges(last); ++ie) {
    ends.Add(TopExp::FirstVertex(maker.Edge(last, ie)));
    ends.Add(TopExp::LastVertex(maker.Edge(last, ie)));
  }
  for (int ic = 1; ic <= maker.NbContours(); ++ic) {
    if (ic == last) {
      continue;
    }
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      if (ends.Contains(TopExp::FirstVertex(maker.Edge(ic, ie))) ||
          ends.Contains(TopExp::LastVertex(maker.Edge(ic, ie)))) {
        return later;
      }
    }
  }
  for (int ie = 1; ie <= maker.NbEdges(last); ++ie) {
    const int edge = body.edge_index(maker.Edge(last, ie));
    if (edge >= 0 && owner[static_cast<std::size_t>(edge)] >= 0) {
      later.push_back(edge);
    }
  }
  return later;
}

// Where OCCT's fillet refused a corner because a knife edge (its faces
// meeting tangentially with opposite normals) runs on along its line into
// an edge whose faces meet at an angle (port patch 1790): the ball jumps at
// their common vertex, from two radii into the wedge to the corner, and no
// corner of the kernel joins the two roundings. The selected edges of the
// contours at that vertex that are not knife edges, rounded after the knife
// edge: its rounding ends on the face at the end, which grows over the
// tip's section, and the other one then ends on that face as at any corner
// of three edges (a bite cut part of the way along a wall, mitcad#1988).
// Empty where the failure is another one.
std::vector<int> knife_line_apart(const BRepFilletAPI_MakeFillet& maker, const Shape& body,
                                  const std::vector<int>& owner) {
  std::vector<int> later;
  if (maker.Failure() != ChFi3d_Builder::Failure_Corner) {
    return later;
  }
  const detail::EdgeFaces edge_faces(body);
  for (int k = 1; k <= maker.NbFaultyVertices(); ++k) {
    if (std::string(maker.FailedCornerMessage(k).ToCString()).find("a knife edge running on along its line") ==
        std::string::npos) {
      continue;
    }
    const TopoDS_Vertex vertex = maker.FaultyVertex(k);
    for (int ic = 1; ic <= maker.NbContours(); ++ic) {
      bool at_vertex = false;
      bool knife = false;
      for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
        const TopoDS_Edge& e = maker.Edge(ic, ie);
        if (!TopExp::FirstVertex(e).IsSame(vertex) && !TopExp::LastVertex(e).IsSame(vertex)) {
          continue;
        }
        at_vertex = true;
        const int edge = body.edge_index(e);
        const std::vector<int> faces = edge >= 0 ? edge_faces.at(edge) : std::vector<int>();
        knife = faces.size() == 2 &&
                detail::normal_angle(body.edge(edge), body.face(faces[0]), body.face(faces[1])) > kKnife;
      }
      if (!at_vertex || knife) {
        continue;
      }
      for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
        const int edge = body.edge_index(maker.Edge(ic, ie));
        if (edge >= 0 && owner[static_cast<std::size_t>(edge)] >= 0 &&
            std::find(later.begin(), later.end(), edge) == later.end()) {
          later.push_back(edge);
        }
      }
    }
  }
  return later;
}

// The edges of `result` that are pieces of edge `edge` of `body`: on its
// curve, within its range (an earlier pass of a fillet cuts a selected edge
// in two where another rounding's blend meets it, and the piece beyond
// then lies between other faces, under another name).
std::vector<int> pieces_of(const Shape& body, int edge, const Shape& result) {
  std::vector<int> out;
  double first = 0.0, last = 0.0;
  const Handle(Geom_Curve) curve = BRep_Tool::Curve(body.edge(edge), first, last);
  if (curve.IsNull()) {
    return out;
  }
  Bnd_Box box;
  BRepBndLib::Add(body.edge(edge), box);
  box.Enlarge(1.0e-4);
  const double within = 1.0e-5;
  for (int e = 0; e < result.edge_count(); ++e) {
    const TopoDS_Edge& candidate = result.edge(e);
    if (BRep_Tool::Degenerated(candidate)) {
      continue;
    }
    const BRepAdaptor_Curve c(candidate);
    bool on = true;
    for (const double t : {0.5, 0.2, 0.8}) {
      const gp_Pnt p = c.Value(c.FirstParameter() + t * (c.LastParameter() - c.FirstParameter()));
      if (box.IsOut(p)) {
        on = false;
        break;
      }
      GeomAPI_ProjectPointOnCurve projection(p, curve, first, last);
      if (projection.NbPoints() == 0 || !(projection.LowerDistance() < within)) {
        on = false;
        break;
      }
    }
    if (on) {
      out.push_back(e);
    }
  }
  return out;
}

// Foot corners (mitcad#1987): a vertex of three edges where a selected
// concave edge (a leg's side standing on a plate: its foot) and a selected
// convex one (the side's edge with the leg's top sloping down to the plate)
// end together, the angle between them on their common face acute (less
// than kFootCornerAngle), the third edge (the top's with the plate)
// concave and not selected. The `.f3d` files' bodies there are the foot's
// rounding first, run on to the front and cut by the top, and the top's
// rounding on that result, running on over the foot's blend down to the
// plate (a corner patch of 2.3 mm² in GitHub #371's Fillet1, matched to
// 1e-3 mm²); OCCT's single build joins the two roundings where their
// contacts cross instead, 0.3 to 0.4 mm off. So the convex edges at such
// corners come after the others (FootCorners, round_edges).
constexpr double kFootCornerAngle = kHalfPi * 2.0 / 3.0;

class FootCorners {
public:
  FootCorners(const Shape& body, const std::vector<int>& owner)
      : m_body(body), m_owner(owner), m_edgeFaces(body) {
    TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, m_edgesAt);
  }

  // The later edges of each group of foot corners: a corner's convex edge
  // with every selected convex edge that meets a later one at a vertex or
  // on a face (the same roundings' other ends, whose corners then stay as
  // the single build makes them), groups that share an edge made one.
  std::vector<std::set<int>> groups() {
    std::vector<std::set<int>> out;
    for (int v = 1; v <= m_edgesAt.Extent(); ++v) {
      const std::vector<int> at = edges_of(v);
      if (at.size() != 3) {
        continue;
      }
      int convex = -1, concave = -1, other = -1;
      for (const int e : at) {
        if (!selected(e)) {
          other = other < 0 ? e : -2;
        } else if (kind_of(e) == 1) {
          convex = convex < 0 ? e : -2;
        } else if (kind_of(e) == 0) {
          concave = concave < 0 ? e : -2;
        }
      }
      if (convex < 0 || concave < 0 || other < 0 || kind_of(other) != 0) {
        continue;
      }
      const std::vector<int> cf = m_edgeFaces.at(convex), kf = m_edgeFaces.at(concave);
      if (std::none_of(cf.begin(), cf.end(), [&](int f) { return std::find(kf.begin(), kf.end(), f) != kf.end(); })) {
        continue;
      }
      const TopoDS_Vertex& vertex = TopoDS::Vertex(m_edgesAt.FindKey(v));
      const std::optional<gp_Vec> a = leaving(m_body.edge(convex), vertex), b = leaving(m_body.edge(concave), vertex);
      if (!a || !b || !(a->Angle(*b) < kFootCornerAngle)) {
        continue;
      }
      m_feet.insert(concave);
      m_seeds.insert(convex);
      if (std::any_of(out.begin(), out.end(), [&](const std::set<int>& g) { return g.count(convex) > 0; })) {
        continue;
      }
      std::set<int> group = closure({convex});
      std::vector<std::set<int>> kept;
      for (std::set<int>& g : out) {
        if (std::any_of(g.begin(), g.end(), [&](int e) { return group.count(e) > 0; })) {
          group.insert(g.begin(), g.end());
        } else {
          kept.push_back(std::move(g));
        }
      }
      kept.push_back(std::move(group));
      out = std::move(kept);
    }
    return out;
  }

  // The passes after the first for the later edges `later`, in their
  // order. A concave edge that meets a later one at a vertex where they
  // are the only selected edges (not a foot) is built with it, in a pass
  // of its own before the other later edges: built first, the later
  // rounding would run on over its blend onto the edges beyond, as one
  // tangent chain (the legs' outer tops at the tower's front face, rounded
  // with 5 at the top's foot).
  std::vector<std::vector<int>> passes(const std::set<int>& later) {
    std::set<int> together;
    for (int v = 1; v <= m_edgesAt.Extent(); ++v) {
      std::vector<int> chosen;
      for (const int e : edges_of(v)) {
        if (selected(e)) {
          chosen.push_back(e);
        }
      }
      if (chosen.size() != 2) {
        continue;
      }
      for (std::size_t k = 0; k < 2; ++k) {
        const int a = chosen[k], b = chosen[1 - k];
        if (later.count(a) > 0 && later.count(b) == 0 && m_feet.count(b) == 0 && kind_of(b) == 0) {
          together.insert(a);
          together.insert(b);
        }
      }
    }
    std::vector<std::vector<int>> out;
    if (!together.empty()) {
      out.emplace_back(together.begin(), together.end());
    }
    std::vector<int> rest;
    for (const int e : later) {
      if (together.count(e) == 0) {
        rest.push_back(e);
      }
    }
    if (!rest.empty()) {
      out.push_back(rest);
    }
    return out;
  }

  // The corners' own convex edges (after groups()): built after the
  // others of their pass, where three roundings meet at the far ends of
  // the legs' tops (OCCT's corner there found an edge twice otherwise).
  const std::set<int>& seeds() const { return m_seeds; }

private:
  bool selected(int e) const { return e >= 0 && m_owner[static_cast<std::size_t>(e)] >= 0; }

  // Convex (1), concave (0) or neither (-2), along the whole edge.
  int kind_of(int e) {
    const auto found = m_kinds.find(e);
    if (found != m_kinds.end()) {
      return found->second;
    }
    int kind = -2;
    try {
      OCC_CATCH_SIGNALS
      const std::vector<int> faces = m_edgeFaces.at(e);
      if (faces.size() == 2 && faces[0] != faces[1]) {
        const ChFiDS_TypeOfConcavity type = ChFi3d::DefineConnectType(m_body.edge(e), m_body.face(faces[0]),
                                                                      m_body.face(faces[1]), 1.0e-4, false);
        kind = type == ChFiDS_Convex ? 1 : type == ChFiDS_Concave ? 0 : -2;
      }
    } catch (const Standard_Failure&) {
    }
    m_kinds[e] = kind;
    return kind;
  }

  // The non-degenerate edges at vertex v (its index in m_edgesAt).
  std::vector<int> edges_of(int v) const {
    std::vector<int> out;
    for (const TopoDS_Shape& e : m_edgesAt(v)) {
      const int i = m_body.edge_index(e);
      if (i >= 0 && !BRep_Tool::Degenerated(TopoDS::Edge(e)) && std::find(out.begin(), out.end(), i) == out.end()) {
        out.push_back(i);
      }
    }
    return out;
  }

  // The edge's tangent leaving the vertex.
  static std::optional<gp_Vec> leaving(const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
    const BRepAdaptor_Curve curve(edge);
    const double t = BRep_Tool::Parameter(vertex, edge);
    gp_Pnt p;
    gp_Vec d;
    curve.D1(t, p, d);
    if (d.Magnitude() < 1.0e-9) {
      return std::nullopt;
    }
    const bool at_last = std::abs(t - curve.LastParameter()) < std::abs(t - curve.FirstParameter());
    return at_last ? -d : d;
  }

  // The selected convex edges meeting one of `later` at a vertex or on a
  // face, until there are no more, with `later`.
  std::set<int> closure(std::set<int> later) {
    for (bool grew = true; grew;) {
      grew = false;
      std::set<int> faces;
      NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
      for (const int e : later) {
        const std::vector<int> f = m_edgeFaces.at(e);
        faces.insert(f.begin(), f.end());
        vertices.Add(TopExp::FirstVertex(m_body.edge(e)));
        vertices.Add(TopExp::LastVertex(m_body.edge(e)));
      }
      for (int e = 0; e < m_body.edge_count(); ++e) {
        if (!selected(e) || later.count(e) > 0 || kind_of(e) != 1) {
          continue;
        }
        const std::vector<int> f = m_edgeFaces.at(e);
        if (vertices.Contains(TopExp::FirstVertex(m_body.edge(e))) ||
            vertices.Contains(TopExp::LastVertex(m_body.edge(e))) ||
            std::any_of(f.begin(), f.end(), [&](int x) { return faces.count(x) > 0; })) {
          later.insert(e);
          grew = true;
        }
      }
    }
    return later;
  }

  const Shape& m_body;
  const std::vector<int>& m_owner;
  const detail::EdgeFaces m_edgeFaces;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> m_edgesAt;
  std::map<int, int> m_kinds;
  std::set<int> m_feet;
  std::set<int> m_seeds;
};

// Where the rounded corners at both ends of a selected straight edge meet
// (or all but meet) in its middle (GitHub #353: a cube of 10 rounded by 5
// on all its edges, every face taken away, the body a ball): the edge
// between two corners where three selected edges of constant radius r meet
// square to each other, the corner's ball reaching r along each of them,
// within the gap the geometry kernel needs between them of 2r (2e-4 r: at a gap of 4e-4 mm on that cube its
// fillet ran for good, its walk projecting a curve onto a face that has
// none of it left, and a cancel does not reach it there; at 1e-3 mm it
// builds). A refusal in words, the edge as its place (`meeting`, where
// given, set to the edge); empty where there is no such edge. (Port patch
// 1701 makes the kernel return there, mitcad#1922; the refusal stays: such
// a fillet is built as its core swept by the ball, cored_dressup.hpp, or
// refused, mitcad#1954.)
std::string corners_meet(const Shape& body, const std::vector<FilletSet>& sets, const std::vector<int>& owner,
                         double scale, int* meeting = nullptr) {
  try {
    OCC_CATCH_SIGNALS
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_at;
    TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
    const auto radius_of = [&](int e) {
      const int s = e >= 0 && e < static_cast<int>(owner.size()) ? owner[static_cast<std::size_t>(e)] : -1;
      if (s < 0 || sets[static_cast<std::size_t>(s)].size != FilletSize::Constant) {
        return -1.0;
      }
      return sets[static_cast<std::size_t>(s)].radius * scale;
    };
    const auto direction = [](const TopoDS_Edge& edge) -> std::optional<gp_Dir> {
      const BRepAdaptor_Curve curve(edge);
      if (curve.GetType() != GeomAbs_Line) {
        return std::nullopt;
      }
      return curve.Line().Direction();
    };
    // A corner of three selected straight edges square to each other, all
    // of radius r.
    const auto square_corner = [&](const TopoDS_Vertex& v, double r) {
      if (!edges_at.Contains(v)) {
        return false;
      }
      std::vector<gp_Dir> directions;
      for (const TopoDS_Shape& other : edges_at.FindFromKey(v)) {
        const int i = body.edge_index(other);
        const std::optional<gp_Dir> d = direction(TopoDS::Edge(other));
        if (!d || std::abs(radius_of(i) - r) > 1.0e-9 * r) {
          return false;
        }
        directions.push_back(*d);
      }
      if (directions.size() != 3) {
        return false;
      }
      for (std::size_t a = 0; a < 3; ++a) {
        for (std::size_t b = a + 1; b < 3; ++b) {
          if (std::abs(directions[a].Dot(directions[b])) > 1.0e-9) {
            return false;
          }
        }
      }
      return true;
    };
    for (int e = 0; e < body.edge_count(); ++e) {
      const double r = radius_of(e);
      if (!(r > 0.0)) {
        continue;
      }
      const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
      if (!direction(edge)) {
        continue;
      }
      const TopoDS_Vertex first = TopExp::FirstVertex(edge);
      const TopoDS_Vertex last = TopExp::LastVertex(edge);
      if (first.IsNull() || last.IsNull() || !square_corner(first, r) || !square_corner(last, r)) {
        continue;
      }
      const double gap = BRep_Tool::Pnt(first).Distance(BRep_Tool::Pnt(last)) - 2.0 * r;
      if (std::abs(gap) > 2.0e-4 * r) {
        continue;
      }
      if (meeting) {
        *meeting = e;
      }
      return placed_error(
          "the roundings of the corners at both ends of an edge meet, leaving none of the edge to round between "
          "them, which the geometry kernel cannot build",
          "the roundings of the corners at both ends of " + describe_edge(body, e) +
              " meet, leaving " + std::to_string(std::max(0.0, gap)) + " mm of it to round between them",
          {edge_place(body.edge_name(e))});
    }
  } catch (const Standard_Failure&) {
  }
  return {};
}

// Where the rounded corners at both ends of a selected edge meet
// (corners_meet): the fillet built exactly as the body's core swept by the
// ball (cored_dressup.hpp: a prism of planar faces, every selected edge of
// one constant radius); where it cannot be built so, refused in words, with
// the radius below which some of the edge is left to round between the
// corners and no 0.1 % smaller retry (std::invalid_argument: the retry
// would leave a sliver of every face the fillet takes away). Null where
// no corners meet.
ShapePtr where_corners_meet(const std::string& feature, const Shape& body, const std::vector<FilletSet>& sets,
                            const std::vector<int>& owner, double scale) {
  int meeting = -1;
  const std::string meet = corners_meet(body, sets, owner, scale, &meeting);
  if (meet.empty()) {
    return nullptr;
  }
  std::vector<double> radius(static_cast<std::size_t>(body.edge_count()), 0.0);
  bool constant = true;
  for (int e = 0; e < body.edge_count(); ++e) {
    const int s = e < static_cast<int>(owner.size()) ? owner[static_cast<std::size_t>(e)] : -1;
    if (s < 0) {
      continue;
    }
    const FilletSet& set = sets[static_cast<std::size_t>(s)];
    constant = constant && set.size == FilletSize::Constant && !shaped(set);
    radius[static_cast<std::size_t>(e)] = set.radius * scale;
  }
  detail::CoredFillet cored;
  if (constant) {
    cored = detail::cored_fillet(feature, body, radius);
    if (cored.shape) {
      return cored.shape;
    }
  }
  // The largest radius the kernel builds there: the edge longer than 2r by
  // more than corners_meet's 2e-4 r, in thousandths of a millimetre.
  double length = 0.0;
  if (meeting >= 0) {
    TopoDS_Vertex a;
    TopoDS_Vertex b;
    TopExp::Vertices(TopoDS::Edge(body.edge(meeting)), a, b);
    if (!a.IsNull() && !b.IsNull()) {
      length = BRep_Tool::Pnt(a).Distance(BRep_Tool::Pnt(b));
    }
  }
  const double fits = std::floor(length / (2.0 + 2.0e-4) * 1000.0) / 1000.0;
  char text[32];
  std::snprintf(text, sizeof text, "%.3f", fits);
  const std::string below = std::string(": a radius of ") + text + " mm or less leaves some of the edge to round";
  std::vector<ErrorPlace> places;
  if (meeting >= 0) {
    places.push_back(edge_place(body.edge_name(meeting)));
  }
  const std::string edge = meeting >= 0 ? describe_edge(body, meeting) : std::string("an edge");
  std::string said = "the roundings of the corners at both ends of an edge meet, leaving none of the edge to round "
                     "between them";
  std::string named = "the roundings of the corners at both ends of " + edge + " meet, leaving none of it to " +
                      "round between them";
  if (!cored.inner.empty()) {
    const std::string inner = ", and an inner corner's edge is rounded with them, which cannot be built there";
    said += inner;
    named += inner + " (";
    for (std::size_t i = 0; i < cored.inner.size(); ++i) {
      named += (i == 0 ? "" : ", ") + describe_edge(body, cored.inner[i]);
      places.push_back(edge_place(body.edge_name(cored.inner[i])));
    }
    named += ")";
  } else {
    const std::string only = ", which is built exactly only on a block of flat faces whose outer edges between "
                             "the faces it rounds are all rounded by one radius";
    said += only;
    named += only;
  }
  throw std::invalid_argument("fillet failed; " + placed_error(said + below, named + below, places));
}

// The setback corners of a fillet's contours (round_edges' `maker`, its
// sets `contour_sets`): each vertex where they meet (corner_vertices) set
// back kSetback times the largest radius there, or by the setback asked
// for there (mitcad#3952). `listing` (fillet_setback_corners): the
// worked-out setbacks only, an unnamed vertex left out, not refused.
std::vector<detail::Setback> fillet_setbacks(BRepFilletAPI_MakeFillet& maker, const Shape& body,
                                             const std::vector<FilletSet>& sets,
                                             const std::vector<int>& contour_sets, double scale, bool listing) {
  std::vector<detail::Setback> setbacks;
  for (const TopoDS_Shape& vertex : corner_vertices(maker)) {
    double largest = 0.0;
    for (int ic = 1; ic <= maker.NbContours(); ++ic) {
      for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
        const TopoDS_Edge& edge = maker.Edge(ic, ie);
        if (TopExp::FirstVertex(edge).IsSame(vertex) || TopExp::LastVertex(edge).IsSame(vertex)) {
          const int s = contour_sets[static_cast<std::size_t>(ic - 1)];
          // (A contour carried across a notch: its constant radius.)
          largest = std::max(largest, s < 0 ? maker.Radius(ic)
                                            : largest_radius(body, sets[static_cast<std::size_t>(s)],
                                                             body.edge_index(edge)) *
                                                  scale);
        }
      }
    }
    const auto name = body.name_of_vertex(vertex);
    if (!name || !(largest > 0.0)) {
      if (listing) {
        continue;
      }
      throw std::invalid_argument("unsupported: a setback corner at an unnamed vertex");
    }
    const std::optional<double> asked = listing ? std::nullopt : asked_setback(*name);
    setbacks.push_back({*name, asked ? *asked : kSetback * largest, asked.has_value()});
  }
  return setbacks;
}

// The blend corners of a chamfer's contours (bevel's `maker`, its sets
// `contour_sets`) at `corners`: each set back twice the largest distance
// there (kBlendSetback), or by the setback asked for there (mitcad#3952).
// `listing` as fillet_setbacks'.
std::vector<detail::Setback> blend_setbacks(const BRepFilletAPI_MakeChamfer& maker, const Shape& body,
                                            const std::vector<ChamferSet>& sets,
                                            const std::vector<int>& contour_sets,
                                            const std::vector<TopoDS_Shape>& corners, double scale, bool listing) {
  std::vector<detail::Setback> setbacks;
  for (const TopoDS_Shape& vertex : corners) {
    double largest = 0.0;
    for (int ic = 1; ic <= maker.NbContours(); ++ic) {
      const int s = contour_sets[static_cast<std::size_t>(ic - 1)];
      for (int ie = 1; ie <= maker.NbEdges(ic) && s >= 0; ++ie) {
        const TopoDS_Edge& edge = maker.Edge(ic, ie);
        if (TopExp::FirstVertex(edge).IsSame(vertex) || TopExp::LastVertex(edge).IsSame(vertex)) {
          largest = std::max(largest, largest_distance(sets[static_cast<std::size_t>(s)].spec) * scale);
        }
      }
    }
    const auto name = body.name_of_vertex(vertex);
    if (!name || !(largest > 0.0)) {
      if (listing) {
        continue;
      }
      throw std::invalid_argument("unsupported: a blend corner at an unnamed vertex");
    }
    const std::optional<double> asked = listing ? std::nullopt : asked_setback(*name);
    setbacks.push_back({*name, asked ? *asked : kBlendSetback * largest, asked.has_value()});
  }
  return setbacks;
}

// How close a rounding's contact must come to the width of the face it
// takes away for that face to count as consumed whole: the import's
// geometric tolerance (mitcad#224; as kStripWidth below).
constexpr double kConsumedWithin = 0.01;

// Where the geometry kernel's single build fails on a planar face between a
// selected concave straight edge and a selected convex one parallel to it,
// and the concave edge's rounding alone reaches across the face (its contact
// within kConsumedWithin of the face's width, so the face is gone under it)
// and so does the convex one (mitcad#4082: a boss 3 high on a plate, its
// foot and its top edge both rounded with 3): the convex edges of such
// pairs, which come after the others. The `.f3d` files' bodies there are
// the concave rounding whole, the face gone under it, and the convex
// rounding built on that result, its ball rolling on the top face and on
// the concave rounding (an S-shaped section whose convex arc is the one
// cut short), as at foot corners (FootCorners). With the convex rounding
// first (concave_after_convex's order, for a step narrower than the two
// roundings together but wider than each) the S would lie on the other
// side of the face's place. Constant and chord length sets only; empty
// where there is no such face. The kernel's names carry the consumed face
// onto the concave rounding (name_consumed_faces), so the convex edges are
// found again by their names.
std::vector<int> convex_over_consumed_face(const Shape& body, const std::vector<FilletSet>& sets,
                                           const std::vector<int>& owner, double scale) {
  std::vector<int> later;
  try {
    OCC_CATCH_SIGNALS
    const detail::EdgeFaces edge_faces(body);
    // The selected straight edges between two faces: their kind (convex 1,
    // concave 0), the faces, the line and how far the rounding touches.
    struct Straight {
      int edge = -1;
      int kind = -1;
      std::vector<int> faces;
      gp_Pnt start;
      gp_Pnt end;
      double contact = 0.0;
    };
    std::vector<Straight> straight;
    const int edges = std::min(body.edge_count(), static_cast<int>(owner.size()));
    for (int e = 0; e < edges; ++e) {
      const int s = owner[static_cast<std::size_t>(e)];
      if (s < 0 || s >= static_cast<int>(sets.size())) {
        continue;
      }
      const FilletSet& set = sets[static_cast<std::size_t>(s)];
      if (set.size != FilletSize::Constant && set.size != FilletSize::ChordLength) {
        continue;
      }
      const std::vector<int> faces = edge_faces.at(e);
      if (faces.size() != 2 || faces[0] == faces[1]) {
        continue;
      }
      const BRepAdaptor_Curve curve(body.edge(e));
      if (curve.GetType() != GeomAbs_Line) {
        continue;
      }
      const ChFiDS_TypeOfConcavity type =
          ChFi3d::DefineConnectType(body.edge(e), body.face(faces[0]), body.face(faces[1]), 1.0e-4, false);
      const int kind = type == ChFiDS_Convex ? 1 : type == ChFiDS_Concave ? 0 : -1;
      if (kind < 0) {
        continue;
      }
      const double angle = detail::normal_angle(body.edge(e), body.face(faces[0]), body.face(faces[1]));
      if (!(angle > 1.0e-3 && angle < 2.0 * kHalfPi - 1.0e-3)) {
        continue;
      }
      Straight line;
      line.edge = e;
      line.kind = kind;
      line.faces = faces;
      line.start = curve.Value(curve.FirstParameter());
      line.end = curve.Value(curve.LastParameter());
      line.contact = largest_radius(body, set, e) * scale * std::tan(angle / 2.0);
      if (line.start.Distance(line.end) > Precision::Confusion()) {
        straight.push_back(line);
      }
    }
    std::set<int> found;
    for (const Straight& concave : straight) {
      if (concave.kind != 0) {
        continue;
      }
      for (const Straight& convex : straight) {
        if (convex.kind != 1 || found.count(convex.edge) > 0) {
          continue;
        }
        int common = -1;
        for (const int f : concave.faces) {
          if (std::find(convex.faces.begin(), convex.faces.end(), f) != convex.faces.end()) {
            common = f;
          }
        }
        if (common < 0 || BRepAdaptor_Surface(body.face(common), false).GetType() != GeomAbs_Plane) {
          continue;
        }
        const gp_Vec along(concave.start, concave.end);
        const gp_Vec other(convex.start, convex.end);
        if (!along.IsParallel(other, 1.0e-6)) {
          continue;
        }
        // The width across the face at the convex edge's middle, the face
        // lying between the two edges there.
        const gp_Pnt middle((convex.start.XYZ() + convex.end.XYZ()) * 0.5);
        const gp_Dir direction(along);
        const gp_Vec from_start(concave.start, middle);
        const double t = from_start.Dot(gp_Vec(direction));
        if (t < 0.0 || t > along.Magnitude()) {
          continue;
        }
        const gp_Pnt foot = concave.start.Translated(gp_Vec(direction) * t);
        const double width = foot.Distance(middle);
        if (!(width > kConsumedWithin)) {
          continue;
        }
        const gp_Pnt between((foot.XYZ() + middle.XYZ()) * 0.5);
        if (BRepClass_FaceClassifier(body.face(common), between, Precision::Confusion()).State() != TopAbs_IN) {
          continue;
        }
        if (std::abs(concave.contact - width) <= kConsumedWithin && convex.contact >= width - kConsumedWithin) {
          found.insert(convex.edge);
        }
      }
    }
    later.assign(found.begin(), found.end());
  } catch (const Standard_Failure&) {
    later.clear();
  } catch (const std::runtime_error&) {
    // (A normal undefined at an end of an edge.)
    later.clear();
  }
  return later;
}

// The groups of a fillet's edges that the geometry kernel rounds apart
// (independent_edge_groups, owner lists of the edges of `t_apart_input`,
// the body the fillet was given), set while fillet() builds them
// (ApartGroupsScope), for the foot corners' passes of round_edges
// (mitcad#5289).
thread_local const Shape* t_apart_input = nullptr;
thread_local const std::vector<std::vector<int>>* t_apart_groups = nullptr;

class ApartGroupsScope {
public:
  ApartGroupsScope(const Shape& input, const std::vector<std::vector<int>>& groups)
      : m_input(t_apart_input), m_groups(t_apart_groups) {
    t_apart_input = &input;
    t_apart_groups = &groups;
  }
  ~ApartGroupsScope() {
    t_apart_input = m_input;
    t_apart_groups = m_groups;
  }
  ApartGroupsScope(const ApartGroupsScope&) = delete;
  ApartGroupsScope& operator=(const ApartGroupsScope&) = delete;

private:
  const Shape* m_input;
  const std::vector<std::vector<int>>* m_groups;
};

// The body a try of dress() works on (`t_try_copy`, a working copy) and the
// one it is a copy of, while the try runs (TryCopyScope): two copies of one
// body are the same input to the geometry kernel (FailedBuild).
thread_local const Shape* t_try_copy = nullptr;
thread_local const Shape* t_try_copied = nullptr;

class TryCopyScope {
public:
  TryCopyScope(const Shape& copy, const Shape& copied) : m_copy(t_try_copy), m_copied(t_try_copied) {
    t_try_copy = &copy;
    t_try_copied = &copied;
  }
  ~TryCopyScope() {
    t_try_copy = m_copy;
    t_try_copied = m_copied;
  }
  TryCopyScope(const TryCopyScope&) = delete;
  TryCopyScope& operator=(const TryCopyScope&) = delete;

private:
  const Shape* m_copy;
  const Shape* m_copied;
};

// A kernel rounding of the fillet being built that failed in its contours by
// themselves (fails_in_its_contours), for the same rounding asked for again
// (mitcad#6069). The selection grown by MitCad's own tangent chains and,
// where that fails, the selection alone (with_own_chains) often give the
// kernel the same contours, as it follows those chains itself: the rims of
// three crossing tubes' insides on a face failed so in 6.4 s (in the sets'
// order and in the body's), and in 7.1 s again for the selection alone, of
// the fillet's 22 s. Such a failure depends on the body, the contours with
// their radii and the settings alone (rounding_settings): the kernel reads
// the selected edges themselves only while its contours grow, and in the
// rounding over slot mouths (port patch 1210), which follows a failed
// corner. So the build is left out and its error given again.
struct FailedBuild {
  TopoDS_Shape body;            // what the try's body was a copy of (held: no other body takes its place)
  std::vector<double> settings; // rounding_settings
  std::string error;
};
// Those of the outermost fillet running (FailedBuildsScope); null outside one.
thread_local std::vector<FailedBuild>* t_failed_builds = nullptr;
// The kernel's rounding builds made and left out on this thread
// (detail::rounding_builds), and whether none is left out
// (detail::FailedBuildsMadeAgainScope): for the tests, mitcad#6179.
thread_local detail::RoundingBuilds t_rounding_builds;
thread_local bool t_failed_builds_made_again = false;

class FailedBuildsScope {
public:
  FailedBuildsScope() : m_previous(t_failed_builds) { t_failed_builds = &m_builds; }
  ~FailedBuildsScope() { t_failed_builds = m_previous; }
  FailedBuildsScope(const FailedBuildsScope&) = delete;
  FailedBuildsScope& operator=(const FailedBuildsScope&) = delete;

private:
  std::vector<FailedBuild> m_builds;
  std::vector<FailedBuild>* m_previous;
};

// All that `maker`, its contours added, gives the kernel's build besides the
// body: the tolerances taken (`tolerances`: 0 the defaults, 1 walked finer,
// 2 tight), the rides, the contours in their order, each with its radius,
// its ends and its edges as it runs along them, and the vertices the chains
// stopped at. None where a contour's radius varies or an edge of one is not
// the body's: such a build is never left out.
std::optional<std::vector<double>> rounding_settings(BRepFilletAPI_MakeFillet& maker, const Shape& body,
                                                     int tolerances) {
  std::vector<double> settings{static_cast<double>(tolerances), t_contact_line_rides ? 1.0 : 0.0,
                               t_kernel_ends ? 1.0 : 0.0, static_cast<double>(maker.NbContours())};
  for (int ic = 1; ic <= maker.NbContours(); ++ic) {
    if (!maker.IsConstant(ic)) {
      return std::nullopt;
    }
    settings.push_back(maker.Radius(ic));
    settings.push_back(maker.Closed(ic) ? 1.0 : 0.0);
    settings.push_back(maker.ClosedAndTangent(ic) ? 1.0 : 0.0);
    settings.push_back(static_cast<double>(body.vertex_index(maker.FirstVertex(ic))));
    settings.push_back(static_cast<double>(body.vertex_index(maker.LastVertex(ic))));
    settings.push_back(static_cast<double>(maker.NbEdges(ic)));
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      const TopoDS_Edge& edge = maker.Edge(ic, ie);
      const int index = body.edge_index(edge);
      if (index < 0) {
        return std::nullopt;
      }
      settings.push_back(static_cast<double>(index));
      settings.push_back(static_cast<double>(edge.Orientation()));
    }
  }
  std::set<int> stops;
  for (NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>::Iterator it(maker.ChainTurnStops()); it.More();
       it.Next()) {
    stops.insert(body.vertex_index(it.Key()));
  }
  for (const int stop : stops) {
    settings.push_back(static_cast<double>(stop));
  }
  return settings;
}

// Whether the kernel's build failed as a contour's own rounding was computed
// (no start, its walk, another failure there) and at no corner. None of the
// ways round_edges goes on from the other failures (a finer or a tight walk,
// roundings one after the other) follows such a one.
bool fails_in_its_contours(const BRepFilletAPI_MakeFillet& maker) {
  switch (maker.Failure()) {
  case ChFi3d_Builder::Failure_NoStart:
  case ChFi3d_Builder::Failure_Walk:
  case ChFi3d_Builder::Failure_WalkOnEdge:
  case ChFi3d_Builder::Failure_Stripe:
    return maker.NbFaultyVertices() == 0;
  default:
    return false;
  }
}

// The edges of `first` (an owner list of `body`'s edges: a foot corners'
// pass's first build) that lie in the groups the kernel rounds apart
// (t_apart_groups) holding one of the edges `later`, as an owner list of
// `body`'s edges. Empty where those groups hold all of `first`'s edges or
// none, where no groups are known, or where `body` is not the fillet's
// input or a working copy of it (its edges in the same order with the same
// names, as detail::working_copy makes it).
std::vector<int> first_in_own_groups(const Shape& body, const std::vector<int>& first, const std::set<int>& later) {
  if (!t_apart_input || !t_apart_groups || t_apart_groups->size() < 2) {
    return {};
  }
  const Shape& input = *t_apart_input;
  const std::size_t count = static_cast<std::size_t>(body.edge_count());
  if (input.edge_count() != body.edge_count() || first.size() != count) {
    return {};
  }
  for (const std::vector<int>& group : *t_apart_groups) {
    if (group.size() != count) {
      return {};
    }
  }
  const auto same_edge = [&](int e) {
    return e >= 0 && e < body.edge_count() && !body.edge_name(e).empty() && body.edge_name(e) == input.edge_name(e);
  };
  std::vector<const std::vector<int>*> held;
  for (const int e : later) {
    if (!same_edge(e)) {
      return {};
    }
    for (const std::vector<int>& group : *t_apart_groups) {
      if (group[static_cast<std::size_t>(e)] >= 0 && std::find(held.begin(), held.end(), &group) == held.end()) {
        held.push_back(&group);
      }
    }
  }
  std::vector<int> own(count, -1);
  int in_first = 0, in_own = 0;
  for (std::size_t e = 0; e < count; ++e) {
    if (first[e] < 0) {
      continue;
    }
    ++in_first;
    if (std::any_of(held.begin(), held.end(), [&](const std::vector<int>* group) { return (*group)[e] >= 0; })) {
      if (!same_edge(static_cast<int>(e))) {
        return {};
      }
      own[e] = first[e];
      ++in_own;
    }
  }
  if (in_own == 0 || in_own == in_first) {
    return {};
  }
  return own;
}

// Where the kernel's fillet build of `contours` contours stood at progress
// `position` (a fraction of its range: one step per contour, then one for
// the corners and one for the reconstruction, ChFi3d_Builder::Compute).
std::string fillet_build_phase(double position, int contours) {
  const int steps = contours + 2;
  const double step = position * steps;
  if (step < 0.5) {
    return "before its contours";
  }
  if (step < contours + 0.5) {
    const int k = static_cast<int>(std::floor(step + 1.0e-6));
    return "in contour " + std::to_string(k) + " of " + std::to_string(contours) +
           (k == contours ? " or the passes after the contours" : "");
  }
  if (step < contours + 1.5) {
    return "in its corners";
  }
  return "in its reconstruction or after it (the rounding over slot mouths)";
}

// For the tries' trace: how a cancel stopped the kernel's fillet build
// (mitcad#5376), from its questions for a user break (`watch`, seconds
// since the build began): when it was last answered no, when it first
// answered yes and where the build stood then, and when it came back. A
// long time between the last no and the first yes, or between the yes and
// the return, is a stretch of the build that asked nothing.
std::string stopped_build(const detail::BreakWatch& watch, int contours) {
  char text[512];
  const double back = watch.elapsed();
  if (watch.first_broken() >= 0.0) {
    std::snprintf(text, sizeof text,
                  "the kernel stopped by the cancel: last asked unbroken %.3f s into its build (%s), "
                  "the break answered at %.3f s (%s), back at %.3f s",
                  watch.last_unbroken(), fillet_build_phase(watch.last_unbroken_position(), contours).c_str(),
                  watch.first_broken(), fillet_build_phase(watch.first_broken_position(), contours).c_str(), back);
  } else {
    std::snprintf(text, sizeof text,
                  "the kernel came back after the cancel without being asked again: last asked unbroken %.3f s "
                  "into its build (%s), back at %.3f s",
                  watch.last_unbroken(), fillet_build_phase(watch.last_unbroken_position(), contours).c_str(),
                  back);
  }
  return text;
}

// The rolling ball fillets of the sets (none asymmetric or G2) that own the
// body's edges, at their sizes times `scale`, their contours added in the
// order the sets list their edges (`listed`) or in the body's.
ShapePtr round_edges(const std::string& feature, const Shape& body, const std::vector<FilletSet>& sets,
                     const std::vector<int>& owner, bool rolling_ball_corners, double scale, bool tight,
                     bool listed = true, bool foot_corners = true, const std::vector<int>& late = {}) {
  TryTime time(feature, std::string("rounding, ") + (tight ? "tight" : t_finer_walk ? "walked finer" : "defaults") +
                            ", " + selected_count(owner) + (scale != 1.0 ? ", scaled" : "") +
                            (listed ? "" : ", the body's order") + (foot_corners ? "" : ", a foot corners' pass"));
  // (Corners that meet in an edge's middle: never given to the kernel's
  // fillet, which never returns there, corners_meet; built as the body's
  // core swept by the ball, or refused in words with no smaller retry,
  // mitcad#1954.)
  if (rolling_ball_corners) {
    // (Each step a line at once with MITCAD_DRESSUP_TRIES=starts, mitcad#5380.)
    time.step("corners meeting in an edge's middle looked for");
    if (ShapePtr cored = where_corners_meet(feature, body, sets, owner, scale)) {
      return cored;
    }
  }
  // Foot corners' convex roundings after the others (FootCorners,
  // mitcad#1987), group by group as long as the passes build; with none
  // that builds, the single build as before. (The passes' own builds look
  // for no foot corners again, nor does the retry in the body's order
  // below.)
  if (rolling_ball_corners && foot_corners) {
    time.step("foot corners looked for");
    FootCorners corners(body, owner);
    const std::vector<std::set<int>> groups = corners.groups();
    time.step(std::to_string(groups.size()) + " groups of foot corners");
    ShapePtr best;
    std::set<int> taken;
    for (const std::set<int>& group : groups) {
      std::set<int> later = taken;
      later.insert(group.begin(), group.end());
      try {
        OCC_CATCH_SIGNALS
        const std::vector<std::vector<int>> passes = corners.passes(later);
        std::vector<int> first = owner;
        for (const std::vector<int>& pass : passes) {
          for (const int edge : pass) {
            first[static_cast<std::size_t>(edge)] = -1;
          }
        }
        // Where the fillet's edges lie in groups the kernel rounds apart
        // (t_apart_groups), the first build's edges in the groups of this
        // corner's edges first, alone: where they fail, the first build of
        // all fails too (the other groups' contours do not touch them, and
        // a lens's two roundings are joined only where no other contour
        // failed, port patch 0821), so the pass is left out at the cost of
        // that small build (mitcad#5289: a pattern's four copies of a fin
        // whose foot is a lens rounded on both edges; each copy's pass left
        // the lens's concave edge alone in a build of 10 edges, which the
        // kernel failed in 1.7 s, twice a copy, 14 s where the edge alone
        // failed in 0.06 s).
        const std::vector<int> own_first = first_in_own_groups(body, first, group);
        if (!own_first.empty()) {
          round_edges(feature, body, sets, own_first, rolling_ball_corners, scale, tight, listed, false);
        }
        ShapePtr result = round_edges(feature, body, sets, first, rolling_ball_corners, scale, tight, listed, false);
        for (const std::vector<int>& pass : passes) {
          std::vector<int> next(static_cast<std::size_t>(result->edge_count()), -1);
          std::vector<int> pass_late;
          for (const int edge : pass) {
            const std::vector<int> found = pieces_of(body, edge, *result);
            if (found.empty()) {
              throw std::runtime_error("a foot corner's edge not found again");
            }
            for (const int piece : found) {
              next[static_cast<std::size_t>(piece)] = owner[static_cast<std::size_t>(edge)];
              if (corners.seeds().count(edge) > 0) {
                pass_late.push_back(piece);
              }
            }
          }
          result = round_edges(feature, *result, sets, next, rolling_ball_corners, scale, tight, listed, false, pass_late);
        }
        best = result;
        taken = later;
      } catch (const Cancelled&) {
        throw;
      } catch (const Standard_Failure&) {
      } catch (const std::exception&) {
      }
    }
    if (best) {
      return best;
    }
  }
  time.step("the kernel's contours set up");
  BRepFilletAPI_MakeFillet maker(body.occt());
  detail::ride_as_asked(maker);
  if (tight) {
    maker.SetParams(kTight[0], kTight[1], kTight[2], kTight[3], kTight[4], kTight[5]);
  } else if (t_finer_walk) {
    maker.SetParams(kFinerWalk[0], kFinerWalk[1], kFinerWalk[2], kFinerWalk[3], kFinerWalk[4], kFinerWalk[5]);
  }
  // OCCT's contours stop where their edges turn, although the faces go on
  // tangentially across a shallow crease there (no other sharp edge at the
  // vertex), unless the next edge is selected too (port patch 0180,
  // mitcad#241): a tangent chain runs on only where the edges continue each
  // other, and a rounding of exactly the selected edges ends there, cut by
  // the face beyond the crease.
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    if (owner[static_cast<std::size_t>(edge)] >= 0) {
      selected.Add(body.edge(edge));
    }
  }
  maker.StopChainsAtTurns(selected);
  // Past a sliver ending at a chain's vertex only between edges the sets
  // selected themselves (port patch 4480, mitcad#4480).
  roll_on_past_slivers_only_as_selected(maker, selected);
  // With the kernel's own ends (mitcad#2972): the contours also stop at the
  // ends of the edges of sets without a tangent chain where the next edge
  // is not selected, though it continues them smoothly (port patch 2972).
  if (t_kernel_ends) {
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> ends;
    for (int edge = 0; edge < body.edge_count(); ++edge) {
      const int s = owner[static_cast<std::size_t>(edge)];
      if (s >= 0 && !sets[static_cast<std::size_t>(s)].tangent_chain) {
        ends.Add(body.edge(edge));
      }
    }
    maker.StopChainsAtEndsOf(ends);
  }
  // Where a variable set's radius is zero at an end of its selected edges'
  // chain (Tangent Chain off), the rounding vanishes there: the contour
  // stops at that vertex also where the next edge continues it smoothly
  // (port patch 3798, mitcad#3798). add_variable adds a closed chain's
  // start where it is zero, and the zero end of a set with one zero end
  // and no start vertex once its contour shows which end that is
  // (`unknown_start`, mitcad#3850).
  std::vector<std::vector<TopoDS_Vertex>> unknown_start;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> vanishing =
      vanishing_ends(body, sets, owner, unknown_start);
  if (!vanishing.IsEmpty()) {
    maker.StopChainsAtVanishingEnds(vanishing);
  }
  // In the order the sets list their edges: where two roundings of a face
  // narrower than both cannot be one blend, the later one rolls on the
  // earlier one's contact line there (port patch 0016), and the bodies the
  // `.f3d` files store make the rounding of the edge listed first the whole
  // one (a plate's rim 2.5 thick rounded with 1.5 on both edges: the two
  // blends meet at 1.5 from the edge listed first, mitcad#343).
  std::vector<int> order = seed_order(body, sets, owner);
  if (!listed) {
    std::sort(order.begin(), order.end());
  }
  // (The edges `late` names last: a foot corner's convex edges after the
  // others of their pass, FootCorners.)
  std::stable_partition(order.begin(), order.end(),
                        [&](int edge) { return std::find(late.begin(), late.end(), edge) == late.end(); });
  // (Every selected edge in this order, for MITCAD_DRESSUP_DUMP_BUILDS:
  // dump_kernel_build, mitcad#5461.)
  std::vector<BuildEdge> given;
  for (const int edge : order) {
    const int s = owner[static_cast<std::size_t>(edge)];
    if (s >= 0) {
      const FilletSet& set = sets[static_cast<std::size_t>(s)];
      double radius = -1.0;
      if (set.size == FilletSize::Constant || set.size == FilletSize::FullRound) {
        radius = set.radius * scale;
      } else if (set.size == FilletSize::ChordLength) {
        radius = chord_radius(body, edge, set.chord) * scale;
      }
      given.push_back(BuildEdge{edge, radius});
    }
    if (s < 0 || maker.Contour(body.edge(edge)) != 0) {
      continue;
    }
    const FilletSet& set = sets[static_cast<std::size_t>(s)];
    const TopoDS_Edge& e = body.edge(edge);
    switch (set.size) {
    case FilletSize::Constant:
    case FilletSize::FullRound: // (its radius worked out already)
      maker.Add(set.radius * scale, e);
      break;
    case FilletSize::ChordLength:
      maker.Add(chord_radius(body, edge, set.chord) * scale, e);
      break;
    case FilletSize::Variable:
      add_variable(maker, body, set, e, scale, vanishing, unknown_start[static_cast<std::size_t>(s)]);
      break;
    case FilletSize::Spline:
      add_spline(maker, body, set, e, scale);
      break;
    case FilletSize::Asymmetric:
      throw std::logic_error("an asymmetric set among the rolling ball fillets");
    }
  }
  // A contour of constant radius that ends at a small notch in the rim it
  // rounds, whose edges lie within the rounding's contact (a notch shallower
  // than the rounding is wide), runs on over the notch onto the next edge of
  // the rim when that edge continues the contour's edge between the same
  // surfaces (port patch 0260, mitcad#307): the rounding is one surface over
  // both edges, cut by the notch's faces, as in the files' roundings, where
  // the edge beyond the notch is rounded although no input names it. The
  // added contours belong to no set (check_contours: -1).
  maker.CarryChainsAcrossNotches();
  const std::vector<int> contour_sets = check_contours(maker, body, sets, owner);
  for (std::size_t c = 0; c < contour_sets.size(); ++c) {
    const int s = contour_sets[c];
    if (s < 0 || sets[static_cast<std::size_t>(s)].size != FilletSize::ChordLength) {
      continue;
    }
    // The chord stays, so the radius would vary with the angle.
    const int ic = static_cast<int>(c) + 1;
    const double radius = maker.Radius(ic);
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      const int edge = body.edge_index(maker.Edge(ic, ie));
      if (edge >= 0 &&
          std::abs(chord_radius(body, edge, sets[static_cast<std::size_t>(s)].chord) * scale - radius) >
              1.0e-7 * std::max(1.0, radius)) {
        throw std::invalid_argument("unsupported: a chord length fillet along a chain where "
                                    "the angle between the faces varies");
      }
    }
  }
  // Setback corners: from the rolling ball ones, set back by a multiple of
  // the largest radius that meets there, or as asked there (mitcad#3952).
  std::vector<detail::Setback> setbacks;
  if (!rolling_ball_corners) {
    setbacks = fillet_setbacks(maker, body, sets, contour_sets, scale, false);
  }
  // A face that the concave rounding of one of its edges and the convex
  // rounding of the other each take away whole: the concave roundings
  // first, then the convex ones on that result, found again by their names
  // (convex_over_consumed_face, mitcad#4082). Only where the single build
  // fails; null where there is no such face or the two passes fail too.
  const auto concave_first = [&]() -> ShapePtr {
    if (!setbacks.empty()) {
      return nullptr;
    }
    const std::vector<int> later = convex_over_consumed_face(body, sets, owner, scale);
    if (later.empty()) {
      return nullptr;
    }
    try {
      OCC_CATCH_SIGNALS
      std::vector<int> first = owner;
      for (const int edge : later) {
        first[static_cast<std::size_t>(edge)] = -1;
      }
      const ShapePtr concave = round_edges(feature, body, sets, first, rolling_ball_corners, scale, tight);
      std::vector<int> second(static_cast<std::size_t>(concave->edge_count()), -1);
      for (const int edge : later) {
        const std::string& name = body.edge_name(edge);
        const std::vector<int> found = name.empty() ? std::vector<int>() : concave->find_edges(name);
        if (found.size() != 1) {
          return nullptr;
        }
        second[static_cast<std::size_t>(found.front())] = owner[static_cast<std::size_t>(edge)];
      }
      return round_edges(feature, *concave, sets, second, rolling_ball_corners, scale, tight);
    } catch (const Cancelled&) {
      throw;
    } catch (const Standard_Failure&) {
    } catch (const std::exception&) {
    }
    // (The single build's failure stands.)
    return nullptr;
  };
  // (With MITCAD_DRESSUP_DUMP_BUILDS, a build that took long written for
  // DRAW once it ends, however it ends: dump_kernel_build, mitcad#5461.)
  const auto dump_if_slow = [&](const std::chrono::steady_clock::time_point began, const std::string& outcome) {
    if (dressup_dump_builds() <= 0.0) {
      return;
    }
    const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - began).count();
    std::string notes;
    if (tight) {
      notes += " tight tolerances (kTight);";
    } else if (t_finer_walk) {
      notes += " a finer walk (kFinerWalk);";
    }
    if (t_kernel_ends) {
      notes += " the kernel's ends (StopChainsAtEndsOf);";
    }
    if (!vanishing.IsEmpty()) {
      notes += " vanishing ends (StopChainsAtVanishingEnds);";
    }
    if (t_selected_themselves != nullptr) {
      notes += " slivers rolled on past only as selected (RollOnPastSliversInto);";
    }
    if (!setbacks.empty()) {
      notes += " setback corners;";
    }
    if (!late.empty()) {
      notes += " a foot corner's convex edges last (in the order given);";
    }
    // (A dump that fails changes nothing of the build's outcome.)
    try {
      OCC_CATCH_SIGNALS
      dump_kernel_build(feature, body, given, notes, seconds, outcome);
    } catch (...) {
      std::fprintf(stderr, "dressup-dump: fillet %s: a kernel build could not be written\n", feature.c_str());
    }
  };
  // The contours once more in the body's order, where the sets' order is
  // another. OCCT's corners where roundings join over a narrow face depend
  // on which contour comes first (port patch 0700's join, walked from the
  // first end it meets): in the body's order as before they followed the
  // sets' order (mitcad#343). Null where that fails too.
  const auto in_body_order = [&]() -> ShapePtr {
    std::vector<int> body_order = order;
    std::sort(body_order.begin(), body_order.end());
    if (!listed || body_order == order) {
      return nullptr;
    }
    try {
      OCC_CATCH_SIGNALS
      return round_edges(feature, body, sets, owner, rolling_ball_corners, scale, tight, false, false, late);
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
    }
    return nullptr;
  };
  // The same build failed before in this fillet, on another copy of the same
  // body: not made again (FailedBuild, mitcad#6069). The ways after its
  // failure that read the selection itself run still.
  std::optional<std::vector<double>> settings;
  if (t_failed_builds != nullptr && !t_failed_builds_made_again && &body == t_try_copy && rolling_ball_corners &&
      setbacks.empty() && vanishing.IsEmpty()) {
    settings = rounding_settings(maker, body, tight ? 2 : t_finer_walk ? 1 : 0);
  }
  if (settings) {
    const auto before = std::find_if(t_failed_builds->begin(), t_failed_builds->end(), [&](const FailedBuild& b) {
      return b.body.IsEqual(t_try_copied->occt()) && b.settings == *settings;
    });
    if (before != t_failed_builds->end()) {
      // (Copied: the ways below may add to the list.)
      const std::string error = before->error;
      ++t_rounding_builds.left_out;
      time.step("the kernel's build left out");
      time.mark("the kernel's build left out: the same contours failed on this body before");
      if (ShapePtr made = concave_first()) {
        return made;
      }
      if (ShapePtr made = in_body_order()) {
        return made;
      }
      throw std::runtime_error(error);
    }
  }
  const std::size_t allocations_before = failed_allocations_in_thread();
  time.step("the kernel's build of " + std::to_string(maker.NbContours()) + " contours started");
  // (With the tries' trace, where the kernel's build stood when a cancel
  // stopped it, mitcad#5376.)
  detail::BreakWatch watch;
  const std::chrono::steady_clock::time_point build_began = std::chrono::steady_clock::now();
  ++t_rounding_builds.made;
  try {
    detail::build(maker, time.on() ? &watch : nullptr);
  } catch (const Cancelled&) {
    dump_if_slow(build_began, "stopped by a cancel");
    time.step("the kernel's build stopped by a cancel");
    if (time.on()) {
      time.mark(stopped_build(watch, maker.NbContours()));
    }
    throw;
  } catch (const Standard_Failure&) {
    dump_if_slow(build_began, "the kernel threw");
    time.mark("the kernel threw");
    time.step("the kernel threw");
    if (ShapePtr made = concave_first()) {
      return made;
    }
    throw;
  }
  dump_if_slow(build_began, maker.IsDone() ? "built" : "not built");
  time.step(maker.IsDone() ? "the kernel built it" : "the kernel did not build it");
  if (time.on()) {
    time.mark(maker.IsDone() ? std::string("the kernel built it")
                             : "the kernel did not build it (failure " +
                                   std::to_string(static_cast<int>(maker.Failure())) + ", " +
                                   std::to_string(maker.NbFaultyContours()) + " faulty contours, " +
                                   std::to_string(maker.NbFaultyVertices()) + " faulty corners)");
  }
  // A contour the walk left twisted at the default tolerances: the same
  // rounding walked finer (kFinerWalk, mitcad#4481), on a copy of its own,
  // before every other way; where that fails too, the ways below as
  // before, with the first build's failure.
  if (!maker.IsDone() && !tight && !t_finer_walk && maker.Failure() == ChFi3d_Builder::Failure_Twisted) {
    try {
      OCC_CATCH_SIGNALS
      const FinerWalkScope finer;
      const ShapePtr copy = detail::working_copy(body);
      return round_edges(feature, *copy, sets, owner, rolling_ball_corners, scale, tight, listed, foot_corners,
                         late);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::invalid_argument&) {
      throw;
    } catch (...) {
    }
  }
  // A corner the kernel could not compute at the default tolerances for want
  // of an edge's curve on a face round the vertex: the same rounding at
  // OCCT's tolerances tightened (kTight), on a copy of its own, before every
  // other way, as for knife edges and short edges (dress); where that fails
  // too, the ways below as before, with the first build's failure. A
  // bracket's side rounded with 3 where it meets a bevel of 1 along its
  // edge, the bevel ending on the roundings of a slot's corners, failed so
  // at both ends of the edge and built with them, to the file's volume
  // (mitcad#4481).
  if (!maker.IsDone() && !tight && missing_corner_curve(maker)) {
    try {
      OCC_CATCH_SIGNALS
      const ShapePtr copy = detail::working_copy(body);
      return round_edges(feature, *copy, sets, owner, rolling_ball_corners, scale, true, listed, foot_corners,
                         late);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::invalid_argument&) {
      throw;
    } catch (...) {
    }
  }
  if (!maker.IsDone()) {
    if (ShapePtr made = concave_first()) {
      return made;
    }
  }
  if (!maker.IsDone()) {
    if (ShapePtr made = in_body_order()) {
      return made;
    }
  }
  if (!maker.IsDone()) {
    // A convex and a concave rounding that overlap on the face between
    // them: the convex one first, then the concave one on that result, its
    // ball rolling on the face beyond the remaining strip of the face
    // between, the convex rounding (an S-shaped section whose concave arc
    // touches the convex one, as the files' roundings of such steps are).
    // The concave edges are found again by their names.
    std::vector<int> later = setbacks.empty() ? concave_after_convex(maker, body, owner) : std::vector<int>();
    // Two chains of roundings that the kernel finds overlapping on a face
    // between them and cannot run over it as one, where they share no
    // vertex: the one, then the other on its result, its ball rolling on the
    // first one's faces where they meet (overlap_apart, mitcad#1926).
    if (later.empty() && setbacks.empty()) {
      later = overlap_apart(maker, body, owner);
    }
    // A knife edge and an edge running on along its line, the one, then
    // the other (knife_line_apart, mitcad#1988).
    if (later.empty() && setbacks.empty()) {
      later = knife_line_apart(maker, body, owner);
    }
    if (!later.empty()) {
      std::vector<int> first = owner;
      for (const int edge : later) {
        first[static_cast<std::size_t>(edge)] = -1;
      }
      const ShapePtr convex = round_edges(feature, body, sets, first, rolling_ball_corners, scale, tight);
      std::vector<int> second(static_cast<std::size_t>(convex->edge_count()), -1);
      for (const int edge : later) {
        const std::string& name = body.edge_name(edge);
        const std::vector<int> found = name.empty() ? std::vector<int>() : convex->find_edges(name);
        if (found.size() != 1) {
          throw std::runtime_error("fillet failed; " + fillet_failure(maker, body));
        }
        second[static_cast<std::size_t>(found.front())] = owner[static_cast<std::size_t>(edge)];
      }
      return round_edges(feature, *convex, sets, second, rolling_ball_corners, scale, tight);
    }
    // (A variable rounding that narrows to a point where its radius is
    // zero, mitcad#3798: said so.)
    const std::string zero = zero_end_failure(maker, body, sets, contour_sets);
    const std::string error = "fillet failed; " + (zero.empty() ? fillet_failure(maker, body) : zero);
    // (Not one that ran out of memory: with memory again it may build.)
    if (settings && zero.empty() && fails_in_its_contours(maker) &&
        failed_allocations_in_thread() == allocations_before) {
      t_failed_builds->push_back(FailedBuild{t_try_copied->occt(), *settings, error});
    }
    throw std::runtime_error(error);
  }
  // (A rounding the kernel built away from its edges, a face between taken
  // away whole: a failure, never a body with a wall missing, mitcad#1953.)
  const detail::EdgeFaces contour_faces(body);
  const std::string beyond = took_face_beyond_reach(maker, body, "fillet", [&](int ic, const TopoDS_Edge& edge) {
    // (A contour the kernel's build split or added, or one carried across a
    // notch: the largest size of the sets.)
    const int e = body.edge_index(edge);
    const std::size_t c = static_cast<std::size_t>(ic - 1);
    const int s = c < contour_sets.size() ? contour_sets[c] : -1;
    const double size =
        (s < 0 ? largest_size(sets) : largest_radius(body, sets[static_cast<std::size_t>(s)], e)) * scale;
    const std::vector<int> faces = e < 0 ? std::vector<int>() : contour_faces.at(e);
    if (faces.size() != 2 || faces[0] == faces[1]) {
      return 0.0;
    }
    double angle = 0.0;
    try {
      OCC_CATCH_SIGNALS
      for (const double t : {0.0, 0.5, 1.0}) {
        angle = std::max(angle, detail::normal_angle(edge, body.face(faces[0]), body.face(faces[1]), t));
      }
    } catch (const Standard_Failure&) {
      return 0.0;
    } catch (const std::runtime_error&) {
      // (A normal undefined at an end of the edge.)
      return 0.0;
    }
    if (!(angle < 2.0 * kHalfPi - 1.0e-3)) {
      return 0.0;
    }
    return size * std::max(1.0, std::tan(angle / 2.0));
  });
  if (!beyond.empty()) {
    throw std::runtime_error("fillet failed; " + beyond);
  }
  const ShapePtr rounded = join_at_turn_stops(name_result(maker, feature, "fillet", body), maker.ChainTurnStops());
  return setbacks.empty() ? rounded : detail::setback_corners(feature, "fillet", body, *rounded, setbacks, true);
}

// The name of the face a piece's name (`F2:end#1`) is a piece of
// (`F2:end`); a name with no piece index as it is.
std::string without_piece_index(const std::string& name) {
  const std::size_t mark = name.rfind('#');
  if (mark == std::string::npos || mark == 0 || mark + 1 == name.size() ||
      name.find_first_not_of("0123456789", mark + 1) != std::string::npos) {
    return name;
  }
  return name.substr(0, mark);
}

// The face of a body edge that a distance is measured on: the face that
// matches `reference` (or another piece of the face it names a piece of),
// or without one the first face of the edge's name; `flip` takes the other
// face.
int measured_face(const Shape& body, int edge, const std::string& reference, bool flip) {
  if (reference.empty()) {
    const std::array<int, 2> faces = body.edge_faces(edge);
    const int measured = flip ? faces[1] : faces[0];
    if (measured < 0) {
      throw std::invalid_argument(edges_error(body, {edge}, "an edge has no face to measure the chamfer on",
                                              describe_edge(body, edge) + " has no face to measure on"));
    }
    return measured;
  }
  const auto [a, b] = edge_face_pair(body, edge);
  bool on_a = face_matches(body.face_names(a), reference);
  bool on_b = face_matches(body.face_names(b), reference);
  // A reference naming one piece of a face (`F2:end#1`) where the edge
  // borders another piece of the same face (`F2:end#0`): a step before
  // split the face (a cut through its rim), and which piece is #0 depends
  // on that step, not on the face the distance is measured on. The edge
  // borders the face: it is measured on its piece (mitcad#3385).
  if (!on_a && !on_b) {
    const std::string whole = without_piece_index(reference);
    if (whole != reference) {
      const bool piece_a = face_matches(body.face_names(a), whole);
      const bool piece_b = face_matches(body.face_names(b), whole);
      if (piece_a != piece_b) {
        on_a = piece_a;
        on_b = piece_b;
      }
    }
  }
  if (on_a == on_b) {
    throw std::invalid_argument(placed_error(
        on_a ? "an edge lies between two pieces of the face its distance is measured on"
             : "an edge does not border the face its distance is measured on",
        describe_edge(body, edge) + (on_a ? " lies between two pieces of face " : " does not border face ") +
            reference,
        {edge_place(body.edge_name(edge)), face_place(reference)}));
  }
  return (on_a != flip) ? a : b;
}

// The order the selected edges are given to the chamfer in. OCCT measures a
// distance-angle or two distances chamfer against one face along the whole
// tangent chain, the face of the edge it is given first (the chain's other
// faces take the same role by adjacency). So the edge a chain is added with
// decides which face of the chain is measured, and the edges' names list
// their faces in no consistent role along a chain: the seed of a chain is the
// first edge its set lists (the file's own first edge), not whichever has the
// lowest index in the body.
std::vector<int> chamfer_seed_order(const Shape& body, const std::vector<ChamferSet>& sets,
                                    const std::vector<int>& owner) {
  std::vector<int> order;
  std::vector<char> placed(static_cast<std::size_t>(body.edge_count()), 0);
  for (std::size_t s = 0; s < sets.size(); ++s) {
    if (sets[s].spec.type == ChamferType::EqualDistance) {
      continue;
    }
    for (int edge : detail::resolve_edges(body, sets[s].edges, sets[s].faces)) {
      char& done = placed[static_cast<std::size_t>(edge)];
      if (owner[static_cast<std::size_t>(edge)] == static_cast<int>(s) && done == 0) {
        done = 1;
        order.push_back(edge);
      }
    }
  }
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    if (placed[static_cast<std::size_t>(edge)] == 0) {
      order.push_back(edge);
    }
  }
  return order;
}

// Adds the chamfers of the edges the sets own (with `only`, of the edges it
// marks), at their sizes times `scale`.
void add_chamfers(BRepFilletAPI_MakeChamfer& maker, const Shape& body, const std::vector<ChamferSet>& sets,
                  const std::vector<int>& owner, double scale, const std::vector<char>* only = nullptr) {
  for (const int edge : chamfer_seed_order(body, sets, owner)) {
    const int s = owner[static_cast<std::size_t>(edge)];
    if (s < 0 || (only != nullptr && (*only)[static_cast<std::size_t>(edge)] == 0) ||
        maker.Contour(body.edge(edge)) != 0) {
      continue;
    }
    const ChamferSpec& spec = sets[static_cast<std::size_t>(s)].spec;
    const TopoDS_Edge& e = body.edge(edge);
    if (spec.type == ChamferType::EqualDistance) {
      maker.Add(spec.distance * scale, e);
      continue;
    }
    const int measured = measured_face(body, edge, spec.reference_face, spec.flip);
    if (spec.type == ChamferType::TwoDistances) {
      maker.Add(spec.distance * scale, spec.distance2 * scale, e, body.face(measured));
    } else {
      maker.AddDA(spec.distance * scale, spec.angle, e, body.face(measured));
    }
  }
}

// Whether the material's angle across a body edge is less than a half turn
// (a dressup of it takes material away).
bool convex_edge(const Shape& body, int edge) {
  const auto [a, b] = edge_face_pair(body, edge);
  const ChFiDS_TypeOfConcavity type =
      ChFi3d::DefineConnectType(body.edge(edge), body.face(a), body.face(b), 1.0e-4, false);
  if (type != ChFiDS_Convex && type != ChFiDS_Concave) {
    throw std::invalid_argument(edges_error(
        body, {edge}, "unsupported: a miter corner at an edge that is neither convex nor concave along its length",
        "unsupported: a miter corner at " + describe_edge(body, edge) +
            ", which is neither convex nor concave along its length"));
  }
  return type == ChFiDS_Convex;
}

// The chamfer with miter corners: each bevel runs on until it meets the
// others. The contours are bevelled in groups of which no two meet at a
// corner; the material the groups take away is taken away together
// (their results intersected), and the wedges they add at concave edges
// are joined. A corner where convex and concave edges meet is unsupported.
ShapePtr miter(const std::string& feature, const Shape& body, const std::vector<ChamferSet>& sets,
               const std::vector<int>& owner, const BRepFilletAPI_MakeChamfer& all,
               const std::vector<TopoDS_Shape>& corners, double scale) {
  const int contours = all.NbContours();
  std::vector<int> convex(static_cast<std::size_t>(contours) + 1, -1);
  std::vector<std::set<int>> meets(static_cast<std::size_t>(contours) + 1);
  for (const TopoDS_Shape& corner : corners) {
    std::set<int> at;
    for (int ic = 1; ic <= contours; ++ic) {
      for (int ie = 1; ie <= all.NbEdges(ic); ++ie) {
        const TopoDS_Edge& edge = all.Edge(ic, ie);
        if (TopExp::FirstVertex(edge).IsSame(corner) || TopExp::LastVertex(edge).IsSame(corner)) {
          at.insert(ic);
          if (convex[static_cast<std::size_t>(ic)] < 0) {
            const int index = body.edge_index(edge);
            if (index < 0) {
              throw std::runtime_error("a chamfered edge is not an edge of the body");
            }
            convex[static_cast<std::size_t>(ic)] = convex_edge(body, index) ? 1 : 0;
          }
        }
      }
    }
    std::set<int> kinds;
    for (int ic : at) {
      kinds.insert(convex[static_cast<std::size_t>(ic)]);
      meets[static_cast<std::size_t>(ic)].insert(at.begin(), at.end());
      meets[static_cast<std::size_t>(ic)].erase(ic);
    }
    if (kinds.size() > 1) {
      throw std::invalid_argument("unsupported: a miter corner where convex and concave edges meet");
    }
  }
  // Groups by greedy colouring: a contour takes the first group none of
  // the contours it meets is in.
  std::vector<int> group(static_cast<std::size_t>(contours) + 1, -1);
  int groups = 0;
  for (int ic = 1; ic <= contours; ++ic) {
    std::set<int> taken;
    for (int other : meets[static_cast<std::size_t>(ic)]) {
      taken.insert(group[static_cast<std::size_t>(other)]);
    }
    int g = 0;
    while (taken.count(g) > 0) {
      ++g;
    }
    group[static_cast<std::size_t>(ic)] = g;
    groups = std::max(groups, g + 1);
  }
  std::vector<ShapePtr> bevelled;
  for (int g = 0; g < groups; ++g) {
    std::vector<char> only(static_cast<std::size_t>(body.edge_count()), 0);
    for (int ic = 1; ic <= contours; ++ic) {
      if (group[static_cast<std::size_t>(ic)] != g) {
        continue;
      }
      for (int ie = 1; ie <= all.NbEdges(ic); ++ie) {
        const int index = body.edge_index(all.Edge(ic, ie));
        if (index >= 0) {
          only[static_cast<std::size_t>(index)] = 1;
        }
      }
    }
    // Each group on a copy of its own: a chamfer changes its input.
    const ShapePtr own = detail::working_copy(body);
    BRepFilletAPI_MakeChamfer maker(own->occt());
    // (Contours stop where their edges turn, as bevel's.)
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
    for (int edge = 0; edge < own->edge_count(); ++edge) {
      if (owner[static_cast<std::size_t>(edge)] >= 0) {
        selected.Add(own->edge(edge));
      }
    }
    maker.StopChainsAtTurns(selected);
    // (Edges whose faces meet tangentially taken too, as bevel's.)
    maker.SetTangentEdges(true);
    add_chamfers(maker, *own, sets, owner, scale, &only);
    const TryTime time(feature, "bevel of contours in groups apart: group " + std::to_string(g + 1) + " of " +
                                    std::to_string(groups));
    detail::build(maker);
    if (!maker.IsDone()) {
      throw std::runtime_error("chamfer failed; " + chamfer_failure(maker, *own));
    }
    bevelled.push_back(name_result(maker, feature, "chamfer", *own));
  }
  ShapePtr result = bevelled.front();
  for (std::size_t g = 1; g < bevelled.size(); ++g) {
    BooleanResult common = boolean(BooleanOp::Intersect, {result.get()}, *bevelled[g]);
    if (!common.touched.front()) {
      continue; // the group takes nothing away from what is left
    }
    if (common.pieces.size() != 1) {
      throw std::runtime_error("the miter corners split the body");
    }
    result = common.pieces.front().shape;
  }
  for (const ShapePtr& group_result : bevelled) {
    for (const BooleanPiece& wedge : boolean(BooleanOp::Cut, {group_result.get()}, body).pieces) {
      BooleanResult joined = boolean(BooleanOp::Join, {result.get()}, *wedge.shape);
      if (joined.pieces.size() != 1) {
        throw std::runtime_error("the bevels of the miter corners could not be joined");
      }
      result = joined.pieces.front().shape;
    }
  }
  return result;
}

// The distance from the edge at which a G2 set touches the faces: where
// the circular rounding of its radius (or chord) would, r tan(a / 2) with a
// the angle between the faces' normals at the middle of the edge.
double contact_distance(const Shape& body, int edge, const FilletSet& set) {
  const auto [a, b] = edge_face_pair(body, edge);
  const double angle = detail::normal_angle(body.edge(edge), body.face(a), body.face(b));
  if (angle < 1.0e-3) {
    throw std::invalid_argument(edges_error(body, {edge}, "an edge joins its faces tangentially",
                                            describe_edge(body, edge) + " joins its faces tangentially"));
  }
  if (set.size == FilletSize::ChordLength) {
    return set.chord / (2.0 * std::cos(angle / 2.0));
  }
  return set.radius * std::tan(angle / 2.0);
}

// The curvature continuous corner at a vertex of the body where a blended
// chain meets other chains (mitcad#2332): every edge there rounded, by
// curvature continuous or constant radius (or chord length) tangent
// continuous sets; refused in words otherwise. Setback corners stop the
// roundings kSetback times the largest radius there from the vertex,
// rolling ball ones as far as the corner needs (g2_corner.hpp). At a
// vertex whose setback is asked for (mitcad#3952), and with `listing`
// (fillet_setback_corners), the worked-out setback is not refused where it
// does not fit: the asked one takes its place (ask_setbacks), or a smaller
// one may be asked for.
detail::G2Corner curvature_corner(const Shape& body, int vertex, const std::vector<FilletSet>& sets,
                                  const std::vector<int>& owner, const std::vector<char>& blended,
                                  bool rolling_ball_corners, double scale, bool listing = false) {
  const TopoDS_Vertex& at = body.vertex(vertex);
  const std::string& name = body.vertex_name(vertex);
  const auto refuse = [&](const std::string& said, int edge) {
    std::vector<ErrorPlace> places{vertex_place(name)};
    if (edge >= 0) {
      places.push_back(edge_place(body.edge_name(edge)));
    }
    throw std::invalid_argument(placed_error(said, said + " (vertex " + name + ")", places));
  };
  std::vector<detail::CornerLeg> legs;
  double largest = 0.0;
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    const TopoDS_Edge& e = body.edge(edge);
    if (BRep_Tool::Degenerated(e) ||
        !(TopExp::FirstVertex(e).IsSame(at) || TopExp::LastVertex(e).IsSame(at))) {
      continue;
    }
    const int s = owner[static_cast<std::size_t>(edge)];
    if (s < 0) {
      refuse("unsupported: curvature continuous fillets that meet other rounded edges at a corner where an "
             "edge is not rounded",
             edge);
    }
    const FilletSet& set = sets[static_cast<std::size_t>(s)];
    if (set.size == FilletSize::Asymmetric) {
      refuse("unsupported: asymmetric fillets that meet other rounded edges at a corner", edge);
    }
    if (weighted(set)) {
      refuse("unsupported: fillets with a tangency weight other than 1 that meet other rounded edges at a corner",
             edge);
    }
    if (blended[static_cast<std::size_t>(s)] == 0 && set.size != FilletSize::Constant &&
        set.size != FilletSize::ChordLength && set.size != FilletSize::FullRound) {
      refuse("unsupported: a curvature continuous corner where a rounding of a variable radius meets it", edge);
    }
    detail::CornerLeg leg;
    leg.edge = edge;
    leg.contact = contact_distance(body, edge, set) * scale;
    leg.curvature = set.curvature;
    legs.push_back(leg);
    largest = std::max(largest, largest_radius(body, set, edge) * scale);
  }
  bool curvature = false;
  for (const detail::CornerLeg& leg : legs) {
    curvature = curvature || leg.curvature;
  }
  if (!curvature) {
    refuse("unsupported: asymmetric fillets that meet other rounded edges at a corner", -1);
  }
  return detail::g2_corner(body, vertex, legs, rolling_ball_corners ? 0.0 : kSetback * largest,
                           listing || asked_setback(name).has_value());
}

// Fillets with asymmetric, G2 or weighted sets (`blended`): the other sets'
// rolling ball fillets first, then a chamfer of the blended sets at their
// contact distances, its bevels replaced by blend surfaces. Where a G2 chain
// meets other rounded edges at a vertex, the corner is cut back to planes
// across its edges first, the roundings end there, and a curvature
// continuous patch closes it (g2_corner.hpp, mitcad#2332); where an edge
// there is not rounded, the chains meet in a mitre. An asymmetric or
// weighted chain that meets other rounded edges where every edge is
// rounded is unsupported. Weighted tangent chains whose chamfer or bevels
// cannot be built are re-cut from their rolling ball fillet (mitcad#4894),
// or built as valleys of tubes through their nodes, each re-cut with its
// conic, where the rolling ball fails there (mitcad#5074).
ShapePtr bevelled_and_blended(const std::string& feature, const Shape& start, BRepFilletAPI_MakeChamfer& maker,
                              const std::vector<FilletSet>& sets, const std::map<std::string, int>& set_of_edge,
                              const std::map<std::string, detail::BlendSection>& kinds, double scale,
                              const std::vector<detail::G2Corner>& corners);

ShapePtr node_roundings(const std::string& feature, const Shape& body, const std::vector<FilletSet>& sets,
                        const std::vector<int>& owner);

ShapePtr round_and_blend(const std::string& feature, const Shape& input, const std::vector<FilletSet>& sets,
                         const std::vector<int>& input_owner, const std::vector<char>& blended,
                         bool rolling_ball_corners, double scale, bool tight) {
  // The chains of all sets, to see where the blended ones end.
  BRepFilletAPI_MakeChamfer probe(input.occt());
  for (int edge = 0; edge < input.edge_count(); ++edge) {
    if (input_owner[static_cast<std::size_t>(edge)] >= 0 && probe.Contour(input.edge(edge)) == 0) {
      probe.Add(1.0, input.edge(edge));
    }
  }
  const std::vector<int> contour_sets = check_contours(probe, input, sets, input_owner);
  std::vector<ShapeMap> ends(contour_sets.size());
  for (std::size_t c = 0; c < contour_sets.size(); ++c) {
    const int ic = static_cast<int>(c) + 1;
    for (int ie = 1; ie <= probe.NbEdges(ic); ++ie) {
      TopExp::MapShapes(probe.Edge(ic, ie), TopAbs_VERTEX, ends[c]);
    }
  }
  // Where a blended chain meets others: a G2 corner where every edge at the
  // vertex is rounded, its chains then built together; a mitre where an
  // edge there is not (a box's two top edges at a corner whose upright edge
  // stays sharp), its chains rounded apart and the results intersected, so
  // that each rounding runs on to the face beyond and the two meet in a
  // crease that carries on the sharp edge, as the kernel's own roundings
  // meet there (mitcad#2332).
  const std::size_t count = contour_sets.size();
  std::vector<detail::G2Corner> corners;
  std::set<int> corner_vertices;
  std::vector<std::size_t> root(count);
  for (std::size_t c = 0; c < count; ++c) {
    root[c] = c;
  }
  const auto group_of = [&root](std::size_t c) {
    while (root[c] != c) {
      c = root[c] = root[root[c]];
    }
    return c;
  };
  std::vector<std::pair<std::size_t, std::size_t>> apart;
  std::set<int> mitre_kinds;
  for (std::size_t c = 0; c < count; ++c) {
    if (contour_sets[c] < 0 || blended[static_cast<std::size_t>(contour_sets[c])] == 0) {
      continue;
    }
    for (std::size_t other = 0; other < count; ++other) {
      for (int v = 1; other != c && v <= ends[other].Extent(); ++v) {
        const TopoDS_Shape& at = ends[other](v);
        const int vertex = input.vertex_index(at);
        if (!ends[c].Contains(at) || vertex < 0 || !corner_vertices.insert(vertex).second) {
          continue;
        }
        std::vector<std::size_t> here;
        for (std::size_t d = 0; d < count; ++d) {
          if (ends[d].Contains(at)) {
            here.push_back(d);
          }
        }
        bool every = true;
        for (int edge = 0; edge < input.edge_count() && every; ++edge) {
          const TopoDS_Edge& e = input.edge(edge);
          every = BRep_Tool::Degenerated(e) ||
                  !(TopExp::FirstVertex(e).IsSame(at) || TopExp::LastVertex(e).IsSame(at)) ||
                  input_owner[static_cast<std::size_t>(edge)] >= 0;
        }
        if (every) {
          corners.push_back(
              curvature_corner(input, vertex, sets, input_owner, blended, rolling_ball_corners, scale));
          for (const std::size_t d : here) {
            root[group_of(d)] = group_of(here.front());
          }
          continue;
        }
        for (std::size_t i = 0; i < here.size(); ++i) {
          for (std::size_t j = 0; j < i; ++j) {
            apart.emplace_back(here[i], here[j]);
          }
          const int ic = static_cast<int>(here[i]) + 1;
          for (int ie = 1; ie <= probe.NbEdges(ic); ++ie) {
            const TopoDS_Edge& e = probe.Edge(ic, ie);
            const int index = input.edge_index(e);
            if (index >= 0 && (TopExp::FirstVertex(e).IsSame(at) || TopExp::LastVertex(e).IsSame(at))) {
              mitre_kinds.insert(convex_edge(input, index) ? 1 : 0);
              break;
            }
          }
        }
      }
    }
  }
  if (!apart.empty()) {
    if (mitre_kinds.size() > 1) {
      throw std::invalid_argument("unsupported: curvature continuous fillets that meet in a mitre where convex "
                                  "and concave edges meet");
    }
    // Groups by greedy colouring of the chains built together: a group
    // takes the first colour none of the chains it meets in a mitre has.
    std::map<std::size_t, int> colour;
    for (std::size_t c = 0; c < count; ++c) {
      const std::size_t r = group_of(c);
      if (colour.count(r) > 0) {
        continue;
      }
      std::set<int> taken;
      for (const auto& [x, y] : apart) {
        const std::size_t rx = group_of(x);
        const std::size_t ry = group_of(y);
        if (rx == ry) {
          throw std::invalid_argument("unsupported: curvature continuous fillets that meet both at a corner "
                                      "where every edge is rounded and in a mitre");
        }
        const std::size_t partner = rx == r ? ry : ry == r ? rx : count;
        if (partner < count && colour.count(partner) > 0) {
          taken.insert(colour[partner]);
        }
      }
      int g = 0;
      while (taken.count(g) > 0) {
        ++g;
      }
      colour[r] = g;
    }
    int groups = 0;
    for (const auto& entry : colour) {
      groups = std::max(groups, entry.second + 1);
    }
    std::vector<ShapePtr> made;
    for (int g = 0; g < groups; ++g) {
      throw_if_cancelled();
      std::vector<int> only(static_cast<std::size_t>(input.edge_count()), -1);
      bool any_blended = false;
      for (int edge = 0; edge < input.edge_count(); ++edge) {
        const int s = input_owner[static_cast<std::size_t>(edge)];
        const int ic = s < 0 ? 0 : probe.Contour(input.edge(edge));
        if (ic > 0 && colour[group_of(static_cast<std::size_t>(ic) - 1)] == g) {
          only[static_cast<std::size_t>(edge)] = s;
          any_blended = any_blended || blended[static_cast<std::size_t>(s)] != 0;
        }
      }
      // Each group on a copy of its own: the kernel's dressups change their
      // input.
      const ShapePtr own = detail::working_copy(input);
      made.push_back(any_blended ? round_and_blend(feature, *own, sets, only, blended, rolling_ball_corners, scale,
                                                   tight)
                                 : round_edges(feature, *own, sets, only, rolling_ball_corners, scale, tight));
    }
    ShapePtr result = made.front();
    for (std::size_t g = 1; g < made.size(); ++g) {
      BooleanResult common = boolean(BooleanOp::Intersect, {result.get()}, *made[g]);
      if (!common.touched.front()) {
        continue;
      }
      if (common.pieces.size() != 1) {
        throw std::runtime_error("the mitred roundings split the body");
      }
      result = common.pieces.front().shape;
    }
    if (mitre_kinds.count(0) > 0) {
      // Inside edges add material: each group's, joined.
      for (const ShapePtr& group_result : made) {
        for (const BooleanPiece& wedge : boolean(BooleanOp::Cut, {group_result.get()}, input).pieces) {
          BooleanResult joined = boolean(BooleanOp::Join, {result.get()}, *wedge.shape);
          if (joined.pieces.size() != 1) {
            throw std::runtime_error("the mitred roundings could not be joined");
          }
          result = joined.pieces.front().shape;
        }
      }
    }
    for (const ShapePtr& group_result : made) {
      if (group_result != result) {
        result->copy_notes(*group_result);
      }
    }
    return result;
  }
  // An edge with corners at both ends must be longer than their setbacks.
  // (Setbacks asked for at listed corners, mitcad#3952: the worked-out ones
  // shared out first, as without them, then the asked ones in their place,
  // and every edge checked after.)
  if (t_asked_setbacks == nullptr) {
    detail::share_edges(corners);
  } else {
    detail::share_edges(corners, false);
    detail::ask_setbacks(corners, *t_asked_setbacks);
  }
  // The corners cut back (or filled) to their planes: the roundings end
  // there, on planar faces.
  ShapePtr notched;
  std::vector<int> notched_owner;
  if (!corners.empty()) {
    notched = detail::notch_corners(feature, input, corners);
    notched_owner.assign(static_cast<std::size_t>(notched->edge_count()), -1);
    for (int edge = 0; edge < notched->edge_count(); ++edge) {
      const std::string& name = notched->edge_name(edge);
      const std::vector<int> found = name.empty() ? std::vector<int>() : input.find_edges(name);
      if (found.size() == 1) {
        notched_owner[static_cast<std::size_t>(edge)] = input_owner[static_cast<std::size_t>(found.front())];
      }
    }
  }
  const Shape& body = notched ? *notched : input;
  const std::vector<int>& owner = notched ? notched_owner : input_owner;
  // The rolling ball sets.
  ShapePtr rounded;
  std::vector<int> plain = owner;
  bool any_plain = false;
  for (int& s : plain) {
    if (s >= 0 && blended[static_cast<std::size_t>(s)] != 0) {
      s = -1;
    }
    any_plain = any_plain || s >= 0;
  }
  if (any_plain) {
    rounded = round_edges(feature, body, sets, plain, rolling_ball_corners, scale, tight);
  }
  const Shape& start = rounded ? *rounded : body;
  // The blended sets' chamfer, on the same edges by name.
  BRepFilletAPI_MakeChamfer maker(start.occt());
  std::map<std::string, int> set_of_edge;
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    const int s = owner[static_cast<std::size_t>(edge)];
    if (s < 0 || blended[static_cast<std::size_t>(s)] == 0) {
      continue;
    }
    const std::string& name = body.edge_name(edge);
    const std::vector<int> found = name.empty() ? std::vector<int>() : start.find_edges(name);
    if (found.size() != 1) {
      throw std::invalid_argument("unsupported: an asymmetric or curvature continuous fillet of an "
                                  "edge the other fillets change");
    }
    const int e = found.front();
    set_of_edge[name] = s;
    if (maker.Contour(start.edge(e)) != 0) {
      continue;
    }
    const FilletSet& set = sets[static_cast<std::size_t>(s)];
    switch (set.size) {
    case FilletSize::Asymmetric:
      maker.Add(set.radius * scale, set.radius2 * scale, start.edge(e),
                start.face(measured_face(start, e, set.reference_face, set.flip)));
      break;
    case FilletSize::Constant:
    case FilletSize::ChordLength:
    case FilletSize::FullRound:
      maker.Add(contact_distance(start, e, set) * scale, start.edge(e));
      break;
    case FilletSize::Variable:
    case FilletSize::Spline:
      throw std::invalid_argument(weighted(set)
                                      ? "unsupported: a tangency weight other than 1 on a fillet of variable radius"
                                      : "unsupported: curvature continuous fillets with a variable radius");
    }
  }
  // Every edge of the chains, with its set's cross-section, and its set by
  // index: the geometry kernel's tangent chain of a weighted set runs on
  // past the edges it selected (a valley between two tubes split by the
  // booleans), and the valleys' roundings through the nodes below take the
  // whole chain, as the rolling ball's take Mitcad's own chains
  // (mitcad#5074).
  std::map<std::string, detail::BlendSection> kinds;
  std::vector<int> chain_owner(static_cast<std::size_t>(start.edge_count()), -1);
  for (int ic = 1; ic <= maker.NbContours(); ++ic) {
    int s = -1;
    for (int ie = 1; ie <= maker.NbEdges(ic) && s < 0; ++ie) {
      if (const auto name = start.name_of_edge(maker.Edge(ic, ie))) {
        const auto found = set_of_edge.find(*name);
        s = found == set_of_edge.end() ? -1 : found->second;
      }
    }
    if (s < 0) {
      throw std::runtime_error("a bevelled chain has no edge set");
    }
    detail::BlendSection kind;
    const FilletSet& own = sets[static_cast<std::size_t>(s)];
    kind.curvature = own.curvature;
    // (A tangent asymmetric set keeps the conic of weight 1, mitcad#3922.)
    kind.weight = own.curvature || weighted(own) ? own.weight : 1.0;
    kind.two_span = own.two_span;
    for (int ie = 1; ie <= maker.NbEdges(ic); ++ie) {
      if (const auto name = start.name_of_edge(maker.Edge(ic, ie))) {
        kinds[*name] = kind;
      }
      const int e = start.edge_index(maker.Edge(ic, ie));
      if (e >= 0 && e < static_cast<int>(chain_owner.size())) {
        chain_owner[static_cast<std::size_t>(e)] = s;
      }
    }
  }
  // Weighted tangent chains only, with no corner to patch: where their
  // chamfer or its bevels cannot be built (roundings that meet one another
  // past what bevels can take, three meeting past a consumed tip), the
  // rolling ball fillet of the same edges re-cut with the conics
  // (reweight_blends, mitcad#4894). The conic's contact lines are the
  // rolling ball's, so the two give one rounding. Where the re-cut cannot
  // be made either, its error stands when the rolling ball fillet was
  // built, the bevels' error when it was not. Where the kernel's rolling
  // ball itself fails at nodes where tubes meet, the valleys' roundings
  // through the nodes are built with the conics instead (mitcad#5074).
  bool all_weighted = corners.empty() && !set_of_edge.empty();
  for (const auto& [name, s] : set_of_edge) {
    all_weighted = all_weighted && weighted(sets[static_cast<std::size_t>(s)]);
  }
  if (!all_weighted) {
    return bevelled_and_blended(feature, start, maker, sets, set_of_edge, kinds, scale, corners);
  }
  std::exception_ptr bevels_failed;
  try {
    OCC_CATCH_SIGNALS
    return bevelled_and_blended(feature, start, maker, sets, set_of_edge, kinds, scale, corners);
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    bevels_failed = std::current_exception();
  }
  TryTime time(feature, "weighted roundings re-cut from the rolling ball's");
  // Where the rolling ball fillet was built and only its re-cut failed,
  // the re-cut's error is the one that says why (mitcad#5042): its text,
  // in place of the bevels' where theirs is not a refusal in words (whose
  // kind the callers act on).
  bool rolled_made = false;
  std::optional<std::string> recut_failed;
  try {
    OCC_CATCH_SIGNALS
    std::vector<FilletSet> rolling = sets;
    for (FilletSet& set : rolling) {
      if (weighted(set)) {
        set.weight = 1.0;
      }
    }
    std::vector<int> start_owner(static_cast<std::size_t>(start.edge_count()), -1);
    for (const auto& [name, s] : set_of_edge) {
      for (int e : start.find_edges(name)) {
        start_owner[static_cast<std::size_t>(e)] = s;
      }
    }
    ShapePtr rolled;
    std::exception_ptr ball_failed;
    try {
      OCC_CATCH_SIGNALS
      rolled = round_edges(feature, start, rolling, start_owner, rolling_ball_corners, scale, tight);
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
      ball_failed = std::current_exception();
    }
    if (!rolled) {
      // Where the kernel's rolling ball fails at the nodes where tubes
      // meet, the valleys' roundings run on through the nodes, as the
      // rolling ball's own are at the exact size (or_mitred), each re-cut
      // with its conic (node_roundings, mitcad#5074), along the whole
      // chains (chain_owner: a valley's chain that stopped at the selected
      // edges would end between its two tubes, at no node and no plane).
      if (rolling_ball_corners && scale == 1.0) {
        std::vector<int> whole = start_owner;
        for (std::size_t e = 0; e < whole.size() && e < chain_owner.size(); ++e) {
          if (whole[e] < 0) {
            whole[e] = chain_owner[e];
          }
        }
        ShapePtr node = node_roundings(feature, *detail::working_copy(start), sets, whole);
        if (node) {
          time.mark("the valleys' roundings through the nodes");
          return node;
        }
      }
      if (ball_failed) {
        std::rethrow_exception(ball_failed);
      }
      throw std::runtime_error("the rolling ball fillet of the weighted roundings was not built");
    }
    rolled_made = true;
    ShapePtr result = detail::reweight_blends(feature, start, *rolled, kinds);
    result->copy_notes(*rolled);
    return result;
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure& e) {
    time.mark(std::string("not made: ") + e.what());
    if (rolled_made) {
      recut_failed = e.what();
    }
  } catch (const std::exception& e) {
    time.mark(std::string("not made: ") + e.what());
    if (rolled_made) {
      recut_failed = e.what();
    }
  } catch (...) {
    time.mark("not made");
  }
  if (recut_failed) {
    try {
      std::rethrow_exception(bevels_failed);
    } catch (const std::invalid_argument&) {
      throw;
    } catch (...) {
      const bool said = recut_failed->rfind("fillet failed", 0) == 0 || recut_failed->rfind("unsupported", 0) == 0;
      throw std::runtime_error(said ? *recut_failed : "fillet failed; " + *recut_failed);
    }
  }
  std::rethrow_exception(bevels_failed);
}

// round_and_blend's chamfer of the blended sets (`maker`, its edges added,
// on `start`) built, its bevels replaced by the sets' cross-sections
// (`kinds`) and the G2 corners patched.
ShapePtr bevelled_and_blended(const std::string& feature, const Shape& start, BRepFilletAPI_MakeChamfer& maker,
                              const std::vector<FilletSet>& sets, const std::map<std::string, int>& set_of_edge,
                              const std::map<std::string, detail::BlendSection>& kinds, double scale,
                              const std::vector<detail::G2Corner>& corners) {
  detail::build(maker);
  if (!maker.IsDone()) {
    throw std::runtime_error("fillet failed; the distances may be too large for the edges");
  }
  // (As round_edges': a bevel built away from its edges, mitcad#1953.)
  const std::string beyond = took_face_beyond_reach(maker, start, "fillet", [&](int, const TopoDS_Edge& edge) {
    const auto name = start.name_of_edge(edge);
    const auto found = name ? set_of_edge.find(*name) : set_of_edge.end();
    if (found == set_of_edge.end()) {
      return 0.0;
    }
    const FilletSet& set = sets[static_cast<std::size_t>(found->second)];
    if (set.size == FilletSize::Asymmetric) {
      return std::max(set.radius, set.radius2) * scale;
    }
    try {
      OCC_CATCH_SIGNALS
      return contact_distance(start, start.edge_index(edge), set) * scale;
    } catch (const Standard_Failure&) {
      return 0.0;
    } catch (const std::exception&) {
      return 0.0;
    }
  });
  if (!beyond.empty()) {
    throw std::runtime_error("fillet failed; " + beyond);
  }
  const ShapePtr chamfered = name_result(maker, feature, "fillet", start);
  const ShapePtr smooth = detail::blend_bevels(feature, start, *chamfered, kinds);
  return corners.empty() ? smooth : detail::g2_corner_patches(feature, *smooth, corners);
}

// A dressup built as rings gets a note only where its result is faulty
// (mitcad#1327: how it was built is no warning): the ring's check
// (dressup_check.hpp's ring_check), with its places.
void note_ring_faults(Shape& result, const Shape& body, const std::string& feature, const char* role,
                      const std::vector<detail::RingEdge>& rings) {
  double size = 0.0;
  for (const detail::RingEdge& ring : rings) {
    size = std::max({size, ring.radius, ring.distance, ring.distance2});
  }
  detail::DressupFinding found = detail::ring_check(body, result, feature, role, size);
  if (!found.empty()) {
    result.add_note(std::move(found.text), std::move(found.places));
  }
}

// The fillet as rings about whole circles (ring_dressup.hpp), for constant
// radius and chord length sets; null when it cannot be built so.
ShapePtr ring_fillet(const std::string& feature, const Shape& body, const std::vector<FilletSet>& sets,
                     const std::vector<int>& owner) {
  std::vector<detail::RingEdge> rings;
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    const int s = owner[static_cast<std::size_t>(edge)];
    if (s < 0) {
      continue;
    }
    const FilletSet& set = sets[static_cast<std::size_t>(s)];
    if (shaped(set)) {
      return nullptr;
    }
    detail::RingEdge ring;
    ring.edge = edge;
    switch (set.size) {
    case FilletSize::Constant:
    case FilletSize::FullRound: // (its radius worked out already)
      ring.radius = set.radius;
      break;
    case FilletSize::ChordLength:
      ring.radius = chord_radius(body, edge, set.chord);
      break;
    case FilletSize::Variable:
    case FilletSize::Asymmetric:
    case FilletSize::Spline:
      return nullptr;
    }
    rings.push_back(ring);
  }
  ShapePtr result = detail::ring_dressup(feature, "fillet", body, rings);
  if (result) {
    note_ring_faults(*result, body, feature, "fillet", rings);
  }
  return result;
}

// The fillet's roundings as mitred sweeps (mitred_dressup.hpp): roundings
// of constant radius that take a face away, round a loop of edges; null
// when they are not such roundings or cannot be built so.
ShapePtr mitred_roundings(const std::string& feature, const Shape& body, const std::vector<FilletSet>& sets,
                          const std::vector<int>& owner) {
  std::vector<detail::MitredEdge> edges;
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    const int s = owner[static_cast<std::size_t>(edge)];
    if (s < 0) {
      continue;
    }
    const FilletSet& set = sets[static_cast<std::size_t>(s)];
    if (shaped(set) || set.size != FilletSize::Constant) {
      return nullptr;
    }
    edges.push_back({edge, set.radius});
  }
  return detail::mitred_fillet(feature, body, edges);
}

// The fillet's roundings as valleys of tubes run on through their nodes
// (node_dressup.hpp): roundings of constant radius of concave edges between
// tubes of one radius, meeting at nodes whose facets are narrower than the
// radius; null when they are not such roundings or cannot be built so. A
// weighted tangent set's valleys take its conic (mitcad#5074).
ShapePtr node_roundings(const std::string& feature, const Shape& body, const std::vector<FilletSet>& sets,
                        const std::vector<int>& owner) {
  std::vector<detail::NodeEdge> edges;
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    const int s = owner[static_cast<std::size_t>(edge)];
    if (s < 0) {
      continue;
    }
    const FilletSet& set = sets[static_cast<std::size_t>(s)];
    if (set.curvature || set.size != FilletSize::Constant) {
      return nullptr;
    }
    edges.push_back({edge, set.radius, weighted(set) ? set.weight : 1.0});
  }
  return detail::node_fillet(feature, body, edges);
}

// Runs `dressup` (OCCT's fillet at its exact size); where the geometry
// kernel fails (not for invalid arguments), the roundings are built as
// mitred sweeps if they are roundings that take a face away round a loop of
// edges, whose corners OCCT cannot join (mitcad#1118), or as valleys of
// tubes run on through their nodes, whose facets' corners OCCT cannot
// build (mitcad#1205), else the kernel's error stands.
template <class Dressup>
ShapePtr or_mitred(const std::string& feature, const Shape& body, const std::vector<FilletSet>& sets,
                   const std::vector<int>& owner, Dressup&& dressup) {
  std::exception_ptr first;
  try {
    OCC_CATCH_SIGNALS
    return dressup();
  } catch (const std::invalid_argument&) {
    throw;
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    first = std::current_exception();
  }
  ShapePtr mitred;
  try {
    OCC_CATCH_SIGNALS
    mitred = mitred_roundings(feature, *detail::working_copy(body), sets, owner);
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    mitred = nullptr;
  }
  if (mitred) {
    return mitred;
  }
  ShapePtr node;
  try {
    OCC_CATCH_SIGNALS
    node = node_roundings(feature, *detail::working_copy(body), sets, owner);
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    node = nullptr;
  }
  if (node) {
    return node;
  }
  std::rethrow_exception(first);
}

// The chamfer as rings about whole circles; null when it cannot be built so.
ShapePtr ring_chamfer(const std::string& feature, const Shape& body, const std::vector<ChamferSet>& sets,
                      const std::vector<int>& owner) {
  std::vector<detail::RingEdge> rings;
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    const int s = owner[static_cast<std::size_t>(edge)];
    if (s < 0) {
      continue;
    }
    const ChamferSpec& spec = sets[static_cast<std::size_t>(s)].spec;
    detail::RingEdge ring;
    ring.edge = edge;
    ring.fillet = false;
    ring.distance = spec.distance;
    ring.distance2 = spec.distance;
    if (spec.type != ChamferType::EqualDistance) {
      ring.face = measured_face(body, edge, spec.reference_face, spec.flip);
      if (spec.type == ChamferType::TwoDistances) {
        ring.distance2 = spec.distance2;
      } else {
        ring.angle = spec.angle;
      }
    }
    rings.push_back(ring);
  }
  ShapePtr result = detail::ring_dressup(feature, "chamfer", body, rings);
  if (result) {
    note_ring_faults(*result, body, feature, "chamfer", rings);
  }
  return result;
}

// Runs a dressup; when the geometry kernel fails to build it (not for
// invalid arguments), `rings` builds it as rings on a copy of the input
// if it can, else the kernel's error stands.
template <class Dressup, class Rings>
ShapePtr or_rings(const char* operation, const Shape& input, Dressup&& dressup, Rings&& rings) {
  try {
    return detail::run(operation, dressup);
  } catch (const std::invalid_argument&) {
    throw;
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error&) {
    ShapePtr ringed;
    try {
      ringed = detail::run(operation, [&] { return rings(*detail::working_copy(input)); });
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception&) {
      ringed = nullptr;
    }
    if (ringed) {
      return ringed;
    }
    throw;
  }
}

const char* corner_name(ChamferCorner corner) {
  switch (corner) {
  case ChamferCorner::Chamfer:
    return "chamfer";
  case ChamferCorner::Miter:
    return "miter";
  case ChamferCorner::Blend:
    return "blend";
  }
  return "chamfer";
}

// The chamfer of the edges the sets own at their sizes times `scale`, with
// the corner type's treatment.
ShapePtr bevel(const std::string& feature, const Shape& body, const std::vector<ChamferSet>& sets,
               const std::vector<int>& owner, ChamferCorner corner, double scale) {
  const TryTime time(feature, std::string("bevel, ") + corner_name(corner) + " corners, " + selected_count(owner) +
                                  (scale != 1.0 ? ", scaled" : ""));
  BRepFilletAPI_MakeChamfer maker(body.occt());
  // As the fillets' (round_edges): OCCT's contours stop where their edges
  // turn, unless the next edge is selected too, and a chamfer of exactly
  // the selected edges ends there, its analytic blend running on past the
  // vertex cut by the face beyond the crease (port patches 0180, 0531).
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    if (owner[static_cast<std::size_t>(edge)] >= 0) {
      selected.Add(body.edge(edge));
    }
  }
  maker.StopChainsAtTurns(selected);
  // With the kernel's own ends (mitcad#3780, as the fillets', mitcad#2972):
  // the contours also stop at the ends of the edges of sets without a
  // tangent chain where the next edge is not selected, though it continues
  // them smoothly (port patch 3780; a notch's edge on a top whose rim is
  // rounded, running on down the notch's wall beside the rounding).
  if (t_kernel_ends) {
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> ends;
    for (int edge = 0; edge < body.edge_count(); ++edge) {
      const int s = owner[static_cast<std::size_t>(edge)];
      if (s >= 0 && !sets[static_cast<std::size_t>(s)].tangent_chain) {
        ends.Add(body.edge(edge));
      }
    }
    maker.StopChainsAtEndsOf(ends);
  }
  // An edge whose faces meet tangentially (the edge between a rounding and
  // the face it runs into) is chamfered too: the bevel joins the points at
  // its distances on either face, over the rounding or past it onto the
  // face beyond (port patch 3038, mitcad#3038). OCCT took no such edge:
  // "There are no suitable edges for chamfer or fillet".
  maker.SetTangentEdges(true);
  add_chamfers(maker, body, sets, owner, scale);
  const std::vector<int> contour_sets = check_contours(maker, body, sets, owner);
  // (Found for every corner type: whether the chamfer met a corner its
  // corner type shapes, t_corner_shaped, mitcad#4875.)
  const std::vector<TopoDS_Shape> found = corner_vertices(maker);
  t_corner_shaped = t_corner_shaped || !found.empty();
  const std::vector<TopoDS_Shape> corners = corner == ChamferCorner::Chamfer ? std::vector<TopoDS_Shape>() : found;
  if (corner == ChamferCorner::Miter && !corners.empty()) {
    return miter(feature, body, sets, owner, maker, corners, scale);
  }
  // Blend corners: OCCT's corner faces set back by a multiple of the
  // largest distance that meets there, or as asked there (mitcad#3952), a
  // patch in their place.
  const std::vector<detail::Setback> setbacks =
      blend_setbacks(maker, body, sets, contour_sets, corners, scale, false);
  detail::build(maker);
  if (!maker.IsDone()) {
    throw std::runtime_error("chamfer failed; " + chamfer_failure(maker, body));
  }
  // (As the fillet's: a bevel built away from its edges, mitcad#1953.)
  const std::string beyond = took_face_beyond_reach(maker, body, "chamfer", [&](int ic, const TopoDS_Edge&) {
    const std::size_t c = static_cast<std::size_t>(ic - 1);
    const int s = c < contour_sets.size() ? contour_sets[c] : -1;
    return (s < 0 ? largest_size(sets) : largest_distance(sets[static_cast<std::size_t>(s)].spec)) * scale;
  });
  if (!beyond.empty()) {
    throw std::runtime_error("chamfer failed; " + beyond);
  }
  ShapePtr result = join_at_turn_stops(name_result(maker, feature, "chamfer", body), maker.ChainTurnStops());
  result = join_at_turn_stops(result, piece_vertices(*result, body), true);
  if (!setbacks.empty()) {
    return detail::setback_corners(feature, "chamfer", body, *result, setbacks, false);
  }
  if (corner != ChamferCorner::Chamfer) {
    result->add_note(std::string("the ") + corner_name(corner) +
                     " corner type shapes nothing here: no three bevelled edges meet at a vertex");
  }
  return result;
}

// A body with the pieces of its edges merged, with the edge sets carried to
// the merged edges: OCCT's ShapeUpgrade_UnifySameDomain on edges only joins
// the edges between the same two faces that continue each other smoothly
// at a vertex no other edge meets (a circle cut into two arcs, a line into
// pieces). The faces stay as they are. OCCT's dressups fail on some chains
// of such pieces (a whole circle in two arcs, mitcad#107) and build the
// merged edge. `names`: per merged edge, the names of the selected pieces
// in it.
struct MergedEdges {
  ShapePtr body;
  std::vector<int> owner;
  std::map<int, std::vector<std::string>> names;
};

// Whether faces `a` and `b` lie on one surface: points inside `b` lie on
// `a`'s surface (within the confusion tolerance) and their normals agree
// there.
bool on_one_surface(const TopoDS_Face& a, const TopoDS_Face& b) {
  const occ::handle<Geom_Surface> sa = BRep_Tool::Surface(a);
  if (sa.IsNull()) {
    return false;
  }
  const BRepAdaptor_Surface sb(b);
  if (sb.GetType() != BRepAdaptor_Surface(a).GetType()) {
    return false;
  }
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(b, u0, u1, v0, v1);
  for (const double fu : {0.25, 0.5, 0.75}) {
    for (const double fv : {0.25, 0.5, 0.75}) {
      gp_Pnt p;
      gp_Vec du, dv;
      sb.D1(u0 + (u1 - u0) * fu, v0 + (v1 - v0) * fv, p, du, dv);
      GeomAPI_ProjectPointOnSurf on(p, sa);
      if (on.NbPoints() == 0 || on.LowerDistance() > Precision::Confusion()) {
        return false;
      }
      double u = 0.0, v = 0.0;
      on.LowerDistanceParameters(u, v);
      gp_Pnt q;
      gp_Vec da, db;
      sa->D1(u, v, q, da, db);
      gp_Vec nb = du.Crossed(dv), na = da.Crossed(db);
      if (nb.Magnitude() <= gp::Resolution() || na.Magnitude() <= gp::Resolution()) {
        continue;
      }
      if (b.Orientation() == TopAbs_REVERSED) {
        nb.Reverse();
      }
      if (a.Orientation() == TopAbs_REVERSED) {
        na.Reverse();
      }
      if (na.Angle(nb) > 1.0e-3) {
        return false;
      }
    }
  }
  return true;
}

// None when no selected edge merges with another, a merged edge holds
// pieces of two sets, or it holds a piece no set selects where its set does
// not follow tangent chains. With `faces`, the faces of one surface that
// meet along an edge at a vertex of the selected edges are joined as well
// (the edges between such faces elsewhere stay): none where there are no
// such faces.
template <class Set>
std::optional<MergedEdges> merge_edge_pieces(const Shape& body, const std::vector<Set>& sets,
                                             const std::vector<int>& owner, bool faces = false) {
  // First a quick look for a selected edge with an end where only one
  // other edge, between the same two faces, meets it.
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_of;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_of);
  // The faces of every edge mapped once (faces_at_edge maps the whole body
  // for each edge: seconds per rounding of many edges on a large body).
  const detail::EdgeFaces edge_faces(body);
  // With `faces`: the edges, not selected themselves, along which a face at
  // a selected edge's vertex meets another face of its surface.
  ShapeMap joins;
  if (faces) {
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
    TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_FACE, faces_of);
    ShapeMap seen;
    for (int e = 0; e < body.edge_count(); ++e) {
      if (owner[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      for (const TopoDS_Shape& vertex : {TopExp::FirstVertex(body.edge(e)), TopExp::LastVertex(body.edge(e))}) {
        const int index = faces_of.FindIndex(vertex);
        if (index == 0) {
          continue;
        }
        for (const TopoDS_Shape& face : faces_of(index)) {
          if (seen.Contains(face)) {
            continue;
          }
          seen.Add(face);
          for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
            const int o = body.edge_index(ex.Current());
            if (o < 0 || owner[static_cast<std::size_t>(o)] >= 0 || joins.Contains(ex.Current()) ||
                BRep_Tool::Degenerated(TopoDS::Edge(ex.Current()))) {
              continue;
            }
            const std::vector<int> two = edge_faces.at(o);
            if (two.size() == 2 && two[0] != two[1] && on_one_surface(body.face(two[0]), body.face(two[1])) &&
                on_one_surface(body.face(two[1]), body.face(two[0]))) {
              joins.Add(ex.Current());
            }
          }
        }
      }
    }
  }
  if (faces && joins.IsEmpty()) {
    return std::nullopt;
  }
  bool pieces_meet = faces;
  for (int e = 0; e < body.edge_count() && !pieces_meet; ++e) {
    if (owner[static_cast<std::size_t>(e)] < 0) {
      continue;
    }
    const auto faces_of = [&](int edge) {
      std::vector<int> sorted = edge_faces.at(edge);
      std::sort(sorted.begin(), sorted.end());
      return sorted;
    };
    const std::vector<int> own = faces_of(e);
    for (const TopoDS_Shape& vertex : {TopExp::FirstVertex(body.edge(e)), TopExp::LastVertex(body.edge(e))}) {
      const int index = edges_of.FindIndex(vertex);
      if (index == 0 || edges_of(index).Extent() != 2) {
        continue;
      }
      for (const TopoDS_Shape& other : edges_of(index)) {
        const int o = body.edge_index(other);
        pieces_meet = pieces_meet || (o >= 0 && o != e && faces_of(o) == own);
      }
    }
  }
  if (!pieces_meet) {
    return std::nullopt;
  }
  ShapeUpgrade_UnifySameDomain unify(body.occt(), true, faces, false);
  if (faces) {
    // (Only the faces along the joins: every other edge keeps its faces apart.)
    for (int e = 0; e < body.edge_count(); ++e) {
      if (!joins.Contains(body.edge(e))) {
        unify.KeepShape(body.edge(e));
      }
    }
  }
  unify.Build();
  const occ::handle<BRepTools_History>& history = unify.History();
  // The merged edge of each edge of the body (-1 for none).
  bool merges = false;
  MergedEdges merged;
  detail::FaceNamer namer(unify.Shape());
  namer.carry(*history, body);
  namer.finish();
  merged.body = namer.shape();
  const Shape& m = *merged.body;
  std::vector<int> image(static_cast<std::size_t>(body.edge_count()), -1);
  std::vector<int> pieces(static_cast<std::size_t>(m.edge_count()), 0);
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Shape& edge = body.edge(e);
    if (history->IsRemoved(edge)) {
      continue;
    }
    const NCollection_List<TopoDS_Shape>& modified = history->Modified(edge);
    const int i = m.edge_index(modified.IsEmpty() ? edge : modified.First());
    if (i < 0 || modified.Extent() > 1) {
      return std::nullopt;
    }
    image[static_cast<std::size_t>(e)] = i;
    ++pieces[static_cast<std::size_t>(i)];
  }
  merged.owner.assign(static_cast<std::size_t>(m.edge_count()), -1);
  std::vector<char> unselected(static_cast<std::size_t>(m.edge_count()), 0);
  for (int e = 0; e < body.edge_count(); ++e) {
    const int i = image[static_cast<std::size_t>(e)];
    const int s = owner[static_cast<std::size_t>(e)];
    if (i < 0) {
      if (s >= 0) {
        return std::nullopt; // a selected edge gone
      }
      continue;
    }
    if (s < 0) {
      unselected[static_cast<std::size_t>(i)] = 1;
      continue;
    }
    int& own = merged.owner[static_cast<std::size_t>(i)];
    if (own >= 0 && own != s) {
      return std::nullopt;
    }
    own = s;
    merges = merges || pieces[static_cast<std::size_t>(i)] > 1;
    if (!body.edge_name(e).empty()) {
      merged.names[i].push_back(body.edge_name(e));
    }
  }
  for (int i = 0; i < m.edge_count(); ++i) {
    const int s = merged.owner[static_cast<std::size_t>(i)];
    if (s >= 0 && unselected[static_cast<std::size_t>(i)] != 0 &&
        !sets[static_cast<std::size_t>(s)].tangent_chain) {
      return std::nullopt;
    }
  }
  if (faces) {
    merges = m.face_count() < body.face_count();
  }
  if (!merges) {
    return std::nullopt;
  }
  return merged;
}

// The import's geometric tolerance (mitcad#224): stored bodies of imported
// designs hold faces narrower than this between two others (a band of
// 0.5 micrometres between two chamfers that meet in the design), which the
// files' own roundings treat as the one edge it is within the tolerance.
constexpr double kStripWidth = 0.01;

// The length of an edge's curve.
double edge_length(const TopoDS_Edge& edge) {
  if (BRep_Tool::Degenerated(edge)) {
    return 0.0;
  }
  GProp_GProps props;
  BRepGProp::LinearProperties(edge, props);
  return props.Mass();
}

// Whether every point of edge `a` lies within `width` of edge `b` (sampled).
bool within_of(const TopoDS_Edge& a, const TopoDS_Edge& b, double width) {
  const BRepAdaptor_Curve curve(a);
  constexpr int kSamples = 8;
  for (int i = 0; i <= kSamples; ++i) {
    const double t = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / kSamples;
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(curve.Value(t)).Vertex(), b);
    if (!distance.IsDone() || distance.Value() > width) {
      return false;
    }
  }
  return true;
}

// A face that is a strip narrower than kStripWidth: four edges, two opposite
// short ones (each at most that long, joining the long ones' ends) and two
// long ones within that width of each other all along. `ends`: the short
// edges; `sides`: the long ones.
struct Strip {
  TopoDS_Face face;
  std::array<TopoDS_Edge, 2> ends;
  std::array<TopoDS_Edge, 2> sides;
};

std::optional<Strip> as_strip(const TopoDS_Face& face) {
  std::vector<TopoDS_Edge> ends, sides;
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
    if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face)) {
      return std::nullopt;
    }
    (edge_length(edge) <= kStripWidth ? ends : sides).push_back(edge);
  }
  if (ends.size() != 2 || sides.size() != 2) {
    return std::nullopt;
  }
  // Each end joins a vertex of one side to a vertex of the other.
  for (const TopoDS_Edge& end : ends) {
    TopoDS_Vertex a, b;
    TopExp::Vertices(end, a, b);
    const auto on = [](const TopoDS_Vertex& v, const TopoDS_Edge& e) {
      return v.IsSame(TopExp::FirstVertex(e)) || v.IsSame(TopExp::LastVertex(e));
    };
    if (a.IsSame(b) || !((on(a, sides[0]) && on(b, sides[1])) || (on(a, sides[1]) && on(b, sides[0])))) {
      return std::nullopt;
    }
  }
  if (!within_of(sides[0], sides[1], kStripWidth) || !within_of(sides[1], sides[0], kStripWidth)) {
    return std::nullopt;
  }
  return Strip{face, {ends[0], ends[1]}, {sides[0], sides[1]}};
}

// The edge a strip stands for: where the surfaces of the faces beyond its
// two sides meet, from the end at one of its ends to the other, with curves
// on both faces. None where they do not meet within the strip's width of
// it (a step between parallel faces is no crease) or the ends do not lie
// on the meeting curve within that width.
std::optional<TopoDS_Edge> crease_of(
    const Strip& strip,
    const NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>&
        faces_of) {
  std::array<TopoDS_Face, 2> beyond;
  for (int i = 0; i < 2; ++i) {
    for (const TopoDS_Shape& f : faces_of.FindFromKey(strip.sides[static_cast<std::size_t>(i)])) {
      if (!f.IsSame(strip.face)) {
        beyond[static_cast<std::size_t>(i)] = TopoDS::Face(f);
      }
    }
    if (beyond[static_cast<std::size_t>(i)].IsNull()) {
      return std::nullopt;
    }
  }
  if (beyond[0].IsSame(beyond[1])) {
    return std::nullopt;
  }
  // The middles of the ends and of the first side.
  std::array<gp_Pnt, 2> ends;
  for (int k = 0; k < 2; ++k) {
    TopoDS_Vertex a, b;
    TopExp::Vertices(strip.ends[static_cast<std::size_t>(k)], a, b);
    ends[static_cast<std::size_t>(k)] = gp_Pnt(0.5 * (BRep_Tool::Pnt(a).XYZ() + BRep_Tool::Pnt(b).XYZ()));
  }
  const BRepAdaptor_Curve side(strip.sides[0]);
  const gp_Pnt middle = side.Value(0.5 * (side.FirstParameter() + side.LastParameter()));
  GeomAPI_IntSS meeting(BRep_Tool::Surface(beyond[0]), BRep_Tool::Surface(beyond[1]), Precision::Confusion());
  if (!meeting.IsDone()) {
    return std::nullopt;
  }
  occ::handle<Geom_Curve> curve;
  double nearest = kStripWidth;
  for (int i = 1; i <= meeting.NbLines(); ++i) {
    GeomAPI_ProjectPointOnCurve on(middle, meeting.Line(i));
    if (on.NbPoints() > 0 && on.LowerDistance() <= nearest) {
      nearest = on.LowerDistance();
      curve = meeting.Line(i);
    }
  }
  if (curve.IsNull()) {
    return std::nullopt;
  }
  const auto parameter = [&](const gp_Pnt& p, double& t) {
    GeomAPI_ProjectPointOnCurve on(p, curve);
    if (on.NbPoints() == 0 || on.LowerDistance() > kStripWidth) {
      return false;
    }
    t = on.LowerDistanceParameter();
    return true;
  };
  double t0 = 0.0, t1 = 0.0, tm = 0.0;
  if (!parameter(ends[0], t0) || !parameter(ends[1], t1) || !parameter(middle, tm)) {
    return std::nullopt;
  }
  if (curve->IsPeriodic()) {
    // The way from the first end through the middle to the second.
    const double period = curve->Period();
    t1 = t0 + ElCLib::InPeriod(t1 - t0, 0.0, period);
    tm = t0 + ElCLib::InPeriod(tm - t0, 0.0, period);
    if (tm > t1) {
      t1 -= period;
    }
  }
  if (std::abs(t1 - t0) < Precision::PConfusion()) {
    return std::nullopt;
  }
  const double lo = std::min(t0, t1), hi = std::max(t0, t1);
  BRepBuilderAPI_MakeEdge make(curve, lo, hi);
  if (!make.IsDone()) {
    return std::nullopt;
  }
  TopoDS_Edge crease = make.Edge();
  ShapeFix_Edge fix;
  for (const TopoDS_Face& face : beyond) {
    fix.FixAddPCurve(crease, face, false, Precision::Confusion());
    double first = 0.0, last = 0.0;
    if (BRep_Tool::CurveOnSurface(crease, face, first, last).IsNull()) {
      return std::nullopt;
    }
  }
  fix.FixSameParameter(crease);
  return crease;
}

// A body with the strips at the selected edges' vertices collapsed into
// edges, within the import's tolerance (mitcad#299): the faces beyond a
// strip's two sides are made to meet in the crease the strip stands for
// (where their surfaces meet), the strip's sides replaced by it, the
// vertices of each end merged into the crease's vertex there and the ends
// and the strip removed, so that the edges that ended at the two vertices
// of an end meet at one, as in the design. The edge sets are carried to the
// edges' images. None when no strip touches a selected edge, a strip's
// edge is selected, or a strip stands for no crease.
std::optional<MergedEdges> collapse_strips(const Shape& body, const std::vector<int>& owner) {
  ShapeMap vertices;
  ShapeMap selected;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (owner[static_cast<std::size_t>(e)] >= 0) {
      TopExp::MapShapes(body.edge(e), TopAbs_VERTEX, vertices);
      selected.Add(body.edge(e));
    }
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<Strip> strips;
  ShapeMap taken; // edges of the strips found so far
  for (int f = 0; f < body.face_count(); ++f) {
    const TopoDS_Face& face = body.face(f);
    bool touches = false;
    for (TopExp_Explorer ex(face, TopAbs_VERTEX); ex.More() && !touches; ex.Next()) {
      touches = vertices.Contains(ex.Current());
    }
    if (!touches) {
      continue;
    }
    std::optional<Strip> strip = as_strip(face);
    if (!strip) {
      continue;
    }
    bool free = true;
    for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More() && free; ex.Next()) {
      const int found = faces_of.FindIndex(ex.Current());
      free = !selected.Contains(ex.Current()) && !taken.Contains(ex.Current()) && found != 0 &&
             faces_of(found).Extent() == 2;
    }
    if (!free) {
      return std::nullopt;
    }
    TopExp::MapShapes(face, TopAbs_EDGE, taken);
    strips.push_back(*strip);
  }
  if (strips.empty()) {
    return std::nullopt;
  }
  const occ::handle<ShapeBuild_ReShape> reshape = new ShapeBuild_ReShape;
  BRep_Builder builder;
  for (const Strip& strip : strips) {
    const std::optional<TopoDS_Edge> crease = crease_of(strip, faces_of);
    if (!crease) {
      return std::nullopt;
    }
    // The crease's vertices take the places of the ends' vertices, the
    // crease those of the sides.
    const TopoDS_Vertex start = TopExp::FirstVertex(*crease);
    const TopoDS_Vertex finish = TopExp::LastVertex(*crease);
    const gp_Pnt at_start = BRep_Tool::Pnt(start);
    for (const TopoDS_Edge& end : strip.ends) {
      TopoDS_Vertex a, b;
      TopExp::Vertices(end, a, b);
      const double to_start = BRep_Tool::Pnt(a).Distance(at_start) + BRep_Tool::Pnt(b).Distance(at_start);
      const double to_finish = BRep_Tool::Pnt(a).Distance(BRep_Tool::Pnt(finish)) +
                               BRep_Tool::Pnt(b).Distance(BRep_Tool::Pnt(finish));
      const TopoDS_Vertex& image = to_start < to_finish ? start : finish;
      for (const TopoDS_Vertex& v : {a, b}) {
        builder.UpdateVertex(image, std::max(BRep_Tool::Tolerance(image),
                                             BRep_Tool::Pnt(v).Distance(BRep_Tool::Pnt(image)) +
                                                 BRep_Tool::Tolerance(v) + Precision::Confusion()));
        reshape->Replace(v, image.Oriented(v.Orientation()));
      }
      reshape->Remove(end);
    }
    for (const TopoDS_Edge& side : strip.sides) {
      // The side runs as the crease where its first vertex is nearer the
      // crease's start.
      const gp_Pnt first = BRep_Tool::Pnt(TopExp::FirstVertex(side));
      const bool along = first.Distance(at_start) < first.Distance(BRep_Tool::Pnt(finish));
      reshape->Replace(side, crease->Oriented(along ? side.Orientation() : TopAbs::Reverse(side.Orientation())));
    }
    reshape->Remove(strip.face);
  }
  // Shape healing puts the creases' curves on the faces' periodic surfaces
  // in the periods of the faces' other edges (in place: the body is a copy
  // whose p-curves are the input's, detail::own_pcurves).
  ShapeFix_Shape fixer;
  const occ::handle<ShapeBuild_ReShape> fixes = new ShapeBuild_ReShape;
  fixer.SetContext(fixes);
  const TopoDS_Shape reshaped = reshape->Apply(body.occt());
  detail::own_pcurves(reshaped);
  fixer.Init(reshaped);
  fixer.Perform();
  const TopoDS_Shape collapsed = fixer.Shape();
  if (!BRepCheck_Analyzer(collapsed).IsValid()) {
    return std::nullopt;
  }
  const occ::handle<BRepTools_History> history = reshape->History();
  history->Merge(fixes->History());
  MergedEdges merged;
  detail::FaceNamer namer(collapsed);
  namer.carry(*history, body);
  namer.finish();
  merged.body = namer.shape();
  const Shape& m = *merged.body;
  merged.owner.assign(static_cast<std::size_t>(m.edge_count()), -1);
  for (int e = 0; e < body.edge_count(); ++e) {
    const int s = owner[static_cast<std::size_t>(e)];
    if (s < 0) {
      continue;
    }
    const TopoDS_Shape& edge = body.edge(e);
    const NCollection_List<TopoDS_Shape>& modified = history->Modified(edge);
    const int i = history->IsRemoved(edge) || modified.Extent() > 1
                      ? -1
                      : m.edge_index(modified.IsEmpty() ? edge : modified.First());
    if (i < 0) {
      return std::nullopt; // a selected edge gone
    }
    merged.owner[static_cast<std::size_t>(i)] = s;
  }
  return merged;
}

// (mitcad#5695) A body with the faces beside the selected edges that are no
// wider than the import's tolerance (kStripWidth) taken out, the faces
// around each sewn into the edges the face stands for (narrow_faces.hpp, as
// the import takes out its slivers): a body joined of a sphere, a loft and
// a slanted cylinder of nearly the same size, where the cylinder's section
// in the loft's flat end runs within 5 micrometres of the end's outline
// and the sphere's within 2, kept two pieces of that end, each 1.2 to 1.5
// long and at most 0.008 wide, beside the edges where the cylinder meets
// the loft: a lens between the cylinder's edge and the outline, and one
// with a third edge of the sphere's. The rounding along the cylinder's
// edge rolled on such a piece, far narrower than itself, and the geometry
// kernel's walk failed there. Within the tolerance the piece is the edge
// where the cylinder meets the loft (and the sphere the loft): sewn, the
// selected edge on its side is that edge, and the rounding runs between the
// cylinder and the loft. A narrow face is one whose every edge another face
// shares and whose edges all lie within kStripWidth of each other along
// their lengths (detail::band_width), with a selected edge among its own.
// Each selected edge is carried to the edge of the new body it runs along
// (its ends and middle on it, runs_along), the names of the selected edges
// kept for the faces made from those edges (`names`, with_piece_names).
// None where no such face is found, the new body is no valid solid, or a
// selected edge runs along no single edge of it.
std::optional<MergedEdges> sew_narrow_faces(const Shape& body, const std::vector<int>& owner) {
  ShapeMap selected;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (owner[static_cast<std::size_t>(e)] >= 0) {
      selected.Add(body.edge(e));
    }
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  ShapeMap narrow;
  for (int f = 0; f < body.face_count(); ++f) {
    const TopoDS_Face& face = body.face(f);
    bool beside = false;
    bool shared = true;
    for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More() && shared; ex.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
      const int found = faces_of.FindIndex(edge);
      shared = !BRep_Tool::Degenerated(edge) && found != 0 && faces_of(found).Extent() == 2;
      beside = beside || selected.Contains(edge);
    }
    if (beside && shared && detail::band_width(face, kStripWidth)) {
      narrow.Add(face);
    }
  }
  if (narrow.IsEmpty()) {
    return std::nullopt;
  }
  int taken = 0;
  const ShapePtr sewn = detail::without_narrow_faces(body, narrow, ShapeMap(), kStripWidth, taken, std::string());
  if (!sewn || taken == 0 || !detail::is_valid(sewn->occt())) {
    return std::nullopt;
  }
  MergedEdges merged;
  merged.body = sewn;
  merged.owner.assign(static_cast<std::size_t>(sewn->edge_count()), -1);
  for (int e = 0; e < body.edge_count(); ++e) {
    const int s = owner[static_cast<std::size_t>(e)];
    if (s < 0) {
      continue;
    }
    int image = -1;
    for (int i = 0; i < sewn->edge_count(); ++i) {
      if (runs_along(body.edge(e), sewn->edge(i))) {
        if (image >= 0) {
          return std::nullopt; // along two edges of the new body
        }
        image = i;
      }
    }
    if (image < 0) {
      return std::nullopt;
    }
    int& own = merged.owner[static_cast<std::size_t>(image)];
    if (own >= 0 && own != s) {
      return std::nullopt;
    }
    own = s;
    if (!body.edge_name(e).empty()) {
      merged.names[image].push_back(body.edge_name(e));
    }
  }
  return merged;
}

// How far an edge's curve is from spreading its parameter evenly over its
// length: the share of its length up to the middle of its parameter range
// (a half for a line or an arc).
double middle_share(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  const double whole = GCPnts_AbscissaPoint::Length(curve, first, last);
  if (!(whole > Precision::Confusion())) {
    return 0.5;
  }
  return GCPnts_AbscissaPoint::Length(curve, first, 0.5 * (first + last)) / whole;
}

// An edge whose middle_share is this near either end is a skewed one.
constexpr double kSkewedShare = 0.02;

// A body with its chains turned (mitcad#5706): every selected edge (not a
// seam) rebuilt on its curve run the other way, the faces using it in the
// opposite orientation, so the same geometry. OCCT starts a contour's spine
// at the first vertex of the edge that adds it, and from that end its blend
// can stop where it runs from the other: a rib's chain round a hub stopped
// from its hub end on both sides of a plane of symmetry and built from its
// far end, and on one side every edge of the chain ran from the hub end.
// Skewed edges of the selected edges' faces are also rebuilt with even
// parameters: each curve approximated with its parameter running along its
// length (Approx_CurvilinearParameter, within 1e-7 of it) between the
// edge's own vertices (that chain's first edge, 1.2 long, had the first half
// of its parameters on 0.0005 of it). Their curves on the faces are
// projected again (only with `even`; without it only the selected edges are
// rebuilt). The edge sets are carried to the edges' images. None when no
// selected edge can be turned, `why` then saying what stopped it (for
// MITCAD_DRESSUP_TRACE).
std::optional<MergedEdges> turned_chains(const Shape& body, const std::vector<int>& owner, bool even,
                                         std::string& why) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  ShapeMap candidates;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (owner[static_cast<std::size_t>(e)] < 0) {
      continue;
    }
    const int found = faces_of.FindIndex(body.edge(e));
    if (found == 0) {
      continue;
    }
    for (NCollection_List<TopoDS_Shape>::Iterator it(faces_of(found)); it.More(); it.Next()) {
      TopExp::MapShapes(it.Value(), TopAbs_EDGE, candidates);
    }
  }
  ShapeMap selected;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (owner[static_cast<std::size_t>(e)] >= 0) {
      selected.Add(body.edge(e));
    }
  }
  const occ::handle<ShapeBuild_ReShape> reshape = new ShapeBuild_ReShape;
  BRep_Builder builder;
  bool any_reversed = false;
  for (int i = 1; i <= candidates.Extent(); ++i) {
    const TopoDS_Edge edge = TopoDS::Edge(candidates(i).Oriented(TopAbs_FORWARD));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const int found = faces_of.FindIndex(edge);
    if (found == 0 || faces_of(found).Extent() != 2) {
      continue;
    }
    bool seam = false;
    for (NCollection_List<TopoDS_Shape>::Iterator it(faces_of(found)); it.More(); it.Next()) {
      seam = seam || BRep_Tool::IsClosed(edge, TopoDS::Face(it.Value()));
    }
    const double share = seam || !even ? 0.5 : middle_share(edge);
    const bool skewed = share <= kSkewedShare || share >= 1.0 - kSkewedShare;
    const bool turned = !seam && selected.Contains(edge);
    if (!skewed && !turned) {
      continue;
    }
    TopoDS_Vertex first, last;
    TopExp::Vertices(edge, first, last);
    if (first.IsNull() || last.IsNull()) {
      why = "an edge without both vertices";
      return std::nullopt;
    }
    occ::handle<Geom_Curve> along;
    double from_parameter = 0.0, to_parameter = 0.0;
    double error = 0.0;
    if (skewed) {
      const occ::handle<BRepAdaptor_Curve> curve = new BRepAdaptor_Curve(edge);
      Approx_CurvilinearParameter evening(curve, 1.0e-7, GeomAbs_C2, 14, 50);
      if (!evening.IsDone() || !evening.HasResult()) {
        why = "a skewed edge not approximated with even parameters";
        return std::nullopt;
      }
      const occ::handle<Geom_BSplineCurve> evened = evening.Curve3d();
      along = evened;
      from_parameter = evened->FirstParameter();
      to_parameter = evened->LastParameter();
      error = evening.MaxError3d();
    } else {
      along = BRep_Tool::Curve(edge, from_parameter, to_parameter); // (a copy where it has a location)
      if (along.IsNull()) {
        why = "an edge without a 3D curve";
        return std::nullopt;
      }
    }
    if (turned) {
      const double reversed_from = along->ReversedParameter(to_parameter);
      const double reversed_to = along->ReversedParameter(from_parameter);
      along = along->Reversed();
      from_parameter = reversed_from;
      to_parameter = reversed_to;
      std::swap(first, last);
    }
    BRepBuilderAPI_MakeEdge make(along, first, last, from_parameter, to_parameter);
    if (!make.IsDone()) {
      why = "an edge not made again on its curve";
      return std::nullopt;
    }
    TopoDS_Edge rebuilt = make.Edge();
    ShapeFix_Edge fix;
    for (NCollection_List<TopoDS_Shape>::Iterator it(faces_of(found)); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Value());
      fix.FixAddPCurve(rebuilt, face, false, Precision::Confusion());
      double from = 0.0, to = 0.0;
      if (BRep_Tool::CurveOnSurface(rebuilt, face, from, to).IsNull()) {
        why = "an edge's curve not projected onto its face";
        return std::nullopt;
      }
    }
    fix.FixSameParameter(rebuilt);
    builder.UpdateEdge(rebuilt, std::max({BRep_Tool::Tolerance(rebuilt), BRep_Tool::Tolerance(edge), error}));
    // (A turned edge runs from the old one's last vertex: the faces use it
    // the other way round.)
    reshape->Replace(edge, turned ? TopoDS_Shape(rebuilt.Reversed()) : TopoDS_Shape(rebuilt));
    any_reversed = any_reversed || turned;
  }
  if (!any_reversed) {
    why = "no selected edge to turn";
    return std::nullopt;
  }
  // The body with the edges replaced as it is where that is valid; else
  // shape healing puts the new curves on the faces' periodic surfaces in
  // the periods of the faces' other edges (as collapse_strips). Healing the
  // whole body only when needed leaves the rest of it as it was.
  const TopoDS_Shape reshaped = reshape->Apply(body.occt());
  detail::own_pcurves(reshaped);
  const occ::handle<BRepTools_History> history = reshape->History();
  TopoDS_Shape made = reshaped;
  if (!BRepCheck_Analyzer(reshaped).IsValid()) {
    ShapeFix_Shape fixer;
    const occ::handle<ShapeBuild_ReShape> fixes = new ShapeBuild_ReShape;
    fixer.SetContext(fixes);
    fixer.Init(reshaped);
    fixer.Perform();
    made = fixer.Shape();
    if (!BRepCheck_Analyzer(made).IsValid()) {
      why = "the body not valid with the edges rebuilt, nor healed";
      return std::nullopt;
    }
    history->Merge(fixes->History());
  }
  MergedEdges merged;
  detail::FaceNamer namer(made);
  namer.carry(*history, body);
  namer.finish();
  merged.body = namer.shape();
  const Shape& m = *merged.body;
  if (m.face_count() != body.face_count() || m.edge_count() != body.edge_count()) {
    why = "the body with the edges rebuilt has " + std::to_string(m.face_count()) + " faces and " +
          std::to_string(m.edge_count()) + " edges, not " + std::to_string(body.face_count()) + " and " +
          std::to_string(body.edge_count());
    return std::nullopt;
  }
  merged.owner.assign(static_cast<std::size_t>(m.edge_count()), -1);
  for (int e = 0; e < body.edge_count(); ++e) {
    const int s = owner[static_cast<std::size_t>(e)];
    if (s < 0) {
      continue;
    }
    const TopoDS_Shape& edge = body.edge(e);
    const NCollection_List<TopoDS_Shape>& modified = history->Modified(edge);
    const int i = history->IsRemoved(edge) || modified.Extent() > 1
                      ? -1
                      : m.edge_index(modified.IsEmpty() ? edge : modified.First());
    if (i < 0) {
      why = "a selected edge gone";
      return std::nullopt;
    }
    merged.owner[static_cast<std::size_t>(i)] = s;
  }
  return merged;
}

// Set while a fillet runs on a body with its chains turned (from_other_ends):
// not turned again inside it.
thread_local bool t_chains_turned = false;

// `build` (the whole fillet) on the input with its chains turned
// (turned_chains, mitcad#5706), its sets naming the same edges there: the
// faces and edges keep their names. Only after every way on the input as it
// is failed, by the outermost fillet alone: the kernel's rounding from the
// other ends of the chains, of the same geometry, never a substitute shape,
// and never in place of a way that builds the input (an earlier rounding of
// the same design was built past its narrow faces, and stays so). Null where
// no selected edge can be turned, an edge's name is not one edge there, or
// the build fails; the input's error then stands. The body is turned with
// only the selected edges turned first (the body closest to the input, so the
// rounding matches its mirror image built without turning), and where that
// body cannot be made or does not build, with the skewed edges of their faces
// evened too. `trace` (a line for MITCAD_DRESSUP_TRACE)
// says how each step ended, so a check's log shows where it stopped.
template <class Set, class Build, class Trace>
ShapePtr from_other_ends(const Shape& input, const std::vector<Set>& sets, Build&& build, Trace&& trace) {
  if (t_chains_turned) {
    return nullptr;
  }
  std::vector<int> owner;
  try {
    owner = select_edges(input, sets);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception& error) {
    trace(std::string("the selection not resolved: ") + error.what());
    return nullptr;
  }
  // One form of the turned body: only the selected edges turned (`even`
  // false), or with the skewed edges of their faces evened too.
  const auto on_form = [&](const bool even) -> ShapePtr {
    const std::string how = even ? "with skewed edges evened" : "only the selected edges";
    std::optional<MergedEdges> turned;
    std::string why;
    try {
      OCC_CATCH_SIGNALS
      const ShapePtr copy = detail::working_copy(input);
      turned = turned_chains(*copy, owner, even, why);
    } catch (const Cancelled&) {
      throw;
    } catch (const Standard_Failure& failure) {
      why = std::string("the kernel: ") + failure.what();
      turned.reset();
    } catch (const std::exception& error) {
      why = error.what();
      turned.reset();
    }
    if (!turned) {
      trace("the body not turned, " + how + ": " + why);
      return nullptr;
    }
    trace("the body turned, " + how);
    std::vector<Set> on_turned = sets;
    for (Set& set : on_turned) {
      set.edges.clear();
      set.faces.clear();
    }
    const Shape& body = *turned->body;
    for (int e = 0; e < body.edge_count() && e < static_cast<int>(turned->owner.size()); ++e) {
      const int set = turned->owner[static_cast<std::size_t>(e)];
      if (set < 0) {
        continue;
      }
      const std::string& name = body.edge_name(e);
      if (name.empty() || body.find_edges(name).size() != 1) {
        trace(how + ": a selected edge's name " + (name.empty() ? std::string("empty") : name) +
              " is not one edge of the turned body");
        return nullptr;
      }
      on_turned[static_cast<std::size_t>(set)].edges.push_back(name);
    }
    struct Guard {
      Guard() { t_chains_turned = true; }
      ~Guard() { t_chains_turned = false; }
      Guard(const Guard&) = delete;
      Guard& operator=(const Guard&) = delete;
    } guard;
    try {
      ShapePtr made = build(body, on_turned);
      trace(how + (made ? ": built" : ": no result"));
      return made;
    } catch (const Refused& refused) {
      trace(how + ": refused: " + refused.what());
      return nullptr; // (the input's error stands)
    } catch (const Cancelled&) {
      throw;
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const Standard_Failure& failure) {
      trace(how + ": failed in the kernel: " + failure.what());
      return nullptr;
    } catch (const std::exception& error) {
      trace(how + ": failed: " + error.what());
      return nullptr;
    }
  };
  // The body closest to the input first: only the selected edges turned;
  // their faces' skewed edges evened only where that does not build.
  for (const bool even : {false, true}) {
    if (ShapePtr made = on_form(even)) {
      return made;
    }
  }
  return nullptr;
}

// A dressup of a body with merged edges, its faces also named after the
// selected pieces: a face generated from a merged edge gets the names the
// pieces' dressup would have given it (with its own "#k" of a split face).
ShapePtr with_piece_names(const ShapePtr& result, const MergedEdges& merged, const std::string& feature,
                          const char* role) {
  std::map<std::string, std::vector<std::string>> extra;
  for (const auto& [edge, names] : merged.names) {
    const std::string& own = merged.body->edge_name(edge);
    if (own.empty()) {
      continue;
    }
    for (const std::string& name : names) {
      if (name != own) {
        extra[face_name(feature, role, own)].push_back(face_name(feature, role, name));
      }
    }
  }
  std::vector<Shape::NamedFace> faces;
  for (int f = 0; f < result->face_count(); ++f) {
    NameList names = result->face_names(f);
    for (const std::string& name : result->face_names(f)) {
      const std::size_t hash = name.rfind('#');
      const bool piece = hash != std::string::npos && name.rfind(')') < hash;
      const auto found = extra.find(piece ? name.substr(0, hash) : name);
      if (found != extra.end()) {
        for (const std::string& other : found->second) {
          names.push_back(piece ? other + name.substr(hash) : other);
        }
      }
    }
    std::sort(names.begin(), names.end());
    names.erase(std::unique(names.begin(), names.end()), names.end());
    faces.push_back({result->face(f), names});
  }
  ShapePtr named = std::make_shared<Shape>(result->occt(), faces);
  named->copy_notes(*result);
  return named;
}

// Whether an edge `owner` selects on `body` is shorter than kShortEdge and
// not one point: an edge whose two vertices overlap within their
// tolerances is one point to OCCT, no piece a rounding is walked along
// (mitcad#4507).
// Whether `edge` is shorter than kShortEdge and not one point (neither
// degenerated nor one point by detail::one_point_edge: two vertices
// overlapping within their tolerances, or one vertex at both ends whose
// tolerance holds the whole edge, mitcad#5650); false where OCCT fails on
// it.
bool short_piece(const TopoDS_Edge& edge) {
  if (BRep_Tool::Degenerated(edge)) {
    return false;
  }
  try {
    OCC_CATCH_SIGNALS
    return !detail::one_point_edge(edge) && edge_length(edge) < kShortEdge;
  } catch (const Standard_Failure&) {
    return false;
  }
}

bool short_selected_edge(const Shape& body, const std::vector<int>& owner) {
  for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    if (owner[static_cast<std::size_t>(e)] >= 0 && short_piece(body.edge(e))) {
      return true;
    }
  }
  return false;
}

// Whether an edge of `body` that `owner` does not select, but that meets a
// selected edge at one of its vertices, is shorter than kShortEdge and not
// one point (short_piece, mitcad#4855). At the defaults OCCT walks the
// rounding's end at that vertex within more than the short edge's length,
// as along a short selected edge (mitcad#4371, whose first form took these
// edges too): a reported nut design's roundings beside a thread's pieces
// failed at the defaults and were built only past the narrow faces or over
// the cut-outs after searches of 15 s and more. The piece one point to
// OCCT that mitcad#4432's tangent chain took on is left out by short_piece.
bool short_edge_beside(const Shape& body, const std::vector<int>& owner) {
  ShapeMap vertices;
  for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    if (owner[static_cast<std::size_t>(e)] >= 0) {
      TopExp::MapShapes(body.edge(e), TopAbs_VERTEX, vertices);
    }
  }
  if (vertices.IsEmpty()) {
    return false;
  }
  for (int e = 0; e < body.edge_count(); ++e) {
    if (e < static_cast<int>(owner.size()) && owner[static_cast<std::size_t>(e)] >= 0) {
      continue;
    }
    const TopoDS_Edge& edge = body.edge(e);
    bool meets = false;
    for (TopExp_Explorer vx(edge, TopAbs_VERTEX); vx.More() && !meets; vx.Next()) {
      meets = vertices.Contains(vx.Current());
    }
    if (meets && short_piece(edge)) {
      return true;
    }
  }
  return false;
}

} // namespace

namespace detail {
// (Defined with chamfer_trace below; node_dressup.cpp and blend.cpp use
// them too.)
bool chamfer_trace_on();
void trace_line(const std::string& line);
namespace {
std::string handled_error();
} // namespace
} // namespace detail

namespace {

// With MITCAD_DRESSUP_TRACE: a "dressup-trace:" line on standard error for
// a step of a fillet or chamfer (`role`) on the ways round a failure of
// the geometry kernel: a retry of dress, a try of over_narrow_faces, with
// its outcome and its seconds (mitcad#4841: a chamfer's ways past the
// narrow faces took 8 to 9 s where they built nothing, and the trace said
// only "none built" at their end).
void dressup_step_trace(const char* role, const std::string& feature, const std::string& what) {
  if (detail::chamfer_trace_on()) {
    detail::trace_line(std::string(role) + " " + feature + ": " + what);
  }
}

// "1.23 s" since `start`, for dressup_step_trace.
std::string step_seconds(std::chrono::steady_clock::time_point start) {
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  char text[32];
  std::snprintf(text, sizeof text, "%.2f s", seconds);
  return text;
}

// How far a rolling ball's rounding reaches along the faces beside the edge
// `e`, per millimetre of its radius, at the edge's middle: tan(a / 2), a the
// angle between the faces' normals there. 0 where the edge has no two faces,
// or they are nearly tangent or folded back on each other.
double reach_per_radius(const Shape& body, int e) {
  const std::array<int, 2> faces = body.edge_faces(e);
  if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1]) {
    return 0.0;
  }
  const double angle = detail::normal_angle(body.edge(e), body.face(faces[0]), body.face(faces[1]), 0.5);
  if (!(angle > 1.0e-3) || !(angle < 3.0)) {
    return 0.0;
  }
  return std::tan(0.5 * angle);
}

// The constant radius the edge `e` is rounded with (`chain`: each edge's
// set, -1 for none); 0 where it is not rounded or its size varies.
double constant_radius(const std::vector<FilletSet>& sets, const std::vector<int>& chain, int e) {
  const int s = chain[static_cast<std::size_t>(e)];
  if (s < 0) {
    return 0.0;
  }
  const FilletSet& set = sets[static_cast<std::size_t>(s)];
  return set.size == FilletSize::Constant ? set.radius : 0.0;
}

// The body and the sets of the outermost fillet() on this thread, for
// refuse_at_fold (mitcad#6054): set only where every set is a rolling ball of
// constant radius.
struct RoundedAsGiven {
  const Shape* body = nullptr;
  const std::vector<FilletSet>* sets = nullptr;
};
thread_local const RoundedAsGiven* t_rounded_as_given = nullptr;

class RoundedAsGivenScope {
public:
  RoundedAsGivenScope(const Shape& body, const std::vector<FilletSet>& sets)
      : m_given{&body, &sets}, m_previous(t_rounded_as_given) {
    const bool rolling = std::all_of(sets.begin(), sets.end(), [](const FilletSet& set) {
      return set.size == FilletSize::Constant && !shaped(set);
    });
    t_rounded_as_given = rolling ? &m_given : nullptr;
  }
  ~RoundedAsGivenScope() { t_rounded_as_given = m_previous; }
  RoundedAsGivenScope(const RoundedAsGivenScope&) = delete;
  RoundedAsGivenScope& operator=(const RoundedAsGivenScope&) = delete;

private:
  RoundedAsGiven m_given;
  const RoundedAsGiven* m_previous;
};

// How many roundings on this thread refuse_at_fold ended
// (detail::fold_refusals).
thread_local int t_fold_refusals = 0;

// Whether the rounding of the edges `chain` marks folds over itself where no
// way round a failure of the geometry kernel can help (mitcad#6054): on a
// flat face beside a convex edge that bends towards the face's inside more
// tightly than the rounding reaches along it (detail::crossing_bend), where
//   - the bend lies inside one free-form wall: past a corner that is a
//     cylinder, a cone or another face of revolution of its own, or an arc of
//     a circle, the kernel ends the two walls' roundings against each other
//     (port patches 0970 and 1590);
//   - the reach is more than the 0.1 % smaller retry takes off past the bend;
//   - the wall goes on past the rounding: no edge of it but those at the
//     bent edge's ends lies within the reach (else the wall is a narrow
//     face, which past_narrow_faces and the strips' ways take away);
//   - nor does an edge of the flat face that is not rounded with it (else
//     the flat face is narrow there, or something stands or is cut out in the
//     rounding's band, over_cutouts).
// Every way round a failure then rounds the same edge between the same two
// faces with the same ball, and the fold stays.
bool folds_for_good(const Shape& body, const std::vector<FilletSet>& sets, const std::vector<int>& chain) {
  const auto free_form = [&](int f) {
    switch (BRepAdaptor_Surface(body.face(f), false).GetType()) {
    case GeomAbs_Plane:
    case GeomAbs_Cylinder:
    case GeomAbs_Cone:
    case GeomAbs_Sphere:
    case GeomAbs_Torus:
    case GeomAbs_SurfaceOfRevolution:
      return false;
    default:
      return true;
    }
  };
  const std::optional<detail::CrossingBend> bend = detail::crossing_bend(body, chain, [&](int e, int f) {
    const double radius = constant_radius(sets, chain, e);
    if (!(radius > 0.0)) {
      return 0.0;
    }
    const std::array<int, 2> faces = body.edge_faces(e);
    if (BRepAdaptor_Curve(body.edge(e)).GetType() == GeomAbs_Circle || !free_form(faces[0] == f ? faces[1] : faces[0])) {
      return 0.0;
    }
    return radius * reach_per_radius(body, e);
  });
  if (!bend || !(bend->radius < kShrink * bend->reach)) {
    return false;
  }
  const TopoDS_Edge& bent = body.edge(bend->edge);
  ShapeMap ends;
  TopExp::MapShapes(bent, TopAbs_VERTEX, ends);
  const double reach = bend->reach * (1.0 + 1.0e-3);
  for (const int f : {bend->face, bend->rounded}) {
    ShapeMap edges;
    TopExp::MapShapes(body.face(f), TopAbs_EDGE, edges);
    for (int i = 1; i <= edges.Extent(); ++i) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
      if (edge.IsSame(bent) || BRep_Tool::Degenerated(edge)) {
        continue;
      }
      if (f == bend->face) {
        const int index = body.edge_index(edge);
        if (index >= 0 && chain[static_cast<std::size_t>(index)] >= 0) {
          continue;
        }
      } else {
        bool at_end = false;
        for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
          at_end = at_end || ends.Contains(v.Current());
        }
        if (at_end) {
          continue;
        }
      }
      const BRepExtrema_DistShapeShape distance(bent, edge);
      if (!distance.IsDone() || distance.NbSolution() == 0 || distance.Value() <= reach) {
        return false;
      }
    }
  }
  return true;
}

// `owner` with the edges the geometry kernel's own contours of its edges run
// on into: each edge's set, -1 for none. The contours stop as round_edges'
// do; nothing is built.
std::vector<int> kernel_contours(const Shape& body, const std::vector<int>& owner) {
  BRepFilletAPI_MakeFillet maker(body.occt());
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (owner[static_cast<std::size_t>(e)] >= 0) {
      selected.Add(body.edge(e));
    }
  }
  maker.StopChainsAtTurns(selected);
  roll_on_past_slivers_only_as_selected(maker, selected);
  std::vector<int> chain = owner;
  for (int e = 0; e < body.edge_count(); ++e) {
    const int s = owner[static_cast<std::size_t>(e)];
    if (s < 0 || maker.Contour(body.edge(e)) > 0) {
      continue;
    }
    maker.Add(body.edge(e));
    const int contour = maker.Contour(body.edge(e));
    for (int k = 1; contour > 0 && k <= maker.NbEdges(contour); ++k) {
      const int on = body.edge_index(maker.Edge(contour, k));
      if (on >= 0 && chain[static_cast<std::size_t>(on)] < 0) {
        chain[static_cast<std::size_t>(on)] = s;
      }
    }
  }
  return chain;
}

// (mitcad#6054) Called where every plain try of the geometry kernel on
// `input` failed (dress), before the ways round a failure: ends the whole
// fillet (RoundingFolds) where the rounding folds over itself for good
// (folds_for_good) along the kernel's contours on this body, and along the
// chains of the body the fillet was given. A letter pocket's rim rounded
// wider than the tightest bend of its free-form wall was refused in the same
// words only after every way had failed on it too, 5 to 11 s where the same
// rim rounded within its bends takes under one. Never before the kernel's
// own tries: a ball may walk past such a fold all the same (the reported
// STEP model's second letter, rounded with 4 round a bend of 2.75). Returns
// where the rounding does not fold so, or that cannot be told.
void refuse_at_fold(const std::string& feature, const Shape& input, const std::vector<FilletSet>& sets,
                    const std::vector<int>& owner) {
  if (t_rounded_as_given == nullptr) {
    return;
  }
  try {
    OCC_CATCH_SIGNALS
    // (With the kernel's own ends its contours are the selected edges.)
    if (!folds_for_good(input, sets, t_kernel_ends ? owner : kernel_contours(input, owner))) {
      return;
    }
    const Shape& given = *t_rounded_as_given->body;
    const std::vector<FilletSet>& given_sets = *t_rounded_as_given->sets;
    std::vector<int> chain = select_edges(given, given_sets);
    std::vector<char> follows;
    for (const FilletSet& set : given_sets) {
      follows.push_back(set.tangent_chain ? 1 : 0);
    }
    detail::follow_tangent_chains(given, chain, follows);
    if (!folds_for_good(given, given_sets, chain)) {
      return;
    }
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    return;
  } catch (const std::exception&) {
    return;
  }
  ++t_fold_refusals;
  dressup_step_trace("fillet", feature,
                     "the rounding folds over itself at a bend inside a free-form wall: refused, no way round tried");
  throw RoundingFolds();
}

// (A chamfer that would cross itself so is refused before it is built,
// refuse_crossing_bevel.)
void refuse_at_fold(const std::string&, const Shape&, const std::vector<ChamferSet>&, const std::vector<int>&) {}

// The real dressup (`dressup(body, owner, scale, tight)`) on a copy of the
// input. When OCCT fails at the sizes as asked, it is built again by the
// same algorithm on the input with the pieces of its edges merged
// (merge_edge_pieces), then, with `tighten` (fillets), where a selected
// edge is a knife edge or, where the fillet's own selection holds one
// (t_short_selected), shorter than kShortEdge and not one point, or where
// such an edge meets the selection at a vertex (t_short_beside), with
// OCCT's tolerances tightened (kTight), on the input and on the merged one, then
// on the input with the faces of one surface at its edges' vertices joined
// as well (merge_edge_pieces with faces), and last on the input with the
// strips narrower than the import's tolerance at its vertices collapsed
// (collapse_strips).
// A result left open where the input is a closed solid is a failure of
// its try (OpenResult, mitcad#1819).
// Throws the first error when none builds, or ends the whole fillet where
// its rounding folds over itself for good (refuse_at_fold, mitcad#6054).
template <class Set, class Dressup>
ShapePtr dress(const Shape& input, const std::vector<Set>& sets, const std::vector<int>& owner, double scale,
               const std::string& feature, const char* role, bool tighten, Dressup&& dressup) {
  const bool closed_input = closed_solids(input.occt());
  const auto closed = [&](ShapePtr result) {
    if (closed_input && result && !closed_solids(result->occt())) {
      throw OpenResult(role);
    }
    return result;
  };
  std::exception_ptr first;
  // (Each try timed with MITCAD_DRESSUP_TRIES, mitcad#4855.)
  const auto try_words = [&](const char* way) { return std::string(role) + "'s way: " + way; };
  // (Each try's outcome and seconds traced where the first fails,
  // dressup_step_trace, mitcad#4841.)
  auto start = std::chrono::steady_clock::now();
  const auto failed = [&](const char* which) {
    if (!detail::chamfer_trace_on()) {
      return;
    }
    dressup_step_trace(role, feature,
                       std::string("the geometry kernel, ") + which + ": failed in " + step_seconds(start) + ": " +
                           detail::handled_error());
  };
  try {
    OCC_CATCH_SIGNALS
    const TryTime time(feature, try_words("as asked"));
    // OCCT's dressups give the edges of their input p-curves on the new
    // surfaces and wider tolerances (input_check.hpp): each try works on a
    // copy of its own.
    const ShapePtr copy = detail::working_copy(input);
    const TryCopyScope copied(*copy, input);
    return closed(dressup(*copy, owner, scale, false));
  } catch (const std::invalid_argument&) {
    throw;
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    if (scale != 1.0) {
      throw;
    }
    failed("as given");
    first = std::current_exception();
  }
  const RetryScope retry;
  // Tighter tolerances only help where faces fold back on each other along
  // a selected edge (a knife edge): elsewhere they would only cost the time
  // of another try.
  bool knife = false;
  std::optional<detail::EdgeFaces> edge_faces;
  for (int e = 0; tighten && e < input.edge_count() && !knife; ++e) {
    if (owner[static_cast<std::size_t>(e)] < 0) {
      continue;
    }
    if (!edge_faces) {
      edge_faces.emplace(input);
    }
    const std::vector<int> faces = edge_faces->at(e);
    try {
      OCC_CATCH_SIGNALS
      knife = faces.size() == 2 &&
              detail::normal_angle(input.edge(e), input.face(faces[0]), input.face(faces[1])) > kKnife;
    } catch (const Standard_Failure&) {
    }
  }
  // They help too where a selected edge is shorter than kShortEdge: at the
  // defaults OCCT walks such an edge's rounding within more than its
  // length (mitcad#4371, whose short piece is selected). Only where the
  // fillet's own selection holds such an edge (t_short_selected, decided
  // once on the body as given), never for one only a tangent chain or a
  // way of the fillet on a body of its own (pieces split, joined or
  // continued) brings in, and never for an edge whose two vertices overlap
  // within their tolerances, one point to OCCT (short_selected_edge,
  // mitcad#4507: an imported design's round bar leaves a piece 0.000001
  // long where its end meets its side, its ends 0.0000004 apart within
  // vertex tolerances of 0.0000005 and more, which a suppressed fillet's
  // tangent chain takes on. That fillet, which built in no try before,
  // built with the tight tolerances; as a built feature it kept a later
  // suppressed fillet, built with the suppressed features before it, from
  // coming in, mitcad#4432).
  const bool short_edge = tighten && !knife && t_short_selected && short_selected_edge(input, owner);
  // And where an edge meeting a selected edge at one of its vertices, not
  // selected itself, is such an edge (short_edge_beside, mitcad#4855):
  // only where one meets the fillet's own selection as given
  // (t_short_beside), never for one that meets only edges a tangent chain
  // or a way of the fillet brings in, nor one that is one point to OCCT.
  const bool short_beside =
      tighten && !knife && !short_edge && t_short_beside && short_edge_beside(input, owner);
  tighten = tighten && (knife || short_edge || short_beside);
  bool merges = true;
  for (const bool tight : {false, true}) {
    if (tight && tighten) {
      start = std::chrono::steady_clock::now();
      try {
        OCC_CATCH_SIGNALS
        const TryTime time(feature, try_words(knife        ? "tight, a knife edge"
                                              : short_edge ? "tight, a short edge"
                                                           : "tight, a short edge beside"));
        const ShapePtr copy = detail::working_copy(input);
        return closed(dressup(*copy, owner, scale, true));
      } catch (const Cancelled&) {
        throw;
      } catch (...) {
        failed("at tight tolerances");
      }
    }
    if (!merges || (tight && !tighten)) {
      continue;
    }
    start = std::chrono::steady_clock::now();
    try {
      OCC_CATCH_SIGNALS
      const TryTime time(feature, try_words(tight ? "edge pieces merged, tight" : "edge pieces merged"));
      const ShapePtr copy = detail::working_copy(input);
      const std::optional<MergedEdges> merged = merge_edge_pieces(*copy, sets, owner);
      merges = merged.has_value();
      if (merged) {
        return closed(
            with_piece_names(dressup(*merged->body, merged->owner, scale, tight), *merged, feature, role));
      }
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
      failed(tight ? "the pieces of edges merged, at tight tolerances" : "the pieces of edges merged");
    }
  }
  // Faces of one surface that meet along an edge at the selected edges'
  // vertices joined, with the pieces of edges merged: OCCT's corner cuts a
  // rounding's end by one face at the end, not by two pieces of one surface
  // (a wall's end full-rounded in two halves, where the rounding of the
  // window's floor beside it ends across both, mitcad#343).
  start = std::chrono::steady_clock::now();
  try {
    OCC_CATCH_SIGNALS
    const TryTime time(feature, try_words("faces of one surface joined"));
    const ShapePtr copy = detail::working_copy(input);
    const std::optional<MergedEdges> merged = merge_edge_pieces(*copy, sets, owner, true);
    if (merged) {
      return closed(with_piece_names(dressup(*merged->body, merged->owner, scale, false), *merged, feature, role));
    }
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    failed("the faces of one surface joined");
  }
  // Strips narrower than the import's tolerance at the selected edges'
  // vertices collapsed into the edges they are in the design (mitcad#299).
  start = std::chrono::steady_clock::now();
  try {
    OCC_CATCH_SIGNALS
    const TryTime time(feature, try_words("narrow strips collapsed"));
    const ShapePtr copy = detail::working_copy(input);
    const std::optional<MergedEdges> collapsed = collapse_strips(*copy, owner);
    if (collapsed) {
      return closed(dressup(*collapsed->body, collapsed->owner, scale, false));
    }
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    failed("the narrow strips collapsed");
  }
  // Faces beside the selected edges no wider than the import's tolerance
  // taken out, the faces around them sewn into the edges they stand for
  // (mitcad#5695: planar pieces of a loft's flat end a few micrometres wide
  // between its outline and a joined cylinder's section).
  start = std::chrono::steady_clock::now();
  try {
    OCC_CATCH_SIGNALS
    const TryTime time(feature, try_words("narrow faces sewn into edges"));
    const ShapePtr copy = detail::working_copy(input);
    const std::optional<MergedEdges> sewn = sew_narrow_faces(*copy, owner);
    if (sewn) {
      return closed(with_piece_names(dressup(*sewn->body, sewn->owner, scale, false), *sewn, feature, role));
    }
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    failed("the narrow faces sewn into edges");
  }
  refuse_at_fold(feature, input, sets, owner);
  std::rethrow_exception(first);
}

// A fillet whose roundings run over cut-outs or protrusions of their faces
// (mitcad#311, cutouts.hpp): `build` rounds the body with them cleared
// back to the faces' surfaces, and they are put back. Null where none is
// found or the result is not one valid solid.
template <class Build>
ShapePtr over_cutouts(const Shape& input, const std::vector<FilletSet>& sets, const std::vector<int>& owner,
                      Build&& build) {
  // How far from its edges a rounding touches its faces (r tan(a / 2), a
  // the angle between the faces' normals) and changes the body (the
  // contact and the ball's diameter past it).
  double contact = 0.0;
  double reach = 0.0;
  const detail::EdgeFaces edge_faces(input);
  for (int e = 0; e < input.edge_count(); ++e) {
    const int s = owner[static_cast<std::size_t>(e)];
    if (s < 0) {
      continue;
    }
    const std::vector<int> faces = edge_faces.at(e);
    if (faces.size() != 2) {
      return nullptr;
    }
    double largest_angle = 0.0;
    for (const double t : {0.0, 0.5, 1.0}) {
      largest_angle = std::max(
          largest_angle, detail::normal_angle(input.edge(e), input.face(faces[0]), input.face(faces[1]), t));
    }
    if (!(largest_angle < 2.0 * kHalfPi - 1.0e-3)) {
      return nullptr;
    }
    const double radius = largest_radius(input, sets[static_cast<std::size_t>(s)], e);
    const double touch = radius * std::tan(largest_angle / 2.0);
    contact = std::max(contact, touch);
    reach = std::max(reach, touch + 2.0 * radius);
  }
  const ShapePtr copy = detail::working_copy(input);
  const std::optional<detail::Cutouts> cutouts = detail::fill_cutouts(*copy, owner, contact, reach);
  if (!cutouts) {
    return nullptr;
  }
  const ShapePtr rounded = build(*cutouts->body, cutouts->owner);
  // (No note on how it was built, mitcad#1327: the dressup check after it
  // tells what is wrong with the result, if anything.)
  return detail::cut_out_again(rounded, *cutouts, *copy);
}

// A dressup of a body some of whose faces were merged before it was built
// (fill_overflow: narrow faces of one surface joined across the space
// filled past them, a face then holding the names of several, mitcad#1783),
// with the names of the input's edges and vertices: where an edge or a
// vertex of that body is named otherwise than the input's at the same place
// (after the merged face's first name), the input's name stands for it in
// every face name of the result (the dressup's faces named after the edges
// they round).
ShapePtr with_renames(const ShapePtr& result, std::vector<std::pair<std::string, std::string>> renames);
ShapePtr with_input_names(const ShapePtr& result, const Shape& built_on, const Shape& input) {
  if (!result) {
    return result;
  }
  const auto middle = [](const TopoDS_Edge& edge) {
    const BRepAdaptor_Curve curve(edge);
    return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
  };
  std::vector<gp_Pnt> input_middles;
  for (int e = 0; e < input.edge_count(); ++e) {
    input_middles.push_back(BRep_Tool::Degenerated(input.edge(e)) ? gp_Pnt(1e300, 1e300, 1e300)
                                                                   : middle(input.edge(e)));
  }
  constexpr double kSame = 1.0e-6;
  std::vector<std::pair<std::string, std::string>> renames;
  for (int i = 0; i < built_on.edge_count(); ++i) {
    const std::string& own = built_on.edge_name(i);
    if (own.empty() || BRep_Tool::Degenerated(built_on.edge(i))) {
      continue;
    }
    const gp_Pnt p = middle(built_on.edge(i));
    for (int e = 0; e < input.edge_count(); ++e) {
      if (input_middles[static_cast<std::size_t>(e)].Distance(p) <= kSame) {
        const std::string& theirs = input.edge_name(e);
        if (!theirs.empty() && theirs != own) {
          renames.emplace_back(own, theirs);
        }
        break;
      }
    }
  }
  std::vector<std::pair<gp_Pnt, std::string>> input_vertices;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(input.occt(), TopAbs_VERTEX, vertices);
  for (int v = 1; v <= vertices.Extent(); ++v) {
    if (const auto name = input.name_of_vertex(vertices(v))) {
      input_vertices.emplace_back(BRep_Tool::Pnt(TopoDS::Vertex(vertices(v))), *name);
    }
  }
  vertices.Clear();
  TopExp::MapShapes(built_on.occt(), TopAbs_VERTEX, vertices);
  for (int v = 1; v <= vertices.Extent(); ++v) {
    const auto own = built_on.name_of_vertex(vertices(v));
    if (!own) {
      continue;
    }
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(vertices(v)));
    for (const auto& [q, theirs] : input_vertices) {
      if (q.Distance(p) <= kSame) {
        if (theirs != *own) {
          renames.emplace_back(*own, theirs);
        }
        break;
      }
    }
  }
  return with_renames(result, std::move(renames));
}

// The result with its faces' names renamed: in each name every occurrence
// of a rename's first string (the longest where several start at a place)
// replaced by its second, in one pass, so that a name put in is not renamed
// again.
ShapePtr with_renames(const ShapePtr& result, std::vector<std::pair<std::string, std::string>> renames) {
  if (!result) {
    return result;
  }
  std::sort(renames.begin(), renames.end());
  renames.erase(std::unique(renames.begin(), renames.end()), renames.end());
  if (renames.empty()) {
    return result;
  }
  std::vector<Shape::NamedFace> faces;
  for (int f = 0; f < result->face_count(); ++f) {
    NameList names = result->face_names(f);
    // (In one pass, so that a name put in is not renamed again.)
    for (std::string& name : names) {
      std::string renamed;
      for (std::size_t at = 0; at < name.size();) {
        const std::pair<std::string, std::string>* longest = nullptr;
        for (const auto& rename : renames) {
          if (name.compare(at, rename.first.size(), rename.first) == 0 &&
              (longest == nullptr || rename.first.size() > longest->first.size())) {
            longest = &rename;
          }
        }
        if (longest != nullptr) {
          renamed += longest->second;
          at += longest->first.size();
        } else {
          renamed += name[at];
          ++at;
        }
      }
      name = renamed;
    }
    faces.push_back({result->face(f), names});
  }
  ShapePtr named = std::make_shared<Shape>(result->occt(), faces);
  named->copy_notes(*result);
  return named;
}

// Whether a face of `shape` holds a name that starts with `prefix`.
bool holds_made_face(const Shape& shape, const std::string& prefix) {
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.compare(0, prefix.size(), prefix) == 0) {
        return true;
      }
    }
  }
  return false;
}

// The words of a try past the narrow faces whose body filled fell apart
// with walls taken away (detail::OverflowFound's apart fields, mitcad#4855):
// how many pieces lay apart from the selected edges' piece and why they did
// not go with the walls; empty where none was looked at.
std::string apart_words(const detail::OverflowFound& found, const char* role) {
  if (found.apart_pieces <= 0) {
    return {};
  }
  std::string words = "; " + std::to_string(found.apart_pieces) +
                      (found.apart_pieces == 1 ? " piece" : " pieces") + " apart from the selected edges' piece";
  if (found.apart_reached > 0) {
    words += std::string(", one within the ") + role + "'s reach of the selected edges";
  } else if (found.apart_within_box > 0) {
    words += ", one wholly within the box the walls were looked for in";
  } else if (found.apart_across_face > 0) {
    words += ", one not parted from it by the plane of the face its wall rises from";
  }
  return words;
}

// Where a search past the narrow faces spent its time (detail::OverflowFound's
// seconds, mitcad#4855), for the try's line in the trace: the steps of a tenth
// of a second or more; empty where there is none.
std::string search_words(const detail::OverflowFound& found) {
  std::string words;
  const auto add = [&words](const char* step, double seconds) {
    if (seconds >= 0.1) {
      char text[64];
      std::snprintf(text, sizeof text, "%s%s %.2f s", words.empty() ? "" : ", ", step, seconds);
      words += text;
    }
  };
  add("regions", found.seconds_regions);
  add("booleans", found.seconds_booleans);
  add("faces joined", found.seconds_joined);
  add("checked", found.seconds_checked);
  return words.empty() ? words : " (" + words + ")";
}

// The one path of a fillet or chamfer (`role`) wider than a narrow face
// beside its edges, which it takes away (mitcad#1232, mitcad#1819;
// cutouts.hpp's fill_overflow): `build` dresses the picked edges at their
// full size, measured as picked, on the body with the narrow faces
// continued along their own surfaces past their far edges, and the space
// filled there is cut out again, the walls taken away put back: the faces
// beyond grow out (or are cut back) along their own surfaces to meet the
// dressup's boundary, and the narrow faces are gone where it is wider.
// `contact` is how far from its edges the dressup touches its faces at
// most, `depth_ratio` how deep it goes under a narrow face for each unit it
// runs past its far edge (a chamfer's legs' ratio; 1 for a rounding). The
// cases of mitcad#1232 (convex edges), mitcad#1260 (concave), mitcad#1238
// (walls rising past the far edge, corners) and mitcad#1783 (faces ending
// in a point) are this path's. Null where no such face is found or the
// result is not one valid solid (never throws but for cancelling); with
// `pieces_apart`, where only joining the pieces of a face beyond on its
// surface makes it invalid, the result with them apart (a chamfer reaching
// exactly to a far edge, mitcad#1613). `freeform`, where given, tells
// whether a face beside the edges stays a B-spline surface that is no
// plane, cylinder, cone, sphere or torus, which the path cannot continue
// past its far edge (mitcad#1849: the failure then says so).
template <class Build>
ShapePtr over_narrow_faces(const std::string& feature, const char* role, const Shape& given,
                           const std::vector<int>& picked, double contact, double depth_ratio, Build&& build,
                           std::string* why = nullptr, bool pieces_apart = false,
                           const detail::OverflowReach* reach = nullptr, bool* freeform = nullptr) {
  // A face beside the edges that is a B-spline surface exactly a plane,
  // cylinder, cone, sphere or torus (a body converted to B-splines) as that
  // surface, which fill_overflow can continue past its far edge; the faces
  // keep their names, the edges theirs (mitcad#1819). Where OCCT's
  // confusion tolerance converts no face beside the edges, or leaves one a
  // B-spline (a sweep's faces, approximated more loosely), the analytic
  // form within a wider tolerance, up to the 1e-4 a sweep is approximated
  // to (mitcad#1849).
  ShapePtr analytic;
  std::vector<int> analytic_owner;
  if (freeform != nullptr) {
    *freeform = false;
  }
  try {
    OCC_CATCH_SIGNALS
    bool spline = false;
    const detail::EdgeFaces edge_faces(given);
    for (int e = 0; e < given.edge_count() && e < static_cast<int>(picked.size()) && !spline; ++e) {
      if (picked[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      for (const int f : edge_faces.at(e)) {
        spline = spline || BRepAdaptor_Surface(given.face(f), false).GetType() == GeomAbs_BSplineSurface;
      }
    }
    // Whether every face beside the picked edges of `shape` (found by the
    // edges' names) is no B-spline surface.
    const auto beside_analytic = [&](const Shape& shape) {
      const detail::EdgeFaces faces_of(shape);
      for (int e = 0; e < given.edge_count() && e < static_cast<int>(picked.size()); ++e) {
        if (picked[static_cast<std::size_t>(e)] < 0 || given.edge_name(e).empty()) {
          continue;
        }
        const std::vector<int> found = shape.find_edges(given.edge_name(e));
        if (found.empty()) {
          return false;
        }
        for (const int i : found) {
          for (const int f : faces_of.at(i)) {
            const GeomAbs_SurfaceType type = BRepAdaptor_Surface(shape.face(f), false).GetType();
            if (type == GeomAbs_BSplineSurface || type == GeomAbs_BezierSurface) {
              return false;
            }
          }
        }
      }
      return true;
    };
    if (spline) {
      BRep_Builder builder;
      TopoDS_Compound none;
      builder.MakeCompound(none);
      bool whole = false;
      for (const double exact : {1e-7, 1e-6, 1e-5, 1e-4}) {
        throw_if_cancelled();
        // (The seams of the cylinders, cones, spheres and tori opposite
        // their faces: fill_overflow's regions are bounded by the surfaces
        // with their own seams.)
        const ShapePtr tried = detail::canonical_dressup(Shape(none), given, exact, true);
        if (tried && beside_analytic(*tried)) {
          analytic = tried;
          whole = true;
          break;
        }
        // (Else the first that converts anything, as before mitcad#1849.)
        if (tried && !analytic) {
          analytic = tried;
        }
      }
      if (freeform != nullptr) {
        *freeform = !whole;
      }
    }
    if (analytic) {
      analytic_owner.assign(static_cast<std::size_t>(analytic->edge_count()), -1);
      for (int e = 0; e < given.edge_count() && e < static_cast<int>(picked.size()); ++e) {
        if (picked[static_cast<std::size_t>(e)] < 0 || given.edge_name(e).empty()) {
          continue;
        }
        for (const int i : analytic->find_edges(given.edge_name(e))) {
          analytic_owner[static_cast<std::size_t>(i)] = picked[static_cast<std::size_t>(e)];
        }
      }
    }
  } catch (const Standard_Failure&) {
    analytic = nullptr;
  }
  const Shape& input = analytic ? *analytic : given;
  const std::vector<int>& owner = analytic ? analytic_owner : picked;
  // First with only the space past the far edges filled, the geometry
  // kernel cutting the chamfer by a wall it meets there; then with the
  // walls rising past the far edges taken away and put back.
  // Last, where selected edges meet at a vertex, with each edge's regions
  // on its own (mitcad#1238: an overflowing chamfer meeting others there).
  // A body converted from B-splines first tries each face's regions within
  // its own part of the chain, between the planes that part it from the
  // next faces at the chain's corners, the walls put back whole
  // (fill_overflow's `sectors`, mitcad#1849: the frames swept round a
  // closed chain, the step past the narrow face wholly within the regions'
  // reach); a chain without such a corner (one edge) leaves that try out.
  struct Mode {
    bool walls;
    bool at_corners;
    bool sectors;
    // (The spaces past pointed chain ends only as long as their end faces
    // leave the contact lines: a try of its own after the others,
    // fill_overflow, mitcad#4124.)
    bool short_ends;
  };
  std::vector<Mode> modes;
  if (analytic) {
    modes.push_back({false, false, true, false});
    modes.push_back({true, false, true, false});
  }
  for (int mode = 0; mode < 4; ++mode) {
    modes.push_back({(mode & 1) != 0, mode >= 2, false, false});
  }
  bool corner = false;
  {
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_at;
    TopExp::MapShapesAndUniqueAncestors(input.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
    for (int v = 1; v <= edges_at.Extent() && !corner; ++v) {
      int count = 0;
      for (const TopoDS_Shape& edge : edges_at(v)) {
        const int e = input.edge_index(edge);
        count += e >= 0 && owner[static_cast<std::size_t>(e)] >= 0 ? 1 : 0;
      }
      corner = count >= 2;
    }
  }
  // (The dressup's own faces: "<feature>:chamfer(…" or "…:fillet(…".)
  const std::string generated = feature + ":" + role + "(";
  // What the searches of the earlier tries found on this body
  // (detail::OverflowFound, mitcad#4855), so that a try that cannot find
  // anything is left out and a search is not made twice. Of a chamfer's
  // tries in an imported design, 110 of 116 found nothing to fill (187 s);
  // a try with walls took the try without walls' search and its own. Where
  // no face counted as narrow for one grouping (each edge at a corner apart
  // or not), no try of that grouping finds anything. Where a try without
  // walls found no space past the far edges, the try with walls (the same
  // otherwise) looks for walls only, and where no face counted as narrow
  // for it, for none: walls are looked for past narrow faces only.
  struct Searched {
    bool at_corners;
    bool sectors;
    bool short_ends;
    detail::OverflowFound found;
  };
  // (The searches of the tries without walls that ran to their end.)
  std::vector<Searched> searched;
  // The tries without walls that filled a body and built the dressup on it,
  // which did not end the path (mitcad#5445). A try with walls of the same
  // kind whose search took no wall (OverflowFound::walls) fills that very
  // body, and the dressup on it ends as it did: it is left out. A rounding
  // past 21 narrow faces at corners took 14 s on each such body (four
  // builds of the geometry kernel's rounding, every one failing at the
  // corners), its try with walls found none and built it again.
  struct Built {
    bool at_corners;
    bool sectors;
    bool short_ends;
    std::size_t number;
  };
  std::vector<Built> built;
  // (By grouping, each edge at a corner apart or not: no face counted.)
  bool no_face[2] = {false, false};
  // The parts of this body round the regions, cut out once for all the tries
  // (detail::OverflowParts, mitcad#4855).
  detail::OverflowParts parts;
  ShapePtr unmerged;
  for (std::size_t m = 0; m < modes.size(); ++m) {
    const Mode mode = modes[m];
    const bool walls = mode.walls;
    const bool at_corners = mode.at_corners;
    if (at_corners && !corner) {
      continue;
    }
    // (The try in the trace: its number and what it fills.)
    const std::string which = "past the narrow faces: try " + std::to_string(m + 1) + " (" + (walls ? "walls" : "no walls") +
                              (at_corners ? ", each edge at a corner apart" : "") +
                              (mode.sectors ? ", in sectors" : "") + (mode.short_ends ? ", short ends" : "") +
                              ")";
    if (no_face[at_corners ? 1 : 0]) {
      dressup_step_trace(role, feature, which + ": left out: no face beside the edges counted as narrow before");
      continue;
    }
    bool past_known_empty = false;
    bool walls_only_past_narrow = false;
    for (const Searched& before : searched) {
      if (walls && before.at_corners == at_corners && before.sectors == mode.sectors &&
          before.short_ends == mode.short_ends && before.found.nothing_past) {
        past_known_empty = true;
        walls_only_past_narrow = !before.found.narrow;
      }
    }
    if (walls_only_past_narrow) {
      dressup_step_trace(role, feature,
                         which + ": left out: no space past the far edges before, and no narrow face for walls");
      continue;
    }
    const auto start = std::chrono::steady_clock::now();
    bool said = false;
    try {
      const ShapePtr copy = detail::working_copy(input);
      detail::OverflowFound found;
      const std::optional<detail::Cutouts> cleared =
          detail::fill_overflow(*copy, owner, contact, depth_ratio, walls, at_corners, reach, mode.sectors,
                                mode.short_ends, past_known_empty, &found, &parts);
      if (cleared && cleared->past_pointed_ends && !mode.short_ends) {
        modes.push_back({walls, at_corners, mode.sectors, true});
      }
      if (!cleared) {
        // (Why, where the search ran to its end.)
        std::string why_not;
        if (found.searched) {
          why_not = !found.faces     ? " (no face beside the edges counts as narrow)"
                    : !found.regions ? std::string(" (no space past the far edges") + (walls ? ", no wall" : "") +
                                           (past_known_empty ? ", the spaces as the try without walls found them" : "") +
                                           ")"
                    : found.edges_split ? std::string(" (a selected edge is split in the body filled)")
                    // (How it is not, mitcad#5284.)
                    : found.filled_solids == 1
                        ? std::string(" (the body filled is not one valid solid: one solid the checker rejects)")
                    : found.filled_solids >= 0
                        ? " (the body filled is not one valid solid: " + std::to_string(found.filled_solids) +
                              " solids" + apart_words(found, role) + ")"
                        : std::string(" (the body filled is not one valid solid)");
          if (!found.faces) {
            no_face[at_corners ? 1 : 0] = true;
          }
          if (!walls) {
            searched.push_back({at_corners, mode.sectors, mode.short_ends, found});
          }
        }
        dressup_step_trace(role, feature,
                           which + ": nothing to fill" + why_not + ", " + step_seconds(start) + search_words(found));
        continue;
      }
      const std::string filled = "filled in " + step_seconds(start) + search_words(found);
      // (Pieces of the body apart put back with the walls, mitcad#5284: said
      // before the dressup on the rest is built, so that a build that does
      // not return shows where it stands, mitcad#4855.)
      if (found.apart_taken > 0) {
        dressup_step_trace(role, feature,
                           which + ": " + filled + ", " + std::to_string(found.apart_taken) +
                               (found.apart_taken == 1 ? " piece" : " pieces") +
                               " of the body apart from the selected edges' piece put back with the walls; the " +
                               role + " on the rest next");
      }
      // (The body a try without walls of the same kind built on, its walls'
      // search having taken nothing: left out, mitcad#5445.)
      if (walls && found.searched && !found.walls) {
        const auto same = std::find_if(built.begin(), built.end(), [&](const Built& before) {
          return before.at_corners == at_corners && before.sectors == mode.sectors &&
                 before.short_ends == mode.short_ends;
        });
        if (same != built.end()) {
          dressup_step_trace(role, feature,
                             which + ": " + filled + ", left out: no wall, the body filled is the one try " +
                                 std::to_string(same->number) + " built on");
          continue;
        }
      }
      if (!walls && found.searched) {
        built.push_back({at_corners, mode.sectors, mode.short_ends, m + 1});
      }
      const auto built_from = std::chrono::steady_clock::now();
      detail::Cutouts cutouts = *cleared;
      ShapePtr chamfered;
      try {
        chamfered = build(*cutouts.body, cutouts.owner);
      } catch (const std::exception& error) {
        // (Why the dressup past the narrow faces failed at a corner.)
        if (at_corners && why != nullptr) {
          *why = error.what();
        }
        dressup_step_trace(role, feature,
                           which + ": " + filled + ", the " + role + " on it failed in " + step_seconds(built_from) +
                               ": " + error.what());
        said = true;
        throw;
      }
      if (!chamfered || !detail::put_walls_back(cutouts, *chamfered, generated, *copy)) {
        dressup_step_trace(role, feature,
                           which + ": " + filled + ", the " + role + " on it " +
                               (chamfered ? "built, its walls not put back, " : "built nothing, ") +
                               step_seconds(built_from));
        continue;
      }
      dressup_step_trace(role, feature,
                         which + ": " + filled + ", the " + role + " on it built in " + step_seconds(built_from));
      ShapePtr* const apart = pieces_apart ? &unmerged : nullptr;
      // (Closed where the input is: never a gap where a face beyond does
      // not reach; and with a face of the dressup left: where the faces
      // beyond, grown out, cover all of it, the band reaches past them too
      // and is not built, mitcad#1819.)
      const ShapePtr result = detail::cut_out_again(chamfered, cutouts, *copy, apart);
      if (result && (!closed_solids(copy->occt()) || closed_solids(result->occt())) &&
          holds_made_face(*result, generated)) {
        return with_input_names(result, *cutouts.body, *copy);
      }
      dressup_step_trace(role, feature,
                         which + ": not cut out again as one closed body with a face of its own, " +
                             step_seconds(start) + " in all");
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
      if (!said) {
        dressup_step_trace(role, feature, which + ": failed in " + step_seconds(start) + ": " +
                                              detail::handled_error());
      }
    }
  }
  // (Else the first result valid with the pieces of a face beyond apart,
  // mitcad#1613.)
  return unmerged;
}

// Whether a dressup of convex edges only (`own` of `target`) came out
// larger than the body it dresses (`made`): it takes material away, so the
// geometry kernel's result folds out of the body (a bevel past a narrow
// face on a body with the space past it filled, GitHub #353's owner case).
// The tries of the narrow-face paths take that as a failure, so that the
// next one runs.
bool folded_out(const Shape& target, const std::vector<int>& own, const Shape& made) {
  try {
    OCC_CATCH_SIGNALS
    const std::optional<detail::DressupSide> side = detail::dressup_side(target, own);
    if (!side || *side != detail::DressupSide::Within) {
      return false;
    }
    const double before = std::abs(detail::volume_of(target.occt()));
    return std::abs(detail::volume_of(made.occt())) > before + 1.0e-6 * std::max(1.0, before);
  } catch (const Standard_Failure&) {
    return false;
  }
}

// The middle of an edge.
gp_Pnt middle_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

// The edge of `body` that `piece` is a part of: longer than it, its ends
// and the points at a quarter, the middle and three quarters of it within
// `near` of that edge (the pieces of an arc split at a closed face's seam,
// joined into one edge once the face is cut open, mitcad#5077); -1 where
// there is none.
int whole_of_piece(const Shape& body, const TopoDS_Edge& piece, double near) {
  if (BRep_Tool::Degenerated(piece)) {
    return -1;
  }
  const BRepAdaptor_Curve curve(piece);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  std::vector<gp_Pnt> points;
  for (const double t : {0.0, 0.25, 0.5, 0.75, 1.0}) {
    points.push_back(curve.Value(first + (last - first) * t));
  }
  const double length = edge_length(piece);
  for (int i = 0; i < body.edge_count(); ++i) {
    const TopoDS_Edge& candidate = TopoDS::Edge(body.edge(i));
    if (BRep_Tool::Degenerated(candidate)) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::Add(candidate, box);
    box.Enlarge(near);
    if (box.IsOut(points[2]) || edge_length(candidate) <= length + near) {
      continue;
    }
    bool on = true;
    for (const gp_Pnt& p : points) {
      BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), candidate);
      on = distance.IsDone() && distance.Value() <= near;
      if (!on) {
        break;
      }
    }
    if (on) {
      return i;
    }
  }
  return -1;
}

// Whether the picked edges `pieces` of `input` make one run whose every
// meeting is at a vertex of a closed face's seam (an edge of `input` that
// one face of it has on both sides): the only case where the pieces of one
// edge of the cleared body are taken as that edge (mitcad#5077); pieces
// split elsewhere are left to the other routes.
bool pieces_meet_at_seams(const Shape& input, const std::vector<int>& pieces) {
  std::vector<TopoDS_Vertex> meetings;
  for (std::size_t a = 0; a < pieces.size(); ++a) {
    TopoDS_Vertex a0;
    TopoDS_Vertex a1;
    TopExp::Vertices(TopoDS::Edge(input.edge(pieces[a])), a0, a1);
    for (std::size_t b = a + 1; b < pieces.size(); ++b) {
      TopoDS_Vertex b0;
      TopoDS_Vertex b1;
      TopExp::Vertices(TopoDS::Edge(input.edge(pieces[b])), b0, b1);
      for (const TopoDS_Vertex& v : {a0, a1}) {
        if (!v.IsNull() && (v.IsSame(b0) || v.IsSame(b1))) {
          meetings.push_back(v);
        }
      }
    }
  }
  if (meetings.size() + 1 != pieces.size()) {
    return false;
  }
  for (const TopoDS_Vertex& v : meetings) {
    bool seam = false;
    for (int f = 0; f < input.face_count() && !seam; ++f) {
      const TopoDS_Face face = TopoDS::Face(input.face(f));
      for (TopExp_Explorer x(face, TopAbs_EDGE); x.More() && !seam; x.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
        if (!BRep_Tool::IsClosed(edge, face)) {
          continue;
        }
        TopoDS_Vertex e0;
        TopoDS_Vertex e1;
        TopExp::Vertices(edge, e0, e1);
        seam = v.IsSame(e0) || v.IsSame(e1);
      }
    }
    if (!seam) {
      return false;
    }
  }
  return true;
}

// Whether MITCAD_TRACE_END_PLANES is set (not empty): ended_on_end_planes
// then says on the standard error where it gives up (a line `end planes:
// <exit> <number>`); nothing else changes (mitcad#3941).
bool tracing_end_planes() {
#ifdef _WIN32
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_TRACE_END_PLANES") != 0 || value == nullptr) {
    return false;
  }
  const bool on = value[0] != '\0';
  std::free(value);
  return on;
#else
  const char* value = std::getenv("MITCAD_TRACE_END_PLANES");
  return value != nullptr && value[0] != '\0';
#endif
}

void trace_end_planes(const char* exit, double number = 0.0) {
  if (tracing_end_planes()) {
    std::fprintf(stderr, "end planes: %s %.9g\n", exit, number);
  }
}

// The same with a text (an error's words, mitcad#3974).
void trace_end_planes_text(const char* exit, const char* text) {
  if (tracing_end_planes()) {
    std::fprintf(stderr, "end planes: %s: %s\n", exit, text);
  }
}

// A chain's end against a planar face (end_planes): the face's plane, the
// way past it (away from the edge), the end, how far from it the box of the
// material past the plane reaches (`reach`), that box's half past the plane
// (`past`), and whether the dressup goes on past the plane through the
// material there (`continued`, mitcad#2330); `wall`: an end on a wall at a
// vertex of four faces (wall_end, mitcad#3941).
struct EndPlane {
  gp_Pln plane;
  gp_Dir out;
  gp_Pnt at;
  double reach = 0.0;
  TopoDS_Shape past;
  bool continued = false;
  int edge = -1;
  bool wall = false;
  // (An end on the plane through two creases, crease_end: mitcad#3743.)
  bool crease = false;
  // An end on two walls (two_walls_end, mitcad#4033), `plane` the one the
  // edge leaves the more squarely. Where the walls meet in a concave edge
  // (`concave`), `past` the material past that plane as for one wall and
  // `onward` the region past it and before the other wall, where the
  // dressup's part at the end is continued; else no `past`, the gap
  // between the walls over the other wall's face filled before the dressup
  // (`fill`). Either way `back` the region past the other wall and before
  // the wall, where the dressup's new material is cut off after it (less
  // the input's).
  TopoDS_Shape fill;
  TopoDS_Shape onward;
  TopoDS_Shape back;
  bool concave = false;
  // A wall end (wall_end) on a planar wall, its `past` the box past the
  // plane (band_wall_ends, mitcad#4896).
  bool planar = false;
};

// The boolean `Operation` of `object` and `tool` leaving both as they are
// (the measures of the wall route: the dressed body shares faces and edges
// with the input, which a destructive boolean may change in place,
// mitcad#4108); null where it fails.
template <class Operation>
TopoDS_Shape untouched_boolean(const TopoDS_Shape& object, const TopoDS_Shape& tool) {
  Operation operation;
  NCollection_List<TopoDS_Shape> objects;
  NCollection_List<TopoDS_Shape> tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.Build();
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  return operation.Shape();
}

// The part of a body round some points, for booleans with small shapes there
// (mitcad#4855): the geometry kernel sets the part up for each, not the whole
// body with a modelled thread's faces, and what a shape that lies wholly
// within the part's box shares with the body, or leaves of it, is the same.
// Cut out when first asked for; the whole body where the box holds all of it,
// where a shape reaches out of it, or where the part cannot be cut out.
class BodyPartNear {
public:
  explicit BodyPartNear(const TopoDS_Shape& body) : m_body(body) {}

  // The box grown to hold what lies within `reach` of `point`.
  void add(const gp_Pnt& point, double reach) {
    m_box.Update(point.X() - reach, point.Y() - reach, point.Z() - reach, point.X() + reach, point.Y() + reach,
                 point.Z() + reach);
  }

  // The part for a boolean with `shape`.
  const TopoDS_Shape& part_for(const TopoDS_Shape& shape) {
    if (m_box.IsVoid()) {
      return m_body;
    }
    Bnd_Box bounds;
    BRepBndLib::Add(shape, bounds, false);
    // (Clear of the box's sides, so that they never meet the shape.)
    bounds.Enlarge(1.0e-3);
    if (!holds(m_box, bounds)) {
      return m_body;
    }
    if (!m_made) {
      m_made = true;
      Bnd_Box whole;
      BRepBndLib::Add(m_body, whole, false);
      if (!holds(m_box, whole)) {
        double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
        m_box.Get(x0, y0, z0, x1, y1, z1);
        m_part = untouched_boolean<BRepAlgoAPI_Common>(
            m_body, BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Shape());
      }
    }
    return m_part.IsNull() ? m_body : m_part;
  }

private:
  // Whether `outer` holds the whole of `inner`.
  static bool holds(const Bnd_Box& outer, const Bnd_Box& inner) {
    if (inner.IsVoid() || inner.IsOpen()) {
      return false;
    }
    double a[6];
    double b[6];
    outer.Get(a[0], a[1], a[2], a[3], a[4], a[5]);
    inner.Get(b[0], b[1], b[2], b[3], b[4], b[5]);
    return b[0] >= a[0] && b[1] >= a[1] && b[2] >= a[2] && b[3] <= a[3] && b[4] <= a[4] && b[5] <= a[5];
  }

  TopoDS_Shape m_body;
  TopoDS_Shape m_part;
  Bnd_Box m_box;
  bool m_made = false;
};

// The box past the plane through `at` at right angles to `out`, `off` from
// it: 2 `reach` square on the plane, `reach` deep along `out`.
TopoDS_Shape box_past(const gp_Pnt& at, const gp_Dir& out, double reach, double off) {
  const gp_Ax2 frame(at, out);
  const gp_Pnt corner = at.Translated(gp_Vec(frame.XDirection()) * -reach + gp_Vec(frame.YDirection()) * -reach +
                                      gp_Vec(out) * off);
  return BRepPrimAPI_MakeBox(gp_Ax2(corner, out, frame.XDirection()), 2.0 * reach, 2.0 * reach, reach).Solid();
}

// The edge without its part within `trim` of one end (`at_start`: the end
// at its curve's first parameter, TopExp::FirstVertex's); null where it is
// not longer than twice that.
TopoDS_Edge without_end(const TopoDS_Edge& edge, bool at_start, double trim) {
  const double length = edge_length(edge);
  if (length <= 2.0 * trim) {
    return TopoDS_Edge();
  }
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  if (curve.IsNull()) {
    return TopoDS_Edge();
  }
  const double step = (last - first) * trim / length;
  BRepBuilderAPI_MakeEdge made(curve, at_start ? first + step : first, at_start ? last : last - step);
  return made.IsDone() ? made.Edge() : TopoDS_Edge();
}

// The material past a chain's end at `at` against a spherical end face
// `sphere` of `solid` (mitcad#2699, GitHub mitcad/Mitcad#803: the valley
// between two domes of a three-lobed body running into the third dome at
// the point where the three meet): where the face's material lies inside
// the sphere and the edge leaves it outward (`off`, a point of the edge
// just off the end), the ball within the box of half-side `reach` round
// the end. Taken off, the faces beside the edge end on the ball's surface
// across the whole section of the dressup, and the dressup ends on that
// surface as on an end plane; the ball's material put back cuts off what
// of the dressup runs into the dome. Null where the material lies outside
// the sphere (a dish), the edge runs into the ball or the box and the ball
// cannot be intersected.
TopoDS_Shape ball_past(const TopoDS_Shape& solid, const gp_Sphere& sphere, const gp_Pnt& at, const gp_Pnt& off,
                       double reach, double tolerance) {
  const gp_Pnt& centre = sphere.Location();
  const double radius = sphere.Radius();
  if (!(radius > 10.0 * tolerance) || at.Distance(centre) <= tolerance || off.Distance(centre) - radius <= 1.0e-9) {
    return TopoDS_Shape();
  }
  const gp_Dir in(gp_Vec(at, centre));
  // (The material inside the sphere: just inside it at the end, the body.)
  const gp_Pnt inside = at.Translated(gp_Vec(in) * std::max(1.0e-3 * radius, 100.0 * tolerance));
  if (BRepClass3d_SolidClassifier(solid, inside, tolerance).State() != TopAbs_IN) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(at.X() - reach, at.Y() - reach, at.Z() - reach),
                                               gp_Pnt(at.X() + reach, at.Y() + reach, at.Z() + reach))
                               .Shape();
  const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(centre, radius).Shape();
  BRepAlgoAPI_Common within(box, ball);
  if (!within.IsDone() || within.HasErrors() || within.Shape().IsNull()) {
    return TopoDS_Shape();
  }
  return within.Shape();
}

// The direction in which an edge leaves its vertex `v` (its tangent there,
// turned away from the edge's other end); none where it has no tangent or
// does not end at `v`.
std::optional<gp_Dir> tangent_away(const TopoDS_Edge& edge, const TopoDS_Vertex& v) {
  const bool at_first = TopExp::FirstVertex(edge).IsSame(v);
  if (!at_first && !TopExp::LastVertex(edge).IsSame(v)) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve curve(edge);
  gp_Pnt p;
  gp_Vec d;
  curve.D1(at_first ? curve.FirstParameter() : curve.LastParameter(), p, d);
  if (d.Magnitude() <= Precision::Confusion()) {
    return std::nullopt;
  }
  return gp_Dir(at_first ? d : d.Reversed());
}

// The plane a chain's end lies on where both faces of its edge `e` (`own`)
// go on across a straight crease each into a face beyond (`at_end`, the two
// other faces at the end `vertex`), at least one of them tangentially, and
// the edge carried on between those two faces (mitcad#3743, GitHub
// mitcad/Mitcad#1300: a sheet's rim ending at a bend line, where the cap
// runs on into the bend's cap and the side into the bend's side; the rim's
// tangent chain stops there where the sheet's side turns a little at the
// bend line, or Tangent Chain is off). The plane holds both creases (the
// bend line and the side's edge across the thickness); the result's normal
// points away from the edge, which leaves the plane at more than 30 degrees.
// None where the vertex has any other edge, the creases are not straight
// within `tolerance` or lie nearly along one line.
// (No crease plane: says why with MITCAD_TRACE_END_PLANES, the number the
// check's own in crease_end.)
std::optional<gp_Pln> no_crease_end(int why, int e) {
  if (tracing_end_planes()) {
    std::fprintf(stderr, "end planes: no crease plane at the end of edge %d, check %d\n", e, why);
  }
  return std::nullopt;
}

std::optional<gp_Pln> crease_end(const Shape& input, const detail::EdgeFaces& edge_faces, int e,
                                 const std::vector<int>& own, const std::vector<int>& at_end,
                                 const NCollection_List<TopoDS_Shape>& edges_here, const TopoDS_Vertex& vertex,
                                 double tolerance) {
  if (own.size() != 2 || at_end.size() != 2) {
    return no_crease_end(1, e);
  }
  const auto in = [](const std::vector<int>& list, int f) {
    return std::find(list.begin(), list.end(), f) != list.end();
  };
  std::vector<TopoDS_Edge> creases;
  std::vector<int> from;
  bool smooth = false;
  bool carried = false;
  for (const TopoDS_Shape& shape : edges_here) {
    const int i = input.edge_index(shape);
    if (i == e) {
      continue;
    }
    const std::vector<int> faces = i < 0 ? std::vector<int>() : edge_faces.at(i);
    if (faces.size() != 2 || faces[0] == faces[1]) {
      return no_crease_end(2, e);
    }
    if (in(at_end, faces[0]) && in(at_end, faces[1])) {
      // (The edge carried on beyond the end.)
      if (carried) {
        return no_crease_end(3, e);
      }
      carried = true;
      continue;
    }
    const int a = in(own, faces[0]) ? faces[0] : (in(own, faces[1]) ? faces[1] : -1);
    const int b = a == faces[0] ? faces[1] : faces[0];
    if (a < 0 || !in(at_end, b) || in(from, a)) {
      return no_crease_end(4, e);
    }
    const TopoDS_Edge& crease = TopoDS::Edge(shape);
    creases.push_back(crease);
    from.push_back(a);
    smooth = smooth || detail::is_smooth(crease, input.face(a), input.face(b));
  }
  if (creases.size() != 2 || !carried || !smooth) {
    return no_crease_end(creases.size() != 2 ? 5 : (!carried ? 6 : 7), e);
  }
  const std::optional<gp_Dir> first = tangent_away(creases[0], vertex);
  const std::optional<gp_Dir> second = tangent_away(creases[1], vertex);
  const std::optional<gp_Dir> along = tangent_away(TopoDS::Edge(input.edge(e)), vertex);
  if (!first || !second || !along) {
    return no_crease_end(8, e);
  }
  const gp_Vec normal = gp_Vec(*first).Crossed(gp_Vec(*second));
  // (Creases at less than about 6 degrees to each other span no plane.)
  if (normal.Magnitude() < 0.1) {
    return no_crease_end(9, e);
  }
  gp_Dir out(normal);
  const double leaves = gp_Vec(*along).Dot(gp_Vec(out));
  if (std::abs(leaves) < 0.5) {
    return no_crease_end(10, e);
  }
  if (leaves > 0.0) {
    out.Reverse();
  }
  const gp_Pnt at = BRep_Tool::Pnt(vertex);
  const gp_Pln plane(at, out);
  // (Both creases straight, on the plane all along.)
  for (const TopoDS_Edge& crease : creases) {
    const BRepAdaptor_Curve curve(crease);
    for (int k = 0; k <= 8; ++k) {
      const gp_Pnt p = curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 8.0);
      if (plane.Distance(p) > std::max(10.0 * tolerance, BRep_Tool::Tolerance(crease))) {
        if (tracing_end_planes()) {
          std::fprintf(stderr, "end planes: crease %.9g mm off the plane\n", plane.Distance(p));
        }
        return no_crease_end(11, e);
      }
    }
  }
  return plane;
}

// The farthest from the end `at` of the edge `e` that a ball of `radius`
// rolling along the edge touches its two faces (`own`, both planes or
// cylinders ruled along the edge's direction `out`; `from` and `creases`
// the creases at the end from each of them, wall_end): in the section at
// right angles to the edge at the end, each face a line or a circle, the
// ball's centre where the two offset by the radius cross (outwards where
// the edge is concave, inwards where it is convex) nearest the end, its
// contacts the feet on them (two_walls_end, mitcad#4033). None where they
// do not cross.
std::optional<double> ball_reach(const Shape& input, int e, const std::vector<int>& own, const std::vector<int>& from,
                                 const std::vector<TopoDS_Edge>& creases, const gp_Dir& out, const gp_Pnt& at,
                                 double radius) {
  const gp_Ax3 frame(at, out);
  const gp_Vec u(frame.XDirection());
  const gp_Vec v(frame.YDirection());
  const auto flat = [&](const gp_Vec& d) { return gp_XY(d.Dot(u), d.Dot(v)); };
  const TopoDS_Edge& edge = TopoDS::Edge(input.edge(e));
  const bool end_first =
      BRep_Tool::Pnt(TopExp::FirstVertex(edge)).Distance(at) <= BRep_Tool::Pnt(TopExp::LastVertex(edge)).Distance(at);
  struct Section {
    bool circle = false;
    gp_XY centre; // a circle's
    double r = 0.0;
    gp_XY normal; // out of the material at the end
    gp_XY into;   // from the end into the face
  };
  std::array<Section, 2> faces;
  for (std::size_t i = 0; i < 2; ++i) {
    Section& section = faces[i];
    const TopoDS_Face& face = input.face(own[i]);
    gp_XY normal = flat(gp_Vec(detail::normal_on_edge(face, edge, end_first ? 0.0 : 1.0)));
    const auto k = std::find(from.begin(), from.end(), own[i]);
    if (normal.Modulus() <= 1.0e-9 || k == from.end()) {
      return std::nullopt;
    }
    section.normal = normal / normal.Modulus();
    const BRepAdaptor_Curve crease(creases[static_cast<std::size_t>(k - from.begin())]);
    const bool at_first = crease.Value(crease.FirstParameter()).Distance(at) <=
                          crease.Value(crease.LastParameter()).Distance(at);
    gp_Pnt p;
    gp_Vec d;
    crease.D1(at_first ? crease.FirstParameter() : crease.LastParameter(), p, d);
    gp_XY into = flat(at_first ? d : d.Reversed());
    if (into.Modulus() <= 1.0e-9) {
      return std::nullopt;
    }
    section.into = into / into.Modulus();
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() == GeomAbs_Cylinder) {
      section.circle = true;
      section.centre = flat(gp_Vec(at, surface.Cylinder().Axis().Location()));
      section.r = surface.Cylinder().Radius();
    } else if (surface.GetType() != GeomAbs_Plane) {
      return std::nullopt;
    }
  }
  // (Concave where one face runs on into the air above the other.)
  const double s = faces[0].into * faces[1].normal > 0.0 ? 1.0 : -1.0;
  // The faces offset by the radius: a line (a point and its normal) or a
  // circle.
  std::array<gp_XY, 2> points;
  std::array<double, 2> radii{};
  for (std::size_t i = 0; i < 2; ++i) {
    const Section& section = faces[i];
    if (section.circle) {
      const double outward = section.normal * (gp_XY(0.0, 0.0) - section.centre) > 0.0 ? 1.0 : -1.0;
      points[i] = section.centre;
      radii[i] = section.r + s * outward * radius;
      if (radii[i] <= 1.0e-9) {
        return std::nullopt;
      }
    } else {
      points[i] = section.normal * (s * radius);
    }
  }
  std::vector<gp_XY> centres;
  const auto line_circle = [&](const gp_XY& on, const gp_XY& normal, const gp_XY& centre, double r) {
    const gp_XY along(-normal.Y(), normal.X());
    const gp_XY foot = on + along * ((centre - on) * along);
    const double away = (centre - foot).Modulus();
    if (away > r) {
      return;
    }
    const double half_chord = std::sqrt(r * r - away * away);
    centres.push_back(foot + along * half_chord);
    centres.push_back(foot - along * half_chord);
  };
  if (!faces[0].circle && !faces[1].circle) {
    // (Two lines: n0 . x = n0 . p0, n1 . x = n1 . p1.)
    const gp_XY& n0 = faces[0].normal;
    const gp_XY& n1 = faces[1].normal;
    const double det = n0.X() * n1.Y() - n0.Y() * n1.X();
    if (std::abs(det) <= 1.0e-12) {
      return std::nullopt;
    }
    const double c0 = n0 * points[0];
    const double c1 = n1 * points[1];
    centres.emplace_back((c0 * n1.Y() - c1 * n0.Y()) / det, (n0.X() * c1 - n1.X() * c0) / det);
  } else if (faces[0].circle != faces[1].circle) {
    const std::size_t line = faces[0].circle ? 1 : 0;
    const std::size_t circle = 1 - line;
    line_circle(points[line], faces[line].normal, points[circle], radii[circle]);
  } else {
    const gp_XY between = points[1] - points[0];
    const double d = between.Modulus();
    if (d <= 1.0e-12 || d > radii[0] + radii[1] || d < std::abs(radii[0] - radii[1])) {
      return std::nullopt;
    }
    const double a = (d * d + radii[0] * radii[0] - radii[1] * radii[1]) / (2.0 * d);
    const double h = std::sqrt(std::max(0.0, radii[0] * radii[0] - a * a));
    const gp_XY along = between / d;
    const gp_XY across(-along.Y(), along.X());
    centres.push_back(points[0] + along * a + across * h);
    centres.push_back(points[0] + along * a - across * h);
  }
  if (centres.empty()) {
    return std::nullopt;
  }
  gp_XY centre = centres.front();
  for (const gp_XY& c : centres) {
    if (c.Modulus() < centre.Modulus()) {
      centre = c;
    }
  }
  double farthest = 0.0;
  for (std::size_t i = 0; i < 2; ++i) {
    const Section& section = faces[i];
    gp_XY foot;
    if (section.circle) {
      const gp_XY from_centre = centre - section.centre;
      if (from_centre.Modulus() <= 1.0e-12) {
        return std::nullopt;
      }
      foot = section.centre + from_centre * (section.r / from_centre.Modulus());
    } else {
      foot = centre - section.normal * (centre * section.normal);
    }
    farthest = std::max(farthest, foot.Modulus());
  }
  return farthest;
}

// The end of a chain on two walls (wall_end, mitcad#4033): both faces at
// the end are planes the edge leaves, meeting along an edge of their own
// there (a concave crease between an earlier rounding of a bar's corner
// and the rounding of a boss standing on the bar's side, rounded in its
// turn: at each end of the crease the boss's flat end meets the bar's
// slanted side, four faces at the vertex, and the geometry kernel's
// rounding finds no single face to end on there). The chain is ended on
// the wall the edge leaves the more squarely (`plane`; none where both
// are left alike) and the dressup bounded by the other wall too, as a
// modeller builds it. Where the walls meet in a convex edge (the other
// wall's face lies before the wall), the gap between them over the other
// wall's face near the end is filled before the dressup (the wall's plane
// then covers the whole end) and the new material between the walls cut
// off after it; where they meet in a concave edge (the other wall's face
// lies past the wall), the material past the wall is taken off as for one
// wall and the dressup's part at the end continued through it up to the
// other wall after it. Either way its new material past the other wall's
// plane, before the wall, is cut off after it: the dressup ends on the
// other wall's plane wherever that lies before the wall (where the walls
// meet in a concave edge, also over the face the edge leaves squarely, as
// the bodies stored in the files hold it). Only where the edge is a straight line at right
// angles to the wall and both of its faces are ruled along it (a plane
// holding its direction, a cylinder round an axis along it): the dressup
// is then a prism along the edge, its continuation exact, and the faces
// the fill continues past the other wall are the same surfaces. Near the
// end: for a rounding (`rounding`, `contact` its radius) within `extent`
// times the farthest its ball touches the edge's faces from the end
// (ball_reach), else within `reach`; the regions keep clear so of the
// material further on (past a bar's slanted side, a ball's width or two
// away, the bar's whole section) and of the other chains' ends. None where
// the walls do not meet so.
std::optional<EndPlane> two_walls_end(const Shape& input, int e, const std::vector<int>& own,
                                      const std::vector<int>& from, const std::vector<int>& to,
                                      const std::vector<TopoDS_Edge>& creases, const std::array<int, 2>& walls,
                                      const gp_Pnt& at, const gp_Pnt& off, double reach, double contact,
                                      double extent, bool rounding, double tolerance) {
  const gp_Vec ahead(at, off);
  if (ahead.Magnitude() <= 1.0e-12 || own.size() != 2 || to.size() != creases.size()) {
    return std::nullopt;
  }
  const gp_Dir along(ahead);
  std::array<gp_Pln, 2> planes;
  for (std::size_t i = 0; i < 2; ++i) {
    const BRepAdaptor_Surface surface(input.face(walls[i]), false);
    if (surface.GetType() != GeomAbs_Plane) {
      trace_end_planes("two walls: a wall is not a plane, face", walls[i]);
      return std::nullopt;
    }
    planes[i] = surface.Plane();
  }
  const double square0 = std::abs(along.Dot(planes[0].Axis().Direction()));
  const double square1 = std::abs(along.Dot(planes[1].Axis().Direction()));
  if (std::abs(square0 - square1) < 1.0e-3) {
    trace_end_planes("two walls: the edge leaves both alike");
    return std::nullopt;
  }
  const std::size_t w = square0 > square1 ? 0 : 1;
  const std::size_t o = 1 - w;
  // (Away from the edge past each wall.)
  const auto away = [&](const gp_Pln& plane) {
    const gp_Dir normal = plane.Axis().Direction();
    return ahead.Dot(gp_Vec(normal)) > 0.0 ? normal.Reversed() : normal;
  };
  const gp_Dir out = away(planes[w]);
  const gp_Dir out_other = away(planes[o]);
  // (The edge a straight line at right angles to the wall.)
  const TopoDS_Edge& edge = TopoDS::Edge(input.edge(e));
  const BRepAdaptor_Curve curve(edge);
  const gp_Lin line(at, out);
  const double off_line = std::max(10.0 * tolerance, BRep_Tool::Tolerance(edge));
  for (int k = 0; k <= 8; ++k) {
    const gp_Pnt p = curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 8.0);
    if (line.Distance(p) > off_line) {
      trace_end_planes("two walls: the edge is not a line at right angles to the wall, off by", line.Distance(p));
      return std::nullopt;
    }
  }
  // (Both of its faces ruled along it.)
  for (const int f : own) {
    const BRepAdaptor_Surface surface(input.face(f), false);
    bool ruled = false;
    if (surface.GetType() == GeomAbs_Plane) {
      ruled = std::abs(surface.Plane().Axis().Direction().Dot(out)) <= 1.0e-9;
    } else if (surface.GetType() == GeomAbs_Cylinder) {
      ruled = std::abs(surface.Cylinder().Axis().Direction().Dot(out)) >= 1.0 - 1.0e-9;
    }
    if (!ruled) {
      trace_end_planes("two walls: a face of the edge is not ruled along it, face", f);
      return std::nullopt;
    }
  }
  // Which way the walls meet: a point of the crease into the other wall,
  // a tenth along it, past the wall (concave) or before it (convex).
  const auto into_other = std::find(to.begin(), to.end(), walls[o]);
  if (into_other == to.end()) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve crease(creases[static_cast<std::size_t>(into_other - to.begin())]);
  const double a = crease.FirstParameter();
  const double b = crease.LastParameter();
  const bool from_first = crease.Value(a).Distance(at) <= crease.Value(b).Distance(at);
  const gp_Pnt q = crease.Value(from_first ? a + 0.1 * (b - a) : b - 0.1 * (b - a));
  const double past = gp_Vec(at, q).Dot(gp_Vec(out));
  if (std::abs(past) <= 1.0e-6 * at.Distance(q)) {
    trace_end_planes("two walls: the other wall runs on in the wall's plane");
    return std::nullopt;
  }
  const bool concave = past > 0.0;
  // (Near the end.)
  double half = reach;
  if (rounding) {
    const std::optional<double> touches = ball_reach(input, e, own, from, creases, out, at, contact);
    if (!touches) {
      trace_end_planes("two walls: the ball between the edge's faces is not found");
      return std::nullopt;
    }
    half = std::min(reach, extent * *touches + 10.0 * tolerance);
  }
  const TopoDS_Shape box =
      BRepPrimAPI_MakeBox(gp_Pnt(at.X() - half, at.Y() - half, at.Z() - half),
                          gp_Pnt(at.X() + half, at.Y() + half, at.Z() + half))
          .Shape();
  const auto half_space = [&](const gp_Pln& plane, const gp_Dir& toward) {
    return BRepPrimAPI_MakeHalfSpace(BRepBuilderAPI_MakeFace(plane).Face(), at.Translated(gp_Vec(toward))).Solid();
  };
  const auto common = [](const TopoDS_Shape& first, const TopoDS_Shape& second) {
    if (first.IsNull() || second.IsNull()) {
      return TopoDS_Shape();
    }
    BRepAlgoAPI_Common both(first, second);
    if (!both.IsDone() || both.HasErrors()) {
      return TopoDS_Shape();
    }
    return both.Shape();
  };
  const TopoDS_Shape before_wall = half_space(planes[w], out.Reversed());
  EndPlane end;
  end.plane = planes[w];
  end.out = out;
  end.at = at;
  end.reach = half;
  end.continued = false;
  end.wall = true;
  end.edge = e;
  end.concave = concave;
  end.back = common(common(box, half_space(planes[o], out_other)), before_wall);
  if (end.back.IsNull()) {
    trace_end_planes("two walls: the region past the other wall is not found");
    return std::nullopt;
  }
  if (concave) {
    end.past = common(box, half_space(planes[w], out));
    end.onward = common(end.past, half_space(planes[o], out_other.Reversed()));
    if (end.past.IsNull() || end.onward.IsNull()) {
      trace_end_planes("two walls: the region past the wall is not found");
      return std::nullopt;
    }
  } else {
    // (The other wall's face near the end swept towards the wall up to it.)
    const TopoDS_Shape on_other = common(input.face(walls[o]), box);
    if (on_other.IsNull()) {
      trace_end_planes("two walls: the other wall's face near the end is not found");
      return std::nullopt;
    }
    BRepPrimAPI_MakePrism sweep(on_other, gp_Vec(out) * (4.0 * half));
    if (!sweep.IsDone()) {
      trace_end_planes("two walls: the gap between the walls is not swept");
      return std::nullopt;
    }
    end.fill = common(common(sweep.Shape(), box), before_wall);
    if (end.fill.IsNull() || std::abs(detail::volume_of(end.fill)) <= 0.0) {
      trace_end_planes("two walls: no gap between the walls");
      return std::nullopt;
    }
  }
  trace_end_planes(concave ? "two walls: concave, within" : "two walls: convex, within", half);
  return end;
}

// The end of a chain at a vertex where the edge's two faces (`own`) go on
// across a sharp crease each into two more faces (`at_end`), which meet
// along an edge of their own there, and the edge leaves exactly one of
// those two, a plane or a cylinder (the wall; mitcad#3941, GitHub
// mitcad/Mitcad#1356: one round extrusion on another, offset so that the
// upper one overhangs the lower one's rim; the concave arc where the upper
// one's side meets the lower one's top ends on the lower one's rim, where
// the lower one's side and the overhang's underside meet too. The arc
// lies in the underside's plane and leaves the lower one's side inwards).
// The geometry kernel's rounding finds no single face to end on there and
// leaves the body open at every size; ended on the wall's surface, that
// surface grown up past the rim to meet the rounding, as a modeller builds
// it. Its `past` the material past the wall's surface within `reach` of
// the end `at` (a box round it, less the wall's cylinder or beyond its
// plane), `off` a point of the edge just off the end; never `continued`.
// Where the edge leaves both, two planes, the end on two walls
// (two_walls_end, mitcad#4033). None where the vertex has any other edge
// or no such wall.
std::optional<EndPlane> wall_end(const Shape& input, const detail::EdgeFaces& edge_faces, int e,
                                 const std::vector<int>& own, const std::vector<int>& at_end,
                                 const NCollection_List<TopoDS_Shape>& edges_here, const gp_Pnt& at,
                                 const gp_Pnt& off, double reach, double contact, double extent, bool rounding,
                                 double tolerance) {
  if (own.size() != 2 || at_end.size() != 2) {
    return std::nullopt;
  }
  const auto in = [](const std::vector<int>& list, int f) {
    return std::find(list.begin(), list.end(), f) != list.end();
  };
  // (Two creases from the edge's faces, one each, to the two faces at the
  // end, one each, and the edge between those two.)
  std::vector<int> from;
  std::vector<int> to;
  std::vector<TopoDS_Edge> creases;
  bool carried = false;
  for (const TopoDS_Shape& shape : edges_here) {
    const int i = input.edge_index(shape);
    if (i == e) {
      continue;
    }
    const std::vector<int> faces = i < 0 ? std::vector<int>() : edge_faces.at(i);
    if (faces.size() != 2 || faces[0] == faces[1]) {
      trace_end_planes("wall: an edge at the end without two faces, faces", static_cast<double>(faces.size()));
      return std::nullopt;
    }
    if (in(at_end, faces[0]) && in(at_end, faces[1])) {
      if (carried) {
        trace_end_planes("wall: two edges between the faces at the end");
        return std::nullopt;
      }
      carried = true;
      continue;
    }
    const int a = in(own, faces[0]) ? faces[0] : (in(own, faces[1]) ? faces[1] : -1);
    const int b = a == faces[0] ? faces[1] : faces[0];
    if (a < 0 || !in(at_end, b) || in(from, a) || in(to, b) ||
        detail::is_smooth(TopoDS::Edge(shape), input.face(a), input.face(b))) {
      trace_end_planes("wall: not a sharp crease from an own face to a face at the end, own face", a);
      return std::nullopt;
    }
    from.push_back(a);
    to.push_back(b);
    creases.push_back(TopoDS::Edge(shape));
  }
  if (from.size() != 2 || !carried) {
    trace_end_planes("wall: creases from the edge's faces", static_cast<double>(from.size()));
    return std::nullopt;
  }
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(at.X() - reach, at.Y() - reach, at.Z() - reach),
                                               gp_Pnt(at.X() + reach, at.Y() + reach, at.Z() + reach))
                               .Shape();
  // (The edge leaves a wall at more than about 0.06 degrees: one it runs
  // on in, as the arc in the underside's plane, is none.)
  const double leaves = std::max(1.0e-9, 1.0e-3 * at.Distance(off));
  std::optional<EndPlane> found;
  int found_face = -1;
  for (const int f : at_end) {
    const BRepAdaptor_Surface surface(input.face(f), false);
    EndPlane end;
    end.at = at;
    end.reach = reach;
    end.continued = false;
    end.wall = true;
    end.edge = e;
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Dir normal = surface.Plane().Axis().Direction();
      const double side = gp_Vec(at, off).Dot(gp_Vec(normal));
      if (std::abs(side) <= leaves) {
        trace_end_planes("wall: the edge runs on in a plane at the end, off by", side);
        continue; // (The edge runs on in its plane: no wall.)
      }
      end.out = side > 0.0 ? normal.Reversed() : normal;
      end.plane = surface.Plane();
      const TopoDS_Face on_plane = BRepBuilderAPI_MakeFace(surface.Plane()).Face();
      const TopoDS_Shape half = BRepPrimAPI_MakeHalfSpace(on_plane, at.Translated(gp_Vec(end.out))).Solid();
      BRepAlgoAPI_Common within(box, half);
      if (!within.IsDone() || within.HasErrors() || within.Shape().IsNull()) {
        return std::nullopt;
      }
      end.past = within.Shape();
      end.planar = true;
    } else if (surface.GetType() == GeomAbs_Cylinder) {
      const gp_Cylinder cylinder = surface.Cylinder();
      const gp_Ax1 axis = cylinder.Axis();
      const gp_Lin line(axis);
      const double radius = cylinder.Radius();
      const double side = line.Distance(off) - radius;
      const double along = gp_Vec(axis.Location(), at).Dot(gp_Vec(axis.Direction()));
      const gp_Pnt foot = axis.Location().Translated(gp_Vec(axis.Direction()) * along);
      if (std::abs(side) <= leaves || foot.Distance(at) <= 1.0e-9) {
        trace_end_planes("wall: the edge runs on in a cylinder at the end, off by", side);
        continue;
      }
      // (Away from the edge: out of the cylinder where the edge leaves it
      // inwards.)
      const gp_Dir radial(gp_Vec(foot, at));
      end.out = side < 0.0 ? radial : radial.Reversed();
      end.plane = gp_Pln(at, end.out);
      // (The cylinder's solid along the whole box, its surface going round
      // the axis as the wall's does, from the same seam: the pieces the cut
      // leaves of the wall's surface then join into one face again. Made
      // with a frame of its own, the rod's surface could run the other way
      // round: one round extrusion's side, its axis downwards, stayed in two
      // faces at one end of the arc, four faces met there, and the kernel's
      // rounding and bevel found no edge between two of them, mitcad#3974.
      // A left-handed frame of the wall's is the right-handed one along the
      // reversed axis with the same X and Y.)
      const gp_Ax3& frame = cylinder.Position();
      const gp_Dir along_rod = frame.Direct() ? frame.Direction() : frame.Direction().Reversed();
      const gp_Pnt base = foot.Translated(gp_Vec(along_rod) * (-2.0 * reach));
      const TopoDS_Shape rod =
          BRepPrimAPI_MakeCylinder(gp_Ax2(base, along_rod, frame.XDirection()), radius, 4.0 * reach).Shape();
      TopoDS_Shape past;
      if (side < 0.0) {
        BRepAlgoAPI_Cut outside(box, rod);
        if (!outside.IsDone() || outside.HasErrors()) {
          return std::nullopt;
        }
        past = outside.Shape();
      } else {
        BRepAlgoAPI_Common inside(box, rod);
        if (!inside.IsDone() || inside.HasErrors()) {
          return std::nullopt;
        }
        past = inside.Shape();
      }
      if (past.IsNull()) {
        return std::nullopt;
      }
      end.past = past;
    } else {
      trace_end_planes("wall: a face at the end is neither a plane nor a cylinder, face", f);
      continue;
    }
    if (found) {
      // (Two walls, mitcad#4033.)
      trace_end_planes("wall: two walls at the end");
      return two_walls_end(input, e, own, from, to, creases, {found_face, f}, at, off, reach, contact, extent,
                           rounding, tolerance);
    }
    found = std::move(end);
    found_face = f;
  }
  return found;
}

// The wall ends on planar walls (wall_end) whose region past the wall
// touches a picked edge elsewhere (`banded`), that touch it only at other
// such ends once the region is cut back to a band (mitcad#4896): a hole's
// rim on a plate's underside with a rib under the plate across the hole,
// the rim two short arcs, each ending at both its ends against one of the
// rib's two walls (the rib's top is the hole's floor between them). The
// region past one wall holds the arc's other end, on the same wall, and
// the other arc, past the other wall, which faces this one. Each region is
// cut back to the side past each such facing wall (the band between the
// two walls, the rib's and the plate's material over it), and may then
// touch the picked edges at the ends on its own wall and on the facing
// walls only: taken off, it leaves each arc ending on a wall's plane at
// both ends, which the dressup ends on, the walls grown up over the
// bevels' ends, as modellers build it. The ends kept, each with its region
// so cut; none where a region touches a picked edge anywhere else.
std::vector<EndPlane> band_wall_ends(const std::vector<EndPlane>& banded, const TopoDS_Shape& picked,
                                     double tolerance) {
  std::vector<EndPlane> kept;
  constexpr double kParallel = 1.0 - 1.0e-9;
  for (std::size_t i = 0; i < banded.size(); ++i) {
    const EndPlane& end = banded[i];
    std::vector<gp_Pnt> allowed{end.at};
    TopoDS_Shape region = end.past;
    for (std::size_t j = 0; j < banded.size() && !region.IsNull(); ++j) {
      const EndPlane& other = banded[j];
      if (j == i) {
        continue;
      }
      // (How far past this end's plane the other end lies.)
      const double past = gp_Vec(end.at, other.at).Dot(gp_Vec(end.out));
      const double facing = other.out.Dot(end.out);
      if (facing >= kParallel && std::abs(past) <= 10.0 * tolerance) {
        // Another end on the same wall's plane.
        allowed.push_back(other.at);
      } else if (facing <= -kParallel && past > 10.0 * tolerance) {
        // A wall facing this one past it: the region cut back to the side
        // past that wall.
        const TopoDS_Face on_plane = BRepBuilderAPI_MakeFace(other.plane).Face();
        const TopoDS_Shape half =
            BRepPrimAPI_MakeHalfSpace(on_plane, other.at.Translated(gp_Vec(other.out))).Solid();
        BRepAlgoAPI_Common band(region, half);
        region = band.IsDone() && !band.HasErrors() ? band.Shape() : TopoDS_Shape();
        allowed.push_back(other.at);
      }
    }
    if (region.IsNull() || allowed.size() < 2) {
      if (tracing_end_planes()) {
        std::fprintf(stderr,
                     "end planes: band: no band past the wall at the end of edge %d at (%.6g, %.6g, %.6g)%s, %d "
                     "ends allowed\n",
                     end.edge, end.at.X(), end.at.Y(), end.at.Z(), region.IsNull() ? " (the cut failed)" : "",
                     static_cast<int>(allowed.size()));
      }
      continue;
    }
    BRepExtrema_DistShapeShape near_picked(region, picked);
    bool only = near_picked.IsDone();
    for (int k = 1; only && k <= near_picked.NbSolution(); ++k) {
      if (near_picked.Value() > tolerance) {
        break;
      }
      const gp_Pnt touch = near_picked.PointOnShape2(k);
      only = std::any_of(allowed.begin(), allowed.end(),
                         [&](const gp_Pnt& p) { return touch.Distance(p) <= 10.0 * tolerance; });
      if (!only && tracing_end_planes()) {
        std::fprintf(stderr, "end planes: band: the band past the wall at the end of edge %d touches at (%.6g, %.6g, %.6g)\n",
                     end.edge, touch.X(), touch.Y(), touch.Z());
      }
    }
    if (!only) {
      trace_end_planes("the band past the wall touches a picked edge elsewhere, edge", static_cast<double>(end.edge));
      continue;
    }
    trace_end_planes("a wall end with its region cut back to the band, edge", static_cast<double>(end.edge));
    EndPlane cut = end;
    cut.past = region;
    kept.push_back(std::move(cut));
  }
  return kept;
}

// The ends of the selected edges' (`owner`) chains where one face at the
// end beside the edge's own two is a plane the edge leaves, whose material
// past the plane within `extent` times `contact` of the end touches no
// selected edge but at that end (as ended_on_end_planes_within takes them);
// not in the `exact` form, also a dome's face the edge leaves, the ball
// past it (ball_past, mitcad#2699: its `plane` the sphere's tangent plane
// at the end, `out` towards the centre, never `continued`), and where two
// faces at the end go on from the edge's own across sharp creases, the
// plane or cylinder of the two that the edge leaves (wall_end,
// mitcad#3941: its `plane` the tangent plane at the end, the material past
// the wall's surface near the end, never `continued`).
// `exact` (mitcad#2545): the material past the plane a box set on the plane
// (box_past), and that it touches no selected edge but at the end measured
// on the other selected edges and on the edge less its part at the end
// (the box cut by the plane's half space and the distance to all the
// selected edges at once left out the end of a block's top edge against a
// narrower end face, a block beside it past the plane). `rounding`: the
// dressup a rounding, `contact` its radius (an end on two walls sized by
// its ball, two_walls_end). Throws the kernel's failures.
std::vector<EndPlane> end_planes(const Shape& input, const std::vector<int>& owner, double contact, double extent,
                                 double tolerance, bool exact = false, bool rounding = false) {
  const TopoDS_Shape& solid = input.occt();
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_at,
      faces_at;
  TopExp::MapShapesAndUniqueAncestors(solid, TopAbs_VERTEX, TopAbs_EDGE, edges_at);
  TopExp::MapShapesAndUniqueAncestors(solid, TopAbs_VERTEX, TopAbs_FACE, faces_at);
  const detail::EdgeFaces edge_faces(input);
  BRep_Builder builder;
  TopoDS_Compound picked;
  builder.MakeCompound(picked);
  for (int e = 0; e < input.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    if (owner[static_cast<std::size_t>(e)] >= 0) {
      builder.Add(picked, input.edge(e));
    }
  }
  std::vector<EndPlane> ends;
  // Wall ends whose region past the wall touches a picked edge elsewhere
  // (band_wall_ends, mitcad#4896).
  std::vector<EndPlane> banded;
  // (The exact form: the picked edges' boxes, made once, so that the
  // distance from a box past a plane is measured only to the edges whose
  // boxes come within the tolerance of it. An edge whose box lies farther
  // lies farther itself; the distances to a thread's turns, most of them
  // far from the end, were measured one by one for each end, mitcad#4855.)
  std::vector<std::optional<Bnd_Box>> picked_boxes(static_cast<std::size_t>(input.edge_count()));
  const auto apart_by_boxes = [&](const Bnd_Box& near, int other) {
    std::optional<Bnd_Box>& box = picked_boxes[static_cast<std::size_t>(other)];
    if (!box) {
      box.emplace();
      // (From its curve, never a mesh's polygon, which may cut across it.)
      BRepBndLib::Add(input.edge(other), *box, false);
    }
    return !box->IsVoid() && box->IsOut(near);
  };
  for (int e = 0; e < input.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    if (owner[static_cast<std::size_t>(e)] < 0) {
      continue;
    }
    const TopoDS_Edge& edge = TopoDS::Edge(input.edge(e));
    // (mitcad#5977) A closed edge has no end: its chain goes on through its
    // vertex into itself. The unique ancestors list it once at that vertex,
    // so it counted as a chain ending there at both its ends.
    if (TopExp::FirstVertex(edge).IsSame(TopExp::LastVertex(edge))) {
      continue;
    }
    const std::vector<int> own = edge_faces.at(e);
    const BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
      if (vertex.IsNull() || !edges_at.Contains(vertex) || !faces_at.Contains(vertex)) {
        continue;
      }
      int chained = 0;
      for (const TopoDS_Shape& other : edges_at.FindFromKey(vertex)) {
        const int i = input.edge_index(other);
        chained += i >= 0 && i < static_cast<int>(owner.size()) && owner[static_cast<std::size_t>(i)] >= 0 ? 1 : 0;
      }
      if (chained != 1) {
        continue;
      }
      std::vector<int> at_end;
      for (const TopoDS_Shape& face : faces_at.FindFromKey(vertex)) {
        const int f = input.face_index(face);
        if (f >= 0 && std::find(own.begin(), own.end(), f) == own.end() &&
            std::find(at_end.begin(), at_end.end(), f) == at_end.end()) {
          at_end.push_back(f);
        }
      }
      const gp_Pnt at = BRep_Tool::Pnt(vertex);
      if (tracing_end_planes()) {
        std::fprintf(stderr, "end planes: end of edge %d %s at (%.6g, %.6g, %.6g): %d faces beside its own, %d edges\n",
                     e, input.edge_name(e).c_str(), at.X(), at.Y(), at.Z(), static_cast<int>(at_end.size()),
                     edges_at.FindFromKey(vertex).Extent());
      }
      // (It touches the picked edges at the end only.)
      const auto touches_at_end_only = [&](const TopoDS_Shape& region) {
        BRepExtrema_DistShapeShape near_picked(region, picked);
        bool only = near_picked.IsDone();
        for (int i = 1; only && i <= near_picked.NbSolution(); ++i) {
          only = near_picked.Value() > tolerance || near_picked.PointOnShape2(i).Distance(at) <= 10.0 * tolerance;
          if (!only && tracing_end_planes()) {
            const gp_Pnt touch = near_picked.PointOnShape2(i);
            std::fprintf(stderr, "end planes: the region past the end of edge %d touches at (%.6g, %.6g, %.6g)\n", e,
                         touch.X(), touch.Y(), touch.Z());
          }
        }
        return only;
      };
      // Both of the edge's faces going on across a straight crease each,
      // one of them tangentially (a sheet's rim at a bend line, mitcad#3743):
      // the plane through the creases is the end plane, the material past it
      // near the end taken off as below. Not in the exact form, whose ends
      // are end faces the dressup ran past (ended_where_run_past).
      if (at_end.size() == 2 && !exact) {
        const std::optional<gp_Pln> crease =
            crease_end(input, edge_faces, e, own, at_end, edges_at.FindFromKey(vertex), vertex, tolerance);
        if (!crease) {
          // Else the two faces at the end going on from the edge's faces
          // across sharp creases, the edge leaving one of them, a plane or
          // a cylinder (a round extrusion's top arc where an extrusion on it
          // overhangs its rim, mitcad#3941): ended on that wall's surface,
          // the material past it near the end taken off as below.
          const bool from_first = vertex.IsSame(TopExp::FirstVertex(edge));
          const gp_Pnt off_end =
              curve.Value(from_first ? first + 1.0e-3 * (last - first) : last - 1.0e-3 * (last - first));
          std::optional<EndPlane> wall = wall_end(input, edge_faces, e, own, at_end, edges_at.FindFromKey(vertex),
                                                  at, off_end, extent * contact + 10.0 * tolerance, contact, extent,
                                                  rounding, tolerance);
          if (!wall) {
            trace_end_planes("no wall at the end of edge", static_cast<double>(e));
          } else if ((!wall->past.IsNull() && !touches_at_end_only(wall->past)) ||
                     (!wall->back.IsNull() && !touches_at_end_only(wall->back)) ||
                     (!wall->onward.IsNull() && !touches_at_end_only(wall->onward))) {
            trace_end_planes("the region past the wall touches a picked edge elsewhere, edge", static_cast<double>(e));
            // (Perhaps only at other ends on that wall or on a wall facing
            // it across a band: band_wall_ends, mitcad#4896.)
            if (wall->planar && wall->back.IsNull() && wall->onward.IsNull() && wall->fill.IsNull()) {
              banded.push_back(std::move(*wall));
            }
          } else {
            ends.push_back(std::move(*wall));
          }
          continue;
        }
        const gp_Dir out = crease->Axis().Direction();
        const double s = extent * contact + 10.0 * tolerance;
        const TopoDS_Face on_plane = BRepBuilderAPI_MakeFace(*crease).Face();
        const TopoDS_Shape half = BRepPrimAPI_MakeHalfSpace(on_plane, at.Translated(gp_Vec(out))).Solid();
        const TopoDS_Shape box =
            BRepPrimAPI_MakeBox(gp_Pnt(at.X() - s, at.Y() - s, at.Z() - s), gp_Pnt(at.X() + s, at.Y() + s, at.Z() + s))
                .Shape();
        BRepAlgoAPI_Common within(box, half);
        if (!within.IsDone() || !touches_at_end_only(within.Shape())) {
          trace_end_planes("the region past the crease plane touches a picked edge elsewhere, edge",
                           static_cast<double>(e));
          continue;
        }
        trace_end_planes("a crease plane at the end of edge", static_cast<double>(e));
        EndPlane end;
        end.plane = *crease;
        end.out = out;
        end.at = at;
        end.reach = s;
        end.past = within.Shape();
        end.continued = false;
        end.edge = e;
        end.crease = true;
        ends.push_back(std::move(end));
        continue;
      }
      if (at_end.size() != 1) {
        continue;
      }
      const TopoDS_Face& end_face = input.face(at_end.front());
      const BRepAdaptor_Surface surface(end_face, false);
      // (A point of the edge just off the end: the side the edge leaves
      // the end face to.)
      const bool at_first = vertex.IsSame(TopExp::FirstVertex(edge));
      const gp_Pnt off = curve.Value(at_first ? first + 1.0e-3 * (last - first) : last - 1.0e-3 * (last - first));
      if (surface.GetType() == GeomAbs_Sphere) {
        // A dome's face (mitcad#2699): the material past it the ball, near
        // the end (ball_past). Not in the exact form, whose box is set on a
        // plane.
        if (exact) {
          continue;
        }
        const double reach = extent * contact + 10.0 * tolerance;
        const TopoDS_Shape ball = ball_past(solid, surface.Sphere(), at, off, reach, tolerance);
        if (ball.IsNull() || !touches_at_end_only(ball)) {
          continue;
        }
        const gp_Dir in(gp_Vec(at, surface.Sphere().Location()));
        EndPlane end;
        end.plane = gp_Pln(at, in.Reversed());
        end.out = in;
        end.at = at;
        end.reach = reach;
        end.past = ball;
        end.continued = false;
        end.edge = e;
        ends.push_back(std::move(end));
        continue;
      }
      if (surface.GetType() != GeomAbs_Plane) {
        continue;
      }
      const gp_Pln plane = surface.Plane();
      const gp_Dir normal = plane.Axis().Direction();
      const double side = gp_Vec(at, off).Dot(gp_Vec(normal));
      if (std::abs(side) <= 1.0e-9) {
        continue;
      }
      // (The far side: away from the edge.)
      const gp_Pnt beyond = at.Translated(gp_Vec(normal) * (side > 0.0 ? -1.0 : 1.0));
      const double s = extent * contact + 10.0 * tolerance;
      TopoDS_Shape past;
      bool clear = true;
      if (exact) {
        past = box_past(at, gp_Dir(gp_Vec(at, beyond)), s, 0.0);
        // (Its box grown by the tolerance: what lies outside lies farther.)
        Bnd_Box near_past;
        BRepBndLib::Add(past, near_past, false);
        near_past.Enlarge(2.0 * tolerance);
        // (It touches the picked edges at the end only: the others not at
        // all, this one not past a stretch at its end. Whether they come
        // within the tolerance, not how far apart they are, mitcad#4855: the
        // distance to a thread's helix measures its whole length.)
        const detail::Proximity past_parts(past);
        for (int other = 0; clear && other < input.edge_count() && other < static_cast<int>(owner.size());
             ++other) {
          if (other == e || owner[static_cast<std::size_t>(other)] < 0 || apart_by_boxes(near_past, other)) {
            continue;
          }
          clear = !detail::within_distance(past_parts, detail::Proximity(input.edge(other)), tolerance);
        }
        if (clear) {
          const TopoDS_Edge rest = without_end(edge, at_first, 100.0 * tolerance);
          if (!rest.IsNull()) {
            clear = !detail::within_distance(past_parts, detail::Proximity(rest), tolerance);
          }
        }
      } else {
        const TopoDS_Face on_plane = BRepBuilderAPI_MakeFace(plane).Face();
        const TopoDS_Shape half = BRepPrimAPI_MakeHalfSpace(on_plane, beyond).Solid();
        const TopoDS_Shape box =
            BRepPrimAPI_MakeBox(gp_Pnt(at.X() - s, at.Y() - s, at.Z() - s), gp_Pnt(at.X() + s, at.Y() + s, at.Z() + s))
                .Shape();
        BRepAlgoAPI_Common within(box, half);
        if (!within.IsDone()) {
          continue;
        }
        past = within.Shape();
        clear = touches_at_end_only(past);
      }
      if (!clear) {
        continue;
      }
      // Whether the dressup goes on past the plane through the material
      // put back (mitcad#2330): the edge a line at right angles to the
      // plane, and the end face going on tangentially into a face beyond
      // near the end (an earlier concave rounding that the end face runs
      // into, GitHub #608: the material under the end face there is that
      // rounding's, and the dressup's walls run on down to it, as where it
      // was built first). Not where the material past the plane stands
      // across the end face (GitHub #353's shelf: the dressup ends against
      // it).
      bool continued = curve.GetType() == GeomAbs_Line &&
                       std::abs(std::abs(curve.Line().Direction().Dot(normal)) - 1.0) <= 1.0e-9;
      if (continued) {
        continued = false;
        for (TopExp_Explorer ex(end_face, TopAbs_EDGE); ex.More() && !continued; ex.Next()) {
          const TopoDS_Edge& side_edge = TopoDS::Edge(ex.Current());
          const int i = input.edge_index(side_edge);
          if (i < 0 || BRep_Tool::Degenerated(side_edge)) {
            continue;
          }
          for (const int f : edge_faces.at(i)) {
            if (f != at_end.front() && std::find(own.begin(), own.end(), f) == own.end() &&
                detail::is_smooth(side_edge, end_face, input.face(f)) &&
                BRepExtrema_DistShapeShape(side_edge, vertex).Value() <= s) {
              continued = true;
            }
          }
        }
      }
      EndPlane end;
      end.plane = plane;
      end.out = gp_Dir(gp_Vec(at, beyond));
      end.at = at;
      end.reach = s;
      end.past = past;
      end.continued = continued;
      end.edge = e;
      ends.push_back(std::move(end));
    }
  }
  for (EndPlane& end : band_wall_ends(banded, picked, tolerance)) {
    ends.push_back(std::move(end));
  }
  return ends;
}

// The faces of a result at an end on two walls (mitcad#4033) that no
// operation's history named: the gap filled between the walls, the
// dressup continued through the material put back and the cut past the
// other wall leave faces swept along the edge or cut on a wall's plane,
// each on the surface of a face of the dressed body (an earlier rounding's,
// a wall's or the dressup's own, grown out past the wall). Each is named
// after the nearest such face, as the faces the cut or the join makes
// where the material past narrow faces is filled (cut_out_again); a piece
// number ("#k") of that face's name is not taken over, finish() numbers the
// pieces again. Null where such a face lies on no named face's surface.
ShapePtr with_names_on_surfaces(const ShapePtr& result, const Shape& named, double tolerance) {
  if (!result) {
    return result;
  }
  std::vector<int> unnamed;
  for (int f = 0; f < result->face_count(); ++f) {
    if (result->face_names(f).empty()) {
      unnamed.push_back(f);
    }
  }
  if (unnamed.empty()) {
    return result;
  }
  try {
    OCC_CATCH_SIGNALS
    detail::FaceNamer namer(result->occt());
    for (int f = 0; f < result->face_count(); ++f) {
      if (!result->face_names(f).empty()) {
        namer.add(result->face(f), result->face_names(f), -1);
      }
    }
    for (const int f : unnamed) {
      const TopoDS_Face& face = result->face(f);
      // (A grid of points inside the face.)
      double u0 = 0.0;
      double u1 = 0.0;
      double v0 = 0.0;
      double v1 = 0.0;
      BRepTools::UVBounds(face, u0, u1, v0, v1);
      BRepTopAdaptor_FClass2d classifier(face, Precision::PConfusion());
      const BRepAdaptor_Surface surface(face);
      std::vector<gp_Pnt> points;
      constexpr int kGrid = 6;
      for (int i = 1; i < kGrid; ++i) {
        for (int j = 1; j < kGrid; ++j) {
          const gp_Pnt2d uv(u0 + (u1 - u0) * i / kGrid, v0 + (v1 - v0) * j / kGrid);
          if (classifier.Perform(uv) == TopAbs_IN) {
            points.push_back(surface.Value(uv.X(), uv.Y()));
          }
        }
      }
      if (points.empty()) {
        points.push_back(surface.Value(0.5 * (u0 + u1), 0.5 * (v0 + v1)));
      }
      int best = -1;
      double nearest = 0.0;
      for (int i = 0; i < named.face_count(); ++i) {
        if (named.face_names(i).empty()) {
          continue;
        }
        const double within =
            std::max({10.0 * tolerance, BRep_Tool::Tolerance(face), BRep_Tool::Tolerance(named.face(i))});
        const Handle(Geom_Surface) on = BRep_Tool::Surface(named.face(i));
        if (on.IsNull()) {
          continue;
        }
        bool all_on = true;
        for (const gp_Pnt& p : points) {
          GeomAPI_ProjectPointOnSurf projection(p, on);
          if (!projection.IsDone() || projection.NbPoints() == 0 || projection.LowerDistance() > within) {
            all_on = false;
            break;
          }
        }
        if (!all_on) {
          continue;
        }
        BRepExtrema_DistShapeShape distance(face, named.face(i));
        if (!distance.IsDone()) {
          continue;
        }
        if (best < 0 || distance.Value() < nearest) {
          best = i;
          nearest = distance.Value();
        }
      }
      if (best < 0) {
        return nullptr;
      }
      NameList names;
      for (const std::string& name : named.face_names(best)) {
        const std::size_t hash = name.rfind('#');
        const bool piece = hash != std::string::npos && name.rfind(')') < hash;
        names.push_back(piece ? name.substr(0, hash) : name);
      }
      namer.add(face, names, -1);
    }
    namer.set_unified(result->unified());
    namer.finish();
    ShapePtr out = namer.shape();
    if (out->face_count() != result->face_count()) {
      return nullptr;
    }
    out->copy_notes(*result);
    return out;
  } catch (const Standard_Failure&) {
    return nullptr;
  }
}

// A dressup of the selected edges (`owner`) whose chain ends against a
// planar face that does not reach across the dressup's section there
// (GitHub #353, mitcad#1819: a shelf standing out from a bore's wall, flush
// with the top, the rim's chamfer ending against the shelf's end wall,
// which lies on the bore's side of the wall while the bevel cuts into the
// wall, so that the geometry kernel finds no face to end the bevel on, at
// any size). Built as a modeller would: the bevel ends on that face's plane,
// the face grown out along its plane to meet it. The material past the
// plane near each such chain end (within a box of `extent` times the
// dressup's reach round the end) is taken off, so that a face on the plane
// covers the whole section; `build` dresses the edges on that body (the
// edges found again by their middles); the material is put back and the
// faces of one surface joined. Where the edge stands at right angles to the
// plane and the end face goes on tangentially into a face beyond near the
// end (a concave rounding the end face runs into, GitHub #608), the
// material is put back less the region the dressup took away continued past
// the plane (removal_continued, mitcad#2330): its walls run on through it. A chain end counts where one face at it
// beside the edge's own two is a plane, and the material past it touches
// no selected edge but at that end; outside the exact form also where that
// face is a dome's, the material past it the ball (ball_past, mitcad#2699:
// a valley between two domes rounded up to the point where it runs into a
// third). Null where there is no such end or the
// result is not one valid closed solid holding a face of the dressup
// (`generated`, its faces' names' start); never throws but for cancelling.
template <class Build>
ShapePtr ended_on_end_planes_within(const Shape& input, const std::vector<int>& owner, double contact,
                                    const std::string& generated, Build&& build, double extent,
                                    bool exact = false, const std::vector<EndPlane>* found = nullptr) {
  try {
    OCC_CATCH_SIGNALS
    const TopoDS_Shape& solid = input.occt();
    const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(solid, TopAbs_VERTEX));
    // The material past the end planes near the chains' ends, and the ends
    // where the dressup goes on past the plane through that material
    // (mitcad#2330).
    if (tracing_end_planes()) {
      std::fprintf(stderr, "end planes: try %s, extent %.9g, reach %.9g, %d faces\n", generated.c_str(), extent,
                   contact, input.face_count());
    }
    // (A rounding's faces are named <feature>:fillet(...).)
    const bool rounding = generated.find(":fillet(") != std::string::npos;
    // (`found`: these ends as the caller found them, for this extent and
    // form, not looked for again.)
    const std::vector<EndPlane> planes =
        found != nullptr ? *found : end_planes(input, owner, contact, extent, tolerance, exact, rounding);
    std::vector<TopoDS_Shape> pasts;
    std::vector<const EndPlane*> ends;
    // (Ends on two walls, mitcad#4033.)
    std::vector<const EndPlane*> two_walls;
    bool walled = false;
    bool creased = false;
    for (const EndPlane& end : planes) {
      if (!end.past.IsNull()) {
        pasts.push_back(end.past);
      }
      if (end.continued) {
        ends.push_back(&end);
      }
      if (!end.back.IsNull()) {
        two_walls.push_back(&end);
      }
      walled = walled || end.wall;
      creased = creased || end.crease;
    }
    const auto volume = [](const TopoDS_Shape& shape) { return std::abs(detail::volume_of(shape)); };
    trace_end_planes("ends", static_cast<double>(planes.size()));
    if (pasts.empty() && two_walls.empty()) {
      return nullptr;
    }
    // (One tool: the regions fused where they overlap.)
    TopoDS_Shape tool;
    for (const TopoDS_Shape& past : pasts) {
      if (tool.IsNull()) {
        tool = past;
        continue;
      }
      BRepAlgoAPI_Fuse fuse(tool, past);
      if (!fuse.IsDone()) {
        trace_end_planes("the regions past the ends do not fuse");
        return nullptr;
      }
      tool = fuse.Shape();
    }
    ShapePtr cleared_body = std::make_shared<Shape>(input);
    std::vector<ShapePtr> back_pieces;
    if (!tool.IsNull()) {
      const Shape cutter(tool);
      const BooleanResult cleared = boolean(BooleanOp::Cut, {&input}, cutter);
      // (The material past the planes, put back after the dressup.)
      const BooleanResult taken = boolean(BooleanOp::Intersect, {&input}, cutter);
      // (At wall ends the regions past both ends of a chain may meet across
      // the body and cut a piece of it off: the overhang beyond the boxes of
      // an extrusion standing on a round one's rim, mitcad#4108. The dressup
      // runs on the piece that holds every picked edge; the others go back
      // with the material taken off, after it: the checks below hold them as
      // that material, none of the dressup may reach into them.)
      std::size_t holder = 0;
      bool one_piece = cleared.pieces.size() == 1;
      if (!one_piece && walled && !taken.pieces.empty()) {
        std::size_t holding = 0;
        for (std::size_t p = 0; p < cleared.pieces.size(); ++p) {
          const TopoDS_Shape& piece = cleared.pieces[p].shape->occt();
          bool all = true;
          for (int e = 0; all && e < input.edge_count() && e < static_cast<int>(owner.size()); ++e) {
            if (owner[static_cast<std::size_t>(e)] < 0) {
              continue;
            }
            const TopoDS_Vertex at_middle =
                BRepBuilderAPI_MakeVertex(middle_of(TopoDS::Edge(input.edge(e)))).Vertex();
            BRepExtrema_DistShapeShape on_piece(at_middle, piece);
            all = on_piece.IsDone() && on_piece.Value() <= 10.0 * tolerance;
          }
          if (all) {
            holder = p;
            ++holding;
          }
        }
        one_piece = holding == 1;
      }
      if (!one_piece || taken.pieces.empty()) {
        trace_end_planes("pieces of the cleared body", static_cast<double>(cleared.pieces.size()));
        trace_end_planes("pieces taken off", static_cast<double>(taken.pieces.size()));
        return nullptr;
      }
      if (cleared.pieces.size() != 1) {
        trace_end_planes("pieces cut off the cleared body, put back", static_cast<double>(cleared.pieces.size() - 1));
      }
      cleared_body = cleared.pieces[holder].shape;
      for (const BooleanPiece& piece : taken.pieces) {
        back_pieces.push_back(piece.shape);
      }
      // (The pieces cut off the cleared body after the material taken off,
      // which joins them to the dressed body, mitcad#4108.)
      for (std::size_t p = 0; p < cleared.pieces.size(); ++p) {
        if (p != holder) {
          back_pieces.push_back(cleared.pieces[p].shape);
        }
      }
    }
    // (At an end on two walls meeting in a convex edge, the gap between
    // them filled, mitcad#4033.)
    for (const EndPlane* end : two_walls) {
      if (end->fill.IsNull()) {
        continue;
      }
      const BooleanResult filled = boolean(BooleanOp::Join, {cleared_body.get()}, Shape(end->fill));
      if (filled.pieces.size() != 1) {
        trace_end_planes("pieces where the gap between two walls is filled", static_cast<double>(filled.pieces.size()));
        return nullptr;
      }
      cleared_body = filled.pieces.front().shape;
    }
    const Shape& body = *cleared_body;
    trace_end_planes("faces of the cleared body", static_cast<double>(body.face_count()));
    // The picked edges on that body, found by their middles.
    std::vector<int> moved(static_cast<std::size_t>(body.edge_count()), -1);
    // (Picked edges found as pieces of an edge of the body: that edge and
    // the picked edge, mitcad#5077.)
    std::vector<std::pair<int, int>> joined_pieces;
    for (int e = 0; e < input.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      if (owner[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      const gp_Pnt m = middle_of(TopoDS::Edge(input.edge(e)));
      int found = -1;
      for (int i = 0; i < body.edge_count() && found < 0; ++i) {
        if (!BRep_Tool::Degenerated(TopoDS::Edge(body.edge(i))) &&
            middle_of(TopoDS::Edge(body.edge(i))).Distance(m) <= 10.0 * tolerance) {
          found = i;
        }
      }
      // (Else the edge between the same two ends through that middle: the
      // join of the faces of one surface after the cut may give a B-spline
      // edge other parameters, mitcad#3941.)
      if (found < 0) {
        const TopoDS_Edge& picked = TopoDS::Edge(input.edge(e));
        const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(picked));
        const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(picked));
        const TopoDS_Vertex at_middle = BRepBuilderAPI_MakeVertex(m).Vertex();
        for (int i = 0; i < body.edge_count() && found < 0; ++i) {
          const TopoDS_Edge& candidate = TopoDS::Edge(body.edge(i));
          if (BRep_Tool::Degenerated(candidate)) {
            continue;
          }
          const gp_Pnt c = BRep_Tool::Pnt(TopExp::FirstVertex(candidate));
          const gp_Pnt d = BRep_Tool::Pnt(TopExp::LastVertex(candidate));
          const double near = 10.0 * tolerance;
          if (!((c.Distance(a) <= near && d.Distance(b) <= near) || (c.Distance(b) <= near && d.Distance(a) <= near))) {
            continue;
          }
          BRepExtrema_DistShapeShape through(at_middle, candidate);
          if (through.IsDone() && through.Value() <= near) {
            found = i;
          }
        }
      }
      // (Else an edge of the body that the picked edge is a piece of: where
      // a chain's edge was split at a vertex of a closed face's seam (a
      // hole's rim on the far side of a rib across the hole, the hole's
      // seam on that arc), the cut takes the face's part between the walls
      // away, the face is no longer closed and the merge after the cut
      // drops the seam and joins the pieces into one edge, mitcad#5077.)
      bool piece = false;
      if (found < 0) {
        found = whole_of_piece(body, TopoDS::Edge(input.edge(e)), 10.0 * tolerance);
        piece = found >= 0;
      }
      if (found < 0) {
        trace_end_planes("a picked edge is not found on the cleared body", static_cast<double>(e));
        return nullptr;
      }
      if (piece) {
        if (moved[static_cast<std::size_t>(found)] >= 0 &&
            moved[static_cast<std::size_t>(found)] != owner[static_cast<std::size_t>(e)]) {
          trace_end_planes("pieces of one edge of the cleared body in two sets, edge", static_cast<double>(e));
          return nullptr;
        }
        joined_pieces.emplace_back(found, e);
      }
      moved[static_cast<std::size_t>(found)] = owner[static_cast<std::size_t>(e)];
    }
    // (An edge of the body found as the whole of picked pieces is made of
    // those pieces only: else the dressup would run on along an edge not
    // picked. The face the dressup makes on it is named after its first
    // piece, as the input names it.)
    std::vector<std::pair<std::string, std::string>> piece_names;
    for (std::size_t k = 0; k < joined_pieces.size(); ++k) {
      const int whole = joined_pieces[k].first;
      bool first = true;
      double length = 0.0;
      int count = 0;
      std::vector<int> group;
      for (std::size_t j = 0; j < joined_pieces.size(); ++j) {
        if (joined_pieces[j].first == whole) {
          first = first && j >= k;
          length += edge_length(TopoDS::Edge(input.edge(joined_pieces[j].second)));
          ++count;
          group.push_back(joined_pieces[j].second);
        }
      }
      if (!first) {
        continue;
      }
      // (Only pieces split at a closed face's seam, as above: else the
      // route leaves them, as before mitcad#5077.)
      if (!pieces_meet_at_seams(input, group)) {
        trace_end_planes("picked pieces joined on the cleared body do not meet at a seam, edge", static_cast<double>(whole));
        return nullptr;
      }
      const double whole_length = edge_length(TopoDS::Edge(body.edge(whole)));
      if (std::abs(whole_length - length) > 10.0 * tolerance * count) {
        trace_end_planes("an edge of the cleared body is longer than its picked pieces by", whole_length - length);
        return nullptr;
      }
      const std::string& own = body.edge_name(whole);
      const std::string& theirs = input.edge_name(joined_pieces[k].second);
      if (!own.empty() && !theirs.empty() && own != theirs) {
        piece_names.emplace_back(own, theirs);
      }
      if (tracing_end_planes()) {
        std::fprintf(stderr, "end planes: %d picked pieces joined into edge %d of the cleared body\n", count, whole);
      }
    }
    ShapePtr dressed;
    try {
      dressed = build(body, moved);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception& error) {
      if (tracing_end_planes()) {
        std::fprintf(stderr, "end planes: the dressup of the cleared body fails: %s\n", error.what());
      }
      throw;
    }
    if (!dressed) {
      trace_end_planes("the dressup of the cleared body gives nothing");
      return nullptr;
    }
    // The material put back, less the region the dressup took away continued
    // past the plane where it goes on through it (mitcad#2330: Fillet1 of
    // GitHub #608's design after Fillet2 left Fillet2's rounding standing
    // out past its own as a lip, a step at its foot, which the other order
    // did not have).
    for (const EndPlane* end : ends) {
      const std::optional<ShapePtr> on_past =
          detail::removal_continued(body, *dressed, end->plane, end->out, 2.0 * end->reach);
      if (!on_past) {
        return nullptr;
      }
      if (!*on_past) {
        continue;
      }
      std::vector<ShapePtr> kept;
      for (const ShapePtr& piece : back_pieces) {
        const BooleanResult less = boolean(BooleanOp::Cut, {piece.get()}, **on_past);
        if (less.touched.empty() || !less.touched.front()) {
          kept.push_back(piece);
          continue;
        }
        for (const BooleanPiece& part : less.pieces) {
          kept.push_back(part.shape);
        }
      }
      back_pieces = std::move(kept);
    }
    // At an end on two walls meeting in a concave edge (mitcad#4033), the
    // dressup's part at the end continued through the material put back
    // up to the other wall: its section on the wall's plane swept on past
    // the plane (the dressup a prism along the edge there), within the
    // region between the walls near the end, less the input's material.
    for (const EndPlane* end : two_walls) {
      if (!end->concave) {
        continue;
      }
      const BooleanResult added = boolean(BooleanOp::Cut, {dressed.get()}, body);
      BRep_Builder builder;
      TopoDS_Compound own_material;
      builder.MakeCompound(own_material);
      for (const BooleanPiece& piece : added.pieces) {
        builder.Add(own_material, piece.shape->occt());
      }
      TopoDS_Compound section;
      builder.MakeCompound(section);
      bool any = false;
      for (TopExp_Explorer ex(own_material, TopAbs_FACE); ex.More(); ex.Next()) {
        const TopoDS_Face& face = TopoDS::Face(ex.Current());
        const BRepAdaptor_Surface surface(face, false);
        if (surface.GetType() != GeomAbs_Plane ||
            std::abs(std::abs(surface.Plane().Axis().Direction().Dot(end->out)) - 1.0) > 1.0e-9 ||
            end->plane.Distance(surface.Plane().Location()) > 10.0 * tolerance) {
          continue;
        }
        builder.Add(section, face);
        any = true;
      }
      if (!any) {
        continue;
      }
      BRepPrimAPI_MakePrism sweep(section, gp_Vec(end->out) * (4.0 * end->reach));
      if (!sweep.IsDone()) {
        trace_end_planes("two walls: the dressup's section at the end is not swept");
        return nullptr;
      }
      BRepAlgoAPI_Common within(sweep.Shape(), end->onward);
      if (!within.IsDone() || within.HasErrors()) {
        trace_end_planes("two walls: the dressup continued is not found");
        return nullptr;
      }
      BRepAlgoAPI_Cut fresh(within.Shape(), solid);
      if (!fresh.IsDone() || fresh.HasErrors()) {
        trace_end_planes("two walls: the dressup continued is not found");
        return nullptr;
      }
      if (volume(fresh.Shape()) > 1.0e-9 * std::max(1.0, volume(solid))) {
        back_pieces.push_back(std::make_shared<Shape>(fresh.Shape()));
      }
    }
    double put_back = 0.0;
    ShapePtr made = dressed;
    for (const ShapePtr& piece : back_pieces) {
      put_back += volume(piece->occt());
      const BooleanResult back = boolean(BooleanOp::Join, {made.get()}, *piece);
      if (back.pieces.size() != 1) {
        trace_end_planes("pieces where the material is put back", static_cast<double>(back.pieces.size()));
        return nullptr;
      }
      made = back.pieces.front().shape;
    }
    // At an end on two walls (mitcad#4033), the new material past the other
    // wall and before the wall near the end cut off: the gap filled where
    // the walls meet in a convex edge, and the dressup's part past the
    // other wall (the dressup ends on the other wall's plane where that
    // lies before the wall: so the bodies stored in the files hold it).
    TopoDS_Shape recut;
    for (const EndPlane* end : two_walls) {
      BRepAlgoAPI_Cut fresh(end->back, solid);
      if (!fresh.IsDone() || fresh.HasErrors()) {
        trace_end_planes("two walls: the region between the walls is not found");
        return nullptr;
      }
      if (recut.IsNull()) {
        recut = fresh.Shape();
        continue;
      }
      BRepAlgoAPI_Fuse fuse(recut, fresh.Shape());
      if (!fuse.IsDone() || fuse.HasErrors()) {
        trace_end_planes("two walls: the regions between the walls do not fuse");
        return nullptr;
      }
      recut = fuse.Shape();
    }
    double cut_off = 0.0;
    if (!recut.IsNull()) {
      BRepAlgoAPI_Common in_dressed(dressed->occt(), recut);
      if (!in_dressed.IsDone() || in_dressed.HasErrors()) {
        trace_end_planes("two walls: the dressup's part between the walls is not found");
        return nullptr;
      }
      cut_off = volume(in_dressed.Shape());
      const BooleanResult less = boolean(BooleanOp::Cut, {made.get()}, Shape(recut));
      if (less.pieces.size() != 1) {
        trace_end_planes("two walls: pieces where the gap is cut off", static_cast<double>(less.pieces.size()));
        return nullptr;
      }
      made = less.pieces.front().shape;
    }
    // (Its made faces named after the input's edges, not the body's; at an
    // end on two walls the faces no history named first named after the
    // dressed body's faces they lie on.)
    ShapePtr joined = detail::join_same_surfaces(made);
    if (!two_walls.empty()) {
      joined = with_names_on_surfaces(joined, *dressed, tolerance);
      if (!joined) {
        trace_end_planes("two walls: a face lies on no named face's surface");
        return nullptr;
      }
    }
    ShapePtr result = with_input_names(with_renames(joined, piece_names), body, input);
    if (!result) {
      trace_end_planes("the faces of one surface do not join");
      return nullptr;
    }
    int solids = 0;
    for (TopExp_Explorer ex(result->occt(), TopAbs_SOLID); ex.More(); ex.Next()) {
      ++solids;
    }
    const bool valid = BRepCheck_Analyzer(result->occt()).IsValid();
    const bool closed = closed_solids(result->occt());
    const bool holds = holds_made_face(*result, generated);
    if (solids != 1 || !valid || !closed || !holds) {
      trace_end_planes("solids", static_cast<double>(solids));
      trace_end_planes("valid", valid ? 1.0 : 0.0);
      trace_end_planes("closed", closed ? 1.0 : 0.0);
      trace_end_planes("holds a face of the dressup", holds ? 1.0 : 0.0);
      return nullptr;
    }
    const double whole = volume(solid);
    // At an end on a wall (wall_end, mitcad#3941) the dressup may go on a
    // little past the edge's end into the region taken off (where the faces
    // beside the edge meet the wall at an obtuse angle, the rounding's
    // section at the end lies inside the wall): that part of it lies in the
    // material put back, which holds it. Any other material it has there
    // would hang past the wall: then it does not count.
    double overlap = 0.0;
    if (walled) {
      double past_walls = 0.0;
      if (!tool.IsNull()) {
        const TopoDS_Shape in_tool = untouched_boolean<BRepAlgoAPI_Common>(dressed->occt(), tool);
        if (in_tool.IsNull()) {
          trace_end_planes("the dressup's part past the walls is not found");
          return nullptr;
        }
        past_walls = volume(in_tool);
      }
      for (const ShapePtr& piece : back_pieces) {
        const TopoDS_Shape in_piece = untouched_boolean<BRepAlgoAPI_Common>(dressed->occt(), piece->occt());
        if (in_piece.IsNull()) {
          trace_end_planes("the dressup's part in the material put back is not found");
          return nullptr;
        }
        overlap += volume(in_piece);
      }
      if (std::abs(past_walls - overlap) > 1.0e-6 * std::max(1.0, whole)) {
        trace_end_planes("the dressup hangs past a wall by", past_walls - overlap);
        return nullptr;
      }
    }
    // At an end on a wall the result is compared with the dressed body
    // where they differ only: none of the dressed body lost (but for its
    // new material between two walls cut off, mitcad#4033), and the
    // material put back added less what of it the dressup holds already.
    // (Not by the whole bodies' volumes: over a free-form outline whose
    // faces the wall's region cuts, their integration differs by more than
    // the 1e-6 allowed, from about 0.05 mm3 with the default integration to
    // several mm3 with the adaptive one, mitcad#3941; the parts that differ
    // are small, their volumes exact enough.) The same at an end on the
    // plane through two creases (crease_end, mitcad#3743): the region past
    // it there may cut a bend's free-form side (a sheet's rim, Tangent Chain
    // off, ending where the rim runs on into the next bend), and the
    // dressup stays on the edge's side of the plane, its overlap none.
    if (walled || creased) {
      const TopoDS_Shape lost = untouched_boolean<BRepAlgoAPI_Cut>(dressed->occt(), result->occt());
      const TopoDS_Shape added = untouched_boolean<BRepAlgoAPI_Cut>(result->occt(), dressed->occt());
      if (lost.IsNull() || added.IsNull()) {
        trace_end_planes("the result is not compared with the dressed body");
        return nullptr;
      }
      const double gone = volume(lost);
      const double gained = volume(added);
      if (tracing_end_planes()) {
        std::fprintf(stderr, "end planes: volumes: put back %.9g, overlap %.9g, added %.9g, lost %.9g, cut off %.9g\n",
                     put_back, overlap, gained, gone, cut_off);
      }
      const double allowed = 1.0e-6 * std::max(1.0, whole);
      if (std::abs(gone - cut_off) > allowed || std::abs(gained - (put_back - overlap)) > allowed) {
        trace_end_planes("the material put back is off by", gained - (put_back - overlap) - (gone - cut_off));
        return nullptr;
      }
      result->copy_notes(*dressed);
      trace_end_planes("built, extent", extent);
      return result;
    }
    // (The result is the dressed body and the material put back together,
    // by volume within 1e-6 of the input's; without an end going on past
    // its plane that material is what was taken off; less what of it the
    // dressup holds already.)
    const double expected =
        volume(dressed->occt()) + (ends.empty() ? whole - volume(body.occt()) : put_back) - overlap;
    const double got = volume(result->occt());
    if (std::abs(got - expected) > 1.0e-6 * std::max(1.0, whole)) {
      trace_end_planes("the volume is off by", got - expected);
      return nullptr;
    }
    result->copy_notes(*dressed);
    trace_end_planes("built, extent", extent);
    return result;
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception& error) {
    if (tracing_end_planes()) {
      std::fprintf(stderr, "end planes: failed: %s\n", error.what());
    }
    return nullptr;
  } catch (...) {
    trace_end_planes("failed");
    return nullptr;
  }
}
// ended_on_end_planes_within with the material past the planes taken off
// within 1.5, 2.2 and then 3 times the dressup's reach of the chain's end:
// any box that holds the dressup's section on the plane gives the same
// shape; where the faces it cuts (a thread's flanks past a bore's rim) do
// not join again, another may (GitHub #353's owner case: a bevel of 2 and
// 2.2 mm built with the smaller boxes, one of 2.7 mm with the largest).
// `at_first`: the ends of the first extent (1.5) in the `exact` form as the
// caller found them (ended_where_run_past), not looked for again. Each
// extent's end is marked in the try being timed (mark_try, mitcad#4855).
template <class Build>
ShapePtr ended_on_end_planes(const Shape& input, const std::vector<int>& owner, double contact,
                             const std::string& generated, Build&& build, bool exact = false,
                             const std::vector<EndPlane>* at_first = nullptr) {
  constexpr double kExtents[3] = {1.5, 2.2, 3.0};
  constexpr const char* kExtentWords[3] = {"1.5", "2.2", "3"};
  for (int i = 0; i < 3; ++i) {
    ShapePtr ended = ended_on_end_planes_within(input, owner, contact, generated, build, kExtents[i], exact,
                                                i == 0 ? at_first : nullptr);
    mark_try(std::string("ended on the end planes within ") + kExtentWords[i] + (ended ? ": built" : ": none"));
    if (ended) {
      return ended;
    }
  }
  return nullptr;
}

// Whether an edge of the body past the end's plane, near the end, lies on
// the end's edge's own line, circle or ellipse carried on (a rim's arc on
// the far side of a notch across it, which the rounding of the arc before
// the notch runs on to as the kernel builds it, port patch 0260,
// mitcad#307): then the dressup going on past the plane is meant.
bool runs_on_own_curve(const Shape& input, const EndPlane& end, double tolerance) {
  if (end.edge < 0) {
    return false;
  }
  const TopoDS_Edge& edge = TopoDS::Edge(input.edge(end.edge));
  const BRepAdaptor_Curve own(edge);
  const GeomAbs_CurveType type = own.GetType();
  if (type != GeomAbs_Line && type != GeomAbs_Circle && type != GeomAbs_Ellipse) {
    return false;
  }
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> carried = BRep_Tool::Curve(edge, first, last);
  if (carried.IsNull()) {
    return false;
  }
  const double close = 10.0 * tolerance;
  const auto on_own = [&](const gp_Pnt& p) {
    if (type == GeomAbs_Line) {
      return own.Line().Distance(p) <= close;
    }
    if (type == GeomAbs_Circle) {
      return own.Circle().Distance(p) <= close;
    }
    GeomAPI_ProjectPointOnCurve projected(p, carried);
    return projected.NbPoints() > 0 && projected.LowerDistance() <= close;
  };
  const TopoDS_Shape past = box_past(end.at, end.out, end.reach, 0.0);
  for (int e = 0; e < input.edge_count(); ++e) {
    const TopoDS_Edge& other = TopoDS::Edge(input.edge(e));
    if (e == end.edge || BRep_Tool::Degenerated(other)) {
      continue;
    }
    const BRepAdaptor_Curve curve(other);
    if (curve.GetType() != type) {
      continue;
    }
    const double a = curve.FirstParameter();
    const double b = curve.LastParameter();
    if (!on_own(curve.Value(a)) || !on_own(curve.Value(b)) || !on_own(curve.Value(0.5 * (a + b)))) {
      continue;
    }
    BRepExtrema_DistShapeShape near_past(past, other);
    if (near_past.IsDone() && near_past.Value() <= tolerance) {
      return true;
    }
  }
  return false;
}

// The rounding rebuilt to end on the end planes (`rebuilt`, ended_where_run_past)
// with the names the geometry kernel's own build of it (`kernel`) gives its
// faces (mitcad#2585). The rebuild takes the material past the plane off,
// dresses the rest and puts the material back: each boolean step indexes the
// pieces of a face it parts, so that faces the rounding parts or leaves
// whole far from its end came out with an extra piece index (a loft's side
// split by the rounding "#0#0" and "#0#1" where the kernel's build has "#0"
// and "#1"). The items after it, which name the kernel's faces (the
// reported nut's next rounding and the roundings after it), then found
// another piece or none. Each face takes the names of the kernel's face it
// lies in (carry_by_containment); a face larger than the kernel's (one the
// kernel cut into past the plane) those of the one kernel's face that most
// of its inner points lie on (most_on). Not the names of every kernel's
// face on its surface (carry_by_surface): the side's two pieces, each
// larger than the kernel's where the kernel cut into it, then each held
// both "#0" and "#1", which finish() indexed again ("#0#0" and "#0#1", the
// 0.75.0 release check). A face the kernel's build has no counterpart for
// keeps its own names, those no other face holds; such a face must be the
// bare end left beside the rounding's end: it touches the material past
// one of the end planes (`ends`, within twice its reach of the end, as
// ended_on_end_planes takes it off at the most). Null where one lies away
// from the ends (the rebuild changed the rounding elsewhere) or where the
// naming fails; never throws but for cancelling.
ShapePtr with_kernel_names(const ShapePtr& rebuilt, const Shape& kernel, const std::vector<EndPlane>& ends,
                           double tolerance);

// The kernel's face (index) that most of a grid of points inside `face`
// lie on, within `within`; -1 where none or where two hold as many
// (with_kernel_names).
int most_on(const TopoDS_Face& face, const Shape& kernel, double within) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  BRepTopAdaptor_FClass2d classifier(face, Precision::PConfusion());
  const BRepAdaptor_Surface surface(face);
  std::vector<gp_Pnt> points;
  constexpr int kGrid = 6;
  for (int i = 1; i < kGrid; ++i) {
    for (int j = 1; j < kGrid; ++j) {
      const gp_Pnt2d uv(u0 + (u1 - u0) * i / kGrid, v0 + (v1 - v0) * j / kGrid);
      if (classifier.Perform(uv) == TopAbs_IN) {
        points.push_back(surface.Value(uv.X(), uv.Y()));
      }
    }
  }
  if (points.empty()) {
    return -1;
  }
  Bnd_Box near;
  for (const gp_Pnt& p : points) {
    near.Add(p);
  }
  near.Enlarge(within);
  int best = -1;
  int best_hits = 0;
  bool tied = false;
  for (int i = 0; i < kernel.face_count(); ++i) {
    if (kernel.face_names(i).empty()) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::Add(kernel.face(i), box);
    box.Enlarge(within);
    if (box.IsOut(near)) {
      continue;
    }
    int hits = 0;
    for (const gp_Pnt& p : points) {
      if (box.IsOut(p)) {
        continue;
      }
      BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), kernel.face(i));
      hits += distance.IsDone() && distance.Value() <= within ? 1 : 0;
    }
    if (hits > best_hits) {
      best = i;
      best_hits = hits;
      tied = false;
    } else if (hits > 0 && hits == best_hits) {
      tied = true;
    }
  }
  return tied ? -1 : best;
}

ShapePtr with_kernel_names(const ShapePtr& rebuilt, const Shape& kernel, const std::vector<EndPlane>& ends,
                           double tolerance) {
  try {
    OCC_CATCH_SIGNALS
    const double within = 10.0 * tolerance;
    detail::FaceNamer namer(rebuilt->occt());
    namer.carry_by_containment(kernel, within);
    std::vector<char> unnamed(static_cast<std::size_t>(rebuilt->face_count()), 0);
    for (int f = 0; f < rebuilt->face_count(); ++f) {
      unnamed[static_cast<std::size_t>(f)] = namer.named(rebuilt->face(f)) ? 0 : 1;
    }
    for (int f = 0; f < rebuilt->face_count(); ++f) {
      if (unnamed[static_cast<std::size_t>(f)] == 0) {
        continue;
      }
      const int on = most_on(rebuilt->face(f), kernel, std::max(within, BRep_Tool::Tolerance(rebuilt->face(f))));
      if (on >= 0) {
        namer.add(rebuilt->face(f), kernel.face_names(on), -1);
      }
    }
    // (The material past each end plane, as far as ended_on_end_planes
    // takes it off.)
    std::vector<TopoDS_Shape> past_ends;
    for (const EndPlane& end : ends) {
      past_ends.push_back(box_past(end.at, end.out, 2.0 * end.reach, 0.0));
    }
    const auto at_an_end = [&](const TopoDS_Face& face) {
      for (const TopoDS_Shape& past : past_ends) {
        BRepExtrema_DistShapeShape distance(face, past);
        if (distance.IsDone() && (distance.InnerSolution() || distance.Value() <= within)) {
          return true;
        }
      }
      return false;
    };
    for (int f = 0; f < rebuilt->face_count(); ++f) {
      const TopoDS_Face& face = rebuilt->face(f);
      if (namer.named(face)) {
        continue;
      }
      // (A face the kernel's build has none of: the bare end beside the
      // rounding's end, or the rebuild changed the rounding elsewhere.)
      if (!at_an_end(face)) {
        return nullptr;
      }
      NameList own;
      for (const std::string& name : rebuilt->face_names(f)) {
        if (!namer.holds(name)) {
          own.push_back(name);
        }
      }
      if (own.empty()) {
        own = rebuilt->face_names(f);
      }
      if (!own.empty()) {
        namer.add(face, own, -1);
      }
    }
    namer.set_unified(rebuilt->unified());
    namer.finish();
    ShapePtr named = namer.shape();
    if (named->face_count() != rebuilt->face_count()) {
      return nullptr;
    }
    if (rebuilt->has_open_edge_names()) {
      named->set_open_edge_names(rebuilt->named_open_edges());
    }
    if (const std::optional<bool> valid = rebuilt->checked_valid()) {
      named->set_checked_valid(*valid);
    }
    named->copy_notes(*rebuilt);
    return named;
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return nullptr;
  }
}

// Whether a face the edge's dressup runs along (one of the edge's own two,
// or a face on one surface with one of them) goes on past the end's plane
// near the end, into the material beyond (end_planes): GitHub #722's
// block, whose top (or front) goes on past the end into the block beside
// it, the kernel's rounding carried on along it. Not where both of the
// edge's faces end at the end face and the material past the plane has no
// face on their surfaces: the reported nut's three-edge rounding of a cut
// corner, each edge between two cut faces ending on a narrow corner piece
// of a loft's face, the material past the plane joined after the cuts.
// There the kernel's rounding takes the corner pieces whole; ended on the
// planes, it left a bare piece of 4.7 mm2 at each end, which split the next
// rounding's edges, and the roundings after it lost their edges
// (mitcad#2585). Faces within the end's reach of it are measured.
bool runs_along_past(const Shape& input, const EndPlane& end, double tolerance) {
  if (end.edge < 0 || end.edge >= input.edge_count()) {
    return false;
  }
  const std::vector<int> own = detail::EdgeFaces(input).at(end.edge);
  if (own.empty()) {
    return false;
  }
  // (The box past the plane moved on by ten tolerances: a face ending on
  // the plane stays clear of it.)
  const TopoDS_Shape beyond = box_past(end.at, end.out, end.reach, 10.0 * tolerance);
  Bnd_Box near_end;
  BRepBndLib::Add(beyond, near_end);
  near_end.Enlarge(tolerance);
  // (Whether they come within the tolerance, not how far apart they are,
  // mitcad#4855.)
  std::optional<detail::Proximity> beyond_near;
  for (int f = 0; f < input.face_count(); ++f) {
    const TopoDS_Face& face = input.face(f);
    Bnd_Box box;
    BRepBndLib::Add(face, box);
    if (box.IsOut(near_end)) {
      continue;
    }
    bool along = std::find(own.begin(), own.end(), f) != own.end();
    for (std::size_t i = 0; !along && i < own.size(); ++i) {
      along = on_one_surface(input.face(own[i]), face);
    }
    if (!along) {
      continue;
    }
    if (!beyond_near) {
      beyond_near.emplace(beyond);
    }
    if (detail::within_distance(detail::Proximity(face), *beyond_near, tolerance)) {
      return true;
    }
  }
  return false;
}

// Whether a rounding of `contact` rolls on past the end `end` over a ledge,
// as the bodies the `.f3d` files store have it and the geometry kernel
// builds it (port patch 4931, mitcad#5102): the end face (a plane) is a
// ledge beside one of the edge's own faces, F, narrower than the ball's
// reach: F's edge with it from the end is a line whose far vertex U lies
// within `contact` of the edge's line, U has three edges (that line, F's
// edge with the face beyond the ledge, W, and the ledge's edge with W), and
// W leaves the ledge on the side away from the rounding: the ledge's edge
// with W goes off the line, in the ledge's plane, to the other side than
// the ledge's edge with the edge's other own face goes from the end. A
// tab's end face rounded round its outline where the tab stands on a step
// whose top beside it is a sliver, its outline leaving the tab's wall away
// from the end face (or chamfered down from it): the rounding rolls on down
// the wall past the step's plane and the faces beyond cut it, so it must
// not be ended on that plane (ended_where_run_past). Not GitHub #722's block
// (mitcad#2545), where the face beyond the narrow end face (the block beside
// it, its front set back or its top lower) comes back across the rounding's
// end on the same side: there the rounding ends on the plane.
bool rolls_on_past_ledge(const Shape& input, const EndPlane& end, double contact, double tolerance) {
  if (end.edge < 0 || end.edge >= input.edge_count() || !(contact > 0.0)) {
    return false;
  }
  const TopoDS_Edge& edge = TopoDS::Edge(input.edge(end.edge));
  TopoDS_Vertex vertex;
  for (const TopoDS_Vertex& candidate : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
    if (!candidate.IsNull() && BRep_Tool::Pnt(candidate).Distance(end.at) <= 10.0 * tolerance) {
      vertex = candidate;
      break;
    }
  }
  const std::vector<int> own = detail::EdgeFaces(input).at(end.edge);
  if (vertex.IsNull() || own.size() != 2) {
    return false;
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_at,
      faces_of;
  TopExp::MapShapesAndUniqueAncestors(input.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
  TopExp::MapShapesAndUniqueAncestors(input.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  // A vertex's edges, none degenerate; empty where it has another number
  // than `count`.
  const auto edges_of = [&](const TopoDS_Vertex& v, int count) {
    std::vector<TopoDS_Edge> out;
    if (!edges_at.Contains(v)) {
      return out;
    }
    for (const TopoDS_Shape& e : edges_at.FindFromKey(v)) {
      if (BRep_Tool::Degenerated(TopoDS::Edge(e))) {
        return std::vector<TopoDS_Edge>();
      }
      out.push_back(TopoDS::Edge(e));
    }
    if (static_cast<int>(out.size()) != count) {
      out.clear();
    }
    return out;
  };
  // An edge's two faces; false where it has another number.
  const auto two_faces = [&](const TopoDS_Edge& e, TopoDS_Face& a, TopoDS_Face& b) {
    if (!faces_of.Contains(e) || faces_of.FindFromKey(e).Extent() != 2) {
      return false;
    }
    a = TopoDS::Face(faces_of.FindFromKey(e).First());
    b = TopoDS::Face(faces_of.FindFromKey(e).Last());
    return !a.IsSame(b);
  };
  const std::vector<TopoDS_Edge> at_end = edges_of(vertex, 3);
  if (at_end.empty()) {
    return false;
  }
  // The edge's other two edges at the end, each between one of its own
  // faces and the end face (the ledge).
  const TopoDS_Face own_faces[2] = {input.face(own[0]), input.face(own[1])};
  TopoDS_Edge with_ledge[2];
  TopoDS_Face ledge;
  for (const TopoDS_Edge& e : at_end) {
    if (e.IsSame(edge)) {
      continue;
    }
    TopoDS_Face a, b;
    if (!two_faces(e, a, b)) {
      return false;
    }
    for (int k = 0; k < 2; ++k) {
      if (a.IsSame(own_faces[k]) || b.IsSame(own_faces[k])) {
        const TopoDS_Face other = a.IsSame(own_faces[k]) ? b : a;
        if (!with_ledge[k].IsNull() || (!ledge.IsNull() && !other.IsSame(ledge))) {
          return false;
        }
        with_ledge[k] = e;
        ledge = other;
      }
    }
  }
  if (with_ledge[0].IsNull() || with_ledge[1].IsNull() || ledge.IsNull()) {
    return false;
  }
  const BRepAdaptor_Surface ledge_surface(ledge, false);
  if (ledge_surface.GetType() != GeomAbs_Plane) {
    return false;
  }
  const gp_Vec normal(ledge_surface.Plane().Axis().Direction());
  const std::optional<gp_Dir> along_edge = tangent_away(edge, vertex);
  if (!along_edge) {
    return false;
  }
  const gp_Pnt at = BRep_Tool::Pnt(vertex);
  const gp_Lin edge_line(at, *along_edge);
  for (int k = 0; k < 2; ++k) {
    // F = own_faces[k], its edge with the ledge a line to U near the edge.
    const TopoDS_Edge& line = with_ledge[k];
    if (BRepAdaptor_Curve(line).GetType() != GeomAbs_Line) {
      continue;
    }
    const TopoDS_Vertex u =
        TopExp::FirstVertex(line).IsSame(vertex) ? TopExp::LastVertex(line) : TopExp::FirstVertex(line);
    if (u.IsNull() || u.IsSame(vertex)) {
      continue;
    }
    const gp_Pnt pu = BRep_Tool::Pnt(u);
    if (!(edge_line.Distance(pu) < contact - tolerance)) {
      continue;
    }
    // At U: F's edge with W and the ledge's edge with W.
    const std::vector<TopoDS_Edge> at_u = edges_of(u, 3);
    TopoDS_Edge on_f, on_ledge;
    TopoDS_Face beyond;
    bool fan = !at_u.empty();
    for (const TopoDS_Edge& e : at_u) {
      if (!fan || e.IsSame(line)) {
        continue;
      }
      TopoDS_Face a, b;
      if (!two_faces(e, a, b)) {
        fan = false;
        continue;
      }
      if (a.IsSame(own_faces[k]) || b.IsSame(own_faces[k])) {
        on_f = e;
        const TopoDS_Face w = a.IsSame(own_faces[k]) ? b : a;
        fan = beyond.IsNull() || w.IsSame(beyond);
        beyond = w;
      } else if (a.IsSame(ledge) || b.IsSame(ledge)) {
        on_ledge = e;
        const TopoDS_Face w = a.IsSame(ledge) ? b : a;
        fan = beyond.IsNull() || w.IsSame(beyond);
        beyond = w;
      } else {
        fan = false;
      }
    }
    if (!fan || on_f.IsNull() || on_ledge.IsNull() || beyond.IsNull() || beyond.IsSame(own_faces[1 - k])) {
      continue;
    }
    // The sides of the line, in the ledge's plane: the ledge's edge with the
    // other own face from the end, and its edge with W from U.
    const std::optional<gp_Dir> to_rounding = tangent_away(with_ledge[1 - k], vertex);
    const std::optional<gp_Dir> to_beyond = tangent_away(on_ledge, u);
    const gp_Vec across(at, pu);
    if (!to_rounding || !to_beyond || across.Magnitude() <= tolerance) {
      continue;
    }
    const double rounding_side = across.Crossed(gp_Vec(*to_rounding)).Dot(normal) / across.Magnitude();
    const double beyond_side = across.Crossed(gp_Vec(*to_beyond)).Dot(normal) / across.Magnitude();
    if (std::abs(rounding_side) > Precision::Angular() && std::abs(beyond_side) > Precision::Angular() &&
        (rounding_side > 0.0) != (beyond_side > 0.0)) {
      trace_end_planes("the rounding rolls on past a ledge at the end of edge", static_cast<double>(end.edge));
      return true;
    }
  }
  return false;
}

// Whether the end face (a plane) of the end `end` goes on without a crease
// near the end into a face beyond, one that is not the edge's own: then it
// is no wall the rounding ends against, but a part of a smooth side, and
// the rounding rolls on over that side as the geometry kernel builds it
// (mitcad#5977: a cone's rim cut into three arcs by a thread, each arc
// ending at a slant on a flat strip 1.7 mm wide that runs on tangentially
// into a round and into the thread, rounded with 10; the body the `.f3d`
// file stores has the kernel's rounding there). end_planes marks such an
// end `continued` where the edge is a line at right angles to the plane;
// this holds for every edge, for ended_where_run_past only. Not GitHub
// #722's block, whose end face meets the block beside it in a crease.
// Throws the kernel's failures.
bool end_face_runs_on_smoothly(const Shape& input, const EndPlane& end, double tolerance) {
  if (end.edge < 0 || end.edge >= input.edge_count()) {
    return false;
  }
  const TopoDS_Edge& edge = TopoDS::Edge(input.edge(end.edge));
  TopoDS_Vertex vertex;
  for (const TopoDS_Vertex& candidate : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
    if (!candidate.IsNull() && BRep_Tool::Pnt(candidate).Distance(end.at) <= 10.0 * tolerance) {
      vertex = candidate;
      break;
    }
  }
  if (vertex.IsNull()) {
    return false;
  }
  const detail::EdgeFaces edge_faces(input);
  const std::vector<int> own = edge_faces.at(end.edge);
  const auto is_own = [&own](int f) { return std::find(own.begin(), own.end(), f) != own.end(); };
  // (The one face at the end beside the edge's own: end_planes takes no
  // other end in its exact form.)
  int end_face = -1;
  for (int f = 0; f < input.face_count() && end_face < 0; ++f) {
    if (is_own(f)) {
      continue;
    }
    for (TopExp_Explorer ex(input.face(f), TopAbs_VERTEX); ex.More() && end_face < 0; ex.Next()) {
      end_face = ex.Current().IsSame(vertex) ? f : -1;
    }
  }
  if (end_face < 0) {
    return false;
  }
  for (TopExp_Explorer ex(input.face(end_face), TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& side = TopoDS::Edge(ex.Current());
    const int i = input.edge_index(side);
    if (i < 0 || BRep_Tool::Degenerated(side)) {
      continue;
    }
    for (const int f : edge_faces.at(i)) {
      if (f == end_face || is_own(f)) {
        continue;
      }
      BRepExtrema_DistShapeShape near_end(side, vertex);
      if (!near_end.IsDone() || near_end.Value() > end.reach) {
        continue;
      }
      bool smooth = false;
      try {
        smooth = detail::is_smooth(side, input.face(end_face), input.face(f));
      } catch (const Cancelled&) {
        throw;
      } catch (const std::runtime_error&) {
        // (A face without a normal on the edge: taken as a crease.)
        smooth = false;
      }
      if (smooth) {
        trace_end_planes("the end face runs on smoothly at the end of edge", static_cast<double>(end.edge));
        return true;
      }
    }
  }
  return false;
}

// A dressup of the selected edges (`owner`) that the geometry kernel built
// at its exact size (`made`) but ran on past a chain's end into the material
// beyond the end face's plane (GitHub mitcad/Mitcad#722, mitcad#2545): a
// block's top edge rounded up to where a block beside it begins, its front
// set back (or its top lower) by less than the radius, so that the end face
// at the edge's end is narrower than the rounding's section and the face
// the rounding runs along goes on past the end into the other block. The
// kernel carried the rounding on into the other block's corner (a part of
// it, or along its whole edge), where no edge was picked; the other block's
// end in the plane, which the rounding should leave bare as a small wedge
// beside its end, was gone. Built as ended_on_end_planes builds it, the
// rounding ending on the end face's plane with the material past it put
// back, and kept where it holds more of the body than the kernel's (what
// the kernel took past the plane), its faces named as the kernel's build
// names them (with_kernel_names). The ends as end_planes finds them
// `exact` (a box set on the plane; the half-space form left this end out),
// the build ended_on_end_planes' with them. Null where no made face
// (`generated`, its faces' names' start) reaches past such a plane by more
// than ten tolerances near an end where a face it runs along goes on past
// the plane (runs_along_past, mitcad#2585), where the rounding rolls on past
// a ledge at the end as the stored bodies have it (rolls_on_past_ledge,
// mitcad#5102), where the end face runs on without a crease into a face
// beyond (end_face_runs_on_smoothly, mitcad#5977), where the dressup goes
// on past the
// plane through the material there (mitcad#2330), where the edge's own
// curve goes on past the plane (runs_on_own_curve: a rim's rounding carried
// across a notch, mitcad#307), where that build fails, or where it has a
// face the kernel's has no counterpart for away from the ends
// (with_kernel_names, mitcad#2585); never throws but for cancelling.
template <class Build>
ShapePtr ended_where_run_past(const Shape& input, const std::vector<int>& owner, double contact,
                              const std::string& generated, const Shape& made, Build&& build) {
  try {
    OCC_CATCH_SIGNALS
    const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(input.occt(), TopAbs_VERTEX));
    std::vector<int> made_faces;
    std::vector<Bnd_Box> made_boxes;
    for (int f = 0; f < made.face_count(); ++f) {
      for (const std::string& name : made.face_names(f)) {
        if (name.compare(0, generated.size(), generated) == 0) {
          Bnd_Box box;
          BRepBndLib::Add(made.face(f), box);
          made_faces.push_back(f);
          made_boxes.push_back(box);
          break;
        }
      }
    }
    if (made_faces.empty()) {
      return nullptr;
    }
    bool ran_past = false;
    const std::vector<EndPlane> ends = end_planes(input, owner, contact, 1.5, tolerance, true);
    // (Each step's end marked in the try being timed, mitcad#4855.)
    mark_try(std::to_string(ends.size()) + " end planes found");
    for (const EndPlane& end : ends) {
      if (end.continued || runs_on_own_curve(input, end, tolerance) || !runs_along_past(input, end, tolerance) ||
          rolls_on_past_ledge(input, end, contact, tolerance) ||
          end_face_runs_on_smoothly(input, end, tolerance)) {
        continue;
      }
      // (The box past the plane moved on by ten tolerances: a made face
      // ending on the plane stays clear of it.)
      const detail::Proximity beyond(box_past(end.at, end.out, end.reach, 10.0 * tolerance));
      // (Its bounds: the box lies within 2 reach of the end.)
      const double s = 2.0 * end.reach;
      const gp_Pnt& at = end.at;
      Bnd_Box near_end;
      near_end.Update(at.X() - s, at.Y() - s, at.Z() - s, at.X() + s, at.Y() + s, at.Z() + s);
      for (std::size_t i = 0; i < made_faces.size() && !ran_past; ++i) {
        if (made_boxes[i].IsOut(near_end)) {
          continue;
        }
        ran_past = detail::within_distance(detail::Proximity(made.face(made_faces[i])), beyond, tolerance);
      }
      if (ran_past) {
        break;
      }
    }
    mark_try(ran_past ? "ran past an end plane" : "ran past none");
    if (!ran_past) {
      return nullptr;
    }
    // (The ends of the first extent as found above: the same search,
    // end_planes in the exact form within 1.5 reaches; the rounding's form
    // matters outside the exact form only.)
    ShapePtr ended = ended_on_end_planes(input, owner, contact, generated, build, true, &ends);
    if (!ended) {
      return nullptr;
    }
    if (ShapePtr whole = detail::without_strips(*ended, input, contact)) {
      ended = whole;
    }
    const double kept = std::abs(detail::volume_of(ended->occt()));
    const double kernel = std::abs(detail::volume_of(made.occt()));
    if (kept <= kernel + 1.0e-6 * std::max(1.0, kernel)) {
      return nullptr;
    }
    // (Its faces named as the kernel's build names them, and none of its own
    // but at the ends: with_kernel_names, mitcad#2585.)
    return with_kernel_names(ended, made, ends, tolerance);
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return nullptr;
  }
}

// The outward normal of a planar face: its plane's normal with the plane's
// frame and the face's orientation applied (carried_on_past_ends).
gp_Dir outward_plane_normal(const TopoDS_Face& face) {
  const gp_Pln plane = BRepAdaptor_Surface(face, false).Plane();
  gp_Dir normal = plane.Axis().Direction();
  if (!plane.Position().Direct()) {
    normal.Reverse();
  }
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  return normal;
}

// The prism of the triangle `apex`, `apex` + `first`, `apex` + `second`
// (both at right angles to `along`) moved along `along`, from `from` to `to`
// past `apex` (carried_on_past_ends).
TopoDS_Shape wedge_along(const gp_Pnt& apex, const gp_Vec& first, const gp_Vec& second, const gp_Dir& along,
                         double from, double to) {
  const gp_Pnt start = apex.Translated(gp_Vec(along) * from);
  BRepBuilderAPI_MakePolygon triangle(start, start.Translated(first), start.Translated(second), true);
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(triangle.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(section, gp_Vec(along) * (to - from)).Shape();
}

// How far a shape lies along `along` from `origin`: the least and the
// largest distance of its points along it (carried_on_past_ends).
std::pair<double, double> span_along(const TopoDS_Shape& shape, const gp_Pnt& origin, const gp_Dir& along) {
  gp_Trsf into;
  into.SetTransformation(gp_Ax3(origin, along));
  const TopoDS_Shape moved = BRepBuilderAPI_Transform(shape, into, true).Shape();
  Bnd_Box box;
  BRepBndLib::AddOptimal(moved, box, false, false);
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return {z0, z1};
}

// The selected edges (`owner`, of `input`) on a body rebuilt with spaces
// past their ends (carried_on_past_ends, filled_on_past_ends): those on a
// carried edge's line within its span and its spaces' (`run_to`: per end
// carried on, its edge and the far end of its space on the edge's line; the
// edge carried on through them), the others by their middles, `near` the
// distance allowed. Empty where a selected edge is not found on `body`.
std::vector<int> picked_on_rebuilt(const Shape& input, const std::vector<int>& owner, const Shape& body,
                                   const std::vector<std::pair<int, gp_Pnt>>& run_to, double near) {
  std::vector<int> moved(static_cast<std::size_t>(body.edge_count()), -1);
  for (int e = 0; e < input.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    if (owner[static_cast<std::size_t>(e)] < 0) {
      continue;
    }
    const TopoDS_Edge& edge = TopoDS::Edge(input.edge(e));
    const BRepAdaptor_Curve curve(edge);
    bool found = false;
    if (curve.GetType() == GeomAbs_Line) {
      const gp_Lin line = curve.Line();
      double low = ElCLib::Parameter(line, curve.Value(curve.FirstParameter()));
      double high = ElCLib::Parameter(line, curve.Value(curve.LastParameter()));
      if (low > high) {
        std::swap(low, high);
      }
      for (const std::pair<int, gp_Pnt>& run : run_to) {
        if (run.first == e) {
          const double t = ElCLib::Parameter(line, run.second);
          low = std::min(low, t);
          high = std::max(high, t);
        }
      }
      for (int i = 0; i < body.edge_count(); ++i) {
        const TopoDS_Edge& candidate = TopoDS::Edge(body.edge(i));
        if (BRep_Tool::Degenerated(candidate)) {
          continue;
        }
        const BRepAdaptor_Curve on(candidate);
        const gp_Pnt a = on.Value(on.FirstParameter());
        const gp_Pnt b = on.Value(on.LastParameter());
        const gp_Pnt m = on.Value(0.5 * (on.FirstParameter() + on.LastParameter()));
        if (line.Distance(a) > near || line.Distance(b) > near || line.Distance(m) > near) {
          continue;
        }
        const double t = ElCLib::Parameter(line, m);
        if (t < low - near || t > high + near) {
          continue;
        }
        moved[static_cast<std::size_t>(i)] = owner[static_cast<std::size_t>(e)];
        found = true;
      }
    } else {
      const gp_Pnt m = middle_of(edge);
      for (int i = 0; i < body.edge_count() && !found; ++i) {
        if (!BRep_Tool::Degenerated(TopoDS::Edge(body.edge(i))) &&
            middle_of(TopoDS::Edge(body.edge(i))).Distance(m) <= near) {
          moved[static_cast<std::size_t>(i)] = owner[static_cast<std::size_t>(e)];
          found = true;
        }
      }
    }
    if (!found) {
      trace_end_planes("carried on: a picked edge is not found on the filled body", static_cast<double>(e));
      return {};
    }
  }
  return moved;
}

// The prism of the quadrilateral `apex`, `apex` + `first`, `apex` + `first`
// + `second`, `apex` + `second` (`first` and `second` at right angles to
// `along`) moved along `along`, from `from` to `to` past `apex`
// (filled_on_past_ends: a thin slab behind a face).
TopoDS_Shape slab_along(const gp_Pnt& apex, const gp_Vec& first, const gp_Vec& second, const gp_Dir& along,
                        double from, double to) {
  const gp_Pnt start = apex.Translated(gp_Vec(along) * from);
  BRepBuilderAPI_MakePolygon outline(start, start.Translated(first), start.Translated(first + second),
                                     start.Translated(second), true);
  const TopoDS_Face section = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(section, gp_Vec(along) * (to - from)).Shape();
}

// A rounding of concave selected edges (`owner`) that the geometry kernel
// built (`made`), its fill run on past an end along the edge's line and
// merged with the body (mitcad#5061; the concave counterpart of
// carried_on_past_ends, whose convex rounding takes material where this
// one adds it). The case is a channel's floor and outer wall rounded with
// 9: the channel ends at a wall 1 thick with a slot through it that
// reaches the floor in front of the rounding, then a gap 1 wide and a block
// beyond. The kernel ends the rounding against the end wall; the design's
// stored body has the rounding's cylinder run on straight through the
// slot, over the end wall's top and across the gap up to the block, the end
// wall's faces beside the slot cut down to it. Built so: past each such end
// the corner between the edge's two planes continued (out to a quarter
// more than the contact) is cleared of material, along the edge's line as
// far as the corner holds air joined on from the end, and a little further
// into the material that stops it (as carried_on_past_ends measures its
// pieces); `build` rounds the edges, carried on through the cleared space,
// and the material taken out is put back. The result holds more than the
// kernel's, the same outside the spaces; its faces are named as the
// kernel's build names them (with_kernel_names).
// An end counts where all of these hold:
// - the edge is a line between two planes, at a chain's end (no other
//   selected edge at the vertex);
// - air in the rounding's corner past the plane through the end at right
//   angles to the edge, touching that plane, has a face on one of the
//   edge's two planes there: the floor goes on past the end (where the
//   slot stops short of the floor, as at the channel's other end, the
//   rounding ends against the wall, as the kernel builds it). Where no
//   face of the body reaches into the corner just past the end and a point
//   there lies in the material, no air touches that plane, told without
//   the corner's boolean on the body (corner_past_end_filled, mitcad#5617);
// - the run ends in material within the body;
// - the body's material lies behind both of the edge's planes along the
//   whole run (a thin slab behind each, as wide as the contact): both
//   faces go on as walls. Points just past the end behind both planes are
//   classified first, so that an end where a face's wall stops (a rib's
//   side, a ledge's top) costs no boolean on the body (a floor's ribs
//   rounded against a box's walls on a body of 900 faces went past its
//   item's time share with a boolean per end). Where the wall behind one of them ends within the
//   run (a rib that ends at the end wall's back, a gap behind it), the
//   design turns the rounding's section round the rib's end, which is not
//   built here: the kernel's end stays;
// - no edge of the body lies on the edge's line past the end within the
//   run (another corner along the same line, which the run would join).
// Null where no end counts, the build fails or the result is not one valid
// closed solid holding a made face (`generated`, its faces' names' start);
// never throws but for cancelling.
template <class Build>
ShapePtr filled_on_past_ends(const Shape& input, const std::vector<int>& owner, double contact,
                             const std::string& generated, const Shape& made, Build&& build) {
  try {
    OCC_CATCH_SIGNALS
    if (!(contact > 0.0)) {
      return nullptr;
    }
    const detail::EdgeFaces edge_faces(input);
    const auto between_planes = [&](int e) {
      if (e < 0 || e >= input.edge_count() || e >= static_cast<int>(owner.size()) ||
          owner[static_cast<std::size_t>(e)] < 0 || BRep_Tool::Degenerated(TopoDS::Edge(input.edge(e))) ||
          BRepAdaptor_Curve(TopoDS::Edge(input.edge(e))).GetType() != GeomAbs_Line) {
        return false;
      }
      const std::vector<int> two = edge_faces.at(e);
      return two.size() == 2 && two[0] != two[1] &&
             BRepAdaptor_Surface(input.face(two[0]), false).GetType() == GeomAbs_Plane &&
             BRepAdaptor_Surface(input.face(two[1]), false).GetType() == GeomAbs_Plane;
    };
    const TopoDS_Shape& solid = input.occt();
    const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(solid, TopAbs_VERTEX));
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_at;
    TopExp::MapShapesAndUniqueAncestors(solid, TopAbs_VERTEX, TopAbs_EDGE, edges_at);
    Bnd_Box bounds;
    BRepBndLib::Add(solid, bounds);
    const double span = std::sqrt(bounds.SquareExtent());
    const double whole = std::abs(detail::volume_of(solid));
    const double least = 1.0e-9 * std::max(1.0, whole);
    // (The space cleared reaches a quarter of the contact past the
    // rounding's contact lines; the corner measured reaches to them; the
    // slabs behind the faces are a twentieth of the contact thick.)
    const double width = 1.25 * contact + 10.0 * tolerance;
    const double touch = contact + 10.0 * tolerance;
    const double behind = 0.05 * contact;
    const double near = 10.0 * tolerance;
    std::vector<EndPlane> carried;
    std::vector<TopoDS_Shape> spaces;
    // (The material taken out of the spaces, put back after the rounding.)
    std::vector<TopoDS_Shape> restore;
    std::vector<std::pair<int, gp_Pnt>> run_to;
    std::unique_ptr<BRepClass3d_SolidClassifier> classifier;
    // (For the line of the try being timed, mitcad#4855: how many ends were
    // looked at by points of the body, how many corners were then cut with
    // the whole body, and the seconds of each.)
    using Clock = std::chrono::steady_clock;
    const auto seconds_since = [](Clock::time_point from) {
      return std::chrono::duration<double>(Clock::now() - from).count();
    };
    int ends_looked_at = 0;
    int corners_cut = 0;
    double points_seconds = 0.0;
    double corners_seconds = 0.0;
    trace_end_planes("filled on: try, contact", contact);
    for (int e = 0; e < input.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      if (!between_planes(e)) {
        if (owner[static_cast<std::size_t>(e)] >= 0) {
          trace_end_planes("filled on: not a line between two planes, edge", static_cast<double>(e));
        }
        continue;
      }
      const TopoDS_Edge& edge = TopoDS::Edge(input.edge(e));
      const std::vector<int> own = edge_faces.at(e);
      const gp_Pln plane0 = BRepAdaptor_Surface(input.face(own[0]), false).Plane();
      const gp_Pln plane1 = BRepAdaptor_Surface(input.face(own[1]), false).Plane();
      const gp_XYZ axis0 = plane0.Axis().Direction().XYZ();
      const gp_XYZ axis1 = plane1.Axis().Direction().XYZ();
      gp_XYZ line = axis0.Crossed(axis1);
      if (line.Modulus() <= 1.0e-6) {
        continue;
      }
      line.Normalize();
      const double on0 = axis0.Dot(plane0.Location().XYZ());
      const double on1 = axis1.Dot(plane1.Location().XYZ());
      const gp_Vec normal0(outward_plane_normal(input.face(own[0])));
      const gp_Vec normal1(outward_plane_normal(input.face(own[1])));
      for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
        if (vertex.IsNull() || !edges_at.Contains(vertex)) {
          continue;
        }
        if (tracing_end_planes()) {
          const gp_Pnt p = BRep_Tool::Pnt(vertex);
          std::fprintf(stderr, "end planes: filled on: end of edge %d at (%.6g, %.6g, %.6g)\n", e, p.X(), p.Y(), p.Z());
        }
        int chained = 0;
        for (const TopoDS_Shape& other : edges_at.FindFromKey(vertex)) {
          const int i = input.edge_index(other);
          chained += i >= 0 && i < static_cast<int>(owner.size()) && owner[static_cast<std::size_t>(i)] >= 0 ? 1 : 0;
        }
        if (chained != 1) {
          trace_end_planes("filled on: selected edges at the end", static_cast<double>(chained));
          continue;
        }
        const gp_Pnt at = BRep_Tool::Pnt(vertex);
        // Along the line where the edge's two planes meet, away from the
        // edge, and the point of that line at the end: the spaces cleared
        // lie on the two planes exactly, so that their faces join the
        // edge's.
        gp_XYZ toward = line;
        if (gp_Vec(middle_of(edge), at).XYZ().Dot(toward) < 0.0) {
          toward.Reverse();
        }
        const gp_Dir along(toward);
        const double on_end = toward.Dot(at.XYZ());
        const gp_Pnt apex((axis1.Crossed(toward) * on0 + toward.Crossed(axis0) * on1 + axis0.Crossed(axis1) * on_end) /
                          axis0.Dot(axis1.Crossed(toward)));
        if (apex.Distance(at) > near) {
          trace_end_planes("filled on: the end is off the planes' corner by", apex.Distance(at));
          continue;
        }
        // The ways into the edge's two faces, at right angles to it: each
        // over the other face's plane, on the air's side, the edge being
        // concave.
        gp_Vec into0 = gp_Vec(along).Crossed(normal0);
        gp_Vec into1 = gp_Vec(along).Crossed(normal1);
        if (into0.Magnitude() <= 1.0e-9 || into1.Magnitude() <= 1.0e-9) {
          trace_end_planes("filled on: a face's normal runs along the edge, edge", static_cast<double>(e));
          continue;
        }
        into0.Normalize();
        into1.Normalize();
        if (into0.Dot(normal1) < 0.0) {
          into0.Reverse();
        }
        if (into1.Dot(normal0) < 0.0) {
          into1.Reverse();
        }
        if (into0.Dot(normal1) < 1.0e-6 || into1.Dot(normal0) < 1.0e-6) {
          trace_end_planes("filled on: the faces meet at no angle, edge", static_cast<double>(e));
          continue;
        }
        // (Material just past the end behind both faces, a few points
        // across each, as the slabs below need along the whole run: where
        // a face's wall ends at the end (a rib's side, a ledge's top), the
        // end is refused before any boolean on the body, which on a large
        // body costs seconds for each end.)
        ++ends_looked_at;
        const Clock::time_point points_from = Clock::now();
        if (!classifier) {
          classifier = std::make_unique<BRepClass3d_SolidClassifier>(solid);
        }
        bool backed = true;
        for (int w = 0; w < 2 && backed; ++w) {
          const gp_Vec& over = w == 0 ? into0 : into1;
          const gp_Vec& out = w == 0 ? normal0 : normal1;
          for (const double across : {0.1, 0.5, 0.9}) {
            const gp_Pnt probe = apex.Translated(gp_Vec(along) * (0.5 * near) + over * (across * touch) +
                                                 out * (-0.5 * behind));
            classifier->Perform(probe, 0.1 * near);
            if (classifier->State() == TopAbs_OUT) {
              backed = false;
              break;
            }
          }
        }
        if (!backed) {
          points_seconds += seconds_since(points_from);
          trace_end_planes("filled on: a face the rounding runs along ends at the end, edge", static_cast<double>(e));
          continue;
        }
        // (Where the corner just past the end holds the body's material
        // only, told by its faces near the end and one point
        // (corner_past_end_filled), no air there touches the end's plane,
        // as the cut of the corner's wedge out of the body below would find
        // at the cost of a boolean through the whole body: at the lower ends
        // of a pocket's upright corners, under its floor, 0.55 to 0.9 s of a
        // 1.5 to 2.9 s rounding on a body of 800 faces, mitcad#5617.)
        // (Traced, why the corner is not told material only, mitcad#5641:
        // the boolean below runs then.)
        std::string open_why;
        const bool material_only = detail::corner_past_end_filled(
            solid, *classifier, apex, into0 * touch, into1 * touch, along, std::max(behind, 4.0 * near), near,
            tracing_end_planes() ? &open_why : nullptr);
        points_seconds += seconds_since(points_from);
        if (material_only) {
          trace_end_planes("filled on: no air past the end, the corner past it material only, edge",
                           static_cast<double>(e));
          continue;
        }
        trace_end_planes_text("filled on: the corner past the end not told material only, the boolean runs",
                              open_why.c_str());
        const gp_Pln end_plane(apex, along);
        const auto on_end_plane = [&](const TopoDS_Shape& shape) {
          for (TopExp_Explorer vx(shape, TopAbs_VERTEX); vx.More(); vx.Next()) {
            if (end_plane.Distance(BRep_Tool::Pnt(TopoDS::Vertex(vx.Current()))) <= near) {
              return true;
            }
          }
          return false;
        };
        const auto on_own_plane = [&](const TopoDS_Face& face) {
          const BRepAdaptor_Surface surface(face, false);
          if (surface.GetType() != GeomAbs_Plane) {
            return false;
          }
          const gp_Pln plane = surface.Plane();
          for (const gp_Pln* own_plane : {&plane0, &plane1}) {
            if (std::abs(std::abs(plane.Axis().Direction().Dot(own_plane->Axis().Direction())) - 1.0) <= 1.0e-9 &&
                own_plane->Distance(plane.Location()) <= near) {
              return true;
            }
          }
          return false;
        };
        // The air in the rounding's corner past the end, in pieces: those
        // on the end's plane, then each that begins where those reach.
        ++corners_cut;
        const Clock::time_point corner_from = Clock::now();
        const TopoDS_Shape air = untouched_boolean<BRepAlgoAPI_Cut>(
            wedge_along(apex, into0 * touch, into1 * touch, along, 0.0, span + width), solid);
        corners_seconds += seconds_since(corner_from);
        if (air.IsNull()) {
          trace_end_planes("filled on: the corner past the end is not cut out of the body, edge", static_cast<double>(e));
          continue;
        }
        struct Piece {
          double from = 0.0;
          double to = 0.0;
          bool at_plane = false;
          bool joined = false;
        };
        std::vector<Piece> pieces;
        bool floor_goes_on = false;
        for (TopExp_Explorer ex(air, TopAbs_SOLID); ex.More(); ex.Next()) {
          if (std::abs(detail::volume_of(ex.Current())) <= least) {
            continue;
          }
          const std::pair<double, double> lies = span_along(ex.Current(), apex, along);
          Piece piece;
          piece.from = lies.first;
          piece.to = lies.second;
          piece.at_plane = on_end_plane(ex.Current());
          if (piece.at_plane && !floor_goes_on) {
            for (TopExp_Explorer fx(ex.Current(), TopAbs_FACE); fx.More() && !floor_goes_on; fx.Next()) {
              const TopoDS_Face& face = TopoDS::Face(fx.Current());
              floor_goes_on = on_own_plane(face) && on_end_plane(face);
            }
          }
          pieces.push_back(piece);
        }
        double runs = 0.0;
        bool started = false;
        for (Piece& piece : pieces) {
          if (piece.at_plane) {
            runs = started ? std::max(runs, piece.to) : piece.to;
            started = true;
            piece.joined = true;
          }
        }
        if (!started) {
          trace_end_planes("filled on: no air past the end, edge", static_cast<double>(e));
          continue;
        }
        if (!floor_goes_on) {
          trace_end_planes("filled on: neither face goes on past the end, edge", static_cast<double>(e));
          continue;
        }
        for (bool grew = true; grew;) {
          grew = false;
          for (Piece& piece : pieces) {
            if (!piece.joined && piece.from <= runs + near) {
              piece.joined = true;
              runs = std::max(runs, piece.to);
              grew = true;
            }
          }
        }
        if (runs <= near || runs >= span) {
          trace_end_planes("filled on: the run does not end in the body's material, edge", static_cast<double>(e));
          continue;
        }
        double next = Precision::Infinite();
        for (const Piece& piece : pieces) {
          if (!piece.joined) {
            next = std::min(next, piece.from);
          }
        }
        // (The body's material behind both faces along the whole run.)
        bool walls = true;
        const gp_Vec* const faces_of_edge[2][2] = {{&into0, &normal0}, {&into1, &normal1}};
        for (const auto& wall : faces_of_edge) {
          const TopoDS_Shape slab = slab_along(apex, *wall[0] * touch, *wall[1] * -behind, along, 0.0, runs);
          const double slab_volume = std::abs(detail::volume_of(slab));
          const TopoDS_Shape held = untouched_boolean<BRepAlgoAPI_Common>(slab, solid);
          walls = walls && !held.IsNull() &&
                  std::abs(detail::volume_of(held)) >= slab_volume - std::max(least, 1.0e-6 * slab_volume);
        }
        if (!walls) {
          trace_end_planes("filled on: a face the rounding runs along does not go on behind the run, edge",
                           static_cast<double>(e));
          trace_end_planes("filled on: the run is", runs);
          continue;
        }
        // (No edge of the body on the edge's line past the end within the
        // run.)
        const gp_Lin own_line(apex, along);
        bool on_line = false;
        for (int i = 0; i < input.edge_count() && !on_line; ++i) {
          const TopoDS_Edge& other = TopoDS::Edge(input.edge(i));
          if (i == e || BRep_Tool::Degenerated(other)) {
            continue;
          }
          const BRepAdaptor_Curve curve(other);
          if (curve.GetType() != GeomAbs_Line) {
            continue;
          }
          const gp_Pnt a = curve.Value(curve.FirstParameter());
          const gp_Pnt b = curve.Value(curve.LastParameter());
          if (own_line.Distance(a) > near || own_line.Distance(b) > near) {
            continue;
          }
          const double ta = gp_Vec(apex, a).Dot(gp_Vec(along));
          const double tb = gp_Vec(apex, b).Dot(gp_Vec(along));
          on_line = std::max(ta, tb) > near && std::min(ta, tb) < runs;
        }
        if (on_line) {
          trace_end_planes("filled on: an edge lies on the edge's line past the end, edge", static_cast<double>(e));
          continue;
        }
        const double to = runs + std::min(width, 0.5 * (next - runs));
        const TopoDS_Shape space = wedge_along(apex, into0 * width, into1 * width, along, -near, to);
        const TopoDS_Shape taken = untouched_boolean<BRepAlgoAPI_Common>(space, solid);
        if (taken.IsNull()) {
          trace_end_planes("filled on: the material in the space is not found, edge", static_cast<double>(e));
          continue;
        }
        if (tracing_end_planes()) {
          std::fprintf(stderr, "end planes: filled on past the end of edge %d by %.9g\n", e, to);
        }
        EndPlane end;
        end.plane = end_plane;
        end.out = along;
        end.at = apex;
        end.reach = std::max(to, width);
        end.edge = e;
        carried.push_back(end);
        spaces.push_back(space);
        if (std::abs(detail::volume_of(taken)) > least) {
          restore.push_back(taken);
        }
        run_to.emplace_back(e, apex.Translated(gp_Vec(along) * to));
      }
    }
    {
      char words[160];
      std::snprintf(words, sizeof words,
                    "%d ends looked at by points (%.3f s), %d corners cut with the body (%.3f s), %d filled on",
                    ends_looked_at, points_seconds, corners_cut, corners_seconds, static_cast<int>(spaces.size()));
      mark_try(words);
    }
    if (spaces.empty()) {
      trace_end_planes("filled on: no end counts");
      return nullptr;
    }
    const auto fused = [](const std::vector<TopoDS_Shape>& solids) {
      TopoDS_Shape all = solids.front();
      for (std::size_t i = 1; i < solids.size() && !all.IsNull(); ++i) {
        all = untouched_boolean<BRepAlgoAPI_Fuse>(all, solids[i]);
      }
      return all;
    };
    const TopoDS_Shape space_tool = fused(spaces);
    if (space_tool.IsNull()) {
      trace_end_planes("filled on: the spaces do not fuse");
      return nullptr;
    }
    // The body with the spaces cleared: its largest piece rounded, any piece
    // the clearing parted from it put back with the material taken out.
    const BooleanResult cleared = boolean(BooleanOp::Cut, {&input}, Shape(space_tool));
    trace_end_planes("filled on: pieces of the cleared body", static_cast<double>(cleared.pieces.size()));
    ShapePtr largest;
    double largest_volume = 0.0;
    for (const BooleanPiece& part : cleared.pieces) {
      const double v = std::abs(detail::volume_of(part.shape->occt()));
      if (v > largest_volume) {
        largest_volume = v;
        largest = part.shape;
      }
    }
    if (!largest) {
      return nullptr;
    }
    for (const BooleanPiece& part : cleared.pieces) {
      if (part.shape != largest && std::abs(detail::volume_of(part.shape->occt())) > least) {
        restore.push_back(part.shape->occt());
      }
    }
    const ShapePtr body = detail::join_same_surfaces(largest);
    if (!body) {
      trace_end_planes("filled on: the cleared body's faces do not join");
      return nullptr;
    }
    const std::vector<int> moved = picked_on_rebuilt(input, owner, *body, run_to, near);
    if (moved.empty()) {
      return nullptr;
    }
    ShapePtr dressed;
    try {
      dressed = build(*body, moved);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception& error) {
      if (tracing_end_planes()) {
        std::fprintf(stderr, "end planes: filled on: the dressup of the cleared body fails: %s\n", error.what());
      }
      return nullptr;
    }
    if (!dressed) {
      trace_end_planes("filled on: the dressup of the cleared body gives nothing");
      return nullptr;
    }
    // The material taken out put back; solids of no volume beside the body
    // dropped.
    ShapePtr piece = dressed;
    if (!restore.empty()) {
      const TopoDS_Shape restore_tool = fused(restore);
      if (restore_tool.IsNull()) {
        return nullptr;
      }
      const BooleanResult back = boolean(BooleanOp::Join, {dressed.get()}, Shape(restore_tool));
      piece = nullptr;
      int pieces = 0;
      for (const BooleanPiece& part : back.pieces) {
        if (std::abs(detail::volume_of(part.shape->occt())) > least) {
          piece = part.shape;
          ++pieces;
        }
      }
      if (pieces != 1) {
        trace_end_planes("filled on: pieces after the material is put back", static_cast<double>(pieces));
        return nullptr;
      }
    }
    ShapePtr result = detail::join_same_surfaces(piece);
    if (!result) {
      trace_end_planes("filled on: the result's faces do not join");
      return nullptr;
    }
    int solids = 0;
    for (TopExp_Explorer ex(result->occt(), TopAbs_SOLID); ex.More(); ex.Next()) {
      ++solids;
    }
    if (solids != 1 || !BRepCheck_Analyzer(result->occt()).IsValid() || !closed_solids(result->occt()) ||
        !holds_made_face(*result, generated)) {
      trace_end_planes("filled on: the result is not one valid closed solid with the rounding, solids",
                       static_cast<double>(solids));
      return nullptr;
    }
    // More added than the kernel's rounding adds, all of it within the
    // spaces: outside them the two are the same.
    const double allowed = 1.0e-6 * std::max(1.0, whole);
    const double kept = std::abs(detail::volume_of(result->occt()));
    const double kernel = std::abs(detail::volume_of(made.occt()));
    const TopoDS_Shape result_outside = untouched_boolean<BRepAlgoAPI_Cut>(result->occt(), space_tool);
    const TopoDS_Shape kernel_outside = untouched_boolean<BRepAlgoAPI_Cut>(made.occt(), space_tool);
    if (result_outside.IsNull() || kernel_outside.IsNull()) {
      trace_end_planes("filled on: the results outside the spaces are not found");
      return nullptr;
    }
    const double off = std::abs(detail::volume_of(result_outside)) - std::abs(detail::volume_of(kernel_outside));
    if (tracing_end_planes()) {
      std::fprintf(stderr, "end planes: filled on: %.9g added more than the kernel's, %.9g outside the spaces\n",
                   kept - kernel, off);
    }
    if (kept <= kernel + allowed || std::abs(off) > allowed) {
      return nullptr;
    }
    result->copy_notes(*dressed);
    // (Its faces named as the kernel's build names them.)
    ShapePtr named = with_kernel_names(result, made, carried, tolerance);
    trace_end_planes(named ? "filled on: built" : "filled on: the faces are not named as the kernel's");
    return named;
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception& error) {
    trace_end_planes_text("filled on: failed", error.what());
    return nullptr;
  } catch (...) {
    trace_end_planes("filled on: failed");
    return nullptr;
  }
}

// A rounding of the selected edges (`owner`) that the geometry kernel built
// (`made`) ending on an end face narrower than its section, where a face it
// runs along goes on past that end (mitcad#4266; the mirror of
// ended_where_run_past, where the kernel ran on): a tooth's tip cut by a
// slanted facet whose edge with the stem's sloped top is rounded, the edge
// ending on the tooth's two sides, the top going on over the stem past
// them. The kernel ended the rounding on the tooth's sides; the design's
// stored body has it carried on along its edge's line past both ends as far
// as it takes material: it takes a thin sliver off the stem's top edge,
// which the edge's line crosses at a slant, and dies out where its contact
// leaves the stem. Built so: past each such end the space between the
// edge's two faces (planes) continued is filled, along the edge's line as
// far as the rounding's corner (the region between the two planes within
// `contact` of the line) holds material of the body past the end face's
// plane, in pieces that follow on from the plane one after another, and a
// little further (a quarter of the contact wider, as much longer, short of
// the next piece); `build` rounds the edges, carried on through that space,
// on the filled body, and the space is cut out again. The result takes more
// than the kernel's, the same outside the spaces, and nothing added; its
// faces are named as the kernel's build names them (with_kernel_names).
// An end counts where the edge is a line between two planes at a convex
// edge, the end face a plane facing away from the edge (the edge's line
// leaves the body through it), the kernel's made faces stay on the edge's
// side of it, the edge's own line does not go on past it
// (runs_on_own_curve), a face the rounding runs along goes on past it
// (runs_along_past), and no straight edge of the body past it runs in the
// rounding's corner parallel to the edge: the rounding carried on would
// round that edge along its length, where the design ends it on the plane
// (GitHub #722's block beside the rounded one, its front set back by less
// than the radius, test fillet_end_beside_block). Concave selected edges go
// to filled_on_past_ends (mitcad#5061). Null where no end counts,
// the build fails or the result is not one valid closed solid holding a
// made face (`generated`, its faces' names' start); never throws but for
// cancelling.
template <class Build>
ShapePtr carried_on_past_ends(const Shape& input, const std::vector<int>& owner, double contact,
                              const std::string& generated, const Shape& made, Build&& build) {
  try {
    OCC_CATCH_SIGNALS
    if (!(contact > 0.0)) {
      return nullptr;
    }
    const detail::EdgeFaces edge_faces(input);
    // (A selected line between two planes.)
    const auto between_planes = [&](int e) {
      if (e < 0 || e >= input.edge_count() || e >= static_cast<int>(owner.size()) ||
          owner[static_cast<std::size_t>(e)] < 0 || BRep_Tool::Degenerated(TopoDS::Edge(input.edge(e))) ||
          BRepAdaptor_Curve(TopoDS::Edge(input.edge(e))).GetType() != GeomAbs_Line) {
        return false;
      }
      const std::vector<int> two = edge_faces.at(e);
      return two.size() == 2 && two[0] != two[1] &&
             BRepAdaptor_Surface(input.face(two[0]), false).GetType() == GeomAbs_Plane &&
             BRepAdaptor_Surface(input.face(two[1]), false).GetType() == GeomAbs_Plane;
    };
    bool any_line = false;
    for (int e = 0; e < input.edge_count() && !any_line; ++e) {
      any_line = between_planes(e);
    }
    if (!any_line) {
      return nullptr;
    }
    const std::optional<detail::DressupSide> side = detail::dressup_side(input, owner);
    if (!side) {
      return nullptr;
    }
    // (Concave edges: the rounding's fill run on past the ends and merged
    // with the body, filled_on_past_ends, mitcad#5061.)
    if (*side == detail::DressupSide::Outside) {
      return filled_on_past_ends(input, owner, contact, generated, made, build);
    }
    const TopoDS_Shape& solid = input.occt();
    const double tolerance = std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(solid, TopAbs_VERTEX));
    // (The kernel's made faces, as ended_where_run_past finds them.)
    std::vector<int> made_faces;
    std::vector<Bnd_Box> made_boxes;
    for (int f = 0; f < made.face_count(); ++f) {
      for (const std::string& name : made.face_names(f)) {
        if (name.compare(0, generated.size(), generated) == 0) {
          Bnd_Box box;
          BRepBndLib::Add(made.face(f), box);
          made_faces.push_back(f);
          made_boxes.push_back(box);
          break;
        }
      }
    }
    if (made_faces.empty()) {
      return nullptr;
    }
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_at;
    TopExp::MapShapesAndUniqueAncestors(solid, TopAbs_VERTEX, TopAbs_FACE, faces_at);
    Bnd_Box bounds;
    BRepBndLib::Add(solid, bounds);
    const double span = std::sqrt(bounds.SquareExtent());
    const double whole = std::abs(detail::volume_of(solid));
    const double least = 1.0e-9 * std::max(1.0, whole);
    // (The space filled reaches a quarter of the contact past the rounding's
    // contact lines; the corner measured reaches to them.)
    const double width = 1.25 * contact + 10.0 * tolerance;
    const double touch = contact + 10.0 * tolerance;
    // (Edges parallel within OCCT's angular tolerance of its fillets, as the
    // tangent chains take them, kTangentChainAngle.)
    constexpr double kParallel = 1.0e-2;
    std::vector<EndPlane> carried;
    std::vector<TopoDS_Shape> spaces;
    std::vector<TopoDS_Shape> fills;
    // (Per end carried on: its edge and the far end of its space on the
    // edge's line.)
    std::vector<std::pair<int, gp_Pnt>> run_to;
    const std::vector<EndPlane> found_ends = end_planes(input, owner, contact, 1.5, tolerance, true);
    // The body's part round the ends, for the corners looked at there, so
    // that each corner is not cut with the whole body (mitcad#4855). A corner
    // is looked at `stretch` past its end first; the whole of its run through
    // the body only where that tells too little.
    const double stretch = 6.0 * width;
    BodyPartNear near_ends(solid);
    for (const EndPlane& end : found_ends) {
      if (between_planes(end.edge)) {
        near_ends.add(end.at, stretch + 3.0 * width);
      }
    }
    int looked = 0;
    for (const EndPlane& end : found_ends) {
      if (end.continued || end.wall || !between_planes(end.edge) || runs_on_own_curve(input, end, tolerance) ||
          !runs_along_past(input, end, tolerance)) {
        continue;
      }
      const TopoDS_Edge& edge = TopoDS::Edge(input.edge(end.edge));
      const std::vector<int> own = edge_faces.at(end.edge);
      // (Along the line where the edge's two planes meet, away from the
      // edge, and the point of that line at the end: the spaces filled lie
      // on the two planes exactly, so that their faces join the edge's.)
      const gp_Pln plane0 = BRepAdaptor_Surface(input.face(own[0]), false).Plane();
      const gp_Pln plane1 = BRepAdaptor_Surface(input.face(own[1]), false).Plane();
      const gp_XYZ axis0 = plane0.Axis().Direction().XYZ();
      const gp_XYZ axis1 = plane1.Axis().Direction().XYZ();
      gp_XYZ line = axis0.Crossed(axis1);
      if (line.Modulus() <= 1.0e-6) {
        continue;
      }
      line.Normalize();
      if (gp_Vec(middle_of(edge), end.at).XYZ().Dot(line) < 0.0) {
        line.Reverse();
      }
      const gp_Dir along(line);
      const double on0 = axis0.Dot(plane0.Location().XYZ());
      const double on1 = axis1.Dot(plane1.Location().XYZ());
      const double on_end = line.Dot(end.at.XYZ());
      const gp_Pnt apex((axis1.Crossed(line) * on0 + line.Crossed(axis0) * on1 + axis0.Crossed(axis1) * on_end) /
                        axis0.Dot(axis1.Crossed(line)));
      if (apex.Distance(end.at) > 10.0 * tolerance) {
        continue;
      }
      // The end face: at the end's vertex, beside the edge's own two, on the
      // end's plane, facing away from the edge.
      TopoDS_Vertex vertex = TopExp::FirstVertex(edge);
      if (vertex.IsNull() || BRep_Tool::Pnt(vertex).Distance(end.at) > 10.0 * tolerance) {
        vertex = TopExp::LastVertex(edge);
      }
      if (vertex.IsNull() || !faces_at.Contains(vertex)) {
        continue;
      }
      int end_face = -1;
      for (const TopoDS_Shape& face : faces_at.FindFromKey(vertex)) {
        const int f = input.face_index(face);
        if (f < 0 || std::find(own.begin(), own.end(), f) != own.end() ||
            BRepAdaptor_Surface(input.face(f), false).GetType() != GeomAbs_Plane) {
          continue;
        }
        const gp_Pln plane = BRepAdaptor_Surface(input.face(f), false).Plane();
        if (std::abs(std::abs(plane.Axis().Direction().Dot(end.plane.Axis().Direction())) - 1.0) <= 1.0e-9 &&
            plane.Distance(end.at) <= 10.0 * tolerance) {
          end_face = f;
          break;
        }
      }
      if (end_face < 0) {
        continue;
      }
      const gp_Dir facing = outward_plane_normal(input.face(end_face));
      const double leaving = gp_Vec(facing).Dot(gp_Vec(along));
      if (gp_Vec(facing).Dot(gp_Vec(end.out)) <= 0.0 || leaving < 0.1) {
        continue;
      }
      // (The kernel's rounding ended on the plane: none of its made faces
      // reaches past it near the end, as ended_where_run_past measures it.)
      {
        const TopoDS_Shape beyond = box_past(end.at, end.out, end.reach, 10.0 * tolerance);
        const double s = 2.0 * end.reach;
        const gp_Pnt& at = end.at;
        Bnd_Box near_end;
        near_end.Update(at.X() - s, at.Y() - s, at.Z() - s, at.X() + s, at.Y() + s, at.Z() + s);
        bool ran_past = false;
        for (std::size_t i = 0; i < made_faces.size() && !ran_past; ++i) {
          if (made_boxes[i].IsOut(near_end)) {
            continue;
          }
          BRepExtrema_DistShapeShape distance(made.face(made_faces[i]), beyond);
          ran_past = distance.IsDone() && (distance.InnerSolution() || distance.Value() <= tolerance);
        }
        if (ran_past) {
          continue;
        }
      }
      // The ways into the edge's two faces, at right angles to it: each
      // under the other face's plane, the edge being convex.
      const gp_Vec normal0(outward_plane_normal(input.face(own[0])));
      const gp_Vec normal1(outward_plane_normal(input.face(own[1])));
      gp_Vec into0 = gp_Vec(along).Crossed(normal0);
      gp_Vec into1 = gp_Vec(along).Crossed(normal1);
      if (into0.Magnitude() <= 1.0e-9 || into1.Magnitude() <= 1.0e-9) {
        continue;
      }
      into0.Normalize();
      into1.Normalize();
      if (into0.Dot(normal1) > 0.0) {
        into0.Reverse();
      }
      if (into1.Dot(normal0) > 0.0) {
        into1.Reverse();
      }
      if (into0.Dot(normal1) > -1.0e-6 || into1.Dot(normal0) > -1.0e-6) {
        continue;
      }
      // (From where the end plane crosses the space's section: an end face
      // at a slant to the edge leaves air past it beside the edge before the
      // end; and up to where the plane crosses the section last.)
      double from = 0.0;
      double crossed = 0.0;
      for (const gp_Vec& offset : {gp_Vec(0.0, 0.0, 0.0), into0 * width, into1 * width}) {
        const double at_plane = -offset.Dot(gp_Vec(facing)) / leaving;
        from = std::min(from, at_plane);
        crossed = std::max(crossed, at_plane);
      }
      from -= 10.0 * tolerance;
      ++looked;
      // The rounding's corner carried on along the whole body, past the
      // plane.
      const TopoDS_Shape beyond_plane =
          BRepPrimAPI_MakeHalfSpace(BRepBuilderAPI_MakeFace(end.plane).Face(), end.at.Translated(gp_Vec(end.out)))
              .Solid();
      // The body's material in the corner past the plane, in pieces: those
      // on the plane, then each that begins where those reach. First over a
      // stretch past the end: what lies farther along changes nothing where
      // the material on the plane ends more than twice the space's width
      // before the stretch does (`next`, the next piece, counts only within
      // that below) or there is none on the plane. Else over the whole run.
      struct Piece {
        double from = 0.0;
        double to = 0.0;
        bool at_plane = false;
        bool joined = false;
      };
      std::vector<Piece> pieces;
      double runs = 0.0;
      bool started = false;
      bool told = false;
      for (const double reach : {crossed + stretch, span + width}) {
        const bool whole_run = reach >= span + width;
        const TopoDS_Shape past = untouched_boolean<BRepAlgoAPI_Common>(
            wedge_along(apex, into0 * touch, into1 * touch, along, from, std::min(reach, span + width)), beyond_plane);
        if (past.IsNull()) {
          continue;
        }
        const TopoDS_Shape taken = untouched_boolean<BRepAlgoAPI_Common>(past, near_ends.part_for(past));
        if (taken.IsNull()) {
          continue;
        }
        pieces.clear();
        runs = 0.0;
        started = false;
        bool cut_short = false;
        for (TopExp_Explorer ex(taken, TopAbs_SOLID); ex.More(); ex.Next()) {
          const std::pair<double, double> lies = span_along(ex.Current(), apex, along);
          if (std::abs(detail::volume_of(ex.Current())) <= least) {
            // (A piece too small to count that the stretch may have cut.)
            cut_short = cut_short || lies.second >= reach - 10.0 * tolerance;
            continue;
          }
          Piece piece;
          piece.from = lies.first;
          piece.to = lies.second;
          for (TopExp_Explorer vx(ex.Current(), TopAbs_VERTEX); vx.More() && !piece.at_plane; vx.Next()) {
            piece.at_plane = end.plane.Distance(BRep_Tool::Pnt(TopoDS::Vertex(vx.Current()))) <= 10.0 * tolerance;
          }
          pieces.push_back(piece);
        }
        for (Piece& piece : pieces) {
          if (piece.at_plane) {
            runs = started ? std::max(runs, piece.to) : piece.to;
            started = true;
            piece.joined = true;
          }
        }
        for (bool grew = started; grew;) {
          grew = false;
          for (Piece& piece : pieces) {
            if (!piece.joined && piece.from <= runs + 10.0 * tolerance) {
              piece.joined = true;
              runs = std::max(runs, piece.to);
              grew = true;
            }
          }
        }
        told = whole_run || (!cut_short && (!started || runs + 2.0 * width + 20.0 * tolerance <= reach));
        if (told) {
          break;
        }
      }
      if (!told) {
        continue;
      }
      if (!started) {
        trace_end_planes("carried on: no material past the end, edge", static_cast<double>(end.edge));
        continue;
      }
      if (runs <= from + 10.0 * tolerance) {
        continue;
      }
      double next = Precision::Infinite();
      for (const Piece& piece : pieces) {
        if (!piece.joined) {
          next = std::min(next, piece.from);
        }
      }
      // (No straight edge of the body parallel to the edge in the corner as
      // far as the rounding runs on.)
      const TopoDS_Shape runs_through = untouched_boolean<BRepAlgoAPI_Common>(
          wedge_along(apex, into0 * touch, into1 * touch, along, from, runs), beyond_plane);
      if (runs_through.IsNull()) {
        continue;
      }
      bool parallel = false;
      for (int e = 0; e < input.edge_count() && !parallel; ++e) {
        const TopoDS_Edge& other = TopoDS::Edge(input.edge(e));
        if (e == end.edge || BRep_Tool::Degenerated(other)) {
          continue;
        }
        const BRepAdaptor_Curve other_curve(other);
        if (other_curve.GetType() != GeomAbs_Line) {
          continue;
        }
        const double angle = other_curve.Line().Direction().Angle(along);
        if (angle > kParallel && angle < 3.14159265358979323846 - kParallel) {
          continue;
        }
        BRepExtrema_DistShapeShape near_corner(other, runs_through);
        parallel = near_corner.IsDone() && (near_corner.InnerSolution() || near_corner.Value() <= tolerance);
      }
      if (parallel) {
        trace_end_planes("carried on: an edge runs in the corner past the end, edge", static_cast<double>(end.edge));
        continue;
      }
      const double to = runs + std::min(width, 0.5 * (next - runs));
      const TopoDS_Shape space = wedge_along(apex, into0 * width, into1 * width, along, from, to);
      const TopoDS_Shape fill = untouched_boolean<BRepAlgoAPI_Cut>(space, near_ends.part_for(space));
      if (fill.IsNull() || std::abs(detail::volume_of(fill)) <= least) {
        continue;
      }
      if (tracing_end_planes()) {
        std::fprintf(stderr, "end planes: carried on past the end of edge %d by %.9g\n", end.edge, to);
      }
      carried.push_back(end);
      spaces.push_back(space);
      fills.push_back(fill);
      run_to.emplace_back(end.edge, apex.Translated(gp_Vec(along) * to));
    }
    // (In the try being timed: how many ends had their corner looked at,
    // mitcad#4855.)
    mark_try(std::to_string(looked) + " of " + std::to_string(found_ends.size()) + " ends looked past, " +
             std::to_string(spaces.size()) + " carried on");
    if (spaces.empty()) {
      return nullptr;
    }
    const auto fused = [](const std::vector<TopoDS_Shape>& solids) {
      TopoDS_Shape all = solids.front();
      for (std::size_t i = 1; i < solids.size() && !all.IsNull(); ++i) {
        all = untouched_boolean<BRepAlgoAPI_Fuse>(all, solids[i]);
      }
      return all;
    };
    const TopoDS_Shape space_tool = fused(spaces);
    const TopoDS_Shape fill_tool = fused(fills);
    if (space_tool.IsNull() || fill_tool.IsNull()) {
      return nullptr;
    }
    const BooleanResult joined = boolean(BooleanOp::Join, {&input}, Shape(space_tool));
    if (joined.pieces.size() != 1) {
      trace_end_planes("carried on: pieces of the filled body", static_cast<double>(joined.pieces.size()));
      return nullptr;
    }
    const ShapePtr body = detail::join_same_surfaces(joined.pieces.front().shape);
    if (!body) {
      return nullptr;
    }
    // The selected edges on the filled body.
    const std::vector<int> moved = picked_on_rebuilt(input, owner, *body, run_to, 10.0 * tolerance);
    if (moved.empty()) {
      return nullptr;
    }
    ShapePtr dressed;
    try {
      dressed = build(*body, moved);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception& error) {
      if (tracing_end_planes()) {
        std::fprintf(stderr, "end planes: carried on: the dressup of the filled body fails: %s\n", error.what());
      }
      return nullptr;
    }
    if (!dressed) {
      return nullptr;
    }
    // The space cut out again; solids of no volume the cut leaves beside the
    // body dropped.
    const BooleanResult cut = boolean(BooleanOp::Cut, {dressed.get()}, Shape(fill_tool));
    ShapePtr piece;
    int pieces = 0;
    for (const BooleanPiece& part : cut.pieces) {
      if (std::abs(detail::volume_of(part.shape->occt())) > least) {
        piece = part.shape;
        ++pieces;
      }
    }
    if (pieces != 1) {
      trace_end_planes("carried on: pieces after the cut", static_cast<double>(pieces));
      return nullptr;
    }
    ShapePtr result = detail::join_same_surfaces(piece);
    if (!result) {
      return nullptr;
    }
    int solids = 0;
    for (TopExp_Explorer ex(result->occt(), TopAbs_SOLID); ex.More(); ex.Next()) {
      ++solids;
    }
    if (solids != 1 || !BRepCheck_Analyzer(result->occt()).IsValid() || !closed_solids(result->occt()) ||
        !holds_made_face(*result, generated)) {
      trace_end_planes("carried on: the result is not one valid closed solid with the rounding");
      return nullptr;
    }
    // More taken than the kernel's rounding takes, all of it within the
    // spaces: outside them the two are the same.
    const double allowed = 1.0e-6 * std::max(1.0, whole);
    const double kept = std::abs(detail::volume_of(result->occt()));
    const double kernel = std::abs(detail::volume_of(made.occt()));
    const TopoDS_Shape result_outside = untouched_boolean<BRepAlgoAPI_Cut>(result->occt(), space_tool);
    const TopoDS_Shape kernel_outside = untouched_boolean<BRepAlgoAPI_Cut>(made.occt(), space_tool);
    if (result_outside.IsNull() || kernel_outside.IsNull()) {
      return nullptr;
    }
    const double off = std::abs(detail::volume_of(result_outside)) - std::abs(detail::volume_of(kernel_outside));
    if (tracing_end_planes()) {
      std::fprintf(stderr, "end planes: carried on: %.9g taken more than the kernel's, %.9g outside the spaces\n",
                   kernel - kept, off);
    }
    if (kept >= kernel - allowed || std::abs(off) > allowed) {
      return nullptr;
    }
    result->copy_notes(*dressed);
    // (Its faces named as the kernel's build names them.)
    return with_kernel_names(result, made, carried, tolerance);
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return nullptr;
  }
}

// A dressup (`role` "fillet" or "chamfer", its surface `what`: "rounding"
// or "bevel") of straight edges between two planes that end on a flat face
// of a rounded body smaller than the dressup's section, the face ending in
// a rounding tangent to it there (end_face_dressup.hpp, mitcad#2229, GitHub
// mitcad/Mitcad#566), whose contact lies past both faces beside such an
// edge: no such dressup exists there (it touches neither face), refused in
// words before the geometry kernel with the largest size that fits
// (std::invalid_argument: no smaller retry; `size` the size asked of an
// edge, `size_word` its word). Elsewhere nothing: the kernel builds the
// dressup, its end past such a face included.
void refuse_wider_than_the_body(const char* role, const char* what, const Shape& input,
                                const std::vector<int>& owner, const detail::SectionReach& reach, bool round,
                                const std::function<double(int)>& size, const char* size_word) {
  std::optional<detail::WiderThanBody> wider;
  try {
    OCC_CATCH_SIGNALS
    const std::optional<detail::DressupSide> side = detail::dressup_side(input, owner);
    if (!side || *side != detail::DressupSide::Within) {
      return;
    }
    wider = detail::wider_than_the_body(input, owner, reach, round);
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return;
  }
  if (!wider) {
    return;
  }
  const int e = wider->edge;
  // (In thousandths of a millimetre, down.)
  const double fits = std::floor(wider->fits * size(e) * 1000.0 + 1.0e-6) / 1000.0;
  char text[32];
  std::snprintf(text, sizeof text, "%.3f", fits);
  const std::string largest = std::string(": the largest ") + size_word + " that fits is " + text + " mm";
  throw std::invalid_argument(
      std::string(role) + " failed; " +
      placed_error(std::string("the ") + what +
                       " is wider than the body at its edge and touches neither face beside it" + largest,
                   std::string("the ") + what + " of " + describe_edge(input, e) +
                       " is wider than the body there and touches neither face beside it" + largest,
                   {edge_place(input.edge_name(e))}));
}

// A chamfer of a convex edge whose band on a flat face beside the edge
// runs into material standing on that face (a boss, a pin rising from it
// inside its outline; protrusion_in_band.hpp, mitcad#3164): the bevel
// would take away the foot of that material with the band, and no bevel of
// that size ends on the face there. Refused in words before the geometry
// kernel (std::invalid_argument: no smaller retry, no path past narrow
// faces, which cut the material down to slivers by the bevel's plane), with
// how far the material stands from the edge and how far the bevel reaches
// along that face; the edge and the material's face painted. Elsewhere
// nothing. Since mitcad#3267 also on a curved face and for material whose
// foot is rounded (tangent to the face); a rounding (fillet) running into
// such material is refused by the same words (`role` "fillet", `what`
// "rounding") where it cannot be built over it (over_cutouts, in fillet()),
// only for material beside a part of the edge (`partial_only`: a wall
// beyond a narrow ledge all along the edge is the way past narrow faces',
// mitcad#2352).
std::optional<detail::ProtrusionInBand> find_protrusion_in_band(const Shape& input, const std::vector<int>& owner,
                                                                const detail::SectionReach& reach,
                                                                bool partial_only = false, bool ledge_chain = false) {
  try {
    OCC_CATCH_SIGNALS
    return detail::protrusion_in_band(input, owner, reach, partial_only, ledge_chain);
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return std::nullopt;
  }
}

[[noreturn]] void refuse_protrusion_in_band(const char* role, const char* what, const Shape& input,
                                            const detail::ProtrusionInBand& in_band) {
  // (In thousandths of a millimetre.)
  const auto mm = [](double value) {
    char text[32];
    std::snprintf(text, sizeof text, "%.3f", value);
    return std::string(text);
  };
  const std::string clear = mm(in_band.clear);
  const std::string reaches = mm(in_band.reach);
  const NameList& wall_names = input.face_names(in_band.wall);
  const NameList& stood_on = input.face_names(in_band.face);
  // (The faces' names for the detail, "an unnamed face" for none.)
  const std::string wall = wall_names.empty() ? std::string() : wall_names.front();
  const std::string face = stood_on.empty() ? std::string() : stood_on.front();
  std::vector<ErrorPlace> places{edge_place(input.edge_name(in_band.edge))};
  if (!wall_names.empty()) {
    places.push_back(face_place(wall_names.front()));
  }
  const std::string the = std::string("the ") + what;
  throw std::invalid_argument(
      std::string(role) + " failed; " +
      placed_error(the + " runs into material standing on the face beside its edge and would cut it away: "
                         "that material stands " +
                       clear + " mm from the edge, nearer than the " + reaches + " mm " + the +
                       " reaches along that face",
                   the + " of " + describe_edge(input, in_band.edge) + " reaches " + reaches + " mm along " +
                       (face.empty() ? std::string("an unnamed face") : "face " + face) + ", where " +
                       (wall.empty() ? std::string("an unnamed face") : "face " + wall) + " rises from it " + clear +
                       " mm from the edge; " + the + " would cut that material away",
                   places));
}

// The chamfer's refusal (mitcad#3164): where a protrusion stands in a
// bevel's band, std::invalid_argument in words; elsewhere nothing. A rim
// beyond a strip the bevel takes whole all along its chain on the face is
// no protrusion in the band (`ledge_chain`, mitcad#4420): the bevel meets it
// as a narrow face's far edge, whether the chain's curved edges are listed
// or come with the tangent chain.
void refuse_protrusion_in_band(const Shape& input, const std::vector<int>& owner,
                               const detail::SectionReach& reach) {
  if (const std::optional<detail::ProtrusionInBand> in_band =
          find_protrusion_in_band(input, owner, reach, false, true)) {
    refuse_protrusion_in_band("chamfer", "bevel", input, *in_band);
  }
}

// How far a dressup reaching `contact` along its faces counts as reaching
// where the geometry kernel fails at its exact size: a face whose far edge
// lies exactly as far from the edge, or up to the 0.1 % that the smaller
// retry takes off further, is taken away as a narrower face is (GitHub
// #353, mitcad#1819): the dressup at its full size on the face continued
// past that edge, the face beyond grown out to meet it, rather than the
// retry's 0.1 % smaller dressup with a sliver of the face left. A strip of
// the face left beside it at that width is taken away with it
// (without_strips, as after the retry).
double exactly_wide(double contact) {
  return contact * (2.0 - kShrink);
}

} // namespace

namespace detail {

// The kernel's error `kernel` of a dressup wider than a face beside its
// edge, with `where` (overflow_failure's words): the person reads `where`
// after the kernel error's opening clause ("fillet failed; ", "chamfer: ",
// which the import reads) and the kernel's message goes to the detail,
// whether the kernel's text says what it is in words of its own (a placed
// error: what a person reads ends before its places; mitcad#1819: "no ball
// of the radius touches both faces" where the rounding is wider than the
// face) or is the kernel's raw text (mitcad#4111: "ChFi3d_Builder:only 2
// faces" stood before the narrow face's words). A result the kernel left
// open, said in the words of OpenResult or require_closed by a dressup
// inside (a whole chain's, a part's), is `where` alone, the kernel's words
// in the detail: never that the result is not a closed solid where the
// dressup takes a narrow face away (mitcad#1819, GitHub #1216's rounding,
// mitcad#3595).
std::string worded_failure(const std::string& kernel, const std::string& where) {
  // A convex and a concave dressup meeting in a sharp corner of the face
  // between them, or tangentially where that face ends in a cusp
  // (opposed_sharp_corner, mitcad#3385): that corner is what no dressup of
  // the size can be built past, so its refusal stands as it is, never the
  // narrow face's words, which would send the person to a face the dressup
  // could take away (mitcad#3776: a web's outer edge running tangentially
  // into a boss's foot, both picked through a face, refused as a narrow
  // face that "cannot meet the face beyond it").
  if (kernel.substr(0, kernel.find(kPlacedTail)).find(kOpposedCorner) != std::string::npos) {
    return kernel;
  }
  for (const char* open : {"the fillet would leave the body open", "the chamfer would leave the body open"}) {
    if (kernel.compare(0, std::strlen(open), open) == 0) {
      return with_detail(where, " (the geometry kernel: " + error_message(kernel) + ")");
    }
  }
  std::string start;
  for (const char* opening : {"fillet failed; ", "fillet: ", "chamfer failed; ", "chamfer: "}) {
    if (kernel.compare(0, std::strlen(opening), opening) == 0) {
      start = opening;
      break;
    }
  }
  return with_detail(start + where, " (the geometry kernel: " + error_message(kernel).substr(start.size()) + ")");
}

// (Defined with chamfer_trace below; fillet_trace uses them too.)
bool chamfer_trace_on();
void trace_line(const std::string& line);
namespace {
std::string handled_error();
} // namespace

} // namespace detail

namespace {

using detail::worded_failure;

// With MITCAD_DRESSUP_TRACE: a "dressup-trace:" line on standard error for
// a step of a fillet's rounding of edge groups apart (mitcad#4396: a
// rounding of twelve rib tops apart from each other ran past the item's
// time where each alone built in a fraction of a second, and the trace said
// neither which step took the time nor why the groups one by one gave way
// to all of them at once; the corpus check of the .f3d designs sets it).
void fillet_trace(const std::string& feature, const std::string& what) {
  if (detail::chamfer_trace_on()) {
    detail::trace_line("fillet " + feature + ": " + what);
  }
}

// "in 1.23 s" since `start`, for fillet_trace.
std::string seconds_since(std::chrono::steady_clock::time_point start) {
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  char text[32];
  std::snprintf(text, sizeof text, "in %.2f s", seconds);
  return text;
}

// A rounding of concave selected edges (`owner`) wider than a narrow face
// beside them whose far edges go on tangentially into convex faces beyond
// (a step's riser running into a round face, mitcad#2208): `build` rounds,
// at the full size, the body with each such narrow face replaced by the
// faces beyond continued along their own surfaces up to the edge's other
// face (faces_beyond_grown), so that the ball takes the narrow face away and
// rolls on over the face beyond, as where the geometry kernel's own rounding
// runs onto it. A face beyond that bends away from the material (a hole's
// round wall after a short straight stretch tangent to it, the corner
// beside it rounded, mitcad#2419, GitHub #667) is continued the same way,
// the space between it and the narrow face filled, which the rounding
// covers. The result is taken where it is one closed solid holding a
// face of the rounding and the whole input lies within it (a rounding of
// concave edges only adds material: the material taken away with the
// narrow face is filled again, the narrow face consumed all along), with
// what it adds past the walls of the face the ball touches cut away
// (added_past_walls, mitcad#2330); its faces are named after the picked
// edges. Null otherwise (never throws but
// for cancelling and invalid arguments); `applies` tells whether there was
// such a narrow face with material taken away past it (not only space
// filled). Other narrow faces beside the edges, still narrow on
// that body, are continued past their far edges there (over_narrow_faces).
// `partly` (mitcad#6249): only where such a narrow face has convex far edges
// too, the face beyond ending before it does (a tube shorter than the wall
// under it): the face beyond's surface in its place along the whole edge,
// and past the convex far edges that surface continued and the rounding cut
// by the faces there (over_narrow_faces, first: the kernel alone, where it
// builds such a rounding, leaves it standing out past those faces).
template <class Build>
ShapePtr over_tangent_far_edges(const std::string& feature, const Shape& input, const std::vector<int>& owner,
                                double contact, Build&& build, bool& applies, bool partly = false) {
  applies = false;
  try {
    OCC_CATCH_SIGNALS
    const ShapePtr copy = detail::working_copy(input);
    const std::optional<detail::FacesBeyondGrown> grown =
        detail::faces_beyond_grown(*copy, owner, contact, false, partly);
    if (!grown || grown->partly != partly) {
      return nullptr;
    }
    // (Only filled past faces beyond bending away from the material,
    // mitcad#2419: where that fails, the other ways past the narrow faces
    // are tried as before.)
    applies = !grown->filled;
    ShapePtr made;
    if (partly) {
      made = over_narrow_faces(feature, "fillet", *grown->body, grown->owner, contact, 1.0, build);
    } else {
      try {
        made = build(*grown->body, grown->owner);
      } catch (const std::invalid_argument&) {
        throw;
      } catch (const Cancelled&) {
        throw;
      } catch (...) {
        made = over_narrow_faces(feature, "fillet", *grown->body, grown->owner, contact, 1.0, build);
      }
    }
    // What the rounding adds past the walls of the face the ball touches
    // beside the narrow one (a lip standing out past an earlier rounding of
    // the corner where the rounding's contact runs off that face onto it,
    // ended on the end face's plane: a step at the earlier rounding's foot,
    // GitHub #608) is cut away, the walls continued down past the face
    // (added_past_walls, mitcad#2330); where such a wall does not stand at
    // right angles to the face (added_past_walls throws), this gives null
    // and the rounding fails in words (past_narrow_faces).
    if (made && grown->replaced.size() == 1) {
      const std::optional<ShapePtr> lip = detail::added_past_walls(*copy, grown->replaced.front().first,
                                                                   grown->replaced.front().second, *made);
      if (lip && *lip) {
        const BooleanResult clipped = boolean(BooleanOp::Cut, {made.get()}, **lip);
        if (!clipped.touched.empty() && clipped.touched.front() && clipped.pieces.size() == 1 &&
            BRepCheck_Analyzer(clipped.pieces.front().shape->occt()).IsValid()) {
          const ShapePtr kept = clipped.pieces.front().shape;
          kept->copy_notes(*made);
          made = kept;
        } else if (std::abs(detail::volume_of((*lip)->occt())) >
                   1.0e-9 * std::max(1.0, std::abs(detail::volume_of(input.occt())))) {
          // (A lip of micrometres the cut cannot take away stays, as
          // before; a larger one is never left.)
          return nullptr;
        }
      }
    }
    if (!made || !closed_solids(made->occt()) || !holds_made_face(*made, feature + ":fillet(")) {
      return nullptr;
    }
    int solids = 0;
    for (TopExp_Explorer ex(made->occt(), TopAbs_SOLID); ex.More(); ex.Next()) {
      ++solids;
    }
    if (solids != 1) {
      return nullptr;
    }
    // (The input less the result: nothing.)
    BRepAlgoAPI_Cut left;
    NCollection_List<TopoDS_Shape> arguments;
    NCollection_List<TopoDS_Shape> tools;
    arguments.Append(input.occt());
    tools.Append(made->occt());
    left.SetArguments(arguments);
    left.SetTools(tools);
    left.SetNonDestructive(true);
    left.SetRunParallel(true);
    left.Build();
    const double whole = std::abs(detail::volume_of(input.occt()));
    if (!left.IsDone() || left.HasErrors() ||
        std::abs(detail::volume_of(left.Shape())) > 1.0e-6 * std::max(1.0, whole)) {
      return nullptr;
    }
    return with_renames(made, grown->renames);
  } catch (const std::invalid_argument&) {
    throw;
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return nullptr;
  }
}

// A rounding of convex selected edges (`owner`) wider than a narrow face
// beside them whose far edges across it go on concavely into one face
// beyond rising from it (a ledge before a spike's foot, mitcad#2352,
// GitHub #620): `build` rounds, at the full size, the body with the narrow
// face taken away there and the face beyond continued down along its own
// surface to the edge's other face (faces_beyond_grown's `rising`), so
// that the rounding is tangent to the other face and the face beyond, as
// the ball rolling past the ledge makes it. The result is taken where it
// is one closed solid holding a face of the rounding and lying within the
// input (a rounding of convex edges only takes material away); its faces
// are named after the picked edges. Null otherwise (never throws but for
// cancelling and invalid arguments).
template <class Build>
ShapePtr over_rising_far_edges(const std::string& feature, const Shape& input, const std::vector<int>& owner,
                               double contact, Build&& build) {
  try {
    OCC_CATCH_SIGNALS
    const ShapePtr copy = detail::working_copy(input);
    const std::optional<detail::FacesBeyondGrown> grown = detail::faces_beyond_grown(*copy, owner, contact, true);
    if (!grown) {
      return nullptr;
    }
    ShapePtr made;
    try {
      made = build(*grown->body, grown->owner);
    } catch (const std::invalid_argument&) {
      throw;
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
      return nullptr;
    }
    if (!made || !closed_solids(made->occt()) || !holds_made_face(*made, feature + ":fillet(")) {
      return nullptr;
    }
    int solids = 0;
    for (TopExp_Explorer ex(made->occt(), TopAbs_SOLID); ex.More(); ex.Next()) {
      ++solids;
    }
    if (solids != 1) {
      return nullptr;
    }
    // (The result less the input: nothing.)
    BRepAlgoAPI_Cut past;
    NCollection_List<TopoDS_Shape> arguments;
    NCollection_List<TopoDS_Shape> tools;
    arguments.Append(made->occt());
    tools.Append(input.occt());
    past.SetArguments(arguments);
    past.SetTools(tools);
    past.SetNonDestructive(true);
    past.SetRunParallel(true);
    past.Build();
    const double whole = std::abs(detail::volume_of(input.occt()));
    if (!past.IsDone() || past.HasErrors() ||
        std::abs(detail::volume_of(past.Shape())) > 1.0e-6 * std::max(1.0, whole) ||
        !(std::abs(detail::volume_of(made->occt())) < whole)) {
      return nullptr;
    }
    return with_renames(made, grown->renames);
  } catch (const std::invalid_argument&) {
    throw;
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return nullptr;
  }
}

void add_new_messages(Shape& into, const Shape& from);

// A fillet or chamfer (`role`) of concave edges that runs over holes opening
// on a face beside them (detail::fill_openings), or whose narrow face goes
// on only partly into a round face beyond (detail::partly_tangent_far_edges,
// a fillet's), mitcad#6249. `build` dresses the edges on the body with the
// holes closed at their face, and what it added is cut by the holes' walls
// continued out of it. The case: a rounding of 8 mm at the foot of a wall
// 5.5 mm high under a tube, its flange with a row of countersinks 3.25 mm
// from the wall. Each countersink's cone, going on widening, cuts the
// rounding right through to the wall and the tube, so the rounding is a row
// of separate pieces; the geometry kernel, rolling the ball on the holes'
// rims, failed on one edge and left the other's rounding standing out past
// the wall. `built`, where given, is what the ways before made: it stays
// unless the check finds it reaching to the wrong side of the body or
// standing out past it (dressup_check). Without one it is called last, after
// the ways past the narrow faces and the ends on planes (and a fillet's
// groups apart) built nothing, so that what those build keeps their result
// (mitcad#6336). The result is taken only where that
// check finds nothing on it: one closed solid with a face of the dressup.
// Null otherwise (never throws but for cancelling and invalid arguments).
//
// Selected edges with no such hole or face beside them are built after the
// others, on their result, by `exact` (the geometry kernel at the exact
// size), as features of their own would be, where they share no vertex with
// those: the holes' walls cut only what is added beside the holes (the same
// design's rounding of 10 mm between the tube's ends and the wall's top, in
// one fillet with the wall's foot: its material over the wall stands within
// a countersink's cone continued, and the file's body keeps it).
// `contact_of(body, owner)`: how far the dressup of those edges reaches
// along their faces.
template <class Contact, class Build, class Exact>
ShapePtr over_openings(const std::string& feature, const char* role, const Shape& input,
                       const std::vector<int>& owner, Contact&& contact_of, double size, const ShapePtr& built,
                       Build&& build, Exact&& exact) {
  try {
    OCC_CATCH_SIGNALS
    const double contact = contact_of(input, owner);
    const bool fillets = std::string(role) == "fillet";
    const std::optional<detail::DressupSide> side = detail::dressup_side(input, owner);
    if (!side || *side != detail::DressupSide::Outside || !closed_solids(input.occt())) {
      return nullptr;
    }
    const bool holes = detail::reaches_openings(input, owner, contact);
    // (Without holes, what the other ways make of a partly tangent narrow
    // face stays where the check finds nothing on it.)
    if (!holes && (!built || !fillets || !detail::partly_tangent_far_edges(input, owner, contact))) {
      return nullptr;
    }
    const auto sound = [&](const Shape& made) {
      return closed_solids(made.occt()) &&
             detail::dressup_check(input, made, feature, role, *side, size).empty();
    };
    if (built && sound(*built)) {
      return nullptr;
    }
    const auto start = std::chrono::steady_clock::now();
    const auto say = [&](const std::string& what) {
      dressup_step_trace(role, feature, std::string("over the holes beside the edges") +
                                            (holes ? "" : " (none, a narrow face partly tangent)") + ": " + what +
                                            ", " + step_seconds(start));
    };
    // The edges beside the holes, and the others.
    std::vector<int> beside(owner.size(), -1);
    std::vector<int> others;
    std::vector<TopoDS_Vertex> ends;
    for (std::size_t e = 0; e < owner.size() && e < static_cast<std::size_t>(input.edge_count()); ++e) {
      if (owner[e] < 0) {
        continue;
      }
      std::vector<int> alone(owner.size(), -1);
      alone[e] = owner[e];
      const double reach = contact_of(input, alone);
      if (detail::reaches_openings(input, alone, reach) ||
          (fillets && detail::partly_tangent_far_edges(input, alone, reach))) {
        beside[e] = owner[e];
        for (TopExp_Explorer ex(input.edge(static_cast<int>(e)), TopAbs_VERTEX); ex.More(); ex.Next()) {
          ends.push_back(TopoDS::Vertex(ex.Current()));
        }
      } else {
        others.push_back(static_cast<int>(e));
      }
    }
    const bool apart = !ends.empty() && std::none_of(others.begin(), others.end(), [&](int e) {
      for (TopExp_Explorer ex(input.edge(e), TopAbs_VERTEX); ex.More(); ex.Next()) {
        if (std::any_of(ends.begin(), ends.end(), [&](const TopoDS_Vertex& v) { return v.IsSame(ex.Current()); })) {
          return true;
        }
      }
      return false;
    });
    if (!apart) {
      beside = owner;
      others.clear();
    }
    const double beside_contact = contact_of(input, beside);
    const ShapePtr copy = detail::working_copy(input);
    ShapePtr made;
    try {
      if (holes) {
        const std::optional<detail::Cutouts> closed = detail::fill_openings(*copy, beside, beside_contact);
        if (!closed) {
          say("no hole closed");
          return nullptr;
        }
        const ShapePtr whole = build(*closed->body, closed->owner);
        if (!whole) {
          say(std::string("the ") + role + " of the body with the holes closed built nothing");
          return nullptr;
        }
        made = detail::cut_out_again(whole, *closed, *copy);
      } else {
        made = build(*copy, beside);
      }
      // (No point left on an edge: where a corner of the body is gone, or
      // where the filled space or a hole's walls continued touched it.)
      if (made) {
        if (const ShapePtr joined = detail::joined_at_points_left(*made, input)) {
          say("edges joined at the points left on them, " + std::to_string(made->edge_count()) + " edges to " +
              std::to_string(joined->edge_count()));
          made = joined;
        }
      }
      if (made && !others.empty()) {
        const ShapePtr first = made;
        std::vector<int> next(static_cast<std::size_t>(first->edge_count()), -1);
        for (const int e : others) {
          const std::vector<int> pieces = pieces_of(input, e, *first);
          if (pieces.empty()) {
            say("an edge away from the holes is not on the body with the others built");
            return nullptr;
          }
          for (const int piece : pieces) {
            next[static_cast<std::size_t>(piece)] = owner[static_cast<std::size_t>(e)];
          }
        }
        say("the edges beside them built, on to the " + std::to_string(others.size()) + " others");
        made = exact(*first, next);
        if (made) {
          add_new_messages(*made, *first);
        }
      }
    } catch (const std::invalid_argument&) {
      throw;
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
      say("failed: " + detail::handled_error());
      return nullptr;
    }
    if (!made || !holds_made_face(*made, feature + ":" + role + "(")) {
      say("not one closed body with a face of its own");
      return nullptr;
    }
    if (!sound(*made)) {
      say("built, but it stands out past the body or is open");
      return nullptr;
    }
    say("built");
    return made;
  } catch (const std::invalid_argument&) {
    throw;
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return nullptr;
  }
}

// A fillet's `build` for over_openings: the rounding of the concave edges
// `owner` of a body without holes beside them. Where a narrow face is only
// partly tangent to the face beyond, that way alone tells the ball's surface
// (over_tangent_far_edges' `partly`); else `rounded`, the geometry kernel at
// the exact size, and where it fails over the tangent far edges, then past
// the narrow faces. Throws the kernel's failure where none builds.
template <class Rounded>
ShapePtr rounded_beside_no_holes(const std::string& feature, const Shape& body, const std::vector<int>& owner,
                                 double contact, Rounded&& rounded) {
  bool applies = false;
  if (detail::partly_tangent_far_edges(body, owner, contact)) {
    if (ShapePtr over = over_tangent_far_edges(feature, body, owner, contact, rounded, applies, true)) {
      return over;
    }
  }
  try {
    ShapePtr made = rounded(body, owner);
    if (made && !closed_solids(made->occt())) {
      throw OpenResult("fillet");
    }
    return made;
  } catch (const std::invalid_argument&) {
    throw;
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    if (ShapePtr over = over_tangent_far_edges(feature, body, owner, contact, rounded, applies)) {
      return over;
    }
    // (Over a narrow face with tangent far edges never past it along its own
    // surface, as in past_narrow_faces.)
    if (!applies) {
      if (ShapePtr over = over_narrow_faces(feature, "fillet", body, owner, contact, 1.0, rounded)) {
        return over;
      }
    }
    throw;
  }
}

// The rounding of the selected edges (`owner`) whose ball rolls off the
// narrow face beside them onto a face further on (rolled_past.hpp,
// mitcad#3106), where every selected edge's set is a constant one of one
// radius; null otherwise or where it does not apply. `kernel_built`: in
// place of the geometry kernel's rounding of the edge, only where the ball
// rolling on the narrow face's far edge cuts into the face beyond.
ShapePtr rolled_over(const std::string& feature, const Shape& body, const std::vector<FilletSet>& sets,
                     const std::vector<int>& owner, double contact, bool kernel_built = false) {
  double radius = 0.0;
  for (const int s : owner) {
    if (s < 0) {
      continue;
    }
    const FilletSet& set = sets[static_cast<std::size_t>(s)];
    if (set.size != FilletSize::Constant || shaped(set) || (radius > 0.0 && set.radius != radius)) {
      return nullptr;
    }
    radius = set.radius;
  }
  if (!(radius > 0.0)) {
    return nullptr;
  }
  return detail::rolled_past_tangent_faces(feature, body, owner, radius, contact, kernel_built);
}

// The rounding of the selected edges (`owner`) that takes narrow strips
// away whole, each ball rolling on its strip's far edge where the face
// beyond rises from it (mitred_dressup.hpp, mitcad#4196), where every
// selected edge's set is a constant one; null otherwise or where it does
// not apply (never throws but for cancelling).
ShapePtr rolled_on_far_edges(const std::string& feature, const Shape& body, const std::vector<FilletSet>& sets,
                             const std::vector<int>& owner) {
  std::vector<detail::MitredEdge> edges;
  for (int edge = 0; edge < body.edge_count() && edge < static_cast<int>(owner.size()); ++edge) {
    const int s = owner[static_cast<std::size_t>(edge)];
    if (s < 0) {
      continue;
    }
    const FilletSet& set = sets[static_cast<std::size_t>(s)];
    if (shaped(set) || set.size != FilletSize::Constant) {
      return nullptr;
    }
    edges.push_back({edge, set.radius});
  }
  try {
    OCC_CATCH_SIGNALS
    return detail::rolled_on_far_edges(feature, *detail::working_copy(body), edges);
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return nullptr;
  }
}

// A rounding of concave selected edges (`owner`) that the geometry kernel
// failed to build at its exact size and that was built another way
// (`built`: ended on an end face's plane, or over narrow faces
// continued), its fill run on past the ends where the floor goes on
// through the end wall (filled_on_past_ends, mitcad#5061). The case's
// channel ends at a wall whose slot reaches the floor in front of the
// rounding: the end face does not reach across the rounding's section
// there, so the kernel cannot end the rounding on it and
// ended_on_end_planes ends it on the end face's plane; the design runs it
// on through the slot. `build` rounds the edges on the body with the
// corner past those ends cleared; where the kernel cannot end the
// rounding at another end (the channel's start wall), that end is ended on
// its plane as above. `built` where the edges are not all concave or no
// end counts; never throws but for cancelling.
template <class Build>
ShapePtr filled_on_where_built(const Shape& input, const std::vector<int>& owner, double contact,
                               const std::string& generated, ShapePtr built, Build&& build) {
  if (!built) {
    return built;
  }
  try {
    OCC_CATCH_SIGNALS
    const std::optional<detail::DressupSide> side = detail::dressup_side(input, owner);
    if (!side || *side != detail::DressupSide::Outside) {
      trace_end_planes("filled on: the edges are not all concave");
      return built;
    }
    const auto build_or_ended = [&](const Shape& on, const std::vector<int>& edges) -> ShapePtr {
      try {
        return build(on, edges);
      } catch (const std::invalid_argument&) {
        throw;
      } catch (const Cancelled&) {
        throw;
      } catch (...) {
        if (ShapePtr ended = ended_on_end_planes(on, edges, contact, generated, build)) {
          return ended;
        }
        throw;
      }
    };
    if (ShapePtr filled = filled_on_past_ends(input, owner, contact, generated, *built, build_or_ended)) {
      return filled;
    }
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
  }
  return built;
}

// The face past_narrow_faces works past, beside the edges `owner` of
// `input`: overflow_failure's words for a face narrower than a rounding
// reaching `given_contact` along it, else for one exactly as wide (within
// the 0.1 % the smaller retry would take off, exactly_wide); empty where
// there is none. `contact` becomes the reach the face was found at. Never
// throws but for cancelling. With `reach_at` (place_reach), the reach at
// each place of an edge, never more than `given_contact` (mitcad#5447: one
// spot of a chain where its faces meet at a sharp angle made the faces
// along the whole chain narrow); without, `given_contact` everywhere.
// `freeform_words`, where given, becomes the same words with the cause that
// the face is free-form (overflow_failure).
std::string narrow_face_where(const Shape& input, const std::vector<int>& owner, double given_contact,
                              double& contact, const detail::OverflowReachAt* reach_at = nullptr,
                              std::string* freeform_words = nullptr) {
  std::string where;
  contact = given_contact;
  // (The reach at a place, within the given one, `scale` times it.)
  const auto within = [&](double scale) {
    return detail::OverflowReachAt([reach_at, given_contact, scale](const Shape& body, int s, int e, int f, double t) {
      return scale * std::min(given_contact, (*reach_at)(body, s, e, f, t));
    });
  };
  const bool by_place = reach_at != nullptr && *reach_at;
  try {
    const detail::OverflowReachAt exact = by_place ? within(1.0) : detail::OverflowReachAt();
    where = detail::overflow_failure(*detail::working_copy(input), owner, contact, "fillet", nullptr, nullptr,
                                     by_place ? &exact : nullptr, freeform_words);
    // A face exactly as wide as the rounding reaches along it (within the
    // 0.1 % the smaller retry would take off) is taken away as a narrower
    // one is (exactly_wide, GitHub #353: a rounding as large as the side
    // face below its edge is high, ending on the face's far edge).
    if (where.empty()) {
      contact = exactly_wide(given_contact);
      const detail::OverflowReachAt wide = by_place ? within(exactly_wide(1.0)) : detail::OverflowReachAt();
      where = detail::overflow_failure(*detail::working_copy(input), owner, contact, "fillet", nullptr, nullptr,
                                       by_place ? &wide : nullptr, freeform_words);
    }
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    where.clear();
  }
  return where;
}

} // namespace

int detail::lone_narrow_group(const Shape& body, const std::vector<int>& owner,
                              const std::vector<std::vector<int>>& groups, double contact,
                              const OverflowReachAt* reach_at) {
  int lone = -1;
  for (std::size_t g = 0; g < groups.size(); ++g) {
    std::vector<int> selected(owner.size(), -1);
    for (const int edge : groups[g]) {
      if (edge >= 0 && static_cast<std::size_t>(edge) < owner.size()) {
        selected[static_cast<std::size_t>(edge)] = owner[static_cast<std::size_t>(edge)];
      }
    }
    double reach = contact;
    if (narrow_face_where(body, selected, contact, reach, reach_at).empty()) {
      continue;
    }
    if (lone >= 0) {
      return -1;
    }
    lone = static_cast<int>(g);
  }
  return lone;
}

bool detail::alone_first_pays(int body_faces, const std::vector<int>& alone, int all) {
  const double faces = std::max(0, body_faces);
  const auto cost = [&](int edges) { return faces + kEdgeWorthInFaces * std::max(0, edges); };
  double probes = 0.0;
  for (const int edges : alone) {
    probes += cost(edges);
  }
  return 2.0 * probes < cost(all);
}

namespace {

// A rounding of convex picked edges (`owner`) of which one ends in an
// earlier rounding that takes the sharp edge's place from its end on, its
// radius growing from nothing there (mitcad#6050: a slot's ceiling beside an
// outer wall, the corner past the ceiling's end rounded before): `build`
// rounds, at the full size, the body with that earlier rounding filled back
// to the sharp edge, the picked edge and what goes on from it there, and
// the space filled is cut out again: the ball rolls on past the edge's end
// until the earlier rounding is as wide as it is (ending_roundings.hpp). The
// result is taken where it is one closed valid solid holding a face of the
// rounding and no larger than the input; the rounding's faces past the edge's
// end are named after the picked edge, pieces of its rounding. Null
// otherwise (never throws but for cancelling and invalid arguments).
template <class Build>
ShapePtr over_ending_roundings(const std::string& feature, const Shape& input, const std::vector<int>& owner,
                               Build&& build) {
  try {
    OCC_CATCH_SIGNALS
    const ShapePtr copy = detail::working_copy(input);
    std::string why;
    const std::optional<detail::EndingRoundings> filled = detail::fill_ending_roundings(*copy, owner, why);
    if (!filled) {
      if (!why.empty()) {
        dressup_step_trace("fillet", feature, "past an earlier rounding the edge ends in: rejected: " + why);
      }
      return nullptr;
    }
    const auto start = std::chrono::steady_clock::now();
    const Shape& whole = *filled->cutouts.body;
    ShapePtr made;
    try {
      made = build(whole, filled->cutouts.owner);
    } catch (const std::invalid_argument&) {
      throw;
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception& error) {
      dressup_step_trace("fillet", feature,
                         "past an earlier rounding the edge ends in: rejected: failed in " + step_seconds(start) +
                             ": " + error.what());
      return nullptr;
    }
    if (!made || folded_out(whole, filled->cutouts.owner, *made)) {
      dressup_step_trace("fillet", feature,
                         "past an earlier rounding the edge ends in: rejected: " +
                             std::string(made ? "folds out of the body filled" : "nothing built") + " in " +
                             step_seconds(start));
      return nullptr;
    }
    const std::string generated = feature + ":fillet(";
    const ShapePtr cut = detail::cut_out_again(made, filled->cutouts, *copy);
    const double before = std::abs(detail::volume_of(input.occt()));
    if (!cut || (closed_solids(input.occt()) && !closed_solids(cut->occt())) || !holds_made_face(*cut, generated) ||
        std::abs(detail::volume_of(cut->occt())) > before + 1.0e-6 * std::max(1.0, before)) {
      dressup_step_trace("fillet", feature,
                         "past an earlier rounding the edge ends in: rejected: not cut out again as one closed body "
                         "with a face of its own, " +
                             step_seconds(start));
      return nullptr;
    }
    dressup_step_trace("fillet", feature,
                       "past an earlier rounding the edge ends in: built in " + step_seconds(start));
    // (Only in the rounding's own faces: the earlier rounding filled is
    // itself named after the sharp edge it was made on, which is one of the
    // edges that go on here.)
    const ShapePtr result = with_input_names(cut, whole, *copy);
    detail::FaceNamer namer(result->occt());
    for (int f = 0; f < result->face_count(); ++f) {
      NameList names = result->face_names(f);
      for (std::string& name : names) {
        if (name.compare(0, generated.size(), generated) != 0) {
          continue;
        }
        for (const auto& [edge, from] : filled->carried_on) {
          const std::string& own = whole.edge_name(edge);
          const std::string& theirs = copy->edge_name(from);
          if (!own.empty() && !theirs.empty() && name.compare(generated.size(), own.size(), own) == 0 &&
              name.size() > generated.size() + own.size() && name[generated.size() + own.size()] == ')') {
            name.replace(generated.size(), own.size(), theirs);
            break;
          }
        }
      }
      namer.add(result->face(f), names, -1);
    }
    namer.finish();
    ShapePtr named = namer.shape();
    named->copy_notes(*result);
    return named;
  } catch (const std::invalid_argument&) {
    throw;
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return nullptr;
  }
}

// A rounding of the selected edges (`owner`) that the geometry kernel
// failed to build at its exact size, or left open (OpenResult); called
// while that error is handled. Where a face beside the edges is narrower
// than the rounding reaches along it (`contact`, overflow_failure), it is
// built as a chamfer is (over_narrow_faces, mitcad#1819): `build` rounds
// the picked edges at their full size on the body with the narrow faces
// continued, and the faces beyond grow out to meet the rounding; a strip
// of a narrow face narrower than 0.1 % of the rounding left beside it is
// taken away with it (as after the 0.1 % smaller retry). Before all that, a
// picked edge that ends in an earlier rounding is rounded on past its end
// (over_ending_roundings, mitcad#6050), where every radius is `constant`
// along its edges. Where it cannot be built so, the error says in words
// which face the rounding would take away and that the faces beyond cannot
// meet it, the kernel's own error in its detail (worded_failure,
// mitcad#4111); where no face is narrower, the kernel's error stands (the
// 0.1 % smaller retry follows, mitcad#1106). `ends` rounds the ends of
// grooves the edges are (groove_end.hpp, mitcad#2154), null where they are
// not. `rolled(body, contact)` builds the rounding whose ball rolls off the
// narrow face beside one closed convex edge, over the faces tangent beyond
// it, onto a face further on (rolled_past.hpp, mitcad#3106), null where it
// does not apply. `on_far_edges(body)` builds the rounding that takes
// narrow strips away whole, its ball rolling on each strip's far edge where
// the face beyond rises from it (rolled_on_far_edges, mitcad#4196), null
// where it does not apply. `reach_at` (place_reach), where given, is how far
// the rounding reaches along a face at each place of an edge, within
// `given_contact`: a face counts as narrow only where its far edge lies
// within that reach beside it (mitcad#5447: one spot of a chain where its
// faces meet at a sharp angle made the faces along the whole chain narrow,
// with a rounding of 1 named as reaching 6.9 along them); the ways past
// the narrow faces still look for the regions past their far edges within
// `given_contact`.
template <class Build, class Rings, class Ends, class Rolled, class OnFarEdges>
ShapePtr past_narrow_faces(const std::string& feature, const Shape& input, const std::vector<int>& owner,
                           double given_contact, Build&& build, Rings&& rings, Ends&& ends, Rolled&& rolled,
                           OnFarEdges&& on_far_edges, const detail::OverflowReachAt* reach_at = nullptr,
                           bool constant = false) {
  // A picked edge that ends in an earlier rounding taking its place: the
  // rounding rolled on past that end (over_ending_roundings, mitcad#6050).
  // First, and whether or not a face beside the edges is narrow: the
  // kernel has no corner for that end at any size. Radii that change along
  // the edge are laid out over its chain's length, which goes on past the
  // end there: not for those.
  if (constant) {
    if (ShapePtr rolled_on = over_ending_roundings(feature, input, owner, build)) {
      return rolled_on;
    }
  }
  double contact = given_contact;
  std::string freeform_words;
  std::string where = narrow_face_where(input, owner, given_contact, contact, reach_at, &freeform_words);
  // (Each way's end marked in the try being timed, mitcad#4855.)
  mark_try(where.empty() ? "no narrow face" : "a narrow face found");
  if (where.empty()) {
    // No face beside the edges narrower than the rounding: a chain ending
    // against a plane that does not reach across the rounding there is
    // ended on that plane, the rounding on the body without the material
    // past it (ended_on_end_planes, GitHub #353), as below where a narrow
    // face is continued (an overhang's bottom edge rounded from the end
    // face of the block below it, which reaches up the overhang's front
    // face only to an earlier rounding's top edge and not at all behind
    // it: the kernel leaves the end open at every size, mitcad#2276).
    // Else the kernel's error stands.
    if (ShapePtr ended = ended_on_end_planes(input, owner, given_contact, feature + ":fillet(",
                                             [&](const Shape& on, const std::vector<int>& edges) -> ShapePtr {
                                               ShapePtr made = build(on, edges);
                                               if (made && folded_out(on, edges, *made)) {
                                                 trace_end_planes("the rounding of the cleared body folds out");
                                                 return nullptr;
                                               }
                                               return made;
                                             })) {
      ShapePtr whole = detail::without_strips(*ended, input, given_contact);
      // (Concave edges whose fill runs on through the end wall:
      // filled_on_where_built, mitcad#5061.)
      return filled_on_where_built(input, owner, given_contact, feature + ":fillet(", whole ? whole : ended, build);
    }
    throw;
  }
  // A narrow face beside one closed convex edge whose far edges go on
  // tangentially into faces beyond, which the ball rolls over onto a face
  // further on (a ring's top between a hole's rounded rim and a groove,
  // mitcad#3106): the rounding between the edge's other face and that face,
  // the faces between taken away whole (rolled_past.hpp). Before the rings,
  // which round each circle on its own neighbours (the narrow face's plane
  // continued), and before the narrow face continued, whose plane would
  // hold the ball.
  if (ShapePtr rolled_on = rolled(input, contact)) {
    return rolled_on;
  }
  mark_try("rolled over a narrow face: none");
  // A rounding of whole circles that runs over a neighbouring face is built
  // as rings first, as before this path (`rings`, as or_rings builds them:
  // a hole's rim running onto a front edge's rounding, mitcad#1327).
  ShapePtr ringed;
  try {
    ringed = rings(*detail::working_copy(input));
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    ringed = nullptr;
  }
  if (ringed) {
    return ringed;
  }
  mark_try("rings: none");
  // The end of a shallow groove (a tube ending in a flat end cap) rounded
  // wider than the end cap is high: on the body with the end cap continued
  // to the whole disc and the floor to the whole tube, the rounding closed
  // round the circle, what it adds cut by the faces beyond (mitcad#2154).
  // The rounding's ends on the faces beyond, as over_narrow_faces builds
  // them, fail there (the kernel's corner at each end of the edge meets
  // the same edge twice).
  ShapePtr grooved;
  try {
    grooved = ends(*detail::working_copy(input));
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    grooved = nullptr;
  }
  if (grooved) {
    return grooved;
  }
  mark_try("groove ends: none");
  // (On the body with the narrow faces continued, a chain ending against a
  // plane that does not reach across the rounding is ended on it,
  // ended_on_end_planes.)
  const auto build_or_ended = [&](const Shape& on, const std::vector<int>& edges) -> ShapePtr {
    try {
      ShapePtr made = build(on, edges);
      if (made && folded_out(on, edges, *made)) {
        throw std::runtime_error("the fillet folds out of the body");
      }
      return made;
    } catch (const std::invalid_argument&) {
      throw;
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
      if (ShapePtr ended = ended_on_end_planes(on, edges, contact, feature + ":fillet(", build)) {
        return ended;
      }
      throw;
    }
  };
  // A narrow face whose far edges go on tangentially into convex faces
  // beyond (a step's riser running into a round face), or into faces
  // bending away from the material (a hole's round wall, mitcad#2419): the
  // ball takes it away and rolls on over the faces beyond
  // (over_tangent_far_edges, mitcad#2208). Continued along its own surface (over_narrow_faces), the
  // ball would keep to that surface, and the rounding, the space filled past
  // the far edge cut out again, would hang beside the face beyond as a
  // sheet: where the rounding over such a face cannot be built, it fails
  // in words, never that sheet.
  bool tangent_far_edges = false;
  if (ShapePtr rolled_far = over_tangent_far_edges(feature, input, owner, contact, build_or_ended, tangent_far_edges)) {
    return rolled_far;
  }
  mark_try("over tangent far edges: none");
  // A narrow face beside a convex edge whose far edge across it goes on
  // concavely into a face rising beyond (a ledge before a spike's foot):
  // the face beyond continued down to the edge's other face, the rounding
  // tangent to both (over_rising_far_edges, mitcad#2352). Continued along
  // its own surface, the ledge's plane would hold the ball, and the face
  // beyond grown down to meet the rounding would bury it.
  if (!tangent_far_edges) {
    if (ShapePtr risen = over_rising_far_edges(feature, input, owner, contact, build_or_ended)) {
      return risen;
    }
  }
  // Narrow strips bounded by the picked edges and a straight far edge from
  // which the face beyond rises without closing in on the edges' other
  // face below (a 0.2 wide ledge along a plate's top edge, a hinge's
  // knuckle rising from its far edge, mitcad#4196): the ball takes each
  // strip away whole and rolls on its far edge, the rounding a cylinder from
  // its contact on the other face to that edge (rolled_on_far_edges).
  // Continued along its own plane, the strip would run into the face beyond,
  // and its seconds go to the tries below, which all fail.
  if (!tangent_far_edges) {
    if (ShapePtr on_edge = on_far_edges(input)) {
      return on_edge;
    }
    mark_try("rising far edges and on far edges: none");
  }
  ShapePtr over;
  bool freeform = false;
  if (!tangent_far_edges) {
    try {
      over = over_narrow_faces(feature, "fillet", input, owner, contact, 1.0, build_or_ended, nullptr, false,
                               nullptr, &freeform);
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
      over = nullptr;
    }
    mark_try(over ? "over the narrow faces: built" : "over the narrow faces: none");
  }
  // A chain ending against a plane that does not reach across the rounding
  // there, with no narrow face continued: ended on that plane, the rounding
  // on the body without the material past it built as above
  // (ended_on_end_planes, GitHub #353).
  // (Not over a narrow face with tangent far edges: its build above ended
  // chains on such planes already.)
  if (!over && !tangent_far_edges) {
    over = ended_on_end_planes(input, owner, contact, feature + ":fillet(",
                               [&](const Shape& on, const std::vector<int>& edges) -> ShapePtr {
                                 try {
                                   ShapePtr made = build(on, edges);
                                   if (made && !folded_out(on, edges, *made)) {
                                     return made;
                                   }
                                   trace_end_planes(made ? "the rounding of the cleared body folds out"
                                                         : "the rounding of the cleared body gives nothing");
                                 } catch (const std::invalid_argument&) {
                                   throw;
                                 } catch (const Cancelled&) {
                                   throw;
                                 } catch (const std::exception& error) {
                                   trace_end_planes_text("the rounding of the cleared body itself fails",
                                                         error.what());
                                 } catch (...) {
                                   trace_end_planes("the rounding of the cleared body itself fails");
                                 }
                                 return over_narrow_faces(feature, "fillet", on, edges, contact, 1.0, build);
                               });
  }
  if (over) {
    ShapePtr whole = detail::without_strips(*over, input, contact);
    // (Concave edges whose fill runs on through the end wall:
    // filled_on_where_built, mitcad#5061.)
    return filled_on_where_built(input, owner, contact, feature + ":fillet(", whole ? whole : over, build);
  }
  // (A free-form B-spline face beside the edges, which cannot be continued
  // past its far edge: the words say so, mitcad#1849; where the face they
  // name is no such face, they say so of none, and of a face that narrows
  // to nothing where the chain goes on, that it does, mitcad#5873.)
  // (Of the same faces as narrow_face_where found, at their reach by place
  // where given, mitcad#5447: from its search, mitcad#6377.)
  if (freeform && !freeform_words.empty()) {
    where = freeform_words;
  }
  // (Never that its result is not a closed solid where the rounding takes
  // a narrow face away.)
  std::string text = where;
  try {
    throw;
  } catch (const OpenResult&) {
  } catch (const std::exception& error) {
    text = worded_failure(error.what(), where);
  }
  throw std::runtime_error(text);
}

// Whether the sets follow their own tangent chains (follow_own_chain), by
// set.
template <class Set>
std::vector<char> chain_follows(const std::vector<Set>& sets) {
  std::vector<char> follows;
  for (const Set& set : sets) {
    follows.push_back(follows_own_chain(set) ? 1 : 0);
  }
  return follows;
}

// The input's face a name of the result is or is a piece of: the name with
// its pieces' suffixes ("#k") taken off one by one until it is one of the
// input's names (`names`); empty where none is (a face the dressup made,
// "<feature>:chamfer(E{…#0})" among them).
std::string input_face_of(const std::string& name, const std::set<std::string>& names) {
  std::string base = name;
  for (;;) {
    if (names.count(base) != 0) {
      return base;
    }
    const std::size_t hash = base.rfind('#');
    if (hash == std::string::npos || hash + 1 == base.size() ||
        !std::all_of(base.begin() + static_cast<std::ptrdiff_t>(hash) + 1, base.end(),
                     [](char c) { return c >= '0' && c <= '9'; })) {
      return {};
    }
    base.erase(hash);
  }
}

// The plane of a planar face of `solid` with its normal out of it: the
// surface's normal, reversed where the face is reversed in the solid (as
// the solid's own shells hold it: the orientation of a face in a result's
// face list is not to be trusted for it). None where the face is not
// planar or not in the solid.
std::optional<gp_Pln> outward_plane(const TopoDS_Face& face, const TopoDS_Shape& solid) {
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  for (TopExp_Explorer ex(solid, TopAbs_FACE); ex.More(); ex.Next()) {
    if (!ex.Current().IsSame(face)) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    gp_Dir normal = plane.Position().XDirection().Crossed(plane.Position().YDirection());
    if (ex.Current().Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    return gp_Pln(plane.Location(), normal);
  }
  return std::nullopt;
}

// The half-space on one side of a plane: out of the solid its normal
// points out of (`out`), or into it.
TopoDS_Shape half_space(const gp_Pln& plane, bool out) {
  const gp_Pnt reference = plane.Location().Translated(gp_Vec(plane.Axis().Direction()) * (out ? 1.0 : -1.0));
  return BRepPrimAPI_MakeHalfSpace(BRepBuilderAPI_MakeFace(plane).Face(), reference).Solid();
}

// `shape` cut down to the half-spaces (a plane, and true for the side out
// of its solid); null where a boolean fails.
std::optional<TopoDS_Shape> clipped(TopoDS_Shape shape, const std::vector<std::pair<gp_Pln, bool>>& sides) {
  for (const auto& [plane, out] : sides) {
    BRepAlgoAPI_Common common(shape, half_space(plane, out));
    common.SetRunParallel(false);
    detail::build(common);
    if (!common.IsDone() || common.HasErrors()) {
      return std::nullopt;
    }
    shape = common.Shape();
  }
  return shape;
}

// One boolean of OCCT (fuse, cut or common) of two shapes, its history
// merged into `history`; none where it fails.
std::optional<TopoDS_Shape> boolean(BRepAlgoAPI_BooleanOperation&& operation, const TopoDS_Shape& argument,
                                    const TopoDS_Shape& tool, BRepTools_History* history,
                                    BOPAlgo_GlueEnum glue = BOPAlgo_GlueOff) {
  NCollection_List<TopoDS_Shape> arguments;
  NCollection_List<TopoDS_Shape> tools;
  arguments.Append(argument);
  tools.Append(tool);
  operation.SetArguments(arguments);
  operation.SetTools(tools);
  // (On all cores, as the model's booleans; the shapes left as they are.)
  operation.SetRunParallel(true);
  operation.SetNonDestructive(true);
  operation.SetGlue(glue);
  operation.SetToFillHistory(history != nullptr);
  detail::build(operation);
  if (!operation.IsDone() || operation.HasErrors()) {
    return std::nullopt;
  }
  if (history != nullptr) {
    history->Merge(operation.History());
  }
  return operation.Shape();
}

// The pieces of a cut face a chamfer of concave edges leaves where its
// chain turns round a corner rounded more tightly than it reaches
// (mitcad#1821), closed by mitring the bevels of the corner's two straight
// neighbours. There the kernel sweeps the bevel round the corner's arc on a
// cone whose contact on the cut face would run on a negative radius: the
// cone folds over through the arc's axis, leaving a groove between the two
// bevels down to the cut face (a flat piece of it at the bottom, 0.05 mm2
// on a nut's end chamfered 2.55 round an octagonal rim rounded 1, the cut
// face dented under it) and a sliver of the cut face past the point where
// the bevels' contact lines cross (0.003 mm2 there, 0.03 short of a bore).
// The folded face defeats the booleans and the defeaturing near it, so the
// whole corner is rebuilt: a zone round it (between two planes parallel to
// the walls' bisector, past the corner's dressup faces and the pieces on
// either side by a tenth of the reach, within their bounding box grown by
// as much) is cut out of the result and refilled with the input's
// material there and the two bevels as planes meeting at their mitre
// (under either bevel's plane, over the cut face, in front of both walls),
// less what lies under the cut face and over both bevels' planes past the
// crossing (the bevels continued down to the faces beyond, so that the
// sliver goes). The arc's wall shows down to the mitre (the cone stood a
// little higher at the wall: by r (1 - cos(a/2)) at the arc's middle, an
// arc of radius r turning by a). Pieces of a plane only, each beside two
// planar bevels named after edges of the input between the cut face and a
// planar wall. All corners in one set of booleans (their zones apart). A
// face the refill gives on the surface of a face of the result that it
// continues (a bevel's plane, a face beyond grown out over the cut face)
// takes that face's name; the input's faces in the zone keep theirs. The
// new body where it is one valid closed solid, each of its faces named,
// none of the pieces left, and its volume within the reach cubed per
// corner of `result`'s; null otherwise.
ShapePtr remnants_mitred(const Shape& result, const Shape& input, const std::vector<int>& pieces,
                         const std::vector<char>& made, const std::string& feature, double contact) {
  const detail::EdgeFaces edge_faces(result);
  const TopoDS_Shape& solid = result.occt();
  // The pieces by their pair of bevels, with the dressup's other faces
  // beside them (the corner's folded face).
  std::map<std::pair<int, int>, std::vector<int>> pairs;
  std::map<std::pair<int, int>, std::set<int>> corner_faces;
  for (const int f : pieces) {
    if (BRepAdaptor_Surface(result.face(f), false).GetType() != GeomAbs_Plane) {
      return nullptr;
    }
    std::vector<int> bevels;
    std::set<int> others;
    for (TopExp_Explorer ex(result.face(f), TopAbs_EDGE); ex.More(); ex.Next()) {
      const int e = result.edge_index(TopoDS::Edge(ex.Current()));
      if (e < 0) {
        continue;
      }
      for (const int g : edge_faces.at(e)) {
        if (g == f || made[static_cast<std::size_t>(g)] == 0) {
          continue;
        }
        if (BRepAdaptor_Surface(result.face(g), false).GetType() == GeomAbs_Plane) {
          if (std::find(bevels.begin(), bevels.end(), g) == bevels.end()) {
            bevels.push_back(g);
          }
        } else {
          others.insert(g);
        }
      }
    }
    if (bevels.size() != 2) {
      return nullptr;
    }
    const std::pair<int, int> key{std::min(bevels[0], bevels[1]), std::max(bevels[0], bevels[1])};
    pairs[key].push_back(f);
    corner_faces[key].insert(others.begin(), others.end());
  }
  BRepTools_History history;
  BRep_Builder builder;
  TopoDS_Compound zones;
  TopoDS_Compound fills;
  TopoDS_Compound slivers;
  builder.MakeCompound(zones);
  builder.MakeCompound(fills);
  builder.MakeCompound(slivers);
  bool any_sliver = false;
  std::vector<Bnd_Box> zone_boxes;
  for (const auto& [bevel_pair, place] : pairs) {
    // The bevels' planes; the walls' and the cut face's from the bevels'
    // edges in the input.
    std::optional<gp_Pln> cut;
    int cut_index = -1;
    std::vector<gp_Pln> bevel_planes;
    std::vector<gp_Pln> walls;
    const std::string piece = result.face_names(place.front()).front();
    for (const int bevel : {bevel_pair.first, bevel_pair.second}) {
      const std::optional<gp_Pln> plane = outward_plane(result.face(bevel), solid);
      const std::string edge = detail::own_edge(result.face_names(bevel).front(), feature, "chamfer");
      const std::vector<int> found = edge.empty() ? std::vector<int>() : input.find_edges(edge);
      if (!plane || found.size() != 1) {
        return nullptr;
      }
      bevel_planes.push_back(*plane);
      int wall = -1;
      int cut_face = -1;
      for (const int g : input.edge_faces(found.front())) {
        if (g < 0) {
          return nullptr;
        }
        const std::string& name = input.face_names(g).front();
        (piece.rfind(name + "#", 0) == 0 ? cut_face : wall) = g;
      }
      if (wall < 0 || cut_face < 0) {
        return nullptr;
      }
      const std::optional<gp_Pln> wall_plane = outward_plane(input.face(wall), input.occt());
      const std::optional<gp_Pln> cut_plane = outward_plane(input.face(cut_face), input.occt());
      if (!wall_plane || !cut_plane) {
        return nullptr;
      }
      walls.push_back(*wall_plane);
      cut = cut_plane;
      cut_index = cut_face;
    }
    // A chamfer of concave edges: each bevel faces away from the cut face
    // and from its wall; the walls not parallel.
    const gp_Dir& up = cut->Axis().Direction();
    const gp_Dir& wall_a = walls[0].Axis().Direction();
    const gp_Dir& wall_b = walls[1].Axis().Direction();
    for (std::size_t k = 0; k < 2; ++k) {
      const gp_Dir& n = bevel_planes[k].Axis().Direction();
      if (!(n.Dot(up) > 1.0e-3) || !(n.Dot(walls[k].Axis().Direction()) > 1.0e-3)) {
        return nullptr;
      }
    }
    if (wall_a.IsParallel(wall_b, 1.0e-3)) {
      return nullptr;
    }
    // The walls' bisector: through their line, its normal between theirs.
    const gp_Dir across(gp_Vec(wall_a) - gp_Vec(wall_b));
    const gp_Dir along = wall_a.Crossed(wall_b);
    // (A point on both walls' planes: rows of the walls' normals and the
    // line's direction.)
    gp_Mat rows(wall_a.XYZ(), wall_b.XYZ(), along.XYZ());
    rows.Transpose();
    const gp_XYZ rhs(wall_a.XYZ().Dot(walls[0].Location().XYZ()), wall_b.XYZ().Dot(walls[1].Location().XYZ()), 0.0);
    if (std::abs(rows.Determinant()) < 1.0e-9) {
      return nullptr;
    }
    const gp_Pnt on_both(rows.Inverted() * rhs);
    // The zone: past the corner's faces and the pieces on either side of the
    // bisector, within their bounding box grown by as much (not reaching
    // the faces beyond the corner's, a thin wall's outside).
    Bnd_Box box;
    double half = 0.0;
    std::vector<int> round = place;
    round.insert(round.end(), corner_faces[bevel_pair].begin(), corner_faces[bevel_pair].end());
    for (const int f : round) {
      BRepBndLib::Add(result.face(f), box);
      for (TopExp_Explorer ex(result.face(f), TopAbs_VERTEX); ex.More(); ex.Next()) {
        const gp_Pnt point = BRep_Tool::Pnt(TopoDS::Vertex(ex.Current()));
        half = std::max(half, std::abs(gp_Vec(on_both, point).Dot(gp_Vec(across))));
      }
      // (A curved face bulges between its vertices.)
      Bnd_Box face_box;
      BRepBndLib::Add(result.face(f), face_box);
      double x0, y0, z0, x1, y1, z1;
      face_box.Get(x0, y0, z0, x1, y1, z1);
      for (const double x : {x0, x1}) {
        for (const double y : {y0, y1}) {
          for (const double z : {z0, z1}) {
            half = std::max(half, std::abs(gp_Vec(on_both, gp_Pnt(x, y, z)).Dot(gp_Vec(across))));
          }
        }
      }
    }
    half += 0.1 * contact;
    box.Enlarge(0.1 * contact);
    double x0, y0, z0, x1, y1, z1;
    box.Get(x0, y0, z0, x1, y1, z1);
    const gp_Pln side_a(on_both.Translated(gp_Vec(across) * half), across);
    const gp_Pln side_b(on_both.Translated(gp_Vec(across) * -half), across.Reversed());
    const std::optional<TopoDS_Shape> zone =
        clipped(BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Shape(), {{side_a, false}, {side_b, false}});
    if (!zone) {
      return nullptr;
    }
    // The bevels as planes meeting at their mitre, over the cut face (not
    // over a bore through it, where the bevels end on the bore's wall).
    const std::optional<TopoDS_Shape> over_cut = boolean(
        BRepAlgoAPI_Common(), *zone,
        BRepPrimAPI_MakePrism(input.face(cut_index), gp_Vec(up) * (2.0 * contact)).Shape(), nullptr);
    if (!over_cut) {
      return nullptr;
    }
    std::optional<TopoDS_Shape> fill;
    for (std::size_t k = 0; k < 2; ++k) {
      const std::optional<TopoDS_Shape> under =
          clipped(*over_cut, {{*cut, true}, {walls[0], true}, {walls[1], true}, {bevel_planes[k], false}});
      if (!under) {
        return nullptr;
      }
      fill = fill ? boolean(BRepAlgoAPI_Fuse(), *fill, *under, nullptr) : under;
      if (!fill) {
        return nullptr;
      }
    }
    // (The zones apart: one boolean takes them all.)
    Bnd_Box zone_box;
    BRepBndLib::Add(*zone, zone_box);
    for (const Bnd_Box& other : zone_boxes) {
      if (!zone_box.IsOut(other)) {
        return nullptr;
      }
    }
    zone_boxes.push_back(zone_box);
    builder.Add(zones, *zone);
    builder.Add(fills, *fill);
    // Under each piece past the bevels' crossing (over both bevels): the
    // column under it over both bevels' planes, cut from the input's
    // material.
    for (const int f : place) {
      bool past = true;
      for (TopExp_Explorer ex(result.face(f), TopAbs_VERTEX); ex.More() && past; ex.Next()) {
        const gp_Pnt point = BRep_Tool::Pnt(TopoDS::Vertex(ex.Current()));
        for (const gp_Pln& plane : bevel_planes) {
          if (gp_Vec(plane.Location(), point).Dot(gp_Vec(plane.Axis().Direction())) < -Precision::Confusion()) {
            past = false;
          }
        }
      }
      if (!past) {
        continue;
      }
      const std::optional<TopoDS_Shape> below = clipped(
          BRepPrimAPI_MakePrism(result.face(f), gp_Vec(up) * -contact).Shape(),
          {{bevel_planes[0], true}, {bevel_planes[1], true}});
      if (!below) {
        return nullptr;
      }
      builder.Add(slivers, *below);
      any_sliver = true;
    }
  }
  // All corners at once (their zones apart): the input's material in the
  // zones less the slivers' columns, with the mitred bevels, in place of
  // the result's.
  std::optional<TopoDS_Shape> kept = boolean(BRepAlgoAPI_Common(), input.occt(), zones, &history);
  if (kept && any_sliver) {
    kept = boolean(BRepAlgoAPI_Cut(), *kept, slivers, &history);
  }
  const std::optional<TopoDS_Shape> refill = kept ? boolean(BRepAlgoAPI_Fuse(), *kept, fills, &history) : std::nullopt;
  const std::optional<TopoDS_Shape> rest = refill ? boolean(BRepAlgoAPI_Cut(), solid, zones, &history) : std::nullopt;
  // (Glued: the two touch only on the zones' faces.)
  const std::optional<TopoDS_Shape> joined =
      rest ? boolean(BRepAlgoAPI_Fuse(), *rest, *refill, &history, BOPAlgo_GlueShift) : std::nullopt;
  if (!joined) {
    return nullptr;
  }
  const TopoDS_Shape whole = *joined;
  int solids = 0;
  for (TopExp_Explorer ex(whole, TopAbs_SOLID); ex.More(); ex.Next()) {
    ++solids;
  }
  const double before = detail::volume_of(solid);
  if (solids != 1 || !closed_solids(whole) || !BRepCheck_Analyzer(whole, true, true).IsValid() ||
      std::abs(detail::volume_of(whole) - before) > contact * contact * contact * static_cast<double>(pairs.size())) {
    return nullptr;
  }
  detail::FaceNamer namer(whole);
  namer.carry(history, result);
  // A face the regions gave (a bevel continued as its plane, a face beyond
  // grown out over the cut face): the name of the face of `result` on its
  // surface that it continues (touches).
  std::set<std::string> taken;
  for (int f = 0; f < result.face_count(); ++f) {
    for (const std::string& name : result.face_names(f)) {
      taken.insert(name);
    }
  }
  for (TopExp_Explorer ex(whole, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face& face = TopoDS::Face(ex.Current());
    if (namer.named(face)) {
      continue;
    }
    for (int f = 0; f < result.face_count(); ++f) {
      if (result.face_names(f).empty() || !on_one_surface(result.face(f), face)) {
        continue;
      }
      BRepExtrema_DistShapeShape distance(face, result.face(f));
      if (!distance.IsDone() || distance.Value() > Precision::Confusion() * 10.0) {
        continue;
      }
      const std::string& name = result.face_names(f).front();
      int k = 0;
      std::string next;
      do {
        next = name + "#" + std::to_string(k++);
      } while (!taken.insert(next).second);
      namer.add(face, next);
      break;
    }
  }
  // The input's faces in the zone (a wall the cone covered).
  namer.carry(history, input);
  namer.carry_by_containment(input, Precision::Confusion() * 10.0);
  namer.finish();
  ShapePtr out = namer.shape();
  out->copy_notes(result);
  for (int f = 0; f < out->face_count(); ++f) {
    if (out->face_names(f).empty()) {
      return nullptr;
    }
  }
  // None of the pieces left: a point inside each now inside the solid or
  // out of it, not on its boundary.
  BRepClass3d_SolidClassifier classifier(whole);
  for (const int p : pieces) {
    gp_Pnt point;
    gp_Vec normal;
    if (!detail::inner_point(result.face(p), point, normal)) {
      return nullptr;
    }
    classifier.Perform(point, Precision::Confusion());
    if (classifier.State() == TopAbs_ON) {
      return nullptr;
    }
  }
  return detail::join_same_surfaces(out);
}

// The pieces of a face the dressup takes away that its result still has
// (mitcad#1821): a chamfer along a chain over a corner's rounding left, at
// each corner, a triangle of the old end face between the two neighbouring
// bevels' faces (0.05 mm2 and 0.003 mm2 on a bent nut's opening), too wide
// for the sliver removal of mitcad#1106 (a strip under 0.1 % of the size)
// and a piece of a large face rather than a face of its own. Such a piece:
// a face of the result that is a new piece of one of the input's faces
// (its name the input face's with a piece's suffix), between faces the
// dressup made (beside two or more of them, as the triangle between two
// neighbouring bevels is; a piece beside one only lies where the band ends
// against other faces, a rounding's end on an earlier rounding or chamfer,
// which the stored designs' own results keep: removing those cost a
// defeaturing of the whole body, 2 to 11 s each, and pushed a design's
// fillets past the import's time, mitcad#1819), smaller than the dressup's
// reach squared, and wholly within
// the band (its vertices and its edges' points all nearer the chain's
// edges, `chain` with the tangent chains the sets follow, than `contact`,
// how far the dressup reaches along its faces): nothing of the old surface
// stays there at the dressup's exact size. Within the band means up to its
// edge (to 1e-4 of the reach), and a sliver under 0.01 mm2 may reach past
// it by less than its own size (the square root of its area): at a corner
// rounded more tightly than the dressup reaches, the neighbouring bevels'
// contact lines cross on the band's edge and the kernel leaves pieces of
// the face bounded by them (mitcad#1821: a nut's end chamfered 2.55 inside
// an octagonal rim rounded 1, at each corner a piece of 0.05 mm2 on the
// band's edge and a sliver of 0.003 mm2 reaching 0.03 past it, which a
// strict test within the band let through silently). The pieces are
// removed by the geometry kernel's defeaturing, the faces round them
// extended to meet (the bevels' faces closing between them), where those
// faces are planes,
// cylinders, cones, spheres or tori and that gives one valid solid of
// nearly the same volume. Elsewhere (beside a blend's faces, which meet the
// faces they round and each other tangentially, so that extending them to
// meet ran for minutes and failed, mitcad#1858), or where the defeaturing
// fails: a chamfer's pieces at corners rounded more tightly than it reaches
// are closed by mitring its bevels there (remnants_mitred), and otherwise
// each place is closed by a patch tangent to the dressup's faces
// round it, those cut back a setback from it (patch_remnants,
// remnant_patch.hpp). Where neither gives one valid solid the result keeps
// the pieces with a warning that says so, the pieces as its places, and
// `left`, where given, is set. The result itself where there is no such
// piece.
ShapePtr without_remnants(const ShapePtr& result, const Shape& input, std::vector<int> chain,
                          const std::vector<char>& follows, double contact, const std::string& feature,
                          const char* role, bool* left = nullptr) {
  if (!result || !(contact > 0.0)) {
    return result;
  }
  try {
    OCC_CATCH_SIGNALS
    std::set<std::string> input_names;
    for (int f = 0; f < input.face_count(); ++f) {
      for (const std::string& name : input.face_names(f)) {
        input_names.insert(name);
      }
    }
    const int faces = result->face_count();
    std::vector<char> made(static_cast<std::size_t>(faces), 0);
    std::vector<int> candidates;
    for (int f = 0; f < faces; ++f) {
      const NameList& names = result->face_names(f);
      if (names.empty() || input_names.count(names.front()) != 0) {
        continue;
      }
      if (input_face_of(names.front(), input_names).empty()) {
        made[static_cast<std::size_t>(f)] = 1;
        continue;
      }
      GProp_GProps area;
      BRepGProp::SurfaceProperties(result->face(f), area);
      if (area.Mass() < contact * contact) {
        candidates.push_back(f);
      }
    }
    if (candidates.empty()) {
      return result;
    }
    try {
      OCC_CATCH_SIGNALS
      detail::follow_tangent_chains(input, chain, follows);
    } catch (const Standard_Failure&) {
    }
    BRep_Builder builder;
    TopoDS_Compound edges;
    builder.MakeCompound(edges);
    bool any_edge = false;
    for (int e = 0; e < input.edge_count() && e < static_cast<int>(chain.size()); ++e) {
      if (chain[static_cast<std::size_t>(e)] >= 0) {
        builder.Add(edges, input.edge(e));
        any_edge = true;
      }
    }
    if (!any_edge) {
      return result;
    }
    // Only pieces of the faces of the chain's edges, the faces the dressup
    // cuts: a face it runs onto beside them keeps its pieces (a hole's rim
    // rounded as a ring over a front edge's rounding, mitcad#1327).
    std::set<std::string> cut_faces;
    for (int e = 0; e < input.edge_count() && e < static_cast<int>(chain.size()); ++e) {
      if (chain[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      for (const int g : input.edge_faces(e)) {
        if (g >= 0) {
          for (const std::string& name : input.face_names(g)) {
            cut_faces.insert(name);
          }
        }
      }
    }
    candidates.erase(std::remove_if(candidates.begin(), candidates.end(),
                                    [&](int f) {
                                      return cut_faces.count(
                                                 input_face_of(result->face_names(f).front(), input_names)) == 0;
                                    }),
                     candidates.end());
    if (candidates.empty()) {
      return result;
    }
    const double sliver = 0.01;
    const detail::EdgeFaces edge_faces(*result);
    std::vector<int> remnants;
    for (const int f : candidates) {
      GProp_GProps area;
      BRepGProp::SurfaceProperties(result->face(f), area);
      const double within =
          contact * (1.0 + 1.0e-4) + (area.Mass() < sliver ? std::sqrt(std::max(area.Mass(), 0.0)) : 0.0);
      const auto near_chain = [&](const gp_Pnt& p) {
        BRepExtrema_DistShapeShape measured(BRepBuilderAPI_MakeVertex(p).Vertex(), edges);
        return measured.IsDone() && measured.Value() <= within;
      };
      std::set<int> made_beside;
      bool inside = true;
      for (TopExp_Explorer ex(result->face(f), TopAbs_EDGE); ex.More() && inside; ex.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(ex.Current());
        const int e = result->edge_index(edge);
        if (e >= 0) {
          for (const int g : edge_faces.at(e)) {
            if (g != f && made[static_cast<std::size_t>(g)] != 0) {
              made_beside.insert(g);
            }
          }
        }
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        const BRepAdaptor_Curve curve(edge);
        for (int k = 0; k <= 4 && inside; ++k) {
          inside = near_chain(curve.Value(curve.FirstParameter() +
                                          (curve.LastParameter() - curve.FirstParameter()) * k / 4.0));
        }
      }
      if (made_beside.size() >= 2 && inside) {
        remnants.push_back(f);
      }
    }
    if (remnants.empty()) {
      return result;
    }
    NCollection_List<TopoDS_Shape> pieces;
    for (const int f : remnants) {
      pieces.Append(result->face(f));
    }
    // The defeaturing extends the faces round the pieces to meet: tried only
    // where they are all planes, cylinders, cones, spheres or tori (a
    // chamfer's bevels and the faces it cuts, mitcad#1821's case). Beside a
    // blend's B-spline faces it ran for minutes and failed (a reported nut
    // design: two roundings of 5 with 3 and 6 pieces, 155.6 s and 84.0 s,
    // both left with their pieces, mitcad#1819): those places are closed by
    // patches instead (below, mitcad#1858).
    bool analytic = true;
    for (const int f : remnants) {
      for (TopExp_Explorer ex(result->face(f), TopAbs_EDGE); ex.More() && analytic; ex.Next()) {
        const int e = result->edge_index(TopoDS::Edge(ex.Current()));
        if (e < 0) {
          continue;
        }
        for (const int g : edge_faces.at(e)) {
          if (g == f || std::find(remnants.begin(), remnants.end(), g) != remnants.end()) {
            continue;
          }
          switch (BRepAdaptor_Surface(result->face(g), false).GetType()) {
          case GeomAbs_Plane:
          case GeomAbs_Cylinder:
          case GeomAbs_Cone:
          case GeomAbs_Sphere:
          case GeomAbs_Torus:
            break;
          default:
            analytic = false;
          }
        }
      }
    }
    BRepAlgoAPI_Defeaturing defeaturing;
    defeaturing.SetShape(result->occt());
    defeaturing.AddFacesToRemove(pieces);
    defeaturing.SetRunParallel(false);
    defeaturing.SetToFillHistory(true);
    bool removed = false;
    try {
      OCC_CATCH_SIGNALS
      if (analytic) {
        dump_defeaturing("remnants", result->occt(), pieces);
        detail::build(defeaturing);
        removed = defeaturing.IsDone() && !defeaturing.HasWarnings();
      }
    } catch (const Standard_Failure&) {
      removed = false;
    }
    if (removed) {
      const TopoDS_Shape whole = defeaturing.Shape();
      int solids = 0;
      for (TopExp_Explorer ex(whole, TopAbs_SOLID); ex.More(); ex.Next()) {
        ++solids;
      }
      const double before = detail::volume_of(result->occt());
      if (solids == 1 && closed_solids(whole) && BRepCheck_Analyzer(whole, true, true).IsValid() &&
          std::abs(detail::volume_of(whole) - before) <= 1.0e-4 * std::abs(before)) {
        detail::FaceNamer namer(whole);
        namer.carry(*defeaturing.History(), *result);
        namer.finish();
        ShapePtr out = namer.shape();
        out->copy_notes(*result);
        return out;
      }
    }
    // At a corner rounded more tightly than a chamfer reaches: the bevels
    // mitred.
    if (std::strcmp(role, "chamfer") == 0) {
      try {
        OCC_CATCH_SIGNALS
        if (ShapePtr mitred = remnants_mitred(*result, input, remnants, made, feature, contact)) {
          return mitred;
        }
      } catch (const Standard_Failure&) {
      }
    }
    // A patch at each place, tangent to the dressup's faces round it (cut
    // back a setback from it) and, for a fillet, to the faces it rounds:
    // the rounding closed where the kernel left the old face (mitcad#1858).
    if (ShapePtr patched = detail::patch_remnants(*result, input, remnants, made, feature, role, contact)) {
      return patched;
    }
    // (Kept, with a warning: never silently, mitcad#1821.)
    if (left != nullptr) {
      *left = true;
    }
    std::vector<Shape::NotePlace> places;
    for (const int f : remnants) {
      places.push_back(Shape::NotePlace::of(Shape::NotePlace::Kind::Face, result->face_names(f).front()));
    }
    const std::size_t count = remnants.size();
    result->add_note(std::string("the ") + role + " leaves " +
                         (count == 1 ? std::string("a small piece") : std::to_string(count) + " small pieces") +
                         " of a face it takes away, which could not be removed: check the result",
                     std::move(places));
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
  }
  return result;
}

// The body with the pieces of one surface joined (detail::join_surface_pieces)
// where the selected edges (`owner`, as select_edges gives it) run along
// them: a thread's flanks, root and crest, a face a turn on one screw
// surface each, as one face each over all the turns, as the bodies stored
// in files keep threads, so that a rounding along the thread walks one face
// (mitcad#343). Only where a B-spline surface is in pieces there; the faces
// away from the selected edges keep their pieces. The joined faces hold all
// their pieces' names, so the result's faces are named after them as
// before; `pieces` gets the faces joined (indices in `body`). The body
// itself where nothing is to be joined or it cannot be.
ShapePtr surface_pieces_joined(const Shape& body, const std::vector<int>& owner, std::vector<int>& pieces) {
  pieces.clear();
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  const auto on_one_surface = [](const TopoDS_Shape& a, const TopoDS_Shape& b) {
    TopLoc_Location la, lb;
    const occ::handle<Geom_Surface> sa = BRep_Tool::Surface(TopoDS::Face(a), la);
    const occ::handle<Geom_Surface> sb = BRep_Tool::Surface(TopoDS::Face(b), lb);
    return la.IsEqual(lb) && a.Orientation() == b.Orientation() && detail::same_surface(sa, sb);
  };
  std::vector<char> taken(static_cast<std::size_t>(body.face_count()), 0);
  std::vector<int> faces;
  bool split_spline = false;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (owner[static_cast<std::size_t>(e)] < 0 || !edge_faces.Contains(body.edge(e))) {
      continue;
    }
    for (const TopoDS_Shape& seed : edge_faces.FindFromKey(body.edge(e))) {
      const int s = body.face_index(seed);
      if (s < 0 || taken[static_cast<std::size_t>(s)] != 0 ||
          BRepAdaptor_Surface(TopoDS::Face(seed), false).GetType() == GeomAbs_Plane) {
        continue;
      }
      // The face's pieces: its neighbours on its surface, theirs, ...
      std::vector<int> group{s};
      taken[static_cast<std::size_t>(s)] = 1;
      for (std::size_t g = 0; g < group.size(); ++g) {
        for (TopExp_Explorer x(body.face(group[g]), TopAbs_EDGE); x.More(); x.Next()) {
          for (const TopoDS_Shape& neighbour : edge_faces.FindFromKey(x.Current())) {
            const int n = body.face_index(neighbour);
            if (n >= 0 && taken[static_cast<std::size_t>(n)] == 0 &&
                on_one_surface(neighbour, body.face(group[g]))) {
              taken[static_cast<std::size_t>(n)] = 1;
              group.push_back(n);
            }
          }
        }
      }
      // (Not where a piece is closed round its surface, a band about a
      // cylinder with its seam: joined with the pieces of a thread's crest
      // running on from it, it gave a face over more than the pieces.)
      const bool seamed = std::any_of(group.begin(), group.end(), [&](int g) {
        for (TopExp_Explorer x(body.face(g), TopAbs_EDGE); x.More(); x.Next()) {
          if (BRep_Tool::IsClosed(TopoDS::Edge(x.Current()), body.face(g))) {
            return true;
          }
        }
        return false;
      });
      if (group.size() > 1 && !seamed) {
        split_spline = split_spline ||
                       BRepAdaptor_Surface(body.face(s), false).GetType() == GeomAbs_BSplineSurface;
        faces.insert(faces.end(), group.begin(), group.end());
      }
    }
  }
  if (!split_spline) {
    return std::make_shared<Shape>(body);
  }
  ShapePtr joined;
  try {
    joined = detail::join_surface_pieces(body, faces);
  } catch (const Standard_Failure&) {
    joined = nullptr;
  }
  if (!joined) {
    return std::make_shared<Shape>(body);
  }
  pieces = faces;
  return joined;
}

// The dressup's result with the faces OCCT walked as B-splines where they
// are exactly analytic given their analytic surfaces (canonical.hpp,
// mitcad#328): a later rounding along them builds, as on the bodies the
// files store. The faces the kernel walked are taken within the walk's own
// tolerance (canonical_walked, mitcad#4834: a rounding along a circle a
// torus, a bevel of a circle a cone, as the files store them), on the
// outermost fillet's or chamfer's result alone (t_dressup_depth), not on
// the rolling ball a weighted fillet re-cuts (t_walked_kept); where that
// converts nothing more or is refused, the faces exact within 1e-7 alone.
ShapePtr canonical(const Shape& input, ShapePtr result) {
  if (result) {
    if (t_dressup_depth <= 1 && !t_walked_kept) {
      ShapePtr walked = detail::canonical_walked(input, *result);
      // (Marked in the try being timed, mitcad#4855: a fillet's "faces put
      // on their surfaces", mitcad#4916.)
      mark_try(walked ? "walked faces put on their surfaces" : "no walked face put on its surface");
      if (walked) {
        return walked;
      }
    }
    // (A face it is refused for keeps the kernel's surface, the others
    // are converted; mitcad#4927.)
    if (ShapePtr analytic = detail::canonical_dressup(input, *result, 1e-7, false, true)) {
      return analytic;
    }
  }
  return result;
}

// The outermost fillet's result built another way than through `canonical`
// above: by an inner fillet() on a body split or a selection changed (the
// edges split at their corners, where the body touches itself or where the
// rounding vanishes, chains ended, full rounds), or by a way that does not
// go through the kernel's dressup there (a groove's end balls, the rounding
// past a chain's end faces, the balls on strip rims). The inner fillet()
// leaves the faces the kernel walked as it walked them (t_dressup_depth),
// so they come out as B-splines where the files store a torus, cone or
// cylinder (mitcad#4927: a rounding piece beside its torus); here the
// outermost one puts them on their surfaces (canonical_walked) and joins the
// pieces now on one surface, as `canonical` and the fillet's join of faces
// do on its own way (without `join` where the caller joins them). Inner
// calls, the rolling ball a weighted fillet re-cuts (t_walked_kept) and
// other results are returned as they are.
ShapePtr walked_outermost(const Shape& input, ShapePtr result, bool join = true) {
  if (!result || t_dressup_depth != 1 || t_walked_kept) {
    return result;
  }
  ShapePtr walked;
  try {
    walked = detail::canonical_walked(input, *result);
  } catch (const Standard_Failure&) {
    walked = nullptr;
  }
  // (Marked in the try being timed, mitcad#4855.)
  mark_try(walked ? "walked faces put on their surfaces" : "no walked face put on its surface");
  if (!walked) {
    return result;
  }
  if (detail::chamfer_trace_on()) {
    detail::trace_line("walked faces of a fillet made another way put on their surfaces");
  }
  if (!join) {
    return walked;
  }
  ShapePtr joined = detail::join_same_surfaces(walked);
  return joined ? joined : walked;
}

// How far from its edges a rounding of the edges `owner` selects (a set
// per edge, -1 for none) touches its faces at most: r tan(a / 2), a the
// angle between the faces' normals (as over_cutouts takes it), r tan(a / 2)
// far beyond the radius where the faces meet at a sharp angle; at least the
// largest size (mitcad#1150).
double largest_contact(const Shape& input, const std::vector<FilletSet>& sets, const std::vector<int>& owner) {
  double contact = largest_size(sets);
  const detail::EdgeFaces edge_faces(input);
  const int edges = std::min(input.edge_count(), static_cast<int>(owner.size()));
  for (int e = 0; e < edges; ++e) {
    const int s = owner[static_cast<std::size_t>(e)];
    if (s < 0 || s >= static_cast<int>(sets.size())) {
      continue;
    }
    const std::vector<int> faces = edge_faces.at(e);
    if (faces.size() != 2) {
      continue;
    }
    try {
      OCC_CATCH_SIGNALS
      double largest_angle = 0.0;
      bool measured = false;
      for (const double t : {0.0, 0.5, 1.0}) {
        // A face whose normal is undefined at an end of the edge (a
        // subdivision surface's patch at a corner where other than four
        // patches meet, its derivatives parallel there) is measured a
        // little inside the edge, where the normal tends to its limit.
        for (const double at : {t, t + (0.5 - t) * 1.0e-3}) {
          try {
            largest_angle = std::max(
                largest_angle, detail::normal_angle(input.edge(e), input.face(faces[0]), input.face(faces[1]), at));
            measured = true;
            break;
          } catch (const std::runtime_error&) {
          }
        }
      }
      if (!measured) {
        continue;
      }
      // Faces folding back on each other: no finite contact.
      if (!(largest_angle < 2.0 * kHalfPi - 1.0e-3)) {
        continue;
      }
      const double radius = largest_radius(input, sets[static_cast<std::size_t>(s)], e);
      contact = std::max(contact, radius * std::tan(largest_angle / 2.0));
    } catch (const Standard_Failure&) {
    }
  }
  return contact;
}

// How far the rounding of a selected edge reaches along its faces at one
// place of the edge (mitcad#5447; detail::OverflowReachAt, for
// past_narrow_faces): r tan(a / 2), a the angle between the faces' normals
// at that place (measured a little inside the edge where a normal is
// undefined, as largest_contact does), r the set's largest radius on the
// edge, at least r. Unbounded where the faces fold back on each other or
// the angle cannot be measured: the caller's own reach (largest_contact)
// stands there. A rounding of 1 whose faces meet under 16 degrees at one
// spot of its chain reaches 6.9 along them at that spot only; largest_contact
// takes that for the whole selection.
detail::OverflowReachAt place_reach(const std::vector<FilletSet>& sets) {
  return [&sets](const Shape& body, int s, int e, int, double t) -> double {
    constexpr double unbounded = std::numeric_limits<double>::infinity();
    if (s < 0 || s >= static_cast<int>(sets.size()) || e < 0 || e >= body.edge_count()) {
      return unbounded;
    }
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1]) {
      return unbounded;
    }
    try {
      OCC_CATCH_SIGNALS
      const double radius = largest_radius(body, sets[static_cast<std::size_t>(s)], e);
      for (const double at : {t, t + (0.5 - t) * 1.0e-3}) {
        try {
          const double angle = detail::normal_angle(body.edge(e), body.face(faces[0]), body.face(faces[1]), at);
          if (!(angle < 2.0 * kHalfPi - 1.0e-3)) {
            return unbounded;
          }
          return std::max(radius, radius * std::tan(angle / 2.0));
        } catch (const std::runtime_error&) {
        }
      }
    } catch (const Standard_Failure&) {
    }
    return unbounded;
  };
}

std::string millimetres(double value) {
  char text[32];
  std::snprintf(text, sizeof text, "%.3g", value);
  return text;
}

// The narrowest place of face `face` between its straight edges `a` and
// `b`, which are not parallel and share no vertex: of nine points along the
// stretch where they run beside each other (a's points whose feet on b fall
// within b), the one nearest to b, the face lying between them there. The
// width is the straight distance across: on a cylinder or a cone it is
// shorter than the way over the surface by less than a thousandth where
// the edges are within 10 degrees of each other about the axis. None where
// they share a vertex (a corner of the face, where roundings meet as usual)
// or do not run beside each other.
struct Narrowest {
  double width = 0.0;
};
std::optional<Narrowest> narrowest_between(const Shape& body, const TopoDS_Face& face, int a, int b) {
  const TopoDS_Edge& ea = body.edge(a);
  const TopoDS_Edge& eb = body.edge(b);
  TopoDS_Vertex a0, a1, b0, b1;
  TopExp::Vertices(ea, a0, a1);
  TopExp::Vertices(eb, b0, b1);
  if (a0.IsSame(b0) || a0.IsSame(b1) || a1.IsSame(b0) || a1.IsSame(b1)) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve ca(ea);
  const BRepAdaptor_Curve cb(eb);
  const gp_Pnt b_start = cb.Value(cb.FirstParameter());
  const gp_Pnt b_end = cb.Value(cb.LastParameter());
  const double b_length = b_start.Distance(b_end);
  if (!(b_length > Precision::Confusion())) {
    return std::nullopt;
  }
  const gp_Vec b_along(b_start, b_end);
  std::optional<Narrowest> found;
  constexpr int kSamples = 9;
  for (int k = 0; k < kSamples; ++k) {
    // (Just inside the ends: at an end the point between them lies on the
    // face's boundary.)
    const double t = 0.001 + 0.998 * k / (kSamples - 1);
    const gp_Pnt on_a = ca.Value(ca.FirstParameter() + t * (ca.LastParameter() - ca.FirstParameter()));
    const double along = gp_Vec(b_start, on_a).Dot(b_along) / (b_length * b_length);
    if (along < 0.0 || along > 1.0) {
      continue;
    }
    const gp_Pnt on_b = b_start.Translated(b_along * along);
    const double width = on_a.Distance(on_b);
    if (!(width > Precision::Confusion()) || (found && width >= found->width)) {
      continue;
    }
    const gp_Pnt between((on_a.XYZ() + on_b.XYZ()) * 0.5);
    if (BRepClass_FaceClassifier(face, between, Precision::Confusion()).State() != TopAbs_IN) {
      continue;
    }
    found = Narrowest{width};
  }
  return found;
}

// Why a fillet that the geometry kernel cannot build fails, where a planar
// face lies between two selected straight edges parallel to each other
// whose roundings together reach farther across it than it is wide
// (mitcad#1482): a slab's eave 1.5 wide, rounded along both its edges, the
// one at its acute tip touching it 1.73 r from the edge and the other
// 0.58 r. The two roundings would meet beyond each other's contact and the
// face vanish under them; the kernel joins such roundings only in some
// cases (port patch 0016: the rims of a plate thinner than the roundings,
// both convex or both concave, with the corners at their ends and the face
// consumed between them since 1640 to 1642, mitcad#1499), and elsewhere,
// where the face vanishes, the corners at its ends have no face to end the
// roundings on (a slab's eave, mitcad#1500). Each rounding
// touches its faces r tan(a / 2) from its edge, a the angle between the
// faces' normals (as largest_contact takes it), r its largest radius. The
// text names the face where the roundings overlap most for its width, the
// two edges, how far each reaches and the face's width there, and how many
// more faces are like it; empty where no face is (or the body cannot be
// measured). Asymmetric sets, whose distances are not radii, are left
// out; so are curved edges, and curved faces but for cylinders and cones
// between straight edges that close in on each other (narrowest_between,
// mitcad#2038). The text ends with the largest radius that fits both
// (mitcad#5276): the radii scaled alike until the two contacts meet across
// the face, each the same where both edges' radii are.
struct NarrowFaceWords {
  std::string plain;
  std::string named;
  std::vector<ErrorPlace> places;
};

std::optional<NarrowFaceWords> narrow_face_words(const Shape& body, const std::vector<FilletSet>& sets,
                                                 const std::vector<int>& owner) {
  try {
    OCC_CATCH_SIGNALS
    const detail::EdgeFaces edge_faces(body);
    const int edges = std::min(body.edge_count(), static_cast<int>(owner.size()));
    // How far from each selected edge its rounding touches its faces; -1
    // for the edges not measured. And its largest radius.
    std::vector<double> contact(static_cast<std::size_t>(body.edge_count()), -1.0);
    std::vector<double> largest(static_cast<std::size_t>(body.edge_count()), 0.0);
    for (int e = 0; e < edges; ++e) {
      const int s = owner[static_cast<std::size_t>(e)];
      if (s < 0 || s >= static_cast<int>(sets.size()) ||
          sets[static_cast<std::size_t>(s)].size == FilletSize::Asymmetric) {
        continue;
      }
      const std::vector<int> faces = edge_faces.at(e);
      if (faces.size() != 2 || faces[0] == faces[1]) {
        continue;
      }
      try {
        OCC_CATCH_SIGNALS
        const double angle = detail::normal_angle(body.edge(e), body.face(faces[0]), body.face(faces[1]));
        if (angle > 1.0e-3 && angle < 2.0 * kHalfPi - 1.0e-3) {
          largest[static_cast<std::size_t>(e)] = largest_radius(body, sets[static_cast<std::size_t>(s)], e);
          contact[static_cast<std::size_t>(e)] = largest[static_cast<std::size_t>(e)] * std::tan(angle / 2.0);
        }
      } catch (const Standard_Failure&) {
      } catch (const std::exception&) {
        // (A chord length set whose angle varies along the edge.)
      }
    }
    struct Line {
      int edge = -1;
      gp_Pnt start;
      gp_Dir direction;
      double length = 0.0;
    };
    struct Found {
      int face = -1;
      int a = -1;
      int b = -1;
      double width = 0.0;
      double ratio = 1.0;
    } worst;
    int faces_found = 0;
    for (int f = 0; f < body.face_count(); ++f) {
      const TopoDS_Face& face = body.face(f);
      const GeomAbs_SurfaceType surface = BRepAdaptor_Surface(face, false).GetType();
      if (surface != GeomAbs_Plane && surface != GeomAbs_Cone && surface != GeomAbs_Cylinder) {
        continue;
      }
      std::vector<Line> lines;
      for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
        const int e = body.edge_index(edge);
        if (e < 0 || contact[static_cast<std::size_t>(e)] < 0.0 ||
            std::any_of(lines.begin(), lines.end(), [e](const Line& l) { return l.edge == e; })) {
          continue;
        }
        const BRepAdaptor_Curve curve(edge);
        if (curve.GetType() != GeomAbs_Line) {
          continue;
        }
        const gp_Pnt p0 = curve.Value(curve.FirstParameter());
        const gp_Pnt p1 = curve.Value(curve.LastParameter());
        const double length = p0.Distance(p1);
        if (length > Precision::Confusion()) {
          lines.push_back({e, p0, gp_Dir(gp_Vec(p0, p1)), length});
        }
      }
      bool counted = false;
      for (std::size_t i = 0; i < lines.size(); ++i) {
        for (std::size_t j = i + 1; j < lines.size(); ++j) {
          const Line& a = lines[i];
          const Line& b = lines[j];
          const double reach =
              contact[static_cast<std::size_t>(a.edge)] + contact[static_cast<std::size_t>(b.edge)];
          if (!a.direction.IsParallel(b.direction, 1.0e-6)) {
            // Two straight edges that close in on each other across the
            // face without meeting (a rib's side, a cone, between its start
            // and end faces a few degrees apart, mitcad#2038): the width at
            // the narrowest of nine points along their common stretch.
            const std::optional<Narrowest> narrowest = narrowest_between(body, face, a.edge, b.edge);
            if (!narrowest || !(reach > narrowest->width * (1.0 + 1.0e-6))) {
              continue;
            }
            if (!counted) {
              counted = true;
              ++faces_found;
            }
            if (reach / narrowest->width > worst.ratio) {
              worst = {f, a.edge, b.edge, narrowest->width, reach / narrowest->width};
            }
            continue;
          }
          if (surface != GeomAbs_Plane) {
            continue;
          }
          // Where the two run beside each other, along a.
          const gp_Vec along(a.direction);
          double t0 = gp_Vec(a.start, b.start).Dot(along);
          double t1 = t0 + b.length * (a.direction.IsOpposite(b.direction, 1.0e-6) ? -1.0 : 1.0);
          if (t0 > t1) {
            std::swap(t0, t1);
          }
          const double from = std::max(0.0, t0);
          const double to = std::min(a.length, t1);
          if (!(to - from > Precision::Confusion())) {
            continue;
          }
          // The width across the face between them, at the middle of that
          // stretch, the face lying between them there.
          const gp_Pnt on_a = a.start.Translated(along * (0.5 * (from + to)));
          const gp_Vec to_b(a.start, b.start);
          const gp_Pnt on_b = on_a.Translated(to_b - along * to_b.Dot(along));
          const double width = on_a.Distance(on_b);
          if (!(width > Precision::Confusion()) || !(reach > width * (1.0 + 1.0e-6))) {
            continue;
          }
          const gp_Pnt between((on_a.XYZ() + on_b.XYZ()) * 0.5);
          if (BRepClass_FaceClassifier(face, between, Precision::Confusion()).State() != TopAbs_IN) {
            continue;
          }
          if (!counted) {
            counted = true;
            ++faces_found;
          }
          if (reach / width > worst.ratio) {
            worst = {f, a.edge, b.edge, width, reach / width};
          }
        }
      }
    }
    if (worst.face < 0) {
      return std::nullopt;
    }
    const NameList& names = body.face_names(worst.face);
    const std::string face = names.empty() ? std::string("an unnamed face") : "face " + names.front();
    std::string more;
    if (faces_found > 1) {
      more = " (and " + std::to_string(faces_found - 1) + (faces_found == 2 ? " more face" : " more faces") +
             " like it)";
    }
    // (The edges as one list of names, which a notice reads as "the edges"
    // with their places.)
    const std::string& a = body.edge_name(worst.a);
    const std::string& b = body.edge_name(worst.b);
    const std::string edges_named = !a.empty() && !b.empty()
                                        ? "the edges " + a + " and " + b
                                        : describe_edge(body, worst.a) + " and " + describe_edge(body, worst.b);
    // The largest radius that fits both (mitcad#5276): both radii scaled
    // alike until the contacts meet across the face.
    const double reach_a = contact[static_cast<std::size_t>(worst.a)];
    const double reach_b = contact[static_cast<std::size_t>(worst.b)];
    const double radius_a = largest[static_cast<std::size_t>(worst.a)];
    const double radius_b = largest[static_cast<std::size_t>(worst.b)];
    std::string fits;
    if (reach_a + reach_b > 0.0 && radius_a > 0.0 && radius_b > 0.0) {
      const double scale = worst.width / (reach_a + reach_b);
      fits = std::abs(radius_a - radius_b) <= 1.0e-9 * std::max(radius_a, radius_b)
                 ? "; the largest radius that fits both is " + millimetres(radius_a * scale) + " mm"
                 : "; they fit with radii up to " + millimetres(radius_a * scale) + " and " +
                       millimetres(radius_b * scale) + " mm";
    }
    // In plain words for the person, the edges and the face painted; the
    // names for agents (mitcad#1612).
    const auto said = [&](const std::string& roundings, const std::string& into) {
      return "the roundings of " + roundings + " reach " + millimetres(reach_a) + " and " + millimetres(reach_b) +
             " mm into " + into + " between them, which is only " + millimetres(worst.width) +
             " mm wide there: the face would vanish under them" + more + fits;
    };
    std::vector<ErrorPlace> places{edge_place(a), edge_place(b)};
    if (!names.empty()) {
      places.push_back(face_place(names.front()));
    }
    return NarrowFaceWords{said("two edges", "the face"), said(edges_named, face), places};
  } catch (const Standard_Failure&) {
  } catch (const std::exception&) {
  }
  return std::nullopt;
}

std::string narrow_face_cause(const Shape& body, const std::vector<FilletSet>& sets, const std::vector<int>& owner) {
  const std::optional<NarrowFaceWords> words = narrow_face_words(body, sets, owner);
  return words ? placed_error(words->plain, words->named, words->places) : std::string();
}

// The angle between two faces' normals above which an edge between them
// is a crease (mitcad#5310): a rounding meets its faces tangentially, well
// within it.
constexpr double kLeftCreaseAngle = 1.0e-2;

// The result's edges looked for by where they lie (crease_through), found
// once per check: each edge's box and the faces at each edge.
class ResultEdges {
public:
  explicit ResultEdges(const Shape& result) : m_result(result) {}

  const Shape& shape() const { return m_result; }

  const Bnd_Box& box(int k) {
    if (m_boxes.empty()) {
      m_boxes.resize(static_cast<std::size_t>(m_result.edge_count()));
      for (int i = 0; i < m_result.edge_count(); ++i) {
        Bnd_Box& b = m_boxes[static_cast<std::size_t>(i)];
        try {
          OCC_CATCH_SIGNALS
          BRepBndLib::Add(m_result.edge(i), b);
          b.Enlarge(1.0e-3);
        } catch (const Standard_Failure&) {
          b.SetWhole();
        }
      }
    }
    return m_boxes[static_cast<std::size_t>(k)];
  }

  std::vector<int> faces(int k) {
    if (!m_faces) {
      m_faces.emplace(m_result);
    }
    return m_faces->at(k);
  }

private:
  const Shape& m_result;
  std::vector<Bnd_Box> m_boxes;
  std::optional<detail::EdgeFaces> m_faces;
};

// Whether the fillet's result has a crease through `middle`, the middle of
// a selected edge, running along it (`along`, its tangent there) within
// `tolerance` (mitcad#5310): an edge of the result through that point in
// that direction whose two faces meet there at an angle. A rounding that
// rolls on the selected edge (a roof slab's eave: the tip's rounding rolls
// on the obtuse edge, whose own rounding the geometry kernel then drops,
// port patch 1650) leaves the edge where it was, between faces of other
// names, sharp all the same. Not an edge of the selected edge's own name
// (`named`): a piece of it the rounding leaves on purpose, a rounding that
// ends part way along it (a thread's crest rounded down to a run-out), is
// left to the check by name.
bool crease_through(ResultEdges& edges, const std::vector<int>& named, const gp_Pnt& middle, const gp_Vec& along,
                    double tolerance) {
  // Along the edge either way, within 3 degrees.
  constexpr double kAlong = 0.05;
  const Shape& result = edges.shape();
  for (int k = 0; k < result.edge_count(); ++k) {
    const TopoDS_Edge& edge = result.edge(k);
    if (BRep_Tool::Degenerated(edge) || std::find(named.begin(), named.end(), k) != named.end() ||
        edges.box(k).IsOut(middle)) {
      continue;
    }
    try {
      OCC_CATCH_SIGNALS
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
      if (curve.IsNull() || !(last - first > Precision::PConfusion())) {
        continue;
      }
      // The nearest point of the edge: a foot of the middle on it, or an end.
      double nearest = first;
      double distance = middle.Distance(curve->Value(first));
      if (middle.Distance(curve->Value(last)) < distance) {
        nearest = last;
        distance = middle.Distance(curve->Value(last));
      }
      GeomAPI_ProjectPointOnCurve foot(middle, curve, first, last);
      if (foot.NbPoints() > 0 && foot.LowerDistance() < distance) {
        nearest = foot.LowerDistanceParameter();
        distance = foot.LowerDistance();
      }
      if (distance > tolerance + BRep_Tool::Tolerance(edge)) {
        continue;
      }
      gp_Pnt point;
      gp_Vec d;
      curve->D1(nearest, point, d);
      if (d.Magnitude() <= gp::Resolution()) {
        continue;
      }
      const double turn = d.Angle(along);
      if (turn > kAlong && turn < 2.0 * kHalfPi - kAlong) {
        continue;
      }
      const std::vector<int> faces = edges.faces(k);
      if (faces.size() != 2 || faces[0] == faces[1]) {
        continue;
      }
      const double t = std::clamp((nearest - first) / (last - first), 0.0, 1.0);
      if (detail::normal_angle(edge, result.face(faces[0]), result.face(faces[1]), t) > kLeftCreaseAngle) {
        return true;
      }
    } catch (const Standard_Failure&) {
    } catch (const Cancelled&) {
      throw;
    } catch (const std::runtime_error&) {
      // (An edge with no curve on a face: normal_on_edge.)
    }
  }
  return false;
}

// The outward unit normal of `face` at its point nearest `point`, none
// where it has none there.
std::optional<gp_Dir> outward_normal_near(const TopoDS_Face& face, const gp_Pnt& point) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return std::nullopt;
  }
  GeomAPI_ProjectPointOnSurf on(point, surface);
  if (on.NbPoints() == 0) {
    return std::nullopt;
  }
  double u = 0.0;
  double v = 0.0;
  on.LowerDistanceParameters(u, v);
  gp_Pnt at;
  gp_Vec du;
  gp_Vec dv;
  surface->D1(u, v, at, du, dv);
  const gp_Vec normal = du.Crossed(dv);
  if (normal.Magnitude() < 1.0e-12) {
    return std::nullopt;
  }
  const gp_Dir outward(normal);
  return face.Orientation() == TopAbs_REVERSED ? outward.Reversed() : outward;
}

// The selected edges of `given` (owner: each edge's set, -1 for none) that
// the fillet's `result` still has whole and sharp between the two faces
// they lay between (mitcad#5276: a rounding dropped, its edge left as it
// was): edges of the result of the selected edge's name through five
// points along all of it. Not an edge whose two sides are one face (a
// seam, or two pieces of one face, E{X|X}) nor one whose faces meet
// smoothly at its middle (nothing to round there), and not an edge the
// rounding leaves in part (a rounding that runs out along it). Or left
// sharp where it was between faces of other names (mitcad#5310): a crease
// of the result along it through the points a quarter, a half and three
// quarters along it (crease_through), where a rounding rolls on it; those
// also in `creased` where given.
std::vector<int> selected_edges_left_sharp(const Shape& given, const std::vector<int>& owner, const Shape& result,
                                           std::vector<int>* creased = nullptr) {
  std::vector<int> sharp;
  ResultEdges result_edges(result);
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(given.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  for (int e = 0; e < given.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    const std::string& name = given.edge_name(e);
    const TopoDS_Edge& selected = given.edge(e);
    if (owner[static_cast<std::size_t>(e)] < 0 || name.empty() || BRep_Tool::Degenerated(selected) ||
        !faces_of.Contains(selected)) {
      continue;
    }
    // Its two faces: two faces of two names.
    std::vector<TopoDS_Face> sides;
    for (const TopoDS_Shape& face : faces_of.FindFromKey(selected)) {
      if (std::none_of(sides.begin(), sides.end(), [&](const TopoDS_Face& f) { return f.IsSame(face); })) {
        sides.push_back(TopoDS::Face(face));
      }
    }
    if (sides.size() != 2 || BRep_Tool::IsClosed(selected, sides[0]) || BRep_Tool::IsClosed(selected, sides[1])) {
      continue;
    }
    const int f0 = given.face_index(sides[0]);
    const int f1 = given.face_index(sides[1]);
    if (f0 < 0 || f1 < 0 || given.face_names(f0).empty() || given.face_names(f1).empty() ||
        given.face_names(f0).front() == given.face_names(f1).front()) {
      continue;
    }
    try {
      OCC_CATCH_SIGNALS
      const BRepAdaptor_Curve curve(selected);
      const double first = curve.FirstParameter();
      const double span = curve.LastParameter() - first;
      // (Faces meeting smoothly at its middle: within 0.01 rad.)
      const gp_Pnt middle = curve.Value(first + 0.5 * span);
      const std::optional<gp_Dir> n0 = outward_normal_near(sides[0], middle);
      const std::optional<gp_Dir> n1 = outward_normal_near(sides[1], middle);
      if (!n0 || !n1 || n0->Angle(*n1) < kLeftCreaseAngle) {
        continue;
      }
      const double tolerance = 1.0e-4 + BRep_Tool::Tolerance(selected);
      // Edges of its name through five points along all of it (mitcad#5276).
      const std::vector<int> kept = result.matching_edges(name);
      bool whole = !kept.empty();
      for (const double at : {0.05, 0.25, 0.5, 0.75, 0.95}) {
        if (!whole) {
          break;
        }
        const TopoDS_Vertex point = BRepBuilderAPI_MakeVertex(curve.Value(first + at * span)).Vertex();
        bool on = false;
        for (const int k : kept) {
          const TopoDS_Edge& edge = result.edge(k);
          if (BRep_Tool::Degenerated(edge)) {
            continue;
          }
          BRepExtrema_DistShapeShape distance(point, edge);
          if (distance.IsDone() && distance.NbSolution() > 0 &&
              distance.Value() <= tolerance + BRep_Tool::Tolerance(edge)) {
            on = true;
            break;
          }
        }
        whole = on;
      }
      // Or a crease of the result along it through its three inner points,
      // an edge of another name (mitcad#5310; its ends may lie in the
      // corners of roundings of the edges at its ends).
      if (!whole) {
        bool crease = true;
        for (const double at : {0.25, 0.5, 0.75}) {
          gp_Pnt point;
          gp_Vec along;
          curve.D1(first + at * span, point, along);
          if (along.Magnitude() <= gp::Resolution() || !crease_through(result_edges, kept, point, along, tolerance)) {
            crease = false;
            break;
          }
        }
        if (crease && creased) {
          creased->push_back(e);
        }
        whole = crease;
      }
      if (whole) {
        sharp.push_back(e);
      }
    } catch (const Standard_Failure&) {
    } catch (const Cancelled&) {
      throw;
    }
  }
  return sharp;
}

// Set while a detail::LeftSharpUncheckedScope lives on this thread: the
// fillet returns its result unchecked for selected edges left sharp, for
// the tests of what the geometry kernel builds where the fillet refuses it
// (mitcad#5310).
thread_local bool t_left_sharp_unchecked = false;
// The distinct faces an edge lies on.
std::vector<TopoDS_Face> faces_of_edge(
    const TopoDS_Edge& edge,
    const NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>& faces_of) {
  std::vector<TopoDS_Face> faces;
  if (!faces_of.Contains(edge)) {
    return faces;
  }
  for (const TopoDS_Shape& face : faces_of.FindFromKey(edge)) {
    if (std::none_of(faces.begin(), faces.end(), [&](const TopoDS_Face& f) { return f.IsSame(face); })) {
      faces.push_back(TopoDS::Face(face));
    }
  }
  return faces;
}

// Whether the selected edge `e` of `given` is a rim of a strip of the
// mitcad#5276 kind: a plane face between it and another selected straight
// edge along it, the faces beyond the two edges planes facing opposite
// ways, each meeting the strip at the same angle (a plate's side, a slot's
// floor). Not an eave whose edges meet it at different angles, unless
// `any_angles` (mitcad#5310: an eave between a roof slab's parallel top
// and underside), nor a curved edge (a thread's crest).
bool rim_of_parallel_strip(
    const Shape& given, int e, const std::vector<int>& owner,
    const NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>& faces_of,
    bool any_angles = false) {
  constexpr double kAngular = 1.0e-4;
  const TopoDS_Edge& edge = given.edge(e);
  const std::vector<TopoDS_Face> sides = faces_of_edge(edge, faces_of);
  if (sides.size() != 2) {
    return false;
  }
  const BRepAdaptor_Curve curve(edge);
  if (curve.GetType() != GeomAbs_Line) {
    return false;
  }
  const gp_Dir along = curve.Line().Direction();
  const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
  const auto plane = [](const TopoDS_Face& face) {
    return BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Plane;
  };
  for (std::size_t k = 0; k < 2; ++k) {
    const TopoDS_Face& strip = sides[k];
    const TopoDS_Face& beyond = sides[1 - k];
    if (!plane(strip) || !plane(beyond)) {
      continue;
    }
    const std::optional<gp_Dir> n_strip = outward_normal_near(strip, middle);
    const std::optional<gp_Dir> n_beyond = outward_normal_near(beyond, middle);
    if (!n_strip || !n_beyond) {
      continue;
    }
    for (TopExp_Explorer x(strip, TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge& other = TopoDS::Edge(x.Current());
      if (other.IsSame(edge)) {
        continue;
      }
      const int o = given.edge_index(other);
      if (o < 0 || o >= static_cast<int>(owner.size()) || owner[static_cast<std::size_t>(o)] < 0) {
        continue;
      }
      const BRepAdaptor_Curve other_curve(other);
      if (other_curve.GetType() != GeomAbs_Line || !other_curve.Line().Direction().IsParallel(along, kAngular)) {
        continue;
      }
      const std::vector<TopoDS_Face> other_sides = faces_of_edge(other, faces_of);
      if (other_sides.size() != 2 || (!other_sides[0].IsSame(strip) && !other_sides[1].IsSame(strip))) {
        continue;
      }
      const TopoDS_Face& other_beyond = other_sides[0].IsSame(strip) ? other_sides[1] : other_sides[0];
      if (!plane(other_beyond)) {
        continue;
      }
      const gp_Pnt other_middle =
          other_curve.Value(0.5 * (other_curve.FirstParameter() + other_curve.LastParameter()));
      const std::optional<gp_Dir> n_other = outward_normal_near(other_beyond, other_middle);
      if (n_other && n_beyond->IsOpposite(*n_other, kAngular) &&
          (any_angles || std::abs(n_strip->Angle(*n_beyond) - n_strip->Angle(*n_other)) < kAngular)) {
        return true;
      }
    }
  }
  return false;
}

// A fillet whose result still has selected edges sharp between their two
// faces (selected_edges_left_sharp, mitcad#5276) fails rather than leaving
// them so without a word, where the roundings of two selected edges reach
// across a face too narrow for them (narrow_face_words finds one) and the
// edge left sharp is a rim of a strip between parallel faces
// (rim_of_parallel_strip, at any angles to the strip, mitcad#5310): with
// that face and the largest radius that fits
// both; the edges left sharp painted and named for agents. Otherwise it is
// not refused: a rounding that runs out on its own (a thread's crest cut by
// its run-out) leaves the rest of its edge as the geometry gives it. An
// edge left as a crease between faces of other names, where another
// rounding rolls on it (an eave's obtuse edge, port patches 1650 and 1658,
// mitcad#5310), is refused too.
void refuse_edges_left_sharp(const Shape& given, const std::vector<FilletSet>& sets, const Shape& result) {
  std::vector<int> owner;
  try {
    owner = select_edges(given, sets);
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return;
  }
  std::vector<int> creased;
  std::vector<int> sharp = selected_edges_left_sharp(given, owner, result, &creased);
  if (sharp.empty()) {
    return;
  }
  // Only the rims of strips between parallel faces (rim_of_parallel_strip),
  // whatever angles their edges make with the strip (an eave's obtuse edge,
  // whole where 1658 rides within a fiftieth of its radius of it), and
  // edges left as a crease between faces of other names, where another
  // rounding rolls on them (the same edge where 1650 drops its rounding;
  // mitcad#5310).
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(given.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  sharp.erase(std::remove_if(sharp.begin(), sharp.end(),
                             [&](int e) {
                               if (std::find(creased.begin(), creased.end(), e) != creased.end()) {
                                 return false;
                               }
                               try {
                                 OCC_CATCH_SIGNALS
                                 return !rim_of_parallel_strip(given, e, owner, faces_of, true);
                               } catch (const Standard_Failure&) {
                                 return true;
                               }
                             }),
              sharp.end());
  if (sharp.empty()) {
    return;
  }
  std::string names;
  std::vector<ErrorPlace> places;
  for (const int e : sharp) {
    names += (names.empty() ? "" : ", ") + given.edge_name(e);
    places.push_back(edge_place(given.edge_name(e)));
  }
  const bool one = sharp.size() == 1;
  const std::string plain_left = one ? std::string("a selected edge would be left sharp")
                                     : std::to_string(sharp.size()) + " selected edges would be left sharp";
  const std::string named_left = (one ? "edge " : "edges ") + names + " would be left sharp";
  const std::optional<NarrowFaceWords> narrow = narrow_face_words(given, sets, owner);
  if (!narrow) {
    return;
  }
  const std::string plain = narrow->plain + "; " + plain_left;
  const std::string named = narrow->named + "; " + named_left;
  for (const ErrorPlace& place : narrow->places) {
    if (std::none_of(places.begin(), places.end(), [&](const ErrorPlace& p) {
          return p.kind == place.kind && p.name == place.name;
        })) {
      places.push_back(place);
    }
  }
  throw std::runtime_error("fillet failed; " + placed_error(plain, named, places));
}

// A fillet's error with the cause narrow_face_cause found: the error's
// first clause stays its beginning ("fillet failed; ", "the fillet would
// leave the body open: ", which the import reads), then the cause, then the
// rest of the error, the geometry kernel's own words, in brackets.
std::string with_cause(const std::string& error, const std::string& cause) {
  const std::size_t p = std::min(error.find("; "), error.find(": "));
  // (The geometry kernel's bare exception, a class's name such as
  // "TopOpeBRepDS_DataStructure::Point": after the cause, never before it in
  // the words a person reads, mitcad#4091.)
  if (p == std::string::npos && !error.empty() && error.find(' ') == std::string::npos) {
    const std::string kernel = " (the geometry kernel: " + error + ")";
    return cause.find(kPlacedTail) == std::string::npos ? cause + kernel : with_detail(cause, kernel);
  }
  if (p == std::string::npos) {
    return error + "; " + cause;
  }
  std::string rest = error.substr(p + 2);
  if (rest.find("geometry kernel") == std::string::npos) {
    rest = "the geometry kernel: " + rest;
  }
  return error.substr(0, p + 2) + cause + " (" + rest + ")";
}

// Sets without a tangent chain whose geometry kernel chain runs on past
// their selected edges into edges no set selects (mitcad#2037): OCCT
// cannot end the dressup at such a vertex, so it is built over the whole
// chain (`full`, the sets with their tangent chain) and kept over the
// selected edges only, ending against the face beyond the vertex
// (mitcad#2193), else running out over the next edge, else ending flat
// there (runout_dressup.hpp). `size_of` gives a chain its set's size and
// throws for sizes that cannot end so. Null when no set has such a chain;
// throws the refusal, said in words, when no way builds.
//
// Before those, `own` builds the dressup with the geometry kernel's own
// ends (mitcad#2972, a chamfer's since mitcad#3780): the contours stopped
// at the selected edges' ends (port patches 2972 and 3780) and the dressup
// cut there by the face beyond the vertex. It is taken when it is one closed solid that dresses
// every selected edge and none of the edges no set selects; null when it
// is not made.
//
// Where the chain runs on round corners tighter than the dressup reaches
// (a bevel or rounding wider than the rounded corners past the selected
// edges, mitcad#3595), before the whole chain, `alone` (the dressup itself
// on a given body with given sets) dresses the selected edges alone on the
// part of the body between the planes normal to the chain at their ends
// (detail::dressed_alone), and that is carried on past those vertices as
// the face end. Where that is not built, the whole chain follows as
// before.
template <class Set, class Full, class SizeOf, class Own, class Alone>
ShapePtr over_partial_chains(const std::string& feature, const char* what, const Shape& body,
                             const std::vector<Set>& sets, bool is_chamfer, Full&& full, SizeOf&& size_of,
                             Own&& own, Alone&& alone) {
  if (t_kernel_ends) {
    return nullptr; // (the kernel's own ends being built)
  }
  std::vector<char> off;
  bool any = false;
  for (const Set& set : sets) {
    off.push_back(set.tangent_chain ? 0 : 1);
    any = any || !set.tangent_chain;
  }
  if (!any) {
    return nullptr;
  }
  const std::vector<int> owner = select_edges(body, sets);
  std::vector<detail::PartialChain> chains;
  try {
    OCC_CATCH_SIGNALS
    chains = detail::partial_chains(body, owner, off, is_chamfer);
  } catch (const Standard_Failure&) {
    return nullptr; // (the dressup's own path says what is wrong)
  }
  if (chains.empty()) {
    return nullptr;
  }
  // Chains that run on and also reach a vertex where a face beside them
  // vanishes (mitcad#4156), extended past it: taken by the selected edges
  // alone, ending flat, after the kernel's own ends and before the whole
  // chain. The other ways take the chains as the kernel runs them.
  const std::vector<detail::PartialChain> extended = chains;
  for (detail::PartialChain& chain : chains) {
    chain = detail::without_vanishing_ends(chain);
  }
  // The first selected edge that continues into an unselected one, for
  // the places of the refusal.
  int seed = -1;
  int unselected = -1;
  for (const detail::PartialChain& chain : chains) {
    const std::size_t n = chain.edges.size();
    for (std::size_t i = 0; i < n && seed < 0; ++i) {
      const std::size_t j = (i + 1) % n;
      if ((j == 0 && !chain.closed) || chain.selected[i] == chain.selected[j]) {
        continue;
      }
      seed = chain.edges[chain.selected[i] != 0 ? i : j];
      unselected = chain.edges[chain.selected[i] != 0 ? j : i];
    }
  }
  if (seed < 0) {
    return nullptr; // (a chain of one edge: nothing runs on)
  }
  // The selected edges alone first, carried on past their ends as the
  // face end (mitcad#3595), where a corner past them bends more tightly
  // than the dressup reaches and none of them does. Neither the kernel's
  // own ends below nor the dressup over the whole chain can follow such
  // corners: the own ends cut the dressup with the one face beyond the
  // vertex while it leaves the body through the faces past it too, and the
  // whole chain's dressup, where the kernel builds it at all, folds over
  // through the corners' axes and takes away material past the regions
  // kept round them, or no ending builds on it (GitHub #1216's profile
  // rounded 6 past corners rounded with 3 lost 9 mm3 too much; an arched
  // top's bevel of 5 past corners rounded with 2 was refused).
  // dressed_alone checks that by geometry first, with no kernel and no
  // boolean, so that a dressup whose chain has no such corner (the .f3d
  // import's candidate definitions of a fillet among them, bundle-dev-505)
  // pays nothing for it; a fillet's part is rounded by the kernel's one
  // plain try (`alone`). Only where every selected edge lies on such a
  // chain (the part between the planes is dressed with these edges alone)
  // and every chain's size can end so (size_of; else the ways below as
  // before). Where it does not build, the ways below follow as before.
  const auto selected_alone = [&](const std::vector<detail::PartialChain>& chains_alone) -> ShapePtr {
    std::size_t on_chains = 0;
    for (const detail::PartialChain& chain : chains_alone) {
      on_chains += static_cast<std::size_t>(std::count(chain.selected.begin(), chain.selected.end(), char{1}));
    }
    const auto owned =
        static_cast<std::size_t>(std::count_if(owner.begin(), owner.end(), [](int s) { return s >= 0; }));
    std::vector<detail::PartialChain> sized = chains_alone;
    bool sizes = on_chains == owned;
    try {
      for (detail::PartialChain& chain : sized) {
        chain.size = sizes ? size_of(chain, seed, unselected) : chain.size;
      }
    } catch (const std::invalid_argument&) {
      sizes = false; // (a size that cannot end so: the ways below say so)
    }
    if (sizes) {
      const detail::DressPiece dress = [&](const Shape& piece,
                                           const std::vector<std::pair<int, std::string>>& edges) -> ShapePtr {
        std::vector<Set> on_piece;
        std::map<int, std::size_t> index_of;
        for (const auto& [set, name] : edges) {
          auto found = index_of.find(set);
          if (found == index_of.end()) {
            Set copy = sets[static_cast<std::size_t>(set)];
            copy.edges.clear();
            copy.faces.clear();
            found = index_of.emplace(set, on_piece.size()).first;
            on_piece.push_back(std::move(copy));
          }
          on_piece[found->second].edges.push_back(name);
        }
        // (Named after the input's edges: the part's names of its pieces of
        // faces, "#k", stand for them.)
        return with_input_names(alone(piece, on_piece), piece, body);
      };
      try {
        OCC_CATCH_SIGNALS
        if (const ShapePtr flat = detail::dressed_alone(feature, body, sized, dress)) {
          detail::runout_trace("the selected edges alone: built");
          // (Where the face beside a chain's end edge vanishes, mitcad#4087:
          // no face end, the bevel ends flat at that vertex.)
          const bool vanishing = std::all_of(sized.begin(), sized.end(),
                                             [](const detail::PartialChain& chain) { return chain.vanishing; });
          ShapePtr result =
              vanishing ? detail::ended_flat(feature, body, *flat, sized)
                        : detail::over_selected_edges(feature, body, *flat, sized, detail::ChainEnd::Face, true);
          int solids = 0;
          for (TopExp_Explorer it(result ? result->occt() : TopoDS_Shape(), TopAbs_SOLID); it.More(); it.Next()) {
            ++solids;
          }
          if (result && solids == 1 && closed_solids(result->occt())) {
            return result;
          }
          detail::runout_trace("the selected edges alone: no face end");
        }
      } catch (const Cancelled&) {
        throw;
      } catch (const Standard_Failure& failure) {
        detail::runout_trace(std::string("the selected edges alone: the geometry kernel failed: ") + failure.what());
      } catch (const std::exception& error) {
        detail::runout_trace(std::string("the selected edges alone: ") + error.what());
      }
    }
    return nullptr;
  };
  if (ShapePtr alone_built = selected_alone(chains)) {
    return alone_built;
  }
  // (Chains that only end where a face beside them vanishes, mitcad#4087,
  // the kernel does not run on: where their flat end is not built, the
  // dressup is the kernel's own as before, whose failure says why. The
  // dressup over the whole tangent chain would take in the edges past the
  // vanishing face too.)
  if (std::all_of(chains.begin(), chains.end(), [](const detail::PartialChain& chain) { return chain.vanishing; })) {
    detail::runout_trace("the flat end where the faces vanish is not built: the dressup as the kernel builds it");
    return nullptr;
  }
  // The geometry kernel's own ends at the selected edges (mitcad#2972).
  try {
    OCC_CATCH_SIGNALS
    if (ShapePtr result = own()) {
      int solids = 0;
      for (TopExp_Explorer it(result->occt(), TopAbs_SOLID); it.More(); it.Next()) {
        ++solids;
      }
      // Each selected edge dressed, no edge the sets leave out.
      const auto dressed = [&](int edge) {
        const std::string name = body.edge_name(edge);
        for (int f = 0; f < result->face_count(); ++f) {
          for (const std::string& face : result->face_names(f)) {
            for (const char* role : {":fillet(", ":chamfer("}) {
              const std::string own_name = feature + role + name + ")";
              if (face.compare(0, own_name.size(), own_name) == 0 &&
                  (face.size() == own_name.size() || face[own_name.size()] == '#')) {
                return true;
              }
            }
          }
        }
        return false;
      };
      bool as_asked = solids == 1 && closed_solids(result->occt());
      for (const detail::PartialChain& chain : chains) {
        for (std::size_t i = 0; i < chain.edges.size() && as_asked; ++i) {
          as_asked = dressed(chain.edges[i]) == (chain.selected[i] != 0);
        }
      }
      if (as_asked) {
        detail::runout_trace("the kernel's own ends: built");
        // The rounding of a selected edge that meets an unselected one runs
        // on past the vertex as the face end, on its own surface: its face
        // holds that name too, as the booleans' face end does.
        std::map<std::string, std::string> end_of; // dressup face -> face end
        for (const detail::PartialChain& chain : chains) {
          const std::size_t n = chain.edges.size();
          for (std::size_t i = 0; i < n; ++i) {
            if (chain.selected[i] == 0) {
              continue;
            }
            const bool before = (i > 0 || chain.closed) && chain.selected[(i + n - 1) % n] == 0;
            const bool after = (i + 1 < n || chain.closed) && chain.selected[(i + 1) % n] == 0;
            if (before || after) {
              const std::string name = body.edge_name(chain.edges[i]);
              end_of[feature + ":" + what + "(" + name + ")"] = feature + ":face_end(" + name + ")";
            }
          }
        }
        std::vector<Shape::NamedFace> faces;
        for (int f = 0; f < result->face_count(); ++f) {
          NameList names = result->face_names(f);
          for (const std::string& name : result->face_names(f)) {
            const std::size_t hash = name.rfind('#');
            const bool piece = hash != std::string::npos && name.rfind(')') < hash;
            const auto found = end_of.find(piece ? name.substr(0, hash) : name);
            if (found != end_of.end()) {
              names.push_back(piece ? found->second + name.substr(hash) : found->second);
            }
          }
          std::sort(names.begin(), names.end());
          names.erase(std::unique(names.begin(), names.end()), names.end());
          faces.push_back({result->face(f), names});
        }
        ShapePtr named = std::make_shared<Shape>(result->occt(), faces);
        named->copy_notes(*result);
        return named;
      }
      detail::runout_trace("the kernel's own ends: not one closed solid dressing the selected edges alone");
    }
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure& failure) {
    detail::runout_trace("the kernel's own ends: the geometry kernel failed: " + std::string(failure.what()));
  } catch (const std::exception& error) {
    detail::runout_trace(std::string("the kernel's own ends: ") + error.what());
  }
  // The selected edges alone on the extended chains (mitcad#4156): where a
  // chain runs on into an edge not selected and also reaches a vertex
  // where a face beside it vanishes, every chain so or ending only where
  // its face vanishes. The kernel's own ends above do not stop where the
  // edge run on into bends away from the material (a rounded inner corner
  // of the wall beside a bevelled ramp), and the dressup over the whole
  // tangent chain below would take in the edges past the vanishing face
  // too, which the kernel's chain does not hold. The bevel ends flat in
  // the plane normal to the chain at the selected edges' ends where they
  // meet an unselected edge (the face beyond turns away, so a face end
  // would groove the body), and flat where the face vanishes. Where that
  // is not built, the whole chain follows as before.
  if (std::any_of(extended.begin(), extended.end(),
                  [](const detail::PartialChain& chain) { return chain.vanishing && chain.runs_on; }) &&
      std::all_of(extended.begin(), extended.end(),
                  [](const detail::PartialChain& chain) { return chain.vanishing; })) {
    detail::runout_trace("the selected edges alone, ending flat where they run on and where a face vanishes:");
    if (ShapePtr flat = selected_alone(extended)) {
      return flat;
    }
  }
  std::vector<Set> whole = sets;
  for (detail::PartialChain& chain : chains) {
    chain.size = size_of(chain, seed, unselected);
    whole[static_cast<std::size_t>(chain.set)].tangent_chain = true;
  }
  for (const detail::PartialChain& chain : chains) {
    std::string listed;
    for (std::size_t i = 0; i < chain.edges.size(); ++i) {
      listed += std::string(chain.selected[i] != 0 ? " [selected] " : " ") + body.edge_name(chain.edges[i]);
    }
    detail::runout_trace(std::string("chain") + (chain.closed ? " (closed):" : ":") + listed);
  }
  const ShapePtr built = full(whole);
  if (built) {
    std::string made;
    for (int f = 0; f < built->face_count(); ++f) {
      for (const std::string& name : built->face_names(f)) {
        if (name.compare(0, feature.size() + 1, feature + ":") == 0) {
          made += " " + name;
        }
      }
    }
    detail::runout_trace("the dressup over the whole chain:" + made);
    // Against the face beyond the vertex, else running out over the next
    // edge, else flat (mitcad#2193).
    for (const detail::ChainEnd end : {detail::ChainEnd::Face, detail::ChainEnd::RunOut, detail::ChainEnd::Flat}) {
      const std::string ending = end == detail::ChainEnd::Face     ? "face end"
                                 : end == detail::ChainEnd::RunOut ? "run-out"
                                                                   : "flat end";
      detail::runout_trace(ending + ":");
      try {
        OCC_CATCH_SIGNALS
        ShapePtr result = detail::over_selected_edges(feature, body, *built, chains, end);
        int solids = 0;
        for (TopExp_Explorer it(result ? result->occt() : TopoDS_Shape(), TopAbs_SOLID); it.More(); it.Next()) {
          ++solids;
        }
        if (result && solids == 1 && closed_solids(result->occt())) {
          return result;
        }
        if (result) {
          detail::runout_trace(ending + ": " + std::to_string(solids) + " solids, or not closed");
        }
      } catch (const Cancelled&) {
        throw;
      } catch (const Standard_Failure& failure) {
        detail::runout_trace(ending + ": the geometry kernel failed: " + std::string(failure.what()));
      } catch (const std::exception& error) {
        detail::runout_trace(ending + ": " + error.what());
      }
    }
  } else {
    detail::runout_trace("the dressup over the whole chain is not built");
  }
  // Where the selected edges run on smoothly across a bend line (both their
  // faces going on across a straight crease each, one of them tangentially:
  // a sheet's rim, mitcad#3743, GitHub mitcad/Mitcad#1300), the dressup
  // ends on the plane through the two creases, as at a chain's end there
  // (end_planes, crease_end): the material past the plane near the vertex
  // taken off, so that the kernel's chain stops at the selected edges, the
  // sets dressed as asked on that body (`alone`) and the material put
  // back. Taken when it dresses every selected edge and none of the
  // chains' other edges.
  if (!t_crease_ends) {
    detail::runout_trace("the crease planes:");
    const std::string generated = feature + (is_chamfer ? ":chamfer(" : ":fillet(");
    const auto on_trimmed = [&](const Shape& trimmed, const std::vector<int>& moved) -> ShapePtr {
      std::vector<Set> on;
      std::map<int, std::size_t> index_of;
      for (int e = 0; e < trimmed.edge_count() && e < static_cast<int>(moved.size()); ++e) {
        const int set = moved[static_cast<std::size_t>(e)];
        if (set < 0 || set >= static_cast<int>(sets.size())) {
          continue;
        }
        auto found = index_of.find(set);
        if (found == index_of.end()) {
          Set copy = sets[static_cast<std::size_t>(set)];
          copy.edges.clear();
          copy.faces.clear();
          found = index_of.emplace(set, on.size()).first;
          on.push_back(std::move(copy));
        }
        on[found->second].edges.push_back(trimmed.edge_name(e));
      }
      if (on.empty()) {
        return nullptr;
      }
      const CreaseEndsScope scope;
      return alone(trimmed, on);
    };
    try {
      OCC_CATCH_SIGNALS
      if (ShapePtr ended = ended_on_end_planes(body, owner, largest_size(sets), generated, on_trimmed)) {
        const auto dressed = [&](int edge) {
          const std::string own_name = generated + body.edge_name(edge) + ")";
          for (int f = 0; f < ended->face_count(); ++f) {
            for (const std::string& face : ended->face_names(f)) {
              if (face.compare(0, own_name.size(), own_name) == 0 &&
                  (face.size() == own_name.size() || face[own_name.size()] == '#')) {
                return true;
              }
            }
          }
          return false;
        };
        bool as_asked = true;
        for (const detail::PartialChain& chain : chains) {
          for (std::size_t i = 0; i < chain.edges.size() && as_asked; ++i) {
            as_asked = dressed(chain.edges[i]) == (chain.selected[i] != 0);
            if (!as_asked) {
              std::string listed = std::string(chain.selected[i] != 0 ? "[selected] " : "") +
                                   body.edge_name(chain.edges[i]) + (chain.selected[i] != 0 ? " bare" : " dressed");
              detail::runout_trace("the crease planes: " + listed);
            }
          }
        }
        if (as_asked) {
          detail::runout_trace("the crease planes: built");
          return ended;
        }
        detail::runout_trace("the crease planes: not the selected edges alone dressed");
      } else {
        detail::runout_trace("the crease planes: not built");
      }
    } catch (const Cancelled&) {
      throw;
    } catch (const Standard_Failure& failure) {
      detail::runout_trace("the crease planes: the geometry kernel failed: " + std::string(failure.what()));
    } catch (const std::exception& error) {
      detail::runout_trace(std::string("the crease planes: ") + error.what());
    }
  }
  const std::string said = std::string("unsupported: a selected edge continues smoothly into an edge not selected, "
                                       "and the ") +
                           what +
                           " could neither end against the face beyond it, run out over that edge nor end flat at it";
  throw std::invalid_argument(edges_error(body, {seed, unselected}, said,
                                          "unsupported: " + describe_edge(body, seed) + " continues smoothly into " +
                                              describe_edge(body, unselected) + ", and the " + what +
                                              " could neither end against the face beyond it, run out over it nor "
                                              "end flat at it"));
}

// The size of a fillet set's chain for its run-out; variable, asymmetric,
// spline and curvature continuous sizes cannot run out.
detail::RunOutSize fillet_run_out_size(const Shape& body, const FilletSet& set, int seed, int unselected) {
  if (set.size == FilletSize::Variable && !set.curvature) {
    // (A variable rounding ends there where its radius is 0, vanishing in a
    // point: port patch 3798, mitcad#3798; said so, mitcad#3850. Zero at
    // both ends, the kernel could not end it so.)
    const std::string said =
        set.radius == 0.0 && set.radius2 == 0.0
            ? "unsupported: the variable fillet could not narrow to a point where a selected edge continues "
              "smoothly into an edge not selected: turn Tangent Chain on"
            : "unsupported: where a selected edge continues smoothly into an edge not selected, a variable fillet "
              "can end only with a radius of 0: give that end a radius of 0 (Radius at the Start Vertex, End "
              "Radius at the other end) or turn Tangent Chain on";
    throw std::invalid_argument(edges_error(body, {seed, unselected}, said,
                                            said + " (" + describe_edge(body, seed) + " into " +
                                                describe_edge(body, unselected) + ")"));
  }
  if ((set.size != FilletSize::Constant && set.size != FilletSize::ChordLength) || shaped(set)) {
    const std::string said = "unsupported: variable, asymmetric, spline, curvature continuous and weighted fillets "
                             "need Tangent Chain on where a selected edge continues smoothly into an edge not selected";
    throw std::invalid_argument(edges_error(body, {seed, unselected}, said,
                                            said + " (" + describe_edge(body, seed) + " into " +
                                                describe_edge(body, unselected) + ")"));
  }
  detail::RunOutSize size;
  size.fillet = true;
  if (set.size == FilletSize::Constant) {
    size.radius = set.radius;
  } else {
    size.chord = set.chord;
  }
  return size;
}

// The size of a chamfer set's chain for its run-out, measured on the face
// of its first selected edge the set measures on.
detail::RunOutSize chamfer_run_out_size(const Shape& body, const ChamferSet& set, const detail::PartialChain& chain) {
  detail::RunOutSize size;
  size.distance = set.spec.distance;
  if (set.spec.type == ChamferType::EqualDistance) {
    return size;
  }
  if (set.spec.type == ChamferType::TwoDistances) {
    size.distance2 = set.spec.distance2;
  } else {
    size.angle = set.spec.angle;
  }
  for (std::size_t i = 0; i < chain.edges.size(); ++i) {
    if (chain.selected[i] != 0) {
      size.measured = measured_face(body, chain.edges[i], set.spec.reference_face, set.spec.flip);
      break;
    }
  }
  return size;
}

// The ends of grooves (detail::groove_end, mitcad#2154) the sets round:
// a selected edge's name and its set's constant radius.
struct RoundedGrooveEnd {
  std::string edge;
  double radius = 0.0;
};

// Rounds the groove ends `ends` one by one (found again by their names);
// null where one cannot be built so.
ShapePtr round_groove_ends(const std::string& feature, const Shape& body, const std::vector<RoundedGrooveEnd>& ends) {
  ShapePtr made = std::make_shared<Shape>(body);
  for (const RoundedGrooveEnd& end : ends) {
    const std::vector<int> found = made->find_edges(end.edge);
    if (found.size() != 1) {
      return nullptr;
    }
    const std::optional<detail::GrooveEnd> groove = detail::groove_end(*made, found.front());
    if (!groove) {
      return nullptr;
    }
    made = detail::rounded_groove_end(feature, *made, found.front(), *groove, end.radius);
    if (!made) {
      return nullptr;
    }
  }
  return made;
}

// The rounding of selected edges (`owner`) that are all ends of grooves,
// each narrower than its groove, on the body with the end cap continued
// to the whole disc and the floor to the whole tube (past_narrow_faces'
// `ends`, mitcad#2154). Null where an edge is no groove end or its set no
// constant radius, or it cannot be built so.
ShapePtr groove_ends_rounded(const std::string& feature, const Shape& body, const std::vector<FilletSet>& sets,
                             const std::vector<int>& owner) {
  std::vector<RoundedGrooveEnd> ends;
  for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    const int s = owner[static_cast<std::size_t>(e)];
    if (s < 0) {
      continue;
    }
    const FilletSet& set = sets[static_cast<std::size_t>(s)];
    if (set.size != FilletSize::Constant || body.edge_name(e).empty()) {
      return nullptr;
    }
    const std::optional<detail::GrooveEnd> groove = detail::groove_end(body, e);
    if (!groove || set.radius >= groove->circle.Radius() - detail::kGrooveRadiusTolerance) {
      return nullptr;
    }
    ends.push_back({body.edge_name(e), set.radius});
  }
  return ends.empty() ? nullptr : round_groove_ends(feature, body, ends);
}

// Roundings of groove ends as wide as their grooves or wider (mitcad#2154),
// before the geometry kernel is asked for them: wider fails in words (no
// ball of that radius fits in the groove, detail::groove_too_narrow); as
// wide (within 1e-6 mm) is the sphere of that radius on the groove's axis
// (detail::rounded_groove_end), whose ball does not move along the edge,
// which the kernel's rolling ball cannot build (it crashed). The sets' other
// edges are then rounded on that body by fillet() itself (`whole` set).
// Null where no such end is selected.
ShapePtr groove_balls(const std::string& feature, const Shape& input, const std::vector<FilletSet>& sets,
                      const std::vector<int>& owner, bool rolling_ball_corners, bool& whole) {
  whole = false;
  std::vector<RoundedGrooveEnd> balls;
  std::vector<char> ball(owner.size(), 0);
  for (int e = 0; e < input.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    const int s = owner[static_cast<std::size_t>(e)];
    if (s < 0 || sets[static_cast<std::size_t>(s)].size != FilletSize::Constant) {
      continue;
    }
    const double radius = sets[static_cast<std::size_t>(s)].radius;
    const std::optional<detail::GrooveEnd> groove = detail::groove_end(input, e);
    if (!groove) {
      continue;
    }
    const double groove_radius = groove->circle.Radius();
    if (radius > groove_radius + detail::kGrooveRadiusTolerance) {
      throw std::invalid_argument(detail::groove_too_narrow(input, e, *groove, radius));
    }
    if (std::abs(radius - groove_radius) <= detail::kGrooveRadiusTolerance && !input.edge_name(e).empty()) {
      balls.push_back({input.edge_name(e), radius});
      ball[static_cast<std::size_t>(e)] = 1;
    }
  }
  if (balls.empty()) {
    return nullptr;
  }
  ShapePtr made = round_groove_ends(feature, input, balls);
  if (!made) {
    const std::string& name = balls.front().edge;
    throw std::runtime_error(
        "fillet failed; " +
        placed_error("the fillet as wide as the groove it ends cannot be built: the ball it ends the groove in does "
                     "not fit the faces round the groove's end",
                     "the fillet of edge " + name +
                         " as wide as the groove it ends cannot be built: the ball it ends the groove in does not "
                         "fit the faces round the groove's end",
                     {edge_place(name)}));
  }
  // The sets' other edges, by name, rounded on that body.
  std::vector<FilletSet> rest;
  for (std::size_t s = 0; s < sets.size(); ++s) {
    FilletSet other = sets[s];
    other.edges.clear();
    other.faces.clear();
    for (int e = 0; e < input.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      if (owner[static_cast<std::size_t>(e)] == static_cast<int>(s) && ball[static_cast<std::size_t>(e)] == 0) {
        other.edges.push_back(input.edge_name(e));
      }
    }
    if (!other.edges.empty()) {
      rest.push_back(std::move(other));
    }
  }
  if (rest.empty()) {
    return made;
  }
  whole = true;
  return fillet(feature, *made, rest, rolling_ball_corners);
}

// The selected edges (`owner`: the set of each edge, -1 for none) in
// groups that the geometry kernel rounds apart from each other: its
// contours (the edges' tangent chains) joined where they share a vertex,
// or a face on which they come within `reach` of each other (the copies
// of a pattern's rounding stand on one floor face, far apart), so that no
// two groups' roundings meet at a corner or on a face. Each group as an
// owner list of `body`'s edges; empty where the edges form one group, or
// an edge lies in no contour or has no name (the groups are found again by
// name on the bodies built in between).
std::vector<std::vector<int>> independent_edge_groups(const Shape& body, const std::vector<int>& owner,
                                                      double reach) {
  std::vector<std::vector<int>> groups;
  try {
    OCC_CATCH_SIGNALS
    BRepFilletAPI_MakeFillet maker(body.occt());
    detail::ride_as_asked(maker);
    std::vector<int> selected;
    for (int e = 0; e < body.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      if (owner[static_cast<std::size_t>(e)] < 0) {
        continue;
      }
      if (body.edge_name(e).empty()) {
        return {};
      }
      selected.push_back(e);
      if (maker.Contour(body.edge(e)) == 0) {
        maker.Add(1.0, body.edge(e));
      }
    }
    const int contours = maker.NbContours();
    if (contours < 2) {
      return {};
    }
    std::vector<int> root(static_cast<std::size_t>(contours) + 1);
    for (int c = 0; c <= contours; ++c) {
      root[static_cast<std::size_t>(c)] = c;
    }
    const auto find = [&](int c) {
      while (root[static_cast<std::size_t>(c)] != c) {
        c = root[static_cast<std::size_t>(c)] = root[static_cast<std::size_t>(root[static_cast<std::size_t>(c)])];
      }
      return c;
    };
    const auto join = [&](int a, int b) { root[static_cast<std::size_t>(find(a))] = find(b); };
    // Each contour's edges as one compound, for the distances.
    std::vector<TopoDS_Compound> edges_of(static_cast<std::size_t>(contours) + 1);
    BRep_Builder builder;
    for (int c = 1; c <= contours; ++c) {
      builder.MakeCompound(edges_of[static_cast<std::size_t>(c)]);
      for (int i = 1; i <= maker.NbEdges(c); ++i) {
        builder.Add(edges_of[static_cast<std::size_t>(c)], maker.Edge(c, i));
      }
    }
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
    TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
    // The contours beside each face and at each vertex.
    NCollection_DataMap<TopoDS_Shape, std::vector<int>, TopTools_ShapeMapHasher> at_face;
    NCollection_DataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> at_vertex;
    for (int c = 1; c <= contours; ++c) {
      for (int i = 1; i <= maker.NbEdges(c); ++i) {
        const TopoDS_Edge& edge = maker.Edge(c, i);
        if (const NCollection_List<TopoDS_Shape>* faces = faces_of.Seek(edge)) {
          for (const TopoDS_Shape& face : *faces) {
            if (!at_face.IsBound(face)) {
              at_face.Bind(face, std::vector<int>());
            }
            std::vector<int>& beside = at_face.ChangeFind(face);
            if (std::find(beside.begin(), beside.end(), c) == beside.end()) {
              beside.push_back(c);
            }
          }
        }
        for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
          if (const int* seen = at_vertex.Seek(v.Current())) {
            join(*seen, c);
          } else {
            at_vertex.Bind(v.Current(), c);
          }
        }
      }
    }
    for (NCollection_DataMap<TopoDS_Shape, std::vector<int>, TopTools_ShapeMapHasher>::Iterator it(at_face);
         it.More(); it.Next()) {
      const std::vector<int>& beside = it.Value();
      for (std::size_t i = 0; i < beside.size(); ++i) {
        for (std::size_t j = i + 1; j < beside.size(); ++j) {
          if (find(beside[i]) == find(beside[j])) {
            continue;
          }
          throw_if_cancelled();
          BRepExtrema_DistShapeShape distance(edges_of[static_cast<std::size_t>(beside[i])],
                                              edges_of[static_cast<std::size_t>(beside[j])]);
          if (!distance.IsDone() || distance.Value() <= reach) {
            join(beside[i], beside[j]);
          }
        }
      }
    }
    std::vector<int> group_of(static_cast<std::size_t>(contours) + 1, -1);
    for (const int e : selected) {
      const int c = maker.Contour(body.edge(e));
      if (c <= 0) {
        return {};
      }
      int& g = group_of[static_cast<std::size_t>(find(c))];
      if (g < 0) {
        g = static_cast<int>(groups.size());
        groups.emplace_back(owner.size(), -1);
      }
      groups[static_cast<std::size_t>(g)][static_cast<std::size_t>(e)] = owner[static_cast<std::size_t>(e)];
    }
  } catch (const Standard_Failure&) {
    return {};
  }
  if (groups.size() < 2) {
    return {};
  }
  return groups;
}

// The notes, infos and remarks of `from` that `into` does not hold yet.
void add_new_messages(Shape& into, const Shape& from) {
  const auto holds = [](const std::vector<std::string>& texts, const std::string& text) {
    return std::find(texts.begin(), texts.end(), text) != texts.end();
  };
  for (std::size_t k = 0; k < from.notes().size(); ++k) {
    if (!holds(into.notes(), from.notes()[k])) {
      into.add_note(from.notes()[k],
                    k < from.note_places().size() ? from.note_places()[k] : std::vector<Shape::NotePlace>());
    }
  }
  for (const std::string& info : from.infos()) {
    if (!holds(into.infos(), info)) {
      into.add_info(info);
    }
  }
  for (std::size_t k = 0; k < from.remarks().size(); ++k) {
    if (!holds(into.remarks(), from.remarks()[k])) {
      into.add_remark(from.remarks()[k], k < from.remark_places().size() ? from.remark_places()[k]
                                                                         : std::vector<Shape::NotePlace>());
    }
  }
}

// The edge of `on` that lies where `input`'s edge `e` lies, among the
// edges between the faces its name names (its "#k" left aside: where
// several edges lie between the same two faces, their numbers are their
// places in a geometric order, which an earlier group that took some of
// them away shifts, mitcad#4450): the one whose ends and middle are
// nearest to the input edge's, within `tolerance`. Where none of those
// lies there, the edge of `on` lying there among all its edges
// (mitcad#4396: the ways past narrow faces rebuild the body by booleans,
// the end planes' material cut away and joined again, so that a face the
// earlier group's rounding ran onto, a wall the later groups' edges lie on
// too, may come out under another name; the later group's edge then had
// no edge of its name, the groups one by one gave up and all twelve
// rib tops of a box's floor were rounded together, past the item's time).
// Two edges of a valid body do not lie in one place, so the edge found so
// is the input's edge, left where it was. -1 where none lies there.
int edge_lying_where(const Shape& input, int e, const Shape& on, double tolerance) {
  const TopoDS_Edge& wanted = input.edge(e);
  if (BRep_Tool::Degenerated(wanted)) {
    return -1;
  }
  const BRepAdaptor_Curve curve(wanted);
  const gp_Pnt first = curve.Value(curve.FirstParameter());
  const gp_Pnt last = curve.Value(curve.LastParameter());
  const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
  const TopoDS_Vertex middle_vertex = BRepBuilderAPI_MakeVertex(middle).Vertex();
  int nearest = -1;
  double nearest_off = tolerance;
  // Of `on`'s edge `i`: true where it is the input's edge itself; else
  // `nearest` taken as `i` where it lies nearer than any before.
  const auto consider = [&](int i) {
    const TopoDS_Edge& edge = on.edge(i);
    if (edge.IsSame(wanted)) {
      return true;
    }
    if (BRep_Tool::Degenerated(edge)) {
      return false;
    }
    const BRepAdaptor_Curve other(edge);
    const gp_Pnt a = other.Value(other.FirstParameter());
    const gp_Pnt b = other.Value(other.LastParameter());
    // The ends, either way round.
    double off = std::min(std::max(a.Distance(first), b.Distance(last)),
                          std::max(a.Distance(last), b.Distance(first)));
    if (off > nearest_off) {
      return false;
    }
    // The input edge's middle on the edge (a closed edge's ends say
    // nothing of where it runs).
    BRepExtrema_DistShapeShape distance(middle_vertex, edge);
    if (!distance.IsDone()) {
      return false;
    }
    off = std::max(off, distance.Value());
    if (off <= nearest_off) {
      nearest = i;
      nearest_off = off;
    }
    return false;
  };
  for (const int i : on.matching_edges(input.edge_name(e))) {
    if (consider(i)) {
      return i;
    }
  }
  if (nearest < 0) {
    for (int i = 0; i < on.edge_count(); ++i) {
      if (consider(i)) {
        return i;
      }
    }
  }
  return nearest;
}

// The straight edge of `on` that `input`'s straight edge `e` is part of,
// where an earlier group took a corner of the body away at its end and the
// edge goes on past it (detail::joined_at_points_left, mitcad#6249: the
// edge between a tube's end and the wall's flat top under it, 0.27 mm longer
// once the wall's foot is rounded): both ends of the input's edge on it, and
// what it is longer by no edge of the input, which was not selected. -1
// where there is none.
int edge_gone_on(const Shape& input, int e, const Shape& on, double tolerance) {
  const TopoDS_Edge& wanted = input.edge(e);
  if (BRep_Tool::Degenerated(wanted)) {
    return -1;
  }
  const BRepAdaptor_Curve curve(wanted);
  if (curve.GetType() != GeomAbs_Line) {
    return -1;
  }
  const gp_Pnt first = curve.Value(curve.FirstParameter());
  const gp_Pnt last = curve.Value(curve.LastParameter());
  const auto lies_on = [tolerance](const gp_Pnt& point, const TopoDS_Edge& edge) {
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), edge);
    return distance.IsDone() && distance.Value() <= tolerance;
  };
  for (int i = 0; i < on.edge_count(); ++i) {
    const TopoDS_Edge& edge = on.edge(i);
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve other(edge);
    if (other.GetType() != GeomAbs_Line || !lies_on(first, edge) || !lies_on(last, edge)) {
      continue;
    }
    bool selected_only = true;
    for (const double t : {other.FirstParameter(), other.LastParameter()}) {
      const gp_Pnt end = other.Value(t);
      const gp_Pnt& closest = end.Distance(first) < end.Distance(last) ? first : last;
      if (end.Distance(closest) <= tolerance) {
        continue;
      }
      const gp_Pnt between(0.5 * (end.XYZ() + closest.XYZ()));
      for (int k = 0; k < input.edge_count() && selected_only; ++k) {
        selected_only = k == e || BRep_Tool::Degenerated(input.edge(k)) || !lies_on(between, input.edge(k));
      }
    }
    if (selected_only) {
      return i;
    }
  }
  return -1;
}

// The groups of independent_edge_groups built one after another by
// `build` (of a body and its owner list), each group's edges found on the
// body the groups before it made as the edges lying where the input's
// edges lie (edge_lying_where: the groups are apart by more than twice the
// rounding's reach, so the earlier groups leave them where they were; by
// name alone a numbered edge's number may have shifted, mitcad#4450; one
// that goes on where a group took a corner away: edge_gone_on); with
// the messages of every group's result. A group the geometry kernel cannot
// build is built over the cut-outs of its faces (`over`, of the body and
// the group's owner list: over_cutouts, mitcad#311), as the rounding of
// all the groups at once is where it fails and as a feature of its own for
// that group is (mitcad#4396: on a box's floor with twelve rib tops
// against its walls, the rounding of one rib top beside a cut-out failed
// alone, and the groups one by one gave up for the rounding of all twelve
// at once with every way, 54 s of the item's 60, which only the cut-outs
// cleared built). Null where a group fails so too or its edges are not
// found; each group's outcome and time traced (fillet_trace, of
// `feature`). `group_failure`, where given, is set to the error of a group
// that failed with every way of `build` and over its cut-outs too (not
// where its edges were not found or it built nothing): the rounding of
// all the groups at once fails there as well, as the groups do not meet
// (mitcad#4841).
template <class Build, class Over>
ShapePtr groups_one_by_one(const std::string& feature, const Shape& input,
                           const std::vector<std::vector<int>>& groups, Build&& build, Over&& over,
                           std::exception_ptr* group_failure = nullptr) {
  // Within the import's geometric tolerance (mitcad#224): an edge the
  // earlier groups left is where it was, and two edges between the same
  // two faces lie farther apart.
  constexpr double kSamePlace = 1.0e-2;
  std::vector<ShapePtr> made;
  const Shape* on = &input;
  // (Traced where there are groups to tell apart.)
  const auto trace = [&](const std::string& what) {
    if (groups.size() > 1) {
      fillet_trace(feature, what);
    }
  };
  try {
    for (std::size_t k = 0; k < groups.size(); ++k) {
      const std::vector<int>& group = groups[k];
      // (With the input's index of the group's first edge.)
      const auto first = std::find_if(group.begin(), group.end(), [](int set) { return set >= 0; });
      const std::string which = "groups one by one: group " + std::to_string(k + 1) + " of " +
                                std::to_string(groups.size()) + " (the input's edge index " +
                                std::to_string(first - group.begin()) + ")";
      std::vector<int> owner(static_cast<std::size_t>(on->edge_count()), -1);
      for (std::size_t e = 0; e < group.size(); ++e) {
        if (group[e] < 0) {
          continue;
        }
        int found = on == &input ? static_cast<int>(e)
                                 : edge_lying_where(input, static_cast<int>(e), *on, kSamePlace);
        if (found < 0) {
          found = edge_gone_on(input, static_cast<int>(e), *on, kSamePlace);
        }
        if (found < 0) {
          trace(which + ": the input's edge index " + std::to_string(e) +
                " not found where it lies on the body the groups before it made");
          return nullptr;
        }
        owner[static_cast<std::size_t>(found)] = group[e];
      }
      const auto start = std::chrono::steady_clock::now();
      ShapePtr next;
      try {
        next = build(*on, owner);
      } catch (const Cancelled&) {
        trace(which + ": cancelled " + seconds_since(start));
        throw;
      } catch (const std::runtime_error&) {
        trace(which + ": failed " + seconds_since(start) + ": " + detail::handled_error() +
              "; on over the cut-outs");
        const std::exception_ptr failure = std::current_exception();
        const auto over_start = std::chrono::steady_clock::now();
        try {
          next = over(*on, owner);
        } catch (const Cancelled&) {
          trace(which + ": over the cut-outs cancelled " + seconds_since(over_start));
          throw;
        } catch (...) {
          next = nullptr;
        }
        if (!next) {
          trace(which + ": over the cut-outs failed too " + seconds_since(over_start));
          if (group_failure != nullptr) {
            *group_failure = failure;
          }
          std::rethrow_exception(failure);
        }
        trace(which + ": built over the cut-outs " + seconds_since(over_start));
      } catch (...) {
        trace(which + ": failed " + seconds_since(start) + ": " + detail::handled_error());
        throw;
      }
      if (!next) {
        trace(which + ": built nothing " + seconds_since(start));
        return nullptr;
      }
      trace(which + ": built " + seconds_since(start));
      made.push_back(next);
      on = next.get();
    }
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return nullptr;
  }
  ShapePtr result = made.back();
  for (std::size_t k = 0; k + 1 < made.size(); ++k) {
    add_new_messages(*result, *made[k]);
  }
  return result;
}

// For each fillet set, the first set with the same sizes and shape (a
// pattern's rounding repeated on its copies has a set for each element,
// all alike, mitcad#3375); a set that names a vertex or a face is alike to
// itself only.
std::vector<int> alike_sets(const std::vector<FilletSet>& sets) {
  const auto same = [](const FilletSet& a, const FilletSet& b) {
    return a.start_vertex.empty() && b.start_vertex.empty() && a.reference_face.empty() &&
           b.reference_face.empty() && a.size == b.size && a.radius == b.radius && a.radius2 == b.radius2 &&
           a.chord == b.chord && a.mid == b.mid && a.natural == b.natural && a.flip == b.flip &&
           a.curvature == b.curvature && a.two_span == b.two_span &&
           a.weight == b.weight && a.tangent_chain == b.tangent_chain && a.knots == b.knots && a.radii == b.radii;
  };
  std::vector<int> first(sets.size());
  for (std::size_t s = 0; s < sets.size(); ++s) {
    first[s] = static_cast<int>(s);
    for (std::size_t t = 0; t < s; ++t) {
      if (same(sets[t], sets[s])) {
        first[s] = static_cast<int>(t);
        break;
      }
    }
  }
  return first;
}

// The groups of independent_edge_groups (owner lists of `body`'s edges) in
// kinds (mitcad#3375): two groups are of one kind where their edges are
// alike, of alike sets (`alike`: alike_sets), of the same curve type and
// the same length within a micrometre, as the copies of a pattern's
// rounding at its elements are. One group of each kind, by its index;
// empty where the groups are not more than twice as many as their kinds
// (one group of each kind built alone would then cost more than half of
// all of them together where they build), where on this body the groups
// alone would cost so all the same (detail::alone_first_pays, mitcad#5617:
// on a large body most of a try is work on the whole body; `weighed_out`
// set then) or an edge cannot be measured.
std::vector<std::size_t> one_group_of_each_kind(const Shape& body, const std::vector<std::vector<int>>& groups,
                                                const std::vector<int>& alike, bool* weighed_out = nullptr) {
  using Kind = std::vector<std::array<long long, 3>>;
  std::map<Kind, std::size_t> kinds;
  // (Each group's edges, and all of them.)
  std::vector<int> edges_of(groups.size(), 0);
  int all_edges = 0;
  try {
    OCC_CATCH_SIGNALS
    for (std::size_t g = 0; g < groups.size(); ++g) {
      const std::vector<int>& group = groups[g];
      Kind kind;
      for (int e = 0; e < body.edge_count() && e < static_cast<int>(group.size()); ++e) {
        int set = group[static_cast<std::size_t>(e)];
        if (set < 0) {
          continue;
        }
        ++edges_of[g];
        ++all_edges;
        if (set < static_cast<int>(alike.size())) {
          set = alike[static_cast<std::size_t>(set)];
        }
        GProp_GProps props;
        BRepGProp::LinearProperties(body.edge(e), props);
        const BRepAdaptor_Curve curve(body.edge(e));
        kind.push_back({static_cast<long long>(set), static_cast<long long>(curve.GetType()),
                        std::llround(props.Mass() * 1.0e3)});
      }
      std::sort(kind.begin(), kind.end());
      kinds.emplace(std::move(kind), g);
    }
  } catch (const Standard_Failure&) {
    return {};
  }
  if (2 * kinds.size() >= groups.size()) {
    return {};
  }
  std::vector<std::size_t> first;
  first.reserve(kinds.size());
  std::vector<int> alone;
  alone.reserve(kinds.size());
  for (const auto& kind : kinds) {
    first.push_back(kind.second);
    alone.push_back(edges_of[kind.second]);
  }
  if (!detail::alone_first_pays(body.face_count(), alone, all_edges)) {
    if (weighed_out != nullptr) {
      *weighed_out = true;
    }
    return {};
  }
  std::sort(first.begin(), first.end());
  return first;
}

// The group of independent_edge_groups (owner lists of `body`'s edges)
// whose edges the error `text` (placed_error's) names among its places, by
// its index: the group the geometry kernel failed at where all the groups
// were rounded together (mitcad#4855). None where the places name no
// selected edge, or edges of more than one group.
std::optional<std::size_t> group_named_in_error(const Shape& body, const std::vector<std::vector<int>>& groups,
                                                const std::string& text) {
  if (text.find(kPlacedTail) == std::string::npos) {
    return std::nullopt;
  }
  std::optional<std::size_t> named;
  for (std::size_t g = 0; g < groups.size(); ++g) {
    const std::vector<int>& group = groups[g];
    bool here = false;
    for (int e = 0; e < body.edge_count() && e < static_cast<int>(group.size()) && !here; ++e) {
      if (group[static_cast<std::size_t>(e)] < 0 || body.edge_name(e).empty()) {
        continue;
      }
      // (As places_json writes an edge's place.)
      here = text.find("{\"kind\":\"edge\",\"name\":" + json_text(body.edge_name(e)) + "}") != std::string::npos;
    }
    if (!here) {
      continue;
    }
    if (named) {
      return std::nullopt;
    }
    named = g;
  }
  return named;
}

// Groups apart (mitcad#2165): at most this many groups are built one after
// the other (each group is built twice, alone and in turn).
constexpr std::size_t kMostGroupsApart = 6;
// The volume the groups built in turn change the body by matches the sum
// of what each group alone changes it by within this part of the body's
// volume (of 1 mm3 for a smaller body).
constexpr double kGroupsApartVolume = 1.0e-6;

// Whether a point inside edge `a` (at nine points along it) has its foot on
// edge `b` inside `b` (not at an end of it) within `reach`: the two run side
// by side, their roundings on the faces between them within reach of each
// other. Side by side too where a curve cannot be read.
bool side_by_side(const TopoDS_Edge& a, const TopoDS_Edge& b, double reach) {
  try {
    OCC_CATCH_SIGNALS
    double fa = 0.0, la = 0.0, fb = 0.0, lb = 0.0;
    const Handle(Geom_Curve) ca = BRep_Tool::Curve(a, fa, la);
    const Handle(Geom_Curve) cb = BRep_Tool::Curve(b, fb, lb);
    if (ca.IsNull() || cb.IsNull()) {
      return true;
    }
    const double margin = 1.0e-7 * std::max(1.0, std::abs(lb - fb));
    for (int k = 1; k <= 9; ++k) {
      const gp_Pnt p = ca->Value(fa + (la - fa) * k / 10.0);
      GeomAPI_ProjectPointOnCurve foot(p, cb, fb, lb);
      for (int i = 1; i <= foot.NbPoints(); ++i) {
        const double u = foot.Parameter(i);
        if (u > fb + margin && u < lb - margin && foot.Distance(i) <= reach) {
          return true;
        }
      }
    }
    return false;
  } catch (const Standard_Failure&) {
    return true;
  }
}

// The selected edges (`owner`: a set per edge, -1 for none) in groups whose
// roundings cannot meet (mitcad#2165): edges that share a vertex, or that
// run side by side (side_by_side) within twice `contact` (how far a
// rounding reaches its faces from its edge: two roundings that meet on the
// face between them, or take it away together), are one group, and so are
// the groups they join. Finer than independent_edge_groups (mitcad#2161),
// which joins contours on one face within that reach anywhere: the
// vertical edges of a step's upper face and of its lower face come within
// it on the end face they share only end to end, at the step, where their
// roundings end on the step's ledge. The groups in the order `order` (the
// body's edges, seed_order: as the sets list them) gives their first edges,
// each group's edges in that order.
std::vector<std::vector<int>> rounding_groups(const Shape& body, const std::vector<int>& owner,
                                              const std::vector<int>& order, double contact) {
  std::vector<int> edges;
  const int count = std::min(body.edge_count(), static_cast<int>(owner.size()));
  for (const int e : order) {
    if (e >= 0 && e < count && owner[static_cast<std::size_t>(e)] >= 0 &&
        std::find(edges.begin(), edges.end(), e) == edges.end()) {
      edges.push_back(e);
    }
  }
  std::vector<std::size_t> parent(edges.size());
  for (std::size_t i = 0; i < parent.size(); ++i) {
    parent[i] = i;
  }
  const auto root = [&](std::size_t i) {
    while (parent[i] != i) {
      parent[i] = parent[parent[i]];
      i = parent[i];
    }
    return i;
  };
  const double reach = 2.0 * contact * (1.0 + 1.0e-6) + Precision::Confusion();
  std::vector<Bnd_Box> boxes(edges.size());
  for (std::size_t i = 0; i < edges.size(); ++i) {
    BRepBndLib::Add(body.edge(edges[i]), boxes[i]);
    boxes[i].Enlarge(reach);
  }
  for (std::size_t i = 0; i < edges.size(); ++i) {
    const TopoDS_Edge& a = body.edge(edges[i]);
    TopoDS_Vertex a1, a2;
    TopExp::Vertices(a, a1, a2);
    for (std::size_t j = i + 1; j < edges.size(); ++j) {
      if (root(i) == root(j) || boxes[i].IsOut(boxes[j])) {
        continue;
      }
      throw_if_cancelled();
      const TopoDS_Edge& b = body.edge(edges[j]);
      TopoDS_Vertex b1, b2;
      TopExp::Vertices(b, b1, b2);
      const bool shared = (!a1.IsNull() && (a1.IsSame(b1) || a1.IsSame(b2))) ||
                          (!a2.IsNull() && (a2.IsSame(b1) || a2.IsSame(b2)));
      if (shared || side_by_side(a, b, reach) || side_by_side(b, a, reach)) {
        parent[root(j)] = root(i);
      }
    }
  }
  std::vector<std::vector<int>> groups;
  std::map<std::size_t, std::size_t> group_of;
  for (std::size_t i = 0; i < edges.size(); ++i) {
    const std::size_t r = root(i);
    const auto found = group_of.find(r);
    if (found == group_of.end()) {
      group_of.emplace(r, groups.size());
      groups.push_back({edges[i]});
    } else {
      groups[found->second].push_back(edges[i]);
    }
  }
  return groups;
}

double closed_volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1.0e-7, true);
  return props.Mass();
}

// The selected edges (`owner`) built group by group (rounding_groups) at
// their exact size, each group on the result of the ones before, as
// features of a group each build them, where the geometry kernel's build of
// all of them at once has failed and so has the path past narrow faces
// (mitcad#2165: the vertical edges of a step's upper and lower face, each
// pair taking its face away). `exact(on, edges, past_narrow)` builds the
// edges `edges` of a body `on` at their exact size, or throws, with the way
// past the narrow faces after its own try where `past_narrow` says so: not
// for the only group with a face beside it that counts as narrow
// (lone_narrow_group, mitcad#5445), whose way past those faces the build of
// all at once has run already (a rounding of 34 edges past 21 narrow faces,
// in two groups apart, ran that way a second time for its group of 33: 43 s
// more, failing as the first did, before the 0.1 % smaller retry built it).
// The groups in the order `order` gives their
// edges. Kept only where it is the body the build of all at once would be:
// the groups do not change each other's roundings, so that the volume the
// body loses (or gains) in all is the sum of what each group alone takes
// from (or adds to) the body. Null where there are fewer than two groups
// (or more than kMostGroupsApart), a group does not build, or the volumes
// do not add up. With the messages of every group's result. `reach_at`,
// where given, is the reach at each place of an edge past_narrow_faces
// takes (lone_narrow_group, mitcad#5447).
template <class Exact>
ShapePtr groups_apart(const Shape& body, const std::vector<int>& owner, const std::vector<int>& order,
                      double contact, Exact&& exact, const detail::OverflowReachAt* reach_at = nullptr) {
  std::vector<std::vector<int>> groups;
  try {
    OCC_CATCH_SIGNALS
    groups = rounding_groups(body, owner, order, contact);
  } catch (const Standard_Failure&) {
    return nullptr;
  }
  if (groups.size() < 2 || groups.size() > kMostGroupsApart) {
    return nullptr;
  }
  const auto own = [&](const std::vector<int>& group) {
    std::vector<int> selected(owner.size(), -1);
    for (const int edge : group) {
      selected[static_cast<std::size_t>(edge)] = owner[static_cast<std::size_t>(edge)];
    }
    return selected;
  };
  try {
    OCC_CATCH_SIGNALS
    // (The group whose way past the narrow faces is left out, mitcad#5445.)
    const int lone = detail::lone_narrow_group(body, owner, groups, contact, reach_at);
    const double volume = closed_volume(body.occt());
    double alone = 0.0;
    std::vector<ShapePtr> made;
    for (std::size_t g = 0; g < groups.size(); ++g) {
      const bool past_narrow = static_cast<int>(g) != lone;
      const ShapePtr single = exact(body, own(groups[g]), past_narrow);
      if (!single) {
        return nullptr;
      }
      alone += closed_volume(single->occt()) - volume;
      if (g == 0) {
        made.push_back(single);
        continue;
      }
      // (The group's edges on the result so far: every piece of each, as
      // FootCorners' later passes take them.)
      const Shape& on = *made.back();
      std::vector<int> next(static_cast<std::size_t>(on.edge_count()), -1);
      for (const int edge : groups[g]) {
        const std::vector<int> found = pieces_of(body, edge, on);
        if (found.empty()) {
          return nullptr;
        }
        for (const int piece : found) {
          next[static_cast<std::size_t>(piece)] = owner[static_cast<std::size_t>(edge)];
        }
      }
      ShapePtr built = exact(on, next, past_narrow);
      if (!built) {
        return nullptr;
      }
      made.push_back(built);
    }
    ShapePtr result = made.back();
    const double together = closed_volume(result->occt()) - volume;
    if (!(std::abs(together - alone) <= kGroupsApartVolume * std::max(1.0, std::abs(volume)))) {
      return nullptr;
    }
    for (std::size_t k = 0; k + 1 < made.size(); ++k) {
      add_new_messages(*result, *made[k]);
    }
    return result;
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return nullptr;
  }
}

// How far a rounding of constant size reaches along a face of an edge of
// `body` (`owner`: a set per edge, -1 for none): its contact there,
// r tan(a / 2), a the smallest angle between the faces' normals at the
// edge's ends and middle (as largest_contact takes it, the nearest the
// contact comes); none for sets of other sizes, faces folding back on each
// other and where the normals cannot be measured (mitcad#3267, for
// protrusion_in_band). The function refers to its arguments, which must
// outlive it.
detail::SectionReach rounding_contact(const Shape& body, const std::vector<FilletSet>& sets,
                                      const std::vector<int>& owner) {
  return [&body, &sets, &owner](int e, int) -> double {
    const int s = e >= 0 && e < static_cast<int>(owner.size()) ? owner[static_cast<std::size_t>(e)] : -1;
    if (s < 0 || s >= static_cast<int>(sets.size())) {
      return 0.0;
    }
    const FilletSet& set = sets[static_cast<std::size_t>(s)];
    if (set.size != FilletSize::Constant || !(set.radius > 0.0)) {
      return 0.0;
    }
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1]) {
      return 0.0;
    }
    double smallest = 2.0 * kHalfPi;
    try {
      OCC_CATCH_SIGNALS
      for (const double t : {0.0, 0.5, 1.0}) {
        smallest = std::min(smallest,
                            detail::normal_angle(body.edge(e), body.face(faces[0]), body.face(faces[1]), t));
      }
    } catch (const Standard_Failure&) {
      return 0.0;
    } catch (const std::runtime_error&) {
      return 0.0;
    }
    if (!(smallest > 1.0e-3 && smallest < 2.0 * kHalfPi - 1.0e-3)) {
      return 0.0;
    }
    return set.radius * std::tan(smallest / 2.0);
  };
}

// The setbacks asked for at listed corners (mitcad#3952) checked before
// anything is built: each a finite distance above zero, at a vertex listed
// once, of the body, where `corners` (the corners the fillet or chamfer
// sets back, fillet_setback_corners or chamfer_setback_corners) has one.
// Refused in words, placed at the vertex.
void check_asked_setbacks(const Shape& body, const std::vector<CornerSetback>& asked,
                          const std::vector<CornerSetback>& corners, const char* role) {
  for (std::size_t i = 0; i < asked.size(); ++i) {
    const CornerSetback& setback = asked[i];
    const std::vector<ErrorPlace> at{vertex_place(setback.vertex)};
    if (!std::isfinite(setback.distance) || !(setback.distance > 0.0)) {
      char value[64];
      std::snprintf(value, sizeof value, "%g", setback.distance);
      throw std::invalid_argument(placed_error("a corner's setback must be a distance greater than zero",
                                               "the setback at vertex " + setback.vertex +
                                                   " must be a distance greater than zero, got " + value,
                                               at));
    }
    for (std::size_t j = 0; j < i; ++j) {
      if (asked[j].vertex == setback.vertex) {
        throw std::invalid_argument(placed_error("a corner is listed twice in the setbacks",
                                                 "vertex " + setback.vertex + " is listed twice in the setbacks",
                                                 at));
      }
    }
    if (setback.vertex.empty() || body.find_vertices(setback.vertex).size() != 1) {
      throw std::invalid_argument(placed_error("a listed setback corner is not a vertex of the body",
                                               "the setback's vertex " + setback.vertex +
                                                   " is not a vertex of the body",
                                               at));
    }
    const bool corner = std::any_of(corners.begin(), corners.end(), [&setback](const CornerSetback& c) {
      return c.vertex == setback.vertex;
    });
    if (!corner) {
      const std::string role_name(role);
      const std::string said =
          role_name == "fillet"
              ? "the fillet sets no corner back at a listed vertex: setback and curvature continuous corners are "
                "where three or more of its rounded edges meet"
              : "the chamfer has no blend corner at a listed vertex: blend corners are where three or more of its "
                "bevelled edges meet";
      throw std::invalid_argument(
          placed_error(said, said + " (vertex " + setback.vertex + ")", at));
    }
  }
}

// The result of a fillet or chamfer with setbacks asked for at listed
// corners (mitcad#3952): each of them has its patch, <feature>:corner(<vertex>),
// else refused in words.
ShapePtr with_asked_patches(const std::string& feature, const std::vector<CornerSetback>& asked, ShapePtr result) {
  for (const CornerSetback& setback : asked) {
    if (result && result->find_faces(face_name(feature, "corner", setback.vertex)).empty()) {
      throw std::runtime_error(placed_error("the corner a setback is listed for was not built",
                                            "the corner at vertex " + setback.vertex +
                                                ", whose setback is listed, was not built",
                                            {vertex_place(setback.vertex)}));
    }
  }
  return result;
}

// Set while the first pass of a fillet whose sets are all weighted runs
// (weighted_fillet, mitcad#5074): the edges at their exact size alone, as
// fillet()'s first pass over groups of edges builds them (`quick`), none
// of the ways round a failure (the rings, the 0.1 % smaller retry, the
// ways past narrow faces, over the cut-outs, the rounding carried past end
// faces), each of which costs whole builds of the weighted conic.
thread_local bool t_exact_size_pass = false;

class ExactSizePassScope {
public:
  ExactSizePassScope() : m_previous(t_exact_size_pass) { t_exact_size_pass = true; }
  ~ExactSizePassScope() { t_exact_size_pass = m_previous; }
  ExactSizePassScope(const ExactSizePassScope&) = delete;
  ExactSizePassScope& operator=(const ExactSizePassScope&) = delete;

private:
  bool m_previous;
};

// Whether every set of a fillet is a weighted tangent one (weighted).
bool all_sets_weighted(const std::vector<FilletSet>& sets) {
  return !sets.empty() && std::all_of(sets.begin(), sets.end(), [](const FilletSet& set) { return weighted(set); });
}

// A fillet whose sets are all weighted tangent ones (mitcad#5074);
// `run(sets)` is the fillet of `given` with every way round a failure.
// First the edges at their exact size alone (t_exact_size_pass): the
// conics on the bevels of a chamfer, else the kernel's rolling ball re-cut
// with them (round_and_blend). Where that fails, the rolling ball fillet of
// the same edges with every way the circular rounding has (a ball rolled
// off a narrow face onto a face further on, the narrow faces continued,
// the 0.1 % smaller retry, ...), re-cut with the conics
// (detail::reweight_blends): the conic's contact lines are the rolling
// ball's, so where the rolling ball builds and its blends are walked ones
// the re-cut gives the weighted rounding there. Last the weighted fillet
// with every way of its own, whose error stands where nothing builds (a
// refusal of the first pass stands at once). Before, the weighted fillet
// ran every way of its own first, and the rolling ball's ways that only
// take circular roundings never ran: on an imported design a suppressed
// weighted rounding wider than the narrow face beside its edge failed
// after 12 s of tries, five times over, where its rolling ball took 2 s.
template <class Run>
ShapePtr weighted_fillet(const std::string& feature, const Shape& given, const std::vector<FilletSet>& sets,
                         Run&& run) {
  std::exception_ptr exact_failure;
  bool refused = false;
  {
    const TryTime time(feature, "weighted fillet at its exact size");
    const ExactSizePassScope pass;
    try {
      OCC_CATCH_SIGNALS
      return run(sets);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::invalid_argument&) {
      refused = true;
      exact_failure = std::current_exception();
    } catch (...) {
      exact_failure = std::current_exception();
    }
  }
  {
    TryTime time(feature, "weighted fillet re-cut from the rolling ball's with every way");
    try {
      OCC_CATCH_SIGNALS
      std::vector<FilletSet> rolling = sets;
      for (FilletSet& set : rolling) {
        set.weight = 1.0;
      }
      // (Its walked faces kept for the re-cut, t_walked_kept, mitcad#5133.)
      ShapePtr rolled;
      {
        const WalkedKeptScope kept;
        rolled = run(rolling);
      }
      time.mark("the rolling ball built");
      if (rolled) {
        // (Written for a re-run of the re-cut where MITCAD_DRESSUP_DUMP asks.)
        dump_rolled_result(feature, *rolled);
        // Each selected edge's conic; the edges a tangent chain brings in
        // (the rolling ball's chains run on where the weighted sets keep
        // the kernel's) take the one conic all sets share.
        std::map<std::string, detail::BlendSection> kinds;
        std::optional<detail::BlendSection> shared;
        bool one_kind = true;
        const auto kind_of = [](const FilletSet& set) {
          detail::BlendSection kind;
          kind.curvature = false;
          kind.weight = set.weight;
          kind.two_span = set.two_span;
          return kind;
        };
        for (const FilletSet& set : sets) {
          const detail::BlendSection kind = kind_of(set);
          if (!shared) {
            shared = kind;
          } else if (shared->weight != kind.weight || shared->two_span != kind.two_span) {
            one_kind = false;
          }
        }
        const std::vector<int> owner = select_edges(given, sets);
        for (int e = 0; e < given.edge_count() && e < static_cast<int>(owner.size()); ++e) {
          const int s = owner[static_cast<std::size_t>(e)];
          if (s >= 0 && !given.edge_name(e).empty()) {
            kinds[given.edge_name(e)] = kind_of(sets[static_cast<std::size_t>(s)]);
          }
        }
        ShapePtr result =
            detail::reweight_blends(feature, given, *rolled, kinds, one_kind && shared ? &*shared : nullptr);
        result->copy_notes(*rolled);
        return result;
      }
    } catch (const Cancelled&) {
      throw;
    } catch (const Standard_Failure& error) {
      time.mark(std::string("not made: ") + error.what());
    } catch (const std::exception& error) {
      time.mark(std::string("not made: ") + error.what());
    } catch (...) {
      time.mark("not made");
    }
  }
  if (refused) {
    std::rethrow_exception(exact_failure);
  }
  return run(sets);
}

std::string fitting_millimetres(double length);

// (mitcad#5169) Why a fillet that failed could not be built where its
// rounding is larger than its edges allow: on a flat face beside a convex
// edge of its chain (the selection with the tangent chains the sets
// follow), the rolling ball's contact runs parallel to the edge, r tan(a/2)
// in from it (a: the angle between the faces' normals there; r at a right
// angle), and where the edge bends towards the face's inside with a smaller
// radius than that (a pocket's rim round the end of a tongue of material
// between its arms), the contact turns inside out and the rounding crosses
// itself (detail::crossing_bend, as the chamfer's refusal of mitcad#4563).
// The words name the largest radius that fits there, the edge and the flat
// face painted; agents read the edge's name, the reach and the bend. Only
// constant sets are looked at. None where every reach fits, and where the
// geometry kernel cannot tell.
std::optional<std::string> rounding_past_bend(const Shape& given, const std::vector<FilletSet>& sets) {
  try {
    OCC_CATCH_SIGNALS
    const std::vector<int> owner = select_edges(given, sets);
    std::vector<int> chain = owner;
    std::vector<char> follows;
    for (const FilletSet& set : sets) {
      follows.push_back(set.tangent_chain ? 1 : 0);
    }
    detail::follow_tangent_chains(given, chain, follows);
    const auto radius_of = [&](int e) { return constant_radius(sets, chain, e); };
    const std::optional<detail::CrossingBend> bend = detail::crossing_bend(given, chain, [&](int e, int) {
      const double radius = radius_of(e);
      return radius > 0.0 ? radius * reach_per_radius(given, e) : 0.0;
    });
    if (!bend) {
      return std::nullopt;
    }
    const double radius = radius_of(bend->edge);
    if (!(radius > 0.0) || !(bend->reach > 0.0)) {
      return std::nullopt;
    }
    const std::string fits =
        "at most " + fitting_millimetres(radius * bend->radius / bend->reach) + " mm fits";
    const std::vector<std::string>& flat = given.face_names(bend->face);
    std::vector<ErrorPlace> places{edge_place(given.edge_name(bend->edge))};
    if (!flat.empty()) {
      places.push_back(face_place(flat.front()));
    }
    return placed_error("the rounding is larger than the edge's tightest bend: " + fits,
                        "the rounding of " + describe_edge(given, bend->edge) + " reaches " +
                            fitting_millimetres(bend->reach) + " mm along face " +
                            (flat.empty() ? std::string("(unnamed)") : flat.front()) +
                            ", whose edge there bends towards it with a radius of " +
                            fitting_millimetres(bend->radius) + " mm, and would cross itself there; " + fits,
                        places);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    return std::nullopt;
  } catch (const std::exception&) {
    return std::nullopt;
  }
}

// Whether the words a person reads of a fillet's error `text` (its
// message, before the places, after its opening clause "fillet failed; "
// or "fillet: ", which `opening` becomes) are the geometry kernel's raw
// text rather than words (mitcad#5447): empty, or starting with a name of
// the kernel's own, a word with an underscore in it and no lower-case
// start ("TopoDS_Builder::Add", "BRep_API: command not done",
// "ChFi3d_Builder:only 2 faces"). `kernel` becomes that raw text.
bool raw_kernel_text(const std::string& text, std::string& opening, std::string& kernel) {
  const std::string message = error_message(text);
  opening.clear();
  for (const char* start : {"fillet failed; ", "fillet: "}) {
    if (message.compare(0, std::strlen(start), start) == 0) {
      opening = start;
      break;
    }
  }
  kernel = message.substr(opening.size());
  if (kernel.empty()) {
    return !opening.empty();
  }
  const std::string word = kernel.substr(0, kernel.find_first_of(" :"));
  if (word.empty() || word.find('_') == std::string::npos ||
      std::islower(static_cast<unsigned char>(word.front())) != 0) {
    return false;
  }
  return std::all_of(word.begin(), word.end(),
                     [](char c) { return std::isalnum(static_cast<unsigned char>(c)) != 0 || c == '_'; });
}

// A fillet's error whose words are the geometry kernel's raw text
// (raw_kernel_text, mitcad#5447: "fillet: TopoDS_Builder::Add" in the
// panel) said in words instead, the kernel's text in the detail: that the
// geometry kernel cannot build the rounding of the selected edges, those
// edges painted; where their faces meet at a sharp angle somewhere along
// them (under 30 degrees, where a rounding reaches nearly four times its
// radius along them), the sharpest such place, painted, with the angle and
// how far the rounding reaches there. The opening clause stays (the import
// reads it). None where the words are words already.
std::optional<std::string> kernel_text_worded(const Shape& given, const std::vector<FilletSet>& sets,
                                              const std::string& text) {
  std::string opening;
  std::string kernel;
  if (!raw_kernel_text(text, opening, kernel)) {
    return std::nullopt;
  }
  if (opening.empty()) {
    opening = "fillet failed; ";
  }
  std::vector<ErrorPlace> places;
  std::vector<std::string> edges;
  // (The sharpest place: its edge, angle, point and the rounding's reach.)
  int sharp_edge = -1;
  double sharp_angle = 0.0;
  double sharp_reach = 0.0;
  gp_Pnt sharp_point;
  try {
    OCC_CATCH_SIGNALS
    const std::vector<int> owner = select_edges(given, sets);
    for (int e = 0; e < given.edge_count() && e < static_cast<int>(owner.size()); ++e) {
      const int s = owner[static_cast<std::size_t>(e)];
      if (s < 0) {
        continue;
      }
      const std::string& name = given.edge_name(e);
      edges.push_back(name.empty() ? std::string("an unnamed edge") : name);
      if (!name.empty()) {
        places.push_back(edge_place(name));
      }
      const std::array<int, 2> faces = given.edge_faces(e);
      if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1]) {
        continue;
      }
      const double radius = largest_radius(given, sets[static_cast<std::size_t>(s)], e);
      const BRepAdaptor_Curve curve(given.edge(e));
      for (int k = 0; k <= 16; ++k) {
        const double t = k / 16.0;
        double angle = 0.0;
        try {
          angle = detail::normal_angle(given.edge(e), given.face(faces[0]), given.face(faces[1]),
                                       t + (0.5 - t) * 1.0e-3);
        } catch (const std::runtime_error&) {
          continue;
        }
        // (Faces folding back on each other: no finite reach.)
        if (!(angle < 2.0 * kHalfPi - 1.0e-3) || !(angle > sharp_angle)) {
          continue;
        }
        sharp_edge = e;
        sharp_angle = angle;
        sharp_reach = radius * std::tan(angle / 2.0);
        double first = 0.0;
        double last = 0.0;
        BRep_Tool::Range(given.edge(e), first, last);
        sharp_point = curve.Value(first + (last - first) * t);
      }
    }
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    sharp_edge = -1;
  } catch (const std::exception&) {
    sharp_edge = -1;
  }
  std::string listed;
  for (std::size_t i = 0; i < edges.size() && i < 3; ++i) {
    listed += (i == 0 ? "" : ", ") + edges[i];
  }
  if (edges.size() > 3) {
    listed += " and " + std::to_string(edges.size() - 3) + " more";
  }
  std::string message = "the geometry kernel cannot build the rounding of the selected edges";
  std::string named = "the geometry kernel cannot build the rounding of " +
                       (edges.empty() ? std::string("the selected edges")
                                      : (edges.size() == 1 ? "edge " : "edges ") + listed);
  // (Faces meeting under 30 degrees: normals more than 150 apart.)
  const double sharp = 150.0 * kHalfPi / 90.0;
  if (sharp_edge >= 0 && sharp_angle > sharp) {
    char degrees[32];
    std::snprintf(degrees, sizeof degrees, "%.0f", 180.0 - sharp_angle * 90.0 / kHalfPi);
    char point[128];
    std::snprintf(point, sizeof point, "(%.4g, %.4g, %.4g)", sharp_point.X(), sharp_point.Y(), sharp_point.Z());
    const std::string reach = millimetres(sharp_reach);
    message += "; their faces meet at only " + std::string(degrees) +
               " degrees at the painted place, where the rounding reaches " + reach + " mm along them";
    named += "; the faces of " + describe_edge(given, sharp_edge) + " meet at only " + degrees +
              " degrees at point " + point + ", where the rounding reaches " + reach + " mm along them";
    places.clear();
    places.push_back(edge_place(given.edge_name(sharp_edge)));
    places.push_back(point_place(sharp_point));
  }
  return opening + placed_error(message, named + " (the geometry kernel: " + kernel + ")", places);
}

// (mitcad#5723) Whether a fillet's error `text` is one the room on a face
// beside its edges may explain: the corner's failure, the geometry
// kernel's failures along the edges that name no cause of their own, a
// result that ran past the face beside its edge, and the kernel's raw
// text. Refusals that already name what is wrong and what fits stand.
bool wall_may_explain(const std::string& text) {
  std::string opening;
  std::string kernel;
  if (raw_kernel_text(text, opening, kernel)) {
    return true;
  }
  const std::string message = error_message(text);
  static const char* const unexplained[] = {
      "cannot end the rounding",
      "cannot end or join the rounding",
      "cannot join the roundings",
      "finds no start for the rounding",
      "stops part of the way",
      "computation of the rounding",
      "the radius may be too large for the edges",
      "is too large for the face beside its edge",
      "cannot rebuild the body with them",
      "the geometry kernel cannot build the rounding",
  };
  return std::any_of(std::begin(unexplained), std::end(unexplained),
                     [&](const char* words) { return message.find(words) != std::string::npos; });
}

// (mitcad#5723) Why a fillet that failed could not be built where its
// rounding is larger than a face beside its edges leaves room for: the
// rolling ball touches each face r tan(a/2) from the edge (r at a right
// angle), and where the face ends nearer than that at a sharp edge (a
// pocket's wall at its floor, the top at a neighbouring pocket's rim or at
// the body's side; detail::wall_room), the rounding would run past the
// face's end. The words say which: the face ending in an inside corner (as
// a pocket's floor), at an outside edge (as a neighbouring pocket's rim),
// or between the edge and another one rounded with it, how far from the
// edge, and the largest radius that fits there (all the sets' radii scaled
// alike where another rounded edge shares the face). The edge, the face,
// the edge it ends at and the point are painted; agents read the names and
// the geometry kernel's own words (an import reads whether they name a
// vertex). Only constant sets are looked at; only errors that name no
// cause of their own (wall_may_explain). None where every face has the
// room, and where the geometry kernel cannot tell.
std::optional<std::string> rounding_past_wall(const Shape& given, const std::vector<FilletSet>& sets,
                                              const std::string& text) {
  if (!wall_may_explain(text)) {
    return std::nullopt;
  }
  try {
    OCC_CATCH_SIGNALS
    const std::vector<int> owner = select_edges(given, sets);
    std::vector<int> chain = owner;
    std::vector<char> follows;
    for (const FilletSet& set : sets) {
      follows.push_back(set.tangent_chain ? 1 : 0);
    }
    detail::follow_tangent_chains(given, chain, follows);
    const auto radius_of = [&](int e) {
      const int s = chain[static_cast<std::size_t>(e)];
      if (s < 0) {
        return 0.0;
      }
      const FilletSet& set = sets[static_cast<std::size_t>(s)];
      return set.size == FilletSize::Constant ? set.radius : 0.0;
    };
    // The ball's reach along a face beside an edge, at the edge's middle.
    const auto reach = [&](int e, int) {
      const double radius = radius_of(e);
      const std::array<int, 2> faces = given.edge_faces(e);
      if (!(radius > 0.0) || faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1]) {
        return 0.0;
      }
      const double angle = detail::normal_angle(given.edge(e), given.face(faces[0]), given.face(faces[1]), 0.5);
      // (Faces nearly tangent or folded back on each other: none.)
      if (!(angle > 1.0e-3) || !(angle < 3.0)) {
        return 0.0;
      }
      return radius * std::tan(0.5 * angle);
    };
    const std::optional<detail::WallRoom> wall = detail::wall_room(given, chain, reach);
    if (!wall) {
      return std::nullopt;
    }
    const double radius = radius_of(wall->edge);
    const double need = wall->reach + wall->back;
    if (!(radius > 0.0) || !(need > 0.0)) {
      return std::nullopt;
    }
    const std::string fits = "at most " + fitting_millimetres(radius * wall->room / need) + " mm fits";
    const std::string room = fitting_millimetres(wall->room);
    std::string ends;
    std::string ends_named;
    const std::vector<std::string>& face_names = given.face_names(wall->face);
    const std::vector<std::string>& beyond_names = given.face_names(wall->beyond);
    const std::string beyond = beyond_names.empty() ? std::string("an unnamed face") : beyond_names.front();
    if (wall->back > 0.0) {
      ends = "the face is only " + room + " mm wide between the edge and another edge rounded with it";
      ends_named = "is only " + room + " mm wide between it and " + describe_edge(given, wall->boundary) +
                   ", rounded with it and reaching back " + fitting_millimetres(wall->back) + " mm";
    } else if (wall->inside) {
      ends = "the face ends " + room +
             " mm from the edge, where it meets another face in an inside corner (as a pocket's floor)";
      ends_named = "ends " + room + " mm from it at " + describe_edge(given, wall->boundary) +
                   " in an inside corner with the face beyond, " + beyond;
    } else {
      ends = "the face ends " + room +
             " mm from the edge at an outside edge (as a neighbouring pocket's rim or the body's side)";
      ends_named = "ends " + room + " mm from it at " + describe_edge(given, wall->boundary) +
                   ", an outside edge with the face beyond, " + beyond;
    }
    std::vector<ErrorPlace> places{edge_place(given.edge_name(wall->edge))};
    if (!face_names.empty()) {
      places.push_back(face_place(face_names.front()));
    }
    places.push_back(edge_place(given.edge_name(wall->boundary)));
    places.push_back(point_place(wall->end));
    return placed_error("the rounding is larger than the face beside its edge: " + ends + "; " + fits,
                        "the rounding of " + describe_edge(given, wall->edge) + " reaches " +
                            fitting_millimetres(wall->reach) + " mm along face " +
                            (face_names.empty() ? std::string("(unnamed)") : face_names.front()) + ", which " +
                            ends_named + "; " + fits + " (the geometry kernel: " + error_message(text) + ")",
                        places);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    return std::nullopt;
  } catch (const std::exception&) {
    return std::nullopt;
  }
}

// --- Two roundings wider than a narrow face, at its corners (mitcad#5622)

// Two selected edges of a strip whose roundings together reach across it
// (mitcad#5622): a plane face of four edges, `a` and `b` its two straight
// edges that share no vertex, parallel, both convex and of constant radius,
// the faces beyond them planes facing opposite ways (rim_of_parallel_strip),
// and their roundings reaching farther across the face than it is wide
// (each r tan(t / 2) from its edge, t the angle between its faces' normals).
struct OverlappingStrip {
  int face = -1;
  int a = -1;
  int b = -1;
};

std::vector<OverlappingStrip> overlapping_strips(const Shape& body, const std::vector<FilletSet>& sets,
                                                 const std::vector<int>& owner) {
  std::vector<OverlappingStrip> found;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  const detail::EdgeFaces edge_faces(body);
  // How far a selected edge's rounding reaches into its faces; negative
  // where it is not such a rounding.
  const auto reach = [&](int e) {
    if (e < 0 || e >= static_cast<int>(owner.size()) || owner[static_cast<std::size_t>(e)] < 0) {
      return -1.0;
    }
    const FilletSet& set = sets[static_cast<std::size_t>(owner[static_cast<std::size_t>(e)])];
    if (set.size != FilletSize::Constant || shaped(set) || !convex_edge(body, e)) {
      return -1.0;
    }
    const std::vector<int> faces = edge_faces.at(e);
    if (faces.size() != 2 || faces[0] == faces[1]) {
      return -1.0;
    }
    const double angle = detail::normal_angle(body.edge(e), body.face(faces[0]), body.face(faces[1]));
    return angle > 1.0e-3 && angle < 2.0 * kHalfPi - 1.0e-3 ? set.radius * std::tan(angle / 2.0) : -1.0;
  };
  for (int f = 0; f < body.face_count(); ++f) {
    const TopoDS_Face& face = body.face(f);
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
      continue;
    }
    std::vector<int> edges;
    for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
      const int e = body.edge_index(TopoDS::Edge(x.Current()));
      if (e >= 0 && std::find(edges.begin(), edges.end(), e) == edges.end()) {
        edges.push_back(e);
      }
    }
    if (edges.size() != 4) {
      continue;
    }
    for (std::size_t i = 0; i < edges.size(); ++i) {
      for (std::size_t j = i + 1; j < edges.size(); ++j) {
        const int a = edges[i];
        const int b = edges[j];
        TopoDS_Vertex a0, a1, b0, b1;
        TopExp::Vertices(body.edge(a), a0, a1);
        TopExp::Vertices(body.edge(b), b0, b1);
        if (a0.IsSame(b0) || a0.IsSame(b1) || a1.IsSame(b0) || a1.IsSame(b1)) {
          continue;
        }
        const double reach_a = reach(a);
        const double reach_b = reach(b);
        if (reach_a < 0.0 || reach_b < 0.0 || !rim_of_parallel_strip(body, a, owner, faces_of) ||
            !rim_of_parallel_strip(body, b, owner, faces_of)) {
          continue;
        }
        const BRepAdaptor_Curve ca(body.edge(a));
        const BRepAdaptor_Curve cb(body.edge(b));
        if (ca.GetType() != GeomAbs_Line || cb.GetType() != GeomAbs_Line) {
          continue;
        }
        const gp_Lin la = ca.Line();
        const double width = la.Distance(cb.Value(0.5 * (cb.FirstParameter() + cb.LastParameter())));
        if (reach_a + reach_b > width * (1.0 + 1.0e-6)) {
          found.push_back({f, a, b});
        }
      }
    }
  }
  return found;
}

// Whether two selected edges on opposite sides of a plane face of four
// edges (sharing no vertex) are rounded with constant radii that reach in
// across it by different amounts (r tan(t / 2) each, t the angle between
// its faces' normals): where such roundings overlap, they do not meet on
// the face's middle line, so the fillet keeps the contact-line ride for
// them (mitcad#5622; port patch 5622 rides on the middle line wherever
// RideOnContactLines is not asked for). A wall's top 2 wide rounded with
// 1.5 on one side and 0.8 on the other is built as before the middle line
// became the default.
bool unequal_roundings_across_a_face(const Shape& body, const std::vector<FilletSet>& sets,
                                     const std::vector<int>& owner) {
  const detail::EdgeFaces edge_faces(body);
  const auto reach = [&](int e) {
    if (e < 0 || e >= static_cast<int>(owner.size()) || owner[static_cast<std::size_t>(e)] < 0) {
      return -1.0;
    }
    const FilletSet& set = sets[static_cast<std::size_t>(owner[static_cast<std::size_t>(e)])];
    if (set.size != FilletSize::Constant || shaped(set) || !convex_edge(body, e)) {
      return -1.0;
    }
    const std::vector<int> faces = edge_faces.at(e);
    if (faces.size() != 2 || faces[0] == faces[1]) {
      return -1.0;
    }
    const double angle = detail::normal_angle(body.edge(e), body.face(faces[0]), body.face(faces[1]));
    return angle > 1.0e-3 && angle < 2.0 * kHalfPi - 1.0e-3 ? set.radius * std::tan(angle / 2.0) : -1.0;
  };
  for (int f = 0; f < body.face_count(); ++f) {
    const TopoDS_Face& face = body.face(f);
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
      continue;
    }
    std::vector<int> edges;
    for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
      const int e = body.edge_index(TopoDS::Edge(x.Current()));
      if (e >= 0 && std::find(edges.begin(), edges.end(), e) == edges.end()) {
        edges.push_back(e);
      }
    }
    if (edges.size() != 4) {
      continue;
    }
    for (std::size_t i = 0; i < edges.size(); ++i) {
      for (std::size_t j = i + 1; j < edges.size(); ++j) {
        TopoDS_Vertex a0, a1, b0, b1;
        TopExp::Vertices(body.edge(edges[i]), a0, a1);
        TopExp::Vertices(body.edge(edges[j]), b0, b1);
        if (a0.IsSame(b0) || a0.IsSame(b1) || a1.IsSame(b0) || a1.IsSame(b1)) {
          continue;
        }
        const double reach_a = reach(edges[i]);
        const double reach_b = reach(edges[j]);
        if (reach_a > 0.0 && reach_b > 0.0 && std::abs(reach_a - reach_b) > 1.0e-9 * std::max(reach_a, reach_b)) {
          return true;
        }
      }
    }
  }
  return false;
}

// Set on this thread while strips_rounded_apart builds its groups.
thread_local bool t_strips_apart = false;

// A boolean (`Operation`: BRepAlgoAPI_Common, _Cut or _Fuse) of the first
// solid with the others, each on a copy (a boolean writes into its
// inputs), the faces' names carried through from each (a face several
// kept, the plate's top, gets each name once); `fuzzy` the boolean's fuzzy
// value, 0 for none, `glue` its glue option. Null where it is not built or
// is not closed solids.
template <class Operation>
ShapePtr combined_named(const std::vector<ShapePtr>& parts, double fuzzy, BOPAlgo_GlueEnum glue) {
  try {
    OCC_CATCH_SIGNALS
    std::vector<TopoDS_Shape> inputs;
    for (const ShapePtr& part : parts) {
      inputs.push_back(part->occt());
    }
    const detail::InputCopy copy(inputs);
    Operation operation;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(copy.shape(0));
    NCollection_List<TopoDS_Shape> tools;
    for (std::size_t i = 1; i < parts.size(); ++i) {
      tools.Append(copy.shape(i));
    }
    operation.SetArguments(arguments);
    operation.SetTools(tools);
    if (fuzzy > 0.0) {
      operation.SetFuzzyValue(fuzzy);
    }
    operation.SetGlue(glue);
    operation.Build();
    if (!operation.IsDone() || operation.HasErrors() || !closed_solids(operation.Shape())) {
      return nullptr;
    }
    detail::FaceNamer namer(operation.Shape());
    for (std::size_t i = 0; i < parts.size(); ++i) {
      namer.carry(operation, *parts[i], copy, static_cast<int>(i));
    }
    namer.edit_names([](const TopoDS_Face&, NameList& names) {
      NameList once;
      for (const std::string& name : names) {
        if (std::find(once.begin(), once.end(), name) == once.end()) {
          once.push_back(name);
        }
      }
      names = std::move(once);
    });
    namer.finish();
    return namer.shape();
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    return nullptr;
  } catch (const std::exception&) {
    return nullptr;
  }
}

// The common of two solids built apart (mitcad#5622; combined_named).
ShapePtr common_named(const ShapePtr& a, const ShapePtr& b, double fuzzy) {
  return combined_named<BRepAlgoAPI_Common>({a, b}, fuzzy, BOPAlgo_GlueOff);
}

// --- A strip's pointed section swept round a rounded corner (mitcad#5637)

// The non-degenerate edges at each vertex of a body.
using EdgesAtVertex =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// The two strips (indices into `strips`) that the selected edge `e` joins
// as an upright edge rounded with them (mitcad#5637): a straight convex
// edge between the faces of two different strips, at each of whose two
// vertices exactly three edges meet: `e`, a rim of the one strip and a rim
// of the other (a plate's upright edge between two sides whose top and
// bottom rims are rounded wider than the sides: every edge at both its
// corners rounded). Empty otherwise.
std::optional<std::pair<std::size_t, std::size_t>> upright_between_strips(
    const Shape& given, int e, const std::vector<OverlappingStrip>& strips, const detail::EdgeFaces& edge_faces,
    const EdgesAtVertex& edges_at) {
  const std::vector<int> faces = edge_faces.at(e);
  if (faces.size() != 2 || faces[0] == faces[1]) {
    return std::nullopt;
  }
  std::optional<std::size_t> one;
  std::optional<std::size_t> other;
  for (std::size_t k = 0; k < strips.size(); ++k) {
    if (strips[k].face == faces[0]) {
      one = k;
    } else if (strips[k].face == faces[1]) {
      other = k;
    }
  }
  if (!one || !other || *one == *other) {
    return std::nullopt;
  }
  const TopoDS_Edge& edge = given.edge(e);
  if (BRepAdaptor_Curve(edge).GetType() != GeomAbs_Line || !convex_edge(given, e)) {
    return std::nullopt;
  }
  TopoDS_Vertex v0;
  TopoDS_Vertex v1;
  TopExp::Vertices(edge, v0, v1);
  if (v0.IsNull() || v1.IsNull() || v0.IsSame(v1)) {
    return std::nullopt;
  }
  const auto rim_of = [&](std::size_t k, int o) { return o == strips[k].a || o == strips[k].b; };
  for (const TopoDS_Vertex& v : {v0, v1}) {
    if (!edges_at.Contains(v)) {
      return std::nullopt;
    }
    std::vector<int> at;
    for (const TopoDS_Shape& shape : edges_at.FindFromKey(v)) {
      const int o = given.edge_index(TopoDS::Edge(shape));
      if (o >= 0 && !BRep_Tool::Degenerated(TopoDS::Edge(shape)) && std::find(at.begin(), at.end(), o) == at.end()) {
        at.push_back(o);
      }
    }
    if (at.size() != 3 || std::find(at.begin(), at.end(), e) == at.end() ||
        std::none_of(at.begin(), at.end(), [&](int o) { return rim_of(*one, o); }) ||
        std::none_of(at.begin(), at.end(), [&](int o) { return rim_of(*other, o); })) {
      return std::nullopt;
    }
  }
  return std::make_pair(*one, *other);
}

// The sets of a fillet with only the given edges of the body, each set
// keeping its own values.
std::vector<FilletSet> sets_with_only(const Shape& given, const std::vector<FilletSet>& sets,
                                      const std::vector<int>& owner, const std::vector<int>& edges) {
  std::vector<FilletSet> own;
  for (std::size_t s = 0; s < sets.size(); ++s) {
    FilletSet set = sets[s];
    set.edges.clear();
    set.faces.clear();
    for (const int e : edges) {
      if (owner[static_cast<std::size_t>(e)] == static_cast<int>(s)) {
        set.edges.push_back(given.edge_name(e));
      }
    }
    if (!set.edges.empty()) {
      own.push_back(std::move(set));
    }
  }
  return own;
}

// With MITCAD_DRESSUP_TRACE: why a chain of strips is not built as
// strip_chain_rounded builds it, or that it was (mitcad#5637).
void chain_trace(const std::string& what) { fillet_trace("(strip chain)", what); }

// OCCT's offset of a whole body with offsets of its own on some faces and
// none on the others (BRepOffset_MakeOffset::SetOffsetOnFace), the faces
// beside them extended or shortened to meet them (intersection joins); a
// MakeShape, so that its history carries the faces' names.
class OffsetWithWallsPushed : public BRepOffsetAPI_MakeOffsetShape {
public:
  void make(const TopoDS_Shape& solid, const std::vector<std::pair<TopoDS_Face, double>>& own) {
    NotDone();
    myLastUsedAlgo = OffsetAlgo_JOIN;
    myOffsetShape.Initialize(solid, 0.0, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    for (const auto& [face, distance] : own) {
      myOffsetShape.SetOffsetOnFace(face, distance);
    }
    myOffsetShape.MakeOffsetShape(Message_ProgressRange());
    if (!myOffsetShape.IsDone()) {
      return;
    }
    myShape = myOffsetShape.Shape();
    Done();
  }
};

// The body with the faces `pushed` (by index) moved out of the material by
// their distances, every other face staying on its surface, extended or
// shortened to meet them; the faces keep their names. Null where the
// kernel's offset gives no single closed solid.
ShapePtr faces_pushed_out(const Shape& body, const std::vector<std::pair<int, double>>& pushed) {
  const ShapePtr copy = detail::working_copy(body);
  TopoDS_Shape solid;
  int solids = 0;
  for (TopExp_Explorer x(copy->occt(), TopAbs_SOLID); x.More(); x.Next()) {
    solid = x.Current();
    ++solids;
  }
  if (solids != 1) {
    chain_trace("faces pushed out: the body has " + std::to_string(solids) + " solids");
    return nullptr;
  }
  std::vector<std::pair<TopoDS_Face, double>> own;
  for (const auto& [face, distance] : pushed) {
    own.emplace_back(copy->face(face), distance);
  }
  OffsetWithWallsPushed maker;
  maker.make(solid, own);
  if (!maker.IsDone() || maker.Shape().IsNull()) {
    chain_trace("faces pushed out: the kernel's offset is not done (BRepOffset_Error " +
                std::to_string(static_cast<int>(maker.MakeOffset().Error())) + ")");
    return nullptr;
  }
  TopoDS_Shape result;
  int made = 0;
  for (TopExp_Explorer x(maker.Shape(), TopAbs_SOLID); x.More(); x.Next()) {
    result = x.Current();
    ++made;
  }
  if (made != 1 || !closed_solids(result)) {
    chain_trace("faces pushed out: the offset gives " + std::to_string(made) + " solids" +
                (made == 1 ? " (not closed)" : ""));
    return nullptr;
  }
  // The offset gives each face's image as generated from it (a face kept as
  // it was, OCCT port patch 5946, is its own; every other face is
  // rebuilt on its offset surface, also those offset by 0; its Modified is
  // only for the faces a thick solid removes), so the names go through both
  // lists; a face kept as it was keeps its names.
  detail::FaceNamer namer(result);
  int unnamed = 0;
  for (int f = 0; f < copy->face_count(); ++f) {
    const TopoDS_Face& face = copy->face(f);
    bool carried = false;
    for (const TopoDS_Shape& image : maker.Generated(face)) {
      if (image.ShapeType() == TopAbs_FACE && namer.contains(image)) {
        namer.add(image, copy->face_names(f), -1);
        carried = true;
      }
    }
    for (const TopoDS_Shape& image : maker.Modified(face)) {
      if (image.ShapeType() == TopAbs_FACE && namer.contains(image)) {
        namer.add(image, copy->face_names(f), -1);
        carried = true;
      }
    }
    if (!carried && namer.contains(face)) {
      namer.add(face, copy->face_names(f), -1);
      carried = true;
    }
    unnamed += carried ? 0 : 1;
  }
  if (unnamed > 0) {
    chain_trace("faces pushed out: " + std::to_string(unnamed) + " faces of the body without an image");
  }
  namer.finish();
  return namer.shape();
}

// The faces of the body that hold the name.
std::vector<int> faces_named(const Shape& body, const std::string& name) {
  return name.empty() ? std::vector<int>() : body.find_faces(name);
}

// The smallest share by which the radius of an upright edge's rounding
// must exceed how far the rims' roundings reach in from the strips' middle
// lines (the torus round the corner keeps a major radius): below it the
// corner is too near a ball's (mitcad#5637).
constexpr double kChainMajorFloor = 1.0e-5;
// The fuzzy value the two halves of a chain are intersected with where
// they do not intersect exactly (their roundings cross on the middle
// line, in mm).
constexpr double kChainFuzzy = 1.0e-6;

// A chain of strips rounded wider than themselves whose rims meet at
// corners where every edge is rounded (mitcad#5637, the owner's decision 3
// of mitcad#5622): the pointed section swept round the rounded corner.
// `chain` are the strips (indices into `strips`), `uprights` the selected
// edges joining them (upright_between_strips). Each strip lies at right
// angles between two parallel planes, the same two for the whole chain (a
// plate's top and bottom, t apart); the rims along one plane are rounded
// with one radius r > t / 2, whose ball, tangent to that plane, passes
// through the strip's middle line d = sqrt(r^2 - (r - t / 2)^2) in from
// the strip; each upright is rounded with a radius R > d.
//
// Built exactly, of OCCT's own roundings: the uprights are rounded first
// (`round` on the body), so that the strips and their roundings are one
// chain of faces between the planes. For each plane, a copy of that body
// has the chain's faces pushed out by r - d and the other plane by r
// (faces_pushed_out: the faces between extended), and its rims along the
// plane are rounded with r: an ordinary rounding of a tangent chain whose
// ball is that of the pointed section, tangent to the plane d in from the
// strip and through its middle line, round each corner a torus of major
// radius R - d about the upright's axis. The two are intersected
// (common_named): their roundings cross on the middle line, every face of
// the chain between them vanishes, and the material pushed out lies
// outside the other; the result has the pointed section along every strip
// of the chain, swept round its corners (on a plate 2 thick rounded with 2,
// torus patches of major radius 2 - sqrt(3) = 0.268 meeting in a circle on
// the middle plane, a 0.268 mm quarter circle left on the top), the same
// in either order of the edges. Null where the chain is not of that kind or
// a step is not built cleanly.
template <class Round>
ShapePtr strip_chain_rounded(const Shape& given, const std::vector<FilletSet>& sets, const std::vector<int>& owner,
                             const std::vector<OverlappingStrip>& strips, const std::vector<std::size_t>& chain,
                             const std::vector<int>& uprights, Round&& round) {
  constexpr double kAngular = 1.0e-6;
  if (chain.empty() || uprights.empty()) {
    chain_trace("no strips or no uprights");
    return nullptr;
  }
  // Which plane each rim runs along (0 or 1): the rims at an upright's
  // vertex along the same, a strip's two rims along different ones.
  std::map<int, int> side;
  side[strips[chain.front()].a] = 0;
  side[strips[chain.front()].b] = 1;
  std::vector<std::pair<int, int>> alike;
  for (const int u : uprights) {
    TopoDS_Vertex v0;
    TopoDS_Vertex v1;
    TopExp::Vertices(given.edge(u), v0, v1);
    for (const TopoDS_Vertex& v : {v0, v1}) {
      std::vector<int> rims;
      for (const std::size_t k : chain) {
        for (const int rim : {strips[k].a, strips[k].b}) {
          TopoDS_Vertex r0;
          TopoDS_Vertex r1;
          TopExp::Vertices(given.edge(rim), r0, r1);
          if (r0.IsSame(v) || r1.IsSame(v)) {
            rims.push_back(rim);
          }
        }
      }
      if (rims.size() != 2) {
        chain_trace("an upright's corner with " + std::to_string(rims.size()) + " rims of the chain");
        return nullptr;
      }
      alike.emplace_back(rims[0], rims[1]);
    }
  }
  for (std::size_t round_trip = 0; round_trip <= chain.size(); ++round_trip) {
    const auto take = [&](int from, int to, bool same) {
      const auto known = side.find(from);
      if (known == side.end()) {
        return true;
      }
      const int wanted = same ? known->second : 1 - known->second;
      const auto there = side.find(to);
      if (there == side.end()) {
        side[to] = wanted;
        return true;
      }
      return there->second == wanted;
    };
    for (const std::size_t k : chain) {
      if (!take(strips[k].a, strips[k].b, false) || !take(strips[k].b, strips[k].a, false)) {
        chain_trace("a strip's rims on the same side");
        return nullptr;
      }
    }
    for (const auto& [x, y] : alike) {
      if (!take(x, y, true) || !take(y, x, true)) {
        chain_trace("the rims at an upright's corners on different sides");
        return nullptr;
      }
    }
  }
  // The plane beyond each side's rims (one face for all of them), and the
  // radius of each side's rims (one for all of them).
  const detail::EdgeFaces edge_faces(given);
  int beyond[2] = {-1, -1};
  double radius[2] = {0.0, 0.0};
  for (const std::size_t k : chain) {
    for (const int rim : {strips[k].a, strips[k].b}) {
      const auto labelled = side.find(rim);
      if (labelled == side.end()) {
        chain_trace("a rim not given a side");
        return nullptr;
      }
      const int s = labelled->second;
      const std::vector<int> faces = edge_faces.at(rim);
      if (faces.size() != 2) {
        chain_trace("a rim not between two faces");
        return nullptr;
      }
      const int other = faces[0] == strips[k].face ? faces[1] : faces[0];
      if (beyond[s] >= 0 && beyond[s] != other) {
        chain_trace("the rims along one plane not on one face");
        return nullptr;
      }
      beyond[s] = other;
      const double r = sets[static_cast<std::size_t>(owner[static_cast<std::size_t>(rim)])].radius;
      if (radius[s] > 0.0 && std::abs(radius[s] - r) > 1.0e-9) {
        chain_trace("the rims along one plane of different radii");
        return nullptr;
      }
      radius[s] = r;
    }
  }
  if (beyond[0] < 0 || beyond[1] < 0 || beyond[0] == beyond[1]) {
    chain_trace("no two faces beyond the rims");
    return nullptr;
  }
  const BRepAdaptor_Surface top(given.face(beyond[0]), false);
  const BRepAdaptor_Surface bottom(given.face(beyond[1]), false);
  if (top.GetType() != GeomAbs_Plane || bottom.GetType() != GeomAbs_Plane ||
      !top.Plane().Axis().IsParallel(bottom.Plane().Axis(), kAngular)) {
    chain_trace("the faces beyond the rims not parallel planes");
    return nullptr;
  }
  const gp_Dir normal = top.Plane().Axis().Direction();
  const double thickness = top.Plane().Distance(bottom.Plane().Location());
  if (thickness <= Precision::Confusion()) {
    chain_trace("the planes coincide");
    return nullptr;
  }
  // The strips at right angles to the planes, the uprights along their
  // normal.
  for (const std::size_t k : chain) {
    const BRepAdaptor_Surface strip(given.face(strips[k].face), false);
    if (strip.GetType() != GeomAbs_Plane || std::abs(strip.Plane().Axis().Direction().Dot(normal)) > kAngular) {
      chain_trace("a strip not at right angles to the planes");
      return nullptr;
    }
  }
  double reach_in = 0.0;
  double push[2] = {0.0, 0.0};
  for (int s = 0; s < 2; ++s) {
    const double r = radius[s];
    if (r <= 0.5 * thickness * (1.0 + 1.0e-6)) {
      chain_trace("a rim's radius not above half the strip's width");
      return nullptr;
    }
    const double d = std::sqrt(r * r - (r - 0.5 * thickness) * (r - 0.5 * thickness));
    push[s] = r - d;
    reach_in = std::max(reach_in, d);
  }
  for (const int u : uprights) {
    const BRepAdaptor_Curve line(given.edge(u));
    const FilletSet& set = sets[static_cast<std::size_t>(owner[static_cast<std::size_t>(u)])];
    if (line.GetType() != GeomAbs_Line || !line.Line().Direction().IsParallel(normal, kAngular) ||
        set.radius - reach_in <= kChainMajorFloor * std::max(1.0, set.radius)) {
      chain_trace("an upright not along the planes' normal or its radius not above how far the rims reach in");
      return nullptr;
    }
  }
  // The uprights rounded first: the strips and those roundings one chain
  // of faces between the planes.
  ShapePtr rounded = round(given, sets_with_only(given, sets, owner, uprights));
  if (!rounded || !closed_solids(rounded->occt())) {
    chain_trace("the uprights' rounding not built");
    return nullptr;
  }
  const Shape& body = *rounded;
  std::set<std::string> given_names;
  for (int f = 0; f < given.face_count(); ++f) {
    for (const std::string& name : given.face_names(f)) {
      given_names.insert(name);
    }
  }
  // The chain's faces there: the strips' faces and the faces the uprights'
  // rounding made beside them.
  std::vector<int> walls;
  for (const std::size_t k : chain) {
    const std::vector<int> found = faces_named(body, detail::primary_name(given, strips[k].face));
    if (found.empty()) {
      chain_trace("a strip's face not found after the uprights' rounding");
      return nullptr;
    }
    for (const int f : found) {
      if (std::find(walls.begin(), walls.end(), f) == walls.end()) {
        walls.push_back(f);
      }
    }
  }
  {
    const std::vector<int> strip_walls = walls;
    const detail::EdgeFaces body_edge_faces(body);
    for (int e = 0; e < body.edge_count(); ++e) {
      const std::vector<int> faces = body_edge_faces.at(e);
      if (faces.size() != 2) {
        continue;
      }
      for (int i = 0; i < 2; ++i) {
        const int beside = faces[static_cast<std::size_t>(1 - i)];
        if (std::find(strip_walls.begin(), strip_walls.end(), faces[static_cast<std::size_t>(i)]) ==
                strip_walls.end() ||
            std::find(walls.begin(), walls.end(), beside) != walls.end()) {
          continue;
        }
        const NameList& names = body.face_names(beside);
        if (std::none_of(names.begin(), names.end(),
                         [&](const std::string& name) { return given_names.count(name) > 0; })) {
          walls.push_back(beside);
        }
      }
    }
  }
  if (walls.size() < chain.size() + uprights.size()) {
    chain_trace("walls after the uprights' rounding: " + std::to_string(walls.size()) + " for " + std::to_string(chain.size()) + " strips and " + std::to_string(uprights.size()) + " uprights");
    return nullptr;
  }
  std::vector<std::string> named_walls;
  for (const int f : walls) {
    named_walls.push_back(detail::primary_name(body, f));
  }
  const std::string plane_names[2] = {detail::primary_name(given, beyond[0]), detail::primary_name(given, beyond[1])};
  int planes[2] = {-1, -1};
  for (int s = 0; s < 2; ++s) {
    const std::vector<int> found = faces_named(body, plane_names[s]);
    if (found.size() != 1) {
      chain_trace("plane " + std::to_string(s) + " found " + std::to_string(found.size()) + " times after the uprights' rounding");
      return nullptr;
    }
    planes[s] = found.front();
  }
  // Each side: the chain's faces pushed out by r - d and the other plane
  // by r, the rims along this plane rounded with r.
  ShapePtr halves[2];
  for (int s = 0; s < 2; ++s) {
    std::vector<std::pair<int, double>> pushed;
    for (const int f : walls) {
      pushed.emplace_back(f, push[s]);
    }
    pushed.emplace_back(planes[1 - s], radius[s]);
    const ShapePtr out = faces_pushed_out(body, pushed);
    if (!out) {
      chain_trace("the faces of the chain not pushed out for plane " + std::to_string(s));
      return nullptr;
    }
    const std::vector<int> plane = faces_named(*out, plane_names[s]);
    std::vector<int> out_walls;
    for (const std::string& name : named_walls) {
      for (const int f : faces_named(*out, name)) {
        out_walls.push_back(f);
      }
    }
    if (plane.size() != 1 || out_walls.empty()) {
      chain_trace("the pushed body's plane or walls not found by name (" + std::to_string(plane.size()) + " on the plane, " + std::to_string(out_walls.size()) + " among the walls)");
      return nullptr;
    }
    std::vector<std::string> rims;
    const detail::EdgeFaces out_edge_faces(*out);
    for (int e = 0; e < out->edge_count(); ++e) {
      const std::vector<int> faces = out_edge_faces.at(e);
      if (faces.size() == 2 &&
          ((faces[0] == plane.front() &&
            std::find(out_walls.begin(), out_walls.end(), faces[1]) != out_walls.end()) ||
           (faces[1] == plane.front() &&
            std::find(out_walls.begin(), out_walls.end(), faces[0]) != out_walls.end())) &&
          !out->edge_name(e).empty()) {
        rims.push_back(out->edge_name(e));
      }
    }
    if (rims.empty()) {
      chain_trace("no rims found along plane " + std::to_string(s) + " on the pushed body");
      return nullptr;
    }
    int a_rim = -1;
    for (const auto& [rim, rim_side] : side) {
      if (rim_side == s) {
        a_rim = rim;
        break;
      }
    }
    FilletSet set = sets[static_cast<std::size_t>(owner[static_cast<std::size_t>(a_rim)])];
    set.edges = rims;
    set.faces.clear();
    set.radius = radius[s];
    halves[s] = round(*out, std::vector<FilletSet>{set});
    if (!halves[s] || !closed_solids(halves[s]->occt())) {
      chain_trace("the rims along plane " + std::to_string(s) + " not rounded on the pushed body");
      return nullptr;
    }
  }
  // The two intersected: exactly, else within a micrometre's thousandth.
  ShapePtr together = common_named(halves[0], halves[1], 0.0);
  if (!together || !BRepCheck_Analyzer(together->occt(), true, true).IsValid()) {
    chain_trace(std::string("the halves' exact common ") + (together ? "not valid" : "not built") +
                "; with the fuzzy value");
    together = common_named(halves[0], halves[1], kChainFuzzy);
  }
  chain_trace(together ? "built" : "the halves' common not built");
  return together;
}

// --- A strip whose rims run on into earlier roundings (mitcad#5981)

// With MITCAD_DRESSUP_TRACE: why a strip whose rims run on into earlier
// roundings is not built as strip_running_on_rounded builds it, or that it
// was (mitcad#5981).
void running_on_trace(const std::string& what) { fillet_trace("(strip running on)", what); }

// With MITCAD_DRESSUP_TRACE: the body's volume and each face's surface
// (a plane by its normal and its distance from the origin, a cylinder,
// torus or sphere by its axis and radii, others by their type), so that a
// trace shows which surface of a step lies off the exact construction.
void running_on_surfaces(const Shape& body, const std::string& step) {
  if (!detail::chamfer_trace_on()) {
    return;
  }
  GProp_GProps props;
  BRepGProp::VolumeProperties(body.occt(), props);
  char line[320];
  std::snprintf(line, sizeof line, "%s: volume %.6f, %d faces", step.c_str(), props.Mass(), body.face_count());
  running_on_trace(line);
  const auto xyz = [](const gp_XYZ& p) {
    char text[96];
    std::snprintf(text, sizeof text, "(%.7f %.7f %.7f)", p.X(), p.Y(), p.Z());
    return std::string(text);
  };
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f), true);
    std::string what;
    switch (surface.GetType()) {
    case GeomAbs_Plane: {
      const gp_Pln plane = surface.Plane();
      const gp_XYZ normal = plane.Axis().Direction().XYZ();
      std::snprintf(line, sizeof line, "plane normal %s at %.7f", xyz(normal).c_str(),
                    normal.Dot(plane.Location().XYZ()));
      what = line;
      break;
    }
    case GeomAbs_Cylinder: {
      const gp_Cylinder cylinder = surface.Cylinder();
      std::snprintf(line, sizeof line, "cylinder radius %.7f axis %s through %s", cylinder.Radius(),
                    xyz(cylinder.Axis().Direction().XYZ()).c_str(), xyz(cylinder.Location().XYZ()).c_str());
      what = line;
      break;
    }
    case GeomAbs_Torus: {
      const gp_Torus torus = surface.Torus();
      std::snprintf(line, sizeof line, "torus %.7f / %.7f axis %s about %s", torus.MajorRadius(), torus.MinorRadius(),
                    xyz(torus.Axis().Direction().XYZ()).c_str(), xyz(torus.Location().XYZ()).c_str());
      what = line;
      break;
    }
    case GeomAbs_Sphere: {
      const gp_Sphere sphere = surface.Sphere();
      std::snprintf(line, sizeof line, "sphere radius %.7f about %s", sphere.Radius(),
                    xyz(sphere.Location().XYZ()).c_str());
      what = line;
      break;
    }
    default:
      what = "surface type " + std::to_string(static_cast<int>(surface.GetType()));
      break;
    }
    Bnd_Box box;
    BRepBndLib::AddOptimal(body.face(f), box, false, false);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    if (!box.IsVoid()) {
      box.Get(x0, y0, z0, x1, y1, z1);
    }
    std::snprintf(line, sizeof line, "  face %d %s: %s, box %s %s", f,
                  detail::primary_name(body, f).empty() ? "(new)" : detail::primary_name(body, f).c_str(),
                  what.c_str(), xyz(gp_XYZ(x0, y0, z0)).c_str(), xyz(gp_XYZ(x1, y1, z1)).c_str());
    running_on_trace(line);
  }
}

// A plane face whose two selected straight rims are rounded wider than it
// (mitcad#5981), where each rim's tangent chain runs on along the face into
// arcs it shares with earlier roundings: the rims of a plate's side1
// rounded with Tangent Chain on after the rims of side0 were rounded wider
// than the plate, so that side1 has five edges (its two arcs meet in a
// point where side0's roundings meet) and is no OverlappingStrip. `rim`
// are the two selected edges, `beyond` for each the faces beyond its chain
// (the plane beyond the rim first, then the arcs' cylinders), `thickness`
// the distance between the two planes, `radius` the rims' one radius.
struct StripRunningOn {
  int face = -1;
  int rim[2] = {-1, -1};
  std::vector<int> beyond[2];
  double thickness = 0.0;
  double radius = 0.0;
};

// The strip of StripRunningOn the selection rounds, or none: exactly two
// selected edges, straight, convex, of constant sets of one radius with
// Tangent Chain on, both on one plane face at right angles to the two
// parallel planes beyond them, the radius above half the planes' distance;
// each rim's tangent chain (detail::follow_tangent_chains) disjoint from
// the other's, every edge of it past the rim an arc on the face whose
// other face is a cylinder about an axis along the face's normal with a
// radius of at least the rims' (the ball fits in it), at least one such
// arc in all.
std::optional<StripRunningOn> strip_running_on(const Shape& given, const std::vector<FilletSet>& sets,
                                               const std::vector<int>& owner) {
  constexpr double kAngular = 1.0e-6;
  std::vector<int> selected;
  for (std::size_t e = 0; e < owner.size(); ++e) {
    if (owner[e] >= 0) {
      selected.push_back(static_cast<int>(e));
    }
  }
  if (selected.size() != 2) {
    return std::nullopt;
  }
  for (const int e : selected) {
    const FilletSet& set = sets[static_cast<std::size_t>(owner[static_cast<std::size_t>(e)])];
    if (set.size != FilletSize::Constant || shaped(set) || !set.tangent_chain ||
        BRepAdaptor_Curve(given.edge(e)).GetType() != GeomAbs_Line || !convex_edge(given, e)) {
      return std::nullopt;
    }
  }
  const double radius = sets[static_cast<std::size_t>(owner[static_cast<std::size_t>(selected[0])])].radius;
  if (std::abs(sets[static_cast<std::size_t>(owner[static_cast<std::size_t>(selected[1])])].radius - radius) >
      1.0e-9 * std::max(1.0, radius)) {
    return std::nullopt;
  }
  TopoDS_Vertex a0, a1, b0, b1;
  TopExp::Vertices(given.edge(selected[0]), a0, a1);
  TopExp::Vertices(given.edge(selected[1]), b0, b1);
  if (a0.IsSame(b0) || a0.IsSame(b1) || a1.IsSame(b0) || a1.IsSame(b1)) {
    return std::nullopt;
  }
  // The face both rims lie on, a plane, and the face beyond each.
  const detail::EdgeFaces edge_faces(given);
  const std::vector<int> faces_a = edge_faces.at(selected[0]);
  const std::vector<int> faces_b = edge_faces.at(selected[1]);
  if (faces_a.size() != 2 || faces_b.size() != 2 || faces_a[0] == faces_a[1] || faces_b[0] == faces_b[1]) {
    return std::nullopt;
  }
  StripRunningOn found;
  for (const int f : faces_a) {
    if (std::find(faces_b.begin(), faces_b.end(), f) != faces_b.end()) {
      found.face = f;
    }
  }
  if (found.face < 0) {
    return std::nullopt;
  }
  const BRepAdaptor_Surface strip(given.face(found.face), false);
  if (strip.GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  const gp_Dir strip_normal = strip.Plane().Axis().Direction();
  found.radius = radius;
  bool runs_on = false;
  std::vector<int> chain_edges[2];
  for (int s = 0; s < 2; ++s) {
    const int rim = selected[static_cast<std::size_t>(s)];
    found.rim[s] = rim;
    const std::vector<int>& faces = s == 0 ? faces_a : faces_b;
    found.beyond[s].push_back(faces[0] == found.face ? faces[1] : faces[0]);
    // The rim's own tangent chain.
    std::vector<int> chain(owner.size(), -1);
    chain[static_cast<std::size_t>(rim)] = 0;
    detail::follow_tangent_chains(given, chain, std::vector<char>{1});
    for (std::size_t e = 0; e < chain.size(); ++e) {
      if (chain[e] < 0) {
        continue;
      }
      chain_edges[s].push_back(static_cast<int>(e));
      if (static_cast<int>(e) == rim) {
        continue;
      }
      const std::vector<int> on = edge_faces.at(static_cast<int>(e));
      if (on.size() != 2 || on[0] == on[1] || (on[0] != found.face && on[1] != found.face)) {
        return std::nullopt;
      }
      const int other = on[0] == found.face ? on[1] : on[0];
      const BRepAdaptor_Surface beside(given.face(other), false);
      if (BRepAdaptor_Curve(given.edge(static_cast<int>(e))).GetType() != GeomAbs_Circle ||
          beside.GetType() != GeomAbs_Cylinder ||
          !beside.Cylinder().Axis().Direction().IsParallel(strip_normal, kAngular) ||
          beside.Cylinder().Radius() < radius * (1.0 - 1.0e-9) || !convex_edge(given, static_cast<int>(e))) {
        return std::nullopt;
      }
      if (std::find(found.beyond[s].begin(), found.beyond[s].end(), other) == found.beyond[s].end()) {
        found.beyond[s].push_back(other);
      }
      runs_on = true;
    }
  }
  if (!runs_on) {
    return std::nullopt;
  }
  for (const int e : chain_edges[0]) {
    if (std::find(chain_edges[1].begin(), chain_edges[1].end(), e) != chain_edges[1].end()) {
      return std::nullopt;
    }
  }
  for (const int f : found.beyond[0]) {
    if (std::find(found.beyond[1].begin(), found.beyond[1].end(), f) != found.beyond[1].end()) {
      return std::nullopt;
    }
  }
  // The planes beyond the rims parallel, the strip at right angles to them.
  const BRepAdaptor_Surface top(given.face(found.beyond[0].front()), false);
  const BRepAdaptor_Surface bottom(given.face(found.beyond[1].front()), false);
  if (top.GetType() != GeomAbs_Plane || bottom.GetType() != GeomAbs_Plane ||
      !top.Plane().Axis().IsParallel(bottom.Plane().Axis(), kAngular) ||
      std::abs(strip_normal.Dot(top.Plane().Axis().Direction())) > kAngular) {
    return std::nullopt;
  }
  found.thickness = top.Plane().Distance(bottom.Plane().Location());
  if (found.thickness <= Precision::Confusion() || radius <= 0.5 * found.thickness * (1.0 + 1.0e-6)) {
    return std::nullopt;
  }
  return found;
}

// A corner at an end of a StripRunningOn where the ball stays put
// (mitcad#6213): both rims' chains run on there into arcs of cylinders of
// the ball's own radius, so that along each arc the ball turns about its
// own centre, a point of the earlier rounding's axis. `centre` are the
// centres of the two rims' balls (rim 0's, rim 1's), `up` the direction out
// of the body beyond rim 0 (rim 1's is its reverse), `out` the one out of
// the strip, `along` the one the rims run on in past their ends, `arc` the
// names of the two arcs.
struct StandingBallCorner {
  gp_Pnt centre[2];
  gp_Dir up;
  gp_Dir out;
  gp_Dir along;
  std::string arc[2];
};

// The corners of the strip where its ball stays put, `d` how far in from
// the strip the balls' centres lie: every arc the chains run on into, each
// from an end of its rim to a point it shares with an arc of the other
// rim, its cylinder of the ball's radius about an axis through the ball's
// centre at the rim's end. None where any arc is not so (the ball then
// travels along it, round a torus).
std::vector<StandingBallCorner> standing_ball_corners(const Shape& given, const StripRunningOn& strip, double d) {
  constexpr double kStands = 1.0e-6;
  struct Arc {
    gp_Pnt centre;
    gp_Dir along;
    TopoDS_Vertex end;
    std::string name;
  };
  std::vector<Arc> arcs[2];
  const detail::EdgeFaces edge_faces(given);
  std::optional<gp_Dir> up[2];
  std::optional<gp_Dir> out;
  for (int s = 0; s < 2; ++s) {
    TopoDS_Vertex ends[2];
    TopExp::Vertices(given.edge(strip.rim[s]), ends[0], ends[1]);
    const gp_Pnt at[2] = {BRep_Tool::Pnt(ends[0]), BRep_Tool::Pnt(ends[1])};
    up[s] = outward_normal_near(given.face(strip.beyond[s].front()), at[0]);
    out = outward_normal_near(given.face(strip.face), at[0]);
    if (!up[s] || !out) {
      return {};
    }
    for (int e = 0; e < given.edge_count(); ++e) {
      const std::vector<int> faces = edge_faces.at(e);
      if (faces.size() != 2 || (faces[0] != strip.face && faces[1] != strip.face)) {
        continue;
      }
      const int other = faces[0] == strip.face ? faces[1] : faces[0];
      if (std::find(strip.beyond[s].begin() + 1, strip.beyond[s].end(), other) == strip.beyond[s].end()) {
        continue;
      }
      TopoDS_Vertex v[2];
      TopExp::Vertices(given.edge(e), v[0], v[1]);
      int from = -1;
      int to = -1;
      for (int i = 0; i < 2; ++i) {
        for (int k = 0; k < 2; ++k) {
          if (v[i].IsSame(ends[k])) {
            from = k;
            to = 1 - i;
          }
        }
      }
      if (from < 0) {
        return {};
      }
      const gp_Pnt centre =
          at[from].Translated(gp_Vec(*out).Multiplied(-d).Added(gp_Vec(*up[s]).Multiplied(-strip.radius)));
      const gp_Cylinder cylinder = BRepAdaptor_Surface(given.face(other), false).Cylinder();
      if (std::abs(cylinder.Radius() - strip.radius) > kStands || gp_Lin(cylinder.Axis()).Distance(centre) > kStands) {
        return {};
      }
      arcs[s].push_back({centre, gp_Dir(gp_Vec(at[1 - from], at[from])), v[to], given.edge_name(e)});
    }
  }
  if (arcs[0].empty() || arcs[0].size() != arcs[1].size()) {
    return {};
  }
  std::vector<StandingBallCorner> corners;
  for (const Arc& one : arcs[0]) {
    const auto other = std::find_if(arcs[1].begin(), arcs[1].end(), [&](const Arc& two) {
      return two.end.IsSame(one.end) && two.along.IsEqual(one.along, kStands) &&
             gp_Vec(one.centre, two.centre).Crossed(gp_Vec(*up[0])).Magnitude() <= kStands;
    });
    if (other == arcs[1].end()) {
      return {};
    }
    corners.push_back({{one.centre, other->centre}, *up[0], *out, one.along, {one.name, other->name}});
  }
  return corners;
}

// The strip of StripRunningOn whose balls stay put at every end its chains
// run on past (standing_ball_corners, mitcad#6213): a plate whose sides are
// rounded one after the other with one radius. The geometry kernel's
// rolling ball has no path along such an arc (it cannot end the rounding of
// a ball that does not move), but what the ball leaves there is known
// exactly: within the corner, the part of the body past the balls' centres
// both along the rims and towards the strip, only what lies in both balls.
// That is two quarter caps of the balls' spheres, one on the other on the
// middle plane, where the spheres meet in a quarter circle of radius d.
//
// Built from the same inputs: the straight rims rounded with r by the
// geometry kernel without the arcs (Tangent Chain off: each rounding runs
// on straight and ends on the earlier one, their equal cylinders crossing
// in a crease at the corner), the corner past the balls' centres cut off by
// its two planes, and the caps joined on in its place. Both planes cut the
// roundings at right angles to their axes, in the great circles the caps
// end in, so that the caps' faces lie on the cut faces whole and their
// spheres go on smoothly from the roundings. The parts touch only so,
// nothing crosses: the join is a glued one (BOPAlgo_GlueShift), the general
// one where that gives no valid solid. Checked by its volume: the join
// leaves exactly the corner between the crossed cylinders and the balls
// less, 2 (1 - pi / 4) times the integral of r^2 - z^2 from r - t / 2 to r
// at each corner; anything else that stood in the corner fails it. Null
// where a step is not built so.
template <class Round>
ShapePtr strip_round_standing_balls(const std::string& feature, const Shape& given, const std::vector<FilletSet>& sets,
                                    const StripRunningOn& strip, double d,
                                    const std::vector<StandingBallCorner>& corners, Round&& round) {
  const double r = strip.radius;
  const double t = strip.thickness;
  constexpr double pi = 3.14159265358979323846;
  const double low = r - 0.5 * t; // (the middle plane's height over a ball's centre)
  std::vector<FilletSet> straight = sets;
  for (FilletSet& set : straight) {
    set.tangent_chain = false;
  }
  const ShapePtr rims = round(given, straight);
  if (!rims || !closed_solids(rims->occt())) {
    running_on_trace("the straight rims not rounded");
    return nullptr;
  }
  running_on_surfaces(*rims, "the straight rims rounded");
  // The first axis of a right-handed frame about `z` whose other two are
  // the corner's directions `out` and `along`, in either order.
  const auto first_axis = [](const StandingBallCorner& corner, const gp_Dir& z) {
    return z.Crossed(corner.out).Dot(corner.along) > 0.0 ? corner.out : corner.along;
  };
  const double margin = 0.1 * r;
  std::vector<ShapePtr> cut = {rims};
  std::vector<ShapePtr> caps;
  for (const StandingBallCorner& corner : corners) {
    const gp_Pnt base = corner.centre[1].Translated(gp_Vec(corner.up).Multiplied(-(r + margin)));
    cut.push_back(std::make_shared<Shape>(BRepPrimAPI_MakeBox(gp_Ax2(base, corner.up, first_axis(corner, corner.up)),
                                                              d + margin, d + margin, t + 2.0 * margin)
                                              .Shape()));
    for (int s = 0; s < 2; ++s) {
      const gp_Dir axis = s == 0 ? corner.up : corner.up.Reversed();
      detail::FaceNamer namer(BRepPrimAPI_MakeSphere(gp_Ax2(corner.centre[s], axis, first_axis(corner, axis)), r,
                                                     std::asin(low / r), 0.5 * pi, 0.5 * pi)
                                  .Shape());
      namer.edit_names([&](const TopoDS_Face& face, NameList& names) {
        if (BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Sphere) {
          names.push_back(face_name(feature, "fillet", corner.arc[s]));
        }
      });
      namer.finish();
      caps.push_back(namer.shape());
    }
  }
  const ShapePtr cleared = combined_named<BRepAlgoAPI_Cut>(cut, 0.0, BOPAlgo_GlueOff);
  if (!cleared) {
    running_on_trace("the corner past the balls' centres not cut off");
    return nullptr;
  }
  running_on_surfaces(*cleared, "the corner past the balls' centres cut off");
  const auto volume = [](const Shape& shape) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(shape.occt(), props, 1.0e-9, true);
    return props.Mass();
  };
  const double less = static_cast<double>(corners.size()) * 2.0 * (1.0 - 0.25 * pi) *
                      (r * r * 0.5 * t - (r * r * r - low * low * low) / 3.0);
  const double before = volume(*rims);
  std::vector<ShapePtr> parts = {cleared};
  parts.insert(parts.end(), caps.begin(), caps.end());
  for (const BOPAlgo_GlueEnum glue : {BOPAlgo_GlueShift, BOPAlgo_GlueOff}) {
    const std::string how = glue == BOPAlgo_GlueOff ? "joined" : "glued";
    const ShapePtr whole = combined_named<BRepAlgoAPI_Fuse>(parts, 0.0, glue);
    if (!whole || !BRepCheck_Analyzer(whole->occt(), true, true).IsValid()) {
      running_on_trace("the balls' caps " + how + ": " + (whole ? "not valid" : "not built"));
      continue;
    }
    const double taken = before - volume(*whole);
    char line[160];
    std::snprintf(line, sizeof line, "the balls' caps %s: %.9f mm3 less than the crossed roundings, exact %.9f",
                  how.c_str(), taken, less);
    running_on_trace(line);
    if (std::abs(taken - less) > 1.0e-4 * less) {
      continue;
    }
    for (const std::string& info : rims->infos()) {
      whole->add_info(info);
    }
    running_on_trace("built");
    running_on_surfaces(*whole, "the result");
    whole->set_checked_valid(true);
    return whole;
  }
  return nullptr;
}

// A strip whose rims run on into earlier roundings (strip_running_on,
// mitcad#5981; the owner's decision 3 of mitcad#5622): the two roundings
// meet on the strip's middle line along the whole tangent chain. Along the
// straight rims the ball of r, tangent to its plane, passes through the
// middle line d = sqrt(r^2 - (r - t / 2)^2) in from the strip; along an arc
// it stays tangent to the earlier rounding's cylinder (radius R >= r) and
// to the plane r - d out from the strip, its centre on a circle of radius
// R - r about the cylinder's axis, d in from the strip: the pointed section
// swept round that axis, a torus of major radius R - r, or for R = r (a
// plate 2 thick whose sides are rounded with 2 one after the other) a ball
// that stays put, its sphere about a point of the cylinder's axis: the
// corner of strip_chain_rounded whose upright is rounded with R - r + d.
// There the two sides' spheres meet on the middle plane in a quarter
// circle of radius d, which touches the strip at one point only: the strip
// vanishes. Where the balls stay put at every such end, the corner is built
// of their spheres (strip_round_standing_balls, mitcad#6213).
//
// Else built exactly, of OCCT's own roundings, as strip_chain_rounded
// builds its halves: for each plane, a copy of the body has the strip pushed out
// by r - d and the faces beyond the other rim's chain (the other plane and
// its arcs' cylinders, tangent to each other) by max(r - t, 0) + t / 4, so
// that the ball's contact with the pushed strip, r in from this plane,
// lies t / 4 in from the other plane's rim (faces_pushed_out: the faces
// beside them extended; in two offsets, the strip first). Not further:
// the earlier rounding along this plane, which stays, meets the pushed
// one beyond it in an edge that moves round its cylinder as the push
// grows, and the offset enlarges a cylinder's face by only a tenth of the
// angle it lacks of a full turn each way (BRepOffset_Tool::EnLargeFace):
// on a plate 2 thick rounded with 2 the upper rounding spans 60 degrees
// and is enlarged to 0 degrees below the horizontal; pushed by r - t / 2 =
// 1 the edge lay 7 degrees below it, the offset found no edge there and
// gave no closed shell, pushed by 0.5 it lies 12.6 degrees above. Its rim along this plane is rounded with r, with
// the tangent chain, which runs on into the arcs: an ordinary rounding
// whose ball is that of the pointed section. The two are intersected
// (common_named): their roundings cross on the middle plane, the strip
// vanishes, and what each pushed out lies outside the other. Null where a
// step is not built cleanly.
template <class Round>
ShapePtr strip_running_on_rounded(const std::string& feature, const Shape& given, const std::vector<FilletSet>& sets,
                                  const std::vector<int>& owner, Round&& round) {
  std::optional<StripRunningOn> strip;
  try {
    OCC_CATCH_SIGNALS
    strip = strip_running_on(given, sets, owner);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    return nullptr;
  } catch (const std::exception&) {
    return nullptr;
  }
  if (!strip) {
    return nullptr;
  }
  const double r = strip->radius;
  const double t = strip->thickness;
  const double d = std::sqrt(r * r - (r - 0.5 * t) * (r - 0.5 * t));
  const double push = r - d;
  const double beyond_push = std::max(r - t, 0.0) + 0.25 * t;
  running_on_trace("a strip " + std::to_string(t) + " wide, its rims rounded with " + std::to_string(r) +
                   ", running on into " + std::to_string(strip->beyond[0].size() - 1) + " and " +
                   std::to_string(strip->beyond[1].size() - 1) + " earlier roundings");
  struct Apart {
    Apart() : m_was(t_strips_apart) { t_strips_apart = true; }
    ~Apart() { t_strips_apart = m_was; }
    Apart(const Apart&) = delete;
    Apart& operator=(const Apart&) = delete;
    bool m_was;
  } apart;
  try {
    OCC_CATCH_SIGNALS
    const std::vector<StandingBallCorner> corners = standing_ball_corners(given, *strip, d);
    if (!corners.empty()) {
      running_on_trace("the ball stays put at " + std::to_string(corners.size()) + " corners");
      running_on_surfaces(given, "the given body");
      return strip_round_standing_balls(feature, given, sets, *strip, d, corners, round);
    }
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure& failure) {
    running_on_trace("the corners of the balls that stay put not built: the kernel: " +
                     (failure.what() != nullptr ? std::string(failure.what()) : std::string()));
    return nullptr;
  } catch (const std::exception& error) {
    running_on_trace(std::string("the corners of the balls that stay put not built: ") + error.what());
    return nullptr;
  }
  const std::string strip_name = detail::primary_name(given, strip->face);
  ShapePtr halves[2];
  for (int s = 0; s < 2; ++s) {
    try {
      // In two offsets, the strip first, then the faces beyond the other
      // rim's chain, so that at every corner the faces round it are pushed
      // by at most one distance of their own (as in strip_chain_rounded's
      // halves); in one offset the corners where the strip meets both arcs
      // or both planes would carry three.
      if (s == 0) {
        running_on_surfaces(given, "the given body");
      }
      const ShapePtr walled = faces_pushed_out(given, {{strip->face, push}});
      if (!walled) {
        running_on_trace("the strip not pushed out");
        return nullptr;
      }
      std::vector<std::pair<int, double>> pushed;
      for (const int f : strip->beyond[1 - s]) {
        const std::vector<int> found = faces_named(*walled, detail::primary_name(given, f));
        if (found.size() != 1) {
          running_on_trace("a face beyond rim " + std::to_string(1 - s) + " found " +
                           std::to_string(found.size()) + " times after the strip was pushed out");
          return nullptr;
        }
        pushed.emplace_back(found.front(), beyond_push);
      }
      const ShapePtr out = faces_pushed_out(*walled, pushed);
      if (!out) {
        running_on_trace("the faces beyond rim " + std::to_string(1 - s) + " not pushed out");
        return nullptr;
      }
      running_on_surfaces(*walled, "rim " + std::to_string(s) + ": the strip pushed out by " + std::to_string(push));
      running_on_surfaces(*out, "rim " + std::to_string(s) + ": the faces beyond pushed out by " +
                                    std::to_string(beyond_push));
      const std::vector<int> plane = faces_named(*out, detail::primary_name(given, strip->beyond[s].front()));
      const std::vector<int> wall = faces_named(*out, strip_name);
      if (plane.size() != 1 || wall.size() != 1) {
        running_on_trace("the pushed body's plane or strip not found by name (" + std::to_string(plane.size()) +
                         " and " + std::to_string(wall.size()) + ")");
        return nullptr;
      }
      std::vector<std::string> rims;
      const detail::EdgeFaces out_edge_faces(*out);
      for (int e = 0; e < out->edge_count(); ++e) {
        const std::vector<int> faces = out_edge_faces.at(e);
        if (faces.size() == 2 &&
            ((faces[0] == plane.front() && faces[1] == wall.front()) ||
             (faces[1] == plane.front() && faces[0] == wall.front())) &&
            !out->edge_name(e).empty()) {
          rims.push_back(out->edge_name(e));
        }
      }
      if (rims.size() != 1) {
        running_on_trace("rim " + std::to_string(s) + " found " + std::to_string(rims.size()) +
                         " times on the pushed body");
        return nullptr;
      }
      FilletSet set = sets[static_cast<std::size_t>(owner[static_cast<std::size_t>(strip->rim[s])])];
      set.edges = rims;
      set.faces.clear();
      set.radius = r;
      set.tangent_chain = true;
      // At its exact size only, none of the ways round a failure: the 0.1 %
      // smaller retry gave each half's rim a ball of 0.999 r, whose roundings
      // then met 0.85 um past the strip's plane and left 0.05 mm^3 over on a
      // plate 2 thick (bundle-dev-1207); a smaller size is no construction
      // of this rounding.
      const ExactSizePassScope exact;
      halves[s] = round(*out, std::vector<FilletSet>{set});
    } catch (const Cancelled&) {
      throw;
    } catch (const Standard_Failure& failure) {
      running_on_trace("rim " + std::to_string(s) + " not rounded on the pushed body: the kernel: " +
                       (failure.what() != nullptr ? std::string(failure.what()) : std::string()));
      return nullptr;
    } catch (const std::exception& error) {
      running_on_trace("rim " + std::to_string(s) + " not rounded on the pushed body: " + error.what());
      return nullptr;
    }
    if (!halves[s] || !closed_solids(halves[s]->occt())) {
      running_on_trace("rim " + std::to_string(s) + " not rounded on the pushed body");
      return nullptr;
    }
    running_on_surfaces(*halves[s], "rim " + std::to_string(s) + ": rounded");
  }
  // The two intersected: exactly, else within a micrometre's thousandth.
  ShapePtr together = common_named(halves[0], halves[1], 0.0);
  if (!together || !BRepCheck_Analyzer(together->occt(), true, true).IsValid()) {
    running_on_trace(std::string("the halves' exact common ") + (together ? "not valid" : "not built") +
                     "; with the fuzzy value");
    together = common_named(halves[0], halves[1], kChainFuzzy);
  }
  if (!together || !BRepCheck_Analyzer(together->occt(), true, true).IsValid()) {
    running_on_trace(std::string("the halves' common ") + (together ? "not valid" : "not built"));
    return nullptr;
  }
  running_on_trace("built");
  running_on_surfaces(*together, "the result");
  together->set_checked_valid(true);
  return together;
}

// Set while an ImporterFilletScope lives on this thread (mitcad#5974).
thread_local bool t_importer_fillet = false;

// A fillet where two selected edges of a strip are rounded wider than the
// strip, so that the roundings meet on its middle line and the strip
// vanishes (port patches 5276 and 5622), and another selected edge meets
// one of them at a corner whose third edge stays sharp (mitcad#5622, the
// owner's corner rule): each rounding is built against the original faces
// and the results are intersected. The two edges of each such strip are
// one group, the other selected edges another; each group is rounded on
// the body by itself (`round`, the fillet of the given sets restricted to
// the group's edges, on the body given) and the material every group takes
// away is taken away together (BRepAlgoAPI_Common of their results, the
// faces' names carried through from each). At the sharp edge's corner the
// strip's pointed section and the other rounding then cut each other, the
// same in either order of the edges. Strips joined by a selected upright
// edge at corners where every edge is rounded (upright_between_strips) are
// one group with those uprights, a chain built by strip_chain_rounded: the
// pointed section swept round the rounded corner (mitcad#5637); a chain
// alone is the result. Null where no such strip meets another selected
// edge at a corner and no chain is there, where all the edges at a corner
// are rounded other than so (the kernel's result follows and the check
// after it), for sets other than constant rolling-ball radii, under the
// contact-line ride (ContactLineRidesScope: saved fillets and the `.f3d`
// import keep the kernel's corners, the check after it refusing those that
// do not close cleanly), or where a group or the intersection is not built
// cleanly. Where no such strip is there, a strip whose rims run on into
// earlier roundings is built by strip_running_on_rounded (mitcad#5981).
template <class Round>
ShapePtr strips_rounded_apart(const std::string& feature, const Shape& given, const std::vector<FilletSet>& sets,
                              bool rolling_ball_corners, Round&& round) {
  // (Only on the middle line: the contact-line ride, a saved fillet's or
  // the `.f3d` import's, keeps the kernel's corners as they were built.)
  if (t_strips_apart || t_contact_line_rides || !rolling_ball_corners ||
      std::any_of(sets.begin(), sets.end(),
                  [](const FilletSet& set) { return set.size != FilletSize::Constant || shaped(set); })) {
    return nullptr;
  }
  std::vector<int> owner;
  std::vector<OverlappingStrip> strips;
  try {
    OCC_CATCH_SIGNALS
    owner = select_edges(given, sets);
    strips = overlapping_strips(given, sets, owner);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure&) {
    return nullptr;
  } catch (const std::exception&) {
    return nullptr;
  }
  if (strips.empty()) {
    // (A strip whose rims run on into earlier roundings, mitcad#5981.)
    return strip_running_on_rounded(feature, given, sets, owner, round);
  }
  // The edges of the strips, and whether another selected edge meets them
  // at a corner whose edges are not all selected.
  std::vector<int> strip_of(owner.size(), -1);
  for (std::size_t k = 0; k < strips.size(); ++k) {
    for (const int e : {strips[k].a, strips[k].b}) {
      if (strip_of[static_cast<std::size_t>(e)] >= 0 &&
          strip_of[static_cast<std::size_t>(e)] != static_cast<int>(k)) {
        // (An edge of two strips: a rule of its own.)
        return nullptr;
      }
      strip_of[static_cast<std::size_t>(e)] = static_cast<int>(k);
    }
  }
  EdgesAtVertex edges_at;
  TopExp::MapShapesAndAncestors(given.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
  // Strips joined by a selected upright edge at corners where every edge
  // is rounded are one chain (mitcad#5637): their group holds both strips
  // and the upright.
  std::vector<std::size_t> joined(strips.size());
  for (std::size_t k = 0; k < strips.size(); ++k) {
    joined[k] = k;
  }
  const auto chain_of = [&](std::size_t k) {
    while (joined[k] != k) {
      joined[k] = joined[joined[k]];
      k = joined[k];
    }
    return k;
  };
  std::vector<std::pair<int, std::size_t>> uprights;
  try {
    OCC_CATCH_SIGNALS
    const detail::EdgeFaces edge_faces(given);
    for (std::size_t e = 0; e < owner.size(); ++e) {
      if (owner[e] < 0 || strip_of[e] >= 0) {
        continue;
      }
      if (const auto two = upright_between_strips(given, static_cast<int>(e), strips, edge_faces, edges_at)) {
        joined[chain_of(two->first)] = chain_of(two->second);
        uprights.emplace_back(static_cast<int>(e), two->first);
      }
    }
  } catch (const Standard_Failure&) {
    return nullptr;
  }
  chain_trace(std::to_string(strips.size()) + " strips, " + std::to_string(uprights.size()) +
              " uprights joining them");
  // One group per chain or lone strip, in the order of their first strip;
  // the other selected edges the last.
  std::vector<int> group_of_chain(strips.size(), -1);
  int groups = 0;
  for (std::size_t k = 0; k < strips.size(); ++k) {
    if (group_of_chain[chain_of(k)] < 0) {
      group_of_chain[chain_of(k)] = groups++;
    }
  }
  std::vector<int> group(owner.size(), -1);
  std::vector<std::vector<std::size_t>> chain_strips(static_cast<std::size_t>(groups));
  std::vector<std::vector<int>> chain_uprights(static_cast<std::size_t>(groups));
  for (std::size_t k = 0; k < strips.size(); ++k) {
    const int g = group_of_chain[chain_of(k)];
    chain_strips[static_cast<std::size_t>(g)].push_back(k);
    for (const int e : {strips[k].a, strips[k].b}) {
      group[static_cast<std::size_t>(e)] = g;
    }
  }
  bool any_chain = false;
  for (const auto& [e, k] : uprights) {
    const int g = group_of_chain[chain_of(k)];
    group[static_cast<std::size_t>(e)] = g;
    chain_uprights[static_cast<std::size_t>(g)].push_back(e);
    any_chain = true;
  }
  const int rest = groups;
  bool any_rest = false;
  for (std::size_t e = 0; e < owner.size(); ++e) {
    if (owner[e] >= 0 && group[e] < 0) {
      group[e] = rest;
      any_rest = true;
    }
  }
  bool corner = false;
  for (const OverlappingStrip& strip : strips) {
    for (const int e : {strip.a, strip.b}) {
      for (TopoDS_Iterator v(given.edge(e)); v.More(); v.Next()) {
        if (v.Value().ShapeType() != TopAbs_VERTEX || !edges_at.Contains(v.Value())) {
          continue;
        }
        bool other_group = false;
        bool all_selected = true;
        for (const TopoDS_Shape& at : edges_at.FindFromKey(v.Value())) {
          const int o = given.edge_index(TopoDS::Edge(at));
          if (o < 0 || BRep_Tool::Degenerated(TopoDS::Edge(at))) {
            continue;
          }
          const int g = group[static_cast<std::size_t>(o)];
          all_selected = all_selected && g >= 0;
          other_group = other_group || (g >= 0 && g != group[static_cast<std::size_t>(e)]);
        }
        if (other_group && all_selected) {
          // (Every edge at the corner rounded other than as a chain's
          // upright between two strips: not built here.)
          chain_trace("every edge rounded at a corner of a strip in other groups");
          return nullptr;
        }
        corner = corner || other_group;
      }
    }
  }
  if (!corner && !any_chain) {
    return nullptr;
  }
  struct Apart {
    Apart() { t_strips_apart = true; }
    ~Apart() { t_strips_apart = false; }
    Apart(const Apart&) = delete;
    Apart& operator=(const Apart&) = delete;
  } apart;
  // Each group rounded by itself, its sets those of the fillet with only
  // the group's edges; a chain as strip_chain_rounded builds it.
  std::vector<ShapePtr> parts;
  for (int g = 0; g <= rest; ++g) {
    if (g == rest && !any_rest) {
      break;
    }
    std::vector<int> edges;
    for (std::size_t e = 0; e < owner.size(); ++e) {
      if (owner[e] >= 0 && group[e] == g) {
        edges.push_back(static_cast<int>(e));
      }
    }
    ShapePtr part;
    try {
      if (g < rest && !chain_uprights[static_cast<std::size_t>(g)].empty()) {
        part = strip_chain_rounded(given, sets, owner, strips, chain_strips[static_cast<std::size_t>(g)],
                                   chain_uprights[static_cast<std::size_t>(g)], round);
      } else {
        part = round(given, sets_with_only(given, sets, owner, edges));
      }
    } catch (const Cancelled&) {
      throw;
    } catch (const Standard_Failure& failure) {
      chain_trace("group " + std::to_string(g) + " not built: the kernel: " +
                  (failure.what() != nullptr ? std::string(failure.what()) : std::string()));
      return nullptr;
    } catch (const std::exception& error) {
      chain_trace("group " + std::to_string(g) + " not built: " + error.what());
      return nullptr;
    }
    if (!part || !closed_solids(part->occt())) {
      chain_trace("group " + std::to_string(g) + (part ? " not closed solids" : " not built"));
      return nullptr;
    }
    parts.push_back(part);
  }
  if (parts.empty() || (parts.size() < 2 && !any_chain)) {
    return nullptr;
  }
  // The material they take away, together: their results intersected one
  // after the other (common_named).
  ShapePtr together = parts.front();
  for (std::size_t i = 1; i < parts.size(); ++i) {
    together = common_named(together, parts[i], 0.0);
    if (!together) {
      chain_trace("the groups' common not built");
      return nullptr;
    }
  }
  if (!BRepCheck_Analyzer(together->occt(), true, true).IsValid()) {
    chain_trace("the groups' common not valid");
    return nullptr;
  }
  together->set_checked_valid(true);
  return together;
}

// The share of the size of a fillet (its smallest radius, or the narrowest
// face beside its edges where narrower) by which a vertex's or an edge's
// tolerance may grow over the input's, and an edge's curve end lie off its
// vertex, where two of its roundings reach across a face too narrow for
// them, before the result counts as not cleanly closed (mitcad#5622: on a
// plate 2 thick rounded with 2 the corners' tolerances reached 0.9 to
// 2 mm, 46 to 100 % of that size, the edges' curves running up to 1.22 mm
// past their vertices). Not asked elsewhere: results the kernel builds
// cleanly enough to keep grow by as much (a nut's rounding 0.6 mm, 70 % of
// its size; an imported rounding of 2 by 0.86 mm).
constexpr double kUncleanShare = 0.2;
// And at least this, in millimetres: a tenth of the import's geometric
// tolerance.
constexpr double kUncleanFloor = 1.0e-3;
// The share of a fillet's smallest radius by which an edge's curve may end
// away from its vertex (beyond the input's farthest such end) before the
// result counts as malformed, wherever the fillet rounds and however it
// rides (mitcad#5974): on the reported plates rounded with 2 under the
// contact-line ride (saved before mitcad#5622), the edges' curves ran
// 0.612 to 1.224 mm past their vertices, 31 to 61 % of the radius, the
// vertices' tolerances grown to cover them and the body reaching 1.224 mm
// out of its plate. A tolerance that only grew, with the curves ending at
// their vertices, is not this: the kernel's own roundings elsewhere grow
// their tolerances by as much (kUncleanShare above, asked only across a
// narrow face on the middle line), so they stay.
constexpr double kOffVertexShare = 0.2;

// The smallest size a fillet set rounds with, 0 where none is known.
double smallest_size(const FilletSet& set) {
  double smallest = 0.0;
  const auto take = [&](double value) {
    if (value > 0.0 && (smallest == 0.0 || value < smallest)) {
      smallest = value;
    }
  };
  switch (set.size) {
  case FilletSize::Constant:
  case FilletSize::FullRound:
    take(set.radius);
    break;
  case FilletSize::ChordLength:
    take(set.chord);
    break;
  case FilletSize::Variable:
  case FilletSize::Asymmetric:
    take(set.radius);
    take(set.radius2);
    for (const auto& mid : set.mid) {
      take(mid.second);
    }
    break;
  case FilletSize::Spline:
    for (const double radius : set.radii) {
      take(radius);
    }
    break;
  }
  return smallest;
}

// How far the end of an edge's 3D curve lies from the vertex there, at
// `end` 0 its first vertex (as it runs, FORWARD) and 1 its last; 0 for a
// degenerated edge, one without a curve or without that vertex.
double curve_end_off(const TopoDS_Edge& edge, int end) {
  if (BRep_Tool::Degenerated(edge)) {
    return 0.0;
  }
  double first = 0.0;
  double last = 0.0;
  const Handle(Geom_Curve) curve = BRep_Tool::Curve(edge, first, last);
  if (curve.IsNull()) {
    return 0.0;
  }
  // (The edge's own ends, whichever way it runs in its faces.)
  TopoDS_Edge forward = edge;
  forward.Orientation(TopAbs_FORWARD);
  const TopoDS_Vertex vertex = end == 0 ? TopExp::FirstVertex(forward) : TopExp::LastVertex(forward);
  if (vertex.IsNull()) {
    return 0.0;
  }
  return curve->Value(end == 0 ? first : last).Distance(BRep_Tool::Pnt(vertex));
}

// The farthest an edge's 3D curve lies from its curves on the faces beside
// it, at nine points along each (mitcad#5974: what the reporter measured
// beside the curves' ends); 0 where it has none.
double curve_off_face_curves(const TopoDS_Edge& edge, const NCollection_List<TopoDS_Shape>& faces) {
  double off = 0.0;
  if (BRep_Tool::Degenerated(edge)) {
    return off;
  }
  try {
    OCC_CATCH_SIGNALS
    const BRepAdaptor_Curve along(edge);
    for (NCollection_List<TopoDS_Shape>::Iterator face(faces); face.More(); face.Next()) {
      const BRepAdaptor_Curve on(edge, TopoDS::Face(face.Value()));
      for (int k = 0; k <= 8; ++k) {
        const double s = k / 8.0;
        const double t = along.FirstParameter() + s * (along.LastParameter() - along.FirstParameter());
        const double u = on.FirstParameter() + s * (on.LastParameter() - on.FirstParameter());
        off = std::max(off, along.Value(t).Distance(on.Value(u)));
      }
    }
  } catch (const Standard_Failure&) {
    // (An edge without a curve on one of its faces: what was measured.)
  }
  return off;
}

// A fillet's result that does not close cleanly fails in words, never
// returned as done (mitcad#5622, the owner's decision), whatever its ride
// and its faces (mitcad#5974):
// - where the input is closed solids and the result is not;
// - where an edge's curve ends away from its vertex by more than
//   kOffVertexShare of the fillet's smallest radius (kUncleanFloor at
//   least) beyond the input's farthest such end: malformed, also under the
//   contact-line ride (ContactLineRidesScope: fillets saved before
//   mitcad#5622, unequal roundings across a face) and where no face is
//   narrow;
// - on the middle line, where the roundings of two selected edges reach
//   across a face too narrow for them (narrow_face_words) and the kernel's
//   sections leave gaps that it covers with tolerances, also where a
//   vertex's or an edge's tolerance grew over the input's largest by more
//   than kUncleanShare of the fillet's size (its smallest radius, or the
//   narrowest face beside a selected edge where narrower; kUncleanFloor at
//   least), or where an edge's curve ends off its vertex by more than the
//   vertex's tolerance or by more than that share.
// Elsewhere a tolerance that only grew, the curves ending at their
// vertices, is not refused: results the kernel builds well grow by as much
// (the bundle check's fillets behind mitcad#5622's narrowed check, 34 to
// 71 % of their size: a gear's end face, an emboss across a seam, a hollow
// rim's closing point, a nut's rounding).
// Where a face too narrow for two of the roundings is the cause, the
// error says so with the largest radius that fits (1 mm on the reported
// plates); else that the rounding could not be built cleanly. The selected
// edges near what is wrong are the error's places, its names for agents
// only. In an importer's fillet (ImporterFilletScope) a result that is not
// left open is kept, the bodies stored in the files having such ends:
// what was found is returned, worded, for the result's infos. Empty where
// nothing is.
std::string refuse_unclean_result(const Shape& given, const std::vector<FilletSet>& sets, const Shape& result) {
  std::vector<int> owner;
  try {
    owner = select_edges(given, sets);
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return std::string();
  }
  const TopoDS_Shape& made = result.occt();
  const bool open = closed_solids(given.occt()) && !closed_solids(made);
  // (Under the contact-line ride the narrow faces' tolerances are not
  // measured: the kernel's older ride leaves them, and the bodies stored in
  // `.f3d` files have them, 0.15 to 0.46 mm on faces 0.14 to 0.76 mm wide.
  // Its curves' ends are, below.)
  const std::optional<NarrowFaceWords> narrow =
      t_contact_line_rides ? std::nullopt : narrow_face_words(given, sets, owner);
  // The input's largest tolerances and its curves' farthest end from a
  // vertex, the fillet's size and its smallest radius.
  double given_tolerance = Precision::Confusion();
  double given_off = 0.0;
  try {
    OCC_CATCH_SIGNALS
    for (TopExp_Explorer x(given.occt(), TopAbs_VERTEX); x.More(); x.Next()) {
      given_tolerance = std::max(given_tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(x.Current())));
    }
    for (TopExp_Explorer x(given.occt(), TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
      given_tolerance = std::max(given_tolerance, BRep_Tool::Tolerance(edge));
      given_off = std::max({given_off, curve_end_off(edge, 0), curve_end_off(edge, 1)});
    }
  } catch (const Standard_Failure&) {
    return std::string();
  }
  double size = 0.0;
  double radius = 0.0;
  const auto take = [](double value, double& into) {
    if (value > Precision::Confusion() && (into == 0.0 || value < into)) {
      into = value;
    }
  };
  std::vector<int> selected;
  try {
    OCC_CATCH_SIGNALS
    const detail::EdgeFaces edge_faces(given);
    for (std::size_t e = 0; e < owner.size(); ++e) {
      if (owner[e] < 0) {
        continue;
      }
      selected.push_back(static_cast<int>(e));
      const double smallest = smallest_size(sets[static_cast<std::size_t>(owner[e])]);
      take(smallest, size);
      take(smallest, radius);
      for (const int f : edge_faces.at(static_cast<int>(e))) {
        take(face_width(given.face(f)), size);
      }
    }
  } catch (const Standard_Failure&) {
    return std::string();
  }
  if (selected.empty()) {
    return std::string();
  }
  const double allowed = std::max(kUncleanShare * size, kUncleanFloor);
  const double off_allowed = given_off + std::max(kOffVertexShare * radius, kUncleanFloor);
  // What is wrong, and where (the points, for the edges near them).
  std::string wrong;
  std::vector<gp_Pnt> at;
  const auto note = [&](const std::string& what, const gp_Pnt& where) {
    if (wrong.empty()) {
      wrong = what;
    }
    if (at.size() < 16) {
      at.push_back(where);
    }
  };
  // The farthest a curve's end lies off its vertex beyond what is allowed
  // (0 where none), and its edge.
  double farthest_off = 0.0;
  TopoDS_Edge farthest_edge;
  // (The tolerances are measured only where a face is too narrow for two
  // of the roundings on the middle line; elsewhere nothing, a null shape.
  // The curves' ends everywhere, where the fillet has a radius.)
  const bool narrow_measured = narrow && size > 0.0;
  const TopoDS_Shape measured = narrow_measured ? made : TopoDS_Shape();
  try {
    OCC_CATCH_SIGNALS
    if (radius > 0.0) {
      for (TopExp_Explorer x(made, TopAbs_EDGE); x.More(); x.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
        for (int end = 0; end < 2; ++end) {
          const double off = curve_end_off(edge, end);
          if (off > off_allowed) {
            TopoDS_Edge forward = edge;
            forward.Orientation(TopAbs_FORWARD);
            const TopoDS_Vertex vertex = end == 0 ? TopExp::FirstVertex(forward) : TopExp::LastVertex(forward);
            char text[160];
            std::snprintf(text, sizeof text, "an edge's curve ends %.3g mm from its vertex (allowed %.3g)", off,
                          off_allowed);
            note(text, BRep_Tool::Pnt(vertex));
            if (off > farthest_off) {
              farthest_off = off;
              farthest_edge = edge;
            }
          }
        }
      }
    }
    for (TopExp_Explorer x(measured, TopAbs_VERTEX); x.More(); x.Next()) {
      const TopoDS_Vertex& vertex = TopoDS::Vertex(x.Current());
      const double tolerance = BRep_Tool::Tolerance(vertex);
      if (tolerance > given_tolerance + allowed) {
        char text[160];
        std::snprintf(text, sizeof text, "a vertex's tolerance grew to %.3g mm (allowed %.3g)", tolerance,
                      given_tolerance + allowed);
        note(text, BRep_Tool::Pnt(vertex));
      }
    }
    for (TopExp_Explorer x(measured, TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(x.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const double tolerance = BRep_Tool::Tolerance(edge);
      double first = 0.0;
      double last = 0.0;
      const Handle(Geom_Curve) curve = BRep_Tool::Curve(edge, first, last);
      if (tolerance > given_tolerance + allowed) {
        char text[160];
        std::snprintf(text, sizeof text, "an edge's tolerance grew to %.3g mm (allowed %.3g)", tolerance,
                      given_tolerance + allowed);
        note(text, curve.IsNull() ? BRep_Tool::Pnt(TopExp::FirstVertex(edge)) : curve->Value(0.5 * (first + last)));
      }
      if (curve.IsNull()) {
        continue;
      }
      TopoDS_Vertex v0;
      TopoDS_Vertex v1;
      TopExp::Vertices(edge, v0, v1, true);
      for (int end = 0; end < 2; ++end) {
        const TopoDS_Vertex& vertex = end == 0 ? v0 : v1;
        if (vertex.IsNull()) {
          continue;
        }
        // (The edge's own ends, whichever way it runs in its faces.)
        TopoDS_Edge forward = edge;
        forward.Orientation(TopAbs_FORWARD);
        const bool at_first = TopExp::FirstVertex(forward).IsSame(vertex);
        const gp_Pnt end_point = curve->Value(at_first ? first : last);
        const double off = end_point.Distance(BRep_Tool::Pnt(vertex));
        if (off > BRep_Tool::Tolerance(vertex) + Precision::Confusion() || off > given_tolerance + allowed) {
          char text[160];
          std::snprintf(text, sizeof text, "an edge's curve ends %.3g mm from its vertex (allowed %.3g)", off,
                        std::min(BRep_Tool::Tolerance(vertex), given_tolerance + allowed));
          note(text, BRep_Tool::Pnt(vertex));
        }
      }
    }
  } catch (const Standard_Failure&) {
    return std::string();
  }
  if (!open && wrong.empty()) {
    return std::string();
  }
  // (And how far the farthest such edge's curve lies from its curves on
  // its faces, for the detail.)
  if (!farthest_edge.IsNull()) {
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
    try {
      OCC_CATCH_SIGNALS
      TopExp::MapShapesAndAncestors(made, TopAbs_EDGE, TopAbs_FACE, faces_of);
    } catch (const Standard_Failure&) {
      faces_of.Clear();
    }
    if (faces_of.Contains(farthest_edge)) {
      char text[160];
      std::snprintf(text, sizeof text, "; its curve lies up to %.3g mm from its curves on its faces",
                    curve_off_face_curves(farthest_edge, faces_of.FindFromKey(farthest_edge)));
      wrong += text;
    }
  }
  // An importer's fillet keeps such a result, as the file's bodies have
  // it, and says so (mitcad#5974); left open, it fails as any other.
  if (!open && t_importer_fillet) {
    if (farthest_off > 0.0) {
      char text[240];
      std::snprintf(text, sizeof text,
                    "the rounding is kept as the bodies stored in the imported file have it, although its edges end "
                    "up to %.2g mm away from where they meet",
                    farthest_off);
      return text;
    }
    return "the rounding is kept as the bodies stored in the imported file have it, although it does not close "
           "cleanly";
  }
  if (open && wrong.empty()) {
    wrong = "the result is not closed solids";
  }
  // The selected edges near what is wrong (within the fillet's largest
  // size and the deviation), or all of them where none is near.
  double largest = 0.0;
  for (const int e : selected) {
    largest = std::max(largest, largest_radius(given, sets[static_cast<std::size_t>(owner[static_cast<std::size_t>(e)])], -1));
  }
  std::vector<ErrorPlace> places;
  std::string names;
  for (const int e : selected) {
    bool near = at.empty();
    for (const gp_Pnt& p : at) {
      if (near) {
        break;
      }
      try {
        OCC_CATCH_SIGNALS
        BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), given.edge(e));
        near = distance.IsDone() && distance.Value() <= 2.0 * largest + allowed;
      } catch (const Standard_Failure&) {
        near = false;
      }
    }
    if (near && !given.edge_name(e).empty()) {
      places.push_back(edge_place(given.edge_name(e)));
      names += (names.empty() ? "" : ", ") + given.edge_name(e);
    }
  }
  // (What was found, and the edges near it by name, for the detail only.)
  const std::string found = wrong + (names.empty() ? std::string() : "; near " + names);
  // (Under the contact-line ride the narrow face is looked for now, for
  // the words: its curves ending off their vertices are what was found.)
  std::optional<NarrowFaceWords> words = narrow;
  if (!words && t_contact_line_rides && farthest_off > 0.0) {
    try {
      words = narrow_face_words(given, sets, owner);
    } catch (const Cancelled&) {
      throw;
    } catch (const Standard_Failure&) {
      words = std::nullopt;
    } catch (const std::exception&) {
      words = std::nullopt;
    }
  }
  if (words) {
    for (const ErrorPlace& place : words->places) {
      if (std::none_of(places.begin(), places.end(), [&](const ErrorPlace& p) {
            return p.kind == place.kind && p.name == place.name;
          })) {
        places.push_back(place);
      }
    }
    throw std::runtime_error("fillet failed; " +
                             placed_error(words->plain + "; the rounded body would not close cleanly where they meet",
                                          words->named + "; the rounded body would not close cleanly (" + found + ")",
                                          places));
  }
  throw std::runtime_error(
      "fillet failed; " +
      placed_error("the rounding of the selected edges cannot be built cleanly: its faces would not meet where they "
                   "end; a smaller radius may help",
                   "the rounding cannot be built cleanly (" + found + ")", places));
}

} // namespace

namespace detail {

std::optional<std::string> fillet_wall_refusal(const Shape& given, const std::vector<FilletSet>& sets,
                                               const std::string& text) {
  return rounding_past_wall(given, sets, text);
}

} // namespace detail

ShapePtr fillet(const std::string& feature, const Shape& given, const std::vector<FilletSet>& sets,
                bool rolling_ball_corners, const std::vector<CornerSetback>& setbacks) {
  // (A refusal ends the whole fillet at once and reaches the caller in
  // words, mitcad#3479.)
  if (!t_dressup_running) {
    // Setbacks asked for at listed corners (mitcad#3952): checked before
    // anything is built, then every way the fillet is built below sets
    // those corners back by them; each has its patch in the result.
    const AskedSetbacksScope asked(setbacks);
    const TryTime time(feature, "fillet, whole");
    // (Its input written for DRAW where MITCAD_DRESSUP_DUMP asks, mitcad#4993.)
    dump_fillet_input(feature, given, sets);
    // Whether the selection as given holds an edge shorter than kShortEdge
    // that is not one point, for every way the fillet is built below
    // (t_short_selected, mitcad#4507), and whether such an edge meets it at
    // one of its edges' vertices (t_short_beside, mitcad#4855). A selection
    // that does not resolve is refused by the fillet itself.
    bool short_selected = false;
    bool short_beside = false;
    try {
      const std::vector<int> as_given = select_edges(given, sets);
      short_selected = short_selected_edge(given, as_given);
      short_beside = !short_selected && short_edge_beside(given, as_given);
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
      short_selected = false;
      short_beside = false;
    }
    const ShortSelectedScope short_scope(short_selected, short_beside);
    // The kernel's builds that failed in this fillet, none made twice
    // (mitcad#6069).
    const FailedBuildsScope failed_builds;
    // Two roundings across a face that reach in by different amounts keep
    // the contact-line ride (mitcad#5622): they would not meet on its
    // middle line.
    std::optional<ContactLineRidesScope> unequal_rides;
    try {
      OCC_CATCH_SIGNALS
      if (unequal_roundings_across_a_face(given, sets, select_edges(given, sets))) {
        unequal_rides.emplace();
      }
    } catch (const Cancelled&) {
      throw;
    } catch (const Standard_Failure&) {
    } catch (const std::exception&) {
      // (A selection that does not resolve is refused by the fillet itself.)
    }
    // A failure where the rounding is larger than a bend of its chain
    // allows says so, with the radius that fits there (mitcad#5169);
    // refusals in words stand as they are. An error whose words are the
    // geometry kernel's raw text, or an exception of the kernel's own that
    // reaches here, is said in words (kernel_text_worded, mitcad#5447).
    // (Where such a rounding folds over itself so that no way round the
    // kernel's failure can help, it is refused right after the kernel's own
    // tries, refuse_at_fold, mitcad#6054.)
    const std::size_t failed_before = failed_allocations_in_thread();
    const RoundedAsGivenScope as_given(given, sets);
    ShapePtr made;
    try {
      made = refusals_in_words([&] {
        if (!setbacks.empty()) {
          check_asked_setbacks(given, setbacks, fillet_setback_corners(given, sets, rolling_ball_corners), "fillet");
        }
        return with_asked_patches(feature, setbacks, open_results_placed("fillet", sets, [&] {
                                    return open_at_opposed_corner("fillet", "rounding", given, sets, [&] {
                                      // (A strip rounded wider than itself whose rounding meets
                                      // another at a corner with a sharp edge: each built against
                                      // the original faces, the results intersected, mitcad#5622.)
                                      if (setbacks.empty()) {
                                        if (ShapePtr apart = strips_rounded_apart(
                                                feature, given, sets, rolling_ball_corners,
                                                [&](const Shape& body, const std::vector<FilletSet>& own) {
                                                  return fillet(feature, body, own, rolling_ball_corners);
                                                })) {
                                          return apart;
                                        }
                                      }
                                      // (Weighted sets: their exact size, then the rolling ball's
                                      // ways re-cut with the conics, mitcad#5074.)
                                      if (all_sets_weighted(sets)) {
                                        return weighted_fillet(feature, given, sets,
                                                               [&](const std::vector<FilletSet>& with) {
                                                                 return fillet(feature, given, with,
                                                                               rolling_ball_corners);
                                                               });
                                      }
                                      return fillet(feature, given, sets, rolling_ball_corners);
                                    });
                                  }));
      });
    } catch (const RoundingFolds& folds) {
      const std::optional<std::string> tight = rounding_past_bend(given, sets);
      throw std::runtime_error(tight ? "fillet failed; " + *tight : std::string(folds.what()));
    } catch (const Cancelled&) {
      throw;
    } catch (const std::runtime_error& error) {
      if (std::optional<std::string> tight = rounding_past_bend(given, sets)) {
        throw std::runtime_error("fillet failed; " + *tight);
      }
      // (A face beside the edges that ends nearer than the rounding
      // reaches, mitcad#5723.)
      if (std::optional<std::string> wall = rounding_past_wall(given, sets, error.what())) {
        throw std::runtime_error("fillet failed; " + *wall);
      }
      // (The geometry kernel's raw text in words, mitcad#5447.)
      if (std::optional<std::string> worded = kernel_text_worded(given, sets, error.what())) {
        throw std::runtime_error(*worded);
      }
      throw;
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const Standard_Failure& failure) {
      // (Not an allocation that failed under it, nor a cancel: the
      // operation's guard says those.)
      if (failed_allocations_in_thread() != failed_before) {
        throw;
      }
      throw_if_cancelled();
      const char* text = failure.what();
      const std::string error = std::string("fillet: ") + (text != nullptr && *text != '\0'
                                                               ? std::string(text)
                                                               : std::string(failure.ExceptionType()));
      if (std::optional<std::string> wall = rounding_past_wall(given, sets, error)) {
        throw std::runtime_error("fillet failed; " + *wall);
      }
      if (std::optional<std::string> worded = kernel_text_worded(given, sets, error)) {
        throw std::runtime_error(*worded);
      }
      throw;
    }
    // (A result with a selected edge still sharp between its two faces
    // fails in words, never silently so, mitcad#5276; unchecked only for
    // the tests of what the kernel builds, mitcad#5310.)
    if (made && !t_left_sharp_unchecked) {
      refuse_edges_left_sharp(given, sets, *made);
      // (Nor one that does not close cleanly, mitcad#5622; an importer's
      // keeps it and says so, mitcad#5974.)
      const std::string kept = refuse_unclean_result(given, sets, *made);
      if (!kept.empty()) {
        made->add_info(kept);
      }
    }
    return made;
  }
  const FilletDepthScope depth;
  const DressupDepthScope dressup_depth;
  // Full rounds (mitcad#2279): each set's radius worked out on the body
  // (full_round.hpp), then rounded as a constant set; the middle faces'
  // names go onto the roundings that take their place.
  if (std::any_of(sets.begin(), sets.end(), [](const FilletSet& set) { return set.size == FilletSize::FullRound; })) {
    std::vector<FilletSet> sized = sets;
    std::vector<detail::FullRound> rounds;
    for (FilletSet& set : sized) {
      if (set.size == FilletSize::FullRound) {
        rounds.push_back(detail::full_round(given, set));
        set.size = FilletSize::Constant;
        set.radius = rounds.back().radius;
      }
    }
    return walked_outermost(given, detail::with_full_round_names(fillet(feature, given, sized, rolling_ball_corners),
                                                                 given, feature, rounds));
  }
  for (const FilletSet& set : sets) {
    check_fillet_set(set);
  }
  detail::require_surfaces(given.occt(), "fillet");
  // (Lines where the body touches itself, inside faces: rounded on the
  // body with them left out, mitcad#4111.)
  if (ShapePtr apart = over_touching_lines(feature, given, sets, [&](const Shape& body, const std::vector<FilletSet>& on_body) {
        return fillet(feature, body, on_body, rolling_ball_corners);
      })) {
    return walked_outermost(given, apart);
  }
  // (A jog narrower than a micrometre where a chain breaks: rounded on the
  // body without it, mitcad#5169.)
  if (ShapePtr cleared = over_chain_jogs(given, sets, [&](const Shape& body, const std::vector<FilletSet>& on_body) {
        return fillet(feature, body, on_body, rolling_ball_corners);
      })) {
    return walked_outermost(given, cleared);
  }
  // (Edges with a corner inside them, mitcad#2736: rounded on the body
  // split at the creases there. Not for sizes that vary along a chain,
  // whose positions are along the whole edge.)
  if (std::none_of(sets.begin(), sets.end(), [](const FilletSet& set) {
        return set.size == FilletSize::Variable || set.size == FilletSize::Spline;
      })) {
    if (ShapePtr split = over_edge_corners(
            feature, given, sets, [&](const Shape& body, const std::vector<FilletSet>& on_body) {
              return fillet(feature, body, on_body, rolling_ball_corners);
            })) {
      return walked_outermost(given, split);
    }
  }
  // (Tangent Chain off on a chain that runs on: the rounding ends against
  // the face beyond the vertex, else runs out over the next edge,
  // mitcad#2037, mitcad#2193.)
  if (ShapePtr partial = over_partial_chains(
          feature, "fillet", given, sets, false,
          [&](const std::vector<FilletSet>& whole) { return fillet(feature, given, whole, rolling_ball_corners); },
          [&](const detail::PartialChain& chain, int seed, int unselected) {
            return fillet_run_out_size(given, sets[static_cast<std::size_t>(chain.set)], seed, unselected);
          },
          [&] {
            // (The contours stopped at the selected edges, mitcad#2972.)
            const KernelEndsScope scope;
            return fillet(feature, given, sets, rolling_ball_corners);
          },
          [&](const Shape& on, const std::vector<FilletSet>& alone) -> ShapePtr {
            // (The kernel's one plain try on the part, where the selected
            // edges no longer run on: none of the ways round a failure, so
            // that a part it cannot round fails at once, mitcad#3595.)
            const ShapePtr made =
                round_edges(feature, on, alone, select_edges(on, alone), rolling_ball_corners, 1.0, false);
            return made && closed_solids(made->occt()) ? made : nullptr;
          })) {
    return walked_outermost(given, partial);
  }
  // (A thread's faces, a turn each, joined where the edges run along them.)
  std::vector<int> pieces;
  const ShapePtr joined = surface_pieces_joined(given, select_edges(given, sets), pieces);
  const Shape& input = *joined;
  const std::vector<int> owner = select_edges(input, sets);
  // How far the roundings reach, for the joined pieces split again.
  const auto reach_of_sets = [&] {
    double reach = 0.0;
    for (const FilletSet& set : sets) {
      reach = std::max({reach, set.radius, set.radius2, set.chord});
      for (const auto& point : set.mid) {
        reach = std::max(reach, point.second);
      }
    }
    return reach;
  };
  // Edges whose faces come tangent inside them, turning from convex to
  // concave there (the rim between a loft's side and a cylinder pulled from
  // its end, mitcad#2300): split where the rounding vanishes, rounded on
  // that body, and named after the input's edges (vanishing_split.hpp).
  // On the body with the pieces of one surface joined: that join also
  // joins the edges between the same two faces that meet at vertices of no
  // other edge (join_surface_pieces), which would put the pieces of a split
  // edge together again (a loft's side with Tangent Edges Keep, pieces of
  // one periodic surface). The joined pieces are split again after it, as
  // below.
  if (!t_vanishing_split) {
    if (std::optional<detail::VanishingSplit> split = detail::split_at_vanishing_points(input, sets)) {
      const detail::UnsplitNames names = detail::unsplit_names(input, *split);
      ShapePtr rounded;
      {
        const VanishingSplitScope scope;
        try {
          rounded = fillet(feature, *split->body, split->sets, rolling_ball_corners);
        } catch (const Refused& refused) {
          throw Refused(detail::with_unsplit_names(refused.what(), names));
        } catch (const Cancelled&) {
          throw;
        } catch (const std::invalid_argument& error) {
          throw std::invalid_argument(detail::with_unsplit_names(error.what(), names));
        } catch (const std::runtime_error& error) {
          throw std::runtime_error(detail::with_unsplit_names(error.what(), names));
        }
      }
      rounded = walked_outermost(input, detail::with_unsplit_names(rounded, names, feature));
      if (!rounded || pieces.empty()) {
        return rounded;
      }
      ShapePtr resplit;
      try {
        resplit = detail::split_joined_pieces(*rounded, given, pieces, feature, "fillet", 3.0 * reach_of_sets());
      } catch (const Standard_Failure&) {
        resplit = nullptr;
      }
      return resplit ? resplit : rounded;
    }
  }
  std::vector<char> blended(sets.size(), 0);
  bool any_blended = false;
  for (std::size_t s = 0; s < sets.size(); ++s) {
    blended[s] = sets[s].size == FilletSize::Asymmetric || shaped(sets[s]) ? 1 : 0;
    any_blended = any_blended || blended[s] != 0;
  }
  // A groove's end rounded as wide as the groove or wider, before the
  // geometry kernel (mitcad#2154).
  bool whole = false;
  ShapePtr result = groove_balls(feature, input, sets, owner, rolling_ball_corners, whole);
  if (whole) {
    return walked_outermost(input, result);
  }
  // Whether the result came through `canonical` (the kernel's dressup);
  // else its walked faces are converted before the end (walked_outermost).
  bool through_canonical = false;
  // A straight edge ending on a flat face of a rounded body smaller than
  // the rounding's section, the rounding wider than the body there (its
  // contact past both faces beside the edge): refused in words before the
  // geometry kernel (refuse_wider_than_the_body, mitcad#2229).
  bool constant = !any_blended;
  for (int e = 0; constant && e < input.edge_count() && e < static_cast<int>(owner.size()); ++e) {
    const int s = owner[static_cast<std::size_t>(e)];
    constant = s < 0 || sets[static_cast<std::size_t>(s)].size == FilletSize::Constant;
  }
  if (!result && constant) {
    const auto radius_of = [&](int e) {
      const int s = e >= 0 && e < static_cast<int>(owner.size()) ? owner[static_cast<std::size_t>(e)] : -1;
      return s < 0 ? 0.0 : sets[static_cast<std::size_t>(s)].radius;
    };
    refuse_wider_than_the_body("fillet", "rounding", input, owner, [&](int e, int) { return radius_of(e); }, true,
                               radius_of, "radius");
  }
  // The edges at their exact size alone, none of the ways round a failure
  // (the rings, the narrow faces continued, the 0.1 % smaller retry), on a
  // first pass over groups of edges the kernel rounds apart (mitcad#2161).
  bool quick = false;
  // Where the geometry kernel cannot round them, a face that the roundings
  // of two of its edges together reach across is named as the cause
  // (narrow_face_cause, mitcad#1482).
  try {
    if (!result) {
      // (An exception of the geometry kernel's own that escapes the ways
      // below is a failure like theirs, so that the ways after them and the
      // cause run on it too: kernel_failure_as_error, mitcad#5447.)
      ShapePtr built = kernel_failure_as_error("fillet", [&] {
        return with_own_chains("fillet", input, sets, owner, [&](const std::vector<int>& selected) {
      // A group of edges already tried alone on the input at its exact size
      // and failed so (the groups of one kind below): the same try is not
      // made again where the groups are built one by one.
      std::exception_ptr known_failure;
      std::vector<int> known_edges;
      bool probing = false;
      // Over the holes beside a group's edges before the ways past the
      // narrow faces: only where the groups built by those ways leave
      // pieces of a face between them (below, mitcad#6249).
      bool holes_first = false;
      // (How far the rounding reaches along its faces at each place of an
      // edge, for the narrow faces past_narrow_faces looks for, mitcad#5447.)
      const detail::OverflowReachAt reach_by_place = place_reach(sets);
      const auto build = [&](const Shape& target, const std::vector<int>& own_edges) {
        // A way that leaves a closed body open is a failed try, so that the
        // next way runs (the narrow faces continued, a chain ended on its
        // end plane, the 0.1 % smaller retry, the rings), never the result
        // that ends the fillet (mitcad#2276).
        const bool closed_target = closed_solids(target.occt());
        const auto kept_closed = [closed_target](ShapePtr made) {
          if (closed_target && made && !closed_solids(made->occt())) {
            throw OpenResult("fillet");
          }
          return made;
        };
        const auto rings = [&](const Shape& body) {
          if (quick || t_exact_size_pass) {
            throw std::runtime_error("no rings on the first pass");
          }
          // (Timed, mitcad#4855.)
          const TryTime time(feature, "rings");
          return kept_closed(ring_fillet(feature, body, sets, own_edges));
        };
        return or_rings("fillet", target, [&] {
          const auto contact = [&] { return largest_contact(target, sets, own_edges); };
          return with_shrink_retry("fillet", target, contact, [&](double scale) {
            const auto rounded_on = [&](const Shape& on, const std::vector<int>& edges) {
              return dress(on, sets, edges, scale, feature, "fillet", true,
                           [&](const Shape& body, const std::vector<int>& own, double size_scale, bool tight) {
                             if (any_blended) {
                               return round_and_blend(feature, body, sets, own, blended, rolling_ball_corners,
                                                      size_scale, tight);
                             }
                             return round_edges(feature, body, sets, own, rolling_ball_corners, size_scale, tight);
                           });
            };
            const auto rounded = [&] { return rounded_on(target, own_edges); };
            // Over the holes beside the edges (over_openings, mitcad#6249),
            // in place of `made` where given.
            const auto past_holes = [&](const ShapePtr& made) -> ShapePtr {
              const auto reach = [&](const Shape& body, const std::vector<int>& own) {
                return largest_contact(body, sets, own);
              };
              return over_openings(
                  feature, "fillet", target, own_edges, reach, largest_size(sets), made,
                  [&](const Shape& body, const std::vector<int>& own) {
                    return rounded_beside_no_holes(feature, body, own, reach(body, own), rounded_on);
                  },
                  rounded_on);
            };
            // At the exact size, before the 0.1 % smaller retry; not for
            // setback corners.
            const auto at_size = [&] {
              return scale == 1.0 && !any_blended && rolling_ball_corners
                         ? or_mitred(feature, target, sets, own_edges, rounded)
                         : rounded();
            };
            if (scale != 1.0) {
              if (quick || t_exact_size_pass) {
                throw std::runtime_error("no smaller retry on the first pass");
              }
              return kept_closed(at_size());
            }
            try {
              if (known_failure && &target == &input && own_edges == known_edges) {
                std::rethrow_exception(known_failure);
              }
              ShapePtr made = kept_closed(at_size());
              // (Where it runs over holes beside a concave edge and stands
              // out past the body there: over_openings, mitcad#6249. Not of
              // a probe, whose body is thrown away.)
              if (made && constant && !(probing && &target == &input)) {
                if (ShapePtr over = past_holes(made)) {
                  return over;
                }
              }
              // (Where the kernel ran the rounding on past a chain's end
              // into the material beyond the end face's plane, ended on
              // that plane instead: ended_where_run_past, mitcad#2545.)
              if (made) {
                double reach = 0.0;
                try {
                  reach = contact();
                } catch (const Cancelled&) {
                  throw;
                } catch (...) {
                  reach = 0.0;
                }
                // (A group of edges built alone only to tell whether it builds
                // at its exact size (`probing`, the groups of one kind below):
                // the rounding is not ended where it ran past a chain's end
                // nor carried on past an end, which never fail and only reshape
                // a body the probe throws away (mitcad#4855: a group of a
                // pattern's rounding took 22 s alone, 2 s of it in the kernel's
                // roundings, before all the groups were built together with
                // those steps again).
                const bool probe = probing && &target == &input;
                if (reach > 0.0) {
                  // (Where the kernel rolled the ball on a narrow face's far
                  // edge although that ball cuts into a face beyond, which
                  // stops it first: the ball resting on that face instead,
                  // rolled_past.hpp, mitcad#3106.)
                  ShapePtr rolled;
                  {
                    const TryTime time(feature, "rounding rolled past a narrow face");
                    rolled = rolled_over(feature, target, sets, own_edges, reach, true);
                  }
                  if (rolled) {
                    return kept_closed(rolled);
                  }
                }
                if (reach > 0.0 && !probe) {
                  const auto rounded_inward = [&](const Shape& on, const std::vector<int>& edges) -> ShapePtr {
                    ShapePtr built = rounded_on(on, edges);
                    if (built && folded_out(on, edges, *built)) {
                      return nullptr;
                    }
                    return built;
                  };
                  ShapePtr ended;
                  {
                    const TryTime time(feature, "rounding ended where it ran past a chain's end");
                    ended = ended_where_run_past(target, own_edges, reach, feature + ":fillet(", *made, rounded_inward);
                  }
                  if (ended) {
                    return ended;
                  }
                  // (Where the kernel ended the rounding on an end face
                  // narrower than its section while a face it runs along
                  // goes on past the end, carried on along its edge's line
                  // as far as it takes material: carried_on_past_ends,
                  // mitcad#4266.)
                  ShapePtr carried;
                  {
                    const TryTime time(feature, "rounding carried on past a chain's end");
                    carried = carried_on_past_ends(target, own_edges, reach, feature + ":fillet(", *made, rounded_inward);
                  }
                  if (carried) {
                    return kept_closed(carried);
                  }
                }
              }
              return made;
            } catch (const std::invalid_argument&) {
              throw;
            } catch (const Cancelled&) {
              throw;
            } catch (...) {
              if (quick || t_exact_size_pass) {
                if (probing && &target == &input) {
                  known_failure = std::current_exception();
                  known_edges = own_edges;
                }
                throw;
              }
              const auto ends = [&](const Shape& body) {
                return groove_ends_rounded(feature, body, sets, own_edges);
              };
              const auto rolled = [&](const Shape& body, double reach) {
                return rolled_over(feature, body, sets, own_edges, reach);
              };
              const auto on_far_edges = [&](const Shape& body) {
                return rolled_on_far_edges(feature, body, sets, own_edges);
              };
              if (constant && holes_first) {
                const TryTime time(feature, "over the holes beside the edges");
                if (ShapePtr over = past_holes(nullptr)) {
                  return over;
                }
              }
              try {
                // (Timed with its ways marked, mitcad#4855.)
                const TryTime time(feature, "past the narrow faces");
                ShapePtr past = kept_closed(past_narrow_faces(feature, target, own_edges, contact(), rounded_on, rings,
                                                              ends, rolled, on_far_edges, &reach_by_place, constant));
                if (constant) {
                  if (ShapePtr over = past_holes(past)) {
                    return over;
                  }
                }
                return past;
              } catch (const std::invalid_argument&) {
                throw;
              } catch (const Cancelled&) {
                throw;
              } catch (...) {
                // Groups of edges whose roundings cannot meet, one group
                // after the other at the exact size, as a feature for each
                // group builds them, where that is the body the build of
                // all at once would be (groups_apart, mitcad#2165); else
                // the error stands (the 0.1 % smaller retry follows).
                const auto exact_on = [&](const Shape& on, const std::vector<int>& edges,
                                          bool past_narrow) -> ShapePtr {
                  const auto rounded_here = [&] { return rounded_on(on, edges); };
                  try {
                    return !any_blended && rolling_ball_corners
                               ? or_mitred(feature, on, sets, edges, rounded_here)
                               : rounded_here();
                  } catch (const std::invalid_argument&) {
                    throw;
                  } catch (const Cancelled&) {
                    throw;
                  } catch (...) {
                    // (The only group beside narrow faces: its way past
                    // them ran with all the edges, at the same reach where
                    // the group holds the edge the rounding reaches
                    // farthest from, mitcad#5445.)
                    if (!past_narrow) {
                      const double whole_reach = contact();
                      if (largest_contact(on, sets, edges) >= whole_reach - 1.0e-9 * std::max(1.0, whole_reach)) {
                        mark_try("a group's way past the narrow faces left out: run with all the edges");
                        throw;
                      }
                    }
                    const auto rings_here = [&](const Shape& b) { return ring_fillet(feature, b, sets, edges); };
                    const auto ends_here = [&](const Shape& b) {
                      return groove_ends_rounded(feature, b, sets, edges);
                    };
                    const auto rolled_here = [&](const Shape& b, double reach) {
                      return rolled_over(feature, b, sets, edges, reach);
                    };
                    const auto on_far_edges_here = [&](const Shape& b) {
                      return rolled_on_far_edges(feature, b, sets, edges);
                    };
                    return past_narrow_faces(feature, on, edges, largest_contact(on, sets, edges), rounded_on,
                                             rings_here, ends_here, rolled_here, on_far_edges_here,
                                             &reach_by_place, constant);
                  }
                };
                ShapePtr apart;
                {
                  // (Timed, mitcad#4855.)
                  const TryTime time(feature, "groups of edges apart");
                  apart = groups_apart(target, own_edges, seed_order(target, sets, own_edges), contact(), exact_on,
                                       &reach_by_place);
                }
                if (apart) {
                  if (!closed_target || closed_solids(apart->occt())) {
                    if (constant) {
                      if (ShapePtr over = past_holes(apart)) {
                        return over;
                      }
                    }
                    return apart;
                  }
                }
                // (Holes beside a concave edge last, mitcad#6249: what the
                // ways above build keeps their result, mitcad#6336.)
                if (constant) {
                  const TryTime time(feature, "over the holes beside the edges");
                  if (ShapePtr over = past_holes(nullptr)) {
                    return over;
                  }
                }
                throw;
              }
            }
          });
        }, rings);
      };
      // A boss or pin standing on a face beside a convex edge within the
      // rounding's contact along that face, sharp-footed or with a rounded
      // foot, on a flat or curved face (protrusion_in_band.hpp,
      // mitcad#3267): the rounding takes away the material under its band,
      // the foot of what stands there with it, so no rounding of that size
      // ends on the face there. Built as the face rounded as if the
      // material were not there, the material joined again whole, its faces
      // grown down to meet the rounding (over_cutouts, mitcad#311), where
      // the body cleared so has no such material left in a band; else
      // refused in words, before every other way round a failure (the
      // narrow faces continued took the material's foot for a narrow face's
      // far edge and cut the material away by the rounding continued).
      // Material whose foot lies within the contact all along the edge is
      // left to those ways: a wall beyond a narrow ledge (a spike's foot
      // round a block's top, mitcad#2352), onto which the ball rolls; over
      // it, the ledge's plane continued under the wall left a step or a
      // sharp edge.
      if (constant) {
        const detail::SectionReach contact_on = rounding_contact(input, sets, selected);
        if (const std::optional<detail::ProtrusionInBand> in_band =
                find_protrusion_in_band(input, selected, contact_on, true)) {
          // Material whose feet are all rounded, rising tangentially out of
          // the face, and touch the edge (mitcad#3944: a boss's foot
          // rounding whose contact touches the edge's other face where the
          // edge runs past it): the ball rolls on from the face onto the
          // foot's rounding, as onto a face that goes on from it. That is
          // the geometry kernel's own rolling ball: one plain try at the
          // exact size on a copy of the input (none of dress's retries,
          // which cost a whole try each where it fails, and none of the
          // ways past narrow faces, which cut the material away), as one
          // closed body. Where it fails, as before: over the material,
          // else refused. A rounded foot farther in is left to those: the
          // rounding would cut it.
          if (in_band->rounded_feet_at_edge_only) {
            ShapePtr rolled;
            try {
              OCC_CATCH_SIGNALS
              const ShapePtr copy = detail::working_copy(input);
              rolled = round_edges(feature, *copy, sets, selected, rolling_ball_corners, 1.0, false);
            } catch (const Cancelled&) {
              throw;
            } catch (...) {
              rolled = nullptr;
            }
            if (rolled && closed_solids(rolled->occt()) == closed_solids(input.occt())) {
              return rolled;
            }
          }
          ShapePtr over;
          try {
            over = over_cutouts(input, sets, selected,
                                [&](const Shape& cleared, const std::vector<int>& own) -> ShapePtr {
                                  // (Every selected edge still there to round: none on the material
                                  // taken away, such as the foot of the boss itself.)
                                  for (int e = 0; e < input.edge_count() && e < static_cast<int>(selected.size());
                                       ++e) {
                                    if (selected[static_cast<std::size_t>(e)] < 0) {
                                      continue;
                                    }
                                    const std::string& name = input.edge_name(e);
                                    const std::vector<int> found =
                                        name.empty() ? std::vector<int>() : cleared.find_edges(name);
                                    if (std::none_of(found.begin(), found.end(), [&](int i) {
                                          return i >= 0 && i < static_cast<int>(own.size()) &&
                                                 own[static_cast<std::size_t>(i)] >= 0;
                                        })) {
                                      throw std::runtime_error("a selected edge lies on the material taken away");
                                    }
                                  }
                                  if (find_protrusion_in_band(cleared, own, rounding_contact(cleared, sets, own),
                                                              true)) {
                                    throw std::runtime_error("material still stands in the rounding's band");
                                  }
                                  return build(cleared, own);
                                });
          } catch (const Cancelled&) {
            throw;
          } catch (...) {
            over = nullptr;
          }
          if (over) {
            return over;
          }
          refuse_protrusion_in_band("fillet", "rounding", input, *in_band);
        }
      }
      // Edges in groups the kernel rounds apart (the copies of a pattern's
      // rounding, at its elements: mitcad#2161): where they do not build at
      // their exact size together, each group on its own, one after
      // another, with all the ways round a failure; only where a group's
      // edges are not found on the body the groups before it made, all of
      // them together with those ways, as before (a group that fails with
      // every way ends the fillet, groups_one_by_one, mitcad#4841). The ways
      // round a failure on all the groups at once (a narrow face continued
      // at one element) took 90 s on a pattern's seven copies, where the
      // copies one by one took 5 s. Contours on one face apart by more than
      // twice the rounding's reach (its size or the farthest its contact
      // lies from its edge) are rounded apart.
      double reach = largest_size(sets);
      try {
        reach = std::max(reach, largest_contact(input, sets, selected));
      } catch (const Cancelled&) {
        throw;
      } catch (...) {
      }
      const std::vector<std::vector<int>> groups = independent_edge_groups(input, selected, 2.0 * reach);
      // (For the foot corners' passes of the builds on the input below,
      // first_in_own_groups, mitcad#5289.)
      const ApartGroupsScope apart_groups(input, groups);
      if (!groups.empty()) {
        // Groups of one kind (the copies of a pattern's rounding,
        // one_group_of_each_kind) are tried first one of each kind alone
        // at its exact size (mitcad#3375): where one of them fails so, all
        // of them together fail too, as the kernel rounds the groups apart,
        // and they are not tried together. Failing together cost the
        // kernel each group's failure: 16 s on a pattern's four copies of a
        // fin's rounding whose foot edges the kernel fails at their exact
        // size (3.2 s a copy), before the groups one by one built them.
        // The group that failed is then built first, on the input, where
        // its try at its exact size is not made again. Not where on this
        // body the tries alone would cost half of all the groups' build or
        // more (detail::alone_first_pays, mitcad#5617: on a body of 800
        // faces a corner alone cost as much as four together, most of a try
        // being work on the whole body, and the try roughly doubled a
        // rounding that builds).
        bool together = true;
        std::vector<std::vector<int>> ordered = groups;
        // (Traced where there are groups to tell apart, mitcad#4396.)
        const bool traced = groups.size() > 1;
        if (traced) {
          fillet_trace(feature, std::to_string(groups.size()) + " edge groups apart");
        }
        quick = true;
        bool weighed_out = false;
        const std::vector<std::size_t> probed = one_group_of_each_kind(input, groups, alike_sets(sets), &weighed_out);
        if (traced && weighed_out) {
          fillet_trace(feature, "groups of one kind not tried alone first: on a body of " +
                                    std::to_string(input.face_count()) +
                                    " faces a group alone costs about as much as all of them together");
        }
        for (const std::size_t g : probed) {
          probing = true;
          const auto start = std::chrono::steady_clock::now();
          try {
            build(input, groups[g]);
            if (traced) {
              fillet_trace(feature, "group " + std::to_string(g + 1) + " alone at its exact size: built " +
                                        seconds_since(start));
            }
          } catch (const Cancelled&) {
            quick = false;
            probing = false;
            throw;
          } catch (...) {
            if (traced) {
              fillet_trace(feature, "group " + std::to_string(g + 1) + " alone at its exact size: failed " +
                                        seconds_since(start) + ": " + detail::handled_error());
            }
            together = false;
            std::rotate(ordered.begin(), ordered.begin() + static_cast<std::ptrdiff_t>(g),
                        ordered.begin() + static_cast<std::ptrdiff_t>(g) + 1);
          }
          probing = false;
          if (!together) {
            break;
          }
        }
        if (together) {
          const auto start = std::chrono::steady_clock::now();
          try {
            ShapePtr all = build(input, selected);
            quick = false;
            if (traced) {
              fillet_trace(feature, "all groups together at their exact size: built " + seconds_since(start));
            }
            return all;
          } catch (const Cancelled&) {
            quick = false;
            throw;
          } catch (...) {
            const std::string failure = detail::handled_error();
            if (traced) {
              fillet_trace(feature, "all groups together at their exact size: failed " + seconds_since(start) +
                                        ": " + failure);
            }
            // The group the kernel failed at, where the error names the
            // edges of one group (mitcad#4855): alone at its exact size it
            // fails so too, as the kernel rounds the groups apart (as for a
            // group of one kind above). It is built first, on the input,
            // its try at its exact size not made again. Built after the
            // others, it was tried at its exact size once more on their
            // body: 10 s of a rounding's 27 s, where the kernel took 5 s
            // over the group's other contour before failing (twice, in the
            // sets' order and in the body's).
            bool kernel_failed = false;
            try {
              throw;
            } catch (const std::invalid_argument&) {
              kernel_failed = false;
            } catch (...) {
              kernel_failed = true;
            }
            if (kernel_failed) {
              if (const std::optional<std::size_t> g = group_named_in_error(input, groups, failure)) {
                known_failure = std::current_exception();
                known_edges = groups[*g];
                std::rotate(ordered.begin(), ordered.begin() + static_cast<std::ptrdiff_t>(*g),
                            ordered.begin() + static_cast<std::ptrdiff_t>(*g) + 1);
                if (traced) {
                  fillet_trace(feature, "group " + std::to_string(*g + 1) +
                                            " named by that failure: built first, not again at its exact size");
                }
              }
            }
          }
        }
        quick = false;
        // (A group the kernel cannot build, over the cut-outs of its faces
        // as all of them at once below, mitcad#4396.)
        const auto over = [&](const Shape& on, const std::vector<int>& own) -> ShapePtr {
          // (None on a weighted fillet's first pass, t_exact_size_pass.)
          if (t_exact_size_pass) {
            return nullptr;
          }
          return over_cutouts(on, sets, own, build);
        };
        // A group that fails on its own with every way and over its
        // cut-outs ends the fillet with its error: the groups do not meet,
        // so all of them at once with every way fails there too, after
        // every way has been tried on all the groups (mitcad#4841: 17 s past
        // a definition's share on a rounding of four groups whose second
        // the kernel cannot build, where the group took 3 s).
        std::exception_ptr group_failure;
        if (ShapePtr apart = groups_one_by_one(feature, input, ordered, build, over, &group_failure)) {
          // Each group is checked on its own, but one built past a narrow
          // face may leave a face that the next group's rounding then takes
          // away but for a small piece, which only the warning of
          // without_remnants tells (mitcad#6249: the foot of a wall with
          // holes beside it, its ball on the wall's plane continued, left a
          // ledge 0.4 mm wide beside the shorter tube on the wall; the
          // rounding at the tube's end left a piece of it). Where holes lie
          // beside the edges, the groups are then built once more with the
          // way over the holes first, and that body taken where it is closed,
          // the check finds nothing on it and it leaves no such piece; else
          // the first stands, its warning with it.
          const auto leaves_pieces = [&](const Shape& made) {
            bool left = false;
            without_remnants(detail::join_same_surfaces(canonical(input, detail::working_copy(made))), input, owner,
                             chain_follows(sets), largest_contact(input, sets, owner), feature, "fillet", &left);
            return left;
          };
          try {
            OCC_CATCH_SIGNALS
            if (constant && detail::dressup_side(input, selected) == detail::DressupSide::Outside &&
                detail::reaches_openings(input, selected, largest_contact(input, sets, selected)) &&
                leaves_pieces(*apart)) {
              fillet_trace(feature, "groups one by one: small pieces of a face left; again, over the holes first");
              holes_first = true;
              const ShapePtr again = groups_one_by_one(feature, input, ordered, build, over);
              holes_first = false;
              if (again && closed_solids(again->occt()) &&
                  detail::dressup_check(input, *again, feature, "fillet", detail::DressupSide::Outside,
                                        largest_size(sets))
                      .empty() &&
                  !leaves_pieces(*again)) {
                fillet_trace(feature, "groups one by one: over the holes first: taken");
                return again;
              }
              fillet_trace(feature, "groups one by one: over the holes first: not taken");
            }
          } catch (const Cancelled&) {
            throw;
          } catch (...) {
            holes_first = false;
          }
          return apart;
        }
        if (group_failure) {
          if (traced) {
            fillet_trace(feature, "all groups at once left out: a group fails on its own with every way");
          }
          std::rethrow_exception(group_failure);
        }
        known_failure = nullptr;
      }
      const bool all_traced = groups.size() > 1;
      const auto all_start = std::chrono::steady_clock::now();
      try {
        ShapePtr all = build(input, selected);
        if (all_traced) {
          fillet_trace(feature, "all groups at once with every way: built " + seconds_since(all_start));
        }
        return all;
      } catch (const Cancelled&) {
        if (all_traced) {
          fillet_trace(feature, "all groups at once with every way: cancelled " + seconds_since(all_start));
        }
        throw;
      } catch (const std::runtime_error&) {
        if (all_traced) {
          fillet_trace(feature, "all groups at once with every way: failed " + seconds_since(all_start) + ": " +
                                    detail::handled_error() + "; on over the cut-outs");
        }
        // Where the geometry kernel cannot build it, the roundings may run
        // over cut-outs or protrusions of their faces: built on the body with
        // them cleared back to the faces' surfaces, and put back
        // (mitcad#311). Else the kernel's error stands.
        ShapePtr over;
        try {
          // (Timed, mitcad#4855.)
          const TryTime time(feature, "over the cut-outs");
          over = t_exact_size_pass ? nullptr : over_cutouts(input, sets, selected, build);
        } catch (const Cancelled&) {
          throw;
        } catch (...) {
          over = nullptr;
        }
        if (over) {
          return over;
        }
        throw;
      }
    }); });
      // (The faces put on their surfaces timed apart from the build: on a
      // text's letters rounded one by one it took about as long as the
      // kernel's rounding, mitcad#4916.)
      {
        TryTime on_surfaces(feature, "fillet's faces put on their surfaces");
        result = canonical(input, std::move(built));
      }
      through_canonical = result != nullptr;
    }
    // (Whichever way it was built.)
    if (result) {
      require_closed(given.occt(), result->occt(), "fillet");
    }
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error& error) {
    // A rounding of straight edges between planes whose section meets the
    // face at a chain's end only past where a face beside the edge ended
    // (GitHub #1216's 6 mm rounding after its bevel, mitcad#3595): the
    // kernel's rounding of the part before that end, its section carried
    // straight on until it leaves the body (rounded_past_end_faces). Only
    // after every way above failed, by the outermost fillet() alone (not
    // again in each inner try), and checked by geometry first.
    ShapePtr past;
    try {
      OCC_CATCH_SIGNALS
      const auto radius_of = [&](int e) {
        const int s = e >= 0 && e < static_cast<int>(owner.size()) ? owner[static_cast<std::size_t>(e)] : -1;
        if (s < 0) {
          return 0.0;
        }
        const FilletSet& set = sets[static_cast<std::size_t>(s)];
        return set.size == FilletSize::Constant && !shaped(set) ? set.radius : 0.0;
      };
      const detail::DressPart dress =
          [&](const Shape& part, const std::vector<std::tuple<int, std::string, std::string>>& edges) -> ShapePtr {
        std::vector<FilletSet> on_part;
        std::map<int, std::size_t> index_of;
        std::vector<std::pair<std::string, std::string>> renames;
        for (const auto& [set, name, named] : edges) {
          auto found = index_of.find(set);
          if (found == index_of.end()) {
            FilletSet copy = sets[static_cast<std::size_t>(set)];
            copy.edges.clear();
            copy.faces.clear();
            found = index_of.emplace(set, on_part.size()).first;
            on_part.push_back(std::move(copy));
          }
          on_part[found->second].edges.push_back(name);
          if (name != named) {
            renames.emplace_back(name, named);
          }
        }
        // (The kernel's one plain try on the part.)
        const ShapePtr made =
            round_edges(feature, part, on_part, select_edges(part, on_part), rolling_ball_corners, 1.0, false);
        if (!made || !closed_solids(made->occt())) {
          return nullptr;
        }
        return with_input_names(with_renames(made, renames), part, input);
      };
      if (t_fillet_depth == 1 && !t_exact_size_pass) {
        past = detail::rounded_past_end_faces(feature, input, owner, radius_of, dress);
      }
    } catch (const Cancelled&) {
      throw;
    } catch (...) {
      past = nullptr;
    }
    // Roundings wider than strips that end in a point at both ends (a boss's
    // top or a shallow pocket's ceiling cut across a round wall), each ball
    // resting on its strip's far edge (rolled_rim.hpp, mitcad#4251): where
    // the narrow faces continued past their far edges (mitcad#1819's rule,
    // which a groove's end cap rounded wider than it is high keeps) cannot
    // be built either; the geometry kernel cannot rest a ball on an edge.
    // Also by the outermost fillet() alone, never throwing but for a cancel.
    if ((!past || !closed_solids(past->occt())) && constant && t_fillet_depth == 1) {
      std::vector<detail::MitredEdge> on_rims;
      for (int e = 0; e < input.edge_count() && e < static_cast<int>(owner.size()); ++e) {
        const int s = owner[static_cast<std::size_t>(e)];
        if (s >= 0) {
          on_rims.push_back({e, sets[static_cast<std::size_t>(s)].radius});
        }
      }
      if (ShapePtr rested = detail::rolled_on_strip_rims(feature, input, on_rims)) {
        past = std::move(rested);
      }
    }
    // The fillet again with the chains turned, so the kernel starts their
    // contours from their other ends (from_other_ends, mitcad#5706): after
    // every way above failed, by the outermost fillet() alone. Its result is
    // the fillet's on that body, the same geometry. At the exact size with
    // none of the ways round a failure (t_exact_size_pass: no rings, no
    // 0.1 % smaller retry, no ways past narrow faces or over cut-outs),
    // which all ran on the input above: a fillet refused there costs only
    // the kernel's plain tries again, not every way twice over (a too large
    // rounding on a sheet's rim ran into the kernel's time limit so).
    if ((!past || !closed_solids(past->occt())) && t_fillet_depth == 1 && !t_exact_size_pass) {
      const auto trace = [&](const std::string& what) { fillet_trace(feature, "chains from their other ends: " + what); };
      if (ShapePtr turned = from_other_ends(
              given, sets,
              [&](const Shape& body, const std::vector<FilletSet>& on_body) {
                const TryTime time(feature, "chains from their other ends");
                const ExactSizePassScope exact;
                return fillet(feature, body, on_body, rolling_ball_corners);
              },
              trace)) {
        if (closed_solids(turned->occt())) {
          return turned;
        }
        trace("the result is not closed solids");
      }
    }
    if (!past || !closed_solids(past->occt())) {
      const std::string cause = narrow_face_cause(input, sets, owner);
      if (cause.empty()) {
        throw;
      }
      throw std::runtime_error(with_cause(error.what(), cause));
    }
    result = past;
  }
  // (A result the kernel's dressup did not make here, a groove's end balls
  // or a way past a chain's end: its walked faces on their surfaces; the
  // join below makes the pieces one.)
  if (!through_canonical) {
    result = walked_outermost(input, result, false);
  }
  // A result whose made faces reach to the wrong side of the body (a folded
  // or spiked corner) gets a warning, never a refusal (mitcad#1253).
  const auto warned = [&](const ShapePtr& rounded) {
    // (Faces of one surface joined, mitcad#1261; pieces of a face it takes
    // away removed, mitcad#1821.)
    TryTime time(feature, "fillet's result: faces joined, pieces removed, checked");
    const ShapePtr joined = detail::join_same_surfaces(rounded);
    time.mark("joined");
    const ShapePtr built = without_remnants(joined, input, owner, chain_follows(sets),
                                            largest_contact(input, sets, owner), feature, "fillet");
    time.mark("pieces removed");
    if (built) {
      if (const auto side = detail::dressup_side(input, owner)) {
        detail::DressupFinding warning =
            detail::dressup_check(given, *built, feature, "fillet", *side, largest_size(sets));
        if (!warning.empty()) {
          built->add_note(std::move(warning.text), std::move(warning.places));
        }
      }
    }
    return built;
  };
  // (The joined pieces split again: the body keeps its thread a turn a face,
  // as later operations near it take far longer on faces of many turns.)
  if (!result || pieces.empty()) {
    return warned(result);
  }
  ShapePtr split;
  try {
    split = detail::split_joined_pieces(*result, given, pieces, feature, "fillet", 3.0 * reach_of_sets());
  } catch (const Standard_Failure&) {
    split = nullptr;
  }
  return warned(split ? split : result);
}

ShapePtr fillet(const std::string& feature, const Shape& body, const std::vector<std::string>& edges,
                double radius) {
  FilletSet set;
  set.edges = edges;
  set.radius = radius;
  return fillet(feature, body, {set});
}

namespace detail {
void refuse_fillet_edges_left_sharp(const Shape& given, const std::vector<FilletSet>& sets, const Shape& result) {
  refuse_edges_left_sharp(given, sets, result);
}

std::string refuse_unclean_fillet_result(const Shape& given, const std::vector<FilletSet>& sets,
                                         const Shape& result) {
  return refuse_unclean_result(given, sets, result);
}

LeftSharpUncheckedScope::LeftSharpUncheckedScope() : m_previous(t_left_sharp_unchecked) {
  t_left_sharp_unchecked = true;
}

LeftSharpUncheckedScope::~LeftSharpUncheckedScope() { t_left_sharp_unchecked = m_previous; }
} // namespace detail

namespace detail {
// The chamfer as the geometry kernel builds it, its errors as they come.
ShapePtr chamfer_unexplained(const std::string& feature, const Shape& input, const std::vector<ChamferSet>& sets,
                             ChamferCorner corner);
} // namespace detail

namespace {

// Whether a chamfer built past a narrow face whose far edge its contact
// touches (detail::overflow_tangent) is sound, the face beside it ending
// in a point there (mitcad#1613): one valid closed solid, and the check of
// mitcad#1253 finds nothing of the chamfer hanging out past the body or
// turned over on its surface (mitcad#1260's silent broken result).
bool sound_at_tangent(const std::string& feature, const Shape& input, const Shape& result,
                      const std::vector<int>& owner, double size) {
  int solids = 0;
  for (TopExp_Explorer ex(result.occt(), TopAbs_SOLID); ex.More(); ex.Next()) {
    ++solids;
  }
  if (solids != 1 || !closed_solids(result.occt()) || !BRepCheck_Analyzer(result.occt()).IsValid()) {
    return false;
  }
  const std::optional<detail::DressupSide> side = detail::dressup_side(input, owner);
  return !side || detail::dressup_check(input, result, feature, "chamfer", *side, size).empty();
}

// Up to three names of a list, then how many more.
std::string some_names(const std::vector<std::string>& names) {
  std::string text;
  for (std::size_t i = 0; i < names.size() && i < 3; ++i) {
    text += (i == 0 ? "" : ", ") + names[i];
  }
  if (names.size() > 3) {
    text += " and " + std::to_string(names.size() - 3) + " more";
  }
  return text;
}

// What a chamfer the geometry kernel failed to build was asked for, for
// its error (mitcad#1185): the selected edges, and the faces the chains of
// them (with the tangent chains the sets follow) end against: those at a
// chain's end vertex beside its last edge's own two faces, where a bevel
// has to stop. "edge E{…}, its chain ending against face F3:chamfer(…)".
std::string chamfer_context(const Shape& body, const std::vector<ChamferSet>& sets, const std::vector<int>& owner) {
  std::vector<std::string> selected;
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    if (owner[static_cast<std::size_t>(edge)] >= 0) {
      const std::string& name = body.edge_name(edge);
      selected.push_back(name.empty() ? "an unnamed edge" : name);
    }
  }
  std::string text = (selected.size() == 1 ? "edge " : std::to_string(selected.size()) + " edges (") +
                     some_names(selected) + (selected.size() == 1 ? "" : ")");
  std::vector<int> chain = owner;
  std::vector<char> follows;
  for (const ChamferSet& set : sets) {
    follows.push_back(follows_own_chain(set) ? 1 : 0);
  }
  try {
    OCC_CATCH_SIGNALS
    detail::follow_tangent_chains(body, chain, follows);
  } catch (const Standard_Failure&) {
    chain = owner;
  }
  using Ancestors = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;
  Ancestors edges_at;
  Ancestors faces_at;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_FACE, faces_at);
  std::set<std::string> seen;
  std::vector<std::string> against;
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    if (chain[static_cast<std::size_t>(edge)] < 0) {
      continue;
    }
    const std::array<int, 2> own = body.edge_faces(edge);
    const TopoDS_Edge& current = TopoDS::Edge(body.edge(edge));
    if (TopExp::FirstVertex(current).IsSame(TopExp::LastVertex(current))) {
      continue; // (a closed edge has no end)
    }
    for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(current), TopExp::LastVertex(current)}) {
      const int iv = edges_at.FindIndex(vertex);
      if (vertex.IsNull() || iv == 0) {
        continue;
      }
      int chained = 0;
      for (const TopoDS_Shape& other : edges_at.FindFromIndex(iv)) {
        const int index = body.edge_index(other);
        chained += index >= 0 && chain[static_cast<std::size_t>(index)] >= 0 ? 1 : 0;
      }
      if (chained != 1) {
        continue;
      }
      const int jv = faces_at.FindIndex(vertex);
      if (jv == 0) {
        continue;
      }
      for (const TopoDS_Shape& face : faces_at.FindFromIndex(jv)) {
        const int index = body.face_index(face);
        if (index < 0 || index == own[0] || index == own[1] || body.face_names(index).empty()) {
          continue;
        }
        const std::string& name = body.face_names(index).front();
        if (seen.insert(name).second) {
          against.push_back(name);
        }
      }
    }
  }
  if (!against.empty()) {
    text += std::string(selected.size() == 1 ? ", its chain" : ", their chains") + " ending against " +
            (against.size() == 1 ? "face " : "faces ") + some_names(against);
  }
  return text;
}

// The face each edge of `chain` (the selection `owner` with the tangent
// chains the sets follow) has its set's first distance measured on, for
// the sets of two distances or a distance and an angle (-1 elsewhere): as
// the geometry kernel takes it, the face of the edge a contour is added
// with (its set's first listed edge, chamfer_seed_order; measured_face),
// carried along the contour to the edges that continue it smoothly, each
// taking the face beside it on the same side (the same face, or the one
// whose normal at their common vertex lies nearest that face's).
std::vector<int> measured_along(const Shape& body, const std::vector<ChamferSet>& sets, const std::vector<int>& owner,
                                const std::vector<int>& chain) {
  std::vector<int> measured(static_cast<std::size_t>(body.edge_count()), -1);
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_at;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
  // Where an edge leaves a vertex of it (its direction away from it).
  const auto leaving = [](const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) -> std::optional<gp_Vec> {
    const BRepAdaptor_Curve curve(edge);
    const bool at_first = TopExp::FirstVertex(edge).IsSame(vertex);
    gp_Pnt p;
    gp_Vec d;
    curve.D1(at_first ? curve.FirstParameter() : curve.LastParameter(), p, d);
    if (d.Magnitude() < 1.0e-12) {
      return std::nullopt;
    }
    d.Normalize();
    return at_first ? d : d.Reversed();
  };
  const auto relative_at = [](const TopoDS_Edge& edge, const TopoDS_Vertex& vertex) {
    return TopExp::FirstVertex(edge).IsSame(vertex) ? 0.0 : 1.0;
  };
  for (const int seed : chamfer_seed_order(body, sets, owner)) {
    const int s = owner[static_cast<std::size_t>(seed)];
    if (s < 0 || measured[static_cast<std::size_t>(seed)] >= 0) {
      continue;
    }
    const ChamferSpec& spec = sets[static_cast<std::size_t>(s)].spec;
    if (spec.type == ChamferType::EqualDistance) {
      continue;
    }
    try {
      measured[static_cast<std::size_t>(seed)] = measured_face(body, seed, spec.reference_face, spec.flip);
    } catch (const std::exception&) {
      continue;
    }
    std::vector<int> queue{seed};
    while (!queue.empty()) {
      const int e = queue.back();
      queue.pop_back();
      const TopoDS_Edge& edge = body.edge(e);
      const int face = measured[static_cast<std::size_t>(e)];
      for (const TopoDS_Vertex& vertex : {TopExp::FirstVertex(edge), TopExp::LastVertex(edge)}) {
        const int iv = vertex.IsNull() ? 0 : edges_at.FindIndex(vertex);
        if (iv == 0) {
          continue;
        }
        const std::optional<gp_Vec> own = leaving(edge, vertex);
        for (const TopoDS_Shape& other : edges_at.FindFromIndex(iv)) {
          const int o = body.edge_index(other);
          if (o < 0 || o == e || chain[static_cast<std::size_t>(o)] != s ||
              measured[static_cast<std::size_t>(o)] >= 0) {
            continue;
          }
          const TopoDS_Edge& next = body.edge(o);
          const std::optional<gp_Vec> its = leaving(next, vertex);
          if (!own || !its || own->Angle(its->Reversed()) > 5.0 * detail::kTangentChainAngle) {
            continue;
          }
          const std::array<int, 2> faces = body.edge_faces(o);
          int side = faces[0] == face || faces[1] == face ? face : -1;
          if (side < 0 && faces[0] >= 0 && faces[1] >= 0) {
            const gp_Dir reference = detail::normal_on_edge(body.face(face), edge, relative_at(edge, vertex));
            const double t = relative_at(next, vertex);
            side = detail::normal_on_edge(body.face(faces[0]), next, t).Angle(reference) <=
                           detail::normal_on_edge(body.face(faces[1]), next, t).Angle(reference)
                       ? faces[0]
                       : faces[1];
          }
          if (side >= 0) {
            measured[static_cast<std::size_t>(o)] = side;
            queue.push_back(o);
          }
        }
      }
    }
  }
  return measured;
}

// A length for a message: in millimetres to a thousandth, rounded down
// (what fits stays within it), without trailing zeros: "2", "0.75".
std::string fitting_millimetres(double length) {
  const double down = std::floor(length * 1000.0 + 1.0e-6) / 1000.0;
  char text[32];
  std::snprintf(text, sizeof text, "%.3f", std::max(0.0, down));
  std::string out = text;
  while (!out.empty() && out.back() == '0') {
    out.pop_back();
  }
  if (!out.empty() && out.back() == '.') {
    out.pop_back();
  }
  return out;
}

// A chamfer whose bevel would cross itself on a flat face beside its
// chain, where the chain runs round a rounded corner (a convex arc of the
// face's boundary) of a smaller radius than the bevel reaches along that
// face (detail::crossing_bend, mitcad#4563): the bevel's line on the face
// turns inside out there and the kernel's bevel folds over into spikes and
// thin faces, which the warning of mitcad#1253 only pointed at. Refused in
// words before anything is built (std::invalid_argument: no smaller retry,
// no other way of building it), naming the largest distance that fits
// (the set's Distance, or its Distance 2 where the bevel reaches too far
// along the face Distance 2 is measured on), the edge and the rounded
// corner's face painted. Tangent Chain on: the chain the bevel runs along;
// off: the selected edges alone (the bevel's run-on past their ends is
// carried on straight or runs out, mitcad#2193, mitcad#3595, never round
// the arc at its width). Elsewhere nothing.
void refuse_crossing_bevel(const Shape& input, const std::vector<ChamferSet>& sets) {
  std::optional<detail::CrossingBend> bend;
  std::vector<int> chain;
  std::vector<int> measured;
  try {
    OCC_CATCH_SIGNALS
    const std::vector<int> owner = select_edges(input, sets);
    chain = owner;
    std::vector<char> follows;
    for (const ChamferSet& set : sets) {
      follows.push_back(follows_own_chain(set) ? 1 : 0);
    }
    detail::follow_tangent_chains(input, chain, follows);
    measured = measured_along(input, sets, owner, chain);
    bend = detail::crossing_bend(input, chain, [&](int e, int f) {
      const int s = chain[static_cast<std::size_t>(e)];
      if (s < 0) {
        return 0.0;
      }
      const ChamferSpec& spec = sets[static_cast<std::size_t>(s)].spec;
      if (spec.type == ChamferType::EqualDistance) {
        return spec.distance;
      }
      const int m = measured[static_cast<std::size_t>(e)];
      if (m < 0) {
        return 0.0;
      }
      if (spec.type == ChamferType::TwoDistances) {
        return m == f ? spec.distance : spec.distance2;
      }
      return m == f ? spec.distance : spec.distance * std::tan(spec.angle);
    });
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    return;
  }
  if (!bend) {
    return;
  }
  const ChamferSpec& spec = sets[static_cast<std::size_t>(chain[static_cast<std::size_t>(bend->edge)])].spec;
  const bool on_measured = measured[static_cast<std::size_t>(bend->edge)] == bend->face;
  // The value the reach on that face follows, and its words.
  double value = spec.distance;
  std::string as;
  if (spec.type == ChamferType::TwoDistances) {
    value = on_measured ? spec.distance : spec.distance2;
    as = on_measured ? " as Distance" : " as Distance 2";
  } else if (spec.type == ChamferType::DistanceAngle) {
    as = on_measured ? " as Distance" : " as Distance at this angle";
  }
  const std::string fits = "at most " + fitting_millimetres(value * bend->radius / bend->reach) + " mm fits" + as;
  const std::string& edge = input.edge_name(bend->edge);
  const std::vector<std::string>& rounded = input.face_names(bend->rounded);
  const std::vector<std::string>& flat = input.face_names(bend->face);
  std::vector<ErrorPlace> places{edge_place(edge)};
  if (!rounded.empty()) {
    places.push_back(face_place(rounded.front()));
  }
  throw std::invalid_argument(
      "chamfer failed; " +
      placed_error("the chamfer is wider than the rounded corner its edges run round and would cross itself there; " +
                       fits,
                   "the bevel of " + describe_edge(input, bend->edge) + " reaches " +
                       fitting_millimetres(bend->reach) + " mm along face " +
                       (flat.empty() ? std::string("(unnamed)") : flat.front()) + ", whose edge there bends round " +
                       (rounded.empty() ? std::string("an unnamed face") : "face " + rounded.front()) +
                       " with a radius of " + fitting_millimetres(bend->radius) +
                       " mm, and would cross itself there; " + fits,
                   places));
}

} // namespace

// A chamfer that the geometry kernel failed to build: its error says what
// was asked (chamfer_context), the kernel's own message kept as the detail.
// The message keeps its start ("chamfer: …", "chamfer failed …"), by which
// the .f3d import tells a failure of the kernel (kernel_failure).
ShapePtr chamfer(const std::string& feature, const Shape& input, const std::vector<ChamferSet>& sets,
                 ChamferCorner corner, const std::vector<CornerSetback>& setbacks) {
  // (A refusal ends the whole chamfer at once and reaches the caller in
  // words, mitcad#3479.)
  if (!t_dressup_running) {
    // A bevel that would cross itself round a rounded corner tighter than
    // it reaches: refused before anything is built (mitcad#4563).
    refuse_crossing_bevel(input, sets);
    // Setbacks asked for at listed blend corners (mitcad#3952), as the
    // fillet's.
    const AskedSetbacksScope asked(setbacks);
    const TryTime time(feature, "chamfer, whole");
    return refusals_in_words(
        [&] {
          if (!setbacks.empty()) {
            check_asked_setbacks(input, setbacks, chamfer_setback_corners(input, sets, corner), "chamfer");
          }
          return with_asked_patches(feature, setbacks, open_results_placed("chamfer", sets, [&] {
                                      return open_at_opposed_corner("chamfer", "bevel", input, sets,
                                                                    [&] { return chamfer(feature, input, sets, corner); });
                                    }));
        });
  }
  // (Lines where the body touches itself, inside faces: bevelled on the
  // body with them left out, mitcad#4111.)
  if (ShapePtr apart = over_touching_lines(feature, input, sets,
                                           [&](const Shape& body, const std::vector<ChamferSet>& on_body) {
                                             return chamfer(feature, body, on_body, corner);
                                           })) {
    return apart;
  }
  // (A jog narrower than a micrometre where a chain breaks: bevelled on the
  // body without it, mitcad#5169.)
  if (ShapePtr cleared = over_chain_jogs(input, sets, [&](const Shape& body, const std::vector<ChamferSet>& on_body) {
        return chamfer(feature, body, on_body, corner);
      })) {
    return cleared;
  }
  // (Edges with a corner inside them, mitcad#2736: bevelled on the body
  // split at the creases there.)
  if (ShapePtr split = over_edge_corners(feature, input, sets,
                                         [&](const Shape& body, const std::vector<ChamferSet>& on_body) {
                                           return chamfer(feature, body, on_body, corner);
                                         })) {
    return split;
  }
  // (A straight run of edges across wedges: one bevel along its whole line,
  // mitcad#4224.)
  if (ShapePtr run = over_straight_runs(feature, input, sets,
                                        [&](const Shape& body, const std::vector<ChamferSet>& rest) {
                                          return chamfer(feature, body, rest, corner);
                                        })) {
    return run;
  }
  // (Tangent Chain off on a chain that runs on: the bevel ends against the
  // face beyond the vertex, else runs out over the next edge, mitcad#2037,
  // mitcad#2193.)
  if (ShapePtr partial = over_partial_chains(
          feature, "chamfer", input, sets, true,
          [&](const std::vector<ChamferSet>& whole) { return chamfer(feature, input, whole, corner); },
          [&](const detail::PartialChain& chain, int, int) {
            return chamfer_run_out_size(input, sets[static_cast<std::size_t>(chain.set)], chain);
          },
          [&] {
            // (The contours stopped at the selected edges, mitcad#3780.)
            const KernelEndsScope scope;
            return chamfer(feature, input, sets, corner);
          },
          [&](const Shape& on, const std::vector<ChamferSet>& alone) { return chamfer(feature, on, alone, corner); })) {
    return partial;
  }
  try {
    // (Faces of one surface joined, mitcad#1261.)
    // (Pieces of a face it takes away removed, mitcad#1821.)
    TryTime time(feature, "chamfer's build: bevelled, faces joined, pieces removed, checked");
    const ShapePtr bevelled = detail::chamfer_unexplained(feature, input, sets, corner);
    time.mark("bevelled");
    const ShapePtr joined = detail::join_same_surfaces(bevelled);
    time.mark("joined");
    const ShapePtr result = without_remnants(joined, input, select_edges(input, sets), chain_follows(sets),
                                             largest_size(sets), feature, "chamfer");
    time.mark("pieces removed");
    // A result whose made faces reach to the wrong side of the body gets a
    // warning, never a refusal (mitcad#1253).
    if (const auto side = detail::dressup_side(input, select_edges(input, sets))) {
      detail::DressupFinding warning =
          detail::dressup_check(input, *result, feature, "chamfer", *side, largest_size(sets));
      if (!warning.empty()) {
        result->add_note(std::move(warning.text), std::move(warning.places));
      }
    }
    return result;
  } catch (const std::invalid_argument&) {
    throw;
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error& error) {
    const std::string message = error.what();
    if (message.find("out of memory") != std::string::npos) {
      throw;
    }
    std::string context;
    // The selected edges painted; the context names them for agents only
    // (mitcad#1612).
    std::vector<ErrorPlace> places;
    try {
      OCC_CATCH_SIGNALS
      const std::vector<int> owner = select_edges(input, sets);
      context = chamfer_context(input, sets, owner);
      for (int edge = 0; edge < input.edge_count() && edge < static_cast<int>(owner.size()); ++edge) {
        if (owner[static_cast<std::size_t>(edge)] >= 0) {
          places.push_back(edge_place(input.edge_name(edge)));
        }
      }
    } catch (...) {
      throw error;
    }
    const std::string raw = "chamfer: ";
    // (A kernel's failure that already says where keeps its places.)
    if (message.compare(0, raw.size(), raw) == 0 && message.find(kPlacedTail) == std::string::npos) {
      throw std::runtime_error(placed_error(raw + "the geometry kernel could not build the bevel of the selected edges",
                                            raw + "the geometry kernel could not build the bevel of " + context +
                                                " (kernel error: " + message.substr(raw.size()) + ")",
                                            places));
    }
    throw std::runtime_error(with_detail(message, " (" + context + ")", places));
  }
}

namespace detail {

namespace {
// Set while a failed chamfer tries the other corner types for its error,
// so that those tries do not try again.
thread_local bool trying_other_corners = false;

// The lines of the innermost DressupTraceLines living on this thread
// (mitcad#5148), or null.
thread_local std::vector<std::string>* t_trace_lines = nullptr;

// Whether MITCAD_DRESSUP_TRACE is set (not empty).
bool trace_printed() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_DRESSUP_TRACE") != 0 || value == nullptr) {
      return false;
    }
    const bool set = value[0] != '\0';
    std::free(value);
    return set;
#else
    const char* value = std::getenv("MITCAD_DRESSUP_TRACE");
    return value != nullptr && value[0] != '\0';
#endif
  }();
  return on;
}
} // namespace

// Whether the dressups' trace lines are wanted: MITCAD_DRESSUP_TRACE is
// set, or a DressupTraceLines collects them on this thread (mitcad#5148).
// (Outside the anonymous namespace: node_dressup.cpp's trace of the
// construction through the nodes and blend.cpp's of a conic re-cut ask it
// too, mitcad#5074.)
bool chamfer_trace_on() { return trace_printed() || t_trace_lines != nullptr; }

// A trace line: "dressup-trace: <line>" on standard error with
// MITCAD_DRESSUP_TRACE, and into the DressupTraceLines living on this
// thread. (Outside the anonymous namespace like chamfer_trace_on.)
void trace_line(const std::string& line) {
  if (trace_printed()) {
    std::fprintf(stderr, "dressup-trace: %s\n", line.c_str());
  }
  if (t_trace_lines != nullptr) {
    t_trace_lines->push_back(line);
  }
}

namespace {
// With MITCAD_DRESSUP_TRACE: a "dressup-trace:" line on standard error
// for a step of a chamfer that gave way to another, with why (mitcad#3951:
// a chamfer of the same definition on the same body that built in one
// .f3d import and failed in another, the trace saying neither which step
// failed nor how; the corpus check of the .f3d designs sets it, so that a
// next such run's trace says where the two part).
void chamfer_trace(const std::string& feature, const std::string& what) {
  if (chamfer_trace_on()) {
    trace_line("chamfer " + feature + ": " + what);
  }
}

// The words of the exception being handled, for chamfer_trace; called
// inside a catch block only.
std::string handled_error() {
  try {
    throw;
  } catch (const std::exception& error) {
    return error.what();
  } catch (...) {
    return "an error that is no std::exception";
  }
}
} // namespace

int corner_type_tries() { return t_corner_type_tries; }

int fold_refusals() { return t_fold_refusals; }

RoundingBuilds rounding_builds() { return t_rounding_builds; }

FailedBuildsMadeAgainScope::FailedBuildsMadeAgainScope() : m_previous(t_failed_builds_made_again) {
  t_failed_builds_made_again = true;
}

FailedBuildsMadeAgainScope::~FailedBuildsMadeAgainScope() { t_failed_builds_made_again = m_previous; }

DressupTraceLines::DressupTraceLines() : m_previous(t_trace_lines) { t_trace_lines = &m_lines; }

DressupTraceLines::~DressupTraceLines() { t_trace_lines = m_previous; }

ShapePtr chamfer_unexplained(const std::string& feature, const Shape& input, const std::vector<ChamferSet>& sets,
                             ChamferCorner corner) {
  const DressupDepthScope dressup_depth;
  // (Whether its bevels meet a corner its corner type shapes,
  // t_corner_shaped, mitcad#4875.)
  const CornerShapedScope corner_shaped;
  detail::require_surfaces(input.occt(), "chamfer");
  for (const ChamferSet& set : sets) {
    const ChamferSpec& spec = set.spec;
    detail::require_positive("chamfer distance", spec.distance);
    if (spec.type == ChamferType::TwoDistances) {
      detail::require_positive("second chamfer distance", spec.distance2);
    }
    if (spec.type == ChamferType::DistanceAngle && !(spec.angle > 0.0 && spec.angle < kHalfPi)) {
      throw std::invalid_argument("the chamfer angle must be between 0 and 90 degrees");
    }
  }
  const std::vector<int> owner = select_edges(input, sets);
  // A straight edge ending on a flat face of a rounded body smaller than
  // the bevel's section, the bevel wider than the body there (its contact
  // past both faces beside the edge): refused in words before the geometry
  // kernel (refuse_wider_than_the_body, mitcad#2229).
  {
    const auto set_of = [&](int e) -> const ChamferSet* {
      const int s = e >= 0 && e < static_cast<int>(owner.size()) ? owner[static_cast<std::size_t>(e)] : -1;
      return s < 0 ? nullptr : &sets[static_cast<std::size_t>(s)];
    };
    // (Each leg on its own face, as the chamfer measures it.)
    const detail::SectionReach leg_on = [&](int e, int f) {
      const ChamferSet* set = set_of(e);
      if (set == nullptr) {
        return 0.0;
      }
      const ChamferSpec& spec = set->spec;
      if (spec.type == ChamferType::EqualDistance) {
        return spec.distance;
      }
      const bool measured = measured_face(input, e, spec.reference_face, spec.flip) == f;
      if (spec.type == ChamferType::TwoDistances) {
        return measured ? spec.distance : spec.distance2;
      }
      return measured ? spec.distance : spec.distance * std::tan(spec.angle);
    };
    refuse_wider_than_the_body(
        "chamfer", "bevel", input, owner, leg_on, false,
        [&](int e) {
          const ChamferSet* set = set_of(e);
          return set == nullptr ? 0.0 : set->spec.distance;
        },
        "distance");
    // A boss or pin standing on a face beside a convex edge (flat or curved, its
    // foot sharp or rounded), within the bevel's reach along that face:
    // refused in words before the kernel, never built with it cut away
    // (refuse_protrusion_in_band, mitcad#3164, mitcad#3267).
    refuse_protrusion_in_band(input, owner, leg_on);
  }
  const ShapePtr result =
      canonical(input, with_own_chains("chamfer", input, sets, owner, [&](const std::vector<int>& selected) {
    const auto rings = [&](const Shape& body) { return ring_chamfer(feature, body, sets, selected); };
    return or_rings("chamfer", input, [&] {
      // A chamfer's distances are along its faces.
      const auto contact = [&] { return largest_size(sets); };
      return with_shrink_retry("chamfer", input, contact, [&](double scale) {
        const auto bevelled = [&](const Shape& target, const std::vector<int>& own_edges) {
          return dress(target, sets, own_edges, scale, feature, "chamfer", false,
                       [&](const Shape& body, const std::vector<int>& own, double size_scale, bool) {
                         return bevel(feature, body, sets, own, corner, size_scale);
                       });
        };
        // How far the chamfer reaches along each face of an edge: its leg
        // on that face, not the longer of its two (mitcad#1819: a face
        // narrower than a distance-and-angle chamfer's leg on the other face
        // only is no narrow face, and its chamfer takes no path past it).
        const detail::OverflowReach leg = [&](const Shape& body, int s, int e, int f) {
          if (s < 0 || s >= static_cast<int>(sets.size())) {
            return 0.0;
          }
          const ChamferSpec& spec = sets[static_cast<std::size_t>(s)].spec;
          if (spec.type == ChamferType::EqualDistance) {
            return spec.distance;
          }
          const bool measured = measured_face(body, e, spec.reference_face, spec.flip) == f;
          if (spec.type == ChamferType::TwoDistances) {
            return measured ? spec.distance : spec.distance2;
          }
          return measured ? spec.distance : spec.distance * std::tan(spec.angle);
        };
        // Where the chamfer is wider than a face beside its edges, never
        // smaller than asked (mitcad#1232): no 0.1 % smaller retry.
        const auto overflows = [&] {
          return detail::overflow_failure(*detail::working_copy(input), selected, largest_size(sets), "chamfer",
                                          &leg);
        };
        if (scale != 1.0) {
          if (!overflows().empty()) {
            throw std::runtime_error("the chamfer is wider than a face beside its edges");
          }
          return bevelled(input, selected);
        }
        // Over the holes beside a concave edge (over_openings, mitcad#6249),
        // in place of `made` where given.
        const auto past_holes = [&](const ShapePtr& made) {
          const auto reach = [&](const Shape&, const std::vector<int>&) { return largest_size(sets); };
          return over_openings(feature, "chamfer", input, selected, reach, largest_size(sets), made, bevelled,
                               bevelled);
        };
        // (A bevel folded out of the body, folded_out: the other tries
        // first; where none builds, it stands with the warning of
        // mitcad#1253.)
        ShapePtr folded;
        try {
          ShapePtr made = bevelled(input, selected);
          if (!made || !folded_out(input, selected, *made)) {
            // (Where it runs over holes beside a concave edge and stands out
            // past the body there, as a fillet's: over_openings,
            // mitcad#6249.)
            if (made) {
              if (ShapePtr over = past_holes(made)) {
                return over;
              }
            }
            return made;
          }
          folded = made;
          throw std::runtime_error("the chamfer folds out of the body");
        } catch (const std::invalid_argument&) {
          throw;
        } catch (const Cancelled&) {
          throw;
        } catch (...) {
          chamfer_trace(feature, "at its size: " + handled_error() + "; on past the narrow faces");
          try {
            // At the exact size, before the 0.1 % smaller retry: a chamfer
            // wider than a narrow face beside its edges goes on past the
            // face's far edge, cut by the faces beyond (mitcad#1232). Where
            // it reaches exactly to that edge, its contact touching it, the
            // face beside it ends in a point there (mitcad#1260): valid where
            // the result is one valid closed solid that nothing of the
            // chamfer hangs out of or turns over in (the check of
            // mitcad#1253 finds nothing), else refused (mitcad#1613).
            std::string tangent;
            {
              const ShapePtr copy = detail::working_copy(input);
              tangent = detail::overflow_tangent(*copy, selected, [&](int e, int f) {
                const int s = selected[static_cast<std::size_t>(e)];
                if (s < 0) {
                  return 0.0;
                }
                const ChamferSpec& spec = sets[static_cast<std::size_t>(s)].spec;
                if (spec.type == ChamferType::EqualDistance) {
                  return spec.distance;
                }
                const bool measured = measured_face(*copy, e, spec.reference_face, spec.flip) == f;
                if (spec.type == ChamferType::TwoDistances) {
                  return measured ? spec.distance : spec.distance2;
                }
                return measured ? spec.distance : spec.distance * std::tan(spec.angle);
              });
            }
            std::string why;
            bool freeform = false;
            // (On the body with the narrow faces continued, a chain ending
            // against a plane that does not reach across the bevel is ended
            // on it, ended_on_end_planes.)
            const auto bevelled_or_ended = [&](const Shape& target, const std::vector<int>& own_edges) -> ShapePtr {
              try {
                ShapePtr made = bevelled(target, own_edges);
                if (made && folded_out(target, own_edges, *made)) {
                  throw std::runtime_error("the chamfer folds out of the body");
                }
                return made;
              } catch (const std::invalid_argument&) {
                throw;
              } catch (const Cancelled&) {
                throw;
              } catch (...) {
                if (ShapePtr ended = ended_on_end_planes(target, own_edges, largest_size(sets),
                                                         feature + ":chamfer(", bevelled)) {
                  return ended;
                }
                throw;
              }
            };
            if (ShapePtr over = over_narrow_faces(feature, "chamfer", input, selected, largest_size(sets),
                                                  steepness(sets), bevelled_or_ended, &why, !tangent.empty(), &leg,
                                                  &freeform)) {
              if (tangent.empty() || sound_at_tangent(feature, input, *over, selected, largest_size(sets))) {
                // A strip of a narrow face narrower than 0.1 % of the chamfer
                // left beside it, where the chamfer is that little narrower
                // than the face (mitcad#1783), taken away with the face, as
                // after the 0.1 % smaller retry. In an importer's replay
                // strips wide enough stay, as the file's body has them
                // (keeps_strips, mitcad#5849).
                if (keeps_strips(*over, input, largest_size(sets))) {
                  chamfer_trace(feature, "past the narrow faces: the strips its exact size leaves kept");
                  return over;
                }
                if (ShapePtr whole = detail::without_strips(*over, input, largest_size(sets))) {
                  return whole;
                }
                return over;
              }
              chamfer_trace(feature, "past the narrow faces: built, but not sound where it reaches exactly to a far "
                                     "edge");
            } else {
              chamfer_trace(feature, "past the narrow faces: none built" + (why.empty() ? std::string() : ": " + why));
            }
            // A chain ending against a plane that does not reach across the
            // bevel there: ended on that plane (ended_on_end_planes, GitHub
            // #353), the bevel on the body without the material past it
            // built as above. Where the contact touches a far edge
            // (`tangent`), the result stands only where it is sound there
            // (sound_at_tangent), as past the narrow faces above: the bevel
            // of the arc between stacked offset cylinders as wide as the
            // upper side is high (geometry.fillet_stacked_cylinders, 20)
            // built past the narrow faces on none of their bodies in the
            // Windows build, only by this route (mitcad#4108).
            {
              const auto at_size_on = [&](const Shape& body, const std::vector<int>& own) -> ShapePtr {
                try {
                  ShapePtr made = bevelled(body, own);
                  if (made && !folded_out(body, own, *made)) {
                    return made;
                  }
                  trace_end_planes(made ? "the bevel of the cleared body folds out"
                                        : "the bevel of the cleared body gives nothing");
                } catch (const std::invalid_argument&) {
                  throw;
                } catch (const Cancelled&) {
                  throw;
                } catch (const std::exception& error) {
                  trace_end_planes_text("the bevel of the cleared body itself fails", error.what());
                }
                if (ShapePtr past = over_narrow_faces(feature, "chamfer", body, own, largest_size(sets),
                                                      steepness(sets), bevelled, nullptr, false, &leg)) {
                  if (keeps_strips(*past, body, largest_size(sets))) {
                    return past;
                  }
                  if (ShapePtr whole = detail::without_strips(*past, body, largest_size(sets))) {
                    return whole;
                  }
                  return past;
                }
                return nullptr;
              };
              const auto ends_start = std::chrono::steady_clock::now();
              if (ShapePtr ended =
                      ended_on_end_planes(input, selected, largest_size(sets), feature + ":chamfer(", at_size_on)) {
                if (tangent.empty() || sound_at_tangent(feature, input, *ended, selected, largest_size(sets))) {
                  return ended;
                }
                chamfer_trace(feature, "ended on the end planes: built, but not sound where it reaches exactly to a "
                                       "far edge");
              } else {
                chamfer_trace(feature, "ended on the end planes: none built in " + step_seconds(ends_start));
              }
            }
            // Over the holes beside a concave edge (mitcad#6249), after the
            // ways above: a chamfer they build keeps their result
            // (mitcad#6336: a nut's chamfer wider than its end face, whose
            // far edge is the bore's rim, is built past that narrow face;
            // built here instead, a later fillet of the design was lost).
            if (ShapePtr over = past_holes(nullptr)) {
              return over;
            }
            if (!tangent.empty()) {
              throw std::runtime_error(tangent);
            }
            // Else the error says where, and at a corner why the chamfer past
            // the narrow face failed there and which corner types build it
            // (mitcad#1238).
            // (Where a face beside the edges is a free-form B-spline surface,
            // the words say that it cannot be continued past its far edge,
            // mitcad#1849.)
            const std::string where =
                freeform ? detail::overflow_failure(*detail::working_copy(input), selected, largest_size(sets),
                                                    "chamfer", &leg, detail::kFreeformCause)
                         : overflows();
            if (where.empty()) {
              throw;
            }
            std::string at_corner;
            if (!why.empty()) {
              at_corner = "; past the narrow face the corner fails: " + why;
              std::vector<std::string> working;
              // The other corner types are built whole for the words only
              // where they can build otherwise and the words are read
              // (mitcad#4875): where no bevel of this chamfer met a vertex
              // its corner type shapes (t_corner_shaped), each builds it
              // as this one did and fails the same way; where the error
              // gives way to the selection without Mitcad's own chains
              // (t_error_gives_way) or to the bevel folded out of the body
              // (`folded`), its words are never read.
              const char* not_tried = nullptr;
              if (!trying_other_corners) {
                if (!t_corner_shaped) {
                  not_tried = "no bevel meets a vertex where three bevelled edges meet, every corner type builds it "
                              "alike";
                } else if (t_error_gives_way) {
                  not_tried = "the error gives way to the selection without its tangent chains";
                } else if (folded) {
                  not_tried = "the error gives way to the bevel folded out of the body";
                }
                if (not_tried != nullptr) {
                  chamfer_trace(feature, std::string("for the words, the other corner types: not built, ") +
                                             not_tried);
                }
              }
              if (!trying_other_corners && not_tried == nullptr) {
                struct Guard {
                  Guard() { trying_other_corners = true; }
                  ~Guard() { trying_other_corners = false; }
                  Guard(const Guard&) = delete;
                  Guard& operator=(const Guard&) = delete;
                } guard;
                for (const ChamferCorner other : {ChamferCorner::Chamfer, ChamferCorner::Miter, ChamferCorner::Blend}) {
                  if (other == corner) {
                    continue;
                  }
                  const auto start = std::chrono::steady_clock::now();
                  ++t_corner_type_tries;
                  try {
                    chamfer_unexplained(feature, input, sets, other);
                    working.emplace_back(corner_name(other));
                    chamfer_trace(feature, std::string("for the words, the corner type ") + corner_name(other) +
                                               ": built in " + step_seconds(start));
                  } catch (const Refused&) {
                    // (That corner type builds it malformed: not one that
                    // builds it, and not this chamfer's refusal.)
                    chamfer_trace(feature, std::string("for the words, the corner type ") + corner_name(other) +
                                               ": refused in " + step_seconds(start));
                  } catch (const Cancelled&) {
                    throw;
                  } catch (...) {
                    chamfer_trace(feature, std::string("for the words, the corner type ") + corner_name(other) +
                                               ": failed in " + step_seconds(start));
                  }
                }
              }
              if (!working.empty()) {
                at_corner += "; the corner type " + working.front() +
                             (working.size() > 1 ? " or " + working.back() : std::string()) + " builds it";
              }
            }
            try {
              throw;
            } catch (const OpenResult&) {
              // The kernel left a gap where the chamfer takes the narrow face
              // away: the words say which face and why it cannot, never that
              // the result is not a closed solid (mitcad#1819).
              throw std::runtime_error(where + at_corner);
            } catch (const std::exception& error) {
              // (OCCT's failures, std::exceptions too, as "chamfer: …".)
              const bool kernel = dynamic_cast<const Standard_Failure*>(&error) != nullptr;
              throw std::runtime_error(worded_failure((kernel ? "chamfer: " : "") + std::string(error.what()), where) +
                                       at_corner);
            }
          } catch (const Cancelled&) {
            throw;
          } catch (...) {
            if (folded) {
              return folded;
            }
            throw;
          }
        }
      });
    }, rings);
  }));
  // (Whichever way it was built.)
  require_closed(input.occt(), result->occt(), "chamfer");
  return result;
}

} // namespace detail

ShapePtr chamfer(const std::string& feature, const Shape& body, const std::vector<std::string>& edges,
                 const ChamferSpec& spec) {
  ChamferSet set;
  set.edges = edges;
  set.spec = spec;
  return chamfer(feature, body, {set});
}

// --- Chamfers that keep the strips they leave (mitcad#5849)

ShapePtr chamfer_keeping_strips(const std::string& feature, const Shape& body, const std::vector<ChamferSet>& sets,
                                ChamferCorner corner, const std::vector<CornerSetback>& setbacks, double kept_strip) {
  // (t_kept_strip for the chamfer on this thread, as it was after it.)
  struct Kept {
    explicit Kept(double width) : previous(t_kept_strip) { t_kept_strip = width; }
    ~Kept() { t_kept_strip = previous; }
    Kept(const Kept&) = delete;
    Kept& operator=(const Kept&) = delete;
    double previous;
  };
  const Kept kept(kept_strip > 0.0 && std::isfinite(kept_strip) ? kept_strip : 0.0);
  return chamfer(feature, body, sets, corner, setbacks);
}

// --- Setback distances per corner (mitcad#3952)

namespace {

// The setback corners round_edges makes of the edges `owner` gives sets
// (none asymmetric or G2), worked out on a probe of their contours (not
// built): fillet_setbacks' listing.
std::vector<detail::Setback> probed_setbacks(const Shape& body, const std::vector<FilletSet>& sets,
                                             const std::vector<int>& owner) {
  BRepFilletAPI_MakeFillet maker(body.occt());
  detail::ride_as_asked(maker);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    if (owner[static_cast<std::size_t>(edge)] >= 0) {
      selected.Add(body.edge(edge));
    }
  }
  maker.StopChainsAtTurns(selected);
  for (const int edge : seed_order(body, sets, owner)) {
    const int s = owner[static_cast<std::size_t>(edge)];
    if (s < 0 || maker.Contour(body.edge(edge)) != 0) {
      continue;
    }
    maker.Add(largest_radius(body, sets[static_cast<std::size_t>(s)], edge), body.edge(edge));
  }
  const std::vector<int> contour_sets = check_contours(maker, body, sets, owner);
  return fillet_setbacks(maker, body, sets, contour_sets, 1.0, true);
}

// The curvature continuous corners round_and_blend makes (where a blended
// chain meets other chains at a vertex where every edge is rounded), each
// worked out as listed (curvature_corner's `listing`), before their
// setbacks are shared out; a vertex where no such corner can be built (a
// face that is not planar, an edge that is not straight) is left out.
std::vector<detail::G2Corner> listed_g2_corners(const Shape& input, const std::vector<FilletSet>& sets,
                                                const std::vector<int>& input_owner,
                                                const std::vector<char>& blended, bool rolling_ball_corners) {
  BRepFilletAPI_MakeChamfer probe(input.occt());
  for (int edge = 0; edge < input.edge_count(); ++edge) {
    if (input_owner[static_cast<std::size_t>(edge)] >= 0 && probe.Contour(input.edge(edge)) == 0) {
      probe.Add(1.0, input.edge(edge));
    }
  }
  const std::vector<int> contour_sets = check_contours(probe, input, sets, input_owner);
  std::vector<ShapeMap> ends(contour_sets.size());
  for (std::size_t c = 0; c < contour_sets.size(); ++c) {
    const int ic = static_cast<int>(c) + 1;
    for (int ie = 1; ie <= probe.NbEdges(ic); ++ie) {
      TopExp::MapShapes(probe.Edge(ic, ie), TopAbs_VERTEX, ends[c]);
    }
  }
  std::vector<detail::G2Corner> corners;
  std::set<int> seen;
  for (std::size_t c = 0; c < contour_sets.size(); ++c) {
    if (contour_sets[c] < 0 || blended[static_cast<std::size_t>(contour_sets[c])] == 0) {
      continue;
    }
    for (std::size_t other = 0; other < contour_sets.size(); ++other) {
      for (int v = 1; other != c && v <= ends[other].Extent(); ++v) {
        const TopoDS_Shape& at = ends[other](v);
        const int vertex = input.vertex_index(at);
        if (!ends[c].Contains(at) || vertex < 0 || !seen.insert(vertex).second) {
          continue;
        }
        bool every = true;
        for (int edge = 0; edge < input.edge_count() && every; ++edge) {
          const TopoDS_Edge& e = input.edge(edge);
          every = BRep_Tool::Degenerated(e) ||
                  !(TopExp::FirstVertex(e).IsSame(at) || TopExp::LastVertex(e).IsSame(at)) ||
                  input_owner[static_cast<std::size_t>(edge)] >= 0;
        }
        if (!every) {
          continue;
        }
        try {
          OCC_CATCH_SIGNALS
          corners.push_back(curvature_corner(input, vertex, sets, input_owner, blended, rolling_ball_corners, 1.0,
                                             true));
        } catch (const Cancelled&) {
          throw;
        } catch (const std::invalid_argument&) {
          // (No such corner can be built there.)
        } catch (const Standard_Failure&) {
        }
      }
    }
  }
  return corners;
}

// The corners listed in the body's order of their vertices.
std::vector<CornerSetback> in_body_order(const Shape& body, std::vector<CornerSetback> corners) {
  const auto index = [&body](const CornerSetback& corner) {
    const std::vector<int> found = body.find_vertices(corner.vertex);
    return found.empty() ? body.vertex_count() : found.front();
  };
  std::stable_sort(corners.begin(), corners.end(),
                   [&](const CornerSetback& a, const CornerSetback& b) { return index(a) < index(b); });
  return corners;
}

} // namespace

std::vector<CornerSetback> fillet_setback_corners(const Shape& body, const std::vector<FilletSet>& sets,
                                                  bool rolling_ball_corners) {
  // (Full rounds with their radii worked out, as fillet() rounds them.)
  std::vector<FilletSet> sized = sets;
  for (FilletSet& set : sized) {
    if (set.size == FilletSize::FullRound) {
      set.radius = detail::full_round(body, set).radius;
      set.size = FilletSize::Constant;
    }
  }
  const std::vector<int> owner = select_edges(body, sized);
  std::vector<char> blended(sized.size(), 0);
  bool any_blended = false;
  for (std::size_t s = 0; s < sized.size(); ++s) {
    blended[s] = sized[s].size == FilletSize::Asymmetric || shaped(sized[s]) ? 1 : 0;
    any_blended = any_blended || blended[s] != 0;
  }
  std::vector<CornerSetback> found;
  const auto add = [&found](const std::string& vertex, double distance) {
    if (!vertex.empty() && std::none_of(found.begin(), found.end(),
                                        [&vertex](const CornerSetback& c) { return c.vertex == vertex; })) {
      found.push_back({vertex, distance});
    }
  };
  std::vector<int> plain = owner;
  if (any_blended) {
    // The G2 corners with their setbacks shared out as round_and_blend
    // shares them; the other sets' setback corners after.
    std::vector<detail::G2Corner> corners = listed_g2_corners(body, sized, owner, blended, rolling_ball_corners);
    detail::share_edges(corners, false);
    for (const detail::G2Corner& corner : corners) {
      add(corner.vertex, corner.distance);
    }
    for (int& s : plain) {
      if (s >= 0 && blended[static_cast<std::size_t>(s)] != 0) {
        s = -1;
      }
    }
  }
  if (!rolling_ball_corners && std::any_of(plain.begin(), plain.end(), [](int s) { return s >= 0; })) {
    for (const detail::Setback& setback : probed_setbacks(body, sized, plain)) {
      add(setback.vertex, setback.distance);
    }
  }
  return in_body_order(body, found);
}

std::vector<CornerSetback> chamfer_setback_corners(const Shape& body, const std::vector<ChamferSet>& sets,
                                                   ChamferCorner corner) {
  if (corner != ChamferCorner::Blend) {
    return {};
  }
  // The bevels' contours as bevel() adds them, not built.
  const std::vector<int> owner = select_edges(body, sets);
  BRepFilletAPI_MakeChamfer maker(body.occt());
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (int edge = 0; edge < body.edge_count(); ++edge) {
    if (owner[static_cast<std::size_t>(edge)] >= 0) {
      selected.Add(body.edge(edge));
    }
  }
  maker.StopChainsAtTurns(selected);
  maker.SetTangentEdges(true);
  add_chamfers(maker, body, sets, owner, 1.0);
  const std::vector<int> contour_sets = check_contours(maker, body, sets, owner);
  std::vector<CornerSetback> found;
  for (const detail::Setback& setback :
       blend_setbacks(maker, body, sets, contour_sets, corner_vertices(maker), 1.0, true)) {
    found.push_back({setback.vertex, setback.distance});
  }
  return in_body_order(body, found);
}

namespace detail {

// (One point to OCCT, one_point_edge.hpp. A closed edge's points lie within
// half its length of its vertex along it, so a length up to twice the
// vertex's tolerance keeps the whole edge within that tolerance; before
// mitcad#5650 a closed edge never counted as one point, and one 0.00000575
// long at a vertex of tolerance 0.00177 beside a reported handle's outline
// rounding brought in the try at the tight tolerances: 119 s in the OCCT
// lab, where the build at the defaults failed in 2 s.)
bool one_point_edge(const TopoDS_Edge& edge) {
  if (BRep_Tool::Degenerated(edge)) {
    return true;
  }
  const TopoDS_Vertex first_vertex = TopExp::FirstVertex(edge);
  const TopoDS_Vertex last_vertex = TopExp::LastVertex(edge);
  if (first_vertex.IsNull() || last_vertex.IsNull()) {
    return false;
  }
  if (!first_vertex.IsSame(last_vertex)) {
    return BRep_Tool::Pnt(first_vertex).Distance(BRep_Tool::Pnt(last_vertex)) <=
           BRep_Tool::Tolerance(first_vertex) + BRep_Tool::Tolerance(last_vertex);
  }
  return edge_length(edge) <= 2.0 * BRep_Tool::Tolerance(first_vertex);
}

} // namespace detail

// --- Two roundings wider than a narrow face (mitcad#5622)

// (t_contact_line_rides: with strips_rounded_apart above.)
ContactLineRidesScope::ContactLineRidesScope() : m_previous(t_contact_line_rides) { t_contact_line_rides = true; }

ContactLineRidesScope::~ContactLineRidesScope() { t_contact_line_rides = m_previous; }

namespace detail {

void ride_as_asked(BRepFilletAPI_MakeFillet& maker) { maker.RideOnContactLines(t_contact_line_rides); }

} // namespace detail

// --- An importer's fillets (mitcad#5974)

// (t_importer_fillet: with t_contact_line_rides above.)
ImporterFilletScope::ImporterFilletScope() : m_previous(t_importer_fillet) { t_importer_fillet = true; }

ImporterFilletScope::~ImporterFilletScope() { t_importer_fillet = m_previous; }

} // namespace mitcad::geometry
