# SPDX-License-Identifier: MIT
# 2D drafting snaps on a drawing's sheet (mitcad#4738): the shared steps of
# tools/ui-drafting-snaps-test.sh in the Qt frontend: Line's end snapped to
# an intersection, a point tracked from two acquired ends, END for the next
# click only.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-snaps
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-snaps-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-snaps")
  set_tests_properties(app.ui-macos-drafting-snaps PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
