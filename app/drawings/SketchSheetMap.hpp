// SPDX-License-Identifier: MIT
#pragma once

// A drawing sketch's plane on the sheet (mitcad#5845): the `drawing_sketch`
// query's `map` (core/model-api/src/drawing_sketch_editor.rs). A point of
// the sketch (mm, true size, its own coordinates) is turned by `turn`
// degrees counter-clockwise into its view's coordinates, then lies at
// `place + scale * (closed(view) - closed(anchor))` on the sheet (mm, y up),
// where `closed` closes the view's breaks (mitcad#6318, the map's `breaks`):
// what lies beyond a band moves back by its length less its gap, and what
// lies inside one, which the view leaves out, is squeezed into the gap, as
// the model's own map (`ViewMap`, core/model-drawing/src/clip.rs). Plain Qt;
// the Design sketch editor on the sheet (DrawingSketchEditor.hpp) places the
// sketch with it.

#include <utility>
#include <vector>

#include <QJsonObject>
#include <QPointF>
#include <QString>

namespace mitcad::drawings {

struct SketchSheetMap {
  // A band the view leaves out, in its coordinates (mm): from `from` to `to`
  // along its x (`axis` 0) or y (1), `gap` mm of paper left of it.
  struct Break {
    int axis = 0;
    double from = 0.0;
    double to = 0.0;
    double gap = 0.0;
    bool operator==(const Break& other) const {
      return axis == other.axis && from == other.from && to == other.to && gap == other.gap;
    }
  };

  double scale = 1.0;
  QPointF anchor;
  QPointF place;
  double turn = 0.0;
  // In order of `from`.
  std::vector<Break> breaks;

  // The query's `map`; a scale that is not above zero is 1.
  static SketchSheetMap fromJson(const QJsonObject& map);
  QPointF toSheet(const QPointF& sketch) const;
  QPointF toSketch(const QPointF& sheet) const;
  // A vector of the sketch on the sheet, on one side of every break.
  QPointF alongSheet(const QPointF& sketch) const;
  // Whether a point of the sketch lies in a part the view leaves out; one on
  // a band's side is shown.
  bool leavesOut(const QPointF& sketch) const;
  // The parts of the straight piece between two points of the sketch that
  // the view shows: where each starts and ends, 0 to 1 along it, in order.
  std::vector<std::pair<double, double>> shownParts(const QPointF& from, const QPointF& to) const;
  // "scale 2, turn 30, anchor 0.000,0.000, place 100.000,50.000", with
  // breaks also ", broken x 10.000 to 25.000 (gap 4)" for each.
  QString describe() const;
  bool operator==(const SketchSheetMap& other) const;
  bool operator!=(const SketchSheetMap& other) const { return !(*this == other); }

private:
  double closed(int axis, double v) const;
  double opened(int axis, double v) const;
};

} // namespace mitcad::drawings
