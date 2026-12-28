// SPDX-License-Identifier: MIT
#include "MarkedSlider.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QPaintEvent>
#include <QPainter>
#include <QRegion>
#include <QStyle>
#include <QStyleOptionSlider>

#include "Theme.hpp"

namespace mitcad {

namespace {

constexpr int kMarkHeight = 4;
constexpr int kLeastWidth = 2;

} // namespace

MarkedSlider::MarkedSlider(QWidget* parent) : QSlider(Qt::Horizontal, parent) {}

void MarkedSlider::setMarks(std::vector<std::pair<double, double>> marks) {
  if (marks != m_marks) {
    m_marks = std::move(marks);
    update();
  }
}

std::vector<QRect> MarkedSlider::markRects() const {
  QStyleOptionSlider option;
  initStyleOption(&option);
  const QRect groove = style()->subControlRect(QStyle::CC_Slider, &option, QStyle::SC_SliderGroove, this);
  const QRect handle = style()->subControlRect(QStyle::CC_Slider, &option, QStyle::SC_SliderHandle, this);
  // Where the handle's middle is at a share of the way.
  const double left = groove.left() + handle.width() / 2.0;
  const double way = std::max(0.0, static_cast<double>(groove.width() - handle.width()));
  const auto position = [left, way](double share) {
    return static_cast<int>(std::lround(left + std::clamp(share, 0.0, 1.0) * way));
  };
  const int top = groove.center().y() - kMarkHeight / 2;
  std::vector<QRect> rects;
  rects.reserve(m_marks.size());
  for (const auto& [from, to] : m_marks) {
    const int begin = position(std::min(from, to));
    const int end = position(std::max(from, to));
    rects.emplace_back(begin, top, std::max(kLeastWidth, end - begin), kMarkHeight);
  }
  return rects;
}

void MarkedSlider::paintEvent(QPaintEvent* event) {
  QSlider::paintEvent(event);
  if (m_marks.empty()) {
    return;
  }
  QStyleOptionSlider option;
  initStyleOption(&option);
  const QRect handle = style()->subControlRect(QStyle::CC_Slider, &option, QStyle::SC_SliderHandle, this);
  QPainter painter(this);
  painter.setClipRegion(QRegion(rect()).subtracted(QRegion(handle)));
  painter.setPen(Qt::NoPen);
  painter.setBrush(themeColor(ColorRole::WarningBorder, palette()));
  for (const QRect& mark : markRects()) {
    painter.drawRect(mark);
  }
}

} // namespace mitcad
