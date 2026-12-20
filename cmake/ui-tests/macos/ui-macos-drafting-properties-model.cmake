# SPDX-License-Identifier: MIT
# The Properties of the Model tab's selection (mitcad#5217): the shared
# steps of tools/ui-drafting-properties-model-test.sh in the Qt frontend:
# a circle's Radius, a hatch's Scale and a block reference's attribute
# value typed, a mixed selection's Layer and a dynamic block reference's
# Visibility State chosen in the drawing panel.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-properties-model
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-properties-model-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-properties-model")
  set_tests_properties(app.ui-macos-drafting-properties-model PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
