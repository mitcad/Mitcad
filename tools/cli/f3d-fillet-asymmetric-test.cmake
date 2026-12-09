# SPDX-License-Identifier: MIT
# The reference asymmetric fillet (mitcad#3922): two designs of
# MITCAD_F3D_MODELS (never committed), found by their content ids (the
# first 16 hex digits of the file's SHA-256): a 60 x 40 x 20 mm block whose
# top front edge (running along +x in the file) is rounded with offsets of
# 3 and 6 mm, the set flagged curvature continuous with weight 1 as the
# file stores asymmetric sets; VARIANT=plain leaves it unflipped (3 mm on
# the top, the face on the left of the edge's direction), VARIANT=flipped
# flips it (6 mm on the top). The stored rounding is the quarter ellipse
# tangent to both faces (the block less (1 - pi/4) * 3 * 6 * 60 mm3), not a
# curvature continuous section. Imported with mitcad-cli import-f3d, every
# item comes in parametric with its inputs read, the fillet verified
# against the file's history, and the body has the stored volume and its
# centre of mass on the side the offsets are on (y 20.0938 and z 9.9580
# unflipped, y 20.0905 and z 9.9547 flipped). Skipped without the design.
#
# cmake -DCLI=<mitcad-cli> -DVARIANT=plain|flipped -P f3d-fillet-asymmetric-test.cmake

if(NOT DEFINED CLI OR NOT DEFINED VARIANT)
  message(FATAL_ERROR "f3d-fillet-asymmetric-test.cmake needs -DCLI=... -DVARIANT=...")
endif()

if(VARIANT STREQUAL "plain")
  set(content_id "6f00db115dbaf16a")
  set(bytes 54535)
  set(centre "30\\.000, 20\\.09[34][0-9]*, 9\\.95[78][0-9]*")
elseif(VARIANT STREQUAL "flipped")
  set(content_id "14b51bf8a310600f")
  set(bytes 55237)
  set(centre "30\\.000, 20\\.09[01][0-9]*, 9\\.95[45][0-9]*")
else()
  message(FATAL_ERROR "f3d-fillet-asymmetric-test.cmake: VARIANT is plain or flipped")
endif()
set(label "asymmetric fillet ${VARIANT}")

set(models "$ENV{MITCAD_F3D_MODELS}")
set(files "")
if(NOT models STREQUAL "" AND IS_DIRECTORY "${models}")
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${models}/*.f3d")
endif()
set(design "")
foreach(file IN LISTS files)
  file(SIZE "${file}" size)
  # (Only files of the design's size are hashed.)
  if(NOT size EQUAL bytes)
    continue()
  endif()
  file(SHA256 "${file}" sha)
  string(SUBSTRING "${sha}" 0 16 id)
  if(id STREQUAL content_id)
    set(design "${file}")
    break()
  endif()
endforeach()
if(design STREQUAL "")
  message("${label}: skipped (MITCAD_F3D_MODELS has not the design)")
  return()
endif()

execute_process(COMMAND "${CLI}" import-f3d "${design}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: mitcad-cli import-f3d exited with ${code}\n${out}")
endif()
set(failed "")
if(NOT out MATCHES "3 timeline items: 3 parametric, 0 partial, 0 fallback, 0 skipped; replay matches")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
if(NOT out MATCHES "modeling inputs: 2 read, 0 inferred, 0 unknown")
  string(REGEX MATCH "modeling inputs:[^\n]*" inputs "${out}")
  string(APPEND failed "\n  the inputs: ${inputs}")
endif()
string(REGEX MATCH "\n +2 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES " parametric +-> F[0-9]+ \\(verified\\)")
  string(APPEND failed "\n  the fillet: ${row}")
endif()
if(NOT out MATCHES "\\(F[0-9]+\\.b0\\): volume 47768\\.2[0-9]* mm3, area [0-9.]+ mm2, 7 faces")
  string(REGEX MATCH "[^\n]*\\(F[0-9]+\\.b0\\): volume[^\n]*" body "${out}")
  string(APPEND failed "\n  the body: ${body}")
endif()
if(NOT out MATCHES "center of mass \\[${centre}\\]")
  string(REGEX MATCH "center of mass[^\n]*" mass "${out}")
  string(APPEND failed "\n  the side of the offsets: ${mass}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${row})")
