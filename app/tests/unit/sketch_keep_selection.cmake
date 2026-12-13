# SPDX-License-Identifier: MIT
# Keep the selection after a constraint (mitcad#4537, GitHub
# mitcad/Mitcad#1543): on by default, saving, a store that changes nothing
# and the settings transfer; plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_keep_selection.cpp sketch/KeepSelection.cpp sketch/KeepSelection.hpp
               framework/SettingsTransfer.cpp framework/SettingsTransfer.hpp)
