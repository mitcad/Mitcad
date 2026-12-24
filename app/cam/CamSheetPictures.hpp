// SPDX-License-Identifier: MIT
#pragma once

// The setup sheet's pictures (setup sheets SS4, docs/cam.md "Setup sheet"):
// the model's sheet (`cam_setup_sheet` with `pictures`) leaves a place for
// each of a setup's, an `<img>` with `data-mitcad-picture="iso-<id>"` or
// `"top-<id>"`, between the comments `<!--mitcad pictures <id>-->` and
// `<!--/mitcad pictures <id>-->`; the
// application renders the setup offscreen (MainWindow::fillCamSheetPictures)
// and puts each picture into its place as a PNG in the page, so the sheet
// stays one file. Plain Qt Core, for app.unit.

#include <QByteArray>
#include <QString>

#include "CamToolpaths.hpp"

namespace mitcad::cam {

// The pictures' size in pixels: sharp when printed 16 cm wide.
inline constexpr int kSheetPictureWidth = 1600;
inline constexpr int kSheetPictureHeight = 1000;

// Where a picture looks from, in the design's coordinates: the direction
// the camera looks along and its up, from the setup's work axes: `top`
// looking down the work Z with the work Y up (X to the right, as the
// operator sees the table from the front); else from the front right above
// (the work X, -Y and Z), the work Z up.
struct SheetView {
  Point3 direction{0.0, 0.0, -1.0};
  Point3 up{0.0, 1.0, 0.0};
};
SheetView sheetView(const WorkFrame& frame, bool top);

// `html` with the picture `key`'s place ("iso-3") given `png` (its `src` a
// data URI);
// how many places were filled in `filled`, where given.
QString putSheetPicture(const QString& html, const QString& key, const QByteArray& png, int* filled = nullptr);

// `html` without the setup `setup`'s pictures' places (when they cannot be
// made).
QString dropSheetPictures(const QString& html, int setup);

} // namespace mitcad::cam
