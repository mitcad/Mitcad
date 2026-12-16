# SPDX-License-Identifier: MIT
# The milling operation panel's sections (operation panel order,
# 2026-12-13). MainWindowCam.cpp in test_app calls it too.
target_sources(test_app PRIVATE tests/cam_operation_sections.cpp cam/CamOperationSections.cpp
                                cam/CamOperationSections.hpp)
