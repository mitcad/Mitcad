// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <vector>

#include <QString>
#include <QtGlobal>

#include "LogNames.hpp"

namespace mitcad::mcp {

// The application's latest log lines (mitcad#265, mitcad#269): its own
// qDebug, qInfo, qWarning and qCritical messages (command refusals among
// them), each with a sequence number, in a ring of the newest 5000 lines
// and at most 8 MiB, whether or not the debug log writes them to a file.
// A line's text is cut so that its formatted line stays under
// kMaxLogLineBytes in UTF-8, with a marker of what was cut (mitcad#935): a
// client's input repeated in a message cannot fill memory or the file. Live MCP's ui_log
// and the problem reports (report/ReportCenter) read it, and the debug log
// (framework/DebugLog.hpp) starts its file with it.
//
// main() installs the handler once, for the whole run, after the UI test
// driver's: it passes every message on to the one installed before it
// (stderr, the test driver), then to the sinks (the session log's file,
// mitcad#1896, and the debug log's). When stderr is a terminal at the
// install (not on Windows, not with MITCAD_LOG_STDERR=1, not under the UI
// test driver), only warning, critical and fatal messages go on to that
// handler; the ring and its sinks still get every line (mitcad#2213).
// The longest formatted line (formatLogLine) the ring keeps, in UTF-8
// bytes, for a thread name of up to 400 characters.
constexpr qsizetype kMaxLogLineBytes = 4096;
// The ring's newest lines a problem report offers (mitcad#269).
constexpr int kReportLogLines = 150;

struct LogLine {
  quint64 sequence = 0;
  QString level; // debug, info, warning, critical, fatal
  QString text;
  qint64 time = 0; // milliseconds since the epoch
  QString thread;  // the thread's name when it is not the GUI thread, else empty
  // From which character of `text` an agent does not get it (logWithheld,
  // mitcad#6274); -1: none of it was logged so.
  qsizetype withheldFrom = -1;
  // Where the user's names are in `text` (mitcad#6885, mcp/LogNames.hpp):
  // a report's log has <file>, <project> or <component> there.
  std::vector<logname::Span> names;
};

// Installs the handler once; removeLogRing() puts the previous one back.
void installLogRing();
void removeLogRing();
// The newest lines after `since` (0: all kept), at most `limit` of them, in
// order; `next` gets the sequence number the next line will have and
// `dropped` whether lines after `since` are no longer kept.
std::vector<LogLine> logLines(quint64 since, int limit, quint64* next = nullptr, bool* dropped = nullptr);

// A line's text as an agent's ui_log gives it (mitcad#5776, mitcad#6100): the
// lines about comments (the panel's, the comment dialog's, the commands')
// without the comments', replies' and resolutions' texts, their authors and
// their images' names, approved or not: ui_log is no way around the review.
// Every other text is unchanged.
QString agentLogText(const QString& text);
// The same of a line of the ring: of one logged with logWithheld its start
// and that the rest is not shown.
QString agentLogText(const LogLine& line);

// Logs `shown` + `withheld` as one line (an info message, or a debug one).
// The log, its files and the UI tests get it whole; an agent's ui_log and
// ui_command's log get only `shown` (mitcad#6274): for what a person types
// in a field marked with agent::markPrivateFromAgents, where the line's
// words (a dialog's title in the interface language) do not tell that it is
// a comment's.
void logWithheld(const QString& shown, const QString& withheld, QtMsgType type = QtInfoMsg);

// "2026-10-14 09:30:12.345 warning  [model worker] text": the time in ms
// (local), the level, the thread when it is not the GUI thread, the text
// (its further lines indented).
QString formatLogLine(const LogLine& line);

// Gets every line once it is in the ring, on the thread that logged it,
// outside the ring's lock (the debug log's file); nullptr for none. A
// message the sink itself causes is not passed to it again.
using LogSink = void (*)(QtMsgType type, const LogLine& line);
void setLogSink(LogSink sink);
// The session log's sink (framework/SessionLog.hpp, mitcad#1896), called
// before the debug log's, likewise.
void setSessionLogSink(LogSink sink);

// What the ring's lines take, about, in bytes (at most 8 MiB, mitcad#935).
std::size_t logRingBytes();

} // namespace mitcad::mcp
