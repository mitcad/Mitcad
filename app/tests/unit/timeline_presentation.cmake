# SPDX-License-Identifier: MIT
# The timeline's History list (mitcad#2427): the bodies a History row's light
# bulb shows and hides (DocumentSnapshot::bodiesByFeature). The snapshot comes
# with tests/unit/document_snapshot.cmake. A click on a row holds the list's
# place (mitcad#7652): the timeline's own widget, whose sources come with
# timeline_mount_sets.cmake's.
target_sources(test_app PRIVATE tests/timeline_presentation.cpp)
