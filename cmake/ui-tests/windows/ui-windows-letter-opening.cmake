# SPDX-License-Identifier: MIT
# The opening of a raised letter "o" imported from a STEP file shows what is
# behind it, shaded and with the letter selected, at three zoom levels,
# Floating and Docked (mitcad#7291). The Linux test's shared input script
# (tools/ui-letter-opening-test.sh).
if(TARGET test_exchange)
  add_test(NAME app.ui-windows-letter-opening
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-letter-opening-test.ps1"
            -App "$<TARGET_FILE:mitcad>"
            -TestExchange "$<TARGET_FILE:test_exchange>"
            -Out "${CMAKE_BINARY_DIR}/ui-windows-letter-opening"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties(app.ui-windows-letter-opening PROPERTIES TIMEOUT 600)
endif()
