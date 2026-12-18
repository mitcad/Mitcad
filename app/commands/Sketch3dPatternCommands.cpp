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
// (reference/sketch-3d.md "Mirror and patterns in a 3D sketch"). The preview is the
// command applied and taken back (CommandDef::sketchCommand); OK keeps it
// as one undo step.
//
// Edit Pattern (mitcad#5038, app/COMMANDS.md "Edit Pattern in a 3D
// sketch"): the same panel's rows, opened on one of a pattern's originals
// or copies with the pattern's stored plane, directions or axes, counts and
// values, and `sketch3d.edit_pattern` the same way.
#include "Commands.hpp"

#include <algorithm>
#include <cmath>
#include <functional>
#include <optional>
#include <utility>

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QStringList>
#include <QVector>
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

// The pattern types of the model's query (reference/sketch-3d.md).
const QString kMirrorType = QStringLiteral("mirror");
const QString kRectangularType = QStringLiteral("rectangular");
const QString kCircularType = QStringLiteral("circular");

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

// The references an edited pattern keeps that no row can show (a fixed
// plane or axis Reorient Design made, mitcad#5038), by the row's id: sent
// again while the row stays empty.
QJsonObject keptRefs(const CommandState& s) {
  return s.object(QStringLiteral("stored")).value(QStringLiteral("refs")).toObject();
}

// A plane, direction or axis picked in the design (`{"reference": …}`,
// the body commands' reference), else one an edited pattern keeps, else
// the frame axis chosen in `frame` (`{"frame": "x"}`; for a mirror the
// plane square to it).
QJsonObject patternRef(const CommandState& s, const QString& picked, const QString& frame) {
  const Selection& items = s.items(picked);
  if (!items.isEmpty()) {
    return {{QStringLiteral("reference"), items.first().reference()}};
  }
  const QJsonObject kept = keptRefs(s);
  if (kept.contains(picked)) {
    return {{QStringLiteral("reference"), kept.value(picked)}};
  }
  return {{QStringLiteral("frame"), s.choice(frame)}};
}

// The frame choice under a row: shown while the row has none picked and
// keeps none.
std::function<bool(const CommandState&)> nonePicked(const QString& input) {
  return [input](const CommandState& s) { return s.items(input).isEmpty() && !keptRefs(s).contains(input); };
}

// An edited pattern's row that keeps its stored reference says so.
InputDef keepsStored(InputDef input, bool edit) {
  if (!edit) {
    return input;
  }
  const QString id = input.id;
  input.emptyShows = [id](const CommandState& s) {
    return std::make_pair(keptRefs(s).contains(id) ? QObject::tr("As Stored") : QString(), QColor());
  };
  return input;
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

// --- Edit Pattern (mitcad#5038): the pattern edited and its stored inputs

// The Mirror or pattern of `type` that a picked point or curve of the
// edited 3D sketch is an original or a copy of; null for none.
const sketch::Sketch3dPattern* patternOfItem(const sketch::Sketch3dController& c, const SelectionItem& item,
                                             const QString& type) {
  if (item.owner != c.uid()) {
    return nullptr;
  }
  const sketch::Sketch3dPattern* p = c.model().patternOf(item.name);
  return p != nullptr && p->type == type ? p : nullptr;
}

// The pattern an edit panel works on: the picked point's or curve's, else
// the one it opened with.
const sketch::Sketch3dPattern* editedPattern(const sketch::Sketch3dController& c, const CommandState& s,
                                             const QString& type) {
  const Selection& picked = s.items(QStringLiteral("entity"));
  if (!picked.isEmpty()) {
    if (const sketch::Sketch3dPattern* p = patternOfItem(c, picked.first(), type)) {
      return p;
    }
  }
  const QString opened = s.object(QStringLiteral("stored")).value(QStringLiteral("pattern")).toString();
  for (const sketch::Sketch3dPattern& p : c.model().patterns) {
    if (p.id == opened && p.type == type) {
      return &p;
    }
  }
  return nullptr;
}

// The panel's first row: one point or curve of the pattern.
InputDef patternInput(const Controller& controller, const QString& type) {
  return selectionInput(QStringLiteral("entity"), QObject::tr("Pattern"),
                        SelectKind::SketchCurve | SelectKind::SketchPoint, 1, 1)
      .withTooltip(QObject::tr("A point or curve of the pattern: one of its originals or copies"))
      .withAccepts([controller, type](const SelectionItem& item) {
        const sketch::Sketch3dController* c = active(controller);
        return c != nullptr && patternOfItem(*c, item, type) != nullptr;
      });
}

// A stored value's expression for its row: the expression when it names a
// unit or a parameter, else the value in millimetres or degrees (a bare
// number would be read in the design's unit or in degrees).
QString storedValue(const sketch::Sketch3dPattern& p, int index, bool angle) {
  const QString expression = p.json.value(QStringLiteral("expressions")).toArray().at(index).toString();
  if (std::any_of(expression.begin(), expression.end(), [](QChar ch) { return ch.isLetter(); })) {
    return expression;
  }
  const double value = p.json.value(QStringLiteral("values")).toArray().at(index).toDouble();
  constexpr double kDegrees = 57.29577951308232; // per radian
  return angle ? QStringLiteral("%1 deg").arg(value * kDegrees, 0, 'g', 12)
               : QStringLiteral("%1 mm").arg(value, 0, 'g', 12);
}

// A stored plane, direction or axis into its row and its frame choice: a
// frame axis as the choice, a reference as the item it names, or kept As
// Stored (`kept`) when no item shows it.
void loadRef(CommandState& s, const CommandContext& context, const QJsonValue& stored, const QString& row,
             const QString& frame, QJsonObject& kept) {
  const QJsonObject r = stored.toObject();
  s.setItems(row, {});
  if (r.contains(QStringLiteral("frame"))) {
    s.setChoice(frame, r.value(QStringLiteral("frame")).toString());
    return;
  }
  const QJsonValue reference = r.value(QStringLiteral("reference"));
  const SelectionItem item = isFixedPlaneRef(reference) ? fixedPlaneItem(reference.toObject())
                                                        : cmd::itemOf(reference, context);
  if (item.isValid()) {
    s.setItems(row, {item});
  } else {
    kept.insert(row, reference);
  }
}

// The pattern opened on: its id and the references kept As Stored.
const sketch::Sketch3dPattern* openedPattern(const Controller& controller, const CommandState& s,
                                             const QString& type) {
  const sketch::Sketch3dController* c = active(controller);
  const Selection& picked = s.items(QStringLiteral("entity"));
  return c == nullptr || picked.isEmpty() ? nullptr : patternOfItem(*c, picked.first(), type);
}

void setStored(CommandState& s, const sketch::Sketch3dPattern& p, const QJsonObject& kept) {
  s.setObject(QStringLiteral("stored"), {{QStringLiteral("pattern"), p.id}, {QStringLiteral("refs"), kept}});
}

// The command of an edit: the pattern edited by id.
std::optional<QJsonObject> editBase(const Controller& controller, const CommandState& s, const QString& type,
                                    Built& refused) {
  const sketch::Sketch3dController* c = active(controller);
  if (c == nullptr) {
    refused = noSketch();
    return std::nullopt;
  }
  const sketch::Sketch3dPattern* p = editedPattern(*c, s, type);
  if (p == nullptr) {
    refused = Built::failure(QObject::tr("Pick a point or curve of the pattern."), QStringLiteral("entity"));
    return std::nullopt;
  }
  return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("sketch3d.edit_pattern")},
                     {QStringLiteral("sketch"), c->uid()},
                     {QStringLiteral("pattern"), p->id}};
}

CommandDef editCommand(const char* id, const QString& type, const Controller& controller) {
  CommandDef def = spatialCommand(id, QObject::tr("Edit Pattern"), "circular-pattern", controller);
  def.keywords = {QStringLiteral("3d sketch"), QStringLiteral("pattern quantity")};
  def.describe = [controller, type](const CommandState& s, const CommandContext&) {
    const sketch::Sketch3dController* c = active(controller);
    const sketch::Sketch3dPattern* p = c != nullptr ? editedPattern(*c, s, type) : nullptr;
    return QStringLiteral("Edited 3D sketch pattern %1").arg(p != nullptr ? p->id : QString());
  };
  def.sketchPreviewShown = previewLog(def.name);
  return def;
}

// --- Mirror

QVector<InputDef> mirrorRows(bool edit) {
  return {
      keepsStored(selectionInput(QStringLiteral("plane"), QObject::tr("Mirror Plane"), cmd::kPlaneKinds, 0, 1)
                      .withTooltip(QObject::tr("A plane or a planar face; none: the sketch plane chosen below"))
                      .withAccepts(cmd::isPlanar),
                  edit),
      choiceInput(QStringLiteral("frame"), QObject::tr("Sketch Plane"),
                  {{QStringLiteral("x"), QStringLiteral("Sketch YZ Plane")},
                   {QStringLiteral("y"), QStringLiteral("Sketch ZX Plane")},
                   {QStringLiteral("z"), QStringLiteral("Sketch XY Plane")}},
                  QStringLiteral("x"))
          .withTooltip(QObject::tr("The plane of the sketch's own frame the copies are mirrored across"))
          .withVisible(nonePicked(QStringLiteral("plane"))),
  };
}

void addMirror3d(CommandRegistry& registry, const Controller& controller) {
  CommandDef def = spatialCommand(kSketch3dMirrorCommand, QObject::tr("Mirror"), "mirror", controller);
  def.tooltip = QObject::tr("Mirrored copies of 3D sketch geometry across a plane, kept symmetric");
  def.inputs = {objectsInput(controller)};
  def.inputs += mirrorRows(false);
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

void addEditMirror3d(CommandRegistry& registry, const Controller& controller) {
  CommandDef def = editCommand(kSketch3dEditMirrorCommand, kMirrorType, controller);
  def.tooltip = QObject::tr("The plane of a 3D sketch's mirror, picked by one of its curves");
  def.inputs = {patternInput(controller, kMirrorType)};
  def.inputs += mirrorRows(true);
  def.init = [controller](CommandState& s, const CommandContext& context) {
    const sketch::Sketch3dPattern* p = openedPattern(controller, s, kMirrorType);
    if (p == nullptr) {
      return;
    }
    QJsonObject kept;
    loadRef(s, context, p->json.value(QStringLiteral("plane")), QStringLiteral("plane"), QStringLiteral("frame"),
            kept);
    setStored(s, *p, kept);
  };
  def.build = [controller](const CommandState& s, const CommandContext&) -> Built {
    Built refused;
    std::optional<QJsonObject> command = editBase(controller, s, kMirrorType, refused);
    if (!command) {
      return refused;
    }
    command->insert(QStringLiteral("plane"), patternRef(s, QStringLiteral("plane"), QStringLiteral("frame")));
    return Built::of(*command);
  };
  registry.add(def);
}

// --- Rectangular Pattern

QString suffixOf(int n) { return n == 1 ? QString() : QString::number(n); }

QVector<InputDef> rectangularRows(const Controller& controller, bool edit) {
  QVector<InputDef> rows;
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
    rows += {
        keepsStored(selectionInput(along, QObject::tr("Direction %1").arg(n), cmd::kStraightLineKinds, 0, 1)
                        .withTooltip(QObject::tr("An axis, a straight edge or another sketch's line; none: the "
                                                 "sketch axis chosen below"))
                        .withAccepts([controller](const SelectionItem& item) {
                          return (item.kind == SelectKind::Axis || cmd::isLine(item)) &&
                                 notOwnCurve(controller, item);
                        }),
                    edit),
        choiceInput(QStringLiteral("frame") + k, QObject::tr("Sketch Axis %1").arg(n), frameAxes(),
                    frameAxes().at(n - 1).first)
            .withTooltip(QObject::tr("The 3D sketch's X, Y or Z axis the copies go along, with no direction picked"))
            .withVisible(nonePicked(along)),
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
            .withTooltip(QObject::tr("Spacing: from one copy to the next. Extent: from the first copy to the last"))
            .withVisible(used),
        checkInput(symmetric, QObject::tr("Symmetric %1").arg(n), false)
            .withTooltip(QObject::tr("Copies on both sides of the original (an odd quantity)"))
            .withVisible(used),
        flipInput(QStringLiteral("flip") + k, QObject::tr("Flip %1").arg(n))
            .withTooltip(QObject::tr("Copies the other way along the direction"))
            .withVisible(flipShown),
    };
  }
  return rows;
}

// The directions whose quantity makes copies, as `sketch3d.rectangular_pattern`
// and `sketch3d.edit_pattern` take them; empty with `refused` set when the
// quantities are wrong.
QJsonArray rectangularDirections(const CommandState& s, Built& refused) {
  QJsonArray directions;
  for (int n = 1; n <= 3; ++n) {
    const QString k = QString::number(n);
    const int count = quantityOf(s, QStringLiteral("quantity") + k);
    if (count < 1) {
      refused = Built::failure(QObject::tr("The quantity must be at least 1."), QStringLiteral("quantity") + k);
      return {};
    }
    if (count == 1) {
      continue; // no copies along it
    }
    const bool symmetric = s.checked(QStringLiteral("symmetric") + k);
    if (symmetric && count % 2 == 0) {
      refused = Built::failure(QObject::tr("A symmetric direction needs an odd quantity."),
                               QStringLiteral("quantity") + k);
      return {};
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
    refused = Built::failure(QObject::tr("The quantity must be at least 2."), QStringLiteral("quantity1"));
  }
  return directions;
}

long rectangularInstances(const CommandState& s) {
  long instances = 1;
  for (const char* n : {"1", "2", "3"}) {
    instances *= std::max(1, quantityOf(s, QStringLiteral("quantity") + QString::fromLatin1(n)));
  }
  return instances;
}

void addRectangularPattern3d(CommandRegistry& registry, const Controller& controller) {
  CommandDef def = spatialCommand(kSketch3dRectangularPatternCommand, QObject::tr("Rectangular Pattern"),
                                  "rectangular-pattern", controller);
  def.tooltip = QObject::tr("Copies of 3D sketch geometry along up to three directions");
  def.inputs = {objectsInput(controller)};
  def.inputs += rectangularRows(controller, false);
  def.build = [controller](const CommandState& s, const CommandContext&) -> Built {
    const sketch::Sketch3dController* c = active(controller);
    if (c == nullptr) {
      return noSketch();
    }
    Built refused;
    const QJsonArray directions = rectangularDirections(s, refused);
    if (directions.isEmpty()) {
      return refused;
    }
    QJsonObject command = base(*c, "sketch3d.rectangular_pattern", s);
    command.insert(QStringLiteral("directions"), directions);
    return Built::of(command);
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    return QStringLiteral("Rectangular pattern of %1 object(s) of the 3D sketch, %2 in all")
        .arg(s.items(QStringLiteral("entities")).size())
        .arg(rectangularInstances(s));
  };
  def.sketchPreviewShown = previewLog(def.name);
  registry.add(def);
}

void addEditRectangularPattern3d(CommandRegistry& registry, const Controller& controller) {
  CommandDef def = editCommand(kSketch3dEditRectangularPatternCommand, kRectangularType, controller);
  def.tooltip = QObject::tr("The directions, quantities and spacings of a 3D sketch's rectangular pattern");
  def.inputs = {patternInput(controller, kRectangularType)};
  def.inputs += rectangularRows(controller, true);
  def.init = [controller](CommandState& s, const CommandContext& context) {
    const sketch::Sketch3dPattern* p = openedPattern(controller, s, kRectangularType);
    if (p == nullptr) {
      return;
    }
    QJsonObject kept;
    const QJsonArray directions = p->json.value(QStringLiteral("directions")).toArray();
    for (int n = 1; n <= 3; ++n) {
      const QString k = QString::number(n);
      s.setChecked(QStringLiteral("flip") + k, false); // the stored signed value shown
      if (n > directions.size()) {
        s.setItems(QStringLiteral("direction") + k, {});
        s.setText(QStringLiteral("quantity") + k, QStringLiteral("1"));
        continue;
      }
      const QJsonObject d = directions.at(n - 1).toObject();
      loadRef(s, context, d.value(QStringLiteral("along")), QStringLiteral("direction") + k,
              QStringLiteral("frame") + k, kept);
      s.setText(QStringLiteral("quantity") + k, QString::number(d.value(QStringLiteral("count")).toInt()));
      s.setChoice(QStringLiteral("distance_type") + k, d.value(QStringLiteral("extent")).toBool()
                                                           ? QStringLiteral("extent")
                                                           : QStringLiteral("spacing"));
      s.setText(QStringLiteral("distance") + k, storedValue(*p, n - 1, false));
      s.setChecked(QStringLiteral("symmetric") + k, d.value(QStringLiteral("symmetric")).toBool());
    }
    setStored(s, *p, kept);
  };
  def.build = [controller](const CommandState& s, const CommandContext&) -> Built {
    Built refused;
    std::optional<QJsonObject> command = editBase(controller, s, kRectangularType, refused);
    if (!command) {
      return refused;
    }
    const QJsonArray directions = rectangularDirections(s, refused);
    if (directions.isEmpty()) {
      return refused;
    }
    command->insert(QStringLiteral("directions"), directions);
    return Built::of(*command);
  };
  registry.add(def);
}

// --- Circular Pattern

QVector<InputDef> circularRows(const Controller& controller, bool edit) {
  const auto axisAccepts = [controller](const SelectionItem& item) {
    return cmd::isAxial(item) && notOwnCurve(controller, item);
  };
  const auto second = [](const CommandState& s) { return quantityOf(s, QStringLiteral("quantity2")) > 1; };
  return {
      keepsStored(selectionInput(QStringLiteral("axis"), QObject::tr("Axis"), cmd::kAxisKinds, 0, 1)
                      .withTooltip(QObject::tr("An axis, an edge, another sketch's line or a cylinder; none: the "
                                               "sketch axis below"))
                      .withAccepts(axisAccepts),
                  edit),
      choiceInput(QStringLiteral("frame"), QObject::tr("Sketch Axis"), frameAxes(), QStringLiteral("z"))
          .withTooltip(QObject::tr("The 3D sketch's X, Y or Z axis the copies turn about, with no axis picked"))
          .withVisible(nonePicked(QStringLiteral("axis"))),
      valueInput(QStringLiteral("quantity"), QObject::tr("Quantity"), ValueKind::Unitless, QStringLiteral("4"))
          .withStepMinimum(1)
          .withTooltip(QObject::tr("The instances about the axis, the original included")),
      valueInput(QStringLiteral("angle"), QObject::tr("Total Angle"), ValueKind::Angle, QStringLiteral("360 deg"))
          .withTooltip(QObject::tr("The angle the copies spread over about the axis; 360°: a full turn")),
      checkInput(QStringLiteral("symmetric"), QObject::tr("Symmetric"), false)
          .withTooltip(QObject::tr("Copies on both sides of the original, the angle centered on it")),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
          .withTooltip(QObject::tr("Copies turned the other way round"))
          .withVisible([](const CommandState& s) { return !s.checked(QStringLiteral("symmetric")); }),
      keepsStored(selectionInput(QStringLiteral("axis2"), QObject::tr("Axis 2"), cmd::kAxisKinds, 0, 1)
                      .withTooltip(QObject::tr("A second axis the copies turn about again; none: the sketch axis "
                                               "chosen below"))
                      .withAccepts(axisAccepts)
                      .withVisible(second),
                  edit),
      choiceInput(QStringLiteral("frame2"), QObject::tr("Sketch Axis 2"), frameAxes(), QStringLiteral("x"))
          .withTooltip(QObject::tr("The 3D sketch's axis the copies turn about again, with no second axis picked"))
          .withVisible([second](const CommandState& s) {
            return second(s) && nonePicked(QStringLiteral("axis2"))(s);
          }),
      valueInput(QStringLiteral("quantity2"), QObject::tr("Quantity 2"), ValueKind::Unitless, QStringLiteral("1"))
          .withStepMinimum(1)
          .withTooltip(QObject::tr("The instances about the second axis, the first ones included; 1: none")),
      valueInput(QStringLiteral("angle2"), QObject::tr("Total Angle 2"), ValueKind::Angle, QStringLiteral("360 deg"))
          .withTooltip(QObject::tr("The angle the copies spread over about the second axis; 360°: a full turn"))
          .withVisible(second),
      checkInput(QStringLiteral("symmetric2"), QObject::tr("Symmetric 2"), false)
          .withTooltip(QObject::tr("Copies on both sides about the second axis, the angle centered"))
          .withVisible(second),
  };
}

// The axes as `sketch3d.circular_pattern` and `sketch3d.edit_pattern` take
// them; empty with `refused` set when the quantities are wrong.
QJsonArray circularAxes(const CommandState& s, Built& refused) {
  const int count = quantityOf(s, QStringLiteral("quantity"));
  const int count2 = quantityOf(s, QStringLiteral("quantity2"));
  if (count < 1 || count2 < 1 || (count < 2 && count2 < 2)) {
    refused = Built::failure(QObject::tr("The quantity must be at least 2."), QStringLiteral("quantity"));
    return {};
  }
  const bool symmetric = s.checked(QStringLiteral("symmetric"));
  const bool symmetric2 = s.checked(QStringLiteral("symmetric2"));
  if ((symmetric && count % 2 == 0) || (count2 > 1 && symmetric2 && count2 % 2 == 0)) {
    refused = Built::failure(QObject::tr("A symmetric direction needs an odd quantity."),
                             symmetric && count % 2 == 0 ? QStringLiteral("quantity") : QStringLiteral("quantity2"));
    return {};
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
  return axes;
}

void addCircularPattern3d(CommandRegistry& registry, const Controller& controller) {
  CommandDef def = spatialCommand(kSketch3dCircularPatternCommand, QObject::tr("Circular Pattern"),
                                  "circular-pattern", controller);
  def.tooltip = QObject::tr("Copies of 3D sketch geometry around an axis, and again around a second one");
  def.inputs = {objectsInput(controller)};
  def.inputs += circularRows(controller, false);
  def.build = [controller](const CommandState& s, const CommandContext&) -> Built {
    const sketch::Sketch3dController* c = active(controller);
    if (c == nullptr) {
      return noSketch();
    }
    Built refused;
    const QJsonArray axes = circularAxes(s, refused);
    if (axes.isEmpty()) {
      return refused;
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

void addEditCircularPattern3d(CommandRegistry& registry, const Controller& controller) {
  CommandDef def = editCommand(kSketch3dEditCircularPatternCommand, kCircularType, controller);
  def.tooltip = QObject::tr("The axes, quantities and angles of a 3D sketch's circular pattern");
  def.inputs = {patternInput(controller, kCircularType)};
  def.inputs += circularRows(controller, true);
  def.init = [controller](CommandState& s, const CommandContext& context) {
    const sketch::Sketch3dPattern* p = openedPattern(controller, s, kCircularType);
    if (p == nullptr) {
      return;
    }
    QJsonObject kept;
    const QJsonArray axes = p->json.value(QStringLiteral("axes")).toArray();
    const QJsonObject first = axes.at(0).toObject();
    loadRef(s, context, first.value(QStringLiteral("axis")), QStringLiteral("axis"), QStringLiteral("frame"), kept);
    s.setText(QStringLiteral("quantity"), QString::number(first.value(QStringLiteral("count")).toInt()));
    s.setText(QStringLiteral("angle"), storedValue(*p, 0, true));
    s.setChecked(QStringLiteral("symmetric"), first.value(QStringLiteral("symmetric")).toBool());
    s.setChecked(QStringLiteral("flip"), false); // the stored signed angle shown
    if (axes.size() > 1) {
      const QJsonObject again = axes.at(1).toObject();
      loadRef(s, context, again.value(QStringLiteral("axis")), QStringLiteral("axis2"), QStringLiteral("frame2"),
              kept);
      s.setText(QStringLiteral("quantity2"), QString::number(again.value(QStringLiteral("count")).toInt()));
      s.setText(QStringLiteral("angle2"), storedValue(*p, 1, true));
      s.setChecked(QStringLiteral("symmetric2"), again.value(QStringLiteral("symmetric")).toBool());
    } else {
      s.setItems(QStringLiteral("axis2"), {});
      s.setText(QStringLiteral("quantity2"), QStringLiteral("1"));
    }
    setStored(s, *p, kept);
  };
  def.build = [controller](const CommandState& s, const CommandContext&) -> Built {
    Built refused;
    std::optional<QJsonObject> command = editBase(controller, s, kCircularType, refused);
    if (!command) {
      return refused;
    }
    const QJsonArray axes = circularAxes(s, refused);
    if (axes.isEmpty()) {
      return refused;
    }
    command->insert(QStringLiteral("axes"), axes);
    return Built::of(*command);
  };
  registry.add(def);
}

} // namespace

const char* sketch3dEditPatternCommand(const QString& type) {
  if (type == kMirrorType) {
    return kSketch3dEditMirrorCommand;
  }
  if (type == kRectangularType) {
    return kSketch3dEditRectangularPatternCommand;
  }
  if (type == kCircularType) {
    return kSketch3dEditCircularPatternCommand;
  }
  return nullptr;
}

void registerSketch3dPatternCommands(CommandRegistry& registry,
                                     std::function<sketch::Sketch3dController*()> controller) {
  addMirror3d(registry, controller);
  addRectangularPattern3d(registry, controller);
  addCircularPattern3d(registry, controller);
  // Edit Pattern of each (mitcad#5038).
  addEditMirror3d(registry, controller);
  addEditRectangularPattern3d(registry, controller);
  addEditCircularPattern3d(registry, controller);
}

} // namespace mitcad
