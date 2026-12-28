# SPDX-License-Identifier: MIT
# Steps after a modelled thread on the threaded body (mitcad#3167): a hole
# cut into a threaded rod, and three at once as a pattern of it, split only
# the body's faces near the holes and remove what the cut on the whole body
# removes, the tool's names on its faces; the thread in four batches,
# planned and face by face, has the edges' and vertices' names a shape
# worked out anew gives.
target_sources(test_geometry_booleans PRIVATE tests/test_thread_rod_steps.cpp)
add_test(NAME geometry.thread_rod_steps COMMAND test_geometry_booleans thread_rod_steps)
set_tests_properties(geometry.thread_rod_steps PROPERTIES TIMEOUT 600)
