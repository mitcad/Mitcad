// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

#include <QColor>
#include <QImage>
#include <QPointF>
#include <QRect>
#include <QWidget>

class QPainter;

namespace mitcad {

// The mark of the point a click takes (mitcad#3544, GitHub
// mitcad/Mitcad#1191): Move/Copy's Origin Point and Target Point under the
// pointer, in the 3D view and in the close-up. A hollow dashed ring round a
// small dot in `tint` (the active input's hover colour, readable against
// the view's background), each over a dashed halo of the view's ink, so
// that it reads on a light and a dark view and over the edges it lies on,
// while the gaps of the ring and the open space inside it leave the
// neighbouring points visible.
void paintPointPickCue(QPainter& painter, const QPointF& at, const QColor& tint);
// A point the close-up offers that the pointer is not over: a small ring
// in `tint` over the halo.
void paintPointPickCandidate(QPainter& painter, const QPointF& at, const QColor& tint);

// The close-up beside the 3D view's pick list (mitcad#3544,
// app/COMMANDS.md "Point picks in close-up"): while Move/Copy's Origin
// Point or Target Point takes the picks, the area around the held pointer
// drawn twice as large (the scene rendered for it at the same camera, not
// the view's pixels scaled), with a mark at each point the list offers. A
// child of the view beside the list (PickCloseUpPlace.hpp), framed in the
// chrome's Line role as the list; it never takes the keyboard focus.
//
// The pointer over a mark says so (rowHovered, with the list's row of its
// point; -1 when it leaves the marks), a click on a mark chooses that row
// (rowChosen, with the keys held then), as the list's row would. The list
// closes it with itself (Esc, a click elsewhere, a row chosen).
class PickCloseUp : public QWidget {
  Q_OBJECT

public:
  // A mark: the list's row of the point and where it is in the close-up.
  struct Mark {
    int row = -1;
    QPointF at;
  };

  explicit PickCloseUp(QWidget* view);

  // Shows `picture` (its device pixel ratio set) at `place` with `marks`
  // in `tint`.
  void open(const QImage& picture, const QRect& place, std::vector<Mark> marks, const QColor& tint);
  // Hides it (no signal).
  void dismiss();
  bool isOpen() const { return isVisible(); }
  // The row the list's pointer is over, marked as the point a click takes
  // (-1: none).
  void showRow(int row);
  int shownRow() const { return m_shown; }
  const std::vector<Mark>& marks() const { return m_marks; }

signals:
  void rowHovered(int row);
  void rowChosen(int row, Qt::KeyboardModifiers modifiers);

protected:
  void paintEvent(QPaintEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void mousePressEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  void leaveEvent(QEvent* event) override;
  void wheelEvent(QWheelEvent* event) override;

private:
  // The row of the mark under `position`, -1 for none.
  int rowAt(const QPointF& position) const;
  void setHovered(int row);

  QImage m_picture;
  std::vector<Mark> m_marks;
  QColor m_tint;
  int m_shown = -1;   // the row marked as the point a click takes
  int m_hovered = -1; // the row of the mark under the pointer
  int m_pressed = -1; // the row a press on the close-up began on
};

} // namespace mitcad
