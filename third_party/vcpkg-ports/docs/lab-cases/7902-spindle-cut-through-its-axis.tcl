# SPDX-License-Identifier: MIT
# 7902-spindle-cut-through-its-axis (mitcad#7902): the body of
# 4316-shell-rounded-outside-whole-mirrored-body with its spindle, sharp, 4 out and in. The
# bottom's plane has the spindle's axis in it: port patch 7902 takes that section from the
# spindle's meridian. The volume with more digits, and the widest edge and vertex: 8.7 and
# 1.2 without port patch 7991, under 0.0001 with it.
pload MODELING
set R 32.0
set W 17.449568045995118
set H 26.823731563826204
set C10 -53.69267318488112
set R10 85.69267318488112
set C3 -37.850021881593904
set JY -49.373383634607485
set JZ 16.34662454175742
set PI [expr {acos(-1.0)}]
proc profile {name ylow} {
  global R W H
  set mW [expr {-$W}]
  foreach command [list \
      [list vertex v0 $mW $ylow 0] [list vertex v1 $W $ylow 0] [list vertex v2 $W $H 0] [list vertex v3 $mW $H 0] \
      [list vertex vm 0 $R 0] \
      [list edge l01 v0 v1] [list edge l12 v1 v2] [list circle ca 0 0 0 0 0 1 1 0 0 $R] \
      [list trim ta ca [expr {atan2($H, $W)}] [expr {acos(-1.0) - atan2($H, $W)}]] [list mkedge a23 ta v2 v3] \
      [list edge l30 v3 v0] [list wire w l01 l12 a23 l30] [list mkplane $name w]] {
    uplevel #0 $command
  }
}
proc body {spindle} {
  global W C10 C3 PI JY JZ R10
  set alpha [expr {asin(-$JY / $R10) * 180.0 / $PI}]
  set beta [expr {180.0 - atan2($JZ, $JY - $C3) * 180.0 / $PI}]
  profile f0 0
  uplevel #0 {revol pa f0 0 0 0 1 0 0 90; tcopy f0 s1; trotate s1 0 0 0 1 0 0 90}
  uplevel #0 [list revol pb s1 0 0 $C10 1 0 0 $alpha]
  uplevel #0 {bop pa pb; bopfuse ab}
  if {$spindle} {
    profile f0n 12
    uplevel #0 {tcopy f0n s2; trotate s2 0 0 0 1 0 0 90}
    uplevel #0 [list trotate s2 0 0 $C10 1 0 0 $alpha]
    uplevel #0 [list revol pc s2 0 $C3 0 1 0 0 $beta]
    uplevel #0 {bop ab pc; bopfuse abc}
  } else {
    uplevel #0 {copy ab abc}
  }
  uplevel #0 {box low -100 -100 -100 200 200 100; bop abc low; bopcut q0; unifysamedom q q0}
  uplevel #0 [list box hs $W -200 -200 200 400 400]
  uplevel #0 [list trotate hs $W 0 0 0 1 0 -15]
  uplevel #0 {bop q hs; bopcut k1; unifysamedom kq k1}
  uplevel #0 [list box hs2 [expr {-$W - 200}] -200 -200 200 400 400]
  uplevel #0 [list trotate hs2 [expr {-$W}] 0 0 0 1 0 15]
  uplevel #0 {bop kq hs2; bopcut k2; unifysamedom kept k2}
  uplevel #0 {vertex rv0 0 0 0; vertex rv1 0 30 0; vertex rv2 0 0 30; edge rl01 rv0 rv1}
  uplevel #0 {circle rc 0 0 0 1 0 0 0 1 0 30}
  uplevel #0 [list trim rt rc 0 [expr {$PI / 2.0}]]
  uplevel #0 {mkedge ra12 rt rv1 rv2; edge rl20 rv2 rv0; wire rw rl01 ra12 rl20; mkplane rdisc rw}
  uplevel #0 {revol rev rdisc 0 0 0 0 0 -1 360; bop kept rev; bopfuse joined0; unifysamedom whole joined0}
}
foreach spindle {1} {
  if {[catch {body $spindle} err]} { puts "RESULT full s$spindle body error $err"; continue }
  set bottom {}
  foreach f [explode whole f] {
    set b [bounding $f]
    if {abs([lindex $b 5]) < 1e-3 && abs([lindex $b 2]) < 1e-3} { lappend bottom $f }
  }
  puts "RESULT full s$spindle body [format %.1f [lindex [vprops whole] 2]] faces [llength [explode whole f]] valid [string match {*seems to be valid*} [checkshape whole]] bottom [llength $bottom]"

  foreach {join t} {i -4 i 4} {
    set label "full s$spindle [expr {$join eq "i" ? "sharp" : "rounded"}]_$t"
    offsetparameter 1e-6 p $join
    offsetload whole $t {*}$bottom
    if {[catch {offsetperform r} err] || ![isdraw r]} {
      puts "RESULT $label none"
      continue
    }
    set chk [checkshape r]
    regexp {Mass\s*:\s*(\S+)} [vprops r 1e-6 -full] all mass
    regexp {Edge\s*:\s*Min\s*\S+\s*Max\s*(\S+)} [maxtolerance r] all edge
    regexp {Vertex\s*:\s*Min\s*\S+\s*Max\s*(\S+)} [maxtolerance r] all vertex
    puts "RESULT $label volume [format %.4f $mass] widest edge [format %.1e $edge] vertex [format %.1e $vertex]"
    puts "RESULT $label [format %.1f [lindex [vprops r] 2]] valid [string match {*seems to be valid*} $chk]"
    unset r
  }
}
