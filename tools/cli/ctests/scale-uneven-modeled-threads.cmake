# SPDX-License-Identifier: MIT
# Non-uniform Scale of a plate with modelled threads, drill points and a
# cosmetic tapering thread, more along the holes than across them
# (mitcad#7355; tests/scale_uneven_modeled_threads.json): valid, its volume
# and box scaled.
add_test(NAME cli.scale_uneven_modeled_threads
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/scale_uneven_modeled_threads.json")
set_tests_properties(cli.scale_uneven_modeled_threads PROPERTIES TIMEOUT 100)
