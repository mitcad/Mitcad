// SPDX-License-Identifier: MIT
// A report's log holds no design's, project's, component's or file's name
// (mitcad#6885): each line goes through the log ring as the application
// logs it, its names marked (mcp/LogNames.hpp), and then through
// report::maskedLog, whose text both the report's Recent log and the
// design zip's log.txt have.
#include "UnitTests.hpp"

#include <atomic>
#include <cstdio>
#include <vector>

#include <QDebug>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QtLogging>

#include "cloud/CloudLinkData.hpp"
#include "drawings/DraftRecoverReport.hpp"
#include "drawings/DraftXrefReport.hpp"
#include "files/BoardInsert.hpp"
#include "files/RecentEntries.hpp"
#include "files/StartBrowser.hpp"
#include "framework/MessageBand.hpp"
#include "framework/NoticeLevel.hpp"
#include "mcp/LogNames.hpp"
#include "mcp/LogRing.hpp"
#include "projects/ProjectBrowserData.hpp"
#include "projects/ProjectsTree.hpp"
#include "report/ReportText.hpp"

namespace {

namespace logname = mitcad::logname;
using mitcad::mcp::LogLine;
using mitcad::report::KnownNames;
using mitcad::report::MaskContext;

int failures = 0;

void same(const QString& text, const QString& wanted, int line) {
  if (text != wanted) {
    std::fprintf(stderr, "log_names.cpp:%d: '%s', wanted '%s'\n", line, qPrintable(text), qPrintable(wanted));
    ++failures;
  }
}
#define SAME(text, wanted) same((text), QStringLiteral(wanted), __LINE__)

// What the handler before the ring's got last: stderr's and the UI tests'.
QString lastPassedOn; // NOLINT(cert-err58-cpp)

void keep(QtMsgType /*type*/, const QMessageLogContext& /*context*/, const QString& message) { lastPassedOn = message; }

MaskContext context() {
  return MaskContext{QStringLiteral("C:/Users/Example Person"), QStringLiteral("test-account"),
                     QStringLiteral("test-workstation")};
}

// The line as a report has it, without its time and level.
QString reported(const LogLine& line, const KnownNames& known) {
  LogLine head = line;
  head.text.clear();
  return mitcad::report::maskedLog({line}, known, context()).mid(mitcad::mcp::formatLogLine(head).size());
}

// The ring's newest line.
LogLine newest() {
  quint64 next = 0;
  mitcad::mcp::logLines(0, 0, &next);
  const std::vector<LogLine> lines = mitcad::mcp::logLines(next - 2, 1);
  return lines.empty() ? LogLine() : lines.front();
}

// The line logged with its marks, then as a report has it; no name is
// known besides.
QString marked(const QString& text) {
  qWarning().noquote() << text;
  return reported(newest(), KnownNames());
}

// A line logged without marks, in a report of a run that knows `known`.
QString unmarked(const char* text, const KnownNames& known) {
  LogLine line;
  line.level = QStringLiteral("debug");
  line.text = QString::fromUtf8(text);
  return reported(line, known);
}

QString design(const char* name) { return logname::design(QString::fromUtf8(name)); }
QString project(const char* name) { return logname::project(QString::fromUtf8(name)); }
QString file(const char* name) { return logname::file(QString::fromUtf8(name)); }
QString component(const char* name) { return logname::component(QString::fromUtf8(name)); }

// The lines that name a design, as its window, tab and dialogs log them.
void designLines() {
  // The Parameters window's row: the color stays.
  SAME(marked(QStringLiteral("Parameters window design cue: '%1' %2").arg(design("Secret Bracket"),
                                                                         QStringLiteral("orange"))),
       "Parameters window design cue: '<file>' orange");
  SAME(marked(QStringLiteral("Parameters window for the shown design: %1").arg(design("Secret Bracket"))),
       "Parameters window for the shown design: <file>");
  SAME(marked(QStringLiteral("Document tabs shown: '%1' '%2'").arg(design("Open"), design("Archived Draft"))),
       "Document tabs shown: '<file>' '<file>'");
  SAME(marked(QStringLiteral("Document tab colors: '%1' teal | '%2' amber").arg(design("Open"), design("Draft 2"))),
       "Document tab colors: '<file>' teal | '<file>' amber");
  SAME(marked(QStringLiteral("Document tab closed: %1").arg(design("Secret Bracket"))), "Document tab closed: <file>");
  SAME(marked(QStringLiteral("Design cue: '%1' %2; floating: %3")
                  .arg(design("Archived Draft"), QStringLiteral("teal"), QStringLiteral("none"))),
       "Design cue: '<file>' teal; floating: none");
  SAME(marked(QStringLiteral("Floating panels covered by the active design's: %1 (%2)")
                  .arg(QStringLiteral("browserDock"), design("Archived Draft"))),
       "Floating panels covered by the active design's: browserDock (<file>)");
  SAME(marked(QStringLiteral("Floating panels uncovered: %1 (%2)")
                  .arg(QStringLiteral("browserDock"), design("Archived Draft"))),
       "Floating panels uncovered: browserDock (<file>)");
  SAME(marked(QStringLiteral("Windows hidden with their design: %1 (%2)")
                  .arg(QStringLiteral("parameters"), design("Archived Draft"))),
       "Windows hidden with their design: parameters (<file>)");
  SAME(marked(QStringLiteral("Windows shown with their design: %1 (%2)")
                  .arg(QStringLiteral("parameters"), design("Archived Draft"))),
       "Windows shown with their design: parameters (<file>)");
  SAME(marked(QStringLiteral("Design switch committed: '%1'").arg(design("Archived Draft"))),
       "Design switch committed: '<file>'");
  // A label nobody listed: the mark is what counts.
  SAME(marked(QStringLiteral("A label of tomorrow, %1, and on").arg(design("Secret Bracket"))),
       "A label of tomorrow, <file>, and on");
}

// The lines that name projects, components and files.
void otherLines() {
  SAME(marked(QStringLiteral("Project: no versions %1 at %2").arg(project("Garden"), QStringLiteral("/tmp/Garden"))),
       "Project: no versions <project> at <path>");
  SAME(marked(QStringLiteral("Project indicator: %1, no versions").arg(project("My Project"))),
       "Project indicator: <project>, no versions");
  SAME(marked(QStringLiteral("Build BOM cell set: %1/%2 %3: %4")
                  .arg(design("Secret Bracket"), component("Left arm"), QStringLiteral("Material"),
                       QStringLiteral("Steel"))),
       "Build BOM cell set: <file>/<component> Material: Steel");
  SAME(marked(QStringLiteral("Report design zip: %1, %2 bytes; files %3")
                  .arg(file("C:/Local Workspace/name.zip"))
                  .arg(584)
                  .arg(logname::file(QStringList{QStringLiteral("draft.mitcad"), QStringLiteral("parts/arm.mitcad")})
                           .join(QStringLiteral(", ")))),
       "Report design zip: <path>/<file>.zip, 584 bytes; files <file>.mitcad, <path>/<file>.mitcad");
  SAME(marked(QStringLiteral("Computing %1 done in %2 ms").arg(file("Archived Draft.step")).arg(5)),
       "Computing <file>.step done in 5 ms");
  // The hang's line quotes another one, whose marks are gone.
  SAME(marked(QStringLiteral("UI not responding for 5 s (last action: command; last line: %1)")
                  .arg(logname::text(QStringLiteral("Recent files: My Project")))),
       "UI not responding for 5 s (last action: command; last line: <redacted>)");
  // An error's or a refusal's words (mitcad#7045): the class and the line's
  // own words stay.
  SAME(marked(QStringLiteral("Project Settings: share failed (%1): %2")
                  .arg(QStringLiteral("conflict"), logname::text(QStringLiteral("client parts/gear is there already")))),
       "Project Settings: share failed (conflict): <redacted>");
  SAME(marked(QStringLiteral("Design policy of %1 not read: %2")
                  .arg(file("/srv/Secret Shop"), logname::text(QStringLiteral("no project in 'Secret Shop'")))),
       "Design policy of <path>/<file> not read: <redacted>");
  // Lines the application's own functions write.
  const QList<mitcad::RecentEntry> recent{
      {mitcad::RecentKind::Design, QString(), QStringLiteral("Secret Bracket.mitcad - Garden"), QString()},
      {mitcad::RecentKind::Local, QString(), QStringLiteral("Garden"), QString()}};
  SAME(marked(QStringLiteral("Open Recent: ") + mitcad::recent::logLine(recent)),
       "Open Recent: design <file> | local <project>");
  SAME(marked(mitcad::links::copyPanelLog({QStringLiteral("Arm.mitcad"), QStringLiteral("Leg, left.mitcad")},
                                          QStringLiteral("Arm.mitcad"))),
       "Cloud link panel: shown, 2 designs (<file>.mitcad | <file>.mitcad), selected <file>.mitcad");
  SAME(marked(mitcad::boardInsertedLine(QStringLiteral("/tmp/Secret board.brd"),
                                        QJsonObject{{QStringLiteral("name"), QStringLiteral("Secret board")}})),
       "Inserted board <file>.brd as <component>: 0 component(s), 0 hole(s), 0 box(es)");
  SAME(marked(mitcad::drawings::draftXrefOpenLog(file("Secret plan.dwg"), QJsonObject())),
       "Opened <file>.dwg: 0 external references loaded, 0 not found, 0 in a loop");
  SAME(marked(mitcad::drawings::draftRecoverLog(file("Secret plan.dwg"),
                                                QJsonObject{{QStringLiteral("summary"),
                                                             QStringLiteral("2 errors fixed")}})),
       "Recovered <file>.dwg: 2 errors fixed");
}

// The Start page's lines (mitcad#7041): a project's folders, which no list of
// known names holds, and the names typed there. The page's own statements
// are written here as it writes them.
void startPageLines() {
  mitcad::ProjectRow garden;
  garden.root = QStringLiteral("/srv/Garden");
  garden.folderName = QStringLiteral("Garden");
  garden.name = QStringLiteral("Garden");
  garden.folders = {QStringLiteral("Secret pumps"), QStringLiteral("Secret pumps/Old")};
  mitcad::ProjectDesignRow valve;
  valve.path = QStringLiteral("Secret pumps/valve.mitcad");
  garden.designs << valve;
  const QString folder = QStringLiteral("Secret pumps");
  const QString key = mitcad::placeKey(garden.folderName, folder);
  const QVector<mitcad::BrowserEntry> entries = mitcad::folderContents(garden, garden.folderName, folder);
  // The lines the page's functions make.
  SAME(marked(mitcad::start::placeLine(key, entries)),
       "Start page place: <path>/<file> (1 folders, 1 designs)");
  SAME(newest().text, "Start page place: Garden/Secret pumps/ (1 folders, 1 designs)");
  SAME(marked(mitcad::start::treeLine(garden, garden.folderName, folder)),
       "Start page tree: <file> | <path>/<file> | <path>/<file> (current <path>/<file>)");
  SAME(newest().text,
       "Start page tree: Garden | Garden/Secret pumps/ | Garden/Secret pumps/Old/ (current Garden/Secret pumps/)");
  const QVector<mitcad::start::Card> cards = mitcad::start::placeCards(entries, {});
  SAME(marked(mitcad::start::searchLine(cards)), "Start page search results: 1 (<path>/<file>.mitcad)");
  SAME(newest().text, "Start page search results: 1 (Garden/Secret pumps/valve.mitcad)");
  // Its statements: the folders' dialogs, and what they did.
  const QString what = QStringLiteral("rename folder");
  SAME(marked(QStringLiteral("Start page %1 dialog: %2%3")
                  .arg(what, logname::file(key), QStringLiteral(" (asked again)"))),
       "Start page rename folder dialog: <path>/<file> (asked again)");
  SAME(marked(QStringLiteral("Start page %1 refused: the name \"%2\"").arg(what, file("Secret: pumps"))),
       "Start page rename folder refused: the name \"<file>\"");
  SAME(marked(QStringLiteral("Start page %1 refused: %2")
                  .arg(what, logname::text(QStringLiteral("Secret pumps is there already")))),
       "Start page rename folder refused: <redacted>");
  SAME(marked(QStringLiteral("Start page folder renamed: %1 to %2").arg(logname::file(key), file("Quiet pumps"))),
       "Start page folder renamed: <path>/<file> to <file>");
  SAME(marked(QStringLiteral("Start page project shown: %1%2")
                  .arg(logname::file(garden.root), QStringLiteral(", folder %1").arg(logname::file(folder)))),
       "Start page project shown: <path>/<file>, folder <file>");
}

// An error or a reason that a function, a member or a parameter gave back
// (mitcad#7048): the log has the line whole, a report the line's own words.
void givenBackLines() {
  const QString error = QStringLiteral("no component 'Left arm' in client parts/gear.mitcad");
  SAME(marked(QStringLiteral("Recompute failed: %1").arg(logname::text(error))), "Recompute failed: <redacted>");
  SAME(newest().text, "Recompute failed: no component 'Left arm' in client parts/gear.mitcad");
  SAME(lastPassedOn, "Recompute failed: no component 'Left arm' in client parts/gear.mitcad");
  SAME(marked(QStringLiteral("Sketch notice: %1").arg(logname::text(error))), "Sketch notice: <redacted>");
  SAME(marked(QStringLiteral("Simulation results of %1 not shown: %2")
                  .arg(QStringLiteral("study1"), logname::text(error))),
       "Simulation results of study1 not shown: <redacted>");
  // A path and the reason beside it, each with its own mark.
  SAME(marked(QStringLiteral("Could not open %1: %2")
                  .arg(file("/srv/Secret Shop/Secret Bracket.mitcad"), logname::text(error))),
       "Could not open <path>/<file>.mitcad: <redacted>");
  // A message's buttons are the program's own words.
  SAME(marked(QStringLiteral("Lock dialog: %1 [%2]").arg(logname::text(error), QStringLiteral("Take Over"))),
       "Lock dialog: <redacted> [Take Over]");
}

// The web browser's module reads the switch where the application says it is
// (mitcad#7048): its own one elsewhere, or, on Linux, the application's own,
// as the two share these variables there.
void markingElsewhere() {
  std::atomic<bool> elsewhere{false};
  logname::detail::g_markingAt.store(&elsewhere);
  SAME(design("Secret Bracket"), "Secret Bracket");
  elsewhere.store(true);
  const QString line = QStringLiteral("Component browser refused %1: %2");
  SAME(marked(line.arg(file("Secret Bracket.step"), logname::text(QStringLiteral("not a file of 'Secret Shop'")))),
       "Component browser refused <file>.step: <redacted>");
  // The switch the ring sets, told to itself: the module's load crashed here
  // while the place was a function that asked itself.
  logname::detail::g_markingAt.store(&logname::detail::g_marking);
  SAME(marked(line.arg(file("Secret Bracket.step"), logname::text(QStringLiteral("not a file of 'Secret Shop'")))),
       "Component browser refused <file>.step: <redacted>");
  logname::detail::g_markingAt.store(nullptr);
}

// The status message's lines (mitcad#7046): its level stays, its words, a
// file's name and an error's among them, do not; the log has them whole.
void statusMessages() {
  const QString words = QStringLiteral("Could not read Secret Bracket.step: no folder 'client parts/gear'");
  SAME(marked(mitcad::statusLogLine(mitcad::NoticeLevel::Error, words)), "Status error: <redacted>");
  SAME(newest().text, "Status error: Could not read Secret Bracket.step: no folder 'client parts/gear'");
  SAME(lastPassedOn, "Status error: Could not read Secret Bracket.step: no folder 'client parts/gear'");
  SAME(marked(mitcad::statusLogLine(mitcad::NoticeLevel::Warning, words)), "Status warning: <redacted>");
  SAME(marked(mitcad::statusLogLine(mitcad::NoticeLevel::Information, words)), "Status info: <redacted>");
  // The message band's lines of the same message, from its own code: every
  // line it writes until the message is in the history only.
  quint64 before = 0;
  mitcad::mcp::logLines(0, 0, &before);
  mitcad::MessageCenter center;
  center.post(words, mitcad::NoticeLevel::Error, QString(), QStringLiteral("import"), QStringLiteral("import_file"));
  center.setPointerOver(true);
  center.close();
  center.dismissStub();
  center.post(words, mitcad::NoticeLevel::Warning);
  center.setPointerOver(false);
  center.withdraw(words);
  center.postAction(words, mitcad::NoticeLevel::Error, QStringLiteral("Undo"), [] {}, QStringLiteral("drag"));
  center.runAction();
  center.post(words, mitcad::NoticeLevel::Error, QString(), QStringLiteral("import"), QStringLiteral("import_file"));
  center.closeSource(QStringLiteral("import"));
  center.post(words, mitcad::NoticeLevel::Error, QString(), QStringLiteral("import"), QStringLiteral("import_file"));
  center.resolve(QStringLiteral("import_file"));
  int whole = 0;
  bool level = false;
  for (const LogLine& line : mitcad::mcp::logLines(before - 1, 1000)) {
    const QString text = reported(line, KnownNames());
    whole += line.text.contains(words) ? 1 : 0;
    level = level || text == QLatin1String("Message band: error <redacted>");
    if (text.contains(QLatin1String("Secret")) || text.contains(QLatin1String("client"))) {
      std::fprintf(stderr, "log_names.cpp: a status message shows in a report: '%s'\n", qPrintable(text));
      ++failures;
    }
  }
  if (whole < 12 || !level) {
    std::fprintf(stderr, "log_names.cpp: the band's lines are not read: %d with the message, its level %s\n", whole,
                 level ? "shown" : "missing");
    ++failures;
  }
}

// A name with any characters is masked whole, and nothing else is.
void oddNames() {
  for (const char* name : {"it's 'quoted' \"twice\"", "a [draft], version 2 (final)", "orange", "Bracket' teal", "x",
                           "Façade – 図面 🙂", "50 % <file>; none", "Plan v.Smith", "1/2 plate"}) {
    SAME(marked(QStringLiteral("Parameters window design cue: '%1' %2").arg(design(name), QStringLiteral("orange"))),
         "Parameters window design cue: '<file>' orange");
  }
  // Several lines in one name, and a name the ring cuts with its line.
  SAME(marked(QStringLiteral("Document tab closed: %1").arg(design("Secret\nBracket"))), "Document tab closed: <file>");
  SAME(marked(QStringLiteral("Document tab closed: %1").arg(logname::design(QString(9000, QLatin1Char('x'))))),
       "Document tab closed: <file>");
  // A text cut inside the name has no end mark: masked to the line's end.
  SAME(marked(QStringLiteral("Document tab closed: %1").arg(design("Secret Bracket").left(7))),
       "Document tab closed: <file>");
  // Characters that share a byte with the marks are the text's own, before,
  // in and after a name (mitcad#7530).
  SAME(marked(QStringLiteral("Opened \u00FD\uFDF2: %1, \uFDFC\u00FD")
                  .arg(logname::design(QStringLiteral("Secret \u00FD\uFDFA")))),
       "Opened \u00FD\uFDF2: <file>, \uFDFC\u00FD");
  // A name marked twice is one name.
  SAME(marked(QStringLiteral("Opened %1 again").arg(logname::file(design("Secret Bracket")))), "Opened <file> again");
}

// The log itself, its files, the UI tests and an agent's ui_log have the
// names and no mark.
void theLogItself() {
  qWarning().noquote() << QStringLiteral("Parameters window design cue: '%1' orange").arg(design("Secret Bracket"));
  const LogLine line = newest();
  SAME(line.text, "Parameters window design cue: 'Secret Bracket' orange");
  SAME(lastPassedOn, "Parameters window design cue: 'Secret Bracket' orange");
  SAME(mitcad::mcp::agentLogText(line), "Parameters window design cue: 'Secret Bracket' orange");
  if (line.names.size() != 1U || line.names.front().from != 31 || line.names.front().length != 14 ||
      line.names.front().kind != logname::Kind::Design) {
    std::fprintf(stderr, "log_names.cpp: the name's place in the line is not kept\n");
    ++failures;
  }
  // What an agent does not get starts where it did.
  mitcad::mcp::logWithheld(QStringLiteral("Panel %1 text: ").arg(file("a.png")), QStringLiteral("Round these"));
  SAME(newest().text, "Panel a.png text: Round these");
  SAME(mitcad::mcp::agentLogText(newest()), "Panel a.png text: (not shown to AI assistants)");
}

// Lines whose names have no mark: the names the run knows are looked for.
void knownNames() {
  const KnownNames known{{QStringLiteral("/tmp/Private Shop/Open.mitcad"),
                          QStringLiteral(R"(D:\Private Workspace\Archived Draft.step)")},
                         {QStringLiteral("Secret Bracket"), QStringLiteral("Sketch")},
                         {QStringLiteral("Private Shop"), QStringLiteral("Garden"), QStringLiteral("Project"),
                          QStringLiteral("path")},
                         {QStringLiteral("Left arm"), QStringLiteral("Body 2")}};
  SAME(unmarked("Eye swipe from Left arm:1: showing", known), "Eye swipe from <component>:1: showing");
  SAME(unmarked("Refused: no body in 'Left arm'", known), "Refused: no body in '<component>'");
  SAME(unmarked("Start page rows: Secret Bracket, 2 files", known), "Start page rows: <file>, 2 files");
  // An ordinary word of the log only in quotes.
  SAME(unmarked("Picked Body 2; tool Sketch", known), "Picked Body 2; tool Sketch");
  SAME(unmarked("Renamed 'Body 2' of 'Sketch'", known), "Renamed '<component>' of '<file>'");
  SAME(unmarked("Open Open.mitcad: first frame 10 ms after it began", known),
       "Open <file>.mitcad: first frame 10 ms after it began");
  SAME(unmarked("Computing Archived Draft.step done in 5 ms", known), "Computing <file>.step done in 5 ms");
  // The projects' (mitcad#3072): one named as a label's word or as a
  // placeholder leaves those alone.
  SAME(unmarked("Open dialog projects: Private Shop (no versions): Open.mitcad, parts/a.mitcad | garden (git): ", known),
       "Open dialog projects: <project> (no versions): <file>.mitcad, parts/a.mitcad | <project> (git): ");
  SAME(unmarked("Project menu: Project: Private Shop (No versions)", known),
       "Project menu: <project>: <project> (No versions)");
  SAME(unmarked("Open projects: /tmp/Private Shop", known), "Open projects: <path>");
  SAME(unmarked("Background sync: Garden took 1 version (open)", known),
       "Background sync: <project> took 1 version (open)");
  SAME(unmarked("Tools: Gardening, Private Shops", known), "Tools: Gardening, Private Shops");

  // A name marked in one line is known in every other, as is one the
  // application remembered when it read it.
  marked(QStringLiteral("Document tab closed: %1").arg(design("Marked Once 6885")));
  logname::remember(logname::Kind::Component, QStringLiteral("Read Once 6885"));
  SAME(unmarked("Lines of Marked Once 6885 and Read Once 6885", mitcad::report::rememberedNames()),
       "Lines of <file> and <component>");
}

// Paths without a mark, and text that is none of the user's.
void pathsAndWords() {
  const KnownNames none{};
  SAME(unmarked(R"(Session log: C:\Users\Example Person\Local Logs\the session.log)", none),
       "Session log: <path>/<file>.log");
  SAME(unmarked("Libraries in C:/Users/Example Person/Local Libraries", none), "Libraries in <path>");
  SAME(unmarked(R"(Opened D:\Private Workspace\a [draft], version 2.mitcad)", none), "Opened <path>/<file>.mitcad");
  SAME(unmarked("Saved /Users/Example Person/Private Work/Prototype final.mitcad", none),
       "Saved <path>/<file>.mitcad");
  SAME(unmarked(R"(Reading "/private design.mitcad")", none), "Reading <path>/<file>.mitcad");
  SAME(unmarked(R"(Opened \\file server\Private Share\Model.step)", none), "Opened <path>/<file>.step");
  SAME(unmarked("Opened //server/Private Share/Model.step", none), "Opened <path>/<file>.step");
  SAME(unmarked("Opening file:///home/sample/Private%20Project/A.step", none), "Opening <path>/<file>.step");
  SAME(unmarked("Dropped /tmp/Secret One.mitcad, /tmp/Secret Two.mitcad", none), "Dropped <path>/<file>.mitcad");
  SAME(unmarked("command solid.extrude on test-workstation", none), "command solid.extrude on <host>");
  SAME(unmarked("MitCad 0.1.0: and/or 1/2 mm/s, https://example.com/a/b", none),
       "MitCad 0.1.0: and/or 1/2 mm/s, https://example.com/a/b");
}

} // namespace

int logNamesTests() {
  failures = 0;
  // Without the ring nothing would take a mark out: there is none.
  SAME(design("Secret Bracket"), "Secret Bracket");
  const QtMessageHandler before = qInstallMessageHandler(keep);
  mitcad::mcp::installLogRing();
  designLines();
  otherLines();
  startPageLines();
  givenBackLines();
  markingElsewhere();
  statusMessages();
  oddNames();
  theLogItself();
  knownNames();
  pathsAndWords();
  mitcad::mcp::removeLogRing();
  qInstallMessageHandler(before);
  SAME(design("Secret Bracket"), "Secret Bracket");
  return failures;
}
MITCAD_UNIT_TEST(logNamesTests);
