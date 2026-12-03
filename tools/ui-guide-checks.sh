#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The checks of the guide's outlines and callout that the toolbar guide
# tests share (tools/ui-guide-toolbar-test.sh on Linux,
# tools/ui-macos-guide-toolbar-test.sh on macOS), over the run's log.

# guide_covers <log> <step> <place regex>: "ok ..." when the first outline
# the step logged in the top window's coordinates ("Guide: step <step>
# outline at x,y wxh") holds the centre of the place logged last before it
# ("... at cx,cy", the same coordinates). The lines' words come from
# split($0) rather than $NF: mawk (the cluster nodes' awk, 1.3.4 20260129)
# keeps the previous line's NF after a split() of a field, so $(NF - 1)
# read the wrong word there (mitcad#2887).
guide_covers() {
  awk -v step="$2" -v place="$3" '
    $0 ~ place { n = split($0, w, " "); split(w[n], c, ","); cx = c[1]; cy = c[2] }
    index($0, "Guide: step " step " outline at ") == 1 && !found {
      found = 1
      n = split($0, w, " ")
      split(w[n - 1], p, ","); split(w[n], s, "x")
      ok = cx != "" && cx + 0 >= p[1] + 0 && cx + 0 <= p[1] + s[1] && cy + 0 >= p[2] + 0 && cy + 0 <= p[2] + s[2]
      print (ok ? "ok" : "no") " centre " cx "," cy " in " w[n - 1] " " w[n]
    }
    END { if (!found) print "no outline logged" }' "$1"
}

# guide_clear <log> <step>: "ok ..." when the callout the step logged last
# ("Guide: step <step> callout at x,y wxh") and its last outline ("... outline
# at x,y wxh", the same coordinates) do not overlap (mitcad#3046).
guide_clear() {
  awk -v step="$2" '
    index($0, "Guide: step " step " outline at ") == 1 { n = split($0, w, " "); o = w[n - 1] " " w[n] }
    index($0, "Guide: step " step " callout at ") == 1 { n = split($0, w, " "); c = w[n - 1] " " w[n] }
    END {
      if (o == "" || c == "") { print "no outline or callout logged: outline \"" o "\", callout \"" c "\""; exit }
      split(o, a, " "); split(a[1], op, ","); split(a[2], os, "x")
      split(c, b, " "); split(b[1], cp, ","); split(b[2], cs, "x")
      apart = cp[1] + cs[1] <= op[1] || op[1] + os[1] <= cp[1] || cp[2] + cs[2] <= op[2] || op[2] + os[2] <= cp[2]
      print (apart ? "ok" : "no") " callout " c ", outline " o
    }' "$1"
}
