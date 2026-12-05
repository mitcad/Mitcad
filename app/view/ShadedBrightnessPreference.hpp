// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Brightness in Dark (mitcad#3285, GitHub
// mitcad/Mitcad#1114): how bright the 3D view lights the shaded bodies
// while MitCad's theme is dark, in percent of the standard lighting, 40 to
// 100, 75 by default (gentler than the light theme's, which is always
// 100). A setting of the user's, kept in the application's settings
// ("view/darkShadedBrightness") and shared by every design; the bodies'
// and faces' appearances stay the design's, and the rendered view's
// exposure stays Render Environment's. The view applies it through its
// lights (OcctViewer::setShadedBrightness); changing it relights every
// open window (ShadedBrightnessNotifier::changed).

#include <QObject>

namespace mitcad {

constexpr int kMinShadedBrightness = 40;
constexpr int kMaxShadedBrightness = 100;
constexpr int kDefaultDarkShadedBrightness = 75;
// The light theme's lighting, which the dark theme's is a share of.
constexpr int kStandardShadedBrightness = 100;

// A level within kMinShadedBrightness to kMaxShadedBrightness.
int boundedShadedBrightness(int percent);

// The saved level for the dark theme (QSettings of the application): the
// default when none or no number is kept, a number outside the range
// bounded to it.
int savedDarkShadedBrightness();

// Saves the dark theme's level (bounded to the range) and tells
// ShadedBrightnessNotifier; false when it was already so.
bool saveDarkShadedBrightness(int percent);

// The level the view lights its shaded bodies with: `darkLevel` (bounded)
// while the theme is dark, the standard lighting (100) while it is light.
int shadedBrightnessFor(bool dark, int darkLevel);

// Tells the windows that the dark theme's level changed
// (saveDarkShadedBrightness), so that they light their views with it.
class ShadedBrightnessNotifier : public QObject {
  Q_OBJECT

public:
  static ShadedBrightnessNotifier& instance();

signals:
  void changed(int percent);
};

} // namespace mitcad
