// SPDX-License-Identifier: MIT
#pragma once

// View › Zoom to Scale… (mitcad#5164, GitHub mitcad/Mitcad#1691;
// app/COMMANDS.md "Zoom to Scale"), ViewController::showZoomToScale: the
// screen a widget is on as the zoom reads it, and the Screen Calibration
// dialog that Preferences › Display › Screen size › Calibrate… and the Zoom
// to Scale dialog's Calibrate Screen… open (view/ScreenScale.hpp keeps
// what it measures).
//
// Qt Widgets.

#include <QString>

#include "ScreenScale.hpp"

class QWidget;

namespace mitcad {

// The screen a widget is on.
struct ViewScreen {
  // screenKey of the screen's name and geometry.
  QString key;
  // The widget's device pixel ratio.
  double devicePixelRatio = 1.0;
  // systemPixelsPerMm of the screen's physical dots per inch and the ratio.
  double systemPixelsPerMm = 0.0;
};
ViewScreen viewScreen(const QWidget* widget);

// The Screen Calibration dialog over `parent`: a line drawn at a nominal
// 100 mm on `screen` at the density it has now (calibrated or the system's)
// and a field for the length a ruler measures. OK sets the screen's density
// in `calibrations` from the length; Clear Calibration removes it (the
// system's density again). True when either closed the dialog; logs
// "Screen calibration <screen>: <px per mm> px/mm" or "Screen calibration
// <screen>: cleared, <px per mm> px/mm from the system".
bool editScreenCalibration(QWidget* parent, const ViewScreen& screen, ScreenCalibrations& calibrations);

} // namespace mitcad
