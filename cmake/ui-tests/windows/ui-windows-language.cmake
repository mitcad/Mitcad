# SPDX-License-Identifier: MIT
# The interface language: English by default and over a stored preference,
# Finnish and the pseudo-language (four starts) in app.ui-windows-language;
# German, with the longest captions, in both layouts and Japanese, with
# Windows' own glyphs, in a test of their own each,
# app.ui-windows-language-<code>: the start checks (mitcad#2793) and the
# ribbon, command search and model message. The other languages run on
# Linux and macOS alone: their texts are the same here. The commands are
# walked once, in English (ui-windows-command-walk.cmake).
add_test(NAME app.ui-windows-language
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-language-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-language"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-language PROPERTIES TIMEOUT 400)
foreach(mitcad_ui_test_language IN ITEMS de ja)
  set(mitcad_language_test "app.ui-windows-language-${mitcad_ui_test_language}")
  add_test(NAME "${mitcad_language_test}"
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-language-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-language-${mitcad_ui_test_language}"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>" -Language "${mitcad_ui_test_language}")
  set_tests_properties("${mitcad_language_test}" PROPERTIES TIMEOUT 240)
endforeach()
