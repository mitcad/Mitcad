# SPDX-License-Identifier: MIT
# Modelled threads of many turns cut in batches of whole turns
# (mitcad#2973): small batches give the faces and names of the grooves in
# one piece and their volume within the sweeps' accuracy, with one start
# and with two, and the later batches of a hollow rod are cut locally.
target_sources(test_geometry_booleans PRIVATE tests/test_thread_batches.cpp)
add_test(NAME geometry.thread_batches COMMAND test_geometry_booleans thread_batches)
set_tests_properties(geometry.thread_batches PROPERTIES TIMEOUT 600)
