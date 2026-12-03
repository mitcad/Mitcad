# SPDX-License-Identifier: MIT
# Sketch curves' dashes laid on the curves (mitcad#3076): the pieces of a
# dashed or dash-dot curve, shared by the view and the sketch overlay
# (plain C++).
target_sources(test_app PRIVATE tests/sketch_dashes.cpp view/SketchDashes.cpp view/SketchDashes.hpp)
