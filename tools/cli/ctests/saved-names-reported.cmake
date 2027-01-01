# SPDX-License-Identifier: MIT
# The names that a join's merge of faces can lose, in every reported design
# under MITCAD_MITCAD_REPORTED that names a face, an edge or a vertex after a
# feature that joins (W-768, saved-names-reported-test.py), with the real
# kernel: none lost and none that fits two places. The designs are divided by
# their folders, each part's evaluated side by side (skipped without them).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  set(parts 24) # (sixteen by folders, and one for each design in ALONE)
  foreach(part RANGE 1 ${parts})
    set(name cli.saved_names_reported.${part})
    add_test(NAME ${name}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/saved-names-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/saved-names-reported"
              --part ${part} --parts ${parts})
    set_tests_properties(${name} PROPERTIES TIMEOUT 100 PROCESSORS 6
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "saved names reported: skipped")
    if(WIN32)
      set_property(TEST ${name} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()
