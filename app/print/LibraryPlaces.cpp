// SPDX-License-Identifier: MIT
#include "LibraryPlaces.hpp"

#include <QObject>

namespace mitcad {

QString datasetPlace() { return QStringLiteral("dataset"); }

QString placeName(const QString& place) {
  if (place == QStringLiteral("mitcad")) {
    return QObject::tr("Built-in"); // mitcad#655: not the program's name
  }
  if (place == QStringLiteral("user")) {
    return QObject::tr("My library");
  }
  if (place == QStringLiteral("project")) {
    return QObject::tr("This project");
  }
  if (place == datasetPlace()) {
    return QObject::tr("Material Dataset");
  }
  return QObject::tr("This design");
}

QString placeHeading(const QString& place, int count) {
  return QStringLiteral("%1 (%2)").arg(placeName(place)).arg(count);
}

QStringList writablePlaces(bool hasDesign, bool inProject) {
  QStringList places;
  if (hasDesign) {
    places << QStringLiteral("design");
  }
  if (inProject) {
    places << QStringLiteral("project");
  }
  places << QStringLiteral("user");
  return places;
}

QString defaultPlace(bool hasDesign) { return hasDesign ? QStringLiteral("design") : QStringLiteral("user"); }

} // namespace mitcad
