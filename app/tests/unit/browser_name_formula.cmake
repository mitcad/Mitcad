# SPDX-License-Identifier: MIT
# Rename's fx on the Browser's component and body rows (mitcad#3861): the
# rename editor's fx button asks for the row's name formula, and a row
# whose name is not its formula's value says why (a BrowserPanel, whose
# sources browser_roles.cmake gives test_app).
target_sources(test_app PRIVATE tests/browser_name_formula.cpp)
