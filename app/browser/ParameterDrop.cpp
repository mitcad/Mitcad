// SPDX-License-Identifier: MIT
#include "ParameterDrop.hpp"

#include <algorithm>

#include <QPointF>

namespace mitcad {

std::optional<QString> parameterDropGroup(bool ownDrag, const std::optional<ParameterDropRow>& row) {
  if (!ownDrag || !row || row->section != QStringLiteral("users")) {
    return std::nullopt;
  }
  if (!row->group.isEmpty()) {
    return row->group;
  }
  // User Parameters itself, or a parameter's row: its group.
  return row->sectionRow ? QString() : row->inGroup;
}

QRectF parameterDropFrame(const QRect& row, int indentation, int viewportWidth) {
  if (row.isEmpty() || viewportWidth <= 0) {
    return QRectF();
  }
  // The right edge 2 px inside the viewport, the left at least a few
  // pixels before it, so that a row scrolled away to the right keeps a
  // visible frame at the viewport's right end.
  const double right = std::max(4.0, viewportWidth - 2.0);
  const double left = std::clamp(static_cast<double>(row.left() - std::max(0, indentation)), 0.0, right - 4.0);
  return QRectF(QPointF(left + 1.0, row.top() + 1.0), QPointF(right, row.bottom()));
}

} // namespace mitcad
