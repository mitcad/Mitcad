# SPDX-License-Identifier: MIT
# The display priority of what is drawn shaded (W-266), in OCCT's interactive
# context, with no window, view or OpenGL context.
target_sources(test_app PRIVATE tests/priority_in_mode.cpp view/PriorityInMode.hpp)
target_link_libraries(test_app PRIVATE TKG3d TKService TKV3d TKOpenGl TKMesh TKPrim TKTopAlgo)
