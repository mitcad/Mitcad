// SPDX-License-Identifier: MIT
#pragma once

// The table of a choice with columns that is as high as its rows
// (InputDef::fittedRows, mitcad#7196): every column inside the panel,
// whatever the panel's width and the language of the headings.

#include <vector>

#include <QTreeWidget>

class QEvent;
class QResizeEvent;

namespace mitcad {

// The columns' widths in `available` pixels from the widths they need
// (`natural`, their cells and heading). Where all fit, the column `text` takes
// what is left; -1: the widest one (the first of equals). Where they do not,
// only the widest ones give way, down to one width they share, so that a
// column of a short mark or number stays whole. The sum is `available` in both
// cases; none is negative.
std::vector<int> fittedColumnWidths(const std::vector<int>& natural, int available, int text = -1);

// A tree of one level whose columns have those widths, again whenever its
// size or its font changes. A cell or a heading that is elided has its whole
// text as its tooltip.
class FittedColumnsTable : public QTreeWidget {
public:
  explicit FittedColumnsTable(QWidget* parent = nullptr);

  // The column that takes the width the others leave (InputDef::fittedText);
  // -1, or one that is hidden: the widest. Set before fitColumns().
  void setTextColumn(int column);
  // After its cells, headings or hidden columns changed.
  void fitColumns();
  // How far the shown columns reach past the view's right edge; 0: none is cut.
  int columnsPastEdge() const;

protected:
  void resizeEvent(QResizeEvent* event) override;
  void changeEvent(QEvent* event) override;

private:
  bool m_fitting = false; // setting the widths now
  int m_text = -1;        // setTextColumn
};

} // namespace mitcad
