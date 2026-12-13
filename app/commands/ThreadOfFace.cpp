// SPDX-License-Identifier: MIT
#include "ThreadOfFace.hpp"

#include <QChar>
#include <QJsonValue>

namespace mitcad {

bool isFaceOrPiece(const QString& face, const QString& threaded) {
  if (threaded.isEmpty() || !face.startsWith(threaded)) {
    return false;
  }
  // What follows is nothing, or piece numbers: `#` and digits, repeated.
  const QString rest = face.mid(threaded.size());
  if (!rest.isEmpty() && rest.front() != QLatin1Char('#')) {
    return false;
  }
  bool digit = true;
  for (const QChar c : rest) {
    if (c == QLatin1Char('#')) {
      if (!digit) {
        return false;
      }
      digit = false;
    } else if (c.isDigit()) {
      digit = true;
    } else {
      return false;
    }
  }
  return digit;
}

QJsonObject threadOfFace(const QJsonArray& threads, const QString& body, const QString& face) {
  for (const QJsonValue& value : threads) {
    const QJsonObject thread = value.toObject();
    if (thread.value(QStringLiteral("body")).toString() == body &&
        isFaceOrPiece(face, thread.value(QStringLiteral("face")).toString())) {
      return thread;
    }
  }
  return {};
}

} // namespace mitcad
