// SPDX-License-Identifier: MIT
#include "mitcad/geometry/flat_union.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

#include <BOPAlgo_Builder.hxx>
#include <BOPAlgo_BuilderFace.hxx>
#include <BOPDS_DS.hxx>
#include <BOPDS_FaceInfo.hxx>
#include <BOPDS_PaveBlock.hxx>
#include <BOPTools_AlgoTools.hxx>
#include <BOPTools_Parallel.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ElSLib.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <IntTools_Context.hxx>
#include <NCollection_DynamicArray.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "util.hpp"

namespace mitcad::geometry {
namespace {

// How far a cap may lie from its plane, and a solid's box from the layer
// (mm): the layer's sweeps put their caps on the planes exactly.
constexpr double kOnPlane = 1.0e-6;
// The sine within which a side wall runs along the z axis, and a cap's
// normal along it (as OCCT's own angular precision).
constexpr double kAlong = 1.0e-9;
// The relative and the absolute (mm³) slack of the volume checks.
constexpr double kVolumeShare = 1.0e-7;
constexpr double kVolumeSlack = 1.0e-9;
// The relative slack of the area check: the areas are integrated along the
// edges, before and after their joining (beside it kOnPlane along the
// outline's length, how far a joined edge may lie from its parts).
constexpr double kAreaShare = 1.0e-6;
// How far beside an edge a cap must reach on both sides to hold the edge
// inside (mm): ten times the edges' tolerance.
constexpr double kBeside = 1.0e-6;

// What a face of a layer's prism is: a cap on z = z0 (bottom) or z = z1
// (top), a side wall along the z axis, or neither (the solid is no such
// prism).
enum class Part { bottom, top, side, other };

bool runs_along_z(const gp_Dir& direction) {
  return std::abs(std::abs(direction.Z()) - 1.0) <= kAlong;
}

Part part_of(const TopoDS_Face& face, double z0, double z1) {
  const BRepAdaptor_Surface surface(face, false);
  switch (surface.GetType()) {
  case GeomAbs_Plane: {
    const gp_Pln plane = surface.Plane();
    const gp_Dir normal = plane.Axis().Direction();
    if (std::abs(normal.Z()) <= kAlong) {
      return Part::side;
    }
    if (!runs_along_z(normal)) {
      return Part::other;
    }
    // A plane square to the z axis: every point of it at its origin's
    // height.
    const double z = plane.Location().Z();
    if (std::abs(z - z0) <= kOnPlane) {
      return Part::bottom;
    }
    if (std::abs(z - z1) <= kOnPlane) {
      return Part::top;
    }
    return Part::other;
  }
  case GeomAbs_Cylinder:
    return runs_along_z(surface.Cylinder().Axis().Direction()) ? Part::side : Part::other;
  case GeomAbs_SurfaceOfExtrusion:
    return runs_along_z(surface.Direction()) ? Part::side : Part::other;
  default:
    return Part::other;
  }
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps properties;
  BRepGProp::VolumeProperties(shape, properties);
  return properties.Mass();
}

// The caps on z = z0 of the shape's solids, each checked to be a straight
// prism between z0 and z1 (throws std::invalid_argument when one is not).
void bottoms_of(const TopoDS_Shape& shape, double z0, double z1, std::vector<TopoDS_Shape>& bottoms) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    Bnd_Box box;
    BRepBndLib::AddOptimal(solid.Current(), box, false, false);
    double x0 = 0.0;
    double y0 = 0.0;
    double b0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double b1 = 0.0;
    box.Get(x0, y0, b0, x1, y1, b1);
    if (box.IsVoid() || b0 < z0 - kOnPlane || b1 > z1 + kOnPlane) {
      throw std::invalid_argument("a solid reaches out of the layer");
    }
    bool bottom = false;
    bool top = false;
    for (TopExp_Explorer face(solid.Current(), TopAbs_FACE); face.More(); face.Next()) {
      switch (part_of(TopoDS::Face(face.Current()), z0, z1)) {
      case Part::bottom:
        bottom = true;
        bottoms.push_back(face.Current());
        break;
      case Part::top:
        top = true;
        break;
      case Part::side:
        break;
      case Part::other:
        throw std::invalid_argument("a solid is not a straight prism through the layer");
      }
    }
    if (!bottom || !top) {
      throw std::invalid_argument("a solid has no cap on one of the layer's planes");
    }
  }
  // Faces or shells outside solids are not a layer's material.
  if (solids == 0 || TopExp_Explorer(shape, TopAbs_FACE, TopAbs_SOLID).More()) {
    throw std::invalid_argument("a shape is not solids alone");
  }
}

// Whether the normal of a flat face's surface (its first direction across
// its second, whatever the face's orientation) points up the z axis.
bool surface_up(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Plane) {
    throw std::runtime_error("a piece of the layer's outlines is not flat");
  }
  // (A left-handed plane's surface normal is against its axis.)
  const gp_Pln plane = surface.Plane();
  return (plane.Axis().Direction().Z() > 0.0) == plane.Direct();
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps properties;
  BRepGProp::SurfaceProperties(shape, properties);
  return properties.Mass();
}

double length_of(const TopoDS_Shape& edge) {
  GProp_GProps properties;
  BRepGProp::LinearProperties(edge, properties);
  return properties.Mass();
}

// An edge's middle in words, for the messages below: the board's log says
// why a layer was refused and where (mitcad#5994).
std::string place_of(const TopoDS_Edge& edge) {
  if (!BRep_Tool::IsGeometric(edge)) {
    return {};
  }
  const BRepAdaptor_Curve curve(edge);
  const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
  char text[96];
  std::snprintf(text, sizeof text, " at (%.4f, %.4f)", middle.X(), middle.Y());
  return text;
}

// On which sides of an edge, seen from above, the layer has material, and
// the caps (their places in the list of them) the edge is known to bound or
// to lie in.
struct EdgeSides {
  bool left = false;
  bool right = false;
  std::vector<int> caps;
};

using EdgeMap = NCollection_IndexedDataMap<TopoDS_Shape, EdgeSides, TopTools_ShapeMapHasher>;

void cover(EdgeMap& edges, const TopoDS_Shape& edge, bool left, bool right, int cap) {
  const TopoDS_Shape forward = edge.Oriented(TopAbs_FORWARD);
  int index = edges.FindIndex(forward);
  if (index == 0) {
    index = edges.Add(forward, EdgeSides());
  }
  EdgeSides& sides = edges.ChangeFromIndex(index);
  sides.left = sides.left || left;
  sides.right = sides.right || right;
  if (sides.caps.empty() || sides.caps.back() != cap) {
    sides.caps.push_back(cap);
  }
}

// The sides of the split's edges that a cap covers: one side of the parts
// of its own edges (both of an edge it runs along both ways, a zone's cut of
// no width from its outline to a hole in it), and both sides of the edges
// the split found inside it. These are the edges OCCT's general fuse splits
// the cap with (BOPAlgo_Builder::BuildSplitFaces). `split` is null for a
// cap alone, whose edges are whole. `number` is the cap's place in the list.
void cover_by_cap(EdgeMap& edges, const TopoDS_Face& cap, int number, const BOPAlgo_Builder* split,
                  const BOPDS_DS* records, const occ::handle<IntTools_Context>& context) {
  const TopoDS_Face face = TopoDS::Face(cap.Oriented(TopAbs_FORWARD));
  const bool up = surface_up(face);
  const auto beside = [&](const TopoDS_Shape& edge) {
    const bool left = (edge.Orientation() == TopAbs_FORWARD) == up;
    cover(edges, edge, left, !left, number);
  };
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(it.Current());
    const TopAbs_Orientation along = edge.Orientation();
    if (along == TopAbs_EXTERNAL) {
      continue;
    }
    // (No entry: the edge is whole. An empty one: it is shorter than the
    // tolerance, its two ends one vertex.)
    const NCollection_List<TopoDS_Shape>* parts = split != nullptr ? split->Images().Seek(edge) : nullptr;
    if (parts == nullptr) {
      if (along == TopAbs_INTERNAL) {
        cover(edges, edge, true, true, number);
      } else {
        beside(edge);
      }
      continue;
    }
    for (const TopoDS_Shape& found : *parts) {
      if (along == TopAbs_INTERNAL) {
        cover(edges, found, true, true, number);
        continue;
      }
      // (A part shared with another cap's edge may run the other way.)
      TopoDS_Edge part = TopoDS::Edge(found.Oriented(along));
      int error = 0;
      if (BOPTools_AlgoTools::IsSplitToReverse(part, edge, context, &error)) {
        part.Reverse();
      }
      if (error != 0) {
        throw std::runtime_error("the direction of a part of the layer's outlines is not known" + place_of(part));
      }
      beside(part);
    }
  }
  if (records == nullptr) {
    return;
  }
  const int index = records->Index(cap);
  if (index < 0) {
    throw std::runtime_error("one of the layer's outlines is missing in their split");
  }
  if (!records->HasFaceInfo(index)) {
    return;
  }
  const BOPDS_FaceInfo& info = records->FaceInfo(index);
  for (const auto* blocks : {&info.PaveBlocksIn(), &info.PaveBlocksSc()}) {
    for (int i = 1; i <= blocks->Extent(); ++i) {
      const occ::handle<BOPDS_PaveBlock>& block = blocks->FindKey(i);
      if (block->HasEdge()) {
        cover(edges, records->Shape(block->Edge()), true, true, number);
      }
    }
  }
}

// A cap to look for points in: its place in the list, its plane, whose
// parameters are the face's, and its extent in x and y.
struct CapPlace {
  int number = 0;
  TopoDS_Face face;
  gp_Pln plane;
  double x0 = 0.0;
  double y0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;

  bool may_hold(const gp_Pnt& point) const {
    return point.X() > x0 && point.X() < x1 && point.Y() > y0 && point.Y() < y1;
  }
  double extent() const { return (x1 - x0) * (y1 - y0); }
};

// The caps, the smallest first: most edges inside a cap lie in a small one,
// which is told sooner than a zone of thousands of edges.
std::vector<CapPlace> places_of(const std::vector<TopoDS_Shape>& caps) {
  std::vector<CapPlace> places;
  places.reserve(caps.size());
  for (std::size_t i = 0; i < caps.size(); ++i) {
    CapPlace place;
    place.number = static_cast<int>(i);
    place.face = TopoDS::Face(caps[i].Oriented(TopAbs_FORWARD));
    place.plane = BRepAdaptor_Surface(place.face, false).Plane();
    Bnd_Box box;
    BRepBndLib::Add(place.face, box, false);
    double b0 = 0.0;
    double b1 = 0.0;
    box.Get(place.x0, place.y0, b0, place.x1, place.y1, b1);
    places.push_back(place);
  }
  std::stable_sort(places.begin(), places.end(),
                   [](const CapPlace& a, const CapPlace& b) { return a.extent() < b.extent(); });
  return places;
}

// Whether an edge runs within a cap that it does not bound: its middle and
// the points kBeside to both sides of it lie inside the cap (OCCT's own
// point in face test, the one its general fuse uses). No cap's edge crosses
// an edge of the split between its ends, so its middle tells for all of it.
// SetContext and Perform are what BOPTools_Parallel calls.
class InsideSearch {
public:
  InsideSearch() = default;
  InsideSearch(int edge, const gp_Pnt& middle, const gp_Vec& across, const std::vector<int>& bounds,
               const std::vector<CapPlace>& caps)
      : edge_(edge), points_{{middle, middle.Translated(across), middle.Translated(across.Reversed())}},
        bounds_(&bounds), caps_(&caps) {}

  void SetContext(const occ::handle<IntTools_Context>& context) { context_ = context; }

  // (Runs on OCCT's threads: a failure is kept for the caller.)
  void Perform() {
    try {
      inside_ = std::any_of(caps_->begin(), caps_->end(), [this](const CapPlace& cap) { return within(cap); });
    } catch (const std::exception& error) {
      failure_ = error.what();
      failed_ = true;
    }
  }

  int edge() const { return edge_; }
  bool inside() const { return inside_; }
  bool failed() const { return failed_; }
  const std::string& failure() const { return failure_; }

private:
  bool within(const CapPlace& cap) const {
    if (!cap.may_hold(points_[0]) || std::find(bounds_->begin(), bounds_->end(), cap.number) != bounds_->end()) {
      return false;
    }
    return std::all_of(points_.begin(), points_.end(), [&](const gp_Pnt& point) {
      double u = 0.0;
      double v = 0.0;
      ElSLib::Parameters(cap.plane, point, u, v);
      return context_->IsPointInFace(cap.face, gp_Pnt2d(u, v));
    });
  }

  int edge_ = 0;
  std::array<gp_Pnt, 3> points_;
  const std::vector<int>* bounds_ = nullptr;
  const std::vector<CapPlace>* caps_ = nullptr;
  occ::handle<IntTools_Context> context_;
  bool inside_ = false;
  bool failed_ = false;
  std::string failure_;
};

// Both sides of the edges that run within a cap though the split's records
// do not say so. An edge can be missing from those of every cap it lies in:
// in a reported board's ring of short tracks, one of them 0.000001 mm long,
// a part of a track's round end 0.011 mm long that ended where two more
// round ends cross it 0.0000004 mm apart was in none of the three tracks'
// that hold it 0.005 to 0.008 mm deep (mitcad#5994). So each edge that would
// be the outline's is looked for in the caps themselves.
void cover_within_caps(EdgeMap& edges, const std::vector<TopoDS_Shape>& caps,
                       occ::handle<IntTools_Context>& context) {
  const std::vector<CapPlace> places = places_of(caps);
  NCollection_DynamicArray<InsideSearch> searches;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const EdgeSides& sides = edges.FindFromIndex(i);
    if (sides.left == sides.right) {
      continue;
    }
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges.FindKey(i)));
    gp_Pnt middle;
    gp_Vec along;
    curve.D1(0.5 * (curve.FirstParameter() + curve.LastParameter()), middle, along);
    const gp_Vec across(-along.Y(), along.X(), 0.0);
    if (across.Magnitude() <= gp::Resolution()) {
      throw std::runtime_error("the direction of a part of the layer's outlines is not known" +
                               place_of(TopoDS::Edge(edges.FindKey(i))));
    }
    searches.Append(InsideSearch(i, middle, across.Normalized() * kBeside, sides.caps, places));
  }
  BOPTools_Parallel::Perform(true, searches, context);
  for (int i = 0; i < searches.Length(); ++i) {
    const InsideSearch& search = searches.Value(i);
    if (search.failed()) {
      throw std::runtime_error("a part of the layer's outlines could not be placed: " + search.failure());
    }
    if (search.inside()) {
      EdgeSides& sides = edges.ChangeFromIndex(search.edge());
      sides.left = true;
      sides.right = true;
    }
  }
}

// The edges round the caps' union, each running with the material on its
// left seen from above: those with material on one side only. Taken from the
// split's edges and the caps that cover their sides, not from its faces: a
// reported board's top copper had pieces there that lay on one another
// after the split (three along one edge, the round end of a very short track
// that the next track's side leaves at a tangent, inside a pour), so that
// how often the pieces run along an edge does not tell whether it is the
// union's (mitcad#5994).
NCollection_List<TopoDS_Shape> outline_of(const EdgeMap& edges) {
  NCollection_List<TopoDS_Shape> outline;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const EdgeSides& sides = edges.FindFromIndex(i);
    if (sides.left != sides.right) {
      outline.Append(edges.FindKey(i).Oriented(sides.left ? TopAbs_FORWARD : TopAbs_REVERSED));
    }
  }
  return outline;
}

// The islands within an outline (outline_of's), one face each with its
// holes: the faces it bounds (OCCT's builder of a plane's faces from their
// edges, as its general fuse builds a split face's), the outline's edges
// that go on in one another then joined. Not ShapeUpgrade_UnifySameDomain's
// merge of the split's faces: it leaves a group apart where the walk round
// it does not close, and a cut of no width in a face it does not merge.
// Every edge of the outline must bound one island, once: where one is left
// out, or an edge's side was not told right, the outline does not close.
TopoDS_Shape islands_of(const NCollection_List<TopoDS_Shape>& outline, double z0) {
  Bnd_Box box;
  double length = 0.0;
  for (const TopoDS_Shape& edge : outline) {
    BRepBndLib::Add(edge, box, false);
    length += length_of(edge);
  }
  if (outline.IsEmpty() || box.IsVoid()) {
    throw std::runtime_error("the layer's outlines left nothing in their plane");
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double b0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double b1 = 0.0;
  box.Get(x0, y0, b0, x1, y1, b1);
  // The plane's parameters are the design's x and y; a part of it a
  // millimetre wider than the layer all round.
  const gp_Pln plane(gp_Ax3(gp_Pnt(0.0, 0.0, z0), gp::DZ(), gp::DX()));
  const BRepBuilderAPI_MakeFace sheet(plane, x0 - 1.0, x1 + 1.0, y0 - 1.0, y1 + 1.0);
  BOPAlgo_BuilderFace build;
  build.SetFace(sheet.Face());
  build.SetShapes(outline);
  build.SetAvoidInternalShapes(true);
  build.SetRunParallel(true);
  build.Perform();
  if (build.HasErrors() || build.Areas().IsEmpty()) {
    throw std::runtime_error("the layer's islands could not be built from their outline");
  }
  BRep_Builder builder;
  TopoDS_Compound islands;
  builder.MakeCompound(islands);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> bounding;
  int uses = 0;
  for (const TopoDS_Shape& island : build.Areas()) {
    builder.Add(islands, island);
    for (TopExp_Explorer it(island, TopAbs_EDGE); it.More(); it.Next()) {
      bounding.Add(it.Current());
      ++uses;
    }
  }
  // (The first few in the message: where they lie and how long they are.)
  int missing = 0;
  std::string places;
  for (const TopoDS_Shape& edge : outline) {
    if (!bounding.Contains(edge)) {
      if (missing < 6) {
        char text[48];
        std::snprintf(text, sizeof text, " %.7f mm long;", length_of(edge));
        places += place_of(TopoDS::Edge(edge)) + text;
      }
      ++missing;
    }
  }
  const int edges_round = static_cast<int>(outline.Size());
  if (missing > 0 || uses != edges_round) {
    throw std::runtime_error("the layer's outline does not close: the islands have " + std::to_string(uses) +
                             " edges, " + std::to_string(missing) + " of the outline's " +
                             std::to_string(edges_round) + " bound none" + (missing > 0 ? ":" + places : places));
  }
  ShapeUpgrade_UnifySameDomain joined(islands, true, false, false);
  joined.Build();
  const TopoDS_Shape merged = joined.Shape();
  const double before = area_of(islands);
  const double after = area_of(merged);
  if (std::abs(after - before) > kAreaShare * before + kOnPlane * length) {
    char text[160];
    std::snprintf(text, sizeof text,
                  "the layer's islands changed as their edges were joined: %.6f mm2 of %.6f mm2, %d edges round them",
                  after, before, edges_round);
    throw std::runtime_error(text);
  }
  return merged;
}

} // namespace

ShapePtr unite_flat_layer(const std::vector<const Shape*>& shapes, double z0, double z1) {
  if (shapes.empty()) {
    throw std::invalid_argument("there are no shapes to unite");
  }
  detail::require_finite("layer bottom", z0);
  detail::require_finite("layer top", z1);
  if (!(z1 - z0 > kOnPlane)) {
    throw std::invalid_argument("the layer has no thickness");
  }
  for (const Shape* shape : shapes) {
    detail::require_surfaces(shape->occt(), "union in a plane");
  }
  return detail::run("union in a plane", [&] {
    // The caps on z = z0, and the volumes a union of the solids lies
    // between: the largest shape's and all of theirs.
    std::vector<TopoDS_Shape> bottoms;
    double largest = 0.0;
    double all = 0.0;
    for (const Shape* shape : shapes) {
      bottoms_of(shape->occt(), z0, z1, bottoms);
      const double volume = volume_of(shape->occt());
      largest = std::max(largest, volume);
      all += volume;
    }

    // The caps split where they cross and overlap (OCCT's general fuse of
    // faces; the inputs stay as they are), and which sides of the split's
    // edges they cover. One cap alone has nothing to cross.
    EdgeMap edges;
    occ::handle<IntTools_Context> context = new IntTools_Context();
    if (bottoms.size() == 1) {
      cover_by_cap(edges, TopoDS::Face(bottoms.front()), 0, nullptr, nullptr, context);
    } else {
      NCollection_List<TopoDS_Shape> arguments;
      for (const TopoDS_Shape& bottom : bottoms) {
        arguments.Append(bottom);
      }
      BRepAlgoAPI_BuilderAlgo split;
      split.SetArguments(arguments);
      split.SetNonDestructive(true);
      split.SetRunParallel(true);
      detail::build(split);
      if (!split.IsDone() || split.HasErrors() || split.Builder() == nullptr) {
        throw std::runtime_error("the layer's outlines could not be united in their plane");
      }
      BOPAlgo_Builder& pieces = *split.Builder();
      for (std::size_t i = 0; i < bottoms.size(); ++i) {
        cover_by_cap(edges, TopoDS::Face(bottoms[i]), static_cast<int>(i), &pieces, pieces.PDS(), context);
      }
      cover_within_caps(edges, bottoms, context);
    }

    // The union's islands, one face each.
    const TopoDS_Shape merged = islands_of(outline_of(edges), z0);

    // Each merged face swept to z1, its normal turned along the sweep.
    BRep_Builder builder;
    TopoDS_Compound layer;
    builder.MakeCompound(layer);
    int islands = 0;
    double volume = 0.0;
    const gp_Vec through(0.0, 0.0, z1 - z0);
    for (TopExp_Explorer face(merged, TopAbs_FACE); face.More(); face.Next()) {
      TopoDS_Face cap = TopoDS::Face(face.Current());
      if (surface_up(cap) == (cap.Orientation() == TopAbs_REVERSED)) {
        cap.Reverse();
      }
      BRepPrimAPI_MakePrism sweep(cap, through, true);
      if (!sweep.IsDone()) {
        throw std::runtime_error("a merged outline could not be swept through the layer");
      }
      TopoDS_Shape solid = sweep.Shape();
      double swept = volume_of(solid);
      if (swept < 0.0) {
        solid.Reverse();
        swept = -swept;
      }
      builder.Add(layer, solid);
      volume += swept;
      ++islands;
    }
    if (islands == 0) {
      throw std::runtime_error("the layer's outlines left nothing in their plane");
    }
    // As much material as a union has: no less than the largest shape,
    // no more than all of them.
    const double slack = kVolumeShare * all + kVolumeSlack;
    if (volume < largest - slack || volume > all + slack) {
      throw std::runtime_error("the union in the plane does not hold the layer's material");
    }
    const TopoDS_Shape result = islands == 1 ? TopoDS_Shape(TopExp_Explorer(layer, TopAbs_SOLID).Current())
                                             : TopoDS_Shape(layer);
    if (!detail::is_valid(result)) {
      throw std::runtime_error("the union in the plane is not valid");
    }
    return std::make_shared<Shape>(result);
  });
}

} // namespace mitcad::geometry
