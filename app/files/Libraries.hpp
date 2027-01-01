// SPDX-License-Identifier: MIT
#pragma once

// Component libraries in the application (mitcad#64, mitcad#63): the
// settings (the sources the user chose: libraries by URL or folder, each
// on or off), where fetched libraries are kept, and
// the library commands (core/model-api/src/reference/linked-designs.md, "Component
// libraries"). Local commands (list, show, search, preview, diff) run at
// once; fetches run on a thread of their own with progress and Cancel, and
// when the user asks, or at start-up for the sources with Auto-update on
// (mitcad#576, LibraryAutoUpdate.hpp).

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

class QWidget;

namespace mitcad {

struct LibrarySource {
  QString url; // a git URL or a folder
  bool enabled = true;
  // Fetched in the background when Mitcad starts (mitcad#576); only while
  // the source is enabled. Off by default; settings without the key are off.
  bool autoUpdate = false;
};

// The settings libraries/sources: the sources in the order the user added
// them; the defaults before the user changed anything.
struct LibrarySettings {
  QList<LibrarySource> sources;
  // Use the installed git program (mitcad#1224, the setting
  // libraries/useGit, off by default): every fetch through git, e.g. for
  // SSH addresses or a sign-in through git's credential helper. Off:
  // https:// libraries are fetched without git, by MitCad itself.
  bool useGit = false;

  static LibrarySettings load();
  void save() const;
  // The enabled sources' URLs.
  QStringList enabledUrls() const;
  // The URLs of the sources that are enabled and have Auto-update on, in
  // order: the ones fetched at start-up.
  QStringList autoUpdateUrls() const;
  // Adds a source (enabled, Auto-update off) unless it or another form of
  // its repository's URL is listed (mitcad#1436, sameRepository) or it is a
  // Community library's address (isCommunityLibraryAddress); true when
  // added.
  bool add(const QString& url);
  // The listed source that names the same repository as `url` in any form
  // (repositoryKey), empty when none does.
  QString sameRepository(const QString& url) const;
};

// A repository's identity (mitcad#1436, GitHub mitcad/Mitcad#172): one key
// for the URL forms that name it, as the model's `repository_key`
// (core/vcs/src/library/sources.rs) gives it: without user information,
// the scheme of a network address or file://, a host's leading "www.",
// trailing slashes and ".git"; '/' for a backslash; in lower case.
QString repositoryKey(const QString& url);

// The default sources: Mitcad's parts library.
QList<LibrarySource> defaultLibrarySources();
// The community index of the earlier defaults (mitcad#4070): LibrarySettings::load
// drops it from the saved sources once, logged "Library sources: the
// community index removed (<url>)".
QString retiredCommunityIndex();

// Whether `url` is a Community library's address in MitCad Cloud
// (`<service>/libraries/<id>`, of the service this run uses or of the
// default one). It is no git repository (community_library_fetch gets such
// a library), so it is never a source (mitcad#6099): LibrarySettings::add
// refuses it, and LibrarySettings::load drops one saved earlier, logged
// "Library sources: a Community library's address removed (<url>)".
bool isCommunityLibraryAddress(const QString& url);

// A source's URL compared as written, without a trailing slash, the
// separators of a folder as '/'.
QString normalLibraryUrl(const QString& url);

// The clones a library_search or library_build_candidates answer read and
// left out (its `clones`, mitcad#1436) as one text: "<url> (<folder>), …;
// left out: <url> (<folder>): <reason>, …".
QString libraryClonesText(const QJsonObject& answer);
// Logs "Library clones the pickers read: <libraryClonesText>" when it
// differs from the text logged last.
void logLibraryClones(const QJsonObject& answer);

// Library Sources' Remove (mitcad#1436): `library_remove` for the source
// `url` removed from the settings, `remaining` the sources still listed.
// Its clones are left out of the pickers and the search unless a remaining
// source names the same repository; designs keep reading them. With
// `removed` false (the source added again) they are listed again. The
// answer (`changed`: the clones' folders), or {"error"}.
QJsonObject markLibrarySource(const QString& url, const QStringList& remaining, bool removed);

// Where fetched libraries are kept: MITCAD_LIBRARIES_DIR, else
// "libraries" in the application's local data folder.
QString librariesDirectory();

// Tells the model where libraries are (once, at start).
void configureLibraries();
// The folder of My Library (the user's own materials, print profiles,
// thread sizes and symbols); empty before configureLibraries.
QString myLibraryFolder();

// The library_fetch command for `url`, with use_git as the settings say
// (mitcad#1224).
QJsonObject libraryFetchCommand(const QString& url);

// Runs a local library command; a failure is {"error": {"message"}}. Logs
// its notes (logLibraryNotes). On any thread.
QJsonObject libraryCommand(const QJsonObject& command);

// The `library_show` command for one component of a library at the version
// `rev` ("" the newest): the answer has the library's versions and that
// component alone, and only its design is read (mitcad#7269). `component`
// "": the versions and the library's name alone, no design. The manifest
// comes without its list of the components.
QJsonObject componentQuestion(const QString& url, const QString& library, const QString& rev,
                              const QString& component);

// Whether an enabled source has been fetched to this computer.
bool anyLibraryFetched();
// Whether the pickers have a library to read: any on this computer, an enabled
// source or not (one that a design brought), but a removed source's.
bool anyLibraryRead();

// Logs an answer's `notes` ("Library note: …"), each once per run: a
// library whose min_mitcad is no version of MitCad (mitcad#7272).
void logLibraryNotes(const QJsonObject& answer);

// Fetches the URLs one after another with a progress dialog (Cancel ends
// git), modal to the window of `parent`; the answers in order (a failed one
// has "error"). Logs each. A background fetch at start-up that is still
// running is ended first. `canceled` (when given) tells whether Cancel was
// pressed.
QList<QJsonObject> fetchLibraries(QWidget* parent, const QStringList& urls, bool* canceled = nullptr);

// Logs a fetch's answer: "Library fetched: ..." or "Library fetch failed:
// ...".
void logLibraryFetch(const QString& url, const QJsonObject& answer);

// A licence's note for users ("Credit the authors ..."), empty when the
// licence is not one MitCad knows.
QString licenseNote(const QString& license);

// A licence as people read it: the Part Library Licence of MitCad's
// libraries for subscribers by its name (mitcad#6093), any other by its id.
QString licenseName(const QString& license);

// Whether it is that licence: only a subscription gets such a library from
// MitCad Cloud.
bool isPartLibraryLicense(const QString& license);

// The licences offered for a library or a component of one's own.
QStringList offeredLicenses();

} // namespace mitcad
