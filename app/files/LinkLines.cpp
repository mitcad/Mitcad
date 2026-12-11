// SPDX-License-Identifier: MIT
// The lines of linked designs read again (mitcad#4253): see LinkLines.hpp.
#include "LinkLines.hpp"

#include <QJsonValue>

#include "../framework/UserText.hpp"

namespace mitcad {

bool linkProblem(const QString& line) {
  return !line.contains(QStringLiteral(" is updated from ")) && !line.contains(QStringLiteral(" is up to date"));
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
