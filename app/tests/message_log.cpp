// SPDX-License-Identifier: MIT
// The message band's rules and the session's message history (mitcad#1042,
// docs/ui-conventions.md "The message band"): hints and information fade
// after 6 s, a warning after 10 s, an error stays until it is closed or the
// next command starts; a hint does not push a problem away; faded, the
// band is the stub of the latest message when that is a problem or came
// with a button, and nothing after a routine notice (mitcad#3203); the
// history is newest first, a repeated message one entry, at most
// kMaxEntries. A refused model command's error is put right by the same
// command's success on the same target (mitcad#3715). A message's details
// (mitcad#4397: a send's warnings behind its count) stay with its entry, a
// warning's lifetime and stub unchanged.
#include "UnitTests.hpp"
#include "framework/MessageLog.hpp"

#include <cstdio>
#include <initializer_list>

#include <QDate>
#include <QDateTime>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QPair>
#include <QString>
#include <QTime>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "message_log.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QDateTime at(int second) { return QDateTime(QDate(2026, 11, 1), QTime(12, 0, 0).addSecs(second)); }

void lifetimeTests() {
  CHECK(MessageLog::lifetime(NoticeLevel::Hint) == 6000);
  CHECK(MessageLog::lifetime(NoticeLevel::Progress) == 6000);
  CHECK(MessageLog::lifetime(NoticeLevel::Information) == 6000);
  CHECK(MessageLog::lifetime(NoticeLevel::Success) == 6000);
  CHECK(MessageLog::lifetime(NoticeLevel::Warning) == 10000);
  CHECK(MessageLog::lifetime(NoticeLevel::Error) == 0); // until closed or the next command
}

void bandTests() {
  MessageLog log;
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(log.full() == nullptr && log.latest() == nullptr);

  // A hint in full, then faded: no stub, the band's row is free
  // (mitcad#3203); the history keeps it.
  CHECK(log.add(QStringLiteral("Done."), NoticeLevel::Hint, QString(), at(0)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.full()->text == QStringLiteral("Done."));
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(log.stub() == nullptr);
  CHECK(log.latest()->text == QStringLiteral("Done."));
  CHECK(!log.expire()); // nothing in full any more

  // An error stays: it does not time out, a hint after it goes to the
  // history only, a command started closes it.
  CHECK(log.add(QStringLiteral("Fillet2: too large"), NoticeLevel::Error, QStringLiteral("F5"), at(1)));
  CHECK(!log.expire());
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(!log.add(QStringLiteral("Pick a face"), NoticeLevel::Hint, QString(), at(2)));
  CHECK(log.full()->text == QStringLiteral("Fillet2: too large"));
  CHECK(log.latest()->text == QStringLiteral("Pick a face"));
  CHECK(!log.add(QStringLiteral("A warning"), NoticeLevel::Warning, QString(), at(3)));
  CHECK(log.full()->level == NoticeLevel::Error);
  // A cleared status line does not take an error away either.
  CHECK(!log.add(QString(), NoticeLevel::Hint, QString(), at(3)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.commandStarted());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.stub()->text == QStringLiteral("A warning")); // the stub is the latest

  // A newer error replaces the one shown; closed by the user.
  CHECK(log.add(QStringLiteral("First"), NoticeLevel::Error, QString(), at(4)));
  CHECK(log.add(QStringLiteral("Second"), NoticeLevel::Error, QString(), at(5)));
  CHECK(log.full()->text == QStringLiteral("Second"));
  CHECK(log.close());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(!log.close());

  // A warning: times out, a hint does not push it away, the next command
  // leaves it; an error after it does.
  CHECK(log.add(QStringLiteral("Overhangs"), NoticeLevel::Warning, QString(), at(6)));
  CHECK(!log.add(QStringLiteral("Done."), NoticeLevel::Hint, QString(), at(7)));
  CHECK(!log.commandStarted());
  CHECK(log.full()->text == QStringLiteral("Overhangs"));
  CHECK(log.add(QStringLiteral("Not written"), NoticeLevel::Error, QString(), at(8)));
  CHECK(log.close());
  CHECK(log.add(QStringLiteral("Overhangs"), NoticeLevel::Warning, QString(), at(9)));
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::Stub);

  // A hint replaces a hint; a cleared status line takes it, leaving no
  // stub (mitcad#3203).
  CHECK(log.add(QStringLiteral("One"), NoticeLevel::Hint, QString(), at(10)));
  CHECK(log.add(QStringLiteral("Two"), NoticeLevel::Information, QString(), at(11)));
  CHECK(log.full()->text == QStringLiteral("Two"));
  CHECK(!log.add(QString(), NoticeLevel::Hint, QString(), at(12)));
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(log.latest()->text == QStringLiteral("Two"));
}

// Routine notices free the band's row (mitcad#3203): a hint, progress,
// information or a success without a button leaves no stub when it fades
// or is closed, and a later message shows in full again; a warning, an
// error and a message with a button keep their stub. The history keeps
// them all.
void routineTests() {
  for (const NoticeLevel level :
       {NoticeLevel::Hint, NoticeLevel::Progress, NoticeLevel::Information, NoticeLevel::Success}) {
    MessageEntry entry;
    entry.level = level;
    CHECK(!MessageLog::leavesStub(entry));
    entry.action = QStringLiteral("Update");
    CHECK(MessageLog::leavesStub(entry));
  }
  for (const NoticeLevel level : {NoticeLevel::Warning, NoticeLevel::Error}) {
    MessageEntry entry;
    entry.level = level;
    CHECK(MessageLog::leavesStub(entry));
  }

  MessageLog log;
  // An export without warnings: its confirmation in full, then faded.
  const QString exported = QStringLiteral("Exported block.step");
  CHECK(log.add(exported, NoticeLevel::Information, QString(), at(0)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.full()->text == exported);
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(log.stub() == nullptr);
  // Again, closed (x) while it shows in full.
  CHECK(log.add(exported, NoticeLevel::Information, QString(), at(1)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.close());
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(!log.close());
  // A command's plain completion hint, faded; then a success, closed.
  CHECK(log.add(QStringLiteral("Done."), NoticeLevel::Hint, QString(), at(2)));
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(log.add(QStringLiteral("Saved."), NoticeLevel::Success, QString(), at(3)));
  CHECK(log.close());
  CHECK(log.shown() == MessageLog::Shown::None);
  // Progress: faded, no stub.
  CHECK(log.add(QStringLiteral("Reading"), NoticeLevel::Progress, QString(), at(4)));
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::None);
  // The history has every one of them, newest first.
  CHECK(log.size() == 4);
  CHECK(log.entries().at(0).text == QStringLiteral("Reading"));
  CHECK(log.entries().at(1).text == QStringLiteral("Saved."));
  CHECK(log.entries().at(2).text == QStringLiteral("Done."));
  CHECK(log.entries().at(3).text == exported);
  CHECK(log.entries().at(3).count == 2);

  // A warning still fades to its stub, an error closed too.
  CHECK(log.add(QStringLiteral("Overhangs"), NoticeLevel::Warning, QString(), at(5)));
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.stub()->text == QStringLiteral("Overhangs"));
  CHECK(log.add(QStringLiteral("Not written"), NoticeLevel::Error, QString(), at(6)));
  CHECK(!log.expire()); // an error does not time out
  CHECK(log.close());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.stub()->text == QStringLiteral("Not written"));
  // A routine notice after the stub of a problem shows in full, and then
  // leaves nothing.
  CHECK(log.add(QStringLiteral("Done."), NoticeLevel::Hint, QString(), at(7)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::None);
  // A message with a button keeps its stub once it is closed.
  CHECK(log.add(QStringLiteral("part.mitcad changed"), NoticeLevel::Information, QString(), at(8),
                QStringLiteral("Update")));
  CHECK(log.close());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.stub()->text == QStringLiteral("part.mitcad changed"));
}

// Another design in the window (mitcad#1174): the band shows nothing, an
// error neither, nor the stub, until the next message; the history keeps
// them.
void clearTests() {
  MessageLog log;
  CHECK(!log.clear()); // nothing shown: nothing changes
  CHECK(log.shown() == MessageLog::Shown::None);

  // An error in full: gone, without its stub.
  CHECK(log.add(QStringLiteral("Nothing to pick there"), NoticeLevel::Error, QString(), at(0)));
  CHECK(log.clear());
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(log.full() == nullptr && log.stub() == nullptr);
  CHECK(log.latest()->text == QStringLiteral("Nothing to pick there")); // in the history
  CHECK(log.size() == 1);
  CHECK(!log.expire() && !log.close() && !log.commandStarted());
  // A cleared status line brings no stub back.
  CHECK(!log.add(QString(), NoticeLevel::Hint, QString(), at(1)));
  CHECK(log.shown() == MessageLog::Shown::None);

  // The next message is shown in full, then its stub as before (a
  // warning's: a hint leaves none, mitcad#3203).
  CHECK(log.add(QStringLiteral("Create a sketch"), NoticeLevel::Warning, QString(), at(2)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.stub()->text == QStringLiteral("Create a sketch"));

  // A stub: gone too.
  CHECK(log.clear());
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(!log.clear());
  CHECK(log.size() == 2);
}

// A withdrawn message (mitcad#1230): the warning shown in full with that
// text becomes the stub, a warning too; another text, or a message no
// longer shown in full, changes nothing; the history keeps it.
void withdrawTests() {
  MessageLog log;
  const QString warning = QStringLiteral("Section1 could not cut Body1; it is shown whole.");
  CHECK(!log.withdraw(warning)); // nothing shown
  const QString details = QStringLiteral("Section1: Body1: the boolean failed");
  CHECK(log.add(details, NoticeLevel::Information, QString(), at(0)));
  CHECK(log.add(warning, NoticeLevel::Warning, QString(), at(0)));
  CHECK(!log.withdraw(QStringLiteral("Another warning.")));
  CHECK(!log.withdraw(QString()));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.withdraw(warning));
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.stub()->text == warning);
  CHECK(!log.withdraw(warning)); // already the stub
  CHECK(log.size() == 2);
  CHECK(log.entries().at(1).text == details);
  // A newer message shown in full is not the warning: it stays.
  CHECK(log.add(warning, NoticeLevel::Warning, QString(), at(1)));
  CHECK(log.add(QStringLiteral("Nothing to pick there"), NoticeLevel::Error, QString(), at(2)));
  CHECK(!log.withdraw(warning));
  CHECK(log.full()->text == QStringLiteral("Nothing to pick there"));
}

// An error of a source (mitcad#1621): it goes to the stub when its source,
// or a source it is within, closes; another source, a source within it, or
// a message no longer shown in full changes nothing; the history keeps it.
void sourceTests() {
  CHECK(MessageLog::sourceCovers(QStringLiteral("sketch"), QStringLiteral("sketch")));
  CHECK(MessageLog::sourceCovers(QStringLiteral("sketch"), QStringLiteral("sketch/tool")));
  CHECK(MessageLog::sourceCovers(QStringLiteral("sketch"), QStringLiteral("sketch/editor")));
  CHECK(!MessageLog::sourceCovers(QStringLiteral("sketch/tool"), QStringLiteral("sketch")));
  CHECK(!MessageLog::sourceCovers(QStringLiteral("sketch/tool"), QStringLiteral("sketch/editor")));
  CHECK(!MessageLog::sourceCovers(QStringLiteral("sketch"), QStringLiteral("sketches")));
  CHECK(!MessageLog::sourceCovers(QString(), QString()));
  CHECK(!MessageLog::sourceCovers(QStringLiteral("command"), QString()));

  MessageLog log;
  const QString empty = QStringLiteral("Enter a value.");
  CHECK(!log.sourceClosed(QStringLiteral("sketch/editor"))); // nothing shown
  CHECK(log.add(empty, NoticeLevel::Error, QString(), at(0), QString(), QStringLiteral("sketch/editor")));
  CHECK(log.full()->source == QStringLiteral("sketch/editor"));
  CHECK(!log.sourceClosed(QStringLiteral("sketch/tool")));
  CHECK(!log.sourceClosed(QStringLiteral("command")));
  CHECK(!log.sourceClosed(QString()));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.sourceClosed(QStringLiteral("sketch/editor")));
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.stub()->text == empty);
  CHECK(!log.sourceClosed(QStringLiteral("sketch/editor"))); // already the stub
  CHECK(log.size() == 1);

  // The sketch finishing takes its tool's error.
  const QString refused = QStringLiteral("Line not added: the sketch cannot be solved");
  CHECK(log.add(refused, NoticeLevel::Error, QString(), at(1), QString(), QStringLiteral("sketch/tool")));
  CHECK(log.sourceClosed(QStringLiteral("sketch")));
  CHECK(log.stub()->text == refused);

  // An error of no source (a failed feature) stays until it is closed or
  // the next command starts.
  const QString failed = QStringLiteral("Fillet2: the radius is too large");
  CHECK(log.add(failed, NoticeLevel::Error, QStringLiteral("F4"), at(2)));
  CHECK(!log.sourceClosed(QStringLiteral("sketch")));
  CHECK(!log.sourceClosed(QStringLiteral("command")));
  CHECK(log.full()->text == failed);
  CHECK(log.commandStarted());

  // The same text again from another source: the newest source counts.
  CHECK(log.add(empty, NoticeLevel::Error, QString(), at(3), QString(), QStringLiteral("command")));
  CHECK(log.add(empty, NoticeLevel::Error, QString(), at(4), QString(), QStringLiteral("sketch/editor")));
  CHECK(log.entries().front().count == 2);
  CHECK(!log.sourceClosed(QStringLiteral("command")));
  CHECK(log.sourceClosed(QStringLiteral("sketch/editor")));

  // A hint after the error goes to the history only; the error going
  // leaves no stub, as the latest is that hint (mitcad#3203).
  CHECK(log.add(empty, NoticeLevel::Error, QString(), at(5), QString(), QStringLiteral("sketch/editor")));
  CHECK(!log.add(QStringLiteral("Pick the first point"), NoticeLevel::Hint, QString(), at(6)));
  CHECK(log.sourceClosed(QStringLiteral("sketch/editor")));
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(log.latest()->text == QStringLiteral("Pick the first point"));
  CHECK(log.entries().at(1).text == empty);
}

// The warning history (mitcad#4510, Show Warning History): the warnings and
// the actions refused, newest first by time, each once; a refused action is
// an error that keeps the band's rules for errors; the history lists all.
void warningHistoryTests() {
  MessageLog log;
  const QString blocked = QStringLiteral("Finish the command or the sketch first.");
  log.add(QStringLiteral("Fillet2: too large"), NoticeLevel::Error, QStringLiteral("F5"), at(0));
  log.add(QStringLiteral("Shell1: a face was left out"), NoticeLevel::Warning, QStringLiteral("F6"), at(1));
  log.add(QStringLiteral("Saved."), NoticeLevel::Information, QString(), at(2));
  CHECK(log.add(blocked, NoticeLevel::Error, QString(), at(3), QString(), QString(), QString(), QJsonArray(),
                MessageDetails(), false, true));
  // A refusal is an error in the band: shown in full until it is closed or
  // the next command starts.
  CHECK(log.full() != nullptr && log.full()->level == NoticeLevel::Error && log.full()->refusal);
  CHECK(log.expire() == false);
  // Refused again: one entry, counted, at its latest time.
  log.add(blocked, NoticeLevel::Error, QString(), at(5), QString(), QString(), QString(), QJsonArray(),
          MessageDetails(), false, true);
  CHECK(log.size() == 4);
  CHECK(log.latest()->count == 2 && log.latest()->time == at(5) && log.latest()->refusal);
  // The same text again without the mark stays one listed entry.
  log.add(blocked, NoticeLevel::Error, QString(), at(6));
  CHECK(log.size() == 4 && log.latest()->count == 3 && log.latest()->refusal);
  CHECK(MessageLog::inWarningHistory(*log.latest()));
  // Listed: the refusal and the warning, newest first; not the failed
  // feature's error nor the information.
  const std::vector<const MessageEntry*> listed = log.warningHistory();
  CHECK(listed.size() == 2);
  if (listed.size() == 2) {
    CHECK(listed[0]->text == blocked);
    CHECK(listed[1]->level == NoticeLevel::Warning);
    CHECK(listed[1]->feature == QStringLiteral("F6"));
  }
  // The history keeps every level.
  CHECK(log.entries().size() == 4);
  // A warning that comes again later, after other messages, is a new entry
  // and comes first.
  log.add(QStringLiteral("Shell1: a face was left out"), NoticeLevel::Warning, QStringLiteral("F6"), at(7));
  const std::vector<const MessageEntry*> again = log.warningHistory();
  CHECK(again.size() == 3);
  if (again.size() == 3) {
    CHECK(again[0]->level == NoticeLevel::Warning && again[0]->time == at(7));
    CHECK(again[1]->text == blocked);
    CHECK(again[2]->time == at(1));
  }
  // Not a refusal: an ordinary error.
  MessageEntry error;
  error.level = NoticeLevel::Error;
  CHECK(!MessageLog::inWarningHistory(error));
  error.refusal = true;
  CHECK(MessageLog::inWarningHistory(error));
}

void historyTests() {
  MessageLog log;
  log.add(QStringLiteral("Fillet2: too large"), NoticeLevel::Error, QStringLiteral("F5"), at(0));
  log.add(QStringLiteral("Done."), NoticeLevel::Hint, QString(), at(1));
  log.add(QStringLiteral("Done."), NoticeLevel::Hint, QString(), at(2)); // repeated: counted
  log.add(QString(), NoticeLevel::Hint, QString(), at(3));               // nothing recorded
  CHECK(log.size() == 2);
  // Newest first, with its time, level, text and feature.
  CHECK(log.entries().at(0).text == QStringLiteral("Done."));
  CHECK(log.entries().at(0).count == 2);
  CHECK(log.entries().at(0).time == at(2));
  CHECK(log.entries().at(1).level == NoticeLevel::Error);
  CHECK(log.entries().at(1).feature == QStringLiteral("F5"));
  CHECK(log.entries().at(1).count == 1);
  // The same text at another level is another entry.
  log.add(QStringLiteral("Done."), NoticeLevel::Information, QString(), at(4));
  CHECK(log.size() == 3);
  // Numbered in the order they came, a repeated message keeping its
  // entry's number (mitcad#4011: the log line and the row's tooltip).
  CHECK(log.entries().at(2).number == 1);
  CHECK(log.entries().at(1).number == 2);
  CHECK(log.entries().at(0).number == 3);
  // At most kMaxEntries, the oldest dropped.
  for (int i = 0; i < MessageLog::kMaxEntries + 10; ++i) {
    log.add(QStringLiteral("Message %1").arg(i), NoticeLevel::Information, QString(), at(10 + i));
  }
  CHECK(log.size() == MessageLog::kMaxEntries);
  CHECK(log.entries().front().text == QStringLiteral("Message %1").arg(MessageLog::kMaxEntries + 9));
  CHECK(log.entries().back().text == QStringLiteral("Message 10"));
  // The numbers go on past the dropped ones.
  CHECK(log.entries().front().number == 3 + MessageLog::kMaxEntries + 10);
  CHECK(log.entries().back().number == 3 + 11);
}

// A message with a button (mitcad#1416): it waits for its answer; a hint, a
// progress line or a cleared status line goes to the history only; a newer
// message of another level takes its place, and closing it makes it the
// stub.
void actionTests() {
  MessageLog log;
  const QString changed = QStringLiteral("part.mitcad changed");
  CHECK(log.add(changed, NoticeLevel::Information, QString(), at(0), QStringLiteral("Update")));
  CHECK(log.full()->action == QStringLiteral("Update"));
  CHECK(!log.add(QStringLiteral("Opening holder.mitcad"), NoticeLevel::Hint, QString(), at(1)));
  CHECK(!log.add(QStringLiteral("Reading"), NoticeLevel::Progress, QString(), at(2)));
  CHECK(!log.add(QString(), NoticeLevel::Hint, QString(), at(3)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.full()->text == changed);
  CHECK(log.latest()->text == QStringLiteral("Reading"));
  CHECK(log.add(QStringLiteral("Saved."), NoticeLevel::Information, QString(), at(4)));
  CHECK(log.full()->action.isEmpty());
  CHECK(log.add(changed, NoticeLevel::Information, QString(), at(5), QStringLiteral("Update")));
  CHECK(log.close());
  CHECK(log.shown() == MessageLog::Shown::Stub); // a message with a button keeps its stub (mitcad#3203)
  CHECK(log.add(QStringLiteral("Done."), NoticeLevel::Hint, QString(), at(6))); // nothing waits now
}

// The summary of an explicit recompute (mitcad#2864: Recompute All posts
// it as a hint, MainWindow::reportRecompute): shown in full in an empty
// band and kept in the history, a run of no feature too; a warning, an
// error or a message whose button waits keeps its place, the summary going
// to the history only.
void recomputeSummaryTests() {
  const QString none = QStringLiteral("Recomputed 0 feature(s) in 0.4 ms");
  const QString three = QStringLiteral("Recomputed 3 feature(s) in 12.5 ms");
  {
    MessageLog log;
    CHECK(log.add(none, NoticeLevel::Hint, QString(), at(0)));
    CHECK(log.full()->text == none);
    CHECK(log.expire());
    CHECK(log.shown() == MessageLog::Shown::None); // a hint leaves no stub (mitcad#3203)
    CHECK(log.latest()->text == none);
    CHECK(log.add(three, NoticeLevel::Hint, QString(), at(1)));
    CHECK(log.size() == 2 && log.entries().front().text == three);
  }
  for (const NoticeLevel problem : {NoticeLevel::Warning, NoticeLevel::Error}) {
    MessageLog log;
    CHECK(log.add(QStringLiteral("Fillet2: too large"), problem, QStringLiteral("F4"), at(0)));
    CHECK(!log.add(three, NoticeLevel::Hint, QString(), at(1)));
    CHECK(log.full()->level == problem);
    CHECK(log.latest()->text == three);
  }
  {
    MessageLog log;
    const QString changed = QStringLiteral("part.mitcad changed");
    CHECK(log.add(changed, NoticeLevel::Information, QString(), at(0), QStringLiteral("Update")));
    CHECK(!log.add(three, NoticeLevel::Hint, QString(), at(1)));
    CHECK(log.full()->text == changed && log.full()->action == QStringLiteral("Update"));
    CHECK(log.latest()->text == three);
  }
  {
    // Another design cleared the band: the history still has the summary.
    MessageLog log;
    CHECK(log.add(three, NoticeLevel::Hint, QString(), at(0)));
    CHECK(log.clear());
    CHECK(log.shown() == MessageLog::Shown::None);
    CHECK(log.size() == 1 && log.entries().front().text == three);
  }
}

} // namespace

// An error put right goes (mitcad#2181): a refused parameter command, then
// the missing parameter added (a successful command of the Parameters
// dialog), leaves no error in the band, neither in full nor as the stub;
// the history keeps it, resolved. A failed feature's error goes when the
// feature computes again.
void resolveTests() {
  MessageLog log;
  const QString refused =
      QStringLiteral("The expression of cabinet_lenght uses table_lenght, which is not a parameter.");
  const QString cabinet = QStringLiteral("parameter/cabinet_lenght");
  CHECK(!log.resolve(QStringLiteral("parameter"))); // nothing shown
  CHECK(log.add(refused, NoticeLevel::Error, QString(), at(0), QString(), QString(), cabinet));
  CHECK(log.full()->subject == cabinet);
  CHECK(log.shownError(QStringLiteral("parameter")) != nullptr);
  CHECK(log.shownError(QStringLiteral("feature")) == nullptr);
  CHECK(!log.resolve(QStringLiteral("parameter/table_lenght"))); // another parameter
  CHECK(!log.resolve(QStringLiteral("feature")));
  CHECK(log.shown() == MessageLog::Shown::Full);
  // Any successful command of the Parameters dialog: in full, it goes.
  CHECK(log.resolve(QStringLiteral("parameter")));
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(log.stub() == nullptr);
  CHECK(log.entries().front().resolved);
  CHECK(log.size() == 1); // the history keeps it

  // As the stub (the next command made it one): it goes too.
  CHECK(log.add(refused, NoticeLevel::Error, QString(), at(1), QString(), QString(), cabinet));
  CHECK(log.size() == 1 && log.entries().front().count == 2);
  CHECK(!log.entries().front().resolved); // refused again
  CHECK(log.commandStarted());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.resolve(cabinet)); // the same parameter succeeded
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(!log.resolve(cabinet)); // nothing to change any more
  // The next message shows as before (information: it leaves no stub,
  // mitcad#3203).
  CHECK(log.add(QStringLiteral("Saved."), NoticeLevel::Information, QString(), at(2)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::None);

  // A warning after the error goes to the history only; the error put
  // right leaves the stub of that warning, the latest.
  CHECK(log.add(refused, NoticeLevel::Error, QString(), at(3), QString(), QString(), cabinet));
  CHECK(!log.add(QStringLiteral("Check the result"), NoticeLevel::Warning, QString(), at(4)));
  CHECK(log.resolve(QStringLiteral("parameter")));
  CHECK(log.stub()->text == QStringLiteral("Check the result"));

  // A warning and an error of no subject are not put right.
  CHECK(log.add(QStringLiteral("Fillet2: check the result"), NoticeLevel::Warning, QString(), at(5), QString(),
                QString(), QStringLiteral("parameter/x")));
  CHECK(!log.resolve(QStringLiteral("parameter")));
  const QString failed = QStringLiteral("Recompute failed: Fillet2: the radius is too large");
  CHECK(log.add(failed, NoticeLevel::Error, QStringLiteral("F4"), at(6)));
  CHECK(!log.resolve(QStringLiteral("parameter")));
  CHECK(log.full()->text == failed);

  // A failed feature's error, by its subject.
  CHECK(log.add(failed, NoticeLevel::Error, QStringLiteral("F4"), at(7), QString(), QString(),
                QStringLiteral("feature/F4")));
  const MessageEntry* shown = log.shownError(QStringLiteral("feature"));
  CHECK(shown != nullptr && shown->subject == QStringLiteral("feature/F4"));
  CHECK(log.commandStarted());
  CHECK(log.shownError(QStringLiteral("feature")) != nullptr); // the stub too
  CHECK(!log.resolve(QStringLiteral("feature/F40")));
  CHECK(log.resolve(QStringLiteral("feature/F4")));
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(log.shownError(QStringLiteral("feature")) == nullptr);
}

// A refused model command's error is put right by the same command's
// later success on the same target (mitcad#3715): a refused Reorient
// Design, then one that turns the design, leaves no error in the band,
// neither in full nor as the stub; the history keeps it, resolved. Another
// command's success, or the same command's on another target, leaves it.
void commandSubjectTests() {
  const auto command = [](const char* name, std::initializer_list<QPair<QString, QJsonValue>> fields = {}) {
    QJsonObject out{{QStringLiteral("cmd"), QString::fromLatin1(name)}};
    for (const auto& field : fields) {
      out.insert(field.first, field.second);
    }
    return out;
  };
  // The whole design: the turn's own values are no target.
  const QString reorient = MessageLog::commandSubject(
      command("reorient_design", {{QStringLiteral("axis"), QStringLiteral("z")}, {QStringLiteral("degrees"), 180}}));
  CHECK(reorient == QStringLiteral("command/reorient_design/design"));
  CHECK(MessageLog::commandSubject(command("reorient_design", {{QStringLiteral("axis"), QStringLiteral("z")},
                                                               {QStringLiteral("degrees"), 90}})) == reorient);
  CHECK(MessageLog::commandSubject(command("reorient_design", {{QStringLiteral("plane"), QStringLiteral("xz")}})) ==
        reorient);
  CHECK(MessageLog::commandSubject(QJsonObject{}).isEmpty());
  // A feature's command, by the feature it acts on.
  const QString editF4 = MessageLog::commandSubject(
      command("edit_feature", {{QStringLiteral("uid"), QStringLiteral("F4")}, {QStringLiteral("suppressed"), true}}));
  const QString editF40 =
      MessageLog::commandSubject(command("edit_feature", {{QStringLiteral("uid"), QStringLiteral("F40")}}));
  CHECK(editF4 == QStringLiteral("command/edit_feature/uid%3DF4"));
  CHECK(editF40 != editF4);
  CHECK(!MessageLog::sourceCovers(editF4, editF40) && !MessageLog::sourceCovers(editF40, editF4));
  // An occurrence's path is one segment: a parent's does not cover its
  // child's.
  const QString parent = MessageLog::commandSubject(
      command("reset_assembly_pose", {{QStringLiteral("occurrence"), QStringLiteral("Frame:1")}}));
  const QString child = MessageLog::commandSubject(
      command("reset_assembly_pose", {{QStringLiteral("occurrence"), QStringLiteral("Frame:1/Leg:2")}}));
  CHECK(!child.mid(parent.size()).startsWith(QLatin1Char('/')));
  CHECK(!MessageLog::sourceCovers(parent, child));
  // A command on the whole design does not cover one on a target.
  CHECK(!MessageLog::sourceCovers(MessageLog::commandSubject(command("edit_feature")), editF4));

  MessageLog log;
  const QString refused = QStringLiteral(
      "Reorient Design cannot turn the design exactly: Body2 of Component1 (made by Extrude1) departs from the turn "
      "after Extrude1: its centre is 20.000 mm from where the turn takes it");
  CHECK(log.add(refused, NoticeLevel::Error, QString(), at(0), QString(), QString(), reorient));
  CHECK(log.full()->subject == reorient);
  // Another command's success, the same command's on a feature, Save's
  // information: the error stays.
  CHECK(!log.resolve(editF4));
  CHECK(!log.resolve(QStringLiteral("parameter")));
  CHECK(!log.resolve(QStringLiteral("feature")));
  CHECK(!log.add(QStringLiteral("Saved."), NoticeLevel::Information, QString(), at(1)));
  CHECK(log.shown() == MessageLog::Shown::Full && log.full()->text == refused);
  // The same command succeeded: it goes, the history keeps it put right.
  CHECK(log.resolve(reorient));
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(log.size() == 2 && log.entries().back().resolved);
  CHECK(!log.entries().front().resolved); // Save's message is no error

  // As the stub too, and the feature's own error is not touched.
  CHECK(log.add(QStringLiteral("Edit refused"), NoticeLevel::Error, QString(), at(2), QString(), QString(), editF4));
  CHECK(log.commandStarted());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(!log.resolve(editF40));
  CHECK(!log.resolve(reorient));
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.resolve(editF4));
  CHECK(log.shown() == MessageLog::Shown::None);
}

void detailsTests() {
  MessageLog log;
  MessageDetails details;
  details.window = QStringLiteral("Send Details");
  details.log = QStringLiteral("Send details");
  details.title = QStringLiteral("Sent 1 plate to Bambu Studio.");
  details.sections.append({QStringLiteral("Warnings"),
                           {QStringLiteral("Nozzle diameter: the printer has 2 extruders"),
                            QStringLiteral("3 settings: kept by the materials of only some filament slots")}});
  CHECK(!details.isEmpty() && MessageDetails().isEmpty());
  CHECK(details.text() == QStringLiteral("Sent 1 plate to Bambu Studio.\n\nWarnings\n"
                                         "Nozzle diameter: the printer has 2 extruders\n"
                                         "3 settings: kept by the materials of only some filament slots"));
  const QString line = QStringLiteral("Sent 1 plate to Bambu Studio. 2 warnings.");
  CHECK(log.add(line, NoticeLevel::Warning, QString(), at(0), QString(), QString(), QString(), QJsonArray(),
                details));
  CHECK(log.latest()->details.text() == details.text());
  CHECK(log.full()->details.title == details.title);
  // A warning still: it fades after 10 s into its stub, which keeps them.
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.stub()->details.sections.size() == 1);
  // Sent again: one entry, counted, the newest send's details.
  MessageDetails again = details;
  again.sections[0].second.removeLast();
  CHECK(log.add(line, NoticeLevel::Warning, QString(), at(1), QString(), QString(), QString(), QJsonArray(), again));
  CHECK(log.size() == 1 && log.latest()->count == 2);
  CHECK(log.latest()->details.sections[0].second.size() == 1);
  // A message without details has none. The warning sent again is shown in
  // full, so this lower-level one goes to the history only.
  CHECK(!log.add(QStringLiteral("Saved."), NoticeLevel::Information, QString(), at(2)));
  CHECK(log.latest()->details.isEmpty());
  CHECK(log.full()->details.title == details.title);
}

// The stub's × (mitcad#5787): a warning with details faded to its stub is
// dismissed, the band shows nothing, the history keeps the entry with its
// details; a hint kept out of the band brings no stub back; the next
// warning shows in full and fades to its own stub again. Only the stub is
// dismissed: a message in full, or nothing, is not.
void dismissTests() {
  MessageLog log;
  CHECK(!log.dismiss()); // nothing shown
  MessageDetails details;
  details.window = QStringLiteral("Send Details");
  details.log = QStringLiteral("Send details");
  details.title = QStringLiteral("Sent 2 plates to the slicer.");
  details.sections.append({QStringLiteral("Warnings"), {QStringLiteral("First warning"), QStringLiteral("Second")}});
  const QString line = QStringLiteral("Sent 2 plates to the slicer. 2 warnings.");
  CHECK(log.add(line, NoticeLevel::Warning, QString(), at(0), QString(), QString(), QString(), QJsonArray(),
                details));
  CHECK(!log.dismiss()); // in full: closed, not dismissed
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.stub() != nullptr && log.stub()->text == line);

  CHECK(log.dismiss());
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(log.stub() == nullptr && log.full() == nullptr);
  CHECK(!log.dismiss()); // once
  // The history keeps it, with its details.
  CHECK(log.size() == 1);
  CHECK(log.latest()->text == line);
  CHECK(log.latest()->details.text() == details.text());
  CHECK(log.warningHistory().size() == 1);

  // A cleared status line, or a hint kept out of the band, brings no stub
  // back (mitcad#4535).
  CHECK(!log.add(QString(), NoticeLevel::Hint, QString(), at(1)));
  CHECK(log.setHintsShown(false));
  CHECK(!log.add(QStringLiteral("Drag: the point snaps"), NoticeLevel::Hint, QString(), at(2)));
  CHECK(log.shown() == MessageLog::Shown::None);
  CHECK(log.setHintsShown(true));

  // A later warning shows in full and fades to its own stub.
  const QString later = QStringLiteral("Another warning");
  CHECK(log.add(later, NoticeLevel::Warning, QString(), at(3)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.full()->text == later);
  CHECK(log.expire());
  CHECK(log.shown() == MessageLog::Shown::Stub);
  CHECK(log.stub()->text == later);
  // The same warning again after a dismissal shows too (one entry, counted).
  CHECK(log.dismiss());
  CHECK(log.add(later, NoticeLevel::Warning, QString(), at(4)));
  CHECK(log.shown() == MessageLog::Shown::Full);
  CHECK(log.latest()->count == 2);
  // The dismissed one is still in the history, its details with it.
  bool kept = false;
  for (const MessageEntry& entry : log.entries()) {
    kept = kept || (entry.text == line && entry.details.text() == details.text());
  }
  CHECK(kept);
}

int messageLogTests() {
  failures = 0;
  detailsTests();
  resolveTests();
  commandSubjectTests();
  lifetimeTests();
  bandTests();
  routineTests();
  clearTests();
  withdrawTests();
  sourceTests();
  historyTests();
  warningHistoryTests();
  actionTests();
  recomputeSummaryTests();
  dismissTests();
  return failures;
}
MITCAD_UNIT_TEST(messageLogTests);
