# SPDX-License-Identifier: MIT
# Raster images of 2D drafting (mitcad#5219): an image of the tiles parsed,
# its file found, decoded once into a pyramid of resolutions whose level
# follows the view's pixels, adjusted, and painted clipped, inverted and
# faded. Plain Qt Gui.
target_sources(test_app PRIVATE tests/draft_images.cpp drawings/DraftImages.cpp drawings/DraftImages.hpp
                                drawings/DraftingTiles.cpp drawings/DraftingTiles.hpp)
