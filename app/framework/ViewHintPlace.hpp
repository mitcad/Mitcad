// SPDX-License-Identifier: MIT
#pragma once

#include <algorithm>
#include <cmath>
#include <functional>
#include <utility>
#include <vector>

#include <QMargins>
#include <QRectF>
#include <QSizeF>

namespace mitcad {

// Where the pill of a running command's view hint goes in the 3D view
// (Inspection::viewHint, mitcad#394; ManipulatorOverlay), in the view's
// coordinates (mitcad#2190): its top kViewHintTop below the part of the view
// that the cards floating over it cover (OcctViewer::overlayInsets: the
// Floating layout's title row and toolbar panel; none in the Docked layout,
// where the pill keeps its place 16 px from the view's top), and below the
// view's banner (ModeBanner) when one shows (`banner` not empty, the
// banner's rectangle in the view), kViewHintGap under it; centered between
// the left and the right insets and at most as wide as the room there
// (12 px from each side, as the banner; at least 120 px). `pill` is the
// size the pill wants: its text with the padding.
// The rendered view's message (RenderMode::placeMessage, mitcad#3054) goes
// the same way, at most 520 px wide, with `banner` the banner and a shown
// view hint together, so that it keeps below both.
constexpr double kViewHintTop = 16.0;
constexpr double kViewHintGap = 6.0;
constexpr double kViewHintSide = 12.0;

inline QRectF viewHintRect(const QSizeF& view, const QMargins& insets, const QRectF& banner, const QSizeF& pill) {
  const double left = insets.left() + kViewHintSide;
  const double room = std::max(120.0, view.width() - insets.left() - insets.right() - 2.0 * kViewHintSide);
  const double width = std::min(room, pill.width());
  double top = insets.top() + kViewHintTop;
  if (!banner.isEmpty()) {
    top = std::max(top, banner.bottom() + kViewHintGap);
  }
  return {left + (room - width) / 2.0, top, width, pill.height()};
}

// The orientation cube's corner moved by the user (mitcad#3347,
// OcctViewer::movedCubeArea; empty at the default place, where the cards
// and the insets keep the hint clear of it): a hint or message whose span
// across meets the corner's and whose top lies within it goes kViewHintGap
// below the corner.
inline QRectF belowMovedCube(QRectF place, const QRectF& cube) {
  if (cube.isEmpty()) {
    return place;
  }
  const bool across = place.left() < cube.right() && place.right() > cube.left();
  const double bottom = place.top() + std::max(1.0, place.height());
  if (across && place.top() < cube.bottom() && bottom > cube.top()) {
    place.moveTop(cube.bottom() + kViewHintGap);
  }
  return place;
}

// A command's view hint in the free room between what floats over the view
// (mitcad#5568): the cards over it (OcctViewer::coveredRects), the
// orientation cube's corner with its Home button and arrows
// (OcctViewer::cubeControlRects), and a moved cube; `obstacles` in the
// view's coordinates. Its top is viewHintRect's (below the insets' top and
// the banner). In the band from there down as tall as the pill, the parts
// of the room between the side insets that no obstacle meets (kViewHintGap
// around each): the pill keeps its whole one-line width (`pill`) in the
// part nearest the room's middle where it fits, centred as near the middle
// as that part lets it; where no part fits it whole, it takes the widest
// part and wraps its text there, as tall as `heightFor(width)` says (the
// pill's height with its text wrapped at that width). A widest part
// narrower than kViewHintMinWidth (or the whole pill, if narrower) moves the
// band down to the nearest bottom of what is in its way, where the room
// next changes (mitcad#5724: not below the lowest one, which in a narrow
// Floating window was a tall card at the side, so that the free room below
// the Browser card was passed over and the pill fell back over the Browser
// and the cube's Home button). Never elided: where no band has room, the
// pill is viewHintRect's, wrapped to its width.
constexpr double kViewHintMinWidth = 160.0;

inline QRectF freeViewHintRect(const QSizeF& view, const QMargins& insets, const QRectF& banner, const QSizeF& pill,
                               const std::function<double(double)>& heightFor,
                               const std::vector<QRectF>& obstacles) {
  const double left = insets.left() + kViewHintSide;
  const double right = view.width() - insets.right() - kViewHintSide;
  const double middle = (left + right) / 2.0;
  const double least = std::min(pill.width(), kViewHintMinWidth);
  const double floor = view.height() - insets.bottom();
  const auto wrapped = [&heightFor, &pill](double width) {
    return width >= pill.width() ? pill.height() : std::max(pill.height(), heightFor(width));
  };
  double top = viewHintRect(view, insets, banner, pill).top();
  for (int step = 0; step < 64 && top < floor; ++step) {
    double height = pill.height();
    double below = -1.0; // the nearest bottom in the band's way, where it moves down to
    for (int pass = 0; pass < 6; ++pass) {
      // The free parts of the band [top, top + height].
      std::vector<std::pair<double, double>> spans{{left, right}};
      below = -1.0;
      for (const QRectF& obstacle : obstacles) {
        if (obstacle.isEmpty() || obstacle.bottom() + kViewHintGap <= top ||
            obstacle.top() - kViewHintGap >= top + height) {
          continue;
        }
        below = below < 0.0 ? obstacle.bottom() : std::min(below, obstacle.bottom());
        const double from = obstacle.left() - kViewHintGap;
        const double to = obstacle.right() + kViewHintGap;
        std::vector<std::pair<double, double>> rest;
        for (const auto& [a, b] : spans) {
          if (to <= a || from >= b) {
            rest.emplace_back(a, b);
            continue;
          }
          if (from > a) {
            rest.emplace_back(a, from);
          }
          if (to < b) {
            rest.emplace_back(to, b);
          }
        }
        spans = std::move(rest);
      }
      // The part nearest the middle where the whole line fits, else the
      // widest.
      const std::pair<double, double>* chosen = nullptr;
      double chosenOff = 0.0;
      for (const auto& span : spans) {
        if (span.second - span.first < pill.width()) {
          continue;
        }
        const double x = std::clamp(middle - pill.width() / 2.0, span.first, span.second - pill.width());
        const double off = std::abs(x + pill.width() / 2.0 - middle);
        if (chosen == nullptr || off < chosenOff) {
          chosen = &span;
          chosenOff = off;
        }
      }
      if (chosen == nullptr) {
        for (const auto& span : spans) {
          if (chosen == nullptr || span.second - span.first > chosen->second - chosen->first) {
            chosen = &span;
          }
        }
      }
      if (chosen == nullptr || chosen->second - chosen->first < least) {
        break; // no room in this band: below what is in its way
      }
      const double width = std::min(pill.width(), chosen->second - chosen->first);
      const double needed = wrapped(width);
      if (needed <= height) {
        const double x = std::clamp(middle - width / 2.0, chosen->first, chosen->second - width);
        return {x, top, width, needed};
      }
      height = needed; // wrapped taller: the band again at that height
    }
    if (below + kViewHintGap <= top) {
      break; // nothing in its way, and still no room: the view is too narrow
    }
    top = below + kViewHintGap;
  }
  QRectF place = viewHintRect(view, insets, banner, pill);
  place.setHeight(wrapped(place.width()));
  return place;
}

} // namespace mitcad
