# SPDX-License-Identifier: MIT
# The Symbol Library in a sketch (mitcad#6225), Floating and Docked:
# Export as Symbol into My Library and This Design, Add
# Symbol's card, the quick search by its key, a library's symbol replaced and
# the placed ones updated from the right-click menu, and the Symbol Library
# window (rename, group, copy, delete, one file out and in).
# The Linux test is tools/ui-symbols-sketch-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-symbols-sketch
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-symbols-sketch-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-symbols-sketch")
  set_tests_properties(app.ui-macos-symbols-sketch PROPERTIES
    TIMEOUT 320 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
