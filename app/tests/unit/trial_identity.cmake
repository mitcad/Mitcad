# SPDX-License-Identifier: MIT
# A trial package's identity file (mitcad#5973) read as a build with the
# CMake option MITCAD_TRIAL_IDENTITY and as one without it, whatever this
# build's option. Programs of their own: the identity is set once for a
# process, in the core too.
foreach(mitcad_trial_build IN ITEMS on off)
  add_executable(test_trial_identity_${mitcad_trial_build} tests/trial_identity.cpp framework/TrialIdentityFile.cpp
    framework/TrialIdentityFile.hpp framework/TrialIdentity.hpp)
  target_include_directories(test_trial_identity_${mitcad_trial_build} PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}")
  # As a release build: the tests' stand-in service is refused.
  target_compile_definitions(test_trial_identity_${mitcad_trial_build} PRIVATE MITCAD_UPDATE_TEST_HOOKS=0)
  target_link_libraries(test_trial_identity_${mitcad_trial_build} PRIVATE Qt6::Core mitcad_ffi mitcad_warnings)
  add_test(NAME app.trial_identity_${mitcad_trial_build} COMMAND test_trial_identity_${mitcad_trial_build})
  set_tests_properties(app.trial_identity_${mitcad_trial_build} PROPERTIES TIMEOUT 60
    ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endforeach()
target_compile_definitions(test_trial_identity_on PRIVATE MITCAD_TRIAL_IDENTITY=1)
target_compile_definitions(test_trial_identity_off PRIVATE MITCAD_TRIAL_IDENTITY=0)
