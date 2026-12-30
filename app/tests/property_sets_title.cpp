// SPDX-License-Identifier: MIT
// The Property Sets window's title (mitcad#7662) for a component, an
// occurrence and a body, from the levels the `property_sets` query gives,
// the most specific first.
#include "UnitTests.hpp"
#include "browser/PropertyTexts.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "property_sets_title.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject level(const char* kind, const char* owner, const char* name) {
  return {{QStringLiteral("level"), QLatin1String(kind)},
          {QStringLiteral("owner"), QLatin1String(owner)},
          {QStringLiteral("name"), QLatin1String(name)}};
}

} // namespace

int propertySetsTitleTests() {
  const QJsonObject component = level("component", "C1", "ISO 4017 M5x20");
  const QJsonObject occurrence = level("occurrence", "O1", "ISO 4017 M5x20:1");
  const QJsonObject body = level("body", "F2.b0", "Body1");
  CHECK(mitcad::propertySetsTitle(QJsonArray{component}) == QStringLiteral("Property Sets of ISO 4017 M5x20"));
  CHECK(mitcad::propertySetsTitle(QJsonArray{occurrence, component}) ==
        QStringLiteral("Property Sets of ISO 4017 M5x20:1"));
  CHECK(mitcad::propertySetsTitle(QJsonArray{body, occurrence, component}) ==
        QStringLiteral("Property Sets of Body1 in ISO 4017 M5x20:1"));
  CHECK(mitcad::propertySetsTitle(QJsonArray{body, level("component", "C0", "Root")}) ==
        QStringLiteral("Property Sets of Body1 in Root"));
  return failures;
}
MITCAD_UNIT_TEST(propertySetsTitleTests);
