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

} // namespace mitcad::cmd
