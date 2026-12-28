# SPDX-License-Identifier: MIT
# A command panel's three buttons on one line or two, and the mark that keeps
# one from agents (mitcad#7113): plain Qt Widgets.
target_sources(test_app PRIVATE tests/wrapping_button_box.cpp framework/WrappingButtonBox.cpp
               framework/WrappingButtonBox.hpp)
