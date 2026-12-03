// SPDX-License-Identifier: MIT
// The Start page's MitCad Cloud card's Activity (mitcad#2347,
// cloud/CloudActivity.hpp): the feed read from the stand-in service's
// entries (mitcad-cli cloud test-server --scenario activity), read and
// unread, with the unread count; each entry in words with its kind's icon
// and the page its click opens (no ids, never another address); the read
// marks sent once per entry, Show All's marking all; nothing sent and
// nothing kept while MitCad Cloud is off, signed out or connected as the
// app's own identity (and an answer `no_account` forgets what was kept);
// a failed read keeps what was shown.
#include "UnitTests.hpp"
#include "cloud/CloudActivity.hpp"

#include <cstdio>

#include <QByteArray>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "start_activity.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject parse(const char* json) { return QJsonDocument::fromJson(QByteArray(json)).object(); }

// The stand-in's answer to `activity` with limit 5: Ada Example's five
// newest entries, three of them unread (core/cloud/src/fake/world/activity.rs).
QJsonObject standInPage() {
  return parse(R"({"items": [
      {"id": "e6", "kind": "vote", "actor": "Ben Example", "actor_handle": "ben", "title": "Cable clip",
       "detail": "", "link": "/m/a1", "url": "http://127.0.0.1:5000/m/a1", "subject_kind": "publication",
       "subject_ref": "a1", "created_at": "2026-11-23T10:00:00Z", "read": false},
      {"id": "e5", "kind": "vote", "actor": "Cleo Example", "actor_handle": "cleo", "title": "Hex key holder",
       "detail": "", "link": "/m/a2", "url": "http://127.0.0.1:5000/m/a2", "subject_kind": "publication",
       "subject_ref": "a2", "created_at": "2026-11-23T09:00:00Z", "read": true},
      {"id": "e4", "kind": "comment", "actor": "Ben Example", "actor_handle": "ben", "title": "Cable clip",
       "detail": "Printed it in PETG; it holds a 6 mm cable.", "link": "/m/a1",
       "url": "http://127.0.0.1:5000/m/a1", "subject_kind": "publication", "subject_ref": "a1",
       "created_at": "2026-11-23T08:00:00Z", "read": false},
      {"id": "e3", "kind": "remix", "actor": "Cleo Example", "actor_handle": "cleo", "title": "Cable clip",
       "detail": "Cable clip, wider", "link": "/p/00000000-0000-4000-8000-00000000000f",
       "url": "http://127.0.0.1:5000/p/00000000-0000-4000-8000-00000000000f", "subject_kind": "project",
       "subject_ref": "00000000-0000-4000-8000-00000000000f", "created_at": "2026-11-23T07:00:00Z", "read": false},
      {"id": "e2", "kind": "reply", "actor": "MitCad team", "actor_handle": null,
       "title": "Sketch snaps to the wrong point", "detail": "Fixed in the next version. Thank you for the report.",
       "link": "/feedback/12", "url": "http://127.0.0.1:5000/feedback/12", "subject_kind": "feedback_issue",
       "subject_ref": "12", "created_at": "2026-11-23T06:00:00Z", "read": true}],
      "unread": 3, "next_cursor": "5", "error": null, "session": null})");
}

QJsonObject failure(const char* cls, const char* code = nullptr) {
  QJsonObject detail;
  if (code != nullptr) {
    detail.insert(QStringLiteral("code"), QString::fromLatin1(code));
  }
  return {{QStringLiteral("error"),
           QJsonObject{{QStringLiteral("class"), QString::fromLatin1(cls)},
                       {QStringLiteral("message"), QStringLiteral("refused")},
                       {QStringLiteral("detail"), detail.isEmpty() ? QJsonValue() : QJsonValue(detail)}}},
          {QStringLiteral("session"), QJsonValue()}};
}

QJsonObject unreadAnswer(int unread) {
  return {{QStringLiteral("unread"), unread}, {QStringLiteral("error"), QJsonValue()}};
}

// A stand-in for the window's controller: records the commands, answers in
// order.
struct Recorder {
  bool on = true;
  bool account = true;
  QList<QJsonObject> sent;
  QList<QJsonObject> answers;

  CloudActivity::Host host() {
    CloudActivity::Host host;
    host.enabled = [this] { return on; };
    host.account = [this] { return account; };
    host.service = [] { return QStringLiteral("https://cloud.example"); };
    host.run = [this](const QJsonObject& command, CloudActivity::Answer done) {
      sent << command;
      done(answers.isEmpty() ? QJsonObject{{QStringLiteral("error"), QJsonValue()}} : answers.takeFirst());
    };
    return host;
  }
};

void dataTests() {
  const QJsonObject fetch = activity::fetchCommand(QStringLiteral("https://cloud.example"), activity::kShown);
  CHECK(fetch.value(QStringLiteral("cmd")).toString() == QLatin1String("activity"));
  CHECK(fetch.value(QStringLiteral("service")).toString() == QLatin1String("https://cloud.example"));
  CHECK(fetch.value(QStringLiteral("limit")).toInt() == 5);
  QJsonObject read = activity::readCommand(QStringLiteral("https://cloud.example"), {QStringLiteral("e6")});
  CHECK(read.value(QStringLiteral("cmd")).toString() == QLatin1String("activity_read"));
  CHECK(read.value(QStringLiteral("ids")).toArray() == QJsonArray{QStringLiteral("e6")});
  CHECK(!read.contains(QStringLiteral("all")));
  read = activity::readCommand(QStringLiteral("https://cloud.example"), {});
  CHECK(read.value(QStringLiteral("all")).toBool());
  CHECK(!read.contains(QStringLiteral("ids")));

  // The stand-in's entries, read and unread.
  const activity::Page page = activity::readPage(standInPage());
  CHECK(page.items.size() == 5);
  CHECK(page.unread == 3);
  CHECK(activity::logLine(page.items) ==
        QLatin1String("*vote Cable clip | vote Hex key holder | *comment Cable clip | *remix Cable clip | "
                      "reply Sketch snaps to the wrong point"));
  CHECK(activity::logLine({}) == QLatin1String("none"));
  CHECK(activity::readPage(failure("network")).items.isEmpty());

  // In words, without ids; one icon per kind.
  const activity::Entry& vote = page.items.at(0);
  CHECK(activity::entryText(vote) == QLatin1String("Ben Example starred Cable clip"));
  CHECK(activity::iconName(vote.kind) == QLatin1String("activity-vote"));
  CHECK(activity::clickPath(vote) == QLatin1String("/m/a1"));
  CHECK(activity::entryTip(vote) == QLatin1String("Opens its page in your browser, signed in"));
  const activity::Entry& comment = page.items.at(2);
  CHECK(activity::entryText(comment) == QLatin1String("Ben Example commented on Cable clip"));
  CHECK(activity::iconName(comment.kind) == QLatin1String("comment"));
  CHECK(activity::entryTip(comment) == QLatin1String("Printed it in PETG; it holds a 6 mm cable."));
  const activity::Entry& remix = page.items.at(3);
  CHECK(activity::entryText(remix) == QLatin1String("Cleo Example remixed Cable clip"));
  CHECK(activity::iconName(remix.kind) == QLatin1String("activity-remix"));
  CHECK(activity::clickPath(remix) == QLatin1String("/p/00000000-0000-4000-8000-00000000000f"));
  CHECK(!activity::entryText(remix).contains(remix.subjectRef));
  const activity::Entry& reply = page.items.at(4);
  CHECK(activity::entryText(reply) == QLatin1String("MitCad team replied to your report Sketch snaps to the wrong point"));
  CHECK(activity::iconName(reply.kind) == QLatin1String("activity-reply"));
  CHECK(activity::clickPath(reply) == QLatin1String("/feedback/12"));
  activity::Entry follow;
  follow.kind = QStringLiteral("follow");
  follow.actor = QStringLiteral("Ben Example");
  follow.title = QStringLiteral("Ben Example");
  follow.link = QStringLiteral("/u/ben");
  CHECK(activity::entryText(follow) == QLatin1String("Ben Example follows you"));
  CHECK(activity::iconName(follow.kind) == QLatin1String("activity-follow"));
  activity::Entry onReport = comment;
  onReport.subjectKind = QStringLiteral("feedback_issue");
  onReport.title = QStringLiteral("Sketch snaps to the wrong point");
  CHECK(activity::entryText(onReport) ==
        QLatin1String("Ben Example commented on your report Sketch snaps to the wrong point"));
  // A long comment: one short line.
  onReport.detail = QString(200, QLatin1Char('x'));
  CHECK(activity::entryTip(onReport).size() == 90);
  // A click opens only a path on the service's site.
  activity::Entry elsewhere = vote;
  elsewhere.link = QStringLiteral("https://example.invalid/m/a1");
  CHECK(activity::clickPath(elsewhere).isEmpty());
  elsewhere.link = QStringLiteral("//example.invalid/m/a1");
  CHECK(activity::clickPath(elsewhere).isEmpty());
  CHECK(activity::entryTip(elsewhere).isEmpty());
  // The app's own identity's refusal.
  CHECK(activity::noAccount(failure("forbidden", "no_account")));
  CHECK(!activity::noAccount(failure("forbidden")));
  CHECK(!activity::noAccount(standInPage()));
}

void feedTests() {
  Recorder recorder;
  CloudActivity feed(recorder.host());
  int changes = 0;
  QObject::connect(&feed, &CloudActivity::changed, [&] { ++changes; });

  // Off: nothing sent, nothing kept.
  recorder.on = false;
  CHECK(!feed.available());
  feed.fetch();
  feed.markRead({QStringLiteral("e6")});
  feed.markAllRead();
  CHECK(recorder.sent.isEmpty());
  CHECK(!feed.loaded());
  CHECK(changes == 0);

  // On without an account (the app's own identity, or signed out): the
  // same.
  recorder.on = true;
  recorder.account = false;
  CHECK(!feed.available());
  feed.fetch();
  CHECK(recorder.sent.isEmpty());

  // Signed in with an account: the stand-in's entries.
  recorder.account = true;
  CHECK(feed.available());
  recorder.answers << standInPage();
  feed.fetch();
  CHECK(recorder.sent.size() == 1);
  CHECK(recorder.sent.last().value(QStringLiteral("cmd")).toString() == QLatin1String("activity"));
  CHECK(recorder.sent.last().value(QStringLiteral("limit")).toInt() == activity::kShown);
  CHECK(feed.loaded());
  CHECK(feed.entries().size() == 5);
  CHECK(feed.unread() == 3);
  CHECK(!feed.entries().at(0).read);
  CHECK(feed.entries().at(1).read);
  CHECK(changes == 1);

  // The shown ones marked read: only the unread, each once.
  recorder.sent.clear();
  recorder.answers << unreadAnswer(0);
  QStringList shown;
  for (const activity::Entry& entry : feed.entries()) {
    shown << entry.id;
  }
  feed.markRead(shown);
  CHECK(recorder.sent.size() == 1);
  CHECK(recorder.sent.last().value(QStringLiteral("cmd")).toString() == QLatin1String("activity_read"));
  CHECK(recorder.sent.last().value(QStringLiteral("ids")).toArray() ==
        (QJsonArray{QStringLiteral("e6"), QStringLiteral("e4"), QStringLiteral("e3")}));
  CHECK(feed.unread() == 0);
  CHECK(changes == 2);
  // Bold until the next read of the feed.
  CHECK(!feed.entries().at(0).read);
  // Already sent: not again (a click on one, the card shown again).
  feed.markRead({QStringLiteral("e6")});
  feed.markRead(shown);
  CHECK(recorder.sent.size() == 1);
  // Show All: every entry of the feed.
  recorder.answers << unreadAnswer(0);
  feed.markAllRead();
  CHECK(recorder.sent.size() == 2);
  CHECK(recorder.sent.last().value(QStringLiteral("all")).toBool());

  // A failed read keeps what was shown.
  recorder.answers << failure("network");
  feed.fetch();
  CHECK(feed.entries().size() == 5);
  CHECK(feed.loaded());

  // A failed mark is tried again.
  CloudActivity again(recorder.host());
  recorder.answers << standInPage() << failure("network") << unreadAnswer(2);
  again.fetch();
  again.markRead({QStringLiteral("e6")});
  CHECK(again.unread() == 3);
  again.markRead({QStringLiteral("e6")});
  CHECK(again.unread() == 2);

  // The service's (or the core's) no_account: forgotten, as signed out.
  recorder.answers << failure("forbidden", "no_account");
  feed.fetch();
  CHECK(!feed.loaded());
  CHECK(feed.entries().isEmpty());
  CHECK(feed.unread() == 0);

  // Turned off after a read: the next fetch sends nothing and forgets.
  recorder.answers << standInPage();
  feed.fetch();
  CHECK(feed.loaded());
  recorder.sent.clear();
  recorder.on = false;
  feed.fetch();
  CHECK(recorder.sent.isEmpty());
  CHECK(!feed.loaded());
  CHECK(feed.entries().isEmpty());
}

} // namespace

int startActivityTests() {
  dataTests();
  feedTests();
  return failures;
}
MITCAD_UNIT_TEST(startActivityTests);
