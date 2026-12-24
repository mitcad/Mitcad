// SPDX-License-Identifier: MIT
#include "SymbolTexts.hpp"

#include <QCoreApplication>

namespace mitcad::symbols {

namespace {

// The groups, then the symbols by group.
const char* const kTexts[] = {
    QT_TRANSLATE_NOOP("Symbol", "Electrical"),
    QT_TRANSLATE_NOOP("Symbol", "Conductors"),
    QT_TRANSLATE_NOOP("Symbol", "Protection"),
    QT_TRANSLATE_NOOP("Symbol", "Switching"),
    QT_TRANSLATE_NOOP("Symbol", "Controls"),
    QT_TRANSLATE_NOOP("Symbol", "Machines and Supplies"),
    QT_TRANSLATE_NOOP("Symbol", "Components"),
    QT_TRANSLATE_NOOP("Symbol", "Pneumatic"),
    QT_TRANSLATE_NOOP("Symbol", "Supply"),
    QT_TRANSLATE_NOOP("Symbol", "Air Preparation"),
    QT_TRANSLATE_NOOP("Symbol", "Flow Valves"),
    QT_TRANSLATE_NOOP("Symbol", "Directional Valves"),
    QT_TRANSLATE_NOOP("Symbol", "Actuation"),
    QT_TRANSLATE_NOOP("Symbol", "Drives"),
    QT_TRANSLATE_NOOP("Symbol", "Vacuum"),
    QT_TRANSLATE_NOOP("Symbol", "Conductor Junction"),
    QT_TRANSLATE_NOOP("Symbol", "Terminal"),
    QT_TRANSLATE_NOOP("Symbol", "Earth"),
    QT_TRANSLATE_NOOP("Symbol", "Protective Earth"),
    QT_TRANSLATE_NOOP("Symbol", "Fuse"),
    QT_TRANSLATE_NOOP("Symbol", "Circuit Breaker"),
    QT_TRANSLATE_NOOP("Symbol", "Residual Current Device"),
    QT_TRANSLATE_NOOP("Symbol", "Overload Relay"),
    QT_TRANSLATE_NOOP("Symbol", "Contactor and Relay Coil"),
    QT_TRANSLATE_NOOP("Symbol", "Make Contact"),
    QT_TRANSLATE_NOOP("Symbol", "Break Contact"),
    QT_TRANSLATE_NOOP("Symbol", "Changeover Contact"),
    QT_TRANSLATE_NOOP("Symbol", "Isolator"),
    QT_TRANSLATE_NOOP("Symbol", "Push Button"),
    QT_TRANSLATE_NOOP("Symbol", "Emergency Stop"),
    QT_TRANSLATE_NOOP("Symbol", "Selector Switch"),
    QT_TRANSLATE_NOOP("Symbol", "Limit Switch"),
    QT_TRANSLATE_NOOP("Symbol", "Proximity Switch"),
    QT_TRANSLATE_NOOP("Symbol", "Lamp"),
    QT_TRANSLATE_NOOP("Symbol", "Single-Phase Motor"),
    QT_TRANSLATE_NOOP("Symbol", "Three-Phase Motor"),
    QT_TRANSLATE_NOOP("Symbol", "Transformer"),
    QT_TRANSLATE_NOOP("Symbol", "Power Supply"),
    QT_TRANSLATE_NOOP("Symbol", "Battery"),
    QT_TRANSLATE_NOOP("Symbol", "Resistor"),
    QT_TRANSLATE_NOOP("Symbol", "Capacitor"),
    QT_TRANSLATE_NOOP("Symbol", "Inductor"),
    QT_TRANSLATE_NOOP("Symbol", "Diode"),
    QT_TRANSLATE_NOOP("Symbol", "LED"),
    QT_TRANSLATE_NOOP("Symbol", "Transistor"),
    QT_TRANSLATE_NOOP("Symbol", "Socket Outlet"),
    QT_TRANSLATE_NOOP("Symbol", "Plug"),
    QT_TRANSLATE_NOOP("Symbol", "Pressure Source"),
    QT_TRANSLATE_NOOP("Symbol", "Exhaust"),
    QT_TRANSLATE_NOOP("Symbol", "Silencer"),
    QT_TRANSLATE_NOOP("Symbol", "Pressure Gauge"),
    QT_TRANSLATE_NOOP("Symbol", "Service Unit"),
    QT_TRANSLATE_NOOP("Symbol", "Filter"),
    QT_TRANSLATE_NOOP("Symbol", "Pressure Regulator"),
    QT_TRANSLATE_NOOP("Symbol", "Lubricator"),
    QT_TRANSLATE_NOOP("Symbol", "Shut-Off Valve"),
    QT_TRANSLATE_NOOP("Symbol", "Check Valve"),
    QT_TRANSLATE_NOOP("Symbol", "Throttle Valve"),
    QT_TRANSLATE_NOOP("Symbol", "One-Way Flow Control Valve"),
    QT_TRANSLATE_NOOP("Symbol", "Quick Exhaust Valve"),
    QT_TRANSLATE_NOOP("Symbol", "Shuttle Valve"),
    QT_TRANSLATE_NOOP("Symbol", "2/2 Valve"),
    QT_TRANSLATE_NOOP("Symbol", "3/2 Valve"),
    QT_TRANSLATE_NOOP("Symbol", "5/2 Valve"),
    QT_TRANSLATE_NOOP("Symbol", "5/3 Valve"),
    QT_TRANSLATE_NOOP("Symbol", "Manual Actuation"),
    QT_TRANSLATE_NOOP("Symbol", "Button Actuation"),
    QT_TRANSLATE_NOOP("Symbol", "Roller Actuation"),
    QT_TRANSLATE_NOOP("Symbol", "Spring Actuation"),
    QT_TRANSLATE_NOOP("Symbol", "Pilot Actuation"),
    QT_TRANSLATE_NOOP("Symbol", "Solenoid Actuation"),
    QT_TRANSLATE_NOOP("Symbol", "Single-Acting Cylinder"),
    QT_TRANSLATE_NOOP("Symbol", "Double-Acting Cylinder"),
    QT_TRANSLATE_NOOP("Symbol", "Cushioned Cylinder"),
    QT_TRANSLATE_NOOP("Symbol", "Rotary Actuator"),
    QT_TRANSLATE_NOOP("Symbol", "Gripper"),
    QT_TRANSLATE_NOOP("Symbol", "Air Motor"),
    QT_TRANSLATE_NOOP("Symbol", "Vacuum Ejector"),
    QT_TRANSLATE_NOOP("Symbol", "Suction Cup"),
};

} // namespace

QStringList symbolTexts() {
  QStringList out;
  for (const char* text : kTexts) {
    out << QString::fromLatin1(text);
  }
  return out;
}

QString shownSymbolText(const QString& english) {
  for (const char* text : kTexts) {
    if (english == QLatin1String(text)) {
      return QCoreApplication::translate("Symbol", text);
    }
  }
  return english;
}

QString shownSymbolGroup(const QString& group) {
  QStringList levels = group.split(QLatin1Char('/'), Qt::SkipEmptyParts);
  for (QString& level : levels) {
    level = shownSymbolText(level);
  }
  return levels.join(QLatin1Char('/'));
}

QJsonObject shownSymbolTexts() {
  QJsonObject out;
  for (const char* text : kTexts) {
    const QString english = QString::fromLatin1(text);
    const QString shown = QCoreApplication::translate("Symbol", text);
    if (shown != english) {
      out.insert(english, shown);
    }
  }
  return out;
}

QString symbolLibraryTitle(const QString& library) {
  if (library == QLatin1String("my")) {
    return QCoreApplication::translate("SymbolLibrary", "My Library");
  }
  if (library == QLatin1String("mitcad")) {
    return QStringLiteral("MitCad");
  }
  return QCoreApplication::translate("SymbolLibrary", "This Design");
}

} // namespace mitcad::symbols
