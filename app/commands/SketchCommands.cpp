// SPDX-License-Identifier: MIT
// Commands of the SKETCH tab (U2): the drawing tools, the sketch dimension,
// the constraints, and the modify commands. Drawing and picking tools are
// `Tool` commands run by sketch mode (app/sketch); Offset, Mirror, the
// patterns, Project, Fillet, Chamfer and Move/Copy are panels of the
// command framework whose definition is a `sketch.*` command
// (CommandDef::sketchCommand).
#include "Commands.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <functional>
#include <limits>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QKeySequence>
#include <QSet>
#include <gp_Pnt.hxx>

#include "../browser/DocumentHost.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandKeyTexts.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/MeasureCurves.hpp"
#include "../framework/ParameterSuggest.hpp"
#include "../framework/PreferenceLinks.hpp"
#include "../mcp/LogNames.hpp"
#include "../sketch/FontFiles.hpp"
#include "../sketch/ProjectionIcons.hpp"
#include "../sketch/SketchChains.hpp"
#include "../sketch/SketchController.hpp"
#include "../sketch/SketchModel.hpp"
#include "../sketch/SketchPreferences.hpp"
#include "../sketch/SketchTool.hpp"
#include "../sketch/TextCommands.hpp"
#include "CommandSupport.hpp"
#include "FontInput.hpp"
#include "PatternOptions.hpp"
#include "SketchConstraintKeys.hpp"
#include "SketchNormal.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kSketchCommandsChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Sharp"),
    QT_TRANSLATE_NOOP("Choice", "Round"),
    QT_TRANSLATE_NOOP("Choice", "Equal Distance"),
    QT_TRANSLATE_NOOP("Choice", "Distance and Distance"),
    QT_TRANSLATE_NOOP("Choice", "Distance and Angle"),
    QT_TRANSLATE_NOOP("Choice", "Tangent"),
    QT_TRANSLATE_NOOP("Choice", "Curvature"),
    QT_TRANSLATE_NOOP("Choice", "Translate"),
    QT_TRANSLATE_NOOP("Choice", "Rotate"),
    QT_TRANSLATE_NOOP("Choice", "Point to Point"),
    QT_TRANSLATE_NOOP("Choice", "Scale with Geometry"),
    QT_TRANSLATE_NOOP("Choice", "Keep Values"),
    QT_TRANSLATE_NOOP("Choice", "Explicit: y(x)"),
    QT_TRANSLATE_NOOP("Choice", "Parametric: x(t), y(t)"),
    QT_TRANSLATE_NOOP("Choice", "Polar: r(t)"),
    QT_TRANSLATE_NOOP("Choice", "Plain number"),
    QT_TRANSLATE_NOOP("Choice", "Length"),
    QT_TRANSLATE_NOOP("Choice", "Angle"),
    QT_TRANSLATE_NOOP("Choice", "Left"),
    QT_TRANSLATE_NOOP("Choice", "Center"),
    QT_TRANSLATE_NOOP("Choice", "Right"),
    QT_TRANSLATE_NOOP("Choice", "Baseline"),
    QT_TRANSLATE_NOOP("Choice", "Top"),
    QT_TRANSLATE_NOOP("Choice", "Middle"),
    QT_TRANSLATE_NOOP("Choice", "Bottom"),
    // Rectangular Pattern's Distance Type (mitcad#3957).
    QT_TRANSLATE_NOOP("Choice", "Fit to Extent"),
    // Convert to Curve's end conditions (mitcad#4133; Tangent above).
    QT_TRANSLATE_NOOP("Choice", "Auto"),
    QT_TRANSLATE_NOOP("Choice", "Position"),
};

namespace mitcad {
namespace {

using cmd::flipApplies;
using cmd::negated;
using cmd::number;
using cmd::oneDirection;
using cmd::symmetricDirection;
using sketch::SketchController;

// Its place on the toolbar is the layout's (mitcad#1951).
CommandDef sketchCommand(const char* id, const QString& name, const char* icon, CommandDef::Kind kind) {
  CommandDef def;
  def.id = QString::fromLatin1(id);
  def.name = name;
  def.icon = QString::fromLatin1(icon);
  def.kind = kind;
  def.mode = CommandDef::Mode::Sketch;
  return def;
}

// The sketch being edited owns what sketch inputs take. `c` is the window's
// controller; a drawing sketch open on the sheet has its own, to which the
// window's commands go (SketchController::commandTarget, mitcad#6318): what
// the commands a drawing sketch takes too read is that one's.
std::function<bool(const SelectionItem&)> ofSketch(SketchController& c) {
  // Not texts: they have their own edit panel and are not curves to copy.
  return [&c](const SelectionItem& item) {
    const SketchController& edited = c.commandTarget();
    return item.owner == edited.uid() && edited.model().text(item.name) == nullptr;
  };
}

std::function<bool(const SelectionItem&)> linesOf(SketchController& c) {
  return [&c](const SelectionItem& item) {
    return item.owner == c.commandTarget().uid() && item.geometry == QStringLiteral("line");
  };
}

// A line input that also takes the sketch's x and y axes (mitcad#876:
// Mirror's Mirror Line; mitcad#1655: Rectangular Pattern's Direction): an
// axis picked shows its name in the field, a line its count.
InputDef lineOrAxisInput(const QString& id, const QString& label, int min, SketchController& c) {
  InputDef input = selectionInput(id, label, SelectKind::SketchCurve, min, 1)
                       .withAccepts(linesOf(c))
                       .withItemsText([&c](const Selection& items, const CommandState&, const CommandContext&) {
                         const QString axis =
                             items.size() == 1 ? c.commandTarget().model().axisOf(items.first().name) : QString();
                         return axis == QStringLiteral("x")   ? QObject::tr("Sketch x axis")
                                : axis == QStringLiteral("y") ? QObject::tr("Sketch y axis")
                                                              : QString();
                       });
  input.tooltip = QObject::tr("A line of the sketch, or the sketch's x or y axis");
  input.sketchAxes = true;
  return input;
}

QJsonArray names(const Selection& items) {
  QJsonArray result;
  for (const SelectionItem& item : items) {
    result.append(item.name);
  }
  return result;
}

QJsonObject base(SketchController& c, const char* command) { return c.commandTarget().sketchCommand(command); }

// The edited sketch's name, for an undo step.
QString editedSketchName(SketchController& c, const CommandContext& context) {
  const SketchController& edited = c.commandTarget();
  return edited.isDrawingSketch() ? edited.model().name : context.featureName(edited.uid());
}

// Shown only for a sketch of the design (mitcad#6318): a row whose result a
// drawing sketch does not keep.
std::function<bool(const CommandState&)> inDesignSketch(SketchController& c) {
  return [&c](const CommandState&) { return !c.commandTarget().isDrawingSketch(); };
}

// An offset's Corners (mitcad#1774): where its curves cross (Sharp), or an
// arc about the source's corner at each outer corner of lines and arcs
// (Round, mitcad#1786).
InputDef offsetCornersInput() {
  const QVector<QPair<QString, QString>> corners = {{QStringLiteral("sharp"), QStringLiteral("Sharp")},
                                                    {QStringLiteral("round"), QStringLiteral("Round")}};
  return choiceInput(QStringLiteral("corners"), QObject::tr("Corners"), corners, QStringLiteral("sharp"))
      .withTooltip(QObject::tr("Round: an arc about each outer corner, as far from it as the offset"));
}

// An offset's Direction (mitcad#3215): to one side, or to both sides of the
// same source, each by its own distance (Two Sides) or by one distance
// (Symmetric). Edit Offset changes an offset between all three
// (mitcad#3374).
const QString kOffsetOneSide = QStringLiteral("one_side");
const QString kOffsetTwoSides = QStringLiteral("two_sides");
const QString kOffsetSymmetric = QStringLiteral("symmetric");

// Offset's Geometry Type (mitcad#3860): the curves made are ordinary
// (Normal) or construction geometry.
const QString kOffsetNormal = QStringLiteral("normal");
const QString kOffsetConstruction = QStringLiteral("construction");

InputDef offsetDirectionInput() {
  const QVector<QPair<QString, QString>> directions = {
      {kOffsetOneSide, QStringLiteral("One Side")},
      {kOffsetTwoSides, QStringLiteral("Two Sides")},
      {kOffsetSymmetric, QStringLiteral("Symmetric")},
  };
  return choiceInput(QStringLiteral("direction"), QObject::tr("Direction"), directions, kOffsetOneSide)
      .withTooltip(QObject::tr("Two Sides: each side its own distance; Symmetric: one distance on both sides"));
}

// The second side's distance of a Two Sides offset (mitcad#3215).
InputDef offsetDistance2Input() {
  return valueInput(QStringLiteral("distance2"), QObject::tr("Offset Distance 2"), ValueKind::Length,
                    QStringLiteral("5"))
      .withTooltip(QObject::tr("The distance on the other side"));
}

// Offset Distance 2 of a Two Sides offset, or nothing when it is no number
// above zero.
std::optional<Built> offsetDistance2Refused(const CommandState& s) {
  const double d2 = s.value(QStringLiteral("distance2"));
  if (!std::isfinite(d2) || d2 <= 0.0) {
    return Built::failure(QObject::tr("Offset Distance 2 must be above zero."), QStringLiteral("distance2"));
  }
  return std::nullopt;
}

QString pointPositions(const sketch::SketchModel& model, const QStringList& entities);

// "Preview Offset made: p9 (-20.000, -3.000), …": the points of the curves a
// preview of Offset or Edit Offset made, of both sides (mitcad#3215), for
// the UI tests; then "Preview Offset construction: c9" with those of them
// that are construction curves, or none (mitcad#3835).
std::function<void(const QJsonObject&)> offsetPreviewLog(SketchController& c, const QString& commandName) {
  return [&c, commandName](const QJsonObject& answer) {
    QStringList made;
    for (const QJsonValue& id : answer.value(QStringLiteral("made")).toArray()) {
      made << id.toString();
    }
    if (!made.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Preview %1 made: %2")
                                .arg(commandName, pointPositions(c.commandTarget().model(), made));
      QStringList construction;
      for (const QString& id : made) {
        const sketch::CurveData* curve = c.commandTarget().model().curve(id);
        if (curve != nullptr && curve->construction) {
          construction << id;
        }
      }
      qDebug().noquote() << QStringLiteral("Preview %1 construction: %2")
                                .arg(commandName, construction.isEmpty() ? QStringLiteral("none")
                                                                         : construction.join(QStringLiteral(", ")));
    }
  };
}

void addOffset(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.offset", QObject::tr("Offset"), "offset",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.shortcut = QKeySequence(Qt::Key_O);
  def.tooltip = QObject::tr("A copy of a chain of curves at a distance, which stays at it");
  def.keywords = {QStringLiteral("parallel copy")};
  def.inputs = {
      // Copies of construction curves as construction curves (mitcad#3835);
      // off by default, kept from the last new offset's OK.
      checkInput(QStringLiteral("keep_construction"), QObject::tr("Maintain Source Construction Mode"), false)
          .withTooltip(QObject::tr("Copies of construction curves are construction curves too"))
          .withRemembered(),
      selectionInput(QStringLiteral("curves"), QObject::tr("Curves"), SelectKind::SketchCurve, 1, 0)
          .withAccepts(ofSketch(c))
          .withTooltip(QObject::tr("The sketch curves to offset")),
      checkInput(QStringLiteral("chain"), QObject::tr("Chain Selection"), true)
          .withTooltip(QObject::tr("A pick takes the whole chain of curves joined end to end")),
      offsetDirectionInput(),
      valueInput(QStringLiteral("distance"), QObject::tr("Offset Distance"), ValueKind::Length,
                 QStringLiteral("5"))
          .withTooltip(QObject::tr("The distance of the copy from the picked curves")),
      offsetDistance2Input().withVisible([](const CommandState& s) {
        return s.choice(QStringLiteral("direction")) == kOffsetTwoSides;
      }),
      // Which side Offset Distance is on; Symmetric has the same on both.
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withVisible([](const CommandState& s) {
        return s.choice(QStringLiteral("direction")) != kOffsetSymmetric;
      }),
      offsetCornersInput(),
      // mitcad#3860: off, the same curves are made as plain sketch geometry
      // that no longer follows the source, in the same step.
      checkInput(QStringLiteral("constrained"), QObject::tr("Constrain to Source"), true)
          .withTooltip(QObject::tr("Keeps the curves at the distance from the source; off: freely editable curves"))
          .withVisible(inDesignSketch(c)),
      // mitcad#3860: the whole result, its corner arcs included.
      choiceInput(QStringLiteral("geometry_type"), QObject::tr("Geometry Type"),
                  {{kOffsetNormal, QStringLiteral("Normal")}, {kOffsetConstruction, QStringLiteral("Construction")}},
                  kOffsetNormal)
          .withTooltip(QObject::tr("Construction: the curves are left out of profiles")),
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    QStringList curves;
    for (const SelectionItem& item : s.items(QStringLiteral("curves"))) {
      curves << item.name;
    }
    if (s.checked(QStringLiteral("chain"))) {
      curves = sketch::chainOf(c.commandTarget().model(), curves);
    }
    const QString direction = s.choice(QStringLiteral("direction"));
    QString distance = s.expression(QStringLiteral("distance"));
    if (s.checked(QStringLiteral("flip")) && direction != kOffsetSymmetric) {
      distance = negated(distance);
    }
    QJsonObject cmd = base(c, "sketch.offset");
    cmd.insert(QStringLiteral("curves"), QJsonArray::fromStringList(curves));
    cmd.insert(QStringLiteral("distance"), distance);
    cmd.insert(QStringLiteral("corners"), s.choice(QStringLiteral("corners")));
    // Preview and OK send the same request (mitcad#3835); left out when
    // off, as before.
    if (s.checked(QStringLiteral("keep_construction"))) {
      cmd.insert(QStringLiteral("keep_construction"), true);
    }
    // Both sides in one step (mitcad#3215).
    if (direction == kOffsetTwoSides) {
      if (const std::optional<Built> refused = offsetDistance2Refused(s)) {
        return *refused;
      }
      cmd.insert(QStringLiteral("direction"), direction);
      cmd.insert(QStringLiteral("distance2"), s.expression(QStringLiteral("distance2")));
    } else if (direction == kOffsetSymmetric) {
      cmd.insert(QStringLiteral("direction"), direction);
    }
    // Sent only when not the default (mitcad#3860): the request of a
    // linked normal offset stays as it was. A drawing sketch keeps the
    // curves as plain ones always (mitcad#6318).
    if (!s.checked(QStringLiteral("constrained")) || c.commandTarget().isDrawingSketch()) {
      cmd.insert(QStringLiteral("constrained"), false);
    }
    if (s.choice(QStringLiteral("geometry_type")) == kOffsetConstruction) {
      cmd.insert(QStringLiteral("construction"), true);
    }
    return Built::of(cmd);
  };
  def.describe = [&c](const CommandState& s, const CommandContext&) {
    const QString direction = s.choice(QStringLiteral("direction"));
    const QString sides = direction == kOffsetTwoSides
                              ? QStringLiteral(" and %1 on the other side").arg(s.expression(QStringLiteral("distance2")))
                          : direction == kOffsetSymmetric ? QStringLiteral(" on both sides")
                                                          : QString();
    const QString kind = QStringLiteral("%1%2").arg(
        s.choice(QStringLiteral("geometry_type")) == kOffsetConstruction ? QStringLiteral(", construction")
                                                                          : QString(),
        s.checked(QStringLiteral("constrained")) && !c.commandTarget().isDrawingSketch()
            ? QString()
            : QStringLiteral(", unlinked"));
    return QStringLiteral("Offset %1 curve(s) by %2%3%4")
        .arg(s.items(QStringLiteral("curves")).size())
        .arg(s.expression(QStringLiteral("distance")), sides, kind);
  };
  def.sketchPreviewShown = offsetPreviewLog(c, def.name);
  registry.add(def);
}

void addMirror(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.mirror", QObject::tr("Mirror"), "mirror",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Mirrored copies about a line or a sketch axis, kept symmetric");
  // The line, or the sketch's x or y axis (mitcad#876), which sketch mode
  // picks for this input only, as its pick id.
  const InputDef mirrorLine = lineOrAxisInput(QStringLiteral("axis"), QObject::tr("Mirror Line"), 1, c);
  def.inputs = {
      selectionInput(QStringLiteral("entities"), QObject::tr("Objects"),
                     SelectKind::SketchCurve | SelectKind::SketchPoint, 1, 0)
          .withAccepts(ofSketch(c))
          .withTooltip(QObject::tr("The sketch curves and points to mirror")),
      mirrorLine,
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    const QString axis = s.items(QStringLiteral("axis")).first().name;
    QJsonArray entities;
    for (const SelectionItem& item : s.items(QStringLiteral("entities"))) {
      if (item.name != axis) {
        entities.append(item.name);
      }
    }
    if (entities.isEmpty()) {
      return Built::failure(QObject::tr("The mirror line cannot mirror itself."), QStringLiteral("entities"));
    }
    QJsonObject cmd = base(c, "sketch.mirror");
    cmd.insert(QStringLiteral("entities"), entities);
    // An axis by its name: the mirror makes its line in its own step when
    // the sketch has none.
    cmd.insert(QStringLiteral("axis"), sketch::isAxisPick(axis) ? sketch::axisPickName(axis) : axis);
    return Built::of(cmd);
  };
  def.describe = [&c](const CommandState& s, const CommandContext&) {
    const QString line = s.items(QStringLiteral("axis")).first().name;
    const QString axis = c.commandTarget().model().axisOf(line);
    return QStringLiteral("Mirrored %1 object(s) about %2")
        .arg(s.items(QStringLiteral("entities")).size())
        .arg(axis.isEmpty() ? line : QStringLiteral("the %1 axis").arg(axis));
  };
  registry.add(def);
}

// --- The sketch Circular Pattern's direction and radial rows (mitcad#2693)

QString pointPositions(const sketch::SketchModel& model, const QStringList& entities);

bool alwaysShown(const CommandState&) { return true; }

// The rows after Quantity that Circular Pattern and Edit Pattern share:
// Total Angle, Symmetric (the originals in the middle of an odd quantity,
// the angle centered on them, as the body Circular Pattern's), Flip (the
// copies turned the other way: the angle negated; hidden while Symmetric
// is on), and Radial Quantity rows outward from the center, Radial Spacing
// apart. `shown` says when they are shown (Edit Pattern: a circular
// pattern picked).
QVector<InputDef> circularPatternInputs(const std::function<bool(const CommandState&)>& shown = alwaysShown) {
  const auto flipShown = [shown](const CommandState& s) {
    return shown(s) && !s.checked(QStringLiteral("symmetric"));
  };
  return {
      valueInput(QStringLiteral("angle"), QObject::tr("Total Angle"), ValueKind::Angle, QStringLiteral("360 deg"))
          .withTooltip(QObject::tr("The angle the copies spread over about the center; 360°: a full turn"))
          .withVisible(shown),
      checkInput(QStringLiteral("symmetric"), QObject::tr("Symmetric"), false)
          .withTooltip(QObject::tr("Copies on both sides of the original, the angle centered on it"))
          .withVisible(shown),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
          .withTooltip(QObject::tr("Copies turned the other way round"))
          .withVisible(flipShown),
      valueInput(QStringLiteral("radial_quantity"), QObject::tr("Radial Quantity"), ValueKind::Unitless,
                 QStringLiteral("1"))
          .withStepMinimum(1)
          .withTooltip(QObject::tr("Rows outward from the center, the first row included"))
          .withVisible(shown),
      valueInput(QStringLiteral("radial_spacing"), QObject::tr("Radial Spacing"), ValueKind::Length,
                 QStringLiteral("10"))
          .withTooltip(QObject::tr("The distance between the rows, along the line from the center"))
          .withVisible(shown),
  };
}

// The instances a circular pattern's rows ask for: Quantity times Radial
// Quantity.
long circularInstances(const CommandState& s) {
  const double rows = s.value(QStringLiteral("radial_quantity"));
  return std::lround(s.value(QStringLiteral("quantity"))) *
         (std::isfinite(rows) ? std::max(1L, std::lround(rows)) : 1L);
}

// The shared rows' values into a `sketch.circular_pattern` or
// `sketch.edit_pattern` command (reference/sketch-geometry.md): `count`, the signed `angle`
// (negated by Flip), `symmetric`, and with more than one radial row
// `radial_count` and `radial_spacing`. Edit Pattern (`edit`) sends
// `symmetric` and `radial_count` always, so that it can take them back.
// A refusal when the quantities make no pattern.
std::optional<Built> addCircularOptions(const CommandState& s, QJsonObject& cmd, bool edit = false) {
  const int count = static_cast<int>(std::lround(s.value(QStringLiteral("quantity"))));
  const int rows = static_cast<int>(std::lround(s.value(QStringLiteral("radial_quantity"))));
  if (rows < 1) {
    return Built::failure(QObject::tr("The radial quantity must be at least 1."), QStringLiteral("radial_quantity"));
  }
  if (count < 1 || (rows == 1 && count < 2)) {
    return Built::failure(QObject::tr("The quantity must be at least 2."), QStringLiteral("quantity"));
  }
  const bool symmetric = s.checked(QStringLiteral("symmetric"));
  if (symmetric && count % 2 == 0) {
    return Built::failure(QObject::tr("A symmetric direction needs an odd quantity."), QStringLiteral("quantity"));
  }
  const QString angle = s.expression(QStringLiteral("angle"));
  cmd.insert(QStringLiteral("count"), count);
  cmd.insert(QStringLiteral("angle"), !symmetric && s.checked(QStringLiteral("flip")) ? negated(angle) : angle);
  if (symmetric || edit) {
    cmd.insert(QStringLiteral("symmetric"), symmetric);
  }
  if (rows > 1) {
    cmd.insert(QStringLiteral("radial_count"), rows);
    cmd.insert(QStringLiteral("radial_spacing"), s.expression(QStringLiteral("radial_spacing")));
  } else if (edit) {
    cmd.insert(QStringLiteral("radial_count"), 1);
  }
  return std::nullopt;
}

void addCircularPattern(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.circular_pattern", QObject::tr("Circular Pattern"),
                                 "circular-pattern", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Copies around a center point, or the origin when none is picked");
  def.inputs = {
      selectionInput(QStringLiteral("entities"), QObject::tr("Objects"),
                     SelectKind::SketchCurve | SelectKind::SketchPoint, 1, 0)
          .withAccepts(ofSketch(c))
          .withTooltip(QObject::tr("The sketch curves and points to copy")),
      selectionInput(QStringLiteral("center"), QObject::tr("Center Point"), SelectKind::SketchPoint, 0, 1)
          .withAccepts(ofSketch(c))
          .withTooltip(QObject::tr("The point the copies turn about; none: the sketch origin")),
      valueInput(QStringLiteral("quantity"), QObject::tr("Quantity"), ValueKind::Unitless, QStringLiteral("3")).withStepMinimum(1)
          .withTooltip(QObject::tr("The number of instances around the center, the originals included")),
  };
  def.inputs += circularPatternInputs();
  // Where the copies are once a preview is shown, as Rectangular Pattern
  // logs them (mitcad#2693): "Preview Circular Pattern copies: p9
  // (14.142, 14.142), …".
  const QString commandName = def.name;
  def.sketchPreviewShown = [&c, commandName](const QJsonObject& answer) {
    const QJsonArray made = answer.value(QStringLiteral("constraints")).toArray();
    const QString id = made.isEmpty() ? QString() : made.at(0).toString();
    for (const sketch::PatternData& p : c.model().patterns) {
      if (p.id == id) {
        qDebug().noquote() << QStringLiteral("Preview %1 copies: %2").arg(commandName, pointPositions(c.model(), p.copies));
      }
    }
  };
  // No Center: the sketch's origin point (mitcad#2693), else the origin
  // itself, for which the model makes a fixed point. The build reads the
  // sketch as it was before the last preview (mitcad#3146), so a point the
  // last preview made there is not taken for the sketch's own.
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    QJsonObject cmd = base(c, "sketch.circular_pattern");
    if (const std::optional<Built> refused = addCircularOptions(s, cmd)) {
      return *refused;
    }
    QJsonArray entities = names(s.items(QStringLiteral("entities")));
    const Selection& center = s.items(QStringLiteral("center"));
    const QString origin = c.model().originPoint();
    cmd.insert(QStringLiteral("entities"), entities);
    cmd.insert(QStringLiteral("center"), !center.isEmpty()   ? QJsonValue(center.first().name)
                                         : !origin.isEmpty() ? QJsonValue(origin)
                                                             : QJsonValue(QJsonArray{0.0, 0.0}));
    return Built::of(cmd);
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    return QStringLiteral("Circular pattern of %1 object(s), %2 in all%3")
        .arg(s.items(QStringLiteral("entities")).size())
        .arg(circularInstances(s))
        .arg(s.checked(QStringLiteral("symmetric")) ? QStringLiteral(", symmetric") : QString());
  };
  registry.add(def);
}

// A rectangular pattern's spacings, signed (mitcad#447): a negative one
// goes against its direction. The panels' Flip negates the spacing that is
// built; Edit Pattern shows the stored signed spacings with Flip off. A
// symmetric direction (mitcad#545) hides Flip: its copies lie on both
// sides.
QJsonArray signedSpacings(const CommandState& s) {
  QJsonArray spacings;
  for (const char* n : {"1", "2"}) {
    const QString suffix = QString::fromLatin1(n);
    const QString spacing = s.expression(QStringLiteral("distance") + suffix);
    const bool flip = flipApplies(s.choice(QStringLiteral("direction_type") + suffix),
                                  s.checked(QStringLiteral("flip") + suffix));
    spacings.append(flip ? negated(spacing) : spacing);
  }
  return spacings;
}

// A direction's Direction Type (mitcad#545): One Direction, or Symmetric
// with the originals as the middle instance of an odd quantity.
InputDef sketchDirectionType(const QString& id, const QString& name) {
  return choiceInput(id, name,
                     {{oneDirection(), QStringLiteral("One Direction")}, {symmetricDirection(), QStringLiteral("Symmetric")}},
                     oneDirection())
      .withTooltip(QObject::tr("One Direction: copies along the direction; Symmetric: on both sides, an odd quantity"));
}

std::function<bool(const CommandState&)> notSymmetric(const QString& type) {
  return [type](const CommandState& s) { return s.choice(type) != symmetricDirection(); };
}

// A rectangular pattern direction's Distance Type (mitcad#3957; reference/sketch-geometry.md,
// "Sketch Rectangular Pattern's Distance Type"): its length is the Spacing
// from one copy to the next, the Extent from the first copy to the last,
// or the extent to Fit to Extent, where the model computes the quantity:
// as many complete copies of the objects as the extent holds, the Minimum
// Gap between them.
QString fitToExtent() { return QStringLiteral("fit"); }

InputDef sketchDistanceType(const QString& id, const QString& name,
                            const std::function<bool(const CommandState&)>& shown = alwaysShown) {
  return choiceInput(id, name,
                     {{QStringLiteral("spacing"), QStringLiteral("Spacing")},
                      {QStringLiteral("extent"), QStringLiteral("Extent")},
                      {fitToExtent(), QStringLiteral("Fit to Extent")}},
                     QStringLiteral("spacing"))
      .withTooltip(QObject::tr("Spacing: copy to copy; Extent: first copy to last; Fit to Extent: as many copies "
                               "as the extent holds"))
      .withVisible(shown);
}

// Whether direction `n` ("1" or "2") fits its quantity to its extent.
bool fitsToExtent(const CommandState& s, const QString& n) {
  return s.choice(QStringLiteral("distance_type") + n) == fitToExtent();
}

// A direction's length row, labelled after its Distance Type: Spacing
// (`spacing`, the row's own translated name as before mitcad#3957), or
// Extent for Extent and Fit to Extent (with the direction's suffix).
InputDef sketchLengthInput(const QString& n, const QString& spacing, const QString& suffix,
                           const std::function<bool(const CommandState&)>& shown = alwaysShown) {
  return valueInput(QStringLiteral("distance") + n, spacing, ValueKind::Length, QStringLiteral("10"))
      .withLabel([n, spacing, suffix](const CommandState& s) {
        const QString type = s.choice(QStringLiteral("distance_type") + n);
        return type.isEmpty() || type == QStringLiteral("spacing") ? spacing : cmd::lengthLabel(type, suffix);
      })
      .withVisible(shown);
}

// A Fit to Extent direction's Minimum Gap, shown for that type only.
InputDef minimumGapInput(const QString& n, const QString& name,
                         const std::function<bool(const CommandState&)>& shown = alwaysShown) {
  return valueInput(QStringLiteral("gap") + n, name, ValueKind::Length, QStringLiteral("0"))
      .withTooltip(QObject::tr("The space left between neighboring copies"))
      .withVisible([n, shown](const CommandState& s) { return shown(s) && fitsToExtent(s, n); });
}

// The Distance Types and Minimum Gaps into a `sketch.rectangular_pattern`
// or `sketch.edit_pattern` command (reference/sketch-geometry.md): `distance_type` when a
// direction is not by Spacing, or always with `always` (Edit Pattern, so
// that Spacing again is written), and `gap` with a Fit to Extent
// direction. Fit to Extent measures plain copies: a refusal with a Guide
// Curve or a Size Dimension picked.
std::optional<Built> addDistanceTypes(const CommandState& s, QJsonObject& cmd, bool always) {
  std::array<QString, 2> types;
  for (std::size_t k = 0; k < 2; ++k) {
    const QString type = s.choice(QStringLiteral("distance_type") + QString::number(k + 1));
    types[k] = type.isEmpty() ? QStringLiteral("spacing") : type;
  }
  const bool fit = types[0] == fitToExtent() || types[1] == fitToExtent();
  if (fit && (!s.items(QStringLiteral("guide")).isEmpty() || !s.items(QStringLiteral("size_dimension")).isEmpty())) {
    return Built::failure(QObject::tr("Fit to Extent does not work with a Guide Curve or a Size Increment, which "
                                      "change the size of each copy: use Spacing or Extent."),
                          types[0] == fitToExtent() ? QStringLiteral("distance_type1")
                                                    : QStringLiteral("distance_type2"));
  }
  if (always || types[0] != QStringLiteral("spacing") || types[1] != QStringLiteral("spacing")) {
    cmd.insert(QStringLiteral("distance_type"), QJsonArray{types[0], types[1]});
  }
  if (fit) {
    cmd.insert(QStringLiteral("gap"),
               QJsonArray{s.expression(QStringLiteral("gap1")), s.expression(QStringLiteral("gap2"))});
  }
  return std::nullopt;
}

// The directions' Direction Types as the sketch pattern's `symmetric`
// ([bool, bool]).
std::array<bool, 2> symmetricDirections(const CommandState& s) {
  return {s.choice(QStringLiteral("direction_type1")) == symmetricDirection(),
          s.choice(QStringLiteral("direction_type2")) == symmetricDirection()};
}

QString pointPositions(const sketch::SketchModel& model, const QStringList& entities);
QString curveSizes(const sketch::SketchModel& model, const QStringList& ids);

// A rectangular pattern's Direction: the picked line's, from its start to
// its end, or the picked sketch axis's (mitcad#1655), else the sketch's x
// axis.
sketch::V2 patternDirection(const CommandState& s, SketchController& c) {
  const Selection& line = s.items(QStringLiteral("direction"));
  if (!line.isEmpty()) {
    if (const auto along = c.model().lineDirection(line.first().name)) {
      return *along;
    }
  }
  return sketch::V2{1.0, 0.0};
}

// A rectangular pattern's Direction 2 (mitcad#1969): the picked line's or
// sketch axis's, as Direction's; none when nothing is picked, and the rows
// then run at right angles to Direction.
std::optional<sketch::V2> patternDirection2(const CommandState& s, SketchController& c) {
  const Selection& line = s.items(QStringLiteral("direction2"));
  return line.isEmpty() ? std::nullopt : c.model().lineDirection(line.first().name);
}

// Whether two pattern directions are parallel (the model refuses them: the
// copies would fall on one row).
bool parallelDirections(const sketch::V2& a, const sketch::V2& b) { return std::abs(sketch::cross(a, b)) < 1e-6; }

// The second direction's tooltip (mitcad#1640, mitcad#1969): along
// Direction 2, or at right angles to Direction when none is picked.
QString acrossDirection() {
  return QObject::tr("Along Direction 2, or at right angles to Direction when none is picked");
}

// Rectangular Pattern's handle (mitcad#1640): an arrow along Direction at
// the originals' first copy, which drags Spacing, and one along Direction 2
// (or at right angles to Direction without it, mitcad#1969) at the first
// copy of the second direction, which drags Spacing 2;
// either against its direction while its Flip is on. An arrow whose
// Quantity is 1 would move no copy: it is not drawn (mitcad#3895). With
// Distance Type Extent or Fit to Extent (mitcad#3957) the same row is the
// extent, which the arrow shows at its length from the originals and
// drags; each arrow's drag hint names the row it drags (mitcad#4021).
std::optional<SketchHandle> patternHandle(const CommandState& s, SketchController& c) {
  QStringList originals;
  for (const SelectionItem& item : s.items(QStringLiteral("entities"))) {
    originals << item.name;
  }
  const auto middle = sketch::middleOf(c.model(), originals);
  if (!middle) {
    return std::nullopt;
  }
  const sketch::V2 first = patternDirection(s, c);
  const std::array<sketch::V2, 2> directions{first, patternDirection2(s, c).value_or(sketch::perp(first))};
  SketchHandle handle;
  handle.at = {middle->x, middle->y};
  handle.x = QStringLiteral("distance1");
  handle.y = QStringLiteral("distance2");
  handle.moves = originals;
  handle.square = false;
  handle.snapsToGeometry = false;
  std::array<std::array<double, 2>, 2> starts{};
  for (std::size_t k = 0; k < 2; ++k) {
    const QString n = QString::number(k + 1);
    // The hint names the row the arrow drags (mitcad#4021): Spacing, or
    // Extent by Extent and Fit to Extent, as the panel labels it.
    handle.arrowHints[k] =
        cmd::lengthDragHint(s.choice(QStringLiteral("distance_type") + n), k == 0 ? QString() : n);
    const double value = s.value(QStringLiteral("distance") + n);
    const double spacing = std::isfinite(value) ? value : 0.0;
    const sketch::V2 way = flipApplies(s.choice(QStringLiteral("direction_type") + n),
                                       s.checked(QStringLiteral("flip") + n))
                               ? -directions[k]
                               : directions[k];
    const sketch::V2 start = *middle + way * spacing;
    handle.values[k] = spacing;
    handle.axes[k] = {way.x, way.y};
    starts[k] = {start.x, start.y};
    // A Fit to Extent direction (mitcad#3957) has the quantity its extent
    // holds, which its arrow drags.
    const double quantity = s.value(QStringLiteral("quantity") + n);
    handle.hidden[k] = !fitsToExtent(s, n) && !(std::isfinite(quantity) && std::lround(quantity) > 1);
  }
  handle.starts = starts;
  handle.dragHint = handle.arrowHints[0];
  return handle;
}

// A rectangular pattern's Guide Curve and Guided Point, and its Size
// Dimension and Size Increment (mitcad#3525), as Rectangular Pattern and
// Edit Pattern show them; `shown` limits them to a rectangular pattern.
// The Guided Point and the Size Increment show once their curve or
// dimension is picked.
QVector<InputDef> guideAndSizeInputs(SketchController& c,
                                     const std::function<bool(const CommandState&)>& shown = alwaysShown) {
  const auto guided = [shown](const CommandState& s) {
    return shown(s) && !s.items(QStringLiteral("guide")).isEmpty();
  };
  const auto sized = [shown](const CommandState& s) {
    return shown(s) && !s.items(QStringLiteral("size_dimension")).isEmpty();
  };
  return {
      selectionInput(QStringLiteral("guide"), QObject::tr("Guide Curve"), SelectKind::SketchCurve, 0, 1)
          .withAccepts(ofSketch(c))
          .withTooltip(QObject::tr("A line, circle or arc that each copy's guided point slides onto along Direction 2"))
          .withVisible(shown),
      selectionInput(QStringLiteral("guided_point"), QObject::tr("Guided Point"), SelectKind::SketchPoint, 0, 1)
          .withAccepts(ofSketch(c))
          .withTooltip(QObject::tr("The point of the objects that lies on the guide curve, such as a slot end's center"))
          .withVisible(guided),
      selectionInput(QStringLiteral("size_dimension"), QObject::tr("Size Dimension"), SelectKind::SketchDimension, 0, 1)
          .withAccepts([&c, inSketch = ofSketch(c)](const SelectionItem& item) {
            // Not the label of an offset without a dimension (mitcad#7206).
            const sketch::DimensionData* d = c.commandTarget().model().dimension(item.name);
            return inSketch(item) && (d == nullptr || !d->isDerivedOffset());
          })
          .withTooltip(QObject::tr("A diameter or radius dimension of a patterned circle that changes from copy to copy"))
          .withVisible(shown),
      valueInput(QStringLiteral("size_increment"), QObject::tr("Size Increment"), ValueKind::Length, QStringLiteral("1"))
          .withTooltip(QObject::tr("Added to the size dimension once more for each copy; negative values shrink the copies"))
          .withVisible(sized),
  };
}

// The Guide Curve and the Size Increment into a `sketch.rectangular_pattern`
// or `sketch.edit_pattern` command (reference/sketch-geometry.md, mitcad#3525): `guide`
// {curve, point} and `size_increment` {dimension, step} when picked; with
// `stored` (Edit Pattern's pattern) `null` for one the pattern has and the
// panel no longer does. A refusal when a guide has no Guided Point or more
// than one row.
std::optional<Built> addGuideAndSize(const CommandState& s, QJsonObject& cmd, int rows,
                                     const sketch::PatternData* stored = nullptr) {
  const Selection& guide = s.items(QStringLiteral("guide"));
  if (!guide.isEmpty()) {
    const Selection& point = s.items(QStringLiteral("guided_point"));
    if (point.isEmpty()) {
      return Built::failure(QObject::tr("Pick the point that slides onto the guide curve."),
                            QStringLiteral("guided_point"));
    }
    if (rows != 1) {
      return Built::failure(QObject::tr("A pattern with a guide curve has one row: set Quantity 2 to 1."),
                            QStringLiteral("quantity2"));
    }
    cmd.insert(QStringLiteral("guide"), QJsonObject{{QStringLiteral("curve"), guide.first().name},
                                                    {QStringLiteral("point"), point.first().name}});
  } else if (stored != nullptr && !stored->guideCurve.isEmpty()) {
    cmd.insert(QStringLiteral("guide"), QJsonValue::Null);
  }
  const Selection& dimension = s.items(QStringLiteral("size_dimension"));
  if (!dimension.isEmpty()) {
    cmd.insert(QStringLiteral("size_increment"),
               QJsonObject{{QStringLiteral("dimension"), dimension.first().name},
                           {QStringLiteral("step"), s.expression(QStringLiteral("size_increment"))}});
  } else if (stored != nullptr && !stored->sizeDimension.isEmpty()) {
    cmd.insert(QStringLiteral("size_increment"), QJsonValue::Null);
  }
  return std::nullopt;
}

void addRectangularPattern(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.rectangular_pattern", QObject::tr("Rectangular Pattern"),
                                 "rectangular-pattern", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Copies in rows and columns along a line, or else along the sketch x axis");
  def.inputs = {
      selectionInput(QStringLiteral("entities"), QObject::tr("Objects"),
                     SelectKind::SketchCurve | SelectKind::SketchPoint, 1, 0)
          .withAccepts(ofSketch(c))
          .withTooltip(QObject::tr("The sketch curves and points to copy")),
      // A line, or the sketch's x or y axis (mitcad#1655), so a sketch of
      // circles alone has a direction to pick.
      lineOrAxisInput(QStringLiteral("direction"), QObject::tr("Direction"), 0, c)
          .withTooltip(QObject::tr("A line, or the sketch's x or y axis; the x axis when none is picked")),
      sketchDirectionType(QStringLiteral("direction_type1"), QObject::tr("Direction Type")),
      // The Distance Type (mitcad#3957): Spacing, Extent, or Fit to
      // Extent, whose quantity the model computes (Quantity hidden).
      sketchDistanceType(QStringLiteral("distance_type1"), QObject::tr("Distance Type")),
      valueInput(QStringLiteral("quantity1"), QObject::tr("Quantity"), ValueKind::Unitless, QStringLiteral("3"))
          .withStepMinimum(1)
          .withTooltip(QObject::tr("The number of instances along the direction, the originals included"))
          .withVisible([](const CommandState& s) { return !fitsToExtent(s, QStringLiteral("1")); }),
      sketchLengthInput(QStringLiteral("1"), QObject::tr("Spacing"), QString()),
      minimumGapInput(QStringLiteral("1"), QObject::tr("Minimum Gap")),
      flipInput(QStringLiteral("flip1"), QObject::tr("Flip"))
          .withTooltip(QObject::tr("Copies against the direction"))
          .withVisible(notSymmetric(QStringLiteral("direction_type1"))),
      // The second direction (mitcad#1969): a line or an axis at any angle
      // to Direction but parallel, for rows of a honeycomb; none picked, it
      // runs across Direction, a quarter turn from it (mitcad#1640).
      // Quantity 2 starts at 2, so the preview shows a grid at once; one
      // row is a click on its step down.
      lineOrAxisInput(QStringLiteral("direction2"), QObject::tr("Direction 2"), 0, c)
          .withTooltip(QObject::tr("A line or a sketch axis; at right angles to Direction when none is picked")),
      sketchDirectionType(QStringLiteral("direction_type2"), QObject::tr("Direction Type 2"))
          .withTooltip(QObject::tr("Copies along the second direction; Symmetric: on both sides, an odd quantity")),
      sketchDistanceType(QStringLiteral("distance_type2"), QObject::tr("Distance Type 2")),
      valueInput(QStringLiteral("quantity2"), QObject::tr("Quantity 2"), ValueKind::Unitless, QStringLiteral("2"))
          .withStepMinimum(1)
          .withTooltip(acrossDirection())
          .withVisible([](const CommandState& s) { return !fitsToExtent(s, QStringLiteral("2")); }),
      sketchLengthInput(QStringLiteral("2"), QObject::tr("Spacing 2"), QStringLiteral("2"))
          .withTooltip(acrossDirection()),
      minimumGapInput(QStringLiteral("2"), QObject::tr("Minimum Gap 2")),
      flipInput(QStringLiteral("flip2"), QObject::tr("Flip 2"))
          .withTooltip(QObject::tr("Copies against the second direction"))
          .withVisible(notSymmetric(QStringLiteral("direction_type2"))),
  };
  // A guide curve and a size increment (mitcad#3525).
  def.inputs += guideAndSizeInputs(c);
  def.sketchHandle = [&c](const CommandState& s) { return patternHandle(s, c); };
  // Where the copies are once a preview is shown (the sketch read again),
  // for UI tests: "Preview Rectangular Pattern copies: p9 (-10.000,
  // -15.000), …", their points in the pattern's order. Not when a preview
  // is taken back or failed.
  const QString commandName = def.name;
  def.sketchPreviewShown = [&c, commandName](const QJsonObject& answer) {
    const std::vector<sketch::PatternData>& patterns = c.model().patterns;
    if (answer.isEmpty() || patterns.empty()) {
      return;
    }
    // The pattern the answer names (`constraints`), else the newest one.
    const QJsonArray made = answer.value(QStringLiteral("constraints")).toArray();
    const QString id = made.isEmpty() ? QString() : made.at(0).toString();
    const sketch::PatternData* shown = &patterns.back();
    for (const sketch::PatternData& p : patterns) {
      if (p.id == id) {
        shown = &p;
      }
    }
    qDebug().noquote() << QStringLiteral("Preview %1 copies: %2").arg(commandName, pointPositions(c.model(), shown->copies));
    // The copies' sizes (mitcad#3525): a guided slot's sides, a circle a
    // Size Increment steps; "Preview Rectangular Pattern sizes: c12 radius
    // 2.500, c14 length 18.675, …".
    qDebug().noquote() << QStringLiteral("Preview %1 sizes: %2").arg(commandName, curveSizes(c.model(), shown->copies));
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    // A Fit to Extent direction's quantity is the model's (mitcad#3957):
    // 1 is sent, which it does not read.
    const bool fit1 = fitsToExtent(s, QStringLiteral("1"));
    const bool fit2 = fitsToExtent(s, QStringLiteral("2"));
    const int n1 = fit1 ? 1 : static_cast<int>(std::lround(s.value(QStringLiteral("quantity1"))));
    const int n2 = fit2 ? 1 : static_cast<int>(std::lround(s.value(QStringLiteral("quantity2"))));
    if (n1 < 1 || n2 < 1 || (!fit1 && !fit2 && n1 * n2 < 2)) {
      return Built::failure(QObject::tr("The quantities make no copies."), QStringLiteral("quantity1"));
    }
    // The originals are a symmetric direction's middle instance: an odd
    // quantity (reference/solid-features.md, `patterns`).
    const std::array<bool, 2> symmetric = symmetricDirections(s);
    if ((symmetric[0] && n1 % 2 == 0) || (symmetric[1] && n2 % 2 == 0)) {
      return Built::failure(QObject::tr("A symmetric direction needs an odd quantity."),
                            symmetric[0] && n1 % 2 == 0 ? QStringLiteral("quantity1") : QStringLiteral("quantity2"));
    }
    const sketch::V2 u = patternDirection(s, c);
    const QJsonArray direction{u.x, u.y};
    const std::optional<sketch::V2> v = patternDirection2(s, c);
    if (v && parallelDirections(u, *v)) {
      return Built::failure(QObject::tr("Direction 2 runs along Direction: pick a line at an angle to it."),
                            QStringLiteral("direction2"));
    }
    QJsonObject cmd = base(c, "sketch.rectangular_pattern");
    cmd.insert(QStringLiteral("entities"), names(s.items(QStringLiteral("entities"))));
    cmd.insert(QStringLiteral("direction"), direction);
    if (v) {
      cmd.insert(QStringLiteral("direction2"), QJsonArray{v->x, v->y});
    }
    cmd.insert(QStringLiteral("count"), QJsonArray{n1, n2});
    cmd.insert(QStringLiteral("spacing"), signedSpacings(s));
    if (symmetric[0] || symmetric[1]) {
      cmd.insert(QStringLiteral("symmetric"), QJsonArray{symmetric[0], symmetric[1]});
    }
    if (const std::optional<Built> refused = addDistanceTypes(s, cmd, false)) {
      return *refused;
    }
    if (const std::optional<Built> refused = addGuideAndSize(s, cmd, n2)) {
      return *refused;
    }
    return Built::of(cmd);
  };
  // "Rectangular pattern of 1 object(s), 3 x 2"; a Fit to Extent
  // direction's quantity is "fit" (mitcad#3957), Extent is said.
  def.describe = [](const CommandState& s, const CommandContext&) {
    const std::array<bool, 2> symmetric = symmetricDirections(s);
    QStringList both;
    QStringList quantities;
    for (int k = 0; k < 2; ++k) {
      const QString n = QString::number(k + 1);
      if (symmetric[static_cast<std::size_t>(k)]) {
        both << QStringLiteral("direction %1 symmetric").arg(k + 1);
      }
      if (s.choice(QStringLiteral("distance_type") + n) == QStringLiteral("extent")) {
        both << QStringLiteral("direction %1 extent").arg(k + 1);
      }
      quantities << (fitsToExtent(s, n) ? QStringLiteral("fit")
                                        : QString::number(std::lround(s.value(QStringLiteral("quantity") + n))));
    }
    return QStringLiteral("Rectangular pattern of %1 object(s), %2 x %3%4")
        .arg(s.items(QStringLiteral("entities")).size())
        .arg(quantities.at(0), quantities.at(1))
        .arg(both.isEmpty() ? QString() : QStringLiteral(", ") + both.join(QStringLiteral(", ")));
  };
  registry.add(def);
}

// Project: edges, faces (their edges) and vertices of the bodies, and
// curves and points of earlier sketches (mitcad#904: lines, arcs, circles,
// ellipses, splines and points, construction and projected ones too; a
// whole sketch picked in the browser gives all its curves), each a
// `sketch.project`. Other sketches' curves and points are pickable only
// here, through a selection filter row of their own (SelectionScope);
// the edited sketch's own never. A later sketch's geometry fails the
// preview with the model's reason. Construction axes and points, the
// origin's too (mitcad#3238): an axis as a guide line along it (a point
// where it is normal to the sketch), a point where it falls on the plane.
bool projectsSketchGeometry(const SelectionItem& item) {
  return item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint ||
         item.kind == SelectKind::Sketch;
}

// Project's and Intersect's picks (mitcad#1417): the curve of an
// Intersection Curve among features (picked in the view, on its Browser row
// or on the timeline, isFeatureCurve), never another feature; other kinds as
// the input's filter has them, but not the edited sketch's own geometry nor
// the sketch itself. Only Intersection Curves among features, so that a
// sketch clicked on the timeline still goes in as the whole sketch
// (BrowserController::featureItems, mitcad#1031).
// A construction plane, axis or point as Project's and Intersect's source
// (mitcad#3238), the origin's too (xy, x, origin), picked in the view or on
// its Browser row; not a fixed plane nor a derived part's frame, which are
// no datums of the design.
bool isDatumSource(const SelectionItem& item) {
  return kConstructionGeometry.testFlag(item.kind) && !isFixedPlane(item) && !isMountFrame(item);
}

// Whether a pick is an edge, a face or a vertex (mitcad#3557) of the
// assembly shown around the design edited in place (mitcad#3496): its
// occurrence is the one that shows the assembly, or one under it. Link to
// Assembly takes only these.
bool fromAssembly(const SketchController& c, const SelectionItem& item) {
  const QString around = c.host().inPlaceOccurrence();
  if (around.isEmpty() ||
      (item.kind != SelectKind::Edge && item.kind != SelectKind::Face && item.kind != SelectKind::Vertex)) {
    return false;
  }
  return item.occurrence == around || item.occurrence.startsWith(around + QLatin1Char('/'));
}

bool projectionSourceAccepted(const SelectionItem& item, const QString& edited) {
  if (kConstructionGeometry.testFlag(item.kind)) {
    return isDatumSource(item);
  }
  if (item.kind == SelectKind::Feature) {
    return isFeatureCurve(item);
  }
  return !projectsSketchGeometry(item) || item.owner != edited;
}

// The Position chooser's first choice (mitcad#3395): the geometry where the
// design has it now. Marked for the panel's translation of choices.
const char* const kAsShown = QT_TRANSLATE_NOOP("Choice", "As Shown");

// Project's and Intersect's Position chooser (mitcad#3395): As Shown, then
// the design's saved Positions by name (their ids as the values).
cmd::Choices projectPositionChoices(const CommandContext& context) {
  cmd::Choices positions{{QString(), QString::fromLatin1(kAsShown)}};
  positions.append(cmd::savedPositionChoices(context));
  return positions;
}

// Whether a pick can be seen in a saved Position (mitcad#3395): an edge,
// a face, a vertex or a body picked where an occurrence shows
// it; the model refuses one of the sketch's own component in words. Not an
// open edge of a surface (mitcad#4138), which is kept by its opening and a
// point rather than a name: it is projected as the view shows it.
bool seenInPosition(const SelectionItem& item) {
  return !item.occurrence.isEmpty() && !isOpeningEdge(item) &&
         (item.kind == SelectKind::Edge || item.kind == SelectKind::Face || item.kind == SelectKind::Vertex ||
          item.kind == SelectKind::Body);
}

// The Position chooser of Project and Intersect (mitcad#3395), shown while
// the design has saved Positions and a pick of another component's body
// geometry is among the picks.
InputDef positionInput(SketchController& c) {
  return choiceInput(QStringLiteral("position"), QObject::tr("Position"), {}, QString())
      .withTooltip(QObject::tr("The saved Position of the assembly the geometry is seen in; it stays there"))
      .withChoices([&c](const CommandState&) { return projectPositionChoices(c.host()); })
      .withVisible(cmd::askedWhenIdle(c.host(), [&c](const CommandState& s) {
        const Selection& items = s.items(QStringLiteral("geometry"));
        return std::any_of(items.begin(), items.end(), seenInPosition) &&
               !cmd::savedPositionChoices(c.host()).isEmpty();
      }));
}

// A pick's `sketch.project` in the chosen Position (mitcad#3395), when one
// is chosen and the pick can be seen there: always linked.
void inPosition(QJsonObject& cmd, const CommandState& s, const SelectionItem& item) {
  const QString position = s.choice(QStringLiteral("position"));
  if (position.isEmpty() || !seenInPosition(item)) {
    return;
  }
  cmd.insert(QStringLiteral("position"), position);
  cmd.insert(QStringLiteral("linked"), true);
}

// The saved Position the edited sketch's projections of other components'
// body geometry are seen in (mitcad#3928), when every one of them is seen
// in the same one and the design still has it; empty (As Shown) otherwise,
// or when the sketch has none. A face's outline the sketch got when it was
// made follows the sketch's plane and does not count.
QString sketchProjectionPosition(SketchController& c) {
  QString position;
  for (const sketch::ProjectionData& p : c.model().projections) {
    if (!p.linked || !p.topo || p.automatic) {
      continue;
    }
    if (p.position.isEmpty() || (!position.isEmpty() && p.position != position)) {
      return QString();
    }
    position = p.position;
  }
  if (position.isEmpty()) {
    return QString();
  }
  const cmd::Choices saved = cmd::savedPositionChoices(c.host());
  const bool kept = std::any_of(saved.begin(), saved.end(),
                                [&position](const auto& choice) { return choice.first == position; });
  return kept ? position : QString();
}

// Project's pick in the saved Position the sketch's projections are seen in
// (mitcad#3928, sketchProjectionPosition): another component's edge, face,
// vertex or whole body picked where its occurrence shows it is seen there too, linked,
// as Project with Options… makes it with that Position chosen. The
// sketch's own component's geometry stays As Shown.
void inSketchPosition(QJsonObject& cmd, SketchController& c, const QString& position, const SelectionItem& item) {
  if (position.isEmpty() || !seenInPosition(item) || cmd.contains(QStringLiteral("assembly_link")) ||
      item.occurrence == c.host().sketchOccurrence(c.uid())) {
    return;
  }
  cmd.insert(QStringLiteral("position"), position);
  cmd.insert(QStringLiteral("linked"), true);
  cmd.remove(QStringLiteral("keep_source"));
}

// "intersection curve F4" (logs), as other sketches' geometry is named.
QString projectedName(const SelectionItem& item) {
  return isFeatureCurve(item) ? QStringLiteral("intersection curve %1").arg(item.owner) : item.logDescription();
}

// Project's source picks (mitcad#3238: construction axes and points too,
// an axis giving a guide line, a point its place on the plane): what
// Project and Project with Options… take alike. An open edge of a surface
// body too (mitcad#4138), picked as that single edge, never its whole
// opening.
// A double-click on another sketch's curve in Project's Geometry
// (mitcad#5278): the smallest closed loop the curve bounds in its own
// sketch (the model's `sketch_loop`), else its open chain through points
// where exactly two curves meet, as a double-click selects them in the
// edited sketch (SketchController::selectChainAt, sketch::doubleClickChain);
// only curves of the clicked one's kind, construction or normal. An axis, a
// text's, an offset's or a pattern's curve, or a 3D sketch's, brings
// nothing: the double-click keeps the curve alone. Nullopt for anything
// else (the edited sketch's own curves, body edges, faces, points): two
// clicks as before.
std::optional<InputDef::DoubleClickPicks> projectDoubleClickPicks(const SketchController& c,
                                                                  const SelectionItem& item,
                                                                  const CommandContext& context) {
  if (item.kind != SelectKind::SketchCurve || item.owner.isEmpty() || item.owner == c.uid()) {
    return std::nullopt;
  }
  InputDef::DoubleClickPicks picks;
  const QString of = QStringLiteral(" of %1").arg(item.owner);
  picks.words = QStringLiteral("%1%2 alone").arg(item.name, of);
  sketch::SketchModel model;
  try {
    if (!model.load(context.queryObject({{QStringLiteral("query"), QStringLiteral("sketch")},
                                         {QStringLiteral("uid"), item.owner}}))) {
      return picks;
    }
  } catch (const std::exception&) {
    return picks; // a 3D sketch's curve, or gone
  }
  const sketch::CurveData* clicked = model.curve(item.name);
  if (clicked == nullptr || !model.axisOf(item.name).isEmpty() || model.text(item.name) != nullptr ||
      model.offsetOf(item.name) != nullptr || model.patternOf(item.name) != nullptr) {
    return picks;
  }
  QStringList loop;
  try {
    const QJsonObject answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("sketch_loop")},
                                                    {QStringLiteral("sketch"), item.owner},
                                                    {QStringLiteral("curve"), item.name}});
    for (const QJsonValue& value : answer.value(QStringLiteral("curves")).toArray()) {
      if (model.curve(value.toString()) != nullptr) {
        loop << value.toString();
      }
    }
  } catch (const std::exception& failure) {
    // The open chain then.
    qDebug().noquote() << QStringLiteral("sketch_loop of %1%2: %3")
                              .arg(item.name, of, logname::text(QString::fromUtf8(failure.what())));
  }
  QStringList named;
  for (const QString& id : sketch::doubleClickChain(model, item.name, loop)) {
    const sketch::CurveData* curve = model.curve(id);
    if (curve == nullptr || curve->construction != clicked->construction) {
      continue;
    }
    named << id;
    if (id == item.name) {
      continue;
    }
    SelectionItem member = item;
    member.name = id;
    member.geometry = curve->type;
    member.at = std::nullopt;
    picks.items.append(member);
  }
  if (!named.contains(item.name)) {
    named << item.name;
  }
  // "loop c3, c6, c8, c10 of F1": the curves by their numbers, as the
  // edited sketch's "Double-click on c3: loop …" line.
  std::sort(named.begin(), named.end(),
            [](const QString& a, const QString& b) { return a.mid(1).toInt() < b.mid(1).toInt(); });
  picks.words = QStringLiteral("%1 %2%3")
                    .arg(loop.isEmpty() ? QStringLiteral("chain") : QStringLiteral("loop"),
                         named.join(QStringLiteral(", ")), of);
  return picks;
}

InputDef projectSourcesInput(SketchController& c) {
  return selectionInput(QStringLiteral("geometry"), QObject::tr("Geometry"),
                        SelectKind::Edge | SelectKind::Face | SelectKind::Vertex | SelectKind::Body |
                            SelectKind::SketchCurve | SelectKind::SketchPoint | SelectKind::Sketch |
                            SelectKind::Feature | SelectKind::Axis | SelectKind::Point,
                        1, 0)
      .withAccepts([&c](const SelectionItem& item) {
        // A drawing sketch projects the edges its view shows (mitcad#6318),
        // on a model space view its drafted lines (mitcad#6831).
        if (c.commandTarget().isDrawingSketch()) {
          return item.kind == SelectKind::Edge && !isOpeningEdge(item);
        }
        return projectionSourceAccepted(item, c.uid());
      })
      .withFreeEdges()
      .withDoubleClickPicks([&c](const SelectionItem& item, const CommandContext& context) {
        return projectDoubleClickPicks(c, item, context);
      });
}

// An open edge of a surface body (an edge of one face only, which has no
// name) as the model keeps it (mitcad#4138): its body, its opening and its
// point, `{"body", "free_edges": {"opening", "at": [[x, y, z]]}}`, the form
// of a Blend Curve's free edge end. A whole opening has no point: the model
// refuses it in words.
QJsonObject projectedFreeEdge(const SelectionItem& item) {
  QJsonObject entry{{QStringLiteral("opening"), openingOf(item)}};
  if (const auto at = freeEdgePoint(item)) {
    entry.insert(QStringLiteral("at"), QJsonArray{QJsonArray{(*at)[0], (*at)[1], (*at)[2]}});
  }
  return {{QStringLiteral("body"), item.owner}, {QStringLiteral("free_edges"), entry}};
}

// One pick's `sketch.project`, linked as `linked` says; unlinked, its source
// remembered (`keep_source`, mitcad#3836), so that Projection Link can link
// it later. `assemblyLink`: Link to Assembly checked (mitcad#3496).
// `construction`: its new curves are construction geometry (Project's
// Geometry Type, mitcad#4700; Project with Options…'s Construction (X)
// mode, mitcad#2786).
QJsonObject projectPickCommand(SketchController& c, const SelectionItem& item, bool linked, bool assemblyLink,
                               bool construction) {
  QJsonObject cmd = base(c, "sketch.project");
  // Linked to the assembly's file (mitcad#3496): only a body's edge,
  // face or vertex of the assembly around the design edited in place; an
  // open edge, which has no name, is not kept in the assembly's file.
  if (assemblyLink && fromAssembly(c, item) && !isOpeningEdge(item)) {
    cmd.insert(QStringLiteral("assembly_link"), true);
  }
  if (isOpeningEdge(item)) {
    // An open edge of a surface body (mitcad#4138): by its opening and its
    // point, the body with it.
    cmd.insert(QStringLiteral("source"), projectedFreeEdge(item));
  } else if (isFeatureCurve(item)) {
    // An Intersection Curve's curve (mitcad#1417), its ends with it.
    cmd.insert(QStringLiteral("source"), QJsonObject{{QStringLiteral("feature"), item.owner}});
  } else if (isDatumSource(item)) {
    // A construction axis or point (mitcad#3238): {"datum": "F5"}, or
    // an origin datum's id ("z", "origin").
    cmd.insert(QStringLiteral("source"), QJsonObject{{QStringLiteral("datum"), item.owner}});
  } else if (projectsSketchGeometry(item)) {
    // {"sketch": "F5", "curve": "c3"}, {"sketch": "F5", "point":
    // "p2"} or a whole sketch, {"sketch": "F5"}.
    cmd.insert(QStringLiteral("source"), item.reference());
  } else {
    // A whole body (mitcad#8213) has no source: its outline seen along the
    // sketch's normal.
    if (item.kind != SelectKind::Body) {
      cmd.insert(QStringLiteral("source"), item.name);
    }
    cmd.insert(QStringLiteral("body"), item.owner);
  }
  cmd.insert(QStringLiteral("linked"), linked);
  if (!linked) {
    cmd.insert(QStringLiteral("keep_source"), true);
  }
  // Construction geometry (mitcad#2786; the caller's type, mitcad#4700):
  // the new curves are guides that bound no profile. Left out for normal
  // geometry, as before.
  if (construction) {
    cmd.insert(QStringLiteral("construction"), true);
  }
  // Where it was picked: another component's geometry comes through
  // a link (mitcad#100).
  cmd.insert(QStringLiteral("occurrence"), item.occurrence);
  return cmd;
}

// A pick of another component, linked, of Project and Intersect, which
// apply it at once: when a feature after the sketch moves it relative to
// the sketch's component (a joint made later), the model projects it where
// it is shown, without the link, and says so (mitcad#6140). The panels with
// options ask for the link themselves and show the model's refusal.
void unlinkIfMoved(QJsonObject& cmd, SketchController& c, const SelectionItem& item) {
  if (cmd.value(QStringLiteral("linked")).toBool() && item.occurrence != c.host().sketchOccurrence(c.uid())) {
    cmd.insert(QStringLiteral("unlink_if_moved"), true);
  }
}

// One edge of the view projected into the drawing sketch open on the sheet
// (mitcad#6318): the drawing's own command, whose projection follows the
// view; on a model space view the drafted line, arc or circle picked
// (mitcad#6831).
QJsonObject projectInDrawing(SketchController& c, const SelectionItem& item) {
  QJsonObject edit{{QStringLiteral("op"), QStringLiteral("project")}};
  const QJsonObject drafted = draftedCurveOf(item);
  if (!drafted.isEmpty()) {
    edit.insert(QStringLiteral("drafted"), drafted);
  } else {
    QJsonObject pick{{QStringLiteral("body"), item.owner}, {QStringLiteral("edge"), item.name}};
    if (!item.occurrence.isEmpty()) {
      pick.insert(QStringLiteral("occurrence"), item.occurrence);
    }
    edit.insert(QStringLiteral("pick"), pick);
  }
  QJsonObject cmd = c.commandTarget().drawingSketch();
  cmd.insert(QStringLiteral("cmd"), QStringLiteral("edit_drawing_sketch"));
  cmd.insert(QStringLiteral("edits"), QJsonArray{edit});
  return cmd;
}

// Project's and Project with Options…'s log line, `construction` as
// projectPickCommand takes it.
QString projectedDescription(const Selection& items, bool construction) {
  // Other sketches' geometry and Intersection Curves by name (mitcad#904,
  // mitcad#1417).
  QStringList sketched;
  for (const SelectionItem& item : items) {
    if (projectsSketchGeometry(item) || isFeatureCurve(item) || isDatumSource(item)) {
      sketched << projectedName(item);
    }
  }
  return QStringLiteral("Projected %1 item(s)").arg(items.size()) +
         (construction ? QStringLiteral(" as construction geometry") : QString()) +
         (sketched.isEmpty() ? QString() : QStringLiteral(": ") + sketched.join(QStringLiteral(", ")));
}

// What takes back one pick of Project (mitcad#3836): a `sketch.remove` of
// the curves and loose points its `sketch.project` made, without those the
// picks still applied reused (a face's outline picked after one of its
// edges keeps that edge's line and its end points). Points a removed curve
// ends on go with it when nothing else uses them.
QJsonArray projectTakeBack(SketchController& c, const QJsonArray& answers, const QVector<QJsonArray>& kept) {
  QSet<QString> reused;
  for (const QJsonArray& other : kept) {
    for (const QJsonValue& answer : other) {
      for (const QJsonValue& id : answer.toObject().value(QStringLiteral("reused")).toArray()) {
        reused.insert(id.toString());
      }
    }
  }
  QSet<QString> made;
  for (const QJsonValue& answer : answers) {
    for (const QJsonValue& id : answer.toObject().value(QStringLiteral("entities")).toArray()) {
      made.insert(id.toString());
    }
  }
  // The points the curves it made end on: they go with those curves.
  QSet<QString> ends;
  for (const QString& id : made) {
    if (const sketch::CurveData* curve = c.commandTarget().model().curve(id)) {
      for (const QString& point : curve->points) {
        ends.insert(point);
      }
    }
  }
  QJsonArray items;
  for (const QString& id : made) {
    if (reused.contains(id) || (id.startsWith(QLatin1Char('p')) && ends.contains(id))) {
      continue;
    }
    // Gone already (deleted by hand meanwhile): nothing to take back.
    const sketch::SketchModel& model = c.commandTarget().model();
    if (id.startsWith(QLatin1Char('c')) ? model.curve(id) == nullptr : model.point(id) == nullptr) {
      continue;
    }
    items.append(id);
  }
  if (items.isEmpty()) {
    return {};
  }
  QJsonObject cmd = base(c, "sketch.remove");
  cmd.insert(QStringLiteral("items"), items);
  return {cmd};
}

// Project (mitcad#3836, GitHub mitcad/Mitcad#1337): each valid source pick
// goes into the sketch at once, its own undo step, and Project stays on for
// the next; picked again in the same run, what that pick added goes again
// (projectTakeBack). Projection Link as Preferences › Sketch's "Link
// projected geometry by default" says; unlinked, the source is remembered
// for the geometry's Projection Link. In a sketch whose projections of other
// components are seen in a saved Position, another component's pick is seen
// there too (mitcad#3928, inSketchPosition). Its card lists the picks, with Close;
// Esc, a plain right-click and another sketch command end it, keeping what
// was added. The same picks, filters and model command as Project with
// Options… (addProjectWithOptions), which previews them as a batch.
//
// Above the picks (mitcad#4700, GitHub mitcad/Mitcad#1617 and #1618):
// Project the Face's Edges into a Sketch on a Face, which is Preferences ›
// Sketch's setting itself (saved at once, the two in step through
// SketchPreferenceNotifier::projectFaceChanged), and Geometry Type (Normal
// or Construction), the type of the next picks, saved
// (sketch::projectAsConstruction) for the next Project and for the face's
// outline of the next sketch on a planar face. Neither changes the sketch,
// so neither is an undo step, and picks made already keep their type.
// Project starts with the saved type, or Construction while the
// Construction (X) mode is on. X while Project runs (nothing of the sketch
// selected) turns Project's type over for this run, not saved, and sets
// the mode to it (followConstructionKey); the panel's Geometry Type leaves
// the mode as it is.
const QString kProjectFace = QStringLiteral("project_face");
const QString kProjectGeometryType = QStringLiteral("geometry_type");
const QString kProjectNormal = QStringLiteral("normal");
const QString kProjectConstruction = QStringLiteral("construction");

// What Project's Geometry Type is in the open run, kept for the reaction
// to Construction (X), which comes from the sketch and not from the panel.
struct ProjectGeometryType {
  bool construction = false;
  // The type X chose, while its change is on its way to the panel: that
  // change is for this run only and is not saved.
  QString byKey;
  // Setting the sketch's mode to the type X chose: no second reaction.
  bool following = false;
};

void addProject(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.project", QObject::tr("Project"), projectionicons::kProject,
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.appliesEachPick = true;
  def.closeOnly = true;
  def.shortcut = QKeySequence(Qt::Key_P);
  def.tooltip = QObject::tr("Each picked body, face, edge, vertex, curve, axis or point is projected at once");
  def.keywords = {QStringLiteral("include"), QStringLiteral("reference"), QStringLiteral("construction"),
                  QStringLiteral("axis"), QStringLiteral("point"), QStringLiteral("silhouette"),
                  QStringLiteral("outline")};
  auto type = std::make_shared<ProjectGeometryType>();
  // The preference itself (mitcad#4700): read as the panel opens, saved as
  // it changes; its settings button opens it in Preferences.
  InputDef projectFace =
      checkInput(kProjectFace, QObject::tr("Project the Face's Edges into a Sketch on a Face"), true)
          .withTooltip(QObject::tr("The next sketch on a planar face starts with the face's outline; also in "
                                   "Preferences"))
          .withWrappedTextBeside()
          .withPreferenceLink(QLatin1String(kProjectFaceLink))
          .withoutMakeDefault()
          .withoutRepeat()
          .withOnChange([](CommandState& s, const CommandContext&) {
            const bool on = s.checked(kProjectFace);
            if (on != sketch::projectFaceOnCreate()) {
              sketch::saveProjectFaceOnCreate(on);
              qDebug().noquote() << QStringLiteral("Project: project the face's edges into a sketch on a face %1 (saved)")
                                        .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
            }
          });
  projectFace.defaultCheckedNow = [] { return sketch::projectFaceOnCreate(); };
  projectFace.visible = inDesignSketch(c);
  def.inputs = {
      projectFace,
      // The same words as Offset's (docs/ui-conventions.md, Sketches); the
      // type of the next picks, saved, and of the next face sketch's outline.
      choiceInput(kProjectGeometryType, QObject::tr("Geometry Type"),
                  {{kProjectNormal, QStringLiteral("Normal")}, {kProjectConstruction, QStringLiteral("Construction")}},
                  kProjectNormal)
          .withTooltip(QObject::tr("The type of the next picks and of a new face sketch's outline; Construction bounds "
                                   "no profile"))
          .withVisible(inDesignSketch(c))
          .withoutMakeDefault()
          .withoutRepeat()
          .withOnChange([type](CommandState& s, const CommandContext&) {
            const QString chosen = s.choice(kProjectGeometryType);
            type->construction = chosen == kProjectConstruction;
            const QString shown = type->construction ? QStringLiteral("Construction") : QStringLiteral("Normal");
            if (!type->byKey.isEmpty() && type->byKey == chosen) {
              type->byKey.clear();
              qDebug().noquote() << QStringLiteral("Project Geometry Type %1 by Construction (X), this run only")
                                        .arg(shown);
              return;
            }
            type->byKey.clear();
            sketch::saveProjectAsConstruction(type->construction);
            qDebug().noquote() << QStringLiteral("Project Geometry Type %1 saved").arg(shown);
          }),
      projectSourcesInput(c),
  };
  def.init = [&c, type](CommandState& s, const CommandContext&) {
    const bool saved = sketch::projectAsConstruction();
    type->construction = saved || c.construction();
    type->byKey.clear();
    s.setChoice(kProjectGeometryType, type->construction ? kProjectConstruction : kProjectNormal);
    qDebug().noquote() << QStringLiteral("Project starts with Geometry Type %1 (%2)")
                              .arg(type->construction ? QStringLiteral("Construction") : QStringLiteral("Normal"),
                                   c.construction() && !saved ? QStringLiteral("Construction (X) on")
                                                              : QStringLiteral("saved"));
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    QJsonArray commands;
    if (c.commandTarget().isDrawingSketch()) {
      for (const SelectionItem& item : s.items(QStringLiteral("geometry"))) {
        commands.append(projectInDrawing(c, item));
      }
      return Built::of(QJsonObject{{QStringLiteral("commands"), commands}});
    }
    const QString position = sketchProjectionPosition(c);
    const bool construction = s.choice(kProjectGeometryType) == kProjectConstruction;
    for (const SelectionItem& item : s.items(QStringLiteral("geometry"))) {
      QJsonObject cmd = projectPickCommand(c, item, sketch::linkProjectionsByDefault(), false, construction);
      unlinkIfMoved(cmd, c, item);
      inSketchPosition(cmd, c, position, item);
      commands.append(cmd);
    }
    return Built::of(QJsonObject{{QStringLiteral("commands"), commands}});
  };
  def.takeBackPick = [&c](const QJsonArray& answers, const QVector<QJsonArray>& kept, const CommandContext&) {
    return projectTakeBack(c, answers, kept);
  };
  def.describe = [&c](const CommandState& s, const CommandContext&) {
    return projectedDescription(s.items(QStringLiteral("geometry")),
                                s.choice(kProjectGeometryType) == kProjectConstruction &&
                                    !c.commandTarget().isDrawingSketch());
  };
  registry.add(def);
  // Construction (X) while Project runs (mitcad#4700): with nothing of the
  // sketch selected X changes the sketch's mode (SketchController::
  // toggleConstruction, as before); Project's type turns over with it, for
  // this run, and the mode is set to that type, which the panel's own
  // Geometry Type may have made differ from it. Nothing while Project is
  // not running (chooseInCommand refuses).
  QObject::connect(&c, &SketchController::constructionModeChanged, &c, [&c, &registry, type] {
    if (type->following) {
      return;
    }
    auto* host = dynamic_cast<DocumentHost*>(&c.host());
    if (host == nullptr) {
      return;
    }
    const bool next = !type->construction;
    type->byKey = next ? kProjectConstruction : kProjectNormal;
    if (!host->chooseInCommand(QStringLiteral("sketch.project"), kProjectGeometryType, type->byKey)) {
      type->byKey.clear();
      return;
    }
    if (c.construction() != next) {
      type->following = true;
      c.setConstruction(next);
      type->following = false;
    }
    c.host().showHint(projectConstructionHint(registry, next));
  });
  // Preferences › Sketch's box changed, or an import set it: an open
  // Project's box shows it.
  QObject::connect(&sketch::SketchPreferenceNotifier::instance(), &sketch::SketchPreferenceNotifier::projectFaceChanged,
                   &c, [&c](bool on) {
                     if (auto* host = dynamic_cast<DocumentHost*>(&c.host())) {
                       host->chooseInCommand(QStringLiteral("sketch.project"), kProjectFace,
                                             on ? QStringLiteral("true") : QStringLiteral("false"));
                     }
                   });
}

// Project with Options… (mitcad#3836; Project's panel before it): the picks
// previewed as one batch, OK adding them as one undo step, with Projection
// Link for this time (it starts as Preferences › Sketch says), Link to
// Assembly and the saved Position.
void addProjectWithOptions(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.project_with_options", QObject::tr("Project with Options…"),
                                 projectionicons::kProject, CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Projects the picks together, previewed, with Projection Link and other options");
  def.keywords = {QStringLiteral("include"), QStringLiteral("reference"), QStringLiteral("construction"),
                  QStringLiteral("axis"), QStringLiteral("point"), QStringLiteral("project"),
                  QStringLiteral("link"), QStringLiteral("options"), QStringLiteral("silhouette"),
                  QStringLiteral("outline")};
  InputDef linked = checkInput(QStringLiteral("linked"), QObject::tr("Projection Link"), true)
                        .withTooltip(QObject::tr("The projection follows its source when the design changes"));
  linked.defaultCheckedNow = [] { return sketch::linkProjectionsByDefault(); };
  def.inputs = {
      projectSourcesInput(c),
      linked,
      // While the design is edited in place (mitcad#3496): geometry picked
      // from the assembly is fixed where it is unless this is checked; then
      // it stays linked to the assembly's file.
      checkInput(QStringLiteral("assembly_link"), QObject::tr("Link to Assembly"), false)
          .withTooltip(QObject::tr("Geometry from the assembly stays linked to the assembly's file"))
          .withVisible([&c](const CommandState& s) {
            return std::any_of(s.items(QStringLiteral("geometry")).begin(), s.items(QStringLiteral("geometry")).end(),
                               [&c](const SelectionItem& item) { return fromAssembly(c, item); });
          }),
      // Beside the source picks (mitcad#3395): another component's geometry
      // seen in a saved Position of the assembly.
      positionInput(c),
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    QJsonArray commands;
    for (const SelectionItem& item : s.items(QStringLiteral("geometry"))) {
      // The Construction (X) mode (mitcad#2786), as before mitcad#4700.
      QJsonObject cmd = projectPickCommand(c, item, s.checked(QStringLiteral("linked")),
                                           s.checked(QStringLiteral("assembly_link")), c.construction());
      // In the saved Position chosen (mitcad#3395); not with Link to
      // Assembly. Seen there, it is linked.
      if (!cmd.contains(QStringLiteral("assembly_link"))) {
        inPosition(cmd, s, item);
        if (cmd.value(QStringLiteral("linked")).toBool()) {
          cmd.remove(QStringLiteral("keep_source"));
        }
      }
      commands.append(cmd);
    }
    return Built::of(QJsonObject{{QStringLiteral("commands"), commands}});
  };
  def.describe = [&c](const CommandState& s, const CommandContext&) {
    return projectedDescription(s.items(QStringLiteral("geometry")), c.construction());
  };
  registry.add(def);
}

// Intersect's source picks (mitcad#736): bodies, faces and edges, curves
// and points of earlier sketches or a whole sketch picked in the browser
// (mitcad#1031), Intersection Curves (mitcad#1417), construction planes and
// axes (mitcad#3238); the edited sketch's own never. What Intersect and
// Intersect with Options… take alike (mitcad#4128).
InputDef intersectSourcesInput(SketchController& c) {
  return selectionInput(QStringLiteral("geometry"), QObject::tr("Geometry"),
                        SelectKind::Body | SelectKind::Face | SelectKind::Edge | SelectKind::SketchCurve |
                            SelectKind::SketchPoint | SelectKind::Sketch | SelectKind::Feature | SelectKind::Plane |
                            SelectKind::Axis,
                        1, 0)
      .withAccepts([&c](const SelectionItem& item) { return projectionSourceAccepted(item, c.uid()); });
}

// One pick's `sketch.project` with `section`: where the sketch's plane cuts
// a face or a whole body (a body without a `source`), crosses an edge, an
// Intersection Curve or another sketch's curves, or meets a construction
// plane or axis. Linked as `linked` says; unlinked with `keep_source`, as
// Project's pick (mitcad#4128), which the model keeps for no section
// today: its curves are then fixed references. Another component's
// geometry through its occurrence.
QJsonObject intersectPickCommand(SketchController& c, const SelectionItem& item, bool linked) {
  QJsonObject cmd = base(c, "sketch.project");
  if (isFeatureCurve(item)) {
    // Where the plane crosses an Intersection Curve (mitcad#1417).
    cmd.insert(QStringLiteral("source"), QJsonObject{{QStringLiteral("feature"), item.owner}});
  } else if (isDatumSource(item)) {
    // A construction plane or axis (mitcad#3238): the line or point
    // where it crosses the sketch's plane.
    cmd.insert(QStringLiteral("source"), QJsonObject{{QStringLiteral("datum"), item.owner}});
  } else if (projectsSketchGeometry(item)) {
    // Another sketch's curve or point, or all its curves: where the
    // plane crosses them, no body.
    cmd.insert(QStringLiteral("source"), item.reference());
  } else {
    // A whole body: every face the plane cuts.
    if (item.kind != SelectKind::Body) {
      cmd.insert(QStringLiteral("source"), item.name);
    }
    cmd.insert(QStringLiteral("body"), item.owner);
  }
  cmd.insert(QStringLiteral("linked"), linked);
  if (!linked) {
    cmd.insert(QStringLiteral("keep_source"), true);
  }
  cmd.insert(QStringLiteral("section"), true);
  cmd.insert(QStringLiteral("occurrence"), item.occurrence);
  return cmd;
}

// Intersect's and Intersect with Options…'s log line: other sketches'
// geometry and Intersection Curves by name, as Project's log (mitcad#1031,
// mitcad#1417).
QString intersectedDescription(const Selection& items) {
  QStringList sketched;
  for (const SelectionItem& item : items) {
    if (projectsSketchGeometry(item) || isFeatureCurve(item) || isDatumSource(item)) {
      sketched << projectedName(item);
    }
  }
  return QStringLiteral("Intersected %1 item(s)").arg(items.size()) +
         (sketched.isEmpty() ? QString() : QStringLiteral(": ") + sketched.join(QStringLiteral(", ")));
}

// Intersect (mitcad#736; each pick at once since mitcad#4128, GitHub
// mitcad/Mitcad#1416): where the sketch's plane cuts the picked faces and
// whole bodies (section curves), and the points where it crosses the picked
// edges, curves of earlier sketches (the model's section of a sketch's
// curves, mitcad#998) and Intersection Curves; a construction plane gives a
// guide line where it crosses the sketch's plane, a construction axis the
// point where it crosses it (mitcad#3238). As Project (mitcad#3836): each
// valid pick goes into the sketch at once, its `sketch.project` with
// `section` one undo step, and Intersect stays on for the next; picked
// again in the same run, what that pick added goes again (projectTakeBack,
// with the model's `reused`). A pick the plane does not reach, or a plane
// parallel to the sketch's, is not taken, the model's words shown.
// Projection Link as Preferences › Sketch's "Link projected geometry by
// default" says; another component's pick in the saved Position the
// sketch's projections are seen in (inSketchPosition, a whole body too).
// Its card lists the picks, with Close; Esc, a plain right-click and
// another sketch command end it, keeping what was added. The same picks,
// filters and model command as Intersect with Options…
// (addIntersectWithOptions), which previews them as a batch.
void addIntersect(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.intersect", QObject::tr("Intersect"), "sketch-intersect", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.appliesEachPick = true;
  def.closeOnly = true;
  def.tooltip = QObject::tr("Each picked body, face, edge, curve, plane or axis is intersected at once");
  def.keywords = {QStringLiteral("section"), QStringLiteral("cut"), QStringLiteral("reference"),
                  QStringLiteral("project"), QStringLiteral("construction"), QStringLiteral("plane")};
  def.inputs = {intersectSourcesInput(c)};
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    QJsonArray commands;
    const QString position = sketchProjectionPosition(c);
    for (const SelectionItem& item : s.items(QStringLiteral("geometry"))) {
      QJsonObject cmd = intersectPickCommand(c, item, sketch::linkProjectionsByDefault());
      unlinkIfMoved(cmd, c, item);
      inSketchPosition(cmd, c, position, item);
      commands.append(cmd);
    }
    return Built::of(QJsonObject{{QStringLiteral("commands"), commands}});
  };
  def.takeBackPick = [&c](const QJsonArray& answers, const QVector<QJsonArray>& kept, const CommandContext&) {
    return projectTakeBack(c, answers, kept);
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    return intersectedDescription(s.items(QStringLiteral("geometry")));
  };
  registry.add(def);
}

// Intersect with Options… (mitcad#4128; Intersect's panel before it): the
// picks previewed as one batch, OK adding them as one undo step, with
// Projection Link (checked) and the saved Position (mitcad#3395). A pick
// the plane does not reach, or a plane parallel to the sketch's, fails the
// preview with the model's reason in the panel.
void addIntersectWithOptions(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.intersect_with_options", QObject::tr("Intersect with Options…"),
                                 "sketch-intersect", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Intersects the picks together, previewed, with Projection Link and Position");
  def.keywords = {QStringLiteral("section"), QStringLiteral("cut"), QStringLiteral("reference"),
                  QStringLiteral("project"), QStringLiteral("construction"), QStringLiteral("plane"),
                  QStringLiteral("link"), QStringLiteral("options")};
  def.inputs = {
      intersectSourcesInput(c),
      checkInput(QStringLiteral("linked"), QObject::tr("Projection Link"), true)
          .withTooltip(QObject::tr("The curves follow the design when it changes")),
      // Another component's geometry cut where a saved Position has it
      // (mitcad#3395).
      positionInput(c),
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    QJsonArray commands;
    for (const SelectionItem& item : s.items(QStringLiteral("geometry"))) {
      // As the panel always made it: no source kept for an unlinked one.
      QJsonObject cmd = intersectPickCommand(c, item, s.checked(QStringLiteral("linked")));
      cmd.remove(QStringLiteral("keep_source"));
      // In the saved Position chosen (mitcad#3395).
      inPosition(cmd, s, item);
      commands.append(cmd);
    }
    return Built::of(QJsonObject{{QStringLiteral("commands"), commands}});
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    return intersectedDescription(s.items(QStringLiteral("geometry")));
  };
  registry.add(def);
}

// Clean Up Projections (mitcad#232): projected curves the same as another,
// and lines on or overlapping another, removed with what refers to them
// moved to the kept curve. The preview lists what it removes and what
// changes (the command's warnings); OK keeps it as one undo step.
void addCleanUpProjections(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.clean_up_projections", QObject::tr("Clean Up Projections"),
                                 projectionicons::kCleanUpProjections, CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Removes repeated projected curves and projected lines lying on another");
  def.keywords = {QStringLiteral("duplicate"), QStringLiteral("overlapping"), QStringLiteral("merge")};
  def.inputs = {
      checkInput(QStringLiteral("merge"), QObject::tr("Merge Overlapping Lines"), true)
          .withTooltip(QObject::tr("Also merges overlapping projected and unlinked lines")),
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    QJsonObject cmd = base(c, "sketch.clean_up_projections");
    cmd.insert(QStringLiteral("merge"), s.checked(QStringLiteral("merge")));
    return Built::of(cmd);
  };
  def.describe = [](const CommandState&, const CommandContext&) {
    return QStringLiteral("Cleaned up projections");
  };
  registry.add(def);
}

// Clean Up Stale Projections (mitcad#252): projected curves that no longer
// match their source removed when nothing uses them, stale lines trimmed to
// the regions later features use, and the projections that still do not
// follow unlinked. The preview shows the result with the removed curves and
// the pieces trimmed off drawn dashed in the remove colour and the trimmed
// lines highlighted, and lists what it removes, trims, unlinks and keeps
// (the command's warnings); OK keeps it as one undo step. The Sketch
// Palette offers it under a warning about such projections.
void addCleanUpStaleProjections(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.clean_up_stale_projections", QObject::tr("Clean Up Stale Projections"),
                                 projectionicons::kCleanUpStaleProjections, CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Removes, trims or unlinks projected curves that no longer match their source");
  def.keywords = {QStringLiteral("stale"), QStringLiteral("outdated"), QStringLiteral("unlink")};
  def.build = [&c](const CommandState&, const CommandContext&) -> Built {
    return Built::of(base(c, "sketch.clean_up_stale_projections"));
  };
  // The view shows what goes and what is trimmed while the preview lasts.
  def.sketchPreviewShown = [&c](const QJsonObject& answer) { c.setStalePreview(answer); };
  def.describe = [](const CommandState&, const CommandContext&) {
    return QStringLiteral("Cleaned up stale projections");
  };
  registry.add(def);
}

// The edges that could take the place of the sketch's lost projections'
// sources (mitcad#1794), as Project Again lists them: kept in its state when
// it starts, since its preview applies the command and the sketch then has
// none.
const QString kSuccessors = QStringLiteral("successors");

QJsonArray successorRows(const CommandState& state) {
  return state.object(kSuccessors).value(QStringLiteral("rows")).toArray();
}

// One of them as a row in words (mitcad#1794): its number, its kind, its
// length and an arc's or circle's radius, in the design's unit; never its
// name, which is the model's.
QString successorRow(int index, const QJsonObject& row, const QString& unit) {
  const QString type = row.value(QStringLiteral("type")).toString();
  const QString kind = type == QStringLiteral("line")     ? QObject::tr("Line")
                       : type == QStringLiteral("arc")    ? QObject::tr("Arc")
                       : type == QStringLiteral("circle") ? QObject::tr("Circle")
                                                          : QObject::tr("Edge");
  const bool round = type == QStringLiteral("arc") || type == QStringLiteral("circle");
  return QStringList{QString::number(index + 1), kind,
                     lengthInUnit(row.value(QStringLiteral("length")).toDouble(), unit),
                     round ? lengthInUnit(row.value(QStringLiteral("radius")).toDouble(), unit) : QString()}
      .join(QLatin1Char('\t'));
}

// Project Again (mitcad#1303): the linked projections that no longer follow
// their sources (their curves kept their last geometry, or some found
// nothing like them) projected anew from their sources, the constraints and
// dimensions on the old curves carried over to the new ones where they map;
// what does not map stays on the old curves, kept as construction
// references, and the preview lists it (the command's warnings). OK keeps it
// as one undo step. The Sketch Palette offers it under the warning, beside
// Clean Up Stale Projections, and so do the sketch's context menus.
// A projection whose source edge is gone, with edges on its curve that could
// have taken its place (mitcad#1794): the panel lists them as rows in words,
// the edge painted while the pointer is over its row, the first chosen; the
// chosen one becomes the projection's source (`successor`).
void addProjectAgain(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.project_again", QObject::tr("Project Again"),
                                 projectionicons::kProjectAgain, CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Projects again what no longer follows, keeping its constraints");
  def.keywords = {QStringLiteral("reproject"), QStringLiteral("repair"), QStringLiteral("stale"),
                  QStringLiteral("follow")};
  const auto hasRows = [](const CommandState& state) { return !successorRows(state).isEmpty(); };
  def.inputs = {
      choiceInput(QStringLiteral("successor"), QObject::tr("Edge to Follow"), {}, QString())
          .withChoiceColumns({QObject::tr("Edge"), QObject::tr("Kind"), QObject::tr("Length"), QObject::tr("Radius")})
          .withChoices([&c](const CommandState& state) {
            QVector<QPair<QString, QString>> rows;
            const QJsonArray listed = successorRows(state);
            for (int i = 0; i < listed.size(); ++i) {
              rows.append({QString::number(i), successorRow(i, listed.at(i).toObject(), c.lengthUnit())});
            }
            return rows;
          })
          .withChoicePlaces([](const CommandState& state, const QString& value) {
            // The edge where the body has it (another component's where its
            // occurrence puts it).
            bool ok = false;
            const int index = value.toInt(&ok);
            const QJsonArray listed = successorRows(state);
            if (!ok || index < 0 || index >= listed.size()) {
              return QJsonArray();
            }
            const QJsonObject row = listed.at(index).toObject();
            QJsonObject place{{QStringLiteral("kind"), QStringLiteral("edge")},
                              {QStringLiteral("name"), row.value(QStringLiteral("edge"))}};
            for (const char* field : {"body", "occurrence"}) {
              const QString text = row.value(QLatin1String(field)).toString();
              if (!text.isEmpty()) {
                place.insert(QLatin1String(field), text);
              }
            }
            return QJsonArray{place};
          })
          .withVisible(hasRows)
          .withTooltip(
              QObject::tr("The edge on the curve that takes the place of the gone source; the pointer over "
                          "a row shows it")),
  };
  def.init = [&c](CommandState& s, const CommandContext&) {
    QJsonArray rows;
    for (const sketch::SuccessorData& found : c.model().successors()) {
      rows.append(QJsonObject{{QStringLiteral("edge"), found.edge},
                              {QStringLiteral("type"), found.type},
                              {QStringLiteral("length"), found.length},
                              {QStringLiteral("radius"), found.radius},
                              {QStringLiteral("body"), found.body},
                              {QStringLiteral("occurrence"), found.occurrence}});
    }
    s.setObject(kSuccessors, QJsonObject{{QStringLiteral("rows"), rows}});
    s.setChoice(QStringLiteral("successor"), rows.isEmpty() ? QString() : QStringLiteral("0"));
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    QJsonObject cmd = base(c, "sketch.project_again");
    // The edge chosen to take a lost source's place (mitcad#1794).
    bool ok = false;
    const int chosen = s.choice(QStringLiteral("successor")).toInt(&ok);
    const QJsonArray rows = successorRows(s);
    if (ok && chosen >= 0 && chosen < rows.size()) {
      cmd.insert(QStringLiteral("successor"), rows.at(chosen).toObject().value(QStringLiteral("edge")));
    }
    return Built::of(cmd);
  };
  def.describe = [](const CommandState&, const CommandContext&) { return QStringLiteral("Projected again"); };
  registry.add(def);
}

// The whole sketches the edited sketch projects (mitcad#4678), as Project
// Sketch Again lists them: kept in its state when it starts, since its
// preview applies the command. Each row has the sketch's uid (`source`), the
// occurrence path it is projected through (`occurrence`) and its label.
const QString kProjectedSketches = QStringLiteral("projectedSketches");

QJsonArray projectedSketchRows(const CommandState& state) {
  return state.object(kProjectedSketches).value(QStringLiteral("rows")).toArray();
}

// Project Sketch Again (mitcad#4678, GitHub mitcad/Mitcad#1615): a whole
// earlier sketch projected into this one (a parent component's master
// sketch, a sibling's), brought up to date with it: its new curves
// projected, those whose projections stopped following projected anew, and
// projections of curves it no longer has taken out (what still uses them
// stays as construction references). Replacement: another earlier sketch
// of the same component followed in its place, its curves mapped onto the
// projected ones (their ids kept); one that does not map for sure is taken
// out and listed. The preview lists what is added, updated and taken out
// (the command's notes) and what to check (its warnings: constraints left
// on old geometry, curves kept as references, profiles later features use);
// OK keeps it as one undo step, Cancel leaves the sketch as it was. The
// sketch's context menu and the Timeline's and Browser's menus of the
// sketch offer it while it projects a whole sketch.
void addProjectSketchAgain(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.project_sketch_again", QObject::tr("Project Sketch Again"),
                                 projectionicons::kProjectAgain, CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Brings a projected earlier sketch up to date, or follows another in its place");
  def.keywords = {QStringLiteral("master sketch"), QStringLiteral("refresh"), QStringLiteral("reproject"),
                  QStringLiteral("update"), QStringLiteral("shared sketch"), QStringLiteral("replace")};
  def.inputs = {
      choiceInput(QStringLiteral("projected"), QObject::tr("Projected Sketch"), {}, QString())
          .withChoices([](const CommandState& state) {
            QVector<QPair<QString, QString>> rows;
            const QJsonArray listed = projectedSketchRows(state);
            for (int i = 0; i < listed.size(); ++i) {
              rows.append({QString::number(i), listed.at(i).toObject().value(QStringLiteral("label")).toString()});
            }
            return rows;
          })
          .withTooltip(QObject::tr("The earlier sketch projected whole into this one")),
      selectionInput(QStringLiteral("replacement"), QObject::tr("Replacement"), SelectKind::Sketch, 0, 1)
          .withAccepts([&c](const SelectionItem& item) { return item.owner != c.uid(); })
          .withTooltip(QObject::tr("An earlier sketch to follow instead; empty: the projected sketch as it is now")),
  };
  def.init = [&c](CommandState& s, const CommandContext& context) {
    QJsonArray rows;
    const std::vector<std::pair<QString, QString>> listed = c.model().projectedSketches();
    for (const auto& [source, occurrence] : listed) {
      // The sketch by its name; one projected through several occurrences
      // of its component tells them apart by their order.
      int through = 0;
      int index = 0;
      for (const auto& other : listed) {
        if (other.first == source) {
          ++through;
          if (other.second == occurrence) {
            index = through;
          }
        }
      }
      const QString name = context.featureName(source);
      const QString label = through > 1 ? QObject::tr("%1 (%2 of %3)").arg(name).arg(index).arg(through) : name;
      rows.append(QJsonObject{{QStringLiteral("source"), source},
                              {QStringLiteral("occurrence"), occurrence},
                              {QStringLiteral("label"), label}});
    }
    s.setObject(kProjectedSketches, QJsonObject{{QStringLiteral("rows"), rows}});
    s.setChoice(QStringLiteral("projected"), rows.isEmpty() ? QString() : QStringLiteral("0"));
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    QJsonObject cmd = base(c, "sketch.project_sketch_again");
    bool ok = false;
    const int chosen = s.choice(QStringLiteral("projected")).toInt(&ok);
    const QJsonArray rows = projectedSketchRows(s);
    if (!ok || chosen < 0 || chosen >= rows.size()) {
      return Built::failure(QObject::tr("This sketch projects no earlier sketch as a whole"),
                            QStringLiteral("projected"));
    }
    const QJsonObject row = rows.at(chosen).toObject();
    cmd.insert(QStringLiteral("source"), row.value(QStringLiteral("source")));
    // The occurrence it is projected through, always: the model never
    // chooses one of several for the user.
    cmd.insert(QStringLiteral("occurrence"), row.value(QStringLiteral("occurrence")));
    const Selection& replacement = s.items(QStringLiteral("replacement"));
    if (!replacement.isEmpty()) {
      cmd.insert(QStringLiteral("replacement"), replacement.first().owner);
    }
    return Built::of(cmd);
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    return s.items(QStringLiteral("replacement")).isEmpty() ? QStringLiteral("Projected sketch again")
                                                             : QStringLiteral("Projected another sketch in its place");
  };
  registry.add(def);
}

// Convert to Unlinked Sketch Geometry (mitcad#257; named so since
// mitcad#2689, GitHub mitcad/Mitcad#797, so that the label says the link
// goes): the selected projected curves and points, a profile's projected
// outline and an offset's curves become ordinary free sketch geometry that
// no longer follows its source, at once, as one undo step. Enabled while the
// selection holds projected geometry (SketchController::selectionHasProjected);
// also in the context menu of projected geometry. The sketch item list
// (SketchItemList::describeStep) names its step with the same words.
void addConvertProjected(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.convert_projected", QObject::tr("Convert to Unlinked Sketch Geometry"),
                                 "convert-projected", CommandDef::Kind::Action);
  def.run = [&c] { c.convertProjected(); };
  def.enabled = [&c] { return c.selectionHasProjected(); };
  def.tooltip = QObject::tr("Makes the selected linked geometry editable; it stops following its source");
  def.keywords = {QStringLiteral("projected"), QStringLiteral("unlink"), QStringLiteral("reference"),
                  QStringLiteral("convert")};
  registry.add(def);
}

// Projection Link (mitcad#3836, GitHub mitcad/Mitcad#1337): the selected
// Project results follow their sources again, or keep their place with
// their sources remembered, as one undo step
// (SketchController::toggleProjectionLink). In the geometry's context menu
// as a check that shows whether it follows its source now; enabled while
// the selection holds projected geometry not linked to an assembly's file.
void addProjectionLink(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.projection_link", QObject::tr("Projection Link"), projectionicons::kProject,
                                 CommandDef::Kind::Action);
  def.run = [&c] { c.toggleProjectionLink(); };
  def.enabled = [&c] { return c.selectionHasProjectionLink(); };
  def.tooltip = QObject::tr("Turns off, or on again, whether projected geometry follows its source");
  def.keywords = {QStringLiteral("projected"), QStringLiteral("link"), QStringLiteral("unlink"),
                  QStringLiteral("relink"), QStringLiteral("follow"), QStringLiteral("reference")};
  registry.add(def);
}

// Freeze Projection (mitcad#3496): the selected projected geometry that
// follows its source (a linked projection, or a projection of an assembly
// linked to its file) keeps its current place, fixed, and no longer follows
// it, as one undo step that Undo takes back. Enabled while the selection
// holds such geometry (SketchController::selectionHasLinked); also in its
// context menu.
void addFreezeProjection(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.freeze_projection", QObject::tr("Freeze Projection"), "fix",
                                 CommandDef::Kind::Action);
  def.run = [&c] { c.freezeProjection(); };
  def.enabled = [&c] { return c.selectionHasLinked(); };
  def.tooltip = QObject::tr("Fixes the selected linked geometry where it is; it stops following its source");
  def.keywords = {QStringLiteral("projected"), QStringLiteral("unlink"), QStringLiteral("adaptive"),
                  QStringLiteral("fix"), QStringLiteral("assembly")};
  registry.add(def);
}

// Projection Position (mitcad#3705, follow-up of mitcad#3395): the saved
// Position that projections already made see their sources in, picked
// again. The curves and points of linked projections of other components'
// body edges, faces and vertices in its Geometry input (what was selected
// before it starts goes there; SketchController::positionProjectionOf), their
// projections' indices also kept in the state when it starts, since its
// preview applies the command, are seen As Shown (the design as it is) or in
// a saved Position chosen by name; the chooser starts at the first one's. OK sends the model's set_projection_position
// for each, one undo step; the projected geometry follows its source there.
// Enabled while the selection holds such geometry and the design has saved
// Positions or the geometry is seen in one; in the MODIFY menu and in the
// geometry's context menu.
const QString kRepicked = QStringLiteral("repicked");

QJsonArray repickedProjections(const CommandState& state) {
  return state.object(kRepicked).value(QStringLiteral("projections")).toArray();
}

bool positionRepickable(SketchController& c) {
  const QVector<int> picked = c.selectedPositionProjections();
  if (picked.isEmpty()) {
    return false;
  }
  for (const int index : picked) {
    if (!c.model().projections[static_cast<std::size_t>(index)].position.isEmpty()) {
      return true;
    }
  }
  return !cmd::savedPositionChoices(c.host()).isEmpty();
}

void addProjectionPosition(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.projection_position", QObject::tr("Projection Position"), "position",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Picks the saved Position the selected projected geometry is seen in");
  def.keywords = {QStringLiteral("position"), QStringLiteral("design state"), QStringLiteral("projection"),
                  QStringLiteral("assembly state")};
  def.inputs = {
      selectionInput(QStringLiteral("geometry"), QObject::tr("Geometry"),
                     SelectKind::SketchCurve | SelectKind::SketchPoint, 1, 0)
          .withAccepts([&c](const SelectionItem& item) { return c.positionProjectionOf(item) >= 0; })
          .withTooltip(QObject::tr("Projected geometry of another component")),
      choiceInput(QStringLiteral("position"), QObject::tr("Position"), {}, QString())
          .withTooltip(QObject::tr("The saved Position the geometry is seen in; As Shown: the design as it is"))
          .withChoices([&c](const CommandState&) { return projectPositionChoices(c.host()); }),
  };
  def.init = [&c](CommandState& s, const CommandContext&) {
    QJsonArray projections;
    QString current;
    for (const int index : c.positionProjections(s.items(QStringLiteral("geometry")))) {
      if (projections.isEmpty()) {
        current = c.model().projections[static_cast<std::size_t>(index)].position;
      }
      projections.append(index);
    }
    s.setObject(kRepicked, QJsonObject{{QStringLiteral("projections"), projections}});
    s.setChoice(QStringLiteral("position"), current);
  };
  def.enabled = [&c] { return positionRepickable(c); };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    // The input's geometry, or (while the preview has it applied) the
    // projections kept when the command started.
    QJsonArray projections;
    for (const int index : c.positionProjections(s.items(QStringLiteral("geometry")))) {
      projections.append(index);
    }
    if (projections.isEmpty()) {
      projections = repickedProjections(s);
    }
    if (projections.isEmpty()) {
      return Built::failure(QObject::tr("Select projected geometry of another component first."),
                            QStringLiteral("geometry"));
    }
    const QString position = s.choice(QStringLiteral("position"));
    QJsonArray commands;
    for (const QJsonValue& index : projections) {
      QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_projection_position")},
                          {QStringLiteral("sketch"), c.uid()},
                          {QStringLiteral("projection"), index.toInt()}};
      if (!position.isEmpty()) {
        command.insert(QStringLiteral("position"), position);
      }
      commands.append(command);
    }
    return Built::of(QJsonObject{{QStringLiteral("commands"), commands}});
  };
  def.describe = [&c](const CommandState& s, const CommandContext&) {
    const QString position = s.choice(QStringLiteral("position"));
    QString seen = QStringLiteral("as shown");
    for (const auto& choice : cmd::savedPositionChoices(c.host())) {
      if (!position.isEmpty() && choice.first == position) {
        seen = QStringLiteral("in position %1").arg(choice.second);
      }
    }
    return QStringLiteral("Projection position: %1 projection(s) seen %2")
        .arg(repickedProjections(s).size())
        .arg(seen);
  };
  registry.add(def);
}

// Profile Boundary (mitcad#2551): the selected curves of the face's outline
// the sketch got when it was made bound profiles as drawn curves do (a
// boss's circle makes a hole in an inset of the outline), and back, as one
// undo step; they stay linked to the face's edges. Enabled while the
// selection holds such curves (SketchController::selectionHasAutomatic);
// also in their context menu.
void addProfileBoundary(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.profile_boundary", QObject::tr("Profile Boundary"), "profile-boundary",
                                 CommandDef::Kind::Action);
  def.run = [&c] { c.toggleProfileBoundary(); };
  def.enabled = [&c] { return c.selectionHasAutomatic(); };
  def.tooltip = QObject::tr("Lets the selected curves of the face's outline bound profiles and back");
  def.keywords = {QStringLiteral("hole"), QStringLiteral("profile"), QStringLiteral("outline"),
                  QStringLiteral("boundary")};
  registry.add(def);
}

// The curves Sketch Fillet rounds: lines, circular arcs, conics and
// elliptical arcs (mitcad#3233).
bool filletCurve(const sketch::CurveData& curve) {
  return curve.isLine() || curve.isArc() || curve.isConic() || curve.type == QStringLiteral("elliptical_arc");
}

// Whether the end `point` of the curve `own` and an end of another fillet
// curve of the kind are one corner although they are two points (mitcad#1192,
// as a Trim made them): at the same place (within the model's join gap of
// 0.01 mm) and held together by a point-to-point coincident, or by a
// point-on-curve of one end on the other curve. The model merges them first.
// The other curve, or none; only lines with `linesOnly` (Sketch Chamfer,
// mitcad#3942).
const sketch::CurveData* heldPartner(const sketch::SketchModel& model, const QString& point,
                                     const sketch::CurveData& own, bool linesOnly) {
  const std::optional<sketch::V2> at = model.pointAt(point);
  if (!at) {
    return nullptr;
  }
  const auto holds = [&model](const QString& a, const QString& b) {
    return std::any_of(model.constraints.cbegin(), model.constraints.cend(),
                       [&a, &b](const sketch::ConstraintData& k) {
                         return k.active && k.type == QStringLiteral("coincident") && k.refs.size() == 2 &&
                                k.refs.at(0) == a && k.refs.at(1) == b;
                       });
  };
  for (const sketch::CurveData& other : model.curves) {
    if (other.id == own.id || other.construction != own.construction || !filletCurve(other) ||
        (linesOnly && !other.isLine())) {
      continue;
    }
    for (const QString& end : {other.start, other.end}) {
      const std::optional<sketch::V2> there = model.pointAt(end);
      if (end.isEmpty() || end == point || !there || sketch::dist(*at, *there) > 0.01) {
        continue;
      }
      if (holds(point, end) || holds(end, point) || holds(point, other.id) || holds(end, own.id)) {
        return &other;
      }
    }
  }
  return nullptr;
}

bool heldCorner(const sketch::SketchModel& model, const QString& point, const sketch::CurveData& own) {
  return heldPartner(model, point, own, false) != nullptr;
}

// A point of the sketch where exactly two lines, arcs or conics of one kind
// end (the drawn ones, else the construction ones), or one of them whose end
// is held to another's (heldCorner): a corner Sketch Fillet rounds
// (mitcad#867, arcs mitcad#1192; the model's `sketch.fillet` with `points`).
bool filletCorner(const sketch::SketchModel& model, const QString& point) {
  for (const bool construction : {false, true}) {
    int lines = 0;
    int others = 0;
    const sketch::CurveData* ending = nullptr;
    for (const sketch::CurveData& curve : model.curves) {
      if (curve.construction == construction && (curve.start == point || curve.end == point)) {
        const bool rounds = filletCurve(curve);
        ++(rounds ? lines : others);
        if (rounds) {
          ending = &curve;
        }
      }
    }
    if (lines + others > 0) {
      if (lines == 1 && others == 0 && ending != nullptr) {
        return heldCorner(model, point, *ending);
      }
      return lines == 2 && others == 0;
    }
  }
  return false;
}

// Sketch Fillet (mitcad#867): two lines, a closed chain of lines (a whole
// rectangle), lines and corner points, several corners at once with one
// radius dimension and the arcs Equal; one undo step. Circular arcs,
// conics and elliptical arcs (mitcad#3233) can be rounded where they end
// with another curve.
void addFillet(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.fillet", QObject::tr("Sketch Fillet"), "sketch-fillet",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Rounds corners of lines, arcs and conics: two curves, a chain or corner points");
  def.keywords = {QStringLiteral("round corners"), QStringLiteral("rounded rectangle")};
  def.inputs = {
      selectionInput(QStringLiteral("corners"), QObject::tr("Curves or Corners"),
                     SelectKind::SketchCurve | SelectKind::SketchPoint, 1, 0)
          .withAccepts([&c](const SelectionItem& item) {
            if (item.owner != c.commandTarget().uid()) {
              return false;
            }
            if (item.geometry == QStringLiteral("line") || item.geometry == QStringLiteral("arc") ||
                item.geometry == QStringLiteral("conic") || item.geometry == QStringLiteral("elliptical_arc")) {
              return true;
            }
            const sketch::SketchModel& model = c.commandTarget().model();
            return model.pointAt(item.name).has_value() && filletCorner(model, item.name);
          })
          .withTooltip(QObject::tr("Two curves: their corner; more: each corner where two end; a point: its corner")),
      valueInput(QStringLiteral("radius"), QObject::tr("Radius"), ValueKind::Length, QStringLiteral("2")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The radius of the arc that rounds each corner")),
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    QJsonArray curves;
    QJsonArray points;
    for (const SelectionItem& item : s.items(QStringLiteral("corners"))) {
      (c.commandTarget().model().pointAt(item.name) ? points : curves).append(item.name);
    }
    if (points.isEmpty() && curves.size() < 2) {
      return Built::failure(QObject::tr("Pick two lines, arcs or conics, a chain of them or corner points."),
                            QStringLiteral("corners"));
    }
    QJsonObject cmd = base(c, "sketch.fillet");
    if (!curves.isEmpty()) {
      cmd.insert(QStringLiteral("curves"), curves);
    }
    if (!points.isEmpty()) {
      cmd.insert(QStringLiteral("points"), points);
    }
    cmd.insert(QStringLiteral("radius"), s.expression(QStringLiteral("radius")));
    return Built::of(cmd);
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    const Selection& picked = s.items(QStringLiteral("corners"));
    QStringList ids;
    for (const SelectionItem& item : picked) {
      ids << item.name;
    }
    if (ids.size() == 2) {
      return QStringLiteral("Sketch fillet of %1 and %2, radius %3")
          .arg(ids[0], ids[1], s.expression(QStringLiteral("radius")));
    }
    return QStringLiteral("Sketch fillet of %1, radius %2")
        .arg(ids.join(QStringLiteral(", ")), s.expression(QStringLiteral("radius")));
  };
  registry.add(def);
}

// The two lines of a corner Sketch Chamfer bevels at `point` (mitcad#3942;
// the model's `sketch.chamfer` with `points`): exactly two lines of one kind
// end there (the drawn curves, else the construction ones), or one line whose
// end is held to another line's as a Trim leaves them (heldPartner). None
// for any other point, also for a corner of a line and an arc.
std::optional<std::pair<QString, QString>> chamferCornerLines(const sketch::SketchModel& model,
                                                              const QString& point) {
  for (const bool construction : {false, true}) {
    QStringList lines;
    int others = 0;
    const sketch::CurveData* ending = nullptr;
    for (const sketch::CurveData& curve : model.curves) {
      if (curve.construction == construction && (curve.start == point || curve.end == point)) {
        if (curve.isLine()) {
          lines << curve.id;
          ending = &curve;
        } else {
          ++others;
        }
      }
    }
    if (lines.isEmpty() && others == 0) {
      continue;
    }
    if (others == 0 && lines.size() == 2) {
      return std::make_pair(lines.at(0), lines.at(1));
    }
    if (others == 0 && lines.size() == 1 && ending != nullptr) {
      if (const sketch::CurveData* other = heldPartner(model, point, *ending, true)) {
        return std::make_pair(ending->id, other->id);
      }
    }
    return std::nullopt;
  }
  return std::nullopt;
}

// Sketch Chamfer (mitcad#3942): Lines or Corners, as Sketch Fillet's Curves
// or Corners takes them, lines only. Two lines bevel their corner (the first
// picked takes Distance), more lines every corner where two of them end, a
// point its corner; the first corner has the dimensions and the others
// expressions of its parameters, one undo step. Elsewhere Distance goes on
// the line from which a counter-clockwise turn of less than 180 degrees
// reaches the other; Flip Corners swaps the lines of the corners picked by
// their points.
void addChamfer(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.chamfer", QObject::tr("Sketch Chamfer"), "sketch-chamfer",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Bevels corners of lines: two lines, a chain or corner points");
  const QVector<QPair<QString, QString>> types = {
      {QStringLiteral("equal_distance"), QStringLiteral("Equal Distance")},
      {QStringLiteral("two_distances"), QStringLiteral("Distance and Distance")},
      {QStringLiteral("distance_angle"), QStringLiteral("Distance and Angle")}};
  const auto cornerPoint = [&c](const SelectionItem& item) {
    return item.owner == c.commandTarget().uid() && c.commandTarget().model().pointAt(item.name).has_value() &&
           chamferCornerLines(c.commandTarget().model(), item.name).has_value();
  };
  const auto sized = [](const CommandState& s) {
    return s.choice(QStringLiteral("type")) != QStringLiteral("equal_distance");
  };
  def.inputs = {
      selectionInput(QStringLiteral("corners"), QObject::tr("Lines or Corners"),
                     SelectKind::SketchCurve | SelectKind::SketchPoint, 1, 0)
          .withAccepts([&c, cornerPoint](const SelectionItem& item) {
            return (item.owner == c.commandTarget().uid() && item.geometry == QStringLiteral("line")) ||
                   cornerPoint(item);
          })
          .withTooltip(QObject::tr("Two lines: their corner; more: each corner where two end; a point: its corner")),
      choiceInput(QStringLiteral("type"), QObject::tr("Chamfer Type"), types, QStringLiteral("equal_distance"))
          .withTooltip(QObject::tr("Equal Distance: one distance on both lines; or two distances; or a distance and "
                                   "an angle")),
      valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("2")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the bevel starts from the corner along its line; Equal Distance: "
                                   "along both")),
      valueInput(QStringLiteral("distance2"), QObject::tr("Distance 2"), ValueKind::Length, QStringLiteral("2")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the bevel starts from the corner, along the other line"))
          .withVisible([](const CommandState& s) { return s.choice(QStringLiteral("type")) == QStringLiteral("two_distances"); }),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("45 deg")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The bevel's angle from the line that takes Distance"))
          .withVisible([](const CommandState& s) { return s.choice(QStringLiteral("type")) == QStringLiteral("distance_angle"); }),
      selectionInput(QStringLiteral("flip"), QObject::tr("Flip Corners"), SelectKind::SketchPoint, 0, 0)
          .withAccepts(cornerPoint)
          .withVisible(sized)
          .withTooltip(QObject::tr("Corner points whose two lines swap their sizes")),
  };
  def.build = [&c, sized](const CommandState& s, const CommandContext&) -> Built {
    QJsonArray curves;
    QJsonArray points;
    for (const SelectionItem& item : s.items(QStringLiteral("corners"))) {
      (c.commandTarget().model().pointAt(item.name) ? points : curves).append(item.name);
    }
    if (points.isEmpty() && curves.size() < 2) {
      return Built::failure(QObject::tr("Pick two lines, a chain of lines or corner points."),
                            QStringLiteral("corners"));
    }
    QJsonObject cmd = base(c, "sketch.chamfer");
    if (!curves.isEmpty()) {
      cmd.insert(QStringLiteral("curves"), curves);
    }
    if (!points.isEmpty()) {
      cmd.insert(QStringLiteral("points"), points);
    }
    cmd.insert(QStringLiteral("distance"), s.expression(QStringLiteral("distance")));
    const QString type = s.choice(QStringLiteral("type"));
    if (type == QStringLiteral("two_distances")) {
      cmd.insert(QStringLiteral("distance2"), s.expression(QStringLiteral("distance2")));
    } else if (type == QStringLiteral("distance_angle")) {
      cmd.insert(QStringLiteral("angle"), s.expression(QStringLiteral("angle")));
    }
    if (sized(s)) {
      QJsonArray flip;
      for (const SelectionItem& item : s.items(QStringLiteral("flip"))) {
        if (const auto lines = chamferCornerLines(c.commandTarget().model(), item.name)) {
          flip.append(QJsonArray{lines->first, lines->second});
        }
      }
      if (!flip.isEmpty()) {
        cmd.insert(QStringLiteral("flip"), flip);
      }
    }
    return Built::of(cmd);
  };
  registry.add(def);
}

// Blend Curve (mitcad#2107): the curves it joins are open lines, arcs,
// elliptical arcs, splines and conics (mitcad#2236); a circle, an ellipse
// or a closed spline has no end it can join.
bool blendable(const sketch::CurveData& curve) {
  const bool open = curve.isLine() || curve.isArc() || curve.isSpline() || curve.isConic() ||
                    curve.type == QStringLiteral("elliptical_arc");
  return open && !curve.closed && !curve.start.isEmpty() &&
         !curve.end.isEmpty() && curve.start != curve.end;
}

// Where a Blend Curve input's curve was picked, in sketch coordinates: the
// end nearest it is joined. Where the pointer clicked on the sketch plane;
// the view's pick place, off by up to its pick tolerance (about a
// millimetre at 5 px per mm, which near a quarter arc's middle chose the
// wrong end), only when the click's place is not known. None for a pick
// without its place (a selection made by an agent).
std::optional<sketch::V2> blendPick(SketchController& c, const SelectionItem& item) {
  if (!item.at) {
    return std::nullopt;
  }
  gp_Pnt at((*item.at)[0], (*item.at)[1], (*item.at)[2]);
  // The pick is in its component's coordinates, the sketch's frame in the
  // design's (mitcad#505).
  at.Transform(c.host().sketchPlacement(c.uid()));
  const sketch::V2 picked = sketch::toSketch(c.model().frame, at);
  return c.clickPlace(item.name, picked).value_or(picked);
}

// The end of `curve` a Blend Curve joins for a pick at `pick`: the nearer
// one, its start on a tie (as the model's `at1` / `at2` choose it).
sketch::V2 blendEndNear(const sketch::CurveData& curve, const sketch::V2& pick) {
  const sketch::V2 start = curve.curve.startPoint();
  const sketch::V2 end = curve.curve.endPoint();
  return sketch::dist(pick, end) < sketch::dist(pick, start) ? end : start;
}

// A model edge as a Blend Curve end of the sketch (mitcad#4138): a named
// edge of a body, or an open edge of a surface body, which the model
// projects into the sketch before it blends.
bool blendEdge(const SelectionItem& item) { return item.kind == SelectKind::Edge; }

// The model's reference of a picked model edge: `{"body", "edge"}`, or an
// open edge's `{"body", "free_edges"}` (projectedFreeEdge).
QJsonObject blendEdgeReference(const SelectionItem& item) {
  if (isOpeningEdge(item)) {
    return projectedFreeEdge(item);
  }
  return {{QStringLiteral("body"), item.owner}, {QStringLiteral("edge"), item.name}};
}

// The end of a picked model edge nearer its pick (mitcad#4138), on the
// sketch's plane where its projection ends, in sketch coordinates: the
// edge's ends from the model's `sketch_curve_ends` query, in its
// component's coordinates, moved into the design by the occurrence it was
// picked in. None without a pick or when the model gives no ends.
std::optional<sketch::V2> blendEdgeEnd(SketchController& c, const SelectionItem& item,
                                       const CommandContext& context) {
  if (!item.at) {
    return std::nullopt;
  }
  try {
    const QJsonObject ends = context.queryObject({{QStringLiteral("query"), QStringLiteral("sketch_curve_ends")},
                                                  {QStringLiteral("curve"), blendEdgeReference(item)}});
    const QJsonArray start = ends.value(QStringLiteral("start")).toArray();
    const QJsonArray finish = ends.value(QStringLiteral("end")).toArray();
    if (start.size() != 3 || finish.size() != 3) {
      return std::nullopt;
    }
    const auto squared = [&item](const QJsonArray& p) {
      double sum = 0.0;
      for (int i = 0; i < 3; ++i) {
        const double d = p.at(i).toDouble() - (*item.at)[static_cast<size_t>(i)];
        sum += d * d;
      }
      return sum;
    };
    const QJsonArray end = squared(start) <= squared(finish) ? start : finish;
    const std::array<double, 3> point{end.at(0).toDouble(), end.at(1).toDouble(), end.at(2).toDouble()};
    std::optional<gp_Pnt> seen = gp_Pnt(point[0], point[1], point[2]);
    if (!item.occurrence.isEmpty()) {
      seen = cmd::clickInDesign(point, cmd::componentsOf(context).value(QStringLiteral("occurrences")).toArray(),
                           item.occurrence);
    }
    if (!seen) {
      return std::nullopt;
    }
    return sketch::toSketch(c.model().frame, *seen);
  } catch (const std::exception&) {
    // An edge the model gives no ends of (a closed one): no marker; the
    // preview says why.
    return std::nullopt;
  }
}

// The end of a Blend Curve input's curve nearest its pick, for the panel's
// marker; none without a pick. Of a model edge, where its projection ends
// (mitcad#4138).
std::optional<sketch::V2> blendEnd(SketchController& c, const Selection& items, const CommandContext& context) {
  if (items.size() != 1) {
    return std::nullopt;
  }
  if (blendEdge(items.first())) {
    return blendEdgeEnd(c, items.first(), context);
  }
  const sketch::CurveData* curve = c.model().curve(items.first().name);
  const auto pick = blendPick(c, items.first());
  if (curve == nullptr || !pick) {
    return std::nullopt;
  }
  return blendEndNear(*curve, *pick);
}

// A Blend Curve end of the sketch in its command (mitcad#4138): a curve of
// the sketch with the place of its pick in sketch coordinates, or a model
// edge with where it was picked, in its component's coordinates, and the
// occurrence that shows it. False when the pick has no place.
bool insertBlendEnd(QJsonObject& cmd, SketchController& c, const SelectionItem& item, const QString& n) {
  if (blendEdge(item)) {
    if (!item.at) {
      return false;
    }
    cmd.insert(QStringLiteral("curve") + n, blendEdgeReference(item));
    cmd.insert(QStringLiteral("at") + n, QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]});
    if (!item.occurrence.isEmpty()) {
      cmd.insert(QStringLiteral("occurrence") + n, item.occurrence);
    }
    return true;
  }
  const auto at = blendPick(c, item);
  if (!at) {
    return false;
  }
  cmd.insert(QStringLiteral("curve") + n, item.name);
  cmd.insert(QStringLiteral("at") + n, QJsonArray{at->x, at->y});
  return true;
}

// Blend Curve: a spline that joins the ends of two curves with Tangent (G1)
// or Curvature (G2) continuity and stays attached to them. Each curve is
// picked near the end to join, the end marked in the view; one curve
// picked twice joins its two ends across the gap. A model edge is taken
// too (mitcad#4138), a named edge of a body or an open edge of a surface
// body: the model projects it into the sketch as Project makes it (linked
// as Preferences › Sketch says) and blends from its projection's end
// nearer the pick, in one undo step.
void addBlendCurve(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.blend_curve", QObject::tr("Blend Curve"), "blend-curve",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Joins the ends of two curves with a smooth spline that stays attached to them");
  def.keywords = {QStringLiteral("blend"), QStringLiteral("connect"), QStringLiteral("smooth"),
                  QStringLiteral("curvature continuous"), QStringLiteral("edge")};
  const auto curveInput = [&c](const char* id, const QString& label) {
    return selectionInput(QString::fromLatin1(id), label, SelectKind::SketchCurve | SelectKind::Edge, 1, 1)
        .withAccepts([&c](const SelectionItem& item) {
          if (blendEdge(item)) {
            return true; // a closed edge is refused by the model in words
          }
          const sketch::CurveData* curve = item.owner == c.uid() ? c.model().curve(item.name) : nullptr;
          return curve != nullptr && blendable(*curve);
        })
        .withRefusedHint([](const SelectionItem&, const CommandState&) {
          return QObject::tr("A closed curve has no end to join: pick a line, an arc or an open spline.");
        })
        .withTooltip(QObject::tr("Pick a curve or a model edge near the end to join"))
        // An open edge of a surface body, picked as that single edge.
        .withFreeEdges();
  };
  const QVector<QPair<QString, QString>> continuity = {{QStringLiteral("tangent"), QStringLiteral("Tangent")},
                                                       {QStringLiteral("curvature"), QStringLiteral("Curvature")}};
  def.inputs = {
      curveInput("curve1", QObject::tr("Curve 1")),
      curveInput("curve2", QObject::tr("Curve 2")),
      choiceInput(QStringLiteral("continuity"), QObject::tr("Continuity"), continuity, QStringLiteral("tangent"))
          .withTooltip(QObject::tr("Tangent: the blend leaves each curve in its direction; Curvature: with its "
                                   "curvature as well")),
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    const Selection& first = s.items(QStringLiteral("curve1"));
    const Selection& second = s.items(QStringLiteral("curve2"));
    if (first.size() != 1) {
      return Built::failure(QObject::tr("Pick the first curve near the end to join."), QStringLiteral("curve1"));
    }
    if (second.size() != 1) {
      return Built::failure(QObject::tr("Pick the second curve near the end to join."), QStringLiteral("curve2"));
    }
    QJsonObject cmd = base(c, "sketch.blend_curve");
    if (!insertBlendEnd(cmd, c, first.first(), QStringLiteral("1"))) {
      return Built::failure(QObject::tr("Pick the first curve again, near the end to join."), QStringLiteral("curve1"));
    }
    if (!insertBlendEnd(cmd, c, second.first(), QStringLiteral("2"))) {
      return Built::failure(QObject::tr("Pick the second curve again, near the end to join."), QStringLiteral("curve2"));
    }
    cmd.insert(QStringLiteral("continuity"), s.choice(QStringLiteral("continuity")));
    // A model edge's projection (mitcad#4138): linked as Project's.
    if (blendEdge(first.first()) || blendEdge(second.first())) {
      cmd.insert(QStringLiteral("linked"), sketch::linkProjectionsByDefault());
    }
    return Built::of(cmd);
  };
  // The ends joined, marked while the panel is open (mitcad#3467): each
  // from its pick on, in its input's colour, whether the other curve is
  // picked yet and whatever the preview does, by the same choice of the
  // nearer end the build's `at1` / `at2` make; a model edge's where its
  // projection ends (mitcad#4138).
  def.pickMarkers = [&c](const CommandState& s, const CommandContext& context) {
    std::vector<PreviewMarker> markers;
    const std::array<std::pair<const char*, QString>, 2> inputs = {
        std::pair<const char*, QString>{"curve1", QObject::tr("End 1")},
        std::pair<const char*, QString>{"curve2", QObject::tr("End 2")}};
    for (const auto& [id, label] : inputs) {
      if (const auto end = blendEnd(c, s.items(QString::fromLatin1(id)), context)) {
        PreviewMarker marker{label, c.model().place(*end)};
        marker.input = QString::fromLatin1(id);
        markers.push_back(marker);
      }
    }
    return markers;
  };
  // The end a click on the curve under the pointer would join: the hover
  // gives the view's pick place on the curve as a click in the panel does,
  // and blendPick reads it as it reads the click's.
  def.hoverMarker = [&c](const QString& input, const SelectionItem& item, const CommandState&,
                         const CommandContext& context) -> std::optional<PreviewMarker> {
    if (input != QStringLiteral("curve1") && input != QStringLiteral("curve2")) {
      return std::nullopt;
    }
    std::optional<sketch::V2> end;
    if (blendEdge(item)) {
      // A model edge under the pointer (mitcad#4138): where its projection
      // would end.
      end = blendEdgeEnd(c, item, context);
    } else if (const sketch::CurveData* curve = item.owner == c.uid() ? c.model().curve(item.name) : nullptr) {
      if (const auto pick = blendPick(c, item)) {
        end = blendEndNear(*curve, *pick);
      }
    }
    if (!end) {
      return std::nullopt;
    }
    PreviewMarker marker{input == QStringLiteral("curve1") ? QObject::tr("End 1") : QObject::tr("End 2"),
                         c.model().place(*end)};
    marker.input = input;
    return marker;
  };
  // What to pick next under the title (mitcad#3467).
  def.pickPromptAbove = true;
  def.describe = [&c](const CommandState& s, const CommandContext& context) {
    QStringList ends;
    for (const char* id : {"curve1", "curve2"}) {
      const Selection& items = s.items(QString::fromLatin1(id));
      // A model edge by its description (mitcad#4138).
      if (items.size() == 1 && blendEdge(items.first())) {
        ends << items.first().logDescription();
        continue;
      }
      const sketch::CurveData* curve = items.size() == 1 ? c.model().curve(items.first().name) : nullptr;
      const auto end = blendEnd(c, items, context);
      if (curve == nullptr || !end) {
        ends << QStringLiteral("?");
        continue;
      }
      const bool atEnd = sketch::dist(*end, curve->curve.endPoint()) < sketch::dist(*end, curve->curve.startPoint());
      ends << QStringLiteral("%1 %2").arg(curve->id, atEnd ? QStringLiteral("end") : QStringLiteral("start"));
    }
    return QStringLiteral("Blend curve from %1 to %2, %3")
        .arg(ends.value(0), ends.value(1), s.choice(QStringLiteral("continuity")));
  };
  registry.add(def);
}

// Where the points of sketch entities are, each point once, in the order
// the entities name them: "p2 (-20.000, 0.000), p3 (20.000, 10.000)"; a
// text by its anchor, "t5 (10.000, 0.000)" (mitcad#1911); "none" without
// points.
QString pointPositions(const sketch::SketchModel& model, const QStringList& entities) {
  // No "-0.000" for a coordinate the solver left a hair below zero.
  const auto coordinate = [](double v) { return QString::number(std::abs(v) < 5e-4 ? 0.0 : v, 'f', 3); };
  QStringList seen;
  QStringList shown;
  const auto add = [&model, &coordinate, &seen, &shown](const QString& id) {
    if (seen.contains(id)) {
      return;
    }
    seen << id;
    if (const sketch::PointData* p = model.point(id)) {
      shown << QStringLiteral("%1 (%2, %3)").arg(id, coordinate(p->at.x), coordinate(p->at.y));
    } else if (const auto anchor = sketch::textAnchor(model, id)) {
      shown << QStringLiteral("%1 (%2, %3)").arg(id, coordinate(anchor->x), coordinate(anchor->y));
    }
  };
  for (const QString& id : entities) {
    if (const sketch::CurveData* curve = model.curve(id)) {
      for (const QString& point : curve->points) {
        add(point);
      }
    } else {
      add(id);
    }
  }
  return shown.isEmpty() ? QStringLiteral("none") : shown.join(QStringLiteral(", "));
}

// A point input of a sketch command picked with the sketch's snaps
// (mitcad#1563): an existing point by its id, a place where the snap found
// no point (sketch::placePick) as [x, y].
QJsonValue snapPickInput(const SelectionItem& item) {
  if (const auto at = sketch::pickedPlace(item.name)) {
    return QJsonArray{at->x, at->y};
  }
  return item.name;
}

// Move/Copy starts at 0 (mitcad#1163): X and Y Distance 0 mm, so the
// preview that runs as the panel opens leaves the objects where they are
// until a distance is typed. Rotate's Angle keeps its 90 deg (a separate
// type the user chooses). Point to Point (mitcad#1563) moves by the Target
// Point less the Origin Point, both picked with the sketch's snaps, where
// they are before the move: the build and the model both read the sketch
// without the last preview (mitcad#3146). Translate shows a
// handle at the objects' middle that drags X and Y Distance, and Rotate
// turns about that middle when no Pivot Point is picked.
void addMove(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.move", QObject::tr("Move/Copy"), "move",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.shortcut = QKeySequence(Qt::Key_M);
  def.tooltip = QObject::tr("Moves or copies sketch geometry and texts; a move keeps its constraints");
  const QVector<QPair<QString, QString>> types = {{QStringLiteral("translate"), QStringLiteral("Translate")},
                                                   {QStringLiteral("rotate"), QStringLiteral("Rotate")},
                                                   {QStringLiteral("point_to_point"), QStringLiteral("Point to Point")}};
  const auto typeIs = [](const char* type) {
    const QString wanted = QString::fromLatin1(type);
    return [wanted](const CommandState& s) {
      // Translate also before the choice has a value.
      const QString chosen = s.choice(QStringLiteral("type"));
      return chosen == wanted || (chosen.isEmpty() && wanted == QStringLiteral("translate"));
    };
  };
  // The points of Point to Point: a point of the sketch, or a place the
  // snaps found (a line's middle, a quadrant, a crossing, the grid).
  const auto snapPick = [&c](const QString& id, const QString& label, const QString& tip) {
    InputDef input = selectionInput(id, label, SelectKind::SketchPoint, 1, 1)
                         .withAccepts([&c](const SelectionItem& item) {
                           return item.owner == c.commandTarget().uid() &&
                                  (c.commandTarget().model().point(item.name) != nullptr ||
                                   sketch::pickedPlace(item.name));
                         })
                         .withTooltip(tip);
    input.sketchSnaps = true;
    return input;
  };
  def.inputs = {
      // Texts and QR codes too (mitcad#1911): the model moves a text's
      // anchor, or the rectangle of a text in a frame.
      selectionInput(QStringLiteral("entities"), QObject::tr("Objects"),
                     SelectKind::SketchCurve | SelectKind::SketchPoint, 1, 0)
          .withAccepts([&c](const SelectionItem& item) { return item.owner == c.commandTarget().uid(); })
          .withTooltip(QObject::tr("The sketch curves, points and texts to move or copy")),
      choiceInput(QStringLiteral("type"), QObject::tr("Move Type"), types, QStringLiteral("translate"))
          .withTooltip(QObject::tr("Translate: by distances; Rotate: about a point; Point to Point: from one point "
                                   "to another")),
      valueInput(QStringLiteral("dx"), QObject::tr("X Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the objects move along the sketch's x axis"))
          .withVisible(typeIs("translate")),
      valueInput(QStringLiteral("dy"), QObject::tr("Y Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far the objects move along the sketch's y axis"))
          .withVisible(typeIs("translate")),
      snapPick(QStringLiteral("from"), QObject::tr("Origin Point"),
               QObject::tr("Where the objects move from: a point, an end, a middle or a center the pointer snaps to"))
          .withVisible(typeIs("point_to_point")),
      snapPick(QStringLiteral("to"), QObject::tr("Target Point"),
               QObject::tr("Where the Origin Point moves to: a point, an end, a middle or a center"))
          .withVisible(typeIs("point_to_point")),
      selectionInput(QStringLiteral("center"), QObject::tr("Pivot Point"), SelectKind::SketchPoint, 0, 1)
          .withAccepts(ofSketch(c))
          .withTooltip(QObject::tr("The point to turn about; none: the middle of the objects"))
          .withVisible(typeIs("rotate")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("90 deg"))
          .withTooltip(QObject::tr("How far the objects turn about the pivot; positive: counter-clockwise"))
          .withVisible(typeIs("rotate")),
      checkInput(QStringLiteral("copy"), QObject::tr("Create Copy"), false)
          .withTooltip(QObject::tr("Moves a copy and leaves the objects where they are")),
  };
  // The objects of the last definition built, for the preview's log line.
  const auto objects = std::make_shared<QStringList>();
  def.build = [&c, objects](const CommandState& s, const CommandContext&) -> Built {
    QJsonObject cmd = base(c, "sketch.move");
    const Selection& entities = s.items(QStringLiteral("entities"));
    objects->clear();
    for (const SelectionItem& item : entities) {
      *objects << item.name;
    }
    // A text on a path follows its curve (mitcad#1911): the model refuses
    // it, the panel says so on the Objects.
    if (!sketch::textOnPath(c.commandTarget().model(), *objects).isEmpty()) {
      return Built::failure(QObject::tr("A text on a path follows its curve: move the curve instead."),
                            QStringLiteral("entities"));
    }
    const sketch::MoveObjects split = sketch::moveObjects(c.commandTarget().model(), *objects);
    cmd.insert(QStringLiteral("entities"), QJsonArray::fromStringList(split.entities));
    if (!split.texts.isEmpty()) {
      cmd.insert(QStringLiteral("texts"), QJsonArray::fromStringList(split.texts));
    }
    const QString type = s.choice(QStringLiteral("type"));
    if (type == QStringLiteral("rotate")) {
      // No Pivot Point: the model turns about the objects' middle
      // (mitcad#1563; the sketch's origin before, which could turn them
      // out of sight).
      QJsonObject rotate{{QStringLiteral("angle"), s.value(QStringLiteral("angle"))}};
      const Selection& center = s.items(QStringLiteral("center"));
      if (!center.isEmpty()) {
        rotate.insert(QStringLiteral("center"), center.first().name);
      }
      cmd.insert(QStringLiteral("rotate"), rotate);
    } else if (type == QStringLiteral("point_to_point")) {
      const Selection& from = s.items(QStringLiteral("from"));
      const Selection& to = s.items(QStringLiteral("to"));
      if (from.isEmpty() || to.isEmpty()) {
        return Built::failure(QObject::tr("Pick the Origin Point and the Target Point."),
                              from.isEmpty() ? QStringLiteral("from") : QStringLiteral("to"));
      }
      cmd.insert(QStringLiteral("from"), snapPickInput(from.first()));
      cmd.insert(QStringLiteral("to"), snapPickInput(to.first()));
    } else {
      cmd.insert(QStringLiteral("by"), QJsonArray{s.value(QStringLiteral("dx")), s.value(QStringLiteral("dy"))});
    }
    // Held where it was dropped on a point or a curve (mitcad#1645): the
    // Origin Point where the Target Point snapped, or the objects' point
    // at the handle's place where its drag dropped it; the copy's point
    // with Create Copy (the model's `hold`).
    std::vector<QJsonObject> hold;
    if (type == QStringLiteral("point_to_point")) {
      hold = c.commandTarget().pickHold(*objects, s.items(QStringLiteral("from")).first().name,
                        s.items(QStringLiteral("to")).first().name);
    } else if (type != QStringLiteral("rotate")) {
      hold = c.commandTarget().handleHold(*objects, s.value(QStringLiteral("dx")), s.value(QStringLiteral("dy")));
    }
    if (!hold.empty()) {
      QJsonArray holds;
      for (const QJsonObject& k : hold) {
        holds.append(k);
      }
      cmd.insert(QStringLiteral("hold"), holds);
    }
    cmd.insert(QStringLiteral("copy"), s.checked(QStringLiteral("copy")));
    return Built::of(cmd);
  };
  // Translate's handle (mitcad#1563): an arrow pair at the objects' middle
  // where the preview shows them, which drags X and Y Distance.
  def.sketchHandle = [&c](const CommandState& s) -> std::optional<SketchHandle> {
    const QString type = s.choice(QStringLiteral("type"));
    if (!type.isEmpty() && type != QStringLiteral("translate")) {
      return std::nullopt;
    }
    QStringList moved;
    for (const SelectionItem& item : s.items(QStringLiteral("entities"))) {
      moved << item.name;
    }
    const auto middle = sketch::middleOf(c.commandTarget().model(), moved);
    if (!middle) {
      return std::nullopt;
    }
    const auto valueOf = [&s](const char* key) {
      const double value = s.value(QString::fromLatin1(key));
      return std::isfinite(value) ? value : 0.0;
    };
    SketchHandle handle;
    handle.at = {middle->x, middle->y};
    handle.x = QStringLiteral("dx");
    handle.y = QStringLiteral("dy");
    handle.values = {valueOf("dx"), valueOf("dy")};
    handle.moves = moved;
    return handle;
  };
  // Where the objects' points are once a preview is shown (the sketch read
  // again), for UI tests: "Preview Move/Copy positions: p2 (-20.000,
  // 0.000), p3 (20.000, 10.000)". Not when a preview is taken back or
  // failed (an empty answer).
  const QString commandName = def.name;
  def.sketchPreviewShown = [&c, objects, commandName](const QJsonObject& answer) {
    if (answer.isEmpty()) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Preview %1 positions: %2")
                              .arg(commandName, pointPositions(c.commandTarget().model(), *objects));
  };
  registry.add(def);
}

// The sizes of sketch curves for UI tests (mitcad#2109): "c3 radius 7.500,
// c5 length 15.000, k8 15.000", a circle's or an arc's radius, a line's
// length, then what the dimensions on them or their points measure.
QString curveSizes(const sketch::SketchModel& model, const QStringList& ids) {
  const auto fixed3 = [](double v) { return QString::number(v, 'f', 3); };
  QStringList shown;
  QSet<QString> refs;
  for (const QString& id : ids) {
    refs.insert(id);
    const sketch::CurveData* curve = model.curve(id);
    if (curve == nullptr) {
      continue;
    }
    for (const QString& point : curve->points) {
      refs.insert(point);
    }
    if (curve->isCircular()) {
      shown << QStringLiteral("%1 radius %2").arg(id, fixed3(curve->curve.radius));
    } else if (curve->isLine()) {
      const double length = std::hypot(curve->curve.b.x - curve->curve.a.x, curve->curve.b.y - curve->curve.a.y);
      shown << QStringLiteral("%1 length %2").arg(id, fixed3(length));
    }
  }
  for (const sketch::DimensionData& dimension : model.dimensions) {
    const bool on = std::any_of(dimension.refs.begin(), dimension.refs.end(),
                                [&refs](const QString& ref) { return refs.contains(ref); });
    if (on) {
      shown << QStringLiteral("%1 %2").arg(dimension.id, fixed3(dimension.measured));
    }
  }
  return shown.isEmpty() ? QStringLiteral("none") : shown.join(QStringLiteral(", "));
}

// Sketch Scale (mitcad#2109): the Objects (curves, points and texts, the
// selection taken when the command starts) grow or shrink by the Scale
// Factor about the Base Point, a point of the sketch or a place the snaps
// found, the sketch origin when none is picked. The factor is read once
// (an expression gives its value now). Dimensions: Scale with Geometry
// multiplies the driving lengths among the objects, Keep Values keeps them
// and the model solves the scaled geometry with them. The Angle (mitcad#2811,
// 0 deg by default) also turns them about the same Base Point in the same
// edit and preview, their horizontal and vertical constraints turned by
// Move/Copy's rotation rules. Create Copy scales (and turns)
// copies and leaves the objects. The model's `sketch.scale` with
// `entities`; what tied the objects to the rest and no longer holds is
// removed, which the preview's notes say.
void addScale(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.scale", QObject::tr("Sketch Scale"), "sketch-scale",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Scales sketch geometry and texts about a base point");
  def.keywords = {QStringLiteral("resize"), QStringLiteral("enlarge"), QStringLiteral("shrink")};
  const QVector<QPair<QString, QString>> dimensionChoices = {
      {QStringLiteral("scale"), QStringLiteral("Scale with Geometry")},
      {QStringLiteral("keep"), QStringLiteral("Keep Values")}};
  InputDef basePoint = selectionInput(QStringLiteral("center"), QObject::tr("Base Point"), SelectKind::SketchPoint, 0, 1)
                           .withAccepts([&c](const SelectionItem& item) {
                             return item.owner == c.commandTarget().uid() &&
                                    (c.commandTarget().model().point(item.name) != nullptr ||
                                     sketch::pickedPlace(item.name));
                           })
                           .withTooltip(QObject::tr("The point that stays: a point, an end, a middle or a center; "
                                                    "none: the sketch origin"));
  basePoint.sketchSnaps = true;
  def.inputs = {
      selectionInput(QStringLiteral("entities"), QObject::tr("Objects"),
                     SelectKind::SketchCurve | SelectKind::SketchPoint, 1, 0)
          .withAccepts([&c](const SelectionItem& item) { return item.owner == c.commandTarget().uid(); })
          .withTooltip(QObject::tr("The sketch curves, points and texts to scale")),
      basePoint,
      valueInput(QStringLiteral("factor"), QObject::tr("Scale Factor"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("Greater than 1 enlarges, less than 1 shrinks; an expression is read once")),
      // Turned about the same Base Point in the same edit (mitcad#2811).
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("Also turns the objects about the Base Point; positive turns counter-clockwise")),
      choiceInput(QStringLiteral("dimensions"), QObject::tr("Dimensions"), dimensionChoices, QStringLiteral("scale"))
          .withTooltip(QObject::tr("Scale with Geometry: the objects' dimensions scale too; Keep Values: they stay")),
      checkInput(QStringLiteral("copy"), QObject::tr("Create Copy"), false)
          .withTooltip(QObject::tr("Scales a copy and leaves the objects as they are")),
  };
  // The objects of the last definition built, for the preview's log lines.
  const auto objects = std::make_shared<QStringList>();
  def.build = [&c, objects](const CommandState& s, const CommandContext&) -> Built {
    QJsonObject cmd = base(c, "sketch.scale");
    objects->clear();
    for (const SelectionItem& item : s.items(QStringLiteral("entities"))) {
      *objects << item.name;
    }
    const double factor = s.value(QStringLiteral("factor"));
    if (!std::isfinite(factor) || factor <= 0.0) {
      return Built::failure(QObject::tr("The scale factor must be greater than zero."), QStringLiteral("factor"));
    }
    // The turn (mitcad#2811), in radians; 0 is left out, the scale alone.
    const double angle = s.value(QStringLiteral("angle"));
    if (!std::isfinite(angle)) {
      return Built::failure(QObject::tr("The angle must be a number."), QStringLiteral("angle"));
    }
    cmd.insert(QStringLiteral("entities"), QJsonArray::fromStringList(*objects));
    cmd.insert(QStringLiteral("factor"), factor);
    if (angle != 0.0) {
      cmd.insert(QStringLiteral("angle"), angle);
    }
    const Selection& center = s.items(QStringLiteral("center"));
    if (!center.isEmpty()) {
      cmd.insert(QStringLiteral("center"), snapPickInput(center.first()));
    }
    const QString dimensions = s.choice(QStringLiteral("dimensions"));
    cmd.insert(QStringLiteral("dimensions"), dimensions.isEmpty() ? QStringLiteral("scale") : dimensions);
    cmd.insert(QStringLiteral("copy"), s.checked(QStringLiteral("copy")));
    return Built::of(cmd);
  };
  // For UI tests, once a preview is shown: "Preview Sketch Scale
  // positions: p4 (-10.000, 0.000), ...", "Preview Sketch Scale sizes: c3
  // radius 7.500, k8 15.000" and, with Create Copy, "Preview Sketch Scale
  // copies: c12 radius 7.500". The notes of the answer (the ties to the
  // rest removed) are shown as every sketch command's are.
  const QString commandName = def.name;
  def.sketchPreviewShown = [&c, objects, commandName](const QJsonObject& answer) {
    if (answer.isEmpty()) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Preview %1 positions: %2")
                              .arg(commandName, pointPositions(c.commandTarget().model(), *objects));
    qDebug().noquote() << QStringLiteral("Preview %1 sizes: %2")
                              .arg(commandName, curveSizes(c.commandTarget().model(), *objects));
    QStringList made;
    for (const QJsonValue& id : answer.value(QStringLiteral("made")).toArray()) {
      made << id.toString();
    }
    if (!made.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Preview %1 copies: %2")
                                .arg(commandName, curveSizes(c.commandTarget().model(), made));
    }
  };
  registry.add(def);
}

// --- Patterns, offsets and texts edited afterwards (P3, P4)

// The item of the selection an edit panel works on, by the model's lookup.
template <class Lookup>
std::function<bool(const SelectionItem&)> editable(SketchController& c, Lookup lookup) {
  return [&c, lookup](const SelectionItem& item) {
    return item.owner == c.uid() && lookup(c.model(), item.name) != nullptr;
  };
}

// A text's input also takes a region its contours bound, selected before
// the command (the context menu's or a double-click's Edit Text inside a
// letter or its counter, mitcad#1369), as the text's curve; clicks in the
// panel still pick its outline.
InputDef textInputFor(InputDef input, SketchController& c) {
  return input.withAlsoTakes(SelectKind::Profile).withConvert([&c](const SelectionItem& item) {
    return sketch::textSelectionItem(c.model(), item);
  });
}

void addEditPattern(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.edit_pattern", QObject::tr("Edit Pattern"), "circular-pattern",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("The quantity, angle or spacing of a sketch pattern, picked by one of its curves");
  def.keywords = {QStringLiteral("pattern quantity")};
  const auto lookup = [](const sketch::SketchModel& m, const QString& id) { return m.patternOf(id); };
  const auto circular = [](const CommandState& s) { return s.choice(QStringLiteral("kind")) == QStringLiteral("circular"); };
  const auto rectangular = [](const CommandState& s) {
    return s.choice(QStringLiteral("kind")) == QStringLiteral("rectangular");
  };
  InputDef direction2 = lineOrAxisInput(QStringLiteral("direction2"), QObject::tr("Direction 2"), 0, c)
                            .withTooltip(QObject::tr("A line or a sketch axis; none picked: the pattern's own"))
                            .withVisible([rectangular](const CommandState& s) {
                              return rectangular(s) && !s.checked(QStringLiteral("square2"));
                            });
  // Loaded from the pattern (mitcad#1969): an empty row says the stored
  // second direction stays. Whether the pattern had one is noted as the
  // panel opens: the sketch drawn has the last preview in it (none after
  // At Right Angles), while a build reads the sketch before it
  // (mitcad#3146).
  direction2.emptyShows = [](const CommandState& s) {
    const bool stored = s.object(QStringLiteral("stored")).value(QStringLiteral("direction2")).toBool();
    return std::make_pair(stored ? QObject::tr("As Stored") : QString(), QColor());
  };
  def.inputs = {
      selectionInput(QStringLiteral("entity"), QObject::tr("Pattern"), SelectKind::SketchCurve | SelectKind::SketchPoint,
                     1, 1)
          .withAccepts(editable(c, lookup))
          .withTooltip(QObject::tr("A curve or point of the sketch pattern to change")),
      // A rectangular pattern's Distance Type (mitcad#3957), loaded from
      // the pattern; Fit to Extent hides its quantity, which the model
      // computes.
      sketchDistanceType(QStringLiteral("distance_type1"), QObject::tr("Distance Type"), rectangular),
      valueInput(QStringLiteral("quantity"), QObject::tr("Quantity"), ValueKind::Unitless, QStringLiteral("3"))
          .withStepMinimum(1)
          .withTooltip(QObject::tr("The number of instances, the originals included; a rectangular pattern's in "
                                   "its first direction"))
          .withVisible([rectangular](const CommandState& s) {
            return !(rectangular(s) && fitsToExtent(s, QStringLiteral("1")));
          }),
  };
  // A circular pattern's Total Angle, Symmetric, Flip and radial rows
  // (mitcad#2693), as Circular Pattern has them.
  def.inputs += circularPatternInputs(circular);
  def.inputs += {
      sketchLengthInput(QStringLiteral("1"), QObject::tr("Spacing"), QString(), rectangular),
      minimumGapInput(QStringLiteral("1"), QObject::tr("Minimum Gap"), rectangular),
      flipInput(QStringLiteral("flip1"), QObject::tr("Flip"))
          .withTooltip(QObject::tr("Copies against the direction"))
          .withVisible(rectangular),
      // The second direction (mitcad#1969): at right angles to the
      // pattern's direction, or along a picked line or axis; with none
      // picked, the stored one is kept.
      checkInput(QStringLiteral("square2"), QObject::tr("At Right Angles"), true)
          .withTooltip(QObject::tr("The second direction at right angles to the first; off: along Direction 2"))
          .withVisible(rectangular),
      direction2,
      sketchDistanceType(QStringLiteral("distance_type2"), QObject::tr("Distance Type 2"), rectangular),
      valueInput(QStringLiteral("quantity2"), QObject::tr("Quantity 2"), ValueKind::Unitless, QStringLiteral("1")).withStepMinimum(1)
          .withTooltip(acrossDirection())
          .withVisible([rectangular](const CommandState& s) {
            return rectangular(s) && !fitsToExtent(s, QStringLiteral("2"));
          }),
      sketchLengthInput(QStringLiteral("2"), QObject::tr("Spacing 2"), QStringLiteral("2"), rectangular)
          .withTooltip(acrossDirection()),
      minimumGapInput(QStringLiteral("2"), QObject::tr("Minimum Gap 2"), rectangular),
      flipInput(QStringLiteral("flip2"), QObject::tr("Flip 2"))
          .withTooltip(QObject::tr("Copies against the second direction"))
          .withVisible(rectangular),
  };
  // A rectangular pattern's guide curve and size increment (mitcad#3525),
  // loaded from the pattern; cleared, they are taken away.
  def.inputs += guideAndSizeInputs(c, rectangular);
  def.init = [&c](CommandState& s, const CommandContext&) {
    const Selection& picked = s.items(QStringLiteral("entity"));
    const sketch::PatternData* p = picked.isEmpty() ? nullptr : c.model().patternOf(picked.first().name);
    if (p == nullptr) {
      return;
    }
    s.setChoice(QStringLiteral("kind"), p->type);
    s.setText(QStringLiteral("quantity"), QString::number(p->count));
    if (p->type == QStringLiteral("circular")) {
      // The stored signed angle with Flip off, as Rectangular Pattern's
      // spacings; the radial spacing stays at its default until the
      // pattern has one (mitcad#2693).
      s.setText(QStringLiteral("angle"), p->values.value(0));
      s.setChecked(QStringLiteral("symmetric"), p->symmetric);
      s.setChecked(QStringLiteral("flip"), false);
      s.setText(QStringLiteral("radial_quantity"), QString::number(p->count2));
      if (p->values.size() > 1) {
        s.setText(QStringLiteral("radial_spacing"), p->values.value(1));
      }
    } else {
      s.setText(QStringLiteral("quantity2"), QString::number(p->count2));
      s.setChecked(QStringLiteral("square2"), !p->direction2.has_value());
      s.setItems(QStringLiteral("direction2"), {});
      s.setObject(QStringLiteral("stored"), QJsonObject{{QStringLiteral("direction2"), p->direction2.has_value()}});
      s.setText(QStringLiteral("distance1"), p->values.value(0));
      s.setText(QStringLiteral("distance2"), p->values.value(1));
      s.setChecked(QStringLiteral("flip1"), false);
      s.setChecked(QStringLiteral("flip2"), false);
      // The Distance Types and Minimum Gaps (mitcad#3957).
      s.setChoice(QStringLiteral("distance_type1"), p->distanceType1);
      s.setChoice(QStringLiteral("distance_type2"), p->distanceType2);
      if (!p->gap1.isEmpty()) {
        s.setText(QStringLiteral("gap1"), p->gap1);
        s.setText(QStringLiteral("gap2"), p->gap2);
      }
      // The guide and the size increment (mitcad#3525).
      const auto pick = [&c](SelectKind kind, const QString& name) {
        Selection picked;
        if (!name.isEmpty()) {
          SelectionItem item;
          item.kind = kind;
          item.owner = c.uid();
          item.name = name;
          picked.append(item);
        }
        return picked;
      };
      s.setItems(QStringLiteral("guide"), pick(SelectKind::SketchCurve, p->guideCurve));
      s.setItems(QStringLiteral("guided_point"), pick(SelectKind::SketchPoint, p->guidePoint));
      s.setItems(QStringLiteral("size_dimension"), pick(SelectKind::SketchDimension, p->sizeDimension));
      if (!p->sizeDimension.isEmpty()) {
        s.setText(QStringLiteral("size_increment"), p->values.value(2));
      }
    }
  };
  // Built against the sketch as it was before the last preview
  // (mitcad#3146): the pattern's second direction there is the stored one.
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    const Selection& picked = s.items(QStringLiteral("entity"));
    const sketch::PatternData* p = picked.isEmpty() ? nullptr : c.model().patternOf(picked.first().name);
    if (p == nullptr) {
      return Built::failure(QObject::tr("Pick a curve of a pattern."), QStringLiteral("entity"));
    }
    const int n1 = static_cast<int>(std::lround(s.value(QStringLiteral("quantity"))));
    QJsonObject cmd = base(c, "sketch.edit_pattern");
    cmd.insert(QStringLiteral("pattern"), p->id);
    if (p->type == QStringLiteral("circular")) {
      if (const std::optional<Built> refused = addCircularOptions(s, cmd, true)) {
        return *refused;
      }
    } else {
      // A Fit to Extent direction's quantity is the model's (mitcad#3957):
      // the stored one is sent, which it does not read.
      const bool fit1 = fitsToExtent(s, QStringLiteral("1"));
      const bool fit2 = fitsToExtent(s, QStringLiteral("2"));
      const int m1 = fit1 ? std::max(1, p->count) : n1;
      const int n2 = fit2 ? std::max(1, p->count2)
                          : static_cast<int>(std::lround(s.value(QStringLiteral("quantity2"))));
      if (m1 < 1 || n2 < 1 || (!fit1 && !fit2 && m1 * n2 < 2)) {
        return Built::failure(QObject::tr("The quantities make no copies."), QStringLiteral("quantity"));
      }
      cmd.insert(QStringLiteral("count"), QJsonArray{m1, n2});
      cmd.insert(QStringLiteral("spacing"), signedSpacings(s));
      if (const std::optional<Built> refused = addDistanceTypes(s, cmd, true)) {
        return *refused;
      }
      if (s.checked(QStringLiteral("square2"))) {
        if (p->direction2) {
          cmd.insert(QStringLiteral("direction2"), QJsonValue::Null);
        }
      } else if (const std::optional<sketch::V2> v = patternDirection2(s, c)) {
        if (parallelDirections(p->direction, *v)) {
          return Built::failure(QObject::tr("Direction 2 runs along the pattern's direction: pick a line at an angle "
                                            "to it."),
                                QStringLiteral("direction2"));
        }
        cmd.insert(QStringLiteral("direction2"), QJsonArray{v->x, v->y});
      } else if (!p->direction2) {
        return Built::failure(QObject::tr("Pick a line or a sketch axis for Direction 2."), QStringLiteral("direction2"));
      }
      // Otherwise As Stored: left out, the pattern keeps it.
      if (const std::optional<Built> refused = addGuideAndSize(s, cmd, n2, p)) {
        return *refused;
      }
    }
    return Built::of(cmd);
  };
  def.describe = [&c](const CommandState& s, const CommandContext&) {
    const Selection& picked = s.items(QStringLiteral("entity"));
    const sketch::PatternData* p = picked.isEmpty() ? nullptr : c.model().patternOf(picked.first().name);
    return QStringLiteral("Edited pattern %1: %2 in all")
        .arg(p != nullptr ? p->id : QString())
        .arg(s.choice(QStringLiteral("kind")) == QStringLiteral("rectangular")
                 ? std::lround(s.value(QStringLiteral("quantity"))) * std::lround(s.value(QStringLiteral("quantity2")))
                 : circularInstances(s));
  };
  // Where the copies are once a preview is shown, as Rectangular Pattern
  // logs them (mitcad#1969: the stored second direction kept): "Preview
  // Edit Pattern copies: p9 (-10.000, -15.000), …". The pattern is the one
  // whose copies the answer lists (`made`).
  const QString commandName = def.name;
  def.sketchPreviewShown = [&c, commandName](const QJsonObject& answer) {
    const QJsonArray made = answer.value(QStringLiteral("made")).toArray();
    const sketch::PatternData* p = made.isEmpty() ? nullptr : c.model().patternOf(made.at(0).toString());
    if (p == nullptr) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Preview %1 copies: %2").arg(commandName, pointPositions(c.model(), p->copies));
    // The copies' sizes, as Rectangular Pattern logs them (mitcad#3525).
    qDebug().noquote() << QStringLiteral("Preview %1 sizes: %2").arg(commandName, curveSizes(c.model(), p->copies));
  };
  registry.add(def);
}

void addEditOffset(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.edit_offset", QObject::tr("Edit Offset"), "offset",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("The distance, side or corners of an offset, picked by one of the curves it made");
  const auto lookup = [](const sketch::SketchModel& m, const QString& id) { return m.offsetOf(id); };
  // Whether the picked offset ran to both sides as the panel opened
  // (mitcad#3215): the previews and OK may change that (mitcad#3374).
  const auto paired = [](const CommandState& s) {
    return s.object(QStringLiteral("stored")).value(QStringLiteral("pair")).toBool();
  };
  // Direction on every offset (mitcad#3374): One Side makes a pair an offset
  // to one side, Two Sides and Symmetric make an offset to one side a pair.
  def.inputs = {
      selectionInput(QStringLiteral("curve"), QObject::tr("Offset"), SelectKind::SketchCurve, 1, 1)
          .withAccepts(editable(c, lookup))
          .withTooltip(QObject::tr("A curve the offset made, which picks the offset to change")),
      offsetDirectionInput(),
      valueInput(QStringLiteral("distance"), QObject::tr("Offset Distance"), ValueKind::Length, QStringLiteral("5"))
          .withTooltip(QObject::tr("The distance of the offset curves from their source")),
      offsetDistance2Input().withVisible(
          [](const CommandState& s) { return s.choice(QStringLiteral("direction")) == kOffsetTwoSides; }),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withVisible([](const CommandState& s) {
        return s.choice(QStringLiteral("direction")) != kOffsetSymmetric;
      }),
      offsetCornersInput(),
  };
  def.init = [&c](CommandState& s, const CommandContext&) {
    const Selection& picked = s.items(QStringLiteral("curve"));
    const sketch::OffsetData* o = picked.isEmpty() ? nullptr : c.model().offsetOf(picked.first().name);
    if (o != nullptr) {
      s.setText(QStringLiteral("distance"), o->expression);
      s.setChoice(QStringLiteral("corners"), o->round ? QStringLiteral("round") : QStringLiteral("sharp"));
      // The pair opens from either side: the picked side's distance first,
      // the other side's as Offset Distance 2. An offset to one side made
      // Two Sides starts with its own distance on the other side too.
      const sketch::OffsetData* other = c.model().otherSideOf(*o);
      s.setObject(QStringLiteral("stored"), QJsonObject{{QStringLiteral("pair"), other != nullptr}});
      if (other != nullptr) {
        s.setChoice(QStringLiteral("direction"), o->symmetric ? kOffsetSymmetric : kOffsetTwoSides);
        s.setText(QStringLiteral("distance2"), other->expression);
      } else {
        s.setChoice(QStringLiteral("direction"), kOffsetOneSide);
        s.setText(QStringLiteral("distance2"), o->expression);
      }
    }
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    const Selection& picked = s.items(QStringLiteral("curve"));
    const sketch::OffsetData* o = picked.isEmpty() ? nullptr : c.model().offsetOf(picked.first().name);
    if (o == nullptr) {
      return Built::failure(QObject::tr("Pick a curve an offset made."), QStringLiteral("curve"));
    }
    QJsonObject cmd = base(c, "sketch.edit_offset");
    cmd.insert(QStringLiteral("offset"), o->id);
    cmd.insert(QStringLiteral("distance"), s.expression(QStringLiteral("distance")));
    cmd.insert(QStringLiteral("corners"), s.choice(QStringLiteral("corners")));
    // The direction always (mitcad#3374): the model turns an offset to one
    // side into a pair and a pair into one side. Symmetric has one distance
    // and no Flip.
    const QString direction = s.choice(QStringLiteral("direction"));
    cmd.insert(QStringLiteral("direction"), direction);
    if (direction == kOffsetTwoSides) {
      if (const std::optional<Built> refused = offsetDistance2Refused(s)) {
        return *refused;
      }
      cmd.insert(QStringLiteral("distance2"), s.expression(QStringLiteral("distance2")));
    }
    if (direction != kOffsetSymmetric) {
      cmd.insert(QStringLiteral("flip"), s.checked(QStringLiteral("flip")));
    }
    return Built::of(cmd);
  };
  def.describe = [&c, paired](const CommandState& s, const CommandContext&) {
    const Selection& picked = s.items(QStringLiteral("curve"));
    const sketch::OffsetData* o = picked.isEmpty() ? nullptr : c.model().offsetOf(picked.first().name);
    const QString direction = s.choice(QStringLiteral("direction"));
    const QString sides =
        direction == kOffsetTwoSides
            ? QStringLiteral(", %1 on the other side").arg(s.expression(QStringLiteral("distance2")))
        : direction == kOffsetSymmetric ? QStringLiteral(", symmetric")
        : paired(s)                     ? QStringLiteral(", one side")
                                        : QString();
    const bool flipped = s.checked(QStringLiteral("flip")) && direction != kOffsetSymmetric;
    return QStringLiteral("Edited offset %1: %2%3%4%5")
        .arg(o != nullptr ? o->id : QString(), s.expression(QStringLiteral("distance")), sides,
             flipped ? QStringLiteral(", flipped") : QString(),
             s.choice(QStringLiteral("corners")) == QStringLiteral("round") ? QStringLiteral(", round corners")
                                                                              : QString());
  };
  def.sketchPreviewShown = offsetPreviewLog(c, def.name);
  registry.add(def);
}

// Edit Rho (mitcad#2236): a conic's Rho, from its right-click menu or a
// double-click on it.
void addEditRho(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.edit_rho", QObject::tr("Edit Rho"), "conic", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("The Rho of a conic: 0.5 a parabola, less an ellipse, more a hyperbola");
  def.keywords = {QStringLiteral("conic rho shoulder")};
  const auto lookup = [](const sketch::SketchModel& m, const QString& id) -> const sketch::CurveData* {
    const sketch::CurveData* curve = m.curve(id);
    return curve != nullptr && curve->isConic() && !curve->reference ? curve : nullptr;
  };
  def.inputs = {
      selectionInput(QStringLiteral("curve"), QObject::tr("Conic"), SelectKind::SketchCurve, 1, 1)
          .withAccepts(editable(c, lookup))
          .withTooltip(QObject::tr("The conic curve whose Rho to change")),
      valueInput(QStringLiteral("rho"), QObject::tr("Rho"), ValueKind::Unitless, QStringLiteral("0.5"))
          .withTooltip(QObject::tr("Between 0 and 1: a number, a parameter's name or an expression")),
  };
  def.init = [&c, lookup](CommandState& s, const CommandContext&) {
    const Selection& picked = s.items(QStringLiteral("curve"));
    const sketch::CurveData* conic = picked.isEmpty() ? nullptr : lookup(c.model(), picked.first().name);
    if (conic != nullptr) {
      s.setText(QStringLiteral("rho"), conic->rhoExpression.isEmpty() ? QString::number(conic->rho, 'g', 10)
                                                                      : conic->rhoExpression);
    }
  };
  def.build = [&c, lookup](const CommandState& s, const CommandContext&) -> Built {
    const Selection& picked = s.items(QStringLiteral("curve"));
    const sketch::CurveData* conic = picked.isEmpty() ? nullptr : lookup(c.model(), picked.first().name);
    if (conic == nullptr) {
      return Built::failure(QObject::tr("Pick a conic."), QStringLiteral("curve"));
    }
    QJsonObject cmd = base(c, "sketch.set_rho");
    cmd.insert(QStringLiteral("curve"), conic->id);
    cmd.insert(QStringLiteral("rho"), sketch::conicRhoValue(s.expression(QStringLiteral("rho"))));
    return Built::of(cmd);
  };
  // "Edited conic c5: Rho 0.7", for the UI tests.
  def.describe = [&c, lookup](const CommandState& s, const CommandContext&) {
    const Selection& picked = s.items(QStringLiteral("curve"));
    const sketch::CurveData* conic = picked.isEmpty() ? nullptr : lookup(c.model(), picked.first().name);
    return QStringLiteral("Edited conic %1: Rho %2")
        .arg(conic != nullptr ? conic->id : QString(), s.expression(QStringLiteral("rho")));
  };
  registry.add(def);
}

// QR codes (mitcad#473): the error correction levels.
const QVector<QPair<QString, QString>> kCodeLevels = {
    {QStringLiteral("L"), QStringLiteral("L (7 %)")},
    {QStringLiteral("M"), QStringLiteral("M (15 %)")},
    {QStringLiteral("Q"), QStringLiteral("Q (25 %)")},
    {QStringLiteral("H"), QStringLiteral("H (30 %)")},
};

// QR Code (mitcad#473): a QR code of a content in the sketch, its modules
// a size, its lower left corner at a point (`sketch.add_code`).
void addQrCode(CommandRegistry& registry, SketchController& c) {
  CommandDef def =
      sketchCommand("sketch.add_code", QObject::tr("QR Code"), "qr-code", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("A QR code of a text or an address; its dark modules are profiles to extrude");
  def.keywords = {QStringLiteral("qr"), QStringLiteral("code"), QStringLiteral("barcode"), QStringLiteral("url")};
  def.inputs = {
      textInput(QStringLiteral("content"), QObject::tr("Content"))
          .withTooltip(QObject::tr("The text or web address the code reads as")),
      valueInput(QStringLiteral("module"), QObject::tr("Module Size"), ValueKind::Length, QStringLiteral("1 mm"))
          .withTooltip(QObject::tr("The side of one square of the code")),
      choiceInput(QStringLiteral("ecc"), QObject::tr("Error Correction"), kCodeLevels, QStringLiteral("M"))
          .withTooltip(QObject::tr("How much of the code may be lost and it still reads")),
      valueInput(QStringLiteral("x"), QObject::tr("Corner X"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Where the code's lower left corner is along the sketch's x axis")),
      valueInput(QStringLiteral("y"), QObject::tr("Corner Y"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Where the code's lower left corner is along the sketch's y axis")),
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    const QString content = s.text(QStringLiteral("content"));
    if (content.isEmpty()) {
      return Built::failure(QObject::tr("Type the code's content."), QStringLiteral("content"));
    }
    const double module = s.value(QStringLiteral("module"));
    if (!(module > 0.0)) {
      return Built::failure(QObject::tr("The module size must be greater than zero."), QStringLiteral("module"));
    }
    QJsonObject cmd = base(c, "sketch.add_code");
    cmd.insert(QStringLiteral("text"), content);
    // Module Size, Corner X and Corner Y as their expressions: a parameter
    // or a formula stays with the code, a plain number is its own
    // (mitcad#4390). An empty or invalid corner is 0, as before.
    cmd.insert(QStringLiteral("module"), s.expression(QStringLiteral("module")));
    cmd.insert(QStringLiteral("ecc"), s.choice(QStringLiteral("ecc")));
    const auto corner = [&s](const QString& id) -> QJsonValue {
      return std::isnan(s.value(id)) ? QJsonValue(0.0) : QJsonValue(s.expression(id));
    };
    cmd.insert(QStringLiteral("at"), QJsonArray{corner(QStringLiteral("x")), corner(QStringLiteral("y"))});
    return Built::of(cmd);
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    return QStringLiteral("Added QR code \"%1\", module %2, level %3")
        .arg(s.text(QStringLiteral("content")), number(s.value(QStringLiteral("module"))),
             s.choice(QStringLiteral("ecc")));
  };
  registry.add(def);
}

// Edit Text's and Edit QR Code's Position X and Y (mitcad#1911): where a
// text without a frame or a path is (its anchor, the model's `at`), a
// code's lower left corner; a changed one is sent as `at`.
InputDef positionInput(const QString& id, const QString& label) {
  return valueInput(id, label, ValueKind::Length, QStringLiteral("0 mm"))
      .withTooltip(QObject::tr("Where the text's anchor is in the sketch; a QR code's lower left corner"));
}

// The panel's Position from the text, and which text it was filled from
// (fillOnPick, mitcad#3084).
void setPosition(CommandState& s, const sketch::TextData& text, const CommandContext& context) {
  if (const auto at = sketch::freeTextPosition(text)) {
    const double unit = context.unitMillimetres();
    // A coordinate that follows a parameter shows its formula (mitcad#4328).
    s.setText(QStringLiteral("x"),
              text.xExpression.isEmpty() ? QString::number(at->x / unit, 'g', 12) : text.xExpression);
    s.setText(QStringLiteral("y"),
              text.yExpression.isEmpty() ? QString::number(at->y / unit, 'g', 12) : text.yExpression);
  }
  s.setObject(QStringLiteral("opened"), QJsonObject{{QStringLiteral("id"), text.id}});
}

// Whether the panel was filled from text `id` (setPosition).
bool filledFrom(const CommandState& s, const QString& id) {
  return s.object(QStringLiteral("opened")).value(QStringLiteral("id")).toString() == id;
}

// A changed Position as `at`. The build reads the sketch as it was before
// the last preview (mitcad#3146), so the text's `at` is its own, not the
// one a preview moved it to.
// A place that follows a parameter, or a formula typed, goes as the typed
// expressions, so that the text keeps following them; a number typed over
// a formula replaces it (mitcad#4328).
void insertChangedPosition(QJsonObject& cmd, const CommandState& s, const sketch::TextData& text) {
  if (sketch::positionAsExpressions(text, s.text(QStringLiteral("x")), s.text(QStringLiteral("y")))) {
    cmd.insert(QStringLiteral("at"),
               QJsonArray{s.expression(QStringLiteral("x")), s.expression(QStringLiteral("y"))});
    return;
  }
  if (const auto at = sketch::changedTextPosition(text, s.value(QStringLiteral("x")), s.value(QStringLiteral("y")))) {
    cmd.insert(QStringLiteral("at"), QJsonArray{at->x, at->y});
  }
}

// A text picked in the panel after it opened (mitcad#3084): the panel
// filled from it as from one selected before (`fill`, the command's
// init), its values evaluated again; the text it was filled from already
// keeps what was typed.
std::function<void(const SelectionItem&, CommandState&, const CommandContext&)>
fillOnPick(SketchController& c, const QString& input,
           std::function<const sketch::TextData*(const sketch::SketchModel&, const QString&)> lookup,
           std::function<void(CommandState&, const sketch::TextData&, const CommandContext&)> fill,
           QStringList values) {
  return [&c, input, lookup, fill, values](const SelectionItem&, CommandState& s, const CommandContext& context) {
    const Selection& picked = s.items(input);
    if (picked.isEmpty() || filledFrom(s, picked.first().name)) {
      return;
    }
    const sketch::TextData* t = lookup(c.model(), picked.first().name);
    if (t == nullptr) {
      return;
    }
    fill(s, *t, context);
    for (const QString& value : values) {
      s.setValue(value, std::numeric_limits<double>::quiet_NaN()); // evaluated again
    }
  };
}

// Edit QR Code (mitcad#473): a code's content, module size and error
// correction (`sketch.edit_code`); a double-click on the code opens it.
void addEditCode(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.edit_code", QObject::tr("Edit QR Code"), "qr-code",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("A QR code's content, module size and error correction");
  const auto lookup = [](const sketch::SketchModel& m, const QString& id) -> const sketch::TextData* {
    const sketch::TextData* t = m.text(id);
    return t != nullptr && t->code ? t : nullptr;
  };
  const auto fill = [](CommandState& s, const sketch::TextData& t, const CommandContext& context) {
    s.setText(QStringLiteral("content"), t.text);
    // A size that follows a parameter shows its formula (mitcad#4328).
    s.setText(QStringLiteral("module"), t.heightExpression.isEmpty()
                                            ? QString::number(t.height / context.unitMillimetres(), 'g', 12)
                                            : t.heightExpression);
    s.setChoice(QStringLiteral("ecc"), t.ecc);
    setPosition(s, t, context);
  };
  def.inputs = {
      textInputFor(selectionInput(QStringLiteral("code"), QObject::tr("QR Code"), SelectKind::SketchCurve, 1, 1)
                       .withAccepts(editable(c, lookup))
                       .withTooltip(QObject::tr("The QR code of the sketch to change, picked by its outline")),
                   c)
          .withOnPick(fillOnPick(c, QStringLiteral("code"), lookup, fill,
                                 {QStringLiteral("module"), QStringLiteral("x"), QStringLiteral("y")}),
                      false),
      textInput(QStringLiteral("content"), QObject::tr("Content"))
          .withTooltip(QObject::tr("The text or web address the code reads as")),
      valueInput(QStringLiteral("module"), QObject::tr("Module Size"), ValueKind::Length, QStringLiteral("1 mm"))
          .withTooltip(QObject::tr("The side of one square of the code")),
      choiceInput(QStringLiteral("ecc"), QObject::tr("Error Correction"), kCodeLevels, QStringLiteral("M"))
          .withTooltip(QObject::tr("How much of the code may be lost and it still reads")),
      // Where the code's lower left corner is (mitcad#1911).
      positionInput(QStringLiteral("x"), QObject::tr("Position X")),
      positionInput(QStringLiteral("y"), QObject::tr("Position Y")),
  };
  def.init = [&c, lookup, fill](CommandState& s, const CommandContext& context) {
    const Selection& picked = s.items(QStringLiteral("code"));
    const sketch::TextData* t = picked.isEmpty() ? nullptr : lookup(c.model(), picked.first().name);
    if (t == nullptr) {
      return;
    }
    fill(s, *t, context);
  };
  def.build = [&c, lookup](const CommandState& s, const CommandContext&) -> Built {
    const Selection& picked = s.items(QStringLiteral("code"));
    const sketch::TextData* code = picked.isEmpty() ? nullptr : lookup(c.model(), picked.first().name);
    if (code == nullptr) {
      return Built::failure(QObject::tr("Pick a QR code."), QStringLiteral("code"));
    }
    const QString content = s.text(QStringLiteral("content"));
    if (content.isEmpty()) {
      return Built::failure(QObject::tr("Type the code's content."), QStringLiteral("content"));
    }
    QJsonObject cmd = base(c, "sketch.edit_code");
    cmd.insert(QStringLiteral("id"), picked.first().name);
    cmd.insert(QStringLiteral("text"), content);
    // Its expression: a parameter or formula is kept (mitcad#4328).
    cmd.insert(QStringLiteral("module"), s.expression(QStringLiteral("module")));
    cmd.insert(QStringLiteral("ecc"), s.choice(QStringLiteral("ecc")));
    insertChangedPosition(cmd, s, *code);
    return Built::of(cmd);
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    const Selection& picked = s.items(QStringLiteral("code"));
    return QStringLiteral("Edited QR code %1: \"%2\", module %3, level %4")
        .arg(picked.isEmpty() ? QString() : picked.first().name, s.text(QStringLiteral("content")),
             number(s.value(QStringLiteral("module"))), s.choice(QStringLiteral("ecc")));
  };
  registry.add(def);
}

// --- Equation curves (mitcad#2237)

// Whether the panel's Mode is `mode`.
std::function<bool(const CommandState&)> equationModeIs(const char* mode) {
  return [mode](const CommandState& s) { return s.choice(QStringLiteral("mode")) == QLatin1String(mode); };
}

// The suffix of the range inputs the panel's Mode and Variable use
// (mitcad#2264): `_x` for a length range (an explicit curve's, a
// parametric curve's length t), `_a` for an angle range (a polar
// curve's, a parametric curve's angle t), `_t` for a parametric curve's
// plain t.
QString equationRange(const CommandState& s) {
  const QString mode = s.choice(QStringLiteral("mode"));
  const QString unit = s.choice(QStringLiteral("variable_unit"));
  if (mode == QLatin1String("polar")) {
    return QStringLiteral("_a");
  }
  if (mode == QLatin1String("parametric")) {
    if (unit == QLatin1String("length")) {
      return QStringLiteral("_x");
    }
    return unit == QLatin1String("angle") ? QStringLiteral("_a") : QStringLiteral("_t");
  }
  return QStringLiteral("_x");
}

// Whether the range inputs of `suffix` are the ones shown.
std::function<bool(const CommandState&)> equationRangeIs(const char* suffix) {
  return [suffix](const CommandState& s) { return equationRange(s) == QLatin1String(suffix); };
}

// The inputs Equation Curve and Edit Equation Curve share: Mode, Variable
// (what the variable is, mitcad#2264), the mode's formulas (their
// variable a known name in Edit Formula), the range in the variable's
// units (a length for an explicit curve's x or a length t, an angle for a
// polar curve's t or an angle t, else a plain number), Tolerance and
// Construction.
QVector<InputDef> equationInputs() {
  const QVector<QPair<QString, QString>> modes = {
      {QStringLiteral("explicit"), QStringLiteral("Explicit: y(x)")},
      {QStringLiteral("parametric"), QStringLiteral("Parametric: x(t), y(t)")},
      {QStringLiteral("polar"), QStringLiteral("Polar: r(t)")}};
  const QVector<QPair<QString, QString>> units = {{QStringLiteral("none"), QStringLiteral("Plain number")},
                                                  {QStringLiteral("length"), QStringLiteral("Length")},
                                                  {QStringLiteral("angle"), QStringLiteral("Angle")}};
  const QString unit = QStringLiteral("variable_unit");
  const QString ofX = QObject::tr("A formula of x (in the length unit) and the parameters, such as x^2 / 20");
  const QString ofT = QObject::tr("A formula of t and the parameters, such as 10 * cos(t); angles in radians");
  return {
      choiceInput(QStringLiteral("mode"), QObject::tr("Mode"), modes, QStringLiteral("explicit"))
          .withTooltip(QObject::tr("Explicit: y of x; Parametric: x and y of t; Polar: the radius r of the angle t")),
      choiceInput(unit, QObject::tr("Variable"), units, QStringLiteral("none"))
          .withTooltip(QObject::tr("What x or t is in the formulas and the range: a plain number, a length or an angle")),
      textInput(QStringLiteral("y"), QObject::tr("y(x)"), QStringLiteral("x^2/20"))
          .withFormulaVariable(QStringLiteral("x"), unit)
          .withVisible(equationModeIs("explicit"))
          .withTooltip(ofX),
      textInput(QStringLiteral("xt"), QObject::tr("x(t)"), QStringLiteral("10*cos(t)"))
          .withFormulaVariable(QStringLiteral("t"), unit)
          .withVisible(equationModeIs("parametric"))
          .withTooltip(ofT),
      textInput(QStringLiteral("yt"), QObject::tr("y(t)"), QStringLiteral("10*sin(t)"))
          .withFormulaVariable(QStringLiteral("t"), unit)
          .withVisible(equationModeIs("parametric"))
          .withTooltip(ofT),
      textInput(QStringLiteral("r"), QObject::tr("r(t)"), QStringLiteral("2 + t"))
          .withFormulaVariable(QStringLiteral("t"), unit)
          .withVisible(equationModeIs("polar"))
          .withTooltip(QObject::tr("The radius as a formula of the angle t, in radians, and the parameters")),
      valueInput(QStringLiteral("start_x"), QObject::tr("Start"), ValueKind::Length, QStringLiteral("-10 mm"))
          .withVisible(equationRangeIs("_x"))
          .withTooltip(QObject::tr("Where x starts")),
      valueInput(QStringLiteral("end_x"), QObject::tr("End"), ValueKind::Length, QStringLiteral("10 mm"))
          .withVisible(equationRangeIs("_x"))
          .withTooltip(QObject::tr("Where x ends, beyond its start")),
      valueInput(QStringLiteral("start_t"), QObject::tr("Start"), ValueKind::Unitless, QStringLiteral("0"))
          .withVisible(equationRangeIs("_t"))
          .withTooltip(QObject::tr("Where t starts, a plain number")),
      valueInput(QStringLiteral("end_t"), QObject::tr("End"), ValueKind::Unitless, QStringLiteral("2*PI"))
          .withVisible(equationRangeIs("_t"))
          .withTooltip(QObject::tr("Where t ends, beyond its start")),
      valueInput(QStringLiteral("start_a"), QObject::tr("Start"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withVisible(equationRangeIs("_a"))
          .withTooltip(QObject::tr("The angle t starts at")),
      valueInput(QStringLiteral("end_a"), QObject::tr("End"), ValueKind::Angle, QStringLiteral("720 deg"))
          .withVisible(equationRangeIs("_a"))
          .withTooltip(QObject::tr("The angle t ends at, beyond its start")),
      valueInput(QStringLiteral("tolerance"), QObject::tr("Tolerance"), ValueKind::Length, QStringLiteral("0.01 mm"))
          .withExactDefault()
          .withTooltip(QObject::tr("How far the curve may be from its formulas; a smaller tolerance places more "
                                   "points")),
      checkInput(QStringLiteral("construction"), QObject::tr("Construction"), false)
          .withTooltip(QObject::tr("Construction geometry, left out of profiles")),
  };
}

// The fields of `sketch.equation_curve` and `sketch.edit_equation_curve`
// added to `cmd` from the panel, or what the panel still needs.
Built equationCommand(QJsonObject cmd, const CommandState& s) {
  const QString mode = s.choice(QStringLiteral("mode"));
  std::vector<std::pair<QString, QString>> formulas; // input, field
  const QString range = equationRange(s);            // the range inputs' suffix
  if (mode == QLatin1String("parametric")) {
    formulas = {{QStringLiteral("xt"), QStringLiteral("x")}, {QStringLiteral("yt"), QStringLiteral("y")}};
  } else if (mode == QLatin1String("polar")) {
    formulas = {{QStringLiteral("r"), QStringLiteral("r")}};
  } else {
    formulas = {{QStringLiteral("y"), QStringLiteral("y")}};
  }
  cmd.insert(QStringLiteral("mode"), mode.isEmpty() ? QStringLiteral("explicit") : mode);
  const QString unit = s.choice(QStringLiteral("variable_unit"));
  cmd.insert(QStringLiteral("variable_unit"), unit.isEmpty() ? QStringLiteral("none") : unit);
  for (const auto& [input, field] : formulas) {
    const QString text = s.text(input).trimmed();
    if (text.isEmpty()) {
      return Built::failure(QObject::tr("Type the formula %1.").arg(field), input);
    }
    cmd.insert(field, text);
  }
  const QString start = s.expression(QStringLiteral("start") + range).trimmed();
  if (start.isEmpty()) {
    return Built::failure(QObject::tr("Give the start of the range."), QStringLiteral("start") + range);
  }
  const QString end = s.expression(QStringLiteral("end") + range).trimmed();
  if (end.isEmpty()) {
    return Built::failure(QObject::tr("Give the end of the range."), QStringLiteral("end") + range);
  }
  cmd.insert(QStringLiteral("start"), start);
  cmd.insert(QStringLiteral("end"), end);
  const double tolerance = s.value(QStringLiteral("tolerance"));
  if (!(tolerance > 0.0)) {
    return Built::failure(QObject::tr("The tolerance must be greater than zero."), QStringLiteral("tolerance"));
  }
  cmd.insert(QStringLiteral("tolerance"), tolerance);
  cmd.insert(QStringLiteral("construction"), s.checked(QStringLiteral("construction")));
  return Built::of(cmd);
}

// An equation curve as the log shows it, for UI tests: "c12, 10 points from
// p4 (3.000, 0.000) to p13 (4.207, 5.225), open" (a closed one "from p4
// (10.000, 0.000), closed").
QString equationCurveText(const sketch::SketchModel& model, const QString& curve, const QStringList& points,
                          bool closed) {
  if (points.isEmpty()) {
    return QStringLiteral("%1, no points").arg(curve);
  }
  if (closed) {
    return QStringLiteral("%1, %2 points from %3, closed")
        .arg(curve)
        .arg(points.size())
        .arg(pointPositions(model, {points.first()}));
  }
  return QStringLiteral("%1, %2 points from %3 to %4, open")
      .arg(curve)
      .arg(points.size())
      .arg(pointPositions(model, {points.first()}), pointPositions(model, {points.last()}));
}

// What a preview of an equation curve made, for UI tests (the model's
// answer: its curve, points, closed and deviation).
std::function<void(const QJsonObject&)> equationPreviewLog(SketchController& c, const QString& name) {
  return [&c, name](const QJsonObject& answer) {
    if (answer.isEmpty()) {
      return;
    }
    QStringList points;
    for (const QJsonValue& p : answer.value(QStringLiteral("points")).toArray()) {
      points << p.toString();
    }
    qDebug().noquote() << QStringLiteral("Preview %1 curve: %2, deviation %3 mm")
                              .arg(name,
                                   equationCurveText(c.model(), answer.value(QStringLiteral("curve")).toString(),
                                                     points, answer.value(QStringLiteral("closed")).toBool()),
                                   QString::number(answer.value(QStringLiteral("deviation")).toDouble(), 'f', 4));
  };
}

// The panel's description of an equation curve: its mode, formulas and
// range ("parametric x = 10*cos(t), y = 10*sin(t), t from 0 to 2*PI"; a
// length or angle t "…, t a length from 0 mm to 10 mm", mitcad#2264).
QString equationDescription(const CommandState& s) {
  const QString mode = s.choice(QStringLiteral("mode"));
  const QString range = equationRange(s);
  const QString unit = s.choice(QStringLiteral("variable_unit"));
  if (mode == QLatin1String("parametric")) {
    const QString variable = unit == QLatin1String("length")  ? QStringLiteral("t a length")
                             : unit == QLatin1String("angle") ? QStringLiteral("t an angle")
                                                              : QStringLiteral("t");
    return QStringLiteral("parametric x = %1, y = %2, %3 from %4 to %5")
        .arg(s.text(QStringLiteral("xt")), s.text(QStringLiteral("yt")), variable,
             s.expression(QStringLiteral("start") + range), s.expression(QStringLiteral("end") + range));
  }
  if (mode == QLatin1String("polar")) {
    return QStringLiteral("polar r = %1, t from %2 to %3")
        .arg(s.text(QStringLiteral("r")), s.expression(QStringLiteral("start_a")), s.expression(QStringLiteral("end_a")));
  }
  return QStringLiteral("explicit y = %1, x from %2 to %3")
      .arg(s.text(QStringLiteral("y")), s.expression(QStringLiteral("start_x")), s.expression(QStringLiteral("end_x")));
}

// Equation Curve (mitcad#2237): a curve given by formulas of the design's
// parameters, a fit point spline through the points they place, within
// the tolerance; it follows the parameters (`sketch.equation_curve`).
void addEquationCurve(CommandRegistry& registry, SketchController& c) {
  CommandDef def =
      sketchCommand("sketch.equation_curve", QObject::tr("Equation Curve"), "equation-curve", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("A curve from formulas of the design's parameters, which it follows");
  def.keywords = {QStringLiteral("formula"), QStringLiteral("equation"), QStringLiteral("involute"),
                  QStringLiteral("spiral"), QStringLiteral("parametric"), QStringLiteral("polar"),
                  QStringLiteral("function")};
  def.inputs = equationInputs();
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    return equationCommand(base(c, "sketch.equation_curve"), s);
  };
  def.sketchPreviewShown = equationPreviewLog(c, def.name);
  def.describe = [](const CommandState& s, const CommandContext&) {
    return QStringLiteral("Added equation curve, %1").arg(equationDescription(s));
  };
  registry.add(def);
}

// Edit Equation Curve (mitcad#2237): an equation curve's mode, formulas,
// range, tolerance and construction (`sketch.edit_equation_curve`); a
// double-click on the curve and its right-click menu open it. Its start
// point, and an open curve's end point, keep their ids.
void addEditEquationCurve(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.edit_equation_curve", QObject::tr("Edit Equation Curve"), "equation-curve",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("An equation curve's formulas, range and tolerance");
  const auto lookup = [](const sketch::SketchModel& m, const QString& id) { return m.equationOf(id); };
  def.inputs = {selectionInput(QStringLiteral("curve"), QObject::tr("Equation Curve"), SelectKind::SketchCurve, 1, 1)
                    .withAccepts(editable(c, lookup))
                    .withTooltip(QObject::tr("The equation curve to change"))};
  for (const InputDef& input : equationInputs()) {
    def.inputs.push_back(input);
  }
  def.init = [&c](CommandState& s, const CommandContext& context) {
    const Selection& picked = s.items(QStringLiteral("curve"));
    const sketch::EquationData* e = picked.isEmpty() ? nullptr : c.model().equationOf(picked.first().name);
    const sketch::CurveData* curve = picked.isEmpty() ? nullptr : c.model().curve(picked.first().name);
    if (e == nullptr || curve == nullptr) {
      return;
    }
    s.setChoice(QStringLiteral("mode"), e->mode);
    s.setChoice(QStringLiteral("variable_unit"), e->variableUnit.isEmpty() ? QStringLiteral("none") : e->variableUnit);
    if (e->mode == QLatin1String("parametric")) {
      s.setText(QStringLiteral("xt"), e->x);
      s.setText(QStringLiteral("yt"), e->y);
    } else if (e->mode == QLatin1String("polar")) {
      s.setText(QStringLiteral("r"), e->r);
    } else {
      s.setText(QStringLiteral("y"), e->y);
    }
    const QString range = equationRange(s);
    // A bare number of a copied curve's range is in its own units
    // (mitcad#6908), a bare one in the field in the design's.
    s.setObject(QLatin1String(InputDef::kFormulaUnits), e->expressionUnits);
    const QString own = range == QLatin1String("_x")   ? e->expressionUnits.value(QStringLiteral("length")).toString()
                        : range == QLatin1String("_a") ? e->expressionUnits.value(QStringLiteral("angle")).toString()
                                                       : QString();
    s.setText(QStringLiteral("start") + range, numberWithUnit(e->start, own));
    s.setText(QStringLiteral("end") + range, numberWithUnit(e->end, own));
    s.setText(QStringLiteral("tolerance"), QString::number(e->tolerance / context.unitMillimetres(), 'g', 12));
    s.setChecked(QStringLiteral("construction"), curve->construction);
    // For UI tests: the curve where the sketch has it now.
    qDebug().noquote() << QStringLiteral("Edit Equation Curve opened on %1: %2")
                              .arg(e->mode, equationCurveText(c.model(), curve->id, curve->points, curve->closed));
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    const Selection& picked = s.items(QStringLiteral("curve"));
    if (picked.isEmpty() || c.model().equationOf(picked.first().name) == nullptr) {
      return Built::failure(QObject::tr("Pick an equation curve."), QStringLiteral("curve"));
    }
    QJsonObject cmd = base(c, "sketch.edit_equation_curve");
    cmd.insert(QStringLiteral("curve"), picked.first().name);
    return equationCommand(cmd, s);
  };
  def.sketchPreviewShown = equationPreviewLog(c, def.name);
  def.describe = [](const CommandState& s, const CommandContext&) {
    const Selection& picked = s.items(QStringLiteral("curve"));
    return QStringLiteral("Edited equation curve %1, %2")
        .arg(picked.isEmpty() ? QString() : picked.first().name, equationDescription(s));
  };
  registry.add(def);
}

// The settings of a sketch text, which Edit Text and the Text tool's panel
// share (mitcad#6990).
struct TextSource {
  // The text the panel sets, as it is without the panel's preview; null
  // while none is picked.
  std::function<const sketch::TextData*(const CommandState&)> text;
  // That text as the last preview laid it out; null without one.
  std::function<const sketch::TextData*(const CommandState&)> shown;
};

// The panel from the text: as it opens, or when a text is picked in it
// (mitcad#3084).
void fillText(SketchController& c, CommandState& s, const sketch::TextData& t, const CommandContext& context) {
  s.setText(QStringLiteral("content"), t.text);
  s.setText(QStringLiteral("value"), t.value);
  // A number that follows a parameter shows its formula (mitcad#4328).
  s.setText(QStringLiteral("height"), t.heightExpression.isEmpty()
                                          ? QString::number(t.height / context.unitMillimetres(), 'g', 12)
                                          : t.heightExpression);
  // A text in a frame runs along the frame as it is now, also where a
  // parameter turned it since (mitcad#6990).
  const auto corner = t.frame.size() == 3 ? c.model().pointAt(t.frame[0]) : std::nullopt;
  const auto side = t.frame.size() == 3 ? c.model().pointAt(t.frame[1]) : std::nullopt;
  const QString angle = corner && side ? sketch::angleFieldText(sketch::angleOf(*side - *corner), true)
                        : t.angleExpression.isEmpty() ? sketch::angleFieldText(t.angle, false)
                                                      : t.angleExpression;
  s.setText(QStringLiteral("angle"), angle);
  setPosition(s, t, context);
  s.setText(QStringLiteral("opened_angle"), angle);
  s.setChoice(QStringLiteral("font"), cmd::fontChoice(t.font, t.fontFile));
  s.setChecked(QStringLiteral("bold"), t.bold);
  s.setChecked(QStringLiteral("italic"), t.italic);
  s.setChoice(QStringLiteral("align"), t.align);
  s.setChecked(QStringLiteral("wrap"), t.wrap);
  // On a path, which height of the text is on the curve: the path's
  // valign, else from its Above Path of before (mitcad#5231).
  s.setChoice(QStringLiteral("valign"), t.path.isEmpty() ? t.valign : t.pathValign);
  s.setText(QStringLiteral("spacing"),
            t.spacingExpression.isEmpty() ? QString::number(t.spacing) : t.spacingExpression);
  // Line Spacing, Width Scale (%), Frame Margin and Fit to Frame
  // (mitcad#5708); the units for the height Fit to Frame used.
  const double unit = context.unitMillimetres();
  s.setText(QStringLiteral("line_spacing"), t.lineSpacingExpression.isEmpty()
                                                ? QString::number(t.lineSpacing / unit, 'g', 12)
                                                : t.lineSpacingExpression);
  s.setText(QStringLiteral("width_scale"),
            t.widthScaleExpression.isEmpty() ? QString::number(t.widthScale, 'g', 12) : t.widthScaleExpression);
  s.setText(QStringLiteral("frame_margin"), t.frameMarginExpression.isEmpty()
                                                ? QString::number(t.frameMargin / unit, 'g', 12)
                                                : t.frameMarginExpression);
  s.setChecked(QStringLiteral("fit_frame"), t.fitFrame);
  s.setObject(QStringLiteral("units"), QJsonObject{{QStringLiteral("mm"), unit},
                                                   {QStringLiteral("unit"), context.lengthUnit()}});
  s.setChecked(QStringLiteral("flip_x"), t.flipX);
  s.setChecked(QStringLiteral("flip_y"), t.flipY);
  if (!t.path.isEmpty()) {
    s.setItems(QStringLiteral("path"), {{SelectKind::SketchCurve, c.uid(), t.path, QStringLiteral("curve")}});
    s.setChecked(QStringLiteral("fit"), t.fit);
  }
}

// The panel's inputs from Text to Fit on Path, of the command `command`
// called `name` in the log.
QVector<InputDef> textInputs(SketchController& c, const QString& command, const QString& name,
                             const TextSource& source) {
  const auto onPath = [](const CommandState& s) { return !s.items(QStringLiteral("path")).isEmpty(); };
  const auto free = [source, onPath](const CommandState& s) {
    const sketch::TextData* t = source.text(s);
    return !onPath(s) && (t == nullptr || t->frame.isEmpty());
  };
  // Wrap in Frame, for a text in a frame that is not on a path (mitcad#2029).
  const auto wrapShown = [source, onPath](const CommandState& s) {
    const sketch::TextData* t = source.text(s);
    return t != nullptr && sketch::wrapInFrameShown(*t, onPath(s));
  };
  // What Fit to Frame made of the height, with Fit to Frame on (mitcad#5708):
  // the text as the last preview laid it out.
  const auto fittedText = [source](const CommandState& s) {
    const sketch::TextData* t = source.shown(s);
    if (t == nullptr || !s.checked(QStringLiteral("fit_frame"))) {
      return QString();
    }
    const QJsonObject units = s.object(QStringLiteral("units"));
    return sketch::fittedHeightText(*t, units.value(QStringLiteral("mm")).toDouble(1.0),
                                    units.value(QStringLiteral("unit")).toString());
  };
  return {
      // A box of several lines: Enter starts a new line (mitcad#2029).
      textInput(QStringLiteral("content"), QObject::tr("Text"))
          .withMultiLine()
          //: %1 a shortcut: "Ctrl+Enter is OK".
          .withTooltip(QObject::tr("The text; Enter starts a new line, %1 is OK")
                           .arg(QKeySequence(Qt::CTRL | Qt::Key_Return).toString(QKeySequence::NativeText))),
      // The text from a text parameter or expression (mitcad#664).
      textInput(QStringLiteral("value"), QObject::tr("Text Parameter"))
          .withTooltip(QObject::tr(
              "A text parameter or text expression, such as 'Box ' & Width, for the text; empty for the text above")),
      valueInput(QStringLiteral("height"), QObject::tr("Height"), ValueKind::Length, QStringLiteral("5"))
          .withTooltip(QObject::tr("How tall the letters are")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("The text's turn from the sketch's x axis, about its anchor; a text in a frame "
                                   "turns with its frame"))
          .withVisible([onPath](const CommandState& s) { return !onPath(s); }),
      // Where a text without a frame or a path is (mitcad#1911).
      positionInput(QStringLiteral("x"), QObject::tr("Position X")).withVisible(free),
      positionInput(QStringLiteral("y"), QObject::tr("Position Y")).withVisible(free),
      cmd::fontInput(command, name, QStringLiteral("font"),
                     [&c] { return dynamic_cast<DocumentHost*>(&c.host()); }),
      // No tooltip: a font style, which the label names
      checkInput(QStringLiteral("bold"), QObject::tr("Bold")),
      // No tooltip: a font style, which the label names
      checkInput(QStringLiteral("italic"), QObject::tr("Italic")),
      choiceInput(QStringLiteral("align"), QObject::tr("Horizontal Alignment"),
                  {{QStringLiteral("left"), QStringLiteral("Left")},
                   {QStringLiteral("center"), QStringLiteral("Center")},
                   {QStringLiteral("right"), QStringLiteral("Right")}},
                  QStringLiteral("left"))
          .withTooltip(QObject::tr("How the lines line up at the anchor or in the frame; on a path, placed from "
                                   "the curve's start")),
      checkInput(QStringLiteral("wrap"), QObject::tr("Wrap in Frame"))
          .withTooltip(QObject::tr("Breaks the lines at spaces to fit the frame's width; a word wider than the "
                                   "frame stays whole"))
          .withVisible(wrapShown),
      choiceInput(QStringLiteral("valign"), QObject::tr("Vertical Alignment"),
                  {{QStringLiteral("baseline"), QStringLiteral("Baseline")},
                   {QStringLiteral("top"), QStringLiteral("Top")},
                   {QStringLiteral("middle"), QStringLiteral("Middle")},
                   {QStringLiteral("bottom"), QStringLiteral("Bottom")}},
                  QStringLiteral("baseline"))
          .withTooltip(QObject::tr("Which height of the text is at the anchor, in the frame, or on the path")),
      valueInput(QStringLiteral("spacing"), QObject::tr("Character Spacing (%)"), ValueKind::Unitless,
                 QStringLiteral("0"))
          .withTooltip(QObject::tr("Extra space between the characters, in percent of the height; 0: the font's")),
      // Line Spacing, Width Scale (%), Frame Margin and Fit to Frame
      // (mitcad#5708).
      valueInput(QStringLiteral("line_spacing"), QObject::tr("Line Spacing"), ValueKind::Length, QStringLiteral("0"))
          .withTooltip(QObject::tr("From one line's baseline to the next; 0 or empty: the font's"))
          .withVisible([onPath](const CommandState& s) { return !onPath(s); }),
      valueInput(QStringLiteral("width_scale"), QObject::tr("Width Scale (%)"), ValueKind::Unitless,
                 QStringLiteral("100"))
          .withTooltip(QObject::tr("How wide the characters are, in percent of the font's width")),
      valueInput(QStringLiteral("frame_margin"), QObject::tr("Frame Margin"), ValueKind::Length, QStringLiteral("0"))
          .withTooltip(QObject::tr("Space kept free inside each side of the frame"))
          .withVisible(wrapShown),
      checkInput(QStringLiteral("fit_frame"), QObject::tr("Fit to Frame"))
          .withTooltip(QObject::tr("Makes the text smaller where it would not fit the frame, never larger than "
                                   "its height"))
          .withVisible(wrapShown),
      // The height Fit to Frame used, as the preview laid the text out.
      noteInput(
          QStringLiteral("fitted"),
          [fittedText](const CommandState& s) { return InputNote{fittedText(s), {}, {}}; },
          [](int, const CommandState&, const CommandContext&) {})
          .withVisible([wrapShown, fittedText](const CommandState& s) {
            return wrapShown(s) && !fittedText(s).isEmpty();
          }),
      checkInput(QStringLiteral("flip_x"), QObject::tr("Flip Horizontal"))
          .withTooltip(QObject::tr("Mirrors the text left to right; on a path, along the curve")),
      checkInput(QStringLiteral("flip_y"), QObject::tr("Flip Vertical"))
          .withTooltip(QObject::tr("Mirrors the text upside down; on a path, to the curve's other side")),
      selectionInput(QStringLiteral("path"), QObject::tr("Path"), SelectKind::SketchCurve, 0, 1)
          .withAccepts([&c](const SelectionItem& item) {
            // Not the frame a preview draws, which goes with it (mitcad#6990).
            return item.owner == c.uid() && c.model().curve(item.name) != nullptr &&
                   !c.host().sketchItemPreviewed(item.name);
          })
          .withTooltip(QObject::tr("A curve the text runs along")),
      checkInput(QStringLiteral("fit"), QObject::tr("Fit on Path"))
          .withTooltip(QObject::tr("Spreads the text over the whole length of the curve"))
          .withVisible(onPath),
  };
}

// Those settings from the font to the path in `cmd`, a `sketch.add_text` or
// `sketch.edit_text`; `text` is the text as it is without the panel's preview.
void insertTextSettings(QJsonObject& cmd, const CommandState& s, const sketch::TextData& text) {
  const Selection& path = s.items(QStringLiteral("path"));
  const bool onPath = !path.isEmpty();
  const QString fontFile = sketch::fontFileOfChoice(s.choice(QStringLiteral("font")));
  if (fontFile.isEmpty()) {
    cmd.insert(QStringLiteral("font"), s.choice(QStringLiteral("font")));
  } else {
    cmd.insert(QStringLiteral("font_file"), fontFile);
  }
  cmd.insert(QStringLiteral("bold"), s.checked(QStringLiteral("bold")));
  cmd.insert(QStringLiteral("italic"), s.checked(QStringLiteral("italic")));
  cmd.insert(QStringLiteral("align"), s.choice(QStringLiteral("align")));
  // Wrap in Frame only when it was changed: an imported text keeps its
  // own (mitcad#2029). The text is as it was before the last preview
  // (mitcad#3146).
  if (const auto wrap = sketch::changedTextWrap(text, onPath, s.checked(QStringLiteral("wrap")))) {
    cmd.insert(QStringLiteral("wrap"), *wrap);
  }
  if (!onPath) {
    cmd.insert(QStringLiteral("valign"), s.choice(QStringLiteral("valign")));
  }
  if (!std::isnan(s.value(QStringLiteral("spacing")))) {
    cmd.insert(QStringLiteral("spacing"), s.expression(QStringLiteral("spacing")));
  }
  // Line Spacing, Width Scale (%), Frame Margin and Fit to Frame
  // (mitcad#5708): an empty field is the default, a field that holds no
  // value leaves the text's.
  const auto layoutValue = [&s](const QString& id) -> std::optional<QString> {
    if (s.text(id).trimmed().isEmpty()) {
      return QString();
    }
    if (std::isnan(s.value(id))) {
      return std::nullopt;
    }
    return s.expression(id);
  };
  sketch::TextLayoutInput layout;
  layout.lineSpacing = layoutValue(QStringLiteral("line_spacing"));
  layout.widthScale = layoutValue(QStringLiteral("width_scale"));
  layout.frameMargin = layoutValue(QStringLiteral("frame_margin"));
  layout.fitFrame = s.checked(QStringLiteral("fit_frame"));
  sketch::insertTextLayout(cmd, text, onPath, layout);
  cmd.insert(QStringLiteral("flip_x"), s.checked(QStringLiteral("flip_x")));
  cmd.insert(QStringLiteral("flip_y"), s.checked(QStringLiteral("flip_y")));
  // On a path Vertical Alignment is the path's: which height of the text
  // is on the curve (mitcad#5231); the text's own valign stays.
  if (onPath) {
    cmd.insert(QStringLiteral("path"), QJsonObject{{QStringLiteral("curve"), path.first().name},
                                                   {QStringLiteral("valign"), s.choice(QStringLiteral("valign"))},
                                                   {QStringLiteral("fit"), s.checked(QStringLiteral("fit"))}});
  }
}

void addEditText(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.edit_text", QObject::tr("Edit Text"), "text",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("A sketch text's content, size, font, style, alignment and path");
  // A QR code has Edit QR Code (mitcad#473).
  const auto lookup = [](const sketch::SketchModel& m, const QString& id) -> const sketch::TextData* {
    const sketch::TextData* t = m.text(id);
    return t != nullptr && !t->code ? t : nullptr;
  };
  const auto picked = [&c](const CommandState& s) -> const sketch::TextData* {
    const Selection& items = s.items(QStringLiteral("text"));
    return items.isEmpty() ? nullptr : c.model().text(items.first().name);
  };
  const auto fill = [&c](CommandState& s, const sketch::TextData& t, const CommandContext& context) {
    fillText(c, s, t, context);
  };
  def.inputs = {
      textInputFor(selectionInput(QStringLiteral("text"), QObject::tr("Text"), SelectKind::SketchCurve, 1, 1)
                       .withAccepts(editable(c, lookup))
                       .withTooltip(QObject::tr("The sketch text to change, picked by a letter's outline")),
                   c)
          .withOnPick(fillOnPick(c, QStringLiteral("text"), lookup, fill,
                                 {QStringLiteral("height"), QStringLiteral("angle"), QStringLiteral("x"),
                                  QStringLiteral("y"), QStringLiteral("spacing"), QStringLiteral("line_spacing"),
                                  QStringLiteral("width_scale"), QStringLiteral("frame_margin")}),
                      false),
  };
  def.inputs += textInputs(c, def.id, QStringLiteral("Edit Text"), {picked, picked});
  def.init = [picked, fill](CommandState& s, const CommandContext& context) {
    // The font folders' files as they are now (mitcad#473).
    sketch::forgetFolderFonts();
    if (const sketch::TextData* t = picked(s)) {
      fill(s, *t, context);
    }
  };
  def.build = [&c, picked](const CommandState& s, const CommandContext&) -> Built {
    const sketch::TextData* edited = picked(s);
    if (edited == nullptr) {
      return Built::failure(QObject::tr("Pick a text."), QStringLiteral("text"));
    }
    // Its line breaks as the model's `\n` (mitcad#2029).
    const QString content = sketch::textWithLineBreaks(s.text(QStringLiteral("content")));
    const QString value = s.text(QStringLiteral("value")).trimmed();
    if (content.trimmed().isEmpty() && value.isEmpty()) {
      return Built::failure(QObject::tr("The text is empty."), QStringLiteral("content"));
    }
    QJsonObject cmd = base(c, "sketch.edit_text");
    cmd.insert(QStringLiteral("id"), edited->id);
    if (!content.trimmed().isEmpty()) {
      cmd.insert(QStringLiteral("text"), content);
    }
    // The text parameter it follows (mitcad#664); empty stops it following
    // the one it followed.
    if (!value.isEmpty() || !edited->value.isEmpty()) {
      cmd.insert(QStringLiteral("value"), value);
    }
    // Height, Angle and Character Spacing (%) as their expressions: a
    // parameter or a formula is kept with the text, a plain number stays a
    // number (mitcad#4328). The Angle of a text in a frame turns the frame,
    // so only a changed one is sent (mitcad#6990).
    cmd.insert(QStringLiteral("height"), s.expression(QStringLiteral("height")));
    const bool onPath = !s.items(QStringLiteral("path")).isEmpty();
    const bool turned = edited->frame.isEmpty() ||
                        (!onPath && s.text(QStringLiteral("angle")) != s.text(QStringLiteral("opened_angle")));
    if (turned && !std::isnan(s.value(QStringLiteral("angle")))) {
      cmd.insert(QStringLiteral("angle"), s.expression(QStringLiteral("angle")));
    }
    // A changed Position of a text without a frame or a path (mitcad#1911).
    if (!onPath) {
      insertChangedPosition(cmd, s, *edited);
    }
    insertTextSettings(cmd, s, *edited);
    return Built::of(cmd);
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    const Selection& picked = s.items(QStringLiteral("text"));
    const QString font = s.choice(QStringLiteral("font"));
    const QString file = sketch::fontFileOfChoice(font);
    // One log line: its line breaks as \n.
    const QString content =
        sketch::textWithLineBreaks(s.text(QStringLiteral("content"))).replace(QLatin1Char('\n'), QStringLiteral("\\n"));
    return QStringLiteral("Edited text %1: \"%2\", %3, %4%5")
        .arg(picked.isEmpty() ? QString() : picked.first().name, content,
             file.isEmpty() ? font : sketch::fontFileLabel(file), s.choice(QStringLiteral("align")),
             s.checked(QStringLiteral("wrap")) ? QStringLiteral(", wrapped") : QString());
  };
  registry.add(def);
}

// The Text tool's panel (mitcad#6990): Edit Text's settings for the text the
// tool placed (SketchController::newText), previewed in the sketch and added
// by OK as one `sketch.add_text`. The tool opens it, keeps its fields in the
// view beside it and hears of its Text, Height and Angle; it ends the step
// and waits for the next text (TextTool, sketch/DrawTools.cpp).
void addPlaceText(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.place_text", QObject::tr("Text"), "text", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("The settings of the text that the Text tool places");
  // Opened by the Text tool only, once the text has its place.
  def.hiddenInUi = true;
  const auto placed = [&c](const CommandState&) -> const sketch::TextData* {
    return c.newText() != nullptr ? &c.newText()->text : nullptr;
  };
  const auto shown = [&c](const CommandState&) -> const sketch::TextData* {
    return c.newText() != nullptr ? c.model().text(sketch::addedText(*c.newText())) : nullptr;
  };
  def.inputs = textInputs(c, def.id, QStringLiteral("Text"), {placed, shown});
  // The tool's fields in the view and the frame it draws follow the panel.
  for (InputDef& input : def.inputs) {
    if (input.id == QStringLiteral("content") || input.id == QStringLiteral("height") ||
        input.id == QStringLiteral("angle")) {
      input.onChange = [&c, id = input.id](CommandState& s, const CommandContext&) {
        c.toolPanelEdited(id, s.text(id), s.value(id));
      };
    }
  }
  // What is selected before the tool is not the text's Path.
  def.preselect = [](const Selection&, CommandState&, const CommandContext&) {};
  def.init = [&c](CommandState& s, const CommandContext& context) {
    // The font folders' files as they are now (mitcad#473).
    sketch::forgetFolderFonts();
    if (c.newText() != nullptr) {
      fillText(c, s, c.newText()->text, context);
      s.setText(QStringLiteral("opened_height"), s.text(QStringLiteral("height")));
    }
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    const sketch::NewText* placing = c.newText();
    if (placing == nullptr) {
      return Built::failure(QObject::tr("The text has no place."));
    }
    const QString content = sketch::textWithLineBreaks(s.text(QStringLiteral("content")));
    const QString value = s.text(QStringLiteral("value")).trimmed();
    if (content.trimmed().isEmpty() && value.isEmpty()) {
      return Built::asking(QObject::tr("Type the text."), QStringLiteral("content"));
    }
    QJsonObject cmd = base(c, "sketch.add_text");
    if (!content.trimmed().isEmpty()) {
      cmd.insert(QStringLiteral("text"), content);
    }
    if (!value.isEmpty()) {
      cmd.insert(QStringLiteral("value"), value);
    }
    // The default height exactly, whatever the design's unit shows of it.
    if (s.text(QStringLiteral("height")) == s.text(QStringLiteral("opened_height"))) {
      cmd.insert(QStringLiteral("height"), placing->text.height);
    } else {
      cmd.insert(QStringLiteral("height"), s.expression(QStringLiteral("height")));
    }
    // Where it is: at its point or in its frame, turned by the Angle. On a
    // path the curve places it, and no frame is drawn.
    const bool onPath = !s.items(QStringLiteral("path")).isEmpty();
    const double angle = s.value(QStringLiteral("angle"));
    const bool turned = !onPath && std::isfinite(angle) &&
                        s.text(QStringLiteral("angle")) != s.text(QStringLiteral("opened_angle"));
    if (!onPath || !placing->framed) {
      sketch::insertNewTextPlace(cmd, placing->from, placing->to, placing->framed, turned ? angle : 0.0);
    }
    if (turned) {
      cmd.insert(QStringLiteral("angle"), s.expression(QStringLiteral("angle")));
    }
    if (!onPath) {
      insertChangedPosition(cmd, s, placing->text);
    }
    insertTextSettings(cmd, s, placing->text);
    // The bundled font is a text's own without a font named.
    if (cmd.value(QStringLiteral("font")).toString() == cmd::defaultFontFamily()) {
      cmd.remove(QStringLiteral("font"));
    }
    return Built::of(cmd);
  };
  def.sketchPreviewShown = [&c](const QJsonObject& answer) { c.setNewTextAnswer(answer); };
  registry.add(def);
}

// Convert to Curve (mitcad#3633): the pieces it takes are lines and open
// arcs, elliptical arcs, splines and conics, in any mix (mitcad#4133); the
// model checks how they join and says what it refuses.
bool convertibleToCurve(const sketch::CurveData& curve) {
  if (curve.isLine()) {
    return !curve.centerline && curve.axis.isEmpty();
  }
  const bool open = curve.isArc() || curve.isSpline() || curve.isConic() ||
                    curve.type == QStringLiteral("elliptical_arc");
  return open && !curve.closed && !curve.start.isEmpty() && !curve.end.isEmpty() && curve.start != curve.end;
}

// A piece's length along its samples, for the default tolerance.
double pieceLength(const sketch::Curve2& curve) {
  if (curve.type == sketch::Curve2::Type::Line) {
    return sketch::dist(curve.a, curve.b);
  }
  const double chord = sketch::dist(curve.startPoint(), curve.endPoint());
  const std::vector<sketch::V2> points = curve.sample(std::max(chord / 64.0, 1e-3));
  double length = 0.0;
  for (std::size_t i = 1; i < points.size(); ++i) {
    length += sketch::dist(points[i - 1], points[i]);
  }
  return length;
}

// The tolerance the model starts from: 5 % of the median length of the
// picked pieces that have one (the model's `default_tolerance`); none
// without such a piece.
std::optional<double> convertTolerance(SketchController& c, const Selection& picked) {
  std::vector<double> lengths;
  for (const SelectionItem& item : picked) {
    const sketch::CurveData* curve = item.owner == c.uid() ? c.model().curve(item.name) : nullptr;
    if (curve != nullptr) {
      const double length = pieceLength(curve->curve);
      if (std::isfinite(length) && length > 1e-12) {
        lengths.push_back(length);
      }
    }
  }
  if (lengths.empty()) {
    return std::nullopt;
  }
  std::sort(lengths.begin(), lengths.end());
  const std::size_t n = lengths.size();
  const double median = n % 2 == 1 ? lengths[n / 2] : 0.5 * (lengths[n / 2 - 1] + lengths[n / 2]);
  return 0.05 * median;
}

// Whether a value field with an Auto placeholder is left empty: the
// model's default then.
bool convertValueEmpty(const CommandState& state, const QString& key) {
  return state.text(key).trimmed().isEmpty() || !std::isfinite(state.value(key));
}

bool convertToleranceEmpty(const CommandState& state) {
  return convertValueEmpty(state, QStringLiteral("tolerance"));
}

// Read the path in the first picked piece's direction, as Measure does.
// This orders only the two UI choices. The model still gets the original
// pick list and decides the direction of the resulting spline.
MeasureChainOrder convertPathOrder(SketchController& c, const Selection& picked) {
  std::vector<MeasureChainLink> links;
  links.reserve(static_cast<std::size_t>(picked.size()));
  for (const SelectionItem& item : picked) {
    const sketch::CurveData* curve = item.owner == c.uid() ? c.model().curve(item.name) : nullptr;
    if (curve == nullptr) {
      return {};
    }
    links.push_back({item.name, curve->start, curve->end});
  }
  return orderMeasureChain(links, picked.first().name);
}

QString convertEndCondition(const CommandState& state, const QString& input) {
  const QString choice = state.choice(input);
  return choice == QStringLiteral("auto") ? QString() : choice;
}

// The panel's readout of a preview's answer (mitcad#4133): the measured
// deviation beside the tolerance in use (Auto's value too) and the control
// points, per spline when Keep Sharp Corners made more than one. Lengths
// with the document's unit ("1.9175 mm", "2 mm").
QString convertReadout(const CommandContext& context, const QJsonObject& answer, bool autoTolerance) {
  if (answer.isEmpty() || !answer.contains(QStringLiteral("tolerance"))) {
    return QString();
  }
  const QString length = cmd::lengthText(answer.value(QStringLiteral("tolerance")).toDouble(), context);
  const QString tolerance = autoTolerance ? QObject::tr("%1 (Auto)").arg(length) : length;
  QJsonArray splines;
  for (const QJsonValue& stretch : answer.value(QStringLiteral("stretches")).toArray()) {
    if (stretch.toObject().contains(QStringLiteral("spline"))) {
      splines.append(stretch);
    }
  }
  if (splines.size() <= 1) {
    return QObject::tr("Deviation %1 of tolerance %2; control points: %3")
        .arg(cmd::lengthText(answer.value(QStringLiteral("deviation")).toDouble(), context), tolerance)
        .arg(answer.value(QStringLiteral("control_points")).toInt());
  }
  QStringList lines{QObject::tr("Tolerance %1").arg(tolerance)};
  for (int i = 0; i < splines.size(); ++i) {
    const QJsonObject spline = splines.at(i).toObject();
    lines << QObject::tr("Curve %1: deviation %2; control points: %3")
                 .arg(i + 1)
                 .arg(cmd::lengthText(spline.value(QStringLiteral("deviation")).toDouble(), context))
                 .arg(spline.value(QStringLiteral("control_points")).toInt());
  }
  return lines.join(QLatin1Char('\n'));
}

// The splines a preview's answer made.
QStringList convertMade(const QJsonObject& answer) {
  QStringList made;
  for (const QJsonValue& id : answer.value(QStringLiteral("made")).toArray()) {
    made << id.toString();
  }
  return made;
}

// Convert to Curve (mitcad#3633): one path of joined pieces, as the
// selection gives it (a double-click picks a whole path), replaced by one
// smooth editable spline within Tolerance, its ends the path's; a closed
// loop a closed spline. mitcad#4133: lines, arcs and splines in any mix;
// Keep Originals, Maximum Control Points, Keep Sharp Corners with Corner
// Angle, Start and End conditions (mitcad#4301), the preview readout and
// Show Curvature for the
// Curvature Comb of the previewed splines. The preview is the converted
// sketch; Cancel leaves the pieces, OK is one undo step.
void addConvertToCurve(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.convert_to_curve", QObject::tr("Convert to Curve…"),
                                 "convert-to-curve", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Replaces joined lines, arcs and splines with one smooth curve");
  def.keywords = {QStringLiteral("smooth"), QStringLiteral("spline"), QStringLiteral("polyline"),
                  QStringLiteral("fit"), QStringLiteral("segments"), QStringLiteral("approximate")};
  const QVector<QPair<QString, QString>> ends = {{QStringLiteral("auto"), QStringLiteral("Auto")},
                                                 {QStringLiteral("position"), QStringLiteral("Position")},
                                                 {QStringLiteral("tangent"), QStringLiteral("Tangent")}};
  def.inputs = {
      selectionInput(QStringLiteral("curves"), QObject::tr("Path"), SelectKind::SketchCurve, 2, 0)
          .withAccepts([&c](const SelectionItem& item) {
            const sketch::CurveData* curve = item.owner == c.uid() ? c.model().curve(item.name) : nullptr;
            return curve != nullptr && convertibleToCurve(*curve);
          })
          .withRefusedHint([](const SelectionItem&, const CommandState&) {
            return QObject::tr("Convert to Curve takes lines, arcs and open splines.");
          })
          .withTooltip(QObject::tr("The joined pieces of one path; double-click a piece to pick the whole path")),
      valueInput(QStringLiteral("tolerance"), QObject::tr("Tolerance"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the curve may be from the path"))
          .withAuto([&c](const CommandState& s, const CommandContext&) {
            const std::optional<double> tolerance = convertTolerance(c, s.items(QStringLiteral("curves")));
            return tolerance ? c.formatLength(*tolerance) : QString();
          })
          .withAutoSource([](const CommandState&, const CommandContext&) {
            return QObject::tr("5% of the median piece length");
          }),
      valueInput(QStringLiteral("max_control_points"), QObject::tr("Maximum Control Points"), ValueKind::Unitless,
                 QString())
          .withStepMinimum(4.0)
          .withTooltip(QObject::tr("The most control points the curve may have, 4 to 60"))
          .withAuto([](const CommandState&, const CommandContext&) { return QString(); })
          .withAutoSource([](const CommandState&, const CommandContext&) {
            return QObject::tr("What the pieces need, plus three");
          }),
      checkInput(QStringLiteral("keep_originals"), QObject::tr("Keep Originals"))
          .withTooltip(QObject::tr("Keep the pieces as construction geometry, with their constraints and dimensions")),
      // mitcad#4153: the curve follows the kept pieces.
      checkInput(QStringLiteral("linked"), QObject::tr("Linked"))
          .withVisible([](const CommandState& s) { return s.checked(QStringLiteral("keep_originals")); })
          .withTooltip(QObject::tr("The curve follows the kept pieces when they change")),
      checkInput(QStringLiteral("keep_corners"), QObject::tr("Keep Sharp Corners"))
          .withTooltip(QObject::tr("Where the path turns by more than Corner Angle, end one curve and start another")),
      valueInput(QStringLiteral("corner_angle"), QObject::tr("Corner Angle"), ValueKind::Angle,
                 QStringLiteral("30 deg"))
          .withStepMinimum(0.0)
          .withVisible([](const CommandState& s) { return s.checked(QStringLiteral("keep_corners")); })
          .withTooltip(QObject::tr("A join that turns by more than this stays a corner")),
      choiceInput(QStringLiteral("start_condition"), QObject::tr("Start"), ends, QStringLiteral("auto"))
          .withTooltip(QObject::tr("The start of the path in the first picked piece's direction. "
                                   "Tangent keeps the direction there")),
      choiceInput(QStringLiteral("end_condition"), QObject::tr("End"), ends, QStringLiteral("auto"))
          .withTooltip(QObject::tr("The end of the path in the first picked piece's direction. "
                                   "Tangent keeps the direction there")),
      checkInput(QStringLiteral("show_curvature"), QObject::tr("Show Curvature"))
          .withTooltip(QObject::tr("Draw the Curvature Comb of the previewed curve")),
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    const Selection& picked = s.items(QStringLiteral("curves"));
    if (picked.size() < 2) {
      return Built::failure(QObject::tr("Pick the joined pieces of one path, two or more."), QStringLiteral("curves"));
    }
    QJsonArray curves;
    for (const SelectionItem& item : picked) {
      curves.append(item.name);
    }
    QJsonObject cmd = base(c, "sketch.convert_to_curve");
    cmd.insert(QStringLiteral("curves"), curves);
    if (!convertToleranceEmpty(s)) {
      const double tolerance = s.value(QStringLiteral("tolerance"));
      if (!(tolerance > 0.0)) {
        return Built::failure(QObject::tr("The tolerance must be greater than 0."), QStringLiteral("tolerance"));
      }
      cmd.insert(QStringLiteral("tolerance"), tolerance);
    }
    const QString maxKey = QStringLiteral("max_control_points");
    if (!convertValueEmpty(s, maxKey)) {
      const double most = s.value(maxKey);
      if (!(most >= 4.0 && most <= 60.0 && std::floor(most) == most)) {
        return Built::failure(QObject::tr("Maximum Control Points must be a whole number from 4 to 60."), maxKey);
      }
      cmd.insert(maxKey, static_cast<int>(most));
    }
    if (s.checked(QStringLiteral("keep_originals"))) {
      cmd.insert(QStringLiteral("keep_originals"), true);
      // Linked (mitcad#4153) only with Keep Originals.
      if (s.checked(QStringLiteral("linked"))) {
        cmd.insert(QStringLiteral("linked"), true);
      }
    }
    if (s.checked(QStringLiteral("keep_corners"))) {
      // The panel's angle is in radians; the command takes degrees.
      const double degrees = s.value(QStringLiteral("corner_angle")) * 180.0 / 3.14159265358979323846;
      if (!(degrees >= 0.0 && degrees <= 180.0)) {
        return Built::failure(QObject::tr("The corner angle must be from 0 to 180 degrees."),
                              QStringLiteral("corner_angle"));
      }
      cmd.insert(QStringLiteral("keep_corners"), true);
      cmd.insert(QStringLiteral("corner_angle"), degrees);
    }
    const QString startKey = QStringLiteral("start_condition");
    const QString endKey = QStringLiteral("end_condition");
    const QString start = convertEndCondition(s, startKey);
    const QString end = convertEndCondition(s, endKey);
    if (!start.isEmpty() || !end.isEmpty()) {
      const MeasureChainOrder path = convertPathOrder(c, picked);
      if (!path.ordered || path.loop) {
        return Built::failure(QObject::tr("Start and End apply to an open path whose pieces share their end points."),
                              start.isEmpty() ? endKey : startKey);
      }
      QJsonArray conditions;
      if (!start.isEmpty()) {
        conditions.append(QJsonObject{{QStringLiteral("point"), path.start}, {QStringLiteral("condition"), start}});
      }
      if (!end.isEmpty()) {
        conditions.append(QJsonObject{{QStringLiteral("point"), path.end}, {QStringLiteral("condition"), end}});
      }
      cmd.insert(QStringLiteral("endpoint_conditions"), conditions);
    }
    return Built::of(cmd);
  };
  // Named as the model names the edit (without the menu's ellipsis), also
  // when a step is ever merged.
  def.undoLabel = [&c](const CommandState&, const CommandContext& context) {
    return QObject::tr("Convert to Curve in %1").arg(context.featureName(c.uid()));
  };
  // The last answer of a preview that applied (mitcad#4133): the readout
  // under the inputs, and the splines Show Curvature combs.
  struct Shown {
    QJsonObject answer;
    bool comb = false;
  };
  const auto shown = std::make_shared<Shown>();
  const auto combNow = [&c, shown] { c.setPreviewCurvatureComb(shown->comb ? convertMade(shown->answer) : QStringList()); };
  def.sketchPreviewShown = [shown, combNow](const QJsonObject& answer) {
    shown->answer = answer;
    combNow();
  };
  for (InputDef& input : def.inputs) {
    if (input.id == QStringLiteral("show_curvature")) {
      input.withOnChange([shown, combNow](CommandState& s, const CommandContext&) {
        shown->comb = s.checked(QStringLiteral("show_curvature"));
        combNow();
      });
    }
  }
  def.note = [shown](const CommandState& s, const CommandContext& context) {
    return convertReadout(context, shown->answer, convertToleranceEmpty(s));
  };
  def.ended = [&c, shown](bool) {
    *shown = Shown();
    c.setPreviewCurvatureComb(QStringList());
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    QStringList ids;
    for (const SelectionItem& item : s.items(QStringLiteral("curves"))) {
      ids << item.name;
    }
    const QString tolerance = convertToleranceEmpty(s) ? QStringLiteral("auto")
                                                       : s.expression(QStringLiteral("tolerance"));
    // The options of mitcad#4133 only when they are set, so that a plain
    // conversion logs as before.
    QString options;
    if (!convertValueEmpty(s, QStringLiteral("max_control_points"))) {
      options += QStringLiteral(", at most %1 control points").arg(s.expression(QStringLiteral("max_control_points")));
    }
    if (s.checked(QStringLiteral("keep_originals"))) {
      options += QStringLiteral(", keeping the originals");
      if (s.checked(QStringLiteral("linked"))) {
        options += QStringLiteral(", linked");
      }
    }
    if (s.checked(QStringLiteral("keep_corners"))) {
      options += QStringLiteral(", corners over %1").arg(s.expression(QStringLiteral("corner_angle")));
    }
    const QString start = convertEndCondition(s, QStringLiteral("start_condition"));
    const QString end = convertEndCondition(s, QStringLiteral("end_condition"));
    if (!start.isEmpty()) {
      options += QStringLiteral(", start %1").arg(start);
    }
    if (!end.isEmpty()) {
      options += QStringLiteral(", end %1").arg(end);
    }
    return QStringLiteral("Convert to curve of %1, tolerance %2%3")
        .arg(ids.join(QStringLiteral(", ")), tolerance, options);
  };
  registry.add(def);
}

// Auto's tolerance of a linked Convert to Curve (mitcad#4153): 5% of the
// median length of its original pieces, as the model works it out.
std::optional<double> fitTolerance(SketchController& c, const sketch::CurveFitData& fit) {
  std::vector<double> lengths;
  for (const QString& id : fit.sources) {
    if (const sketch::CurveData* curve = c.model().curve(id); curve != nullptr) {
      const double length = pieceLength(curve->curve);
      if (std::isfinite(length) && length > 1e-12) {
        lengths.push_back(length);
      }
    }
  }
  if (lengths.empty()) {
    return std::nullopt;
  }
  std::sort(lengths.begin(), lengths.end());
  const std::size_t n = lengths.size();
  const double median = n % 2 == 1 ? lengths[n / 2] : 0.5 * (lengths[n / 2 - 1] + lengths[n / 2]);
  return 0.05 * median;
}

// Edit Convert to Curve (mitcad#4153): a spline that follows its original
// pieces, from a double-click on it or its context menu, opens Convert to
// Curve's settings as stored (Tolerance and Maximum Control Points left
// empty for Auto, Keep Sharp Corners with Corner Angle, Ends); its pieces
// stay as they are (the note names how many). Each change previews the
// splines fitted again with their readout; a change the fit cannot meet,
// or one that would group the pieces into other splines, shows the
// model's reason and OK stays disabled. OK is one undo step that keeps the
// splines' ids, and brings an out-of-date record back to current.
void addEditConvertToCurve(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.edit_convert_to_curve", QObject::tr("Edit Convert to Curve"),
                                 "convert-to-curve", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("The tolerance and the other settings of a curve that follows its original pieces");
  const auto lookup = [](const sketch::SketchModel& m, const QString& id) { return m.curveFitOf(id); };
  // The Ends label of its own, for the translations.
  [[maybe_unused]] static constexpr const char* kStoredLabel = QT_TRANSLATE_NOOP("Choice", "As Stored");
  const QVector<QPair<QString, QString>> ends = {{QStringLiteral("stored"), QStringLiteral("As Stored")},
                                                 {QStringLiteral("position"), QStringLiteral("Position")},
                                                 {QStringLiteral("tangent"), QStringLiteral("Tangent")}};
  const auto fitOf = [&c, lookup](const CommandState& s) -> const sketch::CurveFitData* {
    const Selection& picked = s.items(QStringLiteral("curve"));
    return picked.isEmpty() ? nullptr : lookup(c.model(), picked.first().name);
  };
  def.inputs = {
      selectionInput(QStringLiteral("curve"), QObject::tr("Curve"), SelectKind::SketchCurve, 1, 1)
          .withAccepts(editable(c, lookup))
          .withTooltip(QObject::tr("A curve that follows its original pieces")),
      valueInput(QStringLiteral("tolerance"), QObject::tr("Tolerance"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the curve may be from the path"))
          .withAuto([&c, fitOf](const CommandState& s, const CommandContext&) {
            const sketch::CurveFitData* fit = fitOf(s);
            const std::optional<double> tolerance = fit != nullptr ? fitTolerance(c, *fit) : std::nullopt;
            return tolerance ? c.formatLength(*tolerance) : QString();
          })
          .withAutoSource([](const CommandState&, const CommandContext&) {
            return QObject::tr("5% of the median piece length");
          }),
      valueInput(QStringLiteral("max_control_points"), QObject::tr("Maximum Control Points"), ValueKind::Unitless,
                 QString())
          .withStepMinimum(4.0)
          .withTooltip(QObject::tr("The most control points the curve may have, 4 to 60"))
          .withAuto([](const CommandState&, const CommandContext&) { return QString(); })
          .withAutoSource([](const CommandState&, const CommandContext&) {
            return QObject::tr("What the pieces need, plus three");
          }),
      checkInput(QStringLiteral("keep_corners"), QObject::tr("Keep Sharp Corners"))
          .withVisible([fitOf](const CommandState& s) {
            const sketch::CurveFitData* fit = fitOf(s);
            return fit == nullptr || !fit->closed;
          })
          .withTooltip(QObject::tr("Where the path turns by more than Corner Angle, end one curve and start another")),
      valueInput(QStringLiteral("corner_angle"), QObject::tr("Corner Angle"), ValueKind::Angle,
                 QStringLiteral("30 deg"))
          .withStepMinimum(0.0)
          .withVisible([](const CommandState& s) { return s.checked(QStringLiteral("keep_corners")); })
          .withTooltip(QObject::tr("A join that turns by more than this stays a corner")),
      choiceInput(QStringLiteral("ends"), QObject::tr("Ends"), ends, QStringLiteral("stored"))
          .withVisible([fitOf](const CommandState& s) {
            const sketch::CurveFitData* fit = fitOf(s);
            return fit == nullptr || !fit->closed;
          })
          .withTooltip(QObject::tr("Tangent keeps the direction of the end pieces at the path's ends")),
      checkInput(QStringLiteral("show_curvature"), QObject::tr("Show Curvature"))
          .withTooltip(QObject::tr("Draw the Curvature Comb of the previewed curve")),
  };
  def.init = [fitOf](CommandState& s, const CommandContext&) {
    const sketch::CurveFitData* fit = fitOf(s);
    if (fit == nullptr) {
      return;
    }
    // In millimetres, as stored, whatever the design's unit.
    s.setText(QStringLiteral("tolerance"),
              fit->autoTolerance ? QString() : QStringLiteral("%1 mm").arg(fit->tolerance, 0, 'g', 12));
    s.setText(QStringLiteral("max_control_points"),
              fit->maxControlPoints > 0 ? QString::number(fit->maxControlPoints) : QString());
    s.setChecked(QStringLiteral("keep_corners"), fit->keepCorners);
    s.setText(QStringLiteral("corner_angle"), QStringLiteral("%1 deg").arg(fit->cornerAngle, 0, 'g', 10));
    // Both ends alike show as such; ends that differ as stored.
    s.setChoice(QStringLiteral("ends"), fit->start == fit->end ? fit->start : QStringLiteral("stored"));
  };
  def.build = [&c, fitOf](const CommandState& s, const CommandContext&) -> Built {
    const sketch::CurveFitData* fit = fitOf(s);
    if (fit == nullptr) {
      return Built::failure(QObject::tr("Pick a curve that follows its original pieces."), QStringLiteral("curve"));
    }
    QJsonObject cmd = base(c, "sketch.edit_convert_to_curve");
    cmd.insert(QStringLiteral("fit"), fit->id);
    if (convertToleranceEmpty(s)) {
      cmd.insert(QStringLiteral("tolerance"), QStringLiteral("auto"));
    } else {
      const double tolerance = s.value(QStringLiteral("tolerance"));
      if (!(tolerance > 0.0)) {
        return Built::failure(QObject::tr("The tolerance must be greater than 0."), QStringLiteral("tolerance"));
      }
      cmd.insert(QStringLiteral("tolerance"), tolerance);
    }
    const QString maxKey = QStringLiteral("max_control_points");
    if (convertValueEmpty(s, maxKey)) {
      cmd.insert(maxKey, QStringLiteral("auto"));
    } else {
      const double most = s.value(maxKey);
      if (!(most >= 4.0 && most <= 60.0 && std::floor(most) == most)) {
        return Built::failure(QObject::tr("Maximum Control Points must be a whole number from 4 to 60."), maxKey);
      }
      cmd.insert(maxKey, static_cast<int>(most));
    }
    if (!fit->closed) {
      const bool corners = s.checked(QStringLiteral("keep_corners"));
      cmd.insert(QStringLiteral("keep_corners"), corners);
      if (corners) {
        // The panel's angle is in radians; the command takes degrees.
        const double degrees = s.value(QStringLiteral("corner_angle")) * 180.0 / 3.14159265358979323846;
        if (!(degrees >= 0.0 && degrees <= 180.0)) {
          return Built::failure(QObject::tr("The corner angle must be from 0 to 180 degrees."),
                                QStringLiteral("corner_angle"));
        }
        cmd.insert(QStringLiteral("corner_angle"), degrees);
      }
      const QString endChoice = s.choice(QStringLiteral("ends"));
      if (endChoice == QStringLiteral("position") || endChoice == QStringLiteral("tangent")) {
        cmd.insert(QStringLiteral("start"), endChoice);
        cmd.insert(QStringLiteral("end"), endChoice);
      }
    }
    return Built::of(cmd);
  };
  def.undoLabel = [&c](const CommandState&, const CommandContext& context) {
    return QObject::tr("Edit Convert to Curve in %1").arg(context.featureName(c.uid()));
  };
  // The last answer of a preview that applied: the readout under the
  // inputs, and the splines Show Curvature combs (as Convert to Curve's).
  struct Shown {
    QJsonObject answer;
    bool comb = false;
  };
  const auto shown = std::make_shared<Shown>();
  const auto combNow = [&c, shown] { c.setPreviewCurvatureComb(shown->comb ? convertMade(shown->answer) : QStringList()); };
  def.sketchPreviewShown = [shown, combNow](const QJsonObject& answer) {
    shown->answer = answer;
    combNow();
  };
  for (InputDef& input : def.inputs) {
    if (input.id == QStringLiteral("show_curvature")) {
      input.withOnChange([shown, combNow](CommandState& s, const CommandContext&) {
        shown->comb = s.checked(QStringLiteral("show_curvature"));
        combNow();
      });
    }
  }
  // The pieces it follows, then the readout of the last preview (the
  // model answers with `splines` as Convert to Curve with `stretches`).
  def.note = [shown, fitOf](const CommandState& s, const CommandContext& context) {
    const sketch::CurveFitData* fit = fitOf(s);
    if (fit == nullptr) {
      return QString();
    }
    QJsonObject answer = shown->answer;
    QJsonArray stretches;
    for (const QJsonValue& spline : answer.value(QStringLiteral("splines")).toArray()) {
      stretches.append(spline);
    }
    answer.insert(QStringLiteral("stretches"), stretches);
    const QString follows = QObject::tr("Follows %n original pieces", nullptr, static_cast<int>(fit->sources.size()));
    const QString readout = convertReadout(context, answer, convertToleranceEmpty(s));
    return readout.isEmpty() ? follows : follows + QLatin1Char('\n') + readout;
  };
  def.ended = [&c, shown](bool) {
    *shown = Shown();
    c.setPreviewCurvatureComb(QStringList());
  };
  // "Edited Convert to Curve k8: tolerance 0.5, at most auto control
  // points", for the UI tests.
  def.describe = [fitOf](const CommandState& s, const CommandContext&) {
    const sketch::CurveFitData* fit = fitOf(s);
    const QString tolerance = convertToleranceEmpty(s) ? QStringLiteral("auto") : s.expression(QStringLiteral("tolerance"));
    const QString most = convertValueEmpty(s, QStringLiteral("max_control_points"))
                             ? QStringLiteral("auto")
                             : s.expression(QStringLiteral("max_control_points"));
    return QStringLiteral("Edited Convert to Curve %1: tolerance %2, at most %3 control points%4")
        .arg(fit != nullptr ? fit->id : QString(), tolerance, most,
             s.checked(QStringLiteral("keep_corners"))
                 ? QStringLiteral(", corners over %1").arg(s.expression(QStringLiteral("corner_angle")))
                 : QString());
  };
  registry.add(def);
}

// Simplify Spline (mitcad#5550): a spline of the sketch it takes, one the
// model may change (not projected, not an equation curve's or an
// airfoil's).
bool simplifiable(SketchController& c, const SelectionItem& item) {
  if (item.owner != c.uid()) {
    return false;
  }
  const sketch::CurveData* curve = c.model().curve(item.name);
  return curve != nullptr && curve->isSpline() && !curve->reference && c.model().equationOf(item.name) == nullptr &&
         c.model().airfoilOf(item.name) == nullptr;
}

// The panel's readout of a preview's answer (mitcad#5550): the points
// before and after, the measured deviation beside the tolerance, why
// nothing changed, and the constraints and dimensions that go with the
// removed points (Keep Constrained Points off).
QString simplifyReadout(const CommandContext& context, const QJsonObject& answer) {
  const QJsonObject s = answer.value(QStringLiteral("simplify")).toObject();
  if (s.isEmpty()) {
    return QString();
  }
  QStringList lines;
  lines << QObject::tr("Points: %1 before, %2 after")
               .arg(s.value(QStringLiteral("points_before")).toInt())
               .arg(s.value(QStringLiteral("points_after")).toInt());
  lines << QObject::tr("Deviation %1 of tolerance %2")
               .arg(cmd::lengthText(s.value(QStringLiteral("deviation")).toDouble(), context),
                    cmd::lengthText(s.value(QStringLiteral("tolerance")).toDouble(), context));
  const QString unchanged = s.value(QStringLiteral("unchanged")).toString();
  if (unchanged == QStringLiteral("fewest_points")) {
    lines << QObject::tr("Nothing to remove: the spline has the fewest points it can have.");
  } else if (unchanged == QStringLiteral("all_kept")) {
    lines << QObject::tr("Nothing to remove: every point of the spline is kept.");
  } else if (unchanged == QStringLiteral("none_within_tolerance")) {
    lines << QObject::tr("Nothing to remove: no point can go within the tolerance.");
  }
  QStringList gone;
  for (const QJsonValue& value : s.value(QStringLiteral("removed_condition_kinds")).toArray()) {
    const QJsonObject kind = value.toObject();
    gone << (kind.value(QStringLiteral("dimension")).toBool()
                 ? QObject::tr("Dimension")
                 : sketch::constraintName(kind.value(QStringLiteral("type")).toString()));
  }
  if (!gone.isEmpty()) {
    lines << QObject::tr("Removed with the points: %1").arg(gone.join(QStringLiteral(", ")));
  }
  return lines.join(QLatin1Char('\n'));
}

// Simplify Spline (mitcad#5550, GitHub #1373): one spline loses the points
// its shape does not need within Tolerance, changed in place. Keep
// Constrained Points and Keep End Directions (both on by default), Show
// Curvature for the Curvature Comb of the previewed spline. The preview is
// the simplified sketch, the original drawn dashed behind it; each change
// previews again from the original; the readout gives the points before
// and after, the deviation beside the tolerance, why nothing changed and
// what goes with the removed points. Cancel leaves the sketch, OK is one
// undo step (none when nothing changed).
void addSimplifySpline(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.simplify_spline", QObject::tr("Simplify Spline…"), "simplify-spline",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Removes the points a spline does not need to keep its shape");
  def.keywords = {QStringLiteral("spline"), QStringLiteral("points"), QStringLiteral("reduce"),
                  QStringLiteral("fewer"), QStringLiteral("smooth"), QStringLiteral("tolerance")};
  def.inputs = {
      selectionInput(QStringLiteral("curve"), QObject::tr("Spline"), SelectKind::SketchCurve, 1, 1)
          .withAccepts([&c](const SelectionItem& item) { return simplifiable(c, item); })
          .withRefusedHint([](const SelectionItem&, const CommandState&) {
            return QObject::tr("Simplify Spline takes a spline of this sketch.");
          })
          .withTooltip(QObject::tr("The spline to simplify")),
      valueInput(QStringLiteral("tolerance"), QObject::tr("Tolerance"), ValueKind::Length, QStringLiteral("0.01 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the simplified spline may be from the original")),
      checkInput(QStringLiteral("keep_constrained"), QObject::tr("Keep Constrained Points"), true)
          .withTooltip(QObject::tr("Keep points with constraints or dimensions, fixed points and own tangents")),
      checkInput(QStringLiteral("keep_end_directions"), QObject::tr("Keep End Directions"), true)
          .withTooltip(QObject::tr("Keep the directions at the ends of an open spline")),
      checkInput(QStringLiteral("show_curvature"), QObject::tr("Show Curvature"))
          .withTooltip(QObject::tr("Draw the Curvature Comb of the previewed spline")),
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    const Selection& picked = s.items(QStringLiteral("curve"));
    if (picked.isEmpty()) {
      return Built::failure(QObject::tr("Pick a spline."), QStringLiteral("curve"));
    }
    const double tolerance = s.value(QStringLiteral("tolerance"));
    if (!(tolerance > 0.0) || !std::isfinite(tolerance)) {
      return Built::failure(QObject::tr("The tolerance must be greater than 0."), QStringLiteral("tolerance"));
    }
    QJsonObject cmd = base(c, "sketch.simplify_spline");
    cmd.insert(QStringLiteral("curve"), picked.first().name);
    cmd.insert(QStringLiteral("tolerance"), tolerance);
    cmd.insert(QStringLiteral("keep_constrained"), s.checked(QStringLiteral("keep_constrained")));
    cmd.insert(QStringLiteral("keep_end_directions"), s.checked(QStringLiteral("keep_end_directions")));
    return Built::of(cmd);
  };
  def.undoLabel = [&c](const CommandState&, const CommandContext& context) {
    return QObject::tr("Simplify Spline in %1").arg(context.featureName(c.uid()));
  };
  // The last answer of a preview that applied: the readout, the original
  // behind it and the spline Show Curvature combs.
  struct Shown {
    QJsonObject answer;
    bool comb = false;
  };
  const auto shown = std::make_shared<Shown>();
  const auto curveOf = [](const QJsonObject& answer) {
    return answer.value(QStringLiteral("simplify")).toObject().value(QStringLiteral("curve")).toString();
  };
  const auto combNow = [&c, shown, curveOf] {
    const QString curve = curveOf(shown->answer);
    c.setPreviewCurvatureComb(shown->comb && !curve.isEmpty() ? QStringList{curve} : QStringList());
  };
  def.sketchPreviewShown = [&c, shown, combNow, curveOf](const QJsonObject& answer) {
    shown->answer = answer;
    const QJsonObject original =
        answer.value(QStringLiteral("simplify")).toObject().value(QStringLiteral("original")).toObject();
    if (original.isEmpty()) {
      c.setPreviewOriginal(std::nullopt, QString());
    } else {
      c.setPreviewOriginal(sketch::curveFromJson(original.value(QStringLiteral("type")).toString(),
                                                 original.value(QStringLiteral("geometry")).toObject()),
                           curveOf(answer));
    }
    combNow();
  };
  for (InputDef& input : def.inputs) {
    if (input.id == QStringLiteral("show_curvature")) {
      input.withOnChange([shown, combNow](CommandState& s, const CommandContext&) {
        shown->comb = s.checked(QStringLiteral("show_curvature"));
        combNow();
      });
    }
  }
  def.note = [shown](const CommandState&, const CommandContext& context) {
    return simplifyReadout(context, shown->answer);
  };
  def.ended = [&c, shown](bool) {
    *shown = Shown();
    c.setPreviewCurvatureComb(QStringList());
    c.setPreviewOriginal(std::nullopt, QString());
  };
  // "Simplify Spline c12: tolerance 0.01 mm, keep constrained points on,
  // keep end directions on", for the UI tests.
  def.describe = [](const CommandState& s, const CommandContext&) {
    const Selection& picked = s.items(QStringLiteral("curve"));
    const auto onOff = [&s](const char* key) {
      return s.checked(QString::fromLatin1(key)) ? QStringLiteral("on") : QStringLiteral("off");
    };
    return QStringLiteral("Simplify Spline %1: tolerance %2, keep constrained points %3, keep end directions %4")
        .arg(picked.isEmpty() ? QString() : picked.first().name, s.expression(QStringLiteral("tolerance")),
             onOff("keep_constrained"), onOff("keep_end_directions"));
  };
  registry.add(def);
}

// Sketch repair for imported outlines (mitcad#5835,
// core/sketch/src/repair.rs, reference/sketch-geometry.md "Sketch repair
// for imported outlines"): Join Open Ends…, Close with a Line, Remove
// Duplicates, Merge Regions, Fit to Lines and Arcs…, Check Sketch and Clean
// Up… in the Modify group. Each previews its result with a readout of what
// it does (the model's `repair`); OK is one undo step, none when nothing
// changes. Check Sketch and Clean Up list the places left, each painted
// while the pointer is over its row and selected and zoomed to by Show.

// How many places Check Sketch and Clean Up list as rows.
constexpr int kRepairRows = 8;

// The repairs' Curves: none picked takes all the sketch's own profile
// curves.
InputDef repairCurvesInput(SketchController& c) {
  return selectionInput(QStringLiteral("curves"), QObject::tr("Curves"), SelectKind::SketchCurve, 0, 0)
      .withAccepts(ofSketch(c))
      .withTooltip(QObject::tr("The curves to repair; with none picked, all of the sketch's own profile curves"));
}

void addRepairCurves(QJsonObject& cmd, const CommandState& s) {
  const Selection& picked = s.items(QStringLiteral("curves"));
  if (!picked.isEmpty()) {
    cmd.insert(QStringLiteral("curves"), names(picked));
  }
}

// The last preview's `repair` answer.
struct RepairShown {
  QJsonObject repair;
};

std::shared_ptr<RepairShown> showRepair(CommandDef& def) {
  auto shown = std::make_shared<RepairShown>();
  def.sketchPreviewShown = [shown](const QJsonObject& answer) {
    shown->repair = answer.value(QStringLiteral("repair")).toObject();
  };
  def.ended = [shown](bool) { *shown = RepairShown(); };
  return shown;
}

int repairCount(const QJsonObject& object, const char* key) {
  return object.value(QLatin1String(key)).toArray().size();
}

// Open and closed outlines before and after.
QString outlinesLine(const QJsonObject& before, const QJsonObject& after) {
  return QObject::tr("Open outlines: %1 before, %2 after. Closed outlines: %3 before, %4 after.")
      .arg(before.value(QStringLiteral("open")).toInt())
      .arg(after.value(QStringLiteral("open")).toInt())
      .arg(before.value(QStringLiteral("closed")).toInt())
      .arg(after.value(QStringLiteral("closed")).toInt());
}

QString joinedLines(SketchController& c, const QJsonObject& joined) {
  QStringList lines;
  const int pairs = repairCount(joined, "joined");
  const int bridged = repairCount(joined, "bridged");
  if (pairs > 0) {
    lines << QObject::tr("Joins %n pair(s) of ends.", nullptr, pairs);
  }
  if (bridged > 0) {
    lines << QObject::tr("Closes %n wider gap(s) with lines.", nullptr, bridged);
  }
  if (pairs == 0 && bridged == 0) {
    lines << QObject::tr("No two loose ends are within the tolerance of each other.");
  }
  const QJsonArray wider = joined.value(QStringLiteral("wider")).toArray();
  if (!wider.isEmpty()) {
    double widest = 0.0;
    for (const QJsonValue& gap : wider) {
      widest = std::max(widest, gap.toObject().value(QStringLiteral("width")).toDouble());
    }
    lines << QObject::tr("%n gap(s) wider than the tolerance stay open, the widest %1: Bridge Larger Gaps closes "
                         "them with lines.",
                         nullptr, wider.size())
                 .arg(c.formatLength(widest));
  }
  return lines.join(QLatin1Char(' '));
}

QString duplicatesLine(const QJsonArray& removed) {
  int same = 0;
  int overlapping = 0;
  int empty = 0;
  for (const QJsonValue& value : removed) {
    const QString how = value.toObject().value(QStringLiteral("how")).toString();
    if (how == QStringLiteral("zero_length")) {
      ++empty;
    } else if (how == QStringLiteral("same")) {
      ++same;
    } else {
      ++overlapping;
    }
  }
  if (same + overlapping + empty == 0) {
    return QObject::tr("No curve repeats or overlaps another, and none has no length.");
  }
  QStringList parts;
  if (same > 0) {
    parts << QObject::tr("Removes %n repeated curve(s).", nullptr, same);
  }
  if (overlapping > 0) {
    parts << QObject::tr("Removes or joins %n overlapping line(s).", nullptr, overlapping);
  }
  if (empty > 0) {
    parts << QObject::tr("Removes %n piece(s) of no length.", nullptr, empty);
  }
  return parts.join(QLatin1Char(' '));
}

QString mergedLine(const QJsonObject& merged) {
  const int groups = merged.value(QStringLiteral("groups")).toInt();
  QStringList parts;
  if (groups == 0) {
    parts << QObject::tr("No closed outlines cross each other.");
  } else {
    parts << QObject::tr("Welds %n overlapping outline(s) into the area they cover together.", nullptr,
                         merged.value(QStringLiteral("outlines")).toInt());
  }
  const int branched = merged.value(QStringLiteral("branched")).toInt();
  if (branched > 0) {
    parts << QObject::tr("%n outline(s) that branch stay as they are.", nullptr, branched);
  }
  return parts.join(QLatin1Char(' '));
}

QString fittedLine(SketchController& c, const QJsonObject& fitted) {
  const int replaced = repairCount(fitted, "replaced");
  if (repairCount(fitted, "made") == 0) {
    return QObject::tr("Nothing to fit: no spline, conic, ellipse or polyline among the curves.");
  }
  return QObject::tr("Replaces %n curve(s) with lines, arcs and circles", nullptr, replaced) +
         QObject::tr(" (lines: %1, arcs: %2, circles: %3; the largest deviation %4).")
             .arg(fitted.value(QStringLiteral("lines")).toInt())
             .arg(fitted.value(QStringLiteral("arcs")).toInt())
             .arg(fitted.value(QStringLiteral("circles")).toInt())
             .arg(c.formatLength(fitted.value(QStringLiteral("deviation")).toDouble()));
}

// What Check Sketch found, by kind.
QString problemsLine(const QJsonObject& repair) {
  const QJsonObject kinds = repair.value(QStringLiteral("kinds")).toObject();
  const int unresolved = repair.value(QStringLiteral("unresolved")).toInt();
  const int tolerated = repair.value(QStringLiteral("tolerated")).toInt();
  QStringList parts;
  if (unresolved == 0) {
    parts << QObject::tr("No problems found.");
  } else {
    parts << QObject::tr("Loose ends: %1. Crossings: %2. Self-intersections: %3. Duplicates: %4. Zero-length "
                         "pieces: %5.")
                 .arg(kinds.value(QStringLiteral("loose_end")).toInt())
                 .arg(kinds.value(QStringLiteral("crossing")).toInt())
                 .arg(kinds.value(QStringLiteral("self_intersection")).toInt())
                 .arg(kinds.value(QStringLiteral("duplicate")).toInt())
                 .arg(kinds.value(QStringLiteral("zero_length")).toInt());
  }
  if (tolerated > 0) {
    parts << QObject::tr("%n overlap(s) of closed outlines V-Carve takes.", nullptr, tolerated);
  }
  return parts.join(QLatin1Char(' '));
}

QString problemTitle(const QJsonObject& problem) {
  if (problem.value(QStringLiteral("tolerated")).toBool()) {
    return QObject::tr("Overlap V-Carve takes");
  }
  const QString kind = problem.value(QStringLiteral("kind")).toString();
  if (kind == QStringLiteral("loose_end")) {
    return QObject::tr("Loose end");
  }
  if (kind == QStringLiteral("crossing")) {
    return QObject::tr("Outlines cross");
  }
  if (kind == QStringLiteral("self_intersection")) {
    return QObject::tr("Outline crosses itself");
  }
  if (kind == QStringLiteral("duplicate")) {
    return QObject::tr("Curve on another");
  }
  return QObject::tr("Piece of no length");
}

// A row for each of the first places a check lists: painted while the
// pointer is over it, Show selects its curves and zooms to them.
void addProblemRows(CommandDef& def, SketchController& c, const std::shared_ptr<RepairShown>& shown) {
  for (int k = 0; k < kRepairRows; ++k) {
    const auto problem = [shown, k]() {
      const QJsonArray problems = shown->repair.value(QStringLiteral("problems")).toArray();
      return k < problems.size() ? problems.at(k).toObject() : QJsonObject();
    };
    def.inputs.push_back(noteInput(
        QStringLiteral("place_%1").arg(k),
        [problem](const CommandState&) {
          InputNote note;
          const QJsonObject p = problem();
          if (p.isEmpty()) {
            return note;
          }
          note.text = problemTitle(p);
          note.actions = {QObject::tr("Show")};
          note.places = QJsonArray{p.value(QStringLiteral("place"))};
          return note;
        },
        [&c, problem](int, const CommandState&, const CommandContext&) {
          const QJsonObject p = problem();
          QStringList ids;
          for (const QJsonValue& curve : p.value(QStringLiteral("curves")).toArray()) {
            ids << curve.toString();
          }
          const QString point = p.value(QStringLiteral("point")).toString();
          if (!point.isEmpty()) {
            ids << point;
          }
          if (!ids.isEmpty()) {
            c.commandTarget().selectEntities(ids, true, true);
          }
        }));
  }
}

// How many places are not listed as rows.
QString moreLine(const QJsonObject& repair) {
  const int listed = repair.value(QStringLiteral("problems")).toArray().size();
  return listed > kRepairRows ? QObject::tr("%n more place(s) not listed.", nullptr, listed - kRepairRows)
                              : QString();
}

InputDef repairToleranceInput(const char* id, const QString& label, const QString& defaultText,
                              const QString& tooltip) {
  return valueInput(QString::fromLatin1(id), label, ValueKind::Length, defaultText)
      .withStepMinimum(0.0, true)
      .withTooltip(tooltip);
}

// A tolerance above 0, or the failure that says so.
std::optional<Built> badTolerance(const CommandState& s, const char* id) {
  const double tolerance = s.value(QString::fromLatin1(id));
  if (!(tolerance > 0.0) || !std::isfinite(tolerance)) {
    return Built::failure(QObject::tr("The tolerance must be greater than 0."), QString::fromLatin1(id));
  }
  return std::nullopt;
}

void addJoinOpenEnds(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.join_open_ends", QObject::tr("Join Open Ends…"), "stitch",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Joins curve ends that lie within a tolerance of each other into one point");
  def.keywords = {QStringLiteral("gap"), QStringLiteral("open"), QStringLiteral("close"), QStringLiteral("heal"),
                  QStringLiteral("repair"), QStringLiteral("svg"), QStringLiteral("dxf")};
  def.inputs = {
      repairCurvesInput(c),
      repairToleranceInput("tolerance", QObject::tr("Tolerance"), QStringLiteral("0.05 mm"),
                           QObject::tr("Ends at most this far apart are joined")),
      checkInput(QStringLiteral("bridge"), QObject::tr("Bridge Larger Gaps"))
          .withTooltip(QObject::tr("Also closes wider gaps with lines, up to Bridge Up To")),
      repairToleranceInput("bridge_up_to", QObject::tr("Bridge Up To"), QStringLiteral("1 mm"),
                           QObject::tr("The widest gap closed with a line"))
          .withVisible([](const CommandState& s) { return s.checked(QStringLiteral("bridge")); }),
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    if (const auto bad = badTolerance(s, "tolerance")) {
      return *bad;
    }
    QJsonObject cmd = base(c, "sketch.join_open_ends");
    addRepairCurves(cmd, s);
    const double tolerance = s.value(QStringLiteral("tolerance"));
    cmd.insert(QStringLiteral("tolerance"), tolerance);
    if (s.checked(QStringLiteral("bridge"))) {
      const double widest = s.value(QStringLiteral("bridge_up_to"));
      if (!(widest > tolerance) || !std::isfinite(widest)) {
        return Built::failure(QObject::tr("Bridge Up To must be greater than the tolerance."),
                              QStringLiteral("bridge_up_to"));
      }
      cmd.insert(QStringLiteral("bridge"), widest);
    }
    return Built::of(cmd);
  };
  const auto shown = showRepair(def);
  def.note = [&c, shown](const CommandState&, const CommandContext&) {
    if (shown->repair.isEmpty()) {
      return QString();
    }
    return outlinesLine(shown->repair.value(QStringLiteral("before")).toObject(),
                        shown->repair.value(QStringLiteral("after")).toObject()) +
           QLatin1Char('\n') + joinedLines(c, shown->repair);
  };
  def.undoLabel = [&c](const CommandState&, const CommandContext& context) {
    return QObject::tr("Join Open Ends in %1").arg(editedSketchName(c, context));
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    return QStringLiteral("Join Open Ends: tolerance %1, bridge %2")
        .arg(s.expression(QStringLiteral("tolerance")),
             s.checked(QStringLiteral("bridge")) ? s.expression(QStringLiteral("bridge_up_to"))
                                                 : QStringLiteral("off"));
  };
  registry.add(def);
}

void addCloseWithLine(CommandRegistry& registry, SketchController& c) {
  CommandDef def =
      sketchCommand("sketch.close_with_line", QObject::tr("Close with a Line"), "line", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Closes an open outline with a line between its two loose ends");
  def.keywords = {QStringLiteral("gap"), QStringLiteral("open"), QStringLiteral("close"), QStringLiteral("repair")};
  def.inputs = {
      selectionInput(QStringLiteral("curve"), QObject::tr("Curve"), SelectKind::SketchCurve, 1, 1)
          .withAccepts(ofSketch(c))
          .withTooltip(QObject::tr("A curve of the open outline to close")),
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    const Selection& picked = s.items(QStringLiteral("curve"));
    if (picked.isEmpty()) {
      return Built::failure(QObject::tr("Pick a curve of the open outline."), QStringLiteral("curve"));
    }
    QJsonObject cmd = base(c, "sketch.close_with_line");
    cmd.insert(QStringLiteral("curve"), picked.first().name);
    return Built::of(cmd);
  };
  const auto shown = showRepair(def);
  def.note = [&c, shown](const CommandState&, const CommandContext&) {
    if (shown->repair.isEmpty()) {
      return QString();
    }
    return QObject::tr("Closes the outline with a line %1 long.")
        .arg(c.formatLength(shown->repair.value(QStringLiteral("gap")).toDouble()));
  };
  def.undoLabel = [&c](const CommandState&, const CommandContext& context) {
    return QObject::tr("Close with a Line in %1").arg(editedSketchName(c, context));
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    const Selection& picked = s.items(QStringLiteral("curve"));
    return QStringLiteral("Close with a Line %1").arg(picked.isEmpty() ? QString() : picked.first().name);
  };
  registry.add(def);
}

void addRemoveDuplicates(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.remove_duplicates", QObject::tr("Remove Duplicates"),
                                 "sketch-clean-up-projections", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Removes repeated curves, lines lying on another and pieces of no length");
  def.keywords = {QStringLiteral("duplicate"), QStringLiteral("overlapping"), QStringLiteral("double"),
                  QStringLiteral("repair"), QStringLiteral("zero length")};
  def.inputs = {repairCurvesInput(c)};
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    QJsonObject cmd = base(c, "sketch.remove_duplicates");
    addRepairCurves(cmd, s);
    return Built::of(cmd);
  };
  const auto shown = showRepair(def);
  def.note = [shown](const CommandState&, const CommandContext&) {
    if (shown->repair.isEmpty()) {
      return QString();
    }
    return duplicatesLine(shown->repair.value(QStringLiteral("removed")).toArray());
  };
  def.undoLabel = [&c](const CommandState&, const CommandContext& context) {
    return QObject::tr("Remove Duplicates in %1").arg(editedSketchName(c, context));
  };
  def.describe = [](const CommandState&, const CommandContext&) { return QStringLiteral("Remove Duplicates"); };
  registry.add(def);
}

void addMergeRegions(CommandRegistry& registry, SketchController& c) {
  CommandDef def =
      sketchCommand("sketch.merge_regions", QObject::tr("Merge Regions"), "layer-merge", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Welds overlapping closed outlines into one, keeping the counters");
  def.keywords = {QStringLiteral("union"), QStringLiteral("overlap"), QStringLiteral("weld"), QStringLiteral("merge"),
                  QStringLiteral("repair")};
  def.inputs = {repairCurvesInput(c)};
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    QJsonObject cmd = base(c, "sketch.merge_regions");
    addRepairCurves(cmd, s);
    return Built::of(cmd);
  };
  const auto shown = showRepair(def);
  def.note = [shown](const CommandState&, const CommandContext&) {
    return shown->repair.isEmpty() ? QString() : mergedLine(shown->repair);
  };
  def.undoLabel = [&c](const CommandState&, const CommandContext& context) {
    return QObject::tr("Merge Regions in %1").arg(editedSketchName(c, context));
  };
  def.describe = [](const CommandState&, const CommandContext&) { return QStringLiteral("Merge Regions"); };
  registry.add(def);
}

void addFitLinesAndArcs(CommandRegistry& registry, SketchController& c) {
  CommandDef def = sketchCommand("sketch.fit_lines_and_arcs", QObject::tr("Fit to Lines and Arcs…"), "polyline",
                                 CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Replaces splines and polylines with lines, arcs and circles within a tolerance");
  def.keywords = {QStringLiteral("spline"), QStringLiteral("bezier"), QStringLiteral("polyline"),
                  QStringLiteral("arc"), QStringLiteral("biarc"), QStringLiteral("repair")};
  def.inputs = {
      repairCurvesInput(c),
      repairToleranceInput("tolerance", QObject::tr("Tolerance"), QStringLiteral("0.01 mm"),
                           QObject::tr("How far the lines and arcs may be from the curves they replace")),
      valueInput(QStringLiteral("max_angle"), QObject::tr("Max Angle"), ValueKind::Angle, QStringLiteral("30 deg"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Where the curves turn by more than this, a corner is kept")),
      checkInput(QStringLiteral("keep_originals"), QObject::tr("Keep Originals"))
          .withTooltip(QObject::tr("Keep the replaced curves as construction geometry")),
  };
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    if (const auto bad = badTolerance(s, "tolerance")) {
      return *bad;
    }
    // The panel's angle is in radians; the command takes degrees.
    const double degrees = s.value(QStringLiteral("max_angle")) * 180.0 / 3.14159265358979323846;
    if (!(degrees > 0.0 && degrees <= 180.0)) {
      return Built::failure(QObject::tr("Max Angle must be more than 0 and at most 180 degrees."),
                            QStringLiteral("max_angle"));
    }
    QJsonObject cmd = base(c, "sketch.fit_lines_and_arcs");
    addRepairCurves(cmd, s);
    cmd.insert(QStringLiteral("tolerance"), s.value(QStringLiteral("tolerance")));
    cmd.insert(QStringLiteral("max_angle"), degrees);
    cmd.insert(QStringLiteral("keep_originals"), s.checked(QStringLiteral("keep_originals")));
    return Built::of(cmd);
  };
  const auto shown = showRepair(def);
  def.note = [&c, shown](const CommandState&, const CommandContext&) {
    return shown->repair.isEmpty() ? QString() : fittedLine(c, shown->repair);
  };
  def.undoLabel = [&c](const CommandState&, const CommandContext& context) {
    return QObject::tr("Fit to Lines and Arcs in %1").arg(editedSketchName(c, context));
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    return QStringLiteral("Fit to Lines and Arcs: tolerance %1, max angle %2, keep originals %3")
        .arg(s.expression(QStringLiteral("tolerance")), s.expression(QStringLiteral("max_angle")),
             s.checked(QStringLiteral("keep_originals")) ? QStringLiteral("on") : QStringLiteral("off"));
  };
  registry.add(def);
}

void addCheckSketch(CommandRegistry& registry, SketchController& c) {
  CommandDef def =
      sketchCommand("sketch.check", QObject::tr("Check Sketch"), "check-geometry", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Lists loose ends, crossings and duplicates that keep outlines open");
  def.keywords = {QStringLiteral("check"), QStringLiteral("validate"), QStringLiteral("open"),
                  QStringLiteral("crossing"), QStringLiteral("self-intersection"), QStringLiteral("duplicate"),
                  QStringLiteral("repair")};
  def.inputs = {
      repairCurvesInput(c),
      checkInput(QStringLiteral("v_carve"), QObject::tr("V-Carve Overlaps"))
          .withTooltip(QObject::tr("Closed outlines may overlap, as V-Carve carves the area they cover together")),
      checkInput(QStringLiteral("repair"), QObject::tr("Remove Exact Duplicates"))
          .withTooltip(QObject::tr("Removes repeated curves and pieces of no length, the only safe repairs")),
  };
  const auto shown = showRepair(def);
  addProblemRows(def, c, shown);
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    QJsonObject cmd = base(c, "sketch.check");
    addRepairCurves(cmd, s);
    cmd.insert(QStringLiteral("v_carve"), s.checked(QStringLiteral("v_carve")));
    cmd.insert(QStringLiteral("repair"), s.checked(QStringLiteral("repair")));
    return Built::of(cmd);
  };
  def.note = [shown](const CommandState&, const CommandContext&) {
    if (shown->repair.isEmpty()) {
      return QString();
    }
    QStringList lines;
    const QJsonArray repaired = shown->repair.value(QStringLiteral("repaired")).toArray();
    if (!repaired.isEmpty()) {
      lines << duplicatesLine(repaired);
    }
    lines << problemsLine(shown->repair);
    const QString more = moreLine(shown->repair);
    if (!more.isEmpty()) {
      lines << more;
    }
    return lines.join(QLatin1Char('\n'));
  };
  def.undoLabel = [&c](const CommandState&, const CommandContext& context) {
    return QObject::tr("Check Sketch in %1").arg(editedSketchName(c, context));
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    return QStringLiteral("Check Sketch: v-carve %1, repair %2")
        .arg(s.checked(QStringLiteral("v_carve")) ? QStringLiteral("on") : QStringLiteral("off"),
             s.checked(QStringLiteral("repair")) ? QStringLiteral("on") : QStringLiteral("off"));
  };
  registry.add(def);
}

void addCleanUp(CommandRegistry& registry, SketchController& c) {
  CommandDef def =
      sketchCommand("sketch.clean_up", QObject::tr("Clean Up…"), "mesh-repair", CommandDef::Kind::Feature);
  def.sketchCommand = true;
  def.tooltip = QObject::tr("Removes duplicates, joins open ends and checks the sketch in one step");
  def.keywords = {QStringLiteral("repair"), QStringLiteral("heal"), QStringLiteral("gap"), QStringLiteral("duplicate"),
                  QStringLiteral("svg"), QStringLiteral("dxf"), QStringLiteral("import")};
  const auto fitOn = [](const CommandState& s) { return s.checked(QStringLiteral("fit")); };
  def.inputs = {
      repairCurvesInput(c),
      repairToleranceInput("tolerance", QObject::tr("Tolerance"), QStringLiteral("0.05 mm"),
                           QObject::tr("Ends at most this far apart are joined")),
      checkInput(QStringLiteral("bridge"), QObject::tr("Bridge Larger Gaps"))
          .withTooltip(QObject::tr("Also closes wider gaps with lines, up to Bridge Up To")),
      repairToleranceInput("bridge_up_to", QObject::tr("Bridge Up To"), QStringLiteral("1 mm"),
                           QObject::tr("The widest gap closed with a line"))
          .withVisible([](const CommandState& s) { return s.checked(QStringLiteral("bridge")); }),
      checkInput(QStringLiteral("merge_regions"), QObject::tr("Merge Regions"))
          .withTooltip(QObject::tr("Welds closed outlines that overlap, keeping the counters")),
      checkInput(QStringLiteral("fit"), QObject::tr("Fit to Lines and Arcs"))
          .withTooltip(QObject::tr("Replaces splines and polylines with lines, arcs and circles")),
      repairToleranceInput("fit_tolerance", QObject::tr("Fit Tolerance"), QStringLiteral("0.01 mm"),
                           QObject::tr("How far the lines and arcs may be from the curves they replace"))
          .withVisible(fitOn),
      valueInput(QStringLiteral("max_angle"), QObject::tr("Max Angle"), ValueKind::Angle, QStringLiteral("30 deg"))
          .withStepMinimum(0.0, true)
          .withVisible(fitOn)
          .withTooltip(QObject::tr("Where the curves turn by more than this, a corner is kept")),
      checkInput(QStringLiteral("keep_originals"), QObject::tr("Keep Originals"))
          .withVisible(fitOn)
          .withTooltip(QObject::tr("Keep the replaced curves as construction geometry")),
      checkInput(QStringLiteral("v_carve"), QObject::tr("V-Carve Overlaps"))
          .withTooltip(QObject::tr("Closed outlines may overlap, as V-Carve carves the area they cover together")),
  };
  const auto shown = showRepair(def);
  addProblemRows(def, c, shown);
  def.build = [&c](const CommandState& s, const CommandContext&) -> Built {
    if (const auto bad = badTolerance(s, "tolerance")) {
      return *bad;
    }
    QJsonObject cmd = base(c, "sketch.clean_up");
    addRepairCurves(cmd, s);
    const double tolerance = s.value(QStringLiteral("tolerance"));
    cmd.insert(QStringLiteral("tolerance"), tolerance);
    if (s.checked(QStringLiteral("bridge"))) {
      const double widest = s.value(QStringLiteral("bridge_up_to"));
      if (!(widest > tolerance) || !std::isfinite(widest)) {
        return Built::failure(QObject::tr("Bridge Up To must be greater than the tolerance."),
                              QStringLiteral("bridge_up_to"));
      }
      cmd.insert(QStringLiteral("bridge"), widest);
    }
    cmd.insert(QStringLiteral("merge_regions"), s.checked(QStringLiteral("merge_regions")));
    if (s.checked(QStringLiteral("fit"))) {
      if (const auto bad = badTolerance(s, "fit_tolerance")) {
        return *bad;
      }
      const double degrees = s.value(QStringLiteral("max_angle")) * 180.0 / 3.14159265358979323846;
      if (!(degrees > 0.0 && degrees <= 180.0)) {
        return Built::failure(QObject::tr("Max Angle must be more than 0 and at most 180 degrees."),
                              QStringLiteral("max_angle"));
      }
      cmd.insert(QStringLiteral("fit"), true);
      cmd.insert(QStringLiteral("fit_tolerance"), s.value(QStringLiteral("fit_tolerance")));
      cmd.insert(QStringLiteral("max_angle"), degrees);
      cmd.insert(QStringLiteral("keep_originals"), s.checked(QStringLiteral("keep_originals")));
    }
    cmd.insert(QStringLiteral("v_carve"), s.checked(QStringLiteral("v_carve")));
    return Built::of(cmd);
  };
  def.note = [&c, shown](const CommandState&, const CommandContext&) {
    const QJsonObject& r = shown->repair;
    if (r.isEmpty()) {
      return QString();
    }
    QStringList lines;
    lines << outlinesLine(r.value(QStringLiteral("before")).toObject(), r.value(QStringLiteral("after")).toObject());
    lines << duplicatesLine(r.value(QStringLiteral("duplicates")).toArray());
    lines << joinedLines(c, r.value(QStringLiteral("joined")).toObject());
    if (r.value(QStringLiteral("merged")).isObject()) {
      lines << mergedLine(r.value(QStringLiteral("merged")).toObject());
    }
    if (r.value(QStringLiteral("fitted")).isObject()) {
      lines << fittedLine(c, r.value(QStringLiteral("fitted")).toObject());
    }
    lines << problemsLine(r);
    const QString more = moreLine(r);
    if (!more.isEmpty()) {
      lines << more;
    }
    return lines.join(QLatin1Char('\n'));
  };
  def.undoLabel = [&c](const CommandState&, const CommandContext& context) {
    return QObject::tr("Clean Up in %1").arg(editedSketchName(c, context));
  };
  def.describe = [](const CommandState& s, const CommandContext&) {
    const auto onOff = [&s](const char* key) {
      return s.checked(QString::fromLatin1(key)) ? QStringLiteral("on") : QStringLiteral("off");
    };
    return QStringLiteral("Clean Up: tolerance %1, bridge %2, merge regions %3, fit %4, v-carve %5")
        .arg(s.expression(QStringLiteral("tolerance")), onOff("bridge"), onOff("merge_regions"), onOff("fit"),
             onOff("v_carve"));
  };
  registry.add(def);
}

} // namespace

QStringList sketchConstraintCommands() {
  return {QStringLiteral("sketch.constraint.horizontal_vertical"), QStringLiteral("sketch.constraint.coincident"),
          QStringLiteral("sketch.constraint.tangent"),            QStringLiteral("sketch.constraint.equal"),
          QStringLiteral("sketch.constraint.parallel"),           QStringLiteral("sketch.constraint.perpendicular"),
          QStringLiteral("sketch.constraint.fix"),                QStringLiteral("sketch.constraint.midpoint"),
          QStringLiteral("sketch.constraint.concentric"),         QStringLiteral("sketch.constraint.collinear"),
          QStringLiteral("sketch.constraint.symmetric"),          QStringLiteral("sketch.constraint.smooth"),
          // A panel, not a tool (mitcad#221).
          QStringLiteral("sketch.equal_spacing")};
}

void registerSketchCommands(CommandRegistry& registry, SketchController& c) {
  // Tools and actions: what they run, and how the toolbar shows them.
  struct Spec {
    const char* id;
    QString name;
    const char* icon;
    std::function<void()> run;
    QKeySequence shortcut;
    QString tooltip;
  };
  const auto add = [&registry, &c](const Spec& spec, CommandDef::Kind kind = CommandDef::Kind::Tool,
                                   const QList<QKeySequence>& alternates = {}) {
    CommandDef def = sketchCommand(spec.id, spec.name, spec.icon, kind);
    def.run = spec.run;
    def.shortcut = spec.shortcut;
    def.alternates = alternates;
    def.tooltip = spec.tooltip;
    if (kind == CommandDef::Kind::Tool) {
      c.setToolIcon(def.name, def.icon); // the tool's cursor shows it
    }
    registry.add(def);
  };
  const auto draw = [&c](std::unique_ptr<sketch::SketchTool> (*make)(SketchController&, const QString&),
                         const char* mode) {
    return [&c, make, mode] {
      // The open sketch's controller: the sheet's while a drawing sketch is
      // edited (mitcad#5845).
      SketchController& target = c.commandTarget();
      target.startTool(make(target, QString::fromLatin1(mode)));
    };
  };
  const QKeySequence none;

  // --- CREATE, in submenus (mitcad#222): Lines, Point (an entry of its
  // own, mitcad#1545), Rectangles, Circles, Arcs, Other Geometry, Text,
  // Patterns, References; a pinned command is its submenu's split button
  // default. Offset is in MODIFY.
  add({"sketch.line", QObject::tr("Line"), "line", [&c] { SketchController& t = c.commandTarget(); t.startTool(sketch::lineTool(t)); },
       QKeySequence(Qt::Key_L),
       QObject::tr("Lines end to end, with tangent or normal arcs between them")});
  // Lines is a split button with Line its default (mitcad#1393).
  add({"sketch.line_midpoint", QObject::tr("Midpoint Line"), "line-midpoint",
       [&c] { SketchController& t = c.commandTarget(); t.startTool(sketch::midpointLineTool(t)); }, none,
       QObject::tr("A line from its midpoint and an end, symmetric about the midpoint")});
  // Point on its own after Lines, in the menu and as a button (mitcad#1545:
  // users did not find it at the end of Other Geometry). No shortcut.
  add({"sketch.point", QObject::tr("Point"), "point", [&c] { SketchController& t = c.commandTarget(); t.startTool(sketch::pointTool(t)); }, none, QObject::tr("A sketch point")});
  add({"sketch.rectangle", QObject::tr("2-Point Rectangle"), "rectangle",
       draw(sketch::rectangleTool, "two_point"), QKeySequence(Qt::Key_R),
       QObject::tr("A rectangle from two opposite corners")});
  add({"sketch.rectangle_3pt", QObject::tr("3-Point Rectangle"), "rectangle-3pt",
       draw(sketch::rectangleTool, "three_point"), none,
       QObject::tr("A rectangle at any angle: a side, then the opposite side")});
  add({"sketch.rectangle_center", QObject::tr("Center Rectangle"), "rectangle-center",
       draw(sketch::rectangleTool, "center"), none, QObject::tr("A rectangle from its center and a corner")});
  // Rounded corners (mitcad#867): four tangent arcs, Equal, one radius.
  add({"sketch.rectangle_rounded", QObject::tr("2-Point Rounded Rectangle"), "rectangle-rounded", draw(sketch::roundedRectangleTool, "two_point"), none,
       QObject::tr("A rectangle with rounded corners from two opposite corners and a corner radius")});
  add({"sketch.rectangle_rounded_center", QObject::tr("Center Rounded Rectangle"), "rectangle-rounded-center", draw(sketch::roundedRectangleTool, "center"), none,
       QObject::tr("A rectangle with rounded corners from its center, a corner and a corner radius")});
  add({"sketch.circle", QObject::tr("Center Diameter Circle"), "circle",
       draw(sketch::circleTool, "center"), QKeySequence(Qt::Key_C),
       QObject::tr("A circle from its center and a point on it")});
  add({"sketch.circle_2pt", QObject::tr("2-Point Circle"), "circle-2pt",
       draw(sketch::circleTool, "two_point"), none, QObject::tr("A circle from the ends of a diameter")});
  add({"sketch.circle_3pt", QObject::tr("3-Point Circle"), "circle-3pt",
       draw(sketch::circleTool, "three_point"), none, QObject::tr("A circle through three points")});
  add({"sketch.circle_2tangent", QObject::tr("2-Tangent Circle"), "circle-tangent",
       draw(sketch::circleTool, "two_tangent"), none, QObject::tr("A circle tangent to two lines")});
  add({"sketch.circle_3tangent", QObject::tr("3-Tangent Circle"), "circle-tangent",
       draw(sketch::circleTool, "three_tangent"), none, QObject::tr("A circle tangent to three lines")});
  // Printable Circle (mitcad#3791): last in Circles, Center Diameter Circle
  // stays the default. No shortcut.
  add({"sketch.circle_printable", QObject::tr("Printable Circle"), "circle-printable",
       [&c] { c.startTool(sketch::printableCircleTool(c)); }, none,
       QObject::tr("A circle with a pointed cap for holes printed lying down")});
  add({"sketch.arc", QObject::tr("3-Point Arc"), "arc-3pt", draw(sketch::arcTool, "three_point"),
       none, QObject::tr("An arc from its start and end through a third point")});
  add({"sketch.arc_center", QObject::tr("Center Point Arc"), "arc-center",
       draw(sketch::arcTool, "center"), none, QObject::tr("An arc around a center, from its start to its end")});
  add({"sketch.arc_tangent", QObject::tr("Tangent Arc"), "arc-tangent",
       draw(sketch::arcTool, "tangent"), none, QObject::tr("An arc that leaves a curve smoothly")});
  // No natural default: the submenu has no button of its own.
  add({"sketch.ellipse", QObject::tr("Ellipse"), "ellipse",
       [&c] { c.startTool(sketch::ellipseTool(c)); }, none,
       QObject::tr("An ellipse: the center, the end of the major axis, a point on it")});
  // Conic Curve (mitcad#2236).
  add({"sketch.conic", QObject::tr("Conic Curve"), "conic", [&c] { c.startTool(sketch::conicTool(c)); }, none,
       QObject::tr("A conic curve from its start, its end and its shoulder, shaped by Rho")});
  add({"sketch.polygon", QObject::tr("Circumscribed Polygon"), "polygon",
       draw(sketch::polygonTool, "circumscribed"), none,
       QObject::tr("A regular polygon around a circle: the center, then a side's middle")});
  add({"sketch.polygon_inscribed", QObject::tr("Inscribed Polygon"), "polygon-inscribed",
       draw(sketch::polygonTool, "inscribed"), none,
       QObject::tr("A regular polygon in a circle: the center, then a corner")});
  add({"sketch.polygon_edge", QObject::tr("Edge Polygon"), "polygon-edge",
       draw(sketch::polygonTool, "edge"), none, QObject::tr("A regular polygon from one of its sides")});
  add({"sketch.slot", QObject::tr("Center to Center Slot"), "slot",
       draw(sketch::slotTool, "center_to_center"), none, QObject::tr("A slot between the centers of its ends")});
  add({"sketch.slot_overall", QObject::tr("Overall Slot"), "slot",
       draw(sketch::slotTool, "overall"), none, QObject::tr("A slot from end to end")});
  add({"sketch.slot_center", QObject::tr("Center Point Slot"), "slot",
       draw(sketch::slotTool, "center_point"), none,
       QObject::tr("A slot from its center and the center of an end")});
  add({"sketch.slot_arc", QObject::tr("Three Point Arc Slot"), "slot-arc",
       draw(sketch::slotTool, "three_point_arc"), none, QObject::tr("A curved slot along a 3-point arc")});
  add({"sketch.slot_arc_center", QObject::tr("Center Point Arc Slot"), "slot-arc",
       draw(sketch::slotTool, "center_point_arc"), none,
       QObject::tr("A curved slot along an arc around a center")});
  add({"sketch.spline", QObject::tr("Fit Point Spline"), "spline-fit",
       [&c] { c.startTool(sketch::splineTool(c, false)); }, none,
       QObject::tr("A smooth curve through points, open or closed")});
  add({"sketch.spline_control", QObject::tr("Control Point Spline"), "spline-control",
       [&c] { c.startTool(sketch::splineTool(c, true)); }, none,
       QObject::tr("A smooth curve shaped by control points; Enter or a double-click ends it")});
  // Equation curves (mitcad#2237), after the splines.
  addEquationCurve(registry, c);
  addEditEquationCurve(registry, c);
  add({"sketch.text", QObject::tr("Text"), "text", [&c] { c.startTool(sketch::textTool(c)); }, none,
       QObject::tr("Adds a text at a point or in a frame, with its font, size and other settings")});
  addRectangularPattern(registry, c);
  addCircularPattern(registry, c);
  addMirror(registry, c);
  addProject(registry, c);
  addIntersect(registry, c);
  addCleanUpProjections(registry, c);
  addCleanUpStaleProjections(registry, c);
  addProjectAgain(registry, c);
  // Project Sketch Again (mitcad#4678).
  addProjectSketchAgain(registry, c);
  add({"sketch.dimension", QObject::tr("Sketch Dimension"), "dimension",
       [&c] {
         // The open sketch's controller (mitcad#5845).
         SketchController& t = c.commandTarget();
         // A viewport click's queued pick must reach the selection before
         // the tool captures it (mitcad#660).
         t.host().deliverPendingPicks();
         // Three or more objects selected: their equal spacing (mitcad#221).
         if (!dimensionEqualSpacing(t)) {
           t.startTool(sketch::dimensionTool(t));
         }
       },
       QKeySequence(Qt::Key_D),
       QObject::tr("Dimensions what is picked: a length, distance, angle, radius or diameter")});

  // --- MODIFY
  addFillet(registry, c);
  addBlendCurve(registry, c);
  addChamfer(registry, c);
  add({"sketch.trim", QObject::tr("Trim"), "trim", [&c] { SketchController& t = c.commandTarget(); t.startTool(sketch::trimTool(t)); },
       QKeySequence(Qt::Key_T), QObject::tr("Removes the piece of a curve between the curves and points that cut it")});
  add({"sketch.extend", QObject::tr("Extend"), "extend", [&c] { SketchController& t = c.commandTarget(); t.startTool(sketch::extendTool(t)); },
       none, QObject::tr("Extends a line or an arc to the next curve")});
  // Extend to Meet (mitcad#2178).
  add({"sketch.extend_to_meet", QObject::tr("Extend to Meet"), "extend-to-meet",
       [&c] { SketchController& t = c.commandTarget(); t.startTool(sketch::extendToMeetTool(t)); }, none,
       QObject::tr("Extends or shortens two lines or arcs to one corner where they meet")});
  // Break and Split at Point (mitcad#2108).
  add({"sketch.break", QObject::tr("Break"), "sketch-break", [&c] { SketchController& t = c.commandTarget(); t.startTool(sketch::breakTool(t)); }, none,
       QObject::tr("Splits a curve at the crossings and points around the click, keeping every piece")});
  add({"sketch.split", QObject::tr("Split at Point"), "sketch-split", [&c] { SketchController& t = c.commandTarget(); t.startTool(sketch::splitTool(t)); },
       none, QObject::tr("Splits a curve at a point, keeping both pieces")});
  addOffset(registry, c);
  addMove(registry, c);
  addScale(registry, c);
  addEditPattern(registry, c);
  addEditOffset(registry, c);
  addEditRho(registry, c);
  addEditText(registry, c);
  addPlaceText(registry, c); // the Text tool's panel (mitcad#6990)
  // QR codes (mitcad#473).
  addQrCode(registry, c);
  addEditCode(registry, c);
  add({"sketch.construction", QObject::tr("Construction"), "construction",
       [&c] { c.commandTarget().toggleConstruction(); }, QKeySequence(Qt::Key_X),
       QObject::tr("Turns the selected curves or new geometry into construction geometry and back")},
      CommandDef::Kind::Action);
  add({"sketch.centerline", QObject::tr("Centerline"), "centerline", [&c] { c.toggleCenterline(); }, none, QObject::tr("Turns the selected lines into center lines and back")},
      CommandDef::Kind::Action);
  addConvertProjected(registry, c);
  addProfileBoundary(registry, c);
  addFreezeProjection(registry, c);
  // Projection Position (mitcad#3705).
  addProjectionPosition(registry, c);
  // Convert to Curve (mitcad#3633).
  addConvertToCurve(registry, c);
  // Edit Convert to Curve of a linked one (mitcad#4153).
  addEditConvertToCurve(registry, c);
  // Simplify Spline (mitcad#5550).
  addSimplifySpline(registry, c);
  // Sketch repair for imported outlines (mitcad#5835).
  addJoinOpenEnds(registry, c);
  addCloseWithLine(registry, c);
  addRemoveDuplicates(registry, c);
  addMergeRegions(registry, c);
  addFitLinesAndArcs(registry, c);
  addCheckSketch(registry, c);
  addCleanUp(registry, c);
  add({"sketch.delete", QObject::tr("Delete"), "delete", [&c] { c.commandTarget().deleteSelection(); },
       QKeySequence(Qt::Key_Delete),
       QObject::tr("Deletes the selected sketch geometry, constraints and dimensions")},
      CommandDef::Kind::Action,
#ifdef Q_OS_MACOS
      // Mac keyboards have Backspace (the delete key) where others have Delete. A focused
      // text field still gets it first: QLineEdit accepts the ShortcutOverride for it.
      {QKeySequence(Qt::Key_Backspace)}
#else
      {}
#endif
  );
  // Copy, Cut and Paste of sketch geometry (mitcad#788, sketch/SketchClipboard.cpp):
  // the reserved keys, which are a text field's outside sketches.
  add({"sketch.cut", QObject::tr("Cut"), "cut", [&c] { c.cutSelection(); },
       QKeySequence(QKeySequence::Cut),
       QObject::tr("Copies the selected sketch geometry and its constraints, then deletes it")},
      CommandDef::Kind::Action);
  add({"sketch.copy", QObject::tr("Copy"), "copy", [&c] { c.copySelection(); },
       QKeySequence(QKeySequence::Copy),
       QObject::tr("Copies the selected sketch geometry with the constraints among it")},
      CommandDef::Kind::Action);
  add({"sketch.paste", QObject::tr("Paste"), "paste", [&c] { c.paste(); },
       QKeySequence(QKeySequence::Paste),
       QObject::tr("Places copied sketch geometry where you click, in this or another sketch")},
      CommandDef::Kind::Action);
  c.setToolIcon(QObject::tr("Paste"), QStringLiteral("paste")); // the Paste tool's cursor
  // Sketch blocks (mitcad#2110, sketch/SketchBlocks.cpp).
  add({"sketch.create_block", QObject::tr("Create Block"), "create-block", [&c] { c.createBlock(); }, none,
       QObject::tr("Makes the selected geometry a named block of the design and its first instance")});
  add({"sketch.insert_block", QObject::tr("Insert Block"), "insert-block", [&c] { c.insertBlock(); }, none,
       QObject::tr("Places an instance of a block of the design, which follows the block's edits")});
  add({"sketch.explode_block", QObject::tr("Explode Block"), "explode-block", [&c] { c.explodeBlock(); }, none,
       QObject::tr("Turns the selected block instance into plain geometry, keeping its constraints")},
      CommandDef::Kind::Action);
  add({"sketch.edit_block", QObject::tr("Edit Block"), "edit-block", [&c] { c.editBlock(); }, none,
       QObject::tr("Opens the selected instance's block for editing, which updates every instance")},
      CommandDef::Kind::Action);
  add({"sketch.finish_block", QObject::tr("Finish Block"), "finish-block", [&c] { c.finishBlock(false); }, none,
       QObject::tr("Takes the edit of the block: every instance of it follows")},
      CommandDef::Kind::Action);
  add({"sketch.cancel_block", QObject::tr("Cancel Block"), "cancel", [&c] { c.finishBlock(true); }, none,
       QObject::tr("Ends the edit of the block and leaves it as it was")},
      CommandDef::Kind::Action);
  c.setToolIcon(QObject::tr("Create Block"), QStringLiteral("create-block"));
  c.setToolIcon(QObject::tr("Insert Block"), QStringLiteral("insert-block"));
  // Explode Text (mitcad#2163, SketchController::explodeText): in the context
  // menu of a text and of a region a text bounds.
  add({"sketch.explode_text", QObject::tr("Explode Text"), "explode-text", [&c] { c.explodeText(); }, none,
       QObject::tr("Turns the selected text or QR code into plain lines and splines")},
      CommandDef::Kind::Action);

  // --- CONSTRAINTS
  for (const QString& id : sketchConstraintCommands()) {
    if (!id.startsWith(QStringLiteral("sketch.constraint."))) {
      continue; // Equal Spacing: registered below
    }
    const QString type = id.mid(static_cast<int>(QStringLiteral("sketch.constraint.").size()));
    CommandDef def = sketchCommand("", sketch::constraintName(type), "", CommandDef::Kind::Tool);
    def.id = id;
    def.icon = type == QStringLiteral("horizontal_vertical") ? QStringLiteral("horizontal-vertical")
               : type == QStringLiteral("symmetric")         ? QStringLiteral("symmetry")
               : type == QStringLiteral("smooth")            ? QStringLiteral("curvature")
                                                              : type;
    // Shift and a letter, in sketches only (mitcad#1229): the same command
    // as the palette's and the toolbar's button, its key in their tooltips,
    // Keyboard Shortcuts (Sketch) and the Keyboard and Mouse Overview.
    def.shortcut = sketchConstraintShortcut(type);
    def.keywords = {QStringLiteral("constraint")};
    c.setToolIcon(def.name, def.icon);
    def.run = [&c, type] {
      // The open sketch's controller (mitcad#5845).
      SketchController& t = c.commandTarget();
      if (!sketch::constrainSelection(t, type)) {
        t.startTool(sketch::constraintTool(t, type));
      }
    };
    if (type == QStringLiteral("horizontal_vertical")) {
      // Nearer to, or the other way when only that can be added
      // (mitcad#2184): the user guide says so.
      def.tooltip = QObject::tr("A line horizontal or vertical, or two points level or plumb");
    } else if (type == QStringLiteral("coincident")) {
      def.tooltip = QObject::tr("A point on a curve or at another point; two curve ends become one point");
    } else if (type == QStringLiteral("tangent") || type == QStringLiteral("smooth")) {
      // The end it applies at (mitcad#783).
      def.tooltip = QObject::tr("Two curves joined smoothly; pick each near the end where it should be tangent");
    } else if (type == QStringLiteral("fix")) {
      def.tooltip = QObject::tr("Fixes geometry in place, or frees it");
    } else if (type == QStringLiteral("collinear")) {
      // A visible straight body edge out of the plane too (mitcad#3237).
      def.tooltip = QObject::tr("Two lines on one line; a line can also go onto a straight body edge");
    }
    registry.add(def);
  }
  // Equal spacing (mitcad#221).
  registerEqualSpacingCommands(registry, c);
  // Auto Constrain (mitcad#2019).
  registerAutoConstrainCommands(registry, c);
  // Show Unconstrained (mitcad#2026, GitHub mitcad/Mitcad#413): the curves
  // and points that are not fully constrained selected; also the Sketch
  // Palette's button, the sketch's context menu and a click on the degrees
  // of freedom badge.
  add({"sketch.show_unconstrained", QObject::tr("Show Unconstrained"), "show-unconstrained", [&c] { c.commandTarget().selectUnconstrained(); },
       QKeySequence(), QObject::tr("Selects the curves and points that are not fully constrained")},
      CommandDef::Kind::Action);
  // Show Unconstrained Profile Curves (mitcad#3859): only the profile
  // curves (not construction) that are not fully constrained, from the
  // same solve of the whole sketch; beside Show Unconstrained in the
  // Constraints menu and the sketch's context menu.
  add({"sketch.show_unconstrained_profile", QObject::tr("Show Unconstrained Profile Curves"),
       "show-unconstrained-profile", [&c] { c.selectUnconstrainedProfileCurves(); }, QKeySequence(),
       QObject::tr("Selects the non-construction curves that are not fully constrained")},
      CommandDef::Kind::Action);
  // Hide/Show Bodies and Fade Bodies (mitcad#3236, GitHub mitcad/Mitcad#970):
  // the bodies' look while this 2D sketch is edited, whatever is selected,
  // also while a drawing tool runs and over a sketch command's panel
  // (duringCommands); the Sketch Palette's Hide Bodies and the sketch's
  // context menu change the same choice. V in a sketch and over its panels:
  // the 3D view's V is Hide/Show of the selection (view.toggle_visibility),
  // and Shift+V is Horizontal/Vertical. Fade Bodies has no key of its own;
  // Keyboard Shortcuts can give it one.
  const auto bodyLook = [&registry, &c](const char* id, const QString& name, const char* icon, const QString& tooltip,
                                        const QKeySequence& key, void (SketchController::*run)()) {
    CommandDef def = sketchCommand(id, name, icon, CommandDef::Kind::Action);
    def.tooltip = tooltip;
    def.shortcut = key;
    def.duringCommands = true;
    def.keywords = {QStringLiteral("bodies"),     QStringLiteral("body"),  QStringLiteral("hide"),
                    QStringLiteral("show"),       QStringLiteral("fade"),  QStringLiteral("transparent"),
                    QStringLiteral("visibility"), QStringLiteral("other"), QStringLiteral("toggle")};
    // A 2D sketch edited, also under a panel opened from it.
    def.enabled = [&c] { return c.isActive(); };
    def.disabledReason = [] { return QObject::tr("only while a 2D sketch is edited"); };
    def.run = [&c, run] { (c.*run)(); };
    registry.add(def);
  };
  bodyLook("sketch.toggle_bodies", QObject::tr("Hide/Show Bodies"), "eye-off",
           QObject::tr("Hides the bodies while you sketch, or shows them again"), QKeySequence(Qt::Key_V),
           &SketchController::toggleBodiesHidden);
  bodyLook("sketch.fade_bodies", QObject::tr("Fade Bodies"), "eye-half",
           QObject::tr("Makes the bodies faint while you sketch, or shows them as usual again"), QKeySequence(),
           &SketchController::toggleBodiesFaded);
  // The Sketch Palette's Show dimensions and Show constraints together
  // (mitcad#3205, GitHub mitcad/Mitcad#782), a step of their four
  // combinations at a time (mitcad#6970): A, in sketches only (V is
  // Hide/Show Bodies there). A text or value field still types the
  // letter: a line edit takes a plain letter before any shortcut.
  add({"sketch.toggle_annotations", QObject::tr("Hide/Show Constraints and Dimensions"), "eye",
       [&c] { c.commandTarget().toggleAnnotations(); }, QKeySequence(Qt::Key_A),
       QObject::tr("Steps through: both hidden, dimensions only, constraints only, both shown")},
      CommandDef::Kind::Action);
  // Trace Image (mitcad#2674).
  registerTraceImageCommands(registry, c);
  // Project with Options… beside Project, and Projection Link of projected
  // geometry (mitcad#3836).
  addProjectWithOptions(registry, c);
  addProjectionLink(registry, c);
  // Intersect with Options… beside Intersect (mitcad#4128).
  addIntersectWithOptions(registry, c);
}

} // namespace mitcad
