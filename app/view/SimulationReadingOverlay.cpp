// SPDX-License-Identifier: MIT
// The reading under the pointer over a structural study's results
// (mitcad#8205, app/command-notes/simulate-results-reading.md): while the
// pointer rests or moves over the drawn shape, the nearest node of the
// frontmost element there is marked with a dot, its stress, strain and
// displacement on a card beside it. It picks and keeps nothing: it goes when
// the pointer misses the shape or leaves the view, when the camera moves and
// when other results are shown.
#include <array>
#include <cmath>
#include <cstddef>
#include <functional>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QObject>
#include <QPointF>
#include <QStringList>
#include <QTimer>
#include <QtLogging>

#include <Graphic3d_Camera.hxx>
#include <Graphic3d_ClipPlane.hxx>
#include <Graphic3d_SequenceOfHClipPlane.hxx>
#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

#include "../OcctViewer.hpp"
#include "../framework/Theme.hpp"
#include "../simulate/FlowScene.hpp"
#include "../simulate/ResultsReading.hpp"
#include "../simulate/SimulationResults.hpp"
#include "ViewLabels.hpp"

namespace mitcad {
namespace {

// The camera moved when the marked node lies this far from its place, in
// logical pixels.
constexpr double kMoved = 0.5;

class SimulationReading : public QObject {
public:
  // What of the view it needs beside its signals.
  struct View {
    std::function<std::optional<simulate::ReadingLine>(const QPointF&)> line;
    std::function<bool(const QPointF&)> covered; // by the legend
    std::function<void(std::vector<ViewLabel>)> show;
  };

  SimulationReading(OcctViewer* viewer, View view, OcctViewer::SimulationReader reader)
      : QObject(viewer), m_viewer(viewer), m_view(std::move(view)), m_reader(std::move(reader)) {
    // The moves that came together are read once.
    m_timer.setSingleShot(true);
    m_timer.setInterval(0);
    connect(&m_timer, &QTimer::timeout, this, [this] { read(); });
    connect(viewer, &OcctViewer::pointerMoved, this, [this](const QPointF& position) {
      m_pointer = position;
      if (m_node >= 0 || !m_viewer->simulationResults().elements.empty()) {
        m_timer.start();
      }
    });
    connect(viewer, &OcctViewer::pointerLeft, this, [this] { clear(); });
    connect(viewer, &OcctViewer::viewChanged, this, [this] {
      if (m_node < 0) {
        return;
      }
      const QPointF away = m_viewer->toWidgetF(m_at) - m_place;
      if (std::hypot(away.x(), away.y()) > kMoved) {
        clear();
      }
    });
  }

  // Other results are shown: nothing of those before is read.
  void drop() {
    m_timer.stop();
    m_element.reset();
    m_triangle = -1;
    clear();
  }

private:
  void read() {
    const simulate::ResultsMesh& mesh = m_viewer->simulationResults();
    if (mesh.elements.empty() || m_viewer->isNavigating() || m_view.covered(m_pointer)) {
      clear();
      return;
    }
    const std::optional<simulate::ReadingLine> line = m_view.line(m_pointer);
    const simulate::ResultsHit hit = line ? simulate::frontHit(mesh, *line) : simulate::ResultsHit();
    if (hit.triangle < 0) {
      clear();
      return;
    }
    if (!m_element || !sameElement(mesh, hit.triangle)) {
      m_element = m_reader ? m_reader(mesh, hit.triangle) : nullptr;
      m_triangle = m_element ? hit.triangle : -1;
      m_node = m_node < 0 ? -1 : kOther;
    }
    const int node = m_element ? m_element->nearest(hit.at) : -1;
    if (node < 0) {
      clear();
      return;
    }
    if (node == m_node) {
      return;
    }
    m_node = node;
    const simulate::NodeReading& marked = m_element->nodes[static_cast<std::size_t>(node)];
    m_at = gp_Pnt(marked.at[0], marked.at[1], marked.at[2]);
    m_place = m_viewer->toWidgetF(m_at);
    const QStringList lines = simulate::readingLines(*m_element, node, mesh);
    ViewLabel label;
    label.text = lines.join(QLatin1Char('\n'));
    label.at = m_at;
    label.mark = ViewMark::Dot;
    m_view.show({label});
    qDebug().noquote() << simulate::loggedText(
        QStringLiteral("Simulation reading: %1 %2%3 at %4,%5,%6: %7")
            .arg(mesh.study, mesh.quantity, mesh.unaveraged ? QStringLiteral(" unaveraged") : QString())
            .arg(marked.at[0], 0, 'f', 3)
            .arg(marked.at[1], 0, 'f', 3)
            .arg(marked.at[2], 0, 'f', 3)
            .arg(lines.join(QStringLiteral(", "))));
  }

  bool sameElement(const simulate::ResultsMesh& mesh, int triangle) const {
    return m_triangle >= 0 &&
           mesh.elements[static_cast<std::size_t>(m_triangle)] == mesh.elements[static_cast<std::size_t>(triangle)] &&
           simulate::elementOffset(mesh, m_triangle) == simulate::elementOffset(mesh, triangle);
  }

  void clear() {
    m_timer.stop();
    if (m_node < 0) {
      return;
    }
    m_node = -1;
    m_view.show({});
    qDebug().noquote() << QStringLiteral("Simulation reading: none");
  }

  static constexpr int kOther = 1000; // a node of another element is marked

  OcctViewer* m_viewer;
  View m_view;
  OcctViewer::SimulationReader m_reader;
  QTimer m_timer;
  QPointF m_pointer;
  std::shared_ptr<const simulate::ElementReading> m_element;
  int m_triangle = -1; // one of the element's
  int m_node = -1;     // the marked one of it; -1: nothing is marked
  gp_Pnt m_at;
  QPointF m_place; // and where in the view
};

} // namespace

void OcctViewer::setSimulationReader(SimulationReader reader) {
  delete m_simulationReading;
  SimulationReading::View view;
  view.line = [this](const QPointF& position) { return simulationReadingLine(position); };
  view.covered = [this](const QPointF& position) { return simulationLabels().legend().contains(position); };
  view.show = [this](std::vector<ViewLabel> labels) {
    for (ViewLabel& label : labels) {
      label.markColor = viewColor(ColorRole::Edge, m_backgroundDark);
    }
    simulationLabels().setLabels(ViewLabels::Group::Reading, std::move(labels));
    sceneChanged();
  };
  m_simulationReading = new SimulationReading(this, std::move(view), std::move(reader));
}

void OcctViewer::dropSimulationReading() {
  if (m_simulationReading != nullptr) {
    static_cast<SimulationReading*>(m_simulationReading)->drop();
  }
}

std::optional<simulate::ReadingLine> OcctViewer::simulationReadingLine(const QPointF& position) const {
  if (m_view.IsNull() || width() <= 0 || height() <= 0) {
    return std::nullopt;
  }
  // Two places of the camera's depth under the pointer, as toWidgetF has it.
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const double x = 2.0 * position.x() / width() - 1.0;
  const double y = 1.0 - 2.0 * position.y() / height();
  const gp_XYZ front = camera->UnProject(gp_Pnt(x, y, 0.2)).XYZ();
  gp_XYZ along = camera->UnProject(gp_Pnt(x, y, 0.8)).XYZ() - front;
  if (!(along.Modulus() > 1e-12)) {
    return std::nullopt;
  }
  along.Normalize();
  simulate::ReadingLine line;
  line.from = {front.X(), front.Y(), front.Z()};
  line.along = {along.X(), along.Y(), along.Z()};
  if (!camera->IsOrthographic()) {
    line.least = (camera->Eye().XYZ() - front).Dot(along);
  }
  if (!m_view->ClipPlanes().IsNull()) {
    for (Graphic3d_SequenceOfHClipPlane::Iterator it(m_view->ClipPlanes()); it.More(); it.Next()) {
      if (!it.Value()->IsOn()) {
        continue;
      }
      std::vector<std::array<double, 4>> group;
      for (const Graphic3d_ClipPlane* plane = it.Value().get(); plane != nullptr;
           plane = plane->ChainNextPlane().get()) {
        const auto& equation = plane->GetEquation();
        group.push_back({equation.x(), equation.y(), equation.z(), equation.w()});
      }
      line.cuts.push_back(std::move(group));
    }
  }
  return line;
}

} // namespace mitcad
