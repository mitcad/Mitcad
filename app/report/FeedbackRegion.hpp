// SPDX-License-Identifier: MIT
#pragma once

// Send Feedback on a Region (mitcad#2616): the region a drag picks and its
// picture from the screens. Qt Gui only (the helpers are in app.unit); the
// overlay that takes the drag is RegionPicker.hpp, the command
// ReportCenter.hpp.

#include <functional>

#include <QImage>
#include <QList>
#include <QPoint>
#include <QRect>
#include <QString>

namespace mitcad::report {

// The least width and height of a region, in logical pixels: a smaller drag
// is a click, which cancels.
inline constexpr int kRegionMinSide = 8;

// The region a drag from `from` to `to` picks (global logical coordinates,
// in either direction): the rectangle between them, `from` and `to` its
// opposite corners, clipped to `screens` (the bounding box of its parts on
// them). Null for a click (a side under kRegionMinSide before or after the
// clip) or a drag outside every screen.
QRect regionFromDrag(const QPoint& from, const QPoint& to, const QList<QRect>& screens);

// The region's parts on each of `screens`, in their order (an empty
// rectangle for a screen it does not touch).
QList<QRect> regionParts(const QRect& region, const QList<QRect>& screens);

// The picture of `region` (global logical coordinates) from the screens, as
// the user sees it, separate windows and the OpenGL view included: each
// screen's part from QScreen::grabWindow(0, …), in full device pixels (the
// highest device pixel ratio of the screens it touches; a screen with a
// lower one scaled up). Null when no screen gave its part (no screen, or a
// system that refuses it: a Wayland session, macOS without the Screen
// Recording permission).
QImage grabScreenRegion(const QRect& region);

// A picture that shows nothing (mitcad#3961): null, or every pixel of one
// color, as a compositor or a view drawn by the graphics card can give the
// screen's grab (all black).
bool isBlankPicture(const QImage& image);

// The part of `window`, a picture of a window whose top-left corner is at
// `windowAt` (global logical coordinates; the picture in its own device
// pixel ratio), that `region` (global logical coordinates) covers, in
// device pixels with the ratio 1. Null when the region misses the window.
QImage cropWindowPicture(const QImage& window, const QPoint& windowAt, const QRect& region);

// The picture a region's form gets (mitcad#3961).
struct RegionPicture {
  QImage image;
  QString source; // where it came from, for the log
  bool blank = false; // the window's own picture showed nothing either
};

// The region's picture: the screen's grab `screen` (null when the screen was
// not read) unless it is blank (isBlankPicture), else `own()`: the window's
// own rendering of the region with the 3D view's frame in it. `blank` when
// what is kept shows nothing (a blank own picture, or no picture at all):
// the form says so and offers to try again instead of attaching it.
RegionPicture chooseRegionPicture(const QImage& screen, const std::function<QImage()>& own);

} // namespace mitcad::report
