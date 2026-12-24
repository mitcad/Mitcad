# SPDX-License-Identifier: MIT
# An aerodynamics study's results in the Simulate workspace (mitcad#6073):
# the balance and the advice in words, the sliders' flight, the lift band,
# the colors at another flight and the sections read off the aircraft: plain
# Qt Core (the flow studies' shared logic comes with flow_study.cmake).
target_sources(test_app PRIVATE tests/aero_results.cpp simulate/AeroResults.cpp simulate/AircraftSections.cpp)
