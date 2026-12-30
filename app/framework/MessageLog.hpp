// SPDX-License-Identifier: MIT
#pragma once

#include <deque>
#include <optional>
#include <vector>

#include <QDateTime>
#include <QJsonArray>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

#include "MessageBandTime.hpp"
#include "NoticeLevel.hpp"

namespace mitcad {

// What a message's details say (mitcad#4397, docs/ui-conventions.md "The
// message band": a send's warnings), as an import's report
// (PrintImportSummary): `window` the title of the view that shows them
// (Send Details), `log` the name its log lines start with (`Send details`),
// `title` the report's first line and `sections` its lines under their
// headings (none for the first), only those with lines. Empty for a
// message without details.
struct MessageDetails {
  QString window;
  QString log;
  QString title;
  QVector<QPair<QString, QStringList>> sections;

  bool isEmpty() const { return title.isEmpty() && sections.isEmpty(); }
  // The whole report as text: the title, then each section after an empty
  // line, under its heading.
  QString text() const;
};

// One message of the session's history (mitcad#1042): when it came, its
// level, its text and the feature it is about (its uid; empty when it is
// about none). A message repeated at once is one entry, counted. `action`:
// the label of the button the band shows with it (mitcad#1416: Update, Open
// Linked Design); empty for none. `source`: what raised it and lasts only
// while it is open (mitcad#1621: `sketch/editor`, `sketch/tool`, `sketch`,
// `command`); empty for a message of the window's own. `subject`: what an
// error is about, which a later success can put right (mitcad#2181:
// `parameter/<name>` for a refused command on a parameter,
// `feature/<uid>` for a failed feature; mitcad#3715: `command/<cmd>/<target>`
// for another refused model command, or `command/<cmd>/unreadable` for one
// the model could not read, refusalSubject); empty for none. `resolved`: put
// right since (MessageLog::resolve). `places`: what a message about no
// feature is about, painted while the pointer is over it (mitcad#3273: a
// CAM operation's refusal, the point where the tool would first cut into
// the part); empty for none. `number`: the entry's number in the session,
// 1, 2, … in the order the entries came (a repeated message keeps its
// entry's), which the log line `Message log entry <number>: <level>
// <text>` and the history row's tooltip both show (mitcad#4011), so that
// the message as the user read it, in the interface language, is found
// among the log's lines around it; 0 for an entry not recorded by add.
// `details`: what its row in the history opens (mitcad#4397: a send's
// warnings behind the count of its line); empty for none. `quiet`: a hint
// the band left out (mitcad#4535, MessageLog::setHintsShown): in the
// history as any other entry, never shown in full nor as the stub.
// `refusal`: an action refused because a command or a sketch is open, or
// the window is read-only (mitcad#4510: blocked Rename from the Browser or
// the Timeline), which the warning history lists with the warnings
// (inWarningHistory) though its level is Error. `files`: the files it is
// about (mitcad#7827: a linked file that is not there), absolute paths given
// as data by who raised it, never read from the text; empty for none.
struct MessageEntry {
  QDateTime time;
  NoticeLevel level = NoticeLevel::Hint;
  QString text;
  QString feature;
  int count = 1;
  QString action;
  QString source;
  QString subject;
  bool resolved = false;
  QJsonArray places;
  int number = 0;
  MessageDetails details;
  bool quiet = false;
  bool refusal = false;
  QStringList files;
};

// What the message band shows and the session's message history
// (mitcad#1042, docs/ui-conventions.md "The message band"), without
// widgets or timers: the band asks it what to show and tells it when a
// message's time ran out, the user closed it or the next command started.
//
// - A message is shown in full at once, unless a problem of a higher level
//   is shown: a hint does not push an error or a warning away (it goes to
//   the history only).
// - Hints, progress, information and successes fade after 6 s, a warning
//   after 10 s (expire); an error stays until the user closes it (close)
//   or starts the next command (commandStarted).
// - Those times are the default of Preferences › Display › Keep messages
//   in the band (mitcad#6253, setBandTime): 15 s and a warning 25 s, or
//   until closed, when no message fades and a cleared status line leaves
//   the message too: it stays until its ×, until a newer message of the
//   same or a higher level takes its place, or until what it is about
//   takes it away (clear, withdraw, sourceClosed). An error and a message
//   with a button keep their own rule.
// - Faded or closed, the band shows the latest message as a one-line stub,
//   which opens the history, when that message is a problem (a warning or
//   an error) or came with a button (leavesStub). A routine notice (a
//   hint, progress, information or a success without a button) leaves no
//   stub: the band shows nothing and its row is free for the other cards
//   (mitcad#3203); View › Message History still lists it.
// - An error of a source (a sketch's value editor or tool, the sketch, a
//   command panel; mitcad#1621) also goes when its source closes
//   (sourceClosed), as when it is closed.
// - Another design in the window (New, Open, recovery; mitcad#1174) clears
//   the band: neither the message shown in full nor the stub stays, until
//   the next message (clear). The history keeps them.
// - The stub's × (mitcad#5787) dismisses it the same way: the band shows
//   nothing until the next message it shows (dismiss); the history keeps
//   the entry and its details.
// - An error put right goes (mitcad#2181): when what it is about (its
//   subject) succeeds later, it goes from the band, shown in full or as
//   the stub, and the band shows nothing until the next message (resolve).
//   The history keeps it, marked put right. A refused model command's
//   error is about the command and its target (mitcad#3715,
//   commandSubject): only the same command's success on it puts it right.
//   One the model could not read (an unknown or a missing field,
//   mitcad#7729) acted on nothing: the same command's next success on any
//   target puts it right (refusalSubject, subjectsPutRight).
// - Hints kept out of the band (mitcad#4535, Preferences › Display › Show
//   hints in the message band off; setHintsShown): a hint without a button
//   that is not a notice goes to the history only, marked quiet; the band
//   goes on showing what it showed, in full or as the stub of the latest
//   message that is not quiet. Every other message is shown as above.
// - The history keeps this session's messages, newest first, at most
//   kMaxEntries of them; nothing is saved.
class MessageLog {
public:
  static constexpr int kMaxEntries = 500;

  // What the band shows: nothing (no message yet, or the latest one is a
  // routine notice that went), a message in full, or the stub of the
  // latest message.
  enum class Shown { None, Full, Stub };

  // Whether the message leaves its stub when it fades, is closed or
  // otherwise goes (mitcad#3203): a warning, an error, or a message with a
  // button; not a hint, progress, information or a success without one.
  static bool leavesStub(const MessageEntry& entry);

  // How long a message of the level is shown in full, in milliseconds; 0
  // for an error, which stays until it is closed or the next command
  // starts, and for every level with MessageBandTime::UntilClosed
  // (mitcad#6253).
  static int lifetime(NoticeLevel level, MessageBandTime time = MessageBandTime::Standard);
  // How long the message shown in full is shown, with the time chosen
  // (setBandTime); 0 when it does not fade: an error, a message with a
  // button (mitcad#1416), until closed, or no message in full.
  int fullLifetime() const;
  // The time chosen in Preferences (mitcad#6253; Standard by default).
  // Returns whether it changed.
  bool setBandTime(MessageBandTime time);
  MessageBandTime bandTime() const { return m_bandTime; }

  // A message: recorded in the history and shown in full unless a problem
  // of a higher level is shown (see above). Returns whether it is shown in
  // full now. An empty text records nothing and turns a message shown in
  // full that is not a problem into the stub (a cleared status line),
  // unless messages stay until closed (setBandTime).
  // `action`: the label of the message's button (mitcad#1416), or empty;
  // `source`: what raised it (MessageEntry::source), or empty.
  // `subject`: what an error is about (MessageEntry::subject), or empty.
  // `places`: what it is about (MessageEntry::places), or none; a message
  // repeated at once keeps the newest one's. `details`: what its history
  // row opens (MessageEntry::details), or none; the newest one's too.
  // `notice`: a hint that tells what an action did rather than what to do
  // next (a sketch's notice, mitcad#1051), shown also while hints are kept
  // out of the band (setHintsShown). A hint kept out is recorded quiet
  // (MessageEntry::quiet) and the band does not change.
  // `refusal`: an action refused (MessageEntry::refusal); a message
  // repeated at once is one once either of them was. `files`: the files it
  // is about (MessageEntry::files), or none; the newest one's.
  bool add(const QString& text, NoticeLevel level, const QString& feature, const QDateTime& time,
           const QString& action = QString(), const QString& source = QString(),
           const QString& subject = QString(), const QJsonArray& places = QJsonArray(),
           const MessageDetails& details = MessageDetails(), bool notice = false, bool refusal = false,
           const QStringList& files = QStringList());
  // Whether the band shows hints (mitcad#4535; Preferences › Display › Show
  // hints in the message band, on by default). Off, the hints that come
  // after it go to the history only (add); a hint shown in full now stays
  // its time. Returns whether it changed.
  bool setHintsShown(bool shown);
  bool hintsShown() const { return m_hintsShown; }

  // Whether the warning history (mitcad#4510, Show Warning History) lists
  // the entry: a warning, or an action refused at any level.
  static bool inWarningHistory(const MessageEntry& entry);
  // The entries the warning history lists, newest first by their time (a
  // repeated message at its latest time).
  std::vector<const MessageEntry*> warningHistory() const;

  // The message shown in full timed out: the stub, or nothing after a
  // routine notice (leavesStub). Not for an error.
  // Returns whether the band changed.
  bool expire();
  // The user closed the message shown in full: the stub, or nothing after
  // a routine notice (leavesStub). Returns whether the band changed.
  bool close();
  // The next command started: an error shown in full becomes the stub.
  // Returns whether the band changed.
  bool commandStarted();
  // Another design in the window (mitcad#1174): the band shows nothing,
  // neither a message in full (an error too) nor the stub, until the next
  // message; the history keeps them. Returns whether the band changed.
  bool clear();
  // The user dismissed the stub (mitcad#5787, its ×): the band shows
  // nothing and frees its row until the next message it shows, as after
  // clear; the history keeps the entry with its details. Only the stub: a
  // message shown in full is closed (close). Returns whether the band
  // changed.
  bool dismiss();
  // What a message was about is over (mitcad#1230: a section that cuts
  // again): when the message shown in full has this text, it becomes the
  // stub, a problem too; the history keeps it. Returns whether the band
  // changed.
  bool withdraw(const QString& text);
  // A source closed (mitcad#1621: the value editor closed or took its
  // value, the tool ended, the sketch finished, the panel's OK or Cancel):
  // when the message shown in full was raised by it, or by a source within
  // it (sourceCovers), it becomes the stub, an error too; the history
  // keeps it. Returns whether the band changed.
  bool sourceClosed(const QString& source);
  // Whether closing `closing` closes `raised`: the same source, or one
  // within it (`sketch` covers `sketch/tool` and `sketch/editor`). Never
  // for an empty source.
  static bool sourceCovers(const QString& closing, const QString& raised);
  // What errors were about was put right (mitcad#2181: a later command on
  // the same parameter succeeded, a successful command of the Parameters
  // dialog, a failed feature that computes again; mitcad#3715: the same
  // model command succeeded on the same target): every error whose
  // subject is `subject` or within it (sourceCovers: `parameter` covers
  // `parameter/width`) is resolved. Shown in full, it goes; the stub does
  // not show it (the band shows nothing until the next message). The
  // history keeps it. Returns whether the band changed.
  bool resolve(const QString& subject);
  // The error shown, in full or as the stub, that is about a subject
  // within `prefix` and not put right (`feature` for a failed
  // feature's); null for none.
  const MessageEntry* shownError(const QString& prefix) const;
  // What a refused model command is about (mitcad#3715), which the same
  // command's later success on the same target puts right:
  // `command/<cmd>/<target>`, the target being the fields that name what
  // the command acts on (`uid`, `feature`, `sketch`, `occurrence`, `path`,
  // `name` and the like) as `key=value` pairs joined by commas and
  // percent-encoded, so that no target covers another (sourceCovers), or
  // `design` for a command on the whole design (`reorient_design`). Empty
  // for a command without `cmd`.
  static QString commandSubject(const QJsonObject& command);
  // Whether the model refused a command because it could not read it
  // (mitcad#7729): an unknown or a missing field, a wrong type, an unknown
  // variant in it. `modelError`: the model's own English text (modelText).
  static bool commandUnreadable(const QString& modelError);
  // What the refusal `modelError` of a model command is about: the command
  // and its target (commandSubject), or `command/<cmd>/unreadable` when the
  // model could not read it, as the fields it was sent with name no target
  // then. Empty for a command without `cmd`.
  static QString refusalSubject(const QJsonObject& command, const QString& modelError);
  // What a model command's success puts right (resolve): its earlier
  // refusals on the same target, and those the model could not read,
  // whatever their fields. Empty for a command without `cmd`.
  static QStringList subjectsPutRight(const QJsonObject& command);

  Shown shown() const;
  // The message shown in full; null unless shown() is Full.
  const MessageEntry* full() const { return m_full ? &*m_full : nullptr; }
  // The latest message; null without a message.
  const MessageEntry* latest() const { return m_entries.empty() ? nullptr : &m_entries.front(); }
  // The message the stub shows (the latest that is not quiet); null unless
  // shown() is Stub.
  const MessageEntry* stub() const { return shown() == Shown::Stub ? banded() : nullptr; }
  // The latest entry that is not quiet (MessageEntry::quiet, mitcad#4535):
  // the band's latest message, which the stub is about; null without one.
  const MessageEntry* banded() const;

  // The session's messages, newest first.
  const std::deque<MessageEntry>& entries() const { return m_entries; }
  int size() const { return static_cast<int>(m_entries.size()); }

private:
  // `command/<cmd>/unreadable`; empty for a command without `cmd`.
  static QString unreadableSubject(const QJsonObject& command);

  std::deque<MessageEntry> m_entries;
  std::optional<MessageEntry> m_full; // shown in full
  bool m_cleared = false;             // no stub until the next message (clear)
  int m_numbered = 0;                 // the last entry's number (MessageEntry::number)
  bool m_hintsShown = true;           // hints in the band (setHintsShown, mitcad#4535)
  MessageBandTime m_bandTime = MessageBandTime::Standard; // setBandTime, mitcad#6253
};

} // namespace mitcad
