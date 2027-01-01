// SPDX-License-Identifier: MIT
#pragma once

// Color by Feed in Simulate (mitcad#8014): the color of a share of the feed
// scale (FeedScale::share of CamToolpaths.hpp), the slowest feed blue
// through teal to violet, the fastest, as the simulation results' scale: for
// the lines in the view and the legend beside them.

#include <algorithm>
#include <utility>

#include <QColor>
#include <QList>
#include <QString>
#include <QStringList>

#include "../framework/Theme.hpp"

namespace mitcad::cam {

inline QColor feedColor(double share, bool darkBackground) {
  const double s = std::clamp(share, 0.0, 1.0) * 2.0;
  const QColor from = viewColor(s < 1.0 ? ColorRole::SimulationLow : ColorRole::SimulationMid, darkBackground);
  const QColor to = viewColor(s < 1.0 ? ColorRole::SimulationMid : ColorRole::SimulationHigh, darkBackground);
  const float t = static_cast<float>(s < 1.0 ? s : s - 1.0);
  return QColor::fromRgbF(from.redF() + (to.redF() - from.redF()) * t,
                          from.greenF() + (to.greenF() - from.greenF()) * t,
                          from.blueF() + (to.blueF() - from.blueF()) * t);
}

// The scale's legend, as the stock's: `name` and a square of each color with
// its feed.
inline QString feedScaleHtml(const QString& name, const QList<std::pair<QColor, QString>>& scale) {
  QStringList squares;
  for (const auto& [color, feed] : scale) {
    squares.append(QStringLiteral("<span style=\"color:%1\">■</span>&nbsp;%2").arg(color.name(), feed.toHtmlEscaped()));
  }
  return scale.isEmpty() ? QString()
                         : name.toHtmlEscaped() + QStringLiteral("&nbsp; ") + squares.join(QStringLiteral("&nbsp;&nbsp; "));
}

} // namespace mitcad::cam
