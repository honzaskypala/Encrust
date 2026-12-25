use super::*;

fn asked(args: &[&str]) -> Answer {
    asked_of(&Arc::default(), args)
}

fn asked_of(steps: &Arc<Steps>, args: &[&str]) -> Answer {
    let args: Vec<String> = args.iter().map(|word| (*word).to_owned()).collect();
    answered(7, &args, &Stop::default(), Arc::clone(steps))
}

#[test]
fn a_run_is_answered_with_its_id_its_code_and_the_document_it_printed() {
    let answer = asked(&["profiles", "list"]);
    assert_eq!(answer.id, 7);
    assert_eq!(answer.exit_code, 0, "{}", answer.report);
    assert_eq!(answer.report["schema"], json::SCHEMA, "{}", answer.report);
}

#[test]
fn words_the_command_line_refuses_are_answered_as_an_error_document() {
    let answer = asked(&["no-such-command"]);
    assert_eq!(answer.exit_code, 1);
    assert!(
        answer.report["error"]["message"].is_string(),
        "{}",
        answer.report
    );
}

#[test]
fn serve_refuses_to_run_itself() {
    let answer = asked(&["serve"]);
    assert_eq!(answer.exit_code, 1);
    assert!(answer.report["error"].is_object(), "{}", answer.report);
}

#[test]
fn a_scene_is_read_again_once_the_model_it_names_has_changed() {
    let fixtures = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../scene-lychee/tests/fixtures"
    );
    let folder = std::env::temp_dir().join(format!("encrust-serve-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("the temp dir is writable");
    let (scene, model) = (folder.join("named.lyt"), folder.join("open-cube.obj"));
    std::fs::copy(format!("{fixtures}/named.lyt"), &scene).expect("a fixture to copy");
    let cube = std::fs::read_to_string(format!("{fixtures}/open-cube.obj")).expect("a fixture");
    let steps = Arc::default();
    let resin_of = |cube: &str| {
        std::fs::write(&model, cube).expect("the temp dir is writable");
        let scene = scene.to_str().expect("a temp path is UTF-8");
        let moved = ["--standard-machine", "--move", "1,0,0"];
        let answer = asked_of(&steps, &[&["estimate", scene], &moved[..]].concat());
        let resin = answer.report["print"]["resin_mm3"].as_f64();
        resin.unwrap_or_else(|| panic!("no resin in {}", answer.report))
    };
    let whole = resin_of(&cube);
    // The same cube with a pit 6 mm deep for its open top.
    let pitted = resin_of(&format!(
        "{cube}v 100 200 -6\nf 5 6 9\nf 6 8 9\nf 8 7 9\nf 7 5 9\n"
    ));
    assert!(pitted < whole - 10.0, "{pitted} mm³ after {whole} mm³");
}

#[test]
fn a_line_asks_a_run_or_a_stop() {
    let run: Asked = serde_json::from_str(r#"{"id":3,"args":["inspect","a.stl"]}"#)
        .expect("a run is a line of JSON");
    assert!(matches!(run, Asked::Run { id: 3, ref args } if args.len() == 2));
    let stop: Asked = serde_json::from_str(r#"{"cancel":3}"#).expect("a stop is one too");
    assert!(matches!(stop, Asked::Cancel { cancel: 3 }));
}

#[test]
fn a_run_asked_under_an_id_still_going_is_answered_as_failed_and_leaves_that_run_be() {
    let going: Going = Arc::default();
    let first = Stop::default();
    lock(&going).insert(7, first.clone());
    let written = Arc::new(Mutex::new(Vec::<u8>::new()));
    let out: Out = Arc::clone(&written) as Out;
    let steps = Arc::new(Steps::default());
    let thread = started(7, vec!["profiles".into()], (&steps, &going, &out));
    assert!(thread.is_none(), "no second run starts");
    let line = String::from_utf8(lock(&written).clone()).expect("JSON is text");
    let answer: Value = serde_json::from_str(&line).expect("one line of JSON");
    assert_eq!(answer["exit_code"], 1, "{answer}");
    lock(&going).get(&7).expect("the first run stays").request();
    assert!(
        first.requested(),
        "the first run's stop is still the one kept"
    );
}
