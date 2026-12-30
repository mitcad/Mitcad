// SPDX-License-Identifier: MIT
// The ends no handler of the process is called for (mitcad#7060), as far as
// their texts go, on every platform: the crash module's report of a
// fail-fast exit read back as any crash report is, Windows' own events of a
// crash and a hang read from their XML in both forms Windows writes, and the
// next start's line about each kind of end. The ends themselves are
// tools/ui-windows-process-ends-test.ps1's.
#include "UnitTests.hpp"
#include "framework/EndRecord.hpp"
#include "report/FailFastReport.hpp"
#include "report/ReportText.hpp"

#include <cstdio>

#include <QByteArray>
#include <QDate>
#include <QDateTime>
#include <QString>
#include <QStringList>
#include <QTime>
#include <QTimeZone>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    ++failures;
    std::fprintf(stderr, "process_end_reports.cpp:%d: check failed: %s\n", line, expression);
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

mitcad::report::CrashReport readBack(const mitcad::crash::FailFastReport& report) {
  return mitcad::report::parseCrashReport(QByteArray::fromStdString(mitcad::crash::failFastReportText(report)));
}

void reportTests() {
  namespace crash = mitcad::crash;
  crash::FailFastReport report;
  report.header = "MitCad crash report 1\nprocess: app\nversion: 0.97.0\nplatform: Windows x86_64\npid: 25580\nparent: 0\n";
  report.browser = "CEF 1";
  report.code = crash::kFailFast;
  report.hasReason = true;
  report.reason = 7;
  report.address = 0x7ff61234;
  report.time = 1766656773;
  report.stack = {"C:\\Windows\\System32\\ucrtbase.dll!abort+0x4e", "C:\\MitCad\\bin\\mitcad.exe+0x1234"};
  report.actions = {"command help.send_feedback"};
  const mitcad::report::CrashReport read = readBack(report);
  CHECK(read.valid);
  CHECK(read.process == QStringLiteral("app") && read.pid == 25580 && read.time == 1766656773);
  CHECK(read.signal == QStringLiteral("FAST_FAIL"));
  CHECK(read.address == QStringLiteral("0x7ff61234"));
  CHECK(read.browser == QStringLiteral("CEF 1") && read.display.isEmpty());
  CHECK(read.message == QStringLiteral("fail-fast code 7: the program ended itself"));
  CHECK(read.stack.size() == 2 && read.actions == QStringList{QStringLiteral("command help.send_feedback")});
  // The runtime's own frames are no part of what identifies the crash.
  CHECK(mitcad::report::normalizedFrames(read.stack, 1) == QStringList{QStringLiteral("mitcad.exe!+0x1234")});

  // What the process had noted (a Rust panic's words) comes first.
  report.message = "panicked at guard.rs";
  CHECK(readBack(report).message == QStringLiteral("panicked at guard.rs | fail-fast code 7: the program ended itself"));
  // Only a fail-fast exit has such a code.
  report.message.clear();
  report.code = crash::kHeapCorruption;
  CHECK(readBack(report).signal == QStringLiteral("HEAP_CORRUPTION") && readBack(report).message.isEmpty());
  // An exception the process left to the module (mitcad#7667): named as in
  // the process's own report, its parameters no fail-fast code.
  report.code = crash::kAccessViolation;
  CHECK(readBack(report).signal == QStringLiteral("EXCEPTION_ACCESS_VIOLATION") && readBack(report).message.isEmpty());
  report.code = crash::kCxxException;
  CHECK(readBack(report).signal == QStringLiteral("CXX_EXCEPTION") && readBack(report).message.isEmpty());
  // One without a name.
  report.code = 0xC0000008;
  CHECK(readBack(report).signal == QStringLiteral("EXCEPTION"));
  CHECK(readBack(report).message == QStringLiteral("exception 0xc0000008"));
}

// Without names for the data, as Windows 10 writes the event.
const char kCrashXml[] =
    "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System>"
    "<Provider Name='Application Error'/><EventID Qualifiers='0'>1000</EventID><Level>2</Level>"
    "<TimeCreated SystemTime='2026-12-25T10:59:34.1234567Z'/><Channel>Application</Channel></System>"
    "<EventData><Data>mitcad.exe</Data><Data>0.96.0.0</Data><Data>675b1c2d</Data><Data>ucrtbase.dll</Data>"
    "<Data>10.0.26100.1</Data><Data>5a6b7c8d</Data><Data>c0000409</Data><Data>000000000007286e</Data>"
    "<Data>63ec</Data><Data>01dc7590a1b2c3d4</Data><Data>C:\\mitcad.exe</Data></EventData></Event>";

// With names, in another order, as later versions may.
const char kNamedXml[] =
    "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System>"
    "<Provider Name='Application Error' Guid='{a0e9b465-b939-57d7-b27d-95d8e925ff57}'/><EventID>1000</EventID>"
    "<TimeCreated SystemTime='2026-12-25T10:59:34.123Z'/></System><EventData>"
    "<Data Name='ProcessId'>0x63ec</Data><Data Name='AppName'>mitcad.exe</Data>"
    "<Data Name='ModuleName'>ntdll.dll</Data><Data Name='ExceptionCode'>c0000374</Data>"
    "<Data Name='FaultingOffset'>1ab2</Data></EventData></Event>";

const char kHangXml[] =
    "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System>"
    "<Provider Name='Application Hang'/><EventID Qualifiers='0'>1002</EventID>"
    "<TimeCreated SystemTime='2026-12-25T10:59:34.0000000Z'/></System><EventData><Data>mitcad.exe</Data>"
    "<Data>0.96.0.0</Data><Data>63ec</Data><Data>01dc7590a1b2c3d4</Data><Data>4294967295</Data></EventData></Event>";

void eventTests() {
  using mitcad::end_record::parseEvent;
  const auto crash = parseEvent(QString::fromLatin1(kCrashXml));
  CHECK(crash.has_value());
  if (crash) {
    CHECK(!crash->hang && crash->program == QStringLiteral("mitcad.exe") && crash->pid == 25580);
    CHECK(crash->code == QStringLiteral("0xc0000409") && crash->module == QStringLiteral("ucrtbase.dll"));
    CHECK(crash->offset == QStringLiteral("0x000000000007286e"));
    CHECK(crash->time.toUTC() == QDateTime(QDate(2026, 12, 25), QTime(10, 59, 34, 123), QTimeZone::utc()));
  }
  const auto named = parseEvent(QString::fromLatin1(kNamedXml));
  CHECK(named && named->pid == 25580 && named->code == QStringLiteral("0xc0000374") &&
        named->module == QStringLiteral("ntdll.dll") && named->offset == QStringLiteral("0x1ab2"));
  const auto hang = parseEvent(QString::fromLatin1(kHangXml));
  CHECK(hang && hang->hang && hang->pid == 25580);
  // Another program's kind of event, and a cut one.
  CHECK(!parseEvent(QString::fromLatin1(kCrashXml).replace(QStringLiteral("Application Error"), QStringLiteral("Some Program"))));
  CHECK(!parseEvent(QString::fromLatin1(kCrashXml).left(300)));
  CHECK(!parseEvent(QString()));

  const QString query = mitcad::end_record::eventQuery(
      QDateTime(QDate(2026, 12, 25), QTime(9, 56, 34), QTimeZone::utc()));
  CHECK(query == QStringLiteral("*[System[Provider[@Name='Application Error' or @Name='Application Hang'] and "
                                "TimeCreated[@SystemTime>='2026-12-25T09:56:34.000Z']]]"));
}

void lineTests() {
  using namespace mitcad::end_record;
  const QString session = QStringLiteral("session-20261225-115634-25580");
  const QString program = QStringLiteral("MitCad.exe");
  const QDateTime last(QDate(2026, 12, 25), QTime(11, 59, 33));
  const auto line = [&](const Known& known) { return describe(session, 25580, program, last, known); };
  const auto event = [&](bool hang, qint64 pid, const QString& code) {
    Event made;
    made.hang = hang;
    made.program = QStringLiteral("mitcad.exe");
    made.pid = pid;
    made.code = code;
    made.module = QStringLiteral("ucrtbase.dll");
    made.offset = QStringLiteral("0x7286e");
    made.time = last.addSecs(1);
    return made;
  };
  const QString nothing = QStringLiteral("How session-20261225-115634-25580 ended: nothing is known: Windows recorded "
                                         "neither a crash nor a hang of it");

  Known known;
  known.systemStart = last.addDays(-1);
  // Ended from outside: no event of it, whatever other processes have.
  CHECK(line(known) == nothing + QStringLiteral(", as when the task manager or another program ends a process"));
  known.events = {event(false, 4711, QStringLiteral("0xc0000005"))};
  CHECK(line(known).startsWith(nothing));
  // The process's event; a later process may have had its id again.
  known.events = {event(false, 25580, QStringLiteral("0xc0000005")), event(false, 25580, QStringLiteral("0xc0000409"))};
  CHECK(line(known) == QStringLiteral("How session-20261225-115634-25580 ended: a crash (exception 0xc0000409 in "
                                      "ucrtbase.dll at 0x7286e), which Windows recorded at 2026-12-25 11:59:34"));
  known.events = {event(true, 25580, QString())};
  CHECK(line(known) == QStringLiteral("How session-20261225-115634-25580 ended: it did not answer and was closed, which "
                                      "Windows recorded at 2026-12-25 11:59:34"));
  // Another program's process with the same id.
  known.events.first().program = QStringLiteral("other.exe");
  CHECK(line(known).startsWith(nothing));
  // The computer went down with it.
  known.events.clear();
  known.systemStart = last.addSecs(600);
  CHECK(line(known) == nothing + QStringLiteral("; its log's last line is of 2026-12-25 11:59:33, and Windows started "
                                                "again at 2026-12-25 12:09:33"));
  known.unreadable = QStringLiteral("EvtQuery failed (error 5)");
  CHECK(line(known) == QStringLiteral("How session-20261225-115634-25580 ended: nothing is known (Windows' application "
                                      "log cannot be read: EvtQuery failed (error 5))"));
}

int processEndReportTests() {
  reportTests();
  eventTests();
  lineTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(processEndReportTests);
