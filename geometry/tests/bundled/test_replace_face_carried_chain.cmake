# SPDX-License-Identifier: MIT
# Replace face carrying its tangent chain (mitcad#4429): a block's top with
# its long edges rounded replaced by a plane above it, below it and by a
# face of another body; the rounds move with the top, the sides tangent to
# them extend or shorten, the volume changes by the block's section times
# the distance. A block without rounds as without the chain; a tilted
# target refused.
target_sources(test_geometry_booleans PRIVATE tests/test_replace_face_carried_chain.cpp)
add_test(NAME geometry.replace_face_carried_chain COMMAND test_geometry_booleans replace_face_carried_chain)
set_tests_properties(geometry.replace_face_carried_chain PROPERTIES TIMEOUT 300)
