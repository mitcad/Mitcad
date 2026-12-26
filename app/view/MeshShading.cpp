// SPDX-License-Identifier: MIT
#include "view/MeshShading.hpp"

#include <cstdint>
#include <initializer_list>
#include <map>
#include <utility>
#include <vector>

#include <AIS_DisplayMode.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Vec3.hxx>
#include <Poly_Polygon3D.hxx>
#include <Poly_Triangle.hxx>
#include <Poly_Triangulation.hxx>
#include <Select3D_SensitiveEntity.hxx>
#include <SelectMgr_SensitiveEntity.hxx>
#include <StdSelect_BRepOwner.hxx>
#include <StdSelect_Shape.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Iterator.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "mitcad_bridge/mesh_shading.h"
#include "rust/cxx.h"
#include "view/ViewTessellation.hpp"

namespace mitcad {
namespace {

// One face's triangles for the bridge, in the face's own frame: what is
// made of them takes the face's place.
struct FaceTriangles {
  std::vector<double> points;         // x, y and z of each node
  std::vector<std::uint32_t> corners; // three nodes each, from 0
};

FaceTriangles trianglesOf(const TopoDS_Face& face) {
  FaceTriangles triangles;
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> mesh =
      BRep_Tool::Triangulation(TopoDS::Face(face.Located(TopLoc_Location())), location);
  if (mesh.IsNull() || mesh->NbTriangles() == 0 || mesh->NbNodes() == 0) {
    return triangles;
  }
  const gp_Trsf frame = location.Transformation();
  const bool moved = !location.IsIdentity();
  std::vector<double>& points = triangles.points;
  points.reserve(3 * static_cast<std::size_t>(mesh->NbNodes()));
  for (int i = 1; i <= mesh->NbNodes(); ++i) {
    gp_Pnt p = mesh->Node(i);
    if (moved) {
      p.Transform(frame);
    }
    points.push_back(p.X());
    points.push_back(p.Y());
    points.push_back(p.Z());
  }
  std::vector<std::uint32_t>& corners = triangles.corners;
  corners.reserve(3 * static_cast<std::size_t>(mesh->NbTriangles()));
  for (int i = 1; i <= mesh->NbTriangles(); ++i) {
    int a = 0;
    int b = 0;
    int c = 0;
    mesh->Triangle(i).Get(a, b, c);
    // From 0; a bad index (0 or below) becomes one past the end, which the
    // shading and the outline leave out.
    for (const int node : {a, b, c}) {
      corners.push_back(node >= 1 ? static_cast<std::uint32_t>(node - 1) : static_cast<std::uint32_t>(mesh->NbNodes()));
    }
  }
  return triangles;
}

// The display copy of one face's triangles, or null when none of them has
// an area. `leftOut` counts the triangles without area.
occ::handle<Poly_Triangulation> shadedCopy(const TopoDS_Face& face, std::size_t& nodes, std::size_t& leftOut) {
  const FaceTriangles own = trianglesOf(face);
  const std::vector<double>& points = own.points;
  const std::vector<std::uint32_t>& corners = own.corners;
  if (corners.empty()) {
    return occ::handle<Poly_Triangulation>();
  }
  const bridge::MeshShading made =
      bridge::mesh_crease_shading(rust::Slice<const double>(points.data(), points.size()),
                                  rust::Slice<const std::uint32_t>(corners.data(), corners.size()));
  const std::size_t vertices = made.sources.size();
  const std::size_t triangles = made.triangles.size() / 3;
  nodes += points.size() / 3;
  leftOut += corners.size() / 3 - triangles;
  if (triangles == 0 || vertices == 0) {
    return occ::handle<Poly_Triangulation>();
  }
  occ::handle<Poly_Triangulation> copy =
      new Poly_Triangulation(static_cast<int>(vertices), static_cast<int>(triangles), false, true);
  for (std::size_t v = 0; v < vertices; ++v) {
    const std::size_t node = made.sources[v];
    const int index = static_cast<int>(v) + 1;
    copy->SetNode(index, gp_Pnt(points[3 * node], points[3 * node + 1], points[3 * node + 2]));
    copy->SetNormal(index, NCollection_Vec3<float>(made.normals[3 * v], made.normals[3 * v + 1], made.normals[3 * v + 2]));
  }
  for (std::size_t t = 0; t < triangles; ++t) {
    copy->SetTriangle(static_cast<int>(t) + 1, Poly_Triangle(static_cast<int>(made.triangles[3 * t]) + 1,
                                                             static_cast<int>(made.triangles[3 * t + 1]) + 1,
                                                             static_cast<int>(made.triangles[3 * t + 2]) + 1));
  }
  return copy;
}

// An owner of a decomposed face of a mesh body whose highlight (the hover,
// OCCT's own selection highlight) is drawn from the face's display copy:
// its presentation (StdSelect_BRepOwner's myPrsSh) made here before the
// base class would make one of the model's face, which OCCT would shade
// with the averaged normals.
class MeshPartOwner : public StdSelect_BRepOwner {
public:
  MeshPartOwner(const occ::handle<StdSelect_BRepOwner>& owner, TopoDS_Shape drawn)
      : StdSelect_BRepOwner(owner->Shape(), owner->Priority(), owner->ComesFromDecomposition()),
        m_drawn(std::move(drawn)) {
    SetSelectable(owner->Selectable());
  }

  void HilightWithColor(const occ::handle<PrsMgr_PresentationManager>& manager,
                        const occ::handle<Prs3d_Drawer>& style, const int mode) override {
    if (!myPrsSh.IsNull() && myPrsSh->ToBeUpdated(true)) {
      myPrsSh.Nullify();
    }
    if (myPrsSh.IsNull()) {
      myPrsSh = new StdSelect_Shape(m_drawn, style);
      // Not meshed here when its body is not (mitcad#6083).
      limitPartMeshing(m_drawn, myPrsSh->Attributes(), Selectable());
    }
    StdSelect_BRepOwner::HilightWithColor(manager, style, mode);
  }

private:
  TopoDS_Shape m_drawn;
};

// Puts the model's shape back after a Compute that drew the copy.
class ShapeBack {
public:
  ShapeBack(TopoDS_Shape& shape, const TopoDS_Shape& drawn) : m_shape(shape), m_own(shape) { m_shape = drawn; }
  ~ShapeBack() { m_shape = m_own; }
  ShapeBack(const ShapeBack&) = delete;
  ShapeBack& operator=(const ShapeBack&) = delete;

private:
  TopoDS_Shape& m_shape;
  TopoDS_Shape m_own;
};

// Puts a colored shape's own colors back after a Compute that drew the
// copy with the colors on its faces' copies.
template <typename Map>
class MapBack {
public:
  MapBack(Map& own, Map& drawn) : m_own(own), m_drawn(drawn) { m_own.Exchange(m_drawn); }
  ~MapBack() { m_own.Exchange(m_drawn); }
  MapBack(const MapBack&) = delete;
  MapBack& operator=(const MapBack&) = delete;

private:
  Map& m_own;
  Map& m_drawn;
};

} // namespace

TopoDS_Shape meshOutline(const TopoDS_Face& face) {
  TopLoc_Location location;
  if (face.IsNull() || !BRep_Tool::Surface(face, location).IsNull()) {
    return TopoDS_Shape();
  }
  const FaceTriangles own = trianglesOf(face);
  if (own.corners.empty()) {
    return TopoDS_Shape();
  }
  const bridge::MeshOutline made =
      bridge::mesh_outline(rust::Slice<const double>(own.points.data(), own.points.size()),
                           rust::Slice<const std::uint32_t>(own.corners.data(), own.corners.size()));
  if (made.lengths.empty()) {
    return TopoDS_Shape();
  }
  TopoDS_Compound outline;
  BRep_Builder builder;
  builder.MakeCompound(outline);
  std::size_t next = 0;
  for (const std::uint32_t length : made.lengths) {
    // One edge a line, not one a triangle's side: a scan has hundreds of
    // thousands of them.
    NCollection_Array1<gp_Pnt> places(1, static_cast<int>(length));
    for (int i = 1; i <= static_cast<int>(length); ++i, ++next) {
      const std::size_t node = made.nodes[next];
      places(i) = gp_Pnt(own.points[3 * node], own.points[3 * node + 1], own.points[3 * node + 2]);
    }
    TopoDS_Edge edge;
    builder.MakeEdge(edge, new Poly_Polygon3D(places));
    builder.Add(outline, edge);
  }
  return outline;
}

std::shared_ptr<const MeshShading> MeshShading::of(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return nullptr;
  }
  auto shading = std::make_shared<MeshShading>();
  shading->m_source = shape;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (shading->m_copies.count(face.TShape().get()) != 0) {
      continue;
    }
    TopLoc_Location location;
    if (!BRep_Tool::Surface(face, location).IsNull()) {
      continue;
    }
    const occ::handle<Poly_Triangulation> copy = shadedCopy(face, shading->m_nodes, shading->m_leftOut);
    if (copy.IsNull()) {
      continue;
    }
    TopoDS_Face drawn;
    BRep_Builder().MakeFace(drawn, copy);
    shading->m_vertices += static_cast<std::size_t>(copy->NbNodes());
    shading->m_triangles += static_cast<std::size_t>(copy->NbTriangles());
    shading->m_copies.emplace(face.TShape().get(), drawn);
  }
  if (shading->m_copies.empty()) {
    return nullptr;
  }
  shading->m_drawn = shading->rebuilt(shape);
  return shading;
}

TopoDS_Shape MeshShading::copyOf(const TopoDS_Shape& face) const {
  if (face.IsNull() || face.ShapeType() != TopAbs_FACE) {
    return TopoDS_Shape();
  }
  const auto copy = m_copies.find(face.TShape().get());
  if (copy == m_copies.end()) {
    return TopoDS_Shape();
  }
  TopoDS_Shape placed = copy->second.Located(face.Location());
  placed.Orientation(face.Orientation());
  return placed;
}

TopoDS_Shape MeshShading::drawnOf(const TopoDS_Shape& shape) const {
  if (shape.IsNull()) {
    return shape;
  }
  if (shape.IsSame(m_source)) {
    TopoDS_Shape drawn = m_drawn;
    drawn.Orientation(shape.Orientation());
    return drawn;
  }
  return rebuilt(shape);
}

TopoDS_Shape MeshShading::rebuilt(const TopoDS_Shape& shape) const {
  switch (shape.ShapeType()) {
  case TopAbs_FACE: {
    const TopoDS_Shape copy = copyOf(shape);
    return copy.IsNull() ? shape : copy;
  }
  case TopAbs_COMPOUND:
  case TopAbs_COMPSOLID:
  case TopAbs_SOLID:
  case TopAbs_SHELL: {
    // A new container of the same kind, place and orientation, with its
    // parts rebuilt in their own places.
    TopoDS_Shape container = shape.EmptyCopied();
    BRep_Builder builder;
    for (TopoDS_Iterator it(shape, false, false); it.More(); it.Next()) {
      builder.Add(container, rebuilt(it.Value()));
    }
    return container;
  }
  default:
    // Wires, edges and vertices are drawn as they are.
    return shape;
  }
}

ShadedMeshBody::ShadedMeshBody(std::shared_ptr<const MeshShading> shading, const TopoDS_Shape& shape)
    : AIS_Shape(shape), m_shading(std::move(shading)) {}

void ShadedMeshBody::Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
                       const occ::handle<Prs3d_Presentation>& presentation, const int mode) {
  if (mode != AIS_Shaded || !m_shading || m_shading->drawn().IsNull()) {
    AIS_Shape::Compute(manager, presentation, mode);
    return;
  }
  // AIS_Shape's shaded presentation, of the copy: the faces with their
  // normals, the texture's and the transparency's handling as for any body.
  const ShapeBack back(myshape, m_shading->drawn());
  AIS_Shape::Compute(manager, presentation, mode);
}

void ShadedMeshBody::ComputeSelection(const occ::handle<SelectMgr_Selection>& selection, const int mode) {
  AIS_Shape::ComputeSelection(selection, mode);
  if (m_shading) {
    highlightFacesFromCopies(selection, *m_shading);
  }
}

ColoredMeshBody::ColoredMeshBody(std::shared_ptr<const MeshShading> shading, const TopoDS_Shape& shape)
    : AIS_ColoredShape(shape), m_shading(std::move(shading)) {}

void ColoredMeshBody::Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
                              const occ::handle<Prs3d_Presentation>& presentation, const int mode) {
  if (mode != AIS_Shaded || !m_shading || m_shading->drawn().IsNull()) {
    AIS_ColoredShape::Compute(manager, presentation, mode);
    return;
  }
  // AIS_ColoredShape's shaded presentation, of the copy: the colors set on
  // the model's faces (and on the body) bound to their copies, which are
  // the faces it finds in the copy.
  decltype(myShapeColors) drawnColors;
  for (decltype(myShapeColors)::Iterator it(myShapeColors); it.More(); it.Next()) {
    drawnColors.Bind(m_shading->drawnOf(it.Key()), it.Value());
  }
  const ShapeBack back(myshape, m_shading->drawn());
  const MapBack<decltype(myShapeColors)> colors(myShapeColors, drawnColors);
  AIS_ColoredShape::Compute(manager, presentation, mode);
}

void ColoredMeshBody::ComputeSelection(const occ::handle<SelectMgr_Selection>& selection, const int mode) {
  AIS_ColoredShape::ComputeSelection(selection, mode);
  if (m_shading) {
    highlightFacesFromCopies(selection, *m_shading);
  }
}

void highlightFacesFromCopies(const occ::handle<SelectMgr_Selection>& selection, const MeshShading& shading) {
  if (selection.IsNull()) {
    return;
  }
  // One new owner for each owner of a face with a copy (its entities may
  // share one).
  std::map<const SelectMgr_EntityOwner*, occ::handle<SelectMgr_EntityOwner>> replaced;
  const auto& entities = selection->Entities();
  for (int i = 0; i < entities.Length(); ++i) {
    const occ::handle<SelectMgr_SensitiveEntity>& entity = entities.Value(i);
    if (entity.IsNull() || entity->BaseSensitive().IsNull()) {
      continue;
    }
    const occ::handle<Select3D_SensitiveEntity>& sensitive = entity->BaseSensitive();
    const occ::handle<StdSelect_BRepOwner> owner = occ::handle<StdSelect_BRepOwner>::DownCast(sensitive->OwnerId());
    if (owner.IsNull() || !owner->ComesFromDecomposition() || !owner->HasShape() ||
        owner->Shape().ShapeType() != TopAbs_FACE) {
      continue;
    }
    auto known = replaced.find(owner.get());
    if (known == replaced.end()) {
      const TopoDS_Shape drawn = shading.copyOf(owner->Shape());
      if (drawn.IsNull()) {
        continue;
      }
      known = replaced.emplace(owner.get(), new MeshPartOwner(owner, drawn)).first;
    }
    sensitive->Set(known->second);
  }
}

} // namespace mitcad
