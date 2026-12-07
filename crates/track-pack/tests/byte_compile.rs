use std::fs;
use std::path::PathBuf;

use serde_json::json;
use sim_asset::Pack;
use sim_types::{AssetKind, ChunkKind};

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/tracks/drift-sketchfab")
}

fn fixture() -> (Vec<u8>, Vec<u8>) {
    let dir = fixture_dir();
    (
        fs::read(dir.join("track.json")).expect("track.json"),
        fs::read(dir.join("drift_tracks.glb")).expect("drift_tracks.glb"),
    )
}

fn valid_race() -> serde_json::Value {
    json!({
        "version": 2,
        "layout": {
            "layout_id": "main",
            "closed": true,
            "direction": "forward",
            "points": [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 0.0, 10.0]],
            "half_width": 5.0
        },
        "start_finish": {
            "section_id": "main",
            "fraction": 0.0,
            "position": [0.0, 0.0, 0.0],
            "rotation_xyzw": [0.0, 0.0, 0.0, 1.0]
        },
        "sectors": [
            { "name": "sector_1", "start_fraction": 0.0, "end_fraction": 0.5 },
            { "name": "sector_2", "start_fraction": 0.5, "end_fraction": 1.0 }
        ]
    })
}

fn start_grid_slots(count: usize) -> Vec<serde_json::Value> {
    (0..count)
        .map(|index| {
            json!({
                "name": format!("grid_{index}"),
                "position": [index as f32 * 0.5, 0.0, 2.0],
                "rotation_xyzw": [0.0, 0.0, 0.0, 1.0]
            })
        })
        .collect()
}

fn source_with_race(race: &serde_json::Value) -> Vec<u8> {
    let (track_json, _) = fixture();
    let mut source: serde_json::Value =
        serde_json::from_slice(&track_json).expect("parse track.json");
    source["schema"] = json!("sim-track-glb-v2");
    source["race"] = race.clone();
    serde_json::to_vec(&source).expect("serialize track.json")
}

fn source_with_start_grid(start_grid: &serde_json::Value) -> Vec<u8> {
    let (track_json, _) = fixture();
    let mut source: serde_json::Value =
        serde_json::from_slice(&track_json).expect("parse track.json");
    source["schema"] = json!("sim-track-glb-v2");
    source["start_grid"] = start_grid.clone();
    serde_json::to_vec(&source).expect("serialize track.json")
}

fn bake(source: &[u8]) -> Vec<u8> {
    let (_, glb) = fixture();
    track_pack::bake_glb_track_bytes(source, &glb, "race-test").expect("track compiles")
}

#[test]
fn byte_compile_matches_directory_compile() {
    let dir = fixture_dir();
    let from_dir = track_pack::bake_glb_track_dir(&dir).expect("directory compile");
    let track_json = fs::read(dir.join("track.json")).expect("track.json");
    let glb = fs::read(dir.join("drift_tracks.glb")).expect("drift_tracks.glb");
    let from_bytes = track_pack::bake_glb_track_bytes(&track_json, &glb, "drift-sketchfab")
        .expect("byte compile");
    assert_eq!(from_dir, from_bytes);

    let pack = Pack::from_bytes(&from_bytes).expect("valid pack");
    assert_eq!(pack.kind(), AssetKind::Track);
    assert_eq!(pack.manifest().id, "drift-sketchfab");
    let metadata = pack.track_metadata_owned().expect("metadata");
    assert_eq!(metadata.name, "Drift Tracks");
}

#[test]
fn v1_source_without_race_has_no_race_chunk() {
    let (track_json, _) = fixture();
    let mut source: serde_json::Value =
        serde_json::from_slice(&track_json).expect("parse track.json");
    source["schema"] = json!("sim-track-glb-v1");
    source.as_object_mut().expect("object").remove("race");
    let source = serde_json::to_vec(&source).expect("serialize track.json");
    let bytes = bake(&source);
    let pack = Pack::from_bytes(&bytes).expect("valid pack");
    assert!(pack.manifest().entrypoints.race.is_none());
    assert!(pack
        .manifest()
        .chunks
        .iter()
        .all(|chunk| chunk.kind != ChunkKind::Race));
    assert_eq!(pack.track_race_owned().expect("race accessor"), None);
}

#[test]
fn v2_source_with_valid_race_round_trips() {
    let source = source_with_race(&valid_race());
    let bytes = bake(&source);
    let pack = Pack::from_bytes(&bytes).expect("valid pack");
    let race_index = pack.manifest().entrypoints.race.expect("race entrypoint");
    assert_eq!(
        pack.manifest().chunks[race_index as usize].kind,
        ChunkKind::Race
    );
    let race = pack
        .track_race_owned()
        .expect("race accessor")
        .expect("race data");
    assert_eq!(race.version, sim_types::RACE_DATA_VERSION);
    assert_eq!(race.layout.layout_id, "main");
    assert!(race.layout.closed);
    assert_eq!(race.layout.points.len(), 3);
    assert_eq!(race.sectors.len(), 2);
}

#[test]
fn start_grid_round_trips_into_track_metadata() {
    let source = source_with_start_grid(&json!(start_grid_slots(6)));
    let bytes = bake(&source);
    let pack = Pack::from_bytes(&bytes).expect("valid pack");
    let metadata = pack.track_metadata_owned().expect("metadata");
    assert_eq!(metadata.start_grid.len(), 6);
    assert_eq!(metadata.start_grid[0].name, "grid_0");
    assert_eq!(metadata.start_grid[5].position, [2.5, 0.0, 2.0]);
}

#[test]
fn start_grid_accepts_ten_slots_and_rejects_eleven() {
    let bytes = bake(&source_with_start_grid(&json!(start_grid_slots(10))));
    let pack = Pack::from_bytes(&bytes).expect("valid pack");
    let metadata = pack.track_metadata_owned().expect("metadata");
    assert_eq!(metadata.start_grid.len(), 10);

    let (_, glb) = fixture();
    let result = track_pack::bake_glb_track_bytes(
        &source_with_start_grid(&json!(start_grid_slots(11))),
        &glb,
        "race-test",
    );
    assert!(result.is_err(), "expected 11 grid slots to be rejected");
}

#[test]
fn empty_start_grid_is_allowed() {
    let bytes = bake(&source_with_start_grid(&json!([])));
    let pack = Pack::from_bytes(&bytes).expect("valid pack");
    let metadata = pack.track_metadata_owned().expect("metadata");
    assert!(metadata.start_grid.is_empty());
}

#[test]
fn start_grid_slot_with_bad_position_or_rotation_is_rejected() {
    let (_, glb) = fixture();

    let mut non_finite = start_grid_slots(1);
    non_finite[0]["position"] = json!([0.0, 0.0, null]);
    let result = track_pack::bake_glb_track_bytes(
        &source_with_start_grid(&json!(non_finite)),
        &glb,
        "race-test",
    );
    assert!(
        result.is_err(),
        "expected non-finite start slot to be rejected"
    );

    let mut unnormalized = start_grid_slots(1);
    unnormalized[0]["rotation_xyzw"] = json!([0.0, 0.0, 0.0, 2.0]);
    let result = track_pack::bake_glb_track_bytes(
        &source_with_start_grid(&json!(unnormalized)),
        &glb,
        "race-test",
    );
    assert!(
        result.is_err(),
        "expected unnormalized start slot rotation to be rejected"
    );
}

#[test]
fn invalid_race_is_rejected() {
    let mut not_closed = valid_race();
    not_closed["layout"]["closed"] = json!(false);
    let mut too_few_points = valid_race();
    too_few_points["layout"]["points"] = json!([[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]]);
    let mut bad_half_width = valid_race();
    bad_half_width["layout"]["half_width"] = json!(0.0);
    let mut start_finish_mismatch = valid_race();
    start_finish_mismatch["start_finish"]["position"] = json!([1.0, 0.0, 0.0]);
    let mut gap_in_sectors = valid_race();
    gap_in_sectors["sectors"] =
        json!([{ "name": "sector_1", "start_fraction": 0.0, "end_fraction": 0.5 }]);

    for (name, race) in [
        ("not closed", not_closed),
        ("too few points", too_few_points),
        ("bad half_width", bad_half_width),
        ("start/finish mismatch", start_finish_mismatch),
        ("sectors do not cover", gap_in_sectors),
    ] {
        let source = source_with_race(&race);
        let (_, glb) = fixture();
        let result = track_pack::bake_glb_track_bytes(&source, &glb, "race-test");
        assert!(result.is_err(), "expected {name} to be rejected");
    }
}

#[test]
fn start_finish_fraction_out_of_range_is_rejected() {
    for fraction in [-0.1, 1.0] {
        let mut race = valid_race();
        race["start_finish"]["fraction"] = json!(fraction);
        let source = source_with_race(&race);
        let (_, glb) = fixture();
        let result = track_pack::bake_glb_track_bytes(&source, &glb, "race-test");
        assert!(
            result.is_err(),
            "expected start/finish fraction {fraction} to be rejected"
        );
    }
}

#[test]
fn changing_start_grid_changes_source_hash() {
    let first = bake(&source_with_start_grid(&json!(start_grid_slots(1))));
    let second = bake(&source_with_start_grid(&json!(start_grid_slots(2))));

    let first = Pack::from_bytes(&first).expect("valid pack");
    let second = Pack::from_bytes(&second).expect("valid pack");
    assert_ne!(first.manifest().source_hash, second.manifest().source_hash);
}

#[test]
fn identical_inputs_produce_identical_bytes() {
    let source = source_with_race(&valid_race());
    assert_eq!(bake(&source), bake(&source));
}

#[test]
fn changing_race_data_changes_source_hash() {
    let first = bake(&source_with_race(&valid_race()));
    let mut changed = valid_race();
    changed["layout"]["half_width"] = json!(6.0);
    let second = bake(&source_with_race(&changed));

    let first = Pack::from_bytes(&first).expect("valid pack");
    let second = Pack::from_bytes(&second).expect("valid pack");
    assert_ne!(first.manifest().source_hash, second.manifest().source_hash);
}
