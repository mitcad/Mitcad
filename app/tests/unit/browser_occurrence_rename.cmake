# SPDX-License-Identifier: MIT
# Rename on an occurrence's Browser row (mitcad#2692): the editor starts
# with the component's stored name, not the label with the occurrence
# number (a BrowserPanel, whose sources browser_roles.cmake gives test_app).
target_sources(test_app PRIVATE tests/browser_occurrence_rename.cpp)
