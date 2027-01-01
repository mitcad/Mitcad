// SPDX-License-Identifier: MIT
// The Community library as plain data (mitcad#2776, cloud/CloudLibraryData.hpp):
// the commands the Library Manager, the group picker and Insert from Library
// send; the tree, the catalogue's components, the review states, the changes
// against the last approved version and the curated placement read from the
// core's answers; the review in words with the curator's reasons per
// component named by the components' names; refusals in words; Publish to
// Library's ids made from names and its version step (mitcad#2907); a
// catalogue component's picture and rows, and library_info's versions with
// their sizes (mitcad#4070); a component's votes, the next vote, refused
// votes in words, and a report: what it still needs and what is sent
// (mitcad#1962); the catalogue read page by page to its end, each component
// once, and what the tree's groups have still to come (mitcad#6700,
// cloud/CommunityCatalogue.hpp); the groups the curators moved, and the
// counts with some of a library's components on this computer (mitcad#6930);
// a place at a group's earlier path is no proposal (mitcad#6934); what Update
// gets of a library, a daily limit in the service's words, and Update's report
// (mitcad#6917); the badges under a component's name, MitCad for a library of
// MitCad's own and Community for another (mitcad#7305); versions that need a
// newer MitCad (mitcad#7272).
#include "UnitTests.hpp"
#include "cloud/CloudLibraryData.hpp"
#include "cloud/CommunityCatalogue.hpp"
#include "library/PartGroups.hpp"

#include <cstdio>

#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cloud_library_data.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject json(const char* text) { return QJsonDocument::fromJson(QByteArray(text)).object(); }

void commandTests() {
  const QString service = QStringLiteral("https://cloud.example.invalid");
  const QJsonObject groups = cloudlibrary::groupsCommand(service, QStringLiteral(" bolt "));
  CHECK(groups.value(QStringLiteral("cmd")).toString() == QStringLiteral("community_groups"));
  CHECK(groups.value(QStringLiteral("q")).toString() == QStringLiteral("bolt"));
  CHECK(!cloudlibrary::groupsCommand(service, QString()).contains(QStringLiteral("q")));
  const QJsonObject components = cloudlibrary::componentsCommand(service, QString(), QStringLiteral("fasteners/screws"));
  CHECK(components.value(QStringLiteral("cmd")).toString() == QStringLiteral("library_components"));
  CHECK(components.value(QStringLiteral("category")).toString() == QStringLiteral("fasteners/screws"));
  CHECK(!components.contains(QStringLiteral("q")));
  const QJsonObject ofLibrary = cloudlibrary::libraryComponentsCommand(service, QStringLiteral("gridfinity"), true);
  CHECK(ofLibrary.value(QStringLiteral("cmd")).toString() == QStringLiteral("library_components"));
  CHECK(ofLibrary.value(QStringLiteral("library")).toString() == QStringLiteral("gridfinity"));
  // The libraries for subscribers (mitcad#6093) only when asked for.
  CHECK(!components.contains(QStringLiteral("subscriber")));
  CHECK(cloudlibrary::componentsCommand(service, QString(), QString(), true)
            .value(QStringLiteral("subscriber"))
            .toBool());
  CHECK(ofLibrary.value(QStringLiteral("subscriber")).toBool());
  CHECK(!cloudlibrary::libraryComponentsCommand(service, QStringLiteral("gridfinity"), false)
             .contains(QStringLiteral("subscriber")));
  // The catalogue's pages (mitcad#6793).
  CHECK(!ofLibrary.contains(QStringLiteral("cursor")));
  CHECK(cloudlibrary::libraryComponentsCommand(service, QStringLiteral("gridfinity"), true, QStringLiteral("p2"))
            .value(QStringLiteral("cursor"))
            .toString() == QStringLiteral("p2"));
  CHECK(cloudlibrary::nextCursor(json(R"({"items": [], "next_cursor": "p2"})")) == QStringLiteral("p2"));
  CHECK(cloudlibrary::nextCursor(json(R"({"items": [], "next_cursor": null})")).isEmpty());
  const QJsonObject submit = cloudlibrary::submitCommand(service, QStringLiteral("/lib"), QStringLiteral("/stage"),
                                                         QStringLiteral("  "));
  CHECK(submit.value(QStringLiteral("cmd")).toString() == QStringLiteral("library_submit"));
  CHECK(!submit.contains(QStringLiteral("notes")));
  // The components' 3D views (mitcad#8141): what is needed asked with the
  // same folders, the views made given to the submit.
  CHECK(!submit.contains(QStringLiteral("views")));
  const QJsonObject views =
      cloudlibrary::viewsCommand(service, QStringLiteral("/lib"), QStringLiteral("/stage"));
  CHECK(views.value(QStringLiteral("cmd")).toString() == QStringLiteral("library_views"));
  CHECK(views.value(QStringLiteral("dir")) == submit.value(QStringLiteral("dir")) &&
        views.value(QStringLiteral("stage")) == submit.value(QStringLiteral("stage")));
  const QJsonArray made{QJsonObject{{QStringLiteral("component"), QStringLiteral("bench")},
                                    {QStringLiteral("file"), QStringLiteral("/tmp/0.glb")}}};
  CHECK(cloudlibrary::submitCommand(service, QStringLiteral("/lib"), QStringLiteral("/stage"), QString(), made)
            .value(QStringLiteral("views"))
            .toArray() == made);
  const QJsonObject fetch =
      cloudlibrary::fetchCommand(service, QStringLiteral("example-bolts"), QString(), QStringLiteral("/cache"));
  CHECK(fetch.value(QStringLiteral("cmd")).toString() == QStringLiteral("community_library_fetch"));
  CHECK(!fetch.contains(QStringLiteral("version")));
  // The stage folder: per service and library, never inside the library.
  const QString stage = cloudlibrary::stageFolder(service, QStringLiteral("example-bolts"));
  CHECK(stage.endsWith(QStringLiteral("/example-bolts")));
  CHECK(stage != cloudlibrary::stageFolder(QStringLiteral("https://other.example.invalid"),
                                           QStringLiteral("example-bolts")));
}

void readTests() {
  const QList<cloudlibrary::Group> groups = cloudlibrary::readGroups(json(
      R"({"items": [{"id": "g1", "parent_id": null, "name": "Fasteners", "path": "Fasteners", "depth": 0,
                     "synonyms": ["hardware"], "components": 3},
                    {"id": "g2", "parent_id": "g1", "name": "Screws", "path": "Fasteners/Screws", "depth": 1,
                     "synonyms": [], "components": 1}]})"));
  CHECK(groups.size() == 2);
  CHECK(groups[1].parentId == QStringLiteral("g1"));
  CHECK(groups[0].synonyms == QStringList{QStringLiteral("hardware")});
  CHECK(groups[0].components == 3);
  const QList<cloudlibrary::Component> components = cloudlibrary::readComponents(json(
      R"({"items": [{"library": {"key": "example-bolts", "name": "Example bolts", "official": false,
                                 "version": "1.0.0"},
                     "key": "hex-bolt", "name": "Hex bolt", "standard": "ISO 4017", "category": "Screws",
                     "group": {"id": "g2", "name": "Screws", "path": "Fasteners/Screws"},
                     "licence": "MIT", "tags": ["bolt"], "verified": true, "rows": 12,
                     "preview_url": "/api/v1/libraries/example-bolts/components/hex-bolt/preview"},
                    {"library": {"key": "x"}, "key": ""}]})"));
  CHECK(components.size() == 1);
  CHECK(components[0].libraryName == QStringLiteral("Example bolts"));
  CHECK(components[0].groupPath == QStringLiteral("Fasteners/Screws"));
  CHECK(components[0].verified);
  // Its picture and its rows before the library is fetched (mitcad#4070).
  CHECK(components[0].rows == 12);
  CHECK(components[0].previewUrl == QStringLiteral("/api/v1/libraries/example-bolts/components/hex-bolt/preview"));
  CHECK(cloudlibrary::previewAddress(QStringLiteral("https://cloud.example.invalid/"), components[0].previewUrl) ==
        QStringLiteral("https://cloud.example.invalid/api/v1/libraries/example-bolts/components/hex-bolt/preview"));
  CHECK(cloudlibrary::previewAddress(QStringLiteral("http://127.0.0.1:8080/base"), QStringLiteral("/p.png")) ==
        QStringLiteral("http://127.0.0.1:8080/p.png"));
  CHECK(cloudlibrary::previewAddress(QStringLiteral("https://a.invalid"), QStringLiteral("https://b.invalid/p.png")) ==
        QStringLiteral("https://b.invalid/p.png"));
  CHECK(cloudlibrary::previewAddress(QStringLiteral("https://a.invalid"), QString()).isEmpty());
  // One kept file per service, library, version and component.
  const QString kept = cloudlibrary::previewPath(QStringLiteral("/cache"), QStringLiteral("https://a.invalid"),
                                                 QStringLiteral("example-bolts"), QStringLiteral("1.0.0"),
                                                 QStringLiteral("hex-bolt"));
  CHECK(kept.startsWith(QStringLiteral("/cache/library-previews/")) && kept.endsWith(QStringLiteral(".png")));
  CHECK(kept != cloudlibrary::previewPath(QStringLiteral("/cache"), QStringLiteral("https://a.invalid"),
                                          QStringLiteral("example-bolts"), QStringLiteral("1.0.1"),
                                          QStringLiteral("hex-bolt")));
  // library_info's versions newest first; hidden ones and those not
  // approved left out.
  const QList<cloudlibrary::LibraryVersion> versions = cloudlibrary::readVersions(json(
      R"({"library": {"key": "example-bolts", "versions": [
            {"version": "1.2.0", "state": "in_review", "size_bytes": 900, "hidden": false},
            {"version": "1.1.0", "state": "approved", "size_bytes": 2400000, "components": 3, "hidden": false},
            {"version": "1.0.1", "state": "approved", "size_bytes": 10, "hidden": true},
            {"version": "1.0.0", "state": "approved", "size_bytes": 830000, "hidden": false}]},
          "approved": "1.1.0"})"));
  CHECK(versions.size() == 2);
  if (versions.size() == 2) {
    CHECK(versions[0].version == QStringLiteral("1.1.0"));
    CHECK(versions[0].sizeBytes == 2400000);
    CHECK(versions[0].components == 3);
    CHECK(versions[1].version == QStringLiteral("1.0.0"));
  }
  CHECK(cloudlibrary::sizeText(512) == QStringLiteral("512 bytes"));
  CHECK(cloudlibrary::sizeText(830000) == QStringLiteral("830 kB"));
  CHECK(cloudlibrary::sizeText(2400000) == QStringLiteral("2.4 MB"));
  const cloudlibrary::Changes changes = cloudlibrary::readChanges(json(
      R"({"base_version": "1.0.0", "version": "1.1.0", "added": ["plate"], "removed": [], "changed": ["angle"],
          "connections": {"added": [], "removed": [], "changed": [{"id": "direct", "name": "Direct screw"}]},
          "fields": ["description"], "missing": [], "published": true,
          "review": {"version": "1.0.0", "state": "approved", "reason": "", "rejected": []}})"));
  CHECK(changes.baseVersion == QStringLiteral("1.0.0"));
  CHECK(changes.added == QStringList{QStringLiteral("plate")});
  CHECK(changes.connectionsChanged == QStringList{QStringLiteral("Direct screw")});
  CHECK(changes.review.state == QStringLiteral("approved"));
  CHECK(changes.published);
}

void reviewTests() {
  const cloudlibrary::Review rejected = cloudlibrary::readReview(json(
      R"({"version": "1.0.0", "state": "rejected", "reason": "The preview is not a picture of the bracket.",
          "rejected": [{"component": "angle", "reason": "Show the bracket itself."},
                       {"component": "gone", "reason": ""}]})"));
  CHECK(cloudlibrary::reviewText(rejected) ==
        QStringLiteral("Version 1.0.0 was not approved: The preview is not a picture of the bracket."));
  const QStringList lines =
      cloudlibrary::rejectedLines(rejected, {qMakePair(QStringLiteral("angle"), QStringLiteral("Angle bracket"))});
  CHECK(lines.size() == 2);
  CHECK(lines[0] == QStringLiteral("Angle bracket: Show the bracket itself."));
  // A component the library no longer has is named in words, not by id.
  CHECK(!lines[1].contains(QStringLiteral("gone")));
  CHECK(cloudlibrary::reviewText(cloudlibrary::readReview(json(R"({"version": "1.1.0", "state": "in_review"})")))
            .contains(QStringLiteral("in review")));
  CHECK(cloudlibrary::reviewText(cloudlibrary::Review{}).isEmpty());
}

void placementTests() {
  const QList<cloudlibrary::Placed> placement = cloudlibrary::readPlacement(json(
      R"({"library": "ada-brackets", "version": "1.0.1", "items": [
            {"category": "angles", "path": "Shelf hardware/Angles",
             "group": {"id": "g9", "name": "Angles", "path": "Brackets/Angles"}},
            {"category": "plates", "path": "Brackets/Plates",
             "group": {"id": "g8", "name": "Plates", "path": "brackets / plates"}}]})"));
  CHECK(placement.size() == 2);
  CHECK(cloudlibrary::placementChangesPlaces(placement));
  CHECK(!cloudlibrary::placementChangesPlaces({placement[1]}));
  // Only the groups that move go to the manifest.
  const QJsonObject apply = cloudlibrary::placementApplyCommand(QStringLiteral("/lib"), placement);
  CHECK(apply.value(QStringLiteral("cmd")).toString() == QStringLiteral("library_placement_apply"));
  const QJsonArray entries = apply.value(QStringLiteral("placement")).toArray();
  CHECK(entries.size() == 1);
  CHECK(entries[0].toObject().value(QStringLiteral("group")).toString() == QStringLiteral("Brackets/Angles"));
}

void errorTests() {
  CHECK(cloudlibrary::errorText(json(R"({"error": null})")).isEmpty());
  // The library's own problem in words, as a sentence.
  CHECK(cloudlibrary::errorText(json(
            R"({"error": {"class": "invalid", "message": "The library needs a version, such as 1.0.0."}})")) ==
        QStringLiteral("The library needs a version, such as 1.0.0."));
  CHECK(cloudlibrary::errorText(json(
            R"({"error": {"class": "bad_request", "message": "this version of the library was sent before"}})")) ==
        QStringLiteral("This version of the library was sent before."));
  CHECK(cloudlibrary::errorText(json(R"({"error": {"class": "signed_out", "message": "x"}})"))
            .contains(QStringLiteral("account")));
  CHECK(cloudlibrary::errorText(json(R"({"error": {"class": "network", "message": "x"}})")) ==
        QStringLiteral("MitCad Cloud is not reachable just now."));
}

// Publish to Library (mitcad#2907): ids made from names, the version
// step, the account's libraries and a refusal's missing list.
void publishTests() {
  // What a library was sent without (mitcad#8141), by the components' names;
  // nothing to say when all went with it.
  CHECK(cloudlibrary::withoutText(json(R"({"views": {"sent": 2, "without": []}, "tables": {"without": []}})"))
            .isEmpty());
  const QString without = cloudlibrary::withoutText(json(
      R"({"views": {"without": [{"component": "a", "name": "Arm", "reason": "it has no visible bodies"},
          {"component": "b", "name": "B", "reason": "r"}, {"component": "c", "name": "C", "reason": "r"},
          {"component": "d", "name": "D", "reason": "r"}, {"component": "e", "name": "E", "reason": "r"},
          {"component": "f", "name": "F", "reason": "r"}, {"component": "g", "name": "G", "reason": "r"}]}})"));
  CHECK(without.contains(QStringLiteral("Arm (it has no visible bodies)")) && without.contains(QStringLiteral("E (r)")));
  CHECK(!without.contains(QStringLiteral("F (r)")) && without.contains(QStringLiteral("and 2 more")));
  const QStringList none;
  CHECK(cloudlibrary::idFromName(QStringLiteral("Garden Parts"), none, QStringLiteral("library")) ==
        QStringLiteral("garden-parts"));
  CHECK(cloudlibrary::idFromName(QStringLiteral("  Crème Brûlée  20/40 mm! "), none, QStringLiteral("component")) ==
        QStringLiteral("creme-brulee-20-40-mm"));
  CHECK(cloudlibrary::idFromName(QStringLiteral("--Bracket--"), none, QStringLiteral("component")) ==
        QStringLiteral("bracket"));
  // Fewer than two characters: the fallback.
  CHECK(cloudlibrary::idFromName(QStringLiteral("Ω"), none, QStringLiteral("component")) ==
        QStringLiteral("component"));
  CHECK(cloudlibrary::idFromName(QStringLiteral("X"), none, QStringLiteral("library")) == QStringLiteral("library"));
  // Unique: a number added while taken.
  CHECK(cloudlibrary::idFromName(QStringLiteral("Bench"), {QStringLiteral("bench")}, QStringLiteral("component")) ==
        QStringLiteral("bench-2"));
  CHECK(cloudlibrary::idFromName(QStringLiteral("Bench"), {QStringLiteral("bench"), QStringLiteral("bench-2")},
                                 QStringLiteral("component")) == QStringLiteral("bench-3"));
  // At most 64 characters, the number included.
  const QString longName(80, QLatin1Char('a'));
  const QString longId = cloudlibrary::idFromName(longName, none, QStringLiteral("library"));
  CHECK(longId.size() <= 64);
  CHECK(cloudlibrary::idFromName(longName, {longId}, QStringLiteral("library")).size() <= 64);

  CHECK(cloudlibrary::nextPatchVersion(QStringLiteral("1.0.0")) == QStringLiteral("1.0.1"));
  CHECK(cloudlibrary::nextPatchVersion(QStringLiteral("0.1.9")) == QStringLiteral("0.1.10"));
  CHECK(cloudlibrary::nextPatchVersion(QStringLiteral("1.2")) == QStringLiteral("1.2.1"));
  CHECK(cloudlibrary::nextPatchVersion(QStringLiteral("2.0.0-beta1")) == QStringLiteral("2.0.1"));
  CHECK(cloudlibrary::nextPatchVersion(QString()) == QStringLiteral("1.0.0"));
  CHECK(cloudlibrary::nextPatchVersion(QStringLiteral("one")) == QStringLiteral("1.0.0"));
  CHECK(cloudlibrary::compareVersions(QStringLiteral("1.10.0"), QStringLiteral("1.9.2")) > 0);
  CHECK(cloudlibrary::compareVersions(QStringLiteral("1.0"), QStringLiteral("1.0.0")) == 0);
  CHECK(cloudlibrary::compareVersions(QStringLiteral("0.1.0"), QStringLiteral("0.1.1")) < 0);
  // Never sent: as it is; sent: a patch step past the newest sent unless
  // the manifest's is newer already.
  CHECK(cloudlibrary::versionToSend(QStringLiteral("0.1.0"), QString()) == QStringLiteral("0.1.0"));
  CHECK(cloudlibrary::versionToSend(QStringLiteral("0.1.0"), QStringLiteral("0.1.0")) == QStringLiteral("0.1.1"));
  CHECK(cloudlibrary::versionToSend(QStringLiteral("0.1.0"), QStringLiteral("0.1.3")) == QStringLiteral("0.1.4"));
  CHECK(cloudlibrary::versionToSend(QStringLiteral("2.0.0"), QStringLiteral("1.4.0")) == QStringLiteral("2.0.0"));

  const QList<cloudlibrary::AccountLibrary> mine = cloudlibrary::readMyLibraries(json(
      R"({"items": [{"key": "garden-parts", "name": "Garden Parts", "version": "", "newest_version": "0.1.0",
          "newest_state": "in_review", "newest_reason": null}, {"name": "no key"}]})"));
  CHECK(mine.size() == 1);
  CHECK(mine.value(0).key == QStringLiteral("garden-parts"));
  CHECK(mine.value(0).newestVersion == QStringLiteral("0.1.0"));
  CHECK(mine.value(0).newestState == QStringLiteral("in_review"));
  CHECK(mine.value(0).newestReason.isEmpty());
  CHECK(cloudlibrary::myLibrariesCommand(QStringLiteral("https://x.invalid")).value(QStringLiteral("cmd")).toString() ==
        QStringLiteral("my_libraries"));
  CHECK(cloudlibrary::missingOf(json(R"({"error": {"class": "invalid", "message": "x",
          "detail": {"missing": ["The library needs a license.", "“Bench” has no place in the tree of groups."]}}})")) ==
        (QStringList{QStringLiteral("The library needs a license."),
                     QStringLiteral("“Bench” has no place in the tree of groups.")}));
  CHECK(cloudlibrary::missingOf(json(R"({"error": {"class": "network"}})")).isEmpty());

  cloudlibrary::Review review;
  review.version = QStringLiteral("0.1.1");
  review.state = QStringLiteral("in_review");
  CHECK(cloudlibrary::sentText(QStringLiteral("Garden Parts"), review) ==
        QStringLiteral("Sent Garden Parts 0.1.1 to MitCad Cloud: in review; it is public once a curator approves it."));
}

// A Community library got once (mitcad#4192): its address in MitCad Cloud
// names it; its Version drop-down lists the kept versions with
// library_info's newer ones, marked not downloaded, newest first; the
// newer version an update names.
void installedCommunityTests() {
  const QString service = QStringLiteral("https://cloud.example.invalid");
  CHECK(cloudlibrary::libraryOfAddress(service, QStringLiteral("https://cloud.example.invalid/libraries/gridfinity")) ==
        QStringLiteral("gridfinity"));
  CHECK(cloudlibrary::libraryOfAddress(service + QLatin1Char('/'),
                                       QStringLiteral("HTTPS://Cloud.Example.invalid/libraries/gridfinity/")) ==
        QStringLiteral("gridfinity"));
  CHECK(cloudlibrary::libraryOfAddress(service, QStringLiteral("https://github.com/example/gridfinity")).isEmpty());
  CHECK(cloudlibrary::libraryOfAddress(service, QStringLiteral("https://cloud.example.invalid/libraries/")).isEmpty());
  CHECK(cloudlibrary::libraryOfAddress(service, QStringLiteral("https://cloud.example.invalid/libraries/a/b")).isEmpty());
  CHECK(cloudlibrary::libraryOfAddress(QString(), QStringLiteral("/libraries/gridfinity")).isEmpty());

  // The label a design records with a part, as the version to get
  // (mitcad#6099).
  CHECK(cloudlibrary::versionOfLabel(QStringLiteral("v0.1.0")) == QStringLiteral("0.1.0"));
  CHECK(cloudlibrary::versionOfLabel(QString()).isEmpty());

  // 0.1.0 kept; MitCad Cloud has 0.2.0 and 0.1.0 approved (0.3.0 hidden
  // and 0.2.1 in review are left out by readVersions).
  const QList<cloudlibrary::LibraryVersion> cloud = cloudlibrary::readVersions(json(
      R"({"library": {"versions": [{"version": "0.3.0", "state": "approved", "hidden": true, "size_bytes": 10},
                                   {"version": "0.2.1", "state": "in_review", "size_bytes": 10},
                                   {"version": "0.2.0", "state": "approved", "size_bytes": 2400000},
                                   {"version": "0.1.0", "state": "approved", "size_bytes": 830000}]}})"));
  const QJsonArray kept =
      json(R"json({"versions": [{"rev": "99664a1aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "label": "v0.1.0",
                             "text": "v0.1.0 (99664a1)", "head": true}]})json")
          .value(QStringLiteral("versions"))
          .toArray();
  const QList<cloudlibrary::OfferedVersion> offered = cloudlibrary::offeredVersions(kept, cloud);
  CHECK(offered.size() == 2);
  CHECK(offered.value(0).version == QStringLiteral("0.2.0"));
  CHECK(!offered.value(0).downloaded());
  CHECK(offered.value(0).text == QStringLiteral("0.2.0 (not downloaded)"));
  CHECK(offered.value(0).sizeBytes == 2400000);
  CHECK(offered.value(1).version == QStringLiteral("0.1.0"));
  CHECK(offered.value(1).downloaded());
  CHECK(offered.value(1).rev == QStringLiteral("99664a1aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
  CHECK(offered.value(1).text == QStringLiteral("v0.1.0 (99664a1)"));
  CHECK(offered.value(1).sizeBytes == 830000);
  CHECK(cloudlibrary::newerVersion(kept, cloud) == QStringLiteral("0.2.0"));

  // Before library_info answers: the kept versions alone, as they were.
  const QList<cloudlibrary::OfferedVersion> alone = cloudlibrary::offeredVersions(kept, {});
  CHECK(alone.size() == 1);
  CHECK(alone.value(0).downloaded());
  CHECK(cloudlibrary::newerVersion(kept, {}).isEmpty());

  // The version whose picture the tile shows (mitcad#6793): the one Version
  // chooses by itself while it is not on this computer, a link's first.
  CHECK(cloudlibrary::versionToGet(offered) == QStringLiteral("0.2.0"));
  CHECK(cloudlibrary::versionToGet(alone).isEmpty());
  CHECK(cloudlibrary::versionToGet({}).isEmpty());
  CHECK(cloudlibrary::versionToGet(offered, QStringLiteral("0.1.0")).isEmpty());
  CHECK(cloudlibrary::versionToGet(offered, QStringLiteral("0.2.0")) == QStringLiteral("0.2.0"));
  CHECK(cloudlibrary::versionToGet(offered, QStringLiteral("9.0.0")) == QStringLiteral("0.2.0"));

  // Both got: nothing to download, nothing newer; numbers compared as
  // numbers (0.10.0 after 0.9.0), a kept commit without a tag last.
  const QJsonArray both =
      json(R"json({"versions": [{"rev": "bbbbbbb1", "label": "v0.2.0", "text": "v0.2.0 (bbbbbbb)"},
                            {"rev": "aaaaaaa1", "label": "v0.1.0", "text": "v0.1.0 (aaaaaaa)"}]})json")
          .value(QStringLiteral("versions"))
          .toArray();
  CHECK(cloudlibrary::offeredVersions(both, cloud).size() == 2);
  CHECK(cloudlibrary::versionToGet(cloudlibrary::offeredVersions(both, cloud)).isEmpty());
  CHECK(cloudlibrary::newerVersion(both, cloud).isEmpty());
  QList<cloudlibrary::LibraryVersion> numbered;
  for (const char* name : {"0.9.0", "0.10.0"}) {
    cloudlibrary::LibraryVersion version;
    version.version = QString::fromLatin1(name);
    numbered << version;
  }
  const QJsonArray untagged = json(R"json({"versions": [{"rev": "ccccccc1", "label": "", "text": "ccccccc (latest)"}]})json")
                                  .value(QStringLiteral("versions"))
                                  .toArray();
  const QList<cloudlibrary::OfferedVersion> ordered = cloudlibrary::offeredVersions(untagged, numbered);
  CHECK(ordered.size() == 3);
  CHECK(ordered.value(0).version == QStringLiteral("0.10.0"));
  CHECK(ordered.value(1).version == QStringLiteral("0.9.0"));
  CHECK(ordered.value(2).rev == QStringLiteral("ccccccc1"));
  CHECK(cloudlibrary::newerVersion(untagged, numbered) == QStringLiteral("0.10.0"));
}

// Votes on and reports of a component (mitcad#1962).
void voteTests() {
  const QString service = QStringLiteral("https://cloud.example.invalid");
  const QList<cloudlibrary::Component> components = cloudlibrary::readComponents(json(
      R"({"items": [{"library": {"key": "example-bolts"}, "key": "hex-bolt", "ups": 7, "downs": 2, "my_vote": -1,
                     "open_reports": 1}]})"));
  CHECK(components.size() == 1);
  CHECK(components[0].votes.ups == 7 && components[0].votes.downs == 2);
  CHECK(components[0].votes.mine == -1 && components[0].votes.openReports == 1);
  // A vote's answer names no open reports: those known stand.
  const cloudlibrary::Votes voted =
      cloudlibrary::readVotes(json(R"({"ups": 8, "downs": 1, "score": 0.5, "my_vote": 1})"), 1);
  CHECK(voted.ups == 8 && voted.downs == 1 && voted.mine == 1 && voted.openReports == 1);
  // Pressing one's own vote takes it back, the other one changes it.
  CHECK(cloudlibrary::nextVote(0, 1) == 1);
  CHECK(cloudlibrary::nextVote(1, 1) == 0);
  CHECK(cloudlibrary::nextVote(1, -1) == -1);
  CHECK(cloudlibrary::nextVote(-1, -1) == 0);
  const QJsonObject vote =
      cloudlibrary::voteCommand(service, QStringLiteral("example-bolts"), QStringLiteral("hex-bolt"), -1);
  CHECK(vote.value(QStringLiteral("cmd")).toString() == QStringLiteral("library_component_vote"));
  CHECK(vote.value(QStringLiteral("component")).toString() == QStringLiteral("hex-bolt"));
  CHECK(vote.value(QStringLiteral("value")).toInt() == -1);

  CHECK(cloudlibrary::voteErrorText(json(R"({"error": null, "ups": 1})")).isEmpty());
  CHECK(cloudlibrary::voteErrorText(json(R"({"error": {"class": "forbidden", "detail": {"code": "own_library"}}})")) ==
        QStringLiteral("You cannot vote on a component of your own library."));
  CHECK(cloudlibrary::voteErrorText(
            json(R"({"error": {"class": "forbidden", "detail": {"code": "email_unverified"}}})"))
            .contains(QStringLiteral("not verified")));
  const QString isNew = cloudlibrary::voteErrorText(json(
      R"({"error": {"class": "forbidden", "detail": {"code": "account_too_new",
                    "details": {"vote_from": "2026-12-24T12:00:00.123456Z"}}}})"));
  CHECK(isNew.contains(QStringLiteral("can vote from ")));
  CHECK(!isNew.contains(QStringLiteral("2026-12-24T")));
  CHECK(cloudlibrary::voteErrorText(json(R"({"error": {"class": "network"}})")) ==
        QStringLiteral("MitCad Cloud is not reachable just now."));
}

void reportTests() {
  const QString service = QStringLiteral("https://cloud.example.invalid");
  CHECK(cloudlibrary::reportReasons().size() == 9);
  cloudlibrary::Report report;
  CHECK(cloudlibrary::reportMissing(report, true) == QStringLiteral("Choose what is wrong."));
  report.reason = QStringLiteral("wrong_dimensions");
  CHECK(cloudlibrary::reportMissing(report, true).startsWith(QStringLiteral("Confirm")));
  report.goodFaith = true;
  CHECK(cloudlibrary::reportMissing(report, true).isEmpty());
  CHECK(cloudlibrary::reportMissing(report, false).isEmpty());
  report.row = QStringLiteral(" M5x16 ");
  report.dimension = QStringLiteral("k");
  report.name = QStringLiteral("Ada");
  report.email = QStringLiteral("ada");
  // An address that is none; with an account none is asked or sent.
  CHECK(cloudlibrary::reportMissing(report, false).contains(QStringLiteral("name@example.org")));
  CHECK(cloudlibrary::reportMissing(report, true).isEmpty());
  const QJsonObject sent = cloudlibrary::reportCommand(service, QStringLiteral("example-bolts"),
                                                       QStringLiteral("hex-bolt"), report, true);
  CHECK(sent.value(QStringLiteral("cmd")).toString() == QStringLiteral("library_component_report"));
  CHECK(sent.value(QStringLiteral("row")).toString() == QStringLiteral("M5x16"));
  CHECK(sent.value(QStringLiteral("good_faith")).toBool());
  CHECK(!sent.contains(QStringLiteral("model_value")) && !sent.contains(QStringLiteral("details")));
  CHECK(!sent.contains(QStringLiteral("name")) && !sent.contains(QStringLiteral("email")));
  // The dimension goes with wrong dimensions alone; a copyright notice
  // without an account needs a name and an address.
  report.reason = QStringLiteral("copyright");
  report.email.clear();
  CHECK(cloudlibrary::reportMissing(report, false).contains(QStringLiteral("copyright notice")));
  report.email = QStringLiteral("ada@example.invalid");
  CHECK(cloudlibrary::reportMissing(report, false).isEmpty());
  const QJsonObject notice = cloudlibrary::reportCommand(service, QStringLiteral("example-bolts"),
                                                         QStringLiteral("hex-bolt"), report, false);
  CHECK(!notice.contains(QStringLiteral("row")));
  CHECK(notice.value(QStringLiteral("email")).toString() == QStringLiteral("ada@example.invalid"));
  report.details = QString(4001, QLatin1Char('x'));
  CHECK(cloudlibrary::reportMissing(report, false).contains(QStringLiteral("4,000")));
}

// A web page's link to a component (mitcad#6182): link_target's target as
// Insert from Library opens on it, at the link's version, with the versions
// that can be fetched, the row and Copy.
void linkedComponentTests() {
  const cloudlibrary::LinkedComponent linked = cloudlibrary::readLinkedComponent(json(
      R"({"kind": "library_component", "title": "Hex bolt", "author": "Ben Example",
          "library": {"key": "example-bolts", "name": "Example bolts", "versions": [
            {"version": "1.2.0", "state": "in_review"},
            {"version": "1.1.0", "state": "approved", "size_bytes": 900},
            {"version": "1.0.0", "state": "approved", "size_bytes": 800}]},
          "component": {"library": {"key": "example-bolts", "name": "Example bolts", "version": "1.0.0"},
                        "key": "hex-bolt", "name": "Hex bolt", "standard": "ISO 4017",
                        "category": "Fasteners/Screws", "licence": "MIT", "tags": ["bolt"],
                        "preview_url": "/api/v1/libraries/example-bolts/components/hex-bolt/preview"},
          "version": "1.0.0", "row": "M5 × 16", "copy": true})"));
  CHECK(linked.component.library == QStringLiteral("example-bolts"));
  CHECK(linked.component.key == QStringLiteral("hex-bolt"));
  CHECK(linked.component.version == QStringLiteral("1.0.0"));
  CHECK(linked.component.licence == QStringLiteral("MIT"));
  CHECK(!linked.component.previewUrl.isEmpty());
  CHECK(linked.versions.size() == 2);
  CHECK(linked.versions.value(0).version == QStringLiteral("1.1.0"));
  CHECK(linked.row == QStringLiteral("M5 × 16"));
  CHECK(linked.copy);
  // Without a row and copy: the default row, linked.
  const cloudlibrary::LinkedComponent plain = cloudlibrary::readLinkedComponent(
      json(R"({"component": {"library": {"key": "example-bolts", "version": "1.0.0"}, "key": "hex-bolt"},
              "version": "1.0.0", "row": null, "copy": false})"));
  CHECK(plain.component.key == QStringLiteral("hex-bolt"));
  CHECK(plain.row.isEmpty() && !plain.copy);
}

// The libraries for Pro and Enterprise subscribers (mitcad#6093): what a
// version needs, the version chosen for a new insert, the refusal in words.
void subscriberTests() {
  const QList<cloudlibrary::Component> components = cloudlibrary::readComponents(json(
      R"({"items": [{"key": "dowel-pin", "name": "Dowel pin", "library": {"key": "precision-pins", "access": "pro"}},
                    {"key": "hex-bolt", "name": "Hex bolt", "library": {"key": "example-bolts"}}]})"));
  CHECK(components.size() == 2);
  CHECK(components.value(0).access == QStringLiteral("pro"));
  CHECK(components.value(1).access == QStringLiteral("everyone"));

  const QList<cloudlibrary::LibraryVersion> cloud = cloudlibrary::readVersions(json(
      R"({"library": {"versions": [
          {"version": "1.3.0", "state": "approved", "access": "enterprise", "can_fetch": false},
          {"version": "1.2.0", "state": "approved", "access": "pro", "can_fetch": false},
          {"version": "1.1.0", "state": "approved", "access": "pro", "can_fetch": null},
          {"version": "1.0.0", "state": "approved", "access": "pro", "can_fetch": true},
          {"version": "0.9.0", "state": "approved"}]}})"));
  CHECK(cloud.size() == 5);
  CHECK(!cloud.value(0).fetchable);
  CHECK(!cloud.value(1).fetchable);
  CHECK(cloud.value(2).fetchable); // not known: the service says when it is asked for
  CHECK(cloud.value(3).fetchable);
  CHECK(cloud.value(4).fetchable);
  CHECK(cloud.value(4).access == QStringLiteral("everyone"));
  CHECK(cloudlibrary::versionLabel(cloud.value(0)) == QStringLiteral("1.3.0 (needs Enterprise)"));
  CHECK(cloudlibrary::versionLabel(cloud.value(1)) ==
        QStringLiteral("1.2.0 (needs Pro or Enterprise)"));
  CHECK(cloudlibrary::versionLabel(cloud.value(3)) == QStringLiteral("1.0.0"));
  CHECK(cloudlibrary::versionNamed(cloud, QStringLiteral("1.2.0")).access == QStringLiteral("pro"));
  CHECK(cloudlibrary::versionNamed(cloud, QStringLiteral("9.0.0")).fetchable);

  // 1.0.0 on this computer, the subscription ended: it stays the one chosen
  // for a new insert, and the newer ones say what they need.
  const QJsonArray kept =
      json(R"json({"versions": [{"rev": "aaaaaaa1", "label": "v1.0.0", "text": "v1.0.0 (aaaaaaa)"}]})json")
          .value(QStringLiteral("versions"))
          .toArray();
  const QList<cloudlibrary::OfferedVersion> ended = cloudlibrary::offeredVersions(kept, cloud.mid(0, 2));
  CHECK(ended.size() == 3);
  CHECK(ended.value(1).text == QStringLiteral("1.2.0 (needs Pro or Enterprise)"));
  CHECK(!ended.value(1).downloaded());
  CHECK(cloudlibrary::preferredVersion(ended) == 2);
  CHECK(ended.value(2).version == QStringLiteral("1.0.0"));
  // With a subscription the newest that it opens.
  CHECK(cloudlibrary::preferredVersion(cloudlibrary::offeredVersions(kept, cloud)) == 2);
  CHECK(cloudlibrary::preferredVersion(cloudlibrary::offeredVersions({}, cloud.mid(0, 2))) == 0);
  CHECK(cloudlibrary::preferredVersion({}) == -1);
  // The tile's picture follows it (mitcad#6793): the kept version's while the
  // newer ones need a subscription, the newest one's that it opens.
  CHECK(cloudlibrary::versionToGet(ended).isEmpty());
  CHECK(cloudlibrary::versionToGet(cloudlibrary::offeredVersions(kept, cloud)) == cloud.value(2).version);
  CHECK(cloudlibrary::versionToGet(cloudlibrary::offeredVersions({}, cloud.mid(0, 2))).isEmpty());

  // The service's refusal, by the level it names; no other failure is one.
  const QJsonObject refused = json(
      R"({"error": {"class": "subscription_required", "message": "x",
                    "detail": {"code": "subscription_required", "details": {"level": "pro"}}}})");
  CHECK(cloudlibrary::needsSubscription(refused));
  CHECK(cloudlibrary::errorText(refused) == cloudlibrary::subscriptionText(QStringLiteral("pro")));
  CHECK(cloudlibrary::errorText(refused).contains(QStringLiteral("needs a Pro or Enterprise subscription")));
  CHECK(cloudlibrary::subscriptionText(QStringLiteral("enterprise"))
            .contains(QStringLiteral("needs an Enterprise subscription")));
  CHECK(cloudlibrary::subscriptionText(QString()).contains(QStringLiteral("needs a subscription")));
  CHECK(!cloudlibrary::needsSubscription(json(R"({"error": {"class": "forbidden", "message": "x"}})")));
  CHECK(!cloudlibrary::needsSubscription(json(R"({"error": null})")));

  // MitCad Cloud's switch: shown only when the groups' answer says so.
  CHECK(cloudlibrary::readSubscriberLibrariesShown(json(R"({"items": [], "subscriber_libraries_shown": true})")));
  CHECK(!cloudlibrary::readSubscriberLibrariesShown(json(R"({"items": [], "subscriber_libraries_shown": false})")));
  CHECK(!cloudlibrary::readSubscriberLibrariesShown(json(R"({"items": []})")));
  CHECK(!cloudlibrary::readSubscriberLibrariesShown(json(R"({"error": {"class": "unreachable", "message": "x"}})")));
  CHECK(cloudlibrary::accessBadge(QStringLiteral("pro")) == QStringLiteral("Pro"));
  CHECK(cloudlibrary::accessBadge(QStringLiteral("enterprise")) == QStringLiteral("Enterprise"));
  CHECK(cloudlibrary::accessBadge(QStringLiteral("everyone")).isEmpty());
  CHECK(cloudlibrary::accessBadge(QString()).isEmpty());
  // Hidden: only the open version is told of, and a refusal says nothing of
  // subscriptions.
  CHECK(cloudlibrary::shownVersions(cloud, true).size() == 5);
  const QList<cloudlibrary::LibraryVersion> open = cloudlibrary::shownVersions(cloud, false);
  CHECK(open.size() == 1 && open.value(0).version == QStringLiteral("0.9.0"));
  CHECK(cloudlibrary::fetchErrorText(refused, true) == cloudlibrary::errorText(refused));
  CHECK(!cloudlibrary::fetchErrorText(refused, false).isEmpty());
  CHECK(!cloudlibrary::fetchErrorText(refused, false).contains(QStringLiteral("subscri"), Qt::CaseInsensitive));
  CHECK(cloudlibrary::fetchErrorText(json(R"({"error": null})"), false).isEmpty());
  CHECK(cloudlibrary::notOffered(json(R"({"error": {"class": "not_found", "message": "x"}})")));
  CHECK(!cloudlibrary::notOffered(refused));
}

// A page of the catalogue: components `from` to `to` of `library` in
// `group`, and where it goes on.
QJsonObject page(const QString& library, const QString& group, const QString& access, int from, int to,
                 const QString& following) {
  QJsonArray items;
  for (int i = from; i <= to; ++i) {
    items.append(QJsonObject{
        {QStringLiteral("library"),
         QJsonObject{{QStringLiteral("key"), library}, {QStringLiteral("access"), access}}},
        {QStringLiteral("key"), QStringLiteral("part-%1").arg(i)},
        {QStringLiteral("group"), QJsonObject{{QStringLiteral("path"), group}}}});
  }
  return QJsonObject{{QStringLiteral("items"), items},
                     {QStringLiteral("next_cursor"), following.isEmpty() ? QJsonValue() : QJsonValue(following)}};
}

// The number to come of each group: "motors 50, storage/grid 2".
QString numbersOf(const QList<PartGroupMore>& more) {
  QStringList texts;
  for (const PartGroupMore& one : more) {
    texts << QStringLiteral("%1 %2").arg(groupKey(one.group.names)).arg(one.count);
  }
  return texts.join(QStringLiteral(", "));
}

// The Community catalogue page by page (mitcad#6700).
void catalogueTests() {
  using Catalogue = cloudlibrary::CommunityCatalogue;
  const QString service = QStringLiteral("https://cloud.example.invalid");
  const QJsonObject second =
      cloudlibrary::componentsCommand(service, QString(), QString(), true, QStringLiteral("48"));
  CHECK(second.value(QStringLiteral("cursor")).toString() == QStringLiteral("48"));
  CHECK(!cloudlibrary::componentsCommand(service, QString(), QString()).contains(QStringLiteral("cursor")));
  CHECK(cloudlibrary::libraryComponentsCommand(service, QStringLiteral("grid"), false, QStringLiteral("48"))
            .value(QStringLiteral("cursor"))
            .toString() == QStringLiteral("48"));

  const QString open = QStringLiteral("everyone");
  const QString pro = QStringLiteral("pro");
  const QString grid = QStringLiteral("grid");
  const QString drive = QStringLiteral("drive");
  const QString storage = QStringLiteral("Storage/Grid");
  const QString motors = QStringLiteral("Motors");
  const QJsonObject failure = json(R"({"error": {"class": "unreachable", "message": "x"}})");
  const QList<cloudlibrary::Group> tree = cloudlibrary::readGroups(
      json(R"({"items": [{"id": "1", "name": "Bearings", "path": "Bearings", "components": 0},
                         {"id": "2", "name": "Motors", "path": "Motors", "components": 50},
                         {"id": "3", "name": "Storage", "path": "Storage", "components": 50},
                         {"id": "4", "name": "Grid", "path": "Storage/Grid", "components": 50}]})"));

  // The open ones, over two pages; the second fails once.
  Catalogue catalogue;
  CHECK(numbersOf(catalogue.toCome(tree, QString(), true, {})) ==
        QStringLiteral("motors 50, storage 50, storage/grid 50"));
  auto asked = catalogue.next(QString(), QString(), false);
  CHECK(asked && asked->cursor.isEmpty() && asked->group.isEmpty());
  CHECK(!catalogue.next(QString(), QString(), false)); // on its way
  CHECK(catalogue.reading());
  CHECK(catalogue.take(asked.value_or(Catalogue::Question()),
                       page(grid, storage, open, 1, 48, QStringLiteral("48"))) == Catalogue::Taken::Read);
  asked = catalogue.next(QString(), QString(), false);
  CHECK(asked && asked->cursor == QStringLiteral("48"));
  CHECK(catalogue.take(asked.value_or(Catalogue::Question()), failure) == Catalogue::Taken::Failed);
  CHECK(!catalogue.reading());
  CHECK(catalogue.components().size() == 48); // what came stays
  asked = catalogue.next(QString(), QString(), false);
  CHECK(asked && asked->cursor == QStringLiteral("48")); // from the page that failed
  // One of the first page again: listed once.
  CHECK(catalogue.take(asked.value_or(Catalogue::Question()), page(grid, storage, open, 48, 50, QString())) ==
        Catalogue::Taken::Read);
  CHECK(catalogue.components().size() == 50);
  CHECK(!catalogue.next(QString(), QString(), false));
  CHECK(!catalogue.next(QString(), QStringLiteral("storage"), false)); // read with the whole

  // The check box on with a group shown: the tree has the closed groups at
  // once; the group is asked first, then the whole.
  CHECK(numbersOf(catalogue.toCome(tree, QString(), true, {})) == QStringLiteral("motors 50"));
  const auto group = catalogue.next(QString(), QStringLiteral("storage/grid"), true);
  CHECK(group && group->group == QStringLiteral("storage/grid") && group->subscriber);
  // Another group opened before the answer: the old one is dropped.
  const auto other = catalogue.next(QString(), QStringLiteral("motors"), true);
  CHECK(other && other->group == QStringLiteral("motors"));
  CHECK(catalogue.take(group.value_or(Catalogue::Question()), page(grid, storage, open, 1, 50, QString())) ==
        Catalogue::Taken::Dropped);
  CHECK(catalogue.take(other.value_or(Catalogue::Question()),
                       page(drive, motors, pro, 1, 48, QStringLiteral("48"))) == Catalogue::Taken::Read);
  CHECK(numbersOf(catalogue.toCome(tree, QString(), true, {})) == QStringLiteral("motors 2"));
  // One of them on this computer has its tile, counted once.
  cloudlibrary::Component installed;
  installed.library = drive;
  installed.key = QStringLiteral("part-49");
  installed.groupPath = motors;
  installed.access = pro;
  CHECK(numbersOf(catalogue.toCome(tree, QString(), true, {installed})) == QStringLiteral("motors 1"));
  // The groups of all its categories count it, as the service does, also
  // when the catalogue's page had it by its home alone (mitcad#6930).
  installed.key = QStringLiteral("part-48");
  installed.otherGroupPaths = {QStringLiteral("Boxes/Small")};
  const QList<cloudlibrary::Group> twice = cloudlibrary::readGroups(
      json(R"({"items": [{"id": "2", "name": "Motors", "path": "Motors", "components": 50},
                         {"id": "4", "name": "Small", "path": "Boxes/Small", "components": 3},
                         {"id": "3", "name": "Boxes", "path": "Boxes", "components": 4}]})"));
  CHECK(numbersOf(catalogue.toCome(twice, QString(), true, {})) ==
        QStringLiteral("motors 2, boxes/small 3, boxes 4"));
  CHECK(numbersOf(catalogue.toCome(twice, QString(), true, {installed})) ==
        QStringLiteral("motors 2, boxes/small 2, boxes 3"));
  // A service that counts under the Units and Standards choices too
  // (mitcad#7833): Europe shows 6 motors, which are among the 48 read (they
  // say no region), so none of the two to come; one of the three in Small.
  // Of Boxes the service does not say.
  const QList<cloudlibrary::Group> chosen = cloudlibrary::readGroups(
      json(R"({"items": [{"id": "2", "name": "Motors", "path": "Motors", "components": 50, "components_shown": 6},
                         {"id": "4", "name": "Small", "path": "Boxes/Small", "components": 3, "components_shown": 1},
                         {"id": "3", "name": "Boxes", "path": "Boxes", "components": 4}]})"));
  const QList<PartGroupMore> under =
      catalogue.toCome(chosen, QString(), true, {}, UnitsShown::Both, StandardsShown::Europe);
  CHECK(under.size() == 3 && under.value(0).shown == 0 && under.value(1).shown == 1 && under.value(2).shown == -1);
  const QJsonObject counting =
      cloudlibrary::groupCountsCommand(service, QStringLiteral("metric"), QStringLiteral("europe"));
  CHECK(counting.value(QStringLiteral("units")).toString() == QStringLiteral("metric"));
  CHECK(counting.value(QStringLiteral("region")).toString() == QStringLiteral("europe"));
  asked = catalogue.next(QString(), QStringLiteral("motors"), true);
  CHECK(asked && asked->group == QStringLiteral("motors") && asked->cursor == QStringLiteral("48"));
  CHECK(catalogue.take(asked.value_or(Catalogue::Question()), page(drive, motors, pro, 49, 50, QString())) ==
        Catalogue::Taken::Read);
  CHECK(catalogue.toCome(tree, QString(), true, {}).isEmpty());
  asked = catalogue.next(QString(), QStringLiteral("motors"), true);
  CHECK(asked && asked->group.isEmpty()); // the whole one next
  CHECK(catalogue.listed(true).size() == 100);
  // Off again: the closed ones are not listed, nothing is asked, and the
  // page on its way is dropped.
  CHECK(catalogue.listed(false).size() == 50);
  CHECK(!catalogue.next(QString(), QString(), false));
  CHECK(catalogue.take(asked.value_or(Catalogue::Question()),
                       page(drive, motors, pro, 1, 48, QStringLiteral("48"))) == Catalogue::Taken::Dropped);

  // Another search starts anew once it is answered; its counts are not known.
  asked = catalogue.next(QStringLiteral("part"), QString(), false);
  CHECK(asked && asked->text == QStringLiteral("part") && asked->cursor.isEmpty());
  CHECK(catalogue.components().size() == 100);
  CHECK(catalogue.toCome(tree, QStringLiteral("part"), true, {}).isEmpty());
  // The service lists only so deep: a full last page is the end, but a
  // group is asked for itself then.
  CHECK(catalogue.take(asked.value_or(Catalogue::Question()), page(grid, storage, open, 1, 48, QString())) ==
        Catalogue::Taken::Read);
  CHECK(catalogue.components().size() == 48);
  CHECK(!catalogue.next(QStringLiteral("part"), QString(), false));
  CHECK(catalogue.next(QStringLiteral("part"), QStringLiteral("storage"), false).has_value());
  // A search in the user's own language (mitcad#7930): the text, then the
  // English search it stands for, both of the group first; one that both
  // find is listed once, and nothing is asked again when both are read.
  const QString own = QStringLiteral("mutteri");
  const QStringList english{QStringLiteral("nut")};
  QStringList questions;
  while (const auto one = catalogue.next(own, QStringLiteral("storage/grid"), false, english)) {
    questions << QStringLiteral("%1 in %2").arg(one->asked, one->group);
    const int last = one->asked == own ? 1 : 3;
    if (catalogue.take(*one, page(grid, storage, open, 1, last, QString())) != Catalogue::Taken::Read ||
        questions.size() > 4) {
      break;
    }
  }
  CHECK(questions == QStringList({QStringLiteral("mutteri in storage/grid"), QStringLiteral("nut in storage/grid"),
                                  QStringLiteral("mutteri in "), QStringLiteral("nut in ")}));
  CHECK(catalogue.components().size() == 3);
  // Update: all is asked again.
  catalogue.clear();
  CHECK(!catalogue.reading() && catalogue.components().isEmpty());
  CHECK(catalogue.next(QString(), QString(), false).has_value());
}

// The groups the curators moved (mitcad#6930): a group's earlier paths lead
// to it, unless another group has that path now; a library of which some
// components are on this computer counts each of its components once.
void movedGroupTests() {
  const QList<cloudlibrary::Group> tree = cloudlibrary::readGroups(json(
      R"({"items": [{"id": "1", "name": "openGrid", "path": "Workshop/openGrid", "components": 10, "former_paths": []},
                    {"id": "2", "name": "Heavy", "path": "Workshop/openGrid/Heavy", "components": 5,
                     "former_paths": ["openGrid Heavy", "Grids/Heavy"]},
                    {"id": "3", "name": "Lite", "path": "Workshop/openGrid/Lite", "components": 1,
                     "former_paths": ["openGrid  Lite", "Bearings"]},
                    {"id": "4", "name": "Standard", "path": "Workshop/openGrid/Standard", "components": 4,
                     "former_paths": ["openGrid"]},
                    {"id": "5", "name": "Bearings", "path": "Bearings", "components": 0},
                    {"id": "6", "name": "Workshop", "path": "Workshop", "components": 10}]})"));
  const QHash<QString, QString> moved = cloudlibrary::movedGroups(tree);
  const QHash<QString, QString> expected{
      {QStringLiteral("opengrid heavy"), QStringLiteral("workshop/opengrid/heavy")},
      {QStringLiteral("grids/heavy"), QStringLiteral("workshop/opengrid/heavy")},
      {QStringLiteral("opengrid lite"), QStringLiteral("workshop/opengrid/lite")},
      {QStringLiteral("opengrid"), QStringLiteral("workshop/opengrid/standard")}};
  CHECK(moved == expected);
  // An older service does not say it.
  const QList<cloudlibrary::Group> untold =
      cloudlibrary::readGroups(json(R"({"items": [{"id": "1", "name": "Lite", "path": "Lite"}]})"));
  CHECK(untold.size() == 1 && cloudlibrary::movedGroups(untold).isEmpty());

  // A place at a group's path or at an earlier one is a Community place, in
  // any case; one that no group has had is a proposal (mitcad#6934).
  for (const char* place : {"Workshop/openGrid/Lite", "openGrid Lite", "opengrid heavy", " Grids / Heavy ", "openGrid",
                            "Bearings"}) {
    CHECK(cloudlibrary::isCommunityPlace(QString::fromLatin1(place), tree));
  }
  for (const char* place : {"openGrid Medium", "openGrid/Lite", "Grids", "Heavy", ""}) {
    CHECK(!cloudlibrary::isCommunityPlace(QString::fromLatin1(place), tree));
  }
  CHECK(cloudlibrary::isCommunityPlace(QStringLiteral("lite"), untold));
  CHECK(!cloudlibrary::isCommunityPlace(QStringLiteral("openGrid Lite"), untold));

  // Four of the ten on this computer, one of them in two of the groups; the
  // catalogue has read three of the others, and one that is here too.
  const auto component = [](const QString& key, const QString& home, const QStringList& others) {
    cloudlibrary::Component one;
    one.library = QStringLiteral("opengrid");
    one.key = key;
    one.groupPath = home;
    one.otherGroupPaths = others;
    return one;
  };
  const QString heavy = QStringLiteral("Workshop/openGrid/Heavy");
  const QString lite = QStringLiteral("Workshop/openGrid/Lite");
  const QString standard = QStringLiteral("Workshop/openGrid/Standard");
  const QList<cloudlibrary::Component> here{component(QStringLiteral("part-1"), heavy, {standard}),
                                            component(QStringLiteral("part-20"), standard, {}),
                                            component(QStringLiteral("part-21"), standard, {}),
                                            component(QStringLiteral("part-22"), lite, {})};
  cloudlibrary::CommunityCatalogue catalogue;
  CHECK(numbersOf(catalogue.toCome(tree, QString(), false, here)) ==
        QStringLiteral("workshop/opengrid 6, workshop/opengrid/heavy 4, workshop/opengrid/standard 1, workshop 6"));
  const auto asked = catalogue.next(QString(), QString(), false);
  CHECK(asked.has_value());
  const QJsonObject first =
      page(QStringLiteral("opengrid"), heavy, QStringLiteral("everyone"), 1, 4, QStringLiteral("4"));
  CHECK(catalogue.take(asked.value_or(cloudlibrary::CommunityCatalogue::Question()), first) ==
        cloudlibrary::CommunityCatalogue::Taken::Read);
  CHECK(numbersOf(catalogue.toCome(tree, QString(), false, here)) ==
        QStringLiteral("workshop/opengrid 3, workshop/opengrid/heavy 1, workshop/opengrid/standard 1, workshop 3"));
  // One that comes for a group its home is not in is in both, still one.
  const QString standardKey = QStringLiteral("workshop/opengrid/standard");
  const auto ofGroup = catalogue.next(QString(), standardKey, false);
  CHECK(ofGroup && ofGroup->group == standardKey);
  const QJsonObject second = page(QStringLiteral("opengrid"), heavy, QStringLiteral("everyone"), 2, 2, QString());
  CHECK(catalogue.take(ofGroup.value_or(cloudlibrary::CommunityCatalogue::Question()), second) ==
        cloudlibrary::CommunityCatalogue::Taken::Read);
  CHECK(catalogue.components().size() == 4);
  CHECK(catalogue.components().value(1).otherGroupPaths == QStringList{standardKey});
  CHECK(catalogue.components().value(2).otherGroupPaths.isEmpty());
  CHECK(cloudlibrary::pathOfKey(tree, standardKey) == standard);
  CHECK(cloudlibrary::pathOfKey(tree, QStringLiteral("opengrid")).isEmpty());
  CHECK(numbersOf(catalogue.toCome(tree, QString(), false, here)) ==
        QStringLiteral("workshop/opengrid 3, workshop/opengrid/heavy 1, workshop 3"));

  // The placement read for a library on this computer names its cache.
  const QString service = QStringLiteral("https://cloud.example.invalid");
  const QJsonObject kept =
      cloudlibrary::placementCommand(service, QStringLiteral("opengrid"), QStringLiteral("/data/libraries"));
  CHECK(kept.value(QStringLiteral("cmd")).toString() == QStringLiteral("library_placement"));
  CHECK(kept.value(QStringLiteral("cache")).toString() == QStringLiteral("/data/libraries"));
  CHECK(!cloudlibrary::placementCommand(service, QStringLiteral("opengrid")).contains(QStringLiteral("cache")));
}

// Update in Insert from Library (mitcad#6917).
void updateTests() {
  // The newest version that can be downloaded, and the one newer still that
  // needs a subscription.
  const auto version = [](const char* name, bool fetchable) {
    cloudlibrary::LibraryVersion one;
    one.version = QString::fromLatin1(name);
    one.access = fetchable ? QStringLiteral("everyone") : QStringLiteral("pro");
    one.fetchable = fetchable;
    return one;
  };
  const QJsonArray kept = json(R"json({"versions": [{"rev": "aaaaaaa1", "label": "v1.0.0", "text": "v1.0.0 (aaaaaaa)"}]})json")
                              .value(QStringLiteral("versions"))
                              .toArray();
  using cloudlibrary::newerVersions;
  const cloudlibrary::NewerVersions both =
      newerVersions(kept, {version("1.2.0", false), version("1.1.0", true), version("1.0.0", true)});
  CHECK(both.get == QStringLiteral("1.1.0"));
  CHECK(both.closed.version == QStringLiteral("1.2.0") && both.closed.access == QStringLiteral("pro"));
  const cloudlibrary::NewerVersions open = newerVersions(kept, {version("1.2.0", true), version("1.1.0", false)});
  CHECK(open.get == QStringLiteral("1.2.0") && open.closed.version.isEmpty());
  const cloudlibrary::NewerVersions closed = newerVersions(kept, {version("1.1.0", false), version("1.0.0", true)});
  CHECK(closed.get.isEmpty() && closed.closed.version == QStringLiteral("1.1.0"));
  const cloudlibrary::NewerVersions none = newerVersions(kept, {version("1.0.0", true), version("0.9.0", true)});
  CHECK(none.get.isEmpty() && none.closed.version.isEmpty());

  // The account's downloads of the day used up: the service's words; a
  // library's own limit does not stop the others; another refusal of many
  // requests keeps MitCad's words.
  const QJsonObject usedUp = json(
      R"({"error": {"class": "too_many_requests", "message": "too many attempts; try again later",
                    "detail": {"code": "too_many_requests",
                               "message": "Your daily download allowance is used up. It starts again at midnight UTC.",
                               "details": {"limit": "download.account", "retry_after_seconds": 3600}}}})");
  const QString words = QStringLiteral("Your daily download allowance is used up. It starts again at midnight UTC.");
  CHECK(cloudlibrary::dailyDownloadsUsedUp(usedUp));
  CHECK(cloudlibrary::fetchErrorText(usedUp, false) == words);
  const QJsonObject space = json(
      R"({"error": {"class": "too_many_requests", "message": "x",
                    "detail": {"message": "Today's download allowance of this space is used up.",
                               "details": {"limit": "download.space"}}}})");
  CHECK(!cloudlibrary::dailyDownloadsUsedUp(space));
  CHECK(cloudlibrary::errorText(space) == QStringLiteral("Today's download allowance of this space is used up."));
  const QJsonObject burst = json(
      R"({"error": {"class": "too_many_requests", "message": "x",
                    "detail": {"message": "Too many requests at once.", "details": {"limit": "burst.account"}}}})");
  CHECK(!cloudlibrary::dailyDownloadsUsedUp(burst));
  CHECK(cloudlibrary::errorText(burst).startsWith(QStringLiteral("MitCad Cloud has had many requests")));
  CHECK(!cloudlibrary::dailyDownloadsUsedUp(json(R"({"error": null})")));
  // No account: about downloading, not about sending a library.
  CHECK(cloudlibrary::fetchErrorText(json(R"({"error": {"class": "signed_out", "message": "x"}})"), true) ==
        QStringLiteral("Downloading a library needs a MitCad Cloud account: sign in first."));

  // The report: nothing newer.
  cloudlibrary::UpdateReport report;
  CHECK(report.fine());
  CHECK(cloudlibrary::updateReportText(report) ==
        QStringLiteral("The libraries on this computer have no newer versions."));
  // Some updated, some failed.
  report.updated << qMakePair(QStringLiteral("Example bolts"), QStringLiteral("1.1.0"))
                 << qMakePair(QStringLiteral("Many pins"), QStringLiteral("2.0.0"));
  CHECK(report.fine());
  CHECK(cloudlibrary::updateReportText(report) ==
        QStringLiteral("Updated:\nExample bolts 1.1.0\nMany pins 2.0.0\n\n"
                       "Components already in a design keep their versions."));
  report.failed << qMakePair(QStringLiteral("Precision pins 1.1.0"),
                             cloudlibrary::subscriptionText(QStringLiteral("pro")));
  CHECK(!report.fine());
  CHECK(cloudlibrary::updateReportText(report) ==
        QStringLiteral("Updated:\nExample bolts 1.1.0\nMany pins 2.0.0\n\nNot updated:\nPrecision pins 1.1.0: %1\n\n"
                       "Components already in a design keep their versions.")
            .arg(cloudlibrary::subscriptionText(QStringLiteral("pro"))));
  // The daily limit used up: the libraries left, and the service's words.
  cloudlibrary::UpdateReport limited;
  limited.updated << qMakePair(QStringLiteral("Example bolts"), QStringLiteral("1.1.0"));
  limited.left << QStringLiteral("Many pins 2.0.0") << QStringLiteral("Spacers 1.4.0");
  limited.limit = words;
  CHECK(!limited.fine());
  CHECK(cloudlibrary::updateReportText(limited) ==
        QStringLiteral("Updated:\nExample bolts 1.1.0\n\nNot downloaded:\nMany pins 2.0.0\nSpacers 1.4.0\n\n%1\n\n"
                       "Components already in a design keep their versions.")
            .arg(words));
  // Canceled: what came before it stays, or nothing had come.
  cloudlibrary::UpdateReport canceled;
  canceled.canceled = true;
  CHECK(canceled.fine());
  CHECK(cloudlibrary::updateReportText(canceled) ==
        QStringLiteral("Update was canceled. No newer version was downloaded."));
  canceled.updated << qMakePair(QStringLiteral("Example bolts"), QStringLiteral("1.1.0"));
  canceled.left << QStringLiteral("Many pins 2.0.0");
  CHECK(cloudlibrary::updateReportText(canceled) ==
        QStringLiteral("Update was canceled. The versions downloaded before that stay on this computer.\n\n"
                       "Updated:\nExample bolts 1.1.0\n\nNot downloaded:\nMany pins 2.0.0\n\n"
                       "Components already in a design keep their versions."));
  // No account and no sign-in: the newer versions by name.
  cloudlibrary::UpdateReport signedOut;
  signedOut.signedOut = true;
  signedOut.left << QStringLiteral("Many pins 2.0.0");
  CHECK(cloudlibrary::updateReportText(signedOut) ==
        QStringLiteral("Newer versions not downloaded, because that needs a MitCad Cloud account:\nMany pins 2.0.0"));
}

// The badges of a component's item (mitcad#7305), which its tile and its
// details both show: the four texts, and Community when the answer does not
// say whose library it is.
void badgeTests() {
  const QJsonObject answer = json(
      R"({"items": [
            {"library": {"key": "pipe-fittings", "official": true}, "key": "tee", "verified": false},
            {"library": {"key": "pipe-fittings", "official": true}, "key": "elbow", "verified": true},
            {"library": {"key": "example-bolts", "official": false}, "key": "hex-bolt", "verified": false},
            {"library": {"key": "example-bolts", "official": false}, "key": "stud", "verified": true},
            {"library": {"key": "older"}, "key": "nut"},
            {"library": {"key": "older"}, "key": "washer", "verified": true}],
          "next_cursor": "p2"})");
  const QStringList wanted{QStringLiteral("MitCad"),    QStringLiteral("MitCad · Verified"),
                           QStringLiteral("Community"), QStringLiteral("Community · Verified"),
                           QStringLiteral("Community"), QStringLiteral("Community · Verified")};
  const auto badges = [](const QList<cloudlibrary::Component>& components) {
    QStringList texts;
    for (const cloudlibrary::Component& component : components) {
      texts << cloudlibrary::badgesText(cloudlibrary::componentItem(component));
    }
    return texts;
  };
  CHECK(badges(cloudlibrary::readComponents(answer)) == wanted);
  CHECK(cloudlibrary::badgesText(QJsonObject()) == QStringLiteral("Community"));

  // What was read before MitCad Cloud could not be reached keeps them.
  cloudlibrary::CommunityCatalogue catalogue;
  const auto first = catalogue.next(QString(), QString(), false);
  CHECK(first.has_value());
  if (first) {
    CHECK(catalogue.take(*first, answer) == cloudlibrary::CommunityCatalogue::Taken::Read);
  }
  const auto second = catalogue.next(QString(), QString(), false);
  CHECK(second.has_value());
  if (second) {
    CHECK(catalogue.take(*second, json(R"({"error": {"class": "network", "message": "x"}})")) ==
          cloudlibrary::CommunityCatalogue::Taken::Failed);
  }
  CHECK(badges(catalogue.listed(false)) == wanted);

  // The library's page says whose it is, and a web page's link.
  CHECK(cloudlibrary::readOfficial(json(R"({"library": {"key": "pipe-fittings", "official": true}})")));
  CHECK(!cloudlibrary::readOfficial(json(R"({"library": {"key": "example-bolts", "official": false}})")));
  CHECK(!cloudlibrary::readOfficial(json(R"({"library": {"key": "older"}})")));
  const cloudlibrary::LinkedComponent linked = cloudlibrary::readLinkedComponent(json(
      R"({"component": {"library": {"key": "pipe-fittings", "official": true, "version": "1.0.0"}, "key": "tee"}})"));
  CHECK(cloudlibrary::badgesText(cloudlibrary::componentItem(linked.component)) == QStringLiteral("MitCad"));
}

// Versions that need a newer MitCad (mitcad#7272): marked, never the one
// chosen, got or counted as newer, and told.
void needsMitcadTests() {
  const QString needs = QStringLiteral("Example bolts needs MitCad 999.0.0 or newer.");
  const QString waits = QStringLiteral("A newer version of Example bolts needs MitCad 999.0.0 or newer.");
  const QList<cloudlibrary::LibraryVersion> cloud = cloudlibrary::readVersions(json(
      R"({"library": {"versions": [
          {"version": "1.3.0", "state": "approved", "needs_mitcad": {"library": "Example bolts", "mitcad": "999.0.0"}},
          {"version": "1.2.0", "state": "approved", "needs_mitcad": {"library": "Example bolts", "mitcad": "998.0.0"}},
          {"version": "1.1.0", "state": "approved", "needs_mitcad": null},
          {"version": "1.0.0", "state": "approved"}]}})"));
  CHECK(cloud.size() == 4);
  CHECK(cloud.value(0).needsMitcad == QStringLiteral("999.0.0"));
  CHECK(cloud.value(2).needsMitcad.isEmpty() && cloud.value(3).needsMitcad.isEmpty());
  CHECK(cloudlibrary::versionLabel(cloud.value(0)) == QStringLiteral("1.3.0 (needs MitCad 999.0.0)"));
  CHECK(cloudlibrary::needsMitcadText(QStringLiteral("Example bolts"), QStringLiteral("999.0.0")) == needs);
  CHECK(cloudlibrary::newerNeedsMitcadText(QStringLiteral("Example bolts"), QStringLiteral("999.0.0")) == waits);

  // Not on this computer: the newest that works instead of the catalogue's;
  // the catalogue's when none does.
  CHECK(cloudlibrary::versionShown(cloud, QStringLiteral("1.3.0")) == QStringLiteral("1.1.0"));
  CHECK(cloudlibrary::versionShown(cloud, QStringLiteral("1.0.0")) == QStringLiteral("1.0.0"));
  CHECK(cloudlibrary::versionShown(cloud.mid(0, 2), QStringLiteral("1.3.0")) == QStringLiteral("1.3.0"));
  CHECK(cloudlibrary::versionShown({}, QStringLiteral("1.3.0")) == QStringLiteral("1.3.0"));
  CHECK(cloudlibrary::waitingVersion(cloud, QStringLiteral("1.1.0")).version == QStringLiteral("1.3.0"));
  CHECK(cloudlibrary::waitingVersion(cloud, QStringLiteral("1.3.0")).version.isEmpty());

  // 1.0.0 on this computer, and 1.2.0 kept by a newer MitCad.
  const QJsonArray kept =
      json(R"json({"versions": [{"rev": "bbbbbbb1", "label": "v1.2.0", "text": "v1.2.0 (bbbbbbb)",
                                "needs_mitcad": {"library": "Example bolts", "mitcad": "998.0.0"}},
                               {"rev": "aaaaaaa1", "label": "v1.0.0", "text": "v1.0.0 (aaaaaaa)",
                                "needs_mitcad": null}]})json")
          .value(QStringLiteral("versions"))
          .toArray();
  CHECK(cloudlibrary::keptVersionText(kept.at(0).toObject()) == QStringLiteral("v1.2.0 (needs MitCad 998.0.0)"));
  CHECK(cloudlibrary::keptVersionText(kept.at(1).toObject()) == QStringLiteral("v1.0.0 (aaaaaaa)"));
  const QList<cloudlibrary::OfferedVersion> offered = cloudlibrary::offeredVersions(kept, cloud);
  CHECK(offered.size() == 4);
  CHECK(offered.value(0).text == QStringLiteral("1.3.0 (needs MitCad 999.0.0)"));
  CHECK(offered.value(1).downloaded() && offered.value(1).needsMitcad == QStringLiteral("998.0.0"));
  CHECK(cloudlibrary::preferredVersion(offered) == 2);
  CHECK(cloudlibrary::versionToGet(offered) == QStringLiteral("1.1.0"));
  CHECK(cloudlibrary::newerVersion(kept, cloud) == QStringLiteral("1.1.0"));
  const cloudlibrary::NewerVersions newer = cloudlibrary::newerVersions(kept, cloud);
  CHECK(newer.get == QStringLiteral("1.1.0") && newer.closed.version.isEmpty());
  CHECK(newer.waiting.version == QStringLiteral("1.3.0"));
  // Only a version for a newer MitCad is newer: Update gets nothing.
  const QList<cloudlibrary::LibraryVersion> only{cloud.value(0), cloud.value(3)};
  const cloudlibrary::NewerVersions none = cloudlibrary::newerVersions(kept, only);
  CHECK(none.get.isEmpty() && none.closed.version.isEmpty() && none.waiting.version == QStringLiteral("1.3.0"));
  // Nothing that works: none is got by itself.
  CHECK(cloudlibrary::versionToGet(cloudlibrary::offeredVersions({}, cloud.mid(0, 2))).isEmpty());

  // The core's fields and its refusal in words.
  const QJsonObject answer =
      json(R"({"needs_mitcad": null, "newer_needs_mitcad": {"library": "Example bolts", "mitcad": "999.0.0"}})");
  CHECK(cloudlibrary::needsMitcadOf(answer).isEmpty());
  CHECK(cloudlibrary::newerNeedsMitcadOf(answer) == waits);
  CHECK(cloudlibrary::errorText(json(R"({"error": {"class": "needs_mitcad", "message": "x",
      "detail": {"library": "Example bolts", "mitcad": "999.0.0"}}})")) == needs);
  CHECK(cloudlibrary::infoCommand(QStringLiteral("https://cloud.example.invalid"), QStringLiteral("example-bolts"),
                                  QStringLiteral("/data/libraries"))
            .value(QStringLiteral("cache"))
            .toString() == QStringLiteral("/data/libraries"));

  // Update's report: told, and no failure.
  cloudlibrary::UpdateReport report;
  report.waiting << waits;
  CHECK(report.fine());
  CHECK(cloudlibrary::updateReportText(report) == waits);
}

} // namespace

int cloudLibraryDataTests() {
  commandTests();
  readTests();
  reviewTests();
  placementTests();
  errorTests();
  publishTests();
  installedCommunityTests();
  voteTests();
  reportTests();
  linkedComponentTests();
  subscriberTests();
  catalogueTests();
  movedGroupTests();
  updateTests();
  badgeTests();
  needsMitcadTests();
  return failures;
}

MITCAD_UNIT_TEST(cloudLibraryDataTests);
