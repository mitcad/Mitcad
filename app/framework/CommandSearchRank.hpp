// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <utility>
#include <vector>

#include <QHash>
#include <QString>
#include <QStringList>

class QSettings;

namespace mitcad {
class CommandLayout;
}

namespace mitcad::search {

// A command as the command search (S) weighs it against the text typed.
struct Candidate {
  QString id;           // its command id, as the recent list keeps it
  QString shown;        // its name as the interface shows it
  QString english;      // its English name; the same as `shown` in English
  QStringList keywords; // other words it is found by
  bool enabled = true;  // it can run now
  // When it cannot run only because of the mode it waits for (a sketch
  // tool outside a sketch, mitcad#1681), the row that says how to get
  // there: "Open a sketch first: Create Sketch (Alt+S)". Empty when it can
  // run, or when something else keeps it from running.
  QString modeHint;
  // A command of the mode open now (a sketch's own command in a sketch):
  // ahead of another command of the same name that matches as well, which
  // runs the same (Edit Parameters of the Manage tab and of SKETCH >
  // MODIFY, mitcad#2951).
  bool ofOpenMode = false;
  // Starts a sketch tool of the same name in a new 3D sketch (mitcad#7918:
  // Line of the 3D Curves menus): after every other command that matches as
  // well, and no reason to leave out the hint that the tool itself waits for
  // a sketch.
  bool startsSketchTool = false;
};

// The text typed as the search compares it: trimmed, in lower case, without
// a trailing "..." or ellipsis ("Library Sources..." finds Library
// Sources…).
QString normalizedText(const QString& typed);

// How well `text` (normalizedText) matches the command: lower is better,
// -1 is no match. 0 the whole name, 1 the start of the name, 2 the start of
// a word of it, 3 inside it, 4 the start of a keyword, 5 its letters in
// order ("fll" for Fillet); the better of the shown and the English name.
// When none of these, 6 when each word of a text of several words is in
// the shown or the English name or a keyword, in any order (mitcad#1682:
// "keskipiste suorakulmio" finds Keskipistesuorakulmio, "rectangle center"
// Center Rectangle). An empty text is 6 for every command.
int score(const Candidate& candidate, const QString& text);

// The search's list.
struct Listing {
  // When the best matches cannot run until the mode changes (a sketch tool
  // outside a sketch): their mode hint, shown as a row above them; empty
  // for none.
  QString hint;
  // Indexes into the candidates, in the list's order: with a hint, the
  // matches that wait for the mode and match better than any command that
  // can run, then those that can run, then the other matches that cannot;
  // without one, those that can run, then the others. Within each, the
  // better match first; among equal matches the commands run last first
  // (the recent list, mitcad#1690), then by the shown name, of the same
  // name the open mode's own first (ofOpenMode).
  std::vector<int> rows;
  // The position in `rows` of the row selected at first (Enter runs it):
  // the first if it can run and no hint is shown; -1 for none, so that
  // Enter does not start a weaker match (mitcad#1681).
  int current = -1;
};

// `recent`: the ids of the commands run last, the newest first
// (recentCommands()); empty for no history, which keeps the name order.
Listing list(const std::vector<Candidate>& candidates, const QString& text, const QStringList& recent = {});

// The commands run last (mitcad#1690), which come first among equal
// matches: kept in the local settings ("commands/recent", the commands'
// ids, the newest first), per user, as the Appearance picker keeps its
// Recent (mitcad#1685).
constexpr int kRecentCommands = 10;
QStringList recentCommands();
// Puts a command just run first in the settings' list. A command's start
// calls it through rememberStart (RecentCommandGrid.hpp).
void rememberRecentCommand(const QString& id, QSettings& settings);
// The recent list with `id` first (moved there when it was in it), at most
// `limit` long; an empty id changes nothing.
QStringList withRecentCommand(const QStringList& recent, const QString& id, int limit = kRecentCommands);

// The other names of commands (mitcad#1983): MitCad keeps its own command
// names, and the names users know the same function by from other programs
// are keywords of the command ("change parameters" finds Edit Parameters…,
// "canvas" Image Reference). Plain function names only. The registry adds
// them to each command's `keywords` (CommandRegistry::add);
// app.layout_coverage fails for an id here that is no command.
const std::vector<std::pair<QString, QStringList>>& otherNames();
// `keywords` with the command's other names after them, each word once.
QStringList withOtherNames(const QString& id, const QStringList& keywords);

// The command search's place line (mitcad#1983): where a command sits, read
// from the layout held in memory (the default with the user's layer,
// CommandLayoutStore), so it follows a command the user moved. Its home
// place first (CommandLayout::home), then its other toolbar groups, then the
// menu bar's menus: "Solid › Create, Surface › Create, Menu bar › Tools";
// `captions.nowhere` for a command in none. A toolbar submenu counts as its
// group.
struct PlaceCaptions {
  std::function<QString(const QString& key)> ribbon; // a tab's or group's key: "Solid", "Create"
  std::function<QString(const QString& key)> menu;   // a menu's key: "Tools"
  QString menuBar;                                   // "Menu bar"
  QString nowhere;                                   // "No toolbar place"
};
QStringList placeTexts(const CommandLayout& layout, const QString& id, const PlaceCaptions& captions);
QString placeLine(const CommandLayout& layout, const QString& id, const PlaceCaptions& captions);
// The place line of every command of the layout, by its id, as placeLine
// gives it; a command without one here is in no place (captions.nowhere).
// One walk of the layout, each key's caption asked once (mitcad#6577).
QHash<QString, QString> placeLines(const CommandLayout& layout, const PlaceCaptions& captions);

// Recent Commands (R, mitcad#3492): the commands the user started last
// outside sketch editing, the newest first, each once, at most
// kRecentCommandList, kept in the local settings ("recentCommands", their
// ids). Apart from the search's own recent list above ("commands/recent",
// mitcad#1690), which also counts the starts in a sketch and only breaks
// ties.
constexpr int kRecentCommandList = 20;
// Whether a start that MainWindow::trigger takes goes into the list: not
// in sketch editing (`sketchEditing`, also over a sketch command's panel),
// not Command Search and not Recent Commands themselves, which would head
// their own list.
bool recordsRecentStart(const QString& id, bool sketchEditing);
QStringList recentCommandList();
// Puts a command just started first in the settings' list.
void rememberRecentListCommand(const QString& id, QSettings& settings);
// Recent Commands' list. `used`: recentCommandList(); `recent`: the
// search's own list for its order among equal matches. First the commands
// of `used` that match `text`, in their order of use (each once, an id of
// no candidate left out); with an empty text nothing else. With a text
// typed, under them the search's other matches in its own ranking (list()),
// so that the field always finds a command; when none of `used` matches,
// the search's listing as it is, with its hint. The row selected at first
// is the top row when it can run; when it waits for the mode only, its
// mode hint is shown above it and nothing is selected (as the search does);
// otherwise the first row that can run.
Listing listRecent(const std::vector<Candidate>& candidates, const QString& text, const QStringList& used,
                   const QStringList& recent = {});

// Recent Commands in a sketch (mitcad#4127): the commands the user started
// while a 2D or 3D sketch was edited (also over a sketch command's panel),
// the newest first, each once, at most kRecentCommandList, kept in the
// local settings ("recentSketchCommands", their ids), apart from the
// model's list above, which stays as it is. Recent Commands opened in a
// sketch lists these instead of the model's.
// Whether a start that MainWindow::trigger takes goes into it: in sketch
// editing, not Command Search and not Recent Commands themselves, and not
// Finish Sketch (sketch.finish), which ends every sketch and would head
// the next one's list.
bool recordsRecentSketchStart(const QString& id, bool sketchEditing);
QStringList recentSketchCommandList();
// Puts a command just started in a sketch first in the settings' list.
void rememberRecentSketchCommand(const QString& id, QSettings& settings);

} // namespace mitcad::search
