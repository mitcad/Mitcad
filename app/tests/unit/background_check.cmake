# SPDX-License-Identifier: MIT
# Checks that would hold Preferences' opening run off the UI thread
# (mitcad#5518): the answer handed back on the UI thread, none to an object
# deleted meanwhile, the newest check's answer kept, the environment
# taken beforehand; 3D Print's Open in
# list filled with the slicers found without its choice changing. The
# header-only framework/BackgroundCheck.hpp; files/Print3d.cpp (app/
# CMakeLists.txt) and framework/TestSync.cpp (browser_roles.cmake) are in
# test_app already.
target_sources(test_app PRIVATE tests/background_check.cpp framework/BackgroundCheck.hpp)
