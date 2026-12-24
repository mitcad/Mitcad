// SPDX-License-Identifier: MIT
// The in-app tutorials' sources (mitcad#2012, tutorials/TutorialSources):
// the public repository by default, sources added once per repository and
// read back, an installed tutorial's record of where it came from, the
// versions a tutorial's oldest MitCad is compared by; a tutorial's progress
// and the Start page's list of tutorials (mitcad#2346).
#include "UnitTests.hpp"
#include "tutorials/TutorialSources.hpp"

#include <cstdio>
#include <utility>

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonObject>
#include <QSet>
#include <QSettings>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "tutorial_sources.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

void settingsTests() {
  QSettings().remove(QStringLiteral("tutorials/sources"));
  TutorialSettings settings = TutorialSettings::load();
  CHECK(settings.sources == QStringList{QString::fromLatin1(kPublicTutorials)});
  CHECK(settings.add(QStringLiteral("/courses/own")));
  // Another form of a listed repository's URL is the same source.
  CHECK(!settings.add(QStringLiteral("https://www.github.com/mitcad/tutorials")));
  CHECK(!settings.add(QStringLiteral("  ")));
  settings.save();
  const TutorialSettings loaded = TutorialSettings::load();
  CHECK(loaded.sources == (QStringList{QString::fromLatin1(kPublicTutorials), QStringLiteral("/courses/own")}));
  // All removed stays empty: no default comes back.
  TutorialSettings none = loaded;
  CHECK(none.remove(QString::fromLatin1(kPublicTutorials)));
  CHECK(none.remove(QStringLiteral("/courses/own")));
  CHECK(!none.remove(QStringLiteral("/courses/own")));
  none.save();
  CHECK(TutorialSettings::load().sources.isEmpty());
}

void installedTests() {
  QTemporaryDir root;
  CHECK(root.isValid());
  CHECK(!installedTutorial(root.path(), QStringLiteral("sketch-extrude")));
  CHECK(QDir(root.path()).mkpath(QStringLiteral("sketch-extrude")));
  QFile mark(QDir(root.path()).filePath(QStringLiteral("sketch-extrude/.mitcad-tutorial-source.json")));
  CHECK(mark.open(QIODevice::WriteOnly));
  mark.write(R"({"url": "/courses/own", "rev": "0123abcd", "version": "1.2"})");
  mark.close();
  const std::optional<InstalledTutorial> installed = installedTutorial(root.path(), QStringLiteral("sketch-extrude"));
  CHECK(installed && installed->url == QStringLiteral("/courses/own") && installed->rev == QStringLiteral("0123abcd") &&
        installed->version == QStringLiteral("1.2"));
}

void versionTests() {
  CHECK(compareVersions(QStringLiteral("0.9"), QStringLiteral("0.10.1")) < 0);
  CHECK(compareVersions(QStringLiteral("0.68.0"), QStringLiteral("0.68")) == 0);
  CHECK(compareVersions(QStringLiteral("0.68.0-rc1"), QStringLiteral("0.68.0")) == 0);
  CHECK(compareVersions(QStringLiteral("1.0"), QStringLiteral("0.99.9")) > 0);
}

// A tutorial's progress (mitcad#2346): none at first, a step of how many
// read back, done, forgotten; the bridge's set_progress arguments taken or
// refused; the log's words.
void progressTests() {
  const QString id = QStringLiteral("sketch-extrude");
  forgetTutorialProgress(id);
  CHECK(loadTutorialProgress(id).state == TutorialProgress::State::NotStarted);
  CHECK(loadTutorialProgress(id).words() == QStringLiteral("not started"));
  TutorialProgress progress;
  QString error;
  CHECK(tutorialProgressFromCall(QJsonObject{{QStringLiteral("step"), 3}, {QStringLiteral("steps"), 8}}, &progress,
                                 &error));
  CHECK(progress.state == TutorialProgress::State::InProgress && progress.step == 3 && progress.steps == 8);
  saveTutorialProgress(id, progress);
  CHECK(loadTutorialProgress(id) == progress);
  CHECK(loadTutorialProgress(id).words() == QStringLiteral("in progress (step 3 of 8)"));
  CHECK(loadTutorialProgress(id).toJson() == (QJsonObject{{QStringLiteral("state"), QStringLiteral("in_progress")},
                                                          {QStringLiteral("step"), 3},
                                                          {QStringLiteral("steps"), 8}}));
  // Another tutorial's progress is its own.
  CHECK(loadTutorialProgress(QStringLiteral("other")).state == TutorialProgress::State::NotStarted);
  // A step without the count.
  CHECK(tutorialProgressFromCall(QJsonObject{{QStringLiteral("step"), 2}}, &progress, &error));
  CHECK(progress.words() == QStringLiteral("in progress (step 2)"));
  CHECK(tutorialProgressFromCall(QJsonObject{{QStringLiteral("done"), true}}, &progress, &error));
  saveTutorialProgress(id, progress);
  CHECK(loadTutorialProgress(id).state == TutorialProgress::State::Done);
  CHECK(loadTutorialProgress(id).words() == QStringLiteral("done"));
  forgetTutorialProgress(id);
  CHECK(loadTutorialProgress(id).state == TutorialProgress::State::NotStarted);
  // Wrong arguments: no step, step 0, past the count, not whole.
  for (const QJsonObject& wrong :
       {QJsonObject{}, QJsonObject{{QStringLiteral("step"), 0}},
        QJsonObject{{QStringLiteral("step"), 9}, {QStringLiteral("steps"), 8}},
        QJsonObject{{QStringLiteral("step"), 2.5}}, QJsonObject{{QStringLiteral("step"), QStringLiteral("3")}},
        QJsonObject{{QStringLiteral("done"), false}}}) {
    error.clear();
    CHECK(!tutorialProgressFromCall(wrong, &progress, &error));
    CHECK(!error.isEmpty());
  }
}

// Two courses with a lesson of the same id (mitcad#2680): each has its own
// progress and its own folder for the copies of its starting designs, by
// where MitCad installed it and as its card finds it; so have a source's
// tutorial and the public repository's of that id.
void courseKeyTests() {
  QTemporaryDir store;
  CHECK(store.isValid());
  const QDir root(store.path());
  const auto install = [&root](const QString& folder, const QByteArray& source) {
    CHECK(root.mkpath(folder));
    if (!source.isEmpty()) {
      QFile mark(root.filePath(folder + QStringLiteral("/.mitcad-tutorial-source.json")));
      CHECK(mark.open(QIODevice::WriteOnly));
      mark.write(source);
    }
    return root.filePath(folder);
  };
  const QByteArray fromPublic = R"({"url": "https://github.com/mitcad/tutorials.git", "rev": "0123"})";
  const QString id = QStringLiteral("first-sketch");
  const QStringList folders{
      install(QStringLiteral("_cloud/course-one/tutorials/first-sketch"), QByteArray()),
      // A record its package brings along does not make a lesson another's.
      install(QStringLiteral("_cloud/course-two/tutorials/first-sketch"), fromPublic),
      install(QStringLiteral("own/first-sketch"), R"({"url": "/courses/own", "rev": "0123"})"),
      install(QStringLiteral("first-sketch"), fromPublic),
      install(QStringLiteral("unknown/first-sketch"), QByteArray())};
  QStringList keys;
  for (const QString& folder : folders) {
    keys << tutorialKey(store.path(), folder);
  }
  CHECK(QSet<QString>(keys.cbegin(), keys.cend()).size() == keys.size());
  // The public repository's tutorials keep the progress recorded before.
  CHECK(keys.at(3) == id);

  // The card finds the same key as the open tutorial.
  ListedTutorial listed;
  listed.tutorial = QJsonObject{{QStringLiteral("id"), id}};
  listed.course = QStringLiteral("course-one");
  CHECK(listed.key() == keys.at(0));
  listed.course = QStringLiteral("course-two");
  CHECK(listed.key() == keys.at(1));
  listed.course.clear();
  listed.url = QStringLiteral("/courses/own/");
  CHECK(listed.key() == keys.at(2));
  listed.url = QStringLiteral("https://www.github.com/mitcad/tutorials");
  CHECK(listed.key() == keys.at(3));

  // Progress: each its own, forgotten alone.
  for (int i = 0; i < keys.size(); ++i) {
    TutorialProgress progress;
    progress.state = TutorialProgress::State::InProgress;
    progress.step = i + 1;
    progress.steps = 8;
    saveTutorialProgress(keys.at(i), progress);
  }
  for (int i = 0; i < keys.size(); ++i) {
    CHECK(loadTutorialProgress(keys.at(i)).step == i + 1);
  }
  forgetTutorialProgress(keys.at(0));
  CHECK(loadTutorialProgress(keys.at(0)).state == TutorialProgress::State::NotStarted);
  for (int i = 1; i < keys.size(); ++i) {
    CHECK(loadTutorialProgress(keys.at(i)).step == i + 1);
    forgetTutorialProgress(keys.at(i));
  }

  // Starting designs: a folder each, inside the tutorials' designs folder.
  const bool given = qEnvironmentVariableIsSet("MITCAD_TUTORIALS_WORK_DIR");
  const QByteArray before = qgetenv("MITCAD_TUTORIALS_WORK_DIR");
  const QString work = root.filePath(QStringLiteral("work"));
  qputenv("MITCAD_TUTORIALS_WORK_DIR", work.toUtf8());
  QSet<QString> designs;
  for (const QString& key : std::as_const(keys)) {
    const QString folder = tutorialDesignsFolder(key);
    CHECK(folder.startsWith(work + QLatin1Char('/')) && QDir::cleanPath(folder) == folder);
    designs << folder;
  }
  CHECK(designs.size() == keys.size());
  if (given) {
    qputenv("MITCAD_TUTORIALS_WORK_DIR", before);
  } else {
    qunsetenv("MITCAD_TUTORIALS_WORK_DIR");
  }
}

// Progress saved by 0.95 (mitcad#2346: by the id alone) is found by the
// cards of this version (mitcad#2680: by course and id): the public
// repository's, another source's and a MitCad Cloud lesson's; once, so that
// later progress is never taken for an earlier version's.
void earlierProgressTests() {
  QTemporaryDir store;
  CHECK(store.isValid());
  const QDir root(store.path());
  const auto install = [&root](const QString& id, const QByteArray& url) {
    CHECK(root.mkpath(id));
    QFile mark(root.filePath(id + QStringLiteral("/.mitcad-tutorial-source.json")));
    CHECK(mark.open(QIODevice::WriteOnly));
    mark.write("{\"url\": \"" + url + "\", \"rev\": \"0123\"}");
  };
  install(QStringLiteral("sketch-extrude"), "https://github.com/mitcad/tutorials.git");
  install(QStringLiteral("own-lesson"), "/courses/own");
  install(QStringLiteral("own-again"), "/courses/own");
  CHECK(root.mkpath(QStringLiteral("_cloud/course-one/tutorials/cloud-lesson")));
  const auto card = [](const char* url, const char* course, const char* id) {
    ListedTutorial listed;
    listed.url = QLatin1String(url);
    listed.course = QLatin1String(course);
    listed.tutorial = QJsonObject{{QStringLiteral("id"), QLatin1String(id)}};
    return listed.key();
  };
  const QString fromPublic = card("https://github.com/mitcad/tutorials", "", "sketch-extrude");
  const QString own = card("/courses/own", "", "own-lesson");
  const QString again = card("/courses/own", "", "own-again");
  const QString lesson = card("", "course-one", "cloud-lesson");

  // As 0.95 wrote it.
  QSettings().remove(QStringLiteral("tutorials/progress"));
  QSettings().remove(QStringLiteral("tutorials/progress_per_course"));
  const auto earlier = [](const char* id, const char* progress) {
    QSettings().setValue(QStringLiteral("tutorials/progress/") + QLatin1String(id), QString::fromLatin1(progress));
  };
  earlier("sketch-extrude", R"({"state":"done"})");
  earlier("own-lesson", R"({"state":"done"})");
  earlier("own-again", R"({"state":"done"})");
  earlier("cloud-lesson", R"({"state":"in_progress","step":3,"steps":8})");
  earlier("not-installed", R"({"state":"done"})");
  // This version's own progress wins.
  TutorialProgress second;
  second.state = TutorialProgress::State::InProgress;
  second.step = 2;
  saveTutorialProgress(again, second);

  CHECK(keepEarlierTutorialProgress(store.path()) == 2);
  CHECK(loadTutorialProgress(fromPublic).state == TutorialProgress::State::Done);
  CHECK(loadTutorialProgress(own).state == TutorialProgress::State::Done);
  CHECK(loadTutorialProgress(again) == second);
  CHECK(loadTutorialProgress(lesson).words() == QStringLiteral("in progress (step 3 of 8)"));
  CHECK(loadTutorialProgress(QStringLiteral("not-installed")).state == TutorialProgress::State::Done);
  // Not the public repository's tutorial of that id.
  CHECK(loadTutorialProgress(QStringLiteral("own-lesson")).state == TutorialProgress::State::NotStarted);
  CHECK(loadTutorialProgress(QStringLiteral("cloud-lesson")).state == TutorialProgress::State::NotStarted);

  // Once: progress of the public repository's tutorial stays its own when
  // another source's of that id is installed over it.
  forgetTutorialProgress(own);
  earlier("own-lesson", R"({"state":"done"})");
  CHECK(keepEarlierTutorialProgress(store.path()) == 0);
  CHECK(loadTutorialProgress(own).state == TutorialProgress::State::NotStarted);
  CHECK(loadTutorialProgress(QStringLiteral("own-lesson")).state == TutorialProgress::State::Done);
  QSettings().remove(QStringLiteral("tutorials/progress"));
}

// The Start page's list (mitcad#2346): the sources in the settings' order,
// each source's tutorials as the model ordered them, one tutorial per id;
// the languages by their base; the UI's language first when a tutorial is
// in it, else all.
void listingTests() {
  const auto tutorial = [](const char* id, const char* language) {
    return QJsonObject{{QStringLiteral("id"), QLatin1String(id)}, {QStringLiteral("language"), QLatin1String(language)}};
  };
  const QJsonArray sources{
      QJsonObject{{QStringLiteral("url"), QStringLiteral("/courses/own")},
                  {QStringLiteral("name"), QStringLiteral("Own")},
                  {QStringLiteral("rev"), QStringLiteral("0123")},
                  {QStringLiteral("tutorials"), QJsonArray{tutorial("own-first", "fi"), tutorial("shared", "fi")}}},
      QJsonObject{{QStringLiteral("url"), QStringLiteral("https://github.com/mitcad/tutorials.git")},
                  {QStringLiteral("name"), QStringLiteral("MitCad tutorials")},
                  {QStringLiteral("rev"), QStringLiteral("4567")},
                  {QStringLiteral("tutorials"),
                   QJsonArray{tutorial("part-one", "en"), tutorial("part-two", "pt-BR"), tutorial("shared", "en")}}}};
  const QList<ListedTutorial> listed = listedTutorials(
      sources, {QStringLiteral("https://www.github.com/mitcad/tutorials"), QStringLiteral("/courses/own")});
  QStringList ids;
  for (const ListedTutorial& entry : listed) {
    ids << entry.id();
  }
  CHECK(ids == (QStringList{QStringLiteral("part-one"), QStringLiteral("part-two"), QStringLiteral("shared"),
                            QStringLiteral("own-first")}));
  CHECK(listed.at(0).source == QStringLiteral("MitCad tutorials") && listed.at(0).rev == QStringLiteral("4567"));
  CHECK(listed.at(3).url == QStringLiteral("/courses/own"));
  const QStringList languages = tutorialLanguages(listed);
  CHECK(languages == (QStringList{QStringLiteral("en"), QStringLiteral("fi"), QStringLiteral("pt")}));
  CHECK(defaultTutorialLanguage(languages, QStringLiteral("fi")) == QStringLiteral("fi"));
  CHECK(defaultTutorialLanguage(languages, QStringLiteral("pt-BR")) == QStringLiteral("pt"));
  CHECK(defaultTutorialLanguage(languages, QStringLiteral("sv")).isEmpty());
  CHECK(tutorialInLanguage(QStringLiteral("pt-BR"), QStringLiteral("pt")));
  CHECK(tutorialInLanguage(QStringLiteral("en"), QString()));
  CHECK(!tutorialInLanguage(QStringLiteral("en"), QStringLiteral("fi")));
}

// What a tutorial's page may do (mitcad#2615): open only the starting
// designs its manifest lists, show where it comes from, and, from another
// source than the public repository, show no outward command.
void pageRuleTests() {
  const QJsonObject manifest{{QStringLiteral("designs"),
                              QJsonArray{QStringLiteral("designs/start.mitcad"), QStringLiteral("./designs/b.mitcad")}}};
  CHECK(tutorialListsDesign(manifest, QStringLiteral("designs/start.mitcad")));
  CHECK(tutorialListsDesign(manifest, QStringLiteral("designs/./start.mitcad")));
  CHECK(tutorialListsDesign(manifest, QStringLiteral("designs/b.mitcad")));
  CHECK(!tutorialListsDesign(manifest, QStringLiteral("designs/other.mitcad")));
  CHECK(!tutorialListsDesign(manifest, QStringLiteral("../designs/start.mitcad")));
  CHECK(!tutorialListsDesign(manifest, QString()));
  CHECK(!tutorialListsDesign(QJsonObject(), QStringLiteral("designs/start.mitcad")));

  CHECK(tutorialSourceName(QString::fromLatin1(kPublicTutorials)) == QStringLiteral("github.com/mitcad/tutorials"));
  CHECK(tutorialSourceName(QStringLiteral("https://user@example.com/courses/cad.git/")) ==
        QStringLiteral("example.com/courses/cad"));
  CHECK(tutorialSourceName(QStringLiteral("/home/someone/courses/own/")) == QStringLiteral("own"));
  CHECK(tutorialSourceName(QStringLiteral("C:\\courses\\own.git")) == QStringLiteral("own"));
  CHECK(tutorialSourceName(QString()).isEmpty());

  CHECK(tutorialFromPublicSource(QString::fromLatin1(kPublicTutorials)));
  CHECK(tutorialFromPublicSource(QStringLiteral("https://github.com/mitcad/tutorials")));
  CHECK(!tutorialFromPublicSource(QStringLiteral("https://github.com/someone/tutorials.git")));
  CHECK(!tutorialFromPublicSource(QStringLiteral("/home/someone/courses/own")));
  CHECK(!tutorialFromPublicSource(QString()));

  for (const char* outward : {"file.export", "file.export_drawing", "view.export_snapshot", "cloud.publish",
                              "help.send_feedback", "tools.preferences", "tools.run_script", "tools.macro_record",
                              "file.sync", "file.open_remote", "file.quit", "insert.component_web", "make.print3d",
                              "tools.publish_library", "settings.ini"}) {
    CHECK(guideCommandOutward(QString::fromLatin1(outward)));
  }
  for (const char* inside : {"sketch.create", "sketch.rectangle", "solid.extrude", "solid.box", "view.home",
                             "file.close", "file.design_properties", "help.leave_tutorial", "sketch.delete",
                             "inspect.print_analysis"}) {
    CHECK(!guideCommandOutward(QString::fromLatin1(inside)));
  }

  // A lesson of a course from MitCad Cloud is told apart by where it is
  // (mitcad#2401's `_cloud/<course>/tutorials/<lesson>`), never by a record
  // its package could bring along.
  QTemporaryDir store;
  CHECK(store.isValid());
  CHECK(QDir(store.path()).mkpath(QStringLiteral("_cloud/course/tutorials/lesson")));
  CHECK(QDir(store.path()).mkpath(QStringLiteral("sketch-extrude")));
  CHECK(tutorialInCloudStore(store.path(), QDir(store.path()).filePath(QStringLiteral("_cloud/course/tutorials/lesson"))));
  CHECK(!tutorialInCloudStore(store.path(), QDir(store.path()).filePath(QStringLiteral("sketch-extrude"))));
  CHECK(!tutorialInCloudStore(store.path(), QDir(store.path()).filePath(QStringLiteral("_cloud"))));
  CHECK(!tutorialInCloudStore(store.path(), QDir(store.path()).filePath(QStringLiteral("missing"))));
}

} // namespace

int tutorialSourcesTests() {
  failures = 0;
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("tutorial_sources"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  settingsTests();
  installedTests();
  versionTests();
  progressTests();
  courseKeyTests();
  earlierProgressTests();
  listingTests();
  pageRuleTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(tutorialSourcesTests);
