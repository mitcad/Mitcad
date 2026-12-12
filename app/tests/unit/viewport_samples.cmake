# SPDX-License-Identifier: MIT
# The 3D view's multisampling (mitcad#2874): none on Windows with Intel's
# OpenGL driver, MITCAD_VIEWPORT_AA over it (view/ViewportSamples.hpp).
target_sources(test_app PRIVATE tests/viewport_samples.cpp view/ViewportSamples.hpp)
