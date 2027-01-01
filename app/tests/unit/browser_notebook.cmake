# SPDX-License-Identifier: MIT
# The Notebook in the Browser (mitcad#8137): the helpers of
# browser/BrowserNotebook (plain Qt Core over the queries' answers), which
# BrowserPanel.cpp (browser_roles.cmake) uses too.
target_sources(test_app PRIVATE tests/browser_notebook.cpp browser/BrowserNotebook.cpp
               browser/BrowserNotebook.hpp)
