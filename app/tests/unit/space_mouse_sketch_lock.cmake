# SPDX-License-Identifier: MIT
# The 3D mouse's Lock rotation in sketches (mitcad#4963): the lock in force in
# and out of a sketch and Lock Rotation's toggle from either start state. The
# controller's sources come with space_mouse.cmake.
target_sources(test_app PRIVATE tests/space_mouse_sketch_lock.cpp)
