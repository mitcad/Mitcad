// SPDX-License-Identifier: MIT
// What an airflow study draws beside its colored surface and its
// streamlines (mitcad#6076; app/COMMANDS.md "The Simulate workspace:
// Airflow"): the vortices as see-through surfaces, by the air's speed on the
// legend's colors while the lines have them, else in one plain color (the
// members' blue gray), and the dots that move along the streamlines, in the
// color of the wind's arrow. Part of the results in the view: they come and go
// with ResultsMesh::airflow; nothing of them
// is picked. The numbers come from simulate/AirflowResults.cpp.
#include <cstddef>
#include <cstdint>
#include <memory>
#include <utility>
#include <vector>

#include <QColor>
#include <QPalette>
#include <QString>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Graphic3d_ArrayOfPoints.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_AspectMarker3d.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_MarkerImage.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <NCollection_Vec4.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <Quantity_ColorRGBA.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Pnt.hxx>

#include "../OcctViewer.hpp"
#include "../framework/Theme.hpp"
#include "../simulate/AirflowResults.hpp"
#include "../simulate/SimulationResults.hpp"
#include "ViewCard.hpp"
#include "ViewLabelPlace.hpp"

namespace mitcad {
namespace {

// The vortices' opacity, 0 to 255: the body and the lines show through one,
// and one behind another reads denser.
constexpr std::uint8_t kVortexAlpha = 96;

// The pictures of the moving dots after which the whole scene is drawn once:
// only then does OCCT let go of the replaced ones' buffers (as
// view/ReplacedPictures.hpp says of textures; these are some ten kilobytes each).
constexpr int kMostDotPictures = 100;

Quantity_Color airColor(const QColor& color) {
  return Quantity_Color(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
}

NCollection_Vec4<std::uint8_t> seeThrough(const QColor& color) {
  const Quantity_Color shown = airColor(color);
  const auto part = [](double value) { return static_cast<std::uint8_t>(value * 255.0 + 0.5); };
  return NCollection_Vec4<std::uint8_t>(part(shown.Red()), part(shown.Green()), part(shown.Blue()), kVortexAlpha);
}

class AirflowVorticesObject : public AIS_InteractiveObject {
public:
  AirflowVorticesObject(std::shared_ptr<const simulate::AirflowPicture> picture, std::vector<QColor> colors)
      : m_picture(std::move(picture)), m_colors(std::move(colors)) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    const simulate::AirflowVortices& vortices = m_picture->vortices;
    if (mode != 0 || vortices.empty() || m_colors.size() != vortices.values.size()) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfTriangles> triangles =
        new Graphic3d_ArrayOfTriangles(static_cast<int>(vortices.values.size()),
                                       static_cast<int>(vortices.triangles.size()), Graphic3d_ArrayFlags_VertexColor);
    for (std::size_t v = 0; v < vortices.values.size(); ++v) {
      triangles->AddVertex(
          gp_Pnt(vortices.points[3 * v], vortices.points[3 * v + 1], vortices.points[3 * v + 2]),
          seeThrough(m_colors[v]));
    }
    for (std::size_t t = 0; t + 2 < vortices.triangles.size(); t += 3) {
      // The array's vertices count from 1.
      triangles->AddEdges(vortices.triangles[t] + 1, vortices.triangles[t + 1] + 1, vortices.triangles[t + 2] + 1);
    }
    occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
    fill->SetInteriorStyle(Aspect_IS_SOLID);
    fill->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
    fill->SetInteriorColor(Quantity_ColorRGBA(airColor(m_colors.front()), static_cast<float>(kVortexAlpha) / 255.0f));
    fill->SetAlphaMode(Graphic3d_AlphaMode_Blend);
    fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    fill->SetDistinguishOff();
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(fill);
    group->AddPrimitiveArray(triangles);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  std::shared_ptr<const simulate::AirflowPicture> m_picture;
  std::vector<QColor> m_colors; // one for each point
};

// A moving dot's image, made once for its colors and the pixel ratio: the dots
// are given anew for each picture of the animation. OCCT's own ball is a hollow
// ring at this size.
occ::handle<Graphic3d_MarkerImage> dotImage(const QColor& color, const QColor& edge, qreal ratio) {
  static occ::handle<Graphic3d_MarkerImage> image;
  static QString madeFor;
  const QString key =
      QStringLiteral("%1 %2 %3").arg(color.name(QColor::HexArgb), edge.name(QColor::HexArgb)).arg(ratio);
  if (image.IsNull() || key != madeFor) {
    image = viewMarkerImage(viewMarkImage(ViewMark::Dot, color, edge, 3.0, ratio));
    madeFor = key;
  }
  return image;
}

class AirflowDotsObject : public AIS_InteractiveObject {
public:
  AirflowDotsObject(std::vector<float> dots, const occ::handle<Graphic3d_MarkerImage>& image)
      : m_dots(std::move(dots)), m_image(image) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0 || m_dots.size() < 3 || m_image.IsNull()) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfPoints> points = new Graphic3d_ArrayOfPoints(static_cast<int>(m_dots.size() / 3));
    for (std::size_t i = 0; i + 2 < m_dots.size(); i += 3) {
      points->AddVertex(gp_Pnt(m_dots[i], m_dots[i + 1], m_dots[i + 2]));
    }
    // White: the image has the colors.
    const occ::handle<Graphic3d_AspectMarker3d> aspect =
        new Graphic3d_AspectMarker3d(Aspect_TOM_USERDEFINED, Quantity_Color(Quantity_NOC_WHITE), 1.0);
    aspect->SetMarkerImage(m_image);
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(aspect);
    group->AddPrimitiveArray(points);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  std::vector<float> m_dots;
  occ::handle<Graphic3d_MarkerImage> m_image;
};

} // namespace

void OcctViewer::setAirflowPicture(const simulate::ResultsMesh& mesh) {
  if (!m_airflowVortices.IsNull()) {
    m_context->Remove(m_airflowVortices, false);
    m_airflowVortices.Nullify();
  }
  const std::shared_ptr<const simulate::AirflowPicture>& picture = mesh.airflow;
  if (picture && !picture->vortices.empty()) {
    const QColor low = viewColor(ColorRole::SimulationLow, m_backgroundDark);
    const QColor mid = viewColor(ColorRole::SimulationMid, m_backgroundDark);
    const QColor high = viewColor(ColorRole::SimulationHigh, m_backgroundDark);
    const QColor plain = viewColor(ColorRole::SimulationMember, m_backgroundDark);
    std::vector<QColor> colors;
    colors.reserve(picture->vortices.values.size());
    for (const float value : picture->vortices.values) {
      colors.push_back(picture->colored
                           ? simulate::scaleColor(mesh.colorAt(static_cast<double>(value)), low, mid, high)
                           : plain);
    }
    m_airflowVortices = new AirflowVorticesObject(picture, std::move(colors));
    m_context->Display(m_airflowVortices, 0, -1, false);
    // The results' own layer: a vortex behind the body is hidden by it.
    m_context->SetZLayer(m_airflowVortices, Graphic3d_ZLayerId_Topmost);
    showUnderNoCards(m_airflowVortices);
  }
  setAirflowDots(std::vector<float>());
  const QString logged =
      picture ? picture->log(mesh.study) : QStringLiteral("Simulation airflow picture: none");
  if (logged != m_loggedAirflowPicture) {
    m_loggedAirflowPicture = logged;
    qDebug().noquote() << logged;
  }
}

void OcctViewer::setAirflowDots(const std::vector<float>& dots) {
  if (m_airflowDots.IsNull() && dots.empty()) {
    return;
  }
  if (!m_airflowDots.IsNull()) {
    m_context->Remove(m_airflowDots, false);
    m_airflowDots.Nullify();
  }
  if (!dots.empty()) {
    m_airflowDots = new AirflowDotsObject(dots, dotImage(viewColor(ColorRole::SimulationLoad, m_backgroundDark),
                                                         palette().color(QPalette::Window), devicePixelRatioF()));
    // In its layer from the start, never in the scene's own.
    m_airflowDots->SetZLayer(Graphic3d_ZLayerId_Topmost);
    m_context->Display(m_airflowDots, 0, -1, false);
    showUnderNoCards(m_airflowDots);
    // The topmost layer is an immediate one: a frame draws the moved dots
    // over the scene it keeps, not the whole scene again (mitcad#6867).
    if (++m_airflowDotPictures < kMostDotPictures) {
      requestFrame();
      return;
    }
  }
  m_airflowDotPictures = 0;
  sceneChanged();
}

} // namespace mitcad
