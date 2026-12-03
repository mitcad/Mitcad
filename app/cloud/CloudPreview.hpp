// SPDX-License-Identifier: MIT
#pragma once

// A MitCad Cloud project's picture (mitcad#2357, app/COMMANDS.md "MitCad
// Cloud projects"): each save of a design in a MitCad Cloud working copy
// writes `.mitcad/preview.png`, the picture MitCad Cloud's Community shows
// on the project's card, and the save uploads it as one more file version
// of the project (core/cloud's workcopy sends it before the design).
//
// The picture is made as the Start page's design previews are, from the 3D
// view: rendered offscreen at 1200 x 900 with a transparent background
// (OcctViewer::snapshot, on the UI thread, which owns the view's OpenGL
// context). Its PNG is made, compared and written here, on a thread of the
// save's (CloudController): at most about 300 kB, made smaller only when a
// design full of detail would not fit at 1200 x 900. It is written only
// when its hash differs from the file there, so a save that changes
// nothing in the picture adds no version.
//
// Never for a local or git project, a loose file, or while MitCad Cloud is
// off (rootFor). The `.mitcad/` folder stays hidden in the app's project
// views: their listings skip names that start with a dot. Plain Qt Gui,
// for app.unit.

#include <QByteArray>
#include <QImage>
#include <QSize>
#include <QString>

#include "../files/Projects.hpp"

namespace mitcad::cloudpreview {

// The picture's size, and the most its PNG takes.
inline constexpr int kWidth = 1200;
inline constexpr int kHeight = 900;
inline constexpr qsizetype kMaxBytes = 300 * 1000;
// The narrowest a picture is made to fit kMaxBytes.
inline constexpr int kMinWidth = 400;

// The picture's path in the project: ".mitcad/preview.png".
QString relativePath();
// Its file in the working copy at `root`.
QString filePath(const QString& root);

// The working copy whose picture a save of `design` writes: the project's
// folder while it is a MitCad Cloud working copy, MitCad Cloud is on and
// the design is in it; "" for a local or git project, a loose file, a
// design saved elsewhere, or while MitCad Cloud is off.
QString rootFor(const ProjectState& project, bool cloudOn, const QString& design);

// The picture's PNG, compressed as much as PNG goes; while it is over
// kMaxBytes, the picture a fifth narrower (its shape kept, not below
// kMinWidth). Empty for a null image. `size` gets the size written.
QByteArray png(const QImage& image, QSize* size = nullptr);

// What write() did.
struct Written {
  bool changed = false; // written: the file was not there or its hash differed
  QSize size;           // the picture's size
  qsizetype bytes = 0;  // its PNG's size
  QString error;        // why it could not be made or written ("" none)
};

// Writes the picture of `image` as the working copy's `.mitcad/preview.png`
// when its hash differs from the file's there (atomically: the old file
// stays until the new one is whole).
Written write(const QString& root, const QImage& image);

} // namespace mitcad::cloudpreview
