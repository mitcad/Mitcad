// SPDX-License-Identifier: MIT
// Flatten Board and Bend Again (reference/manufacturing.md, "Flatten Board
// and Bend Again"): actions without a panel that switch one bent board, the
// one the selection is on or the only one there is to switch, through the
// model's `switch_board`. Which shape a board has comes from its
// `board_states` alone, whether a step is added or taken away from the
// command's answer.
#include "BoardSwitchCommands.hpp"

#include "../browser/DocumentHost.hpp"
#include "../framework/Command.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/UserText.hpp"
#include "CommandFactories.hpp"

#include <exception>
#include <functional>
#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

const QString kFlat = QStringLiteral("flat");
const QString kBent = QStringLiteral("bent");

// The `board_states` query: the boards at the timeline marker that a Bend
// Board bent.
QJsonArray boardStates(const CommandContext& context) {
  try {
    return context.queryArray(QStringLiteral("board_states"));
  } catch (const std::exception&) {
    return {};
  }
}

// The board a command that gives a board the shape `to` works on, or why
// there is none.
struct Target {
  QString body;
  QString reason;
};

Target targetOf(const CommandContext& context, const Selection& selection, const QString& to) {
  const Target none{QString(), QObject::tr("Select a board that Bend Board bent")};
  const Target already{QString(), to == kFlat ? QObject::tr("The board is already flat")
                                              : QObject::tr("The board is already bent")};
  const QJsonArray states = boardStates(context);
  const auto bodyOf = [](const QJsonValue& state) {
    return state.toObject().value(QStringLiteral("body")).toString();
  };
  const auto hasShape = [&to](const QJsonValue& state) {
    return state.toObject().value(QStringLiteral("shape")).toString() == to;
  };
  if (selection.isEmpty()) {
    // The design's only board that has the other shape.
    QStringList bodies;
    for (const QJsonValue& state : states) {
      if (!hasShape(state)) {
        bodies << bodyOf(state);
      }
    }
    if (bodies.size() == 1) {
      return {bodies.first(), QString()};
    }
    return states.size() == 1 ? already : none;
  }
  // The one body everything selected is on, in any of its occurrences.
  QStringList owners;
  for (const SelectionItem& item : selection) {
    if (item.kind != SelectKind::Body && item.kind != SelectKind::Face && item.kind != SelectKind::Edge &&
        item.kind != SelectKind::Vertex) {
      return none;
    }
    if (!owners.contains(item.owner)) {
      owners << item.owner;
    }
  }
  if (owners.size() > 1) {
    return {QString(), oneBoardOnlyReason()};
  }
  for (const QJsonValue& state : states) {
    if (bodyOf(state) == owners.first()) {
      return hasShape(state) ? already : Target{owners.first(), QString()};
    }
  }
  return none;
}

CommandDef boardSwitchCommand(const CommandContext& context, DocumentHost& host,
                              std::function<Selection()> selection, const QString& id, const QString& to) {
  CommandDef def;
  def.id = id;
  def.name = boardSwitchName(to);
  def.icon = boardSwitchIcon(to);
  def.kind = CommandDef::Kind::Action;
  def.mode = CommandDef::Mode::Model;
  def.enabled = [&context, selection, to] { return !targetOf(context, selection(), to).body.isEmpty(); };
  def.disabledReason = [&context, selection, to] { return targetOf(context, selection(), to).reason; };
  // The view's menu offers it on a board that has the other shape.
  def.offeredFor = [&context, to](const Selection& items) {
    return !items.isEmpty() && !targetOf(context, items, to).body.isEmpty();
  };
  def.run = [&context, &host, selection = std::move(selection), to] {
    if (const Target target = targetOf(context, selection(), to); !target.body.isEmpty()) {
      switchBoard(host, target.body, to);
    }
  };
  return def;
}

} // namespace

QString otherBoardShape(const QString& shape) { return shape == kFlat ? kBent : kFlat; }

QString boardSwitchName(const QString& to) {
  return to == kFlat ? QObject::tr("Flatten Board") : QObject::tr("Bend Again");
}

QString boardSwitchIcon(const QString& to) {
  return to == kFlat ? QStringLiteral("flatten_board") : QStringLiteral("bend_again");
}

QString oneBoardOnlyReason() { return QObject::tr("Select only one board"); }

bool switchBoard(DocumentHost& host, const QString& body, const QString& to) {
  const CommandContext& model = host.model();
  // The board's name, and its last switch's while that one is still there:
  // the model may take it away.
  const QString board = model.bodyName(body);
  QString last;
  QString lastName;
  for (const QJsonValue& state : boardStates(model)) {
    if (state.toObject().value(QStringLiteral("body")).toString() == body) {
      last = state.toObject().value(QStringLiteral("last_switch")).toString();
      lastName = last.isEmpty() ? QString() : model.featureName(last);
    }
  }
  QJsonObject answer;
  if (!host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("switch_board")},
                             {QStringLiteral("body"), body},
                             {QStringLiteral("to"), to}},
                            &answer)) {
    return false;
  }
  const QString added = answer.value(QStringLiteral("added")).toString();
  const QString removed = answer.value(QStringLiteral("removed")).toString();
  const QString what = !added.isEmpty() ? QStringLiteral("added ") + model.featureName(added)
                                        : QStringLiteral("removed ") + (removed == last ? lastName : removed);
  qInfo().noquote() << QStringLiteral("Board %1: %2 (%3)").arg(board, to, what);
  // What the switch could not take along, such as a cut that has no wood on
  // the flat board, said at once: the board looks finished without it.
  QStringList warnings;
  for (const QString& shown : shownTexts(answer, QStringLiteral("warnings"), QStringLiteral("warning_messages"))) {
    warnings << modelMessage(shown);
  }
  if (!warnings.isEmpty()) {
    const QString said = warnings.join(QStringLiteral("; "));
    host.showStatus(to == kFlat ? QObject::tr("Flatten Board on %1: %2").arg(board, said)
                                : QObject::tr("Bend Again on %1: %2").arg(board, said),
                    NoticeLevel::Warning);
  }
  return true;
}

namespace cmd {

CommandDef flattenBoardCommand(const CommandContext& context, DocumentHost& host,
                               std::function<Selection()> selection) {
  CommandDef def =
      boardSwitchCommand(context, host, std::move(selection), QStringLiteral("solid.flatten_board"), kFlat);
  def.tooltip = QObject::tr("Lays the board that Bend Board bent flat again, to cut it or for CAM");
  def.keywords = {QStringLiteral("unbend"), QStringLiteral("unfold"), QStringLiteral("flat"), QStringLiteral("kerf"),
                  QStringLiteral("wood")};
  return def;
}

CommandDef bendAgainCommand(const CommandContext& context, DocumentHost& host,
                            std::function<Selection()> selection) {
  CommandDef def =
      boardSwitchCommand(context, host, std::move(selection), QStringLiteral("solid.bend_again"), kBent);
  def.tooltip = QObject::tr("Bends the flattened board back to the shape Bend Board gave it");
  def.keywords = {QStringLiteral("refold"), QStringLiteral("bent"), QStringLiteral("kerf"), QStringLiteral("wood")};
  return def;
}

} // namespace cmd

} // namespace mitcad
