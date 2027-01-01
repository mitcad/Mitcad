// SPDX-License-Identifier: MIT
// A flow study's arrows, lines and marked points in the 3D view
// (mitcad#6074, mitcad#6075, mitcad#6076, mitcad#6077; simulate/FlowScene.hpp,
// app/simulate/README.md "Color roles"): arrows in SimulationLoad, a
// reference line dashed in the bodies' edge color, flow lines in
// SimulationMember or, with values, on the results' scale, as wide and opaque
// as the scene says and with arrowheads that are placed for the camera at rest
// (mitcad#8145); the path a chart is read along in SimulationLoad; each in its
// color as it is, not darkened by the lights. The captions, and the marks as dots and
// rings in SimulationLoad, are view/ViewLabels.hpp's. Drawn over the bodies, so
// that an arrow inside an impeller is seen, but not under the see-through
// rows at the top of the view and the cards along its bottom
// (clipFlowPictures); nothing of it is picked. The legend is the results' own
// (SimulationResultsOverlay.cpp).
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <optional>
#include <utility>
#include <vector>

#include <QColor>
#include <QMargins>
#include <QPointF>
#include <QSizeF>
#include <QString>
#include <QStringList>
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
#include <NCollection_Vec4.hxx>
#include <Prs3d_Presentation.hxx>
#include <Prs3d_ToolCylinder.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../OcctViewer.hpp"
#include "../framework/Theme.hpp"
#include "../simulate/SimulationResults.hpp"
#include "BlendInPlace.hpp"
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
// The sides of an arrowhead on a line, and a whole turn.
constexpr int kHeadSides = 12;
constexpr double kTurn = 6.283185307179586;
// A chart's path is wider than the lines around it.
constexpr double kPathWidth = 3.0;

// A vertex' color with its opacity (0 to 1).
NCollection_Vec4<std::uint8_t> vertexColor(const QColor& color, double opacity) {
  const Quantity_Color shown = sceneColor(color);
  const auto part = [](double value) { return static_cast<std::uint8_t>(value * 255.0 + 0.5); };
  return NCollection_Vec4<std::uint8_t>(part(shown.Red()), part(shown.Green()), part(shown.Blue()), part(opacity));
}

// The color of a line's value: on the legend's scale, or the plain one.
class LineColors {
public:
  LineColors(const simulate::ResultsMesh& mesh, bool dark)
      : m_mesh(mesh), m_scale(mesh.scaleColors(dark)), m_plain(viewColor(ColorRole::SimulationMember, dark)) {}

  NCollection_Vec4<std::uint8_t> at(const simulate::FlowLine& line, double value) const {
    const bool valued = line.values.size() == line.points.size();
    return vertexColor(valued ? simulate::scaleColor(m_mesh.colorAt(value), m_scale) : m_plain,
                       m_mesh.scene.look.opacity);
  }

private:
  const simulate::ResultsMesh& m_mesh;
  std::vector<QColor> m_scale;
  QColor m_plain;
};

// The segments in one group, each vertex in its own color.
void addSegments(const occ::handle<Prs3d_Presentation>& presentation,
                 const occ::handle<Graphic3d_ArrayOfSegments>& segments, double width, double opacity) {
  occ::handle<Graphic3d_AspectLine3d> aspect =
      new Graphic3d_AspectLine3d(Quantity_Color(Quantity_NOC_WHITE), Aspect_TOL_SOLID, width);
  if (opacity < 1.0) {
    blendInPlace(aspect);
  }
  const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
  group->SetGroupPrimitivesAspect(aspect);
  group->AddPrimitiveArray(segments);
}

class FlowSceneObject : public AIS_InteractiveObject {
public:
  // `linesAtRest`: the lines are FlowRestObject's.
  FlowSceneObject(const simulate::ResultsMesh& mesh, bool dark, bool linesAtRest)
      : m_mesh(mesh), m_dark(dark), m_linesAtRest(linesAtRest) {}

  const simulate::ResultsMesh& mesh() const { return m_mesh; }
  bool linesAtRest() const { return m_linesAtRest; }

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

  // The flow's lines in one array, each point in its color, and the path a
  // chart is read along over them.
  void addLines(const occ::handle<Prs3d_Presentation>& presentation) const {
    const simulate::FlowScene& scene = m_mesh.scene;
    std::size_t count = 0;
    for (const simulate::FlowLine& line : scene.lines) {
      count += line.points.size() < 2 ? 0 : 2 * (line.points.size() - 1);
    }
    if (count > 0 && !m_linesAtRest) {
      const LineColors colors(m_mesh, m_dark);
      occ::handle<Graphic3d_ArrayOfSegments> segments =
          new Graphic3d_ArrayOfSegments(static_cast<int>(count), 0, Graphic3d_ArrayFlags_VertexColor);
      for (const simulate::FlowLine& line : scene.lines) {
        const auto add = [&](std::size_t i) {
          segments->AddVertex(pointOf(line.points[i]), colors.at(line, i < line.values.size() ? line.values[i] : 0.0));
        };
        for (std::size_t i = 0; i + 1 < line.points.size(); ++i) {
          add(i);
          add(i + 1);
        }
      }
      addSegments(presentation, segments, scene.look.width, scene.look.opacity);
    }
    if (scene.path.size() > 1) {
      const NCollection_Vec4<std::uint8_t> color = vertexColor(viewColor(ColorRole::SimulationLoad, m_dark), 1.0);
      occ::handle<Graphic3d_ArrayOfSegments> segments = new Graphic3d_ArrayOfSegments(
          static_cast<int>(2 * (scene.path.size() - 1)), 0, Graphic3d_ArrayFlags_VertexColor);
      for (std::size_t i = 0; i + 1 < scene.path.size(); ++i) {
        segments->AddVertex(pointOf(scene.path[i]), color);
        segments->AddVertex(pointOf(scene.path[i + 1]), color);
      }
      addSegments(presentation, segments, kPathWidth, 1.0);
    }
  }

  simulate::ResultsMesh m_mesh;
  bool m_dark = false;
  bool m_linesAtRest = false;
};

// What of the lines is made for the camera at rest (placeFlowHeads): the
// arrowheads, of one size in the view, and the lines themselves where the view
// draws each piece beyond its ends.
struct FlowRest {
  struct Head {
    simulate::FlowHead head;
    double length = 0.0; // mm
    double radius = 0.0;
  };
  std::vector<Head> heads;
  std::vector<std::pair<std::size_t, simulate::FlowPiece>> pieces; // with their line
};

class FlowRestObject : public AIS_InteractiveObject {
public:
  FlowRestObject(const occ::handle<FlowSceneObject>& scene, FlowRest rest, bool dark)
      : m_scene(scene), m_rest(std::move(rest)), m_dark(dark) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0) {
      return;
    }
    const simulate::FlowScene& scene = m_scene->mesh().scene;
    const LineColors colors(m_scene->mesh(), m_dark);
    if (!m_rest.pieces.empty()) {
      occ::handle<Graphic3d_ArrayOfSegments> segments = new Graphic3d_ArrayOfSegments(
          static_cast<int>(2 * m_rest.pieces.size()), 0, Graphic3d_ArrayFlags_VertexColor);
      for (const auto& [line, piece] : m_rest.pieces) {
        segments->AddVertex(pointOf(piece.from), colors.at(scene.lines[line], piece.fromValue));
        segments->AddVertex(pointOf(piece.to), colors.at(scene.lines[line], piece.toValue));
      }
      addSegments(presentation, segments, scene.look.width, scene.look.opacity);
    }
    if (m_rest.heads.empty()) {
      return;
    }
    // Closed cones, seen from outside only: each pixel of a see-through one is
    // blended once.
    const int count = static_cast<int>(m_rest.heads.size());
    occ::handle<Graphic3d_ArrayOfTriangles> triangles = new Graphic3d_ArrayOfTriangles(
        count * (kHeadSides + 1), count * 3 * (2 * kHeadSides - 2), Graphic3d_ArrayFlags_VertexColor);
    for (const FlowRest::Head& drawn : m_rest.heads) {
      const NCollection_Vec4<std::uint8_t> color = colors.at(scene.lines[drawn.head.line], drawn.head.value);
      const gp_Dir along(drawn.head.along[0], drawn.head.along[1], drawn.head.along[2]);
      const gp_Ax2 axes(pointOf(drawn.head.at).Translated(gp_Vec(along) * (-0.5 * drawn.length)), along);
      const int tip = triangles->AddVertex(axes.Location().Translated(gp_Vec(along) * drawn.length), color);
      for (int side = 0; side < kHeadSides; ++side) {
        const double angle = kTurn * side / kHeadSides;
        triangles->AddVertex(
            axes.Location().Translated(gp_Vec(axes.XDirection()) * (drawn.radius * std::cos(angle)) +
                                       gp_Vec(axes.YDirection()) * (drawn.radius * std::sin(angle))),
            color);
      }
      const auto rim = [tip](int side) { return tip + 1 + side % kHeadSides; };
      for (int side = 0; side < kHeadSides; ++side) {
        triangles->AddEdges(rim(side), rim(side + 1), tip);
      }
      for (int side = 1; side + 1 < kHeadSides; ++side) {
        triangles->AddEdges(rim(0), rim(side + 1), rim(side));
      }
    }
    occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
    fill->SetInteriorStyle(Aspect_IS_SOLID);
    fill->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
    fill->SetInteriorColor(Quantity_Color(Quantity_NOC_WHITE));
    fill->SetDistinguishOff();
    fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_BackCulled);
    if (scene.look.opacity < 1.0) {
      blendInPlace(fill);
    }
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(fill);
    group->AddPrimitiveArray(triangles);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  occ::handle<FlowSceneObject> m_scene;
  FlowRest m_rest;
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
    // Where the view draws each piece of a line beyond its ends, a
    // see-through one would be drawn twice there.
    const simulate::FlowLineLook& look = mesh.scene.look;
    m_flowScene = new FlowSceneObject(mesh, m_backgroundDark, m_wideLineQuads && look.opacity < 1.0 && look.width > 1.0);
    m_context->Display(m_flowScene, 0, -1, false);
    // In the colored bodies' layer: hidden behind them where it lies behind,
    // and seen through the design's own bodies when nothing is colored.
    m_context->SetZLayer(m_flowScene, Graphic3d_ZLayerId_Topmost);
    showUnderNoCards(m_flowScene);
  }
  m_flowRestFor.clear();
  placeFlowHeads();
  simulationLabels().setLabels(ViewLabels::Group::Scene, sceneLabels(mesh.scene, m_backgroundDark));
  const QString logged = mesh.scene.log(mesh.study);
  if (logged != m_loggedFlowScene) {
    m_loggedFlowScene = logged;
    qDebug().noquote() << logged;
  }
}

void OcctViewer::placeFlowHeads() {
  const occ::handle<FlowSceneObject> scene = occ::handle<FlowSceneObject>::DownCast(m_flowScene);
  const bool heads = !scene.IsNull() && scene->mesh().scene.look.arrows && !scene->mesh().scene.lines.empty();
  const bool pieces = !scene.IsNull() && scene->linesAtRest();
  QString made; // the camera and the view's size they are made for
  if (heads || pieces) {
    const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
    const gp_Pnt eye = camera->Eye();
    const gp_Dir direction = camera->Direction();
    const gp_Dir up = camera->Up();
    QStringList numbers;
    for (const double number : {eye.X(), eye.Y(), eye.Z(), direction.X(), direction.Y(), direction.Z(), up.X(), up.Y(),
                                up.Z(), camera->Scale(), camera->FOVy(), static_cast<double>(width()),
                                static_cast<double>(height())}) {
      numbers << QString::number(number, 'g', 9);
    }
    made = numbers.join(QLatin1Char(' ')) + (camera->IsOrthographic() ? QString() : QStringLiteral(" perspective"));
  }
  if (made == m_flowRestFor && m_flowRest.IsNull() == made.isEmpty()) {
    return;
  }
  m_flowRestFor = made;
  const bool shown = !m_flowRest.IsNull();
  if (shown) {
    m_context->Remove(m_flowRest, false);
    m_flowRest.Nullify();
  }
  QString logged = QStringLiteral("Simulation arrowheads: none");
  if (!made.isEmpty() && width() > 0 && height() > 0) {
    const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
    // How far before the eye a point is; without perspective all are as far.
    const auto depth = [&camera](const gp_Pnt& at) {
      return camera->IsOrthographic() ? camera->Distance()
                                      : gp_Vec(camera->Eye(), at).Dot(gp_Vec(camera->Direction()));
    };
    const simulate::FlowSeen seen = [this, &depth](const simulate::FlowPoint3& at) -> std::optional<QPointF> {
      const gp_Pnt point = pointOf(at);
      return depth(point) > 1e-6 ? std::make_optional(toWidgetF(point)) : std::nullopt;
    };
    const std::vector<simulate::FlowLine>& lines = scene->mesh().scene.lines;
    // The lines' width is in the screen's pixels.
    const double lineWidth = scene->mesh().scene.look.width / devicePixelRatioF();
    FlowRest rest;
    if (heads) {
      const simulate::FlowHeadSize shape = simulate::flowHeadSize(lineWidth);
      const double pixel = camera->ViewDimensions().Y() / height(); // mm, as far off as the camera looks
      for (const simulate::FlowHead& head : simulate::flowHeads(lines, seen, QSizeF(size()), shape.spacing)) {
        const double here = pixel * depth(pointOf(head.at)) / camera->Distance();
        rest.heads.push_back({head, shape.length * here, shape.radius * here});
      }
      logged = QStringLiteral("Simulation arrowheads: %1 %2, %3 px apart")
                   .arg(scene->mesh().study)
                   .arg(static_cast<qulonglong>(rest.heads.size()))
                   .arg(std::lround(shape.spacing));
    }
    if (pieces) {
      for (std::size_t line = 0; line < lines.size(); ++line) {
        for (const simulate::FlowPiece& piece : simulate::flowPieces(lines[line], seen, lineWidth)) {
          rest.pieces.emplace_back(line, piece);
        }
      }
    }
    m_flowRest = new FlowRestObject(scene, std::move(rest), m_backgroundDark);
    m_flowRest->SetZLayer(Graphic3d_ZLayerId_Topmost);
    m_context->Display(m_flowRest, 0, -1, false);
    showUnderNoCards(m_flowRest);
  }
  if (shown || !m_flowRest.IsNull()) {
    sceneChanged();
  }
  if (logged != m_loggedFlowHeads) {
    m_loggedFlowHeads = logged;
    qDebug().noquote() << logged;
  }
}

} // namespace mitcad
