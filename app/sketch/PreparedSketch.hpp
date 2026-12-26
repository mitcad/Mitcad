// SPDX-License-Identifier: MIT
#pragma once

// A sketch read and loaded before sketch mode is entered (mitcad#6364,
// MainWindow::prepareSketch): what the entry needs of it that changes
// nothing in the window, made on the model's worker, so that a dense
// drawing's entry can be canceled while it is made.

#include <cstddef>

#include <QJsonObject>

#include "SketchModel.hpp"
#include "rust/cxx.h"

namespace mitcad::sketch {

// A dense sketch: from so many points and curves on the entry shows its
// progress without waiting for the time a job waits for its own (the change
// of state and the first frames of a sketch of 45 000 to 56 000 took one to
// three seconds in the bundle checks, after a read of a quarter to a third
// of a second), and the answer a refresh read is kept for the entry
// (mitcad#6489). An ordinary sketch, and one of a few thousand, does neither.
inline constexpr std::size_t kDenseSketchItems = 20000;

struct PreparedSketch {
  // A sketch that could not be read is entered as before, without it.
  bool read = false;
  rust::String text;  // the `sketch` query's answer as the model gave it (none: a kept one)
  QJsonObject answer; // the same, parsed
  LoadedSketch loaded;

  // Its points and curves: what the entry's own time goes with.
  std::size_t items() const { return loaded.model.points.size() + loaded.model.curves.size(); }
};

} // namespace mitcad::sketch
