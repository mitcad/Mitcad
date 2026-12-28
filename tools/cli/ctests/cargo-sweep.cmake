# SPDX-License-Identifier: MIT
# The sweep of the crates' test build (mitcad#7417): a stale unit goes, a
# folder with nothing built since the last sweep is not read again
# (core/cargo-sweep-test.cmake; it runs no cargo).
add_test(NAME repo.cargo-sweep
  COMMAND "${CMAKE_COMMAND}" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/cargo-sweep"
          -P "${PROJECT_SOURCE_DIR}/core/cargo-sweep-test.cmake")
# (The command names the test's script alone: a check runs the test again
# when the script it tests changes too.)
set_tests_properties(repo.cargo-sweep PROPERTIES TIMEOUT 60
  REQUIRED_FILES "${PROJECT_SOURCE_DIR}/core/cargo-tests.cmake")
