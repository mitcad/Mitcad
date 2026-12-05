# SPDX-License-Identifier: MIT
# Preferences › Display › Brightness in Dark (mitcad#3285): the level's
# range, default, saving, bounding, the light theme's standard level and
# the windows' notifier. Qt Core only.
target_sources(test_app PRIVATE tests/shaded_brightness.cpp view/ShadedBrightnessPreference.cpp
               view/ShadedBrightnessPreference.hpp)
