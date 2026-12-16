// SPDX-License-Identifier: MIT
// The three-finger scroll from a precision touchpad's reports (mitcad#3624,
// GitHub mitcad/Mitcad#1084), without a touchpad: synthesized contact
// reports through the frames (a hybrid touchpad's scan over two reports, a
// parallel one's unused slots) and the slide (one, two and three contacts,
// a contact lifting mid-scroll, a fourth finger, a finger replaced, the
// jitter threshold), the descriptor's scale to millimeters, the slide's
// steps handed to a widget as pan gestures, the Three-finger scroll row's
// offer on each platform, and the row bound to Orbit; where a recognized
// two-finger scroll goes in each scheme (mitcad#4327).
#include "UnitTests.hpp"

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <QEvent>
#include <QNativeGestureEvent>
#include <QPointF>
#include <QString>
#include <QWidget>

#include "platform/PrecisionTouchpad.hpp"
#include "platform/PrecisionTouchpadReports.hpp"
#include "view/Navigation.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "precision_touchpad.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

using mitcad::ThreeFingerStep;
using mitcad::ThreeFingerTracker;
using mitcad::TouchpadContact;
using mitcad::TouchpadFrameAssembler;
using mitcad::TouchpadReport;
using Kind = ThreeFingerStep::Kind;

bool nearly(double a, double b, double tolerance = 1e-9) { return std::abs(a - b) <= tolerance; }

TouchpadContact finger(int id, double x, double y, bool tip = true) {
  TouchpadContact contact;
  contact.id = id;
  contact.tip = tip;
  contact.x = x;
  contact.y = y;
  return contact;
}

// A scan of `contacts` as a hybrid touchpad sends it: two finger slots per
// report, the contact count in the first report only, a stale slot filling
// the last report.
std::vector<TouchpadReport> hybridScan(const std::vector<TouchpadContact>& contacts) {
  std::vector<TouchpadReport> reports;
  for (std::size_t first = 0; first < contacts.size() || first == 0; first += 2) {
    TouchpadReport report;
    report.contactCount = first == 0 ? static_cast<int>(contacts.size()) : 0;
    for (std::size_t slot = first; slot < first + 2; ++slot) {
      report.contacts.push_back(slot < contacts.size() ? contacts[slot] : finger(99, 7.0, 7.0));
    }
    reports.push_back(report);
    if (contacts.empty()) {
      break;
    }
  }
  return reports;
}

// The scan through the frames and the slide: the steps it made.
std::vector<ThreeFingerStep> feed(TouchpadFrameAssembler& frames, ThreeFingerTracker& tracker,
                                  const std::vector<TouchpadContact>& contacts) {
  std::vector<ThreeFingerStep> steps;
  for (const TouchpadReport& report : hybridScan(contacts)) {
    std::vector<TouchpadContact> frame;
    if (frames.add(report, frame)) {
      steps.push_back(tracker.frame(frame));
    }
  }
  return steps;
}

// The one step a scan made (None when it made none or several).
ThreeFingerStep one(const std::vector<ThreeFingerStep>& steps) {
  return steps.size() == 1 ? steps.front() : ThreeFingerStep{};
}

std::vector<TouchpadContact> three(double dx, double dy, bool thirdDown = true) {
  return {finger(1, 20.0 + dx, 30.0 + dy), finger(2, 35.0 + dx, 28.0 + dy), finger(3, 50.0 + dx, 31.0 + dy, thirdDown)};
}

void scaleTests() {
  // 0 to 1200 over 1000 hundredths of a centimeter (unit 0x11, exponent -2).
  CHECK(nearly(mitcad::touchpadMillimetersPerUnit(0, 1200, 0, 1000, 0x11, 0x0E), 100.0 / 1200.0));
  // 0 to 4000 over 400 hundredths of an inch (unit 0x13).
  CHECK(nearly(mitcad::touchpadMillimetersPerUnit(0, 4000, 0, 400, 0x13, 0x0E), 101.6 / 4000.0));
  // 80 mm as 80 tenths of a centimeter (exponent code 0x0F: -1).
  CHECK(nearly(mitcad::touchpadMillimetersPerUnit(0, 1000, 0, 80, 0x11, 0x0F), 80.0 / 1000.0));
  // No physical extent or no unit: nothing usable.
  CHECK(mitcad::touchpadMillimetersPerUnit(0, 1200, 0, 0, 0x11, 0x0E) == 0.0);
  CHECK(mitcad::touchpadMillimetersPerUnit(0, 1200, 0, 1000, 0x00, 0x0E) == 0.0);
  CHECK(mitcad::touchpadMillimetersPerUnit(5, 5, 0, 1000, 0x11, 0x0E) == 0.0);
}

void frameTests() {
  TouchpadFrameAssembler frames;
  std::vector<TouchpadContact> frame;
  // Hybrid: three contacts over two reports.
  TouchpadReport first;
  first.contactCount = 3;
  first.contacts = {finger(1, 1, 1), finger(2, 2, 2)};
  TouchpadReport second;
  second.contactCount = 0;
  second.contacts = {finger(3, 3, 3), finger(99, 0, 0)};
  CHECK(!frames.add(first, frame));
  CHECK(frames.add(second, frame));
  CHECK(frame.size() == 3 && frame[0].id == 1 && frame[1].id == 2 && frame[2].id == 3);
  // Parallel: two contacts in a report of five slots, the rest unused.
  TouchpadReport parallel;
  parallel.contactCount = 2;
  parallel.contacts = {finger(4, 1, 1), finger(5, 2, 2), finger(6, 0, 0), finger(7, 0, 0), finger(8, 0, 0)};
  CHECK(frames.add(parallel, frame));
  CHECK(frame.size() == 2 && frame[0].id == 4 && frame[1].id == 5);
  // A report counting nothing with no scan open: a scan without contacts.
  TouchpadReport empty;
  CHECK(frames.add(empty, frame));
  CHECK(frame.empty());
  // An unfinished scan is dropped by the next one's first report.
  CHECK(!frames.add(first, frame));
  CHECK(!frames.add(first, frame));
  CHECK(frames.add(second, frame));
  CHECK(frame.size() == 3);
}

void slideTests() {
  constexpr double ppm = mitcad::kTouchpadPixelsPerMillimeter;
  // One contact and two contacts moving: no slide.
  {
    TouchpadFrameAssembler frames;
    ThreeFingerTracker tracker;
    for (int step = 0; step < 10; ++step) {
      CHECK(one(feed(frames, tracker, {finger(1, 10.0 + step, 10.0)})).kind == Kind::None);
    }
    for (int step = 0; step < 10; ++step) {
      CHECK(one(feed(frames, tracker, {finger(1, 10.0 + step, 10.0), finger(2, 25.0 + step, 12.0)})).kind ==
            Kind::None);
    }
    CHECK(!tracker.sliding());
  }
  // Three contacts sliding right by 1 mm a scan: nothing until they have
  // traveled the start distance, then the begin with that travel, then
  // steps; the third finger lifting ends it, and two fingers do nothing.
  {
    TouchpadFrameAssembler frames;
    ThreeFingerTracker tracker;
    CHECK(one(feed(frames, tracker, three(0, 0))).kind == Kind::None); // down
    CHECK(one(feed(frames, tracker, three(1, 0))).kind == Kind::None); // 1 mm: under the start
    const ThreeFingerStep begin = one(feed(frames, tracker, three(2, 0)));
    CHECK(begin.kind == Kind::Begin && nearly(begin.dx, 2.0 * ppm) && nearly(begin.dy, 0.0));
    CHECK(tracker.sliding());
    const ThreeFingerStep move = one(feed(frames, tracker, three(3, 0.5)));
    CHECK(move.kind == Kind::Move && nearly(move.dx, 1.0 * ppm) && nearly(move.dy, 0.5 * ppm));
    // A scan where nothing moved makes no step.
    CHECK(one(feed(frames, tracker, three(3, 0.5))).kind == Kind::None);
    // The third finger lifts mid-scroll (its tip switch off in the scan).
    CHECK(one(feed(frames, tracker, three(4, 0.5, false))).kind == Kind::End);
    CHECK(!tracker.sliding());
    const std::vector<TouchpadContact> two{finger(1, 30.0, 30.0), finger(2, 45.0, 28.0)};
    CHECK(one(feed(frames, tracker, two)).kind == Kind::None);
    // Three fingers again: a new slide from its own start.
    CHECK(one(feed(frames, tracker, three(10, 0))).kind == Kind::None);
    CHECK(one(feed(frames, tracker, three(10, 1))).kind == Kind::None);
    CHECK(one(feed(frames, tracker, three(10, 2))).kind == Kind::Begin);
    // All fingers up: a scan without contacts ends it.
    CHECK(one(feed(frames, tracker, {})).kind == Kind::End);
  }
  // A fourth finger ends the slide; four fingers never begin one.
  {
    TouchpadFrameAssembler frames;
    ThreeFingerTracker tracker;
    feed(frames, tracker, three(0, 0));
    feed(frames, tracker, three(0, 2));
    CHECK(tracker.sliding());
    auto four = three(0, 3);
    four.push_back(finger(4, 65.0, 33.0));
    CHECK(one(feed(frames, tracker, four)).kind == Kind::End);
    for (int step = 0; step < 6; ++step) {
      for (auto& contact : four) {
        contact.x += 2.0;
      }
      CHECK(one(feed(frames, tracker, four)).kind == Kind::None);
    }
  }
  // A finger replaced in one scan: no jump, the motion goes on from there.
  {
    TouchpadFrameAssembler frames;
    ThreeFingerTracker tracker;
    feed(frames, tracker, three(0, 0));
    feed(frames, tracker, three(2, 0));
    CHECK(tracker.sliding());
    std::vector<TouchpadContact> replaced{finger(1, 22.0, 30.0), finger(2, 37.0, 28.0), finger(7, 80.0, 50.0)};
    CHECK(one(feed(frames, tracker, replaced)).kind == Kind::None);
    CHECK(tracker.sliding());
    for (auto& contact : replaced) {
      contact.y += 1.0;
    }
    const ThreeFingerStep step = one(feed(frames, tracker, replaced));
    CHECK(step.kind == Kind::Move && nearly(step.dx, 0.0) && nearly(step.dy, 1.0 * ppm));
  }
  // The jitter threshold: three resting fingers shaking by 0.4 mm never
  // begin a slide; a slide of 1.6 mm does.
  {
    TouchpadFrameAssembler frames;
    ThreeFingerTracker tracker;
    for (int step = 0; step < 20; ++step) {
      const double shake = step % 2 == 0 ? 0.4 : -0.4;
      CHECK(one(feed(frames, tracker, three(shake, -shake))).kind == Kind::None);
    }
    CHECK(!tracker.sliding());
    CHECK(one(feed(frames, tracker, {})).kind == Kind::None); // lifted without a slide: no end
    feed(frames, tracker, three(0, 0));
    const ThreeFingerStep begin = one(feed(frames, tracker, three(0, 1.6)));
    CHECK(begin.kind == Kind::Begin && nearly(begin.dy, 1.6 * ppm));
  }
}

// What a widget was handed: each native gesture's type, fingers and delta.
class GestureLog final : public QWidget {
public:
  struct Entry {
    Qt::NativeGestureType type;
    int fingers;
    QPointF delta;
  };
  std::vector<Entry> entries;

protected:
  bool event(QEvent* event) override {
    if (event->type() == QEvent::NativeGesture) {
      const auto* gesture = static_cast<QNativeGestureEvent*>(event);
      entries.push_back({gesture->gestureType(), gesture->fingerCount(), gesture->delta()});
      return true;
    }
    return QWidget::event(event);
  }
};

void deliveryTests() {
  GestureLog view;
  view.resize(200, 150);
  const QPointF at(100, 75);
  mitcad::deliverThreeFingerStep(&view, at, {Kind::Begin, 12.0, -3.0}, 10);
  mitcad::deliverThreeFingerStep(&view, at, {Kind::Move, 6.0, 0.0}, 20);
  mitcad::deliverThreeFingerStep(&view, at, {Kind::None, 1.0, 1.0}, 25);
  mitcad::deliverThreeFingerStep(&view, at, {Kind::End, 0.0, 0.0}, 30);
  CHECK(view.entries.size() == 4);
  if (view.entries.size() == 4) {
    CHECK(view.entries[0].type == Qt::BeginNativeGesture && view.entries[0].fingers == 3);
    CHECK(view.entries[1].type == Qt::PanNativeGesture && view.entries[1].fingers == 3 &&
          view.entries[1].delta == QPointF(12.0, -3.0));
    CHECK(view.entries[2].type == Qt::PanNativeGesture && view.entries[2].delta == QPointF(6.0, 0.0));
    CHECK(view.entries[3].type == Qt::EndNativeGesture && view.entries[3].fingers == 0);
  }
  mitcad::deliverThreeFingerStep(nullptr, at, {Kind::Move, 6.0, 0.0}, 40); // no view: nothing
}

void offerAndBindingTests() {
  using mitcad::ThreeFingerOffer;
  using mitcad::threeFingerScrollOffer;
  // Windows: hidden without a precision touchpad, shown but kept by the
  // system while its three-finger swipes do something, offered when they
  // are set to Nothing.
  CHECK(threeFingerScrollOffer(QStringLiteral("windows"), false, false) == ThreeFingerOffer::Hidden);
  CHECK(threeFingerScrollOffer(QStringLiteral("windows"), false, true) == ThreeFingerOffer::Hidden);
  CHECK(threeFingerScrollOffer(QStringLiteral("windows"), true, false) == ThreeFingerOffer::SystemKeepsIt);
  CHECK(threeFingerScrollOffer(QStringLiteral("windows"), true, true) == ThreeFingerOffer::Offered);
  // Linux as before (mitcad#3398), Cocoa raw contacts on macOS (mitcad#3622),
  // and the tests' offscreen platform hidden.
  CHECK(threeFingerScrollOffer(QStringLiteral("xcb"), false, false) == ThreeFingerOffer::Offered);
  CHECK(threeFingerScrollOffer(QStringLiteral("wayland"), false, false) == ThreeFingerOffer::Offered);
  CHECK(threeFingerScrollOffer(QStringLiteral("cocoa"), false, false) == ThreeFingerOffer::Offered);
  CHECK(threeFingerScrollOffer(QStringLiteral("offscreen"), true, true) == ThreeFingerOffer::Hidden);
  CHECK(mitcad::currentThreeFingerScrollOffer() == ThreeFingerOffer::Hidden); // offscreen
  // The row bound to Orbit in a Custom table: what the slide's steps do in
  // the view (OcctViewer::threeFingerSlide); the two-finger scroll stays.
  mitcad::NavigationSettings settings;
  settings.scheme = mitcad::NavigationScheme::Custom;
  settings.customBindings = mitcad::navigationBindings(mitcad::NavigationScheme::Trackpad);
  for (auto& row : settings.customBindings) {
    if (row.input == mitcad::NavigationInput::ThreeFingerScroll) {
      row.action = mitcad::NavigationAction::Orbit;
    }
  }
  CHECK(mitcad::navigationAction(settings, mitcad::NavigationInput::ThreeFingerScroll, Qt::NoModifier) ==
        mitcad::NavigationAction::Orbit);
  CHECK(mitcad::navigationAction(settings, mitcad::NavigationInput::TrackpadScroll, Qt::NoModifier) ==
        mitcad::NavigationAction::Pan);
}

// The default mapping's two-finger pan on Windows (mitcad#3794, GitHub
// mitcad/Mitcad#1312): the wheel messages while two fingers are on the
// pad, just after they lift and while the scroll coasts on are the
// touchpad's; a wheel message with no finger, one, three, or long after the
// fingers lifted is a mouse wheel's; off Windows nothing is.
void twoFingerScrollTests() {
  using mitcad::TwoFingerScrollWatch;
  const auto contact = [](int id, bool tip) { return TouchpadContact{id, tip, 10.0, 10.0}; };
  CHECK(mitcad::touchpadFingersDown({}) == 0);
  CHECK(mitcad::touchpadFingersDown({contact(1, true), contact(2, false), contact(3, true)}) == 2);
  {
    // A mouse wheel with nothing on the pad, and with one finger resting.
    TwoFingerScrollWatch watch;
    CHECK(!watch.wheel(0));
    watch.frame(1, 10);
    CHECK(!watch.wheel(20));
    // Three fingers are the three-finger slide's, not a scroll.
    watch.frame(3, 30);
    CHECK(!watch.wheel(40));
  }
  {
    // Two fingers down: their scroll's messages are the touchpad's.
    TwoFingerScrollWatch watch;
    watch.frame(2, 0);
    CHECK(watch.wheel(5));
    CHECK(watch.wheel(400)); // however long they stay down
    // Lifted: the last messages still are, a while after.
    watch.frame(0, 500);
    CHECK(watch.wheel(500 + mitcad::kTwoFingerLiftMilliseconds));
    // Coasting on, each message soon after the last.
    CHECK(watch.wheel(500 + mitcad::kTwoFingerLiftMilliseconds + mitcad::kTwoFingerGapMilliseconds));
    // A pause, then a wheel: the mouse's.
    CHECK(!watch.wheel(500 + mitcad::kTwoFingerLiftMilliseconds + 3 * mitcad::kTwoFingerGapMilliseconds));
    // And it stays the mouse's while the mouse goes on.
    CHECK(!watch.wheel(500 + mitcad::kTwoFingerLiftMilliseconds + 3 * mitcad::kTwoFingerGapMilliseconds + 10));
  }
  {
    // A machine with both: the touchpad's scroll ends, the mouse wheel
    // turns a second later and zooms.
    TwoFingerScrollWatch watch;
    watch.frame(2, 0);
    CHECK(watch.wheel(10));
    watch.frame(0, 20);
    CHECK(!watch.wheel(1020));
  }
#ifndef Q_OS_WIN
  CHECK(!mitcad::precisionTouchpadTwoFingerScroll()); // no touchpad read off Windows
#endif
}

// Where a scroll goes (mitcad#4327, view/Navigation.hpp,
// navigationScrollRoute): a Windows precision touchpad's two-finger scroll
// (wheel messages with no phase and no pixel deltas, recognized by two
// fingers on the pad) follows the table in the schemes whose scroll does,
// with any keys; a mouse wheel zooms in every scheme; the default mapping
// pans only a recognized scroll without keys, as before.
void scrollRouteTests() {
  using mitcad::NavigationAction;
  using mitcad::NavigationInput;
  using mitcad::NavigationScheme;
  using mitcad::ScrollRoute;
  using mitcad::TouchpadScrollEvidence;
  const TouchpadScrollEvidence twoFingers{false, false, true};
  const TouchpadScrollEvidence wheel{};
  const TouchpadScrollEvidence phase{true, false, false};
  // The reported case: a Custom table whose Shift + Two-finger scroll row
  // is set to Orbit, and Shift + a two-finger scroll on the touchpad.
  mitcad::NavigationSettings custom;
  custom.scheme = NavigationScheme::Custom;
  custom.customBindings = mitcad::navigationBindings(NavigationScheme::MiddlePan);
  for (auto& row : custom.customBindings) {
    if (row.input == NavigationInput::TrackpadScroll && row.modifiers == Qt::KeyboardModifiers(Qt::ShiftModifier)) {
      row.action = NavigationAction::Orbit;
    }
  }
  CHECK(mitcad::navigationScrollNeedsEvidence(NavigationScheme::Custom, false, true));
  CHECK(mitcad::navigationScrollRoute(NavigationScheme::Custom, false, true, twoFingers) == ScrollRoute::Table);
  CHECK(mitcad::navigationAction(custom, NavigationInput::TrackpadScroll, Qt::ShiftModifier) ==
        NavigationAction::Orbit);
  // The Trackpad schemes and Move without a click: a recognized scroll
  // without keys pans, the orbit key's orbits, the zoom key's zooms.
  for (const NavigationScheme scheme :
       {NavigationScheme::Trackpad, NavigationScheme::TrackpadShift, NavigationScheme::PointerMove}) {
    CHECK(mitcad::navigationScrollNeedsEvidence(scheme, false, false));
    CHECK(!mitcad::navigationScrollNeedsEvidence(scheme, true, false)); // plainly a trackpad's
    CHECK(mitcad::navigationScrollRoute(scheme, false, false, twoFingers) == ScrollRoute::Table);
    CHECK(mitcad::navigationScrollRoute(scheme, false, true, twoFingers) == ScrollRoute::Table);
    CHECK(mitcad::navigationScrollRoute(scheme, true, false, wheel) == ScrollRoute::Table); // a phase or pixels
    mitcad::NavigationSettings settings;
    settings.scheme = scheme;
    const auto orbitKey = scheme == NavigationScheme::TrackpadShift ? Qt::ShiftModifier : Qt::AltModifier;
    const auto zoomKey = scheme == NavigationScheme::TrackpadShift ? Qt::AltModifier : Qt::ShiftModifier;
    CHECK(mitcad::navigationAction(settings, NavigationInput::TrackpadScroll, Qt::NoModifier) ==
          NavigationAction::Pan);
    CHECK(mitcad::navigationAction(settings, NavigationInput::TrackpadScroll, orbitKey) == NavigationAction::Orbit);
    CHECK(mitcad::navigationAction(settings, NavigationInput::TrackpadScroll, zoomKey) == NavigationAction::Zoom);
  }
  // A mouse wheel (no evidence, no phase, no pixel deltas) zooms in every
  // scheme, with keys or without.
  for (const NavigationScheme scheme :
       {NavigationScheme::MiddlePan, NavigationScheme::AltButtons, NavigationScheme::MiddlePanF4,
        NavigationScheme::MiddleOrbit, NavigationScheme::RightOrbit, NavigationScheme::Trackpad,
        NavigationScheme::TrackpadShift, NavigationScheme::Custom, NavigationScheme::PointerMove,
        NavigationScheme::MiddleOrbitShiftPan, NavigationScheme::MiddleRightOrbit,
        NavigationScheme::MiddleRightTapZoom, NavigationScheme::MiddlePanCtrlShiftZoom}) {
    CHECK(mitcad::navigationScrollRoute(scheme, false, false, wheel) == ScrollRoute::WheelZoom);
    CHECK(mitcad::navigationScrollRoute(scheme, false, true, wheel) == ScrollRoute::WheelZoom);
  }
  // The default mapping as before: its recognized plain scroll pans on
  // Windows and Linux, a scroll with keys zooms and leaves the watch
  // unasked; on macOS every scroll zooms.
#ifdef Q_OS_MACOS
  CHECK(!mitcad::navigationScrollNeedsEvidence(NavigationScheme::MiddlePan, false, false));
  CHECK(mitcad::navigationScrollRoute(NavigationScheme::MiddlePan, false, false, twoFingers) ==
        ScrollRoute::WheelZoom);
#else
  CHECK(mitcad::navigationScrollNeedsEvidence(NavigationScheme::MiddlePan, false, false));
  CHECK(mitcad::navigationScrollRoute(NavigationScheme::MiddlePan, false, false, twoFingers) ==
        ScrollRoute::DefaultPan);
  CHECK(mitcad::navigationScrollRoute(NavigationScheme::MiddlePan, true, false, phase) == ScrollRoute::DefaultPan);
#endif
  CHECK(!mitcad::navigationScrollNeedsEvidence(NavigationScheme::MiddlePan, false, true));
  CHECK(mitcad::navigationScrollRoute(NavigationScheme::MiddlePan, false, true, twoFingers) ==
        ScrollRoute::WheelZoom);
  // Pixel deltas alone (a smooth wheel's) do not make a default mapping's
  // scroll a touchpad's.
  CHECK(mitcad::navigationScrollRoute(NavigationScheme::MiddlePan, true, false, wheel) == ScrollRoute::WheelZoom);
  // The other schemes that do not follow the table keep zooming.
  CHECK(!mitcad::navigationScrollNeedsEvidence(NavigationScheme::MiddlePanF4, false, false));
  CHECK(mitcad::navigationScrollRoute(NavigationScheme::MiddlePanF4, false, false, twoFingers) ==
        ScrollRoute::WheelZoom);
}

} // namespace

int precisionTouchpadTests() {
  scaleTests();
  frameTests();
  slideTests();
  deliveryTests();
  offerAndBindingTests();
  twoFingerScrollTests();
  scrollRouteTests();
  return failures;
}
MITCAD_UNIT_TEST(precisionTouchpadTests);
