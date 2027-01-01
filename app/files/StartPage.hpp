// SPDX-License-Identifier: MIT
#pragma once

// The Start page (mitcad#1258, GitHub mitcad/Mitcad#125; app/COMMANDS.md
// "The Start tab"): the content of the ribbon's START tab, which comes
// before SOLID, BUILD and MAKE and is there at any time. It is a child of
// the 3D view and covers all of it, as a drawing's workspace does
// (drawings/DrawingWorkspace.hpp), so it shows the same in the Floating and
// the Docked layout and in the AppKit frontend, whose ribbon shows the
// retained ribbon's tabs; its content starts below the rows that float over
// the view's top (OcctViewer::overlayInsets). While it shows, the window
// hides the cards over the view (MainWindowStart.cpp). Its backdrop is a
// rounded surface inset from the view's edges as the floating cards are,
// with the view's own background around it (StartBackdrop.hpp,
// mitcad#1439).
//
// From the top: "Welcome to MitCad" with What's New in X.Y (the version's
// release page in the browser: nothing is fetched at start-up); the quick
// actions New Design (in the default units for new designs), Open
// Design…, Open Project… and Import File…, each with its key; the designs'
// browser (mitcad#1301, StartBrowser.hpp): one search over every project
// and the recent list, the cards or the compact list, and two columns:
// left Recent and Pinned (the recent list, recent::load, all or the pinned
// ones), then the projects grouped by where they live (mitcad#2336,
// StartGroups.hpp: Projects, My public projects, My private projects with
// Pro, each organization; one icon per project, cloud folders opened in
// place, reorganizing in MitCad Cloud, each group's own add row, whose add
// card replaces the right column: StartAddCard.hpp), the row shown
// highlighted; the notice of the last move or rename with Undo at the
// right column's top; a cloud project not on this computer with Open;
// right the recent
// designs' cards, or a project's breadcrumb (project › folder › …, each
// part goes there) with the Tree / Cards toggle at its right end
// (mitcad#2093) and, in Cards, its sub-folders as buttons and its designs
// as cards, in Tree (the default, mitcad#7844) its folders as a tree (the
// folder shown unfolded and selected; the arrow keys fold and unfold, Enter
// goes into a folder's cards, where Enter opens a design) beside the
// folder's cards, its designs' and then its other files', or the search's
// results with their project and folder. A card has the
// preview a save writes (else the type's icon), the file's name, type,
// folder (a project's design: its project and folders) and when it was
// opened (changed), a star that pins it; a missing file is shown as such
// with Remove. The projects are read on a thread of their own as Open from
// Project reads them (readProjects, `project_tree`): no network, nothing
// downloaded. The row, the folder shown and the view are remembered for
// the next start. More designs than fit scroll in the browser's panel, in an
// area of their own, and the rest of the page stays where it is
// (mitcad#6967); the page itself scrolls only in a window lower than its
// least height.
// Then a drop area (a CAD file dropped anywhere on the page opens or is
// imported); Resources: Component Libraries, User Guide, Tutorials,
// Keyboard Shortcuts and Connect AI Assistant, each running the command
// that is there today (Tutorials, Help › Tutorials…, shows the tutorials to
// choose from in the page's centre in place of the designs' browser,
// mitcad#2346, tutorials/TutorialChoice.hpp, whose breadcrumb leads back);
// and at the bottom Show start page at launch (on by default),
// Preferences… and Report an Issue (the issue list).
//
// Under Resources the MitCad Cloud card (mitcad#2322), where the window has
// a cloud (Host::cloudService): while the cloud is off (cloudEnabled,
// cloud/CloudConsent.hpp) what it brings in three rows, that MitCad does
// not connect to it until it is turned on and that Preferences turns it off
// again, Turn on MitCad Cloud (the command cloud.turn_on: the one sign-in
// in the browser, and the acceptance of the service's Terms of Service: no
// tick box, no second confirmation) and the links to the Terms of Service
// and the Privacy Notice; once on, "On" and: signed in, the account and
// Open from Cloud…; connected without an account (the app's own identity),
// that, Open from Cloud… and Sign In…. On means connected: the sign-in
// (a modal dialog of the cloud's controller) turns it on only once it
// succeeds, so the card has no state between. It follows CloudConsent's enabledChanged (signed out, by Preferences or by
// the service, the cloud is off again) and the account
// (cloudAccountChanged). Where the window is too low for the right column,
// the card leaves out its three rows, and where it is too low without them,
// the Resources' rows show their titles alone, their lines in their
// tooltips (fitSide, mitcad#5502). Signed in with an account,
// the card shows the account's Activity under the storage bar
// (StartActivity.hpp, mitcad#2347).
//
// The Community row (mitcad#2335, StartCommunity.hpp) after the project
// groups, while MitCad Cloud is on and the window has a cloud
// (Host::community); chosen, the right column is the community's gallery
// and the search box searches it. It is the last row of the MitCad Cloud
// section, whose heading (StartGroups.hpp) is shared with the account's
// groups (mitcad#2978); the cloud card's Browse Community (while on) and
// Open Project…'s Browse Community… (browseCommunity) choose it too, with
// the gallery shown. It follows CloudConsent's
// enabledChanged: turned off, the row goes, the view forgets what it read
// and Community falls back to Recent (also at a start with the cloud off).
//
// Logs for UI tests (window coordinates, only what changed): "Start page
// action New Design at x,y" (Open Design, Open Project, Import File),
// "Start page filter Recent at x,y" (Pinned), "Start page project <name> at
// x,y" and the groups' other places (StartGroups.hpp), "Start page notice
// undo at x,y", "Start page cloud only open at x,y", "Start page found
// <name> at x,y", the add card's (StartAddCard.hpp), "Start page crumb <place key> at
// x,y", "Start page folder <folder key> at x,y", "Start page search at
// x,y", "Start page view Cards at x,y" (List), "Start page browse Tree at
// x,y" (Cards: the project's view), "Start page tree folder <place key> at
// x,y" (each row of the tree in sight), "Start page card <key> at
// x,y", "Start page star <key> at x,y", "Start page remove <key> at x,y"
// (a card's key: StartBrowser.hpp), "Start page resource User Guide at
// x,y", "Start page link Preferences at x,y" (Report an Issue, What's
// New), "Start page show at launch at x,y"; "Start page recent designs
// (all): a.mitcad (preview) | b.step (no preview) | c.mitcad (missing)"
// ("(pinned)", "none" when empty), "Start page projects: Shop (local) |
// Team (cloud)", "Start page place: Shop/parts/ (1 folders, 2 designs)",
// "Start page search results: 1 (Team/bolts/hex-bolt.mitcad)" with "Start
// page search result: <key> (Team / bolts)" for each, "Start page cards:
// <key> (preview) | <key> (no preview)" (a project's or a search's cards
// once their previews were looked for), "Start page new design units: mm",
// "Start page shown", "Start page hidden", "Start page chosen: <action>",
// "Start page filter: all|pinned" (each choice logs the list again),
// "Start page pinned: <key>", "Start page unpinned: <key>", "Start page
// removed: <key>", "Start page view: cards|list", "Start page dropped:
// <names>", "Start page at launch: on|off", "Start page browse view:
// tree|cards" (a project shown, and each choice), "Start page tree: Shop |
// Shop/parts/ | Shop/parts/sub/ (current Shop/parts/)" (start::treeLine)
// "Start page tree folded: <place key>" (unfolded), "Start page
// keyboard: card <key>" (Enter on the tree) and "Start page section:
// tutorials|designs" (the centre's choice, mitcad#2346); the cloud's card: "Start page
// cloud card at x,y", "Start page cloud turn on at x,y" (sign in, open,
// terms: the line with the links), "Start page cloud: off" (with "
// (no rows)" while the card leaves out its rows), "Start page cloud: on,
// signed in" ("on, without an account"); the Community row: "Start page
// community row at x,y", "Start page community row: shown" ("hidden"),
// "Start page filter: community", "Start page cloud browse community at
// x,y", "Start page community: browse from the cloud card" ("from Open
// Project"), and StartCommunity.hpp's lines.
//
// Another file of a project (mitcad#7844): "Start page file <key> at x,y",
// "Start page rename file dialog: <key>", "Start page file renamed: <key> to
// <name>", "Start page file deleted: <key>", "Start page files added: <place
// key>"; "Start page browse choices: names|icons" (Tree and Cards at the
// path's end, as they change).
//
// A design's or other file's card, or a folder of the tree, dragged onto a
// folder (mitcad#7379): "Start page dragging <key>", "Start page drag: <key>
// to <place key>", "Start page moved: <key> to <new key>", "Start page drop
// refused: <key>" (" on <place key>"), "Start page drag ended without a drop:
// <why>", "Start page kept as it was while a design was dragged" (made again
// after it).
//
// Reading the projects (mitcad#5750): nothing read by the page yet, the
// projects earlier reads found, the last run's too (mitcad#6128), show at
// once ("Start page projects: shown from earlier reads, <n> projects, read
// again"); the project the page shows, when it is not among them, is read
// alone first ("Start page projects: <key> read first in <n> ms"), then all
// of them ("Start page projects: all read in <n> ms", then "Start page
// projects: read times: <folder> project_tree <n> ms, presets <n> ms,
// unchanged | …", or "<n> files read[, history read]" in place of
// unchanged). A whole read that a newer one follows (a project chosen
// meanwhile) does not take the page off the project it shows. Open Project…
// shows a project with showProject ("Start page project shown: <root>[,
// folder <folder>]").

#include <functional>
#include <optional>
#include <utility>

#include <QHash>
#include <QJsonObject>
#include <QList>
#include <QPair>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QWidget>

#include "../framework/HeldRows.hpp"
#include "../projects/ProjectRowText.hpp"
#include "RecentDesigns.hpp"
#include "StartAddCard.hpp"
#include "StartBrowser.hpp"
#include "StartCardDrag.hpp"
#include "StartResources.hpp"

class QAbstractButton;
class QCheckBox;
class QContextMenuEvent;
class QDragEnterEvent;
class QDragLeaveEvent;
class QDragMoveEvent;
class QDropEvent;
class QGridLayout;
class QHBoxLayout;
class QLabel;
class QLineEdit;
class QMimeData;
class QMouseEvent;
class QPoint;
class QScrollArea;
class QToolButton;
class QTreeWidget;
class QTreeWidgetItem;
class QVBoxLayout;
class QWheelEvent;

namespace mitcad {

class CloudActivity;
class CloudCommunity;
class CloudSpaces;
class OcctViewer;
class RemoteTask;
class StartActivity;
class StartAddCard;
class StartCommunity;
class StartGroups;

namespace spaces {
struct Group;
}
namespace community {
struct Publication;
}

class StartPage : public QWidget {
  Q_OBJECT

public:
  // What the page asks the window to do.
  struct Host {
    // Runs a command of the window by its id ("file.new_design").
    std::function<void(const QString& id)> trigger;
    // A command's key as the menus show it ("Ctrl+N"), empty: none.
    std::function<QString(const QString& id)> shortcutText;
    // A command's name and icon as its definition has them (mitcad#5576:
    // Resources' rows show them); an empty name: no such command.
    std::function<StartCommandLook(const QString& id)> commandLook;
    // Opens a recent design or a project's as File › Open Recent does (it
    // joins the recent list).
    std::function<void(const QString& path)> open;
    // Whether MitCad opens or imports a dropped file, and the drop itself
    // (as on the window: a design opens, other files come in).
    std::function<bool(const QString& path)> canOpen;
    std::function<void(const QStringList& paths)> drop;
    // The units of a new design (Preferences › General).
    std::function<QString()> defaultUnits;
    // An address in the browser (logged instead in UI tests).
    std::function<void(const QString& url)> openUrl;
    // The workspace tabs: the page's content starts below them where they
    // float over the view (null: below the view's floating rows).
    std::function<QWidget*()> tabBar;
    // A bar that floats over the view's bottom (the Floating layout's
    // message band): the page's footer stays above it while it shows.
    std::function<QWidget*()> bottomBar;
    // The room another toolkit's band keeps over the view's bottom, in the
    // view's points (the AppKit message band, mitcad#1358): the footer stays
    // above it too; null: none.
    std::function<int()> bottomInset;
    // The edit locks' session of this run, for reading the projects (whose
    // locks are this window's).
    std::function<QString()> session;
    // A project's marks as the Projects panel shows them (its state icon,
    // the words for its tooltip); null: Local or Cloud only.
    std::function<RowMarks(const ProjectRow& row)> projectMarks;
    // The projects as read (mitcad#2348, files/BackgroundSync.hpp); `shown`:
    // the read of the page's show.
    std::function<void(const QVector<ProjectRow>& projects, bool shown)> projectsListed;
    // MitCad Cloud's card (mitcad#2322): the service's address (its Terms
    // of Service and Privacy Notice), the account signed in (empty: none)
    // and whether the cloud is connected as the app's own identity, without
    // an account; null cloudService: the window has no cloud, and there is
    // no card.
    std::function<QString()> cloudService;
    std::function<QString()> cloudAccount;
    std::function<bool()> cloudAppIdentity;
    // The account's unread notices: new replies to its reports (the cloud
    // card's My Reports line).
    std::function<int()> cloudNotices;
    // The account's activity for the cloud card (mitcad#2347); null, or
    // answering null: no Activity on the card.
    std::function<CloudActivity*()> activity;
    // The community's gallery (mitcad#2335); null, or answering null: no
    // Community row.
    std::function<CloudCommunity*()> community;
    // A publication's Open (mitcad#2978): its design (`design` its path in
    // the publication, "" the first) read-only in a tab of its own, fetched
    // into the cache of Community parts with the copy's `licence`; `done`
    // with "" once it is open, else the failure in words.
    std::function<void(const community::Publication& publication, const QString& licence, const QString& design,
                       std::function<void(const QString& error)> done)>
        openCommunity;
    // MitCad Cloud's spaces for the project groups (mitcad#2336); null, or
    // answering null: Projects alone.
    std::function<CloudSpaces*()> spaces;
    // The add card's results, each opened as the window's project: a new
    // project made on this computer (create_project's answer), a clone, a
    // folder opened as a project.
    std::function<void(const QString& root, const QJsonObject& answer)> projectMade;
    std::function<void(const QString& root)> projectCloned;
    std::function<void(const QString& folder)> openProjectFolder;
    // Add Project's More Options…: the page left for the design, then the
    // New Project dialog.
    std::function<void()> newProjectDialog;
    // A local project's Move Project to MitCad Cloud… and Remove from List; a
    // working copy removed from this computer (asked there).
    std::function<void(const QString& root)> moveToCloud;
    std::function<void(const QString& root)> removeFromList;
    std::function<void(const QString& root, const QString& name)> removeWorkingCopy;
    // A local project's Rename… (mitcad#6695): its display name ("" the
    // default), as Project Settings writes it; false with the refusal in
    // words in `problem`.
    std::function<bool(const QString& root, const QString& name, QString* problem)> renameProject;
    // A git project's Sync Now (its project opened first).
    std::function<void(const QString& root)> syncProject;
    // A working copy's Rights…; a page of MitCad Cloud's site opened signed
    // in (`next` its path, "" the account's).
    std::function<void(const QString& root)> cloudRights;
    std::function<void(const QString& next)> openInCloud;
    // Suggest with AI in the publish forms (mitcad#2609): whether the chat's
    // agent takes a message now; the agent looked for when a form opens; the
    // chat shown with the message (`text` in the chat, `context` for the
    // agent). Null aiReady: no button.
    std::function<bool()> aiReady;
    std::function<void()> aiCheck;
    std::function<void(const QString& text, const QString& context)> aiSuggest;
    // The form that asked is done: the chat it showed goes again.
    std::function<void()> aiDone;
    // The tutorials to choose from (mitcad#2346,
    // tutorials/TutorialChoice.hpp), made the first time the page shows
    // them; `back` shows the designs' browser again. Null: no tutorials.
    std::function<QWidget*(std::function<void()> back)> tutorials;
    // A Local or git project's design card's Rename… and Delete
    // (mitcad#5673), as the Projects panel's (paths relative to the project
    // at `root`): true when it was renamed or deleted. A rename's refusal of
    // the name (there already, not a valid name) is put in `nameRefused` in
    // words for the page to ask again; other refusals are told by the window.
    std::function<bool(const QString& root, const QString& from, const QString& to, QString* nameRefused)>
        renameDesign;
    std::function<bool(const QString& root, const QString& path)> deleteDesign;
    // Its Move to Project… (mitcad#6695), as the Projects panel's: the
    // window asks where and moves it; `moved` gets its new file (absolute)
    // once it is only there.
    std::function<void(const QString& root, const QString& path, std::function<void(const QString& file)> moved)>
        moveDesign;
    // A design card's Version History… (mitcad#8207), as the Projects
    // panel's (`path` absolute): the design is not opened for it. Whether
    // the file is in a project with versions.
    std::function<void(const QString& path)> versionHistory;
    std::function<bool(const QString& path)> hasVersions;
    // A folder's Rename… and Delete (mitcad#6695), as renameDesign and
    // deleteDesign; Delete's question counts the designs of `project`, as
    // the page read it.
    std::function<bool(const QString& root, const QString& from, const QString& to, QString* nameRefused)>
        renameFolder;
    std::function<bool(const ProjectRow& project, const QString& path)> deleteFolder;
    // Another file of a project (mitcad#7844), as the Projects panel's:
    // opened with the system's app (`path` absolute), deleted (as
    // deleteFolder; its Rename… and moves are renameDesign's), and files
    // asked for and copied into `folder` ("" the top) of the project at
    // `root`, true when they were.
    std::function<void(const QString& path)> openFile;
    std::function<bool(const ProjectRow& project, const QString& path)> deleteFile;
    std::function<bool(const QString& root, const QString& folder)> addFiles;
    // The project view's New Folder… (mitcad#5961), as the Projects panel's
    // (`path` relative to the project at `root`): true when it was made. A
    // refusal of the name (there already, not a valid name) is put in
    // `nameRefused` in words for the page to ask again; other refusals are
    // told by the window.
    std::function<bool(const QString& root, const QString& path, QString* nameRefused)> newFolder;
    // A context menu of the page is about to open, its kind in fixed words
    // ("card", "file", "folder", "project", "cloud project", "cloud
    // folder", "cloud group", "tutorial"; no names), for a report's recent
    // actions (mitcad#7207).
    std::function<void(const QString& kind)> menuShown;
    QString version;    // "0.43.0"
    QString issuesUrl;  // the issue list
    QString releaseUrl; // this version's release page
  };

  StartPage(OcctViewer* viewer, Host host);
  ~StartPage() override;

  // Shows it over the view with the list read again, or hides it.
  void showPage();
  void hidePage();
  // The list read again (a design opened, saved or pinned elsewhere).
  void refresh();
  // What a rename or move did (paths relative to the project at `root`), as
  // the window learnt it from the command's answer: the project's cards and
  // folders have the new paths at once and keep their places until the
  // projects are read again, so that a click made during the command opens
  // what it was aimed at (mitcad#8188).
  void entryMoved(const QString& root, const QString& from, const QString& to);
  // Only the projects read again (their marks after a background sync,
  // mitcad#2348).
  void reloadProjects() { loadProjects(); }
  // Logs the places of its controls again when they changed.
  void logPlaces();
  // The cloud's account changed (signed in or out): its card again.
  void cloudAccountChanged();
  // The account's unread notices changed (the cloud card's My Reports).
  void cloudNoticesChanged();
  // A new notice or activity entry came on the live events: the card's
  // activity read again while the page shows (mitcad#2347).
  void cloudActivityArrived();
  // The add card of a group (mitcad#2336): "projects" (File › New
  // Project…), "public" (New Project in MitCad Cloud…); false when the
  // group is not shown (the cloud off, not read yet).
  bool showAddCard(const QString& groupKey);
  // Publish Design to MitCad Cloud… (mitcad#2480): the add card of
  // `groupKey` ("public": My public projects) in its publish form. While
  // the cloud groups are being read it shows once they are (a read that
  // fails says so in the page's notice); false when MitCad Cloud is off or
  // without an account.
  bool showPublishCard(const QString& groupKey, const StartAddCard::Publish& publish);
  // Move Project to MitCad Cloud… (mitcad#2486): the add card of
  // `groupKey` in its move form, as showPublishCard.
  bool showMoveCard(const QString& groupKey, const StartAddCard::Move& move);
  // The chat's agent became ready or not: the publish forms' Suggest with
  // AI shown or hidden (mitcad#2609).
  void aiStateChanged();
  // A publish form is open: the add card's publish form while the page
  // shows it, else a cloud project's Publish… (mitcad#2609).
  bool publishFormOpen() const;
  // live MCP's cloud_publish_suggest: that form filled with the fields
  // given; its answer, or the refusal in `error` (nothing changed).
  QJsonObject fillPublishSuggestion(const QJsonObject& arguments, QString* error);
  // The Community row chosen with its gallery (mitcad#2978): the cloud
  // card's Browse Community, Open Project…'s Browse Community… (`from`, for
  // the log: "the cloud card", "Open Project"). False while the row is not
  // there (MitCad Cloud off, no cloud).
  bool browseCommunity(const QString& from);
  // Whether browseCommunity, showAddCard, and showPublishCard and
  // showMoveCard have what they show; nothing on the page changes
  // (mitcad#6417: known before an open drawing is left for the page).
  bool communityAvailable() const;
  bool addCardAvailable(const QString& groupKey) const;
  bool cardFormAvailable() const;
  // The page's centre (mitcad#2346): the tutorials to choose from
  // (Help › Tutorials…, the Resources' Tutorials) or the designs' browser.
  // The choice stays while the window lives: the page shows it again when
  // it shows again.
  void showTutorials();
  void showDesigns();
  bool tutorialsShown() const { return m_tutorialsShown; }
  // A project's designs (Open Project…, mitcad#5750): the row of the
  // project at `root` and its folder `folder` (relative, "" its top), the
  // designs' browser in place of the tutorials; the projects read again,
  // that project first when it is not listed yet. Nothing is opened.
  void showProject(const QString& root, const QString& folder);
  // The project with versions in a repository of its own (Local or Git)
  // and its folder (relative) the designs' browser shows now; ("", "")
  // while the page is hidden or shows something else (Recent, a search,
  // an add card, the community, the tutorials) or the project is not read.
  std::pair<QString, QString> shownProjectPlace() const;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void paintEvent(QPaintEvent* event) override;
  void changeEvent(QEvent* event) override;
  void dragEnterEvent(QDragEnterEvent* event) override;
  void dragMoveEvent(QDragMoveEvent* event) override;
  void dragLeaveEvent(QDragLeaveEvent* event) override;
  void dropEvent(QDropEvent* event) override;
  // The page takes every click, menu request and wheel turn its controls
  // leave (mitcad#2991, GitHub mitcad/Mitcad#994): none reaches the 3D view
  // behind it, so a right click on a design's card shows the card's menu
  // alone and one on the page's background no menu; the view's own menu,
  // picks and zoom stay for when a design is shown.
  void mousePressEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  void mouseDoubleClickEvent(QMouseEvent* event) override;
  void contextMenuEvent(QContextMenuEvent* event) override;
  void wheelEvent(QWheelEvent* event) override;

private:
  // Its place: the whole view, its rounded backdrop and its content below
  // the floating rows and the workspace tabs, its footer above the message
  // band.
  void place();
  // place() once the event loop is back (the tabs or the band moved).
  void placeSoon();
  // The "Start page geometry" line (mitcad#2975): where the page is in the
  // window, over which view, at which scale; logged when it shows and when
  // it follows the view to a new size.
  void logGeometry() const;
  // The right side for the row shown, or the search's results; while a
  // card or a button of it is held down, once it is let go (HeldRows,
  // mitcad#7274).
  void rebuildList();
  // Whether a card (its star, its Remove), a folder's button, a part of the
  // breadcrumb or a found project or folder is pressed now.
  bool listHeld() const;
  // The row shown (a click on it, a crumb, a folder); remembered for the
  // next start. A row chosen ends the search.
  void selectRow(const start::Row& row);
  void setCompact(bool compact);
  // A project's view, Tree or Cards (mitcad#2093); remembered.
  void setView(start::View view);
  // The two views' buttons with their names while they, the whole path and
  // New Folder fit the row, else as icons alone (mitcad#7844).
  void fitPlaceRow();
  // The tree of a project's folders (built again only when the project or
  // its folders changed), its folder shown selected. The folder is unfolded
  // and scrolled to only when it is another place than before.
  void rebuildTree(const ProjectRow& project);
  void togglePin(const start::Card& card);
  void removeDesign(const start::Card& card);
  // The menus' data by value (mitcad#7207): the cards are made again and
  // the row shown can change while a menu is open.
  void showCardMenu(start::Card card, const QPoint& global);
  // A Local or git project's design renamed (its name asked, again with
  // the refusal while the name is refused) or deleted (mitcad#5673): its pin
  // follows it or goes, and the cards and projects are read again.
  void renameProjectDesign(const start::Card& card);
  void deleteProjectDesign(const start::Card& card);
  // Move to Project… (mitcad#6695): its pin follows it.
  void moveProjectDesign(const start::Card& card);
  // A project design's or other file's card, or a folder's row of the tree
  // (mitcad#7844), dragged onto a folder of its project (mitcad#7379): a row
  // of the tree, a folder button or a part of the breadcrumb. cardDragEvent
  // takes a card's or the tree's events (true: the drag's, not theirs);
  // draggedFrom is what a press there may drag; dropFolderAt is the folder
  // at a place of the screen; setDragOver highlights the folder that would
  // take what is dragged and sets the cursor; endCardDrag ends the drag
  // without a drop. During a drag the page is not made again (rebuildList),
  // so that its folders stay under the pointer; the drop goes by the
  // projects as read last.
  bool cardDragEvent(QWidget* source, QEvent* event);
  std::optional<start::Card> draggedFrom(const QWidget* source, const QPoint& at) const;
  std::optional<QString> dropFolderAt(const QPoint& global) const;
  void setDragOver(const std::optional<QString>& folder);
  void markDropFolder(const QString& folder, bool on);
  void endCardDrag(const QString& ending);
  void cardDragDone();
  void moveToFolder(const start::Card& card, const QString& folder);
  // The project view's New Folder… (mitcad#5961): offered in a Local or git
  // project (start::foldersEditable) on a tree row, a folder button, the
  // empty place and the place row's button; the name asked (again with the
  // refusal while it is refused), the folder made by the host's newFolder
  // in `parent` ("" the project's top), shown at once (selected in Tree).
  bool newFolderOffered(const QString& root) const;
  void showFolderMenu(QString root, QString folder, const QPoint& global);
  void newProjectFolder(const QString& root, const QString& parent);
  // A folder's Rename… and Delete in the same menu (mitcad#6695): the
  // pins of the designs in it follow it or go, and the page stays at the
  // renamed folder, or goes to the one above a deleted one.
  void renameProjectFolder(const QString& root, const QString& folder);
  void deleteProjectFolder(const QString& root, const QString& folder);
  void folderGone(const QString& root, const QString& folder, const QString& now, bool deleted);
  // Another file of the project (mitcad#7844), shown in Tree after the
  // designs: opened with the system's app, renamed (its whole name asked) and
  // deleted as in the Projects panel, and Add Files… of a tree row's or the
  // empty place's menu (Tree only, where the added files show; the page goes
  // to their folder).
  void openOtherFile(const start::Card& card);
  void showFileMenu(start::Card card, const QPoint& global);
  void renameProjectFile(const start::Card& card);
  void deleteProjectFile(const start::Card& card);
  void addProjectFiles(const QString& root, const QString& folder);
  // What a name dialog is for: New Folder, Rename Folder or Rename File.
  struct FolderNaming {
    QString object; // the dialog's object name
    QString title;
    QString what;   // in the logs: "new folder"
    QString key;    // the place, for the logs
    QString parent; // the folder it is in (relative)
    QString name;   // proposed
    bool file = false; // another file: its extension is left out of the selection
  };
  // The name asked, again with the refusal while `take` refuses it: the
  // path taken, "" when refused otherwise (told by the window), none when
  // cancelled.
  std::optional<QString> askFolderName(const FolderNaming& naming,
                                       const std::function<bool(const QString& path, QString* refused)>& take);
  // A cloud working copy's designs' tags on their cards (mitcad#2387), as
  // the project card read them; Tags… of a design card edits them in place.
  void showDesignTags();
  void editDesignTags(const start::Card& card);
  // The projects read again on a thread (readProjects), and their answer.
  // (mitcad#5750: the shown project alone first when it is not listed,
  // readShownFirst and shownProjectRead, which merges it into the rows;
  // then readAll.) `complete`: a whole read, not earlier reads' rows.
  // `serial`: the read's number, given as it started (mitcad#5824).
  void loadProjects();
  void readShownFirst(const QString& root);
  void shownProjectRead(const QString& root, const QJsonObject& answer, qint64 ms, quint64 serial);
  void readAll();
  void projectsRead(const QJsonObject& answer, bool complete, quint64 serial = 0);
  // The left column's highlight (the groups' row shown).
  void markRows();
  // The project groups (mitcad#2336, StartGroups.hpp) and the right
  // column's parts for them: the add card, a cloud project not on this
  // computer, the notice of the last change (with Undo), the search's
  // projects and folders. Each show* is rebuildList's part (true: shown).
  void buildGroups(QVBoxLayout* rows, QVBoxLayout* right);
  void watchSpaces();
  bool showAdding();
  // The open add card in sight (mitcad#3060), once the layout is done:
  // the page scrolls just far enough to show its title and its buttons,
  // the buttons first where the page is lower than the card. When the
  // card opens and when its buttons move (a row shown above them).
  void revealAddCardSoon();
  void revealAddCard();
  bool showCloudProject();
  void showFound(const QString& search);
  void chooseCloud(const QString& id);
  void openAddCard(const spaces::Group& group, const QString& parentId);
  void closeAddCard();
  void showNotice(const QString& text, bool undo, bool error);
  void viewOnWeb(const QString& id);
  void downloadCopy(const QString& id);
  // The cards of `cards` in the grid (the empty text when there are none).
  void showCards(const QVector<start::Card>& cards);
  // The list's scroll place through a rebuild of its cards (a pin, the
  // projects read again): kept while the same row, folder, search and view
  // show, else back at the top (mitcad#6967).
  void keepListPlace();
  // The list scrolled to `widget`, a card or a button in it with the keyboard.
  void revealInList(QWidget* widget);
  // The breadcrumb and the folder buttons of a project's place (none
  // otherwise).
  void rebuildPlace(const ProjectRow* project, const QVector<BrowserEntry>& folders);
  // The cards' and the folders' columns for the right side's width.
  void layoutGrids();
  // The previews of the cards shown, looked for on this computer.
  void findPreviews();
  // The droppable files of a drag.
  QStringList droppedPaths(const QMimeData* mime) const;
  void setDropActive(bool active);
  void choose(const QString& what, const std::function<void()>& run);
  // The MitCad Cloud card under Resources (mitcad#2322), its contents for
  // the cloud's state and account, and its rows shown only where the right
  // column fits the page's height with them (once the layout is done).
  void buildCloudCard(QVBoxLayout* side);
  void fillCloud();
  // The right column fitted to the page's height (mitcad#5502): the cloud
  // card's rows left out first, then the Resources' lines.
  void fitSide();
  void fitSideSoon();
  // "Start page vertical scroll: none" or "…: <n> px", as it changes, and the
  // designs' list's own "Start page list scroll: …".
  void logScroll();
  // The Community row and its view (mitcad#2335): built into the left
  // column (before Add project) and the right one; the row shown only
  // while MitCad Cloud is on; showCommunity() is rebuildList's part for it
  // (true: the community is shown).
  void buildCommunity(QVBoxLayout* rows, QVBoxLayout* right);
  void fillCommunity();
  bool showCommunity();

  OcctViewer* m_viewer;
  Host m_host;
  HeldRows m_held; // rebuildList waits while a card or a button is held down
  QVBoxLayout* m_column = nullptr;   // the page's margins follow the view's insets
  QScrollArea* m_scroll = nullptr;
  QAbstractButton* m_newDesign = nullptr;
  QAbstractButton* m_whatsNew = nullptr;
  QAbstractButton* m_recentRow = nullptr;
  QAbstractButton* m_pinnedRow = nullptr;
  // The project groups (mitcad#2336) and their right-column parts.
  StartGroups* m_groups = nullptr;
  QPointer<CloudSpaces> m_watchedSpaces;
  StartAddCard* m_addCard = nullptr;
  bool m_adding = false;          // the add card shows
  // A publish or move form asked for before the cloud groups were read
  // (showPublishCard, showMoveCard): its group, how it is shown on the card
  // and the words when it cannot be.
  QString m_pendingGroup;
  std::function<void(const spaces::Group& group)> m_pendingForm;
  QString m_pendingFailure;
  // A form for the card once its group is read (showPendingForm).
  bool showCardForm(const QString& groupKey, const QString& what, std::function<void(const spaces::Group&)> form,
                    const QString& failure);
  // Shows the pending form once its group is read (true: shown or given
  // up).
  bool showPendingForm();
  QWidget* m_notice = nullptr;    // the last change's notice at the top
  QLabel* m_noticeText = nullptr;
  QAbstractButton* m_noticeUndo = nullptr;
  QAbstractButton* m_noticeClose = nullptr;
  QString m_loggedNotice;
  QWidget* m_cloudOnly = nullptr; // a cloud project not on this computer
  class StartProjectCard* m_projectCard = nullptr; // a cloud project's card (mitcad#2363)
  QLabel* m_cloudOnlyText = nullptr;
  QAbstractButton* m_cloudOnlyOpen = nullptr;
  QWidget* m_found = nullptr;     // the search's projects and folders
  QList<QPair<QPointer<QAbstractButton>, QString>> m_foundButtons; // with their logs' names
  QString m_loggedFound;
  QToolButton* m_cardsView = nullptr;
  QToolButton* m_listView = nullptr;
  QLineEdit* m_search = nullptr;
  QWidget* m_right = nullptr;        // the right side
  QLabel* m_title = nullptr;         // Recent designs, Pinned designs, Search results
  QWidget* m_crumbs = nullptr;
  QHBoxLayout* m_crumbLayout = nullptr;
  QList<QPointer<QWidget>> m_crumbWidgets;
  QList<QPair<QPointer<QAbstractButton>, QString>> m_crumbButtons; // with their place keys
  QWidget* m_placeRow = nullptr;     // the breadcrumb and the Tree / Cards toggle
  QToolButton* m_treeView = nullptr;
  QToolButton* m_folderView = nullptr;
  QToolButton* m_placeNewFolder = nullptr; // New Folder in the place row (mitcad#5961)
  QTreeWidget* m_tree = nullptr;     // a project's folders in Tree
  QWidget* m_listSide = nullptr;     // the folder buttons and the cards beside the tree
  QScrollArea* m_listScroll = nullptr; // m_listSide's own scroll area (mitcad#6967)
  QWidget* m_placeSplit = nullptr;   // the tree and m_listScroll; shown only while one of them is
  QString m_treeShape;               // what the tree was built of (rebuildTree)
  QString m_treeRoot;                // the project whose folders it has
  std::optional<QString> m_treePlace; // the folder it was last unfolded and scrolled to (rebuildTree)
  bool m_treeBuilding = false;
  QWidget* m_folders = nullptr;
  QGridLayout* m_folderGrid = nullptr;
  QList<QPair<QPointer<QAbstractButton>, QString>> m_folderButtons; // with their folder keys
  QWidget* m_cards = nullptr;        // the cards' or the rows' container
  QGridLayout* m_cardGrid = nullptr;
  QLabel* m_empty = nullptr;         // no designs, or none match
  QWidget* m_dropArea = nullptr;
  QWidget* m_resources = nullptr;
  QVector<QAbstractButton*> m_resourceTiles; // its rows (StartTile), for fitSide
  // The MitCad Cloud card (null: no cloud): its "On", its contents while
  // off (the rows among them) and once on.
  QWidget* m_cloudCard = nullptr;
  QWidget* m_cloudState = nullptr;
  QWidget* m_cloudOff = nullptr;
  QWidget* m_cloudRows = nullptr;
  QWidget* m_cloudOn = nullptr;
  QAbstractButton* m_cloudTurnOn = nullptr;
  QLabel* m_cloudTerms = nullptr;
  QLabel* m_cloudAccount = nullptr;
  QAbstractButton* m_cloudSignIn = nullptr;
  QAbstractButton* m_cloudBrowse = nullptr; // Browse Community (mitcad#2978)
  QAbstractButton* m_cloudOpen = nullptr; // My Reports, with its new replies
  QWidget* m_cloudUsage = nullptr;         // the storage's bar and words
  QWidget* m_cloudHeader = nullptr;        // its icon and title: MitCad Cloud on the web
  QLabel* m_cloudUsageText = nullptr;
  StartActivity* m_activity = nullptr;     // the account's activity (mitcad#2347)
  QString m_loggedCloud;
  bool m_sideFitQueued = false;
  QString m_loggedScroll;
  QString m_loggedListScroll;
  QString m_listPlace;            // what the list shows (keepListPlace)
  int m_listKeep = 0;             // the scroll place it gets back once laid out
  bool m_listKeepQueued = false;
  bool m_addRevealQueued = false; // revealAddCardSoon
  // The Community row and view (null: no cloud).
  QAbstractButton* m_communityRow = nullptr;
  StartCommunity* m_community = nullptr;
  QString m_loggedCommunity;
  QList<QPointer<QWidget>> m_cardWidgets;
  start::CardDrag m_cardDrag{m_held};     // mitcad#7379; its end makes the put-off rebuildList
  std::optional<QString> m_dragOver;      // the folder highlighted, relative ("" the top)
  bool m_dragCursor = false;              // the application's cursor is the drag's
  bool m_moving = false;                  // what was dropped is being moved
  int m_cardColumns = 2;
  int m_folderColumns = 4;
  QList<RecentDesign> m_designs; // all, as last read
  start::Row m_row;              // the row shown
  bool m_compact = false;
  start::View m_view = start::View::Tree;
  // The projects as last read (browsableProjects), their keys by root.
  QVector<ProjectRow> m_projects;
  QHash<QString, QString> m_keys;
  bool m_projectsRead = false;
  QPointer<RemoteTask> m_reading;
  bool m_readAgain = false;
  bool m_readForShow = false; // the next read is the page's show's (mitcad#2348)
  // The shown project's read of its own (mitcad#5750), and whether earlier
  // reads' rows were shown. Each read is numbered as it starts
  // (mitcad#5824): the newest whole read applied and the shown project's
  // read applied last (with its project), so that a read that started
  // earlier and ends later does not replace a newer read's rows.
  QPointer<RemoteTask> m_readingFirst;
  quint64 m_readsStarted = 0;
  quint64 m_wholeApplied = 0;
  quint64 m_firstApplied = 0;
  QString m_firstRoot;
  bool m_shownEarlier = false;
  // The moves since the newest whole read applied, each with the number of
  // reads begun before it: those may still have the old paths (entryMoved).
  struct Move {
    quint64 reads = 0;
    QString root;
    QString from;
    QString to;
  };
  QVector<Move> m_moves;
  void applyMoves(QVector<ProjectRow>& projects, quint64 serial) const;
  QString m_loggedList;
  QString m_loggedProjects;
  QString m_loggedPlace;
  QString m_loggedSearch;
  QString m_loggedCards;
  QString m_loggedView;
  QString m_loggedTree;
  bool m_previewsQueued = false;
  QStringList m_loggedPlaces;
  bool m_placesQueued = false;
  bool m_placeQueued = false;
  // The tabs and the band whose shows, hides, moves and resizes place it
  // again (eventFilter).
  QList<QPointer<QWidget>> m_bars;
  // The rounded backdrop's room at the top (below the rows over the view)
  // and at the bottom (the band over it), as place() found them
  // (StartBackdrop.hpp, mitcad#1439).
  int m_backdropTop = 0;
  int m_backdropBelow = 0;
  // The centre's two panels (mitcad#2346): the designs' browser and the
  // tutorials (made on first use), one of them shown.
  QHBoxLayout* m_middle = nullptr;
  QWidget* m_designsPanel = nullptr;
  QWidget* m_tutorialsPanel = nullptr;
  bool m_tutorialsShown = false;
};

} // namespace mitcad
