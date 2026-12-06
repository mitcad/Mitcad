# SPDX-License-Identifier: MIT
# Preferences › Sketch › Hide a sketch when a feature uses it (mitcad#3414):
# the ids, the check box's legacy values, saving, Restore Defaults' value and
# the settings transfer; plain Qt Core.
target_sources(test_app PRIVATE tests/used_sketch_hiding.cpp sketch/UsedSketchHiding.cpp sketch/UsedSketchHiding.hpp
               framework/SettingsTransfer.cpp framework/SettingsTransfer.hpp)
