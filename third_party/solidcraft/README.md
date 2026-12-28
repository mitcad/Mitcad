# SolidCraft: format upgrade steps, cam geometry and plastic rules

The `.solidcraft` import (`core/solidcraft`, mitcad#450) reads designs of
every SolidCraft file format by first upgrading an older file to the one
format it maps (102, the format of release 0.73.0; mitcad#1331,
mitcad#1994, mitcad#2153, mitcad#7141), and reads a design a newer build
saved as far as it can, with a warning. The upgrade
steps are SolidCraft's own, adapted here. The cam geometry of motion links
(`cam.rs`, mitcad#466: where a follower touches a cam's profile over a
turn) is adapted from SolidCraft too and built into `core/model`
(`motion_links.rs`). The plastic rule library (`plastic.rs`, mitcad#459)
is SolidCraft's too, as data the import maps onto MitCad's plastic
rules. The planner of a living hinge's slits (`living_hinge/`,
mitcad#7214) is SolidCraft's and built into `core/model-leaves`, so that a
hinge made here and one from a file have their slits in the same places.

- Source: https://github.com/tangency-labs/solidcraft.
  - `format.rs` (the list of changes of formats 64 to 102), `steps.rs`
    and `sheet_edge_names.rs`: release `v0.73.0`, commit
    `7d8c105da5adc2a2b3b9598502f328e43cd2563a` (it has no pending format
    changes: `crates/doc/src/format/pending/` holds only its README).
  - The steps of `format.rs` up to format 63: release `v0.45.0`, commit
    `e8ce12ef78fe76281a04b7242a9ce059ff7d5067` (19.11.2026). Before
    mitcad#2153 it was release `v0.43.0`, commit `8ba46e9e` (format 57),
    and before mitcad#1994 release `v0.40.0-rc.2`, commit `777f9609`
    (format 50).
  - `cam.rs`, `mesh_convert.rs` and `plastic.rs`: commit
    `0b787f8eae4244cd40f07dddccd2e1b27e4cf9f8` (19.10.2026, after release
    0.16.2).
  - `living_hinge/`: commit `7d8c105da5adc2a2b3b9598502f328e43cd2563a`
    (release 0.73.0).
- Licence: MIT OR Apache-2.0, Copyright (c) 2026 SolidCraft contributors;
  used under MIT. Both licence texts are here (`LICENSE-MIT`,
  `LICENSE-APACHE`, copied from the repository). `format.rs`,
  `steps.rs`, `sheet_edge_names.rs`, `cam.rs`, `plastic.rs` and the files of
  `living_hinge/` keep the licence and copyright in their headers.
- Nothing of SolidCraft is a dependency: no crate of it is built or linked.

## Files

| Here | From | SHA-256 of the source file |
|---|---|---|
| `format.rs` | `crates/doc/src/format.rs` at `e8ce12ef` (`v2_to_v3`, `v3_to_v4`, `v4_to_v5`, `v5_to_v6`, `v13_to_v14` and their helpers, unchanged since `777f9609`) | `fa288085de4af1548a136a3bd2181b604261d7012e4292ab01faf8fa28da9e60` |
| | `crates/format/src/lib.rs` at `e8ce12ef` (`Formats::upgrade`, `Formats::parts`, `Family::newer`, `Family::canonical_applied_name`, `Newer`; unchanged since `8ba46e9e`) | `145b385301523c97a90a3d0d1752c70218aa0f7dcf87edf0a6867c7ff82975bd` |
| | `crates/doc/src/newer_file.rs` at `e8ce12ef` (`salvage`: what of a newer design is read and what is left out; unchanged since `8ba46e9e`) | `0faec28e7fad487e064ca94df878c7236abc5df6b11c2852ae88ce9ac89bb075` |
| | `crates/doc/src/assembly.rs` at `e8ce12ef` (`mat_mul`, `mat_inverse`, `transform_through`, `is_placement`) | `6c5ace5f5081bd4240f21547f9b1475396a92d88ba7bc61c81260a64d0cf267b` |
| | `crates/doc/src/face_anchor.rs` at `e8ce12ef` (`plane_face_anchor`, `FaceAnchor::author_frame`) | `933a78e34c43f35fde9f9f243dbc857edf25724e0e6bc76a03a8442bae6e7f37` |
| | `crates/doc/src/document.rs` at `e8ce12ef` (`EmbossFace::component_frame`, `Document::placement_frame`) | `62a917cf492ff64c0105fc56dd2b5fe6e8a229a27d381c61989c22d7ef887e1c` |
| | `crates/doc/src/project.rs` at `e8ce12ef` (`source_sketches`, `MAX_SKETCH_PLACEMENTS`) | `3b3d72a4d8f4c075b56f56071ceda4274ae500d5b27962e52abd0d9c2432fc41` |
| | `crates/doc/src/format/v28/two-sided-extrude-direction.rs` (`step` and its test; this and the step files below up to `v57` unchanged from `8ba46e9e` to `e8ce12ef`) | `5202815ffe17a6a7a1fc270300a3beed28d91a5231c8565635d0c0c91d987cb6` |
| | `crates/doc/src/format/v29/face-pieces-by-place.rs` | `d6a2bbc7fccaa26e3daad4db49563cda1a1b2d2096caec874668f715013138a2` |
| | `crates/doc/src/format/v35/inserted-file-features.rs` | `045cddbd953032ae87b50e51f03a574112ac6606d8353de61d920de36bcc8b70` |
| | `crates/doc/src/format/v40/feature-id-refs.rs` | `957bb125b91ca56943049c719850eb62c7e9d6f0ddffeeee39a58662ceaffcac` |
| | `crates/doc/src/format/v49/join-to-body-apart.rs` | `9778417d709ac7ca09b373efba36fa3cf680033bd9018d8c1a67f26b65f1a4cb` |
| | `crates/doc/src/format/v49/join-touching-bodies.rs` | `73f8faf7b9ed13e3c9ba472b019e7633d41b98d0392da15569eb422ef00d44e0` |
| | `crates/doc/src/format/v49/thread-ends.rs` | `263e0717478e049e647a418030c2a93cf699b536de7fc4b31a351ebff1077917` |
| | `crates/doc/src/format/v49/thread-hand.rs` | `323df849486034b1b226456b6bef9fea9aa314288a2d283eacf65de9a7de61e0` |
| | `crates/doc/src/format/v50/thread-nominal-size.rs` | `8bdea464676da93df601702d393174ea4ca4a143d0dee23ce1b7132e015109ae` |
| | `crates/doc/src/format/v51/two-sided-extrude-fixed-sides.rs` (at `8ba46e9e`, as the five below) | `7537a5c8b547a368a254ccce920841cf186513451e6603ae120604e0704e6e02` |
| | `crates/doc/src/format/v53/configuration-row-ids.rs` | `e9950d26e8a3b8a21bbaad2e4601570e4021225e93e83dd957c731a544cc89cd` |
| | `crates/doc/src/format/v53/hole-sketch-plane-start.rs` | `b846ce716ae2e5ab02a8db0def11259099b133909504c77208df212ae5b512b9` |
| | `crates/doc/src/format/v56/pattern-names-by-source.rs` | `c4046d16511ca7f16d93d9964b80e4af08243f902c2f2eb9d740c3fad0277c25` |
| | `crates/doc/src/format/v57/extrude-to-object-keeps-picked-placements.rs` | `6e440360c9ef7d808c2e63311b43aa149bd048b404223cc56ab742bb7416b4eb` |
| | `crates/doc/src/format/v57/sweep-walls-named-along-the-path.rs` | `f8da9eff6dd0416c170eca1fbb61c79ee69cde1e4278df40256224a5baf1e3d6` |
| | `crates/doc/src/format/v58/extrude-from-slanted-face.rs` (at `e8ce12ef`, as the six below) | `69ca547dace3f7b2ee3bdc85f63155c9deff179683f9330b4336e1c2fb6abf21` |
| | `crates/doc/src/format/v58/sketch-reference-placements.rs` | `470b7729f1df45c98fc4849098f97a18734ad32d2cbfead1f632f00a4cb19dfc` |
| | `crates/doc/src/format/v58/surface-sweep-exact-spline-path.rs` | `31c895d6be4a0a64bb3b64cb705361c025f31639e36558c02148eae657931664` |
| | `crates/doc/src/format/v62/sheet-edge-names.rs` | `a52bb729a53580429010b6b35fe6ec956556a9b80f64d65f587441d28d319cdd` |
| | `crates/doc/src/format/v62/sheet-face-names.rs` | `1d142aeb777f2ba54b4039573ed7ec9ce614cb42f95b01fa01b850dc90ea979b` |
| | `crates/doc/src/format/v62/sheet-hem-gap.rs` | `dbadb3063e475be6d6051c26a49b340b9f9c2cd53edf3b85b8e2c9a226f392f2` |
| | `crates/doc/src/format/v62/sheet-surface-convert.rs` | `bcbf4e5cd4153417eb76ac2b058a170c86af414bab4ad12390e6643830a91123` |
| | the names of every change file of `crates/doc/src/format/v23` to `v63` at `e8ce12ef` and of `v64` to `v102` at `7d8c105d` (`FOLDED`) | (the folders' listings) |
| | `crates/doc/src/params.rs` at `e8ce12ef` (`Document::name_all_feature_inputs`, the same naming as at `777f9609`, `0b787f8e` and `8ba46e9e`) | `52894294c222979ef6df460bd49162fdb00c480c74b0ceaffe25467f72019f9d` |
| `steps.rs` | `crates/doc/src/format/v64/extrude-from-slanted-to-flat.rs` (at `7d8c105d`, as every file below up to `sheet_edge_names.rs`) | `28c76bd9355a5a9fd512e40dcb1d60935735ae830f681498de9e2acc7f68f13a` |
| | `crates/doc/src/format/v64/midplane-old-frame.rs` | `110db8936a6ed372f149b65782adc65b45a7f53fb94eab86e77e360208c8c69b` |
| | `crates/doc/src/format/v67/hole-point-face-roles.rs` | `5c2b53fe5884ae09accbde61e76a3d53c5547bf47a2b7c474a02f70b59e3f13d` |
| | `crates/doc/src/format/v69/equation-curve-degrees.rs` | `0a57782b751b14d0c031b1a7ab47e8aae782253e93a061864c85cef2833a6720` |
| | `crates/doc/src/format/v70/plastic-inch-rule-limits.rs` | `7dff0c13e9b0ab71f476b15eceeb7e04aa25de4f343d035e2cbfe3cdfe35ef9a` |
| | `crates/doc/src/format/v70/split-pieces-by-their-cut-faces.rs` | `0f48a6e9bdd20ecec15c14d93820a99cc583c92c0ec20946d06eeaa65fa9284e` |
| | `crates/doc/src/format/v75/variable-fillet-tangent-chain.rs` | `05e2060898299dad13c0d5f2ebc847d6a908a98a79cfde599aa0f6f00cedefd6` |
| | `crates/doc/src/format/v76/extrude-from-curved-face.rs` | `fbce2939dfd251bb77c2c874abdcf4df82d748029927ff65e4bd7be14c8fc064` |
| | `crates/doc/src/format/v76/grease-pencil-physical-width.rs` | `c021ca1c5d6740e44bb09633bbc663fe8899eb3ee6c5b61891058ae6e4cb94f8` |
| | `crates/doc/src/format/v76/plain-face-names.rs` | `6f4b2fa970c7b8004a0b61f605d41a796571fc184fb462fa55d691a8c56ab3f6` |
| | `crates/doc/src/format/v76/through-all-side-by-direction.rs` | `dc12256362d123bc87c91f0ab03a8e94b77692c178daa50f073ce6723281e934` |
| | `crates/doc/src/format/v77/extend-to-face-edge-picks.rs` | `7a66a49233943c42bd1203ff93f04f9700dce1aa1e9c6d08d6d2f43301ceecd3` |
| | `crates/doc/src/format/v77/extrude-exact-object-pick.rs` | `964e35c6e16b178d40513d7ca71065865470c1159fa33ae19ba5125b14af05c2` |
| | `crates/doc/src/format/v77/lineage-frame-moves.rs` | `53fdc0ca8f752b1aade9422324ab4923a6ab1403a7934e2797fd408c10c0f2d7` |
| | `crates/doc/src/format/v77/scale-drops-thread-records.rs` | `8a9a34ded99139a72e5c6f8c5b14c06d29f7c4a979abdf6952c303c21a549be9` |
| | `crates/doc/src/format/v77/thread-series.rs` | `49c864cd5ac1c34436474276bbd80141dc56dd4791bdcbd9371a64942291e632` |
| | `crates/doc/src/format/v78/hole-keeps-explicit-direction.rs` | `7b3cd32dd940aff366881bcf40cbf0bae89cb8fcde2fbed86a4070af8406dce5` |
| | `crates/doc/src/format/v80/fillet-auto-mitres-first.rs` | `531a7babb161c7e8b05634dbea395f1d140190bd5aece27611fcb85d80be1a0d` |
| | `crates/doc/src/format/v81/split-face-exact-curves.rs` | `ec3eb4bb88c3b8f981054957cf3dd746c5f06dafb2c3f7975b110ee8b654e393` |
| | `crates/doc/src/format/v81/surface-loft-square-ends.rs` | `1ca28e9d2ad4027c77a1d257c409fd0ef682e64e9819ecba58cb0d0cf30aef9c` |
| | `crates/doc/src/format/v82/seam-weld-nugget.rs` | `e53732d88354326044203c06ad320ecbad0b68e493026b9fc78e98157ef7595e` |
| | `crates/doc/src/format/v83/edge-weld-width.rs` | `a1849dbee1104dfa6fa89875b463af8fd7f01b11840e74f75833d31f4764d467` |
| | `crates/doc/src/format/v84/curve-pick-sides-match-loops.rs` | `b0a533d70177f9efb98d9ffb7255fbc7930ecabbfec8f21227108cd60857d3d1` |
| | `crates/doc/src/format/v85/construction-refs-by-id.rs` | `477b2dacc896836e664871379aa93583fc8ce4a05906d4d90edacec158d0895e` |
| | `crates/doc/src/format/v85/extrude-reference-points-name-no-face.rs` | `197895f8de60d6932f97116f0a39822c96ceb6bd02f83f703a3dbe4b3de1a2de` |
| | `crates/doc/src/format/v85/tapped-continuous-flanks.rs` | `263a838070068d6e3a41b5e699bf9b779907258e64da61be174db017a7e3afe3` |
| | `crates/doc/src/format/v87/import-made-component.rs` | `ca78d7e563aaea750f124809ec763cebaaf0f7ffd7ee4c36b09c61edfdf9fa59` |
| | `crates/doc/src/format/v89/sheet-steel-rule-by-name.rs` | `de1d5ff47c2533cc43618b45ee4757723ea31556ac82ac489d08a3bf6c36a48a` |
| | `crates/doc/src/format/v90/align-flip-against-plane-or-frame.rs` | `8cad7e9beee4df99dc5920956a49261b862372fcfdf5cccd6ff78c357f019c65` |
| | `crates/doc/src/format/v91/anchored-auto-projection-names.rs` | `154a797b86fe9b4a598752a39094d8a7e2f53352fba6e0bf83379e737aabf6c3` |
| | `crates/doc/src/format/v91/hole-tapped-drilled-at-size.rs` | `d5229037a451523e789f7714c8c913f86bdf1fed3490f0bd9566841b5c7c5ac3` |
| | `crates/doc/src/format/v91/join-split-names.rs` | `8ceca2c2bc36b0fa50fbe97a2eed70fed1b1021634e559e3fadf847ae02c966a` |
| | `crates/doc/src/format/v92/box-pick-first-body.rs` | `0ab8ce25667dfd81aeb39cad36111a0937fe72ea0c0cdbc155badc3280865353` |
| | `crates/doc/src/format/v92/mesh-convert-body-name.rs` | `8b29b6a09480fa53015c0cb810033323ea9dc57f69a5868e8322cde5d6f646ca` |
| | `crates/doc/src/format/v92/old-kernel-face-frame.rs` | `671c8a8fcdc8499702cda131485eb65756bbc486d5162043e3d471f440ac1343` |
| | `crates/doc/src/format/v95/surface-loft-sampled-sections.rs` | `9f0e8d88c7d06fa37d17458e69316a448ff7559d75b902530ed7d8d7706c90a5` |
| | `crates/doc/src/format/v96/new-profile-one-body.rs` | `81ddf767d22849c74345b082dbff60b94f1562b9ca4ef9225388bf2c904f4307` |
| | `crates/doc/src/format/v97/fold-side-as-before.rs` | `1b489184127570a2a9421001803fa90ffc037d96eac3cb4bb52e1340be843fbb` |
| | `crates/doc/src/format/v99/corner-join-miter.rs` | `5372e90bf8f79f168e8f3c60782f28435eccfad8e738252f4f072aea0e88c7bb` |
| | `crates/doc/src/format/v99/corner-join-rip.rs` | `8d202aaa3583bd03a26d3b817c28fae98be461d66004b500f0c807e92e0f9b02` |
| | `crates/doc/src/format/v99/loft-rails-leaning.rs` | `aa17813da6ab4f210f46602aaa14552de10d240c3a564a70db78c8acd09968c9` |
| | `crates/doc/src/format/v99/offset-faces-whole-split-face.rs` | `1d0737c693f781bf274069f7988be9880c89d123b5c9a5ee99d3ce565f215bef` |
| | `crates/doc/src/format/v99/projected-curves-whole.rs` | `7af4ebe7238d2bfcac45f5366e827cc82f00fd747a678907f3ee9596089c2a40` |
| | `crates/doc/src/format/v102/loft-connector-curve.rs` | `c421b4d02af0a45554223bb0bcf17f31e7b4b55e6465754087dfeb4d8f20261c` |
| | `crates/doc/src/format/v102/projected-curves-fitted-turns.rs` | `d4dafacf16eabfe155b7e7ab95c8d02ac322deed3083f8504d0a32abdcfbbb30` |
| | `crates/doc/src/format/v102/split-face-3d-curve-on-its-side.rs` | `c7ba808dde392f002935b1321e2538dd5058ebac292e9ff632920e138f97bd1a` |
| `sheet_edge_names.rs` | `crates/doc/src/format/v78/sheet-edge-names-per-component.rs` | `1ff6c4818925bde52c3442628b8ce1adb327b4eb229dd816b9515a3e9ba514d7` |
| `cam.rs` | `crates/doc/src/joints_cam.rs` at `0b787f8e` (the follower's contact with a cam's profile: `first_contact_along`, `touches_turning`, `overlaps_turning`, `first_contact_turning`, `next_contact_turning`, `dist_to_segment`, `inside`, `area`, `round`, the sampling loop of `table`) | `b31e49db7a82e8a72a472d2f2b128b5dce3c71ad6926093eb38436bc59a877cc` |
| `mesh_convert.rs` | `crates/kernel/src/mesh_convert.rs` at `0b787f8e` (Convert Mesh, mitcad#462, built into `core/model/src/features/mesh_convert.rs`: `convert_prismatic_mesh`, `weld`, `extrusion`, `certify_nesting`, `fit_loop`) | `982246e109a52b8270d07073fad4ebcf144bdbde16c05096a165a7747665905e` |
| `plastic.rs` | `crates/doc/src/plastic.rs` at `0b787f8e` (`PlasticRule::new`, `PlasticRule::library`, the order of `PlasticRule::fields`; mitcad#459) | `2a6dbad07597fe331bb5cf2a1f11f12e1bfbc38a2a2f8029fc0a7152a72aa7d4` |
| `living_hinge/mod.rs` | `crates/feature-cell-grid/src/living_hinge.rs` at `7d8c105d` (the living hinge planner, mitcad#7214, built into `core/model-leaves/src/features/living_hinge/`) | `dd8bd87d7395e4fc25af0d8206a43c45a6415903213b9154d922b3568127b7b7` |
| `living_hinge/lattice.rs` | `crates/feature-cell-grid/src/living_hinge/lattice.rs` at `7d8c105d` | `ec06d50b2d090a5cafecef53b2c3028c7902d878c0f54a76ce3243a383ad6050` |
| `living_hinge/near.rs` | `crates/feature-cell-grid/src/living_hinge/near.rs` at `7d8c105d` | `5d7fb873d4ebb81201e9977e34dd55afb0592c62aad449e7eef1396769a43b27` |
| `living_hinge/plan.rs` | `crates/feature-cell-grid/src/living_hinge/plan.rs` at `7d8c105d` | `88654529494f3be3a7b33ca96cd954a79cfdac8c3ce122acc94e725d4f1c0a7e` |
| `living_hinge/rows.rs` | `crates/feature-cell-grid/src/living_hinge/rows.rs` at `7d8c105d` | `207ed94217583892d5c15018fe216757f2b4c7d8f5c3d2cfaad01c46d40d338b` |
| `living_hinge/spans.rs` | `crates/feature-cell-grid/src/living_hinge/spans.rs` at `7d8c105d` | `d4e1463b3c252af941ecfc222d5353c2cf8c4fea66dd8d9d7b8101b58e804b27` |
| `living_hinge/tests.rs` | `crates/feature-cell-grid/src/living_hinge/tests.rs` at `7d8c105d` | `d3d5a1b52aa8893614e3cdbbb7bc44c21821e7dbfd59fdc46b3e2d2fd4a9b33d` |

The feature walk that names a feature's inputs (`core/solidcraft/src/inputs.rs`)
is MitCad's own port of `crates/doc/src/walk.rs` and the `#[walk]`
attributes of `crates/doc/src/document.rs`, checked against the golden
record `crates/doc/src/feature_walk_tests/golden_exprs.txt` at `e8ce12ef`
(formats 58 to 63 add a fillet's `Edge radius` inputs and a bounding
solid's six side margins; a plane at an angle's axis origin, an
expression since format 59, is a placement, not an input).

## Formats

Formats 23 to 102 are the changes of their `v<N>/` folders (`FOLDED` in
`format.rs`; formats 51 to 57 hold 65, formats 58 to 63 hold 42, formats
64 to 102 hold 537). The
steps that rewrite an older design as it opens:

| Format | Change | What the step does |
|---|---|---|
| 28 | `two-sided-extrude-direction` | a two-sided `negative` extrude becomes `positive` (its shape kept) |
| 29 | `face-pieces-by-place` | every feature keeps the kernel's numbering of split face pieces (`kernel_piece_order`) |
| 35 | `inserted-file-features` | an import or mesh import inside a component is marked `inserted` |
| 40 | `feature-id-refs` | pattern and mirror seeds and construction plane references become feature ids |
| 49 | `join-to-body-apart` | a Join extrude To Object of a design before format 40 keeps the body it runs to apart |
| 49 | `join-touching-bodies` | every joining feature keeps its touching pieces in one body (`touching: one_body`) |
| 49 | `thread-ends` | a thread's `tip: chamfer` becomes `both`, `ease_in` is dropped |
| 49 | `thread-hand` | format 39's `handedness: left` becomes `hand: left` |
| 50 | `thread-nominal-size` | a thread without a designation keeps the tap-drill size rule (`old_auto_size`) |
| 51 | `two-sided-extrude-fixed-sides` | a two-sided extrude of entered distances keeps the second side following the first across the sketch plane (`second_follows_first`) |
| 53 | `configuration-row-ids` | configuration rows get ids from the design's `next_id`, which moves past them |
| 53 | `hole-sketch-plane-start` | a hole at sketch points (not a Single hole) keeps starting at the body's surface (`old_surface_start`) |
| 56 | `pattern-names-by-source` | a Pattern of several bodies with stored names keeps reading them in the order the copies were made (`pattern_names_in_order`) |
| 57 | `extrude-to-object-keeps-picked-placements` | an extrude to or from an object gets the other components' placements the file holds (`picked_placements`) |
| 57 | `sweep-walls-named-along-the-path` | a sketch link's saved name on a wall of a sweep along several curves is dropped (`name_dropped`) |
| 58 | `extrude-from-slanted-face` | an extrude From Object keeps starting on a plane parallel to the sketch at the level where the face meets the middle of the profiles (`from_level`) |
| 58 | `sketch-reference-placements` | a sketch in a component captures where the sketches its links read (`sketch_placements`) and the construction plane of another component it lies on (`placement`) stood relative to its own component |
| 58 | `surface-sweep-exact-spline-path` | a surface sweep along a 3D sketch curve keeps its walls along the lines between the spline's samples (`spline_as_samples`) |
| 62 | `sheet-edge-names` | a flange's or hem's edges saved by the sheet's own names (`base:<line>:<side>`, `F<f>.<k>:<edge>:<side>`) take the model's names where the design says what made them |
| 62 | `sheet-face-names` | a sheet's faces saved by the sheet's own names (`sheet:<body>:base:<side>`) take the model's names where the design says what made them |
| 62 | `sheet-hem-gap` | a hem's `gap` and a rule's `hem_gap` are doubled (`2 * (…)`), the space between leg and face where they were the inside radius; a rule without `hem_gap` gets `0.02 mm` |
| 62 | `sheet-surface-convert` | a conversion of a plate (no bend edges) becomes Recognize of that plate from its face (`sheet_recognize`) |
| 64 | `extrude-from-slanted-to-flat` | an extrude with both a From Object and a To Object keeps starting on a plane parallel to the sketch at the level of the From face (`from_level`) |
| 64 | `midplane-old-frame` | a midplane keeps its origin at the point its planes were picked and the axes it had there (`old_frame`) |
| 67 | `hole-point-face-roles` | a hole at sketch points (not a Single hole) keeps the numbered names of its faces (`legacy_face_roles`) |
| 69 | `equation-curve-degrees` | an equation curve keeps reading its trigonometry in radians (`radians_trig`) |
| 70 | `plastic-inch-rule-limits` | a design that uses one of the three inch rules of the plastic library, whose limits were in millimetres, gets that rule as its own with the limits it had |
| 70 | `split-pieces-by-their-cut-faces` | every feature keeps ordering the pieces it splits a body into by their least face name (`least_face_piece_order`) |
| 75 | `variable-fillet-tangent-chain` | a variable or spline fillet keeps rounding only its picked edges (`tangent_chain: false`) |
| 76 | `extrude-from-curved-face` | an extrude From Object keeps starting on a plane parallel to the sketch when the face is curved (`from_curved_level`) |
| 76 | `grease-pencil-physical-width` | a brush stroke's width in screen points becomes a diameter, eight points a millimetre |
| 76 | `plain-face-names` | a feature with stored face names keeps finding them as they were built then (`plain_face_names`) |
| 76 | `through-all-side-by-direction` | a Through All extrude of a design before format 52 keeps the side Direction names, whatever the sign of its saved distance (`through_all_by_direction`) |
| 77 | `extend-to-face-edge-picks` | an extrude that runs on along its To face's surface keeps the face its pick was snapped to (`to_snapped_face`) |
| 77 | `extrude-exact-object-pick` | an extrude's To and From picks keep being moved clear of their face's edges (`pick_clamped`) |
| 77 | `lineage-frame-moves` | a sketch on a face named by its history, saved in format 75 or 76, keeps the frame that takes its body's moves (`moved_frame`) |
| 77 | `scale-drops-thread-records` | a Scale keeps the thread records of the bodies it scales (`keeps_thread_records`) |
| 77 | `thread-series` | a thread or a tapped hole saves its series beside its designation, told from the designation's letters |
| 78 | `hole-keeps-explicit-direction` | a hole whose direction points away from its face keeps being turned into the material (`mirror_outward`) |
| 78 | `sheet-edge-names-per-component` | a flange's or a hem's edges saved by the sheet's own names take the model's names also where several components hold a sheet of the same name |
| 80 | `fillet-auto-mitres-first` | a fillet that turned by itself (`turn: auto`) keeps sweeping its turns (`swept`) |
| 81 | `split-face-exact-curves` | a Split Face by a sketch keeps cutting along the lines its curves were drawn with (`drawn_polylines`) |
| 81 | `surface-loft-square-ends` | a surface loft with an end above G0 keeps the ends it was built with (`sampled_ends`) |
| 82 | `seam-weld-nugget` | a seam weld that asked for a nugget it was never drawn with keeps its marks (`spot_look: marks`) |
| 83 | `edge-weld-width` | an edge weld's `w`, which was saved and never read, is dropped |
| 84 | `curve-pick-sides-match-loops` | a profile pick by curves keeps its `sides` only where they name exactly the curves of its loops |
| 85 | `construction-refs-by-id` | construction axes, points and planes, and the members of a frame trim, are referred to by feature id instead of by name; a name that finds nothing gets an id no feature has |
| 85 | `extrude-reference-points-name-no-face` | an extrude's To or From that is a construction plane or point loses the face name stored for it |
| 85 | `tapped-continuous-flanks` | a hole's modelled thread keeps its flanks in half turns (`half_turn_flanks`) |
| 87 | `import-made-component` | an inserted file's mark `inserted` becomes the id of the component it made (`made_component`) |
| 89 | `sheet-steel-rule-by-name` | a sheet metal feature that names the built-in steel rule in a design with rules of its own names the design's first rule, which it was built with |
| 90 | `align-flip-against-plane-or-frame` | a flipped Align onto a plane or a frame keeps moving without turning (`flip_moves_only`) |
| 91 | `anchored-auto-projection-names` | a face projection of a sketch attached to that face takes the face's certified name |
| 91 | `hole-tapped-drilled-at-size` | a hole's modelled thread keeps being drilled at the hole's diameter first (`drilled_then_sized`) |
| 91 | `join-split-names` | a join that keeps touching bodies apart finds the names of the pieces it splits off in `split_names` too |
| 92 | `box-pick-first-body` | the features whose picks name no body are listed (`first_box_picks`), so they keep taking the first body whose box holds the pick |
| 92 | `mesh-convert-body-name` | a converted mesh whose stored name differs from the mesh's loses the stored name, which was ignored |
| 92 | `old-kernel-face-frame` | a sketch on a face of a design of format 48 or older keeps the axes the older kernel gave the face (`old_kernel_frame`) |
| 95 | `surface-loft-sampled-sections` | a surface loft through 3D curves without guide rails keeps blending between samples of them (`sampled_sections`) |
| 96 | `new-profile-one-body` | an extrude, revolve or sweep that makes a new body loses its `touching: one_body`, which was ignored there |
| 97 | `fold-side-as-before` | a fold with neither a fixed point nor a side that stays keeps folding the side it folded (`side_as_before`) |
| 99 | `corner-join-miter` | a corner join cut as `butt` becomes `miter`, the geometry it had |
| 99 | `corner-join-rip` | a corner join saved as `miter` becomes `butt`, one kind again: a rip with both panels cut back by half the gap |
| 99 | `loft-rails-leaning` | a loft along three or more guide rails keeps how its sections lean (`rails_leaning`) |
| 99 | `offset-faces-whole-split-face` | an Offset Faces with stored names keeps finding single pieces of a split face (`piece_face_names`) |
| 99 | `projected-curves-whole` | a curve projected onto a surface keeps being kept or left out whole (`whole`) |
| 102 | `loft-connector-curve` | a loft's connector keeps being taken at the nearest place of its section (`nearest`) |
| 102 | `projected-curves-fitted-turns` | a projected curve cut where it turns behind the face keeps the turns told on its projection (`fitted_turns`) |
| 102 | `split-face-3d-curve-on-its-side` | a Split Face by a sketch without a direction keeps cutting everywhere the curves' sweep meets the faces (`swept_through`) |

Steps of SolidCraft's that are known by name and not run, since each works
on SolidCraft's evaluated model or its own kernel's names:

| Format | Change | Why it is left out |
|---|---|---|
| 64 | `projected-profile-boundaries` | finds the outline of a projected face in the evaluated model; the linked curves keep the shape the file saves |
| 70 | `mass-volume-and-area-units` | reads parameters an older build could not; the import reads their units itself |
| 76 | `face-extrude-whole-face` | compares a sketch's profiles with the evaluated face they lie on |
| 78 | `recover-unit-word-parameters` | repairs parameters an older build damaged, from the evaluated values |
| 85 | `symmetric-thicken-skin-names` | names the skins of the evaluated thickened sheet |
| 87 | `cut-keep-removed-kept-names` | names the pieces the evaluated cut makes |
| 88 | `symmetric-thicken-nested-copy-names` | names the skins of evaluated copies |
| 99 | `patch-3d-loop-arc-names` | names the edges of the evaluated patch |

Every other change of formats 28 to 102 needs no rewrite: it adds a field or
a kind an older design does not have, and is listed by name only (so a
design written while it was pending is read). The import reads the ones it
maps (`core/import-solidcraft/docs/solidcraft.md`); the display-only ones
(the `render-*` changes, `opus-quality`, `cpu-output-presentation`,
`glass-material-models`, `canvas-lock`, browser state, print faces,
identification colours, component origin visibility, history visibility,
timeline folders' joints, point clouds, embedded surface textures, model
caches' `blend-definition-faces` and `saved-face-points`, plugin data,
`names-count-characters`, `named-view-roll-and-up`,
`plugin-data-documents`, `canvas-anchor`, `sheet-rule-material`) are read
and ignored.

The pinned release has no pending changes, so `PENDING` is empty. A design
saved by a newer build of SolidCraft (a format past 102, or changes this
import does not know in its `format_pending`) is read as SolidCraft itself
reads it (`crates/doc/src/newer_file.rs`, mitcad#1994): `newer` says so,
the steps of the changes it knows run, a format past 102 has none to run,
and the reader (`core/solidcraft`) leaves out the sections it does not know
or cannot read and the parameters it cannot read, naming them, and keeps a
feature it cannot read in its place for the import's placeholder. Only a
file that is not a design (format 0, another format key) is refused.
SolidCraft's drawings (`solidcraft-drawing/N`, files of their own) are
refused as drawings.

## Changes

- The steps work on `serde_json::Value` and return `Result<(), String>`
  instead of SolidCraft's document error; `join-to-body-apart` reads the
  file's format with `core/solidcraft`'s `version_of`.
- `extrude-to-object-keeps-picked-placements` reads the occurrences it
  needs from the JSON (`Placing`) instead of SolidCraft's `Occurrence`,
  with `mat_mul`, `mat_inverse` and `transform_through` on `[[f64; 4]; 4]`.
- `sketch-reference-placements` reads the occurrences likewise, with one
  at the identity for each component the file never placed (as
  `add_occurrence` gives it); a sketch plane's face anchor is read from
  the JSON (`anchor` with its `path` and `author_path`, beneath an offset,
  a plane through a point, an angle or a flip) instead of SolidCraft's
  typed `PlaneRef` and `FaceAnchor`, a link's source sketches likewise
  (`sketch_curve`, `sketch_point`, `on_surface` and both sides of an
  `intersection`; a source of another kind reads none).
- The steps of formats 58 and 62 that have helpers of their own
  (`sketch-reference-placements`, `sheet-edge-names`, `sheet-face-names`)
  are modules of `format.rs`; `sheet-face-names`' `parts` is
  `name_parts`.
- The steps of formats 64 to 102 (`steps.rs`, mitcad#7141) work on the
  design's JSON; `construction-refs-by-id` tells an origin plane and a
  component's datum by the reader's own functions, and `thread-series`
  reads the series from the designation's letters instead of SolidCraft's
  thread catalogue. Their tests are MitCad's own, a minimal design each
  (`core/solidcraft/src/step_tests.rs`).
- A newer design is not refused: `newer` (SolidCraft's `Family::newer`)
  says what makes it newer, and `check` refuses only format 0.
- The upgrade path (`upgrade`, `check`, `parts`, `canonical`: SolidCraft's
  `Formats::upgrade`, `Family::take_version`, `Formats::parts`,
  `Family::canonical_applied_name`) is written out for the pinned format:
  the hand-written steps up to format 22, then each later format as the
  list of its changes (`FOLDED`, SolidCraft's `v<N>/` folders, listed there
  by a build script), each with its step when it has one, then the pending
  changes (`PENDING`). A design of a released format has every change of
  that format; one that lists `format_pending` gets the steps of its
  format's changes it does not list (mitcad#1331: a released format 28 is
  not upgraded to 28 again). The names of the steps that ran are given for
  the import's report.
- The steps' tests are SolidCraft's, adapted (`format.rs`, `mod tests`);
  `sketch-reference-placements` has none upstream at `e8ce12ef` (its tests
  there go through SolidCraft's document), so its tests here are MitCad's
  own on minimal designs.
- `name_all_feature_inputs` works on the design's JSON; the number of
  inputs of a feature comes from MitCad's port of SolidCraft's feature
  walk (`core/solidcraft/src/inputs.rs`).
- `cam.rs`: points are `[f64; 2]` with a small vector type of its own,
  errors are `String`s, and the setup (the profile polygon, the
  follower's line or pivot and arm, the signs) comes from MitCad's frames
  and joints (`CamSetup`); the table's interpolation is the joint
  solver's (`mitcad_solver::Relation::Table`), not SolidCraft's `lift_at`.
- `mesh_convert.rs`: the mesh is MitCad's `TriangleMesh`, errors are
  `String`s, and the result is the section (a frame, the height, regions of
  polygons and circles), which the Convert Mesh feature extrudes with
  MitCad's kernel and names; the rebuilt volume compared with the mesh's is
  the section's area times the height, and the fitted loops' nesting is
  certified geometrically (raw loops may not meet, a fitted circle may not
  reach across another loop) instead of by SolidCraft's planar booleans.
  MitCad's own addition (mitcad#5013, in
  `core/model-leaves/src/features/mesh_convert/outline.rs`): a loop that is no
  whole circle gets an arc where a run of its corners lies on one circle
  (`SectionLoop::Outline`, a loop of lines and arcs).
- `plastic.rs` gives the rule library as the design file's JSON form of a
  rule (the form of a design's own rules), which the import maps onto
  MitCad's plastic rules.
- living_hinge: the planner's loops are `Loop2` of `Seg2` (a line, an arc or
  the chord of another curve) with a small `Vec2` of its own, given by
  `core/model-leaves/src/features/living_hinge/plan.rs`; SolidCraft's
  conversion from its own curves (`convert`), its records (`data`), the
  slots' regions and `meets` are left out, the determinants are worked out
  in `f64`, and the errors are written without its error macro.
  `MAX_SLOTS` is 200 000 (what is planned at all; MitCad cuts up to 1000),
  `MAX_COORD` 1e6 mm and `MIN_SIZE` 0.001 mm. The rules are unchanged, and
  so are the tests of what is here (three, of parts left out, are gone).
  One rounding is settled: a row that lies exactly its reach from an edge
  (`near_set`) and rows that fit the area exactly (`rows_that_fit`) are
  kept, within `GRAZE`; SolidCraft's code keeps or drops such an outermost
  row by the edge's direction and the last digit.
