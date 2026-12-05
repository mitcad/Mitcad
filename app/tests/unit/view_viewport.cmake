# SPDX-License-Identifier: MIT
# The 3D view's viewport at a fractional display scale (mitcad#2975): Qt's
# viewport cut to whole pixels set to its framebuffer's rounded size
# (view/ViewViewport.hpp).
target_sources(test_app PRIVATE tests/view_viewport.cpp view/ViewViewport.hpp)
