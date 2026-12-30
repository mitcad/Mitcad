# SPDX-License-Identifier: MIT
# A placed component whose source has features that failed (mitcad#7658): its
# Browser row marked as a warning with what failed in its tooltip (a
# BrowserPanel, whose sources browser_roles.cmake gives test_app; the
# snapshot comes with document_snapshot.cmake).
target_sources(test_app PRIVATE tests/browser_source_failures.cpp)
