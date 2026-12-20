// SPDX-License-Identifier: MIT
// A drawing view of a Display State (mitcad#5547): its Shows list checks
// the rows of the bodies the state shows (displayStateRows), from the
// `instances` query's answer with `display_state`; in a drawing of the root
// by the whole path, in a drawing of a subassembly by the path from where
// the subassembly is first placed, bodies outside it left out; paths given
// as "O1/O4" or as a list of uids read alike.
#include "UnitTests.hpp"
#include "drawings/DrawingTools.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QSet>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "display_state_rows_5547.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::drawings::displayStateRows;

QJsonObject placed(const char* body, const QJsonValue& path, const char* component) {
  return QJsonObject{{QStringLiteral("body"), QString::fromLatin1(body)},
                     {QStringLiteral("path"), path},
                     {QStringLiteral("component"), QString::fromLatin1(component)}};
}

// The root's drawing: the paths as they are, the root's own bodies with
// none.
void rootDrawing() {
  const QJsonArray state{placed("F1.b0", QString(), "C0"), placed("F5.b0", QStringLiteral("O1/O2"), "C3")};
  const QSet<QString> rows = displayStateRows(QStringLiteral("C0"), state, QJsonArray());
  CHECK(rows.size() == 2);
  CHECK(rows.contains(QStringLiteral("F1.b0@")));
  CHECK(rows.contains(QStringLiteral("F5.b0@O1/O2")));
  // No component named: the root too.
  CHECK(displayStateRows(QString(), state, QJsonArray()) == rows);
}

// A subassembly's drawing: from where it is placed first (its own bodies'
// path in the answer with `hidden`), bodies outside it left out.
void subassemblyDrawing() {
  const QJsonArray all{placed("F1.b0", QString(), "C0"), placed("F3.b0", QStringLiteral("O1"), "C2"),
                       placed("F5.b0", QStringLiteral("O1/O2"), "C3"), placed("F3.b0", QStringLiteral("O4"), "C2")};
  const QJsonArray state{placed("F1.b0", QString(), "C0"), placed("F3.b0", QStringLiteral("O1"), "C2"),
                         placed("F5.b0", QJsonArray{QStringLiteral("O1"), QStringLiteral("O2")}, "C3"),
                         placed("F3.b0", QStringLiteral("O4"), "C2")};
  const QSet<QString> rows = displayStateRows(QStringLiteral("C2"), state, all);
  CHECK(rows.size() == 2);
  CHECK(rows.contains(QStringLiteral("F3.b0@")));
  CHECK(rows.contains(QStringLiteral("F5.b0@O2")));
  CHECK(!rows.contains(QStringLiteral("F1.b0@")));
  // A body the state hides is not checked.
  const QJsonArray hiding{placed("F3.b0", QStringLiteral("O1"), "C2")};
  CHECK(displayStateRows(QStringLiteral("C2"), hiding, all) == QSet<QString>{QStringLiteral("F3.b0@")});
}

} // namespace

int displayStateRows5547Tests() {
  failures = 0;
  rootDrawing();
  subassemblyDrawing();
  return failures;
}
MITCAD_UNIT_TEST(displayStateRows5547Tests);
