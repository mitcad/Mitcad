// SPDX-License-Identifier: MIT
// Snap to Grid for a section's line (mitcad#6124) on Qt's offscreen
// platform, the parent's points and the 5 mm grid given by the test:
// - Section View's clicks land on the grid near no point of the parent, on
//   the parent's point near one, the second turned onto a multiple of 45
//   degrees and on the grid along it; Shift: where clicked; two points the
//   grid puts at one place are turned down; the landing cross shows each;
// - a placed section's dragged corner lands likewise, an offset section's
//   end on the grid along its leg and its leg across itself, with Shift
//   where it is dropped, also when Shift is pressed as it is held still;
// - without the grid: as before, a dragged end not turned;
// - an edge inclined at 73 degrees (mitcad#6983): the line's next corner and
//   a dragged end land exactly along it or square to it, on the grid too;
//   the parent's points win, Shift: where clicked, and off its directions
//   everything as without it; an offset section's first leg turns so and
//   its next ones along or square to the first; an angled section's bend is
//   not turned;
// - an angled section's line takes any number of corners and ends with the
//   last one clicked again;
// - a section's depth line dragged: across itself, on the parent's points
//   and the grid, with Shift where it is dropped.
#include "UnitTests.hpp"
#include "drawings/DrawingSheetView.hpp"
#include "drawings/DrawingTools.hpp"

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <optional>

#include <QApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPointF>
#include <QVector>

namespace {

using mitcad::drawings::DrawingSheetView;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_section_grid.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonArray pointsOf(std::initializer_list<QPointF> points) {
  QJsonArray out;
  for (const QPointF& p : points) {
    out.append(QJsonArray{p.x(), p.y()});
  }
  return out;
}

QJsonObject section(int id, const QString& kind, const QJsonArray& corners, const QJsonArray& box) {
  return {{QStringLiteral("id"), id},
          {QStringLiteral("type"), QStringLiteral("section")},
          {QStringLiteral("parent"), 1},
          {QStringLiteral("box"), box},
          {QStringLiteral("cut_line"), QJsonObject{{QStringLiteral("kind"), kind},
                                                   {QStringLiteral("corners"), corners},
                                                   {QStringLiteral("ends"), QJsonArray()},
                                                   {QStringLiteral("outward"), QJsonArray()}}}};
}

// A base view (1) with a straight section (2) and an offset one (3) of it,
// their lines' corners off the grid, an angled one (4), and a straight one
// with a depth (5), its cut at x 40.
QJsonObject sheetWithSections() {
  QJsonArray views;
  views.append(QJsonObject{{QStringLiteral("id"), 1},
                           {QStringLiteral("type"), QStringLiteral("base")},
                           {QStringLiteral("box"), pointsOf({{20.0, 10.0}, {180.0, 110.0}})}});
  views.append(section(2, QStringLiteral("straight"), pointsOf({{132.4, 20.3}, {132.4, 95.6}}),
                       pointsOf({{200.0, 10.0}, {230.0, 110.0}})));
  views.append(section(3, QStringLiteral("offset"),
                       pointsOf({{31.4, 27.3}, {81.4, 27.3}, {81.4, 63.4}, {151.4, 63.4}}),
                       pointsOf({{20.0, 140.0}, {180.0, 160.0}})));
  views.append(section(4, QStringLiteral("angled"), pointsOf({{60.0, 25.0}, {100.0, 40.0}, {100.0, 90.0}}),
                       pointsOf({{20.0, 170.0}, {90.0, 200.0}})));
  QJsonObject deep = section(5, QStringLiteral("straight"), pointsOf({{40.0, 20.0}, {40.0, 100.0}}),
                             pointsOf({{100.0, 170.0}, {180.0, 200.0}}));
  QJsonObject line = deep.value(QStringLiteral("cut_line")).toObject();
  line.insert(QStringLiteral("depth_lines"),
              QJsonArray{QJsonObject{{QStringLiteral("leg"), 0},
                                     {QStringLiteral("line"), pointsOf({{70.0, 10.0}, {70.0, 110.0}})},
                                     {QStringLiteral("behind"), QJsonArray{1.0, 0.0}}}});
  deep.insert(QStringLiteral("cut_line"), line);
  views.append(deep);
  return {{QStringLiteral("width"), 297.0},
          {QStringLiteral("height"), 210.0},
          {QStringLiteral("views"), views},
          {QStringLiteral("annotations"), QJsonArray()},
          {QStringLiteral("groups"), QJsonArray()}};
}

void mouse(DrawingSheetView& sheet, QEvent::Type type, const QPointF& at, Qt::MouseButton button,
           Qt::MouseButtons buttons, Qt::KeyboardModifiers modifiers) {
  const QPointF widget = sheet.toWidget(at);
  QMouseEvent event(type, widget, sheet.mapToGlobal(widget), button, buttons, modifiers);
  QApplication::sendEvent(&sheet, &event);
}

void move(DrawingSheetView& sheet, const QPointF& at, Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  mouse(sheet, QEvent::MouseMove, at, Qt::NoButton, Qt::NoButton, modifiers);
}

void click(DrawingSheetView& sheet, const QPointF& at, Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  move(sheet, at, modifiers);
  mouse(sheet, QEvent::MouseButtonPress, at, Qt::LeftButton, Qt::LeftButton, modifiers);
  mouse(sheet, QEvent::MouseButtonRelease, at, Qt::LeftButton, Qt::NoButton, modifiers);
}

// A drag up to its release.
void drag(DrawingSheetView& sheet, const QPointF& from, const QPointF& to,
          Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  mouse(sheet, QEvent::MouseButtonPress, from, Qt::LeftButton, Qt::LeftButton, modifiers);
  mouse(sheet, QEvent::MouseMove, (from + to) / 2.0, Qt::NoButton, Qt::LeftButton, modifiers);
  mouse(sheet, QEvent::MouseMove, to, Qt::NoButton, Qt::LeftButton, modifiers);
}

void drop(DrawingSheetView& sheet, const QPointF& at, Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
  mouse(sheet, QEvent::MouseButtonRelease, at, Qt::LeftButton, Qt::NoButton, modifiers);
}

bool same(const QPointF& a, const QPointF& b) {
  return std::abs(a.x() - b.x()) < 1e-6 && std::abs(a.y() - b.y()) < 1e-6;
}

bool landsAt(const std::optional<QPointF>& landing, const QPointF& at) { return landing && same(*landing, at); }

bool samePoints(const QVector<QPointF>& got, std::initializer_list<QPointF> wanted) {
  if (got.size() != static_cast<qsizetype>(wanted.size())) {
    return false;
  }
  qsizetype i = 0;
  for (const QPointF& p : wanted) {
    if (!same(got[i++], p)) {
      return false;
    }
  }
  return true;
}

double onGrid(double v) { return std::round(v / 5.0) * 5.0; }

// The model's answer (drawing_snap of a point, its `slide`) on 5 mm.
QPointF gridAnswer(const QPointF& at, const std::optional<QPointF>& slide) {
  if (!slide) {
    return {onGrid(at.x()), onGrid(at.y())};
  }
  if (std::abs(slide->y()) > std::abs(slide->x()) * (1.0 + 1e-9)) {
    const double y = onGrid(at.y());
    return {at.x() + (y - at.y()) * slide->x() / slide->y(), y};
  }
  const double x = onGrid(at.x());
  return {x, at.y() + (x - at.x()) * slide->y() / slide->x()};
}

} // namespace

int drawingSectionGridTests() {
  using namespace mitcad::drawings;
  failures = 0;

  DrawingSheetView sheet;
  sheet.resize(800, 600);
  sheet.show();
  sheet.setSheet(sheetWithSections());
  bool grid = true;
  sheet.setSectionGrid([&grid](const QPointF& at, const std::optional<QPointF>& slide) -> std::optional<QPointF> {
    if (!grid) {
      return std::nullopt;
    }
    return gridAnswer(at, slide);
  });
  // The parent's one point.
  const QPointF centre(60.3, 40.7);
  const QPointF nearCentre(60.9, 41.2);
  sheet.setPointSnap([&centre](int view, const QPointF& at) -> std::optional<QPointF> {
    if (view == 1 && std::hypot(at.x() - centre.x(), at.y() - centre.y()) < 3.0) {
      return centre;
    }
    return std::nullopt;
  });
  // As the workspace turns down a section's next point on the one before.
  int refused = 0;
  sheet.setPickRefused([&refused](const ToolPicks& picks, const QPointF& next) {
    const bool one = same(picks.points.last(), next);
    refused += one ? 1 : 0;
    return one;
  });
  QVector<ToolPicks> got;
  QObject::connect(&sheet, &DrawingSheetView::picked, &sheet, [&got](const ToolPicks& picks) { got.append(picks); });
  const QPointF placed(250.0, 160.0);

  // 1. Section View's two clicks near no point: the first on the grid, the
  //    second turned upright (1.2 degrees off) and on the grid along it.
  sheet.setPick(SheetPick::Line, true);
  move(sheet, QPointF(250.0, 160.0));
  CHECK(!sheet.landingCross()); // its first click is on a view only
  move(sheet, QPointF(83.2, 28.4));
  CHECK(landsAt(sheet.landingCross(), QPointF(85.0, 30.0)));
  click(sheet, QPointF(83.2, 28.4));
  // Within half a step of the first: turned down, the pick waits.
  click(sheet, QPointF(86.1, 31.6));
  CHECK(refused == 1 && !sheet.isPlacing());
  move(sheet, QPointF(84.1, 72.3));
  CHECK(landsAt(sheet.landingCross(), QPointF(85.0, 70.0)));
  click(sheet, QPointF(84.1, 72.3));
  CHECK(sheet.isPlacing());
  click(sheet, placed);
  CHECK(got.size() == 1 && samePoints(got.last().points, {{85.0, 30.0}, {85.0, 70.0}, placed}));

  // 2. Near the parent's point: that point; from it upright, the line
  //    through it kept and only its length on the grid.
  click(sheet, nearCentre);
  click(sheet, QPointF(61.0, 83.2));
  click(sheet, placed);
  CHECK(got.size() == 2 && samePoints(got.last().points, {centre, {centre.x(), 85.0}, placed}));

  // 3. No angle near: the grid's point. Shift: where clicked.
  click(sheet, QPointF(83.2, 28.4));
  click(sheet, QPointF(103.4, 71.2));
  click(sheet, placed);
  CHECK(got.size() == 3 && samePoints(got.last().points, {{85.0, 30.0}, {105.0, 70.0}, placed}));
  click(sheet, QPointF(83.2, 28.4), Qt::ShiftModifier);
  CHECK(!sheet.landingCross());
  click(sheet, QPointF(84.1, 72.3), Qt::ShiftModifier);
  click(sheet, placed);
  CHECK(got.size() == 4 && samePoints(got.last().points, {{83.2, 28.4}, {84.1, 72.3}, placed}));

  // 4. An offset section's corners; a click on the last again ends it and
  //    is not turned down.
  sheet.setLineCorners(0);
  refused = 0;
  click(sheet, nearCentre);
  click(sheet, QPointF(100.9, 41.3));
  click(sheet, QPointF(100.4, 77.2));
  click(sheet, QPointF(140.2, 75.6));
  CHECK(!sheet.isPlacing());
  click(sheet, QPointF(140.0, 75.0));
  CHECK(sheet.isPlacing() && refused == 0);
  click(sheet, placed);
  CHECK(got.size() == 5 &&
        samePoints(got.last().points, {centre, {100.0, centre.y()}, {100.0, 75.0}, {140.0, 75.0}, placed}));
  sheet.setPick(SheetPick::None, false);

  // 5. The straight section's line dragged with no tool.
  int editedView = 0;
  QVector<QPointF> edited;
  QObject::connect(&sheet, &DrawingSheetView::sectionLineEdited, &sheet,
                   [&editedView, &edited](int id, QVector<QPointF> corners) {
                     editedView = id;
                     edited = corners;
                   });
  sheet.selectView(2);
  const QPointF first(132.4, 20.3);
  const QPointF second(132.4, 95.6);
  // Near upright from its other end: upright, on the grid along it.
  drag(sheet, second, QPointF(134.2, 77.3));
  CHECK(landsAt(sheet.landingCross(), QPointF(132.4, 75.0)));
  drop(sheet, QPointF(134.2, 77.3));
  CHECK(!sheet.landingCross());
  CHECK(editedView == 2 && samePoints(edited, {first, {132.4, 75.0}}));
  // Slanted: the grid's point.
  drag(sheet, first, QPointF(148.3, 23.6));
  CHECK(landsAt(sheet.landingCross(), QPointF(150.0, 25.0)));
  drop(sheet, QPointF(148.3, 23.6));
  CHECK(samePoints(edited, {{150.0, 25.0}, second}));
  // Near the parent's point: that point.
  drag(sheet, second, nearCentre);
  drop(sheet, nearCentre);
  CHECK(samePoints(edited, {first, centre}));
  // Shift held: where it is dropped; pressed while the pointer is still,
  // the drag shows it at once.
  drag(sheet, second, QPointF(134.2, 77.3), Qt::ShiftModifier);
  CHECK(!sheet.landingCross());
  drop(sheet, QPointF(134.2, 77.3), Qt::ShiftModifier);
  CHECK(samePoints(edited, {first, {134.2, 77.3}}));
  drag(sheet, second, QPointF(134.2, 77.3));
  CHECK(sheet.landingCross().has_value());
  QKeyEvent press(QEvent::KeyPress, Qt::Key_Shift, Qt::ShiftModifier);
  QApplication::sendEvent(&sheet, &press);
  CHECK(!sheet.landingCross());
  drop(sheet, QPointF(134.2, 77.3), Qt::ShiftModifier);
  CHECK(samePoints(edited, {first, {134.2, 77.3}}));

  // 6. The offset section's last end along its leg, and that leg across
  //    itself with the jog following.
  sheet.selectView(3);
  drag(sheet, QPointF(151.4, 63.4), QPointF(143.7, 67.9));
  CHECK(landsAt(sheet.landingCross(), QPointF(145.0, 63.4)));
  drop(sheet, QPointF(143.7, 67.9));
  CHECK(editedView == 3 && samePoints(edited, {{31.4, 27.3}, {81.4, 27.3}, {81.4, 63.4}, {145.0, 63.4}}));
  drag(sheet, QPointF(116.4, 63.4), QPointF(118.0, 71.9));
  CHECK(landsAt(sheet.landingCross(), QPointF(116.4, 70.0)));
  drop(sheet, QPointF(118.0, 71.9));
  CHECK(samePoints(edited, {{31.4, 27.3}, {81.4, 27.3}, {81.4, 70.0}, {151.4, 70.0}}));

  // 7. Snap to Grid off: as before.
  grid = false;
  sheet.selectView(2);
  drag(sheet, second, QPointF(134.2, 77.3));
  CHECK(!sheet.landingCross());
  drop(sheet, QPointF(134.2, 77.3));
  CHECK(samePoints(edited, {first, {134.2, 77.3}}));
  sheet.setPick(SheetPick::Line, true);
  click(sheet, QPointF(83.2, 28.4));
  click(sheet, QPointF(82.3, 72.3));
  click(sheet, placed);
  CHECK(got.size() == 6 &&
        samePoints(got.last().points, {{83.2, 28.4}, {83.2, 28.4 + std::hypot(0.9, 43.9)}, placed}));

  // 8. A straight edge at 73 degrees under the line's start.
  bool edge = true;
  sheet.setEdgeDirectionAt([&sheet, &edge](int view, const QPointF& /*at*/) {
    if (edge && view == 1) {
      sheet.setEdgeDirection(73.0);
    }
  });
  const QPointF start(120.3, 28.4);
  constexpr double kRadians = 0.017453292519943295; // pi / 180
  const auto from = [](const QPointF& p, double degrees, double length) {
    const double radians = degrees * kRadians;
    return p + QPointF(std::cos(radians), std::sin(radians)) * length;
  };
  // Square to it, 2 degrees off, and along it, 3 degrees off.
  click(sheet, start);
  click(sheet, from(start, 161.0, 40.0));
  click(sheet, placed);
  CHECK(got.size() == 7 && samePoints(got.last().points, {start, from(start, 163.0, 40.0), placed}));
  click(sheet, start);
  click(sheet, from(start, 76.0, 40.0));
  click(sheet, placed);
  CHECK(got.size() == 8 && samePoints(got.last().points, {start, from(start, 73.0, 40.0), placed}));
  // More than 4 degrees off, and with Shift: where clicked; near 90
  // degrees: upright as ever.
  click(sheet, start);
  click(sheet, from(start, 156.0, 40.0));
  click(sheet, placed);
  CHECK(got.size() == 9 && samePoints(got.last().points, {start, from(start, 156.0, 40.0), placed}));
  click(sheet, start);
  click(sheet, from(start, 161.0, 40.0), Qt::ShiftModifier);
  click(sheet, placed);
  CHECK(got.size() == 10 && samePoints(got.last().points, {start, from(start, 161.0, 40.0), placed}));
  click(sheet, start);
  click(sheet, from(start, 89.0, 40.0));
  click(sheet, placed);
  CHECK(got.size() == 11 && samePoints(got.last().points, {start, from(start, 90.0, 40.0), placed}));
  // A point of the parent first.
  click(sheet, start);
  click(sheet, nearCentre);
  click(sheet, placed);
  CHECK(got.size() == 12 && samePoints(got.last().points, {start, centre, placed}));
  // On the grid: along the direction it was turned onto.
  grid = true;
  click(sheet, QPointF(120.0, 30.0));
  click(sheet, from(QPointF(120.0, 30.0), 161.0, 40.0));
  click(sheet, placed);
  CHECK(got.size() == 13 && got.last().points.size() == 3);
  if (got.last().points.size() == 3) {
    const QPointF run = got.last().points[1] - got.last().points[0];
    CHECK(same(run, QPointF(-40.0, 40.0 * std::tan(17.0 * kRadians))));
  }
  grid = false;

  // 9. An angled section's line: three bends, the second leg square to the
  //    edge, the third along it; the last corner clicked again ends it.
  sheet.setLineCorners(0);
  refused = 0;
  const QPointF a(150.0, 30.0);
  const QPointF b = from(a, 120.0, 20.0);
  const QPointF c = from(b, 163.0, 30.0);
  const QPointF d = from(c, 73.0, 25.0);
  const QPointF e = from(d, 20.0, 40.0);
  click(sheet, a);
  click(sheet, b);
  click(sheet, from(b, 164.5, 30.0));
  click(sheet, from(c, 71.0, 25.0));
  click(sheet, e);
  CHECK(!sheet.isPlacing());
  click(sheet, e);
  CHECK(sheet.isPlacing() && refused == 0);
  click(sheet, placed);
  CHECK(got.size() == 14 && samePoints(got.last().points, {a, b, c, d, e, placed}));

  // 10. An offset section's: its first leg along the edge, the next ones
  //     square to it and along it, not upright or level.
  sheet.setLineCorners(0, true);
  const QPointF o1 = from(a, 73.0, 20.0);
  const QPointF o2 = from(o1, 163.0, 25.0);
  const QPointF o3 = from(o2, 73.0, 30.0);
  click(sheet, a);
  click(sheet, from(a, 75.0, 20.0));
  click(sheet, from(o1, 161.0, 25.0));
  click(sheet, from(o2, 74.0, 30.0));
  click(sheet, o3);
  CHECK(sheet.isPlacing());
  click(sheet, placed);
  CHECK(got.size() == 15 && samePoints(got.last().points, {a, o1, o2, o3, placed}));
  sheet.setPick(SheetPick::None, false);

  // 11. The straight section's end dragged: square to the edge and along
  //     it, off the grid too; off its directions and with Shift where it is
  //     dropped.
  sheet.selectView(2);
  const QPointF across = from(first, 161.0, 50.0);
  drag(sheet, second, across);
  drop(sheet, across);
  CHECK(editedView == 2 && samePoints(edited, {first, from(first, 163.0, 50.0)}));
  drag(sheet, second, from(first, 75.0, 60.0));
  drop(sheet, from(first, 75.0, 60.0));
  CHECK(samePoints(edited, {first, from(first, 73.0, 60.0)}));
  drag(sheet, second, across, Qt::ShiftModifier);
  drop(sheet, across, Qt::ShiftModifier);
  CHECK(samePoints(edited, {first, across}));
  drag(sheet, second, from(first, 150.0, 50.0));
  drop(sheet, from(first, 150.0, 50.0));
  CHECK(samePoints(edited, {first, from(first, 150.0, 50.0)}));
  // An angled section's end turns so, its bend does not.
  sheet.selectView(4);
  const QPointF bend(100.0, 40.0);
  const QPointF end(100.0, 90.0);
  drag(sheet, end, from(bend, 74.0, 45.0));
  drop(sheet, from(bend, 74.0, 45.0));
  CHECK(editedView == 4 && samePoints(edited, {{60.0, 25.0}, bend, from(bend, 73.0, 45.0)}));
  const QPointF bent = from(QPointF(60.0, 25.0), 72.0, 50.0);
  drag(sheet, bend, bent);
  drop(sheet, bent);
  CHECK(samePoints(edited, {{60.0, 25.0}, bent, end}));
  // No straight edge there: as before.
  edge = false;
  sheet.selectView(2);
  drag(sheet, second, across);
  drop(sheet, across);
  CHECK(samePoints(edited, {first, across}));

  // 12. A depth line, 30 beside an upright section line, its handle in its
  //     middle: dragged across itself; on the parent's point; on the grid;
  //     with Shift where it is dropped.
  int depthView = 0;
  int depthLeg = -1;
  QPointF depthTo;
  int depths = 0;
  QObject::connect(&sheet, &DrawingSheetView::sectionDepthDragged, &sheet,
                   [&depthView, &depthLeg, &depthTo, &depths](int id, int leg, QPointF to) {
                     depthView = id;
                     depthLeg = leg;
                     depthTo = to;
                     ++depths;
                   });
  sheet.selectView(5);
  const QPointF handle(70.0, 60.0);
  drag(sheet, handle, QPointF(83.4, 71.0));
  drop(sheet, QPointF(83.4, 71.0));
  CHECK(depths == 1 && depthView == 5 && depthLeg == 0 && same(depthTo, QPointF(83.4, 60.0)));
  drag(sheet, handle, nearCentre);
  drop(sheet, nearCentre);
  CHECK(depths == 2 && same(depthTo, QPointF(centre.x(), 60.0)));
  grid = true;
  drag(sheet, handle, QPointF(83.4, 71.0));
  CHECK(landsAt(sheet.landingCross(), QPointF(85.0, 60.0)));
  drop(sheet, QPointF(83.4, 71.0));
  CHECK(depths == 3 && same(depthTo, QPointF(85.0, 60.0)));
  drag(sheet, handle, QPointF(83.4, 71.0), Qt::ShiftModifier);
  drop(sheet, QPointF(83.4, 71.0), Qt::ShiftModifier);
  CHECK(depths == 4 && same(depthTo, QPointF(83.4, 60.0)));
  // Of a section not selected it is no handle.
  sheet.selectView(2);
  drag(sheet, handle, QPointF(83.4, 71.0));
  drop(sheet, QPointF(83.4, 71.0));
  CHECK(depths == 4);
  return failures;
}

MITCAD_UNIT_TEST(drawingSectionGridTests);
