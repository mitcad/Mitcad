// SPDX-License-Identifier: MIT
#include "FittedColumns.hpp"

#include <algorithm>
#include <cstddef>
#include <numeric>

#include <QEvent>
#include <QHeaderView>
#include <QResizeEvent>
#include <QString>
#include <QTreeWidgetItem>

#include "PanelTree.hpp"

namespace mitcad {
namespace {

// The text as the tooltip while it is elided, else none.
void tellElided(QTreeWidgetItem& item, int column, bool elided) {
  const QString tip = elided ? item.text(column) : QString();
  if (item.toolTip(column) != tip) {
    item.setToolTip(column, tip);
  }
}

} // namespace

std::vector<int> fittedColumnWidths(const std::vector<int>& natural, int available, int text) {
  std::vector<int> widths = natural;
  for (int& width : widths) {
    width = std::max(0, width);
  }
  if (widths.empty()) {
    return widths;
  }
  available = std::max(0, available);
  const int needed = std::accumulate(widths.begin(), widths.end(), 0);
  if (needed <= available) {
    const bool named = text >= 0 && text < static_cast<int>(widths.size());
    *(named ? widths.begin() + text : std::max_element(widths.begin(), widths.end())) += available - needed;
    return widths;
  }
  // From the narrowest up: a column within an equal share of what is left
  // keeps its width; the others get that share, the first of them the pixels
  // that do not divide.
  std::vector<int> order = widths;
  std::sort(order.begin(), order.end());
  int left = available;
  std::size_t narrow = 0;
  while (narrow < order.size() && order[narrow] <= left / static_cast<int>(order.size() - narrow)) {
    left -= order[narrow];
    ++narrow;
  }
  const int wide = static_cast<int>(order.size() - narrow); // at least one: they do not all fit
  const int share = left / wide;
  int over = left % wide;
  for (int& width : widths) {
    if (width > share) {
      width = share;
      if (over > 0) {
        ++width;
        --over;
      }
    }
  }
  return widths;
}

FittedColumnsTable::FittedColumnsTable(QWidget* parent) : QTreeWidget(parent) {
  panel::setCompactIndentation(this, panel::Indent::Flat);
  header()->setStretchLastSection(false);
  header()->setSectionResizeMode(QHeaderView::Fixed);
  header()->setMinimumSectionSize(1); // the style's own would push the last column out
  header()->setTextElideMode(Qt::ElideRight);
}

void FittedColumnsTable::setTextColumn(int column) {
  m_text = column;
}

void FittedColumnsTable::fitColumns() {
  if (m_fitting) {
    return;
  }
  m_fitting = true;
  std::vector<int> columns;
  std::vector<int> natural;
  int text = -1; // among the shown ones
  for (int column = 0; column < columnCount(); ++column) {
    if (!isColumnHidden(column)) {
      if (column == m_text) {
        text = static_cast<int>(columns.size());
      }
      columns.push_back(column);
      natural.push_back(std::max(sizeHintForColumn(column), header()->sectionSizeHint(column)));
    }
  }
  const std::vector<int> widths = fittedColumnWidths(natural, viewport()->width(), text);
  for (std::size_t i = 0; i < columns.size(); ++i) {
    const int column = columns[i];
    if (columnWidth(column) != widths[i]) {
      header()->resizeSection(column, widths[i]);
    }
    tellElided(*headerItem(), column, header()->sectionSizeHint(column) > widths[i]);
    for (int line = 0; line < topLevelItemCount(); ++line) {
      QTreeWidgetItem* item = topLevelItem(line);
      tellElided(*item, column, sizeHintForIndex(indexFromItem(item, column)).width() > widths[i]);
    }
  }
  m_fitting = false;
}

int FittedColumnsTable::columnsPastEdge() const {
  int width = 0;
  for (int column = 0; column < columnCount(); ++column) {
    width += isColumnHidden(column) ? 0 : columnWidth(column);
  }
  return std::max(0, width - viewport()->width());
}

void FittedColumnsTable::resizeEvent(QResizeEvent* event) {
  QTreeWidget::resizeEvent(event);
  fitColumns();
}

void FittedColumnsTable::changeEvent(QEvent* event) {
  QTreeWidget::changeEvent(event);
  if (event->type() == QEvent::FontChange || event->type() == QEvent::StyleChange) {
    fitColumns();
  }
}

} // namespace mitcad
