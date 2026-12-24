# SPDX-License-Identifier: MIT
# The V-Carve panel's Clearance Tools (mitcad#5844): the flat end mills it
# lists and what Finish does to the V-Carve Clearances. Plain Qt Core;
# cam/CamToolFit.cpp is test_app's already (cam_tool_fit.cmake).
target_sources(test_app PRIVATE tests/cam_vcarve_clearances.cpp)
