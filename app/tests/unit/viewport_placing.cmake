# SPDX-License-Identifier: MIT
# Putting the model space on a sheet (mitcad#5584): the scales offered and
# typed, a typed point, a viewport's frame, a fitted window and the frame's
# resize handles; plain Qt Core.
target_sources(test_app PRIVATE tests/viewport_placing.cpp drawings/ViewportPlacing.cpp drawings/ViewportPlacing.hpp)
