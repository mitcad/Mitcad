# SPDX-License-Identifier: MIT
# Drawings: views with hidden lines removed and round holes (mitcad#471).
target_sources(test_geometry_surfaces PRIVATE tests/test_drawing.cpp)
add_test(NAME geometry.drawing COMMAND test_geometry_surfaces drawing)
# The test's own loops (every sample of every curve against every curve of
# the other view) are compiled optimised, as an attempt: how much of the test's
# time is theirs and how much OCCT's hidden-line removal's is not known. Take
# it out again if the next log shows little change.
set_source_files_properties(tests/test_drawing.cpp PROPERTIES
  COMPILE_OPTIONS "$<$<CXX_COMPILER_ID:GNU,Clang,AppleClang>:-O2>")
