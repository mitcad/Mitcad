// SPDX-License-Identifier: MIT
// A cut list's timber sections (mitcad#3372, build/TimberSections.hpp): a
// list with US lumber by its name (2x4) has a Nominal header with no unit,
// the 2x4 as its name and a metric row as "48 × 98 mm"; a list of metric
// rows only keeps "Nominal (mm)" and "48 × 98". The spaces are nonbreaking
// (mitcad#7793).
#include "UnitTests.hpp"
#include "build/TimberSections.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "timber_sections.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject row(const QJsonObject& nominal) {
  return {{QStringLiteral("kind"), QStringLiteral("timber")}, {QStringLiteral("nominal"), nominal}};
}

} // namespace

int timberSectionsTests() {
  using namespace mitcad::build;
  const QJsonObject lumber{{QStringLiteral("width"), 101.6}, {QStringLiteral("height"), 50.8},
                           {QStringLiteral("name"), QStringLiteral("2x4")}};
  const QJsonObject metric{{QStringLiteral("width"), 98}, {QStringLiteral("height"), 48}};
  // Mixed: no unit in the header, the name as it is, the size with its unit.
  const QJsonArray mixed{row(lumber), row(metric)};
  CHECK(namedNominals(mixed));
  CHECK(nominalHeader(true) == QStringLiteral("Nominal"));
  CHECK(sectionText(lumber, true) == QStringLiteral("2x4"));
  CHECK(sectionText(metric, true) == QStringLiteral("48\u00a0×\u00a098\u00a0mm"));
  // Metric only: as before.
  const QJsonArray metricOnly{row(metric), row(QJsonObject())};
  CHECK(!namedNominals(metricOnly));
  CHECK(nominalHeader(false) == QStringLiteral("Nominal (mm)"));
  CHECK(sectionText(metric) == QStringLiteral("48\u00a0×\u00a098"));
  // No section: an empty cell.
  CHECK(sectionText(QJsonObject(), true).isEmpty());
  CHECK(!namedNominals(QJsonArray()));
  return failures;
}
MITCAD_UNIT_TEST(timberSectionsTests);
