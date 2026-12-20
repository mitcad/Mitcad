# SPDX-License-Identifier: MIT
# The 2D drafting Model tab and drafting view (mitcad#4737): the shared
# steps of tools/ui-drafting-model-tab-test.sh in the Qt frontend: a model
# space of 100 000 lines shown whole, zoomed and panned with each frame
# under the test's limit, Zoom and Line typed in the model space, an edit
# asking for one tile.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-model-tab
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-model-tab-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-model-tab")
  set_tests_properties(app.ui-macos-drafting-model-tab PROPERTIES
    TIMEOUT 400 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
