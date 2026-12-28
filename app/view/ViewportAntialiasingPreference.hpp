// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Graphics › Anti-aliasing (mitcad#5002, GitHub
// mitcad/Mitcad#1649): the 3D view's multisampling, Auto (the default, four
// samples), Off, 2x, 4x or 8x; none on Windows with an Intel driver, whatever
// is kept (mitcad#2874, mitcad#7299; view/ViewportSamples.hpp decides with
// the driver). Kept in
// the user's settings on this computer ("view/viewportAntialiasing":
// "auto", "off", "2x", "4x" or "8x"); not in an exported settings file, as
// what a graphics driver draws well belongs to its computer. Every open
// window's view follows a change at once (ViewportAntialiasingNotifier,
// OcctViewer::setViewportAntialiasing), Preferences' preview too.
// MITCAD_VIEWPORT_AA decides over it when set.

#include <QObject>

#include "view/ViewportSamples.hpp"

namespace mitcad {

// The saved choice (QSettings of the application); Auto when none or an
// unknown one is kept.
ViewportAntialiasing savedViewportAntialiasing();

// Saves the choice and tells every window (ViewportAntialiasingNotifier);
// false when it was already so.
bool saveViewportAntialiasing(ViewportAntialiasing choice);

// Tells every window to draw with `choice` without saving it: Preferences'
// preview, and the saved choice again when the dialog is cancelled.
void previewViewportAntialiasing(ViewportAntialiasing choice);

// Tells the windows which choice their views draw with.
class ViewportAntialiasingNotifier : public QObject {
  Q_OBJECT

public:
  static ViewportAntialiasingNotifier& instance();

signals:
  void changed(mitcad::ViewportAntialiasing choice);
};

} // namespace mitcad
