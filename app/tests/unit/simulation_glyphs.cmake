# SPDX-License-Identifier: MIT
# A simulation study's glyphs (mitcad#3881): the simulation_glyphs answer
# read, its log line, and the lines of the supports' symbols, the loads'
# arrows and a pressure's hatching: plain Qt Core.
target_sources(test_app PRIVATE tests/simulation_glyphs.cpp simulate/SimulationGlyphs.cpp
               simulate/SimulationGlyphs.hpp)
