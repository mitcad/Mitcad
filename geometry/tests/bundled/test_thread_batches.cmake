# SPDX-License-Identifier: MIT
# Modelled threads of many turns cut in batches of whole turns
# (mitcad#2973): small batches give the faces and names of the grooves in
# one piece and their volume within the sweeps' accuracy (right- and
# left-hand, two starts, planned and face by face); and the reported case's
# thread, M1x0.25 over the whole side of a 1 mm rod a metre long (4000
# turns in 32 batches), built within 4 GiB with as many faces a turn as a
# short rod and the exact profile's volume, every later batch cut locally
# and classified without a point in the whole body, also on a hollow rod
# whose cavity stays a shell of its own (mitcad#3081).
target_sources(test_geometry_booleans PRIVATE tests/test_thread_batches.cpp)
add_test(NAME geometry.thread_batches COMMAND test_geometry_booleans thread_batches)
set_tests_properties(geometry.thread_batches PROPERTIES TIMEOUT 600)
add_test(NAME geometry.thread_batches_long COMMAND test_geometry_booleans thread_batches long)
set_tests_properties(geometry.thread_batches_long PROPERTIES TIMEOUT 1200)
