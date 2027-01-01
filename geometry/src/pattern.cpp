// SPDX-License-Identifier: MIT
#include "mitcad/geometry/pattern.hpp"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdarg>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <memory>
#include <numeric>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>

#include <Message_Alert.hxx>
#include <Message_Gravity.hxx>
#include <Message_Report.hxx>
#include <TopoDS_AlertWithShape.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BOPAlgo_Alerts.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ElCLib.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <GeomProjLib.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Plane.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfMemory.hxx>
#include <Standard_Type.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>
#include <NCollection_List.hxx>
#include <ShapeAnalysis_FreeBounds.hxx>
#include <ShapeFix_Face.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <NCollection_HSequence.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pln.hxx>

#include "face_join.hpp"
#include "held_solids.hpp"
#include "history.hpp"
#include "near_origin.hpp"
#include "mitcad/analysis/common.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/contact.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/query.hpp"
#include "sphere_poles.hpp"
#include "union_groups.hpp"
#include "unmerged_curves.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kTolerance = 1.0e-6;

// The first fuzzy value a union within a tolerance tries (mm, mitcad#397;
// as a join's, boolean.cpp).
constexpr double kFuzzyStart = 1.0e-5;

// The most shapes with free-form faces that a union joins after the
// elementary ones (united, mitcad#400 and mitcad#1273).
constexpr std::size_t kFewFreeForm = 4;

// The fewest shapes a union looks for near misses between before it unites
// them all (united, mitcad#1278): a union of fewer, made again where it went
// wrong, costs little. Fewer are also few enough to keep OCCT's exact union
// of them while the fuzzy ones are made (mitcad#6055).
constexpr std::size_t kProbeFrom = 8;

// The most faces the shapes of a union of kProbeFrom or more have together
// for OCCT's exact union of them to be kept too while the fuzzy ones are
// made (mitcad#6112: eleven tiles of 17 faces); of more it is let go, for
// its memory.
constexpr int kKeptFaces = 1000;

// (mitcad#6829) What may follow OCCT's unions that end with an error, in one
// call of unite: at most kUnionsAfterError further unions of all or some of
// its shapes, however many of its unions end so, and fuzzy ones only of two
// shapes that have at most kRetriedFaces faces together. A union of 76
// shapes halved down to the two that fail takes some 12 at most, and those two
// 4 more. Before this bound the Join of 76 wrapped copies ran 40 minutes
// without an end and took 14 GB.
constexpr int kUnionsAfterError = 24;
constexpr int kRetriedFaces = 1000;

// The fewest shapes a union looks among for two that tell alone that a
// fuzzy union of all is wrong (united, mitcad#6112; of fewer, two are most
// of the union), and the most pairs it asks at each fuzzy value.
constexpr std::size_t kSeamsFrom = 4;
constexpr std::size_t kSeamsAsked = 2;

// The most places at which a union asks the few faces there, at each fuzzy
// value, whether a union of all is wrong (united, mitcad#7337). Where
// sub-shapes of one shape came to meet in the exact union they mostly do at
// the fuzzy values too, at one of three places or another.
constexpr std::size_t kPlacesAsked = 3;

double area(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

std::optional<gp_Pln> plane_of(const TopoDS_Face& face) {
  const Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
  const Handle(Geom_Plane) plane = Handle(Geom_Plane)::DownCast(surface);
  if (plane.IsNull()) {
    return std::nullopt;
  }
  return plane->Pln();
}

// Caps on the body's curved faces (mitcad#3002) are never coplanar.
bool coplanar(const TopoDS_Face& a, const TopoDS_Face& b) {
  const std::optional<gp_Pln> pa = plane_of(a);
  const std::optional<gp_Pln> pb = plane_of(b);
  return pa && pb && pa->Axis().Direction().IsParallel(pb->Axis().Direction(), 1.0e-9) &&
         pa->Distance(pb->Location()) <= kTolerance;
}

// True when a vertex of `inner` lies inside `outer`.
bool contains(const TopoDS_Face& outer, const TopoDS_Face& inner) {
  TopExp_Explorer vertex(inner, TopAbs_VERTEX);
  gp_Pnt point;
  if (vertex.More()) {
    point = BRep_Tool::Pnt(TopoDS::Vertex(vertex.Current()));
  } else {
    // A wire of one closed edge without a vertex: a point on the edge.
    TopExp_Explorer edge(inner, TopAbs_EDGE);
    if (!edge.More()) {
      return false;
    }
    double first = 0.0;
    double last = 0.0;
    const Handle(Geom_Curve) curve = BRep_Tool::Curve(TopoDS::Edge(edge.Current()), first, last);
    point = curve->Value(first);
  }
  BRepClass_FaceClassifier classifier(outer, point, kTolerance);
  return classifier.State() == TopAbs_IN;
}

// Caps across openings: a cap inside a larger coplanar cap becomes its hole.
std::vector<TopoDS_Face> nest(std::vector<TopoDS_Face> caps) {
  std::stable_sort(caps.begin(), caps.end(), [](const TopoDS_Face& a, const TopoDS_Face& b) {
    return area(a) > area(b);
  });
  std::vector<TopoDS_Face> result;
  for (const TopoDS_Face& cap : caps) {
    bool hole = false;
    for (TopoDS_Face& outer : result) {
      if (!coplanar(outer, cap) || !contains(outer, cap)) {
        continue;
      }
      BRepBuilderAPI_MakeFace maker(outer);
      for (TopExp_Explorer wire(cap, TopAbs_WIRE); wire.More(); wire.Next()) {
        maker.Add(TopoDS::Wire(wire.Current()));
      }
      ShapeFix_Face fix(maker.Face());
      fix.FixOrientation();
      outer = fix.Face();
      hole = true;
      break;
    }
    if (!hole) {
      result.push_back(cap);
    }
  }
  return result;
}

// The orientation an edge has in a face, as the face uses it.
TopAbs_Orientation orientation_in(const TopoDS_Shape& face, const TopoDS_Shape& edge) {
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    if (it.Current().IsSame(edge)) {
      return it.Current().Orientation();
    }
  }
  return TopAbs_EXTERNAL;
}

using EdgeMap = NCollection_DataMap<TopoDS_Shape, TopoDS_Shape, TopTools_ShapeMapHasher>;
using AncestorMap =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;
using ShapeSet = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

// The cap across an opening that does not lie in a plane (mitcad#3002: the
// faces of slots cut into a round body): the part of the body's surface
// beside the opening that the opening bounds, as the body's face there
// held it before the faces were cut into it. `original_of` gives the body's
// edge of each copied edge, `owners` the body's faces at each of its edges,
// `selected` the faces of the tool. Empty when the faces beside the
// opening are not one surface of the body (the opening then has no surface
// of the body to close it with) or an edge of it is a seam there.
std::optional<TopoDS_Face> cap_on_body(const TopoDS_Wire& wire, const EdgeMap& original_of,
                                       const AncestorMap& owners, const ShapeSet& selected) {
  BRep_Builder builder;
  TopoDS_Face cap;
  Handle(Geom_Surface) surface;
  TopLoc_Location location;
  // Whether the wire runs each edge the other way round from the body's
  // face beside it, as the cap must (that face lies outside the opening).
  int along = 0;
  int against = 0;
  for (TopExp_Explorer it(wire, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    const TopoDS_Shape* original = original_of.Seek(edge);
    if (original == nullptr || !owners.Contains(*original)) {
      return std::nullopt;
    }
    TopoDS_Face beside;
    for (NCollection_List<TopoDS_Shape>::Iterator face(owners.FindFromKey(*original)); face.More();
         face.Next()) {
      if (!selected.Contains(face.Value())) {
        beside = TopoDS::Face(face.Value());
        break;
      }
    }
    if (beside.IsNull() || BRep_Tool::IsClosed(TopoDS::Edge(*original), beside)) {
      return std::nullopt;
    }
    TopLoc_Location at;
    const Handle(Geom_Surface)& on = BRep_Tool::Surface(beside, at);
    if (surface.IsNull()) {
      surface = on;
      location = at;
      builder.MakeFace(cap, surface, location, kTolerance);
    } else if (on != surface || !at.IsEqual(location)) {
      return std::nullopt;
    }
    double first = 0.0;
    double last = 0.0;
    const Handle(Geom2d_Curve) pcurve = BRep_Tool::CurveOnSurface(TopoDS::Edge(*original), beside, first, last);
    if (pcurve.IsNull()) {
      return std::nullopt;
    }
    // The copy is the body's edge exactly (same curve, same parameters):
    // its curve on the surface is the body's. Only the copy is changed.
    builder.UpdateEdge(edge, pcurve, cap, std::max(kTolerance, BRep_Tool::Tolerance(edge)));
    const TopAbs_Orientation there = orientation_in(beside, *original);
    // The copy runs as the body's edge does (`original_of` holds both
    // forward), so its orientations compare with the body's directly.
    if (it.Current().Orientation() == there) {
      ++along;
    } else {
      ++against;
    }
  }
  if (cap.IsNull() || (along > 0 && against > 0)) {
    return std::nullopt;
  }
  builder.Add(cap, against > 0 ? wire : TopoDS::Wire(wire.Reversed()));
  if (!detail::is_valid(cap)) {
    return std::nullopt;
  }
  return cap;
}

// Whether MITCAD_TRACE_FACE_TOOL is set (not empty): face_tool then says on
// the standard error how it closes an opening that runs over several faces
// of the body (lines `face tool: ...`: the opening's edges with the body's
// face beside each, where the curve between two of those faces came from,
// and what the kernel's removal of the faces from the body gives, with the
// faces and edges it names); nothing else changes (mitcad#4476).
bool tracing_face_tool() {
#ifdef _WIN32
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_TRACE_FACE_TOOL") != 0 || value == nullptr) {
    return false;
  }
  const bool on = value[0] != '\0';
  std::free(value);
  return on;
#else
  const char* value = std::getenv("MITCAD_TRACE_FACE_TOOL");
  return value != nullptr && value[0] != '\0';
#endif
}

#if defined(__GNUC__) || defined(__clang__)
__attribute__((format(printf, 1, 2)))
#endif
void trace_face_tool(const char* format, ...) {
  if (!tracing_face_tool()) {
    return;
  }
  char line[1024];
  va_list args;
  va_start(args, format);
  std::vsnprintf(line, sizeof line, format, args);
  va_end(args);
  std::fprintf(stderr, "face tool: %s\n", line);
}

// The names of the body's face `face`, for the trace.
std::string names_of(const Shape& body, const TopoDS_Shape& face) {
  for (int i = 0; i < body.face_count(); ++i) {
    if (!body.face(i).IsSame(face)) {
      continue;
    }
    std::string all;
    for (const std::string& name : body.face_names(i)) {
      all += (all.empty() ? "" : " ") + name;
    }
    return all.empty() ? "an unnamed one, index " + std::to_string(i) : all;
  }
  return "a face not of the body";
}

// An edge's ends, for the trace.
std::string ends_of(const TopoDS_Shape& edge) {
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(TopoDS::Edge(edge), first, last);
  char text[160];
  const gp_Pnt a = first.IsNull() ? gp_Pnt() : BRep_Tool::Pnt(first);
  const gp_Pnt b = last.IsNull() ? gp_Pnt() : BRep_Tool::Pnt(last);
  std::snprintf(text, sizeof text, "(%.6f %.6f %.6f)-(%.6f %.6f %.6f)", a.X(), a.Y(), a.Z(), b.X(), b.Y(),
                b.Z());
  return text;
}

// What the kernel's removal of the faces from the body gives (the trace
// only, mitcad#4476): done or not, and its errors and warnings with the
// faces (by their names where they are the body's) and edges they name.
void trace_removal(const Shape& body, const std::vector<int>& indices) {
  if (!tracing_face_tool()) {
    return;
  }
  BRepAlgoAPI_Defeaturing removal;
  removal.SetShape(body.occt());
  for (int f : indices) {
    removal.AddFaceToRemove(body.face(f));
  }
  removal.SetRunParallel(false);
  removal.SetToFillHistory(false);
  try {
    detail::build(removal);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception& error) {
    trace_face_tool("removal of the faces threw: %s", error.what());
    return;
  }
  const bool done = removal.IsDone() && !removal.HasErrors();
  trace_face_tool("removal of the faces from the body: %s", done ? "done" : "failed");
  for (const Message_Gravity gravity : {Message_Warning, Message_Fail}) {
    for (const occ::handle<Message_Alert>& alert : removal.GetReport()->GetAlerts(gravity)) {
      std::string shapes;
      const occ::handle<TopoDS_AlertWithShape> with = occ::down_cast<TopoDS_AlertWithShape>(alert);
      if (!with.IsNull()) {
        for (TopExp_Explorer face(with->GetShape(), TopAbs_FACE); face.More(); face.Next()) {
          shapes += " [" + names_of(body, face.Current()) + "]";
        }
        for (TopExp_Explorer edge(with->GetShape(), TopAbs_EDGE); edge.More(); edge.Next()) {
          shapes += " an edge at " + ends_of(edge.Current());
        }
      }
      trace_face_tool("removal %s: %s%.800s", gravity == Message_Fail ? "error" : "warning",
                      alert->DynamicType()->Name(), shapes.c_str());
    }
  }
  if (done) {
    GProp_GProps before;
    BRepGProp::VolumeProperties(body.occt(), before);
    GProp_GProps after;
    BRepGProp::VolumeProperties(removal.Shape(), after);
    trace_face_tool("removal: volume %.6f before, %.6f after", before.Mass(), after.Mass());
  }
}

// An edge of an opening and the body's face beside it (caps_on_two).
struct Side {
  TopoDS_Edge edge;     // the copy, oriented as the opening's wire runs
  TopoDS_Edge original; // the body's edge
  TopoDS_Face beside;   // the body's face at it that is not selected
  Handle(Geom_Surface) surface;
  TopLoc_Location location;
};

// The most the curve between two faces of the body that closes an opening
// over both (caps_on_two) may lie off either of them (mm): the curve is the
// body's own (an edge's, a surface's isoparametric line), off only by the
// rounding of the surfaces built along it.
constexpr double kDivideGap = 1.0e-3;

// The curve between the two faces beside an opening (caps_on_two), from
// the point p to the point q: in the body's coordinates, with its curves on
// the two surfaces (a and b), its parameters at p and q and how far it lies
// off the surfaces at most.
struct Divide {
  Handle(Geom_Curve) curve;
  double at_p = 0.0;
  double at_q = 0.0;
  Handle(Geom2d_Curve) on_a;
  Handle(Geom2d_Curve) on_b;
  double gap = 0.0;
  const char* from = "";
};

bool on_surface(const TopoDS_Shape& face, const Handle(Geom_Surface)& surface, const TopLoc_Location& location) {
  TopLoc_Location at;
  const Handle(Geom_Surface)& on = BRep_Tool::Surface(TopoDS::Face(face), at);
  return on == surface && at.IsEqual(location);
}

// The point of a vertex of an opening's edge on the surface beside it, by
// the body's curve of the edge on that surface (the copy has the body's
// curve and parameters).
std::optional<gp_Pnt2d> uv_at(const Side& side, const TopoDS_Vertex& vertex) {
  double first = 0.0;
  double last = 0.0;
  const Handle(Geom2d_Curve) pcurve = BRep_Tool::CurveOnSurface(side.original, side.beside, first, last);
  if (pcurve.IsNull()) {
    return std::nullopt;
  }
  return pcurve->Value(BRep_Tool::Parameter(vertex, side.edge));
}

// A copy of the curve on the surface moved by whole periods of the surface
// so that it passes `wanted` at `t` (the opening's own curves there).
Handle(Geom2d_Curve) aligned(const Handle(Geom2d_Curve)& pcurve, double t, const gp_Pnt2d& wanted,
                             const Handle(Geom_Surface)& surface) {
  const gp_Pnt2d at = pcurve->Value(t);
  double du = 0.0;
  double dv = 0.0;
  if (surface->IsUPeriodic()) {
    du = std::round((wanted.X() - at.X()) / surface->UPeriod()) * surface->UPeriod();
  }
  if (surface->IsVPeriodic()) {
    dv = std::round((wanted.Y() - at.Y()) / surface->VPeriod()) * surface->VPeriod();
  }
  const Handle(Geom2d_Curve) copy = Handle(Geom2d_Curve)::DownCast(pcurve->Copy());
  if (du != 0.0 || dv != 0.0) {
    copy->Translate(gp_Vec2d(du, dv));
  }
  return copy;
}

// The curve between the faces from the body's edge they still share beyond
// the opening (a cut along part of their edge): the edge's curve through p
// and q, between them where the edge is not.
std::optional<Divide> divide_by_edge(const AncestorMap& owners, const Side& a, const Side& b, const gp_Pnt& p,
                                     const gp_Pnt& q) {
  for (int i = 1; i <= owners.Extent(); ++i) {
    const NCollection_List<TopoDS_Shape>& faces = owners(i);
    if (faces.Extent() != 2) {
      continue;
    }
    TopoDS_Face on_a;
    TopoDS_Face on_b;
    if (on_surface(faces.First(), a.surface, a.location) && on_surface(faces.Last(), b.surface, b.location)) {
      on_a = TopoDS::Face(faces.First());
      on_b = TopoDS::Face(faces.Last());
    } else if (on_surface(faces.Last(), a.surface, a.location) &&
               on_surface(faces.First(), b.surface, b.location)) {
      on_a = TopoDS::Face(faces.Last());
      on_b = TopoDS::Face(faces.First());
    } else {
      continue;
    }
    const TopoDS_Edge& edge = TopoDS::Edge(owners.FindKey(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    const Handle(Geom_Curve) curve = BRep_Tool::Curve(edge, first, last);
    if (curve.IsNull()) {
      continue;
    }
    GeomAPI_ProjectPointOnCurve to_p(p, curve);
    GeomAPI_ProjectPointOnCurve to_q(q, curve);
    if (to_p.NbPoints() == 0 || to_q.NbPoints() == 0) {
      continue;
    }
    const double gap = std::max(to_p.LowerDistance(), to_q.LowerDistance());
    double tp = to_p.LowerDistanceParameter();
    double tq = to_q.LowerDistanceParameter();
    if (gap > kDivideGap || std::abs(tp - tq) <= Precision::PConfusion()) {
      continue;
    }
    // The part between p and q that the edge does not cover.
    const auto overlaps = [&](double lo, double hi) {
      if (curve->IsPeriodic()) {
        const double mid = ElCLib::InPeriod(0.5 * (lo + hi), first, first + curve->Period());
        return mid > first && mid < last;
      }
      return std::min(hi, last) - std::max(lo, first) > Precision::PConfusion();
    };
    if (overlaps(std::min(tp, tq), std::max(tp, tq))) {
      if (!curve->IsPeriodic()) {
        continue;
      }
      if (tp < tq) {
        tp += curve->Period();
      } else {
        tq += curve->Period();
      }
      if (overlaps(std::min(tp, tq), std::max(tp, tq))) {
        continue;
      }
    }
    double from = 0.0;
    double to = 0.0;
    const Handle(Geom2d_Curve) pa = BRep_Tool::CurveOnSurface(edge, on_a, from, to);
    const Handle(Geom2d_Curve) pb = BRep_Tool::CurveOnSurface(edge, on_b, from, to);
    if (pa.IsNull() || pb.IsNull()) {
      continue;
    }
    Divide divide;
    // Copies: the body's geometry is not shared with the tool.
    divide.curve = Handle(Geom_Curve)::DownCast(curve->Copy());
    divide.at_p = tp;
    divide.at_q = tq;
    divide.on_a = pa;
    divide.on_b = pb;
    divide.gap = gap;
    divide.from = "the faces' edge beyond the opening";
    return divide;
  }
  return std::nullopt;
}

// The curve between the faces as an isoparametric line of the surface of
// `on` through p and q (its parameters there `uv_p` and `uv_q`) that lies on
// the surface of `other` (mitcad#4476: a swept face whose first section is
// its edge with a flat face, where a cut along that edge left nothing of
// it). `on_is_a` says which of the two is a.
std::optional<Divide> divide_by_iso(const Side& on, const gp_Pnt2d& uv_p, const gp_Pnt2d& uv_q, const Side& other,
                                    const gp_Pnt& p, const gp_Pnt& q, bool on_is_a) {
  const Handle(Geom_Surface) surface = BRep_Tool::Surface(on.beside);
  if (surface.IsNull()) {
    return std::nullopt;
  }
  const GeomAdaptor_Surface adaptor(surface);
  Handle(Geom_Curve) iso;
  Handle(Geom2d_Curve) line;
  double tp = 0.0;
  double tq = 0.0;
  if (std::abs(uv_p.X() - uv_q.X()) <= adaptor.UResolution(kDivideGap)) {
    const double u = 0.5 * (uv_p.X() + uv_q.X());
    iso = surface->UIso(u);
    line = new Geom2d_Line(gp_Pnt2d(u, 0.0), gp_Dir2d(0.0, 1.0));
    tp = uv_p.Y();
    tq = uv_q.Y();
  } else if (std::abs(uv_p.Y() - uv_q.Y()) <= adaptor.VResolution(kDivideGap)) {
    const double v = 0.5 * (uv_p.Y() + uv_q.Y());
    iso = surface->VIso(v);
    line = new Geom2d_Line(gp_Pnt2d(0.0, v), gp_Dir2d(1.0, 0.0));
    tp = uv_p.X();
    tq = uv_q.X();
  } else {
    return std::nullopt;
  }
  if (iso.IsNull() || std::abs(tp - tq) <= Precision::PConfusion()) {
    return std::nullopt;
  }
  double gap = std::max(iso->Value(tp).Distance(p), iso->Value(tq).Distance(q));
  if (gap > kDivideGap) {
    return std::nullopt;
  }
  const Handle(Geom_Surface) beyond = BRep_Tool::Surface(other.beside);
  ShapeAnalysis_Surface analysis(beyond);
  constexpr int kSamples = 32;
  for (int k = 0; k <= kSamples; ++k) {
    analysis.ValueOfUV(iso->Value(tp + (tq - tp) * k / kSamples), kDivideGap);
    gap = std::max(gap, analysis.Gap());
    if (gap > kDivideGap) {
      return std::nullopt;
    }
  }
  Handle(Geom2d_Curve) across;
  if (const std::optional<gp_Pln> plane = plane_of(other.beside)) {
    across = GeomAPI::To2d(iso, *plane);
  } else {
    double reached = kDivideGap;
    across = GeomProjLib::Curve2d(iso, std::min(tp, tq), std::max(tp, tq), beyond, reached);
  }
  if (across.IsNull()) {
    return std::nullopt;
  }
  Divide divide;
  divide.curve = iso;
  divide.at_p = tp;
  divide.at_q = tq;
  divide.on_a = on_is_a ? line : across;
  divide.on_b = on_is_a ? across : line;
  divide.gap = gap;
  divide.from = on_is_a ? "an isoparametric line of the first face" : "an isoparametric line of the second face";
  return divide;
}

// The caps across an opening that runs over two faces of the body
// (mitcad#4476: a cut along the edge between a flat face and a swept face
// that is tangent to it where the cut ends): the parts of the two faces'
// surfaces that the opening bounds, as the body held them before the faces
// were cut into it, meeting along the curve between the two faces: the
// body's edge between them where some of it is left beyond the opening, or
// an isoparametric line of one surface that lies on the other. The opening
// must run over the one face from p to q and over the other back to p.
// Empty when it runs over more faces or over those more than once, when no
// such curve is found, or when a cap is not valid; the faces' removal
// (tool_by_removal) then closes it.
std::optional<std::vector<TopoDS_Face>> caps_on_two(const TopoDS_Wire& wire, const EdgeMap& original_of,
                                                    const AncestorMap& owners, const ShapeSet& selected,
                                                    const Shape& body) {
  std::vector<Side> sides;
  for (BRepTools_WireExplorer it(wire); it.More(); it.Next()) {
    Side side;
    side.edge = it.Current();
    const TopoDS_Shape* original = original_of.Seek(side.edge);
    if (original == nullptr || !owners.Contains(*original)) {
      return std::nullopt;
    }
    side.original = TopoDS::Edge(*original);
    for (NCollection_List<TopoDS_Shape>::Iterator face(owners.FindFromKey(*original)); face.More();
         face.Next()) {
      if (!selected.Contains(face.Value())) {
        side.beside = TopoDS::Face(face.Value());
        break;
      }
    }
    if (side.beside.IsNull() || BRep_Tool::IsClosed(side.original, side.beside)) {
      return std::nullopt;
    }
    side.surface = BRep_Tool::Surface(side.beside, side.location);
    trace_face_tool("opening edge %s beside [%s] (surface type %d)", ends_of(side.edge).c_str(),
                    names_of(body, side.beside).c_str(),
                    static_cast<int>(BRepAdaptor_Surface(side.beside, false).GetType()));
    sides.push_back(side);
  }
  int edges = 0;
  for (TopExp_Explorer it(wire, TopAbs_EDGE); it.More(); it.Next()) {
    ++edges;
  }
  const std::size_t n = sides.size();
  if (n < 2 || static_cast<int>(n) != edges) {
    trace_face_tool("the opening's %d edges are not one chain", edges);
    return std::nullopt;
  }
  const auto same = [](const Side& x, const Side& y) {
    return x.surface == y.surface && x.location.IsEqual(y.location);
  };
  // The first edge on the first surface, and the first on the second.
  std::size_t start = n;
  for (std::size_t k = 0; k < n; ++k) {
    if (!same(sides[k], sides[(k + n - 1) % n])) {
      start = k;
      break;
    }
  }
  if (start == n) {
    return std::nullopt;
  }
  std::rotate(sides.begin(), sides.begin() + static_cast<std::ptrdiff_t>(start), sides.end());
  std::size_t split = 0;
  for (std::size_t k = 1; k < n; ++k) {
    if (!same(sides[k], sides[k - 1])) {
      if (split != 0) {
        trace_face_tool("the opening runs over more than two faces of the body, or over one twice");
        return std::nullopt;
      }
      split = k;
    }
  }
  if (split == 0) {
    return std::nullopt;
  }
  const Side& first_a = sides.front();
  const Side& last_a = sides[split - 1];
  const Side& first_b = sides[split];
  const Side& last_b = sides.back();
  const TopoDS_Vertex p = TopExp::FirstVertex(first_a.edge, true);
  const TopoDS_Vertex q = TopExp::LastVertex(last_a.edge, true);
  if (p.IsNull() || q.IsNull() || p.IsSame(q) || !q.IsSame(TopExp::FirstVertex(first_b.edge, true)) ||
      !p.IsSame(TopExp::LastVertex(last_b.edge, true))) {
    trace_face_tool("the opening's runs over the two faces do not meet at two points");
    return std::nullopt;
  }
  const std::optional<gp_Pnt2d> a_p = uv_at(first_a, p);
  const std::optional<gp_Pnt2d> a_q = uv_at(last_a, q);
  const std::optional<gp_Pnt2d> b_q = uv_at(first_b, q);
  const std::optional<gp_Pnt2d> b_p = uv_at(last_b, p);
  if (!a_p || !a_q || !b_q || !b_p) {
    return std::nullopt;
  }
  const gp_Pnt pp = BRep_Tool::Pnt(p);
  const gp_Pnt pq = BRep_Tool::Pnt(q);
  trace_face_tool("the opening runs over [%s] from (%.6f %.6f %.6f) to (%.6f %.6f %.6f) and back over [%s]",
                  names_of(body, first_a.beside).c_str(), pp.X(), pp.Y(), pp.Z(), pq.X(), pq.Y(), pq.Z(),
                  names_of(body, first_b.beside).c_str());
  std::optional<Divide> divide = divide_by_edge(owners, first_a, first_b, pp, pq);
  if (!divide) {
    divide = divide_by_iso(first_b, *b_p, *b_q, first_a, pp, pq, false);
  }
  if (!divide) {
    divide = divide_by_iso(first_a, *a_p, *a_q, first_b, pp, pq, true);
  }
  if (!divide) {
    trace_face_tool("no curve of the body between the two faces from the one point to the other");
    return std::nullopt;
  }
  trace_face_tool("the curve between the two faces: %s, %.3g mm off them at most", divide->from, divide->gap);
  divide->on_a = aligned(divide->on_a, divide->at_p, *a_p, BRep_Tool::Surface(first_a.beside));
  divide->on_b = aligned(divide->on_b, divide->at_p, *b_p, BRep_Tool::Surface(first_b.beside));

  BRep_Builder builder;
  const double tolerance = std::max(kTolerance, 1.01 * divide->gap);
  const bool p_first = divide->at_p < divide->at_q;
  const double lo = std::min(divide->at_p, divide->at_q);
  const double hi = std::max(divide->at_p, divide->at_q);
  const TopoDS_Vertex& from = p_first ? p : q;
  const TopoDS_Vertex& to = p_first ? q : p;
  TopoDS_Edge divider;
  builder.MakeEdge(divider, divide->curve, tolerance);
  builder.Add(divider, from.Oriented(TopAbs_FORWARD));
  builder.Add(divider, to.Oriented(TopAbs_REVERSED));
  TopoDS_Face cap_a;
  builder.MakeFace(cap_a, first_a.surface, first_a.location, kTolerance);
  TopoDS_Face cap_b;
  builder.MakeFace(cap_b, first_b.surface, first_b.location, kTolerance);
  // The opening's edges on the caps as on the body's faces beside them;
  // only the copies are changed.
  for (std::size_t k = 0; k < n; ++k) {
    double first = 0.0;
    double last = 0.0;
    const Handle(Geom2d_Curve) pcurve = BRep_Tool::CurveOnSurface(sides[k].original, sides[k].beside, first, last);
    if (pcurve.IsNull()) {
      return std::nullopt;
    }
    builder.UpdateEdge(sides[k].edge, pcurve, k < split ? cap_a : cap_b,
                       std::max(kTolerance, BRep_Tool::Tolerance(sides[k].edge)));
  }
  builder.UpdateEdge(divider, divide->on_a, cap_a, tolerance);
  builder.UpdateEdge(divider, divide->on_b, cap_b, tolerance);
  builder.Range(divider, lo, hi);
  builder.UpdateVertex(from, lo, divider,
                       std::max(BRep_Tool::Tolerance(from), 1.01 * divide->curve->Value(lo).Distance(BRep_Tool::Pnt(from))));
  builder.UpdateVertex(to, hi, divider,
                       std::max(BRep_Tool::Tolerance(to), 1.01 * divide->curve->Value(hi).Distance(BRep_Tool::Pnt(to))));
  builder.SameParameter(divider, false);
  BRepLib::SameParameter(divider, tolerance);
  if (!BRep_Tool::SameParameter(divider)) {
    trace_face_tool("the curve between the two faces does not run as its curves on them");
    return std::nullopt;
  }
  // Each cap: its run of the opening and the curve back, the face on the
  // side of the loop that is finite.
  const auto finish = [&](const TopoDS_Face& cap, std::size_t begin, std::size_t end,
                          bool forward) -> std::optional<TopoDS_Face> {
    TopoDS_Wire loop;
    builder.MakeWire(loop);
    for (std::size_t k = begin; k < end; ++k) {
      builder.Add(loop, sides[k].edge);
    }
    builder.Add(loop, forward ? divider : TopoDS::Edge(divider.Reversed()));
    loop.Closed(true);
    TopoDS_Face face = TopoDS::Face(cap.EmptyCopied());
    builder.Add(face, loop);
    BRepTopAdaptor_FClass2d classifier(face, kTolerance);
    if (classifier.PerformInfinitePoint() == TopAbs_IN) {
      face = TopoDS::Face(cap.EmptyCopied());
      builder.Add(face, loop.Reversed());
    }
    if (!detail::is_valid(face)) {
      return std::nullopt;
    }
    return face;
  };
  // The opening runs over a from p to q, the curve back from q to p.
  const std::optional<TopoDS_Face> on_a = finish(cap_a, 0, split, !p_first);
  const std::optional<TopoDS_Face> on_b = finish(cap_b, split, n, p_first);
  if (!on_a || !on_b) {
    trace_face_tool("a cap on the two faces is not valid");
    return std::nullopt;
  }
  trace_face_tool("closed by caps on the two faces");
  return std::vector<TopoDS_Face>{*on_a, *on_b};
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// What Pattern Type Faces copies and what copies the rest, the end of the
// refusals of faces that bound no pocket or boss the body closes
// (mitcad#4409: the reporter got only the kernel's terms, with neither).
constexpr const char* kFacesAdvice =
    "Pattern Type Faces copies the faces of a pocket or a boss; to copy another part of a "
    "body's shape, use Pattern Type Features, or Pattern Type Bodies with Operation Join where the "
    "command has it";

// The tool of faces whose openings no one surface of the body closes
// (mitcad#3002: the three walls of a notch in the side of a ring, open over
// its top, its bottom and its round side): the body with the faces removed,
// its neighbouring faces extended over the gap as Delete Face extends them,
// less the body (the empty space of a pocket), or the body less that (the
// material of a boss). The faces keep their names. Throws when the
// neighbours do not close the gap: faces of the body's outside (nothing
// beside them closes it), or neighbours whose extensions do not cross (the
// kernel's removal needs neighbours that intersect; tangent ones do not,
// mitcad#4409; an opening over two of them is closed by caps_on_two
// before, mitcad#4476), with what Pattern Type Faces copies and what to
// use else.
FaceTool tool_by_removal(const Shape& body, const std::vector<int>& indices) {
  BRepAlgoAPI_Defeaturing removal;
  removal.SetShape(body.occt());
  for (int f : indices) {
    removal.AddFaceToRemove(body.face(f));
  }
  removal.SetRunParallel(false);
  removal.SetToFillHistory(false);
  detail::build(removal);
  if (!removal.IsDone() || removal.HasErrors() ||
      removal.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature))) {
    throw std::invalid_argument(std::string("the selected faces cannot be closed into a solid: the "
                                            "body's faces around them do not meet over them. ") +
                                kFacesAdvice);
  }
  const TopoDS_Shape filled = removal.Shape();
  const double before = detail::closed_volume_of(body.occt());
  const double after = detail::closed_volume_of(filled);
  FaceTool result;
  // A pocket filled adds material; a boss taken away removes it.
  result.material = after < before;
  if (std::abs(after - before) <= kTolerance * std::max(1.0, before)) {
    throw std::invalid_argument(std::string("the faces bound no pocket and no boss of the body. ") +
                                kFacesAdvice);
  }
  BRepAlgoAPI_Cut cut;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(result.material ? body.occt() : filled);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(result.material ? filled : body.occt());
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  cut.SetNonDestructive(true);
  detail::build(cut);
  if (!cut.IsDone() || cut.HasErrors()) {
    throw std::runtime_error("the solid of the faces could not be made");
  }
  detail::FaceNamer namer(cut.Shape());
  for (int f : indices) {
    const TopoDS_Face& face = body.face(f);
    std::vector<TopoDS_Shape> images;
    for (NCollection_List<TopoDS_Shape>::Iterator image(cut.Modified(face)); image.More();
         image.Next()) {
      images.push_back(image.Value());
    }
    if (images.empty() && !cut.IsDeleted(face)) {
      images.push_back(face);
    }
    for (const TopoDS_Shape& image : images) {
      for (const std::string& name : body.face_names(f)) {
        namer.add(image, name);
      }
    }
  }
  namer.finish();
  detail::require_valid(namer.result(), "the solid of the faces");
  result.tool = namer.shape();
  return result;
}

// (mitcad#5744) The value of the environment variable `name`, empty when it
// is not set.
std::string environment_value(const char* name) {
#ifdef _WIN32
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, name) != 0 || value == nullptr) {
    return {};
  }
  std::string out(value);
  std::free(value);
  return out;
#else
  const char* value = std::getenv(name);
  return value != nullptr ? std::string(value) : std::string();
#endif
}

// (mitcad#5744) With MITCAD_UNION_TRACE set (not empty), the shared union
// (united) writes to the standard error, in lines `union-trace: ...`, the
// shapes it joins (their solids, faces, volumes and whether OCCT's checker
// found them valid) and each union it makes: its fuzzy value, OCCT's
// warnings, how many solids, shells and faces it holds, whether it lost
// material, and which candidate is taken or why none is. A Combine Join of
// two sections of a wrapped ring failed with "the union of the shapes gave
// an empty result" and nothing in the log said which step lost the solid.
// Nothing else changes.
bool tracing_union() {
  static const bool on = !environment_value("MITCAD_UNION_TRACE").empty();
  return on;
}

// The least time between two lines of a thread's trace that is told.
constexpr double kTracedSeconds = 0.5;

#if defined(__GNUC__) || defined(__clang__)
__attribute__((format(printf, 1, 2)))
#endif
void trace_union(const char* format, ...) {
  if (!tracing_union()) {
    return;
  }
  char line[1024];
  va_list args;
  va_start(args, format);
  std::vsnprintf(line, sizeof line, format, args);
  va_end(args);
  // The seconds of a slow step, on a line of their own after the line it began
  // with.
  thread_local std::optional<std::chrono::steady_clock::time_point> before;
  const auto now = std::chrono::steady_clock::now();
  if (const double seconds = before ? std::chrono::duration<double>(now - *before).count() : 0.0;
      seconds >= kTracedSeconds) {
    std::fprintf(stderr, "union-trace: %.2f s since the line before\n", seconds);
  }
  before = now;
  std::fprintf(stderr, "union-trace: %s\n", line);
  std::fflush(stderr);
}

// The number of sub-shapes of `type` in `shape`, for the union's trace.
int count_in(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// The indices, for the union's trace: `: 3 7`; nothing for none.
std::string traced_indices(const std::vector<std::size_t>& indices) {
  std::string text;
  for (const std::size_t i : indices) {
    text += (text.empty() ? ": " : " ") + std::to_string(i);
  }
  return text;
}

// The keys of the warnings of OCCT's union (or, with Message_Fail, of its
// errors, mitcad#6829), each with how often it came, for the union's trace
// (each key once: a union of two ring sections warned dozens of times of
// one kind, and the line was cut before its end).
std::string alert_keys(const BRepAlgoAPI_Fuse& fuse, Message_Gravity gravity) {
  std::vector<std::pair<std::string, int>> counts;
  for (const occ::handle<Message_Alert>& alert : fuse.GetReport()->GetAlerts(gravity)) {
    const std::string key(alert->GetMessageKey());
    const auto known =
        std::find_if(counts.begin(), counts.end(), [&key](const auto& entry) { return entry.first == key; });
    if (known == counts.end()) {
      counts.emplace_back(key, 1);
    } else {
      ++known->second;
    }
  }
  std::string keys;
  for (const auto& [key, count] : counts) {
    keys += (keys.empty() ? "" : " ") + key + " x" + std::to_string(count);
  }
  return keys.empty() ? "none" : keys;
}

// The shapes a union joins, for its trace: their count, each one's solids,
// faces, volume and whether OCCT's checker found it valid (unknown where
// it was not checked).
void trace_inputs(const std::vector<const Shape*>& shapes, double within) {
  if (!tracing_union()) {
    return;
  }
  trace_union("joining %zu shapes within %.3e mm", shapes.size(), within);
  for (std::size_t i = 0; i < shapes.size(); ++i) {
    const std::optional<bool> valid = shapes[i]->checked_valid();
    trace_union("  input %zu: %d solids, %d shells, %d faces, %.6e mm3, checked %s", i,
                count_in(shapes[i]->occt(), TopAbs_SOLID), count_in(shapes[i]->occt(), TopAbs_SHELL),
                count_in(shapes[i]->occt(), TopAbs_FACE), analysis::volume_properties(shapes[i]->occt()).Mass(),
                valid ? (*valid ? "valid" : "invalid") : "unknown");
  }
}

// (mitcad#5744) With MITCAD_UNION_DUMP naming a folder, the shapes of a
// union that fails are written there as BREP files
// (`union-<stamp>-<k>-input-<i>.brep`, the stamp the process's first dump's
// time, k counting the failures), so that the same union can be run again
// in DRAW. Nothing else changes.
// (mitcad#5793) With MITCAD_UNION_DUMP_ALL set as well (not empty), every
// union that `unite` makes writes its shapes so, and its result beside
// them (`union-<stamp>-<k>-result.brep`): a union taken though its seams
// are not clean (the joined copies of a wrapped ring, overlapping in
// wedges a few hundredths of a millimetre wide) can then be run again too.
bool dumping_every_union() {
  static const bool on = !environment_value("MITCAD_UNION_DUMP_ALL").empty();
  return on;
}

// `<folder>/union-<stamp>-` of this process's dumps, empty without a folder.
const std::string& dump_prefix() {
  static const std::string prefix = [] {
    const std::string folder = environment_value("MITCAD_UNION_DUMP");
    if (folder.empty()) {
      return std::string();
    }
    const auto now = std::chrono::system_clock::now().time_since_epoch();
    return folder + "/union-" +
           std::to_string(std::chrono::duration_cast<std::chrono::milliseconds>(now).count()) + "-";
  }();
  return prefix;
}

void write_dump(const TopoDS_Shape& shape, const std::string& path) {
  const bool written = BRepTools::Write(shape, path.c_str());
  std::fprintf(stderr, "union-trace: %s %s\n", written ? "wrote" : "could not write", path.c_str());
  std::fflush(stderr);
}

void dump_union(const std::vector<const Shape*>& shapes, const Shape* result = nullptr) {
  if (dump_prefix().empty()) {
    return;
  }
  static std::atomic<int> dumps{0};
  const std::string prefix = dump_prefix() + std::to_string(dumps++);
  for (std::size_t i = 0; i < shapes.size(); ++i) {
    write_dump(shapes[i]->occt(), prefix + "-input-" + std::to_string(i) + ".brep");
  }
  if (result != nullptr) {
    write_dump(result->occt(), prefix + "-result.brep");
  }
}

// (mitcad#6829) A face, an edge or a vertex for the union's trace: its kind,
// its box without the tolerances, its tolerance and an edge's length.
std::string traced_place(const TopoDS_Shape& shape) {
  const char* kind = "shape";
  double tolerance = 0.0;
  double length = -1.0;
  if (shape.ShapeType() == TopAbs_FACE) {
    kind = "face";
    tolerance = BRep_Tool::Tolerance(TopoDS::Face(shape));
  } else if (shape.ShapeType() == TopAbs_EDGE) {
    const TopoDS_Edge& edge = TopoDS::Edge(shape);
    kind = BRep_Tool::Degenerated(edge) ? "degenerated edge" : "edge";
    tolerance = BRep_Tool::Tolerance(edge);
    if (!BRep_Tool::Degenerated(edge)) {
      GProp_GProps along;
      BRepGProp::LinearProperties(edge, along);
      length = along.Mass();
    }
  } else if (shape.ShapeType() == TopAbs_VERTEX) {
    kind = "vertex";
    tolerance = BRep_Tool::Tolerance(TopoDS::Vertex(shape));
  }
  Bnd_Box box;
  BRepBndLib::Add(shape, box, false);
  if (box.IsVoid()) {
    return std::string(kind) + " without a box";
  }
  box.SetGap(0.0);
  const gp_Pnt low = box.CornerMin();
  const gp_Pnt high = box.CornerMax();
  char text[256];
  std::snprintf(text, sizeof text, "%s (%.6f, %.6f, %.6f) to (%.6f, %.6f, %.6f), tolerance %.2e", kind, low.X(),
                low.Y(), low.Z(), high.X(), high.Y(), high.Z(), tolerance);
  std::string out = text;
  if (length >= 0.0) {
    std::snprintf(text, sizeof text, ", length %.6f", length);
    out += text;
  }
  return out;
}

// (mitcad#6829) Where OCCT's alerts of an exact union are: the face, edges
// or vertices each lists. The kinds that leave the union wrong (pieces left
// unused, a step that failed) up to kTracedAlerts each, the others, of
// which there are many, three each. A Join of two copies in a reported ring
// left edges of three faces unused, and the log said only how many.
constexpr int kTracedAlerts = 20;
constexpr int kTracedParts = 12;

void trace_alerts(const BRepAlgoAPI_Fuse& fuse) {
  if (!tracing_union()) {
    return;
  }
  std::vector<std::pair<std::string, int>> counts;
  for (const Message_Gravity gravity : {Message_Fail, Message_Warning}) {
    for (const occ::handle<Message_Alert>& alert : fuse.GetReport()->GetAlerts(gravity)) {
      const occ::handle<TopoDS_AlertWithShape> with = occ::down_cast<TopoDS_AlertWithShape>(alert);
      if (with.IsNull() || with->GetShape().IsNull()) {
        continue;
      }
      const std::string key(alert->GetMessageKey());
      auto known = std::find_if(counts.begin(), counts.end(), [&key](const auto& entry) { return entry.first == key; });
      if (known == counts.end()) {
        known = counts.emplace(counts.end(), key, 0);
      }
      const bool breaks = key.find("Unused") != std::string::npos || key.find("Failed") != std::string::npos;
      if (++known->second > (breaks ? kTracedAlerts : 3)) {
        continue;
      }
      trace_union("  %s %d:", key.c_str(), known->second);
      try {
        if (with->GetShape().ShapeType() > TopAbs_WIRE || with->GetShape().ShapeType() == TopAbs_FACE) {
          trace_union("    %s", traced_place(with->GetShape()).c_str());
          continue;
        }
        int parts = 0;
        for (TopoDS_Iterator it(with->GetShape()); it.More() && parts < kTracedParts; it.Next(), ++parts) {
          trace_union("    %s", traced_place(it.Value()).c_str());
        }
      } catch (const Standard_Failure& failure) {
        trace_union("    its place cannot be told: %s", failure.what());
      }
    }
  }
}

// (mitcad#6829) Every face OCCT's checker refuses in the union `result` of
// `shapes`, with the wires, edges and vertices it refuses in it, and which
// of the shapes it refuses themselves; the union is written beside the
// dumped shapes (`union-<stamp>-refused-<k>.brep`). Asked only where the
// union fails for that.
void trace_refused(const std::vector<const Shape*>& shapes, const TopoDS_Shape& result) {
  if (!dump_prefix().empty()) {
    static std::atomic<int> refused{0};
    write_dump(result, dump_prefix() + "refused-" + std::to_string(refused++) + ".brep");
  }
  if (!tracing_union()) {
    return;
  }
  try {
    for (std::size_t i = 0; i < shapes.size(); ++i) {
      const std::optional<detail::CheckFinding> finding = detail::check_finding(shapes[i]->occt());
      trace_union("  input %zu is %s%s", i, finding ? "not valid" : "valid", finding ? finding->text.c_str() : "");
    }
    const std::vector<detail::RefusedFace> faces = detail::refused_where_changed(result, ShapeMap());
    trace_union("OCCT's checker refuses %zu faces of the union:", faces.size());
    for (std::size_t i = 0; i < faces.size() && i < static_cast<std::size_t>(kTracedAlerts); ++i) {
      trace_union("  %s", traced_place(faces[i].face).c_str());
      int parts = 0;
      for (const TopoDS_Shape& part : faces[i].parts) {
        if (parts++ < kTracedParts) {
          trace_union("    %s", traced_place(part).c_str());
        }
      }
    }
  } catch (const Standard_Failure& failure) {
    trace_union("the refused faces cannot be told: %s", failure.what());
  }
}

// (mitcad#8088) OCCT's union, whose shape can be replaced by a part of it: the
// union without the faces it has inside itself. Its history stays: the names
// carried to a face that is gone are passed by (FaceNamer::add), and the merge
// of the faces works on the shape that took its place.
class MendedFuse : public BRepAlgoAPI_Fuse {
public:
  void take(const TopoDS_Shape& rest) { myShape = rest; }
};

// (mitcad#8088) The edges of a union that other than two faces meet at, for its
// trace: how many uses and faces each has, and where it is.
void trace_crowded(const TopoDS_Shape& shape) {
  if (!tracing_union()) {
    return;
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> at_edges;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, at_edges);
  int traced = 0;
  for (int i = 1; i <= at_edges.Extent() && traced < kTracedAlerts; ++i) {
    const int uses = at_edges.FindFromIndex(i).Extent();
    if (uses == 2 || BRep_Tool::Degenerated(TopoDS::Edge(at_edges.FindKey(i)))) {
      continue;
    }
    ShapeMap faces;
    for (const TopoDS_Shape& face : at_edges.FindFromIndex(i)) {
      faces.Add(face);
    }
    ++traced;
    try {
      trace_union("  used %d times by %d faces: %s", uses, faces.Extent(), traced_place(at_edges.FindKey(i)).c_str());
    } catch (const Standard_Failure& failure) {
      trace_union("  used %d times by %d faces, its place cannot be told: %s", uses, faces.Extent(), failure.what());
    }
  }
}

// Whether a union of the shapes lost material they hold (mitcad#1273): it
// has no solid where they have some, or holds less volume than the largest
// of them by more than 1e-6 of the larger of 1 and that volume. A union
// never does. OCCT's exact union of a nut lying inside a threaded carriage,
// whose bore's seam and chamfer circle pass a few micrometres from the
// vertices of the carriage's thread, split a face of the carriage with
// edges left over and came out empty: its result checks as valid (it has
// nothing to check). The volumes are measured only for a union OCCT warned
// about (lost). And whether a union holds each of the shapes, warned or not
// (missing, mitcad#2053): a union that held more than the largest of them
// dropped 24 of 31 bodies.
class MaterialCheck {
public:
  explicit MaterialCheck(const std::vector<const Shape*>& shapes) : m_shapes(shapes) {
    for (const Shape* shape : shapes) {
      m_solids = m_solids || TopExp_Explorer(shape->occt(), TopAbs_SOLID).More();
    }
  }

  // No solid where the shapes have some.
  bool empty(const TopoDS_Shape& result) const {
    return m_solids && !TopExp_Explorer(result, TopAbs_SOLID).More();
  }

  // Empty, or less volume than the largest shape.
  bool lost(const TopoDS_Shape& result) const {
    if (!m_solids) {
      return false;
    }
    if (empty(result)) {
      return true;
    }
    if (m_largest < 0.0) {
      m_largest = 0.0;
      for (const Shape* shape : m_shapes) {
        m_largest = std::max(m_largest, volume(*shape));
      }
    }
    const double held = analysis::volume_properties(result).Mass();
    return held < m_largest - 1.0e-6 * std::max(1.0, m_largest);
  }

  // The shapes (indices, in order) of which a solid lies outside the
  // result (detail::missing_inputs), within `tolerance`; the points inside
  // them found once, when first asked.
  std::vector<std::size_t> missing(const TopoDS_Shape& result, double tolerance) const {
    if (!m_solids) {
      return {};
    }
    if (!m_points) {
      m_points = detail::points_inside(m_shapes);
    }
    return detail::missing_inputs(result, *m_points, tolerance);
  }

  // (mitcad#8094) The shapes (indices, in order) of which the result holds
  // nothing but what lies in the others (detail::leaves_out, `reach` its): a
  // pipe along a thin wall, whose points inside it (missing) lie on the
  // wall's own face, was gone from the union without a word.
  std::vector<std::size_t> left_out(const TopoDS_Shape& result, double reach) const {
    if (!m_solids || m_shapes.size() < 2) {
      return {};
    }
    if (m_held.empty()) {
      m_held.reserve(m_shapes.size());
      for (const Shape* shape : m_shapes) {
        m_held.emplace_back(shape->occt());
      }
    }
    detail::HeldSolids held(result);
    std::vector<std::size_t> out;
    for (std::size_t i = 0; i < m_shapes.size(); ++i) {
      const auto elsewhere = [this, i](const gp_Pnt& point) {
        for (std::size_t j = 0; j < m_held.size(); ++j) {
          if (j != i && m_held[j].holds(point)) {
            return true;
          }
        }
        return false;
      };
      if (detail::leaves_out(m_shapes[i]->occt(), elsewhere, held, reach)) {
        out.push_back(i);
      }
    }
    return out;
  }

  // (mitcad#8088) The shapes (indices, in order) of which the result lacks a
  // part (detail::loses_part, `reach` its): a union that lost one of a rail's
  // twelve ribs, or all of a rib but its stub in the rail, holds the points of
  // `missing` and `left_out`. `copies`: the shapes as the union was given them.
  std::vector<std::size_t> cut_short(const TopoDS_Shape& result, const std::vector<TopoDS_Shape>& copies,
                                     double reach) const {
    if (!m_solids || m_shapes.size() < 2 || copies.size() != m_shapes.size()) {
      return {};
    }
    ShapeMap kept;
    TopExp::MapShapes(result, TopAbs_FACE, kept);
    detail::HeldSolids held(result);
    std::vector<std::size_t> out;
    for (std::size_t i = 0; i < m_shapes.size(); ++i) {
      if (detail::loses_part(m_shapes[i]->occt(), copies[i], kept, held, reach)) {
        out.push_back(i);
      }
    }
    return out;
  }

  // (mitcad#8088) Whether the result has a face inside the shapes' material
  // (detail::has_inner_faces).
  bool inner_faces(const TopoDS_Shape& result) const {
    return m_solids && m_shapes.size() >= 2 && detail::has_inner_faces(result, given());
  }

  // (mitcad#8088) The result without the faces inside it
  // (detail::without_inner_faces), where what is left is valid.
  std::optional<TopoDS_Shape> without_inner_faces(const TopoDS_Shape& result) const {
    std::optional<TopoDS_Shape> rest = detail::without_inner_faces(result, given());
    if (rest && !detail::is_valid(*rest)) {
      trace_union("without the faces inside it the union is not valid");
      rest.reset();
    }
    return rest;
  }

private:
  std::vector<TopoDS_Shape> given() const {
    std::vector<TopoDS_Shape> out;
    out.reserve(m_shapes.size());
    for (const Shape* shape : m_shapes) {
      out.push_back(shape->occt());
    }
    return out;
  }

  const std::vector<const Shape*>& m_shapes;
  bool m_solids = false;
  mutable double m_largest = -1.0;
  mutable std::optional<std::vector<detail::InsidePoints>> m_points;
  mutable std::vector<detail::HeldSolids> m_held; // of each shape, for left_out
};

// The shape, marked as found valid by OCCT's checker (Shape::checked_valid):
// a union checks its result, and the operations on it then check only
// what they change (mitcad#1278).
ShapePtr checked(ShapePtr shape) {
  shape->set_checked_valid(true);
  return shape;
}

// Whether a face of the shape lies on a free-form surface (not a plane,
// cylinder, cone, sphere or torus): a B-spline, a swept surface, an offset.
bool free_form(const Shape& shape) {
  for (int i = 0; i < shape.face_count(); ++i) {
    switch (BRepAdaptor_Surface(shape.face(i), false).GetType()) {
    case GeomAbs_Plane:
    case GeomAbs_Cylinder:
    case GeomAbs_Cone:
    case GeomAbs_Sphere:
    case GeomAbs_Torus:
      break;
    default:
      return true;
    }
  }
  return false;
}

// How a union starts (united): with the near misses between its shapes
// united first (detail::near_misses) when it has enough shapes, or with the
// exact union of all (a union whose near misses are united already).
enum class Start { probe, exact };

// (mitcad#6829) What a union still may do once OCCT ended one with an error:
// `left`, the further unions the call of unite may make (shared by the
// unions it makes beside each other), and `on`, whether this union follows
// such an error. One that does is bounded: each union it makes counts, they
// are made one after the other and never of more than the shapes of the one
// that failed, a union of more than two is made exactly only and else of its
// two halves (no groups beside each other, no fuzzy value of all), and the
// first that cannot be made ends it.
struct AfterError {
  std::atomic<int>* left = nullptr;
  bool on = false;
};

ShapePtr united(const std::vector<const Shape*>& shapes, double within, Start start, AfterError after);

// (mitcad#4219) A union that lost material, with the shapes it lost (those
// of the shapes it was given of which it holds no solid, detail::
// missing_inputs) where it knows them: none where it came out empty or
// only held less volume than the largest of them. unite() names them in
// its error (detail::lost_inputs_error), so that a Combine's message can
// say which body it could not join: "the union lost material of the
// shapes it joins" alone did not tell a reporter which of the bodies to
// move.
class LostMaterial : public std::runtime_error {
public:
  LostMaterial(const char* message, std::vector<const Shape*> lost)
      : std::runtime_error(message), m_lost(std::move(lost)) {}

  const std::vector<const Shape*>& lost() const { return m_lost; }

private:
  std::vector<const Shape*> m_lost;
};

constexpr const char* kLostMaterial = "the union lost material of the shapes it joins";

// (mitcad#6829) A union that could not be made at all (OCCT's union failed
// or came out empty or invalid, and nothing tried after it gave a sound
// one), with the shapes it could not join. unite() names them in its error
// (detail::unjoined_inputs_error), so that a Combine's message can say
// which bodies: "the union failed" alone told a reporter nothing.
class NotJoined : public std::runtime_error {
public:
  NotJoined(const std::string& message, std::vector<const Shape*> shapes)
      : std::runtime_error(message), m_shapes(std::move(shapes)) {}

  const std::vector<const Shape*>& shapes() const { return m_shapes; }

private:
  std::vector<const Shape*> m_shapes;
};

constexpr const char* kUnionFailed = "the union failed";

// (mitcad#8094) A union with solids that hold material in common.
constexpr const char* kLeftApart = "the union leaves the shapes apart though they overlap: the geometry kernel did not "
                                   "find where their faces cross";

// Whether an error's text is of an operation that ran out of memory
// (util.hpp's run): no fault of the shapes.
bool out_of_memory(const std::string& text) { return text.find("out of memory") != std::string::npos; }

// For tests of what follows a union that OCCT refuses (mitcad#6829): true
// where MITCAD_TEST_OCCT_REFUSES names this one: "union" every union,
// "exact union" those without a fuzzy value, "union of more than two", and
// "union smaller first" those whose first shape is not the largest.
bool union_refused(const std::vector<const Shape*>& shapes, double fuzzy) {
  if (detail::refusal_asked("union") || (fuzzy <= 0.0 && detail::refusal_asked("exact union")) ||
      (shapes.size() > 2 && detail::refusal_asked("union of more than two"))) {
    return true;
  }
  if (!detail::refusal_asked("union smaller first")) {
    return false;
  }
  const double first = volume_of(shapes.front()->occt());
  return std::any_of(shapes.begin(), shapes.end(),
                     [first](const Shape* shape) { return volume_of(shape->occt()) > first; });
}

// The shapes of `shapes` at the indices `indices`.
std::vector<const Shape*> shapes_at(const std::vector<const Shape*>& shapes, const std::vector<std::size_t>& indices) {
  std::vector<const Shape*> out;
  for (const std::size_t i : indices) {
    if (i < shapes.size()) {
      out.push_back(shapes[i]);
    }
  }
  return out;
}

// The shapes of the sides (each the shapes one input of a union was made of)
// that may meet a shape of another side, by their boxes (mitcad#6829): where
// two halves of a ring could not be joined, the shapes at their two seams
// and not the whole ring. All of them where the boxes tell no two.
std::vector<const Shape*> meeting_shapes(const std::vector<std::vector<const Shape*>>& sides) {
  std::vector<const Shape*> all;
  std::vector<std::size_t> side_of;
  std::vector<Bnd_Box> boxes;
  for (std::size_t side = 0; side < sides.size(); ++side) {
    for (const Shape* shape : sides[side]) {
      Bnd_Box box;
      BRepBndLib::Add(shape->occt(), box);
      if (!box.IsVoid()) {
        box.Enlarge(detail::kUnusedReach);
      }
      all.push_back(shape);
      side_of.push_back(side);
      boxes.push_back(box);
    }
  }
  std::vector<const Shape*> meeting;
  for (std::size_t i = 0; i < all.size(); ++i) {
    bool meets = false;
    for (std::size_t j = 0; j < all.size() && !meets; ++j) {
      meets = side_of[j] != side_of[i] && !boxes[i].IsVoid() && !boxes[j].IsVoid() && !boxes[i].IsOut(boxes[j]);
    }
    if (meets) {
      meeting.push_back(all[i]);
    }
  }
  return meeting.size() > 1 ? meeting : all;
}

// The union of `next` (united), some of which are unions of others made on
// the way (`made_of`: each such union with the shapes it was made of): a
// union that lost one of those lost the shapes it was made of (mitcad#4219),
// and one that could not join one of those could not join those of them that
// meet the others (mitcad#6829), so that the shapes it names are the
// caller's.
ShapePtr united_of(const std::vector<const Shape*>& next,
                   const std::vector<std::pair<const Shape*, std::vector<const Shape*>>>& made_of, double within,
                   Start start, AfterError after) {
  const auto sources = [&made_of](const Shape* shape) {
    const auto made =
        std::find_if(made_of.begin(), made_of.end(), [shape](const auto& entry) { return entry.first == shape; });
    return made == made_of.end() ? std::vector<const Shape*>{shape} : made->second;
  };
  try {
    return united(next, within, start, after);
  } catch (const LostMaterial& failure) {
    std::vector<const Shape*> lost;
    for (const Shape* shape : failure.lost()) {
      const std::vector<const Shape*> from = sources(shape);
      lost.insert(lost.end(), from.begin(), from.end());
    }
    throw LostMaterial(failure.what(), std::move(lost));
  } catch (const NotJoined& failure) {
    std::vector<std::vector<const Shape*>> sides;
    bool of_others = false;
    for (const Shape* shape : failure.shapes()) {
      sides.push_back(sources(shape));
      of_others = of_others || sides.back().size() != 1 || sides.back().front() != shape;
    }
    if (!of_others) {
      throw;
    }
    throw NotJoined(failure.what(), meeting_shapes(sides));
  }
}

// The union itself (united, which names the shapes of one that fails).
ShapePtr united_shapes(const std::vector<const Shape*>& shapes, double within, Start start, AfterError after) {
  if (shapes.size() == 1) {
    return std::make_shared<Shape>(*shapes.front());
  }
  // Shapes whose boxes meet, directly or through others, are united group
  // by group, the groups beside each other, and put together without a
  // boolean operation (union_groups.hpp, mitcad#1273). A pattern's copies
  // are mostly apart: fusing 90 of them took most of a minute; one union of
  // a machine's 257 bodies at once took most of a minute and 12.7 GB. Boxes
  // within the tolerance of a union within one meet (its fuzzy value may
  // join them).
  const std::vector<std::vector<std::size_t>> groups =
      detail::box_groups(shapes, std::max(kTolerance, within));
  if (groups.size() > 1) {
    return detail::grouped_union(
        shapes, groups,
        [within, after](const std::vector<const Shape*>& group) { return united(group, within, Start::probe, after); },
        after.on);
  }
  // (mitcad#400) The shapes of elementary faces are joined first, and the
  // shapes with free-form faces then with their union. OCCT's union
  // intersects every pair of faces that meet; a sketch's lines split a
  // slab's rim and a tread's sides into many faces, which the face merge
  // after the union makes one again. Joined in one go, each of those pieces
  // met a helical stringer's faces on the same cylinder: a free-form face
  // against a cylinder it lies on is the costliest pair, walked over the
  // whole of both, and the merge after it broke the result, which was then
  // joined again without it (a spiral stair's 40 treads and two stringers:
  // 10 s on 16 cores, 72 s on fewer, 2292 faces). Joined first, the
  // treads' merged faces meet the stringers once each. Only a few shapes
  // with free-form faces among many (mitcad#1273): a machine's 257 bodies,
  // 30 of them with threads and other free-form faces, each meeting a few
  // others, took two unions of most of the bodies so, and a fault between
  // a body joined first and one joined after could be mended only in the
  // union of all.
  std::vector<const Shape*> elementary;
  std::vector<const Shape*> rest;
  for (const Shape* shape : shapes) {
    (free_form(*shape) ? rest : elementary).push_back(shape);
  }
  if (elementary.size() > 1 && !rest.empty() && rest.size() <= kFewFreeForm) {
    const ShapePtr first = united(elementary, within, Start::probe, after);
    rest.insert(rest.begin(), first.get());
    return united_of(rest, {{first.get(), elementary}}, within, Start::probe, after);
  }
  // (mitcad#1278) Shapes that meet only within micrometres, a vertex of
  // one near a face of the other but not on it (detail::near_misses: two
  // copies of a plate whose side walls lie 1e-4 mm apart, a nut inside a
  // threaded carriage whose thread's vertices lie micrometres from the
  // nut's bore), are where OCCT's exact union goes wrong. Before the union
  // of many, such pairs, and those linked through each other, are united
  // first, each such union beside the others and finding its own fuzzy
  // value where its exact one is wrong (below); the union of all is then
  // made once, with them in their places. Found only in the union of all,
  // such places took a second union of all (below): a machine's 257
  // bodies, 105 places in 18 of them, two unions of some 10 s each. Pairs
  // whose boxes do not meet have no such place.
  if (start == Start::probe && shapes.size() >= kProbeFrom && !after.on) {
    const std::vector<std::pair<std::size_t, std::size_t>> pairs =
        detail::box_pairs(shapes, std::max(kTolerance, within));
    const std::vector<char> missed = detail::near_misses(shapes, pairs, detail::kUnusedReach);
    std::vector<std::pair<std::size_t, std::size_t>> links;
    for (std::size_t k = 0; k < pairs.size(); ++k) {
      if (missed[k] != 0) {
        links.push_back(pairs[k]);
      }
    }
    std::vector<std::vector<std::size_t>> spots;
    for (std::vector<std::size_t>& group : detail::linked_groups(shapes.size(), links)) {
      if (group.size() > 1) {
        spots.push_back(std::move(group));
      }
    }
    if (!spots.empty() && spots.front().size() < shapes.size()) {
      std::vector<ShapePtr> mended(spots.size());
      detail::parallel_jobs(spots.size(), [&](std::size_t k) {
        std::vector<const Shape*> members;
        for (const std::size_t i : spots[k]) {
          members.push_back(shapes[i]);
        }
        mended[k] = united(members, within, Start::exact, after);
      });
      // The shapes in their order, each spot's union in the place of its
      // first shape.
      std::vector<std::size_t> spot_of(shapes.size(), spots.size());
      for (std::size_t k = 0; k < spots.size(); ++k) {
        for (const std::size_t i : spots[k]) {
          spot_of[i] = k;
        }
      }
      std::vector<const Shape*> next;
      std::vector<std::pair<const Shape*, std::vector<const Shape*>>> made_of;
      for (std::size_t i = 0; i < shapes.size(); ++i) {
        const std::size_t k = spot_of[i];
        if (k == spots.size()) {
          next.push_back(shapes[i]);
        } else if (spots[k].front() == i) {
          next.push_back(mended[k].get());
          made_of.emplace_back(mended[k].get(), shapes_at(shapes, spots[k]));
        }
      }
      return united_of(next, made_of, within, Start::exact, after);
    }
  }
  // The union, whether OCCT left edges or faces of it unused (a face it
  // could not rebuild of its pieces, faces it could not make a solid of:
  // such a union lacks what those built) and the boxes of those, and
  // whether it has no solid where the shapes have some. `merged` is the
  // union with its faces merged, `plain` as OCCT's union left them (the
  // merge works on copies of what it changes, SetSafeInputMode, but for
  // curves it moves in place: `unmerged` has them as they were, put back
  // where the merged union is not taken, UnmergedCurves, mitcad#7449).
  // `missing`: the shapes (indices)
  // of which a solid lies outside OCCT's union (MaterialCheck::missing,
  // mitcad#2053), looked for in every union that is not empty or, without
  // `whole`, left pieces unused. Without `whole`, a union OCCT left pieces
  // of unused or an empty one is not named (it is not used), and one that
  // misses a shape never is (mitcad#7342). `merged` and `plain` hold their
  // faces' names as carried; the pieces of split faces are numbered only in
  // the one that is taken (shape_of), as that measures every such piece.
  // `kept`: the faces of the copies of the shapes the union
  // was made of, which the union and its merge keep as they were where
  // they change nothing on them (mitcad#3825, joined below).
  //
  // (mitcad#6055) `made`: OCCT's exact union itself, with the copies it was
  // made on, where it was not named: it may stand as made after no fuzzy
  // value gave a sound one, and is then named and checked as it is
  // (completed) instead of being made a second time.
  struct Made {
    explicit Made(const std::vector<TopoDS_Shape>& inputs) : copy(inputs) {}

    detail::InputCopy copy;
    std::vector<detail::FaceCurves> curves_before;
    MendedFuse fuse;
  };
  struct Fused {
    std::shared_ptr<Made> made;
    std::optional<detail::FaceNamer> merged;
    std::optional<detail::FaceNamer> plain;
    std::shared_ptr<detail::UnmergedCurves> unmerged; // where there is a `merged`
    std::shared_ptr<detail::InputCopy> as_made; // a copy of `plain`'s shape from before the merge
    bool dropped = false;
    // (mitcad#5744) `dropped` by an alert of edges or faces OCCT left
    // unused, not only by acquired self-intersections.
    bool left_unused = false;
    // (mitcad#6112) `dropped` by an acquired self-intersection, whether or
    // not also by the others.
    bool self_met = false;
    // (mitcad#7337) Where they came to meet (detail::meeting_place), of the
    // exact union.
    std::vector<Bnd_Box> met;
    int solids = 0;
    // (mitcad#6829) OCCT's union ended with an error and gave no shape: it
    // counts as an empty one, whatever the shapes are.
    bool failed = false;
    bool empty = false;
    bool warned = false; // any warning of OCCT's
    std::vector<Bnd_Box> unused;
    std::vector<std::size_t> missing;
    // (mitcad#8088) The copies the union was made on, of one made whole.
    std::vector<TopoDS_Shape> copies;
    // (mitcad#8094) The shapes of two of its solids that overlap (left_apart).
    std::vector<std::size_t> apart;
    // (mitcad#8088) It has a face inside itself (MaterialCheck::inner_faces).
    bool inner = false;
    double tolerance = kTolerance; // of the checks of what it holds
    ShapeMap kept;
    // (mitcad#5491) Where every shape was found valid by OCCT's checker: the
    // faces of `kept` whose edges' curves on them the merge left as they
    // were (detail::FaceCurves), which the checks of the union then pass
    // by (detail::is_valid_where_changed), as a boolean operation's.
    std::optional<ShapeMap> checked_kept;
  };
  // Whether every shape was found valid by OCCT's checker (a pattern's
  // copies of a tapped hole with its thread's faces whole over all the
  // turns: the whole union was checked again, each copy's crest with its
  // two long helices intersected with each other, mitcad#5491).
  const bool inputs_valid = std::all_of(shapes.begin(), shapes.end(), [](const Shape* shape) {
    return shape->checked_valid().value_or(false);
  });
  trace_inputs(shapes, within);
  const MaterialCheck material(shapes);
  // (mitcad#8094) The shapes (indices, in order) of the first two solids of a
  // union that hold material in common (detail::shapes_overlap); none where
  // its solids are apart, as a union's are. OCCT did not find where the faces
  // of the two cross and gave both as they were. Two solids with a shape in
  // common are passed by: a body whose own solids overlap is given so.
  const auto left_apart = [&](Made& made) -> std::vector<std::size_t> {
    std::vector<ShapePtr> solids;
    std::vector<Bnd_Box> boxes;
    for (TopExp_Explorer it(made.fuse.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
      solids.push_back(std::make_shared<Shape>(it.Current()));
      Bnd_Box box;
      BRepBndLib::Add(it.Current(), box);
      boxes.push_back(box);
    }
    if (solids.size() < 2) {
      return {};
    }
    // Which shapes each solid has faces of, found when first asked.
    std::vector<std::vector<char>> holds;
    const auto find_shapes = [&] {
      std::vector<ShapeMap> faces(solids.size());
      for (std::size_t k = 0; k < solids.size(); ++k) {
        TopExp::MapShapes(solids[k]->occt(), TopAbs_FACE, faces[k]);
      }
      holds.assign(solids.size(), std::vector<char>(shapes.size(), 0));
      for (std::size_t i = 0; i < shapes.size(); ++i) {
        const auto mark = [&](const TopoDS_Shape& face) {
          for (std::size_t k = 0; k < solids.size(); ++k) {
            if (faces[k].Contains(face)) {
              holds[k][i] = 1;
            }
          }
        };
        for (TopExp_Explorer it(made.copy.shape(i), TopAbs_FACE); it.More(); it.Next()) {
          if (made.fuse.IsDeleted(it.Current())) {
            continue;
          }
          const NCollection_List<TopoDS_Shape>& images = made.fuse.Modified(it.Current());
          if (images.IsEmpty()) {
            mark(it.Current());
          }
          for (const TopoDS_Shape& image : images) {
            mark(image);
          }
        }
      }
    };
    for (std::size_t a = 0; a < solids.size(); ++a) {
      for (std::size_t b = a + 1; b < solids.size(); ++b) {
        if (boxes[a].IsVoid() || boxes[b].IsVoid() || boxes[a].IsOut(boxes[b])) {
          continue;
        }
        throw_if_cancelled();
        if (holds.empty()) {
          find_shapes();
        }
        std::vector<std::size_t> both;
        bool shared = false;
        for (std::size_t i = 0; i < shapes.size(); ++i) {
          shared = shared || (holds[a][i] != 0 && holds[b][i] != 0);
          if (holds[a][i] != 0 || holds[b][i] != 0) {
            both.push_back(i);
          }
        }
        if (shared || both.size() < 2) {
          continue;
        }
        // (Where OCCT fails to measure it, that they overlap is not shown.)
        try {
          if (detail::shapes_overlap(*solids[a], *solids[b])) {
            return both;
          }
        } catch (const Standard_OutOfMemory&) {
          throw;
        } catch (const Standard_Failure&) {
          continue;
        }
      }
    }
    return {};
  };
  // The rest of a union `out` that OCCT made (`made`), where it is made
  // whole: what it holds, its faces named, and them merged. (mitcad#7342)
  // One that misses a shape is taken by nothing, whatever its faces: it is
  // neither named nor merged. A reported Join of two wrapped copies spent
  // 14 s on that, as long as on the union, and then failed for the copy it
  // had lost. (mitcad#7337) Nor is one that came out empty: nothing takes it
  // either, and where the exact union was only not valid, the empty one,
  // which has nothing to check, passed for a valid one.
  const auto completed = [&](Fused out, Made& made, double fuzzy) {
    // Every shape in the union, warned or not (mitcad#2053); a fuzzy union
    // may move faces by its fuzzy value.
    out.tolerance = std::max(kTolerance, fuzzy);
    if (out.empty) {
      return out;
    }
    // (mitcad#8088) A union with a face inside itself is wrong, as a boolean
    // operation's (boolean.cpp, mitcad#235): two half-round pipes joined by
    // twelve arched ribs had the piece of a pipe's end and a quarter of its wall
    // left in the solid where the last rib ends on it, once for either side, at
    // every fuzzy value. Such faces bound nothing: the union is what is left
    // without them, where that is closed and valid, and all that follows asks
    // that one. Else the union counts as wrong, and is named and merged all the
    // same: where no fuzzy value gives a sound one, it stands as made.
    out.inner = material.inner_faces(made.fuse.Shape());
    if (out.inner) {
      trace_union("union at fuzzy %.1e: a face of it lies inside it", fuzzy);
      trace_crowded(made.fuse.Shape());
      if (const std::optional<TopoDS_Shape> rest = material.without_inner_faces(made.fuse.Shape())) {
        trace_union("its faces inside it are taken away: %d faces are left of %d", count_in(*rest, TopAbs_FACE),
                    count_in(made.fuse.Shape(), TopAbs_FACE));
        made.fuse.take(*rest);
        out.inner = false;
      } else {
        trace_union("its faces inside it cannot be taken away: what is left is not closed or not valid");
      }
    }
    out.missing = material.missing(made.fuse.Shape(), out.tolerance);
    if (out.missing.empty()) {
      out.missing = material.left_out(made.fuse.Shape(), std::max(detail::kUnusedReach, fuzzy));
    }
    trace_union("union at fuzzy %.1e: %zu of the shapes lie outside it", fuzzy, out.missing.size());
    if (out.missing.empty()) {
      const std::size_t classified = detail::points_classified();
      for (std::size_t i = 0; i < shapes.size(); ++i) {
        out.copies.push_back(made.copy.shape(i));
      }
      out.missing = material.cut_short(made.fuse.Shape(), out.copies, std::max(detail::kUnusedReach, fuzzy));
      trace_union("union at fuzzy %.1e: %zu of the shapes lie outside it in part%s; %zu points given to the classifier",
                  fuzzy, out.missing.size(), traced_indices(out.missing).c_str(),
                  detail::points_classified() - classified);
    }
    if (!out.missing.empty()) {
      return out;
    }
    out.apart = left_apart(made);
    if (!out.apart.empty()) {
      trace_union("union at fuzzy %.1e: two of its solids overlap, of %zu shapes", fuzzy, out.apart.size());
      return out;
    }
    // (Without the numbers of split faces' pieces: shape_of.)
    const auto named = [&] {
      detail::FaceNamer namer(made.fuse.Shape());
      int source = 0;
      for (const Shape* shape : shapes) {
        namer.carry(made.fuse, *shape, made.copy, source++);
      }
      return namer;
    };
    out.plain.emplace(named());
    trace_union("its faces are named as made");
    out.unmerged = std::make_shared<detail::UnmergedCurves>(made.fuse.Shape());
    out.as_made = std::make_shared<detail::InputCopy>(made.fuse.Shape());
    made.fuse.SimplifyResult();
    trace_union("its faces are merged");
    out.merged.emplace(named());
    trace_union("its faces are named and merged: %d faces", count_in(made.fuse.Shape(), TopAbs_FACE));
    if (inputs_valid) {
      ShapeMap checked_kept;
      for (const detail::FaceCurves& curves : made.curves_before) {
        curves.add_kept(checked_kept);
      }
      out.checked_kept = std::move(checked_kept);
    }
    return out;
  };
  const auto fused = [&](double fuzzy, bool whole) {
    if (after.on && after.left->fetch_sub(1) <= 0) {
      trace_union("no further union is made: %d were made after OCCT's error", kUnionsAfterError);
      throw std::runtime_error(kUnionFailed);
    }
    trace_union("making the union, fuzzy value %.1e", fuzzy);
    // On a copy of the shapes, as a boolean operation (boolean.cpp): the
    // face merge writes into the sub-shapes the union kept.
    std::vector<TopoDS_Shape> inputs;
    for (const Shape* shape : shapes) {
      inputs.push_back(shape->occt());
    }
    const auto made = std::make_shared<Made>(inputs);
    const detail::InputCopy& copy = made->copy;
    BRepAlgoAPI_Fuse& fuse = made->fuse;
    if (inputs_valid) {
      for (std::size_t i = 0; i < shapes.size(); ++i) {
        made->curves_before.emplace_back(copy.shape(i));
      }
    }
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(copy.shape(0));
    NCollection_List<TopoDS_Shape> tools;
    for (std::size_t i = 1; i < shapes.size(); ++i) {
      tools.Append(copy.shape(i));
    }
    fuse.SetArguments(arguments);
    fuse.SetTools(tools);
    fuse.SetNonDestructive(true);
    // On all cores, as the booleans (boolean.cpp): the union of a part
    // with a thread insert whose faces run 25 turns took 20 s on one
    // (mitcad#235).
    fuse.SetRunParallel(true);
    if (fuzzy > 0.0) {
      fuse.SetFuzzyValue(fuzzy);
    }
    // (W-739) For tests of shapes that every union leaves apart, as a join's
    // (boolean.cpp's run_operation): OCCT's gluing finds no crossing of two faces.
    if (detail::refusal_asked("join sections")) {
      fuse.SetGlue(BOPAlgo_GlueShift);
      trace_union("the sections of its faces are refused");
    }
    const std::size_t allocations = failed_allocations_in_thread();
    detail::build(fuse);
    if (!fuse.IsDone() || fuse.HasErrors() || union_refused(shapes, fuzzy)) {
      // (An error OCCT made of an allocation that failed is no fault of the
      // shapes.)
      detail::throw_if_allocation_failed(allocations);
      trace_union("union at fuzzy %.1e: OCCT's union failed; errors: %s; warnings: %s", fuzzy,
                  alert_keys(fuse, Message_Fail).c_str(), alert_keys(fuse, Message_Warning).c_str());
      if (fuzzy <= 0.0) {
        trace_alerts(fuse);
      }
      Fused none;
      none.failed = true;
      none.empty = true;
      return none;
    }
    Fused out;
    for (std::size_t i = 0; i < shapes.size(); ++i) {
      TopExp::MapShapes(copy.shape(i), TopAbs_FACE, out.kept);
    }
    out.warned = fuse.HasWarnings();
    out.empty = material.empty(fuse.Shape());
    // Where the unused pieces are: the edges an alert lists beside its
    // face, else what it lists. Sub-shapes of one shape that the union's
    // tolerances made meet (an acquired self-intersection) are such a
    // place too: a threaded carriage and a mount whose stud stands in the
    // thread's hole, coaxial with it, came out of the exact union as two
    // solids, OCCT warning only of that.
    for (const occ::handle<Message_Alert>& alert : fuse.GetReport()->GetAlerts(Message_Warning)) {
      if (!detail::leaves_pieces_unused(alert)) {
        continue;
      }
      out.dropped = true;
      const bool self_met = alert->IsKind(STANDARD_TYPE(BOPAlgo_AlertAcquiredSelfIntersection));
      out.left_unused = out.left_unused || !self_met;
      out.self_met = out.self_met || self_met;
      if (self_met && fuzzy <= 0.0) {
        if (const Bnd_Box place = detail::meeting_place(alert, detail::kUnusedReach); !place.IsVoid()) {
          out.met.push_back(place);
        }
      }
      const occ::handle<TopoDS_AlertWithShape> with = occ::down_cast<TopoDS_AlertWithShape>(alert);
      Bnd_Box box;
      if (!with.IsNull() && !with->GetShape().IsNull()) {
        for (TopoDS_Iterator it(with->GetShape()); it.More(); it.Next()) {
          if (it.Value().ShapeType() != TopAbs_FACE) {
            BRepBndLib::Add(it.Value(), box);
          }
        }
        if (box.IsVoid()) {
          BRepBndLib::Add(with->GetShape(), box);
        }
      }
      out.unused.push_back(box);
    }
    out.solids = count_in(fuse.Shape(), TopAbs_SOLID);
    trace_union("union at fuzzy %.1e: %d solids, %d shells, %d faces; pieces unused %d (edges or faces %d), "
                "empty %d; warnings: %s",
                fuzzy, out.solids, count_in(fuse.Shape(), TopAbs_SHELL), count_in(fuse.Shape(), TopAbs_FACE),
                out.dropped ? 1 : 0, out.left_unused ? 1 : 0, out.empty ? 1 : 0,
                alert_keys(fuse, Message_Warning).c_str());
    if (fuzzy <= 0.0) {
      trace_alerts(fuse);
    }
    if (!whole && (out.dropped || out.empty)) {
      // (Of shapes with many faces it is let go, for its memory.)
      if (!out.empty && (shapes.size() < kProbeFrom || out.kept.Extent() <= kKeptFaces)) {
        out.made = made;
      }
      return out;
    }
    return completed(std::move(out), *made, fuzzy);
  };
  // Whether OCCT's checker finds the union `result` of a candidate valid:
  // where it changed, where every shape was found valid (mitcad#5491).
  const auto valid_union = [](const Fused& candidate, const TopoDS_Shape& result) {
    return candidate.checked_kept ? detail::is_valid_where_changed(result, *candidate.checked_kept)
                                  : detail::is_valid(result);
  };
  // Whether the union with its faces merged still holds every shape
  // (mitcad#2053): the merge rebuilds faces and solids.
  const auto merged_holds = [&](const Fused& candidate) {
    const double reach = std::max(detail::kUnusedReach, candidate.tolerance);
    const std::vector<std::size_t> cut_short =
        material.cut_short(candidate.merged->result(), candidate.copies, reach);
    if (!cut_short.empty()) {
      trace_union("the merged union lacks a part of %zu of the shapes%s", cut_short.size(),
                  traced_indices(cut_short).c_str());
    }
    // (Nor does the merge leave a face inside a union that had none.)
    const bool inner = !candidate.inner && material.inner_faces(candidate.merged->result());
    if (inner) {
      trace_union("a face of the merged union lies inside it");
    }
    return cut_short.empty() && !inner && material.missing(candidate.merged->result(), candidate.tolerance).empty();
  };
  // Whether the union with its faces merged is to be taken: valid and with
  // every shape. Where it is not, it never is, and the union as made has its
  // edges' curves back that the merge moved in place (UnmergedCurves,
  // mitcad#7449).
  const auto takes_merged = [&](const Fused& candidate) {
    if (candidate.unmerged->restored()) {
      return false;
    }
    if (valid_union(candidate, candidate.merged->result()) && merged_holds(candidate)) {
      return true;
    }
    candidate.unmerged->restore();
    trace_union("the merged union is not taken: the edges of the union as made have their curves back");
    return false;
  };
  // Whether the union as made lost material (MaterialCheck::lost). One that
  // seems to have is measured again where the merge had moved its curves.
  const auto plain_lost = [&](const Fused& candidate) {
    return material.lost(candidate.plain->result()) &&
           (takes_merged(candidate) || material.lost(candidate.plain->result()));
  };
  // The union to take of a candidate: nothing left unused, a solid where
  // the shapes have one, every shape in it, and valid; its faces merged,
  // else as OCCT's union left them where the merge breaks it (as a boolean
  // operation's, boolean.cpp).
  // (mitcad#5744) With `as_made`, a union OCCT warned of pieces left
  // unused counts as sound where it is one solid that holds every shape and
  // their material, as an exact union so warned stands as made (below):
  // the fuzzy unions of shapes whose exact union is empty.
  const auto sound = [&](const Fused& candidate, bool as_made = false) -> const detail::FaceNamer* {
    const bool dropped =
        candidate.dropped && !(as_made && candidate.solids == 1 && candidate.plain && !plain_lost(candidate));
    if (dropped || candidate.empty || !candidate.missing.empty() || !candidate.apart.empty() || candidate.inner ||
        !candidate.merged) {
      return nullptr;
    }
    const detail::FaceNamer* taken = &*candidate.merged;
    if (!takes_merged(candidate)) {
      taken = &*candidate.plain;
      if (!valid_union(candidate, taken->result())) {
        trace_union("union checked within %.1e: not valid, merged or as made", candidate.tolerance);
        return nullptr;
      }
      trace_union("union checked within %.1e: taken as made (the merged one is not valid or misses a shape)",
                  candidate.tolerance);
    }
    return taken;
  };
  const auto lost_in = [&](const Fused& candidate) {
    return candidate.empty || !candidate.missing.empty() || !candidate.apart.empty() ||
           (candidate.warned && candidate.plain && plain_lost(candidate));
  };
  // The shape of the union taken, merged or as made, with its faces' names
  // (mitcad#7342): the pieces of its split faces are numbered here, where it
  // is taken. Numbering integrates the area of every such piece; before, the
  // faces as made and the merged ones were both numbered and one of the two
  // thrown away.
  // With `merged`, the candidate whose merged faces those are, it has the names
  // from before the merge too.
  const auto shape_of = [](const detail::FaceNamer& taken, const Fused* merged) {
    trace_union("numbering the pieces of its split faces");
    detail::FaceNamer namer = taken;
    detail::PieceWork work;
    namer.finish(&work);
    // (mitcad#7386) Which part of it took the time.
    trace_union("the pieces of its split faces are numbered: %zu pieces, %zu of them measured before; on all "
                "threads together %.2f s for their bytes, %.2f s for their areas, %.2f s for their boxes",
                work.pieces, work.kept, work.bytes, work.integrals, work.boxes);
    if (merged != nullptr) {
      namer.keep_former_names(*merged->plain, *merged->as_made, false);
    }
    ShapePtr shape = namer.shape();
    trace_union("its edges are named");
    return shape;
  };
  // (mitcad#3825) The union taken of a candidate with its faces that lie
  // on one surface and meet along an edge joined into one face, keeping
  // all their names, as a boolean operation's are (boolean.cpp,
  // detail::join_same_surfaces). OCCT's merge (SimplifyResult) is exact:
  // planes whose normals differ by more than about 1e-12 rad, or lie more
  // than 1e-7 mm apart, it leaves apart, and where its merge breaks the
  // union the union is taken as OCCT left it, every face split where the
  // shapes met: a Combine Join of a reported stand with the mirrored
  // extrusion that extends it showed a line across its flat face where the
  // two met. Only the groups of such faces that hold a face the
  // union made or changed are joined: faces it kept as its shapes had them
  // stay so (detail::join_same_surfaces_near), as after a local cut. A
  // group whose joined face would not be valid stays apart, said in an
  // information of the result. Real creases (normals more than 1e-9 rad
  // apart), steps and gaps stay.
  // (W-768) Where the merge made faces of several shapes one, the names from
  // before it are kept (Shape::former_names), as a boolean operation's join
  // keeps them.
  const auto named_shape = [&shape_of](const Fused& candidate, const detail::FaceNamer& taken) {
    const bool merged = candidate.merged && &taken == &*candidate.merged && candidate.as_made &&
                        taken.merged_across_inputs(*candidate.plain);
    return checked(shape_of(taken, merged ? &candidate : nullptr));
  };
  const auto joined_near = [](const ShapePtr& shape, const ShapeMap& kept) {
    const ShapePtr joined = detail::join_same_surfaces_near(shape, kept);
    if (joined != shape) {
      joined->take_former_names(*shape);
    }
    return joined;
  };
  const auto finished = [&named_shape, &joined_near](const Fused& candidate, const detail::FaceNamer& taken) {
    return joined_near(named_shape(candidate, taken), candidate.kept);
  };
  // (mitcad#6829) One that OCCT ends with an error is wrong as an empty one
  // is, not the end of the union: a reported Join of two neighbours in a
  // ring of 76 wrapped copies failed there with "the union failed", and
  // nothing below was tried. What follows it is bounded (AfterError).
  Fused exact = fused(0.0, false);
  after.on = after.on || exact.failed;
  if (const detail::FaceNamer* taken = sound(exact)) {
    trace_union("the exact union is taken");
    return finished(exact, *taken);
  }
  const bool wrong = exact.dropped || lost_in(exact) || exact.inner;
  trace_union("the exact union is not taken: %s",
              exact.failed  ? "OCCT could not make it"
              : exact.inner ? "it is wrong (a face inside it)"
              : wrong       ? "it is wrong (pieces unused or material lost)"
                            : "it is not valid");
  // (mitcad#1273) A union whose pieces OCCT left unused, or that lost
  // material, is wrong whatever the tolerance: OCCT's exact union of
  // shapes that meet only within micrometres (two copies of a plate whose
  // side walls lie 1e-4 mm apart; a nut inside a threaded carriage, its
  // bore's seam micrometres from the vertices of the thread's faces)
  // splits their faces with edges left over. Where the unused pieces lie,
  // the shapes whose boxes reach them are united first, group by group of
  // meeting boxes, each such union finding its own fuzzy value (below);
  // the union of all is then made again with those unions in their
  // places, exactly. So the fuzzy value stays where it is needed, and the
  // union of all is made twice, not once for every fuzzy value tried; a
  // union of many whose near misses (above) were the wrong places is made
  // once.
  if (wrong && !exact.unused.empty() && shapes.size() > 2 && !after.on) {
    std::vector<const Shape*> reaching;
    std::vector<const Shape*> others;
    for (const Shape* shape : shapes) {
      Bnd_Box box;
      BRepBndLib::Add(shape->occt(), box);
      box.Enlarge(detail::kUnusedReach);
      bool reaches = false;
      for (const Bnd_Box& place : exact.unused) {
        reaches = reaches || (!place.IsVoid() && !box.IsOut(place));
      }
      (reaches ? reaching : others).push_back(shape);
    }
    if (reaching.size() > 1 && reaching.size() < shapes.size()) {
      std::vector<const Shape*> next = others;
      std::vector<std::vector<std::size_t>> spots;
      for (std::vector<std::size_t>& spot : detail::box_groups(reaching, detail::kUnusedReach)) {
        if (spot.size() == 1) {
          next.push_back(reaching[spot.front()]);
        } else {
          spots.push_back(std::move(spot));
        }
      }
      // (The spots beside each other, mitcad#1278.)
      std::vector<ShapePtr> repaired(spots.size());
      detail::parallel_jobs(spots.size(), [&](std::size_t k) {
        std::vector<const Shape*> members;
        for (const std::size_t i : spots[k]) {
          members.push_back(reaching[i]);
        }
        repaired[k] = united(members, within, Start::probe, after);
      });
      std::vector<std::pair<const Shape*, std::vector<const Shape*>>> made_of;
      for (std::size_t k = 0; k < repaired.size(); ++k) {
        next.push_back(repaired[k].get());
        made_of.emplace_back(repaired[k].get(), shapes_at(reaching, spots[k]));
      }
      if (next.size() < shapes.size()) {
        return united_of(next, made_of, within, Start::exact, after);
      }
    }
  }
  // The union of two parts of the shapes, each part united on its own beside
  // the other (after an error one after the other, the first that fails the
  // last) and the two unions then together, exactly.
  const auto parts_together = [&](const std::vector<std::vector<const Shape*>>& parts, Start first) {
    std::vector<ShapePtr> halves(parts.size());
    const auto half = [&](std::size_t k) { halves[k] = united(parts[k], within, first, after); };
    if (after.on) {
      for (std::size_t k = 0; k < parts.size(); ++k) {
        half(k);
      }
    } else {
      detail::parallel_jobs(parts.size(), half);
    }
    return united_of({halves[0].get(), halves[1].get()},
                     {{halves[0].get(), parts[0]}, {halves[1].get(), parts[1]}}, within, Start::exact, after);
  };
  // (mitcad#2053) An exact union that misses shapes (a hub with 30 blades,
  // triangles, rods and a ring kept the hub and the six blades on it,
  // without a warning): the shapes it holds and the shapes it misses are
  // united each on their own, beside each other, each such union checked
  // and mended as this one, and the two unions then together, exactly.
  // Null where that does not apply: a union of two that misses one goes on
  // to the fuzzy values (below), and fails where none holds both.
  const auto split = [&](const Fused& candidate) -> ShapePtr {
    if (candidate.missing.empty() || candidate.missing.size() >= shapes.size() || shapes.size() <= 2 || after.on) {
      return nullptr;
    }
    std::vector<std::vector<const Shape*>> parts(2);
    std::size_t next_missing = 0;
    for (std::size_t i = 0; i < shapes.size(); ++i) {
      const bool missed = next_missing < candidate.missing.size() && candidate.missing[next_missing] == i;
      if (missed) {
        ++next_missing;
      }
      parts[missed ? 1 : 0].push_back(shapes[i]);
    }
    return parts_together(parts, Start::probe);
  };
  // (mitcad#6829) A union of more than two shapes that OCCT ends with an
  // error says nothing of where: it is made of the unions of its two halves,
  // one after the other, each halved again where it cannot be made exactly
  // either, down to the two shapes that OCCT cannot join, which alone then
  // go on to the other order and the fuzzy values below.
  // The halves are cut from the shapes in the order in which they meet,
  // from the first one on, so that a half's shapes meet each other where
  // they can (half a ring, not every other tile of it). Where a half fails,
  // so does the union, with the shapes of that half that could not be
  // joined: the union of all holds the same two.
  const auto divided = [&]() -> ShapePtr {
    std::vector<std::vector<std::size_t>> beside(shapes.size());
    for (const auto& [a, b] : detail::box_pairs(shapes, std::max(kTolerance, within))) {
      beside[a].push_back(b);
      beside[b].push_back(a);
    }
    std::vector<std::size_t> order;
    std::vector<char> reached(shapes.size(), 0);
    for (std::size_t i = 0; i < shapes.size(); ++i) {
      if (reached[i] != 0) {
        continue;
      }
      reached[i] = 1;
      order.push_back(i);
      for (std::size_t k = order.size() - 1; k < order.size(); ++k) {
        for (const std::size_t j : beside[order[k]]) {
          if (reached[j] == 0) {
            reached[j] = 1;
            order.push_back(j);
          }
        }
      }
    }
    const auto middle = order.begin() + static_cast<std::ptrdiff_t>((order.size() + 1) / 2);
    std::sort(order.begin(), middle);
    std::sort(middle, order.end());
    const std::vector<std::vector<const Shape*>> parts = {
        shapes_at(shapes, std::vector<std::size_t>(order.begin(), middle)),
        shapes_at(shapes, std::vector<std::size_t>(middle, order.end()))};
    trace_union("the union is made of its two halves, of %zu and %zu shapes", parts[0].size(), parts[1].size());
    return parts_together(parts, Start::exact);
  };
  // (mitcad#2053) A wrong union of shapes some of which lie wholly inside
  // others (detail::contained_inputs) is made again of the others,
  // exactly: their union is the union of all. A rod lying inside a body of
  // the same rod with thin fins, two of them touching at their tips (an
  // edge on four faces), gave OCCT's exact union nothing of either and of
  // all they touch, without a warning (a reported design's 24 of 31
  // bodies). Taken only where it holds every shape, those left out too.
  // Where it fails, that is why the union fails (mitcad#2170): it is the
  // union of all, and the mends below are tried on the union OCCT got
  // wrong. Without it, the union of the 24 bodies the exact union of a
  // reported design missed, five rods each lying wholly inside a finned
  // rod of the others, failed as empty and was reported so, though the
  // union of the 26 others was not empty but invalid.
  std::exception_ptr without_inside;
  if (wrong && shapes.size() > 1) {
    const std::vector<std::size_t> inside = detail::contained_inputs(shapes);
    trace_union("%zu of the shapes lie inside others", inside.size());
    if (!inside.empty() && inside.size() < shapes.size()) {
      std::vector<const Shape*> outside;
      std::size_t next_inside = 0;
      for (std::size_t i = 0; i < shapes.size(); ++i) {
        if (next_inside < inside.size() && inside[next_inside] == i) {
          ++next_inside;
        } else {
          outside.push_back(shapes[i]);
        }
      }
      try {
        ShapePtr result = united(outside, within, Start::exact, after);
        const std::vector<std::size_t> left = material.missing(result->occt(), std::max(kTolerance, within));
        if (left.empty()) {
          return result;
        }
        without_inside = std::make_exception_ptr(LostMaterial(kLostMaterial, shapes_at(shapes, left)));
      } catch (const Cancelled&) {
        throw;
      } catch (...) {
        throw_if_cancelled();
        without_inside = std::current_exception();
      }
    }
  }
  // (mitcad#5744) OCCT's union depends on the order of its shapes (the
  // first is its argument, the others its tools) where they meet only
  // within micrometres: two sections of a ring of 17 wrapped copies gave
  // one valid solid at 3e-4 mm with the larger first, and with the smaller
  // first nothing at 3e-4 mm and an invalid solid at 1e-3 mm. A union whose
  // exact result is empty is made with its shapes the larger first (by
  // volume; the order of equal ones kept), where that order is another; the
  // union is the same whatever the order, and so are its faces' names (each
  // shape's carried). (mitcad#6055) That is tried before the fuzzy values
  // of the given order, not after them all: the reported Join of the
  // smaller section with the larger made three fuzzy unions for nothing
  // first, and took twice the time of the Join the other way. Where it
  // fails, the fuzzy values of the given order follow.
  const auto larger_first = [&]() -> std::vector<const Shape*> {
    std::vector<double> volumes;
    for (const Shape* shape : shapes) {
      volumes.push_back(volume_of(shape->occt()));
    }
    std::vector<std::size_t> order(shapes.size());
    std::iota(order.begin(), order.end(), std::size_t{0});
    std::stable_sort(order.begin(), order.end(),
                     [&volumes](std::size_t a, std::size_t b) { return volumes[a] > volumes[b]; });
    return std::is_sorted(order.begin(), order.end()) ? std::vector<const Shape*>() : shapes_at(shapes, order);
  };
  // A union OCCT left pieces of unused that no fuzzy value mends stands as
  // it was when it is valid and holds the shapes' material, as before; one
  // that misses a shape is split as above (when OCCT also left pieces
  // unused, what it misses is known only now), else fails (mitcad#2053).
  std::exception_ptr larger_first_failed;
  const auto as_made = [&]() -> ShapePtr {
    if (!exact.plain && !lost_in(exact)) {
      if (const std::shared_ptr<Made> made = std::move(exact.made)) {
        trace_union("the exact union is completed as it was made");
        exact = completed(std::move(exact), *made, 0.0);
      } else {
        exact = fused(0.0, true);
      }
      if (ShapePtr mended = split(exact)) {
        return mended;
      }
    }
    if (lost_in(exact)) {
      trace_union("no union holds the shapes: the exact one is %s",
                  exact.failed  ? "not made"
                  : exact.empty ? "empty"
                                : "short of material, or of the section of shapes that overlap");
      if (exact.empty) {
        // Why the union with the larger shape first failed, where it was
        // tried (above).
        if (larger_first_failed) {
          std::rethrow_exception(larger_first_failed);
        }
        throw std::runtime_error(exact.failed ? kUnionFailed : "the union of the shapes gave an empty result");
      }
      if (exact.missing.empty() && !exact.apart.empty()) {
        throw NotJoined(kLeftApart, shapes_at(shapes, exact.apart));
      }
      // The shapes it misses (mitcad#4219); none known where only its
      // volume fell short.
      throw LostMaterial(kLostMaterial, shapes_at(shapes, exact.missing));
    }
    // (The merged one is checked once, mitcad#6112: found valid here, it is
    // not checked again.)
    const bool merged = takes_merged(exact);
    const detail::FaceNamer& taken = merged ? *exact.merged : *exact.plain;
    if (!merged) {
      try {
        if (exact.checked_kept) {
          detail::require_valid_where_changed(taken.result(), *exact.checked_kept, "the union");
        } else {
          detail::require_valid(taken.result(), "the union");
        }
      } catch (const std::runtime_error& failure) {
        if (!out_of_memory(failure.what())) {
          trace_refused(shapes, taken.result());
        }
        throw;
      }
    }
    trace_union("the exact union stands as made, its faces %s", merged ? "merged" : "not merged");
    return finished(exact, taken);
  };
  try {
    if (ShapePtr mended = split(exact)) {
      return mended;
    }
    // (mitcad#6829) After an error a union of more than two shapes has no
    // fuzzy values: it stands as made where it can (below), else it is made
    // of its halves.
    if (after.on && shapes.size() > 2) {
      if (!exact.failed) {
        try {
          return as_made();
        } catch (const Cancelled&) {
          throw;
        } catch (const std::exception& failure) {
          throw_if_cancelled();
          if (out_of_memory(failure.what())) {
            throw;
          }
          trace_union("the exact union does not stand as made: %.300s", failure.what());
        }
      }
      return divided();
    }
    if (exact.empty) {
      if (const std::vector<const Shape*> reordered = larger_first(); !reordered.empty()) {
        trace_union("the union is made again with its shapes the larger first");
        try {
          return united(reordered, within, start, after);
        } catch (const Cancelled&) {
          throw;
        } catch (const std::exception& failure) {
          throw_if_cancelled();
          trace_union("the union with its shapes the larger first failed: %.300s", failure.what());
          larger_first_failed = std::current_exception();
        } catch (...) {
          throw_if_cancelled();
          larger_first_failed = std::current_exception();
        }
        // (After an error that order has tried the fuzzy values, and they
        // are not tried again in this one, mitcad#6829.)
        if (after.on) {
          std::rethrow_exception(larger_first_failed);
        }
      }
    }
    const auto few_faces = [&shapes] {
      int faces = 0;
      for (const Shape* shape : shapes) {
        faces += shape->face_count();
      }
      return faces <= kRetriedFaces;
    };
    // (mitcad#397) Within the caller's tolerance: the smallest fuzzy value
    // that gives a sound union (faces that lie on each other only within an
    // importer's geometric tolerance); a wrong union tries fuzzy values from
    // kUnusedStart up to kUnusedReach also without one.
    if ((wrong || within > 0.0) && (!after.on || few_faces())) {
      const double lowest = wrong ? detail::kUnusedStart : kFuzzyStart;
      const double reach = std::max(within, wrong ? detail::kUnusedReach : kFuzzyStart);
      std::vector<double> steps;
      for (double decade = lowest; decade < reach; decade *= 10.0) {
        steps.push_back(decade);
        if (3.0 * decade < reach) {
          steps.push_back(3.0 * decade);
        }
      }
      steps.push_back(reach);
      // An exact union that is only invalid takes, as before, the first
      // valid one where no fuzzy value gives a sound one.
      ShapePtr valid;
      ShapeMap valid_kept;
      // (mitcad#5744) Where the exact union is empty, every fuzzy union is
      // made whole (its shapes looked for in it, its faces named and
      // merged), and one that is a single solid holding every shape and
      // their material and valid is taken though OCCT warned of pieces left
      // unused, as an exact union so warned stands as made (below): the
      // empty exact union has nothing to stand so. Two sections of a ring
      // of 17 wrapped copies, each copy overlapping the next by a wedge of
      // 7.6e-5 rad in which the halves of the pipe that crosses their seam
      // lie within micrometres of each other, gave no solid in the exact
      // union and at 1e-4 mm, one solid holding both at 3e-4 mm, warned of
      // acquired self-intersections and edges a face builder left unused
      // (as every exact union of the ring's copies that made the sections),
      // and the Join failed as empty.
      const bool whole_fuzzy = !wrong || exact.empty;
      // (mitcad#6112) Else a fuzzy union in which sub-shapes of one shape
      // came to meet is not taken, whatever else it holds. Two shapes that
      // meet where no other comes (detail::lone_seams) tell that of the
      // union of all by their intersection alone: where it acquires such a
      // meeting, so does the union of all at that fuzzy value, which is
      // then not made. The join of a ring's eleven wrapped tiles, each
      // overlapping the next by a wedge micrometres thin, made three
      // unions of all of 5 to 7 s for nothing before its exact one stood
      // as made. Asked only where the exact union acquired one, first the
      // two that told it at the fuzzy value before, then those at whose
      // seams it has most of its unused places.
      // (mitcad#7337) Before them the few faces at the places where the
      // exact union acquired one (detail::meeting_faces) are asked, of two
      // shapes and three too: every face that reaches such a place is among
      // them, so where parts of one shape meet there between these faces
      // alone, they do in the union of all. The joins of a ring's section
      // with one copy more, or of three copies, made three fuzzy unions of
      // all for nothing before the exact one stood, each as slow as the
      // exact one; the faces at one place are a few of the shapes'.
      std::vector<detail::MeetingFaces> places;
      if (!whole_fuzzy && exact.self_met) {
        places = detail::meeting_faces(shapes, exact.met, 10.0 * reach);
        const std::size_t found = places.size();
        if (places.size() > kPlacesAsked) {
          places.erase(places.begin() + static_cast<std::ptrdiff_t>(kPlacesAsked), places.end());
        }
        trace_union("%zu groups of faces asked for each fuzzy value, of %zu at the %zu places where parts of one "
                    "shape meet",
                    places.size(), found, exact.met.size());
      }
      std::vector<detail::LoneSeam> seams;
      if (!whole_fuzzy && exact.self_met && shapes.size() >= kSeamsFrom) {
        seams = detail::lone_seams(shapes, 10.0 * reach);
        std::vector<std::pair<std::size_t, detail::LoneSeam>> ranked;
        for (const detail::LoneSeam& seam : seams) {
          const auto wrong_places =
              std::count_if(exact.unused.begin(), exact.unused.end(), [&seam](const Bnd_Box& place) {
                return !place.IsVoid() && !seam.where.IsOut(place);
              });
          if (wrong_places > 0) {
            ranked.emplace_back(static_cast<std::size_t>(wrong_places), seam);
          }
        }
        std::stable_sort(ranked.begin(), ranked.end(),
                         [](const auto& a, const auto& b) { return a.first > b.first; });
        seams.clear();
        for (std::size_t k = 0; k < ranked.size() && k < kSeamsAsked; ++k) {
          seams.push_back(ranked[k].second);
        }
        trace_union("%zu pairs of the shapes asked for each fuzzy value, of %zu that meet alone at a wrong place",
                    seams.size(), ranked.size());
      }
      const auto told_wrong = [&](double step) {
        for (std::size_t k = 0; k < places.size(); ++k) {
          if (detail::acquires_self_intersection(places[k], step)) {
            trace_union("no union at fuzzy %.1e: parts of one shape meet in it, as %zu faces at one place alone tell",
                        step, places[k].faces);
            const auto at = places.begin() + static_cast<std::ptrdiff_t>(k);
            std::rotate(places.begin(), at, at + 1);
            return true;
          }
        }
        for (std::size_t k = 0; k < seams.size(); ++k) {
          const detail::LoneSeam seam = seams[k];
          if (detail::acquires_self_intersection(*shapes[seam.first], *shapes[seam.second], step)) {
            trace_union("no union at fuzzy %.1e: parts of one shape meet in it, as shapes %zu and %zu alone tell", step,
                        seam.first, seam.second);
            std::rotate(seams.begin(), seams.begin() + static_cast<std::ptrdiff_t>(k),
                        seams.begin() + static_cast<std::ptrdiff_t>(k) + 1);
            return true;
          }
        }
        return false;
      };
      for (const double step : steps) {
        try {
          if (told_wrong(step)) {
            continue;
          }
          const Fused fuzzy = fused(step, whole_fuzzy);
          if (const detail::FaceNamer* taken = sound(fuzzy)) {
            trace_union("the union at fuzzy %.1e is taken", step);
            return finished(fuzzy, *taken);
          }
          if (exact.empty) {
            if (const detail::FaceNamer* taken = sound(fuzzy, true)) {
              trace_union("the union at fuzzy %.1e is taken as made: one valid solid holding every shape and "
                          "their material, the exact union empty",
                          step);
              return finished(fuzzy, *taken);
            }
          }
          if (!wrong && !valid && fuzzy.merged && fuzzy.missing.empty()) {
            if (takes_merged(fuzzy)) {
              valid = named_shape(fuzzy, *fuzzy.merged);
              valid_kept = fuzzy.kept;
            } else if (valid_union(fuzzy, fuzzy.plain->result())) {
              valid = named_shape(fuzzy, *fuzzy.plain);
              valid_kept = fuzzy.kept;
            }
          }
        } catch (const Cancelled&) {
          throw;
        } catch (const std::exception& failure) {
          throw_if_cancelled();
          trace_union("the union at fuzzy %.1e failed: %.300s", step, failure.what());
        } catch (...) {
          throw_if_cancelled();
        }
      }
      if (valid) {
        trace_union("the first valid union of the fuzzy values is taken");
        return joined_near(valid, valid_kept);
      }
    }
    return as_made();
  } catch (const Cancelled&) {
    throw;
  } catch (...) {
    if (!without_inside) {
      throw;
    }
    throw_if_cancelled();
    std::rethrow_exception(without_inside);
  }
}

// (mitcad#6829) A union that fails names the shapes it was given where the
// failure names none itself: the innermost union that failed, whose shapes
// united_of then tells in the caller's.
ShapePtr united(const std::vector<const Shape*>& shapes, double within, Start start, AfterError after) {
  const std::size_t allocations = failed_allocations_in_thread();
  try {
    return united_shapes(shapes, within, start, after);
  } catch (const Cancelled&) {
    throw;
  } catch (const NotJoined&) {
    throw;
  } catch (const LostMaterial& failure) {
    if (!failure.lost().empty()) {
      throw;
    }
    throw NotJoined(failure.what(), shapes);
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const Standard_Failure& failure) {
    if (failed_allocations_in_thread() != allocations) {
      throw;
    }
    throw_if_cancelled();
    // (As util.hpp's run says it.)
    throw NotJoined(std::string("union: ") + failure.what(), shapes);
  } catch (const std::runtime_error& failure) {
    if (out_of_memory(failure.what())) {
      throw;
    }
    throw NotJoined(failure.what(), shapes);
  }
}

// unite() of the shapes as they are given.
ShapePtr unite_as_given(const std::vector<const Shape*>& shapes, double within) {
  if (shapes.empty()) {
    throw std::invalid_argument("there are no shapes to unite");
  }
  detail::require_finite("union tolerance", within);
  for (const Shape* shape : shapes) {
    detail::require_surfaces(shape->occt(), "union");
  }
  // The places among those given of the shapes a failure names.
  const auto places_of = [&shapes](const std::vector<const Shape*>& named) {
    std::vector<std::size_t> places;
    for (std::size_t i = 0; i < shapes.size(); ++i) {
      if (std::find(named.begin(), named.end(), shapes[i]) != named.end()) {
        places.push_back(i);
      }
    }
    return places;
  };
  return detail::run("union", [&] {
    try {
      std::atomic<int> after_error{kUnionsAfterError};
      ShapePtr result = united(shapes, within, Start::probe, AfterError{&after_error, false});
      if (dumping_every_union()) {
        dump_union(shapes, result.get());
      }
      return result;
    } catch (const Cancelled&) {
      throw;
    } catch (const LostMaterial& failure) {
      dump_union(shapes);
      // The shapes it lost by their places among those given (mitcad#4219):
      // in the error's detail and as points inside them.
      throw std::runtime_error(detail::lost_inputs_error(shapes, places_of(failure.lost()), failure.what()));
    } catch (const NotJoined& failure) {
      dump_union(shapes);
      // Those it could not join, the same way (mitcad#6829).
      throw std::runtime_error(detail::unjoined_inputs_error(shapes, places_of(failure.shapes()), failure.what()));
    } catch (const std::exception&) {
      dump_union(shapes);
      throw;
    }
  });
}

// unite() of the shapes where they lie.
ShapePtr unite_where_they_lie(const std::vector<const Shape*>& shapes, double within) {
  // (mitcad#7156) A pattern's copies of a ball and the rods on it, turned
  // about an axis through the ball's centre: the balls lie on each other,
  // each closed along another line. They are united with the coincident
  // spheres on one parametrization (detail::coincident_spheres_on_one_axis),
  // the same solids; where that union fails, as they are given.
  const std::vector<ShapePtr> turned =
      detail::run("union", [&] { return detail::coincident_spheres_on_one_axis(shapes); });
  if (turned.empty()) {
    return unite_as_given(shapes, within);
  }
  std::vector<const Shape*> used = shapes;
  for (std::size_t i = 0; i < shapes.size(); ++i) {
    if (turned[i]) {
      used[i] = turned[i].get();
    }
  }
  trace_union("coincident spheres of the shapes are put on one axis");
  const std::size_t allocations = failed_allocations_in_thread();
  try {
    return unite_as_given(used, within);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception& failure) {
    throw_if_cancelled();
    if (failed_allocations_in_thread() != allocations) {
      throw;
    }
    trace_union("the union with the spheres on one axis failed: %.300s", failure.what());
  }
  return unite_as_given(shapes, within);
}

} // namespace

ShapePtr unite(const std::vector<const Shape*>& shapes, double within) {
  // (mitcad#8033) A union that fails far from the origin is made of the same
  // shapes at the origin and moved back (near_origin.hpp); the first failure
  // stands where they lie near it or the union fails there too.
  const std::size_t allocations = failed_allocations_in_thread();
  try {
    return unite_where_they_lie(shapes, within);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::logic_error&) {
    throw; // (what was asked for is wrong, wherever it lies)
  } catch (const std::exception& refused) {
    throw_if_cancelled();
    if (failed_allocations_in_thread() != allocations) {
      throw;
    }
    try {
      if (const std::optional<detail::AtOrigin> moved = detail::at_the_origin(shapes, *shapes.front())) {
        trace_union("the union is made again at the origin: %.300s", refused.what());
        std::vector<const Shape*> there;
        for (const ShapePtr& shape : moved->shapes) {
          there.push_back(shape.get());
        }
        return detail::put_back(*unite_where_they_lie(there, within), *moved);
      }
    } catch (const Cancelled&) {
      throw;
    } catch (const std::exception& failure) {
      throw_if_cancelled();
      if (failed_allocations_in_thread() != allocations) {
        throw;
      }
      trace_union("the union at the origin failed too: %.300s", failure.what());
    }
    throw;
  }
}

FaceTool face_tool(const Shape& body, const std::vector<std::string>& names) {
  if (names.empty()) {
    throw std::invalid_argument("no faces selected");
  }
  detail::require_surfaces(body.occt(), "faces");
  return detail::run("faces", [&] {
    std::vector<int> indices;
    for (const std::string& name : names) {
      const std::vector<int> found = body.find_faces(name);
      if (found.empty()) {
        throw std::invalid_argument(no_face_error(name));
      }
      for (int face : found) {
        if (std::find(indices.begin(), indices.end(), face) == indices.end()) {
          indices.push_back(face);
        }
      }
    }
    // A copy of the faces as the body orients them (outward from its
    // material), so that the caps do not add to the body's edges.
    BRep_Builder builder;
    TopoDS_Compound selection;
    builder.MakeCompound(selection);
    for (int face : indices) {
      builder.Add(selection, body.face(face));
    }
    BRepBuilderAPI_Copy copier(selection);
    std::vector<TopoDS_Face> faces;
    for (TopoDS_Iterator it(copier.Shape()); it.More(); it.Next()) {
      faces.push_back(TopoDS::Face(it.Value()));
    }
    if (faces.size() != indices.size()) {
      throw std::runtime_error("the faces could not be copied");
    }
    // The body's edge of each copied edge (both forward: a copy runs as its
    // original), its faces at each edge and the faces selected, for caps on
    // the body's own surface (mitcad#3002).
    EdgeMap original_of;
    ShapeSet selected;
    for (std::size_t k = 0; k < faces.size(); ++k) {
      const TopoDS_Face original = body.face(indices[k]);
      selected.Add(original);
      TopExp_Explorer from(original, TopAbs_EDGE);
      TopExp_Explorer to(faces[k], TopAbs_EDGE);
      for (; from.More() && to.More(); from.Next(), to.Next()) {
        if (from.Current().Orientation() == to.Current().Orientation()) {
          original_of.Bind(to.Current().Oriented(TopAbs_FORWARD), from.Current().Oriented(TopAbs_FORWARD));
        }
      }
    }
    AncestorMap body_owners;
    TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, body_owners);
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    for (const TopoDS_Face& face : faces) {
      builder.Add(shell, face);
    }

    // The openings: edges on one face only (a seam is on its face twice).
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>
        owners;
    TopExp::MapShapesAndUniqueAncestors(shell, TopAbs_EDGE, TopAbs_FACE, owners);
    Handle(NCollection_HSequence<TopoDS_Shape>) open_edges = new NCollection_HSequence<TopoDS_Shape>;
    for (int i = 1; i <= owners.Extent(); ++i) {
      const TopoDS_Edge& edge = TopoDS::Edge(owners.FindKey(i));
      const NCollection_List<TopoDS_Shape>& at = owners(i);
      if (at.Extent() == 1 && !BRep_Tool::Degenerated(edge) &&
          !BRep_Tool::IsClosed(edge, TopoDS::Face(at.First()))) {
        open_edges->Append(edge);
      }
    }
    std::vector<TopoDS_Face> caps;
    // Whether an opening over two faces of the body is closed by caps on
    // both (caps_on_two, mitcad#4476).
    bool on_two = false;
    if (!open_edges->IsEmpty()) {
      const Handle(NCollection_HSequence<TopoDS_Shape>) wires =
          ShapeAnalysis_FreeBounds::ConnectEdgesToWires(open_edges, kTolerance, true);
      for (int i = 1; i <= wires->Length(); ++i) {
        const TopoDS_Wire wire = TopoDS::Wire(wires->Value(i));
        if (!BRep_Tool::IsClosed(wire)) {
          throw std::invalid_argument("the openings of the faces are not closed");
        }
        BRepBuilderAPI_MakeFace maker(wire, true);
        if (maker.IsDone()) {
          caps.push_back(maker.Face());
          continue;
        }
        // Not planar: the body's surface beside the opening closes it
        // (mitcad#3002), as the body was before the faces were cut into it.
        std::optional<TopoDS_Face> cap = cap_on_body(wire, original_of, body_owners, selected);
        if (cap) {
          caps.push_back(*cap);
          continue;
        }
        // Over two faces of the body: caps on both, meeting along the curve
        // between them (mitcad#4476; their removal needs neighbours whose
        // extensions cross, and tangent ones do not).
        trace_removal(body, indices);
        std::optional<std::vector<TopoDS_Face>> two =
            caps_on_two(wire, original_of, body_owners, selected, body);
        if (!two) {
          // Over more faces of the body: they close it, extended.
          return tool_by_removal(body, indices);
        }
        caps.insert(caps.end(), two->begin(), two->end());
        on_two = true;
      }
      caps = nest(std::move(caps));
    }
    // Each cap uses its edges the other way round from the face next to it
    // (the first of its edges that a face has: the edge between two caps on
    // the body's faces has none).
    for (TopoDS_Face& cap : caps) {
      for (TopExp_Explorer edge(cap, TopAbs_EDGE); edge.More(); edge.Next()) {
        if (!owners.Contains(edge.Current())) {
          continue;
        }
        const TopoDS_Shape& neighbour = owners.FindFromKey(edge.Current()).First();
        if (orientation_in(cap, edge.Current()) == orientation_in(neighbour, edge.Current())) {
          cap.Reverse();
        }
        break;
      }
      builder.Add(shell, cap);
    }

    // The faces and caps in groups that share edges, a solid of each: faces
    // of separate cut-outs or bosses (mitcad#719) are not one shell.
    std::vector<TopoDS_Shape> members;
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> index_of;
    for (TopoDS_Iterator it(shell); it.More(); it.Next()) {
      members.push_back(it.Value());
      index_of.Add(it.Value());
    }
    std::vector<int> root(members.size());
    std::iota(root.begin(), root.end(), 0);
    const auto find = [&root](int k) {
      while (root[k] != k) {
        root[k] = root[root[k]];
        k = root[k];
      }
      return k;
    };
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>
        edge_faces;
    TopExp::MapShapesAndUniqueAncestors(shell, TopAbs_EDGE, TopAbs_FACE, edge_faces);
    for (int i = 1; i <= edge_faces.Extent(); ++i) {
      const NCollection_List<TopoDS_Shape>& at = edge_faces(i);
      const int first = find(index_of.FindIndex(at.First()) - 1);
      for (NCollection_List<TopoDS_Shape>::Iterator it(at); it.More(); it.Next()) {
        const int other = find(index_of.FindIndex(it.Value()) - 1);
        root[other] = first;
      }
    }
    std::vector<std::vector<std::size_t>> groups;
    std::vector<int> group_of(members.size(), -1);
    for (std::size_t k = 0; k < members.size(); ++k) {
      const int r = find(static_cast<int>(k));
      if (group_of[r] < 0) {
        group_of[r] = static_cast<int>(groups.size());
        groups.emplace_back();
      }
      groups[group_of[r]].push_back(k);
    }
    FaceTool result;
    TopoDS_Compound solids;
    builder.MakeCompound(solids);
    TopoDS_Shape tool;
    for (std::size_t g = 0; g < groups.size(); ++g) {
      TopoDS_Shell part;
      builder.MakeShell(part);
      for (std::size_t k : groups[g]) {
        builder.Add(part, members[k]);
      }
      TopoDS_Solid solid;
      builder.MakeSolid(solid);
      builder.Add(solid, part);
      GProp_GProps props;
      BRepGProp::VolumeProperties(solid, props);
      // The faces point away from the body's material: outward of a boss,
      // into a pocket.
      const bool material = props.Mass() > 0.0;
      if (g == 0) {
        result.material = material;
      } else if (material != result.material) {
        throw std::invalid_argument("the faces make both bosses and pockets");
      }
      if (!material) {
        builder.MakeSolid(solid);
        builder.Add(solid, part.Reversed());
      }
      if (on_two && !detail::is_valid(solid)) {
        trace_face_tool("the solid with caps on two faces is not valid");
        return tool_by_removal(body, indices);
      }
      detail::require_valid(solid, "the solid of the faces");
      builder.Add(solids, solid);
      tool = solid;
    }
    if (groups.size() > 1) {
      tool = solids;
    }
    detail::FaceNamer namer(tool);
    for (std::size_t k = 0; k < faces.size(); ++k) {
      for (const std::string& name : body.face_names(indices[k])) {
        namer.add(faces[k], name);
      }
    }
    namer.finish();
    result.tool = namer.shape();
    return result;
  });
}

} // namespace mitcad::geometry
