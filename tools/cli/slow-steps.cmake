# SPDX-License-Identifier: MIT
# Where a mitcad-cli test's time goes (mitcad#4855): for the `-P` scripts of
# the tests of reported and imported designs that grew slow, so that every
# run of them (the bundle checks' included) leaves the steps' times beside
# its work and prints the slow ones, without a run of its own to measure
# them. Included by such a script; it runs nothing itself. The script has
# cmake_minimum_required(VERSION 3.24) before the include: the IN_LIST below
# needs policy CMP0057, which CMake 3.28 leaves unset without it
# (tools/light-checks/slow-steps-cmake.py, mitcad#6315).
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
#     kernel's time limit on such a body). The searches past the narrow faces
#     of 1 s or more, each with the time its steps took (the regions, the
#     booleans, the faces joined, the check).
#
#   mitcad_slow_items(<label> <report JSON text>)
#     Prints the items of an import report that took 1 s or more on the
#     import's clock (their `seconds`, which leaves the machine's load out,
#     mitcad#4796).
#
#   mitcad_slow_trace_steps(<label> <log>)
#     Prints, from an import's trace (MITCAD_IMPORT_TRACE) written to <log>,
#     its longest steps (mitcad#5868): the gaps of 5 s or more between two of
#     its time-stamped lines, the ten longest, each with the line it starts
#     at. Then how the components of other documents were filled
#     (mitcad#5920): on how many threads, the features their copies evaluated
#     and the results they took instead, in how many recomputes the
#     occurrences inside were placed, and each copy (and that placing) whose
#     evaluations took 5 s or more, with its longest features. Last, the
#     geometry kernel's offsets of faces and splits of a body that took 5 s
#     or more, each with its longest steps, at most ten.
#
#   mitcad_wall_checks_ended(<label> <text>)
#     Stops the test where a check of a shell's wall for faces that cross
#     (geometry/src/wall_crossing.cpp) began and did not come to its end, by
#     the command's standard error <text>, written with MITCAD_STEP_TIMES=1:
#     it gives up after some seconds, which the person waits for, and the wall
#     is then not checked (mitcad#7401). Also where no such check ran.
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
  set(searches 0)
  foreach(line IN LISTS lines)
    # (The tries past the narrow faces with pieces of the body apart, of
    # any time: mitcad#4855.)
    if(line MATCHES "^dressup-trace: (.*past the narrow faces: try .*apart from the selected edges' piece.*)$")
      math(EXPR apart "${apart} + 1")
      if(apart LESS_EQUAL limit)
        message("${label}: pieces apart: ${CMAKE_MATCH_1}")
      endif()
    endif()
    # (The searches past the narrow faces: what each found and its time, the
    # last ", <number> s" or the one after "filled in", its steps' times in
    # parentheses after it: mitcad#4855.)
    if(line MATCHES "^dressup-trace: (.*past the narrow faces: try .*(nothing to fill.*, |: filled in )([0-9.]+) s.*)$")
      if(CMAKE_MATCH_3 GREATER_EQUAL 1)
        math(EXPR searches "${searches} + 1")
        if(searches LESS_EQUAL limit)
          message("${label}: slow search: ${CMAKE_MATCH_1}")
        endif()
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
  foreach(kind features tries searches definitions steps)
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

function(mitcad_wall_checks_ended label text)
  string(REGEX MATCHALL "the wall's faces: the check of [0-9]+ faces begins" begun "${text}")
  string(REGEX MATCHALL "the wall's faces: the check came to its end" ended "${text}")
  list(LENGTH begun begun_count)
  list(LENGTH ended ended_count)
  if(begun_count EQUAL 0 OR NOT begun_count EQUAL ended_count)
    string(REGEX MATCHALL "the wall's faces: [^\n]*" lines "${text}")
    list(JOIN lines "\n" lines)
    message(FATAL_ERROR "${label}: ${begun_count} checks of a shell's wall for crossing faces began, "
                        "${ended_count} came to their end:\n${lines}")
  endif()
  message(STATUS "${label}: all ${begun_count} checks of a shell's wall for crossing faces came to their end")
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

function(mitcad_slow_trace_steps label log)
  if(NOT EXISTS "${log}")
    return()
  endif()
  file(READ "${log}" plain)
  # (One list item a line: CMake's list separator and brackets, which keep a
  # list item from being split, and backslashes taken out first, as above.)
  string(REPLACE "\r" "" plain "${plain}")
  string(REPLACE ";" "," plain "${plain}")
  string(REPLACE "[" "(" plain "${plain}")
  string(REPLACE "]" ")" plain "${plain}")
  string(REPLACE "\\" "/" plain "${plain}")
  # The gaps between two time-stamped lines ("import: [<s>] ...").
  string(REGEX MATCHALL "import: \\([0-9]+\\.[0-9][0-9]\\) [^\n]*" stamped "${plain}")
  set(previous "")
  set(previous_words "")
  set(gaps "")
  foreach(line IN LISTS stamped)
    if(NOT line MATCHES "^import: \\(([0-9]+)\\.([0-9][0-9])\\) (.*)$")
      continue()
    endif()
    # (The matches kept before the next regular expression resets them.)
    set(seconds "${CMAKE_MATCH_1}")
    set(words "${CMAKE_MATCH_3}")
    string(REGEX REPLACE "^0+([0-9])" "\\1" hundredths "${CMAKE_MATCH_2}")
    math(EXPR at "${seconds} * 100 + ${hundredths}")
    if(NOT previous STREQUAL "")
      math(EXPR gap "${at} - ${previous}")
      if(gap GREATER_EQUAL 500)
        string(SUBSTRING "${previous_words}" 0 160 shown)
        math(EXPR whole "${gap} / 100")
        math(EXPR rest "${gap} % 100")
        if(rest LESS 10)
          set(rest "0${rest}")
        endif()
        # (Zero-padded first, so that the list sorts by the gap.)
        string(LENGTH "${gap}" digits)
        set(padded "${gap}")
        foreach(i RANGE ${digits} 9)
          string(PREPEND padded "0")
        endforeach()
        list(APPEND gaps "${padded}|${whole}.${rest} s after: ${shown}")
      endif()
    endif()
    set(previous "${at}")
    set(previous_words "${words}")
  endforeach()
  list(SORT gaps ORDER DESCENDING)
  list(LENGTH gaps count)
  if(count GREATER 10)
    list(SUBLIST gaps 0 10 gaps)
  endif()
  foreach(gap IN LISTS gaps)
    string(REGEX REPLACE "^[0-9]+\\|" "" gap "${gap}")
    message("${label}: slow step: ${gap}")
  endforeach()
  message("${label}: the import's trace in ${log}, ${count} steps of 5 s or more")
  # The fills of the components of other documents.
  string(REGEX MATCHALL "import: \\([0-9.]+\\) (the copies' features evaluated on up to [0-9]+ threads|the occurrences inside placed in [0-9]+ recomputes)"
         facts "${plain}")
  list(TRANSFORM facts REPLACE "^import: \\([0-9.]+\\) " "")
  list(REMOVE_DUPLICATES facts)
  foreach(line IN LISTS facts)
    message("${label}: ${line}")
  endforeach()
  set(evaluated 0)
  set(taken 0)
  string(REGEX MATCHALL "import: \\([0-9.]+\\) the copy in [^\n]*: [0-9]+ features evaluated,"
         lines "${plain}")
  foreach(line IN LISTS lines)
    if(line MATCHES "([0-9]+) features evaluated,$")
      math(EXPR evaluated "${evaluated} + ${CMAKE_MATCH_1}")
    endif()
  endforeach()
  string(REGEX MATCHALL "import: [^\n]*[ :][0-9]+ results taken" lines "${plain}")
  foreach(line IN LISTS lines)
    if(line MATCHES " ([0-9]+) results taken$")
      math(EXPR taken "${taken} + ${CMAKE_MATCH_1}")
    endif()
  endforeach()
  message("${label}: the copies of other documents: ${evaluated} features evaluated, ${taken} results taken")
  string(REGEX MATCHALL
         "import: \\([0-9.]+\\) (the copy in|the occurrences inside placed|the last component inside)[^\n]* s of evaluation[^\n]*"
         evaluations "${plain}")
  foreach(line IN LISTS evaluations)
    if(NOT line MATCHES ", ([0-9]+)\\.[0-9]+ s of evaluation")
      continue()
    endif()
    if(CMAKE_MATCH_1 GREATER_EQUAL 5)
      string(REGEX REPLACE "^import: \\([0-9.]+\\) " "" line "${line}")
      string(SUBSTRING "${line}" 0 400 line)
      message("${label}: slow fill: ${line}")
    endif()
  endforeach()
  # The geometry kernel's slow operations with their steps.
  string(REGEX MATCHALL "(offset faces|split body) trace: the kernel's [a-z]+: [^\n]* its steps by time[^\n]*"
         operations "${plain}")
  set(shown 0)
  foreach(line IN LISTS operations)
    if(NOT line MATCHES " after ([0-9]+)\\.[0-9]+ s, its steps by time")
      continue()
    endif()
    if(CMAKE_MATCH_1 GREATER_EQUAL 5 AND shown LESS 10)
      math(EXPR shown "${shown} + 1")
      string(SUBSTRING "${line}" 0 800 line)
      message("${label}: slow in the kernel: ${line}")
    endif()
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
