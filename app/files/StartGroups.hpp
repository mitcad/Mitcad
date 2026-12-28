// SPDX-License-Identifier: MIT
#pragma once

// The Start page's projects grouped by where they live (mitcad#2336,
// app/COMMANDS.md "The Start tab", cloud/SpaceData.hpp): the left column's
// part under Recent and Pinned. Each group has a header (folded and
// unfolded with a click, its state remembered in the local settings
// start/foldedGroups; the usage on the header of the group that holds the
// account's quota, in the warning color near the limit; the number of its
// rows while folded), its rows and its own add row:
//
//   Projects            the project folders on this computer, one icon each
//                       (folder: only here, git-remote: versions also in a
//                       git remote), their sync marks as the Projects panel's
//                       (↑2 ↓1); Add Project…
//   My public projects  the personal space's top level: folders (folded)
//                       and projects (cloud-synced and the like with a
//                       working copy here, cloud without one); a folder
//                       opens in place as a tree (start/openFolders), its
//                       contents fetched when it first opens, with its own
//                       add row inside; New Public Project…
//   My private projects with Pro; New Private Project…
//   <organization>      each organization's space; New Project…
//
// The cloud's groups have a section heading of their own, MitCad Cloud
// (mitcad#2978), above the first of them; the Start page's Community row
// follows them as the section's last row (setCloudHeading: while the row is
// shown the heading is there even without a cloud group, the app's own
// identity's case).
//
// A cloud project's and folder's menu: Open, Rename…, Move to Folder…, New
// Folder, Make Private… or Make Public… (Pro), Rights…, View on the Web,
// Download a Copy…, Remove from This Computer (the working copy only),
// Delete from MitCad Cloud…; a group header's: New Folder; a local
// project's: Open, Rename… (the name shown on this computer, Project Settings'
// Display name; mitcad#6695), Move Project to MitCad Cloud…, Remove from
// List. Rename… and New Folder edit the name in place (a name already there is asked again in
// place, with the reason under it). Within a cloud group a project or
// folder dragged onto a folder or the group's header moves there; Ctrl or
// Shift choose several, which move together. Between groups only the menu
// moves (Make Public…, Make Private…).
//
// Logs for UI tests (window coordinates; only what changed): "Start page
// group public at x,y" (a header), "Start page cloud heading at x,y" (the
// MitCad Cloud section's heading), "Start page project Shop at x,y" (a
// local project), "Start page cloud folder Workshop at x,y", "Start page
// cloud project Workshop/Roof trusses at x,y", "Start page add public at
// x,y" ("Start page add public/Workshop at x,y" inside a folder), "Start
// page name field at x,y" (the name edited in place); "Start page groups:
// Projects | My public projects (1.2 of 5 GB)", "Start page group public:
// Archive/ | Workshop/ (open) | Workshop/Roof trusses | Terrace (here)",
// "Start page group folded: public" ("unfolded"), "Start page cloud folder
// opened: Workshop" ("closed"), "Start page selected: Lamp shade |
// Terrace", "Start page dropped: Lamp shade on Garden", "Start page name
// field: New folder" (shown), "Start page name refused: <words>",
// "Start page project marks Team: cloud, behind 1; tooltip: <the marks in
// full>" (a git project's, mitcad#2348),
// "Context menu: Open | Rename… | …", "Context menu tooltip: Remove from
// List: <its words>" (a local project's Rename… too, and Move Project to
// MitCad Cloud… while it is off), "Start page project renamed: <the name
// shown>".

#include <functional>

#include <QHash>
#include <QList>
#include <QPoint>
#include <QPointer>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QWidget>

#include "../cloud/SpaceData.hpp"
#include "../framework/HeldRows.hpp"
#include "../projects/ProjectRowText.hpp"
#include "../projects/ProjectsTree.hpp"

class QAbstractButton;
class QLabel;
class QLineEdit;
class QVBoxLayout;

namespace mitcad {

class CloudSpaces;

namespace start {
// The settings keys of the folded groups and the open cloud folders.
QString foldedKey(); // "start/foldedGroups"
QString openKey();   // "start/openFolders"
} // namespace start

class StartGroups : public QWidget {
  Q_OBJECT

public:
  // The question before a MitCad Cloud project is deleted: it names the
  // project, says what happens and, with `workingCopy` (its folder here, ""
  // none), that the folder stays. True on Delete. The Start page's and the
  // Projects panel's (mitcad#2468).
  static bool confirmProjectDelete(QWidget* parent, const QString& name, const QString& workingCopy);
  struct Host {
    // The window's cloud spaces (null, or answering null: no cloud groups).
    std::function<CloudSpaces*()> spaces;
    // A project's marks as the Projects panel shows them.
    std::function<RowMarks(const ProjectRow& row)> marks;
    // A project on this computer chosen (a local one or a working copy).
    std::function<void(const QString& root)> chooseProject;
    // A cloud project that has no working copy here chosen.
    std::function<void(const QString& id)> chooseCloud;
    // An add row: its group and the folder it adds into ("" the top).
    std::function<void(const spaces::Group& group, const QString& parentId)> add;
    // A local project's Move Project to MitCad Cloud… and Remove from List.
    std::function<void(const QString& root)> moveToCloud;
    std::function<void(const QString& root)> removeFromList;
    // A local project's Rename… (mitcad#6695): its display name ("" the
    // default); false with the refusal in words in `problem`.
    std::function<bool(const QString& root, const QString& name, QString* problem)> renameProject;
    // A git project's Sync Now: its marks (↓2 ↑1) clicked or its menu.
    std::function<void(const QString& root)> sync;
    // A working copy removed from this computer (asked first there).
    std::function<void(const QString& root, const QString& name)> removeWorkingCopy;
    // Rights…, View on the Web and Download a Copy… of a cloud entry.
    std::function<void(const QString& id)> rights;
    std::function<void(const QString& id)> viewOnWeb;
    std::function<void(const QString& id)> downloadCopy;
    // A notice for the right column's top (a failure, a change with Undo).
    std::function<void(const QString& text, bool undo, bool error)> notice;
    // The rows moved (the page logs its places again).
    std::function<void()> placesChanged;
    // A row's context menu is about to open, its kind in fixed words
    // (StartPage::Host::menuShown).
    std::function<void(const QString& kind)> menuShown;
  };

  explicit StartGroups(Host host, QWidget* parent = nullptr);

  // The projects on this computer as last read (browsableProjects), and
  // whether they were read yet.
  void setProjects(const QVector<ProjectRow>& projects, bool read);
  // The row shown on the right (highlighted): a project's folder, or a
  // cloud project's id.
  void setShown(const QString& root, const QString& cloudId);
  // The rows again from the projects and the cloud's spaces; while a row is
  // held down or dragged, once it is let go (HeldRows).
  void rebuild();
  // The working copy here of a cloud project (null: none).
  const ProjectRow* workingCopy(const QString& projectId) const;
  // Whether a project on this computer is shown in a cloud group (its
  // working copy's space is a group's).
  bool inCloudGroup(const ProjectRow& row) const;
  // A cloud folder opened in place (the search's result chosen).
  void openFolder(const QString& id);
  // The MitCad Cloud section heading also without a cloud group: the Start
  // page's Community row is its last row (mitcad#2978).
  void setCloudHeading(bool shown);
  // Each control's place for the logs.
  void addPlaces(QStringList* lines) const;
  // The cloud groups' logs said again (each show of the page).
  void forgetLogged();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // What a row is.
  struct RowInfo {
    enum class Kind { Header, Local, Folder, Project, Add };
    Kind kind = Kind::Local;
    QString group;  // its group's key
    QString id;     // a cloud folder's or project's id
    QString root;   // a project's folder on this computer
    QString parent; // an add row's folder (the group's root at its top)
    QString path;   // the logs' name ("Workshop/Roof trusses")
    QString name;
    int depth = 0;
  };

  void clearRows();
  // Whether a row is pressed or dragged now.
  bool rowHeld() const;
  // The rows of a cloud group's folder, at `depth`.
  void addCloudRows(const spaces::Group& group, const QString& parentId, int depth, const QString& path,
                    QStringList* logged);
  QAbstractButton* addRow(const RowInfo& info);
  void addNote(const QString& text, int depth, bool problem = false);
  // The MitCad Cloud section's heading (mitcad#2978).
  void addCloudHeading();
  // `icon`: a local project's; else the cloud entry's.
  void addNameField(const spaces::Group& group, const QString& parentId, int depth, const QString& id,
                    const QString& name, const QString& icon = QString());
  void rowClicked(QAbstractButton* row);
  void rowMenu(QAbstractButton* row, const QPoint& global);
  void headerMenu(const spaces::Group& group, const QPoint& global);
  void toggleFolded(const QString& key);
  void toggleOpen(const QString& id);
  // Rename… and New Folder in place; the name typed sent, or asked again.
  void startRename(const QString& id);
  // A local project's name in place (mitcad#6695), and the name typed kept.
  void startProjectRename(const QString& root);
  void commitProjectName(const QString& name);
  // A project's tags edited in place, as Rename (mitcad#2355).
  void startTags(const QString& id);
  void startNewFolder(const spaces::Group& group, const QString& parentId);
  void commitName();
  void cancelName();
  void moveToFolder(const QStringList& ids);
  void deleteEntry(const QString& id);
  void makePrivate(const QString& id, bool makePrivate);
  // Drag and drop within a cloud group (plain mouse events, as the rows
  // get them).
  void dragMoved(QAbstractButton* source, const QPoint& global);
  void dragEnded(QAbstractButton* source, const QPoint& global);
  QAbstractButton* rowAt(const QPoint& global) const;
  void setDropTarget(QAbstractButton* row);
  const spaces::Group* groupOf(const QString& key) const;
  CloudSpaces* spaces() const;
  void saveState() const;
  void logged(const QString& line, QString* last);

  Host m_host;
  QVBoxLayout* m_layout = nullptr;
  QList<QPointer<QWidget>> m_rows; // every row and note, in order
  QHash<const QAbstractButton*, RowInfo> m_info;
  QVector<ProjectRow> m_projects;
  bool m_projectsRead = false;
  QVector<spaces::Group> m_groups;
  QSet<QString> m_folded;
  QSet<QString> m_open;
  bool m_cloudHeading = false; // the Community row is shown below
  QPointer<QLabel> m_heading;
  QString m_shownRoot;
  QString m_shownCloud;
  QStringList m_selected; // cloud ids chosen with Ctrl or Shift, of one group
  QString m_selectedGroup;
  QString m_anchor;       // Shift's start
  // The name edited in place: the entry renamed ("" a new folder), the
  // folder it goes in, its group, the text, and the refusal under it.
  bool m_editing = false;
  bool m_editTags = false; // the field edits m_editId's tags, not its name
  QString m_editRoot;      // the local project renamed (mitcad#6695), "" a cloud entry
  QString m_editId;
  QString m_editParent;
  QString m_editGroup;
  QString m_editText;
  QString m_editProblem;
  bool m_editBusy = false;
  QPointer<QLineEdit> m_editField;
  // A drag in progress.
  QPointer<QAbstractButton> m_pressed;
  QPoint m_pressAt;
  bool m_dragging = false;
  QPointer<QAbstractButton> m_dropTarget;
  HeldRows m_held;
  QString m_loggedGroups;
  QHash<QString, QString> m_loggedGroup;
};

} // namespace mitcad
