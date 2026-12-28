// SPDX-License-Identifier: MIT
// CommandSession: the name of the feature the panel makes or edits
// (mitcad#6699, GitHub mitcad/Mitcad#1925;
// app/command-notes/feature-name-in-panel.md). The panel's title row shows it in a field; what is
// typed there is kept here and given with OK: in the feature's own
// add_feature or edit_feature, or, for a command that runs commands of its
// own, by rename_feature merged into their undo step. Cancel gives nothing.
// The rest of the session is in CommandSession.cpp.
#include "CommandSession.hpp"

#include <exception>

#include <QCoreApplication>
#include <QDebug>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

namespace mitcad {
namespace {

const QString kDef = QStringLiteral("def");
const QString kType = QStringLiteral("type");
const QString kUid = QStringLiteral("uid");

// What of a definition decides its default name: its type, a joint's kind
// and a motion link's coupling. A curve feature's name depends on its two
// sides, so it goes whole; the others' picks can be thousands.
QJsonObject namedPart(const QJsonObject& def) {
  const QJsonValue type = def.value(kType);
  if (!type.isString()) {
    return {};
  }
  if (type.toString() == QStringLiteral("intersection_curve")) {
    return def;
  }
  QJsonObject part{{kType, type}};
  if (def.contains(QStringLiteral("kind"))) {
    part.insert(QStringLiteral("kind"), def.value(QStringLiteral("kind")));
  }
  if (const QJsonValue coupling = def.value(QStringLiteral("coupling")); coupling.isObject()) {
    part.insert(QStringLiteral("coupling"), QJsonObject{{kType, coupling.toObject().value(kType)}});
  }
  return part;
}

} // namespace

bool CommandSession::namesFeature() const {
  if (!m_analysis.isEmpty() || m_def.closeOnly) {
    return false;
  }
  if (!isEditing() && !m_def.makesFeature.isEmpty()) {
    return true;
  }
  if (m_def.sketchCommand) {
    return false;
  }
  if (isEditing()) {
    return true;
  }
  return !m_def.inspect && !m_def.accept && !m_def.apply && !runsModelCommands();
}

bool CommandSession::makesSeveralFeatures() const {
  if (isEditing()) {
    return false;
  }
  return m_def.makesFeature.isEmpty() ? m_severalFeatures : m_def.makesOneFeature && !m_def.makesOneFeature(m_state);
}

QJsonObject CommandSession::defaultNameQuery(const QJsonObject& def) const {
  QJsonObject query = m_def.nameQuery ? m_def.nameQuery(m_state, isEditing()) : QJsonObject();
  if (!m_def.nameQuery || query.isEmpty()) {
    QJsonObject named = namedPart(def);
    if (named.isEmpty() && !m_def.nameQuery) {
      const QString type = isEditing()                     ? m_editedType
                           : !m_def.makesFeature.isEmpty() ? m_def.makesFeature
                                                           : m_def.featureType;
      if (!type.isEmpty()) {
        named.insert(kType, type);
      }
    }
    if (named.isEmpty()) {
      return {}; // what it makes is known once its picks are there
    }
    query.insert(kDef, named);
  }
  query.insert(QStringLiteral("query"), QStringLiteral("default_feature_name"));
  if (isEditing()) {
    query.insert(kUid, m_editUid);
  }
  return query;
}

void CommandSession::refreshFeatureName(const QJsonObject& def) {
  if (m_presenter == nullptr || m_done) {
    return;
  }
  const bool names = namesFeature();
  m_name.several = names && makesSeveralFeatures();
  m_name.shown = names && !m_name.several;
  m_name.sketch = !isEditing() && m_def.makesFeature == QStringLiteral("sketch");
  m_name.kind = m_name.sketch ? QCoreApplication::translate("CommandSession", "Sketch") : m_def.name;
  m_name.existing = isEditing();
  // Not while a sketch command's preview is applied: the feature it made
  // would count as one before it.
  if (m_name.shown && !m_host.modelBusy() && m_appliedDepth < 0) {
    const QJsonObject query = defaultNameQuery(def);
    const QByteArray key = QJsonDocument(query).toJson(QJsonDocument::Compact);
    if (query.isEmpty()) {
      m_nameKey.clear();
      m_name.defaultName.clear();
      if (!isEditing()) {
        m_name.name.clear();
      }
    } else if (key != m_nameKey) {
      try {
        const QJsonObject answer = m_host.queryObject(query);
        m_name.defaultName = answer.value(QStringLiteral("name")).toString();
        m_name.name = isEditing() ? answer.value(QStringLiteral("after_edit")).toString() : m_name.defaultName;
        m_nameKey = key;
      } catch (const std::exception&) {
        m_nameKey.clear(); // asked again with the next change of the inputs
      }
    }
  }
  m_presenter->setFeatureName(m_name);
}

void CommandSession::nameTyped(const QString& text) {
  m_name.typed = text;
  if (m_presenter != nullptr) {
    m_presenter->setFeatureName(m_name);
  }
}

void CommandSession::noteFeaturesBefore() {
  m_featuresBefore.clear();
  if (isEditing() || m_def.makesFeature.isEmpty()) {
    return;
  }
  try {
    for (const QJsonValue& feature : m_host.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}})
                                         .value(QStringLiteral("features"))
                                         .toArray()) {
      m_featuresBefore.insert(feature.toObject().value(kUid).toString());
    }
  } catch (const std::exception&) {
    // None is named then (madeFeature finds several).
  }
}

QString CommandSession::madeFeature() const {
  QString made;
  try {
    for (const QJsonValue& value : m_host.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}})
                                       .value(QStringLiteral("features"))
                                       .toArray()) {
      const QJsonObject feature = value.toObject();
      const QString uid = feature.value(kUid).toString();
      if (feature.value(kType).toString() != m_def.makesFeature || m_featuresBefore.contains(uid)) {
        continue;
      }
      if (!made.isEmpty()) {
        return {}; // several: none is the panel's one
      }
      made = uid;
    }
  } catch (const std::exception&) {
    return {};
  }
  return made;
}

void CommandSession::addName(QJsonObject& command) const {
  const QString name = m_name.toGive();
  if (name.isEmpty()) {
    return;
  }
  command.insert(QStringLiteral("name"), name);
  qDebug().noquote() << QStringLiteral("%1: named %2 in its panel").arg(m_def.name, name);
}

QJsonObject CommandSession::renameCommand() const {
  const QString name = m_name.toGive();
  if (name.isEmpty()) {
    return {};
  }
  const QString uid = isEditing() ? m_editUid : madeFeature();
  if (uid.isEmpty()) {
    qDebug().noquote() << QStringLiteral("%1: no single feature to name %2").arg(m_def.name, name);
    return {};
  }
  qDebug().noquote() << QStringLiteral("%1: named %2 in its panel").arg(m_def.name, name);
  return {{QStringLiteral("cmd"), QStringLiteral("rename_feature")}, {kUid, uid}, {QStringLiteral("name"), name}};
}

QString CommandSession::undoLabel() const {
  try {
    return m_host.queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
        .value(QStringLiteral("undo"))
        .toString();
  } catch (const std::exception&) {
    return {};
  }
}

void CommandSession::giveName(int depth) {
  const QJsonObject rename = renameCommand();
  if (rename.isEmpty()) {
    return;
  }
  // The step's own label; the rename's when the command changed nothing.
  const QString label = undoDepth() > depth ? undoLabel() : QString();
  if (m_host.runCommand(rename) && !label.isEmpty() && undoDepth() > depth + 1) {
    m_host.runCommand({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                       {QStringLiteral("depth"), depth},
                       {QStringLiteral("label"), label}});
  }
}

} // namespace mitcad
