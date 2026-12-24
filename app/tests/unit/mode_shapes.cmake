# SPDX-License-Identifier: MIT
# Modal and buckling results in the Simulate workspace (mitcad#3276): the modes'
# labels and a mode shape's animation: plain Qt Core.
target_sources(test_app PRIVATE tests/mode_shapes.cpp simulate/ModeShapes.cpp simulate/ModeShapes.hpp)
