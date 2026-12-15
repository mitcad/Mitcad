# SPDX-License-Identifier: MIT
# Roundings along channels whose ends pass through slots in thin walls
# (mitcad#4960, after mitcad#4910 and mitcad#4978): a design of
# MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never committed) in two versions
# that import alike, the first found taken, by content id (the first 8 hex
# digits of its SHA-256).
#
# Mirror3 (item 128) mirrors two extrusions as features; since the copies
# go in timeline order (mitcad#4910) it matches the file's state within
# 4e-6 mm, so the file's body is no longer brought in, and the replay first
# deviates from the file at Fillet34 (item 137).
#
# Fillet34 rounds four concave edges of 69 mm along two channels (radius 9;
# the channels 19 wide). Each channel ends at a wall 1 mm thick with a slot
# 7 mm wide through it, right in front of the rounding balls' centres. In
# the file the roundings run on past the channel's end: through the slot
# and the end wall's top (whose faces beside the slot lose their tops down
# to the roundings, 0.51 mm below the floor) and round the rib's end as a
# torus of 9 by 9. OCCT's fillet ends them against the end wall: 4797.3 mm3
# of change against the file's 4914.8 (-2.4 %), the file's faces at the
# rib's ends up to 0.655 mm off. Fillet44 (radius 10, on the file's body
# after Fillet34) makes the same run on at the channels' other ends; OCCT
# fails it (the rounding wider than the face beside it, which it would take
# away), and its one-edge definition does not finish in the item's time.
# Both fall back until the rounding can run on past a channel's end
# (mitcad#5026).
#
# cmake -DCLI=<mitcad-cli> -P f3d-floor-loop-roundings-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-floor-loop-roundings-test.cmake needs -DCLI=...")
endif()

set(label "f3d floor loop roundings")
# Each version's content id and its size in bytes.
set(designs "de7b8b9d:6695350" "a9e82a9a:6264862")

string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_BACKUP}:$ENV{MITCAD_F3D_CORPUS}")
string(REPLACE ":" ";" folders "${folders}")
set(design "")
foreach(entry IN LISTS designs)
  string(REPLACE ":" ";" entry "${entry}")
  list(GET entry 0 wanted)
  list(GET entry 1 bytes)
  foreach(folder IN LISTS folders)
    if(NOT IS_DIRECTORY "${folder}" OR NOT design STREQUAL "")
      continue()
    endif()
    file(GLOB_RECURSE files LIST_DIRECTORIES false "${folder}/*.f3d")
    list(SORT files)
    foreach(f IN LISTS files)
      file(SIZE "${f}" size)
      # (Only files of the design's size are hashed.)
      if(NOT size EQUAL bytes)
        continue()
      endif()
      file(SHA256 "${f}" sum)
      string(SUBSTRING "${sum}" 0 8 id)
      if(id STREQUAL wanted)
        set(design "${f}")
        set(design_id "${id}")
        break()
      endif()
    endforeach()
  endforeach()
endforeach()
if(design STREQUAL "")
  message("${label}: skipped (neither de7b8b9d nor a9e82a9a in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()

execute_process(COMMAND "${CLI}" import-f3d "${design}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: mitcad-cli import-f3d of ${design_id} exited with ${code}\n${out}")
endif()
set(failed "")
if(NOT out MATCHES "199 timeline items: 190 parametric, 0 partial, 2 fallback, 7 skipped")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
if(NOT out MATCHES "The replay first deviates from the file at timeline item 137\\.")
  string(REGEX MATCH "\n  replay: [^\n]*" replay "${out}")
  string(APPEND failed "\n  the first deviation:${replay}")
endif()
# Mirror3: the features' mirror, verified (the file's body not brought in).
string(REGEX MATCH "\n +128 [^\n]*" mirror "${out}")
string(STRIP "${mirror}" mirror)
if(NOT mirror MATCHES "Mirror3" OR NOT mirror MATCHES " parametric +-> F[0-9]+ \\(verified\\)")
  string(SUBSTRING "${mirror}" 0 400 mirror)
  string(APPEND failed "\n  Mirror3: ${mirror}")
endif()
# Fillet34 and Fillet44: the file's stored bodies until the rounding runs on
# past a channel's end (mitcad#5026); parametric is better, and this test is
# to be changed with it. The fallback's cause text is not checked: it depends
# on the item's time share ("fillet failed", or "no definition gave the
# file's result" when the definitions were cut short).
foreach(row_item "137:Fillet34" "191:Fillet44")
  string(REPLACE ":" ";" row_item "${row_item}")
  list(GET row_item 0 index)
  list(GET row_item 1 feature)
  string(REGEX MATCH "\n +${index} [^\n]*" row "${out}")
  string(STRIP "${row}" row)
  if(NOT row MATCHES "${feature} " OR NOT row MATCHES " fallback +-> F[0-9]+: ")
    string(SUBSTRING "${row}" 0 400 row)
    string(APPEND failed "\n  ${feature}: ${row}")
  endif()
endforeach()
if(NOT failed STREQUAL "")
  # What explains it: the items that are not parametric (the occurrences
  # and inserts aside, which build nothing).
  string(REGEX MATCHALL "\n +[0-9]+ [^\n]*(skipped|fallback|partial) [^\n]*" odd "${out}")
  foreach(r IN LISTS odd)
    string(STRIP "${r}" r)
    if(NOT r MATCHES "Occurrence|ComponentInsert")
      string(SUBSTRING "${r}" 0 400 r)
      string(APPEND failed "\n  not parametric: ${r}")
    endif()
  endforeach()
  message(FATAL_ERROR "${label}: FAIL (${design_id})${failed}")
endif()
message("${label}: ok (${design_id}: ${mirror})")
