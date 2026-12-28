// SPDX-License-Identifier: MIT
// The Browser's CAM rows as the design's services name them (mitcad#7223):
// a setup, an operation and a toolpath pattern as the target of a comment,
// a node of the dependencies and a line of a comparison
// (`{"cam_setup": 1}`, `{"cam_operation": 4}`, and `{"cam_pattern": 4}`,
// a pattern by one of its operations). Read from the CAM answer's setups;
// plain Qt Core (the unit test cam_rows).
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QVector>

#include <utility>

namespace mitcad {

struct CamRow {
  enum class Kind { None, Setup, Operation, Pattern };
  Kind kind = Kind::None;
  // As the Browser's row has it: the setup's or the operation's id, a
  // pattern's "<setup>:<place in the setup's patterns>".
  QString uid;
  QString name;

  bool isValid() const { return kind != Kind::None; }
};

// The row of a target in the design as it is; none when the target is
// deleted, or no CAM target.
CamRow camRowOf(const QJsonObject& target, const QJsonArray& setups);

// The target of a row; empty when the design has no such row any more.
QJsonObject camRowTarget(CamRow::Kind kind, const QString& uid, const QJsonArray& setups);

// The rows that comments mark (the Browser's comment mark): each target
// still in the design with its comment's words, a row's several comments
// under each other in the order given; a target of no CAM row is left out.
struct CamRowNote {
  CamRow row;
  QString text;
};
QVector<CamRowNote> camRowNotes(const QVector<std::pair<QJsonObject, QString>>& comments, const QJsonArray& setups);

// The icon (app/icons) of an operation by its toolpath's `state`: up to
// date, out of date, suppressed, else not made.
QString camOperationIcon(const QString& state);

} // namespace mitcad
