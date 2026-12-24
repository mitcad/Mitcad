# SPDX-License-Identifier: MIT
# The Symbol Library in a drawing (mitcad#6225), Floating and Docked:
# on the Model tab and on a sheet Export as Symbol with
# its base point clicked, Add Symbol's card, the command line's SY with the
# quick search and a tag asked, Update from Library in the right-click menu,
# and the Symbol Library window over the drawing.
# The Linux test is tools/ui-symbols-drawing-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-symbols-drawing
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-symbols-drawing-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-symbols-drawing")
  set_tests_properties(app.ui-macos-symbols-drawing PROPERTIES
    TIMEOUT 320 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
