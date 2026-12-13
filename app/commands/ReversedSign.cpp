// SPDX-License-Identifier: MIT
// A value field's sign reversed in its expression's text (mitcad#3416);
// see ReversedSign.hpp.
#include "ReversedSign.hpp"

#include <cmath>
#include <limits>

#include <QRegularExpression>

#include "../framework/Command.hpp"

namespace mitcad::cmd {
namespace {

// The index of the bracket that closes the one at `open`; -1 when none.
qsizetype closingBracket(const QString& text, qsizetype open) {
  int depth = 0;
  for (qsizetype i = open; i < text.size(); ++i) {
    if (text.at(i) == QLatin1Char('(')) {
      ++depth;
    } else if (text.at(i) == QLatin1Char(')')) {
      --depth;
      if (depth == 0) {
        return i;
      }
    }
  }
  return -1;
}

} // namespace

QString reversedSign(const QString& expression) {
  const QString text = expression.trimmed();
  if (text.isEmpty()) {
    return expression;
  }
  // `name = value` names the field's parameter (mitcad#231): the value's
  // sign only.
  static const QRegularExpression named(QStringLiteral(R"(^(\w+\s*=(?!=)\s*)(.*)$)"),
                                        QRegularExpression::UseUnicodePropertiesOption);
  if (const QRegularExpressionMatch match = named.match(text); match.hasMatch()) {
    const QString value = match.captured(2);
    return value.trimmed().isEmpty() ? text : match.captured(1) + reversedSign(value);
  }
  // A number with its unit: its sign turned (as CommandSupport's negated),
  // zero left as it is.
  static const QRegularExpression number(QStringLiteral(R"(^([-+]?)\s*(\d+\.?\d*|\.\d+)(.*)$)"));
  static const QRegularExpression operators(QStringLiteral("[-+*/^()]"));
  if (const QRegularExpressionMatch match = number.match(text);
      match.hasMatch() && !match.captured(3).contains(operators)) {
    if (match.captured(2).toDouble() == 0.0) {
      return text;
    }
    return (match.captured(1) == QStringLiteral("-") ? QString() : QStringLiteral("-")) + match.captured(2) +
           match.captured(3);
  }
  // `-(formula)`: the formula again, as the reversal below wrote it.
  if (text.startsWith(QLatin1Char('-'))) {
    const QString rest = text.mid(1).trimmed();
    if (rest.startsWith(QLatin1Char('(')) && closingBracket(rest, 0) == rest.size() - 1) {
      return rest.mid(1, rest.size() - 2).trimmed();
    }
  }
  // A parameter's name, with a minus or without.
  static const QRegularExpression name(QStringLiteral(R"(^(-?)\s*([^\W\d]\w*)$)"),
                                       QRegularExpression::UseUnicodePropertiesOption);
  if (const QRegularExpressionMatch match = name.match(text); match.hasMatch()) {
    return match.captured(1).isEmpty() ? QStringLiteral("-") + match.captured(2) : match.captured(2);
  }
  // Any other formula, whole.
  return QStringLiteral("-(%1)").arg(text);
}

bool reverseValueSign(CommandState& state, const QString& key) {
  const double value = state.value(key);
  // Zero has no side to change to; an invalid text is the user's to mend.
  if (!std::isfinite(value) || value == 0.0) {
    return false;
  }
  const QString text = state.text(key);
  const QString reversed = reversedSign(text);
  if (reversed.trimmed() == text.trimmed()) {
    return false;
  }
  // The expression read before the text changes: without one of its own
  // the state gives the text as its expression.
  const QString expression = reversedSign(state.expression(key));
  state.setText(key, reversed);
  state.setExpression(key, expression);
  state.setValue(key, std::numeric_limits<double>::quiet_NaN());
  return true;
}

bool carrySignIntoFlip(CommandState& state, const QString& key, const QString& flip) {
  const double value = state.value(key);
  if (!std::isfinite(value) || !(value < 0.0) || !reverseValueSign(state, key)) {
    return false;
  }
  state.setValue(key, -value);
  state.setChecked(flip, !state.checked(flip));
  return true;
}

} // namespace mitcad::cmd
