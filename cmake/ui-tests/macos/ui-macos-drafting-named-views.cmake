# SPDX-License-Identifier: MIT
# Named views of 2D drafting (mitcad#5226): the shared steps of
# tools/ui-drafting-named-views-test.sh in the Qt frontend: a window saved
# by View, zoomed away and restored by View and from the Named views list, a
# sheet's view restored from the Model tab, View's Save of the window shown.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-named-views
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-named-views-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-named-views")
  set_tests_properties(app.ui-macos-drafting-named-views PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
