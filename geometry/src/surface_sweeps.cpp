// SPDX-License-Identifier: MIT
#include "mitcad/geometry/surface_sweeps.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Geom2d_Line.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Line.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Precision.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeFix_Shape.hxx>
#include <ShapeFix_Wire.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "bend_reach.hpp"
#include "exact_pipe_sides.hpp"
#include "history.hpp"
#include "leaning_sheet.hpp"
#include "loft_corners.hpp"
#include "loft_merge.hpp"
#include "loft_skin.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "spine.hpp"
#include "sweep.hpp"
#include "util.hpp"
#include "varied_folds.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kFullTurn = 6.28318530717958647692;

// How closely a surface sweep's pipe shells approximate their sides (3D).
constexpr double kSheetTolerance = 1.0e-4;

// A chain's wire and the curve each of its edges comes from.
struct ChainWire {
  TopoDS_Wire wire;
  std::vector<std::pair<TopoDS_Edge, std::string>> edges;
};

gp_Pnt middle_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
}

// The chain's curves joined into a wire. The wire maker may copy an edge
// to join it: each edge of the wire is the curve whose middle is nearest
// to its own.
ChainWire chain_wire(const Path& chain) {
  if (chain.empty()) {
    throw std::invalid_argument("a chain has no curves");
  }
  BRepBuilderAPI_MakeWire make;
  std::vector<std::pair<gp_Pnt, std::string>> middles;
  for (const PathCurve& piece : chain) {
    const TopoDS_Edge edge = detail::model_edge(piece.curve);
    make.Add(edge);
    if (!make.IsDone()) {
      throw std::invalid_argument(placed_error("a curve does not join the curve before it",
                                               "curve " + piece.name + " does not join the curve before it"));
    }
    middles.emplace_back(middle_of(edge), piece.name);
  }
  ChainWire result;
  result.wire = make.Wire();
  for (TopExp_Explorer it(result.wire, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    const gp_Pnt middle = middle_of(edge);
    double best = std::numeric_limits<double>::infinity();
    std::string name;
    for (const auto& [point, curve] : middles) {
      const double d = point.Distance(middle);
      if (d < best) {
        best = d;
        name = curve;
      }
    }
    result.edges.emplace_back(edge, name);
  }
  return result;
}

// (mitcad#7890) How a chain lies about an axis: along one straight line; in a
// plane square to the axis; and its point farthest from the axis.
struct ChainPlace {
  bool straight = false;
  bool level = true;
  gp_Pnt farthest;
};

ChainPlace place_of(const ChainWire& chain, const gp_Ax1& axis) {
  constexpr int kSamples = 16;
  std::vector<gp_Pnt> points;
  for (const auto& [edge, name] : chain.edges) {
    const BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    for (int k = 0; k <= kSamples; ++k) {
      points.push_back(curve.Value(first + (last - first) * k / kSamples));
    }
  }
  ChainPlace place;
  if (points.empty()) {
    place.level = false;
    return place;
  }
  const gp_Pnt& start = points.front();
  const gp_Vec up(axis.Direction());
  const gp_Lin about(axis);
  place.farthest = start;
  gp_Pnt end = start;
  for (const gp_Pnt& point : points) {
    place.level = place.level && std::abs(gp_Vec(start, point).Dot(up)) <= Precision::Confusion();
    if (about.Distance(point) > about.Distance(place.farthest)) {
      place.farthest = point;
    }
    if (start.Distance(point) > start.Distance(end)) {
      end = point;
    }
  }
  if (start.Distance(end) > Precision::Confusion()) {
    const gp_Lin line(start, gp_Dir(gp_Vec(start, end)));
    place.straight = std::all_of(points.begin(), points.end(), [&](const gp_Pnt& point) {
      return line.Distance(point) <= Precision::Confusion();
    });
  }
  return place;
}

// An end of an edge of an open chain: the edge's place in the wire's
// order, whether it is the edge's end along the wire (else its start),
// whether that is its last parameter, and its point.
struct ChainEnd {
  std::size_t edge = 0;
  bool wire_end = false;
  bool at_last = false;
  gp_Pnt point;
  bool exact = false; // the end of a line: a sketch's own point
};

// The edges of a wire in its order.
std::vector<TopoDS_Edge> ordered_edges(const TopoDS_Wire& wire) {
  std::vector<TopoDS_Edge> ordered;
  for (BRepTools_WireExplorer it(wire); it.More(); it.Next()) {
    ordered.push_back(it.Current());
  }
  return ordered;
}

// Both ends of each edge of an open chain's wire, in the wire's order:
// the chain's start first, its end last, and between them the ends that
// meet at its inner joints (mitcad#2600).
std::vector<ChainEnd> chain_ends(const TopoDS_Wire& wire) {
  const std::vector<TopoDS_Edge> ordered = ordered_edges(wire);
  if (ordered.empty()) {
    throw std::invalid_argument("a chain has no curves");
  }
  const auto end = [](const TopoDS_Edge& edge, std::size_t index, bool start) {
    ChainEnd result;
    result.edge = index;
    result.wire_end = !start;
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    // Along the wire a reversed edge starts at its last parameter.
    result.at_last = (edge.Orientation() == TopAbs_REVERSED) == start;
    result.point = curve->Value(result.at_last ? last : first);
    occ::handle<Geom_Curve> basis = curve;
    if (const occ::handle<Geom_TrimmedCurve> trimmed = occ::down_cast<Geom_TrimmedCurve>(basis)) {
      basis = trimmed->BasisCurve();
    }
    result.exact = !occ::down_cast<Geom_Line>(basis).IsNull();
    return result;
  };
  std::vector<ChainEnd> ends;
  for (std::size_t k = 0; k < ordered.size(); ++k) {
    ends.push_back(end(ordered[k], k, true));
    ends.push_back(end(ordered[k], k, false));
  }
  return ends;
}

// The edge with the end at its last parameter (else its first) moved
// exactly onto `target`, the rest of it as it was: a B-spline whose pole
// there is the point (a line's own straight edge to it).
TopoDS_Edge edge_ending_at(const TopoDS_Edge& edge, bool at_last, const gp_Pnt& target) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  occ::handle<Geom_BSplineCurve> spline =
      GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(curve, first, last));
  spline->SetPole(at_last ? spline->NbPoles() : 1, target);
  BRepBuilderAPI_MakeEdge maker(spline);
  if (!maker.IsDone()) {
    throw std::runtime_error("the sections could not be lofted");
  }
  TopoDS_Edge result = maker.Edge();
  result.Orientation(edge.Orientation());
  return result;
}

// Open sections whose ends meet (within the loft's tolerance) made to meet
// exactly (mitcad#2584): a fan's sections from one point. A sketch arc's
// end is its circle's point at an angle, a rounding off the sketch's point
// (7e-15 mm on Windows), and the loft then joins the ends by a side edge
// that long on a surface that does not quite collapse there. Each meeting
// is moved onto one point (a line's end where one ends there, those being
// the sketch's own points), so the loft's side there has no length at all
// and its surface collapses to the point (made a degenerated edge by
// with_meeting_points). Sections that meet at an inner joint of each
// (rails meeting between the strip's ends, mitcad#2600: two arcs through
// a point and two lines through one above it, the loft's two faces fans
// meeting there) are joined the same way at that joint, the ends of both
// edges there moved, and the loft's side between the faces is the edge
// of no length made degenerated. Whether any ends meet.
bool join_meeting_ends(std::vector<ChainWire>& wires, double tolerance) {
  // Every edge end of every wire, and the wire it is in.
  std::vector<ChainEnd> ends;
  std::vector<std::size_t> wire_of;
  for (std::size_t i = 0; i < wires.size(); ++i) {
    for (const ChainEnd& end : chain_ends(wires[i].wire)) {
      ends.push_back(end);
      wire_of.push_back(i);
    }
  }
  // The ends of each wire's edges to move, and where to.
  std::vector<std::vector<std::pair<std::size_t, std::pair<bool, gp_Pnt>>>> moves(wires.size());
  std::vector<bool> taken(ends.size(), false);
  bool any = false;
  bool met = false;
  for (std::size_t k = 0; k < ends.size(); ++k) {
    if (taken[k]) {
      continue;
    }
    // The ends at this point: those of other wires, and the end of the
    // edge beside it in its own wire at an inner joint.
    std::vector<std::size_t> meeting{k};
    bool across = false;
    for (std::size_t m = k + 1; m < ends.size(); ++m) {
      if (!taken[m] && ends[k].point.Distance(ends[m].point) <= tolerance) {
        meeting.push_back(m);
        across = across || wire_of[m] != wire_of[k];
      }
    }
    if (!across) {
      continue;
    }
    met = true;
    gp_Pnt target = ends[meeting.front()].point;
    for (const std::size_t m : meeting) {
      taken[m] = true;
    }
    for (const std::size_t m : meeting) {
      if (ends[m].exact) {
        target = ends[m].point;
        break;
      }
    }
    for (const std::size_t m : meeting) {
      ChainEnd& end = ends[m];
      if (end.point.X() == target.X() && end.point.Y() == target.Y() && end.point.Z() == target.Z()) {
        continue;
      }
      end.point = target;
      moves[wire_of[m]].push_back({end.edge, {end.wire_end, target}});
      any = true;
    }
  }
  if (!any) {
    return met;
  }
  for (std::size_t i = 0; i < wires.size(); ++i) {
    if (moves[i].empty()) {
      continue;
    }
    // The edges in the wire's order, those at a moved end replaced.
    std::vector<TopoDS_Edge> ordered = ordered_edges(wires[i].wire);
    for (const auto& [index, move] : moves[i]) {
      const auto& [at_wire_end, target] = move;
      TopoDS_Edge& edge = ordered[index];
      const bool reversed = edge.Orientation() == TopAbs_REVERSED;
      // An edge's start along the wire is its first parameter unless
      // reversed.
      edge = edge_ending_at(edge, at_wire_end != reversed, target);
    }
    std::vector<std::pair<gp_Pnt, std::string>> middles;
    for (const auto& [edge, name] : wires[i].edges) {
      middles.emplace_back(middle_of(edge), name);
    }
    BRepBuilderAPI_MakeWire make;
    for (const TopoDS_Edge& edge : ordered) {
      make.Add(edge);
      if (!make.IsDone()) {
        throw std::runtime_error("the sections could not be lofted");
      }
    }
    ChainWire joined;
    joined.wire = make.Wire();
    for (TopExp_Explorer it(joined.wire, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      const gp_Pnt middle = middle_of(edge);
      double best = std::numeric_limits<double>::infinity();
      std::string name;
      for (const auto& [point, curve] : middles) {
        const double d = point.Distance(middle);
        if (d < best) {
          best = d;
          name = curve;
        }
      }
      joined.edges.emplace_back(edge, name);
    }
    wires[i] = std::move(joined);
  }
  return met;
}

// The loft's side where open sections meet, an edge of no length on a
// surface that collapses to the point there, made the degenerated edge of
// one vertex that the point is (mitcad#2584): the offset of a thicken
// leaves out a degenerated edge's point where it checks the surface's
// normals, which the collapsed side has none of, and builds the offset
// face's apex from it. The faces are those of the loft, repaired.
TopoDS_Shape with_meeting_points(const TopoDS_Shape& loft, std::vector<std::pair<TopoDS_Shape, std::string>>& named) {
  ShapeFix_Shape fix(loft);
  fix.SetPrecision(Precision::Confusion());
  fix.SetMaxTolerance(1.0e-5);
  fix.FixWireTool()->ModifyTopologyMode() = true;
  fix.Perform();
  const TopoDS_Shape result = fix.Shape();
  if (result.IsNull()) {
    return loft;
  }
  std::vector<std::pair<TopoDS_Shape, std::string>> renamed;
  for (const auto& [face, name] : named) {
    for (TopExp_Explorer it(fix.Context()->Apply(face), TopAbs_FACE); it.More(); it.Next()) {
      renamed.emplace_back(it.Current(), name);
    }
  }
  named = std::move(renamed);
  return result;
}

// The wire moved by `trsf`, with the curves of its edges.
ChainWire moved(const ChainWire& chain, const gp_Trsf& trsf) {
  BRepBuilderAPI_Transform transform(chain.wire, trsf, true);
  ChainWire result;
  result.wire = TopoDS::Wire(transform.Shape());
  for (const auto& [edge, name] : chain.edges) {
    result.edges.emplace_back(TopoDS::Edge(transform.ModifiedShape(edge)), name);
  }
  return result;
}

// Faces of swept parts and their names, gathered into one surface body.
class SheetParts {
public:
  void add(const TopoDS_Shape& part) { m_parts.push_back(part); }
  // The faces `operation` generated from the chain's edges are named after
  // their curves.
  void name(BRepBuilderAPI_MakeShape& operation, const std::string& feature, const ChainWire& chain) {
    for (const auto& [edge, curve] : chain.edges) {
      for (const TopoDS_Shape& face : operation.Generated(edge)) {
        if (face.ShapeType() == TopAbs_FACE) {
          m_names.emplace_back(face, face_name(feature, "side", curve));
        }
      }
    }
  }
  void name(const TopoDS_Shape& face, const std::string& name) { m_names.emplace_back(face, name); }

  ShapePtr shape(const char* what) const {
    if (m_parts.empty()) {
      throw std::invalid_argument(std::string(what) + ": nothing to sweep");
    }
    TopoDS_Shape result = m_parts.front();
    if (m_parts.size() > 1) {
      BRep_Builder builder;
      TopoDS_Compound all;
      builder.MakeCompound(all);
      for (const TopoDS_Shape& part : m_parts) {
        builder.Add(all, part);
      }
      result = all;
    }
    detail::FaceNamer namer(result);
    for (const auto& [face, name] : m_names) {
      if (namer.contains(face)) {
        namer.add(face, name);
      }
    }
    namer.finish();
    ShapePtr sheet = namer.shape();
    detail::require_valid(sheet->occt(), what);
    return sheet;
  }

private:
  std::vector<TopoDS_Shape> m_parts;
  std::vector<std::pair<TopoDS_Shape, std::string>> m_names;
};

// Whether a face name is "<feature>:<role>" with a key or pieces.
bool has_role(const std::string& name, const std::string& feature, const std::vector<std::string>& roles) {
  for (const std::string& role : roles) {
    const std::string prefix = feature + ":" + role;
    if (name.compare(0, prefix.size(), prefix) == 0 &&
        (name.size() == prefix.size() || name[prefix.size()] == '(' || name[prefix.size()] == '#')) {
      return true;
    }
  }
  return false;
}

// Whether the spine runs in no plane: neither in one plane nor along one
// straight line (along which the pipe shell's sides are as they were).
bool in_no_plane(const detail::Spine& spine) {
  if (spine.plane_normal() || spine.edge_count() == 0) {
    return false;
  }
  const gp_Dir first = spine.edge_tangent(0, 0.0);
  for (int i = 0; i < spine.edge_count(); ++i) {
    if (!spine.edge_straight(i) || !spine.edge_tangent(i, 0.0).IsParallel(first, 1.0e-9)) {
      return true;
    }
  }
  return false;
}

// (mitcad#5971) The pipe shell's sides along the straight and circular
// pieces of `spine` (in no plane, swept in `mode`, the carried or the
// corrected Frenet one) on their exact surfaces, as a solid sweep's
// (exact_piece_sides: a plane, cylinder, cone or torus where the curve and
// the piece give one, else the curve's extrusion or revolution surface;
// each side checked against the side built, within twice the pipe's
// tolerance, and traced with MITCAD_SWEEP_TRACE). The sheet is open: its
// conversion is refused where a changed side or a side beside one does not
// check valid, its area moves or its boundary moves past what the fit
// explains, which also holds its open edges where they were; the volume
// check exact_surfaces makes for a solid does not apply. The sides are
// named after their curves as the pipe shell's are. Null where no side
// changes.
ShapePtr exact_sheet_sides(BRepOffsetAPI_MakePipeShell& pipe, const ChainWire& chain, const detail::Spine& spine,
                           const detail::PipeMode& mode, const std::string& feature) {
  detail::FaceNamer namer(pipe.Shape());
  detail::NamedWire loop;
  loop.wire = chain.wire;
  for (const auto& [edge, curve] : chain.edges) {
    const std::string name = face_name(feature, "side", curve);
    namer.generated(pipe, edge, name);
    loop.edges.emplace_back(edge, name);
  }
  // (The pieces of a side along the path's pieces keep one name each until
  // SheetParts numbers them, as exact_piece_sides matches them by it.)
  const ShapePtr built = namer.shape_with_face_names();
  // (The pipe shell starts at the curves: at the spine's start.)
  return detail::exact_piece_sides(*built, spine, 0.0, {loop}, mode, kSheetTolerance);
}

// The pipe shell of a chain along a spine starting at its section, in the
// orientation's mode, or with a fixed `binormal` (mitcad#6994) the chain at
// its angles to that, as a solid sweep's profile (binormal_support). Along a
// spine run backwards the frames are those of the spine run on, turned half
// round about the binormal all along, so the chain moves as it does there.
TopoDS_Shape pipe_of(const ChainWire& chain, const TopoDS_Wire& part, const Path& path, SweepOrientation orientation,
                     const std::optional<gp_Dir>& binormal, SheetParts& parts, const std::string& feature) {
  TopoDS_Wire spine = part;
  detail::PipeMode level;
  if (binormal) {
    level.kind = detail::PipeMode::Kind::Support;
    level.support = detail::binormal_support(part, *binormal, spine);
  }
  BRepOffsetAPI_MakePipeShell pipe(spine);
  pipe.SetTolerance(kSheetTolerance, 1.0e-4, 1.0e-2);
  // The spine measured and the mode in which the sides along its lines and
  // arcs are put on their exact surfaces afterwards (mitcad#5971): the
  // carried or the corrected Frenet one, as a solid sweep's.
  std::optional<detail::Spine> measured;
  std::optional<detail::PipeMode> exact_mode;
  if (binormal) {
    detail::set_mode(pipe, level);
  } else if (orientation == SweepOrientation::Parallel) {
    pipe.SetMode(gp_Ax2(gp::Origin(), gp::DZ(), gp::DX()));
  } else {
    measured.emplace(spine);
    const detail::PipeMode mode = detail::perpendicular_mode(*measured, path);
    if (mode.kind == detail::PipeMode::Kind::Binormal) {
      pipe.SetMode(mode.binormal);
    } else if (const std::optional<detail::PipeMode> carried = detail::carried_mode(*measured)) {
      // (mitcad#3489) Along a smooth open path in no plane that runs
      // straight at a point, the frames carried along it, as a solid
      // sweep's.
      detail::set_mode(pipe, *carried);
      exact_mode = carried;
    } else {
      pipe.SetMode(false);
      if (mode.kind == detail::PipeMode::Kind::CorrectedFrenet) {
        exact_mode = mode;
      }
    }
  }
  // Pieces for the turns of the path, as a solid sweep's (mitcad#7890).
  detail::PipeMode room;
  room.max_segments = exact_mode ? exact_mode->max_segments : 0;
  const bool many_turns = detail::allow_turns(room, detail::frame_turns(detail::Spine(spine)), detail::kTurnsFit);
  if (many_turns) {
    pipe.SetMaxSegments(room.max_segments);
  }
  // Mitred from a turn of 1e-4 rad on, as the pipes' mitres (port patch 1662).
  pipe.SetTransitionMode(BRepBuilderAPI_RightCorner, 1.0e-4);
  pipe.Add(chain.wire, false, false);
  detail::build(pipe);
  if (!pipe.IsDone()) {
    throw std::runtime_error("the curves could not be swept along the path");
  }
  if (many_turns && !(pipe.ErrorOnSurface() <= room.fit_within)) {
    throw std::runtime_error(detail::kTooManyTurns);
  }
  if (exact_mode && in_no_plane(*measured)) {
    if (const ShapePtr exact = exact_sheet_sides(pipe, chain, *measured, *exact_mode, feature)) {
      for (int k = 0; k < exact->face_count(); ++k) {
        for (const std::string& name : exact->face_names(k)) {
          parts.name(exact->face(k), name);
        }
      }
      return exact->occt();
    }
  }
  parts.name(pipe, feature, chain);
  return pipe.Shape();
}

// (mitcad#8093) Where an open chain that lies at arc length `at` of `swept`, a
// part of the path, turns back in one of its bends as pipe_of moves it. None
// along a lone helix, whose axis turns the chain instead.
std::optional<detail::BendFold> curves_fold(const ChainWire& chain, const detail::Spine& swept, double at,
                                            const gp_Pln& plane, const Path& path) {
  if (!swept.plane_normal() && detail::perpendicular_mode(swept, path).kind == detail::PipeMode::Kind::Binormal) {
    return std::nullopt;
  }
  std::vector<TopoDS_Edge> edges;
  for (const auto& named : chain.edges) {
    edges.push_back(named.first);
  }
  return detail::fold_of_curves(swept, at, edges, detail::normal_of_curves(edges, plane, swept.tangent(at)));
}

} // namespace

ShapePtr open_faces(const Shape& shape, const std::string& feature, const std::vector<std::string>& roles) {
  return detail::run("surface walls", [&] {
    const auto kept = [&](const TopoDS_Shape& face) {
      const NameList& names = shape.names_of_face(face);
      return std::none_of(names.begin(), names.end(),
                          [&](const std::string& name) { return has_role(name, feature, roles); });
    };
    BRep_Builder builder;
    std::vector<TopoDS_Shape> parts;
    std::vector<Shape::NamedFace> named;
    ShapeMap placed;
    for (TopExp_Explorer s(shape.occt(), TopAbs_SHELL); s.More(); s.Next()) {
      TopoDS_Shell shell;
      builder.MakeShell(shell);
      int count = 0;
      for (TopExp_Explorer f(s.Current(), TopAbs_FACE); f.More(); f.Next()) {
        placed.Add(f.Current());
        if (!kept(f.Current())) {
          continue;
        }
        builder.Add(shell, f.Current());
        named.push_back({f.Current(), shape.names_of_face(f.Current())});
        ++count;
      }
      if (count > 0) {
        shell.Closed(BRep_Tool::IsClosed(shell));
        parts.push_back(shell);
      }
    }
    // Faces outside shells stay as they are.
    for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More(); f.Next()) {
      if (!placed.Contains(f.Current()) && kept(f.Current())) {
        parts.push_back(f.Current());
        named.push_back({f.Current(), shape.names_of_face(f.Current())});
      }
    }
    if (parts.empty()) {
      throw std::invalid_argument("surface walls: no faces are left");
    }
    TopoDS_Shape result = parts.front();
    if (parts.size() > 1) {
      TopoDS_Compound all;
      builder.MakeCompound(all);
      for (const TopoDS_Shape& part : parts) {
        builder.Add(all, part);
      }
      result = all;
    }
    return std::make_shared<Shape>(result, named);
  });
}

ShapePtr extrude_sheet(const std::string& feature, const std::vector<Path>& chains, const gp_Vec& shift,
                       const gp_Dir& direction, double one, double two) {
  detail::require_finite("the distance", one);
  detail::require_finite("the second distance", two);
  // A negative distance ends on the other side's side (mitcad#7000).
  if (!(one + two > 0.0)) {
    throw std::invalid_argument(
        "the two sides of the surface extrusion overlap: the two distances must add up to more than zero");
  }
  return detail::run("surface extrusion", [&] {
    SheetParts parts;
    gp_Trsf start;
    start.SetTranslation(shift - gp_Vec(direction) * two);
    for (const Path& chain : chains) {
      const ChainWire wire = moved(chain_wire(chain), start);
      BRepPrimAPI_MakePrism prism(wire.wire, gp_Vec(direction) * (one + two));
      detail::build(prism);
      if (!prism.IsDone()) {
        throw std::runtime_error("the curves could not be extruded");
      }
      parts.add(prism.Shape());
      parts.name(prism, feature, wire);
    }
    return parts.shape("surface extrusion");
  });
}

ShapePtr extrude_leaning_sheet(const std::string& feature, const std::vector<Path>& chains, const gp_Vec& shift,
                               const gp_Dir& direction, double one, double two, const SheetTaper& taper) {
  detail::require_finite("the distance", one);
  detail::require_finite("the second distance", two);
  if (!(one + two > 0.0)) {
    throw std::invalid_argument("surface extrusion: the distances must add up to more than zero");
  }
  for (const double angle : {taper.one, taper.two}) {
    if (!(std::abs(angle) < kFullTurn / 4.0 - 1.0e-9)) {
      throw std::invalid_argument("the taper angle must lie between -90 and 90 degrees");
    }
  }
  if (taper.left.size() != chains.size()) {
    throw std::invalid_argument("each chain of curves needs the side its taper leans to");
  }
  const double cosine = taper.view.Dot(direction);
  if (std::abs(cosine) < 1.0e-6) {
    throw std::invalid_argument("the extrusion direction lies in the sketch plane");
  }
  return detail::run("surface extrusion", [&] {
    // Built upright, along the view or against it, to the heights the
    // direction reaches, and sheared along the direction where it slants.
    const bool against = cosine < 0.0;
    const gp_Dir up = against ? taper.view.Reversed() : taper.view;
    const double height = std::abs(cosine);
    const bool slants = height < 1.0 - 1.0e-12;
    SheetParts parts;
    for (std::size_t i = 0; i < chains.size(); ++i) {
      const double side = taper.left[i] ? 1.0 : -1.0;
      const double slope_one = side * std::tan(taper.one) / height;
      const double slope_two = -side * std::tan(taper.two) / height; // below the plane heights are negative
      std::vector<detail::LeaningSpan> spans;
      if (two > 0.0 && one > 0.0) {
        spans = {{-two * height, 0.0, slope_two}, {0.0, one * height, slope_one}};
      } else {
        spans.push_back({-two * height, one * height, one > 0.0 ? slope_one : slope_two});
      }
      ShapePtr walls = detail::leaning_walls(feature, chains[i], shift, taper.view, against, spans);
      if (slants) {
        const BRepAdaptor_Curve first(detail::model_edge(chains[i].front().curve));
        walls = detail::sheared_along(*walls, first.Value(first.FirstParameter()).Translated(shift), up, direction);
      }
      parts.add(walls->occt());
      for (int f = 0; f < walls->face_count(); ++f) {
        for (const std::string& name : walls->face_names(f)) {
          parts.name(walls->face(f), name);
        }
      }
    }
    return parts.shape("surface extrusion");
  });
}

ShapePtr revolve_sheet(const std::string& feature, const std::vector<Path>& chains, const gp_Ax1& axis,
                       double angle1, double angle2) {
  detail::require_finite("the angle", angle1);
  detail::require_finite("the second angle", angle2);
  const double total = angle1 + angle2;
  if (!(total > 0.0) || angle1 < 0.0 || angle2 < 0.0 || total > kFullTurn + 1.0e-9) {
    throw std::invalid_argument("surface revolution: the angles must not be negative and add up to "
                                "more than zero and at most a full turn");
  }
  return detail::run("surface revolution", [&] {
    SheetParts parts;
    gp_Trsf back;
    back.SetRotation(axis, -angle2);
    for (const Path& chain : chains) {
      const ChainWire wire = moved(chain_wire(chain), back);
      const bool full = total >= kFullTurn - 1.0e-9;
      const auto revol = full ? std::make_unique<BRepPrimAPI_MakeRevol>(wire.wire, axis)
                              : std::make_unique<BRepPrimAPI_MakeRevol>(wire.wire, axis, total);
      detail::build(*revol);
      if (!revol->IsDone()) {
        throw std::runtime_error("the curves could not be revolved");
      }
      parts.add(revol->Shape());
      parts.name(*revol, feature, wire);
    }
    return parts.shape("surface revolution");
  });
}

ShapePtr sweep_sheet(const std::string& feature, const std::vector<Path>& chains, const Path& path,
                     const gp_Pln& plane, double extent1, double extent2, SweepOrientation orientation,
                     const std::optional<gp_Dir>& binormal) {
  for (const double extent : {extent1, extent2}) {
    if (!(extent >= 0.0 && extent <= 1.0)) {
      throw std::invalid_argument("surface sweep: a fraction of the path must be between 0 and 1");
    }
  }
  if (!(extent1 + extent2 > 0.0)) {
    throw std::invalid_argument("surface sweep: the sweep covers none of the path");
  }
  if (binormal && orientation == SweepOrientation::Parallel) {
    throw std::invalid_argument("unsupported: a fixed binormal with parallel orientation");
  }
  // (mitcad#8093) Where open curves that keep their angle to the path turn back
  // in one of its bends: a sheet that is not sound is refused with that bend,
  // and a sound one says so.
  std::optional<detail::BendFold> fold;
  const auto built = [&] {
    return detail::run("surface sweep", [&] {
      const detail::Spine spine(detail::path_wire(path));
      const double length = spine.length();
      SheetParts parts;
      for (const Path& chain : chains) {
        const ChainWire wire = chain_wire(chain);
        // Where the path meets the curves' plane, nearest their start.
        const BRepAdaptor_Curve first(wire.edges.front().first);
        const double at = spine.locate(plane, first.Value(first.FirstParameter()));
        // On a closed path either way may run on over the path's start
        // (`to` past the length, `from` negative; mitcad#7001).
        const double after = spine.closed() ? length : length - at;
        const double before = spine.closed() ? length : at;
        const double to = at + extent1 * after;
        const double from = at - extent2 * before;
        const double back = spine.closed() && to > length ? length : 0.0;
        // The whole swept part, its joint at the curves too (a corner there
        // would turn the walls either way of the curves apart).
        if (binormal && to - from > 1.0e-9) {
          detail::require_binormal_frames(spine.part(from - back, to - back), *binormal);
        }
        if (!binormal && orientation == SweepOrientation::Perpendicular && to - from > 1.0e-9 &&
            !BRep_Tool::IsClosed(wire.wire)) {
          const detail::Spine swept(to - from >= length ? spine.wire() : spine.part(from - back, to - back));
          const double place = to - from >= length ? at : at - from;
          if (const std::optional<detail::BendFold> found = curves_fold(wire, swept, place, plane, path)) {
            detail::note_fold(fold, *found);
          }
        }
        // The path from the curves on, and back from them reversed; each
        // pipe shell starts at the curves.
        if (to - at > 1.0e-9) {
          const TopoDS_Wire ahead = spine.part(at, to);
          parts.add(pipe_of(wire, ahead, path, orientation, binormal, parts, feature));
        }
        if (at - from > 1.0e-9) {
          const TopoDS_Wire behind = TopoDS::Wire(spine.part(from, at).Reversed());
          parts.add(pipe_of(wire, behind, path, orientation, binormal, parts, feature));
        }
      }
      return parts.shape("surface sweep");
    });
  };
  ShapePtr sheet;
  try {
    sheet = built();
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error& error) {
    const std::string text = error.what();
    if (!fold || text.find("out of memory") != std::string::npos) {
      throw;
    }
    throw std::runtime_error(detail::fold_refusal("the sweep", "the profile", *fold, error_message(text)));
  }
  if (fold) {
    detail::note_folded(*sheet, "the sweep", "the profile", *fold);
  }
  return sheet;
}

ShapePtr sweep_sheet(const SweepSpec& spec, const std::vector<Path>& chains) {
  if (spec.rail.empty() && spec.rail2.empty() && spec.guide.empty() && spec.twist == 0.0 && spec.taper == 0.0 &&
      spec.scale == 1.0) {
    return sweep_sheet(spec.feature, chains, spec.path, gp_Pln(spec.frame.origin, spec.frame.normal()), spec.extent1,
                       spec.extent2, spec.orientation, spec.binormal);
  }
  // A fixed binormal (mitcad#6994) takes none of those options, as in a solid
  // sweep.
  if (spec.binormal) {
    throw std::invalid_argument(
        "unsupported: a fixed binormal with twists, tapers, guide rails, guide surfaces or parallel orientation");
  }
  return detail::run("surface sweep", [&] {
    std::vector<detail::SweptChain> wires;
    for (const Path& chain : chains) {
      const ChainWire wire = chain_wire(chain);
      wires.push_back({wire.wire, wire.edges});
    }
    SheetParts parts;
    const std::vector<ShapePtr> swept = detail::swept_walls(spec, wires);
    for (const ShapePtr& walls : swept) {
      parts.add(walls->occt());
      for (int k = 0; k < walls->face_count(); ++k) {
        for (const std::string& name : walls->face_names(k)) {
          parts.name(walls->face(k), name);
        }
      }
    }
    ShapePtr sheet = parts.shape("surface sweep");
    // (mitcad#7065) A closed chain whose walls pass through themselves.
    for (const ShapePtr& walls : swept) {
      sheet->copy_notes(*walls);
    }
    return sheet;
  });
}

ShapePtr loft_sheet(const std::string& feature, const std::vector<Path>& sections, bool ruled, bool closed,
                    bool merge_tangent) {
  if (sections.size() < 2) {
    throw std::invalid_argument("surface loft: two or more sections are needed");
  }
  return detail::run("surface loft", [&] {
    std::vector<ChainWire> wires;
    for (const Path& section : sections) {
      wires.push_back(chain_wire(section));
    }
    const bool open = !BRep_Tool::IsClosed(wires.front().wire);
    for (const ChainWire& wire : wires) {
      if (BRep_Tool::IsClosed(wire.wire) == open) {
        throw std::invalid_argument("surface loft: the sections must be all open or all closed");
      }
    }
    // Tangent Edges: Merge (mitcad#2162): each chain's runs of tangent
    // curves joined; chains that each became one smooth closed edge start
    // at corresponding points and loft as they are.
    bool aligned = false;
    if (merge_tangent) {
      std::vector<detail::MergeSection> merging;
      for (const ChainWire& wire : wires) {
        detail::MergeSection one;
        one.named.wire = wire.wire;
        one.named.edges = wire.edges;
        merging.push_back(std::move(one));
      }
      aligned = detail::merge_tangent_edges(merging);
      for (std::size_t i = 0; i < wires.size(); ++i) {
        wires[i].wire = merging[i].named.wire;
        wires[i].edges = merging[i].named.edges;
      }
    }
    // Closed sections on planes at an angle (mitcad#3154): matched here,
    // the same way round about their planes' normals turned along the way
    // between them, where OCCT's matching could pair them mirrored. The
    // first wire stays as it is (its edges name the faces).
    if (!aligned && !open) {
      std::vector<TopoDS_Wire> closed_wires;
      for (const ChainWire& wire : wires) {
        closed_wires.push_back(wire.wire);
      }
      if (detail::align_closed_sections(closed_wires)) {
        aligned = true;
        for (std::size_t i = 0; i < wires.size(); ++i) {
          wires[i].wire = closed_wires[i];
        }
      }
    }
    // Thin curved strips and others the kernel cannot match: at their
    // corners (mitcad#7369, loft_corners.hpp).
    if (!aligned && !open) {
      std::vector<detail::SkinSection> skin(wires.size());
      for (std::size_t i = 0; i < wires.size(); ++i) {
        skin[i].shape = wires[i].wire;
      }
      const detail::SectionPairing pairing = detail::pair_at_corners(skin, "section");
      if (!pairing.wires.empty()) {
        aligned = true;
        for (std::size_t i = 0; i < wires.size(); ++i) {
          wires[i].wire = pairing.wires[i];
        }
      } else if (!pairing.corners.empty()) {
        aligned = true;
        detail::NamedWire names;
        names.wire = wires.front().wire;
        names.edges = wires.front().edges;
        detail::SkinExtra extra;
        extra.matches = pairing.corners;
        const detail::PointMatched matched = detail::matched_at_points(skin, names, extra, false);
        for (std::size_t i = 0; i < wires.size(); ++i) {
          wires[i].wire = TopoDS::Wire(matched.sections[i]);
        }
        wires.front().edges = matched.named.edges;
      }
    }
    const bool met = open && join_meeting_ends(wires, Precision::Confusion());
    BRepOffsetAPI_ThruSections loft(false, ruled, 1.0e-6);
    loft.CheckCompatibility(!aligned);
    for (const ChainWire& wire : wires) {
      loft.AddWire(wire.wire);
    }
    if (closed) {
      loft.AddWire(wires.front().wire);
    }
    detail::build(loft);
    if (!loft.IsDone()) {
      throw std::runtime_error("the sections could not be lofted");
    }
    std::vector<std::pair<TopoDS_Shape, std::string>> named;
    for (const auto& [edge, curve] : wires.front().edges) {
      const TopoDS_Shape face = loft.GeneratedFace(edge);
      if (!face.IsNull()) {
        named.emplace_back(face, face_name(feature, "side", curve));
      }
    }
    SheetParts parts;
    parts.add(met ? with_meeting_points(loft.Shape(), named) : loft.Shape());
    for (const auto& [face, name] : named) {
      parts.name(face, name);
    }
    return parts.shape("surface loft");
  });
}

ShapePtr helix_sheet(const std::string& feature, const std::vector<Path>& chains, const gp_Ax1& axis, double pitch,
                     double revolutions, bool left_handed, const HelixSheetOptions& options) {
  detail::require_positive("helix pitch", pitch);
  detail::require_positive("helix revolutions", revolutions);
  detail::require_finite("helix growth", options.growth);
  bool ends = false;
  for (const double end : {options.start_flat, options.start_transition, options.end_transition, options.end_flat}) {
    detail::require_finite("helix end angle", end);
    if (end < 0.0) {
      throw std::invalid_argument("the helix's end angles must not be negative");
    }
    ends = ends || end > 0.0;
  }
  return detail::run("surface helix", [&] {
    SheetParts parts;
    const gp_Dir up = axis.Direction();
    for (const Path& chain : chains) {
      const ChainWire wire = chain_wire(chain);
      if (options.growth != 0.0 || ends) {
        // A growth or ends: the solid helix's motion (mitcad#1797).
        HelixSweepSpec spec;
        spec.feature = feature;
        spec.axis = axis;
        spec.pitch = pitch;
        spec.revolutions = revolutions;
        spec.left_handed = left_handed;
        spec.growth = options.growth;
        spec.start_flat = options.start_flat;
        spec.start_transition = options.start_transition;
        spec.end_transition = options.end_transition;
        spec.end_flat = options.end_flat;
        const detail::ScrewedWire swept = detail::screwed_wire(wire.wire, spec);
        parts.add(swept.shape);
        for (const auto& [edge, faces] : swept.faces) {
          for (const auto& [own, curve] : wire.edges) {
            if (own.IsSame(edge)) {
              for (const TopoDS_Shape& face : faces) {
                parts.name(face, face_name(feature, "side", curve));
              }
            }
          }
        }
        continue;
      }
      // A helix through the curves' middle: with the axis as the fixed
      // binormal every helix of the axis and pitch moves the curves alike,
      // by the screw motion (as the solid helix's profiles move).
      Bnd_Box box;
      BRepBndLib::Add(wire.wire, box);
      if (box.IsVoid()) {
        throw std::invalid_argument("surface helix: a chain has no extent");
      }
      const gp_Pnt middle((box.CornerMin().XYZ() + box.CornerMax().XYZ()) / 2.0);
      const gp_Vec offset(axis.Location(), middle);
      double along = offset.Dot(gp_Vec(up));
      const gp_Vec radial = offset - gp_Vec(up) * along;
      double radius = radial.Magnitude();
      gp_Dir x = detail::any_normal(up);
      const bool centered = radius <= Precision::Confusion();
      if (!centered) {
        x = gp_Dir(radial);
      } else {
        radius = 1.0;
      }
      // (mitcad#7890) Curves about the axis, or close to it on a steep helix,
      // are moved along a wider one (detail::kSteepHelix). It starts where
      // OCCT places the curves on it: for curves in a plane square to the axis
      // anywhere in that plane, for a straight chain, which lies in no one
      // plane, on the chain itself.
      const double rise = pitch / kFullTurn;
      const bool steep = radius < detail::kSteepHelix * rise;
      if (centered || steep) {
        const ChainPlace place = place_of(wire, axis);
        if (place.straight) {
          const gp_Vec to_far(axis.Location(), place.farthest);
          const double height = to_far.Dot(gp_Vec(up));
          const gp_Vec out = to_far - gp_Vec(up) * height;
          if (out.Magnitude() > (centered ? Precision::Confusion() : radius)) {
            along = height;
            radius = out.Magnitude();
            x = gp_Dir(out);
          }
        } else if (place.level && steep) {
          radius = rise;
        }
      }
      gp_Ax3 axes(axis.Location().Translated(gp_Vec(up) * along), up, x);
      if (left_handed) {
        axes.YReverse();
      }
      // On the unrolled cylinder the helix is a line: a turn rises a pitch.
      const occ::handle<Geom_Surface> surface = new Geom_CylindricalSurface(axes, radius);
      const gp_Vec2d step(kFullTurn, pitch);
      const occ::handle<Geom2d_Line> line = new Geom2d_Line(gp_Pnt2d(0.0, 0.0), gp_Dir2d(step));
      BRepBuilderAPI_MakeEdge helix(line, surface, 0.0, revolutions * step.Magnitude());
      if (!helix.IsDone()) {
        throw std::runtime_error("surface helix: the helix could not be built");
      }
      TopoDS_Edge edge = helix.Edge();
      const int samples = std::max(32, static_cast<int>(std::ceil(revolutions * 32.0)));
      BRepLib::BuildCurves3d(edge, 1.0e-7, GeomAbs_C1, 14, samples);
      const TopoDS_Wire spine = BRepBuilderAPI_MakeWire(edge).Wire();
      BRepOffsetAPI_MakePipeShell pipe(spine);
      pipe.SetTolerance(1.0e-6, 1.0e-6, 1.0e-2);
      // Pieces for all the turns, as the solid helix's (mitcad#7890).
      detail::PipeMode mode;
      mode.kind = detail::PipeMode::Kind::Binormal;
      mode.binormal = up;
      const bool many_turns = detail::allow_turns(mode, revolutions, detail::kHelixFit);
      detail::set_mode(pipe, mode);
      pipe.Add(wire.wire, false, false);
      detail::build(pipe);
      if (!pipe.IsDone()) {
        throw std::runtime_error("the curves could not be moved along the helix");
      }
      if (many_turns && !(pipe.ErrorOnSurface() <= mode.fit_within)) {
        throw std::runtime_error(detail::kHelixTooLong);
      }
      parts.add(pipe.Shape());
      parts.name(pipe, feature, wire);
    }
    return parts.shape("surface helix");
  });
}

} // namespace mitcad::geometry
