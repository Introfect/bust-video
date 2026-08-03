use project_model::Project;

#[test]
fn empty_project_roundtrips_json() {
    let p = Project::empty(1920, 1080, 30.0);
    let json = serde_json::to_string(&p).unwrap();
    let back: Project = serde_json::from_str(&json).unwrap();
    assert_eq!(back.version, 1);
    assert_eq!(back.settings.width, 1920);
    assert_eq!(back.settings.height, 1080);
    assert!((back.settings.fps - 30.0).abs() < f64::EPSILON);
    assert!(back.media.is_empty());
    assert!(back.tracks.is_empty());
    assert!(back.script.draft.is_empty());
}
