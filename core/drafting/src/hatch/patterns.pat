; SPDX-License-Identifier: MIT
; MitCad's built-in hatch patterns (mitcad#4746), in millimetres. Written
; for MitCad from the standards' descriptions of the section linings and
; of ISO 128's line elements (dash 12, long dash 24, short dash 6, dot
; 0.5, gaps 3 and 18, for a line 1 mm wide); no other program's file.
; Each pattern: "*NAME, description", then one line per family of
; parallel lines, "angle, x, y, dx, dy, dashes" (hatch/pat.rs).
;
; Section linings of the standard names.
*ANSI31, General section lining, iron, brick and stone
45, 0,0, 0,3.175
*ANSI32, Steel
45, 0,0, 0,9.525
45, 2.245064,0, 0,9.525
*ANSI33, Bronze, brass and copper
45, 0,0, 0,6.35
45, 4.490128,0, 0,6.35, 3.175,-1.5875
*ANSI34, Plastic and rubber
45, 0,0, 0,19.05
45, 2.245064,0, 0,19.05
45, 4.490128,0, 0,19.05
45, 6.735192,0, 0,19.05
*ANSI35, Fire brick and refractory material
45, 0,0, 0,6.35
45, 4.490128,0, 0,6.35, 7.9375,-1.5875,0,-1.5875
*ANSI36, Marble, slate and glass
45, 0,0, 5.55625,3.175, 7.9375,-1.5875,0,-1.5875
*ANSI37, Lead, zinc, magnesium and electrical insulation
45, 0,0, 0,3.175
135, 0,0, 0,3.175
*ANSI38, Aluminum
45, 0,0, 0,3.175
135, 0,0, 6.35,3.175, 7.9375,-4.7625
;
; ISO 128 line types as hatch patterns, lines 5 apart, for a line 1 mm
; wide (W100).
*ISO02W100, Dashed line
0, 0,0, 0,5, 12,-3
*ISO03W100, Dashed spaced line
0, 0,0, 0,5, 12,-18
*ISO04W100, Long dashed dotted line
0, 0,0, 0,5, 24,-3,0.5,-3
*ISO05W100, Long dashed double dotted line
0, 0,0, 0,5, 24,-3,0.5,-3,0.5,-3
*ISO06W100, Long dashed triplicate dotted line
0, 0,0, 0,5, 24,-3,0.5,-3,0.5,-3,0.5,-3
*ISO07W100, Dotted line
0, 0,0, 0,5, 0.5,-3
*ISO08W100, Long dashed short dashed line
0, 0,0, 0,5, 24,-3,6,-3
*ISO09W100, Long dashed double short dashed line
0, 0,0, 0,5, 24,-3,6,-3,6,-3
*ISO10W100, Dashed dotted line
0, 0,0, 0,5, 12,-3,0.5,-3
*ISO11W100, Double dashed dotted line
0, 0,0, 0,5, 12,-3,12,-3,0.5,-3
*ISO12W100, Dashed double dotted line
0, 0,0, 0,5, 12,-3,0.5,-3,0.5,-3
*ISO13W100, Double dashed double dotted line
0, 0,0, 0,5, 12,-3,12,-3,0.5,-3,0.5,-3
*ISO14W100, Dashed triplicate dotted line
0, 0,0, 0,5, 12,-3,0.5,-3,0.5,-3,0.5,-3
*ISO15W100, Double dashed triplicate dotted line
0, 0,0, 0,5, 12,-3,12,-3,0.5,-3,0.5,-3,0.5,-3
;
; Plain patterns.
*LINE, Parallel horizontal lines
0, 0,0, 0,3.175
*NET, Horizontal and vertical grid
0, 0,0, 0,3.175
90, 0,0, 0,3.175
*NET3, Lines at 0, 60 and 120 degrees
0, 0,0, 0,3.175
60, 0,0, 0,3.175
120, 0,0, 0,3.175
*DASH, Dashed lines
0, 0,0, 3.175,3.175, 3.175,-3.175
*DOTS, A field of dots
0, 0,0, 0.79375,1.5875, 0,-1.5875
*SQUARE, Small squares
0, 0,0, 0,3.175, 3.175,-3.175
90, 0,0, 0,3.175, 3.175,-3.175
*BRICK, Brick courses
0, 0,0, 0,6.35
90, 0,0, 6.35,6.35, 6.35,-6.35
*CROSS, A field of small crosses
0, 0,0, 6.35,6.35, 3.175,-9.525
90, 1.5875,-1.5875, 6.35,-6.35, 3.175,-9.525
