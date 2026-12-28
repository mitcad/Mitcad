# SPDX-License-Identifier: MIT
# Several scripts of a reported design in one opening (docs/development.md,
# "One opening for many cases"), for the `-P` scripts of tests whose cases
# are scripts of their own under tools/cli/tests/. Included by such a
# script; it runs nothing itself.
#
#   mitcad_join_scripts(<file> <out_var> <script>...)
#     Writes to <file> the steps of each script in turn. Between two scripts
#     every command of the one before is taken back with `undo`, and an
#     expectation checks that no step is left to undo: the next script
#     starts on the design as opened. (A command that made no undo step, a
#     Recompute All that changed nothing, has its `undo` find none, which is
#     no error.) <out_var>: which steps are which script's, a line each, for
#     the message of a failure (`steps[4]: expected ...`).

function(mitcad_join_scripts file out_var)
  set(steps "")
  set(where "")
  set(at 0)
  set(commands 0)
  foreach(script IN LISTS ARGN)
    if(at GREATER 0)
      string(REPEAT ",\n  {\"cmd\": \"undo\"}" ${commands} back)
      string(APPEND steps "${back},\n  {\"expect\": {\"query\": {\"query\": \"document\"}, \"result\": {\"undo\": null}}},")
      math(EXPR at "${at} + ${commands} + 1")
    endif()
    file(READ "${script}" text)
    string(JSON count LENGTH "${text}")
    math(EXPR last "${count} - 1")
    set(commands 0)
    foreach(i RANGE ${last})
      string(JSON command ERROR_VARIABLE none GET "${text}" ${i} cmd)
      if(NOT none)
        math(EXPR commands "${commands} + 1")
      endif()
    endforeach()
    # (The steps as they are written, without the array's brackets.)
    string(REGEX REPLACE "^[ \t\r\n]*\\[" "" text "${text}")
    string(REGEX REPLACE "[ \t\r\n]*\\][ \t\r\n]*$" "" text "${text}")
    string(APPEND steps "${text}")
    get_filename_component(name "${script}" NAME)
    math(EXPR last "${at} + ${count} - 1")
    string(APPEND where "  steps[${at}] to steps[${last}]: ${name}\n")
    math(EXPR at "${last} + 1")
  endforeach()
  file(WRITE "${file}" "[${steps}\n]\n")
  set(${out_var} "${where}" PARENT_SCOPE)
endfunction()
