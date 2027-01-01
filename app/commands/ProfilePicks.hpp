// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>

#include <QJsonArray>
#include <QString>
#include <QStringList>

#include "../framework/Selection.hpp"

namespace mitcad {
class CommandContext;
class CommandState;
} // namespace mitcad

namespace mitcad::cmd {

// What Extrude's and Revolve's Profiles take with a click (mitcad#868).
// They hold profiles or curves of sketches, or one planar face of a body
// alone (mitcad#535, mitcad#543): a click that would mix the two, or add a
// second face, is not taken, and the status bar says what to click
// instead. Taken, such a click made the panel's error "Select one planar
// face, or profiles of one sketch, not both." while the click most often
// meant another input: the face an extrusion starts at (Start: Object)
// while Profiles was still the active input.

// Whether a click on `item` goes into Profiles that hold `held`: a face
// only when they hold no profile or curve and no other face (the face they
// hold is taken, so that its click removes it); a profile or curve only
// when they hold no face.
bool profilesTake(const SelectionItem& item, const Selection& held);

enum class ProfilesCommand { Extrude, Revolve };

// The status bar's text for a click on `item` that profilesTake refuses,
// or an empty text for one it takes or one refused for another reason (a
// face that is not `planar`). `start` is Extrude's Start choice
// (`profile_plane`, `offset`, `object`): a planar face refused beside
// sketch profiles is most likely the plane to start at.
QString profilesRefused(const SelectionItem& item, const Selection& held, bool planar, ProfilesCommand command,
                        const QString& start = QString());

// A click on a body's face while Extrude's Profiles hold sketch profiles
// (mitcad#8068, GitHub mitcad/Mitcad#2125): the face the extrusion ends at.
// The face goes to the Object of Extent To Object instead of being refused.
// This check in the state says that Extent is To Object by such a click: the
// next face replaces the Object, and the panel's Undo takes the click back. A
// change of Extent by hand clears it.
inline const char* const kFaceEnd = "extent_by_face_click";

// Whether a click on `item` sets the extent's end now: only in a new Extrude
// of sketch profiles alone, of Type Extrude and Direction One Side, while its
// Distance is still zero (one typed, dragged or given by Default distance is
// kept), or its Object came from such a click.
bool faceEndsExtrude(const SelectionItem& item, const CommandState& state);

// The click: Extent To Object with the face as Object, To Selected Face.
// Returns what sets the inputs back as they were, which returns false and
// changes nothing when Extent was changed since; none when the face is the
// Object already.
std::function<bool(CommandState&)> endExtrudeAtFace(const SelectionItem& face, CommandState& state);

// The panel's Undo: Extent back to Distance, whose value never changed, and
// Object empty. False when no face click holds the extent.
bool undoFaceEnd(CommandState& state);

// The profile that Extrude and the other profile commands take by
// themselves when they start (mitcad#1226), of `profiles`, the model's
// `profiles` query (the newest sketch's last). Of the newest sketch with an
// unused profile, the last unused one that the sketch's own curves bound;
// one that the face the sketch lies on bounds in part (`face_bounded`: the
// face's leftover region around the drawn shapes) only when the sketch has
// no other unused profile. None when every profile is used. Given a
// `component` (mitcad#3642), only of that component's sketches (the rows'
// `component`; a row without one is the root's, C0). The sketches in
// `hidden` (mitcad#5378: those the view does not draw) are passed over
// while another sketch has an unused profile: the newest drawn sketch with
// one, a hidden one only when no drawn sketch has one.
std::optional<SelectionItem> automaticProfile(const QJsonArray& profiles, const QString& component = QString(),
                                              const QStringList& hidden = QStringList());

// The `init` of the profile commands (Extrude, Revolve, Sweep, Helix,
// Emboss, Cell Grid, the sheet and surface commands): an empty Profiles
// takes automaticProfile's pick of the model's `profiles` query of the
// active component's sketches (mitcad#3642: never a newer sketch of
// another component, which the feature, made in the active component,
// could take only as a link; none when the active component has no unused
// profile, and Profiles wait for clicks), of a sketch the view draws
// (CommandContext::sketchDrawn) before a hidden one (mitcad#5378: the
// sketch just hidden is not the one meant; a hidden one's region, taken
// when no drawn sketch has one, the window shows for the command); a region of a
// QR code brings the code's other dark regions, so that the code extrudes
// whole (mitcad#473). A region of a 3D sketch (mitcad#1550) is taken alone
// (mitcad#2087): the planar `sketch` query, which refuses a 3D sketch, is
// asked only for a planar sketch. A letter of a sketch text, or an opening
// in one, brings the text as one entry while no letter of it is used
// (mitcad#7368, framework/TextProfiles.hpp).
void newestProfile(CommandState& state, const CommandContext& context);

// newestProfile for an input of one region per entry (a new sheet's Face,
// whose panels each keep a region): a letter alone, never its text.
void newestRegion(CommandState& state, const CommandContext& context);

// The outline set of a sketch (mitcad#2194, core/model-api reference/sketch-projections.md
// "The outline set"): the regions its own curves bound at an even nesting
// depth, a plate less its holes, as the model's `profiles` query marks them
// (`outline`), or none when its closed curves cross (`curves_cross`).
struct OutlinePick {
  // Its unused members, as Profiles entries of the sketch.
  Selection items;
  // The sketch's closed curves cross: it has no outline set.
  bool crossing = false;
};

// The outline pick of `sketch` in `profiles`, the model's `profiles` query;
// the entries name `occurrence` (where the sketch is shown).
OutlinePick sketchOutline(const QJsonArray& profiles, const QString& sketch,
                          const QString& occurrence = QString());

// The state's text (CommandState::text) that names the sketch whose closed
// curves cross, set when Extrude or Revolve started on it or a whole sketch
// so was picked for Profiles (mitcad#2194); empty otherwise.
QString crossingSketch(const CommandState& state);

// The `init` of Extrude and Revolve (mitcad#2194): a whole sketch selected
// before the command becomes its outline pick (expandWholeSketches); an
// empty Profiles takes the unused members of the outline set of the sketch
// newestProfile would take a region of, else newestProfile's region (the
// set all used, or the sketch's closed curves cross, which the panel then
// says: crossingNote). A QR code's region keeps newestProfile's rule. Each
// text whose letters are all taken is one entry, and a sketch of one text
// alone starts with it also where a line crosses it (mitcad#7368).
void newestOutline(CommandState& state, const CommandContext& context);

// Each whole sketch (SelectKind::Sketch) in Profiles, picked on its Browser
// row or its timeline cell, replaced by the unused members of its outline
// set, after the entries already there; for a sketch whose closed curves
// cross, by nothing, and crossingSketch names it. A text is one entry, also
// with letters of it picked before (mitcad#7368). Profiles' onPick and
// newestOutline's first step.
void expandWholeSketches(CommandState& state, const CommandContext& context);

// The panel's words while Profiles hold nothing but regions of a sketch
// whose closed curves cross (crossingSketch), or nothing at all: that its
// areas are to be clicked. Empty otherwise. Extrude's and Revolve's note
// and the empty Profiles' message.
QString crossingNote(const CommandState& state, const CommandContext& context);

// Whether a row of the `profiles` query is drawn without fill by Show
// profiles (mitcad#2194): a region the sketch's own curves bound outside
// its outline set (a hole's disc), of a sketch whose closed curves do not
// cross.
bool unfilledProfile(const QJsonObject& row);

// Revolve's and Sweep's Profiles hold sketch profiles or sketch curves,
// one kind (mitcad#3447): curves alone, of one sketch or several, are one
// profile of curves (`profile_curves`). The Profiles' onPick: a sketch
// curve clicked leaves out the profiles held (the one the command took by
// itself too), a profile or a whole sketch clicked leaves out the curves
// held; logged "<command> Profiles: sketch curve taken, <n> other picks
// left out" (or "profile taken"). A face is held alone already
// (profilesTake).
void keepCurvesOrProfiles(CommandState& state, const SelectionItem& picked, const QString& command);

// Extrude's Sketch and Manual Profile Selection (mitcad#3642, GitHub
// mitcad/Mitcad#1234): the input `sketch` (kSketchInput, one whole sketch,
// SelectKind::Sketch) shows the sketch whose regions Profiles hold, and
// takes another sketch; the check `manual_profiles` (kManualProfiles,
// remembered) leaves a chosen sketch's regions for clicks instead of its
// outline set. Profiles stay the input that holds the regions.
constexpr const char kSketchInput[] = "sketch";
constexpr const char kManualProfiles[] = "manual_profiles";

// The form the Sketch keeps a pick in: a profile or a sketch curve clicked
// in the view stands for its sketch, at the occurrence clicked.
SelectionItem sketchOfPick(const SelectionItem& picked);

// The Sketch set to the one sketch whose profiles or curves Profiles hold
// (a whole sketch too), at the first one's occurrence; emptied when they
// hold a face; left as it is when they hold nothing or several sketches'
// curves. Without the Sketch's reaction (sketchChosen). After a click in
// Profiles and in an edited feature's load.
void followProfilesSketch(CommandState& state);

// Extrude's start in place of newestOutline: with Manual Profile Selection
// off, newestOutline (a whole sketch selected before as its outline set,
// else the active component's newest sketch's), the Sketch following
// Profiles; on, a whole sketch selected before, or else the sketch
// newestOutline would take regions of (of the active component), becomes
// the Sketch with Profiles empty for clicks; regions selected before stay
// as they are either way.
void startSketchProfiles(CommandState& state, const CommandContext& context);

// The Sketch's reaction to a change (its onChange): another sketch empties
// Profiles (the picks of the sketch before leave), then, with Manual
// Profile Selection off, takes the new sketch's outline set as the start
// does of that sketch alone (a QR code whole, else its newest unused
// region; none when its regions are used); the Sketch cleared takes the
// picks of the sketch it held out of Profiles. The same sketch again
// changes nothing.
void sketchChosen(CommandState& state, const CommandContext& context);

// Extrude's starting areas for its Operation (mitcad#7363): a Cut on a
// sketch on a face of valid sheet metal takes the cutouts (the areas inside
// the outline set's, the holes of a plate drawn on the face), since cutting
// the outline set would leave each cutout's material as a piece of its own;
// another Operation takes the outline set again. Only while Profiles hold
// what the command took by itself (its start, a Sketch chosen, Manual
// Profile Selection turned off): areas clicked or selected before stay, as
// an edited feature's do. The reaction to a changed Operation, the user's
// and the automatic one; the start and a Sketch chosen call it themselves.
void profilesForOperation(CommandState& state, const CommandContext& context);

// The same for an Operation the model chose from the preview's tool. The
// swap changes that tool, and the cutouts' own may suggest another
// Operation where the outline set's suggests Cut (cutouts drawn over holes
// there already): then the outline set stays for these inputs, else each
// preview would swap them again without end.
void profilesForAutoOperation(CommandState& state, const CommandContext& context);

// A whole sketch clicked into Profiles (its Browser row) with Manual
// Profile Selection on becomes the Sketch instead (sketchChosen), its
// regions left for clicks; whether it was. Profiles' onPick, before
// expandWholeSketches.
bool manualSketchPick(const SelectionItem& picked, CommandState& state, const CommandContext& context);

// Manual Profile Selection's reaction: the Sketch's regions leave
// Profiles; turned off, they take its outline set again (as sketchChosen).
// Nothing without a Sketch.
void manualProfilesChanged(CommandState& state, const CommandContext& context);

// What the panel says while Manual Profile Selection is on, a Sketch is
// held and Profiles are empty: to click its areas; empty otherwise.
QString manualProfilesNote(const CommandState& state);

// A whole sketch text as one profile (mitcad#4339, GitHub
// mitcad/Mitcad#1506): in Extrude's (Type Extrude) and Emboss's Profiles a
// click on a text's outline, the text's curve pick (`t5`, as Edit Text
// takes it), is the profile `r{t5}`: every letter of the text as it lays
// out at each evaluation, the letters' strokes and never their counters,
// following a text parameter or a configuration that changes the text. A
// click inside a letter still picks that region alone.
//
// Whether `item` is a text's outline pick (a sketch curve `t<n>`).
bool isTextOutlinePick(const SelectionItem& item);
// The whole-text profile of a text's outline pick, at its occurrence and
// where it was clicked; any other item as it is.
SelectionItem wholeTextProfile(const SelectionItem& item);

// The panel's error for picks of several sketches where an input takes
// those of one sketch (mitcad#5378, CommandSupport.hpp's oneSketch): the
// sketches named as the Browser names them, in the order of their first
// pick, and what to do: "The selection holds areas of bottom and top:
// select areas of one sketch." (curves, points, or items of mixed kinds
// likewise). Empty when the picks are of one sketch or none.
QString severalSketchesText(const Selection& items, const CommandContext& context);

} // namespace mitcad::cmd
