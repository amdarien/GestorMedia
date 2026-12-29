use windows::{
    core::{w, PWSTR},
    Win32::Security::Credentials::*,
};
// This command only accesses the application's own TMDB token.
pub fn tmdb_token(action: String, token: Option<String>) -> Result<String, String> {
    if std::env::args().any(|a| a == "--isolated" || a == "--smoke") {
        return Err("Perfil de prueba".into());
    }
    let native = w!("GestorMedia/Nativo/TMDB/v1");
    let legacy = w!("GestorMedia/TMDB/v1");
    let present = |name| unsafe {
        let mut ptr = std::ptr::null_mut();
        if CredReadW(name, CRED_TYPE_GENERIC, None, &mut ptr).is_err() {
            return false;
        }
        CredFree(ptr.cast());
        true
    };
    let target = if cfg!(feature = "trial") {
        w!("GestorMedia/Prueba/TMDB/v1")
    } else if present(native) || !present(legacy) {
        native
    } else {
        legacy
    };
    unsafe {
        match action.as_str() {
            "store" => {
                let mut bytes = token.ok_or("Token vacío")?.into_bytes();
                if bytes.is_empty() || bytes.len() > 2500 || !bytes.iter().all(u8::is_ascii_graphic)
                {
                    return Err("Formato de token inválido".into());
                }
                let record = CREDENTIALW {
                    Type: CRED_TYPE_GENERIC,
                    TargetName: PWSTR(target.as_ptr() as *mut _),
                    UserName: PWSTR(w!("GestorMedia").as_ptr() as *mut _),
                    Persist: CRED_PERSIST_LOCAL_MACHINE,
                    CredentialBlobSize: bytes.len() as u32,
                    CredentialBlob: bytes.as_mut_ptr(),
                    ..Default::default()
                };
                let result = CredWriteW(&record, 0);
                bytes.fill(0);
                result.map_err(|e| e.to_string())?;
                Ok(String::new())
            }
            "load" => {
                let mut ptr = std::ptr::null_mut();
                CredReadW(target, CRED_TYPE_GENERIC, None, &mut ptr)
                    .map_err(|_| "No hay token guardado o Windows no permite leerlo")?;
                let record = &*ptr;
                let result = if record.CredentialBlobSize > 0 && !record.CredentialBlob.is_null() {
                    String::from_utf8(
                        std::slice::from_raw_parts(
                            record.CredentialBlob,
                            record.CredentialBlobSize as usize,
                        )
                        .to_vec(),
                    )
                    .map_err(|e| e.to_string())
                } else {
                    Err("Token vacío".into())
                };
                CredFree(ptr.cast());
                result
            }
            "forget" => {
                // The key saved by 1.x would be used again if only the current one were deleted.
                let names = if cfg!(feature = "trial") {
                    vec![target]
                } else {
                    vec![native, legacy]
                };
                let mut found = false;
                for name in names.into_iter().filter(|n| present(*n)) {
                    CredDeleteW(name, CRED_TYPE_GENERIC, None).map_err(|e| e.to_string())?;
                    found = true;
                }
                if !found {
                    return Err("No hay ninguna clave guardada.".into());
                }
                Ok(String::new())
            }
            _ => Err("Acción desconocida".into()),
        }
    }
}

use crate::store::Meta;
use serde_json::Value;
// TVmaze answers a search by ID with a redirect to the series. No other one is followed.
fn series_redirect(status: u16, location: &str) -> Option<&str> {
    let id = location.strip_prefix("https://api.tvmaze.com/shows/")?;
    (matches!(status, 301 | 302 | 307 | 308)
        && !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_digit()))
    .then_some(location)
}
// Removes the tags and the common entities of a TVmaze summary.
fn plain(html: &str) -> String {
    let mut text = regex::Regex::new("<[^>]+>")
        .unwrap()
        .replace_all(html, "")
        .into_owned();
    // The ampersand goes last so "&amp;lt;" does not become a tag.
    for (entity, value) in [
        ("&nbsp;", " "),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&apos;", "'"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ] {
        text = text.replace(entity, value);
    }
    text.trim().to_owned()
}
fn get(endpoint: &str, args: &[(&str, &str)], token: &str) -> Result<Value, String> {
    let mut url = url::Url::parse(endpoint).map_err(|_| "Consulta incorrecta")?;
    url.query_pairs_mut().extend_pairs(args);
    let key = token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit());
    if key {
        url.query_pairs_mut().append_pair("api_key", token);
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(18)))
        .max_redirects(0)
        .build()
        .into();
    let mut req = agent.get(url.as_str());
    if !key && !token.is_empty() {
        req = req.header("Authorization", format!("Bearer {token}"))
    }
    let mut response = req
        .call()
        .map_err(|_| "El proveedor no respondió. Comprueba la conexión y la clave de acceso.")?;
    let status = response.status().as_u16();
    let location = response.headers().get("location");
    if let Some(url) = location
        .and_then(|v| v.to_str().ok())
        .and_then(|v| series_redirect(status, v))
    {
        return get(url, &[], "");
    }
    if status != 200 {
        return Err("No se pudo consultar la ficha".into());
    }
    let text = response
        .body_mut()
        .with_config()
        .limit(5_000_000)
        .read_to_vec()
        .map_err(|_| "Respuesta incompleta")?;
    serde_json::from_slice(&text).map_err(|_| "Respuesta no reconocida".into())
}
fn field(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_owned()
}
fn list(v: &Value) -> String {
    v.as_array()
        .into_iter()
        .flatten()
        .take(20)
        .filter_map(|v| {
            v["person"]["name"]
                .as_str()
                .or(v["name"].as_str())
                .or(v.as_str())
        })
        .collect::<Vec<_>>()
        .join(", ")
}
fn select<'a>(
    rows: &'a Value,
    k: &str,
    title: &str,
    year: &str,
    date: &str,
) -> Result<&'a Value, String> {
    let found: Vec<_> = rows
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| {
            let r = if r["show"].is_object() { &r["show"] } else { r };
            field(r, k).to_lowercase() == title.to_lowercase()
                && (year.is_empty() || field(r, date).starts_with(year))
        })
        .collect();
    if found.len() != 1 {
        return Err("Sin coincidencia única. Corrige el título, el año o el ID de IMDb.".into());
    }
    Ok(found[0])
}
pub fn lookup(m: &Meta, series: bool, token: &str) -> Result<Meta, String> {
    let title = m.title.trim();
    if title.is_empty() {
        return Err("Escribe un título".into());
    }
    if !m.imdb.is_empty()
        && !m
            .imdb
            .strip_prefix("tt")
            .is_some_and(|n| (7..=10).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("ID de IMDb inválido".into());
    }
    if token.is_empty() {
        if !series {
            return Err("Añade tu clave de TMDB en Apariencia y ajustes para buscar películas".into());
        }
        let show = if m.imdb.is_empty() {
            let rows = get("https://api.tvmaze.com/search/shows", &[("q", title)], "")?;
            select(&rows, "name", title, &m.year, "premiered")?["show"].clone()
        } else {
            get(
                "https://api.tvmaze.com/lookup/shows",
                &[("imdb", &m.imdb)],
                "",
            )?
        };
        let id = show["id"].as_u64().ok_or("Serie no encontrada")?;
        let cast = get(&format!("https://api.tvmaze.com/shows/{id}/cast"), &[], "")?;
        return Ok(Meta {
            title: field(&show, "name"),
            year: field(&show, "premiered").chars().take(4).collect(),
            genre: list(&show["genres"]),
            cast: list(&cast),
            imdb: field(&show["externals"], "imdb"),
            plot: plain(&field(&show, "summary")),
            poster: crate::art::download(&field(&show["image"], "medium")).unwrap_or_default(),
            original: field(&show, "name"),
            source: "TVmaze".into(),
        });
    }
    let base = "https://api.themoviedb.org/3";
    let (kind, name, date) = if series {
        ("tv", "name", "first_air_date")
    } else {
        ("movie", "title", "release_date")
    };
    let id = if !m.imdb.is_empty() {
        let found = get(
            &format!("{base}/find/{}", m.imdb),
            &[("external_source", "imdb_id")],
            token,
        )?;
        found[format!("{kind}_results")][0]["id"].as_u64()
    } else {
        let found = get(
            &format!("{base}/search/{kind}"),
            &[("query", title), ("language", "es-ES")],
            token,
        )?;
        select(&found["results"], name, title, &m.year, date)?["id"].as_u64()
    }
    .ok_or("Sin coincidencias")?;
    let v = get(
        &format!("{base}/{kind}/{id}"),
        &[
            ("language", "es-ES"),
            ("append_to_response", "credits,external_ids"),
        ],
        token,
    )?;
    if field(&v, name).is_empty() {
        return Err("Ficha incompleta".into());
    }
    Ok(Meta {
        title: field(&v, name),
        genre: list(&v["genres"]),
        cast: list(&v["credits"]["cast"]),
        year: field(&v, date).chars().take(4).collect(),
        plot: field(&v, "overview"),
        imdb: field(&v["external_ids"], "imdb_id"),
        poster: v["poster_path"]
            .as_str()
            .and_then(|path| {
                crate::art::download(&format!("https://image.tmdb.org/t/p/w342{path}"))
            })
            .unwrap_or_default(),
        original: field(
            &v,
            if series {
                "original_name"
            } else {
                "original_title"
            },
        ),
        source: "TMDB".into(),
    })
}
pub fn initial(title: &str) -> Meta {
    let mut m = Meta {
        title: title.into(),
        ..Default::default()
    };
    if let Some((name, year)) = title.trim_end_matches(')').rsplit_once(" (") {
        if year.len() == 4 && year.parse::<u32>().is_ok() {
            m.title = name.into();
            m.year = year.into()
        }
    }
    m
}
#[test]
fn only_follows_tvmaze_series() {
    let ok = "https://api.tvmaze.com/shows/82";
    assert_eq!(series_redirect(301, ok), Some(ok));
    assert!(series_redirect(200, ok).is_none());
    for url in [
        "http://api.tvmaze.com/shows/82",
        "https://api.tvmaze.com/shows/",
        "https://api.tvmaze.com/shows/82@example.com",
        "https://api.tvmaze.com.example.com/shows/82",
        "/shows/82",
    ] {
        assert!(series_redirect(301, url).is_none(), "{url}");
    }
}
#[test]
fn plain_summaries() {
    assert_eq!(
        plain("<p><b>Mar &amp; cielo</b> &quot;uno&quot; &amp;lt;b&amp;gt;</p>"),
        "Mar & cielo \"uno\" &lt;b&gt;"
    );
}
#[test]
#[ignore = "Consulta TVmaze por Internet"]
fn series_by_imdb() {
    let show = get(
        "https://api.tvmaze.com/lookup/shows",
        &[("imdb", "tt0944947")],
        "",
    )
    .unwrap();
    assert_eq!(show["id"], 82);
}
#[test]
fn ambiguity() {
    let rows = serde_json::json!([{"title":"Sol","date":"1999-01-01"},{"title":"Sol","date":"2002-03-10"}]);
    assert!(select(&rows, "title", "Sol", "", "date").is_err());
    assert_eq!(
        select(&rows, "title", "Sol", "2002", "date").unwrap()["date"],
        "2002-03-10"
    );
    assert_eq!(initial("211 (2018)").title, "211");
}
