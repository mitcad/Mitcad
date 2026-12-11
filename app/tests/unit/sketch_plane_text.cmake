# SPDX-License-Identifier: MIT
# What a sketch lies on, in words (mitcad#4296): sketchPlaneText
# (framework/Selection.cpp, which test_app builds) for each kind of plane,
# a body in another component, a body and a plane that are gone, the
# placement and a 3D sketch.
target_sources(test_app PRIVATE tests/sketch_plane_text.cpp)
