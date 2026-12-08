# SPDX-License-Identifier: MIT
# Steps after a modelled thread on the threaded body (mitcad#3167): a hole
# cut into a threaded rod, and three at once as a pattern of it, split only
# the body's faces near the holes and remove what the cut on the whole body
# removes, the tool's names on its faces; a cross hole into a hollow
# threaded rod's cavity joins its two shells locally; the face merge after
# a local cut leaves faces on one surface far from the hole apart, as the
# body had them (mitcad#3628); a translation of the
# threaded body keeps its edges' and vertices' names; the thread in four
# batches, planned and face by face, works its edges' and vertices' names
# out once at its end, the names a shape worked out anew gives.
target_sources(test_geometry_booleans PRIVATE tests/test_thread_rod_steps.cpp)
add_test(NAME geometry.thread_rod_steps COMMAND test_geometry_booleans thread_rod_steps)
set_tests_properties(geometry.thread_rod_steps PROPERTIES TIMEOUT 600)
