# SPDX-License-Identifier: MIT
# Edit Polyline and the polyline grips of 2D drafting (mitcad#5221): the
# shared steps of tools/ui-drafting-pedit-test.sh in the Qt frontend: a
# polyline closed, a vertex inserted and widened, a vertex added by its
# grip, spline-fit and decurved.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-pedit
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-pedit-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-pedit")
  set_tests_properties(app.ui-macos-drafting-pedit PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
