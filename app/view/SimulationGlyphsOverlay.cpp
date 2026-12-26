// SPDX-License-Identifier: MIT
// A simulation study's glyphs in the view (mitcad#1335 section 14,
// mitcad#3881; app/COMMANDS.md "The Simulate workspace"): the supports' cones and
// the edges and vertices they hold in SimulationSupport, the loads' arrows,
// a pressure's hatching and the edges and vertices loaded in
// SimulationLoad, a contact's two sides tinted see-through in
// SimulationContactA and SimulationContactB; over the bodies, never
// picked, and hidden while results are shown (they would stand where the
// undeformed bodies are) unless a panel draws its support or load over them
// (mitcad#6728). Results' Supports and Loads draws the supports and loads
// where the deformed shape has them, with the results. The lines and, with
// Preferences' Simulation Glyphs on Shaded, the lit cones and shafts come
// from simulate/SimulationGlyphs.cpp, a captioned arrow's label is drawn by
// view/ViewLabels.hpp.
#include <cstddef>
#include <vector>

#include <QColor>
#include <QString>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Graphic3d_ArrayOfPoints.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_AspectMarker3d.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_MaterialAspect.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <Quantity_ColorRGBA.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "../OcctViewer.hpp"
#include "../framework/Theme.hpp"
#include "../simulate/SimulationGlyphs.hpp"
#include "../simulate/SimulationResults.hpp"
#include "ViewLabels.hpp"

namespace mitcad {
namespace {

Quantity_Color glyphColor(const QColor& color) {
  return Quantity_Color(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
}

// A contact side's tint: see-through enough to show the body under it.
constexpr float kContactOpacity = 0.45f;

class SimulationGlyphsObject : public AIS_InteractiveObject {
public:
  SimulationGlyphsObject(const simulate::GlyphSet& glyphs, bool dark, bool shaded)
      : m_glyphs(glyphs), m_dark(dark), m_shaded(shaded) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0 || m_glyphs.empty()) {
      return;
    }
    const QColor support = viewColor(ColorRole::SimulationSupport, m_dark);
    const QColor load = viewColor(ColorRole::SimulationLoad, m_dark);
    // The contacts' sides first, under the lines.
    for (const simulate::StudyGlyph& glyph : m_glyphs.glyphs) {
      if (glyph.kind != simulate::StudyGlyph::Kind::Contact || glyph.triangles.size() < 9) {
        continue;
      }
      const QColor tint =
          viewColor(glyph.side == 0 ? ColorRole::SimulationContactA : ColorRole::SimulationContactB, m_dark);
      const int count = static_cast<int>(glyph.triangles.size() / 3);
      occ::handle<Graphic3d_ArrayOfTriangles> triangles = new Graphic3d_ArrayOfTriangles(count);
      for (std::size_t i = 0; i + 2 < glyph.triangles.size(); i += 3) {
        triangles->AddVertex(gp_Pnt(glyph.triangles[i], glyph.triangles[i + 1], glyph.triangles[i + 2]));
      }
      occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
      fill->SetInteriorStyle(Aspect_IS_SOLID);
      fill->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
      fill->SetInteriorColor(Quantity_ColorRGBA(glyphColor(tint), kContactOpacity));
      fill->SetAlphaMode(Graphic3d_AlphaMode_Blend);
      fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
      fill->SetDistinguishOff();
      const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
      group->SetGroupPrimitivesAspect(fill);
      group->AddPrimitiveArray(triangles);
    }
    // The edges and vertices a support or load names, drawn wider.
    std::vector<float> supportEdges;
    std::vector<float> loadEdges;
    std::vector<float> supportPoints;
    std::vector<float> loadPoints;
    // The beams' lines and the shells' outlines (mitcad#4809).
    std::vector<float> members;
    for (const simulate::StudyGlyph& glyph : m_glyphs.glyphs) {
      if (glyph.kind == simulate::StudyGlyph::Kind::Member) {
        members.insert(members.end(), glyph.segments.begin(), glyph.segments.end());
        continue;
      }
      const bool held = glyph.kind == simulate::StudyGlyph::Kind::Support;
      if (!held && glyph.kind != simulate::StudyGlyph::Kind::Load) {
        continue;
      }
      std::vector<float>& edges = held ? supportEdges : loadEdges;
      std::vector<float>& points = held ? supportPoints : loadPoints;
      edges.insert(edges.end(), glyph.segments.begin(), glyph.segments.end());
      points.insert(points.end(), glyph.points.begin(), glyph.points.end());
    }
    if (m_shaded) {
      const simulate::GlyphSolids solids = simulate::glyphSolids(m_glyphs);
      addSolid(presentation, solids.support, support);
      addSolid(presentation, solids.load, load);
    }
    const simulate::GlyphLines lines = simulate::glyphLines(m_glyphs, m_shaded);
    // The members under the supports' and loads' lines.
    addSegments(presentation, members, viewColor(ColorRole::SimulationMember, m_dark), 2.5);
    addSegments(presentation, lines.support, support, 1.5);
    addSegments(presentation, lines.load, load, 1.5);
    addSegments(presentation, supportEdges, support, 3.0);
    addSegments(presentation, loadEdges, load, 3.0);
    addPoints(presentation, supportPoints, support);
    addPoints(presentation, loadPoints, load);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  static void addSegments(const occ::handle<Prs3d_Presentation>& presentation, const std::vector<float>& xyz,
                          const QColor& color, double width) {
    if (xyz.size() < 6) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfSegments> segments =
        new Graphic3d_ArrayOfSegments(static_cast<int>(xyz.size() / 3));
    for (std::size_t i = 0; i + 5 < xyz.size(); i += 6) {
      segments->AddVertex(gp_Pnt(xyz[i], xyz[i + 1], xyz[i + 2]));
      segments->AddVertex(gp_Pnt(xyz[i + 3], xyz[i + 4], xyz[i + 5]));
    }
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(new Graphic3d_AspectLine3d(glyphColor(color), Aspect_TOL_SOLID, width));
    group->AddPrimitiveArray(segments);
  }

  // Cones and shafts lit as the bodies are (mitcad#6728).
  static void addSolid(const occ::handle<Prs3d_Presentation>& presentation, const simulate::GlyphSolid& solid,
                       const QColor& color) {
    if (solid.points.size() < 9 || solid.normals.size() != solid.points.size()) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfTriangles> triangles = new Graphic3d_ArrayOfTriangles(
        static_cast<int>(solid.points.size() / 3), 0, Graphic3d_ArrayFlags_VertexNormal);
    for (std::size_t i = 0; i + 2 < solid.points.size(); i += 3) {
      triangles->AddVertex(gp_Pnt(solid.points[i], solid.points[i + 1], solid.points[i + 2]),
                           gp_Dir(solid.normals[i], solid.normals[i + 1], solid.normals[i + 2]));
    }
    Graphic3d_MaterialAspect material(Graphic3d_NameOfMaterial_Plastified);
    material.SetColor(glyphColor(color));
    occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
    fill->SetInteriorStyle(Aspect_IS_SOLID);
    fill->SetInteriorColor(glyphColor(color));
    fill->SetFrontMaterial(material);
    fill->SetBackMaterial(material);
    fill->SetDistinguishOff();
    fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(fill);
    group->AddPrimitiveArray(triangles);
  }

  static void addPoints(const occ::handle<Prs3d_Presentation>& presentation, const std::vector<float>& xyz,
                        const QColor& color) {
    if (xyz.size() < 3) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfPoints> points = new Graphic3d_ArrayOfPoints(static_cast<int>(xyz.size() / 3));
    for (std::size_t i = 0; i + 2 < xyz.size(); i += 3) {
      points->AddVertex(gp_Pnt(xyz[i], xyz[i + 1], xyz[i + 2]));
    }
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(new Graphic3d_AspectMarker3d(Aspect_TOM_BALL, glyphColor(color), 3.0));
    group->AddPrimitiveArray(points);
  }

  simulate::GlyphSet m_glyphs;
  bool m_dark = false;
  bool m_shaded = false;
};

// A captioned arrow's label, at its tail: the wind of an airflow study
// (mitcad#6076).
std::vector<ViewLabel> glyphLabels(const simulate::GlyphSet& glyphs) {
  std::vector<ViewLabel> labels;
  for (const simulate::StudyGlyph& glyph : glyphs.glyphs) {
    if (glyph.caption.isEmpty() || glyph.arrows.empty()) {
      continue;
    }
    const simulate::StudyGlyph::Arrow& arrow = glyph.arrows.front();
    ViewLabel label;
    label.text = glyph.caption;
    label.arrow = true;
    label.at = gp_Pnt(arrow.at[0] - arrow.direction[0] * arrow.length, arrow.at[1] - arrow.direction[1] * arrow.length,
                      arrow.at[2] - arrow.direction[2] * arrow.length);
    label.from = gp_Pnt(arrow.at[0], arrow.at[1], arrow.at[2]);
    labels.push_back(label);
  }
  return labels;
}

} // namespace

void OcctViewer::setSimulationGlyphs(const simulate::GlyphSet& glyphs, bool overResults) {
  if (!m_simulationGlyphs.IsNull()) {
    m_context->Remove(m_simulationGlyphs, false);
    m_simulationGlyphs.Nullify();
  }
  m_simulationGlyphSet = glyphs;
  m_simulationGlyphsOver = overResults && !glyphs.empty();
  if (!glyphs.empty()) {
    m_simulationGlyphs = new SimulationGlyphsObject(glyphs, m_backgroundDark, m_simulationGlyphsShaded);
  }
  // Hidden while results are shown (setSimulationResults shows them
  // again when the results go).
  showSimulationGlyphs(m_simulationResults.IsNull());
  drawSimulationResultGlyphs();
  simulationLabels().setLabels(ViewLabels::Group::Glyphs, glyphLabels(glyphs));
  const QString logged = glyphs.log();
  // A panel's are not the study's yet: the window logs them itself.
  if (!m_simulationGlyphsOver && logged != m_loggedSimulationGlyphs) {
    m_loggedSimulationGlyphs = logged;
    qDebug().noquote() << logged;
  }
  sceneChanged();
}

void OcctViewer::showSimulationGlyphs(bool alone) {
  if (m_simulationGlyphs.IsNull()) {
    return;
  }
  const bool shown = m_context->IsDisplayed(m_simulationGlyphs);
  if (!alone && !m_simulationGlyphsOver) {
    if (shown) {
      m_context->Erase(m_simulationGlyphs, false);
    }
    return;
  }
  if (!shown) {
    m_context->Display(m_simulationGlyphs, 0, -1, false);
  }
  // Over the results' surface, which has the topmost layer's depth.
  m_context->SetZLayer(m_simulationGlyphs, alone ? Graphic3d_ZLayerId_Topmost : m_simulationGlyphLayer);
}

void OcctViewer::drawSimulationResultGlyphs() {
  if (!m_simulationResultGlyphs.IsNull()) {
    m_context->Remove(m_simulationResultGlyphs, false);
    m_simulationResultGlyphs.Nullify();
  }
  // Not beside a panel's, which has them all.
  if (m_simulationResultGlyphSet.empty() || m_simulationGlyphsOver) {
    return;
  }
  m_simulationResultGlyphs =
      new SimulationGlyphsObject(m_simulationResultGlyphSet, m_backgroundDark, m_simulationGlyphsShaded);
  m_context->Display(m_simulationResultGlyphs, 0, -1, false);
  m_context->SetZLayer(m_simulationResultGlyphs, m_simulationGlyphLayer);
}

void OcctViewer::setSimulationGlyphsShaded(bool shaded) {
  if (shaded == m_simulationGlyphsShaded) {
    return;
  }
  m_simulationGlyphsShaded = shaded;
  qDebug().noquote() << QStringLiteral("Simulation glyphs drawn: %1")
                            .arg(shaded ? QStringLiteral("shaded") : QStringLiteral("lines"));
  const simulate::GlyphSet glyphs = m_simulationGlyphSet;
  setSimulationGlyphs(glyphs, m_simulationGlyphsOver);
}

} // namespace mitcad
