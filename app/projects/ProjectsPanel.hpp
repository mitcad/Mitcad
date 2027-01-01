// SPDX-License-Identifier: MIT
#pragma once

// The Projects panel (mitcad#145, #173): the projects, their folders and
// designs in one tree, project -> folders -> designs. A project row is its
// repository's root; nothing groups the projects, and below a project are
// only the folders and designs it holds:
//
//   github.com/acme/gripper     (cloud) ↑2
//     finger                     v4 (lock)
//   Robot arm
//     parts
//       bracket                  v3*
//     base                       v12
//
// A project row has its name (a display name set in Project Settings, else
// a Cloud project's repository address without the scheme, else the
// folder's name), an icon and a tooltip that tell Local from
// Cloud, and its sync state (as the project indicator shows it); a design
// row has its version, whether it changed since then and its edit lock;
// the open design is bold. A double-click on a Cloud project asks for its
// settings. The rows' keys (the logs, the expanded rows, the selection)
// start with the project's folder's name (its whole path when two listed
// projects have folders of the same name), which a display name does not
// change. The projects are the open ones only (mitcad#2469, OpenProjects):
// those with a design open in any window or tab of this MitCad, in the
// order they were opened; a project leaves when its last open design
// closes. With none open the tree says so in words (how to open one). The
// projects MitCad remembers (ProjectsSettings: the Start page, Open
// Project's picker) and the projects folder's are not listed. Their trees
// come from the core's `project_tree` on a thread of their own
// (ProjectsTree).
//
// The panel only shows and asks: what to open, make, rename, move or
// delete goes to the window through the signals (MainWindow, in
// projects/MainWindowProjectsPanel.cpp), which runs the core's commands
// and calls refresh(). New Design, New Folder and Rename are named in place;
// a drag moves designs and folders within their project, and a design also
// to another project, after a question (mitcad#6695).
//
// Other files (mitcad#2204): a project's pictures, PDFs, spreadsheets and
// archives are rows of their own after the designs of their folder, with
// the system's icon for their type, their size in the tooltip and the
// marks "new" and "*" as a design's; Open (a double-click, Return) hands
// one to the system's app, Rename, Delete and a drag work on them as on
// designs, Record Changes records what their own app changed, and Add
// Files… (or files dropped from the file manager onto a project or folder
// row) copies files in, each one version. The AppKit
// frontend presents the same rows natively (mitcad#816): its outline's
// keys, its own name editor and its drags come back through treeKey,
// setNativeEditor and dropRow to the same actions.
//
// The names get the width (mitcad#529): the state column holds compact
// marks (ProjectRowText.hpp: "v2*", a lock, a cloud with a check) with the
// full text in the tooltip, a name that does not fit is elided in the
// middle (its start and end kept; the tooltip has the full name and path),
// and the panel's width follows a drag of its edge: the card's grip in the
// Floating layout (GlassCard::setWidthAdjustable), the dock's edge in the
// Docked one (dockWidthChosen); the window remembers it.
//
// Folders are open by default; one closed by hand stays closed after a read
// and a restart (mitcad#2619, ProjectFolds). Collapse All on a project's
// row opens it and folds every folder below it, on a folder's row folds
// that folder and every folder below it; nothing else changes.
//
// Show Previews (mitcad#7411) in the Projects menu, off by default and kept
// on this computer: each design row shows the design's saved preview in a
// slot of its icon's place, the preset's icon centered in the same slot
// without one (DesignPreviews.hpp), so that the design rows keep one height.

#include <functional>
#include <optional>

#include <QHash>
#include <QList>
#include <QJsonObject>
#include <QPointer>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QWidget>

#include "../files/ProjectIndicator.hpp"
#include "ProjectFolds.hpp"
#include "ProjectsTree.hpp"

class QAction;
class QModelIndex;
class QTimer;
class QToolBar;
class QTreeWidgetItem;

namespace mitcad {

class DesignPreviews;
class ProjectsTreeWidget;
class RemoteTask;

class ProjectsPanel : public QWidget {
  Q_OBJECT

public:
  // What the panel asks the window.
  struct Host {
    // The edit locks' session of this run (whose locks are this session's).
    std::function<QString()> session;
    // The open design's file (absolute; empty when untitled).
    std::function<QString()> openDesign;
    // The current project's folder ("" none), and its remote's state as the
    // project indicator has it.
    std::function<QString()> currentRoot;
    std::function<ProjectIndicator::Remote()> currentRemote;
    // The open projects' folders, in the order they were opened
    // (mitcad#2469, OpenProjects::roots): what the panel lists.
    std::function<QStringList()> openProjects;
    // Where a name is typed is in sight (mitcad#1268): true before New
    // Design, New Folder or Rename opens its editor (the window expands the
    // Projects card, or shows the panel or its dock), false once the naming
    // has ended (the window puts the panel back as it was).
    std::function<void(bool)> showForNaming;
    // A design row dragged out of the panel onto the 3D view (mitcad#2428):
    // whether the view takes a design at the global point (the open
    // design's view is there, not a panel or card over it), and the drop
    // there, which inserts the design (absolute path) as a component; with
    // several designs selected and one of them dragged (mitcad#5418), all of
    // them, the dragged one first.
    std::function<bool(const QPoint&)> viewTakesDesign;
    std::function<void(const QStringList&, const QPoint&)> designDroppedOnView;
    // The preset of a design New Design (the toolbar's, a context menu's)
    // makes (mitcad#3547): the remembered one or the question's answer;
    // none when the question is canceled (nothing is named then). Hybrid
    // without it.
    // The project the design is made in (mitcad#4973: its design policy).
    std::function<std::optional<QString>(const QString& root)> chooseDesignPreset;
  };

  // The kinds of rows. Message: the refusal of a name typed, below the row
  // whose editor is open again (mitcad#1268). File: another file of the
  // project (mitcad#2204).
  enum class RowType { Project = 1, Folder, Design, NewItem, Message, File };

  // The narrowest the Floating card can be dragged to (mitcad#529).
  static constexpr int kMinimumCardWidth = 180;

  explicit ProjectsPanel(Host host, QWidget* parent = nullptr);
  ~ProjectsPanel() override;

  // Reads the projects again (on a thread; requests while one runs make one
  // more read). Only while the panel is shown; showing it reads them.
  void refresh();
  // What a rename or move did (paths relative to the project at `root`), as
  // the window learnt it from the command's answer: the rows have the new
  // paths at once and keep their places until the next read, so that a click
  // made during the command opens what it was aimed at (mitcad#8188).
  void entryMoved(const QString& root, const QString& from, const QString& to);
  // A toolkit-independent presenter may be visible in an AppKit host while
  // its QWidget remains hidden. It still needs project refreshes.
  void setNativePresented(bool shown);
  // A save wrote a design's preview (absolute path, mitcad#7411): its row
  // shows it, while Show Previews is on.
  void previewSaved(const QString& path);
  // The open design or the current project's remote changed: the marks
  // (bold, sync state) again, nothing read.
  void updateMarks();
  // Expands and selects a project (once it is read).
  void reveal(const QString& root);
  // Expands to and selects a design (`path` relative to the project at
  // `root`) once it is listed: a design moved or saved into a project from
  // outside the panel (mitcad#174).
  void revealDesign(const QString& root, const QString& path);
  // Names a new design or folder in place, in `folder` (relative, "" the
  // project's top) of the project at `root`; once named, newDesignRequested
  // or newFolderRequested. The name proposed (Design1, Folder1, ...) is
  // free among the folder's rows and on disk, picked once a read under way
  // has finished (mitcad#1268); the panel is shown for it (Host::
  // showForNaming). Without a `preset` (the panel's own New Design) the
  // preset is Host::chooseDesignPreset's first (mitcad#3547); canceled,
  // nothing is named.
  void startNewDesign(const QString& root, const QString& folder, const QString& preset = QString());
  void startNewFolder(const QString& root, const QString& folder);
  // Closes an open name editor without taking the name (Esc); false when
  // none is open.
  bool cancelEditing();
  // The window's command refused the name the panel's last request gave
  // (it is there already, or not a valid name; mitcad#1268): the editor
  // opens again on its row with the name selected and `message` shown
  // below the row, so that another name can be typed. `path` is the
  // request's (relative), `from` a rename's old path ("" a new design or
  // folder). False when the request was not the panel's last one (the
  // window tells the refusal itself then).
  bool nameRefused(const QString& root, const QString& path, const QString& from, const QString& message);

  // An AppKit presentation of the panel (mitcad#816) gives its rows the
  // same keys, names and drags as the tree, through these. The tree's own
  // keys on the current row: Return opens (a folder or project folds,
  // several selected designs all open), F2
  // renames, Delete deletes (on macOS also Backspace); true when the key
  // is the tree's.
  bool treeKey(int key);
  // Its own name editor, shown in its row in place of the hidden tree's:
  // `openRow` starts it on the row of `index` with `text` (false: it could
  // not, the naming is cancelled), `closeRow` ends it without a result.
  void setNativeEditor(std::function<bool(const QModelIndex&, const QString&)> openRow,
                       std::function<void()> closeRow);
  // That editor ended: `text` taken (Return, Tab, the editor left) or not
  // (Esc), as the tree's editor's end.
  void finishNativeEditing(const QString& text, bool accepted);
  // Its row drags, with the tree's rules: a design or a folder moves onto a
  // folder, a project or a design (its folder) of the same project, a
  // design also of another one (mitcad#6695).
  // dropRow takes the drop as a release does, a refused one with its
  // feedback (`over` invalid: outside the rows); while `dragged` is
  // dragged, the rows read wait as for the tree's own drag.
  bool canDragRow(const QModelIndex& index) const;
  bool canDropRow(const QModelIndex& dragged, const QModelIndex& over) const;
  void dropRow(const QModelIndex& dragged, const QModelIndex& over);
  void setNativeDragging(const QModelIndex& dragged, bool dragging);

  // The selected row's project ("" none) and folder in it (relative: a
  // folder's own path, a design's folder, "" for the project's top).
  QString selectedRoot() const;
  QString selectedFolder() const;
  // A project as last read; null when it is not listed.
  const ProjectRow* project(const QString& root) const;
  // A project's sync state as its row shows it ("Cloud · ✓"; "" not listed).
  QString stateText(const QString& root) const;

  // The height of the toolbar and the rows in sight (the floating card is
  // as high as they, up to a share of the view).
  int contentHeight() const;
  QSize sizeHint() const override;
  // Logs where the rows and the toolbar's buttons are, for UI tests (when
  // it changed); the dock or card the panel is in moving logs them again.
  // With them (mitcad#529): "Projects width <w>", "Projects edge at x,y"
  // (the card's grip, the dock's edge), and per row, when it changed,
  // "Projects text <key>: "<the name as shown>" <marks>; tooltip: <the
  // tooltip's lines joined by " / ">"; with Show Previews (mitcad#7411) a
  // design's marks end in ", preview" or ", no preview".
  void logLayout();
  // The dock or card the panel is in.
  void watchContainer(QWidget* container);

signals:
  // Designs to open (absolute): one, or all the selected ones with the
  // current row's last, which ends up in front (mitcad#8212).
  void openRequested(const QStringList& paths);
  // `path` relative to the project at `root`.
  void newDesignRequested(const QString& root, const QString& path, const QString& preset);
  void newFolderRequested(const QString& root, const QString& path);
  // A rename (in place) or a drag: a design or a folder moves.
  void moveRequested(const QString& root, const QString& from, const QString& to, bool folder);
  void deleteRequested(const QString& root, const QString& path, bool folder);
  // Duplicate Design… of a design row (mitcad#6254): the window asks the
  // copy's place and name and writes it.
  void duplicateRequested(const QString& root, const QString& path);
  // Move to Project… of a design row, or a design dragged onto another
  // project (mitcad#6695): the window moves it into `toFolder` (relative)
  // of the project at `toRoot`, or asks where (`toRoot` "").
  void moveToProjectRequested(const QString& root, const QString& path, const QString& toRoot,
                              const QString& toFolder);
  void versionHistoryRequested(const QString& root, const QString& path);
  void showInFolderRequested(const QString& folder);
  void projectSettingsRequested(const QString& root);
  void syncRequested(const QString& root);
  // Open Project of a project without versions: the window browses it as
  // Open Project… does (mitcad#5824).
  void openProjectRequested(const QString& root);
  // A command of the window's (file.new_project, file.open_remote).
  void commandRequested(const QString& id);
  // Add Existing Project Folder… (the Projects menu): the window asks for
  // the folder and opens its project.
  void addFolderRequested();
  // Remove Project... (mitcad#1562): the window confirms and removes it.
  void removeProjectRequested(const QString& root);
  // Delete from MitCad Cloud… of a MitCad Cloud working copy (mitcad#2468):
  // the window asks and deletes the project there.
  void deleteFromCloudRequested(const QString& root, const QString& projectId, const QString& name);
  // Publish Design to MitCad Cloud… of a design row (mitcad#2470), `path`
  // absolute: the window publishes a copy of it as a project of its own.
  void publishDesignRequested(const QString& path);
  // Other files (mitcad#2204): one opened with the system's app (`path`
  // absolute); files copied into `folder` (relative, "" the project's top)
  // of the project at `root`, `files` absolute (empty: the window asks
  // which); the changes of the files at `path` (a file or a folder,
  // relative; "" the whole project) recorded.
  void openFileRequested(const QString& path);
  void addFilesRequested(const QString& root, const QString& folder, const QStringList& files);
  void recordRequested(const QString& root, const QString& path);
  // A message for the status bar (a name refused).
  void statusMessage(const QString& message, bool error);
  // The hint of a design's drag over the 3D view, how many designs its
  // drop inserts (mitcad#6692); empty when the drag leaves the view or
  // ends.
  void dropHintChanged(const QString& hint);
  void contentHeightChanged();
  // The Docked panel's dock was resized by a drag of its edge (the left
  // button held), and the drag rests: its width (mitcad#529).
  void dockWidthChosen(int width);

protected:
  void showEvent(QShowEvent* event) override;
  // A name editor that goes out of sight (the card collapsed, the dock
  // hidden) is cancelled: what nobody sees is never taken (mitcad#1268).
  void hideEvent(QHideEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  bool m_nativePresented = false;
  friend class ProjectsTreeWidget;

  // A name being typed in place.
  struct Editing {
    RowType kind = RowType::NewItem; // NewItem: a new design or folder; else a rename
    bool folder = false;             // a folder (new or renamed)
    bool file = false;               // another file renamed (its whole name, mitcad#2204)
    QString root;
    QString parent; // the folder it is in (relative)
    QString from;   // a rename: the path it had
    QTreeWidgetItem* item = nullptr;
    QString preset;
  };
  struct Pending {
    bool folder = false;
    QString root;
    QString parent;
    QString preset;
  };

  void startRead();
  void readFinished(RemoteTask* task);
  void rebuild();
  // A project's row at the top of the tree, with its folders and designs.
  QTreeWidgetItem* addProjectRow(const ProjectRow& row, const QString& projectKey);
  // The key of a project's row: its folder's name, the whole path when
  // another listed project's folder has the same name.
  QString projectKeyOf(const ProjectRow& row) const;
  void applyMarks();
  // Show Previews (mitcad#7411). A choice: kept, logged and applied to the
  // rows in place (nothing is read or built again, so the selection, the
  // folds and the place scrolled to stay). applyPreviews waits while a name
  // is typed or a row dragged, as rows read do; showPreview gives one
  // design's row its icon: the slot, or the preset's icon while it is off.
  void setShowPreviews(bool on);
  void applyPreviews();
  void lookForPreviews();
  void previewsFound(const QStringList& designs);
  void showPreview(QTreeWidgetItem* item, const ProjectDesignRow& design);
  // A design row's file (absolute).
  QString designFile(const QTreeWidgetItem* item) const;
  void logTree();
  void scheduleLayoutLog();
  void updateActions();

  // Rows and what they stand for.
  RowType typeOf(const QTreeWidgetItem* item) const;
  QString rootOf(const QTreeWidgetItem* item) const;
  QString pathOf(const QTreeWidgetItem* item) const;
  QString keyOf(const QTreeWidgetItem* item) const;
  QTreeWidgetItem* projectItem(const QString& root) const;
  QTreeWidgetItem* folderItem(const QString& root, const QString& folder) const;
  const ProjectDesignRow* designOf(const QTreeWidgetItem* item) const;
  // Other files (mitcad#2204): a file row's file; whether any other file
  // at or under `path` ("" the whole project) of the project at `root` has
  // changes no version holds (new, changed); the folder files dropped on
  // `over` go in (a project or a folder row; false for another row).
  const ProjectFileRow* fileOf(const QTreeWidgetItem* item) const;
  bool hasFileChanges(const QString& root, const QString& path) const;
  bool fileDropTarget(const QTreeWidgetItem* over, QString* folder) const;
  void filesDropped(QTreeWidgetItem* over, const QStringList& paths);
  // The folder a new design or folder goes in for a row.
  QString folderFor(const QTreeWidgetItem* item) const;
  // The project whose settings the settings button opens for a row: the
  // project of a project, folder or design row; "" none (or not a Local or
  // Cloud project).
  QString settingsRoot(const QTreeWidgetItem* item) const;
  // A double-click on a Cloud project: its settings asked for (true); else
  // false (the row expands).
  bool settingsOnDoubleClick(QTreeWidgetItem* item);

  void startNew(bool folder, const QString& root, const QString& parent, const QString& preset = QString());
  void startRename(QTreeWidgetItem* item);
  // Opens the name editor on the row once the event loop is back, then
  // logs `line` and the editor's state ("Projects panel: name editor on
  // <key>: "<text>", focused, all selected, in sight").
  void openEditor(QTreeWidgetItem* item, const QString& line);
  // The editor closed: the name taken (`accepted`) or not.
  void editingClosed(bool accepted);
  // The tree's editor closed, by any way (Return, Esc, the focus elsewhere,
  // another row made current); `hidden`: it was not in sight then. Handled
  // once the view is done with it.
  void treeEditorClosed(bool accepted, bool hidden);

  // Names typed in place (mitcad#1268): a free name for a new design or
  // folder in `parent` of the project at `root`, among `host`'s rows and
  // the folder's entries on disk.
  QString freeName(bool folder, const QString& root, const QString& parent, const QTreeWidgetItem* host) const;
  // A new design's or folder's row in `host`, named `name`.
  QTreeWidgetItem* addNewRow(QTreeWidgetItem* host, bool folder, const QString& parent, const QString& name);
  // The panel shown for naming (Host::showForNaming), and put back once no
  // name is typed or waits for the rows (after the event loop is back, so
  // that a refusal reopening the editor keeps it shown).
  void revealForNaming();
  void scheduleNamingEnd();
  // A refusal below `item`, or none.
  void showRefusal(QTreeWidgetItem* item, const QString& message);
  void clearRefusal();
  void logEditor(QTreeWidgetItem* item);
  // Rows read while a name was typed or a row dragged: shown now.
  void applyWaitingRows();

  // The actions on the current row.
  void openCurrent();
  // Open of the context menu and Return (mitcad#8212): every selected design
  // when there are several, in the rows' order, the current row's last; else
  // the current row. A double click opens its own row alone.
  void openSelected();
  void renameCurrent();
  void deleteCurrent();
  void contextMenu(const QPoint& at);
  // Collapse All (mitcad#2619) on the row of a project (opened, every
  // folder below it folded) or of a folder (it and every folder below it
  // folded, also those under closed folders); the folds are kept
  // (ProjectFolds), and only the view changes.
  void collapseAll(QTreeWidgetItem* item);
  // A folder opened or closed by hand (or by a reveal): kept for the next
  // read and start.
  void keepFold(const QTreeWidgetItem* folder, bool folded);
  // "Projects folders <project key>: <folder>/ open, <folder>/ folded, ..."
  // per project with folders, when it changed (the rows' state as shown).
  void logFolders();
  // A row dragged onto another: the folder it moves to, or none. A design
  // of a Local or Cloud project also goes into another project that keeps
  // versions (mitcad#6695); files and folders stay in theirs.
  bool dropTarget(const QTreeWidgetItem* dragged, const QTreeWidgetItem* over, QString* folder) const;
  void dropped(QTreeWidgetItem* dragged, QTreeWidgetItem* over);
  // A design row dragged out of the panel (mitcad#2428): whether the 3D
  // view at the global point takes it, and the drop there (Host).
  bool viewTakes(const QTreeWidgetItem* dragged, const QPoint& global) const;
  void droppedOnView(QTreeWidgetItem* dragged, const QPoint& global);
  // The designs a drop of `dragged` on the 3D view inserts (mitcad#5418):
  // it, then the others selected with it in the rows' order; none for a
  // row that is no design. And the hint that says how many while the drag
  // is over the view (mitcad#6692; null: the hint goes). Logged "Projects
  // panel: a drop inserts 2 designs".
  QList<QTreeWidgetItem*> designsOfDrag(QTreeWidgetItem* dragged) const;
  void showDropHint(QTreeWidgetItem* dragged);
  // Several designs selected at once (mitcad#5418): the selected design
  // rows in the rows' order; and the selection kept to designs, or to one
  // row of any other kind (folders, files and projects stay single, as do
  // Rename, Delete, New Design and the move drag onto a folder, which take
  // the current row). Logged: "Projects panel selected <n> designs: <keys>".
  QList<QTreeWidgetItem*> selectedDesigns() const;
  void limitSelection();
  bool m_limitingSelection = false;

  Host m_host;
  ProjectsTreeWidget* m_tree = nullptr;
  QToolBar* m_toolbar = nullptr;
  QAction* m_newDesign = nullptr;
  QAction* m_newFolder = nullptr;
  QAction* m_delete = nullptr;
  QAction* m_history = nullptr;
  QAction* m_sync = nullptr;
  QAction* m_settings = nullptr;
  QAction* m_more = nullptr;
  QAction* m_previewsAction = nullptr;

  QVector<ProjectRow> m_rows;
  QPointer<RemoteTask> m_task;
  bool m_readAgain = false;
  // The moves since the read under way began (entryMoved).
  struct Move {
    QString root;
    QString from;
    QString to;
  };
  QVector<Move> m_moves;
  static bool applyMove(QVector<ProjectRow>& rows, const Move& move);
  bool m_rowsWaiting = false; // read while a name was typed: rebuilt after it
  QVector<ProjectRow> m_waitingRows;
  bool m_building = false;
  QHash<QString, bool> m_expanded; // the project rows', by row key, as the user left them
  // The folders' (mitcad#2619): the folded ones, kept on this computer; a
  // Collapse All under way (its folds kept at once, not one by one).
  ProjectFolds m_folds;
  bool m_folding = false;
  QHash<QString, QString> m_loggedFolders; // "Projects folders" lines by project key
  QSet<QString> m_revealed;        // projects revealed (expanded by default)
  QString m_reveal;                // a project to select once read
  Pending m_pending;               // a new design or folder to name once read
  bool m_hasPending = false;
  Editing m_editing;
  bool m_isEditing = false;
  QHash<QString, QString> m_loggedTrees; // by project key
  QString m_loggedProjects;
  QString m_loggedEmpty; // what the tree says with no project open (mitcad#2469)
  QString m_loggedNames;
  QString m_loggedPresets; // "Projects presets: …" (mitcad#3547)
  QString m_loggedTopRows;
  QString m_loggedLayout;
  QString m_loggedSelection;
  QHash<QString, QString> m_loggedTexts; // "Projects text" lines by row key
  bool m_layoutLogPending = false;
  QPointer<QWidget> m_container; // the dock or card
  QTimer* m_widthTimer = nullptr; // a drag of the dock's edge rests
  // A design to select once it is listed (revealDesign).
  QString m_revealDesignRoot;
  QString m_revealDesignPath;
  void selectRevealedDesign();
  // The AppKit presentation's name editor and drag (mitcad#816).
  std::function<bool(const QModelIndex&, const QString&)> m_openNativeEditor;
  std::function<void()> m_closeNativeEditor;
  bool m_nativeEditing = false;  // its editor is open
  bool m_nativeDragging = false; // it drags a row
  bool m_marksWaiting = false;   // marks changed under its editor
  // Rows read now wait (a name typed, a row dragged).
  bool rowsHeld() const;
  // Names typed in place (mitcad#1268): each editor opened counts, so that
  // an end that comes late is not taken for a later editor's.
  int m_editSerial = 0;
  bool m_namingShown = false;                 // the host showed the panel for it
  QTreeWidgetItem* m_messageItem = nullptr;   // a refusal's row
  struct Request {
    QString root;
    QString path;
    QString from; // a rename's
    bool folder = false;
    bool file = false; // another file's rename (mitcad#2204)
    QString preset;
  };
  Request m_request; // the panel's last name request, until it is answered
  bool m_hasRequest = false;
  // Show Previews (mitcad#7411), its pictures, and whether a change of them
  // waits for a name typed or a row dragged.
  bool m_showPreviews = false;
  bool m_previewsWaiting = false;
  DesignPreviews* m_previews = nullptr;
};

} // namespace mitcad
