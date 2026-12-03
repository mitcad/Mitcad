// SPDX-License-Identifier: MIT
//! Binary glTF files joined into one (mitcad#2387): a publication's 3D view
//! is one `.glb` file of all its designs, and MitCad writes one per design
//! (`app/web/GltfExport.hpp`). [`join_glb`] puts each file's scene under a
//! node of its own named after it, side by side along X (glTF's axes: Y is
//! up, so the designs stand on the same floor), with a gap of a tenth of
//! the largest design between them; the meshes, materials, textures and
//! images are carried over as they are, their indexes moved, and the
//! binary chunks follow each other in one buffer.
//!
//! Written for MitCad's own files (one buffer in the binary chunk, no
//! animations or skins): a file with a buffer outside it, animations or
//! skins is refused in words.

use serde_json::{Map, Value, json};

use crate::{Error, IDENTITY, MAX_DEPTH, Matrix, glb_chunks, multiply, read};

/// One file to join: the name of its node (the design's) and its bytes.
pub struct GlbPart<'a> {
    pub name: &'a str,
    pub bytes: &'a [u8],
}

/// The box of a file's triangles in its scene (glTF's units and axes);
/// None without triangles.
/// A box: its lowest and highest corner.
type Bounds = ([f64; 3], [f64; 3]);

fn scene_box(bytes: &[u8]) -> Result<Option<Bounds>, Error> {
    let gltf = read(bytes, None)?;
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    let mut seen = vec![false; gltf.nodes.len()];
    let mut stack: Vec<(usize, Matrix, usize)> =
        gltf.roots.iter().map(|r| (*r, IDENTITY, 0)).collect();
    while let Some((i, above, depth)) = stack.pop() {
        if i >= gltf.nodes.len() || seen[i] || depth > MAX_DEPTH {
            continue;
        }
        seen[i] = true;
        let node = &gltf.nodes[i];
        let world = multiply(&above, &node.matrix);
        if let Some(mesh) = node.mesh.and_then(|m| gltf.meshes.get(m)) {
            for p in mesh.primitives.iter().flat_map(|p| &p.positions) {
                for (axis, row) in world.iter().take(3).enumerate() {
                    let at = row[0] * p[0] + row[1] * p[1] + row[2] * p[2] + row[3];
                    low[axis] = low[axis].min(at);
                    high[axis] = high[axis].max(at);
                }
            }
        }
        for c in &node.children {
            stack.push((*c, world, depth + 1));
        }
    }
    Ok(low[0].is_finite().then_some((low, high)))
}

fn refused(words: &str, detail: String) -> Error {
    Error::new(words, detail)
}

/// `value[key]` moved by `by` when it is an index.
fn shift(value: &mut Value, key: &str, by: usize) {
    if let Some(at) = value.get(key).and_then(Value::as_u64) {
        value[key] = json!(at as usize + by);
    }
}

/// Every texture reference under a material (`…Texture: {index}`, also
/// inside extensions) moved by `by`.
fn shift_textures(value: &mut Value, by: usize) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map.iter_mut() {
                if key.ends_with("Texture") && inner.is_object() {
                    shift(inner, "index", by);
                }
                shift_textures(inner, by);
            }
        }
        Value::Array(items) => {
            for inner in items {
                shift_textures(inner, by);
            }
        }
        _ => {}
    }
}

fn list(json: &mut Value, key: &str) -> Vec<Value> {
    json.get_mut(key)
        .and_then(Value::as_array_mut)
        .map(std::mem::take)
        .unwrap_or_default()
}

fn pad(bytes: &mut Vec<u8>, with: u8) {
    while !bytes.len().is_multiple_of(4) {
        bytes.push(with);
    }
}

/// The files as one binary glTF file: each file's scene under a node named
/// by its part, side by side along X. One file is returned as it is.
pub fn join_glb(parts: &[GlbPart]) -> Result<Vec<u8>, Error> {
    if let [only] = parts {
        glb_chunks(only.bytes)?;
        return Ok(only.bytes.to_vec());
    }
    if parts.is_empty() {
        return Err(refused("there is nothing to join", "no files".into()));
    }
    let boxes = parts
        .iter()
        .map(|p| scene_box(p.bytes))
        .collect::<Result<Vec<_>, Error>>()?;
    let largest = boxes
        .iter()
        .flatten()
        .map(|(low, high)| (0..3).map(|a| high[a] - low[a]).fold(0.0, f64::max))
        .fold(0.0, f64::max);
    let gap = largest / 10.0;

    let names = [
        "nodes",
        "meshes",
        "accessors",
        "bufferViews",
        "materials",
        "textures",
        "images",
        "samplers",
        "cameras",
    ];
    let mut joined: Map<String, Value> = Map::new();
    for name in names {
        joined.insert(name.to_owned(), json!([]));
    }
    let mut used: Vec<Value> = Vec::new();
    let mut required: Vec<Value> = Vec::new();
    let mut asset = json!({"version": "2.0"});
    let mut bin: Vec<u8> = Vec::new();
    let mut roots: Vec<usize> = Vec::new();
    let mut cursor = 0.0;
    for (i, (part, found)) in parts.iter().zip(&boxes).enumerate() {
        let (json_bytes, chunk) = glb_chunks(part.bytes)?;
        let mut json: Value = serde_json::from_slice(json_bytes).map_err(|e| {
            refused(
                "a 3D view file cannot be read: its JSON is damaged",
                format!("{}: {e}", part.name),
            )
        })?;
        for member in ["animations", "skins"] {
            if json
                .get(member)
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty())
            {
                return Err(refused(
                    "a 3D view file with animations or skins is not joined",
                    format!("{}: {member}", part.name),
                ));
            }
        }
        let buffers = list(&mut json, "buffers");
        if buffers.len() > 1 || buffers.iter().any(|b| b.get("uri").is_some()) {
            return Err(refused(
                "a 3D view file whose data is outside it is not joined",
                format!("{}: {} buffers", part.name, buffers.len()),
            ));
        }
        let base =
            |name: &str, joined: &Map<String, Value>| joined[name].as_array().map_or(0, Vec::len);
        let node_base = base("nodes", &joined);
        let mesh_base = base("meshes", &joined);
        let accessor_base = base("accessors", &joined);
        let view_base = base("bufferViews", &joined);
        let material_base = base("materials", &joined);
        let texture_base = base("textures", &joined);
        let image_base = base("images", &joined);
        let sampler_base = base("samplers", &joined);
        let camera_base = base("cameras", &joined);
        let bin_base = bin.len();
        if let Some(chunk) = chunk {
            bin.extend_from_slice(chunk);
            pad(&mut bin, 0);
        }

        let mut nodes = list(&mut json, "nodes");
        for node in &mut nodes {
            if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
                for child in children {
                    if let Some(at) = child.as_u64() {
                        *child = json!(at as usize + node_base);
                    }
                }
            }
            shift(node, "mesh", mesh_base);
            shift(node, "camera", camera_base);
        }
        let mut meshes = list(&mut json, "meshes");
        for mesh in &mut meshes {
            for primitive in mesh
                .get_mut("primitives")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                if let Some(attributes) = primitive
                    .get_mut("attributes")
                    .and_then(Value::as_object_mut)
                {
                    for value in attributes.values_mut() {
                        if let Some(at) = value.as_u64() {
                            *value = json!(at as usize + accessor_base);
                        }
                    }
                }
                for target in primitive
                    .get_mut("targets")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                {
                    if let Some(target) = target.as_object_mut() {
                        for value in target.values_mut() {
                            if let Some(at) = value.as_u64() {
                                *value = json!(at as usize + accessor_base);
                            }
                        }
                    }
                }
                shift(primitive, "indices", accessor_base);
                shift(primitive, "material", material_base);
            }
        }
        let mut accessors = list(&mut json, "accessors");
        for accessor in &mut accessors {
            shift(accessor, "bufferView", view_base);
            if let Some(sparse) = accessor.get_mut("sparse") {
                for side in ["indices", "values"] {
                    if let Some(inner) = sparse.get_mut(side) {
                        shift(inner, "bufferView", view_base);
                    }
                }
            }
        }
        let mut views = list(&mut json, "bufferViews");
        for view in &mut views {
            view["buffer"] = json!(0);
            let offset = view.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
            view["byteOffset"] = json!(offset + bin_base);
        }
        let mut materials = list(&mut json, "materials");
        for material in &mut materials {
            shift_textures(material, texture_base);
        }
        let mut textures = list(&mut json, "textures");
        for texture in &mut textures {
            shift(texture, "source", image_base);
            shift(texture, "sampler", sampler_base);
            if let Some(extensions) = texture.get_mut("extensions").and_then(Value::as_object_mut) {
                for extension in extensions.values_mut() {
                    shift(extension, "source", image_base);
                }
            }
        }
        let mut images = list(&mut json, "images");
        for image in &mut images {
            shift(image, "bufferView", view_base);
        }
        let samplers = list(&mut json, "samplers");
        let cameras = list(&mut json, "cameras");

        // The scene's roots under the part's node, moved along X.
        let scene = json.get("scene").and_then(Value::as_u64).unwrap_or(0) as usize;
        let scene_roots: Vec<Value> = json
            .get("scenes")
            .and_then(Value::as_array)
            .and_then(|s| s.get(scene))
            .and_then(|s| s.get("nodes"))
            .and_then(Value::as_array)
            .map(|r| {
                r.iter()
                    .filter_map(Value::as_u64)
                    .map(|n| json!(n as usize + node_base))
                    .collect()
            })
            .unwrap_or_default();
        let (low_x, width) = found.map_or((0.0, 0.0), |(low, high)| (low[0], high[0] - low[0]));
        let mut holder = json!({"name": part.name, "children": scene_roots});
        let along = cursor - low_x;
        if along != 0.0 {
            holder["translation"] = json!([along, 0.0, 0.0]);
        }
        cursor += width + gap;
        nodes.push(holder);
        roots.push(node_base + nodes.len() - 1);

        for (name, items) in [
            ("nodes", nodes),
            ("meshes", meshes),
            ("accessors", accessors),
            ("bufferViews", views),
            ("materials", materials),
            ("textures", textures),
            ("images", images),
            ("samplers", samplers),
            ("cameras", cameras),
        ] {
            if let Some(all) = joined.get_mut(name).and_then(Value::as_array_mut) {
                all.extend(items);
            }
        }
        for (member, into) in [
            ("extensionsUsed", &mut used),
            ("extensionsRequired", &mut required),
        ] {
            for extension in list(&mut json, member) {
                if !into.contains(&extension) {
                    into.push(extension);
                }
            }
        }
        if i == 0
            && let Some(own) = json.get("asset")
        {
            asset = own.clone();
        }
    }
    joined.retain(|_, v| v.as_array().is_some_and(|a| !a.is_empty()));
    joined.insert("asset".into(), asset);
    joined.insert("scene".into(), json!(0));
    joined.insert("scenes".into(), json!([{"nodes": roots}]));
    if !bin.is_empty() {
        joined.insert("buffers".into(), json!([{"byteLength": bin.len()}]));
    }
    if !used.is_empty() {
        joined.insert("extensionsUsed".into(), json!(used));
    }
    if !required.is_empty() {
        joined.insert("extensionsRequired".into(), json!(required));
    }
    let mut text = serde_json::to_vec(&Value::Object(joined)).unwrap_or_default();
    pad(&mut text, b' ');
    let mut out = Vec::with_capacity(28 + text.len() + bin.len());
    let total = 12 + 8 + text.len() + if bin.is_empty() { 0 } else { 8 + bin.len() };
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(&crate::CHUNK_JSON.to_le_bytes());
    out.extend_from_slice(&text);
    if !bin.is_empty() {
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&crate::CHUNK_BIN.to_le_bytes());
        out.extend_from_slice(&bin);
    }
    Ok(out)
}

#[cfg(test)]
#[path = "join_tests.rs"]
mod tests;
