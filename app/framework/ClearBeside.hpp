// SPDX-License-Identifier: MIT
#pragma once

// A value box of the view squeezed between two numbered dots, one over it
// and one under it (mitcad#7196): the way out is sideways.

#include <optional>
#include <vector>

#include <QRectF>

namespace mitcad {

// `box` moved left or right, the shorter way, until it meets none of
// `taken`, between the left and right edges of `area`; unset: neither way
// has the room.
std::optional<QRectF> clearBeside(const QRectF& box, const std::vector<QRectF>& taken, const QRectF& area);

} // namespace mitcad
