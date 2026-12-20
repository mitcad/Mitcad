# SPDX-License-Identifier: MIT
# The join of faces on one surface joins two faces closed round one
# cylinder, stacked along the circle between them, on surfaces of their own
# whose parameters start half a turn apart (an extrusion's side above a face
# of a body imported as a whole), into one face closed round it
# (mitcad#5098).
target_sources(test_geometry_booleans PRIVATE tests/test_join_closed_bands.cpp)
add_test(NAME geometry.join_closed_bands COMMAND test_geometry_booleans join_closed_bands)
