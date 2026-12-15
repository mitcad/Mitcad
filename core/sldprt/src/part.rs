// SPDX-License-Identifier: MIT
//! A part's configurations and the bodies each holds.
//!
//! The configurations are listed in `swXmlContents/Features` (each
//! `swConfiguration` with its name, id and whether it was the active one
//! when the file was saved, `swMostRecentConfiguration`); without that
//! list they are known by their `Contents/Config-<id>` streams.
//!
//! A configuration's bodies are the bodies of its partition
//! (`Contents/Config-<id>-Partition`: the partition's XT transmit, then
//! its deltas, which the reader leaves). A part whose partition holds no
//! body keeps them in its imported features
//! (`Config-<id>-FeatureBodies/...`, a body's transmit each): those are
//! taken. Checked against the boxes assemblies store for their parts, the
//! partition (or the imported features' bodies) holds the bodies the
//! assemblies saw (`core/sldprt/README.md`). The oldest saves have
//! neither: their configuration's bodies are one transmit, imploded, in
//! `Contents/Config-<id>-Body` (`crate::implode`).

use crate::container::{Container, xt_transmits};
use mitcad_xt::{Options, TransmitKind, XtBody, XtFile};

/// One configuration of a part.
#[derive(Clone, Debug, PartialEq)]
pub struct Configuration {
    pub id: u32,
    pub name: String,
    /// The active configuration when the file was saved.
    pub active: bool,
}

/// Where a configuration's bodies came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodySource {
    /// Its partition.
    Partition,
    /// Its imported features' bodies (the partition holds none).
    ImportedFeatures,
    /// Its body stream (`Contents/Config-<id>-Body`, imploded: the
    /// oldest saves, which keep neither).
    BodyStream,
    /// None holds a body.
    None,
}

impl BodySource {
    pub fn name(self) -> &'static str {
        match self {
            BodySource::Partition => "partition",
            BodySource::ImportedFeatures => "imported features",
            BodySource::BodyStream => "body stream",
            BodySource::None => "none",
        }
    }
}

/// One XT transmit read: its modeller version and schema.
#[derive(Clone, Debug, PartialEq)]
pub struct TransmitInfo {
    pub stream: String,
    pub modeller_version: Option<u32>,
    pub schema: String,
    pub nodes: usize,
    pub bodies: usize,
}

/// A configuration's bodies.
#[derive(Clone, Debug)]
pub struct PartBodies {
    pub source: BodySource,
    pub bodies: Vec<XtBody>,
    pub transmits: Vec<TransmitInfo>,
    /// Transmits that could not be read, in words.
    pub errors: Vec<String>,
}

impl PartBodies {
    /// Whether these are a configuration's imported features' own bodies:
    /// every transmit that gave bodies is one of its
    /// `Config-<id>-FeatureBodies/` streams (no partition keeps the
    /// configuration's bodies). Then [`PartFile::imported_bodies`] reads
    /// the same streams and nodes, and a history that starts from its
    /// imported body takes these, built once (mitcad#4882: the part's
    /// stream was read and built twice).
    pub fn are_imported_features_of(&self, configuration: u32) -> bool {
        let prefix = format!("config-{configuration}-featurebodies/");
        let mut giving = self.transmits.iter().filter(|t| t.bodies > 0).peekable();
        self.source == BodySource::ImportedFeatures
            && !self.bodies.is_empty()
            && giving.peek().is_some()
            && giving.all(|t| t.stream.to_ascii_lowercase().starts_with(&prefix))
    }

    /// The import's warnings about these bodies: why a stored body could
    /// not be read (each reason once), and that the part (`several`: the
    /// configuration taken of several) keeps no bodies only when none
    /// came in and none failed to read either: a part whose stored body
    /// does not read is not a part without bodies (mitcad#4887).
    pub fn warnings(&self, several: bool) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for e in &self.errors {
            if !out.contains(e) {
                out.push(e.clone());
            }
        }
        if self.bodies.is_empty() && self.errors.is_empty() {
            out.push(if several {
                "the configuration taken keeps no bodies: the file was saved without that configuration's geometry"
                    .into()
            } else {
                "the part keeps no bodies".into()
            });
        }
        out
    }
}

/// Why a stored body's transmit could not be read, in words: the modeller
/// version that wrote it when no transmit of that version has been checked
/// to read (its layout is the likelier cause than damage), else the
/// reader's reason.
fn not_read(data: &[u8], why: &str) -> String {
    match mitcad_xt::read::header(data).ok().and_then(|h| h.version) {
        Some(v) if !mitcad_xt::schema::version_checked(v) => format!(
            "the stored body could not be read: XT data of modeller version {}, which this import does not read",
            mitcad_xt::schema::major_version(v)
        ),
        _ => format!("the stored body could not be read: {why}"),
    }
}

/// A part file.
pub struct PartFile {
    pub container: Container,
    pub configurations: Vec<Configuration>,
}

impl PartFile {
    pub fn open(path: &std::path::Path) -> Result<PartFile, crate::ContainerError> {
        Ok(PartFile::from_container(Container::open(path)?))
    }

    pub fn parse(data: Vec<u8>) -> Result<PartFile, crate::ContainerError> {
        Ok(PartFile::from_container(Container::parse(data)?))
    }

    pub fn from_container(container: Container) -> PartFile {
        let configurations = configurations(&container);
        PartFile {
            container,
            configurations,
        }
    }

    /// The active configuration (the first when none is marked).
    pub fn active(&self) -> Option<&Configuration> {
        self.configurations
            .iter()
            .find(|c| c.active)
            .or_else(|| self.configurations.first())
    }

    /// A configuration by name (without case) or id.
    pub fn configuration(&self, name_or_id: &str) -> Option<&Configuration> {
        self.configurations
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name_or_id))
            .or_else(|| {
                let id: u32 = name_or_id.parse().ok()?;
                self.configurations.iter().find(|c| c.id == id)
            })
    }

    /// The bodies of a configuration.
    pub fn bodies(&self, configuration: u32, options: &Options) -> PartBodies {
        let mut out = PartBodies {
            source: BodySource::None,
            bodies: Vec::new(),
            transmits: Vec::new(),
            errors: Vec::new(),
        };
        let partition = format!("Contents/Config-{configuration}-Partition");
        if let Some(stream) = self.container.get(&partition) {
            read_transmits(
                &partition,
                stream,
                TransmitKind::Partition,
                options,
                &mut out,
            );
        }
        if !out.bodies.is_empty() {
            out.source = BodySource::Partition;
            return out;
        }
        let imported = self.imported_bodies(configuration, options);
        out.bodies = imported.bodies;
        out.transmits.extend(imported.transmits);
        out.errors.extend(imported.errors);
        if !out.bodies.is_empty() {
            out.source = BodySource::ImportedFeatures;
            return out;
        }
        // The oldest saves keep a configuration's bodies in one stream of
        // its own, imploded (mitcad#2929).
        let body = format!("Contents/Config-{configuration}-Body");
        if let Some(stream) = self.container.get(&body) {
            match body_stream(stream) {
                Ok(data) => read_transmit(&body, &data, TransmitKind::Part, options, &mut out),
                Err(e) => out
                    .errors
                    .push(format!("the stored body could not be read: {e}")),
            }
        }
        if !out.bodies.is_empty() {
            out.source = BodySource::BodyStream;
        }
        out
    }

    /// The bodies a configuration's imported features keep
    /// (`Config-<id>-FeatureBodies/...`, a body's transmit each), as they
    /// were imported: the state the part's history starts from (mitcad#2930).
    pub fn imported_bodies(&self, configuration: u32, options: &Options) -> PartBodies {
        let mut out = PartBodies {
            source: BodySource::None,
            bodies: Vec::new(),
            transmits: Vec::new(),
            errors: Vec::new(),
        };
        let prefix = format!("Config-{configuration}-FeatureBodies/");
        for (name, stream) in self.container.with_prefix(&prefix) {
            read_transmits(name, stream, TransmitKind::Part, options, &mut out);
        }
        if !out.bodies.is_empty() {
            out.source = BodySource::ImportedFeatures;
        }
        out
    }
}

fn read_transmits(
    name: &str,
    stream: &[u8],
    kind: TransmitKind,
    options: &Options,
    out: &mut PartBodies,
) {
    for t in xt_transmits(stream) {
        match t {
            Ok(data) => read_transmit(name, &data, kind, options, out),
            Err(e) => out
                .errors
                .push(format!("the stored body could not be read: {e}")),
        }
    }
}

/// The XT transmit of a body stream (`Contents/Config-<id>-Body`): a u32
/// length, then the transmit imploded.
fn body_stream(stream: &[u8]) -> Result<Vec<u8>, String> {
    let length = stream
        .get(..4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        .ok_or("a body stream without its length")?;
    let data = stream
        .get(4..4usize.saturating_add(length))
        .ok_or("a body stream cut short")?;
    let transmit = crate::implode::explode(data)?;
    if !transmit.starts_with(b"PS\0\0") {
        return Err("a body stream holding no transmit".into());
    }
    Ok(transmit)
}

fn read_transmit(
    name: &str,
    data: &[u8],
    kind: TransmitKind,
    options: &Options,
    out: &mut PartBodies,
) {
    // Only the transmits of the kind wanted are read (a partition's
    // deltas are not nodes of bodies).
    if mitcad_xt::read::transmit_kind(data).is_some_and(|k| k != kind) {
        return;
    }
    // How long each step takes (`MITCAD_IMPORT_TRACE`): a large
    // transmit's parse and conversion, told apart.
    let trace = std::env::var_os("MITCAD_IMPORT_TRACE").is_some();
    let started = std::time::Instant::now();
    if trace {
        eprintln!("sldprt: {name}: a transmit of {} bytes", data.len());
    }
    let file = match XtFile::parse(data) {
        Ok(f) => f,
        Err(e) => {
            out.errors.push(not_read(data, &e.to_string()));
            return;
        }
    };
    if trace {
        eprintln!(
            "sldprt: {name}: {} nodes parsed in {:.2} s",
            file.nodes.len(),
            started.elapsed().as_secs_f64()
        );
    }
    let bodies = mitcad_xt::bodies(&file, options);
    if trace {
        eprintln!(
            "sldprt: {name}: {} bodies converted, {:.2} s in all",
            bodies.len(),
            started.elapsed().as_secs_f64()
        );
    }
    out.transmits.push(TransmitInfo {
        stream: name.to_owned(),
        modeller_version: file.header.version,
        schema: file.header.schema.clone(),
        nodes: file.nodes.len(),
        bodies: bodies.len(),
    });
    out.bodies.extend(bodies);
}

/// The configurations of a part: its configuration list, else its
/// configuration streams.
fn configurations(c: &Container) -> Vec<Configuration> {
    let mut out = Vec::new();
    if let Some(xml) = c.get("swXmlContents/Features")
        && let Some(text) = crate::xml_text(xml)
        && let Ok(doc) = roxmltree::Document::parse(&text)
    {
        for n in doc
            .descendants()
            .filter(|n| n.tag_name().name() == "swConfiguration")
        {
            let Some(id) = n.attribute("swID").and_then(|v| v.parse::<u32>().ok()) else {
                continue;
            };
            if out.iter().any(|c: &Configuration| c.id == id) {
                continue;
            }
            out.push(Configuration {
                id,
                name: n.attribute("swName").unwrap_or_default().to_owned(),
                active: n.attribute("swMostRecentConfiguration") == Some("YES"),
            });
        }
    }
    if out.is_empty() {
        let mut ids: Vec<u32> = c
            .names()
            .filter_map(|n| {
                let rest = n
                    .get(..16)?
                    .eq_ignore_ascii_case("Contents/Config-")
                    .then(|| &n[16..])?;
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                digits.parse().ok()
            })
            .collect();
        ids.sort_unstable();
        ids.dedup();
        out = ids
            .into_iter()
            .map(|id| Configuration {
                id,
                name: format!("Configuration {id}"),
                active: false,
            })
            .collect();
    }
    out.sort_by_key(|c| c.id);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::ContainerKind;
    use crate::write;
    use mitcad_xt::testdata;

    #[test]
    fn the_active_configuration_and_its_partition_bodies() {
        for kind in [ContainerKind::Compound, ContainerKind::Records] {
            let bytes = write::part(
                kind,
                &[
                    ("Default", 0, false, testdata::cube(0.01, true)),
                    ("Long", 3, true, testdata::cylinder(0.005, 0.04, true)),
                ],
            );
            let part = PartFile::parse(bytes).unwrap();
            assert_eq!(part.configurations.len(), 2);
            let active = part.active().unwrap();
            assert_eq!((active.id, active.name.as_str()), (3, "Long"));
            assert_eq!(part.configuration("default").unwrap().id, 0);
            assert_eq!(part.configuration("3").unwrap().name, "Long");
            let b = part.bodies(3, &Options::default());
            assert_eq!(b.source, BodySource::Partition);
            assert!(b.errors.is_empty(), "{:?}", b.errors);
            assert_eq!(b.bodies.len(), 1);
            assert_eq!(b.bodies[0].body.faces.len(), 3);
            assert_eq!(b.transmits[0].modeller_version, Some(2_501_213));
            let cube = part.bodies(0, &Options::default());
            assert_eq!(cube.bodies[0].body.faces.len(), 6);
            // A configuration the file does not have holds no bodies.
            assert_eq!(part.bodies(7, &Options::default()).source, BodySource::None);
        }
    }

    #[test]
    fn an_imported_part_takes_its_features_bodies() {
        for kind in [ContainerKind::Compound, ContainerKind::Records] {
            let part =
                PartFile::parse(write::imported_part(kind, &testdata::cube(0.02, false))).unwrap();
            let b = part.bodies(part.active().unwrap().id, &Options::default());
            assert_eq!(b.source, BodySource::ImportedFeatures);
            assert_eq!(b.bodies.len(), 1);
            let (_, hi) = b.bodies[0].geometry_box.unwrap();
            assert!((hi[0] - 20.0).abs() < 1e-9);
            // The same streams as its imported features' bodies: a history
            // starting from them takes these (mitcad#4882).
            let id = part.active().unwrap().id;
            assert!(b.are_imported_features_of(id));
            assert!(!b.are_imported_features_of(id + 1));
            let own = part.imported_bodies(id, &Options::default());
            let giving = |p: &PartBodies| {
                p.transmits
                    .iter()
                    .filter(|t| t.bodies > 0)
                    .cloned()
                    .collect::<Vec<_>>()
            };
            assert_eq!(giving(&own), giving(&b));
            assert_eq!(own.bodies.len(), b.bodies.len());
        }
        // A part whose partition keeps its bodies: its imported features'
        // bodies (none here) are read on their own.
        let part = PartFile::parse(write::part(
            ContainerKind::Compound,
            &[("Default", 0, true, testdata::cube(0.01, true))],
        ))
        .unwrap();
        assert!(
            !part
                .bodies(0, &Options::default())
                .are_imported_features_of(0)
        );
    }

    #[test]
    fn an_old_save_takes_its_body_stream() {
        for kind in [ContainerKind::Compound, ContainerKind::Records] {
            let bytes = write::body_stream_part(kind, &testdata::version_13_cube(0.02));
            let part = PartFile::parse(bytes).unwrap();
            let b = part.bodies(part.active().unwrap().id, &Options::default());
            assert!(b.errors.is_empty(), "{:?}", b.errors);
            assert_eq!(b.source, BodySource::BodyStream);
            assert_eq!(b.bodies.len(), 1);
            assert_eq!(b.bodies[0].body.faces.len(), 6);
        }
        // A body stream that is not imploded data: an error, no bodies.
        let bytes = write::container(
            ContainerKind::Compound,
            &[("Contents/Config-0-Body", vec![4, 0, 0, 0, 0x78, 0x9c, 1, 2])],
        );
        let b = PartFile::parse(bytes)
            .unwrap()
            .bodies(0, &Options::default());
        assert_eq!(b.source, BodySource::None);
        assert_eq!(b.errors.len(), 1);
    }

    /// A part of an older program: its partition a version 17 transmit
    /// whose schema gives the BODY as the base's. Its body came in as
    /// nothing ("a negative node index"); now it reads (mitcad#4887).
    #[test]
    fn a_version_17_partition_s_body_comes_in() {
        for kind in [ContainerKind::Compound, ContainerKind::Records] {
            let bytes = write::part(
                kind,
                &[(
                    "Configuration 0",
                    0,
                    true,
                    testdata::version_17_cube(0.01, true),
                )],
            );
            let part = PartFile::parse(bytes).unwrap();
            let b = part.bodies(0, &Options::default());
            assert!(b.errors.is_empty(), "{:?}", b.errors);
            assert_eq!(b.source, BodySource::Partition);
            assert_eq!(b.bodies.len(), 1);
            assert_eq!(b.bodies[0].body.faces.len(), 6);
            assert_eq!(b.transmits[0].modeller_version, Some(1_700_229));
            assert!(b.warnings(false).is_empty(), "{:?}", b.warnings(false));
        }
    }

    /// A stored body that does not read gives one warning saying so and
    /// why, naming the modeller version when no transmit of it has been
    /// checked to read, and not also that the part keeps no bodies
    /// (mitcad#4887).
    #[test]
    fn a_stored_body_that_does_not_read_gives_one_warning() {
        let cut = |data: Vec<u8>| data[..data.len() / 2].to_vec();
        let warnings = |xt: Vec<u8>| {
            let bytes = write::part(ContainerKind::Compound, &[("Configuration 0", 0, true, xt)]);
            let part = PartFile::parse(bytes).unwrap();
            let b = part.bodies(0, &Options::default());
            assert!(b.bodies.is_empty());
            assert_eq!(b.source, BodySource::None);
            b.warnings(false)
        };
        // A version no transmit of has been seen: the version is named.
        assert_eq!(
            warnings(cut(testdata::version_17_cube(0.01, true))),
            vec![
                "the stored body could not be read: XT data of modeller version 17, which this \
                 import does not read"
                    .to_owned()
            ]
        );
        // A version read before: the reader's reason.
        assert_eq!(
            warnings(cut(testdata::cube(0.01, true))),
            vec!["the stored body could not be read: the XT data ends early".to_owned()]
        );
        // A part that stores no body at all says so.
        let empty = PartBodies {
            source: BodySource::None,
            bodies: Vec::new(),
            transmits: Vec::new(),
            errors: Vec::new(),
        };
        assert_eq!(empty.warnings(false), vec!["the part keeps no bodies"]);
        assert_eq!(empty.warnings(true).len(), 1);
        assert!(empty.warnings(true)[0].starts_with("the configuration taken keeps no bodies"));
    }

    #[test]
    fn without_a_configuration_list_the_streams_name_them() {
        let bytes = write::container(
            ContainerKind::Compound,
            &[
                ("Contents/config-0", vec![1]),
                (
                    "Contents/Config-0-Partition",
                    write::block(&testdata::cube(0.01, true), 64),
                ),
            ],
        );
        let part = PartFile::parse(bytes).unwrap();
        assert_eq!(part.configurations.len(), 1);
        assert_eq!(part.active().unwrap().id, 0);
        assert_eq!(part.bodies(0, &Options::default()).bodies.len(), 1);
    }
}
