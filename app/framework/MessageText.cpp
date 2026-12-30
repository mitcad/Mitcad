// SPDX-License-Identifier: MIT
#include "MessageText.hpp"

#include <QCoreApplication>
#include <QDir>
#include <QLocale>
#include <QRegularExpression>
#include <QStringList>

namespace mitcad {

QString messageWholeText(const MessageEntry& entry) {
  QString text = noticeLevelText(entry.level, entry.text);
  if (entry.count > 1) {
    text += QStringLiteral(" (%1%2)").arg(QChar(0x00D7)).arg(entry.count);
  }
  if (entry.resolved) {
    // Its cause was put right since (mitcad#2181).
    text += QLatin1Char(' ') + QCoreApplication::translate("mitcad::MessageHistory", "(put right)");
  }
  return text;
}

QString messageTimeText(const MessageEntry& entry) {
  return QLocale().toString(entry.time.time(), QStringLiteral("HH:mm:ss"));
}

QString messagesText(const std::vector<MessageEntry>& entries) {
  // Only line breaks give way: runs of spaces may be a path's own.
  static const QRegularExpression breaks(QStringLiteral("\\s*[\\r\\n]+\\s*"));
  QStringList lines;
  for (const MessageEntry& entry : entries) {
    lines << messageTimeText(entry) + QStringLiteral("   ") +
                 messageWholeText(entry).replace(breaks, QStringLiteral(" "));
  }
  return lines.join(QLatin1Char('\n'));
}

QString messageFilesText(const MessageEntry& entry) {
  QStringList paths;
  for (const QString& file : entry.files) {
    paths << QDir::toNativeSeparators(file);
  }
  return paths.join(QLatin1Char('\n'));
}

} // namespace mitcad
