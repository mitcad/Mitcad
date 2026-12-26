# SPDX-License-Identifier: MIT
# A hole up to a construction plane (mitcad#3960): a reference model of
# MITCAD_F3D_MODELS (never committed), found by its content id (the first 16
# hex digits of the file's SHA-256): a 60 x 40 x 20 mm block, a construction
# plane 5 mm above XY, and an 8 mm simple hole with a 118 degree drill point
# from the block's top down to that plane. Imported with mitcad-cli
# import-f3d, every item comes in parametric with its inputs read, the
# replay matches the file's bodies, and the block keeps the file's volume:
# the hole's cylinder ends at the plane (15 mm deep), its drill point beyond
# it (48000 - 753.98 - 40.27 mm3). Before, the hole's extent was not read
# and the hole fell back to the stored bodies. Skipped without the design.
#
# cmake -DCLI=<mitcad-cli> -P f3d-hole-to-object-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-hole-to-object-test.cmake needs -DCLI=...")
endif()

set(content_id "aee8f1492e511eb5")
set(bytes 52268)
set(items 4)
set(inputs 3)
set(volume "47205\\.7")
set(label "hole to object")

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
if(NOT out MATCHES "${items} timeline items: ${items} parametric, 0 partial, 0 fallback, 0 skipped; replay matches")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
if(NOT out MATCHES "modeling inputs: ${inputs} read, 0 inferred, 0 unknown")
  string(REGEX MATCH "modeling inputs:[^\n]*" found "${out}")
  string(APPEND failed "\n  the inputs: ${found}")
endif()
# The hole's row: the last item, parametric and verified.
math(EXPR last "${items} - 1")
string(REGEX MATCH "\n +${last} [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES " parametric +-> F[0-9]+ \\(verified\\)")
  string(APPEND failed "\n  the hole: ${row}")
endif()
# The plane's own name, which the file keeps in the plane's object, not its
# default name Plane1 (mitcad#3976; f3d-construction-names-test.cmake has
# the axes and points).
string(REGEX MATCH "\n +2 [^\n]*" plane "${out}")
string(STRIP "${plane}" plane)
if(NOT plane MATCHES "^2 Plane5 +ConstructionPlane ")
  string(APPEND failed "\n  item 2 is not Plane5 (ConstructionPlane): ${plane}")
endif()
if(NOT out MATCHES "\\(F[0-9]+\\.b0\\): volume ${volume}[0-9]* mm3")
  string(REGEX MATCH "[^\n]*\\(F[0-9]+\\.b0\\): volume[^\n]*" body "${out}")
  string(APPEND failed "\n  the block: ${body}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${row})")
