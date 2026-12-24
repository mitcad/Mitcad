# SPDX-License-Identifier: MIT
# Simulation is experimental: New Study's warning, the short line where
# results are read and the results' legend (SimulationResults.cpp comes with
# simulation_results.cmake).
target_sources(test_app PRIVATE tests/experimental_notice.cpp simulate/ExperimentalNotice.cpp
               simulate/ExperimentalNotice.hpp framework/Command.cpp framework/Command.hpp)
