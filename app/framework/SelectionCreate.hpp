// SPDX-License-Identifier: MIT
#pragma once

// The selection card's Create row (mitcad#619; app/COMMANDS.md, "What the
// framework does"): up to four CREATE commands that fit the selection, as
// buttons under the selection's text. The rule is here, in one place: the
// lists per kind of selection, Extrude first, and whether a command can
// use the whole selection.

#include <functional>

#include <QGroupBox>
#include <QString>
#include <QStringList>
#include <QVector>

#include "Selection.hpp"

class QToolButton;

namespace mitcad {

struct CommandDef;
class SelectionTileLayout;

// How many commands the row offers at most.
constexpr int kSelectionCreateButtons = 4;

// How many buttons the Create row's panel has: those and To-do after them
// (mitcad#8137).
constexpr int kSelectionCreateRowButtons = kSelectionCreateButtons + 1;

// The kinds of selection the row has a list for. Every item of the
// selection must be of the kind; a mixed selection is None.
enum class SelectionCreateKind {
  None,
  Profiles,     // sketch profiles, one or several
  PlanarFaces,  // planar faces of bodies
  Round,        // cylindrical faces and circular edges
  SketchPoints, // sketch points
  Path,         // sketch curves and edges (not all of them round)
  Bodies,       // bodies
  Planes,       // construction and origin planes
  // Placed components (occurrences), one or several (mitcad#4355): no
  // Create row; the Component row (selectionComponentCommands) instead.
  Components,
};

SelectionCreateKind selectionCreateKind(const Selection& selection);

// The command ids the row tries for a selection, in the row's order:
// Extrude first, then the kind's list (Loft only with two or more
// profiles). Empty for an empty or mixed selection.
QStringList selectionCreateCandidates(const Selection& selection);

// The command ids the row shows: the candidates that `fits` accepts (the
// command is enabled and can use the whole selection), the first
// kSelectionCreateButtons of them.
QStringList selectionCreateCommands(const Selection& selection, const std::function<bool(const QString& id)>& fits);

// Whether a command can use the whole selection, as it is selected before
// the command: a feature command whose first selection input is shown at
// the start and takes every item, as many as it takes, and which the
// definition offers for the selection (offeredFor; surface-only commands
// are never offered here); Create Sketch for one plane or planar face.
// Whether the command is enabled is the caller's.
bool takesWholeSelection(const CommandDef& def, const Selection& selection);

// The Simulate workspace's row (mitcad#5947), titled "Add to study": the
// commands of the shown study type's tab (`kind`: "static", "thermal",
// "thermal_stress", ...) the row tries for a selection, in its order.
// Faces: Temperature, Convection, Radiation, Heat Flux on Thermal; Fixed,
// Force, Pressure, Frictionless on the others. Bodies: Material, Heat
// Generation, Radiation on Thermal; Material on the others. Edges and
// vertices: the commands that take them. Empty for an empty or mixed
// selection. selectionCreateCommands' `fits` then picks the ones shown.
QStringList simulationCreateCandidates(const Selection& selection, const QString& kind);
QStringList simulationCreateCommands(const Selection& selection, const QString& kind,
                                     const std::function<bool(const QString& id)>& fits);

// The row's log line text: "Extrude | Revolve | Sweep", or "none".
QString selectionCreateLogText(const QStringList& names);

// The selection card's Component row (mitcad#4355, GitHub mitcad/Mitcad#1419),
// a second row under the Create row: the commands of the selected
// components' context menus for the whole selection, in its order. Its ids:
// Move/Copy is the registered command; the others are the window's own.
constexpr int kSelectionComponentButtons = 5;
inline const char* const kComponentCopy = "component.copy";
inline const char* const kComponentMoveCopy = "solid.move";
inline const char* const kComponentMaterial = "component.material";
inline const char* const kComponentGround = "component.ground";
inline const char* const kComponentUnground = "component.unground";
inline const char* const kComponentSelectable = "component.selectable";

// The Component row's command ids for a selection: Copy, Move/Copy,
// Material, Ground (Unground when every selected component is grounded,
// `allGrounded`; a mix shows Ground) and Selectable, for a selection of
// placed components only (SelectionCreateKind::Components); empty for any
// other selection, a mix of components and faces too.
QStringList selectionComponentCommands(const Selection& selection, bool allGrounded);

// The row: a "Create" group of up to four buttons with the command's icon
// and name, and after them To-do (mitcad#8137). A click asks for the command (commandRequested); the window
// starts it as the ribbon does, with the selection as its input. The
// buttons are made once and changed in place, so the row does not flicker
// when the selection changes; it is hidden when no command fits. The
// Component row (mitcad#4355) is the same panel with its own title, name
// and number of buttons; an entry of it may be a check (Selectable). The
// buttons share the panel's width and wrap onto more rows where a label
// would be cut (mitcad#5574): no tile shows an elided name.
class SelectionCreatePanel : public QGroupBox {
  Q_OBJECT

public:
  struct Entry {
    QString id;
    QString name;
    QString icon;
    QString tooltip;
    // A check button (mitcad#4355: Selectable): 1 checked, 0 unchecked;
    // -1 a plain button.
    int checked = -1;
    bool operator==(const Entry& other) const {
      return id == other.id && name == other.name && icon == other.icon && tooltip == other.tooltip &&
             checked == other.checked;
    }
    bool operator!=(const Entry& other) const { return !(*this == other); }
  };

  // The Create row: "Create", kSelectionCreateRowButtons buttons named
  // selectionCreate0… in selectionCreatePanel.
  explicit SelectionCreatePanel(QWidget* parent = nullptr);
  // Another row of the card (mitcad#4355): its title, `name` for the
  // panel's object name (`name`Panel) and its buttons' (`name`0…), and how
  // many buttons it has.
  SelectionCreatePanel(const QString& title, const QString& name, int buttons, QWidget* parent = nullptr);
  // Shows the entries (the first as many as the row has buttons); true
  // when they changed. Hidden when there are none.
  bool setEntries(const QVector<Entry>& entries);
  int buttonCount() const { return static_cast<int>(m_buttons.size()); }
  const QVector<Entry>& entries() const { return m_entries; }
  QToolButton* button(int index) const;
  // The Docked chrome: `title` (a section title) over the buttons instead
  // of the group box's frame and title, as AutoselectPanel's. The panel
  // takes it.
  void setSectionTitle(QWidget* title);
  // The row's title, also once a section title has it (mitcad#5947: the
  // Create row is "Add to study" in the Simulate workspace).
  void setRowTitle(const QString& title);
  QString rowTitle() const { return m_rowTitle; }
  // A name on one or two lines, as the button shows it: a name of several
  // words is broken at the space nearest its middle.
  static QString buttonText(const QString& name);
  // Whole labels on the tiles (mitcad#5574): how many columns `count`
  // tiles take in a row `width` pixels wide with `spacing` between them,
  // where the widest whole tile is `need` pixels: all of them on one row
  // when each tile has its room, else fewer columns, as many as keep every
  // tile whole, spread evenly over the rows (five in three columns: three
  // and two). A width not yet known (0 or less) keeps one row; at least
  // one column.
  static int tileColumns(int count, int need, int width, int spacing);
  // The tiles' columns as laid out last (the button count before that).
  int columns() const;
  // The shown entries' names whose tile is narrower than its whole label
  // (Qt would elide it): none once the panel has its width.
  QStringList cutLabels() const;

signals:
  void commandRequested(const QString& id);

protected:
  void paintEvent(QPaintEvent* event) override;

private:
  QVector<Entry> m_entries;
  QVector<QToolButton*> m_buttons;
  // The tiles' layout (mitcad#5574): places them in its setGeometry and
  // tells its height for a width; the panel moves nothing on a resize.
  SelectionTileLayout* m_tiles = nullptr;
  bool m_section = false; // setSectionTitle: no frame of its own
  QWidget* m_sectionTitle = nullptr;
  QString m_rowTitle;
};

} // namespace mitcad
