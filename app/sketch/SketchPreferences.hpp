// SPDX-License-Identifier: MIT
#pragma once

// The Sketch page of Preferences (mitcad#860): "Scale the sketch to its
// first dimension", on by default. While it is on, a sketch action's
// `sketch.add_dimension` asks the model for the first-dimension rule
// (`scale_sketch`, reference/sketch-geometry.md "Scaling a sketch"): the first driving
// dimension of a sketch drawn out of proportion scales the whole sketch to
// it, in the same undo step.

#include <QJsonObject>
#include <QObject>

#include "CircleDimensionChoice.hpp" // Circle and arc dimensions (mitcad#3213, mitcad#5479)
#include "DrawingConstraints.hpp"    // Add constraints while drawing (mitcad#4341)
#include "KeepSelection.hpp"      // Keep the selection after a constraint (mitcad#4537)
#include "BodyReferenceConstruction.hpp" // Project body references as construction (mitcad#5897)
#include "PointAlignmentSetting.hpp" // Point Alignment (mitcad#4282, mitcad#8066)
#include "UsedSketchHiding.hpp"
#include "FinishedConstruction.hpp" // Hide construction geometry of finished sketches (mitcad#5841)

namespace mitcad::sketch {

// The preference (settings "sketch/scaleToFirstDimension"). Never saved:
// on, unless MITCAD_SKETCH_FIRST_DIMENSION_SCALE is 0 (the UI test
// libraries set it, so that their drawn sketches keep their sizes).
bool scaleToFirstDimension();
void saveScaleToFirstDimension(bool on);
// No saved value (Preferences › Restore Defaults, mitcad#1887): the
// default above applies again.
void resetScaleToFirstDimension();

// `command` with `scale_sketch` when it is a `sketch.add_dimension` and the
// preference is on; any other command as it is.
QJsonObject withFirstDimensionScale(const QJsonObject& command);

// "Click adds to the selection in sketches" (mitcad#1403, settings
// "sketch/clickAddsToSelection"), off by default: while it is on, a click
// in sketch mode with no tool or command running adds to the selection or
// removes from it, as Ctrl+click does; a click on empty space or Esc
// clears it, and a right click on what is not selected adds it. Picks of
// sketch tools and commands are unchanged.
bool clickAddsToSelection();
void saveClickAddsToSelection(bool on);

// "Esc leaves an unchanged sketch" (mitcad#1623, settings
// "sketch/escLeavesUnchangedSketch"), off by default: while it is on, Esc
// with nothing else to cancel in a sketch nothing was changed in leaves it
// as Finish Sketch does (MainWindow::escapeSketch); while it is off, Esc in
// a sketch only cancels and clears the selection.
bool escLeavesUnchangedSketch();
void saveEscLeavesUnchangedSketch(bool on);

// "Show profiles when a sketch opens" (mitcad#1670, GitHub
// mitcad/Mitcad#255, settings "sketch/showProfilesOnOpen"), on by default:
// each sketch opens with the palette's Show profiles as it says
// (SketchController::enter); the palette's checkbox still turns the shading
// on or off for that sketch only.
bool showProfilesOnOpen();
void saveShowProfilesOnOpen(bool on);

// "Project the face's edges into a sketch on a face" (mitcad#2051, GitHub
// mitcad/Mitcad#426, settings "sketch/projectFaceOnCreate"), on by default:
// Create Sketch on a planar face of a body asks `sketch.create` for
// `project_face`, so the sketch starts with the face's outline as a linked
// projection, in the same undo step. Unsaved, off while
// MITCAD_SKETCH_PROJECT_FACE is 0 (the UI test libraries set it, so that
// their sketches on faces start empty as their steps expect).
// Project's panel shows it too (mitcad#4700, GitHub mitcad/Mitcad#1617):
// a change saved there or here tells SketchPreferenceNotifier
// (projectFaceChanged), so that the other follows.
bool projectFaceOnCreate();
void saveProjectFaceOnCreate(bool on);
// No saved value (Restore Defaults): the default above applies again.
void resetProjectFaceOnCreate();

// Project's Geometry Type (mitcad#4700, GitHub mitcad/Mitcad#1618,
// settings "sketch/projectGeometryType": "normal" or "construction"),
// Normal by default and for an unknown value: the type Project's panel
// starts with (Construction also while the sketch's Construction (X) mode
// is on as Project opens), saved when the panel's Geometry Type changes,
// and the type of the face's outline a new sketch on a planar face gets
// while projectFaceOnCreate is on (`sketch.create`'s
// `project_face_construction`). Construction (X) pressed while Project
// runs changes Project's type for that run only.
bool projectAsConstruction();
void saveProjectAsConstruction(bool on);

// "Hide a sketch when a feature uses it" (mitcad#2393, mitcad#3414): the
// choice and its setting in UsedSketchHiding.hpp. The model reads it for
// the whole process (set_used_sketch_hiding in the bridge), which
// applyUsedSketchHiding tells it: at start, and whenever the setting is
// saved (saveUsedSketchHiding), reset or imported.
void saveUsedSketchHiding(UsedSketchHiding choice);
void applyUsedSketchHiding();

// "Apply Fit on sketch edit" (mitcad#3214, GitHub mitcad/Mitcad#793,
// settings "sketch/fitOnEdit"), off by default: while it is on, Edit Sketch
// on an existing 2D sketch frames the view as Fit does once the sketch and
// its layout are ready (MainWindow::editSketch), then zooms it by "Fit
// zoom" (settings "sketch/fitZoom", a percentage, 100 by default: the fit as
// it is; less shows more around it, more zooms in) about the fitted centre.
// "Apply Fit on sketch creation" (mitcad#8197, settings
// "sketch/fitOnCreate"), off by default and independent of it, does the same
// for a new 2D sketch (MainWindow::createSketch), with the same zoom. 3D
// sketches keep their own entry; Finish Sketch puts back the view the sketch
// was opened from either way.
bool fitOnEdit();
void saveFitOnEdit(bool on);
bool fitOnCreate();
void saveFitOnCreate(bool on);
constexpr int kMinFitZoom = 25;
constexpr int kMaxFitZoom = 400;
constexpr int kDefaultFitZoom = 100;
// Within kMinFitZoom..kMaxFitZoom; a saved value out of range is clamped.
int fitZoom();
void saveFitZoom(int percent);

// "Look at the sketch plane when a sketch opens" (mitcad#5163, GitHub
// mitcad/Mitcad#1687, settings "sketch/lookAtOnOpen"), on by default:
// Create Sketch and Edit Sketch of a 2D sketch turn the view to the
// sketch's plane (OcctViewer::beginSketchView). Off, they keep the view the
// user had, unless the plane is seen nearly edge-on; Finish Sketch and
// Cancel Sketch put back the view the sketch was opened from either way,
// Apply Fit on sketch edit and creation still fit along the kept view, and the Sketch
// Palette's Look At still turns. 3D sketches never turn.
bool lookAtOnOpen();
void saveLookAtOnOpen(bool on);
// No saved value (Restore Defaults): the default above applies again.
void resetLookAtOnOpen();

// "Circle and arc dimensions" (mitcad#3213, GitHub mitcad/Mitcad#792,
// settings "sketch/circleDimension": "auto", "radius" or "diameter"), Auto
// by default: what Sketch Dimension makes of one circle or arc picked by
// itself. Auto gives a circle and a slot's end arc a diameter and any other
// arc a radius (mitcad#5479); Radius and Diameter give both curves that
// one. The tool's right-click menu and the value editor's R/Ø switch change
// one placement only. The choice (`CircleDimension`) and its rule
// (`circleDimensionIsDiameter`, `isSlotEnd`) are in CircleDimensionChoice.hpp.
CircleDimension circleDimension();
void saveCircleDimension(CircleDimension choice);
// "auto", "radius", "diameter": the setting's value, and the choice of one
// (an unknown text is Auto).
QString circleDimensionId(CircleDimension choice);
CircleDimension circleDimensionOf(const QString& id);
// "Fade bodies" (mitcad#3236, GitHub mitcad/Mitcad#970, settings
// "sketch/fadeBodies", a percentage, 90 by default): how see-through Fade
// Bodies of a 2D sketch's menu makes the bodies while the sketch is edited
// (SketchController::BodyLook::Faded). Saving it tells
// SketchFadeNotifier, so that a sketch shown faded follows at once.
constexpr int kMinFadeBodies = 10;
constexpr int kMaxFadeBodies = 95;
constexpr int kDefaultFadeBodies = 90;
// Within kMinFadeBodies..kMaxFadeBodies; a saved value out of range is
// clamped.
int fadeBodiesPercent();
void saveFadeBodiesPercent(int percent);

// Tells the windows that Fade bodies changed (saveFadeBodiesPercent).
class SketchFadeNotifier : public QObject {
  Q_OBJECT

public:
  static SketchFadeNotifier& instance();

signals:
  void changed();
};

// "Show viewport size" (mitcad#3234, GitHub mitcad/Mitcad#888, settings
// "sketch/showViewportSize"), off by default: while it is on, the 2D sketch
// editor shows the width and height the view spans, in the design's length
// unit, under the pointer's position (SketchOverlay). A change saved here
// reaches the open sketch at once through SketchPreferenceNotifier; each
// sketch reads it again when it opens.
bool showViewportSize();
void saveShowViewportSize(bool on);

// Tells the open sketch editors about a saved change of the preferences
// above that they show while open.
class SketchPreferenceNotifier : public QObject {
  Q_OBJECT

public:
  static SketchPreferenceNotifier& instance();

signals:
  // saveShowViewportSize changed it.
  void viewportSizeChanged(bool on);
  // saveHidePlanesWhileSketching or resetHidePlanesWhileSketching changed
  // it (mitcad#3315): the main window draws the datums again.
  void hidePlanesChanged(bool on);
  // saveShowSketchPoints changed it, or an import set it
  // (followShowSketchPoints, mitcad#3625): every window's view and Sketch
  // Palette take it as their Show points.
  void sketchPointsChanged(bool on);
  // saveShowAutoselectAfterSketching changed it, or an import set it
  // (mitcad#3797): every window shows or hides its idle Autoselect.
  void autoselectChanged(bool on);
  // saveKeepSelectionAfterConstraint changed it (mitcad#4537): every
  // Sketch Palette's Keep Selection and an open Settings window's box show
  // it.
  void keepSelectionChanged(bool on);
  // saveProjectFaceOnCreate or resetProjectFaceOnCreate changed it, or an
  // import set it (mitcad#4700): an open Project panel's Project the
  // Face's Edges into a Sketch on a Face and an open Preferences window's
  // box show it.
  void projectFaceChanged(bool on);
  // saveShowCenterPoints changed it, or an import or Restore Defaults set
  // it (mitcad#4705): every window's view draws the centres as it says.
  void centerPointsChanged(bool on);
  // saveDarkValueFields changed it, or an import or Restore Defaults set
  // it (mitcad#5162): every open sketch restyles its value fields.
  void darkValueFieldsChanged(bool on);
  // saveHideFinishedConstruction changed it, or an import set it
  // (mitcad#5841): every window draws its sketches' construction curves as
  // it says.
  void finishedConstructionChanged(bool on);
  // saveDimensionText changed it, or an import or Restore Defaults set it
  // (mitcad#5804): every open sketch's dimensions show it at once.
  void dimensionTextChanged();
  // saveProjectBodyReferencesAsConstruction changed it, or an import or
  // Restore Defaults set it (mitcad#5897): every Sketch Palette's Project
  // Body References as Construction and an open Preferences window's box
  // show it.
  void bodyReferenceConstructionChanged(bool on);
  // An import or the settings sync set Point Alignment (mitcad#8066): every
  // window's drawing tools and Sketch Palette follow it.
  void pointAlignmentChanged(bool on);
};

// "Hide planes while sketching" (mitcad#3315, GitHub mitcad/Mitcad#1118,
// settings "sketch/hidePlanesWhileSketching"), on by default: while a 2D
// sketch is edited, the view leaves out the squares of the origin planes
// and of every construction plane, the sketch's own included
// (MainWindow::showDatums); the origin's axes and point, construction axes
// and points, coordinate systems and Intersection Curves stay as their
// light bulbs say. Display only: no light bulb changes. 3D sketches keep
// their planes. A change saved here or reset reaches an open sketch at once
// through SketchPreferenceNotifier::hidePlanesChanged.
bool hidePlanesWhileSketching();
void saveHidePlanesWhileSketching(bool on);
// No saved value (Restore Defaults): the default above applies again.
void resetHidePlanesWhileSketching();

// "Show sketch points" (mitcad#3625, settings "sketch/showSketchPoints"),
// off by default: whether the end, center and lone points of sketches get
// markers, the edited 2D sketch's, the finished 2D sketches' shown in the
// 3D view and 3D sketches'. Hidden markers still pick, hover, drag and snap
// (OcctViewer::setSketchPointsHidden). The Sketch Palette's Show points
// starts from it and changes it for the rest of the session only
// (sessionShowPoints); this is what is saved. It replaces the palette's
// saved "sketch/showPoints" of before, which is no longer read: its false
// meant what the default now is, and its true does not turn this on.
bool showSketchPoints();
// Saves it; a change resets the session's Show points to it and tells
// every window (SketchPreferenceNotifier::sketchPointsChanged).
void saveShowSketchPoints(bool on);
// The session's Show points to the saved preference, and every window told
// (an import of preferences, which writes the setting itself).
void followShowSketchPoints();
// Show points for this session: as the palette last set it, in any window,
// else the preference.
bool sessionShowPoints();
void setSessionShowPoints(bool on);

// "Show center points" (mitcad#4705, GitHub mitcad/Mitcad#1568, settings
// "sketch/showCenterPoints"), on by default: while Show points is off,
// whether a circle's, arc's or ellipse's centre keeps its marker. Off, it is
// drawn without one as the other points on curves (it still picks, hovers,
// drags and snaps; OcctViewer::setSketchCentresShown), and the overlay
// paints none over a highlighted curve. Show points on draws every point
// whatever this says. No Sketch Palette box: only Preferences changes it.
bool showCenterPoints();
// Saves it; a change tells every window
// (SketchPreferenceNotifier::centerPointsChanged).
void saveShowCenterPoints(bool on);

// "Show Autoselect after sketching" (mitcad#3797, settings
// "sketch/showAutoselectAfterSketching"), on by default: whether the idle
// selection card of the Floating layout and the Docked Command panel (and
// the native macOS inspector) shows Autoselect's profile groups of the last
// unused sketch. Off, the card leaves them out; profiles picked in the view
// and every command's own start (Extrude's Manual Profile Selection
// included) are as they were. Read each time the window sets its idle page
// (MainWindow::updateAutoselect); a change saved here reaches every window
// at once through SketchPreferenceNotifier::autoselectChanged.
bool showAutoselectAfterSketching();
// Saves it; a change tells every window.
void saveShowAutoselectAfterSketching(bool on);

// "Link projected geometry by default" (mitcad#3836, GitHub
// mitcad/Mitcad#1337, settings "sketch/linkProjectedGeometry"), on by
// default: whether Project's picks follow their sources (Projection Link);
// off, they keep their place with their sources remembered, so that the
// geometry's Projection Link can link them later. Project with Options…'s
// Projection Link starts from it and changes it for that time only.
bool linkProjectionsByDefault();
void saveLinkProjectionsByDefault(bool on);

// The Sketch Palette's Show axes (mitcad#4352, GitHub mitcad/Mitcad#1503;
// saved since mitcad#4630, GitHub mitcad/Mitcad#1610, settings
// "sketch/showAxes"), on when nothing is saved: as the palette last set it,
// in any window and at the next start. Only the palette changes it
// (SketchController::setShowAxes, which tells the other windows).
bool showSketchAxes();
void saveShowSketchAxes(bool on);

// The Sketch Palette's Show dimensions and Show constraints (mitcad#5365,
// GitHub mitcad/Mitcad#1718, settings "sketch/showDimensions" and
// "sketch/showConstraints"), both on when nothing is saved: as they were
// last set, in any window and at the next start. Every path that changes
// them saves them (SketchController::setShowDimensions and
// setShowConstraints, which tell the other windows): the palette's boxes,
// Hide/Show Constraints and Dimensions (A) and a double-click on a shown
// dimension outside sketch mode. Not in Preferences; Export Settings
// carries both, as Show axes (mitcad#6470).
bool showSketchDimensions();
void saveShowSketchDimensions(bool on);
bool showSketchConstraints();
void saveShowSketchConstraints(bool on);

// The Sketch Palette's Show › Open Ends (mitcad#5753; saved since
// mitcad#6296, GitHub mitcad/Mitcad#1893, settings "sketch/showOpenEnds"),
// off when nothing is saved: as the palette last set it, in any window, at
// the next sketch edit and at the next start. Only the palette changes it
// (SketchController::setShowOpenEnds, which tells the other windows). Not
// in Preferences; Export Settings carries it, as Show axes (mitcad#6470).
bool showSketchOpenEnds();
void saveShowSketchOpenEnds(bool on);

// "Keep the selection after a constraint" (mitcad#4537, the setting and
// what it does in KeepSelection.hpp): saves it; a change tells every
// Sketch Palette and Preferences (SketchPreferenceNotifier::
// keepSelectionChanged).
void saveKeepSelectionAfterConstraint(bool on);

// "Pause alignment hints with" (mitcad#4771, GitHub mitcad/Mitcad#1539,
// settings "sketch/alignmentHintsPauseKey": "alt-or-shift", "alt" or
// "shift"), Alt or Shift by default: the key that, held while a 2D sketch
// tool runs, pauses the alignment hints (Line Extensions and Point
// Alignment: no line or point is acquired, the cursor snaps to neither;
// SketchController). With one key chosen, the other no longer pauses them,
// and a Pointer move gesture without the chosen key navigates while the
// tool runs (OcctViewer::pointerMoveAllowed). Dragging a point (Shift or
// Alt: placed freely), the drawing sheet, 3D sketch tools and image
// calibration keep both keys. Read each time it is needed, so a change in
// Preferences applies at once.
enum class HintPauseKey { AltOrShift, Alt, Shift };
HintPauseKey hintPauseKey();
void saveHintPauseKey(HintPauseKey choice);
// "alt-or-shift", "alt", "shift": the setting's value, and the choice of
// one (an unknown text is Alt or Shift).
QString hintPauseKeyId(HintPauseKey choice);
HintPauseKey hintPauseKeyOf(const QString& id);
// The keys of `choice`: Alt, Shift, or both.
Qt::KeyboardModifiers hintPauseKeys(HintPauseKey choice);
// Whether `modifiers` hold a key that pauses the alignment hints now.
bool pausesAlignmentHints(Qt::KeyboardModifiers modifiers);

// "Dark value fields on a dark view" (mitcad#5162, GitHub
// mitcad/Mitcad#1695, settings "sketch/darkValueFields"), off by default:
// while it is on and the view's background is dark, the value fields a
// sketch shows over the view (a drawing tool's fields and their name
// labels, the dimension value editor, its R/Ø switch) and the labels of
// its dimensions (mitcad#6956, DimensionLabelLook.hpp) take the colour
// roles' dark values (SketchFieldStyle.hpp); on a light background, and
// while it is off, they are light as before. Saving it tells every open
// sketch (SketchPreferenceNotifier::darkValueFieldsChanged).
bool darkValueFields();
void saveDarkValueFields(bool on);

} // namespace mitcad::sketch

// "Value field width" (mitcad#5161, GitHub mitcad/Mitcad#1694, settings
// "sketch/valueFieldCharacters"): the characters a drawing tool's numeric
// value field makes room for when it starts (SketchController::setFields,
// valueFieldWidth() in SketchFieldStyle.hpp); a longer value or expression
// still widens it and it shrinks back (mitcad#1724). Not saved by default:
// the fields are as wide as they always were. Read when a tool starts, so a
// change applies to the next tool.
namespace mitcad::sketch {

// The saved count, kMinValueFieldCharacters or more; 0 when none is saved.
int valueFieldCharacters();
// Saves `characters`; at `defaultCharacters` or more (what the default
// width holds, valueFieldDefaultCharacters()) it takes the setting away.
void saveValueFieldCharacters(int characters, int defaultCharacters);
void resetValueFieldCharacters();

} // namespace mitcad::sketch

// "Snap to alignment guides" (mitcad#5755, GitHub mitcad/Mitcad#1808,
// setting "sketch/snapToAlignmentGuides"), on by default: whether the
// guides of the points Point Alignment acquired move the cursor. Off, a
// drawing tool still shows the dashed guides near an acquired point's
// horizontal and vertical lines and where two of them cross, but they give
// the tool no position, no snap marker and no Horizontal or Vertical
// constraint; the other snaps, Line Extensions among them, are as before.
// Read each time it is needed, so a change in Preferences applies at once.
namespace mitcad::sketch {

bool snapToAlignmentGuides();
void saveSnapToAlignmentGuides(bool on);

} // namespace mitcad::sketch

// "Hide construction geometry of finished sketches" (mitcad#5841, GitHub
// mitcad/Mitcad#1835): the setting and its rule in FinishedConstruction.hpp.
// Saving a change tells every window
// (SketchPreferenceNotifier::finishedConstructionChanged), which draws its
// sketches again at once.
namespace mitcad::sketch {

void saveHideFinishedConstruction(bool on);

} // namespace mitcad::sketch

// "Dimension text" (mitcad#231; in Preferences › Sketch since mitcad#5804,
// settings "sketch/dimensionText": "value", "name" or "name_value"), Value
// by default and for an unknown text: what a sketch dimension shows, its
// value, its parameter's name (d3) or both ("d3 = 25 mm"). Saving a change
// tells every open sketch (SketchPreferenceNotifier::dimensionTextChanged),
// which shows it at once.
namespace mitcad::sketch {

enum class DimensionTextChoice { Value, Name, NameValue };
DimensionTextChoice dimensionText();
void saveDimensionText(DimensionTextChoice choice);
// "value", "name", "name_value": the setting's value, and the choice of one.
QString dimensionTextId(DimensionTextChoice choice);
DimensionTextChoice dimensionTextOf(const QString& id);

} // namespace mitcad::sketch

// "Project body references as construction" (mitcad#5897, the setting and
// what it does in BodyReferenceConstruction.hpp): saves it; a change tells
// every Sketch Palette and Preferences (SketchPreferenceNotifier::
// bodyReferenceConstructionChanged).
namespace mitcad::sketch {

void saveProjectBodyReferencesAsConstruction(bool on);

} // namespace mitcad::sketch
