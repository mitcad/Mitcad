// SPDX-License-Identifier: MIT
// The Community library as plain data (mitcad#2776, cloud/CloudLibraryData.hpp):
// the commands the Library Manager, the group picker and Insert from Library
// send; the tree, the catalogue's components, the review states, the changes
// against the last approved version and the curated placement read from the
// core's answers; the review in words with the curator's reasons per
// component named by the components' names; refusals in words; Publish to
// Library's ids made from names and its version step (mitcad#2907); a
// catalogue component's picture and rows, and library_info's versions with
// their sizes (mitcad#4070).
#include "UnitTests.hpp"
#include "cloud/CloudLibraryData.hpp"

#include <cstdio>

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
  const QJsonObject ofLibrary = cloudlibrary::libraryComponentsCommand(service, QStringLiteral("gridfinity"));
  CHECK(ofLibrary.value(QStringLiteral("cmd")).toString() == QStringLiteral("library_components"));
  CHECK(ofLibrary.value(QStringLiteral("library")).toString() == QStringLiteral("gridfinity"));
  const QJsonObject submit = cloudlibrary::submitCommand(service, QStringLiteral("/lib"), QStringLiteral("/stage"),
                                                         QStringLiteral("  "));
  CHECK(submit.value(QStringLiteral("cmd")).toString() == QStringLiteral("library_submit"));
  CHECK(!submit.contains(QStringLiteral("notes")));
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
          "fields": ["description"], "missing": [], "published": true,
          "review": {"version": "1.0.0", "state": "approved", "reason": "", "rejected": []}})"));
  CHECK(changes.baseVersion == QStringLiteral("1.0.0"));
  CHECK(changes.added == QStringList{QStringLiteral("plate")});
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

  // Both got: nothing to download, nothing newer; numbers compared as
  // numbers (0.10.0 after 0.9.0), a kept commit without a tag last.
  const QJsonArray both =
      json(R"json({"versions": [{"rev": "bbbbbbb1", "label": "v0.2.0", "text": "v0.2.0 (bbbbbbb)"},
                            {"rev": "aaaaaaa1", "label": "v0.1.0", "text": "v0.1.0 (aaaaaaa)"}]})json")
          .value(QStringLiteral("versions"))
          .toArray();
  CHECK(cloudlibrary::offeredVersions(both, cloud).size() == 2);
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

} // namespace

int cloudLibraryDataTests() {
  commandTests();
  readTests();
  reviewTests();
  placementTests();
  errorTests();
  publishTests();
  installedCommunityTests();
  return failures;
}

MITCAD_UNIT_TEST(cloudLibraryDataTests);
