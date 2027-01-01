// SPDX-License-Identifier: MIT
//! Drawings, 2D drafting, annotations, cut sheets, symbols and the Notebook: a part of the api (`parts.rs`).

use crate::dispatch::CommandFamily;
use crate::*;

/// The queries answered here.
macro_rules! drawing_queries {
    () => {
        Query::PartsList { .. }
            | Query::Measurements { .. }
            | Query::Annotations { .. }
            | Query::GeometricCharacteristics { .. }
            | Query::NextDatumLetter { .. }
            | Query::Drawings { .. }
            | Query::Drawing { .. }
            | Query::DrawingPick { .. }
            | Query::DrawingTemplates { .. }
            | Query::CutSheet { .. }
            | Query::AnnotationTextHeight { .. }
            | Query::DrawingSnap { .. }
            | Query::DrawingCorners { .. }
            | Query::ExplodeViews { .. }
            | Query::ExplodeView { .. }
            | Query::DrawingBook { .. }
            | Query::DrawingBookSheets { .. }
            | Query::CutSheetCutting { .. }
            | Query::DrawingHatch { .. }
            | Query::CopyDrawingItems { .. }
            | Query::LinkedDrawingViews { .. }
            | Query::DrawingShadingCheck { .. }
            | Query::DraftingPick { .. }
            | Query::DraftingWindow { .. }
            | Query::DraftingCommands { .. }
            | Query::DraftingSnap { .. }
            | Query::DraftingLayers { .. }
            | Query::DraftingProperties { .. }
            | Query::DraftingView { .. }
            | Query::DraftingSelection { .. }
            | Query::DraftingTextStyles { .. }
            | Query::DraftingBlocks { .. }
            | Query::DraftingCopy { .. }
            | Query::DraftingScales { .. }
            | Query::DraftingFonts { .. }
            | Query::DraftingPlotSetup { .. }
            | Query::DraftingDimStyles { .. }
            | Query::DraftingConstraints { .. }
            | Query::DraftingClipOutline { .. }
            | Query::DraftingXrefs { .. }
            | Query::DraftingDynamicBlocks { .. }
            | Query::DraftingPurgeable { .. }
            | Query::DraftingImages { .. }
            | Query::DraftingPdfConversion { .. }
            | Query::DraftingMTextFormat { .. }
            | Query::DraftingMTextCodes { .. }
            | Query::DraftingXrefFile { .. }
            | Query::DraftingNamedViews { .. }
            | Query::DraftingPreview { .. }
            | Query::DraftingViewportFit { .. }
            | Query::DraftingExtents { .. }
            | Query::DraftingFileBlocks { .. }
            | Query::DrawingViewPreview { .. }
            | Query::Notebook { .. }
            | Query::NotebookPage { .. }
            | Query::LinkItems { .. }
            | Query::NotebookSearch { .. }
            | Query::NotebookFile { .. }
            | Query::NotebookPieces { .. }
            | Query::LinkedNotebook { .. }
            | Query::SheetSourceInfo { .. }
            | Query::DrawingSketch { .. }
            | Query::DrawingLinks { .. }
            | Query::DraftingViewportSnap { .. }
            | Query::DrawingLinkDistance { .. }
            | Query::DrawingCenterMark { .. }
            | Query::DraftingQuickSelectChoices { .. }
            | Query::OrderList { .. }
            | Query::DrawingBodyAt { .. }
            | Query::Symbols { .. }
            | Query::SymbolPicture { .. }
            | Query::SymbolSelection { .. }
            | Query::SymbolOrigin { .. }
            | Query::SymbolImport { .. }
            | Query::DrawingSheetAfter { .. }
            | Query::DraftingViewportCurve { .. }
            | Query::ExportOnSave { .. }
            | Query::DetectSheetParts { .. }
            | Query::SawPlan { .. }
            | Query::SawPlanParts { .. }
    };
}
pub(crate) use drawing_queries;

pub(super) fn answer<K: Kernel>(doc: &Document<K>, query: Query) -> Result<Value, ApiError> {
    Ok(match query {
        Query::PartsList {
            properties,
            group_identical,
            kind,
            bom_structure,
            view,
            welds,
            order,
            equal_parts,
        } => welds::with_welds(
            doc,
            welds,
            order_list::parts_list_answer(
                doc,
                &properties,
                group_identical,
                &kind,
                &bom_structure,
                view.as_deref(),
                libraries::RowExtras { order, equal_parts },
            )?,
        ),
        // Measurement objects (mitcad#649).
        Query::Measurements { measure_hidden } => doc.annotations_json(measure_hidden),
        // Annotations (mitcad#702).
        Query::Annotations { measure_hidden } => doc.annotations_json(measure_hidden),
        Query::GeometricCharacteristics => annotations::geometric_characteristics_json(),
        Query::NextDatumLetter => {
            json!({"letter": doc.next_datum_letter().map_err(ApiError)?})
        }
        // Drawings kept in the design (mitcad#707).
        Query::Drawings => doc.drawings_json(),
        Query::Drawing(query) => doc.drawing_json(&query)?,
        Query::DrawingPick(query) => doc.drawing_pick_json(&query)?,
        Query::DrawingTemplates(query) => doc.drawing_templates_json(&query),
        // Cut sheets (mitcad#853).
        Query::CutSheet(query) => doc.cut_sheet_json(&query)?,
        // The height of the annotations' texts (mitcad#894).
        Query::AnnotationTextHeight => doc.annotation_text_height_json(),
        // Dimension spacing (mitcad#1173).
        Query::DrawingSnap(query) => doc.drawing_snap_json(&query)?,
        // A sheet's visible corners (mitcad#1338).
        Query::DrawingCorners(query) => doc.drawing_corners_json(&query)?,
        // Exploded views (mitcad#2113).
        Query::ExplodeViews => explode::views_json(doc),
        Query::ExplodeView(query) => explode::view_json(doc, &query)?,
        // The drawing book (mitcad#2448).
        Query::DrawingBook { base } => drawing_book::book_json(doc, base.as_deref()),
        Query::DrawingBookSheets(query) => drawing_book::sheets_json(doc, &query)?,
        // A cut sheet's cutting paths (mitcad#2553).
        Query::CutSheetCutting(query) => cut_sheets::cutting::cutting_query(doc, &query)?,
        // Section hatching per body (mitcad#3135).
        Query::DrawingHatch(query) => doc.drawing_hatch_json(&query)?,
        // Drawing sheet items for the clipboard (mitcad#3651).
        Query::CopyDrawingItems(query) => drawings::copy_items_json(doc, &query)?,
        // The linked drawings' views to place (mitcad#3661).
        Query::LinkedDrawingViews { base, file } => {
            drawing_linked::sources_json(doc, base.as_deref(), file.as_deref())
        }
        // A sheet's shaded views' paint order checked (mitcad#5141).
        Query::DrawingShadingCheck(query) => drawings::shading_check_json(doc, &query)?,
        // 2D drafting in a drawing's spaces (mitcad#4734).
        Query::DraftingPick(query) => drafting::pick(doc, &query)?,
        Query::DraftingWindow(query) => drafting::window(doc, &query)?,
        // The drafting command line (mitcad#4735).
        Query::DraftingCommands => drafting_line::commands(doc),
        // Snaps and tracking (mitcad#4738).
        Query::DraftingSnap(query) => drafting_snap::snap_query(doc, &query)?,
        // Layers and the Properties palette of 2D drafting (mitcad#4743).
        Query::DraftingLayers(query) => drafting_layers::layers(doc, &query)?,
        Query::DraftingProperties(query) => drafting_layers::properties(doc, &query)?,
        // The drafting view (mitcad#4737).
        Query::DraftingView(query) => drafting_view::view(doc, &query)?,
        // Selection and grips (mitcad#4739).
        Query::DraftingSelection(query) => drafting_select::selection(doc, &query)?,
        // Text styles of 2D drafting (mitcad#4744).
        Query::DraftingTextStyles(query) => drafting_text::text_styles(doc, &query)?,
        // A drawing's blocks (mitcad#4747).
        Query::DraftingBlocks(query) => drafting_blocks::blocks(doc, &query)?,
        // The drafting clipboard (mitcad#4750).
        Query::DraftingCopy(query) => drafting_clip::copy(doc, &query)?,
        // Annotation scaling (mitcad#4901).
        Query::DraftingScales(query) => drafting_annotation::scales(doc, &query)?,
        // Shape fonts and their substitutions (mitcad#4903).
        Query::DraftingFonts(query) => drafting_fonts::fonts(doc, &query)?,
        // Plot settings and page setups (mitcad#4749).
        Query::DraftingPlotSetup(query) => drafting_plot::plot_setup(doc, &query)?,
        // Dimension styles and their variables (mitcad#5031).
        Query::DraftingDimStyles(query) => drafting_dim_styles::dim_styles(doc, &query)?,
        // Constraints and their groups' standing (mitcad#4753).
        Query::DraftingConstraints(query) => drafting_constraints::constraints(doc, &query)?,
        // A drafting clip for the sketch's Paste preview (mitcad#4754).
        Query::DraftingClipOutline(query) => drafting_sketch::clip_outline(doc, &query)?,
        // External references and dynamic blocks (mitcad#4755).
        Query::DraftingXrefs(query) => drafting_xref::xrefs(doc, &query)?,
        Query::DraftingDynamicBlocks(query) => drafting_xref::dynamic(doc, &query)?,
        // What a purge would remove (mitcad#4757).
        Query::DraftingPurgeable(query) => drafting_purge::purgeable(doc, &query)?,
        // A drawing's image files and PDF pages (mitcad#5219).
        Query::DraftingImages(query) => drafting_images::images(doc, &query)?,
        Query::DraftingPdfConversion(query) => drafting_images::pdf_conversion(doc, &query)?,
        // A multiline text in the editor's form and back (mitcad#5222).
        Query::DraftingMTextFormat(query) => drafting_mtext::format(&query)?,
        Query::DraftingMTextCodes(query) => drafting_mtext::codes(&query)?,
        // The file Open Reference opens (mitcad#5215).
        Query::DraftingXrefFile(query) => drafting_xref_edit::xref_file(doc, &query)?,
        // Named views and the active view (mitcad#5226).
        Query::DraftingNamedViews(query) => drafting_views::named_views(doc, &query)?,
        // Live previews of the running drafting command (mitcad#5542).
        Query::DraftingPreview(query) => drafting_preview::preview(doc, &query)?,
        // The model space put on a sheet (mitcad#5584).
        Query::DraftingViewportFit(query) => drafting_viewports::fit(doc, &query)?,
        Query::DraftingExtents(query) => drafting_viewports::extents(doc, &query)?,
        // The blocks of a file (mitcad#5810).
        Query::DraftingFileBlocks(query) => drafting_blocks::file_blocks(&query)?,
        // A new drawing view's preview (mitcad#5931).
        Query::DrawingViewPreview(query) => drawing_view_preview::view_preview_json(doc, &query)?,
        Query::Notebook(query) => notebook::query(doc, &query),
        Query::NotebookPage(query) => notebook::page(doc, &query)?,
        Query::LinkItems(query) => notebook::link_items(doc, &query)?,
        Query::NotebookSearch(query) => notebook::search(doc, &query),
        Query::NotebookFile(query) => notebook::file(doc, &query)?,
        Query::NotebookPieces(query) => notebook::pieces(doc, &query)?,
        Query::LinkedNotebook(query) => notebook::linked(doc, &query)?,
        // Insert Sheet Parts' drawing (mitcad#5795).
        Query::SheetSourceInfo(query) => sheet_parts::source_info(&query)?,
        // A drawing view's parametric sketch (mitcad#5811).
        Query::DrawingSketch(query) => doc.drawing_sketch_json(&query)?,
        // Leaders and offsets between a sheet's views (mitcad#5816).
        Query::DrawingLinks(query) => view_links::links(doc, &query)?,
        Query::DraftingViewportSnap(query) => view_links::viewport_snap(doc, &query)?,
        Query::DrawingLinkDistance(query) => view_links::distance(doc, &query)?,
        Query::DrawingCenterMark(query) => doc.drawing_center_mark_json(&query)?,
        // Quick Select's dialog (mitcad#5453).
        Query::DraftingQuickSelectChoices(query) => drafting_qselect_choices::choices(doc, &query)?,
        // A supplier's order list (mitcad#6166).
        Query::OrderList(query) => order_list::order_list_json(doc, query)?,
        // The body under a point of a drawing's view (mitcad#6258).
        Query::DrawingBodyAt(query) => doc.drawing_body_at_json(&query)?,
        // The Symbol Library (mitcad#6225).
        Query::Symbols(query) => symbols::list(doc, &query)?,
        Query::SymbolPicture(query) => symbols::picture(doc, &query)?,
        Query::SymbolSelection(query) => symbols::selection_json(doc, &query)?,
        Query::SymbolOrigin(query) => symbols::origin_json(doc, &query)?,
        Query::SymbolImport(query) => symbols::import_json(doc, &query)?,
        // A sheet once Undo or Redo has run (mitcad#6420).
        Query::DrawingSheetAfter(query) => drawing_sheet_after::sheet_after_json(doc, &query)?,
        // The drafted curve a click picks (mitcad#6831).
        Query::DraftingViewportCurve(query) => drafting_viewport_curve::query(doc, &query)?,
        // Export on Save (mitcad#7241).
        Query::ExportOnSave => export_on_save::query(doc),
        // The design's plates, and saw plans.
        Query::DetectSheetParts(query) => plates::detect(doc, &query)?,
        Query::SawPlan(query) => cut_sheets::saw::plan_json(doc, &query)?,
        Query::SawPlanParts => cut_sheets::saw::parts_json(doc),
        _ => return Err(super::no_arm("drawing")),
    })
}

/// The families of commands run here; a new one is one row.
pub(super) fn families<K: Kernel>() -> Vec<CommandFamily<K>> {
    vec![
        // Measurement objects (mitcad#649, `measurements.rs`).
        CommandFamily {
            names: crate::measurements::MeasurementCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_measurement_command(parse(value, "command")?)
            },
        },
        // Drawings kept in the design (mitcad#707, `drawings.rs`).
        CommandFamily {
            names: crate::drawings::DrawingCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_drawing_command(parse(value, "command")?)
            },
        },
        // Cut sheets (mitcad#853, `cut_sheets.rs`).
        CommandFamily {
            names: crate::cut_sheets::CutSheetCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                doc.run_cut_sheet_command(parse(value, "command")?)
            },
        },
        // Exploded views of assemblies (mitcad#2113, `explode.rs`).
        CommandFamily {
            names: crate::explode::ExplodeCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::explode::run(doc, parse(value, "command")?)
            },
        },
        // The drawing book (mitcad#2448, `drawing_book.rs`).
        CommandFamily {
            names: crate::drawing_book::DrawingBookCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drawing_book::run(doc, parse(value, "command")?)
            },
        },
        // 2D drafting in a drawing's spaces (mitcad#4734, `drafting.rs`).
        CommandFamily {
            names: crate::drafting::DraftingCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting::run(doc, parse(value, "command")?)
            },
        },
        // The drafting command line on a drawing's spaces (mitcad#4735,
        // `drafting_line.rs`).
        CommandFamily {
            names: crate::drafting_line::DraftingLineCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_line::run(doc, parse(value, "command")?)
            },
        },
        // A DXF file's 2D content as a drawing (mitcad#4736,
        // `drafting_dxf.rs`).
        CommandFamily {
            names: crate::drafting_dxf::DraftingDxfCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_dxf::run(doc, parse(value, "command")?)
            },
        },
        // A drawing's snaps and tracking (mitcad#4738,
        // `drafting_snap.rs`).
        CommandFamily {
            names: crate::drafting_snap::DraftingSnapCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_snap::run(doc, parse(value, "command")?)
            },
        },
        // Layers and the Properties palette of 2D drafting (mitcad#4743,
        // `drafting_layers.rs`).
        CommandFamily {
            names: crate::drafting_layers::DraftingLayerCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_layers::run(doc, parse(value, "command")?)
            },
        },
        // Selection in a drawing's spaces (mitcad#4739,
        // `drafting_select.rs`).
        CommandFamily {
            names: crate::drafting_select::DraftingSelectCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_select::run(doc, parse(value, "command")?)
            },
        },
        // Text styles of 2D drafting (mitcad#4744, `drafting_text.rs`).
        CommandFamily {
            names: crate::drafting_text::DraftingTextCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_text::run(doc, parse(value, "command")?)
            },
        },
        // Blocks of 2D drafting (mitcad#4747, `drafting_blocks.rs`).
        CommandFamily {
            names: crate::drafting_blocks::DraftingBlockCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_blocks::run(doc, parse(value, "command")?)
            },
        },
        // The drafting clipboard (mitcad#4750, `drafting_clip.rs`).
        CommandFamily {
            names: crate::drafting_clip::DraftingClipCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_clip::run(doc, parse(value, "command")?)
            },
        },
        // Annotation scaling of 2D drafting (mitcad#4901,
        // `drafting_annotation.rs`).
        CommandFamily {
            names: crate::drafting_annotation::DraftingAnnotationCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_annotation::run(doc, parse(value, "command")?)
            },
        },
        // The font folders and font map of 2D drafting's shape fonts
        // (mitcad#4903, `drafting_fonts.rs`).
        CommandFamily {
            names: crate::drafting_fonts::DraftingFontCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_fonts::run(doc, parse(value, "command")?)
            },
        },
        // Plotting of 2D drafting: a sheet's plot settings and plot
        // style tables (mitcad#4749, `drafting_plot.rs`).
        CommandFamily {
            names: crate::drafting_plot::DraftingPlotCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_plot::run(doc, parse(value, "command")?)
            },
        },
        // A dimension style's own variables in 2D drafting
        // (mitcad#5031, `drafting_dim_styles.rs`).
        CommandFamily {
            names: crate::drafting_dim_styles::DraftingDimStyleCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_dim_styles::run(doc, parse(value, "command")?)
            },
        },
        // A `.dwg` drawing's 2D content as a drawing (mitcad#4752,
        // `drafting_dwg.rs`).
        CommandFamily {
            names: crate::drafting_dwg::DraftingDwgCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_dwg::run(doc, parse(value, "command")?)
            },
        },
        // Optional constraints of 2D drafting (mitcad#4753,
        // `drafting_constraints.rs`).
        CommandFamily {
            names: crate::drafting_constraints::DraftingConstraintCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_constraints::run(doc, parse(value, "command")?)
            },
        },
        // Sketch interop of 2D drafting (mitcad#4754,
        // `drafting_sketch.rs`).
        CommandFamily {
            names: crate::drafting_sketch::DraftingSketchCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_sketch::run(doc, parse(value, "command")?)
            },
        },
        // External references of 2D drafting (mitcad#4755,
        // `drafting_xref.rs`).
        CommandFamily {
            names: crate::drafting_xref::DraftingXrefCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_xref::run(doc, parse(value, "command")?)
            },
        },
        // Purge, Audit and Overkill of 2D drafting (mitcad#4757,
        // `drafting_purge.rs`).
        CommandFamily {
            names: crate::drafting_purge::DraftingPurgeCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_purge::run(doc, parse(value, "command")?)
            },
        },
        // A dynamic block reference's values of 2D drafting
        // (mitcad#5191, `drafting_dynamic.rs`).
        CommandFamily {
            names: crate::drafting_dynamic::DraftingDynamicCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_dynamic::run(doc, parse(value, "command")?)
            },
        },
        // Regions of 2D drafting (mitcad#5218, `drafting_region.rs`).
        CommandFamily {
            names: crate::drafting_region::DraftingRegionCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_region::run(doc, parse(value, "command")?)
            },
        },
        // Raster images and PDF underlays of 2D drafting (mitcad#5219,
        // `drafting_images.rs`).
        CommandFamily {
            names: crate::drafting_images::DraftingImageCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_images::run(doc, parse(value, "command")?)
            },
        },
        // Edit Spline of 2D drafting (mitcad#5220,
        // `drafting_spline.rs`).
        CommandFamily {
            names: crate::drafting_spline::DraftingSplineCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_spline::run(doc, parse(value, "command")?)
            },
        },
        // Edit Polyline of 2D drafting (mitcad#5221,
        // `drafting_pedit.rs`).
        CommandFamily {
            names: crate::drafting_pedit::DraftingPeditCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_pedit::run(doc, parse(value, "command")?)
            },
        },
        // External references clipped, opened and edited in place in 2D
        // drafting (mitcad#5215, `drafting_xref_edit.rs`).
        CommandFamily {
            names: crate::drafting_xref_edit::DraftingXrefEditCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_xref_edit::run(doc, parse(value, "command")?)
            },
        },
        // Named views of 2D drafting (mitcad#5226, `drafting_views.rs`).
        CommandFamily {
            names: crate::drafting_views::DraftingViewsCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_views::run(doc, parse(value, "command")?)
            },
        },
        // The model space put on a sheet (mitcad#5584,
        // `drafting_viewports.rs`).
        CommandFamily {
            names: crate::drafting_viewports::DraftingViewportCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::drafting_viewports::run(doc, parse(value, "command")?)
            },
        },
        // The Notebook (mitcad#8137, `notebook.rs`).
        CommandFamily {
            names: crate::notebook::NotebookCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::notebook::run(doc, parse(value, "command")?)
            },
        },
        // Export Notebook and Import Notebook (mitcad#8137,
        // `notebook_folder.rs`).
        CommandFamily {
            names: crate::notebook_folder::NotebookFolderCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::notebook_folder::run(doc, parse(value, "command")?)
            },
        },
        // Insert Sheet Parts (mitcad#5795, `sheet_parts.rs`).
        CommandFamily {
            names: crate::sheet_parts::SheetPartsCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::sheet_parts::run(doc, parse(value, "command")?)
            },
        },
        // Leaders and offsets between a sheet's views (mitcad#5816,
        // `view_links.rs`).
        CommandFamily {
            names: crate::view_links::DrawingLinkCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::view_links::run(doc, parse(value, "command")?)
            },
        },
        // The Symbol Library (mitcad#6225, `symbols.rs`).
        CommandFamily {
            names: crate::symbols::SymbolCommand::NAMES,
            prefix: Some("symbol."),
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::symbols::run(doc, parse(value, "command")?)
            },
        },
        // Export on Save (mitcad#7241, `export_on_save.rs`).
        CommandFamily {
            names: crate::export_on_save::ExportOnSaveCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::export_on_save::run(doc, parse(value, "command")?)
            },
        },
        // Assembly instructions made of an exploded view (mitcad#7285,
        // `assembly_instructions.rs`).
        CommandFamily {
            names: crate::assembly_instructions::InstructionsCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::assembly_instructions::run(doc, parse(value, "command")?)
            },
        },
        // Convert Solids to Sheet Parts (`plates.rs`).
        CommandFamily {
            names: crate::plates::PlatesCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::plates::run(doc, parse(value, "command")?)
            },
        },
        // Saw plans (`cut_sheets/saw.rs`).
        CommandFamily {
            names: crate::cut_sheets::saw::SawCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::cut_sheets::saw::run(doc, parse(value, "command")?)
            },
        },
    ]
}
