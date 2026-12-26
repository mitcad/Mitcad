# MitCad's own material values and their sources

The values MitCad keeps beside the bundled material dataset (mitcad#3333,
mitcad#5713), property by property, each with the public source it was
read from: the files `core/model-leaves/data/<property>.json` (MIT), as
[Materials as JSON and CSV files](material-files.md#mitcads-own-values)
describes them. An entry is a dataset entry's id (`aluminum/6061/t6`) or,
for the five built-in materials the dataset has no entry for, the built-in
material's id (`copper`, `brass`, `glass`, `water`, `resin_standard`).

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
| `wood/birch`, `wood/cedar`, `wood/cherry`, `wood/douglas_fir`, `wood/eucalyptus`, `wood/maple`, `wood/oak`, `wood/pine`, `wood/teak`, `wood/walnut` | 3 µm/(m·°C) | engineering-toolbox-2 |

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

**Missing** (22): `carbonsteel/astm_a516/default`, `lowalloysteel/astm_a517/grade_f`, `lowalloysteel/astm_a533/class_1`, `lowalloysteel/astm_a533/class_2`, `lowalloysteel/astm_a533/class_3`, `lowalloysteel/astm_a633/grade_e`, `lowalloysteel/astm_a656/grade_50`, `lowalloysteel/astm_a656/grade_60`, `lowalloysteel/astm_a656/grade_70`, `lowalloysteel/astm_a656/grade_80`, `lowalloysteel/astm_a656/grade_100`, `lowalloysteel/astm_a710/grade_a`, `lowalloysteel/hy-80/default`, `lowalloysteel/hy-100/default`, `panel/chipboard`, `panel/mdf_raw`, `panel/osb3`, `panel/plywood_birch`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `panel/plywood_spruce`, `water`.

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
| `wood/birch`, `wood/cedar`, `wood/cherry`, `wood/douglas_fir`, `wood/eucalyptus`, `wood/maple`, `wood/oak`, `wood/pine`, `wood/teak`, `wood/walnut` | 1.7 kJ/(kg·K) | usda-forest-products-lab-1 |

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

**Missing** (29): `aluminum/2014/t6`, `aluminum/2014/t651`, `carbonsteel/astm_a516/default`, `copper/aluminum_bronze/default`, `lowalloysteel/astm_a517/grade_f`, `lowalloysteel/astm_a533/class_1`, `lowalloysteel/astm_a533/class_2`, `lowalloysteel/astm_a533/class_3`, `lowalloysteel/astm_a633/grade_e`, `lowalloysteel/astm_a656/grade_50`, `lowalloysteel/astm_a656/grade_60`, `lowalloysteel/astm_a656/grade_70`, `lowalloysteel/astm_a656/grade_80`, `lowalloysteel/astm_a656/grade_100`, `lowalloysteel/astm_a710/grade_a`, `lowalloysteel/hy-80/default`, `lowalloysteel/hy-100/default`, `stainlesssteel/aisi_202/default`, `stainlesssteel/aisi_405/default`, `stainlesssteel/15-5ph/h1025`, `stainlesssteel/15-5ph/h1150`, `stainlesssteel/17-7ph/th1050`, `3dprinting/asa/default`, `panel/chipboard`, `panel/mdf_raw`, `panel/plywood_birch`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `panel/plywood_spruce`.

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

**Missing** (17): `carbonsteel/astm_a516/default`, `lowalloysteel/astm_a514/tempered`, `lowalloysteel/astm_a517/grade_f`, `lowalloysteel/astm_a533/class_1`, `lowalloysteel/astm_a533/class_2`, `lowalloysteel/astm_a533/class_3`, `lowalloysteel/astm_a588/default`, `lowalloysteel/astm_a633/grade_e`, `lowalloysteel/astm_a656/grade_50`, `lowalloysteel/astm_a656/grade_60`, `lowalloysteel/astm_a656/grade_70`, `lowalloysteel/astm_a656/grade_80`, `lowalloysteel/astm_a656/grade_100`, `lowalloysteel/astm_a710/grade_a`, `lowalloysteel/hy-80/default`, `lowalloysteel/hy-100/default`, `wood/eucalyptus`.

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

**Missing** (80): `aluminum/2014/t6`, `aluminum/2014/t651`, `aluminum/2024/t4`, `aluminum/5052/h32`, `aluminum/6061/t4`, `aluminum/6061/t6`, `aluminum/7075/t6`, `aluminum/7075/t651`, `carbonsteel/astm_a516/default`, `castiron/astm_a159/g1800`, `castiron/astm_a159/g2500`, `castiron/astm_a159/g3000`, `castiron/astm_a159/g3500`, `castiron/astm_a159/g4000`, `copper/70_30_copper-nickel/annealed`, `copper/70_30_copper-nickel/cold_worked`, `copper/90_10_copper-nickel/annealed`, `copper/90_10_copper-nickel/cold_worked`, `copper/aluminum_bronze/default`, `copper/beryllium_copper/heat_treated`, `copper/beryllium_copper/precipiation_heat_treated`, `copper/nickel_aluminum_bronze_632/annealed`, `copper/nickel_aluminum_bronze_632/quenched_hardened`, `lowalloysteel/astm_a514/tempered`, `lowalloysteel/astm_a517/grade_f`, `lowalloysteel/astm_a533/class_1`, `lowalloysteel/astm_a533/class_2`, `lowalloysteel/astm_a533/class_3`, `lowalloysteel/astm_a633/grade_e`, `lowalloysteel/astm_a656/grade_50`, `lowalloysteel/astm_a656/grade_60`, `lowalloysteel/astm_a656/grade_70`, `lowalloysteel/astm_a656/grade_80`, `lowalloysteel/astm_a656/grade_100`, `lowalloysteel/astm_a710/grade_a`, `lowalloysteel/hy-80/default`, `lowalloysteel/hy-100/default`, `nickelalloys/hastelloy_c-276/annealed`, `nickelalloys/inconel_686/grade_1`, `nickelalloys/inconel_686/grade_2`, `nickelalloys/inconel_686/grade_3`, `nickelalloys/inconel_725/annealed`, `nickelalloys/inconel_725/annealed_aged`, `nickelalloys/monel_k-500/annealed_aged`, `nickelalloys/monel_k-500/cold_worked_aged`, `stainlesssteel/aisi_201/default`, `stainlesssteel/aisi_202/default`, `stainlesssteel/aisi_302/default`, `stainlesssteel/aisi_304l/default`, `stainlesssteel/aisi_405/default`, `stainlesssteel/aisi_446/default`, `stainlesssteel/15-5ph/h900`, `stainlesssteel/15-5ph/h1025`, `stainlesssteel/15-5ph/h1150`, `stainlesssteel/17-4ph/h900`, `stainlesssteel/17-4ph/h1025`, `stainlesssteel/17-4ph/h1150`, `stainlesssteel/ferrallium_225/default`, `titanium/ti-5al-2_5sn/annealed`, `titanium/ti-6al-4v_eli/grade_23`, `titanium/ti-5-1-1-1/grade_32`, `panel/chipboard`, `panel/mdf_raw`, `panel/osb3`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `wood/birch`, `wood/cedar`, `wood/cherry`, `wood/douglas_fir`, `wood/eucalyptus`, `wood/maple`, `wood/oak`, `wood/pine`, `wood/teak`, `wood/walnut`, `copper`, `brass`, `water`, `resin_standard`.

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
- `eastman-1`: Eastman - Eastar copolyester 6763 Technical Data Sheet (copy hosted by a distributor), https://irp.cdn-website.com/111de763/files/uploaded/Eastman+Eastar-6763-copolyester+TDS.pdf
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

**Missing** (1): `water`.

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

**Missing** (13): `3dprinting/hips/default`, `panel/chipboard`, `panel/mdf_raw`, `panel/osb3`, `panel/plywood_birch`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `panel/plywood_spruce`, `wood/eucalyptus`, `wood/pine`, `wood/teak`, `water`, `resin_standard`.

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

**Missing** (27): `castiron/astm_a159/g1800`, `castiron/astm_a159/g2500`, `castiron/astm_a159/g3000`, `castiron/astm_a159/g3500`, `castiron/astm_a159/g4000`, `3dprinting/abs/default`, `3dprinting/asa/default`, `panel/chipboard`, `panel/mdf_raw`, `panel/osb3`, `panel/plywood_birch`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `panel/plywood_spruce`, `wood/birch`, `wood/cedar`, `wood/cherry`, `wood/douglas_fir`, `wood/eucalyptus`, `wood/maple`, `wood/oak`, `wood/pine`, `wood/teak`, `wood/walnut`, `glass`, `water`, `resin_standard`.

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

**Missing** (21): `lowalloysteel/astm_a533/class_3`, `lowalloysteel/hy-80/default`, `lowalloysteel/hy-100/default`, `panel/chipboard`, `panel/mdf_raw`, `panel/osb3`, `panel/plywood_birch`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `panel/plywood_spruce`, `wood/birch`, `wood/cedar`, `wood/cherry`, `wood/douglas_fir`, `wood/eucalyptus`, `wood/maple`, `wood/oak`, `wood/pine`, `wood/teak`, `wood/walnut`, `water`.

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

**Missing** (24): `castiron/astm_a159/g1800`, `castiron/astm_a159/g2500`, `castiron/astm_a159/g3000`, `castiron/astm_a159/g3500`, `castiron/astm_a159/g4000`, `panel/chipboard`, `panel/mdf_raw`, `panel/osb3`, `panel/plywood_birch`, `panel/plywood_eucalyptus`, `panel/plywood_pine`, `panel/plywood_spruce`, `wood/birch`, `wood/cedar`, `wood/cherry`, `wood/douglas_fir`, `wood/eucalyptus`, `wood/maple`, `wood/oak`, `wood/pine`, `wood/teak`, `wood/walnut`, `glass`, `water`.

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
and specimens as the tensile strength across layers. Its modulus along the
layers stays the entry's Young's modulus above, which for PLA and ABS is
another source's: PLA's (2308 MPa) is below the PLA data sheet's modulus
across layers, ABS's (2030 MPa) slightly below the ABS one's, so a study
of them is a little stiffer across the layers than along them. The same
data sheets give a modulus along the layers too (PLA 3426.9 MPa, ABS
2246.6 MPa, ASA 2379 MPa), not used while the entries keep their present
sources.

| Entries | Value | Source |
|---|---|---|
| `3dprinting/abs/default` | 2080.9 MPa | polymaker-polylite-abs-1 |
| `3dprinting/asa/default` | 1965 MPa | polymaker-polylite-asa-1 |
| `3dprinting/petg/default` | 1603 MPa | polymaker-polymax-petg-1 |
| `3dprinting/pla/default` | 3064.9 MPa | polymaker-polylite-pla-1 |

Sources: as for the tensile strength across layers.

**Missing** (3): `3dprinting/hips/default`, `3dprinting/nylon/default`, `3dprinting/polycarbonate/default`.

