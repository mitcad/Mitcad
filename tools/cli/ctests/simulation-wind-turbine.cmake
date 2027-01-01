# SPDX-License-Identifier: MIT
# Wind turbine studies (mitcad#8139) on the real kernel: a turbine of Propeller
# read back off its bodies for both rotations, of airfoils and of curved plates
# (blade count, diameter, twist, camber, where the wind blows to), solved, its best rotation speed and its
# starting torque; the wind turned round; the propeller of the same chords,
# which gives less; and what is refused in words (propeller-test.py, case
# turbine).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.simulation_wind_turbine
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/propeller-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/propeller-turbine" --case turbine)
  set_tests_properties(cli.simulation_wind_turbine PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
