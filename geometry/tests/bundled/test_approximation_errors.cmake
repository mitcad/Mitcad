# SPDX-License-Identifier: MIT
# Every approximation of the kernel's whose result the geometry takes is
# asked how far it lies off (mitcad#7052); the scan of the sources and its
# own check on planted ones.
target_sources(test_geometry_base PRIVATE tests/test_approximation_errors.cpp)
add_test(NAME geometry.approximation-errors
  COMMAND test_geometry_base approximation_errors "${CMAKE_CURRENT_SOURCE_DIR}/src")
add_test(NAME geometry.approximation-errors-self-test COMMAND test_geometry_base approximation_errors --self-test)
