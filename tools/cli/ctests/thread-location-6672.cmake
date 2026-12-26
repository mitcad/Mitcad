# SPDX-License-Identifier: MIT
# Thread Location on a 30 mm shaft and a 30 mm through bore, both ends free
# (mitcad#6672, GitHub mitcad/Mitcad#1796): over the whole face Chamfer Ends'
# Start, End and Both cut the ends it names, cosmetic and modeled; 10 mm from
# an offset of 2 mm lies at 2 to 12 mm from the low end or 18 to 28 mm; a
# one-sided undercut and a partial thread's fade follow it.
add_test(NAME cli.thread_location_6672
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/thread_location_6672.json")
