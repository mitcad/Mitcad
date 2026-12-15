// SPDX-License-Identifier: MIT
#pragma once

#include <array>

#include <QColor>
#include <QImage>
#include <QPainterPath>
#include <QString>

namespace mitcad {

// The orientation cube's face names (mitcad#430, mitcad#3131, GitHub
// mitcad/Mitcad#1075): the outline of a name as the cube's face texture
// draws it, Qt only, so that the unit tests can measure it.

// The heights of the names in percent (Preferences › Display, Label height,
// `view/cubeLabelHeight`): 100 (the default, the names as before), 110, 125
// and 150. They stretch the letters vertically only; their width stays.
inline constexpr std::array<int, 4> kCubeLabelHeights{100, 110, 125, 150};
// Whether the percentage is one of kCubeLabelHeights.
bool isCubeLabelHeight(int percent);

// The share of the face a name may fill across (a wider one is drawn
// smaller), and up and down when it is stretched.
inline constexpr double kCubeLabelRoom = 0.86;

// The name's outline on a face texture of `face` x `face` texels, centred
// on it: in bold, 0.20 of the face high, smaller where the name is wider
// than kCubeLabelRoom of the face, then stretched vertically to
// `heightPercent` (any value not of kCubeLabelHeights reads as 100), no
// taller than kCubeLabelRoom of the face. At 100 % it is the outline the
// cube always drew.
QPainterPath viewCubeLabelPath(const QString& label, int face, int heightPercent);

// A face's name as the cube shows it (mitcad#4264, GitHub mitcad/Mitcad#1477):
// the translated name in capitals, so that every face of every language is in
// the same case whatever case the catalogue has; scripts without case (前, 上)
// stay as they are.
QString viewCubeFaceName(const QString& translated);

// The cube's style (mitcad#4774, GitHub mitcad/Mitcad#1638; Preferences ›
// Display, Style, `view/cubeStyle`): Glass (the default, the see-through
// faces with their gradient and sheen, the bevels a shade apart) or Plain
// (the faces and bevels in one opaque neutral colour, lines along the
// faces' edges). Both are lit, follow the backdrop and show the hover.
enum class CubeStyle { Glass, Plain };
// Its id in the settings and the logs: "glass" or "plain".
QString cubeStyleId(CubeStyle style);
// The style of an id; any other id reads as Glass.
CubeStyle cubeStyleFromId(const QString& id);

// The lines along a Plain face's edges, in a share of the face's side: 1.2
// px on a face of the cube's nominal size (Size 100 %, its face about 60 px
// at the device pixel ratio), 1.6 px at 75 %, 0.8 px at 150 %.
inline constexpr double kCubePlainLineShare = 0.02;

// A Plain face's ground on its texture of `face` x `face` texels: the
// colour opaque everywhere, no gradient or sheen, and a line of
// kCubePlainLineShare of the side in `line` along its four edges, whole
// inside the texture. The name is painted over it as on the glass.
QImage plainCubeFace(int face, const QColor& fill, const QColor& line);

} // namespace mitcad
