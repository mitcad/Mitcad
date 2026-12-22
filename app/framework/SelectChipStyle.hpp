// SPDX-License-Identifier: MIT
#pragma once

// The Floating command panel's selection chip (CommandPanel's styleSelect):
// a control of the control radius, filled with the accent colour while its
// input is the one that takes the picks, its text and border in the error
// colour while picks of it are gone (mitcad#1780) or an error is about them
// (the `missing` property), in the warning colour while a warning is
// (mitcad#5895, the `warned` property). Every colour is the given palette's,
// the panel's own (mitcad#5965: a Floating panel whose palette is not the
// application's showed the warning in the application's colour). Plain Qt
// Gui.

#include <QPalette>
#include <QString>

namespace mitcad {

// The chip's style sheet in the colours of `palette` with corners of
// `radius` pixels.
QString selectChipStyleSheet(const QPalette& palette, int radius);

} // namespace mitcad
