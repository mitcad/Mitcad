# SPDX-License-Identifier: MIT
# View › Turntable (mitcad#3249): a frame's angle from the speed, the full
# turns, the camera turned about the design's Z axis with its tilt, target
# and zoom kept, and the view's navigation state while it turns. Its
# turntableCamera is Export Turntable's (view/Turntable.cpp, which
# tests/unit/turntable.cmake already adds to test_app).
target_sources(test_app PRIVATE tests/live_turntable.cpp view/LiveTurntable.hpp)
