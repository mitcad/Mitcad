// SPDX-License-Identifier: MIT
#include "FlowLayout.hpp"

#include <algorithm>

#include <QMargins>
#include <QPoint>

namespace mitcad {

FlowLayout::FlowLayout(QWidget* parent, int spacing) : QLayout(parent), m_spacing(spacing) {
  setContentsMargins(0, 0, 0, 0);
}

FlowLayout::~FlowLayout() {
  while (QLayoutItem* item = takeAt(0)) {
    delete item;
  }
}

void FlowLayout::addItem(QLayoutItem* item) { m_items.append(item); }

int FlowLayout::count() const { return static_cast<int>(m_items.size()); }

QLayoutItem* FlowLayout::itemAt(int index) const {
  return index >= 0 && index < m_items.size() ? m_items.at(index) : nullptr;
}

QLayoutItem* FlowLayout::takeAt(int index) {
  return index >= 0 && index < m_items.size() ? m_items.takeAt(index) : nullptr;
}

Qt::Orientations FlowLayout::expandingDirections() const { return {}; }

bool FlowLayout::hasHeightForWidth() const { return true; }

int FlowLayout::heightForWidth(int width) const { return arrange(QRect(0, 0, width, 0), false); }

void FlowLayout::setGeometry(const QRect& rect) {
  QLayout::setGeometry(rect);
  arrange(rect, true);
}

QSize FlowLayout::sizeHint() const { return minimumSize(); }

QSize FlowLayout::minimumSize() const {
  QSize size(0, 0);
  for (const QLayoutItem* item : m_items) {
    if (!item->isEmpty()) {
      size = size.expandedTo(item->minimumSize());
    }
  }
  const QMargins margins = contentsMargins();
  return size + QSize(margins.left() + margins.right(), margins.top() + margins.bottom());
}

int FlowLayout::arrange(const QRect& rect, bool apply) const {
  const QMargins margins = contentsMargins();
  const QRect area = rect.marginsRemoved(margins);
  int x = area.x();
  int y = area.y();
  int line = 0;
  bool started = false; // an item on the current line already
  for (QLayoutItem* item : m_items) {
    if (item->isEmpty()) {
      continue;
    }
    const QSize hint = item->sizeHint();
    if (started && x + hint.width() > area.x() + area.width()) {
      x = area.x();
      y += line + m_spacing;
      line = 0;
    }
    if (apply) {
      item->setGeometry(QRect(QPoint(x, y), hint));
    }
    x += hint.width() + m_spacing;
    line = std::max(line, hint.height());
    started = true;
  }
  return y + line - area.y() + margins.top() + margins.bottom();
}

} // namespace mitcad
