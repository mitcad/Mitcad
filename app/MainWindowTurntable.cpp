// SPDX-License-Identifier: MIT
// Export Turntable's exploded views and motion studies in the window
// (mitcad#3840, GitHub mitcad/Mitcad#1265; app/COMMANDS.md "Export
// Turntable: an exploded view or a motion study"): the views and studies its
// dialog offers, and the shown bodies posed at each frame's time before the
// frame is snapshotted or rendered (view/TurntableExport.cpp):
//   - an exploded view at a time: the `explode_view` query's placements and
//     trail lines, as the Explode panel's playback shows a moment
//     (MainWindow::showExplodeAt);
//   - a motion study at a step: the model's `play_study` preview from the
//     frame before, as the Motion Study panel's playback makes its frames.
// Each pose is a PlaybackPose of the view; nothing of the design changes.
// At the end the design is shown as it was: its own placements and the
// exploded view shown before, the study's preview cleared.
#include "MainWindow.hpp"

#include <exception>
#include <memory>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

#include "framework/Json.hpp"
#include "framework/ModelMessages.hpp"
#include "framework/ModelShapes.hpp"
#include "mcp/LogNames.hpp"
#include "view/TurntableAnimation.hpp"
#include "view/ViewController.hpp"

namespace mitcad {

void MainWindow::connectTurntableContent() {
  if (m_viewController == nullptr) {
    return;
  }
  // Whether a study's frame left the model's preview to clear at the end.
  auto previewed = std::make_shared<bool>(false);
  TurntableContentHost content;
  content.explodeViews = [this] {
    std::vector<TurntableContentItem> items;
    for (const QJsonValue& value : m_snapshot.explodeViews) {
      const QJsonObject view = value.toObject();
      TurntableContentItem item{view.value(QStringLiteral("name")).toString(),
                                view.value(QStringLiteral("seconds")).toDouble(), {}};
      // Its steps run one after another: each ends at the sum of its
      // seconds and the earlier ones' (mitcad#4581, Follow the parts fits
      // the bodies there).
      double end = 0.0;
      for (const QJsonValue& step : view.value(QStringLiteral("steps")).toArray()) {
        end += step.toObject().value(QStringLiteral("seconds")).toDouble(1.0);
        item.marks.push_back(end);
      }
      items.push_back(std::move(item));
    }
    return items;
  };
  content.studies = [this] {
    std::vector<TurntableContentItem> items;
    for (const QJsonValue& value : m_snapshot.motionStudies) {
      const QJsonObject study = value.toObject();
      items.push_back(
          {study.value(QStringLiteral("name")).toString(), study.value(QStringLiteral("steps")).toDouble(), {}});
    }
    return items;
  };
  content.shownExplode = [this] { return m_explodeShown; };
  content.pose = [this, previewed](TurntableAnimate animate, const QString& name, double time, double previous,
                                   QString* error) {
    if (animate == TurntableAnimate::Study) {
      *previewed = true;
      return poseTurntableStudy(name, time, previous, error);
    }
    return poseTurntableExplode(name, time, error);
  };
  content.restore = [this, previewed] {
    if (*previewed && !modelBusy()) {
      clearModelPreview();
    }
    *previewed = false;
    if (m_mode != Mode::Idle || m_session) {
      return; // a command's refresh shows the design
    }
    // As a playback's last frame leaves it: the design's placements and
    // the exploded view shown, with the nested copies (mitcad#3758).
    std::vector<BodyDisplay> bodies = modelBodies();
    explodeBodies(bodies);
    appendShownNestCopies(bodies);
    m_viewer->setBodies(bodies, OcctViewer::BodiesUpdate::PlaybackPose);
    qDebug().noquote() << QStringLiteral("Turntable pose: the design shown as it was");
  };
  m_viewController->turntableContent = std::move(content);
}

bool MainWindow::poseTurntableExplode(const QString& name, double time, QString* error) {
  if (m_mode != Mode::Idle || m_session) {
    *error = tr("close the open command first.");
    return false;
  }
  QJsonObject explode;
  try {
    explode = queryObject({{QStringLiteral("query"), QStringLiteral("explode_view")},
                           {QStringLiteral("name"), name},
                           {QStringLiteral("time"), time},
                           {QStringLiteral("placements"), true}});
  } catch (const std::exception& failure) {
    *error = modelMessage(failure.what());
    return false;
  }
  std::vector<BodyDisplay> bodies = modelBodies();
  std::vector<float> lines;
  const int moved = placeExploded(explode, bodies, lines);
  appendShownNestCopies(bodies);
  m_viewer->setExplodeTrails(lines);
  m_viewer->setBodies(bodies, OcctViewer::BodiesUpdate::PlaybackPose);
  // For UI tests: how far each step has gone at the frame's time.
  QStringList fractions;
  for (const QJsonValue& value : explode.value(QStringLiteral("steps")).toArray()) {
    fractions << QString::number(value.toObject().value(QStringLiteral("fraction")).toDouble(), 'f', 2);
  }
  qDebug().noquote() << QStringLiteral("Turntable pose: explode %1 at %2 s: step fractions %3, %4 bodies moved")
                            .arg(name, QString::number(time, 'f', 2), fractions.join(QStringLiteral(" ")))
                            .arg(moved);
  return true;
}

bool MainWindow::poseTurntableStudy(const QString& name, double step, double previous, QString* error) {
  if (m_mode != Mode::Idle || m_session) {
    *error = tr("close the open command first.");
    return false;
  }
  QJsonObject report;
  try {
    report = modelPreview(compactJson({{QStringLiteral("cmd"), QStringLiteral("play_study")},
                                       {QStringLiteral("study"), name},
                                       {QStringLiteral("step"), step},
                                       {QStringLiteral("from"), previous}}),
                          tr("Export Turntable"));
  } catch (const std::exception& failure) {
    *error = modelMessage(failure.what());
    return false;
  }
  // The study's placements over the design as it is, with the nested
  // copies on their sheets (mitcad#3758).
  std::vector<BodyDisplay> base = modelBodies();
  appendShownNestCopies(base);
  showPreviewPlacements(report, OcctViewer::BodyPoses(std::move(base)), OcctViewer::BodiesUpdate::PlaybackPose);
  // For UI tests: the keyed joints' values at the step (mm or radians).
  QStringList values;
  const QJsonObject joints = report.value(QStringLiteral("values")).toObject();
  for (auto joint = joints.begin(); joint != joints.end(); ++joint) {
    const QJsonObject motions = joint.value().toObject();
    for (auto motion = motions.begin(); motion != motions.end(); ++motion) {
      values << QStringLiteral("%1 %2 %3").arg(joint.key(), motion.key(),
                                               QString::number(motion.value().toDouble(), 'f', 4));
    }
  }
  const QJsonObject contact = report.value(QStringLiteral("contact")).toObject();
  qDebug().noquote() << QStringLiteral("Turntable pose: study %1 at step %2 from %3: %4%5")
                            .arg(name, QString::number(step, 'f', 2), QString::number(previous, 'f', 2),
                                 values.join(QStringLiteral(", ")),
                                 contact.isEmpty() ? QString()
                                                   : QStringLiteral(", stopped by a contact: %1")
                                                         .arg(logname::text(contact.value(QStringLiteral("message")).toString())));
  return true;
}

} // namespace mitcad
