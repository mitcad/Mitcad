// SPDX-License-Identifier: MIT
#pragma once

// A horizontal slider with stretches of its groove in the warning color
// (mitcad#7238, InputDef::sliderSpanFor: where a motion's bodies overlap in
// Interference's Position). The stretches lie under the handle. The color is
// never the only sign of them: the panel's rows say the same ranges in
// words.

#include <utility>
#include <vector>

#include <QRect>
#include <QSlider>

class QPaintEvent;

namespace mitcad {

class MarkedSlider : public QSlider {
public:
  explicit MarkedSlider(QWidget* parent = nullptr);

  // From where to where, each as a share of the slider's way (0 to 1, in
  // either order); a stretch is drawn at least two pixels wide.
  void setMarks(std::vector<std::pair<double, double>> marks);
  const std::vector<std::pair<double, double>>& marks() const { return m_marks; }

  // Where the slider draws the marks now, for the tests.
  std::vector<QRect> markRects() const;

protected:
  void paintEvent(QPaintEvent* event) override;

private:
  std::vector<std::pair<double, double>> m_marks;
};

} // namespace mitcad
