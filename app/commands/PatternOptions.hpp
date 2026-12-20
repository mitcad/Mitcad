// SPDX-License-Identifier: MIT
#pragma once

// The pattern panels' Direction Type and Distance Type (mitcad#545,
// app/COMMANDS.md "Patterns"): how the choices map onto a definition's
// `symmetric` and `distance_type`, the length row's label, and the summary
// of the options the panels log when they add a pattern.

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QVector>

namespace mitcad {
class CommandState;
struct InputDef;
} // namespace mitcad

namespace mitcad::cmd {

// The Direction Type values: copies along the direction, or on both sides
// of the original.
QString oneDirection();       // "one"
QString symmetricDirection(); // "symmetric"

// The Direction Type a direction of a rectangular pattern's definition (or
// a circular or path pattern's definition) holds: symmetric when its
// `symmetric` is true, else one direction.
QString directionTypeOf(const QJsonObject& holder);

// Sets `symmetric` in a direction (or a definition) for the Direction
// Type: true for Symmetric, left out for One Direction (the default).
void setDirectionType(QJsonObject& holder, const QString& type);

// Whether a direction's Flip negates the distance it builds: not while the
// direction is symmetric (the panel hides Flip then).
bool flipApplies(const QString& directionType, bool flip);

// Rectangular Pattern's Distance Type To Object (mitcad#3316): each
// direction's extent measured from its From to its To Object.
QString toObjectDistance(); // "to_object"

// The length row's label for a Distance Type ("spacing", "extent", or a
// sketch pattern's "fit", mitcad#3957),
// with the direction's suffix: "Spacing", "Extent 2".
QString lengthLabel(const QString& distanceType, const QString& suffix = QString());

// The hint while a sketch Rectangular Pattern's arrow is dragged
// (mitcad#4021): it names the length row the arrow drags, by lengthLabel:
// "Drag: the Spacing follows …" by Spacing, "Drag: the Extent 2 follows …"
// by Extent or Fit to Extent in the second direction.
QString lengthDragHint(const QString& distanceType, const QString& suffix = QString());

// A rectangular, circular or path pattern's options in words, from its
// definition: "direction 1 symmetric, quantity 3, extent 40 mm; direction 2
// one direction, quantity 3, extent 100 mm", "symmetric, quantity 3, angle
// 90 deg", "one direction, quantity 4, spacing 15 mm, flipped". A
// two-sided rectangular pattern ends with "; two sides". Empty for other
// definitions.
QString patternOptionsText(const QJsonObject& def);

// The Pattern Type (choice `object_type`) of Rectangular Pattern, Circular
// Pattern, Pattern on Path and Mirror once the selection made before the
// command went to their inputs (mitcad#1290): Features when the Features
// input (`features`) took something, a timeline feature or a face a
// feature made (as that feature), and the Bodies input (`bodies`)
// nothing. Otherwise the type stays as it is (Bodies, the default); Faces
// is never chosen from the selection.
void choosePreselectedPatternType(CommandState& state);

// The Operation of Mirror and the patterns of bodies (choice `operation`,
// mitcad#539, mitcad#2617): New Body keeps the copies of bodies as bodies
// of their own, Join joins each copy to its original where they touch (the
// definition's `combine`).
QString newBodyOperation(); // "new_body"
QString joinOperation();    // "join"

// The Operation a mirror's or pattern's definition holds: Join
// when its `combine` is true, else New Body.
QString patternOperationOf(const QJsonObject& def);

// Sets `combine` in a definition for the Pattern Type and the Operation:
// true for Join of bodies, left out otherwise (Join applies to bodies only;
// the choice is hidden for features and faces).
void setPatternOperation(QJsonObject& def, const QString& objectType, const QString& operation);

// The Operation row (choice `operation`, New Body by default, or Join) of
// Mirror and of Rectangular Pattern, Circular Pattern, Pattern on Path,
// Pattern at Points and Table Pattern (mitcad#5483), with the given
// tooltip: shown for the Pattern Type Bodies only (choice `object_type`),
// hidden for Features, Faces and Components. Its value goes to the
// definition by setPatternOperation and back by patternOperationOf.
InputDef patternOperationInput(const QString& tooltip);

// Copies named by their cells (mitcad#2815; reference/solid-features.md "Patterns",
// `cell_names`): a pattern of features or faces that Rectangular Pattern,
// Circular Pattern or Pattern on Path adds asks for it, so that what
// refers to one copy (a pocket in copy (2, 1)) stays on that copy when the
// counts change. A pattern of bodies does not: its copies are bodies
// numbered by their elements whatever their faces are named. An edited
// pattern keeps what it had: one loaded without `cell_names` (a design
// made before, an import) keeps its element numbers' names.
//
// loadCellNames remembers, in the hidden check `element_names` of the
// state, that the loaded pattern names its copies by their element
// numbers; setCellNames sets `cell_names: true` in the definition unless
// so, or for bodies, and leaves it out otherwise.
void loadCellNames(const QJsonObject& feature, CommandState& state);
void setCellNames(QJsonObject& def, const QString& objectType, const CommandState& state);

// The Layout of Rectangular Pattern (choice `layout`, mitcad#3209;
// reference/solid-features.md "rectangular_pattern"): Grid, the copies in rows
// and columns (the default, every pattern made before), or Two Sides,
// Direction 1's run and Direction 2's run from the original, each with its
// own quantity and spacing, without the copies a grid adds between them.
QString gridLayout();     // "grid"
QString twoSidedLayout(); // "two_sided"

// The Layout a rectangular pattern's definition holds: Two Sides when its
// `layout` is "two_sided", else Grid.
QString layoutOf(const QJsonObject& def);

// Sets `layout` in a definition: "two_sided" for Two Sides, left out for
// Grid (the default; a grid saves as before).
void setLayout(QJsonObject& def, const QString& layout);

// The Direction Type a direction of a rectangular pattern is built with:
// one direction while the layout is Two Sides (whose runs go one way each;
// the panel hides Direction Type then), else the type chosen.
QString directionTypeIn(const QString& layout, const QString& directionType);

// Pattern increments, boundary and copies placed by hand (mitcad#5440;
// app/COMMANDS.md "Pattern increments, boundary and overrides").
//
// Whether a Distance Step's or a Size per Step's field leaves its key out
// of the definition: its expression is a plain number (with or without a
// unit) whose value is the default (0 for a Distance Step, 100 for a Size
// per Step), so a pattern without increments saves as before. An
// expression that names a parameter is always written, whatever its value
// is now, and so is one the model could not evaluate (NaN), whose message
// the model gives.
bool isDefaultStep(const QString& expression, double value, double defaultValue);

// The steps of element `element` along a pattern's directions (its cell,
// as the model's `overrides` take it): `quantities` and `symmetric` of the
// directions (one to three), the elements numbered along direction 1
// first, a symmetric direction's positions 0, 1, …, q − 1 − ⌊q / 2⌋, then
// −1, …, −⌊q / 2⌋, as the model numbers them; `twoSided`: direction 1's
// run, then direction 2's after the original. Trailing zero steps are left
// out; empty for the original and for a number beyond the elements.
QJsonArray elementCell(int element, const QVector<int>& quantities, const QVector<bool>& symmetric,
                       bool twoSided);

// A cell as the Copy field of an override shows it ("2, 1"), and back:
// numbers separated by commas, trailing zeros left out; what is not a
// whole number gives an empty cell.
QString cellText(const QJsonArray& cell);
QJsonArray cellOf(const QString& text);

// The Suppressed text ("2, 5") with `element` turned off or on again, the
// numbers in order: what a click on a copy's dot does.
QString toggledNumbers(const QString& text, int element);

// Scale Across the Pattern Only of Rectangular Pattern (mitcad#5710;
// reference/solid-features.md "Pattern increments, boundary and
// overrides"): the Size per Step scales the copies only in the plane of
// Directions 1 and 2 (the definition's `size_step_mode: "in_plane"`).
// scalesAcrossPatternOnly reads it from a definition; setSizeStepMode
// writes it where `inPlane`, and leaves the key out otherwise (the
// default, every pattern made before).
bool scalesAcrossPatternOnly(const QJsonObject& def);
void setSizeStepMode(QJsonObject& def, bool inPlane);

} // namespace mitcad::cmd
