# SPDX-License-Identifier: MIT
# 3MF files with High and Low refinement and a binary STL file with High of
# a linked assembly (mitcad#7906, export-linked-assembly-test.py), as File ›
# Export writes the visible bodies: a design made here that links another
# twice shown (once turned) and once hidden, which links a third at three
# places. Each file read back by readers of the test's own
# (mesh_export_files.py): every body at every place shown and nowhere else,
# every reference resolved, the STL file's length its facets'. The reported
# assembly itself takes minutes for an export and is read by hand
# (export-linked-assembly-reported.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.export_linked_assembly
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/export-linked-assembly-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/export-linked-assembly")
  set_tests_properties(cli.export_linked_assembly PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
