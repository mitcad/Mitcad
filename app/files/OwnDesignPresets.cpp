// SPDX-License-Identifier: MIT
#include "OwnDesignPresets.hpp"

#include <exception>

#include <QJsonDocument>
#include <QStringList>
#include <QtLogging>

#include "../framework/Json.hpp"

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

void applyOwnDesignPresets() {
  const QList<OwnDesignPreset> presets = ownDesignPresets();
  QString error;
  if (!hand(presets, &error)) {
    qWarning().noquote() << QStringLiteral("Own design presets not used: %1").arg(error);
    return;
  }
  if (!presets.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Own design presets: %1").arg(namesText(presets));
  }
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
    qWarning().noquote() << QStringLiteral("Design policy of %1 not read: %2").arg(root, errorText(e));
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
    qWarning().noquote() << QStringLiteral("Project design policy not given to the design: %1").arg(errorText(e));
    return {};
  }
}

} // namespace mitcad
