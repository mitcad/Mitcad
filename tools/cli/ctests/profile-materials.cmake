# SPDX-License-Identifier: MIT
# The parts library's BUILD materials (mitcad#3660, profile-materials-test.py):
# the build block make-profile-library.py's part_build gives each part of
# the group files: every slot profile and every part named aluminium is of
# aluminium's density alone (the built-in Aluminum), each Material row of a
# part sold in both metals is of its own (Aluminium 2700, Steel 7850), the
# steel tubes stay steel and the timber members keep their species
# (mitcad#3675: the stainless tube is Stainless Steel's 8000 kg/m3, the
# plates of a plain LP number have their metal or say why not, the nuts in
# an aluminium housing are of aluminium); needs only Python.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.profile_materials
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/profile-materials-test.py"
            --libraries "${PROJECT_SOURCE_DIR}/tools/libraries")
  set_tests_properties(cli.profile_materials PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
