// SPDX-License-Identifier: MIT
#include "standing_material.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <map>
#include <utility>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BOPAlgo_Alerts.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ChFi3d.hxx>
#include <ChFiDS_TypeOfConcavity.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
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
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/cancel.hpp"

#include "history.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

using ShapeList = NCollection_List<TopoDS_Shape>;

bool among(const std::vector<int>& list, int value) {
  return std::find(list.begin(), list.end(), value) != list.end();
}

double tolerance_of(const TopoDS_Shape& shape) {
  return std::max(1.0e-6, 2.0 * BRep_Tool::MaxTolerance(shape, TopAbs_VERTEX));
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

// A boolean that leaves its inputs as they are.
template <class Operation>
TopoDS_Shape made_of(const TopoDS_Shape& object, const TopoDS_Shape& tool) {
  Operation operation;
  ShapeList objects;
  ShapeList tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.Build();
  if (!operation.IsDone() || operation.HasErrors()) {
    throw Standard_Failure("a boolean with material standing beside an edge failed");
  }
  return operation.Shape();
}

ChFiDS_TypeOfConcavity meeting_of(const Shape& body, int edge) {
  const std::array<int, 2> faces = body.edge_faces(edge);
  if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1] || BRep_Tool::Degenerated(body.edge(edge))) {
    return ChFiDS_Other;
  }
  return ChFi3d::DefineConnectType(body.edge(edge), body.face(faces[0]), body.face(faces[1]), 1.0e-4, false);
}

// `face` on the same surface with the wires that `keep` takes: those of the
// face as they are or, with `turned`, the space inside them, facing back.
template <class Keep>
TopoDS_Face with_wires(const TopoDS_Face& face, bool turned, Keep&& keep) {
  const BRep_Builder builder;
  TopoDS_Face made = TopoDS::Face(face.EmptyCopied().Oriented(TopAbs_FORWARD));
  builder.NaturalRestriction(made, false);
  for (TopoDS_Iterator it(face.Oriented(TopAbs_FORWARD)); it.More(); it.Next()) {
    if (keep(it.Value())) {
      builder.Add(made, turned ? it.Value().Reversed() : it.Value());
    }
  }
  return TopoDS::Face(made.Oriented(turned ? TopAbs::Reverse(face.Orientation()) : face.Orientation()));
}

bool listed(const std::vector<TopoDS_Shape>& shapes, const TopoDS_Shape& shape) {
  return std::any_of(shapes.begin(), shapes.end(), [&](const TopoDS_Shape& s) { return s.IsSame(shape); });
}

// What stands on the loop `wire` of face `n`, taken off there: its faces, all
// those reached from the loop without crossing `n`, and the solid of them and
// of the face closed under it. False where it is not free there: it reaches a
// face beside a dressed edge, its foot is the face's outline or holds such an
// edge, or the closed face is not in the body all over.
bool taken_off(const Shape& body, const std::vector<int>& owner, const std::vector<int>& beside, int n,
               const TopoDS_Shape& outer, const TopoDS_Shape& wire, StandingMaterial& at) {
  std::vector<int> walls;
  const auto reach_over = [&](const TopoDS_Shape& edges) {
    for (TopExp_Explorer ex(edges, TopAbs_EDGE); ex.More(); ex.Next()) {
      const int e = body.edge_index(ex.Current());
      if (e < 0 || BRep_Tool::Degenerated(TopoDS::Edge(ex.Current()))) {
        continue;
      }
      for (const int f : body.edge_faces(e)) {
        if (f >= 0 && f != n && !among(walls, f)) {
          walls.push_back(f);
        }
      }
    }
  };
  reach_over(wire);
  for (std::size_t i = 0; i < walls.size(); ++i) {
    if (among(beside, walls[i])) {
      return false;
    }
    reach_over(body.face(walls[i]));
  }
  // (Every loop it stands on: an arch has two.)
  const TopoDS_Face& face = body.face(n);
  std::vector<TopoDS_Shape> loops;
  for (TopExp_Explorer wx(face, TopAbs_WIRE); wx.More(); wx.Next()) {
    bool its = false;
    bool dressed = false;
    for (TopExp_Explorer ex(wx.Current(), TopAbs_EDGE); ex.More(); ex.Next()) {
      const int e = body.edge_index(ex.Current());
      if (e < 0) {
        return false;
      }
      const std::array<int, 2> faces = body.edge_faces(e);
      its = its || among(walls, faces[0]) || among(walls, faces[1]);
      dressed = dressed || owner[static_cast<std::size_t>(e)] >= 0;
    }
    if (its && (dressed || wx.Current().IsSame(outer))) {
      return false;
    }
    if (its) {
      loops.push_back(wx.Current());
    }
  }
  const BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  for (const int f : walls) {
    builder.Add(shell, body.face(f));
  }
  for (const TopoDS_Shape& loop : loops) {
    const TopoDS_Face under =
        with_wires(face, true, [&](const TopoDS_Shape& w) { return w.IsSame(loop); });
    // (A bore that goes on down through the face leaves a hole in it there.)
    const double area = spanned_area_of(under);
    if (!(area > 0.0) || spanned_area_of(made_of<BRepAlgoAPI_Common>(under, body.occt())) < area * (1.0 - 1.0e-6)) {
      return false;
    }
    builder.Add(shell, under);
  }
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  if (!BRepCheck_Analyzer(solid).IsValid() || !(volume_of(solid) > 0.0)) {
    return false;
  }
  at.walls = walls;
  at.loops = loops;
  at.solid = BRepBuilderAPI_Copy(solid).Shape();
  return true;
}

// The body's material past the plane of face `n` that stands on the loop
// `wire`; null on another surface.
TopoDS_Shape material_past(const Shape& body, int n, const TopoDS_Shape& wire, double tolerance) {
  const TopoDS_Face& face = body.face(n);
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Plane) {
    return {};
  }
  const gp_Pln plane = surface.Plane();
  gp_Vec out(plane.Axis().Direction());
  if (!plane.Direct()) {
    out.Reverse();
  }
  if (face.Orientation() == TopAbs_REVERSED) {
    out.Reverse();
  }
  Bnd_Box box;
  BRepBndLib::Add(body.occt(), box);
  box.Enlarge(1.0);
  const TopoDS_Shape side =
      made_of<BRepAlgoAPI_Common>(BRepPrimAPI_MakeBox(box.CornerMin(), box.CornerMax()).Shape(),
                                  BRepPrimAPI_MakeHalfSpace(BRepBuilderAPI_MakeFace(plane).Face(),
                                                            plane.Location().Translated(out))
                                      .Solid());
  const TopoDS_Shape past = made_of<BRepAlgoAPI_Common>(body.occt(), side);
  const BRep_Builder builder;
  TopoDS_Compound found;
  builder.MakeCompound(found);
  bool any = false;
  for (TopExp_Explorer ex(past, TopAbs_SOLID); ex.More(); ex.Next()) {
    const BRepExtrema_DistShapeShape nearest(ex.Current(), wire);
    if (nearest.IsDone() && nearest.NbSolution() > 0 && nearest.Value() <= tolerance) {
      builder.Add(found, ex.Current());
      any = true;
    }
  }
  return any ? BRepBuilderAPI_Copy(found).Shape() : TopoDS_Shape();
}

} // namespace

std::vector<StandingMaterial> standing_material(const Shape& body, const std::vector<int>& owner, double contact) {
  std::vector<StandingMaterial> found;
  if (!(contact > 0.0) || owner.size() < static_cast<std::size_t>(body.edge_count())) {
    return found;
  }
  // The concave dressed edges of each face.
  std::map<int, std::vector<int>> concave;
  std::vector<int> beside;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (owner[static_cast<std::size_t>(e)] < 0) {
      continue;
    }
    const bool fills = meeting_of(body, e) == ChFiDS_Concave;
    for (const int f : body.edge_faces(e)) {
      if (f >= 0) {
        beside.push_back(f);
        if (fills) {
          concave[f].push_back(e);
        }
      }
    }
  }
  if (concave.empty()) {
    return found;
  }
  const double tolerance = tolerance_of(body.occt());
  for (const auto& [n, edges] : concave) {
    const TopoDS_Face& face = body.face(n);
    const TopoDS_Wire outer = BRepTools::OuterWire(face);
    std::vector<TopoDS_Shape> seen;
    for (TopExp_Explorer wx(face, TopAbs_WIRE); wx.More(); wx.Next()) {
      throw_if_cancelled();
      const TopoDS_Shape wire = wx.Current();
      if (wire.IsSame(outer) || listed(seen, wire)) {
        continue;
      }
      // (A foot: not a loop that holds a dressed edge, nor a hole's rim,
      // convex all round.)
      StandingMaterial at;
      bool foot = true;
      bool rises = false;
      for (TopExp_Explorer ex(wire, TopAbs_EDGE); ex.More() && foot; ex.Next()) {
        const int e = body.edge_index(ex.Current());
        foot = e >= 0 && owner[static_cast<std::size_t>(e)] < 0;
        if (foot && !rises && meeting_of(body, e) != ChFiDS_Convex) {
          rises = true;
          const std::array<int, 2> faces = body.edge_faces(e);
          at.wall = faces[0] == n ? faces[1] : faces[0];
        }
      }
      if (!foot || !rises || at.wall < 0) {
        continue;
      }
      Bnd_Box near_wire;
      BRepBndLib::Add(wire, near_wire);
      near_wire.Enlarge(contact + tolerance);
      at.face = n;
      for (const int e : edges) {
        Bnd_Box near_edge;
        BRepBndLib::Add(body.edge(e), near_edge);
        if (near_wire.IsOut(near_edge)) {
          continue;
        }
        const BRepExtrema_DistShapeShape nearest(wire, body.edge(e));
        if (nearest.IsDone() && nearest.NbSolution() > 0 && nearest.Value() <= contact + tolerance &&
            (at.edge < 0 || nearest.Value() < at.clear)) {
          at.edge = e;
          at.clear = nearest.Value();
        }
      }
      if (at.edge < 0) {
        continue;
      }
      if (taken_off(body, owner, beside, n, outer, wire, at)) {
        seen.insert(seen.end(), at.loops.begin(), at.loops.end());
      } else {
        at.solid = material_past(body, n, wire, tolerance);
      }
      if (!at.solid.IsNull()) {
        found.push_back(std::move(at));
      }
    }
  }
  return found;
}

bool holds_standing(const Shape& result, const std::vector<StandingMaterial>& standing) {
  return std::all_of(standing.begin(), standing.end(), [&](const StandingMaterial& at) {
    throw_if_cancelled();
    // (Where the two share a face, the cut may leave a skin as thick as they
    // are exact.)
    const double skin = 10.0 * tolerance_of(at.solid) * area_of(at.solid);
    return std::abs(volume_of(made_of<BRepAlgoAPI_Cut>(at.solid, result.occt()))) <= skin;
  });
}

std::optional<Cutouts> without_standing(const Shape& body, const std::vector<int>& owner,
                                        const std::vector<StandingMaterial>& standing) {
  std::vector<int> gone;
  std::map<int, std::vector<TopoDS_Shape>> loops;
  const BRep_Builder builder;
  Cutouts result;
  TopoDS_Compound none;
  TopoDS_Compound rejoin;
  builder.MakeCompound(none);
  builder.MakeCompound(rejoin);
  for (const StandingMaterial& at : standing) {
    if (at.walls.empty()) {
      return std::nullopt;
    }
    // (One seen from two faces, a pin in the corner's other face too.)
    if (among(gone, at.walls.front())) {
      return std::nullopt;
    }
    gone.insert(gone.end(), at.walls.begin(), at.walls.end());
    std::vector<TopoDS_Shape>& on_face = loops[at.face];
    on_face.insert(on_face.end(), at.loops.begin(), at.loops.end());
    builder.Add(rejoin, at.solid);
  }
  for (const auto& on_face : loops) {
    if (among(gone, on_face.first)) {
      return std::nullopt; // (material standing on material that stands there)
    }
  }
  TopExp_Explorer sx(body.occt(), TopAbs_SOLID);
  if (!sx.More()) {
    return std::nullopt;
  }
  const TopoDS_Shape solid = sx.Current();
  sx.Next();
  if (sx.More()) {
    return std::nullopt;
  }
  const occ::handle<BRepTools_History> history = new BRepTools_History();
  TopoDS_Solid cleared;
  builder.MakeSolid(cleared);
  for (TopExp_Explorer shells(solid, TopAbs_SHELL); shells.More(); shells.Next()) {
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    bool any = false;
    for (TopExp_Explorer fx(shells.Current(), TopAbs_FACE); fx.More(); fx.Next()) {
      const int f = body.face_index(fx.Current());
      if (f < 0) {
        return std::nullopt;
      }
      if (among(gone, f)) {
        history->Remove(fx.Current());
        continue;
      }
      TopoDS_Shape kept = fx.Current();
      const auto on_face = loops.find(f);
      if (on_face != loops.end()) {
        kept = with_wires(TopoDS::Face(kept), false,
                          [&](const TopoDS_Shape& w) { return !listed(on_face->second, w); });
        history->AddModified(fx.Current(), kept);
      }
      builder.Add(shell, kept);
      any = true;
    }
    if (any) {
      shell.Closed(BRep_Tool::IsClosed(shell));
      builder.Add(cleared, shell);
    }
  }
  if (!BRepCheck_Analyzer(cleared).IsValid()) {
    return std::nullopt;
  }
  FaceNamer namer(cleared);
  namer.carry(*history, body);
  namer.finish();
  result.body = namer.shape();
  result.recut = none;
  result.rejoin = rejoin;
  result.owner.assign(static_cast<std::size_t>(result.body->edge_count()), -1);
  for (int e = 0; e < body.edge_count(); ++e) {
    const int s = owner[static_cast<std::size_t>(e)];
    if (s < 0) {
      continue;
    }
    const int i = result.body->edge_index(body.edge(e));
    if (i < 0) {
      return std::nullopt; // (an edge of what stands there)
    }
    result.owner[static_cast<std::size_t>(i)] = s;
    for (const int f : body.edge_faces(e)) {
      if (f >= 0 && !among(result.faces, f)) {
        result.faces.push_back(f);
      }
    }
  }
  result.faces.insert(result.faces.end(), gone.begin(), gone.end());
  return result;
}

namespace {

// More faces than this are no pin or rib's stump, but a part of the body.
constexpr std::size_t kMostParting = 64;

// What stands between two ends of dressed edges of the faces `sides`: its faces.
struct Parting {
  std::array<int, 2> sides{};
  int set = -1;
  int ends = 0;
  std::vector<int> walls;
};

std::vector<Parting> parting_of(const Shape& body, const std::vector<int>& owner) {
  std::vector<Parting> found;
  if (owner.size() < static_cast<std::size_t>(body.edge_count())) {
    return found;
  }
  const auto sides_of = [&](int e) {
    std::array<int, 2> sides = body.edge_faces(e);
    std::sort(sides.begin(), sides.end());
    return sides;
  };
  std::vector<int> dressed;
  std::vector<int> beside;
  for (int e = 0; e < body.edge_count(); ++e) {
    if (owner[static_cast<std::size_t>(e)] < 0) {
      continue;
    }
    const std::array<int, 2> sides = sides_of(e);
    if (sides[0] < 0 || sides[0] == sides[1]) {
      return found;
    }
    dressed.push_back(e);
    beside.insert(beside.end(), sides.begin(), sides.end());
  }
  NCollection_IndexedDataMap<TopoDS_Shape, ShapeList, TopTools_ShapeMapHasher> edges_at;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_VERTEX, TopAbs_EDGE, edges_at);
  for (const int e : dressed) {
    const std::array<int, 2> sides = sides_of(e);
    const TopoDS_Vertex first = TopExp::FirstVertex(body.edge(e));
    const TopoDS_Vertex last = TopExp::LastVertex(body.edge(e));
    if (first.IsNull() || last.IsNull() || first.IsSame(last)) {
      continue;
    }
    for (const TopoDS_Vertex& end : {first, last}) {
      // The one other edge of either face there, a foot of what stands there.
      std::array<int, 2> feet{-1, -1};
      bool parted = true;
      for (ShapeList::Iterator it(edges_at.FindFromKey(end)); it.More() && parted; it.Next()) {
        const int other = body.edge_index(it.Value());
        if (other == e || other < 0 || BRep_Tool::Degenerated(body.edge(other))) {
          continue;
        }
        const std::array<int, 2> at = sides_of(other);
        if (at[0] < 0 || at[0] == at[1]) {
          continue; // (a seam)
        }
        if (at == sides) {
          parted = false; // (the edge goes on)
          break;
        }
        for (std::size_t k = 0; k < 2; ++k) {
          if (at[0] == sides[k] || at[1] == sides[k]) {
            parted = parted && feet[k] < 0;
            feet[k] = other;
          }
        }
      }
      if (!parted || feet[0] < 0 || feet[1] < 0 || meeting_of(body, feet[0]) != ChFiDS_Concave ||
          meeting_of(body, feet[1]) != ChFiDS_Concave) {
        continue;
      }
      Parting at;
      at.sides = sides;
      at.set = owner[static_cast<std::size_t>(e)];
      at.ends = 1;
      const auto reach_over = [&](int edge) {
        for (const int f : body.edge_faces(edge)) {
          if (f >= 0 && f != sides[0] && f != sides[1] && !among(at.walls, f)) {
            at.walls.push_back(f);
          }
        }
      };
      reach_over(feet[0]);
      reach_over(feet[1]);
      bool apart = true;
      for (std::size_t i = 0; i < at.walls.size() && apart; ++i) {
        apart = at.walls.size() <= kMostParting && !among(beside, at.walls[i]);
        for (TopExp_Explorer ex(body.face(at.walls[i]), TopAbs_EDGE); ex.More() && apart; ex.Next()) {
          reach_over(body.edge_index(ex.Current()));
        }
      }
      if (!apart) {
        continue;
      }
      std::sort(at.walls.begin(), at.walls.end());
      const auto same = std::find_if(found.begin(), found.end(), [&](const Parting& p) {
        return p.sides == at.sides && p.set == at.set && p.walls == at.walls;
      });
      if (same == found.end()) {
        found.push_back(std::move(at));
      } else {
        ++same->ends;
      }
    }
  }
  found.erase(std::remove_if(found.begin(), found.end(), [](const Parting& p) { return p.ends != 2; }), found.end());
  if (found.empty()) {
    return found;
  }
  if (std::any_of(dressed.begin(), dressed.end(), [&](int e) { return meeting_of(body, e) != ChFiDS_Concave; })) {
    return {};
  }
  // (A piece of the same two faces' edge that is not dressed.)
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> sides = sides_of(e);
    for (const Parting& p : found) {
      if (sides == p.sides && owner[static_cast<std::size_t>(e)] != p.set) {
        return {};
      }
    }
  }
  return found;
}

} // namespace

bool parts_dressed_edges(const Shape& body, const std::vector<int>& owner) { return !parting_of(body, owner).empty(); }

std::optional<Cutouts> without_parting(const Shape& body, const std::vector<int>& owner) {
  const std::vector<Parting> parting = parting_of(body, owner);
  if (parting.empty()) {
    return std::nullopt;
  }
  throw_if_cancelled();
  std::vector<int> gone;
  for (const Parting& p : parting) {
    for (const int f : p.walls) {
      if (!among(gone, f)) {
        gone.push_back(f);
      }
    }
  }
  BRepAlgoAPI_Defeaturing removal;
  removal.SetShape(body.occt());
  for (const int f : gone) {
    removal.AddFaceToRemove(body.face(f));
  }
  removal.SetStopAtFirstFailure(true);
  removal.SetRunParallel(false);
  removal.SetToFillHistory(true);
  build(removal);
  if (!removal.IsDone() || removal.HasErrors() ||
      removal.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature)) ||
      !BRepCheck_Analyzer(removal.Shape()).IsValid()) {
    return std::nullopt;
  }
  const TopoDS_Shape& cleared = removal.Shape();
  // What was taken off: with the rest it makes up the body, no more and no less.
  const TopoDS_Shape taken = made_of<BRepAlgoAPI_Cut>(body.occt(), cleared);
  const double whole = std::abs(closed_volume_of(body.occt()));
  const double off = std::abs(closed_volume_of(taken));
  const double skin = 10.0 * tolerance_of(taken) * spanned_area_of(taken);
  if (!(off > skin) || !BRepCheck_Analyzer(taken).IsValid() ||
      std::abs(whole - std::abs(closed_volume_of(cleared)) - off) > skin + 1.0e-9 * whole) {
    return std::nullopt;
  }
  const occ::handle<BRepTools_History> history = removal.History();
  FaceNamer namer(cleared);
  namer.carry(*history, body);
  namer.finish();
  const BRep_Builder builder;
  TopoDS_Compound none;
  builder.MakeCompound(none);
  Cutouts result;
  result.body = namer.shape();
  result.recut = none;
  result.rejoin = BRepBuilderAPI_Copy(taken).Shape();
  const Shape& made = *result.body;
  result.owner.assign(static_cast<std::size_t>(made.edge_count()), -1);
  // The dressed edges there: of a parted one, all between what its two faces are now.
  const auto now = [&](const TopoDS_Shape& was) {
    std::vector<TopoDS_Shape> images;
    for (ShapeList::Iterator it(history->Modified(was)); it.More(); it.Next()) {
      images.push_back(it.Value());
    }
    if (images.empty() && !history->IsRemoved(was)) {
      images.push_back(was);
    }
    return images;
  };
  for (const Parting& p : parting) {
    std::array<std::vector<int>, 2> sides;
    for (std::size_t k = 0; k < 2; ++k) {
      for (const TopoDS_Shape& image : now(body.face(p.sides[k]))) {
        sides[k].push_back(made.face_index(image));
      }
    }
    for (int e = 0; e < made.edge_count(); ++e) {
      const std::array<int, 2> at = made.edge_faces(e);
      if ((among(sides[0], at[0]) && among(sides[1], at[1])) || (among(sides[0], at[1]) && among(sides[1], at[0]))) {
        result.owner[static_cast<std::size_t>(e)] = p.set;
      }
    }
  }
  for (int e = 0; e < body.edge_count(); ++e) {
    const int s = owner[static_cast<std::size_t>(e)];
    if (s < 0) {
      continue;
    }
    std::array<int, 2> beside = body.edge_faces(e);
    for (const int f : beside) {
      if (!among(result.faces, f)) {
        result.faces.push_back(f);
      }
    }
    std::sort(beside.begin(), beside.end());
    if (std::any_of(parting.begin(), parting.end(), [&](const Parting& p) { return p.sides == beside; })) {
      continue;
    }
    const std::vector<TopoDS_Shape> images = now(body.edge(e));
    for (const TopoDS_Shape& image : images) {
      const int i = made.edge_index(image);
      if (i < 0) {
        return std::nullopt;
      }
      result.owner[static_cast<std::size_t>(i)] = s;
    }
    if (images.empty()) {
      return std::nullopt; // (a dressed edge went with it)
    }
  }
  result.faces.insert(result.faces.end(), gone.begin(), gone.end());
  return result;
}

} // namespace mitcad::geometry::detail
