# SPDX-License-Identifier: MIT
# The Simulate workspace's units (mitcad#3283): a metric design's N, MPa, N·mm and
# mm/s², an inch design's lbf, psi, lbf·in and in/s², and a results mesh shown
# in them: plain Qt Core.
target_sources(test_app PRIVATE tests/simulation_units.cpp simulate/SimulationUnits.cpp
               simulate/SimulationUnits.hpp)
