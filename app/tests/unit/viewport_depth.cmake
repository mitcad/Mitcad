# SPDX-License-Identifier: MIT
# How the 3D view puts its depth back within a frame (mitcad#8086): by the
# driver's version; plain Qt Core.
target_sources(test_app PRIVATE tests/viewport_depth.cpp view/ViewportDepth.hpp)
