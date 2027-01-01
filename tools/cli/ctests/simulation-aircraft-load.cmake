# SPDX-License-Identifier: MIT
# Aircraft Load (mitcad#8144; simulation-aircraft-load-test.py) with the real
# kernel, mesher and solver: a half wing held at its root holds the sums of its
# aircraft study's strips, out of date with the wing and solved after it, a
# structure's spar alone as the whole wing, and a range over the angle.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.simulation_aircraft_load
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/simulation-aircraft-load-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/simulation-aircraft-load")
  set_tests_properties(cli.simulation_aircraft_load PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.simulation_aircraft_load APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
