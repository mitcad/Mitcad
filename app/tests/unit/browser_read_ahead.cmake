# SPDX-License-Identifier: MIT
# Which parts of the web browser component's engine are read ahead
# (mitcad#7276): the mapped parts of an ELF library, never its debug
# information, and nothing of a damaged or other file; plain Qt Core.
target_sources(test_app PRIVATE tests/browser_read_ahead.cpp webbrowser/BrowserReadAhead.cpp
               webbrowser/BrowserReadAhead.hpp)
