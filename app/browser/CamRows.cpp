// SPDX-License-Identifier: MIT
#include "CamRows.hpp"

#include <QJsonValue>

namespace mitcad {
namespace {

QString nameOf(const QJsonObject& object) { return object.value(QStringLiteral("name")).toString(); }

QJsonArray listOf(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toArray(); }

} // namespace

CamRow camRowOf(const QJsonObject& target, const QJsonArray& setups) {
  const int setupId = target.value(QStringLiteral("cam_setup")).toInt();
  const int operationId = target.value(QStringLiteral("cam_operation")).toInt();
  const int memberId = target.value(QStringLiteral("cam_pattern")).toInt();
  for (const QJsonValue& value : setups) {
    const QJsonObject setup = value.toObject();
    const int id = setup.value(QStringLiteral("id")).toInt();
    if (setupId != 0) {
      if (id == setupId) {
        return {CamRow::Kind::Setup, QString::number(id), nameOf(setup)};
      }
      continue;
    }
    if (operationId != 0) {
      for (const QJsonValue& entry : listOf(setup, "operations")) {
        const QJsonObject operation = entry.toObject();
        if (operation.value(QStringLiteral("id")).toInt() == operationId) {
          return {CamRow::Kind::Operation, QString::number(operationId), nameOf(operation)};
        }
      }
      continue;
    }
    if (memberId != 0) {
      const QJsonArray patterns = listOf(setup, "patterns");
      for (qsizetype at = 0; at < patterns.size(); ++at) {
        const QJsonObject pattern = patterns.at(at).toObject();
        for (const QJsonValue& member : listOf(pattern, "operations")) {
          if (member.toInt() == memberId) {
            return {CamRow::Kind::Pattern, QStringLiteral("%1:%2").arg(id).arg(at), nameOf(pattern)};
          }
        }
      }
    }
  }
  return {};
}

QJsonObject camRowTarget(CamRow::Kind kind, const QString& uid, const QJsonArray& setups) {
  if (kind == CamRow::Kind::Setup || kind == CamRow::Kind::Operation) {
    const QJsonObject target{
        {kind == CamRow::Kind::Setup ? QStringLiteral("cam_setup") : QStringLiteral("cam_operation"), uid.toInt()}};
    return camRowOf(target, setups).isValid() ? target : QJsonObject();
  }
  if (kind == CamRow::Kind::Pattern) {
    const int setupId = uid.section(QLatin1Char(':'), 0, 0).toInt();
    const int place = uid.section(QLatin1Char(':'), 1, 1).toInt();
    for (const QJsonValue& value : setups) {
      const QJsonObject setup = value.toObject();
      if (setup.value(QStringLiteral("id")).toInt() != setupId) {
        continue;
      }
      const int first = listOf(listOf(setup, "patterns").at(place).toObject(), "operations").at(0).toInt();
      return first != 0 ? QJsonObject{{QStringLiteral("cam_pattern"), first}} : QJsonObject();
    }
  }
  return {};
}

QVector<CamRowNote> camRowNotes(const QVector<std::pair<QJsonObject, QString>>& comments, const QJsonArray& setups) {
  QVector<CamRowNote> notes;
  for (const auto& [target, text] : comments) {
    const CamRow row = camRowOf(target, setups);
    if (!row.isValid()) {
      continue;
    }
    bool joined = false;
    for (CamRowNote& note : notes) {
      if (note.row.kind == row.kind && note.row.uid == row.uid) {
        note.text += QLatin1Char('\n') + text;
        joined = true;
        break;
      }
    }
    if (!joined) {
      notes.append({row, text});
    }
  }
  return notes;
}

QString camOperationIcon(const QString& state) {
  return state == QStringLiteral("up_to_date")    ? QStringLiteral("cnc-op-current")
         : state == QStringLiteral("out_of_date") ? QStringLiteral("cnc-op-outdated")
         : state == QStringLiteral("suppressed")  ? QStringLiteral("cnc-op-suppressed")
                                                  : QStringLiteral("cnc-op-pending");
}

} // namespace mitcad
