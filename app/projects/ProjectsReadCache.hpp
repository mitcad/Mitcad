// SPDX-License-Identifier: MIT
#pragma once

// The projects as the last reads found them (mitcad#5090): every
// readProjects (the Projects panel's, the Start page's, the project
// picker's) remembers each project's entry by its folder, so that the
// project picker can show the projects at once when it opens and read them
// again behind them, instead of showing "Reading the projects…" until a
// whole new read is done. Plain Qt Core; shared by the reading threads.

#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad {

// Remembers the projects of a read (readProjects' answer, its `projects`
// entries): each by its root, a newer entry replacing an older one. An
// answer with an `error` is not remembered.
void rememberProjectsRead(const QJsonObject& answer);

// What earlier reads found of the projects readProjects(known,
// projectsFolder, hidden) lists, in its order: the known projects first,
// then the projects folder's (those remembered whose folder is directly in
// `projectsFolder`, neither known nor hidden) by their folder's name; only
// projects read before, each entry's `known` as this list has it.
// {"projects": [...]}, the list empty when none of them was read.
QJsonObject projectsReadBefore(const QStringList& known, const QString& projectsFolder, const QStringList& hidden);

// Forgets every read (the unit test).
void forgetProjectsRead();

} // namespace mitcad
