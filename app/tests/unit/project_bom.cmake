# SPDX-License-Identifier: MIT
# Editing the Bill of Materials (mitcad#3538): a row's cells' targets and
# commands, the project's part numbers' uses, numbers given twice, the
# rows Assign Missing Part Numbers numbers and equal library parts' one
# number (mitcad#7323): plain Qt Core.
target_sources(test_app PRIVATE tests/project_bom.cpp build/ProjectBom.cpp build/ProjectBom.hpp)
