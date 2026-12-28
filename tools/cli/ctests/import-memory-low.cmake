# SPDX-License-Identifier: MIT
# The memory guard of the imports that cannot give single items up
# (mitcad#6464): mitcad-cli runs an import in its own process, which does not
# turn the commands' guard on, and these named no guard at all: a file too
# large for the machine ended the process without a word. The memory counts
# as low at the import's second step (MITCAD_TEST_IMPORT_MEMORY_LOW_AT, the
# test's setting of core/ffi-imports/src/guarded_import.rs), on the readers'
# test files: each import says that the file needs more memory than the system
# has left and writes no report of the half it imported. FreeCAD's documents
# are in fcstd-test.cmake (cli.import_fcstd), which makes its own; the
# document an import stopped half-way leaves, Locate Missing File and
# command arrays in core.import_memory.*.
function(mitcad_import_memory_low_test name fixture)
  add_test(NAME cli.import_memory_low_${name} COMMAND mitcad-cli ${ARGN})
  set_tests_properties(cli.import_memory_low_${name} PROPERTIES
    ENVIRONMENT "MITCAD_TEST_IMPORT_MEMORY_LOW_AT=2"
    FAIL_REGULAR_EXPRESSION "Imported "
    PASS_REGULAR_EXPRESSION
    "the file could not be imported because it needs more memory than the system has left: the import was stopped at a test's limit before the system would end the process, and the design is as it was before the import")
  set_tests_properties(cli.import_memory_low_${name} PROPERTIES FIXTURES_REQUIRED ${fixture})
endfunction()
mitcad_import_memory_low_test(sldprt cli_sldprt import-sldprt "${dir_sldprt}/Block.SLDPRT")
mitcad_import_memory_low_test(iam cli_iam import-iam "${exchange}/iam/top.iam")
