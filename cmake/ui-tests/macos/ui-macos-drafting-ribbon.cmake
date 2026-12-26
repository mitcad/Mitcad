# SPDX-License-Identifier: MIT
# The Model tab's ribbon of 2D drafting (mitcad#5348): the shared steps of
# tools/ui-drafting-ribbon-test.sh in the Qt frontend: the Model tab shows
# the Drafting tab with its groups, Line and Rectangle draw from their
# buttons by picks, and a sheet's tab brings the sheet's two tabs back.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-ribbon
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-ribbon-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-ribbon")
  set_tests_properties(app.ui-macos-drafting-ribbon PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
