// SPDX-License-Identifier: MIT
// A strength study's load cases and a case's reactions (mitcad#6149,
// simulate/LoadCases.hpp): a new load joined to every case or to one with
// the factor 1, a case's loads in one line, and a solved case's supports,
// their sum and the loads' sum as a table in the design's units.
#include "UnitTests.hpp"
#include "simulate/LoadCases.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "load_cases.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::simulate;

QJsonArray list(const char* json) { return QJsonDocument::fromJson(QByteArray(json)).array(); }

QJsonObject object(const char* json) { return QJsonDocument::fromJson(QByteArray(json)).object(); }

void caseTests() {
  const QJsonArray cases = list(R"([{"name": "Working", "loads": [["Push", 1]]}, {"name": "Limit", "loads": []}])");
  CHECK(casesWithLoad(cases, QStringLiteral("Spin"), everyLoadCase()) ==
        list(R"([{"name": "Working", "loads": [["Push", 1], ["Spin", 1]]}, {"name": "Limit", "loads": [["Spin", 1]]}])"));
  CHECK(casesWithLoad(cases, QStringLiteral("Spin"), oneLoadCase(QStringLiteral("Limit"))) ==
        list(R"([{"name": "Working", "loads": [["Push", 1]]}, {"name": "Limit", "loads": [["Spin", 1]]}])"));
  // A case called as the choice of every case is still one case.
  const QJsonArray all = list(R"([{"name": "all", "loads": []}, {"name": "Other", "loads": []}])");
  CHECK(casesWithLoad(all, QStringLiteral("Spin"), oneLoadCase(QStringLiteral("all"))) ==
        list(R"([{"name": "all", "loads": [["Spin", 1]]}, {"name": "Other", "loads": []}])"));
  CHECK(casesWithLoad(QJsonArray(), QStringLiteral("Spin"), everyLoadCase()).isEmpty());

  CHECK(loadCaseLoads(object(R"({"loads": [["Push", 1.5], ["Spin", 1], ["Wind", -0.25]]})")) ==
        QStringLiteral("Push × 1.5, Spin, Wind × -0.25"));
  CHECK(loadCaseLoads(object(R"({"loads": []})")) == QStringLiteral("no loads"));
  // A point mass is in every case without being listed (mitcad#6151).
  CHECK(!inLoadCases(object(R"({"name": "Motor", "type": "point_mass"})")));
  CHECK(inLoadCases(object(R"({"name": "Push", "type": "force"})")));
  CHECK(factorText(1.0) == QStringLiteral("1"));
  CHECK(factorText(1.35) == QStringLiteral("1.35"));
}

void reactionTests() {
  const QJsonObject solved = object(R"({
    "reactions": [{"support": "Wall", "force": [0, 0, 60], "moment": [300, -6000, 0]},
                  {"support": "Foot", "force": [-0.001, 0, 40], "moment": [200, -1000, 0]}],
    "reactions_sum": {"force": [-0.001, 0, 100], "moment": [500, -7000, 0]},
    "applied": {"force": [0, 0, -100], "moment": [-500, 7000, 0]}})");
  const mitcad::NoteTable table = reactionsTable(solved, unitsFor(QStringLiteral("mm")));
  CHECK(table.columns == QStringList({QStringLiteral("Force X (N)"), QStringLiteral("Force Y (N)"),
                                      QStringLiteral("Force Z (N)"), QStringLiteral("Moment X (N·mm)"),
                                      QStringLiteral("Moment Y (N·mm)"), QStringLiteral("Moment Z (N·mm)")}));
  CHECK(table.lines.size() == 4);
  if (table.lines.size() == 4) {
    CHECK(table.lines[0].name == QStringLiteral("Wall"));
    CHECK(table.lines[0].cells == QStringList({QStringLiteral("0.0"), QStringLiteral("0.0"), QStringLiteral("60.0"),
                                               QStringLiteral("300"), QStringLiteral("-6000"), QStringLiteral("0")}));
    // No minus before a value that rounds to zero.
    CHECK(table.lines[1].cells.first() == QStringLiteral("0.0"));
    CHECK(table.lines[2].name == QStringLiteral("Sum of the reactions"));
    CHECK(table.lines[2].cells.at(2) == QStringLiteral("100.0"));
    CHECK(table.lines[3].name == QStringLiteral("Sum of the loads"));
    CHECK(table.lines[3].cells.at(2) == QStringLiteral("-100.0"));
  }
  // An inch design: 100 N are 22.48 lbf.
  const mitcad::NoteTable inch = reactionsTable(solved, unitsFor(QStringLiteral("in")));
  CHECK(inch.columns.value(2) == QStringLiteral("Force Z (lbf)"));
  CHECK(inch.lines.size() == 4 && inch.lines[2].cells.at(2) == QStringLiteral("22.48"));
  // A mode's shape has neither sum: no table.
  CHECK(reactionsTable(object(R"({"reactions": []})"), unitsFor(QStringLiteral("mm"))).isEmpty());
}

} // namespace

int loadCasesTests() {
  failures = 0;
  const QLocale before;
  QLocale::setDefault(QLocale::c());
  caseTests();
  reactionTests();
  QLocale::setDefault(before);
  return failures;
}

MITCAD_UNIT_TEST(loadCasesTests);
