# SPDX-License-Identifier: MIT
# What Sketch Dimension makes of one circle or arc picked by itself under
# Preferences › Sketch › Circle and arc dimensions (mitcad#3213,
# mitcad#5479): Auto gives a slot's end arc a diameter; the sketch model's
# data and plane geometry.
target_sources(test_app PRIVATE tests/circle_dimension_choice.cpp sketch/CircleDimensionChoice.cpp
                                sketch/CircleDimensionChoice.hpp sketch/SketchGeometry.cpp)
