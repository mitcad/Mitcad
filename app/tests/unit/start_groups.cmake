# SPDX-License-Identifier: MIT
# The Start page's projects grouped by where they live (mitcad#2336): the
# groups by account kind and with the cloud off, the usage on a header, the
# icon and words per project kind, the listing, a folder filled when opened,
# a folder made, move, rename and their undo, delete, Make Private with and
# without Pro, nothing sent while off, the search over what was fetched and
# Move to MitCad Cloud split into a project per folder, against a stand-in
# for the core's commands: plain Qt Core (StartBrowser.cpp is
# start_browser.cmake's).
target_sources(test_app PRIVATE tests/start_groups.cpp cloud/CloudSpaces.cpp cloud/CloudSpaces.hpp
               cloud/SpaceData.cpp cloud/SpaceData.hpp)
