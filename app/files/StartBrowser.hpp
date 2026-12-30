// SPDX-License-Identifier: MIT
#pragma once

// The Start page's project browser (mitcad#1301, app/COMMANDS.md "The Start
// tab"; the page is files/StartPage): what its two columns and its one
// search show, on top of File › Open from Project's data
// (projects/ProjectBrowserData) and the recent list (files/RecentDesigns).
//
//   left:  Recent, Pinned, then the projects grouped by where they live
//          (mitcad#2336, StartGroups.hpp: Projects, those with versions by
//          name, then MitCad Cloud's groups, each with its add row),
//          Community while MitCad Cloud is on (mitcad#2335,
//          StartCommunity.hpp);
//   right: for Recent and Pinned the recent list's cards as before; for a
//          project its breadcrumb (project › folder › …), its sub-folders and
//          its designs as cards; while the search holds text the designs whose
//          name holds it, in every project and in the recent list.
//
// A project is shown in one of two views (mitcad#2093): Cards walks it one
// folder at a time (the breadcrumb, the sub-folders as buttons, the designs
// as cards); Tree, the default (mitcad#7844), shows its folders as a tree
// beside the chosen folder's design cards and, after them, its other files'.
// The row and folder shown and the view are remembered for the next start
// (the local settings start/browseRow, start/browseRoot, start/browseFolder,
// start/browseView). A card's preview is the one a save writes
// (recent::designPreviewPath), looked for only on this computer: nothing is
// downloaded for it. Plain Qt Core, for app.unit.
//
// Keys, as the logs have them: a project design's card "<project>/<path>"
// (BrowserEntry::key), a recent design's that is in no listed project its
// file's name ("bracket.mitcad").

#include <QDateTime>
#include <QHash>
#include <QList>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../projects/ProjectBrowserData.hpp"
#include "RecentDesigns.hpp"

namespace mitcad::start {

// A row of the left column, with the folder shown in a project. Cloud
// (mitcad#2336): a MitCad Cloud project that has no working copy on this
// computer, its id in `root`.
struct Row {
  enum class Kind { Recent, Pinned, Project, Community, Cloud };
  Kind kind = Kind::Recent;
  QString root;   // a project's folder (absolute, '/'); a cloud project's id
  QString folder; // the folder shown in it, relative ("" its top)

  bool operator==(const Row& other) const;
  bool operator!=(const Row& other) const { return !(*this == other); }
};

// The settings keys of the remembered row.
QString rowKey();    // "start/browseRow": "recent", "pinned", "project", "community" or "cloud"
QString rootKey();   // "start/browseRoot"
QString folderKey(); // "start/browseFolder"

// The row remembered (Recent when none), and remembering one.
Row loadRow();
void saveRow(const Row& row);

// How a project is shown (mitcad#2093): its folders one at a time with
// the breadcrumb, or as a tree. The same for every project.
enum class View { Cards, Tree };

// The settings key of the view: "start/browseView", "cards" or "tree".
QString viewKey();
// The view remembered (Tree when none, Cards for an unknown word), and
// remembering one.
View loadView();
void saveView(View view);
// The view's word in the settings and the logs: "cards", "tree".
QString viewWord(View view);

// The folders of a project's tree to unfold for `folder` to be shown
// selected and unfolded: each folder above it, then itself ("parts",
// "parts/sub" for "parts/sub"); none for the project's top.
QStringList openFolders(const QString& folder);

// The logs' line of a project's tree: "Start page tree: Shop | Shop/parts/
// | Shop/parts/sub/ (current Shop/parts/)": the project, then every
// folder (allFolders' order), then the folder shown.
QString treeLine(const ProjectRow& project, const QString& projectKey, const QString& folder);

// The row to show for `row` among the listed projects: a project's row with
// the project's listed spelling, at its top when the folder is gone; Recent
// when the project is not listed. Recent and Pinned stay as they are.
Row shownRow(const Row& row, const QVector<ProjectRow>& projects);

// The Community row (mitcad#2335): shown only while MitCad Cloud is on and
// the window has a cloud; the row to show for `row` then: Recent for
// Community, or a cloud project (mitcad#2336), while it is not shown (a
// start with the cloud off, the cloud turned off), any other row as it is.
bool communityShown(bool cloudOn, bool hasCloud);
Row shownRow(const Row& row, bool communityShown);

// Whether two absolute paths are the same file or folder (case ignored on
// Windows).
bool samePath(const QString& a, const QString& b);

// A card on the right side: a design's or, in a project's Tree, another
// file's of the project (mitcad#7844: opened with the system's app, never as
// a design). Folder: a folder dragged in the tree, which has no card.
struct Card {
  enum class Kind { Design, File, Folder };
  Kind kind = Kind::Design;
  QString path;     // absolute, '/'
  QString name;     // the file's name, "gear.mitcad"
  QString type;     // "MITCAD": the suffix in capitals
  QString location; // the second line: "Shop / parts" (a project's design), "Projects / Robot arm" (recent)
  QString key;      // the logs' key (above)
  QDateTime when;   // a project design's last change, a recent design's last open (invalid: not known)
  bool pinned = false;
  bool missing = false;   // a recent design whose file is gone
  bool inProject = false; // a listed project's design, file or folder
  QString preview;        // the preview's file, empty when none was found (yet)
  // Its project's folder and its path in it ("parts/gear.mitcad", '/'), empty
  // for a recent design (mitcad#5673: its Rename… and Delete).
  QString projectRoot;
  QString projectPath;
};

// A recent design's card (the recent list as before).
Card recentCard(const RecentDesign& design);
// A project design's or other file's card; `pinned` the pinned paths
// (recent::pinnedPaths).
Card projectCard(const BrowserEntry& entry, const QStringList& pinned);
// A folder of a project's tree, as it is dragged (`folder` not the top).
Card folderCard(const ProjectRow& project, const QString& projectKey, const QString& folder);
// A project design's or other file's absolute path.
QString designPath(const BrowserEntry& entry);
// "Shop / parts / sub": the project's name and the design's folders.
QString locationText(const BrowserEntry& entry);

// The cards of a place's designs and, `withFiles`, its other files after them
// (its folders left out), in its order.
QVector<Card> placeCards(const QVector<BrowserEntry>& entries, const QStringList& pinned, bool withFiles = false);
// The folders of a place's contents.
QVector<BrowserEntry> placeFolders(const QVector<BrowserEntry>& entries);

// A card's preview and time looked for on this computer: the preview a save
// wrote, when there is one (a design's only); the file's own time when none is
// known.
void findLocally(Card* card);

// The search: the designs whose name (the file's without its suffix) holds
// `text`, case ignored: every listed project's (searchDesigns: by project,
// then path), then the recent list's that are in none of them (in the
// list's order). Nothing for a text that is only spaces.
QVector<Card> searchCards(const QVector<ProjectRow>& projects, const QHash<QString, QString>& keys,
                          const QList<RecentDesign>& recent, const QString& text, const QStringList& pinned);

// The logs' lines: "Start page projects: Shop (local) | Team (cloud)"
// ("none"), "Start page place: Shop/parts/ (1 folders, 2 designs)" (", 3
// files" after them where it has other files), "Start page search results: 2
// (Team/bolts/hex-bolt.mitcad | hex.mitcad)" ("0").
// The places' and the designs' keys are marked for a report's log
// (mcp/LogNames.hpp, mitcad#7041), as in treeLine's.
QString projectsLine(const QVector<ProjectRow>& projects);
QString placeLine(const QString& placeKey, const QVector<BrowserEntry>& entries);
QString searchLine(const QVector<Card>& cards);

// A project design card's Rename… and Delete (mitcad#5673): offered on the
// card of a design of a Local or git project among `projects` (the kinds
// the Projects panel renames and deletes in); not on a recent design's
// outside them, a MitCad Cloud working copy's or a project's without
// versions. The same for another file's card and a dragged folder.
bool designEditable(const Card& card, const QVector<ProjectRow>& projects);
// The name Rename… starts with: the design's file name without ".mitcad".
QString designBaseName(const Card& card);
// The design's new path in its project for the name typed: in the same
// folder, with ".mitcad" (a typed one taken off, spaces around it too);
// empty when the name cannot be a design's (the Projects panel's rules:
// empty, starts or ends with a dot, or holds / \ < > : " | ? * or a control
// character).
QString renamedDesignPath(const Card& card, const QString& typed);

// A design, another file or a folder of a project dropped on a folder
// (mitcad#7379, mitcad#7844): its new path, its name kept, in `folder` ("" the
// top) of the project at `root`. Empty where nothing moves: what is not
// designEditable, another project, the folder it is in, a folder into itself
// or below itself (movesInto), or what `projects` (as read last) no longer
// lists.
QString movedPath(const Card& card, const QString& root, const QString& folder, const QVector<ProjectRow>& projects);

// The project view's New Folder… (mitcad#5961): offered in the project at
// `root` among `projects` when it is a Local or git project (where the
// Projects panel offers New Folder); not in a MitCad Cloud working copy, a
// project without versions, one that is gone or cannot be read.
bool foldersEditable(const QString& root, const QVector<ProjectRow>& projects);
// The new folder's path in its project for the name typed (trimmed) in the
// folder `parent` ("" the project's top); empty when the name cannot be a
// folder's (the rules of renamedDesignPath).
QString newFolderPath(const QString& parent, const QString& typed);

// A design card's Show in Folder (mitcad#5998): the absolute folder ('/')
// that holds the card's file, for a project's design, a recent design and
// a search result's alike; empty when the file is not on this computer (a
// recent design whose file is gone, a MitCad Cloud design not yet on
// disk), which turns the entry off.
QString designFolder(const Card& card);

} // namespace mitcad::start
