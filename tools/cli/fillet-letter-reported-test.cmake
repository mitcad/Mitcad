# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The Fillet preview of the reported capital A (GitHub #1066, mitcad#3031,
# mitcad#3066, mitcad#3479) on the reported design (never committed): its
# archive in `github-1066/` under MITCAD_MITCAD_REPORTED, found by its
# content id (the first 8 hex digits of its SHA-256), the design in it by
# its own, unpacked into WORK. Opened by mitcad-cli run with each script, in
# WORK:
#   fillet_letter_reported_fits.json     the A's top rounded with 0.2 mm,
#                                        which fits: built;
#   fillet_letter_reported_radius.json   the same with 0.25 mm, the radius
#                                        of the reported preview (the Fillet
#                                        panel's remembered radius, from the
#                                        report's log): refused in words,
#                                        or (since port patch 4141,
#                                        mitcad#4141) built by the kernel's
#                                        own rounding at that size, valid
#                                        and meshed whole; never a stand-in
#                                        result (see "radius" below);
#   fillet_letter_reported_default.json  the same with the default 2 mm:
#                                        refused in words, no stand-in
#                                        result;
#   neighbours.json (written here)       the top of the A's neighbouring
#                                        letter, the B (its holes and
#                                        bowls), and the top of the plain I
#                                        (a rectangle) each rounded with
#                                        0.2 mm: each previewed as the
#                                        Fillet panel does (a preview whose
#                                        status is not ok fails the
#                                        script), then built.
# The B's and the I's bodies are found by their top faces' names
# (mitcad-cli info --names), not by their order.
# The 0.25 mm rounding is also previewed as the Fillet panel previews it
# (mitcad-cli run --preview): its answer is the refusal where the build was
# refused, ok where it was built.
# The wall time of each opening, rounding and export is printed.
# Each letter that was rounded is meshed as the view meshes it, as a whole
# and face by face (test_probe_face_meshing, each stopped after 10 s): the
# body valid, its meshing ended in both of the view's tiers, and no face
# whose triangulation did not end (the preview had waited for a Cancel for
# 78 s; the view now gives such a face up after 5 s, which must not be
# needed). The probe's output is printed, so that a failure shows the face.
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DPROBE=<test_probe_face_meshing> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder>
#       -P fillet-letter-reported-test.cmake

foreach(var CLI PROBE SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fillet-letter-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "fa742572") # the reporter's archive
set(design_id "50017455") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "fillet letter reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1066/*.zip")
set(archive "")
foreach(candidate IN LISTS archives)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL archive_id)
    set(archive "${candidate}")
    break()
  endif()
endforeach()
if(archive STREQUAL "")
  message(STATUS "fillet letter reported: skipped (no archive ${archive_id} in ${reported}/github-1066)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/unpacked")
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/unpacked/*.mitcad")
set(design "")
foreach(candidate IN LISTS designs)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL design_id)
    set(design "${candidate}")
    break()
  endif()
endforeach()
if(design STREQUAL "")
  message(FATAL_ERROR "the archive ${archive_id} holds no design ${design_id}")
endif()

# A rounded letter written as BRep (`brep`), meshed by the probe.
function(probe_letter case brep)
  if(NOT EXISTS "${WORK}/${brep}")
    message(FATAL_ERROR "${case}: the letter was not written to ${brep}")
  endif()
  file(MAKE_DIRECTORY "${WORK}/faces-${case}")
  execute_process(COMMAND "${PROBE}" "${WORK}/${brep}" --seconds 10 --dump "${WORK}/faces-${case}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err TIMEOUT 900)
  message(STATUS "${case}: the view's meshing of the rounded letter:\n${out}${err}")
  set(probe_letter_out "${out}" PARENT_SCOPE)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "${case}: the probe failed (${status})")
  endif()
  if(NOT out MATCHES "valid yes")
    message(FATAL_ERROR "${case}: the rounded letter is not a valid solid")
  endif()
  foreach(tier IN ITEMS "preview tier" "final tier")
    if(NOT out MATCHES "body ${tier}: done")
      message(FATAL_ERROR "${case}: the view's ${tier} meshing of the rounded letter did not end")
    endif()
  endforeach()
  if(out MATCHES "abandoned [1-9]" OR out MATCHES "overdue [1-9]")
    message(FATAL_ERROR "${case}: a face of the rounded letter was not triangulated in time")
  endif()
endfunction()

# The design opened and rounded with the script at `script` (a path), in
# `out_var` the output, in `round_letter_err` the error output; the wall
# time of the opening, the rounding and the export (what the preview waits
# for before its meshing) printed. Further arguments go to mitcad-cli run.
function(round_letter case script out_var)
  string(TIMESTAMP start "%s%f")
  execute_process(COMMAND "${CLI}" run "${script}" --open "${design}" ${ARGN}
                  WORKING_DIRECTORY "${WORK}" RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  string(TIMESTAMP end "%s%f")
  math(EXPR ms "(${end} - ${start}) / 1000")
  message(STATUS "${case}: opened, rounded and written in ${ms} ms")
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "${case} failed (${status}):\n${out}${err}")
  endif()
  set(${out_var} "${out}" PARENT_SCOPE)
  set(round_letter_err "${err}" PARENT_SCOPE)
endfunction()

# A radius the rounding refuses: refused in words, with no result standing
# in for it (mitcad#3479: the refusal ends the operation; no smaller
# retry, ring or other way round a failure builds something else).
function(refused case script)
  round_letter(${case} "${SCRIPTS}/${script}" out)
  string(REGEX MATCH "F3 [^\n]*\\(fillet\\): [^\n]*" line "${out}")
  if(line STREQUAL "")
    message(FATAL_ERROR "${case}: no line of the fillet in the report:\n${out}")
  endif()
  if(NOT line MATCHES "\\(fillet\\): error: ")
    message(FATAL_ERROR "${case}: the rounding was not refused (a stand-in result, or built):\n${out}")
  endif()
  # (The report gives the failure's detail; what a person reads is the
  # model's message, checked for names and ids where failures are made.)
  message(STATUS "ok   ${case} (refused: ${line})")
endfunction()

# A radius that fits: built, and meshed whole. Its tries are traced and
# printed (MITCAD_DRESSUP_TRIES, MITCAD_DRESSUP_TRACE) as the reference for
# the 0.25 mm case's below: what a rounding the kernel builds at once shows.
set(ENV{MITCAD_DRESSUP_TRIES} 1)
set(ENV{MITCAD_DRESSUP_TRACE} 1)
round_letter(fits "${SCRIPTS}/fillet_letter_reported_fits.json" out)
unset(ENV{MITCAD_DRESSUP_TRIES})
unset(ENV{MITCAD_DRESSUP_TRACE})
string(REGEX MATCHALL "dressup-[a-z]+: [^\n]*" fits_trace "${round_letter_err}")
string(REPLACE ";" "\n" fits_trace_text "${fits_trace}")
message(STATUS "fits: the tries of the rounding:\n${fits_trace_text}")
probe_letter(fits letter-fits.brep)
message(STATUS "ok   fits")

# The reported preview's radius, 0.25 mm (the Fillet panel's remembered
# radius; the report's log). Without port patch 4141 the geometry kernel
# built the corner at the A's inner apex malformed, an edge with a
# tolerance of 3.8e9 mm on which the meshing did not end; such a result is
# refused (refuse_runaway_edges in geometry/src/dressup.cpp), and the
# refusal ends the operation (mitcad#3479). With the patch (mitcad#4141:
# a guide adjusted at one end keeps its extended other end; a corner's cut
# line no longer hooks back over its end) the rounding came out built
# (bundle check 725; which part does it, and whether the result was valid,
# that check did not show). Either is accepted where it is the operation
# asked for:
# - refused in words, as before; or
# - built by the kernel's own rounding at 0.25 mm: with the tries traced
#   (MITCAD_DRESSUP_TRIES, MITCAD_DRESSUP_TRACE; the trace is printed),
#   no try left by an exception (nothing failed, so none of the ways round
#   a failure ran), no try at a smaller size, no rings, no narrow faces
#   continued, no groups apart, no cut-outs, no rounding ended, carried on
#   or rolled past built; the A written is valid and its meshing ends,
#   whole and face by face (probe_letter), with more faces than the A
#   not rounded (20; rounded with 0.2 mm it has 41).
set(ENV{MITCAD_DRESSUP_TRIES} 1)
set(ENV{MITCAD_DRESSUP_TRACE} 1)
round_letter(radius "${SCRIPTS}/fillet_letter_reported_radius.json" out)
unset(ENV{MITCAD_DRESSUP_TRIES})
unset(ENV{MITCAD_DRESSUP_TRACE})
string(REGEX MATCHALL "dressup-[a-z]+: [^\n]*" radius_trace "${round_letter_err}")
string(REPLACE ";" "\n" radius_trace_text "${radius_trace}")
message(STATUS "radius: the tries of the rounding:\n${radius_trace_text}")
string(REGEX MATCH "F3 [^\n]*\\(fillet\\): [^\n]*" radius_line "${out}")
if(radius_line STREQUAL "")
  message(FATAL_ERROR "radius: no line of the fillet in the report:\n${out}")
endif()
if(radius_line MATCHES "\\(fillet\\): error: ")
  set(radius_built FALSE)
  message(STATUS "ok   radius (refused: ${radius_line})")
elseif(radius_line MATCHES "\\(fillet\\): ok")
  set(radius_built TRUE)
  if(radius_trace STREQUAL "")
    message(FATAL_ERROR "radius: built, but no tries were traced (MITCAD_DRESSUP_TRIES):\n${out}${round_letter_err}")
  endif()
  if(radius_trace_text MATCHES "dressup-tries: [^\n]*left by an exception")
    message(FATAL_ERROR "radius: built after a try failed (a way round a failure may stand in for the rounding "
                        "asked for), see the tries above:\n${out}")
  endif()
  foreach(way IN ITEMS ", scaled" " rings: returned" "past the narrow faces: returned"
                       "groups of edges apart: returned" "over the cut-outs: returned")
    if(radius_trace_text MATCHES "dressup-tries: [^\n]*${way}")
      message(FATAL_ERROR "radius: built by a way round a failure ('${way}'), not by the rounding asked "
                          "for; see the tries above:\n${out}")
    endif()
  endforeach()
  if(radius_trace_text MATCHES "dressup-tries: [^\n]*(ran past|carried on past|rolled past)[^\n]*: built")
    message(FATAL_ERROR "radius: the kernel's rounding reshaped after it was built; see the tries above:\n${out}")
  endif()
  probe_letter(radius letter-radius.brep)
  set(radius_probe "${probe_letter_out}")
  if(NOT radius_probe MATCHES "faces=([0-9]+)")
    message(FATAL_ERROR "radius: the probe gave no face count")
  endif()
  if(CMAKE_MATCH_1 LESS_EQUAL 20)
    message(FATAL_ERROR "radius: the A written has ${CMAKE_MATCH_1} faces: it was not rounded")
  endif()
  message(STATUS "ok   radius (built by the kernel's own rounding at 0.25 mm, valid, meshed whole: ${radius_line})")
else()
  message(FATAL_ERROR "radius: neither refused nor built:\n${out}")
endif()

# The default radius: refused in words.
refused(default fillet_letter_reported_default.json)

# The 0.25 mm rounding as the Fillet panel previews it: the preview's
# answer is what the build was: the refusal (status not ok, the error in
# words) where the build was refused, ok where it was built.
file(WRITE "${WORK}/nothing.json"
     "[{\"comment\": \"SPDX-License-Identifier: MIT. Nothing: the design as it was opened.\"}]\n")
file(WRITE "${WORK}/preview-radius.json"
     "{\"cmd\": \"add_feature\", \"def\": {\"type\": \"fillet\", \"body\": \"F2.b1\", \"sets\": [\n"
     "  {\"faces\": [\"F2:end(r{t9.g0.c0})\"], \"size\": {\"type\": \"constant\", \"radius\": 0.25}}]}}\n")
round_letter(preview-radius "${WORK}/nothing.json" out --preview "${WORK}/preview-radius.json"
             "${WORK}/preview-radius-answer.json")
if(NOT EXISTS "${WORK}/preview-radius-answer.json")
  message(FATAL_ERROR "preview-radius: no answer of the preview was written")
endif()
file(READ "${WORK}/preview-radius-answer.json" answer)
string(JSON preview_status ERROR_VARIABLE json_error GET "${answer}" status)
string(JSON preview_error ERROR_VARIABLE error_missing GET "${answer}" error)
if(json_error)
  message(FATAL_ERROR "preview-radius: the preview's answer has no status:\n${answer}")
endif()
if(radius_built)
  if(NOT preview_status STREQUAL "ok")
    message(FATAL_ERROR "preview-radius: the rounding was built, its preview not:\n${answer}")
  endif()
  message(STATUS "ok   preview-radius (ok, as the build)")
elseif(preview_status STREQUAL "ok" OR error_missing OR preview_error STREQUAL "" OR preview_error STREQUAL "null")
  message(FATAL_ERROR "preview-radius: the preview was not the refusal:\n${answer}")
else()
  message(STATUS "ok   preview-radius (${preview_status}: ${preview_error})")
endif()

# The body of the letter whose top face is `face`, in `out_var`: the first
# body listed with that face (`Faces of <body>: [...]`, before any edge
# named after it).
execute_process(COMMAND "${CLI}" info "${design}" --names WORKING_DIRECTORY "${WORK}"
                RESULT_VARIABLE status OUTPUT_VARIABLE names ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "mitcad-cli info --names failed (${status}):\n${names}${err}")
endif()
function(letter_body face out_var)
  string(FIND "${names}" "\"${face}\"" at)
  if(at LESS 0)
    message(FATAL_ERROR "no body of the design has the face ${face}")
  endif()
  string(SUBSTRING "${names}" 0 ${at} before)
  string(FIND "${before}" "Faces of " start REVERSE)
  if(start LESS 0)
    message(FATAL_ERROR "the face ${face} is not in a body's faces")
  endif()
  string(SUBSTRING "${before}" ${start} -1 listing)
  if(NOT listing MATCHES "^Faces of ([^: \n]+): [^\n]*$")
    message(FATAL_ERROR "the face ${face} is not in a body's faces")
  endif()
  set(${out_var} "${CMAKE_MATCH_1}" PARENT_SCOPE)
endfunction()
letter_body("F2:end(r{t9.g1.c0})" neighbour) # the B
letter_body("F2:end(r{t9.g8.c0})" plain) # the I
message(STATUS "the B is ${neighbour}, the I is ${plain}")

# The B's and the I's tops rounded with 0.2 mm: each previewed (the
# panel's preview, ok), built (ok), written and meshed whole.
function(rounding_def body face out_var)
  set(${out_var}
      "{\"type\": \"fillet\", \"body\": \"${body}\", \"sets\": [{\"faces\": [\"${face}\"], \"size\": {\"type\": \"constant\", \"radius\": 0.2}}]}"
      PARENT_SCOPE)
endfunction()
rounding_def(${neighbour} "F2:end(r{t9.g1.c0})" neighbour_def)
rounding_def(${plain} "F2:end(r{t9.g8.c0})" plain_def)
file(WRITE "${WORK}/neighbours.json"
     "[\n"
     "  {\"comment\": \"SPDX-License-Identifier: MIT. The B and the I of the reported design rounded with 0.2 mm (mitcad#3479).\"},\n"
     "  {\"preview\": {\"cmd\": \"add_feature\", \"def\": ${neighbour_def}}},\n"
     "  {\"cmd\": \"add_feature\", \"def\": ${neighbour_def}},\n"
     "  {\"expect\": {\"feature\": \"F3\", \"status\": \"ok\"}},\n"
     "  {\"preview\": {\"cmd\": \"add_feature\", \"def\": ${plain_def}}},\n"
     "  {\"cmd\": \"add_feature\", \"def\": ${plain_def}},\n"
     "  {\"expect\": {\"feature\": \"F4\", \"status\": \"ok\"}},\n"
     "  {\"cmd\": \"export\", \"path\": \"letter-neighbour.brep\", \"bodies\": [\"${neighbour}\"]},\n"
     "  {\"cmd\": \"export\", \"path\": \"letter-plain.brep\", \"bodies\": [\"${plain}\"]}\n"
     "]\n")
round_letter(neighbours "${WORK}/neighbours.json" out)
probe_letter(neighbour letter-neighbour.brep)
message(STATUS "ok   neighbour (the B previewed, built and meshed whole)")
probe_letter(plain letter-plain.brep)
message(STATUS "ok   plain (the I previewed, built and meshed whole)")
