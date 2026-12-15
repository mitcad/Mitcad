# SPDX-License-Identifier: MIT
# A modelled thread's faces whole (mitcad#4833): an M10x1.5 bolt, an
# M10x1.5 thread through a plate and a rounded G 1 thread, each threaded a
# face a turn and whole: the whole body valid, fewer faces, the same volume
# and area, every piece's name still finding a face, nothing left to join,
# the grooves of the flat profile one face per flank and root.
target_sources(test_geometry_base PRIVATE tests/test_thread_whole_faces.cpp)
add_test(NAME geometry.thread_whole_faces COMMAND test_geometry_base thread_whole_faces)
set_tests_properties(geometry.thread_whole_faces PROPERTIES TIMEOUT 600)
