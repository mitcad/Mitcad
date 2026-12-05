# SPDX-License-Identifier: MIT
# Live MCP's camera stream coalescing (mitcad#3224): poses fed faster than
# frames, at most one applied per frame and the last one winning.
target_sources(test_app PRIVATE tests/latest_pose.cpp view/LatestPose.hpp)
