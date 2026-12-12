# SPDX-License-Identifier: MIT
# Release Notes since the installed version (mitcad#4362): core/update's
# answer read, the window's Markdown and what it shows, its links, on the
# offscreen platform (Qt Widgets).
target_sources(test_app PRIVATE tests/update_release_notes.cpp update/ReleaseNotesWindow.cpp
               update/ReleaseNotesWindow.hpp)
