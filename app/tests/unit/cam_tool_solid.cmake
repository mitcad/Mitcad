# SPDX-License-Identifier: MIT
# Simulate's tool as solids (S4a): a milling tool's revolved outline split
# at the flutes with its holder above the stick-out, a lathe tool's insert
# and holder given depth, the log's words: plain Qt Core.
target_sources(test_app PRIVATE tests/cam_tool_solid.cpp cam/CamToolSolid.cpp cam/CamToolSolid.hpp)
