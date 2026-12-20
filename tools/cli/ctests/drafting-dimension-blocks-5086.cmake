# SPDX-License-Identifier: MIT
# A mitcad-cli run script's DXF export writes its dimensions' *D blocks
# (mitcad#5086, mitcad#5033): the script, run in a process of its own
# (run_script_steps installs the dimension layout once per process), makes
# a linear and a radius dimension and writes the drawing; each DIMENSION
# of the file names (DXF 2) a block of its own that the file defines
# (tests/drafting_dimension_blocks.json, drafting-dimension-blocks-test.cmake).
add_test(NAME cli.drafting_dimension_blocks
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPT=${CMAKE_CURRENT_SOURCE_DIR}/tests/drafting_dimension_blocks.json"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drafting-dimension-blocks"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/drafting-dimension-blocks-test.cmake")
