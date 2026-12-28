// SPDX-License-Identifier: MIT
// The Browser's setups, operations and toolpath patterns for the design's
// services (mitcad#7223): the row a comparison's line, a dependency or a
// comment names, selected as a click on it selects it.
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QWidget>
#include <QtLogging>

#include "../framework/TestSync.hpp"
#include "BrowserController.hpp"
#include "BrowserPanel.hpp"
#include "CamRows.hpp"
#include "DependencyRows.hpp"
#include "DocumentHost.hpp"

namespace mitcad {

namespace {

CamRow::Kind kindOf(BrowserNode::Type type) {
  switch (type) {
  case BrowserNode::Type::CamSetup:
    return CamRow::Kind::Setup;
  case BrowserNode::Type::CamOperation:
    return CamRow::Kind::Operation;
  case BrowserNode::Type::CamPattern:
    return CamRow::Kind::Pattern;
  default:
    return CamRow::Kind::None;
  }
}

BrowserNode nodeOf(const CamRow& row) {
  BrowserNode node;
  node.type = row.kind == CamRow::Kind::Setup       ? BrowserNode::Type::CamSetup
              : row.kind == CamRow::Kind::Operation ? BrowserNode::Type::CamOperation
                                                    : BrowserNode::Type::CamPattern;
  node.uid = row.uid;
  return node;
}

} // namespace

QJsonObject BrowserController::camTargetOf(const BrowserNode& node) const {
  return camRowTarget(kindOf(node.type), node.uid, m_snapshot.camSetups);
}

QString BrowserController::camTargetName(const QJsonObject& target) const {
  return camRowOf(target, m_snapshot.camSetups).name;
}

bool BrowserController::revealCam(const QJsonObject& target) {
  const CamRow row = camRowOf(target, m_snapshot.camSetups);
  if (!row.isValid()) {
    return false;
  }
  if (!m_browser->revealNode(nodeOf(row))) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Revealed %1").arg(row.name);
  return true;
}

void BrowserController::showCamCommentMarks() {
  QVector<std::pair<BrowserNode, QString>> marks;
  for (const CamRowNote& note : camRowNotes(m_camComments, m_snapshot.camSetups)) {
    marks.append({nodeOf(note.row), note.text});
  }
  m_browser->setCommentMarks(marks);
}

QString BrowserController::dependencyIcon(const QJsonObject& node) const {
  QString state;
  if (node.value(QStringLiteral("kind")).toString() == QStringLiteral("cam_operation")) {
    state = m_snapshot.camOperation(node.value(QStringLiteral("id")).toInt()).value(QStringLiteral("state")).toString();
  }
  return dependencyNodeIcon(node, state);
}

bool BrowserController::editCamDependency(const QJsonObject& node) {
  if (!isCamDependency(node)) {
    return false;
  }
  // Once the window's click has returned, as a feature's.
  const bool setup = node.value(QStringLiteral("kind")).toString() == QStringLiteral("cam_setup");
  TestSync::singleShot(0, this, [this, setup, id = node.value(QStringLiteral("id")).toInt()] {
    m_window->activateWindow();
    if (setup) {
      m_host.editCamSetup(id);
    } else {
      m_host.editCamOperation(id);
    }
  });
  return true;
}

QStringList BrowserController::camUserNames(const QJsonArray& users, const QJsonArray& commands) {
  // What the same deletion takes away itself loses nothing.
  const auto deleted = [&commands](const char* command, const char* field, const QJsonValue& id) {
    for (const QJsonValue& value : commands) {
      const QJsonObject one = value.toObject();
      if (one.value(QStringLiteral("cmd")).toString() == QLatin1String(command) &&
          one.value(QLatin1String(field)) == id) {
        return true;
      }
    }
    return false;
  };
  QStringList names;
  for (const QJsonValue& value : users) {
    const QJsonObject user = value.toObject();
    if (deleted("cam_setup_delete", "setup", user.value(QStringLiteral("cam_setup"))) ||
        deleted("cam_operation_delete", "operation", user.value(QStringLiteral("cam_operation"))) ||
        deleted("cam_setup_delete", "setup", user.value(QStringLiteral("setup")))) {
      continue;
    }
    names << dependencyUserText(user);
  }
  return names;
}

} // namespace mitcad
