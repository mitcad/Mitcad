// SPDX-License-Identifier: MIT
#pragma once

// The Preview of Preferences › Display › Light sources (mitcad#4698): a
// sphere and a box seen from an isometric view, shaded with the lighting the
// section shows (view/ViewLighting.hpp) as each control changes, on the
// view's background, in the body color, at the brightness the view lights
// with (Brightness in Dark in the dark theme). The sphere shows where each
// light falls and its highlight, the box how its three faces stand apart.
// Drawn in software from the same light sums as the view's lights
// (lightReaching, highlightReaching), so it needs no 3D context.

#include <QColor>
#include <QImage>
#include <QWidget>

#include "view/ViewLighting.hpp"

namespace mitcad {

class LightingPreview : public QWidget {
public:
  explicit LightingPreview(QWidget* parent = nullptr);

  void setLighting(const ViewLighting& lighting);
  const ViewLighting& lighting() const { return m_lighting; }
  // The share of the lights the view uses (shadedBrightnessFor / 100).
  void setBrightness(double scale);
  // The view's background, top and bottom.
  void setBackground(const QColor& top, const QColor& bottom);
  void setBodyColor(const QColor& color);

  // The preview drawn at `size` logical pixels and `ratio` device pixels per
  // logical one (paintEvent, and the unit test view_lighting).
  QImage render(const QSize& size, double ratio) const;

  QSize sizeHint() const override;
  QSize minimumSizeHint() const override;

protected:
  void paintEvent(QPaintEvent* event) override;

private:
  void changed();

  ViewLighting m_lighting = ViewLighting::defaults();
  double m_brightness = 1.0;
  QColor m_top;
  QColor m_bottom;
  QColor m_body;
  // The last drawing, kept until something changes.
  mutable QImage m_image;
};

} // namespace mitcad
