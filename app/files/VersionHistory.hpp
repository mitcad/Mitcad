// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>
#include <vector>

#include <QDateTime>
#include <QDialog>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

#include "VersionComparison.hpp"

class QCheckBox;
class QLabel;
class QPlainTextEdit;
class QPushButton;
class QRadioButton;
class QThread;
class QTreeWidget;

namespace mitcad {

// One version of a design file: an entry of the version history's
// `history` command (core/model-api/src/reference/documents.md, "Version history").
struct FileVersion {
  int number = 0; // v1 is the oldest
  QString id;
  QString shortId;
  QDateTime time; // local
  QString authorName;
  QString authorEmail;
  QString summary; // the message's first line
  QString message;
  QString path; // in that version, relative to the project
  QString renamedFrom;
  QString blob; // empty: the version deleted the file

  bool deleted() const { return blob.isEmpty(); }
  // "v3"; "v3 (abc1234)".
  QString label() const;
  QString labelWithId() const;
};

// The versions of a `history` answer, newest first, numbered.
std::vector<FileVersion> fileVersions(const QJsonObject& history);

// A release of a design file (mitcad#3548): an entry of the version
// history's `releases` command, the version it marks by id and number.
struct FileRelease {
  QString id; // persistent
  QString name; // "R1"
  QString version; // the version's id
  int number = 0;
  QString markedBy; // "Name <email>"
  QDateTime marked; // local
  bool current = false;
};

// The releases of a `releases` answer, in the order they became current
// (the current one last).
std::vector<FileRelease> fileReleases(const QJsonObject& releases);

// The name Mark as Release offers: R<n>, n one more than the highest such
// name of `releases` (R1 for the first).
QString nextReleaseName(const std::vector<FileRelease>& releases);

// What Mark as Release did: `marked`, with a status for a person, or not,
// with why (empty when it was cancelled).
struct VersionReleaseResult {
  bool marked = false;
  QString message;
};

// A milestone of a design file (mitcad#8118): an entry of the version
// history's `milestones` command, the version it marks by id and number.
struct FileMilestone {
  QString id; // persistent
  QString name;
  QString note; // may be empty or have several lines
  QString version; // the version's id
  int number = 0;
  QString markedBy; // "Name <email>"
  QDateTime marked; // local
};

// The milestones of a `milestones` answer, that of the oldest version first.
std::vector<FileMilestone> fileMilestones(const QJsonObject& milestones);

// What marking, renaming or removing a milestone did: `done`, with a status
// for a person, or not, with why (empty when it was cancelled).
struct VersionMilestoneResult {
  bool done = false;
  QString message;
};

// Where a version's preview is kept: a PNG named by the design file's blob
// id (the same content, the same picture) in "thumbnails" of the user's
// local application data (MITCAD_THUMBNAIL_DIR for tests), never in a
// project. Empty when the system gives no place.
QString versionThumbnailPath(const QString& blob);

// A comparison as the model answers it: the text for a person, in English,
// and the CAM's changes (`cam`, mitcad#7223; empty without any).
struct VersionComparisonAnswer {
  QString text;
  QJsonObject cam;
};

// What the window asks the main window to do (files/MainWindowVersions.cpp).
struct VersionHistoryHost {
  // The comparison of a version with the open design, as text: nothing is
  // computed. Null: the design is not open, and versions are compared with
  // the version before only (mitcad#8207).
  std::function<VersionComparisonAnswer(const FileVersion& version)> compareWithOpen;
  // The comparison with the bodies' volumes and areas: `version` and
  // `before` computed as a job, or `version` and the open design (`before`
  // null). Nothing when it was cancelled.
  std::function<std::optional<VersionComparisonAnswer>(const FileVersion* before, const FileVersion& version)>
      compareGeometry;
  // The row of a comparison's setup, operation or toolpath pattern
  // (mitcad#7223: `{"cam_operation": 5}`) selected in the Browser of the
  // open design; false when it is not in the design any more. Null: the
  // design is not open, and the lines are no links.
  std::function<bool(const QJsonObject& target)> selectCam;
  // Save Copy As of a version: asks where (over `parent`), writes it there.
  std::function<void(QWidget* parent, const FileVersion& version)> saveCopy;
  // Mark as Release (mitcad#3548): the version marked as a release named
  // `name` (the version's own release made current again when it has one)
  // and recorded.
  std::function<VersionReleaseResult(const FileVersion& version, const QString& name)> markRelease;
  // Milestones (mitcad#8118), each change recorded.
  std::function<VersionMilestoneResult(const FileVersion& version, const QString& name, const QString& note)>
      markMilestone;
  std::function<VersionMilestoneResult(const FileMilestone& milestone, const QString& name)> renameMilestone;
  std::function<VersionMilestoneResult(const FileMilestone& milestone)> removeMilestone;
};

// File > Version History (P12e): the versions of a design file, the open
// one or, from the Start page and the Projects panel, one that is not open,
// newest first (when, by whom, the description, what changed against the
// version before, the short id), with the selected version's details, its
// preview, and its comparison with the version before or with the open
// design (parameters, timeline, sketches; the geometry on request,
// computed as a job). Open and Restore end the window with the choice;
// Save Copy As keeps it open. The history is read on a thread of its own:
// the list first, then its releases, then what each version changed.
// Releases (mitcad#3548): each version's release in a column of its own,
// the current release in bold and named above the list; Mark as Release
// marks the selected version (its name asked, R<n> offered) as the
// design's current release, or makes the release it has current again,
// and keeps the window open.
// Milestones (mitcad#8118): each version's milestone in the column after,
// its note in the details; Milestones only leaves the other rows out, and
// what the buttons do stays as for any version. Mark as Milestone asks the
// name and the note; a row's menu renames and removes its milestone.
class VersionHistoryDialog : public QDialog {
  Q_OBJECT

public:
  enum class Choice { None, Open, Restore };

  // `file`: the design file (absolute) in a project with history;
  // `modified`: it is open and has unsaved changes.
  VersionHistoryDialog(QWidget* parent, const QString& file, bool modified, VersionHistoryHost host);
  ~VersionHistoryDialog() override;

  Choice choice() const { return m_choice; }
  // The version chosen to open or restore.
  const FileVersion& chosen() const { return m_chosen; }
  // The number of versions (the latest's number).
  int versionCount() const { return static_cast<int>(m_versions.size()); }

private:
  void showVersions(const QJsonObject& history);
  void showChanges(const QJsonObject& history);
  void showLoadError(const QString& error);
  void selected();
  void compare();
  void compareGeometry();
  void finish(Choice choice);
  const FileVersion* current() const;
  // The version before `version` in the list (older), or null.
  const FileVersion* before(const FileVersion& version) const;
  // `text`: the comparison's in the interface language; `cam` its CAM's
  // changes, whose lines select their rows in the Browser (mitcad#7223).
  void showComparison(const QString& heading, const QString& text, const QJsonObject& cam = QJsonObject());
  bool eventFilter(QObject* watched, QEvent* event) override;
  // The comparison's line at `position` of its view that stands for a row
  // of the Browser; null for another.
  const CamComparisonLine* camLineAt(const QPoint& position) const;
  void selectCamLine(const CamComparisonLine& line);
  // Where those lines' names are, for the UI tests that click them:
  // "Version History line Pocket 1 at 520,610".
  void logCamLines() const;
  // Releases (mitcad#3548): shown from a `releases` answer, read again on
  // this thread after a mark, the selected version's, and Mark as Release.
  void showReleases(const QJsonObject& releases);
  void readReleases();
  const FileRelease* releaseOf(const FileVersion& version) const;
  void markRelease();
  // Milestones (mitcad#8118), likewise.
  void showMilestones(const QJsonObject& milestones);
  void readMilestones();
  const FileMilestone* milestoneOf(const FileVersion& version) const;
  // The names of the design's milestones but `except`'s.
  QStringList milestoneNames(const FileMilestone* except = nullptr) const;
  void markMilestone();
  void renameMilestone();
  void removeMilestone();
  // After one of them: the rows as they are now, or why not.
  void milestoneChanged(const QString& title, const VersionMilestoneResult& result);
  void versionMenu(const QPoint& at);
  // The rows Milestones only leaves; the selection goes to the first of
  // them when its row is left out.
  void filterVersions();
  // The buttons that mark the selected version and its details.
  void showMarks();

  QString m_file;
  QString m_name;
  bool m_modified = false;
  VersionHistoryHost m_host;
  std::vector<FileVersion> m_versions;
  std::vector<QString> m_changes; // by row; what changed against the version before
  QThread* m_loader = nullptr;
  Choice m_choice = Choice::None;
  FileVersion m_chosen;

  QLabel* m_heading = nullptr;
  QTreeWidget* m_list = nullptr;
  QPlainTextEdit* m_details = nullptr;
  QLabel* m_preview = nullptr;
  QRadioButton* m_withBefore = nullptr;
  QRadioButton* m_withOpen = nullptr;
  QPushButton* m_geometry = nullptr;
  QPlainTextEdit* m_comparison = nullptr;
  QVector<CamComparisonLine> m_camLines;
  QPushButton* m_open = nullptr;
  QPushButton* m_restore = nullptr;
  QPushButton* m_copy = nullptr;
  // Releases (mitcad#3548).
  std::vector<FileRelease> m_releases;
  bool m_releasesRead = false;
  QLabel* m_currentRelease = nullptr;
  QPushButton* m_markRelease = nullptr;
  // Milestones (mitcad#8118).
  std::vector<FileMilestone> m_milestones;
  bool m_milestonesRead = false;
  QCheckBox* m_milestonesOnly = nullptr;
  QPushButton* m_markMilestone = nullptr;
};

} // namespace mitcad
