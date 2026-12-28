// SPDX-License-Identifier: MIT
#pragma once

#include <QHeaderView>

namespace mitcad {

// A list's header whose column `column` sorts, by a click and from the
// keyboard (mitcad#7394). Tab reaches it, a click leaves the keyboard where
// it was. Space, Return or Enter does what a click on the column does: the
// next order of Qt's sort indicator, told by sortIndicatorChanged. Its owner
// sets the indicator up (setSortIndicatorShown, setSortIndicatorClearable)
// and places it in the Tab order.
//
// While it has the keyboard, the column has a focus ring in the accent, and
// the column's tooltip shows as Tab comes to it: it names the orders and the
// key. The rows' keys do nothing here; Esc and the keys with Ctrl, Alt or
// Meta go on to the window. For assistive technology it is a button, named
// by its owner (setAccessibleName) and described by the order now.
//
// A list that sorts by several columns would choose the column here with Left
// and Right.
class SortHeader : public QHeaderView {
  Q_OBJECT

public:
  explicit SortHeader(int column, QWidget* parent = nullptr);

  // The order after the one shown, as a click on the column gives it.
  void sortNext();
  // "Sorted A to Z", "Sorted Z to A" or "Not sorted".
  QString orderText() const;

protected:
  void keyPressEvent(QKeyEvent* event) override;
  void focusInEvent(QFocusEvent* event) override;
  void focusOutEvent(QFocusEvent* event) override;
  void paintEvent(QPaintEvent* event) override;

private:
  // The column's place in the viewport.
  QRect columnRect() const;

  int m_column;
};

} // namespace mitcad
