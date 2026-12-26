// SPDX-License-Identifier: MIT
#pragma once

#include <QFrame>
#include <QHash>
#include <QIcon>
#include <QListWidget>
#include <QPointer>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QTimer>

#include <memory>
#include <vector>

#include "../framework/NoticeLevel.hpp"

class QEvent;
class QJsonObject;

class QKeyEvent;
class QLabel;
class QMenu;
class QMouseEvent;
class QResizeEvent;

namespace mitcad::sketch {

class SketchController;
struct ConstraintData;
struct CurveData;
struct DimensionData;
struct PointData;
class SketchModel;

// Sketch mode's list in the timeline's place: the edited sketch's work
// steps (mitcad#1750, the `sketch` query's `steps`), one cell per use of
// a tool (Project, Line, Rectangle, Sketch Fillet, a constraint, a
// dimension, Paste, an inserted drawing, …) in the order they were made,
// left to right and wrapping onto the next line. A cell shows the tool's
// icon only, at the timeline's icon size, with a count badge when the step
// made several items. An item no recorded step holds (a design saved
// before steps were recorded, an import) is a step of its own. The cells
// are not a history: no marker, nothing rolled back or hidden (as
// mitcad#1492's list of items before it).
//
// The pointer over a cell opens its hover list over the window, above
// every floating card (mitcad#1763: the message band's card lay over its
// lower rows), right above its cell and over the whole cell, so that the
// pointer goes straight up into it, over the Browser or any other panel of
// the window when the cell is beneath it (mitcad#5801, GitHub
// mitcad/Mitcad#1820); below the cell when the window and the screen have
// no room above it, moved in from their edges, and as wide and high as
// they have room for (the rows then scroll). The pointer resting in the
// short gap between the cell and its list keeps the list, also longer than
// the list's wait, and a cell it crosses there does not take over; off
// that path the list goes after its wait, and the pointer on another cell
// opens that cell's. In a window of the timeline's own (Timeline in
// Separate Window), and with native glass, the list is a tool window over
// it. It shows the step's name (the cell's tooltip) and below it the items
// the step made, one row
// each with its icon and its kind in words ("Line", "Point",
// "Coincident"). A row under the pointer highlights its item in the view;
// a click on a row selects it (Ctrl or Shift adds or takes it out). A
// click on a cell selects all its items in place of the selection (Ctrl or
// Shift adds them, or takes them out when all are in it), and the view's
// selection marks the cells of what it holds; Delete deletes the
// selection as the sketch's Delete does; a double-click on a dimension's
// step opens its value editor in the view. A constraint or dimension in
// conflict carries the error badge, one that follows from the others
// (redundant) and a curve or point a warning of the sketch is about the
// warning badge, an inactive one the geometry does not meet and a
// redundant one that still takes freedom away (mitcad#1992) the
// information badge, as the Sketch Palette tells them; the worst of a
// step's items is its cell's badge, and the hover list shows each on its
// item's row. A selected cell is drawn as the timeline draws one (a tint
// of the accent colour and its ring) with its icon in its own colours, a
// step whose items are all inactive with its icon in the disabled colours,
// and an inactive item's row so too (mitcad#1763). While Show constraints
// hides the constraints, a step of one constraint and a constraint's row
// reveal that constraint's symbol in the view (mitcad#3647,
// SketchController::setStepHover), and their context menu has Delete for
// that constraint alone. Texts follow
// docs/ui-conventions.md: no ids, names or coordinates.
//
// For UI tests it logs "Sketch steps: s1 project x8, s2 rectangle x12
// [error], p5 point" when the steps change (a recorded step with its id,
// kind and item count; an item alone with its id and kind), "Sketch step
// s2 at x,y" and "Sketch step s2 icon at x,y wxh" for each cell in sight,
// after "Sketch steps bar at x,y wxh" (the card or docked panel it is in,
// mitcad#1760), when the places change, "Sketch steps selected: s2" (or none) when the marks change,
// "Sketch step s2 drawn: selected, icon normal" (or "dimmed, icon
// disabled", "selected, dimmed, icon disabled") when a cell is painted
// otherwise than before and is not a plain one (mitcad#1763; in a window
// that is never painted, Windows session 0, when its state changes,
// mitcad#1787), "Sketch step s1 clicked",
// and for the hover list "Sketch step s1 hover list: Project: c2 line,
// p3 point", where it is ("Sketch step s1 hover list at x,y wxh, above its
// cell at x,y wxh, within x,y wxh": the list, "below" where it is below,
// its cell and the room it may take, in the window's coordinates;
// "Sketch step s1 hover list gap at x,y" in the middle of the gap between
// the cell and the list, straight over the cell's middle, and "Sketch
// step s1 hover list entry at x,y" just inside the list's edge there,
// mitcad#5801), "Sketch step item c2 at x,y" for its rows, "Sketch step item
// c2 hovered" (or none), "Sketch step item c2 clicked" and "Sketch step
// hover list closed"; "Sketch step s3 menu: Delete" and "Sketch step item
// k8 menu: Delete" for the menus.
//
// A preview (mitcad#5214, Preferences › Display › Sketch steps: Above the
// timeline) lists the steps of a sketch that is not edited, read from its
// `sketch` query (showPreview), for reading only: the same cells, icons,
// badges and counts, the step's name as the cell's tooltip, no hover list,
// no selection, and a click, a double-click, a key or a context menu does
// nothing (a click logs "Sketch preview step s2 clicked: nothing"). The
// pointer over a cell asks for its curves and points to be marked in the
// view (previewHovered). Its log lines say "Sketch preview step" where the
// edited sketch's say "Sketch step": "Sketch preview steps: s1 add_line
// x4, …", "Sketch preview steps bar at …", "Sketch preview step s1 at
// x,y", "Sketch preview step hovered: s1" (or none).
class SketchItemList : public QListWidget {
  Q_OBJECT

public:
  // Editing: the edited sketch's steps, following the controller. Preview:
  // another sketch's, from showPreview.
  enum class Mode { Editing, Preview };
  explicit SketchItemList(SketchController& controller, QWidget* parent = nullptr, Mode mode = Mode::Editing);
  ~SketchItemList() override;

  // A preview's sketch and its `sketch` query; false when the model does
  // not read it or it has no steps or items (the cells are then empty).
  bool showPreview(const QString& sketch, const QJsonObject& sketchData);
  void clearPreview();
  QString previewSketch() const { return m_previewSketch; }

signals:
  // The pointer over a preview's cell: the sketch, the curves and the
  // points of its step (all empty when it left the cells).
  void previewHovered(const QString& sketch, const QStringList& curves, const QStringList& points);

public:

  // A row of cells high; a taller place keeps its rows in its middle.
  QSize sizeHint() const override;
  QSize minimumSizeHint() const override;

  // The cells again from the sketch (its `changed`), and their marks from
  // the view's selection and conflicts.
  void rebuild();
  void showSelection();
  // Logs where the cells in sight are, when that changed.
  void logPlaces();

protected:
  void mousePressEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void mouseDoubleClickEvent(QMouseEvent* event) override;
  // A pattern's step: Edit Pattern and Free Pattern (mitcad#2089); an
  // Equal Spacing step: Edit Equal Spacing (mitcad#2099).
  void contextMenuEvent(QContextMenuEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void changeEvent(QEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;
  bool viewportEvent(QEvent* event) override;
  // The hover list's own events (its frame and its rows).
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // An item as its row in the hover list shows and logs it.
  struct ItemRow {
    QString id;
    QString icon;
    QString text;
    QString logged; // "c3 line construction"
    NoticeLevel level = NoticeLevel::Hint;
    QString why; // the level's words
    bool dimmed = false;
  };
  // A cell: a step with its items.
  struct Cell {
    QString key;  // the step's id ("s2"), or its item's for one alone
    QString kind; // the step's kind; empty for an item alone
    QString name; // what the tooltip names it
    QString icon;
    // Its items' ids, every one the sketch has, in the step's order.
    QStringList ids;
    // Their rows, made with the cell for a step of at most kRowsAtOnce
    // items; for a larger one empty, made by rowsOf when its hover list
    // shows them (mitcad#5495: a drawing's step of 50192 items made each
    // row's words at each entry into sketch mode).
    std::vector<ItemRow> items;
    // Of a large step's items, those it changed that another step made
    // (their rows say so), for rowsOf.
    QStringList changed;
    NoticeLevel level = NoticeLevel::Hint;
    QString why;
    bool dimmed = false;
    QString logged; // "s2 rectangle x12"
  };
  // `origin`: the sketch's origin point (SketchModel::originPoint), looked
  // up once for all the rows: the lookup goes through every point
  // (mitcad#4966).
  ItemRow pointRow(const PointData& point, const QString& origin) const;
  ItemRow curveRow(const CurveData& curve) const;
  ItemRow constraintRow(const ConstraintData& constraint) const;
  ItemRow dimensionRow(const DimensionData& dimension) const;
  // The row of an id of the sketch; false for one it lacks.
  bool itemRow(const QString& id, const QString& origin, ItemRow& row) const;
  // Whether the sketch has `id`, and whether its row is dimmed (an
  // inactive constraint or dimension), without the row's words
  // (mitcad#5495).
  bool hasItem(const QString& id, bool& dimmed) const;
  // The cell's rows: its own, or made now from its ids for a large step.
  std::vector<ItemRow> rowsOf(const Cell& cell) const;
  // The tool's name and icon for a step of `kind` made of `items`.
  void describeStep(const QString& kind, Cell& cell) const;
  // The level a row is marked with: an error for a conflict, a warning
  // for a redundant item or one a warning is about, information for an
  // unmet inactive one or one redundant only in part; a hint for none. `why` gets the words for it.
  NoticeLevel markOf(const QString& id, QString& why) const;
  // An icon with the level's badge over its top right corner and, above
  // one, the count of items over its bottom right corner; `dimmed`: the
  // icon in its disabled colours, the badge and the count not (an inactive
  // item, a step of inactive ones).
  QIcon badgedIcon(const QString& name, NoticeLevel level, int count, const QSize& size, bool dimmed) const;
  // Logs how the delegate painted the cell of `key`, when that changed.
  void logLook(const QString& key, const QString& look);
  // In a window Qt never exposes, which never paints (Windows session 0,
  // mitcad#1787): logs each cell's look from its state as the delegate
  // would draw it. Nothing in an exposed window, where the delegate logs.
  void logUnpaintedLooks();
  // The steps as the model lists them; one per item for a model that
  // lists none.
  std::vector<Cell> cells() const;
  const Cell* cellOf(const QString& key) const;
  // Logs a place once the list has laid out its cells.
  void schedulePlaces();
  // The model the cells are of (the controller's, or a preview's), whether
  // there is one to show, and the log lines' word for a cell
  // (mitcad#5214).
  const SketchModel& shownModel() const;
  bool showing() const;
  QString word() const;
  // A preview's cell under the pointer (empty: none), told when it changed.
  void hoverPreviewStep(const QString& key);

  // The hover list.
  void showHoverList(const QString& key, const QRect& cellRect);
  // The frame of the hover list in the window the cells are in, made (or
  // made again for another window) when needed (mitcad#5801).
  void makeHoverFrame();
  // Its rows (rowsOf) in the hover list; returns them, empty without the
  // list.
  std::vector<ItemRow> fillHoverList(const Cell& cell);
  void placeHoverList(const QRect& cellRect);
  void hideHoverList();
  void hideHoverListLater();
  // The pointer moved anywhere in the application while the hover list is
  // open (on the screen): off the cell, the list and the gap between them,
  // the list's wait starts (mitcad#5801).
  void pointerMoved(const QPoint& global);
  // Whether a place on the screen is in the gap between the hover list's
  // cell and the list, as wide as the cell.
  bool onHoverPath(const QPoint& global) const;
  void hoverRow(const QString& id);
  void logRowPlaces();
  // The step list's reveal of a hidden constraint (mitcad#3647): the
  // constraint of the row under the pointer, else of a step of one
  // constraint whose cell or hover list the pointer is on, handed to
  // SketchController::setStepHover (and highlighted in the view as a row
  // is); nothing for a step of several items as a whole.
  void updateStepReveal();
  // The sketch's Delete for the constraint alone, added to `menu` (its
  // words to `entries`, for the log).
  void addDeleteAction(QMenu& menu, const QString& constraint, QStringList& entries);

  SketchController& m_c;
  Mode m_mode = Mode::Editing;
  std::unique_ptr<SketchModel> m_previewModel;
  QString m_previewSketch;
  QString m_previewHovered;
  bool m_marking = false; // the cells' selection set from the view's
  // What the cells show (a line per cell), the conflicts their badges are
  // of, and whether they were made: a reload that changes neither keeps
  // them.
  bool m_built = false;
  std::vector<Cell> m_cells;
  QStringList m_shown;
  QStringList m_shownConflicts;
  QString m_loggedSteps;
  QString m_loggedPlaces;
  QString m_loggedSelection;
  QHash<QString, QString> m_loggedLooks; // logLook's, by the cell's key

  QPointer<QFrame> m_hover;
  QLabel* m_hoverTitle = nullptr;
  QListWidget* m_hoverRows = nullptr;
  QString m_hoverKey;   // the step it shows
  QRect m_hoverCell;    // where its cell is, in the list's viewport
  QString m_hoveredRow; // the item its row under the pointer highlights
  QString m_cellHighlight; // the constraint a step of one highlights (mitcad#3647)
  QString m_loggedRowPlaces;
  bool m_inCell = false;
  bool m_inHoverList = false;
  QTimer m_hideTimer;
  // mitcad#5801: the window the hover list's frame was made for, the
  // list's cell and the gap between them (on the screen), the pointer's
  // last place while the list is open, the watch that hears it, and the
  // place last logged.
  QPointer<QWidget> m_hoverHost;
  QRect m_hoverCellOnScreen;
  QRect m_hoverPath;
  QPoint m_pointer;
  bool m_pointerKnown = false;
  QObject* m_pointerWatch = nullptr;
  QString m_loggedHoverPlace;
};

// A curve's kind and flags in words, as the step list's rows name it
// ("Line", "Line (projected)", "Arc (construction)"); `projected` says
// whether it reads as projected (the pick list of sketch editing,
// mitcad#2957, passes projectedCurve()). No ids or coordinates.
QString curveWords(const CurveData& curve, bool projected);

// A point's place and flags in words for the pick list of sketch editing
// (mitcad#3182): "Line end", "Circle center", "Point (projected)",
// "Origin"; `projected` as projectedPoint() says. No ids or coordinates.
QString pointWords(const SketchModel& model, const PointData& point, bool projected);

} // namespace mitcad::sketch
