# SPDX-License-Identifier: MIT
# Shell of a rod 5 mm long whose modelled thread covers only the boss's
# straight part at the top of one long face, with a wall thinner than the
# thread is deep: the void follows the thread there and runs down the whole
# rod below it (mitcad#4034, tests/shell_threaded_part_of_face.json).
add_test(NAME cli.shell_threaded_part_of_face
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_threaded_part_of_face.json")
set_tests_properties(cli.shell_threaded_part_of_face PROPERTIES TIMEOUT 120)
