# SPDX-License-Identifier: MIT
# An extrusion whose profile runs along one surface over curves lying on
# one another (a ring's hole along a circle and arcs on it, a plate's side
# with short lines over its ends): one face per surface, holding every
# piece's name, also when joined onto a body going on along it
# (mitcad#4984, the join of mitcad#1261).
target_sources(test_geometry_booleans PRIVATE tests/test_profile_curves_on_one_surface.cpp)
add_test(NAME geometry.profile_curves_on_one_surface COMMAND test_geometry_booleans profile_curves_on_one_surface)
