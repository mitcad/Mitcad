// SPDX-License-Identifier: MIT
// A precision touchpad's contact reports turned into the three-finger
// scroll (mitcad#3624, the Windows part of GitHub mitcad/Mitcad#1084):
// plain C++, so that app.unit feeds it synthesized reports on every
// platform. The Windows backend (platform/windows/PrecisionTouchpadWindows.cpp)
// decodes each HID input report of the touchpad's top-level collection
// (digitizer page 0x0D, usage 0x05) with the HID parser into a
// TouchpadReport: its contact count and, per finger collection, the tip
// switch, the contact identifier and X and Y in millimeters. Here:
// - TouchpadFrameAssembler: the reports of one scan as one frame of
//   contacts. A touchpad in hybrid mode sends a scan's contacts over
//   several reports, the contact count in the first and 0 in the rest; one
//   in parallel mode sends them in one report, its unused finger slots
//   after the counted ones.
// - ThreeFingerTracker: the frames as the slide's begin, its steps and its
//   end, in pixels: exactly three fingers down, their mean motion between
//   frames, begun only after they traveled kThreeFingerStartMillimeters
//   (a hand resting on the pad, or its jitter, moves nothing); a finger
//   lifted or added ends it, and a finger replaced in one frame only
//   starts the motion again from where the fingers are.
#pragma once

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <vector>

namespace mitcad {

// One finger slot of a report: the tip switch (the finger on the pad), the
// contact identifier (the same while the finger stays down) and where it
// is, in millimeters from the pad's top left corner.
struct TouchpadContact {
  int id = 0;
  bool tip = false;
  double x = 0.0;
  double y = 0.0;
};

// One HID input report: its contact count (0 in a hybrid scan's later
// reports) and its finger slots in the order of their collections.
struct TouchpadReport {
  int contactCount = 0;
  std::vector<TouchpadContact> contacts;
};

// Millimeters per logical unit of a touchpad's X or Y, from its value
// capabilities: the logical and the physical range, the HID unit (0x11:
// centimeters, SI linear; 0x13: inches, English linear) and the unit
// exponent as its four-bit code (0 to 7, then 8 to 15 for -8 to -1). 0
// when the range or the unit says nothing usable.
inline double touchpadMillimetersPerUnit(long logicalMin, long logicalMax, long physicalMin, long physicalMax,
                                         unsigned long unit, unsigned long exponentCode) {
  if (logicalMax <= logicalMin || physicalMax <= physicalMin) {
    return 0.0;
  }
  double millimeters = 0.0;
  if ((unit & 0xFFu) == 0x11u) {
    millimeters = 10.0; // a centimeter
  } else if ((unit & 0xFFu) == 0x13u) {
    millimeters = 25.4; // an inch
  } else {
    return 0.0;
  }
  const int code = static_cast<int>(exponentCode & 0x0Fu);
  const int exponent = code < 8 ? code : code - 16;
  const double physical = static_cast<double>(physicalMax - physicalMin) * std::pow(10.0, exponent) * millimeters;
  return physical / static_cast<double>(logicalMax - logicalMin);
}

// The reports of one scan as a frame of contacts.
class TouchpadFrameAssembler {
public:
  // Adds a report; true with `frame` set when it completed a scan. A report
  // that counts its contacts begins a scan (dropping an unfinished one); one
  // that counts none continues the open scan, or is a scan without contacts
  // when none is open.
  bool add(const TouchpadReport& report, std::vector<TouchpadContact>& frame) {
    if (report.contactCount > 0) {
      m_pending.clear();
      m_expected = static_cast<std::size_t>(report.contactCount);
    } else if (m_expected == 0) {
      frame.clear();
      return true;
    }
    for (const TouchpadContact& contact : report.contacts) {
      if (m_pending.size() >= m_expected) {
        break; // the unused slots after the counted contacts
      }
      m_pending.push_back(contact);
    }
    if (m_pending.size() < m_expected) {
      return false;
    }
    frame = m_pending;
    m_pending.clear();
    m_expected = 0;
    return true;
  }

  void reset() {
    m_pending.clear();
    m_expected = 0;
  }

private:
  std::vector<TouchpadContact> m_pending;
  std::size_t m_expected = 0;
};

// The slide's travel before it begins, in millimeters: under it the fingers
// only rest or shake.
constexpr double kThreeFingerStartMillimeters = 1.5;
// The slide's pixels per millimeter the fingers move: the step that the
// view's two-finger scroll takes in pixels (OcctViewer::scrollStep),
// before the trackpad speed of Preferences › Navigation.
constexpr double kTouchpadPixelsPerMillimeter = 6.0;

// What a frame did to the three-finger slide: nothing, its begin (with the
// travel that began it), a step, or its end. dx and dy in pixels, the
// fingers' own direction (right and down positive).
struct ThreeFingerStep {
  enum class Kind { None, Begin, Move, End };
  Kind kind = Kind::None;
  double dx = 0.0;
  double dy = 0.0;
};

class ThreeFingerTracker {
public:
  explicit ThreeFingerTracker(double pixelsPerMillimeter = kTouchpadPixelsPerMillimeter,
                              double startMillimeters = kThreeFingerStartMillimeters)
      : m_pixelsPerMillimeter(pixelsPerMillimeter), m_startMillimeters(startMillimeters) {}

  // A frame of the pad's contacts (lifted ones with the tip switch off).
  ThreeFingerStep frame(const std::vector<TouchpadContact>& contacts) {
    std::vector<TouchpadContact> down;
    for (const TouchpadContact& contact : contacts) {
      if (contact.tip) {
        down.push_back(contact);
      }
    }
    if (down.size() != 3) {
      const bool was = m_sliding;
      reset();
      return was ? ThreeFingerStep{ThreeFingerStep::Kind::End, 0.0, 0.0} : ThreeFingerStep{};
    }
    std::sort(down.begin(), down.end(),
              [](const TouchpadContact& a, const TouchpadContact& b) { return a.id < b.id; });
    bool same = m_touching;
    for (std::size_t index = 0; same && index < down.size(); ++index) {
      same = down[index].id == m_fingers[index].id;
    }
    if (!same) {
      // Three fingers came down, or one was replaced: the motion starts
      // from here.
      m_fingers = down;
      if (!m_touching) {
        m_travelX = 0.0;
        m_travelY = 0.0;
      }
      m_touching = true;
      return {};
    }
    double dx = 0.0;
    double dy = 0.0;
    for (std::size_t index = 0; index < down.size(); ++index) {
      dx += down[index].x - m_fingers[index].x;
      dy += down[index].y - m_fingers[index].y;
    }
    dx /= 3.0;
    dy /= 3.0;
    m_fingers = down;
    if (!m_sliding) {
      m_travelX += dx;
      m_travelY += dy;
      if (std::hypot(m_travelX, m_travelY) < m_startMillimeters) {
        return {};
      }
      m_sliding = true;
      return {ThreeFingerStep::Kind::Begin, m_travelX * m_pixelsPerMillimeter, m_travelY * m_pixelsPerMillimeter};
    }
    if (dx == 0.0 && dy == 0.0) {
      return {};
    }
    return {ThreeFingerStep::Kind::Move, dx * m_pixelsPerMillimeter, dy * m_pixelsPerMillimeter};
  }

  // Whether the slide has begun and not ended.
  bool sliding() const { return m_sliding; }

  void reset() {
    m_fingers.clear();
    m_travelX = 0.0;
    m_travelY = 0.0;
    m_touching = false;
    m_sliding = false;
  }

private:
  double m_pixelsPerMillimeter;
  double m_startMillimeters;
  std::vector<TouchpadContact> m_fingers; // the last frame's three, by id
  double m_travelX = 0.0;
  double m_travelY = 0.0;
  bool m_touching = false;
  bool m_sliding = false;
};

// The fingers on the pad in a frame: its contacts with the tip switch on.
inline int touchpadFingersDown(const std::vector<TouchpadContact>& contacts) {
  return static_cast<int>(
      std::count_if(contacts.begin(), contacts.end(), [](const TouchpadContact& contact) { return contact.tip; }));
}

// After two fingers lift, the scroll's last wheel messages may still come
// this long (milliseconds), and the messages of the scroll's coasting no
// further apart than kTwoFingerGapMilliseconds.
constexpr long long kTwoFingerLiftMilliseconds = 150;
constexpr long long kTwoFingerGapMilliseconds = 100;

// The default mapping's two-finger pan on Windows (mitcad#3794, GitHub
// mitcad/Mitcad#1312): Windows gives a precision touchpad's two-finger
// scroll as wheel messages that a mouse wheel could send, so the touchpad's
// own frames tell them apart. A wheel message is the two-finger scroll's
// while exactly two fingers are down, within kTwoFingerLiftMilliseconds of
// their lifting, or within kTwoFingerGapMilliseconds of the last message
// taken for it (the scroll coasting on); any other one, a mouse wheel's on
// a machine with both, is the wheel's. Times in milliseconds of one steady
// clock.
class TwoFingerScrollWatch {
public:
  // A frame of the pad: how many fingers are down.
  void frame(int fingersDown, long long milliseconds) {
    if (fingersDown == 2) {
      m_two = true;
    } else if (m_two) {
      m_two = false;
      m_liftedAt = milliseconds;
      m_lifted = true;
    }
  }

  // A wheel message now: true when it is the two-finger scroll's.
  bool wheel(long long milliseconds) {
    const bool afterLift = m_lifted && milliseconds - m_liftedAt <= kTwoFingerLiftMilliseconds;
    const bool coasting = m_scrolling && milliseconds - m_lastScroll <= kTwoFingerGapMilliseconds;
    m_scrolling = m_two || afterLift || coasting;
    if (m_scrolling) {
      m_lastScroll = milliseconds;
    }
    return m_scrolling;
  }

private:
  bool m_two = false;
  bool m_lifted = false;
  long long m_liftedAt = 0;
  bool m_scrolling = false;
  long long m_lastScroll = 0;
};

} // namespace mitcad
