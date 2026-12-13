# SPDX-License-Identifier: MIT
# A modelled thread's run-out past a relief groove (mitcad#4528, GitHub
# #1581): the reported M68x1.5 bore with reliefs of 0.1 to 1.1 pitches and
# the M10x1.5 shaft above a shoulder, ends run out and flat: no thread face
# past the floor or the shoulder, the material there whole, the profile's
# exact volume; a thin wall in the relief the run-out stops short of; a
# clear end still run out a whole pitch; a taper pipe thread into a relief;
# a shell following a thread that ends at a relief.
target_sources(test_geometry_base PRIVATE tests/test_thread_runout_relief.cpp)
add_test(NAME geometry.thread_runout_relief COMMAND test_geometry_base thread_runout_relief)
set_tests_properties(geometry.thread_runout_relief PROPERTIES TIMEOUT 600)
