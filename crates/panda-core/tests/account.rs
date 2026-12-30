use panda_core::*;
#[test]
#[ignore = "Read-only check of the current Windows credential and Panda server"]
fn read_real_instance() {
    let profile = selected().expect("saved profile");
    let api = profile.api().expect("credential");
    let dir = tempfile::tempdir().unwrap();
    Sync::open(api.clone(), dir.path().to_owned())
        .unwrap()
        .pull()
        .unwrap();
    assert!(dir.path().join("index.tsv").is_file());
    let books = api.get("/notebooks").expect("GET notebooks");
    assert!(books["items"].is_array());
    println!(
        "read {} notebooks",
        books["items"].as_array().unwrap().len()
    );
}
