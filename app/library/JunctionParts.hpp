// SPDX-License-Identifier: MIT
#pragma once

// What Connection's and Connector's pickers list where profiles meet, and what
// they and Connector's panel say (mitcad#8172;
// app/command-notes/build-connections.md). Plain Qt Core; the unit test
// part_picker_data reads it.

#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad {

// An answer of library_build_candidates to a junction without what does not
// fit there: `refused` and `refused_connections` keep only the entries that
// fit but whose library needs a newer MitCad (`needs_mitcad`).
QJsonObject fittingAnswer(QJsonObject answer);

// Why libraries could not be read, for people: the answer's `error`, then each
// clone of its `unread`. Empty when all were read.
QStringList libraryProblems(const QJsonObject& answer);

// What the user is told beside what fits: libraryProblems, then what fits but
// waits for a newer MitCad.
QStringList junctionNotes(const QJsonObject& answer);

// What Connector's panel says of a junction beside its list.
struct JunctionSays {
  QString error;     // the panel's message, "" none
  QStringList quiet; // quiet lines in its text
};

// `notes` are junctionNotes. When nothing is offered and no note says why,
// `nothing` is said, each sentence once: as the message, or as a quiet line
// where the panel has another message (a connected junction, which waits for a
// change).
JunctionSays junctionSays(QStringList notes, bool offered, bool otherMessage, const QString& nothing);

} // namespace mitcad
