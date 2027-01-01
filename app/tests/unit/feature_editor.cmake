# SPDX-License-Identifier: MIT
# The panel that edits a feature, and a feature that could not be read
# (mitcad#8058): the command registry comes with command_alias.cmake.
target_sources(test_app PRIVATE tests/feature_editor.cpp framework/ModelBusy.hpp)
