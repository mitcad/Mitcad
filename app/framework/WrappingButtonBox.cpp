// SPDX-License-Identifier: MIT
#include "WrappingButtonBox.hpp"

#include <algorithm>

#include <QDialogButtonBox>
#include <QLayout>
#include <QLayoutItem>
#include <QList>
#include <QPoint>
#include <QPushButton>
#include <QRect>
#include <QSize>
#include <QStyle>

namespace mitcad {

class WrappingButtonLayout final : public QLayout {
public:
  WrappingButtonLayout(QWidget* parent, QDialogButtonBox* box, QPushButton* third) : QLayout(parent), m_box(box) {
    setContentsMargins(0, 0, 0, 0);
    addWidget(third);
    addWidget(box);
  }
  WrappingButtonLayout(const WrappingButtonLayout&) = delete;
  WrappingButtonLayout& operator=(const WrappingButtonLayout&) = delete;
  ~WrappingButtonLayout() override { qDeleteAll(m_items); }

  void addItem(QLayoutItem* item) override { m_items.append(item); }
  int count() const override { return static_cast<int>(m_items.size()); }
  QLayoutItem* itemAt(int index) const override { return m_items.value(index, nullptr); }
  QLayoutItem* takeAt(int index) override {
    return index >= 0 && index < m_items.size() ? m_items.takeAt(index) : nullptr;
  }

  Qt::Orientations expandingDirections() const override { return {}; }
  bool hasHeightForWidth() const override { return true; }

  int heightForWidth(int width) const override {
    int height = 0;
    if (!wrapsAt(width)) {
      for (const QLayoutItem* item : m_items) {
        height = std::max(height, item->sizeHint().height());
      }
      return height;
    }
    for (const QLayoutItem* item : m_items) {
      height += item->sizeHint().height() + (height > 0 ? gap() : 0);
    }
    return height;
  }

  // One line.
  QSize sizeHint() const override {
    const int width = oneLine();
    return {width, heightForWidth(width)};
  }

  // The widest line of the two; the height of one, the other line's comes
  // from heightForWidth.
  QSize minimumSize() const override {
    int width = 0;
    for (const QLayoutItem* item : m_items) {
      width = std::max(width, item->sizeHint().width());
    }
    return {width, sizeHint().height()};
  }

  bool wrapsAt(int width) const { return width < oneLine(); }

  // From the bottom right: OK and Cancel, then the third button before them
  // or above them. In a right-to-left language mirrored.
  void setGeometry(const QRect& rect) override {
    QLayout::setGeometry(rect);
    const bool wrapped = wrapsAt(rect.width());
    int right = rect.width();
    int bottom = rect.height();
    for (qsizetype i = m_items.size() - 1; i >= 0; --i) {
      QLayoutItem* item = m_items.at(i);
      const QSize size = item->sizeHint().boundedTo(rect.size());
      const QRect box(rect.topLeft() + QPoint(right - size.width(), std::max(0, bottom - size.height())), size);
      item->setGeometry(QStyle::visualRect(parentWidget()->layoutDirection(), rect, box));
      if (wrapped) {
        bottom -= size.height() + gap();
      } else {
        right -= size.width() + gap();
      }
    }
  }

private:
  // As between OK and Cancel.
  int gap() const {
    constexpr int kGap = 8; // a style that gives none of its own
    const int spacing = m_box->layout() != nullptr ? m_box->layout()->spacing() : -1;
    return spacing >= 0 ? spacing : kGap;
  }

  int oneLine() const {
    int width = 0;
    for (const QLayoutItem* item : m_items) {
      width += item->sizeHint().width() + (width > 0 ? gap() : 0);
    }
    return width;
  }

  QDialogButtonBox* m_box;
  QList<QLayoutItem*> m_items; // the third button, then the box of OK and Cancel
};

WrappingButtonBox::WrappingButtonBox(QDialogButtonBox* box, QPushButton* third, QWidget* parent)
    : QWidget(parent), m_lines(new WrappingButtonLayout(this, box, third)) {}

bool WrappingButtonBox::wrapped() const { return m_lines->wrapsAt(width()); }

} // namespace mitcad
