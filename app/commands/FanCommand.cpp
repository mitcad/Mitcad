// SPDX-License-Identifier: MIT
// Fan (mitcad#8138; reference/solid-features.md "Fan",
// app/command-notes/fan.md): Solid › Create after Propeller. Axial fans in a
// frame, ducted fans and blowers from one definition, placed by a pick as
// Propeller is. The blade's rows are Propeller's (BladeInputs.hpp).
//
// Type and size fill the other values in: the model's `fan_start` query gives
// them, and nothing here knows a proportion of a fan. What the user has given
// goes with the question and stays. The panel knows it by what it filled in
// itself (kFilled): a value that is another now is the user's. One the new
// size has no room for gets the size's value, the panel says so, and it comes
// back with a size that has room for it (kWaiting).
#include <algorithm>
#include <cmath>
#include <initializer_list>
#include <iterator>
#include <limits>
#include <memory>
#include <optional>
#include <vector>

#include <QDebug>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QRegularExpression>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../framework/ModelMessages.hpp"
#include "../framework/ModelShapes.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "AirfoilInputs.hpp"
#include "BladeInputs.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "PlaceInputs.hpp"

// The panel shows a choice's labels translated in the context Choice.
[[maybe_unused]] static const char* const kFanChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Axial"),        QT_TRANSLATE_NOOP("Choice", "Ducted"),
    QT_TRANSLATE_NOOP("Choice", "Blower"),       QT_TRANSLATE_NOOP("Choice", "Clockwise"),
    QT_TRANSLATE_NOOP("Choice", "Counterclockwise"),
    QT_TRANSLATE_NOOP("Choice", "40 mm"),        QT_TRANSLATE_NOOP("Choice", "60 mm"),
    QT_TRANSLATE_NOOP("Choice", "80 mm"),        QT_TRANSLATE_NOOP("Choice", "92 mm"),
    QT_TRANSLATE_NOOP("Choice", "120 mm"),       QT_TRANSLATE_NOOP("Choice", "140 mm"),
    QT_TRANSLATE_NOOP("Choice", "Custom Size"),  QT_TRANSLATE_NOOP("Choice", "Plain"),
    QT_TRANSLATE_NOOP("Choice", "Motor Cup"),    QT_TRANSLATE_NOOP("Choice", "Spinner"),
    QT_TRANSLATE_NOOP("Choice", "Front"),        QT_TRANSLATE_NOOP("Choice", "Back"),
    QT_TRANSLATE_NOOP("Choice", "Elliptical"),   QT_TRANSLATE_NOOP("Choice", "Parabolic"),
    QT_TRANSLATE_NOOP("Choice", "Conical"),      QT_TRANSLATE_NOOP("Choice", "Backward"),
    QT_TRANSLATE_NOOP("Choice", "Straight"),     QT_TRANSLATE_NOOP("Choice", "Forward"),
    QT_TRANSLATE_NOOP("Choice", "Same as Blade"),
    QT_TRANSLATE_NOOP("Choice", "New Body"),     QT_TRANSLATE_NOOP("Choice", "New Component"),
};

namespace mitcad::cmd {
namespace {

const QString kKind = QStringLiteral("kind");
const QString kAxial = QStringLiteral("axial");
const QString kDucted = QStringLiteral("ducted");
const QString kBlower = QStringLiteral("blower");

const QString kStandard = QStringLiteral("standard_size");
const QString kCustom = QStringLiteral("custom");
const QString kDiameter = QStringLiteral("diameter");
const QString kFrameSize = QStringLiteral("frame_size");
const QString kFrameSizeSlot = QStringLiteral("frame.size");
const QString kRotation = QStringLiteral("rotation");
const QString kClockwise = QStringLiteral("clockwise");
const QString kCounterclockwise = QStringLiteral("counterclockwise");
const QString kStartAngle = QStringLiteral("start_angle");

const QString kHub = QStringLiteral("hub");
const QString kPlain = QStringLiteral("plain");
const QString kCup = QStringLiteral("cup");
const QString kSpinner = QStringLiteral("spinner");
const QString kOpen = QStringLiteral("hub_open");
const QString kNose = QStringLiteral("hub_nose");
const QString kMountSide = QStringLiteral("mount_side");
const QString kFront = QStringLiteral("front");
const QString kBack = QStringLiteral("back");
const QString kElliptical = QStringLiteral("elliptical");

const QString kBlades = QStringLiteral("wheel_blades");
const QString kBackward = QStringLiteral("backward");
const QString kStraight = QStringLiteral("straight");
const QString kForward = QStringLiteral("forward");
const QString kOutletAngle = QStringLiteral("wheel_outlet_angle");
const QString kBothInlets = QStringLiteral("both_inlets");

const QString kHousing = QStringLiteral("housing");
const QString kOperation = QStringLiteral("operation");
const QString kNewBody = QStringLiteral("new_body");
const QString kType = QStringLiteral("type");
const QString kTip = QStringLiteral("tip");
const QString kCylindrical = QStringLiteral("cylindrical");
const QString kProfile = QStringLiteral("profile");

// Kept in the panel's state: what the panel filled in, by slots (empty where
// the user's value stands); what the user gave and the size has no room for,
// and why; and the fan the shown preview has.
const QString kFilled = QStringLiteral("filled");
const QString kWaiting = QStringLiteral("waiting");
const QString kReasons = QStringLiteral("waiting_reasons");
const QString kReport = QStringLiteral("fan_report");

const Choices kKinds = {{kAxial, QStringLiteral("Axial")},
                        {kDucted, QStringLiteral("Ducted")},
                        {kBlower, QStringLiteral("Blower")}};

// The sizes of the standard frames; the model has their hole spacings.
const Choices kFrames = {{QStringLiteral("40 mm"), QStringLiteral("40 mm")},
                         {QStringLiteral("60 mm"), QStringLiteral("60 mm")},
                         {QStringLiteral("80 mm"), QStringLiteral("80 mm")},
                         {QStringLiteral("92 mm"), QStringLiteral("92 mm")},
                         {QStringLiteral("120 mm"), QStringLiteral("120 mm")},
                         {QStringLiteral("140 mm"), QStringLiteral("140 mm")},
                         {kCustom, QStringLiteral("Custom Size")}};

const Choices kSides = {{kFront, QStringLiteral("Front")}, {kBack, QStringLiteral("Back")}};

// ---- The values ----

// A value of the definition by its parameter's slot; its row's id is the
// slot with _ for the points. The blade's are BladeInputs.hpp's.
struct Value {
  const char* slot;
  ValueKind kind;
  const char* label;   // in English, translated in the context QObject
  const char* tooltip; // likewise
  bool aboveZero = true;
};

constexpr ValueKind kLength = ValueKind::Length;
constexpr ValueKind kAngle = ValueKind::Angle;
constexpr ValueKind kNumber = ValueKind::Unitless;
constexpr ValueKind kRatio = ValueKind::Ratio;

const Value kValues[] = {
    {"diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Rotor Diameter"),
     QT_TRANSLATE_NOOP("QObject", "The circle the rotor turns in, a tip ring included")},
    {"count", kNumber, QT_TRANSLATE_NOOP("QObject", "Blades"), QT_TRANSLATE_NOOP("QObject", "How many")},
    {"tip_gap", kLength, QT_TRANSLATE_NOOP("QObject", "Tip Gap"),
     QT_TRANSLATE_NOOP("QObject", "Between the rotor and the opening it turns in, which follows the rotor's diameter")},
    {"spacing_angle", kAngle, QT_TRANSLATE_NOOP("QObject", "Largest Shift"),
     QT_TRANSLATE_NOOP("QObject", "How far the blade that is moved most stands from its even place; the rotor stays balanced")},
    {"hub.diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Hub Diameter"),
     QT_TRANSLATE_NOOP("QObject", "The blades start at the hub's surface")},
    {"hub.length", kLength, QT_TRANSLATE_NOOP("QObject", "Hub Length"),
     QT_TRANSLATE_NOOP("QObject", "Of the hub's cylinder along the shaft, without a spinner")},
    {"hub.inner_diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Cup Inside Diameter"),
     QT_TRANSLATE_NOOP("QObject", "The room for the motor")},
    {"hub.depth", kLength, QT_TRANSLATE_NOOP("QObject", "Cup Depth"),
     QT_TRANSLATE_NOOP("QObject", "Inside, from the open end to the floor")},
    {"hub.wall", kLength, QT_TRANSLATE_NOOP("QObject", "Cup Wall"),
     QT_TRANSLATE_NOOP("QObject", "The thickness round the motor and of the floor")},
    {"hub.nose_length", kLength, QT_TRANSLATE_NOOP("QObject", "Spinner Length"),
     QT_TRANSLATE_NOOP("QObject", "The nose in front of the hub's cylinder")},
    {"bore.diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Bore Diameter"),
     QT_TRANSLATE_NOOP("QObject", "Smaller than the hub")},
    {"bore.across_flat", kLength, QT_TRANSLATE_NOOP("QObject", "Across Flat"),
     QT_TRANSLATE_NOOP("QObject", "From the flat to the round side across, less than the bore's diameter")},
    {"screws.count", kNumber, QT_TRANSLATE_NOOP("QObject", "Screws"),
     QT_TRANSLATE_NOOP("QObject", "How many holes, equally spaced on a circle")},
    {"screws.circle_diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Screw Circle"),
     QT_TRANSLATE_NOOP("QObject", "The diameter of the circle the holes' centers are on")},
    {"screws.diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Screw Hole Diameter"),
     QT_TRANSLATE_NOOP("QObject", "Of each hole through the hub")},
    {"blend_radius", kLength, QT_TRANSLATE_NOOP("QObject", "Blend Radius"),
     QT_TRANSLATE_NOOP("QObject", "Of the rounds between the hub and the blades")},
    {"ring.width", kLength, QT_TRANSLATE_NOOP("QObject", "Ring Width"),
     QT_TRANSLATE_NOOP("QObject", "Along the shaft")},
    {"ring.thickness", kLength, QT_TRANSLATE_NOOP("QObject", "Ring Thickness"),
     QT_TRANSLATE_NOOP("QObject", "Inward from the rotor's diameter")},

    {"wheel.inlet_diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Inlet Diameter"),
     QT_TRANSLATE_NOOP("QObject", "Where the wheel's blades begin")},
    {"wheel.inlet_width", kLength, QT_TRANSLATE_NOOP("QObject", "Inlet Width"),
     QT_TRANSLATE_NOOP("QObject", "The blades' width along the shaft where they begin")},
    {"wheel.outlet_width", kLength, QT_TRANSLATE_NOOP("QObject", "Outlet Width"),
     QT_TRANSLATE_NOOP("QObject", "The blades' width along the shaft at the wheel's diameter")},
    {"wheel.inlet_angle", kAngle, QT_TRANSLATE_NOOP("QObject", "Inlet Angle"),
     QT_TRANSLATE_NOOP("QObject", "Between a blade and the circle about the shaft where it begins")},
    {"wheel.outlet_angle", kAngle, QT_TRANSLATE_NOOP("QObject", "Outlet Angle"),
     QT_TRANSLATE_NOOP("QObject", "From a blade's end to the circle about the shaft: under 90\u00b0 curved backward, over it forward")},
    {"wheel.blade_thickness", kLength, QT_TRANSLATE_NOOP("QObject", "Blade Thickness"),
     QT_TRANSLATE_NOOP("QObject", "The same all along the blade")},
    {"wheel.back_plate", kLength, QT_TRANSLATE_NOOP("QObject", "Back Plate"),
     QT_TRANSLATE_NOOP("QObject", "The thickness of the disk the blades stand on")},
    {"wheel.shroud", kLength, QT_TRANSLATE_NOOP("QObject", "Shroud Thickness"),
     QT_TRANSLATE_NOOP("QObject", "Of the ring over the blades' front edges")},
    {"wheel.splitter_ratio", kRatio, QT_TRANSLATE_NOOP("QObject", "Splitters Begin"),
     QT_TRANSLATE_NOOP("QObject", "At this share of the way from the inlet to the wheel's diameter")},

    {"frame.size", kLength, QT_TRANSLATE_NOOP("QObject", "Size"),
     QT_TRANSLATE_NOOP("QObject", "The side of the square frame")},
    {"frame.depth", kLength, QT_TRANSLATE_NOOP("QObject", "Frame Depth"),
     QT_TRANSLATE_NOOP("QObject", "The frame's length along the shaft")},
    {"frame.inset", kLength, QT_TRANSLATE_NOOP("QObject", "Rotor Inset"),
     QT_TRANSLATE_NOOP("QObject", "From the frame's front back to the hub's cylinder"), false},
    {"frame.hole_spacing", kLength, QT_TRANSLATE_NOOP("QObject", "Hole Spacing"),
     QT_TRANSLATE_NOOP("QObject", "Between two neighboring screw holes")},
    {"frame.hole_diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Hole Diameter"),
     QT_TRANSLATE_NOOP("QObject", "Of the four screw holes")},
    {"frame.corner_radius", kLength, QT_TRANSLATE_NOOP("QObject", "Corner Radius"),
     QT_TRANSLATE_NOOP("QObject", "Of the frame's four corners")},
    {"frame.inlet_radius", kLength, QT_TRANSLATE_NOOP("QObject", "Inlet Radius"),
     QT_TRANSLATE_NOOP("QObject", "Rounds the edge the air comes in over")},
    {"mount.diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Mount Diameter"),
     QT_TRANSLATE_NOOP("QObject", "The disk the motor sits on")},
    {"mount.thickness", kLength, QT_TRANSLATE_NOOP("QObject", "Mount Thickness"),
     QT_TRANSLATE_NOOP("QObject", "Of the disk and the struts, along the shaft")},
    {"mount.struts", kNumber, QT_TRANSLATE_NOOP("QObject", "Struts"),
     QT_TRANSLATE_NOOP("QObject", "How many hold the disk in the frame")},
    {"mount.strut_width", kLength, QT_TRANSLATE_NOOP("QObject", "Strut Width"),
     QT_TRANSLATE_NOOP("QObject", "Across the strut, seen along the shaft")},
    {"mount.strut_angle", kAngle, QT_TRANSLATE_NOOP("QObject", "Strut Lean"),
     QT_TRANSLATE_NOOP("QObject", "How far each strut leans from the radius, the way the rotor turns")},
    {"mount.bore_diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Mount Bore Diameter"),
     QT_TRANSLATE_NOOP("QObject", "Of the hole through the disk")},

    {"duct.wall", kLength, QT_TRANSLATE_NOOP("QObject", "Duct Wall"),
     QT_TRANSLATE_NOOP("QObject", "The duct's thickness")},
    {"duct.front", kLength, QT_TRANSLATE_NOOP("QObject", "Duct in Front"),
     QT_TRANSLATE_NOOP("QObject", "From the middle of the hub to the duct's front")},
    {"duct.length", kLength, QT_TRANSLATE_NOOP("QObject", "Duct Length"),
     QT_TRANSLATE_NOOP("QObject", "The whole duct along the shaft, its nozzle included")},
    {"duct.lip_radius", kLength, QT_TRANSLATE_NOOP("QObject", "Lip Radius"),
     QT_TRANSLATE_NOOP("QObject", "The round of the inlet's edge; larger than the wall it turns outward")},
    {"nozzle.length", kLength, QT_TRANSLATE_NOOP("QObject", "Nozzle Length"),
     QT_TRANSLATE_NOOP("QObject", "The end of the duct that narrows or widens to the outlet")},
    {"nozzle.area_ratio", kRatio, QT_TRANSLATE_NOOP("QObject", "Outlet Area"),
     QT_TRANSLATE_NOOP("QObject", "The free area at the outlet, in percent of the area the blades sweep")},
    {"stator.count", kNumber, QT_TRANSLATE_NOOP("QObject", "Stator Blades"),
     QT_TRANSLATE_NOOP("QObject", "How many stand behind the rotor and hold the motor housing")},
    {"stator.chord", kLength, QT_TRANSLATE_NOOP("QObject", "Stator Chord"),
     QT_TRANSLATE_NOOP("QObject", "The stator blades' width, from the front to the back edge")},
    {"stator.thickness", kLength, QT_TRANSLATE_NOOP("QObject", "Stator Thickness"),
     QT_TRANSLATE_NOOP("QObject", "Of the stator blades, the same all along")},
    {"stator.camber_ratio", kRatio, QT_TRANSLATE_NOOP("QObject", "Stator Camber"),
     QT_TRANSLATE_NOOP("QObject", "How high the stator blades are bent, in percent of their chord"), false},
    {"stator.hub_angle", kAngle, QT_TRANSLATE_NOOP("QObject", "Stator Angle Inside"),
     QT_TRANSLATE_NOOP("QObject", "To the shaft at the motor housing, the front edge turned against the rotation")},
    {"stator.tip_angle", kAngle, QT_TRANSLATE_NOOP("QObject", "Stator Angle Outside"),
     QT_TRANSLATE_NOOP("QObject", "To the shaft at the duct, the front edge turned against the rotation")},
    {"stator.gap", kLength, QT_TRANSLATE_NOOP("QObject", "Gap to Rotor"),
     QT_TRANSLATE_NOOP("QObject", "From the hub's cylinder back to the motor housing")},
    {"stator.housing_diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Motor Housing Diameter"),
     QT_TRANSLATE_NOOP("QObject", "Outside")},
    {"stator.housing_length", kLength, QT_TRANSLATE_NOOP("QObject", "Motor Housing Length"),
     QT_TRANSLATE_NOOP("QObject", "Along the shaft, without the tail cone")},
    {"stator.tail_length", kLength, QT_TRANSLATE_NOOP("QObject", "Tail Cone Length"),
     QT_TRANSLATE_NOOP("QObject", "Behind the motor housing")},
    {"stator.motor_diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Motor Diameter"),
     QT_TRANSLATE_NOOP("QObject", "The room for the motor in its housing, open to the rotor")},
    {"stator.motor_length", kLength, QT_TRANSLATE_NOOP("QObject", "Motor Length"),
     QT_TRANSLATE_NOOP("QObject", "The depth of the room for the motor")},
    {"wires.width", kLength, QT_TRANSLATE_NOOP("QObject", "Wire Gap Width"),
     QT_TRANSLATE_NOOP("QObject", "Across the shaft, midway between the first two stator blades")},
    {"wires.length", kLength, QT_TRANSLATE_NOOP("QObject", "Wire Gap Length"),
     QT_TRANSLATE_NOOP("QObject", "Along the shaft")},

    {"scroll.tongue_gap", kLength, QT_TRANSLATE_NOOP("QObject", "Tongue Gap"),
     QT_TRANSLATE_NOOP("QObject", "From the wheel to where the spiral begins")},
    {"scroll.growth", kLength, QT_TRANSLATE_NOOP("QObject", "Spiral Growth"),
     QT_TRANSLATE_NOOP("QObject", "How much farther out the spiral is after one turn")},
    {"scroll.outlet_width", kLength, QT_TRANSLATE_NOOP("QObject", "Housing Width"),
     QT_TRANSLATE_NOOP("QObject", "Inside along the shaft, of the spiral and its outlet")},
    {"scroll.outlet_height", kLength, QT_TRANSLATE_NOOP("QObject", "Outlet Height"),
     QT_TRANSLATE_NOOP("QObject", "Inside across the shaft, at the outlet's end")},
    {"scroll.outlet_length", kLength, QT_TRANSLATE_NOOP("QObject", "Outlet Length"),
     QT_TRANSLATE_NOOP("QObject", "From the tongue to the outlet's end")},
    {"scroll.outlet_angle", kAngle, QT_TRANSLATE_NOOP("QObject", "Outlet Direction"),
     QT_TRANSLATE_NOOP("QObject", "Turns the housing, and the way its outlet blows, about the shaft")},
    {"scroll.wall", kLength, QT_TRANSLATE_NOOP("QObject", "Housing Wall"),
     QT_TRANSLATE_NOOP("QObject", "The thickness of the spiral, the back and the lid")},
    {"scroll.floor_gap", kLength, QT_TRANSLATE_NOOP("QObject", "Gap behind Wheel"),
     QT_TRANSLATE_NOOP("QObject", "Between the wheel and the housing's back")},
    {"scroll.inlet_diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Inlet Opening"),
     QT_TRANSLATE_NOOP("QObject", "The diameter of the hole in the lid the air comes in by")},
    {"scroll.motor_hole_diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Motor Hole Diameter"),
     QT_TRANSLATE_NOOP("QObject", "Of the hole in the back")},
    {"ears.count", kNumber, QT_TRANSLATE_NOOP("QObject", "Ears"),
     QT_TRANSLATE_NOOP("QObject", "How many, round the spiral and its lid")},
    {"ears.hole_diameter", kLength, QT_TRANSLATE_NOOP("QObject", "Ear Hole Diameter"),
     QT_TRANSLATE_NOOP("QObject", "Of the screw hole in each ear")},
};

QString keyOf(QString slot) { return slot.replace(QLatin1Char('.'), QLatin1Char('_')); }

const Value* valueAt(const QString& slot) {
  const auto found = std::find_if(std::begin(kValues), std::end(kValues),
                                  [&slot](const Value& value) { return slot == QLatin1String(value.slot); });
  return found == std::end(kValues) ? nullptr : found;
}

using Shown = std::function<bool(const CommandState&)>;

// ---- The parts a fan may have or not ----

// A check of the panel: `fan_start`'s name of the part, which is the row's
// id, and what its definition has only with it.
struct Part {
  const char* option;
  const char* kinds; // the first letters of the types that may have it
  const char* slot;  // there in a definition that has the part
};
const Part kParts[] = {
    {"bore", "adb", "bore.diameter"},
    {"flat", "adb", "bore.across_flat"},
    {"screws", "adb", "screws.count"},
    {"uneven_spacing", "ad", "spacing_angle"},
    {"least_thickness", "ad", "least_thickness"},
    {"blend", "ad", "blend_radius"},
    {"ring", "ad", "ring.width"},
    {"housing", "adb", nullptr},
    {"holes", "a", "frame.hole_diameter"},
    {"corners", "a", "frame.corner_radius"},
    {"inlet", "a", "frame.inlet_radius"},
    {"mount", "a", "mount.diameter"},
    {"mount_bore", "a", "mount.bore_diameter"},
    {"lip", "d", "duct.lip_radius"},
    {"nozzle", "d", "nozzle.length"},
    {"stator", "d", "stator.count"},
    {"tail", "d", "stator.tail_length"},
    {"motor", "d", "stator.motor_diameter"},
    {"wires", "d", "wires.width"},
    {"shroud", "b", "wheel.shroud"},
    {"splitters", "b", "wheel.splitter_ratio"},
    {"motor_hole", "b", "scroll.motor_hole_diameter"},
    {"ears", "b", "ears.count"},
};

bool offers(const Part& part, const QString& kind) {
  return !kind.isEmpty() && QString::fromLatin1(part.kinds).contains(kind.front());
}

// The row of a part: the blade's Least Thickness is BladeInputs.hpp's.
QString checkOf(const Part& part) {
  const QString option = QString::fromLatin1(part.option);
  return option == QLatin1String("least_thickness") ? QStringLiteral("least") : option;
}

bool isKind(const CommandState& state, const QString& kind) { return state.choice(kKind) == kind; }
bool housed(const CommandState& state) { return state.checked(kHousing); }
bool bladed(const CommandState& state) { return !isKind(state, kBlower); }

// Whether a part and all it hangs on are there.
bool has(const CommandState& state, const char* option) {
  const QString name = QString::fromLatin1(option);
  for (const Part& part : kParts) {
    if (name == QLatin1String(part.option) && !offers(part, state.choice(kKind))) {
      return false;
    }
  }
  static const QHash<QString, QString> hangsOn = {
      {QStringLiteral("flat"), QStringLiteral("bore")},         {QStringLiteral("holes"), kHousing},
      {QStringLiteral("corners"), kHousing},                    {QStringLiteral("inlet"), kHousing},
      {QStringLiteral("mount"), kHousing},                      {QStringLiteral("mount_bore"), QStringLiteral("mount")},
      {QStringLiteral("lip"), kHousing},                        {QStringLiteral("nozzle"), kHousing},
      {QStringLiteral("stator"), kHousing},                     {QStringLiteral("tail"), QStringLiteral("stator")},
      {QStringLiteral("motor"), QStringLiteral("stator")},      {QStringLiteral("wires"), QStringLiteral("stator")},
      {QStringLiteral("motor_hole"), kHousing},                 {QStringLiteral("ears"), kHousing}};
  const QString on = hangsOn.value(name);
  if (!on.isEmpty() && !has(state, on.toLatin1().constData())) {
    return false;
  }
  if (name == QLatin1String("motor_hole") && state.checked(kBothInlets)) {
    return false;
  }
  return state.checked(name);
}

Shown whileHas(const char* option) {
  return [option](const CommandState& state) { return has(state, option); };
}

// ---- What type and size fill in ----

// The value the size of the fan is: its frame's side, else its rotor's
// diameter.
QString sizeSlot(const CommandState& state) {
  return isKind(state, kAxial) && housed(state) ? kFrameSizeSlot : kDiameter;
}

// The rows of every value the fan's definition may have, by its slot.
QHash<QString, QString> rowsBySlot(const CommandState& state) {
  QHash<QString, QString> rows = bladeSlots(state);
  for (const Value& value : kValues) {
    const QString slot = QString::fromLatin1(value.slot);
    rows.insert(slot, keyOf(slot));
  }
  return rows;
}

// Two texts of one value: "35 deg" and "35°" are.
bool sameText(QString a, QString b) {
  for (QString* text : {&a, &b}) {
    text->remove(QLatin1Char(' '));
    text->replace(QChar(0x00b0), QStringLiteral("deg"));
  }
  return a == b;
}

// A value as `fan_start` writes it: the field's text, a share in percent,
// and what it comes to (mm, radians, a number).
struct Given {
  QString text;
  double value = std::numeric_limits<double>::quiet_NaN();
};
Given given(const QString& text, const QString& slot) {
  Given result{text, text.section(QLatin1Char(' '), 0, 0).toDouble()};
  if (!text.contains(QLatin1Char(' '))) {
    if (slot.endsWith(QLatin1String("_ratio"))) {
      result.text = QStringLiteral("%1 %").arg(number(std::round(result.value * 1e5) / 1e3));
    }
  } else if (text.endsWith(QLatin1String(" deg"))) {
    result.value = result.value * std::acos(-1.0) / 180.0;
  } else if (text.endsWith(QLatin1String(" %"))) {
    result.value = result.value / 100.0;
  }
  return result;
}

// A pitch that would give the blade the angle it has at its middle station,
// for the change from Blade Angles to Constant Pitch; empty without angles.
QString pitchLike(const QJsonObject& definition) {
  const QJsonArray stations = definition.value(QStringLiteral("stations")).toArray();
  if (stations.isEmpty()) {
    return {};
  }
  const QJsonObject station = stations.at(stations.size() / 2).toObject();
  const auto amount = [](const QJsonValue& value) { return given(value.toString(), QString()).value; };
  const double radius =
      0.5 * amount(definition.value(kDiameter)) * amount(station.value(QStringLiteral("radius_ratio")));
  const double pitch =
      2.0 * std::acos(-1.0) * radius * std::tan(amount(station.value(QStringLiteral("blade_angle"))));
  return std::isfinite(pitch) && pitch > 0.0 ? QStringLiteral("%1 mm").arg(number(std::round(pitch))) : QString();
}

enum class Fill {
  Type,   // everything, as the type begins
  Size,   // what the user has not given, for the size the panel has
  Loaded, // everything for the size the panel has, before a fan is shown
};

QJsonObject startQuestion(const CommandState& state, Fill fill) {
  QJsonObject ask{{QStringLiteral("query"), QStringLiteral("fan_start")}, {kKind, state.choice(kKind)}};
  if (fill == Fill::Type) {
    return ask;
  }
  ask.insert(QStringLiteral("size"), state.expression(keyOf(sizeSlot(state))));
  ask.insert(kHub, state.choice(kHub));
  if (isKind(state, kBlower)) {
    ask.insert(QStringLiteral("blades"), state.choice(kBlades));
  }
  QJsonArray with;
  QJsonArray without;
  for (const Part& part : kParts) {
    if (offers(part, state.choice(kKind))) {
      (state.checked(checkOf(part)) ? with : without).append(QString::fromLatin1(part.option));
    }
  }
  ask.insert(QStringLiteral("with"), with);
  ask.insert(QStringLiteral("without"), without);
  return ask;
}

// The values the user has given and those that wait for a size with room for
// them, by their slots.
QJsonObject givenByUser(const CommandState& state) {
  const QJsonObject filled = state.object(kFilled);
  const QJsonObject waiting = state.object(kWaiting);
  const QHash<QString, QString> rows = rowsBySlot(state);
  QJsonObject keep;
  for (auto it = filled.begin(); it != filled.end(); ++it) {
    const QString key = rows.value(it.key());
    if (key.isEmpty() || it.key() == sizeSlot(state)) {
      continue;
    }
    const QString now = state.expression(key);
    if (!sameText(now, it.value().toString())) {
      if (!now.isEmpty()) {
        keep.insert(it.key(), now);
      }
    } else if (waiting.contains(it.key())) {
      keep.insert(it.key(), waiting.value(it.key()));
    }
  }
  return keep;
}

double valueOf(const QString& expression, const Value* value, const CommandContext& context) {
  try {
    return context
        .queryObject({{QStringLiteral("query"), QStringLiteral("evaluate")},
                      {QStringLiteral("expression"), expression.section(QLatin1Char('='), -1)},
                      {QStringLiteral("kind"), valueKindKey(value != nullptr ? value->kind : ValueKind::Length)}})
        .value(QStringLiteral("value"))
        .toDouble();
  } catch (const std::exception&) {
    return std::numeric_limits<double>::quiet_NaN(); // the field says why
  }
}

void setRow(CommandState& state, const QString& key, const QString& text, double value) {
  state.setText(key, text);
  state.setExpression(key, text);
  state.setValue(key, value);
}

// Asks the model what a fan of this type and size begins with and fills it
// in. A size it cannot begin with (one being typed, or too small) leaves the
// rows as they are; the preview says what is wrong.
void fillIn(CommandState& state, const CommandContext& context, Fill fill) {
  const QString size = sizeSlot(state);
  const QJsonObject keep = fill == Fill::Size ? givenByUser(state) : QJsonObject();
  QJsonObject ask = startQuestion(state, fill);
  if (!keep.isEmpty()) {
    ask.insert(QStringLiteral("keep"), keep);
  }
  QJsonObject answer;
  try {
    answer = context.queryObject(ask);
  } catch (const std::exception& error) {
    qDebug().noquote() << QStringLiteral("Fan not filled in: %1").arg(logname::text(modelText(error)));
    return;
  }
  QJsonObject full = answer.value(QStringLiteral("full")).toObject();
  if (fill != Fill::Size) {
    state.setChoice(kHub, answer.value(kHub).toString());
    if (bladed(state)) {
      full.insert(kTip, QJsonObject{{kType, kCylindrical}});
      replaceBlades(full, state, context);
    }
  }
  if (fill == Fill::Type) {
    const QJsonArray options = answer.value(QStringLiteral("options")).toArray();
    for (const Part& part : kParts) {
      if (offers(part, state.choice(kKind))) {
        state.setChecked(checkOf(part), options.contains(QString::fromLatin1(part.option)));
      }
    }
    state.setChecked(kBothInlets, false);
    state.setChoice(kStandard, QStringLiteral("120 mm"));
    state.setChoice(kBlades, kBackward);
  }
  QJsonObject values = answer.value(QStringLiteral("values")).toObject();
  if (const QString pitch = pitchLike(full); !pitch.isEmpty()) {
    values.insert(QStringLiteral("pitch"), pitch);
  }
  const QJsonObject dropped = answer.value(QStringLiteral("dropped")).toObject();
  const QHash<QString, QString> rows = rowsBySlot(state);
  QJsonObject filled = state.object(kFilled);
  QJsonObject waiting;
  QJsonObject reasons;
  for (auto it = values.begin(); it != values.end(); ++it) {
    const QString& slot = it.key();
    const QString key = rows.value(slot);
    if (key.isEmpty() || (fill == Fill::Size && slot == size)) {
      continue;
    }
    if (keep.contains(slot) && !dropped.contains(slot)) {
      // The user's, back in its row when it had to wait.
      const QString own = keep.value(slot).toString();
      if (!sameText(state.expression(key), own)) {
        setRow(state, key, own, valueOf(own, valueAt(slot), context));
      }
      filled.insert(slot, QString());
      continue;
    }
    if (keep.contains(slot)) {
      waiting.insert(slot, keep.value(slot));
      reasons.insert(slot, dropped.value(slot));
    }
    const Given now = given(it.value().toString(), slot);
    setRow(state, key, now.text, now.value);
    filled.insert(slot, now.text);
  }
  state.setObject(kFilled, filled);
  if (!waiting.isEmpty() && waiting != state.object(kWaiting)) {
    qDebug().noquote() << QStringLiteral("Fan of this size has no room for: %1").arg(waiting.keys().join(QStringLiteral(", ")));
  }
  state.setObject(kWaiting, waiting);
  state.setObject(kReasons, reasons);
}

QString slotName(const CommandState& state, const QString& slot) {
  const Value* value = valueAt(slot);
  return value != nullptr ? QObject::tr(value->label) : bladeSlotName(state, slot);
}

// "Mount Diameter 60 mm: the motor mount is larger than the opening."
InputNote waitingNote(const CommandState& state) {
  InputNote note;
  const QJsonObject waiting = state.object(kWaiting);
  if (waiting.isEmpty()) {
    return note;
  }
  const QJsonObject reasons = state.object(kReasons);
  QStringList lines{QObject::tr("Not possible in a fan of this size, which has its own values here:")};
  for (auto it = waiting.begin(); it != waiting.end(); ++it) {
    lines << QObject::tr("%1 %2: %3", "a value that does not fit and why, Mount Diameter 60 mm: the mount is …")
                 .arg(slotName(state, it.key()), it.value().toString(),
                      modelMessage(userText(reasons.value(it.key()).toString())));
  }
  note.notice = lines.join(QLatin1Char('\n'));
  note.noticeLevel = NoticeLevel::Warning;
  return note;
}

void typeChanged(CommandState& state, const CommandContext& context) {
  state.setObject(kReport, {});
  takeBlade({}, state);
  fillIn(state, context, Fill::Type);
}

void sizeChanged(CommandState& state, const CommandContext& context) { fillIn(state, context, Fill::Size); }

// Another curve of a wheel's blades has other angles, also in place of those
// the user gave: they are what it says.
void bladesChosen(CommandState& state, const CommandContext& context) {
  QJsonObject filled = state.object(kFilled);
  for (const char* slot : {"wheel.inlet_angle", "wheel.outlet_angle"}) {
    const QString name = QString::fromLatin1(slot);
    filled.insert(name, state.expression(keyOf(name)));
  }
  state.setObject(kFilled, filled);
  QJsonObject waiting = state.object(kWaiting);
  waiting.remove(QStringLiteral("wheel.inlet_angle"));
  waiting.remove(QStringLiteral("wheel.outlet_angle"));
  state.setObject(kWaiting, waiting);
  fillIn(state, context, Fill::Size);
}

void frameChosen(CommandState& state, const CommandContext& context) {
  const QString size = state.choice(kStandard);
  if (size != kCustom) {
    setRow(state, kFrameSize, size, given(size, kFrameSizeSlot).value);
    fillIn(state, context, Fill::Size);
  }
}

// ---- The definition ----

QString bladesOf(double outletAngle) {
  const double degrees = outletAngle * 180.0 / std::acos(-1.0);
  return std::abs(degrees - 90.0) < 0.5 ? kStraight : degrees < 90.0 ? kBackward : kForward;
}

PlacePanel fanPlace() {
  PlacePanel panel;
  panel.command = QObject::tr("Fan");
  // Where the first blade and a housing's x axis point.
  panel.turns = [](const CommandState&) { return true; };
  return panel;
}

// The values of one part, their fields by its name: `frame.size` as `size`.
QJsonObject partOf(const CommandState& state, const QString& part, std::initializer_list<const char*> fields) {
  QJsonObject values;
  for (const char* field : fields) {
    const QString name = QString::fromLatin1(field);
    values.insert(name, state.expression(part + QLatin1Char('_') + name));
  }
  return values;
}

QJsonObject hubOf(const CommandState& state) {
  const QString type = state.choice(kHub);
  QJsonObject hub;
  if (type == kCup) {
    hub = partOf(state, kHub, {"inner_diameter", "depth", "wall"});
    hub.insert(QStringLiteral("open"), state.choice(kOpen));
  } else if (type == kSpinner) {
    hub = partOf(state, kHub, {"diameter", "length", "nose_length"});
    hub.insert(QStringLiteral("nose"), state.choice(kNose));
  } else {
    hub = partOf(state, kHub, {"diameter", "length"});
  }
  hub.insert(kType, type);
  return hub;
}

void addPart(QJsonObject& def, const QString& name, QJsonObject part, const QJsonObject& more, bool there) {
  if (there) {
    for (auto it = more.begin(); it != more.end(); ++it) {
      part.insert(it.key(), it.value());
    }
    def.insert(name, part);
  }
}

void addAxialHousing(QJsonObject& def, const CommandState& state) {
  const QString frame = QStringLiteral("frame");
  QJsonObject more;
  const auto with = [&](const char* option, std::initializer_list<const char*> fields) {
    if (has(state, option)) {
      const QJsonObject values = partOf(state, frame, fields);
      for (auto it = values.begin(); it != values.end(); ++it) {
        more.insert(it.key(), it.value());
      }
    }
  };
  with("holes", {"hole_spacing", "hole_diameter"});
  with("corners", {"corner_radius"});
  with("inlet", {"inlet_radius"});
  addPart(def, frame, partOf(state, frame, {"size", "depth", "inset"}), more, true);
  const QString mount = QStringLiteral("mount");
  QJsonObject side{{QStringLiteral("side"), state.choice(kMountSide)}};
  if (has(state, "mount_bore")) {
    side.insert(QStringLiteral("bore_diameter"), state.expression(QStringLiteral("mount_bore_diameter")));
  }
  addPart(def, mount, partOf(state, mount, {"diameter", "thickness", "struts", "strut_width", "strut_angle"}), side,
          has(state, "mount"));
}

void addDuct(QJsonObject& def, const CommandState& state) {
  const QString duct = QStringLiteral("duct");
  const QString stator = QStringLiteral("stator");
  addPart(def, duct, partOf(state, duct, {"wall", "front", "length"}),
          has(state, "lip") ? partOf(state, duct, {"lip_radius"}) : QJsonObject(), true);
  addPart(def, QStringLiteral("nozzle"), partOf(state, QStringLiteral("nozzle"), {"length", "area_ratio"}), {},
          has(state, "nozzle"));
  QJsonObject more = has(state, "motor") ? partOf(state, stator, {"motor_diameter", "motor_length"}) : QJsonObject();
  if (has(state, "tail")) {
    more.insert(QStringLiteral("tail_length"), state.expression(QStringLiteral("stator_tail_length")));
  }
  addPart(def, stator,
          partOf(state, stator, {"count", "chord", "thickness", "camber_ratio", "hub_angle", "tip_angle", "gap",
                                 "housing_diameter", "housing_length"}),
          more, has(state, "stator"));
  addPart(def, QStringLiteral("wires"), partOf(state, QStringLiteral("wires"), {"width", "length"}), {},
          has(state, "wires"));
}

void addWheel(QJsonObject& def, const CommandState& state) {
  const QString wheel = QStringLiteral("wheel");
  const QString scroll = QStringLiteral("scroll");
  QJsonObject more = has(state, "shroud") ? partOf(state, wheel, {"shroud"}) : QJsonObject();
  if (has(state, "splitters")) {
    more.insert(QStringLiteral("splitter_ratio"), state.expression(QStringLiteral("wheel_splitter_ratio")));
  }
  addPart(def, wheel,
          partOf(state, wheel, {"inlet_diameter", "inlet_width", "outlet_width", "inlet_angle", "outlet_angle",
                                "blade_thickness", "back_plate"}),
          more, true);
  if (!housed(state)) {
    return;
  }
  QJsonObject back = has(state, "motor_hole") ? partOf(state, scroll, {"motor_hole_diameter"}) : QJsonObject();
  if (state.checked(kBothInlets)) {
    back.insert(kBothInlets, true);
  }
  addPart(def, scroll,
          partOf(state, scroll, {"tongue_gap", "growth", "outlet_width", "outlet_height", "outlet_length",
                                 "outlet_angle", "wall", "floor_gap", "inlet_diameter"}),
          back, true);
  addPart(def, QStringLiteral("ears"), partOf(state, QStringLiteral("ears"), {"count", "hole_diameter"}), {},
          has(state, "ears"));
}

// The bodies a fan of this type can have: the row, the model's name.
struct Body {
  const char* key;
  const char* name;
};
const Body kBodies[] = {{"make_rotor", "rotor"}, {"make_housing", "housing"}, {"make_lid", "lid"}};

bool canHave(const CommandState& state, const Body& body) {
  const QLatin1String name(body.name);
  return name == QLatin1String("rotor") ||
         (housed(state) && (name == QLatin1String("housing") || isKind(state, kBlower)));
}

Built buildFan(const CommandState& state, const CommandContext& model, const PlacePanel& place) {
  Built result;
  QJsonObject def{{kType, QStringLiteral("fan")}, {kKind, state.choice(kKind)}};
  if (!addPlace(def, state, model, place, result)) {
    return result;
  }
  for (const QString& key : {kStartAngle, kDiameter, QStringLiteral("count")}) {
    def.insert(key, state.expression(key));
  }
  if (state.choice(kRotation) == kCounterclockwise) {
    def.insert(kRotation, kCounterclockwise);
  }
  def.insert(kHub, hubOf(state));
  const QString bore = QStringLiteral("bore");
  const QString screws = QStringLiteral("screws");
  addPart(def, bore, partOf(state, bore, {"diameter"}),
          has(state, "flat") ? partOf(state, bore, {"across_flat"}) : QJsonObject(), has(state, "bore"));
  addPart(def, screws, partOf(state, screws, {"count", "circle_diameter", "diameter"}), {}, has(state, "screws"));
  if (bladed(state)) {
    if (!addBlades(def, state, result)) {
      return result;
    }
    if (!bladeProfileTaken(state)) {
      def.remove(kProfile);
      def.remove(QStringLiteral("trailing_edge"));
    }
    if (has(state, "uneven_spacing")) {
      def.insert(QStringLiteral("spacing_angle"), state.expression(QStringLiteral("spacing_angle")));
    }
    if (has(state, "blend")) {
      def.insert(QStringLiteral("blend_radius"), state.expression(QStringLiteral("blend_radius")));
    }
    if (has(state, "ring")) {
      def.insert(kTip, QJsonObject{{kType, kCylindrical}});
      def.insert(QStringLiteral("ring"), partOf(state, QStringLiteral("ring"), {"width", "thickness"}));
    }
    if (housed(state)) {
      def.insert(QStringLiteral("tip_gap"), state.expression(QStringLiteral("tip_gap")));
      if (isKind(state, kAxial)) {
        addAxialHousing(def, state);
      } else {
        addDuct(def, state);
      }
    }
  } else {
    addWheel(def, state);
  }
  QJsonArray left;
  for (const Body& body : kBodies) {
    if (canHave(state, body) && !state.checked(QString::fromLatin1(body.key))) {
      left.append(QString::fromLatin1(body.name));
    }
  }
  if (!left.isEmpty()) {
    def.insert(QStringLiteral("leave_out"), left);
  }
  def.insert(kOperation, state.choice(kOperation));
  result.def = def;
  return result;
}

// ---- Opening a fan ----

QJsonValue atSlot(const QJsonObject& feature, const QString& slot) {
  const QStringList names = slot.split(QLatin1Char('.'));
  return names.size() == 1 ? feature.value(slot) : feature.value(names.first()).toObject().value(names.last());
}

void loadFan(const QJsonObject& feature, CommandState& state, const CommandContext& model, const PlacePanel& place) {
  const QString uid = feature.value(QStringLiteral("uid")).toString();
  loadPlace(feature, state, model, place);
  loadValue(state, kStartAngle, feature.value(kStartAngle), feature, model);
  state.setChoice(kKind, feature.value(kKind).toString(kAxial));
  state.setChoice(kRotation, feature.value(kRotation).toString(kClockwise));
  state.setChoice(kOperation, feature.value(kOperation).toString(kNewBody));

  const QJsonObject hub = feature.value(kHub).toObject();
  state.setChoice(kHub, hub.value(kType).toString(kPlain));
  state.setChoice(kOpen, hub.value(QStringLiteral("open")).toString(kBack));
  state.setChoice(kNose, hub.value(QStringLiteral("nose")).toString(kElliptical));
  state.setChoice(kMountSide,
                  feature.value(QStringLiteral("mount")).toObject().value(QStringLiteral("side")).toString(kBack));
  state.setChecked(kBothInlets, feature.value(QStringLiteral("scroll")).toObject().value(kBothInlets).toBool());
  for (const Part& part : kParts) {
    state.setChecked(checkOf(part), part.slot != nullptr && !atSlot(feature, QString::fromLatin1(part.slot)).isUndefined());
  }
  state.setChecked(kHousing, feature.contains(QStringLiteral("frame")) || feature.contains(QStringLiteral("duct")) ||
                                 feature.contains(QStringLiteral("scroll")));
  const QJsonArray left = feature.value(QStringLiteral("leave_out")).toArray();
  for (const Body& body : kBodies) {
    state.setChecked(QString::fromLatin1(body.key), !left.contains(QString::fromLatin1(body.name)));
  }

  const auto load = [&](const Value& value) {
    const QString slot = QString::fromLatin1(value.slot);
    const QJsonValue stored = atSlot(feature, slot);
    if (stored.isUndefined() || stored.isNull()) {
      return;
    }
    const QString key = keyOf(slot);
    if (value.kind == ValueKind::Unitless) {
      loadCount(state, key, stored, feature, model);
    } else if (value.kind == ValueKind::Ratio) {
      loadRatio(state, key, stored, uid, model);
    } else {
      loadValue(state, key, stored, feature, model);
    }
    state.setExpression(key, state.text(key));
  };
  // What a fan of this size begins with, for the parts it does not have and
  // to tell the values that were given from those the size gave; then its own.
  for (const QString& slot : {sizeSlot(state), QStringLiteral("wheel.outlet_angle")}) {
    if (const Value* value = valueAt(slot)) {
      load(*value);
    }
  }
  state.setChoice(kBlades, bladesOf(valueOf(state.text(kOutletAngle), valueAt(QStringLiteral("wheel.outlet_angle")), model)));
  fillIn(state, model, Fill::Loaded);
  for (const Value& value : kValues) {
    load(value);
  }
  if (bladed(state)) {
    QJsonObject blades = feature;
    if (!blades.contains(kTip)) {
      blades.insert(kTip, QJsonObject{{kType, kCylindrical}});
    }
    replaceBlades(blades, state, model);
  }
  const QString side = state.text(kFrameSize);
  const bool standard = std::any_of(kFrames.begin(), kFrames.end(), [&side](const QPair<QString, QString>& frame) {
    return sameText(frame.first, side);
  });
  state.setChoice(kStandard, standard ? QString(side).replace(QRegularExpression(QStringLiteral("\\s*mm$")), QStringLiteral(" mm"))
                                      : kCustom);
}

// ---- The preview in the view ----

double reported(const CommandState& state, const char* key) {
  return state.object(kReport).value(QLatin1String(key)).toDouble(std::numeric_limits<double>::quiet_NaN());
}

std::vector<PreviewMarker> fanMarkers(const CommandState& state, const std::optional<gp_Trsf>& seen) {
  const QJsonObject fan = state.object(kReport);
  if (fan.isEmpty()) {
    return {};
  }
  // The blade's rotation and its leading edge.
  std::vector<PreviewMarker> markers = bladeMarkers(state, seen, false);
  const auto add = [&](const QString& caption, gp_Pnt point, gp_Vec way) {
    if (seen) {
      point.Transform(*seen);
      way.Transform(*seen);
    }
    if (way.Magnitude() < 0.5) {
      return;
    }
    PreviewMarker marker;
    marker.label = caption;
    marker.point = point;
    marker.direction = gp_Dir(way);
    marker.captioned = true;
    markers.push_back(std::move(marker));
  };
  const auto at = [&fan](const char* key) { return fan.value(QLatin1String(key)); };
  if (at("flow").isArray()) {
    const QJsonValue outlet = at("scroll").toObject().value(QStringLiteral("outlet"));
    add(QObject::tr("Air Flow"), pointOf(outlet.isArray() ? outlet : at("back")), vectorOf(at("flow")));
  }
  if (!bladed(state)) {
    add(QObject::tr("Rotation"),
        pointOf(at("center")).Translated(vectorOf(at("blade_direction")) * (0.5 * reported(state, "diameter"))),
        vectorOf(at("motion")));
  }
  return markers;
}

// "0°, 47.2°, 103°" of the blades from the first one.
InputNote anglesNote(const CommandState& state) {
  InputNote note;
  QStringList angles;
  for (const QJsonValue& angle : state.object(kReport).value(QStringLiteral("blade_angles_deg")).toArray()) {
    angles << QStringLiteral("%1\u00b0").arg(number(std::round(angle.toDouble() * 10.0) / 10.0));
  }
  if (!angles.isEmpty()) {
    note.text = QObject::tr("The blades stand at %1.").arg(angles.join(QStringLiteral(", ")));
  }
  return note;
}

InputNote tellNote(const CommandState& state) {
  InputNote note;
  QStringList said;
  for (const QJsonValue& each : state.object(kReport).value(QStringLiteral("notes")).toArray()) {
    said << modelMessage(userText(each.toString()));
  }
  note.notice = said.join(QLatin1Char('\n'));
  note.noticeLevel = NoticeLevel::Information;
  return note;
}

// ---- The panel's rows ----

InputDef valueRow(const char* slot) {
  const QString name = QString::fromLatin1(slot);
  const Value* value = valueAt(name);
  Q_ASSERT(value != nullptr);
  InputDef row = valueInput(keyOf(name), QObject::tr(value->label), value->kind, QString());
  row.withTooltip(QObject::tr(value->tooltip)).withoutMakeDefault();
  if (value->kind == ValueKind::Unitless) {
    row.withStepMinimum(1.0);
  } else if (value->kind != ValueKind::Angle) {
    row.withStepMinimum(0.0, value->aboveZero);
  }
  return row;
}

QVector<InputDef> valueRows(std::initializer_list<const char*> names, const Shown& shown) {
  QVector<InputDef> rows;
  for (const char* slot : names) {
    rows.append(valueRow(slot).withVisible(shown));
  }
  return rows;
}

// A part's check and the values it brings.
QVector<InputDef> partRows(const char* option, const QString& label, const QString& tooltip, const Shown& offered,
                           std::initializer_list<const char*> values) {
  QVector<InputDef> rows{
      checkInput(QString::fromLatin1(option), label).withTooltip(tooltip).withoutMakeDefault().withVisible(offered)};
  rows += valueRows(values, whileHas(option));
  return rows;
}

using HandleOf = std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&)>;
enum class Along { X, Y, Shaft };

HandleOf sizeHandle(const PlacePanel& place, Along along) {
  return [=](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
    const auto frame = placeFrame(state, model, place);
    if (!frame) {
      return std::nullopt;
    }
    Manipulator m = arrow(frame->origin, along == Along::X   ? frame->x
                                         : along == Along::Y ? frame->y
                                                             : frame->normal);
    // From the middle; a blower's wheel stands on the plane.
    m.factor = along == Along::Shaft && isKind(state, kBlower) ? 1.0 : 0.5;
    m.valueBox = true;
    m.boxAtTip = true;
    return m;
  };
}

QVector<InputDef> sizeRows(const PlacePanel& place) {
  const Shown framed = [](const CommandState& state) { return isKind(state, kAxial) && housed(state); };
  const Shown uneven = whileHas("uneven_spacing");
  return {
      checkInput(kHousing, QObject::tr("Housing"), true)
          .withHeading(QObject::tr("Size"))
          .withLabel([](const CommandState& state) {
            return isKind(state, kAxial)    ? QObject::tr("Frame")
                   : isKind(state, kDucted) ? QObject::tr("Duct")
                                            : QObject::tr("Spiral Housing");
          })
          .withTooltip(QObject::tr("What the rotor turns in; without it the rotor is made alone"))
          .withoutMakeDefault()
          .withOnChange(sizeChanged),
      choiceInput(kStandard, QObject::tr("Frame Size"), kFrames, QStringLiteral("120 mm"))
          .withTooltip(QObject::tr("The side of a standard square frame, whose hole spacing is filled in, or a size of your own"))
          .withoutMakeDefault()
          .withVisible(framed)
          .withOnChange(frameChosen),
      valueRow("frame.size")
          .withVisible([framed](const CommandState& state) {
            return framed(state) && state.choice(kStandard) == kCustom;
          })
          .withManipulator(sizeHandle(place, Along::Y))
          .withOnChange(sizeChanged),
      valueRow("diameter")
          .withLabel([](const CommandState& state) {
            return isKind(state, kBlower) ? QObject::tr("Wheel Diameter") : QObject::tr("Rotor Diameter");
          })
          .withManipulator(sizeHandle(place, Along::X))
          .withOnChange([](CommandState& state, const CommandContext& context) {
            if (sizeSlot(state) == kDiameter) {
              sizeChanged(state, context);
            }
          }),
      noteInput(QStringLiteral("size_note"), waitingNote, nullptr).withVisible([](const CommandState& state) {
        return !state.object(kWaiting).isEmpty();
      }),
      valueRow("tip_gap").withVisible([](const CommandState& state) { return bladed(state) && housed(state); }),
      valueRow("count"),
      choiceInput(kRotation, QObject::tr("Rotation"),
                  {{kClockwise, QStringLiteral("Clockwise")}, {kCounterclockwise, QStringLiteral("Counterclockwise")}},
                  kClockwise)
          .withTooltip(QObject::tr("Seen from behind, looking to where the air comes from; the other one mirrors the blades")),
      valueInput(kStartAngle, QObject::tr("Start Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("Turns the first blade about the shaft; the housing stays")),
      checkInput(QStringLiteral("uneven_spacing"), QObject::tr("Uneven Spacing"))
          .withTooltip(QObject::tr("Blades at unequal angles, balanced about the shaft: the tone spreads over several pitches"))
          .withVisible(bladed),
      valueRow("spacing_angle").withVisible(uneven),
      noteInput(QStringLiteral("angles_note"), anglesNote, nullptr).withVisible(uneven),
  };
}

QVector<InputDef> hubRows(const PlacePanel& place) {
  const auto kind = [](const QString& wanted) -> Shown {
    return [wanted](const CommandState& state) { return state.choice(kHub) == wanted; };
  };
  const Shown solid = [](const CommandState& state) { return state.choice(kHub) != kCup; };
  const Shown always = [](const CommandState&) { return true; };
  QVector<InputDef> rows{
      choiceInput(kHub, QObject::tr("Hub"),
                  {{kPlain, QStringLiteral("Plain")}, {kCup, QStringLiteral("Motor Cup")}, {kSpinner, QStringLiteral("Spinner")}},
                  kCup)
          .withHeading(QObject::tr("Hub"))
          .withTooltip(QObject::tr("A cylinder, a cup over the motor open to one side, or a cylinder with a nose in front"))
          .withoutMakeDefault()
          .withOnChange(sizeChanged)};
  rows += valueRows({"hub.diameter", "hub.length"}, solid);
  rows.last().withManipulator(sizeHandle(place, Along::Shaft));
  rows += valueRows({"hub.inner_diameter", "hub.depth", "hub.wall"}, kind(kCup));
  rows.append(choiceInput(kOpen, QObject::tr("Open To"), kSides, kBack)
                  .withTooltip(QObject::tr("The side the motor goes in from; the air comes from the front"))
                  .withVisible(kind(kCup)));
  rows += valueRows({"hub.nose_length"}, kind(kSpinner));
  rows.append(choiceInput(kNose, QObject::tr("Spinner Shape"),
                          {{kElliptical, QStringLiteral("Elliptical")},
                           {QStringLiteral("parabolic"), QStringLiteral("Parabolic")},
                           {QStringLiteral("conical"), QStringLiteral("Conical")}},
                          kElliptical)
                  .withTooltip(QObject::tr("The nose's outline from the hub to its point"))
                  .withVisible(kind(kSpinner)));
  rows += partRows("bore", QObject::tr("Shaft Bore"), QObject::tr("A hole through the hub along the shaft"), always,
                   {"bore.diameter"});
  rows += partRows("flat", QObject::tr("D-Shaft Flat"), QObject::tr("A flat side in the bore for a D-shaped shaft"),
                   whileHas("bore"), {"bore.across_flat"});
  rows += partRows("screws", QObject::tr("Screw Holes"), QObject::tr("Holes for the motor's screws round the shaft"),
                   always, {"screws.count", "screws.circle_diameter", "screws.diameter"});
  return rows;
}

QVector<InputDef> bladeEndRows() {
  QVector<InputDef> rows = partRows("ring", QObject::tr("Tip Ring"),
                                    QObject::tr("A ring that joins the blades' tips and turns with them"), bladed,
                                    {"ring.width", "ring.thickness"});
  rows.front().withHeading(QObject::tr("Ring and blend"));
  rows += partRows("blend", QObject::tr("Hub Blend"), QObject::tr("Rounds the edges between the hub and the blades"),
                   bladed, {"blend_radius"});
  return rows;
}

QVector<InputDef> wheelRows() {
  const Shown blower = [](const CommandState& state) { return isKind(state, kBlower); };
  QVector<InputDef> rows{
      choiceInput(kBlades, QObject::tr("Curved"),
                  {{kBackward, QStringLiteral("Backward")}, {kStraight, QStringLiteral("Straight")}, {kForward, QStringLiteral("Forward")}},
                  kBackward)
          .withHeading(QObject::tr("Wheel"))
          .withTooltip(QObject::tr("Which way the blades leave the wheel; fills in their angles, the widths and the "
                                   "number of blades"))
          .withoutMakeDefault()
          .withVisible(blower)
          .withOnChange(bladesChosen)};
  rows += valueRows({"wheel.inlet_diameter", "wheel.inlet_width", "wheel.outlet_width", "wheel.inlet_angle",
                     "wheel.outlet_angle", "wheel.blade_thickness", "wheel.back_plate"},
                    blower);
  for (InputDef& row : rows) {
    if (row.id == kOutletAngle) {
      row.withOnChange([](CommandState& state, const CommandContext&) {
        if (std::isfinite(state.value(kOutletAngle))) {
          state.setChoice(kBlades, bladesOf(state.value(kOutletAngle)));
        }
      });
    }
  }
  rows += partRows("shroud", QObject::tr("Front Shroud"), QObject::tr("A ring over the blades' front edges"), blower,
                   {"wheel.shroud"});
  rows += partRows("splitters", QObject::tr("Splitter Blades"), QObject::tr("A shorter blade between every two"),
                   blower, {"wheel.splitter_ratio"});
  return rows;
}

QVector<InputDef> frameRows() {
  const Shown framed = [](const CommandState& state) { return isKind(state, kAxial) && housed(state); };
  QVector<InputDef> rows = valueRows({"frame.depth", "frame.inset"}, framed);
  rows.front().withHeading(QObject::tr("Frame"));
  rows += partRows("holes", QObject::tr("Screw Holes in Frame"), QObject::tr("Four holes through the frame's corners"),
                   framed, {"frame.hole_spacing", "frame.hole_diameter"});
  rows += partRows("corners", QObject::tr("Round Corners"), QObject::tr("Rounds the frame's four corners"), framed,
                   {"frame.corner_radius"});
  rows += partRows("inlet", QObject::tr("Round Inlet"), QObject::tr("Rounds the edge the air comes in over"), framed,
                   {"frame.inlet_radius"});
  QVector<InputDef> mount = partRows("mount", QObject::tr("Motor Mount"),
                                     QObject::tr("A disk for the motor, held in the frame by struts"), framed,
                                     {"mount.diameter", "mount.thickness", "mount.struts", "mount.strut_width",
                                      "mount.strut_angle"});
  mount.front().withHeading(QObject::tr("Motor mount"));
  mount.append(choiceInput(kMountSide, QObject::tr("Mount At"), kSides, kBack)
                   .withTooltip(QObject::tr("The front is where the air comes in"))
                   .withVisible(whileHas("mount")));
  mount += partRows("mount_bore", QObject::tr("Mount Bore"), QObject::tr("A hole through the disk"), whileHas("mount"),
                    {"mount.bore_diameter"});
  return rows + mount;
}

QVector<InputDef> ductRows() {
  const Shown ducted = [](const CommandState& state) { return isKind(state, kDucted) && housed(state); };
  QVector<InputDef> rows = valueRows({"duct.wall", "duct.front", "duct.length"}, ducted);
  rows.front().withHeading(QObject::tr("Duct"));
  rows += partRows("lip", QObject::tr("Inlet Lip"), QObject::tr("Rounds the edge the air comes in over"), ducted,
                   {"duct.lip_radius"});
  rows += partRows("nozzle", QObject::tr("Outlet Nozzle"), QObject::tr("The duct's end narrows or widens to the outlet"),
                   ducted, {"nozzle.length", "nozzle.area_ratio"});
  QVector<InputDef> stator = partRows(
      "stator", QObject::tr("Stator"),
      QObject::tr("Blades that stand behind the rotor, take the twist out of the air and hold the motor housing"), ducted,
      {"stator.count"});
  stator.front().withHeading(QObject::tr("Stator and motor"));
  stator.append(noteInput(QStringLiteral("fan_note"), tellNote, nullptr).withVisible([](const CommandState& state) {
    return !state.object(kReport).value(QStringLiteral("notes")).toArray().isEmpty();
  }));
  stator += valueRows({"stator.chord", "stator.thickness", "stator.camber_ratio", "stator.hub_angle",
                       "stator.tip_angle", "stator.gap", "stator.housing_diameter", "stator.housing_length"},
                      whileHas("stator"));
  stator += partRows("tail", QObject::tr("Tail Cone"), QObject::tr("Behind the motor housing"), whileHas("stator"),
                     {"stator.tail_length"});
  stator += partRows("motor", QObject::tr("Room for Motor"), QObject::tr("In the motor housing, open to the rotor"),
                     whileHas("stator"), {"stator.motor_diameter", "stator.motor_length"});
  stator += partRows("wires", QObject::tr("Wire Gap"),
                     QObject::tr("An opening for the motor's wires through its housing and the duct"), whileHas("stator"),
                     {"wires.width", "wires.length"});
  return rows + stator;
}

QVector<InputDef> scrollRows() {
  const Shown scroll = [](const CommandState& state) { return isKind(state, kBlower) && housed(state); };
  QVector<InputDef> rows = valueRows({"scroll.tongue_gap", "scroll.growth", "scroll.outlet_width",
                                      "scroll.outlet_height", "scroll.outlet_length", "scroll.outlet_angle",
                                      "scroll.wall", "scroll.floor_gap", "scroll.inlet_diameter"},
                                     scroll);
  rows.front().withHeading(QObject::tr("Spiral housing"));
  rows.append(checkInput(kBothInlets, QObject::tr("Inlet in Back Too"))
                  .withTooltip(QObject::tr("A hole as large in the housing's back"))
                  .withVisible(scroll));
  rows += partRows("motor_hole", QObject::tr("Motor Hole"), QObject::tr("In the back, for the motor or its shaft"),
                   [scroll](const CommandState& state) { return scroll(state) && !state.checked(kBothInlets); },
                   {"scroll.motor_hole_diameter"});
  rows += partRows("ears", QObject::tr("Mounting Ears"), QObject::tr("Round the spiral and its lid, a screw hole in each"),
                   scroll, {"ears.count", "ears.hole_diameter"});
  return rows;
}

QVector<InputDef> bodyRows() {
  const auto could = [](std::size_t index) -> Shown {
    return [index](const CommandState& state) { return canHave(state, kBodies[index]); };
  };
  const QString tip = QObject::tr("Off: this body is not made; the others stay as they are");
  return {
      checkInput(QStringLiteral("make_rotor"), QObject::tr("Make Rotor"), true)
          .withHeading(QObject::tr("Bodies"))
          .withTooltip(tip)
          .withVisible(could(0)),
      checkInput(QStringLiteral("make_housing"), QObject::tr("Make Housing"), true)
          .withTooltip(tip)
          .withVisible(could(1)),
      checkInput(QStringLiteral("make_lid"), QObject::tr("Make Lid"), true).withTooltip(tip).withVisible(could(2)),
      choiceInput(kOperation, QObject::tr("Operation"),
                  {{kNewBody, QStringLiteral("New Body")}, {QStringLiteral("new_component"), QStringLiteral("New Component")}},
                  kNewBody)
          .withTooltip(QObject::tr("The rotor and its housing as bodies here, or in a component of their own")),
  };
}

} // namespace

CommandDef fanCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.fan");
  def.name = QObject::tr("Fan");
  def.icon = QStringLiteral("fan");
  def.featureType = QStringLiteral("fan");
  def.tooltip = QObject::tr("An axial fan in its frame, a ducted fan or a blower, from its type and size");
  def.keywords = {QStringLiteral("blower"),  QStringLiteral("ventilator"), QStringLiteral("ducted"),
                  QStringLiteral("edf"),     QStringLiteral("impeller"),   QStringLiteral("rotor"),
                  QStringLiteral("cooling"), QStringLiteral("blade"),      QStringLiteral("scroll"),
                  QStringLiteral("stator"),  QStringLiteral("centrifugal")};
  const PlacePanel place = fanPlace();
  // Where the view shows the component the fan is in: asked with each
  // definition, for the lines and the markers of its preview.
  const auto seen = std::make_shared<std::optional<gp_Trsf>>();

  def.inputs = {choiceInput(kKind, QObject::tr("Type"), kKinds, kAxial)
                    .withTooltip(QObject::tr("Air along the shaft in a frame or a duct, or out of a spiral housing; fills in "
                                             "such a fan's values"))
                    .withoutMakeDefault()
                    .withOnChange(typeChanged)};
  def.inputs += placeInputs(place);
  def.handlesSeenAt = [](const CommandState& state, const CommandContext& model) { return placeSeenAt(state, model); };
  def.inputs += sizeRows(place);
  def.inputs += hubRows(place);
  BladePanel blades{QStringLiteral("Same as Blade"), kCylindrical, bladed};
  blades.profileWhenTaken = true;
  blades.tipShown = [](const CommandState& state) { return !state.checked(QStringLiteral("ring")); };
  def.inputs += bladeRows(blades, context);
  def.inputs += bladeEndRows();
  def.inputs += wheelRows();
  def.inputs += frameRows();
  def.inputs += ductRows();
  def.inputs += scrollRows();
  def.inputs += bodyRows();

  def.init = [place](CommandState& state, const CommandContext& model) {
    initPlace(state, model, place);
    fillIn(state, model, Fill::Type);
  };

  def.build = [place, seen](const CommandState& state, const CommandContext& model) {
    try {
      *seen = placeSeenAt(state, model);
    } catch (const std::exception&) {
      seen->reset();
    }
    return buildFan(state, model, place);
  };

  // The fan the preview found, for the notes and the view.
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    const bool blade = takeBlade(report.value(QStringLiteral("propeller")).toObject(), state);
    const QJsonObject fan = report.value(QStringLiteral("fan")).toObject();
    if (fan == state.object(kReport)) {
      return blade;
    }
    state.setObject(kReport, fan);
    return true;
  };
  def.viewZones = [seen](const CommandState& state, const CommandContext&) { return bladeZones(state, *seen); };
  def.previewMarkersIn = [seen](const QJsonObject&, const CommandState& state) { return fanMarkers(state, *seen); };
  def.note = [](const CommandState& state, const CommandContext&) {
    return state.choice(kRotation) == kCounterclockwise
               ? QObject::tr("Seen from behind, looking to where the air comes from, it turns counterclockwise.")
               : QObject::tr("Seen from behind, looking to where the air comes from, it turns clockwise.");
  };

  def.load = [place](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    loadFan(feature, state, model, place);
  };
  // As a propeller's: a placement or a profile the panel has no rows for.
  def.canEdit = [&context](const QJsonObject& feature) {
    return placeShowable(feature, context) && bladesShowable(feature);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added fan (%1), %2 blades, diameter %3, %4, %5, hub %6")
        .arg(label(kKinds, state.choice(kKind)), number(state.value(QStringLiteral("count"))),
             number(state.value(kDiameter)), state.choice(kRotation),
             housed(state) ? QStringLiteral("in its housing") : QStringLiteral("rotor alone"), state.choice(kHub));
  };
  return def;
}

} // namespace mitcad::cmd
