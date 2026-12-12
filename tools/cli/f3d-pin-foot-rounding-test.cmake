# SPDX-License-Identifier: MIT
# Pins' foot roundings whose contact circles touch the plate's outer edges
# (mitcad#4173, after mitcad#4162; port patch 4173): a design of
# MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never committed), found by its
# content id (the first 8 hex digits of its SHA-256). A pad of four
# components; on the base's top four pins of radius 2.5 stand 4.5 from two
# of the plate's outer sides less 1.8e-6, and Fillet10 (item 102) rounds
# their feet with 2: each contact circle (radius 4.5) runs 1.8e-6 past two
# outer top edges (of tolerance 1e-4 in the file, 1e-7 as the replay builds
# them). The file has one torus per pin and the top split into the main
# face and a corner piece at each pin, 8 faces more than before the item;
# the geometry kernel cut each circle into two torus pieces with slivers at
# the edges, 24 faces more (port patch 4173 keeps one blend face and splits
# the top at the touching points).
#
# Imported with mitcad-cli import-f3d: the summary as it is (109 items
# parametric, 6 skipped), Fillet10 verified against the file's history, and
# the base with the file's 441060.15 mm3 and 422 faces, Fillet10's 8 on the
# replay's 414 before it. The file has 418 there and 426 at the end: the
# raised square's four corner bands of radius 10 (0.1 high) are split in two
# in the file where a slot's end of radius 1.5 touches each of them, and
# come in whole. That and the suppressed Fillet11 (item 104), which finds no
# edge between the faces it names, are the same without the patch (438
# faces at the end then, the 414 and Fillet10's 24; mitcad#4363).
# Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-pin-foot-rounding-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-pin-foot-rounding-test.cmake needs -DCLI=...")
endif()

set(design_id "12ba73d9")
set(bytes 2128514)
set(label "f3d pin foot rounding")

# The design under the folders of MITCAD_F3D_BACKUP and MITCAD_F3D_CORPUS
# (each one folder or several separated by ':' or ';').
set(design "")
string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_BACKUP}:$ENV{MITCAD_F3D_CORPUS}")
string(REPLACE ":" ";" folders "${folders}")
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
    if(id STREQUAL design_id)
      set(design "${f}")
      break()
    endif()
  endforeach()
endforeach()
if(design STREQUAL "")
  message("${label}: skipped (no design ${design_id} in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()

execute_process(COMMAND "${CLI}" import-f3d "${design}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: mitcad-cli import-f3d exited with ${code}\n${out}")
endif()
set(failed "")
# Fillet11 (item 104) is not asked to be parametric: its edges' names find no
# edge on dev with or without port patch 4173, a decoder gap and no rounding
# of this patch's (its follow-up of mitcad#4173; mitcad#4363).
if(NOT out MATCHES "115 timeline items: 109 parametric, 0 partial, 0 fallback, 6 skipped")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
# The base: Fillet10's 8 faces on the replay's 414 (see above).
if(NOT out MATCHES "\\(F[0-9]+\\.b0\\): volume 44106(0\\.[12])[0-9]* mm3, area [0-9.]+ mm2, 422 faces")
  string(REGEX MATCH "[^\n]*\\(F[0-9]+\\.b0\\): volume 4410[^\n]*" body "${out}")
  string(APPEND failed "\n  the base: ${body}")
endif()
# C-Pattern3 (item 85) with Fillet4's roundings on its copies (mitcad#4274):
# without them it came within the history's tolerance too (twelve 2 mm
# roundings of 3 mm edges, 7e-5 of the volume) and was taken once.
string(REGEX MATCH "\n +85 [^\n]*" pattern "${out}")
string(STRIP "${pattern}" pattern)
if(NOT pattern MATCHES "C-Pattern3" OR NOT pattern MATCHES " parametric "
   OR NOT pattern MATCHES "its fillets and chamfers repeated on the copies")
  string(SUBSTRING "${pattern}" 0 400 pattern)
  string(APPEND failed "\n  C-Pattern3: ${pattern}")
endif()
string(REGEX MATCH "\n +102 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES "Fillet10" OR NOT row MATCHES " parametric +-> F[0-9]+ in [^\n]*\\(verified\\)")
  string(APPEND failed "\n  Fillet10: ${row}")
endif()
if(NOT failed STREQUAL "")
  # What explains it: the items that are not parametric (the occurrences
  # aside, which build nothing), the base's items from Fillet10 on, and the
  # replay's own words on the bodies.
  string(REGEX MATCHALL "\n +[0-9]+ [^\n]*(skipped|fallback|partial) [^\n]*" odd "${out}")
  foreach(r IN LISTS odd)
    string(STRIP "${r}" r)
    if(NOT r MATCHES "Occurrence")
      string(SUBSTRING "${r}" 0 400 r)
      string(APPEND failed "\n  not parametric: ${r}")
    endif()
  endforeach()
  string(REGEX MATCHALL "\n +1[01][0-9] [^\n]* in base [^\n]*" late "${out}")
  foreach(r IN LISTS late)
    string(STRIP "${r}" r)
    string(SUBSTRING "${r}" 0 400 r)
    string(APPEND failed "\n  the base's item: ${r}")
  endforeach()
  string(REGEX MATCH "\n  replay: [^\n]*" replay "${out}")
  string(REGEX MATCH "the final bodies differ[^\n]*" bodies "${out}")
  string(APPEND failed "${replay}\n  ${bodies}")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${row})")
