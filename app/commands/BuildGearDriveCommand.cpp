// SPDX-License-Identifier: MIT
// Gear Drive (mitcad#2608, mitcad#2827, mitcad#2932; app/COMMANDS.md,
// BUILD › PLACE, "Gear Drive"; reference/holes-machine-elements.md, "Gear Drive"): a planetary
// set, a gear train, a rack and pinion, a bevel pair, a worm drive or a
// crown drive placed as one drive, its
// moving members components on joints with motion links that keep the
// teeth in mesh, optionally in a housing with a bore at each shaft. The
// drive goes where Place On puts it (PlaceInputs.hpp: a plane or a face at
// a point, or a shaft's axis), its first gear (the sun, the first gear of
// a train, the pinion, the first bevel gear, the wheel, the crown gear)
// about the placement's axis;
// Type chooses the drive and its inputs. The note shows the model's
// `gear_drive_values` (the ratios, the ring's teeth, the centre
// distances); a set that cannot be made is refused in its words before a
// preview. The whole drive is previewed as new bodies (the command applied
// and taken back, CommandDef::previewAsNew) and OK makes it in one undo
// step (`add_gear_drive`). With a member of a drive (or the drive's
// component) selected before the command, the panel opens on that drive:
// its definition in the inputs, no placement, and OK changes it in place
// (`edit_gear_drive`: the members, joints and links it still has keep
// their ids).
#include "BuildGearDriveCommand.hpp"

#include <cmath>
#include <exception>
#include <optional>

#include <QChar>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QRegularExpression>
#include <QStringList>
#include <QtLogging>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "../build/BuildModel.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "CommandSupport.hpp"
#include "PlaceInputs.hpp"

namespace mitcad {
namespace {

constexpr double kDegree = 3.14159265358979323846 / 180.0;

const QString kType = QStringLiteral("type");
const QString kPlanetary = QStringLiteral("planetary");
const QString kTrain = QStringLiteral("gear_train");
const QString kRack = QStringLiteral("rack_pinion");
const QString kBevel = QStringLiteral("bevel_pair");
const QString kWorm = QStringLiteral("worm_drive");
const QString kCrown = QStringLiteral("crown_drive");
const cmd::Choices kTypes = {{kPlanetary, QStringLiteral("Planetary")},
                             {kTrain, QStringLiteral("Gear Train")},
                             {kRack, QStringLiteral("Rack and Pinion")},
                             {kBevel, QStringLiteral("Bevel Pair")},
                             {kWorm, QStringLiteral("Worm Drive")},
                             {kCrown, QStringLiteral("Crown Drive")}};
const QString kRing = QStringLiteral("ring");
const QString kSun = QStringLiteral("sun");
const QString kCarrier = QStringLiteral("carrier");
const cmd::Choices kFixedMembers = {{kRing, QStringLiteral("Ring")},
                                    {kSun, QStringLiteral("Sun")},
                                    {kCarrier, QStringLiteral("Carrier")}};
// The Type and Fixed labels for the catalogues.
[[maybe_unused]] constexpr const char* kChoiceLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "Planetary"), QT_TRANSLATE_NOOP("Choice", "Gear Train"),
    QT_TRANSLATE_NOOP("Choice", "Rack and Pinion"), QT_TRANSLATE_NOOP("Choice", "Bevel Pair"),
    QT_TRANSLATE_NOOP("Choice", "Worm Drive"),      QT_TRANSLATE_NOOP("Choice", "Ring"),
    QT_TRANSLATE_NOOP("Choice", "Sun"),             QT_TRANSLATE_NOOP("Choice", "Carrier"),
    QT_TRANSLATE_NOOP("Choice", "Crown Drive")};
const cmd::Choices kPressureAngles = {{QStringLiteral("20"), QStringLiteral("20") + QChar(0x00B0)},
                                      {QStringLiteral("14.5"), QStringLiteral("14.5") + QChar(0x00B0)},
                                      {QStringLiteral("25"), QStringLiteral("25") + QChar(0x00B0)}};

const QString kModule = QStringLiteral("module");
const QString kFaceWidth = QStringLiteral("face_width");
const QString kPressure = QStringLiteral("pressure_angle");
const QString kHelical = QStringLiteral("helical");
const QString kHelix = QStringLiteral("helix_angle");
const QString kSunTeeth = QStringLiteral("sun_teeth");
const QString kPlanetTeeth = QStringLiteral("planet_teeth");
const QString kPlanets = QStringLiteral("planets");
const QString kFixed = QStringLiteral("fixed");
const QString kSunBore = QStringLiteral("sun_bore");
const QString kPlanetBore = QStringLiteral("planet_bore");
const QString kTeeth = QStringLiteral("teeth");
const QString kCompound = QStringLiteral("compound");
const QString kPinionTeeth = QStringLiteral("pinion_teeth");
const QString kRackTeeth = QStringLiteral("rack_teeth");
const QString kFirstTeeth = QStringLiteral("first_teeth");
const QString kSecondTeeth = QStringLiteral("second_teeth");
const QString kShaftAngle = QStringLiteral("shaft_angle");
const QString kBore = QStringLiteral("bore");
const QString kBacklash = QStringLiteral("backlash");
const QString kContactSet = QStringLiteral("contact_set");
// A worm drive (mitcad#2827).
const QString kStarts = QStringLiteral("starts");
const QString kWheelTeeth = QStringLiteral("wheel_teeth");
const QString kLeadAngle = QStringLiteral("lead_angle");
const QString kWormLength = QStringLiteral("worm_length");
const QString kLeftHanded = QStringLiteral("left_handed");
const QString kWormBore = QStringLiteral("worm_bore");
// A crown drive (mitcad#2932): the pinion's teeth are kPinionTeeth, its
// bore kBore.
const QString kCrownTeeth = QStringLiteral("crown_teeth");
const QString kCrownBore = QStringLiteral("crown_bore");
// The housing (mitcad#2827).
const QString kHousing = QStringLiteral("housing");
const QString kHousingWall = QStringLiteral("housing_wall");
const QString kHousingClearance = QStringLiteral("housing_clearance");
// The drive the panel opened on: {"component", "name"}; empty for a new
// drive.
const QString kEditing = QStringLiteral("editing");

bool isType(const CommandState& state, const QString& type) { return state.choice(kType) == type; }

QString editedComponent(const CommandState& state) {
  return state.object(kEditing).value(QStringLiteral("component")).toString();
}

bool editing(const CommandState& state) { return !editedComponent(state).isEmpty(); }

// Placed by a pick; a drive opened again stays where it is.
cmd::PlacePanel placePanel() {
  cmd::PlacePanel panel;
  panel.command = QObject::tr("Gear Drive");
  panel.offered = [](const CommandState& state) { return !editing(state); };
  // Angle turns the drive about its axis (a rack's direction, the first
  // planet's).
  panel.turns = [](const CommandState& state) { return !editing(state); };
  return panel;
}

// What an empty optional field stands for (its placeholder): an empty
// value field is refused unless it has one.
QString noBore(const CommandState&, const CommandContext&) { return QObject::tr("None"); }
QString asManyAsThePinion(const CommandState&, const CommandContext&) { return QObject::tr("As many as the pinion"); }
QString diameterFactorTen(const CommandState&, const CommandContext&) { return QObject::tr("For a diameter factor of 10"); }
QString enoughToEngage(const CommandState&, const CommandContext&) { return QObject::tr("Long enough to engage"); }
QString twiceTheModule(const CommandState&, const CommandContext&) { return QObject::tr("Twice the module, at least 3 mm"); }
QString theModule(const CommandState&, const CommandContext&) { return QObject::tr("The module, at least 1 mm"); }

// The teeth typed in order ("20, 40, 30"); empty when one does not read
// as a number.
QJsonArray teethList(const QString& text) {
  QJsonArray teeth;
  const QStringList parts = text.split(QRegularExpression(QStringLiteral("[,;\\s]+")), Qt::SkipEmptyParts);
  for (const QString& part : parts) {
    bool ok = false;
    const double z = part.toDouble(&ok);
    if (!ok) {
      return QJsonArray();
    }
    teeth.append(z);
  }
  return teeth;
}

// The drive's definition as the model takes it (lengths in mm, angles in
// radians), or what is missing and the input it is about.
struct DriveFields {
  QJsonObject drive;
  QString problem;
  QString input;
};

DriveFields driveOf(const CommandState& state) {
  DriveFields out;
  const QString type = state.choice(kType);
  out.drive.insert(QStringLiteral("type"), type);
  const auto need = [&state, &out](const QString& key, const QString& missing) {
    const double value = state.value(key);
    if (!std::isfinite(value)) {
      if (out.problem.isEmpty()) {
        out.problem = missing;
        out.input = key;
      }
      return;
    }
    out.drive.insert(key, value);
  };
  // A value left empty (or 0) is left out: none, or the model's default.
  const auto optional = [&state, &out](const QString& key) {
    const double value = state.value(key);
    if (std::isfinite(value) && value > 0.0) {
      out.drive.insert(key, value);
    }
  };
  need(kModule, QObject::tr("Type the module of the gears."));
  need(kFaceWidth, QObject::tr("Type the face width of the gears."));
  const QString pressure = state.choice(kPressure);
  if (!pressure.isEmpty() && pressure != QStringLiteral("20")) {
    out.drive.insert(kPressure, pressure.toDouble() * kDegree);
  }
  if (type != kBevel && type != kWorm && type != kCrown && state.checked(kHelical)) {
    need(kHelix, QObject::tr("Type the helix angle."));
  }
  optional(kBacklash);
  if (state.checked(kContactSet)) {
    out.drive.insert(kContactSet, true);
  }
  if (state.checked(kHousing)) {
    out.drive.insert(kHousing, true);
    optional(kHousingWall);
    optional(kHousingClearance);
  }
  if (type == kPlanetary) {
    need(kSunTeeth, QObject::tr("Type the teeth of the sun."));
    need(kPlanetTeeth, QObject::tr("Type the teeth of the planets."));
    need(kPlanets, QObject::tr("Type the number of planets."));
    const QString fixed = state.choice(kFixed);
    if (!fixed.isEmpty() && fixed != kRing) {
      out.drive.insert(kFixed, fixed);
    }
    optional(kSunBore);
    optional(kPlanetBore);
  } else if (type == kTrain) {
    const QJsonArray teeth = teethList(state.text(kTeeth));
    if (teeth.size() < 2) {
      if (out.problem.isEmpty()) {
        out.problem = QObject::tr("Type the teeth of the gears in order, such as 20, 40, 30.");
        out.input = kTeeth;
      }
    } else {
      out.drive.insert(kTeeth, teeth);
    }
    if (state.checked(kCompound)) {
      out.drive.insert(kCompound, true);
    }
    optional(kBore);
  } else if (type == kRack) {
    need(kPinionTeeth, QObject::tr("Type the teeth of the pinion."));
    optional(kRackTeeth);
    optional(kBore);
  } else if (type == kBevel) {
    const double first = state.value(kFirstTeeth);
    const double second = state.value(kSecondTeeth);
    if (!std::isfinite(first) || !std::isfinite(second)) {
      if (out.problem.isEmpty()) {
        out.problem = QObject::tr("Type the teeth of both bevel gears.");
        out.input = std::isfinite(first) ? kSecondTeeth : kFirstTeeth;
      }
    } else {
      out.drive.insert(kTeeth, QJsonArray{first, second});
    }
    const double shaft = state.value(kShaftAngle);
    if (std::isfinite(shaft) && std::abs(shaft - 90.0 * kDegree) > 1e-9) {
      out.drive.insert(kShaftAngle, shaft);
    }
  } else if (type == kWorm) {
    need(kStarts, QObject::tr("Type the starts of the worm."));
    need(kWheelTeeth, QObject::tr("Type the teeth of the wheel."));
    optional(kLeadAngle);
    optional(kWormLength);
    optional(kBore);
    optional(kWormBore);
    if (state.checked(kLeftHanded)) {
      out.drive.insert(kLeftHanded, true);
    }
  } else if (type == kCrown) {
    need(kPinionTeeth, QObject::tr("Type the teeth of the pinion."));
    need(kCrownTeeth, QObject::tr("Type the teeth of the crown gear."));
    optional(kBore);
    optional(kCrownBore);
  }
  return out;
}

// The model's values of a drive (`gear_drive_values`): its ratios and
// sizes, or `error` with why it makes no drive.
QJsonObject valuesOf(const QJsonObject& drive, const CommandContext& model) {
  try {
    return model.queryObject({{QStringLiteral("query"), QStringLiteral("gear_drive_values")},
                              {QStringLiteral("drive"), drive}});
  } catch (const std::exception& error) {
    return {{QStringLiteral("error"), modelText(error)}};
  }
}

// A model's refusal as a panel message: a sentence.
QString sentence(QString text) {
  text = text.trimmed();
  if (!text.isEmpty()) {
    text[0] = text[0].toUpper();
    if (!text.endsWith(QLatin1Char('.'))) {
      text += QLatin1Char('.');
    }
  }
  return text;
}

QString ratioText(double ratio) { return cmd::number(std::round(ratio * 1000.0) / 1000.0); }

QString lengthOf(const QJsonObject& values, const char* key, const CommandContext& model) {
  return cmd::lengthText(std::round(values.value(QLatin1String(key)).toDouble() * 1e4) / 1e4, model);
}

QString angleOf(double radians) { return cmd::number(std::round(radians / kDegree * 100.0) / 100.0) + QChar(0x00B0); }

// The rows of a placement's frame as a transform: its x, y and normal as
// the drive's axes, its origin as the drive's.
QJsonArray transformOf(const cmd::PlaneFrame& frame) {
  const gp_Dir y = frame.normal.Crossed(frame.x);
  QJsonArray rows;
  for (int i = 1; i <= 3; ++i) {
    rows.append(QJsonArray{frame.x.Coord(i), y.Coord(i), frame.normal.Coord(i), frame.origin.Coord(i)});
  }
  return rows;
}

// The drive an item belongs to, as the model's `gear_drive` gives it:
// the drive's component itself, or a member's body, face or component;
// empty for anything else.
QJsonObject driveOfItem(const SelectionItem& item, const CommandContext& model) {
  QString component;
  if (item.kind == SelectKind::Component && item.occurrence.isEmpty()) {
    component = item.owner;
  } else if (!item.occurrence.isEmpty()) {
    component = build::componentAt(item.occurrence, model);
  }
  if (component.isEmpty()) {
    return QJsonObject();
  }
  try {
    return model.queryObject({{QStringLiteral("query"), QStringLiteral("gear_drive")},
                              {QStringLiteral("component"), component}});
  } catch (const std::exception&) {
    return QJsonObject(); // in no drive
  }
}

// Fills the inputs from a drive's definition (`gear_drive`'s answer).
void loadDrive(const QJsonObject& found, CommandState& state, const CommandContext& model) {
  const QJsonObject drive = found.value(QStringLiteral("drive")).toObject();
  const QString name = found.value(QStringLiteral("name")).toString();
  state.setObject(kEditing, {{QStringLiteral("component"), found.value(QStringLiteral("component"))},
                             {QStringLiteral("name"), name}});
  const QString type = drive.value(QStringLiteral("type")).toString();
  state.setChoice(kType, type);
  const auto length = [&state, &drive, &model](const QString& key) {
    const QJsonValue value = drive.value(key);
    if (value.isDouble()) {
      state.setText(key, cmd::lengthText(value.toDouble(), model));
    }
  };
  const auto count = [&state](const QString& key, const QJsonValue& value) {
    if (value.isDouble()) {
      state.setText(key, cmd::number(value.toDouble()));
    }
  };
  const auto angle = [&state](const QString& key, const QJsonValue& value) {
    if (value.isDouble()) {
      state.setText(key, cmd::degrees(value.toDouble()) + QChar(0x00B0));
    }
  };
  length(kModule);
  length(kFaceWidth);
  const QJsonValue pressure = drive.value(kPressure);
  state.setChoice(kPressure, pressure.isDouble() ? cmd::degrees(pressure.toDouble()) : QStringLiteral("20"));
  const QJsonValue helix = drive.value(kHelix);
  state.setChecked(kHelical, helix.isDouble() && helix.toDouble() > 0.0);
  angle(kHelix, helix);
  length(kBacklash);
  state.setChecked(kContactSet, drive.value(kContactSet).toBool());
  count(kSunTeeth, drive.value(kSunTeeth));
  count(kPlanetTeeth, drive.value(kPlanetTeeth));
  count(kPlanets, drive.value(kPlanets));
  state.setChoice(kFixed, drive.value(kFixed).toString(kRing));
  length(kSunBore);
  length(kPlanetBore);
  const QJsonArray teeth = drive.value(kTeeth).toArray();
  if (type == kBevel && teeth.size() == 2) {
    count(kFirstTeeth, teeth.at(0));
    count(kSecondTeeth, teeth.at(1));
  } else if (!teeth.isEmpty()) {
    QStringList listed;
    for (const QJsonValue& z : teeth) {
      listed << cmd::number(z.toDouble());
    }
    state.setText(kTeeth, listed.join(QStringLiteral(", ")));
  }
  state.setChecked(kCompound, drive.value(kCompound).toBool());
  length(kBore);
  count(kPinionTeeth, drive.value(kPinionTeeth));
  count(kRackTeeth, drive.value(kRackTeeth));
  angle(kShaftAngle, drive.value(kShaftAngle));
  count(kStarts, drive.value(kStarts));
  count(kWheelTeeth, drive.value(kWheelTeeth));
  angle(kLeadAngle, drive.value(kLeadAngle));
  length(kWormLength);
  length(kWormBore);
  state.setChecked(kLeftHanded, drive.value(kLeftHanded).toBool());
  count(kCrownTeeth, drive.value(kCrownTeeth));
  length(kCrownBore);
  state.setChecked(kHousing, drive.value(kHousing).toBool());
  length(kHousingWall);
  length(kHousingClearance);
  qInfo().noquote() << QStringLiteral("Gear Drive opened on %1 (%2)").arg(name, type);
}

// What the note shows of a drive's values.
QStringList noteLines(const QString& type, const QJsonObject& values, const CommandContext& model) {
  QStringList lines;
  const double ratio = values.value(QStringLiteral("ratio")).toDouble();
  if (type == kPlanetary) {
    const int ring = static_cast<int>(std::lround(values.value(QStringLiteral("ring_teeth")).toDouble()));
    lines << QObject::tr("Ring of %n teeth, center distance %1", nullptr, ring)
                 .arg(lengthOf(values, "centre_distance", model));
    const QString fixed = values.value(QStringLiteral("fixed")).toString();
    if (fixed == kSun) {
      lines << QObject::tr("Ratio %1 : 1, the ring driving the carrier; the sun fixed").arg(ratioText(ratio));
    } else if (fixed == kCarrier) {
      lines << QObject::tr("Ratio %1 : 1, the sun driving the ring the other way; the carrier fixed")
                   .arg(ratioText(std::abs(ratio)));
    } else {
      lines << QObject::tr("Ratio %1 : 1, the sun driving the carrier; the ring fixed").arg(ratioText(ratio));
    }
    const QJsonObject ratios = values.value(QStringLiteral("ratios")).toObject();
    lines << QObject::tr("With the ring fixed %1 : 1, the sun fixed %2 : 1, the carrier fixed %3 : 1")
                 .arg(ratioText(ratios.value(QStringLiteral("ring_fixed")).toDouble()),
                      ratioText(ratios.value(QStringLiteral("sun_fixed")).toDouble()),
                      ratioText(std::abs(ratios.value(QStringLiteral("carrier_fixed")).toDouble())));
  } else if (type == kTrain) {
    lines << (ratio < 0.0 ? QObject::tr("Ratio %1 : 1, the output turning the other way").arg(ratioText(-ratio))
                          : QObject::tr("Ratio %1 : 1, the output turning the same way").arg(ratioText(ratio)));
    QStringList distances;
    for (const QJsonValue& distance : values.value(QStringLiteral("centre_distances")).toArray()) {
      distances << cmd::lengthText(std::round(distance.toDouble() * 1e4) / 1e4, model);
    }
    lines << QObject::tr("Center distances %1").arg(distances.join(QStringLiteral(", ")));
  } else if (type == kRack) {
    lines << QObject::tr("Pitch diameter %1, rack travel %2 per turn")
                 .arg(lengthOf(values, "pitch_diameter", model), lengthOf(values, "travel_per_turn", model));
    const int teeth = static_cast<int>(std::lround(values.value(QStringLiteral("rack_teeth")).toDouble()));
    lines << QObject::tr("Rack of %n teeth, %1 long", nullptr, teeth).arg(lengthOf(values, "rack_length", model));
  } else if (type == kBevel) {
    const QJsonArray angles = values.value(QStringLiteral("pitch_angles")).toArray();
    lines << QObject::tr("Ratio %1 : 1, pitch angles %2 and %3")
                 .arg(ratioText(ratio), angleOf(angles.at(0).toDouble()), angleOf(angles.at(1).toDouble()));
    lines << QObject::tr("Cone distance %1").arg(lengthOf(values, "cone_distance", model));
  } else if (type == kWorm) {
    lines << QObject::tr("Ratio %1 : 1, the worm driving the wheel").arg(ratioText(ratio));
    lines << QObject::tr("Center distance %1, lead angle %2")
                 .arg(lengthOf(values, "centre_distance", model),
                      angleOf(values.value(QStringLiteral("lead_angle")).toDouble()));
  } else if (type == kCrown) {
    lines << QObject::tr("Ratio %1 : 1, the pinion driving the crown gear").arg(ratioText(ratio));
    lines << QObject::tr("Pinion axis %1 above the crown gear's back, face width at most %2")
                 .arg(lengthOf(values, "pinion_axis_height", model), lengthOf(values, "max_face_width", model));
  }
  return lines;
}

// The log's words for a drive made (UI tests): its ratio, or a rack's
// travel per turn.
QString madeText(const QJsonObject& values) {
  if (values.contains(QStringLiteral("ratio"))) {
    return QStringLiteral("ratio %1").arg(ratioText(values.value(QStringLiteral("ratio")).toDouble()));
  }
  return QStringLiteral("travel %1 mm per turn")
      .arg(ratioText(values.value(QStringLiteral("travel_per_turn")).toDouble()));
}

} // namespace

CommandDef buildGearDriveCommand(DocumentHost&, const CommandContext&) {
  CommandDef def;
  def.id = QStringLiteral("build.gear_drive");
  def.name = QObject::tr("Gear Drive");
  def.icon = QStringLiteral("gear");
  def.tooltip = QObject::tr("Places gears that turn together, on joints with motion links");
  def.keywords = {QStringLiteral("planetary"), QStringLiteral("epicyclic"), QStringLiteral("gear train"),
                  QStringLiteral("gearbox"),   QStringLiteral("reducer"),   QStringLiteral("rack"),
                  QStringLiteral("pinion"),    QStringLiteral("bevel"),     QStringLiteral("transmission"),
                  QStringLiteral("worm"),      QStringLiteral("housing"),   QStringLiteral("crown"),
                  QStringLiteral("face gear"), QStringLiteral("build")};
  // The drive's bodies previewed as new ones; OK makes it in one undo step.
  def.sketchCommand = true;
  def.previewAsNew = true;
  const cmd::PlacePanel place = placePanel();
  def.inputs = cmd::placeInputs(place);
  def.handlesSeenAt = [](const CommandState& state, const CommandContext& model) {
    return cmd::placeSeenAt(state, model);
  };
  const auto planetary = [](const CommandState& s) { return isType(s, kPlanetary); };
  const auto train = [](const CommandState& s) { return isType(s, kTrain); };
  const auto rack = [](const CommandState& s) { return isType(s, kRack); };
  const auto bevel = [](const CommandState& s) { return isType(s, kBevel); };
  const auto worm = [](const CommandState& s) { return isType(s, kWorm); };
  const auto crown = [](const CommandState& s) { return isType(s, kCrown); };
  const auto housed = [](const CommandState& s) { return s.checked(kHousing); };
  def.inputs += {
      choiceInput(kType, QObject::tr("Type"), kTypes, kPlanetary)
          .withChoiceIcons({{kPlanetary, QStringLiteral("gear-ring")},
                            {kTrain, QStringLiteral("gear-spur")},
                            {kRack, QStringLiteral("gear-rack")},
                            {kBevel, QStringLiteral("gear-bevel")},
                            {kWorm, QStringLiteral("gear-helical")},
                            {kCrown, QStringLiteral("gear-bevel")}})
          .withTooltip(
              QObject::tr("Planets round a sun, gears in a row, a rack, two bevel gears, a worm or a crown gear")),
      valueInput(kModule, QObject::tr("Module"), ValueKind::Length, QStringLiteral("2 mm"))
          .withStepMinimum(0.0, true)
          .withExactDefault()
          .withTooltip(QObject::tr("The tooth size of every gear: the pitch is pi times it")),
      valueInput(kFaceWidth, QObject::tr("Face Width"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The gears' width; a worm drive's wheel's, a crown gear's teeth along its radius")),
      // A planetary set.
      valueInput(kSunTeeth, QObject::tr("Sun Teeth"), ValueKind::Unitless, QStringLiteral("18"))
          .withTooltip(QObject::tr("The sun's teeth; the ring's follow from the sun's and the planets'"))
          .withVisible(planetary),
      valueInput(kPlanetTeeth, QObject::tr("Planet Teeth"), ValueKind::Unitless, QStringLiteral("30"))
          .withTooltip(QObject::tr("The teeth of each planet"))
          .withVisible(planetary),
      valueInput(kPlanets, QObject::tr("Planets"), ValueKind::Unitless, QStringLiteral("3"))
          .withTooltip(QObject::tr("How many planets, spaced evenly round the sun"))
          .withVisible(planetary),
      choiceInput(kFixed, QObject::tr("Fixed"), kFixedMembers, kRing)
          .withTooltip(QObject::tr("The member held still; the other two turn"))
          .withVisible(planetary),
      // A gear train.
      textInput(kTeeth, QObject::tr("Teeth"), QStringLiteral("20, 40"))
          .withTooltip(QObject::tr("The teeth of the gears in order, such as 20, 40, 30"))
          .withVisible(train),
      checkInput(kCompound, QObject::tr("Compound Stages"), false)
          .withTooltip(QObject::tr("The teeth in pairs: the driven gear of a stage and the driving gear of the "
                                   "next share a shaft"))
          .withVisible(train),
      // A rack and pinion.
      valueInput(kPinionTeeth, QObject::tr("Pinion Teeth"), ValueKind::Unitless, QStringLiteral("20"))
          .withTooltip(QObject::tr("The pinion's teeth; a crown drive's pinion has fewer than its crown gear"))
          .withVisible([](const CommandState& s) { return isType(s, kRack) || isType(s, kCrown); }),
      valueInput(kRackTeeth, QObject::tr("Rack Teeth"), ValueKind::Unitless, QString())
          .withTooltip(QObject::tr("Empty: as many as the pinion has"))
          .withAuto(asManyAsThePinion)
          .withVisible(rack),
      // A bevel pair.
      valueInput(kFirstTeeth, QObject::tr("First Teeth"), ValueKind::Unitless, QStringLiteral("20"))
          .withTooltip(QObject::tr("The teeth of the first bevel gear, the one on the placement's axis"))
          .withVisible(bevel),
      valueInput(kSecondTeeth, QObject::tr("Second Teeth"), ValueKind::Unitless, QStringLiteral("30"))
          .withTooltip(QObject::tr("The teeth of the second bevel gear, which the first meshes with"))
          .withVisible(bevel),
      valueInput(kShaftAngle, QObject::tr("Shaft Angle"), ValueKind::Angle, QStringLiteral("90") + QChar(0x00B0))
          .withTooltip(QObject::tr("The angle between the two bevel gears' axes"))
          .withVisible(bevel),
      // A worm drive (mitcad#2827): the face width is the wheel's.
      valueInput(kStarts, QObject::tr("Starts"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The worm's threads, 1 to 8"))
          .withVisible(worm),
      valueInput(kWheelTeeth, QObject::tr("Wheel Teeth"), ValueKind::Unitless, QStringLiteral("30"))
          .withTooltip(QObject::tr("The wheel's teeth; the ratio is these over the worm's starts"))
          .withVisible(worm),
      valueInput(kLeadAngle, QObject::tr("Lead Angle"), ValueKind::Angle, QString())
          .withTooltip(QObject::tr("Empty: for a worm 10 modules across"))
          .withAuto(diameterFactorTen)
          .withVisible(worm),
      valueInput(kWormLength, QObject::tr("Worm Length"), ValueKind::Length, QString())
          .withTooltip(QObject::tr("Empty: long enough for the wheel's teeth"))
          .withAuto(enoughToEngage)
          .withVisible(worm),
      // A crown drive (mitcad#2932): the face width is the crown gear's
      // teeth's length along its radius.
      valueInput(kCrownTeeth, QObject::tr("Crown Teeth"), ValueKind::Unitless, QStringLiteral("40"))
          .withTooltip(QObject::tr("More than the pinion has"))
          .withVisible(crown),
      // The teeth's profile.
      choiceInput(kPressure, QObject::tr("Pressure Angle"), kPressureAngles, QStringLiteral("20"))
          .withTooltip(QObject::tr("The angle of the tooth flanks, the same for every gear of the drive"))
          .withHeading(QObject::tr("Profile")),
      checkInput(kHelical, QObject::tr("Helical Teeth"), false)
          .withTooltip(QObject::tr("The hands are set so that every mesh works"))
          .withVisible([](const CommandState& s) {
            return !isType(s, kBevel) && !isType(s, kWorm) && !isType(s, kCrown);
          }),
      valueInput(kHelix, QObject::tr("Helix Angle"), ValueKind::Angle, QStringLiteral("20") + QChar(0x00B0))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The angle of the helical teeth to the axis"))
          .withVisible([](const CommandState& s) {
            return !isType(s, kBevel) && !isType(s, kWorm) && !isType(s, kCrown) && s.checked(kHelical);
          }),
      checkInput(kLeftHanded, QObject::tr("Left-handed"), false)
          .withTooltip(QObject::tr("The worm and the wheel left-handed"))
          .withVisible(worm),
      valueInput(kBacklash, QObject::tr("Backlash"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The play in each mesh: every tooth is thinner by half of it")),
      // Bores: empty for none.
      valueInput(kSunBore, QObject::tr("Sun Bore"), ValueKind::Length, QString())
          .withTooltip(QObject::tr("Empty: no bore"))
          .withAuto(noBore)
          .withHeading(QObject::tr("Bores"))
          .withVisible(planetary),
      valueInput(kPlanetBore, QObject::tr("Planet Bore"), ValueKind::Length, QString())
          .withTooltip(QObject::tr("Empty: no bore; a bore puts pins of its diameter on the carrier"))
          .withAuto(noBore)
          .withVisible(planetary),
      valueInput(kBore, QObject::tr("Bore"), ValueKind::Length, QString())
          .withTooltip(QObject::tr("Empty: no bore"))
          .withAuto(noBore)
          .withHeading(QObject::tr("Bores"))
          .withVisible([](const CommandState& s) {
            return isType(s, kTrain) || isType(s, kRack) || isType(s, kWorm) || isType(s, kCrown);
          }),
      valueInput(kWormBore, QObject::tr("Worm Bore"), ValueKind::Length, QString())
          .withTooltip(QObject::tr("Empty: no bore"))
          .withAuto(noBore)
          .withVisible(worm),
      valueInput(kCrownBore, QObject::tr("Crown Bore"), ValueKind::Length, QString())
          .withTooltip(QObject::tr("Empty: no bore"))
          .withAuto(noBore)
          .withVisible(crown),
      checkInput(kContactSet, QObject::tr("Contact Set"), false)
          .withTooltip(QObject::tr("Motions stop where the teeth would pass through each other")),
      // The housing (mitcad#2827).
      checkInput(kHousing, QObject::tr("Housing"), false)
          .withTooltip(QObject::tr("A closed casing round the gears, a bore at each shaft"))
          .withHeading(QObject::tr("Housing")),
      valueInput(kHousingWall, QObject::tr("Wall Thickness"), ValueKind::Length, QString())
          .withTooltip(QObject::tr("The casing's wall; empty: twice the module, at least 3 mm"))
          .withAuto(twiceTheModule)
          .withVisible(housed),
      valueInput(kHousingClearance, QObject::tr("Clearance"), ValueKind::Length, QString())
          .withTooltip(QObject::tr("Between the casing's inside and the gears"))
          .withAuto(theModule)
          .withVisible(housed),
  };

  // A member of a drive selected before the command: the panel opens on
  // that drive.
  def.preselected = [](const Selection& before, CommandState& state, const CommandContext& model) {
    for (const SelectionItem& item : before) {
      const QJsonObject found = driveOfItem(item, model);
      if (!found.isEmpty()) {
        loadDrive(found, state, model);
        return;
      }
    }
  };
  def.init = [place](CommandState& state, const CommandContext& model) {
    if (editing(state)) {
      // The drive stays where it is: the pick that chose it places nothing.
      cmd::clearPlace(state);
      return;
    }
    // Placed by a pick; one selected before the command places it.
    cmd::initPlace(state, model, place);
  };

  def.build = [place](const CommandState& state, const CommandContext& model) {
    const DriveFields fields = driveOf(state);
    if (!fields.problem.isEmpty()) {
      return Built::failure(fields.problem, fields.input);
    }
    // A set that cannot be made, in the model's words, before a preview.
    const QJsonObject values = valuesOf(fields.drive, model);
    const QString refused = values.value(QStringLiteral("error")).toString();
    if (!refused.isEmpty()) {
      return Built::failure(sentence(modelMessage(refused)), kType);
    }
    if (editing(state)) {
      return Built::of({{QStringLiteral("cmd"), QStringLiteral("edit_gear_drive")},
                        {QStringLiteral("component"), editedComponent(state)},
                        {QStringLiteral("drive"), fields.drive}});
    }
    const std::optional<cmd::PlaneFrame> frame = cmd::placeFrame(state, model, place);
    if (!frame) {
      return Built::asking(QObject::tr("Pick where the drive goes: a plane, a face or a shaft."),
                           QStringLiteral("at"));
    }
    return Built::of({{QStringLiteral("cmd"), QStringLiteral("add_gear_drive")},
                      {QStringLiteral("drive"), fields.drive},
                      {QStringLiteral("transform"), transformOf(*frame)}});
  };

  // The drive's ratios and sizes under the inputs.
  def.note = [](const CommandState& state, const CommandContext& model) -> QString {
    const DriveFields fields = driveOf(state);
    if (!fields.problem.isEmpty()) {
      return QString();
    }
    const QJsonObject values = valuesOf(fields.drive, model);
    if (values.contains(QStringLiteral("error"))) {
      return QString();
    }
    QStringList lines = noteLines(state.choice(kType), values, model);
    if (editing(state)) {
      lines.prepend(QObject::tr("%1: OK changes it in place")
                        .arg(state.object(kEditing).value(QStringLiteral("name")).toString()));
    }
    return lines.join(QLatin1Char('\n'));
  };

  def.describe = [](const CommandState& state, const CommandContext& model) {
    const QJsonObject values = valuesOf(driveOf(state).drive, model);
    if (editing(state)) {
      return QStringLiteral("Edited gear drive %1 (%2), %3")
          .arg(state.object(kEditing).value(QStringLiteral("name")).toString(), state.choice(kType),
               madeText(values));
    }
    return QStringLiteral("Added gear drive (%1), %2").arg(state.choice(kType), madeText(values));
  };
  return def;
}

} // namespace mitcad
