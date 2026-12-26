// SPDX-License-Identifier: MIT
// Insert from Community (mitcad#2360, cloud/CommunityPart.hpp,
// cloud/CommunityData.hpp, cloud/CloudCommunity.hpp): Show drafts passed to
// the search (mitcad-cloud#54) and drafts read from the cards and the
// publication; the part's command with the cache of Community parts and
// its answer read; nothing sent while MitCad Cloud is off; the design
// chosen in a publication with several; the component's Community
// properties, with the attribution only where the license asks for it;
// their set_property commands; the undo step's label; the logs' line of
// the cards. mitcad#3997: a draft's card asks for its project's picture
// (and one that failed is asked for again); a publication of several
// designs or a component library says so on its card and in its details
// and offers its designs by readable names.
#include "UnitTests.hpp"
#include "cloud/CloudCommunity.hpp"
#include "cloud/CommunityData.hpp"
#include "cloud/CommunityPart.hpp"

#include <cstdio>

#include <QByteArray>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVariant>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "insert_community.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject parse(const char* json) { return QJsonDocument::fromJson(QByteArray(json)).object(); }

// CC BY 4.0 asks for attribution, CC0 does not.
community::Meta meta() {
  return community::readMeta(parse(R"({"categories": ["Mechanical"], "licences": [
      {"id": "CC-BY-4.0", "name": "CC BY 4.0", "attribution": true, "fork_to": ["CC-BY-4.0"], "rule": "Credit."},
      {"id": "CC0-1.0", "name": "CC0 1.0", "attribution": false, "fork_to": ["CC0-1.0"], "rule": "Free."}],
      "error": null, "session": null})"));
}

// The core's answer of publication_part for a part with two designs.
const char* kPart = R"json({"root": "/cache/0123456789abcdef/pub-1",
    "designs": ["/cache/0123456789abcdef/pub-1/gear.mitcad", "/cache/0123456789abcdef/pub-1/parts/ring.mitcad"],
    "cached": false,
    "part": {"format": "mitcad-community-part", "version": 1, "service": "https://cloud.example",
             "publication": {"id": "pub-1", "short_id": "p1", "url": "https://cloud.example/m/p1",
                             "title": "Planetary gear set", "licence": "CC-BY-4.0", "author": "Cleo Example",
                             "project_id": "proj-9", "created_at": "2026-11-20T10:00:00Z",
                             "attribution_line": "Planetary gear set by Cleo Example (CC-BY-4.0)",
                             "state": "published"},
             "fork": {"project_id": "fork-1", "licence": "CC-BY-4.0", "reused": false},
             "designs": [{"path": "gear.mitcad"}, {"path": "parts/ring.mitcad"}]},
    "error": null, "session": null})json";

void searchTests() {
  const QString service = QStringLiteral("https://cloud.example");
  community::Query query;
  QJsonObject cmd = community::projectsCommand(service, query);
  CHECK(cmd.value(QStringLiteral("cmd")).toString() == QLatin1String("community_projects"));
  CHECK(!cmd.contains(QStringLiteral("include_drafts"))); // published only by default
  query.includeDrafts = true;
  query.text = QStringLiteral(" hex ");
  cmd = community::projectsCommand(service, query);
  CHECK(cmd.value(QStringLiteral("include_drafts")).toBool());
  CHECK(cmd.value(QStringLiteral("q")).toString() == QLatin1String("hex"));
  // The publications' search has no drafts.
  CHECK(!community::searchCommand(service, query).contains(QStringLiteral("include_drafts")));
  cmd = community::draftCommand(service, QStringLiteral("proj-6"));
  CHECK(cmd.value(QStringLiteral("cmd")).toString() == QLatin1String("project_public"));
  CHECK(cmd.value(QStringLiteral("project_id")).toString() == QLatin1String("proj-6"));

  // Explore over projects' cards: a published one by its publication, a
  // draft by its project.
  const community::Page page = community::readProjectPage(parse(R"({"items": [
      {"id": "proj-1", "name": "Planetary gears", "title": "Planetary gear set", "state": "published",
       "licence": "CC-BY-4.0", "publication_short_id": "p1", "owner": {"name": "Cleo Example"},
       "thumbnail_ord": 0},
      {"id": "proj-6", "name": "Desk organizer", "title": "", "state": "draft", "licence": "CC-BY-4.0",
       "publication_short_id": null, "owner": {"name": "Cleo Example"}, "thumbnail_ord": 2}],
      "total": 6, "next_cursor": null, "error": null, "session": null})"));
  CHECK(page.cards.size() == 2);
  CHECK(!page.cards.at(0).draft);
  CHECK(page.cards.at(0).shortId == QLatin1String("p1"));
  CHECK(page.cards.at(0).publicationRef == QLatin1String("p1"));
  CHECK(page.cards.at(0).projectId == QLatin1String("proj-1"));
  CHECK(page.cards.at(0).author == QLatin1String("Cleo Example"));
  CHECK(page.cards.at(0).thumbnailOrd == 0);
  CHECK(page.cards.at(1).draft);
  CHECK(page.cards.at(1).shortId == QLatin1String("proj-6"));
  CHECK(page.cards.at(1).publicationRef.isEmpty());
  CHECK(page.cards.at(1).title == QLatin1String("Desk organizer")); // its name without a title
  CHECK(page.cards.at(1).thumbnailOrd == -1); // no publication to fetch it from
  CHECK(page.cards.at(1).pictureProject.isEmpty());
  CHECK(community::hasThumbnail(page.cards.at(0)));
  CHECK(!community::hasThumbnail(page.cards.at(1)));
  CHECK(page.total == 6);
  CHECK(community::insertCardsLine(page.cards, page.total) ==
        QLatin1String("Insert from Community cards: 2 of 6 (p1 Planetary gear set | proj-6 Desk organizer (draft))"));
  CHECK(community::insertCardsLine({}, 0) == QLatin1String("Insert from Community cards: 0 of 0"));

  // A draft's page: no publication, its project the key.
  const community::Publication d = community::readDraft(parse(R"({"project": {
      "id": "proj-6", "name": "Desk organizer", "title": "Desk organizer", "licence": "CC-BY-4.0",
      "state": "draft", "owner": {"name": "Cleo Example"}, "newest_at": "2026-11-21T08:00:00Z",
      "files": [{"file_id": "f1", "path": "desk-organizer.mitcad"}, {"file_id": "f2", "path": "notes.txt"}]},
      "error": null, "session": null})"));
  CHECK(d.draft);
  CHECK(d.projectId == QLatin1String("proj-6"));
  CHECK(d.shortId == QLatin1String("proj-6"));
  CHECK(d.designs == 2);
  CHECK(d.designPaths == QStringList({QStringLiteral("desk-organizer.mitcad"), QStringLiteral("notes.txt")}));
  CHECK(d.attributionLine == QLatin1String("Desk organizer by Cleo Example (CC-BY-4.0)"));
  CHECK(!community::readDraft(community::offAnswer()).draft);

  const community::Publication p = community::readPublication(parse(R"({"publication": {
      "id": "pub-1", "short_id": "p1", "title": "Planetary gear set", "licence": "CC-BY-4.0",
      "project_id": "proj-1", "created_at": "2026-11-21T08:00:00Z",
      "designs": [{"file_id": "f1", "path": "gear.mitcad"}]}, "error": null, "session": null})"));
  CHECK(!p.draft);
  CHECK(p.projectId == QLatin1String("proj-1"));
  CHECK(p.designPaths == QStringList({QStringLiteral("gear.mitcad")}));
}

// A CloudCommunity whose commands are recorded and answered at once.
struct Recorder {
  bool on = true;
  // A picture's command answered without an error writes its file, as the
  // core does.
  bool writes = false;
  QList<QJsonObject> sent;
  QList<QJsonObject> answers;
  QString account = QStringLiteral("account-1");

  CloudCommunity::Host host() {
    CloudCommunity::Host host;
    host.enabled = [this] { return on; };
    host.service = [] { return QStringLiteral("https://cloud.example"); };
    host.run = [this](const QJsonObject& command, CloudCommunity::Answer done) {
      sent << command;
      const QJsonObject answer =
          answers.isEmpty() ? QJsonObject{{QStringLiteral("error"), QJsonValue()}} : answers.takeFirst();
      const QString path = command.value(QStringLiteral("path")).toString();
      if (writes && !path.isEmpty() && !answer.value(QStringLiteral("error")).isObject()) {
        QDir().mkpath(QFileInfo(path).absolutePath());
        QFile file(path);
        if (file.open(QIODevice::WriteOnly)) {
          file.write("png");
        }
      }
      done(answer);
    };
    host.account = [] { return true; };
    host.caller = [this] { return account; };
    return host;
  }
};

// A draft's thumbnail is its project's picture (mitcad#3997).
void draftPictureTests() {
  const community::Page page = community::readProjectPage(parse(R"({"items": [
      {"id": "proj-6", "name": "Desk organizer", "state": "draft", "publication_short_id": null,
       "thumbnail_ord": null, "thumbnail_picture": {"project": "proj-6", "picture": "", "version": "0a1b2c3d"}},
      {"id": "proj-7", "name": "Fixtures", "state": "draft", "publication_short_id": null,
       "thumbnail_ord": null, "thumbnail_picture": {"project": "proj-7", "picture": "pic-2", "version": ""}},
      {"id": "proj-1", "name": "Planetary gears", "state": "published", "publication_short_id": "p1",
       "thumbnail_ord": 0, "thumbnail_picture": null}],
      "total": 3, "next_cursor": null, "error": null, "session": null})"));
  CHECK(page.cards.size() == 3);
  const community::Card& preview = page.cards.at(0);
  CHECK(preview.draft && preview.thumbnailOrd == -1);
  CHECK(preview.pictureProject == QLatin1String("proj-6"));
  CHECK(preview.pictureId.isEmpty());
  CHECK(preview.pictureVersion == QLatin1String("0a1b2c3d"));
  CHECK(community::hasThumbnail(preview));
  CHECK(page.cards.at(1).pictureId == QLatin1String("pic-2"));
  CHECK(page.cards.at(2).pictureProject.isEmpty()); // its publication's file

  const QString service = QStringLiteral("https://cloud.example");
  QJsonObject cmd = community::projectPictureCommand(service, preview, QStringLiteral("/kept/a.png"));
  CHECK(cmd.value(QStringLiteral("cmd")).toString() == QLatin1String("project_picture"));
  CHECK(cmd.value(QStringLiteral("project")).toString() == QLatin1String("proj-6"));
  CHECK(!cmd.contains(QStringLiteral("picture")));
  CHECK(cmd.value(QStringLiteral("version")).toString() == QLatin1String("0a1b2c3d"));
  CHECK(cmd.value(QStringLiteral("path")).toString() == QLatin1String("/kept/a.png"));
  cmd = community::projectPictureCommand(service, page.cards.at(1), QStringLiteral("/kept/b.png"));
  CHECK(cmd.value(QStringLiteral("picture")).toString() == QLatin1String("pic-2"));
  CHECK(!cmd.contains(QStringLiteral("version")));

  QTemporaryDir kept;
  CHECK(kept.isValid());
  qputenv("MITCAD_THUMBNAIL_DIR", kept.path().toUtf8());
  // Kept by the project, the picture and the preview's version: a newer
  // preview is another file; none without a project picture.
  const QString path = community::projectPicturePath(service, preview);
  CHECK(path.startsWith(QDir(kept.path()).filePath(QStringLiteral("community/"))));
  community::Card newer = preview;
  newer.pictureVersion = QStringLiteral("9f8e7d6c");
  CHECK(community::projectPicturePath(service, newer) != path);
  CHECK(community::projectPicturePath(service, page.cards.at(2)).isEmpty());
  CHECK(community::projectPicturePath(service, preview) != community::picturePath(service, QStringLiteral("p1"), 0));

  // The window's cloud asks for it with project_picture; a published card
  // with publication_file. One that failed is asked for again.
  Recorder recorder;
  recorder.writes = true;
  CloudCommunity cloud(recorder.host());
  recorder.answers = {parse(R"({"error": {"class": "too_many_requests", "message": "x", "detail": null}})")};
  QString got = QStringLiteral("<none>");
  cloud.cardPicture(preview, [&got](const QString& file) { got = file; });
  CHECK(recorder.sent.size() == 1);
  CHECK(recorder.sent.last().value(QStringLiteral("cmd")).toString() == QLatin1String("project_picture"));
  CHECK(recorder.sent.last().value(QStringLiteral("path")).toString() == path);
  CHECK(got.isEmpty()); // failed
  CHECK(!QFile::exists(path));
  cloud.cardPicture(preview, [&got](const QString& file) { got = file; });
  CHECK(recorder.sent.size() == 2); // asked for again
  CHECK(got == path);
  CHECK(QFile::exists(path));
  // Kept: no call.
  cloud.cardPicture(preview, [&got](const QString& file) { got = file; });
  CHECK(recorder.sent.size() == 2);
  CHECK(got == path);
  cloud.cardPicture(page.cards.at(2), [](const QString&) {});
  CHECK(recorder.sent.last().value(QStringLiteral("cmd")).toString() == QLatin1String("publication_file"));
  CHECK(recorder.sent.last().value(QStringLiteral("ref")).toString() == QLatin1String("p1"));
  qunsetenv("MITCAD_THUMBNAIL_DIR");
}

// What a publication holds (mitcad#3997): its designs by readable names, a
// component library, and the card's note.
void contentsTests() {
  CHECK(community::designName(QStringLiteral("gridfinity/gridfinity-baseplate.mitcad")) ==
        QLatin1String("Gridfinity baseplate"));
  CHECK(community::designName(QStringLiteral("gridfinity_bin.MITCAD")) == QLatin1String("Gridfinity bin"));
  CHECK(community::designName(QStringLiteral("boards/openGrid Lite.mitcad")) == QLatin1String("openGrid Lite"));

  community::Publication gridfinity;
  gridfinity.shortId = QStringLiteral("p9");
  gridfinity.designPaths = {QStringLiteral("gridfinity/gridfinity-baseplate.mitcad"),
                            QStringLiteral("gridfinity/gridfinity-bin.mitcad"),
                            QStringLiteral("gridfinity/gridfinity-drawer.mitcad"), QStringLiteral(".mitcad/preview.png")};
  const QVector<community::DesignChoice> choices = community::designChoices(gridfinity);
  CHECK(choices.size() == 3);
  CHECK(choices.at(0).name == QLatin1String("Gridfinity baseplate"));
  CHECK(choices.at(0).path == QLatin1String("gridfinity/gridfinity-baseplate.mitcad"));
  CHECK(choices.at(2).name == QLatin1String("Gridfinity drawer"));
  CHECK(!community::isLibrary(gridfinity));
  CHECK(community::contentsText(gridfinity) ==
        QLatin1String("3 designs: Gridfinity baseplate, Gridfinity bin and Gridfinity drawer."));
  // Its card says so once its details are read; a draft's says Draft too.
  community::Card card;
  card.shortId = QStringLiteral("p9");
  CHECK(community::cardNote(card, nullptr).isEmpty());
  CHECK(community::cardNote(card, &gridfinity) == QLatin1String("3 designs"));
  card.draft = true;
  CHECK(community::cardNote(card, nullptr) == QLatin1String("Draft"));
  CHECK(community::cardNote(card, &gridfinity) == QString::fromUtf8("Draft · 3 designs"));

  // A component library: its manifest among its files.
  community::Publication library = gridfinity;
  library.designPaths << QStringLiteral("gridfinity/mitcad-library.json");
  CHECK(community::isLibrary(library));
  CHECK(community::contentsText(library).startsWith(QLatin1String("A component library of 3 designs: ")));
  card.draft = false;
  CHECK(community::cardNote(card, &library) == QLatin1String("Component library"));

  // One design; none.
  community::Publication one;
  one.designPaths = {QStringLiteral("hex-key-holder.mitcad")};
  CHECK(community::contentsText(one) == QLatin1String("One design."));
  CHECK(community::cardNote(card, &one).isEmpty());
  community::Publication none;
  none.designPaths = {QStringLiteral("notes.txt")};
  CHECK(community::designChoices(none).isEmpty());
  CHECK(community::contentsText(none) == QLatin1String("No MitCad design to insert."));

  // Two designs of one name: each with its folder.
  community::Publication twins;
  twins.designPaths = {QStringLiteral("small/bin.mitcad"), QStringLiteral("large/bin.mitcad")};
  const QVector<community::DesignChoice> named = community::designChoices(twins);
  CHECK(named.size() == 2);
  CHECK(named.at(0).name == QLatin1String("Bin (small)"));
  CHECK(named.at(1).name == QLatin1String("Bin (large)"));
}

void partTests() {
  community::Publication published;
  published.shortId = QStringLiteral("p1");
  published.projectId = QStringLiteral("proj-1");
  const QJsonObject cmd = community::partCommand(QStringLiteral("https://cloud.example"), published,
                                                 QStringLiteral("CC-BY-4.0"), QStringLiteral("/cache"));
  CHECK(cmd.value(QStringLiteral("cmd")).toString() == QLatin1String("publication_part"));
  CHECK(cmd.value(QStringLiteral("ref")).toString() == QLatin1String("p1"));
  CHECK(!cmd.contains(QStringLiteral("project")));
  CHECK(cmd.value(QStringLiteral("dir")).toString() == QLatin1String("/cache"));
  CHECK(cmd.value(QStringLiteral("licence")).toString() == QLatin1String("CC-BY-4.0"));
  CHECK(!community::partCommand(QStringLiteral("https://cloud.example"), published, QString(),
                                QStringLiteral("/cache"))
             .contains(QStringLiteral("licence")));
  // A draft by its project (mitcad-cloud#54: no publication).
  community::Publication draft;
  draft.draft = true;
  draft.projectId = QStringLiteral("proj-6");
  draft.shortId = draft.projectId;
  const QJsonObject draftCmd =
      community::partCommand(QStringLiteral("https://cloud.example"), draft, QString(), QStringLiteral("/cache"));
  CHECK(draftCmd.value(QStringLiteral("project")).toString() == QLatin1String("proj-6"));
  CHECK(!draftCmd.contains(QStringLiteral("ref")));

  const community::Part part = community::readPart(parse(kPart));
  CHECK(part.read);
  CHECK(!part.cached);
  CHECK(part.designs.size() == 2);
  CHECK(part.shortId == QLatin1String("p1"));
  CHECK(part.publicationId == QLatin1String("pub-1"));
  CHECK(part.projectId == QLatin1String("proj-9"));
  CHECK(part.author == QLatin1String("Cleo Example"));
  CHECK(part.url == QLatin1String("https://cloud.example/m/p1"));
  CHECK(!part.draft);
  // The design chosen, else the first.
  CHECK(community::partDesign(part, QString()) == part.designs.at(0));
  CHECK(community::partDesign(part, QStringLiteral("parts/ring.mitcad")) == part.designs.at(1));
  CHECK(community::partDesign(part, QStringLiteral("gone.mitcad")) == part.designs.at(0));
  CHECK(community::partDesign(community::Part(), QString()).isEmpty());
  // A failure reads as no part.
  CHECK(!community::readPart(community::offAnswer()).read);

  // The cache of Community parts: the tests' folder when given.
  qputenv("MITCAD_COMMUNITY_PARTS_DIR", QByteArray("/somewhere/parts/"));
  CHECK(community::partsFolder() == QLatin1String("/somewhere/parts"));
  qunsetenv("MITCAD_COMMUNITY_PARTS_DIR");
  CHECK(community::partsFolder().endsWith(QLatin1String("community-parts")) || community::partsFolder().isEmpty());
}

QString valueOf(const QVector<community::PartProperty>& properties, const char* key) {
  for (const community::PartProperty& property : properties) {
    if (property.key == QLatin1String(key)) {
      return property.value;
    }
  }
  return QStringLiteral("<none>");
}

void propertyTests() {
  const community::Meta m = meta();
  community::Part part = community::readPart(parse(kPart));
  QVector<community::PartProperty> properties = community::partProperties(part, m);
  QStringList keys;
  for (const community::PartProperty& property : properties) {
    keys << property.key;
  }
  CHECK(keys == QStringList({QStringLiteral("Title"), QStringLiteral("Author"), QStringLiteral("License"),
                             QStringLiteral("Attribution"), QStringLiteral("Page"), QStringLiteral("Publication"),
                             QStringLiteral("Project"), QStringLiteral("Published"), QStringLiteral("State")}));
  CHECK(valueOf(properties, "License") == QLatin1String("CC-BY-4.0"));
  CHECK(valueOf(properties, "Attribution") == QLatin1String("Planetary gear set by Cleo Example (CC-BY-4.0)"));
  CHECK(valueOf(properties, "Published") == QLatin1String("2026-11-20"));
  CHECK(valueOf(properties, "State") == QLatin1String("Published"));
  CHECK(valueOf(properties, "Project") == QLatin1String("proj-9"));
  // A license without attribution keeps no attribution line.
  part.licence = QStringLiteral("CC0-1.0");
  CHECK(valueOf(community::partProperties(part, m), "Attribution") == QLatin1String("<none>"));
  // A license the gallery does not name keeps it, to be safe.
  part.licence = QStringLiteral("LicenseRef-Own");
  CHECK(valueOf(community::partProperties(part, m), "Attribution") != QLatin1String("<none>"));
  // A draft says so; empty values are left out.
  part.draft = true;
  part.url.clear();
  properties = community::partProperties(part, m);
  CHECK(valueOf(properties, "State") == QLatin1String("Draft"));
  CHECK(valueOf(properties, "Page") == QLatin1String("<none>"));

  const QJsonArray commands = community::propertyCommands(QStringLiteral("C3"), community::readPart(parse(kPart)), m);
  CHECK(commands.size() == 9);
  const QJsonObject first = commands.at(0).toObject();
  CHECK(first.value(QStringLiteral("cmd")).toString() == QLatin1String("set_property"));
  CHECK(first.value(QStringLiteral("owner")).toString() == QLatin1String("C3"));
  CHECK(first.value(QStringLiteral("set")).toString() == community::propertySet());
  CHECK(community::propertySet() == QLatin1String("Community"));
  CHECK(first.value(QStringLiteral("key")).toString() == QLatin1String("Title"));
  CHECK(first.value(QStringLiteral("type")).toString() == QLatin1String("text"));
  CHECK(first.value(QStringLiteral("value")).toString() == QLatin1String("Planetary gear set"));
  CHECK(community::insertLabel(community::readPart(parse(kPart))) ==
        QLatin1String("Insert Planetary gear set from the Community"));
}

void fetchTests() {
  community::Publication publication;
  publication.id = QStringLiteral("pub-1");
  publication.shortId = QStringLiteral("p1");
  publication.title = QStringLiteral("Planetary gear set");
  publication.licence = QStringLiteral("CC-BY-4.0");
  qputenv("MITCAD_COMMUNITY_PARTS_DIR", QByteArray("/cache"));

  // Off: nothing sent, the failure in words.
  Recorder recorder;
  recorder.on = false;
  CloudCommunity cloud(recorder.host());
  QString error;
  community::Part got;
  cloud.fetchPart(publication, QStringLiteral("CC-BY-4.0"), [&](const community::Part& part, const QString& text) {
    got = part;
    error = text;
  });
  CHECK(recorder.sent.isEmpty());
  CHECK(!got.read);
  CHECK(error.contains(QLatin1String("off")));
  // Searching with Show drafts while off sends nothing either.
  community::Query drafts;
  drafts.includeDrafts = true;
  cloud.projects(drafts, [](const community::Page&, const QString&) {});
  CHECK(recorder.sent.isEmpty());

  // On: the part's command with the cache, and its answer.
  recorder.on = true;
  recorder.answers = {parse(kPart)};
  cloud.fetchPart(publication, QStringLiteral("CC-BY-4.0"), [&](const community::Part& part, const QString& text) {
    got = part;
    error = text;
  });
  CHECK(recorder.sent.size() == 1);
  CHECK(recorder.sent.last().value(QStringLiteral("cmd")).toString() == QLatin1String("publication_part"));
  CHECK(recorder.sent.last().value(QStringLiteral("ref")).toString() == QLatin1String("p1"));
  CHECK(recorder.sent.last().value(QStringLiteral("dir")).toString() == QLatin1String("/cache"));
  CHECK(recorder.sent.last().value(QStringLiteral("licence")).toString() == QLatin1String("CC-BY-4.0"));
  CHECK(error.isEmpty());
  CHECK(got.read && got.designs.size() == 2);
  // Show drafts goes with the search.
  cloud.projects(drafts, [](const community::Page&, const QString&) {});
  CHECK(recorder.sent.last().value(QStringLiteral("cmd")).toString() == QLatin1String("community_projects"));
  CHECK(recorder.sent.last().value(QStringLiteral("include_drafts")).toBool());

  // A refusal: no part, the reason in words.
  recorder.answers = {parse(R"({"error": {"class": "signed_out", "message": "x", "detail": null}})")};
  cloud.fetchPart(publication, QString(), [&](const community::Part& part, const QString& text) {
    got = part;
    error = text;
  });
  CHECK(!got.read);
  CHECK(!error.isEmpty());
  CHECK(!error.contains(QLatin1String("_")));
  qunsetenv("MITCAD_COMMUNITY_PARTS_DIR");
}

// Whether MitCad Cloud lets the application show its Pro and Enterprise
// libraries (mitcad#6093): shown, hidden, missing, changed while MitCad
// runs, and the last answer kept for its account alone.
void subscriberLibrariesTests() {
  const QString key = QStringLiteral("libraryBrowser/subscriberLibrariesShown");
  const QVariant kept = QSettings().value(key);
  QSettings().remove(key);
  const auto answer = [](const char* shown) {
    return parse((QByteArray(R"({"items": [], "error": null)") + shown + "}").constData());
  };
  Recorder recorder;
  CloudCommunity cloud(recorder.host());
  QList<bool> answered;
  QObject::connect(&cloud, &CloudCommunity::subscriberLibrariesAnswered, &cloud,
                   [&answered](bool shown) { answered << shown; });
  // Nothing answered yet: hidden, also offline.
  CHECK(!cloud.subscriberLibrariesShown());
  recorder.answers = {parse(R"({"error": {"class": "unreachable", "message": "x"}})")};
  cloud.askSubscriberLibraries();
  CHECK(!cloud.subscriberLibrariesShown());
  CHECK(recorder.sent.value(0).value(QStringLiteral("cmd")).toString() == QLatin1String("community_groups"));
  // Shown; offline then the last answer stands, also for another window.
  recorder.answers = {answer(R"(, "subscriber_libraries_shown": true)")};
  cloud.askSubscriberLibraries();
  CHECK(cloud.subscriberLibrariesShown());
  recorder.answers = {parse(R"({"error": {"class": "unreachable", "message": "x"}})")};
  cloud.askSubscriberLibraries();
  CHECK(cloud.subscriberLibrariesShown());
  Recorder second;
  CHECK(CloudCommunity(second.host()).subscriberLibrariesShown());
  // Signed out or another account: its own answer, hidden until then.
  recorder.account.clear();
  CHECK(!cloud.subscriberLibrariesShown());
  recorder.account = QStringLiteral("account-2");
  CHECK(!cloud.subscriberLibrariesShown());
  recorder.account = QStringLiteral("account-1");
  CHECK(cloud.subscriberLibrariesShown());
  CHECK(!QSettings().value(key).toString().contains(QStringLiteral("account-1")));
  // Turned off while MitCad runs, and an older service that does not say it.
  recorder.answers = {answer(R"(, "subscriber_libraries_shown": false)")};
  cloud.askSubscriberLibraries();
  CHECK(!cloud.subscriberLibrariesShown());
  recorder.answers = {answer(R"(, "subscriber_libraries_shown": true)"), answer("")};
  cloud.askSubscriberLibraries();
  CHECK(cloud.subscriberLibrariesShown());
  cloud.askSubscriberLibraries();
  CHECK(!cloud.subscriberLibrariesShown());
  CHECK(answered == QList<bool>({false, true, true, false, true, false}));
  // The groups of the same answer, this caller's alone (mitcad#6700); a
  // failed answer leaves them.
  CHECK(cloud.communityGroups().isEmpty());
  recorder.answers = {parse(R"({"items": [{"id": "1", "name": "Motors", "path": "Motors", "components": 50}],
                                "error": null})"),
                      parse(R"({"error": {"class": "unreachable", "message": "x"}})")};
  cloud.askSubscriberLibraries();
  cloud.askSubscriberLibraries();
  CHECK(cloud.communityGroups().size() == 1 && cloud.communityGroups().value(0).components == 50);
  recorder.account = QStringLiteral("account-2");
  CHECK(cloud.communityGroups().isEmpty());
  recorder.account = QStringLiteral("account-1");
  // Off: nothing sent, nothing shown.
  recorder.answers = {answer(R"(, "subscriber_libraries_shown": true)")};
  cloud.askSubscriberLibraries();
  recorder.on = false;
  const qsizetype sent = recorder.sent.size();
  cloud.askSubscriberLibraries();
  CHECK(recorder.sent.size() == sent);
  CHECK(!cloud.subscriberLibrariesShown());
  if (kept.isValid()) {
    QSettings().setValue(key, kept);
  } else {
    QSettings().remove(key);
  }
}

} // namespace

int insertCommunityTests() {
  searchTests();
  draftPictureTests();
  contentsTests();
  partTests();
  propertyTests();
  fetchTests();
  subscriberLibrariesTests();
  return failures;
}
MITCAD_UNIT_TEST(insertCommunityTests);
