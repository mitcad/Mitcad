# SPDX-License-Identifier: MIT
# The 3D view's OpenGL state after another view let go of its context
# (mitcad#5171): what is broken and the log line (view/ViewGlState.hpp).
target_sources(test_app PRIVATE tests/view_gl_state.cpp view/ViewGlState.hpp)
