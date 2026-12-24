// SPDX-License-Identifier: MIT
#include "NoticePlaces.hpp"

#include <cmath>

#include <QJsonValue>

namespace mitcad {

QJsonArray noticePlaces(const QJsonArray& notices) {
  QJsonArray places;
  for (const QJsonValue& notice : notices) {
    for (const QJsonValue& place : notice.toObject().value(QStringLiteral("places")).toArray()) {
      if (!places.contains(place)) {
        places.append(place);
      }
    }
  }
  return places;
}

QStringList noticeMessages(const QJsonObject& result, const QString& level) {
  QStringList messages;
  for (const QJsonValue& value : result.value(QStringLiteral("notices")).toArray()) {
    const QJsonObject notice = value.toObject();
    if (notice.value(QStringLiteral("level")).toString() == level) {
      messages << notice.value(QStringLiteral("message")).toString();
    }
  }
  return messages;
}

QStringList previewMessages(const QJsonObject& report) {
  QStringList messages = noticeMessages(report, QStringLiteral("warning"));
  if (messages.isEmpty()) {
    messages = report.value(QStringLiteral("warnings")).toVariant().toStringList();
  }
  return messages + noticeMessages(report, QStringLiteral("info"));
}

QString placesText(const QJsonArray& places) {
  QStringList parts;
  for (const QJsonValue& value : places) {
    const QJsonObject place = value.toObject();
    const QString kind = place.value(QStringLiteral("kind")).toString();
    if (kind == QStringLiteral("point") || kind == QStringLiteral("box")) {
      const QJsonArray at = place.value(kind == QStringLiteral("point") ? QStringLiteral("at") : QStringLiteral("min"))
                                .toArray();
      parts << QStringLiteral("%1 %2,%3,%4")
                   .arg(kind)
                   .arg(at.at(0).toDouble(), 0, 'f', 3)
                   .arg(at.at(1).toDouble(), 0, 'f', 3)
                   .arg(at.at(2).toDouble(), 0, 'f', 3);
      continue;
    }
    if (kind == QStringLiteral("segment")) {
      // Two points (mitcad#1979: a Measure row's distance), never "-0.000".
      const auto xyz = [](const QJsonValue& value) {
        const QJsonArray at = value.toArray();
        QStringList numbers;
        for (int i = 0; i < 3; ++i) {
          const double coordinate = at.at(i).toDouble();
          numbers << QString::number(std::abs(coordinate) < 5e-4 ? 0.0 : coordinate, 'f', 3);
        }
        return numbers.join(QLatin1Char(','));
      };
      parts << QStringLiteral("segment %1 to %2")
                   .arg(xyz(place.value(QStringLiteral("from"))), xyz(place.value(QStringLiteral("to"))));
      continue;
    }
    if (kind == QStringLiteral("occurrence")) {
      parts << QStringLiteral("occurrence %1").arg(place.value(QStringLiteral("path")).toString());
      continue;
    }
    if (kind == QStringLiteral("body")) {
      // A whole body, where an occurrence places it (mitcad#1816).
      const QString occurrence = place.value(QStringLiteral("occurrence")).toString();
      parts << QStringLiteral("body %1%2").arg(place.value(QStringLiteral("body")).toString(),
                                               occurrence.isEmpty() ? QString() : QStringLiteral(" at ") + occurrence);
      continue;
    }
    if (kind == QStringLiteral("joint")) {
      parts << QStringLiteral("joint %1").arg(place.value(QStringLiteral("feature")).toString());
      continue;
    }
    if (kind == QStringLiteral("sketch")) {
      // A whole sketch, where an occurrence places it (mitcad#4947: the
      // pointer over its Browser row).
      const QString occurrence = place.value(QStringLiteral("occurrence")).toString();
      parts << QStringLiteral("sketch %1%2").arg(place.value(QStringLiteral("sketch")).toString(),
                                                 occurrence.isEmpty() ? QString() : QStringLiteral(" at ") + occurrence);
      continue;
    }
    // A face's, an edge's or a vertex's body; a region's sketch (mitcad#1334).
    const QString body = place.value(QStringLiteral("body")).toString();
    const QString owner = body.isEmpty() ? place.value(QStringLiteral("sketch")).toString() : body;
    parts << QStringLiteral("%1 %2%3")
                 .arg(kind, place.value(QStringLiteral("name")).toString(),
                      owner.isEmpty() ? QString() : QStringLiteral(" of ") + owner);
  }
  return parts.isEmpty() ? QStringLiteral("none") : parts.join(QStringLiteral(", "));
}

QString noticeHoverText(const QString& source, const QJsonArray& places, int drawn) {
  if (places.isEmpty()) {
    return QStringLiteral("none");
  }
  const QString count = drawn < 0 ? QStringLiteral("drawn when the job ends") : QStringLiteral("%1 drawn").arg(drawn);
  return QStringLiteral("%1: %2 (%3)").arg(source, placesText(places), count);
}

QJsonArray placesInOccurrence(const QJsonArray& places, const QString& occurrence) {
  if (occurrence.isEmpty()) {
    return places;
  }
  QJsonArray placed;
  for (const QJsonValue& value : places) {
    QJsonObject place = value.toObject();
    const QString kind = place.value(QStringLiteral("kind")).toString();
    const bool numbers =
        kind == QStringLiteral("point") || kind == QStringLiteral("segment") || kind == QStringLiteral("box");
    if (numbers && place.value(QStringLiteral("occurrence")).toString().isEmpty()) {
      place.insert(QStringLiteral("occurrence"), occurrence);
      placed.append(place);
    } else {
      placed.append(value);
    }
  }
  return placed;
}

} // namespace mitcad
