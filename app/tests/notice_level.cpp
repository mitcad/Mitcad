// SPDX-License-Identifier: MIT
// The notices' levels (mitcad#1040, docs/ui-conventions.md "Messages and
// severity"): the model's levels read, the worst of several.
#include "UnitTests.hpp"
#include "framework/NoticeLevel.hpp"

#include <cstdio>
#include <cstdlib>
#include <initializer_list>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "notice_level.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonArray notices(std::initializer_list<const char*> levels) {
  QJsonArray array;
  for (const char* level : levels) {
    array.append(QJsonObject{{QStringLiteral("level"), QString::fromLatin1(level)},
                             {QStringLiteral("message"), QStringLiteral("m")}});
  }
  return array;
}

void modelTests() {
  CHECK(noticeLevelFromModel(QStringLiteral("error")) == NoticeLevel::Error);
  CHECK(noticeLevelFromModel(QStringLiteral("warning")) == NoticeLevel::Warning);
  CHECK(noticeLevelFromModel(QStringLiteral("info")) == NoticeLevel::Information);
  CHECK(noticeLevelFromModel(QString(), NoticeLevel::Hint) == NoticeLevel::Hint);
  CHECK(worstNoticeLevel(notices({"info", "error", "warning"})) == NoticeLevel::Error);
  CHECK(worstNoticeLevel(notices({"info", "warning"})) == NoticeLevel::Warning);
  CHECK(worstNoticeLevel(notices({"info"})) == NoticeLevel::Information);
  CHECK(worstNoticeLevel(QJsonArray(), NoticeLevel::Hint) == NoticeLevel::Hint);
}

} // namespace

int noticeLevelTests() {
  failures = 0;
  modelTests();
  return failures;
}
MITCAD_UNIT_TEST(noticeLevelTests);
