# SPDX-License-Identifier: MIT
# A dimension style's own variables in 2D drafting (mitcad#5031): the
# shared steps of
# tools/ui-drafting-dim-style-test.sh in the Qt frontend: Linear on a
# line's ends making a dimension of 100, Dimension Style setting the
# current style's DIMTXT to 5.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-dim-style
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-dim-style-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-dim-style")
  set_tests_properties(app.ui-macos-drafting-dim-style PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
