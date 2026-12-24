# SPDX-License-Identifier: MIT
# Bonded contacts in thermal, modal and buckling studies on the real kernel
# against hand calculations (mitcad#sim-mend-joints;
# tests/simulation_bonded.json): air on whole bodies leaves their joint
# alone, and bodies bonded together vibrate and buckle as one.
add_test(NAME cli.simulation_bonded
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_bonded.json")
