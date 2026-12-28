// SPDX-License-Identifier: MIT
// The light Simulate's stock shows (view/CamStockOverlay.cpp): a studio
// round the view, worked out once into a small picture that a surface's
// normal looks up, so that a pixel costs one texture read however the
// studio looks. Cheap enough for the graphics built into a processor.
#pragma once

#include <cstdint>
#include <vector>

namespace mitcad {

// `size` x `size` pixels, four bytes each, the first row at the bottom:
// a disc of kStockShineDisc times the picture's side round its middle, the
// place (x, y) of the unit disc for the normal (x, y, z) of the view's axes
// (x to the right, y up, z to the eye); beyond it the rim's light. Red, green and blue
// are what metal mirrors there, alpha how brightly paint is lit: 255 is
// kStockShineTop times white. As the screen shows light, about the square
// root of linear light, so that dark tones keep their steps.
constexpr double kStockShineTop = 1.5;
constexpr double kStockShineDisc = 0.44;
std::vector<std::uint8_t> stockShine(int size);

} // namespace mitcad
