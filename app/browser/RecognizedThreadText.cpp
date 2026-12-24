// SPDX-License-Identifier: MIT
#include "RecognizedThreadText.hpp"

#include <algorithm>
#include <cmath>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include "../framework/ModelMessages.hpp"

namespace mitcad {
namespace {

// The dialog's context, as RecognizeThreads.cpp's texts.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(RecognizeThreads)
};

} // namespace

QString recognizedLengthText(double millimetres, const QString& unit, double unitMillimetres) {
  const double size = unitMillimetres > 0.0 ? unitMillimetres : 1.0;
  // Decimals for about a hundredth of a millimetre: 2 in mm, 4 in inches.
  const int decimals = std::clamp(static_cast<int>(std::ceil(-std::log10(0.01 / size) - 1.0e-9)), 0, 4);
  QString text = QString::number(millimetres / size, 'f', decimals);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  if (text == QStringLiteral("-0")) {
    text = QStringLiteral("0");
  }
  // A no-break space: a row never breaks inside a size.
  return text + QChar(0x00A0) + unit;
}

QString recognizedThreadText(const QJsonObject& thread, const QString& unit, double unitMillimetres) {
  const auto lengthOf = [&thread, &unit, unitMillimetres](const char* key) {
    return recognizedLengthText(thread.value(QLatin1String(key)).toDouble(), unit, unitMillimetres);
  };
  const bool internal = thread.value(QStringLiteral("internal")).toBool();
  const QString status = thread.value(QStringLiteral("status")).toString();
  const QString length = lengthOf("length");
  const QString pitch = lengthOf("pitch");
  QString text;
  if (status == QStringLiteral("matched")) {
    const QString designation = thread.value(QStringLiteral("designation")).toString();
    text = internal ? Text::tr("%1 internal thread, %2 long").arg(designation, length)
                    : Text::tr("%1 external thread, %2 long").arg(designation, length);
  } else if (status == QStringLiteral("ambiguous")) {
    text = internal ? Text::tr("Internal thread of pitch %1, %2 long: choose its size").arg(pitch, length)
                    : Text::tr("External thread of pitch %1, %2 long: choose its size").arg(pitch, length);
  } else {
    const QString major = lengthOf("major_diameter");
    text = internal ? Text::tr("Internal thread of Ø%1 and pitch %2: no size of the thread table fits")
                          .arg(major, pitch)
                    : Text::tr("External thread of Ø%1 and pitch %2: no size of the thread table fits")
                          .arg(major, pitch);
  }
  if (!thread.value(QStringLiteral("right_handed")).toBool(true)) {
    text = Text::tr("%1, left-hand").arg(text);
  }
  const QJsonArray problems = thread.value(QStringLiteral("problems")).toArray();
  if (!problems.isEmpty()) {
    text = Text::tr("%1 (cannot be converted: %2)").arg(text, modelMessage(problems.first().toString()));
  }
  return text;
}

} // namespace mitcad
