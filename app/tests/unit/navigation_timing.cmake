# SPDX-License-Identifier: MIT
# A navigation's frames timed (mitcad#2967): its frame rate, longest frame,
# slowest draw and the log line after it (view/NavigationTiming.hpp).
target_sources(test_app PRIVATE tests/navigation_timing.cpp view/NavigationTiming.hpp)
