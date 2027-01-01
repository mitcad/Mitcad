// SPDX-License-Identifier: MIT
// Extrude and Revolve with all of the model's options (U4; reference/solid-features.md,
// "extrude" and "revolve"), laid out in panel sections: Type, Profiles,
// Operation (right below Profiles, mitcad#5244), Start, Direction, Extent,
// Taper, Profile Offset (mitcad#3211), Thin walls, and Objects (Local
// Bodies, Affected components) at the end.
// Extrude's Profiles also take one planar face of a body (mitcad#535), with
// the extents of sketch profiles (mitcad#2033); with Thin Extrude walls
// around that face's boundary loops, or along edges of one body
// (mitcad#3535).
#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <initializer_list>
#include <limits>
#include <optional>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include <QColor>
#include <QCoreApplication>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QKeySequence>
#include <QStringList>
#include <QtLogging>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "ExtrudeDragProxy.hpp"
#include "../framework/DefaultDistance.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ShownTargets.hpp"
#include "ProfilePicks.hpp"
#include "ReversedSign.hpp"
#include "SketchNormal.hpp"
#include "mitcad/geometry/datum.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kExtrudeCommandsChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Full"),
    QT_TRANSLATE_NOOP("Choice", "Angle"),
    QT_TRANSLATE_NOOP("Choice", "To Object"),
    // Sheet Walls (mitcad#3088).
    QT_TRANSLATE_NOOP("Choice", "Square to Sheet"),
    QT_TRANSLATE_NOOP("Choice", "Cutter's Walls"),
    QT_TRANSLATE_NOOP("Choice", "Square in Bends Only"),
    // Taper Edges (mitcad#3910).
    QT_TRANSLATE_NOOP("Choice", "All Edges"),
    QT_TRANSLATE_NOOP("Choice", "Selected Edges"),
};

namespace mitcad::cmd {
namespace {

const QString kDistance = QStringLiteral("distance");
const QString kToObject = QStringLiteral("to_object");
const QString kThroughAll = QStringLiteral("through_all");
const QString kToNext = QStringLiteral("to_next");
const QString kOneSide = QStringLiteral("one_side");
const QString kTwoSides = QStringLiteral("two_sides");
const QString kSymmetric = QStringLiteral("symmetric");
const QString kStartOffset = QStringLiteral("start_offset");
const QString kStartOffsetDefault = QStringLiteral("start_offset_default");
const QString kStartOffsetDefaultApplied = QStringLiteral("start_offset_default_applied");

const Choices kDirections = {{QStringLiteral("one_side"), QStringLiteral("One Side")},
                             {QStringLiteral("two_sides"), QStringLiteral("Two Sides")},
                             {QStringLiteral("symmetric"), QStringLiteral("Symmetric")}};
// To Next ends at the first face of the bodies ahead without a pick
// (GitHub mitcad/Mitcad#674); last, so that the earlier choices keep their
// places.
const Choices kExtents = {{QStringLiteral("distance"), QStringLiteral("Distance")},
                          {QStringLiteral("to_object"), QStringLiteral("To Object")},
                          {QStringLiteral("through_all"), QStringLiteral("All")},
                          {QStringLiteral("to_next"), QStringLiteral("To Next")}};
// Where the extrusion starts; a body face starts at the face or an offset
// from it, not at an object (mitcad#2033: the panel offers only these).
const Choices kStarts = {{QStringLiteral("profile_plane"), QStringLiteral("Profile Plane")},
                         {QStringLiteral("offset"), QStringLiteral("Offset")},
                         {QStringLiteral("object"), QStringLiteral("Object")}};
// Extent, Direction and Start as rows of icon buttons (mitcad#4784): ways
// of working of up to four options, each drawn by its own icon in
// app/icons; the buttons' tooltips are the options' labels.
const QHash<QString, QString> kExtentIcons = {{kDistance, QStringLiteral("extrude-extent-distance")},
                                              {kToObject, QStringLiteral("extrude-extent-to-object")},
                                              {kThroughAll, QStringLiteral("extrude-extent-all")},
                                              {kToNext, QStringLiteral("extrude-extent-to-next")}};
const QHash<QString, QString> kDirectionIcons = {{kOneSide, QStringLiteral("extrude-direction-one-side")},
                                                 {kTwoSides, QStringLiteral("extrude-direction-two-sides")},
                                                 {kSymmetric, QStringLiteral("extrude-direction-symmetric")}};
const QHash<QString, QString> kStartIcons = {
    {QStringLiteral("profile_plane"), QStringLiteral("extrude-start-profile-plane")},
    {QStringLiteral("offset"), QStringLiteral("extrude-start-offset")},
    {QStringLiteral("object"), QStringLiteral("extrude-start-object")}};
// Type the same way (mitcad#6089): a solid, or walls along the curves.
const QHash<QString, QString> kTypeIcons = {{QStringLiteral("solid"), QStringLiteral("extrude")},
                                            {QStringLiteral("thin"), QStringLiteral("extrude-type-thin")}};
const Choices kWalls = {{QStringLiteral("side1"), QStringLiteral("Side 1")},
                        {QStringLiteral("center"), QStringLiteral("Center")},
                        {QStringLiteral("side2"), QStringLiteral("Side 2")}};
// The walls a cut leaves in sheet metal (mitcad#3088, the model's
// `sheet_walls`): square to the sheet's faces (a new cut's default), the
// cutter's own, or, for a cut saved before the choice, square in the bends
// only (the field left out), offered only there.
const QString kSheetWallsBends = QStringLiteral("bends");
const Choices kSheetWalls = {{QStringLiteral("square"), QStringLiteral("Square to Sheet")},
                             {QStringLiteral("cutter"), QStringLiteral("Cutter's Walls")},
                             {kSheetWallsBends, QStringLiteral("Square in Bends Only")}};

// Whether the design has sheet metal bodies, for the Sheet Walls row.
bool designHasSheets(const CommandContext& context) {
  try {
    return !context.queryArray(QStringLiteral("sheet_bodies")).isEmpty();
  } catch (const std::exception&) {
    return false;
  }
}

// The Sheet Walls row of a cut in a design with sheet metal (mitcad#3088;
// Revolve's since mitcad#3377): its walls square to the sheet's faces, or
// the cutter's own.
InputDef sheetWallsInput() {
  return choiceInput(QStringLiteral("sheet_walls"), QObject::tr("Sheet Walls"), kSheetWalls, QStringLiteral("square"))
      .withTooltip(QObject::tr("Walls square to the sheet's faces, keeping its Flat Pattern, "
                               "or the cutter's own walls"))
      .withChoiceOffered([](const CommandState& state, const QString& walls) {
        return walls != kSheetWallsBends || state.checked(QStringLiteral("sheet_walls_saved_before"));
      })
      .withVisible([](const CommandState& state) {
        return state.choice(QStringLiteral("operation")) == QStringLiteral("cut") &&
               state.checked(QStringLiteral("design_has_sheets"));
      });
}

// The walls a cut leaves in sheet metal into its definition (mitcad#3088);
// a cut saved before the choice keeps leaving the field out until another
// is chosen.
void addSheetWalls(QJsonObject& def, const CommandState& state, bool cutting) {
  const QString walls = state.choice(QStringLiteral("sheet_walls"));
  if (cutting && state.checked(QStringLiteral("design_has_sheets")) && walls != kSheetWallsBends) {
    def.insert(QStringLiteral("sheet_walls"), walls);
  }
}

// The walls the cut chose in sheet metal (mitcad#3088): its stored choice;
// a cut saved before it, as it was, square in the bends only.
void loadSheetWalls(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  const bool stored = feature.contains(QStringLiteral("sheet_walls"));
  state.setChecked(QStringLiteral("design_has_sheets"), designHasSheets(context) || stored);
  const bool savedBefore = !stored && str(feature, "operation") == QStringLiteral("cut");
  state.setChecked(QStringLiteral("sheet_walls_saved_before"), savedBefore);
  state.setChoice(QStringLiteral("sheet_walls"), stored        ? str(feature, "sheet_walls")
                                                 : savedBefore ? kSheetWallsBends
                                                               : QStringLiteral("square"));
}

// --- Profile offsets (mitcad#3211): a solid Extrude's or Revolve's sketch
// profiles offset in their plane before the solid is built, the model's
// `profile_offset`; the sketch keeps its curves.

const QString kProfileOffset = QStringLiteral("profile_offset");
const QString kProfileOffsetSide = QStringLiteral("profile_offset_side");
const QString kInward = QStringLiteral("inward");
const Choices kOffsetSides = {{QStringLiteral("outward"), QStringLiteral("Outward")},
                              {QStringLiteral("inward"), QStringLiteral("Inward")}};

// The distance, and its direction once there is one; shown while `shown`.
QVector<InputDef> profileOffsetInputs(const std::function<bool(const CommandState&)>& shown) {
  return {valueInput(kProfileOffset, QObject::tr("Profile Offset"), ValueKind::Length, QStringLiteral("0 mm"))
              .withTooltip(QObject::tr("Moves the profile's boundaries in its plane first; a sketch keeps its "
                                       "curves, a face its body"))
              .withStepMinimum(0.0)
              .withVisible(shown),
          choiceInput(kProfileOffsetSide, QObject::tr("Offset Direction"), kOffsetSides, QStringLiteral("outward"))
              .withTooltip(QObject::tr("Outward grows the profiles and shrinks their holes; Inward does the opposite"))
              .withVisible([shown](const CommandState& state) {
                return shown(state) && state.value(kProfileOffset) != 0.0;
              })};
}

// The offset into the definition: none at zero; an empty or negative
// distance refused in words. One the panel cannot evaluate goes to the
// model, which says what is wrong with it.
std::optional<Built> addProfileOffset(QJsonObject& def, const CommandState& state) {
  const QString expression = state.expression(kProfileOffset);
  if (expression.isEmpty()) {
    return Built::failure(QObject::tr("Type a profile offset, or 0 mm for none."), kProfileOffset);
  }
  const double distance = state.value(kProfileOffset);
  if (distance < 0.0) {
    return Built::failure(QObject::tr("The profile offset must not be negative: choose Inward under Offset "
                                      "Direction to shrink the profiles."),
                          kProfileOffset);
  }
  if (distance == 0.0) {
    return std::nullopt;
  }
  QJsonObject offset{{QStringLiteral("distance"), expression}};
  if (state.choice(kProfileOffsetSide) == kInward) {
    offset.insert(QStringLiteral("inward"), true);
  }
  def.insert(kProfileOffset, offset);
  return std::nullopt;
}

void loadProfileOffset(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  const QJsonObject offset = feature.value(kProfileOffset).toObject();
  if (offset.isEmpty()) {
    return;
  }
  loadValue(state, kProfileOffset, offset.value(QStringLiteral("distance")), feature, context);
  state.setChoice(kProfileOffsetSide,
                  offset.value(QStringLiteral("inward")).toBool() ? kInward : QStringLiteral("outward"));
}

// Loops of a 3D sketch out of its sketch plane (mitcad#7383) go to the
// model as a profile of curves, which it does not offset: an offset typed
// before is refused at its row, which shows while it holds one.
std::optional<Built> refusedLoopOffset(const CommandState& state) {
  if (!nonZero(state, kProfileOffset)) {
    return std::nullopt;
  }
  return Built::failure(QObject::tr("A profile out of its sketch plane takes no Profile Offset: set it to 0."),
                        kProfileOffset);
}

// ", profiles offset 2 mm inward" for the log line; empty without one.
QString profileOffsetText(const CommandState& state) {
  const double distance = state.value(kProfileOffset);
  if (!std::isfinite(distance) || distance == 0.0) {
    return QString();
  }
  return QStringLiteral(", profiles offset %1 mm %2").arg(number(distance), state.choice(kProfileOffsetSide));
}

std::function<bool(const CommandState&)> choiceIs(const QString& id, const QString& value) {
  return [id, value](const CommandState& state) { return state.choice(id) == value; };
}

// --- Extrude

// A body face as the profile (mitcad#535): the face among the picked
// profiles, if any.
const SelectionItem* profileFace(const Selection& items) {
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::Face) {
      return &item;
    }
  }
  return nullptr;
}

bool hasProfileFace(const CommandState& state) {
  return profileFace(state.items(QStringLiteral("profiles"))) != nullptr;
}

// Body edges a thin extrusion's walls follow (mitcad#3535), or with Type
// Extrude the profile they bound (mitcad#5020), in Profiles alone: edges
// of one body, picked at one place (isEdgeItem, edgeJoins).
bool hasProfileEdges(const CommandState& state) {
  const Selection& items = state.items(QStringLiteral("profiles"));
  return std::any_of(items.begin(), items.end(), isEdgeItem);
}

// Profiles of a sketch on a cylindrical or conical face (mitcad#3593): the
// model raises or sinks them along the face's normals by a signed Distance
// on one side, from the face, without thin walls, a wrap or a profile
// offset (`developed_output`), with a taper or not (mitcad#4312); Flip and
// every operation apply. The
// panel keeps to those settings while such profiles are picked: a profile
// change that brings them sets the rows back to them, and each such row is
// hidden while it holds its supported setting. A stored or repeated
// setting the model refuses stays shown, with the model's words.
const QString kCurvedProfile = QStringLiteral("curved_profile");

bool curvedProfile(const CommandState& state) {
  return state.checked(kCurvedProfile);
}

// Local Bodies' tooltip: a Join or Intersect without picks leaves hidden
// bodies out (mitcad#8054).
QString localBodiesTooltip(const CommandState& state) {
  return hiddenTargetsLeftOut(state)
             ? QObject::tr("Bodies in the feature's component; none picked: all shown bodies")
             : QObject::tr("Bodies in the feature's component. Older cuts retain this local scope.");
}

// Whether the picked profiles or curves lie in a sketch on a curved face
// (the `sketch_surface` query's `surface` other than a plane); a face or a
// 3D sketch's do not. That query answers the face alone: the `sketch`
// query built the whole sketch's answer for it, at an edit's load and
// again after its roll-back (mitcad#5492: 0.15 to 0.45 s each of a dense
// design's Extrude edits).
bool onCurvedFace(const Selection& profiles, const CommandContext& context) {
  for (const SelectionItem& item : profiles) {
    if (item.kind != SelectKind::Profile && item.kind != SelectKind::SketchCurve) {
      continue;
    }
    try {
      const QString kind = context
                               .queryObject({{QStringLiteral("query"), QStringLiteral("sketch_surface")},
                                             {QStringLiteral("sketch"), item.owner}})
                               .value(QStringLiteral("surface"))
                               .toObject()
                               .value(QStringLiteral("kind"))
                               .toString();
      return !kind.isEmpty() && kind != QStringLiteral("plane");
    } catch (const std::exception&) {
      return false; // a 3D sketch, or one just taken back
    }
  }
  return false;
}

// Follows the profiles (mitcad#3593): whether they lie on a curved face,
// and with `reset` (a new Extrude, a profile change) the settings such
// profiles take: Extrude, One Side, from the profile plane, Distance, no
// wrap and no profile offset. An edit keeps what it loaded.
void followCurvedProfile(CommandState& state, const CommandContext& context, bool reset) {
  const bool curved = onCurvedFace(state.items(QStringLiteral("profiles")), context);
  if (curved != curvedProfile(state)) {
    qDebug().noquote() << (curved ? QStringLiteral("Extrude: profiles on a curved face: a distance along its normals")
                                  : QStringLiteral("Extrude: profiles on a plane"));
  }
  state.setChecked(kCurvedProfile, curved);
  if (!curved || !reset) {
    return;
  }
  QStringList changed;
  const auto choose = [&state, &changed](const QString& id, const QString& value, const QString& row) {
    if (state.choice(id) != value) {
      state.setChoice(id, value);
      changed << row;
    }
  };
  choose(QStringLiteral("type"), QStringLiteral("solid"), QStringLiteral("Type"));
  choose(QStringLiteral("start"), QStringLiteral("profile_plane"), QStringLiteral("Start"));
  choose(QStringLiteral("direction"), kOneSide, QStringLiteral("Direction"));
  choose(QStringLiteral("extent"), kDistance, QStringLiteral("Extent"));
  // A value set back to zero is evaluated again after the reaction; one not
  // evaluated yet (a new panel's) or not valid stays as it is, its row
  // shown.
  const auto zero = [&state, &changed](const QString& id, const QString& text, const QString& row) {
    if (nonZero(state, id)) {
      state.setText(id, text);
      state.setValue(id, std::numeric_limits<double>::quiet_NaN());
      changed << row;
    }
  };
  zero(kProfileOffset, defaultLengthText(QStringLiteral("0 mm"), context.lengthUnit()),
       QStringLiteral("Profile Offset"));
  if (!state.items(QStringLiteral("wrap")).isEmpty()) {
    state.items(QStringLiteral("wrap")).clear();
    changed << QStringLiteral("Wrap Onto");
  }
  if (!changed.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Extrude: profiles on a curved face, set back: %1")
                              .arg(changed.join(QStringLiteral(", ")));
  }
}

// A row hidden while the profiles lie on a curved face and it holds the
// one setting they take (mitcad#3593).
std::function<bool(const CommandState&)> unlessCurvedAt(const QString& id, const QString& value) {
  return [id, value](const CommandState& state) { return !curvedProfile(state) || state.choice(id) != value; };
}

// The starts the profiles take: a body face's extrusion starts at the face
// or an offset from it (mitcad#2033), walls along body edges at their
// plane or an offset from it (mitcad#3535).
Choices startChoices(const CommandState& state) {
  const bool onFace = hasProfileFace(state) || hasProfileEdges(state);
  Choices offered;
  for (const auto& [value, label] : kStarts) {
    if (!onFace || value != QStringLiteral("object")) {
      const QByteArray source = label.toUtf8();
      offered.append({value, QCoreApplication::translate("Choice", source.constData())});
    }
  }
  return offered;
}

// A Start the profiles do not take (Object, once they are a body face or
// body edges) set back to the first one they take, Profile Plane, as the
// profiles change (mitcad#4784): the Start row shows only the options
// offered, one of them pressed.
void keepOfferedStart(CommandState& state) {
  const QString start = state.choice(QStringLiteral("start"));
  const Choices offered = startChoices(state);
  if (offered.isEmpty() || std::any_of(offered.cbegin(), offered.cend(),
                                       [&start](const auto& option) { return option.first == start; })) {
    return;
  }
  state.setChoice(QStringLiteral("start"), offered.first().first);
  qDebug().noquote() << QStringLiteral("Extrude: Start set back to %1").arg(kStarts.first().second);
}

// Open sketch curves while Type is Extrude (mitcad#2594): a line, an arc,
// a spline or a curve of an open chain bounds no profile, and only a thin
// extrusion follows it. A click on one while Profiles are empty sets Type to
// Thin Extrude and takes it (thinForCurves); beside areas or a face it
// changes nothing and a note offers that (mitcad#8067,
// openCurveBesideProfiles). Which curves those are: openCurveTakes
// (SketchCurvePicks.hpp).

// What the state keeps of an open curve clicked with Type Extrude
// (mitcad#8067): the picks that a curve left out of Profiles, which come back
// with Type Extrude; and the curve clicked beside profiles or a face, whether
// it has an open end, and what Profiles held then, for the note under them
// (openCurveNote).
const QString kLeftOutPicks = QStringLiteral("profiles_left_out");
const QString kOpenCurve = QStringLiteral("open_curve");
const QString kOpenCurveBeside = QStringLiteral("open_curve_beside");
const QString kOpenCurveHasEnd = QStringLiteral("open_curve_has_end");
const QString kOpenCurveCurved = QStringLiteral("open_curve_curved"); // its sketch lies on a curved face: no walls

bool isCurveItem(const SelectionItem& item) {
  return item.kind == SelectKind::SketchCurve;
}

// Type set to Thin Extrude for an open curve that Profiles now hold alone.
void setThinForCurve(CommandState& state, qsizetype others) {
  state.setChoice(QStringLiteral("type"), QStringLiteral("thin"));
  qDebug().noquote() << QStringLiteral("Extrude Profiles: open sketch curve taken, Type set to Thin Extrude%1")
                            .arg(others > 0 ? QStringLiteral(" (%1 other picks left out)")
                                                  .arg(static_cast<qlonglong>(others))
                                            : QString());
}

// Profiles that hold a sketch curve while Type is Extrude (a click on an
// open curve while they were empty, or one selected before the command):
// Type becomes Thin Extrude, and Profiles keep the curves alone, since walls
// follow curves or profiles, not both (a profile or a face selected before
// the command with them is left out). With Type set to Thin Extrude first,
// the first curve clicked (`picked`) leaves them out the same way
// (mitcad#2594): before, the automatic profile stayed beside it, so that a
// curve of another sketch built nothing (an error of picks of several
// sketches) and one of the same sketch walled the profile too. A profile
// clicked after a curve stays. What is left out comes back with Type Extrude
// (profilesForType, mitcad#8067).
//
// Curves alone of several sketches are a profile assembled across them
// (mitcad#3212), which walls do not follow: Type goes back to Extrude.
void thinForCurves(CommandState& state, const SelectionItem* picked) {
  const Selection held = std::as_const(state).items(QStringLiteral("profiles"));
  const auto curves = std::count_if(held.begin(), held.end(), isCurveItem);
  if (curves == 0) {
    return;
  }
  if (curvesOfSeveralSketches(held)) {
    if (state.choice(QStringLiteral("type")) == QStringLiteral("thin")) {
      state.setChoice(QStringLiteral("type"), QStringLiteral("solid"));
      qDebug().noquote() << QStringLiteral("Extrude Profiles: curves of several sketches, Type set to Extrude");
    }
    return;
  }
  const bool thin = state.choice(QStringLiteral("type")) == QStringLiteral("thin");
  if (thin && (picked == nullptr || !isCurveItem(*picked) || curves != 1 || !held.contains(*picked))) {
    return;
  }
  Selection kept;
  Selection leftOut;
  for (const SelectionItem& item : held) {
    (isCurveItem(item) ? kept : leftOut).append(item);
  }
  if (thin && leftOut.isEmpty()) {
    return;
  }
  if (!leftOut.isEmpty()) {
    state.setItems(QStringLiteral("profiles"), kept);
    state.setItems(kLeftOutPicks, leftOut);
  }
  if (thin) {
    qDebug().noquote() << QStringLiteral("Extrude Profiles: sketch curve taken alone (%1 other picks left out)")
                              .arg(static_cast<qlonglong>(leftOut.size()));
    return;
  }
  setThinForCurve(state, leftOut.size());
}

// An open curve clicked with Type Extrude while Profiles hold areas or a
// face (mitcad#8067): Type and Profiles stay, the curve is taken out again,
// and the note under Profiles says why, with the button that takes it. A
// click slightly off an area so loses no picks. False for any other pick, and
// for a curve that Profiles did not take itself: a text's outline goes in as
// the whole text's profile (wholeTextProfile), which does close areas.
bool openCurveBesideProfiles(const SelectionItem& picked, CommandState& state, const CommandContext& context) {
  state.setItems(kOpenCurve, {});
  if (!isCurveItem(picked) || state.choice(QStringLiteral("type")) == QStringLiteral("thin")) {
    return false;
  }
  Selection held = std::as_const(state).items(QStringLiteral("profiles"));
  if (!held.contains(picked) || std::all_of(held.begin(), held.end(), isCurveItem)) {
    return false;
  }
  held.removeAll(picked);
  state.setItems(QStringLiteral("profiles"), held);
  const bool openEnd = hasOpenEnd(picked, context);
  state.setItems(kOpenCurve, {picked});
  state.setItems(kOpenCurveBeside, held);
  state.setChecked(kOpenCurveHasEnd, openEnd);
  state.setChecked(kOpenCurveCurved, onCurvedFace({picked}, context));
  qDebug().noquote() << QStringLiteral("Extrude Profiles: open sketch curve beside %1 picks left out%2")
                            .arg(static_cast<qlonglong>(held.size()))
                            .arg(openEnd ? QStringLiteral(", it has an open end") : QString());
  return true;
}

// The note under Profiles about that curve, until Profiles or Type change;
// the pointer over it shows the curve in the view.
InputNote openCurveNote(const CommandState& state) {
  InputNote note;
  const Selection& clicked = state.items(kOpenCurve);
  if (clicked.isEmpty() || state.choice(QStringLiteral("type")) == QStringLiteral("thin") ||
      state.items(QStringLiteral("profiles")) != state.items(kOpenCurveBeside)) {
    return note;
  }
  const bool line = clicked.first().geometry == QStringLiteral("line");
  if (state.checked(kOpenCurveHasEnd)) {
    note.text = line ? QObject::tr("This line has an open end, so it closes no area. Open Ends in the Sketch "
                                   "Palette shows where.")
                     : QObject::tr("This curve has an open end, so it closes no area. Open Ends in the Sketch "
                                   "Palette shows where.");
  } else {
    note.text = line ? QObject::tr("This line does not close an area.")
                     : QObject::tr("This curve does not close an area.");
  }
  if (!state.checked(kOpenCurveCurved)) {
    note.actions = {QObject::tr("Use Thin Extrude")};
  }
  note.hover = clicked;
  return note;
}

// The rows that follow Profiles, after every change of them: profiles on a
// curved face take a distance along its normals alone (mitcad#3593), Start
// drops Object for a body face or edges (mitcad#4784), Operation drops New
// Bodies and New Components for a body face (mitcad#7513).
void rowsFollowProfiles(CommandState& state, const CommandContext& context) {
  followCurvedProfile(state, context, true);
  keepOfferedStart(state);
  keepOfferedOperation(state, hasProfileFace(state));
}

// The note's button, Use Thin Extrude: walls along the curve alone.
void thinForOpenCurve(CommandState& state, const CommandContext& context) {
  const Selection curve = std::as_const(state).items(kOpenCurve);
  if (curve.isEmpty()) {
    return;
  }
  const Selection leftOut = std::as_const(state).items(QStringLiteral("profiles"));
  state.setItems(kOpenCurve, {});
  state.setItems(kLeftOutPicks, leftOut);
  state.setItems(QStringLiteral("profiles"), curve);
  setThinForCurve(state, leftOut.size());
  followProfilesSketch(state);
  rowsFollowProfiles(state, context);
}

// Type chosen in the panel. Back to Extrude, the profiles or the face that a
// curve left out come back and the curves, which Extrude does not follow, go
// (mitcad#8067). Profiles picked since stay; curves of several sketches are a
// profile of Extrude's own (mitcad#3212) and stay too.
void profilesForType(CommandState& state, const CommandContext& context) {
  state.setItems(kOpenCurve, {});
  if (state.choice(QStringLiteral("type")) == QStringLiteral("thin")) {
    return;
  }
  const Selection held = std::as_const(state).items(QStringLiteral("profiles"));
  if (curvesOfSeveralSketches(held)) {
    return;
  }
  const Selection leftOut = std::as_const(state).items(kLeftOutPicks);
  state.setItems(kLeftOutPicks, {});
  const auto curves = std::count_if(held.begin(), held.end(), isCurveItem);
  if (leftOut.isEmpty() || (curves == 0 && !held.isEmpty())) {
    return;
  }
  Selection profiles;
  for (const SelectionItem& item : held) {
    if (!isCurveItem(item)) {
      profiles.append(item);
    }
  }
  qsizetype back = 0;
  for (const SelectionItem& item : leftOut) {
    if (!profiles.contains(item) && profilesTake(item, profiles)) {
      profiles.append(item);
      ++back;
    }
  }
  state.setItems(QStringLiteral("profiles"), profiles);
  qDebug().noquote() << QStringLiteral("Extrude Profiles: %1 picks left out before are back, %2 sketch curves taken out")
                            .arg(static_cast<qlonglong>(back))
                            .arg(static_cast<qlonglong>(curves));
  followProfilesSketch(state);
  rowsFollowProfiles(state, context);
}

// The profiles' middle and the way they go: a face's middle and outward
// normal, body edges' middle and the way their walls or the areas they
// bound go (mitcad#3535, mitcad#5020, edgesBase), or the sketch's normal.
std::optional<std::pair<gp_Pnt, gp_Dir>> profileBase(const Selection& items, const CommandContext& context) {
  if (std::any_of(items.begin(), items.end(), isEdgeItem)) {
    return edgesBase(items, context);
  }
  if (const SelectionItem* face = profileFace(items)) {
    const auto frame = frameOf(*face, context);
    const auto center = centerOf({*face}, context);
    if (frame && center) {
      return std::make_pair(*center, frame->normal);
    }
    return std::nullopt;
  }
  return profileNormal(items, context);
}

// Where the extrusion starts: the profiles' middle, moved by a start offset.
std::optional<std::pair<gp_Pnt, gp_Dir>> extrudeBase(const CommandState& state,
                                                     const CommandContext& context) {
  auto base = profileBase(state.items(QStringLiteral("profiles")), context);
  if (!base) {
    return std::nullopt;
  }
  if (state.choice(QStringLiteral("start")) == QStringLiteral("offset")) {
    const double offset = state.value(QStringLiteral("start_offset"));
    if (std::isfinite(offset)) {
      base->first.Translate(gp_Vec(base->second) * offset);
    }
  }
  return base;
}

// --- A direction of the extrusion's own (mitcad#5760, GitHub
// mitcad/Mitcad#1797): the Along pick, a straight edge, an axis, a sketch
// line or a plane's normal, read when it is picked and saved as the
// model's fixed `direction` vector, without a link to the pick; the
// profiles stay in their plane, and the start offset goes along the
// sketch normal. An edited extrusion's saved direction (the panel's, or an
// import's, mitcad#543) is kept in "kept" until Along changes: a new pick
// replaces it, the row's clear button clears it and the extrusion goes
// along the sketch normal again.

const QString kAlong = QStringLiteral("along");

// The `world` placement of the occurrence the profiles are seen at: their
// component's coordinates, where the model's vector lies, into the design,
// where the view picks and draws; none when it is not known.
std::optional<gp_Trsf> profilesWorld(const Selection& profiles, const CommandContext& context) {
  if (profiles.isEmpty()) {
    return std::nullopt;
  }
  try {
    const QString path = profilesOccurrence(profiles, context);
    if (path.isEmpty()) {
      return gp_Trsf();
    }
    return occurrenceWorldIn(componentsOf(context).value(QStringLiteral("occurrences")).toArray(), path);
  } catch (const std::exception&) {
    return std::nullopt;
  }
}

// Whether the edited extrusion's own direction is kept (its `direction`).
bool keepsDirection(const CommandState& state) {
  return state.object(QStringLiteral("kept")).contains(QStringLiteral("direction"));
}

// The kept direction as a unit vector in the profiles' component; none
// without one, or for a vector of no length (the model says so).
std::optional<gp_Dir> keptDirection(const CommandState& state) {
  const QJsonArray vector = state.object(QStringLiteral("kept")).value(QStringLiteral("direction")).toArray();
  if (vector.size() != 3) {
    return std::nullopt;
  }
  const double x = vector[0].toDouble();
  const double y = vector[1].toDouble();
  const double z = vector[2].toDouble();
  const double length = std::sqrt(x * x + y * y + z * z);
  if (!std::isfinite(length) || length < 1e-12) {
    return std::nullopt;
  }
  return gp_Dir(x / length, y / length, z / length);
}

// The way an Along pick gives, in the design: a straight line's direction
// or a plane's (a planar face's) normal; none when it gives none.
std::optional<gp_Dir> pickedWay(const SelectionItem& item, const CommandContext& context) {
  if (isStraightLine(item)) {
    if (const auto axis = axisOf(item, context)) {
      return axis->second;
    }
    return std::nullopt;
  }
  if (const auto frame = frameOf(item, context)) {
    return frame->normal;
  }
  return std::nullopt;
}

// Which way the extrusion goes in the design before Flip and a negative
// distance turn it: the Along pick's way, turned to the sketch normal's
// side (a line's own sense depends on how it was drawn, so that Flip
// still turns it to the other side), else the kept direction moved into
// the design; none for the sketch normal, or for a pick that gives no way
// (`build` says so).
std::optional<gp_Dir> ownWay(const CommandState& state, const CommandContext& context) {
  const Selection& profiles = state.items(QStringLiteral("profiles"));
  const Selection& along = state.items(kAlong);
  if (!along.isEmpty()) {
    std::optional<gp_Dir> way = pickedWay(along.first(), context);
    if (!way) {
      return std::nullopt;
    }
    if (const auto base = profileBase(profiles, context); base && way->Dot(base->second) < 0.0) {
      way->Reverse();
    }
    return way;
  }
  std::optional<gp_Dir> kept = keptDirection(state);
  if (kept) {
    if (const auto world = profilesWorld(profiles, context)) {
      kept->Transform(*world);
    }
  }
  return kept;
}

// Whether the panel offers Along: for a solid of sketch profiles on a
// plane, from the profile plane or an offset, not wrapped. Shown whatever
// the settings while it holds a pick or the edited extrusion keeps its
// own direction, so that a pick can be cleared and a refused one is
// explained (`build`).
bool alongShown(const CommandState& state) {
  if (!state.items(kAlong).isEmpty() || keepsDirection(state)) {
    return true;
  }
  const Selection& profiles = state.items(QStringLiteral("profiles"));
  return state.choice(QStringLiteral("type")) == QStringLiteral("solid") && !profiles.isEmpty() &&
         std::all_of(profiles.begin(), profiles.end(),
                     [](const SelectionItem& item) { return item.kind == SelectKind::Profile; }) &&
         !curvedProfile(state) && state.choice(QStringLiteral("start")) != QStringLiteral("object") &&
         state.items(QStringLiteral("wrap")).isEmpty();
}

// What the Along row says while it holds no pick: the default, the sketch
// normal, or the edited extrusion's own direction.
std::pair<QString, QColor> alongEmptyText(const CommandState& state) {
  return {keepsDirection(state) ? QObject::tr("Saved direction") : QObject::tr("Sketch normal"), QColor()};
}

// Any change of Along ends the kept direction: a pick replaces it, a
// clear goes back to the sketch normal.
void alongChanged(CommandState& state, const CommandContext&) {
  QJsonObject kept = state.object(QStringLiteral("kept"));
  if (!kept.contains(QStringLiteral("direction"))) {
    return;
  }
  kept.remove(QStringLiteral("direction"));
  state.setObject(QStringLiteral("kept"), kept);
  qDebug().noquote() << (state.items(kAlong).isEmpty()
                             ? QStringLiteral("Extrude: saved direction cleared, along the sketch normal")
                             : QStringLiteral("Extrude: saved direction replaced by the Along pick"));
}

// The extrusion's own direction into its definition: the Along pick's
// way, in the profiles' component, else the kept one as it was. Refused
// in words, at Along, where the model has no such extrusion: a pick that
// gives no way or lies in the sketch plane, a start at an object, a wrap,
// profiles on a curved face.
std::optional<Built> addOwnDirection(QJsonObject& def, const CommandState& state, const CommandContext& model,
                                     bool wrapped) {
  const Selection& along = state.items(kAlong);
  if (!along.isEmpty()) {
    const std::optional<gp_Dir> way = ownWay(state, model);
    if (!way) {
      return Built::failure(QObject::tr("The selected item gives no direction: select a straight edge, an axis, "
                                        "a sketch line or a plane."),
                            kAlong);
    }
    const auto base = profileBase(state.items(QStringLiteral("profiles")), model);
    if (base && std::abs(way->Dot(base->second)) < 1e-6) {
      return Built::failure(QObject::tr("The selected direction lies in the sketch plane, so the profiles would not "
                                        "leave it: select a line or a plane that points out of the plane."),
                            kAlong);
    }
    gp_Dir local = *way;
    if (const auto world = profilesWorld(state.items(QStringLiteral("profiles")), model)) {
      local.Transform(world->Inverted());
    }
    const auto clean = [](double value) { return std::abs(value) < 1e-12 ? 0.0 : value; };
    def.insert(QStringLiteral("direction"), QJsonArray{clean(local.X()), clean(local.Y()), clean(local.Z())});
  } else if (keepsDirection(state)) {
    def.insert(QStringLiteral("direction"), state.object(QStringLiteral("kept")).value(QStringLiteral("direction")));
  }
  if (!def.contains(QStringLiteral("direction"))) {
    return std::nullopt;
  }
  if (state.choice(QStringLiteral("start")) == QStringLiteral("object")) {
    return Built::failure(QObject::tr("An extrusion along its own direction starts at the profile plane or an offset "
                                      "from it: clear Along, or choose another Start."),
                          kAlong);
  }
  if (wrapped) {
    return Built::failure(QObject::tr("A wrapped extrusion goes along the face's normals: clear Along, or clear Wrap "
                                      "Onto."),
                          kAlong);
  }
  if (curvedProfile(state)) {
    return Built::failure(QObject::tr("Profiles on a curved face rise along the face's normals: clear Along."),
                          kAlong);
  }
  return std::nullopt;
}

void followStartOffsetDefault(CommandState& state, const CommandContext& model) {
  const QString preferred = state.text(kStartOffsetDefault);
  if (preferred.isEmpty()) {
    return;
  }
  const QString start = state.choice(QStringLiteral("start"));
  const bool applied = state.checked(kStartOffsetDefaultApplied);
  if (start == QStringLiteral("offset") && !applied && state.value(kStartOffset) == 0.0) {
    state.setText(kStartOffset, preferred);
    state.setChecked(kStartOffsetDefaultApplied, true);
    qDebug().noquote() << QStringLiteral("Panel %1 %2: default distance %3")
                              .arg(QObject::tr("Extrude"), kStartOffset, preferred);
  } else if (start == QStringLiteral("object") && applied) {
    state.setText(kStartOffset, exactLengthText(0.0, model.lengthUnit()));
    state.setChecked(kStartOffsetDefaultApplied, false);
  } else {
    return;
  }
  // As for other inputs changed by a choice, evaluate again before previewing.
  state.setValue(kStartOffset, std::numeric_limits<double>::quiet_NaN());
}

// One side's direction kept when its Extent leaves Distance for All or To
// Next (mitcad#4566, GitHub mitcad/Mitcad#1595): a negative Distance (the
// arrow dragged through the start) turns the extrusion as Flip does, and
// All and To Next read no distance, so the negative sign goes into Flip
// and Distance keeps the side reversed (a linked expression negated, not
// measured). The first preview and OK go the same way as the distance did,
// so an automatic Cut stays Cut, and Distance comes back on the same side.
// To Object keeps the distance as it is (its bound decides where it goes),
// as do Two Sides and Symmetric, which have no Flip.
void keepSideOffDistance(CommandState& state, const CommandContext&) {
  const QString kind = state.choice(QStringLiteral("extent"));
  if (state.choice(QStringLiteral("direction")) != kOneSide || (kind != kThroughAll && kind != kToNext)) {
    return;
  }
  if (carrySignIntoFlip(state, QStringLiteral("distance"), QStringLiteral("flip"))) {
    qDebug().noquote() << QStringLiteral("Extrude: Extent kept the side, Distance %1, Flip %2")
                              .arg(state.text(QStringLiteral("distance")),
                                   state.checked(QStringLiteral("flip")) ? QStringLiteral("on")
                                                                         : QStringLiteral("off"));
  }
}

// One side's extent, as a two-sided extent's side or a one-sided extent.
QJsonObject sideOf(const CommandState& state, const QString& suffix, Built& error) {
  const QString kind = state.choice(QStringLiteral("extent") + suffix);
  QJsonObject side{{QStringLiteral("type"), kind}};
  if (kind == kDistance) {
    side.insert(QStringLiteral("distance"), state.expression(QStringLiteral("distance") + suffix));
  } else if (kind == kToObject) {
    if (state.items(QStringLiteral("object") + suffix).isEmpty()) {
      error = Built::failure(QObject::tr("Select the object the extent ends at."),
                             QStringLiteral("object") + suffix);
      return side;
    }
    side.insert(QStringLiteral("object"), objectOf(state, suffix));
    if (nonZero(state, QStringLiteral("offset") + suffix)) {
      side.insert(QStringLiteral("offset"), state.expression(QStringLiteral("offset") + suffix));
    }
  }
  if (nonZero(state, QStringLiteral("taper") + suffix)) {
    side.insert(QStringLiteral("taper"), state.expression(QStringLiteral("taper") + suffix));
  }
  return side;
}

// A new Extrude starts at zero (mitcad#2481, GitHub #698): while every
// distance that gives the solid its length is zero, it waits for one (one
// side or symmetric: its Distance; two sides: both, when both are
// distances), so the panel says so as a hint, not as the model's refusal.
// Any other span keeps its own rules (the model's, the two sides' overlap).
bool waitsForDistance(const CommandState& state) {
  const auto zero = [&state](const QString& suffix) {
    return state.choice(QStringLiteral("extent") + suffix) == kDistance &&
           state.value(QStringLiteral("distance") + suffix) == 0.0;
  };
  if (state.choice(QStringLiteral("direction")) == kTwoSides) {
    return zero(QString()) && zero(QStringLiteral("2"));
  }
  return zero(QString());
}

bool loadSide(const QJsonObject& side, CommandState& state, const QString& suffix,
              const QJsonObject& feature, const CommandContext& context) {
  const QString type = str(side, "type");
  state.setChoice(QStringLiteral("extent") + suffix, type);
  loadValue(state, QStringLiteral("distance") + suffix, side.value(QStringLiteral("distance")), feature, context);
  loadValue(state, QStringLiteral("offset") + suffix, side.value(QStringLiteral("offset")), feature, context);
  loadValue(state, QStringLiteral("taper") + suffix, side.value(QStringLiteral("taper")), feature, context);
  if (type == kToObject) {
    return loadObject(side.value(QStringLiteral("object")).toObject(), state, suffix, context);
  }
  return type == kDistance || type == kThroughAll || type == kToNext;
}

bool sideEditable(const QJsonObject& side, const CommandContext* context) {
  const QString type = str(side, "type");
  if (type == kToObject) {
    return context == nullptr || objectShowable(side.value(QStringLiteral("object")).toObject(), *context);
  }
  return type == kDistance || type == kThroughAll || type == kToNext;
}

// Taper Edges (mitcad#3910, GitHub mitcad/Mitcad#1349): beside each side's
// Taper Angle, All Edges (every wall leans, as before) or Selected Edges:
// sets of picked profile edges (curves of the profiles' sketch, or edges
// of the extruded face; with Thin Extrude also the sketch curves or body
// edges the walls follow, mitcad#4001), each set by the Taper Angle or by an Angle of its
// own typed in its row, the other walls straight. Side 2 has its own with
// Two Sides; a symmetric extrusion leans side 2 as side 1.
const QString kTaperEdges = QStringLiteral("taper_edges");
const QString kTaperSets = QStringLiteral("taper_sets");
const QString kAllEdges = QStringLiteral("all");
const QString kSelectedEdges = QStringLiteral("selected");
const Choices kTaperEdgeChoices = {{QStringLiteral("all"), QStringLiteral("All Edges")},
                                   {QStringLiteral("selected"), QStringLiteral("Selected Edges")}};

// Whether the profiles have walls Taper Edges can lean: sketch profiles
// (solid, or thin along their boundaries), a planar face (solid, or thin
// around its boundary, mitcad#4001), or Thin Extrude's sketch curves or
// body edges (mitcad#4001); not a solid of curves or edges, nor a wrap, nor
// a 3D sketch's loop out of its sketch plane (mitcad#7383), which the model
// takes as a profile of curves.
bool taperEdgesApply(const CommandState& state, const CommandContext& context) {
  const Selection& profiles = state.items(QStringLiteral("profiles"));
  if (profiles.isEmpty() || !state.items(QStringLiteral("wrap")).isEmpty() || holdsSpatialLoop(profiles, context)) {
    return false;
  }
  const bool thin = state.choice(QStringLiteral("type")) == QStringLiteral("thin");
  return std::none_of(profiles.begin(), profiles.end(), [thin](const SelectionItem& item) {
    return !thin && (item.kind == SelectKind::Edge || item.kind == SelectKind::SketchCurve);
  });
}

// Whether a pick may join a side's Taper Edges: a curve of the sketch of
// the profiles or of the curves thin walls follow, or an edge of the body
// of the extruded face or of the edges thin walls follow (mitcad#4001).
bool taperEdgeTakes(const SelectionItem& item, const CommandState& state) {
  const Selection& profiles = state.items(QStringLiteral("profiles"));
  if (profiles.isEmpty()) {
    return false;
  }
  const SelectionItem& first = profiles.first();
  if (item.kind == SelectKind::SketchCurve) {
    return (first.kind == SelectKind::Profile || first.kind == SelectKind::SketchCurve) && item.owner == first.owner;
  }
  return item.kind == SelectKind::Edge && (first.kind == SelectKind::Face || first.kind == SelectKind::Edge) &&
         item.owner == first.owner;
}

// A side's Taper Edges choice and its sets of picked edges (mitcad#3910).
QVector<InputDef> taperEdgeInputs(const QString& suffix, const QString& name,
                                  const std::function<bool(const CommandState&)>& taperShown,
                                  const CommandContext& context) {
  const QString taper = QStringLiteral("taper") + suffix;
  const QString choice = kTaperEdges + suffix;
  // Shown with a Taper Angle, or while edges are selected.
  const auto choiceShown = [taperShown, taper, choice, &context](const CommandState& s) {
    return taperShown(s) && (s.value(taper) != 0.0 || s.choice(choice) == kSelectedEdges) &&
           taperEdgesApply(s, context);
  };
  const auto setsShown = [choiceShown, choice](const CommandState& s) {
    return choiceShown(s) && s.choice(choice) == kSelectedEdges;
  };
  const QString taperLabel = name.isEmpty() ? QObject::tr("Taper Angle") : QObject::tr("Taper Angle %1").arg(name);
  return {
      choiceInput(choice, name.isEmpty() ? QObject::tr("Taper Edges") : QObject::tr("Taper Edges %1").arg(name),
                  kTaperEdgeChoices, kAllEdges)
          .withTooltip(QObject::tr("Lean every wall by the Taper Angle, or only the walls of the edges you select"))
          .withBesidePrevious()
          .withVisible(choiceShown),
      listInput(kTaperSets + suffix,
                name.isEmpty() ? QObject::tr("Tapered Edges") : QObject::tr("Tapered Edges %1").arg(name),
                {selectionInput(QStringLiteral("edges"), QObject::tr("Edges"),
                                SelectKind::SketchCurve | SelectKind::Edge, 1, 0)
                     .withTooltip(QObject::tr("Sketch curves or body edges whose walls lean; click one to remove it"))
                     .withPickRule(nullptr,
                                   [](const SelectionItem& item, const CommandState& row) {
                                     return taperEdgeTakes(item, row.whole());
                                   })
                     .withRefusedHint([](const SelectionItem&, const CommandState&) {
                       return QObject::tr("Taper Edges takes curves of the profiles' sketch, or edges of the body "
                                          "the profiles lie on.");
                     }),
                 valueInput(QStringLiteral("edge_taper"), QObject::tr("Angle"), ValueKind::Angle, QString())
                     .withTooltip(QObject::tr("An angle of these edges' own; empty: the Taper Angle"))
                     .withAuto([taperLabel](const CommandState&, const CommandContext&) { return taperLabel; })},
                QObject::tr("Add Set"), QObject::tr("Set %1"))
          .withVisible(setsShown),
  };
}

// Each side's Taper Edges into the feature (mitcad#3910): the sets of a
// side with Selected Edges, their own angles where typed; nothing for All
// Edges.
std::optional<Built> addTaperEdges(QJsonObject& def, const CommandState& state, const CommandContext& context,
                                   const QString& direction) {
  if (!taperEdgesApply(state, context)) {
    return std::nullopt;
  }
  QJsonObject taperEdges;
  for (const QString& suffix : {QString(), QStringLiteral("2")}) {
    if ((!suffix.isEmpty() && direction != kTwoSides) || state.choice(kTaperEdges + suffix) != kSelectedEdges) {
      continue;
    }
    const QString list = kTaperSets + suffix;
    QJsonArray sets;
    for (int i = 0; i < state.rows(list); ++i) {
      const CommandState row = state.row(list, i);
      const Selection& picks = row.items(QStringLiteral("edges"));
      if (picks.isEmpty()) {
        return Built::failure(QObject::tr("Select the edges whose walls lean, or set Taper Edges to All Edges."),
                              CommandState::rowKey(list, i, QStringLiteral("edges")));
      }
      QJsonArray curves;
      QJsonArray edges;
      for (const SelectionItem& item : picks) {
        (item.kind == SelectKind::SketchCurve ? curves : edges).append(item.name);
      }
      QJsonObject set;
      if (!curves.isEmpty()) {
        set.insert(QStringLiteral("curves"), curves);
      }
      if (!edges.isEmpty()) {
        set.insert(QStringLiteral("edges"), edges);
      }
      const QString own = row.expression(QStringLiteral("edge_taper"));
      if (!own.isEmpty()) {
        set.insert(QStringLiteral("taper"), own);
      }
      sets.append(set);
    }
    taperEdges.insert(suffix.isEmpty() ? QStringLiteral("side1") : QStringLiteral("side2"), sets);
  }
  if (!taperEdges.isEmpty()) {
    def.insert(kTaperEdges, taperEdges);
  }
  return std::nullopt;
}

// A stored extrusion's Taper Edges into the panel (mitcad#3910): each side
// with sets Selected Edges, its rows their picks and own angles.
void loadTaperEdges(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  const QJsonObject taperEdges = feature.value(kTaperEdges).toObject();
  const QJsonArray profiles = feature.value(QStringLiteral("profiles")).toArray();
  // The sketch of the profiles or of the curves thin walls follow, the
  // body of the face or of the edges thin walls follow (mitcad#4001).
  const QJsonObject thin = feature.value(QStringLiteral("thin")).toObject();
  const QJsonValue sketch =
      profiles.isEmpty() ? thin.value(QStringLiteral("curves")).toObject().value(QStringLiteral("sketch"))
                         : profiles.first().toObject().value(QStringLiteral("sketch"));
  const QJsonValue body = feature.contains(QStringLiteral("profile_face"))
                              ? feature.value(QStringLiteral("profile_face")).toObject().value(QStringLiteral("body"))
                              : thin.value(QStringLiteral("edges")).toObject().value(QStringLiteral("body"));
  for (const QString& suffix : {QString(), QStringLiteral("2")}) {
    const QString side = suffix.isEmpty() ? QStringLiteral("side1") : QStringLiteral("side2");
    if (!taperEdges.contains(side)) {
      continue;
    }
    const QJsonArray sets = taperEdges.value(side).toArray();
    const QString list = kTaperSets + suffix;
    state.setChoice(kTaperEdges + suffix, kSelectedEdges);
    state.setRows(list, std::max(1, static_cast<int>(sets.size())));
    for (int i = 0; i < static_cast<int>(sets.size()); ++i) {
      const QJsonObject set = sets[i].toObject();
      Selection items;
      if (set.contains(QStringLiteral("curves"))) {
        if (const auto curves =
                pathItems(QJsonObject{{QStringLiteral("sketch"), sketch},
                                      {QStringLiteral("curves"), set.value(QStringLiteral("curves"))}},
                          context)) {
          items += *curves;
        }
      }
      if (const auto edges = wallEdgeItems(
              QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("edges"), set.value(QStringLiteral("edges"))}},
              context)) {
        items += *edges;
      }
      state.setItems(CommandState::rowKey(list, i, QStringLiteral("edges")), items);
      loadValue(state, CommandState::rowKey(list, i, QStringLiteral("edge_taper")), set.value(QStringLiteral("taper")),
                feature, context);
    }
  }
}

QVector<InputDef> sideInputs(const QString& suffix, std::function<bool(const CommandState&)> shown,
                             const QString& name, const CommandContext& commandContext) {
  const QString extent = QStringLiteral("extent") + suffix;
  const auto when = [shown, extent](const QString& kind) {
    return [shown, extent, kind](const CommandState& s) { return shown(s) && s.choice(extent) == kind; };
  };
  // The first side's Extent hides while the profiles lie on a curved face
  // and hold Distance (mitcad#3593); Taper Angle stays, as such profiles
  // take a taper (mitcad#4312).
  const bool first = suffix.isEmpty();
  const auto extentShown = [shown, first, curvedAt = unlessCurvedAt(extent, kDistance)](const CommandState& s) {
    return shown(s) && (!first || curvedAt(s));
  };
  const QString taper = QStringLiteral("taper") + suffix;
  const auto taperShown = shown;
  QVector<InputDef> inputs = {
      choiceInput(extent, name.isEmpty() ? QObject::tr("Extent") : QObject::tr("Extent %1").arg(name),
                  kExtents, kDistance)
          .withChoiceIcons(kExtentIcons)
          .withTooltip(QObject::tr("How far it goes; To Next stops at the first face ahead, without a pick"))
          .withVisible(extentShown)
          // The first side's negative Distance kept as Flip (mitcad#4566).
          // Chosen by hand, the extent is no face click's any more
          // (mitcad#8068).
          .withOnChange(first ? std::function<void(CommandState&, const CommandContext&)>(
                                    [](CommandState& state, const CommandContext& model) {
                                      state.setChecked(QString::fromLatin1(kFaceEnd), false);
                                      keepSideOffDistance(state, model);
                                    })
                              : std::function<void(CommandState&, const CommandContext&)>()),
      // A new extrusion starts at zero, whatever the part's size
      // (mitcad#2481): the arrow is there from the start, and the first
      // distance typed or dragged makes the preview (`waitsForDistance`).
      valueInput(QStringLiteral("distance") + suffix,
                 name.isEmpty() ? QObject::tr("Distance") : QObject::tr("Distance %1").arg(name),
                 ValueKind::Length, QStringLiteral("0 mm"))
          // Or at Preferences › General › Default distance when one is set
          // (mitcad#3245): then the preview comes with the first profile.
          .withDefaultDistance()
          .withTooltip(QObject::tr("How far the profiles go from the start along the arrow; negative: the other way"))
          .withVisible(when(kDistance))
          .withManipulator([suffix](const CommandState& state,
                                    const CommandContext& context) -> std::optional<Manipulator> {
            auto base = extrudeBase(state, context);
            if (!base) {
              return std::nullopt;
            }
            // Along the extrusion's own direction where it has one
            // (mitcad#5760), from the start the sketch normal sets.
            gp_Dir direction = ownWay(state, context).value_or(base->second);
            const bool one = state.choice(QStringLiteral("direction")) == kOneSide;
            const bool turned = (one && state.checked(QStringLiteral("flip"))) || !suffix.isEmpty();
            if (turned) {
              direction.Reverse(); // side two goes against the normal
            }
            // A Two Sides arrow crosses the start to a negative distance,
            // which ends on the other side's side (mitcad#765). Stepped by
            // the profiles' size (mitcad#1431).
            Manipulator handle = arrow(base->first, direction);
            handle.scale = itemsScale(state.items(QStringLiteral("profiles")), context);
            // At zero (a new Extrude, mitcad#2481) it stands on the
            // profile: drawn clear of it, so that a click on the profile
            // still takes it away or adds it. The Start Offset's arrow
            // ends where this one starts and points the same way unless
            // this one is turned: drawn past it (mitcad#2508).
            handle.clearOfOrigin = true;
            if (!turned && state.choice(QStringLiteral("start")) == QStringLiteral("offset")) {
              handle.clearPast = 1;
            }
            return handle;
          }),
  };
  inputs += objectInputs(suffix, when(kToObject), true);
  // The second side's says so, as its Distance and Taper Angle do, so that
  // Where Used tells the two apart too (mitcad#3308).
  inputs.append(valueInput(QStringLiteral("offset") + suffix,
                           name.isEmpty() ? QObject::tr("Offset") : QObject::tr("Offset %1").arg(name),
                           ValueKind::Length, QStringLiteral("0 mm"))
                    .withTooltip(QObject::tr("How far beyond the object; negative: short of it"))
                    .withVisible(when(kToObject)));
  inputs.append(valueInput(taper,
                           name.isEmpty() ? QObject::tr("Taper Angle")
                                          : QObject::tr("Taper Angle %1").arg(name),
                           ValueKind::Angle, QStringLiteral("0 deg"))
                    .withTooltip(QObject::tr("Positive widens the profile away from the start"))
                    .withVisible(taperShown));
  // Taper Edges beside it, and the sets of edges it leans (mitcad#3910).
  inputs += taperEdgeInputs(suffix, name, taperShown, commandContext);
  return inputs;
}

} // namespace

CommandDef extrudeCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.extrude");
  def.name = QObject::tr("Extrude");
  def.icon = QStringLiteral("extrude");
  def.tooltip = QObject::tr("Pushes sketch profiles or a planar face into a solid");
  def.shortcut = QKeySequence(Qt::Key_E);
  def.keywords = {QStringLiteral("pad"), QStringLiteral("boss"), QStringLiteral("pocket"),
                  QStringLiteral("thin")};
  def.featureType = QStringLiteral("extrude");
  // Sketch, Profiles, Along and the other picks on their labels' rows
  // (mitcad#6089).
  def.compactSelectionRows = true;
  // Join where the tool touches a body, Cut where it goes into one, New
  // Body otherwise, until the user picks the operation (mitcad#289).
  def.autoOperation = true;
  def.autoOperationApplied = [](CommandState& state, const CommandContext& model) {
    profilesForAutoOperation(state, model); // mitcad#7363
    if (state.choice(QStringLiteral("operation")) == QStringLiteral("cut") &&
        !state.checked(QStringLiteral("cut_scope_legacy")) &&
        !state.checked(QStringLiteral("cut_scope_chosen"))) {
      // Automatic transitions use the same conversion-time visibility as a
      // first deliberate Cut, without freezing a transient choice as saved.
      initializeCutScope(state, model, true);
    }
  };
  // One side's direction (mitcad#2216): Flip, and a negative distance (the
  // arrow dragged through the start), each turn it. Two sides and a
  // symmetric extrusion have none to flip.
  def.toolDirection = [](const CommandState& state) {
    if (state.choice(QStringLiteral("direction")) != kOneSide) {
      return 0;
    }
    int direction = state.checked(QStringLiteral("flip")) ? -1 : 1;
    if (state.choice(QStringLiteral("extent")) == kDistance) {
      const double distance = state.value(QStringLiteral("distance"));
      if (!std::isfinite(distance) || distance == 0.0) {
        return 0;
      }
      if (distance < 0.0) {
        direction = -direction;
      }
    }
    return direction;
  };
  // Cut or Join chosen by hand that misses one way and works the other
  // turns Flip once (mitcad#2283).
  def.toolFlip = QStringLiteral("flip");
  const auto always = [](const CommandState&) { return true; };
  const auto thin = choiceIs(QStringLiteral("type"), QStringLiteral("thin"));
  const auto twoSides = choiceIs(QStringLiteral("direction"), kTwoSides);
  // No tooltip: the panel's row is its copy below, which gets its own.
  const InputDef startOffset = valueInput(kStartOffset, QObject::tr("Offset"), ValueKind::Length,
                                         QStringLiteral("0 mm"));
  auto operations = areaOperationInputs(hasProfileFace);
  operations[0].onChange = [](CommandState& state, const CommandContext& model) {
    // A Cut in a sheet metal face starts with the sketch's cutouts
    // (mitcad#7363).
    profilesForOperation(state, model);
    if (state.choice(QStringLiteral("operation")) == QStringLiteral("cut") &&
        !state.checked(QStringLiteral("cut_scope_legacy"))) {
      if (!state.checked(QStringLiteral("cut_scope_chosen")) ||
          state.object(QStringLiteral("cut_scope")).isEmpty() ||
          state.object(QStringLiteral("cut_scope")).value(QStringLiteral("initialize_on_cut")).toBool()) {
        // Conversion is a new cutting operation: sample visibility now,
        // never just because the feature's editor was opened.
        initializeCutScope(state, model, true);
      }
      state.setChecked(QStringLiteral("cut_scope_chosen"), true);
    }
  };
  operations[1].label = QObject::tr("Local Bodies");
  operations[1].tooltip = QObject::tr("Bodies in the feature's component. Older cuts retain this local scope.");
  operations[1].tooltipFor = localBodiesTooltip;
  operations[1].onChange = [](CommandState& state, const CommandContext&) {
    if (state.choice(QStringLiteral("operation")) != QStringLiteral("cut")) {
      // Automatic Join participants are bookkeeping; a body selection by
      // the user is a deliberate local target choice and must stay local.
      state.setChecked(QStringLiteral("cut_scope_legacy"), !state.items(QStringLiteral("objects")).isEmpty());
    }
  };
  const auto originalVisible = operations[1].visible;
  // A face's extrusion cuts the bodies of its own component (mitcad#535),
  // so do walls along body edges (mitcad#3535).
  operations[1].visible = [originalVisible](const CommandState& state) {
    return originalVisible(state) && (state.choice(QStringLiteral("operation")) != QStringLiteral("cut") ||
                                      state.object(QStringLiteral("cut_scope")).isEmpty() ||
                                      state.checked(QStringLiteral("cut_scope_legacy")) || hasProfileFace(state) ||
                                      hasProfileEdges(state));
  };
  def.inputs = {
      // The sketch whose regions Profiles hold (mitcad#3642, GitHub
      // mitcad/Mitcad#1234): the command fills it with the sketch it
      // started on, of the active component, and a click on its row lets
      // another sketch replace it (a region, a curve or a Browser row
      // standing for its sketch); Profiles keep the clicks otherwise
      // (chosenByClick). Another sketch empties Profiles and, with Manual
      // Profile Selection off, takes its outline set (ProfilePicks).
      selectionInput(QString::fromLatin1(kSketchInput), QObject::tr("Sketch"),
                     SelectKind::Sketch | SelectKind::Profile | SelectKind::SketchCurve, 0, 1)
          .withTooltip(QObject::tr("The sketch whose areas Profiles take"))
          .withConvert(sketchOfPick)
          .withSpatialLoops() // a click inside one stands for its sketch too (mitcad#7383)
          .withChosenByClick()
          // The sketch it holds is the one shown for the command: another
          // one chosen hides a sketch shown only for the command again and
          // shows the new one (mitcad#5378).
          .withShowsSketch()
          .withOnChange([](CommandState& state, const CommandContext& model) {
            sketchChosen(state, model);
            state.setItems(kLeftOutPicks, {}); // of the Sketch before
            followCurvedProfile(state, model, true);
            keepOfferedStart(state);
          }),
      // Off: a sketch chosen gives Profiles its outline set; on, its areas
      // wait for clicks. Kept from the last new extrusion's OK.
      checkInput(QString::fromLatin1(kManualProfiles), QObject::tr("Manual Profile Selection"), false)
          .withTooltip(QObject::tr("Leaves the sketch's areas for you to click instead of taking them all"))
          // The box carries its label, none in the labels' column
          // (mitcad#1162, mitcad#5827): the longest of the card's labels
          // took that column so wide that the values beside it (Distance,
          // Taper Angle) went under their labels in a card at its
          // default width.
          .withTextBeside()
          .withRemembered()
          // (Profiles changed so are a change of their own: their
          // reaction follows.)
          .withOnChange(manualProfilesChanged),
      choiceInput(QStringLiteral("type"), QObject::tr("Type"),
                  {{QStringLiteral("solid"), QStringLiteral("Extrude")},
                   {QStringLiteral("thin"), QStringLiteral("Thin Extrude")}},
                  QStringLiteral("solid"))
          .withChoiceIcons(kTypeIcons)
          .withTooltip(QObject::tr("A solid of the profiles, or walls along their curves"))
          .withOnChange(profilesForType)
          .withVisible(unlessCurvedAt(QStringLiteral("type"), QStringLiteral("solid"))),
      // A thin extrusion also takes sketch curves, open chains as well as
      // closed loops, instead of profiles (mitcad#463); a solid one a
      // planar face of a body instead (mitcad#535).
      // A whole sketch picked on its Browser row or timeline cell is its
      // outline set's unused regions (mitcad#2194, ProfilePicks).
      // With Type Extrude, a click on an open sketch curve sets Thin
      // Extrude and takes the curve while Profiles are empty (mitcad#2594,
      // thinForCurves); beside areas or a face it only offers that in the
      // note below (mitcad#8067). With Thin Extrude the first curve clicked
      // leaves out the profiles held.
      // Thin Extrude also takes the planar face (walls around its boundary
      // loops) and edges of one body, alone (mitcad#3535); Extrude edges of
      // one body, alone, whose closed loops in one plane bound the profile
      // (mitcad#5020).
      // A curve feature's curve is of the input's kinds only to be refused
      // with what to use instead (mitcad#5021, the pick rule below).
      selectionInput(QStringLiteral("profiles"), QObject::tr("Profiles"),
                     SelectKind::Profile | SelectKind::SketchCurve | SelectKind::Face | SelectKind::Sketch |
                         SelectKind::Edge | SelectKind::Feature,
                     1, 0)
          .withTooltip(QObject::tr("Profiles, one planar face, curves of sketches, or edges of one body"))
          .withAccepts([](const SelectionItem& item) {
            return item.kind != SelectKind::Feature && (item.kind != SelectKind::Face || isPlanar(item));
          })
          .withoutMeshes()
          // A 3D sketch's closed flat loops out of its sketch plane too, by
          // a click inside (mitcad#7383).
          .withSpatialLoops()
          // A whole sketch picked with Manual Profile Selection on is the
          // Sketch instead; the Sketch follows the sketch of the picks
          // (mitcad#3642).
          .withOnPick(
              [](const SelectionItem& picked, CommandState& state, const CommandContext& model) {
                if (manualSketchPick(picked, state, model)) {
                  state.setItems(kLeftOutPicks, {}); // of the Sketch before
                } else {
                  expandWholeSketches(state, model);
                }
                if (!openCurveBesideProfiles(picked, state, model)) {
                  thinForCurves(state, &picked);
                }
                followProfilesSketch(state);
              },
              false)
          // Profiles on a curved face take a distance along its normals
          // alone (mitcad#3593): the rows follow every change of them.
          .withOnChange(rowsFollowProfiles)
          .withMissingText([](const CommandState& state, const CommandContext& model) {
            const QString manual = manualProfilesNote(state);
            return manual.isEmpty() ? crossingNote(state, model) : manual;
          })
          .withPickRule(
              // A curve feature's curve too, only to be refused with what
              // to use instead (mitcad#5021, solidCurveFeatureHint).
              [](const CommandState&) -> SelectFilter {
                return SelectKind::Profile | SelectKind::SketchCurve | SelectKind::Face | SelectKind::Sketch |
                       SelectKind::Edge | SelectKind::Feature;
              },
              // A face alone, or sketch items (mitcad#868, ProfilePicks); a
              // 3D sketch's curves in its sketch plane (mitcad#1550). With
              // Type Extrude a sketch curve only when it bounds no profile
              // (mitcad#2594), whatever Profiles hold: its click sets Thin
              // Extrude, or beside profiles or a face offers it (mitcad#8067).
              // Edges of one body alone, with either Type (mitcad#3535,
              // mitcad#5020).
              [&context, thin](const SelectionItem& item, const CommandState& state) {
                if (item.kind == SelectKind::Feature) {
                  return false;
                }
                const Selection& held = state.items(QStringLiteral("profiles"));
                if (item.kind == SelectKind::Edge) {
                  return edgeJoins(item, held);
                }
                if (std::any_of(held.begin(), held.end(), isEdgeItem)) {
                  return false;
                }
                // A text's outline is the whole text (mitcad#4339,
                // wholeTextProfile), as a profile.
                if (isTextOutlinePick(item) && !thin(state)) {
                  return profilesTake(item, held) && planeCurveTakes(item, context);
                }
                if (item.kind == SelectKind::SketchCurve && !thin(state)) {
                  return openCurveTakes(item, context);
                }
                return profilesTake(item, held) && planeCurveTakes(item, context);
              })
          // With Type Extrude, a click on a text's outline is the whole text
          // as one profile that follows the text (mitcad#4339); inside a
          // letter, that region alone, as before.
          .withConvertNow([thin](const SelectionItem& item, const CommandState& state, const CommandContext&) {
            return thin(state) ? item : wholeTextProfile(item);
          })
          // Inside a letter, that letter, not the outline around it (a
          // stroke can be thinner than the outline's pick width).
          .withTextOutlinesBehindLetters()
          // Every letter of a text picked: the text (mitcad#7368).
          .withWholeTexts()
          // Where another shown sketch's region lies on the Sketch's (both
          // made of the same curves), the Sketch's region (mitcad#5378).
          .withProfilesFirstOf([](const CommandState& state) {
            const Selection& held = state.items(QString::fromLatin1(kSketchInput));
            return held.isEmpty() ? QString() : held.first().owner;
          })
          // A body's face beside sketch profiles is where the extrusion ends
          // (mitcad#8068, GitHub mitcad/Mitcad#2125): the extent's Object,
          // while no distance is given (faceEndsExtrude). Profiles on a
          // curved face go a distance only (mitcad#3593).
          .withRouted({QStringLiteral("object"),
                       [](const SelectionItem& item, const CommandState& state) {
                         return !curvedProfile(state) && faceEndsExtrude(item, state);
                       },
                       [](const SelectionItem& item, const CommandState& state) {
                         return state.checked(QString::fromLatin1(kFaceEnd)) &&
                                        state.items(QStringLiteral("object")).contains(item)
                                    ? QString()
                                    : QObject::tr("Extrude to this face");
                       },
                       endExtrudeAtFace})
          .withRefusedHint([&context, thin](const SelectionItem& item, const CommandState& state) {
            // A curve feature's curve (mitcad#5021); another feature's row
            // says nothing, as before.
            if (item.kind == SelectKind::Feature) {
              return isFeatureCurve(item) ? solidCurveFeatureHint(QObject::tr("Surface Extrude")) : QString();
            }
            if (const QString why = profileCurveRefusal(item, context); !why.isEmpty()) {
              return why;
            }
            // Body edges (mitcad#3535, mitcad#5020): of one body alone.
            const Selection& held = state.items(QStringLiteral("profiles"));
            if (item.kind == SelectKind::Edge) {
              return std::all_of(held.begin(), held.end(), isEdgeItem)
                         ? QObject::tr("Profiles holds edges of another body: select edges of one body.")
                         : QObject::tr("Profiles holds sketch items or a face, which body edges do not join: "
                                       "clear Profiles first.");
            }
            if (std::any_of(held.begin(), held.end(), isEdgeItem)) {
              return QObject::tr("Profiles holds body edges, which go alone: clear Profiles first.");
            }
            // A curve that bounds a profile, with Type Extrude (mitcad#2594).
            if (item.kind == SelectKind::SketchCurve && !thin(state)) {
              return QObject::tr("Extrude takes the areas that closed curves bound: click inside one. Thin "
                                 "Extrude follows the curves themselves, open ones too: set Type to Thin "
                                 "Extrude to select them.");
            }
            return profilesRefused(item, state.items(QStringLiteral("profiles")), isPlanar(item),
                                   ProfilesCommand::Extrude, state.choice(QStringLiteral("start")));
          }),
      // An open curve clicked beside the profiles (mitcad#8067): why it is
      // not in them, and the walls along it by a button.
      noteInput(kOpenCurve, openCurveNote, nullptr)
          .withNoteEdit([](int, CommandState& state, const CommandContext& model) { thinForOpenCurve(state, model); }),
  };
  // Operation right below Profiles (mitcad#5244), in sight when the panel
  // opens: an extrusion into a body is set to Cut without scrolling. A cut
  // in a design with sheet metal (mitcad#3088): its walls square to the
  // sheet's faces, or the cutter's own; right below Operation (mitcad#3729).
  // Local Bodies and the Affected components stay at the panel's end.
  def.inputs.append(operations[0]);
  def.inputs.append(sheetWallsInput());
  def.inputs += QVector<InputDef>{
      choiceInput(QStringLiteral("start"), QObject::tr("Start"), kStarts, QStringLiteral("profile_plane"))
          .withChoices(startChoices)
          .withChoiceIcons(kStartIcons)
          .withTooltip(QObject::tr(
              "Start away from the sketch plane, for example a solid on one side that does not touch the sketch"))
          .withVisible(unlessCurvedAt(QStringLiteral("start"), QStringLiteral("profile_plane")))
          .withOnChange(followStartOffsetDefault),
      InputDef(startOffset)
          .withTooltip(QObject::tr("Along the sketch normal from the start plane"))
          .withVisible([](const CommandState& s) {
            return s.choice(QStringLiteral("start")) != QStringLiteral("profile_plane");
          })
          .withOnChange([](CommandState& state, const CommandContext&) {
            state.setText(kStartOffsetDefault, QString());
          })
          .withManipulator([](const CommandState& state,
                              const CommandContext& model) -> std::optional<Manipulator> {
            if (state.choice(QStringLiteral("start")) != QStringLiteral("offset")) {
              return std::nullopt;
            }
            const auto base = profileBase(state.items(QStringLiteral("profiles")), model);
            if (!base) {
              return std::nullopt;
            }
            Manipulator handle = arrow(base->first, base->second);
            handle.scale = itemsScale(state.items(QStringLiteral("profiles")), model); // mitcad#1431
            // At zero on the profile, as the distance's arrow: drawn clear
            // of it, the distance's arrow past it (mitcad#2508).
            handle.clearOfOrigin = true;
            return handle;
          }),
      // The Offset's own Flip (mitcad#3416, GitHub mitcad/Mitcad#1148),
      // beside it wherever it is shown (an offset or an object start): an
      // action that reverses the signed Offset's expression, so that the
      // start moves to the other side of its start plane; the Flip below
      // still turns the extent. The Offset's text changes as if typed: the
      // saved offset stays the signed expression it always was.
      flipInput(QStringLiteral("start_offset_flip"), QObject::tr("Flip Start Offset"))
          .withFlipAction()
          .withBesidePrevious()
          .withTooltip(QObject::tr("Start on the other side of the start plane: reverses the sign of Offset"))
          .withVisible([](const CommandState& s) {
            return s.choice(QStringLiteral("start")) != QStringLiteral("profile_plane");
          })
          .withOnChange([](CommandState& state, const CommandContext&) {
            if (reverseValueSign(state, kStartOffset)) {
              state.setText(kStartOffsetDefault, QString());
            }
          }),
      // A point stands for the plane through it (mitcad#1329); a curved
      // face takes the profiles projected onto it (mitcad#1848).
      selectionInput(QStringLiteral("start_object"), QObject::tr("Start Object"),
                     kPlaneKinds | kPointKinds | kStraightLineKinds, 1, 1)
          .withTooltip(QObject::tr("The plane, face, point or straight line the profiles start at"))
          .withAccepts([](const SelectionItem& item) {
            return isPlanar(item) || item.kind == SelectKind::Face || isPointLike(item) || isStraightLine(item);
          })
          .withoutMeshes()
          .withPlanesByDepth() // another component's face before an origin plane behind it (mitcad#762)
          .withVisible(choiceIs(QStringLiteral("start"), QStringLiteral("object"))),
      // The way the profiles travel instead of the sketch normal
      // (mitcad#5760, GitHub mitcad/Mitcad#1797), right before Direction,
      // which keeps the sides: its vector saved at the pick, the empty row
      // saying the sketch normal or the edited extrusion's saved direction.
      [] {
        InputDef along =
            selectionInput(kAlong, QObject::tr("Along"), kPlaneKinds | kStraightLineKinds, 0, 1)
                .withTooltip(QObject::tr("The way the profiles travel instead of the sketch normal: a line or a plane"))
                .withAccepts([](const SelectionItem& item) { return isPlanar(item) || isStraightLine(item); })
                .withRefusedHint([](const SelectionItem&, const CommandState&) {
                  return QObject::tr("Along takes a straight edge, an axis, a sketch line or a plane: the profiles "
                                     "travel along it.");
                })
                .withoutMeshes()
                .withVisible(alongShown)
                .withOnChange(alongChanged);
        along.emptyShows = alongEmptyText;
        return along;
      }(),
      choiceInput(QStringLiteral("direction"), QObject::tr("Direction"), kDirections, kOneSide)
          .withChoiceIcons(kDirectionIcons)
          .withTooltip(QObject::tr("One Side, Two Sides with an extent each, or Symmetric: the same both ways"))
          .withVisible(unlessCurvedAt(QStringLiteral("direction"), kOneSide)),
      // Wrapped onto a cylinder or a cone (mitcad#473), as an emboss.
      selectionInput(QStringLiteral("wrap"), QObject::tr("Wrap Onto"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("A cylindrical or conical face to wrap the profiles onto"))
          .withAccepts([](const SelectionItem& item) {
            return item.geometry == QStringLiteral("cylinder") || item.geometry == QStringLiteral("cone");
          })
          .withoutMeshes()
          // Profiles on a curved face lie on their face already (mitcad#3593).
          // Nor along a direction of the extrusion's own (mitcad#5760),
          // while it holds no face.
          .withVisible([thin](const CommandState& s) {
            const bool held = !s.items(QStringLiteral("wrap")).isEmpty();
            return !thin(s) && !hasProfileFace(s) && !hasProfileEdges(s) &&
                   s.choice(QStringLiteral("direction")) == kOneSide &&
                   s.choice(QStringLiteral("start")) == QStringLiteral("profile_plane") &&
                   (!curvedProfile(s) || held) && ((s.items(kAlong).isEmpty() && !keepsDirection(s)) || held);
          }),
  };
  // Flip right after the first side's Distance (mitcad#5827), which it
  // turns; with To Object, where Distance hides, right after Extent.
  QVector<InputDef> firstSide = sideInputs(QString(), always, QString(), context);
  const auto distanceAt = std::find_if(firstSide.begin(), firstSide.end(), [](const InputDef& input) {
    return input.id == QLatin1String("distance");
  });
  firstSide.insert(distanceAt == firstSide.end() ? firstSide.end() : distanceAt + 1,
                   flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
                       .withVisible(choiceIs(QStringLiteral("direction"), kOneSide)));
  def.inputs += firstSide;
  def.inputs.append(choiceInput(QStringLiteral("measurement"), QObject::tr("Measurement"),
                                {{QStringLiteral("half"), QStringLiteral("Half Length")},
                                 {QStringLiteral("whole"), QStringLiteral("Whole Length")}},
                                QStringLiteral("half"))
                        .withTooltip(QObject::tr("Half Length: Distance goes each way from the start. Whole "
                                                 "Length: it is the total"))
                        .withVisible([](const CommandState& s) {
                          return s.choice(QStringLiteral("direction")) == kSymmetric &&
                                 s.choice(QStringLiteral("extent")) == kDistance;
                        })
                        // A new extrusion starts at the Measurement of the
                        // last new symmetric one's OK (mitcad#4294); an edit
                        // loads its own.
                        .withRemembered());
  def.inputs += sideInputs(QStringLiteral("2"), twoSides, QStringLiteral("2"), context);
  // The profiles offset in their plane (mitcad#3211): a solid of sketch
  // profiles or of a planar body face (mitcad#3903), not thin walls or a
  // wrapped extrusion; nor profiles on a curved face, while they hold none
  // (mitcad#3593).
  // Nor a profile of body edges (mitcad#5020), nor a 3D sketch's loop out
  // of its sketch plane, while it holds none (mitcad#7383).
  def.inputs += profileOffsetInputs([&context, thin](const CommandState& s) {
    return !thin(s) && s.items(QStringLiteral("wrap")).isEmpty() && !hasProfileEdges(s) &&
           (s.value(kProfileOffset) != 0.0 ||
            (!curvedProfile(s) && !holdsSpatialLoop(s.items(QStringLiteral("profiles")), context)));
  });
  def.inputs.append(choiceInput(QStringLiteral("wall"), QObject::tr("Wall Location"), kWalls,
                                QStringLiteral("side1"))
                        .withTooltip(QObject::tr("Side 1 lies away from the profile's material, or right of an open curve"))
                        .withVisible(thin));
  def.inputs.append(valueInput(QStringLiteral("thickness"), QObject::tr("Wall Thickness"),
                               ValueKind::Length, QStringLiteral("1 mm")).withStepMinimum(0.0, true)
                        .withTooltip(QObject::tr("How thick the thin wall along the profile's curves is"))
                        .withVisible(thin));
  const auto thinTwo = [thin, twoSides](const CommandState& s) { return thin(s) && twoSides(s); };
  def.inputs.append(choiceInput(QStringLiteral("wall2"), QObject::tr("Wall Location 2"), kWalls,
                                QStringLiteral("side1"))
                        .withTooltip(QObject::tr("The second side's wall: Side 1 lies away from the profile's "
                                                 "material"))
                        .withVisible(thinTwo));
  def.inputs.append(valueInput(QStringLiteral("thickness2"), QObject::tr("Wall Thickness 2"),
                               ValueKind::Length, QStringLiteral("1 mm")).withStepMinimum(0.0, true)
                        .withTooltip(QObject::tr("How thick the thin wall of the second side is"))
                        .withVisible(thinTwo));
  // Local Bodies and the Affected components stay at the panel's end
  // (mitcad#5244): their lists are tall and would push the extent out of
  // sight; Operation and Sheet Walls are right below Profiles above.
  def.inputs += operations.mid(1);
  def.inputs.append(cutTargetsInput([](const CommandState& state) {
    return state.choice(QStringLiteral("operation")) == QStringLiteral("cut") &&
           !state.object(QStringLiteral("cut_scope")).isEmpty() &&
           !state.checked(QStringLiteral("cut_scope_legacy")) && !hasProfileFace(state) && !hasProfileEdges(state);
  }));
  // A join of several bodies keeps the looks of the faces of those merged
  // into the first (mitcad#5763), as Combine's Keep Appearances
  // (mitcad#5759).
  def.inputs.append(
      checkInput(QStringLiteral("keep_appearances"), QObject::tr("Keep Appearances"), false)
          .withTextBeside() // mitcad#6089, as Manual Profile Selection
          .withTooltip(QObject::tr("The faces of the bodies joined into the first keep their appearances; off: "
                                   "the first's"))
          .withVisible([](const CommandState& state) {
            return state.choice(QStringLiteral("operation")) == QStringLiteral("join");
          }));
  // A face selected before the command goes to Profiles when it is planar
  // and not a mesh body's (a cylinder or cone to Wrap Onto). Any other
  // stays the profile all the same, so that the panel says why it is
  // refused and no unused profile stands in for it (mitcad#535).
  def.preselected = [](const Selection& before, CommandState& state, const CommandContext&) {
    Selection& profiles = state.items(QStringLiteral("profiles"));
    if (!profiles.isEmpty()) {
      return;
    }
    for (const SelectionItem& item : before) {
      const bool refused = item.geometry == QStringLiteral("mesh") || !isPlanar(item);
      if (item.kind == SelectKind::Face && refused && !state.items(QStringLiteral("wrap")).contains(item)) {
        profiles.append(item);
        qDebug().noquote() << QStringLiteral("Extrude: %1 is no planar face, refused as the profile")
                                  .arg(item.logDescription());
        return;
      }
    }
  };
  // The panel's Undo takes back the click on a face that the extrusion ends at
  // (mitcad#8068), nothing else: the distance and an empty Object again.
  def.undo = [](CommandState& state, const CommandContext&) { return undoFaceEnd(state); };
  // The outline set of the newest sketch: a plate less its holes, every
  // separate outline (mitcad#2194); why not, when its closed curves cross.
  def.note = crossingNote;
  def.init = [minimum = startOffset.stepMinimum, above = startOffset.stepAboveMinimum](
                 CommandState& state, const CommandContext& model) {
    // The preference supplies a start only after choosing Offset (mitcad#3731).
    if (state.startsNewFeature()) {
      state.setText(kStartOffsetDefault, defaultDistanceStart(savedDefaultDistance(), model.lengthUnit(),
                                                              minimum, above));
    }
    // Open sketch curves selected before the command: walls along them
    // (mitcad#2594).
    thinForCurves(state, nullptr);
    // The active component's newest sketch's outline set, or with Manual
    // Profile Selection on its Sketch alone (mitcad#3642).
    startSketchProfiles(state, model);
    // Profiles on a curved face (mitcad#3593): the settings they take.
    followCurvedProfile(state, model, true);
    // The Sheet Walls row shows for a cut where there is sheet metal
    // (mitcad#3088).
    state.setChecked(QStringLiteral("design_has_sheets"), designHasSheets(model));
    // What the view hides now (mitcad#475): targets hidden there start
    // unchecked when the previews find them. Editing a cut keeps its stored
    // scope (no snapshot there), and the model's discovery never depends on
    // the light bulbs.
    initializeCutScope(state, model, true);
  };
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    return cutTargetsReported(report, state, state.choice(QStringLiteral("operation")) == QStringLiteral("cut"),
                              QStringLiteral("Extrude"));
  };
  // Thin walls follow sketch curves too, so a sketch of open curves is
  // enough (mitcad#463), a 3D sketch's too (mitcad#1550); a body's planar
  // face is a profile too (mitcad#535).
  def.enabled = [&context] { return hasProfiles(context) || hasSketches(context, true) || hasBodies(context); };
  // The view's context menu (mitcad#494) offers it for profiles and sketch
  // curves, and for one planar face, which the face alone completes: it is
  // the profile, not only where the extrusion goes.
  def.offeredFor = [](const Selection& selection) {
    const auto faces = std::count_if(selection.begin(), selection.end(),
                                     [](const SelectionItem& item) { return item.kind == SelectKind::Face; });
    return faces == 0 || (faces == 1 && selection.size() == 1);
  };
  def.completes = [](const Selection&) { return true; };

  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const Selection& picked = state.items(QStringLiteral("profiles"));
    // A planar face of a body as the profile (mitcad#535), alone.
    const SelectionItem* face = profileFace(picked);
    QString sketch;
    if (face != nullptr) {
      if (picked.size() > 1) {
        return Built::failure(QObject::tr("Select one planar face, or profiles of one sketch, not both."),
                              QStringLiteral("profiles"));
      }
      if (face->geometry == QStringLiteral("mesh")) {
        return Built::failure(QObject::tr("Extrude takes a planar face of a solid or surface body; the "
                                          "selected face is a mesh body's (triangles without surfaces)."),
                              QStringLiteral("profiles"));
      }
      // A face whose kind is unknown (one no longer on its body) is left to
      // the model, which says whether it is there; an edited extrusion's
      // face has its kind from where the feature finds it (`rolledBack`).
      if (!face->geometry.isEmpty() && !isPlanar(*face)) {
        return Built::failure(QObject::tr("Extrude takes a planar face; the selected face is not planar."),
                              QStringLiteral("profiles"));
      }
    }
    const bool thinType = state.choice(QStringLiteral("type")) == QStringLiteral("thin");
    // Body edges a thin extrusion's walls follow (mitcad#3535), or whose
    // closed loops bound Extrude's profile (mitcad#5020): edges of one
    // body, alone. Open ones or ones in no one plane the model refuses
    // with Type Extrude, its words naming Surface Extrude.
    Selection edges;
    for (const SelectionItem& item : picked) {
      if (isEdgeItem(item)) {
        edges.append(item);
      }
    }
    if (!edges.isEmpty()) {
      if (edges.size() != picked.size()) {
        return Built::failure(QObject::tr("Select body edges alone, without profiles, curves or a face."),
                              QStringLiteral("profiles"));
      }
      for (const SelectionItem& edge : edges) {
        if (edge.owner != edges.first().owner) {
          return Built::failure(QObject::tr("Select edges of one body."), QStringLiteral("profiles"));
        }
      }
    }
    // Curves alone of several sketches (mitcad#3212): a profile assembled
    // across them, which the model joins and cuts at their joins.
    const bool across = face == nullptr && edges.isEmpty() && curvesOfSeveralSketches(picked);
    if (face == nullptr && edges.isEmpty() && !across) {
      sketch = oneSketch(picked, result, QStringLiteral("profiles"), model);
      if (sketch.isEmpty()) {
        return result;
      }
    }
    // Sketch curves, for walls along them (mitcad#463), or profiles.
    Selection profiles;
    const QJsonArray curves = names(picked, SelectKind::SketchCurve);
    for (const SelectionItem& item : picked) {
      if (item.kind == SelectKind::Profile) {
        profiles.append(item);
      }
    }
    // A face with Thin Extrude: walls around its boundary loops
    // (mitcad#3535), as around a sketch profile's.
    if (across && thinType) {
      return Built::failure(QObject::tr("Thin Extrude follows the curves of one sketch; curves of several "
                                        "sketches make a profile for Extrude."),
                            QStringLiteral("profiles"));
    }
    // A sketch on a curved face raises or sinks its areas (mitcad#3593).
    if (curvedProfile(state) && !curves.isEmpty()) {
      return Built::failure(QObject::tr("A sketch on a curved face extrudes the areas its closed curves bound, "
                                        "not the curves: click inside one."),
                            QStringLiteral("profiles"));
    }
    if (!curves.isEmpty() && !thinType && !across) {
      return Built::failure(QObject::tr("Only a thin extrusion follows sketch curves."),
                            QStringLiteral("profiles"));
    }
    if (!curves.isEmpty() && !profiles.isEmpty()) {
      return Built::failure(QObject::tr("Select profiles or sketch curves, not both."),
                            QStringLiteral("profiles"));
    }
    // A 3D sketch's loops out of its sketch plane (mitcad#7383): a profile
    // of their curves, a solid or the walls along its boundary.
    QJsonArray loops;
    if (const QString refused = spatialLoopEntries(profiles, state, model, loops); !refused.isEmpty()) {
      return Built::failure(refused, QStringLiteral("profiles"));
    }
    // Zero, as a new Extrude starts (mitcad#2481): no preview and OK off
    // until a distance is typed or the arrow dragged, said as a hint.
    if (waitsForDistance(state)) {
      return Built::asking(QObject::tr("Type a distance or drag the arrow."), QStringLiteral("distance"));
    }
    const QString direction = state.choice(QStringLiteral("direction"));
    QJsonObject extent;
    if (direction == kTwoSides) {
      const QJsonObject side1 = sideOf(state, QString(), result);
      const QJsonObject side2 = sideOf(state, QStringLiteral("2"), result);
      if (!result.error.isEmpty()) {
        return result;
      }
      extent = {{QStringLiteral("type"), kTwoSides},
                {QStringLiteral("side1"), side1},
                {QStringLiteral("side2"), side2}};
      // Signed distances (mitcad#765): a negative one ends on the other
      // side's side, so 50 and -30 make a solid from 30 to 50 off the
      // sketch, and the two must leave a length between their ends. An
      // edited feature saved without them whose own distances are negative
      // (an imported one's sizes, `load`) keeps its meaning.
      if (!state.object(QStringLiteral("kept")).value(QStringLiteral("unsigned_two_sides")).toBool()) {
        const bool distances = state.choice(QStringLiteral("extent")) == kDistance &&
                               state.choice(QStringLiteral("extent2")) == kDistance;
        const double d1 = state.value(QStringLiteral("distance"));
        const double d2 = state.value(QStringLiteral("distance2"));
        if (distances && std::isfinite(d1) && std::isfinite(d2) && !(d1 + d2 > 0.0)) {
          return Built::failure(QObject::tr("The two sides overlap: Distance and Distance 2 must add up to "
                                            "more than zero (a negative distance ends on the other side)"),
                                QStringLiteral("distance2"));
        }
        extent.insert(QStringLiteral("signed"), true);
      }
    } else {
      extent = sideOf(state, QString(), result);
      if (!result.error.isEmpty()) {
        return result;
      }
      if (direction == kSymmetric) {
        const QString kind = state.choice(QStringLiteral("extent"));
        if (kind == kToNext) {
          return Built::failure(QObject::tr("A symmetric extrusion does not take To Next. Set Extent to To Object "
                                            "to stop at a face."),
                                QStringLiteral("extent"));
        }
        if (kind == kDistance) {
          extent.insert(QStringLiteral("type"), kSymmetric);
          if (state.choice(QStringLiteral("measurement")) == QStringLiteral("whole")) {
            extent.insert(QStringLiteral("full_length"), true);
          }
        } else {
          // All, and To Object (mitcad#6958): as far on the other side of
          // the start as to the object, whichever side it lies on.
          extent.insert(QStringLiteral("both_sides"), true);
        }
      }
    }
    // Objects picked in another occurrence than the profiles (a face or a
    // body of another component) go with their bodies' links (mitcad#762).
    const QString here = linksOccurrence(picked, state, model);
    QJsonObject links;
    // One link per body: the same body picked in two occurrences is refused.
    const auto twice = [&model](const SelectionItem& item) {
      return QObject::tr("Pick both objects in the same occurrence of %1.")
          .arg(componentName(occurrenceComponent(item.occurrence, model), model));
    };
    for (const QString& suffix : {QString(), QStringLiteral("2")}) {
      const bool side = suffix.isEmpty() || direction == kTwoSides;
      const Selection& objects = state.items(QStringLiteral("object") + suffix);
      if (!side || state.choice(QStringLiteral("extent") + suffix) != kToObject || objects.isEmpty()) {
        continue;
      }
      // Another component's construction plane: no link carries it
      // (mitcad#772).
      const QString foreign = foreignPlane(objects.first(), picked, state, model);
      if (!foreign.isEmpty()) {
        return Built::failure(foreign, QStringLiteral("object") + suffix);
      }
      // A point or a line of another occurrence: no link carries it, and a
      // line must lie in a plane parallel to the profiles (mitcad#1329).
      const QString foreignAt = foreignPoint(objects.first(), here);
      if (!foreignAt.isEmpty()) {
        return Built::failure(foreignAt, QStringLiteral("object") + suffix);
      }
      const QString slanted = slantedLine(objects.first(), picked, model);
      if (!slanted.isEmpty()) {
        return Built::failure(slanted, QStringLiteral("object") + suffix);
      }
      if (!addObjectLink(links, objects.first(), here)) {
        return Built::failure(twice(objects.first()), QStringLiteral("object") + suffix);
      }
    }
    const QString start = state.choice(QStringLiteral("start"));
    if (face != nullptr) {
      // Every extent of sketch profiles along the face's normal, each side
      // with its taper (mitcad#541): distances, up to an object, of the
      // face's own body or another, and through all (mitcad#2033); from
      // the face or an offset from it, which the Start offers alone.
      if (start == QStringLiteral("object")) {
        return Built::failure(QObject::tr("An extrusion of a face starts at the face or an offset from it."),
                              QStringLiteral("start"));
      }
    }
    // Walls along body edges, and a profile of them, start in the edges'
    // plane or an offset from it (mitcad#3535, mitcad#5020).
    if (!edges.isEmpty() && start == QStringLiteral("object")) {
      return Built::failure(QObject::tr("An extrusion of edges starts at the edges' plane or an offset from it."),
                            QStringLiteral("start"));
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("extrude")}, {QStringLiteral("extent"), extent}};
    if (face != nullptr) {
      result.def.insert(QStringLiteral("profile_face"), face->reference());
    } else if (!edges.isEmpty() && !thinType) {
      // The areas the edges' closed loops bound (mitcad#5020), in the
      // order picked.
      result.def.insert(QStringLiteral("profile_edges"),
                        QJsonObject{{QStringLiteral("body"), edges.first().owner},
                                    {QStringLiteral("edges"), names(edges, SelectKind::Edge)}});
    } else if (across) {
      // Each sketch's curves as picked, unchained (mitcad#3212).
      result.def.insert(QStringLiteral("profile_curves"), profileCurvesOf(picked, false));
    } else if (!loops.isEmpty()) {
      result.def.insert(QStringLiteral("profile_curves"), loops);
    } else if (curves.isEmpty() && edges.isEmpty()) {
      result.def.insert(QStringLiteral("profiles"), profileRefsOf(profiles, state, model));
    }
    if (start == QStringLiteral("offset")) {
      result.def.insert(QStringLiteral("start"),
                        QJsonObject{{QStringLiteral("type"), QStringLiteral("offset")},
                                    {QStringLiteral("offset"), state.expression(QStringLiteral("start_offset"))}});
    } else if (start == QStringLiteral("object")) {
      // To Next finds the bodies ahead of the profile's plane (GitHub
      // mitcad/Mitcad#674).
      const bool next = state.choice(QStringLiteral("extent")) == kToNext ||
                        (direction == kTwoSides && state.choice(QStringLiteral("extent2")) == kToNext);
      if (next) {
        return Built::failure(QObject::tr("To Next starts at the profile plane or an offset from it."),
                              QStringLiteral("start"));
      }
      const Selection& object = state.items(QStringLiteral("start_object"));
      if (object.isEmpty()) {
        return Built::failure(QObject::tr("Select the plane the extrusion starts at."),
                              QStringLiteral("start_object"));
      }
      // A planar face of another occurrence goes as a face, whose body
      // the model takes by its link (a plane reference takes no link).
      const SelectionItem& item = object.first();
      const QString foreign = foreignPlane(item, picked, state, model);
      if (!foreign.isEmpty()) {
        return Built::failure(foreign, QStringLiteral("start_object"));
      }
      const QString foreignAt = foreignPoint(item, here);
      if (!foreignAt.isEmpty()) {
        return Built::failure(foreignAt, QStringLiteral("start_object"));
      }
      const QString slanted = slantedLine(item, picked, model);
      if (!slanted.isEmpty()) {
        return Built::failure(slanted, QStringLiteral("start_object"));
      }
      QJsonObject plane{{QStringLiteral("type"), QStringLiteral("plane")},
                        {QStringLiteral("plane"), item.reference()}};
      if (isPointLike(item)) {
        // The plane through the point parallel to the profiles (mitcad#1329).
        plane = {{QStringLiteral("type"), QStringLiteral("point")}, {QStringLiteral("point"), item.reference()}};
      } else if (isStraightLine(item)) {
        // The plane through the line parallel to the profiles (mitcad#1329).
        plane = {{QStringLiteral("type"), QStringLiteral("line")}, {QStringLiteral("line"), item.reference()}};
      }
      // A curved face goes as a face too: the profiles are projected onto
      // it (mitcad#1848).
      if (item.kind == SelectKind::Face && (item.occurrence != here || !isPlanar(item))) {
        plane = {{QStringLiteral("type"), QStringLiteral("face")},
                 {QStringLiteral("body"), item.owner},
                 {QStringLiteral("face"), item.name}};
        if (!addObjectLink(links, item, here)) {
          return Built::failure(twice(item), QStringLiteral("start_object"));
        }
      }
      QJsonObject begin{{QStringLiteral("type"), QStringLiteral("object")}, {QStringLiteral("object"), plane}};
      if (nonZero(state, QStringLiteral("start_offset"))) {
        begin.insert(QStringLiteral("offset"), state.expression(QStringLiteral("start_offset")));
      }
      result.def.insert(QStringLiteral("start"), begin);
    }
    if (!links.isEmpty()) {
      result.def.insert(QStringLiteral("object_links"), links);
    }
    if (thinType) {
      QJsonObject walls{{QStringLiteral("location"), state.choice(QStringLiteral("wall"))},
                        {QStringLiteral("thickness"), state.expression(QStringLiteral("thickness"))}};
      if (!curves.isEmpty()) {
        walls.insert(QStringLiteral("curves"),
                     QJsonObject{{QStringLiteral("sketch"), sketch}, {QStringLiteral("curves"), curves}});
      }
      // Along edges of one body (mitcad#3535), in the order picked.
      if (!edges.isEmpty()) {
        walls.insert(QStringLiteral("edges"), QJsonObject{{QStringLiteral("body"), edges.first().owner},
                                                          {QStringLiteral("edges"), names(edges, SelectKind::Edge)}});
      }
      if (direction == kTwoSides &&
          (state.choice(QStringLiteral("wall2")) != state.choice(QStringLiteral("wall")) ||
           state.expression(QStringLiteral("thickness2")) != state.expression(QStringLiteral("thickness")))) {
        walls.insert(QStringLiteral("side2"),
                     QJsonObject{{QStringLiteral("location"), state.choice(QStringLiteral("wall2"))},
                                 {QStringLiteral("thickness"), state.expression(QStringLiteral("thickness2"))}});
      }
      result.def.insert(QStringLiteral("thin"), walls);
    }
    if (direction == kOneSide && state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("flip"), true);
    }
    // Wrapped onto a face (mitcad#473): a distance on one side, no taper,
    // in the feature's own component (no assembly cut scope).
    const Selection& wrap = state.items(QStringLiteral("wrap"));
    const bool wrapped = !wrap.isEmpty() && !thinType && face == nullptr && edges.isEmpty() &&
                         direction == kOneSide && start == QStringLiteral("profile_plane");
    if (wrapped && !loops.isEmpty()) {
      return Built::failure(QObject::tr("A profile out of its sketch plane is not wrapped onto a face: clear Wrap "
                                        "Onto."),
                            QStringLiteral("wrap"));
    }
    if (wrapped) {
      if (str(extent, "type") != kDistance || extent.contains(QStringLiteral("taper"))) {
        return Built::failure(QObject::tr("A wrapped extrusion goes a distance, without a taper."),
                              QStringLiteral("extent"));
      }
      result.def.insert(QStringLiteral("wrap"), wrap.first().reference());
    }
    // The profiles offset in their plane (mitcad#3211), a solid of sketch
    // profiles or of a planar body face (mitcad#3903), not of body edges
    // (mitcad#5020).
    if (!thinType && !wrapped && curves.isEmpty() && edges.isEmpty()) {
      if (auto refused = loops.isEmpty() ? addProfileOffset(result.def, state) : refusedLoopOffset(state)) {
        return *refused;
      }
    }
    // Taper Edges (mitcad#3910): the walls of picked edges only.
    if (!wrapped) {
      if (auto refused = addTaperEdges(result.def, state, model, direction)) {
        return *refused;
      }
    }
    // The extrusion's own direction (mitcad#5760): the Along pick's, or an
    // edited extrusion's saved one (mitcad#543: the imports' extrusions
    // along a direction off the profile's normal) kept as it is until Along
    // changes.
    if (auto refused = addOwnDirection(result.def, state, model, wrapped)) {
      return *refused;
    }
    addOperation(result.def, state);
    // A face's extrusion cuts the bodies of its own component (mitcad#535),
    // so do walls along body edges (mitcad#3535).
    const bool cutting = state.choice(QStringLiteral("operation")) == QStringLiteral("cut");
    if (!wrapped && face == nullptr && edges.isEmpty() && !state.checked(QStringLiteral("cut_scope_legacy")) &&
        !state.object(QStringLiteral("cut_scope")).isEmpty()) {
      QJsonObject scope = state.object(QStringLiteral("cut_scope"));
      if (state.checked(QStringLiteral("cut_context_from_profile"))) {
        // The profile's occurrence where it places the cut's component;
        // a profile seen through another component's occurrence (a
        // linked design's sketch in the root, mitcad#5413) leaves the
        // component's own path, where the links lead (mitcad#6471).
        QJsonObject context = scope.value(QStringLiteral("context")).toObject();
        context.insert(QStringLiteral("occurrence"),
                       cutContextPath(model.queryObject({{QStringLiteral("query"), QStringLiteral("components")}}),
                                      context.value(QStringLiteral("component")).toString(QStringLiteral("C0")),
                                      picked.first().occurrence, here));
        scope.insert(QStringLiteral("context"), context);
        // A new cut of its own component alone names it there (mitcad#4588).
        ownTargetAtContext(scope);
      }
      if (cutting) {
        scope.remove(QStringLiteral("initialize_on_cut"));
        result.def.remove(QStringLiteral("participants"));
      } else if (!state.checked(QStringLiteral("cut_scope_chosen"))) {
        scope.insert(QStringLiteral("initialize_on_cut"), true);
      }
      result.def.insert(QStringLiteral("cut_scope"), scope);
    }
    // The walls a cut leaves in sheet metal (mitcad#3088).
    addSheetWalls(result.def, state, cutting);
    // Keep Appearances of a join (mitcad#5763); off or another
    // operation, it is left out.
    if (state.choice(QStringLiteral("operation")) == QStringLiteral("join") &&
        state.checked(QStringLiteral("keep_appearances"))) {
      result.def.insert(QStringLiteral("keep_appearances"), true);
    }
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    // The walls the cut chose in sheet metal (mitcad#3088).
    loadSheetWalls(feature, state, context);
    // Keep Appearances of a join (mitcad#5763).
    state.setChecked(QStringLiteral("keep_appearances"), feature.value(QStringLiteral("keep_appearances")).toBool());
    loadProfiles(state, QStringLiteral("profiles"), feature.value(QStringLiteral("profiles")).toArray());
    // A body face as the profile (mitcad#535).
    const SelectionItem face = itemOf(feature.value(QStringLiteral("profile_face")), context);
    if (face.isValid()) {
      state.setItems(QStringLiteral("profiles"), {face});
    }
    // A 3D sketch's loops out of its sketch plane (mitcad#7383), else a
    // profile of curves of several sketches (mitcad#3212).
    const QJsonValue profileCurves = feature.value(QStringLiteral("profile_curves"));
    if (const auto loops = spatialLoopItems(profileCurves, context)) {
      state.setItems(QStringLiteral("profiles"), *loops);
      keepProfileLinks(state, profileCurves.toArray());
    } else if (const auto curves = profileCurvesItems(profileCurves, context)) {
      state.setItems(QStringLiteral("profiles"), *curves);
    }
    // A profile of body edges (mitcad#5020), with Type Extrude.
    if (const auto edges = wallEdgeItems(feature.value(QStringLiteral("profile_edges")), context)) {
      state.setItems(QStringLiteral("profiles"), *edges);
    }
    const QJsonObject extent = feature.value(QStringLiteral("extent")).toObject();
    const QString type = str(extent, "type");
    if (type == kTwoSides) {
      state.setChoice(QStringLiteral("direction"), kTwoSides);
      loadSide(extent.value(QStringLiteral("side1")).toObject(), state, QString(), feature, context);
      loadSide(extent.value(QStringLiteral("side2")).toObject(), state, QStringLiteral("2"), feature, context);
    } else if (type == kSymmetric) {
      state.setChoice(QStringLiteral("direction"), kSymmetric);
      state.setChoice(QStringLiteral("extent"), kDistance);
      loadValue(state, QStringLiteral("distance"), extent.value(QStringLiteral("distance")), feature, context);
      loadValue(state, QStringLiteral("taper"), extent.value(QStringLiteral("taper")), feature, context);
      state.setChoice(QStringLiteral("measurement"), extent.value(QStringLiteral("full_length")).toBool()
                                                         ? QStringLiteral("whole")
                                                         : QStringLiteral("half"));
    } else {
      state.setChoice(QStringLiteral("direction"),
                      extent.value(QStringLiteral("both_sides")).toBool() ? kSymmetric : kOneSide);
      loadSide(extent, state, QString(), feature, context);
    }
    const QJsonObject start = feature.value(QStringLiteral("start")).toObject();
    const QString startType = str(start, "type");
    if (startType == QStringLiteral("offset") || startType == QStringLiteral("object")) {
      state.setChoice(QStringLiteral("start"), startType);
      loadValue(state, QStringLiteral("start_offset"), start.value(QStringLiteral("offset")), feature, context);
      if (startType == QStringLiteral("object")) {
        const QJsonObject object = start.value(QStringLiteral("object")).toObject();
        // A face of another occurrence goes as a face (mitcad#762).
        // A point or a line by its reference (mitcad#1329).
        const QString objectType = str(object, "type");
        const bool pointOrLine = objectType == QStringLiteral("point") || objectType == QStringLiteral("line");
        const SelectionItem item =
            objectType == QStringLiteral("face")
                ? itemOf(QJsonObject{{QStringLiteral("body"), object.value(QStringLiteral("body"))},
                                     {QStringLiteral("face"), object.value(QStringLiteral("face"))}},
                         context)
                : itemOf(object.value(pointOrLine ? objectType : QStringLiteral("plane")), context);
        if (item.isValid()) {
          state.setItems(QStringLiteral("start_object"), {item});
        }
      }
    }
    const QJsonObject thin = feature.value(QStringLiteral("thin")).toObject();
    if (!thin.isEmpty()) {
      if (const auto curves = pathItems(thin.value(QStringLiteral("curves")), context)) {
        state.setItems(QStringLiteral("profiles"), *curves);
      }
      // Walls along body edges (mitcad#3535).
      if (const auto edges = wallEdgeItems(thin.value(QStringLiteral("edges")), context)) {
        state.setItems(QStringLiteral("profiles"), *edges);
      }
      state.setChoice(QStringLiteral("type"), QStringLiteral("thin"));
      state.setChoice(QStringLiteral("wall"), str(thin, "location"));
      loadValue(state, QStringLiteral("thickness"), thin.value(QStringLiteral("thickness")), feature, context);
      const QJsonObject side2 = thin.value(QStringLiteral("side2")).toObject();
      state.setChoice(QStringLiteral("wall2"), side2.isEmpty() ? str(thin, "location") : str(side2, "location"));
      loadValue(state, QStringLiteral("thickness2"),
                side2.isEmpty() ? thin.value(QStringLiteral("thickness")) : side2.value(QStringLiteral("thickness")),
                feature, context);
    }
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    // The profile offset (mitcad#3211).
    loadProfileOffset(feature, state, context);
    // Taper Edges (mitcad#3910).
    loadTaperEdges(feature, state, context);
    const SelectionItem wrap = itemOf(feature.value(QStringLiteral("wrap")), context);
    if (wrap.isValid()) {
      state.setItems(QStringLiteral("wrap"), {wrap});
    }
    // Objects of other components (mitcad#762) where their links saw them,
    // so that the picks show and are kept as they were made; the links'
    // target, where they saw the profiles, kept for `build`.
    const QJsonObject links = feature.value(QStringLiteral("object_links")).toObject();
    if (!links.isEmpty()) {
      for (const QString& input :
           {QStringLiteral("object"), QStringLiteral("object2"), QStringLiteral("start_object")}) {
        for (SelectionItem& item : state.items(input)) {
          linkObject(item, links);
        }
      }
    }
    keepLinksTarget(state, links);
    // The Sketch of the stored profiles (mitcad#3642), which keep their
    // picks whatever Manual Profile Selection says.
    followProfilesSketch(state);
    loadOperation(feature, state);
    loadCutScope(feature, state, context, state.choice(QStringLiteral("operation")) == QStringLiteral("cut"));
    // The extrusion's own direction, kept for `build` (mitcad#543).
    QJsonObject kept;
    if (feature.contains(QStringLiteral("direction"))) {
      kept.insert(QStringLiteral("direction"), feature.value(QStringLiteral("direction")));
      qDebug().noquote() << QStringLiteral("Extrude: keeps its direction %1")
                                .arg(QString::fromUtf8(QJsonDocument(feature.value(QStringLiteral("direction")).toArray())
                                                           .toJson(QJsonDocument::Compact)));
    }
    // A two-sided extrusion saved without signed distances (designs from
    // before mitcad#765, the imports') with a negative distance goes by the
    // sizes; `build` keeps that by leaving the flag out. With none negative
    // both meanings agree, and the edit makes it signed.
    if (type == kTwoSides && !extent.value(QStringLiteral("signed")).toBool() &&
        (negativeDistance(extent.value(QStringLiteral("side1")).toObject(), context) ||
         negativeDistance(extent.value(QStringLiteral("side2")).toObject(), context))) {
      kept.insert(QStringLiteral("unsigned_two_sides"), true);
      qDebug().noquote() << QStringLiteral("Extrude: keeps its two sides by their sizes");
    }
    state.setObject(QStringLiteral("kept"), kept);
    // Profiles on a curved face (mitcad#3593): their rows hidden where the
    // stored settings are the ones they take, the others kept and shown.
    followCurvedProfile(state, context, false);
  };

  // The faces `load` took from the model after the edited extrusion (where
  // its profile face is joined away, mitcad#535) resolved again where the
  // feature finds them: their kind for the panel, as the view's arrow and
  // the preview see them.
  def.rolledBack = [](CommandState& state, const CommandContext& context) {
    for (const QString& input : {QStringLiteral("profiles"), QStringLiteral("wrap")}) {
      for (SelectionItem& item : state.items(input)) {
        if (item.kind != SelectKind::Face) {
          continue;
        }
        const SelectionItem found = itemOf(item.reference(), context);
        if (found.isValid() && !found.geometry.isEmpty()) {
          item.geometry = found.geometry;
        }
      }
    }
    // Where the feature finds its sketch (mitcad#3593), as `load` did.
    followCurvedProfile(state, context, false);
  };

  // Everything the model's extrusions have can be shown, but for fixed
  // planes (the importer's) as objects, a flipped two-sided or symmetric
  // extrusion and thin walls of side two of a one-sided one.
  def.canEdit = [&context](const QJsonObject& feature) {
    // A surface is the SURFACE group's to edit (mitcad#455).
    if (feature.value(QStringLiteral("surface")).toBool()) {
      return false;
    }
    // A profile of curves of several sketches (mitcad#3212): its curves as
    // picked, unchained and without portions to keep; or a 3D sketch's
    // loops out of its sketch plane (mitcad#7383).
    if (feature.contains(QStringLiteral("profile_curves")) &&
        !spatialLoopItems(feature.value(QStringLiteral("profile_curves")), context)) {
      bool chained = false;
      const auto curves = profileCurvesItems(feature.value(QStringLiteral("profile_curves")), context, &chained);
      if (!curves || chained || !curvesOfSeveralSketches(*curves)) {
        return false;
      }
    }
    const QJsonObject extent = feature.value(QStringLiteral("extent")).toObject();
    const QString type = str(extent, "type");
    bool ok = true;
    if (type == kTwoSides) {
      ok = sideEditable(extent.value(QStringLiteral("side1")).toObject(), &context) &&
           sideEditable(extent.value(QStringLiteral("side2")).toObject(), &context);
    } else if (type == kSymmetric) {
      ok = true;
    } else {
      ok = sideEditable(extent, &context);
    }
    const bool oneSided = type != kTwoSides && type != kSymmetric &&
                          !extent.value(QStringLiteral("both_sides")).toBool();
    if (feature.value(QStringLiteral("flip")).toBool() && !oneSided) {
      ok = false;
    }
    const QJsonObject thin = feature.value(QStringLiteral("thin")).toObject();
    if (thin.contains(QStringLiteral("side2")) && type != kTwoSides) {
      ok = false;
    }
    // Walls on both sides by thicknesses of their own (the imports') and
    // curves chained in the model are not in the panel.
    const QJsonObject thinSide2 = thin.value(QStringLiteral("side2")).toObject();
    if (str(thin, "location") == QStringLiteral("both") || str(thinSide2, "location") == QStringLiteral("both") ||
        thin.value(QStringLiteral("curves")).toObject().value(QStringLiteral("chain")).toBool()) {
      ok = false;
    }
    // The body edges the walls follow (mitcad#3535).
    if (thin.contains(QStringLiteral("edges")) && !wallEdgeItems(thin.value(QStringLiteral("edges")), context)) {
      ok = false;
    }
    // The body edges that bound the profile (mitcad#5020).
    if (feature.contains(QStringLiteral("profile_edges")) &&
        !wallEdgeItems(feature.value(QStringLiteral("profile_edges")), context)) {
      ok = false;
    }
    const QJsonObject start = feature.value(QStringLiteral("start")).toObject();
    if (str(start, "type") == QStringLiteral("object")) {
      const QJsonObject object = start.value(QStringLiteral("object")).toObject();
      // A face of another occurrence goes as a face (mitcad#762).
      const QString objectType = str(object, "type");
      ok = ok && ((objectType == QStringLiteral("plane") && isShowable(object.value(QStringLiteral("plane")), context)) ||
                  ((objectType == QStringLiteral("point") || objectType == QStringLiteral("line")) &&
                   objectShowable(object, context)) ||
                  (objectType == QStringLiteral("face") && !object.value(QStringLiteral("chained")).toBool() &&
                   isShowable(QJsonObject{{QStringLiteral("body"), object.value(QStringLiteral("body"))},
                                          {QStringLiteral("face"), object.value(QStringLiteral("face"))}},
                              context)));
    }
    // The face a wrapped extrusion wraps onto (mitcad#473).
    const QJsonValue wrap = feature.value(QStringLiteral("wrap"));
    if (!wrap.isUndefined() && !wrap.isNull()) {
      ok = ok && isShowable(wrap, context);
    }
    // The face that is the profile (mitcad#535).
    const QJsonValue face = feature.value(QStringLiteral("profile_face"));
    if (!face.isUndefined() && !face.isNull()) {
      ok = ok && isShowable(face, context);
    }
    return ok;
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString kind = state.choice(QStringLiteral("extent"));
    QString extent = number(state.value(QStringLiteral("distance")));
    if (kind == kThroughAll) {
      extent = QStringLiteral("all");
    } else if (kind == kToObject) {
      extent = QStringLiteral("to object");
    } else if (kind == kToNext) {
      extent = QStringLiteral("to next");
    }
    const Selection& wrap = state.items(QStringLiteral("wrap"));
    const QString wrapped = wrap.isEmpty() || hasProfileFace(state) ? QString()
                                           : QStringLiteral(", wrapped onto a %1 face")
                                                 .arg(wrap.first().geometry == QStringLiteral("cone")
                                                          ? QStringLiteral("conical")
                                                          : QStringLiteral("cylindrical"));
    const bool thinType = state.choice(QStringLiteral("type")) == QStringLiteral("thin");
    // Walls along body edges (mitcad#3535), or a solid of the areas they
    // bound (mitcad#5020).
    const QString ofFace = hasProfileFace(state)                ? QStringLiteral(", of a face")
                           : hasProfileEdges(state) && thinType ? QStringLiteral(", along edges")
                           : hasProfileEdges(state)             ? QStringLiteral(", of edges")
                                                                : QString();
    const QString offset = thinType || !wrap.isEmpty() ? QString() : profileOffsetText(state);
    // Along a direction of its own (mitcad#5760).
    const QString along = !state.items(kAlong).isEmpty() ? QStringLiteral(", along the picked direction")
                          : keepsDirection(state)        ? QStringLiteral(", along its saved direction")
                                                         : QString();
    return QStringLiteral("Added %1extrude (%2), distance %3%4%5%6%7")
        .arg(thinType ? QStringLiteral("thin ") : QString(),
             label(kAreaOperations, state.choice(QStringLiteral("operation"))), extent, wrapped, ofFace, offset, along);
  };
  // A dragged distance or start offset shows the tool changed at once
  // while its exact preview computes (mitcad#636, ExtrudeDragProxy.hpp).
  def.dragProxy = extrudeDragProxy;
  return def;
}

// ---------------------------------------------------------------------------
// Revolve

CommandDef revolveCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.revolve");
  def.name = QObject::tr("Revolve");
  def.icon = QStringLiteral("revolve");
  def.tooltip = QObject::tr("Turns sketch profiles about an axis into a solid");
  def.keywords = {QStringLiteral("rotate"), QStringLiteral("turn"), QStringLiteral("lathe")};
  def.featureType = QStringLiteral("revolve");
  const auto partial = choiceIs(QStringLiteral("type"), QStringLiteral("angle"));
  const auto toObject = choiceIs(QStringLiteral("type"), kToObject);
  // A ring about the axis through the profiles' middle.
  const auto angleRing = [](bool second) {
    return [second](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
      const Selection& axisItems = state.items(QStringLiteral("axis"));
      const auto center = centerOf(state.items(QStringLiteral("profiles")), model);
      if (axisItems.isEmpty() || !center) {
        return std::nullopt;
      }
      const auto axis = axisOf(axisItems.first(), model);
      if (!axis) {
        return std::nullopt;
      }
      const gp_Vec along(axis->second);
      const gp_Vec out(axis->first, *center);
      const gp_Pnt foot = axis->first.Translated(along * out.Dot(along));
      const gp_Vec radial(foot, *center);
      Manipulator handle = ring(foot, second ? axis->second.Reversed() : axis->second);
      if (radial.Magnitude() > 1e-9) {
        handle.reference = gp_Dir(radial);
      }
      return handle;
    };
  };
  // A Cut across components (mitcad#2160), as Extrude's (mitcad#200,
  // mitcad#2131): Cut picked starts an automatic scope in the revolution's
  // component, which the Affected components list edits; it may machine an
  // occurrence of a linked or multiply placed component there only. A
  // revolution of a face, and a Cut saved without a scope, cut the bodies of
  // their own component (Local Bodies).
  auto operations = areaOperationInputs(hasProfileFace);
  operations[0].onChange = [](CommandState& state, const CommandContext& model) {
    if (state.choice(QStringLiteral("operation")) == QStringLiteral("cut") &&
        !state.checked(QStringLiteral("cut_scope_legacy"))) {
      if (!state.checked(QStringLiteral("cut_scope_chosen")) ||
          state.object(QStringLiteral("cut_scope")).isEmpty() ||
          state.object(QStringLiteral("cut_scope")).value(QStringLiteral("initialize_on_cut")).toBool()) {
        // Choosing Cut is a new cutting operation: what the view hides is
        // sampled now (mitcad#475).
        initializeCutScope(state, model, true);
      }
      state.setChecked(QStringLiteral("cut_scope_chosen"), true);
    }
  };
  operations[1].label = QObject::tr("Local Bodies");
  operations[1].tooltip = QObject::tr("Bodies in the feature's component. Older cuts retain this local scope.");
  operations[1].tooltipFor = localBodiesTooltip;
  operations[1].onChange = [](CommandState& state, const CommandContext&) {
    if (state.choice(QStringLiteral("operation")) != QStringLiteral("cut")) {
      // Bodies picked for a Join or an Intersect are a deliberate local
      // choice, which a later Cut keeps.
      state.setChecked(QStringLiteral("cut_scope_legacy"), !state.items(QStringLiteral("objects")).isEmpty());
    }
  };
  const auto originalVisible = operations[1].visible;
  operations[1].visible = [originalVisible](const CommandState& state) {
    return originalVisible(state) && (state.choice(QStringLiteral("operation")) != QStringLiteral("cut") ||
                                      state.object(QStringLiteral("cut_scope")).isEmpty() ||
                                      state.checked(QStringLiteral("cut_scope_legacy")) || hasProfileFace(state) ||
                                      hasProfileEdges(state));
  };
  def.inputs = {
      // A planar body face is a profile too (mitcad#543, as Extrude's
      // since mitcad#535).
      // A whole sketch picked on its Browser row or timeline cell is its
      // outline set's unused regions (mitcad#2194, ProfilePicks).
      // Sketch curves alone too, of one sketch or several, that close: a
      // profile of curves (mitcad#3447, `profile_curves`); a curve clicked
      // leaves out the profiles held and a profile the curves
      // (keepCurvesOrProfiles).
      // Edges of one body alone too, whose closed loops in one plane bound
      // the profile (mitcad#5020, `profile_edges`).
      // A curve feature's curve only to be refused with what to use
      // instead (mitcad#5021, the pick rule below).
      selectionInput(QStringLiteral("profiles"), QObject::tr("Profiles"),
                     SelectKind::Profile | SelectKind::SketchCurve | SelectKind::Face | SelectKind::Sketch |
                         SelectKind::Edge | SelectKind::Feature,
                     1, 0)
          .withTooltip(QObject::tr("Profiles of one sketch, one planar face, sketch curves that close, or edges "
                                   "of one body"))
          .withAccepts([](const SelectionItem& item) {
            return item.kind != SelectKind::Feature && (item.kind != SelectKind::Face || isPlanar(item));
          })
          .withoutMeshes()
          // A 3D sketch's closed flat loops out of its sketch plane too
          // (mitcad#7383).
          .withSpatialLoops()
          // A region under the cursor before a curve across it.
          .withCurvesBehindProfiles()
          .withOnPick(
              [](const SelectionItem& picked, CommandState& state, const CommandContext& model) {
                expandWholeSketches(state, model);
                keepCurvesOrProfiles(state, picked, QStringLiteral("Revolve"));
              },
              false)
          // Operation drops New Bodies and New Components for a body face
          // (mitcad#7513).
          .withOnChange([](CommandState& state, const CommandContext&) {
            keepOfferedOperation(state, hasProfileFace(state));
          })
          .withMissingText(crossingNote)
          .withWholeTexts() // mitcad#7368
          // A face alone, or profiles or curves (mitcad#868, ProfilePicks);
          // a 3D sketch's curves in its sketch plane (mitcad#1550).
          // Body edges alone, of one body (mitcad#5020).
          // A curve feature's curve too, only to be refused with what to
          // use instead (mitcad#5021, solidCurveFeatureHint).
          .withPickRule([](const CommandState&) -> SelectFilter {
                          return SelectKind::Profile | SelectKind::SketchCurve | SelectKind::Face |
                                 SelectKind::Sketch | SelectKind::Edge | SelectKind::Feature;
                        },
                        [&context](const SelectionItem& item, const CommandState& state) {
                          if (item.kind == SelectKind::Feature) {
                            return false;
                          }
                          const Selection& held = state.items(QStringLiteral("profiles"));
                          if (item.kind == SelectKind::Edge) {
                            return edgeJoins(item, held);
                          }
                          if (std::any_of(held.begin(), held.end(), isEdgeItem)) {
                            return false;
                          }
                          return profilesTake(item, held) && planeCurveTakes(item, context);
                        })
          .withRefusedHint([&context](const SelectionItem& item, const CommandState& state) {
            if (item.kind == SelectKind::Feature) {
              return isFeatureCurve(item) ? solidCurveFeatureHint(QObject::tr("Surface Revolve")) : QString();
            }
            if (const QString why = profileCurveRefusal(item, context); !why.isEmpty()) {
              return why;
            }
            const Selection& held = state.items(QStringLiteral("profiles"));
            if (item.kind == SelectKind::Edge) {
              return std::all_of(held.begin(), held.end(), isEdgeItem)
                         ? QObject::tr("Profiles holds edges of another body: select edges of one body.")
                         : QObject::tr("Profiles holds sketch items or a face, which body edges do not join: "
                                       "clear Profiles first.");
            }
            if (std::any_of(held.begin(), held.end(), isEdgeItem)) {
              return QObject::tr("Profiles holds body edges, which go alone: clear Profiles first.");
            }
            return profilesRefused(item, held, isPlanar(item), ProfilesCommand::Revolve);
          }),
  };
  // Operation right below Profiles, as Extrude's (mitcad#5244), with Sheet
  // Walls right below it: a Cut in a design with sheet metal (mitcad#3377,
  // as Extrude's mitcad#3088) has its walls square to the sheet's faces, or
  // its own (mitcad#3729). Local Bodies and the Affected components stay at
  // the panel's end.
  def.inputs.append(operations[0]);
  def.inputs.append(sheetWallsInput());
  def.inputs += QVector<InputDef>{
      selectionInput(QStringLiteral("axis"), QObject::tr("Axis"),
                     SelectKind::SketchCurve | SelectKind::Axis | SelectKind::Edge | SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("A sketch line, an origin or construction axis, a straight "
                                   "edge, or a cylindrical face"))
          .withAccepts([](const SelectionItem& item) {
            return item.kind == SelectKind::Axis || isLine(item) ||
                   (item.kind == SelectKind::Face && isAxial(item));
          }),
      choiceInput(QStringLiteral("type"), QObject::tr("Extent"),
                  {{QStringLiteral("full"), QStringLiteral("Full")},
                   {QStringLiteral("angle"), QStringLiteral("Angle")},
                   {QStringLiteral("to_object"), QStringLiteral("To Object")}},
                  QStringLiteral("full"))
          .withTooltip(QObject::tr("Full: a whole turn. Angle: by the angles below. To Object: up to a plane, "
                                   "face or body")),
      choiceInput(QStringLiteral("direction"), QObject::tr("Direction"), kDirections, kOneSide)
          .withTooltip(QObject::tr("One Side, Two Sides with an angle each, or Symmetric: Angle to each side"))
          .withVisible(partial),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("90 deg"))
          .withTooltip(QObject::tr("Right-handed about the axis; negative turns the other way"))
          .withVisible(partial)
          .withManipulator(angleRing(false)),
      valueInput(QStringLiteral("angle2"), QObject::tr("Angle 2"), ValueKind::Angle, QStringLiteral("90 deg"))
          .withTooltip(QObject::tr("How far side two turns, the other way about the axis; negative: it ends "
                                   "past the profile"))
          .withVisible([partial](const CommandState& s) {
            return partial(s) && s.choice(QStringLiteral("direction")) == kTwoSides;
          })
          .withManipulator(angleRing(true)),
  };
  def.inputs += objectInputs(QString(), toObject);
  def.inputs.append(checkInput(QStringLiteral("project_axis"), QObject::tr("Project Axis"), false)
                        .withTooltip(QObject::tr("Revolve about the axis projected into the sketch plane")));
  // The profiles offset in their plane (mitcad#3211), as Extrude's; not a
  // face's, nor a profile of curves' (mitcad#3447), which the model does
  // not offset.
  // Nor a 3D sketch's loop out of its sketch plane, while it holds none
  // (mitcad#7383).
  def.inputs += profileOffsetInputs([&context](const CommandState& s) {
    const Selection& profiles = s.items(QStringLiteral("profiles"));
    return !hasProfileFace(s) && !hasProfileEdges(s) && !sketchCurvesAlone(profiles) &&
           (s.value(kProfileOffset) != 0.0 || !holdsSpatialLoop(profiles, context));
  });
  // Local Bodies and the Affected components at the panel's end, as
  // Extrude's (mitcad#5244).
  def.inputs += operations.mid(1);
  def.inputs.append(cutTargetsInput([](const CommandState& state) {
    return state.choice(QStringLiteral("operation")) == QStringLiteral("cut") &&
           !state.object(QStringLiteral("cut_scope")).isEmpty() &&
           !state.checked(QStringLiteral("cut_scope_legacy")) && !hasProfileFace(state) &&
           !hasProfileEdges(state);
  }));
  // Keep Appearances of a join (mitcad#5765), as Extrude's (mitcad#5763).
  def.inputs.append(keepAppearancesInput());
  // The newest sketch's outline set, as Extrude's (mitcad#2194).
  def.note = crossingNote;
  def.init = [](CommandState& state, const CommandContext& model) {
    newestOutline(state, model);
    // The Sheet Walls row shows for a Cut where there is sheet metal
    // (mitcad#3377).
    state.setChecked(QStringLiteral("design_has_sheets"), designHasSheets(model));
    // What the view hides now (mitcad#475), for a Cut chosen later; an
    // edited revolution keeps its stored scope.
    initializeCutScope(state, model, true);
  };
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    return cutTargetsReported(report, state, state.choice(QStringLiteral("operation")) == QStringLiteral("cut"),
                              QStringLiteral("Revolve"));
  };
  // Sketch curves selected before Revolve go where they went before
  // Profiles took curves (mitcad#3447): a line to an empty Axis, the rest
  // left out. A profile of curves is clicked in Profiles.
  def.preselected = [](const Selection&, CommandState& state, const CommandContext&) {
    Selection& profiles = state.items(QStringLiteral("profiles"));
    Selection& axis = state.items(QStringLiteral("axis"));
    for (qsizetype i = profiles.size() - 1; i >= 0; --i) {
      if (profiles.at(i).kind != SelectKind::SketchCurve) {
        continue;
      }
      const SelectionItem curve = profiles.takeAt(i);
      if (axis.isEmpty() && isLine(curve)) {
        axis = {curve};
        qDebug().noquote() << QStringLiteral("Revolve: %1 selected before, taken as the axis")
                                  .arg(curve.logDescription());
      }
    }
  };
  // Sketches of curves alone too: a profile of curves of several sketches
  // (mitcad#3447).
  def.enabled = [&context] { return hasProfiles(context) || hasSketches(context, true) || hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext& model) {
    Built result;
    const Selection& profiles = state.items(QStringLiteral("profiles"));
    // A planar face of a body as the profile (mitcad#543), alone.
    const SelectionItem* face = profileFace(profiles);
    // Edges of one body alone (mitcad#5020): the areas their closed loops
    // bound; open ones or ones in no one plane the model refuses, its
    // words naming Surface Revolve.
    QJsonObject edges;
    if (const QString refused = surfaceProfileEdges(profiles, edges); !refused.isEmpty()) {
      return Built::failure(refused, QStringLiteral("profiles"));
    }
    if (!edges.isEmpty() && state.checked(QStringLiteral("project_axis"))) {
      return Built::failure(QObject::tr("A revolution of edges does not project its axis."),
                            QStringLiteral("project_axis"));
    }
    // Sketch curves alone, of one sketch or several (mitcad#3447): a
    // profile of curves, which the model joins and cuts at their joins.
    const bool ofCurves = face == nullptr && edges.isEmpty() && sketchCurvesAlone(profiles);
    if (face == nullptr && edges.isEmpty() && !ofCurves &&
        std::any_of(profiles.begin(), profiles.end(),
                    [](const SelectionItem& item) { return item.kind == SelectKind::SketchCurve; })) {
      return Built::failure(QObject::tr("Select profiles or sketch curves, not both."), QStringLiteral("profiles"));
    }
    if (face != nullptr) {
      if (profiles.size() > 1) {
        return Built::failure(QObject::tr("Select one planar face, or profiles of one sketch, not both."),
                              QStringLiteral("profiles"));
      }
      if (face->geometry == QStringLiteral("mesh")) {
        return Built::failure(QObject::tr("Revolve takes a planar face of a solid or surface body; the "
                                          "selected face is a mesh body's (triangles without surfaces)."),
                              QStringLiteral("profiles"));
      }
      if (!face->geometry.isEmpty() && !isPlanar(*face)) {
        return Built::failure(QObject::tr("Revolve takes a planar face; the selected face is not planar."),
                              QStringLiteral("profiles"));
      }
      // To Object turns the face up to the object as it turns profiles
      // (mitcad#5751); the object's pick and link are built below.
      if (state.checked(QStringLiteral("project_axis"))) {
        return Built::failure(QObject::tr("A revolution of a face does not project its axis."),
                              QStringLiteral("project_axis"));
      }
    } else if (edges.isEmpty() && !ofCurves && oneSketch(profiles, result, QStringLiteral("profiles"), model).isEmpty()) {
      return result;
    }
    // A 3D sketch's loops out of its sketch plane (mitcad#7383): a profile
    // of their curves.
    QJsonArray loops;
    if (face == nullptr && edges.isEmpty() && !ofCurves) {
      if (const QString refused = spatialLoopEntries(profiles, state, model, loops); !refused.isEmpty()) {
        return Built::failure(refused, QStringLiteral("profiles"));
      }
    }
    if (state.items(QStringLiteral("axis")).isEmpty()) {
      return Built::failure(QObject::tr("Select the axis to turn about."), QStringLiteral("axis"));
    }
    const QString type = state.choice(QStringLiteral("type"));
    QJsonObject extent{{QStringLiteral("type"), type}};
    if (type == QStringLiteral("angle")) {
      const QString direction = state.choice(QStringLiteral("direction"));
      if (direction == kTwoSides) {
        extent = {{QStringLiteral("type"), kTwoSides},
                  {QStringLiteral("angle1"), state.expression(QStringLiteral("angle"))},
                  {QStringLiteral("angle2"), state.expression(QStringLiteral("angle2"))}};
      } else {
        extent = {{QStringLiteral("type"), direction == kSymmetric ? kSymmetric : QStringLiteral("angle")},
                  {QStringLiteral("angle"), state.expression(QStringLiteral("angle"))}};
      }
    } else if (type == kToObject) {
      if (state.items(QStringLiteral("object")).isEmpty()) {
        return Built::failure(QObject::tr("Select the object the revolution ends at."), QStringLiteral("object"));
      }
      // Another component's construction plane: no link carries it
      // (mitcad#772).
      const QString foreign = foreignPlane(state.items(QStringLiteral("object")).first(), profiles, state, model);
      if (!foreign.isEmpty()) {
        return Built::failure(foreign, QStringLiteral("object"));
      }
      extent.insert(QStringLiteral("object"), objectOf(state, QString()));
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("revolve")},
                  {QStringLiteral("axis"), state.items(QStringLiteral("axis")).first().reference()},
                  {QStringLiteral("extent"), extent}};
    // An object picked in another occurrence than the profiles (a face or a
    // body of another component) goes with its body's link (mitcad#762).
    if (type == kToObject) {
      QJsonObject links;
      addObjectLink(links, state.items(QStringLiteral("object")).first(),
                    linksOccurrence(profiles, state, model));
      if (!links.isEmpty()) {
        result.def.insert(QStringLiteral("object_links"), links);
      }
    }
    if (face != nullptr) {
      result.def.insert(QStringLiteral("profile_face"), face->reference());
    } else if (!edges.isEmpty()) {
      // Edges of one body, in the order picked (mitcad#5020).
      result.def.insert(QStringLiteral("profile_edges"), edges);
    } else if (ofCurves) {
      // Each sketch's curves as picked, unchained (mitcad#3447).
      result.def.insert(QStringLiteral("profile_curves"), profileCurvesOf(profiles, false));
    } else if (!loops.isEmpty()) {
      result.def.insert(QStringLiteral("profile_curves"), loops);
    } else {
      result.def.insert(QStringLiteral("profiles"), profileRefsOf(profiles, state, model));
    }
    if (state.checked(QStringLiteral("project_axis"))) {
      result.def.insert(QStringLiteral("project_axis"), true);
    }
    // The profiles offset in their plane (mitcad#3211); the model refuses
    // one that carries a profile across the axis. Not a profile of curves'
    // or of body edges'.
    if (face == nullptr && edges.isEmpty() && !ofCurves) {
      if (auto refused = loops.isEmpty() ? addProfileOffset(result.def, state) : refusedLoopOffset(state)) {
        return *refused;
      }
    }
    addOperation(result.def, state);
    addKeepAppearances(result.def, state);
    // The scope of a Cut (mitcad#2160), seen where the profiles are; one
    // chosen before and kept by another operation stays, without effect. A
    // revolution of a face or of body edges cuts the bodies of its own
    // component.
    const bool cutting = state.choice(QStringLiteral("operation")) == QStringLiteral("cut");
    if (face == nullptr && edges.isEmpty() && !state.checked(QStringLiteral("cut_scope_legacy")) &&
        !state.object(QStringLiteral("cut_scope")).isEmpty() &&
        (cutting || state.checked(QStringLiteral("cut_scope_chosen")))) {
      QJsonObject scope = state.object(QStringLiteral("cut_scope"));
      if (state.checked(QStringLiteral("cut_context_from_profile"))) {
        // Where it places the cut's component only (mitcad#5413), as in
        // Extrude.
        QJsonObject where = scope.value(QStringLiteral("context")).toObject();
        where.insert(QStringLiteral("occurrence"),
                     cutContextPath(model.queryObject({{QStringLiteral("query"), QStringLiteral("components")}}),
                                    where.value(QStringLiteral("component")).toString(QStringLiteral("C0")),
                                    profiles.first().occurrence, linksOccurrence(profiles, state, model)));
        scope.insert(QStringLiteral("context"), where);
        // A new cut of its own component alone names it there (mitcad#4588).
        ownTargetAtContext(scope);
      }
      if (cutting) {
        scope.remove(QStringLiteral("initialize_on_cut"));
        result.def.remove(QStringLiteral("participants"));
      }
      result.def.insert(QStringLiteral("cut_scope"), scope);
    }
    // The walls a Cut leaves in sheet metal (mitcad#3377).
    addSheetWalls(result.def, state, cutting);
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    // The walls the Cut chose in sheet metal (mitcad#3377).
    loadSheetWalls(feature, state, context);
    loadProfiles(state, QStringLiteral("profiles"), feature.value(QStringLiteral("profiles")).toArray());
    const SelectionItem axis = itemOf(feature.value(QStringLiteral("axis")), context);
    if (axis.isValid()) {
      state.setItems(QStringLiteral("axis"), {axis});
    }
    // The links' target, where they saw the profiles, kept for `build`
    // (mitcad#762).
    const QJsonObject links = feature.value(QStringLiteral("object_links")).toObject();
    keepLinksTarget(state, links);
    const QJsonObject extent = feature.value(QStringLiteral("extent")).toObject();
    const QString type = str(extent, "type");
    if (type == QStringLiteral("full") || type == kToObject) {
      state.setChoice(QStringLiteral("type"), type);
      if (type == kToObject) {
        loadObject(extent.value(QStringLiteral("object")).toObject(), state, QString(), context);
        // Another component's object where its link saw it (mitcad#762).
        for (SelectionItem& item : state.items(QStringLiteral("object"))) {
          linkObject(item, links);
        }
      }
    } else {
      state.setChoice(QStringLiteral("type"), QStringLiteral("angle"));
      state.setChoice(QStringLiteral("direction"), type == kTwoSides   ? kTwoSides
                                                   : type == kSymmetric ? kSymmetric
                                                                        : kOneSide);
      loadValue(state, QStringLiteral("angle"),
                type == kTwoSides ? extent.value(QStringLiteral("angle1")) : extent.value(QStringLiteral("angle")),
                feature, context);
      loadValue(state, QStringLiteral("angle2"), extent.value(QStringLiteral("angle2")), feature, context);
    }
    state.setChecked(QStringLiteral("project_axis"), feature.value(QStringLiteral("project_axis")).toBool());
    // The profile offset (mitcad#3211).
    loadProfileOffset(feature, state, context);
    loadOperation(feature, state);
    loadKeepAppearances(feature, state);
    // Its stored scope (mitcad#2160); a Cut saved without one is local.
    loadCutScope(feature, state, context, state.choice(QStringLiteral("operation")) == QStringLiteral("cut"));
    // A body face as the profile (mitcad#543).
    const SelectionItem face = itemOf(feature.value(QStringLiteral("profile_face")), context);
    if (face.isValid()) {
      state.setItems(QStringLiteral("profiles"), {face});
    }
    // A 3D sketch's loops out of its sketch plane (mitcad#7383), else a
    // profile of curves (mitcad#3447).
    const QJsonValue profileCurves = feature.value(QStringLiteral("profile_curves"));
    if (const auto loops = spatialLoopItems(profileCurves, context)) {
      state.setItems(QStringLiteral("profiles"), *loops);
      keepProfileLinks(state, profileCurves.toArray());
    } else if (const auto curves = profileCurvesItems(profileCurves, context)) {
      state.setItems(QStringLiteral("profiles"), *curves);
    }
    // A profile of body edges (mitcad#5020).
    if (const auto edges = wallEdgeItems(feature.value(QStringLiteral("profile_edges")), context)) {
      state.setItems(QStringLiteral("profiles"), *edges);
    }
  };

  // The profile face `load` took after the edited revolution (where it is
  // joined away) resolved again where the feature finds it, as Extrude's.
  def.rolledBack = [](CommandState& state, const CommandContext& context) {
    for (SelectionItem& item : state.items(QStringLiteral("profiles"))) {
      if (item.kind != SelectKind::Face) {
        continue;
      }
      const SelectionItem found = itemOf(item.reference(), context);
      if (found.isValid() && !found.geometry.isEmpty()) {
        item.geometry = found.geometry;
      }
    }
  };

  def.canEdit = [&context](const QJsonObject& feature) {
    // A surface is the SURFACE group's to edit (mitcad#455).
    if (feature.value(QStringLiteral("surface")).toBool()) {
      return false;
    }
    const QJsonObject extent = feature.value(QStringLiteral("extent")).toObject();
    const QString type = str(extent, "type");
    if (type == kToObject && !objectShowable(extent.value(QStringLiteral("object")).toObject(), context)) {
      return false;
    }
    // The face that is the profile (mitcad#543).
    const QJsonValue face = feature.value(QStringLiteral("profile_face"));
    if (!face.isUndefined() && !face.isNull() && !isShowable(face, context)) {
      return false;
    }
    // A profile of curves (mitcad#3447): its curves as picked, unchained
    // and without portions to keep, which only the model's commands set; or
    // a 3D sketch's loops out of its sketch plane (mitcad#7383).
    if (feature.contains(QStringLiteral("profile_curves")) &&
        !spatialLoopItems(feature.value(QStringLiteral("profile_curves")), context)) {
      bool chained = false;
      const auto curves = profileCurvesItems(feature.value(QStringLiteral("profile_curves")), context, &chained);
      if (!curves || chained) {
        return false;
      }
    }
    // A profile of body edges (mitcad#5020).
    if (feature.contains(QStringLiteral("profile_edges")) &&
        !wallEdgeItems(feature.value(QStringLiteral("profile_edges")), context)) {
      return false;
    }
    return isShowable(feature.value(QStringLiteral("axis")), context);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    const QString type = state.choice(QStringLiteral("type"));
    QString extent = QStringLiteral("full turn");
    if (type == QStringLiteral("angle")) {
      extent = QStringLiteral("angle %1 deg").arg(degrees(state.value(QStringLiteral("angle"))));
    } else if (type == kToObject) {
      extent = QStringLiteral("to object");
    }
    // A profile of curves (mitcad#3447) says so.
    const bool ofCurves = sketchCurvesAlone(state.items(QStringLiteral("profiles")));
    // Body edges (mitcad#5020) too.
    const QString ofFace = hasProfileFace(state)    ? QStringLiteral(", of a face")
                           : hasProfileEdges(state) ? QStringLiteral(", of edges")
                           : ofCurves               ? QStringLiteral(", of sketch curves")
                                                    : QString();
    const QString offset =
        hasProfileFace(state) || hasProfileEdges(state) || ofCurves ? QString() : profileOffsetText(state);
    return QStringLiteral("Added revolve (%1), %2%3%4")
        .arg(label(kAreaOperations, state.choice(QStringLiteral("operation"))), extent, ofFace, offset);
  };
  return def;
}

} // namespace mitcad::cmd
