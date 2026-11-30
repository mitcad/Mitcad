# SPDX-License-Identifier: MIT
# The Browser's keyboard row after a rename (mitcad#2687): a BrowserPanel
# (whose sources browser_roles.cmake gives test_app) rebuilt after a row's
# rename keeps the renamed row current, so Up and Down go on from it.
target_sources(test_app PRIVATE tests/browser_rename_keys.cpp)
