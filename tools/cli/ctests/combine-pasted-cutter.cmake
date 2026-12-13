# SPDX-License-Identifier: MIT
# Combine › Cut with a cutter copied at an earlier point of the timeline,
# pasted at the end and turned into place with Move (mitcad#4589;
# combine-pasted-cutter-test.py): the preview and OK cut the common volume
# out of a block with a screw hole, as a box made there does, Keep Tools on
# and off, also after a recompute and undone; on the block's face and apart
# from it they say that the tools remove no material.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.combine_pasted_cutter
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/combine-pasted-cutter-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/combine-pasted-cutter")
  set_tests_properties(cli.combine_pasted_cutter PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
