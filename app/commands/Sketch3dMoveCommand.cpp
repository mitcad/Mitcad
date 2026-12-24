// SPDX-License-Identifier: MIT
// Move/Copy in a 3D sketch (mitcad#6144, app/COMMANDS.md "Move/Copy in a 3D
// sketch"): the panel the SKETCH tab's Move/Copy (M) opens while a 3D
// sketch is edited. It takes the sketch's points and curves and moves them
// by distances along the sketch's X, Y and Z axes, turns them about an axis,
// an edge or a sketch line, or takes them from one point to another picked
// with the 3D sketch's snaps, and runs `sketch3d.move`
// (reference/sketch-3d.md "Moving and copying 3D sketch geometry"). The
// preview is the command applied and taken back (CommandDef::sketchCommand),
// its warnings (what holds the geometry) in the panel; OK keeps it as one
// undo step.
#include "Commands.hpp"

#include <functional>
#include <memory>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QPair>
#include <QStringList>
#include <QVector>
#include <QtLogging>

#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../sketch/Sketch3dController.hpp"
#include "../sketch/Sketch3dModel.hpp"
#include "../sketch/Sketch3dMove.hpp"
#include "CommandSupport.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kSketch3dMoveChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Translate"),
    QT_TRANSLATE_NOOP("Choice", "Rotate"),
    QT_TRANSLATE_NOOP("Choice", "Point to Point"),
    QT_TRANSLATE_NOOP("Choice", "Sketch X Axis"),
    QT_TRANSLATE_NOOP("Choice", "Sketch Y Axis"),
    QT_TRANSLATE_NOOP("Choice", "Sketch Z Axis"),
};

namespace mitcad {
namespace {

using Controller = std::function<sketch::Sketch3dController*()>;

// The 3D sketch being edited, or none.
sketch::Sketch3dController* editedSketch(const Controller& controller) {
  sketch::Sketch3dController* c = controller ? controller() : nullptr;
  return c != nullptr && c->isActive() ? c : nullptr;
}

// Whether the Move Type is `type`; Translate also before the choice has a
// value.
std::function<bool(const CommandState&)> typeIs(const char* type) {
  const QString wanted = QString::fromLatin1(type);
  return [wanted](const CommandState& s) {
    const QString chosen = s.choice(QStringLiteral("type"));
    return chosen == wanted || (chosen.isEmpty() && wanted == QStringLiteral("translate"));
  };
}

// The 3D sketch's own points and curves: what is moved.
InputDef moveObjects(const Controller& controller) {
  return selectionInput(QStringLiteral("entities"), QObject::tr("Objects"),
                        SelectKind::SketchCurve | SelectKind::SketchPoint, 1, 0)
      .withTooltip(QObject::tr("Points and curves of the 3D sketch; a curve's points go with it"))
      .withAccepts([controller](const SelectionItem& item) {
        const sketch::Sketch3dController* c = editedSketch(controller);
        if (c == nullptr || item.owner != c->uid()) {
          return false;
        }
        return item.kind == SelectKind::SketchPoint ? c->model().point(item.name) != nullptr
                                                    : c->model().curve(item.name) != nullptr;
      });
}

// A distance along one of the sketch's axes.
InputDef distanceInput(const QString& id, const QString& label, const QString& tip) {
  return valueInput(id, label, ValueKind::Length, QStringLiteral("0 mm"))
      .withTooltip(tip)
      .withVisible(typeIs("translate"));
}

// A point of Point to Point: a point of the sketch, or a place its snaps
// found (the origin, a line's middle, a vertex or an edge of a body, a
// place on a curve or a face), which the 3D sketch's controller picks
// (Sketch3dController::panelSnapPick).
InputDef snapInput(const Controller& controller, const QString& id, const QString& label, const QString& tip) {
  InputDef input = selectionInput(id, label, SelectKind::SketchPoint, 1, 1)
                       .withAccepts([controller](const SelectionItem& item) {
                         const sketch::Sketch3dController* c = editedSketch(controller);
                         return c != nullptr && item.owner == c->uid() &&
                                sketch::pickPlace3(c->model(), item.name).has_value();
                       })
                       .withTooltip(tip)
                       .withVisible(typeIs("point_to_point"));
  input.sketchSnaps = true;
  input.snapKinds = SelectKind::SketchCurve | SelectKind::Vertex | SelectKind::Edge | SelectKind::Face |
                    SelectKind::Point;
  return input;
}

// The axis of a turn: the picked one, else the sketch's own.
QJsonObject turnAxis(const CommandState& s) {
  const Selection& picked = s.items(QStringLiteral("axis"));
  if (!picked.isEmpty()) {
    return {{QStringLiteral("reference"), picked.first().reference()}};
  }
  const QString frame = s.choice(QStringLiteral("frame"));
  return {{QStringLiteral("frame"), frame.isEmpty() ? QStringLiteral("z") : frame}};
}

QStringList objectIds(const CommandState& s) {
  QStringList ids;
  for (const SelectionItem& item : s.items(QStringLiteral("entities"))) {
    ids << item.name;
  }
  return ids;
}

Built buildMove(const sketch::Sketch3dController& c, const CommandState& s) {
  const QStringList objects = objectIds(s);
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("sketch3d.move")},
                      {QStringLiteral("sketch"), c.uid()},
                      {QStringLiteral("entities"), QJsonArray::fromStringList(objects)}};
  if (typeIs("rotate")(s)) {
    const Selection& axis = s.items(QStringLiteral("axis"));
    if (!axis.isEmpty() && axis.first().kind == SelectKind::SketchCurve && axis.first().owner == c.uid() &&
        objects.contains(axis.first().name)) {
      return Built::failure(QObject::tr("The axis is one of the objects to turn: pick another line or edge."),
                            QStringLiteral("axis"));
    }
    command.insert(QStringLiteral("rotate"), QJsonObject{{QStringLiteral("axis"), turnAxis(s)},
                                                         {QStringLiteral("angle"), s.value(QStringLiteral("angle"))}});
  } else if (typeIs("point_to_point")(s)) {
    const Selection& from = s.items(QStringLiteral("from"));
    const Selection& to = s.items(QStringLiteral("to"));
    if (from.isEmpty() || to.isEmpty()) {
      return Built::failure(QObject::tr("Pick the Origin Point and the Target Point."),
                            from.isEmpty() ? QStringLiteral("from") : QStringLiteral("to"));
    }
    command.insert(QStringLiteral("from"), sketch::pickInput3(from.first().name));
    command.insert(QStringLiteral("to"), sketch::pickInput3(to.first().name));
  } else {
    command.insert(QStringLiteral("by"), QJsonArray{s.value(QStringLiteral("dx")), s.value(QStringLiteral("dy")),
                                                    s.value(QStringLiteral("dz"))});
  }
  command.insert(QStringLiteral("copy"), s.checked(QStringLiteral("copy")));
  return Built::of(command);
}

} // namespace

void registerSketch3dMoveCommand(CommandRegistry& registry,
                                 std::function<sketch::Sketch3dController*()> controller) {
  CommandDef def;
  def.id = QString::fromLatin1(kSketch3dMoveCommand);
  def.name = QObject::tr("Move/Copy");
  def.icon = QStringLiteral("move");
  def.kind = CommandDef::Kind::Feature;
  def.mode = CommandDef::Mode::Sketch;
  def.sketchCommand = true;
  // Opened by the SKETCH tab's own Move/Copy in a 3D sketch; not offered
  // anywhere itself (its layout entry is in `unplaced`).
  def.hiddenInUi = true;
  def.enabled = [controller] { return editedSketch(controller) != nullptr; };
  def.disabledReason = [] { return QObject::tr("only while a 3D sketch is edited"); };
  def.keywords = {QStringLiteral("3d sketch")};
  def.tooltip = QObject::tr("Moves, turns or copies 3D sketch geometry; a move keeps its relations");
  const QVector<QPair<QString, QString>> types = {{QStringLiteral("translate"), QStringLiteral("Translate")},
                                                   {QStringLiteral("rotate"), QStringLiteral("Rotate")},
                                                   {QStringLiteral("point_to_point"), QStringLiteral("Point to Point")}};
  const QVector<QPair<QString, QString>> axes = {{QStringLiteral("x"), QStringLiteral("Sketch X Axis")},
                                                  {QStringLiteral("y"), QStringLiteral("Sketch Y Axis")},
                                                  {QStringLiteral("z"), QStringLiteral("Sketch Z Axis")}};
  const auto rotates = typeIs("rotate");
  def.inputs = {
      moveObjects(controller),
      choiceInput(QStringLiteral("type"), QObject::tr("Move Type"), types, QStringLiteral("translate"))
          .withTooltip(QObject::tr("Translate: by distances; Rotate: about an axis; Point to Point: from one point "
                                   "to another")),
      distanceInput(QStringLiteral("dx"), QObject::tr("X Distance"),
                    QObject::tr("How far the objects move along the sketch's x axis")),
      distanceInput(QStringLiteral("dy"), QObject::tr("Y Distance"),
                    QObject::tr("How far the objects move along the sketch's y axis")),
      distanceInput(QStringLiteral("dz"), QObject::tr("Z Distance"),
                    QObject::tr("How far the objects move along the sketch's z axis, out of the sketch plane")),
      selectionInput(QStringLiteral("axis"), QObject::tr("Axis"), cmd::kAxisKinds, 0, 1)
          .withTooltip(QObject::tr("An axis, edge, cylinder or straight sketch line, also of this sketch; none: the "
                                   "Sketch Axis"))
          .withAccepts(cmd::isAxial)
          .withVisible(rotates),
      choiceInput(QStringLiteral("frame"), QObject::tr("Sketch Axis"), axes, QStringLiteral("z"))
          .withTooltip(QObject::tr("The 3D sketch's X, Y or Z axis the objects turn about, with no axis picked"))
          .withVisible([rotates](const CommandState& s) {
            return rotates(s) && s.items(QStringLiteral("axis")).isEmpty();
          }),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("90 deg"))
          .withTooltip(QObject::tr("How far the objects turn; positive: counter-clockwise looking against the axis"))
          .withVisible(rotates),
      snapInput(controller, QStringLiteral("from"), QObject::tr("Origin Point"),
                QObject::tr("Where the objects move from: a point, an end, a middle or a center the pointer snaps to")),
      snapInput(controller, QStringLiteral("to"), QObject::tr("Target Point"),
                QObject::tr("Where the Origin Point moves to: a point, an end, a middle or a center")),
      checkInput(QStringLiteral("copy"), QObject::tr("Create Copy"), false)
          .withTooltip(QObject::tr("Moves a copy and leaves the objects where they are")),
  };
  // The objects of the last definition built, for the preview's log line.
  const auto objects = std::make_shared<QStringList>();
  def.build = [controller, objects](const CommandState& s, const CommandContext&) -> Built {
    const sketch::Sketch3dController* c = editedSketch(controller);
    if (c == nullptr) {
      return Built::failure(QObject::tr("No 3D sketch is being edited."));
    }
    *objects = objectIds(s);
    return buildMove(*c, s);
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    return QStringLiteral("%1 %2 object(s) of the 3D sketch")
        .arg(s.checked(QStringLiteral("copy")) ? QStringLiteral("Copied") : QStringLiteral("Moved"))
        .arg(s.items(QStringLiteral("entities")).size());
  };
  // Where the objects' points are (of a copy, the copies') once a preview is
  // shown, for UI tests: "Preview Move/Copy positions in the 3D sketch: p2
  // (20.000, 4.000, 10.000), p3 (40.000, 8.000, 22.000)". Not when a preview
  // is taken back or failed (an empty answer).
  const QString commandName = def.name;
  def.sketchPreviewShown = [controller, objects, commandName](const QJsonObject& answer) {
    const sketch::Sketch3dController* c = editedSketch(controller);
    if (answer.isEmpty() || c == nullptr) {
      return;
    }
    QStringList shown;
    for (const QJsonValue& id : answer.value(QStringLiteral("made")).toArray()) {
      shown << id.toString();
    }
    qDebug().noquote() << QStringLiteral("Preview %1 positions in the 3D sketch: %2")
                              .arg(commandName, sketch::pointPositions3(c->model(), shown.isEmpty() ? *objects : shown));
  };
  registry.add(def);
}

} // namespace mitcad
