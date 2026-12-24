// SPDX-License-Identifier: MIT
//! The `.rvt` import on the corpus's projects under `MITCAD_RVT_CORPUS`
//! (each test skipped without its file), as one test binary: each module
//! was a binary of its own, and each linked the import and the model, which
//! a change in the model rebuilt three times (mitcad#831).
//!
//! A test per project: it reads the project once and runs every check of it
//! (mitcad#6058). A new check of a project goes into its list here.

#[macro_use]
mod project;
mod rvt_corpus;
mod rvt_mullion_trims;
mod rvt_rails;

/// The 2024 architectural sample: roofs and walls attached to them,
/// openings of several kinds, trimmed mullions, stairs and rails.
#[test]
fn the_architectural_sample() {
    project::run(
        "33271010",
        checks![
            rvt_corpus::the_sample_s_attached_walls_follow_their_roofs_or_say_why,
            rvt_corpus::the_walls_openings_have_their_tools_or_say_why,
            rvt_mullion_trims::the_trims_rule_cuts_the_mullions_where_their_stored_bodies_end,
            rvt_rails::a_landing_with_its_run_s_treads_is_its_stored_tread,
            rvt_rails::a_multistory_stair_s_copies_are_where_the_file_places_them,
            rvt_rails::a_rail_s_corners_up_a_stair_are_mitred_as_stored,
            rvt_rails::a_rail_s_twisting_corner_follows_its_stored_hermite_faces,
            rvt_rails::a_run_of_treads_and_risers_is_its_stored_run,
            rvt_rails::a_sloped_elliptical_rail_piece_meets_the_next_in_its_stored_section,
        ],
    );
}

/// A 2024 project with stairs over several storeys and trimmed mullions.
#[test]
fn the_multistory_stairs_project() {
    project::run(
        "ff791052",
        checks![
            rvt_mullion_trims::the_trims_rule_cuts_the_mullions_where_their_stored_bodies_end,
            rvt_rails::a_landing_with_its_run_s_treads_is_its_stored_tread,
            rvt_rails::a_multistory_stair_s_copies_are_where_the_file_places_them,
        ],
    );
}

/// The 2024 basic architectural sample: walls named by their widths, a
/// door type named by its width and height, structural angle sections and
/// light fixtures with area and angle parameters (mitcad#501), and trimmed
/// mullions.
#[test]
fn the_basic_sample() {
    project::run(
        "bb62c161",
        checks![
            rvt_corpus::the_basic_sample_s_parameters_come_in_with_their_units,
            rvt_mullion_trims::the_trims_rule_cuts_the_mullions_where_their_stored_bodies_end,
        ],
    );
}

/// The MIT-licensed 2024 project, with its reference reader's elements.
#[test]
fn the_mit_project() {
    project::run(
        "c805df44",
        checks![
            rvt_corpus::the_mit_project_by_level,
            rvt_corpus::the_walls_openings_have_their_tools_or_say_why,
        ],
    );
}
