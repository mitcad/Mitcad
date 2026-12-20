# SPDX-License-Identifier: MIT
# mitcad-cli convert --recover of a damaged DXF file (mitcad#5229): a
# synthetic plate cut inside an entity refused without it, read as far as
# it can be with it, what was mended said in words and the damaged file
# left as it was (drafting-recover-test.cmake).
add_test(NAME cli.drafting_recover
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drafting-recover"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/drafting-recover-test.cmake")
