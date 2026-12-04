# SPDX-License-Identifier: MIT
# Click adds to the selection in the 3D view (mitcad#3242): the setting's
# default and saving, and the rule of what a click or a window does with the
# selection in the 3D view and in sketch mode, either preference.
target_sources(test_app PRIVATE tests/click_selection.cpp view/ClickSelection.cpp view/ClickSelection.hpp)
