# SPDX-License-Identifier: MIT
# Where a mitcad-cli test's time goes (mitcad#4855): for the `-P` scripts of
# the tests of reported and imported designs that grew slow, so that every
# run of them (the bundle checks' included) leaves the steps' times beside
# its work and prints the slow ones, without a run of its own to measure
# them. Included by such a script; it runs nothing itself.
#
#   mitcad_slow_steps_env(<out_var> [IMPORT])
#     A `cmake -E env` command to go before the mitcad-cli command, with the
#     variables that make mitcad-cli say on standard error how long each
#     step took: MITCAD_LOG_TIMING (each feature's evaluation),
#     MITCAD_DRESSUP_TRIES (each try of a fillet or chamfer) and
#     MITCAD_DRESSUP_TRACE (each step round a failure of the geometry
#     kernel); with IMPORT also MITCAD_IMPORT_TRACE (each item and each
#     definition the import tries, with its time). None of them changes a
#     result (docs/development.md, "Environment variables and options for
#     tests").
#
#   mitcad_slow_steps(<label> <log>)
#     Prints, from the command's standard error written to <log>, the
#     features evaluated in 1 s or more, the fillets' and chamfers' tries of
#     1 s or more (the whole fillet or chamfer and the tries right inside
#     it) and the import's definitions evaluated in 1 s or more, at most 30
#     lines of each kind, and where the whole log is. A log that holds the
#     output of `mitcad-cli run --timings` too has its script's steps of 1 s
#     or more printed as well (its `Timing steps[i] <command>` lines,
#     mitcad#4916). Where a fillet was tried at tight tolerances for a short
#     edge beside its selection (mitcad#4855), how many such tries ran and
#     how many built, whatever their time. The tries past the narrow faces
#     whose body filled fell apart with walls taken away (mitcad#5284), each
#     with its pieces apart and whether they went with the walls, whatever
#     their time (mitcad#4855: a rounding beside a thread ran to the
#     kernel's time limit on such a body).
#
#   mitcad_slow_items(<label> <report JSON text>)
#     Prints the items of an import report that took 1 s or more on the
#     import's clock (their `seconds`, which leaves the machine's load out,
#     mitcad#4796).
#
#   mitcad_log_tail(<out_var> <text>)
#     The last 4000 characters of <text>, for a failure's message where the
#     whole standard error is in a log.

function(mitcad_slow_steps_env out_var)
  set(command "${CMAKE_COMMAND}" -E env MITCAD_LOG_TIMING=1 MITCAD_DRESSUP_TRIES=1 MITCAD_DRESSUP_TRACE=1)
  if("IMPORT" IN_LIST ARGN)
    list(APPEND command MITCAD_IMPORT_TRACE=1)
  endif()
  set(${out_var} "${command}" PARENT_SCOPE)
endfunction()

function(mitcad_slow_steps label log)
  if(NOT EXISTS "${log}")
    return()
  endif()
  file(READ "${log}" text)
  # (One list item a line: carriage returns, CMake's list separator and
  # brackets, which keep a list item from being split, and backslashes
  # taken out first.)
  string(REPLACE "\r" "" text "${text}")
  string(REPLACE ";" "," text "${text}")
  string(REPLACE "[" "(" text "${text}")
  string(REPLACE "]" ")" text "${text}")
  string(REPLACE "\\" "/" text "${text}")
  string(REPLACE "\n" ";" lines "${text}")
  set(limit 30)
  set(features 0)
  set(tries 0)
  set(definitions 0)
  set(steps 0)
  set(beside 0)
  set(beside_built 0)
  set(apart 0)
  foreach(line IN LISTS lines)
    # (The tries past the narrow faces with pieces of the body apart, of
    # any time: mitcad#4855.)
    if(line MATCHES "^dressup-trace: (.*past the narrow faces: try .*apart from the selected edges' piece.*)$")
      math(EXPR apart "${apart} + 1")
      if(apart LESS_EQUAL limit)
        message("${label}: pieces apart: ${CMAKE_MATCH_1}")
      endif()
    endif()
    # (The tries at tight tolerances for a short edge beside the selection,
    # at any depth and of any time, counted: mitcad#4855.)
    if(line MATCHES "^dressup-tries: +.* fillet's way: tight, a short edge beside: ([a-z ]+)(,.*)? in [0-9.]+ s$")
      math(EXPR beside "${beside} + 1")
      if(CMAKE_MATCH_1 STREQUAL "returned")
        math(EXPR beside_built "${beside_built} + 1")
      endif()
    endif()
    if(line MATCHES "^Timing evaluate (.+): ([0-9.]+) ms$")
      if(CMAKE_MATCH_2 GREATER_EQUAL 1000)
        math(EXPR features "${features} + 1")
        if(features LESS_EQUAL limit)
          message("${label}: slow feature: ${CMAKE_MATCH_1}: ${CMAKE_MATCH_2} ms")
        endif()
      endif()
    elseif(line MATCHES "^dressup-tries: (  )?([^ ].*) in ([0-9.]+) s$")
      # (The whole fillet or chamfer, and the tries right inside it, two
      # spaces in.)
      if(CMAKE_MATCH_3 GREATER_EQUAL 1)
        math(EXPR tries "${tries} + 1")
        if(tries LESS_EQUAL limit)
          message("${label}: slow try: ${CMAKE_MATCH_1}${CMAKE_MATCH_2} in ${CMAKE_MATCH_3} s")
        endif()
      endif()
    elseif(line MATCHES "^import: \\([0-9.]+\\) (.+: definition [0-9]+ evaluated[^:]* in ([0-9.]+) s.*)$")
      if(CMAKE_MATCH_2 GREATER_EQUAL 1)
        math(EXPR definitions "${definitions} + 1")
        if(definitions LESS_EQUAL limit)
          message("${label}: slow definition: ${CMAKE_MATCH_1}")
        endif()
      endif()
    elseif(line MATCHES "^Timing steps\\(([0-9]+)\\) (.+): ([0-9.]+) ms$")
      # (A script step of run --timings, its brackets made parentheses
      # above; mitcad#4916.)
      if(CMAKE_MATCH_3 GREATER_EQUAL 1000)
        math(EXPR steps "${steps} + 1")
        if(steps LESS_EQUAL limit)
          message("${label}: slow step: steps(${CMAKE_MATCH_1}) ${CMAKE_MATCH_2}: ${CMAKE_MATCH_3} ms")
        endif()
      endif()
    endif()
  endforeach()
  set(more "")
  foreach(kind features tries definitions steps)
    if(${kind} GREATER limit)
      math(EXPR left "${${kind}} - ${limit}")
      string(APPEND more " ${left} more slow ${kind}")
    endif()
  endforeach()
  if(beside GREATER 0)
    message("${label}: tries at tight tolerances for a short edge beside the selection: ${beside}, ${beside_built} built")
  endif()
  message("${label}: the steps' times in ${log}${more}")
endfunction()

function(mitcad_slow_items label report)
  string(JSON count ERROR_VARIABLE none LENGTH "${report}" designs 0 items)
  if(none OR count EQUAL 0)
    return()
  endif()
  math(EXPR last "${count} - 1")
  foreach(i RANGE ${last})
    string(JSON seconds ERROR_VARIABLE no_seconds GET "${report}" designs 0 items ${i} seconds)
    if(no_seconds OR NOT seconds GREATER_EQUAL 1)
      continue()
    endif()
    string(JSON index ERROR_VARIABLE none GET "${report}" designs 0 items ${i} index)
    string(JSON type ERROR_VARIABLE none GET "${report}" designs 0 items ${i} type)
    # (To the hundredth again: CMake's JSON gives 30.04 as
    # 30.039999999999999.)
    if(seconds MATCHES "^([0-9]+)\\.([0-9]*)$")
      set(whole "${CMAKE_MATCH_1}")
      string(SUBSTRING "${CMAKE_MATCH_2}000" 0 3 thousandths)
      string(REGEX REPLACE "^0+([0-9])" "\\1" thousandths "${thousandths}")
      math(EXPR hundredths "${whole} * 100 + (${thousandths} + 5) / 10")
      math(EXPR whole "${hundredths} / 100")
      math(EXPR rest "${hundredths} % 100")
      if(rest LESS 10)
        set(rest "0${rest}")
      endif()
      set(seconds "${whole}.${rest}")
    endif()
    message("${label}: slow item: #${index} ${type}: ${seconds} s on the import's clock")
  endforeach()
endfunction()

function(mitcad_log_tail out_var text)
  string(LENGTH "${text}" length)
  if(length GREATER 4000)
    math(EXPR from "${length} - 4000")
    string(SUBSTRING "${text}" ${from} -1 text)
    set(text "...${text}")
  endif()
  set(${out_var} "${text}" PARENT_SCOPE)
endfunction()
