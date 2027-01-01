// SPDX-License-Identifier: MIT
// A translated toolbar label is whole under its icon: what tools/light-checks/ribbon-width.py finds, asked of
// the changed messages alone, and for a command without a short label whose English name is too wide already
// one finding where the command gets its name, not one in each language.
//
// A finding is a label that the toolbar elides (app/tests/ribbon_label_fit.cpp): its unrounded width is over
// the room. One of 72 to 75 px is whole and no finding, not even a warning: each would stay as an old place.
// A command that is not offered in the interface (CommandDef::hiddenInUi) has no button and no label.
//
// Which text is whose label is what the toolbar takes (shortLabelOf in app/framework/Ribbon.cpp) and
// tools/light-checks/labelwidth.py reads: the command's own short label, that of RibbonLabels.cpp, its name.
// The sources of app/ are a table that Kudeflux keeps, asked by the text and by the command; a file is read
// again only when it has changed. A change of the rules goes into labelwidth.py too.

const SOURCES = ["app/**/*.cpp", "app/**/*.hpp"];
const CATALOGUE = /^app\/translations\/mitcad_([A-Za-z_]+)\.ts$/;
const NOT_LANGUAGES = ["en", "xx"];       // English's plural forms and the tests' language
const LABELS = "app/framework/RibbonLabels.cpp";
const FIT = "app/tests/ribbon_label_fit.cpp";
const LAYOUT = "app/resources/layout/default.json";
// The room under the Floating layout's icon in px (ribbonLabelWidthLimit(30)).
const ROOM = 75;
// Hidden by a value known only at run time, so the scan does not see it: the V-Carve panel's second operation
// (camOperationCommand) and the old name of a page of the Preferences (ViewController::registerCommands).
const HIDDEN = ["make.cam_v_carve_clearance", "tools.preferences.display"];

// ---- The width, made by tools/kudeflux-checks/label-width-table.py: 1/64 px of each character in the labels'
// font, and the kerning of a pair by the class of its left and its right character.

const ADVANCES =
  "0:483-489 200b-200f 202a-202e 2066-206f 302a-302d 3099-309a|64:200a|83:2044|102:2c8 2cc|106:2006 2009 202f|107:2" +
  "b2 2e1|108:2be-2bf|112:2b9 2bb-2bd 2018-2019 201b|117:2d9|120:2d2-2d3|141:374-375 205a|142:205f|144:27 b8|148:20" +
  "32 2035|151:204f|156:2db|157:2de|160:2005 201a 302e-302f|165:69-6a 6c ec-ef 129 12b 12d 12f 131 135 13a 13c 13e " +
  "142 19a 1d0 1f0 209 20b 237 249 3f3 456-458 1e2d 1e2f 1e37 1e39 1e3b 1e3d 1ec9 1ecb 2139|166:20 a0|171:2c 2e 3a-" +
  "3b b7 140 2b3-2b5 2f8 37e 387 2008 2027 205d-205e|172:21 a1 1c3 2d4-2d6|174:4a 134 248 37f 408|177:2e4|179:60 b4" +
  " 2ca-2cb 2ce-2cf 2f4|181:2df|182:2c2-2c5|183:2f9-2fc|184:2c0-2c1 2d7|192:28-29 2da|198:2039-203a|199:2e2|206:2d " +
  "ad 2d0-2d1 2010-2011 2043|207:2045-2046|208:17f 1e9b-1e9d|210:5b 5d|211:2e0 2f1-2f2|212:2b8|213:2f3 2004|215:1c0" +
  "|216:49 cc-cf 128 12a 12c 12e 130 197 1cf 208 20a 399 3aa 406-407 4c0 4cf 1e2c 1e2e 1ec8 1eca|219:2148-2149|220:" +
  "66 2e3 1e1f|221:390 3af 3b9 3ca|222:196 2129|224:b2-b3 b9|228:aa 1aa|229:2ba 2ee 201c-201d 201f|231:74 163 165 1" +
  "67 1ab 1ad 21b 1e6b 1e6d 1e6f 1e71 1e97|232:2b6|235:2023|238:2f 5c 2052|239:2041|240:ba 2022 2137|241:2c9 2cd|24" +
  "3:7b 7d 234|248:236|250:2d8 371|255:2038|257:2b0-2b1|261:22 2033|263:2017|264:72 155 157 159 192 211 213 24d 2ef" +
  "-2f0 1e59 1e5b 1e5d 1e5f|266:201e|267:2c6-2c7 2e5-2ec|273:b0|277:3f bf 433 453 493 4f7 4fb|279:242 491 214e|280:" +
  "2dd 2f5-2f6|281:2036|283:370|284:5f 203d|286:241 2dc 2f7|293:3dd 2138|295:212f|296:1be 38a|300:7a 17a 17c 17e 1b" +
  "6 225 240 1e91 1e93 1e95|304:442 4ad|305:3be|306:73 15b 15d 15f 161 1a8 219 23f 3c4 455 1e61 1e63 1e65 1e67 1e69" +
  "|307:63 e7 107 109 10b 10d 23c 37b-37d 3f2 441 4ab 1e09 2134|309:3ad 3b5-3b6 3c2 3db 511|313:1bd 437 46f 499 4df" +
  "|314:481|316:2ed 3de 3f5-3f6 44d 454 4ed|317:21d|318:1b9-1ba 1ef 4e1|319:203c 2147|320:af 2000 2002 2013 2024 20" +
  "3e ff61-ff9f ffe8-ffee|321:188|325:76 ab bb 4af 4b1 1e7d 1e7f|326:79 fd ff 177 233 24f 443 45e 4ef 4f1 4f3 1e8f " +
  "1e99 1ef3 1ef5 1ef7 1ef9|327:2b7 2020-2021|328:a7|330:133 1c2 1c9 475 477 1efb 1eff 2056|331:3b3|332:46 1e1e 211" +
  "3 2132|333:3e1|335:4c 139 13b 13d 13f 141 23d 393 403 413 1e36 1e38 1e3a 1e3c 2142-2143|336:2fd-2fe|337:373|338:" +
  "78 43a 445 45c 49d 4ff 51f 1e8b 1e8d|339:492 4f6 4fa 2136|340:490|341:6b 137-138 199 1e9 2ff 3ba 3dc 495 49f 1e3" +
  "1 1e33 1e35|343:507 2025 2125|346:19b 1b4 3bb|347:213d|349:20b8|350:3bd|351:53 15a 15c 15e 160 1a7 218 405 1e60 " +
  "1e62 1e64 1e66 1e68 20b4|352:2a 7c a6 3c7 4fd 2016 204e 2051|353:4b3 213e|355:45 54 c8-cb 112 114 116 118 11a 16" +
  "2 164 166 18e 1ae 1c1 204 206 21a 228 23e 246 395 39e 3a4 3df 400-401 415 422 4ac 4d6 1e14 1e16 1e18 1e1a 1e1c 1" +
  "e6a 1e6c 1e6e 1e70 1eb8 1eba 1ebc 1ebe 1ec0 1ec2 1ec4 1ec6 2212|356:49b|357:44f 2111|358:4c4|359:61 e0-e5 101 10" +
  "3 105 1ce 1df 1e1 1fb 201 203 227 430 4d1 4d3 1e01 1ea1 1ea3 1ea5 1ea7 1ea9 1eab 1ead 1eaf 1eb1 1eb3 1eb5 1eb7|3" +
  "60:65 e8-eb 113 115 117 119 11b 1dd 205 207 229 247 435 450-451 4d7 4d9 4db 1e15 1e17 1e19 1e1b 1e1d 1eb9 1ebb 1" +
  "ebd 1ebf 1ec1 1ec3 1ec5 1ec7|362:59 dd 176 178 232 24e 3a5 3ab 4ae 4b0 1e8e 1e9a 1ef2 1ef4 1ef6 1ef8 2144|364:19" +
  "4 1a9 1bb 3a3|366:24 2b 30-39 3c-3e 5a 5e 7e a2-a5 ac b1 d7 f7 179 17b 17d 1b5 224 396 3d2 3d4 467 1e90 1e92 1e9" +
  "4 2007 2012 204a 2055 20a0-20a4 20a6 20ac-20ae 20b0-20b1 20b9-20ba 20bf 2104|368:1ac 1b3 21c 432|369:37a 384-385" +
  " 43b|370:2146|371:a8 394 434 210a|372:20bd|373:1b7-1b8 1bc 1ee 4e0 2034|375:58 1bf 3a7 425 46e 4c6 4fe 513 52f 1" +
  "e8a 1e8c 2128|376:190-191 417 498 4de 510 2107|377:3d0|378:1efd|379:3e0|380:3b8 44c 48d 52d 25cc|381:223 211f|38" +
  "3:431|384:56 7f-9f 378-379 380-383 38b 38d 3a2 3e2-3ef 1e7c 1e7e 2028-2029 2060-2065 219a-21b7 21ba-21c3 21c7-21" +
  "ca 21cd-21cf 21d1 21d3 21d5-21e5 21ea-21f4 21f6-21ff 2201 2204 220c-220e 2210 2214 2216-2219 221b-221c 2221-2222" +
  " 2224 222f-2233 2238-223c 223e-2242 2244 2246-2247 2249-224b 224d-225f 2263 2268-2269 226c-226d 2270-2271 2274-2" +
  "275 2278-2281 2288-2289 228c-2294 229a-229f 22a1-22a4 22a6-22be 22c0-22d9 22dc-22ee 22f0-22ff 25ac-25b0 25b4-25b" +
  "5 25b8-25bb 25be-25bf 25c2-25c5 25c8 25cd 25d4-25e1 25e7-25ee 25f0-25ff 3040 3097-3098 9ff0-9fff ff00 ffbf-ffc1 " +
  "ffc8-ffc9 ffd0-ffd1 ffd8-ffd9 ffdd-ffdf ffe7 ffef|385:2037 2130|386:18d 3b4 1e9f 1efe|387:50 6f de f0 f2-f6 f8 1" +
  "4d 14f 151 1d2 1eb 1ed 1ff 20d 20f 22b 22d 22f 231 3a1 3bf 3c1 3cc 3d9 3f1 3f7 3fc 420 43e 473 4b9 4e7 4e9 4eb 1" +
  "e4d 1e4f 1e51 1e53-1e54 1e56 1ecd 1ecf 1ed1 1ed3 1ed5 1ed7 1ed9 2050 2054 2123|389:245 39b 482 203f-2040 20b3 21" +
  "35|391:132 185|392:3b0 3c5 3cb 3cd 3cf 3da 447 48e 4cc 4f5|393:62 64 67 70-71 fe 10f 11d 11f 121 123 180 182-183" +
  " 18b-18c 1a5 1e5 1e7 1f5 24b 3ac 3b1 3f8 411 440 48c 48f 500-501 51b 1e03 1e05 1e07 1e0b 1e0d 1e0f 1e11 1e13 1e2" +
  "1 1e55 1e57 210f|394:111 1a1 3c3 1edb 1edd 1edf 1ee1 1ee3 20ab|395:68 6e 75 f1 f9-fc 125 127 144 146 148 14b 169" +
  " 16b 16d 16f 171 173 19e 1d4 1d6 1d8 1da 1dc 1f9 215 217 21f 3ae 3b7 40c 41a 452 45b 49c 49e 4bb 51e 1e23 1e25 1" +
  "e27 1e29 1e2b 1e45 1e47 1e49 1e4b 1e73 1e75 1e77 1e79 1e7b 1e96 1ee5 1ee7 210e|396:4b 136 198 1e8 39a 1e30 1e32 " +
  "1e34 211e 212a 212e 2140|397:4b7 4c8 20b6|398:52 b5 154 156 158 1a6 210 212 24c 3bc 3d1 4a1 1e58 1e5a 1e5c 1e5e|" +
  "399:40e 423 43f 4ee 4f0 4f2 20be|400:45f 529|403:df 3b2 4b2 2124|404:43 c7 106 108 10a 10c 186-187 23b 3f9 3fd-3" +
  "ff 421 446 4aa 4fc 1e08 20b5 2102|405:42d 463 4ec 506 2108|406:184 474 476|407:372 43d|408:41 c0-c5 100 102 104 " +
  "1cd 1de 1e0 200 202 226 23a 386 391 410 42f 4d0 4d2 1e00 1ea0 1ea2 1ea4 1ea6 1ea8 1eaa 1eac 1eae 1eb0 1eb2 1eb4 " +
  "1eb6 204c-204d 212b|409:1fa 46b|410:388 42c 4a9 50d 527|411:377 404 438-439 45d 480 4e3 4e5 525|413:23|416:42 24" +
  "3 392 3d7 3f0 412 494 1e02 1e04 1e06|418:205b|419:b6 50f 204b 2119 214c|420:4a3|421:3c0 47b 48b|423:1f7 4ca|424:" +
  "2101|425:4bd 4bf|428:49a 20a9|429:222|430:212d|431:1b0 1ee9 1eeb 1eed 1eef 1ef1|432:462|434:2048|436:2049|437:46" +
  "6|438:1a4|439:214a|440:149|442:414 42a|443:4a0 52c|445:44a 4c3|446:427 4b8 4ba 4cb 4f4|449:4b6|451:3d3|453:41b 1" +
  "e9e|455:512|456:52e 2100 211d|457:50e|460:4c5|461:38e|462:2141|463:4b5|464:3c6 3d5 3fb 444 20b7|465:47 11c 11e 1" +
  "20 122 193 1e4 1e6 1f4 1e20 20b2|466:46a 526|467:44 55 d0 d9-dc 10e 110 168 16a 16c 16e 170 172 181 189 1b2 1d3 " +
  "1d5 1d7 1d9 1db 214 216 244 3a0 40f 41f 4c7 1e0a 1e0c 1e0e 1e10 1e12 1e72 1e74 1e76 1e78 1e7a 1ee4 1ee6 2145|468" +
  ":26 528 214b|469:1efc 210c 214d|472:18f 4a5 4d8 4da|474:48 124 126 21e 220 397 402 40b 41d 426 465 1e22 1e24 1e2" +
  "6 1e28 1e2a|475:2110|476:bc 235 524|477:43c|480:436 4c2 4dd|483:4a2 4c9 4ce|486:4e d1 143 145 147 14a 19d 1f8 39" +
  "d 50c 1e44 1e46 1e48 1e4a|487:3c8 471|488:3d8|490:24a 1efa 2127|491:376 40d 418-419 4e2 4e4|493:bd|494:2122|496:" +
  "20a7|497:44b 4f9 210d 2115 213c 213f|498:4a8|499:4f 51 be d2-d6 d8 14c 14e 150 1af 1d1 1ea 1ec 1fe 20c 20e 22a 2" +
  "2c 22e 230 398 39f 41e 469 4e6 51a 1e4c 1e4e 1e50 1e52 1ecc 1ece 1ed0 1ed2 1ed4 1ed6 1ed8 1ee8 1eea 1eec 1eee 1e" +
  "f0 20bb 211a|500:19f 1b1 1c8 3a9 3c9 3ce 3f4 472 4e8 4ea 2126|501:1a0 1eda 1edc 1ede 1ee0 1ee2|502:48a|503:77 17" +
  "5 51d 1e81 1e83 1e85 1e87 1e89 1e98|504:461 47f 2057|506:2026|509:497 205c|510:1c7|511:20aa|514:3a6 3a8 424 470|" +
  "515:516|517:505 515 2121|518:18a 20bc 2120|521:4a4|523:517 521|524:38f|525:47a 2105|526:2058|527:2131|528:389|52" +
  "9:38c|530:2059|531:25|532:a9 ae 2117|533:20a8 2112|535:44e 203b 2118|536:212c|538:459|540:1a3|543:46d 4bc 4be 21" +
  "1c|544:2114|546:416 4c1 4dc|547:3d6 2047|549:42b 4f8 509|551:4b4 2106|552:e6 1e3 1fd 221 4a7 4d5|558:211b|559:21" +
  "09|560:1cc 523|563:c6 1e2 1fc 4d4 519|567:45a|574:448|575:40 503|577:502|578:47d 496|579:449 504|580:4d 39c 3fa " +
  "41c 1e3e 1e40 1e42|581:518|586:4cd 50b|588:460 47e ac00-d7a3 ffa0-ffbe ffc2-ffc7 ffca-ffcf ffd2-ffd7 ffda-ffdc|5" +
  "90:464|593:152|594:468|595:57 174 51c 1e80 1e82 1e84 1e86 1e88|597:195|598:6d 1e3f 1e41 1e43 20a5|599:409 213a|6" +
  "00:1f6|605:153 514|613:40a|620:20af|622:238-239|629:46c|631:508|636:2103|640:2001 2003 2014-2015 2053 2190-2199 " +
  "21b8-21b9 21c4-21c6 21cb-21cc 21d0 21d2 21d4 21e6-21e9 21f5 2200 2202-2203 2205-220b 220f 2211 2213 2215 221a 22" +
  "1d-2220 2223 2225-222e 2234-2237 223d 2243 2245 2248 224c 2260-2262 2264-2267 226a-226b 226e-226f 2272-2273 2276" +
  "-2277 2282-2287 228a-228b 2295-2299 22a0 22a5 22bf 22da-22db 22ef 2460-24ff 25a0-25ab 25b1-25b3 25b6-25b7 25bc-2" +
  "5bd 25c0-25c1 25c6-25c7 25c9-25cb 25ce-25d3 25e2-25e6 25ef 3000-3029 3030-303f 3041-3096 309b-30ff 4e00-9fef ff0" +
  "1-ff60 ffe0-ffe6|645:520|649:50a|651:1cb|652:2116|656:47c|659:19c 214f|661:1ca|663:428|666:429|673:42e|675:4a6|6" +
  "77:210b|688:1a2|694:1c6 1f3|698:522|700:479|715:2042|739:2133|744:52b|753:2030|768:1c5 1f2|780:478|826:1c4 1f1|8" +
  "82:213b|897:52a|988:2031";
const LEFT =
  "22 27 2018-2019 201c-201d|26|28 5b 7b|2c 2e 201a 201e|2d 2013-2015|41 c0-c5 100 102 1fa 1e00 1ea0 1ea2 1ea4 1ea6" +
  " 1ea8 1eaa 1eac 1eae 1eb0 1eb2 1eb4 1eb6|42 392 3c3|43 4b 58 c7 106 108 10a 10c 136|44 4f 51 d0 d2-d6 d8 10e 110" +
  " 14c 14e 150 1fe 1ecc 1ece 1ed0 1ed2 1ed4 1ed6 1ed8|45 c6 c8-cb 112 114 116 118 11a 152 1fc 1eb8 1eba 1ebc 1ebe " +
  "1ec0 1ec2 1ec4 1ec6|46|4c 139 13b 13d 13f 141|50 de|52|54 162 164 166 21a|55 d9-dc 168 16a 16c 16e 170 172 1ee4 " +
  "1ee6|56-57 174 1e80 1e82 1e84|59 dd 176 178 1ef2 1ef4 1ef6 1ef8|5a 179 17b 17d|5f|61 68 6d-6e e0-e5 101 103 105 " +
  "125 144 146 149 14b 1fb 3ae 3b7 430 434-435 446 449 450-451 48b 4a3 4b5 4b7 4bd 4bf 4c6 4ca 4ce 4d1 4d3 4d5 4d7 " +
  "507 513 1e01 1e3f 1ea1 1ea3 1ea5 1ea7 1ea9 1eab 1ead 1eaf 1eb1 1eb3 1eb5 1eb7|62 65 6f-70 e6 e8-eb f0 f2-f6 f8 f" +
  "e 113 115 117 119 11b 14d 14f 151 153 1fd 1eb9 1ebb 1ebd 1ebf 1ec1 1ec3 1ec5 1ec7 1ecd 1ecf 1ed1 1ed3 1ed5 1ed7 " +
  "1ed9|63 74 163 165 167 21b|66|72 155 157 159|76-77 79 fd ff 175 177 1e81 1e83 1e85 1ef3 1ef5 1ef7 1ef9|78 138|a1" +
  "|ab 2039|bb 203a|bf|ee-ef 129 12b 20b 457 1e2f|104|10f 13e|12e|1a0 1eda 1edc 1ede 1ee0 1ee2|1a1 1edb 1edd 1edf 1" +
  "ee1 1ee3|1af 1ee8 1eea 1eec 1eee 1ef0|1b0 1ee9 1eeb 1eed 1eef 1ef1|386 391 394 39b|38a 399 3aa|38c 398 39f|38e 3" +
  "a5 3ab 3d2-3d4|38f 3a9 2126|390 3ca|393 3a4|396|39a 3a7|39e|3a1|3a3|3a6|3a8|3ac 3b1|3af 3b9|3b3 3bd|3b6|3b8|3ba|" +
  "3bb|3bf 3c1 3c6 3cc|3c7|3d1|402 409-40b 42a 42c|403 413 422 490 4ac 4f6|404 421 464 480 4aa|405|40c 416 41a 425 " +
  "49c 49e 4a0 4c1 4dc 4fe|40e 423 474 476 4ee 4f0 4f2|410 466 468 4d0 4d2|411|412 417 46e 498 4de|414 426 429 48a " +
  "4a2 4b4 4b6 4c5 4c9 4cd 506 512|41e 42d-42e 460 472 47a 47c 47e 4d8 4da 4e6 4e8 4ea 4ec|420 48e|424|432 437 499 " +
  "4df|433 442 453 491 4a5 4ad 4f7|436 43a 445 45c 49d 49f 4a1 4c2 4dd|43e 440 444 44d-44e 471 473 47b 47d 48f 4a9 " +
  "4d9 4db 4e7 4e9 4eb 4ed|443 45e 461 475 477-479 47f 4ef 4f1 4f3|44a 44c 459-45a 463 48d|452 45b 4e0|462 48c|467 " +
  "469|46a 46c|470|492 4a4 4fa|493 4fb|494|495|496 49a 4b2 4fc|497 49b 4b3 4fd 4ff|4a6|4a7|4a8|4ae 4b0|4af 4b1|4ba|" +
  "4bb|4bc 4be|4c3|4c4 510|502 504 508 50a|503 505 509 50b 50f|50c|50d|50e";
const RIGHT =
  "22 27 2019 201d|26|29 5d 7d|2c 2e 201a 201e 2026|2d 2013-2015|3f|41 c0-c5 100 102 104 1fa 1e00 1ea0 1ea2 1ea4 1e" +
  "a6 1ea8 1eaa 1eac 1eae 1eb0 1eb2 1eb4 1eb6|43 47 4f 51 c7 d2-d6 d8 106 108 10a 10c 11c 11e 120 122 14c 14e 150 1" +
  "52 1a0 1fe 1ecc 1ece 1ed0 1ed2 1ed4 1ed6 1ed8 1eda 1edc 1ede 1ee0 1ee2|49|4a|54 162 164 166 21a|55 d9-dc 168 16a" +
  " 16c 16e 170 172 1af 1ee4 1ee6 1ee8 1eea 1eec 1eee 1ef0|56-57 174 1e80 1e82 1e84|58|59 dd 176 178 1ef2 1ef4 1ef6" +
  " 1ef8|5a 179 17b 17d|61 e1-e6 101 103 105 1fb 1fd 1e01 1ea1 1ea3 1ea5 1ea9 1eab 1ead 1eaf 1eb1 1eb3 1eb5 1eb7|62" +
  " 68 6b-6c fe 125 137 13a 13c 13e 140|63-65 6f 71 e0 e7-eb f2-f6 f8 107 109 10b 10d 10f 111 113 115 117 119 11b 1" +
  "4d 14f 151 153 1a1 1ff 1eb9 1ebb 1ebd 1ebf 1ec3 1ec5 1ec7 1ecd 1ecf 1ed1 1ed5 1ed7 1ed9 1edb 1edd 1edf 1ee1 1ee3" +
  "|66 74 163 165 167 21b|67 11d 11f 121 123|6a|6d-6e 70 72 75 f9-fc 138 144 146 14b 155 157 169 16b 16d 16f 171 17" +
  "3 1b0 1e3f 1ee5 1ee7 1ee9 1eeb 1eed 1eef 1ef1|73 15b 15f 219|76-79 fd ff 175 177 1e81 1e83 1e85 1ef5 1ef7 1ef9|7" +
  "a 17a 17c 17e|ab 2039|bb 203a|c6 1fc|127|390 3ca|391 394 39b|396|398 39f|3a3|3a4|3a5 3ab 3d2 3d4|3a6|3a7|3a8|3a9" +
  " 2126|3ac 3b1 3bf 3c2-3c3 3c6 3cc|3ad 3b5|3ae 3b7 3ba 3bc|3af 3b9|3b0 3c5 3c8-3c9 3cb 3cd-3ce|3b3 3bd|3b4|3b6|3b" +
  "8|3bb|3c0 3c4|3c1|3c7|3d1|402 40b 42a 4a0 4b4 50e|404 41e 421 460 472 478 47a 47c 47e 480 4a8 4aa 4e6 4e8 4ea 50" +
  "c|405|408|409 414 41b 4c5 508 512|40e 423 4ee 4f0 4f2|410 466 4d0 4d2 4d4|416 425 496 4b2 4c1 4dc 4fc 4fe|417 42" +
  "d 46e 498 4de 4ec|422 4ac|424|427 470 4b6 4b8 4cb 4f4|42f|430 4d1 4d3 4d5 4d9 4db|432-433 438-43a 43c-43d 43f-44" +
  "0 446 448-449 44b-44c 44e 453 45a 45c-45d 45f 465 469 46d 48b 48f 491 495 49b 49d 4a3 4a5 4a7 4bb 4c4 4c8 4ca 4c" +
  "e 4e3 4e5 4f7 4f9 50b|434 43b 459 467 4c6 509 513|435 43e 441 444 450-451 454 473 479 47b 47d 481 4a9 4ab 4d7 4e" +
  "7 4e9 4eb 501 503 50d 511|436 445 497 4b3 4c2 4dd 4fd 4ff|437 44d 499 4df 4ed|442 44a 4a1 4ad 4b5 50f|443 45e 4e" +
  "f 4f1 4f3|447 4b7 4b9 4cc 4f5|44f|452 45b 48d 49f|455|461 475 477 47f|462 48c 492 49e 4fa|46a|46b|46f|471|474 47" +
  "6|4ae 4b0|4af 4b1|4bc 4be|4bd 4bf|4d8 4da|4e1|500 502|504 506|505 507|510|1ea7|1ec1 1ed3";
const KERNING =
  "6:-45 10:13 12:13 14:6 16:-26 18:-38 20:-19 22:-19 23:-19 28:-51 30:38 31:-45 41:-26 42:-13 43:-13 47:-19 48:-13" +
  " 52:-19 55:13 59:-38 61:-45 68:-13 70:-45 71:-38 79:-19 85:-6 93:-45 97:-26 98:-38|10:-38 12:-13 14:-19|9:58 21:" +
  "26|7:-32 10:-45 11:-13 12:-38 14:-38 33:-26 35:-45 36:-38 37:-32 39:-38 49:-13 55:-45 56:-32 64:-45 65:-26 66:-5" +
  "1 74:-32 76:-38 86:-38 87:-38 89:-38 94:-45 95:-32|10:-26 35:-26 55:-26 64:-26 74:-13|0:-45 7:-13 9:32 10:-45 12" +
  ":-26 14:-38|3:-6|7:-13 26:-13|3:-26 6:-13 10:-19 12:-6 13:-13 14:-6 15:-6 57:-6|9:38|2:13 3:-38 5:13 6:-13|0:-51" +
  " 7:-13 10:-13 11:-6 12:-13 14:-19|1:-6 3:-83 6:-32 13:-13 15:-6 26:-13 28:-19|26:-6|1:-13 3:-38 4:-26 5:13 6:-45" +
  " 7:-13 10:13 16:-51 18:-45 20:-45 22:-32 23:-38 24:-13 25:-26 26:-38 27:-19 97:-51 98:-45|3:-13 6:-6|3:-32 5:13 " +
  "6:-26 7:-6 16:-13 18:-13 20:-6 22:-6 23:-6 26:-19 27:-6 97:-13 98:-13|1:-19 3:-38 5:13 6:-38 7:-13 16:-32 18:-32" +
  " 20:-32 22:-19 23:-26 25:-13 26:-51 27:-19 97:-32 98:-32|7:-6 26:-13|9:61|0:-6|0:-6 24:-13 25:-6|0:13|0:38 2:26 " +
  "3:-13|0:26 3:-102 16:-13 18:-13 20:-6 97:-13 98:-13|0:26 3:-26 5:13|18:-13 98:-13|9:32 10:-13 12:-6 14:-19|10:-1" +
  "9 12:-6 14:-19 35:-19 36:-19 55:-6 64:-19|10:-38 12:-19 13:-13 14:-51 34:-6 35:-38 36:-51 38:-13 55:-26 60:-13 6" +
  "2:-13 64:-38 66:-13 67:-6|9:64 10:-26 12:-19 14:-26|2:32|0:-45 7:-13 9:70 10:-45 12:-26 14:-38|0:26 2:45 5:51 17" +
  ":19 29:45|9:32|6:-13 8:13 10:38 12:45 13:32 14:38|17:13 19:26 24:32|6:-19 7:-6 8:13 10:45 12:45 13:32 14:38 16:-" +
  "19 18:-13 20:-13 97:-13 98:-6|17:13 19:32 24:32|0:-45 33:-13 35:-45 36:-38 37:-13 39:-26|30:19|3:-26 31:-13 32:-" +
  "6 34:-6 35:-19 36:-6 38:-13 39:-6 50:-6|3:-38 26:-51 27:-19 30:32 31:-38 33:-13 37:-19 40:-6 41:-32 42:-26 43:-1" +
  "9 44:-19 45:-19 47:-19 52:-38|35:-13 36:-6|0:-13 30:13 46:-6|3:-38 4:-26 26:-38 27:-19 30:19 31:-51 33:-19 37:-3" +
  "2 40:-19 41:-45 42:-32 43:-32 44:-26 45:-32 46:-13 47:-19 52:-45 53:-13 54:-13|26:-13 30:13 33:-6 37:-19|26:-13 " +
  "33:-13 37:-19 51:-6|30:6|3:-83 26:-13 30:6 31:-32 32:-6 38:-13 47:-19 50:-13 52:-13|26:-6 30:10|3:-32 31:-13 32:" +
  "-19 34:-6 35:-26 36:-19 38:-6 50:-6|3:-38 30:13 31:-26 33:-6 52:-6|42:13 50:13|0:-26 46:-6 51:-6|3:-26 50:-6|4:-" +
  "32 30:19 41:-13 45:-6 47:-13 49:-6 51:-13|3:-13|41:-13|0:-38 41:-6 46:-13 51:-13|0:-6 46:-13|3:-19 4:-13 41:-13 " +
  "47:-13 53:13|3:-19|0:-26 55:-38 60:-13 64:-32 66:-32 74:-13 75:-13 76:-13 81:-13 86:-26 87:-32 88:-13 94:-32 95:" +
  "-19|3:-38 4:-26 26:-38 27:-19 56:-13 59:-32 61:-45 64:13 65:-26 68:-51 69:-32 70:-38 71:-45 72:-13 73:-13 74:-26" +
  " 75:-26 76:-32 77:-19 79:-38 80:-13 83:-32 85:-32 88:-26 89:-32 90:-45 92:-19 93:-45 95:-32|26:-13 56:-13 65:-13" +
  " 76:-13 89:-13 93:-13 95:-13|95:-13|26:-13 56:-13 65:-13 66:-13 76:-13 89:-32 93:-13 95:-13 96:-6|3:-38 26:-32 2" +
  "7:-13 56:-6 59:-32 61:-45 65:-19 67:-6 70:-38 71:-13 76:-13 78:32 79:-6 89:-13 90:-19 93:-45|0:-45 55:-32 64:-45" +
  " 65:-13 66:-32 74:-13 76:-13 81:-13 86:-26 87:-38 89:-32 91:-6 94:-45 95:-19|0:-13 61:-6 66:-13 89:-13|3:-26 86:" +
  "-6 87:-6 94:-13|58:70 92:13 95:-13|3:-26 55:-6 59:-13 60:-13 61:-13 62:-13 63:-6 64:-19 66:-13 70:-6 86:-6 87:-6" +
  " 94:-13|3:-83 26:-13 59:-38 61:-32 62:-13 70:-32 82:-6 93:-26|3:-26 55:-13 59:-13 60:-19 61:-13 62:-13 63:-13 64" +
  ":-19 70:-13 86:-6 87:-19 94:-13|77:19|3:-32 4:-13 70:-19 71:-6|71:-13 76:-13 90:-13|0:-6 72:-13 74:-6 75:-6 76:-" +
  "6 95:-6|3:-26 70:-13|0:-38 72:-13 74:-32 75:-19 76:-26 80:-13 88:-19 90:-13 92:-13 95:-32|0:-6 95:-13|0:-26 55:-" +
  "13 64:-26 66:-26 74:-13 86:-19 87:-19 94:-32|0:-45 71:-13 74:-32 75:-19 76:-19 80:-13 85:-6 88:-13 90:-13 95:-38" +
  "|94:-6|3:-45 59:-19 61:-26 70:-13 93:-26|3:-32 4:-13 55:13 56:-13 59:-26 61:-38 64:13 65:-19 69:-19 70:-32 71:-2" +
  "6 72:-13 73:-13 76:-32 78:13 79:-19 83:-13 85:-19 89:-13 90:-19 93:-32 95:-13|3:-19 70:-19 71:-13|0:-19 55:-19 5" +
  "8:32 64:-19 66:-26 74:-13 76:-13 86:-19 87:-13 94:-19 95:-19|0:-19 95:-13|56:-13 58:70 65:-19 74:-13 76:-32 84:1" +
  "9 85:-6 89:-32 90:-13 95:-13|71:-6 76:-6 95:-13|0:-51 55:-32 58:32 64:-58 66:-38 74:-26 76:-13 86:-45 87:-32 89:" +
  "-19 90:-13 94:-58 95:-26|0:-45 74:-32 76:-13 80:-13 88:-13 90:-13 95:-45|55:-13 64:-19 86:-6 87:-6 94:-13|3:-38 " +
  "56:-13 59:-26 61:-38 65:-19 68:-26 69:-19 70:-32 71:-32 76:-26 77:-13 78:13 79:-26 83:-13 85:-13 90:-26 91:-6 93" +
  ":-26 95:-13 96:-6|3:-26 70:-6|0:-19 55:-13 64:-38 66:-26 74:-13 75:-6 76:-6 86:-19 87:-32 94:-26 95:-13|0:-32 74" +
  ":-13 75:-13 88:-13 95:-26|64:-13 86:-6 87:-6 94:-6|0:-19 58:32 64:-13 65:-13 66:-26 74:-19 76:-13 80:-6 86:-13 8" +
  "7:-13 88:-6 89:-32 90:-13 94:-26 95:-32|76:-13|0:-32 55:-26 60:-19 61:-19 62:-19 64:-45 66:-19 72:-13 74:-19 76:" +
  "-13 82:-13 86:-19 87:-26 94:-19 95:-13|0:-32 72:-13 74:-19 75:-13 76:-13 95:-32|3:-26 61:-6 62:-13 64:-13 86:-6 " +
  "87:-6|0:-13 72:-6 75:-6 95:-13|0:-26 55:-19 61:-13 62:-13 64:-19 66:-13 74:-13 86:-13 87:-13 94:-13";

function spans(text, value, into) {
  for (const part of text.split(" ")) {
    const [first, last] = part.split("-").map(code => parseInt(code, 16));
    into.push([first, last === undefined ? first : last, value]);
  }
}

// Gives the value of a code point; the spans do not overlap.
function lookup(rows) {
  const all = [];
  rows.forEach(([text, value]) => spans(text, value, all));
  all.sort((a, b) => a[0] - b[0]);
  const known = new Map();
  return code => {
    if (!known.has(code)) {
      let low = 0, high = all.length - 1, found;
      while (low <= high && found === undefined) {
        const middle = (low + high) >> 1, [first, last, value] = all[middle];
        if (code < first) high = middle - 1;
        else if (code > last) low = middle + 1;
        else found = value;
      }
      known.set(code, found);
    }
    return known.get(code);
  };
}

let font = null;

function fontOf() {
  if (!font) {
    font = {
      advance: lookup(ADVANCES.split("|").map(row => row.split(":")).map(([width, codes]) => [codes, Number(width)])),
      left: lookup(LEFT.split("|").map((codes, index) => [codes, index])),
      right: lookup(RIGHT.split("|").map((codes, index) => [codes, index])),
      kerning: KERNING.split("|").map(row => new Map(row.split(" ").map(pair => pair.split(":").map(Number))))
    };
  }
  return font;
}

// The width of a label in 1/64 px, null when a character is not in the table: nothing is guessed.
function width(text) {
  const {advance, left, right, kerning} = fontOf();
  let total = 0, row;
  for (const char of text) {
    const code = char.codePointAt(0), own = advance(code);
    if (own === undefined) return null;
    if (row !== undefined) total += kerning[row].get(right(code)) || 0;
    total += own;
    row = left(code);
  }
  return total;
}

const over = text => {
  // No character is wider than 10 px, so eight are the fewest that can be over.
  const wide = text.length > 7 ? width(text) : 0;
  return wide !== null && wide > ROOM * 64;
};

// In whole px as the label test prints it; with a decimal where the whole px would say that it fits.
function pixels(text) {
  const wide = width(text), whole = (wide + 32) >> 6;
  return whole > ROOM ? String(whole) : (Math.ceil(wide / 6.4) / 10).toFixed(1);
}

// A text as the toolbar shows it (ribbonButtonLabel): without the mnemonic's "&" and the closing dots.
function shown(text) {
  return text.replace(/&([^])/g, "$1").split(/\s+/).join(" ").trim().replace(/(…|\.\.\.)$/, "").trim();
}

// ---- What a source file says of commands, as tools/command-labels/command-labels.py reads it

const PIECES = /\/\/[^\n]*|\/\*[^]*?(?:\*\/|$)|"(?:[^"\\\n]|\\[^])*"|'(?:[^'\\\n]|\\[^])*'/g;
const LITERAL = '"(?:[^"\\\\\\n]|\\\\.)*"';
const LITERALS = `${LITERAL}(?:\\s*${LITERAL})*`;
const TEXT = `(?:((?:\\w+::)*\\w+)\\s*::\\s*)?\\b(tr|translate|QT_TRANSLATE_NOOP)\\s*\\(\\s*(?:(${LITERAL})\\s*,\\s*)?` +
  `(${LITERALS})\\s*(?:,\\s*(${LITERAL})\\s*)?\\)`;
const WHOLE_TEXT = new RegExp(`^\\s*${TEXT}\\s*$`);
const WRAPPED = /^\s*(?:(?:QStringLiteral|QLatin1String|QLatin1StringView|QString::fromLatin1|QString::fromUtf8|QString)\s*\(\s*)?(?:"([a-z0-9_]+(?:\.[a-z0-9_]+)+)"|((?:\w+::)*\w+)\s*(?:\(\s*\))?)\s*\)?\s*$/;
const CONSTANT_NAME = /^(?:k[A-Z]\w*|\w*Command)$/;
// A literal that may be a command's id, and what stands before one that a constant or a function gives.
const ID = /"([a-z0-9_]+(?:\.[a-z0-9_]+)+)"/g;
const CONSTANT = /\b(\w+)\s*(?:\[\s*\]\s*)?(?:=|\{|\(\s*\)\s*(?:const\s*)?\{\s*return\b)\s*(?:\w+(?:::\w+)?\s*\(\s*)?$/;
const CALL = /\b(?:tr|translate|QT_TRANSLATE_NOOP)\s*\(/g;

const unquote = literals => (literals.match(new RegExp(LITERAL, "g")) || []).map(piece => piece.slice(1, -1)
  .replace(/\\(.)/g, (all, c) => c === "n" ? "\n" : c === "t" ? "\t" : c)).join("");

// Gives the line of a place; the text is split once.
function liner(text) {
  let starts = null;
  return at => {
    if (!starts) {
      let next = 0;
      starts = text.split("\n").map(line => (next += line.length + 1) - line.length - 1);
    }
    let low = 0, high = starts.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (starts[middle] <= at) low = middle + 1;
      else high = middle;
    }
    return low;
  };
}

// The two branches of `c ? a : b`, or the expression alone.
function branches(expression) {
  const question = expression.indexOf("?");
  if (question < 0) return [expression];
  const parts = expression.slice(question + 1).split(/(?<!:):(?!:)/);
  return parts.length === 2 ? parts : [];
}

// Where the argument or statement begins that ends at `end`, and where the one ends that begins at `start`.
function startOf(code, end) {
  let depth = 0;
  for (let k = end - 1; k >= 0; k--) {
    const c = code[k];
    if (c === ")" || c === "]" || c === "}") depth++;
    else if (c === "(" || c === "[" || c === "{") {
      if (!depth) return k + 1;
      depth--;
    } else if (!depth && (c === "," || c === ";")) return k + 1;
  }
  return 0;
}

function endOf(code, start) {
  let depth = 0;
  for (let k = start; k < code.length; k++) {
    const c = code[k];
    if (c === '"') for (k++; k < code.length && code[k] !== '"'; k++) k += code[k] === "\\" ? 1 : 0;
    else if (c === "(" || c === "[" || c === "{") depth++;
    else if (c === ")" || c === "]" || c === "}") {
      if (!depth) return k;
      depth--;
    } else if (!depth && (c === "," || c === ";")) return k;
  }
  return code.length;
}

class Source {
  constructor(path, text) {
    this.path = path;
    this.code = text.replace(PIECES, piece => piece[0] === "/" ? piece.replace(/[^\n]/g, " ") : piece);
    this.constants = new Map();
    this.declared = new Map();
    this.members = [];
  }

  read() {
    const code = this.code;
    for (const literal of code.matchAll(ID)) {
      const [, name] = CONSTANT.exec(code.slice(Math.max(0, literal.index - 120), literal.index)) || [], id = literal[1];
      if (name && CONSTANT_NAME.test(name)) this.constants.set(name, this.constants.has(name) && this.constants.get(name) !== id ? null : id);
    }
    this.classes = null;
  }

  // The classes of tr() without one: those that declare a context, and where member functions begin.
  readClasses() {
    const code = this.code;
    this.classes = true;
    if (code.includes("Q_DECLARE_TR_FUNCTIONS")) for (const match of code.matchAll(/\b(?:struct|class)\s+(\w+)\s*(?::[^{;]*)?\{\s*Q_DECLARE_TR_FUNCTIONS\s*\(\s*([\w:]+)\s*\)/g)) {
      this.declared.set(match[1], match[2]);
    }
    this.inside = /^namespace\s+mitcad\s*\{/m.test(code) ? "mitcad::" : "";
    for (const match of code.matchAll(/^[A-Za-z_][\w:<>,*& ]*?\b((?:\w+::)*?\w+)::~?\w+\s*\(/gm)) this.members.push([match.index, match[1]]);
  }

  // The command that an expression names: its id, "$kName" for a constant of another file, else null.
  command(term) {
    const match = WRAPPED.exec(term);
    if (!match) return null;
    if (match[1]) return match[1];
    const name = match[2].split("::").pop();
    if (!CONSTANT_NAME.test(name)) return null;
    return this.constants.has(name) ? this.constants.get(name) : "$" + name;
  }

  commands(expression) {
    const all = branches(expression).map(term => this.command(term));
    return all.length && all.every(one => one) ? all : [];
  }

  qualified(name) {
    if (!this.classes) this.readClasses();
    if (this.declared.has(name)) return this.declared.get(name);
    return name.includes("::") || /^Q(Object|CoreApplication|Application|GuiApplication)$/.test(name) ? name : this.inside + name;
  }

  // [context, source, comment] of each branch of an expression that is a text, or [].
  texts(start, end) {
    const out = [];
    for (const branch of branches(this.code.slice(start, end))) {
      const match = WHOLE_TEXT.exec(branch);
      if (!match) return [];
      const [, cls, call, context, source, comment] = match, literal = call !== "tr";
      if (literal !== (context !== undefined)) {
        // tr("source", "comment") reads as a context and a source.
        if (literal || comment !== undefined) return [];
        out.push([this.contextAt(cls, start), unquote(context), unquote(source)]);
      } else out.push([literal ? unquote(context) : this.contextAt(cls, start), unquote(source), comment ? unquote(comment) : ""]);
    }
    return out.every(text => text[0]) ? out : [];
  }

  contextAt(cls, at) {
    if (cls) return this.qualified(cls);
    if (!this.classes) this.readClasses();
    let near = "";
    for (const [start, name] of this.members) {
      if (start > at) break;
      near = name;
    }
    return near && this.qualified(near);
  }

  // Where the function begins that a place is in: after the last brace that closes one.
  functionAt(at) {
    if (!this.ends) this.ends = [0, ...[...this.code.matchAll(/\n\}/g)].map(match => match.index + 2)];
    let low = 0, high = this.ends.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (this.ends[middle] <= at) low = middle + 1;
      else high = middle;
    }
    return this.ends[low - 1];
  }

  // The commands of the variable `name` at a place: from its `.id =`, or from the call that makes it.
  owner(name, at) {
    const from = this.functionAt(at), before = this.code.slice(from, at);
    const all = [...before.matchAll(new RegExp(`\\b${name}\\s*(?:(?:\\.|->)\\s*id\\s*=(?!=)|=\\s*\\w+\\s*\\()`, "g"))];
    if (!all.length) return null;
    const last = all[all.length - 1], start = from + last.index + last[0].length;
    const expression = this.code.slice(start, endOf(this.code, start));
    return {expression, between: this.code.slice(start, at), commands: this.commands(expression)};
  }
}

// [{command, kind, weight, text, line}] and [{command, hidden: true}] of a file; "own" is a short label that the
// definition gives, "name" its name (weight 3 `.name =`, 2 the text right after the id, 1 one further on).
function scan(path, text) {
  const out = [];
  if (path !== FIT && (path.startsWith("app/tests/") || /Test[^/]*$/.test(path))) return {found: [], constants: []};
  if (text.search(ID) < 0 && !text.includes("CommandDef")) return {found: [], constants: []};
  const source = new Source(path, text), code = source.code, lineAt = liner(code);
  if (path === LABELS || path === FIT) {
    // The tables of short labels, and the label test's table of the commands whose definition cannot be read.
    const entry = new RegExp(`\\{\\s*(${LITERAL})\\s*,\\s*(?:${LITERAL}\\s*,\\s*)?QT_TRANSLATE_NOOP\\(\\s*(${LITERAL})\\s*,\\s*(${LITERAL})\\s*\\)\\s*\\}`, "g");
    const named = new RegExp(`\\{\\s*(${LITERAL})\\s*,\\s*\\{\\s*(${LITERAL})\\s*,\\s*(${LITERAL})\\s*\\}\\s*,\\s*\\{([^{}]*)\\}\\s*\\}`, "g");
    const button = new RegExp(`\\{\\s*(${LITERAL})\\s*,\\s*(${LITERAL})\\s*\\}`, "g");
    const tables = path === LABELS ? {kShortLabels: ["short", entry], kOwnContextLabels: ["short", entry], kEdgeNameLabels: ["own", entry]}
      : {kCommandTexts: ["test", named], kOwnButtons: ["button", button]};
    for (const name of Object.keys(tables)) {
      const block = new RegExp(`\\b${name}\\[\\]\\s*=\\s*\\{([^]*?)\\n\\};`).exec(code), [kind, row] = tables[name];
      if (!block) continue;
      const at = block.index + block[0].indexOf("{") + 1;
      for (const match of block[1].matchAll(row)) {
        const parts = match.slice(1, 4).map(part => part && unquote(part)), line = lineAt(at + match.index);
        if (kind === "button") out.push({command: "the button " + parts[1], kind, weight: 3, text: [parts[0], parts[1], ""], line});
        else out.push({command: parts[0], kind, weight: 3, text: [parts[1], parts[2], ""], line, part: Boolean(match[4] && match[4].trim())});
      }
    }
    return {found: out, constants: []};
  }
  source.read();
  const starts = new Set();
  for (const match of code.matchAll(CALL)) {
    const start = startOf(code, match.index);
    if (starts.has(start)) continue;
    starts.add(start);
    const statement = /^[^"]*?(\w+)\s*(?:\.|->)\s*(name|shortLabel)\s*=(?!=)/.exec(code.slice(start, match.index));
    if (!statement && code[start - 1] !== ",") continue;
    let commands = [], kind = "name", weight = 3;
    if (statement) {
      const owner = source.owner(statement[1], start);
      commands = owner ? owner.commands : [];
      if (statement[2] === "shortLabel") kind = "own";
    } else {
      for (let at = start, skipped = 0; skipped < 4 && at > 0 && code[at - 1] === ","; skipped++) {
        const previous = startOf(code, at - 1);
        commands = source.commands(code.slice(previous, at - 1));
        weight = !skipped && /[({]/.test(code[previous - 1] || "") ? 2 : 1;
        if (commands.length || source.texts(previous, at - 1).length) break;
        at = previous;
      }
    }
    if (!commands.length) continue;
    const begin = statement ? start + statement[0].length : start, texts = source.texts(begin, endOf(code, begin));
    if (!texts.length || texts.some(one => one[1].includes("(*."))) continue;
    if (texts.length !== 1 && texts.length !== commands.length) continue;
    commands.forEach((command, index) => out.push({command, kind, weight, text: texts[index] || texts[0],
      line: lineAt(match.index)}));
  }
  for (const match of code.matchAll(/\b(\w+)\s*(?:\.|->)\s*hiddenInUi\s*=\s*true\s*;/g)) {
    const owner = source.owner(match[1], match.index);
    if (!owner) continue;
    let commands = owner.commands;
    if (owner.expression.includes("?")) {
      // `def.id = edits ? a : b;` and `if (edits) { def.hiddenInUi = true; }`: only a.
      const condition = owner.expression.split("?")[0].trim(), inside = /\bif\s*\(([^()]*)\)\s*\{[^{}]*$/.exec(owner.between);
      const first = source.command(branches(owner.expression)[0] || "");
      if (inside) commands = first && inside[1].trim() === condition ? [first] : [];
    } else if (!commands.length) {
      // The id is a parameter: every command that this file makes with the function.
      const from = source.functionAt(match.index), id = /(\w+)\s*\)?\s*$/.exec(owner.expression);
      const made = id && [...code.slice(from, match.index).matchAll(new RegExp(`^\\w+ (\\w+)\\([^)]*\\b${id[1]}\\b`, "gm"))].pop();
      if (made) {
        commands = [...code.matchAll(new RegExp(`\\b${made[1]}\\s*\\(`, "g"))].flatMap(({index, 0: all}) =>
          source.commands(code.slice(index + all.length, endOf(code, index + all.length))));
      }
    }
    commands.forEach(command => out.push({command, hidden: true}));
  }
  return {found: out, constants: [...source.constants].filter(([, id]) => id)};
}

// The text of a source that may speak of commands, else "": the generated texts of the model's messages alone, over
// 3 million characters, are more than the memory of a check.
const textOf = file => file.has(/CommandDef|"[a-z0-9_]+(?:\.[a-z0-9_]+)+"/) ? file.text || "" : "";

const textKey = ([context, source, comment]) => ["text", context, source, comment].join("\u0001");

// By the text, the commands that may show it; by the command, all that is known of it; a constant both ways.
function labels(file) {
  const {found, constants} = scan(String(file.path), textOf(file)), rows = {};
  const add = (key, value) => (rows[key] = rows[key] || []).push(value);
  for (const one of found) {
    add("command " + one.command, one);
    if (one.text) add(textKey(one.text), one.command);
  }
  for (const [name, id] of constants) {
    add("constant " + name, id);
    add("named " + id, name);
  }
  return rows;
}

exports.tables = {labels};

// ---- The labels of the toolbar

class Toolbar {
  constructor(ctx) {
    this.ctx = ctx;
    this.known = new Map();
    this.layout = null;
  }

  // [{path, …}] of a key, in the order of the paths.
  rows(key) {
    const rows = [...this.ctx.table("labels", ...SOURCES).get(key)];
    rows.sort((a, b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
    return rows.flatMap(row => row.value.map(value => typeof value === "string" ? value : {...value, path: String(row.path)}));
  }

  // The ids of a command that a file names; one that a constant of another file holds may have several there.
  ids(command) {
    if (command[0] !== "$") return [command];
    const all = [...new Set(this.rows("constant " + command.slice(1)))];
    return all.length === 1 ? all : [];
  }

  inLayout(command) {
    if (this.layout === null) {
      try {
        this.layout = this.ctx.file(LAYOUT).text || "";
      } catch (error) {
        this.layout = "";
      }
    }
    return this.layout.includes(`"${command}"`);
  }

  // The label of a command, {text, line, path, short}, null for one that the toolbar never shows.
  label(command) {
    if (!this.known.has(command)) this.known.set(command, this.find(command));
    return this.known.get(command);
  }

  find(command) {
    const all = this.rows("command " + command);
    if (all.length && all[0].kind === "button") return {...all[0], short: false};
    for (const name of new Set(this.rows("named " + command))) {
      if (this.ids("$" + name).length) all.push(...this.rows("command $" + name));
    }
    if (HIDDEN.includes(command) || all.some(one => one.hidden) || !this.inLayout(command)) return null;
    // The heaviest of a kind, of equal ones the last.
    const best = (kind, fits = () => true) => all.filter(one => one.kind === kind && fits(one))
      .reduce((a, b) => a && a.weight > b.weight ? a : b, null);
    const own = best("own") || best("test", one => one.text[0] === "RibbonLabel") || best("short");
    if (own) return {...own, short: true};
    const name = best("test") || best("name");
    // A name with a part ("Preferences: %1") is only made at run time.
    return name && !name.part ? {...name, short: false} : null;
  }
}

// ---- The catalogues

const ENTITIES = {amp: "&", lt: "<", gt: ">", quot: '"', apos: "'"};
const plain = text => text.replace(/&(?:#x([0-9a-fA-F]+)|#(\d+)|(\w+));/g, (all, hex, number, name) =>
  hex || number ? String.fromCodePoint(parseInt(hex || number, hex ? 16 : 10)) : ENTITIES[name] || all);

const PIECE = 65536;
// The room has space for 28 of the narrowest letters, and no short label has more. With the entities ("&amp;")
// an English label is not longer than this, and a translation is not longer than four times this.
const LONGEST = 40;
const newlines = text => text.split("\n").length - 1;

// The length of a text in its file: ctx gives and takes places in bytes of UTF-8, a string counts otherwise.
function bytes(text) {
  let all = text.length;
  for (const run of text.match(/[^\0-\x7f]+/g) || []) {
    for (let k = 0; k < run.length; k++) {
      const unit = run.charCodeAt(k);
      all += unit < 0x800 || (unit >= 0xd800 && unit < 0xe000) ? 1 : 2;
    }
  }
  return all;
}

const inTag = (tag, message) => {
  const match = new RegExp(`<${tag}>([^]*?)</${tag}>`).exec(message);
  return match ? plain(match[1]) : "";
};

// The translation of a message as a toolbar shows it when that is wider than the room, else null.
function labelOf(message) {
  const source = message.indexOf("<source>"), from = message.indexOf("<translation");
  if (source < 0 || from < 0 || message.indexOf("</source>", source) - source - 8 > LONGEST) return null;
  const open = message.indexOf(">", from), to = message.indexOf("</translation>", open);
  if (to < 0 || to - open > 4 * LONGEST || to - open < 8) return null;
  if (/type="(?:vanished|obsolete)"/.test(message.slice(from, open)) || message.includes('numerus="yes"')) return null;
  const label = shown(plain(message.slice(open + 1, to)));
  return over(label) ? label : null;
}

// [{text: [context, source, comment], label, line}] of the messages with a change in them whose translation is
// wider than the room. A check has 32 MB and a catalogue of 6 million characters is over that as one text, so
// this never asks for file.text: it reads pieces, only where something has changed.
function messages(file) {
  const out = [], names = file.find(/<name>([^<]*)<\/name>/);
  let context = "", next = 0, done = 0;
  for (const {start, end, line} of file.changes()) {
    // The change may begin inside a message, so from the last one that opens before it.
    const before = file.slice(Math.max(0, start - PIECE), start), from = before.lastIndexOf("<message");
    const opened = from < 0 ? "" : before.slice(from);
    let at = start - bytes(opened), row = line - newlines(opened);
    while (at <= end && at < file.size) {
      let piece = file.slice(at, at + PIECE), size = PIECE;
      if (at + PIECE < file.size) {
        // To the end of its last message; one longer than a piece is no label. A line's end is never inside a
        // character, as the piece's own may be.
        const last = piece.lastIndexOf("</message>"), cut = last < 0 ? piece.lastIndexOf("\n") + 1 : last + 10;
        if (cut) {
          piece = piece.slice(0, cut);
          size = bytes(piece);
        }
      }
      let close = at, own = row;
      for (const message of piece.split("</message>")) {
        const first = own, open = message.lastIndexOf("<message");
        close += bytes(message) + 10;
        own += newlines(message);
        // Two changes may lie in one message.
        if (open < 0 || close <= start || close <= done) continue;
        if (close - 10 - bytes(message.slice(open)) > end) break;
        done = close;
        const label = labelOf(message);
        if (!label) continue;
        while (next < names.length && names[next].start < close) context = plain(names[next++].groups[0]);
        out.push({text: [context, inTag("source", message), inTag("comment", message)], label,
          line: first + newlines(message.slice(0, message.indexOf("<translation")))});
      }
      row += newlines(piece);
      at += size;
    }
  }
  return out;
}

function checkCatalogue(language, file, toolbar) {
  const findings = [];
  for (const {text, label, line} of messages(file)) {
    // A command without a short label whose English name is too wide is told once, at the name. The short labels
    // have contexts of their own: RibbonLabel, DrawingRibbonLabel.
    const wide = over(shown(text[1]));
    if (wide && !text[0].endsWith("RibbonLabel")) continue;
    const ids = [...new Set(toolbar.rows(textKey(text)).flatMap(command => toolbar.ids(command)))].sort();
    const mine = ids.map(id => ({id, own: toolbar.label(id)})).filter(({own}) => own && textKey(own.text) === textKey(text));
    const cut = mine.filter(({own}) => own.short || !wide);
    if (!cut.length) continue;
    findings.push({line, message: `The label "${label}" of ${cut.map(({id}) => id).join(", ")} in the language ${language} is ` +
      `${pixels(label)} pixels wide and has room for ${ROOM} under its icon, so the toolbar cuts it. ` + (cut.some(({own}) => own.short || own.kind === "button")
        ? "Use a shorter word or a common abbreviation."
        : `Give the command a short label in ${LABELS} and translate that; its name stays whole elsewhere.`)});
  }
  return findings;
}

function checkSource(path, file, ctx, toolbar) {
  const found = scan(path, textOf(file)).found.filter(one => one.text);
  const wide = found.filter(one => (one.kind === "name" || one.kind === "test") && over(shown(one.text[1])));
  const places = new Map();
  const tell = (command, line, where) => {
    const own = toolbar.label(command);
    if (!own || own.short || own.kind === "button" || places.has(command) || !where(own)) return;
    const name = shown(own.text[1]);
    if (over(name)) places.set(command, {line, message: `The name "${name}" of ${command} is ${pixels(name)} pixels wide in English and has ` +
      `room for ${ROOM} under its icon, so the toolbar cuts it in most languages. Give the command a short label in ${LABELS}.`});
  };
  for (const one of wide) {
    for (const command of toolbar.ids(one.command)) {
      tell(command, one.line, own => own.path === path && own.line === one.line);
    }
  }
  // A short label that the change takes away leaves the command with its name.
  let old = "";
  if (path === LABELS && ctx.before) {
    try {
      old = ctx.before.file(path).text || "";
    } catch (error) {
      // A new file.
    }
  }
  if (old) {
    const now = new Set(found.map(one => one.command)), first = found.length ? found[0].line : 1;
    scan(path, old).found.filter(one => !now.has(one.command)).forEach(one => tell(one.command, first, () => true));
  }
  return [...places.values()];
}

exports.check = (change, ctx) => {
  const path = String(change.path), catalogue = CATALOGUE.exec(path);
  if (catalogue && NOT_LANGUAGES.includes(catalogue[1])) return [];
  const file = ctx.file(path);
  if (!file) return [];
  const toolbar = new Toolbar(ctx);
  const findings = catalogue ? checkCatalogue(catalogue[1], file, toolbar) : checkSource(path, file, ctx, toolbar);
  return findings.sort((a, b) => a.line - b.line);
};
