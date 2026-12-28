# SPDX-License-Identifier: MIT
# The Tool choice of the commands that ask for a cutter's sizes
# (mitcad#7226): the command state with a model of the tools.
target_sources(test_app PRIVATE tests/cutter_choice.cpp commands/CutterChoice.cpp commands/CutterChoice.hpp
               print/LibraryPlaces.cpp print/LibraryPlaces.hpp)
