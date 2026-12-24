// SPDX-License-Identifier: MIT
#pragma once

// A drawing sketch's plane on the sheet (mitcad#5845): the `drawing_sketch`
// query's `map` (core/model-api/src/drawing_sketch_editor.rs). A point of
// the sketch (mm, true size, its own coordinates) is turned by `turn`
// degrees counter-clockwise into its view's coordinates, then lies at
// `place + scale * (view - anchor)` on the sheet (mm, y up). A broken view's
// breaks are not followed. Plain Qt; the Design sketch editor on the sheet
// (DrawingSketchEditor.hpp) places the sketch with it.

#include <QJsonObject>
#include <QPointF>
#include <QString>

namespace mitcad::drawings {

struct SketchSheetMap {
  double scale = 1.0;
  QPointF anchor;
  QPointF place;
  double turn = 0.0;

  // The query's `map`; a scale that is not above zero is 1.
  static SketchSheetMap fromJson(const QJsonObject& map);
  QPointF toSheet(const QPointF& sketch) const;
  QPointF toSketch(const QPointF& sheet) const;
  // A vector of the sketch on the sheet.
  QPointF alongSheet(const QPointF& sketch) const;
  // "scale 2, turn 30, anchor 0.000,0.000, place 100.000,50.000"
  QString describe() const;
  bool operator==(const SketchSheetMap& other) const;
  bool operator!=(const SketchSheetMap& other) const { return !(*this == other); }
};

} // namespace mitcad::drawings
