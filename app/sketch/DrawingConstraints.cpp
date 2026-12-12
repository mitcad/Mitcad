// SPDX-License-Identifier: MIT
#include "DrawingConstraints.hpp"

#include <QSettings>

namespace mitcad::sketch {

QString addConstraintsWhileDrawingKey() { return QStringLiteral("sketch/addConstraintsWhileDrawing"); }

bool addConstraintsWhileDrawing() { return QSettings().value(addConstraintsWhileDrawingKey(), true).toBool(); }

void saveAddConstraintsWhileDrawing(bool on) { QSettings().setValue(addConstraintsWhileDrawingKey(), on); }

void resetAddConstraintsWhileDrawing() { QSettings().remove(addConstraintsWhileDrawingKey()); }

} // namespace mitcad::sketch
