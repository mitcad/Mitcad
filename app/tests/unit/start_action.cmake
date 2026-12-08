# SPDX-License-Identifier: MIT
# Start action (mitcad#3546): the preference's ids and texts, the step a
# launch takes with no recent design, an openable or a missing last design,
# a launch's own request or recovery first, and the setting
# documents/startAction read back (an older installation's kept Show start
# page at launch "off" not read) with its settings transfer group.
target_sources(test_app PRIVATE tests/start_action.cpp files/StartAction.cpp files/StartAction.hpp
               framework/AppSettings.cpp framework/AppSettings.hpp framework/SettingsTransfer.cpp
               framework/SettingsTransfer.hpp)
