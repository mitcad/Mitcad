// SPDX-License-Identifier: MIT
#include "mitcad/geometry/face_copy.hpp"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstddef>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopAbs.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "face_join.hpp"
#include "face_select.hpp"
#include "history.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/removed.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// Faces of `after` this far (mm) from every face of `before` are the
// features' own; the others are faces the two share. The bodies come from
// one another by the features' operations, so the shared faces coincide
// to the kernel's tolerance.
constexpr double kSlack = 1.0e-4;

// Pieces smaller than this share of the largest piece, or than this
// volume (mm^3), are slivers along the shared faces.
constexpr double kSliverShare = 1.0e-6;
constexpr double kSliverVolume = 1.0e-9;

// Planar faces lie in one plane to this distance (mm) and face each other
// to this angle (radians).
constexpr double kPlane = 1.0e-5;
constexpr double kAngle = 1.0e-7;

// The part of a seam face that no face lies under counts when it is larger
// than this share of the face and this area (mm^2).
constexpr double kUncoveredShare = 1.0e-6;
constexpr double kUncoveredArea = 1.0e-9;

// How far (mm) the cut that takes the material off an unsupported part
// starts below the seam's plane, and past the material's far end it
// reaches, so that no face of it lies in a face of the material.
constexpr double kMargin = 1.0;

std::vector<ShapePtr> pieces_of(const BooleanResult& result) {
  std::vector<std::pair<double, ShapePtr>> measured;
  double largest = 0.0;
  for (const BooleanPiece& piece : result.pieces) {
    const double v = volume(*piece.shape);
    largest = std::max(largest, v);
    measured.emplace_back(v, piece.shape);
  }
  std::vector<ShapePtr> out;
  for (auto& [v, shape] : measured) {
    if (v > kSliverShare * largest && v > kSliverVolume) {
      out.push_back(std::move(shape));
    }
  }
  return out;
}

// A planar face with its plane, its outward normal (out of the material)
// and its box.
struct Planar {
  TopoDS_Face face;
  gp_Pln plane;
  gp_Dir normal;
  Bnd_Box box;
};

std::vector<Planar> planar_faces(const Shape& body) {
  std::vector<Planar> out;
  for (int i = 0; i < body.face_count(); ++i) {
    const TopoDS_Face& face = body.face(i);
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    Planar planar;
    planar.face = face;
    planar.plane = surface.Plane();
    planar.normal = detail::planar_normal(face, planar.plane);
    BRepBndLib::Add(face, planar.box);
    if (planar.box.IsVoid()) {
      continue;
    }
    planar.box.Enlarge(kPlane);
    out.push_back(std::move(planar));
  }
  return out;
}

// Whether `candidate` lies in the plane of `face` (of the given normal and a
// point on it) and faces it.
bool facing(const Planar& candidate, const gp_Dir& normal, const gp_Pnt& point) {
  return candidate.normal.Dot(normal) < -(1.0 - kAngle) && std::abs(candidate.plane.Distance(point)) <= kPlane;
}

// Points inside the face: of a coarse grid over its parameter range, of a
// fine one for a narrow face; at most `most`, spread over the grid.
std::vector<gp_Pnt> interior_points(const TopoDS_Face& face, std::size_t most) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  BRepTopAdaptor_FClass2d classifier(face, Precision::PConfusion());
  std::vector<gp_Pnt2d> inside;
  for (const int cells : {5, 24}) {
    for (int a = 0; a < cells; ++a) {
      for (int b = 0; b < cells; ++b) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / cells, v0 + (v1 - v0) * (b + 0.5) / cells);
        if (classifier.Perform(uv) == TopAbs_IN) {
          inside.push_back(uv);
        }
      }
    }
    if (!inside.empty()) {
      break;
    }
  }
  std::vector<gp_Pnt> points;
  const BRepAdaptor_Surface surface(face);
  const std::size_t wanted = std::min(inside.size(), most);
  for (std::size_t k = 0; k < wanted; ++k) {
    const gp_Pnt2d& uv = inside[k * inside.size() / wanted];
    points.push_back(surface.Value(uv.X(), uv.Y()));
  }
  return points;
}

// The planar faces of `solid` that lie wholly on planar faces of `before`
// (facing them): a compound of those faces; null when there are none.
ShapePtr seam_of(const Shape& solid, const std::vector<Planar>& before) {
  BRep_Builder builder;
  TopoDS_Compound seam;
  builder.MakeCompound(seam);
  bool any = false;
  for (int i = 0; i < solid.face_count(); ++i) {
    const TopoDS_Face& face = solid.face(i);
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Dir normal = detail::planar_normal(face, surface.Plane());
    const std::vector<gp_Pnt> points = interior_points(face, 9);
    if (points.empty()) {
      continue;
    }
    const bool on = std::all_of(points.begin(), points.end(), [&](const gp_Pnt& p) {
      return std::any_of(before.begin(), before.end(), [&](const Planar& g) {
        return facing(g, normal, p) && !g.box.IsOut(p) &&
               BRepClass_FaceClassifier(g.face, p, Precision::Confusion()).State() != TopAbs_OUT;
      });
    });
    if (on) {
      builder.Add(seam, face);
      any = true;
    }
  }
  return any ? std::make_shared<Shape>(seam) : nullptr;
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

// The part of the planar face that none of the candidates (planar faces
// in its plane, facing it) covers: its faces.
std::vector<TopoDS_Face> uncovered(const TopoDS_Face& face, const std::vector<const Planar*>& candidates) {
  std::vector<TopoDS_Face> out;
  if (candidates.empty()) {
    out.push_back(face);
    return out;
  }
  // The candidates turned the way the face is, so that the same-domain
  // faces take their part off it.
  NCollection_List<TopoDS_Shape> tools;
  for (const Planar* candidate : candidates) {
    tools.Append(candidate->face.Reversed());
  }
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(face);
  BRepAlgoAPI_Cut cut;
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  cut.SetNonDestructive(true);
  detail::build(cut);
  if (!cut.IsDone() || cut.HasErrors()) {
    throw std::runtime_error("the part of a seam no face lies under could not be worked out");
  }
  const double whole = area_of(face);
  for (TopExp_Explorer it(cut.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face piece = TopoDS::Face(it.Current());
    if (area_of(piece) > std::max(kUncoveredShare * whole, kUncoveredArea)) {
      out.push_back(piece);
    }
  }
  return out;
}

// The prism of a seam's uncovered face through the material over it: from
// kMargin below the seam's plane (along the seam's outward normal) to
// `length` above it.
TopoDS_Shape column(const TopoDS_Face& part, const gp_Dir& normal, double length) {
  gp_Trsf down;
  down.SetTranslation(gp_Vec(normal) * kMargin);
  const TopoDS_Shape start = BRepBuilderAPI_Transform(part, down, true).Shape();
  TopoDS_Shape prism = BRepPrimAPI_MakePrism(start, gp_Vec(normal) * -(length + kMargin)).Shape();
  GProp_GProps props;
  BRepGProp::VolumeProperties(prism, props);
  if (props.Mass() < 0.0) {
    prism.Reverse();
  }
  return prism;
}

// The added material of `after`'s own faces matches the cut's piece when
// their volumes agree within this share of the larger and their boxes'
// corners within this share of the box's diagonal (the cut differs from
// the exact material only by its noise where a face leaves the body
// tangentially, mitcad#3815).
constexpr double kSameVolume = 1.0e-3;
constexpr double kSameBox = 1.0e-3;

double signed_volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

bool same_material(const Shape& a, const Shape& b) {
  const double va = volume(a);
  const double vb = volume(b);
  if (!(std::abs(va - vb) <= kSameVolume * std::max(std::abs(va), std::abs(vb)))) {
    return false;
  }
  Bnd_Box box_a;
  Bnd_Box box_b;
  BRepBndLib::Add(a.occt(), box_a);
  BRepBndLib::Add(b.occt(), box_b);
  if (box_a.IsVoid() || box_b.IsVoid()) {
    return false;
  }
  const double slack = kSameBox * std::sqrt(box_a.SquareExtent()) + Precision::Confusion();
  return box_a.CornerMin().Distance(box_b.CornerMin()) <= slack &&
         box_a.CornerMax().Distance(box_b.CornerMax()) <= slack;
}

// (mitcad#3815) The material `after` has and `before` lacks, made of the
// faces the features made themselves instead of a boolean of the two
// bodies: each connected set of the faces of `after` that lie apart from
// `before` (faces_apart), closed by the part of the face of the body it
// stands on, a face of that face's surface bounded by the hole the
// features left in it (its edges are the features' own, shared with
// their faces). The cut of `after` by `before` finds where a rounding at
// a feature's foot leaves the body's face tangentially only to the
// kernel's tolerance: the rounding of an emboss's foot on a revolved vase
// came out 0.009 % smaller in area, and a pattern built once of it was
// refused by its result check. Here every face the features made is
// `after`'s own, exactly. A set of faces whose edges with the body are not
// whole holes of faces of the body (a boss across an edge of the body, a
// pocket's rim on two faces) gives none, as does a solid that is not
// valid; a set that encloses no material (its faces facing away from
// it: a pocket's walls, removed material) is left out. Kept only where
// the solids are the cut's pieces (`cut`, in their order) to the cut's
// noise (same_material); none otherwise, and the cut's pieces stand.
std::optional<std::vector<ShapePtr>> of_own_faces(const Shape& before, const Shape& after,
                                                  const std::vector<ShapePtr>& cut) {
  if (cut.empty()) {
    return std::nullopt;
  }
  const int count = after.face_count();
  std::vector<bool> made(static_cast<std::size_t>(count), false);
  bool any = false;
  for (const int i : faces_apart(after, before, kSlack)) {
    made[static_cast<std::size_t>(i)] = true;
    any = true;
  }
  if (!any) {
    return std::nullopt;
  }
  ShapeMap faces;
  for (int i = 0; i < count; ++i) {
    faces.Add(after.face(i));
  }
  if (faces.Extent() != count) {
    return std::nullopt;
  }
  // The made faces' connected sets (a union-find over the edges two made
  // faces share).
  std::vector<int> parent(static_cast<std::size_t>(count));
  for (int i = 0; i < count; ++i) {
    parent[static_cast<std::size_t>(i)] = i;
  }
  const auto root = [&parent](int i) {
    while (parent[static_cast<std::size_t>(i)] != i) {
      const int up = parent[static_cast<std::size_t>(parent[static_cast<std::size_t>(i)])];
      parent[static_cast<std::size_t>(i)] = up;
      i = up;
    }
    return i;
  };
  // The edges between a made face and a face of the body: the two faces.
  struct Side {
    int made;
    int body;
  };
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edge_faces;
  TopExp::MapShapesAndUniqueAncestors(after.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  NCollection_IndexedDataMap<TopoDS_Shape, Side, TopTools_ShapeMapHasher> boundary;
  for (int e = 1; e <= edge_faces.Extent(); ++e) {
    std::vector<int> at;
    bool some = false;
    bool all = true;
    for (const TopoDS_Shape& face : edge_faces(e)) {
      const int i = faces.FindIndex(face) - 1;
      if (i < 0) {
        return std::nullopt;
      }
      at.push_back(i);
      if (made[static_cast<std::size_t>(i)]) {
        some = true;
      } else {
        all = false;
      }
    }
    if (!some) {
      continue;
    }
    if (all) {
      for (std::size_t k = 1; k < at.size(); ++k) {
        parent[static_cast<std::size_t>(root(at[k]))] = root(at.front());
      }
      continue;
    }
    if (at.size() != 2) {
      return std::nullopt;
    }
    const bool first = made[static_cast<std::size_t>(at[0])];
    boundary.Add(edge_faces.FindKey(e), Side{first ? at[0] : at[1], first ? at[1] : at[0]});
  }
  if (boundary.IsEmpty()) {
    return std::nullopt;
  }
  // The patches that close each set: for each face of the body at its
  // edges, a face over each hole of it whose edges are all the set's.
  struct Patch {
    TopoDS_Face face;
    int body;
  };
  std::map<int, std::vector<Patch>> patches;
  std::vector<bool> covered(static_cast<std::size_t>(boundary.Extent()), false);
  std::set<int> under;
  for (int b = 1; b <= boundary.Extent(); ++b) {
    under.insert(boundary(b).body);
  }
  BRep_Builder builder;
  for (const int o : under) {
    const TopoDS_Face& face = after.face(o);
    const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
    const TopoDS_Wire outer = BRepTools::OuterWire(forward);
    for (TopoDS_Iterator it(forward); it.More(); it.Next()) {
      if (it.Value().ShapeType() != TopAbs_WIRE) {
        continue;
      }
      const TopoDS_Wire wire = TopoDS::Wire(it.Value());
      int on = 0;
      int off = 0;
      int set = -1;
      bool one_set = true;
      for (TopExp_Explorer edge(wire, TopAbs_EDGE); edge.More(); edge.Next()) {
        const int b = boundary.FindIndex(edge.Current());
        if (b == 0) {
          ++off;
          continue;
        }
        ++on;
        if (BRep_Tool::IsClosed(TopoDS::Edge(edge.Current()), face)) {
          return std::nullopt;
        }
        const int here = root(boundary(b).made);
        one_set = one_set && (set < 0 || set == here);
        set = here;
        covered[static_cast<std::size_t>(b - 1)] = true;
      }
      if (on == 0) {
        continue;
      }
      // Only a whole hole of the face, of one set's edges.
      if (off > 0 || !one_set || wire.IsSame(outer)) {
        return std::nullopt;
      }
      // The face's surface inside the hole: the hole's wire turned (the
      // inside on its left), the face turned (its outside is the body's
      // material, under the features' material).
      TopLoc_Location location;
      const Handle(Geom_Surface) surface = BRep_Tool::Surface(face, location);
      TopoDS_Face patch;
      builder.MakeFace(patch, surface, location, BRep_Tool::Tolerance(face));
      builder.Add(patch, wire.Reversed());
      patch.Orientation(TopAbs::Reverse(face.Orientation()));
      patches[set].push_back({patch, o});
    }
  }
  if (std::find(covered.begin(), covered.end(), false) != covered.end()) {
    return std::nullopt;
  }
  std::map<int, std::vector<int>> sets;
  for (int i = 0; i < count; ++i) {
    if (made[static_cast<std::size_t>(i)]) {
      sets[root(i)].push_back(i);
    }
  }
  std::vector<ShapePtr> built;
  for (const auto& [set, members] : sets) {
    const auto found = patches.find(set);
    if (found == patches.end()) {
      return std::nullopt;
    }
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    for (const int i : members) {
      builder.Add(shell, after.face(i));
    }
    for (const Patch& patch : found->second) {
      builder.Add(shell, patch.face);
    }
    if (!BRep_Tool::IsClosed(shell)) {
      return std::nullopt;
    }
    shell.Closed(true);
    TopoDS_Solid solid;
    builder.MakeSolid(solid);
    builder.Add(solid, shell);
    if (signed_volume(solid) < 0.0) {
      continue; // material removed: the faces face away from it
    }
    // A copy of its own (the faces are `after`'s), with the faces' names.
    BRepBuilderAPI_Copy copier(solid);
    const TopoDS_Shape own = copier.Shape();
    if (!BRepCheck_Analyzer(own).IsValid()) {
      return std::nullopt;
    }
    std::vector<Shape::NamedFace> named;
    for (const int i : members) {
      named.push_back({copier.ModifiedShape(after.face(i)), after.face_names(i)});
    }
    for (const Patch& patch : found->second) {
      named.push_back({copier.ModifiedShape(patch.face), after.face_names(patch.body)});
    }
    built.push_back(std::make_shared<Shape>(own, named));
  }
  if (built.size() != cut.size()) {
    return std::nullopt;
  }
  std::vector<ShapePtr> out;
  std::vector<bool> taken(built.size(), false);
  for (const ShapePtr& piece : cut) {
    std::size_t k = 0;
    while (k < built.size() && (taken[k] || !same_material(*built[k], *piece))) {
      ++k;
    }
    if (k == built.size()) {
      return std::nullopt;
    }
    taken[k] = true;
    out.push_back(built[k]);
  }
  return out;
}

// The name a piece's name "N#k" (k digits) is a piece of: N; empty for a
// name that is no piece's.
std::string piece_of(const std::string& name) {
  const std::size_t mark = name.rfind('#');
  if (mark == std::string::npos || mark == 0 || mark + 1 == name.size()) {
    return std::string();
  }
  for (std::size_t k = mark + 1; k < name.size(); ++k) {
    if (std::isdigit(static_cast<unsigned char>(name[k])) == 0) {
      return std::string();
    }
  }
  return name.substr(0, mark);
}

// The name of the face a face's name is (a piece's "N#k": N), whole.
std::string whole_of(const std::string& name) {
  const std::string whole = piece_of(name);
  return whole.empty() ? name : whole;
}

// The names of the faces of the shapes.
std::set<std::string> names_of(const Shape& a, const Shape& b) {
  std::set<std::string> names;
  for (const Shape* shape : {&a, &b}) {
    for (int i = 0; i < shape->face_count(); ++i) {
      names.insert(shape->face_names(i).begin(), shape->face_names(i).end());
    }
  }
  return names;
}

// (mitcad#5153) A piece of the material with its faces named as the faces
// of the bodies (`names`) they are pieces of: the cut that finds the
// material numbers the pieces of one face over all its pieces ("N#0" in
// one solid, "N#1" in another, a rounding running over a face of the body
// before it in three pieces); a piece that holds the only piece of N in
// its solid is named N, so that the copies of the pieces of one face carry
// one name (join_copied_pieces). Names the bodies have themselves are kept.
// The piece itself where no name changes.
ShapePtr named_as_wholes(const ShapePtr& piece, const std::set<std::string>& names) {
  // The whole names a face of the piece would take, and how many faces
  // hold each (taken or held already).
  std::map<std::string, int> holding;
  bool any = false;
  const auto whole_name = [&names](const std::string& name) {
    const std::string whole = piece_of(name);
    return !whole.empty() && names.count(name) == 0 && names.count(whole) != 0 ? whole : std::string();
  };
  for (int i = 0; i < piece->face_count(); ++i) {
    std::set<std::string> wholes;
    for (const std::string& name : piece->face_names(i)) {
      const std::string whole = whole_name(name);
      any = any || !whole.empty();
      wholes.insert(whole.empty() ? name : whole);
    }
    for (const std::string& whole : wholes) {
      ++holding[whole];
    }
  }
  if (!any) {
    return piece;
  }
  detail::FaceNamer namer(piece->occt());
  for (int i = 0; i < piece->face_count(); ++i) {
    for (const std::string& name : piece->face_names(i)) {
      const std::string whole = whole_name(name);
      namer.add(piece->face(i), !whole.empty() && holding[whole] == 1 ? whole : name);
    }
  }
  namer.finish();
  // Only named otherwise: as valid as the piece was found (mitcad#5491: the
  // pattern's copies of it are then checked only where they change).
  namer.set_valid(piece->checked_valid().value_or(false));
  return namer.shape();
}

} // namespace

FeatureChanges feature_changes(const Shape& before, const Shape& after) {
  return detail::run("feature faces", [&] {
    FeatureChanges changes;
    const std::vector<Planar> bottom = planar_faces(before);
    const std::set<std::string> names = names_of(before, after);
    std::vector<ShapePtr> added = pieces_of(removed_material(after, before, kSlack));
    if (std::optional<std::vector<ShapePtr>> own = of_own_faces(before, after, added)) {
      added = std::move(*own);
    }
    for (const ShapePtr& solid : added) {
      const ShapePtr named = named_as_wholes(solid, names);
      changes.added.push_back({named, seam_of(*named, bottom)});
    }
    for (const ShapePtr& solid : pieces_of(removed_material(before, after, kSlack))) {
      changes.removed.push_back(named_as_wholes(solid, names));
    }
    return changes;
  });
}

std::vector<ShapePtr> supported_copies(const Shape& body, const std::vector<ShapePtr>& solids,
                                       const std::vector<ShapePtr>& seams) {
  if (solids.size() != seams.size()) {
    throw std::invalid_argument("every copy needs its seam");
  }
  return detail::run("supported copies", [&] {
    const std::vector<Planar> faces = planar_faces(body);
    std::vector<ShapePtr> out;
    out.reserve(solids.size());
    for (std::size_t k = 0; k < solids.size(); ++k) {
      throw_if_cancelled();
      if (!seams[k]) {
        out.push_back(solids[k]);
        continue;
      }
      // The columns of material over the parts of the seam nothing lies
      // under.
      BRep_Builder builder;
      TopoDS_Compound columns;
      builder.MakeCompound(columns);
      bool cut_off = false;
      // Whether nothing lies under any of the seam's faces.
      bool bare_all = true;
      Bnd_Box extent;
      BRepBndLib::Add(solids[k]->occt(), extent);
      for (int i = 0; i < seams[k]->face_count(); ++i) {
        const TopoDS_Face& face = seams[k]->face(i);
        const BRepAdaptor_Surface surface(face);
        if (surface.GetType() != GeomAbs_Plane) {
          bare_all = false;
          continue;
        }
        const gp_Dir normal = detail::planar_normal(face, surface.Plane());
        const gp_Pnt origin = surface.Plane().Location();
        Bnd_Box box;
        BRepBndLib::Add(face, box);
        box.Enlarge(kPlane);
        std::vector<const Planar*> under;
        for (const Planar& candidate : faces) {
          if (!candidate.box.IsOut(box) && facing(candidate, normal, origin)) {
            under.push_back(&candidate);
          }
        }
        const std::vector<TopoDS_Face> bare = uncovered(face, under);
        double bare_area = 0.0;
        for (const TopoDS_Face& part : bare) {
          bare_area += area_of(part);
        }
        if (bare_area < (1.0 - kUncoveredShare) * area_of(face)) {
          bare_all = false;
        }
        if (bare.empty()) {
          continue;
        }
        // How far the material reaches from the seam's plane.
        double length = 0.0;
        for (const double x : {extent.CornerMin().X(), extent.CornerMax().X()}) {
          for (const double y : {extent.CornerMin().Y(), extent.CornerMax().Y()}) {
            for (const double z : {extent.CornerMin().Z(), extent.CornerMax().Z()}) {
              length = std::max(length, -gp_Vec(origin, gp_Pnt(x, y, z)).Dot(gp_Vec(normal)));
            }
          }
        }
        for (const TopoDS_Face& part : bare) {
          builder.Add(columns, column(part, normal, length + kMargin));
          cut_off = true;
        }
      }
      if (!cut_off) {
        out.push_back(solids[k]);
        continue;
      }
      if (bare_all) {
        // Nothing under the seam: nothing of the copy stands.
        out.push_back(nullptr);
        continue;
      }
      const BooleanResult left = boolean(BooleanOp::Cut, {solids[k].get()}, Shape(columns));
      std::vector<ShapePtr> pieces;
      for (const BooleanPiece& piece : left.pieces) {
        pieces.push_back(piece.shape);
      }
      if (!left.touched.front()) {
        out.push_back(solids[k]);
      } else if (pieces.empty()) {
        out.push_back(nullptr);
      } else if (pieces.size() == 1) {
        out.push_back(pieces.front());
      } else {
        std::vector<const Shape*> apart;
        for (const ShapePtr& piece : pieces) {
          apart.push_back(piece.get());
        }
        out.push_back(unite(apart));
      }
    }
    return out;
  });
}

ShapePtr join_copied_pieces(const Shape& body, const std::vector<ShapePtr>& tools) {
  return detail::run("pieces of copied faces", [&]() -> ShapePtr {
    // The faces the copies hold in more than one face, by their whole
    // names: faces the features made that feature_changes gave a piece of
    // to two solids (each piece "N", or "N#k" where one solid has two).
    std::map<std::string, int> held;
    for (const ShapePtr& tool : tools) {
      if (!tool) {
        continue;
      }
      for (int i = 0; i < tool->face_count(); ++i) {
        std::set<std::string> wholes;
        for (const std::string& name : tool->face_names(i)) {
          wholes.insert(whole_of(name));
        }
        for (const std::string& whole : wholes) {
          ++held[whole];
        }
      }
    }
    std::set<std::string> split;
    for (const auto& [name, count] : held) {
      if (count > 1) {
        split.insert(name);
      }
    }
    if (split.empty()) {
      return nullptr;
    }
    // The faces of the body on B-spline surfaces that hold such a name or
    // a piece of it, by the whole name.
    std::map<std::string, std::vector<int>> pieces;
    for (int i = 0; i < body.face_count(); ++i) {
      TopLoc_Location location;
      if (occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(body.face(i), location)).IsNull()) {
        continue;
      }
      for (const std::string& name : body.face_names(i)) {
        const std::string whole = whole_of(name);
        if (split.count(whole) != 0) {
          pieces[whole].push_back(i);
        }
      }
    }
    std::vector<int> faces;
    for (const auto& group : pieces) {
      if (group.second.size() > 1) {
        faces.insert(faces.end(), group.second.begin(), group.second.end());
      }
    }
    std::sort(faces.begin(), faces.end());
    faces.erase(std::unique(faces.begin(), faces.end()), faces.end());
    if (faces.size() < 2) {
      return nullptr;
    }
    // (Rational surfaces too: the pieces are copies of one surface, which
    // same_surface compares at a few points; no other face is offered.)
    const ShapePtr joined = detail::join_surface_pieces(body, faces, true);
    if (!joined || joined->face_count() == body.face_count()) {
      return nullptr;
    }
    // A face that holds every piece of a name is named as the whole face.
    std::map<std::string, std::vector<int>> holders;
    for (int i = 0; i < joined->face_count(); ++i) {
      for (const std::string& name : joined->face_names(i)) {
        const std::string whole = whole_of(name);
        if (split.count(whole) != 0) {
          holders[whole].push_back(i);
        }
      }
    }
    detail::FaceNamer namer(joined->occt());
    for (int i = 0; i < joined->face_count(); ++i) {
      for (const std::string& name : joined->face_names(i)) {
        const std::string whole = whole_of(name);
        const auto found = holders.find(whole);
        const bool all_here = found != holders.end() &&
                              std::all_of(found->second.begin(), found->second.end(), [i](int f) { return f == i; });
        namer.add(joined->face(i), all_here ? whole : name);
      }
    }
    namer.finish();
    return namer.shape();
  });
}

} // namespace mitcad::geometry
