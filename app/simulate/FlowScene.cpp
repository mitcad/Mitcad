// SPDX-License-Identifier: MIT
// What a flow study draws beside its colored bodies: see FlowScene.hpp.
#include "FlowScene.hpp"

#include <algorithm>
#include <cmath>
#include <map>
#include <utility>

namespace mitcad::simulate {

bool FlowScene::coloredLines() const {
  return std::any_of(lines.begin(), lines.end(), [](const FlowLine& line) { return !line.values.empty(); });
}

void FlowScene::movePath(double share) {
  if (path.empty() || pathAtRest.size() != path.size()) {
    return;
  }
  const FlowPoint3 start = path.front();
  for (std::size_t i = 0; i < path.size(); ++i) {
    for (std::size_t axis = 0; axis < 3; ++axis) {
      path[i][axis] = pathAtRest[i][axis] + share * (path[i][axis] - pathAtRest[i][axis]);
    }
  }
  for (FlowMark& mark : marks) {
    if (mark.at == start) {
      mark.at = path.front();
    }
  }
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
  QStringList parts{QStringLiteral("%1 arrows%2").arg(counted).arg(listed(captions)),
                    QStringLiteral("%1 lines").arg(static_cast<qulonglong>(lines.size())),
                    QStringLiteral("%1 marks%2").arg(static_cast<qulonglong>(marks.size())).arg(listed(places))};
  // Only what is not as every flow study draws it.
  const FlowLineLook plain;
  if (look.width != plain.width) {
    parts << QStringLiteral("width %1").arg(look.width);
  }
  if (look.opacity != plain.opacity) {
    parts << QStringLiteral("opacity %1 %").arg(std::lround(100.0 * look.opacity));
  }
  if (look.arrows) {
    parts << QStringLiteral("arrowheads");
  }
  if (!path.empty()) {
    parts << QStringLiteral("path of %1 points").arg(static_cast<qulonglong>(path.size()));
  }
  return loggedText(QStringLiteral("Simulation scene: %1 %2").arg(study, parts.join(QStringLiteral(", "))));
}

namespace {

double pixelsBetween(const QPointF& a, const QPointF& b) { return std::hypot(b.x() - a.x(), b.y() - a.y()); }

FlowPoint3 between(const FlowPoint3& a, const FlowPoint3& b, double share) {
  return {a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share, a[2] + (b[2] - a[2]) * share};
}

double valueBetween(const FlowLine& line, std::size_t a, std::size_t b, double share) {
  return line.values.size() == line.points.size() ? line.values[a] + (line.values[b] - line.values[a]) * share : 0.0;
}

// The share of the way from `a` to `b` that lies in the view; none outside it.
std::optional<std::pair<double, double>> shareInView(const QPointF& a, const QPointF& b, const QSizeF& view) {
  const double starts[] = {a.x(), a.y()};
  const double steps[] = {b.x() - a.x(), b.y() - a.y()};
  const double ends[] = {view.width(), view.height()};
  double from = 0.0;
  double to = 1.0;
  for (int axis = 0; axis < 2; ++axis) {
    if (std::abs(steps[axis]) < 1e-12) {
      if (starts[axis] < 0.0 || starts[axis] > ends[axis]) {
        return std::nullopt;
      }
      continue;
    }
    const double first = -starts[axis] / steps[axis];
    const double last = (ends[axis] - starts[axis]) / steps[axis];
    from = std::max(from, std::min(first, last));
    to = std::min(to, std::max(first, last));
  }
  return from < to ? std::make_optional(std::make_pair(from, to)) : std::nullopt;
}

// The heads placed so far by the squares of the view they stand in, so that
// each new one looks at its neighbors only.
class TakenPlaces {
public:
  explicit TakenPlaces(double clear) : m_clear(clear) {}

  bool take(const QPointF& at) {
    const int column = static_cast<int>(std::floor(at.x() / m_clear));
    const int row = static_cast<int>(std::floor(at.y() / m_clear));
    for (int dx = -1; dx <= 1; ++dx) {
      for (int dy = -1; dy <= 1; ++dy) {
        const auto found = m_squares.find({column + dx, row + dy});
        if (found != m_squares.end() &&
            std::any_of(found->second.begin(), found->second.end(),
                        [&](const QPointF& other) { return pixelsBetween(at, other) < m_clear; })) {
          return false;
        }
      }
    }
    m_squares[{column, row}].push_back(at);
    return true;
  }

private:
  double m_clear;
  std::map<std::pair<int, int>, std::vector<QPointF>> m_squares;
};

} // namespace

FlowHeadSize flowHeadSize(double width) {
  FlowHeadSize size;
  size.radius = 3.0 + std::max(0.0, width);
  size.length = 2.6 * size.radius;
  size.spacing = 8.0 * size.length;
  return size;
}

std::vector<FlowHead> flowHeads(const std::vector<FlowLine>& lines, const FlowSeen& seen, const QSizeF& view,
                                double spacing) {
  std::vector<FlowHead> heads;
  if (!(spacing > 0.0) || view.isEmpty()) {
    return heads;
  }
  TakenPlaces taken(0.5 * spacing);
  struct Step {
    std::size_t start = 0;
    QPointF from;
    QPointF to;
    std::pair<double, double> inView;
  };
  for (std::size_t l = 0; l < lines.size(); ++l) {
    const FlowLine& line = lines[l];
    std::vector<Step> steps;
    double whole = 0.0; // of the line in the view, in pixels
    std::optional<QPointF> before;
    for (std::size_t k = 0; k < line.points.size(); ++k) {
      const std::optional<QPointF> here = seen(line.points[k]);
      if (before && here) {
        if (const std::optional<std::pair<double, double>> part = shareInView(*before, *here, view)) {
          steps.push_back({k - 1, *before, *here, *part});
          whole += pixelsBetween(*before, *here) * (part->second - part->first);
        }
      }
      before = here;
    }
    if (!(whole > 0.0)) {
      continue; // out of the view, or seen from its end
    }
    double due = 0.5 * std::min(spacing, whole); // pixels to the next head
    for (const Step& step : steps) {
      const double length = pixelsBetween(step.from, step.to);
      double at = step.inView.first * length;
      const double end = step.inView.second * length;
      while (end - at >= due && length > 0.0) {
        at += due;
        const double share = at / length;
        if (!taken.take(step.from + (step.to - step.from) * share)) {
          due = 0.25 * spacing; // another line's head is here: a little farther on
          continue;
        }
        due = spacing;
        const FlowPoint3& a = line.points[step.start];
        const FlowPoint3& b = line.points[step.start + 1];
        FlowHead head;
        head.at = between(a, b, share);
        const double reach = std::hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
        head.along = {(b[0] - a[0]) / reach, (b[1] - a[1]) / reach, (b[2] - a[2]) / reach};
        head.line = l;
        head.value = valueBetween(line, step.start, step.start + 1, share);
        heads.push_back(head);
      }
      due -= std::max(0.0, end - at);
    }
  }
  return heads;
}

std::vector<FlowPiece> flowPieces(const FlowLine& line, const FlowSeen& seen, double width) {
  std::vector<FlowPiece> pieces;
  std::size_t start = 0;
  for (std::size_t k = 1; k < line.points.size(); ++k) {
    const std::optional<QPointF> from = seen(line.points[start]);
    const std::optional<QPointF> to = seen(line.points[k]);
    if (!from || !to) {
      start = k;
      continue;
    }
    // Shorter than twice the width it would be nothing but its ends.
    const double length = pixelsBetween(*from, *to);
    if (length < 2.0 * width || !(length > 0.0)) {
      continue;
    }
    const double share = 0.5 * width / length;
    FlowPiece piece;
    piece.from = between(line.points[start], line.points[k], share);
    piece.to = between(line.points[start], line.points[k], 1.0 - share);
    piece.fromValue = valueBetween(line, start, k, share);
    piece.toValue = valueBetween(line, start, k, 1.0 - share);
    pieces.push_back(piece);
    start = k;
  }
  return pieces;
}

double arrowLength(double value, double most, double extent) {
  if (!(extent > 0.0) || !std::isfinite(value) || !std::isfinite(most) || !(most > 0.0)) {
    return 0.0;
  }
  const double share = std::clamp(std::abs(value) / most, 0.0, 1.0);
  return extent * std::max(0.1, share / 3.0);
}

} // namespace mitcad::simulate
