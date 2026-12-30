// SPDX-License-Identifier: MIT
#include "WingSections.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <exception>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QKeyCombination>
#include <QObject>
#include <QPair>
#include <QRegularExpression>
#include <QSet>
#include <QStringList>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/UserText.hpp"
#include "AirfoilInputs.hpp"
#include "OperationFields.hpp"

// The panel shows a choice's labels translated in the context Choice.
[[maybe_unused]] static const char* const kWingChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Same as Previous Station"),
    QT_TRANSLATE_NOOP("Choice", "Same as Root"),
    QT_TRANSLATE_NOOP("Choice", "Own Profile"),
    QT_TRANSLATE_NOOP("Choice", "Choose a Station…"),
    QT_TRANSLATE_NOOP("Choice", "Quarter Chord"),
    QT_TRANSLATE_NOOP("Choice", "Leading Edge"),
    QT_TRANSLATE_NOOP("Choice", "Mid Chord"),
    QT_TRANSLATE_NOOP("Choice", "Trailing Edge"),
    QT_TRANSLATE_NOOP("Choice", "Custom Share"),
    QT_TRANSLATE_NOOP("Choice", "None"),
    QT_TRANSLATE_NOOP("Choice", "Custom"),
    QT_TRANSLATE_NOOP("Choice", "Linear"),
    QT_TRANSLATE_NOOP("Choice", "Twist"),
    QT_TRANSLATE_NOOP("Choice", "Incidence"),
    QT_TRANSLATE_NOOP("Choice", "Flat"),
    QT_TRANSLATE_NOOP("Choice", "Beveled"),
    QT_TRANSLATE_NOOP("Choice", "Rounded"),
    QT_TRANSLATE_NOOP("Choice", "Elliptical"),
    QT_TRANSLATE_NOOP("Choice", "Raked"),
    QT_TRANSLATE_NOOP("Choice", "Pointed"),
    QT_TRANSLATE_NOOP("Choice", "Guided"),
    QT_TRANSLATE_NOOP("Choice", "Winglet"),
    QT_TRANSLATE_NOOP("Choice", "Same as Last Station"),
    QT_TRANSLATE_NOOP("Choice", "Sketch Profile"),
    QT_TRANSLATE_NOOP("Choice", "Break"),
    QT_TRANSLATE_NOOP("Choice", "Tangent"),
    QT_TRANSLATE_NOOP("Choice", "Smooth"),
    QT_TRANSLATE_NOOP("Choice", "Half Wing"),
    QT_TRANSLATE_NOOP("Choice", "Mirrored Half"),
    QT_TRANSLATE_NOOP("Choice", "Both Halves"),
    QT_TRANSLATE_NOOP("Choice", "One Body"),
    QT_TRANSLATE_NOOP("Choice", "Body per Half"),
    QT_TRANSLATE_NOOP("Choice", "Body per Panel"),
};

namespace mitcad::cmd {
namespace {

using Choices = QVector<QPair<QString, QString>>;

// The fields of a wing of one panel; its first section keeps them.
const QString kSpan = QStringLiteral("span");
const QString kRootChord = QStringLiteral("root_chord");
const QString kTipChord = QStringLiteral("tip_chord");
const QString kSweep = QStringLiteral("sweep_angle");
const QString kDihedral = QStringLiteral("dihedral_angle");
const QString kIncidence = QStringLiteral("incidence_angle");
const QString kTwist = QStringLiteral("twist_angle");
const QString kTwistAxis = QStringLiteral("twist_axis_ratio");
const QString kTipShape = QStringLiteral("tip_shape");
const QString kPrevious = QStringLiteral("previous");
const QString kAsRoot = QStringLiteral("as_root");
const QString kOwn = QStringLiteral("own");
const QString kRootPrefix = QStringLiteral("root_");
const QString kTipPrefix = QStringLiteral("tip_");
const QString kStationPrefix = QStringLiteral("station_");
const QString kProfile = QStringLiteral("profile");
const QString kRootProfile = QStringLiteral("root_profile");
const QString kTipProfile = QStringLiteral("tip_profile");
const QString kEdge = QStringLiteral("trailing_edge");
const QString kRoot = QStringLiteral("root");

// The list of sections and what a section has beside them.
const QString kSections = QStringLiteral("sections");
const QString kSectionId = QStringLiteral("section_id"); // hidden, "p2"
const QString kSectionName = QStringLiteral("section_name");
const QString kStationName = QStringLiteral("station_name");
const QString kChordAsBefore = QStringLiteral("chord_as_before");
const QString kReference = QStringLiteral("sweep_reference");
const QString kReferenceRatio = QStringLiteral("sweep_reference_ratio");
const QString kDriver = QStringLiteral("angle_driver");
const QString kStationIncidence = QStringLiteral("station_incidence_angle");
const QString kStationAxis = QStringLiteral("station_twist_axis_ratio");
const QString kOwnEdge = QStringLiteral("own_trailing_edge");
const QString kDistribution = QStringLiteral("chord_distribution");
const QString kLinear = QStringLiteral("linear");
const QString kElliptical = QStringLiteral("elliptical");
// Where on the arc the section's ends are, which a split writes; the hidden
// check: the section has them.
const QString kArcStart = QStringLiteral("chord_arc_start");
const QString kArcEnd = QStringLiteral("chord_arc_end");
const QString kArcKept = QStringLiteral("chord_arc_kept");
const QString kSplitAt = QStringLiteral("split_at");
const QString kActions = QStringLiteral("section_actions");
const QString kAddSection = QStringLiteral("add_section");
const QString kCopyProfile = QStringLiteral("copy_profile");
const QString kRootName = QStringLiteral("root_name");
// Hidden: the panel shows sections; why the model refused the last edit.
const QString kDetailed = QStringLiteral("wing_sections_shown");
const QString kRefusal = QStringLiteral("wing_sections_refusal");

const QString kQuarter = QStringLiteral("quarter");
const QString kLeading = QStringLiteral("leading");
const QString kTrailing = QStringLiteral("trailing");
const QString kCustom = QStringLiteral("custom");

const QString kWingtip = QStringLiteral("wingtip");
const QString kWingtipPrefix = QStringLiteral("wingtip_");
const QString kSeparateTip = QStringLiteral("wingtip_separate_body");
const QString kFlat = QStringLiteral("flat");
const QString kAlignment = QStringLiteral("wingtip_alignment");
const QString kAlignmentRatio = QStringLiteral("wingtip_alignment_ratio");
const QString kNone = QStringLiteral("none");
const QString kGuided = QStringLiteral("guided");
const QString kWinglet = QStringLiteral("winglet");
// Beside a guide's picks: the path as the definition has it, or why the
// picks are none.
const QString kGuidePath = QStringLiteral("_path");
const QString kGuideError = QStringLiteral("error");
const QString kEndShape = QStringLiteral("wingtip_end_shape");
const QString kEndSketch = QStringLiteral("wingtip_sketch_profile");
const QString kEndPrefix = QStringLiteral("wingtip_end_");
const QString kDrawn = QStringLiteral("sketch");
const QString kTransition = QStringLiteral("transition");
const QString kBreak = QStringLiteral("break");
const QString kSymmetry = QStringLiteral("symmetry");
const QString kHalf = QStringLiteral("half");
const QString kBoth = QStringLiteral("both");
const QString kBodies = QStringLiteral("wing_bodies");
const QString kJoined = QStringLiteral("joined");
const QString kHalves = QStringLiteral("halves");
const QString kPanels = QStringLiteral("panels");

QString choiceLabel(const char* text) { return QCoreApplication::translate("Choice", text); }

// The root's rows of a wing with sections stand in the root's own group:
// they edit the same values as a single panel's under Size and Angles,
// which are hidden then. What is typed goes on to those, which the
// definition and the handles read.
const QVector<QPair<QString, QString>>& rootTwins() {
  static const QVector<QPair<QString, QString>> twins = {
      {QStringLiteral("root_station_chord"), kRootChord},
      {QStringLiteral("root_station_incidence"), kIncidence},
      {QStringLiteral("root_twist_axis_ratio"), kTwistAxis},
      {QStringLiteral("root_trailing_edge"), kEdge},
      {QStringLiteral("root_trailing_edge_thickness"), QStringLiteral("trailing_edge_thickness")},
  };
  return twins;
}

void copyInput(CommandState& state, const QString& from, const QString& to) {
  state.copyInputs(state, from, to, [](const QString& rest) { return rest.isEmpty(); });
}

void rootRowsTyped(CommandState& state, const CommandContext&) {
  for (const auto& [shown, kept] : rootTwins()) {
    copyInput(state, shown, kept);
  }
}

void fillRootRows(CommandState& state) {
  for (const auto& [shown, kept] : rootTwins()) {
    copyInput(state, kept, shown);
  }
}

bool single(const CommandState& state) { return !wingHasSections(state); }
bool ownTip(const CommandState& state) { return state.choice(kTipShape) == kOwn; }
bool hasArc(const CommandState& state) { return state.choice(kDistribution) == kElliptical; }
bool makesBodies(const CommandState& state) {
  const QString operation = state.choice(QStringLiteral("operation"));
  return operation.isEmpty() || operationMakesBodies(operation);
}

// The number of an id "p2".
int numberOf(const QString& id) { return id.mid(1).toInt(); }

// A section's mark, the number of its id: in the table's first column, in
// its dot in the view, and in the name it has until it gets one of its own.
QString markText(const CommandState& row) { return QString::number(numberOf(row.text(kSectionId))); }

QString panelText(const CommandState& row) {
  const QString name = row.text(kSectionName).trimmed();
  return name.isEmpty() ? QObject::tr("Panel %1").arg(numberOf(row.text(kSectionId))) : name;
}

QString stationText(const CommandState& row) {
  const QString name = row.text(kStationName).trimmed();
  return name.isEmpty() ? QObject::tr("Station %1").arg(numberOf(row.text(kSectionId))) : name;
}

QString rootText(const CommandState& state) {
  const QString name = state.text(kRootName).trimmed();
  return name.isEmpty() ? QObject::tr("Root") : name;
}

// A length for a field's placeholder, in the design's unit.
QString designLength(double millimetres, const CommandContext& context) {
  QString text = QString::number(millimetres / context.unitMillimetres(), 'f', 3);
  while (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.'))) {
    const bool point = text.endsWith(QLatin1Char('.'));
    text.chop(1);
    if (point) {
      break;
    }
  }
  return text + QChar(0x00a0) + context.lengthUnit();
}

// ---- The wingtip's values ----

struct TipValue {
  QString id; // the definition's field; its row's id after `wingtip_`
  const char* label = "";
  const char* tooltip = "";
  ValueKind kind = ValueKind::Length;
  QStringList types; // those that have it
  QString row{};     // its row's id after `wingtip_` where that is another

  QString key() const { return kWingtipPrefix + (row.isEmpty() ? id : row); }
};

const std::vector<TipValue>& tipValues() {
  static const QString beveled = QStringLiteral("beveled");
  static const QString rounded = QStringLiteral("rounded");
  static const QString elliptical = QStringLiteral("elliptical");
  static const QString raked = QStringLiteral("raked");
  static const QString pointed = QStringLiteral("pointed");
  static const std::vector<TipValue> values = {
      {QStringLiteral("extension"), QT_TRANSLATE_NOOP("QObject", "Extension"),
       QT_TRANSLATE_NOOP("QObject", "How far the tip goes past the last station, on top of the spans"),
       ValueKind::Length, {beveled, rounded, elliptical, raked, pointed}},
      {QStringLiteral("sweep_angle"), QT_TRANSLATE_NOOP("QObject", "Tip Sweep"),
       QT_TRANSLATE_NOOP("QObject", "Of the tip's quarter chord line; positive goes towards the trailing edge"),
       ValueKind::Angle, {raked}},
      {QStringLiteral("chord_ratio"), QT_TRANSLATE_NOOP("QObject", "End Chord"),
       QT_TRANSLATE_NOOP("QObject", "The tip's outer chord in percent of the last station's"), ValueKind::Ratio,
       {raked}},
      {QStringLiteral("termination_ratio"), QT_TRANSLATE_NOOP("QObject", "Tip Point"),
       QT_TRANSLATE_NOOP("QObject",
                         "Where on the chord the tip ends: 0\u00a0% the leading, 100\u00a0% the trailing edge"),
       ValueKind::Ratio, {elliptical, pointed}},
      {QStringLiteral("offset"), QT_TRANSLATE_NOOP("QObject", "Aft Offset"),
       QT_TRANSLATE_NOOP("QObject", "Moves the end of the tip towards the trailing edge"), ValueKind::Length,
       {elliptical, pointed}},
      {QStringLiteral("height"), QT_TRANSLATE_NOOP("QObject", "Height"),
       QT_TRANSLATE_NOOP("QObject", "Moves the end of the tip up; negative: down"), ValueKind::Length,
       {elliptical, raked, pointed}},
      {QStringLiteral("rotation_angle"), QT_TRANSLATE_NOOP("QObject", "End Angle"),
       QT_TRANSLATE_NOOP("QObject", "Beveled: positive leaves the upper edge longer; Raked: the end's twist"),
       ValueKind::Angle, {beveled, raked}},
      {QStringLiteral("leading_edge_radius"), QT_TRANSLATE_NOOP("QObject", "Leading Radius"),
       QT_TRANSLATE_NOOP("QObject", "Rounds the end's corner at the leading edge, seen from above"),
       ValueKind::Length, {raked}},
      {QStringLiteral("trailing_edge_radius"), QT_TRANSLATE_NOOP("QObject", "Trailing Radius"),
       QT_TRANSLATE_NOOP("QObject", "Rounds the end's corner at the trailing edge, seen from above"),
       ValueKind::Length, {raked}},
      // A winglet's height, sweep and chord are other things than those
      // above: with rows of their own, none goes over to it.
      {QStringLiteral("height"), QT_TRANSLATE_NOOP("QObject", "Height"),
       QT_TRANSLATE_NOOP("QObject", "Along the winglet from the last station to its tip, the bend with it"),
       ValueKind::Length, {kWinglet}, QStringLiteral("winglet_height")},
      {QStringLiteral("cant_angle"), QT_TRANSLATE_NOOP("QObject", "Cant Angle"),
       QT_TRANSLATE_NOOP("QObject", "0° goes straight on outwards, 90° up; negative: down"), ValueKind::Angle,
       {kWinglet}, QStringLiteral("winglet_cant_angle")},
      {QStringLiteral("sweep_angle"), QT_TRANSLATE_NOOP("QObject", "Winglet Sweep"),
       QT_TRANSLATE_NOOP("QObject", "Of the winglet's quarter chord line; positive goes towards the trailing edge"),
       ValueKind::Angle, {kWinglet}, QStringLiteral("winglet_sweep_angle")},
      {QStringLiteral("toe_angle"), QT_TRANSLATE_NOOP("QObject", "Toe Angle"),
       QT_TRANSLATE_NOOP("QObject", "The winglet's incidence above its bend; positive turns its leading edge to the "
                                    "wing's upper side"),
       ValueKind::Angle, {kWinglet}, QStringLiteral("winglet_toe_angle")},
      {QStringLiteral("chord"), QT_TRANSLATE_NOOP("QObject", "Winglet Tip Chord"),
       QT_TRANSLATE_NOOP("QObject", "The length of the winglet's end from the leading to the trailing edge"),
       ValueKind::Length, {kWinglet}, QStringLiteral("winglet_chord")},
      {QStringLiteral("twist_angle"), QT_TRANSLATE_NOOP("QObject", "Winglet Twist"),
       QT_TRANSLATE_NOOP("QObject", "The incidence of the winglet's end less Toe Angle"), ValueKind::Angle,
       {kWinglet}, QStringLiteral("winglet_twist_angle")},
      {QStringLiteral("junction_radius"), QT_TRANSLATE_NOOP("QObject", "Junction Radius"),
       QT_TRANSLATE_NOOP("QObject", "The smallest radius of the bend between the wing and the winglet"),
       ValueKind::Length, {kWinglet}, QStringLiteral("winglet_junction_radius")},
  };
  return values;
}

// ---- The wingtips with a profile of their own ----

bool guided(const CommandState& state) { return state.choice(kWingtip) == kGuided; }
bool winglet(const CommandState& state) { return state.choice(kWingtip) == kWinglet; }
bool hasEndProfile(const CommandState& state) { return guided(state) || winglet(state); }

// The types whose end has a point to put on a line of the last panel.
bool tipCanAlign(const CommandState& state) {
  static const QStringList types = {QStringLiteral("elliptical"), QStringLiteral("raked"), QStringLiteral("pointed")};
  return types.contains(state.choice(kWingtip));
}

// Whether the chosen wingtip has a value: Tip Point says the same thing as
// an alignment another way, so it has one of them.
bool tipHas(const TipValue& value, const CommandState& state) {
  return value.types.contains(state.choice(kWingtip)) &&
         (value.id != QLatin1String("termination_ratio") || !wingTipAligned(state));
}

// What an empty value of the wingtip is (docs/wings.md "Wingtips"); empty
// where the model works it out from the section (a rounded tip's half
// circle).
QString tipDefault(const TipValue& value, const CommandState& state, const EditedRows& rows,
                   const CommandContext& context) {
  const QString type = state.choice(kWingtip);
  if (type == kWinglet) {
    if (value.kind == ValueKind::Angle) {
      return value.id == QLatin1String("cant_angle")    ? QStringLiteral("90°")
             : value.id == QLatin1String("sweep_angle") ? QStringLiteral("30°")
                                                        : QStringLiteral("0°");
    }
    const double share = value.id == QLatin1String("height") ? 1.0 : value.id == QLatin1String("chord") ? 0.5 : 0.15;
    const double length = share * wingStations(state, rows).back().chord;
    return std::isfinite(length) ? designLength(length, context) : QString();
  }
  if (value.id == QLatin1String("extension")) {
    const double share = type == QLatin1String("beveled")   ? 0.1
                         : type == QLatin1String("pointed") ? 0.5
                         : type == QLatin1String("rounded") ? std::nan("")
                                                            : 0.25;
    const double length = share * wingStations(state, rows).back().chord;
    return std::isfinite(length) ? designLength(length, context) : QString();
  }
  if (value.kind == ValueKind::Ratio) {
    return QStringLiteral("50\u00a0%");
  }
  if (value.kind == ValueKind::Angle) {
    const bool bevel = type == QLatin1String("beveled");
    const bool sweep = value.id == QLatin1String("sweep_angle") && !wingTipAligned(state);
    return sweep ? QStringLiteral("45°") : bevel ? QStringLiteral("30°") : QStringLiteral("0°");
  }
  return designLength(0.0, context);
}

// ---- The definition ----

// One airfoil's rows into `field`.
bool addProfile(QJsonObject& def, const CommandState& state, const QString& prefix, const QString& field,
                Built& result) {
  QJsonObject rows;
  if (!addAirfoilProfile(rows, state, prefix, result)) {
    return false;
  }
  def.insert(field, rows.value(kProfile));
  return true;
}

void addName(QJsonObject& def, const QString& field, const QString& typed) {
  const QString name = typed.trimmed();
  if (!name.isEmpty()) {
    def.insert(field, name);
  }
}

// A section as the definition has it, from its row's state.
bool addSection(QJsonArray& sections, const CommandState& row, Built& result) {
  QJsonObject section{{QStringLiteral("id"), row.text(kSectionId)}};
  addName(section, QStringLiteral("name"), row.text(kSectionName));
  addName(section, QStringLiteral("station_name"), row.text(kStationName));
  for (const QString& key : {kSpan, kSweep, kDihedral}) {
    section.insert(key, row.expression(key));
  }
  const QString reference = row.choice(kReference);
  if (reference == kLeading) {
    section.insert(kReferenceRatio, QStringLiteral("0 %"));
  } else if (reference == kTrailing) {
    section.insert(kReferenceRatio, QStringLiteral("100 %"));
  } else if (reference == kCustom) {
    section.insert(kReferenceRatio, row.expression(kReferenceRatio));
  }
  if (!row.checked(kChordAsBefore)) {
    section.insert(QStringLiteral("chord"), row.expression(kTipChord));
  }
  if (hasArc(row)) {
    QJsonObject distribution{{QStringLiteral("type"), kElliptical}};
    if (row.checked(kArcKept)) {
      distribution.insert(QStringLiteral("start_ratio"), row.expression(kArcStart));
      distribution.insert(QStringLiteral("end_ratio"), row.expression(kArcEnd));
    }
    section.insert(kDistribution, distribution);
  }
  if (row.choice(kDriver) == kIncidence) {
    section.insert(kIncidence, row.expression(kStationIncidence));
  } else {
    section.insert(kTwist, row.expression(kTwist));
  }
  if (const QString axis = row.expression(kStationAxis).trimmed(); !axis.isEmpty()) {
    section.insert(kTwistAxis, axis);
  }
  const QString shape = row.choice(kTipShape);
  if (shape == kOwn) {
    if (!addProfile(section, row, kTipPrefix, kProfile, result)) {
      return false;
    }
  } else if (shape == kAsRoot) {
    section.insert(kProfile, kRoot);
  }
  if (row.checked(kOwnEdge) && !addAirfoilTrailingEdge(section, row, kStationPrefix, result)) {
    return false;
  }
  if (const QString next = row.choice(kTransition); !next.isEmpty() && next != kBreak) {
    section.insert(kTransition, next);
  }
  sections.append(section);
  return true;
}

// The wing's one panel, in the fields a wing always had.
bool addSinglePanel(QJsonObject& def, const CommandState& state, Built& result) {
  for (const QString& key : {kSpan, kRootChord, kTipChord, kSweep, kDihedral, kIncidence, kTwist, kTwistAxis}) {
    def.insert(key, state.expression(key));
  }
  // Without a row here, but the wing's own.
  addName(def, kRootName, state.text(kRootName));
  return addProfile(def, state, kRootPrefix, kRootProfile, result) &&
         (!ownTip(state) || addProfile(def, state, kTipPrefix, kTipProfile, result)) &&
         addAirfoilTrailingEdge(def, state, QString(), result);
}

bool addSections(QJsonObject& def, const CommandState& state, const EditedRows& rows, Built& result) {
  for (const QString& key : {kRootChord, kIncidence, kTwistAxis}) {
    def.insert(key, state.expression(key));
  }
  addName(def, kRootName, state.text(kRootName));
  if (!addProfile(def, state, kRootPrefix, kRootProfile, result) ||
      !addAirfoilTrailingEdge(def, state, QString(), result)) {
    return false;
  }
  QJsonArray sections;
  for (int i = 0; i < rows.count(state); ++i) {
    const CommandState row = rows.at(state, i);
    if (!addSection(sections, row, result)) {
      if (i != rows.current(state)) {
        // The input is another section's: named instead of marked.
        result.error = QObject::tr("%1: %2").arg(panelText(row), result.error);
        result.input.clear();
      }
      return false;
    }
  }
  def.insert(kSections, sections);
  return true;
}

// The bodies as the panel shows them: a choice it hides is the default.
QString bodiesOf(const CommandState& state) {
  const QString bodies = state.choice(kBodies);
  const bool fits = makesBodies(state) && ((bodies == kHalves && state.choice(kSymmetry) == kBoth) ||
                                           (bodies == kPanels && wingHasSections(state)));
  return fits ? bodies : kJoined;
}

// A guided wingtip's curves and the profile a wingtip ends with.
bool addTipPicks(QJsonObject& tip, const CommandState& state, Built& result) {
  if (guided(state)) {
    for (const WingGuide& guide : wingGuides()) {
      const QJsonObject path = state.object(guide.input + kGuidePath);
      if (path.contains(kGuideError)) {
        result = Built::failure(path.value(kGuideError).toString(), guide.input);
        return false;
      }
      if (path.isEmpty()) {
        const bool leading = guide.input == wingGuides().front().input;
        result = Built::asking(leading ? QObject::tr("Pick the curve that the wingtip's leading edge follows.")
                                       : QObject::tr("Pick the curve that the wingtip's trailing edge follows."),
                               guide.input);
        return false;
      }
      tip.insert(guide.field, path);
    }
  }
  if (!hasEndProfile(state)) {
    return true;
  }
  const QString shape = state.choice(kEndShape);
  if (shape == kOwn) {
    return addProfile(tip, state, kEndPrefix, kProfile, result);
  }
  if (shape == kAsRoot) {
    tip.insert(kProfile, kRoot);
  } else if (shape == kDrawn) {
    const Selection picked = state.items(kEndSketch);
    if (picked.isEmpty()) {
      result = Built::asking(QObject::tr("Pick the sketch profile that the wingtip ends with."), kEndSketch);
      return false;
    }
    tip.insert(kProfile, picked.first().reference());
  }
  return true;
}

bool addTipAndHalves(QJsonObject& def, const CommandState& state, Built& result) {
  const QString type = state.choice(kWingtip);
  if (!type.isEmpty() && type != kFlat) {
    QJsonObject tip{{QStringLiteral("type"), type}};
    if (!addTipPicks(tip, state, result)) {
      return false;
    }
    for (const TipValue& value : tipValues()) {
      const QString expression = state.expression(value.key()).trimmed();
      if (tipHas(value, state) && !expression.isEmpty()) {
        tip.insert(value.id, expression);
      }
    }
    if (wingTipAligned(state)) {
      const QString line = state.choice(kAlignment);
      QJsonObject alignment{{QStringLiteral("type"), line}};
      if (line == kCustom) {
        alignment.insert(QStringLiteral("chord_ratio"), state.expression(kAlignmentRatio));
      }
      tip.insert(QStringLiteral("alignment"), alignment);
    }
    if (makesBodies(state) && state.checked(kSeparateTip)) {
      tip.insert(QStringLiteral("separate_body"), true);
    }
    def.insert(kWingtip, tip);
  }
  const QString symmetry = state.choice(kSymmetry);
  if (!symmetry.isEmpty() && symmetry != kHalf) {
    def.insert(kSymmetry, symmetry);
  }
  if (const QString bodies = bodiesOf(state); bodies != kJoined) {
    def.insert(QStringLiteral("bodies"), bodies);
  }
  return true;
}

// ---- Loading ----

// A definition's sections; a single panel's fields are the section p1.
QJsonArray sectionsOf(const QJsonObject& def) {
  const QJsonArray sections = def.value(kSections).toArray();
  if (!sections.isEmpty()) {
    return sections;
  }
  QJsonObject section{{QStringLiteral("id"), QStringLiteral("p1")}};
  for (const QString& key : {kSpan, kSweep, kDihedral, kTwist}) {
    if (def.contains(key)) {
      section.insert(key, def.value(key));
    }
  }
  if (def.contains(kTipChord)) {
    section.insert(QStringLiteral("chord"), def.value(kTipChord));
  }
  if (def.contains(kTipProfile)) {
    section.insert(kProfile, def.value(kTipProfile));
  }
  return {section};
}

// Whether each panel is a body of its own: the one panel too, whose body has
// its number then (docs/wings.md "Identities").
bool bodyPerPanel(const QJsonObject& def) {
  return def.value(QStringLiteral("bodies")).toString() == kPanels;
}

// Whether an edited definition has to stay a list: more than one section, or
// one that says more than the fields of a single panel do.
bool needsSections(const QJsonObject& def) {
  const QJsonArray sections = def.value(kSections).toArray();
  if (bodyPerPanel(def)) {
    return true;
  }
  if (sections.isEmpty()) {
    return false;
  }
  const QJsonObject first = sections.first().toObject();
  if (sections.size() > 1 || def.contains(kRootName) ||
      first.value(QStringLiteral("id")).toString() != QLatin1String("p1") ||
      !first.contains(QStringLiteral("chord"))) {
    return true;
  }
  for (const QString& key :
       {QStringLiteral("name"), QStringLiteral("station_name"), kReferenceRatio, kIncidence, kTwistAxis, kEdge,
        kTransition}) {
    if (first.contains(key)) {
      return true;
    }
  }
  return false;
}

// Whether a definition's list is a single panel but for its elliptical
// chord, which only a section can say: shown with the single panel's rows
// and sent as the list it is.
bool ellipticalPanel(const QJsonObject& def) {
  const QJsonArray sections = def.value(kSections).toArray();
  const QJsonObject distribution = sections.at(0).toObject().value(kDistribution).toObject();
  return !sections.isEmpty() && !needsSections(def) &&
         distribution.value(QStringLiteral("type")).toString() == kElliptical;
}

// A stored value into its row, as the airfoil's rows take theirs.
void loadSlot(CommandState& state, const QString& key, const QJsonValue& slot, const QString& owner,
              const CommandContext& context) {
  const QString text = context.valueText(slot, owner);
  state.setText(key, text);
  if (slot.isString() && text != slot.toString()) {
    state.setParameterName(key, slot.toString());
  }
}

void loadAngle(CommandState& state, const QString& key, const QJsonObject& from, const QString& owner,
               const CommandContext& context) {
  if (from.contains(key)) {
    loadSlot(state, key, from.value(key), owner, context);
  } else {
    state.setText(key, QStringLiteral("0 deg"));
  }
}

// A section into its row's state. `before` is the text of the chord of the
// station before, which a section without one has.
void loadSection(CommandState& row, const QJsonObject& section, const QString& before, const QString& owner,
                 const CommandContext& context) {
  row.setText(kSectionId, section.value(QStringLiteral("id")).toString());
  row.setText(kSectionName, section.value(QStringLiteral("name")).toString());
  row.setText(kStationName, section.value(QStringLiteral("station_name")).toString());
  loadSlot(row, kSpan, section.value(kSpan), owner, context);
  loadAngle(row, kSweep, section, owner, context);
  loadAngle(row, kDihedral, section, owner, context);
  QString reference = kQuarter;
  if (section.contains(kReferenceRatio)) {
    loadRatio(row, kReferenceRatio, section.value(kReferenceRatio), owner, context);
    // A stored quarter stays the value it is: Quarter Chord sends none.
    const QString share = row.text(kReferenceRatio).remove(QLatin1Char(' '));
    reference = share == QLatin1String("0%")     ? kLeading
                : share == QLatin1String("100%") ? kTrailing
                                                 : kCustom;
  } else {
    row.setText(kReferenceRatio, QStringLiteral("25 %"));
  }
  row.setChoice(kReference, reference);

  const QJsonValue chord = section.value(QStringLiteral("chord"));
  row.setChecked(kChordAsBefore, chord.isUndefined() || chord.isNull());
  if (row.checked(kChordAsBefore)) {
    row.setText(kTipChord, before);
  } else {
    loadSlot(row, kTipChord, chord, owner, context);
  }
  const QJsonObject distribution = section.value(kDistribution).toObject();
  row.setChoice(kDistribution, distribution.value(QStringLiteral("type")).toString(kLinear));
  row.setChecked(kArcKept, distribution.contains(QStringLiteral("start_ratio")));
  for (const auto& [key, field] : {std::pair(kArcStart, QStringLiteral("start_ratio")),
                                   std::pair(kArcEnd, QStringLiteral("end_ratio"))}) {
    if (distribution.contains(field)) {
      loadRatio(row, key, distribution.value(field), owner, context);
    } else {
      row.setText(key, QString());
    }
  }

  const bool incidence = section.contains(kIncidence);
  row.setChoice(kDriver, incidence ? kIncidence : kTwist);
  if (incidence) {
    loadSlot(row, kStationIncidence, section.value(kIncidence), owner, context);
  }
  loadAngle(row, kTwist, section, owner, context);
  if (section.contains(kTwistAxis)) {
    loadRatio(row, kStationAxis, section.value(kTwistAxis), owner, context);
  } else {
    row.setText(kStationAxis, QString());
  }

  const QJsonValue profile = section.value(kProfile);
  row.setChoice(kTipShape, profile.isObject()                  ? kOwn
                           : profile.toString() == QLatin1String("root") ? kAsRoot
                                                               : kPrevious);
  if (profile.isObject()) {
    loadAirfoilProfile(row, kTipPrefix, {{kProfile, profile}}, owner, context);
  }
  row.setChecked(kOwnEdge, section.contains(kEdge));
  if (section.contains(kEdge)) {
    loadAirfoilTrailingEdge(row, kStationPrefix, section, owner, context);
  }
  row.setChoice(kTransition, section.value(kTransition).toString(kBreak));
}

// The rows of a definition's sections, `selected` (else the first) the
// current one. A section that `known` has as it is keeps its row: what was
// typed, the names of its parameters, the way back to other profiles; one
// that changed keeps what the definition does not say. `detailed`: shown as
// a list.
void fillSections(CommandState& state, const EditedRows& rows, const QJsonObject& def, const QJsonObject& known,
                  bool detailed, const QString& selected, const QString& owner, const CommandContext& context) {
  QHash<QString, CommandState> shown;
  QHash<QString, QJsonObject> same;
  if (!known.isEmpty()) {
    for (int i = 0; i < rows.count(state); ++i) {
      const CommandState row = rows.at(state, i);
      shown.insert(row.text(kSectionId), row);
    }
    for (const QJsonValue& section : sectionsOf(known)) {
      same.insert(section.toObject().value(QStringLiteral("id")).toString(), section.toObject());
    }
  }
  rows.clear(state);
  const CommandState fresh = state;
  const QJsonArray sections = sectionsOf(def);
  QString before = state.text(kRootChord);
  int current = 0;
  for (int i = 0; i < sections.size(); ++i) {
    const QJsonObject section = sections.at(i).toObject();
    const QString id = section.value(QStringLiteral("id")).toString();
    CommandState row = shown.value(id, fresh);
    if (!shown.contains(id) || same.value(id) != section) {
      loadSection(row, section, before, owner, context);
    }
    before = row.text(kTipChord);
    rows.insert(state, i, row);
    if (id == selected) {
      current = i;
    }
  }
  state.setChecked(kDetailed, detailed);
  if (!detailed) {
    // The single panel's fields: always a chord, and the station before the
    // tip is the root; an elliptical one is still sent as a section, which
    // keeps what it says of that.
    state.setChecked(kChordAsBefore, false);
    if (state.choice(kTipShape) == kPrevious && !hasArc(state)) {
      state.setChoice(kTipShape, kAsRoot);
    }
  }
  fillRootRows(state);
  rows.choose(state, current);
}

QString refusalText(const std::exception& error) {
  return modelMessage(userText(QString::fromUtf8(error.what())));
}

// The shape's definition as one text, to tell whether it changed since.
QString shapeKey(const CommandState& state, const EditedRows& rows) {
  QJsonObject def;
  Built unused;
  addWingShape(def, state, rows, unused);
  return QString::fromUtf8(QJsonDocument(def).toJson(QJsonDocument::Compact));
}

// The model's refusal, or a field's: until the shape is another one or that
// field has another text.
void refuseEdit(CommandState& state, const EditedRows& rows, const QString& text, const QString& field = {}) {
  QJsonObject refusal{{QStringLiteral("text"), text}, {QStringLiteral("shape"), shapeKey(state, rows)}};
  if (!field.isEmpty()) {
    refusal.insert(QStringLiteral("field"), field);
    refusal.insert(QStringLiteral("typed"), state.text(field));
  }
  state.setObject(kRefusal, refusal);
}

QString refusalShown(const CommandState& state, const EditedRows& rows) {
  const QJsonObject refusal = state.object(kRefusal);
  const QString field = refusal.value(QStringLiteral("field")).toString();
  if (refusal.isEmpty() || refusal.value(QStringLiteral("shape")).toString() != shapeKey(state, rows) ||
      (!field.isEmpty() && refusal.value(QStringLiteral("typed")).toString() != state.text(field))) {
    return QString();
  }
  return refusal.value(QStringLiteral("text")).toString();
}

// ---- The rows ----

// Insert is the model's word; its button says where the section comes.
enum Action { Add, Insert, Split, Duplicate, Remove, MoveUp, MoveDown };

InputNote actionsNote(const CommandState& state, const EditedRows& rows) {
  InputNote note;
  const int count = rows.count(state);
  const int current = rows.current(state);
  // One line beside the icons; a long name is elided there, whole in its field.
  note.text = QObject::tr("%1, %2 of %3", "a row's name, its place in the list and how many rows there are")
                  .arg(panelText(state), QString::number(current + 1), QString::number(count));
  note.oneLine = true;
  note.actions = {QObject::tr("Add Section"),       QObject::tr("Add Section Before"),
                  QObject::tr("Split"),             QObject::tr("Duplicate Section"),
                  QObject::tr("Remove Section"),    QObject::tr("Move Section Towards the Root"),
                  QObject::tr("Move Section Towards the Tip")};
  note.icons = {QString(),
                QString(),
                QString(),
                QStringLiteral("copy"),
                QStringLiteral("delete"),
                QStringLiteral("view-arrow-up"),
                QStringLiteral("view-arrow-down")};
  if (count < 2) {
    note.unavailable << Remove;
  }
  if (current <= 0) {
    note.unavailable << MoveUp;
  }
  if (current + 1 >= count) {
    note.unavailable << MoveDown;
  }
  if (const QString refusal = refusalShown(state, rows); !refusal.isEmpty()) {
    note.notice = refusal;
    note.noticeLevel = NoticeLevel::Error;
  }
  return note;
}

void doAction(int action, CommandState& state, const EditedRows& rows, const WingHooks& hooks,
              const CommandContext& context) {
  const int current = rows.current(state);
  const QString id = state.text(kSectionId);
  const auto edit = [&](QJsonObject fields) { editWingSections(state, rows, fields, hooks, context); };
  const auto on = [&id](const char* op) {
    return QJsonObject{{QStringLiteral("op"), QLatin1String(op)}, {QStringLiteral("section"), id}};
  };
  switch (action) {
  case Add:
    edit({{QStringLiteral("op"), QStringLiteral("add")}});
    break;
  case Insert:
    edit(on("insert"));
    break;
  case Split: {
    QJsonObject split = on("split");
    split.insert(QStringLiteral("at_ratio"), state.expression(kSplitAt));
    edit(split);
    break;
  }
  case Duplicate:
    edit(on("duplicate"));
    break;
  case Remove:
    if (rows.count(state) > 1) {
      edit(on("remove"));
    }
    break;
  // The order alone: nothing for the model to work out.
  case MoveUp:
    rows.move(state, current, current - 1);
    break;
  case MoveDown:
    rows.move(state, current, current + 1);
    break;
  default:
    break;
  }
}

Choices profileChoices(const CommandState& state) {
  const QString previous = choiceLabel("Same as Previous Station");
  const QString root = choiceLabel("Same as Root");
  const QString own = choiceLabel("Own Profile");
  if (wingHasSections(state)) {
    return {{kPrevious, previous}, {kAsRoot, root}, {kOwn, own}};
  }
  // The station before a single panel's tip is the root.
  return {{state.choice(kTipShape) == kPrevious ? kPrevious : kAsRoot, root}, {kOwn, own}};
}

QVector<InputDef> listInputs(const std::shared_ptr<const EditedRows>& rows, const WingHooks& hooks) {
  const auto edit = [rows, hooks](int action, CommandState& state, const CommandContext& context) {
    doAction(action, state, *rows, hooks, context);
  };
  InputDef table = rows->table(
      QObject::tr("Sections"),
      {QObject::tr("Mark"), QObject::tr("Panel"), QObject::tr("Span"), QObject::tr("Chord")},
      [](const CommandState& row, int) {
        // Of a number at most the four decimals that its value box in the
        // view has (lengthText); all of them, and a long formula, are in
        // the field.
        const auto cell = [](const QString& text) {
          static const QRegularExpression many(QStringLiteral("^\\s*([-+]?\\d*\\.\\d{5,})(\\s*\\p{L}*)\\s*$"));
          if (const QRegularExpressionMatch number = many.match(text); number.hasMatch()) {
            return fieldNumberInUnit(number.captured(1).toDouble(), QStringLiteral("mm")) + number.captured(2);
          }
          return text.size() > 14 ? text.left(13) + QChar(0x2026) : text;
        };
        const QString chord = row.checked(kChordAsBefore) ? QObject::tr("As before") : cell(row.text(kTipChord));
        return QStringList{markText(row), panelText(row), cell(row.text(kSpan)), chord};
      });
  if (hooks.sectionPlaces) {
    table = rows->inView(table, hooks.sectionPlaces);
  }
  table.withFittedRows(1) // Panel takes the width left
      .withTooltip(QObject::tr("From the root outwards; a click on a section's mark in the view selects it too"))
      .withVisible(wingHasSections)
      .withRowKeys(kActions, {{QKeyCombination(Qt::Key_Insert).toCombined(), Add},
                              {QKeyCombination(Qt::ShiftModifier, Qt::Key_Insert).toCombined(), Insert},
                              {QKeyCombination(Qt::ControlModifier, Qt::Key_D).toCombined(), Duplicate},
                              {QKeyCombination(Qt::Key_Delete).toCombined(), Remove},
                              {QKeyCombination(Qt::Key_Backspace).toCombined(), Remove},
                              {QKeyCombination(Qt::AltModifier, Qt::Key_Up).toCombined(), MoveUp},
                              {QKeyCombination(Qt::AltModifier, Qt::Key_Down).toCombined(), MoveDown}});
  return {table,
          noteInput(
              kActions, [rows](const CommandState& state) { return actionsNote(state, *rows); }, nullptr)
              .withNoteEdit(edit)
              .withTooltip(QObject::tr("Add Section: outside the last; Add Section Before: halves the selected one; "
                                       "Split: at Split At"))
              .withVisible(wingHasSections),
          valueInput(kSplitAt, QObject::tr("Split At"), ValueKind::Ratio, QStringLiteral("50 %"))
              .withoutMakeDefault()
              .withoutRepeat()
              .withTooltip(QObject::tr("Where Split parts the selected section, in percent of its span from the root"))
              .withVisible(wingHasSections)};
}

// The panel's rows for an input made before them.
using LateRows = std::shared_ptr<std::weak_ptr<const EditedRows>>;

// How the selected section goes over into the next one; the last has none.
InputDef transitionInput(const LateRows& late) {
  return choiceInput(kTransition, QObject::tr("To Next Section"),
                     {{kBreak, QStringLiteral("Break")},
                      {QStringLiteral("tangent"), QStringLiteral("Tangent")},
                      {QStringLiteral("smooth"), QStringLiteral("Smooth")}},
                     kBreak)
      .withoutRepeat()
      .withTooltip(QObject::tr("An edge at the station between, one direction there, or also one curvature"))
      .withVisible([late](const CommandState& state) {
        const std::shared_ptr<const EditedRows> rows = late->lock();
        return wingHasSections(state) && rows && rows->current(state) + 1 < rows->count(state);
      });
}

QVector<InputDef> sectionInputs(const WingHooks& hooks, const LateRows& late) {
  const QString zero = QStringLiteral("0 deg");
  QVector<InputDef> inputs = {
      textInput(kSectionName, QObject::tr("Name"))
          .withHeading(QObject::tr("Selected section"))
          .withoutRepeat()
          .withPlaceholder(QObject::tr("Automatic"))
          .withTooltip(QObject::tr("The panel's name in the table and in its body's name"))
          .withVisible(wingHasSections),
      textInput(kStationName, QObject::tr("Station Name"))
          .withoutRepeat()
          .withPlaceholder(QObject::tr("Automatic"))
          .withTooltip(QObject::tr("The name of the section's outer end"))
          .withVisible(wingHasSections),
      valueInput(kSpan, QObject::tr("Span"), ValueKind::Length, QStringLiteral("200 mm"))
          .withHeading(QObject::tr("Size"))
          .withTooltip(QObject::tr("From the root to the tip, square to the root; negative: the other way"))
          .withTooltipFor([](const CommandState& state) {
            return wingHasSections(state)
                       ? QObject::tr("The section's length, square to the root; negative in all: the other way")
                       : QObject::tr("From the root to the tip, square to the root; negative: the other way");
          })
          .withManipulator(hooks.span),
      valueInput(kRootChord, QObject::tr("Root Chord"), ValueKind::Length, QStringLiteral("60 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The root's length; its quarter chord lies where the wing is placed"))
          .withVisible(single)
          .withManipulator(hooks.rootChord),
      checkInput(kChordAsBefore, QObject::tr("Same Chord as Before"))
          .withoutRepeat()
          .withTooltip(QObject::tr("The outer end keeps the chord of the station before"))
          .withVisible(wingHasSections),
      valueInput(kTipChord, QObject::tr("Tip Chord"), ValueKind::Length, QStringLiteral("40 mm"))
          .withStepMinimum(0.0, true)
          .withLabel([](const CommandState& state) {
            return single(state) ? QObject::tr("Tip Chord") : QObject::tr("Outer Chord");
          })
          .withTooltip(QObject::tr("The tip's length from the leading to the trailing edge; a formula of the root "
                                   "chord keeps the taper"))
          .withVisible([](const CommandState& state) { return single(state) || !state.checked(kChordAsBefore); })
          .withManipulator(hooks.chord),
      choiceInput(kDistribution, QObject::tr("Chord Distribution"),
                  {{kLinear, QStringLiteral("Linear")}, {kElliptical, QStringLiteral("Elliptical")}}, kLinear)
          .withoutRepeat()
          .withTooltip(QObject::tr("How the chord goes from one end to the other: evenly, or along an ellipse"))
          .withOnChange([](CommandState& state, const CommandContext&) {
            if (!hasArc(state)) {
              state.setChecked(kArcKept, false);
              state.setText(kArcStart, QString());
              state.setText(kArcEnd, QString());
            }
          }),
      valueInput(kArcStart, QObject::tr("Arc at Inner End"), ValueKind::Ratio, QString())
          .withoutMakeDefault()
          .withoutRepeat()
          .withTooltip(QObject::tr("The inner end's place on the ellipse: 0\u00a0% its widest, 100\u00a0% its "
                                   "narrowest; from a split"))
          .withVisible([](const CommandState& state) { return hasArc(state) && state.checked(kArcKept); }),
      valueInput(kArcEnd, QObject::tr("Arc at Outer End"), ValueKind::Ratio, QString())
          .withoutMakeDefault()
          .withoutRepeat()
          .withTooltip(QObject::tr("The outer end's place on the ellipse: 0\u00a0% its widest, 100\u00a0% its "
                                   "narrowest; from a split"))
          .withVisible([](const CommandState& state) { return hasArc(state) && state.checked(kArcKept); }),
      transitionInput(late),
  };
  inputs += airfoilTrailingEdgeInputs(QString(), single);
  inputs += checkInput(kOwnEdge, QObject::tr("Own Trailing Edge"))
                .withoutRepeat()
                .withTooltip(QObject::tr("The outer end has a trailing edge of its own instead of the wing's"))
                .withVisible(wingHasSections);
  inputs += airfoilTrailingEdgeInputs(
      kStationPrefix, [](const CommandState& state) { return wingHasSections(state) && state.checked(kOwnEdge); });
  const auto twisted = [](const CommandState& state) { return single(state) || state.choice(kDriver) != kIncidence; };
  inputs += {
      valueInput(kSweep, QObject::tr("Sweep Angle"), ValueKind::Angle, zero)
          .withHeading(QObject::tr("Angles"))
          .withTooltip(QObject::tr("Of the line through the quarter chords; positive moves the tip towards the "
                                   "trailing edge"))
          .withTooltipFor([](const CommandState& state) {
            return single(state)
                       ? QObject::tr("Of the line through the quarter chords; positive moves the tip towards the "
                                     "trailing edge")
                       : QObject::tr("Of the line that Sweep Of names; positive goes towards the trailing edge");
          }),
      choiceInput(kReference, QObject::tr("Sweep Of"),
                  {{kQuarter, QStringLiteral("Quarter Chord")},
                   {kLeading, QStringLiteral("Leading Edge")},
                   {kTrailing, QStringLiteral("Trailing Edge")},
                   {kCustom, QStringLiteral("Custom Share")}},
                  kQuarter)
          .withoutRepeat()
          .withTooltip(QObject::tr("The line along the span that has the sweep angle"))
          .withVisible(wingHasSections),
      valueInput(kReferenceRatio, QObject::tr("Share of Chord"), ValueKind::Ratio, QStringLiteral("25 %"))
          .withoutMakeDefault()
          .withoutRepeat()
          .withTooltip(QObject::tr("The line's place: 0\u00a0% the leading edge, 100\u00a0% the trailing edge"))
          .withVisible(
              [](const CommandState& state) { return wingHasSections(state) && state.choice(kReference) == kCustom; }),
      valueInput(kDihedral, QObject::tr("Dihedral Angle"), ValueKind::Angle, zero)
          .withTooltip(QObject::tr("Of the line through the quarter chords; positive raises the tip")),
      valueInput(kIncidence, QObject::tr("Incidence Angle"), ValueKind::Angle, zero)
          .withTooltip(QObject::tr("The root's; positive raises the leading edge"))
          .withVisible(single),
      choiceInput(kDriver, QObject::tr("Angle Driven By"),
                  {{kTwist, QStringLiteral("Twist")}, {kIncidence, QStringLiteral("Incidence")}}, kTwist)
          .withoutRepeat()
          .withTooltip(QObject::tr("Twist: from the station before; Incidence: the outer end's own angle"))
          .withVisible(wingHasSections),
      valueInput(kTwist, QObject::tr("Twist Angle"), ValueKind::Angle, zero)
          .withTooltip(QObject::tr("The tip's incidence less the root's; negative, the leading edge down, is "
                                   "washout"))
          .withTooltipFor([](const CommandState& state) {
            return single(state)
                       ? QObject::tr("The tip's incidence less the root's; negative, the leading edge down, is washout")
                       : QObject::tr("The outer end's incidence less the inner one's; negative is washout");
          })
          .withVisible(twisted),
      valueInput(kStationIncidence, QObject::tr("Station Incidence"), ValueKind::Angle, zero)
          .withoutMakeDefault()
          .withoutRepeat()
          .withTooltip(QObject::tr("The outer end's angle to the root's plane; positive raises the leading edge"))
          .withVisible([twisted](const CommandState& state) { return !twisted(state); }),
      valueInput(kTwistAxis, QObject::tr("Twist Axis"), ValueKind::Ratio, QStringLiteral("25 %"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The point of each chord it turns about: 0\u00a0% the leading edge, 100\u00a0% the "
                                   "trailing edge"))
          .withVisible(single),
      valueInput(kStationAxis, QObject::tr("Twist Axis"), ValueKind::Ratio, QString())
          .withAuto([](const CommandState& state, const CommandContext&) { return state.text(kTwistAxis); })
          .withoutMakeDefault()
          .withoutRepeat()
          .withTooltip(QObject::tr("The point of the outer chord it turns about; empty: the root's Twist Axis"))
          .withVisible(wingHasSections),
  };
  return inputs;
}

QVector<InputDef> rootInputs(const WingHooks& hooks) {
  QVector<InputDef> inputs = {
      textInput(kRootName, QObject::tr("Name"))
          .withHeading(QObject::tr("Root profile"))
          .withoutRepeat()
          .withPlaceholder(QObject::tr("Root"))
          .withTooltip(QObject::tr("The name of the root's station"))
          .withVisible(wingHasSections),
      valueInput(QStringLiteral("root_station_chord"), QObject::tr("Root Chord"), ValueKind::Length,
                 QStringLiteral("60 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The root's length; its quarter chord lies where the wing is placed"))
          .withManipulator(hooks.rootChord),
      valueInput(QStringLiteral("root_station_incidence"), QObject::tr("Incidence Angle"), ValueKind::Angle,
                 QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("The root's; positive raises the leading edge")),
      valueInput(QStringLiteral("root_twist_axis_ratio"), QObject::tr("Twist Axis"), ValueKind::Ratio,
                 QStringLiteral("25 %"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The point of each chord it turns about, in sections without their own")),
  };
  inputs += airfoilTrailingEdgeInputs(kRootPrefix);
  for (InputDef& input : inputs) {
    if (input.id == kRootName) {
      continue;
    }
    input.withoutMakeDefault().withoutRepeat().withOnChange(rootRowsTyped);
    const auto shown = input.visible;
    input.withVisible(
        [shown](const CommandState& state) { return wingHasSections(state) && (!shown || shown(state)); });
  }
  inputs += airfoilProfileInputs(kRootPrefix, QString(), nullptr, kRootChord);
  return inputs;
}

QVector<InputDef> tipProfileInputs(const LateRows& late) {
  QVector<InputDef> inputs = {
      choiceInput(kTipShape, QObject::tr("Shape"), {}, kAsRoot)
          .withChoices(profileChoices)
          .withHeading(QObject::tr("Tip profile"))
          .withHeadingFor([](const CommandState& state) {
            return single(state) ? QObject::tr("Tip profile") : QObject::tr("Selected profile");
          })
          .withTooltip(QObject::tr("Same as Root: the tip follows the root's profile; Own Profile: values of its own"))
          .withTooltipFor([](const CommandState& state) {
            return single(state)
                       ? QObject::tr("Same as Root: the tip follows the root's profile; Own Profile: values of its own")
                       : QObject::tr("The outer end's: another station's, which it follows, or values of its own");
          }),
  };
  // Same Chord as Before has the chord of another section or the root's.
  const auto chord = [late](const CommandState& state) {
    const std::shared_ptr<const EditedRows> rows = late->lock();
    const int section = rows ? rows->current(state) : -1;
    return section < 0 ? state.value(kTipChord)
                       : wingStations(state, *rows).at(static_cast<std::size_t>(section) + 1).chord;
  };
  inputs += airfoilProfileInputs(kTipPrefix, QString(), ownTip, AirfoilChord(chord));
  return inputs;
}

InputDef copyProfileInput(const std::shared_ptr<const EditedRows>& rows, const WingHooks& hooks) {
  return choiceInput(kCopyProfile, QObject::tr("Copy Profile From"), {}, QString())
      .withoutRepeat()
      .withTooltip(QObject::tr("Takes the values of another station's profile, which then change on their own"))
      .withChoices([rows](const CommandState& state) {
        Choices stations = {{QString(), choiceLabel("Choose a Station…")}, {kRoot, rootText(state)}};
        for (int i = 0; i < rows->count(state); ++i) {
          if (i != rows->current(state)) {
            const CommandState row = rows->at(state, i);
            stations.append({row.text(kSectionId), stationText(row)});
          }
        }
        return stations;
      })
      .withVisible([](const CommandState& state) { return wingHasSections(state) && ownTip(state); })
      .withOnChange([rows, hooks](CommandState& state, const CommandContext& context) {
        const QString from = state.choice(kCopyProfile);
        state.setChoice(kCopyProfile, QString());
        if (!from.isEmpty()) {
          editWingSections(state, *rows,
                           {{QStringLiteral("op"), QStringLiteral("copy_profile")},
                            {QStringLiteral("section"), state.text(kSectionId)},
                            {QStringLiteral("from"), from}},
                           hooks, context);
        }
      });
}

// The picks of a guided wingtip's curves.
QVector<InputDef> guideInputs(const WingHooks& hooks) {
  QVector<InputDef> inputs;
  for (const WingGuide& guide : wingGuides()) {
    const bool leading = guide.input == wingGuides().front().input;
    inputs += selectionInput(guide.input, leading ? QObject::tr("Leading Guide") : QObject::tr("Trailing Guide"),
                             SelectKind::SketchCurve | SelectKind::Edge | SelectKind::Feature, 1, 0)
                  .withAccepts([](const SelectionItem& item) {
                    // A feature only for its curve, as a sweep's path.
                    return item.kind != SelectKind::Feature || isFeatureCurve(item);
                  })
                  .withTooltip(leading ? QObject::tr("Curves of a sketch, a 3D sketch or edges, from the leading edge "
                                                     "of the last station outwards")
                                       : QObject::tr("Sketch curves or edges from the last station's trailing edge, "
                                                     "as far out as the leading guide"))
                  .withOnChange([path = hooks.path, input = guide.input](CommandState& state,
                                                                         const CommandContext& context) {
                    const Selection picked = state.items(input);
                    QJsonObject stored;
                    if (path && !picked.isEmpty()) {
                      Built refused;
                      stored = path(picked, refused, input, context).toObject();
                      if (stored.isEmpty()) {
                        stored.insert(kGuideError, refused.error);
                      }
                    }
                    state.setObject(input + kGuidePath, stored);
                  })
                  .withVisible(guided);
  }
  return inputs;
}

// The profile that a guided wingtip or a winglet ends with.
QVector<InputDef> endProfileInputs(const std::shared_ptr<const EditedRows>& rows) {
  QVector<InputDef> inputs = {
      choiceInput(kEndShape, QObject::tr("End Profile"),
                  {{kPrevious, QStringLiteral("Same as Last Station")},
                   {kAsRoot, QStringLiteral("Same as Root")},
                   {kOwn, QStringLiteral("Own Profile")},
                   {kDrawn, QStringLiteral("Sketch Profile")}},
                  kPrevious)
          .withTooltip(QObject::tr("The airfoil at the wingtip's end; guide curves that meet in a point leave none"))
          .withVisible(hasEndProfile),
      selectionInput(kEndSketch, QObject::tr("Profile"), SelectKind::Profile, 1, 1)
          .withTooltip(QObject::tr("A closed airfoil in a sketch parallel to the root, its trailing edge aft; it is "
                                   "scaled to fit"))
          .withVisible([](const CommandState& state) {
            return hasEndProfile(state) && state.choice(kEndShape) == kDrawn;
          }),
  };
  inputs += airfoilProfileInputs(
      kEndPrefix, QString(),
      [](const CommandState& state) { return hasEndProfile(state) && state.choice(kEndShape) == kOwn; },
      AirfoilChord([rows](const CommandState& state) {
        // Between two guides the curves say how long it is.
        if (guided(state)) {
          return std::nan("");
        }
        const QString key = kWingtipPrefix + QStringLiteral("winglet_chord");
        return state.text(key).trimmed().isEmpty() ? 0.5 * wingStations(state, *rows).back().chord : state.value(key);
      }));
  return inputs;
}

QVector<InputDef> outsideInputs(const std::shared_ptr<const EditedRows>& rows, const WingHooks& hooks) {
  QVector<InputDef> inputs = {
      noteInput(
          kAddSection,
          [rows](const CommandState& state) {
            InputNote note = actionsNote(state, *rows);
            note.text.clear();
            note.actions = {QObject::tr("Add Section")};
            note.icons.clear();
            note.unavailable.clear();
            return note;
          },
          nullptr)
          .withNoteEdit([rows, hooks](int, CommandState& state, const CommandContext& context) {
            doAction(Add, state, *rows, hooks, context);
          })
          .withTooltip(QObject::tr("Another panel outside this one, with a span, chord and angles of its own"))
          .withVisible(single),
      choiceInput(kWingtip, QObject::tr("Shape"),
                  {{kFlat, QStringLiteral("Flat")},
                   {QStringLiteral("beveled"), QStringLiteral("Beveled")},
                   {QStringLiteral("rounded"), QStringLiteral("Rounded")},
                   {QStringLiteral("elliptical"), QStringLiteral("Elliptical")},
                   {QStringLiteral("raked"), QStringLiteral("Raked")},
                   {QStringLiteral("pointed"), QStringLiteral("Pointed")},
                   {kGuided, QStringLiteral("Guided")},
                   {kWinglet, QStringLiteral("Winglet")}},
                  kFlat)
          .withHeading(QObject::tr("Wingtip"))
          .withTooltip(QObject::tr("How the wing ends outside its last station; Guided runs between two curves")),
  };
  inputs += guideInputs(hooks);
  for (const TipValue& value : tipValues()) {
    InputDef row = valueInput(value.key(), QObject::tr(value.label), value.kind, QString())
                       .withoutMakeDefault()
                       .withAuto([value, rows](const CommandState& state, const CommandContext& context) {
                         return tipDefault(value, state, *rows, context);
                       })
                       .withTooltip(QObject::tr(value.tooltip))
                       .withVisible([value](const CommandState& state) { return tipHas(value, state); });
    if (value.id == QLatin1String("sweep_angle") && value.row.isEmpty()) {
      row.withTooltipFor([](const CommandState& state) {
        return wingTipAligned(state)
                   ? QObject::tr("From the line of Tip Alignment, seen from above; positive goes towards the "
                                 "trailing edge")
                   : QObject::tr("Of the tip's quarter chord line; positive goes towards the trailing edge");
      });
    }
    inputs += row;
    if (value.id == QLatin1String("extension")) {
      inputs += choiceInput(kAlignment, QObject::tr("Tip Alignment"),
                            {{kNone, QStringLiteral("None")},
                             {QStringLiteral("leading_edge"), QStringLiteral("Leading Edge")},
                             {QStringLiteral("quarter_chord"), QStringLiteral("Quarter Chord")},
                             {QStringLiteral("mid_chord"), QStringLiteral("Mid Chord")},
                             {QStringLiteral("trailing_edge"), QStringLiteral("Trailing Edge")},
                             {kCustom, QStringLiteral("Custom")}},
                            kNone)
                    .withTooltip(QObject::tr("The line of the last panel that the tip's end lies on, gone on past it"))
                    .withVisible(tipCanAlign);
      inputs += valueInput(kAlignmentRatio, QObject::tr("Share of Chord"), ValueKind::Ratio, QStringLiteral("25 %"))
                    .withoutMakeDefault()
                    .withTooltip(
                        QObject::tr("The line's place: 0\u00a0% the leading edge, 100\u00a0% the trailing edge"))
                    .withVisible([](const CommandState& state) {
                      return tipCanAlign(state) && state.choice(kAlignment) == kCustom;
                    });
    }
  }
  inputs += endProfileInputs(rows);
  inputs += {
      checkInput(kSeparateTip, QObject::tr("Separate Body"))
          .withTooltip(QObject::tr("The wingtip is a body of its own, with a flat inner end"))
          .withVisible([](const CommandState& state) {
            return makesBodies(state) && !state.choice(kWingtip).isEmpty() && state.choice(kWingtip) != kFlat;
          }),
      choiceInput(kSymmetry, QObject::tr("Halves"),
                  {{kHalf, QStringLiteral("Half Wing")},
                   {QStringLiteral("mirrored"), QStringLiteral("Mirrored Half")},
                   {kBoth, QStringLiteral("Both Halves")}},
                  kHalf)
          .withHeading(QObject::tr("Symmetry"))
          .withTooltip(QObject::tr("The half built above, its mirror image about the root, or both"))
          .withOnChange([](CommandState& state, const CommandContext&) { state.setChoice(kBodies, bodiesOf(state)); }),
      choiceInput(kBodies, QObject::tr("Bodies"), {}, kJoined)
          .withTooltip(QObject::tr("One joined body, or one for each half or panel"))
          .withChoices([](const CommandState& state) {
            Choices bodies = {{kJoined, choiceLabel("One Body")}};
            if (state.choice(kSymmetry) == kBoth) {
              bodies.append({kHalves, choiceLabel("Body per Half")});
            }
            if (wingHasSections(state)) {
              bodies.append({kPanels, choiceLabel("Body per Panel")});
            }
            return bodies;
          })
          .withVisible([](const CommandState& state) {
            return makesBodies(state) && (wingHasSections(state) || state.choice(kSymmetry) == kBoth);
          }),
  };
  return inputs;
}

// A shown field without a value, and what to say of it.
struct BadField {
  QString key; // in the state
  QString message;
};

// The first one an edit reads. A section on its way out may have one, and
// Split At is Split's alone.
std::optional<BadField> badField(const CommandState& state, const EditedRows& rows, const QJsonObject& edit) {
  const QString op = edit.value(QStringLiteral("op")).toString();
  const QString section = edit.value(QStringLiteral("section")).toString();
  const QVector<InputDef> inputs = wingPanel({}).inputs; // which fields there are and when they show
  for (int i = 0; i < rows.count(state); ++i) {
    const bool current = i == rows.current(state);
    const CommandState row = rows.at(state, i);
    const bool leaves = op == QLatin1String("remove") && row.text(kSectionId) == section;
    for (const InputDef& input : inputs) {
      const bool own = rows.takes(input.id);
      // What no section has is looked at once, with the current one.
      if (input.type != InputDef::Type::Value || (own ? leaves : !current) ||
          (input.id == kSplitAt && op != QLatin1String("split")) || std::isfinite(row.value(input.id)) ||
          (input.visible && !input.visible(row)) ||
          (input.autoText && row.text(input.id).trimmed().isEmpty())) {
        continue;
      }
      const QString label = input.labelIn(row);
      return BadField{own && !current ? CommandState::rowKey(kSections, i, input.id) : input.id,
                      own && wingHasSections(state)
                          ? QObject::tr("%1, %2: check the value.").arg(panelText(row), label)
                          : QObject::tr("%1: check the value.").arg(label)};
    }
  }
  return std::nullopt;
}

} // namespace

bool wingHasSections(const CommandState& state) { return state.checked(kDetailed); }

bool wingTipAligned(const CommandState& state) {
  const QString line = state.choice(kAlignment);
  return tipCanAlign(state) && !line.isEmpty() && line != kNone;
}

WingPanel wingPanel(const WingHooks& hooks) {
  const LateRows late = std::make_shared<std::weak_ptr<const EditedRows>>();
  const QVector<InputDef> section = sectionInputs(hooks, late);
  const QVector<InputDef> profile = tipProfileInputs(late);
  // The rows of the root stand among a section's under Size and Angles.
  const QSet<QString> rootOnly = {kRootChord, kIncidence, kTwistAxis, kEdge, QStringLiteral("trailing_edge_thickness")};
  QVector<InputDef> fields;
  for (const InputDef& input : section + profile) {
    if (!rootOnly.contains(input.id)) {
      fields.append(input);
    }
  }
  WingPanel panel;
  // What the airfoil's rows keep beside them goes with a section too.
  panel.rows = std::make_shared<const EditedRows>(kSections, QObject::tr("Section"), fields,
                                                  QStringList{kSectionId, kArcKept, kTipPrefix + QLatin1Char('*')},
                                                  panelText);
  *late = panel.rows;
  panel.inputs = listInputs(panel.rows, hooks);
  panel.inputs += section;
  panel.inputs += rootInputs(hooks);
  panel.inputs += profile;
  panel.inputs.insert(panel.inputs.size() - profile.size() + 1, copyProfileInput(panel.rows, hooks));
  panel.inputs += outsideInputs(panel.rows, hooks);
  return panel;
}

void startWing(CommandState& state, const EditedRows& rows) {
  if (rows.count(state) > 0) {
    return;
  }
  state.setText(kSectionId, QStringLiteral("p1"));
  rows.insert(state, 0, state);
}

bool addWingShape(QJsonObject& def, const CommandState& state, const EditedRows& rows, Built& result) {
  QJsonObject made = def;
  // The single panel's own fields know a linear chord alone.
  const bool listed = wingHasSections(state) || hasArc(state);
  if (!(listed ? addSections(made, state, rows, result) : addSinglePanel(made, state, result))) {
    return false;
  }
  if (!addTipAndHalves(made, state, result)) {
    return false;
  }
  def = made;
  return true;
}

void loadWingShape(CommandState& state, const EditedRows& rows, const QJsonObject& feature,
                   const CommandContext& context) {
  const QString uid = feature.value(QStringLiteral("uid")).toString();
  loadSlot(state, kRootChord, feature.value(kRootChord), uid, context);
  loadAngle(state, kIncidence, feature, uid, context);
  if (feature.contains(kTwistAxis)) {
    loadRatio(state, kTwistAxis, feature.value(kTwistAxis), uid, context);
  } else {
    state.setText(kTwistAxis, QStringLiteral("25 %"));
  }
  state.setText(kRootName, feature.value(kRootName).toString());
  loadAirfoilProfile(state, kRootPrefix, {{kProfile, feature.value(kRootProfile)}}, uid, context);
  loadAirfoilTrailingEdge(state, QString(), feature, uid, context);

  const QJsonObject tip = feature.value(kWingtip).toObject();
  const QString type = tip.value(QStringLiteral("type")).toString(kFlat);
  state.setChoice(kWingtip, type);
  state.setChecked(kSeparateTip, tip.value(QStringLiteral("separate_body")).toBool());
  for (const WingGuide& guide : wingGuides()) {
    state.setObject(guide.input + kGuidePath, tip.value(guide.field).toObject());
  }
  const QJsonObject end = tip.value(kProfile).toObject();
  const bool drawn = end.contains(QStringLiteral("sketch"));
  state.setChoice(kEndShape, drawn           ? kDrawn
                             : !end.isEmpty() ? kOwn
                             : tip.value(kProfile).toString() == kRoot ? kAsRoot
                                                                       : kPrevious);
  // Not a list made inside a `?:`: GCC takes its item for a dangling one.
  Selection sketch;
  if (drawn) {
    sketch.append(SelectionItem{SelectKind::Profile, end.value(QStringLiteral("sketch")).toString(),
                                end.value(QStringLiteral("region")).toString(), QStringLiteral("plane")});
  }
  state.setItems(kEndSketch, sketch);
  if (!drawn && !end.isEmpty()) {
    loadAirfoilProfile(state, kEndPrefix, {{kProfile, end}}, uid, context);
  }
  for (const TipValue& value : tipValues()) {
    const QString key = value.key();
    if (!tip.contains(value.id) || !value.types.contains(type)) {
      state.setText(key, QString());
    } else if (value.kind == ValueKind::Ratio) {
      loadRatio(state, key, tip.value(value.id), uid, context);
    } else {
      loadSlot(state, key, tip.value(value.id), uid, context);
    }
  }
  const QJsonObject alignment = tip.value(QStringLiteral("alignment")).toObject();
  state.setChoice(kAlignment, alignment.value(QStringLiteral("type")).toString(kNone));
  if (alignment.contains(QStringLiteral("chord_ratio"))) {
    loadRatio(state, kAlignmentRatio, alignment.value(QStringLiteral("chord_ratio")), uid, context);
  } else {
    state.setText(kAlignmentRatio, QStringLiteral("25 %"));
  }
  state.setChoice(kSymmetry, feature.value(kSymmetry).toString(kHalf));
  state.setChoice(kBodies, feature.value(QStringLiteral("bodies")).toString(kJoined));

  // As it is stored, so that OK without a change keeps its form: the bodies'
  // numbers and the kernel's surfaces differ between the two.
  const bool detailed =
      (!feature.value(kSections).toArray().isEmpty() && !ellipticalPanel(feature)) || bodyPerPanel(feature);
  fillSections(state, rows, feature, {}, detailed, QString(), uid, context);
  if (single(state) && !feature.contains(kTipChord) && !feature.contains(kSections)) {
    // Left out, the tip has the root's chord: by its parameter's name, so
    // that it goes on following it.
    const QJsonValue root = feature.value(kRootChord);
    state.setText(kTipChord, root.isString() ? root.toString() : context.valueText(root, uid));
  }
  state.setObject(kRefusal, {});
}

bool wingShapeShowable(const QJsonObject& feature) {
  const auto shown = [](const QJsonValue& profile) {
    const QString type = profile.toObject().value(QStringLiteral("type")).toString();
    const std::vector<AirfoilType>& types = airfoilTypes();
    return std::any_of(types.begin(), types.end(), [&type](const AirfoilType& t) { return t.id == type; });
  };
  if (!shown(feature.value(kRootProfile))) {
    return false;
  }
  for (const QJsonValue& section : sectionsOf(feature)) {
    if (const QJsonValue profile = section.toObject().value(kProfile); profile.isObject() && !shown(profile)) {
      return false;
    }
  }
  const QJsonValue end = feature.value(kWingtip).toObject().value(kProfile);
  return !end.isObject() || end.toObject().contains(QStringLiteral("sketch")) || shown(end);
}

const std::vector<WingGuide>& wingGuides() {
  static const std::vector<WingGuide> guides = {
      {QStringLiteral("wingtip_leading_guide"), QStringLiteral("leading_guide")},
      {QStringLiteral("wingtip_trailing_guide"), QStringLiteral("trailing_guide")}};
  return guides;
}

void editWingSections(CommandState& state, const EditedRows& rows, const QJsonObject& edit, const WingHooks& hooks,
                      const CommandContext& context) {
  state.setObject(kRefusal, {});
  // A field with a text that is no value: the definition would have its last
  // good one, and the edit could take the text away.
  if (const std::optional<BadField> bad = badField(state, rows, edit)) {
    refuseEdit(state, rows, bad->message, bad->key);
    return;
  }
  QJsonObject def = hooks.placement ? hooks.placement(state, context) : QJsonObject();
  def.insert(QStringLiteral("type"), QStringLiteral("wing"));
  Built result;
  if (!addWingShape(def, state, rows, result)) {
    refuseEdit(state, rows, result.error);
    return;
  }
  addOperation(def, state);
  QJsonObject request = edit;
  request.insert(QStringLiteral("query"), QStringLiteral("wing_sections"));
  request.insert(QStringLiteral("def"), def);
  try {
    const QJsonObject answer = context.queryObject(request);
    // The values are expressions already: a parameter in them stays a name,
    // also one no feature owns.
    const QJsonObject edited = answer.value(QStringLiteral("def")).toObject();
    fillSections(state, rows, edited, def, needsSections(edited),
                 answer.value(QStringLiteral("section")).toString(), QStringLiteral("unsaved"), context);
  } catch (const std::exception& e) {
    refuseEdit(state, rows, refusalText(e));
  }
}

std::vector<WingStation> wingStations(const CommandState& state, const EditedRows& rows) {
  std::vector<WingStation> stations = {{0.0, 0.0, 0.0, state.value(kRootChord)}};
  for (int i = 0; i < rows.count(state); ++i) {
    const CommandState row = rows.at(state, i);
    const WingStation from = stations.back();
    WingStation to;
    const double span = row.value(kSpan);
    const bool list = wingHasSections(state);
    to.chord = list && row.checked(kChordAsBefore) ? from.chord : row.value(kTipChord);
    const QString reference = list ? row.choice(kReference) : kQuarter;
    const double share = reference == kLeading    ? 0.0
                         : reference == kTrailing ? 1.0
                         : reference == kCustom   ? row.value(kReferenceRatio)
                                                  : 0.25;
    // The line at that share of the chords has the sweep.
    to.x = from.x + std::abs(span) * std::tan(row.value(kSweep)) + (share - 0.25) * (from.chord - to.chord);
    to.y = from.y + std::abs(span) * std::tan(row.value(kDihedral));
    to.z = from.z + span;
    stations.push_back(to);
  }
  return stations;
}

std::vector<EditedRows::Place> wingSectionPlaces(const CommandState& state, const EditedRows& rows,
                                                 const QJsonObject& info) {
  std::vector<EditedRows::Place> places;
  const QJsonArray panels = info.value(QStringLiteral("panels")).toArray();
  for (int i = 0; i < rows.count(state); ++i) {
    const QString id = rows.at(state, i).text(kSectionId);
    const auto panel = std::find_if(panels.begin(), panels.end(), [&id](const QJsonValue& each) {
      return each.toObject().value(QStringLiteral("id")).toString() == id;
    });
    if (panel == panels.end()) {
      continue;
    }
    // The station's line starts at the trailing edge; the leading edge is
    // its point farthest from there.
    std::optional<gp_Pnt> trailing;
    std::optional<gp_Pnt> leading;
    for (const QJsonValue& value : (*panel).toObject().value(QStringLiteral("station")).toArray()) {
      const QJsonArray at = value.toArray();
      if (at.size() != 3) {
        continue;
      }
      const gp_Pnt point(at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble());
      if (!trailing) {
        trailing = point;
      }
      if (!leading || point.SquareDistance(*trailing) > leading->SquareDistance(*trailing)) {
        leading = point;
      }
    }
    if (leading) {
      // Off the wing before its leading edge: the chord's handle lies the
      // other way.
      std::optional<gp_Dir> away;
      if (leading->Distance(*trailing) > 1e-9) {
        away = gp_Dir(gp_Vec(*trailing, *leading));
      }
      places.push_back({i, *leading, markText(rows.at(state, i)), away});
    }
  }
  return places;
}

QString wingShapeText(const CommandState& state, const EditedRows& rows) {
  const auto plainNumber = [](double value) { return QString::number(value, 'g', 10); };
  const QString root = airfoilProfileText(state, kRootPrefix);
  QString text;
  if (single(state)) {
    text = QStringLiteral("span %1, root %2, tip %3")
               .arg(plainNumber(state.value(kSpan)), root,
                    ownTip(state) ? airfoilProfileText(state, kTipPrefix) : QStringLiteral("as the root"));
  } else {
    text = QStringLiteral("%1 sections, span %2, root %3")
               .arg(QString::number(rows.count(state)), plainNumber(wingStations(state, rows).back().z), root);
  }
  int arcs = 0;
  for (int i = 0; i < rows.count(state); ++i) {
    arcs += hasArc(rows.at(state, i)) ? 1 : 0;
  }
  if (arcs > 0) {
    text += single(state) ? QStringLiteral(", elliptical chord") : QStringLiteral(", %1 elliptical").arg(arcs);
  }
  if (const QString tip = state.choice(kWingtip); !tip.isEmpty() && tip != kFlat) {
    text += QStringLiteral(", wingtip %1").arg(tip);
    if (wingTipAligned(state)) {
      text += QStringLiteral(" on %1").arg(state.choice(kAlignment));
    }
  }
  if (const QString symmetry = state.choice(kSymmetry); !symmetry.isEmpty() && symmetry != kHalf) {
    text += QStringLiteral(", symmetry %1").arg(symmetry);
  }
  return text;
}

} // namespace mitcad::cmd
