// SPDX-License-Identifier: MIT
// The Start page's Community row (mitcad#2335, files/StartBrowser.hpp,
// cloud/CommunityData.hpp, cloud/CloudCommunity.hpp): the row remembered
// and shown only while MitCad Cloud is on (Community falls back to Recent
// after a start with the cloud off); nothing sent while the cloud is off;
// the search's text, category and cursor passed to the core's command; the
// answers read; Copy offered by the publication's license and the
// account (Sign In… with the app's own identity, nothing where the license
// allows no copy); Copy to My Projects forking, opening the working copy
// in its folder and opening it; Open asking for the files without an
// account and without a fork (mitcad#2983); the failures in words; the
// pictures kept on this computer and not fetched again.
#include "UnitTests.hpp"
#include "cloud/CloudCommunity.hpp"
#include "cloud/CommunityData.hpp"
#include "files/StartBrowser.hpp"

#include <cstdio>

#include <QByteArray>
#include <QCoreApplication>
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
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "start_community.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject parse(const char* json) { return QJsonDocument::fromJson(QByteArray(json)).object(); }

// The gallery's licenses: CC BY 4.0 (copies may carry it and three
// more), a license that allows no copy, CC BY-SA 4.0 (copies keep it).
community::Meta meta() {
  return community::readMeta(parse(R"({"categories": ["Mechanical", "Tools"], "licences": [
      {"id": "CC-BY-4.0", "name": "CC BY 4.0", "url": "", "attribution": true, "share_alike": false,
       "non_commercial": false, "fork_to": ["CC-BY-4.0", "CC-BY-SA-4.0"], "rule": "Credit the author."},
      {"id": "No-Remix", "name": "No remixes", "url": "", "attribution": true, "share_alike": false,
       "non_commercial": false, "fork_to": [], "rule": "Share it unchanged."},
      {"id": "Only-SA", "name": "Copies share alike", "url": "", "attribution": true, "share_alike": true,
       "non_commercial": false, "fork_to": ["CC-BY-SA-4.0"], "rule": "Copies use CC BY-SA."}],
      "error": null, "session": null})"));
}

community::Publication publication(const QString& license) {
  community::Publication p;
  p.id = QStringLiteral("00000000-0000-4000-8000-000000000042");
  p.shortId = QStringLiteral("p1");
  p.title = QStringLiteral("Planetary gear set");
  p.licence = license;
  return p;
}

void rowTests() {
  // Remembered as "community" like the other rows.
  start::Row community;
  community.kind = start::Row::Kind::Community;
  start::saveRow(community);
  CHECK(QSettings().value(start::rowKey()).toString() == QLatin1String("community"));
  CHECK(start::loadRow() == community);
  CHECK(!QSettings().contains(start::rootKey()));
  // Shown only while the cloud is on and the window has one.
  CHECK(start::communityShown(true, true));
  CHECK(!start::communityShown(false, true));
  CHECK(!start::communityShown(true, false));
  // After a start with the cloud off: Recent.
  CHECK(start::shownRow(community, false) == start::Row());
  CHECK(start::shownRow(community, true) == community);
  start::Row pinned;
  pinned.kind = start::Row::Kind::Pinned;
  CHECK(start::shownRow(pinned, false) == pinned);
  // A project's row is not touched by it.
  start::Row project;
  project.kind = start::Row::Kind::Project;
  project.root = QStringLiteral("/projects/Shop");
  CHECK(start::shownRow(project, false) == project);
  CHECK(community != start::Row());
}

void commandTests() {
  const QString service = QStringLiteral("https://cloud.example");
  community::Query query;
  QJsonObject cmd = community::searchCommand(service, query);
  CHECK(cmd.value(QStringLiteral("cmd")).toString() == QLatin1String("publications"));
  CHECK(cmd.value(QStringLiteral("service")).toString() == service);
  CHECK(!cmd.contains(QStringLiteral("q")));
  CHECK(!cmd.contains(QStringLiteral("category")));
  CHECK(!cmd.contains(QStringLiteral("cursor")));
  // The search box's text and the chip go to the call.
  query.text = QStringLiteral("  gear  ");
  query.category = QStringLiteral("Mechanical");
  query.cursor = QStringLiteral("24");
  cmd = community::searchCommand(service, query);
  CHECK(cmd.value(QStringLiteral("q")).toString() == QLatin1String("gear"));
  CHECK(cmd.value(QStringLiteral("category")).toString() == QLatin1String("Mechanical"));
  CHECK(cmd.value(QStringLiteral("cursor")).toString() == QLatin1String("24"));
  query.text = QString(300, QLatin1Char('x'));
  CHECK(community::searchCommand(service, query).value(QStringLiteral("q")).toString().size() == 200);
  // The tags chosen (mitcad#2386): none, no field; repeats and empty ones
  // left out, five at most.
  CHECK(!cmd.contains(QStringLiteral("tags")));
  query.tags = QStringList{QStringLiteral("printable"), QStringLiteral(" "), QStringLiteral("printable"),
                           QStringLiteral("a"),         QStringLiteral("b"), QStringLiteral("c"),
                           QStringLiteral("d"),         QStringLiteral("e")};
  const QJsonArray tags = community::searchCommand(service, query).value(QStringLiteral("tags")).toArray();
  CHECK(tags.size() == community::kMostTags);
  CHECK(tags.at(0).toString() == QLatin1String("printable"));
  CHECK(tags.at(4).toString() == QLatin1String("d"));
  cmd = community::forkCommand(service, QStringLiteral("p1"), QStringLiteral("CC-BY-4.0"));
  CHECK(cmd.value(QStringLiteral("cmd")).toString() == QLatin1String("publication_fork"));
  CHECK(cmd.value(QStringLiteral("ref")).toString() == QLatin1String("p1"));
  CHECK(cmd.value(QStringLiteral("licence")).toString() == QLatin1String("CC-BY-4.0"));
  cmd = community::pictureCommand(service, QStringLiteral("p1"), 2, QStringLiteral("/kept/p1.png"));
  CHECK(cmd.value(QStringLiteral("cmd")).toString() == QLatin1String("publication_file"));
  CHECK(cmd.value(QStringLiteral("ord")).toInt() == 2);
  CHECK(cmd.value(QStringLiteral("path")).toString() == QLatin1String("/kept/p1.png"));
}

void readTests() {
  const community::Meta m = meta();
  CHECK(m.read);
  CHECK(m.categories == QStringList({QStringLiteral("Mechanical"), QStringLiteral("Tools")}));
  CHECK(m.licences.size() == 3);
  CHECK(community::licenceName(m, QStringLiteral("CC-BY-4.0")) == QLatin1String("CC BY 4.0"));
  CHECK(community::licenceName(m, QStringLiteral("MIT")) == QLatin1String("MIT"));

  const community::Page page = community::readPage(parse(R"({"items": [
      {"id": "a", "short_id": "p1", "title": "Planetary gear set", "licence": "CC-BY-4.0",
       "category": "Mechanical", "tags": ["gears"], "author": {"handle": "cleo", "name": "Cleo Example"},
       "thumbnail_ord": 0, "summary": "Gears."},
      {"id": "b", "short_id": "p2", "title": "Cable clip", "licence": "CC0-1.0", "category": "Household",
       "tags": [], "author": {"handle": "cleo", "name": "Cleo Example"}, "thumbnail_ord": null}],
      "total": 5, "next_cursor": "2", "error": null, "session": null})"));
  CHECK(page.cards.size() == 2);
  CHECK(page.total == 5);
  CHECK(page.nextCursor == QLatin1String("2"));
  CHECK(page.cards.at(0).author == QLatin1String("Cleo Example"));
  // A card's tags, for its pills (mitcad#2386).
  CHECK(page.cards.at(0).tags == QStringList{QStringLiteral("gears")});
  CHECK(page.cards.at(1).tags.isEmpty());
  CHECK(page.cards.at(0).thumbnailOrd == 0);
  CHECK(page.cards.at(1).thumbnailOrd == -1);
  CHECK(community::cardsLine(page.cards, page.total) ==
        QLatin1String("Start page community cards: 2 of 5 (p1 Planetary gear set | p2 Cable clip)"));
  CHECK(community::cardsLine({}, 0) == QLatin1String("Start page community cards: 0 of 0"));
  // An answer with an error reads as nothing.
  CHECK(community::readPage(community::offAnswer()).cards.isEmpty());
  CHECK(!community::readMeta(community::offAnswer()).read);

  const community::Publication p = community::readPublication(parse(R"({"publication": {
      "id": "a", "short_id": "p1", "url": "ftp://files.example/p1", "title": "Planetary gear set",
      "description": "Three planets.", "licence": "CC-BY-4.0", "author": {"name": "Cleo Example"},
      "tags": ["gears", "planetary"], "designs": [{"file_id": "f", "path": "gear.mitcad"}],
      "files": [{"ord": 0, "kind": "thumb"}, {"ord": 1, "kind": "image"}, {"ord": 2, "kind": "viewer"}]},
      "error": null, "session": null})"));
  CHECK(p.shortId == QLatin1String("p1"));
  CHECK(p.url.isEmpty()); // only a web address is opened
  CHECK(p.designs == 1);
  CHECK(p.pictures.size() == 1 && p.pictures.at(0).ord == 1); // the images, not the thumbnail
  CHECK(p.tags.size() == 2);
}

void offerTests() {
  const community::Meta m = meta();
  // Signed in with an account: Copy, with the original's license.
  community::ForkOffer offer = community::forkOffer(publication(QStringLiteral("CC-BY-4.0")), m, true);
  CHECK(offer.offer == community::Offer::Copy);
  CHECK(offer.licence == QLatin1String("CC-BY-4.0"));
  CHECK(offer.line.isEmpty());
  // The app's own identity, or no account: Sign In… and the line.
  offer = community::forkOffer(publication(QStringLiteral("CC-BY-4.0")), m, false);
  CHECK(offer.offer == community::Offer::SignIn);
  CHECK(offer.line.contains(QLatin1String("account")));
  // A license that allows no copy: nothing offered, said in words.
  for (const bool account : {true, false}) {
    offer = community::forkOffer(publication(QStringLiteral("No-Remix")), m, account);
    CHECK(offer.offer == community::Offer::NotAllowed);
    CHECK(offer.line.contains(QLatin1String("does not allow")));
  }
  // A license the gallery does not offer: not offered either.
  offer = community::forkOffer(publication(QStringLiteral("Proprietary")), m, true);
  CHECK(offer.offer == community::Offer::NotAllowed);
  CHECK(!offer.line.isEmpty());
  // A copy that must carry another license: that one, and the line says so.
  offer = community::forkOffer(publication(QStringLiteral("Only-SA")), m, true);
  CHECK(offer.offer == community::Offer::Copy);
  CHECK(offer.licence == QLatin1String("CC-BY-SA-4.0"));
  CHECK(offer.line.contains(QLatin1String("CC-BY-SA-4.0")));
}

void errorTests() {
  const auto failed = [](const char* cls, const char* code) {
    return QJsonObject{{QStringLiteral("error"),
                        QJsonObject{{QStringLiteral("class"), QString::fromLatin1(cls)},
                                    {QStringLiteral("message"), QStringLiteral("x")},
                                    {QStringLiteral("detail"),
                                     QJsonObject{{QStringLiteral("code"), QString::fromLatin1(code)},
                                                 {QStringLiteral("error"),
                                                  QStringLiteral("error sending request for url "
                                                                 "(https://cloud.example/api/v1/x)")}}}}}};
  };
  CHECK(community::errorText(QJsonObject{{QStringLiteral("error"), QJsonValue()}}).isEmpty());
  const QStringList texts{community::errorText(failed("network", "network")),
                          community::errorText(failed("too_many_requests", "")),
                          community::errorText(failed("not_found", "not_found")),
                          community::errorText(failed("other", "")),
                          community::errorText(community::offAnswer())};
  for (const QString& text : texts) {
    CHECK(!text.isEmpty());
    // Words only: no address, id or code.
    CHECK(!text.contains(QLatin1String("http")));
    CHECK(!text.contains(QLatin1String("_")));
  }
  CHECK(community::errorText(community::offAnswer()).contains(QLatin1String("off")));
  // Open's words (mitcad#2978): the account is asked for opening, not
  // copying; the rest as errorText says them.
  const QString signedOut = community::openErrorText(failed("signed_out", ""));
  CHECK(signedOut.contains(QLatin1String("Opening")));
  CHECK(!signedOut.contains(QLatin1String("Copying")));
  // What only Open meets (mitcad#2983): each in words of its own, without
  // a code or an address.
  const QStringList open{community::openErrorText(failed("forbidden", "project_not_public")),
                         community::openErrorText(failed("invalid", "no_design")),
                         community::openErrorText(failed("other", "bad_package")),
                         community::openErrorText(failed("too_large", "too_large"))};
  for (const QString& text : open) {
    CHECK(!text.isEmpty());
    CHECK(!text.contains(QLatin1String("_")));
    CHECK(!text.contains(QLatin1String("http")));
    CHECK(open.count(text) == 1);
  }
  CHECK(open.at(0).contains(QLatin1String("private")));
  CHECK(!open.at(3).contains(QLatin1String("picture")));
  CHECK(community::openErrorText(failed("network", "network")) == community::errorText(failed("network", "network")));
  CHECK(community::openErrorText(QJsonObject{{QStringLiteral("error"), QJsonValue()}}).isEmpty());
}

// A CloudCommunity whose commands are recorded and answered at once.
struct Recorder {
  bool on = true;
  bool account = true;
  QList<QJsonObject> sent;
  QList<QJsonObject> answers; // answered in order, then {}
  QString opened;
  int signIns = 0;

  CloudCommunity::Host host() {
    CloudCommunity::Host host;
    host.enabled = [this] { return on; };
    host.service = [] { return QStringLiteral("https://cloud.example"); };
    host.run = [this](const QJsonObject& command, CloudCommunity::Answer done) {
      sent << command;
      const QJsonObject answer =
          answers.isEmpty() ? QJsonObject{{QStringLiteral("error"), QJsonValue()}} : answers.takeFirst();
      done(answer);
    };
    host.account = [this] { return account; };
    host.signIn = [this] { ++signIns; };
    host.folder = [](const QString& space, const QString& project, const QString& id) {
      return QStringLiteral("/copies/%1/%2/%3").arg(space, project, id);
    };
    host.openWorkingCopy = [this](const QString& root) { opened = root; };
    return host;
  }
};

void cloudTests(const QString& folder) {
  Recorder recorder;
  CloudCommunity cloud(recorder.host());
  // Off: nothing sent, the answer says it is off.
  recorder.on = false;
  QString error;
  bool answered = false;
  cloud.search(community::Query(), [&](const community::Page& page, const QString& text) {
    answered = true;
    error = text;
    CHECK(page.cards.isEmpty());
  });
  CHECK(answered);
  CHECK(!error.isEmpty());
  cloud.meta([&](const community::Meta&, const QString&) {});
  cloud.publication(QStringLiteral("p1"), [&](const community::Publication&, const QString&) {});
  cloud.picture(QStringLiteral("p1"), 0, [&](const QString& path) { CHECK(path.isEmpty()); });
  cloud.copyToProjects(publication(QStringLiteral("CC-BY-4.0")), QStringLiteral("CC-BY-4.0"),
                       [&](const QString& text) { CHECK(!text.isEmpty()); });
  CHECK(recorder.sent.isEmpty());
  CHECK(!cloud.hasAccount()); // off: no account to copy with
  CHECK(recorder.opened.isEmpty());

  // On: the search's text and category are the command's.
  recorder.on = true;
  community::Query query;
  query.text = QStringLiteral("gear");
  query.category = QStringLiteral("Mechanical");
  cloud.search(query, [](const community::Page&, const QString&) {});
  CHECK(recorder.sent.size() == 1);
  CHECK(recorder.sent.last().value(QStringLiteral("q")).toString() == QLatin1String("gear"));
  CHECK(recorder.sent.last().value(QStringLiteral("category")).toString() == QLatin1String("Mechanical"));
  CHECK(cloud.hasAccount());
  recorder.account = false;
  CHECK(!cloud.hasAccount());
  recorder.account = true;

  // Copy to My Projects: the fork, then its working copy opened in the
  // folder of its space and project, then the window's project.
  recorder.sent.clear();
  recorder.answers = {
      parse(R"({"fork": {"project": {"id": "proj-1", "kind": "project", "name": "Planetary gears",
                "space_id": "s1"}, "files": [], "attribution": [], "attribution_text": "", "reused": false},
                "space_name": "Ada Example", "error": null, "session": null})"),
      parse(R"({"root": "/copies/Ada Example/Planetary gears/proj-1", "pulled": {}, "error": null})")};
  QString copied = QStringLiteral("not answered");
  cloud.copyToProjects(publication(QStringLiteral("CC-BY-4.0")), QStringLiteral("CC-BY-4.0"),
                       [&](const QString& text) { copied = text; });
  CHECK(copied.isEmpty());
  CHECK(recorder.sent.size() == 2);
  CHECK(recorder.sent.at(0).value(QStringLiteral("cmd")).toString() == QLatin1String("publication_fork"));
  CHECK(recorder.sent.at(0).value(QStringLiteral("licence")).toString() == QLatin1String("CC-BY-4.0"));
  CHECK(recorder.sent.at(1).value(QStringLiteral("cmd")).toString() == QLatin1String("open"));
  CHECK(recorder.sent.at(1).value(QStringLiteral("id")).toString() == QLatin1String("proj-1"));
  CHECK(recorder.sent.at(1).value(QStringLiteral("dir")).toString() ==
        QLatin1String("/copies/Ada Example/Planetary gears/proj-1"));
  CHECK(recorder.opened == QLatin1String("/copies/Ada Example/Planetary gears/proj-1"));
  // A refused fork opens nothing and says why in words.
  recorder.sent.clear();
  recorder.opened.clear();
  recorder.answers = {parse(R"({"error": {"class": "signed_out", "message": "x", "detail": null}})")};
  cloud.copyToProjects(publication(QStringLiteral("CC-BY-4.0")), QString(), [&](const QString& text) { copied = text; });
  CHECK(!copied.isEmpty());
  CHECK(recorder.sent.size() == 1);
  CHECK(recorder.opened.isEmpty());
  cloud.signIn();
  CHECK(recorder.signIns == 1);

  // Open (mitcad#2983): the files asked for without an account, by the
  // command that makes no fork, into the cache of Community parts.
  qputenv("MITCAD_COMMUNITY_PARTS_DIR", QByteArray("/cache"));
  recorder.account = false;
  recorder.sent.clear();
  recorder.answers = {parse(R"({"root": "/cache/k/pub-1", "designs": ["/cache/k/pub-1/gears.mitcad"],
      "cached": false, "part": {"publication": {"id": "pub-1", "short_id": "p1", "title": "Planetary gear set",
      "state": "published"}, "fork": {"project_id": "", "licence": "", "reused": false}}, "error": null})")};
  community::Part part;
  QString openError = QStringLiteral("not answered");
  const auto took = [&](const community::Part& got, const QString& text) {
    part = got;
    openError = text;
  };
  community::Publication opened;
  opened.shortId = QStringLiteral("p1");
  cloud.openPart(opened, took);
  CHECK(openError.isEmpty());
  CHECK(part.read);
  CHECK(part.designs == QStringList{QStringLiteral("/cache/k/pub-1/gears.mitcad")});
  CHECK(recorder.sent.size() == 1);
  CHECK(recorder.sent.at(0).value(QStringLiteral("cmd")).toString() == QLatin1String("publication_open"));
  CHECK(recorder.sent.at(0).value(QStringLiteral("ref")).toString() == QLatin1String("p1"));
  CHECK(recorder.sent.at(0).value(QStringLiteral("dir")).toString() == QLatin1String("/cache"));
  CHECK(!recorder.sent.at(0).contains(QStringLiteral("licence")));
  CHECK(recorder.signIns == 1);
  // A service that asks for an account: said for opening.
  recorder.answers = {parse(R"({"error": {"class": "signed_out", "message": "x", "detail": null}})")};
  cloud.openPart(opened, took);
  CHECK(!part.read);
  CHECK(openError.contains(QLatin1String("Opening")));
  recorder.account = true;
  qunsetenv("MITCAD_COMMUNITY_PARTS_DIR");

  // A picture kept on this computer is not fetched again.
  qputenv("MITCAD_THUMBNAIL_DIR", QDir(folder).filePath(QStringLiteral("thumbs")).toUtf8());
  const QString kept = community::picturePath(QStringLiteral("https://cloud.example"), QStringLiteral("p1"), 0);
  CHECK(kept.startsWith(QDir(folder).filePath(QStringLiteral("thumbs/community/"))));
  CHECK(kept != community::picturePath(QStringLiteral("https://cloud.example"), QStringLiteral("p1"), 1));
  CHECK(kept != community::picturePath(QStringLiteral("https://other.example"), QStringLiteral("p1"), 0));
  recorder.sent.clear();
  QString got = QStringLiteral("not answered");
  // Fetched: the core writes the file (here the recorder's answer only).
  cloud.picture(QStringLiteral("p1"), 0, [&](const QString& path) { got = path; });
  CHECK(recorder.sent.size() == 1);
  CHECK(recorder.sent.last().value(QStringLiteral("path")).toString() == kept);
  CHECK(got.isEmpty()); // no file was written
  QDir().mkpath(QFileInfo(kept).path());
  QFile file(kept);
  CHECK(file.open(QIODevice::WriteOnly));
  file.write("picture");
  file.close();
  recorder.sent.clear();
  cloud.picture(QStringLiteral("p1"), 0, [&](const QString& path) { got = path; });
  CHECK(recorder.sent.isEmpty());
  CHECK(got == kept);
  qunsetenv("MITCAD_THUMBNAIL_DIR");
}

} // namespace

int startCommunityTests() {
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadStartCommunityTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadStartCommunityTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  QSettings().clear();

  rowTests();
  commandTests();
  readTests();
  offerTests();
  errorTests();
  cloudTests(directory.path());

  QSettings().clear();
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(startCommunityTests);
