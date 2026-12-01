# SPDX-License-Identifier: MIT
# The Make card's Lay Flat (mitcad#2910), the Linux test's shared input
# script in Qt: with a face of a box selected, the card's Lay Flat sets it
# as the body's print orientation, which the design saved keeps.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-make-card-lay-flat
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-make-card-lay-flat-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-make-card-lay-flat")
  set_tests_properties(app.ui-macos-make-card-lay-flat PROPERTIES TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
