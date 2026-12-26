# SPDX-License-Identifier: MIT
# The cones at a thread's ends and how far its grooves run into them
# (mitcad#6703): a countersunk bore plain and with a modelled thread, its
# ends run out and flat, and a shaft with a chamfer.
target_sources(test_geometry_base PRIVATE tests/test_thread_end_cones.cpp)
add_test(NAME geometry.thread_end_cones COMMAND test_geometry_base thread_end_cones)
