// SPDX-License-Identifier: MIT
#pragma once

// The size Insert from Library opens at (mitcad#6923; also for Replace
// Component), in logical pixels: 80 % of its screen's available area in each
// direction, at most 1600 x 1000 and at least the 1180 x 680 it had on every
// screen, where the screen has the room; or the size the user gave it last
// (the setting libraryBrowser/size), brought into the screen. Plain Qt Core,
// for the unit test.

#include <QSize>

namespace mitcad {

// `available`: the screen's available area; `frame`: the room the window's
// title bar and borders take of it; `kept`: the size kept, invalid for none.
QSize libraryWindowSize(const QSize& available, const QSize& frame, const QSize& kept = QSize());

// The width of the details column beside the results, of `across` for both,
// where the size is chosen on Place Component's card: the room of a large
// window goes to the tiles first, the column keeps `least` (its page's) and
// at most 360 of its own and `extra` (its scroll bar and margins), the
// results at least `besideLeast`.
int libraryDetailsWidth(int across, int least, int extra, int besideLeast);

} // namespace mitcad
