// SPDX-License-Identifier: MIT
#include "framework/NumberedFileName.hpp"

#include <QDir>
#include <QRegularExpression>
#include <QStringList>

namespace mitcad {

QString nextNumberedFile(const QString& folder, const QString& base, const QString& separator,
                         const QString& extension) {
  const QRegularExpression series(
      QStringLiteral("^%1%2([0-9]+)\\.%3$")
          .arg(QRegularExpression::escape(base), QRegularExpression::escape(separator),
               QRegularExpression::escape(extension)),
      QRegularExpression::CaseInsensitiveOption);
  long long highest = 0;
  if (!folder.isEmpty()) {
    const QStringList names = QDir(folder).entryList(QDir::Files | QDir::Hidden | QDir::System);
    for (const QString& name : names) {
      const QRegularExpressionMatch match = series.match(name);
      if (!match.hasMatch()) {
        continue;
      }
      bool ok = false;
      const long long number = match.captured(1).toLongLong(&ok);
      if (ok && number > highest) {
        highest = number;
      }
    }
  }
  const QString name = QStringLiteral("%1%2%3.%4")
                           .arg(base, separator, QStringLiteral("%1").arg(highest + 1, 3, 10, QLatin1Char('0')),
                                extension);
  return folder.isEmpty() ? name : QDir(folder).filePath(name);
}

} // namespace mitcad
