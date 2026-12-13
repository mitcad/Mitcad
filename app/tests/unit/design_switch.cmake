# SPDX-License-Identifier: MIT
# Every open design within reach (mitcad#4515): the recently used order,
# the switch's selection, the Open Designs… search, the folders of designs
# of the same name, the keys and Preferences › General › Ctrl+Tab switches
# for a new and an upgraded settings profile.
target_sources(test_app PRIVATE tests/design_switch.cpp framework/DesignSwitch.cpp framework/DesignSwitch.hpp)
