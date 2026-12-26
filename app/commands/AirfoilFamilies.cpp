// SPDX-License-Identifier: MIT
#include "AirfoilFamilies.hpp"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonValue>
#include <QObject>
#include <QtGlobal>

// The panel shows a choice's labels translated in the context Choice.
[[maybe_unused]] static const char* const kFamilyChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "NACA 5-Digit"),
    QT_TRANSLATE_NOOP("Choice", "NACA Modified 4-Digit"),
    QT_TRANSLATE_NOOP("Choice", "NACA 6-Series"),
    QT_TRANSLATE_NOOP("Choice", "NACA 6A-Series"),
};

namespace mitcad::cmd {
namespace {

// The values the four-digit profile has too, with its tooltips.
AirfoilField camber() {
  return {QStringLiteral("camber_ratio"), QT_TRANSLATE_NOOP("QObject", "Camber"),
          QT_TRANSLATE_NOOP("QObject",
                            "The greatest height of the mean line, in percent of the chord; 0\u00a0% is symmetric"),
          QStringLiteral("2 %")};
}

AirfoilField camberPosition(const QString& initial) {
  return {QStringLiteral("camber_position_ratio"), QT_TRANSLATE_NOOP("QObject", "Camber Position"),
          QT_TRANSLATE_NOOP("QObject", "Where the greatest camber is, in percent of the chord from the leading edge"),
          initial};
}

AirfoilField thickness() {
  return {QStringLiteral("thickness_ratio"), QT_TRANSLATE_NOOP("QObject", "Thickness"),
          QT_TRANSLATE_NOOP("QObject",
                            "The greatest thickness in percent of the chord; 0.12 without the sign is 12\u00a0%"),
          QStringLiteral("12 %")};
}

AirfoilField designLift(const QString& initial) {
  return {QStringLiteral("design_lift_coefficient"), QT_TRANSLATE_NOOP("QObject", "Design Lift Coefficient"),
          QT_TRANSLATE_NOOP("QObject", "The lift coefficient the mean line is designed for; 0 is symmetric"),
          initial, ValueKind::Unitless};
}

AirfoilField series(const std::vector<QString>& options) {
  return {QStringLiteral("series"),
          QT_TRANSLATE_NOOP("QObject", "Series"),
          QT_TRANSLATE_NOOP("QObject", "The second digit is where the pressure is least, in tenths of the chord"),
          options.front(),
          ValueKind::Unitless,
          options};
}

AirfoilField reflexed() {
  AirfoilField field{QStringLiteral("reflexed"), QT_TRANSLATE_NOOP("QObject", "Reflexed"),
                     QT_TRANSLATE_NOOP("QObject", "Turns the mean line up at the rear, for little pitching moment"),
                     QString(), ValueKind::Unitless};
  field.check = true;
  return field;
}

} // namespace

std::vector<AirfoilType> nacaFamilyTypes() {
  return {
      {QStringLiteral("naca_five_digit"),
       QStringLiteral("NACA 5-Digit"),
       {designLift(QStringLiteral("0.3")), camberPosition(QStringLiteral("15 %")), reflexed(), thickness()}},
      {QStringLiteral("naca_four_digit_modified"),
       QStringLiteral("NACA Modified 4-Digit"),
       {camber(),
        camberPosition(QStringLiteral("40 %")),
        thickness(),
        {QStringLiteral("leading_edge_index"), QT_TRANSLATE_NOOP("QObject", "Leading Edge Index"),
         QT_TRANSLATE_NOOP("QObject", "How round the leading edge is: 6 as the four-digit profile's, less is sharper"),
         QStringLiteral("6"), ValueKind::Unitless},
        {QStringLiteral("thickness_position_ratio"), QT_TRANSLATE_NOOP("QObject", "Thickness Position"),
         QT_TRANSLATE_NOOP("QObject", "Where the profile is thickest, in percent of the chord"),
         QStringLiteral("30 %")}}},
      {QStringLiteral("naca_six_series"),
       QStringLiteral("NACA 6-Series"),
       {series({QStringLiteral("63"), QStringLiteral("64"), QStringLiteral("65"), QStringLiteral("66")}),
        designLift(QStringLiteral("0.2")),
        {QStringLiteral("uniform_load_ratio"), QT_TRANSLATE_NOOP("QObject", "Uniform Load"),
         QT_TRANSLATE_NOOP("QObject", "How far back the mean line's load is even (a), in percent of the chord"),
         QStringLiteral("100 %")},
        thickness()}},
      {QStringLiteral("naca_six_a_series"),
       QStringLiteral("NACA 6A-Series"),
       {series({QStringLiteral("63A"), QStringLiteral("64A"), QStringLiteral("65A")}),
        designLift(QStringLiteral("0.2")), thickness()}},
  };
}

AirfoilFamilyChange changedFamily(const QJsonObject& profile, const QJsonObject& leftOut, const AirfoilType& type,
                                  const CommandContext& context) {
  const QString query = QStringLiteral("airfoil_profile");
  QJsonObject ask{{QStringLiteral("query"), query}, {QStringLiteral("family"), type.id}};
  if (!profile.isEmpty()) {
    ask.insert(QStringLiteral("profile"), profile);
  }
  QJsonObject answer = context.queryObject(ask);
  AirfoilFamilyChange change;
  change.profile = answer.value(QStringLiteral("profile")).toObject();
  change.leftOut = leftOut;
  for (const QJsonValue& value : answer.value(QStringLiteral("dropped")).toArray()) {
    const QJsonObject dropped = value.toObject();
    change.leftOut.insert(dropped.value(QStringLiteral("field")).toString(),
                          dropped.value(QStringLiteral("formula")));
  }
  bool returned = false;
  for (const AirfoilField& field : type.fields) {
    if (change.leftOut.contains(field.id)) {
      change.profile.insert(field.id, change.leftOut.take(field.id));
      returned = true;
    }
  }
  if (returned) {
    answer = context.queryObject({{QStringLiteral("query"), query}, {QStringLiteral("profile"), change.profile}});
  }
  change.texts = answer.value(QStringLiteral("texts")).toObject();
  return change;
}

QStringList leftOutLines(const QJsonObject& leftOut, const AirfoilType& type) {
  QStringList lines;
  QStringList named;
  for (const AirfoilType& other : airfoilTypes()) {
    for (const AirfoilField& field : other.fields) {
      if (!leftOut.contains(field.id) || named.contains(field.id)) {
        continue;
      }
      named << field.id;
      lines << QObject::tr("%1 does not use %2: its formula %3 is left out.")
                   .arg(QCoreApplication::translate("Choice", type.label.toUtf8().constData()),
                        QObject::tr(field.label), leftOut.value(field.id).toString());
    }
  }
  return lines;
}

} // namespace mitcad::cmd
