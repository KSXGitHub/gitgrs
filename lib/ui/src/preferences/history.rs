use super::Page;
use egui::Slider;
use gitgrs_settings::{Bounded, DefaultSelection, RefOrder};

pub(super) fn show(page: &mut Page<'_, '_>) {
    let history = &page.env.preferences.history;
    page.section("Selected at first", |page| {
        let choices = [
            (DefaultSelection::CurrentBranch, "Current branch"),
            (DefaultSelection::AllBranches, "All branches"),
            (DefaultSelection::AllCommits, "All commits"),
        ];
        page.choice(
            &history.default_selection,
            &choices,
            |preferences, chosen| {
                preferences.history.default_selection = chosen;
            },
        );
    });
    page.section("Branches and tags", |page| {
        let choices = [
            (RefOrder::LastActivity, "Latest activity first"),
            (RefOrder::Name, "By name"),
        ];
        page.choice(&history.ref_order, &choices, |preferences, order| {
            preferences.history.ref_order = order;
        });
        page.check(
            "Group branches by prefix, such as “fix/”",
            history.group_branches,
            |preferences, is_on| preferences.history.group_branches = is_on,
        );
        page.check(
            "Show the upstream of a selected branch along with it",
            history.show_upstream,
            |preferences, is_on| preferences.history.show_upstream = is_on,
        );
        page.check(
            "Hide refs that are neither a branch nor a tag",
            history.hide_unknown_refs,
            |preferences, is_on| preferences.history.hide_unknown_refs = is_on,
        );
    });
    page.section("Commits", show_commits);
}

fn show_commits(page: &mut Page<'_, '_>) {
    let history = &page.env.preferences.history;
    page.check(
        "Order them by topology rather than by date",
        history.topological_order,
        |preferences, is_on| preferences.history.topological_order = is_on,
    );
    page.check(
        "Keep the current branch in the first lane",
        history.mainline_head,
        |preferences, is_on| preferences.history.mainline_head = is_on,
    );
    page.check(
        "End the line to a parent that is far away",
        history.collapse_lanes,
        |preferences, is_on| preferences.history.collapse_lanes = is_on,
    );
    page.only_if(history.collapse_lanes, |page| {
        show_patience(page, history.collapse_patience);
    });
}

/// Draw the slider for how far away a parent has to be.
fn show_patience(page: &mut Page<'_, '_>, patience: Bounded<0, 4>) {
    let env = page.env;
    page.ui.horizontal(|ui| {
        ui.add_space(26.0);
        ui.label("Early");
        let mut value = patience.get();
        let slider = Slider::new(&mut value, 0..=4).show_value(false);
        if ui.add(slider).changed() {
            super::change(env, Bounded::new(value), |preferences, patience| {
                preferences.history.collapse_patience = patience;
            });
        }
        ui.label("Late");
    });
}
