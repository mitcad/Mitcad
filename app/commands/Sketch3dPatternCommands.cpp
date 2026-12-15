// SPDX-License-Identifier: MIT
// Mirror, Rectangular Pattern and Circular Pattern in a 3D sketch
// (mitcad#4707, app/COMMANDS.md "Mirror and patterns in a 3D sketch"): the
// panels the SKETCH tab's Mirror and patterns open while a 3D sketch is
// edited. They take the sketch's points and curves and the transforms of
// the body commands (a Mirror Plane; up to three directions with a
// quantity and a spacing or an extent each; an Axis and a second axis with
// a quantity and a total angle each), picked in the design or chosen of the
// sketch's own frame, and run `sketch3d.mirror`,
// `sketch3d.rectangular_pattern` or `sketch3d.circular_pattern`
// (commands.md "Mirror and patterns in a 3D sketch"). The preview is the
// command applied and taken back (CommandDef::sketchCommand); OK keeps it
// as one undo step.
#include "Commands.hpp"

#include <algorithm>
#include <cmath>
#include <functional>
#include <optional>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QStringList>
#include <QtLogging>

#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../sketch/Sketch3dController.hpp"
#include "../sketch/Sketch3dModel.hpp"
#include "CommandSupport.hpp"
#include "PatternOptions.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kSketch3dPatternChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Sketch YZ Plane"),
    QT_TRANSLATE_NOOP("Choice", "Sketch ZX Plane"),
    QT_TRANSLATE_NOOP("Choice", "Sketch XY Plane"),
    QT_TRANSLATE_NOOP("Choice", "Sketch X Axis"),
    QT_TRANSLATE_NOOP("Choice", "Sketch Y Axis"),
    QT_TRANSLATE_NOOP("Choice", "Sketch Z Axis"),
    QT_TRANSLATE_NOOP("Choice", "Spacing"),
    QT_TRANSLATE_NOOP("Choice", "Extent"),
};

namespace mitcad {
namespace {

using Controller = std::function<sketch::Sketch3dController*()>;

// The 3D sketch being edited, or none.
sketch::Sketch3dController* active(const Controller& controller) {
  sketch::Sketch3dController* c = controller ? controller() : nullptr;
  return c != nullptr && c->isActive() ? c : nullptr;
}

CommandDef spatialCommand(const char* id, const QString& name, const char* icon, const Controller& controller) {
  CommandDef def;
  def.id = QString::fromLatin1(id);
  def.name = name;
  def.icon = QString::fromLatin1(icon);
  def.kind = CommandDef::Kind::Feature;
  def.mode = CommandDef::Mode::Sketch;
  def.sketchCommand = true;
  // Opened by the SKETCH tab's own Mirror and patterns in a 3D sketch; not
  // offered anywhere itself (its layout entry is in `unplaced`).
  def.hiddenInUi = true;
  def.enabled = [controller] { return active(controller) != nullptr; };
  def.disabledReason = [] { return QObject::tr("only while a 3D sketch is edited"); };
  def.keywords = {QStringLiteral("3d sketch")};
  return def;
}

// The 3D sketch's own points and curves: what is copied.
InputDef objectsInput(const Controller& controller) {
  return selectionInput(QStringLiteral("entities"), QObject::tr("Objects"),
                        SelectKind::SketchCurve | SelectKind::SketchPoint, 1, 0)
      .withTooltip(QObject::tr("Points and curves of the 3D sketch; a curve's points go with it"))
      .withAccepts([controller](const SelectionItem& item) {
        const sketch::Sketch3dController* c = active(controller);
        if (c == nullptr || item.owner != c->uid()) {
          return false;
        }
        return item.kind == SelectKind::SketchPoint ? c->model().point(item.name) != nullptr
                                                    : c->model().curve(item.name) != nullptr;
      });
}

// Not a curve of the sketch itself, which its solve moves (the model
// refuses it as a reference too).
bool notOwnCurve(const Controller& controller, const SelectionItem& item) {
  const sketch::Sketch3dController* c = active(controller);
  return item.kind != SelectKind::SketchCurve || c == nullptr || item.owner != c->uid();
}

// A plane, direction or axis picked in the design (`{"reference": …}`,
// the body commands' reference), else the frame axis chosen in `frame`
// (`{"frame": "x"}`; for a mirror the plane square to it).
QJsonObject patternRef(const CommandState& s, const QString& picked, const QString& frame) {
  const Selection& items = s.items(picked);
  if (!items.isEmpty()) {
    return {{QStringLiteral("reference"), items.first().reference()}};
  }
  return {{QStringLiteral("frame"), s.choice(frame)}};
}

std::function<bool(const CommandState&)> nonePicked(const QString& input) {
  return [input](const CommandState& s) { return s.items(input).isEmpty(); };
}

int quantityOf(const CommandState& s, const QString& input) {
  const double value = s.value(input);
  return std::isfinite(value) ? static_cast<int>(std::lround(value)) : 0;
}

QJsonArray entityIds(const CommandState& s) {
  QJsonArray ids;
  for (const SelectionItem& item : s.items(QStringLiteral("entities"))) {
    ids.append(item.name);
  }
  return ids;
}

QJsonObject base(const sketch::Sketch3dController& c, const char* command, const CommandState& s) {
  return {{QStringLiteral("cmd"), QString::fromLatin1(command)},
          {QStringLiteral("sketch"), c.uid()},
          {QStringLiteral("entities"), entityIds(s)}};
}

Built noSketch() { return Built::failure(QObject::tr("No 3D sketch is being edited.")); }

// "Preview Mirror in a 3D sketch made: p9, p10, c5", for the UI tests.
std::function<void(const QJsonObject&)> previewLog(const QString& commandName) {
  return [commandName](const QJsonObject& answer) {
    QStringList made;
    for (const char* key : {"points", "curves"}) {
      for (const QJsonValue& id : answer.value(QString::fromLatin1(key)).toArray()) {
        made << id.toString();
      }
    }
    if (!made.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Preview %1 in a 3D sketch made: %2")
                                .arg(commandName, made.join(QStringLiteral(", ")));
    }
  };
}

const QVector<QPair<QString, QString>>& frameAxes() {
  static const QVector<QPair<QString, QString>> axes = {{QStringLiteral("x"), QStringLiteral("Sketch X Axis")},
                                                         {QStringLiteral("y"), QStringLiteral("Sketch Y Axis")},
                                                         {QStringLiteral("z"), QStringLiteral("Sketch Z Axis")}};
  return axes;
}

// --- Mirror

void addMirror3d(CommandRegistry& registry, const Controller& controller) {
  CommandDef def = spatialCommand(kSketch3dMirrorCommand, QObject::tr("Mirror"), "mirror", controller);
  def.tooltip = QObject::tr("Mirrored copies of 3D sketch geometry across a plane, kept symmetric");
  def.inputs = {
      objectsInput(controller),
      selectionInput(QStringLiteral("plane"), QObject::tr("Mirror Plane"), cmd::kPlaneKinds, 0, 1)
          .withTooltip(QObject::tr("A plane or a planar face; none: the sketch plane chosen below"))
          .withAccepts(cmd::isPlanar),
      choiceInput(QStringLiteral("frame"), QObject::tr("Sketch Plane"),
                  {{QStringLiteral("x"), QStringLiteral("Sketch YZ Plane")},
                   {QStringLiteral("y"), QStringLiteral("Sketch ZX Plane")},
                   {QStringLiteral("z"), QStringLiteral("Sketch XY Plane")}},
                  QStringLiteral("x"))
          .withTooltip(QObject::tr("The plane of the sketch's own frame the copies are mirrored across"))
          .withVisible(nonePicked(QStringLiteral("plane"))),
  };
  def.build = [controller](const CommandState& s, const CommandContext&) -> Built {
    const sketch::Sketch3dController* c = active(controller);
    if (c == nullptr) {
      return noSketch();
    }
    QJsonObject command = base(*c, "sketch3d.mirror", s);
    command.insert(QStringLiteral("plane"), patternRef(s, QStringLiteral("plane"), QStringLiteral("frame")));
    return Built::of(command);
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    return QStringLiteral("Mirrored %1 object(s) of the 3D sketch").arg(s.items(QStringLiteral("entities")).size());
  };
  def.sketchPreviewShown = previewLog(def.name);
  registry.add(def);
}

// --- Rectangular Pattern

QString suffixOf(int n) { return n == 1 ? QString() : QString::number(n); }

void addRectangularPattern3d(CommandRegistry& registry, const Controller& controller) {
  CommandDef def = spatialCommand(kSketch3dRectangularPatternCommand, QObject::tr("Rectangular Pattern"),
                                  "rectangular-pattern", controller);
  def.tooltip = QObject::tr("Copies of 3D sketch geometry along up to three directions");
  def.inputs = {objectsInput(controller)};
  for (int n = 1; n <= 3; ++n) {
    const QString k = QString::number(n);
    const QString along = QStringLiteral("direction") + k;
    const QString quantity = QStringLiteral("quantity") + k;
    const QString type = QStringLiteral("distance_type") + k;
    const QString symmetric = QStringLiteral("symmetric") + k;
    const QString suffix = suffixOf(n);
    // A direction's rows after its Quantity, shown once it makes copies.
    const auto used = [quantity](const CommandState& s) { return quantityOf(s, quantity) > 1; };
    const auto flipShown = [used, symmetric](const CommandState& s) {
      return used(s) && !s.checked(symmetric);
    };
    const auto frameShown = [along](const CommandState& s) { return s.items(along).isEmpty(); };
    def.inputs += {
        selectionInput(along, QObject::tr("Direction %1").arg(n), cmd::kStraightLineKinds, 0, 1)
            .withTooltip(QObject::tr("An axis, a straight edge or another sketch's line; none: the sketch axis "
                                     "chosen below"))
            .withAccepts([controller](const SelectionItem& item) {
              return (item.kind == SelectKind::Axis || cmd::isLine(item)) && notOwnCurve(controller, item);
            }),
        choiceInput(QStringLiteral("frame") + k, QObject::tr("Sketch Axis %1").arg(n), frameAxes(),
                    frameAxes().at(n - 1).first)
            .withVisible(frameShown),
        valueInput(quantity, QObject::tr("Quantity %1").arg(n), ValueKind::Unitless,
                   n == 1 ? QStringLiteral("3") : QStringLiteral("1"))
            .withStepMinimum(1)
            .withTooltip(QObject::tr("The instances along the direction, the original included")),
        choiceInput(type, QObject::tr("Distance Type %1").arg(n),
                    {{QStringLiteral("spacing"), QStringLiteral("Spacing")},
                     {QStringLiteral("extent"), QStringLiteral("Extent")}},
                    QStringLiteral("spacing"))
            .withTooltip(QObject::tr("Spacing: copy to copy; Extent: first copy to last"))
            .withVisible(used),
        valueInput(QStringLiteral("distance") + k, QObject::tr("Spacing %1").arg(n), ValueKind::Length,
                   QStringLiteral("10"))
            .withLabel([type, suffix](const CommandState& s) {
              return cmd::lengthLabel(s.choice(type).isEmpty() ? QStringLiteral("spacing") : s.choice(type), suffix);
            })
            .withVisible(used),
        checkInput(symmetric, QObject::tr("Symmetric %1").arg(n), false)
            .withTooltip(QObject::tr("Copies on both sides of the original (an odd quantity)"))
            .withVisible(used),
        flipInput(QStringLiteral("flip") + k, QObject::tr("Flip %1").arg(n))
            .withTooltip(QObject::tr("Copies the other way along the direction"))
            .withVisible(flipShown),
    };
  }
  def.build = [controller](const CommandState& s, const CommandContext&) -> Built {
    const sketch::Sketch3dController* c = active(controller);
    if (c == nullptr) {
      return noSketch();
    }
    QJsonArray directions;
    for (int n = 1; n <= 3; ++n) {
      const QString k = QString::number(n);
      const int count = quantityOf(s, QStringLiteral("quantity") + k);
      if (count < 1) {
        return Built::failure(QObject::tr("The quantity must be at least 1."), QStringLiteral("quantity") + k);
      }
      if (count == 1) {
        continue; // no copies along it
      }
      const bool symmetric = s.checked(QStringLiteral("symmetric") + k);
      if (symmetric && count % 2 == 0) {
        return Built::failure(QObject::tr("A symmetric direction needs an odd quantity."),
                              QStringLiteral("quantity") + k);
      }
      const QString distance = s.expression(QStringLiteral("distance") + k);
      QJsonObject direction{
          {QStringLiteral("along"), patternRef(s, QStringLiteral("direction") + k, QStringLiteral("frame") + k)},
          {QStringLiteral("count"), count},
          {QStringLiteral("distance"),
           !symmetric && s.checked(QStringLiteral("flip") + k) ? cmd::negated(distance) : distance}};
      if (s.choice(QStringLiteral("distance_type") + k) == QStringLiteral("extent")) {
        direction.insert(QStringLiteral("extent"), true);
      }
      if (symmetric) {
        direction.insert(QStringLiteral("symmetric"), true);
      }
      directions.append(direction);
    }
    if (directions.isEmpty()) {
      return Built::failure(QObject::tr("The quantity must be at least 2."), QStringLiteral("quantity1"));
    }
    QJsonObject command = base(*c, "sketch3d.rectangular_pattern", s);
    command.insert(QStringLiteral("directions"), directions);
    return Built::of(command);
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    long instances = 1;
    for (const char* n : {"1", "2", "3"}) {
      instances *= std::max(1, quantityOf(s, QStringLiteral("quantity") + QString::fromLatin1(n)));
    }
    return QStringLiteral("Rectangular pattern of %1 object(s) of the 3D sketch, %2 in all")
        .arg(s.items(QStringLiteral("entities")).size())
        .arg(instances);
  };
  def.sketchPreviewShown = previewLog(def.name);
  registry.add(def);
}

// --- Circular Pattern

void addCircularPattern3d(CommandRegistry& registry, const Controller& controller) {
  CommandDef def = spatialCommand(kSketch3dCircularPatternCommand, QObject::tr("Circular Pattern"),
                                  "circular-pattern", controller);
  def.tooltip = QObject::tr("Copies of 3D sketch geometry around an axis, and again around a second one");
  const auto axisAccepts = [controller](const SelectionItem& item) {
    return cmd::isAxial(item) && notOwnCurve(controller, item);
  };
  const auto second = [](const CommandState& s) { return quantityOf(s, QStringLiteral("quantity2")) > 1; };
  def.inputs = {
      objectsInput(controller),
      selectionInput(QStringLiteral("axis"), QObject::tr("Axis"), cmd::kAxisKinds, 0, 1)
          .withTooltip(QObject::tr("An axis, an edge, another sketch's line or a cylinder; none: the sketch axis "
                                   "below"))
          .withAccepts(axisAccepts),
      choiceInput(QStringLiteral("frame"), QObject::tr("Sketch Axis"), frameAxes(), QStringLiteral("z"))
          .withVisible(nonePicked(QStringLiteral("axis"))),
      valueInput(QStringLiteral("quantity"), QObject::tr("Quantity"), ValueKind::Unitless, QStringLiteral("4"))
          .withStepMinimum(1),
      valueInput(QStringLiteral("angle"), QObject::tr("Total Angle"), ValueKind::Angle, QStringLiteral("360 deg")),
      checkInput(QStringLiteral("symmetric"), QObject::tr("Symmetric"), false)
          .withTooltip(QObject::tr("Copies on both sides of the original, the angle centered on it")),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
          .withTooltip(QObject::tr("Copies turned the other way round"))
          .withVisible([](const CommandState& s) { return !s.checked(QStringLiteral("symmetric")); }),
      selectionInput(QStringLiteral("axis2"), QObject::tr("Axis 2"), cmd::kAxisKinds, 0, 1)
          .withTooltip(QObject::tr("A second axis the copies turn about again; none: the sketch axis chosen "
                                   "below"))
          .withAccepts(axisAccepts)
          .withVisible(second),
      choiceInput(QStringLiteral("frame2"), QObject::tr("Sketch Axis 2"), frameAxes(), QStringLiteral("x"))
          .withVisible([second](const CommandState& s) {
            return second(s) && s.items(QStringLiteral("axis2")).isEmpty();
          }),
      valueInput(QStringLiteral("quantity2"), QObject::tr("Quantity 2"), ValueKind::Unitless, QStringLiteral("1"))
          .withStepMinimum(1)
          .withTooltip(QObject::tr("The instances about the second axis, the first ones included; 1: none")),
      valueInput(QStringLiteral("angle2"), QObject::tr("Total Angle 2"), ValueKind::Angle, QStringLiteral("360 deg"))
          .withVisible(second),
      checkInput(QStringLiteral("symmetric2"), QObject::tr("Symmetric 2"), false)
          .withTooltip(QObject::tr("Copies on both sides about the second axis, the angle centered"))
          .withVisible(second),
  };
  def.build = [controller](const CommandState& s, const CommandContext&) -> Built {
    const sketch::Sketch3dController* c = active(controller);
    if (c == nullptr) {
      return noSketch();
    }
    const int count = quantityOf(s, QStringLiteral("quantity"));
    const int count2 = quantityOf(s, QStringLiteral("quantity2"));
    if (count < 1 || count2 < 1 || (count < 2 && count2 < 2)) {
      return Built::failure(QObject::tr("The quantity must be at least 2."), QStringLiteral("quantity"));
    }
    const bool symmetric = s.checked(QStringLiteral("symmetric"));
    const bool symmetric2 = s.checked(QStringLiteral("symmetric2"));
    if ((symmetric && count % 2 == 0) || (count2 > 1 && symmetric2 && count2 % 2 == 0)) {
      return Built::failure(QObject::tr("A symmetric direction needs an odd quantity."),
                            symmetric && count % 2 == 0 ? QStringLiteral("quantity") : QStringLiteral("quantity2"));
    }
    const QString angle = s.expression(QStringLiteral("angle"));
    QJsonObject first{{QStringLiteral("axis"), patternRef(s, QStringLiteral("axis"), QStringLiteral("frame"))},
                      {QStringLiteral("count"), count},
                      {QStringLiteral("angle"),
                       !symmetric && s.checked(QStringLiteral("flip")) ? cmd::negated(angle) : angle}};
    if (symmetric) {
      first.insert(QStringLiteral("symmetric"), true);
    }
    QJsonArray axes{first};
    if (count2 > 1) {
      QJsonObject again{{QStringLiteral("axis"), patternRef(s, QStringLiteral("axis2"), QStringLiteral("frame2"))},
                        {QStringLiteral("count"), count2},
                        {QStringLiteral("angle"), s.expression(QStringLiteral("angle2"))}};
      if (symmetric2) {
        again.insert(QStringLiteral("symmetric"), true);
      }
      axes.append(again);
    }
    QJsonObject command = base(*c, "sketch3d.circular_pattern", s);
    command.insert(QStringLiteral("axes"), axes);
    return Built::of(command);
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    return QStringLiteral("Circular pattern of %1 object(s) of the 3D sketch, %2 in all")
        .arg(s.items(QStringLiteral("entities")).size())
        .arg(std::max(1, quantityOf(s, QStringLiteral("quantity"))) *
             std::max(1, quantityOf(s, QStringLiteral("quantity2"))));
  };
  def.sketchPreviewShown = previewLog(def.name);
  registry.add(def);
}

} // namespace

void registerSketch3dPatternCommands(CommandRegistry& registry,
                                     std::function<sketch::Sketch3dController*()> controller) {
  addMirror3d(registry, controller);
  addRectangularPattern3d(registry, controller);
  addCircularPattern3d(registry, controller);
}

} // namespace mitcad
