# SPDX-License-Identifier: MIT
# Simulate's player for milling setups: the timeline read, a time turned
# into the place of the program, the transport's jumps, the readouts' and
# the log's words: plain Qt Core.
target_sources(test_app PRIVATE tests/cam_player.cpp cam/CamPlayback.cpp cam/CamPlayback.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
