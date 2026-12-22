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

// The anchor of a heading of the guide as GitHub makes it (mitcad#4943):
// lower case, letters, digits, '-' and '_' kept, each space a '-', every
// other character left out ("Move/Copy and Align": "movecopy-and-align").
// A heading a chapter file has twice gets a number on its second anchor,
// which this does not give: the panels' sections are headings the guide's
// chapters have once (the ctest repo.guide-sections).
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

// The address of a chapter of the English guide (mitcad#5699): the guide is
// one file per chapter, docs/user-guide/<chapter> beside its start
// docs/user-guide.md (`url`), so that GitHub shows each of them. An address
// that is not the start's, or no chapter, is left as it is.
inline QString guideChapterUrl(const QString& url, const QString& chapter) {
  static const QString english = QStringLiteral("user-guide.md");
  if (chapter.isEmpty() || !url.endsWith(english)) {
    return url;
  }
  // ".../docs/user-guide.md": ".../docs/user-guide/<chapter>".
  return url.left(url.size() - 3) + QLatin1Char('/') + chapter;
}

// What a command panel's Help button opens (mitcad#4943): the guide at the
// command's section `heading`, its anchor in the English guide's chapter
// file `chapter` that has it (mitcad#5699; the sections are the English
// guide's headings, which every translated guide falls back to), or,
// without a section or when no chapter has it, the guide's start in the
// interface language as Help › User Guide opens it (userGuideUrl). An
// address `url` that is not the guide's start on GitHub (one file, no
// chapters) gets the anchor after it.
inline QString guideSectionUrl(const QString& url, const QStringList& translated, const QString& language,
                               const QString& heading, const QString& chapter) {
  const QString anchor = guideAnchor(heading);
  const bool chapters = url.endsWith(QStringLiteral("user-guide.md"));
  if (anchor.isEmpty() || (chapters && chapter.isEmpty())) {
    return userGuideUrl(url, translated, language);
  }
  return guideChapterUrl(url, chapter) + QLatin1Char('#') + anchor;
}

} // namespace mitcad
