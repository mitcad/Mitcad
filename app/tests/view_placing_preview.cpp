// SPDX-License-Identifier: MIT
// A new drawing view's preview while it is placed (mitcad#5931,
// drawings/ViewPlacingPreview.hpp): the model's drawing_view_preview answer
// read (an answer without a place or an offset, or one the cache could not
// give, is none), moved with the pointer as the model places the view (the
// place for the click, on the grid unless Shift or Alt is held, then on its
// line along its parent, or where it is for a revolved cross-section) with
// its box and lines; a projected view's side of its parent by the eighth of
// the turn the click lies in, as the model's; an auxiliary view's side of
// its edge; Preview drawing views while placing on by default and kept.
#include "UnitTests.hpp"
#include "drawings/DrawingPreferences.hpp"
#include "drawings/ViewPlacingPreview.hpp"

#include <cmath>
#include <cstdio>
#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QSettings>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "view_placing_preview.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool near(const QPointF& a, const QPointF& b) { return std::abs(a.x() - b.x()) < 1e-9 && std::abs(a.y() - b.y()) < 1e-9; }

QJsonArray xy(double x, double y) { return QJsonArray{x, y}; }

// A view projected beside its parent as the model answers it: its place
// 180,110 for a click at 200,120 (its box's middle there), on a 5 mm grid,
// kept in line with its parent (along x), a 40 x 20 box and two lines.
QJsonObject besideAnswer() {
  return QJsonObject{
      {QStringLiteral("drawing"), QStringLiteral("D1")},
      {QStringLiteral("sheet"), 0},
      {QStringLiteral("view"), 2},
      {QStringLiteral("type"), QStringLiteral("projected")},
      {QStringLiteral("place"), xy(180.0, 110.0)},
      {QStringLiteral("offset"), xy(-20.0, -10.0)},
      {QStringLiteral("scale"), 1.0},
      {QStringLiteral("box"), QJsonArray{xy(180.0, 110.0), xy(220.0, 130.0)}},
      {QStringLiteral("motion"), QStringLiteral("along")},
      {QStringLiteral("along"), xy(1.0, 0.0)},
      {QStringLiteral("grid"), 5.0},
      {QStringLiteral("side"), QStringLiteral("right")},
      {QStringLiteral("lines"),
       QJsonArray{QJsonArray{xy(0.0, 0.0), xy(40.0, 0.0), xy(40.0, 20.0)}, QJsonArray{xy(0.0, 20.0), xy(0.0, 0.0)},
                  // A line of one point is no line.
                  QJsonArray{xy(5.0, 5.0)}}},
      {QStringLiteral("points"), 6},
      {QStringLiteral("thinned"), false},
  };
}

} // namespace

int viewPlacingPreviewTests() {
  using mitcad::drawings::ViewPlacingPreview;

  // Read: its place, box, grid, line and lines.
  const std::optional<ViewPlacingPreview> beside = ViewPlacingPreview::fromAnswer(besideAnswer());
  CHECK(beside.has_value());
  if (beside) {
    CHECK(beside->type == QStringLiteral("projected"));
    CHECK(beside->view == 2);
    CHECK(near(beside->place, QPointF(180.0, 110.0)));
    CHECK(near(beside->offset, QPointF(-20.0, -10.0)));
    CHECK(beside->box == QRectF(180.0, 110.0, 40.0, 20.0));
    CHECK(beside->grid == 5.0);
    CHECK(beside->motion == ViewPlacingPreview::Motion::Along);
    CHECK(near(beside->along, QPointF(1.0, 0.0)));
    CHECK(beside->side == QStringLiteral("right"));
    CHECK(beside->lines.size() == 2);
    CHECK(beside->points == 5);
    // Clicked at 223.9,131.6: its place 203.9,121.6 for the click, on the
    // grid 205,120, then in line with its parent: 205,110; its box moved
    // with it.
    const QPointF snapped = beside->placeFor(QPointF(223.9, 131.6), true);
    CHECK(near(snapped, QPointF(205.0, 110.0)));
    CHECK(beside->boxAt(snapped) == QRectF(205.0, 110.0, 40.0, 20.0));
    // Shift or Alt: off the grid, still in line.
    CHECK(near(beside->placeFor(QPointF(223.9, 131.6), false), QPointF(203.9, 110.0)));
    CHECK(beside->describe().startsWith(QStringLiteral("projected at 180.0,110.0, 40.0 x 20.0 mm")));
  }

  // A base view anywhere: on the grid as the click's command puts it.
  QJsonObject anywhere = besideAnswer();
  anywhere.insert(QStringLiteral("type"), QStringLiteral("base"));
  anywhere.insert(QStringLiteral("motion"), QStringLiteral("free"));
  anywhere.remove(QStringLiteral("along"));
  const std::optional<ViewPlacingPreview> base = ViewPlacingPreview::fromAnswer(anywhere);
  CHECK(base.has_value());
  if (base) {
    CHECK(base->motion == ViewPlacingPreview::Motion::Free);
    CHECK(near(base->placeFor(QPointF(301.3, 231.7), true), QPointF(280.0, 220.0)));
    CHECK(near(base->placeFor(QPointF(301.3, 231.7), false), QPointF(281.3, 221.7)));
  }
  // Without a grid snapped to, where the click puts it.
  anywhere.remove(QStringLiteral("grid"));
  const std::optional<ViewPlacingPreview> loose = ViewPlacingPreview::fromAnswer(anywhere);
  CHECK(loose && near(loose->placeFor(QPointF(301.3, 231.7), true), QPointF(281.3, 221.7)));

  // A revolved cross-section stays on its line.
  QJsonObject revolved = besideAnswer();
  revolved.insert(QStringLiteral("motion"), QStringLiteral("fixed"));
  const std::optional<ViewPlacingPreview> fixed = ViewPlacingPreview::fromAnswer(revolved);
  CHECK(fixed && near(fixed->placeFor(QPointF(10.0, 10.0), true), QPointF(180.0, 110.0)));

  // An auxiliary view's line need not be along an axis; a direction that
  // is not a unit one is made one.
  QJsonObject slanted = besideAnswer();
  slanted.insert(QStringLiteral("along"), xy(3.0, 4.0));
  slanted.remove(QStringLiteral("grid"));
  const std::optional<ViewPlacingPreview> auxiliary = ViewPlacingPreview::fromAnswer(slanted);
  CHECK(auxiliary.has_value());
  if (auxiliary) {
    CHECK(near(auxiliary->along, QPointF(0.6, 0.8)));
    // 25 mm along the line from its place stays on it; across it, back on it.
    CHECK(near(auxiliary->placeFor(QPointF(215.0, 140.0), true), QPointF(195.0, 130.0)));
    CHECK(near(auxiliary->placeFor(QPointF(192.0, 126.0), true), QPointF(180.0, 110.0)));
  }

  // Not a preview: the cache could not give it, or an older model's answer.
  CHECK(!ViewPlacingPreview::fromAnswer(QJsonObject{{QStringLiteral("uncached"), true}}));
  QJsonObject older = besideAnswer();
  older.remove(QStringLiteral("offset"));
  CHECK(!ViewPlacingPreview::fromAnswer(older));
  QJsonObject boxless = besideAnswer();
  boxless.insert(QStringLiteral("box"), QJsonArray{xy(1.0, 2.0)});
  CHECK(!ViewPlacingPreview::fromAnswer(boxless));

  // A projected view's side as the model works it out.
  using mitcad::drawings::projectedSideTowards;
  const QPointF parent(100.0, 120.0);
  CHECK(projectedSideTowards(parent, QPointF(181.2, 117.4)) == QStringLiteral("right"));
  CHECK(projectedSideTowards(parent, QPointF(100.0, 200.0)) == QStringLiteral("above"));
  CHECK(projectedSideTowards(parent, QPointF(200.0, 220.0)) == QStringLiteral("above_right"));
  CHECK(projectedSideTowards(parent, QPointF(10.0, 210.0)) == QStringLiteral("above_left"));
  CHECK(projectedSideTowards(parent, QPointF(20.0, 125.0)) == QStringLiteral("left"));
  CHECK(projectedSideTowards(parent, QPointF(20.0, 40.0)) == QStringLiteral("below_left"));
  CHECK(projectedSideTowards(parent, QPointF(101.0, 20.0)) == QStringLiteral("below"));
  CHECK(projectedSideTowards(parent, QPointF(190.0, 30.0)) == QStringLiteral("below_right"));

  // An auxiliary view's side of its edge.
  using mitcad::drawings::sideOfEdge;
  CHECK(sideOfEdge(QPointF(0.0, 0.0), QPointF(10.0, 0.0), QPointF(5.0, 3.0)) == 1);
  CHECK(sideOfEdge(QPointF(0.0, 0.0), QPointF(10.0, 0.0), QPointF(5.0, -3.0)) == -1);
  CHECK(sideOfEdge(QPointF(0.0, 0.0), QPointF(10.0, 0.0), QPointF(20.0, 0.0)) == 0);

  // Preview drawing views while placing: on by default, kept off.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings settings(directory.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);
  CHECK(mitcad::drawings::viewPreviewsWhilePlacing(settings));
  settings.setValue(QStringLiteral("drawing/previewViewsWhilePlacing"), false);
  settings.sync();
  {
    const QSettings again(directory.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);
    CHECK(!mitcad::drawings::viewPreviewsWhilePlacing(again));
  }
  return failures;
}

MITCAD_UNIT_TEST(viewPlacingPreviewTests);
