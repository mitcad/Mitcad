// SPDX-License-Identifier: MIT
#pragma once

#include <QHash>
#include <QList>
#include <QLocale>
#include <QString>
#include <QStringList>

namespace mitcad::sketch {

// The Sketch Palette's Create section (mitcad#1027): two rows of the
// sketch tools the user starts most, drawing and modifying; since
// mitcad#3202 the Create and Modify sections, grouped as the Sketch
// toolbar's groups (planPaletteTools). Plain Qt Core, with Sort menus'
// collation (MenuSort) for the "…" menus (paletteMoreCommands).

// The buttons of the section: two rows of seven, as the constraints'.
constexpr int kPaletteCreateColumns = 7;
constexpr int kPaletteCreateCount = 2 * kPaletteCreateColumns;

// The tools before any is counted: Line, Rectangle, Circle, Arc, Polygon,
// Slot, Spline, Point, Trim, Extend, Offset, Fillet, Mirror, Dimension.
const QStringList& paletteCreateDefaults();

struct PaletteCreateChoice {
  QStringList ids;         // in the ribbon's order
  bool fromCounts = false; // a counted tool chose them; false: the defaults
};

// The Create section's tools: the commands pinned on the Sketch tab first
// (in their order), then the most started ones (by count, a tie in the
// ribbon's order), then the defaults, at most `limit`, each only when it is
// in `ribbon` (the tools that can be there, in the ribbon's order: Create,
// then Modify). The choice is shown in the ribbon's order, not by count.
PaletteCreateChoice choosePaletteCreateTools(const QStringList& ribbon, const QStringList& pinned,
                                             const QHash<QString, int>& counts,
                                             int limit = kPaletteCreateCount);

// How often each tool has started in a sketch: the local settings,
// "sketchToolCounts/<command id>" (sketchToolCounts/sketch.line=12).
QString paletteToolCountsGroup();
QHash<QString, int> paletteToolCounts();
// One more start of the tool, saved at once.
void countPaletteTool(const QString& id);

// "sketch.rectangle_center" -> "rectangle_center", for the log lines.
QString paletteToolName(const QString& id);

// The palette's Create and Modify sections as the Sketch toolbar groups
// them (mitcad#3202, GitHub mitcad/Mitcad#750).

// A top-level entry of a toolbar group: a command of its own or a submenu.
struct PaletteGroupEntry {
  QString family;  // the submenu's name ("Lines"); "" for a command of its own
  QStringList ids; // its commands that can be in the palette, in the menu's order
  QString button;  // its first command marked as the toolbar's button; "" for none
};

// A toolbar group ("CREATE") and its entries in the layout's order.
struct PaletteGroup {
  QString group;
  QList<PaletteGroupEntry> entries;
};

// A button of a section: a family's (a submenu with a button and more than
// one command: its variants, `id` the layout's default) or a command's.
struct PaletteButtonPlan {
  QString family;       // the submenu's name; "" for a command's button
  QString id;           // the command, a family's layout default
  QStringList variants; // a family's commands, in the menu's order
};

struct PaletteSectionPlan {
  QString group;
  QList<PaletteButtonPlan> buttons;
};

struct PaletteToolPlan {
  QList<PaletteSectionPlan> sections; // the groups' order; none without buttons
  // The quick tools beside the groups' own buttons (choosePaletteCreateTools).
  PaletteCreateChoice quick;
  // Every button's command (a family's layout default), in the sections'
  // order, for the log.
  QStringList ids() const;
};

// The sections' buttons: each group's own buttons as the toolbar shows them
// (a family button for a submenu with a button and more than one command, a
// button for a command marked as one), then the quick tools: the commands
// pinned on the Sketch tab, the most started and the defaults
// (choosePaletteCreateTools) among the group's other commands, up to `limit`
// buttons in all. A family's variant is a quick tool only when it is
// pinned: its family button reaches it. Every section in the layout's order
// (a family where its submenu is).
PaletteToolPlan planPaletteTools(const QList<PaletteGroup>& groups, const QStringList& pinned,
                                 const QHash<QString, int>& counts, int limit = kPaletteCreateCount);

// The "…" button of the Create, Modify and Constraints sections
// (mitcad#5482, GitHub mitcad/Mitcad#1756): a menu of the toolbar group's
// commands that the section shows no button for.

// A command of a toolbar group: its id and its name as the UI shows it
// (the action's text; a mnemonic's "&" and a shortcut after a tab do not
// count).
struct PaletteMoreEntry {
  QString id;
  QString label;
};

// Where a section's "…" button goes in its grid of `columns`: the last
// column of the last row, of a new row when the last row is full (or when
// the section has no buttons, the first row).
struct PaletteGridCell {
  int row = 0;
  int column = 0;
};
PaletteGridCell paletteMoreCell(int buttons, int columns = kPaletteCreateColumns);

// The commands of a section's "…" menu: the toolbar group's commands
// (`group`, its submenus' taken into one flat list, in the layout's order)
// that the section shows no button for: neither a button's command nor a
// variant of a family whose button the section shows (its corner reaches
// them). Each once, sorted by its label from A to Z in `locale`'s
// collation as Sort menus sorts (menuSortOrder: case-insensitive, numbers
// by their value; the same label in the layout's order). Empty: the
// section shows no "…" button.
QStringList paletteMoreCommands(const QList<PaletteMoreEntry>& group, const PaletteSectionPlan& section,
                                const QLocale& locale);

} // namespace mitcad::sketch
