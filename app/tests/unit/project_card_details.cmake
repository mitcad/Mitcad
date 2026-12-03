# SPDX-License-Identifier: MIT
# The Start page's project card's details (mitcad#2387): a project's
# description, a design's tags, the designs of a public page found by their
# paths, Draft and Published, and Publish… with the 3D view's files, against
# a stand-in for the core's commands: plain Qt Core (CloudSpaces.cpp and
# SpaceData.cpp are start_groups.cmake's).
target_sources(test_app PRIVATE tests/project_card_details.cpp)
