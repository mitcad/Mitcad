# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Raised lettering wrapped around a cylinder, its letters' end faces rounded
# with 0.25 one by one, on two reported designs (never committed), under
# MITCAD_MITCAD_REPORTED. Each design is read from its report's archive,
# found by its content id (the first 8 hex digits of its SHA-256), the
# design in it by its own, unpacked into WORK:
#
# GitHub #995 (mitcad#2992): its archive in `github-995/`. A rod of diameter
# 100 (Extrude1 F2), a text in the bundled font, height 15, on its side
# developed (Sketch2 F3), joined 5 out along the side's normals (Extrude2
# F4), and ten saved Fillets of 0.25 (F5 ... F14) on the end faces of the
# other letters. Opened once by mitcad-cli run, each letter's script in turn
# (mitcad#6052; the design opened again for each letter took most of the
# test's time), which previews and commits the Fillet of one letter's end
# face, Tangent Chain on, Rolling Ball corners, on the design as reported
# (the letter before taken back by undo):
#   fillet_wrapped_text_reported_w.json    the w (glyph 8);
#   fillet_wrapped_text_reported_t1.json   the first t (glyph 16);
#   fillet_wrapped_text_reported_t2.json   the second t (glyph 19);
# then opened-design/fillet_wrapped_text_reported_together.json rounds the
# three letters one after another and the design is saved (--save) and opened
# again with fillet_wrapped_text_reported_reopen.json.
#
# MitCad Cloud report #1324 (mitcad#3680, mitcad#3885): its archive in
# `cloud-1324/`. The same rod and text in Droid Sans, height 20, Extrude2
# F4, and eleven saved Fillets of 0.25 (Fillet1 to Fillet11, the w
# included):
#   fillet_wrapped_text_reported_1324_t1.json   the first t (glyph 16);
#   fillet_wrapped_text_reported_1324_t2.json   the second t (glyph 19);
# opened-design/fillet_wrapped_text_reported_1324_together.json both, the
# saved design opened again with fillet_wrapped_text_reported_1324_reopen.json.
#
# Each rounding one closed valid body (a result the kernel finds invalid or
# open is an error of the feature), the saved fillets still without a note;
# each reopened design its new Fillets evaluated from the saved file (the
# test fails when another set of Fillets is evaluated), they and the saved
# ones without a note. A design whose archive is not there is left out (said
# in the output); skipped when neither is there.
#
# The time goes into recomputing the designs: a design's first open evaluates
# every feature (about 10 s of a release build's work on the build machine),
# a letter adds its Fillet's preview (0.6-1.2 s, the commit reuses it). Each
# Fillet is built at the kernel's first try. The reopen evaluated all of it
# again, about half of the test's work (mitcad#6576), though the saved
# letters' Fillets have the definitions and the inputs they had in the first
# open: that open now keeps its results in a store (run --result-store, as
# the application does), written before the letters' script runs, and the
# reopened design takes them from there. A result is taken only where the
# definition and all it read are the same, so a design saved otherwise than
# it was opened evaluates its Fillets again, which the test refuses; the new
# Fillets are not in the store and are always evaluated. The two reports'
# designs share nothing and run side by side, each in a process of this
# script with -DREPORT (the test's PROCESSORS books the cores). The reopen
# scripts ask for no Recompute All of their own (mitcad#4854).
#
# Port patch 4821's search of three roundings meeting past their ends asked
# the curves' extrema of every two stripes on a letter's end face once for
# every third stripe, in every Fillet: it doubled the test's time until it compared the contacts'
# boxes first and asked each pair once (mitcad#4916).
#
# Where the time goes (mitcad#4916): each design's two runs have the timing
# traces of slow-steps.cmake and run's --timings, its standard error and
# output in WORK/steps-<run>.log,
# and prints its wall-clock time, how long its features' evaluations took
# together (their count, the slowest) and its features, fillet tries and
# script steps of 1 s or more, and what the result store gave; at the end
# each design's runs' total and slowest run, and the wall-clock time of both
# designs. Every run, the bundle checks' included, so names the run
# and the feature that take the time, with no run of its own to measure it.
# Each run's line and the end also say how long its fillets took in the
# kernel's roundings (their ways), in putting the walked faces on their
# surfaces and in the results' joins, removal of pieces and check. In
# bundle-dev-971 (on the build machine beside a build, with a branch that
# converted the walked faces again after each face it refused) the
# fillets' whole tries took 449 s of the ten runs there were then: 195 s the kernel's
# roundings, 72 s the results, and the 182 s between them went into
# putting the walked faces on their surfaces (the try "faces put on their
# surfaces" times that step on its own now); the text's Extrude2 took
# 27 s. The check of a converted solid's volume (and the trace's volumes)
# integrate the whole body once and the faces the conversion changed
# (canonical.cpp, volume_change: the faces made and the faces gone, turned
# inside out, as one closed set about one point), no longer the whole body
# before and after.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P fillet-wrapped-text-reported-test.cmake
# (-DREPORT=995|1324 -DDESIGN=<the unpacked design>: one report's runs, which
# the script starts itself.)

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fillet-wrapped-text-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()
include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")

# Content ids: each report's archive and the design in it.
set(archive_995 "26663669")
set(design_995 "b76759d9")
set(archive_1324 "12b40248")
set(design_1324 "62150003")

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "fillet wrapped text reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()

# A line of the output, its arguments joined. On standard error, as the slow
# steps' lines: the two reports' processes run in one execute_process, where
# the standard output of the first goes into the second. (Each argument by
# its number: ARGN would lose the semicolons in them.)
function(say)
  set(line "")
  math(EXPR last "${ARGC} - 1")
  foreach(i RANGE ${last})
    string(APPEND line "${ARGV${i}}")
  endforeach()
  message(NOTICE "-- ${line}")
endfunction()

# The file of `folder` whose content id is `id` (matching `pattern`), or "".
function(find_by_id out folder pattern id)
  file(GLOB candidates LIST_DIRECTORIES false "${folder}/${pattern}")
  set(found "")
  foreach(candidate IN LISTS candidates)
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 head)
    if(head STREQUAL id)
      set(found "${candidate}")
      break()
    endif()
  endforeach()
  set(${out} "${found}" PARENT_SCOPE)
endfunction()

# The design `design_id` unpacked from `archive` into WORK/`name`.
function(unpacked_design out archive name design_id)
  file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/${name}")
  file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/${name}/*.mitcad")
  set(design "")
  foreach(candidate IN LISTS designs)
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 head)
    if(head STREQUAL design_id)
      set(design "${candidate}")
      break()
    endif()
  endforeach()
  if(design STREQUAL "")
    message(FATAL_ERROR "the archive ${archive} holds no design ${design_id}")
  endif()
  set(${out} "${design}" PARENT_SCOPE)
endfunction()

# The body the roundings start from (the design's body at its timeline
# marker) written as a .brep file to `path`, for the OCCT lab; true when
# written.
function(export_body ok design path)
  execute_process(COMMAND "${CLI}" export "${design}" "${path}" RESULT_VARIABLE status OUTPUT_QUIET ERROR_QUIET)
  if(status EQUAL 0 AND EXISTS "${path}")
    set(${ok} TRUE PARENT_SCOPE)
  else()
    set(${ok} FALSE PARENT_SCOPE)
  endif()
endfunction()

# Milliseconds as seconds to the tenth (12345 -> 12.3).
function(seconds_of out ms)
  math(EXPR whole "${ms} / 1000")
  math(EXPR tenth "(${ms} % 1000) / 100")
  set(${out} "${whole}.${tenth}" PARENT_SCOPE)
endfunction()

# The milliseconds of the fillets' tries right inside each whole fillet
# (MITCAD_DRESSUP_TRIES's lines two spaces in) whose words hold `what`,
# taken together, from the standard error `err`.
function(tries_ms out err what)
  # (One list item a match: the semicolons of a try's marks taken out.)
  string(REPLACE ";" "," text "${err}")
  string(REGEX MATCHALL "dressup-tries:   [^ \n][^\n]* in [0-9]+\\.[0-9]+ s" lines "${text}")
  set(total 0)
  foreach(line IN LISTS lines)
    string(FIND "${line}" "${what}" at)
    if(at GREATER -1 AND line MATCHES " in ([0-9]+)\\.([0-9][0-9][0-9]) s$")
      set(whole "${CMAKE_MATCH_1}")
      string(REGEX REPLACE "^0+([0-9])" "\\1" part "${CMAKE_MATCH_2}")
      math(EXPR total "${total} + ${whole} * 1000 + ${part}")
    endif()
  endforeach()
  set(${out} "${total}" PARENT_SCOPE)
endfunction()

# Runs `mitcad-cli run <ARGN>` with the timing traces of slow-steps.cmake and
# --timings (none of them changes a result), its standard error and output
# in WORK/steps-<name>.log. Sets run_status, run_output, run_tail (the end of
# its standard error, for a failure's message) and run_log in the caller's
# scope. A run that succeeds prints its wall-clock time, its features'
# evaluations taken together (their count and the slowest) and its slow
# features, fillet tries and script steps (mitcad#4916), and adds its time to
# the global property fillet_wrapped_runs.
function(timed_run name)
  mitcad_slow_steps_env(traced)
  set(log "${WORK}/steps-${name}.log")
  string(TIMESTAMP began "%s%f" UTC)
  execute_process(COMMAND ${traced} "${CLI}" run ${ARGN} --timings
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  string(TIMESTAMP ended "%s%f" UTC)
  math(EXPR ms "(${ended} - ${began}) / 1000")
  file(WRITE "${log}" "${err}\n${out}")
  mitcad_log_tail(tail "${err}")
  set(run_status "${status}" PARENT_SCOPE)
  set(run_output "${out}" PARENT_SCOPE)
  set(run_tail "${tail}" PARENT_SCOPE)
  set(run_log "${log}" PARENT_SCOPE)
  if(NOT status EQUAL 0)
    return()
  endif()
  # The features' evaluations (MITCAD_LOG_TIMING's "Timing evaluate <uid>
  # <name>: <ms> ms" lines): the open's recompute of every feature, the
  # preview's Fillet.
  string(REGEX MATCHALL "Timing evaluate [^\n]*: [0-9]+(\\.[0-9]+)? ms" evaluations "${err}")
  set(count 0)
  set(total 0)
  set(slowest_ms -1)
  set(slowest "")
  foreach(line IN LISTS evaluations)
    if(line MATCHES "^Timing evaluate (.+): ([0-9]+)(\\.[0-9]+)? ms$")
      math(EXPR count "${count} + 1")
      math(EXPR total "${total} + ${CMAKE_MATCH_2}")
      if(CMAKE_MATCH_2 GREATER slowest_ms)
        set(slowest_ms "${CMAKE_MATCH_2}")
        set(slowest "${CMAKE_MATCH_1}")
      endif()
    endif()
  endforeach()
  seconds_of(wall "${ms}")
  seconds_of(evaluated "${total}")
  set(said "${name}: ${wall} s of the wall clock, its features evaluated in ${evaluated} s (${count} evaluations")
  if(count GREATER 0)
    seconds_of(slowest_s "${slowest_ms}")
    string(APPEND said ", the slowest ${slowest} in ${slowest_s} s")
  endif()
  string(APPEND said ")")
  # Where the fillets' time went: the kernel's roundings (each fillet's
  # ways), putting the walked faces on their surfaces and the result's
  # joins, removal of pieces and check (mitcad#4916).
  tries_ms(ways_ms "${err}" " fillet's way: ")
  tries_ms(surfaces_ms "${err}" " fillet's faces put on their surfaces: ")
  tries_ms(results_ms "${err}" " fillet's result: ")
  seconds_of(ways_s "${ways_ms}")
  seconds_of(surfaces_s "${surfaces_ms}")
  seconds_of(results_s "${results_ms}")
  string(APPEND said "; its fillets: the kernel's ways ${ways_s} s, faces put on their surfaces ${surfaces_s} s, "
                     "results ${results_s} s")
  say("time ${said}")
  if(out MATCHES "(Result store: [^\n]*)")
    say("${name}: ${CMAKE_MATCH_1}")
  endif()
  mitcad_slow_steps("fillet wrapped text reported: ${name}" "${log}")
  set_property(GLOBAL APPEND PROPERTY fillet_wrapped_runs "${name}=${ms}")
  set_property(GLOBAL APPEND PROPERTY fillet_wrapped_ways "${ways_ms}")
  set_property(GLOBAL APPEND PROPERTY fillet_wrapped_surfaces "${surfaces_ms}")
  set_property(GLOBAL APPEND PROPERTY fillet_wrapped_results "${results_ms}")
endfunction()

# The steps of the script file `path`, without the array's brackets.
function(steps_of out path)
  file(READ "${path}" text)
  string(REGEX REPLACE "^[ \t\r\n]*\\[" "" text "${text}")
  string(REGEX REPLACE "\\][ \t\r\n]*$" "" text "${text}")
  set(${out} "${text}" PARENT_SCOPE)
endfunction()

# Rounds the letters of a design in one opening: each letter's script
# (`prefix`<letter>.json) on the design as reported, the one before taken
# back, then all of them one after another
# (opened-design/`prefix`together.json); the saved design opened again with
# the reopen script, both runs timed (timed_run). The first opening keeps its
# results in a store, which it writes before the letters' script; the second
# takes them from there and evaluates the Fillets the letters added, `added`,
# and no other (mitcad#6576). With MITCAD_FILLET_WRAPPED_BODIES naming a
# folder (a run to look into a failure, mitcad#3885), the design's body is
# written there first; a rounding that fails writes it into WORK.
function(round_letters design prefix reopen added)
  set(bodies "$ENV{MITCAD_FILLET_WRAPPED_BODIES}")
  if(NOT bodies STREQUAL "")
    file(MAKE_DIRECTORY "${bodies}")
    export_body(ok "${design}" "${bodies}/${prefix}body.brep")
    say("the body before the roundings: ${bodies}/${prefix}body.brep (written: ${ok})")
  endif()
  set(steps "")
  foreach(letter IN LISTS ARGN)
    steps_of(letter_steps "${SCRIPTS}/${prefix}${letter}.json")
    string(APPEND steps "${letter_steps},\n  {\"cmd\": \"undo\"},\n")
  endforeach()
  steps_of(together "${SCRIPTS}/opened-design/${prefix}together.json")
  string(APPEND steps "${together}")
  set(script "${WORK}/${prefix}letters.json")
  file(WRITE "${script}" "[${steps}]\n")
  set(saved "${WORK}/rounded-${prefix}letters.mitcad")
  set(store --result-store "${WORK}/${prefix}results" --persist-min-ms 0)
  timed_run("${prefix}letters" "${script}" --open "${design}" --save "${saved}" ${store})
  if(NOT run_status EQUAL 0)
    set(body "${WORK}/${prefix}body.brep")
    export_body(ok "${design}" "${body}")
    message(FATAL_ERROR "${script} failed (${run_status}); the body before the roundings: ${body} (written: ${ok})\n"
                        "${run_output}${run_tail}\n(whole log: ${run_log})")
  endif()
  list(JOIN ARGN ", " letters)
  say("ok   ${prefix}letters: ${letters}, each alone and together")
  timed_run("${reopen}" "${SCRIPTS}/${reopen}.json" --open "${saved}" ${store})
  if(NOT run_status EQUAL 0)
    message(FATAL_ERROR "${reopen} failed (${run_status}):\n${run_output}${run_tail}\n(whole log: ${run_log})")
  endif()
  # The Fillets the reopened design evaluated (MITCAD_LOG_TIMING's lines; a
  # result from the store has none): the letters' own, from the saved file,
  # and none of the saved ones, whose definitions and inputs are the same.
  file(STRINGS "${run_log}" lines REGEX "^Timing evaluate F[0-9]+ Fillet[0-9]+: [0-9.]+ ms")
  set(evaluated "")
  foreach(line IN LISTS lines)
    string(REGEX REPLACE "^Timing evaluate F[0-9]+ (Fillet[0-9]+): .*$" "\\1" name "${line}")
    list(APPEND evaluated "${name}")
  endforeach()
  list(REMOVE_DUPLICATES evaluated)
  list(SORT evaluated)
  list(SORT added)
  if(NOT evaluated STREQUAL added)
    message(FATAL_ERROR "${reopen}: the reopened design evaluated the Fillets \"${evaluated}\", not \"${added}\": the "
                        "new Fillets are evaluated from the saved file and the saved ones come from the result "
                        "store of the first opening\n${run_output}\n(whole log: ${run_log})")
  endif()
  say("ok   ${reopen}: the new Fillets evaluated again, the saved ones as in the first opening")
endfunction()

# One report's design (started below).
if(DEFINED REPORT)
  if(REPORT STREQUAL "995")
    round_letters("${DESIGN}" "fillet_wrapped_text_reported_" "fillet_wrapped_text_reported_reopen"
                  "Fillet11;Fillet12;Fillet13" w t1 t2)
    say("ok   GitHub #995: the w's and both t's end faces rounded with 0.25, saved and recomputed")
  elseif(REPORT STREQUAL "1324")
    round_letters("${DESIGN}" "fillet_wrapped_text_reported_1324_" "fillet_wrapped_text_reported_1324_reopen"
                  "Fillet12;Fillet13" t1 t2)
    say("ok   report #1324: both t's end faces rounded with 0.25, saved and recomputed")
  else()
    message(FATAL_ERROR "no report ${REPORT}")
  endif()

  # The runs' time together and the slowest run (mitcad#4916).
  get_property(runs GLOBAL PROPERTY fillet_wrapped_runs)
  set(total 0)
  set(slowest_ms -1)
  set(slowest "")
  list(LENGTH runs count)
  foreach(run IN LISTS runs)
    if(run MATCHES "^(.+)=([0-9]+)$")
      math(EXPR total "${total} + ${CMAKE_MATCH_2}")
      if(CMAKE_MATCH_2 GREATER slowest_ms)
        set(slowest_ms "${CMAKE_MATCH_2}")
        set(slowest "${CMAKE_MATCH_1}")
      endif()
    endif()
  endforeach()
  if(count GREATER 0)
    seconds_of(total_s "${total}")
    seconds_of(slowest_s "${slowest_ms}")
    say("time the ${count} runs: ${total_s} s of the wall clock, the slowest ${slowest} in ${slowest_s} s")
    # Their fillets' time by step, taken together.
    foreach(step ways surfaces results)
      get_property(values GLOBAL PROPERTY fillet_wrapped_${step})
      set(sum 0)
      foreach(value IN LISTS values)
        math(EXPR sum "${sum} + ${value}")
      endforeach()
      seconds_of(${step}_s "${sum}")
    endforeach()
    say("time the ${count} runs' fillets: the kernel's ways ${ways_s} s, faces put on their surfaces "
        "${surfaces_s} s, results ${results_s} s")
  endif()
  return()
endif()

find_by_id(zip_995 "${reported}/github-995" "*.zip" "${archive_995}")
find_by_id(zip_1324 "${reported}/cloud-1324" "*.zip" "${archive_1324}")
if(zip_995 STREQUAL "" AND zip_1324 STREQUAL "")
  message(STATUS "fillet wrapped text reported: skipped (no archive ${archive_995} in ${reported}/github-995, "
                 "no archive ${archive_1324} in ${reported}/cloud-1324)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

# Each design in a process of its own, side by side (mitcad#6576).
set(commands "")
set(reports "")
foreach(report 995 1324)
  if(report STREQUAL "995")
    set(folder "github-995")
  else()
    set(folder "cloud-1324")
  endif()
  if(zip_${report} STREQUAL "")
    message(STATUS "fillet wrapped text reported: report #${report}'s letters left out (no archive "
                   "${archive_${report}} in ${reported}/${folder})")
  else()
    unpacked_design(design "${zip_${report}}" "${folder}" "${design_${report}}")
    list(APPEND commands COMMAND "${CMAKE_COMMAND}" "-DCLI=${CLI}" "-DSCRIPTS=${SCRIPTS}" "-DWORK=${WORK}"
                                 "-DREPORT=${report}" "-DDESIGN=${design}" -P "${CMAKE_CURRENT_LIST_FILE}")
    list(APPEND reports "${report}")
  endif()
endforeach()
string(TIMESTAMP began "%s%f" UTC)
execute_process(${commands} RESULTS_VARIABLE statuses)
string(TIMESTAMP ended "%s%f" UTC)
math(EXPR ms "(${ended} - ${began}) / 1000")
seconds_of(wall "${ms}")
list(JOIN reports ", #" which)
message(STATUS "time the designs of the reports #${which} side by side: ${wall} s of the wall clock")
foreach(status IN LISTS statuses)
  if(NOT status STREQUAL "0")
    message(FATAL_ERROR "a report's letters failed (of the reports #${which}: ${statuses}); its message is above")
  endif()
endforeach()
