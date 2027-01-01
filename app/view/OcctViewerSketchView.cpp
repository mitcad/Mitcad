// SPDX-License-Identifier: MIT
// The 3D view as the view a 2D sketch is edited in (mitcad#5845,
// sketch/SketchView.hpp): the members of the sketch view the view has no
// other use for. Its signals are relayed to the sketch view's, the sketch
// overlay is one of its paint layers (ViewPaintLayer.hpp), and the ray at a
// continuous position is the camera's UnProject, the inverse of toWidgetF.
#include <memory>
#include <utility>

#include <QPointer>
#include <QString>

#include <Graphic3d_Camera.hxx>

#include "../OcctViewer.hpp"
#include "ViewPaintLayer.hpp"
#include "ViewReveal.hpp"

namespace mitcad {
namespace {

// The sketch overlay's layer: one of the view's paint layers, which its
// owner owns.
class ViewSketchLayer final : public SketchViewLayer {
public:
  explicit ViewSketchLayer(ViewPaintLayer* layer) : m_layer(layer) {}
  void setShown(bool shown) override {
    if (m_layer != nullptr) {
      m_layer->setShown(shown);
    }
  }
  bool isShown() const override { return m_layer != nullptr && m_layer->isShown(); }
  void update() override {
    if (m_layer != nullptr) {
      m_layer->update();
    }
  }

private:
  QPointer<ViewPaintLayer> m_layer;
};

} // namespace

SketchViewSignals& OcctViewer::viewSignals() {
  if (m_sketchViewSignals == nullptr) {
    m_sketchViewSignals = new SketchViewSignals(this);
    SketchViewSignals* relay = m_sketchViewSignals;
    connect(this, &OcctViewer::viewChanged, relay, &SketchViewSignals::viewChanged);
    connect(this, &OcctViewer::coveredChanged, relay, &SketchViewSignals::coveredChanged);
    connect(this, &OcctViewer::overlayInsetsChanged, relay, &SketchViewSignals::overlayInsetsChanged);
    connect(this, &OcctViewer::hovered, relay, &SketchViewSignals::hovered);
    connect(this, &OcctViewer::cameraRested, relay, &SketchViewSignals::cameraRested);
    connect(this, &OcctViewer::navigationFinished, relay, &SketchViewSignals::navigationFinished);
    connect(this, &OcctViewer::themeChanged, relay, &SketchViewSignals::themeChanged);
    connect(this, &OcctViewer::backgroundToneChanged, relay, &SketchViewSignals::backgroundToneChanged);
    connect(this, &OcctViewer::bodiesChanged, relay, &SketchViewSignals::bodiesChanged);
    connect(this, &OcctViewer::shiftChanged, relay, &SketchViewSignals::shiftChanged);
    connect(this, &QOpenGLWidget::frameSwapped, relay, &SketchViewSignals::framePresented);
  }
  return *m_sketchViewSignals;
}

std::unique_ptr<SketchViewLayer> OcctViewer::addSketchLayer(const QString& name, std::function<void(QPainter&)> paint,
                                                            QObject* owner) {
  return std::make_unique<ViewSketchLayer>(addPaintLayer(name, std::move(paint), owner));
}

std::optional<std::pair<gp_Pnt, gp_XYZ>> OcctViewer::sketchRayF(const QPointF& position) const {
  if (m_view.IsNull() || width() <= 0 || height() <= 0) {
    return std::nullopt;
  }
  // Point placement uses OCCT's integer device-pixel convention
  // (pointerRay); layout and hit distances invert toWidgetF's continuous
  // projection, including half-pixel editor centres and odd-sized viewports.
  const double x = 2.0 * position.x() / width() - 1.0;
  const double y = 1.0 - 2.0 * position.y() / height();
  const occ::handle<Graphic3d_Camera>& camera = viewCamera();
  const gp_Pnt origin = camera->UnProject(gp_Pnt(x, y, -1.0));
  const gp_XYZ direction = camera->UnProject(gp_Pnt(x, y, 1.0)).XYZ() - origin.XYZ();
  return std::make_pair(origin, direction);
}

QString OcctViewer::sketchCameraKey() const {
  if (m_view.IsNull()) {
    return QString();
  }
  const occ::handle<Graphic3d_Camera>& camera = viewCamera();
  const gp_Pnt eye = camera->Eye();
  const gp_Pnt center = camera->Center();
  const gp_Dir up = camera->Up();
  // The field of view and the aspect too: a lens change or a resized view
  // moves what is drawn as a camera move does (mitcad#6625).
  return QStringLiteral("%1 %2 %3 %4 %5 %6 %7 %8 %9 %10 %11 %12 %13")
      .arg(eye.X(), 0, 'g', 12)
      .arg(eye.Y(), 0, 'g', 12)
      .arg(eye.Z(), 0, 'g', 12)
      .arg(center.X(), 0, 'g', 12)
      .arg(center.Y(), 0, 'g', 12)
      .arg(center.Z(), 0, 'g', 12)
      .arg(up.X(), 0, 'g', 9)
      .arg(up.Y(), 0, 'g', 9)
      .arg(up.Z(), 0, 'g', 9)
      .arg(camera->Scale(), 0, 'g', 12)
      .arg(camera->IsOrthographic() ? 0 : 1)
      .arg(camera->FOVy(), 0, 'g', 12)
      .arg(camera->Aspect(), 0, 'g', 12);
}

void OcctViewer::lookAtSketch() { lookAtSketchPlane(false); }

QString OcctViewer::revealSketchPoints(const std::vector<gp_Pnt>& points, bool fit) {
  return revealInView(*this, points, fit);
}

} // namespace mitcad
