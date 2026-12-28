// SPDX-License-Identifier: MIT
#pragma once

// The Interference panel's inputs for a check over a motion (mitcad#7238,
// app/command-notes/interference-motion.md): Check, the joint with its free
// motion and range or the motion study, the least clearance, and the
// position the view shows. They read the model when a joint is picked, not
// at each look at the panel. The command is InspectCommands.cpp's; what it
// shows of the answer is InterferenceMotion.hpp's.

#include <map>
#include <memory>
#include <mutex>
#include <optional>

#include <QByteArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QVector>
#include <TopoDS_Shape.hxx>

#include "../framework/Command.hpp"

namespace mitcad {
namespace cmd {

// The panel's last answer: Show Threaded Joints and the position of a motion
// show it again without another check, which takes minutes over many bodies.
// For one opening of the panel, one request and one revision of the design.
// (Locked: an inspection of the native window runs on the model's worker.)
struct InterferenceAnswer {
  std::mutex mutex;
  bool known = false;
  bool fresh = false; // not shown by the panel's rows yet (CommandDef::inspected)
  QJsonObject request;
  QJsonValue revision;
  QJsonObject answer;
  std::map<QByteArray, TopoDS_Shape> overlaps; // by their requests
  // Where the design has the checked joint now; none for a study.
  std::optional<double> resting;
  // A kept check over a motion the panel opened (mitcad#7238): what it was
  // made of then, and the request that runs it again.
  QString keptState;
  QJsonObject keptRequest;

  void forget();
};

// Check and what it asks for with a motion: the joint, its motion and the
// range, or the motion study. Before the bodies.
QVector<InputDef> interferenceMotionInputs(const CommandContext& context);

// Least Clearance.
InputDef interferenceClearanceInput();

// The Position fields with the slider that marks the bad ranges, one for
// each measure a motion has (an angle, a length, a study's steps).
QVector<InputDef> interferencePositionInputs(const CommandContext& context,
                                             const std::shared_ptr<InterferenceAnswer>& last);

// Whether the panel checks a motion.
bool checksMotion(const CommandState& state);

// A new panel's start (the newest joint with a free motion, or a study),
// and a kept check's.
void startInterferenceMotion(CommandState& state, const CommandContext& context);
void loadInterferenceMotion(const QJsonObject& analysis, CommandState& state, const CommandContext& context);

// The `motion` of the query, or why there is none yet.
struct AskedMotion {
  QJsonObject motion;
  QString error;
  bool asks = false; // the error only says what is still to be given
};
AskedMotion askedMotion(const CommandState& state);

// The wanted clearance as the query takes it; undefined for 0.
QJsonValue wantedClearance(const CommandState& state);

// The Position input of an answer's motion, and the position the view shows,
// inside the motion; none while the field is empty.
QString positionInputOf(const QJsonObject& motion);
std::optional<double> shownPosition(const CommandState& state, const QJsonObject& motion);

// Where the design has the joint of a query's `motion` now; none for a
// motion study.
std::optional<double> restingPosition(const QJsonObject& motion, const CommandContext& context);

// The model command Keep Position runs: the joint driven, or the study
// played, to `at`.
QJsonObject keepPositionCommand(const QJsonObject& motion, double at);

} // namespace cmd
} // namespace mitcad
