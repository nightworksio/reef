use super::*;

#[test]
fn an_option_is_read_with_its_value_either_way_and_a_switch_alone() {
    let known = ["--a", "--b"];
    let read = |arguments: &[&'static str]| options(arguments, &known, &["--c"]);
    let found = read(&["--a", "1", "--c", "--b=2=3", "--a="]);
    assert_eq!(
        found.unwrap(),
        [("--a", "1"), ("--c", ""), ("--b", "2=3"), ("--a", "")]
    );
    for (arguments, why) in [
        (&["--a"][..], "`--a` needs a value"),
        (&["--c=1"], "`--c` takes no value"),
        (&["--d", "1"], "`--d` is not an option of it"),
        (&["a"], "`a` is not an option of it"),
    ] {
        assert_eq!(read(arguments).unwrap_err(), why);
    }
}

#[test]
fn a_truth_the_api_does_not_serve_is_refused_and_so_is_a_mistake() {
    let root = std::env::temp_dir().join(format!("reef-configured-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let read = |text: &str| {
        fs::write(root.join("other.toml"), text).unwrap();
        configured(&root, Some("other.toml"))
    };
    assert!(read("[project]\nsource = \"en\"\n").is_ok());
    let Err(Stopped::Refused(store)) = read("[project]\nsource = \"en\"\ntruth = \"store\"\n")
    else {
        panic!("store truth is served");
    };
    assert!(
        store.starts_with("`truth = \"store\"` is not served yet"),
        "{store}"
    );
    assert!(read("[project]\nsource = \"en\"\ntruth = \"hybrid\"\n").is_err());
    let mistake = read("[project]\n").unwrap_err();
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(mistake.code(), 1);
    assert_eq!(
        mistake.to_string(),
        "other.toml:1:1: `source` is missing; add `source`"
    );
}
