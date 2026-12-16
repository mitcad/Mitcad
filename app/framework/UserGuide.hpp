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

// The anchor of a heading of docs/user-guide.md as GitHub makes it
// (mitcad#4943): lower case, letters, digits, '-' and '_' kept, each space
// a '-', every other character left out ("Move/Copy and Align":
// "movecopy-and-align"). A heading the guide has twice gets a number on its
// second anchor, which this does not give: the panels' sections are
// headings the guide has once (the ctest repo.guide-sections).
inline QString guideAnchor(const QString& heading) {
  QString anchor;
  for (const QChar c : heading.trimmed().toLower()) {
    if (c.isLetterOrNumber() || c == QLatin1Char('-') || c == QLatin1Char('_')) {
      anchor.append(c);
    } else if (c == QLatin1Char(' ')) {
      anchor.append(QLatin1Char('-'));
    }
  }
  return anchor;
}

// What a command panel's Help button opens (mitcad#4943): the guide at the
// command's section `heading` (its anchor after the English guide `url`:
// the sections are the English guide's headings, which every translated
// guide falls back to), or, without a section, the guide's start in the
// interface language as Help › User Guide opens it (userGuideUrl).
inline QString guideSectionUrl(const QString& url, const QStringList& translated, const QString& language,
                               const QString& heading) {
  const QString anchor = guideAnchor(heading);
  if (anchor.isEmpty()) {
    return userGuideUrl(url, translated, language);
  }
  return url + QLatin1Char('#') + anchor;
}

} // namespace mitcad
