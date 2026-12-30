# SPDX-License-Identifier: MIT
# A wing with all of its parts saved, opened again and edited (mitcad#7785;
# wing-production-reopened-test.py) with the real kernel: the same bodies,
# names, materials, marks and later features through a longer root chord, and
# each part as a component.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.wing_production_reopened
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-production-reopened-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/wing-production-reopened")
  set_tests_properties(cli.wing_production_reopened PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.wing_production_reopened APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
