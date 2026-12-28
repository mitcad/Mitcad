// SPDX-License-Identifier: MIT
#include "OwnDesignPresets.hpp"

#include <exception>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <QObject>
#include <QSettings>
#include <QStringList>
#include <QtLogging>

#include "../framework/Json.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

namespace {

// The own presets' names for the log.
QString namesText(const QList<OwnDesignPreset>& presets) {
  QStringList names;
  for (const OwnDesignPreset& preset : presets) {
    names << preset.name;
  }
  return names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", "));
}

// Hands `presets` to the model; false with the model's reason when it
// refuses them.
bool hand(const QList<OwnDesignPreset>& presets, QString* error) {
  try {
    const QByteArray json = QJsonDocument(ownDesignPresetsJson(presets)).toJson(QJsonDocument::Compact);
    set_own_design_presets(rustStr(json));
    return true;
  } catch (const std::exception& e) {
    if (error != nullptr) {
      *error = errorText(e);
    }
    return false;
  }
}

} // namespace

QStringList applyOwnDesignPresets() {
  QList<OwnDesignPreset> presets = ownDesignPresets();
  QJsonArray renamed;
  try {
    // As saved: a preset whose name a built-in preset has taken since is
    // kept under a new name (mitcad#5953), not refused with the list.
    const QByteArray json = QJsonDocument(ownDesignPresetsJson(presets)).toJson(QJsonDocument::Compact);
    renamed = parseObject(read_own_design_presets(rustStr(json))).value(QStringLiteral("renamed")).toArray();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Own design presets not used: %1").arg(logname::text(errorText(e)));
    return {};
  }
  QStringList notices;
  if (!renamed.isEmpty()) {
    // Saved under the new names, so that it is said once; the preference
    // Default design preset follows its preset.
    QSettings settings;
    const QString remembered = settings.value(QStringLiteral("documents/newDesignPreset")).toString();
    for (const QJsonValue& value : renamed) {
      const QString from = value.toObject().value(QStringLiteral("from")).toString();
      const QString to = value.toObject().value(QStringLiteral("to")).toString();
      for (OwnDesignPreset& preset : presets) {
        if (preset.name.trimmed() == from) {
          preset.name = to;
        }
      }
      if (!isBuiltInDesignPresetId(remembered) && remembered.trimmed().compare(from, Qt::CaseInsensitive) == 0) {
        settings.setValue(QStringLiteral("documents/newDesignPreset"), to);
      }
      qInfo().noquote() << QStringLiteral("Own design preset renamed: %1 is now %2 (%1 is a built-in preset)")
                               .arg(from, to);
      notices << QObject::tr("Your own design preset %1 is now named %2: %1 is the name of a built-in preset.")
                     .arg(from, to);
    }
    writeOwnDesignPresets(presets);
  }
  if (!presets.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Own design presets: %1").arg(namesText(presets));
  }
  return notices;
}

bool storeOwnDesignPresets(const QList<OwnDesignPreset>& presets, QString* error) {
  if (!hand(presets, error)) {
    // The model keeps the list it had.
    hand(ownDesignPresets(), nullptr);
    return false;
  }
  writeOwnDesignPresets(presets);
  qInfo().noquote() << QStringLiteral("Own design presets saved: %1").arg(namesText(presets));
  return true;
}

ProjectDesignPolicy projectDesignPolicyAt(const QString& root) {
  if (root.isEmpty()) {
    return {};
  }
  try {
    const rust::Box<Project> project = open_project(rustStr(root.toUtf8()));
    const QJsonObject settings = parseObject(
        project->command(rustStr(compactJson({{QStringLiteral("cmd"), QStringLiteral("project_settings")}}))));
    return projectDesignPolicyOf(settings.value(QStringLiteral("shared")).toObject());
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Design policy of %1 not read: %2")
                                .arg(logname::file(root), logname::text(errorText(e)));
    return {};
  }
}

QJsonObject useProjectPolicy(Document& document, const QString& path) {
  try {
    const QJsonObject answer = parseObject(document.use_project_policy(rustStr(path.toUtf8())));
    const QJsonObject policy = answer.value(QStringLiteral("policy")).toObject();
    qDebug().noquote() << QStringLiteral("Project design policy of the design: %1%2")
                              .arg(policy.isEmpty() ? QStringLiteral("none")
                                                    : policy.value(QStringLiteral("summary")).toString(),
                                   answer.value(QStringLiteral("fits")).toBool(true)
                                       ? QString()
                                       : QStringLiteral(" (the design does not match it)"));
    return answer;
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Project design policy not given to the design: %1")
                                .arg(logname::text(errorText(e)));
    return {};
  }
}

} // namespace mitcad
