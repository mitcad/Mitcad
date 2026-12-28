// SPDX-License-Identifier: MIT
#include "InterferenceMotionInputs.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>
#include <utility>

#include <QJsonArray>
#include <QObject>
#include <QPair>
#include <QStringList>

#include "InterferenceMotion.hpp"
#include "JointMotions.hpp"

// The labels of the fixed choices, translated where the panel shows them
// (choiceText).
[[maybe_unused]] static const char* const kInterferenceMotionChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Shown Position"),
    QT_TRANSLATE_NOOP("Choice", "Motion"),
    QT_TRANSLATE_NOOP("Choice", "Joint"),
    QT_TRANSLATE_NOOP("Choice", "Motion Study"),
    QT_TRANSLATE_NOOP("Choice", "Its Component"),
};

namespace mitcad {
namespace cmd {

namespace {

// As CommandSupport.hpp has it, which needs the bridge's headers: test_app
// builds this file without them.
using Choices = QVector<QPair<QString, QString>>;

constexpr double kDegrees = 57.295779513082320877;

const QString kCheck = QStringLiteral("check");
const QString kShown = QStringLiteral("shown");
const QString kMotion = QStringLiteral("motion");
const QString kOf = QStringLiteral("motion_of");
const QString kJoint = QStringLiteral("joint");
const QString kStudy = QStringLiteral("study");
const QString kJointMotion = QStringLiteral("joint_motion");
const QString kMovesIn = QStringLiteral("moves_in");
const QString kFromAngle = QStringLiteral("from_angle");
const QString kToAngle = QStringLiteral("to_angle");
const QString kFromLength = QStringLiteral("from_length");
const QString kToLength = QStringLiteral("to_length");
const QString kClearance = QStringLiteral("clearance");
const QString kAtAngle = QStringLiteral("at_angle");
const QString kAtLength = QStringLiteral("at_length");
const QString kAtStep = QStringLiteral("at_step");
// Where a kept check's whole turn begins (mitcad#7400): no input, kept in
// kGiven with the range until another motion is chosen.
const QString kStart = QStringLiteral("start");

// Objects of the state, read from the model once: the design's motion
// studies ({"studies": [names]}), the picked joint's entry of the `joints`
// query with the flexible occurrences it moves in ("in": [{"occurrence",
// "name"}]), and the range and clearance as they were committed.
const QString kDesign = QStringLiteral("motion_design");
const QString kEntry = QStringLiteral("motion_joint");
const QString kGiven = QStringLiteral("motion_given");

using Test = std::function<bool(const CommandState&)>;

bool ofStudy(const CommandState& state) { return checksMotion(state) && state.choice(kOf) == kStudy; }
bool ofJoint(const CommandState& state) { return checksMotion(state) && state.choice(kOf) != kStudy; }

QString jointMotion(const CommandState& state) {
  const QStringList motions = jointMotions(state.object(kEntry));
  const QString chosen = state.choice(kJointMotion);
  return motions.contains(chosen) ? chosen : motions.value(0);
}

bool turns(const CommandState& state) { return ofJoint(state) && isTurn(jointMotion(state)); }
bool slides(const CommandState& state) {
  const QString motion = jointMotion(state);
  return ofJoint(state) && !motion.isEmpty() && !isTurn(motion);
}

QStringList studyNames(const CommandState& state) {
  QStringList names;
  for (const QJsonValue& name : state.object(kDesign).value(QStringLiteral("studies")).toArray()) {
    names << name.toString();
  }
  return names;
}

void setField(CommandState& state, const QString& input, const QString& text) {
  state.setText(input, text);
  state.setExpression(input, text);
  // Evaluated by the session, as if typed.
  state.setValue(input, std::numeric_limits<double>::quiet_NaN());
}

void clearPosition(CommandState& state) {
  for (const QString& input : {kAtAngle, kAtLength, kAtStep}) {
    setField(state, input, QString());
  }
}

// Another motion: its whole range, seen where the design has it.
void clearRange(CommandState& state) {
  for (const QString& input : {kFromAngle, kToAngle, kFromLength, kToLength}) {
    setField(state, input, QString());
  }
  QJsonObject given = state.object(kGiven);
  for (const QString& input : {kFromAngle, kToAngle, kFromLength, kToLength, kStart}) {
    given.remove(input);
  }
  state.setObject(kGiven, given);
  clearPosition(state);
}

// The flexible occurrences that have a position of their own of a joint.
QJsonArray flexibleWith(const QString& joint, const CommandContext& context) {
  QJsonArray in;
  try {
    const QJsonObject answer =
        context.queryObject({{QStringLiteral("query"), QStringLiteral("joints")}, {QStringLiteral("dof"), false}});
    for (const QJsonValue& value : answer.value(QStringLiteral("flexible")).toArray()) {
      const QJsonObject flexible = value.toObject();
      if (flexible.value(QStringLiteral("values")).toObject().contains(joint)) {
        in.append(QJsonObject{{QStringLiteral("occurrence"), flexible.value(QStringLiteral("occurrence"))},
                              {QStringLiteral("name"), flexible.value(QStringLiteral("name"))}});
      }
    }
  } catch (const std::exception&) {
    return QJsonArray();
  }
  return in;
}

void readJoint(CommandState& state, const CommandContext& context) {
  const Selection& items = std::as_const(state).items(kJoint);
  QJsonObject entry;
  if (!items.isEmpty()) {
    entry = jointOf(items.first().owner, context);
    if (!entry.isEmpty()) {
      entry.insert(QStringLiteral("in"), flexibleWith(items.first().owner, context));
    }
  }
  state.setObject(kEntry, entry);
  state.setChoice(kJointMotion, jointMotion(state));
}

void readStudies(CommandState& state, const CommandContext& context) {
  QJsonArray studies;
  for (const QJsonValue& study : context.queryArray(QStringLiteral("motion_studies"))) {
    studies.append(study.toObject().value(QStringLiteral("name")));
  }
  state.setObject(kDesign, QJsonObject{{QStringLiteral("studies"), studies}});
}

// The value of a joint's limit ("min", "max"); none without one.
QJsonValue limitOf(const CommandState& state, const char* end) {
  return state.object(kEntry)
      .value(QStringLiteral("limits"))
      .toObject()
      .value(jointMotion(state))
      .toObject()
      .value(QLatin1String(end));
}

QString shownValue(const QString& motion, double value, const CommandContext& context) {
  return motionPositionField(isTurn(motion) ? MotionUnit::Angle : MotionUnit::Length, value, context.lengthUnit());
}

// What an empty From (`end` "min") or To stands for: the joint's limit; for
// a turn without one, a whole turn (reference/construction-measure.md).
QString emptyEnd(const CommandState& state, const char* end, const CommandContext& context) {
  const QString motion = jointMotion(state);
  if (const QJsonValue limit = limitOf(state, end); limit.isDouble()) {
    return shownValue(motion, limit.toDouble(), context);
  }
  return isTurn(motion) ? QObject::tr("a whole turn") : QObject::tr("no limit: give it");
}

void commit(CommandState& state, const QString& input) {
  QJsonObject given = state.object(kGiven);
  const QString text = state.expression(input).trimmed();
  if (text.isEmpty()) {
    given.remove(input);
  } else {
    given.insert(input, text);
  }
  state.setObject(kGiven, given);
}

// The clearance in mm, as the query takes it.
void giveClearance(CommandState& state, double clearance) {
  QJsonObject given = state.object(kGiven);
  given.insert(kClearance, std::isfinite(clearance) ? clearance : 0.0);
  state.setObject(kGiven, given);
}

InputDef rangeInput(const QString& id, const QString& label, const QString& tip, ValueKind kind, const char* end,
                    Test visible) {
  return valueInput(id, label, kind, QString())
      .withTooltip(tip)
      .withVisible(std::move(visible))
      .withAuto([end](const CommandState& state, const CommandContext& context) { return emptyEnd(state, end, context); })
      // Not at each key: a check may take a minute.
      .withOnCommit([id](CommandState& state, const CommandContext&) { commit(state, id); });
}

InputDef positionInput(const QString& id, MotionUnit unit, ValueKind kind, const CommandContext& context,
                       const std::shared_ptr<InterferenceAnswer>& last) {
  // The answer's motion while it is the one the inputs ask for.
  const auto shown = [last, id](const CommandState& state) -> std::optional<QJsonObject> {
    const std::lock_guard<std::mutex> lock(last->mutex);
    const QJsonObject motion = last->answer.value(QStringLiteral("motion")).toObject();
    if (!last->known || motion.isEmpty() || positionInputOf(motion) != id || !checksMotion(state)) {
      return std::nullopt;
    }
    const QJsonObject asked = askedMotion(state).motion;
    const bool same = motion.contains(kStudy)
                          ? asked.value(kStudy) == motion.value(kStudy)
                          : asked.value(kJoint) == motion.value(kJoint) && asked.value(kMotion) == motion.value(kMotion);
    return same ? std::optional<QJsonObject>(motion) : std::nullopt;
  };
  const CommandContext* model = &context;
  return valueInput(id, QObject::tr("Position"), kind, QString())
      .withTooltip(QObject::tr("Where in the motion the view shows the bodies; the design does not move"))
      .withVisible([shown](const CommandState& state) { return shown(state).has_value(); })
      .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("as designed"); })
      .withSliderSpan(
          [last, shown](const CommandState& state) {
            InputDef::SliderSpan span;
            const std::optional<QJsonObject> motion = shown(state);
            if (!motion) {
              return span;
            }
            const double from = motion->value(QStringLiteral("from")).toDouble();
            const double to = motion->value(QStringLiteral("to")).toDouble();
            const std::lock_guard<std::mutex> lock(last->mutex);
            span.least = std::min(from, to);
            span.most = std::max(from, to);
            double resting = last->resting.value_or(from);
            constexpr double kTurn = 360.0 / kDegrees;
            if (positionInputOf(*motion) == kAtAngle && span.most - span.least > kTurn - 1e-9) {
              // A kept check's whole turn begins where the joint was then:
              // the same place in that turn (mitcad#7400).
              if (resting < span.least) {
                resting += kTurn * std::ceil((span.least - resting) / kTurn);
              } else if (resting > span.most) {
                resting -= kTurn * std::ceil((resting - span.most) / kTurn);
              }
            }
            span.resting = std::clamp(resting, span.least, span.most);
            span.marked = badMotionRanges(last->answer);
            return span;
          },
          [unit, model](double value) {
            // A drag's step: hundredths are enough.
            const double scale = unit == MotionUnit::Angle ? kDegrees : 1.0;
            return motionPositionField(unit, std::round(value * scale * 100.0) / 100.0 / scale, model->lengthUnit());
          });
}

} // namespace

void InterferenceAnswer::forget() {
  const std::lock_guard<std::mutex> lock(mutex);
  known = false;
  fresh = false;
  answer = QJsonObject();
  overlaps.clear();
  resting.reset();
  keptState.clear();
  keptRequest = QJsonObject();
}

bool checksMotion(const CommandState& state) { return state.choice(kCheck) == kMotion; }

QVector<InputDef> interferenceMotionInputs(const CommandContext& context) {
  const CommandContext* model = &context;
  return {
      choiceInput(kCheck, QObject::tr("Check"),
                  {{kShown, QStringLiteral("Shown Position")}, {kMotion, QStringLiteral("Motion")}}, kShown)
          .withTooltip(QObject::tr("The design as it is now, or every position of a joint's motion or a motion study")),
      choiceInput(kOf, QObject::tr("Motion Of"),
                  {{kJoint, QStringLiteral("Joint")}, {kStudy, QStringLiteral("Motion Study")}}, kJoint)
          .withTooltip(QObject::tr("One joint over its range, or a motion study over all its steps"))
          .withVisible([](const CommandState& state) { return checksMotion(state) && !studyNames(state).isEmpty(); })
          .withOnChange([](CommandState& state, const CommandContext&) { clearPosition(state); }),
      choiceInput(kStudy, QObject::tr("Motion Study"), {}, QString())
          .withTooltip(QObject::tr("The motion study whose steps are checked"))
          .withVisible(ofStudy)
          .withChoices([](const CommandState& state) {
            Choices choices;
            for (const QString& name : studyNames(state)) {
              choices.append({name, name});
            }
            return choices;
          })
          .withOnChange([](CommandState& state, const CommandContext&) { clearPosition(state); }),
      // It takes picks once its row is clicked: the bodies take the first
      // clicks.
      selectionInput(kJoint, QObject::tr("Joint"), SelectKind::Feature, 1, 1)
          .withTooltip(QObject::tr("A joint with free motions, in the timeline or the browser"))
          .withChosenByClick()
          .withVisible(ofJoint)
          .withAccepts([model](const SelectionItem& item) {
            return item.kind == SelectKind::Feature && !jointMotions(jointOf(item.owner, *model)).isEmpty();
          })
          .withOnChange([](CommandState& state, const CommandContext& design) {
            readJoint(state, design);
            clearRange(state);
          }),
      choiceInput(kJointMotion, QObject::tr("Motion"), {}, QString())
          .withTooltip(QObject::tr("Which of the joint's free motions is checked: a turn or a slide"))
          .withVisible([](const CommandState& state) { return ofJoint(state) && !jointMotion(state).isEmpty(); })
          .withChoices([](const CommandState& state) {
            Choices choices;
            for (const QString& motion : jointMotions(state.object(kEntry))) {
              choices.append({motion, motionLabel(motion)});
            }
            return choices;
          })
          .withOnChange([](CommandState& state, const CommandContext&) { clearRange(state); }),
      choiceInput(kMovesIn, QObject::tr("Moves In"), {}, QString())
          .withTooltip(QObject::tr("The joint's component wherever it is placed, or one flexible occurrence alone"))
          .withVisible([](const CommandState& state) {
            return ofJoint(state) && !state.object(kEntry).value(QStringLiteral("in")).toArray().isEmpty();
          })
          .withChoices([](const CommandState& state) {
            Choices choices;
            choices.append({QString(), QStringLiteral("Its Component")});
            for (const QJsonValue& value : state.object(kEntry).value(QStringLiteral("in")).toArray()) {
              choices.append({value.toObject().value(QStringLiteral("occurrence")).toString(),
                              value.toObject().value(QStringLiteral("name")).toString()});
            }
            return choices;
          })
          .withOnChange([](CommandState& state, const CommandContext&) {
            // The joint is somewhere else there: its whole turn begins anew.
            QJsonObject given = state.object(kGiven);
            given.remove(kStart);
            state.setObject(kGiven, given);
            clearPosition(state);
          }),
      rangeInput(kFromAngle, QObject::tr("From"), QObject::tr("Where the check begins; empty: the joint's lower limit"),
                 ValueKind::Angle, "min", turns),
      rangeInput(kToAngle, QObject::tr("To"), QObject::tr("Where the check ends; empty: the joint's upper limit"),
                 ValueKind::Angle, "max", turns),
      rangeInput(kFromLength, QObject::tr("From"),
                 QObject::tr("Where the check begins; empty: the joint's lower limit"), ValueKind::Length, "min", slides),
      rangeInput(kToLength, QObject::tr("To"), QObject::tr("Where the check ends; empty: the joint's upper limit"),
                 ValueKind::Length, "max", slides),
  };
}

InputDef interferenceClearanceInput() {
  return valueInput(kClearance, QObject::tr("Least Clearance"), ValueKind::Length, QStringLiteral("0 mm"))
      .withTooltip(QObject::tr("Pairs that come closer than this are listed too; 0: collisions only"))
      .withVisible(checksMotion)
      .withStepMinimum(0.0)
      .withOnCommit([](CommandState& state, const CommandContext&) { giveClearance(state, state.value(kClearance)); });
}

QVector<InputDef> interferencePositionInputs(const CommandContext& context,
                                             const std::shared_ptr<InterferenceAnswer>& last) {
  return {positionInput(kAtAngle, MotionUnit::Angle, ValueKind::Angle, context, last),
          positionInput(kAtLength, MotionUnit::Length, ValueKind::Length, context, last),
          positionInput(kAtStep, MotionUnit::Step, ValueKind::Unitless, context, last)};
}

void startInterferenceMotion(CommandState& state, const CommandContext& context) {
  readStudies(state, context);
  state.setObject(kGiven, QJsonObject());
  QString newest;
  int number = -1;
  for (const QJsonValue& value : jointList(context)) {
    const QString uid = value.toObject().value(QStringLiteral("uid")).toString();
    if (!jointMotions(value.toObject()).isEmpty() && uid.mid(1).toInt() > number) {
      number = uid.mid(1).toInt();
      newest = uid;
    }
  }
  if (!newest.isEmpty()) {
    state.setItems(kJoint, {{SelectKind::Feature, newest, QString(), QString()}});
  }
  readJoint(state, context);
  const QStringList studies = studyNames(state);
  if (!studies.isEmpty()) {
    state.setChoice(kStudy, studies.first());
    if (newest.isEmpty()) {
      state.setChoice(kOf, kStudy);
    }
  }
}

void loadInterferenceMotion(const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
  startInterferenceMotion(state, context);
  const QJsonObject motion = analysis.value(kMotion).toObject();
  state.setChoice(kCheck, motion.isEmpty() ? kShown : kMotion);
  if (motion.isEmpty()) {
    return;
  }
  if (const QString study = motion.value(kStudy).toString(); !study.isEmpty()) {
    state.setChoice(kOf, kStudy);
    state.setChoice(kStudy, study);
  } else {
    state.setChoice(kOf, kJoint);
    state.setItems(kJoint, {{SelectKind::Feature, motion.value(kJoint).toString(), QString(), QString()}});
    readJoint(state, context);
    const QString kept = motion.value(kMotion).toString();
    state.setChoice(kJointMotion, kept);
    state.setChoice(kMovesIn, motion.value(QStringLiteral("occurrence")).toString());
    const auto take = [&](const char* key, const QString& angle, const QString& length) {
      if (const QJsonValue end = motion.value(QLatin1String(key)); end.isDouble()) {
        const QString input = isTurn(kept) ? angle : length;
        setField(state, input, shownValue(kept, end.toDouble(), context));
        commit(state, input);
      }
    };
    take("from", kFromAngle, kFromLength);
    take("to", kToAngle, kToLength);
    if (const QJsonValue start = motion.value(kStart); start.isDouble()) {
      QJsonObject given = state.object(kGiven);
      given.insert(kStart, start);
      state.setObject(kGiven, given);
    }
  }
  if (const double clearance = analysis.value(kClearance).toDouble(); clearance > 0.0) {
    setField(state, kClearance, motionPositionField(MotionUnit::Length, clearance, context.lengthUnit()));
    giveClearance(state, clearance);
  }
}

AskedMotion askedMotion(const CommandState& state) {
  if (ofStudy(state)) {
    const QString study = state.choice(kStudy);
    if (!studyNames(state).contains(study)) {
      return {QJsonObject(), QObject::tr("The motion study is not in the design any more: choose another one."), true};
    }
    return {QJsonObject{{kStudy, study}}, QString(), false};
  }
  const QJsonObject entry = state.object(kEntry);
  const QString motion = jointMotion(state);
  if (entry.isEmpty() || motion.isEmpty()) {
    return {QJsonObject(), QObject::tr("Select a joint with a free motion."), true};
  }
  QJsonObject asked{{kJoint, entry.value(QStringLiteral("uid"))}, {kMotion, motion}};
  if (const QString occurrence = state.choice(kMovesIn); !occurrence.isEmpty()) {
    asked.insert(QStringLiteral("occurrence"), occurrence);
  }
  const QJsonObject given = state.object(kGiven);
  const bool turn = isTurn(motion);
  const QString from = given.value(turn ? kFromAngle : kFromLength).toString();
  const QString to = given.value(turn ? kToAngle : kToLength).toString();
  if (!turn && ((from.isEmpty() && !limitOf(state, "min").isDouble()) ||
                (to.isEmpty() && !limitOf(state, "max").isDouble()))) {
    return {QJsonObject(), QObject::tr("The joint slides without limits: give the range to check, From and To."), true};
  }
  if (!from.isEmpty()) {
    asked.insert(QStringLiteral("from"), from);
  }
  if (!to.isEmpty()) {
    asked.insert(QStringLiteral("to"), to);
  }
  if (from.isEmpty() && to.isEmpty() && given.contains(kStart)) {
    asked.insert(kStart, given.value(kStart));
  }
  return {asked, QString(), false};
}

QJsonValue wantedClearance(const CommandState& state) {
  const double given = state.object(kGiven).value(kClearance).toDouble();
  return given == 0.0 ? QJsonValue(QJsonValue::Undefined) : QJsonValue(given);
}

QString positionInputOf(const QJsonObject& motion) {
  switch (motionUnitOf(motion)) {
  case MotionUnit::Angle:
    return kAtAngle;
  case MotionUnit::Length:
    return kAtLength;
  case MotionUnit::Step:
    break;
  }
  return kAtStep;
}

std::optional<double> shownPosition(const CommandState& state, const QJsonObject& motion) {
  const QString input = positionInputOf(motion);
  const double at = state.value(input);
  if (state.text(input).trimmed().isEmpty() || !std::isfinite(at)) {
    return std::nullopt;
  }
  const double from = motion.value(QStringLiteral("from")).toDouble();
  const double to = motion.value(QStringLiteral("to")).toDouble();
  return std::clamp(at, std::min(from, to), std::max(from, to));
}

std::optional<double> restingPosition(const QJsonObject& motion, const CommandContext& context) {
  if (motion.contains(kStudy)) {
    return std::nullopt;
  }
  const QString joint = motion.value(kJoint).toString();
  const QString axis = motion.value(kMotion).toString();
  QJsonValue at;
  if (const QString occurrence = motion.value(QStringLiteral("occurrence")).toString(); !occurrence.isEmpty()) {
    const QJsonObject answer =
        context.queryObject({{QStringLiteral("query"), QStringLiteral("joints")}, {QStringLiteral("dof"), false}});
    for (const QJsonValue& value : answer.value(QStringLiteral("flexible")).toArray()) {
      if (value.toObject().value(QStringLiteral("occurrence")).toString() == occurrence) {
        at = value.toObject().value(QStringLiteral("values")).toObject().value(joint).toObject().value(axis);
      }
    }
  } else {
    at = jointOf(joint, context).value(QStringLiteral("values")).toObject().value(axis);
  }
  return at.isDouble() ? std::optional<double>(at.toDouble()) : std::nullopt;
}

QJsonObject keepPositionCommand(const QJsonObject& motion, double at) {
  if (motion.contains(kStudy)) {
    return {{QStringLiteral("cmd"), QStringLiteral("play_study")},
            {QStringLiteral("study"), motion.value(kStudy)},
            {QStringLiteral("step"), at}};
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drive_joint")},
                      {QStringLiteral("joint"), motion.value(kJoint)},
                      {QStringLiteral("values"), QJsonObject{{motion.value(kMotion).toString(), at}}}};
  if (motion.contains(QStringLiteral("occurrence"))) {
    command.insert(QStringLiteral("occurrence"), motion.value(QStringLiteral("occurrence")));
  }
  return command;
}

} // namespace cmd
} // namespace mitcad
