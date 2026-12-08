# SPDX-License-Identifier: MIT
# The profile generator's slot frames (mitcad#3656,
# profile-slot-frames-test.py): an opening of a section's outline is a slot
# frame only when its neck and depth fit the profile's slot; the narrower
# grooves of a 160 x 16 slot-8 plate and the shallow middle grooves of a
# 40 x 80 slot-10 profile get none and are reported, the slots are numbered
# along each side; with MITCAD_PROFILES_LIBRARY the generated library's
# sections too. Needs only Python.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.profile-slot-frames
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/profile-slot-frames-test.py"
            --libraries "${PROJECT_SOURCE_DIR}/tools/libraries")
  set_tests_properties(cli.profile-slot-frames PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
