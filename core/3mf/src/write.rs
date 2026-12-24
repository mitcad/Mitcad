// SPDX-License-Identifier: MIT
//! Writing a [`Model`] as a 3MF package.

use std::fmt::Write as _;

use mitcad_zip::{Method, Writer, ZipError};

use crate::{CORE_NAMESPACE, Error, MODEL_CONTENT_TYPE, MODEL_RELATIONSHIP, Model, Placement};

/// The package's parts.
const CONTENT_TYPES: &str = "[Content_Types].xml";
const RELATIONSHIPS: &str = "_rels/.rels";
const MODEL_PART: &str = "3D/3dmodel.model";

/// The 3MF package of a model: one build item, an object named after the
/// model whose components place a mesh object per part (each placement of
/// a part a component of its own), in millimetres. Parts with a colour
/// refer to it in one `basematerials` group, named after them; triangles
/// with colours of their own ([`crate::Mesh::triangle_colors`],
/// mitcad#2385) refer by their `pid` and `p1` to a base material of the
/// same group per colour, named `Color #RRGGBB`, after the parts' (a part
/// with them needs a colour of its own, its other triangles'). Every part
/// needs a mesh with triangles and at least one placement. With
/// [`Model::objects`] (mitcad#856) the build has an item per object, each
/// of the placements it names. The model part is compressed as it is
/// written (mitcad#5116), so that thousands of bodies' meshes are never
/// held in memory as text; meshes too large for it (4 GB, a zip entry
/// without ZIP64) are refused in words, before anything is written when
/// their counts already say so, and so is a file the memory cannot hold.
/// A slicer's paintings of the triangles ([`crate::Mesh::triangle_paint`],
/// mitcad#4406) are attributes of each painted `<triangle>`.
pub fn write(model: &Model) -> Result<Vec<u8>, Error> {
    if model.parts.is_empty() {
        return Err(Error("nothing to write: no parts".to_owned()));
    }
    for part in &model.parts {
        if part.mesh.triangles.is_empty() {
            return Err(Error(format!("{} has no triangles", part.name)));
        }
        if part.placements.is_empty() {
            return Err(Error(format!("{} is not placed", part.name)));
        }
        // The triangles' own colours (mitcad#2385): one per triangle, over
        // a colour of the part's own (an object whose triangles have
        // properties needs one of its own for the others).
        let colors = &part.mesh.triangle_colors;
        if !colors.is_empty() && colors.len() != part.mesh.triangles.len() {
            return Err(Error(format!(
                "{} has {} triangle colours for {} triangles",
                part.name,
                colors.len(),
                part.mesh.triangles.len()
            )));
        }
        if part.color.is_none() && colors.iter().any(Option::is_some) {
            return Err(Error(format!(
                "{} has colours on its triangles but none of its own",
                part.name
            )));
        }
        check_paint(model, part)?;
    }
    for modifier in &model.modifiers {
        if modifier.part >= model.parts.len() {
            return Err(Error(format!(
                "modifier {} is of a part that is not there",
                modifier.name
            )));
        }
        if modifier.mesh.triangles.is_empty() {
            return Err(Error(format!("{} has no triangles", modifier.name)));
        }
    }
    for object in &model.objects {
        if object.components.is_empty() {
            return Err(Error(format!("object {} has no components", object.name)));
        }
        let placed = |&(part, placement): &(usize, usize)| {
            model
                .parts
                .get(part)
                .is_some_and(|p| placement < p.placements.len())
        };
        if !object.components.iter().all(placed) {
            return Err(Error(format!(
                "object {} refers to a placement of a part that is not there",
                object.name
            )));
        }
    }
    for (path, _) in &model.files {
        let reserved = [CONTENT_TYPES, RELATIONSHIPS, MODEL_PART];
        if path.is_empty()
            || path.starts_with('/')
            || path.contains('\\')
            || path
                .split('/')
                .any(|p| p.is_empty() || p == "." || p == "..")
            || reserved.contains(&path.as_str())
        {
            return Err(Error(format!(
                "{path} is no path of another file of the package"
            )));
        }
    }
    // A model part larger than a zip entry can be is refused before the
    // meshes are written (mitcad#5116).
    let meshes = || {
        let parts = model.parts.iter().map(|p| &p.mesh);
        parts.chain(model.modifiers.iter().map(|m| &m.mesh))
    };
    let vertices: usize = meshes().map(|m| m.vertices.len()).sum();
    let triangles: usize = meshes().map(|m| m.triangles.len()).sum();
    check_model_size(vertices, triangles)?;
    let mut zip = Writer::new();
    // What a person reads when the archive's memory runs out.
    let failed = |e: ZipError| match e {
        ZipError::OutOfMemory(_) => out_of_memory(triangles),
        other => Error(other.to_string()),
    };
    zip.add(
        CONTENT_TYPES,
        content_types(&model.files).as_bytes(),
        Method::Deflate,
    )
    .map_err(failed)?;
    zip.add(RELATIONSHIPS, relationships().as_bytes(), Method::Deflate)
        .map_err(failed)?;
    // The model part compressed as it is written (mitcad#5116): a design
    // of thousands of bodies has gigabytes of it, which were held whole
    // beside their compressed copy.
    let mut entry = zip.deflate_entry(MODEL_PART).map_err(failed)?;
    let mut written = 0u64;
    model_xml(model, &mut |piece: &str| {
        written += piece.len() as u64;
        if written > MODEL_PART_LIMIT {
            return Err(too_large(triangles));
        }
        entry.write(piece.as_bytes()).map_err(failed)
    })?;
    entry.finish().map_err(failed)?;
    for (path, data) in &model.files {
        zip.add(path, data, Method::Deflate).map_err(failed)?;
    }
    zip.finish().map_err(failed)
}

/// The most a model part may hold: a zip entry without ZIP64 (mitcad#5116).
const MODEL_PART_LIMIT: u64 = u32::MAX as u64;

/// The least a vertex's line of the model part takes,
/// `     <vertex x="0" y="0" z="0"/>` and its line end, and a triangle's,
/// `     <triangle v1="0" v2="1" v3="2"/>` and its line end.
const VERTEX_LINE_FLOOR: u64 = 33;
const TRIANGLE_LINE_FLOOR: u64 = 38;

/// Refuses meshes whose model part cannot fit in [`MODEL_PART_LIMIT`]
/// even with the shortest numbers (mitcad#5116), before anything is
/// written; a part that turns out larger while it is written is refused
/// then.
pub(crate) fn check_model_size(vertices: usize, triangles: usize) -> Result<(), Error> {
    let floor = (vertices as u64)
        .saturating_mul(VERTEX_LINE_FLOOR)
        .saturating_add((triangles as u64).saturating_mul(TRIANGLE_LINE_FLOOR));
    if floor > MODEL_PART_LIMIT {
        return Err(too_large(triangles));
    }
    Ok(())
}

/// The meshes are too large for one 3MF file, in words.
fn too_large(triangles: usize) -> Error {
    Error(format!(
        "the meshes are too large for one 3MF file: their {} take more than the 4 GB its \
         model can hold; choose a coarser refinement or export fewer bodies",
        triangle_count(triangles)
    ))
}

/// The memory ran out while the file was written, in words.
fn out_of_memory(triangles: usize) -> Error {
    Error(format!(
        "there is not enough memory to write the 3MF file of {}; choose a coarser refinement \
         or export fewer bodies",
        triangle_count(triangles)
    ))
}

/// A number of triangles in words: `12 triangles`, `about 3.4 million
/// triangles`.
fn triangle_count(triangles: usize) -> String {
    if triangles < 1_000_000 {
        format!("{triangles} triangles")
    } else {
        format!(
            "about {:.1} million triangles",
            triangles as f64 / 1_000_000.0
        )
    }
}

/// How much of the model part [`model_xml`] collects before it hands it on.
const PIECE: usize = 1 << 20;

/// Hands the model part collected in `xml` to `sink` once it holds a
/// [`PIECE`] (or whatever it holds, when `all`).
fn spill(
    xml: &mut String,
    sink: &mut dyn FnMut(&str) -> Result<(), Error>,
    all: bool,
) -> Result<(), Error> {
    if xml.len() >= PIECE || (all && !xml.is_empty()) {
        sink(xml)?;
        xml.clear();
    }
    Ok(())
}

/// The content types: the relationships, the model, and a generic one for
/// each other extension of the package's files.
fn content_types(files: &[(String, Vec<u8>)]) -> String {
    let mut extensions: Vec<String> = files
        .iter()
        .filter_map(|(path, _)| {
            let name = path.rsplit('/').next()?;
            let (_, extension) = name.rsplit_once('.')?;
            Some(extension.to_ascii_lowercase())
        })
        .filter(|e| !e.is_empty() && e != "rels" && e != "model")
        .collect();
    extensions.sort();
    extensions.dedup();
    let mut more = String::new();
    for extension in extensions {
        let _ = writeln!(
            more,
            " <Default Extension=\"{}\" ContentType=\"application/octet-stream\"/>",
            escape(&extension)
        );
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n \
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n \
         <Default Extension=\"model\" ContentType=\"{MODEL_CONTENT_TYPE}\"/>\n\
         {more}\
         </Types>\n"
    )
}

fn relationships() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n \
         <Relationship Target=\"/{MODEL_PART}\" Id=\"rel0\" Type=\"{MODEL_RELATIONSHIP}\"/>\n\
         </Relationships>\n"
    )
}

/// The model part, handed to `sink` piece by piece (mitcad#5116: about a
/// [`PIECE`] each, never the whole). Object ids: the material group 1, the
/// parts' mesh objects from 2 in order, the build's objects last.
fn model_xml(model: &Model, sink: &mut dyn FnMut(&str) -> Result<(), Error>) -> Result<(), Error> {
    let mut xml = String::with_capacity(PIECE + 4096);
    let mut namespaces = String::new();
    for (prefix, uri) in &model.namespaces {
        let _ = write!(namespaces, " xmlns:{}=\"{}\"", escape(prefix), escape(uri));
    }
    let unit = model.unit.as_str();
    let decimals = model.unit.decimals();
    let _ = write!(
        xml,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <model unit=\"{unit}\" xml:lang=\"en-US\" xmlns=\"{CORE_NAMESPACE}\"{namespaces}>\n"
    );
    if !model.application.is_empty() {
        let _ = writeln!(
            xml,
            " <metadata name=\"Application\">{}</metadata>",
            escape(&model.application)
        );
    }
    if !model.name.is_empty() {
        let _ = writeln!(
            xml,
            " <metadata name=\"Title\">{}</metadata>",
            escape(&model.name)
        );
    }
    for (name, value) in &model.metadata {
        let _ = writeln!(
            xml,
            " <metadata name=\"{}\">{}</metadata>",
            escape(name),
            escape(value)
        );
        spill(&mut xml, sink, false)?;
    }
    xml.push_str(" <resources>\n");
    // The colours, one base material per coloured part, then one per
    // colour of triangles of their own (mitcad#2385), in the order they
    // are first used.
    let mut material = vec![None; model.parts.len()];
    let coloured: Vec<_> = model
        .parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.color.is_some())
        .collect();
    let mut triangle_bytes: Vec<[u8; 3]> = Vec::new();
    for part in &model.parts {
        for color in part.mesh.triangle_colors.iter().flatten() {
            let bytes = color.map(channel);
            if !triangle_bytes.contains(&bytes) {
                triangle_bytes.push(bytes);
            }
        }
    }
    // A triangle colour's index in the group.
    let first_triangle_material = coloured.len();
    let triangle_material = |color: &[f64; 3]| {
        let bytes = color.map(channel);
        triangle_bytes
            .iter()
            .position(|b| *b == bytes)
            .map_or(0, |k| first_triangle_material + k)
    };
    if !coloured.is_empty() || !triangle_bytes.is_empty() {
        xml.push_str("  <basematerials id=\"1\">\n");
        for (index, (i, part)) in coloured.into_iter().enumerate() {
            let [r, g, b] = part.color.unwrap_or_default().map(channel);
            let _ = writeln!(
                xml,
                "   <base name=\"{}\" displaycolor=\"#{r:02X}{g:02X}{b:02X}FF\"/>",
                escape(&part.name)
            );
            material[i] = Some(index);
            spill(&mut xml, sink, false)?;
        }
        for [r, g, b] in &triangle_bytes {
            let _ = writeln!(
                xml,
                "   <base name=\"Color #{r:02X}{g:02X}{b:02X}\" \
                 displaycolor=\"#{r:02X}{g:02X}{b:02X}FF\"/>"
            );
        }
        xml.push_str("  </basematerials>\n");
    }
    for (i, part) in model.parts.iter().enumerate() {
        let _ = write!(
            xml,
            "  <object id=\"{}\" type=\"model\" name=\"{}\"",
            i + 2,
            escape(&part.name)
        );
        if let Some(index) = material[i] {
            let _ = write!(xml, " pid=\"1\" pindex=\"{index}\"");
        }
        xml.push_str(">\n");
        object_metadata(&mut xml, sink, &part.metadata)?;
        mesh_vertices(&mut xml, sink, &part.mesh, decimals)?;
        xml.push_str("    </vertices>\n    <triangles>\n");
        for (k, t) in part.mesh.triangles.iter().enumerate() {
            let _ = write!(
                xml,
                "     <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"",
                t[0], t[1], t[2]
            );
            // A colour of its own (mitcad#2385): the whole triangle's.
            if let Some(Some(color)) = part.mesh.triangle_colors.get(k) {
                let _ = write!(xml, " pid=\"1\" p1=\"{}\"", triangle_material(color));
            }
            // A slicer's paintings of it (mitcad#4406).
            for paint in &part.mesh.triangle_paint {
                if let Some(value) = paint.values.get(k).filter(|v| !v.is_empty()) {
                    let _ = write!(xml, " {}=\"{}\"", paint.attribute, escape(value));
                }
            }
            xml.push_str("/>\n");
            spill(&mut xml, sink, false)?;
        }
        xml.push_str("    </triangles>\n   </mesh>\n  </object>\n");
    }
    // The modifier volumes (mitcad#6068): mesh objects of their own, before
    // the objects whose components place them.
    let modifier_id =
        |k: usize| crate::modifier_object_id(model.parts.len(), model.objects.len(), k);
    for (k, modifier) in model.modifiers.iter().enumerate() {
        let _ = writeln!(
            xml,
            "  <object id=\"{}\" type=\"model\" name=\"{}\">",
            modifier_id(k),
            escape(&modifier.name)
        );
        object_metadata(&mut xml, sink, &modifier.metadata)?;
        mesh_vertices(&mut xml, sink, &modifier.mesh, decimals)?;
        xml.push_str("    </vertices>\n    <triangles>\n");
        for [a, b, c] in &modifier.mesh.triangles {
            let _ = writeln!(xml, "     <triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\"/>");
            spill(&mut xml, sink, false)?;
        }
        xml.push_str("    </triangles>\n   </mesh>\n  </object>\n");
    }
    // The build's objects: one of every placement by default, else those
    // of the model (mitcad#856).
    let objects: Vec<(&str, Vec<(usize, usize)>)> = if model.objects.is_empty() {
        let every = model
            .parts
            .iter()
            .enumerate()
            .flat_map(|(i, part)| (0..part.placements.len()).map(move |k| (i, k)))
            .collect();
        vec![(model.name.as_str(), every)]
    } else {
        model
            .objects
            .iter()
            .map(|o| (o.name.as_str(), o.components.clone()))
            .collect()
    };
    for (index, (name, components)) in objects.iter().enumerate() {
        let _ = writeln!(
            xml,
            "  <object id=\"{}\" type=\"model\" name=\"{}\">\n   <components>",
            crate::build_object_id(model.parts.len(), index),
            escape(name)
        );
        for &(part, k) in components {
            let placement = &model.parts[part].placements[k];
            let mut transform = String::new();
            if *placement != Placement::IDENTITY {
                let numbers: Vec<String> = placement
                    .to_3mf()
                    .iter()
                    .map(|&m| number(m, decimals))
                    .collect();
                let _ = write!(transform, " transform=\"{}\"", numbers.join(" "));
            }
            // The part, then its modifiers where it lies (mitcad#6068).
            let modifiers = model.modifiers.iter().enumerate();
            let own = modifiers
                .filter(|(_, m)| m.part == part)
                .map(|(m, _)| modifier_id(m));
            for id in std::iter::once(part as u32 + 2).chain(own) {
                let _ = writeln!(xml, "    <component objectid=\"{id}\"{transform}/>");
            }
            spill(&mut xml, sink, false)?;
        }
        xml.push_str("   </components>\n  </object>\n");
    }
    xml.push_str(" </resources>\n <build>\n");
    for index in 0..objects.len() {
        let _ = writeln!(
            xml,
            "  <item objectid=\"{}\"/>",
            crate::build_object_id(model.parts.len(), index)
        );
    }
    xml.push_str(" </build>\n</model>\n");
    spill(&mut xml, sink, true)
}

/// An object's own metadata: a slicer's per-object settings.
fn object_metadata(
    xml: &mut String,
    sink: &mut dyn FnMut(&str) -> Result<(), Error>,
    metadata: &[(String, String)],
) -> Result<(), Error> {
    if metadata.is_empty() {
        return Ok(());
    }
    xml.push_str("   <metadatagroup>\n");
    for (name, value) in metadata {
        let _ = writeln!(
            xml,
            "    <metadata name=\"{}\" preserve=\"true\" type=\"xs:string\">{}</metadata>",
            escape(name),
            escape(value)
        );
        spill(xml, sink, false)?;
    }
    xml.push_str("   </metadatagroup>\n");
    Ok(())
}

/// The start of an object's `<mesh>` with its vertices.
fn mesh_vertices(
    xml: &mut String,
    sink: &mut dyn FnMut(&str) -> Result<(), Error>,
    mesh: &crate::Mesh,
    decimals: usize,
) -> Result<(), Error> {
    xml.push_str("   <mesh>\n    <vertices>\n");
    for v in &mesh.vertices {
        let _ = writeln!(
            xml,
            "     <vertex x=\"{}\" y=\"{}\" z=\"{}\"/>",
            number(v[0], decimals),
            number(v[1], decimals),
            number(v[2], decimals)
        );
        spill(xml, sink, false)?;
    }
    Ok(())
}

/// What is wrong with a part's paintings of its triangles (mitcad#4406):
/// one value per triangle, each attribute once, an XML name that is not
/// one of the triangle's own attributes, its prefix one of the model's
/// namespaces.
fn check_paint(model: &Model, part: &crate::Part) -> Result<(), Error> {
    let own = ["v1", "v2", "v3", "p1", "p2", "p3", "pid"];
    for (i, paint) in part.mesh.triangle_paint.iter().enumerate() {
        let name = paint.attribute.as_str();
        if paint.values.len() != part.mesh.triangles.len() {
            return Err(Error(format!(
                "{} has {} values of {name} for {} triangles",
                part.name,
                paint.values.len(),
                part.mesh.triangles.len()
            )));
        }
        if part.mesh.triangle_paint[..i]
            .iter()
            .any(|p| p.attribute == name)
        {
            return Err(Error(format!(
                "{} paints its triangles with {name} twice",
                part.name
            )));
        }
        let (prefix, local) = match name.split_once(':') {
            Some((prefix, local)) => (Some(prefix), local),
            None => (None, name),
        };
        let word = |w: &str| {
            w.chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && w.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        };
        if !word(local) || !prefix.is_none_or(word) || (prefix.is_none() && own.contains(&local)) {
            return Err(Error(format!(
                "{name} is no attribute a triangle can be painted with"
            )));
        }
        if let Some(prefix) = prefix
            && !model.namespaces.iter().any(|(p, _)| p == prefix)
        {
            return Err(Error(format!(
                "{name} needs the namespace of its prefix {prefix}"
            )));
        }
    }
    Ok(())
}

/// A colour component in [0, 1] as a byte.
fn channel(c: f64) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A number with at most `decimals` decimals (6: a nanometre in
/// millimetres), without trailing zeros or an exponent: `12.5`,
/// `-0.000125`, `0`.
fn number(value: f64, decimals: usize) -> String {
    let scale = 10f64.powi(decimals as i32);
    let rounded = (value * scale).round() / scale;
    if rounded == 0.0 || !rounded.is_finite() {
        return "0".to_owned();
    }
    let mut text = format!("{rounded:.decimals$}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

/// Text for XML attributes and elements.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // XML 1.0 has no other control characters.
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
pub(crate) fn number_for_tests(value: f64, decimals: usize) -> String {
    number(value, decimals)
}
