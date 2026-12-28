// SPDX-License-Identifier: MIT
#include "JointMotions.hpp"

#include <algorithm>
#include <exception>

#include <QJsonValue>
#include <QObject>
#include <QString>

#include "../framework/Command.hpp"

namespace mitcad {
namespace cmd {

QJsonArray jointList(const CommandContext& context) {
  try {
    return context.queryObject({{QStringLiteral("query"), QStringLiteral("joints")}, {QStringLiteral("dof"), false}})
        .value(QStringLiteral("joints"))
        .toArray();
  } catch (const std::exception&) {
    return QJsonArray();
  }
}

QStringList jointMotions(const QJsonObject& joint) {
  QStringList motions;
  for (const QJsonValue& motion : joint.value(QStringLiteral("motions")).toArray()) {
    motions << motion.toString();
  }
  return motions;
}

bool anyFreeMotion(const CommandContext& context) {
  const QJsonArray joints = jointList(context);
  return std::any_of(joints.begin(), joints.end(),
                     [](const QJsonValue& joint) { return !jointMotions(joint.toObject()).isEmpty(); });
}

bool isTurn(const QString& motion) { return motion.startsWith(QLatin1Char('r')); }

QString motionLabel(const QString& motion) {
  const QString axis = motion.right(1).toUpper();
  return isTurn(motion) ? QObject::tr("Turn %1").arg(axis) : QObject::tr("Slide %1").arg(axis);
}

QJsonObject jointOf(const QString& uid, const CommandContext& context) {
  for (const QJsonValue& value : jointList(context)) {
    if (value.toObject().value(QStringLiteral("uid")).toString() == uid) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

} // namespace cmd
} // namespace mitcad
