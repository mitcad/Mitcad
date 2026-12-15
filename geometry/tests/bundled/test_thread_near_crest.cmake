# SPDX-License-Identifier: MIT
# A modelled straight thread on a face within micrometres of its crest
# (mitcad#4529): a blind bore a few micrometres inside an M68x1.5's minor
# diameter (as the fit to the thread rounds it) is the crest, not cut down
# to it, so that the body meshes closed for the STL export; M42x1.5 and
# M60x1.5, thread angles 0, 90 and 180 degrees (offsets). The exact crest,
# wider bores, one outside the tolerance, M20x2.5 and M30x1.5, a through
# and a relieved bore, an external thread at a shoulder and a fine pitch's
# limit (controls); the shell of a rod just over its thread's crest
# (shell).
target_sources(test_geometry_base PRIVATE tests/test_thread_near_crest.cpp)
target_link_libraries(test_geometry_base PRIVATE mitcad_geometry_io)
add_test(NAME geometry.thread_near_crest.offsets COMMAND test_geometry_base thread_near_crest offsets)
set_tests_properties(geometry.thread_near_crest.offsets PROPERTIES TIMEOUT 900)
add_test(NAME geometry.thread_near_crest.controls COMMAND test_geometry_base thread_near_crest controls)
set_tests_properties(geometry.thread_near_crest.controls PROPERTIES TIMEOUT 900)
add_test(NAME geometry.thread_near_crest.shell COMMAND test_geometry_base thread_near_crest shell)
set_tests_properties(geometry.thread_near_crest.shell PROPERTIES TIMEOUT 300)
# Faces 0.007 to 0.1 mm beyond the crest, outside the near-crest tolerance
# (mitcad#4599): cut to the crest, blind and through bores, a shaft at a
# shoulder and a free one, every mesh closed, the floor and the shoulder
# one face each (beyond).
add_test(NAME geometry.thread_near_crest.beyond COMMAND test_geometry_base thread_near_crest beyond)
set_tests_properties(geometry.thread_near_crest.beyond PROPERTIES TIMEOUT 1800)
