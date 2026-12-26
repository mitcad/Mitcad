# SPDX-License-Identifier: MIT
# The memory guard of the imports beside a design with work in it
# (mitcad#6464), with the real kernel through the document's commands, on
# the readers' own test files: an import and a Locate Missing File refused
# before they start and stopped half-way leave the design as it was, and the
# other commands of an array with an import are guarded as they are alone.
# Redo is as it was too, also after a layout part whose replay is not kept
# (layout, mitcad#6674).
# One ctest per part; the files go to the build directory.
target_sources(test_core_bridge PRIVATE tests/test_import_memory.cpp)
foreach(part IN ITEMS start half_way array layout)
  add_test(NAME core.import_memory.${part}
           COMMAND test_core_bridge import_memory ${part} "${CMAKE_CURRENT_BINARY_DIR}/import-memory-files/${part}")
  set_tests_properties(core.import_memory.${part} PROPERTIES TIMEOUT 300)
endforeach()
