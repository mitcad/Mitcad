// SPDX-License-Identifier: MIT
// Kerf Cuts (mitcad/Mitcad#964; reference/manufacturing.md, "Kerf Cuts"): kerfs cut into
// the side of a flat board that ends up inside a bend, laid out as
// blocklayer.com's kerf spacing calculator does, so that the board bends to
// a radius when they close. In the Solid tab's Modify group, above Joinery.
// The panel shows the layout the preview found (the preview report's
// `kerf_cuts`) and fills the tool's sizes from a tool of the CAM machine
// library, copied, not linked.
#include <QCoreApplication>
#include <QDebug>
#include <QJsonArray>
#include <QJsonObject>

#include <cmath>
#include <exception>
#include <limits>
#include <memory>
#include <vector>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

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
const QString kLibrary = QStringLiteral("library");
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

// A tool of the machine library, as `cam_library_machine` gives it, with
// the machine's name.
struct LibraryTool {
  QString key;
  QString label;
  QJsonObject tool;
};

// The library's milling tools Kerf Cuts can use (flat, bull nose and ball
// end mills, V-bits), read once per panel.
struct Library {
  bool read = false;
  std::vector<LibraryTool> tools;
};

void readLibrary(Library& library, const CommandContext& context) {
  if (library.read) {
    return;
  }
  library.read = true;
  QJsonArray machines;
  try {
    machines = context.query({{QStringLiteral("query"), QStringLiteral("cam_library")}})
                   .toObject()
                   .value(QStringLiteral("machines"))
                   .toArray();
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("Kerf Cuts: the tool library was not read: %1").arg(QString::fromUtf8(e.what()));
    return;
  }
  for (const QJsonValue& value : machines) {
    const QJsonObject entry = value.toObject();
    const QString machine = entry.value(QStringLiteral("name")).toString();
    // One machine that cannot be read leaves the others listed.
    QJsonObject whole;
    try {
      whole = context
                  .query({{QStringLiteral("query"), QStringLiteral("cam_library_machine")},
                          {QStringLiteral("library"), entry.value(QStringLiteral("library"))},
                          {QStringLiteral("id"), entry.value(QStringLiteral("id"))}})
                  .toObject()
                  .value(QStringLiteral("machine"))
                  .toObject();
    } catch (const std::exception& e) {
      qInfo().noquote() << QStringLiteral("Kerf Cuts: the machine %1 was not read: %2")
                               .arg(machine, QString::fromUtf8(e.what()));
      continue;
    }
    for (const QJsonValue& item : whole.value(QStringLiteral("tools")).toArray()) {
      const QJsonObject tool = item.toObject();
      const QString kind = tool.value(QStringLiteral("shape")).toObject().value(QStringLiteral("kind")).toString();
      if (kind != QStringLiteral("flat_end_mill") && kind != QStringLiteral("bull_nose") &&
          kind != QStringLiteral("ball_end_mill") && kind != QStringLiteral("v_bit")) {
        continue;
      }
      const int number = tool.value(QStringLiteral("number")).toInt();
      library.tools.push_back(
          {entry.value(QStringLiteral("library")).toString() + QLatin1Char('/') +
               entry.value(QStringLiteral("id")).toString() + QLatin1Char('/') + QString::number(number),
           QStringLiteral("T%1 %2 (%3)").arg(number).arg(tool.value(QStringLiteral("name")).toString(), machine),
           tool});
    }
  }
}

// Sets a length input to `millimetres`, as a size the panel worked out.
void setLength(CommandState& state, const QString& id, double millimetres, const CommandContext& context) {
  state.setText(id, lengthText(millimetres, context));
  state.setValue(id, std::numeric_limits<double>::quiet_NaN());
}

// The library tool's sizes into the tool's inputs (mapping in the design:
// a flat or bull nose end mill is a straight bit, a ball end mill a ball tip
// without taper, a V-bit a flat tip with its included angle).
void applyTool(const QJsonObject& tool, CommandState& state, const CommandContext& context) {
  const QJsonObject shape = tool.value(QStringLiteral("shape")).toObject();
  const QString kind = shape.value(QStringLiteral("kind")).toString();
  const double diameter = tool.value(QStringLiteral("diameter")).toDouble();
  const double flutes = tool.value(QStringLiteral("flute_length")).toDouble();
  if (kind == QStringLiteral("flat_end_mill") || kind == QStringLiteral("bull_nose")) {
    state.setChoice(kTool, kStraight);
    setLength(state, kKerfWidth, diameter, context);
    setLength(state, kFluteLength, flutes, context);
  } else if (kind == QStringLiteral("ball_end_mill")) {
    state.setChoice(kTool, kTaperedBall);
    setLength(state, kBallRadius, diameter / 2.0, context);
    setLength(state, kDiameter, diameter, context);
    state.setChoice(kTaperBy, QStringLiteral("flute_length"));
    setLength(state, kFluteLength, flutes, context);
  } else if (kind == QStringLiteral("v_bit")) {
    state.setChoice(kTool, kTaperedFlat);
    setLength(state, kTipWidth, shape.value(QStringLiteral("tip_diameter")).toDouble(), context);
    setLength(state, kDiameter, diameter, context);
    state.setChoice(kTaperBy, QStringLiteral("angle"));
    // The library keeps the included angle in degrees.
    state.setText(kIncludedAngle, number(shape.value(QStringLiteral("angle")).toDouble()) + QStringLiteral(" deg"));
    state.setValue(kIncludedAngle, std::numeric_limits<double>::quiet_NaN());
  }
}

// A length for the result line: in the document's unit, without it.
QString shortNumber(double millimetres, const CommandContext& context) {
  const double unit = context.unitMillimetres();
  QString text = QString::number(millimetres / unit, 'f', unit > 1.0 ? 3 : 1);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text;
}

// The result line (mitcad/Mitcad#964): what blocklayer says, from the
// preview's layout.
InputNote resultNote(const CommandState& state, const CommandContext& context) {
  const QJsonObject layout = state.object(kLayout);
  if (layout.isEmpty()) {
    return InputNote{};
  }
  const QString unit = context.lengthUnit();
  const auto length = [&](const char* key) {
    return shortNumber(layout.value(QLatin1String(key)).toDouble(), context) + QLatin1Char(' ') + unit;
  };
  const int count = layout.value(QStringLiteral("count")).toInt();
  QStringList lines;
  const QString angle = number(std::round(layout.value(QStringLiteral("angle_deg")).toDouble() * 10.0) / 10.0);
  // The kerfs' lean from square (the query gives it only when it is not 0).
  const double kerfAngle = layout.value(QStringLiteral("kerf_angle_deg")).toDouble();
  const bool slantedKerfs = kerfAngle > 0.0;
  if (count == 1) {
    // One kerf may stay open at the bend: the count rounds up.
    if (layout.value(QStringLiteral("gap_at_target")).toDouble() > 0.001) {
      lines << QObject::tr("1 cut of %1, %2 open at %3°").arg(length("kerf_width"), length("gap_at_target"), angle);
    } else {
      lines << QObject::tr("1 cut of %1, closed at %2°").arg(length("kerf_width"), angle);
    }
  } else if (slantedKerfs) {
    // The spacing is square to the kerfs, the centers are on the center line.
    const double along = layout.value(QStringLiteral("spacing")).toDouble() / std::cos(kerfAngle * 3.14159265358979323846 / 180.0);
    // The count as %n (docs/ui-conventions.md, "Counts").
    lines << QObject::tr("%n cut(s) of %1 · %2 apart square to the kerfs (%3 on the center line) · %4 wood between · "
                         "kerfs %5 open at %6°",
                         nullptr, count)
                 .arg(length("kerf_width"), length("spacing"), shortNumber(along, context) + QLatin1Char(' ') + unit,
                      length("wood_between"), length("gap_at_target"), angle);
  } else {
    // The count as %n (docs/ui-conventions.md, "Counts").
    lines << QObject::tr("%n cut(s) of %1 at %2 centers · %3 wood between · kerfs %4 open at %5°", nullptr, count)
                 .arg(length("kerf_width"), length("spacing"), length("wood_between"), length("gap_at_target"), angle);
  }
  lines << QObject::tr("Radius %1 outside, %2 inside · arc %3 · cut %4 deep in %5")
               .arg(length("outside_radius"), length("inside_radius"), length("arc_length"), length("depth"),
                    length("thickness"));
  const double included = layout.value(QStringLiteral("included_angle_deg")).toDouble();
  if (included > 0.0) {
    lines << QObject::tr("Bit %1° included (%2° per side)")
                 .arg(number(std::round(included * 100.0) / 100.0),
                      number(std::round(included * 50.0) / 100.0));
  }
  if (slantedKerfs) {
    const QString lean = number(std::round(kerfAngle * 10.0) / 10.0);
    if (layout.contains(QStringLiteral("rise"))) {
      lines << QObject::tr("Helix: kerfs at %1° · rises %2 a turn · %3 between turns · %4 turns · %5 high · uses %6 of "
                           "board")
                   .arg(lean, length("rise"), length("turn_gap"), number(layout.value(QStringLiteral("turns")).toDouble()),
                        length("helix_height"), length("board_length_used"));
    } else {
      lines << QObject::tr("Kerfs at %1° from square, %2 hand")
                   .arg(lean, shownLabel(kHands, layout.value(QStringLiteral("hand")).toString()));
    }
  }
  QStringList centers;
  for (const QJsonValue& center : layout.value(QStringLiteral("centers")).toArray()) {
    centers << shortNumber(center.toDouble(), context);
  }
  if (slantedKerfs) {
    lines << QObject::tr("Centers on the center line, from the end (%1): %2 · ± %3 at the edges")
                 .arg(unit, centers.join(QStringLiteral(", ")), length("edge_offset"));
  } else {
    lines << QObject::tr("Centers from the end (%1): %2").arg(unit, centers.join(QStringLiteral(", ")));
  }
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
  auto library = std::make_shared<Library>();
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
      choiceInput(kTool, QObject::tr("Tool"), kTools, kStraight)
          .withTooltip(QObject::tr("The blade or bit that cuts the kerfs, which gives their section")),
      choiceInput(kLibrary, QObject::tr("From Library"), {{QString(), QStringLiteral("None")}}, QString())
          .withTooltip(QObject::tr("Fills the tool's sizes from a tool of your CAM machine library (copied, not linked)"))
          .withChoices([library, &context](const CommandState&) {
            readLibrary(*library, context);
            // None in the interface language (the panel shows this list as
            // it is, mitcad#3938), the library's tools under their names.
            QVector<QPair<QString, QString>> choices{{QString(), QCoreApplication::translate("Choice", "None")}};
            for (const LibraryTool& tool : library->tools) {
              choices.append({tool.key, tool.label});
            }
            return choices;
          })
          .withOnChange([library](CommandState& state, const CommandContext& model) {
            for (const LibraryTool& tool : library->tools) {
              if (tool.key == state.choice(kLibrary)) {
                applyTool(tool.tool, state, model);
              }
            }
          }),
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
  def.ended = [library](bool) { *library = Library{}; };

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
    state.setChoice(kLibrary, QString());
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
  return def;
}

} // namespace mitcad::cmd
