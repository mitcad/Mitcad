# SPDX-License-Identifier: MIT
# How often the rendered view shows the frames that refine it
# (render/FramePace.hpp, mitcad#7903).
target_sources(test_app PRIVATE tests/frame_pace.cpp render/FramePace.hpp)
