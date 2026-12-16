# SPDX-License-Identifier: MIT
# The reference symmetric circular pattern of an even count (mitcad#5014): a
# design of MITCAD_F3D_MODELS (never committed), found by its content id
# (the first 16 hex digits of the file's SHA-256): a 60 mm disk 5 mm thick,
# a 6 mm hole 20 mm from its centre cut through it, and the cut patterned 4
# times over 90 degrees about the Z axis, symmetric. The file's bodies after
# the pattern have the copies at -60, -30 and +30 degrees: the even count's
# extra copy is turned back against the angle, where MitCad's symmetric
# pattern puts it, so the import keeps the angle. Imported with mitcad-cli
# import-f3d, the pattern (the last item) is parametric and verified against
# the history's bodies: their centre places the copies (with the extra copy
# on the other side it would lie 0.36 mm off, the check allows 0.024 mm).
# Skipped without the design.
#
# The reference models' test f3d.models_loft cannot check this design: its
# replay without the history check cuts the one-sided hole through all
# along the sketch's normal (the flag byte 0, whose side the file does not
# settle), which removes nothing; the checked import takes the other side
# from the history.
#
# cmake -DCLI=<mitcad-cli> -P f3d-circpat-symmetric-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-circpat-symmetric-test.cmake needs -DCLI=...")
endif()

set(content_id "2364d155c9df380c")
set(bytes 51519)
set(label "symmetric circular pattern")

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
# The pattern's row: the last item, parametric and verified.
string(REGEX MATCH "\n +4 Pattern1 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES "CircularPatternFeature +parametric +-> F[0-9]+ \\(verified\\)")
  message(FATAL_ERROR "${label}: FAIL\n  the pattern: ${row}")
endif()
message("${label}: ok (${row})")
