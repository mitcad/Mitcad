// SPDX-License-Identifier: MIT
#pragma once

// The projects as the last reads found them (mitcad#5090): every
// readProjects (the Projects panel's, the Start page's, the project
// picker's) remembers each project's entry by its folder, so that the
// project picker can show the projects at once when it opens and read them
// again behind them, instead of showing "Reading the projects…" until a
// whole new read is done. Kept on disk across runs (mitcad#6128), so that
// the Start page shows them at once at start: `rows.json` in
// projectReadsFolder(), a cache whose loss costs one full read. The edit
// locks are not kept there: they are a run's own. Plain Qt Core; shared by
// the reading threads.

#include <QDateTime>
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

// A whole read (the known projects and the projects folder) listed only
// these: the others remembered (removed, moved, no longer listed) go.
void keepOnlyProjectsRead(const QJsonObject& answer);

// A design's preset as its file says (mitcad#3547, ProjectsTree.cpp), and
// whether the file could be read at all. Remembered with the size and time
// the file had, so that it is read again only once it changed.
struct FilePreset {
  QString id;
  bool read = false;
};
// The preset remembered for the file at `path` as it is now (false: none).
bool presetReadBefore(const QString& path, qint64 size, const QDateTime& modified, FilePreset* preset);
void rememberPreset(const QString& path, qint64 size, const QDateTime& modified, const FilePreset& preset);

// The folder what is remembered is kept in for the next runs, the core's
// part (keep_project_reads_in) too: MITCAD_PROJECT_READS ("off": none), else
// `project-reads` in MITCAD_SETTINGS_DIR (a test's settings of its own) or in
// the user's cache folder. "" none.
QString projectReadsFolder();

// Writes what is remembered to projectReadsFolder(), when it changed since
// it was written or read last. On the reading thread.
void saveProjectsRead();

// Forgets every read of this run. `reload`: the next use reads those kept
// on disk, as a new run does; else they are not looked at (the unit test).
void forgetProjectsRead(bool reload = false);

} // namespace mitcad
