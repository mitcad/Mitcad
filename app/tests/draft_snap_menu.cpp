// SPDX-License-Identifier: MIT
// Shift + right-click on the sheet at a drafting point prompt (mitcad#7755,
// DraftSnapMenuGesture): the Object snap menu is asked for once and the
// command is not cancelled, whether the system sends the click's context menu
// event with the press (Linux, macOS) or after the release (Windows), which
// the UI tests' input does not send. A plain right click, and any with no
// point asked, is still the command's Esc.
#include <cstdio>

#include <QApplication>
#include <QContextMenuEvent>
#include <QMouseEvent>
#include <QPoint>
#include <QPointF>

#include "UnitTests.hpp"
#include "drawings/DraftSnapMenu.hpp"
#include "drawings/DrawingSheetView.hpp"

namespace {

using mitcad::drawings::DraftSnapMenuGesture;
using mitcad::drawings::DrawingSheetView;

int failures = 0;

void check(bool ok, const char* what, const char* when, int line) {
  if (!ok) {
    std::fprintf(stderr, "draft_snap_menu.cpp:%d: check failed (%s): %s\n", line, when, what);
    ++failures;
  }
}

#define CHECK(expr) check(static_cast<bool>(expr), #expr, when, __LINE__)

enum class MenuEvent { WithPress, AfterRelease };

struct Counts {
  int opened = 0;
  int cancelled = 0;
  int menus = 0;
};

// A right click with these keys, moved by `drag` pixels before its release,
// while a drafting command runs that asks for a point or for something else.
Counts rightClick(MenuEvent comes, Qt::KeyboardModifiers modifiers, bool asksPoint, int drag) {
  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  DrawingSheetView::DraftHooks hooks;
  hooks.running = [] { return true; };
  sheet.setDraftHooks(std::move(hooks));
  Counts counts;
  new DraftSnapMenuGesture(
      &sheet, DraftSnapMenuGesture::Takes::MouseAndKey, [asksPoint] { return asksPoint; },
      [&counts](const QPoint&) { ++counts.opened; });
  QObject::connect(&sheet, &DrawingSheetView::toolCancelled, &sheet, [&counts] { ++counts.cancelled; });
  QObject::connect(&sheet, &DrawingSheetView::contextMenuRequested, &sheet, [&counts] { ++counts.menus; });

  const QPoint at(300, 200);
  const auto mouse = [&](QEvent::Type type, const QPoint& local, Qt::MouseButtons buttons) {
    QMouseEvent event(type, QPointF(local), QPointF(sheet.mapToGlobal(local)), Qt::RightButton, buttons, modifiers);
    QApplication::sendEvent(&sheet, &event);
  };
  const auto menu = [&] {
    QContextMenuEvent event(QContextMenuEvent::Mouse, at, sheet.mapToGlobal(at), modifiers);
    QApplication::sendEvent(&sheet, &event);
  };
  mouse(QEvent::MouseButtonPress, at, Qt::RightButton);
  if (comes == MenuEvent::WithPress) {
    menu();
  }
  mouse(QEvent::MouseButtonRelease, at + QPoint(drag, 0), Qt::NoButton);
  if (comes == MenuEvent::AfterRelease) {
    menu();
  }
  return counts;
}

void clicks(MenuEvent comes, const char* when) {
  const Counts shift = rightClick(comes, Qt::ShiftModifier, true, 0);
  CHECK(shift.opened == 1);
  CHECK(shift.cancelled == 0);
  CHECK(shift.menus == 0);
  const Counts plain = rightClick(comes, Qt::NoModifier, true, 0);
  CHECK(plain.opened == 0);
  CHECK(plain.cancelled == 1);
  CHECK(plain.menus == 0);
  const Counts noPoint = rightClick(comes, Qt::ShiftModifier, false, 0);
  CHECK(noPoint.opened == 0);
  CHECK(noPoint.cancelled == 1);
  const Counts dragged = rightClick(comes, Qt::ShiftModifier, true, 40);
  CHECK(dragged.opened == 0);
  CHECK(dragged.cancelled == 0);
}

} // namespace

int draftSnapMenuTests() {
  failures = 0;
  clicks(MenuEvent::WithPress, "the menu event with the press");
  clicks(MenuEvent::AfterRelease, "the menu event after the release");
  return failures;
}

MITCAD_UNIT_TEST(draftSnapMenuTests);
