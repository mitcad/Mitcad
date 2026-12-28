# SPDX-License-Identifier: MIT
# The CAM in Dependencies… (mitcad#7223): the rows' words and icons, the
# click that selects a setup or an operation in the Browser, the buttons,
# and a deletion's question (browser/DependencyRows.cpp, which
# DependenciesDialog.cpp of tests/unit/dependencies_dialog.cmake calls too).
target_sources(test_app PRIVATE tests/dependencies_cam.cpp
               browser/DependencyRows.cpp browser/DependencyRows.hpp
               browser/CamRows.cpp browser/CamRows.hpp
               browser/DocumentSnapshot.cpp browser/DocumentSnapshot.hpp)
