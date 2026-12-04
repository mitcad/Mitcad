# SPDX-License-Identifier: MIT
# The Activate radio button on a selection set's component links
# (mitcad#3264): which links have it, its state following the active
# component, and one click on it with the button after the name and in the
# right column. Qt Widgets on the offscreen platform; the panel and the
# chrome style it needs come with tests/unit/browser_roles.cmake.
target_sources(test_app PRIVATE tests/browser_set_activate.cpp)
