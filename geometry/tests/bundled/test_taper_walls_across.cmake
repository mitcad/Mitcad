# SPDX-License-Identifier: MIT
# Narrowing tapers whose walls meet across the profile, not next to each
# other (mitcad#4825): a ring whose thin side's walls meet and a neck
# between two arcs that closes, seen before the draft (which may not return
# there). 5, 10 and 20 degrees in over 5 mm give the volumes of the
# profile's offset integrated over the height, each within the normal time.
target_sources(test_geometry_booleans PRIVATE tests/test_taper_walls_across.cpp)
add_test(NAME geometry.taper_walls_across COMMAND test_geometry_booleans taper_walls_across)
set_tests_properties(geometry.taper_walls_across PROPERTIES TIMEOUT 300)
