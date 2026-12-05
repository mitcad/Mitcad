// SPDX-License-Identifier: MIT
#pragma once

// Mouse gestures (mitcad#3225, GitHub mitcad/Mitcad#968): the right button
// dragged in one of eight directions and released runs the command the
// user gave that direction on Preferences › Navigation's Mouse Gestures
// tab. Off until the user turns them on; every direction unassigned at
// first. Which drag is the gesture depends on the navigation scheme
// (mouseGestureKeys in Navigation.hpp): the plain right drag where the
// scheme leaves it free, Ctrl + right drag where the right drag moves the
// camera; the camera's own drags come first. OcctViewer follows a press
// with MouseGestureTracker and draws MouseGestureGuide while the button is
// held; MainWindow runs the command.

#include <array>
#include <cmath>
#include <cstddef>
#include <optional>

#include <QCoreApplication>
#include <QPointF>
#include <QSettings>
#include <QString>
#include <Qt>

namespace mitcad {

// The eight directions, counterclockwise from the right as the screen shows
// them: Right, Up right, Up, Up left, Left, Down left, Down, Down right.
constexpr int kMouseGestureDirections = 8;

// A direction's id in the settings (`mouseGestures/<id>`) and the logs.
inline const char* mouseGestureDirectionId(int direction) {
  static const char* const ids[kMouseGestureDirections] = {"right", "up-right", "up",        "up-left",
                                                           "left",  "down-left", "down",     "down-right"};
  return direction >= 0 && direction < kMouseGestureDirections ? ids[direction] : "";
}

// A direction's name as Preferences and the guide show it.
inline QString mouseGestureDirectionName(int direction) {
  static const char* const names[kMouseGestureDirections] = {
      QT_TRANSLATE_NOOP("MouseGestures", "Right"),     QT_TRANSLATE_NOOP("MouseGestures", "Up right"),
      QT_TRANSLATE_NOOP("MouseGestures", "Up"),        QT_TRANSLATE_NOOP("MouseGestures", "Up left"),
      QT_TRANSLATE_NOOP("MouseGestures", "Left"),      QT_TRANSLATE_NOOP("MouseGestures", "Down left"),
      QT_TRANSLATE_NOOP("MouseGestures", "Down"),      QT_TRANSLATE_NOOP("MouseGestures", "Down right")};
  return direction >= 0 && direction < kMouseGestureDirections
             ? QCoreApplication::translate("MouseGestures", names[direction])
             : QString();
}

// The direction of a drag by `delta` in widget coordinates (y down): the
// nearest of the eight, each 45° wide.
inline int mouseGestureDirectionOf(const QPointF& delta) {
  constexpr double pi = 3.14159265358979323846;
  const double angle = std::atan2(-delta.y(), delta.x()); // up is positive
  const int sector = int(std::lround(angle / (pi / 4.0)));
  return ((sector % kMouseGestureDirections) + kMouseGestureDirections) % kMouseGestureDirections;
}

struct MouseGestureSettings {
  // Off by default (`mouseGestures/enabled`): the right drag is as before.
  bool enabled = false;
  // A command id per direction (`mouseGestures/<direction id>`), empty for
  // none: all empty by default.
  std::array<QString, kMouseGestureDirections> commands;

  bool anyAssigned() const {
    for (const QString& id : commands) {
      if (!id.isEmpty()) {
        return true;
      }
    }
    return false;
  }
  // Whether a press may start a gesture: on, and some direction runs a
  // command.
  bool active() const { return enabled && anyAssigned(); }
  QString command(int direction) const {
    return direction >= 0 && direction < kMouseGestureDirections ? commands[std::size_t(direction)] : QString();
  }
  bool operator==(const MouseGestureSettings& other) const {
    return enabled == other.enabled && commands == other.commands;
  }
  bool operator!=(const MouseGestureSettings& other) const { return !(*this == other); }
};

inline void loadMouseGestureSettings(const QSettings& store, MouseGestureSettings& settings) {
  const QString prefix = QStringLiteral("mouseGestures/");
  settings.enabled = store.value(prefix + QStringLiteral("enabled"), false).toBool();
  for (int direction = 0; direction < kMouseGestureDirections; ++direction) {
    settings.commands[std::size_t(direction)] =
        store.value(prefix + QLatin1String(mouseGestureDirectionId(direction))).toString().trimmed();
  }
}

// An unassigned direction is no key, so that the settings list only what
// the user chose.
inline void saveMouseGestureSettings(QSettings& store, const MouseGestureSettings& settings) {
  const QString prefix = QStringLiteral("mouseGestures/");
  store.setValue(prefix + QStringLiteral("enabled"), settings.enabled);
  for (int direction = 0; direction < kMouseGestureDirections; ++direction) {
    const QString key = prefix + QLatin1String(mouseGestureDirectionId(direction));
    const QString id = settings.commands[std::size_t(direction)].trimmed();
    if (id.isEmpty()) {
      store.remove(key);
    } else {
      store.setValue(key, id);
    }
  }
}

// One gesture from the right button's press to its release, without Qt
// widgets (unit-tested in tests/mouse_gestures.cpp). A press arms it when
// the right button alone goes down with the gesture's keys; a move past
// `threshold` (the view's drag distance) makes it a drag, for which the
// guide shows; the release then gives the direction when it ended at least
// `reach` from the press (nearer: no direction, nothing runs). Another
// button, a move without the right button, or cancel() interrupt it: it
// gives nothing then. A press that does not arm it changes nothing, so a
// click stays a click.
class MouseGestureTracker {
public:
  enum class State { Idle, Armed, Dragging };

  explicit MouseGestureTracker(double threshold = 4.0, double reach = 16.0) : m_threshold(threshold), m_reach(reach) {}

  // A press: `keys` are the keys held with it, `trigger` the gesture's
  // keys in the scheme now (none: no gesture), `allowed` whether the view
  // takes a gesture now (an idle view, gestures on). True when it armed.
  bool press(Qt::MouseButton button, Qt::MouseButtons buttons, Qt::KeyboardModifiers keys,
             std::optional<Qt::KeyboardModifiers> trigger, bool allowed, const QPointF& at) {
    if (m_state != State::Idle) {
      cancel(); // another button pressed during a gesture: interrupted
      return false;
    }
    const auto anyKey = Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier;
    if (!allowed || !trigger || button != Qt::RightButton || buttons != Qt::RightButton ||
        (keys & anyKey) != *trigger) {
      return false;
    }
    m_state = State::Armed;
    m_origin = at;
    m_at = at;
    return true;
  }
  // A move with `buttons` held: true while the gesture goes on as a drag
  // (the guide shows); a move without the right button alone interrupts it.
  bool move(const QPointF& at, Qt::MouseButtons buttons) {
    if (m_state == State::Idle) {
      return false;
    }
    if (buttons != Qt::RightButton) {
      cancel();
      return false;
    }
    m_at = at;
    if (m_state == State::Armed && distance() > m_threshold) {
      m_state = State::Dragging;
    }
    return m_state == State::Dragging;
  }
  // A release: the direction the gesture chose, or none (not a gesture, a
  // still click, a drag that came back to its press, an interrupted one).
  std::optional<int> release(Qt::MouseButton button, Qt::MouseButtons buttons, const QPointF& at) {
    if (m_state == State::Idle || button != Qt::RightButton) {
      if (m_state != State::Idle) {
        cancel();
      }
      return std::nullopt;
    }
    m_at = at;
    const bool dragged = m_state == State::Dragging || distance() > m_threshold;
    const std::optional<int> chosen = dragged && buttons == Qt::NoButton ? pointed() : std::nullopt;
    m_state = State::Idle;
    return chosen;
  }
  void cancel() { m_state = State::Idle; }

  State state() const { return m_state; }
  bool armed() const { return m_state != State::Idle; }
  bool dragging() const { return m_state == State::Dragging; }
  QPointF origin() const { return m_origin; }
  QPointF position() const { return m_at; }
  double reach() const { return m_reach; }
  // The direction the pointer points at from the press now: none while it
  // is nearer than `reach`.
  std::optional<int> pointed() const {
    if (distance() < m_reach) {
      return std::nullopt;
    }
    return mouseGestureDirectionOf(m_at - m_origin);
  }

private:
  double distance() const {
    const QPointF delta = m_at - m_origin;
    return std::hypot(delta.x(), delta.y());
  }
  double m_threshold;
  double m_reach;
  State m_state = State::Idle;
  QPointF m_origin;
  QPointF m_at;
};

} // namespace mitcad
