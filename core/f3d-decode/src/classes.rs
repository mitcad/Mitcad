// SPDX-License-Identifier: MIT
//! Class GUIDs of the design segment whose meaning is known (from the
//! timeline format study). GUIDs are stable across files and the
//! versions of their writer; they are compared in upper case.

pub const TIMELINE: &str = "2F4C1849-1A5A-4F6C-A086-8DD445CBF94B";
pub const FEATURE_MANAGER: &str = "C3423E04-7E85-4B44-8E31-A5FA9C100052";
pub const PARAMETER: &str = "7A6A3D31-BE74-4E19-9115-20642944C2E4";
pub const PARAMETER_LIST: &str = "B0556F58-EE09-46A7-B18F-E296F48E5B13";
pub const PARAMETER_HOLDER: &str = "D91D429C-1BB5-4640-B49F-69AF14F463E9";
pub const HEALTH: &str = "B7F34D7B-DAC4-41A5-B67D-D672537C3BFA";
pub const COMPONENT: &str = "E03784ED-5E19-4E14-B9F2-3B07017018CD";
pub const OCCURRENCE: &str = "CE2913AA-CFE0-4F04-9102-24424ED3BCFA";
/// A component's child occurrences.
pub const OCCURRENCE_CONTAINER: &str = "904F885E-D859-4755-A7EF-6EBED8732FAD";
/// Names a `BREP.<guid>.smb` blob (the GUID is written in this odd form).
pub const BREP_REF: &str = "40DCC3F41D-E94F-B3B1-3E95-9B6ABE572C";
/// A component's body blob holder: references the [`BREP_REF`] object and
/// the component (which references it back). Not in [`KNOWN`], whose
/// classes count as known bytes in the coverage table. The component's
/// Bodies folder is an object of this class too, which lists its bodies
/// and keeps the folder's light bulb
/// ([`super::folders::folder_light_bulbs`], mitcad#2966).
pub const BLOB_HOLDER: &str = "CD57BC48-50EC-47DC-975A-FB6DEA72F4DA";
pub const SKETCH: &str = "44A64366-4BD3-4B24-881A-F94C206E8F2D";
pub const SKETCH_FEATURE: &str = "8DA771B7-52ED-42FC-94E2-2353FE141373";
pub const SKETCH_TRANSFORM: &str = "F47A46FB-DA27-4AFA-8A72-1B38FA596E23";
pub const SKETCH_POINT: &str = "C2CEDAE7-1716-47C1-B7B1-07B70081D0FB";
pub const SKETCH_POINT_2: &str = "00D157C2-2332-4BD5-BB53-048C4081D1C3";
pub const SKETCH_LINE: &str = "DCA267ED-D615-4934-B64F-AD805E8003E2";
pub const SKETCH_LINE_2: &str = "16DEFC4D-1816-4FB0-8E39-9BDA23954248";
pub const SKETCH_LINE_3: &str = "AE42BAB6-643F-4169-A33C-529C8E0A4D84";
pub const SKETCH_ARC: &str = "F0130424-8B7E-4092-93C9-1CA807482534";
/// A sketch spline (fitted or control-point): a NURBS curve (mitcad#154).
pub const SKETCH_SPLINE: &str = "D82E012F-6DDD-4AED-BDE1-C0F7F9100B9B";
/// The fit-point list a sketch spline refers to: the sketch points between
/// its end points, then a back reference to the spline.
pub const SPLINE_FIT_POINTS: &str = "F81C561A-B091-40F8-A875-BA72FD2FBFE8";
/// The handle list of a sketch spline: its tangent handle lines.
pub const SPLINE_HANDLES: &str = "4224E565-F64F-4532-93F4-ABE3AB9CA574";
/// A sketch ellipse or elliptical arc (mitcad#154).
pub const SKETCH_ELLIPSE: &str = "FF23079A-D99C-47AB-940E-2F4E18F022AB";
/// Base class of all sketch curves.
pub const SKETCH_CURVE: &str = "9FF71F46-205F-484B-A2B5-A245D0D8FE33";
pub const SKETCH_TEXT: &str = "E0618268-3A06-450E-9E94-7CF4C2E66802";
pub const SKETCH_CONSTRAINT: &str = "60403D47-0C49-49B0-BDE8-1679608164A2";
/// The constraint that ties a sketch text to its path (a subclass of
/// [`SKETCH_CONSTRAINT`], mitcad#1177): it keeps each character's
/// placement before its sketch reference.
pub const TEXT_PATH_CONSTRAINT: &str = "9D30FCDC-EA07-4141-93E2-918B1A59E962";
/// The tangency relation (a subclass of [`SKETCH_CONSTRAINT`], mitcad#4377):
/// three bytes before its sketch reference say at which ends its curves
/// touch and whether their directions agree there.
pub const TANGENCY_CONSTRAINT: &str = "24DB790E-3DCD-4336-AFA3-6F119EF2239B";
/// Base class of all sketch dimensions.
pub const SKETCH_DIMENSION: &str = "855F0A64-6286-4FFC-B918-BC394F600107";
pub const LINEAR_DIMENSION: &str = "8C780195-72C0-4A56-A911-E43AB14357F2";
pub const ANGULAR_DIMENSION: &str = "6EEAFDE5-59C4-424D-8EBE-77CDBC562017";
/// The distance between a line and a circle or arc (mitcad#186).
pub const TANGENT_DISTANCE_DIMENSION: &str = "A9E23439-6F4F-4ED3-A610-319F0AFABEED";
pub const RADIAL_DIMENSION: &str = "8EDAC24D-35D4-4591-B8E7-B3EA081C9DF0";
pub const DIAMETER_DIMENSION: &str = "664AD49F-207F-4CD5-8555-DD269E9F09EA";
pub const ORIGIN_PLANE: &str = "8D424E29-DE23-4B1F-A3AD-84C52A497D1A";
pub const ORIGIN_AXIS: &str = "19031004-3AB6-4D13-ABBF-C51EE214688D";
pub const ORIGIN_POINT: &str = "0E18EEF2-0D6F-480C-997E-5EBC7369AE5F";
/// Target of an entity reference (`u64` object id after its root part).
pub const REF_TARGET: &str = "90055C05-546C-4EE7-B3C9-3DD922AD0C9C";
/// The plane an entity reference kept when its target went away: `f64
/// origin[3] | u[3] | v[3]` (cm), `u` and `v` unit and orthogonal. The API
/// calls such a plane "reconstructed".
pub const PLANE_FRAME: &str = "CC54ECAD-6DE8-4DE1-803D-BBE0E751975B";
/// Feature input: reference to a plane or axis.
pub const ENTITY_REF: &str = "5A1BF548-241F-46FD-9FB5-E4B05126EB9D";
/// Feature input: reference to faces or edges.
pub const FACE_REF: &str = "5662F619-2281-4AD9-93DC-1FCFDA1062E7";
/// Feature input: profile source (sketch object id as text).
pub const PROFILE_SOURCE: &str = "4BD53E5A-0B3E-45E5-AE8B-02044306485A";
/// Same layout as [`PROFILE_SOURCE`], for text profiles.
pub const PROFILE_SOURCE_2: &str = "92F9A5F4-09AA-4B1B-9EE6-DF574D1D183C";
pub const PROFILE: &str = "0897AF07-EF1B-42E5-BDD9-1C746A085CBC";
/// One selected profile of a [`PROFILE`] input.
pub const PROFILE_ID: &str = "C46D3EEB-40E1-43FA-83DC-9CB204335417";
pub const EXTRUDE: &str = "DD405BC2-D673-44F0-8833-5CB2A1C186C7";
pub const CONSTRUCTION_PLANE: &str = "D869265F-F339-4751-A066-91D30F81FF08";
pub const CONSTRUCTION_AXIS: &str = "803DEC43-AEA6-42CC-B8D0-F593B5124BDD";
pub const CONSTRUCTION_POINT: &str = "5F40832C-61AA-4A05-95B1-EFA0BA483138";
/// A construction plane's input wrapper (mitcad#186): after its root part
/// the wrapped input (a [`FACE_REF`] or [`ENTITY_REF`], listed after it in
/// the item's inputs) and, behind the slot key object, the input's role.
pub const INPUT_SLOT: &str = "2CA5A1CD-C99B-4C9B-91AF-57989148E841";
/// An integer input of a feature (pattern quantities): root list
/// `[feature]`, then `u32 slot, u8 0, u8 1, u32 value` (T1b).
pub const INT_HOLDER: &str = "A085449A-5144-4B2B-B455-7F7035A40559";
/// The holder of a text parameter (a sketch text's text): same layout as
/// the parameter holder, its default expression `1 mm` before the owner.
/// Not in [`KNOWN`].
pub const TEXT_HOLDER: &str = "E5460B7B-000B-4A70-AB52-4C2FCC470EB2";
/// A component's Sketches folder, one per component, that a sketch refers
/// to right before its name and entity list; the sketch's light bulb comes
/// before that reference (mitcad#6). The folder lists the component's
/// sketches, ends with a reference to the component and keeps the folder's
/// own light bulb ([`super::folders::folder_light_bulbs`],
/// mitcad#2966). Not in [`KNOWN`].
pub const SKETCH_NAME_ANCHOR: &str = "5275CBA4-3D7D-40DC-A651-1DFF3FC8AFBF";
/// A component's Construction folder (mitcad#2966): lists its
/// construction planes, axes and points, ends with a reference to the
/// component and keeps the folder's light bulb
/// ([`super::folders::folder_light_bulbs`]). Not in [`KNOWN`].
pub const CONSTRUCTION_FOLDER: &str = "A8635B5F-1E2C-45FD-8BA9-0173B0FEB75E";
/// A sketch offset (mitcad#36): its curves, chains, dimension, constraint
/// and signed distance ([`super::sketch::offsets`]). Not in [`KNOWN`].
pub const OFFSET: &str = "AFC07C10-99AC-5304-AE1B-DBEE335B0E43";
/// One chain of a sketch offset: a root list of curves in chain order.
pub const OFFSET_CHAIN: &str = "04E598FF-2979-5E41-8BC0-5C435C810909";
// Mesh bodies (mitcad#1366, [`super::mesh`]).
/// The timeline item of a design's mesh bodies (`MeshFeature`).
pub const MESH_FEATURE: &str = "99F6967E-ED35-4222-B906-5CCF0AC70B53";
/// A mesh body: its placements, presentation and references to its
/// feature, its body holder ([`BLOB_HOLDER`]) and [`MESH_GUID`].
pub const MESH_BODY: &str = "EA90DA22-556C-4C61-89BB-20C2681B7A9D";
/// The GUID the mesh body's container repeats in its registry, and a
/// reference back to [`MESH_ENTRY`].
pub const MESH_GUID: &str = "A8338A26-5436-433C-8BAC-C3CF024AD595";
/// A reference to [`MESH_GUID`] and the container's entry name
/// `ParaMeshGeometry.<uuid>.paramesh`.
pub const MESH_ENTRY: &str = "A1BAA3F6-4B67-4A0D-BACC-75F38A2230F3";
/// A mesh body's wrapper: its first reference is the mesh body, which
/// names it back (mitcad#2899: not a step on the body).
pub const MESH_WRAPPER: &str = "E5B3F49A-D8D0-4EEF-BC2B-FCDDAEF9745E";

/// Classes whose meaning is known, with the reference decoder's names.
pub const KNOWN: &[(&str, &str)] = &[
    (TIMELINE, "Timeline"),
    (FEATURE_MANAGER, "FeatureManager"),
    (PARAMETER, "ModelParameter"),
    (PARAMETER_LIST, "ParameterList"),
    ("E276745D-D84E-40D5-88BC-8C94DD4ACCDF", "ParameterNameMap"),
    (PARAMETER_HOLDER, "ParameterHolder"),
    (COMPONENT, "Component"),
    (OCCURRENCE, "Occurrence"),
    (SKETCH, "Sketch"),
    (SKETCH_POINT, "SketchPoint"),
    (SKETCH_LINE, "SketchLine"),
    (SKETCH_ARC, "SketchArc"),
    (SKETCH_CONSTRAINT, "SketchConstraint"),
    (LINEAR_DIMENSION, "SketchLinearDimension"),
    (ANGULAR_DIMENSION, "SketchAngularDimension"),
    (RADIAL_DIMENSION, "SketchRadialDimension"),
    (DIAMETER_DIMENSION, "SketchDimension(664AD49F)"),
    ("D3937028-C20C-4E65-B010-94AD418A5C20", "Body"),
    (BREP_REF, "BrepBlobRef"),
    (ORIGIN_PLANE, "OriginPlane"),
    (ORIGIN_AXIS, "OriginAxis"),
    (ORIGIN_POINT, "OriginPoint"),
    (SKETCH_FEATURE, "SketchFeature"),
    (EXTRUDE, "ExtrudeFeature"),
    ("E3849A15-2FC6-42A0-AF3A-2F1D7273B406", "RevolveFeature"),
    ("FCBB1707-4450-46B3-9E65-0F61682EA8CA", "SweepFeature"),
    ("73615646-8752-4EE6-AD02-0B90804B7CD7", "PipeFeature"),
    ("A07D5F17-68CB-464D-9935-BF68E98A865F", "FilletFeature"),
    ("F757D611-217B-4B72-9C41-B617BDCE43DA", "ChamferFeature"),
    ("1C037A07-4A15-43F6-ABFC-BBF61B9038D4", "HoleFeature"),
    ("584D9526-EF22-4F6F-9FE1-5FCF1F3CE575", "ThreadFeature"),
    ("2A94257F-2020-4B19-9A68-103A2672F1B7", "CombineFeature"),
    (
        "11F1A5CE-2B57-4476-8480-6994621493C9",
        "CircularPatternFeature",
    ),
    (
        "AE12AD3F-BB81-4B59-9D34-A599E58E4BF6",
        "RectangularPatternFeature",
    ),
    ("D1728651-3640-4CCF-8083-AF7703013978", "MirrorFeature"),
    (CONSTRUCTION_PLANE, "ConstructionPlane"),
    ("803DEC43-AEA6-42CC-B8D0-F593B5124BDD", "ConstructionAxis"),
    ("78B9DEFC-DA1C-4ED0-A395-40890BDAE590", "CreateComponent"),
    (
        "428B5C6E-8F2C-42D7-83B7-2C09BD91F83E",
        "PlaceComponentInstance",
    ),
    ("D7015B81-AB4D-4C89-BED7-AA4411E1964A", "BaseFeature"),
    ("65CA3206-E33A-471E-8E40-2C72B57C6181", "SplitBodyFeature"),
    ("64E40C8E-E564-469C-8690-5C4E77C1B02C", "MoveFeature"),
    ("4A782808-FBDD-4351-A10A-F7AE5693D330", "RemoveBodyFeature"),
    ("29EF07D3-7BAF-4FA1-A28A-43A36279EA6D", "DeleteFaceFeature"),
    ("D087EFE5-2D28-42E6-BB45-61739E7D0204", "OffsetFacesFeature"),
    ("21B67709-045F-4903-B3FA-FD82E3DC3ADA", "MoveFaceFeature"),
    ("E8063467-BC05-4688-8196-AECB90F0EFEE", "ShellFeature"),
    ("DB2E4EDC-ADC2-4220-8A0C-011B6FE41C4F", "CoilFeature"),
    ("02E8AA49-08B8-439C-A8C7-221BE20143D8", "JointOriginFeature"),
    ("8DFDD543-F823-43AA-BDAF-C638E023F0A0", "JointFeature"),
    (
        "AA8B3D40-B67D-4AF1-B3CF-E1E00279B5F0",
        "AsBuiltJointFeature",
    ),
    ("89FB64C8-E332-4EC4-8994-F4494B486865", "ContextFeature"),
    (
        "66E375EA-40F1-4115-8D83-0F23DD30593E",
        "DerivedInstanceFeature",
    ),
    ("D57B1A22-9D5A-4D7D-A909-E08C579612CA", "CopyPasteFeature"),
    (
        "D0F69AAA-7BA0-4C9C-8A6D-7D01ADB39593",
        "GeometricRelationshipFeature",
    ),
    ("2931E994-7A40-490D-A9E0-BE2A17EBF07D", "FastenerFeature"),
    (
        "BA3059E4-4B23-4D02-9D18-E7BB95C991F3",
        "CutPasteBodiesFeature",
    ),
    (
        "56225BC7-69B7-446A-9AEA-6AA25BC7806E",
        "ComponentFromBodiesFeature",
    ),
    ("8EE00B00-76BB-49AB-8C25-E837FEC5BDA5", "SnapshotFeature"),
    ("62E501B2-B398-4176-87AD-28F56269D7C9", "Feature(62E501B2)"),
    (PATH_PATTERN, "PathPatternFeature"),
];

/// A path pattern (mitcad#468): its data object
/// (`build/patterns.rs`'s `PATH_PATTERN_DATA`) holds the path, the
/// quantity's and the distance's holders and the settings.
pub const PATH_PATTERN: &str = "B0B3D9E5-1C25-47BC-ABCD-E723F193DF1B";

/// The reference decoder's name of a known class.
pub fn known_name(guid: &str) -> Option<&'static str> {
    KNOWN.iter().find(|(g, _)| *g == guid).map(|(_, n)| *n)
}

/// The IR `objectType` of a timeline entity, by the decoder's type name.
pub const OBJECT_TYPES: &[(&str, &str)] = &[
    ("SketchFeature", "Sketch"),
    ("ExtrudeFeature", "ExtrudeFeature"),
    ("RevolveFeature", "RevolveFeature"),
    ("SweepFeature", "SweepFeature"),
    ("PipeFeature", "PipeFeature"),
    ("FilletFeature", "FilletFeature"),
    ("ChamferFeature", "ChamferFeature"),
    ("HoleFeature", "HoleFeature"),
    ("ThreadFeature", "ThreadFeature"),
    ("CombineFeature", "CombineFeature"),
    ("CircularPatternFeature", "CircularPatternFeature"),
    ("RectangularPatternFeature", "RectangularPatternFeature"),
    ("MirrorFeature", "MirrorFeature"),
    ("ConstructionPlane", "ConstructionPlane"),
    ("ConstructionAxis", "ConstructionAxis"),
    ("BaseFeature", "BaseFeature"),
    ("SplitBodyFeature", "SplitBodyFeature"),
    ("MoveFeature", "MoveFeature"),
    ("RemoveBodyFeature", "RemoveFeature"),
    ("DeleteFaceFeature", "DeleteFaceFeature"),
    ("OffsetFacesFeature", "OffsetFacesFeature"),
    ("ShellFeature", "ShellFeature"),
    ("CoilFeature", "CoilFeature"),
    ("JointOriginFeature", "JointOrigin"),
    ("JointFeature", "Joint"),
    ("AsBuiltJointFeature", "AsBuiltJoint"),
    ("PathPatternFeature", "PathPatternFeature"),
];

/// The IR `objectType` of a timeline entity of class `guid`.
pub fn object_type(guid: &str) -> Option<&'static str> {
    let by_name = known_name(guid).and_then(|name| {
        OBJECT_TYPES
            .iter()
            .chain(ITEM_TYPES)
            .find(|(n, _)| *n == name)
            .map(|(_, t)| *t)
    });
    by_name.or_else(|| {
        ITEM_CLASSES
            .iter()
            .find(|(g, _)| *g == guid)
            .map(|(_, t)| *t)
    })
}

/// Timeline items the import names without translating them
/// (mitcad#43), by the decoder's type name: the IR `objectType`. Their
/// own data is not decoded; the import says what they do and why they are
/// left out.
pub const ITEM_TYPES: &[(&str, &str)] = &[
    // Assembly items, which place occurrences or relate them.
    ("PlaceComponentInstance", "ComponentInsert"),
    ("FastenerFeature", "Fastener"),
    ("CopyPasteFeature", "CopyPasteOccurrence"),
    ("DerivedInstanceFeature", "DerivedInstance"),
    ("GeometricRelationshipFeature", "GeometricRelationship"),
    ("Feature(62E501B2)", "TangentRelationship"),
    ("SnapshotFeature", "Snapshot"),
    ("ContextFeature", "Context"),
    // Items that move or copy bodies between components.
    ("ComponentFromBodiesFeature", "ComponentFromBodies"),
    ("CutPasteBodiesFeature", "CopyPasteBodies"),
    ("MoveFaceFeature", "MoveFaceFeature"),
];

/// Timeline item classes beyond [`KNOWN`] (mitcad#43), with their IR
/// `objectType`. Not in [`KNOWN`], whose classes count as known bytes in
/// the coverage table: only the item's tail is decoded.
pub const ITEM_CLASSES: &[(&str, &str)] = &[
    // The item of a new or placed occurrence (no name of its own; the
    // second one belongs to an electronics design).
    (OCCURRENCE_ITEM, "Occurrence"),
    ("8DBAF917-44EA-4D28-8410-201D9454C98B", "Occurrence"),
    // Patterns of occurrences: inputs and copies are occurrences.
    (
        RECTANGULAR_OCCURRENCE_PATTERN,
        "RectangularOccurrencePattern",
    ),
    (CIRCULAR_OCCURRENCE_PATTERN, "CircularOccurrencePattern"),
    ("21E03EC1-0E53-406D-A852-6D088D4D1E95", "GroundOccurrence"),
    ("71BBEDD5-81F8-4585-816B-05908C207204", "MirrorComponent"),
    ("428956BD-1956-4BAF-A4F8-D01D0C465FF1", "DerivedContext"),
    (GROUP, "Group"),
    ("0EE4A83E-464B-4235-A62F-984F15834C27", "Canvas"),
    ("5F40832C-61AA-4A05-95B1-EFA0BA483138", "ConstructionPoint"),
    // Modelling features.
    ("B6678572-C095-4DD1-9348-614677DD0B4A", "LoftFeature"),
    ("F4163A07-9E71-4C46-BD92-ACE5B5B40BED", "DraftFeature"),
    (CYLINDER, "CylinderFeature"),
    (SPHERE, "SphereFeature"),
    (BOX, "BoxFeature"),
    (TORUS, "TorusFeature"),
    ("C3A9ECCE-7D25-4432-A645-3A0D9687F22A", "EmbossFeature"),
    // Sheet metal flanges (the base names are those of the flange types).
    ("7AFA0A65-B53C-472C-ACA4-5C7C0A65001C", "FlangeFeature"),
    ("B0EEF272-DF39-419E-905C-38FDB5032817", "PCBFeature"),
    ("99F6967E-ED35-4222-B906-5CCF0AC70B53", "MeshFeature"),
    // Bodies aligned by geometry (mitcad#641): a move of bodies whose
    // motion the item stores as a move's matrix.
    ("359F7902-43B0-445C-8F4B-FED1D15B2680", "AlignFeature"),
    // Bodies derived from another design (mitcad#641; the base class of
    // `DerivedContext`, whose record it does not share): its base feature
    // holds the bodies.
    ("8ACBA2E5-5A4C-4438-8351-276DE96E6982", "ExternalDerived"),
    // Sheet-metal Unfold and Refold (mitcad#2117): the bends a sheet body
    // develops about a stationary face, and their refold.
    ("EC187027-FF97-48A3-8031-F923807E630B", "UnfoldFeature"),
    ("483D584F-29AA-46DA-ABA2-F139B0ED8100", "RefoldFeature"),
    // Scales of bodies (mitcad#3935).
    (SCALE, "ScaleFeature"),
    // Replaced faces (mitcad#4376).
    (REPLACE_FACE, "ReplaceFaceFeature"),
];

/// A replace face (class version 1; mitcad#4376): after its root part `u8
/// tangent chain` (1 adds the faces tangent to the replaced ones), `u32 n |
/// n refs` to the input slots ([`BODY_INPUT`]) of its replacement (role 9:
/// faces or a body; role 33: a construction plane), `u32 m | m refs` to the
/// slots of the faces it replaces (role 16), a null GUID and the item's
/// inputs: each slot followed by its members *(the reference models'
/// replacements by a face of another body and by a surface, with the
/// tangent chain on and off)*.
pub const REPLACE_FACE: &str = "8BD31492-18F4-45C9-8512-D720CCFC2450";

/// A scale of bodies (class version 3; mitcad#3935): after its root part
/// `f64 factor` (0 when it scales along the axes), a reference to its
/// [`KEY_POINT`] input (the point it scales about, whose entity reference
/// names the origin or construction point), the holder of its factor (a
/// `ScaleFactor` parameter) or of the three along the axes (`ScaleX`,
/// `ScaleY`, `ScaleZ`), its body input slot, and the item's inputs before
/// the tail: the holders, the slot, the body reference, the entity
/// reference and the key point *(the reference models' uniform and
/// non-uniform scales about the origin and about a construction point)*.
pub const SCALE: &str = "D45FD6C4-161B-4240-BFAC-83A7C2C97A0C";

/// A cylinder primitive (mitcad#154, mitcad#25): `u32 operation | u8 1 |
/// refs`, a frame input among them, then `u8 flag | [f64[16]]`: the
/// placement in the frame of the plane or face it stands on (see
/// `mitcad_f3d_design::build`'s primitives); `Height` (signed) and `Diameter`
/// parameters.
pub const CYLINDER: &str = "6AA4C36C-52A2-48D2-A062-69FE123B84D1";
/// A sphere primitive (mitcad#154): `u32 operation | u8 1 | refs` after its
/// root part, a rigid matrix (as for [`CYLINDER`]) and a `Diameter`
/// parameter.
pub const SPHERE: &str = "04A353F2-AA37-4163-9D4D-A07A7AA9AFA5";
/// A box primitive (mitcad#25): the cylinder's layout; `DistanceX`,
/// `DistanceY`, `DistanceZ`, `OffsetDistanceX` and `OffsetDistanceY`
/// parameters.
pub const BOX: &str = "F193B033-8CB7-4CC9-B18E-D1E06A07D72E";
/// A torus primitive (mitcad#25): the cylinder's layout, then `u32
/// position` (0 on the centre, 1 outside, 2 inside); `MajorDiameter` and
/// `MinorDiameter` parameters.
pub const TORUS: &str = "13BE0EF0-467B-4F5A-BFFB-E0976171B678";

/// The timeline item of a new or placed occurrence: the base class of
/// component inserts, fasteners, pasted and derived occurrences.
pub const OCCURRENCE_ITEM: &str = "54F9ACE8-B5B8-4A6E-B582-64F629511DE4";
/// Refers to an occurrence (its first [`OCCURRENCE`] reference) and the
/// item that made it.
pub const OCCURRENCE_REF: &str = "2D6E13A1-BBEF-4FB3-9277-00D99F634136";
/// A timeline group: `u32 n`, `n` references to its items (which follow
/// it in the timeline), `str16 name` (empty for some).
pub const GROUP: &str = "A917FE80-93D6-45AD-B741-93BB1ACA5E61";

/// A component's list of its timeline items (mitcad#37): it refers to the
/// component's [`FEATURE_MANAGER`] and to every item the component owns
/// (features, sketches, construction geometry and the occurrences placed
/// in it). Not in [`KNOWN`].
pub const FEATURE_LIST: &str = "3A6D1E62-99F8-4E32-BAAA-DBA0A2CFB27C";

/// Feature input naming bodies (`9716F783`): refers to a body recipe
/// ([`super::recipe`]).
pub const BODY_REF: &str = "9716F783-676D-42E0-93F9-EBF273E7C035";
/// Feature input: a body, or a fillet's or chamfer's edge set (in an item's
/// input list it comes before the edges and parameters of its set).
pub const BODY_INPUT: &str = "2CA5A1CD-C99B-4C9B-91AF-57989148E841";
/// A fillet's edge set options, one per set in the fillet's leading list
/// (mitcad#154, `mitcad_f3d_design::build`'s `fillet_set_options`).
pub const FILLET_SET: &str = "4A557CE2-375C-4F69-AA76-2403109F1493";
/// A move's transform object (`u32 5 | 4x4 matrix`, or without the matrix
/// for the identity; `mitcad_f3d_design::build`'s `identity_move_data`).
pub const MOVE_DATA: &str = "84E6245F-1CDC-4FB8-8048-163A85FAD3F0";
/// A chamfer's edge set record, one per set in the chamfer's input list
/// (`mitcad_f3d_design::build`'s `chamfer_set_tangent_chain`).
pub const CHAMFER_SET: &str = "0D383DB2-A6E5-48C7-82D5-ED3DD0C275C5";
/// A thread: a timeline item, or a tapped hole's sub-item (mitcad#35).
pub const THREAD: &str = "584D9526-EF22-4F6F-9FE1-5FCF1F3CE575";

// Sweeps, pipes and lofts (mitcad#34). Their paths, rails and sections
// are [`BODY_INPUT`] lists (`u32 n | n refs` after the root part) of
// entity inputs ([`ENTITY_REF`]) and edge inputs ([`FACE_REF`]).

/// A loft (class version 9; not in [`KNOWN`]).
pub const LOFT: &str = "B6678572-C095-4DD1-9348-614677DD0B4A";
/// One section of a loft: `u64 0 | ref loft | ref list input | u32 kind`
/// (2 a profile, 4 a point, 7 edges).
pub const LOFT_SECTION: &str = "2F3200BA-FDFB-48C6-97D4-71A4A0D86190";
/// The sketch curve an entity input names: `u64 secondary id | u64 sketch
/// | u64 primary id` after its root part, the curve's `crv_secondary_id`,
/// sketch object and `crv_primary_id`.
pub const SKETCH_CURVE_ID: &str = "E2CEFD18-D755-4E09-8E7F-953A2F6D43F8";
/// The sketch point an entity input names: `u64 sketch | u64 point tag`
/// (the point's `pt_tag`).
pub const SKETCH_POINT_ID: &str = "D95DBAC0-238B-4429-A0AD-4AE5BEE79ADF";

/// Sketch point classes.
pub fn is_point_class(guid: Option<&str>) -> bool {
    matches!(guid, Some(SKETCH_POINT | SKETCH_POINT_2))
}

/// Sketch line classes (line, construction and centre lines).
pub fn is_line_class(guid: Option<&str>) -> bool {
    matches!(guid, Some(SKETCH_LINE | SKETCH_LINE_2 | SKETCH_LINE_3))
}

// Joints and grounding (mitcad#66). Their own data: `mitcad_f3d_design::build`'s
// `joints` module.

/// A joint item.
pub const JOINT: &str = "8DFDD543-F823-43AA-BDAF-C638E023F0A0";
/// An as-built joint item.
pub const AS_BUILT_JOINT: &str = "AA8B3D40-B67D-4AF1-B3CF-E1E00279B5F0";
/// A joint origin.
pub const JOINT_ORIGIN: &str = "02E8AA49-08B8-439C-A8C7-221BE20143D8";
/// A ground item: grounds the occurrence its placement names.
pub const GROUND_OCCURRENCE: &str = "21E03EC1-0E53-406D-A852-6D088D4D1E95";
/// A joint's or as-built joint's state: the occurrences it relates, its
/// motion's type and current values, an ordinal.
pub const JOINT_STATE: &str = "7F5A0426-1D2A-4DC4-9F06-58631F69D2F5";
/// A placement: an occurrence (through a [`CONTEXT_PATH`]) and a frame
/// in its component.
pub const PLACEMENT: &str = "2E3AC990-483D-4A55-8662-C064B976A957";
/// An occurrence path: `u8 | u32 n | n refs` to [`CONTEXT_LEVEL`]s.
pub const CONTEXT_PATH: &str = "FF415D89-A1DB-44AC-B824-E9A772B86ED4";
/// One level of an occurrence path: the occurrence's, its document's and
/// its component's GUIDs, then the GUIDs of the document and component it
/// sits in.
pub const CONTEXT_LEVEL: &str = "96CBEA21-17E0-4BCB-BA77-04EA87B47934";
/// A frame input (an input of [`BODY_INPUT`]'s kind): a matrix and the
/// key point and direction inputs it was built from. Sketches and joint
/// geometry use it.
pub const FRAME_INPUT: &str = "7B6C3C2D-4096-4E6D-B225-699E8C2D9355";
/// A key point input: a point (component space, cm), a key point code and
/// the entity it lies on.
pub const KEY_POINT: &str = "69EE2FA7-BCC7-449E-9CA9-976CEFDFED44";
/// A direction input: a point, a direction (component space), a code and
/// the entity it follows.
pub const DIRECTION_INPUT: &str = "F2A7590D-6654-4674-B393-A2AEF4FEC48A";
/// A body record: the body object and the feature that made it, which
/// lists its records in the order it made the bodies (mitcad#96,
/// `build/producers.rs`). A body input refers to its body's record.
pub const BODY_RECORD: &str = "D26351F0-5940-4D23-AA20-2C35475A6D9E";

// Captured positions (mitcad#75).

/// A captured position (`SnapshotFeature`): the placements of the
/// occurrences it captured, each a [`PLACEMENT`] and a matrix.
pub const SNAPSHOT: &str = "8EE00B00-76BB-49AB-8C25-E837FEC5BDA5";

// Occurrence placements (mitcad#81).

/// Where the items of the timeline put an occurrence: its path (the
/// [`OCCURRENCE`]s, or the item that made it), the component the path
/// starts in, and per item that placed it the path's placement.
pub const OCCURRENCE_PLACEMENTS: &str = "549FBB80-B890-473E-A5C0-415D3D9BF4E6";
/// A rectangular pattern of occurrences (`RectangularOccurrencePattern`):
/// its record names the occurrences it copies (through an
/// [`OCCURRENCE_REF`]), not the copies. Each copy's
/// [`OCCURRENCE_PLACEMENTS`] names no path, the pattern as its first item
/// and the copy's stored transform as its matrix (mitcad#3674).
pub const RECTANGULAR_OCCURRENCE_PATTERN: &str = "E8816367-E309-4C27-A220-7862EE1A3498";
/// A circular pattern of occurrences (`CircularOccurrencePattern`), as
/// [`RECTANGULAR_OCCURRENCE_PATTERN`].
pub const CIRCULAR_OCCURRENCE_PATTERN: &str = "85B1FC69-B27E-45F0-A531-385861034644";

// Inputs read from the learning dump (mitcad#96).

/// The loops of the profiles a profile source ([`PROFILE_SOURCE`])
/// selected, by the ids of their curves (`mitcad_f3d_design::build`'s `profiles`
/// module).
pub const PROFILE_LOOPS: &str = "0D57BD2F-D09B-43FC-AD57-1E89A118C453";
/// A revolution's profile input: `u32 n | n` [`PROFILE_ID`] references, as
/// an extrusion's [`PROFILE`].
pub const REVOLVE_PROFILE: &str = "63D2920D-7EC2-49C4-9F08-315197F9E657";

// Components made from bodies (mitcad#156).

/// A component made from bodies (`ComponentFromBodiesFeature`): its bodies
/// go into the new component by a [`BASE_FEATURE`] of that component, which
/// it refers to, and leave its own by a body removal.
pub const COMPONENT_FROM_BODIES: &str = "56225BC7-69B7-446A-9AEA-6AA25BC7806E";
/// A base feature: bodies as they are, with an item tail of its own.
pub const BASE_FEATURE: &str = "D7015B81-AB4D-4C89-BED7-AA4411E1964A";

// Assembly relationships (mitcad#155). Their own data: `mitcad_f3d_design::build`'s
// `relationships` module.

/// A relationship item (`GeometricRelationshipFeature`).
pub const GEOMETRIC_RELATIONSHIP: &str = "D0F69AAA-7BA0-4C9C-8A6D-7D01ADB39593";
/// A tangent relationship item: a contact between two bodies.
pub const TANGENT_RELATIONSHIP: &str = "62E501B2-B398-4176-87AD-28F56269D7C9";
/// One constraint of a relationship item: its inputs and placements (the
/// base class of the rows; older files store rows of this class).
pub const RELATION_ROW: &str = "A2D4EE52-1B04-42D2-836A-2219A0972213";
/// A row with an offset or angle parameter (planes, axes, points, circles).
pub const ALIGN_ROW: &str = "019B95B1-BD83-4A94-9490-F43DD0E6B624";
/// A row of two faces on each side (a centring).
pub const CENTER_ROW: &str = "70E7FDEC-6434-433F-BB02-B8059512B02B";
/// A row of an angle.
pub const ANGLE_ROW: &str = "D24DAEB6-3BD6-4E98-9AA6-44AC73FED8E1";
/// A constraint (rows refer to it): in class version 7 a reference to its
/// data record, in versions 3 to 6 the data itself.
pub const GEOM_CONSTRAINT: &str = "239CEEDA-7044-4EFB-9014-D8C643BC0E9B";
/// Base class of a constraint's data record.
pub const CONSTRAINT_DATA: &str = "E498D957-D80F-49A9-987E-001433852257";
/// A data record with a value between optional limits (the base of
/// [`ALIGN_DATA`] and [`ANGLE_DATA`]).
pub const VALUE_DATA: &str = "1C131D3C-1FD1-492E-9972-1CEEABA99DC8";
/// The data of an [`ALIGN_ROW`].
pub const ALIGN_DATA: &str = "123F7725-50F0-4CD9-B4BC-1FF66D221799";
/// The data of a [`CENTER_ROW`].
pub const CENTER_DATA: &str = "9DEB695F-803B-4C31-95AA-CA24B16A807E";
/// The data of an [`ANGLE_ROW`].
pub const ANGLE_DATA: &str = "5326F5F0-9C10-4DEC-A017-52D0D8D04D63";
/// A relationship (its constraints in order); relationship items refer to
/// it.
pub const RELATIONSHIP: &str = "B28DF3D0-D15C-42DE-A8BF-5D41200CDC00";
/// A tangent relationship item's relationship.
pub const TANGENT: &str = "A8AE5003-9BA3-42C1-8765-32314E3D4BDA";

// The parts of a timeline item in other components (mitcad#169).

/// The design's table of the features that carry out one timeline item
/// (one object per design): `u32 n | n × (str16 key | ref item)` and then
/// `u32 n | n × (str16 key | u32 m | m × ref feature)`, the second list
/// the item with the features that make its changes in other components'
/// feature lists (a cut through the bodies of two components is one
/// timeline item and one feature per component; a component made from
/// bodies lists its occurrence item and base feature). Read by
/// `mitcad_f3d_design::build`'s `item_parts`.
pub const ITEM_PARTS: &str = "12D00AC0-B828-48C8-9740-80C4D992DB65";

// Occurrence light bulbs.

/// A hidden occurrence: one object per occurrence path whose light bulb is
/// off, none for those shown. Its last list of references is the path,
/// `u32 n | n × ref occurrence` from the root component down (a path
/// inside a component of another document names its levels there by
/// context references). Read by `mitcad_f3d_design::build`'s `hidden_paths`.
pub const HIDDEN_OCCURRENCE: &str = "2BB3BB69-B0FD-4D56-B4CD-DEBD30847BE3";

// Derived designs (mitcad#324).

/// A derive item (`DerivedContext`): brings entities (bodies) of other
/// documents into the item's component. Read by `mitcad_f3d_design::build`'s
/// `derive` module.
pub const DERIVED_CONTEXT: &str = "428956BD-1956-4BAF-A4F8-D01D0C465FF1";
/// A body object (a body's design entity). A derive's entities each have
/// their own feature of a class based on [`BASE_FEATURE`], which holds the
/// copied bodies.
pub const BODY: &str = "D3937028-C20C-4E65-B010-94AD418A5C20";

// Holes of printed circuit boards (mitcad#2493).

/// The hole feature's class (`HoleFeature`).
pub const HOLE: &str = "1C037A07-4A15-43F6-ABFC-BBF61B9038D4";
/// A printed circuit board's hole (the timeline's `PCBHole<n>`): its class
/// derives from [`HOLE`]'s and its record is a hole's, after a part of its
/// own (a reference to a key point on the board's other face, which the
/// item's input list repeats at its end). Its parameters are a hole's
/// (`HoleDiameter`, `TipAngle`, `HoleDepth`: the board's thickness).
pub const PCB_HOLE: &str = "3E2187AA-75CC-4375-A509-3909CA4BFA26";

/// The decoder's type name of an item whose class it does not know by
/// its GUID but by the class it derives from and whose record it keeps:
/// [`PCB_HOLE`] is read as a `HoleFeature`.
pub fn derived_name(guid: &str) -> Option<&'static str> {
    (guid == PCB_HOLE).then_some("HoleFeature")
}

// Electronics boards (mitcad#3002).

/// An electronics board item (`PCBFeature`): its record names the board's
/// own extrusion first (an [`EXTRUDE`] object no timeline item lists, with
/// the item tail the history's operation is numbered by: the outline
/// sketch's profile extruded by the board's thickness, a new body), then
/// the thickness parameter, the outline sketch's feature and the placed
/// packages.
pub const PCB_FEATURE: &str = "B0EEF272-DF39-419E-905C-38FDB5032817";
/// A component mirror item (`MirrorComponent`): its record names the
/// mirror plane as a [`FRAME_INPUT`], the mirrored occurrences
/// ([`OCCURRENCE`]) and the [`CREATE_COMPONENT`] of the new component.
pub const MIRROR_COMPONENT: &str = "71BBEDD5-81F8-4585-816B-05908C207204";
/// A component creation: names the component made (through one object).
pub const CREATE_COMPONENT: &str = "78B9DEFC-DA1C-4ED0-A395-40890BDAE590";
/// A component's origin (mitcad#5112): its origin point, axes ([`ORIGIN_AXIS`])
/// and planes ([`ORIGIN_PLANE`]); the [`COMPONENT`] refers to it. A
/// component's feature may name another component's origin entities (a
/// plane at an angle about the root's Y axis picked in the assembly).
pub const ORIGIN_SET: &str = "2972A3B8-3627-49BC-8C3D-18707605EC44";
