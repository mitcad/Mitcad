// SPDX-License-Identifier: MIT
#pragma once

// The Community library of MitCad Cloud as plain data (mitcad#2776; the
// core's commands in core/model-api/src/commands.md, "Library Manager and
// the Community library"): the commands the window sends and their answers
// read into plain structs, with the review states in words. Qt Core only,
// read by the unit test cloud_library_data.

#include <QJsonObject>
#include <QList>
#include <QPair>
#include <QString>
#include <QStringList>

namespace mitcad::cloudlibrary {

// A group of the curated Community tree.
struct Group {
  QString id;
  QString parentId;
  QString name;
  QString path; // "Fasteners/Screws"
  QStringList synonyms;
  int components = 0;
};

// A component of the Community catalogue.
struct Component {
  QString library;     // the library's id
  QString libraryName; // for people
  QString version;     // the library's current version
  QString key;         // the component's id in the library
  QString name;
  QString standard;
  QString category;  // its home in the manifest ("Fasteners/Screws")
  QString groupPath; // its home in the curated tree, "" until placed
  QString licence;
  QStringList tags;
  bool verified = false;
  bool official = false;
  // Its picture (mitcad#4070): the service's address of the preview, ""
  // none; and the rows of its size table, 0 none.
  QString previewUrl;
  int rows = 0;
};

// A version of a Community library as library_info lists it (mitcad#4070).
struct LibraryVersion {
  QString version;
  QString state; // "approved", "in_review", "rejected"; "" not said
  qint64 sizeBytes = 0;
  int components = 0;
};

// A version's review: in review, approved or rejected with the curator's
// reason, also per component.
struct Review {
  QString version;
  QString state; // "in_review", "approved", "rejected"; "" none sent
  QString reason;
  QList<QPair<QString, QString>> rejected; // component id, reason
  bool isEmpty() const { return state.isEmpty(); }
};

// What sending the library now would bring (library_changes).
struct Changes {
  QString baseVersion; // the last approved version, "" none
  QString version;     // the library's version now
  QStringList added;
  QStringList removed;
  QStringList changed;
  QStringList fields; // name, description, licence, homepage, authors
  QStringList missing; // what the Community library still needs, words
  Review review;       // the newest version sent
  bool published = false;
};

// A curated placement's entry: the manifest's category and its group.
struct Placed {
  QString category;
  QString path;      // the category's path in the manifest
  QString groupPath; // where the curators put it
};

QJsonObject groupsCommand(const QString& service, const QString& q);
QJsonObject componentsCommand(const QString& service, const QString& q, const QString& category);
QJsonObject infoCommand(const QString& service, const QString& library);
QJsonObject placementCommand(const QString& service, const QString& library);
QJsonObject changesCommand(const QString& service, const QString& dir);
QJsonObject submitCommand(const QString& service, const QString& dir, const QString& stage, const QString& notes);
QJsonObject fetchCommand(const QString& service, const QString& library, const QString& version,
                         const QString& cache);

QList<Group> readGroups(const QJsonObject& answer);
QList<Component> readComponents(const QJsonObject& answer);
Review readReview(const QJsonObject& review);
Changes readChanges(const QJsonObject& answer);
QList<Placed> readPlacement(const QJsonObject& answer);
// library_info's versions (its `library.versions`, newest first) that can
// be fetched: the hidden ones and those not approved left out.
QList<LibraryVersion> readVersions(const QJsonObject& answer);
// A download's size for people: "512 bytes", "830 kB", "2.4 MB".
QString sizeText(qint64 bytes);
// A component's preview address (`preview_url`): kept when it is a whole
// address, else the service's address with its path ("/api/v1/…").
QString previewAddress(const QString& service, const QString& previewUrl);
// Where a component's preview is kept on this computer: one file per
// service, library, version and component, under `folder` (the app's
// cache folder).
QString previewPath(const QString& folder, const QString& service, const QString& library, const QString& version,
                    const QString& component);
// The placement as library_placement_apply takes it: only the entries whose
// group differs from the manifest's path.
QJsonObject placementApplyCommand(const QString& dir, const QList<Placed>& placement);
// Whether the placement would change any of the manifest's places.
bool placementChangesPlaces(const QList<Placed>& placement);

// The review's state in words for the Library Manager ("In review: …",
// "Approved: …", "Not approved: <the curator's reason>"); "" none sent.
QString reviewText(const Review& review);
// The rejection's lines per component, with the component's name from
// `names` (id → name): "Angle bracket: Show the bracket itself."
QStringList rejectedLines(const Review& review, const QList<QPair<QString, QString>>& names);
// A failed answer in words; "" when it did not fail.
QString errorText(const QJsonObject& answer);

// Where the library's MitCad Cloud project is kept on this computer for
// sending its versions: "<app data>/community-libraries/<service key>/<id>".
QString stageFolder(const QString& service, const QString& library);

// --- Publish to Library (mitcad#2907)

// A library of the account (my_libraries).
struct AccountLibrary {
  QString key;  // the library's id
  QString name;
  QString version;       // the newest approved, "" none
  QString newestVersion; // the newest sent
  QString newestState;   // its review: "in_review", "approved", "rejected"
  QString newestReason;
};

QJsonObject myLibrariesCommand(const QString& service);
QList<AccountLibrary> readMyLibraries(const QJsonObject& answer);
// What a refusal says the Community library still needs (its
// detail.missing), in the core's words; empty when it names nothing.
QStringList missingOf(const QJsonObject& answer);

// An id for a library or a component made from its name: lower-case ASCII
// letters, digits and '-', accents dropped ("Crème brûlée 20" → "creme-brulee-20"),
// at most 64 characters; `fallback` when the name gives fewer than two;
// "-2", "-3", … added while `taken` has it.
QString idFromName(const QString& name, const QStringList& taken, const QString& fallback);
// Two versions compared by their numbers ("1.10.0" after "1.9.2"; a
// label after '-' and missing numbers count as nothing): <0, 0 or >0.
int compareVersions(const QString& a, const QString& b);
// A version one patch step on: "1.0.0" → "1.0.1", "1.2" → "1.2.1",
// "2.0.0-beta1" → "2.0.1"; "" or one that is not numbers → "1.0.0".
QString nextPatchVersion(const QString& version);
// The version a library is sent as: `current` (its manifest's) while it is
// newer than `lastSent` (the newest version sent, "" none), else a patch
// step past `lastSent`, so that publishing again just works.
QString versionToSend(const QString& current, const QString& lastSent);
// The answer of a version sent, in words: "Sent Garden Parts 0.1.0 to
// MitCad Cloud: in review; it is public once a curator approves it."
QString sentText(const QString& libraryName, const Review& review);

} // namespace mitcad::cloudlibrary
