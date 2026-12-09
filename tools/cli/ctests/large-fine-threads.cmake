# SPDX-License-Identifier: MIT
# M36x1 in the ISO metric thread table and a large fine-pitch Custom thread
# (mitcad#3908), modeled with the real kernel: an M36x1 rod, an M36x1
# tapped hole and a custom 45 x 1 rod, their volumes those of the basic
# profile, saved; reopened they keep their sizes, edited to M36x1.5 and to a
# custom 36 x 0.75 hole they are cut at those pitches, and a cosmetic M36x1
# is listed for the views.
set(large_fine_threads "${CMAKE_CURRENT_BINARY_DIR}/large-fine-threads.mitcad")
add_test(NAME cli.large_fine_threads
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/large_fine_threads.json"
          --save "${large_fine_threads}")
set_tests_properties(cli.large_fine_threads PROPERTIES FIXTURES_SETUP cli_large_fine_threads)
add_test(NAME cli.large_fine_threads_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/large_fine_threads_reopened.json"
          --open "${large_fine_threads}")
set_tests_properties(cli.large_fine_threads_reopened PROPERTIES FIXTURES_REQUIRED cli_large_fine_threads)
