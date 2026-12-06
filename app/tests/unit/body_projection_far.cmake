# SPDX-License-Identifier: MIT
# The projection a body item already has in the sketch, found far from the
# sketch's origin (mitcad#3555): by the item's size, not a share of its
# distance from the origin.
target_sources(test_app PRIVATE tests/body_projection_far.cpp sketch/BodyGeometry.cpp)
