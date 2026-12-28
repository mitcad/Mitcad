// SPDX-License-Identifier: MIT
#pragma once

// What Windows knows of a session that ended without its clean end and
// without a crash dump (mitcad#7060), for the next start's log: so that a
// report's logs tell a crash from an end from outside. The session log
// (SessionLog.hpp) finds such a session; Windows writes a crash (Application
// Error) and a window closed because it did not answer (Application Hang)
// into its application log, with the process's id. It keeps no exit code of
// a process that is gone, and writes nothing of one that another program or
// the task manager ended.
//
// Reading the texts is Qt Core only (app.unit tests it on every platform).

#include <optional>

#include <QDateTime>
#include <QList>
#include <QString>

#include "SessionLog.hpp"

namespace mitcad::end_record {

// An event of Windows' application log about an end.
struct Event {
  bool hang = false;   // Application Hang, else Application Error
  QString program;     // "mitcad.exe"
  qint64 pid = 0;
  QString code;        // a crash's exception code, "0xc0000409"
  QString module;      // the module it was in, "ntdll.dll"
  QString offset;      // the place in it, "0x1ab2"
  QDateTime time;      // when Windows wrote it (UTC)
};

// The event as EvtRender writes it (its XML); nothing for another event or
// an unreadable one. The data's names are used where Windows writes them,
// else their order.
std::optional<Event> parseEvent(const QString& xml);

// The query of the application log for both events since `from`.
QString eventQuery(const QDateTime& from);

// What was found.
struct Known {
  QString unreadable;   // why the application log could not be read; "": it was
  QList<Event> events;  // of any process, the newest first
  QDateTime systemStart; // when Windows started; invalid: unknown
};

// The log's line about the end of `session` (EndedSession::session), a
// process `pid` of `program`, whose log was last written at `lastLine`:
// "How session-… ended: a crash (exception 0xc0000409 in ucrtbase.dll at
// 0x7286e), which Windows recorded at …", or plainly that nothing is known.
QString describe(const QString& session, qint64 pid, const QString& program, const QDateTime& lastLine,
                 const Known& known);

// Windows: logs that line of a session that left no dump, from a thread of
// its own, so that the start does not wait for the application log. Nothing
// for a session with a dump, for none, and elsewhere.
void logEndOf(const EndedSession& ended);

} // namespace mitcad::end_record
