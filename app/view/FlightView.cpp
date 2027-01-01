// SPDX-License-Identifier: MIT
// A test flight and a flight mode in the 3D view (mitcad#6077, app/COMMANDS.md
// "The Simulate workspace: Aircraft"). The aircraft stays where the
// design has it (of one modeled by half the other half is drawn too, its
// bodies' mirror images); what moves is the ground under it (a grid, the
// horizon and the aircraft's shadow on the view's own background, in the
// layout grid's layer behind the bodies) and the camera. A test flight gives its camera
// for every picture and takes the arrows, A, D, W, S, Space and Escape
// while the view has the keyboard; a flight mode keeps the user's camera,
// which stands still beside the steady flight, so the aircraft is seen to
// swing and the view can be orbited meanwhile. The places are computed in
// simulate/FlightMath.cpp.
#include "../OcctViewer.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <string>
#include <utility>

#include <QColor>
#include <QKeyEvent>
#include <QString>
#include <QtLogging>

#include <AIS_DisplayMode.hxx>
#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <AIS_Shape.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_Camera.hxx>
#include <Graphic3d_Group.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "../simulate/FlightMath.hpp"

namespace mitcad {
namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kPerMeter = 1000.0; // mm

// The ground's three grids: each ten times as wide as the one before and
// drawn this many of its cells to every side of the aircraft, so that lines
// are near under the aircraft and reach far without being many.
constexpr double kGridCells[] = {30.0, 30.0, 10.0};
constexpr double kGridSteps[] = {1.0, 10.0, 100.0};
// The horizon's distance in the smallest cells, the widest grid's edge.
constexpr double kHorizonCells = 1000.0;
constexpr int kHorizonSides = 96;
constexpr int kShadowSides = 32;

// 1, 2 or 5 times a power of ten, not below `value`.
double roundStep(double value) {
  if (!(value > 0.0) || !std::isfinite(value)) {
    return 1.0;
  }
  const double power = std::pow(10.0, std::floor(std::log10(value)));
  for (const double step : {1.0, 2.0, 5.0}) {
    if (step * power >= value * (1.0 - 1e-9)) {
      return step * power;
    }
  }
  return 10.0 * power;
}

// Lines, or the shadow's disc, around the origin of the ground's axes in mm.
class FlightGroundObject : public AIS_InteractiveObject {
public:
  enum class Kind { Grid, Horizon, Shadow };
  // `size`: a grid's cell, the horizon's distance, the shadow's radius.
  FlightGroundObject(Kind kind, double size, double cells, const Quantity_Color& color, double width)
      : m_kind(kind), m_size(size), m_cells(cells), m_color(color), m_width(width) {
    SetInfiniteState(true); // Fit and the depth range look at the design
  }

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    presentation->SetInfiniteState(true);
    if (mode != 0) {
      return;
    }
    if (m_kind == Kind::Shadow) {
      occ::handle<Graphic3d_ArrayOfTriangles> disc = new Graphic3d_ArrayOfTriangles(3 * kShadowSides);
      for (int i = 0; i < kShadowSides; ++i) {
        disc->AddVertex(gp_Pnt(0.0, 0.0, 0.0));
        disc->AddVertex(around(i, kShadowSides));
        disc->AddVertex(around(i + 1, kShadowSides));
      }
      occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
      fill->SetInteriorStyle(Aspect_IS_SOLID);
      fill->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
      // Opaque: what is see-through is drawn after the bodies, so over them.
      fill->SetInteriorColor(m_color);
      fill->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
      fill->SetDistinguishOff();
      const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
      group->SetGroupPrimitivesAspect(fill);
      group->AddPrimitiveArray(disc);
      return;
    }
    const int cells = static_cast<int>(std::lround(m_cells));
    const int lines = m_kind == Kind::Grid ? 2 * (2 * cells + 1) : kHorizonSides;
    occ::handle<Graphic3d_ArrayOfSegments> segments = new Graphic3d_ArrayOfSegments(2 * lines);
    if (m_kind == Kind::Grid) {
      const double end = cells * m_size;
      for (int i = -cells; i <= cells; ++i) {
        const double at = i * m_size;
        segments->AddVertex(gp_Pnt(at, -end, 0.0));
        segments->AddVertex(gp_Pnt(at, end, 0.0));
        segments->AddVertex(gp_Pnt(-end, at, 0.0));
        segments->AddVertex(gp_Pnt(end, at, 0.0));
      }
    } else {
      for (int i = 0; i < kHorizonSides; ++i) {
        segments->AddVertex(around(i, kHorizonSides));
        segments->AddVertex(around(i + 1, kHorizonSides));
      }
    }
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(new Graphic3d_AspectLine3d(m_color, Aspect_TOL_SOLID, m_width));
    group->AddPrimitiveArray(segments);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  gp_Pnt around(int index, int sides) const {
    const double turn = 2.0 * kPi * index / sides;
    return gp_Pnt(m_size * std::cos(turn), m_size * std::sin(turn), 0.0);
  }

  Kind m_kind;
  double m_size;
  double m_cells;
  Quantity_Color m_color;
  double m_width;
};

gp_Pnt pointOf(const simulate::Vector3& at) { return gp_Pnt(at[0], at[1], at[2]); }
gp_Dir directionOf(const simulate::Vector3& way) { return gp_Dir(way[0], way[1], way[2]); }

simulate::Vector3 vectorOf(const gp_Pnt& at) { return {at.X(), at.Y(), at.Z()}; }
simulate::Vector3 vectorOf(const gp_Dir& way) { return {way.X(), way.Y(), way.Z()}; }

// The ground's axes with the origin at `at` (m on the ground).
gp_Trsf placeOn(const simulate::GroundPlace& ground, const simulate::Vector3& at) {
  gp_Trsf place;
  place.SetDisplacement(gp_Ax3(), gp_Ax3(pointOf(ground.point(at)), directionOf(ground.z), directionOf(ground.x)));
  return place;
}

bool isFlightKey(int key) {
  switch (key) {
  case Qt::Key_Up:
  case Qt::Key_Down:
  case Qt::Key_Left:
  case Qt::Key_Right:
  case Qt::Key_A:
  case Qt::Key_D:
  case Qt::Key_W:
  case Qt::Key_S:
  case Qt::Key_Space:
  case Qt::Key_Escape:
    return true;
  default:
    return false;
  }
}

} // namespace

void OcctViewer::showFlowScene(const simulate::ResultsMesh& mesh) {
  setFlowScene(mesh);
  sceneChanged();
}

void OcctViewer::beginFlightView(double span, bool flown, const simulate::MirrorImages& images) {
  endFlightView();
  m_flight.on = true;
  m_flight.flown = flown;
  m_flight.projection = cameraProjection();
  m_flight.cube = cubeWanted();
  beginTurntablePreview();
  m_flight.start = new Graphic3d_Camera(m_view->Camera());
  if (flown) {
    // Distances are judged in perspective; the cube's corner is the panel's.
    setCameraProjection(CameraProjection::Perspective);
    setCubeShown(false);
  }
  updateGrid(true); // the layout grid makes room for the ground's
  m_flight.cell = roundStep(span / kPerMeter);
  const double lightness = m_paper.lightnessF();
  const auto shade = [&](double amount) {
    const double target = lightness < 0.5 ? 1.0 : 0.0;
    const auto towards = [&](double from) { return from + (target - from) * amount; };
    return Quantity_Color(towards(m_paper.redF()), towards(m_paper.greenF()), towards(m_paper.blueF()),
                          Quantity_TOC_sRGB);
  };
  using Kind = FlightGroundObject::Kind;
  const double cell = m_flight.cell * kPerMeter;
  const double shades[] = {0.13, 0.22, 0.32};
  m_flight.objects.clear();
  for (std::size_t i = 0; i < 3; ++i) {
    m_flight.objects.push_back(
        new FlightGroundObject(Kind::Grid, cell * kGridSteps[i], kGridCells[i], shade(shades[i]), 1.0));
  }
  if (flown) {
    m_flight.objects.push_back(new FlightGroundObject(Kind::Horizon, cell * kHorizonCells, 0.0, shade(0.5), 1.5));
  }
  m_flight.objects.push_back(new FlightGroundObject(Kind::Shadow, 0.15 * span, 0.0, shade(0.41), 1.0));
  for (const occ::handle<AIS_InteractiveObject>& object : m_flight.objects) {
    object->SetZLayer(m_gridLayer);
  }
  if (!images.bodies.empty()) {
    m_flight.mirror.SetMirror(gp_Ax2(pointOf(images.point), directionOf(images.across)));
  }
  for (const auto& [body, occurrence] : images.bodies) {
    MirroredBody image;
    image.uid = body.toStdString();
    image.occurrence = occurrence.toStdString();
    m_flight.mirrored.push_back(std::move(image));
  }
  qDebug().noquote() << QStringLiteral("Flight view on: %1, ground cells %2 m")
                            .arg(flown ? QStringLiteral("flown") : QStringLiteral("watched"))
                            .arg(m_flight.cell, 0, 'g', 6);
  sceneChanged();
}

void OcctViewer::clearMirroredBody(MirroredBody& image) {
  for (occ::handle<AIS_Shape>& object : image.objects) {
    if (!object.IsNull()) {
      m_context->Remove(object, false);
      object.Nullify();
    }
  }
  image.source.Nullify();
}

void OcctViewer::showMirroredBodies() {
  int shown = 0;
  for (MirroredBody& image : m_flight.mirrored) {
    // The body at the study's place, or at its first one when it has none.
    auto found = m_bodies.find(image.occurrence.empty() ? image.uid : image.uid + "@" + image.occurrence);
    if (found == m_bodies.end() && image.occurrence.empty()) {
      found = m_bodies.lower_bound(image.uid + "@");
    }
    if (found == m_bodies.end() || found->second.uid != image.uid || found->second.object.IsNull() ||
        found->second.style != BodyDisplay::Style::Normal) {
      clearMirroredBody(image);
      continue;
    }
    const BodyEntry& body = found->second;
    ++shown;
    if (image.source == body.object && image.placement.IsEqual(body.placement)) {
      continue;
    }
    clearMirroredBody(image);
    image.source = body.object;
    image.placement = body.placement;
    // In the body's own look, where its shape is; then placed and mirrored.
    BodyEntry copy = body;
    copy.instanceLook.clear();
    drawBody(copy, true);
    image.objects = {copy.object, copy.hiddenEdges, copy.visibleEdges};
    gp_Trsf place = m_flight.mirror;
    place.Multiply(body.placement.Transformation());
    const std::array<Graphic3d_ZLayerId, 3> layers{m_renderedMode ? m_renderedBodyLayer : Graphic3d_ZLayerId_Default,
                                                   m_hiddenLayer, m_edgeLayer};
    for (std::size_t i = 0; i < image.objects.size(); ++i) {
      const occ::handle<AIS_Shape>& object = image.objects[i];
      if (object.IsNull()) {
        continue;
      }
      object->SetLocalTransformation(place);
      m_context->SetZLayer(object, layers[i]);
      const bool lines = i > 0 || m_visualStyle == VisualStyle::Wireframe;
      m_context->Display(object, lines ? AIS_WireFrame : AIS_Shaded, -1, false);
    }
  }
  if (shown != m_flight.loggedImages) {
    m_flight.loggedImages = shown;
    qDebug().noquote() << QStringLiteral("Flight view mirror images: %1").arg(shown);
  }
}

void OcctViewer::showFlight(const simulate::GroundPlace& ground, const simulate::FlightPose& pose,
                            const simulate::FlightCamera* camera) {
  if (!m_flight.on) {
    return;
  }
  if (camera != nullptr) {
    noteModelMoves(); // a flight under way, not its first picture
  }
  occ::handle<Graphic3d_Camera> next = new Graphic3d_Camera(m_view->Camera());
  simulate::FlightCamera seen;
  if (camera != nullptr) {
    seen = *camera;
  } else {
    if (!m_flight.shown) {
      m_flight.rest = ground; // the first picture is the steady flight's
    }
    // The user's camera, which stands still over the ground: read again
    // where an orbit, a pan or a zoom moved it since the last picture.
    if (!m_flight.shown || turntablePreviewMoved()) {
      const simulate::GroundPlace& before = m_flight.shown ? m_flight.ground : ground;
      m_flight.camera.eye = before.pointBack(vectorOf(next->Eye()));
      m_flight.camera.target = before.pointBack(vectorOf(next->Center()));
      m_flight.camera.up = before.wayBack(vectorOf(next->Up()));
    }
    seen = m_flight.camera;
  }
  const gp_Pnt eye = pointOf(ground.point(seen.eye));
  const gp_Pnt target = pointOf(ground.point(seen.target));
  if (eye.Distance(target) > 1e-6) {
    next->SetEyeAndCenter(eye, target);
    next->SetUp(directionOf(ground.way(seen.up)));
    next->OrthogonalizeUp();
  }
  // Under the aircraft, each grid moved by whole cells of its own.
  std::size_t index = 0;
  for (; index < 3 && index < m_flight.objects.size(); ++index) {
    const double cell = m_flight.cell * kGridSteps[index];
    const simulate::Vector3 at{std::round(pose.position[0] / cell) * cell, std::round(pose.position[1] / cell) * cell,
                               0.0};
    m_flight.objects[index]->SetLocalTransformation(placeOn(ground, at));
  }
  if (m_flight.flown && index < m_flight.objects.size()) {
    // As high as the eye it is the line where a flat ground ends.
    m_flight.objects[index++]->SetLocalTransformation(placeOn(ground, seen.eye));
  }
  if (index < m_flight.objects.size()) {
    m_flight.objects[index]->SetLocalTransformation(placeOn(ground, {pose.position[0], pose.position[1], 0.0}));
  }
  for (const occ::handle<AIS_InteractiveObject>& object : m_flight.objects) {
    if (!m_context->IsDisplayed(object)) {
      m_context->Display(object, 0, -1, false);
    }
  }
  showMirroredBodies();
  m_flight.ground = ground;
  m_flight.shown = true;
  showTurntablePreviewCamera(next);
}

void OcctViewer::endFlightView() {
  if (!m_flight.on) {
    return;
  }
  m_flight.on = false; // first: the calls below ask flightView()
  for (const occ::handle<AIS_InteractiveObject>& object : m_flight.objects) {
    if (m_context->IsDisplayed(object)) {
      m_context->Remove(object, false);
    }
  }
  m_flight.objects.clear();
  for (MirroredBody& image : m_flight.mirrored) {
    clearMirroredBody(image);
  }
  occ::handle<Graphic3d_Camera> back = m_flight.start;
  if (m_flight.flown) {
    setCameraProjection(m_flight.projection);
    setCubeShown(m_flight.cube);
  } else if (m_flight.shown) {
    // Where the user looked from last, beside the aircraft at rest.
    if (turntablePreviewMoved()) {
      m_flight.camera.eye = m_flight.ground.pointBack(vectorOf(m_view->Camera()->Eye()));
      m_flight.camera.target = m_flight.ground.pointBack(vectorOf(m_view->Camera()->Center()));
      m_flight.camera.up = m_flight.ground.wayBack(vectorOf(m_view->Camera()->Up()));
    }
    back = new Graphic3d_Camera(m_view->Camera());
    back->SetEyeAndCenter(pointOf(m_flight.rest.point(m_flight.camera.eye)),
                          pointOf(m_flight.rest.point(m_flight.camera.target)));
    back->SetUp(directionOf(m_flight.rest.way(m_flight.camera.up)));
    back->OrthogonalizeUp();
  }
  endTurntablePreview(back);
  m_flight = FlightPicture();
  updateGrid(true);
  sceneChanged();
  qDebug().noquote() << QStringLiteral("Flight view off");
}

bool OcctViewer::flightKeyEvent(QEvent* event) {
  if (!m_flight.on || !m_flight.flown) {
    return false;
  }
  switch (event->type()) {
  case QEvent::ShortcutOverride:
  case QEvent::KeyPress: {
    auto* key = static_cast<QKeyEvent*>(event);
    // With Ctrl, Alt or Cmd it is a shortcut, as always.
    if (!isFlightKey(key->key()) || (key->modifiers() & ~(Qt::KeypadModifier | Qt::ShiftModifier)) != Qt::NoModifier) {
      return false;
    }
    key->accept();
    if (event->type() == QEvent::KeyPress && !key->isAutoRepeat()) {
      emit flightKey(key->key(), true);
    }
    return true;
  }
  case QEvent::KeyRelease: {
    auto* key = static_cast<QKeyEvent*>(event);
    if (!isFlightKey(key->key())) {
      return false;
    }
    key->accept();
    if (!key->isAutoRepeat()) {
      emit flightKey(key->key(), false);
    }
    return true;
  }
  case QEvent::FocusOut:
    emit flightKeysLost();
    return false;
  default:
    return false;
  }
}

} // namespace mitcad
