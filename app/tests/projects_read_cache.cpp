// SPDX-License-Identifier: MIT
// The projects as the last reads found them (mitcad#5090,
// projects/ProjectsReadCache.hpp), what the project picker shows before its
// own read ends: nothing before a read; the known projects in their order,
// then the projects folder's by name, only those read before; a newer
// entry replacing an older one; hidden projects and those of other folders
// left out; an answer with an error not remembered.
#include "UnitTests.hpp"
#include "projects/ProjectsReadCache.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "projects_read_cache.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// An entry as readProjects gives it: its root, `known`, and a tree whose
// `marker` tells which read it came from.
QJsonObject entry(const QString& root, bool known, const QString& marker) {
  return {{QStringLiteral("root"), root},
          {QStringLiteral("known"), known},
          {QStringLiteral("tree"), QJsonObject{{QStringLiteral("marker"), marker}}}};
}

QJsonObject answerOf(const QJsonArray& projects) { return {{QStringLiteral("projects"), projects}}; }

// The roots of an answer, in order.
QStringList rootsOf(const QJsonObject& answer) {
  QStringList roots;
  for (const QJsonValue& value : answer.value(QStringLiteral("projects")).toArray()) {
    roots << value.toObject().value(QStringLiteral("root")).toString();
  }
  return roots;
}

QJsonObject entryOf(const QJsonObject& answer, const QString& root) {
  for (const QJsonValue& value : answer.value(QStringLiteral("projects")).toArray()) {
    if (value.toObject().value(QStringLiteral("root")).toString() == root) {
      return value.toObject();
    }
  }
  return {};
}

QString markerOf(const QJsonObject& answer, const QString& root) {
  return entryOf(answer, root).value(QStringLiteral("tree")).toObject().value(QStringLiteral("marker")).toString();
}

void cacheTests() {
  forgetProjectsRead();
  const QString folder = QStringLiteral("/home/ada/Documents/MitCad");
  const QString shop = folder + QStringLiteral("/Shop");
  const QString yard = folder + QStringLiteral("/yard");
  const QString attic = folder + QStringLiteral("/Attic");
  const QString robot = QStringLiteral("/work/Robot arm");
  const QString elsewhere = QStringLiteral("/work/other/Gear");

  // Nothing read yet: nothing to show ("Reading the projects…").
  const QJsonObject none = projectsReadBefore({robot}, folder, {});
  CHECK(none.contains(QStringLiteral("projects")));
  CHECK(rootsOf(none).isEmpty());

  // The Projects panel's read: the open project only.
  rememberProjectsRead(answerOf({entry(robot, true, QStringLiteral("panel"))}));
  QJsonObject shown = projectsReadBefore({robot, QStringLiteral("/work/Unread")}, folder, {});
  CHECK(rootsOf(shown) == QStringList{robot});
  CHECK(markerOf(shown, robot) == QStringLiteral("panel"));

  // A whole read (the picker's): the known projects, the folder's.
  rememberProjectsRead(answerOf({entry(robot, true, QStringLiteral("picker")), entry(attic, false, QStringLiteral("picker")),
                                 entry(shop, false, QStringLiteral("picker")), entry(yard, false, QStringLiteral("picker")),
                                 entry(elsewhere, true, QStringLiteral("picker"))}));
  shown = projectsReadBefore({robot}, folder, {});
  // The known first, then the folder's by name (case aside); a project of
  // another folder that is not known is not listed.
  CHECK(rootsOf(shown) == (QStringList{robot, attic, shop, yard}));
  CHECK(markerOf(shown, robot) == QStringLiteral("picker"));
  CHECK(entryOf(shown, robot).value(QStringLiteral("known")).toBool());
  CHECK(!entryOf(shown, shop).value(QStringLiteral("known")).toBool());

  // Known now: listed among the known, with known true, and once.
  shown = projectsReadBefore({shop, robot}, folder, {});
  CHECK(rootsOf(shown) == (QStringList{shop, robot, attic, yard}));
  CHECK(entryOf(shown, shop).value(QStringLiteral("known")).toBool());

  // Hidden (Remove from List): not listed from the folder.
  shown = projectsReadBefore({robot}, folder, {yard});
  CHECK(rootsOf(shown) == (QStringList{robot, attic, shop}));

  // No projects folder: the known ones only; the same root given twice
  // (another spelling) listed once.
  shown = projectsReadBefore({robot, robot + QStringLiteral("/"), elsewhere}, QString(), {});
  CHECK(rootsOf(shown) == (QStringList{robot, elsewhere}));

  // A newer read replaces an entry; an answer with an error changes
  // nothing.
  rememberProjectsRead(answerOf({entry(shop, false, QStringLiteral("newer"))}));
  rememberProjectsRead({{QStringLiteral("error"), QJsonObject{{QStringLiteral("message"), QStringLiteral("no")}}},
                        {QStringLiteral("projects"), QJsonArray{entry(shop, false, QStringLiteral("failed"))}}});
  shown = projectsReadBefore({}, folder, {});
  CHECK(markerOf(shown, shop) == QStringLiteral("newer"));
  CHECK(markerOf(shown, attic) == QStringLiteral("picker"));

  forgetProjectsRead();
  CHECK(rootsOf(projectsReadBefore({robot}, folder, {})).isEmpty());
}

} // namespace

int projectsReadCacheTests() {
  failures = 0;
  cacheTests();
  return failures;
}
MITCAD_UNIT_TEST(projectsReadCacheTests);
