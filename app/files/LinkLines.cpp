// SPDX-License-Identifier: MIT
// The lines of linked designs read again (mitcad#4253): see LinkLines.hpp.
#include "LinkLines.hpp"

#include <QJsonValue>

#include "../framework/UserText.hpp"

namespace mitcad {

bool linkProblem(const QString& line) {
  // The two after those are Finish Edit in Place's (mitcad#7205): the edit
  // taken, and a file between that takes it later.
  // Nor is a link given its file again (mitcad#7826).
  const bool relinked = line.contains(QStringLiteral(" is linked to ")) && line.endsWith(QStringLiteral(" now"));
  return !relinked && !line.contains(QStringLiteral(" is updated from ")) &&
         !line.contains(QStringLiteral(" is up to date")) &&
         !line.endsWith(QStringLiteral(" takes the edits made in place")) &&
         !line.endsWith(QStringLiteral(" takes the change when it is next opened or updated")) &&
         // A name of a file saved before it recorded them, taken from the
         // linked design (mitcad#7823): done, nothing to repair.
         !line.endsWith(QStringLiteral("; if you chose the old name in this design, rename it again"));
}

QStringList unreadLinkFiles(const QJsonArray& unread) {
  QStringList files;
  for (const QJsonValue& value : unread) {
    files << value.toObject().value(QStringLiteral("path")).toString();
  }
  files.removeAll(QString());
  files.removeDuplicates();
  return files;
}

QList<LinkLine> linkLines(const QJsonArray& messages, const QJsonArray& unread) {
  QList<LinkLine> lines;
  for (const QJsonValue& value : messages) {
    const QString line = userText(value.toString());
    if (!line.isEmpty()) {
      QJsonArray own;
      for (const QJsonValue& file : unread) {
        if (file.toObject().value(QStringLiteral("message")) == value) {
          own.append(file);
        }
      }
      lines.append({line, linkProblem(line) ? NoticeLevel::Warning : NoticeLevel::Information, unreadLinkFiles(own)});
    }
  }
  return lines;
}

QList<LinkLine> commandLinkLines(const QJsonObject& answer) {
  return linkLines(answer.value(QStringLiteral("link_messages")).toArray());
}

} // namespace mitcad
