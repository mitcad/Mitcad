# SPDX-License-Identifier: MIT
# Narrowing tapers whose walls meet only at a corner's mitre (mitcad#5144):
# two notches whose tips leave a neck 1 mm wide, and a notch whose tip lies
# 1 mm below the wall across, seen before the draft (which may not return
# there). 5, 10 and 20 degrees in over 5 mm give the volumes of the
# profile's offset integrated over the height, each within the normal time.
target_sources(test_geometry_booleans PRIVATE tests/test_taper_mitres_across.cpp)
add_test(NAME geometry.taper_mitres_across COMMAND test_geometry_booleans taper_mitres_across)
set_tests_properties(geometry.taper_mitres_across PROPERTIES TIMEOUT 300)
