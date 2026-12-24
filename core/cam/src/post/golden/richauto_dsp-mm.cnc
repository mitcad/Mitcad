(WARNING: MitCad CAM is highly experimental.)
(Treat this machine code with caution. Check every toolpath)
(in a simulator, then run it first without stock, at a low)
(feed, with a hand on the emergency stop, before cutting.)
(Bracket)
(T1 6 mm flat end mill, D6 mm)
(T2 3 mm flat end mill, D3 mm)
(Set the controller's G Code Setup to read F, S, T and)
(G54, with AbsCntr Off, before running this program.)
G90 G17
G21
G54
G0 Z15
(Contour 1)
T1
G0 Z15
M03 S18000
G0 X10 Y0
G0 Z5
G1 Z-2 F300
G3 X-10 Y0 I-10 J0 F1000
G3 X10 Y0 I10 J0
G1 X20
G0 Z15
(Drill)
M05
T2
G0 Z15
M03 S10000
M08
G0 X5 Y5
G0 Z2
G1 Z-5 F200
G0 Z15
M05
M09
M30
