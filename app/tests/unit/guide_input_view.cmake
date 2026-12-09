# SPDX-License-Identifier: MIT
# What the screen shows of a panel's input in scroll areas, and the scroll
# that brings it into view (mitcad#3801: a tutorial step's target): plain Qt
# Widgets, the helpers header only.
target_sources(test_app PRIVATE tests/guide_input_view.cpp framework/ShownPart.hpp)
