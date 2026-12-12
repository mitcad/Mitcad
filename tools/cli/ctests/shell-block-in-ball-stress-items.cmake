# SPDX-License-Identifier: MIT
# The five Shell stress items of blocks kept inside a ball and shelled with
# a closed void (mitcad#4468), built with the model's commands in the
# items' order: the shell before the turn and the move far, the notched and
# the bossed block shelled where they were modelled
# (tests/shell_block_in_ball_stress_items.json).
add_test(NAME cli.shell_block_in_ball_stress_items
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_block_in_ball_stress_items.json")
set_tests_properties(cli.shell_block_in_ball_stress_items PROPERTIES TIMEOUT 300)
