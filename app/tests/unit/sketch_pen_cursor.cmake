# SPDX-License-Identifier: MIT
# The sketch editor's idle pen (mitcad#3609): the 3D view's cursor choice
# in a sketch being edited and the tool's badges beside the arrow
# (framework/Cursors.cpp, Icons.cpp and Theme.cpp, already in test_app;
# Cursors.cpp reads the construction colour).
target_sources(test_app PRIVATE tests/sketch_pen_cursor.cpp view/PlaneAndConstructionColors.cpp
               view/PlaneAndConstructionColors.hpp)
