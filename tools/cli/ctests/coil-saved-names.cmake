# SPDX-License-Identifier: MIT
# Designs with triangular coil threads saved before a coil's faces were
# built in pieces of a third of a turn (mitcad#7056;
# coil-saved-names-test.py), their old names written into designs made here:
# opened, every chamfer and fillet is built to the body as saved, with only
# "found again" warnings, which Auto Fix clears; designs saved with the
# pieces' names keep them; a name that both gave is the face it was when the
# design was saved, or is told; a plane on a thread's flat end that the
# body's end face took in is found there. One test each design.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(coil_saved_case joined cut thread_ends)
    set(coil_saved_test "cli.coil_saved_names_${coil_saved_case}")
    add_test(NAME ${coil_saved_test}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/coil-saved-names-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/coil-saved-names/${coil_saved_case}"
              --case ${coil_saved_case})
    set_tests_properties(${coil_saved_test} PROPERTIES TIMEOUT 300
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    if(WIN32)
      set_property(TEST ${coil_saved_test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()
