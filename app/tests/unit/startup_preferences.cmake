# SPDX-License-Identifier: MIT
# The preferences read only at a start (mitcad#3008): which differ, when a
# commit asks to restart, this run's remembered values; plain Qt Core.
target_sources(test_app PRIVATE tests/startup_preferences.cpp framework/StartupPreferences.cpp
                                framework/StartupPreferences.hpp)
