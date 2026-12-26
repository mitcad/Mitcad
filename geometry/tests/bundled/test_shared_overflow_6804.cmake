# SPDX-License-Identifier: MIT
# Work several threads ask for at once, done once (shared_work.hpp), and the
# search past the narrow faces taken from the same search of another dressup
# of the body (overflow_search.hpp, mitcad#6804).
target_sources(test_geometry_chamfer PRIVATE tests/test_shared_overflow_6804.cpp)
add_test(NAME geometry.shared_overflow COMMAND test_geometry_chamfer shared_overflow)
set_tests_properties(geometry.shared_overflow PROPERTIES TIMEOUT 120)
