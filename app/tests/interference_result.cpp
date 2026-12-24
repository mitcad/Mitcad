// SPDX-License-Identifier: MIT
// The Interference panel's result (mitcad#6392) for the model's answers: a
// pair that overlaps as a row and a pair whose overlap could not be computed
// as a warning that names both bodies, with both as its places; only such a
// pair, which never reads as no interference; two placements of one body,
// named with their occurrences; and the answers without such a pair as they
// were (the rows largest first, no interference, an inch design's volume).
#include "UnitTests.hpp"
#include "commands/InterferenceResult.hpp"

#include <cstdio>
#include <vector>

#include <BRepPrimAPI_MakeBox.hxx>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <TopoDS_Shape.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "interference_result.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QString s(const char* text) { return QString::fromUtf8(text); }

QJsonArray two(const QString& a, const QString& b) {
  QJsonArray both;
  both.append(a);
  both.append(b);
  return both;
}

// A pair of the answer, without a volume.
QJsonObject pairOf(const QString& a, const QString& nameA, const QString& b, const QString& nameB) {
  return {{s("a"), a}, {s("b"), b}, {s("names"), two(nameA, nameB)}};
}

QJsonObject withVolume(QJsonObject pair, double volume) {
  pair.insert(s("volume"), volume);
  return pair;
}

QJsonObject answerOf(int bodies, const std::vector<QJsonObject>& pairs, const std::vector<QJsonObject>& uncomputed) {
  QJsonArray listed;
  for (const QJsonObject& pair : pairs) {
    listed.append(pair);
  }
  QJsonObject answer{{s("bodies"), bodies}, {s("pairs"), listed}};
  if (!uncomputed.empty()) {
    QJsonArray left;
    for (const QJsonObject& pair : uncomputed) {
      left.append(pair);
    }
    answer.insert(s("uncomputed"), left);
  }
  return answer;
}

// The result, with a box as each overlap; `asked` counts the overlaps asked
// for.
mitcad::Inspection resultOf(const QJsonObject& answer, int& asked, const QString& unit = QStringLiteral("mm")) {
  asked = 0;
  return mitcad::interferenceInspection(answer, unit, [&asked](const QJsonObject&) -> TopoDS_Shape {
    ++asked;
    return BRepPrimAPI_MakeBox(1.0, 1.0, 1.0).Shape();
  });
}

QJsonObject bodyPlace(const QString& uid) { return {{s("kind"), s("body")}, {s("body"), uid}}; }

QJsonObject bodyPlace(const QString& uid, const QString& occurrence) {
  QJsonObject place = bodyPlace(uid);
  place.insert(s("occurrence"), occurrence);
  return place;
}

// No uid of the answer in a text a person reads.
bool readsWithoutIds(const QString& text) { return !text.contains(s(".b0")) && !text.contains(s("O1")); }

const QJsonObject kFirst = pairOf(QStringLiteral("F2.b0"), QStringLiteral("Body1"), QStringLiteral("F4.b0"),
                                  QStringLiteral("Body2"));
const QJsonObject kSecond = pairOf(QStringLiteral("F4.b0"), QStringLiteral("Body2"), QStringLiteral("F6.b0"),
                                   QStringLiteral("Body3"));

// Three bodies: one pair overlaps, one could not be computed.
void listedPairAndWarningTests() {
  int asked = 0;
  const mitcad::Inspection result = resultOf(answerOf(3, {withVolume(kFirst, 500.0)}, {kSecond}), asked);
  CHECK(result.error.isEmpty());
  CHECK(asked == 1); // the overlap of the listed pair only
  CHECK(result.values.size() == 1);
  if (result.values.size() == 1) {
    CHECK(result.values[0].name == s("Body1 × Body2"));
    CHECK(result.values[0].value == s("500 mm³"));
    CHECK(result.values[0].marks.size() == 2);
  }
  CHECK(result.red && !result.shape.IsNull());
  CHECK(result.notices.size() == 1);
  const QJsonObject notice = result.notices.at(0).toObject();
  CHECK(notice.value(s("level")).toString() == s("warning"));
  const QString message = notice.value(s("message")).toString();
  CHECK(message.contains(s("Body2")) && message.contains(s("Body3")) && !message.contains(s("Body1")));
  CHECK(message.contains(s("could not be computed")));
  CHECK(readsWithoutIds(message));
  const QJsonArray places = notice.value(s("places")).toArray();
  CHECK(places.size() == 2);
  CHECK(places.at(0).toObject() == bodyPlace(s("F4.b0")));
  CHECK(places.at(1).toObject() == bodyPlace(s("F6.b0")));
  CHECK(result.log == s("Body1 x Body2: 500; Body2 x Body3: not computed"));
}

// Nothing listed: never "No interference".
void onlyUncomputedTests() {
  int asked = 0;
  const mitcad::Inspection three = resultOf(answerOf(3, {}, {kSecond}), asked);
  CHECK(asked == 0);
  CHECK(three.values.empty() && three.shape.IsNull() && !three.red);
  CHECK(!three.text.contains(s("No interference")));
  CHECK(three.text.contains(s("other pairs")));
  CHECK(three.notices.size() == 1);
  CHECK(three.log == s("Body2 x Body3: not computed"));
  // The only pair there is: the warning says all.
  const mitcad::Inspection alone = resultOf(answerOf(2, {}, {kSecond}), asked);
  CHECK(alone.text.isEmpty());
  CHECK(alone.notices.size() == 1);
  // Two such pairs: one warning that names both, a body of both once.
  const mitcad::Inspection both = resultOf(answerOf(3, {}, {kFirst, kSecond}), asked);
  CHECK(both.notices.size() == 1);
  const QJsonObject notice = both.notices.at(0).toObject();
  const QString message = notice.value(s("message")).toString();
  CHECK(message.contains(s("Body1 × Body2, Body2 × Body3")));
  CHECK(notice.value(s("places")).toArray().size() == 3);
}

// Two placements of one body: each side with its occurrence, in the rows'
// words, also where only the warning names the other placement.
void placementTests() {
  QJsonObject listed = withVolume(kFirst, 500.0);
  listed.insert(s("occurrences"), two(s("O1"), QString()));
  listed.insert(s("occurrence_names"), two(s("Pin:1"), QString()));
  QJsonObject left = pairOf(s("F2.b0"), s("Body1"), s("F2.b0"), s("Body1"));
  left.insert(s("occurrences"), two(s("O1"), s("O2")));
  left.insert(s("occurrence_names"), two(s("Pin:1"), s("Pin:2")));
  int asked = 0;
  const mitcad::Inspection result = resultOf(answerOf(3, {listed}, {left}), asked);
  CHECK(result.values.size() == 1);
  if (result.values.size() == 1) {
    CHECK(result.values[0].name == s("Body1 (Pin:1) × Body2"));
  }
  const QJsonObject notice = result.notices.at(0).toObject();
  const QString message = notice.value(s("message")).toString();
  CHECK(message.contains(s("Body1 (Pin:1)")) && message.contains(s("Body1 (Pin:2)")));
  CHECK(readsWithoutIds(message));
  const QJsonArray places = notice.value(s("places")).toArray();
  CHECK(places.size() == 2);
  CHECK(places.at(0).toObject() == bodyPlace(s("F2.b0"), s("O1")));
  CHECK(places.at(1).toObject() == bodyPlace(s("F2.b0"), s("O2")));
}

// Every pair computed: no warning.
void computedTests() {
  int asked = 0;
  const mitcad::Inspection none = resultOf(answerOf(3, {}, {}), asked);
  CHECK(none.text == s("No interference between 3 bodies."));
  CHECK(none.log == s("none"));
  CHECK(none.notices.isEmpty() && none.values.empty());
  const mitcad::Inspection found =
      resultOf(answerOf(3, {withVolume(kFirst, 8.0), withVolume(kSecond, 500.5)}, {}), asked);
  CHECK(asked == 2);
  CHECK(found.notices.isEmpty());
  CHECK(found.values.size() == 2);
  if (found.values.size() == 2) {
    // Largest first; the log in the order found.
    CHECK(found.values[0].name == s("Body2 × Body3") && found.values[0].value == s("500.5 mm³"));
    CHECK(found.values[1].name == s("Body1 × Body2"));
  }
  CHECK(found.log == s("Body1 x Body2: 8; Body2 x Body3: 500.5"));
  CHECK(found.columns.size() == 2 && found.sortable && found.actions.size() == 1);
  const mitcad::Inspection inch = resultOf(answerOf(2, {withVolume(kFirst, 16387.064)}, {}), asked, s("in"));
  CHECK(inch.values.size() == 1 && inch.values[0].value.contains(s("in³")));
}

} // namespace

int interferenceResultTests() {
  failures = 0;
  listedPairAndWarningTests();
  onlyUncomputedTests();
  placementTests();
  computedTests();
  return failures;
}
MITCAD_UNIT_TEST(interferenceResultTests);
