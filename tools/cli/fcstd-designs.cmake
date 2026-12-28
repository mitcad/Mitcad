# SPDX-License-Identifier: MIT
# Single FreeCAD documents checked one by one (mitcad#997): each found by
# its content id (the first 8 hex digits of its SHA-256) under the folders
# of MITCAD_FCSTD_CORPUS (a path list, like PATH) and the folders beside
# them (their parent folders, where reported documents are kept apart from
# the reference models), imported with mitcad-cli import-fcstd. Per
# document: no fallback, and the volume of the last feature checked (the
# Body's tip: all the Body's solids together) within the bounds given,
# FreeCAD's stored volume within 1e-6 of it relative; and, where they are
# listed (`outcomes`), the outcomes of the objects a report was about, read
# from the same import's report. No object and no feature of the history may
# fall back to FreeCAD's stored shape: a document known to fall back is
# listed by its id in the lab queue of the MITCAD_FCSTD_CORPUS folders and
# skipped (lab-queue.cmake, mitcad#2739; the fourth field that allowed
# fallbacks is gone). A document listed by its id alone is checked by the
# outcomes of its listed objects only.
#
# Skipped when none of the documents is found.
#
#   cmake -DCLI=<mitcad-cli> -DWORK=<dir> -P fcstd-designs.cmake

cmake_minimum_required(VERSION 3.24)

# <id>|<least volume, mm3>|<greatest volume, mm3>, or <id> alone
set(designs
    # A sleeve padded as two halves 4 mm apart (two solids), a threaded
    # hole drilled into one half, a hole through both from a binder's
    # sketch, a cog padded just clear of the other half (a third solid)
    # and patterned round (26 cogs), and a chamfer on both halves: FreeCAD's
    # Body is 28 solids. The hole and the chamfer replay on the several
    # bodies, the pad keeps the cog apart (mitcad#997). FreeCAD's volume
    # 9378129.820 mm3.
    "f74d1d69|9378120.441|9378139.198"
    # A segment of four Bodies (FreeCAD 26.3): holes at chosen circles and
    # points of their sketches, pockets of chosen faces of a sketch
    # (InternalFace), a tapered pipe tap hole and a counterbored hole at a
    # pad's far circles (mitcad#1195). The last feature, the manifold's
    # pocket: FreeCAD's volume 237034.404 mm3.
    "bb41188f|237034.167|237034.641"
    # A reported assembly of 58 bodies in 32 components (FreeCAD 1.1):
    # clones of Bodies (linked copies placed by an expression), a threaded
    # hole at a face's circles mirrored, sketches on binders of features'
    # faces, Fixed, Slider and Cylindrical joints (mitcad#1557). In the lab
    # queue (mitcad#2739): one base feature falls back without a parametric
    # counterpart, a Body starting from a union of scripted profiles. The
    # last feature, a revolution: FreeCAD's volume 2460698.195 mm3.
    "c903cbb0|2460695.735|2460700.656"
    # A reported assembly (FreeCAD 1.1) with three sketches on geometry of
    # features before them (mitcad#998); two scripted objects in it have no
    # parametric counterpart.
    "7a8cd05b"
)

# "<content id> <object> <outcome>" each: the outcome of a sketch or a
# feature of a document above (`parametric`, `partial`, ...).
set(outcomes
    # mitcad#1195 (FreeCAD 26.3): a hole at chosen circles of its sketch,
    # one at chosen points, pockets of chosen faces of a sketch
    # (InternalFace), a hole at a pad's far circles (fixed places), a tapered
    # tap hole without its cosmetic thread, and a sketch whose external
    # geometry's link FreeCAD lost (kept fixed in place).
    "bb41188f Hole parametric"
    "bb41188f Hole001 parametric"
    "bb41188f Pocket006 parametric"
    "bb41188f Pocket007 parametric"
    "bb41188f Hole002 partial"
    "bb41188f Hole003 partial"
    "bb41188f Sketch011 partial"
    # mitcad#998: external geometry that is the intersection of another
    # sketch's curves with the sketch's plane, of a binder's edges with it,
    # and a face of an earlier feature that later features of its body split
    # (projected as it was before them).
    "7a8cd05b Sketch001 parametric"
    "7a8cd05b Sketch002 parametric"
    "7a8cd05b Sketch018 parametric"
)

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fcstd-designs.cmake needs -D${var}=...")
  endif()
endforeach()

# The corpus folders and their parents.
set(corpus "$ENV{MITCAD_FCSTD_CORPUS}")
if(NOT CMAKE_HOST_WIN32)
  string(REPLACE ":" ";" corpus "${corpus}")
endif()
set(folders "")
foreach(dir IN LISTS corpus)
  if(IS_DIRECTORY "${dir}")
    get_filename_component(parent "${dir}" DIRECTORY)
    list(APPEND folders "${parent}")
  endif()
endforeach()
list(REMOVE_DUPLICATES folders)
if(NOT folders)
  message("FreeCAD designs: skipped (MITCAD_FCSTD_CORPUS names no folder)")
  return()
endif()

# The documents that fall back wait in the lab queue, not checked
# (mitcad#2739).
include("${CMAKE_CURRENT_LIST_DIR}/lab-queue.cmake")
lab_queue_read(queued ${corpus})
set(wanted "")
set(left_out "")
set(checked "")
foreach(design IN LISTS designs)
  string(REPLACE "|" ";" fields "${design}")
  list(GET fields 0 id)
  list(FIND queued "${id}" at)
  if(at GREATER -1)
    list(APPEND left_out "${id}")
    continue()
  endif()
  list(APPEND wanted "${id}")
  list(APPEND checked "${design}")
endforeach()
set(designs "${checked}")
lab_queue_line("FreeCAD designs" ${left_out})
if(NOT wanted)
  message("FreeCAD designs: no document to check")
  return()
endif()
set(found_ids "")
foreach(folder IN LISTS folders)
  file(GLOB_RECURSE files "${folder}/*.FCStd" "${folder}/*.fcstd")
  list(SORT files)
  foreach(f IN LISTS files)
    # (A name with a semicolon falls apart in the list: not looked at.)
    if(NOT EXISTS "${f}" OR IS_DIRECTORY "${f}")
      continue()
    endif()
    file(SHA256 "${f}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    list(FIND wanted "${id}" at)
    list(FIND found_ids "${id}" seen)
    if(at GREATER -1 AND seen EQUAL -1)
      list(APPEND found_ids "${id}")
      set(path_${id} "${f}")
    endif()
  endforeach()
endforeach()
if(NOT found_ids)
  message("FreeCAD designs: skipped (none of ${wanted} under ${folders})")
  return()
endif()

file(MAKE_DIRECTORY "${WORK}")
set(failed "")
foreach(design IN LISTS designs)
  string(REPLACE "|" ";" fields "${design}")
  list(GET fields 0 id)
  list(LENGTH fields outcomes_only)
  if(outcomes_only GREATER 1)
    set(outcomes_only OFF)
    list(GET fields 1 least)
    list(GET fields 2 greatest)
  endif()
  list(FIND found_ids "${id}" at)
  if(at EQUAL -1)
    message("not found ${id}")
    continue()
  endif()
  set(report "${WORK}/${id}.json")
  execute_process(COMMAND "${CLI}" import-fcstd "${path_${id}}" --report "${report}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  string(REGEX MATCH "[0-9]+ objects: [0-9]+ bodies[^\n]*" summary "${out}")
  set(problems "")
  if(NOT status EQUAL 0)
    string(APPEND problems "\n    the import failed (${status}): ${err}")
  elseif(NOT outcomes_only AND (NOT summary MATCHES ", 0 fallback,"
         OR (out MATCHES "fallbacks by group:" AND NOT out MATCHES
             "fallbacks by group: 0 missing in MitCad, 0 without a parametric counterpart, 0 other")))
    # Fully parametric: no object and no feature falls back.
    string(REGEX MATCHALL "\n  feature [^\n]*: fallback[^\n]*\n    note: [^\n]*" fallbacks "${out}")
    string(REPLACE ";" "" fallbacks "${fallbacks}")
    string(REPLACE "\n  feature" "\n    feature" fallbacks "${fallbacks}")
    string(APPEND problems "\n    falls back (not in the lab queue):${fallbacks}")
  endif()
  # The last feature checked: its volume, all the Body's solids.
  set(volume "")
  if(EXISTS "${report}")
    file(READ "${report}" json)
    string(JSON count ERROR_VARIABLE none LENGTH "${json}" features)
    if(NOT none AND count GREATER 0)
      math(EXPR last "${count} - 1")
      foreach(i RANGE ${last} 0 -1)
        string(JSON volume ERROR_VARIABLE none GET "${json}" features ${i} check volume)
        if(NOT none)
          string(JSON object GET "${json}" features ${i} object)
          break()
        endif()
        set(volume "")
      endforeach()
    endif()
  endif()
  if(volume STREQUAL "")
    string(APPEND problems "\n    no feature was checked")
  elseif(NOT outcomes_only AND (volume LESS least OR volume GREATER greatest))
    string(APPEND problems "\n    ${object}: volume ${volume} mm3, not within ${least} to ${greatest}")
  endif()
  # The outcomes of its listed objects, from the same report.
  foreach(line IN LISTS outcomes)
    if(NOT EXISTS "${report}" OR NOT line MATCHES "^${id} ([^ ]+) ([^ ]+)$")
      continue()
    endif()
    set(reported "${CMAKE_MATCH_1}")
    set(want "${CMAKE_MATCH_2}")
    set(outcome "")
    set(notes "")
    foreach(group IN ITEMS sketches features)
      string(JSON count ERROR_VARIABLE none LENGTH "${json}" "${group}")
      if(none OR count EQUAL 0)
        continue()
      endif()
      math(EXPR last "${count} - 1")
      foreach(i RANGE ${last})
        string(JSON name GET "${json}" "${group}" ${i} object)
        if(name STREQUAL reported)
          string(JSON outcome GET "${json}" "${group}" ${i} outcome)
          string(JSON notes ERROR_VARIABLE no_notes GET "${json}" "${group}" ${i} notes)
          string(JSON dropped ERROR_VARIABLE no_dropped GET "${json}" "${group}" ${i} dropped)
          if(NOT no_dropped)
            string(APPEND notes " ${dropped}")
          endif()
          break()
        endif()
      endforeach()
      if(outcome)
        break()
      endif()
    endforeach()
    if(outcome STREQUAL want)
      message("ok     ${id} ${reported}: ${outcome}")
    else()
      string(APPEND problems "\n    ${reported}: ${outcome}, not ${want}: ${notes}")
    endif()
  endforeach()
  if(problems)
    message("FAILED ${id}: ${summary}${problems}")
    list(APPEND failed "${id}")
  else()
    message("ok     ${id}: ${summary}; ${object}: volume ${volume} mm3")
  endif()
endforeach()
if(failed)
  message(FATAL_ERROR "failed: ${failed}")
endif()
