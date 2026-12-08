# SPDX-License-Identifier: MIT
# Measure names two fixed points' distance Distance in the panel, the
# History and its copies, a point and an edge's Minimum distance
# (mitcad#3611).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli)
  add_test(NAME app.ui-macos-measure-points
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-measure-points-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-measure-points")
  set_tests_properties(app.ui-macos-measure-points PROPERTIES
    TIMEOUT 240 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
