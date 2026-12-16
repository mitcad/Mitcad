# SPDX-License-Identifier: MIT
# The 3D mouse's Lock rotation in sketches (mitcad#4963): the setting, the
# lock in force in and out of a sketch, Lock Rotation's toggle from either
# start state, the 3D Mouse tab's check box and Preferences' search finding
# it. The controller's sources come with space_mouse.cmake, the search's
# with preferences_search.cmake.
target_sources(test_app PRIVATE tests/space_mouse_sketch_lock.cpp)
