# SPDX-License-Identifier: MIT
# Closed flat loops of a 3D sketch out of its sketch plane as profiles of
# Extrude, Revolve, Sweep and Loft (mitcad#7383): the shared steps of
# tools/ui-spatial-loop-profiles-test.sh in the Qt frontend, Floating and
# Docked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-spatial-loop-profiles
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-spatial-loop-profiles-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-spatial-loop-profiles")
  set_tests_properties(app.ui-macos-spatial-loop-profiles PROPERTIES
    TIMEOUT 720 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
