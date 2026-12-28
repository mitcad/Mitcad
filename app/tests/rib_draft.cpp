// SPDX-License-Identifier: MIT
// The Rib's and Web's Draft Angle (mitcad#2102): the definition's
// `draft_angle` written only when it is not 0 (an expression not yet
// evaluated as it is), so that a rib or web without a draft is saved as
// before it.
#include "UnitTests.hpp"
#include "commands/RibDraft.hpp"
#include "framework/Command.hpp"

#include <cstdio>
#include <limits>

#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "rib_draft.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandState;
using namespace mitcad::cmd;

const QString kDraft = QStringLiteral("draft_angle");

void writeTests() {
  const double degree = 3.14159265358979323846 / 180.0;
  // 0 (the default): nothing written, also where an edited definition had
  // an angle.
  CommandState state;
  state.setText(kDraft, QStringLiteral("0 deg"));
  state.setValue(kDraft, 0.0);
  QJsonObject def{{QStringLiteral("type"), QStringLiteral("rib")}, {kDraft, QStringLiteral("2 deg")}};
  writeRibDraft(state, def);
  CHECK(!def.contains(kDraft));
  CHECK(def.size() == 1);
  // An angle: its expression.
  state.setText(kDraft, QStringLiteral("1.5 deg"));
  state.setValue(kDraft, 1.5 * degree);
  writeRibDraft(state, def);
  CHECK(def.value(kDraft).toString() == QStringLiteral("1.5 deg"));
  // A negative one too.
  state.setText(kDraft, QStringLiteral("-2 deg"));
  state.setValue(kDraft, -2.0 * degree);
  writeRibDraft(state, def);
  CHECK(def.value(kDraft).toString() == QStringLiteral("-2 deg"));
  // An expression not yet evaluated goes as it is, for the model to read.
  state.setText(kDraft, QStringLiteral("draft"));
  state.setValue(kDraft, std::numeric_limits<double>::quiet_NaN());
  writeRibDraft(state, def);
  CHECK(def.value(kDraft).toString() == QStringLiteral("draft"));
  // Empty: nothing.
  state.setText(kDraft, QString());
  writeRibDraft(state, def);
  CHECK(!def.contains(kDraft));
}

} // namespace

int ribDraftTests() {
  failures = 0;
  writeTests();
  return failures;
}
MITCAD_UNIT_TEST(ribDraftTests);
