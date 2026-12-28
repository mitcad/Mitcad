// SPDX-License-Identifier: MIT
// Live MCP's ui_navigate (mitcad#3226, follow-up of mitcad#3224; docs/mcp.md
// "Navigating with six axes"): six axes, each -1 to 1, given to the 3D
// mouse's navigation as the device's would be
// (SpaceMouseController::navigate), so that a controller's bridge process,
// a script or an agent moves the view as a 3D mouse does, with its speed,
// Navigation mode and rotation lock. The motion goes on, one step per drawn
// frame (view/SpaceMouseView.cpp), only while calls come: zero axes stop it
// at once, and so does a call missing for 100 ms; it ends as a 3D mouse's
// motion ends. The camera resource mitcad://camera names its frames as the
// calling connection's. Nothing here changes the model, the undo history,
// the selection or the hover.
#include "MainWindow.hpp"

#include <cmath>
#include <cstddef>
#include <stdexcept>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QtLogging>

#include <gp_XYZ.hxx>

#include "OcctViewer.hpp"
#include "framework/UserText.hpp"
#include "mcp/EndpointLimits.hpp"
#include "mcp/LogNames.hpp"
#include "platform/SpaceMouseDevice.hpp"
#include "view/SpaceMouseController.hpp"

namespace mitcad {
namespace {

[[noreturn]] void refuse(const QString& reason) {
  qInfo().noquote() << QStringLiteral("MCP refused: %1")
                           .arg(logname::text(mcp::echoed(agentText(reason), mcp::kRefusalLogChars)));
  throw std::runtime_error(reason.toStdString());
}

QJsonArray xyz(const gp_XYZ& v) { return QJsonArray{v.X(), v.Y(), v.Z()}; }

} // namespace

QJsonObject MainWindow::mcpNavigate(const QJsonObject& arguments) {
  if (m_spaceMouse == nullptr) {
    refuse(QStringLiteral("This window has no 3D view to navigate."));
  }
  const QString wrong =
      QStringLiteral("axes must be six numbers from -1 to 1: translation x, y, z and rotation x, y, z.");
  const QJsonArray given = arguments.value(QStringLiteral("axes")).toArray();
  if (given.size() != 6) {
    refuse(wrong);
  }
  SpaceMouseAxes axes{};
  for (std::size_t axis = 0; axis < axes.size(); ++axis) {
    const QJsonValue value = given[static_cast<int>(axis)];
    const double number = value.toDouble();
    if (!value.isDouble() || !std::isfinite(number) || std::abs(number) > 1.0) {
      refuse(wrong);
    }
    axes[axis] = number;
  }
  // The motion's frames are this connection's in the camera resource
  // (MainWindow's rates hook gives the view the connection).
  m_mcpNavigator = m_mcpCaller;
  m_spaceMouse->navigate(axes);
  const bool navigating = m_spaceMouse->navigating();
  const CameraState camera = m_viewer->camera();
  return {{QStringLiteral("navigating"), navigating},
          {QStringLiteral("moving"), navigating && m_spaceMouse->moving()},
          {QStringLiteral("rotation_locked"), m_spaceMouse->rotationLocked()},
          {QStringLiteral("timeout_ms"), SpaceMouseController::kNavigateTimeoutMs},
          {QStringLiteral("revision"), static_cast<qint64>(m_viewer->cameraRevision())},
          {QStringLiteral("camera"),
           QJsonObject{{QStringLiteral("eye"), xyz(camera.eye.XYZ())},
                       {QStringLiteral("target"), xyz(camera.target.XYZ())},
                       {QStringLiteral("up"), xyz(camera.up.XYZ())},
                       {QStringLiteral("height"), camera.height},
                       {QStringLiteral("projection"), camera.perspective ? QStringLiteral("perspective")
                                                                         : QStringLiteral("orthographic")}}}};
}

void MainWindow::mcpEndNavigationFor(const QJsonObject& cameraArguments) {
  if (m_spaceMouse == nullptr || !m_spaceMouse->navigating()) {
    return;
  }
  // A read (no values but the handle) leaves the motion going.
  for (auto it = cameraArguments.constBegin(); it != cameraArguments.constEnd(); ++it) {
    if (it.key() != QStringLiteral("document")) {
      m_spaceMouse->stopNavigating(QStringLiteral("the camera was set"));
      return;
    }
  }
}

} // namespace mitcad
