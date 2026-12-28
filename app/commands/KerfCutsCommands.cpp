// SPDX-License-Identifier: MIT
// Kerf Cuts (mitcad/Mitcad#964; reference/manufacturing.md, "Kerf Cuts"): kerfs cut into
// the side of a flat board that ends up inside a bend, laid out as
// blocklayer.com's kerf spacing calculator does, so that the board bends to
// a radius when they close. In the Solid tab's Modify group, above Joinery.
// The panel shows the layout the preview found (the preview report's
// `kerf_cuts`); its Tool fills the sizes from a tool of the design's
// machines or of the tool libraries (CutterChoice.hpp), copied, not linked.
#include <QCoreApplication>
#include <QDebug>
#include <QJsonArray>
#include <QJsonObject>

#include <cmath>

#include "../mcp/LogNames.hpp"
#include "BoardResultLines.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "CutterChoice.hpp"

// The fixed choices' labels, for the catalogues (docs/translations.md, "Fixed
// choices"): the panel translates them in the context Choice.
[[maybe_unused]] static const char* const kKerfCutsCommandsChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "In Longer Board"),
    QT_TRANSLATE_NOOP("Choice", "End to End"),
    QT_TRANSLATE_NOOP("Choice", "Curve Start"),
    QT_TRANSLATE_NOOP("Choice", "Curve Middle"),
    QT_TRANSLATE_NOOP("Choice", "Radius + Angle"),
    QT_TRANSLATE_NOOP("Choice", "Width + Height"),
    QT_TRANSLATE_NOOP("Choice", "Radius"),
    QT_TRANSLATE_NOOP("Choice", "Angle"),
    QT_TRANSLATE_NOOP("Choice", "Width"),
    QT_TRANSLATE_NOOP("Choice", "Height"),
    QT_TRANSLATE_NOOP("Choice", "Helix: Radius + Rise"),
    QT_TRANSLATE_NOOP("Choice", "Helix: Radius + Gap"),
    QT_TRANSLATE_NOOP("Choice", "Helix: Radius + Height"),
    QT_TRANSLATE_NOOP("Choice", "Right"),
    QT_TRANSLATE_NOOP("Choice", "Left"),
    QT_TRANSLATE_NOOP("Choice", "Outside"),
    QT_TRANSLATE_NOOP("Choice", "Inside"),
    QT_TRANSLATE_NOOP("Choice", "Saw / Straight Bit"),
    QT_TRANSLATE_NOOP("Choice", "V-Bit / Tapered, Flat Tip"),
    QT_TRANSLATE_NOOP("Choice", "Tapered, Ball Tip"),
    QT_TRANSLATE_NOOP("Choice", "Included Angle"),
    QT_TRANSLATE_NOOP("Choice", "Flute Length"),
    QT_TRANSLATE_NOOP("Choice", "Touching"),
    QT_TRANSLATE_NOOP("Choice", "Glue Gap"),
    QT_TRANSLATE_NOOP("Choice", "None"),
};

namespace mitcad::cmd {
namespace {

const QString kFace = QStringLiteral("face");
const QString kFrom = QStringLiteral("from");
const QString kExtent = QStringLiteral("extent");
const QString kMeasureTo = QStringLiteral("measure_to");
const QString kDistance = QStringLiteral("distance");
const QString kSpecifyBy = QStringLiteral("specify_by");
const QString kRadius = QStringLiteral("radius");
const QString kRadiusSide = QStringLiteral("radius_side");
const QString kAngle = QStringLiteral("angle");
const QString kWidth = QStringLiteral("width");
const QString kHeight = QStringLiteral("height");
const QString kTool = QStringLiteral("tool");
const QString kKerfWidth = QStringLiteral("kerf_width");
const QString kFluteLength = QStringLiteral("flute_length");
const QString kTipWidth = QStringLiteral("tip_width");
const QString kBallRadius = QStringLiteral("ball_radius");
const QString kDiameter = QStringLiteral("diameter");
const QString kTaperBy = QStringLiteral("taper_by");
const QString kIncludedAngle = QStringLiteral("included_angle");
const QString kMinThickness = QStringLiteral("min_thickness");
const QString kKerfsClose = QStringLiteral("kerfs_close");
const QString kGlueGap = QStringLiteral("glue_gap");
const QString kKerfAngle = QStringLiteral("kerf_angle");
const QString kHand = QStringLiteral("hand");
const QString kRise = QStringLiteral("rise");
const QString kTurnGap = QStringLiteral("turn_gap");
const QString kHelixHeight = QStringLiteral("helix_height");
// The helix choices of Specify By.
const QString kHelixRise = QStringLiteral("helix_rise");
const QString kHelixGap = QStringLiteral("helix_gap");
const QString kTurns = QStringLiteral("turns");
const QString kResult = QStringLiteral("result");
// The layout of the last preview (the report's `kerf_cuts`).
const QString kLayout = QStringLiteral("layout");

const QString kLonger = QStringLiteral("in_longer_board");
const QString kEndToEnd = QStringLiteral("end_to_end");
const QString kStraight = QStringLiteral("straight");
const QString kTaperedFlat = QStringLiteral("tapered_flat");
const QString kTaperedBall = QStringLiteral("tapered_ball");

const Choices kExtents = {
    {kLonger, QStringLiteral("In Longer Board")},
    {kEndToEnd, QStringLiteral("End to End")},
};

const Choices kMeasures = {
    {QStringLiteral("start"), QStringLiteral("Curve Start")},
    {QStringLiteral("middle"), QStringLiteral("Curve Middle")},
};

const Choices kLongerSpecs = {
    {QStringLiteral("radius_angle"), QStringLiteral("Radius + Angle")},
    {QStringLiteral("width_height"), QStringLiteral("Width + Height")},
    {QStringLiteral("helix_rise"), QStringLiteral("Helix: Radius + Rise")},
    {QStringLiteral("helix_gap"), QStringLiteral("Helix: Radius + Gap")},
    {QStringLiteral("helix_height"), QStringLiteral("Helix: Radius + Height")},
};

const Choices kEndToEndSpecs = {
    {QStringLiteral("radius"), QStringLiteral("Radius")},
    {QStringLiteral("angle"), QStringLiteral("Angle")},
    {QStringLiteral("width"), QStringLiteral("Width")},
    {QStringLiteral("height"), QStringLiteral("Height")},
    {QStringLiteral("width_height"), QStringLiteral("Width + Height")},
    {QStringLiteral("helix_rise"), QStringLiteral("Helix: Radius + Rise")},
    {QStringLiteral("helix_gap"), QStringLiteral("Helix: Radius + Gap")},
    {QStringLiteral("helix_height"), QStringLiteral("Helix: Radius + Height")},
};

const Choices kHands = {
    {QStringLiteral("right"), QStringLiteral("Right")},
    {QStringLiteral("left"), QStringLiteral("Left")},
};

const Choices kSides = {
    {QStringLiteral("outside"), QStringLiteral("Outside")},
    {QStringLiteral("inside"), QStringLiteral("Inside")},
};

const Choices kTools = {
    {kStraight, QStringLiteral("Saw / Straight Bit")},
    {kTaperedFlat, QStringLiteral("V-Bit / Tapered, Flat Tip")},
    {kTaperedBall, QStringLiteral("Tapered, Ball Tip")},
};

const Choices kTapers = {
    {QStringLiteral("angle"), QStringLiteral("Included Angle")},
    {QStringLiteral("flute_length"), QStringLiteral("Flute Length")},
};

const Choices kCloses = {
    {QStringLiteral("touching"), QStringLiteral("Touching")},
    {QStringLiteral("glue_gap"), QStringLiteral("Glue Gap")},
};

bool longer(const CommandState& state) { return state.choice(kExtent) != kEndToEnd; }

const Choices& specsOf(const CommandState& state) { return longer(state) ? kLongerSpecs : kEndToEndSpecs; }

// Whether the bend's Specify By is one of the helix choices.
bool helix(const CommandState& state) { return state.choice(kSpecifyBy).startsWith(QStringLiteral("helix_")); }

// Whether the bend's Specify By takes `field` (radius, angle, width, height,
// kerf_angle, rise, turn_gap, helix_height, turns).
bool specifies(const CommandState& state, const QString& field) {
  const QString spec = state.choice(kSpecifyBy);
  if (spec == QStringLiteral("radius_angle")) {
    return field == kRadius || field == kAngle || field == kKerfAngle;
  }
  if (spec == QStringLiteral("width_height")) {
    return field == kWidth || field == kHeight;
  }
  if (helix(state)) {
    // A helix takes its radius, its own size and, In Longer Board, its turns.
    if (field == kTurns) {
      return longer(state);
    }
    return field == kRadius || (spec == kHelixRise && field == kRise) || (spec == kHelixGap && field == kTurnGap) ||
           (spec == kHelixHeight && field == kHelixHeight);
  }
  return spec == field || (field == kKerfAngle && (spec == kRadius || spec == kAngle));
}

// Whether the kerfs are slanted: a Kerf Angle not 0 (a helix derives its own).
bool slanted(const CommandState& state) {
  const double angle = state.value(kKerfAngle);
  return specifies(state, kKerfAngle) && std::isfinite(angle) && angle > 1e-9;
}

bool tapered(const CommandState& state) { return state.choice(kTool) != kStraight; }

bool byAngle(const CommandState& state) { return state.choice(kTaperBy) != QStringLiteral("flute_length"); }

// A chosen tool's sizes into the tool's inputs (mitcad#7226): a flat or
// bull nose end mill is a straight bit, a ball end mill a ball tip without
// taper, an engraving cutter (V-bit) or a chamfer mill a flat tip with its
// included angle.
void applyTool(const QJsonObject& tool, CommandState& state, const CommandContext& context) {
  const QJsonObject shape = tool.value(QStringLiteral("shape")).toObject();
  const QString kind = shape.value(QStringLiteral("kind")).toString();
  const double diameter = tool.value(QStringLiteral("diameter")).toDouble();
  const double flutes = tool.value(QStringLiteral("flute_length")).toDouble();
  if (kind == QStringLiteral("flat") || kind == QStringLiteral("bull")) {
    state.setChoice(kTool, kStraight);
    setCutterLength(state, kKerfWidth, diameter, context);
    setCutterLength(state, kFluteLength, flutes, context);
  } else if (kind == QStringLiteral("ball")) {
    state.setChoice(kTool, kTaperedBall);
    setCutterLength(state, kBallRadius, diameter / 2.0, context);
    setCutterLength(state, kDiameter, diameter, context);
    state.setChoice(kTaperBy, QStringLiteral("flute_length"));
    setCutterLength(state, kFluteLength, flutes, context);
  } else if (kind == QStringLiteral("engraver") || kind == QStringLiteral("chamfer")) {
    state.setChoice(kTool, kTaperedFlat);
    setCutterLength(state, kTipWidth, shape.value(QStringLiteral("tip_diameter")).toDouble(), context);
    setCutterLength(state, kDiameter, diameter, context);
    state.setChoice(kTaperBy, QStringLiteral("angle"));
    setCutterAngle(state, kIncludedAngle, shape.value(QStringLiteral("angle")).toDouble());
  }
}

// The result line (mitcad/Mitcad#964): what blocklayer says, from the
// preview's layout.
InputNote resultNote(const CommandState& state, const CommandContext& context) {
  const QJsonObject layout = state.object(kLayout);
  if (layout.isEmpty()) {
    return InputNote{};
  }
  const QStringList lines = kerfCutsResultLines(layout, {context.lengthUnit(), context.unitMillimetres()});
  return InputNote{lines.join(QLatin1Char('\n')), {}, {}};
}

// Whether a value's text is empty or a plain zero ("0", "0 deg", "0°"):
// a Kerf Angle of 0 stays out of the definition (square kerfs).
bool plainZero(const QString& expression) {
  QString text = expression.trimmed();
  if (text.endsWith(QChar(0x00B0))) {
    text.chop(1);
  }
  if (text.isEmpty()) {
    return true;
  }
  bool number = false;
  const double value = text.section(QLatin1Char(' '), 0, 0).toDouble(&number);
  return number && value == 0.0 && text.count(QLatin1Char(' ')) <= 1;
}

// A value input's expression into the definition, when it has one.
void addValue(QJsonObject& def, const QString& field, const CommandState& state, const QString& input) {
  const QString expression = state.expression(input);
  if (!expression.isEmpty()) {
    def.insert(field, expression);
  }
}

} // namespace

CommandDef kerfCutsCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.kerf_cuts");
  def.name = QObject::tr("Kerf Cuts");
  def.icon = QStringLiteral("kerf_cuts");
  def.tooltip = QObject::tr("Kerfs cut into a board so that it bends to a radius");
  def.keywords = {QStringLiteral("kerf"), QStringLiteral("bend"), QStringLiteral("wood"), QStringLiteral("cnc"),
                  QStringLiteral("router"), QStringLiteral("saw"), QStringLiteral("curve")};
  def.featureType = QStringLiteral("kerf_cuts");
  // The kerfs only cut (mitcad#4891): their tool is drawn as a cut's.
  def.cutPreview = true;
  def.inputs = {
      selectionInput(kFace, QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withoutMeshes()
          .withTooltip(QObject::tr("The planar face to cut into: the side inside the bend"))
          .withAccepts([](const SelectionItem& item) { return isPlanar(item); }),
      selectionInput(kFrom, QObject::tr("From"), SelectKind::Face | SelectKind::Edge, 1, 1)
          .withoutMeshes()
          .withTooltip(QObject::tr("The board's end the bend is measured from: an end face, or an edge of the face"))
          .withAccepts([](const SelectionItem& item) {
            return item.kind == SelectKind::Face ? isPlanar(item) : isStraightLine(item);
          }),
      choiceInput(kExtent, QObject::tr("Extent"), kExtents, kLonger)
          .withTooltip(QObject::tr("In Longer Board: the bend along a stretch of the board. End to End: the whole board"))
          .withOnChange([](CommandState& state, const CommandContext&) {
            // A Specify By the other extent does not offer takes its first.
            const Choices& specs = specsOf(state);
            for (const auto& spec : specs) {
              if (spec.first == state.choice(kSpecifyBy)) {
                return;
              }
            }
            state.setChoice(kSpecifyBy, specs.first().first);
          }),
      choiceInput(kMeasureTo, QObject::tr("Measure To"), kMeasures, QStringLiteral("start"))
          .withTooltip(QObject::tr("Curve Start: Distance to the first kerf. Curve Middle: to the bend's middle"))
          .withVisible(longer),
      valueInput(kDistance, QObject::tr("Distance"), ValueKind::Length, QStringLiteral("100 mm"))
          .withTooltip(QObject::tr("From the board's end to the bend's start or middle"))
          .withVisible(longer),
      choiceInput(kSpecifyBy, QObject::tr("Specify By"), kLongerSpecs, QStringLiteral("radius_angle"))
          .withChoices([](const CommandState& state) { return specsOf(state); })
          .withTooltip(QObject::tr("The values that give the bend; End to End solves the rest from the board's "
                                   "length")),
      valueInput(kRadius, QObject::tr("Radius"), ValueKind::Length, QStringLiteral("300 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The bend's radius, on the side Measured On says"))
          .withVisible([](const CommandState& state) { return specifies(state, kRadius); }),
      valueInput(kAngle, QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("90 deg"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the board turns over the bend, at most 360 degrees"))
          .withVisible([](const CommandState& state) { return specifies(state, kAngle); }),
      valueInput(kWidth, QObject::tr("Width"), ValueKind::Length, QStringLiteral("424 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The bend's span, from end to end of its arc"))
          .withVisible([](const CommandState& state) { return specifies(state, kWidth); }),
      valueInput(kHeight, QObject::tr("Height"), ValueKind::Length, QStringLiteral("88 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How high the bend rises over its span"))
          .withVisible([](const CommandState& state) { return specifies(state, kHeight); }),
      valueInput(kKerfAngle, QObject::tr("Kerf Angle"), ValueKind::Angle, QStringLiteral("0"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the kerfs lean from square to the board's edges; 0 for a ring, more for a helix"))
          .withVisible([](const CommandState& state) { return specifies(state, kKerfAngle); }),
      valueInput(kRise, QObject::tr("Rise per Turn"), ValueKind::Length, QStringLiteral("120 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far the helix climbs along its axis in one turn"))
          .withVisible([](const CommandState& state) { return specifies(state, kRise); }),
      valueInput(kTurnGap, QObject::tr("Gap Between Turns"), ValueKind::Length, QStringLiteral("20 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The space between one turn of the board and the next"))
          .withVisible([](const CommandState& state) { return specifies(state, kTurnGap); }),
      valueInput(kHelixHeight, QObject::tr("Helix Height"), ValueKind::Length, QStringLiteral("300 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The height of the whole helix, the board's width included"))
          .withVisible([](const CommandState& state) { return specifies(state, kHelixHeight); }),
      valueInput(kTurns, QObject::tr("Turns"), ValueKind::Unitless, QStringLiteral("1.5"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How many turns the helix makes in the board"))
          .withVisible([](const CommandState& state) { return specifies(state, kTurns); }),
      choiceInput(kHand, QObject::tr("Hand"), kHands, QStringLiteral("right"))
          .withTooltip(QObject::tr("Which way the helix winds, Right or Left"))
          .withVisible([](const CommandState& state) { return helix(state) || slanted(state); }),
      choiceInput(kRadiusSide, QObject::tr("Measured On"), kSides, QStringLiteral("outside"))
          .withTooltip(QObject::tr("Whether Radius, Width and Height are of the bend's outside or inside"))
          .withVisible([](const CommandState& state) {
            return specifies(state, kRadius) || specifies(state, kWidth) || specifies(state, kHeight);
          }),
      choiceInput(kTool, QObject::tr("Tool Type"), kTools, kStraight)
          .withTooltip(QObject::tr("The blade or bit that cuts the kerfs, which gives their section")),
      valueInput(kKerfWidth, QObject::tr("Kerf Width"), ValueKind::Length, QStringLiteral("2 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The saw blade's or straight bit's cutting width"))
          .withVisible([](const CommandState& state) { return !tapered(state); }),
      valueInput(kTipWidth, QObject::tr("Tip Width"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The flat tip's width; 0 for a sharp V"))
          .withVisible([](const CommandState& state) { return state.choice(kTool) == kTaperedFlat; }),
      valueInput(kBallRadius, QObject::tr("Ball Radius"), ValueKind::Length, QStringLiteral("0.5 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The tip's radius, R in a vendor's R0.5-15-D3.175"))
          .withVisible([](const CommandState& state) { return state.choice(kTool) == kTaperedBall; }),
      valueInput(kDiameter, QObject::tr("Diameter"), ValueKind::Length, QStringLiteral("6 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The bit's widest cutting diameter"))
          .withVisible(tapered),
      choiceInput(kTaperBy, QObject::tr("Taper By"), kTapers, QStringLiteral("angle"))
          .withTooltip(QObject::tr("How the bit's taper is given: its included angle, or the length it widens over"))
          .withVisible(tapered),
      valueInput(kIncludedAngle, QObject::tr("Included Angle"), ValueKind::Angle, QStringLiteral("60 deg"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The angle between the bit's two flanks, below 180 degrees"))
          .withVisible([](const CommandState& state) { return tapered(state) && byAngle(state); }),
      valueInput(kFluteLength, QObject::tr("Flute Length"), ValueKind::Length, QString())
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How deep the bit cuts; for a tapered bit, where it reaches its diameter"))
          .withAuto([](const CommandState& state, const CommandContext&) {
            return tapered(state) ? QString() : QObject::tr("no limit");
          })
          .withVisible([](const CommandState& state) { return !tapered(state) || !byAngle(state); }),
      valueInput(kMinThickness, QObject::tr("Min Thickness"), ValueKind::Length, QStringLiteral("3 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The wood left under the kerfs")),
      choiceInput(kKerfsClose, QObject::tr("Kerfs Close"), kCloses, QStringLiteral("touching"))
          .withTooltip(QObject::tr("Touching: the kerfs close at the bend. Glue Gap: they stay a little open for glue")),
      valueInput(kGlueGap, QObject::tr("Glue Gap"), ValueKind::Length, QString())
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How open the kerfs stay at the bend; empty or 0 spaces them as blocklayer does"))
          .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("blocklayer"); })
          .withVisible([](const CommandState& state) { return state.choice(kKerfsClose) == QStringLiteral("glue_gap"); }),
      noteInput(
          kResult, [&context](const CommandState& state) { return resultNote(state, context); },
          [](int, const CommandState&, const CommandContext&) {}),
  };
  def.enabled = [&context] { return hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const Selection& faces = state.items(kFace);
    const Selection& from = state.items(kFrom);
    if (faces.isEmpty() || from.isEmpty()) {
      return result;
    }
    const QString body = faces.first().owner;
    if (from.first().owner != body) {
      return Built::failure(QObject::tr("From must be on the board the face is on."), kFrom);
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("kerf_cuts")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("face"), faces.first().name}};
    result.def.insert(from.first().kind == SelectKind::Face ? QStringLiteral("from_face") : QStringLiteral("from_edge"),
                      from.first().name);
    if (!longer(state)) {
      result.def.insert(kExtent, kEndToEnd);
    } else {
      if (state.choice(kMeasureTo) == QStringLiteral("middle")) {
        result.def.insert(kMeasureTo, QStringLiteral("middle"));
      }
      addValue(result.def, kDistance, state, kDistance);
    }
    result.def.insert(kSpecifyBy, state.choice(kSpecifyBy));
    for (const QString& field : {kRadius, kAngle, kWidth, kHeight, kRise, kTurnGap, kHelixHeight}) {
      if (specifies(state, field)) {
        addValue(result.def, field, state, field);
      }
    }
    // Only a slanted kerf has a Kerf Angle and a Hand; a helix derives its angle.
    // A Kerf Angle typed as a parameter or an expression is kept even while it
    // is 0 now; a plain 0 is left out (square kerfs).
    const bool kerfAngleSet = specifies(state, kKerfAngle) && !plainZero(state.expression(kKerfAngle));
    if (kerfAngleSet) {
      addValue(result.def, kKerfAngle, state, kKerfAngle);
    }
    if (helix(state) || slanted(state) || kerfAngleSet) {
      if (state.choice(kHand) == QStringLiteral("left")) {
        result.def.insert(kHand, QStringLiteral("left"));
      }
    }
    if (helix(state) && longer(state)) {
      addValue(result.def, kTurns, state, kTurns);
    }
    if (state.choice(kRadiusSide) == QStringLiteral("inside")) {
      result.def.insert(kRadiusSide, QStringLiteral("inside"));
    }
    const QString tool = state.choice(kTool);
    result.def.insert(kTool, tool);
    if (tool == kStraight) {
      addValue(result.def, kKerfWidth, state, kKerfWidth);
      addValue(result.def, kFluteLength, state, kFluteLength);
    } else {
      addValue(result.def, QStringLiteral("tip"), state, tool == kTaperedFlat ? kTipWidth : kBallRadius);
      addValue(result.def, kDiameter, state, kDiameter);
      if (byAngle(state)) {
        addValue(result.def, kIncludedAngle, state, kIncludedAngle);
      } else {
        result.def.insert(kTaperBy, QStringLiteral("flute_length"));
        addValue(result.def, kFluteLength, state, kFluteLength);
      }
    }
    addValue(result.def, kMinThickness, state, kMinThickness);
    if (state.choice(kKerfsClose) == QStringLiteral("glue_gap")) {
      result.def.insert(kKerfsClose, QStringLiteral("glue_gap"));
      addValue(result.def, kGlueGap, state, kGlueGap);
    }
    return result;
  };

  // The layout the preview found, for the result line: the panel is shown
  // again (from the cached preview) when it changed.
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    const QJsonObject layout = report.value(QStringLiteral("kerf_cuts")).toObject();
    if (layout == state.object(kLayout)) {
      return false;
    }
    state.setObject(kLayout, layout);
    return true;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString body = str(feature, "body");
    state.setItems(kFace, {itemOf(QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("face"), feature.value(kFace)}},
                                  context)});
    if (feature.contains(QStringLiteral("from_face"))) {
      state.setItems(kFrom, {itemOf(QJsonObject{{QStringLiteral("body"), body},
                                                {QStringLiteral("face"), feature.value(QStringLiteral("from_face"))}},
                                    context)});
    } else {
      state.setItems(kFrom, {SelectionItem{SelectKind::Edge, body, str(feature, "from_edge"), QString()}});
    }
    const auto choice = [&](const QString& id, const QString& fallback) {
      const QString value = feature.value(id).toString();
      state.setChoice(id, value.isEmpty() ? fallback : value);
    };
    choice(kExtent, kLonger);
    choice(kMeasureTo, QStringLiteral("start"));
    choice(kSpecifyBy, QStringLiteral("radius_angle"));
    choice(kHand, QStringLiteral("right"));
    choice(kRadiusSide, QStringLiteral("outside"));
    choice(kTool, kStraight);
    choice(kTaperBy, QStringLiteral("angle"));
    choice(kKerfsClose, QStringLiteral("touching"));
    for (const QString& field :
         {kDistance, kRadius, kAngle, kKerfAngle, kRise, kTurnGap, kHelixHeight, kTurns, kWidth, kHeight, kKerfWidth, kFluteLength, kDiameter, kIncludedAngle,
          kMinThickness, kGlueGap}) {
      loadValue(state, field, feature.value(field), feature, context);
    }
    const QString tipInput = feature.value(kTool).toString() == kTaperedBall ? kBallRadius : kTipWidth;
    loadValue(state, tipInput, feature.value(QStringLiteral("tip")), feature, context);
    state.setObject(kLayout, QJsonObject());
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added kerf cuts (%1), %2 kerfs")
        .arg(label(kTools, state.choice(kTool)))
        .arg(state.object(kLayout).value(QStringLiteral("count")).toInt());
  };
  // The blade's or bit's sizes from the design's machines or the tool
  // libraries (mitcad#7226).
  addCutterChoice(def, context, kTool,
                  {QStringLiteral("kerf_cuts"),
                   applyTool,
                   {kTool, kKerfWidth, kTipWidth, kBallRadius, kDiameter, kTaperBy, kIncludedAngle, kFluteLength},
                   {}});
  return def;
}

} // namespace mitcad::cmd
