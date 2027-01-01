# SPDX-License-Identifier: MIT
# A rounding wider than the face beside its edge whose far edge goes on
# tangentially into a round face (GitHub #560, mitcad#2208): the ball
# takes the narrow face away and rolls on over the round face, with and
# without a cut corner it ends on, and after another fillet; one valid
# solid without a note, the volume added exact.
# A ring that narrows to nothing on an elbow (mitcad#7347): built at the reported
# radius, refused in words and without a crash at one no ball fits. That refusal is
# nearly all of the test's time: each try is timed, so that a log says which one grew.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_narrow_face_tangent_beyond.cpp)
add_test(NAME geometry.fillet_narrow_face_tangent_beyond COMMAND test_geometry_fillet_f_n fillet_narrow_face_tangent_beyond)
set_tests_properties(geometry.fillet_narrow_face_tangent_beyond PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_DRESSUP_TRIES=1")
