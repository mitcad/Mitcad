// SPDX-License-Identifier: MIT
// The machine's table (FX1) and the setup's fixtures (FX2) in the 3D view
// while Simulate is open (app/COMMANDS.md "The CNC group"):
// cam::TableSolid lit in its own colour, the table with its holes' rings.
// The table is in the design's layer, under the stock's, so it never hides
// the stock or the tool; the fixtures are in the stock's, so a jaw in
// front of the stock hides it. Never picked, and left out of Fit.
#include <cstddef>
#include <utility>

#include <QColor>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_MaterialAspect.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "../OcctViewer.hpp"
#include "../cam/CamTable.hpp"
#include "../framework/Theme.hpp"

namespace mitcad {
namespace {

// How much of what is behind see-through fixtures shows.
constexpr float kSeeThrough = 0.6f;

Quantity_Color tableColor(ColorRole role, bool dark) {
  const QColor color = viewColor(role, dark);
  return Quantity_Color(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
}

class CamTable : public AIS_InteractiveObject {
public:
  CamTable(cam::TableSolid table, ColorRole role, bool dark, bool seeThrough)
      : m_table(std::move(table)), m_role(role), m_dark(dark), m_seeThrough(seeThrough) {
    SetInfiniteState(true);
  }

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0) {
      return;
    }
    // Left out of Fit: the part stays the size it was on the screen.
    presentation->SetInfiniteState(true);
    const cam::SolidPart& part = m_table.part;
    occ::handle<Graphic3d_ArrayOfTriangles> triangles = new Graphic3d_ArrayOfTriangles(
        part.vertices(), static_cast<int>(part.triangles.size()), Graphic3d_ArrayFlags_VertexNormal);
    for (int v = 0; v < part.vertices(); ++v) {
      const std::size_t k = static_cast<std::size_t>(v) * 3;
      triangles->AddVertex(gp_Pnt(part.points[k], part.points[k + 1], part.points[k + 2]),
                           gp_Dir(part.normals[k], part.normals[k + 1], part.normals[k + 2]));
    }
    for (std::size_t t = 0; t + 2 < part.triangles.size(); t += 3) {
      // The array's vertices count from 1.
      triangles->AddEdges(part.triangles[t] + 1, part.triangles[t + 1] + 1, part.triangles[t + 2] + 1);
    }
    const Quantity_Color color = tableColor(m_role, m_dark);
    Graphic3d_MaterialAspect material(Graphic3d_NameOfMaterial_Plastified);
    material.SetColor(color);
    if (m_seeThrough) {
      material.SetTransparency(kSeeThrough);
    }
    occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
    fill->SetInteriorStyle(Aspect_IS_SOLID);
    fill->SetInteriorColor(color);
    fill->SetFrontMaterial(material);
    fill->SetBackMaterial(material);
    fill->SetDistinguishOff();
    fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(fill);
    group->AddPrimitiveArray(triangles);
    if (m_table.lines.empty()) {
      return;
    }
    const int points = static_cast<int>(m_table.lines.size() / 3);
    occ::handle<Graphic3d_ArrayOfSegments> rings = new Graphic3d_ArrayOfSegments(points);
    for (int v = 0; v < points; ++v) {
      const std::size_t k = static_cast<std::size_t>(v) * 3;
      rings->AddVertex(m_table.lines[k], m_table.lines[k + 1], m_table.lines[k + 2]);
    }
    const occ::handle<Graphic3d_Group> lines = presentation->NewGroup();
    lines->SetGroupPrimitivesAspect(
        new Graphic3d_AspectLine3d(tableColor(ColorRole::CamTableHole, m_dark), Aspect_TOL_SOLID, 1.0));
    lines->AddPrimitiveArray(rings);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  cam::TableSolid m_table;
  ColorRole m_role;
  bool m_dark = false;
  bool m_seeThrough = false;
};

} // namespace

void OcctViewer::setCamTable(const cam::TableSolid& table) {
  if (m_camTable.IsNull() && table.empty()) {
    return;
  }
  if (!m_camTable.IsNull()) {
    m_context->Remove(m_camTable, false);
    m_camTable.Nullify();
  }
  if (!table.empty()) {
    m_camTable = new CamTable(table, ColorRole::CamTable, m_backgroundDark, false);
    m_context->Display(m_camTable, 0, -1, false);
  }
  qDebug().noquote() << (table.empty() ? QStringLiteral("CAM table overlay: none")
                                       : QStringLiteral("CAM table overlay: drawn"));
  sceneChanged();
}

void OcctViewer::setCamFixtures(const cam::TableSolid& fixtures, bool seeThrough) {
  if (m_camFixtures.IsNull() && fixtures.empty()) {
    return;
  }
  if (!m_camFixtures.IsNull()) {
    m_context->Remove(m_camFixtures, false);
    m_camFixtures.Nullify();
  }
  if (!fixtures.empty()) {
    m_camFixtures = new CamTable(fixtures, ColorRole::CamFixture, m_backgroundDark, seeThrough);
    m_context->Display(m_camFixtures, 0, -1, false);
    // With the stock (setCamStock): what is in front hides what is behind.
    m_context->SetZLayer(m_camFixtures, Graphic3d_ZLayerId_Topmost);
  }
  qDebug().noquote() << (fixtures.empty() ? QStringLiteral("CAM fixtures overlay: none")
                         : seeThrough     ? QStringLiteral("CAM fixtures overlay: see-through")
                                          : QStringLiteral("CAM fixtures overlay: drawn"));
  sceneChanged();
}

} // namespace mitcad
