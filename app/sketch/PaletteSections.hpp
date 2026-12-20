// SPDX-License-Identifier: MIT
// The Sketch Palettes' folding section headings in the Floating layout
// (mitcad#5526): a section's rows fold under its heading, as the Render
// cards' sections do (RenderWorkspace::flattenSections), so that a palette
// shortened by folding fits its card without scrolling. Each section's
// folded state is kept for the next sketches and the next start, one
// setting per section; every section is open at first.
#pragma once

#include <QString>

class QToolButton;
class QWidget;

namespace mitcad::sketch {

// The setting that keeps a palette section's folded state:
// "sketchPalette/folded/<section>" (section: "settings", "create",
// "sketch3dRelations", …).
QString paletteSectionSetting(const QString& section);
// Whether the user left the section folded; false (open) at first.
bool paletteSectionFolded(const QString& section);
void setPaletteSectionFolded(const QString& section, bool folded);

// A folding heading over `body`, which is already in its section's layout:
// a flat, checkable tool button (checked: open) with an arrow, down while
// open and right while folded, the title in sentence case, DemiBold, in the
// theme's secondary text colour (TextSecondary), its tooltip "Shows or
// hides <title>", reached with Tab and toggled with Space. It starts as the
// section was left (paletteSectionFolded) and, toggled, shows or hides
// `body`, saves the state and logs "Palette section <title> folded" or
// "… shown". Its object name is "paletteSection_<section>", its accessible
// name the title. Hiding and showing the section's own box leaves `body`
// as the heading has it, so a section shown only at times comes back as it
// was folded.
QToolButton* makeFoldingHeading(const QString& title, const QString& section, QWidget* body);

} // namespace mitcad::sketch
