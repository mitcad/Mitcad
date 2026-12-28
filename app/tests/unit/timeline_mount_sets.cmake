# SPDX-License-Identifier: MIT
# The mounts of one operation in the strip and the History list
# (mitcad#7328): the timeline's own widget, whose sources with those of the
# mounts' rows come with mount_origin_names.cmake, the snapshot's with
# document_snapshot.cmake. Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/timeline_mount_sets.cpp)
