// SPDX-License-Identifier: MIT
// Interference over a motion (mitcad#7238). The panel's rows for the
// model's answers: a pair that collides with its first position, its range
// and its largest overlap, which a click writes into Position; the overlap
// or the shortest distance drawn only at the worst position; a pair closer
// than wanted, one that overlaps from the start, a span that was not
// checked, a check that was stopped and one kept before a change, each said
// in words; and a clear motion with its least clearance. The inputs: the
// joint's motion and range as the query takes them, a slide without limits
// that asks for a range, a motion study, a kept check opened again, and the
// command of Keep Position. Overlaps accepted as meant and one that grows on
// the way (mitcad#7242). The slider's marks.
#include "UnitTests.hpp"
#include "commands/InterferenceMotion.hpp"
#include "commands/InterferenceMotionInputs.hpp"
#include "framework/MarkedSlider.hpp"

#include <cmath>
#include <cstdio>
#include <memory>
#include <optional>

#include <BRepPrimAPI_MakeBox.hxx>
#include <QJsonArray>
#include <QJsonObject>
#include <QRegularExpression>
#include <QString>
#include <TopoDS_Shape.hxx>

namespace {

using namespace mitcad;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "interference_motion.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kDegree = 0.017453292519943295769;

QString s(const char* text) { return QString::fromUtf8(text); }

// A text to read: ~ is a nonbreaking space (mitcad#7579).
QString read(const char* text) { return s(text).replace(QLatin1Char('~'), QChar(0x00A0)); }

QJsonObject range(double from, double to) { return {{s("from"), from}, {s("to"), to}}; }

QJsonObject turn(double from, double to) {
  return {{s("joint"), s("F9")}, {s("joint_name"), s("Hinge")}, {s("motion"), s("rz")}, {s("unit"), s("rad")},
          {s("from"), from * kDegree}, {s("to"), to * kDegree}};
}

// A pair of the answer's lists, one body in the root and one in O1.
QJsonObject pairOf(const char* a, const char* b) {
  return {{s("a"), s("F2.b0")},
          {s("b"), s("F4.b0")},
          {s("names"), QJsonArray{s(a), s(b)}},
          {s("occurrences"), QJsonArray{s("O1"), s("")}},
          {s("occurrence_names"), QJsonArray{s("Component1:1"), s("")}}};
}

QJsonObject collides(double from, double to, double at, double volume) {
  QJsonObject pair = pairOf("Door", "Pipe");
  pair.insert(s("kind"), s("collides"));
  pair.insert(s("first"), from * kDegree);
  pair.insert(s("ranges"), QJsonArray{range(from * kDegree, to * kDegree)});
  pair.insert(s("at"), at * kDegree);
  pair.insert(s("volume"), volume);
  return pair;
}

QJsonObject answerOf(const QJsonObject& motion, const QJsonArray& pairs) {
  return {{s("bodies"), 3}, {s("motion"), motion}, {s("pairs"), pairs}, {s("overlapping"), QJsonArray()},
          {s("unchecked"), QJsonArray()}, {s("touching"), 0}, {s("clear"), pairs.isEmpty()}, {s("checked"), 2},
          {s("of"), 2}};
}

const Inspection::Group* groupOf(const Inspection& result, const char* title) {
  for (const Inspection::Group& group : result.groups) {
    if (group.title == s(title)) {
      return &group;
    }
  }
  return nullptr;
}

// No uid of the answer in what a person reads.
bool readsWithoutIds(const Inspection& result) {
  static const QRegularExpression id(s("\\b[FO][0-9]+(\\.b[0-9]+)?\\b"));
  QString all = result.text;
  for (const QJsonValue& notice : result.notices) {
    all += notice.toObject().value(s("message")).toString();
  }
  for (const Inspection::Value& value : result.values) {
    all += value.name + value.value + value.tip;
  }
  return !all.contains(id);
}

InterferenceMotionView viewOf(int& asked, QJsonObject& request) {
  InterferenceMotionView view;
  view.positionInput = s("at_angle");
  view.motion = {{s("joint"), s("F9")}, {s("motion"), s("rz")}};
  view.overlapOf = [&asked, &request](const QJsonObject& shape) -> TopoDS_Shape {
    ++asked;
    request = shape;
    return BRepPrimAPI_MakeBox(1.0, 1.0, 1.0).Shape();
  };
  return view;
}

void collisionTests() {
  int asked = 0;
  QJsonObject request;
  InterferenceMotionView view = viewOf(asked, request);
  const QJsonObject answer = answerOf(turn(0, 90), QJsonArray{collides(41.23, 63.1, 52.5, 1234.0)});
  const Inspection away = interferenceMotionInspection(answer, view);
  CHECK(away.values.size() == 1 && away.groups.empty() && away.notices.isEmpty());
  CHECK(asked == 0 && away.shape.IsNull()); // the view shows another position
  if (away.values.size() == 1) {
    const Inspection::Value& row = away.values[0];
    CHECK(row.name == s("Door × Pipe"));
    CHECK(row.value == s("41.23° to 63.1°\n1234 mm³ at 52.5°"));
    CHECK(row.tip.contains(s("First contact at 41.23°")));
    CHECK(row.sets == s("at_angle") && row.setsTo == s("52.5 deg"));
    CHECK(row.marks.size() == 2 && row.emphasis.IsNull());
  }
  CHECK(away.text.contains(s("63.1°<br>1234 mm³")));
  CHECK(away.log == s("1 collide; Door x Pipe collides 41.23..63.1, worst 1234 at 52.5"));
  CHECK(away.actions.size() == 1 && away.actions[0].isolates.size() == 2);
  CHECK(readsWithoutIds(away));

  // At the row's position: its overlap there, asked for with the motion.
  view.at = 52.5 * kDegree;
  const Inspection there = interferenceMotionInspection(answer, view);
  CHECK(asked == 1 && there.red && !there.shape.IsNull() && !there.values[0].emphasis.IsNull());
  CHECK(request.value(s("shape")).toString() == s("interference"));
  CHECK(request.value(s("motion")).toObject().value(s("joint")).toString() == s("F9"));
  CHECK(std::abs(request.value(s("at")).toDouble() - 52.5 * kDegree) < 1e-12);
  CHECK(request.value(s("a")).toObject().value(s("occurrence")).toString() == s("O1"));
  CHECK(request.value(s("b")).toString() == s("F4.b0"));

  // Several ranges, and an overlap from the start that grows.
  QJsonObject grows = collides(10, 20, 15, 8.0);
  grows.insert(s("ranges"), QJsonArray{range(10 * kDegree, 20 * kDegree), range(40 * kDegree, 50 * kDegree)});
  grows.insert(s("volume_at_start"), 2.0);
  const Inspection several = interferenceMotionInspection(answerOf(turn(0, 90), QJsonArray{grows}), view);
  CHECK(several.values[0].value.startsWith(s("10° to 20° and 1 more\n8 mm³")));
  CHECK(several.values[0].tip.contains(s("40° to 50°")) && several.values[0].tip.contains(read("2~mm³ from the start")));
}

void closeAndStartTests() {
  int asked = 0;
  QJsonObject request;
  InterferenceMotionView view = viewOf(asked, request);
  QJsonObject close = pairOf("Arm", "Wall");
  close.insert(s("kind"), s("close"));
  close.insert(s("first"), 5.0);
  close.insert(s("ranges"), QJsonArray{range(5.0, 9.0)});
  close.insert(s("at"), 7.0);
  close.insert(s("distance"), 0.5);
  close.insert(s("points"), QJsonArray{QJsonArray{0.0, 0.0, 0.0}, QJsonArray{0.5, 0.0, 0.0}});
  const QJsonObject slide{{s("joint"), s("F9")}, {s("motion"), s("tz")}, {s("unit"), s("mm")}, {s("from"), 0.0},
                          {s("to"), 20.0}};
  QJsonObject answer = answerOf(slide, QJsonArray{close});
  QJsonObject from = pairOf("Pin", "Bore");
  from.insert(s("volume"), 3.0);
  from.insert(s("at"), 0.0);
  answer.insert(s("overlapping"), QJsonArray{from});
  answer.insert(s("touching"), 2);
  view.positionInput = s("at_length");
  view.at = 7.0;
  const Inspection result = interferenceMotionInspection(answer, view);
  CHECK(asked == 0 && !result.red && result.measurementWire && !result.shape.IsNull()); // the distance's line
  CHECK(result.values.size() == 1 && result.values[0].name == s("Collisions") && result.values[0].value == s("None"));
  const Inspection::Group* near = groupOf(result, "Closer Than Wanted");
  CHECK(near != nullptr && near->values.size() == 1);
  if (near != nullptr && near->values.size() == 1) {
    CHECK(near->values[0].value == s("5 mm to 9 mm\n0.5 mm at 7 mm") && near->values[0].setsTo == s("7 mm"));
  }
  const Inspection::Group* start = groupOf(result, "Overlapping From the Start");
  CHECK(start != nullptr && start->values.size() == 2);
  if (start != nullptr && start->values.size() == 2) {
    CHECK(start->values[0].name == s("Pin × Bore") && start->values[0].value == s("3 mm³"));
    CHECK(start->values[1].name == s("Touching From the Start"));
  }
  CHECK(readsWithoutIds(result));
}

void clearAndUncheckedTests() {
  int asked = 0;
  QJsonObject request;
  InterferenceMotionView view = viewOf(asked, request);
  QJsonObject answer = answerOf(turn(0, 90), QJsonArray());
  QJsonObject least = pairOf("Door", "Pipe");
  least.insert(s("distance"), 0.53);
  least.insert(s("at"), 41.0 * kDegree);
  least.insert(s("points"), QJsonArray{QJsonArray{0.0, 0.0, 0.0}, QJsonArray{0.53, 0.0, 0.0}});
  answer.insert(s("least"), least);
  const Inspection clear = interferenceMotionInspection(answer, view);
  CHECK(clear.values.size() == 1 && clear.values[0].value == s("None over the whole motion"));
  const Inspection::Group* nearest = groupOf(clear, "Least Clearance");
  CHECK(nearest != nullptr && nearest->values.size() == 1 && nearest->values[0].name == s("Door × Pipe") &&
        nearest->values[0].value == s("0.53 mm at 41°"));
  CHECK(clear.log == s("clear; least Door x Pipe: 0.53 at 41"));

  // A span that was not checked: said, and the motion is not clear.
  QJsonObject span = pairOf("Door", "Pipe");
  span.insert(s("from"), 41.0 * kDegree);
  span.insert(s("to"), 42.0 * kDegree);
  span.insert(s("reason"), s("close"));
  answer.insert(s("unchecked"), QJsonArray{span});
  answer.insert(s("clear"), false);
  answer.remove(s("least"));
  const Inspection open = interferenceMotionInspection(answer, view);
  CHECK(open.values.size() == 1 && open.values[0].value == s("None where it was checked"));
  CHECK(open.notices.size() == 1 &&
        open.notices.at(0).toObject().value(s("message")).toString() == s("Not checked between 41° and 42°."));
  CHECK(groupOf(open, "Not Checked") != nullptr);
  CHECK(!open.text.contains(s("over the whole motion")));

  // Where the motion cannot be made no pair is.
  QJsonObject motion = range(80.0 * kDegree, 90.0 * kDegree);
  motion.insert(s("reason"), s("motion"));
  answer.insert(s("unchecked"), QJsonArray{motion, span});
  const Inspection two = interferenceMotionInspection(answer, view);
  const Inspection::Group* spans = groupOf(two, "Not Checked");
  CHECK(two.notices.size() == 1 && spans != nullptr && spans->values.size() == 2);
  if (spans != nullptr && spans->values.size() == 2) {
    CHECK(spans->values[0].name == s("All Pairs") && spans->values[1].name == s("Door × Pipe"));
  }

  // Canceled: what was found stays, with how far it went.
  QJsonObject stopped = answerOf(turn(0, 90), QJsonArray{collides(41, 63, 52, 10.0)});
  stopped.insert(s("stopped"), QJsonObject{{s("reason"), s("cancelled")}, {s("checked"), 1}});
  view.changed = true;
  const Inspection partial = interferenceMotionInspection(stopped, view);
  CHECK(partial.values.size() == 1 && partial.values[0].name == s("Door × Pipe") && partial.notices.size() == 2);
  if (partial.notices.size() == 2) {
    CHECK(partial.notices.at(0).toObject().value(s("message")).toString().contains(s("1 of 2 pairs")));
    CHECK(partial.notices.at(1).toObject().value(s("message")).toString().contains(s("has changed")));
  }
}

// Overlaps the design accepts as meant (mitcad#7242): apart, and one that
// grows on the way with where it does.
void acceptedTests() {
  int asked = 0;
  QJsonObject request;
  const InterferenceMotionView view = viewOf(asked, request);
  const QJsonObject record{{s("id"), 1}, {s("note"), s("Press fit")}, {s("volume"), 400.0}, {s("depth"), 2.0},
                           {s("volume_limit"), 10.0}, {s("depth_limit"), 0.01}, {s("every"), false}};
  QJsonObject meant = pairOf("Pin", "Bore");
  meant.insert(s("volume"), 400.0);
  meant.insert(s("at"), 0.0);
  meant.insert(s("state"), s("accepted"));
  meant.insert(s("accepted"), record);
  QJsonObject answer = answerOf(turn(0, 90), QJsonArray());
  answer.insert(s("accepted"), QJsonArray{meant});
  const Inspection clear = interferenceMotionInspection(answer, view);
  CHECK(clear.values.size() == 1 && clear.values[0].value.startsWith(s("None over the whole motion\n1 overlap")));
  CHECK(clear.groups.size() == 1 && clear.groups[0].folded && clear.groups[0].key == s("accepted"));
  if (clear.groups.size() == 1 && clear.groups[0].values.size() == 1) {
    const Inspection::Value& row = clear.groups[0].values[0];
    CHECK(row.name == s("Pin × Bore") && row.value == s("400 mm³ at 0°") && row.detail.startsWith(s("Press fit")));
    CHECK(row.commands.isEmpty());
  }
  CHECK(clear.actions.empty()); // nothing to isolate
  CHECK(clear.log == s("clear; accepted Pin x Bore: 400") && readsWithoutIds(clear));

  // Deeper than accepted at 45 degrees, its largest overlap at 52.5.
  QJsonObject grows = collides(41.23, 63.1, 52.5, 600.0);
  grows.insert(s("grown"), QJsonObject{{s("in"), QJsonArray{s("depth")}}, {s("depth"), 3.0},
                                       {s("at"), 45.0 * kDegree}, {s("accepted"), record}});
  const Inspection grown = interferenceMotionInspection(answerOf(turn(0, 90), QJsonArray{grows}), view);
  CHECK(grown.values.size() == 1 && grown.groups.empty());
  CHECK(grown.values[0].detail ==
        read("Grown: accepted 400~mm³, now 600~mm³; accepted 2~mm deep, now 3~mm; at 45°"));
  CHECK(grown.text.contains(s("Grown")) && grown.log.endsWith(s("(grown)")));

  // A slide in inches: its positions are kept with their unit too.
  QJsonObject slid = grows;
  QJsonObject elsewhere = grows.value(s("grown")).toObject();
  elsewhere.insert(s("in"), QJsonArray{s("volume")});
  elsewhere.insert(s("at"), 50.8);
  slid.insert(s("grown"), elsewhere);
  slid.insert(s("first"), 25.4);
  slid.insert(s("ranges"), QJsonArray{range(25.4, 76.2)});
  slid.insert(s("at"), 63.5);
  InterferenceMotionView inches = view;
  inches.lengthUnit = s("in");
  const Inspection slide = interferenceMotionInspection(
      answerOf({{s("joint"), s("F9")}, {s("motion"), s("tz")}, {s("unit"), s("mm")}}, QJsonArray{slid}), inches);
  CHECK(slide.values.size() == 1 &&
        slide.values[0].detail == read("Grown: accepted 0.0244095~in³, now 0.0366142~in³; at 2~in"));
  CHECK(slide.values.size() == 1 && slide.values[0].tip == read("First contact at 1~in. Overlaps: 1~in to 3~in"));

  // One that could not be compared is no accepted one, and says why.
  QJsonObject open = collides(41.23, 63.1, 52.5, 600.0);
  open.insert(s("diagnostics"), QJsonArray{s("Not measured.")});
  const Inspection unknown = interferenceMotionInspection(answerOf(turn(0, 90), QJsonArray{open}), view);
  CHECK(unknown.notices.size() == 1 && unknown.values.size() == 1 && unknown.values[0].detail.isEmpty());
}

void positionTests() {
  CHECK(motionPositionText(MotionUnit::Angle, 41.23456 * kDegree, s("mm")) == s("41.235°"));
  CHECK(motionPositionText(MotionUnit::Step, 12.5, s("mm")) == s("step 12.5"));
  CHECK(motionPositionField(MotionUnit::Angle, -0.5 * kDegree, s("mm")) == s("-0.5 deg"));
  CHECK(motionPositionField(MotionUnit::Length, 25.4, s("in")) == s("1 in"));
  CHECK(motionPositionField(MotionUnit::Step, 3.25, s("mm")) == s("3.25"));
  // A field's text is the position it was made of.
  const double at = 52.123456 * kDegree;
  CHECK(sameMotionPosition(MotionUnit::Angle, at, 52.1235 * kDegree));
  CHECK(!sameMotionPosition(MotionUnit::Angle, at, 52.13 * kDegree));
  // The pairs' ranges joined for the slider.
  QJsonObject back = collides(60, 70, 65, 1.0);
  back.insert(s("ranges"), QJsonArray{range(3.0, 2.0), range(5.0, 6.0)});
  QJsonObject other = collides(60, 70, 65, 1.0);
  other.insert(s("ranges"), QJsonArray{range(2.5, 4.0)});
  const auto bad = badMotionRanges(answerOf(turn(0, 360), QJsonArray{back, other}));
  CHECK(bad.size() == 2);
  if (bad.size() == 2) {
    CHECK(bad[0].first == 2.0 && bad[0].second == 4.0 && bad[1].first == 5.0 && bad[1].second == 6.0);
  }
}

// A design with a hinge that has limits, a slide that has none, and a
// motion study.
class MotionModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& query) const override {
    const QString name = query.value(s("query")).toString();
    if (name == s("joints")) {
      const QJsonObject limits{{s("rz"), QJsonObject{{s("min"), 0.0}, {s("max"), 90.0 * kDegree}}}};
      const QJsonObject hinge{{s("uid"), s("F9")},
                              {s("motions"), QJsonArray{s("rz")}},
                              {s("limits"), limits},
                              {s("values"), QJsonObject{{s("rz"), 0.25}}}};
      const QJsonObject slide{{s("uid"), s("F7")}, {s("motions"), QJsonArray{s("tz")}}};
      const QJsonObject flexible{{s("occurrence"), s("O5")},
                                 {s("name"), s("Unit:2")},
                                 {s("values"), QJsonObject{{s("F9"), QJsonObject{{s("rz"), 0.75}}}}}};
      return QJsonObject{{s("joints"), QJsonArray{slide, hinge}}, {s("flexible"), QJsonArray{flexible}}};
    }
    if (name == s("motion_studies")) {
      return QJsonArray{QJsonObject{{s("name"), s("Study1")}, {s("steps"), 60}}};
    }
    if (name == s("document")) {
      return QJsonObject{{s("units"), QJsonObject{{s("length"), s("mm")}}}};
    }
    return QJsonObject();
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }
  QString lengthUnit() const override { return s("mm"); }
};

void inputTests() {
  const MotionModel model;
  CommandState state;
  cmd::startInterferenceMotion(state, model);
  CHECK(!cmd::checksMotion(state)); // the design as shown, until Motion is chosen
  state.setChoice(s("check"), s("motion"));
  state.setChoice(s("motion_of"), s("joint"));
  // The newest joint with a free motion, over its limits.
  cmd::AskedMotion asked = cmd::askedMotion(state);
  CHECK(asked.error.isEmpty() && asked.motion == QJsonObject({{s("joint"), s("F9")}, {s("motion"), s("rz")}}));
  CHECK(std::abs(cmd::restingPosition(asked.motion, model).value_or(-1.0) - 0.25) < 1e-12);
  state.setChoice(s("moves_in"), s("O5"));
  asked = cmd::askedMotion(state);
  CHECK(asked.motion.value(s("occurrence")).toString() == s("O5"));
  CHECK(std::abs(cmd::restingPosition(asked.motion, model).value_or(-1.0) - 0.75) < 1e-12);

  // A kept check: its range, clearance and motion again.
  const QJsonObject kept{{s("motion"), QJsonObject{{s("joint"), s("F9")}, {s("motion"), s("rz")},
                                                   {s("from"), 10.0 * kDegree}}},
                         {s("clearance"), 1.5}};
  CommandState loaded;
  cmd::loadInterferenceMotion(kept, loaded, model);
  CHECK(cmd::checksMotion(loaded) && loaded.text(s("from_angle")) == s("10 deg"));
  CHECK(cmd::askedMotion(loaded).motion.value(s("from")).toString() == s("10 deg"));
  CHECK(!cmd::askedMotion(loaded).motion.contains(s("to")) && cmd::wantedClearance(loaded).toDouble() == 1.5);

  // A kept whole turn begins where it was kept (mitcad#7400), until its
  // range is given.
  CommandState whole;
  cmd::loadInterferenceMotion(
      {{s("motion"), QJsonObject{{s("joint"), s("F9")}, {s("motion"), s("rz")}, {s("start"), 0.5}}}}, whole, model);
  CHECK(cmd::askedMotion(whole).motion.value(s("start")).toDouble() == 0.5);
  whole.setObject(s("motion_given"), QJsonObject{{s("start"), 0.5}, {s("from_angle"), s("10 deg")}});
  CHECK(!cmd::askedMotion(whole).motion.contains(s("start")));

  // A slide without limits asks for its range; a study needs none.
  CommandState sliding;
  cmd::loadInterferenceMotion({{s("motion"), QJsonObject{{s("joint"), s("F7")}, {s("motion"), s("tz")}}}}, sliding,
                              model);
  CHECK(cmd::askedMotion(sliding).asks && cmd::askedMotion(sliding).error.contains(s("From and To")));
  CommandState study;
  cmd::loadInterferenceMotion({{s("motion"), QJsonObject{{s("study"), s("Study1")}}}}, study, model);
  asked = cmd::askedMotion(study);
  CHECK(asked.error.isEmpty() && asked.motion == QJsonObject({{s("study"), s("Study1")}}));
  CHECK(!cmd::restingPosition(asked.motion, model));

  // The position shown stays inside the motion; an empty field is none.
  const QJsonObject motion = turn(0, 90);
  CHECK(cmd::positionInputOf(motion) == s("at_angle") && !cmd::shownPosition(state, motion));
  state.setText(s("at_angle"), s("120 deg"));
  state.setValue(s("at_angle"), 120.0 * kDegree);
  CHECK(cmd::shownPosition(state, motion) == std::optional<double>(motion.value(s("to")).toDouble()));

  // Keep Position drives the joint, or plays the study to the step.
  const QJsonObject drive = cmd::keepPositionCommand(motion, 0.5);
  CHECK(drive.value(s("cmd")).toString() == s("drive_joint") && drive.value(s("joint")).toString() == s("F9"));
  CHECK(drive.value(s("values")).toObject().value(s("rz")).toDouble() == 0.5 && !drive.contains(s("occurrence")));
  const QJsonObject play = cmd::keepPositionCommand({{s("study"), s("Study1")}, {s("unit"), s("step")}}, 12.5);
  CHECK(play.value(s("cmd")).toString() == s("play_study") && play.value(s("step")).toDouble() == 12.5);
}

void sliderTests() {
  MarkedSlider slider;
  slider.resize(200, 24);
  CHECK(slider.markRects().empty());
  slider.setMarks({{0.25, 0.5}, {0.75, 0.75}});
  const std::vector<QRect> marks = slider.markRects();
  CHECK(marks.size() == 2);
  if (marks.size() == 2) {
    // Between a half and a third of the way, and a mark that is still seen.
    CHECK(marks[0].width() > 30 && marks[0].width() < 60 && marks[1].width() >= 2);
    CHECK(marks[0].right() < marks[1].left() && slider.rect().contains(marks[0]) && slider.rect().contains(marks[1]));
  }
}

} // namespace

int interferenceMotionTests() {
  failures = 0;
  collisionTests();
  closeAndStartTests();
  clearAndUncheckedTests();
  acceptedTests();
  positionTests();
  inputTests();
  sliderTests();
  return failures;
}
MITCAD_UNIT_TEST(interferenceMotionTests);
