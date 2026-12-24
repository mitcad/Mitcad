# SPDX-License-Identifier: MIT
# How long a design has been open and worked on (mitcad#6378): the count on
# a clock of the test's, what is activity in a design's window, its panels
# and its dialogs, the setting Idle after, and the rows of Design
# Properties. Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/work_time.cpp browser/DesignPropertiesDialog.cpp
               browser/DesignPropertiesDialog.hpp files/DesignActivity.cpp files/DesignActivity.hpp
               files/WorkTime.hpp)
