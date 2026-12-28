// SPDX-License-Identifier: MIT
// The lines of linked designs read again (mitcad#4253): see LinkLines.hpp.
#include "LinkLines.hpp"

#include <QJsonValue>

#include "../framework/UserText.hpp"

namespace mitcad {

bool linkProblem(const QString& line) {
  // The last two are Finish Edit in Place's (mitcad#7205): the edit taken,
  // and a file between that takes it later.
  return !line.contains(QStringLiteral(" is updated from ")) && !line.contains(QStringLiteral(" is up to date")) &&
         !line.endsWith(QStringLiteral(" takes the edits made in place")) &&
         !line.endsWith(QStringLiteral(" takes the change when it is next opened or updated"));
}

QList<LinkLine> linkLines(const QJsonArray& messages) {
  QList<LinkLine> lines;
  for (const QJsonValue& value : messages) {
    const QString line = userText(value.toString());
    if (!line.isEmpty()) {
      lines.append({line, linkProblem(line) ? NoticeLevel::Warning : NoticeLevel::Information});
    }
  }
  return lines;
}

QList<LinkLine> commandLinkLines(const QJsonObject& answer) {
  return linkLines(answer.value(QStringLiteral("link_messages")).toArray());
}

} // namespace mitcad
