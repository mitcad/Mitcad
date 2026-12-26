// SPDX-License-Identifier: MIT
// Motion studies and contact sets in the window (mitcad#454; reference/assemblies.md,
// "Motion studies and contact sets"):
//   - Motion Study (ASSEMBLE): the panel of a study (motion/
//     MotionStudyDialog), which plays it through the model's previews;
//     the browser's Motion Studies folder opens it too.
//   - Contact Set: the command's panel (commands/JointCommands.cpp) on a
//     set the browser's Contact Sets folder edits.
//   - Where a contact stops a motion (Drive Joint, Animate Joint, a drag,
//     a playback) the status bar says so; MainWindowJoints.cpp logs it.
#include "MainWindow.hpp"

#include <exception>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QtLogging>

#include "framework/CommandRegistry.hpp"
#include "framework/DesignWindows.hpp"
#include "framework/Json.hpp"
#include "framework/ModelShapes.hpp"
#include "motion/MotionStudyDialog.hpp"

namespace mitcad {

QString MainWindow::contactText(const QJsonObject& contact) {
  QStringList bodies;
  for (const QJsonValue& value : contact.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject body = value.toObject();
    bodies << QStringLiteral("%1 (%2)").arg(body.value(QStringLiteral("name")).toString(),
                                            body.value(QStringLiteral("occurrence")).toString());
  }
  return tr("%1 in %2").arg(bodies.join(tr(" and ")), contact.value(QStringLiteral("set")).toString());
}

void MainWindow::showPreviewPlacements(const QJsonObject& report, const std::vector<BodyDisplay>& shown,
                                       OcctViewer::BodiesUpdate update) {
  QHash<QString, QJsonArray> placed;
  for (const QJsonValue& value : report.value(QStringLiteral("placements")).toArray()) {
    placed.insert(value.toObject().value(QStringLiteral("path")).toString(),
                  value.toObject().value(QStringLiteral("transform")).toArray());
  }
  std::vector<BodyDisplay> bodies = shown;
  // The nested copies among them stay on their sheets (mitcad#3758): their
  // placement is the nest's, not their source's occurrence's.
  for (BodyDisplay& body : bodies) {
    if (!body.nestCopy.empty()) {
      continue;
    }
    const auto moved = placed.constFind(QString::fromStdString(body.occurrence));
    if (moved != placed.cend()) {
      body.placement = isIdentity(moved.value()) ? TopLoc_Location() : TopLoc_Location(trsfOf(moved.value()));
    }
  }
  logPoseNestCopies(bodies, update == OcctViewer::BodiesUpdate::PlaybackPose ? QStringLiteral("a playback frame")
                                                                              : QStringLiteral("a drag"));
  m_viewer->setBodies(bodies, update);
}

void MainWindow::openMotionStudy(const QString& name) {
  if (m_mode != Mode::Idle || m_session) {
    showStatus(tr("Close the command to open a motion study."), NoticeLevel::Error);
    return;
  }
  // Its playback shows previews too (mitcad#1790).
  stopAnimation(QStringLiteral("a motion study opened"));
  if (m_motionStudy) {
    auto* open = static_cast<MotionStudyDialog*>(m_motionStudy.data());
    if (!name.isEmpty() && name != open->study()) {
      open->showStudy(name);
    }
    open->raise();
    open->activateWindow();
    return;
  }
  m_motionBodies = m_viewer->shownBodies();
  MotionStudyHost host;
  host.model = this;
  host.run = [this](const QJsonObject& command, QJsonObject* result) { return runModelCommand(command, result); };
  host.preview = [this](const QJsonObject& request) {
    const QJsonObject report = modelPreview(compactJson(request), tr("Motion Study"));
    // A frame of the playback: View › Turntable turns on (mitcad#3568).
    showPreviewPlacements(report, m_motionBodies, OcctViewer::BodiesUpdate::PlaybackPose);
    return report;
  };
  host.endPreview = [this] {
    if (!modelBusy()) {
      clearModelPreview();
      if (m_mode == Mode::Idle) {
        // The design as it is: the pose it had, back after the playback,
        // with the nested copies (mitcad#3758).
        m_viewer->setBodies(poseBackBodies(), OcctViewer::BodiesUpdate::PlaybackPose);
      }
    }
  };
  // A job in the background gives way to a frame, as to a command
  // (mitcad#1121): a slider move is not refused while it computes
  // (mitcad#3728).
  host.ready = [this] {
    return m_mode == Mode::Idle && !m_session && modelReadableNow();
  };
  host.status = [this](const QString& message, bool error) {
    showStatus(message, error ? NoticeLevel::Error : NoticeLevel::Information);
  };
  host.refusal = [this] { return lastError(); };
  auto* dialog = new MotionStudyDialog(std::move(host), name, this);
  m_motionStudy = dialog;
  markDesignWindow(dialog, QStringLiteral("motion study"));
  // The design changed while it was open (a key, Keep): the bodies shown
  // as they are now are the next frames' base.
  connect(m_documentSession, &DocumentSession::busyChanged, dialog, [this](bool busy) {
    if (!busy && m_motionStudy && m_mode == Mode::Idle) {
      // With the nested copies as the design has them now (mitcad#3758).
      std::vector<BodyDisplay> bodies = modelBodies();
      appendNestCopies(bodies);
      m_motionBodies = std::move(bodies);
    }
  });
  dialog->show();
}

void MainWindow::editContactSet(const QString& name) {
  if (m_mode != Mode::Idle) {
    return;
  }
  const QJsonObject set = m_snapshot.contactSet(name);
  const CommandDef* def = m_registry->find(QStringLiteral("assemble.contact_set"));
  if (set.isEmpty() || def == nullptr) {
    return;
  }
  startFeatureCommand(*def, QString(), set);
}

} // namespace mitcad
