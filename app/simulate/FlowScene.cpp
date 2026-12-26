// SPDX-License-Identifier: MIT
// What a flow study draws beside its colored bodies: see FlowScene.hpp.
#include "FlowScene.hpp"

#include <algorithm>
#include <cmath>

namespace mitcad::simulate {

bool FlowScene::coloredLines() const {
  return std::any_of(lines.begin(), lines.end(), [](const FlowLine& line) { return !line.values.empty(); });
}

QString loggedText(QString text) { return text.replace(QChar(0x00A0), QLatin1Char(' ')); }

QString FlowScene::log(const QString& study) const {
  if (empty()) {
    return QStringLiteral("Simulation scene: none");
  }
  QStringList captions;
  int counted = 0;
  for (const FlowArrow& arrow : arrows) {
    if (arrow.reference) {
      continue;
    }
    ++counted;
    captions << arrow.caption;
  }
  QStringList places;
  for (const FlowMark& mark : marks) {
    places << mark.caption;
  }
  const auto listed = [](const QStringList& names) {
    return names.isEmpty() ? QString() : QStringLiteral(" [%1]").arg(names.join(QStringLiteral("; ")));
  };
  return loggedText(QStringLiteral("Simulation scene: %1 %2 arrows%3, %4 lines, %5 marks%6")
                        .arg(study)
                        .arg(counted)
                        .arg(listed(captions))
                        .arg(static_cast<qulonglong>(lines.size()))
                        .arg(static_cast<qulonglong>(marks.size()))
                        .arg(listed(places)));
}

double arrowLength(double value, double most, double extent) {
  if (!(extent > 0.0) || !std::isfinite(value) || !std::isfinite(most) || !(most > 0.0)) {
    return 0.0;
  }
  const double share = std::clamp(std::abs(value) / most, 0.0, 1.0);
  return extent * std::max(0.1, share / 3.0);
}

} // namespace mitcad::simulate
