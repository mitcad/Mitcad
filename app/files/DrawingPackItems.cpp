// SPDX-License-Identifier: MIT
#include "DrawingPackItems.hpp"

#include <QFileInfo>
#include <QSet>

namespace mitcad::pack {
namespace {

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

} // namespace

QString kindKey(Kind kind) {
  switch (kind) {
  case Kind::Step:
    return QStringLiteral("step");
  case Kind::ThreeMf:
    return QStringLiteral("3mf");
  case Kind::Drawings:
    return QStringLiteral("drawings");
  case Kind::Faces:
    return QStringLiteral("faces");
  case Kind::FlatPatterns:
    return QStringLiteral("flat_patterns");
  }
  return QString();
}

bool kindOfKey(const QString& key, Kind* kind) {
  for (int i = 0; i < kKindCount; ++i) {
    if (kindKey(static_cast<Kind>(i)) == key) {
      *kind = static_cast<Kind>(i);
      return true;
    }
  }
  return false;
}

QString extensionOf(const QJsonObject& item) {
  const QString kind = text(item, "kind");
  if (kind == QLatin1String("drawing")) {
    return QStringLiteral("pdf");
  }
  if (kind == QLatin1String("face_dxf") || kind == QLatin1String("flat_dxf")) {
    return QStringLiteral("dxf");
  }
  return kind; // step, 3mf
}

QJsonArray itemsOf(const QJsonObject& row, Kind kind, const QJsonArray& rows, const QVector<PickedFace>& faces) {
  switch (kind) {
  case Kind::Step:
  case Kind::ThreeMf: {
    const QJsonValue item = row.value(kindKey(kind));
    return item.isObject() ? QJsonArray{item} : QJsonArray();
  }
  case Kind::Drawings:
  case Kind::FlatPatterns:
    return row.value(kindKey(kind)).toArray();
  case Kind::Faces:
    break;
  }
  const QString which = text(row, "row");
  // A planar face the survey offers (mitcad#3531): its own item.
  if (which == QLatin1String("face")) {
    const QJsonValue item = row.value(QStringLiteral("item"));
    return item.isObject() ? QJsonArray{item} : QJsonArray();
  }
  // The faces picked on the row's bodies: a body's own, those of the
  // bodies a component places, every one of the design's.
  QSet<QString> bodies;
  if (which == QLatin1String("body")) {
    bodies.insert(text(row, "body"));
  } else if (which == QLatin1String("component")) {
    const QJsonArray placed = row.value(QStringLiteral("step")).toObject().value(QStringLiteral("bodies")).toArray();
    for (const QJsonValue& body : placed) {
      bodies.insert(body.toString());
    }
  }
  const bool all = which == QLatin1String("design");
  QJsonArray items;
  for (const PickedFace& face : faces) {
    if (!all && !bodies.contains(face.body)) {
      continue;
    }
    // Named after its body's row; a body the design no longer has keeps
    // its uid, and its export says it is gone.
    QString stem = face.body;
    QString name = face.body;
    for (const QJsonValue& value : rows) {
      const QJsonObject other = value.toObject();
      if (text(other, "row") == QLatin1String("body") && text(other, "body") == face.body) {
        stem = text(other, "face_stem");
        name = text(other, "name");
      }
    }
    QJsonObject item{{QStringLiteral("kind"), QStringLiteral("face_dxf")},
                     {QStringLiteral("body"), face.body},
                     {QStringLiteral("face"), face.face},
                     {QStringLiteral("name"), name},
                     {QStringLiteral("stem"), stem}};
    if (!face.occurrence.isEmpty()) {
      item.insert(QStringLiteral("occurrence"), face.occurrence);
    }
    items.append(item);
  }
  return items;
}

QString noteOf(const QJsonObject& row, Kind kind) {
  const QJsonObject notes = row.value(QStringLiteral("notes")).toObject();
  switch (kind) {
  case Kind::Step:
  case Kind::ThreeMf:
    return row.value(kindKey(kind)).isObject() ? QString() : notes.value(QStringLiteral("step")).toString();
  case Kind::Drawings:
  case Kind::FlatPatterns:
    return row.value(kindKey(kind)).toArray().isEmpty() ? notes.value(kindKey(kind)).toString() : QString();
  case Kind::Faces:
    break;
  }
  // A body without a planar face to offer.
  return row.value(QStringLiteral("faces")).toArray().isEmpty() ? notes.value(QStringLiteral("faces")).toString()
                                                                 : QString();
}

QJsonArray offeredFaces(const QJsonObject& row) {
  QJsonArray rows;
  for (const QJsonValue& item : row.value(QStringLiteral("faces")).toArray()) {
    if (item.isObject()) {
      rows.append(QJsonObject{{QStringLiteral("row"), QStringLiteral("face")}, {QStringLiteral("item"), item}});
    }
  }
  return rows;
}

QString faceKey(const QJsonObject& item) {
  const QString key = QStringLiteral("%1|%2").arg(text(item, "body"), text(item, "face"));
  const QString occurrence = text(item, "occurrence");
  return occurrence.isEmpty() ? key : QStringLiteral("%1|%2").arg(key, occurrence);
}

QString stamp(const QDateTime& when) { return when.toString(QStringLiteral("yyyyMMdd-HHmm")); }

QVector<Output> outputsOf(const QString& design, const QString& version, const QJsonObject& survey,
                          const QJsonArray& picks, const QVector<PickedFace>& faces) {
  QVector<Output> outputs;
  const QJsonArray rows = survey.value(QStringLiteral("rows")).toArray();
  const QString file = QFileInfo(design).fileName();
  for (const QJsonValue& value : picks) {
    const QJsonObject pick = value.toObject();
    const QString wanted = text(pick, "row");
    for (const QJsonValue& rowValue : rows) {
      const QJsonObject row = rowValue.toObject();
      const QString which = text(row, "row");
      const QString key = which == QLatin1String("design")      ? QStringLiteral("design")
                          : which == QLatin1String("component") ? text(row, "component")
                                                                : text(row, "body");
      if (key != wanted) {
        continue;
      }
      for (const QJsonValue& kindValue : pick.value(QStringLiteral("items")).toArray()) {
        Kind kind = Kind::Step;
        if (!kindOfKey(kindValue.toString(), &kind)) {
          continue;
        }
        for (const QJsonValue& itemValue : itemsOf(row, kind, rows, faces)) {
          Output output;
          output.design = design;
          output.version = version;
          output.item = itemValue.toObject();
          const QString own = text(output.item, "name");
          output.from = QStringLiteral("%1: %2 (%3)").arg(file, own.isEmpty() ? text(row, "name") : own, kindKey(kind));
          outputs.append(output);
        }
      }
    }
  }
  return outputs;
}

QStringList describe(const QVector<Output>& outputs) {
  QStringList lines;
  for (const Output& output : outputs) {
    QString state;
    switch (output.state) {
    case Output::State::Waiting:
      if (output.write) {
        state = output.conflict.isEmpty() ? QStringLiteral("ready")
                                          : QStringLiteral("%1, %2").arg(output.conflict, output.resolution);
      } else if (output.conflict.isEmpty()) {
        state = QStringLiteral("left out");
      } else {
        state = QStringLiteral("%1, %2").arg(output.conflict, output.resolution.isEmpty() ? QStringLiteral("unresolved")
                                                                                            : output.resolution);
      }
      break;
    case Output::State::Written:
      state = output.note.isEmpty() ? QStringLiteral("written") : QStringLiteral("written; %1").arg(output.note);
      break;
    case Output::State::Failed:
      state = QStringLiteral("failed: %1").arg(output.error);
      break;
    case Output::State::Skipped:
      state = QStringLiteral("skipped");
      break;
    }
    lines << QStringLiteral("%1 [%2]").arg(output.name, state);
  }
  return lines;
}

} // namespace mitcad::pack
