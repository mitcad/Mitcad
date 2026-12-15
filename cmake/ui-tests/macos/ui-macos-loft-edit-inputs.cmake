# SPDX-License-Identifier: MIT
# Saved lofts edited in their panels (mitcad#4625, mitcad#4669, GitHub
# mitcad/Mitcad#1608) from the timeline's strip and its History list: the
# shared steps of tools/ui-loft-edit-inputs-test.sh in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-loft-edit-inputs
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-loft-edit-inputs-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-loft-edit-inputs")
  set_tests_properties(app.ui-macos-loft-edit-inputs PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
