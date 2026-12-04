# SPDX-License-Identifier: MIT
# A window resized live (mitcad#2967): the view's size steps, the samples it
# draws with while they last and the log line after (view/LiveResize.hpp).
target_sources(test_app PRIVATE tests/live_resize.cpp view/LiveResize.hpp)
