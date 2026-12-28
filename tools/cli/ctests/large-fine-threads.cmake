# SPDX-License-Identifier: MIT
# A large fine-pitch Custom thread (mitcad#3908), modeled with the real
# kernel: a custom 45 x 1 rod, its volume that of the basic profile. M36x1 in
# the table and other pitches are the model's own tests
# (core/model-tests/features-holes/src/large_fine_thread_tests.rs).
add_test(NAME cli.large_fine_threads
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/large_fine_threads.json")
