// SPDX-License-Identifier: MIT
#pragma once

// The style sheet of the sketch's value fields, which float over the view
// (a dimension's value, a tool's length or angle). Light by default: their
// own background, the role table's light text and frame, and a value that
// is not valid with the error's frame and fill (mitcad#1041). Dark
// (`dark` true) only while Preferences › Sketch › "Dark value fields on a
// dark view" is on and the view's background is dark (mitcad#5162, GitHub
// mitcad/Mitcad#1695; SketchController::darkFields): the same roles in
// their dark values, the `Surface` role as the background. The view's
// background, not the app's theme, decides: a light theme with a dark
// background has a dark view. Opaque either way (docs/ui-conventions.md
// "Sketches"). Selected text is the palette's pair, the accent (`Action`)
// with `AccentText` on it, as in every other field (mitcad#2086,
// docs/ui-conventions.md "States"); never `HoverFill`, the hovered row's.
// Plain Qt: the app's unit tests take this file alone with Theme.cpp.

#include <QString>

namespace mitcad::sketch {

QString valueFieldStyle(bool invalid, bool dark = false);

// The R/Ø switch inside a circle's or arc's value field (mitcad#3213): the
// field's text, and the button that is on as selected text is, the accent
// with `AccentText` on it; light or dark as the field.
QString sizeSwitchStyle(bool dark = false);

// The name label before a drawing tool's field ("Length", "Angle"): the
// text on its own opaque surface, light or dark as the field.
QString fieldLabelStyle(bool dark = false);

// The parameter's name inside the value editor ("d3 ="): the palette's
// muted text on the light field as before, the secondary text's dark value
// on a dark one.
QString editorNameStyle(bool dark = false);

} // namespace mitcad::sketch

// The width a drawing tool's numeric value field starts at (mitcad#5161,
// GitHub mitcad/Mitcad#1694). The room beside its text: the frame and
// padding of valueFieldStyle(), the line edit's own margin and cursor
// (kValueFieldFrame), and each icon button at its side, as wide as the line
// edit makes it (kValueFieldIconButton: 16 px icon, 6 px frame, 4 px
// margin; the fx button). SketchController's fieldFit counts the same, and
// adds the step buttons' room (mitcad#2327).
#include <QFontMetrics>

namespace mitcad::sketch {

constexpr int kValueFieldFrame = 2 * 1 + 2 * 4 + 2 * 2 + 4;
constexpr int kValueFieldIconButton = 16 + 6 + 4;
// A numeric field's width before the step buttons, as it always was: the
// default of the "Value field width" preference.
constexpr int kValueFieldWidth = 104;
// The fewest characters the preference allows.
constexpr int kMinValueFieldCharacters = 6;

// The characters (digits, as `metrics` draw them) a field of
// kValueFieldWidth makes room for beside its frame and fx button: the
// preference's default and its largest value; never fewer than
// kMinValueFieldCharacters.
int valueFieldDefaultCharacters(const QFontMetrics& metrics);

// The width of a numeric field with room for `characters` digits beside
// its frame and fx button: kValueFieldWidth for 0 (no preference) and for
// valueFieldDefaultCharacters() or more, so the default changes nothing;
// `characters` below kMinValueFieldCharacters count as that.
int valueFieldWidth(int characters, const QFontMetrics& metrics);

} // namespace mitcad::sketch
