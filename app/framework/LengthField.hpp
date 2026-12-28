// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QJsonValue>
#include <QLineEdit>
#include <QString>

namespace mitcad {

// A dialog's field for a length that the design keeps as a number of
// millimetres or as an expression of its parameters (mitcad#7222: the sizes
// and clearances of cut sheets and nests). It shows and takes the design's
// length unit, suggests the design's parameters and steps a plain value
// (ParameterField). A length left as shown stays the one it was set to:
// 2440 mm shown as 96.063 in is 2440 mm again.
class LengthField : public QLineEdit {
  Q_OBJECT
  // The number shown, in the design's unit; 0 for an expression.
  Q_PROPERTY(double value READ shownValue)

public:
  // `low` to `high` are the numbers it takes, in mm; `label` names it in its
  // messages and the log.
  LengthField(const QString& name, double low, double high, const QString& unit, const QString& label,
              const QString& tooltip, QWidget* parent = nullptr);

  // Left empty it means `text`, which it then shows; it gives null.
  void setEmptyText(const QString& text);

  void setMillimetres(double length);
  // A number of mm, an expression, or null for empty.
  void setLength(const QJsonValue& length);
  // What a command takes: a number of mm, an expression, null when empty.
  QJsonValue length() const;
  // Its length when it is a plain one.
  std::optional<double> millimetres() const;
  double shownValue() const;
  // Why what is typed is no length for it, in words; empty when it is one.
  QString problem() const;

signals:
  // Another text, typed or set.
  void lengthChanged();

private:
  // The number of mm a plain text stands for.
  std::optional<double> plain() const;
  void show(double length);

  double m_low;
  double m_high;
  QString m_unit;
  QString m_label;
  bool m_mayBeEmpty = false;
  double m_length = 0.0; // the length set, exactly
  QString m_shown;       // the text it is shown as
};

} // namespace mitcad
