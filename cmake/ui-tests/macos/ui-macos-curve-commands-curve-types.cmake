# SPDX-License-Identifier: MIT
# Each kind of open sketch curve in Rib, Web, Sweep, Pipe, Surface Extrude,
# Surface Revolve, Surface Sweep and Emboss (mitcad#2730): the shared steps
# of tools/ui-curve-commands-curve-types-test.sh in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-curve-commands-curve-types
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-curve-commands-curve-types-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-curve-commands-curve-types")
  set_tests_properties(app.ui-macos-curve-commands-curve-types PROPERTIES
    TIMEOUT 1560 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
