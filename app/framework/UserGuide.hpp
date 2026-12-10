// SPDX-License-Identifier: MIT
#pragma once

#include <QString>
#include <QStringList>

namespace mitcad {

// Help › User Guide's address in the interface language (mitcad#4011): the
// English guide's address `url` (…/docs/user-guide.md at the version's tag)
// with the file name user-guide.<code>.md when `translated` (the codes of
// the docs/user-guide.<code>.md files the build was made with) has the
// guide of the language `language` ("ko", "pt_BR", "zh-CN"): its whole code
// first, with '-' or '_', then its base language. Otherwise the English
// guide, which is also every translated guide's fallback for what it does
// not cover yet.
inline QString userGuideUrl(const QString& url, const QStringList& translated, const QString& language) {
  static const QString english = QStringLiteral("user-guide.md");
  if (!url.endsWith(english) || language.isEmpty()) {
    return url;
  }
  QString whole = language;
  whole.replace(QLatin1Char('-'), QLatin1Char('_'));
  const QString base = whole.section(QLatin1Char('_'), 0, 0);
  for (const QString& wanted : {whole, base}) {
    for (const QString& code : translated) {
      QString given = code.trimmed();
      given.replace(QLatin1Char('-'), QLatin1Char('_'));
      if (!given.isEmpty() && given.compare(wanted, Qt::CaseInsensitive) == 0) {
        return url.left(url.size() - english.size()) + QStringLiteral("user-guide.%1.md").arg(code.trimmed());
      }
    }
  }
  return url;
}

} // namespace mitcad
