# SPDX-License-Identifier: MIT
# Trim's and Break's previewed piece (mitcad#3681): the app's rule checked
# against the model's own cases (core/sketch/src/trim_pieces_3681.json), on
# the sketch model's data with the sketch geometry.
target_sources(test_app PRIVATE tests/sketch_trim_piece.cpp sketch/TrimPiece.cpp sketch/TrimPiece.hpp)
set_source_files_properties(tests/sketch_trim_piece.cpp PROPERTIES
  COMPILE_DEFINITIONS "MITCAD_TEST_TRIM_PIECES=\"${PROJECT_SOURCE_DIR}/core/sketch/src/trim_pieces_3681.json\"")
