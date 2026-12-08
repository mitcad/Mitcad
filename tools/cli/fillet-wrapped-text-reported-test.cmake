# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Raised lettering wrapped around a cylinder, its letters' end faces rounded
# with 0.25 one by one, on two reported designs (never committed), under
# MITCAD_MITCAD_REPORTED:
#
# GitHub #995 (mitcad#2992): its archive in `github-995/`, found by its
# content id (the first 8 hex digits of its SHA-256), the design in it by its
# own, unpacked into WORK. A rod of diameter 100 (Extrude1 F2), a text in the
# bundled font, height 15, on its side developed (Sketch2 F3), joined 5 out
# along the side's normals (Extrude2 F4), and ten saved Fillets of 0.25 (F5
# ... F14) on the end faces of the other letters. Opened by mitcad-cli run
# with each script, which previews and commits the Fillet of one letter's
# end face, Tangent Chain on, Rolling Ball corners, and saves the design
# (--save):
#   fillet_wrapped_text_reported_w.json    the w (glyph 8);
#   fillet_wrapped_text_reported_t1.json   the first t (glyph 16);
#   fillet_wrapped_text_reported_t2.json   the second t (glyph 19);
# each saved design then opened again with
# fillet_wrapped_text_reported_reopen.json.
#
# MitCad Cloud report #1324 (mitcad#3680): its design, the one `.mitcad` file
# in `cloud-1324/`, copied into WORK. The same rod and text in Droid Sans,
# height 20, Extrude2 F4, and eleven saved Fillets of 0.25 (Fillet1 to
# Fillet11, the w included):
#   fillet_wrapped_text_reported_1324_t1.json   the first t (glyph 16);
#   fillet_wrapped_text_reported_1324_t2.json   the second t (glyph 19);
# each saved design opened again with
# fillet_wrapped_text_reported_1324_reopen.json.
#
# Each rounding one closed valid body (a result the kernel finds invalid or
# open is an error of the feature), the saved fillets still without a note;
# each reopened design every feature recomputed, the new Fillet and the
# saved ones without a note. A design whose folder or file is not there is
# left out (said in the output); skipped when neither is there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P fillet-wrapped-text-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fillet-wrapped-text-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "26663669") # GitHub #995's archive
set(design_id "b76759d9") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "fillet wrapped text reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()

# Rounds each letter of a design with its script and opens the saved
# design again with the reopen script.
function(round_letters design prefix reopen)
  foreach(letter IN LISTS ARGN)
    set(script "${prefix}${letter}")
    set(saved "${WORK}/rounded-${script}.mitcad")
    execute_process(COMMAND "${CLI}" run "${SCRIPTS}/${script}.json" --open "${design}" --save "${saved}"
                    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
    if(NOT status EQUAL 0)
      message(FATAL_ERROR "${script} failed (${status}):\n${out}${err}")
    endif()
    message(STATUS "ok   ${script}")
    execute_process(COMMAND "${CLI}" run "${SCRIPTS}/${reopen}.json" --open "${saved}"
                    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
    if(NOT status EQUAL 0)
      message(FATAL_ERROR "${reopen} (${letter}) failed (${status}):\n${out}${err}")
    endif()
    message(STATUS "ok   ${reopen} (${letter})")
  endforeach()
endfunction()

# GitHub #995's archive.
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-995/*.zip")
set(archive "")
foreach(candidate IN LISTS archives)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL archive_id)
    set(archive "${candidate}")
    break()
  endif()
endforeach()
# MitCad Cloud report #1324's design.
file(GLOB designs_1324 LIST_DIRECTORIES false "${reported}/cloud-1324/*.mitcad")
list(LENGTH designs_1324 count_1324)
if(count_1324 GREATER 1)
  message(FATAL_ERROR "more than one design in ${reported}/cloud-1324: ${designs_1324}")
endif()
if(archive STREQUAL "" AND count_1324 EQUAL 0)
  message(STATUS "fillet wrapped text reported: skipped (no archive ${archive_id} in ${reported}/github-995, "
                 "no design in ${reported}/cloud-1324)")
  return()
endif()

# Unpacked and copied into WORK, so that nothing is written beside the
# reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

if(archive STREQUAL "")
  message(STATUS "fillet wrapped text reported: GitHub #995's letters left out (no archive ${archive_id} in "
                 "${reported}/github-995)")
else()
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
  round_letters("${design}" "fillet_wrapped_text_reported_" "fillet_wrapped_text_reported_reopen" w t1 t2)
  message(STATUS "ok   GitHub #995: the w's and both t's end faces rounded with 0.25, saved and recomputed")
endif()

if(count_1324 EQUAL 0)
  message(STATUS "fillet wrapped text reported: report #1324's letters left out (no design in "
                 "${reported}/cloud-1324)")
else()
  file(COPY "${designs_1324}" DESTINATION "${WORK}/cloud-1324")
  get_filename_component(name "${designs_1324}" NAME)
  round_letters("${WORK}/cloud-1324/${name}" "fillet_wrapped_text_reported_1324_"
                "fillet_wrapped_text_reported_1324_reopen" t1 t2)
  message(STATUS "ok   report #1324: both t's end faces rounded with 0.25, saved and recomputed")
endif()
