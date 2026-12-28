// SPDX-License-Identifier: MIT
// A drafting command's click on the sheet (DrawingSheetView::setDraftHooks)
// whose release comes while the press still works, or never, as when what the
// point runs shows its progress dialog (mitcad#7274): the next click on a
// view is a whole click, no drag stays behind it, and the click of the tool
// after it is picked.
#include <cstdio>
#include <functional>

#include <QApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QMouseEvent>
#include <QPointF>
#include <QVector>

#include "UnitTests.hpp"
#include "drawings/DrawingSheetView.hpp"

namespace {

using mitcad::drawings::DrawingSheetView;
using mitcad::drawings::SheetPick;
using mitcad::drawings::ToolPicks;

int failures = 0;

void check(bool ok, const char* what, const char* when, int line) {
  if (!ok) {
    std::fprintf(stderr, "drawing_draft_press.cpp:%d: check failed (%s): %s\n", line, when, what);
    ++failures;
  }
}

#define CHECK(expr) check(static_cast<bool>(expr), #expr, when, __LINE__)

const QPointF kOnView(50.0, 50.0);
const QPointF kBlank(220.0, 150.0);

QJsonObject sheetWithView() {
  const QJsonObject view{
      {QStringLiteral("id"), 1},
      {QStringLiteral("type"), QStringLiteral("base")},
      {QStringLiteral("box"), QJsonArray{QJsonArray{20.0, 20.0}, QJsonArray{80.0, 80.0}}}};
  return {{QStringLiteral("width"), 297.0},
          {QStringLiteral("height"), 210.0},
          {QStringLiteral("views"), QJsonArray{view}},
          {QStringLiteral("annotations"), QJsonArray()},
          {QStringLiteral("groups"), QJsonArray()}};
}

void mouse(DrawingSheetView& sheet, QEvent::Type type, const QPointF& at, Qt::MouseButton button,
           Qt::MouseButtons buttons) {
  const QPointF local = sheet.toWidget(at);
  QMouseEvent event(type, local, sheet.mapToGlobal(local), button, buttons, Qt::NoModifier);
  QApplication::sendEvent(&sheet, &event);
}

void press(DrawingSheetView& sheet, const QPointF& at) {
  mouse(sheet, QEvent::MouseMove, at, Qt::NoButton, Qt::NoButton);
  mouse(sheet, QEvent::MouseButtonPress, at, Qt::LeftButton, Qt::LeftButton);
}

void release(DrawingSheetView& sheet, const QPointF& at) {
  mouse(sheet, QEvent::MouseButtonRelease, at, Qt::LeftButton, Qt::NoButton);
}

// When the release of the drafting command's click comes.
enum class Release { After, During, Never };

void clicksAfter(Release comes, const char* when) {
  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  sheet.setSheet(sheetWithView());
  QVector<ToolPicks> picked;
  QObject::connect(&sheet, &DrawingSheetView::picked, &sheet,
                   [&picked](const ToolPicks& picks) { picked.append(picks); });
  int moved = 0;
  QObject::connect(&sheet, &DrawingSheetView::viewMoved, &sheet, [&moved] { ++moved; });

  // One point asked for; the command ends with it.
  bool asks = true;
  int given = 0;
  DrawingSheetView::DraftHooks hooks;
  hooks.press = [&](const QPointF& at, double, Qt::KeyboardModifiers) {
    if (!asks) {
      return false;
    }
    asks = false;
    ++given;
    if (comes == Release::During) {
      release(sheet, at);
    }
    return true;
  };
  sheet.setDraftHooks(std::move(hooks));

  press(sheet, kOnView);
  if (comes == Release::After) {
    release(sheet, kOnView);
  }
  CHECK(given == 1);

  // A click on the view, then the pointer moves on with no button held: the
  // view does not go with it.
  press(sheet, kOnView);
  release(sheet, kOnView);
  mouse(sheet, QEvent::MouseMove, kBlank, Qt::NoButton, Qt::NoButton);
  CHECK(given == 1);

  // Text's click on the blank sheet.
  sheet.setPick(SheetPick::Point, false);
  press(sheet, kBlank);
  release(sheet, kBlank);
  CHECK(picked.size() == 1);
  CHECK(moved == 0);
}

} // namespace

int drawingDraftPressTests() {
  failures = 0;
  clicksAfter(Release::After, "released after the press");
  clicksAfter(Release::During, "released during the press");
  clicksAfter(Release::Never, "never released");
  return failures;
}

MITCAD_UNIT_TEST(drawingDraftPressTests);
