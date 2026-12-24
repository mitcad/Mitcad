// SPDX-License-Identifier: MIT
// The library sources' settings (mitcad#576): the defaults, Auto-update kept
// with a source and read back, settings written before the key existed
// (Auto-update off), the sources a start-up fetch takes, added sources, the
// community index of the earlier defaults dropped from saved sources
// (mitcad#4070), a Community library's address dropped and never added
// (mitcad#6099), Use the installed git program (mitcad#1224), and one
// repository's URL forms as one source (mitcad#1436).
#include "UnitTests.hpp"
#include "files/Libraries.hpp"

#include <cstdio>

#include <QByteArray>
#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "library_settings.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const QString kKey = QStringLiteral("libraries/sources");

QString text(const char* value) { return QString::fromLatin1(value); }

void defaultsTests() {
  using namespace mitcad;
  // Nothing saved: the default sources, on, and no Auto-update (no test and
  // no new installation fetches without being asked).
  const LibrarySettings settings = LibrarySettings::load();
  // The parts library alone: the community index went (mitcad#4070).
  CHECK(settings.sources.size() == 1);
  for (const LibrarySource& source : settings.sources) {
    CHECK(source.enabled && !source.autoUpdate);
    CHECK(repositoryKey(source.url) != repositoryKey(retiredCommunityIndex()));
  }
  CHECK(settings.autoUpdateUrls().isEmpty());
  CHECK(settings.enabledUrls() == QStringList{QStringLiteral("https://github.com/mitcad/parts.git")});
}

void roundTripTests() {
  using namespace mitcad;
  LibrarySettings settings;
  settings.sources = {{text("https://example.invalid/a.git"), true, true},
                      {text("https://example.invalid/b.git"), true, false},
                      {text("/folder/c"), false, true},
                      {text("https://example.invalid/d.git"), false, false},
                      {text("ssh://git@example.invalid/e.git"), true, true}};
  settings.save();

  // The key is written for every source.
  const QJsonArray raw = QJsonDocument::fromJson(QSettings().value(kKey).toByteArray()).array();
  CHECK(raw.size() == 5);
  for (const QJsonValue& value : raw) {
    CHECK(value.toObject().contains(QStringLiteral("autoUpdate")));
  }

  const LibrarySettings back = LibrarySettings::load();
  CHECK(back.sources.size() == 5);
  if (back.sources.size() == 5) {
    for (int i = 0; i < 5; ++i) {
      CHECK(back.sources[i].url == settings.sources[i].url);
      CHECK(back.sources[i].enabled == settings.sources[i].enabled);
      CHECK(back.sources[i].autoUpdate == settings.sources[i].autoUpdate);
    }
  }
  // Only the sources that are on and have Auto-update, in order: a source
  // that is off keeps its Auto-update but is not fetched.
  CHECK(back.autoUpdateUrls() ==
        QStringList({text("https://example.invalid/a.git"), text("ssh://git@example.invalid/e.git")}));
  CHECK(back.enabledUrls().size() == 3);

  // A change of one source is kept and the others stay.
  LibrarySettings changed = back;
  changed.sources[1].autoUpdate = true;
  changed.sources[0].autoUpdate = false;
  changed.save();
  const LibrarySettings again = LibrarySettings::load();
  CHECK(again.autoUpdateUrls() ==
        QStringList({text("https://example.invalid/b.git"), text("ssh://git@example.invalid/e.git")}));
  CHECK(again.sources[2].autoUpdate && !again.sources[2].enabled);
}

void oldSettingsTests() {
  using namespace mitcad;
  // Settings from before Auto-update: url and enabled only, and an entry
  // without even enabled (on, as before).
  const QByteArray old =
      "[{\"url\":\"https://example.invalid/a.git\",\"enabled\":true},"
      "{\"url\":\"https://example.invalid/b.git\",\"enabled\":false},"
      "{\"url\":\"  https://example.invalid/c.git \"},"
      "{\"url\":\"\",\"enabled\":true}]";
  QSettings().setValue(kKey, old);
  const LibrarySettings settings = LibrarySettings::load();
  CHECK(settings.sources.size() == 3); // the entry without a URL is dropped
  if (settings.sources.size() == 3) {
    CHECK(settings.sources[0].enabled && !settings.sources[0].autoUpdate);
    CHECK(!settings.sources[1].enabled && !settings.sources[1].autoUpdate);
    CHECK(settings.sources[2].enabled && !settings.sources[2].autoUpdate);
    CHECK(settings.sources[2].url == QStringLiteral("https://example.invalid/c.git"));
  }
  CHECK(settings.autoUpdateUrls().isEmpty());

  // Saved again, the key is there, still off.
  settings.save();
  const LibrarySettings kept = LibrarySettings::load();
  CHECK(kept.sources.size() == 3 && kept.autoUpdateUrls().isEmpty());
  const QJsonArray raw = QJsonDocument::fromJson(QSettings().value(kKey).toByteArray()).array();
  CHECK(!raw.isEmpty() && raw.first().toObject().value(QStringLiteral("autoUpdate")).isBool());
  CHECK(!raw.first().toObject().value(QStringLiteral("autoUpdate")).toBool(true));

  // A value that is not a list gives no sources, not a crash.
  QSettings().setValue(kKey, QByteArray("not json"));
  CHECK(LibrarySettings::load().sources.isEmpty());
}

void addTests() {
  using namespace mitcad;
  LibrarySettings settings;
  CHECK(settings.add(text(" https://example.invalid/new.git ")));
  CHECK(!settings.add(text("https://example.invalid/new.git")));
  CHECK(settings.sources.size() == 1);
  // A new source is on and does not fetch by itself.
  CHECK(settings.sources.first().enabled && !settings.sources.first().autoUpdate);
  CHECK(settings.autoUpdateUrls().isEmpty());
  CHECK(settings.sources.first().url == QStringLiteral("https://example.invalid/new.git"));

  CHECK(normalLibraryUrl(text(" /folder/library// ")) == QStringLiteral("/folder/library"));
  CHECK(normalLibraryUrl(text("https://example.invalid/a.git")) == QStringLiteral("https://example.invalid/a.git"));
}

// The community index of the earlier defaults (mitcad#4070): saved sources
// drop it once, in any form of its URL, and the list is written back
// without it; the other sources keep their order and their switches.
void retiredIndexTests() {
  using namespace mitcad;
  const QByteArray saved =
      "[{\"url\":\"https://github.com/mitcad/parts.git\",\"enabled\":true,\"autoUpdate\":false},"
      "{\"url\":\"https://www.github.com/mitcad/community-index\",\"enabled\":false,\"autoUpdate\":false},"
      "{\"url\":\"https://example.invalid/own.git\",\"enabled\":true,\"autoUpdate\":true}]";
  QSettings().setValue(kKey, saved);
  const LibrarySettings settings = LibrarySettings::load();
  CHECK(settings.sources.size() == 2);
  if (settings.sources.size() == 2) {
    CHECK(settings.sources[0].url == QStringLiteral("https://github.com/mitcad/parts.git"));
    CHECK(settings.sources[1].url == QStringLiteral("https://example.invalid/own.git"));
    CHECK(settings.sources[1].enabled && settings.sources[1].autoUpdate);
  }
  // Written back: the next load has nothing to drop.
  const QJsonArray raw = QJsonDocument::fromJson(QSettings().value(kKey).toByteArray()).array();
  CHECK(raw.size() == 2);
  CHECK(LibrarySettings::load().sources.size() == 2);
  // Sources without it are not written again.
  const QByteArray other = "[{\"url\":\"https://example.invalid/a.git\",\"enabled\":true}]";
  QSettings().setValue(kKey, other);
  CHECK(LibrarySettings::load().sources.size() == 1);
  CHECK(QSettings().value(kKey).toByteArray() == other);
}

// A Community library's address (mitcad#6099) is no git repository: saved
// sources drop it, of the default service and of the one set in the
// preferences, and are written back without it; it is never added.
void communityLibraryTests() {
  using namespace mitcad;
  QSettings().setValue(text("cloud/service"), text("https://cloud.example.invalid"));
  const QByteArray saved =
      "[{\"url\":\"https://cloud.mitcad.org/libraries/pneumatic-cylinders\",\"enabled\":true},"
      "{\"url\":\"https://example.invalid/own.git\",\"enabled\":false,\"autoUpdate\":true},"
      "{\"url\":\"https://cloud.example.invalid/libraries/gridfinity/\",\"enabled\":true,\"autoUpdate\":true},"
      "{\"url\":\"https://example.invalid/libraries/gridfinity\",\"enabled\":true}]";
  QSettings().setValue(kKey, saved);
  LibrarySettings settings = LibrarySettings::load();
  CHECK(settings.sources.size() == 2);
  if (settings.sources.size() == 2) {
    CHECK(settings.sources[0].url == QStringLiteral("https://example.invalid/own.git"));
    CHECK(!settings.sources[0].enabled && settings.sources[0].autoUpdate);
    // Another host's folder of that name is a repository as any other.
    CHECK(settings.sources[1].url == QStringLiteral("https://example.invalid/libraries/gridfinity"));
  }
  CHECK(QJsonDocument::fromJson(QSettings().value(kKey).toByteArray()).array().size() == 2);

  CHECK(!settings.add(text(" https://cloud.example.invalid/libraries/gridfinity ")));
  CHECK(!settings.add(text("https://cloud.mitcad.org/libraries/gridfinity")));
  CHECK(settings.sources.size() == 2);
  QSettings().remove(text("cloud/service"));
}

// One repository, one source (mitcad#1436, GitHub mitcad/Mitcad#172): the
// URL forms of one repository have one key, as the model's
// repository_key, and Add takes no second form of a listed source; the
// log's text of the clones a picker read.
void repositoryTests() {
  using namespace mitcad;
  const QString parts = repositoryKey(text("https://github.com/mitcad/parts.git"));
  CHECK(parts == QStringLiteral("github.com/mitcad/parts"));
  for (const char* form : {"https://www.github.com/mitcad/parts.git", "https://github.com/mitcad/parts",
                           "https://github.com/mitcad/parts/", "https://github.com/mitcad/parts.git/",
                           " HTTPS://WWW.GitHub.com/mitcad/parts.git ", "http://github.com/mitcad/parts.git",
                           "https://user@github.com/mitcad/parts.git", "ssh://git@github.com/mitcad/parts.git",
                           "git@github.com:mitcad/parts.git"}) {
    if (repositoryKey(text(form)) != parts) {
      std::fprintf(stderr, "library_settings.cpp: %s: %s\n", form, qPrintable(repositoryKey(text(form))));
    }
    CHECK(repositoryKey(text(form)) == parts);
  }
  for (const char* other : {"https://github.com/mitcad/part.git", "https://www.github.com/mitcad/community-index.git",
                            "https://gitlab.com/mitcad/parts.git", "https://wwwgithub.com/mitcad/parts.git"}) {
    CHECK(repositoryKey(text(other)) != parts);
  }
  CHECK(repositoryKey(text("/srv/libraries/parts.git")) == repositoryKey(text("file:///srv/libraries/parts")));
  CHECK(repositoryKey(text("C:\\Libraries\\parts.git")) == repositoryKey(text("file:///C:/Libraries/parts")));
  CHECK(repositoryKey(text("C:\\Libraries\\parts")) == QStringLiteral("c:/libraries/parts"));

  // The default source, removed and added again as the www. form, is one
  // row; another form of it is not added beside it.
  LibrarySettings settings;
  settings.sources = defaultLibrarySources();
  settings.sources.removeFirst();
  CHECK(settings.add(text("https://www.github.com/mitcad/parts.git")));
  CHECK(!settings.add(text("https://github.com/mitcad/parts.git")));
  CHECK(!settings.add(text("https://github.com/mitcad/parts/")));
  CHECK(settings.sources.size() == 1);
  CHECK(settings.sameRepository(text("HTTPS://GITHUB.COM/mitcad/parts")) ==
        QStringLiteral("https://www.github.com/mitcad/parts.git"));
  CHECK(settings.sameRepository(text("https://github.com/mitcad/part.git")).isEmpty());

  // The log's text of a picker's clones.
  const QJsonObject answer = QJsonDocument::fromJson(QByteArray(R"json({"clones": {
    "read": [{"dir": "/data/libraries/parts-1a2b3c4d.git", "url": "https://github.com/mitcad/parts.git"}],
    "left_out": [{"dir": "/data/libraries/parts-5e6f7a8b.git", "url": "https://www.github.com/mitcad/parts.git",
                  "reason": "its source was removed"}]}})json")).object();
  CHECK(libraryClonesText(answer) ==
        QStringLiteral("https://github.com/mitcad/parts.git (parts-1a2b3c4d.git); left out: "
                       "https://www.github.com/mitcad/parts.git (parts-5e6f7a8b.git): its source was removed"));
  CHECK(libraryClonesText(QJsonObject()) == QStringLiteral("none"));
}

} // namespace

void useGitTests() {
  using namespace mitcad;
  // Use the installed git program (mitcad#1224): off by default, so that
  // https:// libraries are fetched without git; the fetch command says so.
  QSettings().remove(QStringLiteral("libraries/useGit"));
  CHECK(!LibrarySettings::load().useGit);
  const QJsonObject plain = libraryFetchCommand(text("https://example.invalid/a.git"));
  CHECK(plain.value(QStringLiteral("cmd")).toString() == QStringLiteral("library_fetch"));
  CHECK(plain.value(QStringLiteral("url")).toString() == QStringLiteral("https://example.invalid/a.git"));
  CHECK(!plain.contains(QStringLiteral("use_git")));

  // Turned on, it is kept with the sources and every fetch asks for git.
  LibrarySettings settings = LibrarySettings::load();
  settings.sources = {{text("ssh://git@example.invalid/e.git"), true, false}};
  settings.useGit = true;
  settings.save();
  const LibrarySettings back = LibrarySettings::load();
  CHECK(back.useGit && back.sources.size() == 1);
  CHECK(libraryFetchCommand(text("ssh://git@example.invalid/e.git")).value(QStringLiteral("use_git")).toBool());

  // A change of the sources keeps it; turned off, the key says off.
  LibrarySettings changed = back;
  CHECK(changed.add(text("https://example.invalid/f.git")));
  changed.save();
  CHECK(LibrarySettings::load().useGit);
  changed.useGit = false;
  changed.save();
  CHECK(!LibrarySettings::load().useGit);
  CHECK(!libraryFetchCommand(text("https://example.invalid/f.git")).contains(QStringLiteral("use_git")));
}

int librarySettingsTests() {
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("library_settings"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  CHECK(QSettings().fileName().startsWith(directory.path()));
  defaultsTests();
  roundTripTests();
  oldSettingsTests();
  addTests();
  retiredIndexTests();
  communityLibraryTests();
  repositoryTests();
  useGitTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(librarySettingsTests);
