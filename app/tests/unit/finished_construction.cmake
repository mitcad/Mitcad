# SPDX-License-Identifier: MIT
# Preferences › Sketch › Hide construction geometry of finished sketches
# (mitcad#5841): the setting, which sketches and entities leave their
# construction curves out, Restore Defaults' value and the settings
# transfer; plain Qt Core.
target_sources(test_app PRIVATE tests/finished_construction.cpp sketch/FinishedConstruction.cpp
               sketch/FinishedConstruction.hpp framework/SettingsTransfer.cpp framework/SettingsTransfer.hpp)
