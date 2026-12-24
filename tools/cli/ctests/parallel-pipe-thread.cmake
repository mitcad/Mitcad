# SPDX-License-Identifier: MIT
# ISO 7-1's parallel internal pipe thread Rp (mitcad#6297) with the real
# kernel: an Rp 1/2 hole cosmetic (its bore the minor diameter) and modelled
# (the volume of the standard's basic profile, parallel over its length).
add_test(NAME cli.parallel_pipe_thread
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/parallel_pipe_thread.json")
