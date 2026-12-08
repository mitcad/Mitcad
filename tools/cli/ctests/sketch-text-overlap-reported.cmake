# SPDX-License-Identifier: MIT
# Sketch Text whose font draws letters as overlapping strokes (mitcad#3511,
# the follow-up of mitcad#3465, GitHub #1175), rebuilt with the real fonts
# (sketch-text-overlap-reported-test.py): "Test" and "Roboto Black" in
# Roboto Black (its font file under MITCAD_MITCAD_REPORTED in
# `sketch-text-overlap/`) and "Arial Black" in Arial Black where it is
# installed. Every letter is one region of ink with its counters open (T
# and t without seams, e with a body and a counter, R, A and B with their
# counters), no closed curves cross; each letter extruded by itself has its
# regions' area (on their curves, mitcad#3714) times the distance within
# 0.1 %, and one Extrude of
# every letter has the letters' sum exactly, recomputed and opened again.
# Skipped without the folder or the font.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sketch_text_overlap_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sketch-text-overlap-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sketch-text-overlap-reported")
  set_tests_properties(cli.sketch_text_overlap_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sketch text overlap reported: skipped")
endif()
