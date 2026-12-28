// SPDX-License-Identifier: MIT
// The lines of the Projects panel, the project picker and the project
// browser in a report's log (mitcad#7044): a row's key, a project's folders
// and a name being typed, none of which the masker knows by itself, are
// masked, and the log itself has them as they are. As log_names.cpp, each
// line goes through the log ring and then through report::maskedLog, with
// no name known besides the marked ones.
#include "UnitTests.hpp"

#include <cstdio>
#include <vector>

#include <QDebug>
#include <QString>
#include <QtLogging>

#include "mcp/LogNames.hpp"
#include "mcp/LogRing.hpp"
#include "projects/ProjectBrowserData.hpp"
#include "projects/ProjectRowText.hpp"
#include "projects/ProjectsTree.hpp"
#include "report/ReportText.hpp"

namespace {

namespace logname = mitcad::logname;
using mitcad::mcp::LogLine;

int failures = 0;

void same(const QString& text, const QString& wanted, int line) {
  if (text != wanted) {
    std::fprintf(stderr, "log_names_projects.cpp:%d: '%s', wanted '%s'\n", line, qPrintable(text), qPrintable(wanted));
    ++failures;
  }
}

void quiet(QtMsgType /*type*/, const QMessageLogContext& /*context*/, const QString& /*message*/) {}

// The line logged with its marks: in the log it is `written`, in a report
// `masked`.
void logged(const QString& text, const QString& written, const QString& masked, int line) {
  qInfo().noquote() << text;
  quint64 next = 0;
  mitcad::mcp::logLines(0, 0, &next);
  const std::vector<LogLine> lines = mitcad::mcp::logLines(next - 2, 1);
  if (lines.empty()) {
    std::fprintf(stderr, "log_names_projects.cpp:%d: no line in the ring\n", line);
    ++failures;
    return;
  }
  same(lines.front().text, written, line);
  LogLine head = lines.front();
  head.text.clear();
  const mitcad::report::MaskContext context{QStringLiteral("/home/test-account"), QStringLiteral("test-account"),
                                            QStringLiteral("test-workstation")};
  same(mitcad::report::maskedLog({lines.front()}, mitcad::report::KnownNames(), context)
           .mid(mitcad::mcp::formatLogLine(head).size()),
       masked, line);
}
#define LOGGED(text, written, masked) logged((text), QStringLiteral(written), QStringLiteral(masked), __LINE__)

QString key(const char* text) { return mitcad::loggedRowKey(QString::fromUtf8(text)); }
QString file(const char* text) { return logname::file(QString::fromUtf8(text)); }

// A row's key: a project's, a folder's, a design's, the whole path of one
// of two projects with the same folder name, a name being typed and the
// refusal below it.
void rowKeys() {
  LOGGED(QStringLiteral("Projects panel selected %1").arg(key("Secret Shop")), "Projects panel selected Secret Shop",
         "Projects panel selected <project>");
  LOGGED(QStringLiteral("Projects panel selected %1").arg(key("Secret Shop/client parts/")),
         "Projects panel selected Secret Shop/client parts/", "Projects panel selected <path>/<file>");
  LOGGED(QStringLiteral("Projects panel: dragging %1 over the 3D view")
             .arg(key("Secret Shop/client parts/gear.mitcad")),
         "Projects panel: dragging Secret Shop/client parts/gear.mitcad over the 3D view",
         "Projects panel: dragging <path>/<file>.mitcad over the 3D view");
  LOGGED(QStringLiteral("Projects panel: collapse all in %1 (%2 folder(s) folded)").arg(key("/srv/Secret Shop")).arg(2),
         "Projects panel: collapse all in /srv/Secret Shop (2 folder(s) folded)",
         "Projects panel: collapse all in <path>/<file> (2 folder(s) folded)");
  LOGGED(QStringLiteral("Projects panel: name editor on %1: \"%2\", focused")
             .arg(key("Secret Shop (new)"), file("client")),
         "Projects panel: name editor on Secret Shop (new): \"client\", focused",
         "Projects panel: name editor on <project> (new): \"<file>\", focused");
  LOGGED(QStringLiteral("Projects row %1 at 10,20").arg(key("Secret Shop/client parts/ (new) (message)")),
         "Projects row Secret Shop/client parts/ (new) (message) at 10,20",
         "Projects row <path>/<file> (new) (message) at 10,20");
  // The same key has the same marks: the lists keep the line logged last,
  // marks and all, to leave an unchanged one out.
  same(key("Secret Shop/client parts/"), key("Secret Shop/client parts/"), __LINE__);
}

// The project's rows with their states, in the panel's and the browser's
// lines; the person who holds an edit lock is not named either.
void rowStates() {
  mitcad::ProjectDesignRow gear;
  gear.path = QStringLiteral("client parts/gear.mitcad");
  gear.recorded = true;
  gear.version = 2;
  gear.locked = true;
  gear.lockOwner = QStringLiteral("Sample Person");
  LOGGED(QStringLiteral("Projects tree: %1 (local): %2/ | %3 %4")
             .arg(key("Secret Shop"), file("client parts"), logname::file(gear.path), mitcad::designMarks(gear).words),
         "Projects tree: Secret Shop (local): client parts/ | client parts/gear.mitcad v2, locked by Sample Person",
         "Projects tree: <project> (local): <file>/ | <path>/<file>.mitcad v2, locked by <redacted>");
  mitcad::BrowserEntry folder;
  folder.kind = mitcad::BrowserEntry::Kind::Folder;
  folder.name = QStringLiteral("client parts");
  mitcad::BrowserEntry design;
  design.kind = mitcad::BrowserEntry::Kind::Design;
  design.path = gear.path;
  design.design = gear;
  mitcad::BrowserEntry other;
  other.kind = mitcad::BrowserEntry::Kind::File;
  other.name = QStringLiteral("client list.pdf");
  other.file.recorded = true;
  LOGGED(QStringLiteral("Project browser shows %1: %2 | %3 | %4")
             .arg(key("Secret Shop"), mitcad::entryWords(folder), mitcad::entryWords(design),
                  mitcad::entryWords(other)),
         "Project browser shows Secret Shop: client parts/ | gear.mitcad v2, locked by Sample Person | "
         "client list.pdf file, recorded",
         "Project browser shows <project>: <file>/ | <file>.mitcad v2, locked by <redacted> | "
         "<file>.pdf file, recorded");
}

} // namespace

int logNamesProjectsTests() {
  failures = 0;
  // Without the ring nothing would take a mark out: there is none.
  same(key("Secret Shop/client parts/ (new)"), QStringLiteral("Secret Shop/client parts/ (new)"), __LINE__);
  const QtMessageHandler before = qInstallMessageHandler(quiet);
  mitcad::mcp::installLogRing();
  rowKeys();
  rowStates();
  mitcad::mcp::removeLogRing();
  qInstallMessageHandler(before);
  return failures;
}
MITCAD_UNIT_TEST(logNamesProjectsTests);
