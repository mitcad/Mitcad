// SPDX-License-Identifier: MIT
// Insert from Library's list with MitCad's Pro and Enterprise libraries
// (mitcad#7159, cloud/CommunityCatalogue.hpp): with the check box cleared no
// component of one is listed, neither of a library on this computer nor of
// the catalogue, and the groups' counts leave them out; selected, all of
// them are; while MitCad Cloud does not show them, those on this computer
// are listed as any other. A star stays on a component that is not listed.
// The level is that of the version the component's tile inserts.
#include "UnitTests.hpp"
#include "cloud/CloudLibraryData.hpp"
#include "cloud/CommunityCatalogue.hpp"
#include "library/PartFavourites.hpp"
#include "library/PartGroups.hpp"

#include <cstdio>
#include <utility>

#include <QByteArray>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "library_subscriber_list.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject json(const char* text) { return QJsonDocument::fromJson(QByteArray(text)).object(); }

// What the window lists: "library/component", the starred ones of them and
// the groups' counts.
struct Listed {
  QStringList components;
  QStringList starred;
  QHash<QString, int> groups;
};

Listed listedWith(const cloudlibrary::SubscriberLibraries& closed, const QList<cloudlibrary::Component>& installed,
                  const cloudlibrary::CommunityCatalogue& catalogue) {
  QList<cloudlibrary::Component> all;
  for (const cloudlibrary::Component& component : installed) {
    if (closed.listsInstalled(component.access)) {
      all << component;
    }
  }
  all << catalogue.listed(closed.fromCatalogue());
  Listed listed;
  QList<QList<PartGroupPath>> grouped;
  for (const cloudlibrary::Component& component : std::as_const(all)) {
    const QString name = component.library + QLatin1Char('/') + component.key;
    listed.components << name;
    if (PartFavourites::instance().starred(component.library, component.key)) {
      listed.starred << name;
    }
    grouped << QList<PartGroupPath>{cloudlibrary::groupPathOf(component.groupPath)};
  }
  listed.groups = groupCounts(grouped);
  return listed;
}

void listTests() {
  // On this computer: a Pro and an open library.
  const QList<cloudlibrary::Component> installed = cloudlibrary::readComponents(json(
      R"({"items": [{"key": "dowel-pin", "library": {"key": "precision-pins", "access": "pro"},
                     "group": {"path": "Fasteners/Pins"}},
                    {"key": "hex-bolt", "library": {"key": "example-bolts"},
                     "group": {"path": "Fasteners/Screws"}}]})"));
  CHECK(installed.size() == 2);
  // Not on this computer: an Enterprise and an open one, as the catalogue
  // answers with the check box selected.
  cloudlibrary::CommunityCatalogue catalogue;
  const auto question = catalogue.next(QString(), QString(), true);
  CHECK(question.has_value());
  const QJsonObject page = json(
      R"({"items": [{"key": "index-pin", "library": {"key": "machine-pins", "access": "enterprise"},
                     "group": {"path": "Fasteners/Pins"}},
                    {"key": "hex-nut", "library": {"key": "example-nuts"},
                     "group": {"path": "Fasteners/Nuts"}}], "next_cursor": null})");
  CHECK(catalogue.take(question.value_or(cloudlibrary::CommunityCatalogue::Question()), page) ==
        cloudlibrary::CommunityCatalogue::Taken::Read);
  const QString dowel = QStringLiteral("precision-pins/dowel-pin");
  const QString bolt = QStringLiteral("example-bolts/hex-bolt");
  const QString index = QStringLiteral("machine-pins/index-pin");
  const QString nut = QStringLiteral("example-nuts/hex-nut");
  const QString pins = QStringLiteral("fasteners/pins");
  const QString fasteners = QStringLiteral("fasteners");
  PartFavourites& favourites = PartFavourites::instance();
  favourites.setStarred(QStringLiteral("precision-pins"), QStringLiteral("dowel-pin"), true);

  // The check box selected: all of them.
  const Listed selected = listedWith({true, true}, installed, catalogue);
  CHECK(selected.components == QStringList({dowel, bolt, index, nut}));
  CHECK(selected.starred == QStringList({dowel}));
  CHECK(selected.groups.value(pins) == 2);
  CHECK(selected.groups.value(fasteners) == 4);
  // Cleared: none of a Pro or Enterprise library, and their group gone. The
  // star stays on its component.
  const Listed cleared = listedWith({true, false}, installed, catalogue);
  CHECK(cleared.components == QStringList({bolt, nut}));
  CHECK(cleared.starred.isEmpty());
  CHECK(!cleared.groups.contains(pins));
  CHECK(cleared.groups.value(fasteners) == 2);
  CHECK(favourites.starred(QStringLiteral("precision-pins"), QStringLiteral("dowel-pin")));
  // Selected again: as before, with its star.
  CHECK(listedWith({true, true}, installed, catalogue).starred == QStringList({dowel}));
  // MitCad Cloud does not show them: there is no check box, and whatever it
  // was the library on this computer is listed, the catalogue's is not.
  for (const bool box : {false, true}) {
    const Listed hidden = listedWith({false, box}, installed, catalogue);
    CHECK(hidden.components == QStringList({dowel, bolt, nut}));
    CHECK(hidden.starred == QStringList({dowel}));
    CHECK(hidden.groups.value(pins) == 1);
  }
  favourites.setStarred(QStringLiteral("precision-pins"), QStringLiteral("dowel-pin"), false);

  // Each level, with the box cleared.
  const cloudlibrary::SubscriberLibraries box{true, false};
  CHECK(!box.listsInstalled(QStringLiteral("pro")));
  CHECK(!box.listsInstalled(QStringLiteral("enterprise")));
  CHECK(box.listsInstalled(QStringLiteral("everyone")));
  CHECK(box.listsInstalled(QString())); // a library that says nothing
}

// The level where MitCad Cloud has a newer version of another one.
void levelTests() {
  const QJsonArray kept = json(R"({"versions": [{"rev": "abc1234", "label": "v1.0.0"}]})")
                              .value(QStringLiteral("versions"))
                              .toArray();
  const auto level = [&kept](const char* access, const char* answer) {
    const QList<cloudlibrary::LibraryVersion> versions = cloudlibrary::readVersions(json(answer));
    const QString toGet = cloudlibrary::versionToGet(cloudlibrary::offeredVersions(kept, versions));
    return cloudlibrary::accessToInsert(QString::fromLatin1(access), versions, toGet);
  };
  // Nothing read yet, or nothing newer: that of the version here.
  const char* same = R"({"library": {"versions": [{"version": "1.0.0", "access": "everyone"}]}})";
  CHECK(level("pro", "{}") == QStringLiteral("pro"));
  CHECK(level("pro", same) == QStringLiteral("pro"));
  // A newer open one is what the tile inserts, so the library is open.
  const char* open = R"({"library": {"versions": [{"version": "1.1.0", "access": "everyone", "can_fetch": true},
                                                  {"version": "1.0.0", "access": "pro", "can_fetch": false}]}})";
  CHECK(level("pro", open) == QStringLiteral("everyone"));
  // A newer Pro one: with a subscription the tile inserts it, without one
  // it inserts the open version here.
  const char* subscribed = R"({"library": {"versions": [{"version": "1.1.0", "access": "pro", "can_fetch": true},
                                                        {"version": "1.0.0", "access": "everyone"}]}})";
  const char* without = R"({"library": {"versions": [{"version": "1.1.0", "access": "pro", "can_fetch": false},
                                                     {"version": "1.0.0", "access": "everyone"}]}})";
  CHECK(level("everyone", subscribed) == QStringLiteral("pro"));
  CHECK(level("everyone", without) == QStringLiteral("everyone"));
}

} // namespace

int librarySubscriberListTests() {
  listTests();
  levelTests();
  return failures;
}
MITCAD_UNIT_TEST(librarySubscriberListTests);
