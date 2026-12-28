// SPDX-License-Identifier: MIT
#include "BoardResultLines.hpp"

#include <algorithm>
#include <cmath>

#include <QChar>
#include <QJsonArray>
#include <QJsonValue>
#include <QLatin1Char>
#include <QLatin1String>
#include <QObject>

namespace mitcad::cmd {
namespace {

// A number rounded to a tenth (angles) or a hundredth (turns), without
// trailing zeros.
QString toTenth(double value) { return QString::number(std::round(value * 10.0) / 10.0, 'g', 10); }
QString toHundredth(double value) { return QString::number(std::round(value * 100.0) / 100.0, 'g', 10); }

QString withoutTrailingZeros(QString text) {
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text;
}

// A number and its unit, which stay on one line.
QString size(const QString& number, const ResultUnit& unit) { return number + QChar(0x00A0) + unit.name; }

// Bend Board's sizes: three significant digits ("1.1", "0.09", "280").
QString threeDigits(double value) {
  if (!(value > 0.0) || !std::isfinite(value)) {
    return QStringLiteral("0");
  }
  const int decimals = std::min(6, std::max(0, 2 - static_cast<int>(std::floor(std::log10(value)))));
  return withoutTrailingZeros(QString::number(value, 'f', decimals));
}

// Kerf Cuts' lengths: a tenth of a millimetre, a thousandth of a larger unit.
QString layoutNumber(double millimetres, const ResultUnit& unit) {
  return withoutTrailingZeros(QString::number(millimetres / unit.millimetres, 'f', unit.millimetres > 1.0 ? 3 : 1));
}

// A bend past a full circle, a helix: in turns. "turns bent: 1.5" reads right
// for every number, which may have decimals (%n takes none).
QString helixLine(const QJsonObject& bend, const QString& name, bool partial, const QString& opening,
                  const QString& radius) {
  const QString turned = toHundredth(bend.value(QStringLiteral("turned_deg")).toDouble() / 360.0);
  if (partial) {
    const QString target = toHundredth(bend.value(QStringLiteral("target_deg")).toDouble() / 360.0);
    const int hinges = bend.value(QStringLiteral("hinges")).toInt();
    const QString each = toTenth(bend.value(QStringLiteral("per_hinge_deg")).toDouble());
    return opening.isEmpty()
               ? QObject::tr("%1: turns bent: %2 of %3 · %n hinge(s) at %4° · kerfs closed", nullptr, hinges)
                     .arg(name, turned, target, each)
               : QObject::tr("%1: turns bent: %2 of %3 · %n hinge(s) at %4° · kerfs %5 open", nullptr, hinges)
                     .arg(name, turned, target, each, opening);
  }
  if (radius.isEmpty()) {
    return opening.isEmpty() ? QObject::tr("%1: turns bent: %2 · kerfs closed").arg(name, turned)
                             : QObject::tr("%1: turns bent: %2 · kerfs %3 open").arg(name, turned, opening);
  }
  return opening.isEmpty()
             ? QObject::tr("%1: turns bent: %2 · kerfs closed · radius %3").arg(name, turned, radius)
             : QObject::tr("%1: turns bent: %2 · kerfs %3 open · radius %4").arg(name, turned, opening, radius);
}

// A bend made in part, in degrees: with its hinges' count as %n
// (docs/ui-conventions.md, "Counts") and the angle of each.
QString partialLine(const QJsonObject& bend, const QString& name, bool otherWay, const QString& opening) {
  const QString turned = toTenth(bend.value(QStringLiteral("turned_deg")).toDouble());
  const QString target = toTenth(bend.value(QStringLiteral("target_deg")).toDouble());
  const int hinges = bend.value(QStringLiteral("hinges")).toInt();
  const QString each = toTenth(bend.value(QStringLiteral("per_hinge_deg")).toDouble());
  if (otherWay) {
    return opening.isEmpty()
               ? QObject::tr("%1: bent %2° of %3° the other way · %n hinge(s) at %4° · kerfs closed", nullptr, hinges)
                     .arg(name, turned, target, each)
               : QObject::tr("%1: bent %2° of %3° the other way · %n hinge(s) at %4° · kerfs %5 open", nullptr, hinges)
                     .arg(name, turned, target, each, opening);
  }
  return opening.isEmpty() ? QObject::tr("%1: bent %2° of %3° · %n hinge(s) at %4° · kerfs closed", nullptr, hinges)
                                 .arg(name, turned, target, each)
                           : QObject::tr("%1: bent %2° of %3° · %n hinge(s) at %4° · kerfs %5 open", nullptr, hinges)
                                 .arg(name, turned, target, each, opening);
}

// A bend made whole, in degrees; no radius with a single kerf.
QString wholeLine(const QJsonObject& bend, const QString& name, bool otherWay, const QString& opening,
                  const QString& radius) {
  const QString turned = toTenth(bend.value(QStringLiteral("turned_deg")).toDouble());
  if (otherWay) {
    if (radius.isEmpty()) {
      return opening.isEmpty() ? QObject::tr("%1: bent %2° the other way · kerfs closed").arg(name, turned)
                               : QObject::tr("%1: bent %2° the other way · kerfs %3 open").arg(name, turned, opening);
    }
    return opening.isEmpty()
               ? QObject::tr("%1: bent %2° the other way · kerfs closed · radius %3").arg(name, turned, radius)
               : QObject::tr("%1: bent %2° the other way · kerfs %3 open · radius %4")
                     .arg(name, turned, opening, radius);
  }
  if (radius.isEmpty()) {
    return opening.isEmpty() ? QObject::tr("%1: bent %2° · kerfs closed").arg(name, turned)
                             : QObject::tr("%1: bent %2° · kerfs %3 open").arg(name, turned, opening);
  }
  return opening.isEmpty() ? QObject::tr("%1: bent %2° · kerfs closed · radius %3").arg(name, turned, radius)
                           : QObject::tr("%1: bent %2° · kerfs %3 open · radius %4").arg(name, turned, opening, radius);
}

} // namespace

QString bendResultLine(const QJsonObject& bend, const QString& kerfCuts, const ResultUnit& unit) {
  const double target = bend.value(QStringLiteral("target_deg")).toDouble();
  const bool partial = bend.value(QStringLiteral("turned_deg")).toDouble() < target - 1e-6;
  const bool otherWay = bend.value(QStringLiteral("other_way")).toBool();
  // Empty: the kerfs are closed; the bend has no radius to say.
  const double gap = bend.value(QStringLiteral("opening")).toDouble();
  const QString opening = gap > 1e-6 ? size(threeDigits(gap / unit.millimetres), unit) : QString();
  const QJsonValue bentTo = bend.value(QStringLiteral("radius"));
  const QString radius = bentTo.isDouble() ? size(threeDigits(bentTo.toDouble() / unit.millimetres), unit) : QString();
  if (target > 360.0 + 1e-6) {
    return helixLine(bend, kerfCuts, partial, opening, radius);
  }
  return partial ? partialLine(bend, kerfCuts, otherWay, opening)
                 : wholeLine(bend, kerfCuts, otherWay, opening, radius);
}

QStringList kerfCutsResultLines(const QJsonObject& layout, const ResultUnit& unit) {
  const auto value = [&layout](const char* key) { return layout.value(QLatin1String(key)).toDouble(); };
  const auto length = [&](const char* key) { return size(layoutNumber(value(key), unit), unit); };
  const int count = layout.value(QStringLiteral("count")).toInt();
  QStringList lines;
  const QString angle = toTenth(value("angle_deg"));
  // The kerfs' lean from square (the query gives it only when it is not 0).
  const double kerfAngle = value("kerf_angle_deg");
  const bool slantedKerfs = kerfAngle > 0.0;
  if (count == 1) {
    // One kerf may stay open at the bend: the count rounds up.
    if (value("gap_at_target") > 0.001) {
      lines << QObject::tr("1 cut of %1, %2 open at %3°").arg(length("kerf_width"), length("gap_at_target"), angle);
    } else {
      lines << QObject::tr("1 cut of %1, closed at %2°").arg(length("kerf_width"), angle);
    }
  } else if (slantedKerfs) {
    // The spacing is square to the kerfs, the centers are on the center line.
    const double along = value("spacing") / std::cos(kerfAngle * 3.14159265358979323846 / 180.0);
    // The count as %n (docs/ui-conventions.md, "Counts").
    lines << QObject::tr("%n cut(s) of %1 · %2 apart square to the kerfs (%3 on the center line) · %4 wood between · "
                         "kerfs %5 open at %6°",
                         nullptr, count)
                 .arg(length("kerf_width"), length("spacing"), size(layoutNumber(along, unit), unit),
                      length("wood_between"), length("gap_at_target"), angle);
  } else {
    // The count as %n (docs/ui-conventions.md, "Counts").
    lines << QObject::tr("%n cut(s) of %1 at %2 centers · %3 wood between · kerfs %4 open at %5°", nullptr, count)
                 .arg(length("kerf_width"), length("spacing"), length("wood_between"), length("gap_at_target"), angle);
  }
  lines << QObject::tr("Radius %1 outside, %2 inside · arc %3 · cut %4 deep in %5")
               .arg(length("outside_radius"), length("inside_radius"), length("arc_length"), length("depth"),
                    length("thickness"));
  const double included = value("included_angle_deg");
  if (included > 0.0) {
    lines << QObject::tr("Bit %1° included (%2° per side)").arg(toHundredth(included), toHundredth(included / 2.0));
  }
  if (slantedKerfs) {
    const QString lean = toTenth(kerfAngle);
    if (layout.contains(QStringLiteral("rise"))) {
      // "turns: 1.5" reads right for every number (%n takes no decimals).
      lines << QObject::tr("Helix: kerfs at %1° · rises %2 a turn · %3 between turns · turns: %4 · %5 high · uses %6 "
                           "of board")
                   .arg(lean, length("rise"), length("turn_gap"), QString::number(value("turns"), 'g', 10),
                        length("helix_height"), length("board_length_used"));
    } else if (layout.value(QStringLiteral("hand")).toString() == QStringLiteral("left")) {
      lines << QObject::tr("Kerfs at %1° from square, left hand").arg(lean);
    } else {
      lines << QObject::tr("Kerfs at %1° from square, right hand").arg(lean);
    }
  }
  QStringList centers;
  for (const QJsonValue& center : layout.value(QStringLiteral("centers")).toArray()) {
    centers << layoutNumber(center.toDouble(), unit);
  }
  if (slantedKerfs) {
    lines << QObject::tr("Centers on the center line, from the end (%1): %2 · ± %3 at the edges")
                 .arg(unit.name, centers.join(QStringLiteral(", ")), length("edge_offset"));
  } else {
    lines << QObject::tr("Centers from the end (%1): %2").arg(unit.name, centers.join(QStringLiteral(", ")));
  }
  return lines;
}

} // namespace mitcad::cmd
