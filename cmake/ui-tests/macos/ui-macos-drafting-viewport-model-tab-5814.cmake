# SPDX-License-Identifier: MIT
# A model space view's drafting edited on the Model tab (mitcad#5814) and its panel's Display Locked note (mitcad#5826): the shared steps of tools/ui-drafting-viewport-model-tab-5814-test.sh in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-viewport-model-tab-5814
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-viewport-model-tab-5814-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-viewport-model-tab-5814")
  set_tests_properties(app.ui-macos-drafting-viewport-model-tab-5814 PROPERTIES
    TIMEOUT 480 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
