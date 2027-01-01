// SPDX-License-Identifier: MIT
// The rows of a blade (BladeInputs.hpp), taken out of PropellerCommand.cpp
// (mitcad#7254) for the Fan's panel (mitcad#8138).
#include "BladeInputs.hpp"

#include <algorithm>
#include <cmath>
#include <limits>

#include <QJsonArray>
#include <QRegularExpression>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../framework/ModelShapes.hpp"
#include "AirfoilInputs.hpp"
#include "CommandSupport.hpp"

// The panel shows a choice's labels translated in the context Choice.
[[maybe_unused]] static const char* const kBladeChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Constant Pitch"),
    QT_TRANSLATE_NOOP("Choice", "Blade Angles"),
    QT_TRANSLATE_NOOP("Choice", "Circle"),
    QT_TRANSLATE_NOOP("Choice", "Ellipse"),
    QT_TRANSLATE_NOOP("Choice", "Airfoil"),
    QT_TRANSLATE_NOOP("Choice", "Curved Plate"),
    QT_TRANSLATE_NOOP("Choice", "Distance"),
    QT_TRANSLATE_NOOP("Choice", "Share of Radius"),
    QT_TRANSLATE_NOOP("Choice", "Same as Propeller"),
    QT_TRANSLATE_NOOP("Choice", "Same as Blade"),
    QT_TRANSLATE_NOOP("Choice", "Own Profile"),
    QT_TRANSLATE_NOOP("Choice", "Flat"),
    QT_TRANSLATE_NOOP("Choice", "Cylindrical"),
    QT_TRANSLATE_NOOP("Choice", "Rounded"),
    QT_TRANSLATE_NOOP("Choice", "Elliptical"),
    QT_TRANSLATE_NOOP("Choice", "Raked"),
    QT_TRANSLATE_NOOP("Choice", "Pointed"),
    QT_TRANSLATE_NOOP("Choice", "Middle"),
    QT_TRANSLATE_NOOP("Choice", "Quarter Chord"),
    QT_TRANSLATE_NOOP("Choice", "Custom Position"),
};

namespace mitcad::cmd {
namespace {

const QString kDiameter = QStringLiteral("diameter");
const QString kPitch = QStringLiteral("pitch");
const QString kTwistAxis = QStringLiteral("twist_axis_ratio");
const QString kStations = QStringLiteral("stations");
const QString kTip = QStringLiteral("tip");
const QString kProfile = QStringLiteral("profile");
const QString kSection = QStringLiteral("section");
const QString kType = QStringLiteral("type");
const QString kTwist = QStringLiteral("twist");
const QString kTipLength = QStringLiteral("tip_length");
const QString kRakeAngle = QStringLiteral("rake_angle");
const QString kEndChord = QStringLiteral("end_chord_ratio");
const QString kTipReference = QStringLiteral("tip_reference");
const QString kReferenceRatio = QStringLiteral("chord_reference_ratio");
const QString kSelected = QStringLiteral("selected");
const QString kStationNote = QStringLiteral("station_note");
const QString kLeast = QStringLiteral("least");
const QString kLeastThickness = QStringLiteral("least_thickness");

// A station's row.
const QString kPlaced = QStringLiteral("placed");
const QString kRadius = QStringLiteral("radius");
const QString kRadiusRatio = QStringLiteral("radius_ratio");
const QString kChord = QStringLiteral("chord");
const QString kThickness = QStringLiteral("thickness");
const QString kBladeAngle = QStringLiteral("blade_angle");
const QString kCamber = QStringLiteral("camber_ratio");
const QString kCamberPlace = QStringLiteral("camber_position_ratio");
const QString kSweep = QStringLiteral("sweep");
const QString kLean = QStringLiteral("lean");
const QString kProfileOf = QStringLiteral("profile_of");
const QString kName = QStringLiteral("name");
// Kept in the row's state: the station's id, and its own profile as the
// definition takes it while another station is the selected one.
const QString kId = QStringLiteral("id");
const QString kOwnProfile = QStringLiteral("own_profile");

// Kept in the panel's state: the station whose profile the "own_" rows
// hold; the highest number a station's id has had; the blade as the shown
// preview has it; and whether the blade angles have been given.
const QString kOwnPrefix = QStringLiteral("own_");
const QString kOwnRow = QStringLiteral("own_station");
const QString kLastId = QStringLiteral("last_station");
const QString kBlade = QStringLiteral("blade");
const QString kAnglesGiven = QStringLiteral("angles_given");

const QString kConstantPitch = QStringLiteral("constant_pitch");
const QString kAngles = QStringLiteral("angles");
const QString kCircle = QStringLiteral("circle");
const QString kEllipse = QStringLiteral("ellipse");
const QString kAirfoil = QStringLiteral("airfoil");
const QString kPlate = QStringLiteral("plate");
const QString kDistance = QStringLiteral("distance");
const QString kShare = QStringLiteral("share");
const QString kAsPropeller = QStringLiteral("as_propeller");
const QString kOwn = QStringLiteral("own");
const QString kFlat = QStringLiteral("flat");
const QString kCylindrical = QStringLiteral("cylindrical");
const QString kRaked = QStringLiteral("raked");
const QString kMiddle = QStringLiteral("middle");
const QString kQuarter = QStringLiteral("quarter");
const QString kCustom = QStringLiteral("custom");

const QString kQuarterText = QStringLiteral("25 %");
const QString kMiddleText = QStringLiteral("50 %");
const QString kNothing = QStringLiteral("0 mm");

const Choices kTips = {{kFlat, QStringLiteral("Flat")},
                       {kCylindrical, QStringLiteral("Cylindrical")},
                       {QStringLiteral("rounded"), QStringLiteral("Rounded")},
                       {QStringLiteral("elliptical"), QStringLiteral("Elliptical")},
                       {kRaked, QStringLiteral("Raked")},
                       {QStringLiteral("pointed"), QStringLiteral("Pointed")}};

constexpr double kNoValue = std::numeric_limits<double>::quiet_NaN();

// ---- The stations' rows ----

QString rowKey(int row, const QString& id) { return CommandState::rowKey(kStations, row, id); }

// A field's text set by the panel, evaluated again by it.
void setValueText(CommandState& state, const QString& key, const QString& text) {
  state.setText(key, text);
  state.setExpression(key, text);
  state.setValue(key, kNoValue);
}

// The row of the station `id`; -1 when none is.
int rowOf(const CommandState& state, const QString& id) {
  for (int i = 0; i < state.rows(kStations); ++i) {
    if (state.text(rowKey(i, kId)) == id) {
      return i;
    }
  }
  return -1;
}

int selectedRow(const CommandState& state) { return rowOf(state, state.choice(kSelected)); }

// "Station 3", or the name it has.
QString stationLabel(const CommandState& state, int row) {
  const QString name = state.text(rowKey(row, kName)).trimmed();
  return name.isEmpty() ? QObject::tr("Station %1").arg(row + 1) : name;
}

bool ownProfile(const CommandState& state, int row) {
  return row >= 0 && state.choice(rowKey(row, kSection)) == kAirfoil && state.choice(rowKey(row, kProfileOf)) == kOwn;
}

// Whether the "own_" rows show: they hold the selected station's profile.
bool showsOwnProfile(const CommandState& state) {
  const int row = selectedRow(state);
  return ownProfile(state, row) && state.text(kOwnRow) == state.text(rowKey(row, kId));
}

bool byAngles(const CommandState& state) { return state.choice(kTwist) == kAngles; }

// Whether the row is the selected station's, of a row's state.
bool isSelected(const CommandState& row) { return row.text(kId) == row.whole().choice(kSelected); }

// A station's distance from the axis, mm, by the row's values.
double rowRadius(const CommandState& state, int row) {
  return state.choice(rowKey(row, kPlaced)) == kShare
             ? 0.5 * state.value(kDiameter) * state.value(rowKey(row, kRadiusRatio))
             : state.value(rowKey(row, kRadius));
}

QString shareText(double share) { return QStringLiteral("%1 %").arg(number(std::round(share * 1e5) / 1e3)); }

QString angleText(double degrees) { return QStringLiteral("%1 deg").arg(number(std::round(degrees * 1e3) / 1e3)); }

// A length the panel works out, to a hundredth of a millimeter.
QString sizeText(double millimetres, const CommandContext& context) {
  return lengthText(std::round(millimetres * 100.0) / 100.0, context);
}

// The number of an id "s12"; 0 of one that has none.
int idNumber(const QString& id) {
  static const QRegularExpression numbered(QStringLiteral("^s(\\d{1,8})$"));
  const QRegularExpressionMatch match = numbered.match(id);
  return match.hasMatch() ? match.captured(1).toInt() : 0;
}

// An id no station of the propeller has had, so that a new station never
// takes the parameters of one that was removed.
QString newId(CommandState& state) {
  int last = state.text(kLastId).toInt();
  for (int i = 0; i < state.rows(kStations); ++i) {
    last = std::max(last, idNumber(state.text(rowKey(i, kId))));
  }
  state.setText(kLastId, QString::number(last + 1));
  return QStringLiteral("s%1").arg(last + 1);
}

// ---- A station's own profile in the shared rows ----

// A profile into the rows under "own_". Its values are expressions already,
// or names that are other features' parameters.
void showProfile(CommandState& state, const QJsonObject& profile, const CommandContext& context) {
  for (auto it = profile.begin(); it != profile.end(); ++it) {
    if (it.value().isString()) {
      state.setExpression(kOwnPrefix + it.key(), it.value().toString());
      state.setValue(kOwnPrefix + it.key(), kNoValue);
    }
  }
  loadAirfoilProfile(state, kOwnPrefix, {{kProfile, profile}}, QStringLiteral("-"), context);
}

// The "own_" rows follow the selected station: the profile they have goes
// to its station's row, the selected one's comes into them. A station that
// starts with a profile of its own starts with the propeller's.
void followSelection(CommandState& state, const CommandContext& context) {
  const int chosen = selectedRow(state);
  const QString wanted = ownProfile(state, chosen) ? state.text(rowKey(chosen, kId)) : QString();
  if (wanted == state.text(kOwnRow)) {
    return;
  }
  if (const int held = rowOf(state, state.text(kOwnRow)); held >= 0) {
    Built unused;
    QJsonObject rows;
    if (addAirfoilProfile(rows, state, kOwnPrefix, unused)) {
      state.setObject(rowKey(held, kOwnProfile), rows.value(kProfile).toObject());
    }
  }
  if (!wanted.isEmpty()) {
    QJsonObject profile = state.object(rowKey(chosen, kOwnProfile));
    if (profile.isEmpty()) {
      Built unused;
      QJsonObject rows;
      if (addAirfoilProfile(rows, state, QString(), unused)) {
        profile = rows.value(kProfile).toObject();
      }
    }
    showProfile(state, profile, context);
  }
  state.setText(kOwnRow, wanted);
}

// ---- What the preview found ----

QJsonObject stationReport(const CommandState& state, int row) {
  if (row < 0) {
    return {};
  }
  const QString id = state.text(rowKey(row, kId));
  for (const QJsonValue& station : state.object(kBlade).value(kStations).toArray()) {
    if (station.toObject().value(kId).toString() == id) {
      return station.toObject();
    }
  }
  return {};
}

double field(const QJsonObject& report, const char* key) {
  return report.value(QLatin1String(key)).toDouble(kNoValue);
}

// ---- The rows' reactions ----

// Constant Pitch to Blade Angles: the angles the blade has, once, so that
// the change by itself changes nothing.
void twistChanged(CommandState& state, const CommandContext&) {
  if (!byAngles(state) || state.checked(kAnglesGiven)) {
    return;
  }
  for (int i = 0; i < state.rows(kStations); ++i) {
    const double angle = field(stationReport(state, i), "blade_angle_deg");
    if (std::isfinite(angle)) {
      setValueText(state, rowKey(i, kBladeAngle), angleText(angle));
      state.setChecked(kAnglesGiven, true);
    }
  }
}

// Distance to Share of Radius and back: the station stays where it is. The
// field that shows now follows the one that showed, when it has a value.
void placedChanged(CommandState& state, const CommandContext& context) {
  const int row = selectedRow(state);
  const double outer = 0.5 * state.value(kDiameter);
  if (row < 0 || !(outer > 0.0)) {
    return;
  }
  const bool share = state.choice(rowKey(row, kPlaced)) == kShare;
  const double distance =
      share ? state.value(rowKey(row, kRadius)) : outer * state.value(rowKey(row, kRadiusRatio));
  if (!std::isfinite(distance)) {
    return;
  }
  if (share) {
    setValueText(state, rowKey(row, kRadiusRatio), shareText(distance / outer));
  } else {
    setValueText(state, rowKey(row, kRadius), sizeText(distance, context));
  }
}

enum StationButton { InsertAfter = 0, Duplicate = 1 };

// The value of a field that may name its parameter ("Middle = 34 mm"): a name
// belongs to one parameter, so a copy takes the value alone.
QString withoutName(const QString& expression) {
  static const QRegularExpression named(QStringLiteral(R"(^\w+\s*=(?!=)\s*(.*)$)"),
                                        QRegularExpression::UseUnicodePropertiesOption);
  const QRegularExpressionMatch match = named.match(expression.trimmed());
  return match.hasMatch() ? match.captured(1).trimmed() : expression;
}

// The same for the values of a station's own profile. The names in a
// coordinate file's profile are no parameters.
QJsonObject withoutNames(QJsonObject profile) {
  if (profile.value(kType).toString() != QLatin1String("file")) {
    for (auto it = profile.begin(); it != profile.end(); ++it) {
      if (it.value().isString()) {
        it.value() = withoutName(it.value().toString());
      }
    }
  }
  return profile;
}

// A station halfway between the selected one and the next, or the tip:
// inserted with the size and angle the blade has there, duplicated with the
// selected one's. It becomes the selected one.
void addStation(int button, CommandState& state, const CommandContext& context) {
  const int from = selectedRow(state);
  if (from < 0) {
    return;
  }
  const double here = rowRadius(state, from);
  const double next = from + 1 < state.rows(kStations) ? rowRadius(state, from + 1)
                                                       : field(state.object(kBlade), "tip_start_radius");
  const double outer = 0.5 * state.value(kDiameter);
  const double beyond = std::isfinite(next) ? next : outer;
  const double at = 0.5 * (here + beyond);
  if (!std::isfinite(at) || !(outer > 0.0)) {
    return;
  }
  QJsonObject section;
  if (button == InsertAfter) {
    try {
      section = context
                    .queryObject({{QStringLiteral("query"), QStringLiteral("propeller_blade")},
                                  {QStringLiteral("preview"), true},
                                  {QStringLiteral("radii"), QJsonArray{at}}})
                    .value(QStringLiteral("sections"))
                    .toArray()
                    .first()
                    .toObject();
    } catch (const std::exception&) {
      section = {}; // no blade is shown: the selected station's own values
    }
  }
  // The profile in the "own_" rows is copied with its row's.
  if (state.text(kOwnRow) == state.text(rowKey(from, kId))) {
    Built unused;
    QJsonObject rows;
    if (addAirfoilProfile(rows, state, kOwnPrefix, unused)) {
      state.setObject(rowKey(from, kOwnProfile), rows.value(kProfile).toObject());
    }
  }
  const QString id = newId(state);
  const int last = state.rows(kStations);
  state.setRows(kStations, last + 1);
  state.setText(rowKey(last, kId), id);
  state.setText(rowKey(last, kName), QString());
  state.setObject(rowKey(last, kOwnProfile), withoutNames(state.object(rowKey(from, kOwnProfile))));
  for (const QString& choice : {kSection, kPlaced, kProfileOf}) {
    state.setChoice(rowKey(last, choice), state.choice(rowKey(from, choice)));
  }
  for (const QString& value : {kChord, kThickness, kBladeAngle, kCamber, kCamberPlace, kSweep, kLean}) {
    setValueText(state, rowKey(last, value), withoutName(state.expression(rowKey(from, value))));
  }
  setValueText(state, rowKey(last, kRadius), sizeText(at, context));
  setValueText(state, rowKey(last, kRadiusRatio), shareText(at / outer));
  if (!section.isEmpty()) {
    setValueText(state, rowKey(last, kChord), sizeText(field(section, "chord"), context));
    // A plate stays as thick as it is; the others have what the blade has.
    if (state.choice(rowKey(last, kSection)) != kPlate) {
      setValueText(state, rowKey(last, kThickness), sizeText(field(section, "thickness"), context));
    }
    // A blade that is not swept or leaned has neither in its report.
    setValueText(state, rowKey(last, kSweep), sizeText(section.value(kSweep).toDouble(), context));
    setValueText(state, rowKey(last, kLean), sizeText(section.value(kLean).toDouble(), context));
    setValueText(state, rowKey(last, kBladeAngle), angleText(field(section, "blade_angle_deg")));
  }
  state.moveRow(kStations, last, from + 1);
  state.setChoice(kSelected, id);
  followSelection(state, context);
}

// "75 mm from the axis, 50 % of the radius. Chord 34 mm, thickness 4.1 mm,
// blade angle 17.66°." of the selected station, and its buttons.
InputNote stationNote(const CommandState& state, const CommandContext& context) {
  InputNote note;
  if (selectedRow(state) < 0) {
    return note;
  }
  const QJsonObject station = stationReport(state, selectedRow(state));
  if (!station.isEmpty()) {
    const auto rounded = [](double value) { return number(std::round(value * 10.0) / 10.0); };
    const auto length = [&](const char* key) {
      return shortLength(field(station, key), context).replace(QLatin1Char(' '), QChar(0x00a0));
    };
    note.text = QObject::tr("%1 from the axis, %2\u00a0% of the radius.")
                    .arg(length("radius"), rounded(100.0 * field(station, "radius_ratio"))) +
                QLatin1Char('\n') +
                QObject::tr("Chord %1, thickness %2, blade angle %3\u00b0.")
                    .arg(length("chord"), length("thickness"), rounded(field(station, "blade_angle_deg")));
  }
  note.actions = QStringList{QObject::tr("Insert After"), QObject::tr("Duplicate")};
  return note;
}

QVector<QPair<QString, QString>> stationChoices(const CommandState& state) {
  QVector<QPair<QString, QString>> all;
  for (int i = 0; i < state.rows(kStations); ++i) {
    all.append(qMakePair(state.text(rowKey(i, kId)), stationLabel(state, i)));
  }
  return all;
}

// ---- The preview in the view ----

// Points of a report where the view shows the component they are in.
std::vector<gp_Pnt> seenPoints(std::vector<gp_Pnt> points, const std::optional<gp_Trsf>& seen) {
  if (seen) {
    for (gp_Pnt& point : points) {
      point.Transform(*seen);
    }
  }
  return points;
}

// A circle about the shaft's axis, `along` mm the way it pulls.
std::vector<gp_Pnt> circleAbout(const QJsonObject& blade, double diameter, double along) {
  constexpr int kPoints = 96;
  constexpr double kTurn = 6.283185307179586;
  const gp_Pnt center = pointOf(blade.value(QStringLiteral("center")));
  const gp_Vec axis = vectorOf(blade.value(QStringLiteral("axis")));
  const gp_Vec x = vectorOf(blade.value(QStringLiteral("blade_direction")));
  const gp_Vec y = axis.Crossed(x);
  std::vector<gp_Pnt> points;
  points.reserve(kPoints);
  for (int i = 0; i < kPoints; ++i) {
    const double turn = kTurn * i / kPoints;
    points.push_back(center.Translated(axis * along + x * (0.5 * diameter * std::cos(turn)) +
                                       y * (0.5 * diameter * std::sin(turn))));
  }
  return points;
}

// Whether a length is a plain 0: a station without sweep or lean leaves them
// out of the definition, and so out of the parameters.
bool isNothing(const QString& expression) {
  static const QRegularExpression zero(QStringLiteral(R"(^\s*[+-]?0*([.,]0*)?\s*(mm|cm|m|in|ft|\"|')?\s*$)"));
  return zero.match(expression).hasMatch();
}

// One station's row into the definition.
bool addStationRow(QJsonArray& stations, const CommandState& state, int index, Built& result) {
  const CommandState row = state.row(kStations, index);
  QJsonObject station{{kId, row.text(kId)}};
  const QString name = row.text(kName).trimmed();
  if (!name.isEmpty()) {
    station.insert(kName, name);
  }
  const QString& radius = row.choice(kPlaced) == kShare ? kRadiusRatio : kRadius;
  station.insert(radius, row.expression(radius));
  const QString type = row.choice(kSection);
  QJsonObject section{{kType, type}};
  section.insert(type == kCircle ? kDiameter : kChord, row.expression(kChord));
  if (type == kEllipse || type == kPlate) {
    section.insert(kThickness, row.expression(kThickness));
  }
  if (type == kPlate) {
    section.insert(kCamber, row.expression(kCamber));
    section.insert(kCamberPlace, row.expression(kCamberPlace));
  }
  if (ownProfile(state, index)) {
    QJsonObject profile = row.object(kOwnProfile);
    if (state.text(kOwnRow) == row.text(kId)) {
      QJsonObject rows;
      if (!addAirfoilProfile(rows, state, kOwnPrefix, result)) {
        return false;
      }
      profile = rows.value(kProfile).toObject();
    }
    if (profile.isEmpty()) {
      result = Built::failure(QObject::tr("Choose the profile of %1.").arg(stationLabel(state, index)),
                              rowKey(index, kProfileOf));
      return false;
    }
    section.insert(kProfile, profile);
  }
  station.insert(kSection, section);
  if (byAngles(state) && type != kCircle) {
    station.insert(kBladeAngle, row.expression(kBladeAngle));
  }
  for (const QString& key : {kSweep, kLean}) {
    if (!isNothing(row.expression(key))) {
      station.insert(key, row.expression(key));
    }
  }
  stations.append(station);
  return true;
}

QJsonObject tipOf(const CommandState& state) {
  const QString type = state.choice(kTip);
  QJsonObject tip{{kType, type}};
  if (type == kFlat || type == kCylindrical) {
    return tip;
  }
  tip.insert(QStringLiteral("length"), state.expression(kTipLength));
  if (type == kRaked) {
    tip.insert(kRakeAngle, state.expression(kRakeAngle));
    tip.insert(kEndChord, state.expression(kEndChord));
  }
  const QString reference = state.choice(kTipReference);
  tip.insert(kReferenceRatio, reference == kQuarter  ? kQuarterText
                              : reference == kCustom ? state.expression(kReferenceRatio)
                                                     : kMiddleText);
  return tip;
}

// ---- Opening a propeller ----

// A stored profile's values as expressions: the feature's own parameters by
// what they are given by, others by name.
QJsonObject withExpressions(const QJsonObject& profile, const QString& uid, const CommandContext& model) {
  QJsonObject given = profile;
  for (auto it = profile.begin(); it != profile.end(); ++it) {
    if (it.value().isString() && it.key() != kType && it.key() != kName) {
      given.insert(it.key(), model.valueText(it.value(), uid));
    }
  }
  return given;
}

void loadStation(CommandState& state, int row, const QJsonObject& station, const QJsonObject& feature,
                 const CommandContext& model) {
  const QString uid = feature.value(QStringLiteral("uid")).toString();
  const QJsonObject section = station.value(kSection).toObject();
  const QString type = section.value(kType).toString();
  state.setText(rowKey(row, kId), station.value(kId).toString());
  state.setText(rowKey(row, kName), station.value(kName).toString());
  state.setChoice(rowKey(row, kSection), type);
  const bool share = station.contains(kRadiusRatio);
  state.setChoice(rowKey(row, kPlaced), share ? kShare : kDistance);
  if (share) {
    loadRatio(state, rowKey(row, kRadiusRatio), station.value(kRadiusRatio), uid, model);
  } else {
    loadValue(state, rowKey(row, kRadius), station.value(kRadius), feature, model);
  }
  loadValue(state, rowKey(row, kChord), section.value(type == kCircle ? kDiameter : kChord), feature, model);
  loadValue(state, rowKey(row, kThickness), section.value(kThickness), feature, model);
  loadValue(state, rowKey(row, kBladeAngle), station.value(kBladeAngle), feature, model);
  for (const QString& key : {kCamber, kCamberPlace}) {
    if (section.contains(key)) {
      loadRatio(state, rowKey(row, key), section.value(key), uid, model);
    } else if (type == kPlate) {
      // What the model takes a plate without them for: flat, bent in the
      // middle. The rows' defaults are a new plate's.
      setValueText(state, rowKey(row, key), key == kCamber ? QStringLiteral("0 %") : kMiddleText);
    }
  }
  for (const QString& key : {kSweep, kLean}) {
    if (station.contains(key)) {
      loadValue(state, rowKey(row, key), station.value(key), feature, model);
    } else {
      setValueText(state, rowKey(row, key), kNothing);
    }
  }
  const QJsonObject profile = section.value(kProfile).toObject();
  state.setChoice(rowKey(row, kProfileOf), profile.isEmpty() ? kAsPropeller : kOwn);
  // The names of a coordinate file's section are no parameters.
  state.setObject(rowKey(row, kOwnProfile), profile.value(kType).toString() == QLatin1String("file")
                                                ? profile
                                                : withExpressions(profile, uid, model));
}

void loadTip(CommandState& state, const QJsonObject& tip, const QJsonObject& feature, const CommandContext& model) {
  const QString uid = feature.value(QStringLiteral("uid")).toString();
  state.setChoice(kTip, tip.value(kType).toString(kFlat));
  loadValue(state, kTipLength, tip.value(QStringLiteral("length")), feature, model);
  loadValue(state, kRakeAngle, tip.value(kRakeAngle), feature, model);
  if (tip.contains(kEndChord)) {
    loadRatio(state, kEndChord, tip.value(kEndChord), uid, model);
  }
  state.setChoice(kTipReference, kMiddle);
  if (tip.contains(kReferenceRatio)) {
    loadRatio(state, kReferenceRatio, tip.value(kReferenceRatio), uid, model);
    const QString text = state.text(kReferenceRatio);
    state.setChoice(kTipReference, text == kMiddleText ? kMiddle : text == kQuarterText ? kQuarter : kCustom);
  }
}

// ---- The panel's rows ----

std::vector<InputDef> stationInputs(const QString& asBlade) {
  const auto selected = [](const CommandState& row) { return isSelected(row); };
  const auto plate = [](const CommandState& row) { return row.choice(kSection) == kPlate; };
  return {
      choiceInput(kSection, QObject::tr("Section"),
                  {{kCircle, QStringLiteral("Circle")},
                   {kEllipse, QStringLiteral("Ellipse")},
                   {kAirfoil, QStringLiteral("Airfoil")},
                   {kPlate, QStringLiteral("Curved Plate")}},
                  kAirfoil)
          .withTooltip(QObject::tr("Circles come first, at the hub; the last station is an airfoil or a curved plate")),
      choiceInput(kPlaced, QObject::tr("Position"),
                  {{kDistance, QStringLiteral("Distance")}, {kShare, QStringLiteral("Share of Radius")}}, kDistance)
          .withTooltip(QObject::tr("From the shaft's axis; a share moves the station with the diameter"))
          .withVisible(selected)
          .withOnChange(placedChanged),
      valueInput(kRadius, QObject::tr("Distance"), ValueKind::Length, QStringLiteral("75 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("From the shaft's axis along the blade"))
          .withVisible([](const CommandState& row) { return row.choice(kPlaced) != kShare; }),
      valueInput(kRadiusRatio, QObject::tr("Distance"), ValueKind::Ratio, QStringLiteral("50 %"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("From the shaft's axis, in percent of the outer radius"))
          .withVisible([](const CommandState& row) { return row.choice(kPlaced) == kShare; }),
      valueInput(kChord, QObject::tr("Chord"), ValueKind::Length, QStringLiteral("30 mm"))
          .withStepMinimum(0.0, true)
          .withLabel([](const CommandState& row) {
            return row.choice(kSection) == kCircle ? QObject::tr("Diameter") : QObject::tr("Chord");
          })
          .withTooltip(QObject::tr("The section's width, from the leading to the trailing edge")),
      valueInput(kThickness, QObject::tr("Thickness"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The section's size square to its chord; a plate is as thick all along"))
          .withVisible([](const CommandState& row) {
            return row.choice(kSection) == kEllipse || row.choice(kSection) == kPlate;
          }),
      valueInput(kCamber, QObject::tr("Camber"), ValueKind::Ratio, QStringLiteral("6 %"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How high the plate is bent, in percent of its chord"))
          .withVisible(plate),
      valueInput(kCamberPlace, QObject::tr("Camber Position"), ValueKind::Ratio, kMiddleText)
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Where the plate is bent the highest, from the leading edge"))
          .withVisible(plate),
      valueInput(kBladeAngle, QObject::tr("Blade Angle"), ValueKind::Angle, QStringLiteral("20 deg"))
          .withTooltip(QObject::tr("From the plane of rotation to the chord, the leading edge ahead"))
          .withVisible([](const CommandState& row) {
            return byAngles(row.whole()) && row.choice(kSection) != kCircle;
          }),
      valueInput(kSweep, QObject::tr("Sweep"), ValueKind::Length, kNothing)
          .withTooltip(QObject::tr("How far the section lies back, against the way the blade moves; negative: ahead"))
          .withVisible(selected),
      valueInput(kLean, QObject::tr("Lean"), ValueKind::Length, kNothing)
          .withTooltip(QObject::tr("How far the section lies along the shaft, the way the blade pulls; negative: back"))
          .withVisible(selected),
      choiceInput(kProfileOf, QObject::tr("Profile"),
                  {{kAsPropeller, asBlade}, {kOwn, QStringLiteral("Own Profile")}},
                  kAsPropeller)
          .withTooltip(QObject::tr("The blade profile, or one with values of its own"))
          .withVisible([](const CommandState& row) { return isSelected(row) && row.choice(kSection) == kAirfoil; })
          .withOnChange(followSelection),
      textInput(kName, QObject::tr("Name"))
          .withPlaceholder(QObject::tr("Station"))
          .withTooltip(QObject::tr("What the station is called here and in messages"))
          .withVisible(selected),
  };
}

QVector<InputDef> tipRows(const QString& start) {
  const auto shaped = [](const CommandState& state) {
    return state.choice(kTip) != kFlat && state.choice(kTip) != kCylindrical;
  };
  const auto raked = [](const CommandState& state) { return state.choice(kTip) == kRaked; };
  return {
      choiceInput(kTip, QObject::tr("Shape"), kTips, start)
          .withHeading(QObject::tr("Tip"))
          .withTooltip(QObject::tr("How the blade ends within the diameter; Cylindrical has the same gap to a round duct all along")),
      valueInput(kTipLength, QObject::tr("Length"), ValueKind::Length, QStringLiteral("12 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Along the blade; a longer tip starts farther in, the diameter stays"))
          .withVisible(shaped),
      valueInput(kRakeAngle, QObject::tr("Rake Angle"), ValueKind::Angle, QStringLiteral("30 deg"))
          .withTooltip(QObject::tr("How far the end turns back towards the trailing edge"))
          .withVisible(raked),
      valueInput(kEndChord, QObject::tr("End Chord"), ValueKind::Ratio, kMiddleText)
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The chord at the very end, in percent of the chord the tip starts with"))
          .withVisible(raked),
      choiceInput(kTipReference, QObject::tr("Chord Reference"),
                  {{kMiddle, QStringLiteral("Middle")},
                   {kQuarter, QStringLiteral("Quarter Chord")},
                   {kCustom, QStringLiteral("Custom Position")}},
                  kMiddle)
          .withTooltip(QObject::tr("The point of the chord that keeps its place while the chord shortens"))
          .withVisible(shaped),
      valueInput(kReferenceRatio, QObject::tr("Position"), ValueKind::Ratio, QStringLiteral("30 %"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("0\u00a0% is the leading edge, 100\u00a0% the trailing edge"))
          .withVisible([shaped](const CommandState& state) {
            return shaped(state) && state.choice(kTipReference) == kCustom;
          }),
  };
}

QVector<InputDef> twistRows() {
  return {
      choiceInput(kTwist, QObject::tr("Twist"),
                  {{kConstantPitch, QStringLiteral("Constant Pitch")}, {kAngles, QStringLiteral("Blade Angles")}},
                  kConstantPitch)
          .withHeading(QObject::tr("Twist"))
          .withTooltip(QObject::tr("One pitch for the whole blade, or an angle at each station"))
          .withOnChange(twistChanged),
      valueInput(kPitch, QObject::tr("Pitch"), ValueKind::Length, QStringLiteral("150 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The way ahead in one turn without slip; the blade angles follow from it"))
          .withVisible([](const CommandState& state) { return !byAngles(state); }),
      valueInput(kTwistAxis, QObject::tr("Twist Axis"), ValueKind::Ratio, kQuarterText)
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The point of each airfoil's chord on the blade's axis, from the leading edge")),
  };
}

// Each row as it is, but only while `shown` holds too.
void showOnlyWhile(QVector<InputDef>& rows, const std::function<bool(const CommandState&)>& shown) {
  for (InputDef& row : rows) {
    row.visible = [own = row.visible, shown](const CommandState& state) {
      return shown(state) && (!own || own(state));
    };
  }
}

} // namespace

// ---- What the panels use ----

double bladeReport(const CommandState& state, const char* key) { return field(state.object(kBlade), key); }

// The circle the tips sweep, the hub's two ends, and the station whose field
// has the keyboard, else the selected one, highlighted.
std::vector<ViewZone> bladeZones(const CommandState& state, const std::optional<gp_Trsf>& seen) {
  std::vector<ViewZone> zones;
  const QJsonObject blade = state.object(kBlade);
  if (blade.isEmpty()) {
    return zones;
  }
  ViewZone swept;
  swept.points = seenPoints(circleAbout(blade, field(blade, "diameter"), 0.0), seen);
  swept.label = QObject::tr("Swept diameter");
  zones.push_back(std::move(swept));
  for (const double side : {0.5, -0.5}) {
    ViewZone hub;
    hub.points =
        seenPoints(circleAbout(blade, field(blade, "hub_diameter"), side * field(blade, "hub_length")), seen);
    zones.push_back(std::move(hub));
  }
  int row = selectedRow(state);
  const QString focused = state.focusedValue();
  if (focused.startsWith(kStations + QLatin1Char('.'))) {
    row = focused.section(QLatin1Char('.'), 1, 1).toInt();
  }
  std::vector<gp_Pnt> outline;
  for (const QJsonValue& point : stationReport(state, row).value(QStringLiteral("outline")).toArray()) {
    outline.push_back(pointOf(point));
  }
  if (!outline.empty()) {
    ViewZone station;
    station.points = seenPoints(std::move(outline), seen);
    station.role = ColorRole::Select;
    station.filled = true;
    station.label = stationLabel(state, row);
    zones.push_back(std::move(station));
  }
  return zones;
}

// The way it pulls or a wind turbine's wind, the way it turns, and the leading
// edge.
std::vector<PreviewMarker> bladeMarkers(const CommandState& state, const std::optional<gp_Trsf>& seen, bool pulls) {
  std::vector<PreviewMarker> markers;
  const QJsonObject blade = state.object(kBlade);
  if (blade.isEmpty()) {
    return markers;
  }
  const auto add = [&](const QString& caption, gp_Pnt point, const QJsonValue& way) {
    PreviewMarker marker;
    marker.label = caption;
    gp_Vec direction = way.isArray() ? vectorOf(way) : gp_Vec();
    if (seen) {
      point.Transform(*seen);
      direction.Transform(*seen);
    }
    marker.point = point;
    if (direction.Magnitude() > 0.5) {
      marker.direction = gp_Dir(direction);
      marker.captioned = true;
    }
    markers.push_back(std::move(marker));
  };
  const QJsonValue wind = blade.value(QStringLiteral("wind_direction"));
  if (wind.isArray()) {
    // Before the hub, blowing at it (mitcad#8139).
    add(QObject::tr("Wind"),
        pointOf(blade.value(QStringLiteral("center")))
            .Translated(vectorOf(wind) * -(0.5 * field(blade, "hub_length") + 0.15 * field(blade, "diameter"))),
        wind);
  } else if (pulls) {
    const QJsonValue axis = blade.value(QStringLiteral("axis"));
    add(QObject::tr("Pulls"),
        pointOf(blade.value(QStringLiteral("center")))
            .Translated(vectorOf(axis) * (0.5 * field(blade, "hub_length"))),
        axis);
  }
  add(QObject::tr("Rotation"), pointOf(blade.value(kTip)), blade.value(QStringLiteral("motion")));
  // At the station with the longest chord.
  QJsonObject widest;
  for (const QJsonValue& station : blade.value(kStations).toArray()) {
    if (widest.isEmpty() || field(station.toObject(), "chord") > field(widest, "chord")) {
      widest = station.toObject();
    }
  }
  if (const auto edge = pointFrom(widest.value(QStringLiteral("leading_edge")))) {
    add(QObject::tr("Leading edge"), *edge, QJsonValue());
  }
  return markers;
}

bool bladeByAngles(const CommandState& state) { return byAngles(state); }

bool bladeProfileTaken(const CommandState& state) {
  for (int i = 0; i < state.rows(kStations); ++i) {
    if (state.choice(rowKey(i, kSection)) == kAirfoil && !ownProfile(state, i)) {
      return true;
    }
  }
  return false;
}

QHash<QString, QString> bladeSlots(const CommandState& state) {
  QHash<QString, QString> keys{{kTwistAxis, kTwistAxis}, {kLeastThickness, kLeastThickness}, {kPitch, kPitch}};
  const QString tip = kTip + QLatin1Char('.');
  keys.insert(tip + QStringLiteral("length"), kTipLength);
  for (const QString& key : {kRakeAngle, kEndChord, kReferenceRatio}) {
    keys.insert(tip + key, key);
  }
  for (int i = 0; i < state.rows(kStations); ++i) {
    const QString prefix = QStringLiteral("%1[%2].").arg(kStations, state.text(rowKey(i, kId)));
    const bool share = state.choice(rowKey(i, kPlaced)) == kShare;
    const QString& radius = share ? kRadiusRatio : kRadius;
    keys.insert(prefix + radius, rowKey(i, radius));
    const bool round = state.choice(rowKey(i, kSection)) == kCircle;
    keys.insert(prefix + (round ? kDiameter : kChord), rowKey(i, kChord));
    for (const QString& key : {kThickness, kCamber, kCamberPlace, kBladeAngle, kSweep, kLean}) {
      keys.insert(prefix + key, rowKey(i, key));
    }
  }
  return keys;
}

QString bladeSlotName(const CommandState& state, const QString& slot) {
  const QHash<QString, QString> names = {{kTwistAxis, QObject::tr("Twist Axis")},
                                         {kLeastThickness, QObject::tr("Least Thickness")},
                                         {kPitch, QObject::tr("Pitch")},
                                         {kRadius, QObject::tr("Distance")},
                                         {kRadiusRatio, QObject::tr("Distance")},
                                         {kDiameter, QObject::tr("Diameter")},
                                         {kChord, QObject::tr("Chord")},
                                         {kThickness, QObject::tr("Thickness")},
                                         {kCamber, QObject::tr("Camber")},
                                         {kCamberPlace, QObject::tr("Camber Position")},
                                         {kBladeAngle, QObject::tr("Blade Angle")},
                                         {kSweep, QObject::tr("Sweep")},
                                         {kLean, QObject::tr("Lean")}};
  const QString name = names.value(slot.section(QLatin1Char('.'), -1), QObject::tr("Tip"));
  for (int i = 0; i < state.rows(kStations); ++i) {
    if (slot.startsWith(QStringLiteral("%1[%2].").arg(kStations, state.text(rowKey(i, kId))))) {
      return QObject::tr("%1: %2", "a blade's station and one of its values, Station 1: Chord")
          .arg(stationLabel(state, i), name);
    }
  }
  return name;
}

void replaceBlades(const QJsonObject& feature, CommandState& state, const CommandContext& model) {
  loadBlades(feature, state, model);
  QStringList keys = bladeSlots(state).values();
  for (const AirfoilType& type : airfoilTypes()) {
    for (const AirfoilField& value : type.fields) {
      if (value.options.empty() && !value.check) {
        keys.append(value.id);
      }
    }
  }
  for (const QString& key : std::as_const(keys)) {
    // A row without a text yet gets its default from the session, which an
    // empty text would keep out.
    if (state.hasText(key)) {
      setValueText(state, key, state.text(key));
    }
  }
}

QVector<InputDef> bladeRows(const BladePanel& panel, const CommandContext& context) {
  const std::function<bool(const CommandState&)> taken = panel.profileWhenTaken ? bladeProfileTaken : nullptr;
  QVector<InputDef> rows = airfoilProfileInputs(QString(), QObject::tr("Blade profile"), taken, kChord);
  rows += airfoilTrailingEdgeInputs(QString(), taken);
  rows.append(checkInput(kLeast, QObject::tr("Least Thickness"))
                  .withTooltip(QObject::tr("The blade is nowhere thinner, its trailing edge and tip included")));
  rows.append(valueInput(kLeastThickness, QObject::tr("Thickness"), ValueKind::Length, QStringLiteral("0.8 mm"))
                  .withStepMinimum(0.0, true)
                  .withTooltip(QObject::tr("What a printer can still make, for example two lines of its nozzle"))
                  .withVisible([](const CommandState& state) { return state.checked(kLeast); }));
  rows += twistRows();
  rows.append(listInput(kStations, QObject::tr("Stations"), stationInputs(panel.sameProfile), QString(),
                        QObject::tr("Station %1"), 2)
                  .withTooltip(QObject::tr("The blade's sections at distances from the shaft's axis, from the hub outward")));
  rows.append(choiceInput(kSelected, QObject::tr("Station"), {}, QString())
                  .withHeading(QObject::tr("Selected station"))
                  .withTooltip(QObject::tr("The view highlights it, and its row shows all of its settings"))
                  .withChoices(stationChoices)
                  .withOnChange(followSelection));
  rows.append(noteInput(kStationNote, [&context](const CommandState& state) { return stationNote(state, context); },
                        nullptr)
                  .withNoteEdit(addStation));
  rows += airfoilProfileInputs(kOwnPrefix, QObject::tr("Station profile"), showsOwnProfile, kChord);
  QVector<InputDef> tip = tipRows(panel.tip);
  if (panel.tipShown) {
    showOnlyWhile(tip, panel.tipShown);
  }
  rows += tip;
  if (panel.shown) {
    showOnlyWhile(rows, panel.shown);
  }
  return rows;
}

bool addBlades(QJsonObject& def, const CommandState& state, Built& result) {
  def.insert(kTwistAxis, state.expression(kTwistAxis));
  if (!byAngles(state)) {
    def.insert(kPitch, state.expression(kPitch));
  }
  if (!addAirfoilProfile(def, state, QString(), result) || !addAirfoilTrailingEdge(def, state, QString(), result)) {
    return false;
  }
  QJsonArray stations;
  for (int i = 0; i < state.rows(kStations); ++i) {
    if (!addStationRow(stations, state, i, result)) {
      return false;
    }
  }
  def.insert(kStations, stations);
  def.insert(kTip, tipOf(state));
  if (state.checked(kLeast)) {
    def.insert(kLeastThickness, state.expression(kLeastThickness));
  }
  return true;
}

void loadBlades(const QJsonObject& feature, CommandState& state, const CommandContext& model) {
  const QString uid = feature.value(QStringLiteral("uid")).toString();
  for (const QString& key : {kPitch, kLeastThickness}) {
    loadValue(state, key, feature.value(key), feature, model);
  }
  state.setChecked(kLeast, feature.contains(kLeastThickness));
  state.setChoice(kTwist, feature.contains(kPitch) ? kConstantPitch : kAngles);
  state.setChecked(kAnglesGiven, !feature.contains(kPitch));
  if (feature.contains(kTwistAxis)) {
    loadRatio(state, kTwistAxis, feature.value(kTwistAxis), uid, model);
  }
  if (feature.contains(kProfile)) {
    loadAirfoilProfile(state, QString(), {{kProfile, feature.value(kProfile)}}, uid, model);
  }
  loadAirfoilTrailingEdge(state, QString(), feature, uid, model);
  const QJsonArray stations = feature.value(kStations).toArray();
  state.setRows(kStations, static_cast<int>(stations.size()));
  for (int i = 0; i < stations.size(); ++i) {
    loadStation(state, i, stations[i].toObject(), feature, model);
  }
  loadTip(state, feature.value(kTip).toObject(), feature, model);
  // The station with the longest chord is of most interest; its values are
  // not known yet, so the first that is not round.
  const auto broad = [&state](int row) {
    const QString type = state.choice(rowKey(row, kSection));
    return type == kAirfoil || type == kPlate;
  };
  for (int i = 0; i < state.rows(kStations); ++i) {
    if (i == 0 || (broad(i) && !broad(selectedRow(state)))) {
      state.setChoice(kSelected, state.text(rowKey(i, kId)));
    }
  }
  followSelection(state, model);
}

void startStations(CommandState& state, const std::vector<BladeStart>& starts, int selected) {
  int row = 0;
  for (const BladeStart& start : starts) {
    const bool share = start.radius.endsWith(QLatin1Char('%'));
    state.setRows(kStations, row + 1);
    state.setText(rowKey(row, kId), QStringLiteral("s%1").arg(row + 1));
    state.setChoice(rowKey(row, kSection), start.section);
    state.setChoice(rowKey(row, kPlaced), share ? kShare : kDistance);
    state.setText(rowKey(row, share ? kRadiusRatio : kRadius), start.radius);
    state.setText(rowKey(row, kChord), start.chord);
    if (!start.thickness.isEmpty()) {
      state.setText(rowKey(row, kThickness), start.thickness);
    }
    if (!start.angle.isEmpty()) {
      state.setText(rowKey(row, kBladeAngle), start.angle);
    }
    ++row;
  }
  state.setChoice(kSelected, QStringLiteral("s%1").arg(selected + 1));
}

bool takeBlade(const QJsonObject& blade, CommandState& state) {
  const bool lost = selectedRow(state) < 0 && state.rows(kStations) > 0;
  if (lost) {
    state.setChoice(kSelected, state.text(rowKey(0, kId)));
  }
  if (blade == state.object(kBlade)) {
    return lost;
  }
  state.setObject(kBlade, blade);
  return true;
}

bool bladesShowable(const QJsonObject& feature) {
  const auto shows = [](const QJsonValue& profile) {
    const QString type = profile.toObject().value(kType).toString();
    const std::vector<AirfoilType>& types = airfoilTypes();
    return std::any_of(types.begin(), types.end(), [&type](const AirfoilType& t) { return t.id == type; });
  };
  if (feature.contains(kProfile) && !shows(feature.value(kProfile))) {
    return false;
  }
  const QJsonArray stations = feature.value(kStations).toArray();
  return std::all_of(stations.begin(), stations.end(), [&shows](const QJsonValue& station) {
    const QJsonObject section = station.toObject().value(kSection).toObject();
    return !section.contains(kProfile) || shows(section.value(kProfile));
  });
}

} // namespace mitcad::cmd
