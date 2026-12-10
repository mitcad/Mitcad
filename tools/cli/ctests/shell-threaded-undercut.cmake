# SPDX-License-Identifier: MIT
# Shell of a rod whose modelled thread has an undercut (mitcad#3787): the
# rod before the thread hollowed and the thread with its undercut cut again
# where the wall is thicker than the undercut is deep, refused in words
# where it is not (tests/shell_threaded_undercut.json).
add_test(NAME cli.shell_threaded_undercut
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_threaded_undercut.json")
set_tests_properties(cli.shell_threaded_undercut PROPERTIES TIMEOUT 120)
