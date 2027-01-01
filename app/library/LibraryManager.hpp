// SPDX-License-Identifier: MIT
#pragma once

// The Library Manager and Submit to Community Library (mitcad#2776,
// app/COMMANDS.md "Library Manager"). A library of one's own (a folder with
// mitcad-library.json, made and filled by Publish to Library) is put
// together here and sent to the MitCad Cloud Community library from here.
//
// - LibraryManagerDialog: Manage › Libraries › Library Manager… and Tools ›
//   Libraries. With a design open it opens on the design's libraries (the
//   ones it was published to and those of its components that are the
//   user's own), else on every library of the user's own. It shows the
//   library's components with previews, each with its places in the tree
//   of groups (the first its home, chosen with the group picker,
//   GroupPicker.hpp) and its details (name, description, standard, the
//   sizes of its configuration table, tags, license), and the library's own
//   details (name, description, license, homepage, version, authors,
//   sources). Every edit is written to the manifest at once (`library_edit`)
//   and `library check` runs again, what is missing listed in words. With
//   MitCad Cloud on, the library's last version sent and its review state
//   (in review, approved, not approved with the curator's reason, also per
//   component).
// - SubmitLibraryDialog: Submit to Community Library… (in the manager and
//   Tools › Libraries, not on the toolbar: it acts on a library, not on the
//   design). What is new or changed against the last approved version,
//   what the Community library still needs, that the version goes to
//   review before it is public and how that differs from Publish Design to
//   MitCad Cloud, the curators' placement offered as an update of the
//   manifest, the notes, and Send. It makes the components' 3D views
//   first (mitcad#8141, LibrarySending.hpp) and names those sent without.
//
// The user's own libraries are remembered on this computer (the settings
// libraries/own: the folders, and which designs were published to each).
//
// Logs for the UI tests: "Library Manager: <n> libraries (<design|all>)",
// "Library Manager: showing <id> with <n> components", "Library Manager:
// edited <what>", "Library Manager: check <n> missing, <n> errors, <n>
// warnings", "Library Manager: review <state> <version>", "Submit to
// Community Library: <id> <version>: added <n>, changed <n>, removed <n>,
// missing <n>", "Submit to Community Library: placement offered for <n>
// groups", "Submit to Community Library: sent <id> <version>, <state>" or
// "Submit to Community Library: failed: <words>" or "Submit to Community
// Library: canceled".

#include <QDialog>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

#include "../cloud/CloudLibraryData.hpp"

class QComboBox;
class QLabel;
class QLineEdit;
class QListWidget;
class QPlainTextEdit;
class QPushButton;
class QCheckBox;

namespace mitcad {

class CloudCommunity;
class LibrarySending;

// The folders of the user's own libraries, as remembered (those that still
// have a manifest).
QStringList ownLibraryFolders();
// Remembers `dir` as a library of the user's own, and `design` (a file
// path, "" none) as published to it.
void rememberOwnLibrary(const QString& dir, const QString& design = {});
// The ids of the user's own libraries (for Insert from Library's My own).
QStringList ownLibraryIds();
// The folders of the user's own libraries that `design` (a file path) was
// published to, the first one first (Publish to Library, mitcad#2907).
QStringList ownLibraryFoldersOfDesign(const QString& design);
// A library's id from its manifest in `dir` ("" none).
QString ownLibraryId(const QString& dir);

class LibraryManagerDialog : public QDialog {
  Q_OBJECT

public:
  struct Context {
    QString designPath;           // the open design's file, "" none
    QStringList designLibraryIds; // the libraries of its components
    QStringList designLibraryNames; // those that are not the user's own, for people
    CloudCommunity* cloud = nullptr; // null or off: no Community side
    bool hasDesign = false;
    // The library to show first (its folder; Publish to Library's Library
    // Manager button, mitcad#2907), "" the first.
    QString libraryDir;
  };
  explicit LibraryManagerDialog(Context context, QWidget* parent = nullptr);
  // Submit to Community Library… for the library shown.
  void submit();

private:
  void fillLibraries();
  void showLibrary();
  void addFolder();
  // Writes an edit to the manifest (library_edit) and shows the answer.
  void apply(const QJsonObject& edit, const QString& what);
  void showAnswer(const QJsonObject& answer);
  void showComponent();
  void showCheck();
  void editComponent(const QJsonObject& fields, const QString& what);
  void addPlace();
  void removePlace();
  void makeHome();
  QStringList currentPlaces() const;
  void refreshReview();
  void showReview(const cloudlibrary::Review& review);
  QString currentDir() const;
  QJsonObject currentComponent() const;

  Context m_context;
  QJsonObject m_shown; // library_manifest's answer
  QList<cloudlibrary::Group> m_groups; // the Community tree, when known
  bool m_groupsKnown = false;
  bool m_loading = false;
  QComboBox* m_libraries = nullptr;
  QLabel* m_intro = nullptr;
  QListWidget* m_components = nullptr;
  // The component's details.
  QLineEdit* m_name = nullptr;
  QPlainTextEdit* m_description = nullptr;
  QLineEdit* m_standard = nullptr;
  QLabel* m_sizes = nullptr;
  QLineEdit* m_keywords = nullptr;
  QComboBox* m_license = nullptr;
  QListWidget* m_places = nullptr;
  QPushButton* m_addPlace = nullptr;
  QPushButton* m_removePlace = nullptr;
  QPushButton* m_makeHome = nullptr;
  // The library's details.
  QLineEdit* m_libraryName = nullptr;
  QLineEdit* m_libraryDescription = nullptr;
  QComboBox* m_libraryLicense = nullptr;
  QLineEdit* m_homepage = nullptr;
  QLineEdit* m_version = nullptr;
  QLineEdit* m_authors = nullptr;
  QPlainTextEdit* m_sources = nullptr;
  // What is missing, in words.
  QListWidget* m_check = nullptr;
  // The Community side.
  QLabel* m_review = nullptr;
  QPushButton* m_submit = nullptr;
};

class SubmitLibraryDialog : public QDialog {
  Q_OBJECT

public:
  // `dir`: the library's folder; `manifest`: library_manifest's answer
  // (the components' names).
  SubmitLibraryDialog(const QString& dir, const QJsonObject& manifest, CloudCommunity* cloud,
                      QWidget* parent = nullptr);
  // The review of the version sent (empty until sent).
  cloudlibrary::Review sent() const { return m_sent; }
  // Cancel: a library being sent is canceled first and the dialog stays
  // (mitcad#8141); a version sent is not taken back.
  void reject() override;

private:
  void load();
  void showChanges(const cloudlibrary::Changes& changes);
  void send();
  void showSent(const QJsonObject& answer);
  QString nameOf(const QString& id) const;

  QString m_dir;
  QJsonObject m_manifest;
  CloudCommunity* m_cloud = nullptr;
  QList<cloudlibrary::Placed> m_placement;
  bool m_ready = false;
  QLabel* m_changes = nullptr;
  QLabel* m_missing = nullptr;
  QCheckBox* m_usePlacement = nullptr;
  QPlainTextEdit* m_notes = nullptr;
  QLabel* m_status = nullptr;
  QPushButton* m_send = nullptr;
  QPushButton* m_cancel = nullptr;
  LibrarySending* m_sending = nullptr;
  cloudlibrary::Review m_sent;
};

} // namespace mitcad
