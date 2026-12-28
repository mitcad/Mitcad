// SPDX-License-Identifier: MIT
// View › Turntable's command (mitcad#3249; app/COMMANDS.md "Turntable"):
// a click turns the live 3D view on and on about the design's Z axis
// (OcctViewer::startTurntable, view/LiveTurntableView.cpp), a second click
// stops it at the angle it has reached. The command is a toggle: its
// check (the View menu's and the navigation bar's button, where it is
// pinned by default) follows the view, which also stops by itself on the
// user's navigation, a camera command, a camera moved otherwise, other
// bodies (not a playback's poses, mitcad#3568) and a hidden view. Only the
// camera moves: the design's revision
// is logged as the turn starts and after it stops, for the UI tests.
#include <exception>

#include <QAction>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QVariant>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../mcp/LogNames.hpp"
#include "ViewController.hpp"

namespace mitcad {

void ViewController::toggleTurntable() {
  if (m_viewer.turntableOn()) {
    m_viewer.stopTurntable(QStringLiteral("a second click"));
  } else if (!m_viewer.startTurntable()) {
    m_host.showStatus(tr("The view cannot turn until it is shown."), NoticeLevel::Warning);
  }
  followTurntable();
}

void ViewController::followTurntable() {
  const bool on = m_viewer.turntableOn();
  // The action toggled itself as it was clicked: back to what the view does.
  if (QAction* action = m_checks.value(QStringLiteral("view.turntable"))) {
    action->setChecked(on);
  }
  if (on == m_turntableChecked) {
    return;
  }
  m_turntableChecked = on;
  logTurntableRevision(on);
}

void ViewController::logTurntableRevision(bool start) {
  // Read once no job computes the model, as Export Turntable reads it.
  m_host.whenIdle(this, [this, start] {
    QJsonObject document;
    try {
      document = m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("document")}});
    } catch (const std::exception& error) {
      qWarning().noquote() << QStringLiteral("View turntable: the design was not read: %1")
                                  .arg(logname::text(QString::fromUtf8(error.what())));
      return;
    }
    qInfo().noquote() << QStringLiteral("View turntable: design revision %1, %2, %3")
                             .arg(document.value(QStringLiteral("revision")).toVariant().toString(),
                                  document.value(QStringLiteral("modified")).toBool() ? QStringLiteral("modified")
                                                                                      : QStringLiteral("unmodified"),
                                  start ? QStringLiteral("as the turn starts") : QStringLiteral("after the turn"));
  });
}

} // namespace mitcad
