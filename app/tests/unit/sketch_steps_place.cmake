# SPDX-License-Identifier: MIT
# Where a sketch's work steps show (mitcad#5214, Preferences › Display ›
# Sketch steps): the preference (In place of the timeline without a saved
# choice, Above the timeline saved and read back, the windows told once per
# change, Restore Defaults saving In place, an unknown value read as In
# place) and its settings transfer group. The preferences and the settings
# transfer come with tests/unit/browser_control_places.cmake.
target_sources(test_app PRIVATE tests/sketch_steps_place.cpp)
