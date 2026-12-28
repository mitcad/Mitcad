# SPDX-License-Identifier: MIT
# Modelled threads of many alike faces (mitcad#3682): countersunk blind
# holes of one depth with one of another, threaded with the alike faces'
# tools shared (moved copies of the first one's), each face building its
# own, and face by face: the same faces, names and volume, and only the
# alike faces' tools copied; holes bored to the crest take the faces the
# first one's cut made, moved (mitcad#6079); chamfered bosses on the top and
# the side of a block share them too.
target_sources(test_geometry_booleans PRIVATE tests/test_thread_alike.cpp)
add_test(NAME geometry.thread_alike COMMAND test_geometry_booleans thread_alike)
set_tests_properties(geometry.thread_alike PROPERTIES TIMEOUT 600)
