// SPDX-License-Identifier: MIT
#include "mitcad/geometry/faceops.hpp"

#include <algorithm>
#include <cmath>
#include <chrono>
#include <cstdio>
#include <array>
#include <string>
#include <exception>
#include <functional>
#include <iomanip>
#include <limits>
#include <sstream>
#include <map>
#include <new>
#include <optional>
#include <set>
#include <stdexcept>
#include <thread>
#include <typeinfo>
#include <utility>
#include <vector>

#include <Adaptor3d_Curve.hxx>
#include <Adaptor3d_CurveOnSurface.hxx>
#include <BOPAlgo_Alerts.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepLib_ValidateEdge.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffset_Analyse.hxx>
#include <BRepOffset_Interval.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepOffset_Offset.hxx>
#include <ChFiDS_TypeOfConcavity.hxx>
#include <Draft_ErrorStatus.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <BRepTools.hxx>
#include <BinTools.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomLProp_SLProps.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Line.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <OSD_Exception.hxx>
#include <OSD_Signal.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopLoc_Location.hxx>
#include <Precision.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeFix_Shape.hxx>
#include <ShapeUpgrade_ShapeDivideContinuity.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Solid.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Trsf.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>

#include "canonical.hpp"
#include "carried_past.hpp"
#include "changing_edges.hpp"
#include "draft_cutouts.hpp"
#include "draft_meeting.hpp"
#include "draft_rounds.hpp"
#include "face_join.hpp"
#include "face_select.hpp"
#include "history.hpp"
#include "measured_distance.hpp"
#include "moved_seams.hpp"
#include "parting_draft.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/split.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "replace.hpp"
#include "shell_cavity.hpp"
#include "sphere_poles.hpp"
#include "surface_ends.hpp"
#include "util.hpp"
#include "wall_crossing.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kTolerance = 1.0e-6;
constexpr double kHalfPi = 1.57079632679489661923;

void require_not_negative(const char* what, double value) {
  if (!(value >= 0.0) || !std::isfinite(value)) {
    throw std::invalid_argument(std::string(what) + " must not be negative");
  }
}

// The faces of the result that an input face became: its modified images,
// or itself when it is kept unchanged.
template <class Operation>
std::vector<TopoDS_Shape> images_of(Operation& operation, const TopoDS_Shape& face,
                                    const TopoDS_Shape& result) {
  std::vector<TopoDS_Shape> images;
  if (operation.IsDeleted(face)) {
    return images;
  }
  for (const TopoDS_Shape& image : operation.Modified(face)) {
    if (image.ShapeType() == TopAbs_FACE) {
      images.push_back(image);
    }
  }
  if (images.empty()) {
    ShapeMap faces;
    TopExp::MapShapes(result, TopAbs_FACE, faces);
    if (faces.Contains(face)) {
      images.push_back(face);
    }
  }
  return images;
}

template <class Operation>
std::vector<TopoDS_Shape> generated_faces(Operation& operation, const TopoDS_Shape& source) {
  std::vector<TopoDS_Shape> faces;
  for (const TopoDS_Shape& image : operation.Generated(source)) {
    if (image.ShapeType() == TopAbs_FACE) {
      faces.push_back(image);
    }
  }
  return faces;
}

void add_names(detail::FaceNamer& namer, const TopoDS_Shape& face, const NameList& names) {
  for (const std::string& name : names) {
    namer.add(face, name);
  }
}

// True when the face lies on the surface of the reference face.
bool on_surface(const TopoDS_Face& face, const TopoDS_Face& reference) {
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const BRepAdaptor_Surface surface(face, false);
  const occ::handle<Geom_Surface> target = BRep_Tool::Surface(reference);
  for (const double s : {0.5, 0.3}) {
    const gp_Pnt p = surface.Value(u1 + (u2 - u1) * s, v1 + (v2 - v1) * (1 - s));
    GeomAPI_ProjectPointOnSurf projection(p, target);
    if (projection.NbPoints() == 0 || projection.LowerDistance() > 1.0e-6) {
      return false;
    }
  }
  return true;
}

// Runs an OCCT step, naming it in the error OCCT may raise without a message.
template <class Step>
auto step(const std::string& what, Step&& run) -> decltype(run()) {
  try {
    return run();
  } catch (const Standard_Failure& failure) {
    const std::string message = failure.what();
    throw std::runtime_error(what + (message.empty() ? "" : ": " + message));
  }
}

// Why the geometry kernel's offset of a shell failed, for the error.
std::string offset_failure(const BRepOffset_MakeOffset& offset) {
  switch (offset.Error()) {
  case BRepOffset_BadNormalsOnGeometry:
    return "shell failed; a face's normals cannot be computed everywhere";
  case BRepOffset_C0Geometry:
    return "shell failed; a face's surface has a crease (it is only C0 continuous)";
  case BRepOffset_NotConnectedShell:
    return "shell failed; the body's faces are not connected";
  case BRepOffset_CannotTrimEdges:
    return "shell failed; the offset faces' edges cannot be trimmed";
  case BRepOffset_CannotFuseVertices:
    return "shell failed; the offset faces' vertices cannot be joined";
  case BRepOffset_CannotExtentEdge:
    return "shell failed; the offset faces' edges cannot be extended";
  case BRepOffset_MixedConnectivity:
    return "shell failed; faces meet partly smoothly and partly at an angle along an edge";
  // (port patch 4473, mitcad#4473) What the kernel's Rounded join cannot
  // build, said so instead of a wall that would come out invalid.
  case BRepOffset_VanishingBesideTube:
    return "shell failed; with Rounded joins the geometry kernel cannot build the wall where a face narrower than "
           "the wall meets an edge the wall rounds (the face's offset vanishes there)";
  case BRepOffset_TangentCapCrossed:
    return "shell failed; with Rounded joins the geometry kernel cannot end the wall at a removed face that the body "
           "meets only smoothly when the inside of the wall crosses that face (a cut across its rounded edge comes "
           "within the wall's thickness of it)";
  case BRepOffset_UnknownError:
    // The offset faces leave gaps or do not close up the wall: mostly a
    // face that vanishes in the wall (a strip narrower, or a convex
    // rounding tighter, than the wall), which the kernel cannot drop. Not
    // said to depend on the thickness: some bodies fail at every thickness
    // (mitcad#4307).
    return "shell failed; the offset faces do not close up (a face narrower or more tightly "
           "curved than the wall vanishes in it, or the offsets of faces meeting along an edge do not meet)";
  default:
    return "shell failed; the thickness may be too large for the body";
  }
}

// (mitcad#5367) Why the geometry kernel's offset of a shell failed, as
// offset_failure says, for an inside wall with rounded joins (`offset`
// negative, `join` the arc) whose offset does not close up while faces
// narrower than the wall meet an edge the wall rounds
// (detail::narrow_beside_concave_edges: the step a plate leaves round the
// foot of a loft standing on it): those faces painted, their names in the
// detail. offset_failure's words elsewhere.
std::string offset_failure_at(const BRepOffset_MakeOffset& offset, const Shape& body, const std::set<int>& removed,
                              double distance, GeomAbs_JoinType join) {
  const std::string said = offset_failure(offset);
  if (offset.Error() != BRepOffset_UnknownError || join != GeomAbs_Arc || !(distance < 0.0)) {
    return said;
  }
  std::vector<int> faces;
  try {
    faces = detail::narrow_beside_concave_edges(body, removed, -distance);
  } catch (const Standard_Failure&) {
    return said;
  }
  if (faces.empty()) {
    return said;
  }
  std::vector<ErrorPlace> places;
  std::string names;
  for (const int f : faces) {
    const std::string name = detail::primary_name(body, f);
    if (name.empty()) {
      continue;
    }
    places.push_back(face_place(name));
    names += (names.empty() ? "" : ", ") + name;
  }
  if (places.empty()) {
    return said;
  }
  const std::string words =
      "shell failed; the offset faces do not close up: with Rounded joins the wall rounds the inside edge beside "
      "the painted faces, and as they are narrower than the wall, that rounding reaches past them and they vanish "
      "in it; a wall thinner than those faces are wide builds them";
  return placed_error(words, words + " (narrower than the wall: " + names + ")", places);
}

// What named_failure says of an offset that raised an error without a
// message. A shell whose cavity cannot be built either says why in words
// instead (shell_refusal); this stays in its detail.
constexpr const char* kOffsetRaised = "the geometry kernel's offset raised an error";

// A shell whose removed faces Tangent Chain carries on (the faces joined to
// them through smooth edges, mitcad#3070) over every face of the body, and
// one that fails after the chain took most of them: said in words, the
// counts in the detail.
constexpr const char* kChainTakesEvery =
    "the shell cannot remove every face of the body: with Tangent Chain on, the faces joined to a removed face "
    "through smooth edges are removed with it, and here they reach every face; turn Tangent Chain off to remove "
    "only the picked faces";
constexpr const char* kChainTakesMost =
    "shell failed; with Tangent Chain on, the faces joined to a removed face through smooth edges are removed with "
    "it, and here they take most of the body's faces, so the wall would stand on the few faces left; turn Tangent "
    "Chain off to remove only the picked faces";

// What a shell's step says of a failure it goes on from (note_failure,
// mitcad#7098): null where it is not said.
using NotedFailure = std::function<void(const std::string&)>;

// For tests (mitcad#7098): MITCAD_TEST_OCCT_REFUSES with this makes the
// kernel's offset of a shell fail and its cavity wait until it is stopped,
// as a cavity that runs past the kernel's time limit.
constexpr const char* kCavityHangs = "shell offset, cavity hangs";

// Runs the kernel's offset of a shell, giving a failure it raises without
// a message one (mitcad#158: an offset of stored B-spline roundings that
// fails to extend an edge). Other failures, out of memory among them, go
// on as they are. A test asking the kernel to refuse the shell
// (MITCAD_TEST_OCCT_REFUSES=shell, mitcad#2140; "shell offset and wall
// check", mitcad#6268, also raises an error in the cavity's first check of
// its wall; "shell and cavity offsets", mitcad#7296, also refuses each of
// the cavity's inward offsets) gets such a failure.
template <class Offset>
void named_failure(Offset&& offset) {
  try {
    if (detail::refusal_asked("shell") || detail::refusal_asked("shell offset and wall check") ||
        detail::refusal_asked("shell and cavity offsets") || detail::refusal_asked(kCavityHangs)) {
      throw Standard_Failure("");
    }
    offset();
  } catch (const Standard_Failure& failure) {
    if (std::string(failure.what()).empty()) {
      throw Standard_Failure(kOffsetRaised);
    }
    throw;
  }
}

// The sine of the angle between the normals of the edge's faces `a` and `b`
// at the edge's parameter t; -1 where a normal is not defined there.
double normals_sine(const TopoDS_Edge& edge, const TopoDS_Face& a, const TopoDS_Face& b, double t) {
  gp_Vec normals[2];
  const TopoDS_Face* faces[2] = {&a, &b};
  for (int k = 0; k < 2; ++k) {
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, *faces[k], first, last);
    if (pcurve.IsNull()) {
      return -1.0;
    }
    const gp_Pnt2d uv = pcurve->Value(t);
    const BRepAdaptor_Surface surface(*faces[k], false);
    gp_Pnt p;
    gp_Vec du;
    gp_Vec dv;
    surface.D1(uv.X(), uv.Y(), p, du, dv);
    normals[k] = du.Crossed(dv);
    if (normals[k].Magnitude() <= 1.0e-12 * std::max(1.0, du.Magnitude() * dv.Magnitude())) {
      return -1.0;
    }
  }
  return normals[0].Crossed(normals[1]).Magnitude() / (normals[0].Magnitude() * normals[1].Magnitude());
}

// The named edges between two kept faces (not `removed`) that meet at an
// angle along the edge but tangentially at an end of it: a crease that
// fades out to a smooth join, such as the crotch of a Y tube where its arms
// leave their common straight part (mitcad#2140). The geometry kernel's
// offset finds the faces' offsets meeting there along several branches.
std::vector<int> fading_creases(const Shape& body, const std::set<int>& removed) {
  // (The sine of 1e-4 rad, as the port's offset patches take faces for
  // tangent at a crease's end; a crease at least ten times that in its
  // middle.)
  constexpr double kTangent = 1.0e-4;
  constexpr double kCrease = 1.0e-3;
  std::vector<int> creases;
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> faces = body.edge_faces(e);
    if (body.edge_name(e).empty() || faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1] ||
        removed.count(faces[0]) > 0 || removed.count(faces[1]) > 0) {
      continue;
    }
    const TopoDS_Edge& edge = body.edge(e);
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    BRep_Tool::Range(edge, first, last);
    const TopoDS_Face& a = body.face(faces[0]);
    const TopoDS_Face& b = body.face(faces[1]);
    const double middle = normals_sine(edge, a, b, 0.5 * (first + last));
    const double start = normals_sine(edge, a, b, first);
    const double end = normals_sine(edge, a, b, last);
    if (middle > kCrease && ((start >= 0.0 && start <= kTangent) || (end >= 0.0 && end <= kTangent))) {
      creases.push_back(e);
    }
  }
  return creases;
}

// Why a shell fails whose offset the geometry kernel refused without a
// message and whose cavity could not be built either (mitcad#2140), in
// words: along the creases that fade out to a smooth join (their places
// painted), or else at the step that failed. The kernel's own text stays in
// the detail.
// A failure the kernel raised with a text of its own (`raised`, mitcad#2968:
// "Courbes non jointives", "NCollection_DataMap::Find") is said at the step
// that failed, that text in the detail: the creases are what the offset
// without a message stops at (mitcad#2140), not what such a failure says.
std::string shell_refusal(const Shape& body, const std::set<int>& removed, const std::string& raised = {}) {
  const std::vector<int> creases = raised.empty() ? fading_creases(body, removed) : std::vector<int>();
  const std::string kernel = std::string("; ") + kOffsetRaised +
                             (raised.empty() ? " without a message" : " (" + raised + ")") +
                             ", and the cavity could not be built";
  if (!creases.empty()) {
    std::vector<ErrorPlace> places;
    std::string names;
    for (const int e : creases) {
      places.push_back(edge_place(body.edge_name(e)));
      names += (names.empty() ? "" : ", ") + body.edge_name(e);
    }
    const std::string said =
        creases.size() == 1
            ? "shell failed; the geometry kernel cannot offset the faces along an edge where their angle fades out "
              "to a smooth join at an end of it"
            : "shell failed; the geometry kernel cannot offset the faces along edges where their angle fades out to "
              "a smooth join at an end";
    return placed_error(said, said + " (" + names + ")" + kernel, places);
  }
  // (mitcad#4307) Not "at this thickness": the kernel's failure does not
  // say that another thickness would build (a body failed so at every
  // thickness from 1 to 5 mm).
  const std::string said =
      "shell failed; the geometry kernel cannot join the offsets of the faces into the inside of the wall";
  return placed_error(said, said + kernel);
}

// What crash_as_failure says of a crash inside the kernel's offset. A shell
// whose cavity cannot be built either says why in words instead
// (shell_refusal); this stays in its detail.
constexpr const char* kOffsetCrashed = "the geometry kernel's offset crashed";

// Whether an error is the kernel's offset failure without a message (or a
// crash inside it).
bool said_nothing(const std::exception_ptr& failure) {
  try {
    std::rethrow_exception(failure);
  } catch (const Standard_Failure& error) {
    return std::string(error.what()) == kOffsetRaised;
  } catch (const std::exception& error) {
    return std::string(error.what()) == kOffsetRaised || std::string(error.what()) == kOffsetCrashed;
  } catch (...) {
  }
  return false;
}

// Runs the geometry kernel's offset of a shell (`offset`, giving the wall)
// so that a crash inside it (a fault OCCT's handlers turn into an
// exception: OSD_Signal, on Windows OSD_Exception) is its failure, as a
// refusal is (kOffsetCrashed): the shell then tries the cavity
// (or_by_cavity), which leaves the parts of the body thinner than twice the
// wall solid where the offset's faces cross (mitcad#2968: the offset of a
// twisted tower whose bore passes 0.007 mm from its sides crashed, and the
// crash, caught only round the whole shell, ended it there). The crash's
// own text goes to the shell's trace.
template <class Offset>
ShapePtr crash_as_failure(Offset&& offset) {
  ShapePtr wall;
  try {
    OCC_CATCH_SIGNALS
    auto work = [&] { wall = offset(); };
    detail::recoverable(work);
  } catch (const OSD_Signal& crash) {
    detail::shell_trace(std::string(kOffsetCrashed) + ": " + crash.what());
    throw std::runtime_error(kOffsetCrashed);
  } catch (const OSD_Exception& crash) {
    detail::shell_trace(std::string(kOffsetCrashed) + ": " + crash.what());
    throw std::runtime_error(kOffsetCrashed);
  }
  return wall;
}

// One solid of an offset or thick solid result; throws if there is none.
TopoDS_Shape single_solid(const TopoDS_Shape& shape, const char* operation) {
  TopExp_Explorer it(shape, TopAbs_SOLID);
  if (!it.More()) {
    throw std::runtime_error(std::string(operation) + " produced no solid");
  }
  const TopoDS_Shape solid = it.Current();
  it.Next();
  if (it.More()) {
    throw std::runtime_error(std::string(operation) + " produced several solids");
  }
  return solid;
}

// What OCCT's offset is given of a body: OCCT makes a solid of the offset's
// closed shell only for a solid, so a compound holding one solid (as
// dress-ups and booleans give their bodies) is offset as that solid, else
// the result has no solid (mitcad#326: moving a bolt's face to a thread's
// diameter after its chamfer failed so). Other shapes as they are.
TopoDS_Shape offset_input(const TopoDS_Shape& shape) {
  if (shape.ShapeType() != TopAbs_COMPOUND) {
    return shape;
  }
  TopoDS_Iterator it(shape);
  if (!it.More() || it.Value().ShapeType() != TopAbs_SOLID) {
    return shape;
  }
  const TopoDS_Shape only = it.Value();
  it.Next();
  return it.More() ? shape : only;
}

// Offsets of their own on faces of a body (a shell's faces with their own
// thickness, mitcad#2443), by the face's index, signed as the offset they
// replace.
using FaceOffsets = std::map<int, double>;

// The faces of the body other than `face` that the geometry kernel's
// offset gives the offset of `face` (BRepOffset_MakeOffset::
// UpdateFaceOffset): those that meet it smoothly, and so on from them;
// found by the kernel's own analysis of the faces it offsets.
std::vector<int> offset_together(const Shape& body, const BRepOffset_Analyse& analyse, int face) {
  BRep_Builder builder;
  TopoDS_Compound group;
  builder.MakeCompound(group);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> seen;
  seen.Add(body.face(face));
  analyse.AddFaces(body.face(face), group, seen, ChFiDS_Tangential);
  std::vector<int> faces;
  for (TopExp_Explorer it(group, TopAbs_FACE); it.More(); it.Next()) {
    const int f = body.face_index(it.Current());
    if (f >= 0 && f != face && std::find(faces.begin(), faces.end(), f) == faces.end()) {
      faces.push_back(f);
    }
  }
  return faces;
}

// A face the rounded offset gives the offset of another (rounded_together),
// and how: across a rounding along an edge (`corner` false) or round a
// corner of roundings.
struct RoundedTogether {
  int face = -1;
  bool corner = false;
};

// The faces of the body other than `face` that the geometry kernel's offset
// with rounded joins gives the offset of `face` (BRepOffset_MakeOffset::
// UpdateFaceOffset with OCCT port patch 2488, mitcad#2488): those that meet
// it smoothly, those a rounding joins to it (along convex edges for an offset
// `offset` out of the material, concave ones into it) where the rounding
// cannot run from one thickness to another (BRepOffset_Offset::JoinsOffsets:
// other than along a straight edge where neither wall turns, or along a
// circle about whose axis both walls turn), those round a corner of roundings
// that cannot (other than three walls square to each other), and so on from
// them.
std::vector<RoundedTogether> rounded_together(const Shape& body, const BRepOffset_Analyse& analyse, int face,
                                              double offset) {
  const ChFiDS_TypeOfConcavity rounding = offset < 0.0 ? ChFiDS_Concave : ChFiDS_Convex;
  std::vector<RoundedTogether> found;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> seen;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> corners;
  std::vector<TopoDS_Face> queue{body.face(face)};
  seen.Add(body.face(face));
  const auto add = [&](const TopoDS_Shape& f, bool corner) {
    if (!seen.Add(f)) {
      return;
    }
    queue.push_back(TopoDS::Face(f));
    const int index = body.face_index(f);
    if (index >= 0 && index != face) {
      found.push_back({index, corner});
    }
  };
  for (std::size_t next = 0; next < queue.size(); ++next) {
    const TopoDS_Face current = queue[next];
    if (const NCollection_List<TopoDS_Shape>* edges = analyse.Descendants(current)) {
      for (const TopoDS_Shape& e : *edges) {
        const NCollection_List<BRepOffset_Interval>& types = analyse.Type(TopoDS::Edge(e));
        const NCollection_List<TopoDS_Shape>& faces = analyse.Ancestors(e);
        if (types.IsEmpty() || faces.Extent() != 2) {
          continue;
        }
        const ChFiDS_TypeOfConcavity type = types.First().Type();
        if (type == ChFiDS_Tangential ||
            (type == rounding && !BRepOffset_Offset::JoinsOffsets(TopoDS::Edge(e), TopoDS::Face(faces.First()),
                                                                  TopoDS::Face(faces.Last())))) {
          add(faces.First().IsSame(current) ? faces.Last() : faces.First(), false);
        }
      }
    }
    for (TopExp_Explorer v(current, TopAbs_VERTEX); v.More(); v.Next()) {
      if (!corners.Add(v.Current()) || !analyse.HasAncestor(v.Current())) {
        continue;
      }
      NCollection_List<TopoDS_Shape> edges;
      analyse.Edges(TopoDS::Vertex(v.Current()), rounding, edges);
      if (edges.Extent() < 3 || edges.Extent() != analyse.Ancestors(v.Current()).Extent()) {
        continue;
      }
      NCollection_List<TopoDS_Shape> faces;
      for (const TopoDS_Shape& e : edges) {
        for (const TopoDS_Shape& f : analyse.Ancestors(e)) {
          faces.Append(f);
        }
      }
      if (!BRepOffset_Offset::JoinsOffsets(TopoDS::Vertex(v.Current()), faces)) {
        for (const TopoDS_Shape& f : faces) {
          add(f, true);
        }
      }
    }
  }
  return found;
}

// Checks the offsets of their own (`own`, of the body's faces other than
// the `removed` ones; the rest are offset by `offset`) against the faces the
// geometry kernel offsets as one (offset_together, rounded_together): it
// would give them all one of their offsets. With `tangent_chain` a face that
// meets one with an offset of its own smoothly takes that offset (added to
// `own`); a face that meets it so with another offset, or (in a `rounded`
// offset) is joined to it with another offset by a rounding that cannot run
// from one thickness to the other, is refused, both faces painted. Where a
// rounding can (mitcad#2488), the kernel builds it between the two offsets.
void spread_own_offsets(const Shape& body, const std::set<int>& removed, double offset, bool rounded,
                        bool tangent_chain, FaceOffsets& own) {
  if (own.empty()) {
    return;
  }
  BRep_Builder builder;
  TopoDS_Compound kept;
  builder.MakeCompound(kept);
  for (int f = 0; f < body.face_count(); ++f) {
    if (removed.count(f) == 0) {
      builder.Add(kept, body.face(f));
    }
  }
  // The angle below which the kernel's offset takes two faces for meeting
  // smoothly (BRepOffset_MakeOffset::MakeOffsetShape), and the offsets, by
  // which only an edge as wide as they part there is smooth (mitcad#7738).
  double tolerance = kTolerance;
  for (TopExp_Explorer it(body.occt(), TopAbs_VERTEX); it.More(); it.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
  }
  const double angle =
      4.0 * std::asin(std::min(tolerance / (std::abs(offset * 0.5) + Precision::Confusion()), 1.0));
  NCollection_DataMap<TopoDS_Shape, double, TopTools_ShapeMapHasher> depths;
  for (const auto& [face, distance] : own) {
    depths.Bind(body.face(face), distance);
  }
  BRepOffset_Analyse analyse;
  analyse.SetDepth(offset, depths);
  analyse.Perform(kept, angle);
  const auto value = [&](int f) { return own.count(f) > 0 ? own.at(f) : offset; };
  const auto differ = [](double a, double b) { return std::abs(a - b) > kTolerance; };
  const auto refuse = [&](int a, int b, const std::string& said) {
    const std::string first = detail::primary_name(body, a);
    const std::string second = detail::primary_name(body, b);
    throw std::invalid_argument(placed_error(said, said + " (" + first + ", " + second + ")",
                                             {face_place(first), face_place(second)}));
  };
  const FaceOffsets given = own;
  for (const auto& [face, distance] : given) {
    for (const int other : offset_together(body, analyse, face)) {
      if (!differ(value(other), distance)) {
        continue;
      }
      if (tangent_chain && own.count(other) == 0) {
        own[other] = distance;
        continue;
      }
      refuse(face, other,
             tangent_chain || given.count(other) > 0
                 ? "shell failed; two faces that meet smoothly have different thicknesses of their own, and "
                   "the geometry kernel offsets such faces as one"
                 : "shell failed; a face with its own thickness meets a face of another thickness smoothly, and "
                   "the geometry kernel offsets such faces as one: give them one thickness or turn on Tangent "
                   "Chain");
    }
  }
  if (!rounded) {
    return;
  }
  for (const auto& [face, distance] : FaceOffsets(own)) {
    for (const RoundedTogether& other : rounded_together(body, analyse, face, offset)) {
      if (!differ(value(other.face), distance)) {
        continue;
      }
      refuse(face, other.face,
             other.corner
                 ? "shell failed; a rounded corner of the wall would join a face with its own thickness to a "
                   "face of another thickness, and the geometry kernel rounds a corner between walls of "
                   "different thicknesses only where three walls meet square to each other: give them one "
                   "thickness or choose the Sharp shell type"
                 : "shell failed; a rounding of the wall would join a face with its own thickness to a face of "
                   "another thickness, and the geometry kernel rounds between walls of different thicknesses "
                   "only along a straight edge where neither wall turns or along a circle about whose axis both "
                   "walls turn: give them one thickness or choose the Sharp shell type");
    }
  }
}

// OCCT's thick solid with offsets of their own on faces
// (BRepOffset_MakeOffset::SetOffsetOnFace, mitcad#2443): what
// MakeThickSolidByJoin does, which takes no such offsets, so that the
// result's history (Modified, Generated) stays the thick solid's.
class ThickSolidWithOwnOffsets : public BRepOffsetAPI_MakeThickSolid {
public:
  // `apart`: faces removed without closing the wall there (port patch 3991:
  // the faces of the other groups where the faces left fall apart into
  // groups, mitcad#2968).
  void make(const TopoDS_Shape& solid, const NCollection_List<TopoDS_Shape>& closing, double offset,
            GeomAbs_JoinType join, const std::vector<std::pair<TopoDS_Face, double>>& own,
            const Message_ProgressRange& range, const NCollection_List<TopoDS_Shape>& apart = {}) {
    NotDone();
    myLastUsedAlgo = OffsetAlgo_JOIN;
    myOffsetShape.Initialize(solid, offset, kTolerance, BRepOffset_Skin, false, false, join, false, false);
    for (const TopoDS_Shape& face : closing) {
      myOffsetShape.AddFace(TopoDS::Face(face));
    }
    for (const TopoDS_Shape& face : apart) {
      myOffsetShape.AddFaceApart(TopoDS::Face(face));
    }
    for (const auto& [face, distance] : own) {
      myOffsetShape.SetOffsetOnFace(face, distance);
    }
    myOffsetShape.MakeThickSolid(range);
    if (!myOffsetShape.IsDone()) {
      return;
    }
    myShape = myOffsetShape.Shape();
    Done();
  }
};

// OCCT's offset of a whole body with offsets of their own on faces, as
// ThickSolidWithOwnOffsets for PerformByJoin.
class OffsetShapeWithOwnOffsets : public BRepOffsetAPI_MakeOffsetShape {
public:
  void make(const TopoDS_Shape& solid, double offset, GeomAbs_JoinType join,
            const std::vector<std::pair<TopoDS_Face, double>>& own, const Message_ProgressRange& range) {
    NotDone();
    myLastUsedAlgo = OffsetAlgo_JOIN;
    myOffsetShape.Initialize(solid, offset, kTolerance, BRepOffset_Skin, false, false, join, false, false);
    for (const auto& [face, distance] : own) {
      myOffsetShape.SetOffsetOnFace(face, distance);
    }
    myOffsetShape.MakeOffsetShape(range);
    if (!myOffsetShape.IsDone()) {
      return;
    }
    myShape = myOffsetShape.Shape();
    Done();
  }
};

// The faces of `own` as the kernel's offset takes them.
std::vector<std::pair<TopoDS_Face, double>> own_faces(const Shape& body, const FaceOffsets& own) {
  std::vector<std::pair<TopoDS_Face, double>> faces;
  for (const auto& [face, distance] : own) {
    faces.emplace_back(body.face(face), distance);
  }
  return faces;
}

// Names the faces generated by an offset or thick solid from the body's
// edges and vertices (wall ends at removed faces, rounded joins) when they
// have no name yet.
template <class Operation>
void name_generated_from_edges(detail::FaceNamer& namer, Operation& operation, const Shape& body,
                               const std::string& feature, const std::set<int>& removed) {
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::string& name = body.edge_name(e);
    if (name.empty()) {
      continue;
    }
    bool at_removed = false;
    for (int f : detail::faces_at_edge(body, e)) {
      at_removed = at_removed || removed.count(f) > 0;
    }
    for (const TopoDS_Shape& face : generated_faces(operation, body.edge(e))) {
      if (!namer.named(face)) {
        namer.add(face, face_name(feature, at_removed ? "offset_cap" : "offset", name));
      }
    }
  }
  for (int v = 0; v < body.vertex_count(); ++v) {
    const std::string& name = body.vertex_name(v);
    if (name.empty()) {
      continue;
    }
    for (const TopoDS_Shape& face : generated_faces(operation, body.vertex(v))) {
      if (!namer.named(face)) {
        namer.add(face, face_name(feature, "offset", name));
      }
    }
  }
}

// One direction of a B-spline surface's piece under a face: the surface's
// range [first, last], ended before each sliver (a knot span shorter than a
// millionth of the range) that one of the face's ends [lo, hi] lies in or
// at.
std::pair<double, double> span_without_end_slivers(const NCollection_Array1<double>& knots, double lo, double hi,
                                                   double first, double last) {
  const double near = 1e-6 * (last - first);
  double from = first;
  double to = last;
  for (int i = knots.Lower(); i < knots.Upper(); ++i) {
    const double a = knots(i);
    const double b = knots(i + 1);
    if (b - a >= near) {
      continue;
    }
    if (hi >= a - near && hi <= b + near) {
      to = std::min(to, a);
    }
    if (lo >= a - near && lo <= b + near) {
      from = std::max(from, b);
    }
  }
  return {from, to};
}

// The face (taken forward) put on `surface`, a surface with the same
// parameters as its own over the face (a piece of it, or the same surface
// in another form), in place (the callers' working copies): its edges'
// curves on it carried over as they are, the same parameters, so the same
// curves.
void put_on_same_parameters(const TopoDS_Face& face, const occ::handle<Geom_Surface>& surface,
                            const TopLoc_Location& location, BRep_Builder& builder) {
  for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(e.Current());
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (curve.IsNull()) {
      continue;
    }
    const double tolerance = BRep_Tool::Tolerance(edge);
    if (BRep_Tool::IsClosed(edge, face)) {
      const occ::handle<Geom2d_Curve> other =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), face, first, last);
      if (edge.Orientation() == TopAbs_REVERSED) {
        builder.UpdateEdge(edge, other, curve, surface, location, tolerance);
      } else {
        builder.UpdateEdge(edge, curve, other, surface, location, tolerance);
      }
    } else {
      builder.UpdateEdge(edge, curve, surface, location, tolerance);
    }
    builder.Range(edge, surface, location, first, last);
  }
  builder.UpdateFace(face, surface, location, BRep_Tool::Tolerance(face));
}

// Each face of the shape on a B-spline surface with a sliver span at one of
// the face's ends, put on the surface's piece without it, with its edges'
// curves on it; in place (the callers' working copies). The offset evaluates
// a face's surface, its normal and its edges' curves on it up to the face's
// ends. A rounding's surface walked on past a vertex can turn back in a
// span a few ten-millionths long right where its face ends (its normal
// turned round there): which side of the turn the face's end falls on
// depends on the last bits of the walk, which differ between compilers and
// their maths libraries, and where it falls past the turn the offset of the
// face is turned round at that end and the offset faces do not close up
// (mitcad#2247: a Y tube's crotch rounded and shelled, on Windows and macOS,
// not on Linux). Without the sliver the face's end is on the span before
// it, carried on a few ten-millionths.
void cut_end_slivers(const TopoDS_Shape& shape) {
  BRep_Builder builder;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> done;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current().Oriented(TopAbs_FORWARD));
    if (!done.Add(face.Located(TopLoc_Location()))) {
      continue;
    }
    TopLoc_Location location;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
    const occ::handle<Geom_BSplineSurface> spline = occ::down_cast<Geom_BSplineSurface>(surface);
    if (spline.IsNull() || spline->IsUPeriodic() || spline->IsVPeriodic()) {
      continue;
    }
    double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
    spline->Bounds(u1, u2, v1, v2);
    double fu1 = 0.0, fu2 = 0.0, fv1 = 0.0, fv2 = 0.0;
    BRepTools::UVBounds(face, fu1, fu2, fv1, fv2);
    const auto [pu1, pu2] = span_without_end_slivers(spline->UKnots(), fu1, fu2, u1, u2);
    const auto [pv1, pv2] = span_without_end_slivers(spline->VKnots(), fv1, fv2, v1, v2);
    if ((pu1 == u1 && pu2 == u2 && pv1 == v1 && pv2 == v2) || !(pu1 < pu2) || !(pv1 < pv2)) {
      continue;
    }
    const occ::handle<Geom_BSplineSurface> piece = occ::down_cast<Geom_BSplineSurface>(spline->Copy());
    try {
      piece->Segment(pu1, pu2, pv1, pv2);
    } catch (const Standard_Failure&) {
      continue;
    }
    put_on_same_parameters(face, piece, location, builder);
  }
}

// Whether the surface is an offset of one continuous at least in its first
// derivative: Geom_OffsetSurface counts its continuity one order below its
// basis's, so such an offset is C0 to the kernel, though its tangent planes
// run on without a crease (mitcad#2546).
bool offset_of_a_smooth_surface(occ::handle<Geom_Surface> surface) {
  if (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
          occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  const occ::handle<Geom_OffsetSurface> offset = occ::down_cast<Geom_OffsetSurface>(surface);
  return !offset.IsNull() && !offset->BasisSurface().IsNull() && offset->BasisSurface()->Continuity() != GeomAbs_C0;
}

// What an error says that the split of a shell's body raises.
constexpr const char* kShellSplitFailed = "shell failed while splitting faces at their creases";

// How many times the tolerance of the edge cut a piece may lie off its faces
// to be widened, and how far at most (mm): the piece runs along the edge's own
// curves, and one farther off is no matter of where the checker looked. An
// imported body's edges can lie micrometres off, and a tolerance as wide goes
// on into the edges of the wall's inside and into every later cut of it.
constexpr double kCutPieceWithin = 10.0;
constexpr double kCutPieceMost = 1.0e-3;

// How far the kernel's checker finds the edge's curve on the face from its
// curve in space, where that is more than the edge's tolerance allows; 0
// where the checker takes the edge, or it cannot be asked.
double refused_distance(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  try {
    OCC_CATCH_SIGNALS
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
    if (pcurve.IsNull() || surface.IsNull()) {
      return 0.0;
    }
    const occ::handle<Adaptor3d_Curve> in_space = new BRepAdaptor_Curve(edge);
    const occ::handle<Adaptor3d_CurveOnSurface> on_face = new Adaptor3d_CurveOnSurface(
        new Geom2dAdaptor_Curve(pcurve, first, last), new GeomAdaptor_Surface(surface));
    // (As BRepCheck_Edge asks it: at 23 points, not by the exact method.)
    BRepLib_ValidateEdge validate(in_space, on_face, true);
    validate.Process();
    if (!validate.IsDone() || validate.CheckTolerance(BRep_Tool::Tolerance(edge))) {
      return 0.0;
    }
    return validate.GetMaxDistance();
  } catch (const Standard_Failure&) {
    return 0.0; // as the split left it, for the checker to judge
  }
}

// (mitcad#7287) The pieces of the edges that a split of `body`'s faces cut
// (`split`) which the kernel's checker refuses, each with the tolerance the
// checker asks for, and the vertices made at the cuts with it. The checker
// compares an edge's curves at 23 points: an edge whose curves lie farthest
// apart between two of them passes with a tolerance below that distance. The
// kernel gives each piece the tolerance of the edge it cut, but the checker
// looks at the piece's ends: a reporter's rounding along a sphere had its
// crease where the edge lay 2.46e-6 off the sphere, with a tolerance of
// 2.43e-6; whole it was valid, its two pieces were not, and the shell of the
// body was refused for them, its wall sound. Only what the split made is
// changed, and only what the checker refuses: a piece it takes keeps its
// tolerance, however its curves run between the checker's points (an imported
// edge 0.0577 apart in one narrow place, 0.0072 at those points).
void widen_cut_pieces(const TopoDS_Shape& split, const TopoDS_Shape& body) {
  using ShapeSet = NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>;
  ShapeSet before;
  for (const TopAbs_ShapeEnum type : {TopAbs_EDGE, TopAbs_VERTEX}) {
    for (TopExp_Explorer it(body, type); it.More(); it.Next()) {
      before.Add(it.Current());
    }
  }
  const BRep_Builder builder;
  int widened = 0;
  double farthest = 0.0;
  for (TopExp_Explorer f(split, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (before.Contains(edge) || BRep_Tool::Degenerated(edge) || !BRep_Tool::SameRange(edge) ||
          !BRep_Tool::SameParameter(edge)) {
        continue;
      }
      const double covering = refused_distance(edge, face);
      if (!(covering > 0.0) || covering > kCutPieceMost ||
          covering > kCutPieceWithin * BRep_Tool::Tolerance(edge)) {
        continue;
      }
      builder.UpdateEdge(edge, covering);
      for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
        if (!before.Contains(v.Current())) {
          builder.UpdateVertex(TopoDS::Vertex(v.Current()), covering);
        }
      }
      ++widened;
      farthest = std::max(farthest, covering);
    }
  }
  if (widened > 0 && detail::shell_tracing()) {
    char text[256];
    std::snprintf(text, sizeof text,
                  "split at creases: %d pieces of edges lay farther off a face than the tolerance of the edge cut, "
                  "up to %.3e mm; they have that now",
                  widened, farthest);
    detail::shell_trace(text);
  }
}

// The body with each face whose surface is only C0 continuous split at its
// creases into C1 pieces that keep the face's names, or null when no face
// has one. OCCT's offset refuses C0 surfaces (BRepOffset_C0Geometry), though
// the face is often smooth: a stored body's B-splines whose knots repeat as
// often as their degree, such as rational arcs. Each piece offsets on its
// own, which gives the same wall (mitcad#158). `removed` (faces of the body)
// becomes the pieces of those faces, and so do the faces of `own` (offsets
// of their own, mitcad#2443), each piece with its face's offset. `failure`
// heads the error where the split itself raises one.
//
// Only the surfaces are split (mitcad#3984): an edge is cut where a face's
// split meets it, not where its own curves are only C0, which the offset
// takes as they are. Split at its curves' creases too, the edge between a
// rim's rounding and a side's rounding on a twisted cup (the rounding's
// walk approximated with its knots crowding towards the crease) came out
// in nine pieces each half the last, down to a few micrometres, and the
// offset's sections met there in a cluster of tiny edges: a wall thinner
// than the rim's rounding was invalid (two faces whose loops do not close).
//
// With `removed_whole` a removed face that is C0 only as the offset of a
// smooth surface (offset_of_a_smooth_surface: the far side of a thickened
// sheet) is not split (mitcad#7360): the kernel's wall offsets no removed
// face, and takes a C0 one. Split, the edges between its pieces ended where
// those between the pieces of the sides do, and moved with the wall the two
// cross the opening's outline apart (0.05 mm on a sheet through two chains
// of a line, an arc and a line, the arcs at different heights): the kernel's
// wall did not close, and the cavity built the shell, far slower.
ShapePtr split_at_creases(const Shape& body, std::set<int>& removed, FaceOffsets* own = nullptr,
                          const char* failure = kShellSplitFailed, bool removed_whole = false) {
  bool creased = false;
  TopoDS_Compound splitting; // the faces but those left whole
  BRep_Builder().MakeCompound(splitting);
  bool whole = false;
  for (int i = 0; i < body.face_count(); ++i) {
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(body.face(i));
    const bool crease = !surface.IsNull() && surface->Continuity() == GeomAbs_C0;
    if (crease && removed_whole && removed.count(i) > 0 && offset_of_a_smooth_surface(surface)) {
      whole = true;
      continue;
    }
    creased = creased || crease;
    BRep_Builder().Add(splitting, body.face(i));
  }
  if (!creased) {
    return nullptr;
  }
  ShapeUpgrade_ShapeDivideContinuity divide(whole ? TopoDS_Shape(splitting) : body.occt());
  divide.SetSurfaceCriterion(GeomAbs_C1);
  divide.SetBoundaryCriterion(GeomAbs_C0);
  divide.SetPCurveCriterion(GeomAbs_C0);
  step(failure, [&] { divide.Perform(); });
  // (A face left whole takes the pieces of its edges from the faces beside it.)
  const TopoDS_Shape split = whole ? divide.GetContext()->Apply(body.occt()) : divide.Result();
  if (split.IsNull()) {
    return nullptr;
  }
  // The split leaves some edges' curves on their faces on ranges other than
  // their 3D curve's, with the edge still flagged same-parameter: an
  // invalid edge (BRepCheck_InvalidSameParameterFlag), harmless to a closed
  // offset, which keeps no face of the body, but carried into a thick
  // solid's outside of the wall (GitHub #645's loft with its top open,
  // mitcad#2462). Their curves on faces are put on the 3D curve's range.
  for (TopExp_Explorer it(split, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (!BRep_Tool::SameRange(edge)) {
      BRepLib::SameRange(edge, Precision::PConfusion());
    }
  }
  widen_cut_pieces(split, body.occt());
  const occ::handle<ShapeBuild_ReShape> context = divide.GetContext();
  std::vector<Shape::NamedFace> faces;
  std::vector<TopoDS_Shape> removed_pieces;
  std::vector<std::pair<TopoDS_Shape, double>> own_pieces;
  for (int i = 0; i < body.face_count(); ++i) {
    for (TopExp_Explorer it(context->Apply(body.face(i)), TopAbs_FACE); it.More(); it.Next()) {
      faces.push_back({it.Current(), body.face_names(i)});
      if (removed.count(i) > 0) {
        removed_pieces.push_back(it.Current());
      }
      if (own != nullptr && own->count(i) > 0) {
        own_pieces.emplace_back(it.Current(), own->at(i));
      }
    }
  }
  ShapePtr out = std::make_shared<Shape>(split, faces);
  std::set<int> pieces;
  for (const TopoDS_Shape& piece : removed_pieces) {
    const int index = out->face_index(piece);
    if (index < 0) {
      return nullptr;
    }
    pieces.insert(index);
  }
  FaceOffsets offsets;
  for (const auto& [piece, offset] : own_pieces) {
    const int index = out->face_index(piece);
    if (index < 0) {
      return nullptr;
    }
    offsets[index] = offset;
  }
  removed = pieces;
  if (own != nullptr) {
    *own = offsets;
  }
  return out;
}

// Why a shell inside cannot open a removed face, in words, where the wall is
// exactly as thick as a convex circular rounding beside the face, tangent to
// it (mitcad#2494): the rounding's offset is its axis, and the offset of the
// face beyond the rounding meets the removed face's plane on the face's edge
// itself, a rim of no width, which the geometry kernel's thick solid cannot
// build (a box with its top edges rounded 2 mm, shelled 2 mm with the top
// open). Empty where there is no such rounding.
std::string rim_of_no_width(const Shape& body, const std::set<int>& removed, double offset) {
  if (offset >= 0.0) {
    return {};
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_edge;
  TopExp::MapShapesAndAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of_edge);
  for (const int f : removed) {
    const TopoDS_Face& face = body.face(f);
    for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
      const NCollection_List<TopoDS_Shape>* beside = faces_of_edge.Seek(edge);
      if (beside == nullptr || BRep_Tool::Degenerated(edge)) {
        continue;
      }
      for (const TopoDS_Shape& other : *beside) {
        const int g = body.face_index(other);
        if (other.IsSame(face) || g < 0 || removed.count(g) > 0 ||
            BRep_Tool::Continuity(edge, face, TopoDS::Face(other)) < GeomAbs_G1) {
          continue;
        }
        const BRepAdaptor_Surface surface(TopoDS::Face(other));
        if (surface.GetType() != GeomAbs_Cylinder) {
          continue;
        }
        const gp_Cylinder cylinder = surface.Cylinder();
        if (std::abs(cylinder.Radius() + offset) > 1e-4) {
          continue;
        }
        // Convex: the face's outward normal points away from the axis.
        double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
        BRepTools::UVBounds(TopoDS::Face(other), u1, u2, v1, v2);
        gp_Pnt point;
        gp_Vec du, dv;
        surface.D1(0.5 * (u1 + u2), 0.5 * (v1 + v2), point, du, dv);
        gp_Vec normal = du.Crossed(dv);
        if (other.Orientation() == TopAbs_REVERSED) {
          normal.Reverse();
        }
        const gp_Ax1 axis = cylinder.Axis();
        gp_Vec radial(axis.Location(), point);
        radial -= gp_Vec(axis.Direction()) * radial.Dot(gp_Vec(axis.Direction()));
        if (normal.Dot(radial) <= 0.0) {
          continue;
        }
        char radius[32];
        std::snprintf(radius, sizeof radius, "%g", cylinder.Radius());
        // The words for the person; the rounding and the removed face are
        // the error's places, named in its detail.
        const std::string said = std::string("shell failed; the wall is exactly as thick as a rounding beside "
                                             "the removed face (radius ") +
                                 radius +
                                 " mm): the inside of the wall would meet that face on its own edge, in a rim "
                                 "of no width, which cannot be built; make the wall thinner or thicker than the "
                                 "rounding";
        const std::string rounding = detail::primary_name(body, g);
        const std::string top = detail::primary_name(body, f);
        return placed_error(said, said + " (the rounding " + rounding + ", the removed face " + top + ")",
                            {face_place(rounding), face_place(top)});
      }
    }
  }
  return {};
}

// The widest gap a wire of the geometry kernel's offset may have between
// two of its edges that should meet, closed by shape healing (mm,
// mitcad#2699): a micrometre, far below the import's geometric tolerance.
constexpr double kWireGap = 1.0e-3;

// The largest distance in `shape` between the open ends of a face's wire:
// the vertices only one edge of the wire ends at, each to the nearest
// other such vertex of the same wire. 0 where every wire closes; infinite
// where an open end has no other.
double largest_wire_gap(const TopoDS_Shape& shape) {
  double widest = 0.0;
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    for (TopoDS_Iterator wires(faces.Current()); wires.More(); wires.Next()) {
      if (wires.Value().ShapeType() != TopAbs_WIRE) {
        continue;
      }
      NCollection_IndexedDataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> ends;
      for (TopoDS_Iterator edges(wires.Value()); edges.More(); edges.Next()) {
        if (edges.Value().ShapeType() != TopAbs_EDGE) {
          continue;
        }
        TopoDS_Vertex first;
        TopoDS_Vertex last;
        TopExp::Vertices(TopoDS::Edge(edges.Value()), first, last);
        for (const TopoDS_Vertex& vertex : {first, last}) {
          if (vertex.IsNull()) {
            continue;
          }
          if (ends.Contains(vertex)) {
            ++ends.ChangeFromKey(vertex);
          } else {
            ends.Add(vertex, 1);
          }
        }
      }
      std::vector<gp_Pnt> open;
      for (int i = 1; i <= ends.Extent(); ++i) {
        if (ends(i) % 2 != 0) {
          open.push_back(BRep_Tool::Pnt(TopoDS::Vertex(ends.FindKey(i))));
        }
      }
      for (std::size_t i = 0; i < open.size(); ++i) {
        double nearest = std::numeric_limits<double>::infinity();
        for (std::size_t j = 0; j < open.size(); ++j) {
          if (j != i) {
            nearest = std::min(nearest, open[i].Distance(open[j]));
          }
        }
        widest = std::max(widest, nearest);
      }
    }
  }
  return widest;
}

// A wall or an offset the geometry kernel built (`made`, named) that its
// checker rejects only because a face's wire does not close: at a corner
// the kernel made two vertices where its edges meet, at most kWireGap apart
// (mitcad#2699, GitHub mitcad/Mitcad#803: the inside of the wall of a
// three-lobed body whose valleys are rounded, at the corner where the
// three valleys' roundings meet, two vertices 0.14 micrometres apart). The
// vertices joined by shape healing, the names carried, where that gives
// one valid solid of the same volume (within 1e-6 of it); else `made` as it
// is, whose check then fails as before. A wider gap (a wall the kernel
// built wrong, whose wires miss each other by millimetres) is never healed.
ShapePtr with_wire_gaps_closed(const ShapePtr& made) {
  try {
    OCC_CATCH_SIGNALS
    if (BRepCheck_Analyzer(made->occt()).IsValid()) {
      return made;
    }
    const double gap = largest_wire_gap(made->occt());
    if (!(gap > 0.0) || gap > kWireGap) {
      return made;
    }
    // (Healing moves p-curves and widens tolerances in place.)
    const ShapePtr copy = detail::working_copy(*made);
    detail::own_pcurves(copy->occt());
    ShapeFix_Shape fix(copy->occt());
    fix.SetPrecision(kWireGap);
    fix.SetMaxTolerance(kWireGap);
    fix.Perform();
    const TopoDS_Shape fixed = fix.Shape();
    if (fixed.IsNull() || !BRepCheck_Analyzer(fixed).IsValid()) {
      return made;
    }
    int solids = 0;
    for (TopExp_Explorer it(fixed, TopAbs_SOLID); it.More(); it.Next()) {
      ++solids;
    }
    const double before = std::abs(detail::closed_volume_of(made->occt()));
    const double after = std::abs(detail::closed_volume_of(fixed));
    if (solids != 1 || std::abs(after - before) > 1.0e-6 * std::max(1.0, before)) {
      return made;
    }
    detail::shell_trace("the offset's wires closed across gaps of at most " + std::to_string(gap) + " mm");
    detail::FaceNamer namer(fixed);
    namer.carry(*fix.Context()->History(), *copy);
    namer.carry_by_surface(*copy, "offset with its wires closed");
    namer.carry_by_containment(*copy, 1.0e-6);
    namer.finish();
    namer.set_valid(true); // checked above
    ShapePtr out = namer.shape();
    out->copy_notes(*made);
    return out;
  } catch (const Standard_Failure&) {
    return made;
  }
}

// The groups the body's faces other than `removed` fall apart into, faces
// sharing an edge in one group (by face index, in the order of their first
// faces). One group where the faces left hold together.
std::vector<std::vector<int>> kept_groups(const Shape& body, const std::set<int>& removed) {
  const int count = body.face_count();
  std::vector<int> parent(static_cast<std::size_t>(count));
  for (int i = 0; i < count; ++i) {
    parent[static_cast<std::size_t>(i)] = i;
  }
  const auto root = [&parent](int i) {
    while (parent[static_cast<std::size_t>(i)] != i) {
      const int up = parent[static_cast<std::size_t>(i)];
      parent[static_cast<std::size_t>(i)] = parent[static_cast<std::size_t>(up)];
      i = up;
    }
    return i;
  };
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_edge;
  TopExp::MapShapesAndAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of_edge);
  for (int e = 1; e <= faces_of_edge.Extent(); ++e) {
    if (BRep_Tool::Degenerated(TopoDS::Edge(faces_of_edge.FindKey(e)))) {
      continue;
    }
    int first = -1;
    for (const TopoDS_Shape& face : faces_of_edge(e)) {
      const int f = body.face_index(face);
      if (f < 0 || removed.count(f) > 0) {
        continue;
      }
      if (first < 0) {
        first = root(f);
      } else {
        parent[static_cast<std::size_t>(root(f))] = first;
        first = root(first);
      }
    }
  }
  std::map<int, std::size_t> group_of_root;
  std::vector<std::vector<int>> groups;
  for (int f = 0; f < count; ++f) {
    if (removed.count(f) > 0) {
      continue;
    }
    const auto [at, added] = group_of_root.emplace(root(f), groups.size());
    if (added) {
      groups.emplace_back();
    }
    groups[at->second].push_back(f);
  }
  return groups;
}

// (mitcad#5467) With MITCAD_SHELL_TRACE, where the kernel's offset of a
// shell spends its time (detail::StepWatch, as the import's trace has it
// since mitcad#5517): each step the kernel reports its progress from as it
// enters it, each piece of its work of a quarter of a second or more, and
// at its end (built, not done or stopped) the steps that took longest, as
// "shell trace: the kernel's offset: ..." lines. A Sharp offset of a body
// that takes tens of seconds (a cup with a notch whose round is tangent to
// its sides) then shows which of its steps holds it.
void watch_kernel_offset(std::optional<detail::StepWatch>& steps) {
  if (detail::shell_tracing()) {
    steps.emplace([](const std::string& line) { detail::shell_trace("the kernel's offset: " + line); });
  }
}

// Runs the kernel's offset `step` as detail::interruptible does, its
// progress reports going to `steps` where there is a watch; a failure or a
// cancel ends the watch ("stopped") and goes on.
template <class Step>
void run_watched(Step&& step, std::optional<detail::StepWatch>& steps) {
  try {
    detail::interruptible(std::forward<Step>(step), nullptr, steps ? &*steps : nullptr);
  } catch (const std::exception& error) {
    // (The kernel's Standard_Failure too: it is a std::exception.)
    if (steps) {
      steps->finish(std::string("stopped (") + error.what() + ")");
    }
    throw;
  }
}

// Ends the watch of a kernel's offset that returned: built, or not done with
// the kernel's error code.
void finish_watch(std::optional<detail::StepWatch>& steps, bool done, const BRepOffset_MakeOffset& offset) {
  if (steps) {
    steps->finish(done ? std::string("built")
                       : "not done (BRepOffset_Error " + std::to_string(static_cast<int>(offset.Error())) + ")");
  }
}

// The kernel's wall of the body (prepared by thick_solid) with the removed
// faces open and the faces `apart` left out without closing the wall there
// (port patch 3991), named as thick_solid says.
ShapePtr thick_wall(const std::string& feature, const Shape& body, const std::set<int>& removed,
                    const std::set<int>& apart, double offset, GeomAbs_JoinType join, const FaceOffsets& own) {
  NCollection_List<TopoDS_Shape> closing;
  for (int f : removed) {
    closing.Append(body.face(f));
  }
  NCollection_List<TopoDS_Shape> aside;
  for (int f : apart) {
    aside.Append(body.face(f));
  }
  ThickSolidWithOwnOffsets maker;
  detail::shell_dump("thick-input", body.occt());
  std::optional<detail::StepWatch> steps;
  watch_kernel_offset(steps);
  run_watched(
      [&](const Message_ProgressRange& range) {
        named_failure([&] {
          if (own.empty() && apart.empty()) {
            maker.MakeThickSolidByJoin(body.occt(), closing, offset, kTolerance, BRepOffset_Skin, false,
                                       false, join, false, range);
          } else {
            maker.make(body.occt(), closing, offset, join, own_faces(body, own), range, aside);
          }
        });
      },
      steps);
  finish_watch(steps, maker.IsDone(), maker.MakeOffset());
  if (!maker.IsDone()) {
    const std::string rim = rim_of_no_width(body, removed, offset);
    throw std::runtime_error(rim.empty() ? offset_failure_at(maker.MakeOffset(), body, removed, offset, join)
                                         : rim);
  }
  detail::shell_dump("thick-result", maker.Shape());
  const TopoDS_Shape result = single_solid(maker.Shape(), "the shell");
  {
    // Never a wall closed over a removed face's opening (mitcad#4257).
    double thickness = std::abs(offset);
    for (const auto& entry : own) {
      thickness = std::max(thickness, std::abs(entry.second));
    }
    // (mitcad#6268) The wall is built: an error the kernel raises here is
    // this check's, not the offset's. MITCAD_TEST_OCCT_REFUSES="shell wall
    // check" raises one, for the tests.
    std::string closed;
    detail::check_built_wall(detail::kOpeningsUnchecked, [&] {
      if (detail::refusal_asked("shell wall check")) {
        throw Standard_Failure("");
      }
      closed = detail::closed_opening_error(body, removed, thickness, result);
    });
    if (!closed.empty()) {
      throw std::runtime_error(closed);
    }
  }
  detail::FaceNamer namer(result);
  for (int i = 0; i < body.face_count(); ++i) {
    if (removed.count(i) > 0 || apart.count(i) > 0) {
      continue;
    }
    const NameList& names = body.face_names(i);
    const std::string inner = face_name(feature, "offset", detail::primary_name(body, i));
    const bool unnamed = names.empty();
    for (const TopoDS_Shape& face : images_of(maker, body.face(i), result)) {
      if (offset < 0) {
        add_names(namer, face, names);
      } else if (!unnamed) {
        namer.add(face, inner);
      }
    }
    for (const TopoDS_Shape& face : generated_faces(maker, body.face(i))) {
      if (offset > 0) {
        add_names(namer, face, names);
      } else if (!unnamed) {
        namer.add(face, inner);
      }
    }
  }
  name_generated_from_edges(namer, maker, body, feature, removed);
  // The end of the wall where a removed face was: generated from it, or
  // else lying on its surface.
  for (int f : removed) {
    const std::string name = face_name(feature, "offset_cap", detail::primary_name(body, f));
    if (detail::primary_name(body, f).empty()) {
      continue;
    }
    std::vector<TopoDS_Shape> caps = generated_faces(maker, body.face(f));
    for (const TopoDS_Shape& image : maker.Modified(body.face(f))) {
      caps.push_back(image);
    }
    for (TopExp_Explorer it(result, TopAbs_FACE); it.More(); it.Next()) {
      if (!namer.named(it.Current()) && on_surface(TopoDS::Face(it.Current()), body.face(f))) {
        caps.push_back(it.Current());
      }
    }
    // Where the body meets the removed face only tangentially, the wall
    // ends in strips along the normal from the face's edges to their offsets
    // (OCCT port patch 2462): the faces holding its edges. Where the offsets
    // of faces past its edges cross it, it ends the wall there too and its
    // edges are cut where the wall's ends meet them (OCCT port patch 4166):
    // the faces holding a piece of one, on the edge's own curve.
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> removed_edges;
    std::vector<Handle(Geom_Curve)> removed_curves;
    for (TopExp_Explorer it(body.face(f), TopAbs_EDGE); it.More(); it.Next()) {
      removed_edges.Add(it.Current());
      double first = 0.0;
      double last = 0.0;
      const Handle(Geom_Curve) curve = BRep_Tool::Curve(TopoDS::Edge(it.Current()), first, last);
      if (!curve.IsNull()) {
        removed_curves.push_back(curve);
      }
    }
    const auto on_removed_curve = [&removed_curves](const TopoDS_Shape& edge) {
      double first = 0.0;
      double last = 0.0;
      const Handle(Geom_Curve) curve = BRep_Tool::Curve(TopoDS::Edge(edge), first, last);
      return !curve.IsNull() && std::find(removed_curves.begin(), removed_curves.end(), curve) != removed_curves.end();
    };
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> body_faces;
    for (TopExp_Explorer it(body.occt(), TopAbs_FACE); it.More(); it.Next()) {
      body_faces.Add(it.Current());
    }
    for (TopExp_Explorer it(result, TopAbs_FACE); it.More(); it.Next()) {
      if (namer.named(it.Current()) || body_faces.Contains(it.Current())) {
        continue;
      }
      for (TopExp_Explorer edges(it.Current(), TopAbs_EDGE); edges.More(); edges.Next()) {
        if (removed_edges.Contains(edges.Current()) || on_removed_curve(edges.Current())) {
          caps.push_back(it.Current());
          break;
        }
      }
    }
    for (const TopoDS_Shape& cap : caps) {
      if (cap.ShapeType() == TopAbs_FACE && !namer.named(cap)) {
        namer.add(cap, name);
      }
    }
  }
  namer.finish();
  return with_wire_gaps_closed(namer.shape());
}

// Refusal of a wall built group by group (wall_by_groups) whose walls do not
// meet in one piece.
constexpr const char* kWallsApart =
    "shell failed; once the removed faces are gone, the faces left fall apart into groups whose walls do not "
    "meet, so the body would come apart into separate pieces";

// Walls built on their own (`walls`) joined and kept within the body (an
// inside wall, `offset` negative) or outside it (an outside wall): the
// faces of the body bounding the wall keep their names, a removed face's
// name is not carried (the ends of the walls lie on its surface). Refused
// with `apart` where the joined walls are more than one solid.
ShapePtr joined_within_body(const Shape& body, const std::set<int>& removed, const std::vector<ShapePtr>& walls,
                            double offset, const char* apart) {
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> first;
  first.Append(walls.front()->occt());
  NCollection_List<TopoDS_Shape> rest;
  for (std::size_t g = 1; g < walls.size(); ++g) {
    rest.Append(walls[g]->occt());
  }
  fuse.SetArguments(first);
  fuse.SetTools(rest);
  fuse.SetNonDestructive(true);
  detail::build(fuse);
  if (!fuse.IsDone() || fuse.HasErrors()) {
    throw std::runtime_error("shell failed; the walls of the groups of faces left could not be joined");
  }
  fuse.SimplifyResult();
  detail::FaceNamer joined_names(fuse.Shape());
  for (const ShapePtr& wall : walls) {
    joined_names.carry(fuse, *wall);
  }
  const ShapePtr joined = joined_names.shape();
  std::vector<Shape::NamedFace> kept_names;
  for (int f = 0; f < body.face_count(); ++f) {
    if (removed.count(f) == 0 && !body.face_names(f).empty()) {
      kept_names.push_back({body.face(f), body.face_names(f)});
    }
  }
  const Shape named_body(body.occt(), kept_names);
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(joined->occt());
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(body.occt());
  BRepAlgoAPI_Common common;
  BRepAlgoAPI_Cut cut;
  BRepAlgoAPI_BooleanOperation& keep = offset < 0.0 ? static_cast<BRepAlgoAPI_BooleanOperation&>(common)
                                                    : static_cast<BRepAlgoAPI_BooleanOperation&>(cut);
  keep.SetArguments(arguments);
  keep.SetTools(tools);
  keep.SetNonDestructive(true);
  detail::build(keep);
  if (!keep.IsDone() || keep.HasErrors()) {
    throw std::runtime_error("shell failed; the walls of the groups of faces left could not be joined");
  }
  keep.SimplifyResult();
  const TopoDS_Shape result = keep.Shape();
  int solids = 0;
  for (TopExp_Explorer it(result, TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  if (solids == 0) {
    throw std::runtime_error("the shell produced no solid");
  }
  if (solids > 1) {
    throw std::runtime_error(apart);
  }
  detail::FaceNamer namer(single_solid(result, "the shell"));
  namer.carry(keep, *joined);
  namer.carry(keep, named_body);
  namer.finish();
  return with_wire_gaps_closed(namer.shape());
}

// The wall of a body whose faces left fall apart into groups once the
// removed faces are gone (blind holes cut into a removed top: their faces
// share no edge with the sides), which the geometry kernel refuses as a
// whole ("the body's faces are not connected", mitcad#2968): each group's
// wall built on its own, the faces of the other groups left out without
// closing the wall there (port patch 3991), the walls joined and kept
// within the body (an inside wall) or outside it (an outside wall). The
// wall of each face is where it would be in a wall built at once; where
// walls of different groups overlap (a hole's wall reaching the side's)
// they join. Refused in words where they do not meet in one piece (a tube
// with both ends removed: two tubes). A boss standing on a removed face is
// a group of its own whose wall ends inside its rim, a hole of the removed
// face (the kernel builds that end with an inside wall and sharp joins,
// port patch 3991, mitcad#3991).
ShapePtr wall_by_groups(const std::string& feature, const Shape& body, const std::set<int>& removed,
                        const std::vector<std::vector<int>>& groups, double offset, GeomAbs_JoinType join,
                        const FaceOffsets& own) {
  detail::shell_trace("the faces left fall apart into " + std::to_string(groups.size()) +
                      " groups; their walls are built one group at a time");
  std::vector<ShapePtr> walls;
  for (std::size_t g = 0; g < groups.size(); ++g) {
    std::set<int> apart;
    for (std::size_t h = 0; h < groups.size(); ++h) {
      if (h != g) {
        apart.insert(groups[h].begin(), groups[h].end());
      }
    }
    FaceOffsets own_here;
    for (const int f : groups[g]) {
      const auto it = own.find(f);
      if (it != own.end()) {
        own_here.emplace(f, it->second);
      }
    }
    // (OCCT's offset widens the tolerances of its input's sub-shapes: each
    // group's on a copy of its own, with the same face numbers.)
    const ShapePtr copy = detail::working_copy(body);
    walls.push_back(thick_wall(feature, *copy, removed, apart, offset, join, own_here));
  }
  // Kept within the body (or outside it).
  return joined_within_body(body, removed, walls, offset, kWallsApart);
}

// (Defined with the draft's helpers below.)
std::optional<gp_Pnt> point_inside(const TopoDS_Face& face);

// The plane of a planar face, its normal out of the material; empty for a
// face of another surface.
std::optional<gp_Pln> outward_plane(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Plane) {
    return std::nullopt;
  }
  const gp_Pln plane = surface.Plane();
  if (face.Orientation() == TopAbs_REVERSED) {
    return gp_Pln(plane.Location(), plane.Axis().Direction().Reversed());
  }
  return gp_Pln(plane.Location(), plane.Axis().Direction());
}

// Points of the face: its vertices, points along its edges and inside it.
std::vector<gp_Pnt> face_points(const TopoDS_Face& face) {
  std::vector<gp_Pnt> points;
  for (TopExp_Explorer it(face, TopAbs_VERTEX); it.More(); it.Next()) {
    points.push_back(BRep_Tool::Pnt(TopoDS::Vertex(it.Current())));
  }
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    for (int i = 1; i < 8; ++i) {
      points.push_back(curve.Value(curve.FirstParameter() +
                                   (curve.LastParameter() - curve.FirstParameter()) * i / 8.0));
    }
  }
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  BRepTopAdaptor_FClass2d classifier(face, Precision::PConfusion());
  const BRepAdaptor_Surface surface(face);
  constexpr int kCells = 12;
  for (int a = 0; a < kCells; ++a) {
    for (int b = 0; b < kCells; ++b) {
      const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / kCells, v0 + (v1 - v0) * (b + 0.5) / kCells);
      if (classifier.Perform(uv) == TopAbs_IN) {
        points.push_back(surface.Value(uv.X(), uv.Y()));
      }
    }
  }
  return points;
}

// A part standing on a removed planar face that reaches past the face's
// edge (mitcad#4425: a pad or boss on a cylinder's, cone's or block's top
// or on a half torus's flat face, its side or corner reaching past the
// face's outer edge): the part's underside past the edge is a face left on
// the removed face's plane, facing the other way, and the part's faces and
// the body's side meet there.
struct PastTheEdge {
  // The removed face.
  int face = -1;
  // Its plane, the normal pointing out of the material, toward the part.
  gp_Pln plane;
  // The undersides: faces left on that plane facing the other way.
  std::set<int> undersides;
};

// The removed planar face a part standing on it reaches past (PastTheEdge),
// where every underside of the part on its plane lies within the wall
// (`thickness`) of its edges toward the part's faces: the part's wall
// covers it, and that wall and the body's side wall join under it. Empty
// where there is none.
std::optional<PastTheEdge> part_past_the_edge(const Shape& body, const std::set<int>& removed, double thickness) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_edge;
  TopExp::MapShapesAndAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of_edge);
  for (const int r : removed) {
    const TopoDS_Face& cap = TopoDS::Face(body.face(r));
    const std::optional<gp_Pln> plane = outward_plane(cap);
    if (!plane) {
      continue;
    }
    const gp_Dir out = plane->Axis().Direction();
    PastTheEdge found;
    found.face = r;
    found.plane = *plane;
    bool covered = true;
    for (int f = 0; f < body.face_count() && covered; ++f) {
      if (removed.count(f) > 0) {
        continue;
      }
      const TopoDS_Face& face = TopoDS::Face(body.face(f));
      const std::optional<gp_Pln> own = outward_plane(face);
      const double tolerance =
          std::max(kTolerance, std::max(BRep_Tool::Tolerance(cap), BRep_Tool::Tolerance(face)));
      if (!own || !own->Axis().Direction().IsOpposite(out, 1.0e-6) ||
          plane->Distance(own->Location()) > tolerance) {
        continue;
      }
      // The underside's edges toward the part: their other face lies on
      // the plane's outer side.
      BRep_Builder builder;
      TopoDS_Compound toward_part;
      builder.MakeCompound(toward_part);
      bool any = false;
      for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
        const int e = faces_of_edge.FindIndex(it.Current());
        if (e == 0) {
          continue;
        }
        for (const TopoDS_Shape& other : faces_of_edge(e)) {
          if (other.IsSame(face)) {
            continue;
          }
          const std::optional<gp_Pnt> inside = point_inside(TopoDS::Face(other));
          if (inside && gp_Vec(plane->Location(), *inside).Dot(gp_Vec(out)) > tolerance) {
            builder.Add(toward_part, it.Current());
            any = true;
            break;
          }
        }
      }
      if (!any) {
        detail::shell_trace("past the edge: a face on the removed face's plane facing the other way has no edge "
                            "toward a part beyond it");
        covered = false;
        break;
      }
      detail::DistanceTo to_part(toward_part);
      for (const gp_Pnt& point : face_points(face)) {
        const BRepExtrema_DistShapeShape& distance = to_part.measure(point);
        if (!distance.IsDone() || distance.Value() > thickness) {
          detail::shell_trace("past the edge: a face on the removed face's plane facing the other way reaches " +
                              (distance.IsDone() ? std::to_string(distance.Value()) : std::string("?")) +
                              " mm from the part's sides, more than the wall");
          covered = false;
          break;
        }
      }
      if (covered) {
        found.undersides.insert(f);
      }
    }
    if (covered && !found.undersides.empty()) {
      return found;
    }
    detail::shell_trace(std::string("past the edge: no underside of a part on the removed face's plane") +
                        (covered ? "" : " within the wall"));
  }
  return std::nullopt;
}

// (The wall of a body with a part reaching past a removed face's edge,
// defined after thick_solid, which it calls for each part.)
ShapePtr wall_past_the_edge(const std::string& feature, const Shape& body, const std::set<int>& removed,
                            const PastTheEdge& past, double offset, GeomAbs_JoinType join, bool tangent_chain);

// The wall between the body's surface and its offset by `offset` (negative
// inside), with the removed faces open. The outside of the wall keeps the
// face names; the inside is offset(<face>). The faces of `own_offsets` (of
// the input) are offset by their own offsets (spread_own_offsets). A wire
// left open across a gap of at most kWireGap is closed
// (with_wire_gaps_closed, mitcad#2699). Where the faces left fall apart
// into groups, the wall is built group by group (wall_by_groups,
// mitcad#2968). Where a part standing on a removed planar face reaches past
// its edge, an inside wall with sharp joins is built part by part
// (wall_past_the_edge, mitcad#4425; not again within a part,
// `past_the_edge` false).
ShapePtr thick_solid_as_given(const std::string& feature, const Shape& input, const std::set<int>& removed_faces,
                              double offset, GeomAbs_JoinType join, const FaceOffsets& own_offsets,
                              bool tangent_chain, bool past_the_edge) {
  // OCCT's offset widens the tolerances of its input's sub-shapes.
  ShapePtr copy = detail::working_copy(input);
  cut_end_slivers(copy->occt());
  // (mitcad#4048) A face on a spindle torus built as a surface of
  // revolution (a profile swept along an arc tighter than the profile is
  // deep) is offset as the torus it is: the kernel's sharp thick solid of a
  // body with such a face joined smoothly to a torus and a sphere failed at
  // any thickness, inside and outside, and builds with the torus (port
  // patch 2457 offsets spindle tori). The faces keep their order and names.
  std::string tori_refused;
  if (const ShapePtr tori = detail::spindle_tori(*copy, &tori_refused)) {
    detail::shell_trace("faces on a spindle torus built as a surface of revolution put on the torus");
    copy = tori;
  } else if (!tori_refused.empty()) {
    detail::shell_trace("faces on a spindle torus left as surfaces of revolution: " + tori_refused);
  }
  std::set<int> removed = removed_faces;
  FaceOffsets own = own_offsets;
  // (The inside wall with sharp joins leaves the far side of a thickened
  // sheet whole where it is removed.)
  const ShapePtr split = split_at_creases(*copy, removed, &own, kShellSplitFailed,
                                          offset < 0.0 && join == GeomAbs_Intersection);
  const Shape& body = split ? *split : *copy;
  spread_own_offsets(body, removed, offset, join == GeomAbs_Arc, tangent_chain, own);
  // (Only an inside wall with sharp joins and no faces of their own
  // offsets: the boss's wall ends on the removed face's plane as port patch
  // 3991 builds it within the edge.)
  if (past_the_edge && offset < 0.0) {
    detail::shell_trace(std::string("past the edge: ") + (join == GeomAbs_Intersection ? "sharp" : "rounded") +
                        " joins, " + std::to_string(own.size()) + " faces of their own offsets, " +
                        std::to_string(removed.size()) + " removed of " + std::to_string(body.face_count()));
  }
  if (past_the_edge && offset < 0.0 && join == GeomAbs_Intersection && own.empty()) {
    if (const std::optional<PastTheEdge> past = part_past_the_edge(body, removed, -offset)) {
      if (ShapePtr wall = wall_past_the_edge(feature, body, removed, *past, offset, join, tangent_chain)) {
        return wall;
      }
    }
  }
  const std::vector<std::vector<int>> groups = kept_groups(body, removed);
  if (groups.size() > 1) {
    return wall_by_groups(feature, body, removed, groups, offset, join, own);
  }
  return thick_wall(feature, body, removed, {}, offset, join, own);
}

// (mitcad#4498) What `make` builds of `body`, or where the geometry kernel
// fails on it and the body has faces on a sphere holding a pole or a piece
// of its seam (a revolved dome cut to a slab: the cut edge split where the
// seam ends on it, the seam an edge inside the face), what it builds of the
// same body with those faces on the sphere turned so that the pole and the
// seam lie off them (detail::spheres_turned_off_poles): the same faces,
// exactly, in the same order with their names. Where that fails too, no
// face is such or the first try took longer than kTurnedRetryWithin, the
// first failure stands. `trace` says that it was tried. With `say` that
// failure is told while the second try runs (detail::FailureSoFar,
// mitcad#7098; a shell tells its own).
constexpr double kTurnedRetryWithin = 10.0; // s

template <class Make>
ShapePtr with_spheres_turned(const Shape& body, const char* what, void (*trace)(const std::string&),
                             Make&& make, bool say = false) {
  std::exception_ptr failure;
  std::string reason;
  const auto began = std::chrono::steady_clock::now();
  try {
    return make(body);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const std::exception& error) {
    failure = std::current_exception();
    reason = error.what();
  }
  // The second try builds everything again. Where the first took long (the
  // offset of eight pockets of a ball retainer: the kernel's offset of the
  // body, then the regions the faces enclose, both failing after 48 s), a
  // second would run past the time an item of an import has (60 s) and the
  // panel's preview would wait as long again: there the first failure
  // stands.
  const double took = std::chrono::duration<double>(std::chrono::steady_clock::now() - began).count();
  if (took > kTurnedRetryWithin) {
    std::rethrow_exception(failure);
  }
  const ShapePtr turned = detail::spheres_turned_off_poles(body);
  if (!turned) {
    std::rethrow_exception(failure);
  }
  trace(std::string(what) + " failed (" + reason +
        "); again with the faces on spheres turned so that their poles and seams lie off them");
  const detail::FailureSoFar so_far(say ? failure : std::exception_ptr());
  try {
    return make(*turned);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const std::exception& error) {
    trace(std::string(what) + " with the spheres turned failed too: " + error.what());
  }
  std::rethrow_exception(failure);
}

// The wall of thick_solid_as_given, again with the faces on spheres turned
// off their poles and seams where it fails (with_spheres_turned).
ShapePtr thick_solid(const std::string& feature, const Shape& input, const std::set<int>& removed_faces,
                     double offset, GeomAbs_JoinType join, const FaceOffsets& own_offsets = {},
                     bool tangent_chain = true, bool past_the_edge = true) {
  return with_spheres_turned(input, "the thick solid", &detail::shell_trace, [&](const Shape& body) {
    return thick_solid_as_given(feature, body, removed_faces, offset, join, own_offsets, tangent_chain,
                                past_the_edge);
  });
}

// Refusal of a wall built part by part (wall_past_the_edge) whose walls do
// not meet in one piece.
constexpr const char* kPartWallApart =
    "shell failed; the wall of a part standing on a removed face and reaching past its edge does not meet the "
    "rest of the wall, so the body would come apart into separate pieces";

// The inside wall of a body with a part standing on a removed planar face
// and reaching past its edge (part_past_the_edge, mitcad#4425: a pad
// turned on a cylinder's top with its corner past the rim, a boss on a
// cone's top overhanging its edge). The part's underside past the edge is
// narrower than the wall; its offset vanishes, and the kernel's wall of
// the whole body failed there (the inward offset not done). The body is
// split along the removed face's plane: the body's part on the inner side
// of the plane (whose face on the plane, the removed face and the part's
// foot within its edge, is open) and the parts beyond it (whose faces on
// the plane, the foot and the underside, are open). Each part's wall is
// the kernel's (thick_solid), the walls are joined and kept within the
// body (as wall_by_groups joins the walls of the groups of faces left): the
// part's wall ends on the plane as port patch 3991 ends the wall of a boss
// standing within the edge (mitcad#3991), over the cavity facing it, and
// joins the body's side wall under the overhang, where its end covers the
// underside. Null where the body cannot be split so (the shell goes on
// with the whole body's wall).
ShapePtr wall_past_the_edge(const std::string& feature, const Shape& body, const std::set<int>& removed,
                            const PastTheEdge& past, double offset, GeomAbs_JoinType join, bool tangent_chain) {
  detail::shell_trace("a part standing on a removed face reaches past its edge (" +
                      std::to_string(past.undersides.size()) +
                      " undersides narrower than the wall); the body is split along that face's plane and "
                      "each part's wall built on its own");
  // The plane as a face reaching past the body on every side.
  Bnd_Box box;
  BRepBndLib::Add(body.occt(), box);
  if (box.IsVoid()) {
    return nullptr;
  }
  const gp_Dir out = past.plane.Axis().Direction();
  const gp_Pnt middle((box.CornerMin().XYZ() + box.CornerMax().XYZ()) * 0.5);
  const double along = gp_Vec(past.plane.Location(), middle).Dot(gp_Vec(out));
  const gp_Pnt centre = middle.Translated(gp_Vec(out) * -along);
  const double reach = std::sqrt(box.SquareExtent()) + 1.0;
  const TopoDS_Face cutter =
      BRepBuilderAPI_MakeFace(gp_Pln(centre, out), -reach, reach, -reach, reach).Face();
  BRepAlgoAPI_Splitter splitter;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(body.occt());
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(cutter);
  splitter.SetArguments(arguments);
  splitter.SetTools(tools);
  splitter.SetNonDestructive(true);
  detail::build(splitter);
  if (!splitter.IsDone() || splitter.HasErrors()) {
    detail::shell_trace("the body could not be split along the removed face's plane");
    return nullptr;
  }
  // The pieces on the plane's inner side and beyond it.
  std::vector<TopoDS_Shape> pieces;
  bool inner = false;
  bool beyond = false;
  for (TopExp_Explorer it(splitter.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(it.Current(), props);
    const bool outer = gp_Vec(centre, props.CentreOfMass()).Dot(gp_Vec(out)) > 0.0;
    (outer ? beyond : inner) = true;
    pieces.push_back(it.Current());
  }
  if (!inner || !beyond) {
    detail::shell_trace("the removed face's plane leaves the body in one piece");
    return nullptr;
  }
  detail::shell_trace("past the edge: the split made " + std::to_string(pieces.size()) + " pieces");
  std::vector<ShapePtr> walls;
  for (const TopoDS_Shape& piece : pieces) {
    // Which of the body's faces each face of the piece comes from (none: a
    // face the split made).
    ShapeMap faces;
    TopExp::MapShapes(piece, TopAbs_FACE, faces);
    std::vector<std::vector<int>> sources(static_cast<std::size_t>(faces.Extent()));
    for (int f = 0; f < body.face_count(); ++f) {
      const TopoDS_Shape& face = body.face(f);
      if (splitter.IsDeleted(face)) {
        continue;
      }
      std::vector<TopoDS_Shape> images;
      for (const TopoDS_Shape& image : splitter.Modified(face)) {
        images.push_back(image);
      }
      if (images.empty()) {
        images.push_back(face);
      }
      for (const TopoDS_Shape& image : images) {
        const int at = faces.FindIndex(image);
        if (at > 0) {
          sources[static_cast<std::size_t>(at - 1)].push_back(f);
        }
      }
    }
    // Open: the faces of removed faces, the undersides and the faces the
    // split made (the part's foot within the edge).
    const auto open = [&](const std::vector<int>& from) {
      return from.empty() || std::any_of(from.begin(), from.end(), [&](int f) {
               return removed.count(f) > 0 || past.undersides.count(f) > 0;
             });
    };
    // The open faces on the plane made one where they meet (the removed
    // face and the foot within the edge, the foot and the underside): the
    // part's face on the plane as one opening, as a body without the part
    // has it.
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_edge;
    TopExp::MapShapesAndAncestors(piece, TopAbs_EDGE, TopAbs_FACE, faces_of_edge);
    // Both merges compare surfaces and curves within the piece's own
    // tolerance (the largest of its vertices' and edges'), not below it:
    // around an underside a few hundred-thousandths across, the boolean that
    // put the part on the body can leave its vertices and edges wider than
    // the merges' default, and the short pieces of an edge along the
    // opening would not count as one curve with the rest (for the angle the
    // edge merge accepts, see below).
    double piece_tolerance = Precision::Confusion();
    for (const TopAbs_ShapeEnum kind : {TopAbs_VERTEX, TopAbs_EDGE}) {
      for (TopExp_Explorer it(piece, kind); it.More(); it.Next()) {
        piece_tolerance = std::max(piece_tolerance, kind == TopAbs_VERTEX
                                                        ? BRep_Tool::Tolerance(TopoDS::Vertex(it.Current()))
                                                        : BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
      }
    }
    ShapeUpgrade_UnifySameDomain unify(piece, false, true, false);
    unify.SetLinearTolerance(piece_tolerance);
    for (int e = 1; e <= faces_of_edge.Extent(); ++e) {
      // (between two faces, not along the seam of one)
      bool between_open =
          faces_of_edge(e).Extent() > 1 && !faces_of_edge(e).First().IsSame(faces_of_edge(e).Last());
      for (const TopoDS_Shape& face : faces_of_edge(e)) {
        between_open = between_open && open(sources[static_cast<std::size_t>(faces.FindIndex(face) - 1)]);
      }
      if (!between_open) {
        unify.KeepShape(faces_of_edge.FindKey(e));
      }
    }
    unify.Build();
    if (unify.Shape().IsNull()) {
      return nullptr;
    }
    // The vertices the split left where the part's sides crossed the removed
    // face's edge taken away: once the faces on the plane are one, the edge
    // of a face kept along the opening (a block's end, the part's side) is
    // cut there into pieces along one line or circle between the same two
    // faces, and with them the kernel's wall of the piece failed (the offset
    // faces did not close up, or the wall closed over the opening; a block
    // with its top open failed so). The edges are made one again.
    //
    // (mitcad#4477) The edge merge also compares directions: a chain of
    // line edges is joined only where the direction of its first edge,
    // taken from that edge's two ends, agrees with the rest within the
    // merge's angular tolerance, by default 1e-12 radians. A pad's corner
    // 0.00001 past a cylinder's rim leaves pieces of the pad's sides about
    // 0.000014 long between the corner and the rim; the rounding of their
    // ends' coordinates (about 1e-16 at 1.5 from the origin) turns their
    // direction by a few 1e-12 radians, and on the side whose chain starts
    // at the corner the pieces stayed apart (at 0.01 past the rim the
    // pieces are a thousand times longer and the turn as much smaller).
    // The angle the merge accepts is now at least the turn the rounding of
    // its ends' coordinates can give the direction of the piece's shortest
    // line edge (16 units of rounding of the ends' largest coordinate over
    // the edge's length; a piece far from the origin, its coordinates
    // rounded more coarsely, gets a larger angle). The merge still checks
    // that a joined chain deviates from one line by no more than the
    // piece's tolerance, so lines that truly turn stay apart. Edges no
    // longer than that tolerance are left out of the angle.
    double piece_angle = Precision::Angular();
    for (TopExp_Explorer it(unify.Shape(), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      if (curve.GetType() != GeomAbs_Line) {
        continue;
      }
      const gp_Pnt start = curve.Value(curve.FirstParameter());
      const gp_Pnt end = curve.Value(curve.LastParameter());
      const double length = start.Distance(end);
      if (length <= piece_tolerance) {
        continue;
      }
      double farthest = 0.0;
      for (const gp_Pnt& point : {start, end}) {
        farthest = std::max({farthest, std::abs(point.X()), std::abs(point.Y()), std::abs(point.Z())});
      }
      piece_angle = std::max(piece_angle, 16.0 * std::numeric_limits<double>::epsilon() * farthest / length);
    }
    ShapeUpgrade_UnifySameDomain whole_edges(unify.Shape(), true, false, false);
    whole_edges.SetLinearTolerance(piece_tolerance);
    whole_edges.SetAngularTolerance(piece_angle);
    whole_edges.Build();
    const TopoDS_Shape merged = whole_edges.Shape().IsNull() ? unify.Shape() : whole_edges.Shape();
    const bool edges_joined = !whole_edges.Shape().IsNull();
    // A face of the piece in the merged piece: its images through both
    // merges (none where it was taken into another face's image).
    const auto images_of = [&](const TopoDS_Shape& face) {
      std::vector<TopoDS_Shape> images;
      const auto through = [](const occ::handle<BRepTools_History>& history, const TopoDS_Shape& shape,
                              std::vector<TopoDS_Shape>& out) {
        if (history.IsNull()) {
          out.push_back(shape);
          return;
        }
        if (history->IsRemoved(shape)) {
          return;
        }
        const NCollection_List<TopoDS_Shape>& modified = history->Modified(shape);
        if (modified.IsEmpty()) {
          out.push_back(shape);
          return;
        }
        for (const TopoDS_Shape& image : modified) {
          out.push_back(image);
        }
      };
      std::vector<TopoDS_Shape> first;
      through(unify.History(), face, first);
      if (!edges_joined) {
        return first;
      }
      for (const TopoDS_Shape& image : first) {
        through(whole_edges.History(), image, images);
      }
      return images;
    };
    // Each face of the merged piece: open or not, and its names (those of
    // the body's faces it comes from; the open ones on the plane, of the
    // removed face, as the wall's end there lies on its surface).
    ShapeMap merged_faces;
    TopExp::MapShapes(merged, TopAbs_FACE, merged_faces);
    std::vector<bool> opened(static_cast<std::size_t>(merged_faces.Extent()), false);
    std::vector<NameList> names(static_cast<std::size_t>(merged_faces.Extent()));
    for (int i = 1; i <= faces.Extent(); ++i) {
      const std::vector<int>& from = sources[static_cast<std::size_t>(i - 1)];
      for (const TopoDS_Shape& image : images_of(faces(i))) {
        const int at = merged_faces.FindIndex(image);
        if (at == 0) {
          continue;
        }
        const std::size_t m = static_cast<std::size_t>(at - 1);
        const bool is_open = open(from);
        opened[m] = opened[m] || is_open;
        for (const int f : from) {
          if (!is_open || removed.count(f) > 0) {
            names[m].insert(names[m].end(), body.face_names(f).begin(), body.face_names(f).end());
          }
        }
      }
    }
    std::vector<Shape::NamedFace> named;
    for (int m = 1; m <= merged_faces.Extent(); ++m) {
      NameList& list = names[static_cast<std::size_t>(m - 1)];
      if (list.empty() && opened[static_cast<std::size_t>(m - 1)]) {
        list = body.face_names(past.face);
      }
      if (!list.empty()) {
        named.push_back({merged_faces(m), list});
      }
    }
    const Shape part(merged, named);
    std::set<int> part_removed;
    for (int m = 1; m <= merged_faces.Extent(); ++m) {
      if (opened[static_cast<std::size_t>(m - 1)]) {
        const int at = part.face_index(merged_faces(m));
        if (at >= 0) {
          part_removed.insert(at);
        }
      }
    }
    int opened_before = 0;
    for (const std::vector<int>& from : sources) {
      opened_before += open(from) ? 1 : 0;
    }
    detail::shell_trace("past the edge: a piece of " + std::to_string(faces.Extent()) + " faces (" +
                        std::to_string(opened_before) + " open), merged " + std::to_string(part.face_count()) +
                        " faces (" + std::to_string(part_removed.size()) + " open)");
    if (detail::shell_tracing()) {
      // The piece's edges before and after the edge merge, and those shorter
      // than the wall: their curve, length, end tolerances and faces.
      ShapeMap before_edges;
      TopExp::MapShapes(unify.Shape(), TopAbs_EDGE, before_edges);
      NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> merged_edges;
      TopExp::MapShapesAndAncestors(merged, TopAbs_EDGE, TopAbs_FACE, merged_edges);
      detail::shell_trace("past the edge: " + std::to_string(before_edges.Extent()) +
                          " edges on the piece after the face merge, " + std::to_string(merged_edges.Extent()) +
                          " after the edge merge (" + (edges_joined ? "done" : "not done") + ")");
      char within[128];
      std::snprintf(within, sizeof within, "past the edge: the edge merge within %.3g mm and %.3g radians",
                    piece_tolerance, piece_angle);
      detail::shell_trace(within);
      for (int e = 1; e <= merged_edges.Extent(); ++e) {
        const TopoDS_Edge& edge = TopoDS::Edge(merged_edges.FindKey(e));
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        GProp_GProps props;
        BRepGProp::LinearProperties(edge, props);
        if (props.Mass() >= -offset) {
          continue;
        }
        TopoDS_Vertex first;
        TopoDS_Vertex last;
        TopExp::Vertices(edge, first, last);
        int open_faces = 0;
        for (const TopoDS_Shape& face : merged_edges(e)) {
          const int at = merged_faces.FindIndex(face);
          open_faces += at > 0 && opened[static_cast<std::size_t>(at - 1)] ? 1 : 0;
        }
        char line[256];
        std::snprintf(line, sizeof line,
                      "past the edge: a short edge, curve type %d, %.3g mm long, tolerance %.3g, ends %.3g and "
                      "%.3g, on %d faces (%d open)",
                      static_cast<int>(BRepAdaptor_Curve(edge).GetType()), props.Mass(), BRep_Tool::Tolerance(edge),
                      first.IsNull() ? -1.0 : BRep_Tool::Tolerance(first),
                      last.IsNull() ? -1.0 : BRep_Tool::Tolerance(last), merged_edges(e).Extent(), open_faces);
        detail::shell_trace(line);
      }
    }
    if (part_removed.empty() || static_cast<int>(part_removed.size()) >= part.face_count()) {
      detail::shell_trace("a part split off along the removed face's plane has no face left or none open");
      return nullptr;
    }
    try {
      walls.push_back(thick_solid_as_given(feature, part, part_removed, offset, join, {}, tangent_chain, false));
    } catch (const std::exception& error) {
      detail::shell_trace(std::string("past the edge: the piece's wall failed: ") + error.what());
      throw;
    }
  }
  return joined_within_body(body, removed, walls, offset, kPartWallApart);
}

// (mitcad#4486) Neighbouring faces on one plane, facing the same way, made
// one face before the kernel's offset of the whole body. The edge between
// them is no crease: the kernel takes it as an edge between faces meeting
// smoothly and moves it along the plane's normal as it is, while the
// plane's own edges, where it meets a sphere or a slanted side, are drawn
// in by the wall. A split along a notch's floor leaves the floor and the
// split's face side by side on one plane; at a wall of 120 mm the floor's
// circle, 1075 mm from the axis at its far side, reached 57 mm past the rim
// of the moved plane (1018 mm from the axis), and the offset's plane face
// came out with a wire that does not close. Faces with offsets of their own
// (`own`, by index; carried over to the merged body) are merged only with
// faces of the same offset. Each merged face keeps the names of the faces
// it is made of, in their order; `sources` gets, for each face made of
// several (by its first name), the first names of those faces, for the
// names of its offset. Null where no faces lie so, or where the merge fails
// or leaves an invalid shape: the body is then offset as it is.
ShapePtr merged_on_planes(const Shape& body, FaceOffsets* own, std::map<std::string, NameList>& sources) {
  const auto own_of = [&](int f) -> std::optional<double> {
    if (own == nullptr) {
      return std::nullopt;
    }
    const auto it = own->find(f);
    return it == own->end() ? std::nullopt : std::optional<double>(it->second);
  };
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_edge;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of_edge);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> keep;
  int across = 0;
  double linear = Precision::Confusion();
  for (int e = 1; e <= faces_of_edge.Extent(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces_of_edge.FindKey(e));
    const NCollection_List<TopoDS_Shape>& faces = faces_of_edge(e);
    bool merge = false;
    if (faces.Extent() == 2 && !faces.First().IsSame(faces.Last()) && !BRep_Tool::Degenerated(edge)) {
      const int a = body.face_index(faces.First());
      const int b = body.face_index(faces.Last());
      if (a >= 0 && b >= 0 && own_of(a) == own_of(b)) {
        const std::optional<gp_Pln> first = outward_plane(body.face(a));
        const std::optional<gp_Pln> second = outward_plane(body.face(b));
        const double tolerance = std::max(10.0 * kTolerance, BRep_Tool::Tolerance(edge));
        merge = first && second && first->Axis().Direction().IsEqual(second->Axis().Direction(), 1.0e-9) &&
                first->Distance(second->Location()) <= tolerance &&
                second->Distance(first->Location()) <= tolerance;
        if (merge) {
          linear = std::max(linear, tolerance);
        }
      }
    }
    if (merge) {
      ++across;
    } else {
      keep.Add(edge);
    }
  }
  if (across == 0) {
    return nullptr;
  }
  try {
    OCC_CATCH_SIGNALS
    ShapeUpgrade_UnifySameDomain unify(body.occt(), false, true, false);
    unify.KeepShapes(keep);
    unify.SetSafeInputMode(true);
    unify.AllowInternalEdges(false);
    unify.SetLinearTolerance(linear);
    unify.Build();
    const TopoDS_Shape merged = unify.Shape();
    const occ::handle<BRepTools_History> history = unify.History();
    if (merged.IsNull() || history.IsNull() || !detail::is_valid(merged)) {
      detail::shell_trace("offset: the faces on one plane could not be merged; the body is offset as it is");
      return nullptr;
    }
    ShapeMap merged_faces;
    TopExp::MapShapes(merged, TopAbs_FACE, merged_faces);
    if (merged_faces.Extent() >= body.face_count()) {
      return nullptr;
    }
    // The body's faces each merged face is made of, in the body's order.
    std::vector<std::vector<int>> from(static_cast<std::size_t>(merged_faces.Extent()));
    for (int f = 0; f < body.face_count(); ++f) {
      if (history->IsRemoved(body.face(f))) {
        return nullptr;
      }
      std::vector<TopoDS_Shape> images;
      for (const TopoDS_Shape& image : history->Modified(body.face(f))) {
        images.push_back(image);
      }
      if (images.empty()) {
        images.push_back(body.face(f));
      }
      for (const TopoDS_Shape& image : images) {
        const int at = merged_faces.FindIndex(image);
        if (at == 0) {
          return nullptr;
        }
        from[static_cast<std::size_t>(at - 1)].push_back(f);
      }
    }
    std::vector<Shape::NamedFace> named;
    // (The faces made of several, keyed below by the merged face's first
    // name as the shape keeps it: a Shape sorts each face's names.)
    std::vector<std::pair<TopoDS_Shape, NameList>> made_of;
    std::vector<std::pair<TopoDS_Shape, double>> own_faces_merged;
    for (int m = 1; m <= merged_faces.Extent(); ++m) {
      const std::vector<int>& parts = from[static_cast<std::size_t>(m - 1)];
      if (parts.empty()) {
        return nullptr;
      }
      NameList names;
      NameList firsts;
      for (const int f : parts) {
        for (const std::string& name : body.face_names(f)) {
          if (std::find(names.begin(), names.end(), name) == names.end()) {
            names.push_back(name);
          }
        }
        const std::string first = detail::primary_name(body, f);
        if (!first.empty() && std::find(firsts.begin(), firsts.end(), first) == firsts.end()) {
          firsts.push_back(first);
        }
      }
      if (parts.size() > 1 && !names.empty()) {
        made_of.emplace_back(merged_faces(m), firsts);
      }
      named.push_back({merged_faces(m), names});
      if (const std::optional<double> distance = own_of(parts.front())) {
        own_faces_merged.emplace_back(merged_faces(m), *distance);
      }
    }
    ShapePtr out = std::make_shared<Shape>(merged, named);
    FaceOffsets offsets;
    for (const auto& [face, distance] : own_faces_merged) {
      const int index = out->face_index(face);
      if (index < 0) {
        return nullptr;
      }
      offsets[index] = distance;
    }
    std::map<std::string, NameList> by_name;
    for (const auto& [face, firsts] : made_of) {
      const int index = out->face_index(face);
      if (index < 0 || out->face_names(index).empty()) {
        return nullptr;
      }
      by_name[out->face_names(index).front()] = firsts;
    }
    if (own != nullptr) {
      *own = offsets;
    }
    sources = by_name;
    detail::shell_trace("offset: " + std::to_string(body.face_count() - out->face_count()) +
                        " faces merged into a neighbor on the same plane (" + std::to_string(across) +
                        " edges between them)");
    return out;
  } catch (const Standard_Failure&) {
    detail::shell_trace("offset: the merge of the faces on one plane raised; the body is offset as it is");
    return nullptr;
  }
}

// The body offset by `offset` as a closed solid, with each face named after
// the body face it comes from: the same names, or offset(<face>) with `inner`.
// The faces of `own_offsets` (of the input) are offset by their own offsets
// (spread_own_offsets).
ShapePtr offset_body(const std::string& feature, const Shape& input, double offset,
                     GeomAbs_JoinType join, bool inner, const FaceOffsets& own_offsets = {},
                     bool tangent_chain = true) {
  // With MITCAD_SHELL_TRACE (mitcad#3628): each phase's time as it ends,
  // and a line as the kernel's offset starts, so that a shell that runs
  // out of time on a body of thousands of faces (a modelled thread's)
  // shows whether its own preparation or the kernel's offset holds it.
  auto phase_start = std::chrono::steady_clock::now();
  const auto phase = [&phase_start](const std::string& what) {
    if (!detail::shell_tracing()) {
      return;
    }
    const auto now = std::chrono::steady_clock::now();
    char seconds[32];
    std::snprintf(seconds, sizeof seconds, "%.3f s", std::chrono::duration<double>(now - phase_start).count());
    detail::shell_trace("offset: " + what + ": " + seconds);
    phase_start = now;
  };
  // OCCT's offset widens the tolerances of its input's sub-shapes.
  const ShapePtr copy = detail::working_copy(input);
  cut_end_slivers(copy->occt());
  phase("the copy of " + std::to_string(input.face_count()) + " faces and its slivers");
  std::set<int> none;
  FaceOffsets own = own_offsets;
  // (mitcad#4486) Neighbouring faces on one plane as one face.
  std::map<std::string, NameList> merged_from;
  const ShapePtr merged = merged_on_planes(*copy, &own, merged_from);
  const Shape& start = merged ? *merged : *copy;
  const ShapePtr split = split_at_creases(start, none, &own);
  const Shape& body = split ? *split : start;
  spread_own_offsets(body, none, offset, join == GeomAbs_Arc, tangent_chain, own);
  const TopoDS_Shape solid = offset_input(body.occt());
  phase(std::string("the faces split at creases (") + (split ? "some" : "none") +
        "); the kernel's offset of " + std::to_string(body.face_count()) + " faces starts");
  OffsetShapeWithOwnOffsets maker;
  std::optional<detail::StepWatch> steps;
  watch_kernel_offset(steps);
  run_watched(
      [&](const Message_ProgressRange& range) {
        named_failure([&] {
          if (own.empty()) {
            maker.PerformByJoin(solid, offset, kTolerance, BRepOffset_Skin, false, false, join, false, range);
          } else {
            maker.make(solid, offset, join, own_faces(body, own), range);
          }
        });
      },
      steps);
  finish_watch(steps, maker.IsDone(), maker.MakeOffset());
  phase(maker.IsDone() ? "the kernel's offset" : "the kernel's offset, failed");
  if (!maker.IsDone()) {
    throw std::runtime_error(offset_failure_at(maker.MakeOffset(), body, none, offset, join));
  }
  const TopoDS_Shape result = single_solid(maker.Shape(), "the shell");
  detail::FaceNamer namer(result);
  for (int i = 0; i < body.face_count(); ++i) {
    const NameList& names = body.face_names(i);
    if (names.empty()) {
      continue;
    }
    // (A face merged from neighbours on one plane, merged_on_planes: the
    // offset of each of them.)
    const auto made_of = merged_from.find(names.front());
    for (const TopoDS_Shape& face : generated_faces(maker, body.face(i))) {
      if (inner && made_of != merged_from.end()) {
        for (const std::string& part : made_of->second) {
          namer.add(face, face_name(feature, "offset", part));
        }
      } else if (inner) {
        namer.add(face, face_name(feature, "offset", names.front()));
      } else {
        add_names(namer, face, names);
      }
    }
  }
  name_generated_from_edges(namer, maker, body, feature, {});
  ShapePtr named = namer.shape();
  phase("the offset's names");
  return named;
}

// The body itself with every face renamed offset(<face>), as a void.
ShapePtr renamed_as_inner(const std::string& feature, const Shape& body) {
  std::vector<Shape::NamedFace> faces;
  for (int i = 0; i < body.face_count(); ++i) {
    if (!body.face_names(i).empty()) {
      faces.push_back({body.face(i), {face_name(feature, "offset", body.face_names(i).front())}});
    }
  }
  return std::make_shared<Shape>(body.occt(), faces);
}

TopoDS_Shell outer_shell(const TopoDS_Shape& solid) {
  TopExp_Explorer it(solid, TopAbs_SHELL);
  if (!it.More()) {
    throw std::runtime_error("the shell has no surface");
  }
  return TopoDS::Shell(it.Current());
}

// A solid bounded by the outer body and, reversed, the inner one.
ShapePtr hollow(const Shape& outer, const Shape& inner) {
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, outer_shell(outer.occt()));
  builder.Add(solid, outer_shell(inner.occt()).Reversed());
  std::vector<Shape::NamedFace> faces;
  for (const Shape* part : {&outer, &inner}) {
    for (int i = 0; i < part->face_count(); ++i) {
      faces.push_back({part->face(i), part->face_names(i)});
    }
  }
  detail::FaceNamer namer(solid);
  for (const Shape::NamedFace& face : faces) {
    add_names(namer, face.face, face.names);
  }
  namer.finish();
  return namer.shape();
}

// Fuses the inner and outer walls of a shell to both sides.
ShapePtr fuse_walls(const Shape& inner, const Shape& outer) {
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(inner.occt());
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(outer.occt());
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  detail::build(fuse);
  if (!fuse.IsDone() || fuse.HasErrors()) {
    throw std::runtime_error("shell failed; the inner and outer walls could not be joined");
  }
  fuse.SimplifyResult();
  detail::FaceNamer namer(fuse.Shape());
  namer.carry(fuse, inner);
  namer.carry(fuse, outer);
  namer.finish();
  return namer.shape();
}

// The volume of the shape measured on a copy whose faces are split where
// their surfaces are less than C2 continuous. The kernel integrates a face
// with a fixed number of Gauss points over its whole parameter range (and
// an offset surface without its basis's knots), which is far off on one
// face that runs through pieces of very different curvature joined C1: the
// side of a loft through sections merged into one smooth edge each, and
// above all its offset (mitcad#2271: a valid 2 mm wall of 85 900 mm3
// measured -10 460, so Shell called it empty). Split there, each piece is
// smooth and measured as well as any face. The volumes MitCad reports do
// not take this rule: the analysis library integrates every face span by
// span between its surface's knots (mitcad#2309).
double split_volume(const TopoDS_Shape& shape) {
  ShapeUpgrade_ShapeDivideContinuity divide(BRepBuilderAPI_Copy(shape).Shape());
  divide.SetBoundaryCriterion(GeomAbs_C2);
  divide.SetPCurveCriterion(GeomAbs_C0);
  divide.SetSurfaceCriterion(GeomAbs_C2);
  // Perform says whether it split anything; unsplit, the result is the
  // copy as it was.
  divide.Perform();
  const TopoDS_Shape split = divide.Result();
  GProp_GProps props;
  BRepGProp::VolumeProperties(split.IsNull() ? shape : split, props);
  return props.Mass();
}

// The words of a shell's invalid result where they can be told
// (mitcad#4316): an edge of the wall whose range runs past the end of its
// curve. The geometry kernel's rounded wall extends the offsets of the
// faces along a removed face down to it. A section of two such offsets can
// end short of the removed face, and the kernel gave the edge the range
// down to it without extending its curve (the reported design's whole
// body, Rounded outside: the cut side's offset where it meets the sweep's
// tight end, 1 mm short of the open bottom). The place is the edge's end
// past its curve.
detail::InvalidCause shell_invalid_cause(const detail::CheckFinding& finding) {
  detail::InvalidCause cause;
  if (finding.status != BRepCheck_InvalidRange || finding.shape.IsNull() ||
      finding.shape.ShapeType() != TopAbs_EDGE) {
    return cause;
  }
  const TopoDS_Edge edge = TopoDS::Edge(finding.shape.Oriented(TopAbs_FORWARD));
  cause.words = "where the geometry kernel carried the offsets of the faces down to the removed face, it made an "
                "edge of the wall reach past the end of the curve it lies on";
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  TopoDS_Vertex from;
  TopoDS_Vertex to;
  TopExp::Vertices(edge, from, to);
  if (!curve.IsNull() && !curve->IsPeriodic()) {
    const bool past_start = first < curve->FirstParameter();
    cause.detail = "the edge's range runs past its curve's " + std::string(past_start ? "start" : "end");
    const TopoDS_Vertex& end = past_start ? from : to;
    if (!end.IsNull()) {
      cause.places.push_back(point_place(BRep_Tool::Pnt(end)));
    }
  } else if (!from.IsNull()) {
    cause.places.push_back(point_place(BRep_Tool::Pnt(from)));
  }
  return cause;
}

// The volume check of check_result: a result with no volume is refused.
void require_volume(const ShapePtr& shape, const char* operation);

void check_result(const ShapePtr& shape, const char* operation) {
  if (std::string(operation) == "the shell") {
    if (const std::optional<detail::CheckFinding> finding = detail::check_finding(shape->occt())) {
      throw std::runtime_error(detail::invalid_error(operation, *finding, shell_invalid_cause));
    }
  } else {
    detail::require_valid(shape->occt(), operation);
  }
  require_volume(shape, operation);
}

// (mitcad#5367) The kept faces of `body` (not `removed`, named) whose
// offsets by an inside wall of `inside` reach `at`, a face, wire, edge or
// vertex of the wall: those no farther from it than the wall (and a
// hundredth of it). Every point of the inside of the wall lies the wall's
// thickness from the faces whose offsets make it and farther from the
// others, so these are the faces whose offsets meet there. Empty where
// `at` is a shell or a solid, or every kept face is that near (nothing
// told apart).
std::vector<int> faces_offset_to(const Shape& body, const std::set<int>& removed, double inside,
                                 const TopoDS_Shape& at, gp_Pnt* point) {
  std::vector<int> found;
  if (at.IsNull() || !(inside > 0.0)) {
    return found;
  }
  const TopAbs_ShapeEnum type = at.ShapeType();
  if (type != TopAbs_FACE && type != TopAbs_WIRE && type != TopAbs_EDGE && type != TopAbs_VERTEX &&
      type != TopAbs_COMPOUND) {
    return found;
  }
  const double reach = 1.01 * inside + kTolerance;
  Bnd_Box near;
  BRepBndLib::Add(at, near);
  if (near.IsVoid()) {
    return found;
  }
  near.Enlarge(reach);
  int kept = 0;
  bool located = false;
  for (int f = 0; f < body.face_count(); ++f) {
    throw_if_cancelled();
    if (removed.count(f) > 0) {
      continue;
    }
    ++kept;
    if (detail::primary_name(body, f).empty()) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::Add(body.face(f), box);
    if (box.IsVoid() || box.IsOut(near)) {
      continue;
    }
    BRepExtrema_DistShapeShape distance(at, body.face(f));
    if (!distance.IsDone() || distance.NbSolution() < 1 || distance.Value() > reach) {
      continue;
    }
    found.push_back(f);
    if (point != nullptr && !located) {
      *point = distance.PointOnShape1(1);
      located = true;
    }
  }
  if (static_cast<int>(found.size()) >= kept) {
    found.clear();
  }
  return found;
}

// (mitcad#5367) Where the checker's finding on a wall lies, for
// faces_offset_to: the sub-shape it found (a wire's face, as a wire's
// status is about its face), or for a shell or solid the face that caused
// it, else the shell's free edges (where the wall does not close up); null
// where none of these is found.
TopoDS_Shape broken_place(const detail::CheckFinding& finding) {
  if (finding.shape.IsNull()) {
    return {};
  }
  const TopAbs_ShapeEnum type = finding.shape.ShapeType();
  if (type == TopAbs_WIRE) {
    return finding.context.IsNull() ? finding.shape : finding.context;
  }
  if (type != TopAbs_SHELL && type != TopAbs_SOLID) {
    return finding.shape;
  }
  if (!finding.cause_shape.IsNull()) {
    return finding.cause_shape;
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_edge;
  TopExp::MapShapesAndAncestors(finding.shape, TopAbs_EDGE, TopAbs_FACE, faces_of_edge);
  BRep_Builder builder;
  TopoDS_Compound free_edges;
  builder.MakeCompound(free_edges);
  bool any = false;
  for (int i = 1; i <= faces_of_edge.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces_of_edge.FindKey(i));
    if (faces_of_edge(i).Extent() == 1 && !BRep_Tool::Degenerated(edge)) {
      builder.Add(free_edges, edge);
      any = true;
    }
  }
  return any ? TopoDS_Shape(free_edges) : TopoDS_Shape();
}

// (mitcad#5367) Why a shell's inside wall built inside `body` by `inside`
// is invalid, where shell_invalid_cause cannot tell: the checker's finding
// placed on the wall, and the kept faces whose offsets meet there painted
// (faces_offset_to), so that a refusal of the Rounded wall the kernel built
// broken shows where (the reporter's body of a plate, a loft and a ball
// joined, its 1 mm Rounded wall refused with no place).
detail::InvalidCause wall_invalid_cause(const Shape& body, const std::set<int>& removed, double inside,
                                        const detail::CheckFinding& finding) {
  detail::InvalidCause cause = shell_invalid_cause(finding);
  if (!cause.words.empty() || !cause.places.empty()) {
    return cause;
  }
  const TopoDS_Shape at = broken_place(finding);
  if (at.IsNull()) {
    return cause;
  }
  gp_Pnt point;
  const std::vector<int> faces = faces_offset_to(body, removed, inside, at, &point);
  if (faces.empty()) {
    return cause;
  }
  std::string names;
  for (const int f : faces) {
    const std::string name = detail::primary_name(body, f);
    cause.places.push_back(face_place(name));
    names += (names.empty() ? "" : ", ") + name;
  }
  cause.places.push_back(point_place(point));
  cause.words = faces.size() == 1 ? "the geometry kernel built the wall of the painted face broken"
                                  : "the geometry kernel built the wall broken where the walls of the painted faces "
                                    "meet";
  cause.detail = "the broken place lies within the wall of " + names;
  return cause;
}

// check_result of a shell's inside wall built inside `body` by `inside`
// (`removed` open), an invalid wall placed as wall_invalid_cause says.
void check_wall(const ShapePtr& wall, const Shape& body, const std::set<int>& removed, double inside) {
  if (const std::optional<detail::CheckFinding> finding = detail::check_finding(wall->occt())) {
    throw std::runtime_error(
        detail::invalid_error("the shell", *finding, [&](const detail::CheckFinding& found) {
          const detail::InvalidCause cause = wall_invalid_cause(body, removed, inside, found);
          // (mitcad#7287) What the checker found and where, which the
          // failure's words leave out.
          detail::shell_trace("the wall is not valid:" + found.text + (cause.detail.empty() ? "" : "; ") +
                              cause.detail);
          return cause;
        }));
  }
  require_volume(wall, "the shell");
}

// check_result of a shell, whose refusal says so where the kernel raises an
// error in the check itself (mitcad#6268).
void check_shell(const ShapePtr& shape) {
  detail::check_built_wall(detail::kSolidUnchecked, [&] { check_result(shape, "the shell"); });
}

// Proof of a bad inside wall takes precedence over diagnoses that are
// inferred from the shape after both construction methods have failed.
struct WallCrossing : std::runtime_error {
  using std::runtime_error::runtime_error;
};

// (mitcad#6761) Refuses a shell's built wall whose faces cross each other, and
// notes on it the faces that cannot be drawn: both pass the checker of
// check_shell, which looks at each face alone. A check that did not finish is
// noted too (mitcad#7333): the wall may cross where it had not looked. Each
// note once: a wall inside and outside is looked at again when it is whole.
// `thickness` is the thickest wall of the shell.
//
// (A wall with a face that cannot be drawn is a valid solid and stays the
// shell's: the cavity is not tried in its place. It gave the reporter's body
// no better wall at 1, 2 or 3 mm and took 34 to 77 s of its shell's 50 to 92,
// and with it the shell of a lofted bottle took 207 s instead of 6.)
void check_faces_apart(const std::string& feature, const Shape& body, Shape& wall, double thickness) {
  const detail::WallFaults faults = detail::wall_faults(feature, body, wall, thickness);
  if (!faults.crossing.empty()) {
    throw WallCrossing(faults.crossing);
  }
  const std::vector<std::string>& notes = wall.notes();
  if (faults.unfinished && std::find(notes.begin(), notes.end(), detail::kWallUnchecked) == notes.end()) {
    wall.add_note(detail::kWallUnchecked);
  }
  if (faults.undrawn.empty()) {
    return;
  }
  detail::shell_trace("the wall is kept, with faces that cannot be drawn");
  if (std::none_of(notes.begin(), notes.end(), [](const std::string& note) {
        return note == detail::kWallFaceUndrawn || note == detail::kWallFacesUndrawn;
      })) {
    wall.add_note(faults.undrawn, faults.undrawn_places);
  }
}

// Whether an error's text paints a face or an edge (placed_error's places).
bool places_faces_or_edges(const std::string& text) {
  const std::size_t at = text.find(kPlacedTail);
  if (at == std::string::npos) {
    return false;
  }
  return text.find("{\"kind\":\"face\"", at) != std::string::npos ||
         text.find("{\"kind\":\"edge\"", at) != std::string::npos;
}

// (mitcad#6268) The refusal of a shell whose kernel offset failed (`failure`)
// and whose cavity built a wall that the kernel could not check
// (`unchecked`, detail::CavityStop): it names that check, the offset's
// failure in the detail. Where that failure paints faces or edges, which the
// person can change, it stands with the check in its detail.
[[noreturn]] void refuse_unchecked_cavity(const char* unchecked, const std::string& failure) {
  if (places_faces_or_edges(failure)) {
    throw std::runtime_error(
        with_detail(failure, std::string("; without the geometry kernel's own wall: ") + unchecked));
  }
  throw detail::WallUnchecked(placed_error(
      unchecked, std::string(unchecked) + "; the geometry kernel's own wall failed before: " + error_message(failure)));
}

// Whether an error's message is one of the geometry kernel's wall failing
// (offset_failure's words, the wall built invalid, shell_refusal's words
// without a place), not one of the shell's own refusals or out of memory.
bool kernel_wall_failure(const std::string& message) {
  static const char* const kernel[] = {
      "the shell produced an invalid shape",
      "shell failed; the geometry kernel cannot join the offsets of the faces into the inside of the wall",
      "shell failed; the offset faces",
      "shell failed; the thickness may be too large for the body",
  };
  for (const char* said : kernel) {
    if (message.rfind(said, 0) == 0) {
      return true;
    }
  }
  return false;
}

// Whether an error's message is that the kernel's wall came out closed over a
// removed face's opening (detail::closed_opening_error).
bool closed_over_opening(const std::string& message) {
  return message.rfind(detail::kClosedOverOpening, 0) == 0;
}

// (mitcad#5367) Why an inside wall with Rounded joins of `inside` failed
// (`failure`, an error that paints no face or edge) where no face vanishes
// in the wall (vanishing_faces_refusal) but the cavity's inward offset of
// the same thickness came out broken (detail::CavityStop::invalid_offset):
// the checker's finding on it placed (broken_place), and the kept faces
// whose offsets reach that place painted with it (faces_offset_to), the
// failure and the finding in the detail. Empty where the cavity kept no
// broken offset, or its finding cannot be placed. (The reporter's body at
// 1 mm: the kernel's wall "does not close up", the cavity's closed offset
// built but invalid, no face narrower or tighter than the wall.)
std::string broken_offset_refusal(const Shape& body, const std::set<int>& removed, double inside,
                                  const std::string& failure) {
  const TopoDS_Shape offset = detail::cavity_stop().invalid_offset;
  if (offset.IsNull()) {
    detail::shell_trace("the cavity kept no broken inward offset to place");
    return {};
  }
  const std::optional<detail::CheckFinding> finding = detail::check_finding(offset);
  if (!finding) {
    detail::shell_trace("the cavity's broken inward offset: the checker finds nothing to place");
    return {};
  }
  gp_Pnt point;
  const std::vector<int> faces = faces_offset_to(body, removed, inside, broken_place(*finding), &point);
  std::vector<ErrorPlace> places;
  std::string names;
  for (const int f : faces) {
    const std::string name = detail::primary_name(body, f);
    if (name.empty()) {
      continue;
    }
    places.push_back(face_place(name));
    names += (names.empty() ? "" : ", ") + name;
  }
  detail::shell_trace("the cavity's broken inward offset" + finding->text + ": within the wall of " +
                      (names.empty() ? std::string("no face or every face") : names));
  if (places.empty()) {
    return {};
  }
  places.push_back(point_place(point));
  const std::string words =
      places.size() == 2
          ? "shell failed; the geometry kernel cannot close up the inside of the wall at the painted place: the "
            "offset of the painted face comes out broken there"
          : "shell failed; the geometry kernel cannot close up the inside of the wall at the painted place: the "
            "offsets of the painted faces come out broken where they meet";
  return placed_error(words,
                      words + " (the broken place lies within the wall of " + names +
                          "); the geometry kernel's failure: " + error_message(failure),
                      places);
}

// (mitcad#5367) Why an inside wall with Rounded joins of `inside` failed
// (`failure`, an error that paints no face or edge) where no narrow face
// meets an inside edge (narrow_faces_refusal) but kept faces vanish in the
// wall (detail::vanishing_in_wall: narrower than the wall, or a convex
// rounding tighter than it): those faces painted, the failure in the
// detail. The kernel's offset keeps every face and cannot drop one whose
// offset vanishes, so its offsets do not close up there. Where there are
// none, the place where the cavity's offset came out broken
// (broken_offset_refusal); empty where neither is found.
std::string vanishing_faces_refusal(const Shape& body, const std::set<int>& removed, double inside,
                                    const std::string& failure) {
  const std::vector<int> faces = detail::vanishing_in_wall(body, removed, inside);
  std::vector<ErrorPlace> places;
  std::string names;
  for (const int f : faces) {
    const std::string name = detail::primary_name(body, f);
    if (name.empty()) {
      continue;
    }
    places.push_back(face_place(name));
    names += (names.empty() ? "" : ", ") + name;
  }
  detail::shell_trace("the faces that vanish in a wall of " + std::to_string(inside) + ": " +
                      (names.empty() ? std::string("none") : names));
  if (places.empty()) {
    return broken_offset_refusal(body, removed, inside, failure);
  }
  const std::string words =
      "shell failed; the geometry kernel cannot close up the inside of the wall at the painted faces: each is "
      "narrower than the wall or curves more tightly than it, so its offset vanishes in the wall; a thinner wall, "
      "or those faces made wider or less tightly curved, builds it";
  return placed_error(words,
                      words + " (vanishing in the wall: " + names + "); the geometry kernel's failure: " +
                          error_message(failure),
                      places);
}

// (mitcad#5367) Why an inside wall with Rounded joins of `inside` failed
// (`failure`, an error that paints no face or edge: the kernel's wall built
// invalid without a place, its offset raising a text of its own, or not
// closing up) where kept faces narrower than the wall meet another kept
// face along a concave edge (detail::narrow_beside_concave_edges): those
// faces painted, the failure in the detail. Their offsets vanish in the
// wall's rounding there, which the kernel cannot drop. Where there are none,
// the faces that vanish in the wall elsewhere (vanishing_faces_refusal);
// empty where neither are. (The reporter's body of a plate, a loft, a ball and a cylinder
// joined, whose 2 mm Rounded wall was refused "the geometry kernel cannot
// join the offsets of the faces into the inside of the wall" with nothing
// painted, while a strip of the ball's side and the plate's sides beside
// the loft's foot are narrower than the wall.)
std::string narrow_faces_refusal(const Shape& body, const std::set<int>& removed, double inside,
                                 const std::string& failure) {
  const std::vector<int> faces = detail::narrow_beside_concave_edges(body, removed, inside);
  if (faces.empty()) {
    detail::shell_trace("the failure painted no face; no face narrower than the wall meets an inside edge");
    return vanishing_faces_refusal(body, removed, inside, failure);
  }
  std::vector<ErrorPlace> places;
  std::string names;
  for (const int f : faces) {
    const std::string name = detail::primary_name(body, f);
    if (name.empty()) {
      continue;
    }
    places.push_back(face_place(name));
    names += (names.empty() ? "" : ", ") + name;
  }
  if (places.empty()) {
    return {};
  }
  const std::string words =
      "shell failed; with Rounded joins the geometry kernel cannot build the wall beside the painted faces: they "
      "are narrower than the wall where they meet an inside edge, so the wall's rounding there reaches past them "
      "and they vanish in it (such narrow strips are often left where joined bodies do not quite line up)";
  return placed_error(words,
                      words + " (narrower than the wall: " + names + "); the geometry kernel's failure: " +
                          error_message(failure),
                      places);
}

// (mitcad#6761) The named edges between two kept faces (not `removed`) that
// meet at an angle whose size fades towards an end of the edge: at least
// about five degrees somewhere along it, at that end no more than a fifth of
// the largest. (fading_creases asks for a join smooth to 1e-4 there, which
// the boundary surfaces of a stitched body meet only to about a degree.)
std::vector<int> nearly_fading_creases(const Shape& body, const std::set<int>& removed) {
  constexpr double kCrease = 0.09; // radians
  constexpr double kFaded = 0.2;
  std::vector<int> creases;
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> faces = body.edge_faces(e);
    if (body.edge_name(e).empty() || faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1] ||
        removed.count(faces[0]) > 0 || removed.count(faces[1]) > 0) {
      continue;
    }
    const TopoDS_Edge& edge = body.edge(e);
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    // (At parts of the edge from its start to its end.)
    std::array<double, 5> angles{};
    bool measured = true;
    for (std::size_t k = 0; k < angles.size() && measured; ++k) {
      const std::optional<double> angle =
          detail::normal_angle_near(edge, body.face(faces[0]), body.face(faces[1]), 0.25 * static_cast<double>(k));
      measured = angle.has_value();
      angles[k] = angle.value_or(0.0);
    }
    const double largest = *std::max_element(angles.begin(), angles.end());
    if (measured && largest >= kCrease && std::min(angles.front(), angles.back()) <= kFaded * largest) {
      creases.push_back(e);
    }
  }
  return creases;
}

// Whether a wall's failure (`failure`) is that the kernel's offset faces "do
// not close up", with no face or edge painted.
bool open_offset_unplaced(const std::string& failure) {
  return error_message(failure).rfind("shell failed; the offset faces", 0) == 0 && !places_faces_or_edges(failure);
}

// (mitcad#6761) Why an inside wall failed so (open_offset_unplaced), where
// nothing else says why: the edges whose crease fades out
// (nearly_fading_creases), painted, which is said as likely, not as proved;
// empty where there are none. The kernel's offset fails there with either
// join. (The reporter's body: between each plate's half-round top and the
// shoulder above it the crease goes from some 39 degrees to nothing where the
// corner's blend begins.)
std::string fading_creases_refusal(const Shape& body, const std::set<int>& removed, const std::string& failure) {
  std::vector<ErrorPlace> places;
  std::string names;
  for (const int e : nearly_fading_creases(body, removed)) {
    places.push_back(edge_place(body.edge_name(e)));
    names += (names.empty() ? "" : ", ") + body.edge_name(e);
  }
  detail::shell_trace("the edges whose crease fades out: " + (names.empty() ? std::string("none") : names));
  if (places.empty()) {
    return {};
  }
  const std::string words = detail::kCreaseFadesOut;
  return placed_error(words,
                      words + " (" + names + "); the geometry kernel's failure: " + error_message(failure), places);
}

// (mitcad#6761) Why an inside wall with sharp corners of `inside` failed so,
// where neither a corner nor an edge that turns back says why
// (unmet_corner_error, turned_edge_error): the faces that vanish in the wall
// or the place where the cavity's offset came out broken
// (vanishing_faces_refusal), else fading_creases_refusal.
std::string open_offset_refusal(const Shape& body, const std::set<int>& removed, double inside,
                                const std::string& failure) {
  const std::string vanishing = vanishing_faces_refusal(body, removed, inside, failure);
  return vanishing.empty() ? fading_creases_refusal(body, removed, failure) : vanishing;
}

void require_volume(const ShapePtr& shape, const char* operation) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape->occt(), props);
  // Measured again with its faces split where the first measure says empty
  // (mitcad#2271, split_volume).
  if (!(props.Mass() > kTolerance) && !(split_volume(shape->occt()) > kTolerance)) {
    throw std::runtime_error(std::string(operation) + " produced an empty body");
  }
}

std::set<int> as_set(const std::vector<int>& faces) { return {faces.begin(), faces.end()}; }

// The shell `primary` builds, or where the geometry kernel fails on it, the
// body less a cavity (shell_cavity.hpp, mitcad#1233): `fallback`, null
// when that cannot be built either (then the kernel's failure stands, in
// `refused`'s words where the kernel gave none, mitcad#2140, or raised a
// failure of its own whose text says nothing to a person, mitcad#2968:
// `refused` is given that text, empty where there was none). `noted`, where
// given, is told the failure that stands should the cavity not be built,
// before the cavity runs (mitcad#7098).
template <class Primary, class Fallback, class Refused>
ShapePtr or_by_cavity(Primary&& primary, Fallback&& fallback, Refused&& refused, const NotedFailure& noted = {}) {
  std::exception_ptr failure;
  try {
    return primary();
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const std::runtime_error& error) {
    detail::shell_trace(std::string("the kernel's offset failed: ") + error.what());
    failure = std::current_exception();
  } catch (const Standard_Failure& error) {
    detail::shell_trace(std::string("the kernel's offset raised ") + typeid(error).name() + ": " +
                        error.what());
    failure = std::current_exception();
  }
  if (noted) {
    // (The kernel's own text, empty where it gave none; none where the
    // failure is in words already.)
    std::optional<std::string> raised;
    std::string standing;
    try {
      std::rethrow_exception(failure);
    } catch (const Standard_Failure& error) {
      raised = error.what();
    } catch (const std::exception& error) {
      standing = error.what();
    }
    if (said_nothing(failure)) {
      raised = std::string();
    }
    try {
      noted(raised ? refused(*raised) : standing);
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const Standard_Failure& error) {
      detail::shell_trace(std::string("the failure so far was not put in words: ") + error.what());
    }
  }
  // The geometry kernel failing or crashing inside the cavity (an exception
  // of its own, mitcad#2968: a map lookup that found nothing) means the
  // cavity cannot be built: the kernel's first failure stands. The cavity's
  // own refusals (the wall fits under no face) go on as they are.
  ShapePtr result;
  try {
    result = crash_as_failure(fallback);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& error) {
    detail::shell_trace(std::string("the cavity raised ") + typeid(error).name() + ": " + error.what());
  } catch (const std::runtime_error& error) {
    if (std::string(error.what()) != kOffsetCrashed) {
      throw;
    }
    detail::shell_trace("the cavity crashed");
  }
  if (!result) {
    detail::shell_trace("the cavity built nothing; the kernel's failure stands");
    if (said_nothing(failure)) {
      throw std::runtime_error(refused(std::string()));
    }
    // A failure the kernel raised with a text of its own (a map lookup that
    // found nothing, curves it could not join, in its own words), not one
    // of MitCad's errors.
    try {
      std::rethrow_exception(failure);
    } catch (const Standard_Failure& error) {
      throw std::runtime_error(refused(std::string(error.what())));
    } catch (...) {
    }
    std::rethrow_exception(failure);
  }
  return result;
}

// The body with its faces on one plane made one face where they meet (both
// kept, or both removed), the edges cut where those faces met made whole,
// each merged face named with the names of the faces it comes from; null
// where no two such faces meet, or they cannot be merged (mitcad#4422).
// `removed` becomes the merged faces of the removed ones.
//
// A blind hole whose floor lies on a Split Body's plane leaves the body
// below it with its top on two faces: the plane's section and the hole's
// floor. Where the hole breaks through the side by a slit, the floor's rim
// meets the side at a knife-edge angle (about 7 degrees), and with the two
// faces the geometry kernel's inward offset failed (the offset faces did
// not close up) for a plain slab, both the shell's and the cavity's.
ShapePtr coplanar_faces_merged(const Shape& body, std::set<int>& removed) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_edge;
  TopExp::MapShapesAndAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of_edge);
  // (Within the body's own tolerance, as the merge past the edge does.)
  double tolerance = Precision::Confusion();
  for (const TopAbs_ShapeEnum kind : {TopAbs_VERTEX, TopAbs_EDGE}) {
    for (TopExp_Explorer it(body.occt(), kind); it.More(); it.Next()) {
      tolerance = std::max(tolerance, kind == TopAbs_VERTEX ? BRep_Tool::Tolerance(TopoDS::Vertex(it.Current()))
                                                            : BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
    }
  }
  ShapeUpgrade_UnifySameDomain unify(body.occt(), true, true, true);
  unify.SetLinearTolerance(tolerance);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> joined_ends;
  for (int e = 1; e <= faces_of_edge.Extent(); ++e) {
    const NCollection_List<TopoDS_Shape>& faces = faces_of_edge(e);
    bool join = false;
    if (faces.Extent() == 2 && !faces.First().IsSame(faces.Last())) {
      const int a = body.face_index(faces.First());
      const int b = body.face_index(faces.Last());
      const std::optional<gp_Pln> pa = detail::face_plane(TopoDS::Face(faces.First()));
      const std::optional<gp_Pln> pb = detail::face_plane(TopoDS::Face(faces.Last()));
      join = a >= 0 && b >= 0 && (removed.count(a) > 0) == (removed.count(b) > 0) && pa && pb &&
             pa->Axis().Direction().IsParallel(pb->Axis().Direction(), 1.0e-9) &&
             pa->Distance(pb->Location()) <= tolerance;
    }
    if (join) {
      for (TopExp_Explorer v(faces_of_edge.FindKey(e), TopAbs_VERTEX); v.More(); v.Next()) {
        joined_ends.Add(v.Current());
      }
    } else {
      unify.KeepShape(faces_of_edge.FindKey(e));
    }
  }
  if (joined_ends.IsEmpty()) {
    return nullptr;
  }
  // Only the edges that meet where the merged faces met are made whole.
  for (TopExp_Explorer v(body.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    if (!joined_ends.Contains(v.Current())) {
      unify.KeepShape(v.Current());
    }
  }
  unify.Build();
  if (unify.Shape().IsNull() || !detail::is_valid(unify.Shape())) {
    return nullptr;
  }
  const occ::handle<BRepTools_History> history = unify.History();
  ShapeMap merged_faces;
  TopExp::MapShapes(unify.Shape(), TopAbs_FACE, merged_faces);
  std::vector<NameList> names(static_cast<std::size_t>(merged_faces.Extent()));
  std::vector<bool> opened(static_cast<std::size_t>(merged_faces.Extent()), false);
  for (int f = 0; f < body.face_count(); ++f) {
    if (history->IsRemoved(body.face(f))) {
      continue;
    }
    std::vector<TopoDS_Shape> images;
    const NCollection_List<TopoDS_Shape>& modified = history->Modified(body.face(f));
    if (modified.IsEmpty()) {
      images.push_back(body.face(f));
    } else {
      images.insert(images.end(), modified.begin(), modified.end());
    }
    for (const TopoDS_Shape& image : images) {
      const int at = merged_faces.FindIndex(image);
      if (at == 0) {
        continue;
      }
      const std::size_t m = static_cast<std::size_t>(at - 1);
      for (const std::string& name : body.face_names(f)) {
        if (std::find(names[m].begin(), names[m].end(), name) == names[m].end()) {
          names[m].push_back(name);
        }
      }
      opened[m] = opened[m] || removed.count(f) > 0;
    }
  }
  std::vector<Shape::NamedFace> named;
  for (int m = 1; m <= merged_faces.Extent(); ++m) {
    if (!names[static_cast<std::size_t>(m - 1)].empty()) {
      named.push_back({merged_faces(m), names[static_cast<std::size_t>(m - 1)]});
    }
  }
  ShapePtr merged = std::make_shared<Shape>(unify.Shape(), named);
  std::set<int> merged_removed;
  for (int m = 1; m <= merged_faces.Extent(); ++m) {
    if (opened[static_cast<std::size_t>(m - 1)]) {
      const int at = merged->face_index(merged_faces(m));
      if (at < 0) {
        return nullptr;
      }
      merged_removed.insert(at);
    }
  }
  if (merged_removed.size() > removed.size() || (merged_removed.empty() && !removed.empty()) ||
      merged->face_count() >= body.face_count()) {
    return nullptr;
  }
  removed = std::move(merged_removed);
  return merged;
}

// The shell's steps timed with MITCAD_SHELL_TRACE (shell_cavity.hpp).
using detail::traced;
using detail::TracedStep;

// (mitcad#5367) The kernel's Rounded wall of the body with its edges that
// turn from convex to concave along them split where they turn
// (detail::split_changing_edges). The kernel's offset gives an edge one kind
// for all of its length, a tube or the offsets' intersection; along the foot
// and the rim of a loft of one face from a rounded rectangle to a circle,
// standing on a plate with a tube on its circle, each is right for a part of
// the edge only, and the offset does not close up. The split body is the
// same body, and its wall the same wall; the pieces are joined again on the
// wall's outside. With no face removed, the body less its inward offset.
// Checked as the first wall is; null where the body has no such edge, or
// the kernel's wall of the split body fails too.
ShapePtr wall_with_changing_edges_split(const std::string& feature, const Shape& body, const std::set<int>& removed,
                                        double inside) {
  if (!(inside > 0.0)) {
    return nullptr;
  }
  try {
    std::string why;
    const detail::ChangingEdges split = detail::split_changing_edges(body, removed, &why);
    if (!split.shape) {
      if (!why.empty()) {
        detail::shell_trace("the edges that turn from convex to concave could not be split: " + why);
      }
      return nullptr;
    }
    detail::shell_trace("the kernel's wall again with the edges that turn from convex to concave split at " +
                        std::to_string(split.points.size()) + " points");
    ShapePtr wall = crash_as_failure([&]() -> ShapePtr {
      if (!removed.empty()) {
        return detail::changing_edges_joined(
            thick_solid(feature, *split.shape, split.removed, -inside, GeomAbs_Arc), split.points);
      }
      const ShapePtr inner = offset_body(feature, *split.shape, -inside, GeomAbs_Arc, true);
      const std::string crossing = detail::offset_crossing_error(feature, *inner);
      if (!crossing.empty()) {
        throw std::runtime_error(crossing);
      }
      if (detail::offset_meets_body(body.occt(), inner->occt())) {
        throw std::runtime_error("the inside of the wall would run through the body's faces");
      }
      return hollow(body, *inner);
    });
    if (!removed.empty()) {
      const std::string crossing = detail::open_wall_crossing_error(body, removed, inside, wall->occt());
      if (!crossing.empty()) {
        throw std::runtime_error(crossing);
      }
    }
    check_result(wall, "the shell");
    detail::note_missing_walls(feature, body, removed, inside, *wall);
    detail::shell_trace("the kernel's wall with those edges split built");
    return wall;
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& error) {
    detail::shell_trace(std::string("the kernel's wall with those edges split raised: ") + error.what());
  } catch (const std::exception& error) {
    detail::shell_trace(std::string("the kernel's wall with those edges split failed: ") + error.what());
  }
  return nullptr;
}

// (mitcad#5367) The kernel's wall of the body with its parts narrower than
// the wall beside a concave edge left solid (detail::without_narrow_parts:
// the step a plate leaves round the foot of a loft standing on it, 1.5 wide
// under a 2 mm wall, with the plate's sides beside it). The kernel's wall of
// the whole body comes out closed over the plate's open bottom (the step's
// offset lies past it), and the cavity's offset fails with and without the
// part. The body without the part (the loft's side extended down over it
// to the plate's bottom) has no face nearer the opening than the wall: its
// wall is the kernel's, and the part, solid, is joined to it and kept within
// the body, as the user guide says of parts no thicker than the wall. Null
// where there is no such part, or the kernel's wall of the rest fails too.
// (mitcad#6070) That the body without the parts is the body less the parts
// alone is measured once the wall stands: a wall that fails needs no measure.
ShapePtr wall_with_narrow_parts_solid(const std::string& feature, const Shape& body, const std::set<int>& removed,
                                      double inside, GeomAbs_JoinType join) {
  if (removed.empty() || !(inside > 0.0)) {
    return nullptr;
  }
  const detail::NarrowParts narrow = traced("the parts narrower than the wall taken away at once", [&] {
    return detail::without_narrow_parts(body, removed, inside, false);
  });
  if (!narrow.shape) {
    return nullptr;
  }
  std::string names;
  for (const int f : narrow.parts) {
    names += (names.empty() ? "" : ", ") + detail::primary_name(body, f);
  }
  detail::shell_trace("the kernel's wall again with the parts narrower than the wall beside a concave edge left "
                      "solid: [" +
                      names + "]");
  try {
    const ShapePtr wall = traced("the kernel's wall without those parts", [&] {
      const ShapePtr built = crash_as_failure([&] {
        return thick_solid(feature, *narrow.shape, narrow.removed, -inside, join);
      });
      check_result(built, "the shell");
      return built;
    });
    // The parts, solid: the body less the rest.
    BRepAlgoAPI_Cut cut;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(body.occt());
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(narrow.shape->occt());
    cut.SetArguments(arguments);
    cut.SetTools(tools);
    cut.SetNonDestructive(true);
    detail::build(cut);
    if (!cut.IsDone() || cut.HasErrors()) {
      detail::shell_trace("the parts narrower than the wall could not be cut from the body");
      return nullptr;
    }
    detail::FaceNamer part_names(cut.Shape());
    part_names.carry(cut, body);
    const ShapePtr parts = part_names.shape();
    const ShapePtr result = joined_within_body(body, removed, {wall, parts}, -inside, kWallsApart);
    check_result(result, "the shell");
    if (!traced("whether those parts alone were taken away",
                [&] { return detail::narrow_parts_gone(body, narrow); })) {
      return nullptr;
    }
    detail::shell_trace("the kernel's wall with those parts left solid built");
    return result;
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& error) {
    detail::shell_trace(std::string("the kernel's wall with those parts left solid raised: ") + error.what());
  } catch (const std::exception& error) {
    detail::shell_trace(std::string("the kernel's wall with those parts left solid failed: ") + error.what());
  }
  return nullptr;
}

// The body a cavity works on (cavity_shell): a copy of the shell's `input`
// with its surfaces' end slivers cut and its faces split at their creases,
// and the same with its faces on one plane made one (null: none are), made
// where the cavity comes to it. `untouched` is the copy made again for the
// cavity's last way (wall_with_narrow_parts_solid), which no offset ran on.
struct CavityBody {
  const Shape* input = nullptr;
  std::set<int> input_removed;
  ShapePtr body;
  std::set<int> removed;
  bool merge_tried = false;
  ShapePtr merged;
  std::set<int> merged_removed;
  ShapePtr untouched;
  std::set<int> untouched_removed;
};

// The copy of the shell's `input` a cavity works on (CavityBody); `removed`
// becomes the removed faces' numbers in it.
ShapePtr cavity_copy(const Shape& input, std::set<int>& removed) {
  // OCCT's offset widens the tolerances of its input's sub-shapes.
  const ShapePtr copy = detail::working_copy(input);
  cut_end_slivers(copy->occt());
  const ShapePtr split = split_at_creases(*copy, removed);
  return split ? split : copy;
}

// A face's surface moved along its normals, as moved_corner uses it.
struct MovedSurface {
  occ::handle<Geom_Surface> surface;
  TopLoc_Location location;
  bool reversed = false;
  bool operator==(const MovedSurface& other) const {
    return surface == other.surface && location == other.location && reversed == other.reversed;
  }
};

// (mitcad#6070) What one shell has worked out that its later steps ask for
// again, kept in this thread while the shell is built:
//   - the body its cavity worked on, for the cavity that says whether the
//     Rounded shell type builds the wall a Sharp one failed on (a cavity that
//     built nothing and in which no offset crashed), and with it what
//     detail::CavityMemory holds of that body;
//   - the points where the moved surfaces of the faces round a vertex or
//     along an edge meet, or how far apart they stay (moved_corner): the
//     cavity's steps and the refusal's words ask for the same ones up to
//     four times, and a copy of the body has the same surfaces.
// The corners are exactly what would be worked out again. The body and what
// was taken from it serve only the question about Rounded, never the wall
// asked for: its tolerances are those the Sharp offsets left it with, as each
// of a cavity's own offsets leaves it to the next.
class ShellMemory {
public:
  struct Corner {
    std::vector<MovedSurface> surfaces;
    std::optional<std::pair<gp_Pnt, double>> met;
  };

  ShellMemory() : m_outer(now) { now = this; }
  ~ShellMemory() {
    now = m_outer;
    try {
      if (cavities.removals() > 0 || corners_followed > 0) {
        detail::shell_trace("kept in this shell: " + std::to_string(cavities.removals()) + " bodies without faces (" +
                            std::to_string(cavities.known_removals()) + " asked for again), " +
                            std::to_string(corners_followed) + " moved corners (" + std::to_string(corners_known) +
                            " asked for again)");
      }
    } catch (...) {
      // A trace line never ends the shell.
    }
  }
  ShellMemory(const ShellMemory&) = delete;
  ShellMemory& operator=(const ShellMemory&) = delete;

  static thread_local ShellMemory* now;

  detail::CavityMemory cavities;
  std::optional<CavityBody> cavity_body;
  // By the point they start from and the wall.
  std::map<std::array<double, 4>, std::vector<Corner>> corners;
  int corners_followed = 0;
  int corners_known = 0;

private:
  ShellMemory* m_outer;
};

thread_local ShellMemory* ShellMemory::now = nullptr;

// The body hollowed inside by the cavity: `outer` the shape it is cut out
// of (null: the body); null when it cannot be built. With `rebuilt_only`
// (mitcad#5337), only the cavity's ways that rebuild the body's edges
// (detail::shell_by_cavity).
ShapePtr cavity_shell(const std::string& feature, const Shape& input, const std::set<int>& removed_faces,
                      double inside, GeomAbs_JoinType join, const Shape* outer, bool rebuilt_only = false) {
  // (mitcad#4550) What stops this cavity, for the shell's refusal.
  detail::clear_cavity_stop();
  // Tests can refuse the whole shell or just the cavity recovery.
  if (detail::refusal_asked("shell") || detail::refusal_asked("shell cavity")) {
    return nullptr;
  }
  if (detail::refusal_asked(kCavityHangs)) {
    for (int i = 0; i < 12000 && !cancel_requested(); ++i) {
      std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
    throw_if_cancelled();
    return nullptr;
  }
  // (mitcad#6070) The body the shell's cavity before this one worked on,
  // taken out of the memory while this one runs.
  ShellMemory* const memory = ShellMemory::now;
  CavityBody on;
  if (memory != nullptr && memory->cavity_body && memory->cavity_body->input == &input &&
      memory->cavity_body->input_removed == removed_faces) {
    on = std::move(*memory->cavity_body);
    detail::shell_trace("cavity: on the body of this shell's cavity before");
  } else {
    on.input = &input;
    on.input_removed = removed_faces;
    on.removed = removed_faces;
    on.body = cavity_copy(input, on.removed);
  }
  if (memory != nullptr) {
    memory->cavity_body.reset();
    memory->cavities.next_cavity();
  }
  const Shape& body = *on.body;
  const std::set<int>& removed = on.removed;
  detail::shell_dump("cavity-input", body.occt());
  ShapePtr result;
  bool looked_at = false; // check_faces_apart done on the result
  if (join == GeomAbs_Arc && !rebuilt_only && outer == nullptr) {
    // (mitcad#5367) First the kernel's wall of the body with the edges that
    // turn from convex to concave split: the kernel's wall as it was asked
    // for, each piece of an edge with the kind it has. The cavity's own
    // offset takes such an edge as one kind too, and its other ways ran past
    // the shell's time limit on a reported body (2 mm).
    result = wall_with_changing_edges_split(feature, body, removed, inside);
    if (result) {
      // (mitcad#6761) Its faces are looked at here, so that the cavity's other
      // ways are still tried where they cross.
      try {
        check_faces_apart(feature, input, *result, inside);
        looked_at = true;
      } catch (const WallCrossing& crossing) {
        detail::shell_trace(std::string("the kernel's wall with those edges split was refused: ") + crossing.what());
        result = nullptr;
      }
    }
  }
  if (!result) {
    result = detail::shell_by_cavity(feature, body, removed, inside, join, outer ? *outer : body, rebuilt_only);
  }
  if (!result) {
    // (mitcad#4422) The body's faces on one plane made one where they meet:
    // the same body, on which the inward offset no longer meets the
    // knife-edge corners where they met (coplanar_faces_merged). The body
    // as it is stays the first, so that a cavity it builds keeps its faces.
    if (!on.merge_tried) {
      on.merged_removed = removed;
      on.merged = traced("the body's faces on one plane made one",
                         [&] { return coplanar_faces_merged(body, on.merged_removed); });
      on.merge_tried = true;
    }
    if (on.merged) {
      const Shape& merged = *on.merged;
      detail::shell_trace("cavity: the body's faces on one plane made one: " + std::to_string(merged.face_count()) +
                          " faces of " + std::to_string(body.face_count()));
      detail::shell_dump("cavity-input-merged", merged.occt());
      result = detail::shell_by_cavity(feature, merged, on.merged_removed, inside, join, outer ? *outer : merged,
                                       rebuilt_only);
    }
  }
  if (!result && !rebuilt_only && outer == nullptr) {
    // (mitcad#5367) Last, after every way of the cavity, so that a body any
    // of them builds keeps its walls as they were.
    // (mitcad#6070) From the body as it came to the cavity: the cavity's own
    // offsets have widened the tolerances of theirs, and what is asked for
    // here is the kernel's wall of the body as it is. Kept with the cavity's
    // body for the question whether Rounded builds the wall, whose cavity
    // takes the same parts away from it (CavityMemory).
    if (!on.untouched) {
      on.untouched_removed = removed_faces;
      on.untouched = cavity_copy(input, on.untouched_removed);
    }
    if (detail::shell_tracing()) {
      char line[200];
      std::snprintf(line, sizeof line,
                    "cavity: the largest tolerance of its body is %.3g mm after its offsets, %.3g mm as it came; "
                    "the last way starts from the body as it came",
                    BRep_Tool::MaxTolerance(body.occt(), TopAbs_VERTEX),
                    BRep_Tool::MaxTolerance(on.untouched->occt(), TopAbs_VERTEX));
      detail::shell_trace(line);
    }
    result = wall_with_narrow_parts_solid(feature, *on.untouched, on.untouched_removed, inside, join);
  }
  if (result) {
    // (A cavity that builds was not stopped, whatever its earlier steps
    // left solid.)
    detail::clear_cavity_stop();
    detail::shell_dump("cavity-result", result->occt());
    try {
      check_shell(result);
      if (!looked_at) {
        check_faces_apart(feature, input, *result, inside);
      }
    } catch (const std::runtime_error& error) {
      detail::shell_trace(std::string("the cavity's result was refused: ") + error.what());
      throw;
    }
  } else if (memory != nullptr && !memory->cavities.crashed()) {
    memory->cavity_body = std::move(on);
  }
  return result;
}

// The offsets of a shell's faces with their own thickness (mitcad#2443),
// by the body's face index: into the material (negative) and out of it.
struct OwnOffsets {
  FaceOffsets inside;
  FaceOffsets outside;
};

// The faces of the shell's `own` on the body, with their offsets. Refused:
// a thickness on a side the shell's wall has not (or none where it has),
// a removed face, a face given two thicknesses.
OwnOffsets own_offsets(const Shape& body, const ShellSpec& spec, const std::set<int>& removed) {
  OwnOffsets offsets;
  for (const ShellFace& own : spec.own) {
    require_not_negative("a face's own inside thickness", own.inside);
    require_not_negative("a face's own outside thickness", own.outside);
    if ((own.inside > 0.0) != (spec.inside > 0.0) || (own.outside > 0.0) != (spec.outside > 0.0)) {
      throw std::invalid_argument(face_error(own.face,
                                             "a face's own thickness must be on the sides of the shell's wall: "
                                             "inside, outside or both, as the shell's thickness",
                                             "the own thickness of face " + own.face +
                                                 " must be on the sides of the shell's wall"));
    }
    for (const int f : detail::resolve_faces(body, {own.face}, "faces with their own thickness")) {
      const std::string name = detail::primary_name(body, f);
      if (removed.count(f) > 0) {
        throw std::invalid_argument(face_error(name, "a face the shell removes cannot have its own thickness",
                                               "face " + name + " is removed; it cannot have its own thickness"));
      }
      const bool twice = (offsets.inside.count(f) > 0 && offsets.inside.at(f) != -own.inside) ||
                         (offsets.outside.count(f) > 0 && offsets.outside.at(f) != own.outside);
      if (twice) {
        throw std::invalid_argument(face_error(name, "a face is given two thicknesses of its own",
                                               "face " + name + " is given two thicknesses of its own"));
      }
      if (own.inside > 0.0) {
        offsets.inside[f] = -own.inside;
      }
      if (own.outside > 0.0) {
        offsets.outside[f] = own.outside;
      }
    }
  }
  return offsets;
}

// Whether `build` succeeds; a cancel or a failed allocation goes on (OCCT's
// failures are std::exceptions).
template <class Build>
bool builds(Build&& build) {
  try {
    build();
    return true;
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const std::exception&) {
    return false;
  }
}

// What an error says.
std::string what_of(const std::exception_ptr& failure) {
  try {
    std::rethrow_exception(failure);
  } catch (const std::exception& error) {
    return error.what();
  } catch (...) {
  }
  return std::string();
}

// The shell of a body with faces of their own thickness (mitcad#2443): the
// walls as shell() builds them, each face offset by its own thickness in
// the geometry kernel's offset, without the cavity (which has one
// thickness). Where the kernel's offset fails and the shell builds at its
// own thickness alone, the faces whose own thickness the walls around them
// cannot meet are found one by one, and the error paints them; where it
// fails at the shell's thickness too, that failure stands. `noted`, where
// given, is told what the shell would fail with so far, before each of
// these further offsets (mitcad#7098).
ShapePtr own_thickness_shell(const std::string& feature, const Shape& body, const ShellSpec& spec,
                             const std::set<int>& removed, GeomAbs_JoinType join, const OwnOffsets& own,
                             const NotedFailure& noted = {}) {
  // The faces' own walls inside, for the notes of missing walls: each face
  // measured against its own wall (mitcad#2698).
  std::map<int, double> own_walls;
  for (const auto& [face, offset] : own.inside) {
    own_walls[face] = -offset;
  }
  // (The thickest wall, for check_faces_apart.)
  double thickest = std::max(spec.inside, spec.outside);
  for (const FaceOffsets* side : {&own.inside, &own.outside}) {
    for (const auto& [face, offset] : *side) {
      thickest = std::max(thickest, std::abs(offset));
    }
  }
  const auto build = [&](const OwnOffsets& offsets) {
    ShapePtr result;
    if (removed.empty()) {
      const ShapePtr outer =
          spec.outside > 0.0 ? offset_body(feature, body, spec.outside, join, false, offsets.outside, spec.tangent_chain)
                             : std::make_shared<Shape>(body);
      const ShapePtr inner =
          spec.inside > 0.0 ? offset_body(feature, body, -spec.inside, join, true, offsets.inside, spec.tangent_chain)
                            : renamed_as_inner(feature, body);
      result = hollow(*outer, *inner);
      check_shell(result);
      check_faces_apart(feature, body, *result, thickest);
      if (spec.inside > 0.0) {
        detail::note_missing_walls(feature, body, removed, spec.inside, *result, own_walls);
      }
      return result;
    }
    ShapePtr inner;
    if (spec.inside > 0.0) {
      inner = thick_solid(feature, body, removed, -spec.inside, join, offsets.inside, spec.tangent_chain);
      check_shell(inner);
      const std::string through = detail::wall_through_faces_error(feature, body, removed, *inner);
      if (!through.empty()) {
        // (mitcad#6133, as shell_built's open wall)
        throw std::runtime_error(through);
      }
      check_faces_apart(feature, body, *inner, thickest);
      detail::note_missing_walls(feature, body, removed, spec.inside, *inner, own_walls);
    }
    if (spec.outside == 0.0) {
      return inner;
    }
    const ShapePtr outer = thick_solid(feature, body, removed, spec.outside, join, offsets.outside, spec.tangent_chain);
    if (inner) {
      result = fuse_walls(*inner, *outer);
      result->copy_notes(*inner);
    } else {
      result = outer;
    }
    check_shell(result);
    check_faces_apart(feature, body, *result, thickest);
    return result;
  };
  std::exception_ptr failure;
  try {
    return build(own);
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const std::invalid_argument&) {
    // Refused before the offset (spread_own_offsets).
    throw;
  } catch (const detail::WallUnchecked&) {
    // (mitcad#6268) The wall was built and its check raised an error: no
    // face's own thickness is why it is refused.
    throw;
  } catch (const WallCrossing&) {
    // (mitcad#6761) A wall was built and its faces cross.
    throw;
  } catch (const std::runtime_error& error) {
    detail::shell_trace(std::string("the offset with faces of their own thickness failed: ") + error.what());
    failure = std::current_exception();
  } catch (const Standard_Failure& error) {
    detail::shell_trace(std::string("the offset with faces of their own thickness raised ") + error.what());
    failure = std::current_exception();
  }
  if (noted) {
    noted(what_of(failure));
  }
  if (!builds([&] { build(OwnOffsets()); })) {
    std::rethrow_exception(failure);
  }
  std::set<int> faces;
  for (const FaceOffsets* side : {&own.inside, &own.outside}) {
    for (const auto& [face, offset] : *side) {
      faces.insert(face);
    }
  }
  // The error that the walls round `at` do not meet these faces' own walls.
  const auto unmet_error = [&](const std::vector<int>& at) {
    std::vector<ErrorPlace> places;
    std::string names;
    for (const int face : at) {
      places.push_back(face_place(detail::primary_name(body, face)));
      names += (names.empty() ? "" : ", ") + detail::primary_name(body, face);
    }
    const std::string said =
        at.size() == 1
            ? "shell failed; the wall of a face cannot be built at its own thickness: the walls of the faces "
              "around it do not meet it"
            : "shell failed; the walls of faces cannot be built at their own thicknesses: the walls of the faces "
              "around them do not meet them";
    return placed_error(said, said + " (" + names + "); " + what_of(failure), places);
  };
  if (noted) {
    // (The wall builds at the shell's thickness: which of the faces is left.)
    noted(unmet_error(std::vector<int>(faces.begin(), faces.end())));
  }
  std::vector<int> unmet;
  for (const int face : faces) {
    OwnOffsets alone;
    if (own.inside.count(face) > 0) {
      alone.inside[face] = own.inside.at(face);
    }
    if (own.outside.count(face) > 0) {
      alone.outside[face] = own.outside.at(face);
    }
    if (!builds([&] { build(alone); })) {
      unmet.push_back(face);
    }
  }
  if (unmet.empty()) {
    unmet.assign(faces.begin(), faces.end());
  }
  // A face whose own inside wall is thicker than the body is deep under it,
  // where the body ends on a removed face (mitcad#2914): the error says it
  // reaches through the opening and by how much, and paints the face and
  // the opening.
  {
    std::vector<ErrorPlace> places;
    std::string named;
    double most = 0.0;
    for (const int face : unmet) {
      if (own.inside.count(face) == 0) {
        continue;
      }
      const double wall = -own.inside.at(face);
      const std::optional<detail::WallThroughOpening> through =
          detail::wall_through_opening(body, face, removed, wall);
      if (!through) {
        continue;
      }
      const std::string name = detail::primary_name(body, face);
      const std::string opening = detail::primary_name(body, through->opening);
      places.push_back(face_place(name));
      places.push_back(face_place(opening));
      char amounts[160];
      std::snprintf(amounts, sizeof amounts, " %g mm thick, the body %.6g mm deep under it at (%.6g, %.6g, %.6g)",
                    wall, through->depth, through->at.X(), through->at.Y(), through->at.Z());
      named += (named.empty() ? "" : "; ") + std::string("face ") + name + amounts + ", through removed face " +
               opening;
      most = std::max(most, wall - through->depth);
    }
    if (!places.empty()) {
      // The amount in plain millimetres, to the micrometre: 8.01 - 8 is
      // "0.01", not "0.0099999"; less than a micrometre in two digits.
      char deeper[32];
      if (most >= 1.0e-3) {
        std::snprintf(deeper, sizeof deeper, "%g", std::round(most * 1000.0) / 1000.0);
      } else {
        std::snprintf(deeper, sizeof deeper, "%.2g", most);
      }
      const std::string said =
          std::string("shell failed; the wall of a face cannot be built at its own thickness: it reaches through "
                      "the opening of a removed face, ") +
          deeper + " mm deeper than the body beside the opening; make it no thicker than the body is deep there";
      throw std::runtime_error(placed_error(said, said + " (" + named + "); " + what_of(failure), places));
    }
  }
  throw std::runtime_error(unmet_error(unmet));
}

// The surface of `face` offset by `offset` along its outward normal
// (negative: into the material).
//
// (mitcad#6070) One projector serves every point projected onto a B-spline
// or Bezier surface: the grid of points it samples the surface by does not
// depend on the point, and following a corner projects hundreds of points.
// (On the other surfaces a projector is made per point, as cheap.) The last
// point asked for is kept: a corner's sweep starts from the point the
// distances of the sweep before were measured from.
class OffsetSurface {
public:
  OffsetSurface(const TopoDS_Face& face, double offset)
      : m_surface(BRep_Tool::Surface(face)), m_offset(face.Orientation() == TopAbs_REVERSED ? -offset : offset) {
    const GeomAbs_SurfaceType type = GeomAdaptor_Surface(m_surface).GetType();
    if (type == GeomAbs_BSplineSurface || type == GeomAbs_BezierSurface) {
      double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
      m_surface->Bounds(u1, u2, v1, v2);
      m_projector = std::make_unique<GeomAPI_ProjectPointOnSurf>();
      m_projector->Init(m_surface, u1, u2, v1, v2, Precision::Confusion(), Extrema_ExtAlgo_Grad);
    }
  }

  // The point of it nearest `p`: `p` projected onto the face's surface,
  // moved along the normal there. None where the projection or the normal
  // fails (at a pole).
  std::optional<gp_Pnt> nearest(const gp_Pnt& p) {
    if (m_asked && m_asked->X() == p.X() && m_asked->Y() == p.Y() && m_asked->Z() == p.Z()) {
      return m_nearest;
    }
    m_asked.reset();
    if (m_projector) {
      m_projector->Perform(p);
      m_nearest = moved(*m_projector);
    } else {
      m_nearest = moved(GeomAPI_ProjectPointOnSurf(p, m_surface));
    }
    m_asked = p;
    return m_nearest;
  }

private:
  std::optional<gp_Pnt> moved(const GeomAPI_ProjectPointOnSurf& projected) const {
    if (!projected.IsDone() || projected.NbPoints() == 0) {
      return std::nullopt;
    }
    double u = 0.0;
    double v = 0.0;
    projected.LowerDistanceParameters(u, v);
    GeomLProp_SLProps props(m_surface, u, v, 1, Precision::Confusion());
    if (!props.IsNormalDefined()) {
      return std::nullopt;
    }
    return props.Value().Translated(gp_Vec(props.Normal()) * m_offset);
  }

  occ::handle<Geom_Surface> m_surface;
  double m_offset;
  std::unique_ptr<GeomAPI_ProjectPointOnSurf> m_projector;
  std::optional<gp_Pnt> m_asked;
  std::optional<gp_Pnt> m_nearest;
};

// The corner where an inside wall with sharp corners `thickness` thick
// cannot be built (mitcad#2699, GitHub mitcad/Mitcad#803): a vertex of the
// body on no removed face where three faces or more meet, not all of them
// planar, whose surfaces, moved `thickness` into the material, have no
// point in common near it, so
// that the inside of the wall has no corner there to meet in (the point
// where the three domes of a three-lobed body meet: moved 2 mm in, the
// domes' spheres reach only 9 mm from their centres, which lie 9.35 mm from
// the point's axis). Found by projecting a point onto the moved surfaces in
// turn, from the vertex, until it lies on all of them or stops coming
// nearer; where it stays more than 5 % of the wall from one of them, they
// do not meet. The faces there (by index) and how far apart their moved
// surfaces stay; none where every corner has its point.
struct UnmetCorner {
  std::vector<int> faces;
  double apart = 0.0;
  // An edge between two faces, not a vertex.
  bool edge = false;
};

// How far apart the surfaces of the body's `faces`, moved `thickness` into
// the material, stay near `start`: a point projected onto them in turn until
// it lies on all of them or stops coming nearer, and its largest distance to
// one of them then. None where a projection fails. (moved_corner gives the
// point too, moved_surfaces_apart the distance alone.)
std::optional<std::pair<gp_Pnt, double>> followed_corner(const Shape& body, const std::vector<int>& faces, gp_Pnt p,
                                                         double thickness) {
  std::vector<OffsetSurface> surfaces;
  surfaces.reserve(faces.size());
  for (const int f : faces) {
    surfaces.emplace_back(body.face(f), -thickness);
  }
  double apart = 0.0;
  double previous = std::numeric_limits<double>::infinity();
  for (int sweep = 0; sweep < 200; ++sweep) {
    for (OffsetSurface& surface : surfaces) {
      const std::optional<gp_Pnt> on = surface.nearest(p);
      if (!on) {
        return std::nullopt;
      }
      p = *on;
    }
    // (How far p is from the farthest of them.)
    apart = 0.0;
    for (OffsetSurface& surface : surfaces) {
      const std::optional<gp_Pnt> on = surface.nearest(p);
      if (!on) {
        return std::nullopt;
      }
      apart = std::max(apart, p.Distance(*on));
    }
    // (On all of them, or no nearer than a sweep before.)
    if (apart <= 1.0e-6 * thickness || apart >= previous * (1.0 - 1.0e-6)) {
      break;
    }
    previous = apart;
  }
  return std::make_pair(p, apart);
}

// followed_corner, once for the same surfaces from the same point while a
// shell is built (ShellMemory, mitcad#6070).
std::optional<std::pair<gp_Pnt, double>> moved_corner(const Shape& body, const std::vector<int>& faces,
                                                      const gp_Pnt& p, double thickness) {
  ShellMemory* const memory = ShellMemory::now;
  if (memory == nullptr) {
    return followed_corner(body, faces, p, thickness);
  }
  std::vector<MovedSurface> surfaces;
  for (const int f : faces) {
    MovedSurface moved;
    moved.surface = BRep_Tool::Surface(body.face(f), moved.location);
    moved.reversed = body.face(f).Orientation() == TopAbs_REVERSED;
    surfaces.push_back(std::move(moved));
  }
  std::vector<ShellMemory::Corner>& known = memory->corners[{p.X(), p.Y(), p.Z(), thickness}];
  for (const ShellMemory::Corner& corner : known) {
    if (corner.surfaces == surfaces) {
      ++memory->corners_known;
      return corner.met;
    }
  }
  const std::optional<std::pair<gp_Pnt, double>> met = followed_corner(body, faces, p, thickness);
  ++memory->corners_followed;
  known.push_back(ShellMemory::Corner{std::move(surfaces), met});
  return met;
}

std::optional<double> moved_surfaces_apart(const Shape& body, const std::vector<int>& faces, const gp_Pnt& p,
                                           double thickness) {
  const std::optional<std::pair<gp_Pnt, double>> corner = moved_corner(body, faces, p, thickness);
  if (!corner) {
    return std::nullopt;
  }
  return corner->second;
}

// An edge between two kept faces whose moved surfaces do not meet near it.
struct UnmetEdge {
  TopoDS_Edge edge;
  std::vector<int> faces;
  double apart = 0.0;
};

// The edges between two kept faces, not both planar, whose surfaces, moved
// `thickness` into the material, stay apart from the middle of the edge (a
// dome joined onto a face, its edge round the dome's foot: moved into the
// material, the dome's sphere, smaller by the wall, stays clear of the face
// moved down by the wall wherever the dome is no higher than the wall, so
// the inside of the wall has no edge there to meet in; mitcad#2968). With
// `first_only`, the first such edge alone.
std::vector<UnmetEdge> unmet_edges(const Shape& body, const std::set<int>& removed, double thickness,
                                   bool first_only) {
  std::vector<UnmetEdge> found;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_along;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_along);
  for (int i = 1; i <= faces_along.Extent(); ++i) {
    throw_if_cancelled();
    const TopoDS_Edge& edge = TopoDS::Edge(faces_along.FindKey(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    std::vector<int> faces;
    bool open = false;
    for (const TopoDS_Shape& face : faces_along(i)) {
      const int f = body.face_index(face);
      if (f < 0) {
        continue;
      }
      open = open || removed.count(f) > 0;
      if (std::find(faces.begin(), faces.end(), f) == faces.end()) {
        faces.push_back(f);
      }
    }
    if (open || faces.size() != 2) {
      continue;
    }
    // (Of surfaces whose moved surface runs on past the face as far as it
    // goes: a spline's ends where its parameters end, so that two moved
    // splines may meet only past them.)
    const auto type_of = [&](int f) { return BRepAdaptor_Surface(body.face(f), false).GetType(); };
    const bool elementary = std::all_of(faces.begin(), faces.end(), [&](int f) {
      const GeomAbs_SurfaceType type = type_of(f);
      return type == GeomAbs_Plane || type == GeomAbs_Cylinder || type == GeomAbs_Cone ||
             type == GeomAbs_Sphere || type == GeomAbs_Torus;
    });
    const bool both_planes =
        std::all_of(faces.begin(), faces.end(), [&](int f) { return type_of(f) == GeomAbs_Plane; });
    if (!elementary || both_planes) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    const std::optional<double> apart = moved_surfaces_apart(body, faces, middle, thickness);
    if (apart && *apart > 0.05 * thickness) {
      found.push_back(UnmetEdge{edge, faces, *apart});
      if (first_only) {
        break;
      }
    }
  }
  return found;
}

// A vertex where three or more kept faces meet, not all planar, whose
// surfaces, moved into the material, stay apart near it.
struct UnmetVertex {
  TopoDS_Vertex vertex;
  std::vector<int> faces;
  double apart = 0.0;
};

// The vertices of the body where three or more kept faces meet, not all
// planar, whose surfaces, moved `thickness` into the material, stay further
// apart than a twentieth of the wall near the vertex: the inside of the
// wall has no corner to meet in there (mitcad#2699). With `first_only`, the
// first such vertex alone.
std::vector<UnmetVertex> unmet_vertices(const Shape& body, const std::set<int>& removed, double thickness,
                                        bool first_only) {
  std::vector<UnmetVertex> found;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_at;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_FACE, faces_at);
  for (int i = 1; i <= faces_at.Extent(); ++i) {
    throw_if_cancelled();
    std::vector<int> faces;
    bool open = false;
    for (const TopoDS_Shape& face : faces_at(i)) {
      const int f = body.face_index(face);
      if (f < 0) {
        continue;
      }
      open = open || removed.count(f) > 0;
      if (std::find(faces.begin(), faces.end(), f) == faces.end()) {
        faces.push_back(f);
      }
    }
    if (open || faces.size() < 3) {
      continue;
    }
    // Planes moved into the material always meet: three in a point, four
    // or more in points joined by edges the body has not at that vertex (a
    // stepped body's side running on up into a tapered face beside the
    // step's top, mitcad#2952), so the inside of the wall has its sharp
    // corner there however the planes stand.
    const bool all_planes = std::all_of(faces.begin(), faces.end(), [&](int f) {
      return BRepAdaptor_Surface(body.face(f), false).GetType() == GeomAbs_Plane;
    });
    if (all_planes) {
      continue;
    }
    const TopoDS_Vertex& vertex = TopoDS::Vertex(faces_at.FindKey(i));
    const std::optional<double> apart = moved_surfaces_apart(body, faces, BRep_Tool::Pnt(vertex), thickness);
    if (apart && *apart > 0.05 * thickness) {
      found.push_back(UnmetVertex{vertex, faces, *apart});
      if (first_only) {
        break;
      }
    }
  }
  return found;
}

// (mitcad#4550) With `left_solid` (the primary names of the faces of the
// parts the cavity left solid, detail::cavity_stop), the first such vertex
// or edge none of whose faces is among them: where a part there was already
// left solid, the corner is not what stopped the cavity.
std::optional<UnmetCorner> unmet_sharp_corner(const Shape& body, const std::set<int>& removed, double thickness,
                                              const std::set<std::string>& left_solid = {}) {
  const bool first_only = left_solid.empty();
  const auto theirs = [&](const std::vector<int>& faces) {
    return std::any_of(faces.begin(), faces.end(),
                       [&](int f) { return left_solid.count(detail::primary_name(body, f)) > 0; });
  };
  for (const UnmetVertex& vertex : unmet_vertices(body, removed, thickness, first_only)) {
    if (!theirs(vertex.faces)) {
      return UnmetCorner{vertex.faces, vertex.apart};
    }
  }
  // The same along an edge between two faces, not both planar (unmet_edges).
  for (const UnmetEdge& edge : unmet_edges(body, removed, thickness, first_only)) {
    if (!theirs(edge.faces)) {
      return UnmetCorner{edge.faces, edge.apart, true};
    }
  }
  return std::nullopt;
}

// (mitcad#4550) The refusal where every unmet corner (unmet_sharp_corner) of
// the body has a face of a part the cavity had already left solid (`stop`,
// detail::cavity_stop: a boss beside the corner, taken away as a thin part
// with the faces round it extended over its foot): what stopped the cavity
// is the geometry kernel's inward offset of the rest of the body, not the
// corner. Its places are the faces of those parts; `rounded` whether the
// Rounded shell type builds the wall. Empty where the cavity left no part
// solid or no offset of it failed.
std::string left_solid_error(const Shape& body, const detail::CavityStop& stop, const std::string& failure,
                             bool rounded) {
  if (stop.left_solid.empty() || stop.offset.empty()) {
    return {};
  }
  std::vector<ErrorPlace> places;
  std::string names;
  for (int f = 0; f < body.face_count(); ++f) {
    const std::string name = detail::primary_name(body, f);
    if (stop.left_solid.count(name) > 0) {
      places.push_back(face_place(name));
      names += (names.empty() ? "" : ", ") + name;
    }
  }
  std::string said = "shell failed; the small parts no thicker than the wall are left solid, but the geometry "
                     "kernel's inward offset of the rest of the body " +
                     stop.offset + ", so the inside of the wall cannot be built";
  if (rounded) {
    said += "; the Rounded shell type builds the wall";
  }
  return placed_error(said,
                      said + " (left solid: the parts of faces " + names +
                          "; each corner whose inside walls do not meet has a face of them); " + failure,
                      places);
}

// The unit normal of `face`'s surface at `vertex` (one of its vertices); none
// where it is not defined there.
std::optional<gp_Dir> normal_at_vertex(const TopoDS_Face& face, const TopoDS_Vertex& vertex) {
  try {
    const gp_Pnt2d uv = BRep_Tool::Parameters(vertex, face);
    const BRepAdaptor_Surface surface(face, false);
    gp_Pnt p;
    gp_Vec du;
    gp_Vec dv;
    surface.D1(uv.X(), uv.Y(), p, du, dv);
    const gp_Vec normal = du.Crossed(dv);
    if (normal.Magnitude() <= 1.0e-12 * std::max(1.0, du.Magnitude() * dv.Magnitude())) {
      return std::nullopt;
    }
    return gp_Dir(normal);
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

// Two kept faces of the body that meet only at a point, at an angle, where
// one of them is joined smoothly to every face beside it there
// (mitcad#3740): the flat end of a plate whose cut is rounded to a full
// round, at the tip of the cusp between the two roundings, and the plate's
// top, tangent to both roundings there and square to the end.
struct PointMeeting {
  // The face joined smoothly round the point, and the face it meets there.
  int smooth = -1;
  int other = -1;
  gp_Pnt point;
};

// The first such meeting of kept faces (not `removed`), or none.
std::optional<PointMeeting> kept_faces_meeting_at_a_point(const Shape& body, const std::set<int>& removed) {
  // (The sine of 1e-3 rad for smooth, as fading_creases' creases; an angle
  // of about 6 degrees at least between the two faces.)
  constexpr double kSmooth = 1.0e-3;
  constexpr double kAngle = 0.1;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_vertex;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edges_of_vertex;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_edge;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_FACE, faces_of_vertex);
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_of_vertex);
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of_edge);
  for (int v = 1; v <= faces_of_vertex.Extent(); ++v) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(faces_of_vertex.FindKey(v));
    const NCollection_List<TopoDS_Shape>* edges = edges_of_vertex.Seek(vertex);
    if (edges == nullptr) {
      continue;
    }
    // Whether `face` is joined smoothly at the vertex to every face beside it
    // along its edges there, and the faces it shares such an edge with.
    const auto smooth_round = [&](const TopoDS_Face& face, std::vector<TopoDS_Shape>& beside) {
      bool any = false;
      for (const TopoDS_Shape& shape : *edges) {
        const TopoDS_Edge& edge = TopoDS::Edge(shape);
        const NCollection_List<TopoDS_Shape>* faces = faces_of_edge.Seek(edge);
        if (faces == nullptr || BRep_Tool::Degenerated(edge)) {
          continue;
        }
        bool on_face = false;
        for (const TopoDS_Shape& f : *faces) {
          on_face = on_face || f.IsSame(face);
        }
        if (!on_face) {
          continue;
        }
        for (const TopoDS_Shape& f : *faces) {
          if (f.IsSame(face)) {
            continue;
          }
          beside.push_back(f);
          const double sine = normals_sine(edge, face, TopoDS::Face(f), BRep_Tool::Parameter(vertex, edge));
          if (sine < 0.0 || sine > kSmooth) {
            return false;
          }
          any = true;
        }
      }
      return any;
    };
    const NCollection_List<TopoDS_Shape>& faces = faces_of_vertex(v);
    for (const TopoDS_Shape& a : faces) {
      const int ia = body.face_index(a);
      if (ia < 0 || removed.count(ia) > 0 || body.face_names(ia).empty()) {
        continue;
      }
      std::vector<TopoDS_Shape> beside;
      if (!smooth_round(TopoDS::Face(a), beside)) {
        continue;
      }
      const std::optional<gp_Dir> na = normal_at_vertex(TopoDS::Face(a), vertex);
      if (!na) {
        continue;
      }
      for (const TopoDS_Shape& b : faces) {
        const int ib = body.face_index(b);
        if (ib < 0 || ib == ia || removed.count(ib) > 0 || body.face_names(ib).empty()) {
          continue;
        }
        bool shares_edge = false;
        for (const TopoDS_Shape& f : beside) {
          shares_edge = shares_edge || f.IsSame(b);
        }
        if (shares_edge) {
          continue;
        }
        const std::optional<gp_Dir> nb = normal_at_vertex(TopoDS::Face(b), vertex);
        if (nb && gp_Vec(*na).Crossed(gp_Vec(*nb)).Magnitude() > kAngle) {
          return PointMeeting{ia, ib, BRep_Tool::Pnt(vertex)};
        }
      }
    }
  }
  return std::nullopt;
}

// A wall that the geometry kernel and the cavity both failed to build
// (`failure`, the error thrown) where two kept faces meet only at a point
// (kept_faces_meeting_at_a_point, mitcad#3740): the error that says so in
// words, painting the two faces and the point; empty where no such point is
// found. The insides of their walls meet along an edge the body does not
// have there, and the kernel's offset joins faces' offsets only along their
// common edges (port patch 3599's document), and at such a point only where
// one face is joined smoothly to its neighbours there and the other meets
// its own at an angle, the tip of a cusp (port patches 3740 and 5510).
std::string point_meeting_error(const Shape& body, const std::set<int>& removed, const std::string& failure) {
  const std::optional<PointMeeting> meeting = kept_faces_meeting_at_a_point(body, removed);
  if (!meeting) {
    return {};
  }
  const std::string smooth = detail::primary_name(body, meeting->smooth);
  const std::string other = detail::primary_name(body, meeting->other);
  const std::string said =
      "shell failed; the geometry kernel cannot close the inside of the wall where a kept face meets another kept "
      "face only at a point, at an angle, between faces joined smoothly to one of them (such as a flat end at the "
      "tip where two roundings meet): their inside walls would meet along an edge the body does not have there; "
      "remove such faces too to leave them open";
  return placed_error(said,
                      said + " (the faces " + smooth + " and " + other + " meet only at a point); " + failure,
                      {face_place(smooth), face_place(other), point_place(meeting->point)});
}

// An inside wall with sharp corners (`join` the intersection) that the
// geometry kernel and the cavity both failed to build (`failure`, the error
// thrown), where a corner of the body has no corner of the inside of the
// wall to meet in (unmet_sharp_corner, mitcad#2699): the error that says so
// in words, painting the faces there, and whether the Rounded shell type
// builds the wall (`rounded_builds`, asked only then); empty where no such
// corner is found.
//
// (mitcad#4550) A corner one of whose faces belongs to a part the cavity had
// already left solid (`stop`, detail::cavity_stop) is not named: where every
// such corner is so, the refusal says what stopped the cavity instead
// (left_solid_error).
//
// (mitcad#5954) `at_corner` is set where the error names a corner of three
// faces or more (a vertex, not an edge, not what stopped the cavity): no
// move of a seam takes such a corner away.
//
// (mitcad#7098) `noted`, where given, is told the error without the word on Rounded before
// `rounded_builds` is asked, which builds the whole wall once more.
template <class RoundedBuilds>
std::string unmet_corner_error(const Shape& body, const std::set<int>& removed, double thickness,
                               const std::string& failure, const detail::CavityStop& stop,
                               RoundedBuilds&& rounded_builds, bool* at_corner, const NotedFailure& noted) {
  const bool stopped = !stop.left_solid.empty() && !stop.offset.empty();
  const std::optional<UnmetCorner> corner =
      unmet_sharp_corner(body, removed, thickness, stopped ? stop.left_solid : std::set<std::string>());
  if (!corner) {
    if (stopped && unmet_sharp_corner(body, removed, thickness)) {
      if (noted) {
        noted(left_solid_error(body, stop, failure, false));
      }
      return left_solid_error(body, stop, failure, rounded_builds());
    }
    return {};
  }
  std::vector<ErrorPlace> places;
  std::string names;
  for (std::size_t k = 0; k < corner->faces.size(); ++k) {
    const std::string name = detail::primary_name(body, corner->faces[k]);
    places.push_back(face_place(name));
    names += (k == 0 ? "" : (k + 1 == corner->faces.size() ? " and " : ", ")) + name;
  }
  const std::string where = corner->edge ? "edge" : "corner";
  std::string said = "shell failed; the faces that meet at " + std::string(corner->edge ? "an " : "a ") + where +
                     " have inside walls that do not meet there at this thickness, so the wall cannot keep that " +
                     where + " sharp";
  char apart[32];
  std::snprintf(apart, sizeof apart, "%.3g", corner->apart);
  const auto error = [&](const std::string& words) {
    return placed_error(words,
                        words + " (the " + where + " of faces " + names +
                            ": moved into the material, their surfaces stay " + apart + " mm apart there); " + failure,
                        places);
  };
  if (noted) {
    noted(error(said));
  }
  if (rounded_builds()) {
    said += "; with the Rounded shell type the wall rounds that " + where;
  }
  if (at_corner != nullptr && !corner->edge) {
    *at_corner = true;
  }
  return error(said);
}

// (mitcad#5269) An edge between two kept faces each of whose ends is a
// corner where three faces or more meet, all kept, whose surfaces, moved
// `thickness` into the material, meet in a point (moved_corner): the
// inside of a sharp wall has its corners there. Where the corner of one end
// comes the other way round from the other's (the edge, moved with the
// wall, runs backwards), the inside of the wall has no such edge: its faces
// there cross over each other, and the geometry kernel's offset, which keeps
// each edge of the body, makes a face whose boundary crosses itself (a
// ball's flat moved out past a pad near its edge, a wall a little thinner
// than half the pad: the pad's outer corner, standing on the ball, moved
// in by the wall lies past the flat moved in by the wall, so the edges
// where the pad's outer sides meet the ball turn back). The faces along each
// edge that runs back, and how far (more than a thousandth of the wall),
// those that run back furthest first.
struct TurnedEdge {
  std::vector<int> faces;
  double back = 0.0;
  // The edge itself (mitcad#5337: lasting_turned_edge measures it).
  TopoDS_Edge edge;
};

std::vector<TurnedEdge> turned_edges_of(const Shape& body, const std::set<int>& removed, double thickness) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_at;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_FACE, faces_at);
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_along;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_along);
  // The kept faces (by index) round a shape of one of the maps; empty where
  // one of them is removed or is no face of the body.
  const auto kept_faces = [&](const NCollection_List<TopoDS_Shape>& around) {
    std::vector<int> faces;
    for (const TopoDS_Shape& face : around) {
      const int f = body.face_index(face);
      if (f < 0 || removed.count(f) > 0) {
        return std::vector<int>();
      }
      if (std::find(faces.begin(), faces.end(), f) == faces.end()) {
        faces.push_back(f);
      }
    }
    return faces;
  };
  // Each vertex's moved corner, worked out once.
  std::map<int, std::optional<gp_Pnt>> corners;
  const auto corner_at = [&](const TopoDS_Vertex& vertex) -> std::optional<gp_Pnt> {
    const int index = faces_at.FindIndex(vertex);
    if (index <= 0) {
      return std::nullopt;
    }
    const auto known = corners.find(index);
    if (known != corners.end()) {
      return known->second;
    }
    std::optional<gp_Pnt> point;
    const std::vector<int> faces = kept_faces(faces_at(index));
    if (faces.size() >= 3) {
      const std::optional<std::pair<gp_Pnt, double>> moved =
          moved_corner(body, faces, BRep_Tool::Pnt(vertex), thickness);
      if (moved && moved->second <= 1.0e-3 * thickness) {
        point = moved->first;
      }
    }
    corners.emplace(index, point);
    return point;
  };
  std::vector<TurnedEdge> found;
  for (int i = 1; i <= faces_along.Extent(); ++i) {
    throw_if_cancelled();
    const TopoDS_Edge& edge = TopoDS::Edge(faces_along.FindKey(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const std::vector<int> faces = kept_faces(faces_along(i));
    if (faces.size() != 2) {
      continue;
    }
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    if (first.IsNull() || last.IsNull() || first.IsSame(last)) {
      continue;
    }
    const gp_Vec along(BRep_Tool::Pnt(first), BRep_Tool::Pnt(last));
    if (along.Magnitude() <= 1.0e-3 * thickness) {
      continue;
    }
    const std::optional<gp_Pnt> from = corner_at(first);
    const std::optional<gp_Pnt> to = from ? corner_at(last) : std::nullopt;
    if (!to) {
      continue;
    }
    const double back = -gp_Vec(*from, *to).Dot(along) / along.Magnitude();
    if (back > 1.0e-3 * thickness) {
      found.push_back(TurnedEdge{faces, back, edge});
    }
  }
  std::stable_sort(found.begin(), found.end(),
                   [](const TurnedEdge& a, const TurnedEdge& b) { return a.back > b.back; });
  return found;
}

// The edge that runs back furthest (turned_edges_of); none where none does.
std::optional<TurnedEdge> turned_edge(const Shape& body, const std::set<int>& removed, double thickness) {
  std::vector<TurnedEdge> edges = turned_edges_of(body, removed, thickness);
  if (edges.empty()) {
    return std::nullopt;
  }
  return edges.front();
}

// A sharp inside wall that the geometry kernel and the cavity both failed to
// build (`failure`, the error thrown) where an edge of the body, moved with
// the wall, runs backwards (turned_edge, mitcad#5269): the error that says
// so in words, painting the faces along it; empty where no edge does.
std::string turned_edge_error(const Shape& body, const std::optional<TurnedEdge>& edge, const std::string& failure);

std::string turned_edge_error(const Shape& body, const std::set<int>& removed, double thickness,
                              const std::string& failure) {
  return turned_edge_error(body, turned_edge(body, removed, thickness), failure);
}

// The same for the edge `edge` (none: empty).
std::string turned_edge_error(const Shape& body, const std::optional<TurnedEdge>& edge, const std::string& failure) {
  if (!edge) {
    return {};
  }
  std::vector<ErrorPlace> places;
  std::string names;
  for (std::size_t k = 0; k < edge->faces.size(); ++k) {
    const std::string name = detail::primary_name(body, edge->faces[k]);
    places.push_back(face_place(name));
    names += (k == 0 ? "" : " and ") + name;
  }
  const std::string said =
      "shell failed; at this thickness the inside of the wall would turn back on itself along an edge whose "
      "length is less than the wall moves its two ends, so the wall cannot follow the body there; a thinner wall, "
      "or one thick enough to leave the part there solid, may build";
  char back[32];
  std::snprintf(back, sizeof back, "%.3g", edge->back);
  return placed_error(said,
                      said + " (the edge of faces " + names + ": moved into the material with the wall, its ends " +
                          "come " + back + " mm the other way round); " + failure,
                      places);
}

// (mitcad#5337) The most faces of a body that the shell checks for an edge
// running backwards before its offsets (lasting_turned_edge): the faces
// along such an edge are sampled against every other face, so the check
// grows with the square of the faces; on a body with more, the edge is
// found only once the offsets have failed, as before.
constexpr int kMostFacesForTurnCheck = 200;

// Samples across each parameter of a face (face_wall_vanishes).
constexpr int kVanishSamples = 6;

// The longest an edge that runs backwards may be for lasting_turned_edge,
// as a multiple of the distance between its ends.
constexpr double kMostTurnedEdgeBend = 1.1;

// Whether `point` lies at least the wall `thickness` (less a thousandth of
// it) from every kept face of the body but those in `at`: a point of the
// inside of the wall of a sharp shell. `boxes` are the faces' boxes grown by
// the wall.
bool clear_of_walls(const Shape& body, const gp_Pnt& point, const std::vector<int>& at,
                    const std::set<int>& removed, double thickness, const std::vector<Bnd_Box>& boxes) {
  const TopoDS_Vertex probe = BRepBuilderAPI_MakeVertex(point);
  const double least = thickness * (1.0 - 1.0e-3);
  for (int g = 0; g < body.face_count(); ++g) {
    if (removed.count(g) > 0 || std::find(at.begin(), at.end(), g) != at.end() ||
        boxes[static_cast<std::size_t>(g)].IsOut(point)) {
      continue;
    }
    BRepExtrema_DistShapeShape distance(probe, body.face(g));
    if (distance.IsDone() && distance.NbSolution() > 0 && distance.Value() < least) {
      return false;
    }
  }
  return true;
}

// Whether the inside of the wall of the kept face `f` vanishes
// (mitcad#5337): no point of the face (a grid over its parameters, the
// points inside it), moved the wall `thickness` into the material along its
// normal, lies clear of the walls of the other kept faces
// (clear_of_walls). The geometry kernel's offset drops such a face and
// closes the offsets of the faces beside it against each other (port patch
// 0100: a chamfer strip narrower than the wall, test_shell_vanishing),
// whatever its edges do moved with the wall.
bool face_wall_vanishes(const Shape& body, int f, const std::set<int>& removed, double thickness,
                        const std::vector<Bnd_Box>& boxes) {
  const TopoDS_Face& face = body.face(f);
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  BRepTopAdaptor_FClass2d classifier(face, Precision::PConfusion());
  const BRepAdaptor_Surface surface(face);
  for (int a = 0; a < kVanishSamples; ++a) {
    for (int b = 0; b < kVanishSamples; ++b) {
      throw_if_cancelled();
      const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / kVanishSamples, v0 + (v1 - v0) * (b + 0.5) / kVanishSamples);
      if (classifier.Perform(uv) != TopAbs_IN) {
        continue;
      }
      gp_Pnt point;
      gp_Vec du;
      gp_Vec dv;
      surface.D1(uv.X(), uv.Y(), point, du, dv);
      gp_Vec normal = du.Crossed(dv);
      if (normal.Magnitude() < 1.0e-12) {
        continue;
      }
      if (face.Orientation() == TopAbs_REVERSED) {
        normal.Reverse();
      }
      const gp_Pnt moved = point.Translated(normal.Normalized() * -thickness);
      if (clear_of_walls(body, moved, {f}, removed, thickness, boxes)) {
        return false;
      }
    }
  }
  return true;
}

// (mitcad#5337) An edge of the body that runs backwards moved with a sharp
// wall `thickness` thick (turned_edges_of) where no way of the body's own
// inward offset can follow it:
//   - the edge runs nearly straight from end to end (no longer than
//     kMostTurnedEdgeBend times the distance between its ends);
//   - neither face along it vanishes (face_wall_vanishes: the geometry
//     kernel's offset then drops that face and builds the wall);
//   - no part stands along any edge of the body that runs backwards that
//     the cavity could take away and hollow alone (detail::standing_part_of
//     from either face, its faces less than half of the kept faces' area: a
//     pad on a ball's flat, mitcad#5269, also turned or far from the flat's
//     rim, mitcad#5336).
// The inside of the wall there has faces meeting along edges the body has
// not (a round notch on a cone's chamfered rim, the notch's mouth chamfered
// too, shelled as thick as the notch's radius: moved in by the wall, the
// short edge where the notch's bevel meets the cone's side turns back, and
// the notch's wall meets the rim's bevel, a face it does not border), and
// the kernel's offset, which keeps every edge of the body, fails on it
// whatever it is given; so do the cavity's steps that run that offset again.
// The first such edge, those that run back furthest first; none where there
// is none or the body has more than kMostFacesForTurnCheck faces.
std::optional<TurnedEdge> lasting_turned_edge(const Shape& body, const std::set<int>& removed, double thickness) {
  if (body.face_count() > kMostFacesForTurnCheck) {
    return std::nullopt;
  }
  const std::vector<TurnedEdge> turned = turned_edges_of(body, removed, thickness);
  if (turned.empty()) {
    return std::nullopt;
  }
  const std::size_t count = static_cast<std::size_t>(body.face_count());
  std::vector<Bnd_Box> boxes(count);
  std::vector<double> areas(count, 0.0);
  double kept_area = 0.0;
  for (int f = 0; f < body.face_count(); ++f) {
    const std::size_t i = static_cast<std::size_t>(f);
    BRepBndLib::Add(body.face(f), boxes[i]);
    boxes[i].Enlarge(thickness);
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body.face(f), props);
    areas[i] = std::abs(props.Mass());
    if (removed.count(f) == 0) {
      kept_area += areas[i];
    }
  }
  std::map<int, bool> vanishing;
  const auto vanishes = [&](int f) {
    const auto known = vanishing.find(f);
    if (known != vanishing.end()) {
      return known->second;
    }
    const bool gone = face_wall_vanishes(body, f, removed, thickness, boxes);
    vanishing.emplace(f, gone);
    return gone;
  };
  std::map<int, bool> standing;
  const auto stands = [&](int seed) {
    const auto known = standing.find(seed);
    if (known != standing.end()) {
      return known->second;
    }
    const std::vector<int> part = detail::standing_part_of(body, seed, removed);
    double area = 0.0;
    for (const int f : part) {
      area += areas[static_cast<std::size_t>(f)];
    }
    const bool alone = !part.empty() && area < 0.5 * kept_area;
    standing.emplace(seed, alone);
    return alone;
  };
  // Where a part stands along any edge that runs backwards, the body is left
  // to the way it went (the cavity hollows the part alone, mitcad#5269),
  // whatever else turns: a pad near a ball's flat moved out past it splits
  // the flat's rim into one long arc whose ends lie either side of the pad,
  // and those ends, moved in, cross over too.
  for (const TurnedEdge& edge : turned) {
    if (std::any_of(edge.faces.begin(), edge.faces.end(), stands)) {
      return std::nullopt;
    }
  }
  for (const TurnedEdge& edge : turned) {
    // Only an edge that runs nearly straight from end to end turns back as
    // its ends say: the ends of a long arc (a rim most of the way round)
    // lie near each other and cross over moved in while the arc itself
    // keeps its way round.
    GProp_GProps props;
    BRepGProp::LinearProperties(edge.edge, props);
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge.edge, first, last);
    const double chord = BRep_Tool::Pnt(first).Distance(BRep_Tool::Pnt(last));
    if (props.Mass() > kMostTurnedEdgeBend * chord) {
      continue;
    }
    if (std::any_of(edge.faces.begin(), edge.faces.end(), vanishes)) {
      continue;
    }
    return edge;
  }
  return std::nullopt;
}

// The most faces of modelled threads (a thread's turns, named
// <feature>:thread(...), :low_thread(...), :high_thread(...), and the
// inside of an earlier wall along them) the kernel's offset of the whole
// body is tried on (mitcad#3787). Its time grows with the turns: in the
// stress runs a body of 2412 faces, most of them of a thread of 600 turns,
// failed after 92 s, and bodies of 3208 faces ran past two minutes; a
// single-start thread of about 330 turns has this many (three a turn: the
// groove's root and flanks; the crests are pieces of the threaded face and
// keep its name).
constexpr int kMostThreadFaces = 1000;

// Refuses in words the shell of a body with more faces of modelled threads
// than kMostThreadFaces left after the removed faces (mitcad#3787): a long
// modelled thread whose shell the model cannot build by hollowing the body
// before the thread (a tapped hole, a feature after the thread, a wall
// with an outside part, a tapered thread) instead of running the kernel's
// offset for minutes.
void refuse_long_threads(const Shape& body, const std::set<int>& removed) {
  int threaded = 0;
  for (int f = 0; f < body.face_count(); ++f) {
    if (removed.count(f) > 0) {
      continue;
    }
    const NameList& names = body.face_names(f);
    if (std::any_of(names.begin(), names.end(),
                    [](const std::string& name) { return name.find("thread(") != std::string::npos; })) {
      ++threaded;
    }
  }
  if (threaded > kMostThreadFaces) {
    throw std::invalid_argument(
        "the shell cannot hollow a body with a modeled thread this long in a useful time: put the shell right "
        "after the threads with its wall only inside, shell the body before the threads are cut, or make the "
        "threads cosmetic");
  }
}

} // namespace

namespace detail {

std::vector<UnmetSharpEdge> unmet_sharp_edges(const Shape& body, const std::set<int>& removed, double thickness) {
  std::vector<UnmetSharpEdge> edges;
  for (const UnmetEdge& unmet : unmet_edges(body, removed, thickness, false)) {
    edges.push_back(UnmetSharpEdge{unmet.edge, unmet.faces.front(), unmet.faces.back()});
  }
  return edges;
}

std::vector<UnmetSharpCorner> unmet_sharp_corners(const Shape& body, const std::set<int>& removed,
                                                  double thickness) {
  std::vector<UnmetSharpCorner> corners;
  for (const UnmetVertex& unmet : unmet_vertices(body, removed, thickness, false)) {
    corners.push_back(UnmetSharpCorner{unmet.vertex, unmet.faces});
  }
  return corners;
}

std::vector<std::pair<int, int>> turned_edges(const Shape& body, const std::set<int>& removed, double thickness) {
  std::vector<std::pair<int, int>> edges;
  for (const TurnedEdge& turned : turned_edges_of(body, removed, thickness)) {
    edges.emplace_back(turned.faces.front(), turned.faces.back());
  }
  return edges;
}

} // namespace detail

namespace {

// The most groups of faces a Tangent Chain may leave for the shell's cavity
// (chain_leftovers).
constexpr std::size_t kMostChainGroups = 8;

// (mitcad#7190) How far past an edge between a face the chain removed and one
// it left the wall inside the face left would have to run on before it meets
// the removed face's side: `inside` over the tangent of the angle the two
// faces meet at (the largest of the angles is_smooth looks at). The least of
// the edges of `group`, and its angle; none where no edge has one below a
// right angle.
struct WallRunOn {
  double length = 0.0;
  double angle = 0.0;
};

std::optional<WallRunOn> least_wall_run_on(
    const Shape& body, const std::set<int>& group, const std::set<int>& removed, double inside,
    const NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>&
        faces_of_edge) {
  std::optional<WallRunOn> flattest;
  for (int e = 1; e <= faces_of_edge.Extent(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces_of_edge.FindKey(e));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    int left = -1;
    int taken = -1;
    for (const TopoDS_Shape& face : faces_of_edge(e)) {
      const int f = body.face_index(face);
      if (group.count(f) > 0) {
        left = f;
      } else if (removed.count(f) > 0) {
        taken = f;
      }
    }
    if (left < 0 || taken < 0) {
      continue;
    }
    double angle = 0.0;
    bool known = true;
    for (const double t : {0.1, 0.5, 0.9}) {
      const std::optional<double> at = detail::normal_angle_near(edge, body.face(left), body.face(taken), t);
      known = known && at.has_value();
      angle = std::max(angle, at.value_or(0.0));
    }
    if (!known || !(angle > 0.0) || !(angle < kHalfPi)) {
      continue;
    }
    if (!flattest || angle < flattest->angle) {
      flattest = WallRunOn{inside / std::tan(angle), angle};
    }
  }
  return flattest;
}

// (mitcad#7190) Why the cavity is not tried on the faces a Tangent Chain left
// of a body it took most of, where the kernel's own wall fails on them; empty
// where it is tried. The chain runs on over edges smooth within a thousandth
// of a radian and stops at one a hair sharper, so on a body with every edge
// rounded it can leave faces here and there:
// - many groups that share no edge,
// - scraps no larger than twice the wall,
// - a face met almost smoothly by one the chain took: the wall inside it, moved
//   in by the wall while the removed face stays, would meet that face's side
//   only further past their edge than the faces left there are wide, so it has
//   no end there.
// The cavity offsets the whole body with every removed face moved out and then
// looks where the faces of that offset cross: on a reporter's planter (506
// faces, 502 of them taken, the 4 left one by one) the offset's faces, spline
// offsets lying almost along each other, were being split when 200 s had gone,
// with no word of the chain. A few larger groups that meet the removed faces at
// an angle (two ends of a block whose sides all went) still go to the cavity.
std::string chain_leftovers(const Shape& body, const std::set<int>& removed, double inside) {
  const std::vector<std::vector<int>> groups = kept_groups(body, removed);
  if (groups.size() > kMostChainGroups) {
    return "the faces left fall apart into " + std::to_string(groups.size()) + " groups that share no edge";
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_edge;
  TopExp::MapShapesAndAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of_edge);
  for (const std::vector<int>& group : groups) {
    Bnd_Box box;
    for (const int f : group) {
      box.Add(detail::box_of(body.face(f)));
    }
    if (box.IsVoid()) {
      continue;
    }
    const double across = std::sqrt(box.SquareExtent());
    if (across <= 2.0 * inside) {
      return "a group of the faces left is no larger than twice the wall";
    }
    const std::optional<WallRunOn> run_on =
        least_wall_run_on(body, std::set<int>(group.begin(), group.end()), removed, inside, faces_of_edge);
    if (detail::shell_tracing()) {
      std::string names;
      for (std::size_t i = 0; i < group.size() && i < 4; ++i) {
        names += (names.empty() ? "" : ", ") + detail::primary_name(body, group[i]);
      }
      char line[160];
      std::snprintf(line, sizeof line, ", %.3f mm across; the flattest edge to a removed face at %.4f degrees", across,
                    run_on ? run_on->angle * 90.0 / kHalfPi : -1.0);
      detail::shell_trace("Tangent Chain left " + std::to_string(group.size()) + " faces together (" + names + ")" +
                          line);
    }
    if (run_on && run_on->length > across) {
      return "a face left meets one the chain took almost smoothly, so the wall inside it has no end there";
    }
  }
  return std::string();
}

// (mitcad#7190) The most roundings tighter than the wall the cavity takes away
// from a body. It extends the faces beside them over all of them at once: 210
// exact ones of a pot took 12 s, and with the 420 spline ones of a reporter's
// planter it had not ended after 200 s. Past this many the kernel's own wall
// is the only way, and where that fails the shell says so.
constexpr std::size_t kMostRoundingsTakenAway = 256;

// The refusal of a shell whose kernel wall failed (`failure`) on a body with so
// many roundings tighter than the wall, `tight`: those painted.
std::string many_roundings_error(const Shape& body, const std::vector<int>& tight, const std::string& failure) {
  std::vector<ErrorPlace> places;
  for (const int f : tight) {
    if (!body.face_names(f).empty()) {
      places.push_back(face_place(detail::primary_name(body, f)));
    }
  }
  const std::string said = "shell failed; the body has " + std::to_string(tight.size()) +
                           " rounded faces tighter than the wall is thick: shell it before its edges are rounded, or "
                           "make the wall thinner than the roundings";
  return with_detail(placed_error(said, said, places), "; the shell failed with: " + error_message(failure));
}

// The shell of `body` as shell() makes it, once the seams are where the
// kernel's offset can take them. Without `worded` (mitcad#5467: a try whose
// failure shell() drops, another try's failure standing), a failure is
// passed on as it is: the steps that only put it in words (whether the
// Rounded shell type builds the wall, which runs the kernel's offset and
// the cavity once more, and the checks of corners and edges) are not run.
// (mitcad#5954) `unmet_corner` is set where the failure is put in words as a
// corner of three faces or more whose surfaces, moved by the wall, have no
// point in common (unmet_corner_error's `at_corner`).
ShapePtr shell_built(const std::string& feature, const Shape& body, const ShellSpec& spec, bool worded,
                     bool* unmet_corner = nullptr) {
  require_not_negative("the inside thickness", spec.inside);
  require_not_negative("the outside thickness", spec.outside);
  if (spec.inside == 0.0 && spec.outside == 0.0) {
    throw std::invalid_argument("the shell needs an inside or an outside thickness");
  }
  detail::require_surfaces(body.occt(), "shell");
  std::vector<int> faces;
  // How many faces were picked, and whether Tangent Chain carried their
  // removal on over most of the body's faces (mitcad#3070).
  std::size_t picked = 0;
  bool carried = false;
  if (!spec.faces.empty()) {
    faces = detail::resolve_faces(body, spec.faces, "faces to remove");
    picked = as_set(faces).size();
    if (spec.tangent_chain) {
      faces = detail::tangent_closure(body, faces);
    }
    const std::size_t removing = as_set(faces).size();
    if (static_cast<int>(removing) >= body.face_count()) {
      if (removing > picked) {
        throw std::invalid_argument(placed_error(
            kChainTakesEvery, std::string(kChainTakesEvery) + " (" + std::to_string(picked) + " of the body's " +
                                  std::to_string(body.face_count()) + " faces picked)"));
      }
      throw std::invalid_argument("the shell cannot remove every face of the body");
    }
    carried = removing > picked && 2 * removing > static_cast<std::size_t>(body.face_count());
  }
  refuse_long_threads(body, as_set(faces));
  // (mitcad#7190) Why the cavity is not tried on what the chain left; empty
  // where it is.
  const std::string leftovers =
      carried && spec.inside > 0.0 ? chain_leftovers(body, as_set(faces), spec.inside) : std::string();
  // A shell that fails after Tangent Chain carried the removal on over most
  // of the body's faces says so (`failure` the error it failed with), the
  // faces left painted.
  const auto carried_error = [&](const std::string& failure) {
    const std::set<int> removed = as_set(faces);
    std::vector<ErrorPlace> places;
    for (int f = 0; f < body.face_count(); ++f) {
      if (removed.count(f) == 0 && !body.face_names(f).empty()) {
        places.push_back(face_place(detail::primary_name(body, f)));
      }
    }
    return with_detail(placed_error(kChainTakesMost, std::string(kChainTakesMost) + " (" +
                                                         std::to_string(removed.size()) + " of the body's " +
                                                         std::to_string(body.face_count()) + " faces removed, " +
                                                         std::to_string(picked) + " picked)",
                                    places),
                       "; the shell failed with: " + error_message(failure) +
                           (leftovers.empty() ? std::string() : "; " + leftovers));
  };
  // (mitcad#7190) The chain left nothing but roundings no wider than the wall
  // (scraps beside an edge a hair too sharp for it): no wall inside them has
  // an inside, and the kernel's offset and every way of the cavity would run
  // for minutes to find none. Said at once.
  if (carried && spec.outside == 0.0 && spec.own.empty() &&
      detail::every_inside_vanishes(body, as_set(faces), spec.inside)) {
    detail::shell_trace("the faces the chain left all close up under the wall: nothing is built");
    throw std::runtime_error(carried_error("shell failed; every face left curves away more tightly than the wall is "
                                           "thick, so the wall has no inside"));
  }
  const auto chained = [&](auto&& build) -> ShapePtr {
    if (!carried) {
      return build();
    }
    try {
      return build();
    } catch (const Cancelled&) {
      throw;
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const WallCrossing& crossing) {
      // (mitcad#7190) The walls of what the chain left in pieces cross each
      // other, and no cavity took them apart: the chain is why.
      if (!leftovers.empty()) {
        throw std::runtime_error(carried_error(crossing.what()));
      }
      throw;
    } catch (const detail::WallUnchecked&) {
      throw;
    } catch (const std::runtime_error& error) {
      // (Out of memory stays as it is.)
      if (std::string(error.what()).find("out of memory") != std::string::npos) {
        throw;
      }
      throw std::runtime_error(carried_error(error.what()));
    } catch (const Standard_Failure& error) {
      throw std::runtime_error(carried_error(error.what()));
    }
  };
  // (mitcad#7098) The failure this shell stands at while it goes on with
  // another way to build the wall, for a caller that gives the shell up at a
  // time limit before that way ends: in the words the shell would fail with.
  // Null where the failure is not said, or nothing would hear of it.
  NotedFailure noted;
  if (worded && cancel_source() != nullptr) {
    noted = [&](const std::string& failure) { note_failure(carried ? carried_error(failure) : failure); };
  }
  const GeomAbs_JoinType join = spec.rounded ? GeomAbs_Arc : GeomAbs_Intersection;
  if (!spec.own.empty()) {
    const std::set<int> removed = as_set(faces);
    const OwnOffsets own = own_offsets(body, spec, removed);
    return chained([&] {
      return detail::run("shell", [&] { return own_thickness_shell(feature, body, spec, removed, join, own, noted); });
    });
  }
  detail::shell_trace("a body of " + std::to_string(body.face_count()) + " faces, " +
                      std::to_string(as_set(faces).size()) + " of them removed");
  std::optional<TracedStep> whole;
  if (detail::shell_tracing()) {
    whole.emplace("the whole shell");
  }
  ShellMemory memory;
  ShapePtr shelled = chained([&] {
    return detail::run("shell", [&] {
      // Where the kernel's offset fails, the inside of the wall is the body
      // less a cavity: parts no thicker than the wall stay solid.
      const std::set<int> removed = as_set(faces);
      const auto inside_wall = [&](const Shape* outer, auto&& primary) {
        detail::clear_cavity_stop();
        // (mitcad#7190) The roundings the cavity would take away.
        std::vector<int> tight;
        try {
          return or_by_cavity(
              [&] {
                // (MITCAD_TEST_OCCT_CRASH="shell offset" crashes the kernel's
                // offset here, for the tests; "shell and cavity offsets" also
                // the cavity's first offset, shell_cavity.cpp.)
                ShapePtr wall = crash_as_failure([&] {
                  detail::crash_if_asked("shell offset");
                  detail::crash_if_asked("shell and cavity offsets");
                  return primary();
                });
                traced("the result's check", [&] {
                  // (mitcad#5367) An inside wall alone (no outward offset
                  // round it) refused where it is invalid is placed there.
                  if (outer == nullptr) {
                    detail::check_built_wall(detail::kSolidUnchecked,
                                             [&] { check_wall(wall, body, removed, spec.inside); });
                  } else {
                    check_shell(wall);
                  }
                  return true;
                });
                // (mitcad#6761) A wall whose faces cross each other passes
                // that check; the cavity is tried, and where it builds
                // nothing the shell says where they cross.
                traced("the check that the wall's faces do not cross", [&] {
                  check_faces_apart(feature, body, *wall, std::max(spec.inside, spec.outside));
                  return true;
                });
                traced("the walls' notes", [&] {
                  detail::note_missing_walls(feature, body, removed, spec.inside, *wall);
                  return true;
                });
                return wall;
              },
              [&] {
                if (!leftovers.empty()) {
                  detail::shell_trace("Tangent Chain took most of the body's faces and " + leftovers +
                                      ": the cavity is not tried");
                  return ShapePtr();
                }
                tight = detail::roundings_tighter_than_wall(body, removed, spec.inside);
                if (tight.size() > kMostRoundingsTakenAway) {
                  detail::shell_trace(std::to_string(tight.size()) +
                                      " roundings tighter than the wall: the cavity is not tried");
                  return ShapePtr();
                }
                return traced("the cavity",
                              [&] { return cavity_shell(feature, body, removed, spec.inside, join, outer); });
              },
              [&](const std::string& raised) { return shell_refusal(body, removed, raised); }, noted);
        } catch (const Cancelled&) {
          throw;
        } catch (const WallCrossing&) {
          throw;
        } catch (const detail::WallUnchecked&) {
          // (mitcad#6268) A wall was built and its check raised an error: the
          // body's corners and faces below are not why it is refused.
          throw;
        } catch (const std::runtime_error& error) {
          // (mitcad#5467) A failure that is not said is not put in words.
          if (!worded) {
            detail::shell_trace("this try's failure is not the one said: it is not put in words");
            throw;
          }
          // (mitcad#7190) What is said of these is that the chain took the
          // faces (carried_error). The words below would ask the kernel and
          // the cavity again whether Rounded builds the wall.
          if (!leftovers.empty()) {
            throw;
          }
          // (mitcad#7190) Nor for the roundings the cavity was not tried with.
          if (tight.size() > kMostRoundingsTakenAway) {
            throw std::runtime_error(many_roundings_error(body, tight, error.what()));
          }
          // (mitcad#6268) A check of the cavity's wall that raised an error,
          // read before the Rounded shell's own cavity, asked below, clears
          // it: said where nothing below says why the offset fails.
          const char* const unchecked = detail::cavity_stop().unchecked != nullptr ? detail::cavity_stop().unchecked
                                                                                   : detail::cavity_stop().checking;
          // A wall that fails where two kept faces meet only at a point at
          // an angle (a flat end at the tip between two roundings: Sharp
          // builds that tip since port patch 3740 and Rounded since port
          // patch 5510, so it fails there only where the kernel cannot):
          // said so in words (point_meeting_error, mitcad#3740).
          std::string at_point;
          try {
            at_point = point_meeting_error(body, removed, error_message(error.what()));
          } catch (const Standard_Failure&) {
            at_point.clear();
          }
          if (!at_point.empty()) {
            throw std::runtime_error(at_point);
          }
          // (mitcad#5367) A Rounded wall refused with no face or edge painted,
          // where faces narrower than the wall meet an inside edge, or faces
          // vanish in the wall: those faces painted (narrow_faces_refusal).
          // (mitcad#6761) Also where the kernel's wall came out closed over an
          // opening, which paints that opening alone: with port patch 6761 the
          // offset of a plate, a loft and a ball joined closes up at 2 mm, but
          // over the plate's open bottom; before, it did not close up, and
          // these faces were painted.
          const bool closed = closed_over_opening(error_message(error.what()));
          if (join == GeomAbs_Arc && spec.inside > 0.0 &&
              (closed || (kernel_wall_failure(error_message(error.what())) && !places_faces_or_edges(error.what())))) {
            std::string narrow;
            try {
              narrow = narrow_faces_refusal(body, removed, spec.inside, error.what());
            } catch (const Cancelled&) {
              throw;
            } catch (const Standard_OutOfMemory&) {
              throw;
            } catch (const Standard_Failure&) {
              narrow.clear();
            }
            if (!narrow.empty()) {
              detail::shell_trace(closed ? "the failure painted the opening; the faces that vanish in the wall are "
                                           "painted instead"
                                         : "the failure painted no face; the faces that vanish in the wall are "
                                           "painted instead");
              throw std::runtime_error(narrow);
            }
            // (mitcad#6761) Else, where the kernel's offset faces "do not
            // close up", the edges where they most likely do not.
            if (unchecked == nullptr && open_offset_unplaced(error.what())) {
              std::string fading;
              try {
                fading = fading_creases_refusal(body, removed, error.what());
              } catch (const Cancelled&) {
                throw;
              } catch (const Standard_OutOfMemory&) {
                throw;
              } catch (const Standard_Failure&) {
                fading.clear();
              }
              if (!fading.empty()) {
                throw std::runtime_error(fading);
              }
            }
          }
          // A sharp wall that fails where a corner of the body has no corner
          // of the inside of the wall to meet in: said so in words
          // (unmet_corner_error, mitcad#2699), and whether Rounded builds it.
          if (join != GeomAbs_Intersection) {
            if (unchecked != nullptr) {
              refuse_unchecked_cavity(unchecked, error.what());
            }
            throw;
          }
          std::string said;
          bool at_corner = false;
          try {
            // (A copy: the Rounded shell's own cavity, asked below, clears it.)
            const detail::CavityStop stop = detail::cavity_stop();
            // (mitcad#5367) The Rounded shell as it is built: the kernel's
            // wall, else the cavity (which leaves a face narrower than the
            // wall beside an edge the wall rounds solid with its part), so
            // that the message says Rounded builds the wall wherever it does.
            // (mitcad#6070) Its cavity goes on from what the Sharp one worked
            // out (ShellMemory): of its own it runs the kernel's Rounded
            // offsets only, and a "yes" is always a wall built and checked.
            const auto rounded_wall_builds = [&] {
              return builds([&] {
                const ShapePtr rounded = or_by_cavity(
                    [&] {
                      const ShapePtr wall = crash_as_failure([&] {
                        return removed.empty() ? offset_body(feature, body, -spec.inside, GeomAbs_Arc, true)
                                               : thick_solid(feature, body, removed, -spec.inside, GeomAbs_Arc);
                      });
                      check_result(wall, "the shell");
                      check_faces_apart(feature, body, *wall, spec.inside);
                      return wall;
                    },
                    [&] { return cavity_shell(feature, body, removed, spec.inside, GeomAbs_Arc, nullptr); },
                    [&](const std::string& raised) { return shell_refusal(body, removed, raised); });
                check_result(rounded, "the shell");
              });
            };
            const auto rounded_builds = [&] {
              return traced("whether Rounded builds the wall", rounded_wall_builds);
            };
            said = unmet_corner_error(body, removed, spec.inside, error_message(error.what()), stop, rounded_builds,
                                      &at_corner, noted);
          } catch (const Cancelled&) {
            throw;
          } catch (const Standard_OutOfMemory&) {
            throw;
          } catch (...) {
            said.clear();
            at_corner = false;
          }
          if (!said.empty() && at_corner && unmet_corner != nullptr) {
            *unmet_corner = true;
          }
          // (mitcad#5269) Else where an edge of the body, moved with the
          // wall, runs backwards: the inside of the wall would need faces and
          // edges the body does not have (turned_edge_error).
          if (said.empty()) {
            try {
              said = turned_edge_error(body, removed, spec.inside, error_message(error.what()));
            } catch (const Cancelled&) {
              throw;
            } catch (const Standard_OutOfMemory&) {
              throw;
            } catch (...) {
              said.clear();
            }
          }
          // (mitcad#6761) Else, where the kernel's offset faces "do not close
          // up" with nothing painted, where they most likely do not
          // (open_offset_refusal).
          if (said.empty() && unchecked == nullptr && spec.inside > 0.0 && open_offset_unplaced(error.what())) {
            try {
              said = open_offset_refusal(body, removed, spec.inside, error.what());
            } catch (const Cancelled&) {
              throw;
            } catch (const Standard_OutOfMemory&) {
              throw;
            } catch (...) {
              said.clear();
            }
          }
          if (said.empty()) {
            if (unchecked != nullptr) {
              refuse_unchecked_cavity(unchecked, error.what());
            }
            throw;
          }
          throw std::runtime_error(said);
        }
      };
      ShapePtr result;
      if (faces.empty()) {
        const ShapePtr outer =
            spec.outside > 0.0
                ? traced("the outward offset", [&] { return offset_body(feature, body, spec.outside, join, false); })
                : std::make_shared<Shape>(body);
        // (mitcad#5337) A closed sharp wall inside only, where an edge of
        // the body moved with the wall runs backwards and no way of the
        // body's own inward offset can follow it (lasting_turned_edge): the
        // geometry kernel's offset and the cavity of the body as it is are
        // not run (each of them failed there, the shell of a chamfered cone
        // with a chamfered notch on its rim running past two minutes); only
        // the cavity's ways that rebuild the body's edges are tried, and
        // where they build nothing the shell says why in a few seconds.
        if (spec.inside > 0.0 && spec.outside == 0.0 && join == GeomAbs_Intersection) {
          const std::optional<TurnedEdge> lasting =
              traced("the check for an edge that runs backwards",
                     [&] { return lasting_turned_edge(body, removed, spec.inside); });
          if (lasting) {
            if (detail::shell_tracing()) {
              std::string names;
              for (const int f : lasting->faces) {
                names += (names.empty() ? "" : " and ") + detail::primary_name(body, f);
              }
              detail::shell_trace("the edge between " + names +
                                  " runs backwards moved with the wall and no face there vanishes nor part stands "
                                  "there: the kernel's offset and the cavity of the body are not run");
            }
            ShapePtr rebuilt;
            try {
              rebuilt = traced("the cavity that rebuilds the body's edges", [&] {
                return crash_as_failure(
                    [&] { return cavity_shell(feature, body, removed, spec.inside, join, nullptr, true); });
              });
            } catch (const Cancelled&) {
              throw;
            } catch (const Standard_OutOfMemory&) {
              throw;
            } catch (const Standard_Failure& error) {
              detail::shell_trace(std::string("the cavity raised ") + typeid(error).name() + ": " + error.what());
            } catch (const std::runtime_error& error) {
              if (std::string(error.what()) != kOffsetCrashed) {
                throw;
              }
              detail::shell_trace("the cavity crashed");
            }
            if (rebuilt) {
              return rebuilt;
            }
            throw std::runtime_error(turned_edge_error(
                body, lasting,
                "the geometry kernel's offset keeps every edge of the body, and no part stands there to be "
                "hollowed alone"));
          }
        }
        if (spec.inside > 0.0) {
          return inside_wall(spec.outside > 0.0 ? outer.get() : nullptr, [&] {
            const ShapePtr inner =
                traced("the inward offset", [&] { return offset_body(feature, body, -spec.inside, join, true); });
            // An inside of the wall whose faces cross each other (the walls of
            // holes nearer to each other than twice the wall) passes the shape
            // check but makes no shell: the cavity takes it apart (mitcad#2968).
            const std::string crossing = traced("the inward offset's check that its faces do not cross", [&] {
              return detail::offset_crossing_error(feature, *inner);
            });
            if (!crossing.empty()) {
              throw WallCrossing(crossing);
            }
            // An inside of the wall that runs through the body's own faces
            // (the geometry kernel left out the wall of a hole that comes
            // nearer than the wall to a face it does not meet) is no shell
            // either: the cavity builds it (mitcad#2968).
            if (traced("the inward offset's check that it meets no face of the body",
                       [&] { return detail::offset_meets_body(body.occt(), inner->occt()); })) {
              throw std::runtime_error("shell failed; the inside of the wall would run through the body's faces "
                                       "where a face comes nearer than the wall to another face it does not meet");
            }
            return traced("the hollow body", [&] { return hollow(*outer, *inner); });
          });
        }
        result = hollow(*outer, *renamed_as_inner(feature, body));
      }
      // The kernel's wall of an open shell (faces removed), refused where its
      // inside crosses itself (the walls of holes nearer to each other than
      // twice the wall, each its own tube, the tubes crossing): it passes the
      // shape check but is no shell, as the inside of a closed shell's wall
      // is not; the cavity takes it apart (mitcad#2968). A cheap check: the
      // points halfway between faces nearer than twice the wall.
      const auto open_wall = [&] {
        const ShapePtr wall =
            traced("the thick solid", [&] { return thick_solid(feature, body, removed, -spec.inside, join); });
        const std::string crossing = traced("the thick solid's check that its inside does not cross itself", [&] {
          return detail::open_wall_crossing_error(body, removed, spec.inside, wall->occt());
        });
        if (!crossing.empty()) {
          throw WallCrossing(crossing);
        }
        // Nor one whose inside runs through a face of the body the kernel
        // left without an inside of its own (mitcad#6133): the cavity is
        // tried, and where it builds nothing the shell says where.
        const std::string through = traced("the thick solid's check that its inside meets no face of the body", [&] {
          return detail::wall_through_faces_error(feature, body, removed, *wall);
        });
        if (!through.empty()) {
          throw std::runtime_error(through);
        }
        return wall;
      };
      if (!faces.empty()) {
        if (spec.outside == 0.0) {
          return inside_wall(nullptr, open_wall);
        }
        if (spec.inside == 0.0) {
          result = thick_solid(feature, body, removed, spec.outside, join);
        } else {
          const ShapePtr inner = inside_wall(nullptr, open_wall);
          result = fuse_walls(*inner, *thick_solid(feature, body, removed, spec.outside, join));
          result->copy_notes(*inner);
        }
      }
      check_shell(result);
      check_faces_apart(feature, body, *result, std::max(spec.inside, spec.outside));
      return result;
    });
  });
  if (whole) {
    whole->done();
  }
  return shelled;
}

// The shell of `body`, tried again with a seam moved where it fails.
ShapePtr shell_with_seams_moved(const std::string& feature, const Shape& body, const ShellSpec& spec) {
  // (mitcad#4417) A cylinder or cone cut flat along its seam's line down to
  // a step keeps the seam below the step and the cut's edge on the same
  // line above it. The kernel's wall of that body failed with the top or
  // the cut face removed ("the offset faces do not close up"): the offsets
  // of the step and the cut face move their corner off the line, and the
  // wall's edges crossed the seam at the vertex the seam, the cut's edge
  // and the step's edges share. The same body with the seam turned away
  // from the cut (the same points, the faces' names kept) is shelled.
  // (mitcad#4662) Where that shell fails, the shell goes on as below; its
  // failure stands where all of them fail.
  // (mitcad#5467) Only the try whose failure stands puts it in words
  // (shell_built's `worded`): the tries after it pass theirs on as they
  // are, as they are dropped. Before, each failing Sharp try ran the
  // kernel's offset and every way of the cavity once more only to say
  // whether the Rounded shell type builds the wall, in words then dropped.
  // (mitcad#5954) A try that failed at a corner of three faces or more whose
  // surfaces, moved by the wall, have no point in common (said so in words,
  // unmet_corner_error) is not followed by the tries with seams moved: a move
  // of a seam keeps every point, every surface and every such corner of the
  // body, so the inside of a sharp wall has no corner there either way.
  // Before, a cone with a chamfered notch on its rim beside the seam line
  // was refused so after 15 s, and then shelled again with the seam turned
  // for 50 s more (the geometry kernel's offset and the cavity, each slower
  // on the turned seam) to the same refusal.
  bool unmet_corner = false;
  const auto at_unmet_corner = [&] {
    if (unmet_corner) {
      detail::shell_trace("the failure is a corner whose inside walls do not meet, wherever the seams lie: "
                          "no try with a seam moved");
    }
    return unmet_corner;
  };
  std::exception_ptr first;
  if (const ShapePtr away = detail::seams_moved_from_lone_edges(body)) {
    detail::shell_trace("a seam running on into an edge along its line moved away from it");
    try {
      return shell_built(feature, *away, spec, true, &unmet_corner);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::runtime_error& error) {
      detail::shell_trace(std::string("the shell with that seam moved failed: ") + error.what());
      first = std::current_exception();
      note_failure(error.what());
    }
    if (at_unmet_corner()) {
      std::rethrow_exception(first);
    }
  }
  // (mitcad#4662) A face round an axis whose own edges come within the
  // wall's thickness of its seam (a notch cut into a half torus's rim
  // beside the seam, or across it, splitting the seam in two): the
  // kernel's closed offset failed, the notch's wall growing across the
  // seam ("the offset faces do not close up"). Where the shell fails so,
  // it is built again on the same body with the seam turned a quarter turn
  // away from those edges and the rim edges that met at the old seam's end
  // joined, and two faces that the surface's period alone split at the
  // seam's line (a strip narrower than the wall between it and a notch)
  // made one (the same points, the faces' names kept); where that fails
  // too, the first failure stands.
  try {
    return shell_built(feature, body, spec, !first, &unmet_corner);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error& error) {
    if (!first) {
      first = std::current_exception();
      note_failure(error.what());
    }
    if (at_unmet_corner()) {
      std::rethrow_exception(first);
    }
    std::string moves;
    const ShapePtr away = detail::seams_moved_from_near_edges(body, std::max(spec.inside, spec.outside),
                                                              detail::shell_tracing() ? &moves : nullptr);
    if (!moves.empty()) {
      detail::shell_trace(moves);
    }
    if (!away) {
      std::rethrow_exception(first);
    }
    detail::shell_trace("the shell again with a seam that the face's own edges come near moved away from them");
    try {
      return shell_built(feature, *away, spec, false);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::runtime_error& again) {
      detail::shell_trace(std::string("the shell with the seam moved failed too: ") + again.what());
      std::rethrow_exception(first);
    }
  }
}

} // namespace

ShapePtr shell(const std::string& feature, const Shape& body, const ShellSpec& spec) {
  // (mitcad#7098) Once the shell ends, built or failed, what it noted on the
  // way (note_failure) is over.
  struct NotesOver {
    NotesOver() = default;
    NotesOver(const NotesOver&) = delete;
    NotesOver& operator=(const NotesOver&) = delete;
    ~NotesOver() { note_failure(std::string()); }
  };
  const NotesOver over;
  // (W-1030) The search for a seam to move lies outside the kernel's own
  // operation and takes a failure of the kernel's for "no seam to move".
  return detail::run_whole("shell", [&] { return shell_with_seams_moved(feature, body, spec); });
}

namespace {

// The kernel's draft failing without saying why.
constexpr const char* kNeighboursCannotFollow = "draft failed; the neighboring faces cannot follow the drafted faces";
// Its words go on with why the way past a feature in the drafted faces'
// way fails too (draft_past_features's `why`; words, no name).
constexpr const char* kFeatureInTheWay = ", and a feature standing at their edge ";

// "15 degrees", or "a fraction of a degree": how far the line along `axis`
// runs off the pull direction.
std::string degrees_off(const gp_Dir& axis, const gp_Dir& pull) {
  const double off = std::acos(std::min(1.0, std::abs(axis.Dot(pull)))) * 90.0 / kHalfPi;
  if (off < 0.5) {
    return "a fraction of a degree";
  }
  char text[32];
  std::snprintf(text, sizeof text, "%.0f degrees", off);
  return text;
}

// Why the geometry kernel's draft cannot tilt the face in the pull
// direction about the fixed plane, in words for the person (what limits it,
// the alignment it needs and the fixed plane that would draft it;
// mitcad#3597), or nothing where it can, or where only the kernel can tell
// (a free-form face). The kernel tilts a plane about its line on the fixed
// plane, a cone only about its own axis, and a cylinder or an extruded side
// from its section by the fixed plane where it runs within 45 degrees of
// the pull direction (port patch 3597, detail::kSideAlongPull); it refuses
// the others without saying why.
std::optional<std::string> cannot_tilt(const TopoDS_Face& face, const gp_Dir& pull, const gp_Pln& neutral) {
  const BRepAdaptor_Surface surface(face, false);
  switch (surface.GetType()) {
  case GeomAbs_Plane:
    if (surface.Plane().Axis().Direction().IsParallel(neutral.Axis().Direction(), Precision::Angular())) {
      return std::string("; the face is parallel to the fixed plane, so the draft has no line on the fixed plane "
                         "to tilt it about");
    }
    return std::nullopt;
  case GeomAbs_Cylinder: {
    const gp_Dir axis = surface.Cylinder().Axis().Direction();
    if (std::abs(axis.Dot(pull)) > detail::kSideAlongPull) {
      return std::nullopt;
    }
    return "; the face is a cylinder whose axis runs " + degrees_off(axis, pull) +
           " off the pull direction, and the draft tilts a cylinder only when its axis runs within 45 degrees of "
           "the pull direction; a fixed plane square to the cylinder's axis drafts it";
  }
  case GeomAbs_Cone: {
    const gp_Dir axis = surface.Cone().Axis().Direction();
    if (std::abs(axis.Dot(pull)) > 1.0 - Precision::Angular()) {
      return std::nullopt;
    }
    return "; the face is a cone whose axis runs " + degrees_off(axis, pull) +
           " off the pull direction, and the draft tilts a cone only about its own axis; a fixed plane square to "
           "the cone's axis drafts it";
  }
  case GeomAbs_SurfaceOfExtrusion: {
    const gp_Dir along = surface.Direction();
    if (std::abs(along.Dot(pull)) > detail::kSideAlongPull) {
      return std::nullopt;
    }
    return "; the face is extruded along a direction " + degrees_off(along, pull) +
           " off the pull direction, and the draft tilts an extruded face only when it runs within 45 degrees of "
           "the pull direction; a fixed plane square to that direction drafts it";
  }
  case GeomAbs_BSplineSurface: {
    // An extruded side as a file stores it (mitcad#4457, port patch 4457):
    // tilted as the extrusion it is, by the same 45 degree rule. A face
    // extruded along no direction is the kernel's to refuse.
    const std::vector<gp_Dir> directions = detail::bspline_extrusion_directions(face);
    if (directions.empty()) {
      return std::nullopt;
    }
    const gp_Dir* nearest = &directions.front();
    for (const gp_Dir& along : directions) {
      if (std::abs(along.Dot(pull)) > std::abs(nearest->Dot(pull))) {
        nearest = &along;
      }
    }
    if (std::abs(nearest->Dot(pull)) > detail::kSideAlongPull) {
      return std::nullopt;
    }
    return "; the face is extruded along a direction " + degrees_off(*nearest, pull) +
           " off the pull direction, and the draft tilts an extruded face only when it runs within 45 degrees of "
           "the pull direction; a fixed plane square to that direction drafts it";
  }
  default:
    return std::nullopt;
  }
}

// The curve that an edge of a seam has in a face for its other side, where the
// face uses the edge once (a split along the seam of a cylinder leaves each
// half's edge so), after the kernel's draft moved the edge along the face's
// unchanged surface. Where the edge's range changes, by as little as a
// rounding, the kernel makes the curve that the face uses anew and puts a line
// of no meaning in place of the other: the drafted half was not valid (W-372).
// The other is the one used, as far from it as on `body`; both are kept, since
// the halves lie on one surface and are joined again.
void unused_seam_curves_with_their_edges(BRepOffsetAPI_DraftAngle& maker, const Shape& body) {
  for (int i = 0; i < body.face_count(); ++i) {
    const TopoDS_Face face = TopoDS::Face(body.face(i).Oriented(TopAbs_FORWARD));
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(it.Current());
      if (!BRep_Tool::IsClosed(edge, face) || BRepTools::IsReallyClosed(edge, face)) {
        continue;
      }
      const TopoDS_Shape moved = maker.ModifiedShape(edge);
      const TopoDS_Shape image = maker.ModifiedShape(face);
      if (moved.IsNull() || moved.IsSame(edge) || image.IsNull() || image.ShapeType() != TopAbs_FACE) {
        continue;
      }
      const TopoDS_Face on = TopoDS::Face(image.Oriented(TopAbs_FORWARD));
      TopLoc_Location before;
      TopLoc_Location after;
      if (BRep_Tool::Surface(face, before) != BRep_Tool::Surface(on, after) || before != after) {
        continue;
      }
      double first = 0.0;
      double last = 0.0;
      const gp_Pnt2d used = BRep_Tool::CurveOnSurface(edge, face, first, last)->Value(first);
      const gp_Pnt2d other =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), face, first, last)->Value(first);
      for (TopExp_Explorer held(on, TopAbs_EDGE); held.More(); held.Next()) {
        const TopoDS_Edge now = TopoDS::Edge(held.Current());
        if (!now.IsSame(moved) || !BRep_Tool::IsClosed(now, on)) {
          continue;
        }
        const occ::handle<Geom2d_Curve> own = BRep_Tool::CurveOnSurface(now, on, first, last);
        const occ::handle<Geom2d_Curve> across =
            occ::down_cast<Geom2d_Curve>(own->Translated(gp_Vec2d(used, other)));
        const bool forward = now.Orientation() == TopAbs_FORWARD;
        BRep_Builder().UpdateEdge(now, forward ? own : across, forward ? across : own, on, 0.0);
        break;
      }
    }
  }
}

// Drafts the faces of the body in the pull direction, each about its own
// neutral plane (`neutrals`, one per face: the fixed plane, or the plane
// through a face's fixed edge, mitcad#2834).
ShapePtr draft_faces(const Shape& body, const std::vector<int>& faces, const std::vector<gp_Pln>& neutrals,
                     const gp_Dir& pull, double angle, bool tangent_chain) {
  BRepOffsetAPI_DraftAngle maker(body.occt());
  const std::set<int> selected(faces.begin(), faces.end());
  // The faces drafted so far, the tangent ones OCCT adds included.
  std::set<int> drafted;
  for (std::size_t i = 0; i < faces.size(); ++i) {
    const int f = faces[i];
    if (drafted.count(f) > 0) {
      continue;
    }
    const TopoDS_Face& face = body.face(f);
    const std::string name = detail::primary_name(body, f);
    const gp_Pln& neutral = neutrals[i];
    // The kernel drafts the face and its tangent chain with it, and refuses
    // a face it cannot tilt without saying which or why: the faces are
    // checked first, and a refusal says in words what limits the draft, on
    // the face that limits it (mitcad#3597). A std::runtime_error as the
    // kernel's refusal, so that the draft still tries its way past the
    // cut-outs and features in the faces' way.
    const std::vector<int> chain = detail::tangent_closure(body, {f});
    for (int index : chain) {
      if (const std::optional<std::string> why = cannot_tilt(body.face(index), pull, neutral)) {
        const std::string limiting = detail::primary_name(body, index);
        throw std::runtime_error(
            face_error(limiting, "draft failed on a face" + *why, "draft failed on face " + limiting + *why));
      }
    }
    step(face_error(name, "draft failed on a face", "draft failed on face " + name),
         [&] { maker.Add(face, pull, angle, neutral, true); });
    if (!maker.AddDone()) {
      const std::string why = "; only planar, cylindrical and conical faces and sides extruded within 45 degrees "
                              "of the pull direction can be drafted, and the fixed plane must cross them";
      throw std::runtime_error(face_error(name, "draft failed on a face" + why, "draft failed on face " + name + why));
    }
    // OCCT drafts the tangent neighbours along.
    for (int index : chain) {
      drafted.insert(index);
      if (!tangent_chain && selected.count(index) == 0) {
        const std::string why = " is tangent to a drafted face; without a tangent chain only the selected faces "
                                "would be drafted, but the geometry kernel always drafts the whole chain";
        const std::string tangent = detail::primary_name(body, index);
        throw std::invalid_argument(
            face_error(tangent, "unsupported: a face" + why, "unsupported: face " + tangent + why));
      }
    }
  }
  step("draft failed", [&] { detail::build(maker); });
  if (!maker.IsDone()) {
    if (detail::draft_tracing()) {
      const Draft_ErrorStatus status = maker.Status();
      const char* const why = status == Draft_FaceRecomputation     ? "a face could not be made again"
                              : status == Draft_EdgeRecomputation   ? "an edge could not be made again"
                              : status == Draft_VertexRecomputation ? "a vertex could not be made again"
                                                                    : "failed without a status";
      detail::trace_failed_draft(body, faces, neutrals, pull, angle, why, maker.ProblematicShape(), TopoDS_Shape());
    }
    throw std::runtime_error(kNeighboursCannotFollow);
  }
  step("draft", [&] { unused_seam_curves_with_their_edges(maker, body); });
  // A drafted cylinder or cone whose apex lies within the face (mitcad#2982):
  // the kernel takes the drafted radius's size where it comes out negative,
  // so the face would run through the apex and widen again (an hourglass).
  for (const int f : drafted) {
    const TopoDS_Shape image = step("draft", [&] { return maker.ModifiedShape(body.face(f)); });
    if (image.IsNull() || image.ShapeType() != TopAbs_FACE) {
      continue;
    }
    const TopoDS_Face& drafted_face = TopoDS::Face(image);
    const BRepAdaptor_Surface surface(drafted_face, false);
    if (surface.GetType() != GeomAbs_Cone) {
      continue;
    }
    const gp_Cone cone = surface.Cone();
    const gp_Ax1 axis = cone.Axis();
    const auto along = [&axis](const gp_Pnt& p) { return gp_Vec(axis.Location(), p).Dot(gp_Vec(axis.Direction())); };
    // The face's extent along the axis, from points along its edges.
    double low = std::numeric_limits<double>::max();
    double high = -std::numeric_limits<double>::max();
    for (TopExp_Explorer e(drafted_face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      for (const double t : {0.0, 0.25, 0.5, 0.75, 1.0}) {
        const double at =
            along(curve.Value(curve.FirstParameter() + t * (curve.LastParameter() - curve.FirstParameter())));
        low = std::min(low, at);
        high = std::max(high, at);
      }
    }
    const double apex = along(cone.Apex());
    if (apex > low + kTolerance && apex < high - kTolerance) {
      const std::string name = detail::primary_name(body, f);
      const std::string why = "; at this angle the face narrows to a point before it ends";
      throw std::invalid_argument(face_error(name, "draft failed on a face" + why, "draft failed on face " + name + why));
    }
  }
  // The modifier rebuilds every face it touches; ModifiedShape gives the image.
  detail::FaceNamer namer(maker.Shape());
  // Images that are no face of the result, with their names.
  std::vector<Shape::NamedFace> outside;
  for (int i = 0; i < body.face_count(); ++i) {
    const TopoDS_Shape image = step("draft", [&] { return maker.ModifiedShape(body.face(i)); });
    add_names(namer, image, body.face_names(i));
    if (!body.face_names(i).empty() && image.ShapeType() == TopAbs_FACE && !namer.contains(image)) {
      outside.push_back({image, body.face_names(i)});
    }
  }
  // After it has reported the images, the draft splits the edges of a face
  // where its seam crosses another of its wires and copies the faces with
  // those edges (a drafted cylinder that became a cone, OCCT's CorrectWires);
  // ModifiedShape still gives the faces before that copy, so the copies kept
  // no name, and a sketch or a pick could no longer find them (mitcad#2351).
  // The copies lie exactly in the images they were made of: each face
  // without a name takes the names of the image it lies in.
  if (!outside.empty()) {
    BRep_Builder builder;
    TopoDS_Compound images;
    builder.MakeCompound(images);
    for (const Shape::NamedFace& face : outside) {
      builder.Add(images, face.face);
    }
    namer.carry_by_containment(Shape(images, outside), kTolerance);
  }
  namer.finish();
  return namer.shape();
}

// The faces of the shape the references resolve to, if any.
std::vector<int> faces_in(const Shape& shape, const std::vector<std::string>& references) {
  std::vector<int> faces;
  for (const std::string& reference : references) {
    for (int f : shape.find_faces(reference)) {
      if (std::find(faces.begin(), faces.end(), f) == faces.end()) {
        faces.push_back(f);
      }
    }
  }
  return faces;
}

// Merges the pieces a split left of a name of the original body back into
// the name where one face holds them all again ("X#0", "X#1" -> "X").
ShapePtr join_pieces(const Shape& shape, const Shape& original) {
  std::set<std::string> before;
  for (int i = 0; i < original.face_count(); ++i) {
    before.insert(original.face_names(i).begin(), original.face_names(i).end());
  }
  // The name a piece name comes from, or empty.
  const auto base = [&before](const std::string& name) {
    const std::size_t mark = name.rfind('#');
    if (mark == std::string::npos || name.find_first_of(")]}", mark) != std::string::npos ||
        before.count(name.substr(0, mark)) == 0) {
      return std::string();
    }
    return name.substr(0, mark);
  };
  std::map<std::string, std::vector<int>> holders; // base name -> faces holding a piece
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& name : shape.face_names(i)) {
      if (!base(name).empty()) {
        holders[base(name)].push_back(i);
      }
    }
  }
  detail::FaceNamer namer(shape.occt());
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& name : shape.face_names(i)) {
      const std::size_t mark = name.rfind('#');
      std::string kept = name;
      if (!base(name).empty()) {
        const std::vector<int>& faces = holders[name.substr(0, mark)];
        if (std::all_of(faces.begin(), faces.end(), [i](int f) { return f == i; })) {
          kept = name.substr(0, mark);
        }
      }
      namer.add(shape.face(i), kept);
    }
  }
  namer.finish();
  return namer.shape();
}

// The faces of a draft about fixed edges (mitcad#2834) and each one's
// neutral plane: the plane through its fixed edge's line whose normal is
// the pull direction's part across the edge. OCCT turns a planar face about
// the line where it meets its neutral plane, the fixed edge, until it makes
// the draft angle with the pull direction; the edge may lie at any height
// and need not run square to the pull direction.
std::pair<std::vector<int>, std::vector<gp_Pln>> fixed_edge_planes(const Shape& body, const DraftSpec& spec,
                                                                   const gp_Dir& pull) {
  if (spec.fixed_edges.size() != spec.faces.size()) {
    throw std::invalid_argument("a draft about fixed edges needs one fixed edge for each drafted face");
  }
  if (spec.angle2) {
    throw std::invalid_argument("a draft about fixed edges has one angle");
  }
  std::vector<int> faces;
  std::vector<gp_Pln> neutrals;
  for (std::size_t i = 0; i < spec.faces.size(); ++i) {
    const std::string& name = spec.fixed_edges[i];
    const std::vector<int> edges = body.find_edges(name);
    if (edges.empty()) {
      throw std::invalid_argument(no_edge_error(name));
    }
    const std::vector<int> own = detail::resolve_faces(body, {spec.faces[i]}, "faces to draft");
    // The edge (or a piece of it) lies on the face.
    const bool on_face = std::any_of(own.begin(), own.end(), [&](int f) {
      for (TopExp_Explorer it(body.face(f), TopAbs_EDGE); it.More(); it.Next()) {
        for (int e : edges) {
          if (it.Current().IsSame(body.edge(e))) {
            return true;
          }
        }
      }
      return false;
    });
    if (!on_face) {
      throw std::invalid_argument(edge_error(name, "a fixed edge of the draft does not lie on its drafted face",
                                             "fixed edge " + name + " does not lie on face " + spec.faces[i]));
    }
    const BRepAdaptor_Curve curve(body.edge(edges.front()));
    if (curve.GetType() != GeomAbs_Line) {
      throw std::invalid_argument(edge_error(name, "a fixed edge of the draft must be straight",
                                             "fixed edge " + name + " must be straight"));
    }
    const gp_Lin line = curve.Line();
    const gp_Vec along(line.Direction());
    const gp_Vec across = gp_Vec(pull) - along * along.Dot(gp_Vec(pull));
    if (across.Magnitude() < 1.0e-6) {
      throw std::invalid_argument(edge_error(name, "a fixed edge of the draft runs along the pull direction",
                                             "fixed edge " + name + " runs along the pull direction"));
    }
    const gp_Pln neutral(line.Location(), gp_Dir(across));
    for (int f : own) {
      if (std::find(faces.begin(), faces.end(), f) == faces.end()) {
        faces.push_back(f);
        neutrals.push_back(neutral);
      }
    }
  }
  return {faces, neutrals};
}

// How far a draft about the fixed plane at `angle` can move a face of the
// body: the farthest corner of its box from the plane, times the angle's
// tangent (mitcad#3080).
double draft_reach(const Shape& body, const gp_Pln& neutral, double angle) {
  Bnd_Box box;
  BRepBndLib::Add(body.occt(), box);
  if (box.IsVoid()) {
    return kTolerance;
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  double farthest = 0.0;
  for (const double x : {x0, x1}) {
    for (const double y : {y0, y1}) {
      for (const double z : {z0, z1}) {
        farthest = std::max(farthest, neutral.Distance(gp_Pnt(x, y, z)));
      }
    }
  }
  return farthest * std::tan(std::abs(angle)) + kTolerance;
}

// How far an edge may lie from a face's seam and still run along it: the
// noise of the booleans that made it (mitcad#3724: a hole whose wall
// reaches the outline 1e-5 past its closing point leaves its edge on the
// seam, or 0.1 to 0.4 micrometres beside it).
constexpr double kAlongSeam = 1.0e-3;

// The feature named in a face name ("F4" of "F4:side0"), or empty.
std::string feature_named(const std::string& name) {
  const std::size_t colon = name.find(':');
  return colon == std::string::npos ? std::string() : name.substr(0, colon);
}

// Whether the edge runs along the line where the face's surface closes on
// itself (its seam: the closing point of an extruded closed outline, the
// seam of a cylinder or cone), within kAlongSeam at its ends and between.
bool along_seam(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  if (BRep_Tool::Degenerated(edge)) {
    return false;
  }
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return false;
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  surface->Bounds(u0, u1, v0, v1);
  std::vector<occ::handle<Geom_Curve>> seams;
  if (surface->IsUClosed() && !Precision::IsInfinite(u0)) {
    seams.push_back(surface->UIso(u0));
  }
  if (surface->IsVClosed() && !Precision::IsInfinite(v0)) {
    seams.push_back(surface->VIso(v0));
  }
  const BRepAdaptor_Curve curve(edge);
  for (const occ::handle<Geom_Curve>& seam : seams) {
    if (seam.IsNull()) {
      continue;
    }
    bool along = true;
    for (int k = 0; k <= 4 && along; ++k) {
      const gp_Pnt point =
          curve.Value(curve.FirstParameter() + k * (curve.LastParameter() - curve.FirstParameter()) / 4.0);
      GeomAPI_ProjectPointOnCurve projection(point, seam);
      along = projection.NbPoints() > 0 && projection.LowerDistance() <= kAlongSeam;
    }
    if (along) {
      return true;
    }
  }
  return false;
}

// Refuses in words a draft that failed where a feature's face meets a
// face the draft tilts along that face's seam (mitcad#3724). A hole drilled
// beside a closed outline's closing point, its wall reaching just past the
// outline there, breaks out through the side in a slit whose edge lies on
// the side's seam. Tilted, the side moves into the hole and the slit
// widens to both sides of the seam: the corner where the seam, the slit's
// edge and the hole's floor meet would have to become two corners, and a
// draft keeps the body's edges and corners, so the geometry kernel's draft
// gives an invalid body. Taking the feature away to draft the body without
// it failed as well (the caller's ways past features) before this is asked.
// Returns where no such edge is found.
void refuse_feature_on_seam(const Shape& body, const std::vector<int>& tilted) {
  const std::set<int> moved(tilted.begin(), tilted.end());
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> at = body.edge_faces(e);
    if (at[0] < 0 || at[1] < 0 || at[0] == at[1] || (moved.count(at[0]) > 0) == (moved.count(at[1]) > 0)) {
      continue;
    }
    const int face = moved.count(at[0]) > 0 ? at[0] : at[1];
    const int other = face == at[0] ? at[1] : at[0];
    // A face of another feature than the tilted face's.
    std::set<std::string> own;
    for (const std::string& name : body.face_names(face)) {
      own.insert(feature_named(name));
    }
    const NameList& names = body.face_names(other);
    if (names.empty() || std::any_of(names.begin(), names.end(), [&own](const std::string& name) {
          return own.count(feature_named(name)) > 0;
        })) {
      continue;
    }
    if (!along_seam(body.edge(e), body.face(face))) {
      continue;
    }
    const std::string said =
        "draft failed; a feature's edge runs along the line where a drafted face closes on itself, so the draft "
        "would have to split the corner there in two, and a draft keeps the body's edges and corners; move the "
        "feature off that line, or start the face's outline elsewhere";
    const std::string& edge = body.edge_name(e);
    const std::string seam = "; the draft would have to split the corner there in two, and a draft keeps the "
                             "body's edges and corners";
    if (edge.empty()) {
      throw std::runtime_error(placed_error(said, "draft failed; an edge of feature " + feature_named(names.front()) +
                                                      " runs along the seam of face " +
                                                      detail::primary_name(body, face) + seam));
    }
    throw std::runtime_error(edge_error(edge, said,
                                        "draft failed; edge " + edge + " of feature " + feature_named(names.front()) +
                                            " runs along the seam of face " + detail::primary_name(body, face) +
                                            seam));
  }
}

// How far past the free-form face's own end the drafted face meets it, mm
// (mitcad#4499): where `edge` runs along a bound of the free-form (B-spline
// or Bezier) or swept (revolution, extrusion) surface of `face` (the face
// reaches the surface's own end there: a sweep's or a loft's top at its
// side, a nose turned from the profile's arc, its curve on the face at the
// bound at seven points, a bound where the surface neither closes nor
// repeats) and `drafted`, the face across the edge, is tilted by `angle`
// about `neutral` in the pull direction. At each point p of the edge the
// surface runs on past the bound along its tangent w across it; the drafted
// face's outward normal becomes cos(angle) n + sin(angle) pull (n its
// normal made square to the pull), and it stays on its line on the fixed
// plane, so p lies h sin(angle) outside it (h: p's height above the fixed
// plane along the pull), and the line p + s w meets it at
// s = -h sin(angle) / (w . n'). The largest s; nothing where the edge is on
// no such bound.
std::optional<double> past_free_form_end(const TopoDS_Edge& edge, const TopoDS_Face& face, const TopoDS_Face& drafted,
                                         const gp_Dir& pull, double angle, const gp_Pln& neutral) {
  if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face)) {
    return std::nullopt;
  }
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (surface.IsNull()) {
    return std::nullopt;
  }
  if (const auto trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  if (!surface->IsKind(STANDARD_TYPE(Geom_BSplineSurface)) && !surface->IsKind(STANDARD_TYPE(Geom_BezierSurface)) &&
      !surface->IsKind(STANDARD_TYPE(Geom_SurfaceOfRevolution)) &&
      !surface->IsKind(STANDARD_TYPE(Geom_SurfaceOfLinearExtrusion))) {
    return std::nullopt;
  }
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
  double drafted_first = 0.0;
  double drafted_last = 0.0;
  const occ::handle<Geom2d_Curve> on_drafted =
      BRep_Tool::CurveOnSurface(edge, drafted, drafted_first, drafted_last);
  const occ::handle<Geom_Surface> drafted_surface = BRep_Tool::Surface(drafted);
  if (curve.IsNull() || on_drafted.IsNull() || drafted_surface.IsNull()) {
    return std::nullopt;
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  surface->Bounds(u0, u1, v0, v1);
  const GeomAdaptor_Surface adaptor(surface);
  const double tolerance = std::max(BRep_Tool::Tolerance(edge), Precision::Confusion());
  const double u_resolution = adaptor.UResolution(tolerance);
  const double v_resolution = adaptor.VResolution(tolerance);
  const bool u_open = !detail::ends_meet(surface, true);
  const bool v_open = !detail::ends_meet(surface, false);
  constexpr int kSamples = 7;
  std::array<bool, 4> on = {u_open, u_open, v_open, v_open};
  for (int i = 0; i < kSamples; ++i) {
    const gp_Pnt2d p = curve->Value(first + (last - first) * i / (kSamples - 1));
    on[0] = on[0] && std::abs(p.X() - u0) <= u_resolution;
    on[1] = on[1] && std::abs(p.X() - u1) <= u_resolution;
    on[2] = on[2] && std::abs(p.Y() - v0) <= v_resolution;
    on[3] = on[3] && std::abs(p.Y() - v1) <= v_resolution;
  }
  const auto bound = std::find(on.begin(), on.end(), true);
  if (bound == on.end()) {
    return std::nullopt;
  }
  const auto side = static_cast<int>(bound - on.begin());
  // (The surfaces come placed where the faces are.)
  const bool reversed = drafted.Orientation() == TopAbs_REVERSED;
  double furthest = -std::numeric_limits<double>::infinity();
  for (int i = 0; i < kSamples; ++i) {
    const double t = static_cast<double>(i) / (kSamples - 1);
    const gp_Pnt2d uv = curve->Value(first + (last - first) * t);
    gp_Pnt p;
    gp_Vec du;
    gp_Vec dv;
    surface->D1(uv.X(), uv.Y(), p, du, dv);
    gp_Vec w = side < 2 ? du : dv;
    if (side == 0 || side == 2) {
      w.Reverse();
    }
    const gp_Pnt2d at = on_drafted->Value(drafted_first + (drafted_last - drafted_first) * t);
    gp_Pnt q;
    gp_Vec qu;
    gp_Vec qv;
    drafted_surface->D1(at.X(), at.Y(), q, qu, qv);
    gp_Vec n = qu.Crossed(qv);
    if (reversed) {
      n.Reverse();
    }
    // The normal square to the pull.
    n -= gp_Vec(pull) * n.Dot(gp_Vec(pull));
    if (w.Magnitude() <= gp::Resolution() || n.Magnitude() <= gp::Resolution()) {
      continue;
    }
    w.Normalize();
    n.Normalize();
    const gp_Vec tilted = n * std::cos(angle) + gp_Vec(pull) * std::sin(angle);
    const double across = w.Dot(tilted);
    if (std::abs(across) < 1.0e-3) {
      continue;
    }
    const double h = gp_Vec(neutral.Location(), p).Dot(gp_Vec(pull));
    furthest = std::max(furthest, -h * std::sin(angle) / across);
  }
  if (!std::isfinite(furthest)) {
    return std::nullopt;
  }
  return furthest;
}

// Refuses in words, on the face that limits it, a draft the geometry
// kernel could not make where a drafted face leans out past the end of a
// free-form face the draft keeps (mitcad#4499): the drafted face meets the
// free-form face only past its end, where the kernel continues it straight
// on along its tangents (port patch 4499); where even the continued face
// does not meet the drafted face, the draft cannot close the body there.
// Asked after the ways past cut-outs and features failed too. Returns where
// no such face is found. `named`: the body the faces are named in, where
// `body` is a piece of it (a half the Two Sides and Symmetric drafts split
// off, mitcad#4642): a face cut in two there is named by the original face
// it is a piece of, so that the view marks the face of the drafted body.
void refuse_free_form_neighbour(const Shape& body, const std::vector<int>& tilted, const gp_Dir& pull, double angle,
                                const gp_Pln& neutral, const Shape* named = nullptr) {
  // The face's name in `named`: its own where `named` has it, else the
  // name of the face it is a piece of ("X#0" -> "X"), else its own.
  const auto name_of = [&](int face) {
    const std::string own = detail::primary_name(body, face);
    if (named == nullptr) {
      return own;
    }
    for (const std::string& name : body.face_names(face)) {
      if (!named->find_faces(name).empty()) {
        return name;
      }
      const std::size_t mark = name.rfind('#');
      if (mark != std::string::npos && name.find_first_of(")]}", mark) == std::string::npos &&
          !named->find_faces(name.substr(0, mark)).empty()) {
        return name.substr(0, mark);
      }
    }
    return own;
  };
  const std::set<int> moved(tilted.begin(), tilted.end());
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> at = body.edge_faces(e);
    if (at[0] < 0 || at[1] < 0 || at[0] == at[1] || (moved.count(at[0]) > 0) == (moved.count(at[1]) > 0)) {
      continue;
    }
    const int face = moved.count(at[0]) > 0 ? at[0] : at[1];
    const int other = face == at[0] ? at[1] : at[0];
    const std::optional<double> past =
        past_free_form_end(body.edge(e), body.face(other), body.face(face), pull, angle, neutral);
    if (!past || *past <= Precision::Confusion()) {
      continue;
    }
    const std::string why = "; the drafted face beside it leans out past the end of this curved face, and continued "
                            "past its end the curved face does not meet the drafted face; draft by a smaller angle "
                            "or the other way";
    const std::string limiting = name_of(other);
    throw std::runtime_error(face_error(limiting, "draft failed on a face" + why,
                                        "draft failed on face " + limiting + " beside drafted face " +
                                            name_of(face) + why));
  }
}

// Move Parting Line (mitcad#5972): the plane parallel to the fixed plane
// `neutral` through the farthest point of the faces along `pull`, which a
// side's faces turn about so that they keep their size at that far end and
// lean out towards the fixed plane. The faces' extent from their edges'
// exact bounds in a frame whose z axis is the pull direction (as
// extent_along measures a planar face, mitcad#2382), all of them together:
// one hinge for the side, so that its faces stay flush where they meet.
gp_Pln far_end_plane(const Shape& body, const std::vector<int>& faces, const gp_Pln& neutral, const gp_Dir& pull) {
  gp_Trsf into_frame;
  into_frame.SetTransformation(gp_Ax3(neutral.Location(), pull));
  Bnd_Box box;
  for (const int f : faces) {
    BRepBndLib::AddOptimal(body.face(f).Moved(TopLoc_Location(into_frame)), box, false, false);
  }
  if (box.IsVoid()) {
    throw std::runtime_error("draft failed; the faces to draft have no extent along the pull direction");
  }
  double xmin = 0.0, ymin = 0.0, zmin = 0.0, xmax = 0.0, ymax = 0.0, zmax = 0.0;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  return gp_Pln(neutral.Location().Translated(gp_Vec(pull) * zmax), neutral.Axis().Direction());
}

// The faces a Move Parting Line draft on both sides leaves in the fixed
// plane where its sides grew by different amounts (mitcad#5972): what is
// left there of the faces the split at the plane made (`<feature>:split`),
// named `<feature>:step` (several pieces numbered "#k").
ShapePtr name_steps(const Shape& shape, const std::string& feature) {
  const std::string split = feature + ":split";
  detail::FaceNamer namer(shape.occt());
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& name : shape.face_names(i)) {
      const bool step = name.compare(0, split.size(), split) == 0 &&
                        (name.size() == split.size() || name[split.size()] == '(' || name[split.size()] == '#');
      namer.add(shape.face(i), step ? feature + ":step" : name);
    }
  }
  namer.finish();
  return namer.shape();
}

// A draft whose result the checker refuses (mitcad#6375): what() is
// check_result's text, by which the draft's ways past what stops it know
// the failure; `said` is what the person reads where none of them helps,
// the face marked.
struct InvalidDraft : std::runtime_error {
  InvalidDraft(const std::string& text, std::string words) : std::runtime_error(text), said(std::move(words)) {}
  std::string said;
};

// The words for a draft of `tilted` faces of `body` whose result `made` the
// checker refuses with `finding`: on the face of the body the finding is
// about, a tilted one before the face beside it.
std::string invalid_draft_words(const Shape& body, const std::vector<int>& tilted, const Shape& made,
                                const detail::CheckFinding& finding) {
  const std::set<int> moved(tilted.begin(), tilted.end());
  // The faces of the result the finding is about or that hold its edge or
  // vertex, by their names on the body.
  int limiting = -1;
  const TopoDS_Shape found = finding.face().IsNull() ? finding.shape : finding.face();
  const bool local = !found.IsNull() && found.ShapeType() >= TopAbs_FACE;
  for (int i = 0; local && i < made.face_count(); ++i) {
    bool holds = made.face(i).IsSame(found);
    for (TopExp_Explorer it(made.face(i), found.ShapeType()); it.More() && !holds; it.Next()) {
      holds = it.Current().IsSame(found);
    }
    const std::string name = holds ? detail::primary_name(made, i) : std::string();
    if (name.empty()) {
      continue;
    }
    for (const int f : body.find_faces(name)) {
      if (limiting < 0 || (moved.count(f) > 0 && moved.count(limiting) == 0)) {
        limiting = f;
      }
    }
  }
  if (limiting < 0 && !tilted.empty()) {
    limiting = tilted.front();
  }
  const bool crossed = finding.status == BRepCheck_SelfIntersectingWire ||
                       finding.status == BRepCheck_IntersectingWires ||
                       finding.cause == BRepCheck_SelfIntersectingWire || finding.cause == BRepCheck_IntersectingWires;
  const std::string what = crossed ? "outline would cross itself" : "edges would no longer meet the faces round it";
  const std::string why =
      (limiting >= 0 && moved.count(limiting) > 0 ? "; tilted by this angle, the face's " + what
                                                  : "; with the faces beside it tilted by this angle, the face's " + what) +
      ", and a draft keeps the body's edges and corners; use a smaller angle, or another plane or pull direction";
  const std::string name = limiting >= 0 ? detail::primary_name(body, limiting) : std::string();
  return face_error(name, "draft failed on a face" + why, "draft failed on face " + name + why + finding.text);
}

// check_result of a draft of `body`, its refusal an InvalidDraft; the
// faces the draft tilts (`tilted_faces`) are asked for only then.
void check_draft(const ShapePtr& made, const Shape& body, const std::function<std::vector<int>()>& tilted_faces) {
  if (const std::optional<detail::CheckFinding> finding = detail::check_finding(made->occt())) {
    throw InvalidDraft(detail::invalid_error("the draft", *finding, detail::ExplainInvalid()),
                       invalid_draft_words(body, tilted_faces(), *made, *finding));
  }
  try {
    require_volume(made, "the draft");
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error& empty) {
    const std::string why = "; tilted by this angle, the face leaves nothing of the body; use a smaller angle, or "
                            "another plane or pull direction";
    const std::vector<int> tilted = tilted_faces();
    const std::string name = tilted.empty() ? std::string() : detail::primary_name(body, tilted.front());
    throw InvalidDraft(empty.what(),
                       face_error(name, "draft failed on a face" + why, "draft failed on face " + name + why));
  }
}

// draft_faces, and where the tilted faces meet at a face the draft leaves
// (a pyramid's or a roof's top, mitcad#8035), the draft that ends them in
// the point or the ridge there.
ShapePtr draft_or_meet(const Shape& body, const std::vector<int>& faces, const std::vector<gp_Pln>& neutrals,
                       const gp_Dir& pull, double angle, bool tangent_chain) {
  const std::optional<ShapePtr> met = detail::draft_to_meeting(
      body, faces, detail::draft_hinges(body, faces, neutrals), pull, angle,
      [&](const Shape& from, const std::vector<int>& own) {
        return draft_faces(from, own, neutrals, pull, angle, tangent_chain);
      });
  return met ? *met : draft_faces(body, faces, neutrals, pull, angle, tangent_chain);
}

// A draft at whose angle the faces round a face it leaves meet before they
// reach that face (mitcad#8035): refused with the largest angle that fits,
// whatever else stands in the draft's way.
struct TooSteepDraft : InvalidDraft {
  using InvalidDraft::InvalidDraft;
};

// Why a draft failed where the sides of a face it leaves meet before they
// reach that face, its text `failure`; none where that is not why.
std::optional<TooSteepDraft> too_steep(const Shape& body, const std::vector<int>& faces,
                                       const std::vector<gp_Pln>& neutrals, const gp_Dir& pull, double angle,
                                       const std::string& failure) {
  const std::optional<detail::SidesMeetTooSoon> soon =
      detail::sides_meet_too_soon(body, detail::draft_hinges(body, faces, neutrals), pull, angle);
  if (!soon) {
    return std::nullopt;
  }
  std::string why = "; tilted by this angle, the faces round it meet before they reach it; ";
  if (soon->largest) {
    // (Ten-thousandths of a degree, without zeros at the end.)
    char text[32];
    std::snprintf(text, sizeof text, "%.4f", *soon->largest);
    std::string degrees = text;
    degrees.erase(degrees.find_last_not_of('0') + 1);
    if (!degrees.empty() && (degrees.back() < '0' || degrees.back() > '9')) {
      degrees.pop_back();
    }
    why += "the largest angle that fits is " + degrees + " degrees";
  } else {
    why += "use a smaller angle, or another plane or pull direction";
  }
  const std::string name = detail::primary_name(body, soon->face);
  return TooSteepDraft(failure, face_error(name, "draft failed on a face" + why, "draft failed on face " + name + why));
}

// Throws it where that is why the draft failed.
void refuse_too_steep(const Shape& body, const std::vector<int>& faces, const std::vector<gp_Pln>& neutrals,
                      const gp_Dir& pull, double angle, const std::string& failure) {
  if (const std::optional<TooSteepDraft> steep = too_steep(body, faces, neutrals, pull, angle, failure)) {
    throw TooSteepDraft(*steep);
  }
}

// Whether one of `faces` was made by another feature than those that made
// the `tilted` faces: what draft_past_features takes away (an unnamed face
// counts as the body's own there too).
bool of_another_feature(const Shape& body, const std::vector<int>& tilted, const std::vector<int>& faces) {
  std::set<std::string> own;
  for (const int f : tilted) {
    for (const std::string& name : body.face_names(f)) {
      own.insert(feature_named(name));
    }
  }
  return std::any_of(faces.begin(), faces.end(), [&](int f) {
    const NameList& names = body.face_names(f);
    return !names.empty() && std::none_of(names.begin(), names.end(), [&own](const std::string& name) {
      return own.count(feature_named(name)) > 0;
    });
  });
}

// Which seams that end at a corner draft_off_corners moves: every one, or
// only where each face at those corners is of the features that made the
// tilted faces. There, taking other features away leaves the corner, so no
// way past features can build the draft; where a corner is another
// feature's (a notch cut at the seam), that way comes first, as it did.
enum class Corners { Every, OwnOnly };

// draft_faces of `body`, its result checked, and where the kernel fails or
// its result is invalid while the seam of a tilted face ends at a corner of
// the body (moved_seams.hpp's seams_moved_off_corners, mitcad#6375), the
// same draft of the same body with that seam moved between two corners. The
// first failure stands where no seam moves or the draft fails there too.
// Without `checked` an invalid result is returned as it is where the seams
// do not help (a half whose join is checked).
ShapePtr draft_off_corners(const Shape& body, const std::vector<int>& faces, const std::vector<gp_Pln>& neutrals,
                           const gp_Dir& pull, double angle, bool tangent_chain, Corners corners,
                           bool checked = true) {
  const auto tilted_faces = [&] { return tangent_chain ? detail::drafted_chain(body, faces, pull) : faces; };
  detail::CorneredSeams cornered;
  if (!checked) {
    cornered = detail::seams_at_corners(body, tilted_faces());
    if (cornered.faces.empty()) {
      ShapePtr half;
      try {
        half = draft_or_meet(body, faces, neutrals, pull, angle, tangent_chain);
      } catch (const Cancelled&) {
        throw;
      } catch (const std::runtime_error& error) {
        if (std::string(error.what()) == kNeighboursCannotFollow) {
          refuse_too_steep(body, faces, neutrals, pull, angle, error.what());
        }
        throw;
      }
      const std::optional<TooSteepDraft> steep =
          too_steep(body, faces, neutrals, pull, angle, "the draft produced an invalid half");
      if (steep && !detail::is_valid(half->occt())) {
        throw TooSteepDraft(*steep);
      }
      return half;
    }
  }
  ShapePtr made;
  std::exception_ptr failure;
  try {
    made = draft_or_meet(body, faces, neutrals, pull, angle, tangent_chain);
    check_draft(made, body, tilted_faces);
    return made;
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error&) {
    failure = std::current_exception();
  }
  if (made && detail::draft_tracing()) {
    const std::optional<detail::CheckFinding> finding = detail::check_finding(made->occt());
    detail::trace_failed_draft(body, faces, neutrals, pull, angle,
                               "its result is invalid" + (finding ? finding->text : std::string()),
                               finding ? finding->shape : TopoDS_Shape(), made->occt());
  }
  const std::vector<int> tilted = tilted_faces();
  if (checked) {
    cornered = detail::seams_at_corners(body, tilted);
  }
  if (!cornered.faces.empty() &&
      (corners == Corners::Every || !of_another_feature(body, tilted, cornered.beside))) {
    std::string moves;
    const ShapePtr away = detail::seams_moved_off_corners(body, cornered.faces, &moves);
    detail::draft_trace("a drafted face's seam ends at a corner; " + moves);
    if (away) {
      try {
        ShapePtr again = draft_or_meet(*away, faces, neutrals, pull, angle, tangent_chain);
        check_draft(again, *away, [&] { return tilted; });
        return again;
      } catch (const Cancelled&) {
        throw;
      } catch (const InvalidDraft& invalid) {
        detail::draft_trace("the draft with the seam moved is invalid too: " + invalid.said);
      } catch (const std::runtime_error& error) {
        detail::draft_trace(std::string("the draft with the seam moved failed too: ") + error.what());
      }
    }
  }
  // A failure without words of its own: the sides may meet too soon.
  try {
    std::rethrow_exception(failure);
  } catch (const Cancelled&) {
    throw;
  } catch (const InvalidDraft& invalid) {
    refuse_too_steep(body, faces, neutrals, pull, angle, invalid.what());
  } catch (const std::runtime_error& error) {
    if (std::string(error.what()) == kNeighboursCannotFollow) {
      refuse_too_steep(body, faces, neutrals, pull, angle, error.what());
    }
  }
  if (!checked && made) {
    return made;
  }
  std::rethrow_exception(failure);
}

// One side's half of a body drafted to both sides of the fixed plane, with its
// drafted faces, pull, angle and hinge (the fixed plane, or with Move Parting
// Line the plane through the half's far end, mitcad#5972). It and refuse_halves
// stand here and not in drafted_as_asked: MSVC loses the type of a lambda's
// parameter that is made of a struct local to a lambda when a lambda within
// captures it (W-1087).
struct HalfDraft {
  ShapePtr half;
  std::vector<int> own;
  gp_Dir pull;
  double angle;
  gp_Pln hinge;
};

// Where the kernel could not make a half's draft and said nothing why (or the
// halves made an invalid body), a drafted face leaning out past the end of a
// free-form face the draft keeps is refused in words on that face, as the
// one-angle draft refuses it (mitcad#4642, follow-up of mitcad#4499). `asked`:
// the halves of `from`; `drafted`: those drafted so far, in the same order;
// `only`: the half of `asked` that failed, or null for each half whose own
// draft is invalid.
void refuse_halves(const Shape& from, const std::vector<HalfDraft>& asked, const std::vector<ShapePtr>& drafted,
                   bool tangent_chain, const HalfDraft* only) {
  for (std::size_t i = 0; i < asked.size(); ++i) {
    const HalfDraft& a = asked[i];
    if (only != nullptr && only != &a) {
      continue;
    }
    if (only == nullptr) {
      if (i >= drafted.size() || a.own.empty()) {
        continue;
      }
      // The halves fused into an invalid body: the half whose own draft is
      // invalid.
      if (BRepCheck_Analyzer(drafted[i]->occt()).IsValid()) {
        continue;
      }
    }
    const std::vector<int> tilted = tangent_chain ? detail::drafted_chain(*a.half, a.own, a.pull) : a.own;
    refuse_free_form_neighbour(*a.half, tilted, a.pull, a.angle, a.hinge, &from);
  }
}

// The draft as `spec` asks (see faceops.hpp); an invalid result an
// InvalidDraft.
ShapePtr drafted_as_asked(const std::string& feature, const Shape& body, const DraftSpec& spec) {
  for (const std::optional<double> angle : {std::optional<double>(spec.angle), spec.angle2}) {
    if (angle && !(std::abs(*angle) < kHalfPi && *angle != 0.0)) {
      throw std::invalid_argument("the draft angle must be between -90 and 90 degrees and not zero");
    }
  }
  if (spec.plane.kind != Tool::Kind::Plane && spec.plane.kind != Tool::Kind::Face) {
    throw std::invalid_argument("the fixed plane must be a plane or a planar face");
  }
  detail::require_surfaces(body.occt(), "draft");
  if (spec.plane.shape) {
    detail::require_surfaces(spec.plane.shape->occt(), "the fixed plane");
  }
  const gp_Pln neutral = detail::tool_plane(spec.plane, "the fixed plane");
  gp_Dir pull = neutral.Axis().Direction();
  if (spec.pull) {
    // A direction of its own (mitcad#4619): an axis, an edge or a plane
    // picked for it; the plane stays the hinge.
    const gp_Vec along((*spec.pull)[0], (*spec.pull)[1], (*spec.pull)[2]);
    if (along.Magnitude() < 1.0e-9) {
      throw std::invalid_argument("the pull direction of the draft has no length");
    }
    pull = gp_Dir(along);
    // A parting line's plane gives nothing beside the pull direction.
    if (spec.angle2 && spec.parting_edges.empty() && std::abs(pull.Dot(neutral.Axis().Direction())) < 1.0e-6) {
      throw std::invalid_argument("a draft on both sides of the fixed plane needs a pull direction that crosses "
                                  "the plane, not one that lies in it");
    }
  } else if (spec.plane.kind == Tool::Kind::Face) {
    // From the face into the material.
    pull.Reverse();
  }
  if (spec.flip) {
    pull.Reverse();
  }
  // Move Parting Line (mitcad#5972) moves the hinge off the fixed plane:
  // fixed edges are their faces' own hinges, and a parting line has no
  // single far end.
  if (spec.move_parting_line && !spec.fixed_edges.empty()) {
    throw std::invalid_argument("a draft about fixed edges turns its faces about those edges and cannot move the "
                                "parting line");
  }
  if (spec.move_parting_line && !spec.parting_edges.empty()) {
    throw std::invalid_argument("a draft from a parting line cannot move the parting line; draft about a plane "
                                "to move it");
  }
  if (!spec.parting_edges.empty()) {
    // From a parting line (mitcad#4618).
    if (!spec.fixed_edges.empty()) {
      throw std::invalid_argument("a draft turns its faces about fixed edges or drafts them from a parting line, "
                                  "not both");
    }
    return detail::run("draft", [&] {
      const std::vector<detail::PartingFace> parting = detail::parting_faces(body, spec, pull);
      // Two-sided (mitcad#4819): the faces on the pull side by the angle
      // along the pull direction, then those on the other side by the
      // second angle against it, so that a positive one narrows them away
      // from the parting line too. Both sides' planes and surfaces come
      // from the body before the draft; the other side's faces are found
      // by their names on the body the first side left. One-sided, every
      // face is on the first.
      std::array<std::vector<detail::PartingFace>, 2> sides;
      for (const detail::PartingFace& drafted : parting) {
        sides[drafted.other ? 1 : 0].push_back(drafted);
      }
      ShapePtr result;
      for (const std::size_t k : {std::size_t{0}, std::size_t{1}}) {
        const std::vector<detail::PartingFace>& group = sides[k];
        if (group.empty()) {
          continue;
        }
        const gp_Dir along = k == 0 ? pull : pull.Reversed();
        const double by = k == 0 ? spec.angle : spec.angle2.value_or(spec.angle);
        const Shape& onto = result ? *result : body;
        if (const std::optional<std::vector<gp_Pln>> planes = detail::straight_parting_planes(body, group, along)) {
          std::vector<int> faces;
          std::vector<gp_Pln> about;
          for (std::size_t i = 0; i < group.size(); ++i) {
            const std::vector<int> now =
                result ? onto.find_faces(detail::primary_name(body, group[i].face)) : std::vector<int>{group[i].face};
            if (now.empty()) {
              throw std::runtime_error("a face to draft was lost before its draft");
            }
            for (const int f : now) {
              faces.push_back(f);
              about.push_back((*planes)[i]);
            }
          }
          result = draft_off_corners(onto, faces, about, along, by, spec.tangent_chain, Corners::Every);
        } else {
          std::vector<int> tilted;
          for (const detail::PartingFace& face : group) {
            tilted.push_back(face.face);
          }
          result = detail::parting_draft_by_surfaces(feature, body, group, along, by, result);
          TracedStep step("parting: the draft's check");
          check_draft(result, body, [&] { return tilted; });
          step.done();
        }
      }
      return result;
    });
  }
  if (!spec.fixed_edges.empty()) {
    // A pair, not a structured binding: C++17 lambdas cannot capture those.
    const std::pair<std::vector<int>, std::vector<gp_Pln>> planes = fixed_edge_planes(body, spec, pull);
    return detail::run("draft", [&] {
      return draft_off_corners(body, planes.first, planes.second, pull, spec.angle, spec.tangent_chain,
                               Corners::Every);
    });
  }
  const std::vector<int> faces = detail::resolve_faces(body, spec.faces, "faces to draft");
  return detail::run("draft", [&] {
    ShapePtr result;
    if (!spec.angle2) {
      // The hinge: the fixed plane, or with Move Parting Line (mitcad#5972)
      // the plane through the drafted faces' far end along the pull
      // direction, measured on the body as it is (a body the ways past
      // cut-outs, features and roundings make turns about the same plane).
      const gp_Pln about =
          spec.move_parting_line
              ? far_end_plane(body, spec.tangent_chain ? detail::drafted_chain(body, faces, pull) : faces, neutral,
                              pull)
              : neutral;
      const detail::DraftOf bare = [&](const Shape& from, const std::vector<int>& own) {
        return draft_off_corners(from, own, std::vector<gp_Pln>(own.size(), about), pull, spec.angle,
                                 spec.tangent_chain, Corners::OwnOnly);
      };
      // A body with a closed hollow (a shell with no face removed) is
      // refused in words where the draft drives its outer faces through
      // the wall into the hollow (mitcad#3115).
      const detail::DraftOf plain = [&](const Shape& from, const std::vector<int>& own) {
        return detail::draft_keeping_hollows(from, own, bare);
      };
      // The draft of `own` of `from` made by `draft_of`, or where that fails,
      // past the cut-outs and features in the drafted faces' way.
      const auto drafted = [&](const Shape& from, const std::vector<int>& own,
                               const detail::DraftOf& draft_of) -> ShapePtr {
        try {
          return draft_of(from, own);
        } catch (const Cancelled&) {
          throw;
        } catch (const detail::DraftRefused&) {
          throw;
        } catch (const std::runtime_error& error) {
          // The drafted faces may run into cut-outs of their neighbours,
          // which the kernel's draft cannot break out through them
          // (mitcad#2971), or into features standing on or cut into the
          // body near them (mitcad#3080).
          const std::exception_ptr failure = std::current_exception();
          // The kernel's draft fails without saying why: where a feature
          // stands at the drafted faces' edge and taking it away does not
          // help either, the refusal says what stopped that way
          // (mitcad#3385); a failure in words of its own stays as it is.
          // (An angle too steep for the faces' own meeting explains itself.)
          const bool steep = dynamic_cast<const TooSteepDraft*>(&error) != nullptr;
          const bool unexplained = !steep && std::string(error.what()) == kNeighboursCannotFollow;
          // The kernel's draft gave an invalid or empty body: no words of
          // its own either (check_result).
          const bool unworded =
              unexplained || (!steep && std::string(error.what()).rfind("the draft produced ", 0) == 0);
          // The faces the draft moves: through a rounded rim's roundings the
          // tangent closure would reach the top, which stays (a feature's
          // foot on it is no foot on a drafted face; mitcad#3115).
          const std::vector<int> tilted = spec.tangent_chain ? detail::drafted_chain(from, own, pull) : own;
          std::string why;
          std::optional<ShapePtr> through;
          // The draft of the body with the seams that end at another
          // feature's corner moved off it (mitcad#6375; at the own
          // feature's corners draft_off_corners moved them already), or
          // the refusal.
          const auto refuse = [&]() {
            const detail::CorneredSeams cornered = detail::seams_at_corners(from, tilted);
            if (!cornered.faces.empty() && of_another_feature(from, tilted, cornered.beside)) {
              std::string moves;
              const ShapePtr away = detail::seams_moved_off_corners(from, cornered.faces, &moves);
              detail::draft_trace("a drafted face's seam ends at another feature's corner; " + moves);
              if (away) {
                try {
                  through = draft_of(*away, own);
                  return;
                } catch (const Cancelled&) {
                  throw;
                } catch (const std::runtime_error& again) {
                  detail::draft_trace(std::string("the draft with the seam moved failed too: ") + again.what());
                }
              }
            }
            if (unexplained && !why.empty()) {
              throw std::runtime_error(std::string(kNeighboursCannotFollow) + kFeatureInTheWay + why);
            }
            // A feature's edge along a drafted face's seam (mitcad#3724).
            if (unworded) {
              refuse_feature_on_seam(from, tilted);
              // A free-form face the drafted faces lean out past
              // (mitcad#4499).
              refuse_free_form_neighbour(from, tilted, pull, spec.angle, about);
            }
            std::rethrow_exception(failure);
          };
          try {
            through = detail::draft_past_cutouts(from, own, tilted, draft_of);
            if (through) {
              check_result(*through, "the draft");
            }
          } catch (const Cancelled&) {
            throw;
          } catch (const std::exception&) {
            through.reset();
          }
          if (!through) {
            try {
              through = detail::draft_past_features(from, own, tilted, draft_reach(from, about, spec.angle),
                                                    draft_of, &why);
              if (through) {
                check_result(*through, "the draft");
              }
            } catch (const Cancelled&) {
              throw;
            } catch (const detail::DraftRefused&) {
              throw;
            } catch (const std::invalid_argument&) {
              // The draft refused the plain body in words (a side that
              // narrows to a point): so it refuses the body.
              throw;
            } catch (const std::exception&) {
              refuse();
            }
          }
          if (!through) {
            refuse();
          }
          return *through;
        }
      };
      // Roundings the tangent chain runs into are taken away, and made again
      // on the drafted faces (mitcad#2971).
      const detail::DraftOf rounded = [&](const Shape& from, const std::vector<int>& own) -> ShapePtr {
        const std::optional<detail::DraftRounds> rounds =
            spec.tangent_chain ? detail::draft_rounds(from, own, pull) : std::nullopt;
        if (!rounds) {
          return plain(from, own);
        }
        // The drafted body rounded again, checked.
        const auto rounded_again = [&](const ShapePtr& drafted_body) {
          ShapePtr made = detail::round_again(*drafted_body, *rounds);
          check_draft(made, from, [&] { return own; });
          return made;
        };
        const ShapePtr drafted_sharp = drafted(*rounds->sharp, rounds->faces, plain);
        try {
          return rounded_again(drafted_sharp);
        } catch (const Cancelled&) {
          throw;
        } catch (const detail::DraftRefused&) {
          throw;
        } catch (const std::runtime_error&) {
          // A feature made after the roundings (a notch cut through a
          // rounded rim) can stand in the way of a rounding made again on
          // the drafted faces: the drafted rim moves, and the rounding would
          // reach past the feature's walls. The roundings came away with the
          // feature in place; the feature is then taken away from the sharp
          // body too, the plain body drafted and rounded again whole, and
          // the feature put back, in the order the body was made
          // (mitcad#3459). Taking such a feature away from the rounded body
          // instead (draft_past_features on `from`, below) makes the kernel
          // grow the rounding's surface across the feature, which took
          // minutes on a long free-form rim and then failed.
          const std::exception_ptr failure = std::current_exception();
          std::optional<ShapePtr> through;
          try {
            const Shape& sharp = *rounds->sharp;
            through = detail::draft_past_features(
                sharp, rounds->faces, rounds->faces, draft_reach(sharp, about, spec.angle),
                [&](const Shape& body_plain, const std::vector<int>& faces_plain) {
                  return rounded_again(plain(body_plain, faces_plain));
                });
            if (through) {
              check_result(*through, "the draft");
            }
          } catch (const Cancelled&) {
            throw;
          } catch (const detail::DraftRefused&) {
            throw;
          } catch (const std::exception& error) {
            detail::draft_trace(std::string("the features away from the sharp body: ") + error.what());
            through.reset();
          }
          if (!through) {
            std::rethrow_exception(failure);
          }
          return *through;
        }
      };
      // Where a feature stands at or cuts into a rounded rim (a pad at the
      // rim over the rounding, a notch through it), the roundings cannot be
      // taken away or made again with it in their way: then the features
      // are taken away first, the plain body drafted with its roundings
      // made again, and the features put back, in the order the body was
      // made (mitcad#3115).
      result = drafted(body, faces, rounded);
    } else {
      // Each side of the plane tilts on its own: split the body there, draft
      // the halves (so that OCCT does not carry a draft across the split
      // into the coplanar other half) and join them again.
      const auto halves_of = [&](const Shape& from) {
        std::vector<HalfDraft> halves;
        for (const ShapePtr& half : split_body(feature, from, Tool::of_plane(neutral), true)) {
          GProp_GProps props;
          BRepGProp::VolumeProperties(half->occt(), props);
          const bool pull_side =
              gp_Vec(neutral.Location(), props.CentreOfMass()).Dot(gp_Vec(pull)) > 0.0;
          HalfDraft a{half, faces_in(*half, spec.faces), pull_side ? pull : pull.Reversed(),
                      pull_side ? spec.angle : *spec.angle2, neutral};
          // Move Parting Line (mitcad#5972): each side about the plane through
          // its own far end along its pull direction, all its drafted faces
          // measured together.
          if (spec.move_parting_line && !a.own.empty()) {
            a.hinge = far_end_plane(*half, spec.tangent_chain ? detail::drafted_chain(*half, a.own, a.pull) : a.own,
                                    neutral, a.pull);
          }
          halves.push_back(std::move(a));
        }
        return halves;
      };
      // The halves `asked` of `from` drafted and joined again, checked; `own`:
      // the drafted faces of `from`.
      const auto joined_halves = [&](const Shape& from, const std::vector<int>& own,
                                     const std::vector<HalfDraft>& asked) -> ShapePtr {
        std::vector<ShapePtr> drafted;
        for (const HalfDraft& a : asked) {
          if (a.own.empty()) {
            drafted.push_back(a.half);
            continue;
          }
          try {
            drafted.push_back(draft_off_corners(*a.half, a.own, std::vector<gp_Pln>(a.own.size(), a.hinge), a.pull,
                                                a.angle, spec.tangent_chain, Corners::Every, false));
          } catch (const Cancelled&) {
            throw;
          } catch (const std::runtime_error& error) {
            if (std::string(error.what()) == kNeighboursCannotFollow) {
              refuse_halves(from, asked, drafted, spec.tangent_chain, &a);
            }
            throw;
          }
        }
        ShapePtr whole = drafted.front();
        for (std::size_t i = 1; i < drafted.size(); ++i) {
          whole = fuse_walls(*whole, *drafted[i]);
        }
        whole = join_pieces(*whole, from);
        // Sides grown by different amounts meet with a step in the plane.
        if (spec.move_parting_line) {
          whole = name_steps(*whole, feature);
        }
        // (The one-angle draft checked its result above.)
        try {
          check_draft(whole, from, [&] { return own; });
        } catch (const std::runtime_error& error) {
          if (std::string(error.what()).rfind("the draft produced ", 0) == 0) {
            refuse_halves(from, asked, drafted, spec.tangent_chain, nullptr);
          }
          throw;
        }
        return whole;
      };
      const std::vector<HalfDraft> asked = halves_of(body);
      try {
        result = joined_halves(body, faces, asked);
      } catch (const Cancelled&) {
        throw;
      } catch (const detail::DraftRefused&) {
        throw;
      } catch (const std::runtime_error&) {
        // Roundings the tangent chain runs into, which the kernel cannot
        // tilt, are taken away and made again on the drafted faces, as the
        // one-angle draft does (mitcad#2971): on the whole body, before it is
        // split and after it is joined, because a rounding may run across the
        // fixed plane and over the ridge the two sides make there (a boss's
        // foot on a top drafted to both sides, W-341).
        const std::optional<detail::DraftRounds> rounds =
            spec.tangent_chain ? detail::draft_rounds(body, faces, pull) : std::nullopt;
        if (!rounds) {
          throw;
        }
        std::vector<HalfDraft> sharp = halves_of(*rounds->sharp);
        if (spec.move_parting_line) {
          // The far ends as on the body with its roundings: the sharp edge
          // where a rounding was may lie farther out. Each sharp half takes
          // the farthest hinge of the body's halves on its side whose drafted
          // faces its own lie on (the plane may leave several on a side).
          const auto on_same_faces = [](const HalfDraft& a, const HalfDraft& b) {
            for (const int f : a.own) {
              for (const int g : b.own) {
                const BRepExtrema_DistShapeShape distance(a.half->face(f), b.half->face(g));
                if (distance.IsDone() && distance.Value() <= kTolerance) {
                  return true;
                }
              }
            }
            return false;
          };
          for (HalfDraft& a : sharp) {
            if (a.own.empty()) {
              continue;
            }
            std::optional<double> farthest;
            for (const HalfDraft& b : asked) {
              if (b.own.empty() || a.pull.Dot(b.pull) < 0.0 || !on_same_faces(a, b)) {
                continue;
              }
              const double far_end = gp_Vec(neutral.Location(), b.hinge.Location()).Dot(gp_Vec(a.pull));
              if (!farthest || far_end > *farthest) {
                farthest = far_end;
                a.hinge = b.hinge;
              }
            }
            if (!farthest) {
              throw;
            }
          }
        }
        result = detail::round_again(*joined_halves(*rounds->sharp, rounds->faces, sharp), *rounds);
        check_draft(result, body, [&] { return faces; });
      }
    }
    return result;
  });
}

} // namespace

ShapePtr draft(const std::string& feature, const Shape& body, const DraftSpec& spec) {
  try {
    return drafted_as_asked(feature, body, spec);
  } catch (const InvalidDraft& invalid) {
    // Which face, and why, never the bare "the draft produced an invalid
    // shape" (mitcad#6375).
    throw std::runtime_error(invalid.said);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error& error) {
    // The kernel's failure without a cause, alone or with why the way past
    // a feature fails: the faces asked for are marked.
    const std::string said = error.what();
    if (said.rfind(kNeighboursCannotFollow, 0) != 0 || said.find(kPlacedTail) != std::string::npos ||
        spec.faces.empty()) {
      throw;
    }
    std::vector<ErrorPlace> places;
    std::string named;
    for (const std::string& face : spec.faces) {
      places.push_back(face_place(face));
      named += (named.empty() ? "" : ", ") + face;
    }
    throw std::runtime_error(placed_error(said, said + " (drafted: " + named + ")", places));
  }
}

namespace {

// The least and greatest of p . up over the face's points p: the face's box
// in a frame whose z axis is `up`, from its edges' exact bounds (a planar
// face; mitcad#2382).
std::pair<double, double> extent_along(const TopoDS_Face& face, const gp_Dir& up) {
  gp_Trsf into_frame;
  into_frame.SetTransformation(gp_Ax3(gp::Origin(), up));
  Bnd_Box box;
  BRepBndLib::AddOptimal(face.Moved(TopLoc_Location(into_frame)), box, false, false);
  if (box.IsVoid()) {
    throw std::runtime_error("the face has no extent");
  }
  double xmin = 0.0, ymin = 0.0, zmin = 0.0, xmax = 0.0, ymax = 0.0, zmax = 0.0;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  return {zmin, zmax};
}

// Whether the curve runs straight from its point at `first` to its point at
// `last` at a constant speed (a line, or a degree-1 Bezier or B-spline
// curve): its quarter points within `tolerance` of the segment's.
bool runs_straight(const occ::handle<Geom_Curve>& curve, double first, double last, double tolerance) {
  const gp_Pnt a = curve->Value(first);
  const gp_Pnt b = curve->Value(last);
  for (int k = 1; k < 4; ++k) {
    const double s = k / 4.0;
    const gp_Pnt expected(a.XYZ() * (1.0 - s) + b.XYZ() * s);
    if (curve->Value(first + s * (last - first)).Distance(expected) > tolerance) {
      return false;
    }
  }
  return true;
}

bool runs_straight(const occ::handle<Geom2d_Curve>& curve, double first, double last, double tolerance) {
  const gp_Pnt2d a = curve->Value(first);
  const gp_Pnt2d b = curve->Value(last);
  for (int k = 1; k < 4; ++k) {
    const double s = k / 4.0;
    const gp_Pnt2d expected(a.XY() * (1.0 - s) + b.XY() * s);
    if (curve->Value(first + s * (last - first)).Distance(expected) > tolerance) {
      return false;
    }
  }
  return true;
}

// (mitcad#2478, GitHub mitcad/Mitcad#697) The seams of a face that run
// straight but are stored as other curves given the lines they are, in 3D
// and on the face, by length, in place (the working copy's edges; the
// geometry they shared with the input is replaced, not changed). A loft
// between two coaxial circles has a cone whose seam is a degree-1 Bezier
// curve over [0, 1] in 3D and on the cone: offset, the cone's seam must be
// extended or trimmed to the caps' new edges, and the geometry kernel's
// offset came out with that seam's two sides as two edges, an open shell
// that it dropped (BRepOffset_Tool::Deboucle3D) for a null result, whatever
// the distance. The same seam as a line offsets as a primitive cone's does.
// Only where the face's parameters run at the curve's length along it (a
// cone's or a cylinder's ruling, a plane), so that one parameter serves
// both; other seams stay as they are.
void straight_seams_as_lines(const TopoDS_Face& placed) {
  // Forward: the curves read as the builder stores them, the first for the
  // edge forward (BRep_Tool::CurveOnSurface turns the edge round on a
  // reversed face, BRep_Builder::UpdateEdge does not; a tapered
  // extrusion's cone is a reversed face).
  const TopoDS_Face face = TopoDS::Face(placed.Oriented(TopAbs_FORWARD));
  constexpr double kStraight = 1.0e-9;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> seen;
  BRep_Builder builder;
  for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(edges.Current().Oriented(TopAbs_FORWARD));
    if (!seen.Add(edge) || BRep_Tool::Degenerated(edge) || !BRepTools::IsReallyClosed(edge, face)) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    double first1 = 0.0;
    double last1 = 0.0;
    double first2 = 0.0;
    double last2 = 0.0;
    const occ::handle<Geom2d_Curve> forward = BRep_Tool::CurveOnSurface(edge, face, first1, last1);
    const occ::handle<Geom2d_Curve> reversed =
        BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), face, first2, last2);
    if (curve.IsNull() || forward.IsNull() || reversed.IsNull() || !(last > first) || first1 != first ||
        last1 != last || first2 != first || last2 != last) {
      continue;
    }
    if (curve->IsKind(STANDARD_TYPE(Geom_Line)) && forward->IsKind(STANDARD_TYPE(Geom2d_Line)) &&
        reversed->IsKind(STANDARD_TYPE(Geom2d_Line))) {
      continue; // a line already
    }
    const gp_Pnt a = curve->Value(first);
    const gp_Pnt b = curve->Value(last);
    const double length = a.Distance(b);
    const double straight = kStraight * std::max(1.0, length);
    if (!(length > Precision::Confusion()) || !runs_straight(curve, first, last, straight)) {
      continue;
    }
    const gp_Pnt2d p1 = forward->Value(first);
    const gp_Pnt2d q1 = forward->Value(last);
    const gp_Pnt2d p2 = reversed->Value(first);
    const gp_Pnt2d q2 = reversed->Value(last);
    // On the face at the curve's length: the same parameter in 3D and on it.
    if (std::abs(p1.Distance(q1) - length) > straight || std::abs(p2.Distance(q2) - length) > straight ||
        !runs_straight(forward, first, last, straight) || !runs_straight(reversed, first, last, straight)) {
      continue;
    }
    const double tolerance = BRep_Tool::Tolerance(edge);
    builder.UpdateEdge(edge, new Geom_Line(a, gp_Dir(gp_Vec(a, b))), tolerance);
    builder.UpdateEdge(edge, new Geom2d_Line(p1, gp_Dir2d(gp_Vec2d(p1, q1))),
                       new Geom2d_Line(p2, gp_Dir2d(gp_Vec2d(p2, q2))), face, tolerance);
    builder.Range(edge, 0.0, length);
    builder.SameRange(edge, true);
    builder.SameParameter(edge, true);
  }
}

// (mitcad#2509, GitHub mitcad/Mitcad#697) The B-spline surface with each
// knot that repeats as often as its degree (a crease by its knots, which
// makes the surface only C0 continuous to the kernel) repeated once less
// where the surface is continuous in its first derivative there all the
// same (in its homogeneous coordinates, within 1e-9 mm, so the same
// surface with the same parameters); null when no knot changed or a crease
// stays. The sides of a loft through four or more sections are piecewise
// cubic Hermite surfaces, their inner knots three times over though the
// pieces meet with one tangent (skin.hpp, HermiteInterpolation): the
// geometry kernel's offset refuses any C0 surface of the body
// (BRepOffset_C0Geometry, in BRepOffset_MakeOffset's check of its input),
// and Offset Face on such a side said "the neighboring faces cannot follow
// the moved faces".
occ::handle<Geom_BSplineSurface> without_false_creases(const occ::handle<Geom_BSplineSurface>& surface) {
  constexpr double kSame = 1.0e-9;
  const occ::handle<Geom_BSplineSurface> smoothed = occ::down_cast<Geom_BSplineSurface>(surface->Copy());
  bool changed = false;
  try {
    for (const bool along_u : {true, false}) {
      const int degree = along_u ? smoothed->UDegree() : smoothed->VDegree();
      const bool periodic = along_u ? smoothed->IsUPeriodic() : smoothed->IsVPeriodic();
      const int first = along_u ? smoothed->FirstUKnotIndex() : smoothed->FirstVKnotIndex();
      const int last = along_u ? smoothed->LastUKnotIndex() : smoothed->LastVKnotIndex();
      if (degree < 2) {
        continue;
      }
      // The inner knots; of a periodic surface every knot but the last,
      // which is the first one again.
      for (int k = periodic ? first : first + 1; k < last; ++k) {
        const int times = along_u ? smoothed->UMultiplicity(k) : smoothed->VMultiplicity(k);
        if (times < degree) {
          continue;
        }
        const bool lowered = along_u ? smoothed->RemoveUKnot(k, degree - 1, kSame)
                                     : smoothed->RemoveVKnot(k, degree - 1, kSame);
        changed = changed || lowered;
      }
    }
  } catch (const Standard_Failure&) {
    return occ::handle<Geom_BSplineSurface>();
  }
  if (!changed || smoothed->Continuity() == GeomAbs_C0) {
    return occ::handle<Geom_BSplineSurface>();
  }
  return smoothed;
}

// Each face of the shape on a B-spline surface that is C0 only by its knots
// put on the same surface with those knots once less (without_false_creases),
// its edges' curves on it carried over; in place (the working copy). Faces
// with a true crease stay as they are.
void lower_false_creases(const TopoDS_Shape& shape) {
  BRep_Builder builder;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> done;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current().Oriented(TopAbs_FORWARD));
    if (!done.Add(face.Located(TopLoc_Location()))) {
      continue;
    }
    TopLoc_Location location;
    const occ::handle<Geom_BSplineSurface> spline =
        occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(face, location));
    if (spline.IsNull() || spline->Continuity() != GeomAbs_C0) {
      continue;
    }
    if (const occ::handle<Geom_BSplineSurface> smoothed = without_false_creases(spline)) {
      put_on_same_parameters(face, smoothed, location, builder);
    }
  }
}

// The words of a refusal of the kernel's offset of the body for a face
// whose surface has a crease inside it (BRepOffset_C0Geometry), which no
// knot removal smoothed: the faces with one as its places.
std::string creased_faces_error(const Shape& body) {
  std::string names;
  std::vector<ErrorPlace> places;
  for (int i = 0; i < body.face_count(); ++i) {
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(body.face(i));
    if (surface.IsNull() || surface->Continuity() != GeomAbs_C0) {
      continue;
    }
    const std::string name = detail::primary_name(body, i);
    if (!name.empty()) {
      names += (names.empty() ? "" : ", ") + name;
      places.push_back(face_place(name));
    }
  }
  return placed_error(
      "the neighboring faces cannot follow the moved faces: a face of the body has a crease inside it (its "
      "surface is continuous only in position there), which the geometry kernel's offset does not take",
      "the kernel's offset refuses the body: the surface of " + (names.empty() ? std::string("a face") : names) +
          " is only C0 continuous inside the face (BRepOffset_C0Geometry)",
      places);
}

// True when the body has a face whose surface is only C0 continuous and
// every such face lies on the offset of a surface that is continuous at
// least in its first derivative (offset_of_a_smooth_surface).
bool offset_creases_only(const Shape& body) {
  bool any = false;
  for (int i = 0; i < body.face_count(); ++i) {
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(body.face(i));
    if (surface.IsNull() || surface->Continuity() != GeomAbs_C0) {
      continue;
    }
    if (!offset_of_a_smooth_surface(surface)) {
      return false;
    }
    any = true;
  }
  return any;
}

void offset_trace(const std::string& line);
bool offset_trace_on();
void dump_offset_input(const TopoDS_Shape& solid, const std::vector<std::pair<int, double>>& moves);
void trace_kernel_face_order(const Shape& body, const TopoDS_Shape& solid,
                             const std::vector<std::pair<int, double>>& moves);

// An error's words for the trace; one without words by its kind (an
// exception of the geometry kernel by its type, mitcad#5517: the offset of
// the body failed "after 1.6 s: " and said nothing more).
std::string failure_words(const std::exception& error) {
  const std::string words = error.what() != nullptr ? error.what() : "";
  if (!words.empty()) {
    return words;
  }
  if (const auto* failure = dynamic_cast<const Standard_Failure*>(&error)) {
    return std::string("the kernel threw ") + failure->ExceptionType() + " without words";
  }
  return "an error without words";
}

// Moves each face by its own offset; the other faces stay on their surfaces.
// `except` are faces not to carry the names of.
detail::FaceNamer move_faces(const Shape& input, const std::vector<std::pair<int, double>>& given,
                             const std::vector<int>& given_except, NCollection_List<TopoDS_Shape>& moved) {
  // OCCT's offset widens the tolerances of its input's sub-shapes.
  const ShapePtr copy = detail::working_copy(input);
  for (const auto& move : given) {
    straight_seams_as_lines(copy->face(move.first));
  }
  // The kernel checks every face of the body, not only the moved ones.
  lower_false_creases(copy->occt());
  // (mitcad#2546, GitHub mitcad/Mitcad#723) Faces on the offset of a
  // surface continuous only in its first derivative are split at their
  // creases into C1 pieces that keep their names, as Shell splits its input
  // (mitcad#158): the kernel counts such an offset as only C0, though it is
  // tangent-continuous, and its offset refuses the whole body for one such
  // face (BRepOffset_C0Geometry in its check of its input), moved or not.
  // The inner wall of a shelled loft whose sections were merged into one
  // smooth edge each is the offset of the loft's side, which is continuous
  // only in its first derivative along the sections' former joins (a slot's
  // lines and arcs), so moving the outer wall of such a hollow loft failed
  // with "the neighboring faces cannot follow the moved faces". Each piece
  // is moved by its face's offset, or stays; the pieces of a face that
  // stays lie on its surface and its edges (the wall comes out in those
  // pieces, "#k", which a reference to the face still finds together). Only
  // where every face still C0 is such an offset: a B-spline face whose
  // knots leave it continuous only in position (a crease by its knots that
  // lower_false_creases could not take out) still refuses in words
  // (creased_faces_error, mitcad#2509); split, the kernel left gaps beside
  // its pieces.
  FaceOffsets offsets;
  for (const auto& [face, distance] : given) {
    offsets[face] = distance;
  }
  std::set<int> kept_unnamed(given_except.begin(), given_except.end());
  const ShapePtr pieces =
      offset_creases_only(*copy)
          ? split_at_creases(*copy, kept_unnamed, &offsets, "the faces could not be split where their surfaces crease")
          : nullptr;
  const Shape& body = pieces ? *pieces : *copy;
  std::vector<std::pair<int, double>> moves = given;
  std::vector<int> except = given_except;
  if (pieces) {
    moves.assign(offsets.begin(), offsets.end());
    except.assign(kept_unnamed.begin(), kept_unnamed.end());
  }
  BRepOffset_MakeOffset maker;
  dump_offset_input(offset_input(body.occt()), moves);
  maker.Initialize(offset_input(body.occt()), 0.0, kTolerance, BRepOffset_Skin, false, false,
                   GeomAbs_Intersection, false, false);
  for (const auto& [face, distance] : moves) {
    maker.SetOffsetOnFace(body.face(face), distance);
  }
  // (mitcad#5517) With the import's trace, where the kernel's offset spends
  // its time: its faces in the order it offsets them, each step it reports
  // its progress from as it enters it, each piece of its work of a quarter
  // of a second or more, and at its end (built, not done, or stopped) the
  // steps that took longest and its last progress. A run that never ends
  // within its definition's time still shows the step it went into.
  std::optional<detail::StepWatch> steps;
  if (offset_trace_on()) {
    trace_kernel_face_order(body, offset_input(body.occt()), moves);
    steps.emplace([](const std::string& line) { offset_trace("the kernel's offset: " + line); });
  }
  try {
    detail::interruptible([&](const Message_ProgressRange& range) { maker.MakeOffsetShape(range); }, nullptr,
                          steps ? &*steps : nullptr);
  } catch (const std::exception& error) {
    if (steps) {
      steps->finish("stopped (" + failure_words(error) + ")");
    }
    throw;
  }
  if (steps) {
    steps->finish(maker.IsDone() ? std::string("built")
                                 : "not done (BRepOffset_Error " + std::to_string(static_cast<int>(maker.Error())) + ")");
  }
  // The kernel's offset rebuilds the moved faces and those that meet them
  // and keeps the others (OCCT port patch 5946); where the rebuilt ones do
  // not close with the kept ones, or a face to keep has an edge farther off
  // it than its tolerance (as the pieces of an inner wall split at its
  // creases above can), it rebuilds every face of the body, also those far
  // from the moved ones. Where those leave gaps anywhere,
  // its last step drops the shell that does not close up: OCCT port patch
  // 2457 makes that an error (BRepOffset_UnknownError) where the kernel
  // reported success with no shape at all (mitcad#2457, GitHub #678: a
  // shelled block's inner roundings moved 2 mm, the gaps at a corner of
  // small blends far from them). Either is said in words; an empty result
  // is not read.
  if ((!maker.IsDone() && maker.Error() == BRepOffset_UnknownError) ||
      (maker.IsDone() && maker.Shape().IsNull())) {
    std::string names;
    std::vector<ErrorPlace> places;
    for (const auto& [face, distance] : moves) {
      (void)distance;
      const std::string name = detail::primary_name(body, face);
      names += (names.empty() ? "" : ", ") + name;
      places.push_back(face_place(name));
    }
    throw std::runtime_error(placed_error(
        "the faces cannot be moved: the body rebuilt around them does not close up (the geometry "
        "kernel's offset leaves gaps between the body's faces)",
        "the kernel's offset of the body with " + names +
            " moved gave no shape: its rebuilt faces leave free edges and the shell that does not "
            "close up was dropped",
        places));
  }
  if (!maker.IsDone() && maker.Error() == BRepOffset_C0Geometry) {
    throw std::runtime_error(creased_faces_error(body));
  }
  if (!maker.IsDone()) {
    // The kernel's own reason (BRepOffset_Error) in the trace (mitcad#4443).
    offset_trace("the kernel's offset of the body is not done: BRepOffset_Error " +
                 std::to_string(static_cast<int>(maker.Error())) + (pieces ? " (faces split at creases)" : ""));
    throw std::runtime_error("the neighboring faces cannot follow the moved faces");
  }
  // (mitcad#5411) Where the kernel's offset of the body gives no single
  // solid (its rebuilt faces far from the moved ones left open, as on a
  // reported plate's foot corner of B-spline patches), how many solids and
  // shells it gave, in the trace.
  if (offset_trace_on()) {
    int solids = 0;
    int shells = 0;
    for (TopExp_Explorer it(maker.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
      ++solids;
    }
    for (TopExp_Explorer it(maker.Shape(), TopAbs_SHELL); it.More(); it.Next()) {
      ++shells;
    }
    if (solids != 1) {
      offset_trace("the kernel's offset of the body gave " + std::to_string(solids) + " solids and " +
                   std::to_string(shells) + " shells" + (pieces ? " (faces split at creases)" : ""));
    }
  }
  const TopoDS_Shape result = single_solid(maker.Shape(), "the offset");
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(body.occt());
  const BRepTools_History history(arguments, maker);
  detail::FaceNamer namer(result);
  namer.carry(history, body, except);
  for (int i = 0; i < body.face_count(); ++i) {
    const bool skip = std::find(except.begin(), except.end(), i) != except.end();
    const bool is_moved = std::any_of(moves.begin(), moves.end(),
                                      [i](const auto& move) { return move.first == i; });
    std::vector<TopoDS_Shape> images;
    for (const TopoDS_Shape& image : history.Generated(body.face(i))) {
      if (image.ShapeType() == TopAbs_FACE) {
        images.push_back(image);
      }
    }
    for (const TopoDS_Shape& image : history.Modified(body.face(i))) {
      if (image.ShapeType() == TopAbs_FACE) {
        images.push_back(image);
      }
    }
    if (images.empty() && !history.IsRemoved(body.face(i)) && namer.contains(body.face(i))) {
      images.push_back(body.face(i));
    }
    for (const TopoDS_Shape& image : images) {
      if (is_moved) {
        moved.Append(image);
      }
      if (!skip && !namer.named(image)) {
        add_names(namer, image, body.face_names(i));
      }
    }
  }
  return namer;
}

// Offset faces across seams (mitcad#1928, mitcad#1947): a moved face that
// continues smoothly into a face that stays, as the pieces of a split face
// do, cannot be moved by the geometry kernel's offset of the body: the
// neighbour that stays on the moved face's surface (or one tangent to it)
// cannot extend or shorten along its own surface to meet it. There only the
// chosen faces move, all by one path, flat or curved: the chosen faces that
// share edges are thickened together by the distance along their normals
// (into the body for an inward offset, out of it for an outward one). Where
// two of them meet, their offsets are extended or trimmed to each other, so
// convex and concave corners at any angle close; their free sides become
// walls along their normals. Each such cell is cut from the body (inward)
// or fused to it (outward): a seam becomes a step. Where a moved face meets
// a face that stays at a sharp edge that is not square to it, the cell's
// wall there is then removed, so that the face that stays extends or trims
// along its own surface, at any angle, as for whole faces (mitcad#1973); so
// a pocket, hole or boss inside a moved face keeps its walls on their
// surfaces and gets shallower or deeper by the distance.

// An edge where a moved face continues smoothly into a face that stays.
struct Seam {
  TopoDS_Edge edge;
  int face = -1;             // the moved face
};

std::vector<Seam> seams_of(const Shape& body, const std::vector<int>& moved) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>
      ancestors;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, ancestors);
  std::vector<Seam> seams;
  ShapeMap seen;
  for (int f : moved) {
    const TopoDS_Face& face = body.face(f);
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge) || !ancestors.Contains(edge) || seen.Contains(edge)) {
        continue;
      }
      for (const TopoDS_Shape& other : ancestors.FindFromKey(edge)) {
        const int g = body.face_index(other);
        if (g >= 0 && std::find(moved.begin(), moved.end(), g) == moved.end() &&
            detail::is_smooth(edge, face, TopoDS::Face(other))) {
          seams.push_back({edge, f});
          seen.Add(edge);
          break;
        }
      }
    }
  }
  return seams;
}

// The moved faces in groups of faces that share edges, each in the order
// they were chosen.
std::vector<std::vector<int>> sharing_edges(const Shape& body, const std::vector<int>& moved) {
  std::vector<std::size_t> parent(moved.size());
  for (std::size_t i = 0; i < moved.size(); ++i) {
    parent[i] = i;
  }
  const auto root = [&parent](std::size_t i) {
    while (parent[i] != i) {
      i = parent[i] = parent[parent[i]];
    }
    return i;
  };
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>
      ancestors;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, ancestors);
  for (std::size_t i = 0; i < moved.size(); ++i) {
    for (TopExp_Explorer it(body.face(moved[i]), TopAbs_EDGE); it.More(); it.Next()) {
      if (!ancestors.Contains(it.Current())) {
        continue;
      }
      for (const TopoDS_Shape& other : ancestors.FindFromKey(it.Current())) {
        const auto at = std::find(moved.begin(), moved.end(), body.face_index(other));
        if (at != moved.end()) {
          parent[root(static_cast<std::size_t>(at - moved.begin()))] = root(i);
        }
      }
    }
  }
  std::vector<std::vector<int>> groups;
  std::vector<std::size_t> roots;
  for (std::size_t i = 0; i < moved.size(); ++i) {
    const std::size_t r = root(i);
    const auto at = std::find(roots.begin(), roots.end(), r);
    if (at == roots.end()) {
      roots.push_back(r);
      groups.push_back({moved[i]});
    } else {
      groups[static_cast<std::size_t>(at - roots.begin())].push_back(moved[i]);
    }
  }
  return groups;
}

// A point inside the face, if one is found.
std::optional<gp_Pnt> point_inside(const TopoDS_Face& face) {
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  BRepTopAdaptor_FClass2d classifier(face, Precision::PConfusion());
  const BRepAdaptor_Surface surface(face);
  for (const int cells : {5, 24}) {
    for (int a = 0; a < cells; ++a) {
      for (int b = 0; b < cells; ++b) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / cells, v0 + (v1 - v0) * (b + 0.5) / cells);
        if (classifier.Perform(uv) == TopAbs_IN) {
          return surface.Value(uv.X(), uv.Y());
        }
      }
    }
  }
  return std::nullopt;
}

// True when the point lies on the face (within its tolerance, at least
// 1e-5 mm).
bool on_face(const gp_Pnt& point, const TopoDS_Face& face) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), face);
  return distance.IsDone() && distance.Value() <= std::max(1.0e-5, BRep_Tool::Tolerance(face));
}

// The direction from the middle of the edge into the face, along the face
// (to a point of the face a short way off the edge); empty when none is
// found.
std::optional<gp_Vec> into_face(const TopoDS_Face& face, const TopoDS_Edge& edge) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
  if (pcurve.IsNull()) {
    return std::nullopt;
  }
  gp_Pnt2d uv;
  gp_Vec2d along;
  pcurve->D1((first + last) / 2.0, uv, along);
  if (along.Magnitude() < gp::Resolution()) {
    return std::nullopt;
  }
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const gp_Vec2d across = gp_Vec2d(-along.Y(), along.X()).Normalized() * (1.0e-4 * std::max(u1 - u0, v1 - v0));
  BRepTopAdaptor_FClass2d classifier(face, Precision::PConfusion());
  const BRepAdaptor_Surface surface(face);
  const gp_Pnt at = surface.Value(uv.X(), uv.Y());
  for (const double side : {1.0, -1.0}) {
    const gp_Pnt2d probe = uv.Translated(across * side);
    if (classifier.Perform(probe) == TopAbs_IN) {
      return gp_Vec(at, surface.Value(probe.X(), probe.Y()));
    }
  }
  return std::nullopt;
}

// Where along an edge the angle between its faces is looked at, and the
// angle (radians) up to which they meet tangentially there (as
// detail::is_smooth takes it).
constexpr std::array<double, 5> kSharpSamples{0.0, 0.25, 0.5, 0.75, 1.0};
constexpr double kTangentAngle = 1.0e-3;

// Points inside the edges where the moved faces meet faces that stay at an
// angle, at a quarter, the middle and three quarters of each, with the face
// that stays there: the sides whose walls are removed so that the face that
// stays extends or trims along its own surface. The walls run from the
// edges along the moved faces' normals, out of the body for a positive
// `distance` and into it for a negative one.
//
// Where the two faces turn tangent somewhere along their edge (an end of a
// mitre between roundings), the face that stays can be trimmed there but not
// extended: at the tangent point it turns tangent to the moved face, and
// past it to its own neighbours (the faces the rounding blends), so it has
// no surface to extend along towards the moved face's new position. So
// such a side is taken only where the face that stays, followed from the
// edge into itself, comes nearer to the moved face's new position (it
// curves towards it, as a convex rounding beside a rounding moved in does):
// there it is trimmed back along its surface to that position, and the
// step along the moved face's tangent edge closes against it at the tangent
// point. Where it would have to extend past the edge to reach it, the side
// stays a step along the moved face's normal (mitcad#1974).
std::vector<std::pair<gp_Pnt, int>> points_on_sharp_edges(const Shape& body, const std::vector<int>& moved,
                                                          double distance) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>
      ancestors;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, ancestors);
  std::vector<std::pair<gp_Pnt, int>> points;
  for (int f : moved) {
    const TopoDS_Face& face = body.face(f);
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge) || !ancestors.Contains(edge)) {
        continue;
      }
      for (const TopoDS_Shape& other : ancestors.FindFromKey(edge)) {
        const int g = body.face_index(other);
        if (g < 0 || std::find(moved.begin(), moved.end(), g) != moved.end() ||
            detail::is_smooth(edge, face, TopoDS::Face(other))) {
          continue;
        }
        const TopoDS_Face& kept = TopoDS::Face(other);
        const bool turns_tangent = std::any_of(kSharpSamples.begin(), kSharpSamples.end(), [&](double t) {
          return detail::normal_angle(edge, face, kept, t) <= kTangentAngle;
        });
        if (turns_tangent) {
          // The moved face's new position lies `distance` along its normal;
          // the face that stays comes nearer to it where it runs that way.
          const std::optional<gp_Vec> into = into_face(kept, edge);
          const double towards = into ? into->Dot(gp_Vec(detail::normal_on_edge(face, edge, 0.5))) : 0.0;
          if (towards == 0.0 || (towards < 0.0) != (distance < 0.0)) {
            break;
          }
        }
        const BRepAdaptor_Curve curve(edge);
        for (const double t : {0.25, 0.5, 0.75}) {
          points.emplace_back(curve.Value(curve.FirstParameter() + t * (curve.LastParameter() - curve.FirstParameter())), g);
        }
        break;
      }
    }
  }
  return points;
}

// The places of the faces, for an error, and their names for its detail.
std::vector<ErrorPlace> places_of(const Shape& body, const std::vector<int>& faces) {
  std::vector<ErrorPlace> places;
  for (int f : faces) {
    places.push_back(face_place(detail::primary_name(body, f)));
  }
  return places;
}

std::string names_of(const Shape& body, const std::vector<int>& faces) {
  std::string names;
  for (int f : faces) {
    names += (names.empty() ? "" : ", ") + detail::primary_name(body, f);
  }
  return names;
}

// The radius a curved face would have after its offset by `distance`
// (along its normal out of the material), when the offset shrinks it:
// a cylinder's or a sphere's radius, a torus' minor one. Empty for other
// surfaces and for an offset that makes the face larger.
std::optional<double> shrunk_radius(const TopoDS_Face& face, double distance) {
  const BRepAdaptor_Surface surface(face);
  double radius = 0.0;
  gp_Pnt centre;
  gp_Ax1 axis;
  bool on_axis = false;
  switch (surface.GetType()) {
  case GeomAbs_Cylinder:
    radius = surface.Cylinder().Radius();
    axis = surface.Cylinder().Axis();
    on_axis = true;
    break;
  case GeomAbs_Sphere:
    radius = surface.Sphere().Radius();
    centre = surface.Sphere().Location();
    break;
  case GeomAbs_Torus: {
    radius = surface.Torus().MinorRadius();
    break;
  }
  default:
    return std::nullopt;
  }
  const double u = (surface.FirstUParameter() + surface.LastUParameter()) / 2.0;
  const double v = (surface.FirstVParameter() + surface.LastVParameter()) / 2.0;
  gp_Pnt point;
  gp_Vec du, dv;
  surface.D1(u, v, point, du, dv);
  gp_Vec normal = du.Crossed(dv);
  if (normal.Magnitude() < Precision::Confusion()) {
    return std::nullopt;
  }
  if (face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  // The direction from the centre of curvature to the point.
  gp_Vec outward;
  if (surface.GetType() == GeomAbs_Torus) {
    const gp_Torus torus = surface.Torus();
    const gp_Ax1 main = torus.Axis();
    const gp_Vec along(main.Direction());
    gp_Vec radial(main.Location(), point);
    radial -= along * radial.Dot(along);
    if (radial.Magnitude() < Precision::Confusion()) {
      return std::nullopt;
    }
    const gp_Pnt tube = main.Location().Translated(radial.Normalized() * torus.MajorRadius());
    outward = gp_Vec(tube, point);
  } else if (on_axis) {
    const gp_Vec along(axis.Direction());
    outward = gp_Vec(axis.Location(), point);
    outward -= along * outward.Dot(along);
  } else {
    outward = gp_Vec(centre, point);
  }
  if (outward.Magnitude() < Precision::Confusion()) {
    return std::nullopt;
  }
  const double after = radius + (normal.Dot(outward) > 0.0 ? distance : -distance);
  if (after >= radius) {
    return std::nullopt;
  }
  return after;
}

// Why the thickening of moved faces failed, in words.
std::string thickening_failure(const BRepOffset_MakeOffset& offset) {
  switch (offset.Error()) {
  case BRepOffset_BadNormalsOnGeometry:
    return "a moved face's normals cannot be computed everywhere";
  case BRepOffset_C0Geometry:
    return "a moved face's surface has a crease";
  case BRepOffset_MixedConnectivity:
    return "the moved faces meet partly smoothly and partly at an angle along an edge";
  case BRepOffset_CannotTrimEdges:
  case BRepOffset_CannotExtentEdge:
  case BRepOffset_CannotFuseVertices:
    return "the moved faces' new positions cannot be extended or trimmed to meet each other";
  default:
    return "the moved faces' new positions do not close up at this distance (a face narrower than "
           "the distance may vanish)";
  }
}

// For the trace: a shape's edges that bound only one of its faces, with
// their lengths and ends (the thickening builds its walls on them).
std::string free_edges_of(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of_edge;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of_edge);
  std::ostringstream out;
  out << std::fixed << std::setprecision(4);
  int count = 0;
  for (int i = 1; i <= faces_of_edge.Extent(); ++i) {
    if (faces_of_edge(i).Extent() != 1 || BRep_Tool::Degenerated(TopoDS::Edge(faces_of_edge.FindKey(i)))) {
      continue;
    }
    ++count;
    const TopoDS_Edge& edge = TopoDS::Edge(faces_of_edge.FindKey(i));
    GProp_GProps props;
    BRepGProp::LinearProperties(edge, props);
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    out << " [" << props.Mass();
    for (const TopoDS_Vertex& vertex : {first, last}) {
      if (!vertex.IsNull()) {
        const gp_Pnt p = BRep_Tool::Pnt(vertex);
        out << " (" << p.X() << ", " << p.Y() << ", " << p.Z() << ")";
      }
    }
    out << "]";
  }
  return std::to_string(count) + " free edges" + out.str();
}

// For the trace: what a thickening that gave no single solid produced.
std::string thickening_outcome(const TopoDS_Shell& shell, const BRepOffset_MakeOffset& maker) {
  std::string line = "done " + std::string(maker.IsDone() ? "yes" : "no") + ", error " +
                     std::to_string(static_cast<int>(maker.Error())) + "; the moved faces' shell: " +
                     free_edges_of(shell);
  if (maker.IsDone() && !maker.Shape().IsNull()) {
    const TopoDS_Shape& result = maker.Shape();
    int solids = 0;
    int shells = 0;
    int faces = 0;
    for (TopExp_Explorer it(result, TopAbs_SOLID); it.More(); it.Next()) {
      ++solids;
    }
    for (TopExp_Explorer it(result, TopAbs_SHELL); it.More(); it.Next()) {
      ++shells;
    }
    for (TopExp_Explorer it(result, TopAbs_FACE); it.More(); it.Next()) {
      ++faces;
    }
    line += "; the result: shape type " + std::to_string(static_cast<int>(result.ShapeType())) + ", " +
            std::to_string(solids) + " solids, " + std::to_string(shells) + " shells, " +
            std::to_string(faces) + " faces, valid " +
            (BRepCheck_Analyzer(result).IsValid() ? "yes" : "no") + ", " + free_edges_of(result);
  }
  return line;
}

// The cell of one group of moved faces: the faces (of `copy`) thickened by
// the distance, a solid of positive volume, with the names of the faces
// on their offsets (for the result's faces that lie on them).
TopoDS_Shape cell_of(const Shape& body, const detail::InputCopy& copy, const std::vector<int>& group,
                     double distance, std::vector<Shape::NamedFace>& offsets) {
  for (int f : group) {
    if (const std::optional<double> radius = shrunk_radius(body.face(f), distance)) {
      if (*radius <= kTolerance) {
        throw std::runtime_error(placed_error(
            "a curved face would shrink to nothing: the distance is as large as its radius or larger",
            "offset of " + detail::primary_name(body, f) + " by " + std::to_string(distance) +
                " leaves a radius of " + std::to_string(*radius),
            {face_place(detail::primary_name(body, f))}));
      }
    }
  }
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  for (int f : group) {
    builder.Add(shell, copy.of(body.face(f)));
  }
  // (mitcad#4974) The thickening widens the tolerances of the faces'
  // edges and vertices it is given where it closes the offsets at a vertex
  // (on a reported rib, where the faces' free edges meet the new crease at
  // a few degrees, to 0.49 mm for an offset of 0.1 mm), and those are the
  // copy's that the cells are cut from: the cut then took the cells for
  // lying on the body and changed nothing. The thickening gets the faces
  // with edges and vertices of their own (on the same surfaces and curves),
  // so the body keeps its tolerances.
  BRepBuilderAPI_Copy apart(shell, false);
  BRepOffset_MakeOffset maker;
  maker.Initialize(apart.Shape(), distance, kTolerance, BRepOffset_Skin, false, false, GeomAbs_Intersection,
                   true, false);
  detail::interruptible([&](const Message_ProgressRange& range) { maker.MakeOffsetShape(range); });
  TopoDS_Shape solid;
  if (maker.IsDone()) {
    TopExp_Explorer it(maker.Shape(), TopAbs_SOLID);
    if (it.More()) {
      solid = it.Current();
      it.Next();
      if (it.More()) {
        solid.Nullify();
      }
    }
  }
  if (solid.IsNull()) {
    if (offset_trace_on()) {
      offset_trace("across seams: the thickening of " + names_of(body, group) + " gave no single solid: " +
                   thickening_outcome(shell, maker));
    }
    throw std::runtime_error(placed_error(
        "the faces cannot be moved by this distance: " + thickening_failure(maker),
        "thickening " + names_of(body, group) + " by " + std::to_string(distance) +
            " failed (offset error " + std::to_string(static_cast<int>(maker.Error())) + ")",
        places_of(body, group)));
  }
  GProp_GProps props;
  BRepGProp::VolumeProperties(solid, props);
  if (props.Mass() < 0.0) {
    solid.Reverse();
  }
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(apart.Shape());
  const BRepTools_History history(arguments, maker);
  for (int f : group) {
    const TopoDS_Shape face = apart.ModifiedShape(copy.of(body.face(f)));
    for (const TopoDS_Shape& image : history.Modified(face)) {
      if (image.ShapeType() == TopAbs_FACE && !image.IsSame(face)) {
        offsets.push_back({image, body.face_names(f)});
      }
    }
    for (const TopoDS_Shape& image : history.Generated(face)) {
      if (image.ShapeType() == TopAbs_FACE && !image.IsSame(face)) {
        offsets.push_back({image, body.face_names(f)});
      }
    }
  }
  return solid;
}

// How many times the cells' volume an offset across seams may change the
// body's volume by (mitcad#4498): the cells and the strips at the removed
// walls, where a face that stays meets a moved face at a shallow angle
// (a strip a few times as wide as the distance), stay well within it.
constexpr double kCellsChangeAtMost = 5.0;

// (mitcad#4826) How much of the cells' volume the cut (inward) or the fuse
// (outward) must at least take from the body or add to it. A cell lies
// between the moved faces and their new positions, so inward it lies in
// the body and outward outside it, all but where it pokes past a sharp
// edge at an acute angle or through a wall thinner than the distance. A
// cut that took almost nothing of its cells left the body as it was,
// with the faces not moved (a reported rib's walls by -0.1: 0.08 of
// 135 mm³), and the walls' removal after it gave the body back.
constexpr double kCellsChangeAtLeast = 0.5;

// (mitcad#4826) The largest tolerance of the edges and vertices of the
// group's faces in the copy, for the trace: the thickening shares them
// with the cell, and the cut then sees the copy's faces with them.
double largest_tolerance(const Shape& body, const detail::InputCopy& copy, const std::vector<int>& group) {
  double largest = 0.0;
  for (int f : group) {
    const TopoDS_Shape face = copy.of(body.face(f));
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      largest = std::max(largest, BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
    }
    for (TopExp_Explorer it(face, TopAbs_VERTEX); it.More(); it.Next()) {
      largest = std::max(largest, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
    }
  }
  return largest;
}

// (mitcad#4826) Where the cell lies against the body, for the trace: for
// each face of the group, whether the point half the distance off a point
// inside it along its normal (out of the material) lies in the cell and in
// the body (inward both: in, in; outward: in, out), and the cell's volume
// inside the body (inward: all of it; outward: none).
std::string cell_placement(const Shape& body, const detail::InputCopy& copy, const std::vector<int>& group,
                           const TopoDS_Shape& cell, double distance) {
  const auto state = [](const TopoDS_Shape& solid, const gp_Pnt& point) {
    BRepClass3d_SolidClassifier classifier(solid, point, 1.0e-7);
    switch (classifier.State()) {
    case TopAbs_IN:
      return "in";
    case TopAbs_OUT:
      return "out";
    case TopAbs_ON:
      return "on";
    default:
      return "unknown";
    }
  };
  std::string line;
  for (int f : group) {
    const TopoDS_Face& face = body.face(f);
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    BRepTopAdaptor_FClass2d classifier(face, Precision::PConfusion());
    const BRepAdaptor_Surface surface(face);
    std::optional<gp_Pnt2d> inside;
    for (int a = 0; a < 24 && !inside; ++a) {
      for (int b = 0; b < 24 && !inside; ++b) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / 24.0, v0 + (v1 - v0) * (b + 0.5) / 24.0);
        if (classifier.Perform(uv) == TopAbs_IN) {
          inside = uv;
        }
      }
    }
    line += (line.empty() ? "" : "; ") + detail::primary_name(body, f) + ": ";
    if (!inside) {
      line += "no point inside";
      continue;
    }
    gp_Pnt point;
    gp_Vec du, dv;
    surface.D1(inside->X(), inside->Y(), point, du, dv);
    gp_Vec normal = du.Crossed(dv);
    if (normal.Magnitude() < Precision::Confusion()) {
      line += "no normal";
      continue;
    }
    normal.Normalize();
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    const gp_Pnt half = point.Translated(normal * (distance / 2.0));
    line += std::string("cell ") + state(cell, half) + ", body " + state(copy.shape(), half);
  }
  BRepAlgoAPI_Common common;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(copy.shape());
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(cell);
  common.SetArguments(arguments);
  common.SetTools(tools);
  common.SetNonDestructive(true);
  detail::build(common);
  line += "; the cell's volume inside the body ";
  line += common.IsDone() && !common.HasErrors() ? std::to_string(detail::volume_of(common.Shape())) : "unknown";
  return line;
}

// (mitcad#4974) For the trace: the cell's faces that are neither a moved
// face nor an offset of one, that is the walls the thickening builds along
// the moved faces' free edges, where one of their edges has a tolerance of
// a tenth of the distance or more (on the reported rib the moved faces'
// boundaries came out of the thickening with 0.9 mm and 69 mm, the cells
// invalid, and the cut then saw the cells' 0.1 mm as nothing). Each such
// wall with its surface type and each edge's curve type, the 3D curve's
// range, length, tolerance, the SameParameter and SameRange flags, and
// whether it is a moved face's edge (with its range on that face) or an
// offset's.
std::string wide_walls(const Shape& body, const detail::InputCopy& copy, const std::vector<int>& group,
                       const TopoDS_Shape& cell, const std::vector<Shape::NamedFace>& offsets,
                       std::size_t first_offset, double distance) {
  // The moved faces in the cell: the thickening is given them with edges
  // and vertices of their own but on the copy's surfaces (cell_of).
  std::vector<std::pair<const Geom_Surface*, int>> surfaces;
  for (int f : group) {
    surfaces.emplace_back(BRep_Tool::Surface(TopoDS::Face(copy.of(body.face(f)))).get(), f);
  }
  ShapeMap moved_faces;
  ShapeMap moved_edges;
  std::vector<std::pair<TopoDS_Face, int>> moved_of;
  for (TopExp_Explorer it(cell, TopAbs_FACE); it.More(); it.Next()) {
    const Geom_Surface* surface = BRep_Tool::Surface(TopoDS::Face(it.Current())).get();
    for (const auto& [s, f] : surfaces) {
      if (s == surface) {
        moved_faces.Add(it.Current());
        TopExp::MapShapes(it.Current(), TopAbs_EDGE, moved_edges);
        moved_of.emplace_back(TopoDS::Face(it.Current()), f);
      }
    }
  }
  ShapeMap offset_faces;
  ShapeMap offset_edges;
  for (std::size_t i = first_offset; i < offsets.size(); ++i) {
    offset_faces.Add(offsets[i].face);
    TopExp::MapShapes(offsets[i].face, TopAbs_EDGE, offset_edges);
  }
  const double wide = std::abs(distance) / 10.0;
  std::ostringstream out;
  out << std::setprecision(6);
  int walls = 0;
  int shown = 0;
  for (TopExp_Explorer it(cell, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& wall = TopoDS::Face(it.Current());
    if (moved_faces.Contains(wall) || offset_faces.Contains(wall)) {
      continue;
    }
    ++walls;
    double widest = 0.0;
    for (TopExp_Explorer e(wall, TopAbs_EDGE); e.More(); e.Next()) {
      widest = std::max(widest, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
    }
    if (widest < wide || shown >= 8) {
      continue;
    }
    ++shown;
    GProp_GProps area;
    BRepGProp::SurfaceProperties(wall, area);
    out << "; wall " << walls << ": surface type "
        << static_cast<int>(BRepAdaptor_Surface(wall, false).GetType()) << ", area " << area.Mass()
        << ", valid " << (BRepCheck_Analyzer(wall).IsValid() ? "yes" : "no") << ", edges";
    for (TopExp_Explorer e(wall, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      GProp_GProps length;
      BRepGProp::LinearProperties(edge, length);
      double first = 0.0;
      double last = 0.0;
      const Handle(Geom_Curve) curve = BRep_Tool::Curve(edge, first, last);
      out << " [";
      if (moved_edges.Contains(edge)) {
        out << "the moved face's";
      } else if (offset_edges.Contains(edge)) {
        out << "the offset's";
      } else {
        out << "the wall's";
      }
      out << ", curve type "
          << (curve.IsNull() ? std::string("none")
                             : std::to_string(static_cast<int>(GeomAdaptor_Curve(curve).GetType())))
          << ", range " << first << " to " << last << ", length " << length.Mass() << ", tolerance "
          << BRep_Tool::Tolerance(edge) << ", same parameter " << (BRep_Tool::SameParameter(edge) ? "yes" : "no")
          << ", same range " << (BRep_Tool::SameRange(edge) ? "yes" : "no");
      if (moved_edges.Contains(edge)) {
        for (const auto& [moved, f] : moved_of) {
          ShapeMap edges;
          TopExp::MapShapes(moved, TopAbs_EDGE, edges);
          if (edges.Contains(edge)) {
            double u0 = 0.0;
            double u1 = 0.0;
            BRep_Tool::Range(edge, moved, u0, u1);
            out << ", on " << detail::primary_name(body, f) << " " << u0 << " to " << u1;
          }
        }
      }
      out << "]";
    }
  }
  return std::to_string(walls) + " walls, " + std::to_string(shown) + " with an edge's tolerance of " +
         std::to_string(wide) + " or more" + out.str();
}

// (mitcad#4913) For the trace, where the cut (inward) or the join
// (outward) of the cells changed the body by less than it should: the
// boolean's warnings, each cell's validity and faces, and the change made
// by each cell alone, by the cells copied so that they share no sub-shape
// with the body, and by the cells with a fuzzy value, so that the trace
// tells a cell that lies outside the body from a boolean that did not see
// it inside.
std::string cut_diagnosis(const TopoDS_Shape& body, const std::vector<TopoDS_Shape>& cells, bool inward,
                          const BRepAlgoAPI_BooleanOperation& done) {
  const double before = detail::volume_of(body);
  const auto change = [&](const std::vector<TopoDS_Shape>& tools, double fuzzy) {
    BRepAlgoAPI_Cut cut;
    BRepAlgoAPI_Fuse fuse;
    BRepAlgoAPI_BooleanOperation& operation = inward ? static_cast<BRepAlgoAPI_BooleanOperation&>(cut)
                                                     : static_cast<BRepAlgoAPI_BooleanOperation&>(fuse);
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(body);
    NCollection_List<TopoDS_Shape> list;
    for (const TopoDS_Shape& tool : tools) {
      list.Append(tool);
    }
    operation.SetArguments(arguments);
    operation.SetTools(list);
    operation.SetNonDestructive(true);
    if (fuzzy > 0.0) {
      operation.SetFuzzyValue(fuzzy);
    }
    detail::build(operation);
    if (!operation.IsDone() || operation.HasErrors()) {
      return std::string("failed");
    }
    return std::to_string(detail::volume_of(operation.Shape()) - before);
  };
  // (mitcad#4974) The largest tolerance of a shape's edges and vertices: a
  // cell's two sides lie the distance apart, and a boolean takes sub-shapes
  // whose tolerances reach each other as one.
  const auto largest = [](const TopoDS_Shape& shape) {
    double tolerance = 0.0;
    for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
      tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
    }
    for (TopExp_Explorer it(shape, TopAbs_VERTEX); it.More(); it.Next()) {
      tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
    }
    return tolerance;
  };
  std::ostringstream warnings;
  done.DumpWarnings(warnings);
  std::string text = warnings.str();
  std::replace(text.begin(), text.end(), '\n', ' ');
  std::string line = "the boolean's warnings: " + (text.empty() ? std::string("none") : text) +
                     "; the body's largest tolerance " + std::to_string(largest(body));
  std::vector<TopoDS_Shape> copies;
  for (std::size_t i = 0; i < cells.size(); ++i) {
    int faces = 0;
    for (TopExp_Explorer it(cells[i], TopAbs_FACE); it.More(); it.Next()) {
      ++faces;
    }
    line += "; cell " + std::to_string(i + 1) + ": " + std::to_string(faces) + " faces, valid " +
            (BRepCheck_Analyzer(cells[i]).IsValid() ? "yes" : "no") + ", largest tolerance " +
            std::to_string(largest(cells[i])) + ", alone changes the body by " + change({cells[i]}, 0.0);
    copies.push_back(BRepBuilderAPI_Copy(cells[i]).Shape());
  }
  line += "; the cells copied change it by " + change(copies, 0.0);
  line += "; the cells with a fuzzy value of 1e-4 by " + change(cells, 1.0e-4);
  return line;
}

ShapePtr offset_across_seams(const std::string& feature, const Shape& body,
                             const std::vector<int>& chosen, const std::vector<Seam>& seams,
                             double distance) {
  const detail::InputCopy copy(body.occt());
  std::vector<TopoDS_Shape> cells;
  std::vector<Shape::NamedFace> offsets;
  for (const std::vector<int>& group : sharing_edges(body, chosen)) {
    const double tolerance_before = offset_trace_on() ? largest_tolerance(body, copy, group) : 0.0;
    const std::size_t first_offset = offsets.size();
    cells.push_back(cell_of(body, copy, group, distance, offsets));
    // (mitcad#4498) Each step's volume in the trace (MITCAD_IMPORT_TRACE).
    offset_trace("across seams: the cell of " + names_of(body, group) + " has the volume " +
                 std::to_string(detail::volume_of(cells.back())) + " (the body " +
                 std::to_string(detail::volume_of(body.occt())) + ")");
    // (mitcad#4826) And where it lies against the body, and how far the
    // thickening widened the tolerances it shares with the copy.
    if (offset_trace_on()) {
      offset_trace("across seams: the cell against the body: " +
                   cell_placement(body, copy, group, cells.back(), distance) +
                   "; the largest tolerance on the faces' boundaries: " + std::to_string(tolerance_before) +
                   " before the thickening, " + std::to_string(largest_tolerance(body, copy, group)) + " after");
      offset_trace("across seams: the cell's walls: " +
                   wide_walls(body, copy, group, cells.back(), offsets, first_offset, distance));
    }
  }
  double cells_volume = 0.0;
  for (const TopoDS_Shape& cell : cells) {
    cells_volume += std::abs(detail::volume_of(cell));
  }
  const double body_volume = detail::volume_of(body.occt());
  BRep_Builder builder;
  TopoDS_Compound together;
  builder.MakeCompound(together);
  for (const TopoDS_Shape& cell : cells) {
    builder.Add(together, cell);
  }
  const Shape offset(together, offsets);
  // The body with the cells removed (inward) or added (outward), on the copy
  // whose faces' surfaces the cells' moved faces lie on (mitcad#4974: with
  // edges and vertices of their own).
  const bool inward = distance < 0.0;
  BRepAlgoAPI_Cut cut;
  BRepAlgoAPI_Fuse fuse;
  BRepAlgoAPI_BooleanOperation& operation = inward ? static_cast<BRepAlgoAPI_BooleanOperation&>(cut)
                                                   : static_cast<BRepAlgoAPI_BooleanOperation&>(fuse);
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(copy.shape());
  NCollection_List<TopoDS_Shape> tools;
  for (const TopoDS_Shape& cell : cells) {
    tools.Append(cell);
  }
  operation.SetArguments(arguments);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  detail::build(operation);
  if (!operation.IsDone() || operation.HasErrors()) {
    throw std::runtime_error(placed_error(
        inward ? "the moved faces' new positions could not be cut into the body"
               : "the moved faces' new positions could not be joined to the body",
        std::string(inward ? "cut" : "fuse") + " of the thickened faces " + names_of(body, chosen) +
            " failed",
        places_of(body, chosen)));
  }
  operation.SimplifyResult();
  const double cut_volume = detail::volume_of(operation.Shape());
  offset_trace(std::string("across seams: the body ") + (inward ? "less" : "with") + " the cells has the volume " +
               std::to_string(cut_volume));
  // (mitcad#4826) Refused where the cells did not go into (or onto) the
  // body: the faces would come out where they were.
  if (std::abs(cut_volume - body_volume) < kCellsChangeAtLeast * cells_volume) {
    if (offset_trace_on()) {
      offset_trace("across seams: the cells changed the body too little: " +
                   cut_diagnosis(copy.shape(), cells, inward, operation));
    }
    throw std::runtime_error(placed_error(
        inward ? "the material between the moved faces and their new positions could not be removed from the body"
               : "the material between the moved faces and their new positions could not be added to the body",
        std::string(inward ? "cut" : "fuse") + " of the thickened faces " + names_of(body, chosen) +
            " changed the volume by " + std::to_string(std::abs(cut_volume - body_volume)) + " of the cells' " +
            std::to_string(cells_volume),
        places_of(body, chosen)));
  }
  detail::FaceNamer namer(operation.Shape());
  namer.carry(operation, body, copy);
  // The faces without a name take those of the moved face whose offset they
  // lie on; the rest are the steps, named after the moved face whose seam
  // is nearest, <feature>:step(<face>).
  namer.carry_by_containment(offset, 1.0e-6);
  // A side of a moved face at a sharp edge to a face that stays is a wall
  // along the moved face's normal in the cell; where that face is not square
  // to the moved one, the wall is a face of the result of its own, which
  // starts at the edge. It is removed below, so that the face that stays
  // extends or trims along its own surface to the moved face's new position
  // (mitcad#1973).
  // A wall that lies on the surface of the face that stays (a face square to
  // the moved one, whose wall the kernel did not merge with it) is that
  // face's continuation already and stays.
  const std::vector<std::pair<gp_Pnt, int>> sharp = points_on_sharp_edges(body, chosen, distance);
  std::vector<TopoDS_Shape> walls;
  for (TopExp_Explorer it(namer.result(), TopAbs_FACE); it.More(); it.Next()) {
    if (namer.named(it.Current())) {
      continue;
    }
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (std::any_of(sharp.begin(), sharp.end(), [&face, &body](const std::pair<gp_Pnt, int>& at) {
          return on_face(at.first, face) && !on_surface(face, body.face(at.second));
        })) {
      walls.push_back(face);
      namer.add(face, face_name(feature, "wall", detail::primary_name(body, chosen.front())));
      continue;
    }
    const std::optional<gp_Pnt> point = point_inside(TopoDS::Face(it.Current()));
    const Seam* nearest = &seams.front();
    if (point) {
      double best = -1.0;
      for (const Seam& seam : seams) {
        BRepExtrema_DistShapeShape gap(BRepBuilderAPI_MakeVertex(*point).Vertex(), seam.edge);
        if (gap.IsDone() && (best < 0.0 || gap.Value() < best)) {
          best = gap.Value();
          nearest = &seam;
        }
      }
    }
    namer.add(it.Current(), face_name(feature, "step", detail::primary_name(body, nearest->face)));
  }
  namer.finish();
  ShapePtr moved = namer.shape();
  offset_trace("across seams: " + std::to_string(walls.size()) + " walls at sharp edges to remove, " +
               std::to_string(moved->face_count()) + " faces");
  // The walls removed: the faces around them (the face that stays, the
  // moved face's new position, the steps at its ends) extend or trim along
  // their own surfaces until they close the gap, as when whole faces move.
  // One group of walls that share edges at a time, each on the result of the
  // one before: the kernel fills the gaps of all the groups it is given on
  // the shape before any of them is removed, so where two groups border the
  // same face (the moved face's new position, between the walls at its two
  // ends) the second gap no longer fits that face once the first is closed
  // (mitcad#1974).
  std::vector<std::vector<TopoDS_Shape>> groups;
  for (const TopoDS_Shape& wall : walls) {
    ShapeMap edges;
    TopExp::MapShapes(wall, TopAbs_EDGE, edges);
    std::vector<TopoDS_Shape> group{wall};
    for (auto it = groups.begin(); it != groups.end();) {
      const bool shares = std::any_of(it->begin(), it->end(), [&edges](const TopoDS_Shape& other) {
        for (TopExp_Explorer e(other, TopAbs_EDGE); e.More(); e.Next()) {
          if (edges.Contains(e.Current())) {
            return true;
          }
        }
        return false;
      });
      if (shares) {
        group.insert(group.end(), it->begin(), it->end());
        it = groups.erase(it);
      } else {
        ++it;
      }
    }
    groups.push_back(group);
  }
  // A single curved wall beside a moved torus can span a wide arc even
  // though the gap to close is only the offset's width (mitcad#2457).
  // Extending its neighbours by the arc's bounding-box diagonal lets
  // them intersect distant faces. Try a local extension first.
  // (mitcad#4498) So too beside a moved face on a sphere: extended by the
  // walls' span, its new position runs round the whole sphere (a dome of a
  // slab whose seam lies inside it spans the whole turn already), and the
  // gap closed with it was a whole half ball, the slab's planes no longer
  // trimming it. Extended by a few times the distance, a face that does not
  // span the whole turn (the dome on its sphere turned off its pole and
  // seam, with_spheres_turned) meets the planes beside it.
  const bool on_sphere = std::any_of(chosen.begin(), chosen.end(), [&body](int f) {
    return BRepAdaptor_Surface(body.face(f)).GetType() == GeomAbs_Sphere;
  });
  const bool local_extension =
      on_sphere ||
      (chosen.size() == 1 && walls.size() == 1 &&
       BRepAdaptor_Surface(body.face(chosen.front())).GetType() == GeomAbs_Torus &&
       BRepAdaptor_Surface(TopoDS::Face(walls.front())).GetType() == GeomAbs_BSplineSurface);
  // (mitcad#4498) The result differs from the body by the cells and, where
  // the walls are removed, by the strips where the faces that stay extend
  // or trim to the moved faces' new positions, each as wide as the distance
  // or a few times that at a slanted edge. A result that grew or shrank by
  // several times the cells did not come from them (the half ball above).
  const auto change_of = [&](const TopoDS_Shape& shape) { return std::abs(detail::volume_of(shape) - body_volume); };
  const auto plausible = [&](const TopoDS_Shape& shape) {
    return change_of(shape) <= kCellsChangeAtMost * cells_volume + kTolerance;
  };
  for (std::size_t i = 0; i < groups.size(); ++i) {
    if (groups[i].empty()) {
      continue; // removed with an earlier group
    }
    std::optional<BRepAlgoAPI_Defeaturing> removal;
    const auto remove = [&](double extension_limit) {
      BRepAlgoAPI_Defeaturing& remover = removal.emplace();
      remover.SetShape(moved->occt());
      for (const TopoDS_Shape& wall : groups[i]) {
        remover.AddFaceToRemove(wall);
      }
      remover.SetRunParallel(false);
      remover.SetToFillHistory(true);
      remover.SetMaximumFaceExtension(extension_limit);
      detail::build(remover);
      return remover.IsDone() && !remover.HasErrors() &&
             !remover.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature)) &&
             std::all_of(groups[i].begin(), groups[i].end(),
                         [&remover](const TopoDS_Shape& wall) { return remover.IsDeleted(wall); });
    };
    bool removed_locally = false;
    if (local_extension) {
      try {
        // Leave room beyond the swept strip without extending over much
        // of a long wall's span. The default search can still close gaps
        // that need a greater reach.
        Bnd_Box gap;
        for (const TopoDS_Shape& wall : groups[i]) {
          BRepBndLib::Add(wall, gap);
        }
        const double local_span = std::min(3.0 * std::abs(distance), std::sqrt(gap.SquareExtent()) / 16.0);
        removed_locally = remove(local_span) && !removal->Shape().IsNull() &&
                          BRepCheck_Analyzer(removal->Shape()).IsValid() && plausible(removal->Shape());
      } catch (const Standard_OutOfMemory&) {
        throw;
      } catch (const Standard_Failure&) {
        // A narrower extension can fail to reach the intersection.
      }
    }
    if (!removed_locally && !remove(0.0)) {
      throw std::runtime_error(placed_error(
          "the faces around the moved faces cannot be extended or trimmed along their surfaces to meet "
          "their new positions",
          "removing the walls at the sharp edges of " + names_of(body, chosen) + " failed",
          places_of(body, chosen)));
    }
    BRepAlgoAPI_Defeaturing& remover = *removal;
    // The walls still to remove, as they are in this result.
    for (std::size_t j = i + 1; j < groups.size(); ++j) {
      std::vector<TopoDS_Shape> images;
      for (const TopoDS_Shape& wall : groups[j]) {
        if (remover.IsDeleted(wall)) {
          continue;
        }
        const NCollection_List<TopoDS_Shape>& modified = remover.Modified(wall);
        if (modified.IsEmpty()) {
          images.push_back(wall);
        }
        for (const TopoDS_Shape& image : modified) {
          images.push_back(image);
        }
      }
      groups[j] = images;
    }
    detail::FaceNamer extended(remover.Shape());
    extended.carry(remover, *moved);
    extended.finish();
    moved = extended.shape();
    offset_trace("across seams: " + std::to_string(groups[i].size()) + " walls removed" +
                 (removed_locally ? " locally" : "") + ", the volume " + std::to_string(detail::volume_of(moved->occt())) +
                 " in " + std::to_string(moved->face_count()) + " faces");
  }
  // (mitcad#4498) Refused where the change is far off the cells (above).
  if (!plausible(moved->occt())) {
    throw std::runtime_error(placed_error(
        "the moved faces' new positions could not be closed with the faces around them",
        "offset across seams of " + names_of(body, chosen) + " changed the volume by " +
            std::to_string(change_of(moved->occt())) + ", more than " + std::to_string(kCellsChangeAtMost) +
            " times the cells' " + std::to_string(cells_volume),
        places_of(body, chosen)));
  }
  return moved;
}

// True when the planar face, moved `distance` along its normal out of the
// material (negative: into it), reaches the body's surface on the far side
// (mitcad#2381): the region it sweeps, continued a little past where it
// stops, does not lie inside the body. Moved there by the offset, the face
// would stay as a face of no thickness on that surface (a pocket's floor
// onto the outside face under it caps the opening) or pass through the
// body; the region between the faces and the target is removed instead
// (replace_by_slab), which opens the wall between.
bool reaches_far_side(const Shape& body, int face, double distance) {
  if (!(distance < -kTolerance)) {
    return false;
  }
  const std::optional<gp_Pln> plane = detail::face_plane(body.face(face));
  if (!plane) {
    return false;
  }
  // Far enough past the target that a wall the target lands on shows as a
  // part of the swept region outside the body (at least 1e-3 of it).
  const double past = std::max(0.01, 1.0e-3 * -distance);
  // On a copy of the face: the body stays as it is.
  BRepPrimAPI_MakePrism sweep(body.face(face), gp_Vec(plane->Axis().Direction()) * (distance - past),
                              true);
  if (!sweep.IsDone()) {
    return false;
  }
  const double swept = std::abs(detail::closed_volume_of(sweep.Shape()));
  if (!(swept > 0.0)) {
    return false;
  }
  BRepAlgoAPI_Common common;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(body.occt());
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(sweep.Shape());
  common.SetArguments(arguments);
  common.SetTools(tools);
  common.SetNonDestructive(true);
  detail::build(common);
  if (!common.IsDone() || common.HasErrors()) {
    // Not measured: the faces move by the offset, as they did before this
    // check.
    return false;
  }
  const double inside = std::abs(detail::closed_volume_of(common.Shape()));
  return swept - inside > 1.0e-6 * swept;
}

// How far a face beside a moved one may reach past the moved face's new
// place and still count as passed over (passes_over_neighbour): the
// rounding of positions the earlier features computed, far below any wall
// a design has.
constexpr double kPassedOver = 1.0e-4;

// True when a planar face, moved its distance along its normal, passes over
// a face beside it (mitcad#2541, GitHub #717): a face that stays, shares an
// edge with the moved face and lies wholly between the face's place and
// its new one along the normal. Such a face shrinks to nothing (the 3 mm
// wall between a shell's inner ceiling and the rim below it when either
// goes onto the other's plane, a pocket's walls when its floor goes onto
// the top) or would have to turn inside out. The geometry kernel's offset
// extends and shortens the faces beside the moved ones along their
// surfaces but never removes one: on the reported shelled body it stopped
// with an internal lookup failure ("NCollection_DataMap::Find"). The region
// between the faces and the target is added or removed instead
// (replace_by_slab), which takes the face passed over with it.
bool passes_over_neighbour(const Shape& body, const std::vector<std::pair<int, double>>& moves) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>
      ancestors;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, ancestors);
  const auto is_moved = [&moves](int g) {
    return std::any_of(moves.begin(), moves.end(), [g](const auto& move) { return move.first == g; });
  };
  for (const auto& move : moves) {
    const int face = move.first;
    const double distance = move.second;
    const std::optional<gp_Pln> plane = detail::face_plane(body.face(face));
    if (!plane || !(std::abs(distance) > kPassedOver)) {
      continue;
    }
    const gp_Dir normal = plane->Axis().Direction();
    const double level = gp_Vec(plane->Location().XYZ()).Dot(gp_Vec(normal));
    // The span the face sweeps along its normal.
    const double low = std::min(level, level + distance) - kPassedOver;
    const double high = std::max(level, level + distance) + kPassedOver;
    for (TopExp_Explorer it(body.face(face), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge) || !ancestors.Contains(edge)) {
        continue;
      }
      for (const TopoDS_Shape& other : ancestors.FindFromKey(edge)) {
        const int g = body.face_index(other);
        if (g < 0 || is_moved(g)) {
          continue;
        }
        const std::pair<double, double> extent = extent_along(TopoDS::Face(other), normal);
        // A wall (not a face in the moved face's plane) within the span.
        if (extent.second - extent.first > kPassedOver && extent.first >= low && extent.second <= high) {
          return true;
        }
      }
    }
  }
  return false;
}

// Points inside the face: a grid of `count` along each of its parameters,
// those in the face.
std::vector<gp_Pnt> points_in_face(const TopoDS_Face& face, int count = 5) {
  std::vector<gp_Pnt> points;
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const BRepAdaptor_Surface surface(face);
  BRepTopAdaptor_FClass2d classifier(face, Precision::PConfusion());
  for (int i = 0; i < count; ++i) {
    for (int j = 0; j < count; ++j) {
      const gp_Pnt2d uv(u1 + (u2 - u1) * (i + 0.5) / count, v1 + (v2 - v1) * (j + 0.5) / count);
      if (classifier.Perform(uv) == TopAbs_IN) {
        points.push_back(surface.Value(uv.X(), uv.Y()));
      }
    }
  }
  return points;
}

// The faces of `result` holding the name (or its pieces "<name>#k").
std::vector<int> faces_holding(const Shape& result, const std::string& name) {
  std::vector<int> faces;
  for (int f = 0; f < result.face_count(); ++f) {
    for (const std::string& held : result.face_names(f)) {
      if (held == name || held.rfind(name + "#", 0) == 0) {
        faces.push_back(f);
        break;
      }
    }
  }
  return faces;
}

// Offset Face of planar faces (mitcad#2981): every moved face of `body`
// (`chosen`, in `from`, its normal out of the material) must be in `from`
// moved `distance` along that normal in `result`. Where a moved face has no
// image, it may only have gone into material the body already had there
// (a face moved out into another part of the body); a face moved out over
// nothing must be there. A result where it is not (the whole sphere back
// where its flat was moved out beside a boss at the flat's edge, a top
// left at the floor of a notch at its edge) is refused in words: a wrong
// body never passes.
void require_moved_faces_at(const Shape& body, const std::vector<int>& chosen, const gp_Pln& from,
                            double distance, const Shape& result) {
  const gp_Dir normal = from.Axis().Direction();
  const gp_Pln to = from.Translated(gp_Vec(normal) * distance);
  constexpr double kOff = 1.0e-5;
  const auto refuse = [](const std::string& name) {
    throw std::runtime_error(
        face_error(name, "the offset failed; the body it built does not have the moved face at the given distance",
                   "the offset failed; the body it built does not have face " + name + " at the given distance"));
  };
  std::optional<BRepClass3d_SolidClassifier> before;
  for (const int f : chosen) {
    const std::string name = detail::primary_name(body, f);
    if (name.empty()) {
      continue;
    }
    const std::vector<int> images = faces_holding(result, name);
    for (const int image : images) {
      const std::optional<gp_Pln> plane = detail::face_plane(result.face(image));
      if (!plane || !plane->Axis().Direction().IsParallel(normal, 1.0e-9)) {
        refuse(name);
      }
      for (const gp_Pnt& point : points_in_face(result.face(image))) {
        if (to.Distance(point) > kOff) {
          refuse(name);
        }
      }
    }
    if (!images.empty() || !(distance > 0.0)) {
      continue;
    }
    if (!before) {
      before.emplace(body.occt());
    }
    const double past = std::min(0.01, 0.1 * distance);
    for (const gp_Pnt& point : points_in_face(body.face(f))) {
      before->Perform(point.Translated(gp_Vec(normal) * (distance + past)), kOff);
      if (before->State() != TopAbs_IN) {
        refuse(name);
      }
    }
  }
}

// Offset Face moving planar faces out of the material (`chosen`, moved
// `distance`): a face beside a moved one across an edge, on a ball or on a
// ring whose axis is the moved face's normal, ends at its top: its surface
// reaches no further along the normal than its centre plus its (tube's)
// radius. Moved past that, the face beside cannot be extended to meet the
// moved face, and no body has the face there (a ball's flat cap moved out
// past the ball's top: the kernel's offset built no solid). Refused in
// words, the faces painted (mitcad#2968).
void require_reach_of_neighbours(const Shape& body, const std::vector<int>& chosen, double distance) {
  if (!(distance > 0.0)) {
    return;
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  const std::set<int> moved(chosen.begin(), chosen.end());
  for (const int f : chosen) {
    const std::optional<gp_Pln> from = detail::face_plane(body.face(f));
    if (!from) {
      continue;
    }
    // The normal out of the material (as offset_faces moves it) and the
    // moved plane's level along it.
    const gp_Dir normal = from->Axis().Direction();
    const double level = gp_Vec(from->Location().XYZ()).Dot(gp_Vec(normal)) + distance;
    for (TopExp_Explorer it(body.face(f), TopAbs_EDGE); it.More(); it.Next()) {
      const int e = faces_of.FindIndex(it.Current());
      if (e == 0) {
        continue;
      }
      for (const TopoDS_Shape& other : faces_of(e)) {
        const int g = body.face_index(other);
        if (g < 0 || moved.count(g) > 0) {
          continue;
        }
        const BRepAdaptor_Surface surface(body.face(g), false);
        double reach = std::numeric_limits<double>::infinity();
        if (surface.GetType() == GeomAbs_Sphere) {
          const gp_Sphere ball = surface.Sphere();
          reach = gp_Vec(ball.Location().XYZ()).Dot(gp_Vec(normal)) + ball.Radius();
        } else if (surface.GetType() == GeomAbs_Torus) {
          const gp_Torus ring = surface.Torus();
          if (ring.Axis().Direction().IsParallel(normal, 1.0e-9)) {
            reach = gp_Vec(ring.Location().XYZ()).Dot(gp_Vec(normal)) + ring.MinorRadius();
          }
        }
        if (level > reach + 1.0e-6) {
          const std::string name = detail::primary_name(body, f);
          const std::string beside = detail::primary_name(body, g);
          char past[32];
          std::snprintf(past, sizeof past, "%.6g", level - reach);
          const std::string said = "the offset failed; moved that far, the face would lie beyond the end of the "
                                   "round face beside it, which cannot be extended to meet it there";
          throw std::invalid_argument(placed_error(
              said,
              said + " (face " + name + " would lie " + past + " mm past the furthest point of face " + beside +
                  ")",
              {face_place(name), face_place(beside)}));
        }
      }
    }
  }
}

// Offset Face of planar faces between walls (mitcad#3852, GitHub
// mitcad/Mitcad#1342): true when every face beside the chosen faces across
// an edge is a wall along their normal, a plane the normal lies in, or a
// cylinder or an extruded surface whose axis or direction is the normal.
// Moved along the normal, the faces then leave each wall on its own
// surface, only shorter or longer, and change nothing else: the offset of
// the whole body gives the body with the region the faces sweep removed
// (into the material) or added (out of it), the region those walls bound.
// Where that region lies wholly inside the body and passes over no wall,
// the region alone is removed (move_planar_faces with its whole region),
// which builds only where the faces are and is quick on a body of many
// faces elsewhere (a shelled cylinder's rim lowered above patterned detail
// on its side, whose preview through the offset of the whole body, which
// rebuilds every face, reached the time limit).
bool between_walls_along(const Shape& body, const std::vector<int>& chosen, const gp_Dir& normal) {
  constexpr double kAlong = 1.0e-9;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  const std::set<int> moved(chosen.begin(), chosen.end());
  bool any = false;
  for (const int f : chosen) {
    for (TopExp_Explorer it(body.face(f), TopAbs_EDGE); it.More(); it.Next()) {
      const int e = faces_of.FindIndex(it.Current());
      if (e == 0 || BRep_Tool::Degenerated(TopoDS::Edge(it.Current()))) {
        continue;
      }
      for (const TopoDS_Shape& other : faces_of(e)) {
        const int g = body.face_index(other);
        if (g < 0 || moved.count(g) > 0) {
          continue;
        }
        const BRepAdaptor_Surface surface(body.face(g), false);
        bool along = false;
        switch (surface.GetType()) {
        case GeomAbs_Plane:
          along = std::abs(surface.Plane().Axis().Direction().Dot(normal)) <= kAlong;
          break;
        case GeomAbs_Cylinder:
          along = surface.Cylinder().Axis().Direction().IsParallel(normal, kAlong);
          break;
        case GeomAbs_SurfaceOfExtrusion:
          along = surface.Direction().IsParallel(normal, kAlong);
          break;
        default:
          break;
        }
        if (!along) {
          return false;
        }
        any = true;
      }
    }
  }
  return any;
}

// Whether the offset of faces is traced (mitcad#4443): MITCAD_IMPORT_TRACE,
// the import's trace, is set.
bool offset_trace_on() {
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

// Writes "offset faces trace: <line>" to stderr when offset_trace_on().
void offset_trace(const std::string& line) {
  if (offset_trace_on()) {
    std::fprintf(stderr, "offset faces trace: %s\n", line.c_str());
    std::fflush(stderr);
  }
}

// A face's surface in a few words for the trace: its type and its sizes
// (mm), a sphere's centre and radius, a torus's centre and radii, a
// cylinder's or cone's radius, a plane's normal.
std::string traced_surface(const TopoDS_Face& face) {
  const BRepAdaptor_Surface s(face, false);
  char text[200];
  switch (s.GetType()) {
  case GeomAbs_Plane: {
    const gp_Dir n = s.Plane().Axis().Direction();
    std::snprintf(text, sizeof text, "plane normal (%.4f, %.4f, %.4f)", n.X(), n.Y(), n.Z());
    break;
  }
  case GeomAbs_Cylinder:
    std::snprintf(text, sizeof text, "cylinder r %.6f", s.Cylinder().Radius());
    break;
  case GeomAbs_Cone:
    std::snprintf(text, sizeof text, "cone r %.6f angle %.6f", s.Cone().RefRadius(), s.Cone().SemiAngle());
    break;
  case GeomAbs_Sphere: {
    const gp_Pnt c = s.Sphere().Location();
    std::snprintf(text, sizeof text, "sphere at (%.6f, %.6f, %.6f) r %.6f", c.X(), c.Y(), c.Z(),
                  s.Sphere().Radius());
    break;
  }
  case GeomAbs_Torus: {
    const gp_Pnt c = s.Torus().Location();
    std::snprintf(text, sizeof text, "torus at (%.6f, %.6f, %.6f) R %.6f r %.6f", c.X(), c.Y(), c.Z(),
                  s.Torus().MajorRadius(), s.Torus().MinorRadius());
    break;
  }
  default:
    std::snprintf(text, sizeof text, "surface type %d", static_cast<int>(s.GetType()));
    break;
  }
  return std::string(text) + (face.Orientation() == TopAbs_REVERSED ? " reversed" : "");
}

// With MITCAD_OFFSET_DUMP naming a folder (mitcad#4470), writes the
// kernel offset's exact input (`solid`, the shape given to
// BRepOffset_MakeOffset, its faces those of `body`) there as BREP and traces
// its path and each moved face's number as DRAW's `explode <shape> f`
// numbers them (the order of TopExp::MapShapes, one based) with its
// distance, so that the offset can be run alone in DRAW on the exact body.
void dump_offset_input(const TopoDS_Shape& solid, const std::vector<std::pair<int, double>>& moves) {
  std::string folder;
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_OFFSET_DUMP") == 0 && value != nullptr) {
    folder = value;
    std::free(value);
  }
#else
  if (const char* value = std::getenv("MITCAD_OFFSET_DUMP")) {
    folder = value;
  }
#endif
  if (folder.empty()) {
    return;
  }
  static const std::string stamp = std::to_string(
      std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::system_clock::now().time_since_epoch())
          .count());
  static int count = 0;
  const std::string path = folder + "/offset-" + stamp + "-" + std::to_string(++count) + "-input.brep";
  const bool written = BRepTools::Write(solid, path.c_str());
  std::string numbers;
  for (const auto& [face, distance] : moves) {
    numbers += (numbers.empty() ? "" : " ") + std::to_string(face + 1) + " " + std::to_string(distance);
  }
  std::fprintf(stderr, "offset faces trace: %s %s, moved faces (explode f, distance): %s\n",
               written ? "wrote" : "could not write", path.c_str(), numbers.c_str());
  // (mitcad#5517) The same input in the binary format too: the text format
  // writes the edges' and their curves' ranges and the tolerances with 15
  // digits, and an offset of the body read back from it failed in its
  // first steps where the offset in MitCad went on (DRAW's binrestore reads
  // this one, every number as it was).
  const std::string exact = folder + "/offset-" + stamp + "-" + std::to_string(count) + "-input.bin";
  const bool exact_written = BinTools::Write(solid, exact.c_str());
  std::fprintf(stderr, "offset faces trace: %s %s (the same input, every number exact: DRAW's binrestore)\n",
               exact_written ? "wrote" : "could not write", exact.c_str());
  std::fflush(stderr);
}

// (mitcad#5517) The faces of the kernel offset's input `solid` (its faces
// those of `body`) in the order its step "Making offset faces" takes them
// where it offsets the whole body (the moved faces and those beside them
// come first, by themselves, in the same order: OCCT port patch 5946)
// (BRepLib::SortFaces, as BRepOffset_MakeOffset::MakeOffsetFaces sorts
// them), so that an item of that step in the trace names its face: each
// with its number here, its surface (a B-spline's degrees and poles, and
// whether it is rational) and its offset where it moves.
void trace_kernel_face_order(const Shape& body, const TopoDS_Shape& solid,
                             const std::vector<std::pair<int, double>>& moves) {
  NCollection_List<TopoDS_Shape> sorted;
  BRepLib::SortFaces(solid, sorted);
  std::string order;
  int item = 0;
  for (const TopoDS_Shape& shape : sorted) {
    const TopoDS_Face& face = TopoDS::Face(shape);
    const int index = body.face_index(face);
    TopLoc_Location location;
    occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
    if (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
            occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
      surface = trimmed->BasisSurface();
    }
    std::string words;
    if (const occ::handle<Geom_BSplineSurface> spline = occ::down_cast<Geom_BSplineSurface>(surface)) {
      char text[120];
      std::snprintf(text, sizeof text, "B-spline %d/%d, poles %dx%d%s", spline->UDegree(), spline->VDegree(),
                    spline->NbUPoles(), spline->NbVPoles(),
                    spline->IsURational() || spline->IsVRational() ? ", rational" : "");
      words = text;
    } else {
      words = traced_surface(face);
    }
    const auto moved = std::find_if(moves.begin(), moves.end(), [index](const auto& move) { return move.first == index; });
    if (moved != moves.end()) {
      words += ", moved " + std::to_string(moved->second) + " mm";
    }
    order += (order.empty() ? "" : "; ") + std::to_string(++item) + ": #" + std::to_string(index) + " " + words;
  }
  offset_trace("the kernel's offset takes the faces in this order (its item of Making offset faces: #the face's "
               "number in the offset faces trace, its surface): " +
               order);
}

// Traces an offset of faces (offset_trace_on, mitcad#4443): the distance,
// each moved face's surface, and each of its edges with the face beyond it,
// that face's surface, whether it moves too and how the two meet there by
// the geometry kernel's own analysis of the body (convex, concave, tangent,
// mixed), where the offset of the body rebuilds the faces round the moved
// ones.
void trace_offset(const Shape& body, const std::vector<int>& chosen, double distance) {
  if (!offset_trace_on()) {
    return;
  }
  offset_trace("distance " + std::to_string(distance) + " mm, " + std::to_string(chosen.size()) + " of " +
               std::to_string(body.face_count()) + " faces");
  const BRepOffset_Analyse analyse(body.occt(), 4.0 * std::asin(kTolerance / (std::abs(distance * 0.5) + kTolerance)));
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, faces_of);
  const auto kind = [](ChFiDS_TypeOfConcavity type) {
    switch (type) {
    case ChFiDS_Concave:
      return "concave";
    case ChFiDS_Convex:
      return "convex";
    case ChFiDS_Tangential:
      return "tangent";
    case ChFiDS_FreeBound:
      return "free";
    case ChFiDS_Mixed:
      return "mixed";
    default:
      return "other";
    }
  };
  for (const int f : chosen) {
    offset_trace("face " + std::to_string(f) + " " + detail::primary_name(body, f) + ": " +
                 traced_surface(body.face(f)));
    for (TopExp_Explorer it(body.face(f), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      std::string kinds;
      for (const BRepOffset_Interval& interval : analyse.Type(edge)) {
        kinds += std::string(kinds.empty() ? "" : "+") + kind(interval.Type());
      }
      const int e = faces_of.FindIndex(edge);
      std::string beyond = "no face beyond";
      if (e > 0) {
        for (const TopoDS_Shape& other : faces_of(e)) {
          const int g = body.face_index(other);
          if (g == f) {
            continue;
          }
          const bool moves = std::find(chosen.begin(), chosen.end(), g) != chosen.end();
          beyond = "face " + std::to_string(g) + (moves ? " (moved too) " : " ") + traced_surface(TopoDS::Face(other));
        }
      }
      const BRepAdaptor_Curve curve(edge);
      offset_trace("  edge " + std::string(kinds.empty() ? "unanalysed" : kinds) + ", parameter span " +
                   std::to_string(curve.LastParameter() - curve.FirstParameter()) + ", curve type " +
                   std::to_string(static_cast<int>(curve.GetType())) + ", to " + beyond);
    }
  }
}

// The faces `chosen` of `body` offset by `distance`: offset_faces once the
// chain is closed and the neighbours' reach checked, on the body or on the
// body with its faces on spheres turned off their poles and seams
// (with_spheres_turned, mitcad#4498).
ShapePtr offset_chosen(const std::string& feature, const Shape& body, const std::vector<int>& chosen,
                       double distance) {
  {
    // Where a moved face continues smoothly into a face that stays (the
    // pieces of a split face, a face tangent to a rounding that stays), the
    // geometry kernel's offset of the body cannot move it: it gives faces
    // tangent to each other one distance, so beside a piece of the same
    // surface it would move the pieces that stay as well. There the seam
    // becomes a step (mitcad#1928, mitcad#1947, mitcad#1973).
    const std::vector<Seam> seams = seams_of(body, chosen);
    if (!seams.empty()) {
      ShapePtr result = offset_across_seams(feature, body, chosen, seams, distance);
      check_result(result, "the offset");
      return result;
    }
    // Planar faces in one plane (mitcad#2548): onto the level of another
    // planar face of the body where they end within detail::kPlanarLevel
    // of it, and across the body's other faces where the offset of the
    // body cannot follow (a raised block's end offset flush with the side
    // of the base under it, or past it), as Move Face's.
    std::optional<gp_Pln> plane;
    bool lands = false;
    double exact = distance;
    const std::optional<gp_Pln> moved_from = detail::face_plane(body.face(chosen.front()));
    if (const std::optional<gp_Pln>& own = moved_from) {
      const gp_Vec outward(own->Axis().Direction());
      plane = detail::movable_plane(body, chosen, outward * distance);
      if (plane) {
        if (const std::optional<gp_Vec> landed = detail::landing_motion(body, chosen, *plane, outward * distance)) {
          exact = landed->Dot(outward);
          lands = true;
        }
      }
    }
    // With MITCAD_SHELL_TRACE (mitcad#4427): each way's own failure, as
    // only one of them is reported. With MITCAD_IMPORT_TRACE (mitcad#4443)
    // also how long each way took, built or failed.
    const auto traced = [](const char* way, const auto& make) {
      const auto began = std::chrono::steady_clock::now();
      const auto seconds = [&] {
        return std::to_string(std::chrono::duration<double>(std::chrono::steady_clock::now() - began).count());
      };
      try {
        auto result = make();
        offset_trace(std::string(way) + " built in " + seconds() + " s");
        return result;
      } catch (const Cancelled&) {
        throw;
      } catch (const std::exception& error) {
        detail::shell_trace(std::string("offset faces: ") + way + " failed: " + error.what());
        offset_trace(std::string(way) + " failed after " + seconds() + " s: " + failure_words(error));
        throw;
      }
    };
    const auto own_way = [&] {
      std::vector<std::pair<int, double>> moves;
      for (int f : chosen) {
        moves.emplace_back(f, exact);
      }
      NCollection_List<TopoDS_Shape> moved;
      detail::FaceNamer namer = move_faces(body, moves, {}, moved);
      namer.finish();
      ShapePtr result = namer.shape();
      check_result(result, "the offset");
      // Planar faces in one plane where they are moved (mitcad#2981).
      if (plane) {
        require_moved_faces_at(body, chosen, *moved_from, exact, *result);
      }
      // No face around the faces carried past the edge where it runs
      // smoothly into the next face (mitcad#5838, GitHub
      // mitcad/Mitcad#1832: a block's end offset off the curved face the
      // block stands on, past its tangent edge with the flat face beside
      // it), here and in each way below; where every way is refused or
      // fails, this refusal is said before the ways' own reasons
      // (detail::first_of).
      detail::require_not_carried_past(body, chosen, result->occt());
      return result;
    };
    const auto own = [&] { return traced("the offset of the body", own_way); };
    // Where the offset of the body cannot keep its topology (a chamfer
    // offset past the wall it meets, which takes the chamfer away), the
    // regions the faces enclose with the faces around them follow them
    // (mitcad#3469); the offset's own reason where they cannot either.
    const auto region_way = [&] {
      // With the import's trace, the steps' times too (mitcad#5946).
      ShapePtr result = detail::move_through_region(body, chosen, {std::nullopt, exact}, feature,
                                                    offset_trace_on() ? &offset_trace : nullptr);
      check_result(result, "the offset");
      // Planar faces in one plane where they are moved (mitcad#2981).
      if (plane) {
        require_moved_faces_at(body, chosen, *moved_from, exact, *result);
      }
      detail::require_not_carried_past(body, chosen, result->occt());
      return result;
    };
    const auto region = [&] { return traced("the regions the faces enclose", region_way); };
    const auto own_or_region = [&] { return detail::first_of(own, region, 0); };
    // Where the ways below are refused as carried past a smooth edge (the
    // reason said is a CarriedPast), the feature the faces end is trimmed by
    // the body instead (mitcad#5843, GitHub mitcad/Mitcad#1832,
    // detail::feature_trimmed_by_body: the block's end offset past the
    // tangent edge meets the flat face there); where that cannot be built
    // either, the refusal stands.
    const auto trimmed_way = [&] {
      ShapePtr result = detail::feature_trimmed_by_body(
          body, chosen,
          [&](const Shape& part, const std::vector<int>& faces) {
            std::vector<std::pair<int, double>> part_moves;
            for (const int f : faces) {
              part_moves.emplace_back(f, exact);
            }
            NCollection_List<TopoDS_Shape> part_moved;
            detail::FaceNamer namer = move_faces(part, part_moves, {}, part_moved);
            namer.finish();
            ShapePtr made = namer.shape();
            check_result(made, "the offset");
            return made;
          },
          feature);
      check_result(result, "the offset");
      if (plane) {
        require_moved_faces_at(body, chosen, *moved_from, exact, *result);
      }
      detail::require_not_carried_past(body, chosen, result->occt());
      return result;
    };
    const auto or_trimmed = [&](const auto& way) -> ShapePtr {
      std::exception_ptr carried;
      try {
        return way();
      } catch (const detail::CarriedPast&) {
        carried = std::current_exception();
      }
      const detail::FailureSoFar so_far(carried);
      try {
        return traced("the feature trimmed by the body", trimmed_way);
      } catch (const Cancelled&) {
        throw;
      } catch (const std::bad_alloc&) {
        throw;
      } catch (const std::exception&) {
      }
      std::rethrow_exception(carried);
    };
    if (!plane) {
      return or_trimmed(own_or_region);
    }
    // The offset of the body keeps its topology; where the faces'
    // boundaries meet or cross other faces, the region they sweep is added
    // or removed and the faces around are trimmed where they meet. Faces
    // that land on another face's level may join it: there that comes
    // first. Where neither works, the offset's own reason.
    const auto across_way = [&] {
      ShapePtr result = detail::move_planar_faces(body, chosen, *plane,
                                                  gp_Vec(plane->Axis().Direction()) * exact, feature);
      check_result(result, "the offset");
      require_moved_faces_at(body, chosen, *moved_from, exact, *result);
      detail::require_not_carried_past(body, chosen, result->occt());
      return result;
    };
    const auto across = [&] { return traced("the region the faces sweep", across_way); };
    // The regions the faces enclose last (mitcad#3469: a slanted wall
    // offset into the material past a small notch beside its end, which
    // the region the wall sweeps cannot take as the notch's faces bound
    // it), the reason of the offset of the body where nothing works.
    const auto across_or_region = [&] { return detail::first_of(across, region, 0); };
    if (lands) {
      return or_trimmed([&] { return detail::first_of(across, own_or_region, 1); });
    }
    const auto own_first = [&] { return detail::first_of(own, across_or_region, 0); };
    // Lowered between walls along the normal (mitcad#3852,
    // between_walls_along): the region the faces sweep removed first, where
    // it lies wholly inside the body, which gives what the offset of the
    // whole body gives without rebuilding the faces far from them; else as
    // before, with the reason of the offset of the body.
    std::vector<std::pair<int, double>> moves;
    for (const int f : chosen) {
      moves.emplace_back(f, exact);
    }
    if (exact < 0.0 && between_walls_along(body, chosen, plane->Axis().Direction()) &&
        !passes_over_neighbour(body, moves)) {
      const auto removed = [&] {
        ShapePtr result = detail::move_planar_faces(body, chosen, *plane,
                                                    gp_Vec(plane->Axis().Direction()) * exact, feature, true);
        check_result(result, "the offset");
        require_moved_faces_at(body, chosen, *moved_from, exact, *result);
        detail::require_not_carried_past(body, chosen, result->occt());
        return result;
      };
      return or_trimmed([&] { return detail::first_of(removed, own_first, 1); });
    }
    return or_trimmed(own_first);
  }
}

} // namespace

ShapePtr offset_faces(const std::string& feature, const Shape& body,
                      const std::vector<std::string>& faces, double distance,
                      bool tangent_chain) {
  detail::require_finite("offset distance", distance);
  if (distance == 0.0) {
    throw std::invalid_argument("the offset distance must not be zero");
  }
  detail::require_surfaces(body.occt(), "offset faces");
  std::vector<int> chosen = detail::resolve_faces(body, faces, "faces to offset");
  if (tangent_chain) {
    // As Replace Face's: the faces the hover's chain shows (mitcad#2438).
    chosen = detail::tangent_closure(body, chosen);
  }
  require_reach_of_neighbours(body, chosen, distance);
  trace_offset(body, chosen, distance);
  return detail::run("offset faces", [&] {
    // (mitcad#4498) Again with the faces on spheres turned off their poles
    // and seams where the offset fails (a revolved dome cut to a slab).
    return with_spheres_turned(body, "the offset of the faces", &offset_trace, [&](const Shape& on) {
      return offset_chosen(feature, on, chosen, distance);
    }, true);
  });
}

namespace {

// A delete of a wall of a closed channel through a body (mitcad#4226): a
// thin tunnel inside the body whose walls meet each other at concave edges
// all round it, such as the sliver a pipe's cut leaves where it passes
// beside a corner of the body (a piece of its cylinder and two plane strips
// round a curvilinear triangle 0.6 mm across, 44 mm long). The other walls
// cannot close the gap the deleted one leaves: across the channel they
// already meet each other, beyond the deleted wall they only part. The
// delete fills the channel instead: its walls go together (the file's
// delete of such a wall does the same), and the faces at its ends close it.

// Faces meeting at an angle below this (radians) meet smoothly: their edge
// is no corner of a channel.
constexpr double kChannelSmoothAngle = 1.0e-3;
// The most faces round a channel looked for, the deleted one among them.
constexpr std::size_t kChannelWalls = 6;
// The most rings tried, the smallest first.
constexpr std::size_t kChannelTries = 4;

// Whether the edge is concave all along in the kernel's analysis of the body
// (the material round it on more than half a turn).
bool concave_all_along(const BRepOffset_Analyse& analyse, const TopoDS_Edge& edge) {
  const NCollection_List<BRepOffset_Interval>& kinds = analyse.Type(edge);
  if (kinds.IsEmpty()) {
    return false;
  }
  for (const BRepOffset_Interval& kind : kinds) {
    if (kind.Type() != ChFiDS_Concave) {
      return false;
    }
  }
  return true;
}

// Whether two edges have no vertex in common.
bool apart(const TopoDS_Edge& a, const TopoDS_Edge& b) {
  TopoDS_Vertex a1;
  TopoDS_Vertex a2;
  TopoDS_Vertex b1;
  TopoDS_Vertex b2;
  TopExp::Vertices(a, a1, a2);
  TopExp::Vertices(b, b1, b2);
  for (const TopoDS_Vertex* v : {&a1, &a2}) {
    for (const TopoDS_Vertex* w : {&b1, &b2}) {
      if (!v->IsNull() && v->IsSame(*w)) {
        return false;
      }
    }
  }
  return true;
}

// The rings of faces round a closed channel that a chosen face is a wall of:
// the face and two or more others, each meeting the next at an edge concave
// all along, those edges apart from each other (faces round a corner meet
// at its vertex: the end of a channel, not a ring round it), at most
// kChannelWalls faces. Each ring once, as the faces besides the chosen ones,
// sorted by their area, the smallest first.
std::vector<std::vector<int>> channel_rings(const Shape& body, const std::vector<int>& chosen) {
  const BRepOffset_Analyse analyse(body.occt(), kChannelSmoothAngle);
  // The concave edges between two faces, and the faces each face meets so.
  std::map<std::pair<int, int>, std::vector<int>> between;
  std::map<int, std::vector<int>> meets;
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1] || BRep_Tool::Degenerated(body.edge(e)) ||
        !concave_all_along(analyse, body.edge(e))) {
      continue;
    }
    std::vector<int>& edges = between[std::minmax(faces[0], faces[1])];
    if (edges.empty()) {
      meets[faces[0]].push_back(faces[1]);
      meets[faces[1]].push_back(faces[0]);
    }
    edges.push_back(e);
  }
  const std::set<int> deleted(chosen.begin(), chosen.end());
  std::set<std::set<int>> found;
  std::vector<int> path;
  std::vector<int> used;
  // The edge between faces a and b apart from the edges taken so far, -1
  // where there is none.
  const auto edge_apart = [&](int a, int b) {
    const auto it = between.find(std::minmax(a, b));
    if (it == between.end()) {
      return -1;
    }
    for (const int e : it->second) {
      if (std::all_of(used.begin(), used.end(),
                      [&](int u) { return apart(body.edge(e), body.edge(u)); })) {
        return e;
      }
    }
    return -1;
  };
  std::function<void(int)> walk = [&](int start) {
    const int last = path.back();
    for (const int next : meets[last]) {
      if (next == start) {
        if (path.size() >= 3 && edge_apart(last, start) >= 0) {
          std::set<int> others;
          for (const int f : path) {
            if (deleted.count(f) == 0) {
              others.insert(f);
            }
          }
          if (!others.empty()) {
            found.insert(others);
          }
        }
        continue;
      }
      if (path.size() >= kChannelWalls || std::find(path.begin(), path.end(), next) != path.end()) {
        continue;
      }
      const int e = edge_apart(last, next);
      if (e < 0) {
        continue;
      }
      path.push_back(next);
      used.push_back(e);
      walk(start);
      path.pop_back();
      used.pop_back();
    }
  };
  for (const int f : chosen) {
    path.assign(1, f);
    used.clear();
    walk(f);
  }
  std::vector<std::pair<double, std::vector<int>>> sized;
  for (const std::set<int>& ring : found) {
    double area = 0.0;
    for (const int f : ring) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(body.face(f), props);
      area += props.Mass();
    }
    sized.emplace_back(area, std::vector<int>(ring.begin(), ring.end()));
  }
  std::sort(sized.begin(), sized.end());
  std::vector<std::vector<int>> rings;
  for (auto& ring : sized) {
    rings.push_back(std::move(ring.second));
  }
  return rings;
}

// The body with the closed channel a chosen face is a wall of filled: the
// chosen faces deleted with the channel's other walls (and an end face only
// the walls bound), the narrowest channel the kernel's defeaturing fills
// first, the result a valid solid without any of those faces; null where
// there is no such channel or none is filled. The faces round the gap are extended by half the
// walls' extent at most: the faces at the channel's ends and beside it
// close it, from each end to its middle at most; extended by its whole
// length (the defeaturing's own reach, the walls' diagonal) a face at one
// end reaches the faces at the other, and the rebuild took in a pocket they
// closed off there (0.25 mm3 beyond the channel on the reported body).
ShapePtr channel_filled(const Shape& body, const std::vector<int>& chosen) {
  std::vector<std::vector<int>> rings;
  try {
    rings = channel_rings(body, chosen);
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure&) {
    // The kernel's analysis of the edges failed: no channel is known.
    return nullptr;
  }
  for (std::size_t r = 0; r < rings.size() && r < kChannelTries; ++r) {
    std::vector<int> faces = chosen;
    faces.insert(faces.end(), rings[r].begin(), rings[r].end());
    // An end closed by a face of its own that only the walls bound (a
    // blind channel's end): it goes with them. Left alone it has no edge
    // the defeaturing could trim it by, and its whole extension would have
    // to cut through the body.
    const std::set<int> walls_of(faces.begin(), faces.end());
    for (const int f : rings[r]) {
      for (TopExp_Explorer e(body.face(f), TopAbs_EDGE); e.More(); e.Next()) {
        const int edge = body.edge_index(e.Current());
        if (edge < 0) {
          continue;
        }
        for (const int end : body.edge_faces(edge)) {
          if (end < 0 || walls_of.count(end) > 0 ||
              std::find(faces.begin(), faces.end(), end) != faces.end()) {
            continue;
          }
          bool bounded_by_walls = true;
          for (TopExp_Explorer b(body.face(end), TopAbs_EDGE); b.More() && bounded_by_walls; b.Next()) {
            const int bound = body.edge_index(b.Current());
            if (bound < 0 || BRep_Tool::Degenerated(TopoDS::Edge(b.Current()))) {
              continue;
            }
            for (const int beside : body.edge_faces(bound)) {
              if (beside != end && walls_of.count(beside) == 0) {
                bounded_by_walls = false;
              }
            }
          }
          if (bounded_by_walls) {
            faces.push_back(end);
          }
        }
      }
    }
    Bnd_Box walls;
    for (const int f : faces) {
      BRepBndLib::Add(body.face(f), walls);
    }
    try {
      BRepAlgoAPI_Defeaturing maker;
      maker.SetShape(body.occt());
      for (const int f : faces) {
        maker.AddFaceToRemove(body.face(f));
      }
      maker.SetRunParallel(false);
      maker.SetToFillHistory(true);
      maker.SetMaximumFaceExtension(0.5 * std::sqrt(walls.SquareExtent()));
      detail::build(maker);
      if (!maker.IsDone() || maker.HasErrors() ||
          maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature)) ||
          !std::all_of(faces.begin(), faces.end(),
                       [&](int f) { return maker.IsDeleted(body.face(f)); }) ||
          maker.Shape().IsNull() || !BRepCheck_Analyzer(maker.Shape()).IsValid()) {
        continue;
      }
      detail::FaceNamer namer(maker.Shape());
      namer.carry(maker, body);
      namer.finish();
      return namer.shape();
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const Standard_Failure&) {
      // This ring's walls cannot be removed together; the next one.
    }
  }
  return nullptr;
}

} // namespace

ShapePtr delete_faces(const std::string& feature, const Shape& body,
                      const std::vector<std::string>& faces) {
  (void)feature;
  detail::require_surfaces(body.occt(), "delete faces");
  const std::vector<int> chosen = detail::resolve_faces(body, faces, "faces to delete");
  return detail::run("delete faces", [&] {
    BRepAlgoAPI_Defeaturing maker;
    maker.SetShape(body.occt());
    for (int f : chosen) {
      maker.AddFaceToRemove(body.face(f));
    }
    maker.SetRunParallel(false);
    maker.SetToFillHistory(true);
    detail::build(maker);
    if (!maker.IsDone() || maker.HasErrors() ||
        maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature))) {
      const char* const said = "the faces cannot be deleted: the neighboring faces do not close the gap";
      const detail::FailureSoFar so_far{std::string(said)};
      // A wall of a closed channel: the channel filled (mitcad#4226).
      if (ShapePtr filled = channel_filled(body, chosen)) {
        check_result(filled, "deleting faces");
        return filled;
      }
      throw std::runtime_error(said);
    }
    for (int f : chosen) {
      if (!maker.IsDeleted(body.face(f))) {
        const std::string name = detail::primary_name(body, f);
        throw std::runtime_error(face_error(name, "a face could not be deleted", "face " + name + " could not be deleted"));
      }
    }
    detail::FaceNamer namer(maker.Shape());
    namer.carry(maker, body);
    namer.finish();
    ShapePtr result = namer.shape();
    check_result(result, "deleting faces");
    return result;
  });
}

ShapePtr replace_faces(const std::string& feature, const Shape& body,
                       const std::vector<std::string>& faces, const Tool& target,
                       bool tangent_chain) {
  if (target.kind == Tool::Kind::Curves) {
    throw std::invalid_argument("the target must be a plane, a face or a body");
  }
  detail::require_surfaces(body.occt(), "replace faces");
  if (target.shape) {
    detail::require_surfaces(target.shape->occt(), "the target");
  }
  std::vector<int> chosen = detail::resolve_faces(body, faces, "faces to replace");
  if (tangent_chain) {
    chosen = detail::tangent_closure(body, chosen);
  }
  // Planar faces onto a plane or a planar face move there; other faces and
  // targets take the region between them (replace.cpp).
  bool planar = target.kind != Tool::Kind::Body &&
                std::all_of(chosen.begin(), chosen.end(),
                            [&](int f) { return detail::face_plane(body.face(f)).has_value(); });
  if (planar && target.kind == Tool::Kind::Face) {
    if (!target.shape) {
      throw std::invalid_argument("the target face has no body");
    }
    const std::vector<int> found =
        detail::resolve_faces(*target.shape, {target.face}, "target faces");
    planar = detail::face_plane(target.shape->face(found.front())).has_value();
  }
  if (!planar) {
    std::string replaced;
    for (int f : chosen) {
      replaced = replaced.empty() ? detail::primary_name(body, f) : replaced;
    }
    return detail::run("replace faces", [&] {
      ShapePtr result =
          detail::replace_by_slab(body, chosen, target, face_name(feature, "replace", replaced));
      check_result(result, "replacing faces");
      return result;
    });
  }
  const gp_Pln plane = detail::tool_plane(target, "the target face");
  const gp_Dir up = plane.Axis().Direction();
  return detail::run("replace faces", [&] {
    // Move each face onto the target where it is parallel; past the target
    // where it is not, and cut back to it afterwards.
    std::vector<std::pair<int, double>> moves;
    bool tilted = false;
    for (int f : chosen) {
      const gp_Dir normal = detail::face_plane(body.face(f))->Axis().Direction();
      const double facing = normal.Dot(up);
      if (std::abs(facing) < 1.0e-3) {
        const std::string name = detail::primary_name(body, f);
        throw std::invalid_argument(
            face_error(name, "the target is perpendicular to the face", "the target is perpendicular to face " + name));
      }
      // Where the face's normal line through each vertex meets the target.
      double nearest = 0.0;
      double farthest = 0.0;
      bool first = true;
      const auto reach = [&](double t) {
        nearest = first ? t : std::min(nearest, t);
        farthest = first ? t : std::max(farthest, t);
        first = false;
      };
      for (TopExp_Explorer it(body.face(f), TopAbs_VERTEX); it.More(); it.Next()) {
        const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(it.Current()));
        reach(gp_Vec(p, plane.Location()).Dot(gp_Vec(up)) / facing);
      }
      if (std::abs(1.0 - std::abs(facing)) > 1.0e-9) {
        // Tilted, the distance changes across the face, and on a curved
        // edge it is greatest between the vertices: a round top has one
        // vertex, and moved past the target there only, it still crossed
        // the target and every piece held it (mitcad#2382). So the face's
        // own extent along the target's normal, its edges' exact bounds.
        const auto [low, high] = extent_along(body.face(f), up);
        const double level = gp_Vec(plane.Location().XYZ()).Dot(gp_Vec(up));
        reach((level - low) / facing);
        reach((level - high) / facing);
        tilted = true;
        // Past the target everywhere on the face.
        moves.emplace_back(f, farthest + std::max(1.0, farthest - nearest));
      } else {
        moves.emplace_back(f, farthest);
      }
    }
    std::string replaced;
    for (int f : chosen) {
      replaced = replaced.empty() ? detail::primary_name(body, f) : replaced;
    }
    const std::string name = face_name(feature, "replace", replaced);
    // A face moved into the material up to the body's far side or past it
    // (a pocket's floor onto the outside face under it, or beyond): the
    // region between the faces and the target is removed, so the wall
    // between goes and the opening is open (mitcad#2381). The same region
    // where a face moves over a face beside it, which shrinks to nothing
    // and goes with the region (mitcad#2541).
    if (!tilted && (passes_over_neighbour(body, moves) ||
                    std::any_of(moves.begin(), moves.end(), [&](const auto& move) {
                      return reaches_far_side(body, move.first, move.second);
                    }))) {
      ShapePtr through = detail::replace_by_slab(body, chosen, target, name);
      check_result(through, "replacing faces");
      return through;
    }
    NCollection_List<TopoDS_Shape> moved;
    ShapePtr result;
    const bool still = std::all_of(moves.begin(), moves.end(), [](const auto& move) {
      return std::abs(move.second) <= kTolerance;
    });
    if (still && !tilted) {
      // Already on the target: only the names change.
      std::vector<Shape::NamedFace> named;
      for (int i = 0; i < body.face_count(); ++i) {
        const bool source = std::find(chosen.begin(), chosen.end(), i) != chosen.end();
        named.push_back({body.face(i), source ? NameList{name} : body.face_names(i)});
      }
      result = std::make_shared<Shape>(body.occt(), named);
    } else if (!tilted) {
      detail::FaceNamer namer = move_faces(body, moves, chosen, moved);
      for (const TopoDS_Shape& face : moved) {
        namer.add(face, name);
      }
      namer.finish();
      result = namer.shape();
    } else {
      // Grown past the target, then split at it; the pieces past it that hold
      // a moved face go, the rest join again.
      ShapePtr grown;
      if (still) {
        // Already past the target everywhere.
        grown = std::make_shared<Shape>(body);
        for (int f : chosen) {
          moved.Append(body.face(f));
        }
      } else {
        detail::FaceNamer grown_namer = move_faces(body, moves, chosen, moved);
        grown_namer.finish();
        grown = grown_namer.shape();
      }
      const TopoDS_Face cut = detail::plane_face(plane, detail::box_of(grown->occt()));
      BRepAlgoAPI_Splitter splitter;
      NCollection_List<TopoDS_Shape> arguments;
      arguments.Append(grown->occt());
      NCollection_List<TopoDS_Shape> tools;
      tools.Append(cut);
      splitter.SetArguments(arguments);
      splitter.SetTools(tools);
      splitter.SetNonDestructive(true);
      detail::build(splitter);
      if (!splitter.IsDone() || splitter.HasErrors()) {
        throw std::runtime_error("the body could not be cut at the target");
      }
      ShapeMap moved_images;
      for (const TopoDS_Shape& face : moved) {
        for (const TopoDS_Shape& image : images_of(splitter, face, splitter.Shape())) {
          moved_images.Add(image);
        }
      }
      detail::FaceNamer split_namer(splitter.Shape());
      split_namer.carry(splitter, *grown);
      for (const TopoDS_Shape& image : splitter.Modified(cut)) {
        split_namer.add(image, name);
      }
      split_namer.finish();
      std::vector<ShapePtr> kept;
      for (TopExp_Explorer it(splitter.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
        bool holds_moved = false;
        for (TopExp_Explorer f(it.Current(), TopAbs_FACE); f.More() && !holds_moved; f.Next()) {
          holds_moved = moved_images.Contains(f.Current());
        }
        if (!holds_moved) {
          std::vector<Shape::NamedFace> named;
          const ShapePtr all = split_namer.shape();
          for (TopExp_Explorer f(it.Current(), TopAbs_FACE); f.More(); f.Next()) {
            named.push_back({f.Current(), all->names_of_face(f.Current())});
          }
          kept.push_back(std::make_shared<Shape>(it.Current(), named));
        }
      }
      if (kept.empty()) {
        throw std::runtime_error("the target removes the whole body");
      }
      result = kept.front();
      for (std::size_t i = 1; i < kept.size(); ++i) {
        result = fuse_walls(*result, *kept[i]);
      }
      // The cut faces carry the name with split numbers; number them afresh.
      detail::FaceNamer renamed(result->occt());
      for (int i = 0; i < result->face_count(); ++i) {
        for (const std::string& n : result->face_names(i)) {
          renamed.add(result->face(i), name_matches(n, name) ? name : n);
        }
      }
      renamed.finish();
      result = renamed.shape();
    }
    if (result->find_faces(name).empty()) {
      throw std::runtime_error("the target does not meet the body where the faces are");
    }
    check_result(result, "replacing faces");
    return result;
  });
}

// Solid offsets (mitcad#2928): a Combine cut's clearance.
namespace {

// The offset's failure in the words of a grown body: offset_body and
// offset_failure speak of the shell they were written for.
std::string grow_failure(const std::string& what) {
  std::string reason = what;
  const std::string failed = "shell failed; ";
  if (reason.rfind(failed, 0) == 0) {
    reason = reason.substr(failed.size());
  }
  const std::string shell = "the shell";
  if (reason.rfind(shell, 0) == 0) {
    reason = "the offset" + reason.substr(shell.size());
  }
  // The wall a shell's message speaks of is the clearance here.
  const std::string wall = "than the wall";
  const std::size_t at = reason.find(wall);
  if (at != std::string::npos) {
    reason.replace(at, wall.size(), "than the clearance");
  }
  return reason;
}

// One solid of a body with the names its faces have in the body.
Shape solid_of(const Shape& body, const TopoDS_Shape& solid) {
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    const int index = body.face_index(it.Current());
    if (index >= 0 && !body.face_names(index).empty()) {
      faces.push_back({it.Current(), body.face_names(index)});
    }
  }
  return Shape(solid, faces);
}

} // namespace

ShapePtr offset_solid(const std::string& feature, const Shape& body, double distance) {
  detail::require_finite("offset distance", distance);
  if (!(distance > 0.0)) {
    throw std::invalid_argument("the offset distance must be greater than zero");
  }
  detail::require_surfaces(body.occt(), "offset solid");
  std::vector<TopoDS_Shape> solids;
  for (TopExp_Explorer it(body.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    solids.push_back(it.Current());
  }
  if (solids.empty()) {
    throw std::invalid_argument("the body has no solid to offset");
  }
  return detail::run("offset solid", [&] {
    std::vector<ShapePtr> grown;
    for (const TopoDS_Shape& solid : solids) {
      const Shape own = solids.size() == 1 ? body : solid_of(body, solid);
      ShapePtr result;
      try {
        // Sharp edges: every face moved by the distance, as a cavity
        // made with a clearance keeps the tool's form.
        result = offset_body(feature, own, distance, GeomAbs_Intersection, false);
        check_result(result, "the offset");
      } catch (const Cancelled&) {
        throw;
      } catch (const std::runtime_error& error) {
        throw std::runtime_error(grow_failure(error.what()));
      }
      // A face turned inside out encloses less than the body, not more.
      if (!(std::abs(detail::volume_of(result->occt())) > std::abs(detail::volume_of(solid)))) {
        throw std::runtime_error("the offset faces do not enclose the body");
      }
      grown.push_back(result);
    }
    if (grown.size() == 1) {
      return grown.front();
    }
    BRep_Builder builder;
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    std::vector<Shape::NamedFace> faces;
    for (const ShapePtr& piece : grown) {
      builder.Add(compound, piece->occt());
      for (int i = 0; i < piece->face_count(); ++i) {
        if (!piece->face_names(i).empty()) {
          faces.push_back({piece->face(i), piece->face_names(i)});
        }
      }
    }
    return std::make_shared<Shape>(compound, faces);
  });
}

namespace detail {

ShapePtr planes_offset_by(const Shape& part, const std::vector<int>& faces, const gp_Vec& shift) {
  // A plane translated by `shift` is the plane offset by the shift along
  // its normal: the faces' boundaries come from the faces around either
  // way.
  std::vector<std::pair<int, double>> moves;
  for (const int f : faces) {
    const std::optional<gp_Pln> plane = face_plane(part.face(f));
    if (!plane) {
      throw std::runtime_error("the moved faces are not all flat");
    }
    moves.emplace_back(f, shift.Dot(gp_Vec(plane->Axis().Direction())));
  }
  NCollection_List<TopoDS_Shape> moved;
  FaceNamer namer = move_faces(part, moves, {}, moved);
  namer.finish();
  ShapePtr made = namer.shape();
  check_result(made, "the offset");
  return made;
}

std::optional<double> drafted_past_end(const TopoDS_Edge& edge, const TopoDS_Face& face, const TopoDS_Face& drafted,
                                       const gp_Dir& pull, double angle, const gp_Pln& neutral) {
  return past_free_form_end(edge, face, drafted, pull, angle, neutral);
}

} // namespace detail

} // namespace mitcad::geometry
