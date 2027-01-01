# SPDX-License-Identifier: MIT
# The 3D view's own EGL context's display (mitcad#3052, GitHub
# mitcad/Mitcad#1022): a graphics card's renderer over a software one, the
# first software renderer where no graphics card answers; plain Qt Core.
target_sources(test_app PRIVATE tests/view_renderer_choice.cpp framework/ViewRendererChoice.cpp
               framework/ViewRendererChoice.hpp framework/X11WindowSurface.hpp)
