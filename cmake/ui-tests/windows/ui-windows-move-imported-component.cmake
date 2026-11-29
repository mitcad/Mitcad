# SPDX-License-Identifier: MIT
# Move/Copy of an .f3d imported into an open design (mitcad#2724).
if(TARGET test_exchange)
  add_test(NAME app.ui-windows-move-imported-component
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-move-imported-component-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>" -TestExchange "$<TARGET_FILE:test_exchange>"
            -Out "${CMAKE_BINARY_DIR}/ui-windows-move-imported-component"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties(app.ui-windows-move-imported-component PROPERTIES TIMEOUT 420)
endif()
