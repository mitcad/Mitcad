# SPDX-License-Identifier: MIT
# Control polygon segments in a 3D sketch (mitcad#4706): the segments a
# control-point spline has and the commands the palette sends for picked
# ones: plain Qt Core.
target_sources(test_app PRIVATE tests/sketch3d_segments.cpp sketch/Sketch3dEdit.cpp sketch/Sketch3dEdit.hpp
                                sketch/Sketch3dModel.cpp sketch/Sketch3dModel.hpp)
