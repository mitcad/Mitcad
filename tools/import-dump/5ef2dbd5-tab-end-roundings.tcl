# SPDX-License-Identifier: MIT
# 5ef2dbd5's roundings at the tab's ends (mitcad#5870), run again on the bodies the
# designs test writes while its row has the probe (MITCAD_IMPORT_DUMP=5ef2dbd5.items,
# MITCAD_IMPORT_DUMP_ITEMS=Fillet12,Fillet13; the folder is the build's
# tools/cli/5ef2dbd5.items/). The row's #38 is the trace's item 39 (Fillet12, radius 2
# along the tab's start face's bottom edge, x = -6.5 to 6.5), #39 the trace's item 40
# (Fillet13, the edges where #38's rounding meets the side tori, as a tangent chain).
# Run in the OCCT lab:
#
#   occt-lab.sh draw <worktree> <worktree>/tools/import-dump/5ef2dbd5-tab-end-roundings.tcl
#
# with `dir` below set to the dump folder. For each end of the tab (x < 0 and x > 0) it
# prints the faces each body has about #39's corner (x 5.6 to 6.7 from the middle), each
# against the file's state after #39 and against its own mirror image in the plane x = 0:
#   1. the file's states before and after #38 and #39, and the replay's;
#   2. #39 run on the file's own state before it, with the edges the file rounds
#      (at x < 0 one 7.04 mm edge in the file's state, where the replay's body has two,
#      0.354 and 6.688 mm, across the edge between two side tori; at x > 0 the file's
#      state has those two as well), at the radius the replay's own result gives;
#   3. #38 run on the file's own state before it (both ends).
# 2. and 3. also compare the whole result with the file's state after, both ways.
# A face of 1. lying on its own mirror image within 1e-4 mm says that end is built as
# the other; a face of 2. on the file's state after within 0.01 mm says that #39 run on
# the file's own state gives the file's corner, so the replay's 0.017 mm comes from the
# bodies before it. The lab's numbers of mitcad#5907 are in
# core/import/docs/f3d-rounds-4.md ("#38 and #39 of 5ef2dbd5 on the file's own states").
source [file join [file dirname [info script]] draw-helpers.tcl]
if {![info exists dir]} {
  set dir [lindex [glob -nocomplain -type d /ssdpool/dev/mitcad/wt-check-*/build/dev/tools/cli/5ef2dbd5.items] 0]
}
puts "DUMPS $dir"

# The body of `which` (item stem) holding the tab's corner: the dumped body whose box
# holds the point (-6.2, 20.0, 162.7) (the plate; the other components' bodies lie
# below z = 100).
proc tab_body {out stem which} {
  global dir
  for {set n 0} {[file exists $dir/$stem.$which.$n.bin]} {incr n} {
    D binrestore $dir/$stem.$which.$n.bin $out
    lassign [D bounding $out] x0 y0 z0 x1 y1 z1
    if {$x0 < -6.2 && $x1 > -6.2 && $y0 < 20.0 && $y1 > 20.0 && $z0 < 162.7 && $z1 > 162.7} {
      puts "BODY $out = $stem.$which.$n"
      return 1
    }
  }
  puts "BODY $out: no $stem.$which body holds the tab's corner"
  return 0
}

proc mirrored {out shape} {
  D copy $shape $out
  D tmirror $out 0 0 0 1 0 0
}

# The faces of `shape` about #39's corner at one end (sign -1 or 1), against `other`
# and against `mirror` (the shape's own mirror image).
proc corner_faces {tag shape other mirror sign} {
  set x0 [expr {$sign < 0 ? -6.7 : 5.6}]
  set x1 [expr {$sign < 0 ? -5.6 : 6.7}]
  set k 0
  foreach f [D explode $shape f] {
    incr k
    if {![box_meets $f $x0 19.5 161.9 $x1 21.0 164.2]} { continue }
    lassign [face_dev $f $other 7] mx mean cnt px py pz
    lassign [face_dev $f $mirror 7] mm
    set bx [lmap v [D bounding $f] {format %.3f $v}]
    puts [format "FACE %s %s #%d %-24s area %8.4f off %.4f at (%.3f %.3f %.3f) off-own-mirror %.4f box %s" \
      $tag [expr {$sign < 0 ? "minus" : "plus"}] $k [kind_of $f] [area_of $f] $mx $px $py $pz $mm $bx]
  }
}

# The volume to 1e-7 relative (vprops' default precision moved the dumped bodies'
# volumes by up to 0.4 mm³, more than #39 adds at a small radius).
proc volume_of {s} {
  regexp {Mass\s*:\s*([-+0-9.eE]+)} [D vprops $s 1e-7] -> m
  return $m
}

proc length_of {e} {
  regexp {Mass\s*:\s*([-+0-9.eE]+)} [D lprops $e] -> l
  return $l
}

# Every face of `a` against `b` and every face of `b` against `a` (n x n samples; 7 sees the 0.0024 mm² sliver),
# listing the faces more than 0.001 mm off, and both volumes.
proc whole_body {tag a b {n 7}} {
  foreach {dir x y} [list there $a $b back $b $a] {
    set worst 0.0
    set k 0
    foreach f [D explode $x f] {
      incr k
      lassign [face_dev $f $y $n] mx mean cnt px py pz
      if {$mx > $worst} { set worst $mx }
      if {$mx > 0.001} {
        puts [format "WHOLE %s %s #%d %-24s area %9.4f off %.4f at (%.3f %.3f %.3f) box %s" $tag $dir $k \
          [kind_of $f] [area_of $f] $mx $px $py $pz [lmap v [D bounding $f] {format %.3f $v}]]
      }
    }
    puts "RESULT worst_${tag}_$dir [format %.4f $worst] ($k faces)"
  }
  puts "RESULT volumes_$tag [format %.4f [volume_of $a]] [format %.4f [volume_of $b]]"
}

proc both_ends {tag shape other} {
  mirrored _bm $shape
  foreach sign {-1 1} { corner_faces $tag $shape $other _bm $sign }
  measures $tag $shape
}

set s39 40-Fillet13
set s38 39-Fillet12
set ok 1
foreach {name stem which} [list sb39 $s39 state-before sa39 $s39 state-after rb39 $s39 replay-before \
                                ra39 $s39 replay-after sb38 $s38 state-before sa38 $s38 state-after \
                                rb38 $s38 replay-before ra38 $s38 replay-after] {
  if {![tab_body $name $stem $which]} { set ok 0 }
}
if {!$ok} { puts "RESULT dumps_found 0"; return }
puts "RESULT dumps_found 1"

puts "== 1. the bodies as dumped, about #39's corner, against the file's state after #39"
foreach b {sb38 sa38 rb38 ra38 sb39 rb39 ra39} { both_ends $b $b sa39 }
both_ends sa39 sa39 ra39
foreach {tag b} {file sb39 replay rb39} {
  vertex_report "$tag-minus" $b -6.5 20.7732 164.0066
  vertex_report "$tag-plus" $b 6.5 20.7732 164.0066
}

puts "== #39's radius: the one whose result on the replay's body before it gives the replay's result"
set best 0
set bd 1e100
set want [volume_of ra39]
edge_at e39m rb39 -6.233 19.868 162.423
edge_at e39p rb39 6.233 19.868 162.423
foreach r {0.1 0.15 0.2 0.25 0.3 0.35 0.4 0.45 0.5 0.6 0.7 0.8 0.9 1.0} {
  if {[catch {D mitcadblend _r39 rb39 $r e39m $r e39p}]} { continue }
  set got [volume_of _r39]
  set d [expr {abs($got - $want)}]
  puts [format "RADIUS %.2f volume %.4f (the replay's result %.4f)" $r $got $want]
  if {$d < $bd} { set bd $d; set best $r }
}
puts "RESULT radius39 $best"

puts "== 2. #39 on the file's own state before it, its edges as the file's"
# The file's edges by their lengths (mitcad#5907): at x < 0 the file's state has one
# edge of 7.041 mm, at x > 0 the two the replay has at both ends (0.354 and 6.688 mm).
# (Picked by the nearest box centre, x < 0 gave a 2.2 mm edge across the chain.)
set f39 {}
foreach e [D explode sb39 e] {
  set l [length_of $e]
  lassign [D bounding $e] x0 y0 z0 x1 y1 z1
  if {$z0 < 161.9 || $z1 > 163.5 || $y0 < 19.5 || $y1 > 23.0} { continue }
  if {(abs($l - 7.041) < 0.01 && $x1 < 0) || ((abs($l - 6.6876) < 0.01 || abs($l - 0.3536) < 0.01) && $x0 > 0)} {
    puts [format "EDGE39 file's %s length %.4f box %s" $e $l [lmap v [D bounding $e] {format %.3f $v}]]
    lappend f39 $best $e
  }
}
if {[catch {D mitcadblend r39 sb39 {*}$f39} err]} {
  puts "RESULT rerun39 failed: $err"
} else {
  both_ends rerun39 r39 sa39
  whole_body rerun39 r39 sa39
}

puts "== 3. #38 on the file's own state before it (radius 2, the start face's bottom edge)"
edge_at f38 sb38 0 20.773 164.007
set vs [lmap v [D explode f38 v] {lmap c [lrange [D bounding $v] 0 2] {format %.3f $c}}]
puts "EDGE38 file's length [format %.4f [length_of f38]] from [lindex $vs 0] to [lindex $vs 1]"
if {[catch {D mitcadblend r38 sb38 2 f38} err]} {
  puts "RESULT rerun38 failed: $err"
} else {
  both_ends rerun38 r38 sa38
  whole_body rerun38 r38 sa38
  vertex_report "rerun38-minus" r38 -6.5 20.7732 164.0066
}
puts "== the file's state before #38 against the replay's (the input of both ends)"
whole_body input38 sb38 rb38 5
puts "RESULT done 1"
