// SPDX-License-Identifier: MIT
// A CAM operation's refusal about a place (mitcad#3273, after mitcad#3079):
// the model gives the error as its words with a placed tail
// (core/model-cam/src/document/cam.rs, run_placed; the turning undercut's
// too_deep_refusal). The person reads only the words, without the point or
// the work coordinates; the place is kept for the view, which paints it
// while the pointer is over the message: the message band's entry keeps
// it (also when the same message comes again, with the newest place), and
// the hover latch gives it while the pointer is over the message and
// none once it leaves or a message without places takes its place.
#include "UnitTests.hpp"
#include "framework/MessageLog.hpp"
#include "framework/NoticePlaces.hpp"
#include "framework/UserText.hpp"

#include <cstdio>

#include <QDate>
#include <QDateTime>
#include <QJsonArray>
#include <QJsonObject>
#include <QRegularExpression>
#include <QString>
#include <QTime>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_refusal_places.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// An open outline's tangential extension into the part, as the model's
// Generate gives the operation's `error`: the words, then the tail with
// the point in the design and the detail in work coordinates.
const QString kExtension = QString::fromUtf8(
    "The tangential extension runs into the part; make it shorter.\n[placed: "
    R"({"message":"The tangential extension runs into the part; make it shorter.",)"
    R"("places":[{"kind":"point","at":[43.0,32.5,5.0]}],)"
    R"("detail":"The tangential extension runs into the part; make it shorter. At work X 43.000, Y 32.500, Z -5.000."}])");

// A turning finish refused at an undercut deeper than its insert cuts.
const QString kUndercut = QString::fromUtf8(
    "The undercut is 2 mm deep (radius), 1 mm deeper than the insert's depth of cut (1 mm): rough it first.\n"
    "[placed: "
    R"({"message":"The undercut is 2 mm deep (radius), 1 mm deeper than the insert's depth of cut (1 mm): rough it first.",)"
    R"("places":[{"kind":"point","at":[0.0,13.0,-12.0]}],)"
    R"("detail":"The undercut at Z -12 is 2 mm deep (radius), 1 mm deeper than the insert's depth of cut (1 mm): rough it first."}])");

QDateTime at(int second) { return QDateTime(QDate(2026, 12, 4), QTime(12, 0, 0).addSecs(second)); }

bool isPoint(const QJsonValue& place, double x, double y, double z) {
  const QJsonObject object = place.toObject();
  const QJsonArray xyz = object.value(QStringLiteral("at")).toArray();
  return object.value(QStringLiteral("kind")).toString() == QStringLiteral("point") && xyz.size() == 3 &&
         xyz.at(0).toDouble() == x && xyz.at(1).toDouble() == y && xyz.at(2).toDouble() == z;
}

// The words for the person, the place for the view.
void wordsAndPlaceTests() {
  const QString shown = userText(kExtension);
  CHECK(shown == QStringLiteral("The tangential extension runs into the part; make it shorter."));
  // No coordinates, no tail, no work frame in what is shown.
  CHECK(!shown.contains(QRegularExpression(QStringLiteral("[0-9]"))));
  CHECK(!shown.contains(QStringLiteral("placed")));
  const QJsonArray places = userPlaces(kExtension);
  CHECK(places.size() == 1);
  CHECK(places.size() == 1 && isPoint(places.at(0), 43.0, 32.5, 5.0));
  // The agents still read where it is in work coordinates.
  CHECK(agentText(kExtension).contains(QStringLiteral("At work X 43.000, Y 32.500, Z -5.000.")));
  // Generate's message: the operation's name before the words.
  const QString named = QStringLiteral("Contour 1: ") + kExtension;
  CHECK(userText(named) == QStringLiteral("Contour 1: The tangential extension runs into the part; make it shorter."));
  CHECK(userPlaces(named) == places);
  // The turning undercut likewise: its depths in words, not where it is.
  CHECK(userText(kUndercut) == QStringLiteral("The undercut is 2 mm deep (radius), 1 mm deeper than the insert's "
                                              "depth of cut (1 mm): rough it first."));
  CHECK(!userText(kUndercut).contains(QStringLiteral("Z -12")));
  CHECK(userPlaces(kUndercut).size() == 1 && isPoint(userPlaces(kUndercut).at(0), 0.0, 13.0, -12.0));
  // A refusal without a place names none.
  CHECK(userPlaces(QStringLiteral("The operation has no depth: set its bottom.")).isEmpty());
  CHECK(userPlaces(QString()).isEmpty());
}

// The message band's entry keeps the place for its hover.
void bandEntryTests() {
  MessageLog log;
  const QString message = QStringLiteral("Could not generate every toolpath. Contour 1: ") + userText(kExtension);
  const QJsonArray places = userPlaces(kExtension);
  CHECK(log.add(message, NoticeLevel::Warning, QString(), at(0), QString(), QString(), QString(), places));
  CHECK(log.full() != nullptr && log.full()->places == places);
  CHECK(log.full() != nullptr && log.full()->feature.isEmpty());
  // Generate again, the step moved: one entry, the newest place.
  const QJsonArray moved = userPlaces(QString(kExtension).replace(QStringLiteral("32.5"), QStringLiteral("33.5")));
  CHECK(moved.size() == 1 && isPoint(moved.at(0), 43.0, 33.5, 5.0));
  log.add(message, NoticeLevel::Warning, QString(), at(1), QString(), QString(), QString(), moved);
  CHECK(log.entries().size() == 1);
  CHECK(log.full() != nullptr && log.full()->places == moved && log.full()->count == 2);
  // A message without places in its place names none.
  log.add(QStringLiteral("Generated 1 toolpath(s)."), NoticeLevel::Warning, QString(), at(2));
  CHECK(log.full() != nullptr && log.full()->places.isEmpty());
}

// The hover latch: the message's own places while the pointer is over it.
void hoverTests() {
  const QJsonArray places = userPlaces(kExtension);
  NoticeHover hover;
  CHECK(!hover.update(false, QString(), places));
  CHECK(hover.places().isEmpty());
  // Over the refusal: its place, once, however often the pointer moves.
  CHECK(hover.update(true, QString(), places));
  CHECK(hover.places() == places && hover.feature().isEmpty());
  CHECK(!hover.update(true, QString(), places));
  // Another message without places in its place: none.
  CHECK(hover.update(true, QString(), QJsonArray()));
  CHECK(hover.places().isEmpty());
  // The refusal again, then the pointer leaves: none, once.
  CHECK(hover.update(true, QString(), places));
  CHECK(hover.update(false, QString(), places));
  CHECK(hover.places().isEmpty());
  CHECK(!hover.update(false, QString(), places));
  // A feature's message still gives its feature (mitcad#1609).
  CHECK(hover.update(true, QStringLiteral("F4")));
  CHECK(hover.feature() == QStringLiteral("F4") && hover.places().isEmpty());
}

} // namespace

int camRefusalPlacesTests() {
  failures = 0;
  wordsAndPlaceTests();
  bandEntryTests();
  hoverTests();
  return failures;
}
MITCAD_UNIT_TEST(camRefusalPlacesTests);
