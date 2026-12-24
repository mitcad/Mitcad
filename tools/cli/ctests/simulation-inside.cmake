# SPDX-License-Identifier: MIT
# Values inside a study's bodies that the colors of their surface do not
# reach, on the real kernel (tests/simulation_inside.json): a cube heated
# from within and a small loaded spot, checked by their closed forms.
add_test(NAME cli.simulation_inside
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_inside.json")
