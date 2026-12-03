# SPDX-License-Identifier: MIT
# A component's variants in the Browser (mitcad#2691): the helpers of
# browser/BrowserVariants (plain Qt Core over a DocumentSnapshot, whose
# sources document_snapshot.cmake gives test_app), which BrowserPanel.cpp
# (browser_roles.cmake) uses too.
target_sources(test_app PRIVATE tests/browser_variants.cpp browser/BrowserVariants.cpp
               browser/BrowserVariants.hpp)
