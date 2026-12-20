# SPDX-License-Identifier: MIT
# A plate and three cuts of one shared sketch on the corpus' 1044-face sign
# (mitcad#5499; sldprt-shared-sketch-plate-test.cmake, three contents under
# MITCAD_SLDPRT_CORPUS found by their content ids): the plate takes the one
# outline its file lists, where the stored bodies agree, so all four
# extrusions replay parametric, the replay's result is the stored body and
# each content imports within 120 s (skipped without the corpus).
add_test(NAME sldprt.shared_sketch_plate
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sldprt-shared-sketch-plate"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-shared-sketch-plate-test.cmake")
set_tests_properties(sldprt.shared_sketch_plate PROPERTIES
  SKIP_REGULAR_EXPRESSION "sldprt shared sketch plate: skipped" TIMEOUT 900 LABELS corpus)
