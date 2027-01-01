// SPDX-License-Identifier: MIT
// A sheet part at a stage of its folding in the 3D view (mitcad#6759,
// app/command-notes/folding.md): the triangles and edges of the
// `sheet_folding` query in place of the body, which the main window leaves
// out while the Folding panel is open, once for each occurrence shown. The
// panels and bends the fold under way turns are in the selection's color,
// two that run into each other in Interference's; the rest is lit in the
// body's own. Never picked. A stage only moves the points: the drawing is
// computed again on the same objects.
#include <cstddef>
#include <cstdint>
#include <memory>
#include <utility>
#include <vector>

#include <QColor>
#include <QString>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_MaterialAspect.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <TopLoc_Location.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../OcctViewer.hpp"
#include "../framework/Theme.hpp"
#include "../sheet/FoldingStage.hpp"

namespace mitcad {
namespace {

Quantity_Color stageColor(const QColor& color) {
  return Quantity_Color(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
}

class SheetStageObject : public AIS_InteractiveObject {
public:
  SheetStageObject(std::shared_ptr<const sheet::StageMesh> mesh, const QColor& body, bool dark)
      : m_mesh(std::move(mesh)), m_body(body), m_dark(dark) {}

  void setMesh(std::shared_ptr<const sheet::StageMesh> mesh) {
    m_mesh = std::move(mesh);
    SetToUpdate();
  }

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0 || m_mesh == nullptr || m_mesh->empty()) {
      return;
    }
    using Look = sheet::StageMesh::Look;
    add(presentation, Look::Plain, m_body.isValid() ? m_body : viewColor(ColorRole::Body, m_dark));
    add(presentation, Look::Turning, viewColor(ColorRole::Select, m_dark));
    add(presentation, Look::Met, viewColor(ColorRole::Interference, m_dark));
    if (m_mesh->lines.size() >= 2) {
      occ::handle<Graphic3d_ArrayOfSegments> segments =
          new Graphic3d_ArrayOfSegments(static_cast<int>(m_mesh->lines.size()));
      for (const std::uint32_t vertex : m_mesh->lines) {
        segments->AddVertex(pointAt(vertex));
      }
      const occ::handle<Graphic3d_Group> lines = presentation->NewGroup();
      lines->SetGroupPrimitivesAspect(
          new Graphic3d_AspectLine3d(stageColor(viewColor(ColorRole::Edge, m_dark)), Aspect_TOL_SOLID, 1.0));
      lines->AddPrimitiveArray(segments);
    }
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  gp_Pnt pointAt(std::uint32_t vertex) const {
    const float* p = m_mesh->points.data() + static_cast<std::size_t>(vertex) * 3;
    return gp_Pnt(p[0], p[1], p[2]);
  }

  // The triangles of one look, lit in one color.
  void add(const occ::handle<Prs3d_Presentation>& presentation, sheet::StageMesh::Look look,
           const QColor& color) const {
    const sheet::StageMesh& mesh = *m_mesh;
    // The look's own vertices, each once.
    std::vector<int> place(mesh.vertices(), 0);
    std::vector<std::uint32_t> vertices;
    std::vector<int> corners;
    for (std::size_t t = 0; t < mesh.owners.size(); ++t) {
      if (mesh.lookOf(t) != look) {
        continue;
      }
      for (std::size_t k = 0; k < 3; ++k) {
        const std::uint32_t vertex = mesh.triangles[t * 3 + k];
        if (place[vertex] == 0) {
          vertices.push_back(vertex);
          place[vertex] = static_cast<int>(vertices.size()); // counted from 1
        }
        corners.push_back(place[vertex]);
      }
    }
    if (corners.empty()) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfTriangles> triangles = new Graphic3d_ArrayOfTriangles(
        static_cast<int>(vertices.size()), static_cast<int>(corners.size()), Graphic3d_ArrayFlags_VertexNormal);
    for (const std::uint32_t vertex : vertices) {
      const float* n = mesh.normals.data() + static_cast<std::size_t>(vertex) * 3;
      const gp_Vec normal(n[0], n[1], n[2]);
      triangles->AddVertex(pointAt(vertex), normal.SquareMagnitude() > 1e-12 ? gp_Dir(normal) : gp_Dir(0.0, 0.0, 1.0));
    }
    for (std::size_t t = 0; t < corners.size(); t += 3) {
      triangles->AddEdges(corners[t], corners[t + 1], corners[t + 2]);
    }
    Graphic3d_MaterialAspect material(Graphic3d_NameOfMaterial_Plastified);
    material.SetColor(stageColor(color));
    occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
    fill->SetInteriorStyle(Aspect_IS_SOLID);
    fill->SetInteriorColor(stageColor(color));
    fill->SetFrontMaterial(material);
    fill->SetBackMaterial(material);
    fill->SetDistinguishOff();
    fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    // The edges are drawn on the faces.
    fill->SetPolygonOffsets(Aspect_POM_Fill, 1.0F, 1.0F);
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(fill);
    group->AddPrimitiveArray(triangles);
  }

  std::shared_ptr<const sheet::StageMesh> m_mesh;
  QColor m_body;
  bool m_dark = false;
};

} // namespace

void OcctViewer::setSheetStage(const std::shared_ptr<const sheet::StageMesh>& mesh,
                               const std::vector<SheetStagePlace>& places) {
  const bool shown = mesh != nullptr && !mesh->empty() && !places.empty();
  // The same places in the same background: only the points moved.
  const bool moves = shown && places == m_sheetStagePlaces && m_backgroundDark == m_sheetStageDark &&
                     m_sheetStages.size() == places.size();
  if (moves) {
    noteModelMoves();
    for (const occ::handle<AIS_InteractiveObject>& object : m_sheetStages) {
      static_cast<SheetStageObject*>(object.get())->setMesh(mesh);
      m_context->Redisplay(object, false);
    }
  } else {
    for (const occ::handle<AIS_InteractiveObject>& object : m_sheetStages) {
      m_context->Remove(object, false);
    }
    m_sheetStages.clear();
    m_sheetStagePlaces = shown ? places : std::vector<SheetStagePlace>();
    m_sheetStageDark = m_backgroundDark;
    for (const SheetStagePlace& place : m_sheetStagePlaces) {
      occ::handle<AIS_InteractiveObject> object = new SheetStageObject(mesh, place.color, m_backgroundDark);
      m_context->Display(object, 0, -1, false);
      m_context->SetLocation(object, place.placement);
      m_sheetStages.push_back(object);
    }
  }
  // For UI tests: what is drawn, when it changes.
  const QString logged =
      shown ? QStringLiteral("%1, %2 place(s)").arg(mesh->log()).arg(static_cast<qulonglong>(places.size()))
            : QStringLiteral("Sheet stage: none");
  if (logged != m_loggedSheetStage) {
    m_loggedSheetStage = logged;
    qDebug().noquote() << logged;
  }
  sceneChanged();
}

} // namespace mitcad
