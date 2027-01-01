// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <utility>

#include <QHash>
#include <QList>
#include <QPoint>
#include <QPointer>
#include <QStringList>
#include <QWidget>

#include "../framework/FeatureNameField.hpp"
#include "../framework/Selection.hpp"
#include "PaletteCreateTools.hpp"

class QAbstractButton;
class QCheckBox;
class QComboBox;
class QDialogButtonBox;
class QGridLayout;
class QHBoxLayout;
class QLabel;
class QMenu;
class QRadioButton;
class QToolButton;
class QVBoxLayout;

namespace mitcad {

class CommandRegistry;
struct CommandDef;

namespace sketch {

class PaletteWarnings;
class SketchController;

// The sketch palette, in the command panel's place while sketching:
// the sketch's name with its settings button (Preferences › Sketch), the
// Settings, Show and Snap to sections (mitcad#5804), the sketch tools
// grouped as the Sketch toolbar groups them (Create and Modify,
// mitcad#1027, mitcad#3202), the constraints, the drawing tool's auto
// constraints and Finish Sketch.
class SketchPalette : public QWidget {
  Q_OBJECT

public:
  // `constraints` are the ids of the constraint commands, in palette order.
  SketchPalette(SketchController& controller, CommandRegistry& registry, const QStringList& constraints,
                QWidget* parent = nullptr);

  // At least as high as its size hint (mitcad#5568): the scroll area it is
  // shown in (wrapPalette) lays it out no lower than its minimum, and its
  // sections' buttons are cut below their hint. Its width's minimum is the
  // layout's.
  QSize minimumSizeHint() const override;

  // Logs where the options are, for UI tests.
  void logLayout() const;
  // Logs where the options and the Auto constraint section, when shown,
  // are: again when the palette scrolls (mitcad#412).
  void logPlaces();
  // Logs the view the rows show in alone: again when the card around it
  // gets another height while the rows stay where they are (mitcad#6078).
  void logView() const;
  // Logs the folding headings in and out of that view, with it.
  void logHeadings() const;
  // The status line as text ("2 degrees of freedom") and whether Clean Up
  // Stale Projections is offered, for live MCP's ui_state (mitcad#265).
  QString statusText() const;
  bool cleanUpOffered() const { return m_cleanUpOffered; }
  // Whether Project Again is offered beside it (mitcad#1303).
  bool projectAgainOffered() const { return m_projectAgainOffered; }

  // The Create and Modify sections (mitcad#1027, mitcad#3202), made again
  // as the palette opens for a sketch: the Sketch toolbar's Create and
  // Modify groups' own buttons, a family button (PaletteFamilyButton) for
  // each submenu with a split button (Lines, Rectangles, Circles, Arcs),
  // and beside them the tools chosen from the Sketch tab's pins and the
  // counts of the tools' starts (planPaletteTools); the buttons stay as
  // they are until it opens again. Logged as "Palette create tools: line,
  // point, rectangle, … (counts|defaults)", a family by its layout
  // default.
  void chooseCreateTools(const QStringList& pinned);
  const QStringList& createTools() const { return m_createIds; }
  // Finish Sketch, with Cancel Sketch beside it (mitcad#2225), out of the
  // palette's own rows, for a page that keeps them in sight under the
  // scrolling palette (MainWindow's wrapPalette, mitcad#1027): their
  // button box, null without the command. Their places are logged with
  // the palette's wherever they are.
  QWidget* takeFinish();
  // Whether a command can be in the Create section and is counted when it
  // starts in a sketch: a tool or a command with a panel of the Sketch
  // tab's Create and Modify groups (not an action such as Delete or Copy).
  static bool isCreateTool(const CommandDef& def);
  // The Create section's candidates in the ribbon's order: Create, then
  // Modify, a submenu's commands together where its first one is.
  static QStringList createCandidates(const CommandRegistry& registry);
  // The command a family button shows and starts ("Lines" ->
  // "sketch.line_midpoint"), "" without that family's button.
  QString familyVariant(const QString& family) const;
  // What the open sketch lies on (mitcad#4296, sketchPlaneText), asked
  // with its uid as the title is shown: a line under the title that wraps
  // and never widens the palette, logged as "Palette sketch plane: Sketch1:
  // On: …".
  void setPlaneText(std::function<SketchPlaneText(const QString& sketch)> text) { m_planeText = std::move(text); }
  // Asks for that line again (mitcad#5469): a new sketch is not in the
  // design's snapshot yet when the palette first shows it.
  void refreshPlaneText() { refreshTitle(); }
  // The open sketch's name in an editable field of the title row, between
  // the title and what the sketch lies on (mitcad#6699), on a line of its
  // own under the row while there is no room; logged "Palette sketch name:
  // Sketch1" when the sketch's own name changes. refreshName shows it again.
  void setNaming(SketchNaming naming) { m_naming = std::move(naming); }
  void refreshName();
  // The Distance of the edited sketch's two selected points (mitcad#8214,
  // MainWindow::updateIdleCard): `row` as the selection card writes it, rich
  // text, empty for none; `waiting`: the row's room while the model is still
  // asked. Logged "Sketch Palette pair: Distance: 5 mm" ("none") when it
  // changes, for UI tests.
  void showPair(const QString& row, bool waiting);

signals:
  // The Auto constraint section was laid out shown: a scroll area around
  // the palette brings it into view (mitcad#412).
  void autoSectionShown(QWidget* section);
  // The `3D Sketch` box was checked (mitcad#1544): the main window turns
  // the open sketch into a 3D sketch in place.
  void convertTo3dRequested();
  // A section heading of the Floating layout folded or unfolded its
  // section (mitcad#5526): the palette's height changed, and the Command
  // card follows it at once.
  void sectionFolded();

protected:
  bool event(QEvent* event) override;
  void changeEvent(QEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // Keep Selection on Construction (X)'s row while the palette with it
  // there fits the width of the view it is shown in; else on a row of its
  // own, so that a longer translation does not make the palette wider than
  // its view and cut its rows' right ends, the settings button among them
  // (mitcad#5804). Back on the row once the view is wide enough again.
  void fitSettingsRow();
  void refresh();
  void refreshTitle();
  void showName(const FeatureName& name);
  // The Auto constraint section (mitcad#189): shown once the drawing tool
  // has drawn an entity, with the choices of its session.
  void refreshAuto();
  // The 3D Sketch box: unchecked, disabled while a tool has pending input
  // (mitcad#1544).
  void refreshSpatial();
  // Flip Sketch: disabled with the reason on a curved face, not there for a
  // drawing sketch, which lies on its sheet (mitcad#6971).
  void refreshFlip();
  void logAutoLayout();
  // The option sections' boxes, in the palette's order, and where each is
  // in the palette ((-1, -1): not shown).
  QList<QCheckBox*> optionBoxes() const;
  QList<QPoint> rowPlaces() const;
  // Logs the places again when the rows have moved since they were logged:
  // a wrapped text gets its height in a second pass of the layout, which
  // can come after the places of a sketch just opened (mitcad#6699).
  void checkRowPlaces();
  // Logs where the Clean Up Stale Projections button is, when shown.
  void logCleanUp() const;
  // A click on a warning: what it is about selected (mitcad#264).
  void selectWarning(int index);
  // A click on the status "Conflicting constraints": the conflicting
  // constraints and dimensions selected (mitcad#1566); and where that link
  // is, logged once it shows.
  void selectConflicts();
  void logConflictLink();
  // The Construction (X) box (mitcad#2040): the selected curves' state
  // while X would convert them, else the mode for new geometry; logged
  // when it changes.
  void refreshConstruction();
  // A section's command button: the action's icon, tooltip, shortcut and
  // checked state.
  QToolButton* commandButton(const QString& id, const QString& name) const;
  // A command button's size, look and focus, set up for its section.
  void setUpButton(QToolButton* button) const;
  // A tool family's button (mitcad#3202): its variants' menu, the variant
  // chosen (ToolVariants) or the layout's default.
  QToolButton* familyButton(const QString& group, const QString& family, const QStringList& variants,
                            const QString& primary);
  // The family button shows the variant ToolVariants chose, else the
  // layout's default; logged "Palette family Lines: line_midpoint".
  void applyFamilyVariant(const QString& path);
  // A command button's flat look with its checked state, in both layouts
  // (mitcad#3709).
  void styleButton(QToolButton* button) const;
  // Logs the Create and Constraints buttons' places, their rows and
  // whether any is clipped (mitcad#1027).
  void logButtons() const;
  // Logs a family button's corner place, "Palette paletteFamily_Lines corner
  // at x,y" (or out of sight), when it differs from the one last logged
  // (mitcad#3403).
  void logFamilyCorner(const QToolButton* button) const;
  // A Create or Modify button's click place, "Palette paletteFamily_Lines
  // at x,y" (or out of sight), as logButtons() logs it (mitcad#3785).
  QString buttonPlaceLine(const QToolButton* button) const;
  // Logs that place when it differs from the one last logged (mitcad#3785):
  // the button moved after the palette's places were logged.
  void logButtonPlace(const QToolButton* button) const;
  // logButtonPlace and logFamilyCorner for every Create and Modify button
  // in sight; what changed is logged (mitcad#3785). Called by each of their
  // PlaceWatchers.
  void logCreatePlaces() const;
  // Logs whether every row is whole within the panel (mitcad#1825: at a
  // large Text size and Icon size the Docked panel cut the labels).
  void logRows() const;
  // The sections' "…" buttons (mitcad#5482, GitHub mitcad/Mitcad#1756),
  // made again with the sections (chooseCreateTools): for each of Create,
  // Modify and Constraints, the user's layout's Sketch toolbar group's
  // commands the section shows no button for (paletteMoreCommands), and a
  // PaletteMoreButton in the last column of its last row (of a new row
  // when that is full) whose menu lists them; no button for an empty list.
  void makeMoreButtons(const QList<PaletteSectionPlan>& sections);
  // One section's button: `title` "Create", "Modify" or "Constraints",
  // `group` its toolbar group ("CREATE"), `buttons` how many buttons the
  // section shows before it.
  void makeMoreButton(const QString& title, const QString& group, QGridLayout* grid,
                      const PaletteSectionPlan& section, int buttons);
  // The menu's entries as it opens: the commands' text, icon, state and
  // tooltip, A to Z by their names now; logged "Palette more Create: <ids>".
  void fillMoreMenu(const QString& title, QMenu* menu);

  SketchController& m_c;
  CommandRegistry& m_registry;
  QLabel* m_title = nullptr;
  // Its name field (setNaming) and what places it.
  FeatureNameField* m_nameField = nullptr;
  TitleRowField* m_namePlace = nullptr;
  SketchNaming m_naming;
  QString m_loggedName;
  // What the sketch lies on (mitcad#4296; setPlaneText), on the title's row
  // and cut to its room (a PlaneLine), and its line last
  // logged.
  QLabel* m_plane = nullptr;
  std::function<SketchPlaneText(const QString&)> m_planeText;
  QString m_loggedPlane;
  QLabel* m_status = nullptr;
  // The status in every state (statusText), also where the label shows
  // none of it (mitcad#5568: the degrees of freedom are the badge's).
  QString m_statusHtml;
  QString m_loggedStatus; // what the label shows, last logged (UI tests, mitcad#5724)
  // The two selected points' Distance (showPair) and its line last logged.
  // It takes the status label's place while that is empty (placePair).
  QLabel* m_pair = nullptr;
  QString m_loggedPair = QStringLiteral("none");
  void placePair();
  // The solve's warnings and information under the status, each with its
  // level's icon (mitcad#1040: redundant constraints, unmet inactive ones).
  QLabel* m_solve = nullptr;
  QString m_loggedSolve; // its line last logged (UI tests)
  // The constraint whose notice the pointer is over (mitcad#1992).
  QString m_hoveredNotice;
  PaletteWarnings* m_warnings = nullptr; // under the status (mitcad#264)
  // The warnings' texts and the redundant constraints' ids last logged (UI
  // tests; mitcad#1171: the warnings group the redundant constraints).
  QString m_loggedWarnings;
  QString m_loggedRedundant;
  // The feature warnings' acknowledgement last logged (mitcad#3956).
  QString m_loggedAcknowledgement;
  // The settings button at the title row's right end (mitcad#5804):
  // Preferences › Sketch.
  QToolButton* m_settingsButton = nullptr;
  // Settings (mitcad#5804: Construction (X) and Keep Selection, 3D Sketch
  // and Look At).
  QCheckBox* m_construction = nullptr;
  QString m_loggedConstruction; // its state last logged (UI tests)
  // Keep Selection, on Construction (X)'s row (mitcad#4537): the saved
  // setting sketch/keepSelectionAfterConstraint.
  QCheckBox* m_keepSelection = nullptr;
  // Project Body References as Construction, under Construction (X)'s row
  // (mitcad#5897): the saved setting
  // sketch/projectBodyReferencesAsConstruction; a box without text and its
  // text beside it, wrapping in a narrow palette.
  QCheckBox* m_bodyConstruction = nullptr;
  QLabel* m_bodyConstructionText = nullptr;
  QVBoxLayout* m_settingsRows = nullptr;    // the Settings section's rows
  QHBoxLayout* m_constructionRow = nullptr; // Construction (X)'s row
  // The palette's least width with Keep Selection on Construction (X)'s
  // row, kept while Keep Selection has a row of its own (fitSettingsRow).
  int m_joinedWidth = 0;
  QPointer<QWidget> m_watchedView; // the view whose width fitSettingsRow follows
  QCheckBox* m_spatial = nullptr; // 3D Sketch: converts the sketch (mitcad#1544)
  // Snap to, a section of its own (mitcad#5804).
  QCheckBox* m_grid = nullptr;
  QCheckBox* m_extensions = nullptr; // Snap to line extensions (mitcad#2035)
  QCheckBox* m_alignment = nullptr;  // Snap to point alignment (mitcad#4282)
  // Show, a section of its own (mitcad#5804): each box checked while what
  // it names is shown.
  QCheckBox* m_dimensions = nullptr;
  QCheckBox* m_axes = nullptr; // Axes, on Dimensions' row (mitcad#4352)
  QCheckBox* m_constraints = nullptr;
  QCheckBox* m_points = nullptr; // Points (mitcad#1705)
  QCheckBox* m_profiles = nullptr; // on Points' row
  // Open Ends (mitcad#5753) on the row after Points, with the count at its
  // right while it is checked; the count last logged.
  QCheckBox* m_openEnds = nullptr;
  QLabel* m_openEndsCount = nullptr;
  QString m_loggedOpenEnds;
  // Unconstrained (mitcad#5804): the lasting highlight of what is free.
  QCheckBox* m_unconstrained = nullptr;
  // Bodies (was Hide Bodies, mitcad#3236), on Unconstrained's row: checked
  // unless the bodies are hidden.
  QCheckBox* m_showBodies = nullptr;
  int m_loggedBodiesShown = -1; // the bodies shown (1) or hidden (0), last logged; -1 before the first log (UI tests)
  QCheckBox* m_showAbove = nullptr; // Above Sketch (was Hide Above Sketch)
  QWidget* m_autoSection = nullptr;
  QRadioButton* m_autoFirst = nullptr;
  QRadioButton* m_autoLast = nullptr;
  QHash<QString, QCheckBox*> m_autoChecks; // by constraint type
  QString m_autoLogged;                    // the section as last logged
  // Clean Up Stale Projections under a warning about linked projections
  // that cannot follow (mitcad#252).
  QAbstractButton* m_cleanUp = nullptr;
  bool m_cleanUpOffered = false;
  // The status's conflict link has been logged since it showed.
  bool m_conflictLinkShown = false;
  // Project Again beside it, for those whose sources are there
  // (mitcad#1303).
  QAbstractButton* m_projectAgain = nullptr;
  bool m_projectAgainOffered = false;
  // Under a warning about a linked Convert to Curve whose splines no longer
  // follow their original pieces (mitcad#4153): Edit Convert to Curve and
  // Convert to Unlinked Sketch Geometry of it, by its id (empty: none).
  QAbstractButton* m_editFit = nullptr;
  QAbstractButton* m_unlinkFit = nullptr;
  QString m_fitOffered;
  // Selects the out-of-date record's splines and runs `command` on them.
  void repairFit(const QString& command);
  // The Create and Modify sections (mitcad#1027, mitcad#3202) and the
  // constraints' buttons.
  QWidget* m_createSection = nullptr;
  QWidget* m_modifySection = nullptr;
  QWidget* m_constraintSection = nullptr;
  QGridLayout* m_createGrid = nullptr;
  QGridLayout* m_modifyGrid = nullptr;
  QStringList m_createIds;
  QList<QToolButton*> m_createButtons; // both sections' buttons
  QList<QToolButton*> m_modifyButtons; // the Modify section's, also in m_createButtons
  // The tool families' buttons by their path ("SKETCH/CREATE/Lines"), with
  // the layout's default and the variants.
  struct Family {
    QToolButton* button = nullptr;
    QString primary;
    QStringList variants;
    QString shown;
  };
  QHash<QString, Family> m_families;
  // Each family button's corner line last logged (UI tests, mitcad#3403).
  mutable QHash<const QToolButton*, QString> m_loggedCorners;
  // Each Create and Modify button's place line last logged (UI tests,
  // mitcad#3785).
  mutable QHash<const QToolButton*, QString> m_loggedPlaces;
  // The option boxes' places in the palette as logged last; empty before
  // the first time and once the palette is hidden (checkRowPlaces).
  mutable QList<QPoint> m_loggedRows;
  bool m_checkingRows = false; // a check waits for the layout
  QList<QToolButton*> m_constraintButtons;
  QStringList m_constraintIds; // their commands, in their order
  QGridLayout* m_constraintGrid = nullptr;
  // The sections' "…" buttons (mitcad#5482) by the section's title
  // ("Create", "Modify", "Constraints"), with the commands of their menus;
  // a section without one has none here.
  struct More {
    QToolButton* button = nullptr;
    QStringList ids;
    QList<QWidget*> gaps; // the empty cells before it, filled (makeMoreButton)
  };
  QHash<QString, More> m_more;
  // The Floating layout's folding section headings (mitcad#5526,
  // PaletteSections), in the palette's order; empty in the Docked layout.
  QList<QToolButton*> m_sectionHeadings;
  QToolButton* m_finish = nullptr; // Finish Sketch
  QAbstractButton* m_lookAt = nullptr; // Look At, logged for UI tests (mitcad#1060)
  QAbstractButton* m_flip = nullptr;   // Flip Sketch, beside it (mitcad#6971)
  // Cancel Sketch beside Finish Sketch, both in m_finishButtons
  // (mitcad#2225, finishButtons).
  QToolButton* m_cancel = nullptr;
  QDialogButtonBox* m_finishButtons = nullptr;

  // The symbol filter on Show constraints' row (mitcad#3239, GitHub
  // mitcad/Mitcad#1104; PaletteSymbolFilter.cpp): Filter opens the list of
  // the sketch's constraint symbol types, A to Z, with Select All, Deselect
  // All and Projected geometry; OK applies the choices. While a filter is
  // on the button reads Filtered and shows checked, and Remove Filter (×)
  // beside it turns it off, its choices kept for the next Filter.
  void addSymbolFilter(QHBoxLayout* row);
  void openSymbolFilter();
  void refreshSymbolFilter();
  QToolButton* m_symbolFilter = nullptr;
  QToolButton* m_symbolFilterClear = nullptr;
  QPointer<QWidget> m_symbolFilterPopup;
  QString m_loggedSymbolFilter; // the button's state last logged
};

// Finish Sketch and Cancel Sketch for a sketch palette (mitcad#2225), in
// the platform's OK/Cancel order as a command panel's OK and Cancel
// (QDialogButtonBox): capsules in the Floating layout, Finish Sketch the
// prominent one, tool buttons with their icons in the Docked one; each
// follows its command's action. The two are kept apart by kKeptApartGap
// (12 px, mitcad#4622), logged `Sketch footer <prefix> gap <px>` as they are
// laid out. The buttons are named `<prefix>Finish` and
// `<prefix>Cancel`, the box `<prefix>FinishButtons`. Null (and both
// buttons null) without the Finish Sketch command; `cancel` stays null
// without Cancel Sketch's.
QDialogButtonBox* finishButtons(CommandRegistry& registry, const QString& prefix, QToolButton*& finish,
                                QToolButton*& cancel);

} // namespace sketch
} // namespace mitcad
