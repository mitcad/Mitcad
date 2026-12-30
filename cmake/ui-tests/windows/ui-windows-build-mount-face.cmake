# SPDX-License-Identifier: MIT
# Mount Component on a flat face of any body (mitcad#6892): the edges, the
# middle and the holes that are there, a hole past the edge refused, Holes
# In and a linked plate machined in the assembly. The Linux test's shared
# input script (tools/ui-build-mount-face-test.sh).
add_test(NAME app.ui-windows-build-mount-face
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-mount-face-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-mount-face"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-mount-face PROPERTIES TIMEOUT 300)
