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
# other letters. Opened by mitcad-cli run with each script, which previews
# and commits the Fillet of one letter's end face, Tangent Chain on, Rolling
# Ball corners, and saves the design (--save):
#   fillet_wrapped_text_reported_w.json    the w (glyph 8);
#   fillet_wrapped_text_reported_t1.json   the first t (glyph 16);
#   fillet_wrapped_text_reported_t2.json   the second t (glyph 19);
# each saved design then opened again with
# fillet_wrapped_text_reported_reopen.json.
#
# MitCad Cloud report #1324 (mitcad#3680, mitcad#3885): its archive in
# `cloud-1324/`. The same rod and text in Droid Sans, height 20, Extrude2
# F4, and eleven saved Fillets of 0.25 (Fillet1 to Fillet11, the w
# included):
#   fillet_wrapped_text_reported_1324_t1.json   the first t (glyph 16);
#   fillet_wrapped_text_reported_1324_t2.json   the second t (glyph 19);
# each saved design opened again with
# fillet_wrapped_text_reported_1324_reopen.json.
#
# Each rounding one closed valid body (a result the kernel finds invalid or
# open is an error of the feature), the saved fillets still without a note;
# each reopened design every feature recomputed, the new Fillet and the
# saved ones without a note. A design whose archive is not there is left
# out (said in the output); skipped when neither is there.
#
# The time goes into recomputing the designs: each run's open evaluates every
# feature (about 10 s of a release build's work per open on the build
# machine, the first Fillet the costliest), a letter's run adds its Fillet's
# preview (1-2 s, the commit reuses it). The reopen scripts ask for no
# Recompute All of their own: the open already evaluates every feature of
# the loaded design, and the second recompute doubled each reopen
# (mitcad#4854, about a third of the test's time). Port patch 4821's search
# of three roundings meeting past their ends asked the curves' extrema of
# every two stripes on a letter's end face once for every third stripe, in
# every Fillet: it doubled the test's time until it compared the contacts'
# boxes first and asked each pair once (mitcad#4916).
#
# Where the time goes (mitcad#4916): each of the ten runs has the timing
# traces of slow-steps.cmake and run's --timings, its standard error and
# output in WORK/steps-<script>.log (the reopens' steps-<reopen>-<letter>.log),
# and prints its wall-clock time, how long its features' evaluations took
# together (their count, the slowest) and its features, fillet tries and
# script steps of 1 s or more; at the end the ten runs' total and the
# slowest run. Every run, the bundle checks' included, so names the run
# and the feature that take the time, with no run of its own to measure it.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P fillet-wrapped-text-reported-test.cmake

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
  message(STATUS "time ${said})")
  mitcad_slow_steps("fillet wrapped text reported: ${name}" "${log}")
  set_property(GLOBAL APPEND PROPERTY fillet_wrapped_runs "${name}=${ms}")
endfunction()

# Rounds each letter of a design with its script and opens the saved
# design again with the reopen script, each run timed (timed_run). With
# MITCAD_FILLET_WRAPPED_BODIES naming a folder (a run to look into a
# failure, mitcad#3885), the design's body is written there first; a
# rounding that fails writes it into WORK.
function(round_letters design prefix reopen)
  set(bodies "$ENV{MITCAD_FILLET_WRAPPED_BODIES}")
  if(NOT bodies STREQUAL "")
    file(MAKE_DIRECTORY "${bodies}")
    export_body(ok "${design}" "${bodies}/${prefix}body.brep")
    message(STATUS "the body before the roundings: ${bodies}/${prefix}body.brep (written: ${ok})")
  endif()
  foreach(letter IN LISTS ARGN)
    set(script "${prefix}${letter}")
    set(saved "${WORK}/rounded-${script}.mitcad")
    timed_run("${script}" "${SCRIPTS}/${script}.json" --open "${design}" --save "${saved}")
    if(NOT run_status EQUAL 0)
      set(body "${WORK}/${script}-body.brep")
      export_body(ok "${design}" "${body}")
      message(FATAL_ERROR "${script} failed (${run_status}); the body before the rounding: ${body} (written: ${ok})\n"
                          "${run_output}${run_tail}\n(whole log: ${run_log})")
    endif()
    message(STATUS "ok   ${script}")
    timed_run("${reopen}-${letter}" "${SCRIPTS}/${reopen}.json" --open "${saved}")
    if(NOT run_status EQUAL 0)
      message(FATAL_ERROR "${reopen} (${letter}) failed (${run_status}):\n${run_output}${run_tail}\n"
                          "(whole log: ${run_log})")
    endif()
    message(STATUS "ok   ${reopen} (${letter})")
  endforeach()
endfunction()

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

if(zip_995 STREQUAL "")
  message(STATUS "fillet wrapped text reported: GitHub #995's letters left out (no archive ${archive_995} in "
                 "${reported}/github-995)")
else()
  unpacked_design(design "${zip_995}" "github-995" "${design_995}")
  round_letters("${design}" "fillet_wrapped_text_reported_" "fillet_wrapped_text_reported_reopen" w t1 t2)
  message(STATUS "ok   GitHub #995: the w's and both t's end faces rounded with 0.25, saved and recomputed")
endif()

if(zip_1324 STREQUAL "")
  message(STATUS "fillet wrapped text reported: report #1324's letters left out (no archive ${archive_1324} in "
                 "${reported}/cloud-1324)")
else()
  unpacked_design(design "${zip_1324}" "cloud-1324" "${design_1324}")
  round_letters("${design}" "fillet_wrapped_text_reported_1324_" "fillet_wrapped_text_reported_1324_reopen" t1 t2)
  message(STATUS "ok   report #1324: both t's end faces rounded with 0.25, saved and recomputed")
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
  message(STATUS "time the ${count} runs: ${total_s} s of the wall clock, the slowest ${slowest} in ${slowest_s} s")
endif()
