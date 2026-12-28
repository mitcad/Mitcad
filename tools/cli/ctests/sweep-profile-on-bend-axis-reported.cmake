# SPDX-License-Identifier: MIT
# Sweep of a tube's end along an arc whose axis its straight edge lies on, on
# the design of MitCad Cloud report #2536 (mitcad#6957), in cloud-2536/ under
# MITCAD_MITCAD_REPORTED (sweep-profile-on-bend-axis-reported-test.py): with
# the picture's settings Sweep1 joins one valid solid, and alone it is the
# profile revolved about that edge by the arc's angle; as saved, growing five
# times, the design opens and Sweep1's warning names the bend and its radius
# (mitcad#7054; skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sweep_profile_on_bend_axis_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sweep-profile-on-bend-axis-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sweep-profile-on-bend-axis-reported")
  set_tests_properties(cli.sweep_profile_on_bend_axis_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sweep profile on bend axis reported: skipped")
endif()
