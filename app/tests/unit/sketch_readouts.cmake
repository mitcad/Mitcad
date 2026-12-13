# SPDX-License-Identifier: MIT
# The 2D sketch editor's readouts (mitcad#4493): the app theme's colors with
# their contrast over any view background, and one width for every row
# shown (sketch/SketchReadouts.cpp; Theme.cpp is already in test_app).
target_sources(test_app PRIVATE tests/sketch_readouts.cpp sketch/SketchReadouts.cpp sketch/SketchReadouts.hpp)
