# SPDX-License-Identifier: MIT
# Extrusions of detailed profiles (mitcad#2719): a profile's face holds its
# edges' curves on its plane before it is checked; profiles apart from each
# other make separate bodies without the fuse, with the names each profile
# alone gives, while touching and overlapping ones are still joined; a
# body's copy and a finished body keep the edge and vertex names worked out
# before, the same as worked out anew.
target_sources(test_geometry_booleans PRIVATE tests/test_extrude_profiles_apart.cpp)
add_test(NAME geometry.extrude_profiles_apart COMMAND test_geometry_booleans extrude_profiles_apart)
set_tests_properties(geometry.extrude_profiles_apart PROPERTIES TIMEOUT 300)
