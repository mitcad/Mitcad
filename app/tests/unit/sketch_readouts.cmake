# SPDX-License-Identifier: MIT
# The 2D sketch editor's readouts (mitcad#4493): one width for every row shown
# (sketch/SketchReadouts.cpp; Theme.cpp is already in test_app).
target_sources(test_app PRIVATE tests/sketch_readouts.cpp sketch/SketchReadouts.cpp sketch/SketchReadouts.hpp)
