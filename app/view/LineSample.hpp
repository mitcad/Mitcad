// SPDX-License-Identifier: MIT
#pragma once

// A small picture of a line beside a setting of Preferences that chooses how
// a line looks (mitcad#8166, GitHub #2163), as Navigation's mouse diagram
// shows its choice: Hidden edge style and Body edge width. In the window's
// text color, so that it reads in both themes.

#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QPointF>
#include <QSize>
#include <QSizePolicy>
#include <QString>
#include <QVector>
#include <QWidget>

namespace mitcad {

class LineSample : public QWidget {
public:
  explicit LineSample(const QString& name, QWidget* parent = nullptr) : QWidget(parent) {
    setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
    setAccessibleName(name);
  }
  // A line `width` logical pixels wide; `dash` and `gap` in logical pixels, a
  // gap of 0 for a continuous line.
  void showLine(double width, double dash = 0.0, double gap = 0.0) {
    m_width = width;
    m_dash = dash;
    m_gap = gap;
    update();
  }
  QSize sizeHint() const override { return {64, 16}; }
  QSize minimumSizeHint() const override { return sizeHint(); }

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    QPen pen(palette().color(QPalette::WindowText), m_width);
    pen.setCapStyle(Qt::FlatCap);
    if (m_gap > 0.0 && m_width > 0.0) {
      pen.setDashPattern({m_dash / m_width, m_gap / m_width}); // in pen widths
    }
    painter.setPen(pen);
    const double y = height() / 2.0;
    painter.drawLine(QPointF(0.0, y), QPointF(width(), y));
  }

private:
  double m_width = 1.0;
  double m_dash = 0.0;
  double m_gap = 0.0;
};

} // namespace mitcad
