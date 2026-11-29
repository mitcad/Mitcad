# SPDX-License-Identifier: MIT
# Rendered restarts on CPU after the Automatic worker exits (mitcad#2686).
if(TARGET mitcad-render)
  add_test(NAME app.ui-windows-render-cpu-restart
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-render-cpu-restart-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Worker "$<TARGET_FILE:mitcad-render>"
            -Out "${CMAKE_BINARY_DIR}/ui-windows-render-cpu-restart"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties(app.ui-windows-render-cpu-restart PROPERTIES TIMEOUT 240)
endif()
