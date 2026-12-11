// SPDX-License-Identifier: MIT
// Recent Commands' list (R, mitcad#3492, framework/CommandSearchRank.hpp):
// the commands started last outside sketch editing, the newest first, each
// once, at most 20, a command started again moving to the top; kept in the
// local settings ("recentCommands"). Its dialog lists them in their order of
// use; a text typed keeps the recent commands that match first and the
// command search's other matches under them, in the search's own ranking.
// The starts in a sketch, and Command Search and Recent Commands
// themselves, are not recorded.
#include "UnitTests.hpp"
#include "framework/CommandSearchRank.hpp"

#include <cstdio>
#include <vector>

#include <QCoreApplication>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVariant>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "recent_commands.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::search::Candidate;
using mitcad::search::Listing;

const QString extrude = QStringLiteral("solid.extrude");
const QString fillet = QStringLiteral("solid.fillet");
const QString fill = QStringLiteral("surface.fill");
const QString profile = QStringLiteral("solid.profile_cut");
const QString chamfer = QStringLiteral("solid.chamfer");
const QString rectangle = QStringLiteral("sketch.rectangle");
const QString openSketch = QStringLiteral("Open a sketch first: Create Sketch (Alt+S)");

Candidate command(const QString& id, const char* name, bool enabled = true, const QString& modeHint = QString()) {
  Candidate candidate;
  candidate.id = id;
  candidate.shown = QString::fromUtf8(name);
  candidate.english = candidate.shown;
  candidate.enabled = enabled;
  candidate.modeHint = modeHint;
  return candidate;
}

// The commands as the dialog sees them in the 3D view: the sketch tool
// waits for a sketch.
std::vector<Candidate> commands() {
  return {command(chamfer, "Chamfer"),
          command(extrude, "Extrude"),
          command(fill, "Fill"),
          command(fillet, "Fillet"),
          command(profile, "Profile Cut"),
          command(rectangle, "2-Point Rectangle", false, openSketch)};
}

std::vector<QString> ids(const std::vector<Candidate>& candidates, const Listing& listing) {
  std::vector<QString> shown;
  for (const int row : listing.rows) {
    shown.push_back(candidates[static_cast<size_t>(row)].id);
  }
  return shown;
}

// The list as starts make it: the newest first, each once.
QStringList started(const QStringList& starts) {
  QStringList used;
  for (const QString& id : starts) {
    used = mitcad::search::withRecentCommand(used, id, mitcad::search::kRecentCommandList);
  }
  return used;
}

} // namespace

int recentCommandsTests() {
  using mitcad::search::kRecentCommandList;
  using mitcad::search::listRecent;
  using mitcad::search::normalizedText;
  using mitcad::search::recordsRecentStart;
  {
    // Extrude, Fillet and Extrude again: Extrude, then Fillet; each once.
    const QStringList used = started({extrude, fillet, extrude});
    CHECK(used == (QStringList{extrude, fillet}));
    // At most 20, the newest kept.
    QStringList many;
    for (int i = 0; i < kRecentCommandList + 5; ++i) {
      many.append(QStringLiteral("command.%1").arg(i));
    }
    const QStringList kept = started(many);
    CHECK(kRecentCommandList == 20);
    CHECK(kept.size() == kRecentCommandList);
    CHECK(kept.front() == QStringLiteral("command.%1").arg(kRecentCommandList + 4));
    CHECK(kept.back() == QStringLiteral("command.5"));
    // One started again moves to the top, the list keeps its length.
    const QStringList again = mitcad::search::withRecentCommand(kept, QStringLiteral("command.10"), kRecentCommandList);
    CHECK(again.size() == kRecentCommandList);
    CHECK(again.front() == QStringLiteral("command.10"));
    CHECK(again.count(QStringLiteral("command.10")) == 1);
  }
  {
    // The starts that are recorded: outside sketch editing, not the dialogs
    // themselves.
    CHECK(recordsRecentStart(extrude, false));
    CHECK(recordsRecentStart(QStringLiteral("edit.repeat"), false));
    CHECK(!recordsRecentStart(extrude, true));
    CHECK(!recordsRecentStart(rectangle, true));
    CHECK(!recordsRecentStart(QStringLiteral("tools.search"), false));
    CHECK(!recordsRecentStart(QStringLiteral("tools.recent"), false));
    CHECK(!recordsRecentStart(QString(), false));
    // The sketch's list (mitcad#4127): the starts in sketch editing only,
    // not the dialogs themselves.
    using mitcad::search::recordsRecentSketchStart;
    CHECK(recordsRecentSketchStart(rectangle, true));
    CHECK(recordsRecentSketchStart(extrude, true));
    CHECK(!recordsRecentSketchStart(rectangle, false));
    CHECK(!recordsRecentSketchStart(QStringLiteral("tools.search"), true));
    CHECK(!recordsRecentSketchStart(QStringLiteral("tools.recent"), true));
    CHECK(!recordsRecentSketchStart(QString(), true));
    CHECK(!recordsRecentSketchStart(QStringLiteral("sketch.finish"), true));
    CHECK(recordsRecentStart(QStringLiteral("sketch.create"), false));
  }
  const std::vector<Candidate> all = commands();
  {
    // Opened: the recent commands only, the newest first; the top selected.
    const QStringList used = started({extrude, fillet, extrude});
    const Listing listing = listRecent(all, QString(), used);
    CHECK(ids(all, listing) == (std::vector<QString>{extrude, fillet}));
    CHECK(listing.current == 0);
    CHECK(listing.hint.isEmpty());
    // An id of no command (one not there in this run) and a repeated one
    // are left out.
    const Listing stale = listRecent(all, QString(), {QStringLiteral("gone.command"), fillet, fillet, extrude});
    CHECK(ids(all, stale) == (std::vector<QString>{fillet, extrude}));
    // Nothing recorded: no rows (the dialog says so), nothing selected.
    const Listing none = listRecent(all, QString(), QStringList());
    CHECK(none.rows.empty());
    CHECK(none.current == -1);
  }
  {
    // "fil": Fillet, recent, at the top although Fill matches as well and
    // comes first by name in the search; under it the search's other
    // matches in its own ranking (Fill, then Profile Cut, which has the
    // letters inside); Extrude, recent, does not match.
    const QString text = normalizedText(QStringLiteral("fil"));
    const QStringList used = started({extrude, fillet, extrude});
    const Listing listing = listRecent(all, text, used);
    CHECK(ids(all, listing) == (std::vector<QString>{fillet, fill, profile}));
    CHECK(listing.current == 0);
    // The search alone selects Fill: its order is kept for the others.
    const Listing search = mitcad::search::list(all, text);
    CHECK(ids(all, search) == (std::vector<QString>{fill, fillet, profile}));
    // The search's own recent list still orders its equal matches.
    const Listing tie = listRecent(all, normalizedText(QStringLiteral("f")), {chamfer},
                                   started({fill, fillet}));
    CHECK(ids(all, tie).size() >= 3);
    CHECK(ids(all, tie).at(0) == chamfer);
    CHECK(ids(all, tie).at(1) == fillet);
    CHECK(ids(all, tie).at(2) == fill);
    // No recent command matches: the search's listing as it is, so the
    // field always finds a command; with nothing recorded the same.
    const Listing chamferText = listRecent(all, normalizedText(QStringLiteral("cham")), used);
    CHECK(ids(all, chamferText) == (std::vector<QString>{chamfer}));
    CHECK(chamferText.current == 0);
    const Listing fresh = listRecent(all, text, QStringList());
    CHECK(fresh.rows == search.rows);
    CHECK(fresh.current == search.current);
    // The search's hint too: "rect" outside a sketch.
    const Listing waiting = listRecent(all, normalizedText(QStringLiteral("rect")), used);
    CHECK(waiting.hint == openSketch);
    CHECK(waiting.current == -1);
  }
  {
    // A recent command that cannot run here. Waiting for the mode only: its
    // hint above it and nothing selected, as the search does.
    const Listing hinted = listRecent(all, QString(), {rectangle, extrude});
    CHECK(ids(all, hinted) == (std::vector<QString>{rectangle, extrude}));
    CHECK(hinted.hint == openSketch);
    CHECK(hinted.current == -1);
    // For another reason (a panel open): the newest that can run selected.
    std::vector<Candidate> panel = all;
    for (Candidate& candidate : panel) {
      candidate.enabled = candidate.id != fillet && candidate.id != rectangle;
    }
    const Listing busy = listRecent(panel, QString(), {fillet, extrude});
    CHECK(busy.hint.isEmpty());
    CHECK(busy.current == 1);
  }
  {
    // Kept in the local settings, read back each once and at most 20.
    QTemporaryDir directory;
    CHECK(directory.isValid());
    const QString organization = QCoreApplication::organizationName();
    const QString application = QCoreApplication::applicationName();
    const QSettings::Format format = QSettings::defaultFormat();
    QCoreApplication::setOrganizationName(QStringLiteral("MitcadRecentCommandsTest"));
    QCoreApplication::setApplicationName(QStringLiteral("MitcadRecentCommandsTest"));
    QSettings::setDefaultFormat(QSettings::IniFormat);
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
    {
      QSettings settings;
      settings.clear();
      settings.sync();
    }
    CHECK(mitcad::search::recentCommandList().isEmpty());
    mitcad::search::rememberRecentListCommand(extrude);
    mitcad::search::rememberRecentListCommand(fillet);
    mitcad::search::rememberRecentListCommand(extrude);
    CHECK(mitcad::search::recentCommandList() == (QStringList{extrude, fillet}));
    CHECK(QSettings().value(QStringLiteral("recentCommands")).toStringList() == (QStringList{extrude, fillet}));
    // The search's own list is a separate one.
    CHECK(!QSettings().contains(QStringLiteral("commands/recent")));
    QStringList edited{fillet, fillet};
    for (int i = 0; i < kRecentCommandList + 3; ++i) {
      edited.append(QStringLiteral("command.%1").arg(i));
    }
    QSettings().setValue(QStringLiteral("recentCommands"), edited);
    const QStringList read = mitcad::search::recentCommandList();
    CHECK(read.size() == kRecentCommandList);
    CHECK(read.front() == fillet);
    CHECK(read.count(fillet) == 1);
    // The sketch's own list (mitcad#4127): apart from the model's, which
    // stays as it is; the newest first, each once, at most the limit.
    CHECK(mitcad::search::recentSketchCommandList().isEmpty());
    const QStringList model = mitcad::search::recentCommandList();
    mitcad::search::rememberRecentSketchCommand(rectangle);
    mitcad::search::rememberRecentSketchCommand(QStringLiteral("sketch.circle"));
    mitcad::search::rememberRecentSketchCommand(rectangle);
    CHECK(mitcad::search::recentSketchCommandList() == (QStringList{rectangle, QStringLiteral("sketch.circle")}));
    CHECK(QSettings().value(QStringLiteral("recentSketchCommands")).toStringList() ==
          (QStringList{rectangle, QStringLiteral("sketch.circle")}));
    CHECK(mitcad::search::recentCommandList() == model);
    mitcad::search::rememberRecentListCommand(extrude);
    CHECK(mitcad::search::recentSketchCommandList().front() == rectangle);
    QSettings().setValue(QStringLiteral("recentSketchCommands"), edited);
    CHECK(mitcad::search::recentSketchCommandList().size() == kRecentCommandList);
    QCoreApplication::setOrganizationName(organization);
    QCoreApplication::setApplicationName(application);
    QSettings::setDefaultFormat(format);
  }
  return failures;
}
MITCAD_UNIT_TEST(recentCommandsTests);
