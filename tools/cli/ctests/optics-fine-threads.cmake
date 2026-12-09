# SPDX-License-Identifier: MIT
# The fine pitches of optics in the ISO metric thread table (mitcad#3869),
# modelled with the real kernel: an M42x1 rod and an M50x0.75 tapped hole,
# their volumes those of the basic profile, saved; reopened they keep their
# sizes, edited to M42x0.75 and M42x1 they are cut at those pitches, and a
# cosmetic M42x1 is listed for the views.
set(optics_fine_threads "${CMAKE_CURRENT_BINARY_DIR}/optics-fine-threads.mitcad")
add_test(NAME cli.optics_fine_threads
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/optics_fine_threads.json"
          --save "${optics_fine_threads}")
set_tests_properties(cli.optics_fine_threads PROPERTIES FIXTURES_SETUP cli_optics_fine_threads)
add_test(NAME cli.optics_fine_threads_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/optics_fine_threads_reopened.json"
          --open "${optics_fine_threads}")
set_tests_properties(cli.optics_fine_threads_reopened PROPERTIES FIXTURES_REQUIRED cli_optics_fine_threads)
