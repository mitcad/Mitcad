// SPDX-License-Identifier: MIT
#include "util.hpp"

#include <algorithm>
#include <array>
#include <atomic>
#include <cctype>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <exception>
#include <limits>
#include <map>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Edge.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Solid.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <TopExp_Explorer.hxx>
#include <BRepGProp.hxx>
#include <BRepLib_CheckCurveOnSurface.hxx>
#include <BRep_Builder.hxx>
#include <BRep_CurveRepresentation.hxx>
#include <BRep_TEdge.hxx>
#include <BRep_TVertex.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <OSD_Parallel.hxx>
#include <Precision.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopExp.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_TShape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

// OSD_Parallel.hxx brings in windows.h on Windows, whose empty near and far
// macros would remove those names.
#ifdef near
#undef near
#endif
#ifdef far
#undef far
#endif

#include "content_cache.hpp"
#include "mitcad/analysis/common.hpp"

namespace mitcad::geometry::detail {
namespace {

long long rounded(double value) { return std::llround(value * 1.0e6); }

} // namespace

void require_positive(const char* what, double value) {
  if (!(value > 0.0) || !std::isfinite(value)) {
    throw std::invalid_argument(std::string(what) + " must be greater than zero");
  }
}

void require_finite(const char* what, double value) {
  if (!std::isfinite(value)) {
    throw std::invalid_argument(std::string(what) + " must be a finite number");
  }
}

bool has_mesh_faces(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    if (BRep_Tool::Surface(TopoDS::Face(it.Current()), location).IsNull()) {
      return true;
    }
  }
  return false;
}

void require_surfaces(const TopoDS_Shape& shape, const char* operation) {
  if (has_mesh_faces(shape)) {
    throw std::invalid_argument(std::string(operation) +
                                ": a mesh body (faces without surfaces) cannot be used; the operation "
                                "works on solid and surface bodies");
  }
}

std::optional<double> curve_on_surface_gap(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  BRepLib_CheckCurveOnSurface check(edge, face);
  check.Perform();
  if (!check.IsDone() || !std::isfinite(check.MaxDistance())) {
    return std::nullopt;
  }
  // The check's optimiser can stop at a local maximum: on a filled face
  // whose surface was approximated again (port patch 4214) it reported
  // 9.2e-5 where points evenly along the edge lie up to 1.86e-4 apart
  // (geometry.surface_modelling's G1 loops, Windows). The larger of it and
  // an even sampling of both curves at the same parameters.
  double gap = check.MaxDistance();
  const BRepAdaptor_Curve along(edge);
  const BRepAdaptor_Curve on_face(edge, face);
  const double first = along.FirstParameter();
  const double last = along.LastParameter();
  constexpr int kSamples = 256;
  for (int i = 0; i <= kSamples; ++i) {
    const double t = first + (last - first) * static_cast<double>(i) / kSamples;
    const double d = on_face.Value(t).Distance(along.Value(t));
    if (!std::isfinite(d)) {
      return std::nullopt;
    }
    gap = std::max(gap, d);
  }
  return gap;
}

namespace {

// What shape_key and the orders measure of a shape.
using Measure = PieceMeasure;

using Clock = std::chrono::steady_clock;

double seconds_since(Clock::time_point start) {
  return std::chrono::duration<double>(Clock::now() - start).count();
}

// The measure of a shape; the times of its parts are added to `work`.
Measure measured(const TopoDS_Shape& shape, PieceWork& work) {
  const Clock::time_point start = Clock::now();
  GProp_GProps props;
  switch (shape.ShapeType()) {
  case TopAbs_SOLID:
  case TopAbs_COMPSOLID:
  case TopAbs_COMPOUND:
    BRepGProp::VolumeProperties(shape, props);
    break;
  case TopAbs_FACE:
  case TopAbs_SHELL:
    BRepGProp::SurfaceProperties(shape, props);
    break;
  case TopAbs_EDGE:
  case TopAbs_WIRE:
    BRepGProp::LinearProperties(shape, props);
    break;
  default:
    break;
  }
  Measure m;
  if (shape.ShapeType() == TopAbs_VERTEX) {
    m.centre = BRep_Tool::Pnt(TopoDS::Vertex(shape));
  } else {
    m.centre = props.CentreOfMass();
    m.size = props.Mass();
  }
  work.integrals += seconds_since(start);
  const Clock::time_point boxed = Clock::now();
  Bnd_Box box;
  BRepBndLib::Add(shape, box);
  if (!box.IsVoid()) {
    box.Get(m.xmin, m.ymin, m.zmin, m.xmax, m.ymax, m.zmax);
  }
  work.boxes += seconds_since(boxed);
  return m;
}

// The measure of a shape; a face's kept by its bytes (mitcad#1801): the
// pieces of a modelled thread's faces are ordered by their measures after
// every dressup and boolean, and each works on a copy of its input, so the
// same faces come again as new shapes. A face's surface integral takes
// longer than writing it. (By the bytes of the face alone, mitcad#7386:
// with its neighbours' surfaces a face of a union of wrapped copies took
// about a megabyte, so that some 250 filled the cache, and a new neighbour
// made the face a new one.)
Measure measure(const TopoDS_Shape& shape, PieceWork& work) {
  ++work.pieces;
  if (shape.ShapeType() != TopAbs_FACE) {
    return measured(shape, work);
  }
  static ContentCache<Measure> kept(20000, std::size_t(256) << 20);
  const Clock::time_point start = Clock::now();
  std::string key = face_bytes(TopoDS::Face(shape));
  Measure m;
  const bool found = !key.empty() && kept.find(key, m);
  work.bytes += seconds_since(start);
  if (found) {
    ++work.kept;
    return m;
  }
  m = measured(shape, work);
  kept.keep(std::move(key), m);
  return m;
}

Measure measure(const TopoDS_Shape& shape) {
  PieceWork work;
  return measure(shape, work);
}

ShapeKey key_of(const Measure& m) {
  return {rounded(m.centre.X()), rounded(m.centre.Y()), rounded(m.centre.Z()),
          rounded(m.xmin),       rounded(m.ymin),       rounded(m.zmin)};
}

// A piece, edge or vertex as piece_order, edge_order and vertex_order
// order it: its N components in their order, its earlier sort key (the
// rounded components shape_key or edge_key gives), and its position among
// the ones ordered.
template <std::size_t N>
struct PlaceKey {
  std::array<double, N> place{};
  ShapeKey legacy{};
  std::size_t position = 0;
};

// A component to compare: a value that is no number (a centre of nothing)
// compares as 0, so that the order stays a strict one.
double comparable(double value) { return std::isfinite(value) ? value : 0.0; }

// Orders `keys` from `first` to `last` by their places' components from
// `component` on, as piece_order describes.
template <std::size_t N>
void order_places(std::vector<PlaceKey<N>>& keys, std::size_t first, std::size_t last, std::size_t component) {
  if (last - first < 2) {
    return;
  }
  const auto begin = keys.begin() + static_cast<std::ptrdiff_t>(first);
  const auto end = keys.begin() + static_cast<std::ptrdiff_t>(last);
  if (component == N) {
    std::sort(begin, end, [](const PlaceKey<N>& a, const PlaceKey<N>& b) {
      return a.legacy != b.legacy ? a.legacy < b.legacy : a.position < b.position;
    });
    return;
  }
  std::sort(begin, end, [component](const PlaceKey<N>& a, const PlaceKey<N>& b) {
    return a.place[component] < b.place[component];
  });
  std::size_t run = first;
  for (std::size_t k = first + 1; k <= last; ++k) {
    if (k == last || keys[k].place[component] - keys[k - 1].place[component] > kPieceTie) {
      order_places(keys, run, k, component + 1);
      run = k;
    }
  }
}

// The positions of `keys` in their order (order_places from the first
// component).
template <std::size_t N>
std::vector<std::size_t> place_order(std::vector<PlaceKey<N>>& keys) {
  order_places(keys, 0, keys.size(), 0);
  std::vector<std::size_t> order;
  order.reserve(keys.size());
  for (const PlaceKey<N>& key : keys) {
    order.push_back(key.position);
  }
  return order;
}

// The point in the middle of an edge (by parameter); none for a
// degenerated edge, which edge_key places by shape_key instead.
std::optional<gp_Pnt> middle_of(const TopoDS_Edge& edge) {
  if (BRep_Tool::Degenerated(edge)) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve curve(edge);
  return curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
}

// edge_key of an edge whose middle is `middle` and whose measure is `m`.
ShapeKey edge_key_of(const std::optional<gp_Pnt>& middle, const Measure& m) {
  const ShapeKey whole = key_of(m);
  if (!middle) {
    return whole;
  }
  return {rounded(middle->X()), rounded(middle->Y()), rounded(middle->Z()),
          whole[0],             whole[1],             whole[2]};
}

} // namespace

ShapeKey shape_key(const TopoDS_Shape& shape) { return key_of(measure(shape)); }

ShapePlace shape_place(const TopoDS_Shape& shape) {
  // (Measured, not looked up by its bytes: a face kept there has the same
  // bytes, so the same measure, and writing a copy of a face of thousands
  // of new pieces costs more than the lookup saves.)
  PieceWork work;
  const Measure m = measured(shape, work);
  return {m.centre, m.size, key_of(m)};
}

std::vector<PieceMeasure> piece_measures(const std::vector<TopoDS_Shape>& pieces, PieceWork* work) {
  std::vector<PieceMeasure> measures(pieces.size());
  std::vector<PieceWork> works(pieces.size());
  std::vector<std::exception_ptr> errors(pieces.size());
  // (Fewer take less time than waking the threads, where their faces are
  // planes and cylinders.)
  constexpr std::size_t kThreaded = 8;
  OSD_Parallel::For(
      0, static_cast<int>(pieces.size()),
      [&](int i) {
        const auto k = static_cast<std::size_t>(i);
        try {
          OCC_CATCH_SIGNALS
          measures[k] = measure(pieces[k], works[k]);
        } catch (...) {
          errors[k] = std::current_exception();
        }
      },
      pieces.size() < kThreaded);
  for (const std::exception_ptr& error : errors) {
    if (error) {
      std::rethrow_exception(error);
    }
  }
  if (work != nullptr) {
    for (const PieceWork& one : works) {
      work->pieces += one.pieces;
      work->kept += one.kept;
      work->bytes += one.bytes;
      work->integrals += one.integrals;
      work->boxes += one.boxes;
    }
  }
  return measures;
}

std::vector<std::size_t> piece_order(const std::vector<TopoDS_Shape>& pieces) {
  return piece_order(piece_measures(pieces));
}

std::vector<std::size_t> piece_order(const std::vector<PieceMeasure>& measures) {
  std::vector<PlaceKey<10>> keys(measures.size());
  for (std::size_t i = 0; i < measures.size(); ++i) {
    const Measure& m = measures[i];
    keys[i].place = {comparable(m.centre.X()), comparable(m.centre.Y()), comparable(m.centre.Z()),
                     comparable(m.xmin),       comparable(m.ymin),       comparable(m.zmin),
                     comparable(m.size),       comparable(m.xmax),       comparable(m.ymax),
                     comparable(m.zmax)};
    keys[i].legacy = key_of(m);
    keys[i].position = i;
  }
  return place_order(keys);
}

std::vector<std::size_t> edge_order(const std::vector<TopoDS_Shape>& edges) {
  std::vector<PlaceKey<13>> keys(edges.size());
  for (std::size_t i = 0; i < edges.size(); ++i) {
    const Measure m = measure(edges[i]);
    const std::optional<gp_Pnt> middle = middle_of(TopoDS::Edge(edges[i]));
    // The first six components are the ones edge_key rounds: the middle
    // and the centre of mass, or for a degenerated edge the centre and the
    // lower corner of its box.
    const gp_Pnt first = middle ? *middle : m.centre;
    const gp_Pnt second = middle ? m.centre : gp_Pnt(m.xmin, m.ymin, m.zmin);
    keys[i].place = {comparable(first.X()),  comparable(first.Y()),  comparable(first.Z()),
                     comparable(second.X()), comparable(second.Y()), comparable(second.Z()),
                     comparable(m.size),     comparable(m.xmin),     comparable(m.ymin),
                     comparable(m.zmin),     comparable(m.xmax),     comparable(m.ymax),
                     comparable(m.zmax)};
    keys[i].legacy = edge_key_of(middle, m);
    keys[i].position = i;
  }
  return place_order(keys);
}

std::vector<std::size_t> vertex_order(const std::vector<TopoDS_Shape>& vertices) {
  std::vector<PlaceKey<6>> keys(vertices.size());
  for (std::size_t i = 0; i < vertices.size(); ++i) {
    const Measure m = measure(vertices[i]);
    keys[i].place = {comparable(m.centre.X()), comparable(m.centre.Y()), comparable(m.centre.Z()),
                     comparable(m.xmin),       comparable(m.ymin),       comparable(m.zmin)};
    keys[i].legacy = key_of(m);
    keys[i].position = i;
  }
  return place_order(keys);
}

ShapeKey edge_key(const TopoDS_Shape& edge) {
  return edge_key_of(middle_of(TopoDS::Edge(edge)), measure(edge));
}

namespace {

std::string status_name(BRepCheck_Status status) {
  std::ostringstream text;
  BRepCheck::Print(status, text);
  std::string name = text.str();
  while (!name.empty() && std::isspace(static_cast<unsigned char>(name.back()))) {
    name.pop_back();
  }
  return name;
}

// What made the checker call `face` unorientable (mitcad#1504): the first
// problem of one of its edges or wires in the face (an edge's curve off the
// face's surface, a wire not closed in the face's parameters), which the
// statuses of the face itself do not tell; detail::CheckFinding's cause,
// "; its <kind>: BRepCheck_..." in its text.
void unorientable_cause(const BRepCheck_Analyzer& analyzer, const TopoDS_Shape& face, CheckFinding& finding) {
  static const std::pair<TopAbs_ShapeEnum, const char*> kinds[] = {
      {TopAbs_EDGE, "edge"}, {TopAbs_WIRE, "wire"}, {TopAbs_VERTEX, "vertex"}};
  for (const auto& [type, kind] : kinds) {
    for (TopExp_Explorer it(face, type); it.More(); it.Next()) {
      const occ::handle<BRepCheck_Result>& result = analyzer.Result(it.Current());
      if (result.IsNull() || !result->IsStatusOnShape(face)) {
        continue;
      }
      for (const BRepCheck_Status status : result->StatusOnShape(face)) {
        if (status != BRepCheck_NoError) {
          finding.cause_shape = it.Current();
          finding.cause = status;
          finding.cause_kind = kind;
          return;
        }
      }
    }
  }
}

// The word for a shape's type in a finding's text and kind.
const char* kind_name(TopAbs_ShapeEnum type) {
  switch (type) {
  case TopAbs_VERTEX:
    return "vertex";
  case TopAbs_EDGE:
    return "edge";
  case TopAbs_WIRE:
    return "wire";
  case TopAbs_FACE:
    return "face";
  case TopAbs_SHELL:
    return "shell";
  case TopAbs_SOLID:
    return "solid";
  default:
    return "shape";
  }
}

// The first problem the analyzer found: of a sub-shape itself, or of one in
// the context of another; its text " (<kind>: BRepCheck_...)" for details.
std::optional<CheckFinding> first_finding(const BRepCheck_Analyzer& analyzer, const TopoDS_Shape& shape) {
  static const std::pair<TopAbs_ShapeEnum, const char*> kinds[] = {
      {TopAbs_VERTEX, "vertex"}, {TopAbs_EDGE, "edge"},   {TopAbs_WIRE, "wire"},
      {TopAbs_FACE, "face"},     {TopAbs_SHELL, "shell"}, {TopAbs_SOLID, "solid"}};
  for (const auto& [type, kind] : kinds) {
    for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
      const occ::handle<BRepCheck_Result>& result = analyzer.Result(it.Current());
      if (result.IsNull()) {
        continue;
      }
      for (const BRepCheck_Status status : result->Status()) {
        if (status != BRepCheck_NoError) {
          CheckFinding finding;
          finding.shape = it.Current();
          finding.status = status;
          finding.kind = kind;
          if (status == BRepCheck_UnorientableShape && type == TopAbs_FACE) {
            unorientable_cause(analyzer, it.Current(), finding);
          }
          finding.text = std::string(" (") + kind + ": " + status_name(status) +
                         (finding.cause != BRepCheck_NoError
                              ? std::string("; its ") + finding.cause_kind + ": " + status_name(finding.cause)
                              : std::string()) +
                         ")";
          return finding;
        }
      }
      // Sub-shapes checked in this one's context (wires of a face).
      for (const auto& [sub_type, sub_kind] : kinds) {
        for (TopExp_Explorer sub(it.Current(), sub_type); sub.More(); sub.Next()) {
          if (!result->IsStatusOnShape(sub.Current())) {
            continue;
          }
          for (const BRepCheck_Status status : result->StatusOnShape(sub.Current())) {
            if (status != BRepCheck_NoError) {
              CheckFinding finding;
              finding.shape = sub.Current();
              finding.status = status;
              finding.kind = sub_kind;
              finding.context = it.Current();
              finding.context_kind = kind;
              finding.text = std::string(" (") + sub_kind + " of a " + kind + ": " + status_name(status) + ")";
              return finding;
            }
          }
        }
      }
    }
  }
  // (mitcad#3157) A status the checker keeps only in the context of a
  // shape that holds this one: a shell turned the wrong way in its solid, a
  // face in its shell, an edge's curve off one of its faces. A cut whose
  // result held only such a finding was refused with no words at all.
  for (const auto& [type, kind] : kinds) {
    for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
      const occ::handle<BRepCheck_Result>& result = analyzer.Result(it.Current());
      if (result.IsNull()) {
        continue;
      }
      for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
        const TopoDS_Shape& holder = result->ContextualShape();
        if (holder.IsSame(it.Current())) {
          continue;
        }
        for (const BRepCheck_Status status : result->StatusOnShape()) {
          if (status != BRepCheck_NoError) {
            CheckFinding finding;
            finding.shape = it.Current();
            finding.status = status;
            finding.kind = kind;
            finding.context = holder;
            finding.context_kind = kind_name(holder.ShapeType());
            finding.text = std::string(" (") + kind + " in its " + finding.context_kind + ": " +
                           status_name(status) + ")";
            return finding;
          }
        }
      }
    }
  }
  return std::nullopt;
}

// require_valid's check, its refusal in `explain`'s words where one is
// given.
void require_valid_explained(const TopoDS_Shape& shape, const char* operation, const ExplainInvalid* explain) {
  throw_if_cancelled();
  const std::size_t failed = failed_allocations_in_thread();
  const BRepCheck_Analyzer analyzer(shape, true, true);
  throw_if_allocation_failed(failed);
  if (!analyzer.IsValid()) {
    // The checker's findings (BRepCheck_… names) go to the detail and the
    // log only; a person reads the words (mitcad#1851).
    std::optional<CheckFinding> finding = first_finding(analyzer, shape);
    if (!finding) {
      finding = CheckFinding();
    }
    throw std::runtime_error(invalid_error(operation, *finding, explain != nullptr ? *explain : ExplainInvalid()));
  }
}

} // namespace

TopoDS_Shape CheckFinding::face() const {
  if (!shape.IsNull() && shape.ShapeType() == TopAbs_FACE) {
    return shape;
  }
  if (!context.IsNull() && context.ShapeType() == TopAbs_FACE) {
    return context;
  }
  return TopoDS_Shape();
}

std::optional<CheckFinding> check_finding(const TopoDS_Shape& shape) {
  throw_if_cancelled();
  const std::size_t failed = failed_allocations_in_thread();
  const BRepCheck_Analyzer analyzer(shape, true, true);
  throw_if_allocation_failed(failed);
  if (analyzer.IsValid()) {
    return std::nullopt;
  }
  std::optional<CheckFinding> finding = first_finding(analyzer, shape);
  return finding ? finding : std::optional<CheckFinding>(CheckFinding());
}

std::string invalid_error(const char* operation, const CheckFinding& finding, const ExplainInvalid& explain) {
  const std::string invalid = std::string(operation) + " produced an invalid shape";
  InvalidCause cause;
  if (explain) {
    try {
      OCC_CATCH_SIGNALS
      cause = explain(finding);
    } catch (const Standard_Failure&) {
      cause = InvalidCause();
    }
  }
  const std::string said = cause.words.empty() ? invalid : invalid + ": " + cause.words;
  std::string detail = said + finding.text;
  if (!cause.detail.empty()) {
    detail += "; " + cause.detail;
  }
  return placed_error(said, detail, cause.places);
}

// (The checker catches an allocation that fails and calls the sub-shape
// invalid, mitcad#132: that is no answer. It runs on OCCT's thread pool,
// whose jobs count their failed allocations as the launching thread's:
// on a large body the check took as long as the operation, mitcad#181.)
bool is_valid(const TopoDS_Shape& shape) {
  throw_if_cancelled();
  const std::size_t failed = failed_allocations_in_thread();
  const bool valid = BRepCheck_Analyzer(shape, true, true).IsValid();
  throw_if_allocation_failed(failed);
  return valid;
}

void require_valid(const TopoDS_Shape& shape, const char* operation) {
  require_valid_explained(shape, operation, nullptr);
}

namespace {

// The faces is_valid_where_changed gives the checker (in a compound), or
// none where the whole shape is to be checked, with the reason: the
// targets were not all found valid (`kept` is empty), the result is not
// solids of shells, a face is not forward or reversed or is there twice,
// an edge of a shell does not have exactly one forward and one reversed
// use in it (a seam: both in its face), a shell is not connected, or more
// than half of the faces changed. In any of those cases the checker on the
// whole shape decides, so what it would say is never guessed. Solids of
// several shells (a body with a void) are listed: the checker sees how
// their shells lie in each other (BRepCheck_Solid) besides the faces.
struct LocalCheck {
  std::optional<TopoDS_Compound> faces;
  const char* whole = nullptr;
  std::vector<TopoDS_Shape> solids;
  // (mitcad#5491) `faces` in two: the faces the result does not share with
  // the inputs, checked in full, and those it shares that meet them at a
  // vertex, checked all but whether their outlines cross (local_finding).
  TopoDS_Compound changed;
  TopoDS_Compound near;
  std::size_t near_count = 0;
};

LocalCheck whole_check(const char* reason) {
  LocalCheck check;
  check.whole = reason;
  return check;
}

LocalCheck faces_to_check(const TopoDS_Shape& result, const ShapeMap& kept) {
  if (kept.IsEmpty()) {
    return whole_check("unchecked-target");
  }
  // The shells, as the solids hold them.
  std::vector<TopoDS_Shape> shells;
  std::vector<TopoDS_Shape> several;
  const auto add_solid = [&](const TopoDS_Shape& solid) {
    int count = 0;
    for (TopoDS_Iterator it(solid); it.More(); it.Next()) {
      if (it.Value().ShapeType() != TopAbs_SHELL) {
        return false;
      }
      shells.push_back(it.Value());
      ++count;
    }
    if (count > 1) {
      several.push_back(solid);
    }
    return count > 0;
  };
  if (result.ShapeType() == TopAbs_SOLID) {
    if (!add_solid(result)) {
      return whole_check("solid-not-of-shells");
    }
  } else if (result.ShapeType() == TopAbs_COMPOUND) {
    for (TopoDS_Iterator it(result); it.More(); it.Next()) {
      if (it.Value().ShapeType() != TopAbs_SOLID) {
        return whole_check("not-solids");
      }
      if (!add_solid(it.Value())) {
        return whole_check("solid-not-of-shells");
      }
    }
  } else {
    return whole_check("not-solids");
  }
  if (shells.empty()) {
    return whole_check("no-shells");
  }

  using Uses = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<int>, TopTools_ShapeMapHasher>;
  ShapeMap all;
  std::vector<TopoDS_Shape> faces;
  std::vector<int> parent;
  const auto find = [&parent](int i) {
    while (parent[static_cast<std::size_t>(i)] != i) {
      parent[static_cast<std::size_t>(i)] = parent[static_cast<std::size_t>(parent[static_cast<std::size_t>(i)])];
      i = parent[static_cast<std::size_t>(i)];
    }
    return i;
  };
  for (const TopoDS_Shape& shell : shells) {
    const int first = static_cast<int>(faces.size());
    // Each edge's forward and reversed uses in the shell, and the first
    // face that uses it.
    NCollection_IndexedDataMap<TopoDS_Shape, std::array<int, 3>, TopTools_ShapeMapHasher> edges;
    for (TopExp_Explorer f(shell, TopAbs_FACE); f.More(); f.Next()) {
      const TopoDS_Shape& face = f.Current();
      if (face.Orientation() != TopAbs_FORWARD && face.Orientation() != TopAbs_REVERSED) {
        return whole_check("face-not-oriented");
      }
      const int before = all.Extent();
      if (all.Add(face) <= before) {
        return whole_check("face-twice");
      }
      const int index = static_cast<int>(faces.size());
      faces.push_back(face);
      parent.push_back(index);
      for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
        const TopoDS_Shape& edge = e.Current();
        if (BRep_Tool::Degenerated(TopoDS::Edge(edge))) {
          continue;
        }
        const TopAbs_Orientation orientation = edge.Orientation();
        if (orientation != TopAbs_FORWARD && orientation != TopAbs_REVERSED) {
          return whole_check("edge-not-oriented");
        }
        int k = edges.FindIndex(edge);
        if (k == 0) {
          k = edges.Add(edge, {0, 0, index});
        }
        std::array<int, 3>& use = edges.ChangeFromIndex(k);
        use[orientation == TopAbs_FORWARD ? 0 : 1] += 1;
        const int a = find(index);
        const int b = find(use[2]);
        if (a != b) {
          parent[static_cast<std::size_t>(a)] = b;
        }
      }
    }
    for (int k = 1; k <= edges.Extent(); ++k) {
      const std::array<int, 3>& use = edges(k);
      if (use[0] != 1 || use[1] != 1) {
        // A free edge, an edge of more than two faces (non-manifold), or
        // two faces at an edge running along it the same way.
        const int uses = use[0] + use[1];
        return whole_check(uses == 1 ? "free-edge" : uses > 2 ? "non-manifold-edge" : "edge-uses-one-way");
      }
    }
    const int root = find(first);
    for (int i = first; i < static_cast<int>(faces.size()); ++i) {
      if (find(i) != root) {
        return whole_check("shell-not-connected");
      }
    }
  }

  // The faces the result does not share with the inputs, and those that
  // meet them at a vertex.
  std::vector<bool> check(faces.size(), false);
  std::size_t changed = 0;
  Uses vertices;
  for (std::size_t i = 0; i < faces.size(); ++i) {
    const int k = kept.FindIndex(faces[i]);
    if (k > 0 && kept(k).IsEqual(faces[i])) {
      continue;
    }
    check[i] = true;
    ++changed;
  }
  if (2 * changed > faces.size()) {
    return whole_check("most-faces-changed");
  }
  for (std::size_t i = 0; i < faces.size(); ++i) {
    ShapeMap own;
    TopExp::MapShapes(faces[i], TopAbs_VERTEX, own);
    for (int v = 1; v <= own.Extent(); ++v) {
      int k = vertices.FindIndex(own(v));
      if (k == 0) {
        k = vertices.Add(own(v), NCollection_List<int>());
      }
      vertices.ChangeFromIndex(k).Append(static_cast<int>(i));
    }
  }
  std::vector<bool> near = check;
  for (int k = 1; k <= vertices.Extent(); ++k) {
    const NCollection_List<int>& users = vertices(k);
    bool touched = false;
    for (const int i : users) {
      touched = touched || check[static_cast<std::size_t>(i)];
    }
    if (touched) {
      for (const int i : users) {
        near[static_cast<std::size_t>(i)] = true;
      }
    }
  }
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  LocalCheck local;
  builder.MakeCompound(local.changed);
  builder.MakeCompound(local.near);
  for (std::size_t i = 0; i < faces.size(); ++i) {
    if (near[i]) {
      builder.Add(compound, faces[i]);
      if (check[i]) {
        builder.Add(local.changed, faces[i]);
      } else {
        builder.Add(local.near, faces[i]);
        ++local.near_count;
      }
    }
  }
  local.faces = compound;
  local.solids = std::move(several);
  return local;
}

std::atomic<std::size_t> g_local_checks{0};
std::atomic<std::size_t> g_local_faces{0};
std::atomic<std::size_t> g_local_near{0};

void note_counts(const LocalCheck& check, WhereChanged* report) {
  std::size_t n = 0;
  if (check.faces) {
    g_local_checks += 1;
    for (TopoDS_Iterator it(*check.faces); it.More(); it.Next()) {
      ++n;
    }
    g_local_faces += n;
    g_local_near += check.near_count;
  }
  if (report != nullptr) {
    report->faces = n;
    report->whole = check.whole;
    report->solids = check.solids.size();
    report->nearby = check.faces ? check.near_count : 0;
  }
}

// The first problem OCCT's checker finds in `shape`, with or without its
// geometric controls; none where it finds it valid (Cancelled and failed
// allocations as require_valid).
std::optional<CheckFinding> analyzed(const TopoDS_Shape& shape, bool geometric) {
  throw_if_cancelled();
  const std::size_t failed = failed_allocations_in_thread();
  const BRepCheck_Analyzer analyzer(shape, geometric, true);
  throw_if_allocation_failed(failed);
  if (analyzer.IsValid()) {
    return std::nullopt;
  }
  std::optional<CheckFinding> finding = first_finding(analyzer, shape);
  return finding ? finding : std::optional<CheckFinding>(CheckFinding());
}

// The first problem of an edge's curves on a face of `faces` (each edge in
// each face that uses it, as the checker's geometric control of the edges
// checks it: the edge's curve on the face against its curve in space);
// none where there is none. An OCCT exception is a problem of that edge.
std::optional<CheckFinding> edge_curves_finding(const TopoDS_Shape& faces) {
  const auto problem = [](const TopoDS_Shape& edge, const TopoDS_Shape& face, BRepCheck_Status status) {
    CheckFinding finding;
    finding.shape = edge;
    finding.status = status;
    finding.kind = "edge";
    finding.context = face;
    finding.context_kind = "face";
    finding.text = std::string(" (edge of a face: ") + status_name(status) + ")";
    return finding;
  };
  for (TopExp_Explorer f(faces, TopAbs_FACE); f.More(); f.Next()) {
    throw_if_cancelled();
    const TopoDS_Shape& face = f.Current();
    ShapeMap seen;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      if (seen.Contains(e.Current())) {
        continue;
      }
      seen.Add(e.Current());
      try {
        OCC_CATCH_SIGNALS
        const occ::handle<BRepCheck_Edge> check = new BRepCheck_Edge(TopoDS::Edge(e.Current()));
        check->InContext(face);
        for (const BRepCheck_Status status : check->Status()) {
          if (status != BRepCheck_NoError) {
            return problem(e.Current(), face, status);
          }
        }
        if (!check->IsStatusOnShape(face)) {
          return problem(e.Current(), face, BRepCheck_CheckFail);
        }
        for (const BRepCheck_Status status : check->StatusOnShape(face)) {
          if (status != BRepCheck_NoError) {
            return problem(e.Current(), face, status);
          }
        }
      } catch (const Standard_Failure&) {
        return problem(e.Current(), face, BRepCheck_CheckFail);
      }
    }
  }
  return std::nullopt;
}

// The first problem OCCT's check of a solid finds (how its shells lie in
// each other and face), its text " (solid: BRepCheck_...)"; none when
// none. Failed allocations are no answer, as in is_valid.
std::optional<CheckFinding> solids_problem(const std::vector<TopoDS_Shape>& solids) {
  for (const TopoDS_Shape& solid : solids) {
    throw_if_cancelled();
    const std::size_t failed = failed_allocations_in_thread();
    const occ::handle<BRepCheck_Solid> check = new BRepCheck_Solid(TopoDS::Solid(solid));
    throw_if_allocation_failed(failed);
    for (const BRepCheck_Status status : check->Status()) {
      if (status != BRepCheck_NoError) {
        CheckFinding finding;
        finding.shape = solid;
        finding.status = status;
        finding.kind = "solid";
        finding.text = " (solid: " + status_name(status) + ")";
        return finding;
      }
    }
  }
  return std::nullopt;
}

// The first problem of the check where changed (util.hpp,
// mitcad#5491): the changed faces with OCCT's whole checker; the faces
// that only meet them at a vertex with the checker without its geometric
// controls (all but each edge's curves against each other and whether an
// outline crosses itself), and each of their edges' curves on them as the
// geometric control of the edges checks them; then the solids of several
// shells. The faces are checked apart as the checker checks them: each face
// and its wires on their own, each edge and vertex in each face and edge of
// the faces given that uses it, so the two parts together check all the
// checker would on both but the outline crossings of the faces kept as
// they were. None where it finds nothing.
std::optional<CheckFinding> local_finding(const LocalCheck& check) {
  if (std::optional<CheckFinding> problem = analyzed(check.changed, true)) {
    return problem;
  }
  if (check.near_count > 0) {
    if (std::optional<CheckFinding> problem = analyzed(check.near, false)) {
      return problem;
    }
    if (std::optional<CheckFinding> problem = edge_curves_finding(check.near)) {
      return problem;
    }
  }
  return solids_problem(check.solids);
}

// require_valid_where_changed, its refusal in `explain`'s words where one
// is given.
void require_valid_where_changed_explained(const TopoDS_Shape& result, const ShapeMap& kept, const char* operation,
                                           WhereChanged* report, const ExplainInvalid* explain) {
  throw_if_cancelled();
  const LocalCheck check = faces_to_check(result, kept);
  note_counts(check, report);
  if (!check.faces) {
    require_valid_explained(result, operation, explain);
    return;
  }
  if (const std::optional<CheckFinding> problem = local_finding(check)) {
    throw std::runtime_error(invalid_error(operation, *problem, explain != nullptr ? *explain : ExplainInvalid()));
  }
}

} // namespace

bool is_valid_where_changed(const TopoDS_Shape& result, const ShapeMap& kept, WhereChanged* report) {
  throw_if_cancelled();
  const LocalCheck check = faces_to_check(result, kept);
  note_counts(check, report);
  if (!check.faces) {
    return is_valid(result);
  }
  return !local_finding(check);
}

std::vector<RefusedFace> refused_where_changed(const TopoDS_Shape& result, const ShapeMap& kept) {
  throw_if_cancelled();
  const BRep_Builder builder;
  TopoDS_Compound changed;
  builder.MakeCompound(changed);
  ShapeMap faces;
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    const int k = kept.FindIndex(f.Current());
    if ((k > 0 && kept(k).IsEqual(f.Current())) || faces.Contains(f.Current())) {
      continue;
    }
    faces.Add(f.Current());
    builder.Add(changed, f.Current());
  }
  std::vector<RefusedFace> refused;
  if (faces.IsEmpty()) {
    return refused;
  }
  const std::size_t failed = failed_allocations_in_thread();
  const BRepCheck_Analyzer analyzer(changed, true, true);
  throw_if_allocation_failed(failed);
  if (analyzer.IsValid()) {
    return refused;
  }
  const auto problem = [](const auto& statuses) {
    for (const BRepCheck_Status status : statuses) {
      if (status != BRepCheck_NoError) {
        return true;
      }
    }
    return false;
  };
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Shape& face = faces(i);
    const occ::handle<BRepCheck_Result>& of_face = analyzer.Result(face);
    RefusedFace found;
    found.face = face;
    bool bad = !of_face.IsNull() && problem(of_face->Status());
    ShapeMap parts;
    TopExp::MapShapes(face, TopAbs_WIRE, parts);
    TopExp::MapShapes(face, TopAbs_EDGE, parts);
    TopExp::MapShapes(face, TopAbs_VERTEX, parts);
    for (int p = 1; p <= parts.Extent(); ++p) {
      const TopoDS_Shape& part = parts(p);
      bool part_bad = !of_face.IsNull() && of_face->IsStatusOnShape(part) && problem(of_face->StatusOnShape(part));
      const occ::handle<BRepCheck_Result>& own = analyzer.Result(part);
      if (!own.IsNull() && !part_bad) {
        part_bad = problem(own->Status());
        for (own->InitContextIterator(); own->MoreShapeInContext() && !part_bad; own->NextShapeInContext()) {
          part_bad = problem(own->StatusOnShape());
        }
      }
      if (part_bad) {
        found.parts.push_back(part);
        bad = true;
      }
    }
    if (bad) {
      refused.push_back(std::move(found));
    }
  }
  return refused;
}

void require_valid_where_changed(const TopoDS_Shape& result, const ShapeMap& kept, const char* operation,
                                 WhereChanged* report) {
  require_valid_where_changed_explained(result, kept, operation, report, nullptr);
}

void require_valid_where_changed(const TopoDS_Shape& result, const ShapeMap& kept, const char* operation,
                                 WhereChanged* report, const ExplainInvalid& explain) {
  require_valid_where_changed_explained(result, kept, operation, report, &explain);
}

ChecksWhereChanged checks_where_changed() {
  return {g_local_checks.load(), g_local_faces.load(), g_local_near.load()};
}

namespace {

// Each edge of the face and its curves on the face's surface (both of a
// seam's), by identity, in the face's order: what FaceCurves compares. The
// curves are read as the edge stores them; none is made (an edge on a
// plane may store none, which OCCT makes anew on every request).
std::vector<const void*> curves_on(const TopoDS_Face& face) {
  std::vector<const void*> curves;
  TopLoc_Location located;
  const occ::handle<Geom_Surface>& surface = BRep_Tool::Surface(face, located);
  for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
    const TopoDS_Shape& edge = x.Current();
    curves.push_back(edge.TShape().get());
    const TopLoc_Location on = located.Predivided(edge.Location());
    const auto* stored = static_cast<const BRep_TEdge*>(edge.TShape().get());
    for (const occ::handle<BRep_CurveRepresentation>& curve : stored->Curves()) {
      if (!curve->IsCurveOnSurface(surface, on)) {
        continue;
      }
      curves.push_back(curve->PCurve().get());
      curves.push_back(curve->IsCurveOnClosedSurface() ? curve->PCurve2().get() : nullptr);
    }
  }
  return curves;
}

} // namespace

FaceCurves::FaceCurves(const TopoDS_Shape& shape) {
  ShapeMap faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  m_faces.reserve(static_cast<std::size_t>(faces.Extent()));
  for (int i = 1; i <= faces.Extent(); ++i) {
    m_faces.emplace_back(faces(i), curves_on(TopoDS::Face(faces(i))));
  }
}

int FaceCurves::add_kept(ShapeMap& kept) const {
  int left = 0;
  for (const auto& [face, curves] : m_faces) {
    if (curves_on(TopoDS::Face(face)) == curves) {
      kept.Add(face);
    } else {
      ++left;
    }
  }
  return left;
}

namespace {

using VertexAncestors =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// What a vertex's edges need of its tolerance: the vertex's distance from
// their ends, on their curves and on their p-curves' surfaces, and their own
// tolerances (with a margin). `faces_of`: the shape's faces by edge.
double needed_tolerance(const TopoDS_Vertex& vertex, const NCollection_List<TopoDS_Shape>& edges,
                        const VertexAncestors& faces_of) {
  const gp_Pnt at = BRep_Tool::Pnt(vertex);
  double needed = 0.0;
  for (const TopoDS_Shape& e : edges) {
    const TopoDS_Edge& edge = TopoDS::Edge(e);
    needed = std::max(needed, BRep_Tool::Tolerance(edge));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const double t = BRep_Tool::Parameter(vertex, edge);
    double first = 0.0;
    double last = 0.0;
    if (const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last); !curve.IsNull()) {
      needed = std::max(needed, curve->Value(t).Distance(at));
    }
    const int index = faces_of.FindIndex(edge);
    if (index == 0) {
      continue;
    }
    for (const TopoDS_Shape& f : faces_of(index)) {
      const TopoDS_Face& face = TopoDS::Face(f);
      const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
      if (!pcurve.IsNull()) {
        const gp_Pnt2d uv = pcurve->Value(t);
        needed = std::max(needed, BRep_Tool::Surface(face)->Value(uv.X(), uv.Y()).Distance(at));
      }
    }
  }
  return 1.01 * needed + Precision::Confusion();
}

} // namespace

int inflated_vertices(const TopoDS_Shape& shape, bool tighten, double above, const VertexChoice& only) {
  VertexAncestors edges_of;
  VertexAncestors faces_of;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_EDGE, edges_of);
  // One vertex may stand at several places of the shape, with one tolerance
  // for all (as in vertices_reaching_across): what every place needs first.
  struct Need {
    occ::handle<BRep_TVertex> vertex;
    double least = 0.0;  // the tolerance its places need
    bool chosen = false; // whether `only` takes one of them
  };
  std::map<const TopoDS_TShape*, Need> needs;
  for (int i = 1; i <= edges_of.Extent(); ++i) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(edges_of.FindKey(i));
    const double tolerance = BRep_Tool::Tolerance(vertex);
    if (tolerance <= above) {
      continue;
    }
    if (faces_of.IsEmpty()) {
      TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
    }
    Need& need = needs[vertex.TShape().get()];
    need.vertex = occ::down_cast<BRep_TVertex>(vertex.TShape());
    need.least = std::max(need.least, needed_tolerance(vertex, edges_of(i), faces_of));
    need.chosen = need.chosen || !only || only(BRep_Tool::Pnt(vertex), tolerance);
  }
  int count = 0;
  for (const auto& entry : needs) {
    const Need& need = entry.second;
    if (!need.chosen || need.vertex->Tolerance() <= 10.0 * need.least) {
      continue;
    }
    ++count;
    if (tighten) {
      // (Set directly: BRep_Builder only widens a tolerance.)
      need.vertex->Tolerance(need.least);
    }
  }
  return count;
}

bool vertex_reaches_band(const gp_Pnt& at, double tolerance, const TopoDS_Shape& edges, double reach) {
  Bnd_Box band;
  BRepBndLib::Add(edges, band, false);
  if (band.IsVoid()) {
    return false;
  }
  band.Enlarge(reach + tolerance);
  if (band.IsOut(at)) {
    return false;
  }
  BRepExtrema_DistShapeShape between(BRepBuilderAPI_MakeVertex(at).Vertex(), edges);
  // (Where the kernel cannot measure, the box alone: it counts.)
  return !between.IsDone() || between.NbSolution() == 0 || between.Value() <= reach + tolerance;
}

double widest_vertex_near(const TopoDS_Shape& shape, const TopoDS_Shape& edges, double reach) {
  const double widest = BRep_Tool::MaxTolerance(shape, TopAbs_VERTEX);
  if (widest <= kWideVertex) {
    return widest;
  }
  ShapeMap vertices;
  TopExp::MapShapes(shape, TopAbs_VERTEX, vertices);
  std::vector<std::pair<double, gp_Pnt>> wide;
  double others = 0.0;
  for (int i = 1; i <= vertices.Extent(); ++i) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(vertices(i));
    const double tolerance = BRep_Tool::Tolerance(vertex);
    if (tolerance > kWideVertex) {
      wide.emplace_back(tolerance, BRep_Tool::Pnt(vertex));
    } else {
      others = std::max(others, tolerance);
    }
  }
  std::sort(wide.begin(), wide.end(), [](const auto& a, const auto& b) { return a.first > b.first; });
  for (const auto& [tolerance, at] : wide) {
    if (vertex_reaches_band(at, tolerance, edges, reach)) {
      return tolerance;
    }
  }
  return others;
}

int vertices_wider_than_their_faces(const TopoDS_Shape& shape, bool tighten) {
  // At or below this (mm) a tolerance is the kernel's own (ten times its
  // confusion), never wider than a face worth keeping.
  constexpr double kFloor = 10.0 * Precision::Confusion();
  VertexAncestors edges_of;
  VertexAncestors faces_of;
  VertexAncestors faces_at;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_EDGE, edges_of);
  // Each face's width, twice its area over its perimeter (a strip's width,
  // half a square's side), worked out once.
  NCollection_DataMap<TopoDS_Shape, double, TopTools_ShapeMapHasher> widths;
  const auto width_of = [&widths](const TopoDS_Shape& face) {
    if (const double* known = widths.Seek(face)) {
      return *known;
    }
    GProp_GProps area;
    BRepGProp::SurfaceProperties(face, area);
    GProp_GProps perimeter;
    BRepGProp::LinearProperties(face, perimeter);
    const double width = perimeter.Mass() > 0.0 ? 2.0 * std::abs(area.Mass()) / perimeter.Mass() : 0.0;
    widths.Bind(face, width);
    return width;
  };
  int count = 0;
  for (int i = 1; i <= edges_of.Extent(); ++i) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(edges_of.FindKey(i));
    const double tolerance = BRep_Tool::Tolerance(vertex);
    if (tolerance <= kFloor) {
      continue;
    }
    if (faces_of.IsEmpty()) {
      TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
      TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_FACE, faces_at);
    }
    const double needed = needed_tolerance(vertex, edges_of(i), faces_of);
    if (tolerance <= 10.0 * needed) {
      continue;
    }
    const int index = faces_at.FindIndex(vertex);
    if (index == 0) {
      continue;
    }
    double narrowest = std::numeric_limits<double>::infinity();
    for (const TopoDS_Shape& face : faces_at(index)) {
      narrowest = std::min(narrowest, width_of(face));
    }
    if (tolerance < narrowest) {
      continue;
    }
    ++count;
    if (tighten) {
      // (Set directly: BRep_Builder only widens a tolerance.)
      occ::down_cast<BRep_TVertex>(vertex.TShape())->Tolerance(needed);
    }
  }
  return count;
}

int vertices_reaching_across(const TopoDS_Shape& shape, const TopoDS_Shape& beside, double gap, bool tighten) {
  // (As in vertices_wider_than_their_faces: the kernel's own tolerance.)
  constexpr double kFloor = 10.0 * Precision::Confusion();
  VertexAncestors edges_of;
  VertexAncestors faces_of;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_EDGE, edges_of);
  ShapeMap others;
  TopExp::MapShapes(beside, TopAbs_EDGE, others);
  std::vector<Bnd_Box> boxes; // (of `others`, made once a vertex asks)
  // One vertex may stand at several places of the shape (an extrusion's two
  // ends share theirs), with one tolerance for all: what each place needs is
  // gathered first, and the tolerances are set after all are looked at.
  struct Shared {
    occ::handle<BRep_TVertex> vertex;
    double least = 0.0; // the tolerance its places need
    int across = 0;     // its places that reach across a gap
  };
  std::map<const TopoDS_TShape*, Shared> shared;
  for (int i = 1; i <= edges_of.Extent(); ++i) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(edges_of.FindKey(i));
    const double tolerance = BRep_Tool::Tolerance(vertex);
    if (tolerance <= std::max(kFloor, gap)) {
      continue;
    }
    if (faces_of.IsEmpty()) {
      TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
      for (int k = 1; k <= others.Extent(); ++k) {
        Bnd_Box box;
        BRepBndLib::Add(others(k), box, false);
        boxes.push_back(box);
      }
    }
    Shared& own = shared[vertex.TShape().get()];
    own.vertex = occ::down_cast<BRep_TVertex>(vertex.TShape());
    const double needed = needed_tolerance(vertex, edges_of(i), faces_of);
    if (tolerance <= 10.0 * needed) {
      own.least = tolerance; // (Needed here: kept at its other places too.)
      continue;
    }
    const gp_Pnt at = BRep_Tool::Pnt(vertex);
    const TopoDS_Vertex exact = BRepBuilderAPI_MakeVertex(at);
    Bnd_Box reach;
    reach.Add(at);
    reach.Enlarge(2.0 * tolerance);
    double met = 0.0; // (the farthest edge nearer than the gap)
    bool across = false;
    for (int k = 1; k <= others.Extent(); ++k) {
      if (BRep_Tool::Degenerated(TopoDS::Edge(others(k))) || boxes[static_cast<std::size_t>(k - 1)].IsOut(reach)) {
        continue;
      }
      BRepExtrema_DistShapeShape between(exact, others(k));
      if (!between.IsDone() || between.NbSolution() == 0) {
        continue;
      }
      const double distance = between.Value();
      if (distance < std::max(gap, needed)) {
        met = std::max(met, distance);
      } else if (distance <= tolerance + BRep_Tool::Tolerance(TopoDS::Edge(others(k)))) {
        across = true;
      }
    }
    own.least = std::max({own.least, needed, 1.01 * met + Precision::Confusion()});
    own.across += across ? 1 : 0;
  }
  int count = 0;
  for (const auto& entry : shared) {
    const Shared& own = entry.second;
    if (own.across == 0 || own.least >= own.vertex->Tolerance()) {
      continue;
    }
    count += own.across;
    if (tighten) {
      // (Set directly: BRep_Builder only widens a tolerance.)
      own.vertex->Tolerance(own.least);
    }
  }
  return count;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

double closed_volume_of(const TopoDS_Shape& shape) { return analysis::closed_volume(shape); }

double spanned_area_of(const TopoDS_Shape& shape) { return analysis::surface_properties(shape).Mass(); }

TopoDS_Compound compound_of(const std::vector<TopoDS_Shape>& shapes) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const TopoDS_Shape& shape : shapes) {
    builder.Add(compound, shape);
  }
  return compound;
}

TopoDS_Shape compound_or_single(const std::vector<TopoDS_Shape>& shapes) {
  if (shapes.size() == 1) {
    return shapes.front();
  }
  return compound_of(shapes);
}

} // namespace mitcad::geometry::detail
