// SPDX-License-Identifier: MIT
#include "draft_cutouts.hpp"

#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <deque>
#include <exception>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>

#include <BOPAlgo_Alerts.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <BRepClass3d.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <Precision.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_XYZ.hxx>

#include "face_select.hpp"
#include "history.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

// The time the kernel gets to take the features in a draft's way away
// (draft_past_features, mitcad#3614), s: a plain body comes in well under
// a second on the designs and tests; the way that grew a rounding across a
// notch ran for minutes (mitcad#3459).
constexpr double kFeatureRemovalSeconds = 20.0;

using Ancestors =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// A cut-out: its walls (as the body's solid holds them) and the inner loops
// of the neighbours it meets the rest of the body along (each with its
// face).
struct Cutout {
  ShapeMap walls;
  std::vector<std::pair<TopoDS_Shape, TopoDS_Shape>> loops;
};

std::vector<TopoDS_Shape> children(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  std::vector<TopoDS_Shape> found;
  for (TopExp_Explorer it(shape, type); it.More(); it.Next()) {
    found.push_back(it.Current());
  }
  return found;
}

double region_volume(const TopoDS_Shape& shape) { return detail::closed_volume_of(shape); }

// The wire of the face (as the face holds it) that holds the edge; null for
// none.
TopoDS_Shape wire_holding(const TopoDS_Shape& face, const TopoDS_Shape& edge) {
  for (TopoDS_Iterator w(face, false, false); w.More(); w.Next()) {
    for (TopExp_Explorer e(w.Value(), TopAbs_EDGE); e.More(); e.Next()) {
      if (e.Current().IsSame(edge)) {
        return w.Value();
      }
    }
  }
  return {};
}

// The cut-out behind `start`, a face across an inner loop of a neighbour:
// the faces joined to it through edges between faces that are neither
// drafted nor neighbours, all of whose edges to a neighbour lie in whole
// inner loops of that neighbour (a face of the body whose location is
// none). None when it touches a drafted face, an outer loop of a
// neighbour, a non-manifold edge, or grows past `limit` faces.
std::optional<Cutout> cutout_behind(const TopoDS_Shape& start, const ShapeMap& drafted, const ShapeMap& neighbours,
                                    const Ancestors& edge_faces, int limit) {
  Cutout cutout;
  cutout.walls.Add(start);
  std::deque<TopoDS_Shape> queue{start};
  ShapeMap loops;
  while (!queue.empty()) {
    const TopoDS_Shape face = queue.front();
    queue.pop_front();
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(edge);
      if (around == nullptr || around->Extent() > 2) {
        return std::nullopt;
      }
      for (const TopoDS_Shape& other : *around) {
        if (other.IsSame(face)) {
          continue;
        }
        if (drafted.Contains(other)) {
          return std::nullopt;
        }
        if (neighbours.Contains(other)) {
          if (!other.Location().IsIdentity()) {
            return std::nullopt;
          }
          const TopoDS_Shape wire = wire_holding(other, edge);
          if (wire.IsNull() || wire.IsSame(BRepTools::OuterWire(TopoDS::Face(other)))) {
            return std::nullopt;
          }
          if (!loops.Contains(wire)) {
            loops.Add(wire);
            cutout.loops.emplace_back(other, wire);
          }
          continue;
        }
        if (!cutout.walls.Contains(other)) {
          if (cutout.walls.Extent() >= limit) {
            return std::nullopt;
          }
          cutout.walls.Add(other);
          queue.push_back(other);
        }
      }
    }
  }
  // Each loop whole: every edge of it lies between its face and a wall.
  for (const auto& loop : cutout.loops) {
    for (TopExp_Explorer e(loop.second, TopAbs_EDGE); e.More(); e.Next()) {
      if (BRep_Tool::Degenerated(TopoDS::Edge(e.Current()))) {
        continue;
      }
      const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(e.Current());
      if (around == nullptr || around->Extent() != 2) {
        return std::nullopt;
      }
      for (const TopoDS_Shape& other : *around) {
        if (!other.IsSame(loop.first) && !cutout.walls.Contains(other)) {
          return std::nullopt;
        }
      }
    }
  }
  if (cutout.loops.empty()) {
    return std::nullopt;
  }
  return cutout;
}

} // namespace

std::optional<ShapePtr> draft_past_cutouts(const Shape& body, const std::vector<int>& faces,
                                           const std::vector<int>& drafted, const DraftOf& draft) {
  const TopoDS_Shape& whole = body.occt();
  const std::vector<TopoDS_Shape> solids = children(whole, TopAbs_SOLID);
  if (solids.size() != 1 || children(solids.front(), TopAbs_SHELL).size() != 1) {
    return std::nullopt;
  }
  if (whole.ShapeType() != TopAbs_SOLID && whole.ShapeType() != TopAbs_COMPOUND) {
    return std::nullopt;
  }
  if (whole.ShapeType() == TopAbs_COMPOUND) {
    // Only the solid: anything else beside it would be lost.
    int parts = 0;
    for (TopoDS_Iterator it(whole); it.More(); it.Next()) {
      ++parts;
      if (it.Value().ShapeType() != TopAbs_SOLID) {
        return std::nullopt;
      }
    }
    if (parts != 1) {
      return std::nullopt;
    }
  }
  const TopoDS_Shape& solid = solids.front();
  ShapeMap all_faces;
  TopExp::MapShapes(solid, TopAbs_FACE, all_faces);
  Ancestors edge_faces;
  TopExp::MapShapesAndUniqueAncestors(solid, TopAbs_EDGE, TopAbs_FACE, edge_faces);

  ShapeMap tilted;
  for (const int f : drafted) {
    tilted.Add(body.face(f));
  }
  // The drafted faces' neighbours: the faces across their edges.
  ShapeMap neighbours;
  for (int i = 1; i <= tilted.Extent(); ++i) {
    for (TopExp_Explorer e(tilted(i), TopAbs_EDGE); e.More(); e.Next()) {
      if (BRep_Tool::Degenerated(TopoDS::Edge(e.Current()))) {
        continue;
      }
      const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(e.Current());
      if (around == nullptr) {
        continue;
      }
      for (const TopoDS_Shape& other : *around) {
        if (!tilted.Contains(other)) {
          neighbours.Add(other);
        }
      }
    }
  }

  // The cut-outs behind the neighbours' inner loops.
  std::vector<Cutout> cutouts;
  ShapeMap taken;
  const int limit = std::max(1, all_faces.Extent() / 2);
  for (int n = 1; n <= neighbours.Extent(); ++n) {
    const TopoDS_Face& host = TopoDS::Face(neighbours(n));
    if (!host.Location().IsIdentity()) {
      continue;
    }
    const TopoDS_Wire outer = BRepTools::OuterWire(host);
    for (TopoDS_Iterator w(host, false, false); w.More(); w.Next()) {
      if (w.Value().IsSame(outer)) {
        continue;
      }
      TopoDS_Shape start;
      for (TopExp_Explorer e(w.Value(), TopAbs_EDGE); e.More() && start.IsNull(); e.Next()) {
        if (BRep_Tool::Degenerated(TopoDS::Edge(e.Current()))) {
          continue;
        }
        const NCollection_List<TopoDS_Shape>* around = edge_faces.Seek(e.Current());
        if (around == nullptr) {
          continue;
        }
        for (const TopoDS_Shape& other : *around) {
          if (!other.IsSame(host)) {
            start = other;
          }
        }
      }
      if (start.IsNull() || taken.Contains(start) || tilted.Contains(start) || neighbours.Contains(start)) {
        continue;
      }
      std::optional<Cutout> cutout = cutout_behind(start, tilted, neighbours, edge_faces, limit);
      if (!cutout) {
        continue;
      }
      for (int k = 1; k <= cutout->walls.Extent(); ++k) {
        taken.Add(cutout->walls(k));
      }
      cutouts.push_back(std::move(*cutout));
    }
  }
  if (cutouts.empty()) {
    return std::nullopt;
  }

  // The body with the cut-outs filled: their walls left out, each
  // neighbour that held their loops rebuilt on its surface without them
  // (as far_features.cpp takes holes out).
  BRep_Builder builder;
  ShapeMap hosts;
  std::vector<ShapeMap> removed_loops;
  for (const Cutout& cutout : cutouts) {
    for (const auto& loop : cutout.loops) {
      const int h = hosts.Add(loop.first);
      if (static_cast<std::size_t>(h) > removed_loops.size()) {
        removed_loops.resize(static_cast<std::size_t>(h));
      }
      removed_loops[static_cast<std::size_t>(h - 1)].Add(loop.second);
    }
  }
  std::vector<TopoDS_Shape> stand_ins(static_cast<std::size_t>(hosts.Extent()));
  for (int h = 1; h <= hosts.Extent(); ++h) {
    const TopoDS_Face& face = TopoDS::Face(hosts(h));
    // A new face on the same surface with the face's other wires, built
    // forward (BRep_Builder::Add composes the wires with the orientation
    // of the face it adds them to).
    TopoDS_Face stand_in = TopoDS::Face(face.Oriented(TopAbs_FORWARD).EmptyCopied());
    builder.NaturalRestriction(stand_in, BRep_Tool::NaturalRestriction(face));
    for (TopoDS_Iterator w(face, false, false); w.More(); w.Next()) {
      if (!removed_loops[static_cast<std::size_t>(h - 1)].Contains(w.Value())) {
        builder.Add(stand_in, w.Value());
      }
    }
    stand_in.Orientable(face.Orientable());
    stand_in.Closed(face.Closed());
    stand_ins[static_cast<std::size_t>(h - 1)] = stand_in;
  }
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    if (taken.Contains(f.Current())) {
      continue;
    }
    const int h = hosts.FindIndex(f.Current());
    builder.Add(shell, h == 0 ? f.Current()
                              : stand_ins[static_cast<std::size_t>(h - 1)].Oriented(f.Current().Orientation()));
  }
  shell.Closed(true);
  TopoDS_Solid filled_solid;
  builder.MakeSolid(filled_solid);
  builder.Add(filled_solid, shell);
  TopoDS_Shape filled = filled_solid;
  if (whole.ShapeType() == TopAbs_COMPOUND) {
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    builder.Add(compound, filled_solid);
    filled = compound;
  }
  if (!is_valid(filled)) {
    return std::nullopt;
  }
  std::vector<Shape::NamedFace> named;
  for (int i = 0; i < body.face_count(); ++i) {
    const TopoDS_Face& face = body.face(i);
    if (taken.Contains(face)) {
      continue;
    }
    const int h = hosts.FindIndex(face);
    named.push_back({h == 0 ? TopoDS_Shape(face) : stand_ins[static_cast<std::size_t>(h - 1)], body.face_names(i)});
  }
  const ShapePtr cleared = std::make_shared<Shape>(filled, named);

  // The regions the cut-outs take out of the body: the filled body less
  // the body. A protrusion among them (material the filled body lacks)
  // shows as a volume the regions do not account for: then this does not
  // apply.
  BRepAlgoAPI_Cut regions_cut;
  {
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(filled);
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(whole);
    regions_cut.SetArguments(arguments);
    regions_cut.SetTools(tools);
    regions_cut.SetNonDestructive(true);
    build(regions_cut);
  }
  if (!regions_cut.IsDone() || regions_cut.HasErrors()) {
    throw std::runtime_error("the draft could not take out the cut-outs it runs into");
  }
  const double before = region_volume(whole);
  const double after = region_volume(filled);
  const double taken_out = region_volume(regions_cut.Shape());
  const double slack = 1.0e-6 * std::max(1.0, std::abs(after));
  if (!(taken_out > slack) || std::abs((after - before) - taken_out) > slack) {
    return std::nullopt;
  }
  FaceNamer region_names(regions_cut.Shape());
  region_names.carry(regions_cut, *cleared);
  region_names.carry(regions_cut, body);
  region_names.finish();
  const ShapePtr regions = region_names.shape();

  // The draft of the filled body, the regions cut out of it again.
  std::vector<int> own;
  for (const int f : faces) {
    const int index = cleared->face_index(body.face(f));
    if (index < 0) {
      return std::nullopt;
    }
    own.push_back(index);
  }
  const ShapePtr drafted_body = draft(*cleared, own);
  BRepAlgoAPI_Cut recut;
  {
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(drafted_body->occt());
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(regions->occt());
    recut.SetArguments(arguments);
    recut.SetTools(tools);
    recut.SetNonDestructive(true);
    build(recut);
  }
  if (!recut.IsDone() || recut.HasErrors()) {
    throw std::runtime_error("the draft could not cut the cut-outs it runs into out of the drafted faces");
  }
  FaceNamer namer(recut.Shape());
  namer.carry(recut, *drafted_body);
  namer.carry(recut, *regions);
  namer.finish();
  return namer.shape();
}

namespace {

// MITCAD_DRAFT_TRACE set: draft_past_features says on stderr where it
// stops (mitcad#3080).
bool tracing() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_DRAFT_TRACE") != 0 || value == nullptr) {
      return false;
    }
    std::free(value);
    return true;
#else
    return std::getenv("MITCAD_DRAFT_TRACE") != nullptr;
#endif
  }();
  return on;
}

void trace(const std::string& line) {
  if (tracing()) {
    std::fprintf(stderr, "draft features: %s\n", line.c_str());
  }
}

// The feature a face name comes from: its uid before the first ':' (`F2`
// in `F2:side0`, `F6` in `F6:inst1(F5:side0)`); empty for none.
std::string feature_of(const std::string& name) {
  const std::size_t colon = name.find(':');
  return colon == std::string::npos ? std::string() : name.substr(0, colon);
}

double precise_volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1.0e-7);
  return props.Mass();
}

int solid_count(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// Runs a boolean of one argument and one tool, keeping both inputs.
template <class Boolean>
void run_boolean(Boolean& boolean, const TopoDS_Shape& argument, const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(argument);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(tool);
  boolean.SetArguments(arguments);
  boolean.SetTools(tools);
  boolean.SetNonDestructive(true);
  build(boolean);
}

// The faces of the boolean's result that are pieces of `faces` (faces of
// its argument): where a region of the body lies on the drafted faces as
// they were (a notch's mouth in the side, a rib's foot on it).
std::vector<TopoDS_Face> pieces_of(BRepAlgoAPI_BooleanOperation& boolean, const std::vector<TopoDS_Shape>& faces) {
  ShapeMap in_result;
  TopExp::MapShapes(boolean.Shape(), TopAbs_FACE, in_result);
  std::vector<TopoDS_Face> pieces;
  for (const TopoDS_Shape& face : faces) {
    NCollection_List<TopoDS_Shape> images = boolean.Modified(face);
    if (images.IsEmpty() && !boolean.IsDeleted(face)) {
      images.Append(face);
    }
    for (const TopoDS_Shape& image : images) {
      if (image.ShapeType() == TopAbs_FACE && in_result.Contains(image)) {
        pieces.push_back(TopoDS::Face(image));
      }
    }
  }
  return pieces;
}

// Whether no point inside the faces (a grid over each one's parameters,
// the points the face holds) lies in state `bad` against the solid.
bool none_in(const std::vector<TopoDS_Face>& faces, const TopoDS_Shape& solid, TopAbs_State bad) {
  constexpr int kGrid = 6;
  for (const TopoDS_Face& face : faces) {
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const BRepAdaptor_Surface surface(face);
    const double tolerance = std::max(BRep_Tool::Tolerance(face), Precision::Confusion());
    for (int i = 1; i < kGrid; ++i) {
      for (int j = 1; j < kGrid; ++j) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * i / kGrid, v0 + (v1 - v0) * j / kGrid);
        const BRepClass_FaceClassifier on_face(face, uv, tolerance);
        if (on_face.State() != TopAbs_IN) {
          continue;
        }
        BRepClass3d_SolidClassifier in_solid(solid, surface.Value(uv.X(), uv.Y()), 10.0 * tolerance);
        if (in_solid.State() == bad) {
          return false;
        }
      }
    }
  }
  return true;
}

// Whether the two lists hold the same two faces.
bool same_two_faces(const NCollection_List<TopoDS_Shape>& a, const NCollection_List<TopoDS_Shape>& b) {
  if (a.Extent() != 2 || b.Extent() != 2 || a.First().IsSame(a.Last())) {
    return false;
  }
  return (a.First().IsSame(b.First()) && a.Last().IsSame(b.Last())) ||
         (a.First().IsSame(b.Last()) && a.Last().IsSame(b.First()));
}

// The plain body with the edges Defeaturing left in pieces joined again
// (mitcad#3227). Where a feature taken away had met an edge of the body (a
// boss's foot overhanging a spline plate's rim by 3e-6), the rebuilt edge
// keeps a vertex there: two edges meeting between the same two faces. The
// kernel's draft places such a vertex off the drafted side's new section (on
// a 1 mm spline plate 0.49 below its top, the rim's tolerance grown to
// cover it), and the feature joined again to that rim gives an invalid
// shape. With the pieces joined (ShapeUpgrade_UnifySameDomain on edges,
// splines that continue each other concatenated, every other vertex kept)
// the rim is one edge, as on the body before the features, and drafts
// exactly. The faces keep their names; where the joined body is not valid,
// the plain body stays as Defeaturing left it.
ShapePtr join_split_edges(const ShapePtr& plain) {
  const TopoDS_Shape& shape = plain->occt();
  Ancestors vertex_edges;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_EDGE, vertex_edges);
  Ancestors edge_faces;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> keep;
  bool any = false;
  for (int v = 1; v <= vertex_edges.Extent(); ++v) {
    const NCollection_List<TopoDS_Shape>& edges = vertex_edges(v);
    bool split = edges.Extent() == 2 && !edges.First().IsSame(edges.Last());
    if (split) {
      const NCollection_List<TopoDS_Shape>* a = edge_faces.Seek(edges.First());
      const NCollection_List<TopoDS_Shape>* b = edge_faces.Seek(edges.Last());
      split = a != nullptr && b != nullptr && !BRep_Tool::Degenerated(TopoDS::Edge(edges.First())) &&
              !BRep_Tool::Degenerated(TopoDS::Edge(edges.Last())) && same_two_faces(*a, *b);
    }
    if (split) {
      any = true;
    } else {
      keep.Add(vertex_edges.FindKey(v));
    }
  }
  if (!any) {
    return plain;
  }
  ShapeUpgrade_UnifySameDomain unify(shape, true, false, true);
  unify.KeepShapes(keep);
  unify.Build();
  const TopoDS_Shape& joined = unify.Shape();
  ShapeMap before;
  TopExp::MapShapes(shape, TopAbs_EDGE, before);
  ShapeMap after;
  TopExp::MapShapes(joined, TopAbs_EDGE, after);
  if (joined.IsNull() || after.Extent() == before.Extent() || solid_count(joined) != solid_count(shape) ||
      !is_valid(joined)) {
    return plain;
  }
  FaceNamer namer(joined);
  namer.carry(*unify.History(), *plain);
  namer.finish();
  trace("joined " + std::to_string(before.Extent() - after.Extent()) + " edge pieces of the plain body");
  return namer.shape();
}

} // namespace

void draft_trace(const std::string& line) { trace(line); }

bool draft_tracing() { return tracing(); }

void trace_failed_draft(const Shape& body, const std::vector<int>& faces, const std::vector<gp_Pln>& neutrals,
                        const gp_Dir& pull, double angle, const std::string& why, const TopoDS_Shape& at,
                        const TopoDS_Shape& made) {
  if (!tracing()) {
    return;
  }
  const auto told = [](const gp_XYZ& p) {
    char text[96];
    std::snprintf(text, sizeof text, "(%.6g, %.6g, %.6g)", p.X(), p.Y(), p.Z());
    return std::string(text);
  };
  std::string line = why;
  if (!at.IsNull()) {
    line += std::string(" at a ") + TopAbs::ShapeTypeToString(at.ShapeType());
    Bnd_Box box;
    BRepBndLib::Add(at, box);
    if (!box.IsVoid()) {
      line += " in " + told(box.CornerMin().XYZ()) + " to " + told(box.CornerMax().XYZ());
    }
  }
  trace("the kernel's draft: " + line);
  for (int f = 0; !at.IsNull() && f < body.face_count(); ++f) {
    bool holds = body.face(f).IsSame(at);
    for (TopExp_Explorer it(body.face(f), at.ShapeType()); it.More() && !holds; it.Next()) {
      holds = it.Current().IsSame(at);
    }
    if (holds) {
      trace("  held by " + primary_name(body, f));
    }
  }
  char tilt[48];
  std::snprintf(tilt, sizeof tilt, "%.10g rad", angle);
  trace("  drafted by " + std::string(tilt) + ", pulled along " + told(pull.XYZ()));
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> numbered;
  TopExp::MapShapes(body.occt(), TopAbs_FACE, numbered);
  for (std::size_t i = 0; i < faces.size() && i < neutrals.size(); ++i) {
    trace("  face " + std::to_string(numbered.FindIndex(body.face(faces[i]))) + "=" + primary_name(body, faces[i]) +
          " about the plane through " + told(neutrals[i].Location().XYZ()) + " square to " +
          told(neutrals[i].Axis().Direction().XYZ()));
  }
  std::string folder;
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_DRAFT_DUMP") == 0 && value != nullptr) {
    folder = value;
    std::free(value);
  }
#else
  if (const char* value = std::getenv("MITCAD_DRAFT_DUMP")) {
    folder = value;
  }
#endif
  if (folder.empty()) {
    return;
  }
  // Numbered within the process, under a stamp of the process's first dump.
  static const std::string stamp = std::to_string(
      std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::system_clock::now().time_since_epoch())
          .count());
  static std::atomic<int> count{0};
  const std::string base = folder + "/draft-" + stamp + "-" + std::to_string(++count);
  const auto write = [&base](const TopoDS_Shape& shape, const char* what) {
    const std::string path = base + what;
    trace((BRepTools::Write(shape, path.c_str()) ? "  wrote " : "  could not write ") + path);
  };
  write(body.occt(), "-input.brep");
  if (!made.IsNull()) {
    write(made, "-result.brep");
  }
}

std::optional<ShapePtr> draft_past_features(const Shape& body, const std::vector<int>& faces,
                                            const std::vector<int>& drafted, double reach, const DraftOf& draft,
                                            std::string* why) {
  // Why this way fails, once a feature within reach was found (the words
  // complete "a feature standing at their edge ...").
  const auto because = [why](const char* words) {
    if (why != nullptr) {
      *why = words;
    }
  };
  const TopoDS_Shape& whole = body.occt();
  const std::set<int> tilted(drafted.begin(), drafted.end());
  // The features that made the drafted faces.
  std::set<std::string> own_features;
  for (const int f : tilted) {
    for (const std::string& name : body.face_names(f)) {
      const std::string feature = feature_of(name);
      if (!feature.empty()) {
        own_features.insert(feature);
      }
    }
  }
  if (own_features.empty()) {
    return std::nullopt;
  }
  // Faces another feature made (an unnamed face counts as the body's own).
  const int count = body.face_count();
  std::vector<bool> other(static_cast<std::size_t>(count), false);
  for (int i = 0; i < count; ++i) {
    const NameList& names = body.face_names(i);
    other[static_cast<std::size_t>(i)] =
        tilted.count(i) == 0 && !names.empty() && std::none_of(names.begin(), names.end(), [&](const std::string& n) {
          return own_features.count(feature_of(n)) > 0;
        });
  }
  // The faces across each face's edges.
  std::vector<std::set<int>> across(static_cast<std::size_t>(count));
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> at = body.edge_faces(e);
    if (at[0] >= 0 && at[1] >= 0 && at[0] != at[1]) {
      across[static_cast<std::size_t>(at[0])].insert(at[1]);
      across[static_cast<std::size_t>(at[1])].insert(at[0]);
    }
  }
  // The features: such faces joined along edges, meeting the rest of the
  // body (not a closed void of their own), within reach of the drafted faces.
  BRep_Builder builder;
  TopoDS_Compound tilted_faces;
  builder.MakeCompound(tilted_faces);
  for (const int f : tilted) {
    builder.Add(tilted_faces, body.face(f));
  }
  std::vector<bool> seen(static_cast<std::size_t>(count), false);
  std::vector<int> removed;
  for (int start = 0; start < count; ++start) {
    if (!other[static_cast<std::size_t>(start)] || seen[static_cast<std::size_t>(start)]) {
      continue;
    }
    std::vector<int> part{start};
    seen[static_cast<std::size_t>(start)] = true;
    bool attached = false;
    for (std::size_t k = 0; k < part.size(); ++k) {
      for (const int g : across[static_cast<std::size_t>(part[k])]) {
        if (!other[static_cast<std::size_t>(g)]) {
          attached = true;
        } else if (!seen[static_cast<std::size_t>(g)]) {
          seen[static_cast<std::size_t>(g)] = true;
          part.push_back(g);
        }
      }
    }
    if (!attached) {
      continue;
    }
    TopoDS_Compound part_faces;
    builder.MakeCompound(part_faces);
    for (const int f : part) {
      builder.Add(part_faces, body.face(f));
    }
    BRepExtrema_DistShapeShape distance(part_faces, tilted_faces);
    if (!distance.IsDone() || distance.Value() > reach) {
      trace("a feature of " + std::to_string(part.size()) + " faces beyond reach");
      continue;
    }
    removed.insert(removed.end(), part.begin(), part.end());
  }
  if (removed.empty()) {
    trace("no feature within reach (" + std::to_string(reach) + ")");
    return std::nullopt;
  }

  // The plain body: the features taken away.
  BRepAlgoAPI_Defeaturing remover;
  remover.SetShape(whole);
  for (const int r : removed) {
    remover.AddFaceToRemove(body.face(r));
  }
  remover.SetRunParallel(false);
  remover.SetToFillHistory(true);
  // Within a time (mitcad#3614): taking a feature away from a rounded rim
  // can make the kernel grow the rounding's surface across it, which ran
  // for minutes on a long free-form rim and then failed (mitcad#3459);
  // the draft then ends in words instead of seeming to hang.
  if (!build_within(remover, kFeatureRemovalSeconds)) {
    trace("taking the " + std::to_string(removed.size()) + " faces of the features away ran out of time (" +
          std::to_string(static_cast<int>(kFeatureRemovalSeconds)) + " s)");
    because("cannot be taken away to draft the body without it: the faces around it cannot be grown to close "
            "the body where it stood in reasonable time");
    return std::nullopt;
  }
  bool taken = remover.IsDone() && !remover.HasErrors() &&
               !remover.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature));
  for (const int r : removed) {
    taken = taken && remover.IsDeleted(body.face(r));
  }
  if (!taken || !is_valid(remover.Shape()) || solid_count(remover.Shape()) != solid_count(whole)) {
    trace("the " + std::to_string(removed.size()) + " faces of the features cannot be taken away" +
          (taken ? " (the plain body is not valid or not as many solids)" : ""));
    because("cannot be taken away to draft the body without it: the faces around it cannot be grown to close "
            "the body where it stood");
    return std::nullopt;
  }
  FaceNamer plain_names(remover.Shape());
  plain_names.carry(remover, body);
  plain_names.finish();
  const ShapePtr plain = join_split_edges(plain_names.shape());
  std::vector<int> own;
  for (const int f : faces) {
    for (const int g : plain->find_faces(primary_name(body, f))) {
      if (std::find(own.begin(), own.end(), g) == own.end()) {
        own.push_back(g);
      }
    }
  }
  std::vector<TopoDS_Shape> tilted_plain;
  for (const int f : tilted) {
    for (const int g : plain->find_faces(primary_name(body, f))) {
      tilted_plain.push_back(plain->face(g));
    }
  }
  if (own.empty()) {
    trace("the drafted faces are not found on the plain body");
    because("cannot be taken away without taking the drafted faces with it");
    return std::nullopt;
  }

  // The regions the features took out of the body (the plain body less the
  // body) and added to it (the body less the plain body).
  BRepAlgoAPI_Cut cut_out;
  run_boolean(cut_out, plain->occt(), whole);
  BRepAlgoAPI_Cut stand_out;
  run_boolean(stand_out, whole, plain->occt());
  if (!cut_out.IsDone() || cut_out.HasErrors() || !stand_out.IsDone() || stand_out.HasErrors()) {
    because("cannot be told apart from the body to be put back after the draft");
    throw std::runtime_error("the draft could not take away the features it runs into");
  }
  // The regions lie where the features were: within the box of their faces
  // (grown by a tenth, for a mouth or foot bulging between the walls). A
  // boolean that missed the faces the bodies share gives the whole body
  // instead. (The volumes cannot tell: the volume of a body with a
  // free-form side is integrated within about 1e-4 of it, more than a small
  // hole's.)
  Bnd_Box feature_box;
  for (const int r : removed) {
    BRepBndLib::Add(body.face(r), feature_box);
  }
  feature_box.Enlarge(0.1 * std::sqrt(feature_box.SquareExtent()) + Precision::Confusion());
  const auto inside = [&feature_box](const TopoDS_Shape& region) {
    Bnd_Box box;
    BRepBndLib::Add(region, box);
    if (box.IsVoid()) {
      return true;
    }
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    return !feature_box.IsOut(gp_Pnt(x0, y0, z0)) && !feature_box.IsOut(gp_Pnt(x1, y1, z1));
  };
  if (!inside(cut_out.Shape()) || !inside(stand_out.Shape())) {
    trace("a region reaches beyond the features");
    because("cannot be taken away without changing the body beyond it");
    return std::nullopt;
  }
  const double before = region_volume(whole);
  const double out = precise_volume(cut_out.Shape());
  const double in = precise_volume(stand_out.Shape());
  // A boss of 0.1 mm on a body of 10 000 mm3 is a region all the same.
  const double nothing = 1.0e-10 * std::max(1.0, std::abs(before));
  const bool cutouts = solid_count(cut_out.Shape()) > 0 && out > nothing;
  const bool protrusions = solid_count(stand_out.Shape()) > 0 && in > nothing;
  if (!cutouts && !protrusions) {
    trace("the features take nothing out and add nothing");
    return std::nullopt;
  }
  trace("taken away: " + std::to_string(removed.size()) + " faces, cut out " + std::to_string(out) + ", added " +
        std::to_string(in));
  const auto named = [&](BRepAlgoAPI_Cut& boolean) {
    FaceNamer names(boolean.Shape());
    names.carry(boolean, body);
    names.carry(boolean, *plain);
    names.finish();
    return names.shape();
  };

  // The plain body drafted; where a region lay on the drafted faces as they
  // were, the draft must move them away from it: out of a cut-out's mouth,
  // into a protrusion's foot.
  ShapePtr result;
  try {
    result = draft(*plain, own);
  } catch (const std::exception& error) {
    trace(std::string("the draft of the plain body fails: ") + error.what());
    because("is not what stops it: with the feature taken away, the drafted faces cannot be tilted either");
    throw;
  }
  if (cutouts && !none_in(pieces_of(cut_out, tilted_plain), result->occt(), TopAbs_IN)) {
    throw DraftRefused("draft failed; the draft adds material in front of a cut-out that breaks out through a "
                       "drafted face, which would close it");
  }
  if (protrusions && !none_in(pieces_of(stand_out, tilted_plain), result->occt(), TopAbs_OUT)) {
    throw DraftRefused("draft failed; the draft takes material away under a feature standing on a drafted face, "
                       "which would come apart from the body");
  }
  if (cutouts) {
    const ShapePtr regions = named(cut_out);
    BRepAlgoAPI_Cut recut;
    run_boolean(recut, result->occt(), regions->occt());
    if (!recut.IsDone() || recut.HasErrors()) {
      because("cannot be cut out of the drafted faces again after the draft");
      throw std::runtime_error("the draft could not cut the features it runs into out of the drafted faces");
    }
    FaceNamer namer(recut.Shape());
    namer.carry(recut, *result);
    namer.carry(recut, *regions);
    namer.finish();
    result = namer.shape();
  }
  if (protrusions) {
    const ShapePtr regions = named(stand_out);
    BRepAlgoAPI_Fuse rejoin;
    run_boolean(rejoin, result->occt(), regions->occt());
    if (!rejoin.IsDone() || rejoin.HasErrors()) {
      because("cannot be joined to the drafted faces again after the draft");
      throw std::runtime_error("the draft could not join the features it runs into to the drafted faces");
    }
    FaceNamer namer(rejoin.Shape());
    namer.carry(rejoin, *result);
    namer.carry(rejoin, *regions);
    namer.finish();
    result = namer.shape();
  }
  if (solid_count(result->occt()) != solid_count(whole)) {
    throw DraftRefused("draft failed; the features the drafted faces run into would come apart from the body");
  }
  return result;
}

namespace {

// A solid of the shell, its material inside the shell (an inner shell of a
// solid faces the other way).
TopoDS_Shape solid_of(const TopoDS_Shape& shell) {
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  if (region_volume(solid) < 0.0) {
    builder.MakeSolid(solid);
    builder.Add(solid, shell.Reversed());
  }
  return solid;
}

// The closed hollows of the shape's solids (their shells other than the
// outer one), each as a solid of its own.
std::vector<TopoDS_Shape> hollows_of(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Shape> hollows;
  for (TopExp_Explorer s(shape, TopAbs_SOLID); s.More(); s.Next()) {
    const TopoDS_Solid& solid = TopoDS::Solid(s.Current());
    const TopoDS_Shell outer = BRepClass3d::OuterShell(solid);
    for (TopoDS_Iterator it(solid); it.More(); it.Next()) {
      if (it.Value().ShapeType() == TopAbs_SHELL && !it.Value().IsSame(outer)) {
        hollows.push_back(solid_of(it.Value()));
      }
    }
  }
  return hollows;
}

// The shape's solids with their outer shells only.
TopoDS_Shape outer_solids(const TopoDS_Shape& shape) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (TopExp_Explorer s(shape, TopAbs_SOLID); s.More(); s.Next()) {
    builder.Add(compound, solid_of(BRepClass3d::OuterShell(TopoDS::Solid(s.Current()))));
  }
  return compound;
}

// Whether some hollow reaches out of `outer` (more than a sliver of its
// volume lies outside it). False where the boolean fails.
bool reaches_out(const std::vector<TopoDS_Shape>& hollows, const TopoDS_Shape& outer) {
  for (const TopoDS_Shape& hollow : hollows) {
    BRepAlgoAPI_Cut outside;
    run_boolean(outside, hollow, outer);
    if (!outside.IsDone() || outside.HasErrors()) {
      continue;
    }
    const double slack = 1.0e-6 * std::max(1.0, std::abs(precise_volume(hollow)));
    if (solid_count(outside.Shape()) > 0 && precise_volume(outside.Shape()) > slack) {
      return true;
    }
  }
  return false;
}

const char* const kIntoHollow =
    "draft failed; at this angle the drafted faces would cut through the body's wall into its closed hollow "
    "inside";

} // namespace

ShapePtr draft_keeping_hollows(const Shape& body, const std::vector<int>& faces, const DraftOf& draft) {
  const std::vector<TopoDS_Shape> hollows = hollows_of(body.occt());
  if (hollows.empty()) {
    return draft(body, faces);
  }
  ShapePtr result;
  try {
    result = draft(body, faces);
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error&) {
    const std::exception_ptr failure = std::current_exception();
    // The body without its hollows, drafted alike: where the hollows reach
    // out of it, that is why the draft fails.
    const TopoDS_Shape outer = outer_solids(body.occt());
    ShapeMap outer_faces;
    TopExp::MapShapes(outer, TopAbs_FACE, outer_faces);
    std::vector<Shape::NamedFace> named;
    for (int i = 0; i < body.face_count(); ++i) {
      if (outer_faces.Contains(body.face(i))) {
        named.push_back({body.face(i), body.face_names(i)});
      }
    }
    const Shape plain(outer, named);
    std::vector<int> own;
    for (const int f : faces) {
      const int index = plain.face_index(body.face(f));
      if (index < 0) {
        // A drafted face of a hollow: the outer shell alone does not tell.
        std::rethrow_exception(failure);
      }
      own.push_back(index);
    }
    ShapePtr drafted_outer;
    try {
      drafted_outer = draft(plain, own);
    } catch (const Cancelled&) {
      throw;
    } catch (const std::invalid_argument&) {
      // Refused in words (a side that narrows to a point): so is the body.
      throw;
    } catch (const std::exception&) {
      std::rethrow_exception(failure);
    }
    if (reaches_out(hollows, drafted_outer->occt())) {
      draft_trace("a closed hollow reaches out of the drafted outer shell");
      throw std::invalid_argument(kIntoHollow);
    }
    std::rethrow_exception(failure);
  }
  // A draft that succeeded leaves the hollows as they were: its outer shell
  // must still hold them.
  if (reaches_out(hollows_of(result->occt()), outer_solids(result->occt()))) {
    draft_trace("a closed hollow reaches out of the drafted outer shell");
    throw std::invalid_argument(kIntoHollow);
  }
  return result;
}

} // namespace mitcad::geometry::detail
