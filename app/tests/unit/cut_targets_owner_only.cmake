# SPDX-License-Identifier: MIT
# A part's new cut starts with its own component alone, and what the view
# hides of it starts unchecked (mitcad#4588); the panel's sources come with
# cut_targets.cmake.
target_sources(test_app PRIVATE tests/cut_targets_owner_only.cpp)
