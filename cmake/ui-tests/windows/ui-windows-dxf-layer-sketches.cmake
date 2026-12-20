# SPDX-License-Identifier: MIT
# Insert DXF's One sketch per layer (mitcad#5748): File > Import of a
# layered DXF drawing with One sketch per layer checked makes a sketch named
# as each checked layer, one undo step for them. The Linux test's shared
# input script (tools/ui-dxf-layer-sketches-test.sh).
add_test(NAME app.ui-windows-dxf-layer-sketches
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-dxf-layer-sketches-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-dxf-layer-sketches"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-dxf-layer-sketches PROPERTIES TIMEOUT 300)
