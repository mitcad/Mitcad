# SPDX-License-Identifier: MIT
# A sketch's origin chosen on its plane (mitcad#3204): the picks that can be
# an origin, the `origin` the model is sent, a definition's origin read back
# and Create Sketch's selection of a plane with a point. Plain Qt Core
# (framework/Selection.cpp is in test_app already).
target_sources(test_app PRIVATE tests/sketch_origin.cpp sketch/SketchOrigin.cpp sketch/SketchOrigin.hpp)
