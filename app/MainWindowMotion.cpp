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

void MainWindow::showPreviewPlacements(const QJsonObject& report, const OcctViewer::BodyPoses& shown,
                                       OcctViewer::BodiesUpdate update) {
  // Each occurrence's bodies where the report has it. The nested copies
  // among them stay on their sheets (mitcad#3758): their placement is the
  // nest's, not their source's occurrence's.
  OcctViewer::BodyPoses::Moved places;
  for (const QJsonValue& value : report.value(QStringLiteral("placements")).toArray()) {
    const QJsonObject placed = value.toObject();
    const QJsonArray rows = placed.value(QStringLiteral("transform")).toArray();
    const TopLoc_Location placement = isIdentity(rows) ? TopLoc_Location() : TopLoc_Location(trsfOf(rows));
    for (const std::size_t index : shown.at(placed.value(QStringLiteral("path")).toString().toStdString())) {
      places.insert_or_assign(index, placement);
    }
  }
  const bool playback = update == OcctViewer::BodiesUpdate::PlaybackPose;
  logPoseNestCopies(shown.bodies(), playback ? QStringLiteral("a playback frame") : QStringLiteral("a drag"));
  m_viewer->poseBodies(shown, places, update);
}

void MainWindow::showMotionPose(const QJsonArray& placements) {
  if (placements.isEmpty() && m_motionPose.isEmpty()) {
    return;
  }
  if (m_motionPose.isEmpty()) {
    m_motionPoseBase = m_viewer->shownBodies();
  }
  m_motionPose.clear();
  for (const QJsonValue& value : placements) {
    const QJsonObject placed = value.toObject();
    const QJsonArray transform = placed.value(QStringLiteral("transform")).toArray();
    m_motionPose.insert(placed.value(QStringLiteral("path")).toString(),
                        isIdentity(transform) ? gp_Trsf() : trsfOf(transform));
  }
  std::vector<BodyDisplay> bodies = m_motionPoseBase;
  placeAtPose(bodies);
  logPoseNestCopies(bodies, m_motionPose.isEmpty() ? QStringLiteral("the pose back")
                                                   : QStringLiteral("a playback frame"));
  m_viewer->setBodies(bodies, OcctViewer::BodiesUpdate::PlaybackPose);
  if (m_motionPose.isEmpty()) {
    m_motionPoseBase.clear();
    qDebug().noquote() << QStringLiteral("Motion position: the design as it is");
  } else {
    qDebug().noquote() << QStringLiteral("Motion position: %1 occurrence(s) moved").arg(m_motionPose.size());
  }
}

void MainWindow::placeAtPose(std::vector<BodyDisplay>& bodies) const {
  for (BodyDisplay& body : bodies) {
    // A nested copy stays on its sheet (mitcad#3758).
    if (!body.nestCopy.empty()) {
      continue;
    }
    if (const auto posed = m_motionPose.constFind(QString::fromStdString(body.occurrence));
        posed != m_motionPose.cend()) {
      body.placement = posed.value().Form() == gp_Identity ? TopLoc_Location() : TopLoc_Location(posed.value());
    }
  }
}

void MainWindow::openMotionStudy(const QString& name) {
  if (m_mode != Mode::Idle || m_session) {
    showStatus(tr("Close the command to open a motion study."), NoticeLevel::Error);
    return;
  }
  // Its playback shows previews too (mitcad#1790).
  stopAnimation(QStringLiteral("a motion study opened"));
  closeFolding(QStringLiteral("a motion study opened")); // mitcad#6759
  if (m_motionStudy) {
    auto* open = static_cast<MotionStudyDialog*>(m_motionStudy.data());
    if (!name.isEmpty() && name != open->study()) {
      open->showStudy(name);
    }
    open->raise();
    open->activateWindow();
    return;
  }
  m_motionBodies = OcctViewer::BodyPoses(m_viewer->shownBodies());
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
      m_motionBodies = OcctViewer::BodyPoses(std::move(bodies));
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
