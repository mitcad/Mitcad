# SPDX-License-Identifier: MIT
# A large Wing Structure's times (mitcad#7196,
# wing-structure-performance-test.py): 113 ribs and four spars in a wing of
# both halves with four panels in each, generated and changed, the wing
# itself from the cache; generous limits that a quadratic blow-up goes over.
# The times are in the output. The cancel is core.wing_structure_cancel.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.wing_structure_performance
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-structure-performance-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/wing-structure-performance")
  set_tests_properties(cli.wing_structure_performance PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.wing_structure_performance APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
