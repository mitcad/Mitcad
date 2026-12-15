# SPDX-License-Identifier: MIT
# A closed Shell of a half torus whose notch on the flat face's rim crosses
# the torus's seam by a fraction of a micrometre, after Offset Face moved
# the flat face out (mitcad#4921, a Shell stress item; the shell's seam move
# of mitcad#4662): the item's own script through the model, its wall that
# of the same body with the seam a quarter turn away
# (tests/shell_closed_half_torus_notch_at_seam.json).
add_test(NAME cli.shell_closed_half_torus_notch_at_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_closed_half_torus_notch_at_seam.json")
set_tests_properties(cli.shell_closed_half_torus_notch_at_seam PROPERTIES TIMEOUT 300)
