// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <utility>

#include <QHash>
#include <QJsonArray>
#include <QList>
#include <QPersistentModelIndex>
#include <QPoint>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QWidget>

#include "projects/ProjectRowDrag.hpp"

class QKeyEvent;
class QMouseEvent;
class QPushButton;
class QStyledItemDelegate;
class QTimer;
class QTreeWidget;
class QTreeWidgetItem;

namespace mitcad::drawings {

// The Drawing workspace's Drawings card (mitcad#1990, app/COMMANDS.md
// "The Drawings card"): in place of the model's Browser while a drawing
// takes the view, a list of the design's drawings and cut sheets (the
// `drawings` query's rows, a component's drawing named with its component),
// each drawing with its sheets as rows under it; the open drawing in bold,
// the sheet shown selected. A click on a drawing opens it, on a sheet
// shows that sheet (opening its drawing first); a right-click on a drawing
// has the drawing's actions of the Browser's row (Open, Rename, Delete,
// Create Drawing…), Rename editing the name in the list; on a sheet, the
// sheet tab's menu (Rename…, Delete Sheet, Edit Title Block, Save as
// Template…) and Add Sheet, for that sheet alone (mitcad#3129). Logs
// "Drawings card sheet menu: Drawing1/Sheet2". "+ Drawing" under the
// list runs Create Drawing. Logs, in the window's coordinates and when
// they change: "Drawings card Drawing1 at x,y", "Drawings card
// Drawing1/Sheet1 at x,y", "Drawings card add at x,y", and the rows as
// "Drawings card: Drawing1 (open, sheet 2 of 2) | Drawing2".
//
// Under each sheet (mitcad#2620, the `drawings` query's `contents`): its
// Frame and its Title Block (gray when the sheet's template leaves them
// out; a click is Edit Title Block, whose Frame and Title block options
// draw them or not), then its views, a view's projected, section and
// detail views under it, each view with its annotations (dimensions and
// the rest) under it. The rows are the Browser's (its delegate): a view or
// an annotation has the Show eye, which hides it on the sheet or shows it
// again (one undo step), and a hidden one is gray, an annotation of a
// hidden view too. A click on a view or an annotation selects it on the
// sheet (its drawing opened, its sheet shown first) and shows its panel;
// the selection on the sheet selects its row in turn (showSelection). A
// right-click on one has Hide or Show, a projected view's Convert to Base
// View and a base view's Convert to Projected View… before it (mitcad#6966);
// on the frame or the title block, Edit Title Block. Logs the open sheet's
// rows when they change, as
// "Drawings card sheet 1: Frame | Title Block | Base View 1 [Dimension 3]
// | Section View 2 (A-A) (hidden)", "Drawings card Drawing1/Sheet1 › Base
// View 1 at x,y" for the rows in sight, "Drawings card eye click Base
// View 1" and "Drawings card selected Base View 1" (or "the sheet"), and
// "Drawings card tooltip: Base View 1" when a row's tooltip is asked for.
//
// A view's parametric sketches (mitcad#5811) are rows under it after its
// annotations, by their names: a double-click (or the right-click menu's
// Edit Sketch) opens one for editing on the sheet, its eye leaves it off
// the sheet or draws it again; logged in the sheet's rows as "Base View 1
// [Dimension 3] {Sketch1, Sketch2 (hidden)}" and "Drawings card edit
// sketch Sketch1". A click selects its view on the sheet, which cannot
// select a sketch; the card keeps the sketch's row selected, so that Delete
// is for the sketch and not for its view (mitcad#8160).
//
// Views move to another sheet of their drawing (mitcad#6961): a view's row,
// or several chosen with Ctrl+click and Shift+click, dragged onto another
// sheet's row (or a row under it), that sheet's row highlighted meanwhile,
// Esc ending the drag; or the right-click menu's Move to Sheet. Logs
// "Drawings card dragging Base View 1", "Drawings card drag over
// Drawing1/Sheet2" (or "over no sheet") and "Drawings card drop: Base View
// 1 to Drawing1/Sheet2" (or "nowhere"). A view whose parent is on another
// sheet has its row under its sheet's, the parent's sheet in its tooltip.
//
// After its views a sheet's own items (mitcad#7451, the query's `items`):
// its texts, surface finish symbols and custom tables, its drawn lines,
// arcs, circles, rectangles and hatches, and the dimensions of those, by
// kind and number ("Text 4", "Rectangle 9"); no eye, as the sheet cannot
// hide them. What is drawn in a view (its lines, texts and hatches) has
// such rows under the view's, after its annotations. Ctrl+click and
// Shift+click (from the row chosen last) select several rows of views,
// annotations, sketches and sheet items, on the sheet too when they are the
// sheet shown's (not the sketches), so that its panel edits them together.
// Delete (Backspace too, as on the sheet) and the right-click menu's Delete
// delete the selected rows' items in one undo step, but never the sketch
// open in the sketch editor (mitcad#8160). Logs "Drawings card chose D1 sheet 1: Text 4,
// Line 3" for several, "Drawings card selected Text 4, Line 3" and
// "Drawings card delete Text 4, Line 3".
class DrawingsPanel : public QWidget {
  Q_OBJECT

public:
  // Views by their ids in the drawing.
  using ViewIds = QList<int>;
  // Annotations and a sheet's own items, by theirs.
  using AnnotationIds = QList<int>;
  // Views' parametric sketches, each by its view's id and its own.
  using SketchIds = QList<std::pair<int, int>>;
  struct Hooks {
    // Opens a drawing ("D1") over the view; false when the one open stays
    // (its title block is edited on, mitcad#6418).
    std::function<bool(const QString& drawing)> open;
    // Shows a sheet (0-based) of the drawing open.
    std::function<void(int sheet)> showSheet;
    // Create Drawing (the command file.create_drawing's run).
    std::function<void()> create;
    // A drawing's row's right-click menu at a global point (`component`:
    // the drawing's component's id, "C0" for the root's): `rename` starts
    // the edit of its name in the list.
    std::function<void(const QString& drawing, const QString& component, const QString& name, const QPoint& at,
                       const std::function<void()>& rename)>
        menu;
    // A drawing renamed in the list.
    std::function<void(const QString& drawing, const QString& name)> rename;
    // A view (`view`) or an annotation (`annotation`) of a sheet of the
    // drawing open chosen: selected on the sheet (mitcad#2620).
    std::function<void(int sheet, int view, int annotation)> select;
    // Several rows chosen with Ctrl or Shift: these views and annotations
    // selected on the sheet, which is the one shown, and nothing else
    // (mitcad#7451).
    std::function<void(int sheet, const ViewIds& views, const AnnotationIds& annotations)> selectSeveral;
    // Views, annotations and views' sketches (mitcad#8160) of a drawing
    // (`name`: its name), open or not, deleted in one undo step; a view made
    // from another one of them is left out, as it goes with that one
    // (mitcad#7451).
    std::function<void(const QString& drawing, const QString& name, const ViewIds& views,
                       const AnnotationIds& annotations, const SketchIds& sketches)>
        deleteItems;
    // The frame's or the title block's row chosen: Edit Title Block on
    // that sheet of the drawing open.
    std::function<void(int sheet)> editTitleBlock;
    // A view's or an annotation's eye: hidden on its sheet, or shown again.
    std::function<void(const QString& drawing, int view, int annotation, bool hidden)> hide;
    // A view's Convert to Base View (`to` "base") or Convert to Projected
    // View… ("projected", its parent then clicked on the sheet), mitcad#6966.
    std::function<void(const QString& drawing, int sheet, int view, const QString& to)> convert;
    // A sheet's row's right-click menu at a global point (mitcad#3129):
    // the sheet tab's menu and Add Sheet, for the sheet (0-based) of the
    // drawing, open or not.
    std::function<void(const QString& drawing, int sheet, const QPoint& at)> sheetMenu;
    // A view's parametric sketch (mitcad#5811): its row double-clicked or
    // its menu's Edit Sketch, to edit it on the sheet; its eye, drawn on
    // the sheet or not (one undo step).
    std::function<void(const QString& drawing, int sheet, int view, int sketch)> editSketch;
    std::function<void(const QString& drawing, int view, int sketch, bool hidden)> hideSketch;
    // Whether it is the one open in the sketch editor, which is not deleted
    // (mitcad#8160).
    std::function<bool(const QString& drawing, int view, int sketch)> sketchOpen;
    // Views of a drawing, open or not, moved to its sheet `sheet` (from 0;
    // mitcad#6961).
    std::function<void(const QString& drawing, const ViewIds& views, int sheet)> moveViews;
  };

  explicit DrawingsPanel(Hooks hooks, QWidget* parent = nullptr);

  // The design's drawings (the `drawings` query's rows), the drawing open
  // (empty: none) and its sheet shown.
  void setDrawings(const QJsonArray& drawings, const QString& open, int sheet);
  // The selection on the sheet shown (mitcad#2620): the rows of the views
  // and annotations selected (none: the sheet's row), the rows above them
  // unfolded.
  void showSelection(const QList<int>& views, const QList<int>& annotations);
  // The height its rows and its button ask for, for the card.
  int contentHeight() const;
  // As narrow as it may be (mitcad#2620): the Docked layout's column takes
  // its width from the Browser beside it, not from the list's rows.
  QSize sizeHint() const override;
  // Logs the places of the rows in sight and of the button, when they
  // changed.
  void logPlaces();

signals:
  void contentHeightChanged();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // SheetItem: a sheet's own item, or one drawn in a view (mitcad#7451).
  enum class Kind { Drawing, Sheet, Frame, TitleBlock, View, Annotation, Sketch, SheetItem };

  // A row's drawing, its sheet (-1: the drawing's own row), its kind, and
  // the view's or the annotation's id (0 for other rows).
  static QString drawingOf(const QTreeWidgetItem* item);
  static int sheetOf(const QTreeWidgetItem* item);
  static Kind kindOf(const QTreeWidgetItem* item);
  static int viewOf(const QTreeWidgetItem* item);
  static int annotationOf(const QTreeWidgetItem* item);
  // The annotations a row stands for: a drawn rectangle's four sides, else
  // its own alone; none for other rows.
  static QList<int> annotationsOf(const QTreeWidgetItem* item);
  // Whether a row of that kind is selected with others and deleted: a view,
  // an annotation, a view's sketch or a sheet's own item.
  static bool isItemKind(Kind kind);
  // A sketch's row's sketch id (mitcad#5811; 0 for other rows).
  static int sketchOf(const QTreeWidgetItem* item);
  // Whether it is the row of the sketch open in the sketch editor.
  bool isOpenSketch(const QTreeWidgetItem* item) const;
  // A row's key for its folding kept across the rebuilds ("D1/0/v2").
  static QString keyOf(const QTreeWidgetItem* item);
  // A row's key for the selection with Shift kept across the rebuilds
  // (mitcad#7451), of every kind of row.
  static QString rowKeyOf(const QTreeWidgetItem* item);
  // The sheet's rows under its row (mitcad#2620); the open sheet's logged.
  void addContents(QTreeWidgetItem* sheetRow, const QJsonObject& sheet, bool shown, QStringList& logged);
  // The rows of a sheet's own items, or of what is drawn in a view, under
  // the sheet's or the view's row `owner` (mitcad#7451), gray when the view
  // is hidden; their names.
  static QStringList addSheetItems(QTreeWidgetItem* owner, const QJsonArray& items, bool hidden);
  // The rows under a row, it first, or every row (nullptr), in the list's
  // order.
  QList<QTreeWidgetItem*> rowsFrom(QTreeWidgetItem* top) const;
  // The open drawing's sheet shown's rows to be selected: those of the
  // selection on the sheet, and of the sketches chosen with it.
  QList<QTreeWidgetItem*> rowsToSelect() const;
  // The sheet shown's row of the open drawing.
  QTreeWidgetItem* shownSheetRow() const;
  void chosen(QTreeWidgetItem* item);
  // A view's, an annotation's, a sketch's or a sheet item's row clicked with
  // Ctrl or Shift: the selected rows' items selected on the sheet shown.
  void chosenWith(QTreeWidgetItem* item);
  // An item's row clicked with Shift: the rows in sight from the one chosen
  // last to it selected, in place of those the Shift+click before took;
  // what was chosen with Ctrl stays.
  void selectRange(QTreeWidgetItem* to);
  // What deletes those rows' items, after the event: their ids are read
  // now, as the rows may be made anew while a menu is open.
  // The sketch open in the sketch editor is left out (mitcad#8160).
  std::function<void()> deletionOf(const QList<QTreeWidgetItem*>& selected);
  void contextMenu(const QPoint& at);
  // A view's or an annotation's eye clicked: hidden, or shown again.
  void eyeClicked(QTreeWidgetItem* item);
  // A sketch's row: Edit Sketch (mitcad#5811).
  void editSketch(QTreeWidgetItem* item);
  QRect eyeRect(QTreeWidgetItem* item) const;
  void logSelected(const QList<QTreeWidgetItem*>& rows);
  // The row selected alone.
  void makeCurrent(QTreeWidgetItem* item);
  // These rows selected and nothing else, the rows above them unfolded.
  void selectRows(const QList<QTreeWidgetItem*>& rows);
  // Whether the list's selection already is these rows of the sheet shown,
  // besides rows of other sheets chosen to be moved or deleted with them.
  bool rowsSelected(const QList<QTreeWidgetItem*>& rows) const;
  // The rows of views, annotations, sketches and sheet items an action on
  // this one is for: those selected with it, of its drawing; it alone when it is not
  // selected.
  QList<QTreeWidgetItem*> itemRowsWith(QTreeWidgetItem* item) const;
  // The view rows an action on this view's row is for (mitcad#6961): those
  // selected with it, of its drawing; it alone when it is not selected.
  QList<QTreeWidgetItem*> viewRowsWith(QTreeWidgetItem* item) const;
  // Their views moved to the sheet, after the event.
  void moveViews(const QString& drawing, const QList<int>& views, int sheet);
  // The mouse on the rows, for the drag of view rows; true: taken.
  bool pressed(QMouseEvent* event);
  bool moved(QMouseEvent* event);
  bool released(QMouseEvent* event);
  // The dragged rows aimed at the row at a point: the sheet's row it is or
  // lies under highlighted when it takes them.
  void aimDrop(const QPoint& at);
  void setDropRow(QTreeWidgetItem* sheetRow);
  // The drag ended without a drop.
  void endDrag();

  Hooks m_hooks;
  QTreeWidget* m_list = nullptr;
  QStyledItemDelegate* m_delegate = nullptr;
  QPushButton* m_add = nullptr;
  QString m_open;
  int m_sheet = 0;
  // The selection on the sheet (showSelection), kept across the rebuilds.
  QList<int> m_selectedViews;
  QList<int> m_selectedAnnotations;
  // The sketches' rows chosen (mitcad#8160), by rowKeyOf, with the selection
  // that the card asked the sheet for then: they stay selected until the
  // sheet has another one.
  struct ChosenSketches {
    QSet<QString> rows;
    // One chosen alone: the view selected on the sheet is only the one that
    // it lies in, and its row is not selected.
    bool alone = false;
    QList<int> views;
    QList<int> annotations;
    // The sheet does not have that selection yet: it may have none until
    // another sheet or drawing is shown.
    bool awaited = false;
  };
  ChosenSketches m_sketches;
  // Whether a row is unfolded, by keyOf, as the user left it.
  QHash<QString, bool> m_expanded;
  bool m_building = false;
  // The names of the sheets of the drawing whose rows are being made.
  QStringList m_sheetNames;
  // A view's row pressed, dragged from the drag distance on; the views that
  // go, their drawing and their sheets, and the sheet's row they would go on.
  ProjectRowDrag m_drag;
  QString m_dragDrawing;
  QString m_dragNames;
  QList<int> m_dragViews;
  QList<int> m_dragSheets;
  QPersistentModelIndex m_dropRow;
  // Whether the last press on the rows had Ctrl, Shift or Cmd down, which
  // adds rows to those selected.
  bool m_pressAdds = false;
  // Whether it had Shift down, and the rows selected and the current row
  // before it, by rowKeyOf.
  bool m_pressRanges = false;
  QSet<QString> m_selectedBefore;
  QString m_currentBefore;
  // The row a Shift+click selects from, the one chosen last, and the rows
  // the last one took, by rowKeyOf: the list's own start of a range is lost
  // when the rows are made anew, which every change of the model does.
  QString m_rangeStart;
  QSet<QString> m_ranged;
  // The row pressed among several selected ones, until the release: a
  // release without a drag selects it alone.
  QPersistentModelIndex m_pressedInSelection;
  // The list scrolled while the dragged rows are held at its top or bottom.
  QTimer* m_dragScroll = nullptr;
  QPoint m_dragAt;
  QString m_loggedOver;
  QString m_loggedRows;
  QString m_loggedContents;
  QString m_loggedSelected;
  QString m_loggedPlaces;
};

} // namespace mitcad::drawings
