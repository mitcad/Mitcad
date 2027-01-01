// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>

#include <QObject>
#include <QPointF>
#include <QSizeF>
#include <QString>

#include <AIS_InteractiveContext.hxx>

#include "FrameRate.hpp"
#include "NavigationTiming.hpp"
#include "ViewCard.hpp"

class QTimer;

namespace mitcad {

class OcctViewer;

// Preferences › Diagnostics › Show frame rate (mitcad#7962,
// `diagnostics/showFrameRate`): off unless turned on.
bool frameRateShown();
// Saves the choice and tells every view.
void setFrameRateShown(bool shown);

class FrameRateNotifier : public QObject {
  Q_OBJECT

public:
  static FrameRateNotifier& instance();

signals:
  void shownChanged(bool shown);
};

// The frame rate line of one 3D view (app/command-notes/frame-rate-line.md):
// "58 fps · 17.2 ms · MitCad 6.4 ms" (FrameRate.hpp) in the upper left corner
// of the view's free area, on a card as the view's labels have. It lives
// while the setting is on.
//
// It must not slow what it measures: a small picture that OCCT draws with the
// view's own frames (ViewCard), painted again only when its text or its look
// changes, no widget over the view and no picture of the view's size. It asks
// for a frame only where a motion's final numbers or its place changed.
class FrameRateLine : public QObject {
  Q_OBJECT

public:
  // `frame` asks the view for a frame.
  FrameRateLine(OcctViewer& viewer, occ::handle<AIS_InteractiveContext> context, std::function<void()> frame);
  // Out of the view for good, before it is deleted; the caller asks for the
  // frame without it.
  void remove();

  // The model moves in the next frame (a drag, a playback, a simulation).
  void modelMoves() { m_modelMoves = true; }
  // A navigation began, or ended with its frames' timing.
  void navigationStarted();
  void navigationEnded(const NavigationTiming& timing);
  // What floats over the view moved: a frame where the line must too.
  void followPlace();
  // Before OCCT draws a frame, at `nowMs` of the view's clock: painted and
  // placed anew where something changed.
  void beforeFrame(double nowMs);
  // The frame that began at `beganMs` took `drawMs` to draw; whether it is a
  // navigation's, and whether it showed the camera moved.
  void frameDrawn(double beganMs, double drawMs, bool navigating, bool cameraMoved);

  // Out of a picture of the view (true when it was shown), and back.
  bool takeOut();
  void putBack();

private:
  QString text() const;
  static QString numbers(const FrameRate& rate);
  void ended(const NavigationTiming& timing);
  void modelRests();
  QSizeF cardSize() const;
  std::optional<QPointF> place(const QSizeF& size) const;
  void paint();
  void log();

  OcctViewer& m_viewer;
  occ::handle<AIS_InteractiveContext> m_context;
  std::function<void()> m_frame;
  occ::handle<ViewCard> m_card;
  FrameRateMeter m_meter;
  // A model that moves in a still view, timed as a navigation is; the timer
  // ends that motion.
  NavigationTiming m_modelTiming;
  QTimer* m_modelTimer = nullptr;
  bool m_modelMoves = false;
  bool m_navigating = false;
  // The navigation moved the camera or the model: a click, which holds a
  // button as a drag does, is no motion.
  bool m_navigationMoved = false;
  bool m_takenOut = false;
  // As painted and placed.
  QString m_painted;
  QString m_font;
  qint64 m_palette = 0;
  qreal m_ratio = 0.0;
  QSizeF m_size;
  std::optional<QPointF> m_at;
  int m_height = 0;
  QString m_logged;
};

} // namespace mitcad
