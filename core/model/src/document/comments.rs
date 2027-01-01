// SPDX-License-Identifier: MIT
//! Comments (mitcad#1119): notes pinned to the model that point an AI agent
//! (or a colleague) at the right place — "make this hole an M6 thread" on
//! a face, "this fillet is too small" on a feature. The agent reads the
//! open ones, does the work and marks each addressed with what it did; the
//! user resolves them. They are not annotations, which are dimensions and
//! notes of the design itself (`annotations.rs`).
//!
//! Each comment has an id (`C1`, `C2`, …: never reused within a document,
//! the next one is one past the largest ever used, kept as
//! `next_comment`), its text, its target ([`CommentTarget`]), a status
//! ([`CommentStatus`]: open, addressed, resolved), its author (`user`, or
//! an MCP client's name such as `claude-code`), the resolution written
//! when it was addressed and by whom, replies, and when it was written
//! (RFC 3339 UTC, whole seconds).
//!
//! A target is a timeline feature, a body or one of its faces, edges or
//! vertices by topological name, a sketch's curve, point, constraint or
//! dimension, a parameter, a free point in its component's coordinates
//! placed by an occurrence, as an annotation's `at` is, or the whole design
//! (mitcad#2010: a request about the design as a whole, possible before it
//! has any geometry; no place, never orphaned), or a CAM setup, an
//! operation or a toolpath pattern (mitcad#7223, `comments_cam.rs`; no
//! place). The model checks a
//! target's form; the API (`model-api/src/comments.rs`) finds it at the
//! timeline marker, refuses one that is not there when it is added or
//! retargeted, and settles the comments after every command
//! ([`Document::settle_comments`]): a target found keeps its place as the
//! last known one, a target gone makes its comment **orphaned** (a flag,
//! not a status) at that place, until it is found again or retargeted.
//!
//! They change no geometry: each change is an undo step of its own that
//! recomputes nothing, so a model change and an `address_comment` in one
//! `model_command` array (merged into one step) undo together.
//!
//! A comment and each reply may carry images (mitcad#2011): a picture of
//! the place, marked up, or of the result. Each is a PNG or JPEG file of
//! at most [`MAX_COMMENT_IMAGE`] bytes, embedded in the design as image
//! references' images are ([`EmbeddedImage`], checked against its fields
//! when a design is read), with its file's name and an id `A<n>` that is
//! never given again within the design (`next_attachment`). Files keep
//! them apart from the comments, in the top-level `comment_attachments`
//! (`file/v2.rs`), so that a build without them still opens the design
//! and only says that it did not read that field.
//!
//! A comment or a reply is edited after it was written (mitcad#3549): its
//! text, single images removed and new ones attached, in one undo step
//! that keeps its author, time, target, status and resolution
//! ([`Document::edit_comment_entry`]).

use serde::{Deserialize, Deserializer, Serialize};

use super::comments_cam::cam_target_name;
use super::{DocState, Document, EmbeddedImage, ModelError, invalid};
use crate::appearance::ImageData;
use crate::datum::Vec3;
use crate::features::{OccurrencePath, is_false};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::image_header;
use crate::kernel::Kernel;
use crate::notebook::ComponentTodo;
use crate::sketch::{ConstraintUid, Ref};
use crate::topo::{EdgeName, FaceName, VertexName};

/// The author of the comments the user writes in the application, and of
/// those a command adds without an author.
pub const COMMENT_USER: &str = "user";

/// Places closer than this (mm) are the same last known place: the
/// baseline tolerance of geometric comparisons.
const SAME_PLACE: f64 = 1e-6;

/// The largest image a comment or a reply takes, 4 MB of PNG or JPEG
/// (mitcad#2011): in base64 it still fits one MCP message (8 MiB) with room
/// for the rest of the answer.
pub const MAX_COMMENT_IMAGE: usize = 4 << 20;

/// The longest name an attached image keeps, in characters.
const ATTACHMENT_NAME_CHARS: usize = 120;

/// Where a comment is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentStatus {
    /// Waiting for the work it asks for.
    Open,
    /// An agent (or the user) did the work and said what in its
    /// resolution; the user has not resolved it yet.
    Addressed,
    /// Done: the user resolved it.
    Resolved,
}

impl CommentStatus {
    /// The status in files, commands and queries.
    pub fn key(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Addressed => "addressed",
            Self::Resolved => "resolved",
        }
    }
}

/// What a comment is pinned to, in the fields of the `measure` query's
/// picks: one of `{"feature"}`, `{"body"}` with an optional `face`, `edge`
/// or `vertex` and `occurrence`, `{"sketch"}` with one of `curve`, `point`,
/// `constraint` or `dimension`, `{"parameter"}`, `{"at"}` (a point in
/// its component's coordinates) with an optional `component` (empty or
/// left out: the root) and `occurrence`, `{"design": true}` (the whole
/// design, mitcad#2010), or one of `{"cam_setup"}`, `{"cam_operation"}` and
/// `{"cam_pattern"}` (mitcad#7223). An empty `occurrence` is the root's (or the
/// owner's only placement), as in `measure`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommentTarget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feature: Option<FeatureUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<FaceName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<EdgeName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertex: Option<VertexName>,
    /// A sketch (its feature uid) with one of the four below.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch: Option<FeatureUid>,
    /// A sketch's curve, `c<n>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<String>,
    /// A sketch's point, `p<n>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<String>,
    /// A sketch's constraint, `k<n>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constraint: Option<String>,
    /// A sketch's dimension, `k<n>` (constraints and dimensions share the
    /// numbers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimension: Option<String>,
    /// A parameter, by its name; a rename rewrites it in the same undo
    /// step (mitcad#1305).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter: Option<String>,
    /// A free point, mm in its component's coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Vec3>,
    /// The component a free point is in; none (or `""`) for the root.
    #[serde(
        default,
        deserialize_with = "component_or_root",
        skip_serializing_if = "Option::is_none"
    )]
    pub component: Option<ComponentUid>,
    /// The occurrence that places a body or a free point's component.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
    /// The whole design (mitcad#2010): `true`, alone. A build without it
    /// refuses a design that has such a comment (an unknown field).
    #[serde(default, skip_serializing_if = "is_false")]
    pub design: bool,
    /// A CAM setup or an operation, by its id, or a toolpath pattern, by
    /// the id of one of its operations (mitcad#7223, `comments_cam.rs`);
    /// each alone. A build without them refuses a design that has such a
    /// comment, as `design`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cam_setup: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cam_operation: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cam_pattern: Option<u32>,
}

/// A component id, or the root for an empty one (`""`, null).
fn component_or_root<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ComponentUid>, D::Error> {
    let text = Option::<String>::deserialize(d)?;
    match text.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(text) => text
            .parse::<ComponentUid>()
            .map(|uid| Some(uid).filter(|uid| !uid.is_root()))
            .map_err(serde::de::Error::custom),
    }
}

/// A sketch's item a comment is pinned to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentSketchItem {
    /// A curve (`c<n>`) or a point (`p<n>`).
    Entity(Ref),
    Constraint(ConstraintUid),
    Dimension(ConstraintUid),
}

/// What a [`CommentTarget`] is, by its fields ([`CommentTarget::kind`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CommentTargetKind<'a> {
    Feature(FeatureUid),
    Body(BodyUid),
    Face(BodyUid, &'a FaceName),
    Edge(BodyUid, &'a EdgeName),
    Vertex(BodyUid, &'a VertexName),
    SketchItem {
        sketch: FeatureUid,
        item: CommentSketchItem,
    },
    Parameter(&'a str),
    /// A free point in its component's coordinates.
    Point(Vec3),
    /// The whole design (mitcad#2010).
    Design,
    /// A CAM setup and an operation by their ids, a toolpath pattern by one
    /// of its operations' (mitcad#7223).
    CamSetup(u32),
    CamOperation(u32),
    CamPattern(u32),
}

/// The forms a target takes, for an error.
const TARGET_FORMS: &str = "a target is {\"feature\"}, {\"body\"} with an optional \"face\", \
     \"edge\" or \"vertex\" and \"occurrence\", {\"sketch\"} with one \"curve\", \"point\", \
     \"constraint\" or \"dimension\", {\"parameter\"}, {\"at\": [x, y, z]} with an optional \
     \"component\" and \"occurrence\", {\"cam_setup\"}, {\"cam_operation\"} or {\"cam_pattern\"} \
     with an id, or {\"design\": true}";

impl CommentTarget {
    /// What the target is, or why its fields are no target (not whether
    /// it is in the model: the API finds that).
    pub fn kind(&self) -> Result<CommentTargetKind<'_>, String> {
        let count = |flags: &[bool]| flags.iter().filter(|flag| **flag).count();
        let groups = count(&[
            self.feature.is_some(),
            self.body.is_some(),
            self.sketch.is_some(),
            self.parameter.is_some(),
            self.at.is_some(),
            self.design,
            self.cam_setup.is_some(),
            self.cam_operation.is_some(),
            self.cam_pattern.is_some(),
        ]);
        let names = count(&[
            self.face.is_some(),
            self.edge.is_some(),
            self.vertex.is_some(),
        ]);
        let items = count(&[
            self.curve.is_some(),
            self.point.is_some(),
            self.constraint.is_some(),
            self.dimension.is_some(),
        ]);
        let placed = self.occurrence.is_some();
        let in_component = self.component.is_some();
        let form = || TARGET_FORMS.to_owned();
        if groups != 1 {
            return Err(form());
        }
        if self.design {
            if names + items > 0 || placed || in_component {
                return Err(form());
            }
            return Ok(CommentTargetKind::Design);
        }
        let cam = self
            .cam_setup
            .map(CommentTargetKind::CamSetup)
            .or(self.cam_operation.map(CommentTargetKind::CamOperation))
            .or(self.cam_pattern.map(CommentTargetKind::CamPattern));
        if let Some(cam) = cam {
            if names + items > 0 || placed || in_component {
                return Err(form());
            }
            return Ok(cam);
        }
        if let Some(uid) = self.feature {
            if names + items > 0 || placed || in_component {
                return Err(form());
            }
            return Ok(CommentTargetKind::Feature(uid));
        }
        if let Some(body) = self.body {
            if names > 1 || items > 0 || in_component {
                return Err(form());
            }
            return Ok(match (&self.face, &self.edge, &self.vertex) {
                (Some(face), _, _) => CommentTargetKind::Face(body, face),
                (_, Some(edge), _) => CommentTargetKind::Edge(body, edge),
                (_, _, Some(vertex)) => CommentTargetKind::Vertex(body, vertex),
                _ => CommentTargetKind::Body(body),
            });
        }
        if let Some(sketch) = self.sketch {
            if names > 0 || items != 1 || placed || in_component {
                return Err(form());
            }
            let entity = |text: &str, point: bool| -> Result<CommentSketchItem, String> {
                let found = text.trim().parse::<Ref>().map_err(|e| e.to_string())?;
                if found.is_point() != point {
                    return Err(format!(
                        "{text} is no {}",
                        if point {
                            "point (p<n>)"
                        } else {
                            "curve (c<n>)"
                        }
                    ));
                }
                Ok(CommentSketchItem::Entity(found))
            };
            let constraint = |text: &str| {
                text.trim()
                    .parse::<ConstraintUid>()
                    .map_err(|e| e.to_string())
            };
            let item = match (&self.curve, &self.point, &self.constraint, &self.dimension) {
                (Some(curve), _, _, _) => entity(curve, false)?,
                (_, Some(point), _, _) => entity(point, true)?,
                (_, _, Some(k), _) => CommentSketchItem::Constraint(constraint(k)?),
                (_, _, _, Some(k)) => CommentSketchItem::Dimension(constraint(k)?),
                _ => return Err(form()),
            };
            return Ok(CommentTargetKind::SketchItem { sketch, item });
        }
        if let Some(name) = &self.parameter {
            if names + items > 0 || placed || in_component {
                return Err(form());
            }
            let name = name.trim();
            if name.is_empty() {
                return Err("a parameter target names the parameter".to_owned());
            }
            return Ok(CommentTargetKind::Parameter(name));
        }
        match self.at {
            Some(at) if names + items == 0 => {
                if at.iter().any(|c| !c.is_finite()) {
                    return Err("a point's coordinates are numbers".to_owned());
                }
                Ok(CommentTargetKind::Point(at))
            }
            _ => Err(form()),
        }
    }

    /// The target as stored: names trimmed, the root's component and an
    /// empty occurrence left out, so that equal targets compare equal.
    pub fn normalized(mut self) -> Self {
        for text in [
            &mut self.curve,
            &mut self.point,
            &mut self.constraint,
            &mut self.dimension,
            &mut self.parameter,
        ]
        .into_iter()
        .flatten()
        {
            *text = text.trim().to_owned();
        }
        if self.component.is_some_and(ComponentUid::is_root) {
            self.component = None;
        }
        if self
            .occurrence
            .as_ref()
            .is_some_and(OccurrencePath::is_empty)
        {
            self.occurrence = None;
        }
        self
    }
}

/// A reply to a comment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommentReply {
    pub author: String,
    pub text: String,
    /// RFC 3339 UTC, whole seconds.
    pub created: String,
    /// Its images (mitcad#2011), in the order they were attached; files
    /// keep them in `comment_attachments`.
    #[serde(skip)]
    pub attachments: Vec<CommentAttachment>,
}

/// An image attached to a comment or a reply (mitcad#2011).
#[derive(Debug, Clone, PartialEq)]
pub struct CommentAttachment {
    /// The number of its id `A<n>`, never given again within the design.
    pub id: u32,
    /// The name of the file it came from, no path (`capture.png` for a
    /// capture of the view).
    pub name: String,
    pub image: EmbeddedImage,
}

impl CommentAttachment {
    /// Its id, `A3`.
    pub fn name_id(&self) -> String {
        format!("A{}", self.id)
    }

    /// `image/png` or `image/jpeg`.
    pub fn media_type(&self) -> &'static str {
        if self.image.format == "jpeg" {
            "image/jpeg"
        } else {
            "image/png"
        }
    }

    /// The size of the file in bytes, from its base64 (which designs keep
    /// without line breaks).
    pub fn bytes(&self) -> usize {
        let text = self.image.data.base64().trim_end();
        let padding = text.len() - text.trim_end_matches('=').len();
        (text.len() / 4 * 3 + [0, 0, 1, 2][text.len() % 4]).saturating_sub(padding)
    }

    /// The SHA-256 of the file's bytes, hex.
    pub fn sha256(&self) -> &str {
        self.image.data.sha256()
    }

    /// Why the attachment is not one a command could have made (a file's):
    /// a PNG or JPEG file within the limit, of the size its fields say.
    pub fn check(&self) -> Result<(), String> {
        if self.image.format != "png" && self.image.format != "jpeg" {
            return Err(format!(
                "the image is {}, not PNG or JPEG",
                self.image.format
            ));
        }
        self.image.check()?;
        if self.bytes() > MAX_COMMENT_IMAGE {
            return Err(too_large(self.bytes()));
        }
        Ok(())
    }
}

/// An image file to attach: its bytes and its file's name (a path is cut
/// to its last part).
#[derive(Debug, Clone, PartialEq)]
pub struct AttachmentSource {
    pub bytes: Vec<u8>,
    pub name: String,
}

impl AttachmentSource {
    /// The attachment as the design keeps it, with the id number `id`, or
    /// why the image cannot be attached.
    pub(super) fn attach(&self, id: u32) -> Result<CommentAttachment, String> {
        if self.bytes.len() > MAX_COMMENT_IMAGE {
            return Err(too_large(self.bytes.len()));
        }
        let header = image_header::read(&self.bytes)?;
        if header.format != "png" && header.format != "jpeg" {
            return Err(format!(
                "only PNG and JPEG images can be attached, and this one is {}",
                header.format.to_uppercase()
            ));
        }
        Ok(CommentAttachment {
            id,
            name: attachment_name(&self.name, header.format),
            image: EmbeddedImage {
                format: header.format.to_owned(),
                width: header.width,
                height: header.height,
                data: ImageData::from_bytes(&self.bytes),
            },
        })
    }
}

/// An edit of a comment or of one of its replies
/// ([`Document::edit_comment_entry`], mitcad#3549): at least one of a new
/// text, images to remove and images to attach.
#[derive(Debug, Clone, Copy, Default)]
pub struct CommentEdit<'a> {
    /// The reply, from 1; none for the comment itself.
    pub reply: Option<usize>,
    /// Its new text; none keeps it.
    pub text: Option<&'a str>,
    /// Images to attach after the ones it keeps.
    pub attach: &'a [AttachmentSource],
    /// Images to remove (`A2`), each one the entry has.
    pub remove: &'a [String],
}

/// What an edit did: whether anything changed, and the ids its new images
/// took (`A5`), in the order given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommentEdited {
    pub changed: bool,
    pub attachments: Vec<String>,
}

/// Why an image of `bytes` is too large to attach, in words.
fn too_large(bytes: usize) -> String {
    format!(
        "the image is {:.1} MB, more than the {} MB a comment's image may be",
        bytes as f64 / f64::from(1u32 << 20),
        MAX_COMMENT_IMAGE >> 20
    )
}

/// The name an attached image keeps: the file's name without its folders,
/// on one line, at most [`ATTACHMENT_NAME_CHARS`] characters; `image.png`
/// (or `.jpg`) when none is given.
fn attachment_name(given: &str, format: &str) -> String {
    let last = given.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = last
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .chars()
        .take(ATTACHMENT_NAME_CHARS)
        .collect();
    if name.is_empty() {
        format!("image.{}", if format == "jpeg" { "jpg" } else { "png" })
    } else {
        name
    }
}

/// An attached image as a design file keeps it, in the top-level
/// `comment_attachments` (mitcad#2011): the comment's id, the reply's
/// number from 1 (left out for the comment's own image), its id, name and
/// image.
#[derive(Serialize)]
pub(crate) struct AttachmentOut<'a> {
    comment: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    reply: Option<usize>,
    id: String,
    #[serde(skip_serializing_if = "str::is_empty")]
    name: &'a str,
    image: &'a EmbeddedImage,
}

/// An attached image as a design file gives it ([`AttachmentOut`]).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AttachmentIn {
    comment: String,
    #[serde(default)]
    reply: Option<usize>,
    id: String,
    #[serde(default)]
    name: String,
    image: EmbeddedImage,
}

/// The images of `comments` as a design file keeps them, in the comments'
/// order, each comment's own before its replies'.
pub(crate) fn attachments_out(comments: &[Comment]) -> Vec<AttachmentOut<'_>> {
    comments
        .iter()
        .flat_map(|comment| {
            comment
                .all_attachments()
                .map(move |(reply, attachment)| AttachmentOut {
                    comment: comment.name(),
                    reply: reply.map(|r| r + 1),
                    id: attachment.name_id(),
                    name: &attachment.name,
                    image: &attachment.image,
                })
        })
        .collect()
}

/// Puts a design file's images on their comments and replies, each checked
/// as a command would have made it and each id once; returns the largest
/// id number (0 without images). `entries` are the file's, in its order.
/// A refusal is what is wrong in words, as a person reads it (no ids, no
/// fields), and with the field and the ids, for agents and the log.
pub(crate) fn attachments_in(
    comments: &mut [Comment],
    entries: Vec<AttachmentIn>,
) -> Result<u32, (String, String)> {
    let mut largest = 0;
    let mut seen = std::collections::BTreeSet::new();
    for (i, entry) in entries.into_iter().enumerate() {
        let at =
            |words: &str, e: String| (words.to_owned(), format!("comment_attachments[{i}]: {e}"));
        let id = attachment_number(&entry.id).ok_or_else(|| {
            at(
                "its number cannot be read",
                format!("{} is no image id (A<n>)", entry.id),
            )
        })?;
        if !seen.insert(id) {
            return Err(at(
                "two images have the same number",
                format!("image A{id} is listed more than once"),
            ));
        }
        let on_comment = |e: String| at("it is on a comment the design does not have", e);
        let number = comment_number(&entry.comment)
            .ok_or_else(|| on_comment(format!("{} is no comment id (C<n>)", entry.comment)))?;
        let comment = comments
            .iter_mut()
            .find(|c| c.id == number)
            .ok_or_else(|| on_comment(format!("there is no comment {}", entry.comment)))?;
        let attachment = CommentAttachment {
            id,
            name: entry.name,
            image: entry.image,
        };
        // The reasons of the image's check are in words already.
        attachment.check().map_err(|e| {
            (
                e.clone(),
                format!("comment_attachments[{i}]: image A{id}: {e}"),
            )
        })?;
        match entry.reply {
            None => comment.attachments.push(attachment),
            Some(reply) => {
                let name = comment.name();
                comment
                    .replies
                    .get_mut(reply.wrapping_sub(1))
                    .ok_or_else(|| {
                        at(
                            "it is on a reply the comment does not have",
                            format!("{name} has no reply {reply}"),
                        )
                    })?
                    .attachments
                    .push(attachment);
            }
        }
        largest = largest.max(id);
    }
    Ok(largest)
}

/// The `next_comment_attachment` a file keeps: only with comments, and only
/// where it is not one past the largest image id listed (or 1 without
/// images), which reading takes.
pub(crate) fn next_attachment_out(state: &DocState) -> Option<u32> {
    if state.comments.is_empty() {
        return None;
    }
    let largest = state
        .comments
        .iter()
        .flat_map(|c| c.all_attachments().map(|(_, a)| a.id))
        .max()
        .unwrap_or(0);
    (state.next_attachment > largest.saturating_add(1)).then_some(state.next_attachment)
}

/// The number of an attachment id `A<n>` (`n` from 1), if the text is one.
pub fn attachment_number(text: &str) -> Option<u32> {
    crate::ids::parse_number::<u32>(text.trim(), "A").filter(|n| *n > 0)
}

/// A comment kept in the document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Comment {
    /// The number of its id `C<n>`.
    #[serde(with = "comment_id")]
    pub id: u32,
    pub text: String,
    pub target: CommentTarget,
    pub status: CommentStatus,
    /// The target was not found at the marker after the last change: the
    /// comment stays at its last known place until the target is found
    /// again or the comment is retargeted.
    #[serde(default, skip_serializing_if = "is_false")]
    pub orphaned: bool,
    /// `user` or an MCP client's name.
    pub author: String,
    /// What was done, written when it was addressed; kept when it is
    /// reopened, until the next address replaces it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    /// Who addressed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub addressed_by: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replies: Vec<CommentReply>,
    /// RFC 3339 UTC, whole seconds.
    pub created: String,
    /// The last place its target was found, mm in the design's (root's)
    /// coordinates at the marker; none for a parameter or a target that
    /// has no place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Vec3>,
    /// The name its setup, operation or toolpath pattern had last
    /// (mitcad#7223), for when it is deleted; none for any other target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    /// Its images (mitcad#2011), in the order they were attached; files
    /// keep them in `comment_attachments`.
    #[serde(skip)]
    pub attachments: Vec<CommentAttachment>,
}

/// A comment id as text, `C<n>`.
mod comment_id {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(id: &u32, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("C{id}"))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
        let text = String::deserialize(d)?;
        super::comment_number(&text).ok_or_else(|| {
            serde::de::Error::custom(format!("invalid comment id {text} (expected C<number>)"))
        })
    }
}

/// The number of a comment id `C<n>` (`n` from 1), if the text is one.
pub fn comment_number(text: &str) -> Option<u32> {
    crate::ids::parse_number::<u32>(text.trim(), "C").filter(|n| *n > 0)
}

impl Comment {
    /// Its id, `C3`.
    pub fn name(&self) -> String {
        format!("C{}", self.id)
    }

    /// Why the comment is not one a command could have made (a file's),
    /// for agents and the log: with the field it is in.
    pub fn check(&self) -> Result<(), String> {
        self.damage().map_or(Ok(()), |(_, detail)| Err(detail))
    }

    /// Why the comment is not one a command could have made: in words, as
    /// a person reads it (no ids, no fields; mitcad#2011), and with the
    /// field it is in, for agents and the log.
    pub fn damage(&self) -> Option<(&'static str, String)> {
        if self.text.trim().is_empty() {
            return Some(("its text is empty", "the text is empty".to_owned()));
        }
        if self.author.trim().is_empty() {
            return Some(("its author is empty", "the author is empty".to_owned()));
        }
        if let Err(e) = self.target.kind() {
            return Some((
                "what it is pinned to cannot be read",
                format!("target: {e}"),
            ));
        }
        if self
            .resolution
            .as_ref()
            .is_some_and(|r| r.trim().is_empty())
        {
            return Some((
                "its resolution is empty",
                "the resolution is empty".to_owned(),
            ));
        }
        if self.place.is_some_and(|p| p.iter().any(|c| !c.is_finite())) {
            return Some((
                "its place is not a point",
                "the place is not a point".to_owned(),
            ));
        }
        for (i, reply) in self.replies.iter().enumerate() {
            if reply.text.trim().is_empty() || reply.author.trim().is_empty() {
                return Some((
                    "a reply of it has no author or no text",
                    format!("replies[{i}]: a reply has an author and a text"),
                ));
            }
        }
        None
    }

    /// Its images and its replies', in order: each with the reply it is on
    /// (from 0), none for the comment's own.
    pub fn all_attachments(&self) -> impl Iterator<Item = (Option<usize>, &CommentAttachment)> {
        self.attachments.iter().map(|a| (None, a)).chain(
            self.replies
                .iter()
                .enumerate()
                .flat_map(|(i, r)| r.attachments.iter().map(move |a| (Some(i), a))),
        )
    }

    /// The image of this id, on the comment or one of its replies.
    pub fn attachment(&self, id: u32) -> Option<&CommentAttachment> {
        self.all_attachments().map(|(_, a)| a).find(|a| a.id == id)
    }
}

/// Where a comment's target is at the marker after a change, for
/// [`Document::settle_comments`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CommentFound {
    /// Found, at this place (none for a parameter or a target without one).
    At(Option<Vec3>),
    /// Not found: the comment is orphaned.
    Gone,
}

/// A text a comment command takes: trimmed, not empty.
fn text_of(text: &str, what: &str) -> Result<String, ModelError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(invalid(format!("{what} needs a text")));
    }
    Ok(text.to_owned())
}

/// The author a command names, or [`COMMENT_USER`].
fn author_of(author: Option<&str>) -> String {
    author
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .unwrap_or(COMMENT_USER)
        .to_owned()
}

/// Now, RFC 3339 UTC in whole seconds.
pub(super) fn now() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    crate::file::utc_text(seconds)
}

/// A place given, if it is a point.
fn finite(place: Option<Vec3>) -> Option<Vec3> {
    place.filter(|p| p.iter().all(|c| c.is_finite()))
}

fn same_place(a: Vec3, b: Vec3) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() <= SAME_PLACE)
}

impl DocState {
    /// Comments pinned to a parameter follow its renames, given as (old
    /// name, new name) in one edit, so that they are not orphaned
    /// (mitcad#1305). Names compare exactly, as the parameter table finds
    /// them; each comment takes at most one rename. The other targets are
    /// kept by uid or topological name, not by a name that can change.
    pub(crate) fn rename_in_comments(&mut self, renames: &[(String, String)]) {
        if renames.is_empty() {
            return;
        }
        let targets = self.comments.iter_mut().map(|c| &mut c.target);
        for target in targets.chain(self.notebook.targets_mut()) {
            let Some(name) = target.parameter.as_mut() else {
                continue;
            };
            if let Some((_, new)) = renames
                .iter()
                .find(|(old, _)| old.as_str() == name.as_str())
            {
                name.clone_from(new);
            }
        }
    }
}

impl<K: Kernel> Document<K> {
    /// The comments in the order they were added.
    pub fn comments(&self) -> &[Comment] {
        &self.state.comments
    }

    /// The comment of this id (`C3`).
    pub fn comment(&self, id: &str) -> Result<&Comment, ModelError> {
        Ok(&self.state.comments[self.comment_index(id)?])
    }

    /// The id the next comment takes: one past the largest ever used.
    pub fn next_comment_id(&self) -> String {
        format!("C{}", self.state.next_comment)
    }

    /// The id the next attached image takes: one past the largest ever
    /// used (mitcad#2011).
    pub fn next_attachment_id(&self) -> String {
        format!("A{}", self.state.next_attachment)
    }

    /// Adds an open comment on `target` (its form checked here; the API
    /// checks first that it is in the model and finds `place`, design
    /// coordinates), written now by `author` ([`COMMENT_USER`] when none),
    /// with its images (mitcad#2011); an undo step `Add Comment C1` that
    /// recomputes nothing. Returns its id.
    pub fn add_comment(
        &mut self,
        text: &str,
        target: CommentTarget,
        author: Option<&str>,
        place: Option<Vec3>,
        attachments: &[AttachmentSource],
    ) -> Result<String, ModelError> {
        self.add_comment_on(text, target, None, author, place, attachments)
    }

    /// Adds an open to-do on a whole component (mitcad#8137), on its To-dos
    /// page, as [`Self::add_comment`] does. Its record names the design as the
    /// target, which every version reads.
    pub fn add_component_todo(
        &mut self,
        text: &str,
        component: ComponentUid,
        author: Option<&str>,
        attachments: &[AttachmentSource],
    ) -> Result<String, ModelError> {
        if !self.state.assembly.exists(component) {
            return Err(invalid(format!("there is no component {component}")));
        }
        let design = CommentTarget {
            design: true,
            ..CommentTarget::default()
        };
        self.add_comment_on(text, design, Some(component), author, None, attachments)
    }

    fn add_comment_on(
        &mut self,
        text: &str,
        target: CommentTarget,
        component: Option<ComponentUid>,
        author: Option<&str>,
        place: Option<Vec3>,
        attachments: &[AttachmentSource],
    ) -> Result<String, ModelError> {
        let text = text_of(text, "a comment")?;
        let target = target.normalized();
        target.kind().map_err(invalid)?;
        let id = self.state.next_comment;
        let next = id
            .checked_add(1)
            .ok_or_else(|| invalid("no comment ids are left"))?;
        let (attachments, next_attachment) = self.attach(attachments)?;
        let last_name = cam_target_name(&self.state.cam, &target).map(str::to_owned);
        let comment = Comment {
            id,
            text,
            target,
            status: CommentStatus::Open,
            orphaned: false,
            author: author_of(author),
            resolution: None,
            addressed_by: None,
            replies: Vec::new(),
            created: now(),
            place: finite(place),
            last_name,
            attachments,
        };
        let name = comment.name();
        let label = format!("Add Comment {name}");
        let bodies = self.shown_body_names();
        self.apply_with(|state| {
            state.comments.push(comment);
            state.next_comment = next;
            state.next_attachment = next_attachment;
            if let Some(component) = component {
                let todo = id;
                let on = ComponentTodo { todo, component };
                state.notebook.component_todos.push(on);
            }
            state.comments_changed(&bodies);
            Ok((label, (), false))
        })?;
        Ok(name)
    }

    /// The images to attach as the design keeps them, numbered from the
    /// next attachment id, and the number after them; or why one cannot be
    /// attached ("image 2: the image is 5.1 MB, …").
    fn attach(
        &self,
        sources: &[AttachmentSource],
    ) -> Result<(Vec<CommentAttachment>, u32), ModelError> {
        let mut next = self.state.next_attachment;
        let mut attachments = Vec::with_capacity(sources.len());
        for (i, source) in sources.iter().enumerate() {
            let attachment = source.attach(next).map_err(|e| {
                invalid(if sources.len() > 1 {
                    format!("image {}: {e}", i + 1)
                } else {
                    e
                })
            })?;
            attachments.push(attachment);
            next = next
                .checked_add(1)
                .ok_or_else(|| invalid("no image ids are left"))?;
        }
        Ok((attachments, next))
    }

    /// Removes an image from a comment or one of its replies (mitcad#2011);
    /// an undo step `Remove Image`. Its id is not given again.
    pub fn remove_comment_attachment(
        &mut self,
        comment: &str,
        attachment: &str,
    ) -> Result<(), ModelError> {
        let i = self.comment_index(comment)?;
        let number = attachment_number(attachment)
            .ok_or_else(|| invalid(format!("{attachment} is no image id (A<n>)")))?;
        let found = &self.state.comments[i];
        let place = match found.attachments.iter().position(|a| a.id == number) {
            Some(at) => (None, at),
            None => found
                .replies
                .iter()
                .enumerate()
                .find_map(|(r, reply)| {
                    reply
                        .attachments
                        .iter()
                        .position(|a| a.id == number)
                        .map(|at| (Some(r), at))
                })
                .ok_or_else(|| {
                    invalid(format!(
                        "{} has no image {}",
                        found.name(),
                        attachment.trim()
                    ))
                })?,
        };
        // The action in words, as the Undo menu shows it: no ids.
        let label = "Remove Image".to_owned();
        self.apply_with(|state| {
            let comment = &mut state.comments[i];
            match place {
                (None, at) => comment.attachments.remove(at),
                (Some(r), at) => comment.replies[r].attachments.remove(at),
            };
            Ok((label, (), false))
        })
    }

    /// Changes a comment's text; an undo step `Edit Comment C1`, none when
    /// the text stays. Returns whether it changed.
    pub fn edit_comment(&mut self, id: &str, text: &str) -> Result<bool, ModelError> {
        self.edit_comment_entry(
            id,
            &CommentEdit {
                text: Some(text),
                ..CommentEdit::default()
            },
        )
        .map(|edited| edited.changed)
    }

    /// Edits a comment or one of its replies (mitcad#3549): its text, its
    /// images removed (by id, each one the entry has) and images attached
    /// after the ones it keeps, as [`CommentEdit`] says. Everything is
    /// checked before anything changes, so that a refusal leaves the entry
    /// as it was; then one undo step, `Edit Comment C1` or `Edit Reply to
    /// C1`, none when nothing changes (the same text, nothing removed or
    /// attached). The author, the time, the target, the status and the
    /// resolution stay; the kept images keep their ids, the new ones take
    /// the next ones. Returns whether it changed and the new images' ids.
    pub fn edit_comment_entry(
        &mut self,
        id: &str,
        edit: &CommentEdit<'_>,
    ) -> Result<CommentEdited, ModelError> {
        let i = self.comment_index(id)?;
        let comment = &self.state.comments[i];
        if edit.text.is_none() && edit.attach.is_empty() && edit.remove.is_empty() {
            return Err(invalid(
                "an edit gives a new text, images to attach or images to remove",
            ));
        }
        let reply = match edit.reply {
            None => None,
            Some(number) => {
                if number == 0 || number > comment.replies.len() {
                    return Err(invalid(format!(
                        "{} has no reply {number} (replies are numbered from 1)",
                        comment.name()
                    )));
                }
                Some(number - 1)
            }
        };
        let what = if reply.is_some() {
            "a reply"
        } else {
            "a comment"
        };
        let text = edit.text.map(|text| text_of(text, what)).transpose()?;
        let (current_text, current_images) = match reply {
            None => (&comment.text, &comment.attachments),
            Some(r) => (&comment.replies[r].text, &comment.replies[r].attachments),
        };
        // The images removed: each one of this entry's, once.
        let mut removed = Vec::with_capacity(edit.remove.len());
        for given in edit.remove {
            let number = attachment_number(given)
                .ok_or_else(|| invalid(format!("{} is no image id (A<n>)", given.trim())))?;
            if !current_images.iter().any(|a| a.id == number) {
                let entry = match reply {
                    None => comment.name(),
                    Some(r) => format!("reply {} of {}", r + 1, comment.name()),
                };
                return Err(invalid(format!("{entry} has no image {}", given.trim())));
            }
            if removed.contains(&number) {
                return Err(invalid(format!(
                    "image {} is removed more than once",
                    given.trim()
                )));
            }
            removed.push(number);
        }
        let (attached, next_attachment) = self.attach(edit.attach)?;
        let text = text.filter(|text| text != current_text);
        if text.is_none() && removed.is_empty() && attached.is_empty() {
            return Ok(CommentEdited::default());
        }
        let ids: Vec<String> = attached.iter().map(CommentAttachment::name_id).collect();
        let label = match reply {
            None => format!("Edit Comment {}", comment.name()),
            Some(_) => format!("Edit Reply to {}", comment.name()),
        };
        let bodies = self.shown_body_names();
        self.apply_with(|state| {
            let comment = &mut state.comments[i];
            let (entry_text, images) = match reply {
                None => (&mut comment.text, &mut comment.attachments),
                Some(r) => {
                    let found = &mut comment.replies[r];
                    (&mut found.text, &mut found.attachments)
                }
            };
            if let Some(text) = text {
                *entry_text = text;
            }
            images.retain(|a| !removed.contains(&a.id));
            images.extend(attached);
            state.next_attachment = next_attachment;
            state.comments_changed(&bodies);
            Ok((label, (), false))
        })?;
        Ok(CommentEdited {
            changed: true,
            attachments: ids,
        })
    }

    /// Adds a reply by `author` ([`COMMENT_USER`] when none) with its
    /// images (mitcad#2011); an undo step `Reply to C1`. The status stays.
    pub fn reply_comment(
        &mut self,
        id: &str,
        text: &str,
        author: Option<&str>,
        attachments: &[AttachmentSource],
    ) -> Result<(), ModelError> {
        let i = self.comment_index(id)?;
        let text = text_of(text, "a reply")?;
        let (attachments, next_attachment) = self.attach(attachments)?;
        let reply = CommentReply {
            author: author_of(author),
            text,
            created: now(),
            attachments,
        };
        let label = format!("Reply to {}", self.state.comments[i].name());
        self.apply_with(|state| {
            state.comments[i].replies.push(reply);
            state.next_attachment = next_attachment;
            Ok((label, (), false))
        })
    }

    /// Pins a comment to another target (its form checked here; the API
    /// checks first that it is in the model and finds `place`), which
    /// clears `orphaned`; an undo step `Retarget C1`, none when nothing
    /// changes. Returns whether it changed. The comment takes the new
    /// target's place, none for one that has none (a parameter), never the
    /// old target's (mitcad#1315); keeping the last known place is for
    /// settling a target found without a place for now.
    pub fn retarget_comment(
        &mut self,
        id: &str,
        target: CommentTarget,
        place: Option<Vec3>,
    ) -> Result<bool, ModelError> {
        let i = self.comment_index(id)?;
        let target = target.normalized();
        target.kind().map_err(invalid)?;
        let place = finite(place);
        let comment = &self.state.comments[i];
        if comment.target == target && !comment.orphaned && comment.place == place {
            return Ok(false);
        }
        let label = format!("Retarget {}", comment.name());
        let last_name = cam_target_name(&self.state.cam, &target).map(str::to_owned);
        self.apply_with(|state| {
            let comment = &mut state.comments[i];
            comment.last_name = last_name;
            comment.target = target;
            comment.orphaned = false;
            comment.place = place;
            let id = comment.id;
            state.notebook.component_todos.retain(|t| t.todo != id);
            Ok((label, (), false))
        })?;
        Ok(true)
    }

    /// Marks a comment addressed with what was done (`resolution`, not
    /// empty) and by whom ([`COMMENT_USER`] when none); an undo step
    /// `Address C1`, none when it is addressed so already. A resolved
    /// comment is reopened first.
    pub fn address_comment(
        &mut self,
        id: &str,
        resolution: &str,
        author: Option<&str>,
    ) -> Result<(), ModelError> {
        let i = self.comment_index(id)?;
        let resolution = text_of(resolution, "addressing a comment")?;
        let author = author_of(author);
        let comment = &self.state.comments[i];
        if comment.status == CommentStatus::Resolved {
            return Err(invalid(format!(
                "{} is resolved: reopen it first",
                comment.name()
            )));
        }
        if comment.status == CommentStatus::Addressed
            && comment.resolution.as_deref() == Some(resolution.as_str())
            && comment.addressed_by.as_deref() == Some(author.as_str())
        {
            return Ok(());
        }
        let label = format!("Address {}", comment.name());
        let bodies = self.shown_body_names();
        self.apply_with(|state| {
            let comment = &mut state.comments[i];
            comment.status = CommentStatus::Addressed;
            comment.resolution = Some(resolution);
            comment.addressed_by = Some(author);
            state.comments_changed(&bodies);
            Ok((label, (), false))
        })
    }

    /// Resolves a comment, open or addressed; an undo step `Resolve C1`,
    /// none when it is resolved already. Whether an agent may resolve is
    /// the caller's to decide (the MCP layer refuses it by default).
    pub fn resolve_comment(&mut self, id: &str) -> Result<(), ModelError> {
        let i = self.comment_index(id)?;
        let comment = &self.state.comments[i];
        if comment.status == CommentStatus::Resolved {
            return Ok(());
        }
        let label = format!("Resolve {}", comment.name());
        let bodies = self.shown_body_names();
        self.apply_with(|state| {
            state.comments[i].status = CommentStatus::Resolved;
            state.comments_changed(&bodies);
            Ok((label, (), false))
        })
    }

    /// Opens an addressed or resolved comment again, with a reply by
    /// `author` when `text` is given (why: it is not done yet); an undo
    /// step `Reopen C1`. The resolution stays until the next address
    /// replaces it. An open comment without a text changes nothing; with
    /// one, it gets the reply.
    pub fn reopen_comment(
        &mut self,
        id: &str,
        text: Option<&str>,
        author: Option<&str>,
    ) -> Result<(), ModelError> {
        let i = self.comment_index(id)?;
        let reply = match text {
            Some(text) => Some(CommentReply {
                author: author_of(author),
                text: text_of(text, "a reply")?,
                created: now(),
                attachments: Vec::new(),
            }),
            None => None,
        };
        let comment = &self.state.comments[i];
        if comment.status == CommentStatus::Open && reply.is_none() {
            return Ok(());
        }
        let label = format!("Reopen {}", comment.name());
        let bodies = self.shown_body_names();
        self.apply_with(|state| {
            let comment = &mut state.comments[i];
            comment.status = CommentStatus::Open;
            comment.replies.extend(reply);
            state.comments_changed(&bodies);
            Ok((label, (), false))
        })
    }

    /// Deletes a comment; an undo step `Delete Comment C1`. Its id is not
    /// given again.
    pub fn delete_comment(&mut self, id: &str) -> Result<(), ModelError> {
        let i = self.comment_index(id)?;
        let label = format!("Delete Comment {}", self.state.comments[i].name());
        let bodies = self.shown_body_names();
        self.apply_with(|state| {
            state.comments.remove(i);
            state.comments_changed(&bodies);
            Ok((label, (), false))
        })
    }

    /// Takes where the comments' targets are at the marker after a change,
    /// as the API found them (by comment number): a target found keeps its
    /// place as the last known one and its comment is no orphan; a target
    /// gone makes its comment orphaned at its last known place, a setup, an
    /// operation or a toolpath pattern by its last name. Neither an
    /// undo step nor a new revision: the places follow the model as the
    /// results do, and undo takes back a state as it was settled. Returns
    /// whether anything changed.
    pub fn settle_comments(&mut self, found: &[(u32, CommentFound)]) -> bool {
        let mut changed = false;
        for (id, where_now) in found {
            let Some(comment) = self.state.comments.iter_mut().find(|c| c.id == *id) else {
                continue;
            };
            match where_now {
                CommentFound::At(place) => {
                    if comment.orphaned {
                        comment.orphaned = false;
                        changed = true;
                    }
                    let name = cam_target_name(&self.state.cam, &comment.target);
                    if name.is_some() && name != comment.last_name.as_deref() {
                        comment.last_name = name.map(str::to_owned);
                        changed = true;
                    }
                    if let Some(place) = finite(*place)
                        && comment.place.is_none_or(|p| !same_place(p, place))
                    {
                        comment.place = Some(place);
                        changed = true;
                    }
                }
                CommentFound::Gone => {
                    if !comment.orphaned {
                        comment.orphaned = true;
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    fn comment_index(&self, id: &str) -> Result<usize, ModelError> {
        let number =
            comment_number(id).ok_or_else(|| invalid(format!("{id} is no comment id (C<n>)")))?;
        self.state
            .comments
            .iter()
            .position(|c| c.id == number)
            .ok_or_else(|| invalid(format!("there is no comment {}", id.trim())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(value: serde_json::Value) -> CommentTarget {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn targets_take_one_form() {
        use serde_json::json;
        let kinds = [
            json!({"feature": "F7"}),
            json!({"body": "F2.b0", "occurrence": "O1/O4"}),
            json!({"body": "F2.b0", "face": "F2:end(r{c1})"}),
            json!({"sketch": "F1", "curve": "c4"}),
            json!({"sketch": "F1", "point": "p3"}),
            json!({"sketch": "F1", "constraint": "k2"}),
            json!({"sketch": "F1", "dimension": "k5"}),
            json!({"parameter": "width"}),
            json!({"at": [1, 2, 3], "component": "", "occurrence": ""}),
            json!({"design": true}),
            json!({"cam_setup": 1}),
            json!({"cam_operation": 4}),
            json!({"cam_pattern": 4}),
        ];
        for value in kinds {
            assert!(target(value.clone()).kind().is_ok(), "{value}");
        }
        for value in [
            json!({}),
            json!({"feature": "F7", "body": "F2.b0"}),
            json!({"feature": "F7", "occurrence": "O1"}),
            json!({"body": "F2.b0", "face": "F2:end(r{c1})", "edge": "E{F2:a|F2:b}"}),
            json!({"sketch": "F1"}),
            json!({"sketch": "F1", "curve": "p3"}),
            json!({"sketch": "F1", "point": "c4"}),
            json!({"sketch": "F1", "curve": "c4", "point": "p3"}),
            json!({"parameter": "  "}),
            json!({"at": [1, 2, 3], "face": "F2:end(r{c1})"}),
            json!({"design": false}),
            json!({"design": true, "feature": "F7"}),
            json!({"design": true, "occurrence": "O1"}),
            json!({"design": true, "component": "C1"}),
            json!({"cam_setup": 1, "cam_operation": 4}),
            json!({"cam_operation": 4, "occurrence": "O1"}),
            json!({"cam_pattern": 4, "feature": "F7"}),
        ] {
            assert!(target(value.clone()).kind().is_err(), "{value}");
        }
        assert!(serde_json::from_value::<CommentTarget>(json!({"face2": "x"})).is_err());
        // The root's component and an empty occurrence are left out.
        let point = target(json!({"at": [1, 2, 3], "component": "C0", "occurrence": ""}));
        assert_eq!(point.normalized(), target(json!({"at": [1, 2, 3]})));
        // The whole design (mitcad#2010): stored as given, `false` left out.
        let design = target(json!({"design": true}));
        assert_eq!(design.kind(), Ok(CommentTargetKind::Design));
        assert_eq!(
            serde_json::to_value(&design).unwrap(),
            json!({"design": true})
        );
        assert!(TARGET_FORMS.contains("{\"design\": true}"));
    }
}
