//! Local integration fixture. All writes are limited to files created by this example.
use gestormedia_core::{
    duplicates,
    history::Store,
    renamer::{build_preview, RenamePreviewRequest},
    scanner::{scan_directory, ScanOptions},
};
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, BufRead},
};

fn main() {
    let dir = std::env::current_dir()
        .unwrap()
        .join(uuid::Uuid::new_v4().to_string());
    let media = dir.join("Costa Norte");
    fs::create_dir_all(&media).unwrap();
    for (n, bytes) in [(1, "abc"), (2, "abc"), (3, "xyz")] {
        fs::write(media.join(format!("Costa Norte S01E0{n}.mp4")), bytes).unwrap();
    }
    fs::write(media.join("Costa Norte S01E01.es.srt"), "Prueba").unwrap();
    use gestormedia_core::inventory::*;
    let directory = media.to_string_lossy().into_owned();
    for line in io::stdin().lock().lines() {
        let arg: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let store = || Store::for_command(&dir).unwrap();
        let request = || {
            let r: RenamePreviewRequest = serde_json::from_value(arg["request"].clone()).unwrap();
            for item in &r.items {
                assert_eq!(
                    std::path::Path::new(&item.source_path).parent(),
                    Some(media.as_path())
                );
            }
            r
        };
        let v = match arg["cmd"].as_str().unwrap() {
            "list_drives" => {
                if !media.join("tvshow.nfo.bak").exists() {
                    fs::write(media.join("tvshow.NFO"),"<tvshow><title>Costa Norte</title><genre>Drama</genre><actor><name>Ana Pérez</name></actor></tvshow>").unwrap();
                    fs::write(media.join("tvshow.nfo.bak"), "respaldo").unwrap();
                }
                json!([{"root":directory,"label":"Prueba","total":10000,"free":5000,"network":false}])
            }
            "cleanup_search" => {
                fs::create_dir_all(media.join("A.trickplay")).unwrap();
                fs::write(media.join("A.trickplay/1.jpg"), "test").unwrap();
                fs::write(media.join("thumb.jpg"), "test").unwrap();
                json!(gestormedia_core::cleanup::search(
                    &media,
                    serde_json::from_value(arg["patterns"].clone()).unwrap(),
                    &|| true,
                    &|_, _, _| {}
                )
                .unwrap())
            }
            "inventory_scan" => json!(scan(
                &dir,
                directory.clone(),
                serde_json::from_value(arg["extensions"].clone()).unwrap(),
                arg["catalog"].as_bool().unwrap(),
                &|| true
            )
            .unwrap()),
            "read_fixture_routes" => serde_json::from_slice(
                &fs::read(dir.join("Biblioteca/Costa Norte/rutas.json")).unwrap(),
            )
            .unwrap(),
            "renamed_entries" => json!(gestormedia_core::shelf::renamed_entries(
                &dir,
                serde_json::from_value(arg["changes"].clone()).unwrap()
            )
            .unwrap()),
            "patch_routes" => json!(gestormedia_core::shelf::patch_routes(
                &dir,
                &dir.join("Biblioteca"),
                serde_json::from_value(arg["groups"].clone()).unwrap()
            )
            .unwrap()),
            "shelf_sync" => {
                let requests: Vec<gestormedia_core::shelf::Request> =
                    serde_json::from_value(arg["requests"].clone()).unwrap();
                let lib = dir.join("Biblioteca");
                for req in requests {
                    assert!(
                        req.series
                            && req
                                .locations
                                .iter()
                                .all(|l| l.path.starts_with(&media) && l.path.is_file())
                    );
                    let plan = gestormedia_core::shelf::plan(&lib, &req).unwrap();
                    gestormedia_core::shelf::apply(&dir, &lib, &req, &plan.fingerprint, None)
                        .unwrap();
                }
                json!([])
            }
            "local_poster" => {
                if arg["video"].is_null() {
                    json!(gestormedia_core::shelf::local_poster(
                        &dir.join("Biblioteca"),
                        arg["id"].as_str().unwrap(),
                        None,
                        "",
                        false
                    )
                    .unwrap())
                } else {
                    Value::Null
                }
            }
            "shelf_plan" => {
                let req: gestormedia_core::shelf::Request =
                    serde_json::from_value(arg["request"].clone()).unwrap();
                assert!(
                    req.series
                        && req
                            .locations
                            .iter()
                            .all(|l| l.path.parent() == Some(media.as_path()))
                );
                json!(gestormedia_core::shelf::plan(&dir.join("Biblioteca"), &req).unwrap())
            }
            "shelf_save" => {
                let req: gestormedia_core::shelf::Request =
                    serde_json::from_value(arg["request"].clone()).unwrap();
                assert!(
                    req.series
                        && req
                            .locations
                            .iter()
                            .all(|l| l.path.parent() == Some(media.as_path()))
                );
                json!(gestormedia_core::shelf::apply(
                    &dir,
                    &dir.join("Biblioteca"),
                    &req,
                    arg["fingerprint"].as_str().unwrap(),
                    arg["image"].as_str().map(str::to_owned)
                )
                .unwrap())
            }
            "inventory_page" => json!(pages(
                &dir,
                arg["source"].as_str(),
                arg["offset"].as_u64().unwrap() as usize,
                if arg["source"].is_null() { 0 } else { 2500 }
            )
            .unwrap()),
            "nfo_status" => json!(indexed_nfo(&dir).unwrap()),
            "cleanup_events" => json!(events(&dir).unwrap()),
            "inspect_video" => {
                json!({"height":1080,"codec":"H264","audio":["Español"],"seconds":3240})
            }
            "inventory_load" => json!(load(&dir).unwrap()),
            "imdb_ratings" => {
                let file = dir.join("title.ratings.tsv");
                fs::write(
                    &file,
                    "tconst\taverageRating\tnumVotes\ntt1234567\t8.2\t125\n",
                )
                .unwrap();
                ratings(
                    file.to_str().unwrap(),
                    serde_json::from_value(arg["ids"].clone()).unwrap(),
                )
                .unwrap()
            }
            "library_data" => json!(metadata(&dir, None, None).unwrap()),
            "save_metadata" => json!(save(
                &dir,
                serde_json::from_value(arg["updates"].clone()).unwrap()
            )
            .unwrap()),
            "cleanup_list" => json!(bins(&dir).unwrap()),
            "cleanup" => {
                let items: Vec<(String, String)> =
                    serde_json::from_value(arg["items"].clone()).unwrap();
                let action = arg["action"].as_str().unwrap();
                for (p, _) in &items {
                    assert!(
                        action == "restore"
                            || action == "stage"
                                && std::path::Path::new(p) == media.join("tvshow.NFO")
                    );
                }
                json!(clean(&dir, items, action).unwrap())
            }
            "scan_media_folder" => json!(scan_directory(&ScanOptions {
                directory: directory.clone(),
                recursive: false,
                extensions: serde_json::from_value(arg["options"]["extensions"].clone()).unwrap()
            })
            .unwrap()),
            "quarantine_copy" => {
                let path = arg["path"].as_str().unwrap();
                let keep = arg["keep"].as_str().unwrap();
                for p in [path, keep] {
                    assert_eq!(std::path::Path::new(p).parent(), Some(media.as_path()));
                }
                json!(store().quarantine(path, keep).unwrap())
            }
            "get_undo_history" => json!(store()
                .page(
                    arg["offset"].as_u64().unwrap() as usize,
                    arg["limit"].as_u64().unwrap() as usize
                )
                .unwrap()),
            "preview_rename" => json!(build_preview(&request())),
            "apply_rename" => json!(store().apply(&request()).unwrap()),
            "undo_last_rename" => json!(store().undo(arg["batchId"].as_str().unwrap()).unwrap()),
            "find_duplicates" => {
                json!(duplicates::compare(directory.clone(), true, || true).unwrap())
            }
            "get_template_presets" => json!(gestormedia_core::template::template_presets()),
            "get_modules" => json!(gestormedia_core::modules::registered_modules()),
            _ => Value::Null,
        };
        println!("{v}");
    }
    fs::remove_dir_all(dir).unwrap();
}
