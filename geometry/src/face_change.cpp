// SPDX-License-Identifier: MIT
#include "face_change.hpp"

#include <algorithm>
#include <unordered_map>

#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_TShape.hxx>

#include "mitcad/analysis/common.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {
namespace {

// An outline of a lost plane face: the face, its place among the face's
// children, and how many edges it has.
struct Outline {
  std::size_t face = 0;
  std::size_t child = 0;
  std::size_t edges = 0;
  bool shared = false;
};

// An edge as an outline of a lost face uses it.
struct Use {
  TopoDS_Shape edge;
  std::size_t outline = 0;
};

using Uses = std::unordered_map<const TopoDS_TShape*, std::vector<Use>>;

// The plane a face lies on, with where it stands; null for a face on another
// surface, and for a face that is itself placed (its outlines are then not
// its own children as they are).
occ::handle<Geom_Surface> plane_of(const TopoDS_Face& face, TopLoc_Location& location) {
  if (!face.Location().IsIdentity()) {
    return {};
  }
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  if (occ::down_cast<Geom_Plane>(surface).IsNull()) {
    return {};
  }
  return surface;
}

std::vector<TopoDS_Shape> edges_of(const TopoDS_Shape& outline) {
  std::vector<TopoDS_Shape> edges;
  for (TopExp_Explorer it(outline, TopAbs_EDGE); it.More(); it.Next()) {
    edges.push_back(it.Current());
  }
  return edges;
}

// Adds the face without the outlines marked in `shared` to the compound; not
// at all when none is left (a face without outlines would be the whole plane).
void add_without(BRep_Builder& builder, TopoDS_Compound& compound, const TopoDS_Face& face,
                 const std::vector<bool>& shared, bool reversed) {
  if (std::none_of(shared.begin(), shared.end(), [](bool s) { return s; })) {
    builder.Add(compound, reversed ? face.Reversed() : TopoDS_Shape(face));
    return;
  }
  TopoDS_Face rest = TopoDS::Face(face.Oriented(TopAbs_FORWARD).EmptyCopied());
  builder.NaturalRestriction(rest, false);
  bool any = false;
  std::size_t child = 0;
  for (TopoDS_Iterator it(face, false, false); it.More(); it.Next(), ++child) {
    if (child < shared.size() && shared[child]) {
      continue;
    }
    builder.Add(rest, it.Value());
    any = any || it.Value().ShapeType() == TopAbs_WIRE;
  }
  if (any) {
    const TopoDS_Shape used = rest.Oriented(face.Orientation());
    builder.Add(compound, reversed ? used.Reversed() : used);
  }
}

} // namespace

FaceChange face_change(const TopoDS_Shape& body, const TopoDS_Shape& piece) {
  FaceChange change;
  ShapeMap own;
  std::vector<TopoDS_Shape> faces;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    if (own.Add(it.Current()) > static_cast<int>(faces.size())) {
      faces.push_back(it.Current());
    } else {
      change.repeated = true;
    }
  }
  change.body_faces = faces.size();
  std::vector<bool> kept(faces.size(), false);
  for (TopExp_Explorer it(piece, TopAbs_FACE); it.More(); it.Next()) {
    const int index = own.FindIndex(it.Current());
    const auto at = static_cast<std::size_t>(index - 1);
    if (index > 0 && !kept[at] && faces[at].Orientation() == it.Current().Orientation()) {
      kept[at] = true;
      change.kept.push_back(index - 1);
    } else {
      change.kept.push_back(-1);
      change.added.push_back(TopoDS::Face(it.Current()));
    }
  }
  for (std::size_t i = 0; i < faces.size(); ++i) {
    if (!kept[i]) {
      change.lost.push_back(TopoDS::Face(faces[i]));
    }
  }
  return change;
}

double volume_added(const FaceChange& change) {
  Uses uses;
  std::vector<Outline> outlines;
  std::vector<std::vector<bool>> lost_shared(change.lost.size());
  std::vector<std::vector<bool>> added_shared(change.added.size());
  for (std::size_t f = 0; f < change.lost.size(); ++f) {
    TopLoc_Location location;
    if (plane_of(change.lost[f], location).IsNull()) {
      continue;
    }
    // (The iterator turns the outlines as the face is used: an edge that two
    // faces use the same way then adds the same to both.)
    for (TopoDS_Iterator it(change.lost[f]); it.More(); it.Next()) {
      const std::size_t child = lost_shared[f].size();
      lost_shared[f].push_back(false);
      if (it.Value().ShapeType() != TopAbs_WIRE) {
        continue;
      }
      const std::vector<TopoDS_Shape> edges = edges_of(it.Value());
      for (const TopoDS_Shape& edge : edges) {
        uses[edge.TShape().get()].push_back({edge, outlines.size()});
      }
      outlines.push_back({f, child, edges.size(), false});
    }
  }
  for (std::size_t f = 0; f < change.added.size() && !outlines.empty(); ++f) {
    TopLoc_Location location;
    const occ::handle<Geom_Surface> plane = plane_of(change.added[f], location);
    if (plane.IsNull()) {
      continue;
    }
    for (TopoDS_Iterator it(change.added[f]); it.More(); it.Next()) {
      added_shared[f].push_back(false);
      if (it.Value().ShapeType() != TopAbs_WIRE) {
        continue;
      }
      const std::vector<TopoDS_Shape> edges = edges_of(it.Value());
      if (edges.empty()) {
        continue;
      }
      const auto used_in = [&uses](const TopoDS_Shape& edge, std::size_t outline) {
        const auto found = uses.find(edge.TShape().get());
        return found != uses.end() &&
               std::any_of(found->second.begin(), found->second.end(), [&](const Use& use) {
                 return use.outline == outline && use.edge.IsEqual(edge);
               });
      };
      const auto first = uses.find(edges.front().TShape().get());
      if (first == uses.end()) {
        continue;
      }
      for (const Use& use : first->second) {
        Outline& outline = outlines[use.outline];
        if (outline.shared || outline.edges != edges.size()) {
          continue;
        }
        TopLoc_Location lost_location;
        if (plane_of(change.lost[outline.face], lost_location) != plane || !lost_location.IsEqual(location) ||
            !std::all_of(edges.begin(), edges.end(),
                         [&](const TopoDS_Shape& edge) { return used_in(edge, use.outline); })) {
          continue;
        }
        outline.shared = true;
        lost_shared[outline.face][outline.child] = true;
        added_shared[f].back() = true;
        break;
      }
    }
  }
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (std::size_t f = 0; f < change.added.size(); ++f) {
    add_without(builder, compound, change.added[f], added_shared[f], false);
  }
  for (std::size_t f = 0; f < change.lost.size(); ++f) {
    add_without(builder, compound, change.lost[f], lost_shared[f], true);
  }
  return analysis::volume_properties(compound).Mass();
}

} // namespace mitcad::geometry::detail
