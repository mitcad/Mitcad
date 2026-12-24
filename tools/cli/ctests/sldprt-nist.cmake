# SPDX-License-Identifier: MIT
# NIST's public test models in the .sldprt format, imported whole
# (mitcad#2930; tools/cli/sldprt-nist-test.cmake, one test per model): the
# stored bodies of CTC 2 and FTC 7, whose fillets left them no solid, are
# valid solids, and CTC 3, FTC 6 and FTC 10, each once short of one feature,
# replay to their stored bodies with that feature parametric. Skipped
# without the models (MITCAD_SLDPRT_NIST, or sldprt-nist beside a folder of
# MITCAD_SLDPRT_CORPUS).
function(mitcad_sldprt_nist_test model row)
  add_test(NAME sldprt.nist_${model}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DMODEL=${model}" "-DROW=${row}"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sldprt-nist"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-nist-test.cmake")
  set_tests_properties(sldprt.nist_${model} PROPERTIES
    SKIP_REGULAR_EXPRESSION "sldprt nist: skipped" TIMEOUT 600 LABELS corpus)
endfunction()
mitcad_sldprt_nist_test(ctc_02 "")
mitcad_sldprt_nist_test(ftc_07 "")
mitcad_sldprt_nist_test(ctc_03 "Move Face2 +MoveFaceFeature +parametric")
mitcad_sldprt_nist_test(ftc_06 "Rib1 +RibFeature +parametric")
mitcad_sldprt_nist_test(ftc_10 "Fillet2 +FilletFeature +parametric")
