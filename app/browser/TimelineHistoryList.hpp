// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

#include <QCoreApplication>
#include <QHash>
#include <QPoint>
#include <QRect>
#include <QString>
#include <QStringList>
#include <QTreeWidget>

#include "BrowserPreferences.hpp"

class QStyledItemDelegate;

namespace mitcad {

class TimelineWidget;

// The timeline as a vertical list (mitcad#2427, GitHub mitcad/Mitcad#581;
// Preferences › Display › Timeline: History list), inside TimelineWidget
// under its buttons. A row per timeline item in timeline order, the first
// at the top: its icon and full name, painted as the Browser paints its
// rows (browser/BrowserRows.hpp: the selection's band, the owner's mark,
// the component's colour bar, the fx badge, the light bulb). A failed or
// warned feature has the level's colour and badge, a rolled-back or
// suppressed one the hidden rows' grey (a suppressed one struck through),
// a match of the search a tint of the search's colour. A timeline group is
// a folder row with its name and a fold arrow, its features under it; it
// is folded as the strip folds it (one state, TimelineWidget's). A run of
// features the timeline's filter hides is one grey row. Sketches,
// construction features and features that made or last changed bodies at
// the marker have a light bulb: the sketch's or the feature's own, or the
// bodies' (shown while any of them is).
//
// The mounts one operation made (mitcad#7328) are one row, "Mount Bracket ×
// 5", with a fold arrow: opened (one state with the strip's cell), a row
// per mounted component by its occurrence ("Bracket:1"), each with an arrow
// of its own that opens to the mount's items, as the list on hover names
// them. A mount's row is its cell in all it does; an item's row marks and
// edits the item as that list's row does.
//
// The timeline marker is a bar between the rows with a handle at the
// left, dragged up and down to the boundaries the strip allows. Everything
// else the strip's cells do the rows do, through the strip's own code:
// click, Ctrl+click and Shift+click select (and so select in the view and
// the Browser), double-click edits, the context menu, F2 renames (in the
// row; a slow second click on the only selected feature's name too,
// mitcad#4576), Delete deletes, Ctrl+F searches, a drag moves a feature
// (a red line and the model's reason where it cannot go), hover previews and the
// tooltip is the cell's. TimelineWidget owns all of it; this class only
// shows its state and passes the gestures on.
//
// The rows' height follows Preferences › Display › History list row
// spacing (mitcad#4121): Compact, Standard (the default) or Comfortable,
// the Browser's three heights for the rows of this list alone.
//
// For UI tests TimelineWidget::logLayout logs "History list row spacing
// <spacing>: rows <n> px high" and, in the window's
// coordinates, "History row <name> at x,y" for each row in sight,
// "History group <name> at x,y" (and "History group <name> arrow at x,y")
// for a group's row, "History eye <name> at x,y" for a light bulb and
// "History marker at x,y" for the marker's handle; the list logs
// "History list: Sketch1, Extrude1, [Holes: Hole1, Hole2], ...; marker
// after Extrude1" when its rows change (a folded group "[Holes folded]", a
// run "(2 hidden)"; an operation's mounts "Mount Bracket x3", open "[Mount
// Bracket x3: Bracket:1, Bracket:2 {Joint: Joint 2, ...}, ...]", its rows
// "History row Mount Bracket x3", "History row Bracket:1" and "History row
// Bracket:1 > Joint: Joint 1", an arrow's place with " arrow" after the
// name), "History eye <name>: shown|hidden" when a light
// bulb's state changes, "History marker dragged to <boundary>" each time a
// drag of the marker reaches another boundary (mitcad#3799),
// "History selected: <names>|nothing" and "History
// drag ended: the timeline changed" when the items change while a feature
// is pressed or dragged (the release then moves nothing).
class TimelineHistoryList : public QTreeWidget {
  Q_DECLARE_TR_FUNCTIONS(mitcad::TimelineHistoryList)

public:
  explicit TimelineHistoryList(TimelineWidget& owner);

  // The rows again from the strip's items (after each timeline rebuild).
  void rebuild();
  // The rows' light bulbs again, the rows as they are (mitcad#7018).
  void updateEyes();
  // The selection, the owners' marks and the search's matches again.
  void updateMarks();
  // A feature's row in sight (its group opened by the strip first).
  void scrollToFeature(const QString& uid);
  // Where a feature's row (or its folded group's row) is in the viewport,
  // as much of it as is in sight; empty when none of it is (mitcad#5214).
  QRect featureRect(const QString& uid) const;
  // The last marked row in sight when none is.
  void showMarked();
  // The follow (mitcad#4538, TimelineWidget::rebuild): the row after the
  // marker and the row of the feature before it (or the folded group's or
  // the filter's run's row standing for it) in sight, the latter first;
  // logs "History follow (<cause>): marker after <after>, scrolled to
  // <value> of <maximum>".
  void showMarker(const QString& cause, const QString& after);
  // Renames a feature in its row; false when no editor is open to cancel.
  void startRename(const QString& uid);
  bool cancelRename();
  // A row's rename editor is open.
  bool editing() const { return state() == QAbstractItemView::EditingState; }
  // The height its rows need, all of them unfolded as they are.
  int contentHeight() const;
  // The places TimelineWidget::logLayout logs (window coordinates).
  QStringList layoutLines() const;
  // The marker is pressed and dragged (mitcad#3799).
  bool markerDragging() const { return m_dragMarker; }
  // The rows' spacing (mitcad#4121, Preferences › Display › History list
  // row spacing; the list reads and follows the saved one itself): the
  // rows laid out again at once with their new height, the row at the top
  // still at the top, the selection and what is folded as they were; the
  // card's height follows (TimelineWidget::listHeightChanged).
  void setRowSpacing(BrowserRowSpacing spacing);
  BrowserRowSpacing rowSpacing() const { return m_spacing; }
  // A row's height as the rows are laid out now (0 without rows), logged
  // as "History list row spacing <spacing>: rows <n> px high".
  int shownRowHeight() const;

protected:
  void paintEvent(QPaintEvent* event) override;
  void mousePressEvent(QMouseEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  void mouseDoubleClickEvent(QMouseEvent* event) override;
  void contextMenuEvent(QContextMenuEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void leaveEvent(QEvent* event) override;
  bool viewportEvent(QEvent* event) override;
  bool event(QEvent* event) override;
  void drawRow(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override;

private:
  // MountSet: the mounts of one operation shown open (mitcad#7328; folded it
  // is one Feature row, the strip's cell); MountItem: an item of a mount
  // under its row there.
  enum class Kind { Feature = 1, Group, Run, MountSet, MountItem };
  Kind kindOf(const QTreeWidgetItem* row) const;
  int firstOf(const QTreeWidgetItem* row) const;
  int lastOf(const QTreeWidgetItem* row) const;
  QString uidOf(const QTreeWidgetItem* row) const;
  // The row's light bulb and fx badge, in the viewport.
  QRect eyeRect(QTreeWidgetItem* row) const;
  QRect fxRect(QTreeWidgetItem* row) const;
  // The row's name, where a slow second click renames (mitcad#4576).
  QRect nameRect(QTreeWidgetItem* row) const;
  // Where boundary g (before item g; g = the count: after the last) is
  // drawn: the top of the row that stands for item g, else the bottom of
  // the last row shown.
  int boundaryY(int g) const;
  QTreeWidgetItem* lastShownRow() const;
  // The boundary the marker or a dragged feature takes at y, of those the
  // strip allows; -1 when there is none.
  int nearestBoundary(int y) const;
  // Whether a point is on the marker's bar or its handle.
  bool onMarker(const QPoint& at) const;
  QRect markerHandle() const;
  // A group's fold arrow clicked or its row double-clicked: folded or
  // opened through the strip (after the event: the rows are made again).
  void toggleGroup(QTreeWidgetItem* row);
  // The rows of mounts an operation made (mitcad#7328): whether a row has a
  // fold arrow of its own, what a click on it does (an operation's mounts,
  // or a mount's items, shown or folded, after the event), the items' rows
  // under an open mount's row, and a row's mounted component and item.
  static bool foldsMounts(const QTreeWidgetItem* row);
  void toggleMounts(QTreeWidgetItem* row);
  void addMountItems(QTreeWidgetItem* row, const QString& component);
  QString mountOf(const QTreeWidgetItem* row) const;
  int mountItemOf(const QTreeWidgetItem* row) const;
  // Tells such a row from the others, for a press and its release.
  QString rowKey(const QTreeWidgetItem* row) const;
  // Whether every row above it is unfolded, and the row that stands for it:
  // the topmost folded one above it, else itself.
  static bool isShownRow(const QTreeWidgetItem* row);
  static QTreeWidgetItem* standingRow(QTreeWidgetItem* row);
  // A feature's row, else the row of the mount or the operation it is of
  // (null: neither, or the filter hides it).
  QTreeWidgetItem* rowOf(const QString& uid) const;
  void hoverRow(QTreeWidgetItem* row);
  // Item i's light bulb and its tooltip on its row, or none; `bodies`: the
  // snapshot's bodiesByFeature.
  void setEye(QTreeWidgetItem* row, int i, const QHash<QString, QStringList>& bodies) const;
  void logRows();
  void endGestures();
  // A feature's press or drag ended without a move (the marker's drag goes
  // on).
  void endItemGesture();
  // The items' uids in timeline order, as the press and drop indices name
  // them.
  QStringList itemOrder() const;
  // The marker's drag ended (released, or interrupted by a modal dialog or
  // the list hidden): "History marker drag <how> at <boundary>: <n>
  // boundaries, <m> back" (mitcad#3842).
  void logMarkerDragEnd(const QString& how) const;

  TimelineWidget& m_owner;
  QStyledItemDelegate* m_delegate = nullptr;
  bool m_building = false;
  // The row whose top edge shows boundary g, by g (nullptr: after the last
  // row); the feature rows by item.
  std::vector<QTreeWidgetItem*> m_topRow;
  std::vector<QTreeWidgetItem*> m_featureRows;
  QTreeWidgetItem* m_hover = nullptr;
  // Dragging the marker.
  bool m_dragMarker = false;
  int m_dragPosition = 0;
  // The drag's course (mitcad#3842): how many boundaries it moved to, how
  // often it turned back against its last direction, and that direction
  // (-1 up, 1 down, 0 none yet).
  int m_dragMoves = 0;
  int m_dragTurns = 0;
  int m_dragDirection = 0;
  // Pressing and dragging a feature's row.
  int m_press = -1;
  QString m_pressRow; // an open operation's or a mount's item's row pressed: rowKey
  QPoint m_pressAt;
  bool m_shift = false;
  bool m_toggle = false;
  // The press on the only selected feature's name may be the slow second
  // click that renames it (mitcad#4576).
  bool m_renamePress = false;
  bool m_dragItem = false;
  int m_dropIndex = -1;
  bool m_dropAllowed = true;
  // The items as they were at the press: when a rebuild changes them (an
  // agent's command, an undo) the indices name other items, and the
  // gesture ends (mitcad#2527).
  QStringList m_pressOrder;
  // The rename editor's feature.
  QString m_renaming;
  QString m_loggedRows;
  QString m_loggedSelection;
  QStringList m_loggedEyes;
  // The rows' spacing (mitcad#4121).
  BrowserRowSpacing m_spacing = BrowserRowSpacing::Standard;
};

} // namespace mitcad
