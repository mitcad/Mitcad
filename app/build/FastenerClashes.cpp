// SPDX-License-Identifier: MIT
#include "FastenerClashes.hpp"

#include <exception>

#include <QDebug>

#include "../browser/DocumentHost.hpp"
#include "../framework/Command.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/NoticePlaces.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad::build {

QJsonArray clashNotices(const QJsonObject& answer) {
  QJsonArray notices;
  if (answer.value(QStringLiteral("clashes")).toArray().isEmpty()) {
    return notices;
  }
  for (const QJsonValue& notice : answer.value(QStringLiteral("notices")).toArray()) {
    if (!notice.toObject().value(QStringLiteral("places")).toArray().isEmpty()) {
      notices.append(notice);
    }
  }
  return notices;
}

QStringList noticeTexts(const QJsonArray& notices) {
  QStringList texts;
  for (const QJsonValue& notice : notices) {
    texts << modelMessage(notice.toObject().value(QStringLiteral("message")).toString());
  }
  return texts;
}

void showClashNotices(DocumentHost& host, const QJsonArray& notices) {
  if (!notices.isEmpty()) {
    host.showPlacedStatus(noticeTexts(notices).join(QLatin1Char(' ')), NoticeLevel::Warning, noticePlaces(notices));
  }
}

void warnOfClashes(DocumentHost& host, const CommandContext& model, const QStringList& components) {
  if (components.isEmpty()) {
    return;
  }
  QJsonObject answer;
  try {
    answer = model.queryObject({{QStringLiteral("query"), QStringLiteral("build_clashes")},
                                {QStringLiteral("components"), QJsonArray::fromStringList(components)}});
  } catch (const std::exception& e) {
    // The parts are placed: only the check of their room is missing.
    qWarning().noquote() << QStringLiteral("BUILD fasteners not checked: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    return;
  }
  showClashNotices(host, clashNotices(answer));
}

} // namespace mitcad::build
