use crate::Projects;
use pretty_assertions::assert_eq;
use std::path::Path;

fn paths(projects: &Projects) -> Vec<String> {
    let projects = projects.by_recency().into_iter();
    projects
        .map(|project| project.path.0.display().to_string())
        .collect()
}

#[test]
fn the_last_opened_project_is_first() {
    let mut projects = Projects::default();
    for (path, opened) in [("/a", 1), ("/b", 2), ("/c", 3), ("/a", 4), ("/c", 2)] {
        projects.touch(Path::new(path), opened);
    }
    assert_eq!(paths(&projects), ["/a", "/c", "/b"]);
    assert_eq!(projects.count(), 3);
    projects.remove(Path::new("/c"));
    projects.remove(Path::new("/d"));
    assert_eq!(paths(&projects), ["/a", "/b"]);
}
