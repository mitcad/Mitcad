# SPDX-License-Identifier: MIT
# A project's other files (mitcad#2204): their place in a folder's contents
# and on the Start page (StartBrowser, mitcad#7844); plain Qt Core.
target_sources(test_app PRIVATE tests/project_files.cpp projects/ProjectRowText.cpp projects/ProjectRowText.hpp
               files/StartBrowser.cpp files/StartBrowser.hpp
               projects/ProjectBrowserData.cpp projects/ProjectBrowserData.hpp files/ProjectStorage.cpp
               files/ProjectStorage.hpp)
