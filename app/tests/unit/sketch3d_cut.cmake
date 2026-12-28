# SPDX-License-Identifier: MIT
# Trim, Extend, Break, Split at Point and Offset of a 3D sketch
# (mitcad#6979): the commands and Trim's drag: plain Qt Core.
target_sources(test_app PRIVATE tests/sketch3d_cut.cpp sketch/Sketch3dCut.cpp sketch/Sketch3dCut.hpp)
