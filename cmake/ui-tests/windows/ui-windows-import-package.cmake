# SPDX-License-Identifier: MIT
# An .f3z package whose design places components of the other documents
# in it (mitcad#2703): imported in the app with the import's question
# answered Keep, the design opens with the linked documents' bodies.
if(TARGET test_exchange AND TARGET mitcad-cli)
  add_test(NAME app.ui-windows-import-package
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-import-package-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
            -TestExchange "$<TARGET_FILE:test_exchange>"
            -Out "${CMAKE_BINARY_DIR}/ui-windows-import-package"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties(app.ui-windows-import-package PROPERTIES TIMEOUT 300)
endif()
