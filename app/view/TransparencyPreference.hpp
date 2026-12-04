// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Default transparency (mitcad#3250, GitHub
// mitcad/Mitcad#898): how see-through the shaded view draws the faces of
// the bodies and the component contents marked Transparent (mitcad#1093),
// in percent, 5 to 95, 75 by default (the level Transparent always had).
// A setting of the user's, kept in the application's settings
// ("view/transparency"); whether a body or an occurrence is transparent
// stays the design's. Changing it redraws the transparent bodies of every
// open window (TransparencyNotifier::changed, OcctViewer::setTransparentLevel).

#include <QObject>

namespace mitcad {

constexpr int kMinTransparency = 5;
constexpr int kMaxTransparency = 95;
constexpr int kDefaultTransparency = 75;

// A level within kMinTransparency to kMaxTransparency.
int boundedTransparency(int percent);

// The saved level (QSettings of the application): the default when none
// or no number is kept, a number outside the range bounded to it.
int savedTransparency();

// Saves the level (bounded to the range) and tells TransparencyNotifier;
// false when it was already so.
bool saveTransparency(int percent);

// Tells the windows that the level changed (saveTransparency), so that
// they draw their transparent bodies with it.
class TransparencyNotifier : public QObject {
  Q_OBJECT

public:
  static TransparencyNotifier& instance();

signals:
  void changed(int percent);
};

} // namespace mitcad
