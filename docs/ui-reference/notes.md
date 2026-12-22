# Annotations and comments

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

### Annotations

| Term | What it is | In the code |
|---|---|---|
| **Annotation** | A dimension, a leader note, a datum label or a feature control frame kept in the design and drawn in the view in its plane; listed in the Annotations window. The kept measurements of Measure are annotations: user-facing text no longer calls them *measurement objects*. | `Annotation` (`core/model/src/document/annotations.rs`; `Measurement` is its old name), `AnnotationsWindow` |
| **Dimension** | An annotation that shows a measured value: a distance, an angle, an offset, an axis or center distance, a radius or a diameter, with its prefix, decimals, own text and tolerance. Not a sketch dimension, which drives a sketch; this one only measures. | `MeasureKind` other than the leaders (`Note`, `Datum`, `Frame`) |
| **Leader note** | An annotation of text on an arrow to a face, edge or vertex, or to a sketch's curve or point, construction geometry too (mitcad#5780), which it stays on as the sketch solves. Short: **note**. UI: added by *Add Annotation…* (the Make tabs' Annotate group, *Add* under its icon (mitcad#5919; *Annotate*, the group's name, before), and an open sketch's context menu on one curve or point; the undo step *Add Annotation*); *Note* in the Annotations window's Kind and as a search word. | `MeasureKind::Note`, `MeasurePick::sketch` |
| **Annotation group** | A name annotations share (`Manufacturing`), to show or hide them at once and to take one group into a snapshot. Not a timeline group. Short in the Annotations window: **group**. | `Annotation::group` |
| **Tolerance** | A dimension's permitted deviation: symmetric (±), deviations, limits (written as the largest and smallest size) or an ISO 286 **fit code** (`H7`, `g6`). | `Tolerance`, `iso286.rs` |
| **Datum label** | A letter (A, B, C …; never I, O or Q) in a square on a leader ending in a filled triangle on a planar face, an edge, a round face's axis or a construction plane or axis (ISO 5459): the datum feature frames refer to. Not a construction plane, axis or point. | `MeasureKind::Datum`, `Annotation::letter` |
| **Feature control frame** | A geometric tolerance (ISO 1101) in a row of cells: the characteristic's symbol (flatness ⏥, perpendicularity ⟂, position ⌖ …), the tolerance zone's width with Ø and Ⓜ or Ⓛ where they apply, and the datum letters in order; on a leader to a face or edge, or under a dimension. Short: **frame**. | `MeasureKind::Frame`, `GeometricTolerance`, `Characteristic` |
| **Material note** | A note on a body whose text is the body's material, written from the design so that it follows a change of the material (mitcad#1049). UI: *Material Note* (the Make tabs' Annotate group); *Material* in the Annotations window's Kind. | `MeasureKind::Material` |
| **Process note** | A note on a body whose text is its printer and process profiles and the print values set on the body, its occurrence or its component (`Printer: Bench / Process: Standard / Walls: 5`), written from the design (mitcad#1049). UI: *Process Note*; *Process note* in the Annotations window's Kind. | `MeasureKind::ProcessNote` |

### Comments

| Term | What it is | In the code |
|---|---|---|
| **Comment** | A note pinned to a feature, a body, a face, an edge, a vertex, a sketch's curve, point, constraint or dimension, a parameter or a free point, that tells an AI agent (or a colleague) what to change there: "make this hole an M6 thread". Numbered `C1`, `C2` …, shown as a numbered pin in the view and listed in the **Comments** panel. Not an *annotation* (a dimension or note of the design itself) and not a parameter's *comment* field. UI: *Comments*, *Add Comment*; in commands and the model `comment` (`add_comment`). | `Comment`, `CommentTarget` (`core/model/src/document/comments.rs`), `api/comments.rs` |
| **Open**, **Addressed**, **Resolved** | A comment's status: waiting for the work; done by the agent (or the user), with a **resolution** that says what was done; accepted by the user. **Reopen** makes it open again, with a reply that says why. | `CommentStatus` |
| **Orphaned** | A comment whose target is no longer found (a feature removed the face, the feature was deleted): it stays at its last known place until its target is found again or it is **retargeted**. A flag, not a status. | `Comment::orphaned`, `retarget_comment` |
| **Reply** | A message under a comment, by the user or an agent. | `CommentReply`, `reply_comment` |
| **Edit** (a comment or a reply) | Correcting a comment or a reply after it was written (mitcad#3549): its text, single images removed and new ones attached, in one undo step; its author, time, target, status and resolution stay. UI: the Comments panel's *Edit…*, the composer titled *Edit Comment 3* or *Edit Reply 2 to Comment 3* with a row per image and its own *Remove Image*, and *Remove Image* in the image viewer. Not *Retarget*, which pins it elsewhere. | `edit_comment`, `Document::edit_comment_entry` |
