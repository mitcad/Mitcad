// SPDX-License-Identifier: MIT
#include "CamStockWords.hpp"

#include <algorithm>
#include <cmath>
#include <optional>

#include <QCoreApplication>
#include <QJsonValue>
#include <QStringList>

#include "../framework/LengthUnits.hpp"
#include "CamToolpaths.hpp"

namespace mitcad::cam {
namespace {

// A readout, one number and its unit, on one line.
QString joined(QString readout) { return readout.replace(QLatin1Char(' '), kNoBreakSpace); }

} // namespace

QString compareText(const QJsonObject& compare, const QString& unit) {
  const QJsonObject report = compare.value(QStringLiteral("report")).toObject();
  const double leftover = compare.value(QStringLiteral("leftover")).toDouble();
  const double tolerance = compare.value(QStringLiteral("tolerance")).toDouble();
  const double accuracy = compare.value(QStringLiteral("accuracy")).toDouble();
  const auto length = [&unit](double millimetres) { return lengthToRead(millimetres, unit); };
  const auto worst = [&report](const char* key) -> std::optional<double> {
    const QJsonValue place = report.value(QLatin1String(key));
    if (!place.isObject()) {
      return std::nullopt;
    }
    return place.toObject().value(QStringLiteral("value")).toDouble();
  };
  QStringList sentences;
  sentences << QCoreApplication::translate("mitcad::MainWindow", "Compared with the part, Leftover Stock %1 ± %2:")
                   .arg(length(leftover), length(tolerance));
  if (const auto left = worst("worst_left")) {
    sentences << (report.value(QStringLiteral("left_beyond_reach")).toBool()
                      ? QCoreApplication::translate("mitcad::MainWindow", "more than %1 left in places.")
                            .arg(length(*left))
                      : QCoreApplication::translate("mitcad::MainWindow", "up to %1 left.").arg(length(*left)));
  } else {
    sentences << QCoreApplication::translate("mitcad::MainWindow", "nothing more than the leftover left.");
  }
  if (const auto gouge = worst("worst_gouge")) {
    sentences << QCoreApplication::translate("mitcad::MainWindow", "The part is cut into by up to %1.")
                     .arg(length(*gouge));
  } else {
    sentences << QCoreApplication::translate("mitcad::MainWindow", "No cut into the part.");
  }
  if (const auto over = worst("worst_over")) {
    sentences << QCoreApplication::translate("mitcad::MainWindow",
                                             "Less left than the leftover in places: down to %1.")
                     .arg(length(std::max(0.0, *over)));
  }
  const QJsonObject area = report.value(QStringLiteral("area")).toObject();
  const double notJudged = area.value(QStringLiteral("not_judged")).toDouble();
  if (notJudged > 0.0) {
    sentences << QCoreApplication::translate("mitcad::MainWindow", "%1 under overhangs not judged.")
                     .arg(joined(readoutArea(notJudged, unit, shortNumber(notJudged) + QStringLiteral(" mm²"))));
  }
  sentences << QCoreApplication::translate("mitcad::MainWindow", "Accuracy ±%1.").arg(length(accuracy));
  if (tolerance < accuracy) {
    sentences << QCoreApplication::translate(
        "mitcad::MainWindow", "The tolerance is finer than the stock's detail can show: choose Display ▸ Stock Detail "
                              "▸ Fine and Simulate again.");
  }
  return sentences.join(QLatin1Char(' '));
}

QString turnedText(double left, bool gouged, const QString& unit) {
  const QString cut = gouged ? QCoreApplication::translate("mitcad::MainWindow", "The tools cut into the part.")
                             : QCoreApplication::translate("mitcad::MainWindow", "No tool cuts into the part.");
  const QString millimetres = shortNumber(left);
  if (millimetres == QStringLiteral("0")) {
    return QCoreApplication::translate("mitcad::MainWindow", "The turned part: no material left over it. %1").arg(cut);
  }
  return QCoreApplication::translate("mitcad::MainWindow", "The turned part: at most %1 of material left over it. %2")
      .arg(joined(readoutLength(left, unit, millimetres + QStringLiteral(" mm"))), cut);
}

QString stockToModelText(const QJsonObject& reading, const QString& unit) {
  const QJsonValue distance = reading.value(QStringLiteral("distance"));
  if (!distance.isDouble()) {
    return QCoreApplication::translate("mitcad::MainWindow", "no material");
  }
  if (!reading.value(QStringLiteral("judged")).toBool(true)) {
    return QCoreApplication::translate("mitcad::MainWindow", "not judged (under an overhang)");
  }
  const double d = distance.toDouble();
  const QString size = lengthToRead(std::abs(d), unit);
  if (reading.value(QStringLiteral("beyond_reach")).toBool()) {
    return QCoreApplication::translate("mitcad::MainWindow", "more than %1").arg(size);
  }
  return d < 0.0 ? QCoreApplication::translate("mitcad::MainWindow", "-%1 (cut into the part)").arg(size)
                 : QCoreApplication::translate("mitcad::MainWindow", "+%1").arg(size);
}

} // namespace mitcad::cam
