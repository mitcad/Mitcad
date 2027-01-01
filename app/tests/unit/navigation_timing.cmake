# SPDX-License-Identifier: MIT
# Which frames of a slow, large view are lighter while its camera moves
# (view/MotionRelief.hpp, mitcad#7385), and the line of what the frames cost
# (view/NavigationTiming.hpp).
target_sources(test_app PRIVATE tests/navigation_timing.cpp view/NavigationTiming.hpp view/MotionRelief.hpp
               view/FrameGpuTimer.hpp view/FrameQueue.hpp view/FrameRate.hpp)
