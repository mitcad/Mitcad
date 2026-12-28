// SPDX-License-Identifier: MIT
// The design's CAM in the Version History window's comparison
// (mitcad#7223): the section with its setups and what differs in them,
// its words given to the interface language, and the lines that select a
// row of the Browser.
#include "UnitTests.hpp"
#include "files/VersionComparison.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& detail = QString()) {
  if (!condition) {
    std::fprintf(stderr, "version_comparison_cam.cpp:%d: check failed: %s %s\n", line, expression,
                 qPrintable(detail));
    ++failures;
  }
}

#define CHECK_FOR(expr, detail) check((expr), #expr, __LINE__, (detail))

// As core/model-diff writes it for a person (`DesignDiff::to_plain_text`,
// its tests: core/model-tests/files-designs, diff_cam_7223_tests.rs).
const char* const kComparison = "Summary: CNC operations added: 1, CNC operations changed: 1\n"
                                "CNC:\n"
                                "  Setup 1:\n"
                                "    Pocket 2: Feed 800 mm/min -> 1000 mm/min; Geometry changed\n"
                                "    Drill 1: added after Pocket 2\n"
                                "    Face 1: deleted\n"
                                "    Plates (toolpath pattern): Copies 2 -> 3\n"
                                "  Setup 2: renamed from Setup 3\n"
                                "  Mill (machine): added\n";

const char* const kCam = R"({
  "setups": [
    {"cam_setup": 1, "kind": "modified", "name": "Setup 1", "items": [
      {"cam_operation": 3, "kind": "modified", "name": "Pocket 2",
       "fields": [{"field": "feed", "label": "Feed"}, {"field": "geometry", "label": "Geometry"}]},
      {"cam_operation": 4, "kind": "added", "name": "Drill 1"},
      {"cam_operation": 2, "kind": "deleted", "name": "Face 1"},
      {"cam_pattern": 3, "kind": "modified", "name": "Plates", "fields": [{"field": "count", "label": "Copies"}]}
    ]},
    {"cam_setup": 5, "kind": "modified", "name": "Setup 2"}
  ],
  "machines": [{"cam_machine": "Mill", "kind": "added", "name": "Mill"}]
})";

} // namespace

int versionComparisonCamTests() {
  using mitcad::CamComparisonLine;
  using mitcad::camComparisonLines;
  using mitcad::shownVersionComparison;
  using mitcad::withCamLabels;
  failures = 0;
  const QString english = QString::fromLatin1(kComparison);
  const QJsonObject cam = QJsonDocument::fromJson(kCam).object();
  // Which parts reach the model's messages: none of the CAM's fields.
  QStringList asked;
  const mitcad::ModelText model = withCamLabels(cam, [&asked](const QString& part) {
    asked << part;
    return part;
  });
  // English: as it was, the headings and the names with what they are too.
  const QString shown = shownVersionComparison(english, model);
  CHECK_FOR(shown == english, shown);
  CHECK_FOR(!asked.contains(QStringLiteral("Feed 800 mm/min -> 1000 mm/min")), asked.join(QLatin1Char('|')));
  CHECK_FOR(!asked.contains(QStringLiteral("Copies 2 -> 3")), asked.join(QLatin1Char('|')));

  // The lines of what the Browser still may have, with the window's own
  // heading above the text or not.
  const QVector<CamComparisonLine> lines = camComparisonLines(english, cam);
  QStringList found;
  for (const CamComparisonLine& line : lines) {
    found << QStringLiteral("%1 %2 %3").arg(line.line).arg(line.name, line.target.keys().join(QLatin1Char(',')));
  }
  const QStringList expected{QStringLiteral("2 Setup 1 cam_setup"), QStringLiteral("3 Pocket 2 cam_operation"),
                             QStringLiteral("4 Drill 1 cam_operation"), QStringLiteral("6 Plates cam_pattern"),
                             QStringLiteral("7 Setup 2 cam_setup")};
  CHECK_FOR(found == expected, found.join(QLatin1Char('|')));
  const QVector<CamComparisonLine> below = camComparisonLines(QStringLiteral("Changes:\n") + english, cam);
  CHECK_FOR(below.size() == lines.size() && below.first().line == 3, QString::number(below.size()));
  CHECK_FOR(camComparisonLines(english, QJsonObject()).isEmpty(), QString());
  CHECK_FOR(camComparisonLines(QStringLiteral("No differences\n"), cam).isEmpty(), QString());
  return failures;
}
MITCAD_UNIT_TEST(versionComparisonCamTests);
