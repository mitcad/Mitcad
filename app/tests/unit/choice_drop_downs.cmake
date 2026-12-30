# SPDX-License-Identifier: MIT
# The drop-down lists that stand in for a command panel's icon buttons
# (mitcad#7660): their entries and the one shown.
target_sources(test_app PRIVATE tests/choice_drop_downs.cpp framework/Command.cpp framework/Command.hpp)
