# SPDX-License-Identifier: MIT
# The Projects panel's folded folders (mitcad#2619): Collapse All's branch,
# a folder opened by hand, folds of folders that are gone, the setting kept
# and read again as after a restart. Plain Qt Core.
target_sources(test_app PRIVATE tests/project_folds.cpp projects/ProjectFolds.cpp projects/ProjectFolds.hpp)
