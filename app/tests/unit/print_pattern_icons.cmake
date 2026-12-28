# SPDX-License-Identifier: MIT
# The print patterns' icons (mitcad#7112): every pattern of the key table
# (its source, core/print-keys/src/table.rs) has one, each apart from the
# others at the size shown, and a pattern setting's drop-down shows them.
target_sources(test_app PRIVATE tests/print_pattern_icons.cpp print/PatternIcons.cpp print/PatternIcons.hpp
               print/PrintKeys.cpp print/PrintKeys.hpp print/SettingField.cpp print/SettingField.hpp
               framework/UiSizes.cpp framework/UiSizes.hpp)
qt_add_resources(test_app print_pattern_key_table PREFIX /print-keys
                 BASE "${CMAKE_CURRENT_SOURCE_DIR}/../core/print-keys/src"
                 FILES "${CMAKE_CURRENT_SOURCE_DIR}/../core/print-keys/src/table.rs")
