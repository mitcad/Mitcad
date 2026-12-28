# SPDX-License-Identifier: MIT
# A CAM setup takes its body's material (mitcad#7215) with the real kernel
# (cam-stock-material-test.py): an aluminum block generated and posted at the
# aluminum's speeds, made of titanium only the operation with cutting data
# for it is out of date, and generated again it runs at the titanium's
# speeds on the same path; undone, the first program again.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.cam_stock_material
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/cam-stock-material-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --script "${CMAKE_CURRENT_SOURCE_DIR}/tests/cam_stock_material.json"
            --work "${CMAKE_CURRENT_BINARY_DIR}/cam-stock-material")
  set_tests_properties(cli.cam_stock_material PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.cam_stock_material APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
