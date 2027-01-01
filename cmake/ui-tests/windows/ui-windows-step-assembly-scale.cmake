# SPDX-License-Identifier: MIT
# Import... from the Start page of a STEP assembly of thousands of products
# (mitcad#8130), a generated file: as components, which ended MitCad for lack
# of memory, undone, and then a smaller one as one base feature, by Import...
# and by Open... into a new design.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME app.ui-windows-step-assembly-scale
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-step-assembly-scale-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Python "${Python3_EXECUTABLE}"
            -Out "${CMAKE_BINARY_DIR}/ui-windows-step-assembly-scale"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties(app.ui-windows-step-assembly-scale PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
