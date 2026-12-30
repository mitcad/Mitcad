// SPDX-License-Identifier: MIT
// The wings of the design a surface of an aerodynamics study can be linked to
// (mitcad#7785, app/command-notes/aircraft-linked-wing.md): what the Surfaces
// and Control Surfaces panels offer, and the link as the study keeps it (the
// surface's `wing`). Plain Qt Core, read by the unit test aircraft_link.
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad::simulate {

namespace aircraft_link {

inline QString text(const QJsonObject& object, const char* key) {
  return object.value(QLatin1String(key)).toString();
}

} // namespace aircraft_link

// The feature a surface is linked to; empty for one read off its bodies.
inline QString linkedFeature(const QJsonObject& surface) {
  return aircraft_link::text(surface.value(QStringLiteral("wing")).toObject(), "feature");
}

// Whether the control surfaces of the linked Wing Structure are the
// aircraft's: yes unless the link says otherwise.
inline bool linkedControls(const QJsonObject& surface) {
  return surface.value(QStringLiteral("wing")).toObject().value(QStringLiteral("controls")).toBool(true);
}

// A surface is there with bodies of its own or with a wing it is linked to.
inline bool surfaceGiven(const QJsonObject& surface) {
  return !surface.value(QStringLiteral("bodies")).toArray().isEmpty() || !linkedFeature(surface).isEmpty();
}

// The type of a feature of the `timeline` query's `features`.
inline QString featureType(const QJsonArray& features, const QString& uid) {
  for (const QJsonValue& value : features) {
    const QJsonObject feature = value.toObject();
    if (aircraft_link::text(feature, "uid") == uid) {
      return aircraft_link::text(feature, "type");
    }
  }
  return QString();
}

// The Wings and Wing Structures of the design (uid, name) in the timeline's
// order.
inline QVector<QPair<QString, QString>> linkableWings(const QJsonArray& features) {
  QVector<QPair<QString, QString>> wings;
  for (const QJsonValue& value : features) {
    const QJsonObject feature = value.toObject();
    const QString type = aircraft_link::text(feature, "type");
    if (type == QStringLiteral("wing") || type == QStringLiteral("wing_structure")) {
      wings.append(qMakePair(aircraft_link::text(feature, "uid"), aircraft_link::text(feature, "name")));
    }
  }
  return wings;
}

// `surface` linked to `feature`, or without a link when it is empty. The
// placement the study names stays while the feature does.
inline QJsonObject linkedSurface(QJsonObject surface, const QString& feature, bool controls) {
  if (feature.isEmpty()) {
    surface.remove(QStringLiteral("wing"));
    return surface;
  }
  QJsonObject wing;
  if (linkedFeature(surface) == feature) {
    wing = surface.value(QStringLiteral("wing")).toObject();
  }
  wing.insert(QStringLiteral("feature"), feature);
  wing.remove(QStringLiteral("controls"));
  if (!controls) {
    wing.insert(QStringLiteral("controls"), false);
  }
  surface.insert(QStringLiteral("wing"), wing);
  return surface;
}

// The surface of the study with this name.
inline QJsonObject surfaceNamed(const QJsonArray& surfaces, const QString& name) {
  for (const QJsonValue& value : surfaces) {
    if (aircraft_link::text(value.toObject(), "name") == name) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

// The control surfaces read (`simulation_surfaces`) that the linked wings
// have and the study does not: those without one of the study's of the same
// name.
inline QJsonArray wingControls(const QJsonObject& read, const QJsonObject& aircraft) {
  QStringList own;
  for (const QJsonValue& value : aircraft.value(QStringLiteral("controls")).toArray()) {
    own << aircraft_link::text(value.toObject(), "name");
  }
  const QJsonArray surfaces = aircraft.value(QStringLiteral("surfaces")).toArray();
  QJsonArray controls;
  for (const QJsonValue& value : read.value(QStringLiteral("controls")).toArray()) {
    const QJsonObject control = value.toObject();
    if (!own.contains(aircraft_link::text(control, "name")) &&
        !linkedFeature(surfaceNamed(surfaces, aircraft_link::text(control, "surface"))).isEmpty()) {
      controls.append(control);
    }
  }
  return controls;
}

// The control surface of the linked wing that a new one of this kind on this
// surface takes the place of, by its name; empty without one.
inline QJsonObject wingControl(const QJsonObject& read, const QJsonObject& aircraft, const QString& kind,
                               const QString& surface) {
  for (const QJsonValue& value : wingControls(read, aircraft)) {
    const QJsonObject control = value.toObject();
    if (aircraft_link::text(control, "kind") == kind && aircraft_link::text(control, "surface") == surface) {
      return control;
    }
  }
  return QJsonObject();
}

} // namespace mitcad::simulate
