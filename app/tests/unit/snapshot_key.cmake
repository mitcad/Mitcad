# SPDX-License-Identifier: MIT
# The snapshot's key from the answers' own text (mitcad#6624,
# browser/SnapshotKey.hpp), and its slow queries named on a UI test driver's
# step (framework/StepTimings.hpp): from a model's answers, plain Qt.
target_sources(test_app PRIVATE tests/snapshot_key.cpp browser/SnapshotKey.hpp browser/DocumentSnapshot.cpp
               browser/DocumentSnapshot.hpp framework/StepTimings.hpp framework/QueryAnswer.hpp)
