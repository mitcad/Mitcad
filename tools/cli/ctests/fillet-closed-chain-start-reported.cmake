# SPDX-License-Identifier: MIT
# The rounding of a drafted pocket's whole floor (MitCad Cloud report #2360,
# mitcad#6156), on the reporter's design found by its content id in
# cloud-2360/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (fillet-closed-chain-start-reported-test.py): a face for each of the
# chain's eight edges and no hairline strip where the chain comes back to its
# start, and a box with its side in that place cut as on the opposite wall
# (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_closed_chain_start_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-closed-chain-start-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-closed-chain-start-reported")
  set_tests_properties(cli.fillet_closed_chain_start_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet closed chain start reported: skipped")
  if(WIN32)
    set_property(TEST cli.fillet_closed_chain_start_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
