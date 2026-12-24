// SPDX-License-Identifier: MIT
#pragma once

// Where in-app tutorials come from and where they are installed (mitcad#2012,
// docs/tutorials.md "Sources"): the settings tutorials/sources (git
// repositories by URL or folder, as library sources are; the public
// repository by default), the folder installed tutorials are written to
// (MITCAD_TUTORIALS_DIR, else the user's local data folder's "tutorials"),
// what an installed tutorial records of where it came from, and the check of
// a tutorial's oldest MitCad; a tutorial's progress and the Start page's
// list of tutorials (mitcad#2346). Plain Qt Core
// (app/tests/tutorial_sources.cpp); the fetches go through the libraries'
// (files/Libraries.hpp).

#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

namespace mitcad {

// The public repository of tutorials, the default source.
inline constexpr char kPublicTutorials[] = "https://github.com/mitcad/tutorials.git";

struct TutorialSettings {
  QStringList sources; // in the order the user added them
  // The sources the user chose to trust after the warning (mitcad#2679,
  // docs/tutorials.md "Trusted sources"), by their repositoryKey as the
  // user entered them (settings tutorials/trusted_sources): their tutorials
  // open where the web browser runs without its sandbox. A source added
  // before that is not in it until the user confirms the warning once.
  QStringList trusted;

  static TutorialSettings load();
  void save() const;
  // Adds a source unless it or another form of its repository's URL is
  // listed (repositoryKey); true when added. Not trusted by this.
  bool add(const QString& url);
  // Removes the source `url` and its trust; true when it was listed.
  bool remove(const QString& url);
  // Whether `url` (in any form of its address) is one of the sources.
  bool lists(const QString& url) const;
  // The listed source `url` trusted (after the user confirmed the
  // warning); false when it is not listed.
  bool trust(const QString& url);
  // Whether `url` is a listed source the user trusts.
  bool trusts(const QString& url) const;
};

// How far the tutorials of a source are trusted (mitcad#2679,
// docs/tutorials.md "Trusted sources"), apart from the browser's sandbox:
// MitCad's public repository (in any form of its address, listed or not); a
// listed source the user trusts; a listed source not trusted yet (added
// before trust was asked for: the warning once, when one of its tutorials
// opens without the sandbox); any other (no longer listed: refused without
// the sandbox, in words).
enum class SourceTrust { PublicRepository, Trusted, NotConfirmed, Unknown };
SourceTrust tutorialSourceTrust(const TutorialSettings& settings, const QString& url);

// A MitCad Cloud service's address as the core keeps it in an installed
// course's record (core/cloud/src/http.rs Service::parse): without spaces
// around it and without a trailing slash.
QString cloudServiceKey(const QString& service);
// The courses from MitCad Cloud the user confirmed after the warning
// (mitcad#2679), recorded in the settings (tutorials/trusted_courses) per
// service and publication id, never in the course's folder: their lessons
// open where the web browser runs without its sandbox. A course's new
// versions stay trusted; its removal (Update, when the service no longer
// serves it) forgets it.
bool cloudCourseTrusted(const QString& service, const QString& publication);
void trustCloudCourse(const QString& service, const QString& publication);
void forgetCloudCourse(const QString& service, const QString& publication);
// The warning before a source or a course is trusted (mitcad#2679,
// docs/tutorials.md "Trusted sources"), in words: a tutorial runs its
// author's scripts in MitCad's web browser, a flaw in the browser could let
// a harmful one reach the computer, so only sources (courses) whose authors
// the user trusts. Shown by Add Source, by the first opening of a source's
// or a course's tutorial that is not trusted yet, and by a MitCad Cloud
// link's question for a course not trusted yet.
QString tutorialSourceWarning();
QString cloudCourseWarning();

// The folder installed tutorials are written to, one folder each by id.
QString tutorialsDirectory();

// What an installed tutorial's folder records (.mitcad-tutorial-source.json):
// its source, the source's version it was installed at, its own version.
struct InstalledTutorial {
  QString id;
  QString folder;
  QString url;
  QString rev;
  QString version;
};
std::optional<InstalledTutorial> installedTutorial(const QString& root, const QString& id);

// What a tutorial's progress and the copies of its starting designs are kept
// by (mitcad#2680): its course and its id, so that two courses with a lesson
// of the same id never share them. "<id>" for a tutorial of MitCad's public
// repository, "_source/<hash of the repositoryKey>/<id>" for another
// source's, "_cloud/<course id>/<id>" for a lesson of a course from MitCad
// Cloud (a tutorial's id never starts with "_"). Usable as a settings key
// and as a relative path; empty without an id.
QString sourceTutorialKey(const QString& url, const QString& id);
QString cloudLessonKey(const QString& course, const QString& lesson);
// The key of the tutorial installed in `folder` of the store `root`: a
// course's lesson by where it is, a source's tutorial by what MitCad
// recorded of its source (one without a record is never taken for the public
// repository's).
QString tutorialKey(const QString& root, const QString& folder);
// Where the starting designs of the tutorial `key` are copied to be worked
// on: the local data folder's tutorial-designs/<key>
// (MITCAD_TUTORIALS_WORK_DIR for tests).
QString tutorialDesignsFolder(const QString& key);

// Dotted version numbers compared ("0.9" < "0.10.1"): <0, 0 or >0. A part
// that is no number counts as 0.
int compareVersions(const QString& a, const QString& b);

// A tutorial's progress as its pages report it (mitcad#2346, the bridge's
// set_progress, docs/tutorials.md): not started, in progress at a step of
// how many (when the page says), or done. Kept per tutorial by its key
// (sourceTutorialKey, cloudLessonKey) in the settings
// (tutorials/progress/<key>), so that the Start page's card shows it and the
// tutorial can be continued where it was left.
struct TutorialProgress {
  enum class State { NotStarted, InProgress, Done };
  State state = State::NotStarted;
  int step = 0;  // the step the user is at, from 1; 0 when the page gave none
  int steps = 0; // how many steps there are; 0 when the page gave none

  // {"state": "not_started|in_progress|done", "step", "steps"}: the
  // bridge's state().progress.
  QJsonObject toJson() const;
  // The log's words: "not started", "in progress (step 3 of 8)", "in
  // progress", "done".
  QString words() const;
  bool operator==(const TutorialProgress& other) const {
    return state == other.state && step == other.step && steps == other.steps;
  }
};
TutorialProgress loadTutorialProgress(const QString& key);
void saveTutorialProgress(const QString& key, const TutorialProgress& progress);
// Not started again (Start Over, Start Again).
void forgetTutorialProgress(const QString& key);
// The progress MitCad 0.95 and earlier kept by the tutorial's id alone, moved
// once per profile to the keys above, before any is read: to the key of each
// tutorial of that id installed in the store `root` (they shared it), one
// with progress of its own left as it is. The public repository's key is the
// id still. Returns how many tutorials were given theirs.
int keepEarlierTutorialProgress(const QString& root);
// set_progress's arguments: {"step": n, "steps": m} (1 <= n <= m; "steps"
// may be left out) or {"done": true}. False with the reason when they are
// none of these.
bool tutorialProgressFromCall(const QJsonObject& args, TutorialProgress* progress, QString* error);

// A tutorial as the Start page lists it (tutorials/TutorialChoice.hpp): its
// source's URL and name, the source's version (tutorial_list's rev) and its
// manifest; or a lesson of a course from MitCad Cloud.
struct ListedTutorial {
  QString url;
  QString source;
  QString rev;
  QJsonObject tutorial;
  // A lesson of a course from MitCad Cloud (mitcad#2401,
  // cloud/CloudCourses.hpp): its installed folder and first page, its
  // course's id and who it is by in words ("By Ada, from MitCad Cloud at
  // host"); all empty for a source's tutorial.
  QString folder;
  QString page;
  QString course;
  QString from;
  QString id() const;
  QString language() const;
  // What its progress is kept by (cloudLessonKey, sourceTutorialKey).
  QString key() const;
};
// tutorial_list's `sources`, their tutorials in the recommended order: the
// sources in the order of `configured` (the settings' sources; one not
// there last), each source's tutorials as the model sorted them (by their
// "order", then by title). A tutorial id listed by an earlier source is
// left out.
QList<ListedTutorial> listedTutorials(const QJsonArray& sources, const QStringList& configured);
// The tutorials' languages by their base ("pt" for "pt-BR"), in lower case,
// each once, sorted.
QStringList tutorialLanguages(const QList<ListedTutorial>& tutorials);
// The language the list shows first: the base of `interface` (the UI's)
// when one of `languages` is it, else "" (all of them).
QString defaultTutorialLanguage(const QStringList& languages, const QString& interface);
// Whether `language` ("" for any) is the tutorial's language or its base.
bool tutorialInLanguage(const QString& tutorialLanguage, const QString& language);

// What a tutorial's page may do, as every page is someone else's
// (mitcad#2615, docs/tutorials.md "What a page cannot do"):
// Whether `relative` (open_design's path) is one of the manifest's
// "designs" (the same path once cleaned: "./designs/a.mitcad" is
// "designs/a.mitcad").
bool tutorialListsDesign(const QJsonObject& manifest, const QString& relative);
// A source's name as the tutorial pane shows it: a repository's host and
// path ("github.com/mitcad/tutorials"), a folder's own name; empty for none.
QString tutorialSourceName(const QString& url);
// Whether `url` is the public repository of tutorials (kPublicTutorials),
// in any form of its address.
bool tutorialFromPublicSource(const QString& url);
// Whether a guide step of a tutorial from another source may not show or
// allow the command `id`: one that sends the design or data out of MitCad,
// changes MitCad's settings or account, or runs code (export, publish,
// cloud, feedback, account, settings and preferences, orders, sync and
// remote designs, scripts and macros, quitting).
bool guideCommandOutward(const QString& id);
// Whether `folder` is inside the store's courses from MitCad Cloud
// (`<root>/_cloud/`, mitcad#2401): such a lesson is never taken for a
// source's tutorial, whatever files its course's package brought.
bool tutorialInCloudStore(const QString& root, const QString& folder);

} // namespace mitcad
