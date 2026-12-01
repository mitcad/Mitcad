# SPDX-License-Identifier: MIT
# The documents a design refers to, imported side by side (mitcad#2449;
# the narrow test of what the whole reported package's serial comparison
# held, mitcad#2738). The synthetic package (an assembly that places a
# part once and a holder, which places the part, twice; written by
# test_exchange --write-f3d-package) is imported with four threads, its
# part and holder each in a thread of its own, and with one thread, one
# after another. Both give the same design: mitcad-cli diff finds no
# difference in components, occurrences and their placements, or features
# with their ids, names, suppression and light bulbs. In each import the
# two documents are linked, the bodies are where the assembly places them,
# the part is imported once (the holder's part is the one imported
# already, or waited for while another thread imports it) and the package's
# root is never imported for a reference.
#
# cmake -DCLI=<mitcad-cli> -DPACKAGE=<Package.f3z> -DWORK=<folder>
#       -P f3d-references-threads-test.cmake

foreach(var CLI PACKAGE WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "f3d-references-threads-test.cmake needs -D${var}=...")
  endif()
endforeach()
file(MAKE_DIRECTORY "${WORK}")

# What each import's output has: the documents linked from the package and
# the three placed bodies at the assembly's places.
set(expected
  "documents referred to: 2 linked from their files, 0 not"
  "Packaged part \\(version 2\\): linked, occurrences: 1, from [^\n]*Package\\.f3z \\(package\\)"
  "Packaged holder \\(version 1\\): linked, occurrences: 2, from [^\n]*Package\\.f3z \\(package\\)"
  "Placed bodies: 3"
  "center of mass \\[55\\.000, 5\\.000, 5\\.000\\]"
  "center of mass \\[5\\.000, 55\\.000, 25\\.000\\]"
  "center of mass \\[5\\.000, 105\\.000, 25\\.000\\]")
# The trace's line of a document's own import, and of one imported before.
set(part_imported "import: the document urn:mitcad\\.test:fs\\.file:vf\\.part\\?version=2 from ")
set(part_again "import: the document urn:mitcad\\.test:fs\\.file:vf\\.part\\?version=2 again, imported before")

# Imports the package with `threads` threads, saved as `name`.mitcad, and
# checks its output.
function(import threads name)
  set(ENV{MITCAD_IMPORT_TRACE} 1)
  execute_process(COMMAND "${CLI}" import-f3d "${PACKAGE}" --threads ${threads}
                          --save "${WORK}/${name}.mitcad" --report "${WORK}/${name}.json"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  unset(ENV{MITCAD_IMPORT_TRACE})
  set(out "${out}${err}")
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "the import with ${threads} threads failed (${status}):\n${out}")
  endif()
  foreach(pattern ${expected})
    if(NOT out MATCHES "${pattern}")
      message(FATAL_ERROR "the import with ${threads} threads: no '${pattern}' in:\n${out}")
    endif()
  endforeach()
  string(REGEX MATCHALL "${part_imported}" imported "${out}")
  string(REGEX MATCHALL "${part_again}" again "${out}")
  list(LENGTH imported imported)
  list(LENGTH again again)
  if(NOT imported EQUAL 1 OR NOT again EQUAL 1)
    message(FATAL_ERROR "the import with ${threads} threads imported the part ${imported} times "
                        "and took it as imported before ${again} times (1 and 1 expected):\n${out}")
  endif()
  if(out MATCHES "from [^\n]*!0a5e3b10\\)" OR out MATCHES "refers back")
    message(FATAL_ERROR "the import with ${threads} threads imported the package's root for a "
                        "reference or refused a document as referring back:\n${out}")
  endif()
endfunction()

import(4 threaded)
import(1 serial)

# The two designs are the same.
execute_process(COMMAND "${CLI}" diff "${WORK}/serial.mitcad" "${WORK}/threaded.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0 OR NOT out MATCHES "\nNo differences\n$")
  message(FATAL_ERROR "the import with four threads differs from the one with one (${status}):\n${out}${err}")
endif()
