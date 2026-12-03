// SPDX-License-Identifier: MIT
#include "BackgroundSyncText.hpp"

#include <QCoreApplication>

namespace mitcad::background {
namespace {

struct Text {
  Q_DECLARE_TR_FUNCTIONS(BackgroundSync)
};

QString errorOf(const QJsonObject& answer, const char* key) {
  return answer.value(QStringLiteral("error")).toObject().value(QLatin1String(key)).toString();
}

// "1 version", "2 versions" (the log's English).
QString versions(int n) {
  return n == 1 ? QStringLiteral("1 version") : QStringLiteral("%1 versions").arg(n);
}

// A failure's class in the log's words.
QString failureWords(const QString& cls) {
  if (cls == QLatin1String("auth_failed") || cls == QLatin1String("host_key_unknown")) {
    return QStringLiteral("sign-in refused");
  }
  if (cls == QLatin1String("network") || cls == QLatin1String("timed_out")) {
    return QStringLiteral("offline");
  }
  return cls;
}

} // namespace

QString logged(const QJsonObject& answer) {
  const QString cls = errorOf(answer, "class");
  if (!cls.isEmpty()) {
    return QStringLiteral("left: %1: %2").arg(failureWords(cls), errorOf(answer, "message"));
  }
  const QString outcome = answer.value(QStringLiteral("outcome")).toString();
  if (outcome == QLatin1String("took")) {
    return QStringLiteral("took %1").arg(versions(answer.value(QStringLiteral("taken")).toInt()));
  }
  if (outcome == QLatin1String("sent")) {
    return QStringLiteral("sent %1").arg(versions(answer.value(QStringLiteral("sent")).toInt()));
  }
  if (outcome == QLatin1String("left")) {
    return QStringLiteral("left: %1").arg(answer.value(QStringLiteral("reason")).toString());
  }
  return QStringLiteral("up to date");
}

QString words(const QJsonObject& answer) {
  const QString cls = errorOf(answer, "class");
  if (cls == QLatin1String("auth_failed") || cls == QLatin1String("host_key_unknown")) {
    return Text::tr("Left as it is: the server refused the sign-in");
  }
  if (cls == QLatin1String("network") || cls == QLatin1String("timed_out")) {
    return Text::tr("Not checked: the server could not be reached; tried again later");
  }
  if (cls == QLatin1String("cancelled")) {
    return {};
  }
  if (!cls.isEmpty()) {
    return Text::tr("Left as it is: %1").arg(errorOf(answer, "message"));
  }
  if (answer.value(QStringLiteral("outcome")).toString() != QLatin1String("left")) {
    return {};
  }
  const QString left = answer.value(QStringLiteral("left")).toString();
  if (left == QLatin1String("local_changes")) {
    return Text::tr("Left as it is: local changes not recorded as versions. Sync asks to record them first");
  }
  if (left == QLatin1String("conflict")) {
    return Text::tr("Left as it is: files changed here and on the server. Sync asks what to keep");
  }
  if (left == QLatin1String("diverged")) {
    return Text::tr("Left as it is: versions here and on the server. Sync combines them");
  }
  if (left == QLatin1String("off")) {
    return Text::tr("Get newer versions automatically is off: Sync takes them");
  }
  return Text::tr("Left as it is: %1").arg(answer.value(QStringLiteral("reason")).toString());
}

QString problem(const QJsonObject& answer) {
  const QString cls = errorOf(answer, "class");
  return cls == QLatin1String("cancelled") ? QString() : cls;
}

bool changed(const QJsonObject& answer) {
  const QString outcome = answer.value(QStringLiteral("outcome")).toString();
  return errorOf(answer, "class").isEmpty() && (outcome == QLatin1String("took") || outcome == QLatin1String("sent"));
}

bool due(const QDateTime& last, int minutes, const QDateTime& now, int testSeconds) {
  if (!last.isValid()) {
    return true;
  }
  const qint64 seconds = testSeconds > 0 ? testSeconds : qint64(minutes) * 60;
  return seconds > 0 && last.secsTo(now) >= seconds;
}

} // namespace mitcad::background
