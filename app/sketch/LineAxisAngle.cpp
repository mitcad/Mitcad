// SPDX-License-Identifier: MIT
// The angle dimension of a typed Angle of a Line chain's first line
// (mitcad#3598); see LineAxisAngle.hpp.
#include "LineAxisAngle.hpp"

#include <cmath>

#include <QRegularExpression>

namespace mitcad::sketch {
namespace {

constexpr double kPiValue = 3.14159265358979323846;
constexpr double kTurn = 2.0 * kPiValue;
constexpr double kAxisTolerance = 1e-9;

// A parameter's name alone.
bool isName(const QString& text) {
  static const QRegularExpression name(QStringLiteral(R"(^[^\W\d]\w*$)"),
                                       QRegularExpression::UseUnicodePropertiesOption);
  return name.match(text).hasMatch();
}

// A number, with its unit or without ("30", "225 deg", "-0.5 rad").
bool isNumber(const QString& text) {
  static const QRegularExpression number(QStringLiteral(R"(^[-+]?\s*(\d+\.?\d*|\.\d+)\s*[^\d\s+\-*/^()]*$)"));
  return number.match(text).hasMatch();
}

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

// The formula as one operand: a name as it is, anything else in brackets.
QString operand(const QString& formula) {
  return isName(formula) ? formula : QStringLiteral("(%1)").arg(formula);
}

// The formula with its sign reversed: "-a" for "a", "a" for "-a", "f" for
// "-(f)", else "-(f)".
QString negated(const QString& formula) {
  if (formula.startsWith(QLatin1Char('-'))) {
    const QString rest = formula.mid(1).trimmed();
    if (isName(rest)) {
      return rest;
    }
    if (rest.startsWith(QLatin1Char('(')) && closingBracket(rest, 0) == rest.size() - 1) {
      return rest.mid(1, rest.size() - 2).trimmed();
    }
  }
  return QStringLiteral("-%1").arg(operand(formula));
}

QString degreesText(double radians) {
  return QStringLiteral("%1 deg").arg(QString::number(radians * 180.0 / kPiValue, 'g', 12));
}

} // namespace

std::optional<AxisAngleDimension> axisAngleDimension(double typed, const QString& expression) {
  if (!std::isfinite(typed)) {
    return std::nullopt;
  }
  // The direction counter-clockwise from +x, in [0, 2 pi).
  double direction = std::fmod(typed, kTurn);
  if (direction < 0.0) {
    direction += kTurn;
  }
  const double quarter = kPiValue / 2.0;
  const double offAxis = std::abs(direction - quarter * std::round(direction / quarter));
  if (offAxis <= kAxisTolerance) {
    return std::nullopt;
  }
  AxisAngleDimension out;
  out.value = direction < kPiValue ? direction : kTurn - direction;

  // A typed `name = ` names the dimension's parameter: kept before the value.
  QString prefix;
  QString formula = expression.trimmed();
  static const QRegularExpression named(QStringLiteral(R"(^(\w+\s*=(?!=)\s*)(.*)$)"),
                                        QRegularExpression::UseUnicodePropertiesOption);
  if (const QRegularExpressionMatch match = named.match(formula); match.hasMatch()) {
    prefix = match.captured(1);
    formula = match.captured(2).trimmed();
  }
  if (formula.isEmpty() || isNumber(formula)) {
    // A number: the angle measured, or the number as typed when it is that.
    const bool same = typed > 0.0 && typed < kPiValue && !formula.isEmpty();
    out.expression = prefix + (same ? formula : degreesText(out.value));
    return out;
  }
  // A formula, turned into the angle measured so that it keeps driving it.
  if (typed > 0.0 && typed < kPiValue) {
    out.expression = prefix + formula;
  } else if (typed > kPiValue && typed < kTurn) {
    out.expression = prefix + QStringLiteral("360 deg - %1").arg(operand(formula));
  } else if (typed < 0.0 && typed > -kPiValue) {
    out.expression = prefix + negated(formula);
  } else if (typed < -kPiValue && typed > -kTurn) {
    out.expression = prefix + QStringLiteral("360 deg + %1").arg(operand(formula));
  } else {
    // More than a turn either way: the angle measured.
    out.expression = prefix + degreesText(out.value);
  }
  return out;
}

} // namespace mitcad::sketch
