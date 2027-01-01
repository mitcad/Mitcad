# SPDX-License-Identifier: MIT
# The crest of a six-turn helical thread rounded away (mitcad#8050, MitCad
# Cloud report #2741), the design found by its archive's content id in
# cloud-2741/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (fillet-helix-crest-reported-test.py), one test a case: the reporter's Full
# Round, and a constant fillet with the same radius; previewed, committed,
# saved and computed again, each timed (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(case full_round constant)
    set(name cli.fillet_helix_crest_reported_${case})
    add_test(NAME ${name}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-helix-crest-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-helix-crest-reported-${case}"
              --case ${case})
    set_tests_properties(${name} PROPERTIES TIMEOUT 1200
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "fillet helix crest reported: skipped")
    if(WIN32)
      set_property(TEST ${name} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()
