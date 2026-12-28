# SPDX-License-Identifier: MIT
# The ends no handler of MitCad's is called for (mitcad#7060): MitCad ends
# by a fail-fast exit, a corrupt heap, an invalid parameter and a stack
# overflow, each start offering the end before it, then is killed; the
# import worker and the render worker by their own. Six starts of MitCad: the
# start after an end is what is tested.
add_test(NAME app.ui-windows-process-ends
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-process-ends-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-process-ends"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-process-ends PROPERTIES TIMEOUT 300)
