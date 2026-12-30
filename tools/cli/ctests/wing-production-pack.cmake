# SPDX-License-Identifier: MIT
# The parts of a wing for the workshop (mitcad#7785;
# wing-production-pack-test.py) with the real kernel: the list against the
# bodies, their mass and lengths, a DXF or STEP file of each, the nests, and
# all of it after another rib spacing.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.wing_production_pack
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-production-pack-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/wing-production-pack")
  set_tests_properties(cli.wing_production_pack PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.wing_production_pack APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
