# SPDX-License-Identifier: MIT
# Delete Face of a combined body's narrow slivers, a strip and its plate's
# sides, all beside one spline side, in four orders: one valid body
# (mitcad#6436, port patch 6436). The design of
# shell-combined-joint-reported.cmake, found by its content id in cloud-2038/
# under MITCAD_MITCAD_REPORTED (skipped without it), with the real kernel.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.delete_faces_any_order_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/delete-faces-any-order-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/delete-faces-any-order-reported")
  set_tests_properties(cli.delete_faces_any_order_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "delete faces any order reported: skipped")
  if(WIN32)
    set_property(TEST cli.delete_faces_any_order_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
