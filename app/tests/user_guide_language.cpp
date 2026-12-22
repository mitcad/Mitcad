// SPDX-License-Identifier: MIT
// Help › User Guide in the interface language (mitcad#4011): the guide's
// translation docs/user-guide.<code>.md of the same version when the build
// has it, by the whole code or the base language, the English guide
// otherwise.

#include "UnitTests.hpp"
#include "framework/UserGuide.hpp"

#include <cstdio>

#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "user_guide_language.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const QString kEnglish = QStringLiteral("https://github.com/mitcad/Mitcad/blob/v0.91.0/docs/user-guide.md");

QString guide(const QStringList& translated, const QString& language) {
  return mitcad::userGuideUrl(kEnglish, translated, language);
}

} // namespace

int userGuideLanguageTests() {
  failures = 0;
  const QStringList korean{QStringLiteral("ko")};
  // Korean: the Korean guide of the same version.
  CHECK(guide(korean, QStringLiteral("ko")) ==
        QStringLiteral("https://github.com/mitcad/Mitcad/blob/v0.91.0/docs/user-guide.ko.md"));
  // A regional code finds its base language's guide.
  CHECK(guide(korean, QStringLiteral("ko_KR")).endsWith(QStringLiteral("/docs/user-guide.ko.md")));
  CHECK(guide(korean, QStringLiteral("ko-KR")).endsWith(QStringLiteral("/docs/user-guide.ko.md")));
  // English, a language without a guide and no language: the English guide.
  CHECK(guide(korean, QStringLiteral("en")) == kEnglish);
  CHECK(guide(korean, QStringLiteral("fi")) == kEnglish);
  CHECK(guide(korean, QString()) == kEnglish);
  CHECK(guide(QStringList(), QStringLiteral("ko")) == kEnglish);
  // A regional guide is taken by its whole code first, its file name as
  // the build listed it.
  const QStringList regional{QStringLiteral("pt_BR"), QStringLiteral("zh_CN")};
  CHECK(guide(regional, QStringLiteral("pt-BR")).endsWith(QStringLiteral("/docs/user-guide.pt_BR.md")));
  CHECK(guide(regional, QStringLiteral("zh_CN")).endsWith(QStringLiteral("/docs/user-guide.zh_CN.md")));
  CHECK(guide(regional, QStringLiteral("pt")) == kEnglish);
  CHECK(guide(QStringList{QStringLiteral("pt")}, QStringLiteral("pt_BR")).endsWith(QStringLiteral("/user-guide.pt.md")));
  // An address that is not the English guide's is left as it is.
  const QString other = QStringLiteral("https://example.org/guide.html");
  CHECK(mitcad::userGuideUrl(other, korean, QStringLiteral("ko")) == other);
  // The guide is one file per chapter (mitcad#5699): Help › User Guide
  // still opens the start (the introduction and the contents), and a
  // chapter's address, a file of docs/user-guide/ of the same version, is
  // the English chapter in every language.
  const QString chapter = mitcad::guideChapterUrl(kEnglish, QStringLiteral("sketches.md"));
  CHECK(chapter == QStringLiteral("https://github.com/mitcad/Mitcad/blob/v0.91.0/docs/user-guide/sketches.md"));
  CHECK(mitcad::userGuideUrl(chapter, korean, QStringLiteral("ko")) == chapter);
  CHECK(guide(korean, QStringLiteral("en")).endsWith(QStringLiteral("/docs/user-guide.md")));
  return failures;
}
MITCAD_UNIT_TEST(userGuideLanguageTests);
