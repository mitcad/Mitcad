# SPDX-License-Identifier: MIT
# Propellers with the real kernel (mitcad#7254; propeller-test.py), through
# mitcad-cli mcp, held against tools/propeller-reference.py, a program that
# shares no code with MitCad's:
# - cli.propeller_generator: the reference's three blades cut and meshed:
#   sections, hub, 120 degree spacing, swept diameter;
# - geometry.propeller_blade: circle to airfoil without a step, generated and
#   file profiles, pitch and blade angles;
# - geometry.propeller_bodies: one blade, both hands, separate bodies, one
#   solid, a swelling root;
# - geometry.propeller_blend: the blend round the feet of one, two and three
#   blades, with a sharp trailing edge too; a failure prints the kernel's
#   contours;
# - geometry.propeller_tips: every tip within the diameter;
# - geometry.propeller_join: hub and blades as one solid of their volume, with
#   one blade and three, as laid out and turned, pointed and flat, with a
#   sharp trailing edge; a failure prints the kernel's trace;
# - cli.propeller_recompute: every size, profile, tip and station changed
#   under features that stand on it, undo, redo, reopened, STEP and 3MF;
# - cli.propeller_validation: refusals in words that leave nothing;
# - cli.propeller_study_geometry: the bodies read by a Propeller study;
# - mcp.propeller_generator: made and edited by an agent's commands, the
#   reference's own examples among them.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(entry IN ITEMS "cli.propeller_generator:generator" "geometry.propeller_blade:blade"
                         "geometry.propeller_bodies:bodies" "geometry.propeller_blend:blend"
                         "geometry.propeller_tips:tips" "geometry.propeller_join:join"
                         "cli.propeller_recompute:recompute" "cli.propeller_validation:validation"
                         "cli.propeller_study_geometry:study" "mcp.propeller_generator:mcp")
    string(REPLACE ":" ";" entry "${entry}")
    list(GET entry 0 name)
    list(GET entry 1 case)
    add_test(NAME ${name}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/propeller-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/propeller-${case}" --case ${case})
    set_tests_properties(${name} PROPERTIES TIMEOUT 100
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endforeach()
endif()
