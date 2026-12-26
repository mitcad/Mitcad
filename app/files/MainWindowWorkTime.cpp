// SPDX-License-Identifier: MIT
// How long the window's design has been open and worked on (mitcad#6378,
// GitHub mitcad/Mitcad#1894): the times of the open session, shown in
// Design Properties and added to the totals in the design's file by Save.
// What counts as activity is DesignActivity's; the count is WorkTime's.
#include "../MainWindow.hpp"

#include <cmath>
#include <cstdint>

#include <QDateTime>
#include <QtLogging>

#include "../WindowManager.hpp"
#include "../framework/AppSettings.hpp"
#include "DesignActivity.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The clock of the times, in milliseconds: the computer's, so that the time
// it sleeps with a design open is open time. MITCAD_WORK_TIME_SCALE runs it
// faster (a factor from 1 to 10000; UI tests).
qint64 workClock() {
  static const double scale = [] {
    bool ok = false;
    const double value = qEnvironmentVariable("MITCAD_WORK_TIME_SCALE").trimmed().toDouble(&ok);
    return ok && std::isfinite(value) && value >= 1.0 && value <= 10000.0 ? value : 1.0;
  }();
  static const qint64 start = QDateTime::currentMSecsSinceEpoch();
  return static_cast<qint64>(static_cast<double>(QDateTime::currentMSecsSinceEpoch() - start) * scale);
}

} // namespace

void MainWindow::createActivity() {
  const auto isActive = [this] { return m_windowManager == nullptr || m_windowManager->activeWindow() == this; };
  m_activity = new DesignActivity(this, isActive, this);
  // A view change is activity, a frame drawn for a highlight under the
  // mouse is not: the camera that came to rest.
  connect(m_viewer, &OcctViewer::cameraRested, m_activity, [this] {
    m_activity->viewRested(m_viewer->cameraRevision(), m_viewer->cameraCause() == OcctViewer::CameraCause::Resize);
  });
  const auto note = [this] { noteWork(); };
  // A command or a selection in a design that is not the active window's
  // (an agent's) leaves its Active time.
  connect(m_activity, &DesignActivity::worked, this, [isActive, note] {
    if (isActive()) {
      note();
    }
  });
  connect(m_activity, &DesignActivity::input, this, note);
  m_workTime.setIdleAfter(GeneralSettings::load().idleMilliseconds());
  beginWorkTime();
}

void MainWindow::noteWork() {
  const qint64 now = workClock();
  if (m_workTime.isOpen() && m_workTime.isIdle(now)) {
    qDebug().noquote() << QStringLiteral("Work time: %1 active again").arg(logname::design(documentName()));
  }
  m_workTime.activity(now);
}

void MainWindow::beginWorkTime() {
  if (m_noDesign) {
    return; // under the Start page: once the design shows
  }
  m_workTime.begin(workClock(), m_windowManager == nullptr || m_windowManager->activeWindow() == this);
}

void MainWindow::endWorkTime() { m_workTime.end(); }

void MainWindow::pauseWorkTime() { m_workTime.pause(workClock()); }

void MainWindow::countWorkTime(const Document& document) const {
  if (m_inPlaceHolder) {
    return; // the window's document is a linked design's (Edit in Place)
  }
  const qint64 open = m_workTime.openTime(workClock()) / 1000;
  const qint64 active = m_workTime.settledActiveTime() / 1000;
  document.set_session_time(static_cast<std::uint64_t>(open), static_cast<std::uint64_t>(active));
  qDebug().noquote() << QStringLiteral("Work time at Save: open %1 s, active %2 s").arg(open).arg(active);
}

DesignTimes MainWindow::designTimes() const {
  if (m_inPlaceHolder) {
    // Edit in Place shows a linked design: its own tab counts its times.
    return m_inPlaceTab ? m_inPlaceTab->designTimes() : DesignTimes{};
  }
  const qint64 now = workClock();
  return {m_workTime.openTime(now) / 1000, m_workTime.activeTime(now) / 1000};
}

} // namespace mitcad
