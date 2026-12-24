# SPDX-License-Identifier: MIT
# What a roll of the timeline's job reads for the window's refresh
# (mitcad#5714): the regions whose faces it builds, the sketches and the
# snapshot, from a model's answers.
target_sources(test_app PRIVATE tests/roll_reads.cpp framework/RollReads.cpp framework/RollReads.hpp
               browser/DocumentSnapshot.cpp browser/DocumentSnapshot.hpp)
