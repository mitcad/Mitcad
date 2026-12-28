# SPDX-License-Identifier: MIT
# Linked component editing from the Browser (mitcad#3617): the linked design
# a row or a refusal stands for, the source commands offered for it, the
# owner read from a refusal of a component of a design linked with its
# components, and the preference that starts Edit in Place from a row. Plain
# Qt Core: the snapshot's header only, BrowserPreferences.cpp comes with
# tests/unit/browser_control_places.cmake.
target_sources(test_app PRIVATE tests/linked_source_3617.cpp files/LinkedSource.cpp files/LinkedSource.hpp
               files/LinkedFiles.cpp files/LinkedFiles.hpp)
