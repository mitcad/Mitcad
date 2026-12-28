// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QByteArray>
#include <QColor>
#include <QIcon>
#include <QImage>
#include <QPixmap>
#include <QSize>
#include <QString>

#include "Theme.hpp"

namespace mitcad {

// What an icon is drawn on, which decides its colours: the widgets' palette
// (Palette: the light colours on a light palette, the dark ones on a dark
// palette), or a surface of its own, like the 3D view, whose background does
// not follow the palette.
enum class IconBackdrop { Palette, Light, Dark };

// The colour roles of the icons (mitcad#230). All the icons are one family:
// every #rrggbb of their sources stands for one role, whatever the file, and
// each role has one colour and opacity per theme (iconRoleColour). Status
// colours (errors, done, warnings) take the role table's; the others
// (a projection, the swatches of Appearance) keep their colour.
enum class IconRole {
  Outline,          // the line work
  TopFace,          // a solid's lit top face
  SideFace,         // a solid's side face
  FarSide,          // a solid's shaded far side
  PaleSurface,      // sheets, plates and other pale surfaces
  Hollow,           // white insides: paper, a hole, a frame
  ConstructionNear, // planes, the ruler and section faces in front
  ConstructionFar,  // planes behind
  ConstructionLine, // construction lines and points, plane outlines
  Action,           // what the command does: arrows, edges, the joint dot; the action blue
  Sketch,           // sketch geometry
  Pencil,           // a pencil outside sketching (Edit, Save As); a sketch's is SketchAccent
  Muted,            // secondary lines: grids, axes, hidden things
  SketchAccent,     // the sketch pencil, on the sketch commands and features: the sketches' violet (mitcad#2869)
  Status,          // a colour with a meaning of its own, kept
};

// The role of a colour of the icons' sources; none for a colour that is not
// one of the family's (an icon drawn with it would be left as drawn).
std::optional<IconRole> iconRole(const QColor& source);

// The colour of a role on a light or a dark theme, with its opacity in the
// colour's alpha; fills and strokes differ for the construction roles, the
// pencil and the sketch accent. A status colour of an error, a success or a warning is drawn in its
// role of the role table (iconStatusRole, mitcad#1041); any other stays
// itself, only made brighter on a dark theme where it has less than 3:1
// contrast with the dark surface.
QColor iconRoleColour(IconRole role, bool dark, bool stroke, const QColor& source = QColor());

// The role of the role table a status source colour is drawn in: the
// error's ring red, the success's green, the warning's yellow; none for the
// status colours that keep their own (a projection, Appearance's swatches).
std::optional<ColorRole> iconStatusRole(const QColor& source);

// An icon's SVG source with the colours of a theme: each fill, stroke and
// gradient stop gets its role's colour, and its opacity as fill-opacity,
// stroke-opacity or stop-opacity (the SVG renderer has no rgba()). Disabled:
// every role in the outline colour (white stays white); the whole icon is
// then painted at kDisabledIconOpacity. With an outline weight other than 1
// (mitcad#2092): every stroke of the Outline role, its own or inherited, at
// its width times the weight; the other roles' strokes keep their width (one
// that took the root's width gets that width as its own).
QByteArray themedIconSvg(const QByteArray& source, bool dark, bool disabled = false, double outlineWeight = 1.0);

// The outline weight of the toolbar panel's buttons and the timeline's icons
// (mitcad#2092): the sources' 1.3 drawn at 0.65. Everywhere else the icons
// keep the sources' outline.
constexpr double kThinOutlineWeight = 0.5;

// The opacity of a disabled icon, painted over the disabled colours.
constexpr qreal kDisabledIconOpacity = 0.34;

// An icon of app/icons (<name>.svg), rendered here so that no image plugin
// is needed; a null icon when there is no such file. The icon renders the
// drawing at the size and the device pixel ratio it is asked for (sharp on
// HiDPI screens) and when it is asked, so that it follows the palette. The
// disabled mode is the disabled colours at kDisabledIconOpacity on every
// platform; the selected mode is the style's. The outline weight as
// themedIconSvg's.
QIcon themeIcon(const QString& name, IconBackdrop backdrop = IconBackdrop::Palette, double outlineWeight = 1.0);

// An icon's SVG source as it is drawn on a selected row's fill (mitcad#6407):
// every line and every mark in `ink`, the selection's text colour, and the
// faces as faint tints of it, so that the drawing stays readable where the
// theme's own colours (the action's blue on the selection's blue) vanish and
// where a flat silhouette would hide the lines over the faces.
QByteArray selectedIconSvg(const QByteArray& source, const QColor& ink);

// `icon` as it is drawn on a selected row's fill, in `ink`, `size` large at
// the device pixel ratio: selectedIconSvg's drawing of an icon of themeIcon
// (or a copy of it), the silhouette in `ink` of any other icon.
QPixmap selectedIconPixmap(const QIcon& icon, const QSize& size, qreal ratio, const QColor& ink);

// An icon of themeIcon (or a copy of it, an action's) made again with an
// outline weight; any other icon as it is.
QIcon withOutlineWeight(const QIcon& icon, double outlineWeight);

// The ink of a mask icon (maskIcon) in a mode on a palette: the text's
// colour, as the label beside it (normal, and active: a hovered row keeps
// its text's colour); the disabled text's; on a selected row's accent the
// accent's text colour.
QColor maskIconInk(QIcon::Mode mode, const QPalette& palette = QGuiApplication::palette());

// An icon of a mask (mitcad#2758: a font's "Ag" sample in Edit Text's font
// drop-down): only the image's coverage (alpha) counts, drawn in
// maskIconInk of the application palette when the icon is drawn, so that it
// is as readable as the text beside it on either theme and after a theme
// change, while the mask itself is made once. The mask is fitted into the
// size asked, centred; a null image gives a null icon.
QIcon maskIcon(const QImage& mask);

// An empty icon, for the options without one in a list whose others have one,
// so that all their names start in one line (mitcad#7112).
QIcon blankIcon(const QSize& size);

// A small square of a colour, for the selection inputs of command panels.
QIcon swatchIcon(const QColor& color);

} // namespace mitcad
