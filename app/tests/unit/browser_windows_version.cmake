# SPDX-License-Identifier: MIT
# Whether the web browser component's Chromium can start on a Windows
# (mitcad#2802): Windows' version as Chromium reads it, Windows 10 and newer
# start, older or unread versions not; plain Qt Core.
target_sources(test_app PRIVATE tests/browser_windows_version.cpp webbrowser/BrowserWindowsVersion.cpp
               webbrowser/BrowserWindowsVersion.hpp)
if(WIN32)
  target_link_libraries(test_app PRIVATE version)
endif()
