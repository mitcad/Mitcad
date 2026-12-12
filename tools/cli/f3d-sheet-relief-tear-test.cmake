# SPDX-License-Identifier: MIT
# The reference edge flange with the rule's tear bend relief (mitcad#4446):
# a design of MITCAD_F3D_MODELS (never committed), found by its content id
# (the first 16 hex digits of the file's SHA-256): a 100 x 80 plate (an
# L-shaped notch at one corner) 2.5 mm thick with one Flange of 20 mm,
# Inside, on the 50 mm edge that ends at the notch's inner corner. The
# file's tear removes no material: the flange ends the rule's relief width
# (a thickness) short of the corner, a tear 0.01 mm wide beside its end,
# the material up to the corner flat. MitCad's Tear bend relief (`slit`)
# at a concave corner does the same with its 0.00001 mm slit. Imported with
# mitcad-cli import-f3d, every item comes in parametric, the flange is
# verified against the file's history, the body has the stored volume
# 19386.87 mm3 (plus the 0.125 mm3 of the file's wider tear) and the
# file's 20 faces, and the replay matches. Skipped without the design.
#
# cmake -DCLI=<mitcad-cli> -P f3d-sheet-relief-tear-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-sheet-relief-tear-test.cmake needs -DCLI=...")
endif()

set(content_id "cd2ef23dd95bba6e")
set(models "$ENV{MITCAD_F3D_MODELS}")
set(files "")
if(NOT models STREQUAL "" AND IS_DIRECTORY "${models}")
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${models}/*.f3d")
endif()
set(design "")
foreach(file IN LISTS files)
  file(SIZE "${file}" size)
  # (The design is 95095 bytes: only files of that size are hashed.)
  if(NOT size EQUAL 95095)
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
  message("sheet relief tear: skipped (MITCAD_F3D_MODELS has not the design)")
  return()
endif()

execute_process(COMMAND "${CLI}" import-f3d "${design}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "sheet relief tear: mitcad-cli import-f3d exited with ${code}\n${out}")
endif()
set(failed "")
if(NOT out MATCHES "3 timeline items: 3 parametric, 0 partial, 0 fallback, 0 skipped; replay matches")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
string(REGEX MATCH "\n +2 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES " parametric +-> F[0-9]+ \\(verified\\)")
  string(APPEND failed "\n  the flange: ${row}")
endif()
if(NOT out MATCHES "\\(sheet_flange\\): ok")
  string(APPEND failed "\n  no Flange in the timeline")
endif()
# The rule's tear is not reported as cut as a rectangular relief.
if(out MATCHES "tear bend relief is cut as a rectangular one")
  string(APPEND failed "\n  the rule's tear is still an inferred rectangular relief")
endif()
if(NOT out MATCHES "volume 19386\\.99[0-9]* mm3, area 16514\\.0[0-9]* mm2, 20 faces")
  string(REGEX MATCH "[^\n]*\\(F[0-9]+\\.b0\\): volume[^\n]*" body "${out}")
  string(APPEND failed "\n  the body: ${body}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "sheet relief tear: FAIL${failed}")
endif()
message("sheet relief tear: ok (${row})")
