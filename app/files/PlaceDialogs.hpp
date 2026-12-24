// SPDX-License-Identifier: MIT
#pragma once

// File › Open… and File › Save As… (mitcad#2628): one dialog each, with
// the places in a list on the left and the chosen place's page beside it.
//
//   Open                                       Save As
//   +----------------+-------------------+     +----------------+--------------+
//   | This computer  | [path] [Browse…]  |     | This computer  | [path]       |
//   | Projects       | Recent:           |     | A project      |   [Browse…]  |
//   | MitCad Cloud   |   bracket.mitcad  |     | MitCad Cloud   |              |
//   | Git address    |                   |     +----------------+--------------+
//   +----------------+-------------------+                       [Save] [Cancel]
//   [ ] Read-only               [Open] [Cancel]
//
// Open's places: This computer (a path typed, a recent file, or Browse…,
// which hands over to the system's file dialog as Open did: designs and
// every file Open imports), Projects (the projects MitCad knows and their
// designs, read on a thread of the caller's; Browse and Search… is the
// project browser of Open from Project, Another Folder… a folder opened as
// a project), MitCad Cloud (only while it is on: what Open from MitCad
// Cloud… shows, chosen next) and Git address (an address pasted; its
// folder asked next, as Open from Git did). Read-only opens a design
// without its edit lock (This computer and a project's design).
//
// Save As's places: This computer (the design's file, typed or chosen in
// the system's dialog with Browse…), A project (the project picker of Save
// to Project, chosen next) and MitCad Cloud (only while it is on: a new
// MitCad Cloud project with the design in it, as publishing an untitled
// design makes one; its name and place chosen next).
//
// The dialogs only choose: the main window does what was chosen
// (MainWindow::openDocument, MainWindow::saveAsPlace). For the UI tests
// (app/COMMANDS.md, "Logs that UI tests read"): "Open dialog places:
// computer, projects, git", "Open dialog place: projects", "Open dialog
// projects: Shop (local): plate.mitcad, parts/gear.mitcad | Garden (git):
// bed.mitcad" ("none"), "Open dialog selected Shop/plate.mitcad" (a
// project: "Shop"), "Open dialog read-only: on", and at the end "Open
// dialog: chose design <path> (read-only)" ("file <path>", "browse",
// "project <root>", "browse projects", "another folder", "MitCad Cloud",
// "git <address>") or "Open dialog: cancelled"; "Save As dialog places:
// computer, projects, cloud", "Save As dialog place: projects", "Save As
// dialog: chose file <path>" ("browse", "project", "MitCad Cloud") or
// "Save As dialog: cancelled". The widgets' object names: openPlaces,
// openPath, openBrowse, openRecent, openProjects, openBrowseProjects,
// openProjectFolder, openGitAddress, openReadOnly, openAccept; saveAsPlaces,
// saveAsPath, saveAsBrowse, saveAsAccept.

#include <functional>
#include <optional>

#include <QDialog>
#include <QIcon>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../projects/ProjectsTree.hpp"

class QCheckBox;
class QLabel;
class QLineEdit;
class QListWidget;
class QPushButton;
class QShowEvent;
class QStackedWidget;
class QTreeWidget;

namespace mitcad {

namespace places {

// The places' keys, in their order: Open's "computer", "projects",
// "cloud" (only while MitCad Cloud is on) and "git"; Save As's
// "computer", "projects" and "cloud" (only while it is on).
QStringList openPlaces(bool cloudOn);
QStringList saveAsPlaces(bool cloudOn);
// A place's name in the list: "This computer", "Projects" (Save As: "A
// project"), "MitCad Cloud", "Git address".
QString placeName(const QString& key, bool saveAs);
// Whether Read-only applies to the place: This computer and Projects.
bool readOnlyApplies(const QString& key);
// A path typed: absolute as it is, else in `folder`; with `suffix` (no
// dot) added when it has none ("" none). Empty for an empty text.
QString resolvePath(const QString& text, const QString& folder, const QString& suffix = QString());
// A project row's kind in the logs and lists: "local", "git",
// "mitcad-cloud", "no versions"; "" for a row Open does not list (a
// missing or unreadable project).
QString projectKind(const ProjectRow& row);

} // namespace places

struct OpenPlacesOptions {
  QString place;         // the place shown first ("" or not listed: This computer)
  bool cloudOn = false;  // MitCad Cloud listed
  bool readOnly = false; // Read-only checked at the start
  QString folder;        // where a typed relative path is (the Open group's folder)
  QStringList recent;    // recent files on this computer (absolute), newest first
  // The projects, read on a thread of the caller's: called as the dialog
  // shows, with the function that fills them in (null: none listed).
  std::function<void(std::function<void(const QVector<ProjectRow>&)>)> readProjects;
  // The theme's icon of a name (null: no icons).
  std::function<QIcon(const QString&)> icon;
};

struct OpenPlacesChoice {
  enum class Action {
    File,           // This computer: `path` typed or a recent file
    Browse,         // This computer: the system's file dialog
    Project,        // Projects: the project at `root` opens
    Design,         // Projects: the design `path` of the project at `root`
    BrowseProjects, // Projects: the project browser (Open from Project)
    ProjectFolder,  // Projects: Another Folder… opened as a project
    Cloud,          // MitCad Cloud: what is shared with you, chosen next
    Git,            // Git address: `url`, its folder asked next
  };
  Action action = Action::Browse;
  QString place;
  QString path; // absolute, '/'
  QString root; // absolute, '/'
  QString url;
  bool readOnly = false; // only for File, Browse, Design and BrowseProjects
};

// The Open dialog; askOpenPlace shows it.
class OpenPlacesDialog : public QDialog {
public:
  explicit OpenPlacesDialog(const OpenPlacesOptions& options, QWidget* parent = nullptr);

  QStringList places() const { return m_places; }
  QString place() const;
  void showPlace(const QString& key);
  // The Projects page's rows (as readProjects fills them).
  void setProjects(const QVector<ProjectRow>& rows);
  // Selects a project ("Shop") or a design ("Shop/plate.mitcad") on the
  // Projects page; false when there is none.
  bool selectProjectItem(const QString& key);
  // The current choice, as Open would take it (none: nothing to open yet).
  std::optional<OpenPlacesChoice> current() const;
  // Open pressed: the current choice taken and the dialog closed.
  void choose();
  std::optional<OpenPlacesChoice> choice() const { return m_choice; }
  bool readOnlyEnabled() const;

private:
  void finish(const OpenPlacesChoice& choice);
  void updateState();
  QString selectedKey() const;

  OpenPlacesOptions m_options;
  QStringList m_places;
  QListWidget* m_list = nullptr;
  QStackedWidget* m_pages = nullptr;
  QLineEdit* m_path = nullptr;
  QListWidget* m_recent = nullptr;
  QTreeWidget* m_projects = nullptr;
  QLabel* m_projectsNote = nullptr;
  QLineEdit* m_address = nullptr;
  QCheckBox* m_readOnly = nullptr;
  QPushButton* m_accept = nullptr;
  std::optional<OpenPlacesChoice> m_choice;
};

// The dialog, modal to `parent`; none when cancelled.
std::optional<OpenPlacesChoice> askOpenPlace(QWidget* parent, const OpenPlacesOptions& options);

struct SaveAsPlacesOptions {
  QString place;        // the place shown first ("" or not listed: This computer)
  bool cloudOn = false; // MitCad Cloud listed
  QString path;         // the file proposed on this computer (absolute)
  QString name;         // the design's name, for the texts
  std::function<QIcon(const QString&)> icon;
};

struct SaveAsPlacesChoice {
  enum class Action {
    File,    // This computer: the file `path`
    Browse,  // This computer: the system's file dialog
    Project, // A project: the project picker of Save to Project
    Cloud,   // MitCad Cloud: a new project with the design in it
  };
  Action action = Action::Browse;
  QString place;
  QString path; // File: absolute, '/'
};

// The Save As dialog; askSaveAsPlace shows it.
class SaveAsPlacesDialog : public QDialog {
public:
  explicit SaveAsPlacesDialog(const SaveAsPlacesOptions& options, QWidget* parent = nullptr);

  QStringList places() const { return m_places; }
  QString place() const;
  void showPlace(const QString& key);
  std::optional<SaveAsPlacesChoice> current() const;
  void choose();
  std::optional<SaveAsPlacesChoice> choice() const { return m_choice; }

  // The room the path field keeps after the proposed path, in average
  // characters, when This computer first appears (mitcad#5899).
  static constexpr int kPathRoom = 10;

protected:
  // Widened before it had a frame: on the first show the frame is kept on
  // the screen too (mitcad#5899).
  void showEvent(QShowEvent* event) override;

private:
  void finish(const SaveAsPlacesChoice& choice);
  void updateState();
  // The first time This computer appears: the window widened so the
  // proposed path shows whole with kPathRoom characters to spare, within
  // the screen's usable width. Once only: typing, switching places and the
  // user's own resizing are left as they are.
  void fitPathWidth();

  SaveAsPlacesOptions m_options;
  QStringList m_places;
  QListWidget* m_list = nullptr;
  QStackedWidget* m_pages = nullptr;
  QLineEdit* m_path = nullptr;
  QPushButton* m_accept = nullptr;
  std::optional<SaveAsPlacesChoice> m_choice;
  bool m_pathFitted = false;
  int m_fitWidth = 0; // widened while hidden, frame not yet known: the width fitPathWidth chose
};

std::optional<SaveAsPlacesChoice> askSaveAsPlace(QWidget* parent, const SaveAsPlacesOptions& options);

} // namespace mitcad
