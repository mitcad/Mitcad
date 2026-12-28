# SPDX-License-Identifier: MIT
# A reported design (GitHub #1886, mitcad#6249;
# f3d-reported-symmetric-extent-test.py): a symmetric Rectangular Pattern by
# extent places its holes and their mirror where the file does, and the
# roundings are parametric and the file's (mitcad#6518 the legs' ends) (skipped
# without the design). cli.f3d_reported_symmetric_extent imports it and opens
# it with the import's results; cli.f3d_reported_symmetric_extent_opened opens
# the design that one saved with every feature evaluated again (mitcad#6804:
# both in one test took 118 to 141 s). It runs after that one (DEPENDS), not
# with it as its fixture: a fixture's setup never runs on a cluster node, and
# on the busy check machine the import took two to three times as long. Where
# no finished import is there it makes its own.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_symmetric_extent
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-symmetric-extent-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --part import
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-symmetric-extent")
  add_test(NAME cli.f3d_reported_symmetric_extent_opened
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-symmetric-extent-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --part opened
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-symmetric-extent")
  set_tests_properties(cli.f3d_reported_symmetric_extent cli.f3d_reported_symmetric_extent_opened PROPERTIES
    TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported symmetric extent: skipped")
  set_tests_properties(cli.f3d_reported_symmetric_extent_opened PROPERTIES
    DEPENDS cli.f3d_reported_symmetric_extent)
endif()
