// SPDX-License-Identifier: MIT
// The choice for a held save of a MitCad Cloud project (someone saved first,
// a file gone or not editable), in words: what is asked and offered, and
// where the user's version is afterwards. Plain Qt Core; the dialog is
// CloudDialogs.hpp's askCloudChoice.
#pragma once

#include <QJsonObject>
#include <QString>
#include <QVector>

namespace mitcad {

struct HeldChoice {
  struct Option {
    QString id; // "keep_mine", "take_theirs", "save_copy" or "keep_local"
    QString text;
  };
  QString heading;
  QString words;
  QVector<Option> options; // the first is chosen at first
};

// The choice for `waiting`, an entry of the status's "waiting". A second file
// is offered only where the project takes one ("can_save_copy", mitcad#6664).
HeldChoice heldChoice(const QJsonObject& waiting);

// Where the user's version is after a choice: `resolved` is the core's answer
// (its "choice" is what was done), `root` the working copy's folder. "" when
// it uploads as the newest version.
QString resolvedText(const QJsonObject& resolved, const QString& root);

// Whether a choice put the service's file in the place of the user's, not
// when the file was saved again since the choice: that save stays there and
// waits for a choice of its own (mitcad#6838).
bool fileReplaced(const QJsonObject& resolved);

} // namespace mitcad
