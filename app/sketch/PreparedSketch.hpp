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

struct PreparedSketch {
  // A sketch that could not be read is entered as before, without it.
  bool read = false;
  rust::String text;  // the `sketch` query's answer as the model gave it
  QJsonObject answer; // the same, parsed
  LoadedSketch loaded;

  // Its points and curves: what the entry's own time goes with.
  std::size_t items() const { return loaded.model.points.size() + loaded.model.curves.size(); }
};

} // namespace mitcad::sketch
