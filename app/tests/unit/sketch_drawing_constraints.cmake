# SPDX-License-Identifier: MIT
# Preferences › Sketch › Add constraints while drawing (mitcad#4341): on by
# default, saving, Restore Defaults and the settings transfer; plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_drawing_constraints.cpp sketch/DrawingConstraints.cpp
               sketch/DrawingConstraints.hpp framework/SettingsTransfer.cpp framework/SettingsTransfer.hpp)
