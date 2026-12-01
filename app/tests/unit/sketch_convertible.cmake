# SPDX-License-Identifier: MIT
# Which sketch curves and points Convert to Unlinked Sketch Geometry takes
# (mitcad#2840): the sketch model's data, plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_convertible.cpp sketch/SketchConvertible.cpp)
