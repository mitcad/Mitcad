// SPDX-License-Identifier: MIT
#pragma once

// A 3D mouse on a drawing's sheet (mitcad#3132, GitHub mitcad/Mitcad#981):
// the pure step that pans and zooms the sheet by SpaceMouseController's
// rates, and what a button's command does while a drawing is open. The
// sheet stays planar: it takes the pan and the zoom only (the controller
// gives it no rotation, SpaceMouseController::Hooks::planar), in the 3D
// mouse's Navigation mode's direction, at its speed and with its axes and
// reversals, as the 3D view takes them. DrawingSheetView calls the step at
// each frame of a motion; the unit tests call it with times of their own
// (tests/space_mouse_sheet.cpp).

#include <algorithm>
#include <cmath>

#include <QPointF>
#include <QString>

#include "SpaceMouseButtons.hpp"
#include "SpaceMouseNavigation.hpp"

namespace mitcad {

// The sheet's place in its widget: pixels per sheet millimetre and where
// the sheet's lower left corner is (widget pixels, y down), as
// DrawingSheetView keeps them.
struct SpaceMouseSheetPlace {
  double zoom = 1.0;
  QPointF origin;
};

// The sheet after `seconds` of `asked` in `mode`. In Object mode the sheet
// follows the cap: pushed to the right it moves to the right, lifted it
// moves up, pulled toward the user it comes closer (zooms in); in Camera
// and Fly every motion is the other way round, as the camera moves in the
// 3D view (spaceMouseMove). The pan is in heights of the widget (`height`
// pixels) per second, the zoom in e-folds per second about `centre` (the
// widget's middle), kept between `minZoom` and `maxZoom`. Rotation rates
// are ignored. A step that makes no place leaves the sheet where it was.
inline SpaceMouseSheetPlace spaceMouseSheetStep(const SpaceMouseSheetPlace& place, const QPointF& centre,
                                                double height, const SpaceMouseRates& asked, double seconds,
                                                SpaceMouseMode mode, double minZoom, double maxZoom) {
  if (!(seconds >= 0.0) || !std::isfinite(seconds) || !(place.zoom > 0.0) || !std::isfinite(place.zoom) ||
      !(height > 0.0) || !std::isfinite(height)) {
    return place;
  }
  const double sign = mode == SpaceMouseMode::Object ? 1.0 : -1.0;
  const double panX = sign * asked.panX;
  const double panY = sign * asked.panY;
  const double zoom = sign * asked.zoom;
  if (!std::isfinite(panX) || !std::isfinite(panY) || !std::isfinite(zoom)) {
    return place;
  }
  SpaceMouseSheetPlace result = place;
  // Widget y grows downward: the sheet lifted moves to a smaller y.
  result.origin += QPointF(panX * seconds * height, -panY * seconds * height);
  const double zoomed = std::clamp(place.zoom * std::exp(zoom * seconds), minZoom, maxZoom);
  if (zoomed != place.zoom) {
    // The sheet's point at `centre` stays there.
    result.origin = centre - (centre - result.origin) * (zoomed / place.zoom);
    result.zoom = zoomed;
  }
  if (!std::isfinite(result.origin.x()) || !std::isfinite(result.origin.y()) || !(result.zoom > 0.0)) {
    return place;
  }
  return result;
}

// What a 3D mouse button's command does while a drawing is open: Fit fits
// the sheet; the commands that orient or project the 3D view (Home, the
// standard views, Look At, the projections) do nothing, the 3D view
// staying as it was under the drawing; any other command runs as it does
// outside a drawing (Lock Rotation, a command kept from the settings).
enum class SpaceMouseSheetCommand { Run, FitSheet, Nothing };

inline SpaceMouseSheetCommand spaceMouseSheetCommand(const QString& id) {
  if (id == QLatin1String("view.fit")) {
    return SpaceMouseSheetCommand::FitSheet;
  }
  if (isSpaceMouseStandardView(id) || id == QLatin1String("view.iso") || id == QLatin1String("view.home") ||
      id == QLatin1String("view.look_at") || id == QLatin1String("view.orthographic") ||
      id == QLatin1String("view.perspective") || id == QLatin1String("view.perspective_orthographic_faces") ||
      id.startsWith(QLatin1String("view.turn_"))) {
    return SpaceMouseSheetCommand::Nothing;
  }
  return SpaceMouseSheetCommand::Run;
}

} // namespace mitcad
