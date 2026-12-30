# MitCad's own material values and their sources

The values MitCad keeps beside the bundled material dataset (mitcad#3333,
mitcad#5713), property by property, each with the public source it was
read from: the files `core/model-leaves/data/<property>.json` (MIT), as
[Materials as JSON and CSV files](material-files.md#mitcads-own-values)
describes them. The European grades of the dataset (S355J2, 1.4301,
EN AW-6082 T6; mitcad#7235) have a file and a section of their own,
[at the end](#european-grades-mitcad7235). An entry is a dataset entry's id
(`aluminum/6061/t6`) or, for the eight built-in materials the dataset has no
entry for, the built-in material's id (`copper`, `brass`, `glass`, `water`,
`resin_standard`, `carbon_fiber`, `wood_balsa`, `wood_spruce`). The last
three (mitcad#7196) have a typical density, and the two woods the thermal
expansion and the specific heat the sources give for wood in general. Their
other values have not been looked up, and are listed as missing: a carbon
fiber laminate's depend on its layers.

Each value is as the source gives it, in the source's unit where that is
not the file's (the model converts it when it reads the file); each source
is the publisher, the document and its address as it was read (19.12.2026;
a page a site refuses to serve to automated readers was read from its copy
in the Internet Archive, whose address is given). Values of one alloy are
given to each of its tempers and conditions when the source gives one
value for the alloy; no value is taken from another alloy or material,
guessed, or computed from other values, but for the woods' [Poisson's
ratio](#poissons-ratio), an assumption. An entry no public source was
found to give a value for is listed as missing and has none. The values of
the thermal conductivities of mitcad#3333 are listed by alloy in
[material-files.md](material-files.md#thermal-conductivities) and are not
repeated here.

Conditions worth knowing:

- **Thermal expansion:** the mean over about 20 to 100 °C where the source
  gives it; the copper-nickels', the bronzes', beryllium copper's,
  brass's and glass's over about 20 to 300 °C, the only range those
  sources give; MakeItFrom's (the carbon and low-alloy steels and the
  ductile irons) without a stated range; the woods' parallel to the grain, a
  figure for wood in general.
- **Gray iron** (and so the built-in Cast Iron): its thermal expansion and
  conductivity are a figure for gray cast iron in general, the same for every
  grade. The pages of its grades that were used first give a Young's modulus
  and an elongation that no gray iron has.
- **Specific heat:** at room temperature (20 to 27 °C) or the mean over 0
  to 100 °C as the source gives it; the woods' at 12 % moisture content.
- **Maximum service temperature:** only where a source states one as such:
  the stainless steels' in air, continuous service (the intermittent limit
  is lower); the nickel alloys' and titanium's as their makers state them;
  MakeItFrom's "maximum temperature, mechanical" for the carbon and
  low-alloy steels and the ductile irons; aluminum 5083's 65 °C (above it
  the alloy can become sensitive to corrosion); plywood's 100 °C.
  Limits for one use only (pressure vessels, springs, a code approval) are
  left out.
- **Young's modulus, Poisson's ratio, yield strength, elongation** of the
  printing materials: the bulk polymer's (a material maker's data sheet or
  a reference table) unless the source is a filament maker's data sheet of
  printed specimens. The bulk yield strengths of ABS and ASA are
  left out: they are above the dataset's own tensile strengths of those
  entries. The panels' Young's modulus is the bending modulus
  along the length or face grain.
- **PLA, PETG, ABS and ASA** have both Young's moduli, along and across the
  layers, from one data sheet of printed specimens each: from two different
  plastics PLA came out stiffer across its layers than along them.
- **Nylon** has the values of polyamide 6 that has taken up moisture from
  room air (about 23 °C and 50 % humidity). Dry nylon, fresh from the
  printer or a dryer, is about three times stiffer and twice as strong.
- **PLA's yield strength** is of printed specimens. A sheet whose metric
  and imperial values disagree gave it before.
- **The built-in materials' own entries:** copper is C11000 (electrolytic
  tough pitch copper, annealed, temper OS050 for its strengths), brass
  C26000 (cartridge brass 70/30, annealed), glass soda-lime float glass,
  water liquid water at 20 °C, and the standard resin a standard
  photopolymer resin, post-cured (a resin maker's grey resin; its thermal
  expansion and conductivity are the same maker's clear standard resins',
  the grey one not being listed; the conductivity is Clear Resin V2's,
  within the 0.25 to 0.35 W/(m·K) the maker gives for unfilled resins, which
  Clear Resin V5's 0.54 is not).

Left out on purpose: water's volumetric expansion coefficient (the
property is the linear one), aluminum 2014's specific heat (its source
marks it as estimated from similar alloys), a supplier's figures for HY-80
and HY-100 whose metric and imperial values disagree, and ranges a source
gives instead of a value (ASTM A514's conductivity and maximum service
temperature, A588's conductivity).

## Thermal expansion

| Entries | Value | Source |
|---|---|---|
| `aluminum/2014/t6`, `aluminum/2014/t651` | 23 µm/(m·°C) | asm-aerospace-specificat-1 |
| `aluminum/2024/t4` | 23.2 µm/(m·°C) | asm-aerospace-specificat-2 |
| `aluminum/5052/h32` | 23.8 µm/(m·°C) | asm-aerospace-specificat-3 |
| `aluminum/5083/h116`, `aluminum/5083/h321`, `aluminum/5083/h32` | 23.8 µm/(m·°C) | asm-aerospace-specificat-4 |
| `aluminum/6061/t4`, `aluminum/6061/t6` | 23.6 µm/(m·°C) | asm-aerospace-specificat-5 |
| `aluminum/7075/t6`, `aluminum/7075/t651` | 23.6 µm/(m·°C) | asm-aerospace-specificat-6 |
| `brass` | 11.1 µin/(in·°F) | copper-development-assoc-6 |
| `carbonsteel/aisi_1020/hot`, `carbonsteel/aisi_1020/cold`, `carbonsteel/aisi_1020/stress_rel`, `carbonsteel/aisi_1020/annealed`, `carbonsteel/aisi_1020/norm` | 12 µm/(m·°C) | makeitfrom-com-1 |
| `carbonsteel/ansi_1045/hot`, `carbonsteel/ansi_1045/cold`, `carbonsteel/ansi_1045/stress_rel`, `carbonsteel/ansi_1045/annealed`, `carbonsteel/ansi_1045/norm` | 12 µm/(m·°C) | makeitfrom-com-2 |
| `carbonsteel/astm_a36/default` | 11 µm/(m·°C) | makeitfrom-com-3 |
| `castiron/astm_a159/g1800`, `castiron/astm_a159/g2500`, `castiron/astm_a159/g3000`, `castiron/astm_a159/g3500`, `castiron/astm_a159/g4000` | 10.8 µm/(m·°C) | engineering-toolbox-2 |
| `castiron/astm_a536/grade_100-70-03` | 11 µm/(m·°C) | makeitfrom-com-12 |
| `castiron/astm_a536/grade_120-90-02` | 11 µm/(m·°C) | makeitfrom-com-13 |
| `castiron/astm_a536/grade_60-40-18` | 11 µm/(m·°C) | makeitfrom-com-9 |
| `castiron/astm_a536/grade_65-45-12` | 11 µm/(m·°C) | makeitfrom-com-10 |
| `castiron/astm_a536/grade_80-55-06` | 11 µm/(m·°C) | makeitfrom-com-11 |
| `copper` | 9.4 µin/(in·°F) | copper-development-assoc-5 |
| `copper/70_30_copper-nickel/annealed`, `copper/70_30_copper-nickel/cold_worked` | 9 µin/(in·°F) | copper-development-assoc-1 |
| `copper/90_10_copper-nickel/annealed`, `copper/90_10_copper-nickel/cold_worked` | 9.5 µin/(in·°F) | copper-development-assoc-2 |
| `copper/aluminum_bronze/default` | 9 µin/(in·°F) | engineering-toolbox-1 |
| `copper/beryllium_copper/heat_treated`, `copper/beryllium_copper/precipiation_heat_treated` | 9.9 µin/(in·°F) | copper-development-assoc-3 |
| `copper/nickel_aluminum_bronze_632/annealed`, `copper/nickel_aluminum_bronze_632/quenched_hardened` | 9 µin/(in·°F) | copper-development-assoc-4 |
| `glass` | 8.3 µm/(m·°C) | pilkington-north-america-1 |
| `lowalloysteel/aisi_4130/hot`, `lowalloysteel/aisi_4130/stress_rel`, `lowalloysteel/aisi_4130/annealed`, `lowalloysteel/aisi_4130/norm` | 13 µm/(m·°C) | makeitfrom-com-14 |
| `lowalloysteel/aisi_4140/hot`, `lowalloysteel/aisi_4140/stress_rel`, `lowalloysteel/aisi_4140/annealed`, `lowalloysteel/aisi_4140/norm` | 13 µm/(m·°C) | makeitfrom-com-15 |
| `lowalloysteel/astm_a242/default` | 13 µm/(m·°C) | makeitfrom-com-16 |
| `lowalloysteel/astm_a302/grade_a` | 13 µm/(m·°C) | makeitfrom-com-17 |
| `lowalloysteel/astm_a302/grade_b` | 13 µm/(m·°C) | makeitfrom-com-18 |
| `lowalloysteel/astm_a514/tempered` | 13 µm/(m·°C) | makeitfrom-com-19 |
| `lowalloysteel/astm_a572/grade_50` | 13 µm/(m·°C) | makeitfrom-com-20 |
| `lowalloysteel/astm_a588/default` | 13 µm/(m·°C) | makeitfrom-com-21 |
| `nickelalloys/hastelloy_c-276/annealed` | 11.2 µm/(m·°C) | haynes-international-1 |
| `nickelalloys/inconel_625/grade_1`, `nickelalloys/inconel_625/grade_2` | 12.8 µm/(m·°C) | special-metals-1 |
| `nickelalloys/inconel_686/grade_1`, `nickelalloys/inconel_686/grade_2`, `nickelalloys/inconel_686/grade_3` | 11.97 µm/(m·°C) | special-metals-2 |
| `nickelalloys/inconel_718/annealed_aged`, `nickelalloys/inconel_718/heat_treated` | 7.31 µin/(in·°F) | special-metals-3 |
| `nickelalloys/inconel_725/annealed`, `nickelalloys/inconel_725/annealed_aged` | 13 µm/(m·°C) | special-metals-4 |
| `nickelalloys/monel_400/annealed`, `nickelalloys/monel_400/hot`, `nickelalloys/monel_400/cold_worked`, `nickelalloys/monel_400/stress_rel` | 14.2 µm/(m·°C) | special-metals-5 |
| `nickelalloys/monel_k-500/annealed_aged`, `nickelalloys/monel_k-500/cold_worked_aged` | 13.7 µm/(m·°C) | special-metals-6 |
| `resin_standard` | 114.1 µm/(m·°C) | formlabs-support-1 |
| `stainlesssteel/15-5ph/h900`, `stainlesssteel/15-5ph/h1025`, `stainlesssteel/15-5ph/h1150` | 6.3 µin/(in·°F) | rolled-alloys-1 |
| `stainlesssteel/17-4ph/h900`, `stainlesssteel/17-4ph/h1025`, `stainlesssteel/17-4ph/h1150` | 10.8 µm/(m·°C) | azom-4 |
| `stainlesssteel/17-7ph/th1050` | 10.1 µm/(m·°C) | cleveland-cliffs-4 |
| `stainlesssteel/a-286/default` | 16.5 µm/(m·°C) | allegheny-ludlum-1 |
| `stainlesssteel/aisi_201/default` | 15.7 µm/(m·°C) | cleveland-cliffs-1 |
| `stainlesssteel/aisi_202/default` | 17 µm/(m·°C) | aalco-1 |
| `stainlesssteel/aisi_302/default`, `stainlesssteel/aisi_304/default`, `stainlesssteel/aisi_304l/default` | 16.6 µm/(m·°C) | ati-1 |
| `stainlesssteel/aisi_316/default`, `stainlesssteel/aisi_316l/default` | 16 µm/(m·°C) | cleveland-cliffs-2 |
| `stainlesssteel/aisi_405/default` | 10.8 µm/(m·°C) | azom-1 |
| `stainlesssteel/aisi_410/annealed`, `stainlesssteel/aisi_410/tempered` | 9.9 µm/(m·°C) | cleveland-cliffs-3 |
| `stainlesssteel/aisi_430/default` | 10.4 µm/(m·°C) | azom-2 |
| `stainlesssteel/aisi_446/default` | 10.4 µm/(m·°C) | azom-3 |
| `stainlesssteel/alloy_2205/default` | 13.7 µm/(m·°C) | azom-5 |
| `stainlesssteel/ferrallium_225/default` | 11.1 µm/(m·°C) | langley-alloys-1 |
| `titanium/pure/grade_2` | 8.6 µm/(m·°C) | timet-1 |
| `titanium/ti-5-1-1-1/grade_32` | 8.7 µm/(m·°C) | timet-3 |
| `titanium/ti-5al-2_5sn/annealed` | 9.4 µm/(m·°C) | aerospace-metals-1 |
| `titanium/ti-6al-4v/grade_5`, `titanium/ti-6al-4v_eli/grade_23` | 9 µm/(m·°C) | timet-2 |
| `wood/beech`, `wood/birch`, `wood/cedar`, `wood/cherry`, `wood/douglas_fir`, `wood/eucalyptus`, `wood/maple`, `wood/oak`, `wood/pine`, `wood/teak`, `wood/walnut`, `wood_balsa`, `wood_spruce` | 3 µm/(m·°C) | engineering-toolbox-2 |

Sources:

- `aalco-1`: Aalco - Stainless Steel - Austenitic - 201~201L~202~204 datasheet, https://www.aalco.co.uk/datasheets/Stainless-Steel-201201L202204_97.ashx
- `aerospace-metals-1`: Aerospace Metals - Titanium Ti-5Al-2.5Sn Data Sheet (UNS R54520), https://www.aerospacemetals.com/wp-content/uploads/2023/07/Titanium-Ti-5Al-2.5Sn-Data-Sheet-.pdf
- `allegheny-ludlum-1`: Allegheny Ludlum - Altemp A286 Alloy Technical Data Blue Sheet (copy hosted by PPPL NCSX project), https://ncsx.pppl.gov/NCSX_Engineering/ModCoil_TF-Coil_VVSA_Fab/Jobs1451_1459_1408/003-Modular%20Coils/003-Type%20C%20Coil/C1/Bolts/al286.pdf
- `asm-aerospace-specificat-1`: ASM Aerospace Specification Metals (ASM/MatWeb data) - Aluminum 2014-T6; 2014-T651 data sheet, https://www.aerospacemetals.com/wp-content/uploads/2023/06/Aluminum-2014-T6-2014-T651.pdf
- `asm-aerospace-specificat-2`: ASM Aerospace Specification Metals (ASM/MatWeb data) - Aluminum 2024-T4; 2024-T351 data sheet, https://www.aerospacemetals.com/wp-content/uploads/2023/06/Aluminum-2024-T4-2024-T351.pdf
- `asm-aerospace-specificat-3`: ASM Aerospace Specification Metals (ASM/MatWeb data) - Aluminum 5052-H32 data sheet, https://www.aerospacemetals.com/wp-content/uploads/2023/06/Aluminum-5052-H32.pdf
- `asm-aerospace-specificat-4`: ASM Aerospace Specification Metals (ASM/MatWeb data) - Aluminum 5083-H116; 5083-H321 data sheet, https://www.aerospacemetals.com/wp-content/uploads/2023/06/Aluminum-5083-H116-5083-H321.pdf
- `asm-aerospace-specificat-5`: ASM Aerospace Specification Metals (ASM/MatWeb data) - Aluminum 6061-T6; 6061-T651 data sheet, https://www.aerospacemetals.com/wp-content/uploads/2023/06/Aluminum-6061-T6-6061-T651.pdf
- `asm-aerospace-specificat-6`: ASM Aerospace Specification Metals (ASM/MatWeb data) - Aluminum 7075-T6; 7075-T651 data sheet, https://www.aerospacemetals.com/wp-content/uploads/2023/06/Aluminum-7075-T6-7075-T651.pdf
- `ati-1`: ATI - ATI 302/ATI 304/ATI 304L/ATI 305 Technical Data Sheet, https://www.atimaterials.com/Products/Documents/datasheets/stainless-specialty-steel/austenitic/ati_302_304_304l_305_tds_en1_v1.pdf
- `azom-1`: AZoM - Stainless Steel - Grade 405 (UNS S40500), https://www.azom.com/article.aspx?ArticleID=6810
- `azom-2`: AZoM - Stainless Steel - Grade 430 (UNS S43000), https://www.azom.com/article.aspx?ArticleID=996
- `azom-3`: AZoM - Stainless Steel - Grade 446 (UNS S44600), https://www.azom.com/article.aspx?ArticleID=6817
- `azom-4`: AZoM - Stainless Steel - Grade 630 (17-4 PH), https://www.azom.com/article.aspx?ArticleID=1025
- `azom-5`: AZoM - Stainless Steel - Grade 2205 Duplex (UNS S32205), https://www.azom.com/article.aspx?ArticleID=958
- `cleveland-cliffs-1`: Cleveland-Cliffs - 201 Stainless Steel Product Data Bulletin (05/2021), https://d1io3yog0oux5.cloudfront.net/_464c1f648dd1e0c96c45d68cdce1cf31/clevelandcliffs/db/1190/10507/file/CLF_ProductData_201SS_052021.pdf
- `cleveland-cliffs-2`: Cleveland-Cliffs - 316/316L Stainless Steel Product Data Bulletin (05/2021), https://d1io3yog0oux5.cloudfront.net/_464c1f648dd1e0c96c45d68cdce1cf31/clevelandcliffs/db/1190/10513/file/CLF_ProductData_316-316LSS_052021.pdf
- `cleveland-cliffs-3`: Cleveland-Cliffs - Martensitic Stainless Steel Comparator (Types 410, 420, 440A), 05/2021, https://d1io3yog0oux5.cloudfront.net/_7ce3a04c09e74bf31ff5f89fc888db25/clevelandcliffs/db/1190/11192/file/CLF_ProductData_MartensiticStainlessSteelComparator_052021.pdf
- `cleveland-cliffs-4`: Cleveland-Cliffs - 17-7 PH Stainless Steel Product Data Bulletin (07/2024), https://www.clevelandcliffs.com/_assets/_eb15314af477616a40b17eafbaeabe27/clevelandcliffs/db/1190/10504/file/CLF_ProductData_17-7-PH+Stainless+Steel_72024.pdf
- `copper-development-assoc-1`: Copper Development Association - alloys.copper.org, C71500 data, https://alloys.copper.org/alloy/C71500
- `copper-development-assoc-2`: Copper Development Association - alloys.copper.org, C70600 data, https://alloys.copper.org/alloy/C70600
- `copper-development-assoc-3`: Copper Development Association - alloys.copper.org, C17200 data, https://alloys.copper.org/alloy/C17200
- `copper-development-assoc-4`: Copper Development Association - alloys.copper.org, C63200 data, https://alloys.copper.org/alloy/C63200
- `copper-development-assoc-5`: Copper Development Association - alloys.copper.org, C11000 data, https://alloys.copper.org/alloy/C11000
- `copper-development-assoc-6`: Copper Development Association - alloys.copper.org, C26000 data, https://alloys.copper.org/alloy/C26000
- `engineering-toolbox-1`: Engineering ToolBox - Metals - Temperature Expansion Coefficients, https://www.engineeringtoolbox.com/thermal-expansion-metals-d_859.html
- `engineering-toolbox-2`: Engineering ToolBox - Coefficients of Linear Thermal Expansion, https://www.engineeringtoolbox.com/linear-expansion-coefficients-d_95.html
- `formlabs-support-1`: Formlabs Support - Thermal properties of selected Formlabs SLA resins, https://formlabs.com/support/Thermal-properties-of-selected-Formlabs-SLA-resins/
- `haynes-international-1`: Haynes International - HASTELLOY C-276 alloy brochure, https://haynesintl.com/wp-content/uploads/2024/05/c-276.pdf
- `langley-alloys-1`: Langley Alloys - Ferralium 255 Plate Data Sheet (01/2025), https://www.langleyalloys.com/wp-content/uploads/2026/07/ferralium-255-plate-data-sheet.pdf
- `makeitfrom-com-1`: MakeItFrom.com - SAE-AISI 1020 (S20C, G10200) Carbon Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260414090143/https://www.makeitfrom.com/material-properties/SAE-AISI-1020-S20C-G10200-Carbon-Steel
- `makeitfrom-com-10`: MakeItFrom.com - ASTM Grade 65-45-12 (SAE D4512, ISO 450-10) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250815121130/https://www.makeitfrom.com/material-properties/ASTM-Grade-65-45-12-SAE-D4512-ISO-450-10-Ductile-Cast-Iron
- `makeitfrom-com-11`: MakeItFrom.com - ASTM Grade 80-55-06 (SAE D5506) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260414095850/https://www.makeitfrom.com/material-properties/ASTM-Grade-80-55-06-SAE-D5506-Ductile-Cast-Iron
- `makeitfrom-com-12`: MakeItFrom.com - ASTM Grade 100-70-03 (SAE D7003, ISO 700-2, EN-JS 1070) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260412054342/https://www.makeitfrom.com/material-properties/ASTM-Grade-100-70-03-SAE-D7003-ISO-700-2-EN-JS-1070-Ductile-Cast-Iron
- `makeitfrom-com-13`: MakeItFrom.com - ASTM Grade 120-90-02 (ISO 800-2, EN-JS 1080) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250814082112/https://www.makeitfrom.com/material-properties/ASTM-Grade-120-90-02-ISO-800-2-EN-JS-1080-Ductile-Cast-Iron
- `makeitfrom-com-14`: MakeItFrom.com - SAE-AISI 4130 (SCM430, G41300) Cr-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250709050136/https://www.makeitfrom.com/material-properties/SAE-AISI-4130-SCM430-G41300-Cr-Mo-Steel
- `makeitfrom-com-15`: MakeItFrom.com - SAE-AISI 4140 (SCM440, G41400) Cr-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260416181057/https://www.makeitfrom.com/material-properties/SAE-AISI-4140-SCM440-G41400-Cr-Mo-Steel
- `makeitfrom-com-16`: MakeItFrom.com - ASTM A242 HSLA Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260518151831/https://www.makeitfrom.com/material-properties/ASTM-A242-HSLA-Steel
- `makeitfrom-com-17`: MakeItFrom.com - ASTM A302 Grade A Mn-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20240914005125/https://www.makeitfrom.com/material-properties/ASTM-A302-Grade-A-Mn-Mo-Steel
- `makeitfrom-com-18`: MakeItFrom.com - ASTM A302 Grade B Mn-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260413084044/https://www.makeitfrom.com/material-properties/ASTM-A302-Grade-B-Mn-Mo-Steel
- `makeitfrom-com-19`: MakeItFrom.com - ASTM A514 Alloy Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260905024403/https://www.makeitfrom.com/material-properties/ASTM-A514-Alloy-Steel
- `makeitfrom-com-2`: MakeItFrom.com - SAE-AISI 1045 (S45C, G10450) Carbon Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250810140155/https://www.makeitfrom.com/material-properties/SAE-AISI-1045-S45C-G10450-Carbon-Steel
- `makeitfrom-com-20`: MakeItFrom.com - ASTM A572 Grade 50 (S 355 GP) HSLA Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250815124452/https://www.makeitfrom.com/material-properties/ASTM-A572-Grade-50-S-355-GP-HSLA-Steel
- `makeitfrom-com-21`: MakeItFrom.com - ASTM A588 HSLA Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260214072125/https://www.makeitfrom.com/material-properties/ASTM-A588-HSLA-Steel
- `makeitfrom-com-3`: MakeItFrom.com - ASTM A36 (SS400, S275) Structural Carbon Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260204021403/https://www.makeitfrom.com/material-properties/ASTM-A36-SS400-S275-Structural-Carbon-Steel
- `makeitfrom-com-9`: MakeItFrom.com - ASTM Grade 60-40-18 (SAE D4018, ISO 400-18, EN-JS 1025) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260905051107/https://www.makeitfrom.com/material-properties/ASTM-Grade-60-40-18-SAE-D4018-ISO-400-18-EN-JS-1025-Ductile-Cast-Iron
- `pilkington-north-america-1`: Pilkington North America - Technical Bulletin ATS-129 Properties of Soda-Lime Silica Float Glass (04/2025), https://www.pilkington.com/-/media/pilkington/site-content/usa/window-manufacturers/technical-bulletins/ats-129---properties-of-soda-lime-silica-float-glass.pdf
- `rolled-alloys-1`: Rolled Alloys - 15-5 PH Data Sheet, https://www.rolledalloys.com/wp-content/uploads/15-5_Data-Sheet-rolled-alloys.pdf
- `special-metals-1`: Special Metals - INCONEL alloy 625 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/inconel/inconel-alloy-625.pdf
- `special-metals-2`: Special Metals - INCONEL alloy 686 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/inconel/inconel-alloy-686.pdf
- `special-metals-3`: Special Metals - INCONEL alloy 718 technical bulletin (SMC-045), https://www.specialmetals.com/documents/technical-bulletins/inconel/inconel-alloy-718.pdf
- `special-metals-4`: Special Metals - INCONEL alloy 725 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/inconel/inconel-alloy-725.pdf
- `special-metals-5`: Special Metals - MONEL alloy 400 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/monel-alloy-400.pdf
- `special-metals-6`: Special Metals - MONEL alloy K-500 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/monel-alloy-k-500.pdf
- `timet-1`: TIMET - TIMETAL 50A (ASTM Grade 2) datasheet, https://www.timet.com/documents/datasheets/cp-grades/timetal-50a.pdf
- `timet-2`: TIMET - TIMETAL 6-4, 6-4 ELI & 6-4-.1Ru datasheet, https://www.timet.com/documents/datasheets/alpha-and-beta-alloys/timetal-6-4.pdf
- `timet-3`: TIMET - TIMETAL 5111 (ASTM Grade 32) datasheet, https://www.timet.com/documents/datasheets/near-alpha-alloys/timetal-5111.pdf

**Missing** (23): `carbonsteel/astm_a516/default`, `lowalloysteel/astm_a517/grade_f`, `lowalloysteel/astm_a533/class_1`, `lowalloysteel/astm_a533/class_2`, `lowalloysteel/astm_a533/class_3`, `lowalloysteel/astm_a633/grade_e`, `lowalloysteel/astm_a656/grade_50`, `lowalloysteel/astm_a656/grade_60`, `lowalloysteel/astm_a656/grade_70`, `lowalloysteel/astm_a656/grade_80`, `lowalloysteel/astm_a656/grade_100`, `lowalloysteel/astm_a710/grade_a`, `lowalloysteel/hy-80/default`, `lowalloysteel/hy-100/default`, `panel/chipboard`, `panel/mdf_raw`, `panel/osb3`, `panel/plywood_birch`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `panel/plywood_spruce`, `water`, `carbon_fiber`.

## Specific heat capacity

| Entries | Value | Source |
|---|---|---|
| `3dprinting/abs/default` | 0.34 BTU/(lb·°F) | engineering-toolbox-1 |
| `3dprinting/hips/default` | 1.2 kJ/(kg·K) | s-polytec-1 |
| `3dprinting/nylon/default` | 1700 J/(kg·K) | professional-plastics-1 |
| `3dprinting/petg/default` | 1.3 kJ/(kg·K) | eastman-1 |
| `3dprinting/pla/default` | 1800 J/(kg·K) | sd3d-1 |
| `3dprinting/polycarbonate/default` | 1200 J/(kg·K) | professional-plastics-1 |
| `aluminum/2024/t4` | 0.875 kJ/(kg·K) | asm-aerospace-specificat-1 |
| `aluminum/5052/h32` | 900 J/(kg·K) | austral-wright-metals-1 |
| `aluminum/5083/h116`, `aluminum/5083/h321`, `aluminum/5083/h32` | 0.9 kJ/(kg·K) | asm-aerospace-specificat-2 |
| `aluminum/6061/t4`, `aluminum/6061/t6` | 0.896 kJ/(kg·K) | asm-aerospace-specificat-3 |
| `aluminum/7075/t6`, `aluminum/7075/t651` | 0.96 kJ/(kg·K) | asm-aerospace-specificat-4 |
| `brass` | 0.09 BTU/(lb·°F) | copper-development-assoc-6 |
| `carbonsteel/aisi_1020/hot`, `carbonsteel/aisi_1020/cold`, `carbonsteel/aisi_1020/stress_rel`, `carbonsteel/aisi_1020/annealed`, `carbonsteel/aisi_1020/norm` | 470 J/(kg·K) | makeitfrom-com-1 |
| `carbonsteel/ansi_1045/hot`, `carbonsteel/ansi_1045/cold`, `carbonsteel/ansi_1045/stress_rel`, `carbonsteel/ansi_1045/annealed`, `carbonsteel/ansi_1045/norm` | 470 J/(kg·K) | makeitfrom-com-2 |
| `carbonsteel/astm_a36/default` | 470 J/(kg·K) | makeitfrom-com-3 |
| `castiron/astm_a159/g1800` | 490 J/(kg·K) | makeitfrom-com-4 |
| `castiron/astm_a159/g2500` | 490 J/(kg·K) | makeitfrom-com-5 |
| `castiron/astm_a159/g3000` | 490 J/(kg·K) | makeitfrom-com-6 |
| `castiron/astm_a159/g3500` | 490 J/(kg·K) | makeitfrom-com-7 |
| `castiron/astm_a159/g4000` | 490 J/(kg·K) | makeitfrom-com-8 |
| `castiron/astm_a536/grade_100-70-03` | 490 J/(kg·K) | makeitfrom-com-12 |
| `castiron/astm_a536/grade_120-90-02` | 490 J/(kg·K) | makeitfrom-com-13 |
| `castiron/astm_a536/grade_60-40-18` | 490 J/(kg·K) | makeitfrom-com-9 |
| `castiron/astm_a536/grade_65-45-12` | 490 J/(kg·K) | makeitfrom-com-10 |
| `castiron/astm_a536/grade_80-55-06` | 490 J/(kg·K) | makeitfrom-com-11 |
| `copper` | 0.092 BTU/(lb·°F) | copper-development-assoc-5 |
| `copper/70_30_copper-nickel/annealed`, `copper/70_30_copper-nickel/cold_worked` | 0.09 BTU/(lb·°F) | copper-development-assoc-1 |
| `copper/90_10_copper-nickel/annealed`, `copper/90_10_copper-nickel/cold_worked` | 0.09 BTU/(lb·°F) | copper-development-assoc-2 |
| `copper/beryllium_copper/heat_treated`, `copper/beryllium_copper/precipiation_heat_treated` | 0.1 BTU/(lb·°F) | copper-development-assoc-3 |
| `copper/nickel_aluminum_bronze_632/annealed`, `copper/nickel_aluminum_bronze_632/quenched_hardened` | 0.105 BTU/(lb·°F) | copper-development-assoc-4 |
| `glass` | 0.88 kJ/(kg·K) | pilkington-north-america-1 |
| `lowalloysteel/aisi_4130/hot`, `lowalloysteel/aisi_4130/stress_rel`, `lowalloysteel/aisi_4130/annealed`, `lowalloysteel/aisi_4130/norm` | 470 J/(kg·K) | makeitfrom-com-14 |
| `lowalloysteel/aisi_4140/hot`, `lowalloysteel/aisi_4140/stress_rel`, `lowalloysteel/aisi_4140/annealed`, `lowalloysteel/aisi_4140/norm` | 470 J/(kg·K) | makeitfrom-com-15 |
| `lowalloysteel/astm_a242/default` | 470 J/(kg·K) | makeitfrom-com-16 |
| `lowalloysteel/astm_a302/grade_a` | 470 J/(kg·K) | makeitfrom-com-17 |
| `lowalloysteel/astm_a302/grade_b` | 470 J/(kg·K) | makeitfrom-com-18 |
| `lowalloysteel/astm_a514/tempered` | 470 J/(kg·K) | makeitfrom-com-19 |
| `lowalloysteel/astm_a572/grade_50` | 470 J/(kg·K) | makeitfrom-com-20 |
| `lowalloysteel/astm_a588/default` | 470 J/(kg·K) | makeitfrom-com-21 |
| `nickelalloys/hastelloy_c-276/annealed` | 427 J/(kg·K) | haynes-international-1 |
| `nickelalloys/inconel_625/grade_1`, `nickelalloys/inconel_625/grade_2` | 410 J/(kg·K) | special-metals-1 |
| `nickelalloys/inconel_686/grade_1`, `nickelalloys/inconel_686/grade_2`, `nickelalloys/inconel_686/grade_3` | 373 J/(kg·K) | special-metals-2 |
| `nickelalloys/inconel_718/annealed_aged`, `nickelalloys/inconel_718/heat_treated` | 435 J/(kg·K) | special-metals-3 |
| `nickelalloys/inconel_725/annealed`, `nickelalloys/inconel_725/annealed_aged` | 430 J/(kg·K) | special-metals-4 |
| `nickelalloys/monel_400/annealed`, `nickelalloys/monel_400/hot`, `nickelalloys/monel_400/cold_worked`, `nickelalloys/monel_400/stress_rel` | 427 J/(kg·K) | special-metals-5 |
| `nickelalloys/monel_k-500/annealed_aged`, `nickelalloys/monel_k-500/cold_worked_aged` | 418.7 J/(kg·K) | special-metals-6 |
| `panel/osb3` | 1700 J/(kg·K) | sonae-arauco-1 |
| `resin_standard` | 1.8 kJ/(kg·K) | formlabs-support-1 |
| `stainlesssteel/15-5ph/h900` | 419 J/(kg·K) | carpenter-technology-1 |
| `stainlesssteel/17-4ph/h900`, `stainlesssteel/17-4ph/h1025`, `stainlesssteel/17-4ph/h1150` | 460 J/(kg·K) | azom-3 |
| `stainlesssteel/a-286/default` | 420 J/(kg·K) | allegheny-ludlum-1 |
| `stainlesssteel/aisi_201/default` | 0.5 kJ/(kg·K) | cleveland-cliffs-1 |
| `stainlesssteel/aisi_302/default`, `stainlesssteel/aisi_304/default`, `stainlesssteel/aisi_304l/default` | 500 J/(kg·K) | ati-1 |
| `stainlesssteel/aisi_316/default`, `stainlesssteel/aisi_316l/default` | 500 J/(kg·K) | azom-1 |
| `stainlesssteel/aisi_410/annealed`, `stainlesssteel/aisi_410/tempered` | 0.46 kJ/(kg·K) | cleveland-cliffs-2 |
| `stainlesssteel/aisi_430/default` | 460 J/(kg·K) | azom-2 |
| `stainlesssteel/aisi_446/default` | 500 J/(kg·K) | swiss-steel-group-1 |
| `stainlesssteel/alloy_2205/default` | 418 J/(kg·K) | azom-4 |
| `stainlesssteel/ferrallium_225/default` | 475 J/(kg·K) | langley-alloys-1 |
| `titanium/pure/grade_2` | 0.125 BTU/(lb·°F) | carpenter-technology-2 |
| `titanium/ti-5-1-1-1/grade_32` | 0.127 BTU/(lb·°F) | timet-2 |
| `titanium/ti-5al-2_5sn/annealed` | 0.53 kJ/(kg·K) | aerospace-metals-1 |
| `titanium/ti-6al-4v/grade_5`, `titanium/ti-6al-4v_eli/grade_23` | 0.58 kJ/(kg·K) | timet-1 |
| `water` | 4.1844 kJ/(kg·K) | engineering-toolbox-2 |
| `wood/beech`, `wood/birch`, `wood/cedar`, `wood/cherry`, `wood/douglas_fir`, `wood/eucalyptus`, `wood/maple`, `wood/oak`, `wood/pine`, `wood/teak`, `wood/walnut`, `wood_balsa`, `wood_spruce` | 1.7 kJ/(kg·K) | usda-forest-products-lab-1 |

Sources:

- `aerospace-metals-1`: Aerospace Metals - Titanium Ti-5Al-2.5Sn Data Sheet (UNS R54520), https://www.aerospacemetals.com/wp-content/uploads/2023/07/Titanium-Ti-5Al-2.5Sn-Data-Sheet-.pdf
- `allegheny-ludlum-1`: Allegheny Ludlum - Altemp A286 Alloy Technical Data Blue Sheet (copy hosted by PPPL NCSX project), https://ncsx.pppl.gov/NCSX_Engineering/ModCoil_TF-Coil_VVSA_Fab/Jobs1451_1459_1408/003-Modular%20Coils/003-Type%20C%20Coil/C1/Bolts/al286.pdf
- `asm-aerospace-specificat-1`: ASM Aerospace Specification Metals (ASM/MatWeb data) - Aluminum 2024-T4; 2024-T351 data sheet, https://www.aerospacemetals.com/wp-content/uploads/2023/06/Aluminum-2024-T4-2024-T351.pdf
- `asm-aerospace-specificat-2`: ASM Aerospace Specification Metals (ASM/MatWeb data) - Aluminum 5083-H116; 5083-H321 data sheet, https://www.aerospacemetals.com/wp-content/uploads/2023/06/Aluminum-5083-H116-5083-H321.pdf
- `asm-aerospace-specificat-3`: ASM Aerospace Specification Metals (ASM/MatWeb data) - Aluminum 6061-T6; 6061-T651 data sheet, https://www.aerospacemetals.com/wp-content/uploads/2023/06/Aluminum-6061-T6-6061-T651.pdf
- `asm-aerospace-specificat-4`: ASM Aerospace Specification Metals (ASM/MatWeb data) - Aluminum 7075-T6; 7075-T651 data sheet, https://www.aerospacemetals.com/wp-content/uploads/2023/06/Aluminum-7075-T6-7075-T651.pdf
- `ati-1`: ATI - ATI 302/ATI 304/ATI 304L/ATI 305 Technical Data Sheet, https://www.atimaterials.com/Products/Documents/datasheets/stainless-specialty-steel/austenitic/ati_302_304_304l_305_tds_en1_v1.pdf
- `austral-wright-metals-1`: Austral Wright Metals - Aluminium Alloy 5052 technical data, https://www.australwright.com.au/technical-data/advice/aluminium/aluminium-alloy-5052/
- `azom-1`: AZoM - Stainless Steel - Grade 316 (UNS S31600), https://www.azom.com/article.aspx?ArticleID=863
- `azom-2`: AZoM - Stainless Steel - Grade 430 (UNS S43000), https://www.azom.com/article.aspx?ArticleID=996
- `azom-3`: AZoM - Stainless Steel - Grade 630 (17-4 PH), https://www.azom.com/article.aspx?ArticleID=1025
- `azom-4`: AZoM - Stainless Steel - Grade 2205 Duplex (UNS S32205), https://www.azom.com/article.aspx?ArticleID=958
- `carpenter-technology-1`: Carpenter Technology - 15Cr-5Ni Data Sheet (2023-12-12), https://carpentertechnology.com/hubfs/20231212--CT_15Cr-5Ni_Datasheet_F.pdf
- `carpenter-technology-2`: Carpenter Technology - CP Titanium Grade 2 data sheet, https://www.carpentertechnology.com/hubfs/7407324/Material%20Saftey%20Data%20Sheets/Ti%20CP%20Grade%202.pdf?hsLang=en
- `cleveland-cliffs-1`: Cleveland-Cliffs - 201 Stainless Steel Product Data Bulletin (05/2021), https://d1io3yog0oux5.cloudfront.net/_464c1f648dd1e0c96c45d68cdce1cf31/clevelandcliffs/db/1190/10507/file/CLF_ProductData_201SS_052021.pdf
- `cleveland-cliffs-2`: Cleveland-Cliffs - Martensitic Stainless Steel Comparator (Types 410, 420, 440A), 05/2021, https://d1io3yog0oux5.cloudfront.net/_7ce3a04c09e74bf31ff5f89fc888db25/clevelandcliffs/db/1190/11192/file/CLF_ProductData_MartensiticStainlessSteelComparator_052021.pdf
- `copper-development-assoc-1`: Copper Development Association - alloys.copper.org, C71500 data, https://alloys.copper.org/alloy/C71500
- `copper-development-assoc-2`: Copper Development Association - alloys.copper.org, C70600 data, https://alloys.copper.org/alloy/C70600
- `copper-development-assoc-3`: Copper Development Association - alloys.copper.org, C17200 data, https://alloys.copper.org/alloy/C17200
- `copper-development-assoc-4`: Copper Development Association - alloys.copper.org, C63200 data, https://alloys.copper.org/alloy/C63200
- `copper-development-assoc-5`: Copper Development Association - alloys.copper.org, C11000 data, https://alloys.copper.org/alloy/C11000
- `copper-development-assoc-6`: Copper Development Association - alloys.copper.org, C26000 data, https://alloys.copper.org/alloy/C26000
- `eastman-1`: Eastman - Eastar copolyester 6763 technical information (MBS-80), Table 2 Thermal properties, https://eastman.com/content/dam/eastman/corporate/en/literature/m/mbs80.pdf
- `engineering-toolbox-1`: Engineering ToolBox - Thermoplastics - Physical Properties, https://www.engineeringtoolbox.com/physical-properties-thermoplastics-d_808.html
- `engineering-toolbox-2`: Engineering ToolBox - Specific Heat Capacity of Water, https://www.engineeringtoolbox.com/specific-heat-capacity-water-d_660.html
- `formlabs-support-1`: Formlabs Support - Thermal properties of selected Formlabs SLA resins, https://formlabs.com/support/Thermal-properties-of-selected-Formlabs-SLA-resins/
- `haynes-international-1`: Haynes International - HASTELLOY C-276 alloy brochure, https://haynesintl.com/wp-content/uploads/2024/05/c-276.pdf
- `langley-alloys-1`: Langley Alloys - Ferralium 255 Plate Data Sheet (01/2025), https://www.langleyalloys.com/wp-content/uploads/2026/07/ferralium-255-plate-data-sheet.pdf
- `makeitfrom-com-1`: MakeItFrom.com - SAE-AISI 1020 (S20C, G10200) Carbon Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260414090143/https://www.makeitfrom.com/material-properties/SAE-AISI-1020-S20C-G10200-Carbon-Steel
- `makeitfrom-com-10`: MakeItFrom.com - ASTM Grade 65-45-12 (SAE D4512, ISO 450-10) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250815121130/https://www.makeitfrom.com/material-properties/ASTM-Grade-65-45-12-SAE-D4512-ISO-450-10-Ductile-Cast-Iron
- `makeitfrom-com-11`: MakeItFrom.com - ASTM Grade 80-55-06 (SAE D5506) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260414095850/https://www.makeitfrom.com/material-properties/ASTM-Grade-80-55-06-SAE-D5506-Ductile-Cast-Iron
- `makeitfrom-com-12`: MakeItFrom.com - ASTM Grade 100-70-03 (SAE D7003, ISO 700-2, EN-JS 1070) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260412054342/https://www.makeitfrom.com/material-properties/ASTM-Grade-100-70-03-SAE-D7003-ISO-700-2-EN-JS-1070-Ductile-Cast-Iron
- `makeitfrom-com-13`: MakeItFrom.com - ASTM Grade 120-90-02 (ISO 800-2, EN-JS 1080) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250814082112/https://www.makeitfrom.com/material-properties/ASTM-Grade-120-90-02-ISO-800-2-EN-JS-1080-Ductile-Cast-Iron
- `makeitfrom-com-14`: MakeItFrom.com - SAE-AISI 4130 (SCM430, G41300) Cr-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250709050136/https://www.makeitfrom.com/material-properties/SAE-AISI-4130-SCM430-G41300-Cr-Mo-Steel
- `makeitfrom-com-15`: MakeItFrom.com - SAE-AISI 4140 (SCM440, G41400) Cr-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260416181057/https://www.makeitfrom.com/material-properties/SAE-AISI-4140-SCM440-G41400-Cr-Mo-Steel
- `makeitfrom-com-16`: MakeItFrom.com - ASTM A242 HSLA Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260518151831/https://www.makeitfrom.com/material-properties/ASTM-A242-HSLA-Steel
- `makeitfrom-com-17`: MakeItFrom.com - ASTM A302 Grade A Mn-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20240914005125/https://www.makeitfrom.com/material-properties/ASTM-A302-Grade-A-Mn-Mo-Steel
- `makeitfrom-com-18`: MakeItFrom.com - ASTM A302 Grade B Mn-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260413084044/https://www.makeitfrom.com/material-properties/ASTM-A302-Grade-B-Mn-Mo-Steel
- `makeitfrom-com-19`: MakeItFrom.com - ASTM A514 Alloy Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260905024403/https://www.makeitfrom.com/material-properties/ASTM-A514-Alloy-Steel
- `makeitfrom-com-2`: MakeItFrom.com - SAE-AISI 1045 (S45C, G10450) Carbon Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250810140155/https://www.makeitfrom.com/material-properties/SAE-AISI-1045-S45C-G10450-Carbon-Steel
- `makeitfrom-com-20`: MakeItFrom.com - ASTM A572 Grade 50 (S 355 GP) HSLA Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250815124452/https://www.makeitfrom.com/material-properties/ASTM-A572-Grade-50-S-355-GP-HSLA-Steel
- `makeitfrom-com-21`: MakeItFrom.com - ASTM A588 HSLA Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260214072125/https://www.makeitfrom.com/material-properties/ASTM-A588-HSLA-Steel
- `makeitfrom-com-3`: MakeItFrom.com - ASTM A36 (SS400, S275) Structural Carbon Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260204021403/https://www.makeitfrom.com/material-properties/ASTM-A36-SS400-S275-Structural-Carbon-Steel
- `makeitfrom-com-4`: MakeItFrom.com - SAE-ASTM Grade G1800 (F10004) Grey Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260413090247/https://www.makeitfrom.com/material-properties/SAE-ASTM-Grade-G1800-F10004-Grey-Cast-Iron
- `makeitfrom-com-5`: MakeItFrom.com - SAE-ASTM Grade G2500 (F10005) Grey Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260413083044/https://www.makeitfrom.com/material-properties/SAE-ASTM-Grade-G2500-F10005-Grey-Cast-Iron
- `makeitfrom-com-6`: MakeItFrom.com - SAE-ASTM Grade G3000 (F10006) Grey Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20251214173915/https://www.makeitfrom.com/material-properties/SAE-ASTM-Grade-G3000-F10006-Grey-Cast-Iron
- `makeitfrom-com-7`: MakeItFrom.com - SAE-ASTM Grade G3500 (F10007) Grey Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260414090032/https://www.makeitfrom.com/material-properties/SAE-ASTM-Grade-G3500-F10007-Grey-Cast-Iron
- `makeitfrom-com-8`: MakeItFrom.com - SAE-ASTM Grade G4000 (F10008) Grey Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260417152737/https://www.makeitfrom.com/material-properties/SAE-ASTM-Grade-G4000-F10008-Grey-Cast-Iron
- `makeitfrom-com-9`: MakeItFrom.com - ASTM Grade 60-40-18 (SAE D4018, ISO 400-18, EN-JS 1025) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260905051107/https://www.makeitfrom.com/material-properties/ASTM-Grade-60-40-18-SAE-D4018-ISO-400-18-EN-JS-1025-Ductile-Cast-Iron
- `pilkington-north-america-1`: Pilkington North America - Technical Bulletin ATS-129 Properties of Soda-Lime Silica Float Glass (04/2025), https://www.pilkington.com/-/media/pilkington/site-content/usa/window-manufacturers/technical-bulletins/ats-129---properties-of-soda-lime-silica-float-glass.pdf
- `professional-plastics-1`: Professional Plastics - Thermal Properties of Plastic Materials (table), https://www.professionalplastics.com/professionalplastics/content/downloads/ThermalPropertiesofPlasticMaterials.pdf
- `s-polytec-1`: S-Polytec - Technical Data Sheet Polystyrene sheets (high impact polystyrene), https://www.s-polytec.de/media/attachment/file/d/a/data_sheet_ps-sheets.pdf
- `sd3d-1`: SD3D - PLA (Polylactic Acid) Technical Data Sheet (hosted by Harvard SEAS 3D printing lab), https://3dp.seas.harvard.edu/files/2023/01/PLAMDS.pdf
- `sonae-arauco-1`: Sonae Arauco - AGEPAN OSB 3 Ecoboard technical datasheet (May 2025), https://www.sonaearauco.com/media/vfbdvmt5/en-tds-agepan_osb_3_ecoboard.pdf
- `special-metals-1`: Special Metals - INCONEL alloy 625 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/inconel/inconel-alloy-625.pdf
- `special-metals-2`: Special Metals - INCONEL alloy 686 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/inconel/inconel-alloy-686.pdf
- `special-metals-3`: Special Metals - INCONEL alloy 718 technical bulletin (SMC-045), https://www.specialmetals.com/documents/technical-bulletins/inconel/inconel-alloy-718.pdf
- `special-metals-4`: Special Metals - INCONEL alloy 725 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/inconel/inconel-alloy-725.pdf
- `special-metals-5`: Special Metals - MONEL alloy 400 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/monel-alloy-400.pdf
- `special-metals-6`: Special Metals - MONEL alloy K-500 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/monel-alloy-k-500.pdf
- `swiss-steel-group-1`: Swiss Steel Group (Ugitech) - UGI 446 Technical Data Sheet (02-06-2016 REV 00), https://swisssteel-group.com/content-media/documents/_import/DAT-UGI446-en.pdf
- `timet-1`: TIMET - TIMETAL 6-4, 6-4 ELI & 6-4-.1Ru datasheet, https://www.timet.com/documents/datasheets/alpha-and-beta-alloys/timetal-6-4.pdf
- `timet-2`: TIMET - TIMETAL 5111 (ASTM Grade 32) datasheet, https://www.timet.com/documents/datasheets/near-alpha-alloys/timetal-5111.pdf
- `usda-forest-products-lab-1`: USDA Forest Products Laboratory - Wood Handbook FPL-GTR-190 (2010), Chapter 4 Moisture Relations and Physical Properties of Wood (verbatim reproduction in CED Engineering course S02-022; FPL's own server refused automated download), Table 4-8, https://www.cedengineering.com/userfiles/S02-022%20-%20Wood%20as%20An%20Engineering%20Material%20-%20Moisture%20Relations%20and%20Physical%20Properties%20-%20US.pdf

**Missing** (30): `aluminum/2014/t6`, `aluminum/2014/t651`, `carbonsteel/astm_a516/default`, `copper/aluminum_bronze/default`, `lowalloysteel/astm_a517/grade_f`, `lowalloysteel/astm_a533/class_1`, `lowalloysteel/astm_a533/class_2`, `lowalloysteel/astm_a533/class_3`, `lowalloysteel/astm_a633/grade_e`, `lowalloysteel/astm_a656/grade_50`, `lowalloysteel/astm_a656/grade_60`, `lowalloysteel/astm_a656/grade_70`, `lowalloysteel/astm_a656/grade_80`, `lowalloysteel/astm_a656/grade_100`, `lowalloysteel/astm_a710/grade_a`, `lowalloysteel/hy-80/default`, `lowalloysteel/hy-100/default`, `stainlesssteel/aisi_202/default`, `stainlesssteel/aisi_405/default`, `stainlesssteel/15-5ph/h1025`, `stainlesssteel/15-5ph/h1150`, `stainlesssteel/17-7ph/th1050`, `3dprinting/asa/default`, `panel/chipboard`, `panel/mdf_raw`, `panel/plywood_birch`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `panel/plywood_spruce`, `carbon_fiber`.

## Thermal conductivity (added by mitcad#5713)

| Entries | Value | Source |
|---|---|---|
| `3dprinting/asa/default` | 0.17 W/(m·K) | ineos-styrolution-2 |
| `3dprinting/hips/default` | 0.17 W/(m·K) | ineos-styrolution-1 |
| `3dprinting/petg/default` | 0.21 W/(m·K) | eastman-1 |
| `brass` | 70 BTU/(h·ft·°F) | copper-development-assoc-6 |
| `carbonsteel/astm_a36/default` | 50 W/(m·K) | makeitfrom-com-1 |
| `castiron/astm_a159/g1800`, `castiron/astm_a159/g2500`, `castiron/astm_a159/g3000`, `castiron/astm_a159/g3500`, `castiron/astm_a159/g4000` | 52 W/(m·K) | engineering-toolbox-1 |
| `castiron/astm_a536/grade_100-70-03` | 31 W/(m·K) | makeitfrom-com-10 |
| `castiron/astm_a536/grade_120-90-02` | 31 W/(m·K) | makeitfrom-com-11 |
| `castiron/astm_a536/grade_60-40-18` | 36 W/(m·K) | makeitfrom-com-7 |
| `castiron/astm_a536/grade_65-45-12` | 36 W/(m·K) | makeitfrom-com-8 |
| `castiron/astm_a536/grade_80-55-06` | 36 W/(m·K) | makeitfrom-com-9 |
| `copper` | 226 BTU/(h·ft·°F) | copper-development-assoc-5 |
| `copper/70_30_copper-nickel/annealed`, `copper/70_30_copper-nickel/cold_worked` | 17 BTU/(h·ft·°F) | copper-development-assoc-1 |
| `copper/90_10_copper-nickel/annealed`, `copper/90_10_copper-nickel/cold_worked` | 26 BTU/(h·ft·°F) | copper-development-assoc-2 |
| `copper/aluminum_bronze/default` | 70 W/(m·K) | engineering-toolbox-1 |
| `copper/beryllium_copper/heat_treated`, `copper/beryllium_copper/precipiation_heat_treated` | 62 BTU/(h·ft·°F) | copper-development-assoc-3 |
| `copper/nickel_aluminum_bronze_632/annealed`, `copper/nickel_aluminum_bronze_632/quenched_hardened` | 20 BTU/(h·ft·°F) | copper-development-assoc-4 |
| `glass` | 0.937 W/(m·K) | pilkington-north-america-1 |
| `lowalloysteel/astm_a242/default` | 52 W/(m·K) | makeitfrom-com-12 |
| `lowalloysteel/astm_a302/grade_a` | 51 W/(m·K) | makeitfrom-com-13 |
| `lowalloysteel/astm_a302/grade_b` | 51 W/(m·K) | makeitfrom-com-14 |
| `lowalloysteel/astm_a572/grade_50` | 51 W/(m·K) | makeitfrom-com-15 |
| `nickelalloys/hastelloy_c-276/annealed` | 10.5 W/(m·K) | haynes-international-1 |
| `nickelalloys/inconel_686/grade_1`, `nickelalloys/inconel_686/grade_2`, `nickelalloys/inconel_686/grade_3` | 9.8 W/(m·K) | special-metals-1 |
| `nickelalloys/inconel_725/annealed`, `nickelalloys/inconel_725/annealed_aged` | 10.631 W/(m·K) | special-metals-2 |
| `panel/chipboard` | 0.13 W/(m·K) | swiss-krono-1 |
| `panel/mdf_raw` | 0.13 W/(m·K) | swiss-krono-2 |
| `panel/osb3` | 0.13 W/(m·K) | sonae-arauco-1 |
| `panel/plywood_birch` | 0.147 W/(m·K) | finnish-forest-industrie-1 |
| `panel/plywood_eucalyptus` | 0.13 W/(m·K) | guangxi-fushui-jinlun-wo-1 |
| `panel/plywood_pine` | 0.13 W/(m·K) | engineering-toolbox-2 |
| `panel/plywood_spruce` | 0.11 W/(m·K) | finnish-forest-industrie-1 |
| `resin_standard` | 0.28 W/(m·K) | formlabs-support-1 (Clear Resin V2) |
| `stainlesssteel/15-5ph/h900`, `stainlesssteel/15-5ph/h1025`, `stainlesssteel/15-5ph/h1150` | 10.6 BTU/(h·ft·°F) | rolled-alloys-1 |
| `stainlesssteel/17-4ph/h900`, `stainlesssteel/17-4ph/h1025`, `stainlesssteel/17-4ph/h1150` | 18.4 W/(m·K) | azom-2 |
| `stainlesssteel/17-7ph/th1050` | 16.9 W/(m·K) | cleveland-cliffs-2 |
| `stainlesssteel/a-286/default` | 15.1 W/(m·K) | allegheny-ludlum-1 |
| `stainlesssteel/aisi_201/default` | 16.2 W/(m·K) | cleveland-cliffs-1 |
| `stainlesssteel/aisi_202/default` | 15 W/(m·K) | aalco-1 |
| `stainlesssteel/aisi_405/default` | 27 W/(m·K) | azom-1 |
| `stainlesssteel/aisi_446/default` | 17 W/(m·K) | swiss-steel-group-1 |
| `stainlesssteel/ferrallium_225/default` | 14.2 W/(m·K) | langley-alloys-1 |
| `titanium/ti-5-1-1-1/grade_32` | 7.5 W/(m·K) | timet-1 |
| `water` | 0.59803 W/(m·K) | engineering-toolbox-3 |
| `wood/birch`, `wood/maple` | 0.18 W/(m·K) | usda-forest-products-lab-1 |
| `wood/cedar` | 0.1 W/(m·K) | usda-forest-products-lab-1 |
| `wood/cherry` | 0.15 W/(m·K) | usda-forest-products-lab-1 |
| `wood/douglas_fir` | 0.14 W/(m·K) | usda-forest-products-lab-1 |
| `wood/oak` | 0.19 W/(m·K) | usda-forest-products-lab-1 |
| `wood/pine` | 0.142 W/(m·K) | ahin-kol-h-1 |
| `wood/teak` | 0.22 W/(m·K) | decodecking-1 |
| `wood/walnut` | 0.15 W/(m·K) | engineering-toolbox-2 |

Sources:

- `aalco-1`: Aalco - Stainless Steel - Austenitic - 201~201L~202~204 datasheet, https://www.aalco.co.uk/datasheets/Stainless-Steel-201201L202204_97.ashx
- `ahin-kol-h-1`: Şahin Kol, H. (2009) Thermal and dielectric properties of pine wood in the transverse direction, BioResources 4(4) 1663-1669, https://bioresources.cnr.ncsu.edu/BioRes_04/BioRes_04_4_1663_SahinKol_Thermal_Dielec_Prop_Pine_Wood_Trans_Direc_687.pdf
- `allegheny-ludlum-1`: Allegheny Ludlum - Altemp A286 Alloy Technical Data Blue Sheet (copy hosted by PPPL NCSX project), https://ncsx.pppl.gov/NCSX_Engineering/ModCoil_TF-Coil_VVSA_Fab/Jobs1451_1459_1408/003-Modular%20Coils/003-Type%20C%20Coil/C1/Bolts/al286.pdf
- `azom-1`: AZoM - Stainless Steel - Grade 405 (UNS S40500), https://www.azom.com/article.aspx?ArticleID=6810
- `azom-2`: AZoM - Stainless Steel - Grade 630 (17-4 PH), https://www.azom.com/article.aspx?ArticleID=1025
- `cleveland-cliffs-1`: Cleveland-Cliffs - 201 Stainless Steel Product Data Bulletin (05/2021), https://d1io3yog0oux5.cloudfront.net/_464c1f648dd1e0c96c45d68cdce1cf31/clevelandcliffs/db/1190/10507/file/CLF_ProductData_201SS_052021.pdf
- `cleveland-cliffs-2`: Cleveland-Cliffs - 17-7 PH Stainless Steel Product Data Bulletin (07/2024), https://www.clevelandcliffs.com/_assets/_eb15314af477616a40b17eafbaeabe27/clevelandcliffs/db/1190/10504/file/CLF_ProductData_17-7-PH+Stainless+Steel_72024.pdf
- `copper-development-assoc-1`: Copper Development Association - alloys.copper.org, C71500 data, https://alloys.copper.org/alloy/C71500
- `copper-development-assoc-2`: Copper Development Association - alloys.copper.org, C70600 data, https://alloys.copper.org/alloy/C70600
- `copper-development-assoc-3`: Copper Development Association - alloys.copper.org, C17200 data, https://alloys.copper.org/alloy/C17200
- `copper-development-assoc-4`: Copper Development Association - alloys.copper.org, C63200 data, https://alloys.copper.org/alloy/C63200
- `copper-development-assoc-5`: Copper Development Association - alloys.copper.org, C11000 data, https://alloys.copper.org/alloy/C11000
- `copper-development-assoc-6`: Copper Development Association - alloys.copper.org, C26000 data, https://alloys.copper.org/alloy/C26000
- `decodecking-1`: DecoDecking (Italian distributor) - Teak (Tectona grandis) technical sheet 2026, data with Cirad methods, https://www.decodecking.it/wp-content/uploads/2026/03/Teak_Scheda-tecnica_2026.pdf
- `eastman-1`: Eastman - Eastar copolyester 6763 technical information (MBS-80), Table 2 Thermal properties, https://eastman.com/content/dam/eastman/corporate/en/literature/m/mbs80.pdf
- `engineering-toolbox-1`: Engineering ToolBox - Metals, Metallic Elements and Alloys - Thermal Conductivities, https://www.engineeringtoolbox.com/thermal-conductivity-metals-d_858.html
- `engineering-toolbox-2`: Engineering ToolBox - Thermal Conductivity of Selected Materials and Gases, https://www.engineeringtoolbox.com/thermal-conductivity-d_429.html
- `engineering-toolbox-3`: Engineering ToolBox - Water - Thermal Conductivity vs. Temperature and Pressure, https://www.engineeringtoolbox.com/water-liquid-gas-thermal-conductivity-temperature-pressure-d_2012.html
- `finnish-forest-industrie-1`: Finnish Forest Industries Federation - Handbook of Finnish Plywood (2002, hosted by Koskisen), Table 3-15, https://koskisen.fi/wp-content/uploads/materials/Handbook-of-Finnish-Plywood.pdf
- `formlabs-support-1`: Formlabs Support - Thermal properties of selected Formlabs SLA resins, https://formlabs.com/support/Thermal-properties-of-selected-Formlabs-SLA-resins/
- `guangxi-fushui-jinlun-wo-1`: Guangxi Fushui Jinlun Woods Co. - Declaration of Performance FSJL-DoP-Plywood-2022001, Eucalyptus throughout hardwood plywood 3.6-5.5 mm (EN 636-2), via Kingfisher/diy.com, https://media.diy.com/is/content/Kingfisher/5022652849849_DOP_ENpdf
- `haynes-international-1`: Haynes International - HASTELLOY C-276 alloy brochure, https://haynesintl.com/wp-content/uploads/2024/05/c-276.pdf
- `ineos-styrolution-1`: INEOS Styrolution - Styrolution PS 486N (High Impact Polystyrene) data sheet (copy hosted by Shanghai Susheng), https://sushengpolymer.com/media/pdf/bsuFCg_Styrolution-PS-486N.pdf
- `ineos-styrolution-2`: INEOS Styrolution - Luran S 757R (ASA) technical data sheet, revision 12/12/2018 (copy hosted by plasticker.de), https://plasticker.de/docs/recybase/35956_1735808178.pdf
- `langley-alloys-1`: Langley Alloys - Ferralium 255 Plate Data Sheet (01/2025), https://www.langleyalloys.com/wp-content/uploads/2026/07/ferralium-255-plate-data-sheet.pdf
- `makeitfrom-com-1`: MakeItFrom.com - ASTM A36 (SS400, S275) Structural Carbon Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260204021403/https://www.makeitfrom.com/material-properties/ASTM-A36-SS400-S275-Structural-Carbon-Steel
- `makeitfrom-com-10`: MakeItFrom.com - ASTM Grade 100-70-03 (SAE D7003, ISO 700-2, EN-JS 1070) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260412054342/https://www.makeitfrom.com/material-properties/ASTM-Grade-100-70-03-SAE-D7003-ISO-700-2-EN-JS-1070-Ductile-Cast-Iron
- `makeitfrom-com-11`: MakeItFrom.com - ASTM Grade 120-90-02 (ISO 800-2, EN-JS 1080) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250814082112/https://www.makeitfrom.com/material-properties/ASTM-Grade-120-90-02-ISO-800-2-EN-JS-1080-Ductile-Cast-Iron
- `makeitfrom-com-12`: MakeItFrom.com - ASTM A242 HSLA Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260518151831/https://www.makeitfrom.com/material-properties/ASTM-A242-HSLA-Steel
- `makeitfrom-com-13`: MakeItFrom.com - ASTM A302 Grade A Mn-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20240914005125/https://www.makeitfrom.com/material-properties/ASTM-A302-Grade-A-Mn-Mo-Steel
- `makeitfrom-com-14`: MakeItFrom.com - ASTM A302 Grade B Mn-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260413084044/https://www.makeitfrom.com/material-properties/ASTM-A302-Grade-B-Mn-Mo-Steel
- `makeitfrom-com-15`: MakeItFrom.com - ASTM A572 Grade 50 (S 355 GP) HSLA Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250815124452/https://www.makeitfrom.com/material-properties/ASTM-A572-Grade-50-S-355-GP-HSLA-Steel
- `makeitfrom-com-7`: MakeItFrom.com - ASTM Grade 60-40-18 (SAE D4018, ISO 400-18, EN-JS 1025) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260905051107/https://www.makeitfrom.com/material-properties/ASTM-Grade-60-40-18-SAE-D4018-ISO-400-18-EN-JS-1025-Ductile-Cast-Iron
- `makeitfrom-com-8`: MakeItFrom.com - ASTM Grade 65-45-12 (SAE D4512, ISO 450-10) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250815121130/https://www.makeitfrom.com/material-properties/ASTM-Grade-65-45-12-SAE-D4512-ISO-450-10-Ductile-Cast-Iron
- `makeitfrom-com-9`: MakeItFrom.com - ASTM Grade 80-55-06 (SAE D5506) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260414095850/https://www.makeitfrom.com/material-properties/ASTM-Grade-80-55-06-SAE-D5506-Ductile-Cast-Iron
- `pilkington-north-america-1`: Pilkington North America - Technical Bulletin ATS-129 Properties of Soda-Lime Silica Float Glass (04/2025), https://www.pilkington.com/-/media/pilkington/site-content/usa/window-manufacturers/technical-bulletins/ats-129---properties-of-soda-lime-silica-float-glass.pdf
- `rolled-alloys-1`: Rolled Alloys - 15-5 PH Data Sheet, https://www.rolledalloys.com/wp-content/uploads/15-5_Data-Sheet-rolled-alloys.pdf
- `sonae-arauco-1`: Sonae Arauco - AGEPAN OSB 3 Ecoboard technical datasheet (May 2025), https://www.sonaearauco.com/media/vfbdvmt5/en-tds-agepan_osb_3_ecoboard.pdf
- `special-metals-1`: Special Metals - INCONEL alloy 686 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/inconel/inconel-alloy-686.pdf
- `special-metals-2`: Special Metals - INCONEL alloy 725 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/inconel/inconel-alloy-725.pdf
- `swiss-krono-1`: SWISS KRONO - SWISSSPAN P2 product datasheet 10173_EN (2021), https://www.swisskrono.com/fileadmin/esign/SWISSSPAN-P2_ProductDatasheet_10173_EN_352799.pdf
- `swiss-krono-2`: SWISS KRONO - SWISSMDF product datasheet 10186_ES (2021, Spanish edition), https://www.swisskrono.com/fileadmin/esign/SWISSMDF_HojaDeDatosDeProducto_10186_ES_348567.pdf
- `swiss-steel-group-1`: Swiss Steel Group (Ugitech) - UGI 446 Technical Data Sheet (02-06-2016 REV 00), https://swisssteel-group.com/content-media/documents/_import/DAT-UGI446-en.pdf
- `timet-1`: TIMET - TIMETAL 5111 (ASTM Grade 32) datasheet, https://www.timet.com/documents/datasheets/near-alpha-alloys/timetal-5111.pdf
- `usda-forest-products-lab-1`: USDA Forest Products Laboratory - Wood Handbook FPL-GTR-190 (2010), Chapter 4 Moisture Relations and Physical Properties of Wood (verbatim reproduction in CED Engineering course S02-022; FPL's own server refused automated download), Table 4-7, https://www.cedengineering.com/userfiles/S02-022%20-%20Wood%20as%20An%20Engineering%20Material%20-%20Moisture%20Relations%20and%20Physical%20Properties%20-%20US.pdf

**Missing** (21): `carbonsteel/astm_a516/default`, `lowalloysteel/astm_a514/tempered`, `lowalloysteel/astm_a517/grade_f`, `lowalloysteel/astm_a533/class_1`, `lowalloysteel/astm_a533/class_2`, `lowalloysteel/astm_a533/class_3`, `lowalloysteel/astm_a588/default`, `lowalloysteel/astm_a633/grade_e`, `lowalloysteel/astm_a656/grade_50`, `lowalloysteel/astm_a656/grade_60`, `lowalloysteel/astm_a656/grade_70`, `lowalloysteel/astm_a656/grade_80`, `lowalloysteel/astm_a656/grade_100`, `lowalloysteel/astm_a710/grade_a`, `lowalloysteel/hy-80/default`, `lowalloysteel/hy-100/default`, `wood/beech`, `wood/eucalyptus`, `carbon_fiber`, `wood_balsa`, `wood_spruce`.

## Maximum service temperature

| Entries | Value | Source |
|---|---|---|
| `aluminum/5083/h116`, `aluminum/5083/h321`, `aluminum/5083/h32` | 65 °C | austral-wright-metals-1 |
| `carbonsteel/aisi_1020/hot`, `carbonsteel/aisi_1020/cold`, `carbonsteel/aisi_1020/stress_rel`, `carbonsteel/aisi_1020/annealed`, `carbonsteel/aisi_1020/norm` | 400 °C | makeitfrom-com-1 |
| `carbonsteel/ansi_1045/hot`, `carbonsteel/ansi_1045/cold`, `carbonsteel/ansi_1045/stress_rel`, `carbonsteel/ansi_1045/annealed`, `carbonsteel/ansi_1045/norm` | 400 °C | makeitfrom-com-2 |
| `carbonsteel/astm_a36/default` | 400 °C | makeitfrom-com-3 |
| `castiron/astm_a536/grade_100-70-03` | 290 °C | makeitfrom-com-7 |
| `castiron/astm_a536/grade_120-90-02` | 290 °C | makeitfrom-com-8 |
| `castiron/astm_a536/grade_60-40-18` | 290 °C | makeitfrom-com-4 |
| `castiron/astm_a536/grade_65-45-12` | 290 °C | makeitfrom-com-5 |
| `castiron/astm_a536/grade_80-55-06` | 290 °C | makeitfrom-com-6 |
| `glass` | 110 °C | corning-glass-works-1 |
| `lowalloysteel/aisi_4130/hot`, `lowalloysteel/aisi_4130/stress_rel`, `lowalloysteel/aisi_4130/annealed`, `lowalloysteel/aisi_4130/norm` | 420 °C | makeitfrom-com-9 |
| `lowalloysteel/aisi_4140/hot`, `lowalloysteel/aisi_4140/stress_rel`, `lowalloysteel/aisi_4140/annealed`, `lowalloysteel/aisi_4140/norm` | 420 °C | makeitfrom-com-10 |
| `lowalloysteel/astm_a242/default` | 400 °C | makeitfrom-com-11 |
| `lowalloysteel/astm_a302/grade_a` | 410 °C | makeitfrom-com-12 |
| `lowalloysteel/astm_a302/grade_b` | 410 °C | makeitfrom-com-13 |
| `lowalloysteel/astm_a572/grade_50` | 400 °C | makeitfrom-com-14 |
| `lowalloysteel/astm_a588/default` | 410 °C | makeitfrom-com-15 |
| `nickelalloys/inconel_625/grade_1`, `nickelalloys/inconel_625/grade_2` | 982 °C | special-metals-1 |
| `nickelalloys/inconel_718/annealed_aged`, `nickelalloys/inconel_718/heat_treated` | 1300 °F | special-metals-2 |
| `nickelalloys/monel_400/annealed`, `nickelalloys/monel_400/hot`, `nickelalloys/monel_400/cold_worked`, `nickelalloys/monel_400/stress_rel` | 1000 °F | special-metals-3 |
| `panel/plywood_birch`, `panel/plywood_spruce` | 100 °C | finnish-forest-industrie-1 |
| `stainlesssteel/17-7ph/th1050` | 427 °C | upmet-1 |
| `stainlesssteel/a-286/default` | 816 °C | allegheny-ludlum-1 |
| `stainlesssteel/aisi_304/default`, `stainlesssteel/aisi_316/default` | 925 °C | ssina-1 |
| `stainlesssteel/aisi_316l/default` | 925 °C | azom-1 |
| `stainlesssteel/aisi_410/annealed`, `stainlesssteel/aisi_410/tempered` | 705 °C | ssina-1 |
| `stainlesssteel/aisi_430/default` | 815 °C | ssina-1 |
| `stainlesssteel/alloy_2205/default` | 600 °F | rolled-alloys-1 |
| `titanium/pure/grade_2` | 425 °C | timet-1 |
| `titanium/ti-6al-4v/grade_5` | 750 °F | rolled-alloys-2 |

Sources:

- `allegheny-ludlum-1`: Allegheny Ludlum - Altemp A286 Alloy Technical Data Blue Sheet (copy hosted by PPPL NCSX project), https://ncsx.pppl.gov/NCSX_Engineering/ModCoil_TF-Coil_VVSA_Fab/Jobs1451_1459_1408/003-Modular%20Coils/003-Type%20C%20Coil/C1/Bolts/al286.pdf
- `austral-wright-metals-1`: Austral Wright Metals - Aluminium Alloy 5083 technical data, https://www.australwright.com.au/technical-data/advice/aluminium/aluminium-alloy-5083/
- `azom-1`: AZoM - Stainless Steel - Grade 316L - Properties, Fabrication and Applications (UNS S31603), https://www.azom.com/article.aspx?ArticleID=2382
- `corning-glass-works-1`: Corning Glass Works - Properties of Selected Commercial Glasses (1971, scanned; hosted by lamptech.co.uk), https://www.lamptech.co.uk/Documents/Components/Corning%20-%20Glass%20Properties%20-%201971%20US.pdf
- `finnish-forest-industrie-1`: Finnish Forest Industries Federation - Handbook of Finnish Plywood (2002, hosted by Koskisen), 3.4 Useable temperature range, https://koskisen.fi/wp-content/uploads/materials/Handbook-of-Finnish-Plywood.pdf
- `makeitfrom-com-1`: MakeItFrom.com - SAE-AISI 1020 (S20C, G10200) Carbon Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260414090143/https://www.makeitfrom.com/material-properties/SAE-AISI-1020-S20C-G10200-Carbon-Steel
- `makeitfrom-com-10`: MakeItFrom.com - SAE-AISI 4140 (SCM440, G41400) Cr-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260416181057/https://www.makeitfrom.com/material-properties/SAE-AISI-4140-SCM440-G41400-Cr-Mo-Steel
- `makeitfrom-com-11`: MakeItFrom.com - ASTM A242 HSLA Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260518151831/https://www.makeitfrom.com/material-properties/ASTM-A242-HSLA-Steel
- `makeitfrom-com-12`: MakeItFrom.com - ASTM A302 Grade A Mn-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20240914005125/https://www.makeitfrom.com/material-properties/ASTM-A302-Grade-A-Mn-Mo-Steel
- `makeitfrom-com-13`: MakeItFrom.com - ASTM A302 Grade B Mn-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260413084044/https://www.makeitfrom.com/material-properties/ASTM-A302-Grade-B-Mn-Mo-Steel
- `makeitfrom-com-14`: MakeItFrom.com - ASTM A572 Grade 50 (S 355 GP) HSLA Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250815124452/https://www.makeitfrom.com/material-properties/ASTM-A572-Grade-50-S-355-GP-HSLA-Steel
- `makeitfrom-com-15`: MakeItFrom.com - ASTM A588 HSLA Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260214072125/https://www.makeitfrom.com/material-properties/ASTM-A588-HSLA-Steel
- `makeitfrom-com-2`: MakeItFrom.com - SAE-AISI 1045 (S45C, G10450) Carbon Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250810140155/https://www.makeitfrom.com/material-properties/SAE-AISI-1045-S45C-G10450-Carbon-Steel
- `makeitfrom-com-3`: MakeItFrom.com - ASTM A36 (SS400, S275) Structural Carbon Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260204021403/https://www.makeitfrom.com/material-properties/ASTM-A36-SS400-S275-Structural-Carbon-Steel
- `makeitfrom-com-4`: MakeItFrom.com - ASTM Grade 60-40-18 (SAE D4018, ISO 400-18, EN-JS 1025) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260905051107/https://www.makeitfrom.com/material-properties/ASTM-Grade-60-40-18-SAE-D4018-ISO-400-18-EN-JS-1025-Ductile-Cast-Iron
- `makeitfrom-com-5`: MakeItFrom.com - ASTM Grade 65-45-12 (SAE D4512, ISO 450-10) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250815121130/https://www.makeitfrom.com/material-properties/ASTM-Grade-65-45-12-SAE-D4512-ISO-450-10-Ductile-Cast-Iron
- `makeitfrom-com-6`: MakeItFrom.com - ASTM Grade 80-55-06 (SAE D5506) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260414095850/https://www.makeitfrom.com/material-properties/ASTM-Grade-80-55-06-SAE-D5506-Ductile-Cast-Iron
- `makeitfrom-com-7`: MakeItFrom.com - ASTM Grade 100-70-03 (SAE D7003, ISO 700-2, EN-JS 1070) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20260412054342/https://www.makeitfrom.com/material-properties/ASTM-Grade-100-70-03-SAE-D7003-ISO-700-2-EN-JS-1070-Ductile-Cast-Iron
- `makeitfrom-com-8`: MakeItFrom.com - ASTM Grade 120-90-02 (ISO 800-2, EN-JS 1080) Ductile Cast Iron (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250814082112/https://www.makeitfrom.com/material-properties/ASTM-Grade-120-90-02-ISO-800-2-EN-JS-1080-Ductile-Cast-Iron
- `makeitfrom-com-9`: MakeItFrom.com - SAE-AISI 4130 (SCM430, G41300) Cr-Mo Steel (read via Internet Archive snapshot; makeitfrom.com refuses automated fetching), https://web.archive.org/web/20250709050136/https://www.makeitfrom.com/material-properties/SAE-AISI-4130-SCM430-G41300-Cr-Mo-Steel
- `rolled-alloys-1`: Rolled Alloys - 2205 Duplex Stainless Data Sheet, https://www.rolledalloys.com/wp-content/uploads/2022/07/2205_Duplex_Stainless_DataSheet_RolledAlloys.pdf
- `rolled-alloys-2`: Rolled Alloys - Ti 6Al-4V Data Sheet, https://www.rolledalloys.ca/wp-content/uploads/6AL4V_Data-sheet.pdf
- `special-metals-1`: Special Metals - INCONEL alloy 625 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/inconel/inconel-alloy-625.pdf
- `special-metals-2`: Special Metals - INCONEL alloy 718 technical bulletin (SMC-045), https://www.specialmetals.com/documents/technical-bulletins/inconel/inconel-alloy-718.pdf
- `special-metals-3`: Special Metals - MONEL alloy 400 technical bulletin, https://www.specialmetals.com/documents/technical-bulletins/monel-alloy-400.pdf
- `ssina-1`: SSINA (Specialty Steel Industry of North America) - Composition/Properties, Table 2: Generally Accepted Service Temperatures, https://www.ssina.com/?p=1291
- `timet-1`: TIMET - TIMETAL 50A (ASTM Grade 2) datasheet, https://www.timet.com/documents/datasheets/cp-grades/timetal-50a.pdf
- `upmet-1`: UPMET - Datasheet for 17-7 PH Stainless Steel Sheet, Plate & Coil - AMS 5528, https://www.upmet.com/sites/default/files/products/datasheet/17-7-ph-datasheet.pdf

**Missing** (84): `aluminum/2014/t6`, `aluminum/2014/t651`, `aluminum/2024/t4`, `aluminum/5052/h32`, `aluminum/6061/t4`, `aluminum/6061/t6`, `aluminum/7075/t6`, `aluminum/7075/t651`, `carbonsteel/astm_a516/default`, `castiron/astm_a159/g1800`, `castiron/astm_a159/g2500`, `castiron/astm_a159/g3000`, `castiron/astm_a159/g3500`, `castiron/astm_a159/g4000`, `copper/70_30_copper-nickel/annealed`, `copper/70_30_copper-nickel/cold_worked`, `copper/90_10_copper-nickel/annealed`, `copper/90_10_copper-nickel/cold_worked`, `copper/aluminum_bronze/default`, `copper/beryllium_copper/heat_treated`, `copper/beryllium_copper/precipiation_heat_treated`, `copper/nickel_aluminum_bronze_632/annealed`, `copper/nickel_aluminum_bronze_632/quenched_hardened`, `lowalloysteel/astm_a514/tempered`, `lowalloysteel/astm_a517/grade_f`, `lowalloysteel/astm_a533/class_1`, `lowalloysteel/astm_a533/class_2`, `lowalloysteel/astm_a533/class_3`, `lowalloysteel/astm_a633/grade_e`, `lowalloysteel/astm_a656/grade_50`, `lowalloysteel/astm_a656/grade_60`, `lowalloysteel/astm_a656/grade_70`, `lowalloysteel/astm_a656/grade_80`, `lowalloysteel/astm_a656/grade_100`, `lowalloysteel/astm_a710/grade_a`, `lowalloysteel/hy-80/default`, `lowalloysteel/hy-100/default`, `nickelalloys/hastelloy_c-276/annealed`, `nickelalloys/inconel_686/grade_1`, `nickelalloys/inconel_686/grade_2`, `nickelalloys/inconel_686/grade_3`, `nickelalloys/inconel_725/annealed`, `nickelalloys/inconel_725/annealed_aged`, `nickelalloys/monel_k-500/annealed_aged`, `nickelalloys/monel_k-500/cold_worked_aged`, `stainlesssteel/aisi_201/default`, `stainlesssteel/aisi_202/default`, `stainlesssteel/aisi_302/default`, `stainlesssteel/aisi_304l/default`, `stainlesssteel/aisi_405/default`, `stainlesssteel/aisi_446/default`, `stainlesssteel/15-5ph/h900`, `stainlesssteel/15-5ph/h1025`, `stainlesssteel/15-5ph/h1150`, `stainlesssteel/17-4ph/h900`, `stainlesssteel/17-4ph/h1025`, `stainlesssteel/17-4ph/h1150`, `stainlesssteel/ferrallium_225/default`, `titanium/ti-5al-2_5sn/annealed`, `titanium/ti-6al-4v_eli/grade_23`, `titanium/ti-5-1-1-1/grade_32`, `panel/chipboard`, `panel/mdf_raw`, `panel/osb3`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `wood/beech`, `wood/birch`, `wood/cedar`, `wood/cherry`, `wood/douglas_fir`, `wood/eucalyptus`, `wood/maple`, `wood/oak`, `wood/pine`, `wood/teak`, `wood/walnut`, `copper`, `brass`, `water`, `resin_standard`, `carbon_fiber`, `wood_balsa`, `wood_spruce`.

## Young's modulus

| Entries | Value | Source |
|---|---|---|
| `3dprinting/abs/default` | 2247 MPa | polymaker-polylite-abs-1 |
| `3dprinting/asa/default` | 2379 MPa | polymaker-polylite-asa-1 |
| `3dprinting/hips/default` | 1800 MPa | ineos-styrolution-1 |
| `3dprinting/nylon/default` | 1200 MPa | basf-1 |
| `3dprinting/petg/default` | 1684 MPa | polymaker-polymax-petg-1 |
| `3dprinting/pla/default` | 3427 MPa | polymaker-polylite-pla-1 |
| `3dprinting/polycarbonate/default` | 2400 MPa | covestro-1 |
| `brass` | 16000 ksi | copper-development-assoc-2 |
| `copper` | 17000 ksi | copper-development-assoc-1 |
| `glass` | 72 GPa | pilkington-north-america-1 |
| `panel/chipboard` | 1600 MPa | swiss-krono-1 |
| `panel/mdf_raw` | 2200 MPa | swiss-krono-2 |
| `panel/osb3` | 4930 MPa | sonae-arauco-1 |
| `panel/plywood_birch` | 10048 MPa | finnish-forest-industrie-1 |
| `panel/plywood_eucalyptus` | 4922 MPa | guangxi-fushui-jinlun-wo-1 |
| `panel/plywood_pine` | 10500 MPa | ibuilt-1 |
| `panel/plywood_spruce` | 8170 MPa | finnish-forest-industrie-2 |
| `resin_standard` | 2675 MPa | formlabs-1 |

Sources:

- `copper-development-assoc-1`: Copper Development Association - alloys.copper.org, C11000 data, https://alloys.copper.org/alloy/C11000
- `copper-development-assoc-2`: Copper Development Association - alloys.copper.org, C26000 data, https://alloys.copper.org/alloy/C26000
- `covestro-1`: Covestro - Makrolon 2405 product data sheet (ISO values; copy hosted by OKW), https://www.okw.ch/it/PC/RW_Makrolon_2405_en.pdf
- `basf-1`: BASF - Ultramid B3S R03 Uncolored (polyamide 6) product page, tensile modulus conditioned in room air (3500 MPa when dry), ISO 527-1/-2, https://products-asia.basf.com/products/ultramid-b3s-r03-uncolored-polyamide
- `polymaker-polylite-abs-1`: Polymaker - PolyLite ABS technical data sheet V5.5 (file PolyLite_ABS_TDS_EN_V5.4.pdf), Young's modulus (X-Y), ISO 527, GB/T 1040, specimens printed with 2 shells, 3 top and bottom layers and 100 % infill, https://cdn.shopify.com/s/files/1/0548/7299/7945/files/PolyLite_ABS_TDS_EN_V5.4.pdf
- `polymaker-polylite-asa-1`: Polymaker - PolyLite ASA technical data sheet V6.0 (file PolyLite_ASA_TDS_EN_V5.4.pdf), Young's modulus (X-Y), ISO 527, GB/T 1040, specimens printed with 2 shells, 3 top and bottom layers and 100 % infill, https://cdn.shopify.com/s/files/1/0548/7299/7945/files/PolyLite_ASA_TDS_EN_V5.4.pdf
- `polymaker-polylite-pla-1`: Polymaker - PolyLite PLA technical data sheet V5.4, Young's modulus (X-Y), ISO 527, GB/T 1040, specimens printed with 2 shells, 3 top and bottom layers and 100 % infill, https://cdn.shopify.com/s/files/1/0548/7299/7945/files/PolyLite_PLA_TDS_EN_V5.4.pdf
- `polymaker-polymax-petg-1`: Polymaker - PolyMax PETG technical data sheet V5.4, Young's modulus (X-Y), ISO 527, https://cdn.shopify.com/s/files/1/0548/7299/7945/files/PolyMax_PETG_TDS_EN_V5.4.pdf
- `finnish-forest-industrie-1`: Finnish Forest Industries Federation - Handbook of Finnish Plywood (2002, hosted by Koskisen), Table 3-2, https://koskisen.fi/wp-content/uploads/materials/Handbook-of-Finnish-Plywood.pdf
- `finnish-forest-industrie-2`: Finnish Forest Industries Federation - Handbook of Finnish Plywood (2002, hosted by Koskisen), Tables 3-5/3-6, https://koskisen.fi/wp-content/uploads/materials/Handbook-of-Finnish-Plywood.pdf
- `formlabs-1`: Formlabs - Grey Resin V5 store page, Material Properties table, https://formlabs.com/store/materials/grey-resin/
- `guangxi-fushui-jinlun-wo-1`: Guangxi Fushui Jinlun Woods Co. - Declaration of Performance FSJL-DoP-Plywood-2022001, Eucalyptus throughout hardwood plywood 3.6-5.5 mm (EN 636-2), via Kingfisher/diy.com, https://media.diy.com/is/content/Kingfisher/5022652849849_DOP_ENpdf
- `ibuilt-1`: IBuilt - Structural Plywood Guide (August 2023), sold by Bunnings, https://media.bunnings.com.au/api/public/content/e7bfec9f66d0471188b8265c017ddaa6
- `ineos-styrolution-1`: INEOS Styrolution - Styrolution PS 486N (High Impact Polystyrene) data sheet (copy hosted by Shanghai Susheng), https://sushengpolymer.com/media/pdf/bsuFCg_Styrolution-PS-486N.pdf
- `pilkington-north-america-1`: Pilkington North America - Technical Bulletin ATS-129 Properties of Soda-Lime Silica Float Glass (04/2025), https://www.pilkington.com/-/media/pilkington/site-content/usa/window-manufacturers/technical-bulletins/ats-129---properties-of-soda-lime-silica-float-glass.pdf
- `sonae-arauco-1`: Sonae Arauco - AGEPAN OSB 3 Ecoboard technical datasheet (May 2025), https://www.sonaearauco.com/media/vfbdvmt5/en-tds-agepan_osb_3_ecoboard.pdf
- `swiss-krono-1`: SWISS KRONO - SWISSSPAN P2 product datasheet 10173_EN (2021), https://www.swisskrono.com/fileadmin/esign/SWISSSPAN-P2_ProductDatasheet_10173_EN_352799.pdf
- `swiss-krono-2`: SWISS KRONO - SWISSMDF product datasheet 10186_ES (2021, Spanish edition), https://www.swisskrono.com/fileadmin/esign/SWISSMDF_HojaDeDatosDeProducto_10186_ES_348567.pdf

**Missing** (4): `water`, `carbon_fiber`, `wood_balsa`, `wood_spruce`.

## Poisson's ratio

| Entries | Value | Source |
|---|---|---|
| `3dprinting/abs/default` | 0.35 | professional-plastics-1 |
| `3dprinting/asa/default` | 0.367 | nanyang-technological-university-1 |
| `3dprinting/nylon/default` | 0.39 | professional-plastics-1 |
| `3dprinting/petg/default` | 0.4 | kaunas-university-of-technology-1 |
| `3dprinting/pla/default` | 0.35 | forward-am-1 |
| `3dprinting/polycarbonate/default` | 0.37 | professional-plastics-1 |
| `brass` | 0.33 | austral-wright-metals-2 |
| `copper` | 0.33 | austral-wright-metals-1 |
| `glass` | 0.22 | pilkington-north-america-1 |
| `panel/chipboard` | 0.3 | ganev-2003 |
| `panel/mdf_raw` | 0.275 | yoshihara-2011 |
| `panel/osb3` | 0.318 | zou-2023 |
| `panel/plywood_birch`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `panel/plywood_spruce` | 0.1 | guan-2016-plywood |
| `wood/birch`, `wood/cedar`, `wood/cherry`, `wood/douglas_fir`, `wood/maple`, `wood/oak`, `wood/walnut` | 0.33 | mitcad-wood-assumption |

The woods' value is an assumption, not a measured one. A study calculates
wood as equally stiff in every direction. The measured ratios belong to a
calculation with a stiffness of its own along, around and across the
grain: in MitCad's, walnut's 0.495 would make wood held at its sides 34
times stiffer than its Young's modulus instead of 1.5 times. The measured
ratios along the grain and across the growth rings (µLR,
`usda-forest-products-lab-1`), kept for a calculation that can use them:
birch 0.426, cedar 0.378, cherry 0.392, Douglas fir 0.292, maple 0.424,
oak 0.369, walnut 0.495.

The panels' values are of mitcad#7998. Plywood stretched along its face
grain hardly narrows, as the plies across hold it: the product of its two
in-plane ratios is taken as 0.01 in tests of panels, which is 0.1 each way
in a study that calculates the panel as equally stiff in every direction.
OSB's is the one along the board (0.170 across it). Chipboard's is the
nominal value models use; measured ones run from 0.17 to 0.41.

Sources:

- `austral-wright-metals-1`: Austral Wright Metals - ETP Copper Alloy C11000 technical data, https://www.australwright.com.au/technical-data/alloys/copper-brass/c11000-etp-copper/
- `austral-wright-metals-2`: Austral Wright Metals - Copper Alloys 70-30 Brass UNS C26000 technical data, https://www.australwright.com.au/technical-data/alloys/copper-brass/c26000-70-30-brass/
- `forward-am-1`: Forward AM (BASF) - Ultrafuse PLA Extended TDS, version 1.4 (link via MatterHackers), https://www.matterhackers.com/r/u8sJ8y
- `kaunas-university-of-technology-1`: Kaunas University of Technology, J. Ciganas and G. Janušas - Investigation of Dynamic Mechanical Properties of PETG Thermoplastic (2023), Table 1 (sheet and filament PETG; the slides do not say how the ratio was found, and their bulk and shear moduli agree with it; read 22.12.2026), https://mechanic.ktu.edu/wp-content/uploads/sites/296/2023/05/P.5.pdf
- `mitcad-wood-assumption`: MitCad's assumption for wood as equally stiff in every direction (above)
- `nanyang-technological-university-1`: Nanyang Technological University, Y. L. Yap, W. Toh et al. - Finite element analysis of 3D-printed acrylonitrile styrene acrylate (ASA) with ultrasonic material characterization, International Journal of Computational Materials Science and Engineering, Table 4: ν12 0.367 ± 0.009 measured with strain gauges on printed specimens, raster 0°/90° (0.349 with the raster 0°; read 22.12.2026), https://dr.ntu.edu.sg/server/api/core/bitstreams/4f758a95-e70a-4056-8d0e-f72ba5f80ffa/content
- `pilkington-north-america-1`: Pilkington North America - Technical Bulletin ATS-129 Properties of Soda-Lime Silica Float Glass (04/2025), https://www.pilkington.com/-/media/pilkington/site-content/usa/window-manufacturers/technical-bulletins/ats-129---properties-of-soda-lime-silica-float-glass.pdf
- `professional-plastics-1`: Professional Plastics - Mechanical Properties of Plastic Materials (table), https://www.professionalplastics.com/professionalplastics/content/downloads/MechanicalPropertiesofPlastics.pdf
- `usda-forest-products-lab-1`: USDA Forest Products Laboratory - Wood Handbook FPL-GTR-190 (2010), Chapter 5 Mechanical Properties of Wood, Table 5-2 (verbatim reproduction in CED Engineering course S04-019; FPL's own server refused automated download), https://www.cedengineering.com/userfiles/S04-019%20-%20Wood%20as%20An%20Engineering%20Material%20-%20Mechanical%20Properties%20of%20Wood%20-%20US.pdf

- `ganev-2003`, `guan-2016-plywood`, `yoshihara-2011`, `zou-2023`: the papers `core/model-leaves/data/poissons_ratio.json` names, with their tables and addresses (read 29.12.2026)

**Missing** (11): `3dprinting/hips/default`, `wood/beech`, `wood/eucalyptus`, `wood/pine`, `wood/teak`, `water`, `resin_standard`, `carbon_fiber`, `wood_balsa`, `wood_spruce`, `pom`.

## Yield strength

| Entries | Value | Source |
|---|---|---|
| `3dprinting/hips/default` | 24 MPa | ineos-styrolution-1 |
| `3dprinting/nylon/default` | 45 MPa | basf-1 |
| `3dprinting/petg/default` | 50 MPa | eastman-1 |
| `3dprinting/pla/default` | 49.5 MPa | ultimaker-1 |
| `3dprinting/polycarbonate/default` | 65 MPa | covestro-1 |
| `brass` | 15 ksi | copper-development-assoc-2 |
| `copper` | 10 ksi | copper-development-assoc-1 |

Sources:

- `copper-development-assoc-1`: Copper Development Association - alloys.copper.org, C11000 data, https://alloys.copper.org/alloy/C11000
- `copper-development-assoc-2`: Copper Development Association - alloys.copper.org, C26000 data, https://alloys.copper.org/alloy/C26000
- `covestro-1`: Covestro - Makrolon 2405 product data sheet (ISO values; copy hosted by OKW), https://www.okw.ch/it/PC/RW_Makrolon_2405_en.pdf
- `eastman-1`: Eastman - Eastar copolyester 6763 Technical Data Sheet (copy hosted by a distributor), https://irp.cdn-website.com/111de763/files/uploaded/Eastman+Eastar-6763-copolyester+TDS.pdf
- `basf-1`: BASF - Ultramid B3S R03 Uncolored (polyamide 6) product page, yield stress conditioned in room air (90 MPa when dry), ISO 527-1/-2, https://products-asia.basf.com/products/ultramid-b3s-r03-uncolored-polyamide
- `ineos-styrolution-1`: INEOS Styrolution - Styrolution PS 486N (High Impact Polystyrene) data sheet (copy hosted by Shanghai Susheng), https://sushengpolymer.com/media/pdf/bsuFCg_Styrolution-PS-486N.pdf
- `ultimaker-1`: Ultimaker - PLA technical data sheet version 3.006 (28/02/2017), tensile stress at yield, ISO 527, specimens printed flat at 90 % infill, https://www.utwente.nl/en/rpl/Data%20sheets/Ultimaker%203/PLA.pdf

**Missing** (31): `castiron/astm_a159/g1800`, `castiron/astm_a159/g2500`, `castiron/astm_a159/g3000`, `castiron/astm_a159/g3500`, `castiron/astm_a159/g4000`, `3dprinting/abs/default`, `3dprinting/asa/default`, `panel/chipboard`, `panel/mdf_raw`, `panel/osb3`, `panel/plywood_birch`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `panel/plywood_spruce`, `wood/beech`, `wood/birch`, `wood/cedar`, `wood/cherry`, `wood/douglas_fir`, `wood/eucalyptus`, `wood/maple`, `wood/oak`, `wood/pine`, `wood/teak`, `wood/walnut`, `glass`, `water`, `resin_standard`, `carbon_fiber`, `wood_balsa`, `wood_spruce`.

## Tensile strength

| Entries | Value | Source |
|---|---|---|
| `brass` | 47 ksi | copper-development-assoc-2 |
| `copper` | 32 ksi | copper-development-assoc-1 |
| `glass` | 41 MPa | pilkington-north-america-1 |
| `resin_standard` | 62 MPa | formlabs-1 |

Sources:

- `copper-development-assoc-1`: Copper Development Association - alloys.copper.org, C11000 data, https://alloys.copper.org/alloy/C11000
- `copper-development-assoc-2`: Copper Development Association - alloys.copper.org, C26000 data, https://alloys.copper.org/alloy/C26000
- `formlabs-1`: Formlabs - Grey Resin V5 store page, Material Properties table, https://formlabs.com/store/materials/grey-resin/
- `pilkington-north-america-1`: Pilkington North America - Technical Bulletin ATS-129 Properties of Soda-Lime Silica Float Glass (04/2025), https://www.pilkington.com/-/media/pilkington/site-content/usa/window-manufacturers/technical-bulletins/ats-129---properties-of-soda-lime-silica-float-glass.pdf

**Missing** (25): `lowalloysteel/astm_a533/class_3`, `lowalloysteel/hy-80/default`, `lowalloysteel/hy-100/default`, `panel/chipboard`, `panel/mdf_raw`, `panel/osb3`, `panel/plywood_birch`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `panel/plywood_spruce`, `wood/beech`, `wood/birch`, `wood/cedar`, `wood/cherry`, `wood/douglas_fir`, `wood/eucalyptus`, `wood/maple`, `wood/oak`, `wood/pine`, `wood/teak`, `wood/walnut`, `water`, `carbon_fiber`, `wood_balsa`, `wood_spruce`.

## Elongation at break

| Entries | Value | Source |
|---|---|---|
| `3dprinting/abs/default` | 45 % | professional-plastics-1 |
| `3dprinting/asa/default` | 8 % | ineos-styrolution-1 |
| `3dprinting/hips/default` | 35 % | s-polytec-1 |
| `3dprinting/nylon/default` | 90 % | engineering-toolbox-1 |
| `3dprinting/petg/default` | 100 % | eastman-1 |
| `3dprinting/polycarbonate/default` | 125 % | covestro-1 |
| `brass` | 62 % | copper-development-assoc-2 |
| `copper` | 45 % | copper-development-assoc-1 |
| `resin_standard` | 13 % | formlabs-1 |

Sources:

- `copper-development-assoc-1`: Copper Development Association - alloys.copper.org, C11000 data, https://alloys.copper.org/alloy/C11000
- `copper-development-assoc-2`: Copper Development Association - alloys.copper.org, C26000 data, https://alloys.copper.org/alloy/C26000
- `covestro-1`: Covestro - Makrolon 2405 product data sheet (ISO values; copy hosted by OKW), https://www.okw.ch/it/PC/RW_Makrolon_2405_en.pdf
- `eastman-1`: Eastman - Eastar copolyester 6763 Technical Data Sheet (copy hosted by a distributor), https://irp.cdn-website.com/111de763/files/uploaded/Eastman+Eastar-6763-copolyester+TDS.pdf
- `engineering-toolbox-1`: Engineering ToolBox - Polymers - Physical Properties, https://www.engineeringtoolbox.com/polymer-properties-d_1222.html
- `formlabs-1`: Formlabs - Grey Resin V5 store page, Material Properties table, https://formlabs.com/store/materials/grey-resin/
- `ineos-styrolution-1`: INEOS Styrolution - Luran S 757R (ASA) technical data sheet, revision 12/12/2018 (copy hosted by plasticker.de), https://plasticker.de/docs/recybase/35956_1735808178.pdf
- `professional-plastics-1`: Professional Plastics - Mechanical Properties of Plastic Materials (table), https://www.professionalplastics.com/professionalplastics/content/downloads/MechanicalPropertiesofPlastics.pdf
- `s-polytec-1`: S-Polytec - Technical Data Sheet Polystyrene sheets (high impact polystyrene), https://www.s-polytec.de/media/attachment/file/d/a/data_sheet_ps-sheets.pdf

**Missing** (28): `castiron/astm_a159/g1800`, `castiron/astm_a159/g2500`, `castiron/astm_a159/g3000`, `castiron/astm_a159/g3500`, `castiron/astm_a159/g4000`, `panel/chipboard`, `panel/mdf_raw`, `panel/osb3`, `panel/plywood_birch`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `panel/plywood_spruce`, `wood/beech`, `wood/birch`, `wood/cedar`, `wood/cherry`, `wood/douglas_fir`, `wood/eucalyptus`, `wood/maple`, `wood/oak`, `wood/pine`, `wood/teak`, `wood/walnut`, `glass`, `water`, `carbon_fiber`, `wood_balsa`, `wood_spruce`.

## Tensile strength along layers

A printed part's tensile strength along its layers, the material's own
strength in a Print Strength study: "Tensile strength (X-Y)" of the same
data sheets and specimens as the strength across the layers below (ISO
527, 100 % infill; read 23.12.2026). The entries' tensile strength above is
the raw plastic's (PLA 65, PETG 53, ABS 40, ASA 55 MPa). PETG's sheet is of
a toughened grade.

| Entries | Value | Source |
|---|---|---|
| `3dprinting/abs/default` | 33.4 MPa | polymaker-polylite-abs-1 |
| `3dprinting/asa/default` | 43.8 MPa | polymaker-polylite-asa-1 |
| `3dprinting/petg/default` | 37.9 MPa | polymaker-polymax-petg-1 |
| `3dprinting/pla/default` | 52.3 MPa | polymaker-polylite-pla-1 |

Sources: as for the tensile strength across layers.

**Missing** (3): `3dprinting/hips/default`, `3dprinting/nylon/default`, `3dprinting/polycarbonate/default`.

## Tensile strength across layers (mitcad#5986)

A printed part's tensile strength along the build direction, the layer
adhesion of a Print Strength study, from specimens printed and pulled
across their layers (a filament maker's data sheet; read 22.12.2026).
Only the printing materials take it.

| Entries | Value | Source |
|---|---|---|
| `3dprinting/abs/default` | 29.7 MPa | polymaker-polylite-abs-1 |
| `3dprinting/asa/default` | 32 MPa | polymaker-polylite-asa-1 |
| `3dprinting/petg/default` | 29.4 MPa | polymaker-polymax-petg-1 |
| `3dprinting/pla/default` | 40.5 MPa | polymaker-polylite-pla-1 |

Sources:

- `polymaker-polylite-abs-1`: Polymaker - PolyLite ABS technical data sheet V5.5 (file PolyLite_ABS_TDS_EN_V5.4.pdf), ISO 527, GB/T 1040, specimens printed with 2 shells, 3 top and bottom layers and 100 % infill, https://cdn.shopify.com/s/files/1/0548/7299/7945/files/PolyLite_ABS_TDS_EN_V5.4.pdf
- `polymaker-polylite-asa-1`: Polymaker - PolyLite ASA technical data sheet V6.0 (file PolyLite_ASA_TDS_EN_V5.4.pdf), same tests and specimens, https://cdn.shopify.com/s/files/1/0548/7299/7945/files/PolyLite_ASA_TDS_EN_V5.4.pdf
- `polymaker-polylite-pla-1`: Polymaker - PolyLite PLA technical data sheet V5.4, same tests and specimens, https://cdn.shopify.com/s/files/1/0548/7299/7945/files/PolyLite_PLA_TDS_EN_V5.4.pdf
- `polymaker-polymax-petg-1`: Polymaker - PolyMax PETG technical data sheet V5.4, ISO 527, https://cdn.shopify.com/s/files/1/0548/7299/7945/files/PolyMax_PETG_TDS_EN_V5.4.pdf

**Missing** (3): `3dprinting/hips/default`, `3dprinting/nylon/default`, `3dprinting/polycarbonate/default`.

## Young's modulus across layers (mitcad#5986)

A printed part's Young's modulus along the build direction, the Print
Strength study's transversely isotropic solid, from the same data sheets
and specimens as the tensile strength across layers. The entry's Young's
modulus above is the same data sheet's along the layers, so all four are
stiffer along their layers than across them.

| Entries | Value | Source |
|---|---|---|
| `3dprinting/abs/default` | 2080.9 MPa | polymaker-polylite-abs-1 |
| `3dprinting/asa/default` | 1965 MPa | polymaker-polylite-asa-1 |
| `3dprinting/petg/default` | 1603 MPa | polymaker-polymax-petg-1 |
| `3dprinting/pla/default` | 3064.9 MPa | polymaker-polylite-pla-1 |

Sources: as for the tensile strength across layers.

**Missing** (3): `3dprinting/hips/default`, `3dprinting/nylon/default`, `3dprinting/polycarbonate/default`.

## Loss factor (mitcad#7998)

The share of a swing's energy the material turns into heat in each radian of
it, near room temperature: twice the share of critical damping, the
logarithmic decrement divided by π. It is the bare material's. A finished
part damps more, by its joints, glue, screws and paint, most of all one of
metal.

| Entries | Value | Source |
|---|---|---|
| `aluminum/…` (11) | 0.00001 | nptel-1 |
| `carbonsteel/…` (12), `lowalloysteel/…` (27), `stainlesssteel/…` (22), `steel_1040` | 0.001 | nptel-1 |
| `castiron/…` (10) | 0.01 | nptel-1 |
| `brass` | 0.0001 | nptel-1 |
| `3dprinting/abs/default` | 0.0118 | he-2023 |
| `panel/chipboard` | 0.0282 | guan-2016-chipboard |
| `panel/mdf_raw` | 0.0253 | guan-2016-mdf |
| `panel/osb3` | 0.0282 | mitcad-osb-assumption |
| `panel/plywood_…` (4) | 0.016 | guan-2016-plywood |
| `wood/…` (11), `wood_balsa`, `wood_spruce` | 0.0142 | usda-wood-handbook |

- **Metals:** the source gives the order of size only (10⁻⁵, 10⁻⁴, 10⁻³,
  10⁻²), one for each metal whatever its alloy.
- **Panels:** the means of full-size boards of four thicknesses: 0.021 to
  0.040 for particleboard, 0.021 to 0.030 for MDF, 0.013 to 0.023 for
  plywood of poplar veneer. That plywood of other woods damps as much is
  MitCad's assumption. No public measurement of OSB was found: it is assumed
  to damp as the particleboards.
- **Solid wood:** the handbook gives a range, a decrement from about 0.1
  (hot and moist) to less than 0.02 (hot and dry), and says that cool wood
  lies between. MitCad takes the geometric mean, 0.045, divided by π.
- **ABS:** printed specimens at 1 Hz.

Sources: `core/model-leaves/data/loss_factor.json` names each with its table
and address (read 29.12.2026).

**Missing** (42): the copper and nickel alloys, titanium, the other printing
materials, `copper`, `glass`, `water`, `resin_standard`, `carbon_fiber` and
`pom`.

## European grades (mitcad#7235)

The dataset's European grades, `core/model-leaves/data/european_materials.json`
(MitCad's own data, MIT), each as it is ordered: `S355J2`, `42CrMo4 +QT`,
`1.4301`, `EN AW-6082 T6`, `PA66-GF30`, `C24`. They are in the same exchange
format as the rest of the dataset; beside its `materials` the file has
`sources` and, for each entry, `details`: the look, the other names a search
finds it by (the material number, older names and the usual American
counterpart, a search word only that lends no value), for each value its
source and what it is, and the properties no public source gives.

How the values were read:

- Each value was read from its source (26.12.2026) and is as the source gives
  it, in the model's units. A second reader then read every value again from
  the source's place without seeing the first reading, and a script compared
  the two: all 489 values were the same in both. In ten the readers had
  written the size or the gauge length beside the value differently; those
  were read a third time, and seven of these notes corrected. Both readings of
  every value, with its source's key, are listed in
  [material-values-european-readings.txt](material-values-european-readings.txt).
- None is computed, guessed or taken from a similar grade. A source that gives
  one value for a named group the grade belongs to (all unalloyed and
  micro-alloyed steels, all structural steels S235 to S960, all aluminum
  alloys, all steels of a maker) counts as its source. A range is no value.
- **What a strength is.** A metal's yield strength, tensile strength and
  elongation are the least ones its standard or maker promises (`minimum`),
  for the sizes the entry's `reference` and the window name: thinner stock is
  often stronger and thicker weaker (S355J2 has 355 MPa up to 16 mm). The
  plastics' are typical ones of machined stock, but polyethylene's yield
  strength and polyethylene's and polypropylene's elongation, which the sheets
  give as least ones. The timbers' are characteristic ones (`characteristic`: 95 of
  100 pieces are stronger), along the grain. Every other value is a typical one.

Conditions worth knowing:

- **Timber** (C24, GL24h): every value is along the grain. Across it the wood
  is about thirty times softer and far weaker, so a study that takes it as
  equally stiff in every direction is right only for a load along the grain.
  Young's modulus is the mean one, the density the mean one.
- **Structural and pressure vessel steels:** the elongation is of
  the thicknesses its note names, along the rolling direction where the
  source gives two. P235GH's and P265GH's physical values were measured on a
  melt of each (their modulus and Poisson's ratio dynamically).
- **DC01:** its standard gives only the highest yield strength; the value here is
  the least one its maker allows for design. **DX51D+Z:** the values are of the
  steel without its zinc.
- **S355MC, S420MC, S500MC and S700MC:** Poisson's ratio is a maker's round
  figure for all its steels.
- **C15E and 11SMnPb30** are as cold drawn. **16MnCr5's** strengths are the
  core's after case hardening in a bar of 30 mm, by a standard since withdrawn: a
  guide only (a thicker bar has less).
- **Specific heat, 461 J/(kg·K)** of several steels: one figure at 20 °C for all
  unalloyed, micro-alloyed and low-alloy steels.
- **Gray iron** (EN-GJL): the least tensile strength of a separately cast sample of
  30 mm; a thick wall of a casting has less. The elongation is the lower end of a
  range. **Ductile iron** (EN-GJS): the conductivity is at 300 °C.
- **Stainless steels:** cold-rolled strip up to 8 mm; the expansion the mean of
  20 to 100 °C; the service temperature the highest their maker names for use.
- **Aluminum:** the strengths are of the thicknesses in the entry's reference; in
  7075 T651 they fall quickly in thicker plate. The service temperatures of 5083
  (against corrosion) and 7075 (against softening) are limits for long use.
  EN AC-42100 is a permanent mold casting, its strengths those of separately cast
  samples. Poisson's ratio is one figure for all aluminum alloys.
- **Copper alloys:** the temper is in the name (R250: at least 250 MPa).
- **Polyamides** are dry, as machined stock is measured. In room air they take up
  water and become softer and weaker (PA6 to about a third of its stiffness).

The number after a value is its source in the [list](#sources-of-the-european-grades) below.

### Structural, sheet and engineering steels

| Grade | Density, g/cm³ | Young's modulus, MPa | Poisson's ratio | Yield, MPa | Tensile, MPa | Elongation, % | Highest service temperature, °C | Expansion, µm/(m·°C) | Conductivity, W/(m·K) | Specific heat, J/(kg·K) | What the strengths are |
|---|---|---|---|---|---|---|---|---|---|---|---|
| S235JR<br>`en_steel/s235jr` | 7.85 [78] | 210000 [78] | 0.3 [38] | 235 [78] | 360 [78] | 26 [78] | – | 11.1 [78] | 54 [78] | 461 [78] | Hot rolled; least strengths, up to 16 mm thick |
| S275JR<br>`en_steel/s275jr` | 7.85 [2] | 210000 [40] | 0.3 [40] | 275 [58] | 410 [58] | 23 [58] | – | 12 [40] | 48 [2] | 461 [50] | Hot rolled; least strengths, up to 16 mm thick |
| S355J2<br>`en_steel/s355j2` | 7.85 [79] | 210000 [79] | 0.3 [41] | 355 [79] | 470 [79] | 22 [79] | – | 11.5 [79] | 48 [2] | 461 [79] | Hot rolled; least strengths, up to 16 mm thick |
| S355MC<br>`en_steel/s355mc` | 7.85 [83] | – | 0.3 [66] | 355 [59] | 430 [59] | 23 [59] | – | 12.5 [50] | – | 461 [50] | Thermomechanically rolled; least strengths |
| S420MC<br>`en_steel/s420mc` | 7.85 [83] | – | 0.3 [66] | 420 [59] | 480 [59] | 19 [59] | – | 12.5 [50] | – | 461 [50] | Thermomechanically rolled; least strengths |
| S500MC<br>`en_steel/s500mc` | 7.85 [83] | – | 0.3 [66] | 500 [59] | 550 [59] | 14 [59] | – | 12.5 [50] | – | 461 [50] | Thermomechanically rolled; least strengths |
| S700MC<br>`en_steel/s700mc` | 7.85 [80] | 212000 [80] | 0.3 [66] | 700 [80] | 750 [80] | 12 [80] | – | 12.5 [80] | 49.4 [80] | 461 [80] | Thermomechanically rolled; least strengths, up to 8 mm thick |
| DC01<br>`en_steel/dc01` | 7.85 [81] | 210000 [81] | 0.3 [66] | 140 [81] | 270 [81] | 28 [81] | – | 11.9 [81] | 48 [81] | 461 [81] | Cold rolled; least strengths |
| DX51D+Z<br>`en_steel/dx51d_z` | 7.85 [82] | 210000 [82] | 0.3 [66] | – | 270 [82] | 22 [82] | – | 12 [82] | 52.4 [82] | 461 [50] | Hot-dip galvanized; values of the steel; least strengths |
| P235GH<br>`en_steel/p235gh` | 7.852 [50] | 212000 [50] | 0.285 [50] | 235 [60] | 360 [60] | 24 [60] | – | 12.5 [50] | 47.5 [50] | 461 [50] | Normalized; least strengths, up to 16 mm thick |
| P265GH<br>`en_steel/p265gh` | 7.843 [50] | 212000 [50] | 0.285 [50] | 265 [60] | 410 [60] | 22 [60] | – | 12.5 [50] | 42.1 [50] | 461 [50] | Normalized; least strengths, up to 16 mm thick |
| C15E<br>`en_steel/c15e` | 7.8 [9] | 212000 [50] | 0.285 [50] | 280 [51] | 430 [51] | 9 [51] | – | 12.5 [50] | – | 461 [50] | Cold drawn, not case hardened; least strengths, 16 to 40 mm thick |
| C45 +N<br>`en_steel/c45/n` | 7.85 [62] | 210000 [44] | 0.3 [44] | 305 [57] | 580 [57] | 16 [57] | – | 11.5 [62] | – | 480 [62] | Normalized; least strengths, diameter 16 to 100 mm |
| C45 +QT<br>`en_steel/c45/qt` | 7.85 [62] | 210000 [44] | 0.3 [44] | 430 [57] | 650 [57] | 16 [57] | – | 11.5 [62] | – | 480 [62] | Quenched and tempered; least strengths, diameter 16 to 40 mm |
| 42CrMo4 +QT<br>`en_steel/42crmo4/qt` | 7.85 [88] | 212000 [88] | 0.3 [43] | 750 [88] | 1000 [88] | 11 [88] | – | 12.1 [88] | 45.1 [88] | 461 [88] | Quenched and tempered; least strengths, diameter 16 to 40 mm |
| 34CrNiMo6 +QT<br>`en_steel/34crnimo6/qt` | 7.829 [50] | 212000 [50] | 0.3 [42] | 900 [10] | 1100 [10] | 10 [10] | – | 12.1 [50] | 35.5 [50] | 461 [50] | Quenched and tempered; least strengths, diameter 16 to 40 mm |
| 16MnCr5<br>`en_steel/16mncr5` | 7.85 [87] | 212000 [87] | 0.3 [39] | 590 [11] | 780 [11] | 10 [11] | – | 12.1 [87] | 45.9 [87] | 461 [87] | Core after case hardening; least strengths, diameter 30 mm |
| 11SMnPb30<br>`en_steel/11smnpb30` | 7.85 [86] | 212000 [86] | 0.285 [50] | 375 [86] | 460 [86] | 8 [86] | – | 12.5 [86] | 57.5 [86] | 461 [86] | Cold drawn; least strengths, 16 to 40 mm thick |

### Stainless steels

| Grade | Density, g/cm³ | Young's modulus, MPa | Poisson's ratio | Yield, MPa | Tensile, MPa | Elongation, % | Highest service temperature, °C | Expansion, µm/(m·°C) | Conductivity, W/(m·K) | Specific heat, J/(kg·K) | What the strengths are |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1.4301<br>`en_stainless/1_4301` | 7.9 [26] | 200000 [26] | 0.3 [27] | 230 [26] | 540 [26] | 45 [26] | 550 [71] | 16 [37] | 15 [26] | 500 [26] | Cold-rolled strip, solution annealed; least strengths, up to 8 mm thick |
| 1.4307<br>`en_stainless/1_4307` | 7.9 [26] | 200000 [26] | 0.3 [27] | 220 [26] | 520 [26] | 45 [26] | 550 [72] | 16 [37] | 15 [26] | 500 [26] | Cold-rolled strip, solution annealed; least strengths, up to 8 mm thick |
| 1.4401<br>`en_stainless/1_4401` | 8 [26] | 200000 [26] | 0.3 [27] | 240 [26] | 530 [26] | 40 [26] | 550 [73] | 16 [37] | 15 [26] | 500 [26] | Cold-rolled strip, solution annealed; least strengths, up to 8 mm thick |
| 1.4404<br>`en_stainless/1_4404` | 8 [26] | 200000 [26] | 0.3 [27] | 240 [26] | 530 [26] | 40 [26] | 550 [74] | 16 [37] | 15 [26] | 500 [26] | Cold-rolled strip, solution annealed; least strengths, up to 8 mm thick |
| 1.4571<br>`en_stainless/1_4571` | 8 [26] | 200000 [26] | 0.3 [27] | 240 [26] | 540 [26] | 40 [26] | 550 [76] | 16.5 [37] | 15 [26] | 500 [26] | Cold-rolled strip, solution annealed; least strengths, up to 8 mm thick |
| 1.4016<br>`en_stainless/1_4016` | 7.7 [26] | 220000 [26] | – | 280 [26] | 450 [26] | 20 [26] | 400 [70] | 10 [37] | 25 [26] | 460 [26] | Cold-rolled strip, annealed; least strengths, up to 8 mm thick |
| 1.4462<br>`en_stainless/1_4462` | 7.8 [26] | 200000 [26] | 0.3 [27] | 500 [26] | 700 [26] | 20 [26] | 250 [75] | 13 [37] | 15 [26] | 500 [26] | Cold-rolled strip, solution annealed; least strengths, up to 8 mm thick |

### Cast irons

| Grade | Density, g/cm³ | Young's modulus, MPa | Poisson's ratio | Yield, MPa | Tensile, MPa | Elongation, % | Highest service temperature, °C | Expansion, µm/(m·°C) | Conductivity, W/(m·K) | Specific heat, J/(kg·K) | What the strengths are |
|---|---|---|---|---|---|---|---|---|---|---|---|
| EN-GJL-200<br>`en_castiron/en-gjl-200` | 7.15 [61] | – | 0.26 [61] | – | 200 [61] | 0.3 [61] | – | 11.7 [61] | 50 [61] | 460 [61] | Cast sample of 30 mm; least strengths |
| EN-GJL-250<br>`en_castiron/en-gjl-250` | 7.2 [61] | – | 0.26 [61] | – | 250 [61] | 0.3 [61] | – | 11.7 [61] | 48.5 [61] | 460 [61] | Cast sample of 30 mm; least strengths |
| EN-GJS-400-15<br>`en_castiron/en-gjs-400-15` | 7.1 [34] | 169000 [34] | – | 250 [34] | 400 [34] | 15 [34] | – | 12.5 [34] | 36.2 [8] | 515 [34] | As cast; least strengths, up to 30 mm thick |
| EN-GJS-500-7<br>`en_castiron/en-gjs-500-7` | 7.1 [34] | 169000 [34] | 0.275 [4] | 320 [34] | 500 [34] | 7 [34] | – | 12.5 [34] | 35.2 [4] | 515 [34] | As cast; least strengths, up to 30 mm thick |

### Aluminum alloys

| Grade | Density, g/cm³ | Young's modulus, MPa | Poisson's ratio | Yield, MPa | Tensile, MPa | Elongation, % | Highest service temperature, °C | Expansion, µm/(m·°C) | Conductivity, W/(m·K) | Specific heat, J/(kg·K) | What the strengths are |
|---|---|---|---|---|---|---|---|---|---|---|---|
| EN AW-1050A H14<br>`en_aluminum/en_aw-1050a/h14` | 2.7 [5] | 69000 [5] | 0.33 [28] | 85 [5] | 105 [5] | 2 [5] | – | 23.5 [5] | 229 [64] | 900 [5] | Sheet; least strengths, 0.5 to 1.5 mm thick |
| EN AW-5754 H22<br>`en_aluminum/en_aw-5754/h22` | 2.67 [5] | 70500 [5] | 0.33 [28] | 130 [35] | 220 [35] | 8 [35] | – | 23.9 [5] | 147 [65] | 900 [29] | Sheet; least strengths |
| EN AW-5083 H111<br>`en_aluminum/en_aw-5083/h111` | 2.66 [5] | 71000 [5] | 0.33 [28] | 125 [5] | 275 [5] | 15 [5] | 65 [85] | 24.2 [5] | 121 [85] | 900 [5] | Sheet and plate; least strengths, 3 to 6.3 mm thick |
| EN AW-6060 T66<br>`en_aluminum/en_aw-6060/t66` | 2.7 [31] | 69000 [31] | 0.33 [28] | 160 [31] | 215 [31] | 8 [31] | – | 23.4 [84] | 210 [36] | 901 [31] | Extruded profile; least strengths, up to 5 mm thick |
| EN AW-6082 T6<br>`en_aluminum/en_aw-6082/t6` | 2.71 [32] | 70000 [32] | 0.33 [28] | 250 [32] | 290 [32] | 8 [32] | – | 23.4 [5] | 172 [32] | 897 [32] | Extruded profile; least strengths, up to 5 mm thick |
| EN AW-7075 T651<br>`en_aluminum/en_aw-7075/t651` | 2.8 [5] | 72000 [5] | 0.33 [28] | 460 [5] | 540 [5] | 8 [5] | 90 [30] | 23.4 [5] | – | 862 [5] | Plate; least strengths, 6 to 12.5 mm thick |
| EN AC-42100 T6<br>`en_aluminum/en_ac-42100/t6` | 2.66 [48] | 73000 [48] | 0.33 [28] | 210 [48] | 290 [48] | 4 [48] | – | 22 [48] | 160 [49] | 920 [48] | Permanent mold casting; least strengths |

### Copper alloys

| Grade | Density, g/cm³ | Young's modulus, MPa | Poisson's ratio | Yield, MPa | Tensile, MPa | Elongation, % | Highest service temperature, °C | Expansion, µm/(m·°C) | Conductivity, W/(m·K) | Specific heat, J/(kg·K) | What the strengths are |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Cu-ETP R250<br>`en_copper/cw004a/r250` | 8.93 [12] | 130000 [12] | 0.34 [92] | 180 [12] | 250 [12] | 15 [12] | – | 16.8 [12] | 394 [12] | 386 [12] | Round bar; least strengths, diameter 10 to 30 mm |
| CuZn39Pb3 R430<br>`en_copper/cw614n/r430` | 8.47 [16] | 97000 [16] | – | 220 [94] | 430 [94] | 10 [94] | – | 19.3 [16] | 123 [16] | 377 [16] | Round bar; least strengths, diameter 2 to 60 mm |
| CuZn37 R350<br>`en_copper/cw508l/r350` | 8.44 [15] | 110000 [15] | 0.34 [93] | 170 [93] | 350 [93] | 19 [93] | – | 19 [15] | 120 [15] | 377 [15] | Strip and sheet; least strengths |
| CuSn8 R450<br>`en_copper/cw453k/r450` | 8.79 [14] | 109000 [14] | 0.34 [91] | 280 [90] | 450 [90] | 26 [90] | – | 18 [14] | 67 [14] | 377 [14] | Round bar; least strengths, diameter 2 to 50 mm |
| CuSn12-C<br>`en_copper/cc483k/gc` | 8.72 [13] | 97000 [13] | – | 150 [13] | 300 [13] | 6 [13] | – | 17.8 [13] | 55 [13] | 376 [13] | Continuous casting; least strengths |

### Plastics

| Grade | Density, g/cm³ | Young's modulus, MPa | Poisson's ratio | Yield, MPa | Tensile, MPa | Elongation, % | Highest service temperature, °C | Expansion, µm/(m·°C) | Conductivity, W/(m·K) | Specific heat, J/(kg·K) | What the strengths are |
|---|---|---|---|---|---|---|---|---|---|---|---|
| POM-C<br>`en_plastic/pom-c` | 1.41 [24] | 2800 [24] | 0.35 [47] | 67 [24] | 67 [24] | 32 [24] | 100 [24] | 140 [24] | 0.39 [24] | 1400 [24] | Extruded stock; typical strengths |
| PA6<br>`en_plastic/pa6` | 1.14 [19] | 3300 [19] | 0.35 [18] | 78 [19] | 79 [19] | 130 [19] | 100 [19] | 130 [19] | 0.37 [19] | 1600 [19] | Extruded stock, as machined; typical strengths |
| PA66<br>`en_plastic/pa66` | 1.15 [20] | 3500 [20] | 0.35 [18] | 84 [20] | 85 [20] | 70 [20] | 100 [20] | 120 [20] | 0.36 [20] | 1500 [20] | Extruded stock, as machined; typical strengths |
| PA66-GF30<br>`en_plastic/pa66-gf30` | 1.34 [21] | 5500 [21] | 0.35 [18] | 91 [21] | 91 [21] | 14 [21] | 110 [21] | 50 [21] | 0.39 [21] | 1200 [21] | Extruded stock, as machined, 30 % glass fiber; typical strengths |
| PE-HD<br>`en_plastic/pe-hd` | 0.95 [63] | 1100 [63] | 0.45 [46] | 22 [52] | – | 50 [52] | 80 [52] | 180 [63] | 0.38 [63] | 1900 [52] | Extruded stock; least strengths |
| PE-UHMW<br>`en_plastic/pe-uhmw` | 0.93 [6] | 720 [6] | 0.46 [47] | 17 [6] | – | 50 [6] | 80 [53] | 200 [6] | 0.41 [6] | 1840 [6] | Pressed stock; typical strengths |
| PP-H<br>`en_plastic/pp-h` | 0.91 [7] | 1300 [7] | 0.42 [33] | 30 [7] | – | 50 [7] | 100 [7] | 150 [7] | 0.22 [7] | 1700 [55] | Pressed and extruded stock; typical strengths |
| PVC-U<br>`en_plastic/pvc-u` | 1.44 [56] | 3000 [56] | 0.38 [89] | 55 [56] | – | 20 [56] | 60 [56] | 75 [56] | 0.16 [56] | – | Extruded sheet; typical strengths |
| PTFE<br>`en_plastic/ptfe` | 2.15 [25] | 500 [1] | 0.46 [17] | – | 22 [25] | 220 [25] | 260 [25] | 130 [25] | 0.2 [25] | 1010 [1] | Unfilled stock; typical strengths |
| PEEK<br>`en_plastic/peek` | 1.31 [23] | 4200 [23] | 0.33 [77] | 116 [23] | 116 [23] | 15 [23] | 260 [23] | 50 [23] | 0.27 [23] | 1100 [23] | Extruded stock; typical strengths |
| PMMA<br>`en_plastic/pmma` | 1.19 [45] | 3300 [45] | 0.37 [45] | – | 80 [45] | 5.5 [45] | 80 [45] | 70 [45] | 0.19 [45] | 1470 [45] | Cast sheet; typical strengths |
| PC<br>`en_plastic/pc` | 1.19 [22] | 2200 [22] | 0.38 [3] | 69 [22] | 69 [22] | 90 [22] | 120 [22] | 80 [22] | 0.25 [22] | 1300 [22] | Extruded stock; typical strengths |
| PET<br>`en_plastic/pet` | 1.38 [54] | 3000 [54] | – | 85 [54] | – | 15 [54] | 115 [54] | 60 [54] | 0.28 [54] | 1100 [54] | Semi-crystalline stock; typical strengths |

### Structural timber

| Grade | Density, g/cm³ | Young's modulus, MPa | Poisson's ratio | Yield, MPa | Tensile, MPa | Elongation, % | Highest service temperature, °C | Expansion, µm/(m·°C) | Conductivity, W/(m·K) | Specific heat, J/(kg·K) | What the strengths are |
|---|---|---|---|---|---|---|---|---|---|---|---|
| C24<br>`en_timber/c24` | 0.42 [67] | 11000 [67] | – | – | 14.5 [67] | – | – | – | 0.24 [68] | 1650 [69] | Softwood, values along the grain; characteristic strengths |
| GL24h<br>`en_timber/gl24h` | 0.42 [67] | 11500 [67] | – | – | 19.2 [67] | – | – | – | 0.24 [68] | – | Glued laminated softwood, values along the grain; characteristic strengths |

### Values left out

A grade has no value where no public source gives one for it. None of the
grades the ticket names is left out as a whole.

| Value | Grades without it | Why |
|---|---|---|
| Highest service temperature | every steel but the stainless ones, the cast irons, EN AW-1050A, 5754, 6060 and 6082, EN AC-42100, the copper alloys, C24, GL24h | no source states one as such for the grade in its temper (strengths at higher temperatures, or a range, are no limit) |
| Young's modulus | S355MC, S420MC, S500MC | only ranges and round figures for steel in general |
| | EN-GJL-200, EN-GJL-250 | it depends on the graphite and the load; the sources give ranges |
| Poisson's ratio | 1.4016, EN-GJS-400-15, CuZn39Pb3, CuSn12-C | no source gives it for the grade |
| | PET | only a range, for oriented film |
| | C24, GL24h | wood has several, by the direction of the grain, and no source gives one for the class |
| Yield strength | DX51D+Z | its standard and its makers leave it open |
| | EN-GJL-200, EN-GJL-250, PMMA, PTFE, C24, GL24h | the material does not yield, or its source gives no stress at yield |
| Tensile strength | PE-HD, PE-UHMW, PP-H, PVC-U, PET | the sheet gives only the stress at yield |
| Elongation | C24, GL24h | not a value of timber |
| Thermal expansion | C24, GL24h | the timber sheets give only swelling and shrinkage by moisture |
| Thermal conductivity | S355MC, S420MC, S500MC, C15E | no source gives it for the grade, and it differs between such steels |
| | C45, EN AW-7075 T651 | only ranges |
| Specific heat | PVC-U | its source does not say that it is of the unplasticized one |
| | GL24h | its source contradicts itself |

### Sources of the European grades

1. Amsler & Frey AG, "PTFE Polytetrafluorethylen, Technisches Datenblatt", 01.01.2003, https://static.mercateo.com/c3/6996b3ad28464d939bc17e037ed63c99/pdf/spPTFE_Data_D.pdf
2. bauforumstahl e.V., "Umwelt-Produktdeklaration Baustaehle: Offene Walzprofile und Grobbleche", EPD-BFS-20180116-IBG2-DE, 25.10.2018, https://blog.resch.cloud/wp-content/uploads/2023/03/EPD-BFS-20180116-IBG2-DE.pdf
3. Bayer MaterialScience, "Makrolon FD sheet", MAKFD 0412, 2012, https://www.modernplastics.com/wp-content/uploads/2015/05/PDS002_FD.pdf
4. Bundesverband der Deutschen Gießerei-Industrie (BDG), "Gusseisen mit Kugelgrafit", konstruieren + giessen 32 (2007) Nr. 2, https://www.guss.de/fileadmin/user_upload/richtlinien/gusseisen_mit_kugelgraphit_klein.pdf
5. BIKAR-METALLE GmbH, "Datenblaetter Aluminium" (Datenblattsammlung), PDF of 2018, read 26.12.2026, https://www.bikar.com/fileadmin/Unterlagen_BIKAR/Unterlagen_BIKAR_deu/Datenblattsammlung_Aluminium.pdf
6. Celanese, "GUR 4120, PE-UHMW, Unfilled" (data sheet), printed 25.09.2015, https://plasticker.de/docs/recybase/44846_1759500889.pdf
7. Centroplast, "Technisches Datenblatt CENTROLEN / PP-H", 15.03.2013, https://cdn.shopify.com/s/files/1/0551/9982/6118/files/TD_CENTROLEN_PP-H.pdf
8. Walzengießerei Coswig, "Werkstoffinformationen Handformguss", read 26.12.2026, https://www.walze-coswig.de/handformguss/werkstoffinformationen
9. Depery-Dufour, "Fiche produit C15E", read 26.12.2026 (file of 03/2018), https://www.depery-dufour.fr/wp-content/uploads/2018/03/C15E.pdf
10. Deutsche Edelstahlwerke (Swiss Steel Group), "Firmodur 6582, 34CrNiMo6, 1.6582" (material data sheet), 2018-0017, 19/12/2018, https://swisssteel-group.com/content-media/documents/Data-Sheets/Engineering-Steel/1.6582_en.pdf
11. Deutsche Edelstahlwerke (Swiss Steel Group), "Werkstoffdatenblatt Carbodur 7131 / 7139, 16MnCr5 / 16MnCrS5", 2016-0044, 15/09/2016, https://swisssteel-group.com/content-media/documents/Data-Sheets/Engineering-Steel/1.7131_1.7139_de.pdf
12. Deutsches Kupferinstitut, "Werkstoff-Datenblatt Cu-ETP", Stand 2005, https://kupfer.de/wp-content/uploads/2019/11/Cu-ETP.pdf
13. Deutsches Kupferinstitut, "Werkstoff-Datenblatt CuSn12-C", Stand 2005, https://kupfer.de/wp-content/uploads/2019/11/CuSn12-C.pdf
14. Deutsches Kupferinstitut, "Werkstoff-Datenblatt CuSn8", Stand 2005, https://kupfer.de/wp-content/uploads/2019/11/CuSn8-1.pdf
15. Deutsches Kupferinstitut, "Werkstoff-Datenblatt CuZn37", Stand 2005, https://kupfer.de/wp-content/uploads/2019/11/CuZn37-1.pdf
16. Deutsches Kupferinstitut, "Werkstoff-Datenblatt CuZn39Pb3", Stand 2005, https://kupfer.de/wp-content/uploads/2019/11/CuZn39Pb3-1.pdf
17. DuPont, "Teflon PTFE fluoropolymer resin, Properties Handbook", H-37051-3, 7/96, https://cdn.toxicdocs.org/K6/K6RD4NNj8dVar4pb7aORgak4X/K6RD4NNj8dVar4pb7aORgak4X.pdf
18. DuPont, "Minlon and Zytel Design Information - Module II", 2001, https://formerra.com/sites/default/files/2021-07/minlon-and-zytel-design-info.pdf
19. Ensinger GmbH, "TECAMID 6 natural - Stock Shapes" (data sheet), 19.07.2023, version AD, https://www.ensinger-online.com/modules/public/sheet/createsheet.php?SID=859&FL=0&FILENAME=TECAMID_6_natural_0.PDF&ZOOM=1.2
20. Ensinger GmbH, "TECAMID 66 natural - Stock Shapes" (data sheet), 19.07.2023, version AD, https://www.ensinger-online.com/modules/public/sheet/createsheet.php?SID=792&FL=0&FILENAME=TECAMID_66_natural_0.PDF&ZOOM=1.2
21. Ensinger GmbH, "TECAMID 66 GF30 black - Stock Shapes" (data sheet), 11.09.2025, version AG, https://www.ensinger-online.com/modules/public/sheet/createsheet.php?SID=663&FL=0&FILENAME=TECAMID_66_GF30_black_0.PDF&ZOOM=1.2
22. Ensinger GmbH, "TECANAT natural - Stock Shapes" (data sheet), 19.07.2023, version AF, https://www.ensinger-online.com/modules/public/sheet/createsheet.php?SID=1346&FL=0&FILENAME=TECANAT_natural_0.PDF&ZOOM=1.2
23. Ensinger GmbH, "TECAPEEK natural - Stock Shapes" (data sheet), 19.07.2023, version AG, https://www.ensinger-online.com/modules/public/sheet/createsheet.php?SID=694&FL=0&FILENAME=TECAPEEK_natural_0.PDF&ZOOM=1.2
24. Ensinger GmbH, "TECAFORM AH natural - Stock Shapes" (data sheet), 19.07.2023, version AF, https://www.ensinger-online.com/modules/public/sheet/createsheet.php?SID=1344&FL=0&FILENAME=TECAFORM_AH_natural_0.PDF&ZOOM=1.2
25. Ensinger GmbH, "TECAFLON PTFE natural - Stock Shapes" (data sheet), 19.07.2023, version AD, https://www.ensinger-online.com/modules/public/sheet/createsheet.php?SID=1464&FL=0&FILENAME=TECAFLON_PTFE_natural_0.PDF&ZOOM=1.2
26. Euro Inox, "Stainless Steel: Tables of Technical Properties" (Materials and Applications Series, Volume 5), second edition 2007, https://www.cedinox.es/export/sites/cedinox/.galleries/publicaciones-tecnicas/Tables_TechnicalProperties_EN.pdf
27. Euro Inox and The Steel Construction Institute, "Design Manual For Structural Stainless Steel", third edition 2006, https://www.cedinox.es/export/sites/cedinox/.galleries/publicaciones-tecnicas/Design-Manual-for-Structural-3ed_EN.pdf
28. European Aluminium Association, "The Aluminium Automotive Manual, Materials - Microstructure and properties" (chapter 4), Version 2002, https://european-aluminium.eu/wp-content/uploads/2022/11/aam-materials-4-microstructure-and-properties.pdf
29. GLEICH Aluminium GmbH, "Technisches Datenblatt EN AW-5754 Walzplatte", 18.10.2023, https://gleich.de/wp-content/uploads/2020/12/produktdatenblatt-en-aw-5754-aluminium-walzplatte-05-2020.pdf
30. GLEICH Aluminium GmbH, "Technical Data Sheet EN AW-7075, AL rolled plates", 03.05.2024, https://gleich.de/wp-content/uploads/2021/03/en_en_aw_7075-02-19.pdf
31. Hydro, "Werkstoffdatenblatt Stranggepresste Profile, Legierung EN AW-6060 [AlMgSi]", Rev. 4, 03/2023, https://hydro.com/globalassets/08-about-hydro/hydro-worldwide/austria/nenzing/datenblatter-legierungen/hydro-en-aw-6060
32. Hydro, "Technical datasheet Extruded products, Alloy EN AW-6082 [AlSi1MgMn]", Rev. 4, 03/2023, https://hydro.com/globalassets/08-about-hydro/hydro-worldwide/austria/nenzing/alloy-data-sheets/hydro-en-aw-6082.pdf
33. INEOS Olefins & Polymers USA, "Typical Engineering Properties of Polypropylene", April 2014, https://www.ineos.com/globalassets/ineos-group/businesses/ineos-olefins-and-polymers-usa/products/technical-information--patents/ineos-engineering-properties-of-pp.pdf
34. Kemptener Eisengießerei Adam Hoenig AG, "KE factory standard based on EN-1563: 2012-03 ductile iron", version 2018, https://www.ke-ag.de/wp-content/uploads/2018/10/Kopie-von-Werkstofftabelle-GJS_ver2018-Tabelle1.pdf
35. Metall Service Menziken AG, "Mechanische Kennwerte fuer walzblankes Aluminium-Halbzeug", read 26.12.2026, https://www.metallservice.ch/msm/msm-home/services/metall-lexion/mechanische-kennwerte-f%C3%BCr-walzblankes-aluminium-halbzeug.pdf
36. OKW Gehaeusesysteme, "Data Sheet Aluminium AlMgSi 0,5 (EN AW-6060 T66)", 01.07.2014, https://www.okw.com/en/media/51ac0741-011f-11e4-8152-00163e72470b
37. Outokumpu, "Steel Grades, Properties and Global Standards" (1042EN-GB:7), 2013 (date of the PDF file), https://www.outokumpu.com/-/media/from-sharepoint/documents/product/outokumpu-steel-grades-properties-global-standards.pdf
38. Ovako, "Material data sheet, steel grade S235JR", last revised 31.01.2025, https://steelnavigator.ovako.com/steel-grades/s235/pdf
39. Ovako, "Material data sheet, steel grade 16MnCr5", last revised 16 Jan 2025, https://steelnavigator.ovako.com/steel-grades/16mncr5/pdf
40. Ovako, "Material data sheet, steel grade S275JR", last revised 31.01.2025, https://steelnavigator.ovako.com/steel-grades/s275jr/pdf
41. Ovako, "Material data sheet, steel grade S355J2", last revised 31.01.2025, https://steelnavigator.ovako.com/steel-grades/s355j2/pdf
42. Ovako, "Material data sheet, steel grade 34CrNiMo6", last revised 5 Feb 2026, https://steelnavigator.ovako.com/steel-grades/34crnimo6/pdf
43. Ovako, "Material data sheet, steel grade 42CrMo4", last revised 3 Feb 2026, https://steelnavigator.ovako.com/steel-grades/42crmo4/pdf
44. Ovako, "Material data sheet, steel grade C45", last revised 30 Jan 2025, https://steelnavigator.ovako.com/steel-grades/c45/pdf
45. POLYVANTIS GmbH, "Technical Information PLEXIGLAS GS/XT", Ref. No. 211-1, 04/25, https://www.voskunststoffen.nl/files/166151/datasheet%20plexiglas%20XT%20GS.pdf
46. Plastics Pipe Institute, "Handbook of Polyethylene Pipe, 2nd edition, Chapter 3 - Material Properties", 2008, https://clvr.imiscloud.com/common/Uploaded%20files/1-PPI/Manuals-Design%20Guides/Handbook%20of%20PE%20Pipe/SECOND_EDITION_HANDBOOK_OF_PE_PIPE_2008/Chapter_3__-_Material_Properties/Chapter%203%20-%20Material%20Properties.pdf
47. Professional Plastics, "Mechanical Properties of Plastic Materials", 2008 (file date), https://www.professionalplastics.com/professionalplastics/content/downloads/MechanicalPropertiesofPlastics.pdf
48. Raffmetal S.p.A., "EN AB and AC - 42100, AlSi7Mg0,3" (alloy data sheet with the values of EN 1706:2020), read 26.12.2026, https://www.raffmetal.com/wp-content/uploads/sites/4/EN-42100-AlSi7Mg03-1.pdf
49. RHEINFELDEN ALLOYS GmbH & Co. KG, "Value base for processing our Primary aluminium Casting alloys", 2015, https://rheinfelden-alloys.eu/wp-content/uploads/2016/01/Value-base-for-processing_RHEINFELDEN-ALLOYS_2015.pdf
50. Friedhelm Richter, "Die physikalischen Eigenschaften der Staehle, Das 100-Staehle-Programm, Teil I: Tafeln und Bilder" (hosted by TU Graz), read 26.12.2026, https://www.tugraz.at/fileadmin/user_upload/Institute/IEP/Thermophysics_Group/Files/Staehle-Richter.pdf
51. Rodacciai, "C15E - Nr. 1.1141, Case-hardening steels" (data sheet), rev. 10/2018, https://www.rodacciai.com/UPLOAD/datasheets/KV15-R15PB_C15E-Nr.1.1141-ENG.pdf
52. Roechling Industrial, "Polystone G HD natural extruded, PE-HD / PE 300, Technical Data Sheet", version 3.0, 15.04.2025, https://www.roechling.com/fileadmin/assets/76/09/Polystone%C2%AE%20G%20HD%20natural%20extruded%20%E2%80%93%20Technical%20Data%20Sheet%20(EN)%20%5B590976%5D.pdf
53. Roechling Industrial, "Polystone M natural pressed, PE-UHMW / PE 1000, Technical Data Sheet", version 6.0, 13.01.2025, https://www.roechling.com/fileadmin/assets/02/10/Polystone%C2%AE%20M%20natural%20pressed%20%E2%80%93%20Technical%20Data%20Sheet%20(EN)%20%5B591002%5D.pdf
54. Roechling Industrial, "Sustadur PET natural, Technical Data Sheet", version 8.0, 07.01.2026, https://www.roechling.com/fileadmin/assets/Technical%20Data%20Sheet%20Sustadur%C2%AE%20PET%20natural%20591051%20EN.pdf
55. Roechling Industrial, "Polystone P homopolymer white pressed, PP-H, Technical Data Sheet", version 3.0, 06.10.2023, https://www.roechling.com/fileadmin/assets/00/64/Polystone%C2%AE%20P%20homopolymer%20white%20pressed%20%E2%80%93%20Technical%20Data%20Sheet%20(EN)%20%5B746400%5D.pdf
56. Roechling Industrial, "Trovidur EC N grey, PVC-U, Technical Data Sheet", version 6.0, 20.01.2026, https://www.roechling.com/fileadmin/assets/94/09/Trovidur%C2%AE%20EC%20N%20grey%20%E2%80%93%20Technical%20Data%20Sheet%20(EN)%20%5B590994%5D.pdf
57. Saarstahl, "Material specification sheet Saarstahl - C45", read 26.12.2026 (file name dated 1.4.2016), https://en.saarstahl.com/app/uploads/2024/03/20160401102929-0503_C45.pdf
58. Salzgitter Flachstahl, "Non-alloy structural steels", read 26.12.2026, https://www.salzgitter-flachstahl.de/en/products/hot-rolled-products/steel-grades/non-alloy-structural-steels.html
59. Salzgitter Flachstahl, "High-strength steels for cold-forming, thermomechanically rolled", read 26.12.2026, https://salzgitter-flachstahl.de/en/products/hot-rolled-products/steel-grades/high-strength-steels-for-cold-forming-thermomechanically-rolled.html
60. Salzgitter Flachstahl, "Heat-resistant pressure-vessel steels", read 26.12.2026, https://www.salzgitter-flachstahl.de/en/products/hot-rolled-products/steel-grades/heat-resistant-pressure-vessel-steels.html
61. Schonlau-Werke, "Werkstoff-Normblatt Nr. 1600/6", read 26.12.2026 (file of 1.4.2015), https://www.schonlau-werke.de/wp-content/uploads/2020/04/Schonlau-Werkstoff-Normblatt-1600-6.pdf
62. SIJ Metal Ravne, "SIQUAL 0503 Steel" (C45, 1.0503), copyright 2016 (file of 25.9.2017), https://steelselector.sij.si/data/pdf/C45.pdf
63. SIMONA AG, "Fiche technique SIMONA PE-HD naturel", revision 29.04.2022, https://sunclear.fr/img/medias/bt/POLYOLEFINES_PE_HD_300__SIMONA_joncs_naturel_fiche_technique_130923.pdf
64. Smiths Metal Centres, "1050A (S1B) Technical Datasheet, Aluminium Alloy Sheet", 2023, https://www.smithmetal.com/pdf/aluminium/1xxx/1050a.pdf
65. Smiths Metal Centres, "5754 Aluminium Technical Datasheet", 2023, https://www.smithmetal.com/pdf/aluminium/5xxx/5754.pdf
66. SSAB, "20 questions about steel" (Product material data), read 26.12.2026, https://www.ssab.com/en/support/product-material-data/20-questions-about-steel
67. Swedish Wood, "Design of timber structures, Volume 2: Rules and formulas according to Eurocode 5", edition 3:2022, https://www.swedishwood.com/siteassets/5-publikationer/pdfer/sw-design-of-timber-structures-vol2-2022.pdf
68. Swedish Wood, "The Glulam Handbook, Volume 1: Facts about glulam", edition 1:2024, https://www.swedishwood.com/siteassets/5-publikationer/pdfer/glulamhandbook1-240508.pdf
69. Swedish Wood, "Properties of softwood", read 26.12.2026, https://www.swedishwood.com/wood-facts/about-wood/from-log-to-plank/properties-of-softwood/
70. Deutsche Edelstahlwerke (Swiss Steel Group), "Werkstoffdatenblatt 1.4016", revision 1.4016/1, 01.03.08, https://swisssteel-group.com/content-media/documents/Data-Sheets/Stainless-Steel/1.4016_de.pdf
71. Deutsche Edelstahlwerke (Swiss Steel Group), "Werkstoffdatenblatt Acidur 4301", 2015-0046, 27.11.2015, https://swisssteel-group.com/content-media/documents/Data-Sheets/Stainless-Steel/1.4301_de.pdf
72. Deutsche Edelstahlwerke (Swiss Steel Group), "Werkstoffdatenblatt Acidur 4307", 2015-0031, 30.11.2015, https://swisssteel-group.com/content-media/documents/Data-Sheets/Stainless-Steel/1.4307_de.pdf
73. Deutsche Edelstahlwerke (Swiss Steel Group), "Werkstoffdatenblatt Acidur 4401", 2015-0047, 02.12.2015, https://swisssteel-group.com/content-media/documents/Data-Sheets/Stainless-Steel/1.4401_de.pdf
74. Deutsche Edelstahlwerke (Swiss Steel Group), "Technical data sheet Acidur 4404", 2016-0036, 03/06/2016, https://swisssteel-group.com/content-media/documents/Data-Sheets/Stainless-Steel/1.4404_en.pdf
75. Deutsche Edelstahlwerke (Swiss Steel Group), "Werkstoffdatenblatt Acidur 4462", 2015-0014, 16.10.2015, https://swisssteel-group.com/content-media/documents/Data-Sheets/Stainless-Steel/1.4462_de.pdf
76. Deutsche Edelstahlwerke (Swiss Steel Group), "Technical data sheet Acidur 4571", 2019-003, 04/01/2019, https://swisssteel-group.com/content-media/documents/Data-Sheets/Stainless-Steel/1.4571_en.pdf
77. Syensqo (Solvay Specialty Polymers), "KetaSpire KT-820, polyetheretherketone, Technical Data Sheet", revised 24.05.2024, https://cn.drakeplastics.com/wp-content/uploads/2025/05/KT-820-PEEK-Syensqo-Datasheet.pdf
78. thyssenkrupp Materials Services, "Material Data Sheet S235Jxx, Hot rolled non-alloyed structural steel", MX/TIS_11.2016, https://ucpcdn.thyssenkrupp.com/_legacy/UCPthyssenkruppBAMXFrance/assets.files/product_pdf/carbon_flat_steel_/plates_and_slabs_carbon_steel/s235jr_1_0038_11_2016_engl.pdf
79. thyssenkrupp Materials Services, "Werkstoffdatenblatt S355Jxx, Warmgewalzter unlegierter Baustahl", MX/TIS_00/01.2017, https://d2zo35mdb530wx.cloudfront.net/_binary/UCPthyssenkruppBAMaterialsSchulte/b77b3b4b-6b63-4ad2-9832-7e1d9890a9c4/Werkstoffdatenblatt-S355Jxx.pdf
80. thyssenkrupp Schulte, "Werkstoffdatenblatt S700MC 1.8974, Thermomechanisch gewalzter Stahl zum Kaltumformen", 01.2026, https://d2zo35mdb530wx.cloudfront.net/_binary/UCPthyssenkruppBAMaterialsSchulte/6f8939f7-4848-4c51-a484-fb91a7f0ebfd/S700MC_1.8974_01.2026.pdf
81. thyssenkrupp Materials Services, "Werkstoffdatenblatt DC01-DC07, Weiche Staehle zum Kaltumformen", MX/TIS_07.2017, https://d2zo35mdb530wx.cloudfront.net/_binary/UCPthyssenkruppBAMaterialsSchulte/0d00af0a-9cf3-47ff-b05e-a48e1bd1f810/Werkstoffdatenblatt-DC01-DC07.pdf
82. thyssenkrupp Materials Services, "Werkstoffdatenblatt DX51-DX57", MX/TIS_07.2017, https://d2zo35mdb530wx.cloudfront.net/_binary/UCPthyssenkruppBAMaterialsSchulte/e2561e7a-7f47-4aaa-bae7-40a79e4dd451/Werkstoffdatenblatt-DX51-DX57.pdf
83. thyssenkrupp Steel Europe, "Environmental Product Declaration Hot Rolled Steel Coil", EPD-TKS-20240545-CBC1-EN, 29.01.2025, https://www.thyssenkrupp-steel.com/media/content_1/publikationen/epd/thyssenkrupp_epd_hot_rolled_steel_coil_en_steel.pdf
84. thyssenkrupp Materials Services GmbH, "Werkstoffdatenblatt EN AW-6060", 03.2020, https://ucpcdn.thyssenkrupp.com/_binary/UCPthyssenkruppBAMaterialsSchulte/1a557d48-f591-46ee-baba-b1a8047b47d0/6060-03.2020.pdf
85. thyssenkrupp Materials (UK) Ltd, "Aluminium Alloy 5083-O H111 Material Data Sheet", 07/2016, https://autoline.cz/img/pdf/8/f/1728555043071795160/5083-o-h111.pdf
86. thyssenkrupp Materials Services, "Werkstoffdatenblatt Unlegierte blanke Automatenstaehle 11SMn30+C - 11SMnPb37+C", MX/TIS-TS_01/01.2017, https://ucpcdn.thyssenkrupp.com/_binary/UCPthyssenkruppBAMaterialsSchulte/580d6fa8-3b0c-40b8-b92d-058ad8b213ec/Werkstoffdatenblatt-11SMn30-C-11SMnPb37-C_1.0715-1.0737.pdf
87. thyssenkrupp Schulte, "Werkstoffdatenblatt Legierte Einsatzstaehle 16MnCr5 / 16MnCrS5", 01.2026, https://d2zo35mdb530wx.cloudfront.net/_binary/UCPthyssenkruppBAMaterialsSchulte/5c22fb4f-0e72-484f-b410-fc50e5cd908f/16MnCr5-16MnCrS5_1.7131-1.7139_01.2026.pdf
88. thyssenkrupp Materials Services, "Werkstoffdatenblatt Legierte Verguetungsstaehle 42CrMo4 / 42CrMoS4", MX/TIS-TS_00/01.2017, https://ucpcdn.thyssenkrupp.com/_binary/UCPthyssenkruppBAMaterialsSchulte/dc4e3d67-9afe-4b41-8794-a82c0d3ab7bb/42CrMo4-42CrMoS4-1.7225-1.7227.pdf
89. Trility, "Technical Manual, Schedule 80 PVC and CPVC, Schedule 40 PVC Piping Systems", read 26.12.2026, https://trility.com.au/wp-content/uploads/Schedule-80-Technical-brochure.pdf
90. Wieland-Werke AG, "Wieland-B12/B21, CuSn8P/CuSn8, Phosphor bronze" (Extruded Products), 08.22, https://www.wieland.com/en/content/download/18030/file/B12_B21_EX_DE.pdf
91. Wieland-Werke AG, "Wieland-B18, CuSn8, C52100, CW453K" (Rolled Products), 06.21, https://wieland.com/content/download/9886/file/B18_RP_EN.pdf
92. Wieland-Werke AG, "Wieland-K32, Cu-ETP, C11000, CW004A" (Rolled Products), 06.21, https://www.wieland.com/en/content/download/12509/file/K32_RP_EN.pdf
93. Wieland-Werke AG, "Wieland-M38, CuZn37, C27200, CW508L" (Rolled Products), 06.21, https://www.wieland.com/it/content/download/12533/file/M38_RP_EN.pdf
94. Wieland-Werke AG, "Wieland-Z32/Z33, CuZn39Pb3, Machining brass" (Extruded Products), 08.19, https://www.wieland.com/da/content/download/9842/file/Z32-Z33_EX_EN.pdf
