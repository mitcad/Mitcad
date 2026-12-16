# SPDX-License-Identifier: MIT
# Body edges as the profile of Extrude and Revolve (mitcad#5020): the
# shared steps of tools/ui-profile-edges-test.sh in the Qt frontend, a
# countersink's top circle extruded and revolved, two open top edges a
# surface only.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-profile-edges
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-profile-edges-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-profile-edges")
  set_tests_properties(app.ui-macos-profile-edges PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
