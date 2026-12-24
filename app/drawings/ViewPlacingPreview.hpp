// SPDX-License-Identifier: MIT
#pragma once

// A new drawing view's preview while it is placed (mitcad#5931,
// app/COMMANDS.md "Previews of views being placed"): the model's
// `drawing_view_preview` answer for the view a click would add (its place,
// scale, box and visible lines simplified to the screen's pixel, relative to
// its place), read once for each set of the tool's options and picks, and
// moved with the pointer here, as the model would place the view at the
// pointer: the place for a click there (`offset`), on the drawing's grid
// while the command snaps to it (`grid`, not with Shift or Alt), then on the
// line through the answer's place that keeps it in line with its parent
// (`along`), or where it is (`fixed`: a revolved cross-section). A move asks
// the model nothing. Plain Qt Core.

#include <optional>

#include <QJsonObject>
#include <QPointF>
#include <QRectF>
#include <QString>
#include <QVector>

namespace mitcad::drawings {

struct ViewPlacingPreview {
  enum class Motion { Free, Along, Fixed };

  QString type; // base, projected, section, detail, auxiliary
  int view = 0; // the id the view would get
  // Its place (sheet mm) for the click it was asked for, and its place
  // before the grid and its line less that click.
  QPointF place;
  QPointF offset;
  QRectF box; // sheet mm, for `place`
  double scale = 0.0;
  // The grid step the command snapped its place to; 0 when it did not.
  double grid = 0.0;
  Motion motion = Motion::Free;
  QPointF along; // a unit direction on the sheet, with Motion::Along
  QString side;  // a projected view's side of its parent
  // Its lines relative to `place`, sheet mm.
  QVector<QVector<QPointF>> lines;
  int points = 0;
  bool thinned = false; // the shortest lines left out

  // The answer read; nullopt for one without a place, a box or an offset
  // (an older model, `uncached`).
  static std::optional<ViewPlacingPreview> fromAnswer(const QJsonObject& answer);

  // Its place for a click at `at` (sheet mm); on the grid when the answer
  // snapped to one and `snaps` (Shift or Alt not held).
  QPointF placeFor(const QPointF& at, bool snaps) const;
  // Its box at that place.
  QRectF boxAt(const QPointF& at) const { return box.translated(at - place); }

  // A line for the log: "projected at 150,120, 40 x 20 mm, 1:1, 12 lines".
  QString describe() const;
};

// The side of its parent a projected view clicked at `at` stands on, as the
// model works it out from the middle of the parent's box (its `side` when
// left out): right, above_right, above, above_left, left, below_left,
// below, below_right by the eighth of the turn `at` lies in.
QString projectedSideTowards(const QPointF& parentMiddle, const QPointF& at);

// Which side of a straight edge (sheet mm) `at` lies on: 1 left of it as
// drawn from its first point, -1 right of it, 0 on its line; an auxiliary
// view looks from that side.
int sideOfEdge(const QPointF& from, const QPointF& to, const QPointF& at);

} // namespace mitcad::drawings
