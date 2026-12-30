// SPDX-License-Identifier: MIT
// The overlaps a design accepts in the Interference panel's result
// (mitcad#7242): the folded group Accepted with each one's note, limits and
// state; a pair that has grown, with the accepted and the new volume; the
// summary, which never says only that there is no interference; what each row
// offers, none of it on a linked design's; the text copied with the answer;
// an answer without accepted overlaps as it was; and an answer whose two
// bodies were checked again, in the order of a whole check. The smaller lines and tooltips keep each number
// with its unit, in millimeters and in inches (mitcad#7579).
#include "UnitTests.hpp"
#include "commands/InterferenceResult.hpp"

#include <cstdio>
#include <initializer_list>
#include <optional>

#include <BRepPrimAPI_MakeBox.hxx>
#include <QChar>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <TopoDS_Shape.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "accepted_overlaps.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QString s(const char* text) { return QString::fromUtf8(text); }

// A text to read: ~ is a nonbreaking space.
QString read(const char* text) { return s(text).replace(QLatin1Char('~'), QChar(0x00A0)); }

QJsonObject object(const char* json) { return QJsonDocument::fromJson(json).object(); }

QJsonArray list(std::initializer_list<QJsonObject> objects) {
  QJsonArray array;
  for (const QJsonObject& entry : objects) {
    array.append(entry);
  }
  return array;
}

mitcad::Inspection resultOf(const QJsonObject& answer, int& asked, const QString& unit = QStringLiteral("mm")) {
  asked = 0;
  return mitcad::interferenceInspection(answer, unit, [&asked](const QJsonObject&) -> TopoDS_Shape {
    ++asked;
    return BRepPrimAPI_MakeBox(1.0, 1.0, 1.0).Shape();
  });
}

// A press fit accepted, one of a linked design, one that overlaps no more
// and one with a body that is gone.
const char kAccepted[] = R"({"a": "F1.b0", "b": "F2.b0", "names": ["Plate", "Pin"], "volume": 3.14, "depth": 0.02,
  "state": "accepted", "accepted": {"id": 1, "note": "H7/p6 press fit", "volume": 3.0, "depth": 0.02,
  "volume_limit": 10, "depth_limit": 0.01, "every": false}})";
const char kLinked[] = R"({"a": "F3.b0", "b": "F3.b1", "names": ["Hub", "Seal"], "volume": 50, "depth": 0.5,
  "occurrences": ["O1", "O1"], "occurrence_names": ["Drive:1", "Drive:1"],
  "state": "accepted", "accepted": {"from": "Drive", "note": "", "volume": 50, "depth": 0.5,
  "volume_limit": 10, "depth_limit": 0.01, "every": true}})";
const char kGone[] = R"({"a": "F1.b0", "b": "F5.b0", "names": ["Plate", "Dowel"], "state": "gone",
  "accepted": {"id": 2, "note": "Dowel", "volume": 1, "depth": 0.01, "volume_limit": 25, "depth_limit": 0.05,
  "every": false}})";
const char kBroken[] = R"({"a": "F1.b0", "b": "F6.b0", "names": ["Plate", "Bush"], "state": "broken",
  "accepted": {"id": 3, "note": "", "volume": 1, "depth": 0.01, "volume_limit": 10, "depth_limit": 0.01,
  "every": false}})";
const char kGrown[] = R"({"a": "F1.b0", "b": "F2.b0", "names": ["Plate", "Pin"], "volume": 7.1,
  "grown": {"in": ["volume", "depth"], "depth": 0.045, "accepted": {"id": 1, "note": "H7/p6 press fit",
  "volume": 3.14, "depth": 0.02, "volume_limit": 10, "depth_limit": 0.01, "every": false}}})";
const char kPlain[] = R"({"a": "F7.b0", "b": "F8.b0", "names": ["Lid", "Box"], "volume": 500})";

const QString kAccept = QString::fromLatin1(mitcad::kAcceptOverlap);
const QString kEdit = QString::fromLatin1(mitcad::kEditAcceptedOverlap);
const QString kStop = QString::fromLatin1(mitcad::kStopAcceptingOverlap);

QStringList commandIds(const mitcad::Inspection& result, int group) {
  QStringList ids;
  for (const mitcad::Inspection::RowCommand& command : result.rowCommands) {
    if (command.group == group) {
      ids << command.id;
    }
  }
  return ids;
}

// No pair but accepted ones: said so, never only that there is none.
void acceptedGroupTests() {
  int asked = 0;
  const mitcad::Inspection result =
      resultOf({{s("bodies"), 6},
                {s("pairs"), QJsonArray()},
                {s("accepted"), list({object(kAccepted), object(kGone), object(kBroken), object(kLinked)})}},
               asked);
  CHECK(asked == 0 && result.shape.IsNull() && !result.red); // never drawn
  CHECK(result.error.isEmpty() && result.notices.isEmpty() && result.values.empty());
  CHECK(result.summary.startsWith(s("No interference. 2 overlap")) && result.summary.endsWith(s("accepted.")));
  CHECK(result.text.startsWith(result.summary));
  CHECK(result.groups.size() == 1);
  if (result.groups.size() != 1) {
    return;
  }
  const mitcad::Inspection::Group& group = result.groups[0];
  CHECK(group.title == s("Accepted (4)") && group.folded && group.values.size() == 4);
  if (group.values.size() != 4) {
    return;
  }
  CHECK(group.values[0].name == s("Plate × Pin") && group.values[0].value == s("3.14 mm³"));
  CHECK(group.values[0].detail == read("H7/p6 press fit · may grow by 10~% and 0.01~mm in depth"));
  CHECK(group.values[0].tip == read("0.02~mm deep; accepted at 3~mm³ and 0.02~mm deep"));
  CHECK(group.values[0].marks.size() == 2 && group.values[0].commands == QStringList({kEdit, kStop}));
  CHECK(mitcad::acceptedOf(group.values[0].subject).value(s("id")).toInt() == 1);
  CHECK(group.values[1].value == s("No longer overlaps"));
  CHECK(group.values[1].detail == read("Dowel · may grow by 25~% and 0.05~mm in depth"));
  // One with a body that is gone is there, and can be removed.
  CHECK(group.values[2].value == s("Broken: a body is gone") && group.values[2].name == s("Plate × Bush"));
  CHECK(group.values[2].commands.contains(kStop) && !group.values[2].marks.isEmpty());
  // A linked design's is told as from there, and offers nothing here.
  CHECK(group.values[3].detail ==
        read("may grow by 10~% and 0.01~mm in depth · every placement of both · accepted in the design of Drive"));
  CHECK(group.values[3].commands.isEmpty() && group.values[3].subject.isEmpty());
  CHECK(commandIds(result, -1).isEmpty() && commandIds(result, 0) == QStringList({kEdit, kStop}));
  // Copied: what the panel says, a line for each, without an id.
  const QStringList lines = result.copyText.split(QLatin1Char('\n'));
  CHECK(lines.size() == 5 && lines[0] == result.summary);
  CHECK(lines.value(1) == s("Plate × Pin\t3.14 mm³\tH7/p6 press fit · may grow by 10 % and 0.01 mm in depth"));
  CHECK(!result.copyText.contains(s(".b0")) && !result.text.contains(s(".b0")));
  CHECK(result.log == s("none; accepted Plate x Pin: 3.14; accepted Plate x Dowel: gone; "
                        "accepted Plate x Bush: broken; accepted Hub x Seal: 50"));

  // Only a linked design's: its group offers nothing.
  const mitcad::Inspection linked =
      resultOf({{s("bodies"), 2}, {s("pairs"), QJsonArray()}, {s("accepted"), list({object(kLinked)})}}, asked);
  CHECK(linked.rowCommands.empty() && linked.groups.size() == 1);
}

// A grown pair is a row again, with what was accepted and what is now.
void grownTests() {
  int asked = 0;
  const QJsonObject answer{{s("bodies"), 4}, {s("pairs"), list({object(kGrown), object(kPlain)})}};
  const mitcad::Inspection result = resultOf(answer, asked);
  CHECK(asked == 2 && result.groups.empty() && result.summary.isEmpty());
  CHECK(result.values.size() == 2);
  if (result.values.size() != 2) {
    return;
  }
  // Largest first; the plain pair has nothing to change.
  CHECK(result.values[0].name == s("Lid × Box") && result.values[0].detail.isEmpty());
  CHECK(result.values[0].commands == QStringList({kAccept}));
  const mitcad::Inspection::Value& grown = result.values[1];
  CHECK(grown.value == s("7.1 mm³"));
  CHECK(grown.detail == read("Grown: accepted 3.14~mm³, now 7.1~mm³; accepted 0.02~mm deep, now 0.045~mm"));
  CHECK(grown.tip == read("H7/p6 press fit · may grow by 10~% and 0.01~mm in depth"));
  CHECK(grown.commands == QStringList({kAccept, kEdit, kStop}));
  CHECK(commandIds(result, -1) == QStringList({kAccept, kEdit, kStop}));
  CHECK(result.log == s("Plate x Pin: 7.1 (grown, accepted 3.14); Lid x Box: 500"));
  // At another place, and in inches.
  QJsonObject elsewhere = object(kGrown);
  QJsonObject how = elsewhere.value(s("grown")).toObject();
  how.insert(s("in"), QJsonArray{s("place")});
  elsewhere.insert(s("grown"), how);
  const mitcad::Inspection moved =
      resultOf({{s("bodies"), 2}, {s("pairs"), list({elsewhere})}}, asked, QStringLiteral("in"));
  CHECK(moved.values.size() == 1 &&
        moved.values[0].detail == read("Grown: accepted 0.0001916~in³, now 0.0004333~in³; at another place"));
  CHECK(moved.values.size() == 1 &&
        moved.values[0].tip == read("H7/p6 press fit · may grow by 10~% and 0.0004~in in depth"));
}

// Each whole text of an accepted and of a grown pair (mitcad#7579).
void wholeTextTests() {
  const auto acceptedText = [](const char* note, bool every, const char* from, const char* unit) {
    return mitcad::acceptedDetail({{s("note"), s(note)}, {s("volume_limit"), 10}, {s("depth_limit"), 0.05},
                                   {s("every"), every}, {s("from"), s(from)}},
                                  s(unit));
  };
  CHECK(acceptedText("", false, "", "in") == read("may grow by 10~% and 0.002~in in depth"));
  CHECK(acceptedText("Seal", true, "", "in") ==
        read("Seal · may grow by 10~% and 0.002~in in depth · every placement of both"));
  CHECK(acceptedText("", false, "Drive", "mm") ==
        read("may grow by 10~% and 0.05~mm in depth · accepted in the design of Drive"));
  // A name is put in as it is.
  CHECK(acceptedText("50 %1", true, "Drive %1", "mm") ==
        read("50 %1 · may grow by 10~% and 0.05~mm in depth · every placement of both · "
             "accepted in the design of Drive %1"));

  const auto grownText = [](const QJsonArray& in, const char* unit,
                            const std::optional<mitcad::GrownPosition>& at = std::nullopt) {
    return mitcad::grownDetail({{s("in"), in}, {s("depth"), 3.0},
                                {s("accepted"), QJsonObject{{s("volume"), 400.0}, {s("depth"), 2.0}}}},
                               mitcad::interferenceVolume(600.0, s(unit)), s(unit), at);
  };
  const QJsonArray volume{s("volume")};
  const QJsonArray place{s("place")};
  const QJsonArray both{s("depth"), s("place")};
  CHECK(grownText(volume, "mm") == read("Grown: accepted 400~mm³, now 600~mm³"));
  CHECK(grownText(both, "in") == read("Grown: accepted 0.0244095~in³, now 0.0366142~in³; accepted 0.0787~in deep, "
                                      "now 0.1181~in; at another place"));
  CHECK(grownText(volume, "mm", mitcad::GrownPosition{s("12 mm")}) ==
        read("Grown: accepted 400~mm³, now 600~mm³; at 12~mm"));
  CHECK(grownText(volume, "mm", mitcad::GrownPosition{s("7"), true}) ==
        read("Grown: accepted 400~mm³, now 600~mm³; at step 7"));
  CHECK(grownText(place, "mm", mitcad::GrownPosition{s("45°")}) ==
        read("Grown: accepted 400~mm³, now 600~mm³; at another place; at 45°"));
  CHECK(grownText(place, "mm", mitcad::GrownPosition{s("7"), true}) ==
        read("Grown: accepted 400~mm³, now 600~mm³; at another place; at step 7"));
  CHECK(grownText({s("depth")}, "mm", mitcad::GrownPosition{s("7"), true}) ==
        read("Grown: accepted 400~mm³, now 600~mm³; accepted 2~mm deep, now 3~mm; at step 7"));
  CHECK(grownText(both, "mm", mitcad::GrownPosition{s("12 mm")}) ==
        read("Grown: accepted 400~mm³, now 600~mm³; accepted 2~mm deep, now 3~mm; at another place; at 12~mm"));
  CHECK(grownText(both, "mm", mitcad::GrownPosition{s("7"), true}) ==
        read("Grown: accepted 400~mm³, now 600~mm³; accepted 2~mm deep, now 3~mm; at another place; at step 7"));
}

// Without accepted overlaps nothing is said of them.
void withoutTests() {
  int asked = 0;
  const mitcad::Inspection found = resultOf({{s("bodies"), 2}, {s("pairs"), list({object(kPlain)})}}, asked);
  CHECK(found.groups.empty() && found.summary.isEmpty() && found.log == s("Lid x Box: 500"));
  CHECK(found.values.size() == 1 && found.values[0].detail.isEmpty());
  CHECK(commandIds(found, -1) == QStringList({kAccept}));
  const mitcad::Inspection none = resultOf({{s("bodies"), 2}, {s("pairs"), QJsonArray()}}, asked);
  CHECK(none.text == s("No interference between 2 bodies.") && none.log == s("none"));
  CHECK(none.summary.isEmpty() && none.copyText.isEmpty() && none.rowCommands.empty() && none.groups.empty());
}

// The bodies as the commands take them, and an answer with two bodies
// checked again.
void checkedAgainTests() {
  const QJsonObject linked = mitcad::overlapPair(object(kLinked));
  const QJsonObject placed{{s("body"), s("F3.b0")}, {s("occurrence"), s("O1")}};
  CHECK(linked.value(s("a")).toObject() == placed);
  const QJsonObject inRoot{{s("a"), s("F7.b0")}, {s("b"), s("F8.b0")}};
  CHECK(mitcad::overlapPair(object(kPlain)) == inRoot);

  const QJsonObject before{{s("bodies"), 8}, {s("pairs"), list({object(kGrown), object(kPlain)})}};
  // The pin's pair accepted: it alone moves, whichever way round.
  const QJsonObject checked{{s("bodies"), 2}, {s("pairs"), QJsonArray()}, {s("accepted"), list({object(kAccepted)})}};
  const QStringList order{s("F1.b0@"), s("F2.b0@"), s("F7.b0@"), s("F8.b0@")};
  const QJsonObject after = mitcad::withPairChecked(before, s("F2.b0"), s("F1.b0"), checked, order);
  CHECK(after.value(s("bodies")).toInt() == 8);
  CHECK(after.value(s("pairs")).toArray() == list({object(kPlain)}));
  CHECK(after.value(s("accepted")).toArray() == list({object(kAccepted)}));
  // And back where a whole check lists it (mitcad#7579), not after the pair
  // that stayed: no empty list is left.
  const QJsonObject again{{s("bodies"), 2}, {s("pairs"), list({object(kGrown)})}};
  const QJsonObject back = mitcad::withPairChecked(after, s("F1.b0"), s("F2.b0"), again, order);
  CHECK(back.value(s("pairs")).toArray() == list({object(kGrown), object(kPlain)}));
  CHECK(!back.contains(s("accepted")) && !back.contains(s("uncomputed")));

  // An accepted pair that had grown is accepted again: by its number before
  // the others, a linked design's last.
  const QJsonObject others{{s("bodies"), 8},
                           {s("pairs"), list({object(kGrown)})},
                           {s("accepted"), list({object(kGone), object(kLinked)})}};
  const QJsonObject numbered = mitcad::withPairChecked(others, s("F1.b0"), s("F2.b0"), checked, order);
  CHECK(numbered.value(s("pairs")).toArray().isEmpty());
  CHECK(numbered.value(s("accepted")).toArray() == list({object(kAccepted), object(kGone), object(kLinked)}));
}

// The order a check takes the placed bodies in, and its pairs of a body
// that is placed twice (mitcad#7579).
void checkedOrderTests() {
  const auto instance = [](const char* body, const QJsonArray& path) {
    return QJsonObject{{s("body"), s(body)}, {s("path"), path}};
  };
  QJsonObject piece = instance("F9.b0", {s("O3")});
  piece.insert(s("machined_from"), s("F1.b0"));
  const QJsonArray instances = list({instance("F2.b0", {}), instance("F1.b0", {s("O1")}),
                                     instance("F3.b0", {s("O1"), s("O4")}), instance("F1.b0", {s("O2")}), piece});
  CHECK(mitcad::checkedOrder(instances, {}) ==
        QStringList({s("F2.b0@"), s("F1.b0@O1"), s("F3.b0@O1/O4"), s("F1.b0@O2"), s("F9.b0@O3")}));
  // The bodies asked for in their order: one placement, every placement (a
  // machined one's piece too, none twice), and a body placed nowhere.
  const QJsonArray asked{QJsonObject{{s("body"), s("F1.b0")}, {s("occurrence"), s("O2")}}, s("F1.b0"), s("F5.b0"),
                         s("F2.b0")};
  CHECK(mitcad::checkedOrder(instances, asked) ==
        QStringList({s("F1.b0@O2"), s("F1.b0@O1"), s("F9.b0@O3"), s("F5.b0@"), s("F2.b0@")}));

  // F1.b0 meets F2.b0 and F3.b0 at both of its placements: its pairs with
  // F2.b0 are not beside each other in the answer.
  const auto pair = [](const char* a, const char* atA, const char* b, const char* atB) {
    return QJsonObject{
        {s("a"), s(a)}, {s("b"), s(b)}, {s("occurrences"), QJsonArray{s(atA), s(atB)}}, {s("volume"), 5}};
  };
  const QStringList order{s("F1.b0@O1"), s("F1.b0@O2"), s("F2.b0@"), s("F3.b0@O4")};
  const QJsonObject oneTwo = pair("F1.b0", "O1", "F2.b0", "");
  const QJsonObject oneThree = pair("F1.b0", "O1", "F3.b0", "O4");
  const QJsonObject twoTwo = pair("F1.b0", "O2", "F2.b0", "");
  const QJsonObject twoThree = pair("F1.b0", "O2", "F3.b0", "O4");
  const QJsonObject left{{s("bodies"), 4}, {s("pairs"), list({oneThree, twoThree})}};
  const QJsonObject found{{s("bodies"), 3}, {s("pairs"), list({oneTwo, twoTwo})}};
  CHECK(mitcad::withPairChecked(left, s("F2.b0"), s("F1.b0"), found, order).value(s("pairs")).toArray() ==
        list({oneTwo, oneThree, twoTwo, twoThree}));
}

} // namespace

int acceptedOverlapsTests() {
  failures = 0;
  acceptedGroupTests();
  grownTests();
  wholeTextTests();
  withoutTests();
  checkedAgainTests();
  checkedOrderTests();
  return failures;
}
MITCAD_UNIT_TEST(acceptedOverlapsTests);
