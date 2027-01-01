// SPDX-License-Identifier: MIT
#include "mitcad/geometry/surface_edits.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <iomanip>
#include <limits>
#include <memory>
#include <optional>
#include <set>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepExtrema_SupportType.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_Face.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "measured_distance.hpp"
#include "mitcad/geometry/surfaces.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "moved_seams.hpp"
#include "spine.hpp"
#include "split_pieces.hpp"
#include "surface_groups.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kTolerance = 1.0e-6;
// Faces sewn after an untrim in place.
constexpr double kSewing = 1.0e-4;

// The faces of the shape grouped into the pieces that hang together
// through shared edges (not through an edge on the cutting tool, at most
// `within` from it, which parts the faces at it), in the faces' order of TopExp.
std::vector<std::vector<TopoDS_Shape>> connected_faces(const TopoDS_Shape& shape, const TopoDS_Shape& cutter,
                                                       double within = 1.0e-5) {
  detail::DistanceTo to_cutter(cutter);
  return detail::joined_faces(shape, [&](const TopoDS_Edge& edge, const NCollection_List<TopoDS_Shape>&) {
    // The cut: an edge on the cutting tool parts the faces at it.
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt middle = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
    const BRepExtrema_DistShapeShape& gap = to_cutter.measure(middle);
    return gap.IsDone() && gap.Value() <= within;
  });
}

using detail::shell_of;

// How near the body a curve on it must lie (mm): the import's geometric
// tolerance (mitcad#224), as Offset Curve's source must lie on its face.
constexpr double kOnSurface = 1.0e-2;
// The places of each curve measured against the body.
constexpr int kSamples = 24;

// A number in an error's detail for agents.
std::string number_text(double value) {
  std::ostringstream out;
  out << std::setprecision(6) << value;
  return out.str();
}

// Curves lying on a body (a curve feature's curve, mitcad#5358): their
// edges, the tolerance they were given and the lengthening of open chains.
struct OnSurface {
  std::vector<TopoDS_Shape> edges;
  // The largest tolerance of the edges: how far a curve is from the body.
  double tolerance = kTolerance;
};

// The line from `point` (an open chain's free end on the body) along the
// surface in the direction `outward` (the chain's tangent there, away from
// it) to the boundary of the face the end lies inside: a line in the face's
// parameters along the tangent, out to the face's parameter box, which the
// general fuse cuts where it leaves the face. None when the end lies on the
// face's boundary already (on an edge or a vertex of the body) or the
// surface has no direction there (a pole).
std::optional<TopoDS_Edge> lengthened(const TopoDS_Shape& body, const gp_Pnt& point, const gp_Vec& outward) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Shape(), body);
  if (!distance.IsDone() || distance.NbSolution() < 1) {
    return std::nullopt;
  }
  for (int i = 1; i <= distance.NbSolution(); ++i) {
    if (distance.SupportTypeShape2(i) != BRepExtrema_IsInFace) {
      return std::nullopt; // on the boundary: it reaches it
    }
  }
  const TopoDS_Face face = TopoDS::Face(distance.SupportOnShape2(1));
  double u = 0.0;
  double v = 0.0;
  distance.ParOnFaceS2(1, u, v);
  const BRepAdaptor_Surface surface(face);
  gp_Pnt at;
  gp_Vec du;
  gp_Vec dv;
  surface.D1(u, v, at, du, dv);
  // The tangent in the face's parameters: the least-squares (su, sv) with
  // su du + sv dv nearest the tangent.
  const double a = du.Dot(du);
  const double b = du.Dot(dv);
  const double c = dv.Dot(dv);
  const double det = a * c - b * b;
  if (!(det > 1.0e-12 * a * c)) {
    return std::nullopt;
  }
  const double ru = outward.Dot(du);
  const double rv = outward.Dot(dv);
  double su = (c * ru - b * rv) / det;
  double sv = (a * rv - b * ru) / det;
  const double length = std::hypot(su, sv);
  if (!(length > 1.0e-12)) {
    return std::nullopt;
  }
  su /= length;
  sv /= length;
  double umin = 0.0;
  double umax = 0.0;
  double vmin = 0.0;
  double vmax = 0.0;
  BRepTools::UVBounds(face, umin, umax, vmin, vmax);
  // A periodic direction the face spans whole (a full cylinder) bounds
  // nothing: half a turn each way at most.
  if (surface.IsUPeriodic() && umax - umin >= surface.UPeriod() - 1.0e-9) {
    umin = u - surface.UPeriod() / 2.0;
    umax = u + surface.UPeriod() / 2.0;
  }
  if (surface.IsVPeriodic() && vmax - vmin >= surface.VPeriod() - 1.0e-9) {
    vmin = v - surface.VPeriod() / 2.0;
    vmax = v + surface.VPeriod() / 2.0;
  }
  double reach = std::numeric_limits<double>::infinity();
  if (su > 1.0e-12) {
    reach = std::min(reach, (umax - u) / su);
  } else if (su < -1.0e-12) {
    reach = std::min(reach, (umin - u) / su);
  }
  if (sv > 1.0e-12) {
    reach = std::min(reach, (vmax - v) / sv);
  } else if (sv < -1.0e-12) {
    reach = std::min(reach, (vmin - v) / sv);
  }
  if (!std::isfinite(reach) || !(reach > 1.0e-9)) {
    return std::nullopt;
  }
  const occ::handle<Geom2d_Line> line = new Geom2d_Line(gp_Pnt2d(u, v), gp_Dir2d(su, sv));
  BRepBuilderAPI_MakeEdge make(occ::handle<Geom2d_Curve>(line), BRep_Tool::Surface(face), 0.0, reach);
  if (!make.IsDone()) {
    return std::nullopt;
  }
  TopoDS_Edge edge = make.Edge();
  if (!BRepLib::BuildCurves3d(edge)) {
    return std::nullopt;
  }
  return edge;
}

// The lengthening of an open chain (its wire) at its free ends along the
// surface (lengthened()); none for a closed chain. Each line's start is
// given `tolerance`, so that the general fuse joins it to the chain's end.
std::vector<TopoDS_Shape> extensions(const TopoDS_Shape& body, const TopoDS_Wire& wire, double tolerance) {
  std::vector<TopoDS_Shape> made;
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(wire, first, last);
  if (first.IsNull() || last.IsNull() || first.IsSame(last) ||
      BRep_Tool::Pnt(first).Distance(BRep_Tool::Pnt(last)) <= tolerance) {
    return made;
  }
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> ancestors;
  TopExp::MapShapesAndAncestors(wire, TopAbs_VERTEX, TopAbs_EDGE, ancestors);
  BRep_Builder builder;
  for (const TopoDS_Vertex& end : {first, last}) {
    const int index = ancestors.FindIndex(end);
    if (index == 0 || ancestors.FindFromIndex(index).IsEmpty()) {
      continue;
    }
    const TopoDS_Edge edge = TopoDS::Edge(ancestors.FindFromIndex(index).First());
    const BRepAdaptor_Curve curve(edge);
    const double t = BRep_Tool::Parameter(end, edge);
    gp_Pnt point;
    gp_Vec tangent;
    curve.D1(t, point, tangent);
    // Away from the chain: back along the curve at its start.
    if (std::abs(t - curve.FirstParameter()) < std::abs(t - curve.LastParameter())) {
      tangent.Reverse();
    }
    if (!(tangent.Magnitude() > 1.0e-12)) {
      continue;
    }
    if (const std::optional<TopoDS_Edge> line = lengthened(body, point, tangent)) {
      const TopoDS_Vertex start = TopExp::FirstVertex(*line);
      if (BRep_Tool::Tolerance(start) < tolerance) {
        builder.UpdateVertex(start, tolerance);
      }
      made.push_back(*line);
    }
  }
  return made;
}

// The chains' edges that lie on the body, each with its tolerance (and its
// vertices') widened to how far its curve is from the body, so that the
// general fuse finds it on the faces; with `extend` the lines that lengthen
// open chains along the surface (extensions()). Throws in words when a
// curve is farther than kOnSurface from the body. The edges are the
// chains' own, made here; the body is not changed.
OnSurface curves_on_surface(const TopoDS_Shape& body, const std::vector<Path>& chains, bool extend) {
  if (chains.empty()) {
    throw std::invalid_argument("no curves to cut with");
  }
  OnSurface on;
  BRep_Builder builder;
  std::vector<TopoDS_Wire> wires;
  detail::DistanceTo to_body(body);
  for (const Path& chain : chains) {
    const TopoDS_Wire wire = detail::path_wire(chain);
    for (TopExp_Explorer it(wire, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      const BRepAdaptor_Curve curve(edge);
      double gap = 0.0;
      gp_Pnt worst = curve.Value(curve.FirstParameter());
      for (int i = 0; i <= kSamples; ++i) {
        const double t =
            curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * i / kSamples;
        const gp_Pnt p = curve.Value(t);
        const BRepExtrema_DistShapeShape& distance = to_body.measure(p);
        if (!distance.IsDone()) {
          throw std::runtime_error("the curve could not be measured against the surface");
        }
        if (distance.Value() > gap) {
          gap = distance.Value();
          worst = p;
        }
      }
      if (gap > kOnSurface) {
        throw std::invalid_argument(placed_error("the curve does not lie on the surface: pick a curve drawn on it",
                                                 "the curve is " + number_text(gap) +
                                                     " mm from the surface; it must lie within " +
                                                     number_text(kOnSurface) + " mm of it",
                                                 {point_place(worst)}));
      }
      const double tolerance = std::max(BRep_Tool::Tolerance(edge), 1.5 * gap);
      if (tolerance > BRep_Tool::Tolerance(edge)) {
        builder.UpdateEdge(edge, tolerance);
      }
      for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
        const TopoDS_Vertex& vertex = TopoDS::Vertex(v.Current());
        if (BRep_Tool::Tolerance(vertex) < tolerance) {
          builder.UpdateVertex(vertex, tolerance);
        }
      }
      on.tolerance = std::max(on.tolerance, tolerance);
      on.edges.push_back(edge);
    }
    wires.push_back(wire);
  }
  if (extend) {
    for (const TopoDS_Wire& wire : wires) {
      for (const TopoDS_Shape& line : extensions(body, wire, on.tolerance)) {
        on.edges.push_back(line);
      }
    }
  }
  return on;
}

// The one shape a general fuse's compound holds, else the compound.
TopoDS_Shape single(const TopoDS_Shape& shape) {
  if (shape.ShapeType() != TopAbs_COMPOUND) {
    return shape;
  }
  TopoDS_Iterator it(shape);
  if (!it.More()) {
    return shape;
  }
  const TopoDS_Shape first = it.Value();
  it.Next();
  return it.More() ? shape : first;
}

// The curves' wires swept both ways along the direction past the body, a
// wall for each chain.
std::vector<TopoDS_Shape> curve_cutter(const TrimInput& input, const Shape& body) {
  const Bnd_Box box = detail::box_of(body.occt());
  const double reach = std::sqrt(box.SquareExtent()) + 1.0;
  std::vector<TopoDS_Shape> walls;
  for (const Path& chain : input.chains) {
    gp_Trsf back;
    back.SetTranslation(gp_Vec(input.direction) * -reach);
    const TopoDS_Shape moved = BRepBuilderAPI_Transform(detail::path_wire(chain), back, true).Shape();
    BRepPrimAPI_MakePrism prism(moved, gp_Vec(input.direction) * (2.0 * reach));
    detail::build(prism);
    if (!prism.IsDone()) {
      throw std::runtime_error("trim: the curves could not be swept into a cutting tool");
    }
    walls.push_back(prism.Shape());
  }
  if (walls.empty()) {
    throw std::invalid_argument("trim: no curves to trim with");
  }
  return walls;
}

} // namespace

ShapePtr trim_surface(const Shape& body, const TrimInput& input, const std::vector<gp_Pnt>& keep) {
  detail::require_surfaces(body.occt(), "trim");
  if (TopExp_Explorer(body.occt(), TopAbs_SOLID).More()) {
    throw std::invalid_argument("trim: the body is a solid; trim cuts surface bodies");
  }
  if (!input.keep_all && keep.empty()) {
    throw std::invalid_argument("trim: no point picks the pieces to keep");
  }
  // The trim of `target` by `with`'s tool or curves.
  const auto trim_once = [&keep](const Shape& target, const TrimInput& with) -> ShapePtr {
    // Each chain's wall, or each part of a body tool, a tool of its own:
    // crossing curves each cut (mitcad#4456). Curves on the surface cut it
    // where they lie, each edge a tool (mitcad#5358).
    const std::optional<OnSurface> on =
        with.on_surface ? std::optional<OnSurface>(curves_on_surface(target.occt(), with.chains, with.extend))
                        : std::nullopt;
    std::vector<TopoDS_Shape> cutters;
    // The tool's faces (the curves' edges), which tell the cuts it makes.
    std::vector<TopoDS_Shape> cutting;
    if (on) {
      cutters = on->edges;
      cutting = on->edges;
    } else if (with.tool) {
      const detail::Cutter made = detail::make_cutter(*with.tool, detail::box_of(target.occt()), with.extend);
      cutters = made.parts;
      cutting = made.faces;
    } else {
      cutters = curve_cutter(with, target);
      for (const TopoDS_Shape& wall : cutters) {
        for (TopExp_Explorer face(wall, TopAbs_FACE); face.More(); face.Next()) {
          cutting.push_back(face.Current());
        }
      }
    }
    BRepAlgoAPI_Splitter splitter;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(target.occt());
    splitter.SetArguments(arguments);
    splitter.SetTools(detail::tool_list(cutters));
    splitter.SetNonDestructive(true);
    detail::build(splitter);
    if (!splitter.IsDone() || splitter.HasErrors()) {
      throw std::runtime_error("trim: the surface could not be cut");
    }
    detail::FaceNamer namer(splitter.Shape());
    namer.carry(splitter, target);
    namer.finish();
    const ShapePtr all = namer.shape();
    const double within = on ? std::max(detail::kOnTool, 2.0 * on->tolerance) : detail::kOnTool;
    // Pieces picked by points are grouped as older designs have them.
    const std::vector<std::vector<TopoDS_Shape>> pieces =
        with.keep_all ? detail::divided_sheets(splitter, target.occt(), all->occt(), cutting, within)
                      : connected_faces(all->occt(), detail::compound_or_single(cutters), within);
    if (pieces.size() < 2) {
      if (on) {
        throw std::invalid_argument(
            "trim: " + placed_error("the curve does not cut the surface apart: it must run across it from boundary "
                                    "to boundary or close on itself",
                                    "the curve on the surface does not cut it apart"));
      }
      throw std::invalid_argument("trim: the tool does not cut the surface apart");
    }
    std::set<std::size_t> kept;
    if (with.keep_all) {
      for (std::size_t i = 0; i < pieces.size(); ++i) {
        kept.insert(kept.end(), i);
      }
    } else {
      // The piece nearest each point.
      for (const gp_Pnt& point : keep) {
        const TopoDS_Shape vertex = BRepBuilderAPI_MakeVertex(point).Shape();
        double best = std::numeric_limits<double>::infinity();
        std::size_t nearest = 0;
        for (std::size_t i = 0; i < pieces.size(); ++i) {
          BRepExtrema_DistShapeShape distance(vertex, detail::compound_or_single(pieces[i]));
          if (distance.IsDone() && distance.Value() < best) {
            best = distance.Value();
            nearest = i;
          }
        }
        kept.insert(nearest);
      }
    }
    std::vector<TopoDS_Shape> parts;
    std::vector<Shape::NamedFace> named;
    std::vector<Shape::NamedOpenEdge> open = all->named_open_edges();
    if (with.keep_all) {
      // Each piece a sheet of its own, with the cut as its own boundary, as
      // the piece alone has it: on shared edges the pieces would still hang
      // together (connected_pieces()).
      open.clear();
      for (const std::size_t i : kept) {
        const detail::OwnSheet sheet = detail::own_sheet(*all, pieces[i]);
        parts.push_back(sheet.shape);
        named.insert(named.end(), sheet.faces.begin(), sheet.faces.end());
        open.insert(open.end(), sheet.open_edges.begin(), sheet.open_edges.end());
      }
    } else {
      for (const std::size_t i : kept) {
        parts.push_back(shell_of(pieces[i]));
        for (const TopoDS_Shape& face : pieces[i]) {
          named.push_back({face, all->names_of_face(face)});
        }
      }
    }
    auto trimmed = std::make_shared<Shape>(detail::compound_or_single(parts), named);
    trimmed->set_open_edge_names(open);
    detail::require_valid(trimmed->occt(), "trim");
    return trimmed;
  };
  return detail::run("trim", [&] {
    // (mitcad#5417) A trim that fails or whose result is invalid is made
    // again on the body and the tool body with their faces that lie across
    // their surface's seam line turned off it (moved_seams.hpp's
    // patches_turned_off_seams): a cap of a cone cut out of a larger cap,
    // the small cap's closed edge starting beside the cone's seam line and
    // crossing it partway along, left the ring's two loops crossing.
    return detail::with_patches_turned_on_failure(
        [&] { return trim_once(body, input); },
        [&]() -> std::optional<ShapePtr> {
          const ShapePtr turned = detail::patches_turned_off_seams(body);
          std::optional<TrimInput> again;
          if (input.tool && input.tool->shape) {
            if (ShapePtr tool = detail::patches_turned_off_seams(*input.tool->shape)) {
              again = input;
              again->tool->shape = std::move(tool);
            }
          }
          if (!turned && !again) {
            return std::nullopt;
          }
          return trim_once(turned ? *turned : body, again ? *again : input);
        });
  });
}

ShapePtr untrim_surface(const std::string& feature, const Shape& body, const std::string& face, bool holes,
                        bool outer, bool in_place) {
  if (!holes && !outer) {
    throw std::invalid_argument("untrim: nothing to restore (neither holes nor the outer boundary)");
  }
  detail::require_surfaces(body.occt(), "untrim");
  return detail::run("untrim", [&] {
    const ShapePtr copy = detail::working_copy(body);
    const std::vector<int> found = detail::resolve_faces(*copy, {face}, "face");
    if (found.size() != 1) {
      const std::string pieces = " is in " + std::to_string(found.size()) + " pieces; name one piece";
      throw std::invalid_argument(face_error(face, "untrim: the face" + pieces, "untrim: face " + face + pieces));
    }
    const TopoDS_Face& original = copy->face(found.front());
    TopLoc_Location location;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(original, location);
    if (surface.IsNull()) {
      throw std::invalid_argument("untrim: the face has no surface");
    }
    const TopoDS_Face forward = TopoDS::Face(original.Oriented(TopAbs_FORWARD));
    const TopoDS_Wire outer_wire = BRepTools::OuterWire(forward);
    std::vector<TopoDS_Wire> inner;
    for (TopExp_Explorer w(forward, TopAbs_WIRE); w.More(); w.Next()) {
      if (!w.Current().IsSame(outer_wire)) {
        inner.push_back(TopoDS::Wire(w.Current()));
      }
    }
    TopoDS_Face result;
    if (outer) {
      double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
      surface->Bounds(u1, u2, v1, v2);
      double fu1 = 0, fu2 = 0, fv1 = 0, fv2 = 0;
      BRepTools::UVBounds(forward, fu1, fu2, fv1, fv2);
      // A surface without bounds (a plane, a cylinder's length) stops at
      // the face's span; a periodic one goes once round.
      if (!std::isfinite(u1) || !std::isfinite(u2) || std::abs(u2 - u1) > 1.0e9) {
        u1 = fu1;
        u2 = fu2;
      }
      if (!std::isfinite(v1) || !std::isfinite(v2) || std::abs(v2 - v1) > 1.0e9) {
        v1 = fv1;
        v2 = fv2;
      }
      BRepBuilderAPI_MakeFace make(surface, u1, u2, v1, v2, kTolerance);
      if (!make.IsDone()) {
        throw std::runtime_error("untrim: the surface's bounds make no face");
      }
      if (!holes) {
        // The holes as the face had them (on the face's surface, the
        // face's location taken off), their orientation healed.
        for (const TopoDS_Wire& wire : inner) {
          make.Add(TopoDS::Wire(wire.Moved(location.Inverted())));
        }
      }
      ShapeFix_Face fix(make.Face());
      fix.Perform();
      result = fix.Face();
      result.Location(location);
    } else {
      // The face of its outer wire alone.
      BRepBuilderAPI_MakeFace make(surface, TopoDS::Wire(outer_wire.Moved(location.Inverted())), true);
      if (!make.IsDone()) {
        throw std::runtime_error("untrim: the outer boundary makes no face");
      }
      result = make.Face();
      result.Location(location);
    }
    if (original.Orientation() == TopAbs_REVERSED) {
      result.Reverse();
    }
    if (!in_place) {
      const ShapePtr untrimmed = std::make_shared<Shape>(
          shell_of({result}),
          std::vector<Shape::NamedFace>{{result, {face_name(feature, "untrim", detail::primary_name(*copy, found.front()))}}});
      detail::require_valid(untrimmed->occt(), "untrim");
      return untrimmed;
    }
    std::vector<TopoDS_Shape> parts;
    std::vector<Shape::NamedFace> named;
    for (int f = 0; f < body.face_count(); ++f) {
      const TopoDS_Shape part = f == found.front() ? TopoDS_Shape(result) : TopoDS_Shape(body.face(f));
      parts.push_back(part);
      named.push_back({part, body.face_names(f)});
    }
    const Shape faces(detail::compound_or_single(parts), named);
    return stitch({&faces}, kSewing);
  });
}

std::pair<ShapePtr, std::vector<ShapePtr>> unstitch(const Shape& body, const std::vector<std::string>& faces) {
  detail::require_surfaces(body.occt(), "unstitch");
  return detail::run("unstitch", [&] {
    std::vector<int> picked;
    if (faces.empty()) {
      for (int f = 0; f < body.face_count(); ++f) {
        picked.push_back(f);
      }
    } else {
      picked = detail::resolve_faces(body, faces);
    }
    std::vector<ShapePtr> apart;
    for (const int f : picked) {
      const detail::InputCopy copy(body.face(f));
      const TopoDS_Shape face = copy.shape();
      apart.push_back(std::make_shared<Shape>(shell_of({face}),
                                              std::vector<Shape::NamedFace>{{face, body.face_names(f)}}));
    }
    // What is left, shell by shell of the body, copied together.
    std::vector<TopoDS_Shape> shells;
    std::vector<int> left;
    ShapeMap placed;
    for (TopExp_Explorer s(body.occt(), TopAbs_SHELL); s.More(); s.Next()) {
      std::vector<TopoDS_Shape> kept;
      for (TopExp_Explorer f(s.Current(), TopAbs_FACE); f.More(); f.Next()) {
        placed.Add(f.Current());
        const int index = body.face_index(f.Current());
        if (std::find(picked.begin(), picked.end(), index) == picked.end()) {
          kept.push_back(f.Current());
          left.push_back(index);
        }
      }
      if (!kept.empty()) {
        shells.push_back(shell_of(kept));
      }
    }
    for (TopExp_Explorer f(body.occt(), TopAbs_FACE); f.More(); f.Next()) {
      const int index = body.face_index(f.Current());
      if (!placed.Contains(f.Current()) && std::find(picked.begin(), picked.end(), index) == picked.end()) {
        shells.push_back(f.Current());
        left.push_back(index);
      }
    }
    ShapePtr rest;
    if (!shells.empty()) {
      const detail::InputCopy copy(detail::compound_or_single(shells));
      std::vector<Shape::NamedFace> named;
      for (const int f : left) {
        named.push_back({copy.of(body.face(f)), body.face_names(f)});
      }
      rest = std::make_shared<Shape>(copy.shape(), named);
    }
    return std::make_pair(rest, apart);
  });
}

ShapePtr reverse_faces(const Shape& body, const std::vector<std::string>& faces) {
  detail::require_surfaces(body.occt(), "reverse normal");
  if (TopExp_Explorer(body.occt(), TopAbs_SOLID).More()) {
    throw std::invalid_argument("reverse normal: the body is a solid; its faces point out of its material");
  }
  return detail::run("reverse normal", [&] {
    std::vector<int> picked;
    if (faces.empty()) {
      for (int f = 0; f < body.face_count(); ++f) {
        picked.push_back(f);
      }
    } else {
      picked = detail::resolve_faces(body, faces);
    }
    const detail::InputCopy copy(body.occt());
    const auto turned = [&](const TopoDS_Shape& face) {
      const int index = body.face_index(face);
      const TopoDS_Shape mine = copy.of(face);
      return std::find(picked.begin(), picked.end(), index) != picked.end() ? mine.Reversed() : mine;
    };
    std::vector<TopoDS_Shape> parts;
    std::vector<Shape::NamedFace> named;
    ShapeMap placed;
    for (TopExp_Explorer s(body.occt(), TopAbs_SHELL); s.More(); s.Next()) {
      std::vector<TopoDS_Shape> shell;
      for (TopExp_Explorer f(s.Current(), TopAbs_FACE); f.More(); f.Next()) {
        placed.Add(f.Current());
        const TopoDS_Shape face = turned(f.Current());
        shell.push_back(face);
        named.push_back({face, body.names_of_face(f.Current())});
      }
      parts.push_back(shell_of(shell));
    }
    for (TopExp_Explorer f(body.occt(), TopAbs_FACE); f.More(); f.Next()) {
      if (!placed.Contains(f.Current())) {
        const TopoDS_Shape face = turned(f.Current());
        parts.push_back(face);
        named.push_back({face, body.names_of_face(f.Current())});
      }
    }
    return std::make_shared<Shape>(detail::compound_or_single(parts), named);
  });
}

ShapePtr split_faces_along_curves(const Shape& body, const std::vector<std::string>& faces,
                                  const std::vector<Path>& chains, bool extend) {
  detail::require_surfaces(body.occt(), "split faces");
  const std::vector<int> chosen = detail::resolve_faces(body, faces, "faces to split");
  return detail::run("split faces", [&] {
    const OnSurface on = curves_on_surface(body.occt(), chains, extend);
    BRep_Builder builder;
    TopoDS_Compound targets;
    builder.MakeCompound(targets);
    for (const int f : chosen) {
      builder.Add(targets, body.face(f));
    }
    // The curves cut where they cross the faces' edges; their parts on the
    // faces to split are the tools, so that other faces stay whole.
    BRepAlgoAPI_Splitter clip;
    clip.SetArguments(detail::tool_list(on.edges));
    NCollection_List<TopoDS_Shape> clipTools;
    clipTools.Append(targets);
    clip.SetTools(clipTools);
    clip.SetNonDestructive(true);
    detail::build(clip);
    if (!clip.IsDone() || clip.HasErrors()) {
      throw std::runtime_error("split faces: the curve could not be cut at the faces' edges");
    }
    std::vector<TopoDS_Shape> parts;
    const double within = std::max(1.0e-5, 2.0 * on.tolerance);
    detail::DistanceTo to_targets(targets);
    for (TopExp_Explorer it(clip.Shape(), TopAbs_EDGE); it.More(); it.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(it.Current()));
      const gp_Pnt middle = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
      const BRepExtrema_DistShapeShape& gap = to_targets.measure(middle);
      if (gap.IsDone() && gap.Value() <= within) {
        parts.push_back(it.Current());
      }
    }
    if (parts.empty()) {
      throw std::invalid_argument(
          placed_error("the curve does not lie on the faces to split",
                       "no part of the curve lies on the faces to split"));
    }
    BRepAlgoAPI_Splitter splitter;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(body.occt());
    splitter.SetArguments(arguments);
    splitter.SetTools(detail::tool_list(parts));
    splitter.SetNonDestructive(true);
    detail::build(splitter);
    if (!splitter.IsDone() || splitter.HasErrors()) {
      throw std::runtime_error("split faces: the faces could not be split along the curve");
    }
    for (const int f : chosen) {
      if (splitter.Modified(body.face(f)).Extent() < 2) {
        const std::string name = detail::primary_name(body, f);
        throw std::invalid_argument(face_error(
            name,
            "the curve does not split one of the faces: it must run across the face from edge to edge or close "
            "on itself",
            "the curve does not split face " + name));
      }
    }
    // The cuts as they lie in the result: a part along an edge of the body
    // (a silhouette on a cylinder's seam) is one edge with it there, however
    // far within the tolerances the curve ran beside it.
    TopoDS_Compound cuts;
    builder.MakeCompound(cuts);
    for (const TopoDS_Shape& part : parts) {
      const NCollection_List<TopoDS_Shape>& images = splitter.Modified(part);
      if (images.IsEmpty()) {
        builder.Add(cuts, part);
      }
      for (const TopoDS_Shape& image : images) {
        builder.Add(cuts, image);
      }
    }
    // A region across a face's seam is one face, as with a plane (mitcad#8103).
    return detail::named_split(single(splitter.Shape()), splitter, body, chosen, cuts);
  });
}

} // namespace mitcad::geometry
