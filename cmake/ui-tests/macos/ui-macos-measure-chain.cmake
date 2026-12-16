# SPDX-License-Identifier: MIT
# Measure's reset by a click on empty space and its chain by Cmd + click
# (mitcad#5069): with two picks, Cmd + click makes Selection 2 the new
# Selection 1 and the clicked item the new Selection 2, a click on empty
# space clears the picks and the History keeps its rows.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli)
  add_test(NAME app.ui-macos-measure-chain
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-measure-chain-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-measure-chain")
  set_tests_properties(app.ui-macos-measure-chain PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
