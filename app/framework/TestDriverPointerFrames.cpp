// SPDX-License-Identifier: MIT
// The test step pointer-frames (mitcad#8159, GitHub mitcad/Mitcad#2161): pointer moves that
// come faster than the view's frames, there and part of the way back, and what
// each presented frame shows of them. With MITCAD_TEST_FRAME_HOLD_MS the frames
// take that much longer to reach the screen. Described in TestDriver.hpp.
#include "TestDriver.hpp"
#include "TestDriverSupport.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <iterator>
#include <memory>
#include <optional>
#include <vector>

#include <Graphic3d_Camera.hxx>
#include <gp_Dir.hxx>

#include <QDebug>
#include <QElapsedTimer>
#include <QOpenGLWidget>
#include <QPoint>
#include <QPointF>
#include <QPointer>
#include <QTimer>

#include "../OcctViewer.hpp"
#include "../sketch/SketchController.hpp"

namespace mitcad {

using namespace testdriver;

namespace {

const TestDriver::StepSpec kStepSpecs[] = {
    {"pointer-frames", 5, 6, TestDriver::kInputOfMain},
};

// One move a millisecond, as a fast mouse sends them: two thirds of them there,
// the rest back to the middle of the way.
constexpr int kMoves = 1200;
constexpr int kTurn = 800;
constexpr double kDegrees = 180.0 / 3.14159265358979323846;

struct Frame {
  int sent = 0;       // the moves sent before it was drawn
  QPoint at;          // the last of them
  double angle = 0.0; // the camera's direction from where it began (degrees)
  QPointF cursor;     // the place sketch mode worked with
  double ms = 0.0;    // when it was presented, from the first move on
};

struct Stream {
  QPoint from;
  QPoint to;
  int sent = 0;
  std::vector<QPoint> places; // the moves', in the window
  std::vector<Frame> frames;
  quint64 seen = 0; // the view's frames drawn, at the last one counted
  gp_Dir start;
  QElapsedTimer clock;
  QTimer ticks;
  QMetaObject::Connection presented;
  bool finished = false;

  ~Stream() { QObject::disconnect(presented); }
  QPoint place(int move) const {
    const double way = move <= kTurn ? static_cast<double>(move) / kTurn
                                     : 1.0 - 0.5 * static_cast<double>(move - kTurn) / (kMoves - kTurn);
    return QPoint(qRound(from.x() + way * (to.x() - from.x())), qRound(from.y() + way * (to.y() - from.y())));
  }
};

// The median time from one presented frame to the next (ms), so that a single
// late frame does not count; 0 for fewer than two.
double frameInterval(const Stream& stream) {
  std::vector<double> intervals;
  for (std::size_t i = 1; i < stream.frames.size(); ++i) {
    intervals.push_back(stream.frames[i].ms - stream.frames[i - 1].ms);
  }
  if (intervals.empty()) {
    return 0.0;
  }
  const auto middle = intervals.begin() + static_cast<std::ptrdiff_t>(intervals.size() / 2);
  std::nth_element(intervals.begin(), middle, intervals.end());
  return *middle;
}

double angleFrom(const OcctViewer& view, const gp_Dir& start) {
  return view.viewCamera()->Direction().Angle(start) * kDegrees;
}

// The angle the way there gave at a place along x, between its frames.
std::optional<double> angleAt(const std::vector<Frame>& there, int x) {
  for (std::size_t i = 1; i < there.size(); ++i) {
    const double a = there[i - 1].at.x();
    const double b = there[i].at.x();
    if (a != b && (x - a) * (x - b) <= 0.0) {
      return there[i - 1].angle + (there[i].angle - there[i - 1].angle) * (x - a) / (b - a);
    }
  }
  return std::nullopt;
}

// What is wrong with an orbit's frames; empty: nothing.
QString orbitProblem(const Stream& stream, double finalAngle) {
  constexpr double kNear = 1.0; // degrees; a frame's worth of moves is more
  std::vector<Frame> there{Frame{0, stream.from, 0.0, QPointF()}};
  int back = 0;
  for (const Frame& frame : stream.frames) {
    if (frame.sent <= kTurn) {
      if (frame.at.x() == there.back().at.x()) {
        continue;
      }
      if (frame.angle <= there.back().angle) {
        return QStringLiteral("the frame after move %1 did not turn on: %2 after %3 degrees")
            .arg(frame.sent).arg(frame.angle).arg(there.back().angle);
      }
      there.push_back(frame);
      continue;
    }
    // The first frame after the turn already goes back.
    const std::optional<double> expected = angleAt(there, frame.at.x());
    if (!expected) {
      continue; // farther than the last frame before the turn
    }
    ++back;
    if (std::abs(frame.angle - *expected) > kNear) {
      return QStringLiteral("the frame after move %1 shows %2 degrees, not the pointer's %3")
          .arg(frame.sent).arg(frame.angle).arg(*expected);
    }
  }
  if (there.size() < 4 || back < 1) {
    return QStringLiteral("too few frames: %1 there, %2 back").arg(there.size() - 1).arg(back);
  }
  const std::optional<double> expected = angleAt(there, stream.places.back().x());
  if (!expected || std::abs(finalAngle - *expected) > kNear) {
    return QStringLiteral("the view rests at %1 degrees, not the pointer's %2").arg(finalAngle).arg(expected.value_or(-1.0));
  }
  return QString();
}

// The same of sketch mode's: each frame shows a move sent since the last one.
QString sketchProblem(const Stream& stream, const QPoint& viewInWindow) {
  int before = 0;
  int shown = 0;
  for (const Frame& frame : stream.frames) {
    if (frame.sent == before) {
      continue;
    }
    int found = -1;
    for (int i = frame.sent - 1; i >= 0 && found < 0; --i) {
      if ((QPointF(stream.places[static_cast<std::size_t>(i)] - viewInWindow) - frame.cursor).manhattanLength() < 1.0) {
        found = i;
      }
    }
    if (found < before) {
      return QStringLiteral("the frame after move %1 shows move %2, older than the frame before it (%3)")
          .arg(frame.sent).arg(found + 1).arg(before);
    }
    before = frame.sent;
    ++shown;
  }
  return shown < 4 ? QStringLiteral("too few frames: %1").arg(shown) : QString();
}

} // namespace

const TestDriver::StepArea TestDriver::kPointerFrameSteps{
    kStepSpecs, std::size(kStepSpecs), &TestDriver::runPointerFrameStep};

void TestDriver::runPointerFrameStep(const QString&, const QStringList& a, int line) {
  const QString what = a.at(0);
  const bool orbit = what == QLatin1String("orbit");
  const bool drag = what == QLatin1String("drag");
  const QString entity = a.size() > 5 ? a.at(5) : QString();
  double c[4] = {0, 0, 0, 0};
  bool ok = orbit || drag || what == QLatin1String("move");
  for (int i = 0; i < 4; ++i) {
    ok = ok && toNumber(a.at(i + 1), c[i]);
  }
  const QPointer<OcctViewer> view(qobject_cast<OcctViewer*>(viewer()));
  if (!ok || view == nullptr || !view->isValid() || m_main == nullptr) {
    fail(line, QStringLiteral("pointer-frames orbit|move|drag <x1> <y1> <x2> <y2> [entity] requires a drawn 3D view"));
    return;
  }
  auto* controller = m_main->findChild<sketch::SketchController*>();
  const auto stream = std::make_shared<Stream>();
  if (orbit) {
    const auto place = [&view, this](double x, double y) {
      return view->mapTo(topWindow(), QPoint(qRound(view->width() * x / 100.0), qRound(view->height() * y / 100.0)));
    };
    stream->from = place(c[0], c[1]);
    stream->to = place(c[2], c[3]);
  } else if (controller == nullptr || !controller->isActive() || !sketchPoint(c[0], c[1], stream->from) ||
             !sketchPoint(c[2], c[3], stream->to)) {
    fail(line, QStringLiteral("pointer-frames %1 requires a sketch in the view").arg(what));
    return;
  }
  const Qt::MouseButton button = orbit ? Qt::MiddleButton : drag ? Qt::LeftButton : Qt::NoButton;
  const Qt::KeyboardModifiers keys = orbit ? Qt::ShiftModifier : Qt::NoModifier;
  view->settleCamera();
  stream->start = view->viewCamera()->Direction();
  stream->seen = view->framesDrawn();
  sendMouse(QEvent::MouseMove, stream->from, Qt::NoButton, Qt::NoButton, keys);
  if (button != Qt::NoButton) {
    sendMouse(QEvent::MouseButtonPress, stream->from, button, button, keys);
  }
  Stream* const s = stream.get(); // the connections end with it
  const QPointer<sketch::SketchController> sketch(orbit ? nullptr : controller);
  stream->presented = connect(view.data(), &QOpenGLWidget::frameSwapped, this, [view, sketch, s] {
    if (view == nullptr || s->sent == 0 || s->finished || view->framesDrawn() == s->seen) {
      return;
    }
    s->seen = view->framesDrawn();
    s->frames.push_back(Frame{s->sent, s->places.back(), angleFrom(*view, s->start),
                              sketch != nullptr ? sketch->cursor() : QPointF(),
                              static_cast<double>(s->clock.nsecsElapsed()) / 1.0e6});
  });
  // A tick gives every move of the time gone by, one event each: a frame held
  // back leaves the moves of its time waiting, as in the system's queue.
  stream->clock.start();
  stream->ticks.setTimerType(Qt::PreciseTimer);
  connect(&stream->ticks, &QTimer::timeout, this, [this, s, button, keys] {
    const int due = std::min(kMoves, static_cast<int>(s->clock.elapsed()));
    while (s->sent < due) {
      ++s->sent;
      s->places.push_back(s->place(s->sent));
      sendMouse(QEvent::MouseMove, s->places.back(), Qt::NoButton, button, keys);
    }
    if (s->sent == kMoves) {
      s->ticks.stop();
      if (button != Qt::NoButton) {
        sendMouse(QEvent::MouseButtonRelease, s->places.back(), button, Qt::NoButton, keys);
      }
      s->finished = true;
    }
  });
  stream->ticks.start(1);
  whenReady(
      [this, stream, view, sketch, entity] {
        if (!stream->finished || view == nullptr || view->isNavigating()) {
          return false;
        }
        m_waitDetail = sketch != nullptr ? sketch->hover() : QString();
        return entity.isEmpty() || m_waitDetail == entity;
      },
      60, QStringLiteral("the view did not come to rest%1").arg(entity.isEmpty() ? QString() : QStringLiteral(" over ") + entity),
      [this, stream, view, what, orbit, line] {
        if (view == nullptr) {
          fail(line, QStringLiteral("the 3D view is gone"));
          return;
        }
        const double finalAngle = angleFrom(*view, stream->start);
        const QString problem = orbit ? orbitProblem(*stream, finalAngle)
                                      : sketchProblem(*stream, view->mapTo(topWindow(), QPoint(0, 0)));
        qInfo().noquote() << QStringLiteral("TestDriver: pointer-frames %1: %2 moves, %3 frames, at rest %4 degrees, a frame every %5 ms")
                                 .arg(what).arg(stream->sent).arg(stream->frames.size()).arg(finalAngle, 0, 'f', 2)
                                 .arg(frameInterval(*stream), 0, 'f', 2);
        if (!problem.isEmpty()) {
          fail(line, QStringLiteral("pointer-frames %1: %2").arg(what, problem));
        }
      });
}

} // namespace mitcad
