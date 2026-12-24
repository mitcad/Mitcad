// SPDX-License-Identifier: MIT
// A flow study's arrows, lines and marked points in the 3D view
// (mitcad#6074, mitcad#6075, mitcad#6076, mitcad#6077; simulate/FlowScene.hpp,
// app/simulate/README.md "Color roles"): arrows in SimulationLoad, a
// reference line dashed in the bodies' edge color, flow lines in
// SimulationMember or, with values, on the results' scale; each in its color
// as it is, not darkened by the lights. The captions, and the marks as dots and
// rings in SimulationLoad, are view/ViewLabels.hpp's. Drawn over the bodies, so
// that an arrow inside an impeller is seen, but not under the see-through
// rows at the top of the view and the cards along its bottom
// (clipFlowPictures); nothing of it is picked. The legend is the results' own
// (SimulationResultsOverlay.cpp).
#include <cstddef>
#include <vector>

#include <QColor>
#include <QMargins>
#include <QString>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_Camera.hxx>
#include <Graphic3d_ClipPlane.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <Prs3d_Presentation.hxx>
#include <Prs3d_ToolCylinder.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../OcctViewer.hpp"
#include "../framework/Theme.hpp"
#include "../simulate/SimulationResults.hpp"
#include "ViewLabelPlace.hpp"
#include "ViewLabels.hpp"

namespace mitcad {
namespace {

Quantity_Color sceneColor(const QColor& color) {
  return Quantity_Color(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
}

gp_Pnt pointOf(const simulate::FlowPoint3& at) { return gp_Pnt(at[0], at[1], at[2]); }

// An arrow's proportions by its length: the head's share, the head's and the
// shaft's radii.
constexpr double kHead = 0.25;
constexpr double kHeadRadius = 0.08;
constexpr double kShaftRadius = 0.028;
constexpr int kSides = 20;

class FlowSceneObject : public AIS_InteractiveObject {
public:
  FlowSceneObject(const simulate::ResultsMesh& mesh, bool dark) : m_mesh(mesh), m_dark(dark) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0) {
      return;
    }
    const simulate::FlowScene& scene = m_mesh.scene;
    const QColor arrowColor = viewColor(ColorRole::SimulationLoad, m_dark);
    const QColor edgeColor = viewColor(ColorRole::Edge, m_dark);
    addLines(presentation);
    for (const simulate::FlowArrow& arrow : scene.arrows) {
      const gp_Pnt from = pointOf(arrow.from);
      const gp_Pnt to = pointOf(arrow.to);
      const gp_Vec along(from, to);
      const double length = along.Magnitude();
      if (length < 1e-9) {
        continue;
      }
      if (arrow.reference) {
        occ::handle<Graphic3d_ArrayOfSegments> line = new Graphic3d_ArrayOfSegments(2);
        line->AddVertex(from);
        line->AddVertex(to);
        const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
        group->SetGroupPrimitivesAspect(new Graphic3d_AspectLine3d(sceneColor(edgeColor), Aspect_TOL_DASH, 1.5));
        group->AddPrimitiveArray(line);
      } else {
        addSolidArrow(presentation, from, gp_Dir(along), length, arrowColor);
      }
    }
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  static void addSolidArrow(const occ::handle<Prs3d_Presentation>& presentation, const gp_Pnt& from, const gp_Dir& along,
                            double length, const QColor& color) {
    const double head = kHead * length;
    gp_Trsf shaftPlace;
    shaftPlace.SetTransformation(gp_Ax3(from, along), gp_Ax3());
    gp_Trsf headPlace;
    headPlace.SetTransformation(gp_Ax3(from.Translated(gp_Vec(along) * (length - head)), along), gp_Ax3());
    occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
    fill->SetInteriorStyle(Aspect_IS_SOLID);
    fill->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
    fill->SetInteriorColor(sceneColor(color));
    fill->SetDistinguishOff();
    fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(fill);
    group->AddPrimitiveArray(Prs3d_ToolCylinder::Create(kShaftRadius * length, kShaftRadius * length, length - head,
                                                        kSides, 1, shaftPlace));
    group->AddPrimitiveArray(Prs3d_ToolCylinder::Create(kHeadRadius * length, 0.0, head, kSides, 1, headPlace));
  }

  // The flow's lines: every plain one in one array, the colored ones with a
  // color at each point.
  void addLines(const occ::handle<Prs3d_Presentation>& presentation) const {
    const QColor low = viewColor(ColorRole::SimulationLow, m_dark);
    const QColor mid = viewColor(ColorRole::SimulationMid, m_dark);
    const QColor high = viewColor(ColorRole::SimulationHigh, m_dark);
    int plain = 0;
    int colored = 0;
    for (const simulate::FlowLine& line : m_mesh.scene.lines) {
      if (line.points.size() < 2) {
        continue;
      }
      int& count = line.values.size() == line.points.size() ? colored : plain;
      count += 2 * static_cast<int>(line.points.size() - 1);
    }
    for (const bool withColor : {false, true}) {
      const int count = withColor ? colored : plain;
      if (count == 0) {
        continue;
      }
      occ::handle<Graphic3d_ArrayOfSegments> segments = new Graphic3d_ArrayOfSegments(
          count, 0, withColor ? Graphic3d_ArrayFlags_VertexColor : Graphic3d_ArrayFlags_None);
      for (const simulate::FlowLine& line : m_mesh.scene.lines) {
        const bool valued = line.values.size() == line.points.size();
        if (line.points.size() < 2 || valued != withColor) {
          continue;
        }
        const auto add = [&](std::size_t i) {
          if (withColor) {
            segments->AddVertex(pointOf(line.points[i]),
                                sceneColor(simulate::scaleColor(m_mesh.colorAt(line.values[i]), low, mid, high)));
          } else {
            segments->AddVertex(pointOf(line.points[i]));
          }
        };
        for (std::size_t i = 0; i + 1 < line.points.size(); ++i) {
          add(i);
          add(i + 1);
        }
      }
      const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
      group->SetGroupPrimitivesAspect(new Graphic3d_AspectLine3d(
          sceneColor(viewColor(ColorRole::SimulationMember, m_dark)), Aspect_TOL_SOLID, 1.5));
      group->AddPrimitiveArray(segments);
    }
  }

  simulate::ResultsMesh m_mesh;
  bool m_dark = false;
};

// The arrows' captions, and the marks with theirs.
std::vector<ViewLabel> sceneLabels(const simulate::FlowScene& scene, bool dark) {
  std::vector<ViewLabel> labels;
  for (const simulate::FlowArrow& arrow : scene.arrows) {
    ViewLabel label;
    label.text = arrow.caption;
    label.arrow = true;
    // Beyond the named end, so that the label never lies on its arrow.
    label.at = pointOf(arrow.captionAtTail ? arrow.from : arrow.to);
    label.from = pointOf(arrow.captionAtTail ? arrow.to : arrow.from);
    labels.push_back(label);
  }
  for (const simulate::FlowMark& mark : scene.marks) {
    ViewLabel label;
    label.text = mark.caption;
    label.at = pointOf(mark.at);
    label.mark = mark.kind == simulate::FlowMark::Kind::Ball ? ViewMark::Dot : ViewMark::Ring;
    label.markColor = viewColor(ColorRole::SimulationLoad, dark);
    labels.push_back(label);
  }
  return labels;
}

} // namespace

void OcctViewer::showUnderNoCards(const occ::handle<AIS_InteractiveObject>& object) {
  for (occ::handle<Graphic3d_ClipPlane>& plane : m_flowClips) {
    if (plane.IsNull()) {
      plane = new Graphic3d_ClipPlane();
      plane->SetOn(false); // until the next frame's clipFlowPictures
    }
    object->AddClipPlane(plane);
  }
}

void OcctViewer::clipFlowPictures(bool on) {
  if (m_flowClips[0].IsNull()) {
    return; // no flow was drawn yet
  }
  // The results among them for an airflow's section.
  const bool drawn = !m_flowScene.IsNull() || !m_airflowDots.IsNull() || !m_airflowVortices.IsNull() ||
                     !m_simulationResults.IsNull();
  const QMargins insets = m_overlayInsets;
  const double rows[] = {static_cast<double>(insets.top()), static_cast<double>(height() - insets.bottom())};
  const bool covered[] = {insets.top() > 0, insets.bottom() > 0};
  const bool room = width() > 0 && rows[1] - rows[0] > 1.0;
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  bool changed = false;
  for (std::size_t i = 0; i < m_flowClips.size(); ++i) {
    const occ::handle<Graphic3d_ClipPlane>& plane = m_flowClips[i];
    const bool cuts = on && drawn && room && covered[i];
    if (cuts) {
      // The plane through the eye and the row of the view where the cards
      // begin: three points of it, two on the row's ends and one deeper.
      const double y = 1.0 - 2.0 * rows[i] / height();
      const gp_Pnt left = camera->UnProject(gp_Pnt(-1.0, y, 0.2));
      const gp_Pnt right = camera->UnProject(gp_Pnt(1.0, y, 0.2));
      const gp_Pnt deep = camera->UnProject(gp_Pnt(-1.0, y, 0.8));
      const gp_Vec across = gp_Vec(left, right).Crossed(gp_Vec(left, deep));
      if (!(across.Magnitude() > 0.0)) {
        continue;
      }
      gp_Dir normal(across);
      // What lies on the normal's side is drawn: the free area's middle.
      const gp_Pnt middle = camera->UnProject(gp_Pnt(0.0, 1.0 - (rows[0] + rows[1]) / height(), 0.2));
      if (gp_Vec(left, middle).Dot(gp_Vec(normal)) < 0.0) {
        normal.Reverse();
      }
      const occ::handle<Graphic3d_ClipPlane> wanted = new Graphic3d_ClipPlane(gp_Pln(left, normal));
      if (!wanted->GetEquation().IsEqual(plane->GetEquation())) {
        plane->SetEquation(wanted->GetEquation());
        changed = true;
      }
    }
    if (plane->IsOn() != cuts) {
      plane->SetOn(cuts);
      changed = true;
    }
  }
  if (changed) {
    m_view->Invalidate();
  }
}

void OcctViewer::setFlowScene(const simulate::ResultsMesh& mesh) {
  if (!m_flowScene.IsNull()) {
    m_context->Remove(m_flowScene, false);
    m_flowScene.Nullify();
  }
  if (!mesh.scene.empty()) {
    m_flowScene = new FlowSceneObject(mesh, m_backgroundDark);
    m_context->Display(m_flowScene, 0, -1, false);
    // In the colored bodies' layer: hidden behind them where it lies behind,
    // and seen through the design's own bodies when nothing is colored.
    m_context->SetZLayer(m_flowScene, Graphic3d_ZLayerId_Topmost);
    showUnderNoCards(m_flowScene);
  }
  simulationLabels().setLabels(ViewLabels::Group::Scene, sceneLabels(mesh.scene, m_backgroundDark));
  const QString logged = mesh.scene.log(mesh.study);
  if (logged != m_loggedFlowScene) {
    m_loggedFlowScene = logged;
    qDebug().noquote() << logged;
  }
}

} // namespace mitcad
