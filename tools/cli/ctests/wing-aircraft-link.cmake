# SPDX-License-Identifier: MIT
# An aircraft study linked to a Wing Structure (mitcad#7785;
# wing-aircraft-link-test.py) with the real kernel: the stations and control
# surfaces against the design, one half against both, mass and balance under a
# material alone, results out of date and Test Flight with the changed wing, a
# wing's values in a later formula, and what may not use them.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.wing_aircraft_link
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-aircraft-link-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/wing-aircraft-link")
  set_tests_properties(cli.wing_aircraft_link PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.wing_aircraft_link APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
