use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};
use sim_asset::Pack;

fn fixture() -> (Vec<u8>, Vec<u8>) {
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/tracks/drift-sketchfab");
    (
        fs::read(dir.join("track.json")).expect("track.json"),
        fs::read(dir.join("drift_tracks.glb")).expect("drift_tracks.glb"),
    )
}

fn source_with_trees(trees: Value) -> Vec<u8> {
    let (track_json, _) = fixture();
    let mut source: Value = serde_json::from_slice(&track_json).expect("parse track.json");
    source["trees"] = trees;
    serde_json::to_vec(&source).expect("serialize track.json")
}

fn bake(source: &[u8]) -> Vec<u8> {
    let (_, glb) = fixture();
    track_pack::bake_glb_track_bytes(source, &glb, "tree-test").expect("track compiles")
}

fn sample_trees() -> Value {
    json!([
        {
            "position": [2000.0, 5.0, -2000.0],
            "yaw": 0.5,
            "width": 3.0,
            "height": 7.5,
            "variant": 2
        },
        {
            "position": [-1500.0, -2.0, 1800.0],
            "yaw": -1.25,
            "width": 2.5,
            "height": 6.0,
            "variant": 3
        }
    ])
}

#[test]
fn trees_absent_or_empty_leave_output_unchanged() {
    let (track_json, _) = fixture();
    let absent = bake(&track_json);
    assert_eq!(absent, bake(&track_json), "absent-tree bake is stable");

    let empty = bake(&source_with_trees(json!([])));
    let absent_pack = Pack::from_bytes(&absent).expect("valid pack");
    let empty_pack = Pack::from_bytes(&empty).expect("valid pack");
    assert_eq!(
        absent_pack.track_visual_owned().expect("visual"),
        empty_pack.track_visual_owned().expect("visual"),
        "empty trees must produce the same visual as absent"
    );
    assert_eq!(
        absent_pack.track_collision_owned().expect("collision"),
        empty_pack.track_collision_owned().expect("collision"),
        "empty trees must produce the same collision as absent"
    );

    let visual = absent_pack.track_visual_owned().expect("visual");
    assert!(visual
        .meshes
        .iter()
        .all(|mesh| mesh.name != "tree_placements"));
    assert!(visual
        .materials
        .iter()
        .all(|material| material.name != "tree_placements"));
}

#[test]
fn trees_present_append_synthetic_placement_mesh() {
    let (track_json, _) = fixture();
    let absent_bytes = bake(&track_json);
    let absent_pack = Pack::from_bytes(&absent_bytes).expect("valid baseline pack");
    let bytes = bake(&source_with_trees(sample_trees()));
    let pack = Pack::from_bytes(&bytes).expect("valid pack");
    let visual = pack.track_visual_owned().expect("visual");

    let mesh_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "tree_placements")
        .expect("tree_placements mesh");
    let mesh = &visual.meshes[mesh_index];
    assert_eq!(mesh.vertex_count, 6);
    assert_eq!(mesh.index_count, 6);

    let material = &visual.materials[mesh.material as usize];
    assert_eq!(material.name, "tree_placements");
    assert_eq!(material.base_color, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(material.metallic, 0.0);
    assert_eq!(material.roughness, 1.0);
    assert_eq!(material.base_color_texture, None);
    assert!(!material.outline);
    assert_eq!(
        visual
            .materials
            .iter()
            .filter(|material| material.name == "tree_placements")
            .count(),
        1,
        "tree material is appended once after remapping"
    );
    assert!(visual
        .meshes
        .iter()
        .all(|mesh| (mesh.material as usize) < visual.materials.len()));

    let buffers = &visual.mesh_buffers[mesh_index];
    assert_eq!(
        buffers.positions,
        vec![
            [2000.0, 5.0, -2000.0],
            [2000.0, 5.0, -2000.0],
            [2000.0, 5.0, -2000.0],
            [-1500.0, -2.0, 1800.0],
            [-1500.0, -2.0, 1800.0],
            [-1500.0, -2.0, 1800.0],
        ]
    );
    assert_eq!(
        buffers.normals,
        vec![
            [3.0, 7.5, 2.0],
            [3.0, 7.5, 2.0],
            [3.0, 7.5, 2.0],
            [2.5, 6.0, 3.0],
            [2.5, 6.0, 3.0],
            [2.5, 6.0, 3.0],
        ]
    );
    assert_eq!(
        buffers.uvs,
        vec![
            [0.5, 0.0],
            [0.5, 0.0],
            [0.5, 0.0],
            [-1.25, 0.0],
            [-1.25, 0.0],
            [-1.25, 0.0]
        ]
    );
    assert_eq!(buffers.colors, vec![[1.0, 1.0, 1.0]; 6]);
    assert_eq!(buffers.indices, vec![0, 1, 2, 3, 4, 5]);

    let bounds = pack.manifest().bounds;
    assert!(bounds.min[0] <= -1500.0);
    assert!(bounds.max[0] >= 2000.0);
    assert!(bounds.min[1] <= -2.0);
    assert!(bounds.max[1] >= 5.0);
    assert!(bounds.min[2] <= -2000.0);
    assert!(bounds.max[2] >= 1800.0);

    let baseline_collision = absent_pack.track_collision_owned().expect("collision");
    let with_trees_collision = pack.track_collision_owned().expect("collision");
    assert_eq!(baseline_collision, with_trees_collision);

    let baseline_manifest = absent_pack.manifest();
    let manifest = pack.manifest();
    assert_ne!(baseline_manifest.source_hash, manifest.source_hash);
    assert_eq!(
        manifest.stats.draw_calls,
        baseline_manifest.stats.draw_calls + 1
    );
    assert_eq!(
        manifest.stats.triangles,
        baseline_manifest.stats.triangles + 2
    );
    assert_eq!(
        manifest.stats.vertices,
        baseline_manifest.stats.vertices + 6
    );
}

#[test]
fn tree_placements_bake_is_deterministic() {
    let source = source_with_trees(sample_trees());
    assert_eq!(bake(&source), bake(&source));
}

#[test]
fn invalid_tree_placements_are_rejected() {
    let (_, glb) = fixture();
    let mut cases = Vec::new();

    let mut zero_width = sample_trees();
    zero_width[0]["width"] = json!(0.0);
    cases.push(("zero width", zero_width));

    let mut negative_width = sample_trees();
    negative_width[0]["width"] = json!(-1.0);
    cases.push(("negative width", negative_width));

    let mut zero_height = sample_trees();
    zero_height[0]["height"] = json!(0.0);
    cases.push(("zero height", zero_height));

    let mut negative_height = sample_trees();
    negative_height[0]["height"] = json!(-2.0);
    cases.push(("negative height", negative_height));

    let mut bad_variant = sample_trees();
    bad_variant[0]["variant"] = json!(4);
    cases.push(("variant > 3", bad_variant));

    let mut max_variant = sample_trees();
    max_variant[0]["variant"] = json!(255);
    cases.push(("variant 255", max_variant));

    let mut missing_yaw = sample_trees();
    missing_yaw[0].as_object_mut().unwrap().remove("yaw");
    cases.push(("missing yaw", missing_yaw));

    let mut null_position = sample_trees();
    null_position[0]["position"] = json!([0.0, 0.0, null]);
    cases.push(("null position", null_position));

    for (name, trees) in cases {
        let source = source_with_trees(trees);
        let result = track_pack::bake_glb_track_bytes(&source, &glb, "tree-test");
        assert!(result.is_err(), "expected {name} to be rejected");
    }
}
