# SPDX-License-Identifier: MIT
# Insert from Library's details and tiles read outside the UI thread
# (mitcad#7269): the newest selection wins, and the pictures of a library
# version are asked for at once. framework/BackgroundCheck.hpp and
# framework/TestSync.cpp (browser_roles.cmake) and library/PartGridLook.cpp
# (part_grid_look.cmake) are in test_app already.
target_sources(test_app PRIVATE tests/selected_details.cpp library/SelectedDetails.cpp library/SelectedDetails.hpp
               library/TilePictures.cpp library/TilePictures.hpp)
