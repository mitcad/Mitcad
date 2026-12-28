# SPDX-License-Identifier: MIT
# The command walk (mitcad#2793): every command opened and closed again, in
# English, as a command smoke test, in four tests that share the walk's
# script between them; "other" walks every command the rest do not. The
# script fails when this list is not its own. The languages have their
# start checks (ui-windows-language.cmake).
foreach(mitcad_walk_part IN ITEMS model view sketch other)
  add_test(NAME "app.ui-windows-command-walk-${mitcad_walk_part}"
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-command-walk-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-command-walk-${mitcad_walk_part}"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>" -Part "${mitcad_walk_part}")
  set_tests_properties("app.ui-windows-command-walk-${mitcad_walk_part}" PROPERTIES TIMEOUT 600)
endforeach()
