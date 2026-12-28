// SPDX-License-Identifier: MIT
#include "LengthField.hpp"

#include <QFontMetrics>

#include "ExpressionCheck.hpp"
#include "LengthUnits.hpp"
#include "ParameterField.hpp"

namespace mitcad {

LengthField::LengthField(const QString& name, double low, double high, const QString& unit, const QString& label,
                         const QString& tooltip, QWidget* parent)
    : QLineEdit(parent), m_low(low), m_high(high), m_unit(unit), m_label(label) {
  setObjectName(name);
  setAccessibleName(label);
  setToolTip(tooltip);
  setMinimumWidth(fontMetrics().horizontalAdvance(QLatin1Char('0')) * 18);
  ParameterFieldOptions options;
  options.kind = ParameterKind::Length;
  options.label = label;
  options.steps = true;
  options.stepLimit.minimum = low / lengthUnitSize(unit);
  ParameterField::attach(this, options);
  connect(this, &QLineEdit::textChanged, this, &LengthField::lengthChanged);
  // A number typed gets the unit it was read in.
  connect(this, &QLineEdit::editingFinished, this, [this] {
    if (const std::optional<double> typed = plain(); typed && text() != m_shown) {
      show(*typed);
    }
  });
}

void LengthField::setEmptyText(const QString& text) {
  m_mayBeEmpty = true;
  setPlaceholderText(text);
}

void LengthField::show(double length) {
  m_length = length;
  m_shown = fieldLengthInUnit(length, m_unit);
  setText(m_shown);
  setCursorPosition(0);
}

void LengthField::setMillimetres(double length) { show(length); }

void LengthField::setLength(const QJsonValue& length) {
  if (length.isDouble()) {
    show(length.toDouble());
    return;
  }
  m_shown.clear();
  setText(length.toString());
  setCursorPosition(0);
}

std::optional<double> LengthField::plain() const {
  if (!m_shown.isEmpty() && text() == m_shown) {
    return m_length;
  }
  return plainLength(text(), m_unit);
}

std::optional<double> LengthField::millimetres() const { return plain(); }

QJsonValue LengthField::length() const {
  if (const std::optional<double> number = plain()) {
    return *number;
  }
  const QString expression = text().trimmed();
  return expression.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(expression);
}

double LengthField::shownValue() const { return plain().value_or(0.0) / lengthUnitSize(m_unit); }

QString LengthField::problem() const {
  if (text().trimmed().isEmpty()) {
    return m_mayBeEmpty ? QString() : tr("%1: enter a length.").arg(m_label);
  }
  if (const std::optional<double> number = plain()) {
    if (*number >= m_low && *number <= m_high) {
      return QString();
    }
    return tr("%1: enter a length from %2 to %3.")
        .arg(m_label, lengthToRead(m_low, m_unit), lengthToRead(m_high, m_unit));
  }
  const ParameterSource* source = parameterSourceOf(this);
  if (source == nullptr) {
    return QString();
  }
  const ExpressionProblem wrong = checkExpression(source->query, text(), text().trimmed(), m_unit);
  return wrong.isEmpty() ? QString() : QStringLiteral("%1: %2").arg(m_label, wrong.message);
}

} // namespace mitcad
