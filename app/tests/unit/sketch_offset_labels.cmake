# SPDX-License-Identifier: MIT
# One sketch dimension label per offset distance (mitcad#3468): which
# dimensions the sketch views draw, the sketch model's data, plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_offset_labels.cpp sketch/SketchOffsetLabels.cpp)
