// SPDX-License-Identifier: MIT
#include "NewDesignMaterial.hpp"

#include <utility>

#include <QByteArray>
#include <QCoreApplication>
#include <QJsonObject>
#include <QJsonValue>
#include <QtLogging>

#include "../framework/AppSettings.hpp"
#include "../framework/Json.hpp"
#include "../mcp/LogNames.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {
namespace {

// A default material was lost and its message is not shown yet.
bool& lost() {
  static bool pending = false;
  return pending;
}

} // namespace

NewDesignMaterialNotifier& NewDesignMaterialNotifier::instance() {
  static NewDesignMaterialNotifier notifier;
  return notifier;
}

bool usableForNewDesigns(const QString& place) {
  return place == QLatin1String("mitcad") || place == QLatin1String("user");
}

QString savedNewDesignMaterial() { return GeneralSettings::load().newDesignMaterial; }

bool saveNewDesignMaterial(const QString& key) {
  GeneralSettings general = GeneralSettings::load();
  if (general.newDesignMaterial == key) {
    return false;
  }
  general.newDesignMaterial = key;
  general.save();
  qInfo().noquote() << QStringLiteral("Default material for new designs: %1").arg(key);
  return true;
}

QString newDesignMaterialKey() {
  const QString key = savedNewDesignMaterial();
  const QString steel = GeneralSettings::steelMaterial();
  if (key == steel) {
    return key;
  }
  const QByteArray asked = key.toUtf8();
  const rust::String answer = new_design_material_problem(rustStr(asked));
  const QString problem = QString::fromUtf8(answer.data(), static_cast<qsizetype>(answer.size()));
  if (problem.isEmpty()) {
    return key;
  }
  qWarning().noquote() << QStringLiteral("New designs start with Steel again, not with %1: %2")
                              .arg(key, logname::text(problem));
  saveNewDesignMaterial(steel);
  lost() = true;
  return steel;
}

QString takeNewDesignMaterialNotice() {
  if (!std::exchange(lost(), false)) {
    return {};
  }
  return QCoreApplication::translate("NewDesignMaterial",
                                     "The default material for new designs was not found: new designs start with "
                                     "Steel. Choose another one in Preferences › Design.");
}

QString rootMaterialKey(const QJsonArray& materials) {
  for (const QJsonValue& value : materials) {
    const QJsonObject material = value.toObject();
    if (!material.value(QStringLiteral("components")).toArray().contains(QStringLiteral("C0"))) {
      continue;
    }
    const QJsonObject origin = material.value(QStringLiteral("origin")).toObject();
    const QString library = origin.value(QStringLiteral("library")).toString();
    const QString id = origin.value(QStringLiteral("id")).toString();
    if (!library.isEmpty() && !id.isEmpty()) {
      const QString place = library == QLatin1String("base") ? QStringLiteral("mitcad") : library;
      return place + QLatin1Char('/') + id;
    }
    return QStringLiteral("mitcad/") + material.value(QStringLiteral("id")).toString();
  }
  return GeneralSettings::steelMaterial();
}

} // namespace mitcad
