// SPDX-License-Identifier: MIT
#pragma once

// The shading of mesh bodies (mitcad#2795, GitHub mitcad/Mitcad#855).
//
// A mesh body's faces have no surfaces, only triangles whose nodes are
// shared by all the triangles around them (an STL file's, an OBJ file's).
// OCCT shades such a face with one normal per node, the average of the
// triangles around it: every hard edge was rounded off, and long thin
// triangles across a flat face (lettering, a hole's rim) showed false
// ripples and streaks. The view draws a mesh body from a copy of its
// triangles instead, whose nodes are copied once per smooth group of the
// triangles around them, with a normal each (`mitcad_preview::shading`
// through the bridge mitcad_bridge/mesh_shading.h): edges where the
// triangles part by the crease angle (40°) or more are drawn sharp, flat
// faces flat, curved ones smooth. The body itself is not changed: picking,
// measuring, export and Convert to solid read its own triangles.
//
// A mesh body with faces in colors of their own (ColoredMeshBody) or with a
// texture (TexturedBody) is shaded from the same copy (mitcad#2852).

#include <cstddef>
#include <memory>
#include <unordered_map>

#include <AIS_ColoredShape.hxx>
#include <AIS_Shape.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <SelectMgr_Selection.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_TShape.hxx>

namespace mitcad {

// The display copy of a shape's faces without surfaces.
class MeshShading {
public:
  // The copy of `shape`, null when it has no face without a surface that
  // has triangles to draw.
  static std::shared_ptr<const MeshShading> of(const TopoDS_Shape& shape);

  // The shape it is the copy of.
  const TopoDS_Shape& source() const { return m_source; }
  // The source with each face without a surface replaced by its copy, in
  // the source's places and orientations.
  const TopoDS_Shape& drawn() const { return m_drawn; }
  // The copy of a face of the source (any of its places), located and
  // oriented as `face`; null when the face has none.
  TopoDS_Shape copyOf(const TopoDS_Shape& face) const;
  // A shape of the source as drawn: the source itself drawn(), a face its
  // copy (a face without one itself), a solid, shell or compound rebuilt
  // with its faces' copies; wires, edges and vertices as they are.
  TopoDS_Shape drawnOf(const TopoDS_Shape& shape) const;

  // For the log and the UI tests: the source's nodes, the copies' vertices,
  // their triangles and the triangles without area left out of them.
  std::size_t nodes() const { return m_nodes; }
  std::size_t vertices() const { return m_vertices; }
  std::size_t triangles() const { return m_triangles; }
  std::size_t leftOut() const { return m_leftOut; }

private:
  TopoDS_Shape rebuilt(const TopoDS_Shape& shape) const;

  TopoDS_Shape m_source;
  TopoDS_Shape m_drawn;
  // The copies, unlocated, by the source face's TShape.
  std::unordered_map<const TopoDS_TShape*, TopoDS_Face> m_copies;
  std::size_t m_nodes = 0;
  std::size_t m_vertices = 0;
  std::size_t m_triangles = 0;
  std::size_t m_leftOut = 0;
};

// A mesh body as the view draws it: shaded from its MeshShading's copy,
// and the hover and selection highlight of its faces too. Its shape, its
// selection and its picking stay the model's. (Not named MeshBody: the
// struct of that name in files/SaveAsMesh.hpp shares this namespace, and
// two classes of one name broke the bodies' destructors.)
class ShadedMeshBody : public AIS_Shape {
public:
  ShadedMeshBody(std::shared_ptr<const MeshShading> shading, const TopoDS_Shape& shape);

  const std::shared_ptr<const MeshShading>& meshShading() const { return m_shading; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override;
  void ComputeSelection(const occ::handle<SelectMgr_Selection>& selection, const int mode) override;

private:
  std::shared_ptr<const MeshShading> m_shading;
};

// A mesh body with faces in colors of their own (mitcad#2852): drawn as
// AIS_ColoredShape draws it, its shaded mode from its MeshShading's copy with
// each face's color (its custom aspects) on the face's copy, and the hover
// and selection highlight of its faces from the copies too. Its shape, its
// colors as set, its selection and its picking stay the model's.
class ColoredMeshBody : public AIS_ColoredShape {
public:
  ColoredMeshBody(std::shared_ptr<const MeshShading> shading, const TopoDS_Shape& shape);

  const std::shared_ptr<const MeshShading>& meshShading() const { return m_shading; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override;
  void ComputeSelection(const occ::handle<SelectMgr_Selection>& selection, const int mode) override;

private:
  std::shared_ptr<const MeshShading> m_shading;
};

// The lines that outline a face without a surface (mitcad#6849), which has
// no edges of its own: its triangles' border and their edges sharp by the
// crease angle; of a smooth closed mesh, which has neither, where it turns
// away from each axis (`mitcad_preview::mesh_outline`). In the face's own
// frame, wherever `face` is placed; each line one edge that carries its
// polyline and no curve. Null when the face has a surface or no triangles.
TopoDS_Shape meshOutline(const TopoDS_Face& face);

// Gives each owner in `selection` of a decomposed face that has a copy in
// `shading` a hover and selection highlight drawn from the copy (OCCT would
// shade the model's face with its averaged normals); its picking stays the
// model face's. For the selections of the mesh bodies' presentations.
void highlightFacesFromCopies(const occ::handle<SelectMgr_Selection>& selection, const MeshShading& shading);

} // namespace mitcad
