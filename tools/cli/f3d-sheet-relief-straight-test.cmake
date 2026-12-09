# SPDX-License-Identifier: MIT
# The reference edge flange with the rule's straight bend relief of the
# default size (mitcad#3877): a design of MITCAD_F3D_MODELS (never
# committed), found by its content id (the first 16 hex digits of the
# file's SHA-256): a 100 x 80 plate (an L-shaped notch at one corner)
# 2.5 mm thick with one Flange of 20 mm, Inside, on the edge that ends at the
# notch's inner corner; its rule's straight bend relief is a thickness wide
# and half a thickness deep. Imported with mitcad-cli import-f3d, every item
# comes in parametric, the flange is verified against the file's history,
# and the relief's side in the plane of the notch's side is one face with
# it: the body has the stored 19347.933 mm3 and 16489.049 mm2 and the file's
# 18 faces, and the replay matches. Skipped without the design.
#
# cmake -DCLI=<mitcad-cli> -P f3d-sheet-relief-straight-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-sheet-relief-straight-test.cmake needs -DCLI=...")
endif()

set(content_id "d290884dc3d337e5")
set(models "$ENV{MITCAD_F3D_MODELS}")
set(files "")
if(NOT models STREQUAL "" AND IS_DIRECTORY "${models}")
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${models}/*.f3d")
endif()
set(design "")
foreach(file IN LISTS files)
  file(SIZE "${file}" size)
  # (The design is 94376 bytes: only files of that size are hashed.)
  if(NOT size EQUAL 94376)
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
  message("sheet relief straight: skipped (MITCAD_F3D_MODELS has not the design)")
  return()
endif()

execute_process(COMMAND "${CLI}" import-f3d "${design}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "sheet relief straight: mitcad-cli import-f3d exited with ${code}\n${out}")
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
if(NOT out MATCHES "volume 19347\\.93[0-9]* mm3, area 16489\\.04[0-9]* mm2, 18 faces")
  string(REGEX MATCH "[^\n]*\\(F[0-9]+\\.b0\\): volume[^\n]*" body "${out}")
  string(APPEND failed "\n  the body: ${body}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "sheet relief straight: FAIL${failed}")
endif()
message("sheet relief straight: ok (${row})")
