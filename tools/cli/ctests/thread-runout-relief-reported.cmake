# SPDX-License-Identifier: MIT
# A modelled thread's run-out past a relief groove (mitcad#4528, GitHub
# #1581), the reporter's scripts by mitcad-cli run with the real kernel
# (thread-runout-relief-reported-test.py): M68x1.5 6H in a Ø66.376 bore
# 7.5 deep with a Ø68.4 relief at its floor 0.1 to 1.1 pitches wide, and
# M10x1.5 6g on a Ø10 shaft with a Ø7.8 relief above a shoulder, ends run
# out and flat: the thread's faces end at the bore's or the shaft's end,
# never past the floor or into the shoulder.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.thread_runout_relief_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/thread-runout-relief-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/thread-runout-relief-reported")
  set_tests_properties(cli.thread_runout_relief_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.thread_runout_relief_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
