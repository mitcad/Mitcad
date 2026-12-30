// SPDX-License-Identifier: MIT
// The Interference panel's result (mitcad#6392) for the model's answers: a
// pair that overlaps as a row and a pair whose overlap could not be computed
// as a warning that names both bodies, with both as its places; only such a
// pair, which never reads as no interference; two placements of one body,
// named with their occurrences; and the answers without such a pair as they
// were (the rows largest first, no interference, an inch design's volume).
// With mating cosmetic threads recognised (mitcad#6575): threaded joints
// hidden and counted, or listed; what is left of a partly threaded pair;
// threads that differ, and why others were not compared.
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

// A pair with the threads recognised: its kind, what they excuse and its
// thread relationships.
QJsonObject threaded(const QJsonObject& pair, const char* kind, double volume, double excused,
                     const std::vector<QJsonObject>& relations) {
  QJsonObject found = withVolume(pair, volume);
  found.insert(s("kind"), s(kind));
  found.insert(s("excused_volume"), excused);
  found.insert(s("remaining_volume"), volume - excused);
  QJsonArray threads;
  for (const QJsonObject& relation : relations) {
    threads.append(relation);
  }
  if (!threads.isEmpty()) {
    found.insert(s("threads"), threads);
  }
  return found;
}

QJsonObject relationOf(const char* status, const char* external, const char* externalClass) {
  return {{s("status"), s(status)},
          {s("internal"), QJsonObject{{s("text"), s("M10x1.5")}, {s("text_with_class"), s("M10x1.5 6H")}}},
          {s("external"), QJsonObject{{s("text"), s(external)}, {s("text_with_class"), s(externalClass)}}}};
}

QJsonObject differing(QJsonObject relation, const std::vector<const char*>& parameters) {
  QJsonArray differs;
  for (const char* parameter : parameters) {
    differs.append(s(parameter));
  }
  relation.insert(s("differs"), differs);
  return relation;
}

const mitcad::Inspection::Group* groupOf(const mitcad::Inspection& result, const char* title) {
  for (const mitcad::Inspection::Group& group : result.groups) {
    if (group.title == s(title)) {
      return &group;
    }
  }
  return nullptr;
}

// A pair that only overlaps where its threads mate is no interference: only
// counted, no overlap asked for or drawn, until the joints are shown.
void threadedJointTests() {
  const QJsonObject matching = relationOf("matching", "M10x1.5", "M10x1.5 6g");
  const QJsonObject answer = answerOf(2, {threaded(kFirst, "thread", 117.178, 117.178, {matching})}, {});
  int asked = 0;
  const mitcad::Inspection hidden = resultOf(answer, asked);
  CHECK(asked == 0 && hidden.shape.IsNull() && !hidden.red);
  CHECK(hidden.values.empty() && hidden.groups.empty() && hidden.actions.empty() && hidden.notices.isEmpty());
  CHECK(hidden.text.contains(s("No interference between 2 bodies.")));
  CHECK(hidden.text.contains(s("1 threaded joint")));
  CHECK(hidden.log == s("none; threaded joints: 1 hidden"));
  const auto shape = [](const QJsonObject&) { return TopoDS_Shape(); };
  const mitcad::Inspection shown = mitcad::interferenceInspection(answer, s("mm"), shape, true);
  CHECK(shown.values.empty() && !shown.red);
  const mitcad::Inspection::Group* joints = groupOf(shown, "Threaded Joints");
  CHECK(joints != nullptr && joints->values.size() == 1);
  if (joints != nullptr && joints->values.size() == 1) {
    CHECK(joints->values[0].name == s("Body1 × Body2"));
    CHECK(joints->values[0].value == s("M10x1.5 6H / M10x1.5 6g"));
    CHECK(joints->values[0].marks.size() == 2);
  }
  CHECK(shown.text.contains(s("M10x1.5 6H / M10x1.5 6g")));
  CHECK(shown.log == s("none; threaded joint Body1 x Body2: M10x1.5 6H / M10x1.5 6g"));
  // Beside another pair: its row, and the joint counted in its group.
  const QJsonObject both =
      answerOf(3, {threaded(kFirst, "thread", 117.178, 117.178, {matching}), threaded(kSecond, "solid", 8.0, 0.0, {})},
               {});
  const mitcad::Inspection beside = resultOf(both, asked);
  CHECK(asked == 1 && beside.values.size() == 1 && beside.values[0].name == s("Body2 × Body3"));
  CHECK(beside.text.contains(s("1 interference")));
  CHECK(beside.actions.size() == 1 && beside.actions[0].isolates.size() == 2);
  joints = groupOf(beside, "Threaded Joints");
  CHECK(joints != nullptr && joints->values.size() == 1 && joints->values[0].value == s("1"));
}

// Part of the overlap excused: what is left is the row's volume and the
// overlap asked for.
void partlyThreadedTests() {
  const QJsonObject matching = relationOf("matching", "M10x1.5", "M10x1.5 6g");
  const QJsonObject answer = answerOf(2, {threaded(kFirst, "solid", 117.178, 46.871, {matching})}, {});
  QJsonObject request;
  const mitcad::Inspection result =
      mitcad::interferenceInspection(answer, s("mm"), [&request](const QJsonObject& shape) -> TopoDS_Shape {
        request = shape;
        return BRepPrimAPI_MakeBox(1.0, 1.0, 1.0).Shape();
      });
  CHECK(request.value(s("threads")).toBool());
  CHECK(result.values.size() == 1 && result.groups.empty());
  if (result.values.size() == 1) {
    CHECK(result.values[0].value == s("70.307 mm³"));
    CHECK(result.values[0].tip.contains(s("46.871\u00a0mm³")) && result.values[0].tip.contains(s("M10x1.5 6g")));
  }
  CHECK(result.log == s("Body1 x Body2: 70.307 (threads 46.871)"));
}

// Threads that differ: the pair's row as ever, and what differs in a group.
void mismatchTests() {
  const QJsonObject pitch = differing(relationOf("mismatching", "M10x1", "M10x1 6g"), {"pitch"});
  int asked = 0;
  const mitcad::Inspection result =
      resultOf(answerOf(2, {threaded(kFirst, "thread_mismatch", 117.178, 0.0, {pitch})}, {}), asked);
  CHECK(asked == 1 && result.red && result.values.size() == 1);
  const mitcad::Inspection::Group* mismatches = groupOf(result, "Thread Mismatches");
  CHECK(mismatches != nullptr && mismatches->values.size() == 1);
  if (mismatches != nullptr && mismatches->values.size() == 1) {
    CHECK(mismatches->values[0].name == s("Body1 × Body2"));
    CHECK(mismatches->values[0].value == s("M10x1 in M10x1.5: pitch"));
  }
  CHECK(result.log == s("Body1 x Body2: 117.178 (thread mismatch M10x1 in M10x1.5: pitch)"));
  const QJsonObject more =
      differing(relationOf("mismatching", "M12x1 LH", "M12x1 LH"), {"major_diameter", "pitch", "hand"});
  const mitcad::Inspection several =
      resultOf(answerOf(2, {threaded(kFirst, "thread_mismatch", 9.0, 0.0, {more})}, {}), asked);
  mismatches = groupOf(several, "Thread Mismatches");
  CHECK(mismatches != nullptr && mismatches->values[0].value == s("M12x1 LH in M10x1.5: diameter, pitch, hand"));
}

// Why threads were not compared: a warning in words, with the bodies.
void threadNoteTests() {
  QJsonObject pair = threaded(kFirst, "solid", 9.0, 0.0, {});
  QJsonArray notes;
  notes.append(s("Threads were not compared: the threads of a linked design are not known yet. Use Update Link."));
  pair.insert(s("diagnostics"), notes);
  int asked = 0;
  const mitcad::Inspection result = resultOf(answerOf(2, {pair}, {}), asked);
  CHECK(result.values.size() == 1 && result.values[0].value == s("9 mm³"));
  CHECK(result.notices.size() == 1);
  const QJsonObject notice = result.notices.at(0).toObject();
  CHECK(notice.value(s("level")).toString() == s("warning"));
  const QString message = notice.value(s("message")).toString();
  CHECK(message.startsWith(s("Body1 × Body2: Threads were not compared")) && readsWithoutIds(message));
  CHECK(notice.value(s("places")).toArray().size() == 2);
}

// A modelled thread whose own diameters add material (mitcad#6703): its
// whole overlap listed, no joint and no mismatch, with why.
void unsupportedThreadTests() {
  QJsonObject relation = relationOf("unsupported", "M10x1.5", "M10x1.5 6g");
  relation.insert(s("explanation"), s("The modeled thread's own diameters leave more material than its size has, so "
                                      "its overlap is not excused."));
  int asked = 0;
  const mitcad::Inspection result =
      resultOf(answerOf(2, {threaded(kFirst, "solid", 59.207, 0.0, {relation})}, {}), asked);
  CHECK(result.values.size() == 1 && result.values[0].value == s("59.207 mm³"));
  CHECK(result.groups.empty());
  CHECK(result.notices.size() == 1);
  const QString message = result.notices.at(0).toObject().value(s("message")).toString();
  CHECK(message.startsWith(s("Body1 × Body2: The modeled thread's own diameters")) && readsWithoutIds(message));
}

} // namespace

int interferenceResultTests() {
  failures = 0;
  listedPairAndWarningTests();
  onlyUncomputedTests();
  placementTests();
  computedTests();
  threadedJointTests();
  partlyThreadedTests();
  mismatchTests();
  threadNoteTests();
  unsupportedThreadTests();
  return failures;
}
MITCAD_UNIT_TEST(interferenceResultTests);
