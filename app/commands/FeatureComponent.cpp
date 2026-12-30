// SPDX-License-Identifier: MIT
#include "FeatureComponent.hpp"

#include <exception>

#include <QJsonObject>

#include "../framework/Command.hpp"

namespace mitcad::cmd {

QString componentOfFeature(const QString& uid, const CommandContext& context) {
  try {
    return context
        .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                      {QStringLiteral("uid"), uid},
                      {QStringLiteral("brief"), true}})
        .value(QStringLiteral("component"))
        .toString(QStringLiteral("C0"));
  } catch (const std::exception&) {
    return QString();
  }
}

QString activeComponentUid(const CommandContext& context) {
  try {
    const QString active = context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
                               .value(QStringLiteral("active"))
                               .toString();
    return active.isEmpty() ? QStringLiteral("C0") : active;
  } catch (const std::exception&) {
    return QStringLiteral("C0");
  }
}

} // namespace mitcad::cmd
