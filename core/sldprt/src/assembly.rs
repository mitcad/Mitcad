// SPDX-License-Identifier: MIT
//! An assembly's components: the instance tree the file keeps in
//! `swXmlContents/COMPINSTANCETREE`.
//!
//! The tree lists the files the assembly uses (`swFile`: its kind and the
//! path it was saved with; the first is the assembly itself), the models
//! (`swModel`: a file in one configuration, with the box its bodies take,
//! in metres) and, inside each assembly's model, its references
//! (`swReference`: the model placed, suppressed or not, hidden or not,
//! and its placement). A sub-assembly's references are relative to it.
//!
//! A placement is 16 numbers: the rows of a 4 by 4 matrix acting on row
//! vectors (`p' = p R + t`, the translation the fourth row, metres).
//! Checked on the corpus: the parts' stored boxes placed so make the
//! assembly's stored box (`core/sldprt/README.md`).

use crate::container::Container;

/// What a referenced file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocKind {
    Part,
    Assembly,
    Other,
}

/// A file the assembly uses.
#[derive(Clone, Debug, PartialEq)]
pub struct FileRef {
    pub kind: DocKind,
    /// The path it was saved with (often of another computer).
    pub path: String,
}

impl FileRef {
    /// The file's name: the saved path's last part (either separator).
    pub fn file_name(&self) -> &str {
        self.path.rsplit(['\\', '/']).next().unwrap_or(&self.path)
    }
}

/// A file in one configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub name: String,
    pub configuration: String,
    pub configuration_id: Option<u32>,
    /// Index in [`InstanceTree::files`].
    pub file: Option<usize>,
    /// min and max corners (metres), when stored.
    pub bounds: Option<[f64; 6]>,
    pub references: Vec<Reference>,
}

/// One placed component.
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    pub name: String,
    /// Its number among the references to the same model
    /// (`swReferenceNumber`): the component's name is `name-number`.
    pub number: Option<u32>,
    /// Index in [`InstanceTree::models`].
    pub model: Option<usize>,
    pub suppressed: bool,
    pub hidden: bool,
    /// A component stored inside the assembly instead of a file of its
    /// own.
    pub is_virtual: bool,
    /// The 16 numbers of its placement, when stored.
    pub transform: Option<[f64; 16]>,
}

impl Reference {
    /// The placement as `p' = m p + t` (rows of `m`, metres), the
    /// identity when it has none.
    pub fn placement(&self) -> ([[f64; 3]; 3], [f64; 3]) {
        match self.transform {
            Some(x) => rows_placement(&x),
            None => (
                [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                [0.0; 3],
            ),
        }
    }

    /// The component's name in the assembly (`name-number`), as the
    /// mates of newer files name it (mitcad#2930).
    pub fn instance_name(&self) -> String {
        match self.number {
            Some(n) => format!("{}-{n}", self.name),
            None => self.name.clone(),
        }
    }
}

/// The 16 numbers of a placement (rows acting on row vectors) as
/// `p' = m p + t` (rows of `m`, metres).
pub fn rows_placement(x: &[f64; 16]) -> ([[f64; 3]; 3], [f64; 3]) {
    let mut m = [[0.0; 3]; 3];
    for (j, row) in m.iter_mut().enumerate() {
        for (i, v) in row.iter_mut().enumerate() {
            *v = x[4 * i + j];
        }
    }
    (m, [x[12], x[13], x[14]])
}

/// The instance tree of an assembly.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InstanceTree {
    pub files: Vec<FileRef>,
    pub models: Vec<Model>,
    /// The assembly's own model.
    pub root: Option<usize>,
}

impl InstanceTree {
    /// Parses the tree's XML.
    pub fn parse(xml: &str) -> Result<InstanceTree, String> {
        let doc = roxmltree::Document::parse(xml)
            .map_err(|e| format!("its component list is damaged ({e})"))?;
        let mut tree = InstanceTree::default();
        let mut file_ids: Vec<String> = Vec::new();
        for n in doc
            .descendants()
            .filter(|n| n.tag_name().name() == "swFile")
        {
            file_ids.push(n.attribute("id").unwrap_or_default().to_owned());
            tree.files.push(FileRef {
                kind: match n.attribute("swDocType") {
                    Some("PART") => DocKind::Part,
                    Some("ASSEMBLY") => DocKind::Assembly,
                    _ => DocKind::Other,
                },
                path: n.attribute("swPath").unwrap_or_default().to_owned(),
            });
        }
        let model_nodes: Vec<roxmltree::Node> = doc
            .descendants()
            .filter(|n| n.tag_name().name() == "swModel")
            .collect();
        let model_ids: Vec<&str> = model_nodes
            .iter()
            .map(|n| n.attribute("id").unwrap_or_default())
            .collect();
        for n in &model_nodes {
            let file = n
                .attribute("swFileRef")
                .and_then(|r| file_ids.iter().position(|f| f == r));
            let bounds = n.attribute("swBoundingBox").and_then(|b| {
                let v: Vec<f64> = b
                    .split_whitespace()
                    .filter_map(|x| x.parse().ok())
                    .collect();
                <[f64; 6]>::try_from(v).ok()
            });
            let references = n
                .children()
                .filter(|c| c.tag_name().name() == "swReference")
                .map(|r| Reference {
                    name: r.attribute("swName").unwrap_or_default().to_owned(),
                    number: r
                        .attribute("swReferenceNumber")
                        .and_then(|v| v.parse().ok()),
                    model: r
                        .attribute("swModelRef")
                        .and_then(|m| model_ids.iter().position(|id| *id == m)),
                    suppressed: r.attribute("swSuppressed") == Some("YES"),
                    hidden: r.attribute("swHidden") == Some("YES"),
                    is_virtual: r.attribute("swIsVirtualComponent") == Some("YES"),
                    transform: r.attribute("swTransform").and_then(|t| {
                        let v: Vec<f64> = t
                            .split_whitespace()
                            .filter_map(|x| x.parse().ok())
                            .collect();
                        <[f64; 16]>::try_from(v).ok()
                    }),
                })
                .collect();
            tree.models.push(Model {
                name: n.attribute("swName").unwrap_or_default().to_owned(),
                configuration: n
                    .attribute("swConfigurationName")
                    .unwrap_or_default()
                    .to_owned(),
                configuration_id: n
                    .attribute("swConfigurationId")
                    .and_then(|v| v.parse().ok()),
                file,
                bounds,
                references,
            });
        }
        // The root: the model of the assembly's own file (the first),
        // else a model with references that no reference places.
        tree.root = tree
            .models
            .iter()
            .position(|m| m.file == Some(0) && !m.references.is_empty())
            .or_else(|| {
                (0..tree.models.len()).find(|&i| {
                    !tree.models[i].references.is_empty()
                        && !tree
                            .models
                            .iter()
                            .any(|m| m.references.iter().any(|r| r.model == Some(i)))
                })
            });
        Ok(tree)
    }
}

/// An assembly file.
pub struct AssemblyFile {
    pub container: Container,
    pub tree: InstanceTree,
}

impl AssemblyFile {
    pub fn open(path: &std::path::Path) -> Result<AssemblyFile, String> {
        AssemblyFile::from_container(Container::open(path).map_err(|e| e.to_string())?)
    }

    pub fn parse(data: Vec<u8>) -> Result<AssemblyFile, String> {
        AssemblyFile::from_container(Container::parse(data).map_err(|e| e.to_string())?)
    }

    /// The mates of a configuration (`Contents/Config-<id>-MatesList`,
    /// mitcad#2930); none when the file keeps no list.
    pub fn mates(&self, configuration_id: u32) -> Vec<crate::mates::Mate> {
        self.container
            .get(&format!("Contents/Config-{configuration_id}-MatesList"))
            .map(crate::mates::read)
            .unwrap_or_default()
    }

    fn from_container(container: Container) -> Result<AssemblyFile, String> {
        let xml = container
            .get("swXmlContents/COMPINSTANCETREE")
            .and_then(crate::xml_text)
            .ok_or("the file keeps no list of its components")?;
        let tree = InstanceTree::parse(&xml)?;
        Ok(AssemblyFile { container, tree })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::ContainerKind;
    use crate::write;

    /// An assembly of a part twice (once turned half round x and moved,
    /// once suppressed) and a sub-assembly holding the part once.
    pub(crate) const TREE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<root xmlns="urn:test"><swHeader>
<swFile id="1" swDocType="ASSEMBLY" swPath="C:\work\Top.SLDASM"/>
<swFile id="2" swDocType="PART" swPath="C:\work\parts\Block.SLDPRT"/>
<swFile id="3" swDocType="ASSEMBLY" swPath="D:/other/Sub.sldasm"/>
</swHeader><swModelList>
<swModel id="10" swName="Block" swConfigurationName="Default" swConfigurationId="0" swFileRef="2" swBoundingBox="0 0 0 0.01 0.01 0.01"/>
<swModel id="11" swName="Sub" swConfigurationName="Default" swConfigurationId="0" swFileRef="3">
<swReference id="20" swName="Block" swModelRef="10" swSuppressed="NO" swHidden="NO" swTransform="1 0 0 0 0 1 0 0 0 0 1 0 0 0 0.05 1"/>
</swModel>
<swModel id="12" swName="Top" swConfigurationName="Default" swConfigurationId="0" swFileRef="1" swBoundingBox="0 -0.01 -0.01 0.11 0.01 0.06">
<swReference id="21" swName="Block" swReferenceNumber="2" swModelRef="10" swSuppressed="NO" swHidden="YES" swTransform="1 0 0 0 0 -1 0 0 0 0 -1 0 0.1 0 0 1"/>
<swReference id="22" swName="Block" swModelRef="10" swSuppressed="YES" swHidden="YES" swTransform="1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1"/>
<swReference id="23" swName="Sub" swModelRef="11" swSuppressed="NO" swHidden="NO"/>
</swModel>
</swModelList></root>"#;

    #[test]
    fn the_instance_tree_reads_files_models_and_placements() {
        for kind in [ContainerKind::Compound, ContainerKind::Records] {
            let a = AssemblyFile::parse(write::assembly(kind, TREE)).unwrap();
            let t = &a.tree;
            assert_eq!(t.files.len(), 3);
            assert_eq!(t.files[1].file_name(), "Block.SLDPRT");
            assert_eq!(t.files[2].file_name(), "Sub.sldasm");
            let root = &t.models[t.root.unwrap()];
            assert_eq!(root.name, "Top");
            assert_eq!(root.references.len(), 3);
            let turned = &root.references[0];
            assert!(turned.hidden && !turned.suppressed);
            assert_eq!(turned.instance_name(), "Block-2");
            assert_eq!(root.references[1].instance_name(), "Block");
            let (m, tr) = turned.placement();
            // Half a turn about x: y and z change sign.
            assert_eq!(m, [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]]);
            assert_eq!(tr, [0.1, 0.0, 0.0]);
            assert!(root.references[1].suppressed);
            let sub = &t.models[root.references[2].model.unwrap()];
            assert_eq!(sub.references.len(), 1);
            assert_eq!(sub.references[0].placement().1, [0.0, 0.0, 0.05]);
            assert_eq!(root.references[2].placement().1, [0.0; 3]);
            assert_eq!(t.models[0].bounds, Some([0.0, 0.0, 0.0, 0.01, 0.01, 0.01]));
        }
    }

    #[test]
    fn an_assembly_without_its_list_says_so() {
        let bytes = write::container(ContainerKind::Records, &[("Header2", vec![0; 10])]);
        let e = AssemblyFile::parse(bytes).err().unwrap();
        assert_eq!(e, "the file keeps no list of its components");
    }
}
