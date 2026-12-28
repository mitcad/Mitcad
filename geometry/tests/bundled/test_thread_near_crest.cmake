# SPDX-License-Identifier: MIT
# A modelled straight thread on a face within micrometres of its crest
# (mitcad#4529): a blind bore a few micrometres inside an M68x1.5's minor
# diameter (as the fit to the thread rounds it) is the crest, not cut down
# to it, so that the body meshes closed for the STL export (offsets).
# Wider bores, M20x2.5 and M30x1.5, a through and a relieved bore, an
# external thread at a shoulder, and faces 0.01 mm beyond the crest, cut to
# it (mitcad#4599; controls); the shell of a rod just over its thread's
# crest (shell).
target_sources(test_geometry_base PRIVATE tests/test_thread_near_crest.cpp)
target_link_libraries(test_geometry_base PRIVATE mitcad_geometry_io)
add_test(NAME geometry.thread_near_crest.offsets COMMAND test_geometry_base thread_near_crest offsets)
set_tests_properties(geometry.thread_near_crest.offsets PROPERTIES TIMEOUT 900)
add_test(NAME geometry.thread_near_crest.controls COMMAND test_geometry_base thread_near_crest controls)
set_tests_properties(geometry.thread_near_crest.controls PROPERTIES TIMEOUT 900)
add_test(NAME geometry.thread_near_crest.shell COMMAND test_geometry_base thread_near_crest shell)
set_tests_properties(geometry.thread_near_crest.shell PROPERTIES TIMEOUT 300)
