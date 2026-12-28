# SPDX-License-Identifier: MIT
# A 2 mm rounding of a boss's foot across the ridge of a symmetric draft, on
# the reporter's design of MitCad Cloud report #2525 (mitcad#6953), found by
# its content id in cloud-2525/ under MITCAD_MITCAD_REPORTED, with the real
# kernel (fillet-boss-foot-ridge-reported-test.py): the foot's two arcs
# rounded in one Fillet, one valid solid holding the volume the rolling ball
# leaves, Fillet1 as before (skipped without the design; the rebuilt case is
# geometry.fillet_boss_foot_ridge).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_boss_foot_ridge_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-boss-foot-ridge-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-boss-foot-ridge-reported")
  set_tests_properties(cli.fillet_boss_foot_ridge_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet boss foot ridge reported: skipped")
  if(WIN32)
    set_property(TEST cli.fillet_boss_foot_ridge_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
