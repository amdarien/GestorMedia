use gestormedia_core::{
    history::signature,
    inventory,
    shelf::{self, Location, Request},
};
use std::fs;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Sync + Send>>;
#[test]
fn protected_install_and_film() -> Result<()> {
    let base = std::env::current_dir()?.join(uuid::Uuid::new_v4().to_string());
    let home = base.join("Programa");
    let legacy = base.join("Anterior");
    let media = base.join("Descargas");
    fs::create_dir_all(&home)?;
    fs::create_dir(&legacy)?;
    fs::create_dir(&media)?;
    inventory::save(&legacy, vec![("fav".into(), "true".into())])?;
    shelf::protect(&home)?;
    let data = shelf::initialize(&home, &legacy)?;
    assert_eq!(inventory::metadata(&data, None, None)?.len(), 1);
    assert_eq!(inventory::metadata(&legacy, None, None)?.len(), 1);
    let library = home.join("Biblioteca");
    let protected = library.join("prueba.nfo");
    fs::write(&protected, "original")?;
    assert!(inventory::scan(
        &data,
        home.to_string_lossy().into(),
        vec!["nfo".into()],
        false,
        &|| true
    )
    .is_err());
    assert!(inventory::scan(
        &data,
        base.to_string_lossy().into(),
        vec!["nfo".into()],
        false,
        &|| true
    )?
    .entries
    .is_empty());
    assert_eq!(
        inventory::clean(
            &data,
            vec![(protected.to_string_lossy().into(), "".into())],
            "stage"
        )?
        .len(),
        1
    );
    assert_eq!(fs::read_to_string(&protected)?, "original");
    let path = media.join("The Sea.mkv");
    fs::write(&path, b"video")?;
    fs::write(media.join("The Sea.es.srt"), "subtitle")?;
    fs::write(media.join("Other.es.srt"), "other")?;
    let mut req: Request = serde_json::from_value(
        serde_json::json!({"id":"film","series":false,"original":"The Sea","title":"El mar","genre":"Drama","cast":"A & B","year":"2000","director":"A","plot":"<plot>","imdb":"","keep":false,"locations":[]}),
    )?;
    req.locations.push(Location {
        stamp: signature(&path)?,
        path: path.clone(),
        season: None,
        episode: None,
    });
    let plan = shelf::plan(&library, &req)?;
    assert_eq!(plan.folder, media.join("The Sea - El mar"));
    assert_eq!(plan.moves.len(), 2);
    assert!(path.is_file());
    assert!(shelf::apply(&data, &library, &req, "bad", None).is_err());
    assert!(shelf::apply(
        &data,
        &library,
        &req,
        &plan.fingerprint,
        Some("Zm9v".into())
    )
    .is_err());
    assert!(path.is_file());
    shelf::apply(&data,&library,&req,&plan.fingerprint,Some("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/aZkAAAAASUVORK5CYII=".into()))?;
    assert_eq!(fs::read(plan.folder.join("The Sea.mkv"))?, b"video");
    assert!(plan.folder.join("The Sea.es.srt").is_file());
    assert!(media.join("Other.es.srt").is_file());
    assert!(plan.folder.join("poster.png").is_file());
    let text = fs::read_to_string(&plan.nfo)?;
    assert!(text.contains("&lt;plot&gt;") && text.contains("A &amp; B"));
    req.locations[0].path = plan.folder.join("The Sea.mkv");
    let same = shelf::plan(&library, &req)?;
    assert!(same.existing && same.moves.is_empty());
    shelf::apply(&data, &library, &req, &same.fingerprint, None)?;
    assert_eq!(text, fs::read_to_string(&same.nfo)?);
    fs::remove_dir_all(base)?;
    Ok(())
}
#[test]
fn preserve_assets() -> Result<()> {
    let dir = std::env::current_dir()?.join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&dir)?;
    let library = dir.join("Biblioteca");
    let file = dir.join("A.mp4");
    fs::write(&file, "video")?;
    fs::write(dir.join("A.nfo"), "custom")?;
    fs::write(dir.join("poster.jpg"), "artwork")?;
    let req: Request = serde_json::from_value(
        serde_json::json!({"id":"1","series":false,"title":"A","original":"A","year":"","cast":"","director":"","plot":"","genre":"","imdb":"","keep":false,"locations":[{"path":file,"stamp":signature(&file)?}]}),
    )?;
    let p = shelf::plan(&library, &req)?;
    assert_eq!(p.moves.len(), 3);
    shelf::apply(&dir, &library, &req, &p.fingerprint, None)?;
    assert_eq!(fs::read_to_string(p.folder.join("A.nfo"))?, "custom");
    assert_eq!(fs::read_to_string(p.folder.join("poster.jpg"))?, "artwork");
    fs::remove_dir_all(dir)?;
    Ok(())
}
#[test]
fn exclude_other_installations() -> Result<()> {
    let root = std::env::current_dir()?.join(uuid::Uuid::new_v4().to_string());
    let other = root.join("GestorMedia-1.8.0");
    let series = other.join("Biblioteca").join("Demo");
    fs::create_dir_all(&series)?;
    fs::write(other.join("GestorMedia.exe"), "fixture")?;
    let nfo = series.join("tvshow.nfo");
    fs::write(&nfo, "original")?;
    fs::write(root.join("movie.nfo"), "outside")?;
    let snapshot = inventory::scan(
        &root,
        root.to_string_lossy().into(),
        vec!["nfo".into()],
        false,
        &|| true,
    )?;
    assert_eq!(snapshot.entries.len(), 1);
    assert_eq!(snapshot.entries[0].file.stem, "movie");
    assert!(inventory::scan(
        &root,
        series.to_string_lossy().into(),
        vec!["nfo".into()],
        false,
        &|| true
    )
    .is_err());
    assert_eq!(
        inventory::clean(
            &root,
            vec![(nfo.to_string_lossy().into(), signature(&nfo)?)],
            "stage"
        )?
        .len(),
        1
    );
    assert_eq!(fs::read_to_string(nfo)?, "original");
    fs::remove_dir_all(root)?;
    Ok(())
}
