// SPDX-License-Identifier: MIT
// A number field of the CNC dialogs for a length kept in millimetres and
// shown and typed in the design's length unit (mitcad#6456): the plasma
// torch's settings (mitcad#7222), Simulate's Leftover Stock, Tolerance and
// section distance (mitcad#6621).
#pragma once

#include <algorithm>
#include <cmath>

#include <QDoubleSpinBox>
#include <QLocale>
#include <QSignalBlocker>
#include <QString>

#include "../framework/LengthUnits.hpp"

namespace mitcad::cam {

// A design in millimetres has the field as given: `places` decimals, the
// range and the arrows' step in mm. Another unit has the range in it, the
// decimals that show as much (one more for an inch or a foot, no power of
// ten of the millimetre; trailing zeros left out) and a step of about the
// same size. A value left as shown stays the length it was set to: 2440 mm
// shown as 96.063 in is 2440 mm again.
class CamLengthBox : public QDoubleSpinBox {
public:
  CamLengthBox(double low, double high, int places, double step, const QString& unit = QStringLiteral("mm"))
      : m_low(low), m_high(high), m_decimals(places), m_step(step), m_millimetres(low) {
    applyUnit(unit);
  }

  // The unit shown; the length stays, and valueChanged is not sent.
  void setUnit(const QString& unit) {
    if (unit != m_unit) {
      m_millimetres = millimetres();
      applyUnit(unit);
    }
  }

  // Another range, in mm (`low` at most `high`): the length stays within it,
  // and valueChanged is not sent.
  void setMillimetreRange(double low, double high) {
    const double length = millimetres();
    const QSignalBlocker blocker(this);
    m_low = low;
    m_high = high;
    const double size = lengthUnitSize(m_unit);
    setRange(m_low / size, m_high / size);
    setMillimetres(length);
  }

  void setMillimetres(double length) {
    m_millimetres = std::clamp(length, m_low, m_high);
    setValue(m_millimetres / lengthUnitSize(m_unit));
    m_shown = value();
  }
  double millimetres() const { return value() == m_shown ? m_millimetres : value() * lengthUnitSize(m_unit); }

protected:
  QString textFromValue(double value) const override {
    QString text = QDoubleSpinBox::textFromValue(value);
    const QString point = locale().decimalPoint();
    if (millimetreUnit(m_unit) || !text.contains(point)) {
      return text;
    }
    while (text.endsWith(QLatin1Char('0'))) {
      text.chop(1);
    }
    if (text.endsWith(point)) {
      text.chop(point.size());
    }
    return text;
  }

private:
  void applyUnit(const QString& unit) {
    const QSignalBlocker blocker(this);
    m_unit = unit;
    const double size = lengthUnitSize(unit);
    const double decades = std::log10(size);
    const bool decimal = std::abs(decades - std::round(decades)) < 1e-9;
    setDecimals(decimalsInUnit(m_decimals, unit) + (decimal ? 0 : 1));
    setRange(m_low / size, m_high / size);
    setSingleStep(millimetreUnit(unit) ? m_step : std::pow(10.0, std::round(std::log10(m_step / size))));
    setSuffix(QLatin1Char(' ') + unit);
    setMillimetres(m_millimetres);
  }

  double m_low;
  double m_high;
  int m_decimals;
  double m_step;
  double m_millimetres; // the length set, exactly
  double m_shown = 0.0; // the value() it is shown as
  QString m_unit;
};

} // namespace mitcad::cam
