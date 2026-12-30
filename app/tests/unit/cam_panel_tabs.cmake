# SPDX-License-Identifier: MIT
# The CAM panels' tabs: MainWindowCam.cpp in test_app calls them too.
target_sources(test_app PRIVATE tests/cam_panel_tabs.cpp cam/CamPanelTabs.cpp cam/CamPanelTabs.hpp
               cam/CamOperationSections.cpp cam/CamOperationSections.hpp)
