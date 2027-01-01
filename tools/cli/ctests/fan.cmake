# SPDX-License-Identifier: MIT
# Fans with the real kernel (mitcad#8138; fan-test.py), through mitcad-cli mcp:
# - geometry.fan_rotor: the tips along the duct, swept and leaning blades,
#   curved plates, cup, bore, screw holes, ring, spinners and uneven spacing as
#   solids of their volume; a propeller as 0.99.0 wrote it;
# - geometry.fan_housing: a 120 mm axial fan with its frame and a 70 mm ducted
#   fan with stator, spinner and nozzle, apart from their rotors by the gap;
# - geometry.fan_blower: a wheel of each curvature, with and without a shroud,
#   in a spiral housing with its lid;
# - cli.fan_recompute: sizes and parts changed under features that stand on
#   the rotor and on the housing, undo, redo, reopened, STEP and 3MF;
# - cli.fan_validation: refusals in words that leave nothing;
# - cli.fan_study_geometry: a Fan study reads a fan of each type back as it was
#   defined (blades, diameters, gap, angles, vanes, spiral) and solves it; its
#   curve drives a fan of a cooling study;
# - mcp.fan_generator: made and edited by an agent's commands, the reference's
#   own examples among them.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(entry IN ITEMS "geometry.fan_rotor:rotor" "geometry.fan_housing:housing"
                         "geometry.fan_blower:blower" "cli.fan_recompute:recompute"
                         "cli.fan_validation:validation" "cli.fan_study_geometry:study"
                         "mcp.fan_generator:mcp")
    string(REPLACE ":" ";" entry "${entry}")
    list(GET entry 0 name)
    list(GET entry 1 case)
    add_test(NAME ${name}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fan-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/fan-${case}" --case ${case})
    set_tests_properties(${name} PROPERTIES TIMEOUT 100
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endforeach()
endif()
