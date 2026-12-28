// SPDX-License-Identifier: MIT
// The places of the model's notices (mitcad#1327): read from a result's
// notices each once, the messages of a level in plain words, the places
// in the log's words; and the feature a message under the pointer gives when
// another takes its place (mitcad#1609).
#include "UnitTests.hpp"
#include "framework/NoticePlaces.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "notice_places.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject parsed(const char* json) { return QJsonDocument::fromJson(QByteArray(json)).object(); }

void readTests() {
  const QJsonObject preview = parsed(R"json({"status": "ok", "warnings": ["the fillet of edge E{a|b} hangs"],
    "notices": [
      {"level": "warning", "message": "The fillet hangs 0.06 mm past the edge of the face beside it.",
       "places": [{"kind": "face", "body": "F1.b0", "name": "F3:fillet(E{a|b})"},
                  {"kind": "point", "at": [1, 2.5, -3]}]},
      {"level": "warning", "message": "A face beside it is turned over.",
       "places": [{"kind": "face", "body": "F1.b0", "name": "F3:fillet(E{a|b})"},
                  {"kind": "edge", "name": "E{c|d}"}]},
      {"level": "info", "message": "built 0.1 % smaller"}]})json");
  const QJsonArray places = noticePlaces(preview.value(QStringLiteral("notices")).toArray());
  // Each once, in order.
  CHECK(places.size() == 3);
  CHECK(placesText(places) ==
        QStringLiteral("face F3:fillet(E{a|b}) of F1.b0, point 1.000,2.500,-3.000, edge E{c|d}"));
  CHECK(placesText(QJsonArray()) == QStringLiteral("none"));
  // A region of a sketch (mitcad#1334): its sketch where it is known.
  const QJsonObject regions = parsed(R"json({"notices": [
      {"level": "warning", "message": "a region found again after a change in Sketch1",
       "places": [{"kind": "region", "sketch": "F1", "name": "r{c1,c2}"}, {"kind": "region", "name": "r{c3}"}]}]})json");
  CHECK(placesText(noticePlaces(regions.value(QStringLiteral("notices")).toArray())) ==
        QStringLiteral("region r{c1,c2} of F1, region r{c3}"));
  // Whole bodies (mitcad#1816: a Properties row's), where an occurrence
  // places them.
  const QJsonArray bodies = parsed(R"json({"places": [{"kind": "body", "body": "F2.b0"},
      {"kind": "body", "body": "F4.b0", "occurrence": "O1/O3"}]})json")
                                .value(QStringLiteral("places"))
                                .toArray();
  CHECK(placesText(bodies) == QStringLiteral("body F2.b0, body F4.b0 at O1/O3"));
  // The panel's message: the warnings' plain words, not the model's text.
  const QStringList warnings = noticeMessages(preview, QStringLiteral("warning"));
  CHECK(warnings.size() == 2);
  CHECK(warnings.first().startsWith(QStringLiteral("The fillet hangs")));
  CHECK(noticeMessages(preview, QStringLiteral("error")).isEmpty());
  CHECK(noticeMessages(QJsonObject(), QStringLiteral("warning")).isEmpty());
}

// What a command panel says of a preview (mitcad#6159): the information in
// the notices' plain words, not the report's `infos`, which name the faces
// for agents and the log; the warnings before it, the remarks after it.
void previewMessageTests() {
  const QString apart = QStringLiteral("the faces lie on one surface but stay apart: joined, the body would not be valid");
  const QString remark = QStringLiteral("The fillet's tangent chain stops where other sharp edges meet.");
  QJsonObject report = parsed(R"json({"status": "ok", "warnings": [],
    "infos": ["the faces F1:side(c1), F2:side(c1) lie on one surface but stay apart: joined, the body would not be valid"],
    "remarks": ["The fillet's tangent chain stops where other sharp edges meet."],
    "notices": [
      {"level": "info",
       "message": "the faces lie on one surface but stay apart: joined, the body would not be valid",
       "places": [{"kind": "face", "name": "F1:side(c1)"}, {"kind": "face", "name": "F2:side(c1)"}]},
      {"level": "info", "message": "The fillet's tangent chain stops where other sharp edges meet."}]})json");
  CHECK(previewMessages(report) == QStringList({apart, remark}));
  // Warnings first, in their notices' words.
  QJsonArray notices = report.value(QStringLiteral("notices")).toArray();
  notices.prepend(QJsonObject{{QStringLiteral("level"), QStringLiteral("warning")},
                              {QStringLiteral("message"), QStringLiteral("the fillet of an edge hangs")}});
  report.insert(QStringLiteral("notices"), notices);
  report.insert(QStringLiteral("warnings"), QJsonArray{QStringLiteral("the fillet of edge E{a|b} hangs")});
  CHECK(previewMessages(report) == QStringList({QStringLiteral("the fillet of an edge hangs"), apart, remark}));
  // Nothing to say.
  CHECK(previewMessages(parsed(R"json({"status": "ok", "warnings": []})json")).isEmpty());
}

// The feature a message under the pointer gives (mitcad#1609): given
// again when another message takes the hovered one's place.
void hoverLatchTests() {
  NoticeHover hover;
  // Not over it: nothing given, whatever it shows.
  CHECK(!hover.update(false, QStringLiteral("F4")));
  CHECK(hover.feature().isEmpty());
  // Over a message about no feature: nothing.
  CHECK(!hover.update(true, QString()));
  // The pointer over Rim's warning: F4, once, however often it moves.
  CHECK(hover.update(true, QStringLiteral("F4")));
  CHECK(hover.feature() == QStringLiteral("F4"));
  CHECK(!hover.update(true, QStringLiteral("F4")));
  // Another feature's message in its place, the pointer where it was.
  CHECK(hover.update(true, QStringLiteral("F7")));
  CHECK(hover.feature() == QStringLiteral("F7"));
  // A message about no feature in its place: none.
  CHECK(hover.update(true, QString()));
  CHECK(hover.feature().isEmpty());
  CHECK(!hover.update(true, QString()));
  // A feature's message again, then the pointer leaves: none, once.
  CHECK(hover.update(true, QStringLiteral("F4")));
  CHECK(hover.update(false, QStringLiteral("F4")));
  CHECK(hover.feature().isEmpty());
  CHECK(!hover.update(false, QStringLiteral("F4")));
}

} // namespace

int noticePlacesTests() {
  failures = 0;
  readTests();
  previewMessageTests();
  hoverLatchTests();
  return failures;
}
MITCAD_UNIT_TEST(noticePlacesTests);
