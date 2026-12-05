// SPDX-License-Identifier: MIT
#include "CubePlace.hpp"

#include <algorithm>
#include <limits>

#include <QSettings>
#include <QStringList>

namespace mitcad {

namespace {

bool leftAnchor(CubeAnchor anchor) { return anchor == CubeAnchor::TopLeft || anchor == CubeAnchor::BottomLeft; }
bool topAnchor(CubeAnchor anchor) { return anchor == CubeAnchor::TopLeft || anchor == CubeAnchor::TopRight; }

// The overlap's area of two rectangles (0: none).
long long overlap(const QRect& a, const QRect& b) {
  const QRect both = a.intersected(b);
  return both.isEmpty() ? 0 : static_cast<long long>(both.width()) * both.height();
}

} // namespace

QString cubeAnchorName(CubeAnchor anchor) {
  switch (anchor) {
  case CubeAnchor::TopLeft: return QStringLiteral("top-left");
  case CubeAnchor::TopRight: return QStringLiteral("top-right");
  case CubeAnchor::BottomLeft: return QStringLiteral("bottom-left");
  case CubeAnchor::BottomRight: return QStringLiteral("bottom-right");
  }
  return QStringLiteral("top-right");
}

bool cubeAnchorFromName(const QString& name, CubeAnchor& anchor) {
  for (const CubeAnchor candidate :
       {CubeAnchor::TopLeft, CubeAnchor::TopRight, CubeAnchor::BottomLeft, CubeAnchor::BottomRight}) {
    if (name == cubeAnchorName(candidate)) {
      anchor = candidate;
      return true;
    }
  }
  return false;
}

QString cubePlaceText(const CubePlace& place) {
  return QStringLiteral("%1 %2 %3").arg(cubeAnchorName(place.anchor)).arg(place.dx).arg(place.dy);
}

CubePlace cubePlaceFromText(const QString& text) {
  const QStringList parts = text.simplified().split(QLatin1Char(' '), Qt::SkipEmptyParts);
  CubePlace place;
  if (parts.size() != 3 || !cubeAnchorFromName(parts.at(0), place.anchor)) {
    return {};
  }
  bool dxRead = false;
  bool dyRead = false;
  place.dx = parts.at(1).toInt(&dxRead);
  place.dy = parts.at(2).toInt(&dyRead);
  if (!dxRead || !dyRead || place.dx < 0 || place.dy < 0) {
    return {};
  }
  return place;
}

QRect cubeSquareAt(const CubePlace& place, const QRect& room, int size) {
  const int x = leftAnchor(place.anchor) ? room.left() + place.dx : room.left() + room.width() - place.dx - size;
  const int y = topAnchor(place.anchor) ? room.top() + place.dy : room.top() + room.height() - place.dy - size;
  return {x, y, size, size};
}

CubePlace cubePlaceOf(const QRect& square, const QRect& room) {
  // The nearest corner to the square's middle: the half of the free area
  // the middle is in, each way (the middle of the free area: the right and
  // the top, as the default).
  const bool left = 2 * square.left() + square.width() < 2 * room.left() + room.width();
  const bool top = 2 * square.top() + square.height() <= 2 * room.top() + room.height();
  CubePlace place;
  place.anchor = top ? (left ? CubeAnchor::TopLeft : CubeAnchor::TopRight)
                     : (left ? CubeAnchor::BottomLeft : CubeAnchor::BottomRight);
  place.dx = std::max(0, left ? square.left() - room.left()
                              : room.left() + room.width() - square.left() - square.width());
  place.dy = std::max(0, top ? square.top() - room.top() : room.top() + room.height() - square.top() - square.height());
  return place;
}

CubePlacement resolveCubePlace(const CubePlace& place, const QRect& room, const std::vector<CubeCard>& cards,
                               int size, const QRect& fallback) {
  CubePlacement out;
  if (size <= 0 || room.width() < size || room.height() < size) {
    out.square = fallback;
    out.noRoom = true;
    return out;
  }
  const QRect wanted = cubeSquareAt(place, room, size);
  const int minX = room.left();
  const int maxX = room.left() + room.width() - size;
  const int minY = room.top();
  const int maxY = room.top() + room.height() - size;
  const int x0 = std::clamp(wanted.left(), minX, maxX);
  const int y0 = std::clamp(wanted.top(), minY, maxY);
  out.clamped = x0 != wanted.left() || y0 != wanted.top();
  const QRect clamped(x0, y0, size, size);
  // The cards that reach into the free area; the one the square overlaps
  // most names the move.
  std::vector<const CubeCard*> inside;
  long long most = 0;
  for (const CubeCard& card : cards) {
    if (card.rect.isEmpty() || !card.rect.intersects(room)) {
      continue;
    }
    inside.push_back(&card);
    const long long covered = overlap(card.rect, clamped);
    if (covered > most) {
      most = covered;
      out.movedOff = card.name;
    }
  }
  if (most == 0) {
    out.square = clamped;
    return out;
  }
  // The nearest free place: each of its coordinates is the wanted one, an
  // edge of the free area, or flush with a card's edge (the nearest point
  // of a region bounded by axis-parallel edges).
  std::vector<int> xs{x0, minX, maxX};
  std::vector<int> ys{y0, minY, maxY};
  for (const CubeCard* card : inside) {
    xs.push_back(card->rect.left() - size);
    xs.push_back(card->rect.right() + 1);
    ys.push_back(card->rect.top() - size);
    ys.push_back(card->rect.bottom() + 1);
  }
  long long best = std::numeric_limits<long long>::max();
  QRect found;
  for (const int x : xs) {
    if (x < minX || x > maxX) {
      continue;
    }
    for (const int y : ys) {
      if (y < minY || y > maxY) {
        continue;
      }
      const QRect candidate(x, y, size, size);
      const bool clear = std::none_of(inside.begin(), inside.end(),
                                      [&candidate](const CubeCard* card) { return card->rect.intersects(candidate); });
      if (!clear) {
        continue;
      }
      const long long ddx = x - x0;
      const long long ddy = y - y0;
      const long long distance = ddx * ddx + ddy * ddy;
      if (distance < best) {
        best = distance;
        found = candidate;
      }
    }
  }
  if (found.isNull()) {
    out.square = fallback;
    out.noRoom = true;
    out.movedOff.clear();
    return out;
  }
  out.square = found;
  return out;
}

CubeSnap snapCubeSquare(const QRect& square, const QRect& room, int reach) {
  CubeSnap out;
  out.square = square;
  if (room.width() < square.width() || room.height() < square.height()) {
    return out;
  }
  const int minX = room.left();
  const int maxX = room.left() + room.width() - square.width();
  const int minY = room.top();
  const int maxY = room.top() + room.height() - square.height();
  int x = std::clamp(square.left(), minX, maxX);
  int y = std::clamp(square.top(), minY, maxY);
  if (x - minX <= reach) {
    x = minX;
    out.edges |= Qt::LeftEdge;
  } else if (maxX - x <= reach) {
    x = maxX;
    out.edges |= Qt::RightEdge;
  }
  if (y - minY <= reach) {
    y = minY;
    out.edges |= Qt::TopEdge;
  } else if (maxY - y <= reach) {
    y = maxY;
    out.edges |= Qt::BottomEdge;
  }
  out.square.moveTo(x, y);
  return out;
}

CubePlace steppedCubePlace(const QRect& square, const QRect& room, const QPoint& step) {
  if (room.width() < square.width() || room.height() < square.height()) {
    return cubePlaceOf(square, room);
  }
  const int x = std::clamp(square.left() + step.x(), room.left(), room.left() + room.width() - square.width());
  const int y = std::clamp(square.top() + step.y(), room.top(), room.top() + room.height() - square.height());
  return cubePlaceOf(QRect(x, y, square.width(), square.height()), room);
}

QRectF largestPartBeside(const QRectF& area, const QRectF& cube) {
  if (!cube.intersects(area)) {
    return area;
  }
  const QRectF parts[] = {
      QRectF(QPointF(area.left(), area.top()), QPointF(area.right(), cube.top())),            // above
      QRectF(QPointF(area.left(), cube.bottom() + 1.0), QPointF(area.right(), area.bottom())), // below
      QRectF(QPointF(area.left(), area.top()), QPointF(cube.left(), area.bottom())),           // left
      QRectF(QPointF(cube.right() + 1.0, area.top()), QPointF(area.right(), area.bottom())),   // right
  };
  QRectF largest;
  double most = -1.0;
  for (const QRectF& part : parts) {
    if (part.width() <= 0.0 || part.height() <= 0.0) {
      continue;
    }
    const double size = part.width() * part.height();
    if (size > most) {
      most = size;
      largest = part;
    }
  }
  return most > 0.0 ? largest : area;
}

QString cubePlaceKey() { return QStringLiteral("view/cubePlace"); }

CubePlace savedCubePlace() { return cubePlaceFromText(QSettings().value(cubePlaceKey()).toString()); }

bool saveCubePlace(const CubePlace& place) {
  if (savedCubePlace() == place) {
    return false;
  }
  {
    QSettings settings;
    settings.setValue(cubePlaceKey(), cubePlaceText(place));
  }
  emit CubePlaceNotifier::instance().cubePlaceChanged();
  return true;
}

CubePlaceNotifier& CubePlaceNotifier::instance() {
  static CubePlaceNotifier notifier;
  return notifier;
}

} // namespace mitcad
