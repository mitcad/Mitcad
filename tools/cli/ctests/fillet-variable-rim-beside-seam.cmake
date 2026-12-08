# SPDX-License-Identifier: MIT
# A cylinder's top loop and a sphere cap's flat loop rounded with a variable
# radius, a round notch in the rim beside the side's seam (mitcad#3484, the
# stress corpus' variable items of mitcad#3304): each one closed body, the
# volumes of the run on dev with port patches 3304 and after.
add_test(NAME cli.fillet_variable_rim_beside_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_variable_rim_beside_seam.json")
set_tests_properties(cli.fillet_variable_rim_beside_seam PROPERTIES TIMEOUT 300)
