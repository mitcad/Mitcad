// SPDX-License-Identifier: MIT
// The Browser's CAM rows as the design's services name them (mitcad#7223).
#include "UnitTests.hpp"
#include "browser/CamRows.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_rows.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int camRowsTests() {
  using mitcad::CamRow;
  using mitcad::camRowOf;
  using mitcad::camRowTarget;
  failures = 0;
  const QJsonArray setups =
      QJsonDocument::fromJson(R"([
        {"id": 1, "name": "Top", "operations": [{"id": 2, "name": "Pocket 1"}, {"id": 3, "name": "Drill 1"}]},
        {"id": 4, "name": "Bottom",
         "operations": [{"id": 5, "name": "Face 1"}, {"id": 6, "name": "Slot 1"}, {"id": 7, "name": "Slot 2"}],
         "patterns": [{"name": "Plates", "operations": [6, 7]}]}
      ])").array();
  const auto target = [](const char* key, int id) { return QJsonObject{{QLatin1String(key), id}}; };

  const CamRow setup = camRowOf(target("cam_setup", 4), setups);
  CHECK(setup.kind == CamRow::Kind::Setup && setup.uid == QLatin1String("4") && setup.name == QLatin1String("Bottom"));
  const CamRow operation = camRowOf(target("cam_operation", 3), setups);
  CHECK(operation.kind == CamRow::Kind::Operation && operation.name == QLatin1String("Drill 1"));
  // A pattern by any of its operations.
  const CamRow pattern = camRowOf(target("cam_pattern", 7), setups);
  CHECK(pattern.kind == CamRow::Kind::Pattern && pattern.uid == QLatin1String("4:0") &&
        pattern.name == QLatin1String("Plates"));
  // Deleted, another kind's id, no CAM target.
  CHECK(!camRowOf(target("cam_operation", 9), setups).isValid());
  CHECK(!camRowOf(target("cam_setup", 3), setups).isValid());
  CHECK(!camRowOf(target("cam_pattern", 5), setups).isValid());
  CHECK(!camRowOf(QJsonObject{{QStringLiteral("feature"), QStringLiteral("F1")}}, setups).isValid());

  // The comments' marks: a row's comments under each other, a deleted
  // operation's and a feature's on no row.
  const QVector<mitcad::CamRowNote> notes = mitcad::camRowNotes(
      {{target("cam_operation", 3), QStringLiteral("Peck deeper")},
       {QJsonObject{{QStringLiteral("feature"), QStringLiteral("F1")}}, QStringLiteral("A hole")},
       {target("cam_pattern", 6), QStringLiteral("Two plates")},
       {target("cam_operation", 9), QStringLiteral("Gone")},
       {target("cam_operation", 3), QStringLiteral("Or a new drill")}},
      setups);
  CHECK(notes.size() == 2);
  if (notes.size() == 2) {
    CHECK(notes.at(0).row.name == QLatin1String("Drill 1") &&
          notes.at(0).text == QLatin1String("Peck deeper\nOr a new drill"));
    CHECK(notes.at(1).row.kind == CamRow::Kind::Pattern && notes.at(1).row.uid == QLatin1String("4:0"));
  }

  CHECK(camRowTarget(CamRow::Kind::Setup, QStringLiteral("1"), setups) == target("cam_setup", 1));
  CHECK(camRowTarget(CamRow::Kind::Operation, QStringLiteral("5"), setups) == target("cam_operation", 5));
  CHECK(camRowTarget(CamRow::Kind::Pattern, QStringLiteral("4:0"), setups) == target("cam_pattern", 6));
  CHECK(camRowTarget(CamRow::Kind::Pattern, QStringLiteral("4:1"), setups).isEmpty());
  CHECK(camRowTarget(CamRow::Kind::Operation, QStringLiteral("9"), setups).isEmpty());
  return failures;
}
MITCAD_UNIT_TEST(camRowsTests);
