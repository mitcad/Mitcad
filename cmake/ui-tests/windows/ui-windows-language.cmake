# SPDX-License-Identifier: MIT
# The interface language: English by default and over a stored preference,
# Finnish and the pseudo-language (four starts) in app.ui-windows-language;
# each other registered language in a test of its own,
# app.ui-windows-language-<code>, as on Linux: its start checks
# (mitcad#2793) and its ribbon, command search and model message in one
# start, a second one where its script asks for both layouts. The commands
# are walked once, in English (ui-windows-command-walk.cmake).
add_test(NAME app.ui-windows-language
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-language-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-language"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-language PROPERTIES TIMEOUT 400)
get_property(mitcad_ui_test_languages GLOBAL PROPERTY MITCAD_TRANSLATED_LANGUAGES)
list(REMOVE_ITEM mitcad_ui_test_languages fi)
foreach(mitcad_ui_test_language IN LISTS mitcad_ui_test_languages)
  set(mitcad_language_test "app.ui-windows-language-${mitcad_ui_test_language}")
  add_test(NAME "${mitcad_language_test}"
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-language-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-language-${mitcad_ui_test_language}"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>" -Language "${mitcad_ui_test_language}")
  set_tests_properties("${mitcad_language_test}" PROPERTIES TIMEOUT 240)
endforeach()
