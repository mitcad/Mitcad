// SPDX-License-Identifier: MIT
#include "CommandSearchPlace.hpp"

#include <limits>

#include "WindowPlace.hpp"

namespace mitcad {

QRect defaultCommandSearchFrame(const QPoint& globalCenter, const QSize& size) {
  return QRect(globalCenter - QPoint(size.width() / 2, size.height() / 3), size);
}

int screenIndexNear(const QList<QRect>& available, const QPoint& point) {
  int nearest = -1;
  long long best = std::numeric_limits<long long>::max();
  for (int index = 0; index < available.size(); ++index) {
    const QRect& area = available.at(index);
    if (area.contains(point)) {
      return index;
    }
    // The distance from the point to the area's nearest edge, squared.
    const long long dx = point.x() < area.left() ? area.left() - point.x()
                         : point.x() > area.right() ? point.x() - area.right()
                                                    : 0;
    const long long dy = point.y() < area.top() ? area.top() - point.y()
                         : point.y() > area.bottom() ? point.y() - area.bottom()
                                                     : 0;
    const long long distance = dx * dx + dy * dy;
    if (distance < best) {
      best = distance;
      nearest = index;
    }
  }
  return nearest;
}

QRect fitCommandSearchFrame(const QRect& frame, const QList<QRect>& available, const QPoint& ownerCenter) {
  int preferred = -1;
  for (int index = 0; index < available.size(); ++index) {
    if (available.at(index).contains(frame.center())) {
      preferred = index;
      break;
    }
  }
  if (preferred < 0) {
    preferred = screenIndexNear(available, ownerCenter);
  }
  return fitFrameToScreens(frame, available, preferred);
}

namespace {

// Qt's Wayland platforms: "wayland", and "wayland-egl" and the like.
bool waylandPlatform(const QString& platformName) {
  return platformName.startsWith(QLatin1String("wayland"));
}

} // namespace

CommandSearchDrag commandSearchDrag(const QString& platformName, bool ownWindow) {
  return ownWindow && waylandPlatform(platformName) ? CommandSearchDrag::SystemMove
                                                    : CommandSearchDrag::FollowPointer;
}

bool commandSearchPlacesItself(const QString& platformName, bool ownWindow) {
  return !(ownWindow && waylandPlatform(platformName));
}

} // namespace mitcad
