// SPDX-License-Identifier: MIT
#pragma once

// The lines that reading a linked design again writes (app/COMMANDS.md
// "Lines of linked designs read again in an edit"): the `messages` of
// Update Link, Update All Links and opening, and the `link_messages` of a
// model command that read a design linked with its components and options
// again (mitcad#4253: Edit Options, or a parameter edit that moves a bound
// value, dropping a placement's own value of a joint the new options leave
// out). Each line in the words a person reads, with its level.

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

#include "../framework/NoticeLevel.hpp"

namespace mitcad {

// One line to show in the message area.
struct LinkLine {
  QString text;
  NoticeLevel level = NoticeLevel::Information;
  QStringList files; // the linked file it says was not read (mitcad#7827)
};

// Whether a line is about something not taken or lost (a file not
// followed, not read or not a design, an own value dropped): a warning;
// the others (a file taken, one up to date, an edit made in place taken
// now or later, a joint's name taken from its design, mitcad#7823) are
// information.
bool linkProblem(const QString& line);

// The lines of `messages`, each in its words (the agents' detail after
// them left to the log, mitcad#3920); empty ones left out. `unread`: the
// answer's `unread_files` (mitcad#7827), each file with its line as
// `messages` has it.
QList<LinkLine> linkLines(const QJsonArray& messages, const QJsonArray& unread = QJsonArray());

// The paths of an answer's `unread_files`, each once.
QStringList unreadLinkFiles(const QJsonArray& unread);

// The lines of a model command's answer, its `link_messages`
// (mitcad#4253); none for an answer without them.
QList<LinkLine> commandLinkLines(const QJsonObject& answer);

} // namespace mitcad
