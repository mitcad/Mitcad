# SPDX-License-Identifier: MIT
# What a sketch on a coordinate system lies on (mitcad#5469): sketchPlaneText
# (framework/Selection.cpp) names the frame's YZ and XZ planes Create Sketch
# stores as the sketch's own frame for its triad's X and Y lines.
target_sources(test_app PRIVATE tests/sketch_plane_text_5469.cpp)
