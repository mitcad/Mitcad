# SPDX-License-Identifier: MIT
# The Rendered view on the reported scene (mitcad#2686): a rectangle
# extruded and filleted renders all its samples with Automatic, without a
# worker stop or a CPU fallback, then with the CPU chosen explicitly; the
# design stays pickable. The Linux test's shared input script
# (tools/ui-render-automatic-fillet-test.sh).
if(TARGET mitcad-render)
  add_test(NAME app.ui-windows-render-automatic-fillet
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-render-automatic-fillet-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
            -Worker "$<TARGET_FILE:mitcad-render>"
            -Out "${CMAKE_BINARY_DIR}/ui-windows-render-automatic-fillet"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties(app.ui-windows-render-automatic-fillet PROPERTIES TIMEOUT 960)
endif()
