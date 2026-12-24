// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QHash>
#include <QJsonArray>
#include <QPoint>
#include <QString>
#include <QWidget>

class QPushButton;
class QStyledItemDelegate;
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
// right-click on one has Hide or Show; on the frame or the title block,
// Edit Title Block. Logs the open sheet's rows when they change, as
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
// sketch Sketch1".
class DrawingsPanel : public QWidget {
  Q_OBJECT

public:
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
    // The frame's or the title block's row chosen: Edit Title Block on
    // that sheet of the drawing open.
    std::function<void(int sheet)> editTitleBlock;
    // A view's or an annotation's eye: hidden on its sheet, or shown again.
    std::function<void(const QString& drawing, int view, int annotation, bool hidden)> hide;
    // A sheet's row's right-click menu at a global point (mitcad#3129):
    // the sheet tab's menu and Add Sheet, for the sheet (0-based) of the
    // drawing, open or not.
    std::function<void(const QString& drawing, int sheet, const QPoint& at)> sheetMenu;
    // A view's parametric sketch (mitcad#5811): its row double-clicked or
    // its menu's Edit Sketch, to edit it on the sheet; its eye, drawn on
    // the sheet or not (one undo step).
    std::function<void(const QString& drawing, int sheet, int view, int sketch)> editSketch;
    std::function<void(const QString& drawing, int view, int sketch, bool hidden)> hideSketch;
  };

  explicit DrawingsPanel(Hooks hooks, QWidget* parent = nullptr);

  // The design's drawings (the `drawings` query's rows), the drawing open
  // (empty: none) and its sheet shown.
  void setDrawings(const QJsonArray& drawings, const QString& open, int sheet);
  // The selection on the sheet shown (mitcad#2620): the row of the view or
  // the annotation selected (0: none, the sheet's row), its rows above it
  // unfolded.
  void showSelection(int view, int annotation);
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
  enum class Kind { Drawing, Sheet, Frame, TitleBlock, View, Annotation, Sketch };

  // A row's drawing, its sheet (-1: the drawing's own row), its kind, and
  // the view's or the annotation's id (0 for other rows).
  static QString drawingOf(const QTreeWidgetItem* item);
  static int sheetOf(const QTreeWidgetItem* item);
  static Kind kindOf(const QTreeWidgetItem* item);
  static int viewOf(const QTreeWidgetItem* item);
  static int annotationOf(const QTreeWidgetItem* item);
  // A sketch's row's sketch id (mitcad#5811; 0 for other rows).
  static int sketchOf(const QTreeWidgetItem* item);
  // A row's key for its folding kept across the rebuilds ("D1/0/v2").
  static QString keyOf(const QTreeWidgetItem* item);
  // The sheet's rows under its row (mitcad#2620); the open sheet's logged.
  void addContents(QTreeWidgetItem* sheetRow, const QJsonObject& sheet, bool shown, QStringList& logged);
  // The row of a view or an annotation of the open drawing's sheet shown.
  QTreeWidgetItem* rowOf(int view, int annotation) const;
  // The sheet shown's row of the open drawing.
  QTreeWidgetItem* shownSheetRow() const;
  void chosen(QTreeWidgetItem* item);
  void contextMenu(const QPoint& at);
  // A view's or an annotation's eye clicked: hidden, or shown again.
  void eyeClicked(QTreeWidgetItem* item);
  // A sketch's row: Edit Sketch (mitcad#5811).
  void editSketch(QTreeWidgetItem* item);
  QRect eyeRect(QTreeWidgetItem* item) const;
  void logSelected(const QTreeWidgetItem* item);

  Hooks m_hooks;
  QTreeWidget* m_list = nullptr;
  QStyledItemDelegate* m_delegate = nullptr;
  QPushButton* m_add = nullptr;
  QString m_open;
  int m_sheet = 0;
  // The selection on the sheet (showSelection), kept across the rebuilds.
  int m_selectedView = 0;
  int m_selectedAnnotation = 0;
  // Whether a row is unfolded, by keyOf, as the user left it.
  QHash<QString, bool> m_expanded;
  bool m_building = false;
  QString m_loggedRows;
  QString m_loggedContents;
  QString m_loggedSelected;
  QString m_loggedPlaces;
};

} // namespace mitcad::drawings
