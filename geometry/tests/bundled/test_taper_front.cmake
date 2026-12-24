# SPDX-License-Identifier: MIT
# Tapers of profiles of lines whose walls meet on the way up, built from the
# profile's moving front (mitcad#5995): a plate whose notch has corner
# reliefs drawn as short segments, closing over the last millimetre before
# the far end, and a slotted block turned in its plane.
target_sources(test_geometry_booleans PRIVATE tests/test_taper_front.cpp)
add_test(NAME geometry.taper_front COMMAND test_geometry_booleans taper_front)
set_tests_properties(geometry.taper_front PROPERTIES TIMEOUT 300)
