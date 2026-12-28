use brul_app_test::run;
use manual_video::capture::Scene;

#[test]
fn display_matches_reference_fixtures() {
    run::<Scene>(None).expect("video display capture");
}
