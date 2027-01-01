// SPDX-License-Identifier: MIT
#pragma once

// A drawing open in its own view (mitcad#707, app/COMMANDS.md "Drawings"):
// it takes the place of the 3D view, as a workspace does, until Close
// Drawing leads back. Its bar has the sheets as tabs (and + for another),
// Sheet… for the sheet's size, scale, projection method, units, template and
// title block, Add Revision… for a row of the drawing's revision table,
// the window's Edit Parameters… (addBarAction, mitcad#1582), and
// under them the drawing tools (DrawingTools.hpp, each also a command of
// the window: drawing.*) in captioned groups with Export… (PDF, SVG, DXF)
// last; beside the sheet a panel shows the active tool's options or the
// selected view's properties. Everything goes to the model as its drawing
// commands through the main window (DocumentHost), so each is an undo
// step and the drawing follows undo and the model's changes (`refresh`).
// The tool's hint shows over the sheet; results and refusals go to the
// window's status bar.
//
// While it is open, Delete and Esc are its own wherever the focus is in
// it: Delete deletes the selected items, never the model's selection
// behind the sheet; Esc ends the tool, then clears the selection, and
// never closes the drawing (mitcad#725). The single-key shortcuts of the
// model's commands (those of the ribbon's tabs: E, H, …) do nothing while
// the focus is in it, so a stray key does not close the drawing (the
// window's menus' shortcuts, Undo, Redo and Save, still work).
//
// It is a child of the 3D view and covers all of it, edge to edge
// (mitcad#1008): its bar and sheet start below the rows that float over the
// view's top (OcctViewer::overlayInsets) and right of a card at the view's
// left side (the Floating layout's Drawings card, mitcad#1990), which thus
// stands in a column of its own, its top level with the bar's; a card at
// the right side narrows the bar's controls. So it shows the same in
// every layout. The Chat card on the view's right edge (mitcad#3645) is in
// the view's overlay insets: the bar, the sheet and its panel end left of
// it. Logs "Drawing column at x,y beside card x,y WxH" (or "beside no
// card") and "Drawing column ends at x" when they change.
// While it is open the window shows the ribbon's DRAWING tab and, in the
// Floating layout, no card but the Drawings card and the Chat card as Chat
// has it (MainWindow::drawingCards).
//
// Logs "Drawing area x,y WxH, view x,y WxH": its rectangle and the 3D
// view's in the window.
//
// Logs: "Drawing opened: D1 Drawing1, sheet 1 of 2", "Drawing closed",
// "Drawing tool: Section View" (or "selection"), "Drawing selection
// cleared", "Drawing tool <name> at x,y", "Drawing group <caption> at x,y"
// and "Drawing <button> at x,y" (Close Drawing, Sheet, Export, Add Sheet,
// Sheet tab <n>), "Drawing sheet tab pressed: <n>" (or "none"), "Drawing
// sheet <n> shown", "Drawing command: <json>" and "Drawing command
// refused: <why>", "Drawing panel <field> at x,y", "Drawing picked <what>
// (<n>): <the model's pick>" and "Drawing pick: nothing at x,y" (an
// annotation tool's clicks), "Drawing hover: <what>" (what a click would
// pick, "nothing"), "Drawing shortcut ignored: E", "Drawing view <n>
// scale: 1:1.5 (0.667)" (its panel's Scale field and the model's scale),
// "Drawing scale refused: <text>" (mitcad#1169), and for dimension spacing
// (mitcad#1173) "Drawing snap: 12.00 mm x2" (the snap shown while a
// dimension is placed or dragged), "Drawing dimension placed: line_offset
// -24.00, beyond 12.00 mm, snapped to 12.00 mm x2 of annotation 1" (or
// "free" with Shift or Alt, "not snapped") and "Drawing dimension moved: …".
//
// Edit Title Block (a sheet tab's menu and the sheet's menu, mitcad#1625)
// turns the title block editor on (TitleBlockEditor.hpp): the drawing tools
// wait, the panel shows its tools (Select, Line, Field, Image…), its Grid,
// the block's Width and Height, the selected field's Label, Text and Text
// Height, Delete, and Done (edit_drawing_title_block: the sheet's copy of
// its template) or Cancel. Logs "Title block editor: on, sheet 1: 9 lines,
// 10 fields, 0 images", "Title block tool: line", "Title block image
// chosen: logo.png (png)", "Title block field 11: label STOCK, text
// {material}, height 3.5", "Title block editor: done (…)" and "Title block
// editor: cancelled".
//
// A cut sheet (mitcad#853) opens here too: its parts are the sheet's views
// (dragged to move them, turned from their menu or their panel's Rotation),
// the bar shows Add Parts… and Export… (DXF, SVG, the parts' names on the
// layer LABEL or not) instead of the drawing tools, and Material… instead
// of Sheet…. Logs "Cut sheet Add Parts dialog opened: <n> bodies", "Cut
// sheet warnings: <the model's>" (or "none") when they change, "Cut sheet
// Add Parts dialog also lists: <a frame's plate or coped end>", "Cut sheet
// labels: on" and "Exported <path>: cut sheet <name>, <n> parts".

#include <functional>
#include <optional>
#include <utility>

#include <QHash>
#include <QElapsedTimer>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeySequence>
#include <QLineF>
#include <QList>
#include <QMap>
#include <QPair>
#include <QPoint>
#include <QPointF>
#include <QPointer>
#include <QRectF>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QWidget>

#include "../framework/InputTurn.hpp"
#include "DraftConstraintMarks.hpp"
#include "DraftSelection.hpp"
#include "DraftingTiles.hpp"
#include "DrawingSketchOverlay.hpp"
#include "DrawingTemplates.hpp"
#include "DrawingTools.hpp"
#include "TitleBlockEditor.hpp"
#include "ViewPlacingPreview.hpp"
#include "ViewportPlacing.hpp"

class QAction;
class QComboBox;
class QContextMenuEvent;
class QFormLayout;
class QHBoxLayout;
class QPainter;
class QTransform;
class QKeyEvent;
class QVBoxLayout;
class QLabel;
class QListWidget;
class QMenu;
class QMouseEvent;
class QWheelEvent;
class QScrollArea;
class QTabBar;
class QTimer;
class QToolButton;

namespace mitcad {

class CommandContext;
class DocumentHost;
class DraftCommandHistory;
class DraftCommandLine;
class DraftSnapToggles;
class OcctViewer;
class PickList;
class ResultRows;
struct SpaceMouseRates;
enum class SpaceMouseMode;

namespace drawings {

class DraftingCanvas;
class DraftPreviewer;
class DraftSnapper;
class DraftTextEditor;
class DrawingSheetView;
struct SheetAnnotation;

class DrawingWorkspace : public QWidget {
  Q_OBJECT

public:
  // `title`: the design's name, for the title block of the root's
  // drawings without a title of their own. `camera`: the 3D view's
  // direction as a base view's `direction` takes it (`{"toward_eye",
  // "up"}`), for Current View. `modelShortcut`: whether a key is the
  // shortcut of a command of the model's ribbon tabs.
  DrawingWorkspace(OcctViewer* viewer, DocumentHost& host, std::function<QString()> title,
                   std::function<QJsonObject()> camera, std::function<bool(const QKeySequence&)> modelShortcut);

  // Opens a drawing (`D1`) on its first sheet; false when the model has
  // no such drawing.
  bool open(const QString& uid);
  // The drawing left by the user: Close Drawing, another workspace, Home and
  // the Start page's cards, a command of the 3D view (mitcad#6417). Changes
  // in a title block being edited are asked about first; false when the user
  // keeps editing: the drawing and the editor stay as they were.
  [[nodiscard]] bool leaveDrawing();
  // What the changes of a title block being edited would be lost with: the
  // drawing left (another one opened, too), or its design closed, replaced
  // or saved (mitcad#6418).
  enum class TitleBlockLoss { Drawing, Design };
  // Whether what was asked for may go on although it drops the title block
  // being edited: true without changes, the editor then still on; else the
  // user's answer to a warning, whose Discard Changes ends the editor at
  // once and whose Keep Editing leaves it as it was (mitcad#6417).
  [[nodiscard]] bool mayDropTitleBlock(TitleBlockLoss loss);
  // Whether a title block is being edited with changes, a value typed and
  // not entered yet included; nothing is asked or changed (a file read
  // again by itself then waits, mitcad#6418).
  bool titleBlockChanged() const;
  // The title block being edited kept in the drawing as with Done, one undo
  // step, before its sheet is left or deleted (mitcad#6418); without changes
  // the editor only ends. False when the model refuses the block: the editor
  // stays on, the reason in the status bar.
  [[nodiscard]] bool keepTitleBlock();
  // Before Undo (`back`) or Redo runs (mitcad#6420): the step may take the
  // sheet whose title block is being edited away, or its whole drawing.
  // Changes are then asked about as in mayDropTitleBlock, and false means
  // the step is not to run; without changes the editor ends. With `ask`
  // false nobody is asked: false when there are changes. A sheet that only
  // gets another place keeps its editor (stepDone).
  [[nodiscard]] bool beforeHistoryStep(bool back, bool ask = true);
  // The same before a model command of an AI assistant, which asks nobody:
  // Undo and Redo, the drawing or the sheet deleted, sheets added, moved or
  // deleted before it.
  [[nodiscard]] bool beforeAgentCommand(const QJsonObject& command);
  // The step or the command has run (`ran`) or was refused, the sheet not
  // yet drawn again: the editor follows its sheet to its new place.
  void stepDone(bool ran);
  // Before the window's Undo or Redo (mitcad#6791): a drafting command
  // running on the command line ends as Esc ends it, what it did staying as
  // one step, so that Undo takes back whole commands and the line shows no
  // prompt of a command the changed drawing has ended.
  void endDraftCommandForStep();
  // Closed without a question: the drawing or its design is gone.
  void closeDrawing();
  // A command of the window waits for the model: the jobs that only prepare a
  // click (a placed view's preview, the picks) stop, and with `leaving` the
  // sheet's too (mitcad#8169). A job of anything else is left alone. The drawing
  // stays open; what it still wants it asks for again once the model is idle.
  void makeWay(bool leaving);
  bool isOpen() const { return !m_drawing.isEmpty(); }
  // The sheet beside the panel: the view's version watermark keeps to its
  // lower right while the drawing is open (mitcad#1209).
  QWidget* sheetView() const;
  // The drawing area shown: the sheet, or the Model tab's drawing area
  // while it is shown (mitcad#5347: the watermark keeps clear of the
  // command line under it).
  QWidget* drawingArea() const;
  QString drawing() const { return m_drawing; }
  // The sheet shown (0-based), and another one shown as a click on its tab
  // shows it (the Drawing workspace's Drawings card, mitcad#1990); false when
  // the title block edited on the sheet shown is refused (keepTitleBlock).
  int sheet() const { return m_sheet; }
  bool chooseSheet(int index) { return switchSheet(index); }
  // The model changed (a command, undo, another design): the sheet is
  // asked for again; the workspace closes when its drawing is gone. From
  // the projection cache when it holds every view; otherwise drawn in a
  // job of its own (mitcad#1997, drawInJob), the sheet shown meanwhile.
  void refresh();
  // A job of the model started (mitcad#4659, DocumentSession::jobStarted):
  // a drawing command's (`label` its name: edit_drawing_view,
  // edit_drawing_annotation, …) is timed from here to the sheet's paint
  // (DrawingSheetView::markEdit) while a drawing is open.
  void modelJobStarted(const QString& label);
  // Runs a tool by its id ("drawing.base_view"), as its button and its
  // command do. While the Model tab is shown, a tool that draws runs its
  // drafting command in the model space (modelSpaceInputs, mitcad#5346)
  // and one that works on a sheet only is refused.
  void startTool(const QString& id);
  // Drawing sketches (mitcad#5811, DrawingWorkspaceSketch.cpp): a view's
  // sketch opened for editing on the sheet (the Drawings card's
  // double-click, and Drawing Sketch's new one), its sheet shown first; the
  // sketch tools then edit it. Finish Sketch merges its steps since it was
  // opened into one ("Edit Sketch1"); Cancel Sketch merges and undoes them.
  // Logs "Drawing sketch opened: Sketch1 in view 1", "Drawing sketch
  // finished: Sketch1" and "Drawing sketch cancelled: Sketch1".
  void editDrawingSketch(const QString& drawing, int sheet, int view, int sketch);
  void finishDrawingSketch();
  // The sheet of the open drawing sketch left (mitcad#6318: another sheet
  // or the Model tab shown, its sheet deleted): finished first, as the 3D
  // view finishes an open sketch when it is left, its edits kept as one
  // undo step. `why` for the log: "Drawing sketch left for another sheet:
  // Sketch1". Nothing while no sketch is open.
  void leaveOpenSketch(const QString& why);
  // Starts one of the drawing's own tools (mitcad#6819: Base View, Text,
  // Center Mark, …; not the sketch's own, isSketchTool). While the Design
  // sketch editor has the sheet's clicks, the open sketch is finished
  // first, once the model is idle: the tool gets the clicks, and what it
  // makes is a step of its own that Cancel Sketch does not take back.
  // `tool` its name for leaveOpenSketch's log. At once with no sketch open.
  void afterOpenSketch(const QString& tool, std::function<void()> start);
  // Before the window runs model commands (mitcad#6820,
  // MainWindow::finishSheetSketchFor): an edit that is not the open
  // sketch's (a revision added, a view turned, Sheet…) finishes the sketch
  // first, so that it is a step of its own: Cancel Sketch does not take it
  // back, Finish Sketch does not merge it.
  void beforeCommands(const QJsonArray& commands);
  // The undo depth while a drawing sketch is open here, else -1; and what a
  // command that ran from that depth did to it (SketchSession::stepMade,
  // stepRedone), so that only the sketch's own steps are taken back.
  int sketchUndoDepth() const;
  void sketchStepDone(const QString& cmd, int before);
  void cancelDrawingSketch();
  // The Design sketch editor on the sheet (mitcad#5845, DrawingSketchEditor.hpp),
  // which the window opens for the open drawing sketch: the sheet it draws
  // on, the column beside the sheet that shows its Sketch Palette while it
  // is open, and whether it is open with what paints its overlay. While it
  // is open the drawing's own overlays of the sketch take no clicks and
  // draw only its curves and points: the editor draws its constraints and
  // dimensions and takes the sheet's clicks, unless one of the drawing's
  // sketch tools (Line Type, Hide, Hatch Fill, Delete Sketch Item) is on
  // (mitcad#6816), which endSketchTool ends as the editor's own tool or
  // command starts.
  void endSketchTool();
  DrawingSheetView* sheetWidget() const { return m_sheetView; }
  QWidget* sketchPaletteColumn() const { return m_sketchPaletteColumn; }
  void setSketchEditor(bool open, std::function<void(QPainter&)> paint = {});
  bool sketchEditorOpen() const { return m_sketchEditorOpen; }
  // The open drawing sketch's name, view and sketch (0: none open).
  int openSketchView() const;
  QString openSketchName() const;
  // Whether the sheet's paper is drawn dark (Preferences › Display,
  // mitcad#5227): the editor's colours follow it.
  bool sheetPaperDark() const { return draftBackgroundDark(true); }
  // A sketch's eye in the Drawings card: drawn on the sheet or not (one
  // undo step).
  void setSketchHidden(const QString& drawing, int view, int sketch, bool hidden);
  // Whether that sketch of the drawing's view is the one open for editing.
  bool isSketchOpen(const QString& drawing, int view, int sketch) const;
  // The Model tab is shown (mitcad#4737): the ribbon's sheet-only tools
  // are disabled meanwhile (mitcad#5346).
  bool modelTabShown() const { return isOpen() && m_modelShown; }
  // The id of the tool on ("drawing.base_view"), empty when none is
  // (mitcad#3253: a tutorial's guide step reads it).
  QString toolId() const { return m_tool != nullptr ? m_tool->id : QString(); }
  // A drawing made from the selection (mitcad#2399): the open drawing's
  // Base View shows `choice` (a Shows choice; a "selection:" one is listed
  // as `label` after the whole component) while it stays open. Another
  // drawing opened, or this one closed, Base View's Shows is what it was
  // before, unless it was changed meanwhile.
  void setSelectionSubject(const QString& choice, const QString& label);
  // The open drawing's component ("C0" for the root's).
  QString component() const;
  // Create Drawing of Flat Pattern (mitcad#2446): the Flat Pattern of the
  // sheet-metal body `body` placed at once on the sheet shown, fitted to the
  // sheet in its middle, with its bend notes, and selected (its panel
  // shown). False with the model's reason shown when it is refused.
  bool placeFlatPattern(const QString& body);
  // Insert Drawing View… (mitcad#3661): a view of a linked design's drawing
  // placed on the sheet shown (`choice`: add_linked_drawing_view's source,
  // source_drawing, source_view, scale and base), in its middle clear of
  // the views, and selected. False with the model's reason shown.
  bool placeLinkedView(const QJsonObject& choice);
  // The files of the designs that use this one whose views the sheet shown
  // shows (mitcad#5815, linked views marked `containing`): a save of one
  // of them draws the sheet again.
  QStringList containingSourceFiles() const;
  // Esc:a tool's picks go (the sheet's own), else the tool, else the
  // selection; the drawing stays open (mitcad#725).
  void escape();
  // Exports the drawing to a file (pdf, svg, dxf by its extension); false
  // with the model's reason shown. `units`: a DXF file's length unit when
  // not its sheet's (or the design's) (mitcad#1408).
  bool exportTo(const QString& path, const QString& units = QString());
  // Include View Warnings (mitcad#3649): the out-of-date views' markers
  // in the PDF, SVG and DXF files exported (`include_view_warnings`), for
  // review copies; off by default and when the application starts.
  void setIncludeViewWarnings(bool on);
  bool includeViewWarnings() const { return m_includeViewWarnings; }
  // Fillable Inspection Fields (mitcad#6963): an inspection table's blank
  // cells and its sign-off row as form fields of the exported PDF
  // (`fillable_fields`); on when the application starts.
  void setFillableFields(bool on);
  bool fillableFields() const { return m_fillableFields; }
  // Renumber Inspection Balloons (mitcad#6963): the open drawing's items
  // from 1 without gaps, one undo step; and whether it has any.
  void renumberInspection();
  bool hasInspectionItems() const { return !inspectionItems().isEmpty(); }
  // Snap to Grid, the open drawing's setting (mitcad#4137): views placed or
  // dragged snap their place to the sheet's grid, annotations to their
  // view's grid; set on the drawing (`edit_drawing`, one undo step).
  bool snapGrid() const { return m_snapGrid; }
  void setSnapGrid(bool on);
  // File › Print (mitcad#1089): the drawing's sheets (a cut sheet's one) as
  // SVG files in `folder`, as its export writes them, without a status
  // message; empty with the model's reason in `error` when they could not be
  // written. The drawing's name.
  QStringList writeSheetsSvg(const QString& folder, QString& error);
  // Print and Plot of a drawing's sheets (mitcad#4756,
  // DrawingWorkspacePlot.cpp): each sheet written as its SVG file, as
  // Export Drawing writes it with the sheet's plot settings (mitcad#4749),
  // with what the printer needs of those settings.
  struct PrintSheet {
    int sheet = 0;      // from 0
    QString file;       // its SVG file
    bool fit = false;   // fitted to its paper: printed within the printable area
    QString styleTable; // the plot style table plotted with; empty for none
  };
  // The sheets `sheets` (from 0; every sheet when empty) written in
  // `folder`; empty with the model's reason in `error` when they could not
  // be written. The export's plot warnings (`plot_warnings`: a plot style
  // table not there) are added to `warnings`.
  QVector<PrintSheet> writePrintSheets(const QString& folder, const QList<int>& sheets, QString& error,
                                       QStringList* warnings = nullptr);
  QString name() const { return m_name; }
  // The file name (without extension) its Export… and Print suggest
  // (mitcad#5484, designDrawingFileBase): the design's file name, with
  // " - <drawing>" when the design has more than one drawing and cut sheet
  // in all (mitcad#5790), the design's name once for a drawing named as the
  // design; the drawing's name while the design has no file.
  QString fileBaseName() const;
  // Add Revision (the command drawing.add_revision, on the ribbon's
  // DRAWING tab with setRibbonTools, else the bar's button; mitcad#707
  // phase 4): asks for its description, date and author.
  void addRevision();
  // Sheet… (the command drawing.edit_sheet, on the ribbon's DRAWING tab
  // with setRibbonTools, else the bar's button; a cut sheet's Material…
  // stays the bar's): the sheet's size, projection, units, template and
  // title block.
  void editSheetSettings() { editSheet(); }
  // A cut sheet's Add Parts… (mitcad#853): the bodies of its component to
  // add as parts (those selected in the model chosen first) and how many
  // of each.
  void addParts();
  // The tooltip of Add Components…, one text for its button and its command.
  static QString addPartsTip();
  bool isCutSheet() const { return m_cutSheet; }
  // The open cut sheet is a saw plan (app/command-notes/saw-plan.md): its
  // pages on the sheets' tabs, one per sheet layout, nothing on them
  // edited by hand (SawPlanPanel.cpp). Edit Saw Plan…, Compute Again and
  // Find Savings…, of the Cut Sheet tab, the panel and the right-click.
  bool isSawPlan() const { return m_sawPlan; }
  void editSawPlan();
  void computeSawPlan();
  void findSawSavings();
  // Edit Title Block (mitcad#1625): the title block editor on a sheet (it
  // is shown first); false when the sheet has no block to edit. A sheet
  // still drawn in a job has its block with the drawing: the editor comes on
  // then (mitcad#6418).
  bool editTitleBlock(int sheet);
  bool editingTitleBlock() const { return m_blockEditor.has_value(); }
  // Export… of the bar and the ribbon's (mitcad#1008): the drawing as
  // "pdf", "svg", "dxf" or "dwg" (a cut sheet's: "dxf" or "svg"), its file
  // asked for.
  void exportDrawing(const QString& format);
  // Export as DXF with Model and Layouts (mitcad#4748), or as DWG
  // (mitcad#8119): the drawing's 2D drafting, its model space and each sheet
  // as a layout with its model space viewports, its file asked for.
  enum class DraftingFile { Dxf, Dwg };
  void exportDrafting(DraftingFile kind = DraftingFile::Dxf);
  // A cut sheet's export puts the parts' names on the layer LABEL; logs
  // "Cut sheet labels: on".
  void setCutLabels(bool on);
  bool cutLabels() const { return m_cutLabels; }
  // A cut sheet's nesting and plasma program (mitcad#2553,
  // CutSheetCutting.cpp): Nest Components… (the clearances asked for,
  // nest_cut_sheet), Show Cutting Paths (the drawing query's cutting_paths
  // drawn over the sheet, the layout's problems in the status bar and the
  // panel) and Cutting Program… (the torch's settings tried with the
  // cut_sheet_cutting query, kept with edit_cut_sheet, the program written
  // with post_cut_sheet).
  void nestParts();
  void setCuttingPaths(bool on);
  bool cuttingPaths() const { return m_cuttingPaths; }
  void postCuttingProgram();

  // The window's ribbon has the tools (mitcad#1008): its DRAWING tab (CUT
  // SHEET for a cut sheet) holds Close Drawing, Sheet… and Add Revision…
  // (its Sheet group, mitcad#1990), the tools' groups and Export, so the
  // bar is one row (the drawing's name, the sheets, +, the window's
  // commands; a cut sheet's Material… too). "Drawing Sheet at" and
  // "Drawing Add Revision at" are the ribbon's buttons then. `buttonOf` finds a control there, by a
  // command's id or a group's "DRAWING/EXPORT", for the logged places
  // ("Drawing tool Base View at x,y" is the ribbon's button); null when it
  // is not in sight. Unset (the AppKit frontend, which has no DRAWING tab
  // yet): the bar's own two rows.
  void setRibbonTools(std::function<QWidget*(const QString&)> buttonOf);
  // A command of the window on the bar's first row, after Add Revision…
  // (mitcad#1582: Edit Parameters, the design's parameter table one click
  // away while a drawing is open): its icon, name, tooltip and enabled
  // state are the action's, a click triggers it. Logged as "Drawing <name>
  // at x,y" (the name without its "…").
  void addBarAction(QAction* action);
  // The places logged again (the ribbon's moved), when they changed.
  void logPlaces();
  // The ribbon's DRAFTING tab (mitcad#5348, DrawingWorkspaceRibbon.cpp):
  // alone while the model space is shown (modelSpaceChanged), beside
  // DRAWING on a sheet (mitcad#6208). A button starts its drafting command
  // on the command line as the command typed does (`command` its id,
  // "line"): a command running and a tool of the sheet end first, the keys
  // go to the command line. Logs "Drafting command from the toolbar: line".
  bool modelSpaceShown() const { return isOpen() && m_modelShown; }
  // `option` (mitcad#5926): an option of the command's first step given
  // after it, as typed ("horizontal" after "geometric_constraint").
  void startDraftCommand(const QString& command, const QString& option = QString());
  // The open drawing's layers (the drafting_layers query's), and one made
  // current (drafting_current_layer, one undo step), for the Layers group's
  // Current Layer menu.
  QJsonArray draftLayers() const;
  void makeDraftLayerCurrent(const QString& layer);
  // Insert Block's chooser (mitcad#5810, DrawingWorkspaceInsertBlock.cpp):
  // the drawing's blocks to choose from with a filter, From File… a .dxf,
  // .dwg or .mitcad file's; the block chosen starts the command line's
  // Insert with it given, at its insertion point. Esc changes nothing.
  // Logs "Insert Block dialog opened: 2 block(s)", "Insert Block rows: …",
  // "Insert Block file listed: …", "Insert Block chosen: Door from …",
  // "Insert Block cancelled".
  void startInsertBlock();
  // A view (`view`) or an annotation (`annotation`) of a sheet of the open
  // drawing chosen in the Drawings card (mitcad#2620): the tool ends (an
  // edited title block is kept, as with Done), its sheet is shown, then it
  // is selected alone with its panel, a hidden one too (selected without
  // being drawn, its panel's Show on Sheet). Logs "Drawing item chosen:
  // sheet 1, view 2, annotation 0".
  void selectItem(int sheet, int view, int annotation);
  // Several of the sheet shown chosen in the Drawings card with Ctrl or
  // Shift (mitcad#7451): the tool ends as above, then these views and
  // annotations are selected and nothing else, their panel the one of
  // several selected on the sheet; none: nothing is selected. Logs "Drawing
  // items chosen: sheet 1, 1 views, 2 annotations", unless they are what is
  // selected already.
  void selectItems(int sheet, const QList<int>& views, const QList<int>& annotations);
  // Views, annotations and views' sketches (mitcad#8160: each its view and
  // its id) of a drawing (`name`: its name), open or not, deleted as the
  // sheet's Delete does (mitcad#7451): one undo step, a view with the views
  // made from it. An open drawing sketch is finished and an
  // edited title block kept first.
  void deleteItems(const QString& drawing, const QString& name, const QList<int>& views,
                   const QList<int>& annotations, const QList<std::pair<int, int>>& sketches);
  // A view or an annotation on a view of a drawing hidden on its sheet, or
  // shown again (mitcad#2620): edit_drawing_view or edit_drawing_annotation
  // with `hidden`, one undo step; false with the model's reason shown.
  bool setItemHidden(const QString& drawing, int view, int annotation, bool hidden);
  // A view of a drawing converted (mitcad#6966,
  // DrawingWorkspaceConvertView.cpp): `to` "base" at once; "projected" once
  // its parent is clicked on `sheet` of the open drawing. One undo step.
  void convertView(const QString& drawing, int sheet, int view, const QString& to);
  // Views of a drawing, open or not, moved to its sheet `sheet` (from 0,
  // mitcad#6961): move_drawing_views, one undo step, an open drawing sketch
  // finished first. The sheet shown stays. The status says where they went
  // and how many leaders and offsets to views left behind were removed.
  // Logged "Drawing views 1, 3 moved to sheet 2, 1 links removed".
  void moveViewsToSheet(const QString& drawing, const QList<int>& views, int sheet);
  // A 3D mouse on the open drawing (mitcad#3132): the sheet shown pans
  // and zooms by its rates in its Navigation mode's direction (zero rates
  // stop it), the wheel waits while the cap is deflected, and a button's
  // Fit fits the sheet (DrawingSheetView::setSpaceMouseRates,
  // spaceMouseInput, fit).
  void setSpaceMouseRates(const SpaceMouseRates& rates, SpaceMouseMode mode);
  void spaceMouseInput(bool deflected);
  // Navigation's Reverse the zoom direction for the sheet's wheel, read at
  // each wheel event (mitcad#5407, DrawingSheetView::setReverseZoomReader).
  void setReverseZoomReader(std::function<bool()> reader);
  // Fit the whole sheet in the space available beside the drawing's cards.
  void fitSheet();
  // A sheet's row of the Drawings card (mitcad#3129): the sheet tab's menu
  // (Rename…, Delete Sheet, disabled for a drawing's only sheet, Edit Title
  // Block, Save as Template…) and Add Sheet, which adds a sheet after it,
  // for the sheet `index` (0-based) of `drawing`, the drawing open or
  // another one. Each acts on that sheet alone: deleted, the drawing open
  // keeps its sheet shown (the next one shown when it is the one deleted,
  // the one before when it was the last); another drawing's sheet leaves
  // the drawing open and its sheet shown as they are, except Edit Title
  // Block, which opens that drawing first (`openDrawing`). Logs "Drawing
  // sheet row menu: D1 sheet 3: Rename… | Delete Sheet | Edit Title Block |
  // Save as Template… | Add Sheet" ("(disabled)" after an entry that is).
  void sheetRowMenu(const QString& drawing, int index, const QPoint& at, const std::function<void()>& openDrawing);

signals:
  // The selection on the sheet changed (mitcad#2620, mitcad#7451: the
  // Drawings card's rows follow it): every view and annotation selected.
  void selectionShown(const QList<int>& views, const QList<int>& annotations);
  void closed();
  // Another sheet shown (its tab, the Drawings card; mitcad#1990).
  void sheetShown(int index);
  // The Model tab shown (true) or a sheet again (mitcad#5348: the ribbon's
  // DRAFTING tab or DRAWING tab).
  void modelSpaceChanged(bool shown);
  // The tool on (its id, "drawing.base_view"), or none (empty): the
  // ribbon's buttons show it checked.
  void toolChanged(const QString& id);
  // Edit in Source Drawing of a linked drawing view (mitcad#3661): its
  // design (`source`, its link's path), its drawing (`D2`), the sheet
  // and the view there, to be opened with the view selected.
  void linkedSourceOpened(const QString& source, const QString& drawing, int sheet, int view);
  // The open drawing's Snap to Grid, on or off (mitcad#4137): the ribbon's
  // entry shows it checked.
  void snapGridChanged(bool on);
  // Fillable Inspection Fields taken on or off (mitcad#6963).
  void fillableFieldsChanged(bool on);
  // The Model tab shown or left (mitcad#5346): the ribbon's tools are
  // enabled as modelTabShown says.
  void modelTabChanged(bool shown);
  // Plot typed on the command line finished (mitcad#4756): its sheets
  // (from 0, never empty) for the system's printer.
  void plotRequested(const QList<int>& sheets);
  // U, Undo or Redo typed on the command line (mitcad#5228): the window's
  // Undo `steps` times, or its Redo.
  void draftUndoAsked(int steps);
  void draftRedoAsked();

  // Recover typed on the command line finished (mitcad#5229): the damaged
  // drawing file (an absolute path) to open as a new design with Recover.
  void recoverRequested(const QString& path);

  // Open Reference typed on the command line finished (mitcad#5215): the
  // referenced drawing file (absolute) for a tab of its own.
  void openReferenceRequested(const QString& file);

  // A drawing sketch opened on the sheet, and the open one finished or
  // cancelled (mitcad#5845): the window opens the Design sketch editor on
  // the sheet for it (DrawingSketchEditor.hpp), and closes it. `drawing` is
  // the drawing's uid (D1).
  void drawingSketchOpened(const QString& drawing, int view, int sketch);
  void drawingSketchClosed();

public:
  // The drawing files open in the app's tabs with changes not saved
  // (mitcad#5215), which the command line's Edit Reference refuses.
  void setUnsavedDrawingFiles(std::function<QStringList()> unsaved) { m_unsavedDrawingFiles = std::move(unsaved); }

protected:
  bool event(QEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;
  void showEvent(QShowEvent* event) override;
  // What the drawing's controls leave ends at the drawing (mitcad#3644):
  // Qt hands an ignored mouse, menu or wheel event on to the parent, the 3D
  // view under the drawing, which opened the modeling menu on a right
  // click's release on a sheet tab (before the tab's own menu on Windows).
  void mousePressEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  void mouseDoubleClickEvent(QMouseEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void contextMenuEvent(QContextMenuEvent* event) override;
  void wheelEvent(QWheelEvent* event) override;

private:
  // `call` after the current event, once no job holds the model
  // (mitcad#6114): every queued call of the workspace that may read or
  // change the design goes through here, as a zero timer fires in the wait
  // of a job too. Write Block's selection asked again while its next step
  // computed read the document beside the worker.
  void afterEvent(std::function<void()> call);
  // The model for a read from here: refused (ModelBusy) while a job holds
  // it, as the read would be.
  const CommandContext& readModel() const;
  // A mouse event the drawing's controls left, taken (mitcad#3644); a
  // right button's logged with where it began ("the sheet tabs", "the
  // drawing bar", "the drawing").
  void keepMouse(QMouseEvent* event, const char* what);
  QString inputPlace(const QPoint& at) const;
  // The Drawings card's rows (mitcad#2620): a view or an annotation the
  // sheet lists selected alone (false when it lists neither); the panel
  // filled and the card told after the sheet's selection changed; a hidden
  // item's panel row saying so, with Show on Sheet (its view's when
  // `view`).
  bool selectNow(int view, int annotation);
  void selectionFollowed();
  void tellSelection();
  void addHiddenRow(const QString& text, int view, int annotation);
  void place();
  // A sheet whose views the kernel has to project (mitcad#1997): the
  // `drawing` query `query` as a job of its own (DocumentHost::queryInJob),
  // started once the window's own work is done, after the job computing the
  // model when one runs; the sheet as it was drawn stays meanwhile, "Drawing
  // the views…" over it after 400 ms, as the progress dialog comes for a
  // command. A job that gave way to the window's work starts again when the
  // model is free; a newer refresh drops it. Logs "Drawing sheet drawn in
  // a job: D1 sheet 1" and "Drawing sheet drawn in <n> ms in a job".
  void drawInJob(const QJsonObject& query);
  void startDrawJob(int generation);
  void drawJobDone(int generation, const QJsonObject& answer, bool cancelled, const QString& error);
  // What a tool's hover and clicks pick on the sheet's views worked out
  // ahead (mitcad#4888): `drawing_pick` with `prepare` as a job of its own
  // (DocumentHost::queryInJob) when an annotation tool or a tool that
  // snaps to the views' points starts (mitcad#5041), after the job
  // computing the model when one runs. Meanwhile the hover waits for the
  // model as it does for any job; an annotation tool's click waits for it
  // too, the window free and the wait said (waitForPrepared, mitcad#5041);
  // a snap makes the job give way and works out the rest itself, going on
  // from what the job worked out. A newer tool drops it. Logs "Drawing
  // picks prepared: <n> views in <ms> ms".
  void preparePicks(int generation);
  // An annotation tool's click while its picks are prepared (mitcad#5041):
  // kept, said as progress, and taken as a click once the job has ended,
  // unless the tool changed meanwhile. Only the first such click is kept.
  // Logs "Drawing click waits for the picks to be prepared".
  bool waitForPrepared(int view, QPointF at);
  // The drawing's sheet the query could not draw (an undo took it): the
  // first sheet shown, or the drawing closed when it is gone.
  void sheetGone(const QString& why);
  // A view's Scale chosen (mitcad#1997): its lines and those of the views
  // that follow its scale shown scaled to `value` while the model works the
  // new scale out (DrawingSheetView::showUpdating); marked only when the
  // model chooses it (Fit the Sheet). False when the view is not on the
  // sheet.
  bool showScaling(int view, const QString& value);
  // The views' tools with their names, or their icons only when the bar
  // is narrower than its row with names (`width`, pixels).
  void fitTools(int width);
  void showSheet(const QJsonObject& answer);
  // Every corner the sheet's views show as a dot while Preferences ›
  // Display › Always show corners in drawings is on (mitcad#1338: the
  // model's `drawing_corners`); none while it is off, on a cut sheet.
  void showCornerDots();
  void setTool(const DrawingToolDef* tool);
  void fillPanel();
  // The sheet panel's Drawing settings after Decimals, Text Height and
  // Standard (mitcad#3466): Center Line Pattern, Center Line Reach,
  // Section Letter Gap, New Sections Only Along the Line and Show
  // Dimension Drag Box; the grid, Line Widths and New Dimension Color
  // (mitcad#6704) after them.
  void fillDrawingSettings();
  // The unit Drawing settings' paper lengths are shown and typed in
  // (mitcad#4580): the drawing's Paper Units, else the shown sheet's Units,
  // else the design's length unit.
  QString shownPaperUnit() const;
  // Whether the shown sheet's Units (the design's when it has none) are
  // inches or feet (mitcad#5022): its scale choices then add the
  // architectural scales.
  bool imperialSheet() const;
  // The view whose scale is a sheet's (mitcad#6965: the first base view,
  // whose scale the title block gives), as the drawing query lists it; with
  // `other`, the first view of a sheet without a base view. Without either,
  // the `scale` and `scale_text` chosen for the sheet itself (mitcad#8198).
  // Empty when there is none: nothing can follow it.
  QJsonObject sheetScaleView(int sheet, bool other = false) const;
  // Base View's and Flat Pattern View's Scale as their panel is built
  // (mitcad#6965): the sheet's when the tool starts on a sheet with a base
  // view or a scale chosen for it, and once its first one is placed; the sheet's no more where the
  // sheet has none.
  void settleScaleOption(const QString& tool);
  void fillToolPanel(const DrawingToolDef& tool);
  // A tool without picks (Model Items, mitcad#1406) run from its panel's
  // Apply: on the selected views, none: all the sheet's; then the
  // selection again.
  void applyTool();
  void fillViewPanel(int view);
  // A linked drawing view's panel (mitcad#3661): where it is defined, its
  // scale here and Edit in Source Drawing.
  void fillLinkedViewPanel(int view, const QJsonObject& json);
  // Edit in Source Drawing (linkedSourceOpened).
  void openLinkedSource(int view);
  // An annotation's properties (mitcad#707 phase 2): its value, type,
  // format, tolerance (#702's dialog), text, letter, frame or finish.
  void fillAnnotationPanel(int annotation);
  // A center mark's or a centerline's ends and pattern (mitcad#3466): a
  // cross's Left, Right, Top and Bottom Offset, a line's or an arc's Start
  // and End Offset, Link Ends, Pattern and Use Drawing Settings.
  void fillCenterLinePanel(int annotation, const QJsonObject& json, bool cross);
  // A hole table's or a parts list's settings (mitcad#707 phase 3): its
  // columns, sort, origin and tags or rows, title.
  void fillTablePanel(int annotation, const QJsonObject& json);
  // A table's Column Order with Move Up and Move Down, the selected
  // column's Column Header, Column Width (mm) and Alignment, and the
  // table's Row Height (mm) (mitcad#4704); `shown`: its columns in order.
  void fillTableColumnsPanel(int annotation, const QJsonObject& json, const QStringList& shown);
  // A custom table's panel (mitcad#5430, app/drawings/DrawingTablePanel.cpp):
  // the selected cell's Text, Style and Alignment, its column's Alignment
  // and Width (mm), its row's Height (mm), Insert Row Above and Below,
  // Insert Column Left and Right, Delete Row and Delete Column; each one
  // step.
  void fillCustomTablePanel(int annotation, const QJsonObject& json);
  // A custom table's cell clicked on the sheet: its panel shows that cell.
  void customTableCellChosen(int annotation, int row, int column);
  // A cell's text typed in place on the sheet: one step.
  void customTableCellTyped(int annotation, int row, int column, const QString& text);
  // A custom table's row's lower border dragged: its height, one step.
  void customTableRowResized(int annotation, int row, double height);
  // Inspection balloons, fiducials and inspection tables (mitcad#6963,
  // app/drawings/DrawingInspection.cpp). The drawing's items by their
  // numbers, and as Fiducial's Item choices.
  QJsonArray inspectionItems() const;
  QList<QPair<QString, QString>> inspectionItemChoices() const;
  // Inspection Balloon started numbers what is selected; Fiducial takes the
  // balloon selected.
  void inspectionToolStarted(const QString& id);
  // Fiducial's item (0: clicked on the sheet next), and the one chosen; 0
  // also while another tool is on.
  void chooseFiducialItem(int item);
  int fiducialItem() const;
  // A click of the three tools; false for another tool.
  bool pickedInspection(ToolPicks picks);
  // A cell typed for an item, in its table or its balloon's panel.
  void inspectionCellTyped(int balloon, const QString& column, const QString& text);
  // The rows of their own in an inspection balloon's and an inspection
  // table's panel.
  void fillInspectionBalloonPanel(int annotation, const QJsonObject& json);
  void fillInspectionTableRows(int annotation, const QJsonObject& json);
  void addRenumberRow();
  // Pages of the Notebook on the sheet (mitcad#8137,
  // app/drawings/DrawingNotebookPage.cpp). The Notebook's pages by their ids,
  // and the whole page and its sections by their headings, as choices.
  QList<QPair<QString, QString>> notebookPageChoices() const;
  QList<QPair<QString, QString>> notebookSectionChoices(const QJsonArray& headings) const;
  // The choices of Notebook Page's option "page" or "section", the first one
  // chosen where the one chosen is not there; and one chosen in the panel.
  QList<QPair<QString, QString>> notebookToolChoices(const QString& option);
  void notebookToolChosen(const QString& option, const QString& value, int row);
  // The rows of its own in the panel of a page on the sheet.
  void fillNotebookPagePanel(int annotation, const QJsonObject& json);
  // The page it shows opened in the Notebook.
  void openShownPage(int annotation);
  // Its frame dragged by an edge or its corner: its size (sheet mm), one step.
  void pageFrameDragged(int annotation, QSizeF size);
  // The Parameter Table (mitcad#8220, app/drawings/DrawingParameterTable.cpp).
  // The design's parameters with a check each, a list named `name` of the
  // table `annotation` (0: the tool's), those of `checked` checked; a check
  // set or cleared gives every name checked.
  void addParameterChecks(int annotation, const QString& name, const QStringList& checked,
                          const std::function<void(const QStringList&)>& changed);
  // What the tool's panel has under Rows, and the rows of its own in the
  // panel of a table on the sheet.
  void addParameterToolRows();
  // The tool's options without the checked parameters that the design no
  // longer has, renamed or deleted since: the model refuses a new table with
  // one.
  QHash<QString, QString> withoutGoneParameters(QHash<QString, QString> options);
  void fillParameterTableRows(int annotation, const QJsonObject& json);
  // Bold, Italic and Underline check boxes one under the other (mitcad#5430,
  // as a table's Header Style of mitcad#5247), named
  // `name` + Bold, Italic and Underline, set from `style`; a toggle gives
  // the three as textStyleValue does.
  static QWidget* textStyleChecks(const QJsonObject& style, const QString& name,
                                  const std::function<void(const QJsonValue&)>& changed);
  // A table's Header Row (Top, Bottom) and Header Style (Bold, Italic,
  // Underline) (mitcad#5247); `table`: its settings.
  void fillTableHeaderPanel(int annotation, const QJsonObject& table);
  // A table's Split After Rows and, while it is set, Repeat Header, Split
  // Direction (Left, Right) and Split Gap (mm) (mitcad#5522); `table`: its
  // settings.
  void fillTableSplitPanel(int annotation, const QJsonObject& table);
  void picked(ToolPicks picks);
  // An annotation tool's click: the model says what it picks; enough
  // picks lead to its placing click, or make it. The Dimension tool's
  // same pick again is no pick (mitcad#1272: it made 0 mm). Its Auto
  // (kAutoPicks) places one circle, arc or straight edge at once and a
  // corner after a second pick.
  void pickRequested(int view, QPointF at);
  // What a click picks: the `drawing_pick` query's answer on a view, for
  // the active tool (addWanted); none, with why in the status bar, when
  // the query failed.
  std::optional<QJsonObject> askPick(int view, QPointF at);
  // A pick the model found for a click (`answer`, on `view`, the click at
  // `at`) taken by the tool, as pickRequested does once it has asked: a
  // free click of a series, nothing there, the Dimension tool's same pick
  // again, or the pick added and what comes next.
  void takePick(const QJsonObject& answer, int view, QPointF at);
  // The pick list of an annotation tool (mitcad#3190, GitHub
  // mitcad/Mitcad#1099, DrawingPickList.cpp, app/COMMANDS.md "The
  // Dimension tool's pick list"): a press held still on a view
  // (DrawingSheetView::setPickHold) asks the model for every reference
  // within the click's reach there that the tool takes (`drawing_pick`
  // with `choices`, asked as the click is: its type, its first pick),
  // less the Dimension tool's picks so far; with two or more, they are
  // listed beside the pointer in words ("Edge of Body2",
  // pickAnswerWords), the click's own first. The pointer over a row shows
  // that reference as the hover shows a click's (its body's lines and its
  // marks); a click on a row takes it as the click would have (takePick;
  // while one pick of the Auto is placed, as its second pick). Esc, a
  // press elsewhere, another tool, the picks dropped or another sheet
  // close it, and nothing is picked. Logged "Drawing pick list at x,y: n
  // items: <words>; ...", one "Drawing pick list row <n> <words> at x,y"
  // a row (window pixels), "Drawing pick list hover <n> <words>: <pick>",
  // "Drawing pick list chose <n> <words>: <pick>" and "Drawing pick list
  // closed: <why>".
  bool openPickList(int view, const QPointF& at, const QPoint& pointer);
  void closePickList(const QString& why);
  void hoverPickListRow(int row);
  void choosePickListRow(int row);
  bool pickListOpen() const;
  // The Dimension tool's right-click menu over a circle, an arc or a round
  // face (mitcad#4285, GitHub mitcad/Mitcad#1402, DrawingTangentMenu.cpp):
  // while it takes a pick (Auto, Linear, Aligned), a right click over one
  // (DrawingSheetView::setToolMenu) opens Center, Tangent Near and Tangent
  // Far, as a sketch's Dimension does, and Cancel (the Esc). A choice takes
  // the round's centre or its tangent point (`drawing_pick`'s `tangent`)
  // as the click's pick: against a straight edge along its normal, against
  // a corner along the line from it, beside another round or as the first
  // pick its side alone (mitcad#7829, pickSide).
  // False elsewhere: the right click stays the tool's Esc. Logged "Drawing
  // tool menu over <words>", "Drawing tool menu: Center | Tangent Near | …"
  // ("(disabled)" after an entry that cannot be chosen) and "Drawing tool
  // menu chose <center|near|far>: <words>".
  // Since mitcad#6962 also while Re-attach of a dimension asks one of the
  // two picks it measures between (reattachAsksMeasured): the choice is
  // taken as Re-attach's click (takeReattachPick), logged "Drawing
  // Re-attach tool menu …".
  bool openTangentMenu(int view, const QPointF& at, const QPoint& global);
  void chooseTangent(const QString& side, int view, QPointF at);
  // What the two right-click menus of the Dimension tool and of Re-attach
  // share (mitcad#6962): the start of their log lines; whether the tool or
  // Re-attach still waits as it did when this was asked (its pick, the
  // placing); and the menu itself, `choices`, a separator and Cancel
  // (escape), each run after the menu has closed.
  struct ToolMenuEntry {
    QString text;
    bool enabled = true;
    std::function<void()> choose;
  };
  QString toolMenuLog() const;
  std::function<bool()> toolMenuStands() const;
  void showToolMenu(const QList<ToolMenuEntry>& choices, const QPoint& global);
  // The Dimension tool's Type Tangent Near and Tangent Far (mitcad#5674,
  // GitHub mitcad/Mitcad#1771, DrawingTangentMenu.cpp): the second click
  // takes the round there as its near or far tangent point against the
  // first pick (`drawing_pick`'s `tangent`, as the menu's choice); on no
  // round, the plain pick, and the round picked first takes its tangent
  // point against it (`tangent` with `pick`). Neither a round: refused
  // with a hint. True when it took the click (picked or refused).
  bool tangentTypePick(int view, QPointF at);
  // The answer for a round picked first (`pick`, on `view`) as its `side`
  // tangent point against `other` (a `drawing_pick` answer: a straight
  // edge along its normal, else its point); none for a pick that is no
  // whole round. Throws the model's refusal.
  QJsonObject tangentOfPicked(int view, const QJsonValue& pick, const QString& side, const QJsonObject& other);
  // The first pick replaced by `answer` (its tangent point), its marks too.
  void replaceFirstPick(const QJsonObject& answer);
  // The side the first pick keeps (mitcad#7829) against the second one (a
  // `drawing_pick` answer): its tangent point against a straight edge or a
  // corner, the side as it is beside another round. False when the model
  // refuses it, with why in the status bar.
  bool settleFirstSide(const QJsonObject& second);
  // Whether the two measured picks are rounds of which one or both keep a
  // side (mitcad#7829): their contact points follow the direction.
  bool sidedPair() const;
  // The contact points of such a pair (`ends`, sheet mm) marked with its
  // picks while it is placed, logged "Drawing contact points at x,y and x,y".
  void markContacts(const QJsonArray& ends);
  // The right click while both measured picks of Auto, Linear or Aligned
  // are placed (mitcad#5674): Parallel to Edge, Perpendicular to Edge, a
  // separator and Cancel (the tool's Esc). A choice (chooseDirection)
  // sets that direction for this dimension (m_placingAlong, toolOptions):
  // the placing ends, the two picks stay, and the next click takes the
  // edge that sets the direction as the Type's third pick does; then the
  // placing goes on. False elsewhere. Logged "Drawing tool menu: Parallel
  // to Edge | Perpendicular to Edge | Cancel", "Drawing tool menu chose
  // <along>".
  // Re-attach (mitcad#6962), which places nothing: while it asks one of the
  // two picks, on their view; the choice is chooseReattachDirection.
  // For two rounds' sides (mitcad#7829, sidedPair) Horizontal and Vertical
  // come first, also with the Type Tangent Near or Tangent Far: the placing
  // goes on along that axis (m_placingAxis), previewed at `at`.
  bool openDirectionMenu(int view, const QPointF& at, const QPoint& global);
  void chooseDirection(const QString& along, QPointF at);
  // The tool's options as its picks take them: the active tool's own, with
  // the Dimension tool's Type set to the direction the right-click menu
  // chose for the dimension under way (m_placingAlong).
  QHash<QString, QString> toolOptions() const;
  // A `drawing_pick` answer's pick in words ("Corner of Body1"), as the
  // hover names it (mitcad#1691).
  QString pickAnswerWords(const QJsonObject& answer) const;
  // The drawing and sheet shown, as "<drawing>/<sheet>".
  QString sheetKey() const;
  // A `drawing_pick` query's `type` (or `want`) for the active tool: its
  // annotation type's; anything for a dimension whose picks choose its
  // type; a point to snap to for a line or an arc (mitcad#1272), and for a
  // selected section's corner or leg dragged with no tool (mitcad#4103).
  void addWanted(QJsonObject& query, const QHash<QString, QString>& options) const;
  // A pick the model found (its `drawing_pick` answer) added to the
  // tool's picks on `view`, marked and logged ("Drawing picked line (2):
  // …").
  void addPick(const QJsonObject& answer, int view, QPointF at);
  // The picks are there: the sheet waits for the click that places what
  // they make, its preview following the pointer.
  void placePicks();
  // Whether the tool's picks choose what they make (the Dimension tool's
  // Auto, mitcad#1272).
  bool picksAuto() const;
  // Whether the placing click may still pick (mitcad#1272): one pick of
  // the Dimension tool's Auto.
  bool picksWhilePlacing() const;
  // A placing click on another edge, circle or corner while one pick of
  // the Dimension tool's Auto is placed (without Shift or Alt): picked as its
  // second, the placing click awaited again; false when it places.
  bool secondPick(QPointF at);
  // Where a line's or an arc's click on a view snaps (mitcad#1272), and a
  // section's line's or a break's side's (mitcad#1362): the nearest end,
  // straight edge's middle or centre the model finds there, else the
  // nearest point of a centre line near it (a round face's axis seen from
  // the side, a centre mark's line; `"want": "snap"`), logged "Drawing
  // point snapped to …"; none.
  std::optional<QPointF> snapPoint(int view, const QPointF& at);
  // What is drawn on the sheet (mitcad#5553, DrawingSheetDrawn.cpp):
  // whether the tool's clicks may pick the lines, arcs and circles drawn
  // there (the Dimension tool, Centerline, Center Mark); whether its
  // clicks, or a drawn line's end dragged, snap to their points; the
  // `drawing_pick` answer on them at a sheet point (`"view": 0`: what the
  // tool picks there, or with `snap` the point a click snaps to), none
  // where nothing drawn is in reach; and a click of such a tool taken as a
  // pick there (true: taken or refused with a hint; false: a view's pick,
  // as before). Every pick of one annotation is on the sheet once its
  // first is (m_pickSheet).
  bool picksDrawn() const;
  bool snapsToDrawn() const;
  std::optional<QJsonObject> askDrawn(QPointF at, bool snap);
  bool pickDrawn(QPointF at);
  // Whether the click awaited is a place that snaps to what is drawn on
  // the sheet (mitcad#5682: Text's, Custom Table's, a table's once its
  // view is picked); a place click's point snapped to it (Shift or Alt:
  // none), logged "Drawing place snapped to …"; and whether a pick on what
  // is drawn after picks of a view is refused, with its hint.
  bool placesOnDrawn() const;
  std::optional<QPointF> drawnPlace(QPointF at);
  bool refusedMixedPick(QPointF at, const std::optional<QJsonObject>& viewAnswer);
  // A selected drawn line's or arc's end handle dragged to `to` (sheet mm;
  // mitcad#5003): edit_drawing_annotation with its points where they are
  // drawn, that one moved, and, drawn in a view, `refs`: the dragged
  // point's snap's pick (or null), the others' references kept. One undo
  // step. A circle's grip (mitcad#5357): its centre moves it, its point on
  // it going along; a quadrant makes it the circle about its centre
  // through that point.
  void sketchEndDragged(int id, int point, QPointF to);
  // A drawn rectangle's corner dragged (mitcad#5357): edit_drawing_annotation
  // with its first and third corner (`rectangle`), the opposite corner kept
  // and its sides along the sheet; drawn in a view, `refs` one per corner:
  // the dragged one's snap's pick (or null), a corner left where it was
  // its reference kept. One undo step.
  void rectangleCornerDragged(int rectangle, int corner, QPointF to);
  // While Line's second end is placed near no point it snaps to
  // (mitcad#5003): the straight edge under the pointer, whose direction its
  // angle snap takes (DrawingSheetView::setEdgeDirection).
  void hoverEdgeDirection(int view, QPointF at);
  // The straight edge of a view at a sheet point, as the view draws it on
  // the sheet (Auxiliary View's first click, mitcad#5184); none where no
  // straight edge is, or one seen as a point.
  std::optional<QLineF> straightEdgeAt(int view, const QPointF& at);
  // Snap to Grid (mitcad#4635): the model's `drawing_snap` for a sheet
  // point, the grid point it lands on (the grid of `view` when not 0, else
  // the sheet's; `along` "x" or "y": that coordinate only; `slide`: the
  // point stays on the line along that direction, mitcad#6124); none while
  // Snap to Grid is off, the model computing or the question failing.
  std::optional<QPointF> gridPoint(int view, QPointF at, const QString& along,
                                   const std::optional<QPointF>& slide = std::nullopt);
  // Where a tool's click lands on the grid (DrawingSheetView::setGridSnap):
  // Line's and Arc's clicks on their view's grid (In the View Clicked) or
  // the sheet's (On the Sheet), a break's side along its Direction and a
  // detail's middle and edge on the sheet's; none for the other tools
  // (Section View's line: sectionGrid).
  std::optional<QPointF> gridClick(int view, const QPointF& at);
  // The sheet axis ("x" or "y") a break cuts along: its Direction's.
  QString breakAxis() const;
  // A tool's next click turned down (DrawingSheetView::setPickRefused):
  // a break's second side at its first's place along its Direction, a
  // detail's edge on its middle; a hint says to click elsewhere.
  bool pickRefused(const ToolPicks& picks, const QPointF& next);
  // A view the tool makes no view from (DrawingSheetView::setParentRefused,
  // mitcad#6960): Section, Projected and Auxiliary View on a view of the
  // drafting; a hint says why.
  bool parentRefused(int view);
  // The drag that puts a view's label (letter -1) or a section's or a
  // detail's letter with its anchor on the sheet's grid (mitcad#4635);
  // none while Snap to Grid is off, freely or without its anchor.
  std::optional<QPointF> labelSnap(int view, int letter, QPointF delta, bool freely);
  // Where a section's line's point lands on the sheet's grid (mitcad#6124,
  // DrawingSheetView::setSectionGrid): Section View's clicks and a placed
  // section's dragged corners and legs, on the line along `slide` when
  // given; none for the other tools.
  std::optional<QPointF> sectionGrid(const QPointF& at, const std::optional<QPointF>& slide);
  // How far a dragged viewing arrow moves while Snap to Grid is on
  // (mitcad#5970, DrawingSheetView::setArrowSnap): the model's whole steps
  // of the grid; none while it is off, the model computing or the
  // question failing.
  std::optional<double> arrowSnap(int view, int end, double by);
  // A view's label's (letter -1) or a letter's anchor on the sheet, as the
  // sheet's `label_at` and `letter_at` give it; none without it.
  std::optional<QPointF> labelAnchor(int view, int letter) const;
  // The preview of what a placing click makes, from its `drawing_snap`
  // answer (mitcad#1272: `type`, `along`, a linear dimension's `ends` and
  // `direction`): "dimension <along>" lines, "ordinate <along>" (an
  // ordinate's origin, point and axis, mitcad#3566) or "leader <type>".
  void previewMade(const QJsonObject& answer);
  // Drops an annotation tool's picks so far; false when there were none.
  bool clearToolPicks();
  // Whether the tool keeps its first pick after a placement (mitcad#3566):
  // Ordinate's origin, for the next point of its series.
  bool keepsOrigin() const;
  // After a placement of such a tool: its picks dropped but the first, its
  // marks and its view, the tool waiting for the next point; logged
  // "Drawing origin kept: …". Esc, another tool or another sheet drops it.
  void keepOrigin();
  // What an annotation tool asks before it is made: a note's text (#702's
  // dialog) when its Text option is empty, a frame's tolerance; false when
  // that was cancelled.
  bool askAnnotationFields(const DrawingToolDef& tool, QHash<QString, QString>& options);
  // The datum letters a feature control frame can refer to: the model's
  // and the drawings' labels (the `drawing` query's `datum_letters`).
  QStringList datumLetters() const;
  // The names of the shown sheet's template's own properties
  // (mitcad#4505), which a Text's and a Note's Insert Property… offers
  // as the title block's does (mitcad#5145).
  QStringList templatePropertyNames() const;
  void annotationMoved(int annotation, QPointF delta);
  // A datum label's triangle or a frame's arrow dragged: its tip slides
  // along its edge (`edit_drawing_annotation` with `slide`, mitcad#1295).
  void annotationTipMoved(int annotation, QPointF delta);
  // A table's column's border dragged on the sheet (mitcad#4704): the
  // column's width, one step.
  void tableColumnResized(int annotation, const QString& column, double width);
  // A note's text's outer edge dragged on the sheet (mitcad#8119): its
  // width, sheet mm, one step.
  void noteWidthDragged(int annotation, double width);
  void deleteAnnotation(int annotation);
  // A Bill of Materials' missing balloons added once (mitcad#3646): the
  // model's `add_missing_balloons`, then the status bar says how many were
  // added and which items got none, and why.
  void addMissingBalloons(int table);
  // A table's format kept in its sheet's template (mitcad#5676, Save Format
  // to Template), and the template's format given to a table placed before
  // (Apply Template Format): one undo step each, the status bar saying so.
  void saveTableFormat(int table);
  void applyTableFormat(int table);
  // Why Apply Template Format is disabled on a table of this type, empty
  // when its sheet's template keeps a format for it.
  QString noTemplateFormatReason(const QString& type) const;
  // Center Text (mitcad#7441): the edit that puts a linear dimension's text
  // back in the middle between its extension lines.
  QJsonObject centerTextEdit(int annotation) const;
  // Runs one field's change of an annotation after the event that made it.
  void editAnnotation(const QJsonObject& command);
  // Re-attach (mitcad#3643): a broken annotation whose pick names geometry a
  // linked design no longer has takes another pick, its settings kept.
  // startReattach waits for a click on its view (Esc: endReattach);
  // reattachTo replaces pick `index` with `pick` (`edit_drawing_annotation`,
  // one undo step).
  // Since mitcad#4574 every annotation on a view drawn from its picks
  // (canReattach: not a table, nor a line, arc, text or hatch) is
  // re-attached so, healthy or broken: startReattach asks for its picks in
  // turn from a gone one (else the first), all of them marked on the
  // sheet (askReattachPick); a click replaces the one asked, Enter keeps it
  // (keepReattachPick); after the last, finishReattach writes the picks in
  // one `edit_drawing_annotation`, one undo step, and asks the last pick
  // again when the model refuses them.
  void startReattach(int annotation);
  void endReattach();
  bool reattachPick(int view, QPointF at);
  void reattachTo(int annotation, int index, const QJsonObject& pick);
  static bool canReattach(const SheetAnnotation* shown);
  // An annotation's pick as its view shows it now (`drawing_pick` asked of
  // the pick): the marks to draw; empty when the view does not find it.
  QJsonArray pickMarks(int view, const QJsonValue& pick);
  void askReattachPick();
  void keepReattachPick();
  void nextReattachPick();
  void finishReattach();
  // A balloon re-attached: the status bar says its number once the sheet
  // drawn after it shows it (showSheet).
  void sayReattachedBalloon();
  // Re-attach as the Dimension tool picks (mitcad#5246): its hover asks
  // what a click would pick with the same `drawing_pick` query (hoverPick,
  // reattachWanted: the annotation's type, a dimension's Type, none for
  // Auto). A dimension's Type starts at Auto (the picks choose it as for a
  // new one) and is chosen in the panel (fillReattachPanel,
  // setReattachChoice: the walk starts again with its picks for that
  // Type). The first click on another view moves the annotation there
  // (reattachTakesView: until a pick is clicked); its other picks are then
  // clicked on that view.
  void reattachWanted(QJsonObject& query) const;
  bool reattachTakesView(int view) const;
  void fillReattachPanel();
  void setReattachChoice(const QString& choice);
  // Its picks for the Type chosen: the annotation's own, as many as the
  // Type takes (Radius and Diameter one, the others two, Auto as they
  // are); a missing one is null, clicked before it is written.
  // Parallel to Edge and Perpendicular to Edge (mitcad#5674) three: the
  // third its edge that sets the direction (its own `reference`, if any).
  void resetReattachPicks();
  // m_reattachPicks cut or filled (null) to `count` measured picks, then
  // the edge of Parallel to Edge or Perpendicular to Edge.
  void fitReattachPicks(qsizetype count);
  // Re-attach with the Type Tangent Near or Tangent Far (mitcad#5674): the
  // side its second click takes ("near", "far"), else empty.
  QString reattachTangentSide() const;
  // Re-attach with the Type Parallel to Edge or Perpendicular to Edge
  // (mitcad#5674): whether the pick asked is the edge that sets the
  // direction (the third).
  bool reattachAsksReference() const;
  // The second click of Re-attach's Tangent Near or Tangent Far: as the
  // tool's (tangentTypePick), into `answer`; the first pick replaced by
  // its tangent point when it is the round. False: refused, the status bar
  // says why.
  bool reattachTangentAnswer(int view, QPointF at, const QString& side, QJsonObject& answer);
  // The right-click menus of Re-attach (mitcad#6962, DrawingTangentMenu.cpp):
  // whether it asks one of the picks a distance is measured between; the
  // other of them once it is clicked or kept (null: not yet, or not shown);
  // `from` and `from_edge` of it for a tangent point; a kept pick's place
  // noted for them; and the direction chosen: its Type (the panel shows it),
  // the picks made kept, the edge that sets the direction asked last.
  bool reattachAsksMeasured() const;
  QJsonValue reattachOther() const;
  void addReattachFrom(QJsonObject& query);
  void noteReattachKept(int index);
  void chooseReattachDirection(const QString& along);
  // A `drawing_pick` answer with a pick on `view` taken for the pick asked,
  // by a click or the menu: marked, the next one asked.
  void takeReattachPick(const QJsonObject& answer, int view);
  // The marks of the picks made (clicked or kept, m_reattachMade) and of
  // those still to be (m_reattachPending), on the sheet until Re-attach ends
  // (mitcad#6962, mitcad#7753). Logged "Drawing Re-attach marks: made 1,
  // asked 2" and "Drawing Re-attach marks waiting: 3, direction".
  void showReattachMarks();
  // m_reattachPending made whole: the marks of each pick not made yet that
  // it lacks, asked of the view; those of picks made or gone dropped.
  void findReattachPending();
  // Whether the annotation's own reference edge still sets its direction
  // with the Type chosen, though that Type does not ask for it.
  bool reattachKeepsReference() const;
  // The sheet drawn again while Re-attach waits (an undo, an agent's
  // command, another sheet): its marks where the geometry is now, or its
  // end when its annotation is gone or was changed.
  void refreshReattach();
  // Where the pick asked first is (`at`) and its straight edge's ends, for
  // the second's `from` and `from_edge`, from a `drawing_pick` answer.
  void noteReattachFirst(const QJsonObject& answer);
  // Auto's pick asked first dimensioned alone (mitcad#5246): the others
  // dropped, then written. By a click away from the view's geometry and,
  // since mitcad#5674, by a middle click (DrawingSheetView::setMiddleClick:
  // finishReattachAlone, true when it was waited for).
  void reattachAlone();
  bool finishReattachAlone();
  // A base view's Shows list (subjectChoices): the drawing's component,
  // its occurrences and its bodies by name.
  QList<QPair<QString, QString>> subjects() const;
  // Flat Pattern View's Shows list (mitcad#2446, flatPatternChoices): the
  // Flat Patterns of the sheet-metal bodies of the drawing's component and
  // of its occurrences (mitcad#7661).
  QList<QPair<QString, QString>> flatSubjects() const;
  // Base View's Shows back to what it was before setSelectionSubject.
  void dropSelectionSubject();
  // A base view's Exploded View list (mitcad#2113): Assembled, then the
  // drawing's component's explode views by name.
  QList<QPair<QString, QString>> explodeChoices() const;
  // Its Step list (mitcad#7285, explodeStepChoices): All Steps, then the
  // steps of the exploded view of that name; empty: All Steps alone.
  QList<QPair<QString, QString>> stepChoices(const QString& explode) const;
  // The design's named views (mitcad#4361, the `named_views` query): a
  // base view's Orientation lists them after Current View.
  QJsonArray namedViews() const;
  // A named view's camera for a base view (mitcad#4361); empty, with why
  // in the status, when it is gone or gives no direction.
  QJsonObject namedViewDirection(const QString& name);
  // A base view's Shows in its panel (mitcad#1293), two rows of the form:
  // a heading with how many of the bodies the view draws, which opens and
  // folds the list under it (mitcad#2498), and the list: the component's
  // occurrences and bodies (subjectRows) checked as `subject` shows them,
  // as high as the panel has room for. A change sends the bodies checked
  // as the view's subject. Each row has a Hidden and a Tangent box at its
  // right (mitcad#5158): the body's (an occurrence's over its bodies)
  // hidden and tangent edges as the view's `body_edges` and its style
  // (`viewJson`) draw them; a click sends edit_drawing_body_edges, the
  // row's menu Use View Style clears its choice.
  void addShows(int view, const QJsonObject& subject, const QJsonObject& viewJson);
  // The place of the base view's Shows tree in the panel (mitcad#2434),
  // kept by drawing and view before fillPanel takes the tree away, for
  // the tree it builds next: a visibility edit redraws the drawing and
  // rebuilds the panel, and the list stays unfolded and scrolled as it was.
  void keepShowsPlace(bool keyboard = false);
  // The panel as wide as its edge chose, or as an open Shows list needs
  // for its names whole when that is wider (mitcad#5377), between its
  // narrowest and widest.
  void fitPanelWidth();
  // The 3D view's direction for Current View; empty, with why in the
  // status bar, when there is none.
  QJsonObject cameraDirection();
  // A base view's Orientation changed in its panel ("current": the 3D
  // view's).
  void setDirection(int view, const QString& direction);
  void viewMoved(int view, QPointF delta);
  void deleteView(int view);
  // Convert to Projected View… (mitcad#6966): the view waiting for a click
  // on its parent (0: none). The menu entry of a view that can be
  // converted; the click (false: none awaited); the wait ended.
  void addConversion(QMenu& menu, QStringList& entries, int view);
  bool convertPick(int parent);
  void endConvertPick();
  int m_convertView = 0;
  // After a sheet's deletion: how many views of other sheets, made from its
  // views, went with it (mitcad#6961); nothing when none did.
  void sayDeletedElsewhere(const QJsonObject& result);
  // Move to Sheet2, or Move to Sheet ▸ with several other sheets, of the
  // views in a menu of the sheet (mitcad#6961, addMoveToSheet); its text,
  // empty when the drawing has no other sheet.
  QString addMoveToSheetEntry(QMenu& menu, const QList<int>& views);
  // A local section of a view changed from the view's panel (mitcad#3854):
  // Section View's Local Section takes the next click on a view across it
  // as its depth (`depthOnly`), or its boundary drawn again on the view.
  void startLocalEdit(int view, int index, bool depthOnly);
  // A sheet tab clicked (or chosen otherwise): its sheet shown, the title
  // block edited on the sheet left kept first (keepTitleBlock); false when
  // that is refused, the sheet then staying shown.
  bool switchSheet(int index);
  // Whether a key is one of the model's commands' shortcuts (`modelShortcut`).
  bool isModelShortcut(const QKeyEvent* key) const;
  // The pointer over the sheet while an annotation tool waits for a pick:
  // the model is asked what a click there would pick, at most every
  // 60 ms (mitcad#725).
  void hoverRequested(int view, QPointF at);
  void hoverPick();
  // The sheet's menu (mitcad#725) for what is selected, or the sheet; on
  // a view, Edit Line… first when a projected edge is under the pointer
  // (mitcad#1546).
  void contextMenu(QPointF at, const QPoint& global);
  // The model edge a click at `at` (sheet mm) picks on a view, whole (the
  // `drawing_pick` query's `"want": "edge"`), logged "Drawing edge under
  // the pointer: {…}"; empty for none, on a cut sheet and while a job
  // computes the model.
  QJsonObject edgeAt(int view, QPointF at);
  // Edit Line (mitcad#1546): the dialog "Edit Line" with Applies To (This
  // Edge, Its Body, Its Component when an occurrence places it), Width and
  // Pattern as the view has them for it (else wide and continuous), OK and
  // Reset to View Style (only where the view has a choice); runs
  // edit_drawing_line. Logs "Drawing line dialog opened: edge <name> of
  // <body> in view <n> (<width> <pattern>)".
  // With Color (Auto and the drafting colors) and Show line (mitcad#5933);
  // where the edge is one of the view's edges picked with Ctrl+click,
  // Applies To offers Picked Edges (n), first, which gives them all the
  // choice in one undo step.
  void editLine(int view, const QJsonObject& pick);
  // A Ctrl+click on a view's edge without a tool (mitcad#5933): the edge
  // under the pointer into the view's picked edges (another view's let go
  // first), or out of them when picked already, its mark shown; whether
  // an edge was there. Logs "Drawing edges picked: view <n>: <count>".
  bool toggleLineEdge(int view, QPointF at);
  // The edges picked with Ctrl+click let go, with their marks.
  void clearLineEdges();
  // The edges picked with Ctrl+click in a view when `pick` is one of two or
  // more of them, else none: what Edit Line's Picked Edges and Hide Edges
  // change.
  QList<QJsonObject> pickedLineEdges(int view, const QJsonObject& pick) const;
  // The marks of the picks on the sheet as they are without a menu over
  // them: the edges picked with Ctrl+click, else a tool's picks.
  void showPickMarks();
  // Show Edge… in a view's panel (mitcad#6952): the menu of the edges the
  // view leaves out one by one, under `button`; the edge of the entry
  // pointed at is marked on the sheet, a chosen one is drawn again, Show
  // All draws them all. Logs "Drawing hidden edges of view <n>: <name> |
  // <name>" and "Drawing hidden edge marked: <name>".
  void openHiddenEdges(int view, const QWidget* button);
  // The automatic centre mark or centreline under the pointer (mitcad#5933,
  // the `drawing_center_mark` query): its `mark`, empty for none.
  QJsonObject centerMarkAt(int view, QPointF at);
  // The body of a view under `at` (sheet mm) as Hide Body and Hide
  // Component name it (mitcad#6258, the `drawing_body_at` query), with the
  // bodies of the view's picked edges when it is one of them; logged
  // "Drawing body under the pointer: {…}"; empty for none, on a cut sheet
  // and while a job computes the model.
  QJsonObject bodyAt(int view, QPointF at);
  // Hide Body, Hide Component and Show Hidden in a view's menu
  // (mitcad#6258), their names added to `entries`; whether it added any.
  bool addHiding(QMenu& menu, QStringList& entries, int view, QPointF at);
  // The body a click at `at` (sheet mm) finds on a section or a detail
  // (mitcad#3135, the `drawing_hatch` query: its cut face, else its edge)
  // with the sheet's hatching choices for it; empty for none, on a cut
  // sheet and while a job computes the model.
  QJsonObject hatchAt(int view, QPointF at);
  // Edit Hatching (mitcad#3135): the dialog "Edit Hatching" with Applies
  // To (Its Body, Its Component when an occurrence places it), Section
  // (Automatic, Cut, Not Sectioned), Angle (Automatic, 45°, 135°) and
  // Spacing (Automatic or mm on the sheet) as the sheet has them, OK and
  // Reset to Sheet Hatching (only where the sheet has a choice); runs
  // edit_drawing_hatch. Logs "Drawing hatch dialog opened: body <body> in
  // view <n>".
  void editHatch(int view, const QJsonObject& found);
  // The views' own line styles ("Drawing lines: view 1: edge … of F2.b0
  // thick phantom", or "none") and the pens the views' lines are drawn with
  // ("Drawing view pens: phantom_thick, thick, thin"), logged when they
  // change (the UI tests read them).
  void logLines(const QJsonObject& sheet);
  // A note's or a text's text in the note dialog (its panel's Text…, a
  // double-click, the menu's Edit Text…).
  void editNoteText(int annotation);
  // Several selected items (Ctrl+click): deleted, moved, in the panel.
  void deleteSelection();
  // The annotations, then the views' sketches (each its view and its id),
  // then the views, of a drawing deleted in one undo step;
  // `count` of them in its label. False with the reason in the status.
  bool runDelete(const QString& drawing, const QString& name, const QList<int>& annotations, QList<int> views,
                 qsizetype count, const QList<std::pair<int, int>>& sketches = {});
  // The selected annotations that take a color set to it, or to Auto
  // (empty), as one undo step (mitcad#3188); with `text`, their texts' color
  // (mitcad#5680: `auto`, a color, or Same as Color when empty).
  void colorSelection(const QString& color, bool text = false);
  void selectionMoved(QPointF delta, int grabbedView, int grabbedAnnotation);
  // Snap to Grid (mitcad#4137): the command whose snap several selected
  // items dragged together take, that of the one the drag was started on
  // moved by `delta`; empty when they go as dragged (an annotation whose
  // view moves with the selection: it keeps its place on its view's grid).
  QJsonObject selectionSnapCommand(int grabbedView, int grabbedAnnotation, QPointF delta) const;
  // Several selected items being dragged while Snap to Grid is on: where
  // they snap, asked as snapRequested asks.
  void selectionSnapRequested(int grabbedView, int grabbedAnnotation, QPointF delta, bool freely);
  void fillSelectionPanel();
  // Several selected items' shared rows (mitcad#5471, selectionRows): the
  // single panels' rows that every selected item takes, a value the items
  // differ in shown blank (a check box partly checked); a value chosen or
  // typed is every one's that takes it, one command each, run as one undo
  // step by editSelection.
  void fillSelectionRows(const QList<int>& views, const QList<int>& notes);
  // The selected views that take a view's on/off row ("hidden_lines",
  // "tangent_edges", "shaded", "center_marks"), whether it is on in
  // `view`, and the edits that set it `on` in those of them that differ.
  QList<int> selectionViewTakers(const QList<int>& views, const QString& field) const;
  bool viewFlag(int view, const QString& field) const;
  void setSelectedViewsFlag(const QList<int>& views, const QString& field, bool on);
  // One command per selected view or annotation from `edit`: none (nullopt)
  // for one that has the value already, an empty one for one that cannot
  // take it (left as it is, counted with `refusal` as the reason).
  void editSelectedViews(const std::function<std::optional<QJsonObject>(int, const QJsonObject&)>& edit,
                         const QString& refusal = QString());
  void editSelectedAnnotations(const std::function<std::optional<QJsonObject>(int, const QJsonObject&)>& edit,
                               const QString& refusal = QString());
  // Runs the commands as one undo step "Edit N items of <drawing>"; one
  // that the model refuses, and the `skipped` ones the panel could not
  // make (`why`), are left as they were and the status line says how many.
  void editSelection(const QJsonArray& commands, int skipped, const QString& why);
  // The sheet's preview of what is placed after an annotation tool's
  // picks: their points as the model found them.
  void showPlacingPreview();
  // Dimension spacing (mitcad#1173): where a dimension placed (annotation
  // 0) or dragged alone snaps, the model's `drawing_snap` for the command
  // the click or the drag would run, asked at once and then at most every
  // 30 ms while the pointer moves; shown on the sheet with its hint.
  void snapRequested(int annotation, QPointF point, bool freely);
  // A view dragged alone while Snap to Grid is on (mitcad#4137): where its
  // place snaps, asked as snapRequested asks.
  void viewSnapRequested(int view, QPointF delta, bool freely);
  void snapNow();
  // The `drawing_snap` answer for a command; false when it was not asked
  // (no such command, the model computing) or failed. `together`: several
  // selected items dragged by this one's snap (a table's then only on the
  // grid, mitcad#5473).
  bool askSnap(const QJsonObject& command, bool freely, QJsonObject* answer, bool together = false);
  // The command a placing click at `at` (sheet mm) would run, when the
  // tool places a dimension; empty otherwise.
  QJsonObject placingCommand(QPointF at) const;
  // Runs a model command; false with its reason in the status bar.
  bool run(const QJsonObject& command, QJsonObject* result = nullptr);
  // Runs one field's change of a view after the event that made it (the
  // panel is built again once the model has it).
  void editView(int view, const QString& field, const QString& value);
  // A scale field (mitcad#1169), a tool's option or a view's Scale: its
  // list's scales, or any ratio a:b typed and sent with Enter or by
  // leaving the field. A text that is neither shows the field's error
  // state, is logged ("Drawing scale refused: abc") and is not sent.
  // `chosen` gets the choice's value or the ratio ("2:3") once per change.
  void watchScale(QComboBox* combo, const std::function<void(const QString&)>& chosen);
  void editSheet();
  // The form of Sheet… and of adding a sheet (mitcad#8198): template, size,
  // orientation, scale, projection, units and title block, starting from
  // `sheet` as the drawing query lists it. `fields` gets what the sheet
  // commands take of them, the scale and the template only when changed;
  // false, and nothing done, on Cancel.
  bool askSheet(const QString& heading, const QJsonObject& sheet, QJsonObject* fields);
  // The bar's + and the blank sheet's Add Sheet…: a sheet at the end, shown.
  void addSheet();
  // askSheet for a new sheet of `drawing`, from its last sheet's setup;
  // `command` gets its add_drawing_sheet. False on Cancel.
  bool askNewSheet(const QString& drawing, QJsonObject* command);
  // The sheets of `drawing` as the drawing query lists them, open or not;
  // none, said in the status bar, when it cannot be read.
  std::optional<QJsonArray> sheetsOf(const QString& drawing);
  // Delete Sheet of a sheet tab's menu: the sheet shown stays shown, at its
  // new place (mitcad#759).
  void deleteSheet(int index);
  // A sheet tab dragged along the bar and let go (mitcad#3187): its sheet
  // moves to the tab's new place (moveSheet); dropped where it was, the
  // tabs are filled from the model again.
  void finishTabDrag();
  // The sheet `from` moved to the place `to` (move_drawing_sheet, one undo
  // step); the sheet shown stays shown at its new place, and a title block
  // edited stays on its sheet.
  void moveSheet(int from, int to);
  // Another sheet shown: the active tool's picks so far, its half-drawn
  // line or circle and a placing click awaited go, the tool stays
  // (mitcad#759).
  void dropPicks();
  void sheetMenu(int index, const QPoint& at);
  // The entries of a sheet tab's menu (Rename…, Renumber Sheets, Delete
  // Sheet, Edit Title Block, Save as Template…) for the sheet `index` of `drawing` (its
  // name, its drawing's count of sheets, whether it has a template), shared
  // by the tabs and the Drawings card's sheet rows (mitcad#3129); the
  // entries' texts, for the log. `openDrawing` opens `drawing` when it is
  // not the one open, before Edit Title Block.
  QStringList addSheetActions(QMenu& menu, const QString& drawing, int index, const QString& name, int count,
                              bool hasTemplate, const std::function<void()>& openDrawing);
  // Delete Sheet of a sheet of `drawing`: deleteSheet for the drawing open;
  // another drawing's (mitcad#3129) leaves the drawing open and its sheet
  // shown as they are.
  void deleteSheetOf(const QString& drawing, int index);
  // Add Sheet… of a Drawings card's sheet row (mitcad#3129): a sheet after
  // the sheet `index` of `drawing`; in the drawing open it is shown, as the
  // bar's + shows its sheet.
  void addSheetAfter(const QString& drawing, int index);
  // Renumber Sheets (mitcad#3650): the default sheet names of `drawing`
  // (Sheet1, Sheet2, …) numbered in the sheets' order, custom names kept;
  // one undo step, none when they already match (the status bar says so).
  void renumberSheets(const QString& drawing);
  // Duplicate Sheet (mitcad#3651): a copy of the sheet `index` of `drawing`
  // right after it, with copies of its views, annotations, notes and lines
  // that are edited on their own; in the drawing open it is shown.
  void duplicateSheet(const QString& drawing, int index);
  // The sheet `sheet` of the drawing open shown after it was added: the
  // tool's picks go (Add Sheet, Duplicate Sheet).
  void showAddedSheet(int sheet);
  // Copy (mitcad#3651): the selected views (whole) and annotations, text
  // notes and lines to the clipboard, as `copy_drawing_items` gives them.
  void copySelection();
  // Paste (mitcad#3651): what Copy put on the clipboard onto the sheet
  // shown, its middle at `at` (sheet mm), else moved a little on the sheet
  // it came from (in place on another); the copies selected. Copies of
  // another drawing or another design's drawing paste what holds there
  // (mitcad#3893: the model refuses the rest in words).
  void pasteItems(std::optional<QPointF> at);
  // Whether the clipboard holds drawing items Paste takes.
  bool canPaste() const;
  // A revision of the table edited (or deleted) in its dialog.
  void editRevision(const QString& letter);
  // Save as Template… of a sheet tab's menu: the sheet's template under a
  // name, to the user's or the project's library (`drawing`: the drawing
  // open, or another one's sheet row in the Drawings card).
  void saveTemplate(const QString& drawing, int sheet);
  // Import Template… of a sheet tab's menu (mitcad#3855): a template file,
  // or a DWG or DXF drawing of a template, checked by the model
  // (`import_drawing_template` with `save` false), what it cannot keep
  // shown, then saved under a name to the user's or the project's library;
  // on the open drawing's sheet optionally used at once and its title
  // block opened in the title block editor to finish it.
  void importTemplate(const QString& drawing, int sheet);
  // The title block editor's panel (mitcad#1625).
  void fillTitleBlockPanel();
  // Done (`keep`: edit_drawing_title_block, the editor staying on when the
  // model refuses it) or Cancel; false when the model refused.
  bool finishTitleBlock(bool keep);
  // The warning before changes of the title block being edited are lost:
  // `lost` says with what and what does not bring them back, `logged` the
  // same for the log. True without changes, the editor then still on, and
  // for Discard Changes, which ends it.
  bool askTitleBlock(const QString& lost, const QString& logged);
  // The value typed in the panel's field entered, the keyboard on the sheet;
  // the field's name ("" when none had the keyboard), which
  // focusTitleBlockField gives the keyboard back.
  QString enterTitleBlockField();
  void focusTitleBlockField(const QString& name);
  // Image… of the editor: a PNG, JPEG or SVG file for its next two clicks.
  void chooseTitleBlockImage();
  // Columns… of the editor's Revision table (mitcad#5159): a dialog of the
  // four columns' headings and widths; OK keeps them in the editor.
  void editRevisionColumns();
  // The sheet's template and title block fields, the drawing's revisions
  // and the model's annotations its views bring in (mitcad#1406), logged
  // when they change (the UI tests read them).
  void logTitleBlock(const QJsonObject& sheet);
  // The window's status bar; empty text says nothing.
  void setStatus(const QString& text, bool error);
  // An error about a value the panel did not send (mitcad#5381): about
  // the command it was for (MessageLog::commandSubject), so that the same
  // command's next success puts it right, as a refusal of the model's is.
  void setRefusalStatus(const QString& text, const QJsonObject& command);
  // The active tool's hint over the sheet.
  void showHint();
  void logButtons();
  void fitBarRow();
  // A cut sheet's panel (mitcad#853): its material, parts and warnings,
  // or the selected part's face, rotation and copies.
  void fillCutSheetPanel();
  void fillPartPanel(int part);
  // Material… of a cut sheet: its width and height.
  void editCutSheet();
  // Runs edit_cut_sheet_part with these fields after the event that made
  // them.
  void editPart(int part, const QJsonObject& fields);
  // Another part of the same body and face.
  void addCopy(int part);
  // Add Components' list of a frame's plates (the root's cut sheets) and of
  // the templates of `component`'s coped ends, every member's when empty
  // (mitcad#7286).
  void addFrameParts(QListWidget* list, const QString& component) const;

  OcctViewer* m_viewer;
  DocumentHost& m_host;
  std::function<QString()> m_title;
  std::function<QJsonObject()> m_camera;
  std::function<bool(const QKeySequence&)> m_modelShortcut;
  QString m_drawing;
  QString m_name;
  int m_sheet = 0;
  QJsonObject m_answer; // the `drawing` query's last answer
  // The sheet drawn whole last ("D1/0"), and the sheet drawn in a job
  // (mitcad#1997): its query, the refresh it belongs to, its clock and the
  // timer of its note.
  QString m_drawnSheet;
  // A Drawings card row's item to select once its sheet is shown
  // (mitcad#2620); 0: none.
  int m_pendingView = 0;
  int m_pendingAnnotation = 0;
  // The selection last told (selectionShown, mitcad#7451).
  QList<int> m_toldViews;
  QList<int> m_toldAnnotations;
  // The sheet (sheetKey) Edit Title Block waits for to be drawn
  // (mitcad#6418); empty: none. Another sheet shown, a tool chosen or the
  // drawing closed drops it.
  QString m_pendingBlock;
  // Items just pasted (mitcad#3651), selected once the sheet lists them.
  QList<int> m_pastedViews;
  QList<int> m_pastedAnnotations;
  QJsonObject m_drawQuery;
  int m_drawGeneration = 0;
  // The tool whose picks are prepared (mitcad#4888, preparePicks).
  int m_prepareGeneration = 0;
  // Whether the job preparing them runs, and the click that waits for it
  // (mitcad#5041, waitForPrepared).
  bool m_preparing = false;
  std::optional<std::pair<int, QPointF>> m_waitingClick;
  QElapsedTimer m_drawClock;
  QTimer* m_drawNoteTimer = nullptr;
  const DrawingToolDef* m_tool = nullptr;
  // Section View's Local Section (mitcad#3854): the boundary drawn while
  // its depth is still to be clicked on a view across it (and whether it
  // waits for that click), and a local section changed from its view's
  // panel: its view and index (-1: none), and whether only its depth is
  // picked, else its boundary drawn again.
  ToolPicks m_localBoundary;
  bool m_localDepthPending = false;
  int m_localView = 0;
  int m_localIndex = -1;
  bool m_localDepthOnly = false;
  // The annotation being re-attached (mitcad#3643; 0: none), the pick it
  // replaces, its view and type.
  int m_reattach = 0;
  int m_reattachIndex = -1;
  int m_reattachView = 0;
  QString m_reattachType;
  // Its picks as they will be written (mitcad#4574), whether a click
  // changed one, and the balloon whose number the status bar says next.
  QJsonArray m_reattachPicks;
  int m_reattachFirst = 0; // the pick asked first: after the one before it, all are written
  bool m_reattachChanged = false;
  int m_reattachBalloon = 0;
  // A dimension's Type while it is re-attached (mitcad#5246): the
  // Dimension tool's Type values, "auto" first; empty for an annotation
  // that has none. The view it is on (m_reattachView: the one its picks
  // are clicked on, another once the first click moved it), its own
  // direction (`along`) and picks as it was, and whether the pick asked
  // first was clicked on what Auto dimensions alone (a click away from the
  // view's geometry then dimensions it alone, as the Dimension tool's
  // placing click does).
  QString m_reattachChoice;
  int m_reattachHome = 0;
  QString m_reattachAlong;
  QJsonArray m_reattachOwn;
  bool m_reattachAlone = false;
  QJsonArray m_reattachFirstAt; // where a dimension's pick asked first is, when clicked (its second's `from`)
  // Its straight edge's ends when it is one (the second's `from_edge` for
  // Tangent Near and Tangent Far, mitcad#5674), and the annotation's own
  // reference edge (Parallel to Edge, Perpendicular to Edge), null if none.
  QJsonArray m_reattachFirstEdge;
  QJsonValue m_reattachReference;
  // The marks (`drawing_pick`'s `items`) of its picks clicked or kept so
  // far, by the pick's index (mitcad#6962), and of those not yet
  // (mitcad#7753), the reference edge no pick asks for under
  // kReattachDirection; empty where the view does not find it.
  QMap<int, QJsonArray> m_reattachMade;
  QMap<int, QJsonArray> m_reattachPending;
  static constexpr int kReattachDirection = -1;
  bool m_reattachWrites = false; // its own command runs: the sheet drawn after it is no change under it
  // The direction the right-click menu chose for the Dimension tool's
  // dimension under way (mitcad#5674: parallel_to_edge or
  // perpendicular_to_edge; empty: its Type's), until its picks are dropped.
  QString m_placingAlong;
  // Horizontal or Vertical it chose for two rounds' sides (mitcad#7829:
  // "horizontal", "vertical"; empty: none), as long.
  QString m_placingAxis;
  QString m_loggedContacts; // the contact points last logged (markContacts)
  // The tools' options, by tool id and option id, kept between uses.
  QHash<QString, QHash<QString, QString>> m_options;
  // Whether the sheet had a base view when the tool's Scale was last
  // settled (settleScaleOption, mitcad#6965); false when a tool starts.
  bool m_scaleSettled = false;
  // The Shows choice taken from the selection (setSelectionSubject): the
  // drawing it is for, the choice and its label, and the choice before it
  // (absent: none was made).
  QString m_selectionDrawing;
  QPair<QString, QString> m_selectionChoice;
  std::optional<QString> m_subjectBefore;
  QString m_problems; // the views not drawn, as last said
  // An annotation tool's picks so far (the model's), what shows them, and
  // the view they are on.
  QJsonArray m_toolPicks;
  // The edges picked with Ctrl+click for Edit Line (mitcad#5933): their
  // view, each one's pick and its marks.
  int m_lineEdgesView = 0;
  QList<QJsonObject> m_lineEdges;
  QList<QJsonArray> m_lineEdgeMarks;
  QJsonArray m_pickItems;
  QVector<QPointF> m_pickPoints; // where the model found them, sheet mm
  QVector<QPointF> m_pickClicks; // where they were clicked, sheet mm (mitcad#4109)
  int m_pickView = 0;
  // The picks are of what is drawn on the sheet (mitcad#5553), view 0.
  bool m_pickSheet = false;
  qsizetype m_firstPickItems = 0; // the first pick's marks in m_pickItems (keepOrigin)
  // The first pick's straight edge on the sheet, its ends (mitcad#4285:
  // `drawing_pick`'s `from_edge`); none when it is no straight edge.
  std::optional<QPair<QPointF, QPointF>> m_firstPickEdge;
  // The pick list (openPickList, mitcad#3190): the list, its rows'
  // answers, the view, the press (sheet mm) and the sheet they are on,
  // and whether it was held while one pick of the Auto was placed.
  QPointer<PickList> m_pickList;
  QJsonArray m_pickChoices;
  int m_pickChoiceView = 0;
  QPointF m_pickChoiceAt;
  QString m_pickChoiceSheet;
  bool m_pickChoicePlacing = false;
  // The hover's pick asked for last (mitcad#725): the view (-1 none) and
  // the point, the timer that spaces the questions, what was logged.
  QTimer* m_hoverTimer = nullptr;
  int m_hoverView = -1;
  QPointF m_hoverAt;
  QString m_loggedHover;
  QString m_loggedOutline; // the hover's body, mitcad#1691
  // The hover's question waits for the job that computes the model
  // (mitcad#753).
  bool m_hoverWaits = false;
  // The corner dots' question waits likewise (mitcad#1338).
  bool m_cornersWait = false;
  // Dimension spacing (mitcad#1173): what is snapped next (the dragged
  // annotation, 0 while one is placed; the pointer or the drag; Alt), the
  // timer that spaces the questions, the snap logged last.
  QTimer* m_snapTimer = nullptr;
  bool m_snapPending = false;
  int m_snapAnnotation = 0;
  QPointF m_snapPoint;
  bool m_snapFree = false;
  QString m_loggedSnap;
  // Snap to Grid (mitcad#4137): the drawing's switch and step, and the view
  // dragged alone whose snap is asked next (0: an annotation's or a place).
  bool m_snapGrid = false;
  double m_gridStep = 5.0;
  // Snap to Grid with Center Dimension Text (mitcad#7441): both on.
  bool m_centersText = false;
  int m_snapView = 0;
  // Several selected items dragged together: the snap asked is that of
  // the one under the pointer, shown for all of them.
  bool m_snapSelection = false;
  // The points a Line's or an Arc's clicks snapped to with the model's
  // picks there, the last few (mitcad#3323): what its points refer to.
  QVector<SnappedPoint> m_snapped;

  QVBoxLayout* m_column = nullptr; // the bar over the sheet and the panel
  std::function<QWidget*(const QString&)> m_ribbonPlace; // setRibbonTools
  QAction* m_cutLabelsAction = nullptr;
  QWidget* m_bar = nullptr;
  QLabel* m_titleLabel = nullptr;
  QTabBar* m_tabs = nullptr;
  QToolButton* m_close = nullptr;
  QToolButton* m_addSheet = nullptr;
  QToolButton* m_sheetButton = nullptr;
  QToolButton* m_export = nullptr;
  QToolButton* m_addRevision = nullptr;
  // Snap to Grid on the bar without the ribbon (mitcad#4137).
  QToolButton* m_snapGridButton = nullptr;
  int m_snapGridLogged = -1; // its state last logged (mitcad#4276); -1: none
  // The bar's first row and the window's commands on it (addBarAction).
  QHBoxLayout* m_barRow = nullptr;
  QList<QToolButton*> m_barActions;
  QHash<QString, QToolButton*> m_toolButtons;
  // The groups' captions under the tools, logged with their places.
  QList<QLabel*> m_groupCaptions;
  DrawingSheetView* m_sheetView = nullptr;
  QWidget* m_panel = nullptr;
  // The panel's width chosen by its edge (mitcad#1692) and the width a
  // base view's open Shows list needs for its names whole beside its
  // Hidden and Tangent columns (mitcad#5377; 0: none): the panel is the
  // wider of the two (fitPanelWidth).
  int m_panelChosenWidth = 0;
  int m_panelNamesWidth = 0;
  QLabel* m_panelTitle = nullptr;
  // The page of the panel's fields under its title, which scrolls when the
  // panel is too low for them (mitcad#2498), and what the panel was built
  // for last ("D1/0/3/0/1//0/0": drawing, sheet, view, annotation, how many
  // selected, tool, title block, cut sheet): the page is scrolled back to
  // its top for another one, and kept where it was when the same one is
  // built again (an edit of it).
  QScrollArea* m_panelScroll = nullptr;
  QString m_panelSubject;
  QFormLayout* m_form = nullptr;
  // A base view's Shows tree's place (keepShowsPlace, mitcad#2434): its
  // occurrences unfolded, its row at the top and its current row, each row
  // by its occurrence path and body ("O1/O2|uid"), whether the list is
  // open under its heading and how high it was (mitcad#2498); by drawing
  // and view ("D1/3").
  struct ShowsPlace {
    QSet<QString> open;
    QString top;
    QString current;
    bool shown = false;
    int height = 0;
    // The current row's column: its name's, or the Hidden or Tangent box
    // the keys reached (mitcad#5377).
    int column = 0;
    // The list had the keyboard: the rebuilt one takes it back once it
    // is shown (mitcad#5377: Space on a box, then the next key).
    bool keyboard = false;
  };
  QHash<QString, ShowsPlace> m_showsPlaces;
  QString m_loggedButtons;
  QString m_loggedTitle;
  QString m_loggedTitleLines; // the title block's styled lines (mitcad#6007)
  QString m_loggedColumn; // place
  QString m_loggedColumnEnd; // place
  QString m_loggedRevisions;
  QString m_loggedModelItems;
  // The shown sheet and Drawing settings' paper lengths as logged last (mitcad#4580).
  QString m_loggedPaperLengths;
  // The column a table's panel has selected in its Column Order
  // (mitcad#4704), kept while the panel is filled again after an edit.
  int m_tableColumnAnnotation = 0;
  QString m_tableColumn;
  // The parameter checked last in a Parameter Table's list (mitcad#8220),
  // whose table it is (0: the tool's, -1: none) and how far the list was
  // scrolled, kept while the panel is filled again after the check.
  int m_parameterChecksOf = -1;
  QString m_parameterCheck;
  int m_parameterChecksTop = 0;
  // The cell a custom table's panel shows (mitcad#5430), from 0, kept
  // while the panel is filled again after an edit.
  int m_tableCellAnnotation = 0;
  int m_tableCellRow = 0;
  int m_tableCellColumn = 0;
  // The views' own line styles and the pens their lines take, as logged
  // last (mitcad#1546).
  QString m_loggedHidden = QStringLiteral("none"); // What the views hide on their own (mitcad#6258).
  QString m_loggedLines;
  QString m_loggedPens;
  // The views' hidden lines, how many and across which part of the sheet,
  // as logged last (mitcad#5377).
  QString m_loggedHiddenLines;
  // The widths of the sheet's thin, thick and extra thick pens as logged
  // last (mitcad#4870: the drawing's Line Widths).
  QString m_loggedPenWidths;
  // The Flat Pattern views' blanks and bend lines as logged last
  // (mitcad#2446).
  QString m_loggedFlats;
  // The dimensions' values and angles last logged (mitcad#2047).
  QString m_loggedDimensions;
  // The views' label boxes last logged (mitcad#4360).
  QString m_loggedLabels;
  // The dimensions' lines last logged (mitcad#4359: their extension lines'
  // gap).
  QString m_loggedDimensionLines;
  bool m_updatingTabs = false;
  // A sheet tab pressed and not let go yet (mitcad#3187): its sheet's place
  // in the model (-1: none), and whether a drag has moved the tabs since.
  int m_tabDragSheet = -1;
  bool m_tabsMoved = false;
  // The tabs, the current one and the canvas's sheet as logged last.
  QString m_loggedTabs;
  // A cut sheet is open (mitcad#853): its row instead of the tools'.
  bool m_cutSheet = false;
  bool m_sawPlan = false; // with m_cutSheet
  void fillSawPlanPanel();
  // The sheet panel's Drawing settings open, not folded (mitcad#3466).
  bool m_drawingSettingsOpen = true;
  bool m_cutLabels = false;
  QString m_cutWarnings;
  // Show Cutting Paths is on (mitcad#2553), and the state last logged.
  bool m_cuttingPaths = false;
  // Include View Warnings (mitcad#3649) and its item in the bar's Export…
  // menu; the sheet tabs' out-of-date marks as logged last.
  bool m_includeViewWarnings = false;
  bool m_fillableFields = true;
  QAction* m_viewWarningsAction = nullptr;
  QString m_loggedStaleTabs;
  QString m_loggedCutting;
  // The cutting paths' state of the drawing query's answer: logged and in
  // the status bar when it changes.
  void showCutting(const QJsonObject& answer);
  // The panel's rows of the kerf, an out-of-date layout and the cutting
  // paths' state (fillCutSheetPanel).
  void addCuttingRows();
  void addKerfRows();
  void addOutOfDateRows();
  // nest_cut_sheet with these fields, what is left out as the sheet has it
  // (mitcad#7222); how many sheets and how much of each is used is said.
  void nestNow(const QJsonObject& fields);
  // The title block editor while it is on (mitcad#1625), and its sheet.
  std::optional<TitleBlockEditor> m_blockEditor;
  // askTitleBlock's warning is open.
  bool m_askingTitleBlock = false;
  int m_blockSheet = 0;
  // Where the step about to run leaves that sheet, when it moves it
  // (beforeHistoryStep, beforeAgentCommand; taken by stepDone).
  std::optional<int> m_blockSheetAfter;
  QWidget* m_toolRow = nullptr;
  QWidget* m_cutRow = nullptr;
  QToolButton* m_addParts = nullptr;
  QToolButton* m_cutExport = nullptr;
  bool m_compactTools = false;
  int m_toolsWidth = -1;
  // A dimension's Ends (mitcad#5481): Both, then each end it may keep
  // alone, named as the sheet shows it (the query's `end_names`), each
  // with the `hide_end` that keeps it (the other end's); empty for what
  // has no end to hide.
  QList<QPair<QString, QString>> endChoices(const QJsonObject& json) const;
  // Its Ends set: `hide_end` the end to hide, empty to show both.
  void setHiddenEnd(int annotation, const QString& hideEnd);
  // The 2D drafting command line under the sheet (mitcad#4735,
  // DrawingWorkspaceDraft.cpp): a command typed starts in the current
  // sheet's paper space, through the model's drafting_command_line; the
  // user's alias file is read into the design's command line when the
  // line first takes the keys after a drawing opens.
  void setUpDraftCommandLine(QVBoxLayout* column);
  QJsonObject draftInput(const QJsonObject& input);
  void readDraftAliases();
  DraftCommandLine* m_draftLine = nullptr;
  // The command line's inputs waiting for a job to end, and whether the
  // Model tab is drawn again then (mitcad#6114).
  InputTurn m_draftTurn;
  bool m_draftRedrawWaits = false;
  // Whether a click or an input of the command line waits: `give` is then
  // called once the model is idle, after those before it, in the same
  // drawing. A click waits whole, before it asks for its snap or its pick.
  bool draftInputWaits(std::function<void()> give);
  bool draftSnapPress(DraftSnapper* snapper, QPointF at, double pixel, bool onSheet);
  // The command line's history over the drawing area (mitcad#5239,
  // DraftCommandHistory.hpp): F2 or the button at the line's end.
  void setUpDraftHistory();
  DraftCommandHistory* m_draftHistory = nullptr;
  bool m_draftAliasesRead = false;
  // 2D drafting snaps (mitcad#4738, DraftSnap.hpp): while a drafting
  // command asks for a point, the pointer's moves ask the model's
  // drafting_snap on the current sheet's paper space (m_draftSnapper) or,
  // while the Model tab shows it, on the model space (m_canvasSnapper,
  // mitcad#4737's drawing area); a click gives the snapped point to the
  // command line.
  void setUpDraftSnaps();
  QJsonObject draftSnapQuery(const QPointF& at, double aperture, std::optional<double> time, bool onSheet);
  bool draftAsksPoint() const;
  DraftSnapper* m_draftSnapper = nullptr;
  DraftSnapper* m_canvasSnapper = nullptr;
  // Live previews of the drafting commands (mitcad#5542,
  // DrawingWorkspacePreview.cpp, DraftPreview.hpp): the rubber band from the
  // step's base point and the model's drafting_preview after each snap
  // answer (an entity step: as the pointer moves), drawn on the sheet's
  // paper space (m_draftPreviewer) or the Model tab (m_canvasPreviewer),
  // under the snap.
  void setUpDraftPreviews();
  void followDraftSnap(DraftSnapper* snapper, bool onSheet);
  void draftPreviewPointer(std::optional<QPointF> at, bool onSheet);
  QJsonObject draftPreviewQuery(const QPointF& at, double pixel, bool onSheet);
  void paintDraftPreview(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget,
                         bool onSheet) const;
  DraftPreviewer* m_draftPreviewer = nullptr;
  DraftPreviewer* m_canvasPreviewer = nullptr;
  // The snap toggles (owner's decisions of 14.12.2026, DraftSnapToggles):
  // Snaps, Ortho, Polar and Tracking as status buttons under the command
  // line and F3, F8, F10 and F11 in the drafting spaces, each turned with
  // the model's drafting_snap_settings (one undo step; a command running
  // goes on); shown as the drawing query's `drafting_snaps` has them.
  void setUpDraftSnapToggles(QVBoxLayout* column);
  void turnDraftSnap(const QString& key, bool on, const QString& by);
  void showDraftSnapSettings(const QJsonObject& snaps);
  DraftSnapToggles* m_snapToggles = nullptr;
  QString m_loggedSnapToggles;
  // The Object snap menu (mitcad#7755, DrawingWorkspaceSnapMenu.cpp,
  // DraftSnapMenu.hpp): Shift + right-click at a drafting point prompt on
  // the sheet or the Model tab. What is checked or unchecked in it, by the
  // object snap's name, over the drawing's saved running snaps: sent with
  // each snap query (`running_changes`), dropped as the drawing closes.
  void setUpDraftSnapMenu();
  void openDraftSnapMenu(const QPoint& global);
  // Whether the step takes a snap or a point modifier typed (END, M2P).
  bool draftTakesTypedSnap() const;
  // The snap, its hint and the preview asked again where the pointer is.
  void draftSnapAtPointer();
  QJsonObject m_draftSnapChanges;
  // Layers, line types and the Properties palette of 2D drafting
  // (mitcad#4743, DrawingWorkspaceLayers.cpp): the sheet panel's and a
  // model space viewport's Layers section (`view` 0 for the sheet, else
  // the viewport's own VP Freeze), and the Properties section of the
  // sheet's paper space entities among the selected items; each change
  // the model's command, run after the signal that asked for it.
  void addDraftLayersSection(int view);
  void addDraftPropertiesSection(const QList<int>& items);
  // The Properties of the Model tab's selection (mitcad#5217), asked by
  // `selected` without `sheet`; false, with nothing added, when nothing is
  // selected there.
  bool addModelPropertiesSection();
  // The section for a `drafting_properties` query (`sheet` none for the
  // model space; `selected` its space's selection, which has the panel to
  // itself); false when it found no entity.
  bool addDraftProperties(const QJsonObject& query, std::optional<int> sheet);
  // The panel built again once the Model tab's selection changed, and no
  // command asks for input (mitcad#5217).
  void draftPanelFollowsSelection();
  bool m_draftPanelPending = false;
  void runDraftCommand(const QJsonObject& command);
  // The layer selected in the list, by handle, kept across rebuilds; the
  // properties last logged.
  QString m_draftLayer;
  QString m_loggedDraftProperties;
  // The Model tab and the drafting view (mitcad#4737,
  // DrawingWorkspaceDraft.cpp): the Model tab, the sheet tab bar's first
  // tab (owner's decisions of 14.12.2026; the sheets' tabs after it, a
  // sheet's tab at its sheet's index plus kFirstSheetTab), shows the
  // drawing's model space in its drawing area (DraftingCanvas) in the
  // sheet's place, where the command line's commands start; a sheet's tab
  // shows the sheet again. On the sheet the paper space's entities and the
  // model space viewports are drawn from `drafting_view`'s tiles over the
  // sheet's items (the drawing query's `drafting_drawn`), so that a
  // drafting edit repaints only its tiles and the sheet, unchanged, is not
  // set again.
  void setUpModelTab();
  // The Model tab's place on the sheet tab bar and its data (no sheet's).
  static constexpr int kModelTab = 0;
  static constexpr int kFirstSheetTab = 1;
  static constexpr int kModelTabData = -1;
  void setUpDraftCanvas(QHBoxLayout* body);
  void showModelSpace(bool shown);
  // A drafting command run on the command line in the model space for the
  // sheet tool `tool` ("Rectangle") chosen on the Model tab (mitcad#5346):
  // `inputs` typed in turn (modelSpaceInputs: the command's id first), a
  // command running cancelled first; the drawing area takes the clicks and
  // the keys.
  void startModelSpaceCommand(const QStringList& inputs, const QString& tool);
  // After the drawing query's answer: the sheet set again only when it
  // changed, the drafting tiles asked for again.
  void showSheetDrafting(const QJsonObject& sheet);
  void refreshDrafting(const QJsonObject& sheet);
  void paintSheetDrafting(QPainter& painter, const QTransform& toWidget, double pixelsPerMillimetre) const;
  void draftResponded(const QJsonObject& response);
  void draftPoint(QPointF at, double pixel, bool onSheet);
  // The sheet's tool on ends, as another drafting command does, where a
  // drafting command starts from the toolbar on a sheet (mitcad#6208).
  void endSheetTool();
  // A drafting command asked for an entity and a click on the sheet found
  // none on the paper: when a view shows a line of the model there, the
  // status bar says that it comes from the model (mitcad#6208). True when
  // it said so; logs "Drafting pick on a line of the model in view 1".
  bool tellModelLine(QPointF at);
  QJsonObject draftingQuery(const QJsonObject& query) const;
  DraftingCanvas* m_draftCanvas = nullptr;
  bool m_modelShown = false;
  DraftingTiles m_paperTiles;
  QHash<int, DraftingTiles> m_viewportTiles;
  QJsonObject m_shownSheet;
  QString m_shownSheetKey;
  // The constraints' marks (mitcad#4753, DrawingWorkspaceConstraints.cpp,
  // app/COMMANDS.md "2D drafting: constraints"): drawn on the Model tab
  // (DraftingCanvas) and over a sheet's paper space at a fixed size on the
  // screen, never plotted; a click on a symbol or a value picks its
  // constraint, Delete deletes it (drafting_delete_constraints), a
  // double-click on a value edits its expression in place
  // (drafting_edit_constraint); a status message says when groups of
  // constraints shown stop holding.
  void setUpDraftConstraints();
  void deleteDraftConstraint(const QString& constraint, bool onSheet);
  void editDraftConstraint(const QString& constraint, const QString& expression, bool onSheet);
  void draftConstraintsUnmet(int unmet, bool onSheet);
  void paintSheetConstraintMarks(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) const;
  DraftConstraintMarks m_sheetMarks;
  mutable QVector<DraftConstraintHit> m_sheetMarkHits;
  QString m_sheetMarkPicked;
  QString m_sheetMarkHovered;
  mutable QString m_loggedSheetMarks;
  mutable QString m_loggedSheetMarkPlaces;
  int m_unmetModel = 0;
  int m_unmetSheet = 0;
  // 2D drafting selection and grips (mitcad#4739,
  // DrawingWorkspaceSelect.cpp, app/COMMANDS.md "2D drafting: selection and
  // grips"): in the Model tab's drawing area a click, a drag's window or
  // crossing and Tab select through the model's drafting_select by the
  // click rule (DraftSelection.hpp), with no command running or at a
  // command's selection prompt; the selection's highlight and grips drawn
  // from drafting_selection; a press on a grip starts Grip Edit there. On
  // a sheet, clicks and windows select at a selection prompt; with no
  // command running, as below (mitcad#7453).
  struct DraftClick {
    QPointF at;
    double tolerance = 0.0;
    int cycle = 0;
    QString picked;
    int under = 0;
    Qt::KeyboardModifiers modifiers;
    bool onSheet = false;
  };
  void setUpDraftSelection();
  // A click or a window selects now: no command runs, or one asks for a
  // selection.
  bool draftSelects() const;
  bool draftSelect(const QJsonObject& command, QJsonObject* answer);
  void draftSelectAt(QPointF at, double pixel, Qt::KeyboardModifiers modifiers, bool onSheet);
  void draftSelectBand(QPointF from, QPointF to, Qt::KeyboardModifiers modifiers, bool onSheet);
  bool draftCycle();
  bool draftGripPress(QPointF at, double pixel);
  void draftGripHover(QPointF at);
  // Delete: the selection of the space shown erased by the Erase command;
  // nothing when nothing is selected (mitcad#6791).
  void eraseDraftSelection();
  void draftSelectionChanged();
  void refreshDraftSelection();
  void paintModelSelection(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget);
  DraftSelectionState m_draftSelection;
  std::optional<DraftClick> m_draftClick;
  std::optional<int> m_draftHotGrip;
  QString m_draftSelectionDrawing;
  QRectF m_draftSelectionWindow;
  double m_draftSelectionPixel = 0.0;
  bool m_draftSelectionStale = true;
  bool m_draftSelectionPending = false;
  QString m_loggedDraftSelection;

  // The same on a sheet with no command running (mitcad#7453,
  // DrawingWorkspaceSheetSelect.cpp, app/command-notes/drafting-on-a-sheet.md):
  // the entities of its paper space that are no items of the sheet's own (a
  // placed symbol, a polyline) hover, select, drag by the Move command, show
  // their Properties and go with Delete; their grips start Grip Edit.
  struct SheetDraftDrag {
    // Where it was pressed (sheet mm), on which entity, and the point of
    // what is dragged that snaps.
    QPointF from;
    QString pressed;
    QPointF base;
    QStringList handles;
    bool grip = false;
    // The Move or the Grip Edit it is runs and asks for its point.
    bool started = false;
    // Nothing to drag, or the command could not start.
    bool failed = false;
    // Let go without a drag: a Shift press toggles the pressed entity, a
    // press on one of several leaves it selected alone.
    bool toggle = false;
    bool alone = false;
  };
  // No command, tool or other mode of the sheet has its clicks.
  bool sheetDraftSelects() const;
  // m_sheetSelection is the shown sheet's, with something selected.
  bool sheetSelectionShown() const;
  QRectF sheetDraftWindow() const;
  // `drafting_pick`'s answer for a sheet point, with its highlight or not.
  QJsonObject sheetDraftAt(const QPointF& at, double pixel, bool highlight) const;
  std::optional<int> sheetGripAt(const QPointF& at, double pixel) const;
  // `drafting_select` on the sheet: set, add, remove or clear.
  bool sheetDraftSelect(const QString& how, const QStringList& handles);
  void clearSheetSelection();
  // The sheet's hooks (DrawingSheetView::DraftHooks).
  bool sheetDraftTake(const QPointF& at, double pixel, Qt::KeyboardModifiers modifiers);
  bool startSheetMove();
  void sheetDraftDragged(const QPointF& at, double pixel, Qt::KeyboardModifiers modifiers);
  void sheetDraftDropped(const QPointF& at, double pixel, Qt::KeyboardModifiers modifiers, bool moved);
  void sheetDraftDragCancelled();
  bool sheetDraftHover(const std::optional<QPointF>& at, double pixel);
  bool sheetDraftMenu(const QPointF& at, double pixel);
  bool sheetDraftErase();
  bool sheetDraftKey(QKeyEvent* event);
  // No command runs any more: what a drag moved is selected again.
  void sheetDraftCommandEnded();
  // The selection may have changed: asked again after the event.
  void sheetSelectionChanged();
  void refreshSheetSelection();
  void dropSheetHover();
  // Another sheet, drawing or the Model tab: nothing of it is shown.
  void dropSheetSelection();
  bool addSheetPropertiesSection();
  void paintSheetSelection(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) const;
  // Whether a drafting command's point on the sheet snaps to its views'
  // points and its grid, and those points worked out ahead in a job, once
  // for each command.
  bool draftSnapsOnViews() const;
  void prepareDraftSnaps();
  DraftSelectionState m_sheetSelection;
  QString m_sheetSelectionKey;
  bool m_sheetSelectionPending = false;
  QString m_loggedSheetSelection;
  // The entity under the pointer, by its handle, and its highlight.
  QString m_sheetHover;
  DraftSelectionState m_sheetHoverState;
  std::optional<int> m_sheetHotGrip;
  std::optional<SheetDraftDrag> m_sheetDrag;
  // What the running drag's command moves (no snap to where it was), and
  // what is selected again when it ends.
  QStringList m_sheetMoving;
  QStringList m_sheetReselect;
  // The context menu opens on the drafting selection, not on the sheet's.
  bool m_menuOnDraft = false;
  // Shift or Alt held with the pointer on the sheet: its point is free.
  bool m_draftFree = false;
  bool m_draftPicksPrepared = false;

  // Texts, multileaders and tables of 2D drafting (mitcad#4744,
  // DrawingWorkspaceText.cpp): the in-place text editor over the drawing
  // area where Multiline Text, Multileader, Leader or Edit Text asks for
  // its text, at the last click; a double-click on a drafting text starts
  // Edit Text on it; the text styles' fonts installed for the tiles.
  void setUpDraftText();
  void draftTextAsked(const QJsonObject& response);
  void giveDraftText(const QString& text);
  bool editDraftTextAt(QPointF at, double pixel, bool onSheet);
  DraftTextEditor* m_draftTextEditor = nullptr;
  QPoint m_draftTextAt;
  // While the editor's text is given: the responses open no editor.
  bool m_givingDraftText = false;

  // Measure, inquiry and the clipboard of 2D drafting (mitcad#4750,
  // DrawingWorkspaceDraft.cpp): a measure's or List's report as rows over
  // the command line, until another command starts; a copy's clip put on
  // the system clipboard, and given to the design's command line with the
  // next input when the clipboard holds a clip it was not given (one
  // copied in another design).
  void setUpDraftReport(QVBoxLayout* column);
  void showDraftReport(const QJsonObject& response);
  void takeDraftClip(const QJsonObject& response);
  QJsonValue draftClipToGive();
  ResultRows* m_draftReport = nullptr;
  QString m_draftReportCommand;
  QString m_draftClipGiven;

  // Shape fonts and their substitution (mitcad#4903, DraftFonts.hpp,
  // DrawingWorkspaceFonts.cpp): once a design's drawing opens, the user's
  // font folders and font map are given to the model and the fonts its
  // drafting substitutes or lacks reported once, as one message whose
  // row in the message history opens Font Substitutions.
  void reportDraftFonts();
  QString m_draftFontsReported;

  // Plot (mitcad#4756, DrawingWorkspacePlot.cpp): a command line response
  // whose Plot finished asks for the printer (plotRequested), or says in
  // the status bar that the drawing has no sheet to plot.
  void takeDraftPlot(const QJsonObject& response);

  // The backgrounds of 2D drafting (mitcad#5227, DraftBackground.hpp,
  // DrawingWorkspaceBackground.cpp): Preferences › Display's model space
  // background, paper and surroundings given to the drawing area and the
  // sheet, at once when they change (DraftBackgroundsNotifier) or the theme
  // does; the areas painted again from what they hold, asking the model
  // nothing. Whether the paper (onSheet) or the model space background is
  // a dark one, for the marks drawn on it.
  void setUpDraftBackgrounds();
  void applyDraftBackgrounds();
  bool draftBackgroundDark(bool onSheet) const;

  // The point a command's step marks (mitcad#5221, DrawingWorkspaceDraft.cpp:
  // Edit Polyline's current vertex, the prompt's `mark`), painted in the
  // hover color over the drawing area the command runs in, under the snap.
  void takeDraftMark(const QJsonObject& response);
  void paintDraftMark(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget,
                      bool onSheet) const;
  std::optional<QPointF> m_draftMark;

public:
  // Write Block (mitcad#5223, DrawingWorkspaceWblock.cpp): the Drawing
  // tab's Write Block… starts the command line's Write Block on the
  // selection; its file asked for in the system's save dialog, the DXF
  // version as its file type.
  void writeBlock();
  // Plot Style Tables… (mitcad#5328, DrawingWorkspacePlot.cpp): the Plot
  // Style Table editor on the drawing's tables, opened on the one the
  // shown sheet plots with.
  void editPlotStyleTables();

private:
  // A command line response of the Write Block started by the entry: at
  // its file step the save dialog opens, its replace and version steps
  // take the dialog's answers.
  void writeBlockAsked(const QJsonObject& response);
  void askWriteBlockFile();
  void giveWriteBlockAnswer(const char* prompt, const QString& answer);
  bool m_writeBlockByDialog = false;
  bool m_writeBlockFileChosen = false;
  QString m_writeBlockVersion;

  // Page setup in the sheet's panel (mitcad#5225, DrawingWorkspacePlot.cpp,
  // app/COMMANDS.md "2D drafting: page setup and plot styles"): the sheet's
  // plot settings as rows after Template (Page Setup with the file's page
  // setups, Plot Style Table with None first, Load… and Edit…, Plot with Plot
  // Styles, Plot Line Weights, Scale Line Weights, Display Plot Styles,
  // and in a drawing of named plot styles Current Plot Style); each change
  // one `drafting_page_setup`, `drafting_plot_style_table` or
  // `drafting_current_plot_style` command, run after the signal that asked
  // for it, its warning said in the status bar.
  void addPlotSettingsRows();
  void runPlotSettingsCommand(const QJsonObject& command);
  // The named plot styles a layer or new entities can take: the sheet's
  // named plot style table's, then the drawing's other names; empty in a
  // drawing of color-dependent plot styles.
  QStringList sheetPlotStyleNames() const;
  QString m_loggedPlotSettings;

  // Recover (mitcad#5229, DrawingWorkspaceRecover.cpp): a command line
  // response whose Recover finished asks for the file to be opened with
  // Recover (recoverRequested).
  void takeDraftRecover(const QJsonObject& response);

  // Open Reference (mitcad#5215, DrawingWorkspaceDraft.cpp): a command line
  // response whose Open Reference finished asks for its file
  // (openReferenceRequested).
  void takeDraftOpen(const QJsonObject& response);
  std::function<QStringList()> m_unsavedDrawingFiles;

  // Named views (mitcad#5226, DrawingWorkspaceViews.cpp): the window
  // shown given with each command line input (View's Save saves it); a
  // view restored by View or from the sheet panel's Named Views list shown
  // on its own space, the Model tab or its sheet, switching to it; the
  // Model tab's window written as the file's active view by the DXF
  // export.
  QJsonArray draftShownWindow() const;
  void restoreNamedView(const QString& name, int sheet, const QRectF& window);
  void addDraftViewsSection();
  QJsonValue draftActiveView() const;
  QString m_loggedDraftViews;

  // The drafting rows' look in the narrow panel (mitcad#5347,
  // DrawingWorkspacePlot.cpp): a labelled row put as the narrow form puts
  // it (UI conventions, "A narrow form"): its label above its control
  // where the label would take more than 45 % of the form or the control
  // would not show its value whole beside it; a value label that wraps
  // instead of being cut.
  void addFittedRow(const QString& label, QWidget* control);
  // A value the panel shows read only, as plain text (mitcad#5381): its
  // text indented by a field's text inset (fieldTextInset), so that it
  // lines up with the values of the fields and choices above and below.
  QLabel* panelValue(const QString& text) const;
  void alignWithFields(QLabel* value) const;
  int fieldTextInset() const;
  int panelFormWidth() const;
  void capFormLabels();
  // A section heading of the drafting sections (Layers, Named views,
  // Properties) that folds its rows as Drawing settings does: the rows
  // from `from` to the form's end, its state kept while the panel is
  // built again.
  QToolButton* foldingHeading(const QString& name, const QString& text, const QString& tip);
  void foldRows(QToolButton* heading, int from, bool* open);
  bool m_draftLayersOpen = true;
  bool m_draftViewsOpen = true;
  bool m_draftPropertiesOpen = true;

  // The drawing panel without a sideways scroll bar (mitcad#5543,
  // DrawingWorkspaceDefaults.cpp): the Layer Properties dialog (the full
  // layer list, `view` 0 or a viewport's), the Model tab's defaults with
  // nothing selected (what new entities take: the drawing's current
  // variables, set by drafting_set_variables), and the Properties
  // section's header (its type filter, Quick Select and Select Objects).
  void showDraftLayerProperties(int view);
  void addDraftDefaultsSection();
  void addDraftSelectionHeader(const QJsonObject& answer, std::optional<int> sheet);
  // Quick Select and Select Objects as a row of icon buttons.
  QWidget* draftSelectTools(const QString& name);
  bool m_draftDefaultsOpen = true;
  QString m_loggedDraftDefaults;

public:
  // The model space on a sheet (mitcad#5584, DrawingWorkspacePlotToSheet.cpp,
  // app/COMMANDS.md "2D drafting: the model space on a sheet"): Plot to
  // Sheet on the Model tab picks an area of the model space (Extents, the
  // default, two corners or a named view), the sheet (one of the drawing's, or a new one
  // of a size) and the scale; the sheet's tab then shows the view's frame
  // with the model in it following the pointer until a click places it
  // (`drafting_add_viewport`). Model Space View on a sheet takes the view's
  // frame by two corners, the model fitted into it, or at the scale chosen
  // the whole model in a frame of its size between the corners. Both run on the command line as commands of the
  // app's own (Plot to Sheet, Model Space View) with the drafting snaps,
  // their scale also in the panel; each is one undo step, and Esc changes
  // nothing.
  void startPlotToSheet();
  void startModelSpaceView();
  bool plotRunning() const { return m_plot.active; }

private:
  enum class PlotStep {
    Corner,
    OppositeCorner,
    NamedView,
    Sheet,
    SheetSize,
    Scale,
    Place,
    FrameCorner,
    FrameOpposite,
    // The point of the drafting picked on the Model tab that goes where
    // the click on the sheet is (mitcad#5816).
    BasePoint
  };
  struct PlotState {
    bool active = false;
    // Model Space View on a sheet (else Plot to Sheet).
    bool fromSheet = false;
    PlotStep step = PlotStep::Corner;
    // The step the Scale step goes back to.
    PlotStep afterScale = PlotStep::Place;
    // A first corner (the model space's, or the sheet's for a frame).
    std::optional<QPointF> first;
    // The area of the model space it shows (Model Space View: the model's
    // extents).
    QRectF window;
    bool areaChosen = false;
    // The panel's Area choice (mitcad#5593): the whole drawing (Extents,
    // the default) or an area picked on the Model tab; whether the area
    // taken is the extents.
    bool pickArea = false;
    bool areaIsExtents = false;
    // The sheet it goes on (its index), or a new one of `size`.
    int sheet = 0;
    bool newSheet = false;
    QString size = QStringLiteral("A3");
    // A new sheet added to show the view on while it is placed: taken back
    // (undone, while the undo stack is as it left it) before the view is
    // placed, the sheet and the view then one undo step, or when it ends
    // without one. The undo depth after it and the sheet shown before.
    int addedSheet = -1;
    int addedDepth = -1;
    int sheetBefore = 0;
    // The Model tab's view before Plot to Sheet's first step showed the
    // whole drawing (mitcad#5591), given back when it ends without a view
    // placed (Esc); none when the Model tab had not been shown yet.
    std::optional<QRectF> modelViewBefore;
    // "fit", "sheet" (the sheet's, followed as it changes, mitcad#6965), or
    // a ratio as viewportScaleText writes it; Plot to Sheet's Fit worked out
    // for the sheet chosen (`drafting_viewport_fit`).
    QString scale = QStringLiteral("fit");
    double fitScale = 0.0;
    QPointF fitPlace;
    // The pointer: on the sheet (sheet mm) or the Model tab (model units).
    std::optional<QPointF> pointer;
    bool pointerOnSheet = false;
    // The model space's curves in the area, drawn scaled in the frame.
    DraftingTiles tiles;
    double mmPerUnit = 1.0;
    // Base Point (mitcad#5816): the point of the model space (model
    // units) that goes where the sheet is clicked, instead of the view's
    // middle.
    std::optional<QPointF> basePoint;
  };
  void setUpPlotToSheet();
  // The command line's input while one runs, or the typed name that
  // starts one (draftInput hands it on); the response the line shows.
  bool plotTakes(const QJsonObject& input) const;
  QJsonObject plotInput(const QJsonObject& input);
  QJsonObject beginPlot(bool fromSheet);
  QJsonObject plotPoint(const QPointF& at);
  QJsonObject plotText(const QString& text);
  QJsonObject plotOption(const QString& id);
  QJsonObject plotPrompt(const QString& message = QString()) const;
  QJsonObject plotEnd(bool placed, const QString& message = QString());
  QJsonObject plotAreaChosen(const QRectF& window);
  QJsonObject plotUseSheet(int sheet);
  QJsonObject plotUseNewSheet(const QString& size);
  // No area picked (mitcad#5593): the whole drawing taken and placing
  // started on a sheet, when the user goes to a sheet's tab, clicks on a
  // sheet or chooses a sheet in the panel; the status line says so.
  QJsonObject plotWholeDrawingOn(int sheet);
  // The panel's Area set to Pick on the Model tab: the area asked again
  // there.
  QJsonObject plotPickArea();
  // A sheet's tab chosen while Plot to Sheet runs: the view goes on that
  // sheet (the whole drawing when no area is picked yet).
  void plotSheetShown();
  // A response given outside the command line's input, shown and logged
  // as plotInput logs its own.
  void plotShow(const QJsonObject& response);
  // The panel's line saying the step under way in plain words.
  QString plotStepText() const;
  bool takeBackAddedSheet();
  void fetchPlotTiles(const QRectF& window);
  bool setPlotScale(const QString& value);
  void fitPlot();
  bool plotFits() const { return m_plot.scale == QLatin1String("fit"); }
  // At the sheet's scale (mitcad#6965); its scale as words write it, a
  // ratio; and as the command that places the view takes it.
  bool plotAtSheetScale() const { return m_plot.scale == QLatin1String("sheet"); }
  QString plotScaleText() const;
  QJsonValue plotScaleJson() const;
  // Plot to Sheet's scale fitted into the sheet's free area, or chosen.
  double plotRatio() const;
  // Where the view would go now; none when nothing can be placed yet.
  std::optional<ViewportPlacement> plotPlacement() const;
  // The sheet's free area: the paper within its border.
  QRectF sheetFreeArea() const;
  std::optional<QRectF> modelSpaceExtents() const;
  QJsonObject placePlot(std::optional<QPointF> at);
  QJsonObject placeModelSpaceView(const QRectF& frame);
  void plotPointer(std::optional<QPointF> at, bool onSheet);
  void paintPlotPreview(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget,
                        bool onSheet) const;
  // A model space view as it will stand on the sheet: its drafting (none:
  // the frame alone) in the previews' color, clipped to its window, and its
  // frame dashed.
  void paintPlacedView(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget,
                       const DraftingTiles* tiles, const ViewportPlacement& placement, double mmPerUnit,
                       const QRectF& frame) const;
  void fillPlotPanel();
  void updatePlot();
  PlotState m_plot;

public:
  // Leaders and offsets between a sheet's views, and a model space view
  // placed by a point (mitcad#5816, DrawingWorkspaceViewLinks.cpp,
  // app/COMMANDS.md "Drawings: linked leaders, offsets and plots placed by
  // a point"): Linked Leader, View Offset, Place by Point and Edit Link,
  // commands of the app's own on the drafting command line, as Plot to
  // Sheet is. 1 Linked Leader, 2 View Offset, 3 Place by Point, 4 Edit
  // Link.
  void startLinkTool(int tool);

private:
  enum class LinkTool { None, Leader, Offset, PlaceByPoint, Edit };
  struct LinkState {
    LinkTool tool = LinkTool::None;
    int step = 0;
    // The points picked, as add_drawing_link takes them, and where they
    // are on the sheet.
    QJsonObject first;
    QJsonObject second;
    QPointF firstAt;
    QPointF secondAt;
    // View Offset's axis ("x" or "y").
    QString axis;
    // The distance there is now, as its space writes it: the default of a
    // step that asks for one (mitcad#6174).
    QString distance;
    // Edit Link's link and what it is ("leader" or "offset").
    int link = 0;
    QString linkType;
    // Place by Point's model space view and its point (model units).
    int view = 0;
    QPointF model;
  };
  bool linkTakes(const QJsonObject& input) const;
  QJsonObject linkInput(const QJsonObject& input);
  QJsonObject linkPrompt(const QString& message = QString()) const;
  QJsonObject linkPoint(const QPointF& at);
  QJsonObject linkText(const QString& text);
  QJsonObject linkOption(const QString& id);
  QJsonObject linkEnd(bool done, const QString& message = QString());
  QJsonObject linkFinish(const QString& text);
  // A link's point a click on the sheet gives: on a design view the point
  // its Line's clicks snap to (its pick), on a model space view the point
  // of its drafting nearest it (a block reference's too), elsewhere the
  // sheet's point; where it is on the sheet. None, with why, where a view
  // has nothing there to hold on to. `found` gets the model's answer on a
  // view: its snap's marks (`items`) or its object snap (`snap`).
  std::optional<QJsonObject> linkEndAt(const QPointF& at, QPointF* onSheet, QString* why,
                                       QJsonObject* found = nullptr);
  void linkPointer(std::optional<QPointF> at);
  void paintLinkPreview(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) const;
  // The model's `drawing_link_distance` for the offset being made or
  // changed (mitcad#6174): its distance as its space writes it, and a text
  // typed read there; empty, with why, when the model refuses.
  QJsonObject linkDistance(const QString* typed, QString* why) const;
  // A distance typed, in the offset's own measure; none, with why, for a
  // text that is none.
  std::optional<double> linkDistanceTyped(const QString& typed, QString* why) const;
  LinkState m_link;

  // The point a click would take while a link's point, Place by Point's or
  // Plot to Sheet's Base Point's target is chosen (mitcad#6174): on a view
  // the point linkEndAt gives there, asked for the newest pointer at most
  // once in the hover picks' interval (m_hoverTimer's) and never while a
  // job computes the model, the point before kept meanwhile; elsewhere the
  // pointer. The previews are drawn at it, with its snap's mark. Logs
  // "Drawing link target: <x>,<y> on view <n>" or "… at the pointer
  // <x>,<y>", with ", frame <x>,<y> to <x>,<y>" of the view it places.
  struct LinkTarget {
    std::optional<QPointF> pointer; // the pointer asked for last
    std::optional<QPointF> at;      // where a click there lands
    QString snap;                   // the drafting's object snap there
    bool marked = false;            // a design view's marks are shown
    QString logged;
  };
  // Whether such a point is chosen now, and whether a view's points hold it.
  bool linkTargets() const;
  bool linkSnapsOn(int view) const;
  void linkTargetMoved(std::optional<QPointF> pointer);
  void askLinkTarget();
  void setLinkTarget(const QPointF& at, int view, const QJsonObject& found);
  void dropLinkTarget();
  // The frame of the view placed there, sheet millimetres.
  std::optional<QRectF> linkTargetFrame() const;
  void paintLinkTarget(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) const;
  LinkTarget m_linkTarget;
  QTimer* m_linkTargetTimer = nullptr;
  bool m_linkTargetWaits = false;

  // Editing a model space viewport (mitcad#5584,
  // DrawingWorkspaceViewport.cpp): its panel's Scale (the same list,
  // `drafting_edit_viewport`), its frame's resize handles on the sheet
  // while it is selected (the window grows or shrinks about the model, the
  // scale kept; the frame moves as a view does), and a double-click inside
  // it entering the view: the wheel zooms and a drag pans the model in it
  // (`zoom`, `pan`), its frame highlighted, until Esc or a click outside.
  struct ModelSpaceViewport {
    int id = 0;
    ViewportPlacement placement;
    QRectF frame;
    double mmPerUnit = 1.0;
  };
  std::optional<ModelSpaceViewport> modelSpaceViewport(int id) const;
  int modelSpaceViewportAt(const QPointF& sheet) const;
  void fillModelSpaceViewPanel(int id, const QJsonObject& json);
  // `window`: the view's window as the edit answered it (model units).
  bool editViewport(int id, const QJsonObject& fields, QRectF* window = nullptr);
  bool viewportEvent(QEvent* event);
  void enterViewport(int id);
  void endInsideViewport(const QString& why);
  // The window the edit answered, when one was sent and taken.
  std::optional<QRectF> sendInsideViewport();
  // The Model tab showing a view's window fitted (mitcad#5814): a
  // double-click inside an entered view, its panel's Edit on the Model Tab.
  void showViewportOnModelTab(int id, const QString& how);
  void paintViewportEditing(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) const;
  // While inside a view: what the wheel and a drag have done so far, on
  // the sheet, drawn before it is sent.
  QTransform insideShown(int id) const;
  int m_insideViewport = 0;
  std::optional<QPointF> m_insidePanFrom;
  QPointF m_insidePanBy;
  double m_insideZoom = 1.0;
  QTimer* m_insideZoomTimer = nullptr;
  // A frame's handle dragged: the view, the handle, the frame as dragged.
  int m_frameDragView = 0;
  FrameHandle m_frameDragHandle = FrameHandle::None;
  QRectF m_frameDragged;
  bool m_frameCursor = false;
  // The model space view under the pointer (mitcad#5813): its frame,
  // hidden with Show Frame off, is drawn while it is there.
  int m_frameHoverView = 0;
  bool frameHidden(int id) const;

  // A new view's preview while it is placed (mitcad#5931,
  // DrawingWorkspaceViewPreview.cpp, app/COMMANDS.md "Previews of views
  // being placed"): for Base View, Flat Pattern View, Projected View,
  // Auxiliary View, Section View and Detail View, the command a click at
  // the pointer would run (placingViewPicks with the tool's options) asked
  // of the model's `drawing_view_preview` once for each key (the command
  // without its place, a projected view's side, an auxiliary view's side
  // of its edge, the zoom's step), first from the projection cache, then,
  // once the pointer has rested a moment, in a job of its own
  // (DocumentHost::queryInJob) that gives way to the window's work; the
  // answers kept for the tool (a few keys) and moved with the pointer by
  // the sheet, so that a move asks the model nothing. A newer key
  // the pointer rests on stops a job for another; a tool chosen, Esc, the
  // drawing closed or a new sheet answer (the model changed) drops them all
  // and stops the job, its projection in the kernel too (mitcad#8169).
  // Preview drawing views while placing off (Preferences › Display): none
  // asked, the sheet's quick boxes only. Logs "Drawing view
  // preview stopped after <n> ms", "Drawing view preview:
  // <describe>, from the cache" or "…, in <n> ms in a job", "Drawing view
  // preview waits for a job", "Drawing view preview not shown: <why>".
  void viewPreviewMoved();
  // The key and the command of the preview a click at the pointer would
  // want now; an empty command when it wants none.
  QString viewPreviewKey(const QJsonObject& command, const ToolPicks& picks) const;
  QJsonObject viewPreviewCommand(ToolPicks picks) const;
  void startViewPreviewJob(int generation);
  void viewPreviewDone(int generation, const QString& key, const QJsonObject& answer, const QString& error,
                       const QString& from);
  // Drops the answers and stops the job that asks for one (mitcad#8169).
  void dropViewPreviews();
  void stopViewPreviewJob();
  struct ViewPreviewEntry {
    std::optional<ViewPlacingPreview> preview; // none: the model refused it
    QString error;
  };
  QHash<QString, ViewPreviewEntry> m_viewPreviews;
  QString m_viewPreviewWanted;
  QJsonObject m_viewPreviewQuery;
  int m_viewPreviewGeneration = 0;
  bool m_viewPreviewRunning = false;
  QString m_viewPreviewRunningKey; // the key the job running was asked for
  // Preview drawing views while placing, as saved (ViewPreviewsNotifier).
  bool m_viewPreviewsOn = true;
  QTimer* m_viewPreviewTimer = nullptr;
  QElapsedTimer m_viewPreviewClock;

public:
  // Sketch Mode on the Model tab (mitcad#5926, DrawingWorkspaceRibbon.cpp):
  // the ribbon's Sketch Mode tab in the Drafting tab's place, its sketch
  // tools on the drawing's own entities and constraints. Off by default and
  // whenever the Model tab is left; on only while the model space is shown.
  // A command running ends as it starts or ends. Logs "Drafting Sketch
  // Mode: on" (off).
  bool draftSketchMode() const { return modelSpaceShown() && m_draftSketchMode; }
  void setDraftSketchMode(bool on);

private:
  bool m_draftSketchMode = false;

  // The Quick Select and Image Adjust dialogs (mitcad#5453,
  // DrawingWorkspaceSelectDialogs.cpp, app/COMMANDS.md "2D drafting: the
  // Quick Select and Image Adjust dialogs"): opened from the Drafting tab's
  // Quick Select…, the Properties section's buttons, the drawing area's
  // context menu, and by qselect (imageadjust, pdfadjust with images or PDF
  // underlays selected) typed with no command running; a dash before the
  // name (-qselect) runs the command line's steps. A command running ends
  // first.
public:
  void openDraftQuickSelect();
  // `pdf`: PDF Adjust on the selected PDF underlays; else Image Adjust on
  // the selected images. Says so in the status bar when none is selected.
  void openDraftImageAdjust(bool pdf);
  // Convert PDF… (mitcad#8119): the selected PDF underlay replaced by the
  // lines, polylines, fills and texts it shows, after a question that says
  // what is left out. Says so in the status bar when not one is selected or
  // there is nothing to convert.
  void convertDraftPdf();

  // Symbols of the Symbol Library (mitcad#6225, DrawingWorkspaceSymbols.cpp,
  // app/COMMANDS.md "The Symbol Library"), on the Model tab and on a
  // sheet's paper space. The window's part: the quick search opened at a
  // place on the screen, and the Export as Symbol card.
  struct SymbolHooks {
    std::function<void(const QPoint& global)> search;
    std::function<void()> exportSelection;
  };
  void setSymbolHooks(SymbolHooks hooks);
  // The command line's Add Symbol (SY), whose Symbol step opens the search.
  void searchSymbol();
  // Gives a symbol (`mitcad:el-lamp`) to that step, or to a new Add Symbol;
  // it then follows the pointer. Logs "Drafting symbol on the pointer: …".
  void placeSymbol(const QString& key);
  // The search closed without a choice: the waiting Add Symbol ends.
  void cancelSymbolSearch();
  // The selected entities as `symbol.add` and `symbol_selection` take them
  // (`drawing`, `sheet`, `handles`); empty when none is.
  QJsonObject symbolSelection() const;
  // Those placed from a library, as `symbol_origin` lists them.
  QJsonArray selectedSymbols() const;
  // Update from Library on them, one undo step.
  void updateSymbols();
  // Export as Symbol's base point: marked at `base`, every click gives
  // another (`picked`) with the drafting snaps, until endSymbolBase or Esc
  // (`ended`).
  void pickSymbolBase(QPointF base, std::function<void(QPointF)> picked, std::function<void()> ended);
  bool endSymbolBase();

private:
  void symbolAsked(const QJsonObject& response);
  QJsonArray selectedDraftHandles() const;
  // Export as Symbol… and Update from Library for the selection, with
  // their texts for the menu's log.
  void addSymbolActions(QMenu& menu, QStringList& entries);
  void markSymbolBase(std::optional<QPointF> base);
  bool giveSymbolBase(QPointF at);
  SymbolHooks m_symbolHooks;
  // The running Add Symbol has its symbol, or its search is open.
  bool m_symbolGiven = false;
  bool m_symbolWaits = false;
  std::function<void(QPointF)> m_symbolBasePicked;
  std::function<void()> m_symbolBaseEnded;

private:
  void setUpDraftDialogs();
  // The command line's text opening a dialog: the response shown (the
  // dialog opens next), empty for an input the model takes.
  QJsonObject draftDialogInput(const QJsonObject& input);
  // The drawing area's menu at `at` (its own coordinates): Quick Select…,
  // Image Adjust… and PDF Adjust… for the selection.
  void draftContextMenu(const QPoint& at);
  // The selected entities of the space shown of the kind (`IMAGE`,
  // `PDFUNDERLAY`) and the first one's values (`drafting_images`' placed).
  QJsonArray draftSelectedOfKind(const QString& dxfType, QJsonObject* first) const;
  // The Properties section's Image Adjust… and PDF Adjust… for a selection
  // that holds images or PDF underlays (`drafting_properties`' types).
  void addDraftAdjustButtons(const QJsonObject& answer);
  // The space shown: a sheet's paper space, or none for the model space.
  std::optional<int> draftDialogSheet() const;
  int draftUndoDepth() const;
  // Image Adjust's session: the steps its previews made since `depth`,
  // merged into one at OK and taken back at Cancel.
  struct ImageAdjustSession {
    QJsonArray handles;
    bool pdf = false;
    std::optional<int> sheet;
    int depth = -1;
    QJsonObject applied;
    QJsonObject pending;
  };
  void previewImageAdjust();
  void endImageAdjust(bool keep);
  std::optional<ImageAdjustSession> m_imageAdjust;
  QTimer* m_imageAdjustTimer = nullptr;

  // The editing overlays of an open drawing sketch (mitcad#5832,
  // DrawingWorkspaceSketch.cpp, DrawingSketchOverlay.hpp, app/COMMANDS.md
  // "Drawing sketches: editing overlays on the sheet"): the open sketch's
  // `drawing_sketch` answer, read again whenever the sheet is shown, drawn
  // over the sheet (its dimmed and free curves, its constraint marks and
  // dimension values, its points as handles), never plotted. With no tool
  // running a free point's handle is dragged (`move`), a click on a mark
  // picks it and Delete deletes it, and a double-click on a dimension's
  // value edits it in place (`set_value`), all through
  // `edit_drawing_sketch`; a tool running takes the clicks as before.
  void setUpSketchOverlay();
  void refreshSketchOverlay();
  void paintSketchOverlay(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) const;
  bool sketchOverlayPress(QPointF at);
  bool sketchOverlayMove(QPointF at);
  bool sketchOverlayRelease(QPointF at);
  bool sketchOverlayDoubleClick(QPointF at);
  bool sketchOverlayKey(int key);
  // Whether the overlays take the sheet's mouse: a sketch open on the
  // sheet shown, no tool running, the sheet (not the Model tab) shown.
  bool sketchOverlayActive() const;
  bool editOpenSketch(const QJsonArray& edits);
  DrawingSketchOverlay m_sketchOverlay;
  mutable QVector<DraftConstraintHit> m_sketchMarkHits;
  mutable QVector<DrawingSketchHandleHit> m_sketchHandleHits;
  QString m_sketchMarkPicked;
  QString m_sketchMarkHovered;
  QString m_sketchHandleHovered;
  // The point being dragged and where the pointer is (widget).
  QString m_sketchDragged;
  QPointF m_sketchDragAt;
  bool m_sketchDragMoved = false;
  mutable QString m_loggedSketchMarks;
  mutable QString m_loggedSketchOverlay;
  mutable QString m_loggedSketchPlaces;
  // A dragged point follows the pointer live (mitcad#5837,
  // DrawingWorkspaceSketch.cpp): each move of the pointer sends a `move`
  // edit, so the sketch is solved and drawn as it goes; the release merges
  // the drag's edits into one undo step from the depth it began at, and
  // Esc takes them back. `dragSketchPointTo` sends one, `endSketchDrag`
  // ends the drag, keeping its edits or not.
  void dragSketchPointTo(QPointF at);
  void endSketchDrag(bool keep);
  int m_sketchDragDepth = -1;
  QPointF m_sketchDragSent;
  int m_sketchDragSteps = 0;
  // The Design sketch editor on the sheet (mitcad#5845, setSketchEditor):
  // whether it is open, what paints its overlay, and the column of its
  // Sketch Palette beside the sheet.
  bool m_sketchEditorOpen = false;
  std::function<void(QPainter&)> m_sketchEditorPaint;
  // The drawing sketch open in this window (mitcad#6820): each window has
  // its own. The workspace's code reads it by these, which stand before
  // DrawingTools.hpp's functions of the same names; those hold what the
  // tools' definitions read, given to them by toolCommand, which asks a
  // tool for its model command.
  const SketchSession& activeSketch() const { return m_openSketch; }
  void setActiveSketch(const SketchSession& session) { m_openSketch = session; }
  QJsonObject toolCommand(const DrawingToolDef& tool, const ToolPicks& picks,
                          const QHash<QString, QString>& options) const;
  SketchSession m_openSketch;
  QWidget* m_sketchPaletteColumn = nullptr;
};

// The sheet templates a drawing can take (the model's `drawing_templates`
// with the design's project), then the simple title block.
QList<TemplateChoice> availableTemplates(const DocumentHost& host);

} // namespace drawings
} // namespace mitcad
