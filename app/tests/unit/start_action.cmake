# SPDX-License-Identifier: MIT
# Start action (mitcad#3546): the step a launch takes with no recent design,
# an openable or a missing last design, a launch's own request or recovery
# first.
target_sources(test_app PRIVATE tests/start_action.cpp files/StartAction.cpp files/StartAction.hpp
               framework/AppSettings.cpp framework/AppSettings.hpp framework/SettingsTransfer.cpp
               framework/SettingsTransfer.hpp)
