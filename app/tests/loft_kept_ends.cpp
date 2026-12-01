// SPDX-License-Identifier: MIT
// An edited loft's ends keep what the Loft and Surface Loft panels do not
// show (mitcad#2885): the panel's load keeps each end of the definition
// (keepLoftEnd) and addLoftEnds adds the kept end's other keys to the end
// it writes from its inputs (addKeptLoftEnd). A Direction end's
// `"fit": "quarters"` (the `.f3d` import's, mitcad#2794) thus stays when
// another input is edited, and goes with a changed condition; a new loft
// has none, and the panel's own inputs win over the kept values.
#include "UnitTests.hpp"
#include "commands/LoftEnds.hpp"
#include "framework/Command.hpp"

#include <cstdio>

#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "loft_kept_ends.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandState;
using namespace mitcad::cmd;

const QString kStart = QStringLiteral("start_condition");
const QString kEnd = QStringLiteral("end_condition");

// The end the panel writes from its inputs (addLoftEnds), before the kept
// keys.
QJsonObject panelEnd(const QString& type, const QString& weight, const QString& angle = QString()) {
  QJsonObject end{{QStringLiteral("type"), type}, {QStringLiteral("weight"), weight}};
  if (!angle.isEmpty()) {
    end.insert(QStringLiteral("angle"), angle);
  }
  return end;
}

// The imported loft's fitted Direction start.
QJsonObject importedStart() {
  return QJsonObject{{QStringLiteral("type"), QStringLiteral("direction")},
                     {QStringLiteral("angle"), 0},
                     {QStringLiteral("weight"), 1},
                     {QStringLiteral("fit"), QStringLiteral("quarters")}};
}

void editedTests() {
  // Loaded, the weight edited to 1.5: the fit stays, the panel's weight
  // and angle are written.
  CommandState state;
  keepLoftEnd(state, kStart, importedStart());
  keepLoftEnd(state, kEnd, QJsonObject{});
  QJsonObject start = panelEnd(QStringLiteral("direction"), QStringLiteral("1.5"), QStringLiteral("0 deg"));
  addKeptLoftEnd(start, state, kStart);
  CHECK(start.value(QStringLiteral("fit")).toString() == QStringLiteral("quarters"));
  CHECK(start.value(QStringLiteral("weight")).toString() == QStringLiteral("1.5"));
  CHECK(start.value(QStringLiteral("angle")).toString() == QStringLiteral("0 deg"));
  CHECK(start.value(QStringLiteral("type")).toString() == QStringLiteral("direction"));
  CHECK(start.size() == 4);
  // The free end chosen Direction: nothing was kept there.
  QJsonObject end = panelEnd(QStringLiteral("direction"), QStringLiteral("1"), QStringLiteral("0 deg"));
  addKeptLoftEnd(end, state, kEnd);
  CHECK(!end.contains(QStringLiteral("fit")));
  CHECK(end.size() == 3);
}

void changedConditionTests() {
  // The start changed to Perpendicular to Face: the fit goes.
  CommandState state;
  keepLoftEnd(state, kStart, importedStart());
  QJsonObject start = panelEnd(QStringLiteral("perpendicular"), QStringLiteral("1"));
  addKeptLoftEnd(start, state, kStart);
  CHECK(!start.contains(QStringLiteral("fit")));
  CHECK(start.size() == 2);
  // Back to Direction: the end is the edited loft's again.
  QJsonObject again = panelEnd(QStringLiteral("direction"), QStringLiteral("1"), QStringLiteral("0 deg"));
  addKeptLoftEnd(again, state, kStart);
  CHECK(again.value(QStringLiteral("fit")).toString() == QStringLiteral("quarters"));
}

void panelKeysTests() {
  // A Perpendicular to Face end's face cleared in the panel stays cleared:
  // the kept face is the panel's input, not a hidden key.
  CommandState state;
  keepLoftEnd(state, kEnd,
              QJsonObject{{QStringLiteral("type"), QStringLiteral("perpendicular")},
                          {QStringLiteral("weight"), 2},
                          {QStringLiteral("face"), QJsonObject{{QStringLiteral("body"), QStringLiteral("F1.b0")},
                                                               {QStringLiteral("face"), QStringLiteral("F1:end")}}}});
  QJsonObject end = panelEnd(QStringLiteral("perpendicular"), QStringLiteral("2"));
  addKeptLoftEnd(end, state, kEnd);
  CHECK(!end.contains(QStringLiteral("face")));
  CHECK(end.value(QStringLiteral("weight")).toString() == QStringLiteral("2"));
}

void newLoftTests() {
  // A new loft: nothing kept, nothing added.
  const CommandState state;
  QJsonObject start = panelEnd(QStringLiteral("direction"), QStringLiteral("1"), QStringLiteral("0 deg"));
  addKeptLoftEnd(start, state, kStart);
  CHECK(!start.contains(QStringLiteral("fit")));
  CHECK(start.size() == 3);
}

} // namespace

int loftKeptEndsTests() {
  failures = 0;
  editedTests();
  changedConditionTests();
  panelKeysTests();
  newLoftTests();
  return failures;
}
MITCAD_UNIT_TEST(loftKeptEndsTests);
