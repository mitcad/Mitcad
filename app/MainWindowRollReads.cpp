// SPDX-License-Identifier: MIT
// The refresh after a roll of the timeline or an edit, read in the command's
// job (mitcad#5714, mitcad#6624, framework/RollReads.hpp, app/COMMANDS.md "The
// refresh after a roll read in its job"): which sketches the window shows, asked before the
// job; the job's reads; and the refresh that takes them.
#include "MainWindow.hpp"

#include <exception>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QStringList>
#include <QtLogging>

#include "framework/ModelShapes.hpp"
#include "framework/ProfileFaces.hpp"
#include "sketch/SketchSurface.hpp"
#include "web/DocumentContext.hpp"

namespace mitcad {

DocumentSession::RefreshReads MainWindow::rollReads(const QString& command) {
  m_rollRefresh.reset();
  auto roll = std::make_shared<RollRefresh>();
  roll->command = command;
  // The 2D sketches shown now, a command's among them (an edit's begin
  // before its roll-back, beginCommandSketches). Not the one being edited:
  // sketch mode reads it itself, and logs what it built again.
  const QString edited = editingSketchUid();
  for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
    if (!feature.isSketch() || feature.uid == edited || !sketchShown(feature.uid)) {
      continue;
    }
    const bool usedProfiles =
        (feature.visibleSet && feature.visible) || m_commandSketches.used().contains(feature.uid);
    roll->reads.sketches.append({feature.uid, usedProfiles});
    const auto shown = m_shownSketchShapes.constFind(feature.uid);
    if (shown != m_shownSketchShapes.cend()) {
      roll->before.insert(feature.uid, shown.value());
    }
  }
  for (auto face = m_profileFaces.cbegin(); face != m_profileFaces.cend(); ++face) {
    roll->reads.keptFaces.insert(face.key(), face->hash);
  }
  for (auto face = m_profileFacesAside.cbegin(); face != m_profileFacesAside.cend(); ++face) {
    if (!m_profileFaces.contains(face.key())) {
      roll->reads.keptFaces.insert(face.key(), face->hash); // an edit's sketch shown again (mitcad#6402)
    }
  }
  m_rollRefresh = roll;
  DocumentSession::RefreshReads reads;
  reads.besideMeshing = [roll](const Document& document, const QueryAnswer& profiles) {
    const QVector<RollReads::Region> regions = roll->reads.regionsToBuild(profiles.value.toArray());
    std::vector<rust::Box<PreparedProfile>> prepared;
    prepared.reserve(static_cast<std::size_t>(regions.size()));
    for (const RollReads::Region& region : regions) {
      prepared.push_back(document.prepare_profile(region.sketch.toStdString(), region.region.toStdString()));
    }
    const std::vector<TopoDS_Shape> faces = buildProfileFaces(prepared);
    for (qsizetype i = 0; i < regions.size(); ++i) {
      const TopoDS_Shape& face = faces[static_cast<std::size_t>(i)];
      if (!face.IsNull()) {
        roll->reads.faces.insert(regions.at(i).key, {regions.at(i).hash, face});
      }
    }
  };
  reads.afterMeshing = [roll](const Document& document, const QueryAnswer& profiles) {
    const web::DocumentContext model(document);
    roll->reads.read(model, profiles, [&roll](const QString& uid, const QJsonObject& sketch) {
      // On a curved face the window also asks for its curves there
      // (sketchDisplay): its entities are made by the refresh.
      if (mitcad::sketch::SketchSurface::fromJson(sketch.value(QStringLiteral("surface")))) {
        return;
      }
      // From the shapes the window shows it with, so that an entity that
      // stays keeps its shape; the window's own cache is not written.
      SketchShapeCache cache = roll->before.value(uid);
      sketchEntities(sketch, QJsonObject(), &cache);
      roll->shapes.insert(uid, cache);
    });
  };
  return reads;
}

void MainWindow::beginRollRefresh() {
  // Taken once, and only while nothing changed the model since its job.
  const std::shared_ptr<RollRefresh> roll = std::exchange(m_rollRefresh, nullptr);
  m_refreshFrom = roll && m_documentSession->refreshReadsCurrent() ? roll : nullptr;
}

void MainWindow::takeRollSketchAnswers() {
  if (!m_refreshFrom || !m_sketchQueries) {
    return;
  }
  const QHash<QString, QJsonValue>& answers = m_refreshFrom->reads.sketchAnswers;
  for (auto answer = answers.cbegin(); answer != answers.cend(); ++answer) {
    m_sketchQueries->insert(answer.key(), answer.value());
  }
}

void MainWindow::takeRollSketchShapes(const QString& sketch, SketchShapeCache& cache) {
  if (!m_refreshFrom) {
    return;
  }
  const auto made = m_refreshFrom->shapes.constFind(sketch);
  if (made == m_refreshFrom->shapes.cend()) {
    return;
  }
  cache = made.value();
  m_refreshFrom->shapes.erase(made);
  if (cache.last) {
    ++m_refreshFrom->sketchesTaken;
    m_refreshFrom->entitiesTaken += static_cast<qulonglong>(cache.last->size());
  }
}

TopoDS_Shape MainWindow::takeRollFace(const QString& key, const QString& hash) {
  if (!m_refreshFrom || hash.isEmpty()) {
    return TopoDS_Shape();
  }
  const auto made = m_refreshFrom->reads.faces.constFind(key);
  if (made == m_refreshFrom->reads.faces.cend() || made->hash != hash) {
    return TopoDS_Shape();
  }
  ++m_refreshFrom->facesTaken;
  return made->face;
}

void MainWindow::endRollRefresh() {
  const std::shared_ptr<RollRefresh> roll = std::exchange(m_refreshFrom, nullptr);
  if (!roll) {
    return;
  }
  // For UI tests: what the refresh did not read on the window's thread.
  qDebug().noquote() << QStringLiteral("Refresh after %1 took from its job: %2, %3 sketches with %4 entities, "
                                       "%5 profile faces")
                            .arg(roll->command)
                            .arg(roll->snapshotTaken ? QStringLiteral("the snapshot") : QStringLiteral("no snapshot"))
                            .arg(roll->sketchesTaken)
                            .arg(roll->entitiesTaken)
                            .arg(roll->facesTaken);
}

} // namespace mitcad
