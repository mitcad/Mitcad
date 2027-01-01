# SPDX-License-Identifier: MIT
# A Wing Structure's ailerons and flaps (mitcad#7785;
# wing-control-surfaces-test.py) with the real kernel: the surfaces, their
# hinges, what is cut in front of them, both sides turned over the whole
# travel, and a collision on the way.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.wing_control_surfaces
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-control-surfaces-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/wing-control-surfaces")
  set_tests_properties(cli.wing_control_surfaces PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;PYTHONUNBUFFERED=1")
  if(WIN32)
    set_property(TEST cli.wing_control_surfaces APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
