// SPDX-License-Identifier: MIT
#pragma once

// mitcad-cli convert of a DXF file's 2D content (mitcad#4751): the file read
// as the one drawing of a new design, as opening it in MitCad does (the
// model's drafting_import_dxf), and written as a design or plotted to PDF;
// a design's drawing written as a DXF file (mitcad#4748); and mitcad-cli
// plot (mitcad#4749).

#include <string>
#include <vector>

namespace mitcad::cli {

// Whether a path names a DXF file: its extension .dxf, in any case.
bool is_dxf(const std::string& path);

// Whether a path names a .dwg drawing: its extension .dwg, in any case.
bool is_dwg(const std::string& path);

// `mitcad-cli convert <file.dxf|file.dwg> <out.mitcad|out.pdf|out.svg>
// [--name <drawing>] [--format v2|v3|auto] [--recover] [--json]` (args[0]
// is the mode); the exit status. A PDF or SVG is the file's drawing
// plotted (mitcad#4749): a sheet without a viewport shows the whole model
// space. --recover reads a damaged file as far as it can be read, then
// audits it with its defects fixed (mitcad#5229).
int convert_dxf(const std::vector<std::string>& args);

// `mitcad-cli convert <file.mitcad> <out.dxf> [--drawing <drawing>]
// [--block <name>] [--version r2000|r2004|r2007|r2010|r2013|r2018]
// [--json]`: a design's drawing written as a DXF file (drafting_export_dxf,
// mitcad#4748), in the version given (mitcad#5131); the exit status.
int convert_to_dxf(const std::vector<std::string>& args);

// `mitcad-cli plot <file.mitcad|file.dxf> <out.pdf|out.svg> [--drawing
// <drawing>] [--sheet N] [--style-table <name or file>] [--paper <size>]
// [--portrait] [--fit] [--no-lineweights] [--json]`: a drawing's sheets
// plotted with their plot settings (mitcad#4749); the exit status.
int plot(const std::vector<std::string>& args);

} // namespace mitcad::cli
