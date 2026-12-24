# SPDX-License-Identifier: MIT
# Loft matching points, tangent sections, connection lines, section
# sketches and Surface Loft's Guide Type (mitcad#4669): the shared steps of
# tools/ui-loft-matching-test.sh in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-loft-matching
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-loft-matching-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-loft-matching")
  set_tests_properties(app.ui-macos-loft-matching PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
