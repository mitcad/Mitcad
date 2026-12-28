# SPDX-License-Identifier: MIT
# NIST's public test models in the .sldprt format, imported whole
# (mitcad#2930, mitcad#6526; tools/cli/sldprt-nist-test.cmake, one test per
# model). A model with a row named (the feature that last kept it from
# replaying) replays to its stored bodies with every timeline item
# parametric. Skipped without the models (MITCAD_SLDPRT_NIST, or sldprt-nist beside a folder of
# MITCAD_SLDPRT_CORPUS).
function(mitcad_sldprt_nist_test model row)
  add_test(NAME sldprt.nist_${model}
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DMODEL=${model}" "-DROW=${row}"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sldprt-nist"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-nist-test.cmake")
  set_tests_properties(sldprt.nist_${model} PROPERTIES
    SKIP_REGULAR_EXPRESSION "sldprt nist: skipped" TIMEOUT 600 LABELS corpus)
endfunction()
mitcad_sldprt_nist_test(ctc_02 "Draft7 +DraftFeature +parametric")
mitcad_sldprt_nist_test(ftc_07 "VarFillet1 +FilletFeature +parametric")
mitcad_sldprt_nist_test(ctc_03 "Move Face2 +MoveFaceFeature +parametric")
mitcad_sldprt_nist_test(ftc_06 "Rib1 +RibFeature +parametric")
mitcad_sldprt_nist_test(ftc_10 "Fillet2 +FilletFeature +parametric")
mitcad_sldprt_nist_test(ctc_01 "Fillet1 +FilletFeature +parametric")
mitcad_sldprt_nist_test(ctc_04 "Split Line1 +SplitFaceFeature +parametric")
mitcad_sldprt_nist_test(ctc_05 "Fillet1 +FilletFeature +parametric")
mitcad_sldprt_nist_test(ftc_08 "Fillet8 +FilletFeature +parametric")
mitcad_sldprt_nist_test(ftc_09 "Fillet1 +FilletFeature +parametric")
mitcad_sldprt_nist_test(ftc_11 "RevolveFeature +parametric")
