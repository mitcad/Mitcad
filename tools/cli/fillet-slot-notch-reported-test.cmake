# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The inside roundings of the floor of GitHub #799's slot (mitcad#2697; never
# committed): the archive in `github-799/` under MITCAD_MITCAD_REPORTED,
# found by its content id (the first 8 hex digits of its SHA-256), the design
# in it by its own, unpacked into WORK and opened by mitcad-cli run with each
# case's script, tests/fillet_slot_notch_reported_<case>.json: the saved
# 5/5, the right edge at 6 and at 7, 7 on the left alone against 7 on the
# right alone, both at 7 as two features and as one, and a rounding of 16
# that does not fit (refused in words in the preview and on OK, the body
# as before the edit). The checks
# are sections across the slot and through the walls where they are only
# 5 high, so a feature that only reports success
# cannot pass. Every case runs, and each failing one is listed with the
# report of what its commands alone built, saved and opened again by
# mitcad-cli info --names (the features, their errors, the body and its face
# names), so one run shows all that differs. Skipped when the folder or
# the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P fillet-slot-notch-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fillet-slot-notch-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "c42fc7db") # the reporter's archive
set(design_id "5dbdb687") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-799")
  message(STATUS "fillet slot notch reported: skipped (MITCAD_MITCAD_REPORTED/github-799 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-799/*.zip")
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
  message(STATUS "fillet slot notch reported: skipped (no archive ${archive_id} in ${reported}/github-799)")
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

# The commands of a script alone (its previews too), without its checks: what
# the case built, for the report of a failing case.
function(commands_only script out)
  file(READ "${script}" steps)
  string(JSON count LENGTH "${steps}")
  set(kept "")
  math(EXPR last "${count} - 1")
  foreach(i RANGE ${last})
    string(JSON step GET "${steps}" ${i})
    string(JSON command ERROR_VARIABLE no_command GET "${step}" cmd)
    string(JSON preview ERROR_VARIABLE no_preview GET "${step}" preview)
    if(NOT no_command OR NOT no_preview)
      if(kept STREQUAL "")
        set(kept "${step}")
      else()
        string(APPEND kept ",\n${step}")
      endif()
    endif()
  endforeach()
  file(WRITE "${out}" "[\n${kept}\n]\n")
endfunction()

set(cases r5 r6 r7_right r7_mirror r7_both r7_one_feature too_wide)
set(failed "")
foreach(case IN LISTS cases)
  set(script "${SCRIPTS}/fillet_slot_notch_reported_${case}.json")
  execute_process(COMMAND "${CLI}" run "${script}" --open "${design}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(status EQUAL 0)
    message(STATUS "ok   ${case}")
    continue()
  endif()
  list(APPEND failed "${case}")
  message("FAIL ${case} (${status}):\n${out}${err}")
  # What the case built: the report of its commands alone, with the body's
  # face and edge names.
  commands_only("${script}" "${WORK}/${case}-commands.json")
  execute_process(COMMAND "${CLI}" run "${WORK}/${case}-commands.json" --open "${design}"
                          --save "${WORK}/${case}.mitcad"
                  RESULT_VARIABLE built OUTPUT_VARIABLE built_out ERROR_VARIABLE built_err)
  if(built EQUAL 0)
    execute_process(COMMAND "${CLI}" info "${WORK}/${case}.mitcad" --names
                    RESULT_VARIABLE built OUTPUT_VARIABLE built_out ERROR_VARIABLE built_err)
  endif()
  message("     what ${case} built (${built}):\n${built_out}${built_err}")
endforeach()
if(failed)
  list(JOIN failed ", " names)
  message(FATAL_ERROR "fillet slot notch reported: failed: ${names}")
endif()
message(STATUS "ok   the slot's roundings keep to their walls, 7 on each side with 1 straight between, without a lip")
