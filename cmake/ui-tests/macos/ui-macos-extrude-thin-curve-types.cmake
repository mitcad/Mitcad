# SPDX-License-Identifier: MIT
# Each kind of sketch curve clicked in Extrude (mitcad#2594): the shared
# steps of tools/ui-extrude-thin-curve-types-test.sh in the Qt frontend,
# each curve taken with Type left as Extrude or Thin Extrude set first, and
# its wall previewed.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-extrude-thin-curve-types
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-extrude-thin-curve-types-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-extrude-thin-curve-types")
  set_tests_properties(app.ui-macos-extrude-thin-curve-types PROPERTIES
    TIMEOUT 960 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
