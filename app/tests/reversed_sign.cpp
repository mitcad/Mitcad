// SPDX-License-Identifier: MIT
// Extrude's Flip Start Offset (mitcad#3416, GitHub mitcad/Mitcad#1148): a
// value field's sign reversed in its expression's text. A number keeps its
// unit and zero stays; a formula keeps its parameters; a second reversal
// gives the first text back; on a command state the text and the
// expression change and the value waits to be evaluated again.
#include "UnitTests.hpp"
#include "commands/ReversedSign.hpp"
#include "framework/Command.hpp"

#include <cmath>
#include <cstdio>

#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "reversed_sign.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::cmd::reversedSign;
using mitcad::cmd::reverseValueSign;

void numberTests() {
  // The reported case: -10 mm and back.
  CHECK(reversedSign(QStringLiteral("-10 mm")) == QStringLiteral("10 mm"));
  CHECK(reversedSign(QStringLiteral("10 mm")) == QStringLiteral("-10 mm"));
  // Units, decimals, a bare number, a plus sign.
  CHECK(reversedSign(QStringLiteral("0.5 in")) == QStringLiteral("-0.5 in"));
  CHECK(reversedSign(QStringLiteral("-.25 cm")) == QStringLiteral(".25 cm"));
  CHECK(reversedSign(QStringLiteral("12")) == QStringLiteral("-12"));
  CHECK(reversedSign(QStringLiteral("+3 mm")) == QStringLiteral("-3 mm"));
  CHECK(reversedSign(QStringLiteral("  -4 mm  ")) == QStringLiteral("4 mm"));
  // Zero has no other side.
  CHECK(reversedSign(QStringLiteral("0 mm")) == QStringLiteral("0 mm"));
  CHECK(reversedSign(QStringLiteral("0")) == QStringLiteral("0"));
  CHECK(reversedSign(QStringLiteral("-0.0 mm")) == QStringLiteral("-0.0 mm"));
  // Nothing typed stays nothing.
  CHECK(reversedSign(QString()).isEmpty());
}

void formulaTests() {
  // A parameter's name.
  CHECK(reversedSign(QStringLiteral("depth")) == QStringLiteral("-depth"));
  CHECK(reversedSign(QStringLiteral("-depth")) == QStringLiteral("depth"));
  // A formula, whole, and unwrapped again.
  CHECK(reversedSign(QStringLiteral("2 * depth")) == QStringLiteral("-(2 * depth)"));
  CHECK(reversedSign(QStringLiteral("-(2 * depth)")) == QStringLiteral("2 * depth"));
  CHECK(reversedSign(QStringLiteral("10 mm + depth")) == QStringLiteral("-(10 mm + depth)"));
  CHECK(reversedSign(QStringLiteral("-depth * 2")) == QStringLiteral("-(-depth * 2)"));
  // Brackets that do not hold the whole formula are not one formula.
  CHECK(reversedSign(QStringLiteral("-(a) * (b)")) == QStringLiteral("-(-(a) * (b))"));
  CHECK(reversedSign(QStringLiteral("-(-(a) * (b))")) == QStringLiteral("-(a) * (b)"));
  // A name typed for the field's parameter keeps it.
  CHECK(reversedSign(QStringLiteral("d31 = -10 mm")) == QStringLiteral("d31 = 10 mm"));
  CHECK(reversedSign(QStringLiteral("d31 = 2 * depth")) == QStringLiteral("d31 = -(2 * depth)"));
}

void roundTripTests() {
  // Each text twice reversed is itself again.
  const QStringList texts = {QStringLiteral("-10 mm"),       QStringLiteral("10 mm"),
                             QStringLiteral("depth"),        QStringLiteral("-depth"),
                             QStringLiteral("2 * depth"),    QStringLiteral("-(2 * depth)"),
                             QStringLiteral("-depth * 2"),   QStringLiteral("(depth + 1 mm) / 2"),
                             QStringLiteral("-(a) * (b)"),   QStringLiteral("d31 = depth - 3 mm"),
                             QStringLiteral("1e-3 m"),       QStringLiteral("0 mm")};
  for (const QString& text : texts) {
    const bool same = reversedSign(reversedSign(text)) == text;
    if (!same) {
      std::fprintf(stderr, "  twice reversed: \"%s\" -> \"%s\" -> \"%s\"\n", qPrintable(text),
                   qPrintable(reversedSign(text)), qPrintable(reversedSign(reversedSign(text))));
    }
    CHECK(same);
  }
}

void stateTests() {
  const QString key = QStringLiteral("start_offset");
  // An evaluated -10 mm: reversed, to be evaluated again.
  mitcad::CommandState state;
  state.setText(key, QStringLiteral("-10 mm"));
  state.setExpression(key, QStringLiteral("-10 mm"));
  state.setValue(key, -10.0);
  CHECK(reverseValueSign(state, key));
  CHECK(state.text(key) == QStringLiteral("10 mm"));
  CHECK(state.expression(key) == QStringLiteral("10 mm"));
  CHECK(std::isnan(state.value(key)));
  // Evaluated again (as the session does), and reversed once more.
  state.setValue(key, 10.0);
  CHECK(reverseValueSign(state, key));
  CHECK(state.text(key) == QStringLiteral("-10 mm"));

  // A formula keeps its parameter.
  mitcad::CommandState formula;
  formula.setText(key, QStringLiteral("2 * depth"));
  formula.setValue(key, 10.0);
  CHECK(reverseValueSign(formula, key));
  CHECK(formula.text(key) == QStringLiteral("-(2 * depth)"));
  CHECK(formula.expression(key) == QStringLiteral("-(2 * depth)"));

  // Zero and an invalid text are left as they are.
  mitcad::CommandState zero;
  zero.setText(key, QStringLiteral("0 mm"));
  zero.setValue(key, 0.0);
  CHECK(!reverseValueSign(zero, key));
  CHECK(zero.text(key) == QStringLiteral("0 mm"));
  CHECK(zero.value(key) == 0.0);
  mitcad::CommandState invalid;
  invalid.setText(key, QStringLiteral("2 *"));
  CHECK(!reverseValueSign(invalid, key));
  CHECK(invalid.text(key) == QStringLiteral("2 *"));
}

// Extrude's Distance when Extent leaves it for All or To Next (mitcad#4566,
// GitHub mitcad/Mitcad#1595): a negative distance becomes positive with
// Flip toggled, Flip off or on, a linked one keeps its parameter, and a
// round trip toggles once each way.
void carryTests() {
  using mitcad::cmd::carrySignIntoFlip;
  const QString key = QStringLiteral("distance");
  const QString flip = QStringLiteral("flip");
  // The reported case: -19.4 mm, Flip off.
  mitcad::CommandState state;
  state.setText(key, QStringLiteral("-19.4 mm"));
  state.setExpression(key, QStringLiteral("-19.4 mm"));
  state.setValue(key, -19.4);
  CHECK(carrySignIntoFlip(state, key, flip));
  CHECK(state.text(key) == QStringLiteral("19.4 mm"));
  CHECK(state.expression(key) == QStringLiteral("19.4 mm"));
  CHECK(state.value(key) == 19.4);
  CHECK(state.checked(flip));
  // Positive now: a second change of Extent keeps it as it is.
  CHECK(!carrySignIntoFlip(state, key, flip));
  CHECK(state.text(key) == QStringLiteral("19.4 mm"));
  CHECK(state.checked(flip));

  // Flip on at first: turned off.
  mitcad::CommandState flipped;
  flipped.setText(key, QStringLiteral("-5 mm"));
  flipped.setValue(key, -5.0);
  flipped.setChecked(flip, true);
  CHECK(carrySignIntoFlip(flipped, key, flip));
  CHECK(flipped.text(key) == QStringLiteral("5 mm"));
  CHECK(!flipped.checked(flip));

  // A linked distance keeps its parameter: "-depth" (depth 8) gives
  // "depth", "2 * depth" (depth -4) gives "-(2 * depth)".
  mitcad::CommandState linked;
  linked.setText(key, QStringLiteral("-depth"));
  linked.setValue(key, -8.0);
  CHECK(carrySignIntoFlip(linked, key, flip));
  CHECK(linked.text(key) == QStringLiteral("depth"));
  CHECK(linked.expression(key) == QStringLiteral("depth"));
  CHECK(linked.value(key) == 8.0);
  CHECK(linked.checked(flip));
  mitcad::CommandState formula;
  formula.setText(key, QStringLiteral("2 * depth"));
  formula.setValue(key, -8.0);
  CHECK(carrySignIntoFlip(formula, key, flip));
  CHECK(formula.text(key) == QStringLiteral("-(2 * depth)"));
  CHECK(formula.checked(flip));

  // Positive, zero and invalid values change nothing.
  mitcad::CommandState positive;
  positive.setText(key, QStringLiteral("5 mm"));
  positive.setValue(key, 5.0);
  CHECK(!carrySignIntoFlip(positive, key, flip));
  CHECK(positive.text(key) == QStringLiteral("5 mm"));
  CHECK(!positive.checked(flip));
  mitcad::CommandState zero;
  zero.setText(key, QStringLiteral("0 mm"));
  zero.setValue(key, 0.0);
  CHECK(!carrySignIntoFlip(zero, key, flip));
  CHECK(!zero.checked(flip));
  mitcad::CommandState invalid;
  invalid.setText(key, QStringLiteral("2 *"));
  CHECK(!carrySignIntoFlip(invalid, key, flip));
  CHECK(!invalid.checked(flip));
}

} // namespace

int reversedSignTests() {
  failures = 0;
  numberTests();
  formulaTests();
  roundTripTests();
  stateTests();
  carryTests();
  return failures;
}
MITCAD_UNIT_TEST(reversedSignTests);
