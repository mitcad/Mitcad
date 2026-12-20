# SPDX-License-Identifier: MIT
# The shared controls' contrast under Qt's portable style (mitcad#2727):
# the fields' frames, the check box's and radio button's rings, the text on
# the accent, the primary button, the macOS mnemonics and a table's
# selected row band and current row without a focus frame (mitcad#5611).
# IconSizeStyle (icon_size_style.cmake), WindowStyle
# (browser_roles.cmake) and Theme.cpp are in test_app already.
target_sources(test_app PRIVATE tests/control_contrast.cpp)
