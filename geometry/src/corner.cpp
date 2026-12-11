// SPDX-License-Identifier: MIT
#include "corner.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>
#include <map>
#include <optional>
#include <set>
#include <stdexcept>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFeat_SplitShape.hxx>
#include <BRepLib.hxx>
#include <BRepLib_FindSurface.hxx>
#include <BRepOffsetAPI_MakeFilling.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pln.hxx>

#include "mitcad/geometry/user_error.hpp"

#include "corner_filling.hpp"
#include "face_select.hpp"
#include "history.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

using Ancestors = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// (How closely the patch must meet the faces around it, kPatchGap and
// kPatchAngle: corner_filling.hpp.)
constexpr double kHalfTurn = 3.14159265358979323846;

// A length for an error's detail ("8 mm").
std::string mm(double value) {
  char text[64];
  std::snprintf(text, sizeof text, "%.9g mm", value);
  return text;
}

// A failure of a step common to all the corners (the cuts across the
// roundings, the closed body): with setbacks asked for at listed corners
// (mitcad#3952) it is painted at those corners, so that the command that
// listed them is refused with nothing changed (mitcad#4000); plain words
// otherwise, as before.
std::string corners_error(const std::string& message, const std::vector<Setback>& corners) {
  std::vector<ErrorPlace> places;
  std::string listed;
  for (const Setback& corner : corners) {
    if (corner.asked) {
      places.push_back(vertex_place(corner.vertex));
      listed += (listed.empty() ? "" : ", ") + corner.vertex;
    }
  }
  if (places.empty()) {
    return message;
  }
  return placed_error(message, message + " (setbacks listed at vertices " + listed + ")", places);
}

// The images of a face of the input in the split shape: its pieces, or
// itself when the split left it.
std::vector<TopoDS_Shape> images(BRepFeat_SplitShape& split, const TopoDS_Shape& face) {
  std::vector<TopoDS_Shape> found;
  if (split.IsDeleted(face)) {
    return found;
  }
  const NCollection_List<TopoDS_Shape>& modified = split.Modified(face);
  if (modified.IsEmpty()) {
    found.push_back(face);
  } else {
    found.assign(modified.begin(), modified.end());
  }
  return found;
}

// The face of a dressup the name of an edge it rounds (<prefix><edge>)).
std::string dressed_edge(const NameList& names, const std::string& prefix) {
  for (const std::string& name : names) {
    if (name.rfind(prefix, 0) == 0 && name.size() > prefix.size() && name.back() == ')') {
      return name.substr(prefix.size(), name.size() - prefix.size() - 1);
    }
  }
  return std::string();
}

// The plane the edges of `shape` lie in, within `tolerance` (-1: their
// own tolerances).
std::optional<gp_Pln> plane_through(const TopoDS_Shape& shape, double tolerance) {
  BRepLib_FindSurface finder(shape, tolerance, true);
  if (!finder.Found()) {
    return std::nullopt;
  }
  occ::handle<Geom_Surface> surface = finder.Surface();
  if (!finder.Location().IsIdentity()) {
    surface = occ::down_cast<Geom_Surface>(surface->Transformed(finder.Location().Transformation()));
  }
  const occ::handle<Geom_Plane> plane = occ::down_cast<Geom_Plane>(surface);
  if (plane.IsNull()) {
    return std::nullopt;
  }
  return plane->Pln();
}

// The planar face bounded by `edges` (one closed loop, in any order), when
// they lie in one plane within their tolerances; the face uses the edges
// themselves, so it sews to the faces around it.
std::optional<TopoDS_Face> planar_patch(const NCollection_List<TopoDS_Shape>& edges) {
  BRepBuilderAPI_MakeWire wire;
  wire.Add(edges);
  if (!wire.IsDone() || !BRep_Tool::IsClosed(wire.Wire())) {
    return std::nullopt;
  }
  int count = 0;
  for (TopExp_Explorer it(wire.Wire(), TopAbs_EDGE); it.More(); it.Next()) {
    ++count;
  }
  if (count != edges.Extent()) {
    return std::nullopt;
  }
  const std::optional<gp_Pln> plane = plane_through(wire.Wire(), -1.0);
  if (!plane) {
    return std::nullopt;
  }
  BRepBuilderAPI_MakeFace face(*plane, wire.Wire(), true);
  if (!face.IsDone()) {
    return std::nullopt;
  }
  return face.Face();
}

// A blend corner's cuts across the faces between its bevels (mitcad#3693):
// when the cuts across the bevels (`cuts` from `first_cut` on) end in one
// plane, the plane's section of each face next to the bevels that runs
// from the end of one bevel's cut to the end of another's, built on those
// ends' vertices. Nothing where the ends lie in no one plane.
std::vector<std::pair<int, TopoDS_Edge>> across_plane(const Shape& dressed,
                                                      const std::vector<std::pair<int, TopoDS_Edge>>& cuts,
                                                      std::size_t first_cut, const std::vector<int>& corner_faces,
                                                      const std::vector<int>& bevels, const std::string& prefix) {
  std::vector<std::pair<int, TopoDS_Edge>> made;
  BRep_Builder builder;
  TopoDS_Compound bevel_cuts;
  builder.MakeCompound(bevel_cuts);
  std::vector<TopoDS_Vertex> ends;
  for (std::size_t i = first_cut; i < cuts.size(); ++i) {
    builder.Add(bevel_cuts, cuts[i].second);
    for (TopExp_Explorer it(cuts[i].second, TopAbs_VERTEX); it.More(); it.Next()) {
      ends.push_back(TopoDS::Vertex(it.Current()));
    }
  }
  if (cuts.size() < first_cut + 3) {
    return made;
  }
  const std::optional<gp_Pln> plane = plane_through(bevel_cuts, kPatchGap);
  if (!plane) {
    return made;
  }
  const auto listed = [](const std::vector<int>& list, int f) {
    return std::find(list.begin(), list.end(), f) != list.end();
  };
  std::set<int> beside;
  for (int g : bevels) {
    for (TopExp_Explorer it(dressed.face(g), TopAbs_EDGE); it.More(); it.Next()) {
      for (int f : dressed.edge_faces(dressed.edge_index(it.Current()))) {
        if (f >= 0 && !listed(corner_faces, f) && !listed(bevels, f) &&
            dressed_edge(dressed.face_names(f), prefix).empty()) {
          beside.insert(f);
        }
      }
    }
  }
  const auto end_at = [&](const gp_Pnt& p) -> const TopoDS_Vertex* {
    for (const TopoDS_Vertex& v : ends) {
      if (BRep_Tool::Pnt(v).Distance(p) <= 10 * kPatchGap) {
        return &v;
      }
    }
    return nullptr;
  };
  for (int f : beside) {
    BRepAlgoAPI_Section section(dressed.face(f), *plane, false);
    section.ComputePCurveOn1(true);
    section.Approximation(true);
    section.SetNonDestructive(true);
    detail::build(section);
    if (!section.IsDone()) {
      continue;
    }
    for (TopExp_Explorer it(section.Shape(), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      TopoDS_Vertex a, b;
      TopExp::Vertices(edge, a, b);
      if (a.IsNull() || b.IsNull()) {
        continue;
      }
      const TopoDS_Vertex* from = end_at(BRep_Tool::Pnt(a));
      const TopoDS_Vertex* to = end_at(BRep_Tool::Pnt(b));
      if (from == nullptr || to == nullptr || from->IsSame(*to)) {
        continue;
      }
      double first = 0.0, last = 0.0;
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
      if (curve.IsNull()) {
        continue;
      }
      BRepBuilderAPI_MakeEdge on_ends(curve, *from, *to);
      if (on_ends.IsDone()) {
        made.emplace_back(f, on_ends.Edge());
      }
    }
  }
  return made;
}

} // namespace

ShapePtr setback_corners(const std::string& feature, const char* role, const Shape& body, const Shape& dressed,
                         const std::vector<Setback>& corners, bool tangent) {
  const std::string prefix = feature + ":" + role + "(";
  // Per corner: its corner faces and the dressup faces around them (of
  // `dressed`), and where each of those is cut.
  struct Corner {
    std::vector<int> faces;
    std::vector<int> around;
    // The faces between the bevels cut by the corner's plane.
    std::vector<int> trimmed;
    // The body's edges at the vertex that it cuts across, by name, with
    // their lengths (mitcad#3952: the setbacks at both ends of one).
    std::vector<std::pair<std::string, double>> edges;
  };
  const char* dressups = tangent ? "roundings" : "bevels";
  std::vector<Corner> found(corners.size());
  std::vector<std::pair<int, TopoDS_Edge>> cuts;
  for (std::size_t c = 0; c < corners.size(); ++c) {
    const Setback& corner = corners[c];
    found[c].faces = dressed.find_faces(face_name(feature, "corner", corner.vertex));
    const std::vector<int> apexes = body.find_vertices(corner.vertex);
    if (found[c].faces.empty() || apexes.size() != 1) {
      throw std::runtime_error(placed_error("a setback corner has no corner face",
                                            "no corner face at vertex " + corner.vertex,
                                            {vertex_place(corner.vertex)}));
    }
    const gp_Pnt apex = BRep_Tool::Pnt(body.vertex(apexes.front()));
    const std::size_t first_cut = cuts.size();
    std::set<int> around;
    for (int f : found[c].faces) {
      for (TopExp_Explorer it(dressed.face(f), TopAbs_EDGE); it.More(); it.Next()) {
        for (int g : dressed.edge_faces(dressed.edge_index(it.Current()))) {
          if (g >= 0 && std::find(found[c].faces.begin(), found[c].faces.end(), g) == found[c].faces.end() &&
              !dressed_edge(dressed.face_names(g), prefix).empty()) {
            around.insert(g);
          }
        }
      }
    }
    for (int g : around) {
      const std::string edge_name = dressed_edge(dressed.face_names(g), prefix);
      const std::vector<int> edges = body.find_edges(edge_name);
      if (edges.size() != 1) {
        throw std::runtime_error(placed_error("a setback corner misses an edge of its corner",
                                              "no edge " + edge_name + " for a setback corner",
                                              {vertex_place(corner.vertex)}));
      }
      // The point `distance` along the edge from the vertex, and the plane
      // across the edge there.
      const BRepAdaptor_Curve curve(body.edge(edges.front()));
      const double first = curve.FirstParameter();
      const double last = curve.LastParameter();
      const bool from_first = curve.Value(first).Distance(apex) <= curve.Value(last).Distance(apex);
      const GCPnts_AbscissaPoint at(curve, from_first ? corner.distance : -corner.distance,
                                    from_first ? first : last);
      if (!at.IsDone() || at.Parameter() <= first || at.Parameter() >= last) {
        throw std::invalid_argument(placed_error(
            "unsupported: a setback corner where an edge is shorter than the setback",
            "unsupported: a setback corner at vertex " + corner.vertex + ", where an edge is shorter than the setback",
            {vertex_place(corner.vertex), edge_place(edge_name)}));
      }
      gp_Pnt p;
      gp_Vec along;
      curve.D1(at.Parameter(), p, along);
      found[c].edges.emplace_back(edge_name, GCPnts_AbscissaPoint::Length(curve));
      if (corner.asked) {
        // A setback asked for (mitcad#3952) past where the roundings or
        // bevels meet each other: the corner faces reach the plane across
        // the edge at the setback, or past it (away from the vertex).
        const gp_Dir away = from_first ? gp_Dir(along) : gp_Dir(along.Reversed());
        double reach = -std::numeric_limits<double>::infinity();
        for (int f : found[c].faces) {
          for (TopExp_Explorer it(dressed.face(f), TopAbs_VERTEX); it.More(); it.Next()) {
            reach = std::max(reach, gp_Vec(p, BRep_Tool::Pnt(TopoDS::Vertex(it.Current()))).Dot(gp_Vec(away)));
          }
          for (TopExp_Explorer it(dressed.face(f), TopAbs_EDGE); it.More(); it.Next()) {
            const BRepAdaptor_Curve side(TopoDS::Edge(it.Current()));
            const gp_Pnt middle = side.Value((side.FirstParameter() + side.LastParameter()) / 2.0);
            reach = std::max(reach, gp_Vec(p, middle).Dot(gp_Vec(away)));
          }
        }
        if (reach > -kPatchGap) {
          throw std::invalid_argument(placed_error(
              std::string("the setback at a corner is too small: the ") + dressups +
                  " meet each other farther from the vertex",
              "the setback of " + mm(corner.distance) + " at vertex " + corner.vertex + " is too small: the " +
                  dressups + " meet each other farther from it along edge " + edge_name,
              {vertex_place(corner.vertex), edge_place(edge_name)}));
        }
      }
      BRepAlgoAPI_Section section(dressed.face(g), gp_Pln(p, gp_Dir(along)), false);
      section.ComputePCurveOn1(true);
      section.Approximation(true);
      // The rounding's edges are the dressed body's (input_check.hpp).
      section.SetNonDestructive(true);
      detail::build(section);
      int count = 0;
      for (TopExp_Explorer it(section.Shape(), TopAbs_EDGE); it.More(); it.Next(), ++count) {
        cuts.emplace_back(g, TopoDS::Edge(it.Current()));
      }
      if (!section.IsDone() || count == 0) {
        throw std::invalid_argument(placed_error(
            "unsupported: a setback corner where a rounding is shorter than the setback",
            "unsupported: a setback corner at vertex " + corner.vertex + ", where a rounding is shorter than the setback",
            {vertex_place(corner.vertex)}));
      }
      found[c].around.push_back(g);
    }
    // Blend corners of chamfers (mitcad#3693): where the ends of the
    // bevels' cuts lie in one plane, the faces between the bevels are cut
    // by that plane too, from one bevel's cut to the next, and their
    // pieces at the corner go with the hole, so the patch is that plane.
    if (!tangent) {
      for (const auto& [face, edge] : across_plane(dressed, cuts, first_cut, found[c].faces, found[c].around, prefix)) {
        cuts.emplace_back(face, edge);
        if (std::find(found[c].trimmed.begin(), found[c].trimmed.end(), face) == found[c].trimmed.end()) {
          found[c].trimmed.push_back(face);
        }
      }
    }
  }

  // An edge with a set back corner at both ends, one of them asked for
  // (mitcad#3952): the two setbacks must leave some of it between them,
  // more than the patches' gap. (An end without such a corner counts 0:
  // the cut across the edge above found it longer than the setback.)
  for (std::size_t c = 0; c < corners.size(); ++c) {
    for (std::size_t d = 0; d < c; ++d) {
      if (!corners[c].asked && !corners[d].asked) {
        continue;
      }
      for (const auto& setback_edge : found[c].edges) {
        const auto& edge = setback_edge.first;
        const double length = setback_edge.second;
        const bool shared = std::any_of(found[d].edges.begin(), found[d].edges.end(),
                                        [&edge](const auto& other) { return other.first == edge; });
        if (shared && corners[c].distance + corners[d].distance > length - kPatchGap) {
          throw std::invalid_argument(placed_error(
              "the setbacks at the two ends of an edge leave none of it between them",
              "the setbacks at vertices " + corners[d].vertex + " and " + corners[c].vertex + " (" +
                  mm(corners[d].distance) + " and " + mm(corners[c].distance) +
                  ") leave none of edge " + edge + " between them",
              {edge_place(edge), vertex_place(corners[d].vertex), vertex_place(corners[c].vertex)}));
        }
      }
    }
  }

  // The roundings cut across.
  BRepFeat_SplitShape split(dressed.occt());
  for (const auto& [face, edge] : cuts) {
    split.Add(edge, dressed.face(face));
  }
  detail::build(split);
  if (!split.IsDone()) {
    throw std::runtime_error(corners_error("the roundings could not be cut for a setback corner", corners));
  }
  const TopoDS_Shape cut = split.Shape();
  Ancestors faces_of_edge;
  TopExp::MapShapesAndAncestors(cut, TopAbs_EDGE, TopAbs_FACE, faces_of_edge);
  const auto touches = [&](const TopoDS_Shape& face, const ShapeMap& set) {
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      for (const TopoDS_Shape& other : faces_of_edge.FindFromKey(it.Current())) {
        if (!other.IsSame(face) && set.Contains(other)) {
          return true;
        }
      }
    }
    return false;
  };

  // Each corner's hole: its corner faces and the pieces of the roundings
  // next to them; the patch through the hole's boundary, tangent to the
  // faces outside it.
  ShapeMap removed;
  std::vector<std::pair<TopoDS_Face, std::string>> patches;
  for (std::size_t c = 0; c < corners.size(); ++c) {
    throw_if_cancelled();
    ShapeMap hole;
    for (int f : found[c].faces) {
      for (const TopoDS_Shape& piece : images(split, dressed.face(f))) {
        hole.Add(piece);
      }
    }
    ShapeMap corner_faces = hole;
    for (int g : found[c].around) {
      const std::vector<TopoDS_Shape> pieces = images(split, dressed.face(g));
      int next_to_corner = 0;
      for (const TopoDS_Shape& piece : pieces) {
        if (touches(piece, corner_faces)) {
          hole.Add(piece);
          ++next_to_corner;
        }
      }
      if (pieces.size() < 2 || next_to_corner != 1) {
        throw std::invalid_argument(placed_error("unsupported: a setback corner where a rounding is shorter than "
                                                 "the setback",
                                                 "unsupported: a setback corner at vertex " + corners[c].vertex +
                                                     ", where a rounding is shorter than the setback",
                                                 {vertex_place(corners[c].vertex)}));
      }
    }
    // The pieces at the corner of the faces cut by its plane: the one
    // piece of each next to the bevels' pieces taken out.
    ShapeMap with_bevels = hole;
    for (int f : found[c].trimmed) {
      const std::vector<TopoDS_Shape> pieces = images(split, dressed.face(f));
      std::vector<TopoDS_Shape> at_corner;
      for (const TopoDS_Shape& piece : pieces) {
        if (touches(piece, with_bevels)) {
          at_corner.push_back(piece);
        }
      }
      if (pieces.size() < 2 || at_corner.size() != 1) {
        throw std::runtime_error(placed_error("the faces at a blend corner could not be cut across",
                                              "the faces at the blend corner at vertex " + corners[c].vertex +
                                                  " could not be cut across",
                                              {vertex_place(corners[c].vertex)}));
      }
      hole.Add(at_corner.front());
    }
    // Tangent to the faces outside where what it replaces was (the
    // roundings and their corner) when `tangent`, through the edges
    // elsewhere (a bevel meets its faces at an angle). The approximation
    // keeps the tangency (corner_filling.hpp, mitcad#4222).
    CornerFilling filling;
    int bounds = 0;
    NCollection_List<TopoDS_Shape> boundary;
    for (int h = 1; h <= hole.Extent(); ++h) {
      for (TopExp_Explorer it(hole(h), TopAbs_EDGE); it.More(); it.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
        for (const TopoDS_Shape& other : faces_of_edge.FindFromKey(edge)) {
          if (!hole.Contains(other)) {
            // (The pieces come with either orientation: a kink of a half
            // turn is none.)
            const double kink = normal_angle(edge, TopoDS::Face(hole(h)), TopoDS::Face(other));
            const bool smooth = tangent && std::min(kink, kHalfTurn - kink) < kPatchAngle;
            filling.Add(edge, TopoDS::Face(other), smooth ? GeomAbs_G1 : GeomAbs_C0, true);
            boundary.Append(edge);
            ++bounds;
          }
        }
      }
    }
    if (!tangent && bounds >= 3) {
      // A boundary in one plane: the plane itself (a bevelled corner of
      // planar faces), as exact as the faces around it.
      if (std::optional<TopoDS_Face> flat = planar_patch(boundary)) {
        patches.emplace_back(*flat, face_name(feature, "corner", corners[c].vertex));
        for (int h = 1; h <= hole.Extent(); ++h) {
          removed.Add(hole(h));
        }
        continue;
      }
    }
    detail::build(filling);
    if (!filling.IsDone() || bounds < 3) {
      throw std::runtime_error(placed_error("the patch of a setback corner could not be built",
                                            "the patch of a setback corner at vertex " + corners[c].vertex +
                                                " could not be built",
                                            {vertex_place(corners[c].vertex)}));
    }
    if (filling.G0Error() > 10 * kPatchGap || filling.G1Error() > 10 * kPatchAngle) {
      throw std::runtime_error(placed_error("the patch of a setback corner does not meet the faces around it",
                                            "the patch of a setback corner at vertex " + corners[c].vertex +
                                                " does not meet the faces around it",
                                            {vertex_place(corners[c].vertex)}));
    }
    patches.emplace_back(TopoDS::Face(filling.Shape()), face_name(feature, "corner", corners[c].vertex));
    for (int h = 1; h <= hole.Extent(); ++h) {
      removed.Add(hole(h));
    }
  }

  // The faces left and the patches sewn into the solid.
  BRepBuilderAPI_Sewing sewing(10 * kPatchGap);
  ShapeMap kept;
  for (TopExp_Explorer it(cut, TopAbs_FACE); it.More(); it.Next()) {
    if (!removed.Contains(it.Current()) && kept.Add(it.Current()) > 0) {
      sewing.Add(it.Current());
    }
  }
  for (const auto& patch : patches) {
    sewing.Add(patch.first);
  }
  detail::interruptible([&](const Message_ProgressRange& range) { sewing.Perform(range); });
  TopoDS_Shell shell;
  int shells = 0;
  for (TopExp_Explorer it(sewing.SewedShape(), TopAbs_SHELL); it.More(); it.Next(), ++shells) {
    shell = TopoDS::Shell(it.Current());
  }
  if (shells != 1 || !BRep_Tool::IsClosed(shell)) {
    throw std::runtime_error(corners_error("the setback corners do not close the body", corners));
  }
  BRepBuilderAPI_MakeSolid make(shell);
  TopoDS_Solid solid = make.Solid();
  BRepLib::OrientClosedSolid(solid);

  // Names: the kept faces' through the split and the sewing, the patches'.
  FaceNamer namer(solid);
  const auto image = [&](const TopoDS_Shape& face) {
    return sewing.IsModified(face) ? sewing.Modified(face) : face;
  };
  for (int f = 0; f < dressed.face_count(); ++f) {
    for (const TopoDS_Shape& piece : images(split, dressed.face(f))) {
      if (!removed.Contains(piece)) {
        for (const std::string& name : dressed.face_names(f)) {
          namer.add(image(piece), name);
        }
      }
    }
  }
  for (const auto& [patch, name] : patches) {
    namer.add(image(patch), name);
  }
  namer.finish();
  require_valid(namer.result(), "setback corner");
  return namer.shape();
}

} // namespace mitcad::geometry::detail
