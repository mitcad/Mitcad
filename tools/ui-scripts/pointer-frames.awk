# SPDX-License-Identifier: MIT
# The held drag of tools/ui-scripts/pointer-frames.mitcad-ui in a session's log
# (mitcad#8159): "<drag steps> <frames> <drops>". Read by
# tools/ui-pointer-frames-test.sh and tools/ui-macos-pointer-frames-test.sh.
/Timing sketch drag step: / { ++steps }
/^Dragged p[0-9]+ to / { ++drops }
/^TestDriver: pointer-frames drag: / { for (i = 2; i <= NF; ++i) if ($i == "frames,") frames = $(i - 1) }
END { print steps + 0, frames + 0, drops + 0 }
