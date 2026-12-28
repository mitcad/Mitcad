// SPDX-License-Identifier: MIT
//! Tests of the drafting renderer (mitcad#4737): dashes by the line type
//! scales, point styles, line weights, colours, block references, hatches
//! and texts, the window and the pixel size, and tiles by chunk token.

use std::collections::HashSet;
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use super::*;
use crate::entity::{
    Boundary, Circle, Common, HatchLoop, InfiniteLine, Line, Lineweight, MText, PatternLine, Point,
    Vertex,
};
use crate::store::CHUNK_MAX;
use crate::tables::BlockDef;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn spec(window: Rect, pixel: f64) -> ViewSpec {
    ViewSpec {
        window,
        pixel,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    }
}

fn rect(min: P2, max: P2) -> Rect {
    Rect::new(min, max)
}

fn render(d: &Drafting, s: &ViewSpec) -> ViewTiles {
    render_view(d, &SpaceId::Model, s, &HashSet::new(), &|_| false).unwrap()
}

fn groups(v: &ViewTiles) -> Vec<&PenGroup> {
    v.tiles.iter().flat_map(|t| t.groups.iter()).collect()
}

fn line_count(v: &ViewTiles) -> usize {
    groups(v).iter().map(|g| g.lines.len()).sum()
}

fn dot_count(v: &ViewTiles) -> usize {
    groups(v).iter().map(|g| g.dots.len() / 2).sum()
}

fn layer0(d: &Drafting) -> Handle {
    d.tables.current_layer
}

fn linetype(d: &Drafting, name: &str) -> Handle {
    d.tables.linetypes.by_name(name).unwrap().handle
}

/// A line 254 long with the line type `name` of its own.
fn dashed_line(d: &mut Drafting, name: &str, entity_scale: f64) -> Handle {
    let mut common = Common::on(layer0(d));
    common.linetype = LinetypeRef::Handle(linetype(d, name));
    common.linetype_scale = entity_scale;
    d.add(
        &SpaceId::Model,
        common,
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [254.0, 0.0],
        }),
    )
    .unwrap()
}

fn around_line() -> Rect {
    rect([-10.0, -10.0], [264.0, 10.0])
}

/// `$LTSCALE` and an entity's own scale make the dashes longer: half as
/// many of them at twice the scale. DASHED's period is 19.05.
#[test]
fn line_type_scales_change_the_dashes() {
    let mut d = Drafting::new();
    dashed_line(&mut d, "DASHED", 1.0);
    let one = line_count(&render(&d, &spec(around_line(), 0.01)));
    // 254 / 19.05: 13 whole periods and a dash of the 14th.
    assert_eq!(one, 14);
    Arc::make_mut(&mut d.header).ltscale = 2.0;
    let two = line_count(&render(&d, &spec(around_line(), 0.01)));
    assert_eq!(two, 7);
    // The entity's own scale (what `$CELTSCALE` gives a new one).
    let mut e = Drafting::new();
    dashed_line(&mut e, "DASHED", 0.5);
    assert_eq!(line_count(&render(&e, &spec(around_line(), 0.01))), 27);
}

/// In the model space `$MSLTSCALE` multiplies by the annotation scale; off,
/// it does not.
#[test]
fn msltscale_takes_the_annotation_scale() {
    let mut d = Drafting::new();
    dashed_line(&mut d, "DASHED", 1.0);
    Arc::make_mut(&mut d.header).cannoscale = "1:2".to_string();
    assert_eq!(line_count(&render(&d, &spec(around_line(), 0.01))), 7);
    Arc::make_mut(&mut d.header).msltscale = false;
    assert_eq!(line_count(&render(&d, &spec(around_line(), 0.01))), 14);
}

/// In a model space viewport of scale 1:2 `$PSLTSCALE` keeps the dashes'
/// paper length: twice as long in the model, half as many; off, the
/// model's own.
#[test]
fn psltscale_scales_the_dashes_by_the_viewport() {
    let mut d = Drafting::new();
    dashed_line(&mut d, "DASHED", 1.0);
    let mut s = spec(around_line(), 0.01);
    s.viewport_scale = Some(0.5);
    assert_eq!(line_count(&render(&d, &s)), 7);
    Arc::make_mut(&mut d.header).psltscale = false;
    assert_eq!(line_count(&render(&d, &s)), 14);
}

/// A pattern shorter than two pixels is drawn as one continuous line.
#[test]
fn a_pattern_finer_than_the_screen_is_continuous() {
    let mut d = Drafting::new();
    dashed_line(&mut d, "DASHED", 1.0);
    let v = render(&d, &spec(around_line(), 10.0));
    assert_eq!(line_count(&v), 1);
}

/// CENTER's dots and dashes: a long dash and a short dash a period.
#[test]
fn every_element_of_a_pattern_is_drawn() {
    let mut d = Drafting::new();
    dashed_line(&mut d, "CENTER", 1.0);
    // CENTER's period is 50.8: five periods of two dashes each.
    let v = render(&d, &spec(around_line(), 0.01));
    assert_eq!(line_count(&v), 10);
    assert_eq!(dot_count(&v), 0);
}

fn point(d: &mut Drafting, at: P2) {
    let common = Common::on(layer0(d));
    d.add(
        &SpaceId::Model,
        common,
        EntityKind::Point(Point { at, angle: 0.0 }),
    );
}

/// `$PDMODE`: a dot (0), nothing (1), a plus (2), a cross (3), a tick (4),
/// with a circle (+32) and a square (+64); `$PDSIZE` its size.
#[test]
fn points_follow_pdmode_and_pdsize() {
    let mut d = Drafting::new();
    point(&mut d, [5.0, 5.0]);
    let s = spec(rect([0.0, 0.0], [10.0, 10.0]), 0.01);
    let count = |d: &Drafting| {
        let v = render(d, &s);
        (line_count(&v), dot_count(&v))
    };
    assert_eq!(count(&d), (0, 1));
    for (mode, want) in [
        (1, (0, 0)),
        (2, (2, 0)),
        (3, (2, 0)),
        (4, (1, 0)),
        (34, (3, 0)),
        (66, (3, 0)),
        (98, (4, 0)),
        (33, (1, 0)),
    ] {
        Arc::make_mut(&mut d.header).pdmode = mode;
        assert_eq!(count(&d), want, "PDMODE {mode}");
    }
    // An absolute size: the plus's arms are 2 long each way.
    {
        let h = Arc::make_mut(&mut d.header);
        h.pdmode = 2;
        h.pdsize = 4.0;
    }
    let v = render(&d, &s);
    let first = &groups(&v)[0].lines[0];
    assert!(near(first[0], 3.0) && near(first[2], 7.0), "{first:?}");
    // 5 % of the view's height without one: 0.5 here.
    Arc::make_mut(&mut d.header).pdsize = 0.0;
    let v = render(&d, &s);
    let first = &groups(&v)[0].lines[0];
    assert!(near(first[0], 4.75), "{first:?}");
}

/// Line weights are given only when `$LWDISPLAY` is on: the entity's, its
/// layer's, the default 0.25.
#[test]
fn line_weights_show_with_lwdisplay() {
    let mut d = Drafting::new();
    let mut common = Common::on(layer0(&d));
    common.lineweight = Lineweight::Hundredths(50);
    d.add(
        &SpaceId::Model,
        common,
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0],
        }),
    );
    let s = spec(rect([-1.0, -1.0], [11.0, 1.0]), 0.01);
    assert_eq!(groups(&render(&d, &s))[0].weight, None);
    Arc::make_mut(&mut d.header).lwdisplay = true;
    assert_eq!(groups(&render(&d, &s))[0].weight, Some(0.5));
    // By layer: layer 0's default.
    d.model.modify(d.model.handles()[0], |e| {
        e.common.lineweight = Lineweight::ByLayer
    });
    assert_eq!(groups(&render(&d, &s))[0].weight, Some(0.25));
}

/// Colours by layer resolve to the layer's; 7 is the view's ink; a frozen
/// or off layer draws nothing.
#[test]
fn colours_and_layers_resolve() {
    let mut d = Drafting::new();
    let layer = layer0(&d);
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        EntityKind::Circle(Circle {
            center: [0.0, 0.0],
            radius: 5.0,
        }),
    );
    let s = spec(rect([-10.0, -10.0], [10.0, 10.0]), 0.01);
    assert_eq!(groups(&render(&d, &s))[0].color, None);
    Arc::make_mut(&mut d.tables)
        .layers
        .get_mut(layer)
        .unwrap()
        .color = Color::Index(1);
    assert_eq!(groups(&render(&d, &s))[0].color.as_deref(), Some("#ff0000"));
    d.model.modify(d.model.handles()[0], |e| {
        e.common.color = Color::Rgb([1, 2, 3])
    });
    assert_eq!(groups(&render(&d, &s))[0].color.as_deref(), Some("#010203"));
    // A viewport's frozen layer, and the layer frozen.
    let mut frozen = s.clone();
    frozen.frozen_layers = vec![layer];
    assert!(groups(&render(&d, &frozen)).is_empty());
    Arc::make_mut(&mut d.tables)
        .layers
        .get_mut(layer)
        .unwrap()
        .off = true;
    assert!(groups(&render(&d, &s)).is_empty());
}

/// A circle is drawn within half a pixel: its points on it, and the
/// middles of its chords, the farthest inside, no farther off it.
#[test]
fn a_circle_is_drawn_within_half_a_pixel() {
    let mut d = Drafting::new();
    let layer = layer0(&d);
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        EntityKind::Circle(Circle {
            center: [0.0, 0.0],
            radius: 5.0,
        }),
    );
    let v = render(&d, &spec(rect([-10.0, -10.0], [10.0, 10.0]), 0.01));
    assert_eq!(line_count(&v), 1);
    let ring = groups(&v)[0].lines[0].as_chunks::<2>().0.to_vec();
    assert!(near(dist(ring[0], ring[ring.len() - 1]), 0.0), "closed");
    for p in &ring {
        assert!(near(p[0].hypot(p[1]), 5.0));
    }
    for w in ring.windows(2) {
        let middle = lerp(w[0], w[1], 0.5);
        let from_center = middle[0].hypot(middle[1]);
        assert!(from_center >= 5.0 - 0.005 - 1e-6, "{from_center}");
    }
}

#[test]
fn indexed_colours_have_their_rgb() {
    assert_eq!(indexed_rgb(1), Some([255, 0, 0]));
    assert_eq!(indexed_rgb(5), Some([0, 0, 255]));
    assert_eq!(indexed_rgb(7), None);
    assert_eq!(indexed_rgb(10), Some([255, 0, 0]));
    assert_eq!(indexed_rgb(250), Some([51, 51, 51]));
    for i in 1..=255u8 {
        // Every one but 7 has its own.
        assert_eq!(indexed_rgb(i).is_none(), i == 7, "{i}");
    }
}

/// A locked layer's entities are drawn at half their opacity, and a
/// block's through a reference on a locked layer too; locking a layer
/// changes the style key, so that tiles held are drawn again, and so does
/// `$LTSCALE`.
#[test]
fn a_locked_layers_entities_are_faded() {
    let mut d = Drafting::new();
    let layer = layer0(&d);
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [5.0, 0.0],
        }),
    );
    let s = spec(rect([-10.0, -10.0], [10.0, 10.0]), 0.01);
    assert_eq!(groups(&render(&d, &s))[0].alpha, None);
    let unlocked = style_key(&d);
    Arc::make_mut(&mut d.tables)
        .layers
        .get_mut(layer)
        .unwrap()
        .locked = true;
    let locked = style_key(&d);
    assert_ne!(locked, unlocked);
    Arc::make_mut(&mut d.header).ltscale = 3.0;
    assert_ne!(style_key(&d), locked);
    assert_eq!(groups(&render(&d, &s))[0].alpha, Some(128));
    // Its own transparency faded by half again.
    d.model.modify(d.model.handles()[0], |e| {
        e.common.transparency = Transparency::Alpha(100)
    });
    assert_eq!(groups(&render(&d, &s))[0].alpha, Some(50));

    // A block's line on an unlocked layer of its own, drawn through a
    // reference on the locked layer 0: faded; the same line drawn by
    // itself on that layer: not.
    let mut d = Drafting::new();
    let layer = layer0(&d);
    let mut walls_layer = d.tables.layers.get(layer).unwrap().clone();
    walls_layer.handle = d.next_handle();
    walls_layer.name = "Walls".to_string();
    let walls = walls_layer.handle;
    Arc::make_mut(&mut d.tables).layers.insert(walls_layer);
    let block = d.next_handle();
    let mut def = BlockDef::new(block, "B", [0.0, 0.0]);
    def.entities.push(Entity::new(
        d.next_handle(),
        Common::on(walls),
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [5.0, 0.0],
        }),
    ));
    Arc::make_mut(&mut d.tables).blocks.insert(def);
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        EntityKind::Insert(Insert {
            block,
            at: [0.0, 0.0],
            scale: [1.0, 1.0],
            rotation: 0.0,
            columns: 1,
            rows: 1,
            column_spacing: 0.0,
            row_spacing: 0.0,
            attributes: Vec::new(),
            extent: None,
        }),
    );
    d.add(
        &SpaceId::Model,
        Common::on(walls),
        EntityKind::Line(Line {
            start: [0.0, 5.0],
            end: [5.0, 5.0],
        }),
    );
    Arc::make_mut(&mut d.tables)
        .layers
        .get_mut(layer)
        .unwrap()
        .locked = true;
    let v = render(&d, &s);
    let mut alphas: Vec<Option<u8>> = groups(&v).iter().map(|g| g.alpha).collect();
    alphas.sort();
    assert_eq!(alphas, [None, Some(128)]);
}

/// Lines `count` apart on a grid of `side` columns, 1 long each.
fn grid(d: &mut Drafting, count: usize, side: usize, step: f64) {
    let layer = layer0(d);
    for i in 0..count {
        let x = (i % side) as f64 * step;
        let y = (i / side) as f64 * step;
        d.add(
            &SpaceId::Model,
            Common::on(layer),
            EntityKind::Line(Line {
                start: [x, y],
                end: [x + 1.0, y],
            }),
        );
    }
}

/// A window shows what it covers, through the index: the other entities
/// are not drawn.
#[test]
fn a_window_draws_only_what_it_covers() {
    let mut d = Drafting::new();
    grid(&mut d, 10_000, 100, 10.0);
    let v = render(&d, &spec(rect([-1.0, -1.0], [25.0, 25.0]), 0.01));
    // Three rows of three.
    assert_eq!(v.shown, 9);
    assert_eq!(line_count(&v), 9);
    let drawn: usize = v.tiles.iter().map(|t| t.entities).sum();
    assert_eq!(drawn, 9);
    assert_eq!(v.extents, Some(rect([0.0, 0.0], [991.0, 990.0])));
}

/// Entities smaller than a pixel are left out and counted.
#[test]
fn entities_smaller_than_a_pixel_are_culled() {
    let mut d = Drafting::new();
    grid(&mut d, 100, 10, 10.0);
    let v = render(&d, &spec(rect([-1.0, -1.0], [100.0, 100.0]), 5.0));
    assert_eq!(v.shown, 0);
    assert_eq!(v.culled, 100);
}

/// An edit brings back only the tile of the chunk it changed: the asker
/// holds the others by token.
#[test]
fn an_edit_returns_only_its_chunks_tile() {
    let mut d = Drafting::new();
    grid(&mut d, 3 * CHUNK_MAX, 100, 10.0);
    let s = spec(rect([-1.0, -1.0], [1001.0, 1001.0]), 0.01);
    let first = render(&d, &s);
    assert!(first.chunks.len() >= 3);
    assert_eq!(first.tiles.len(), first.chunks.len());
    let known: HashSet<ChunkToken> = d.model.chunk_tokens().into_iter().collect();
    let again = render_view(&d, &SpaceId::Model, &s, &known, &|_| false).unwrap();
    assert!(again.tiles.is_empty());
    assert_eq!(again.chunks, first.chunks);
    // Move one line.
    let h = d.model.handles()[5];
    d.model.modify(h, |e| {
        if let EntityKind::Line(l) = &mut e.kind {
            l.end[1] += 0.5;
        }
    });
    let edited = render_view(&d, &SpaceId::Model, &s, &known, &|_| false).unwrap();
    assert_eq!(edited.tiles.len(), 1);
    assert_eq!(edited.chunks.len(), first.chunks.len());
    assert!(!first.chunks.contains(&edited.tiles[0].token));
    // The style key stays with the edit, changes with the header.
    assert_eq!(edited.style, first.style);
    Arc::make_mut(&mut d.header).ltscale = 3.0;
    assert_ne!(style_key(&d).to_string(), first.style);
}

/// A hundred thousand lines: a view of all of them at a screen's pixel
/// size draws each (no pixel culls a line 1 long at 0.5), and a zoomed in
/// one only its window's.
#[test]
fn a_hundred_thousand_lines() {
    let mut d = Drafting::new();
    grid(&mut d, 100_000, 400, 2.5);
    let all = render(&d, &spec(rect([-1.0, -1.0], [1001.0, 626.0]), 0.5));
    assert_eq!(all.shown, 100_000);
    assert_eq!(line_count(&all), 100_000);
    let zoomed = render(&d, &spec(rect([0.0, 0.0], [10.0, 10.0]), 0.01));
    assert!(zoomed.shown < 50, "{}", zoomed.shown);
}

/// A block reference draws its block's entities moved, scaled and turned,
/// its by-block colour from the reference, an array of copies.
#[test]
fn block_references_draw_their_blocks() {
    let mut d = Drafting::new();
    let layer = layer0(&d);
    let block = d.next_handle();
    let line = d.next_handle();
    let mut def = BlockDef::new(block, "B", [1.0, 0.0]);
    let mut common = Common::on(layer);
    common.color = Color::ByBlock;
    def.entities.push(Entity::new(
        line,
        common,
        EntityKind::Line(Line {
            start: [1.0, 0.0],
            end: [2.0, 0.0],
        }),
    ));
    Arc::make_mut(&mut d.tables).blocks.insert(def);
    let mut reference = Common::on(layer);
    reference.color = Color::Index(3);
    d.add(
        &SpaceId::Model,
        reference,
        EntityKind::Insert(Insert {
            block,
            at: [10.0, 10.0],
            scale: [2.0, 2.0],
            rotation: FRAC_PI_2,
            columns: 1,
            rows: 2,
            column_spacing: 0.0,
            row_spacing: 5.0,
            attributes: Vec::new(),
            extent: None,
        }),
    );
    let v = render(&d, &spec(rect([-20.0, -20.0], [40.0, 40.0]), 0.01));
    let g = groups(&v);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].color.as_deref(), Some("#00ff00"));
    assert_eq!(g[0].lines.len(), 2);
    // The base point at the insertion point, the line 2 long up the y
    // axis (turned a quarter); the second row 5 along the turned y: -x.
    let l = &g[0].lines[0];
    assert!(near(l[0], 10.0) && near(l[1], 10.0), "{l:?}");
    assert!(near(l[2], 10.0) && near(l[3], 12.0), "{l:?}");
    let l = &g[0].lines[1];
    assert!(near(l[0], 5.0) && near(l[1], 10.0), "{l:?}");
}

/// A construction line is drawn across the window.
#[test]
fn construction_lines_cross_the_window() {
    let mut d = Drafting::new();
    let layer = layer0(&d);
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        EntityKind::XLine(InfiniteLine {
            base: [0.0, 0.0],
            direction: [1.0, 1.0],
        }),
    );
    let v = render(&d, &spec(rect([-5.0, -10.0], [5.0, 10.0]), 0.01));
    let l = &groups(&v)[0].lines[0];
    assert!(near(l[0], -5.0) && near(l[1], -5.0), "{l:?}");
    assert!(near(l[2], 5.0) && near(l[3], 5.0), "{l:?}");
}

fn square_loop() -> HatchLoop {
    HatchLoop {
        flags: 1,
        boundary: Boundary::Polyline {
            vertices: vec![
                Vertex::at([0.0, 0.0]),
                Vertex::at([10.0, 0.0]),
                Vertex::at([10.0, 10.0]),
                Vertex::at([0.0, 10.0]),
            ],
            closed: true,
        },
        sources: Vec::new(),
    }
}

fn hatch(solid: bool, spacing: f64) -> EntityKind {
    EntityKind::Hatch(Hatch {
        pattern: if solid { "SOLID" } else { "ANSI31" }.to_string(),
        solid,
        associative: false,
        style: 0,
        pattern_type: 1,
        angle: 0.0,
        scale: 1.0,
        double: false,
        loops: vec![square_loop()],
        pattern_lines: if solid {
            Vec::new()
        } else {
            vec![PatternLine {
                angle: 0.0,
                base: [0.0, 0.5],
                offset: [0.0, spacing],
                dashes: Vec::new(),
            }]
        },
        seeds: Vec::new(),
        gradient: None,
    })
}

/// A solid hatch is a fill; a pattern its lines cut to the boundary, or a
/// fill when they are denser than the screen.
#[test]
fn hatches_fill_or_draw_their_pattern() {
    let mut d = Drafting::new();
    let layer = layer0(&d);
    d.add(&SpaceId::Model, Common::on(layer), hatch(true, 0.0));
    let s = spec(rect([-1.0, -1.0], [11.0, 11.0]), 0.01);
    let v = render(&d, &s);
    assert_eq!(groups(&v)[0].fills.len(), 1);
    let mut d = Drafting::new();
    d.add(&SpaceId::Model, Common::on(layer), hatch(false, 1.0));
    let v = render(&d, &s);
    let g = groups(&v);
    // Lines at y = 0.5, 1.5, … 9.5, each from x = 0 to 10.
    assert_eq!(g[0].lines.len(), 10);
    for l in &g[0].lines {
        assert!(
            near(l[0].min(l[2]), 0.0) && near(l[0].max(l[2]), 10.0),
            "{l:?}"
        );
    }
    // Ten lines in a pixel: filled.
    let v = render(&d, &spec(rect([-1.0, -1.0], [11.0, 11.0]), 2.0));
    assert_eq!(groups(&v)[0].fills.len(), 1);
}

/// A polyline in the line type DASHED (12.7 drawn, 6.35 left out) whose
/// pattern runs on over its vertices, or not.
fn dashed_polyline(vertices: Vec<Vertex>, closed: bool, linetype_gen: bool) -> Drafting {
    let mut d = Drafting::new();
    let mut common = Common::on(layer0(&d));
    common.linetype = LinetypeRef::Handle(linetype(&d, "DASHED"));
    let mut p = Polyline::new(vertices, closed);
    p.linetype_gen = linetype_gen;
    d.add(&SpaceId::Model, common, EntityKind::Polyline(p));
    d
}

/// A dashed polyline of segments shorter than a dash (mitcad#6468): with
/// its pattern running on over the vertices it has the dashes of a line as
/// long, without it each segment starts a dash of its own.
#[test]
fn a_polylines_pattern_runs_on_over_its_vertices() {
    let points: Vec<Vertex> = (0..=100).map(|i| Vertex::at([f64::from(i), 0.0])).collect();
    let s = spec(rect([-10.0, -60.0], [110.0, 60.0]), 0.01);
    let v = render(&dashed_polyline(points.clone(), false, true), &s);
    let lines: Vec<Vec<f64>> = groups(&v).iter().flat_map(|g| g.lines.clone()).collect();
    assert_eq!(lines.len(), 6, "{lines:?}");
    for (k, l) in lines.iter().enumerate() {
        let start = 19.05 * k as f64;
        let end = (start + 12.7).min(100.0);
        assert!(near(l[0], start) && near(l[l.len() - 2], end), "{l:?}");
    }
    let v = render(&dashed_polyline(points, false, false), &s);
    assert_eq!(line_count(&v), 100);
}

/// A dash goes round a corner, along an arc the way the polyline runs, and
/// round a closed polyline's last segment (mitcad#6468).
#[test]
fn a_dash_goes_round_a_corner_and_along_an_arc() {
    let s = spec(rect([-60.0, -60.0], [60.0, 60.0]), 0.001);
    let drawn = |vertices: Vec<Vertex>, closed: bool| -> Vec<Vec<P2>> {
        let v = render(&dashed_polyline(vertices, closed, true), &s);
        groups(&v)
            .iter()
            .flat_map(|g| &g.lines)
            .map(|l| l.as_chunks::<2>().0.to_vec())
            .collect()
    };
    let corner = vec![
        Vertex::at([0.0, 0.0]),
        Vertex::at([10.0, 0.0]),
        Vertex::at([10.0, 10.0]),
    ];
    let lines = drawn(corner, false);
    // One bent dash, 2.7 up the second segment, and the start of the next.
    assert_eq!(lines.len(), 2, "{lines:?}");
    let [a, b, c] = lines[0].as_slice() else {
        panic!("{:?}", lines[0]);
    };
    assert!(dist(*a, [0.0, 0.0]) < 1e-6 && dist(*b, [10.0, 0.0]) < 1e-6);
    assert!(dist(*c, [10.0, 2.7]) < 1e-6, "{c:?}");
    // A clockwise half circle of radius 10 after 10 of line: its curve runs
    // the other way, the pattern does not. The dash ends 2.7 along it.
    let mut arc = Vertex::at([10.0, 0.0]);
    arc.bulge = -1.0;
    let lines = drawn(
        vec![Vertex::at([0.0, 0.0]), arc, Vertex::at([30.0, 0.0])],
        false,
    );
    let end = *lines[0].last().unwrap();
    let turned: f64 = 0.27;
    let expected = [20.0 - 10.0 * turned.cos(), 10.0 * turned.sin()];
    assert!(dist(end, expected) < 0.01, "{end:?} {expected:?}");
    // A square of side 10: 40 round, its third dash on the side that closes
    // it, ending at the start.
    let square = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    let lines = drawn(square.iter().map(|p| Vertex::at(*p)).collect(), true);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(dist(lines[2][0], [0.0, 1.9]) < 1e-6, "{lines:?}");
    assert!(dist(*lines[2].last().unwrap(), [0.0, 0.0]) < 1e-6);
}

/// A drawing of one cubic spline with these control points, its knots one
/// apart and clamped at its ends, and the spline as a curve.
fn cubic(control: Vec<P2>) -> (Drafting, Curve2) {
    let spans = control.len() - 3;
    let mut knots = vec![0.0; 3];
    knots.extend((0..=spans).map(|k| k as f64));
    knots.extend([spans as f64; 3]);
    let curve = crate::outline::spline_curve(3, &knots, &control, &[]).unwrap();
    let mut d = Drafting::new();
    let common = Common::on(layer0(&d));
    let spline = crate::entity::Spline {
        degree: 3,
        knots,
        control,
        ..Default::default()
    };
    d.add(&SpaceId::Model, common, EntityKind::Spline(spline));
    (d, curve)
}

/// The points a view draws its one curve with.
fn drawn_points(d: &Drafting, s: &ViewSpec) -> Vec<P2> {
    let v = render(d, s);
    let g = groups(&v);
    assert_eq!((g.len(), g[0].lines.len()), (1, 1));
    g[0].lines[0].as_chunks::<2>().0.to_vec()
}

/// How far a line of points lies from the part of a curve in `window` at
/// most, looked at `looks` places along it.
fn farthest(curve: &Curve2, points: &[P2], window: &Rect, looks: usize) -> f64 {
    let (t0, t1) = curve.domain();
    let to_chord = |p: P2, a: P2, b: P2| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let len2 = d[0] * d[0] + d[1] * d[1];
        let along = (p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1];
        let t = if len2 > 0.0 {
            (along / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        dist(p, lerp(a, b, t))
    };
    let seen: Vec<P2> = (0..=looks)
        .map(|k| curve.point(t0 + (t1 - t0) * k as f64 / looks as f64))
        .filter(|p| window.contains(*p))
        .collect();
    assert!(seen.len() > 10, "the window shows the curve");
    seen.into_iter()
        .map(|p| {
            points
                .windows(2)
                .map(|w| to_chord(p, w[0], w[1]))
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

/// A spline zoomed in is drawn as smooth as zoomed out: within a pixel of
/// its curve at every zoom (mitcad#6468).
#[test]
fn a_spline_is_divided_by_the_zoom() {
    let (d, curve) = cubic(vec![[0.0, 0.0], [0.0, 100.0], [100.0, 100.0], [100.0, 0.0]]);
    let mut counts = Vec::new();
    // Round the curve's top, from the whole of it to a hundredth.
    for half in [60.0, 5.0, 0.5] {
        let window = Rect::around([50.0, 75.0], half);
        let pixel = half / 500.0;
        let points = drawn_points(&d, &spec(window, pixel));
        let off = farthest(&curve, &points, &window, 4000);
        assert!(off <= pixel, "{off} at a pixel of {pixel}");
        assert!(dist(points[0], [0.0, 0.0]) < 1e-9);
        assert!(dist(*points.last().unwrap(), [100.0, 0.0]) < 1e-9);
        counts.push(points.len());
    }
    assert!(counts[0] < counts[1] && counts[1] < counts[2], "{counts:?}");
}

/// A spline of 300 knot spans (mitcad#6468), which had one chord a span:
/// round where the view shows a few of them, the others a chord each; and
/// far zoomed out drawn with fewer points than it has spans.
#[test]
fn a_long_spline_is_round_and_costs_what_is_seen() {
    let control = (0..303)
        .map(|i| [10.0 * f64::from(i), if i % 2 == 0 { 30.0 } else { -30.0 }])
        .collect();
    let (d, curve) = cubic(control);
    let window = Rect::around([1500.0, 0.0], 15.0);
    let points = drawn_points(&d, &spec(window, 0.05));
    let off = farthest(&curve, &points, &window, 20_000);
    assert!(off <= 0.05, "{off}");
    assert!(points.len() < 1000, "{} points", points.len());
    let whole = rect([0.0, -1500.0], [3000.0, 1500.0]);
    let points = drawn_points(&d, &spec(whole, 100.0));
    assert!(points.len() < 200, "{} points", points.len());
}

/// A hatch 10,000 by 10,000 with a line every unit, its pattern `dashes`.
fn site(dashes: Vec<f64>) -> Drafting {
    let mut kind = hatch(false, 1.0);
    if let EntityKind::Hatch(h) = &mut kind {
        h.pattern_lines[0].dashes = dashes;
        h.loops[0].boundary = Boundary::Polyline {
            vertices: vec![
                Vertex::at([0.0, 0.0]),
                Vertex::at([10_000.0, 0.0]),
                Vertex::at([10_000.0, 10_000.0]),
                Vertex::at([0.0, 10_000.0]),
            ],
            closed: true,
        };
    }
    let mut d = Drafting::new();
    let common = Common::on(layer0(&d));
    d.add(&SpaceId::Model, common, kind);
    d
}

/// A large hatch of more lines than are drawn at once shows the window's
/// few when zoomed in, cut to it, and is filled only where its lines lie
/// closer than the screen shows (mitcad#6468).
#[test]
fn a_large_hatch_draws_the_windows_lines() {
    let d = site(Vec::new());
    let v = render(&d, &spec(rect([5000.0, 5000.0], [5010.0, 5010.0]), 0.01));
    let g = groups(&v);
    assert!(g[0].fills.is_empty(), "not solid");
    // The lines at y = 5000.5, 5001.5, … 5009.5 and those of the margin
    // round the window, each a little longer than the window.
    let lines = &g[0].lines;
    assert!((10..=14).contains(&lines.len()), "{} lines", lines.len());
    for i in 0..10 {
        let y = 5000.5 + f64::from(i);
        assert!(lines.iter().any(|l| near(l[1], y)), "no line at {y}");
    }
    for l in lines {
        assert!(near(l[1], l[3]) && near((l[1] - 0.5).fract(), 0.0), "{l:?}");
        let (a, b) = (l[0].min(l[2]), l[0].max(l[2]));
        assert!(a <= 5000.0 && b >= 5010.0 && b - a < 15.0, "{l:?}");
    }
    // At the hatch's corner its boundary cuts them as before.
    let v = render(&d, &spec(rect([-5.0, -5.0], [5.0, 5.0]), 0.01));
    for l in &groups(&v)[0].lines {
        assert!(near(l[0].min(l[2]), 0.0) && l[1] > 0.0, "{l:?}");
    }
    // The whole of it on a screen: its lines lie closer than the pixels.
    let v = render(&d, &spec(rect([0.0, 0.0], [10_000.0, 10_000.0]), 10.0));
    let g = groups(&v);
    assert_eq!((g[0].fills.len(), g[0].lines.len()), (1, 0));
}

/// The dashes of a large hatch zoomed in are the window's, where the
/// pattern from the hatch's own base has them (mitcad#6468).
#[test]
fn a_large_hatchs_dashes_keep_their_places_in_the_window() {
    let d = site(vec![3.0, -1.0]);
    let v = render(&d, &spec(rect([5003.0, 5000.0], [5023.0, 5010.0]), 0.01));
    let g = groups(&v);
    assert!(g[0].fills.is_empty(), "not solid");
    let lines = &g[0].lines;
    // At most 14 lines of 7 dashes, not 2,500 dashes a line.
    assert!(lines.len() <= 98, "{} dashes", lines.len());
    let row: Vec<(f64, f64)> = lines
        .iter()
        .filter(|l| near(l[1], 5004.5))
        .map(|l| (l[0].min(l[2]), l[0].max(l[2])))
        .collect();
    // From x = 0: 3 drawn, 1 left out.
    for k in 0..4 {
        let start = 5004.0 + 4.0 * f64::from(k);
        assert!(
            row.iter()
                .any(|(a, b)| near(*a, start) && near(*b, start + 3.0)),
            "no dash from {start}: {row:?}"
        );
    }
    // The dash the margin's side cuts goes on to its own end.
    assert!(
        row.iter().any(|(a, b)| *a > 5001.0 && near(*b, 5003.0)),
        "{row:?}"
    );
}

/// Texts are runs from their baseline's start, as wide as their boxes.
#[test]
fn texts_are_runs() {
    let mut d = Drafting::new();
    let layer = layer0(&d);
    let style = d.tables.current_text_style;
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        EntityKind::Text(Text {
            at: [1.0, 2.0],
            align_at: None,
            height: 2.0,
            text: "AB".to_string(),
            rotation: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            style,
            halign: 0,
            valign: 0,
            flags: 0,
        }),
    );
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        EntityKind::MText(MText {
            at: [0.0, 20.0],
            height: 1.0,
            width: 0.0,
            attachment: 1,
            rotation: 0.0,
            style,
            text: "one\\Ptwo".to_string(),
            line_spacing: 1.0,
            ..Default::default()
        }),
    );
    let v = render(&d, &spec(rect([-5.0, -5.0], [30.0, 30.0]), 0.01));
    let texts: Vec<&TextRun> = groups(&v).iter().flat_map(|g| g.texts.iter()).collect();
    assert_eq!(texts.len(), 3);
    let ab = texts.iter().find(|t| t.text == "AB").unwrap();
    assert!(near(ab.at[0], 1.0) && near(ab.at[1], 2.0));
    // As wide as the sheets' font writes it (mitcad#4744).
    let width = crate::text::fonts::text_width("AB", 2.0);
    assert!(near(ab.height, 2.0) && near(ab.width, width));
    // The first line's baseline a height under the top, the second 5/3 of
    // a height under it.
    let one = texts.iter().find(|t| t.text == "one").unwrap();
    let two = texts.iter().find(|t| t.text == "two").unwrap();
    assert!(near(one.at[1], 19.0), "{one:?}");
    assert!(near(two.at[1], 19.0 - 5.0 / 3.0), "{two:?}");
}

/// A skipped entity (a sheet's own item) is not drawn.
#[test]
fn skipped_entities_are_not_drawn() {
    let mut d = Drafting::new();
    grid(&mut d, 4, 2, 10.0);
    let skip = d.model.handles()[0];
    let v = render_view(
        &d,
        &SpaceId::Model,
        &spec(rect([-1.0, -1.0], [20.0, 20.0]), 0.01),
        &HashSet::new(),
        &|e| e.handle == skip,
    )
    .unwrap();
    assert_eq!(line_count(&v), 3);
}
