use super::*;
use renamer::RenameBatchRecord;
use rusqlite::{Connection, OpenFlags};
use std::{io::Write, path::Path};

#[derive(Default)]
pub struct Journal {
    pub open: bool,
    legacy: bool,
    offset: usize,
    total: usize,
    rows: Vec<(String, RenameBatchRecord)>,
    error: String,
}

fn read(file: &Path, offset: usize) -> store::Result<(usize, Vec<(String, RenameBatchRecord)>)> {
    if !file.try_exists()? {
        return Ok((0, Vec::new()));
    }
    let db = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let total = db.query_row("SELECT count(*) FROM batches", [], |r| r.get(0))?;
    let mut q=db.prepare("SELECT datetime(json_extract(payload,'$.timestampUnix'),'unixepoch','localtime'),payload FROM batches ORDER BY seq DESC LIMIT 10 OFFSET ?")?;
    let mut rows = Vec::new();
    for row in q.query_map([offset], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })? {
        let (date, json) = row?;
        rows.push((date, serde_json::from_str(&json)?));
    }
    Ok((total, rows))
}

fn csv(batch: &RenameBatchRecord, path: &Path) -> store::Result<()> {
    if path
        .extension()
        .is_none_or(|s| !s.eq_ignore_ascii_case("csv"))
    {
        return Err("Usa un nombre con extensión .csv".into());
    }
    let mut file = std::fs::File::create_new(path)?;
    writeln!(file, "\u{feff}Original;Nuevo\r")?;
    let quote = |s: &str| {
        format!(
            "\"{}{}\"",
            if s.trim_start().starts_with(['=', '+', '-', '@']) {
                "'"
            } else {
                ""
            },
            s.replace('"', "\"\"")
        )
    };
    for op in &batch.operations {
        writeln!(file, "{};{}\r", quote(&op.from_path), quote(&op.to_path))?;
    }
    file.sync_all()?;
    Ok(())
}

impl Journal {
    pub fn undo_latest(&self) -> Option<(String, String)> {
        if self.legacy || self.offset != 0 {
            return None;
        }
        let (_, batch) = self.rows.first()?;
        if batch.operations.is_empty() && batch.pattern == "Avisos de capítulos pendientes" {
            return Some((
                batch.batch_id.clone(),
                "Retirar los TXT creados por este lote. Se conservarán los que hayas editado."
                    .into(),
            ));
        }
        let first = batch.operations.first()?;
        Some((
            batch.batch_id.clone(),
            format!(
                "Restaurar {} archivos. Primer cambio\n{}\n→ {}",
                batch.operations.len(),
                first.to_path,
                first.from_path
            ),
        ))
    }
    pub fn load(&mut self, legacy: bool, offset: usize) {
        self.open = true;
        self.legacy = legacy;
        self.offset = offset;
        self.error.clear();
        self.rows.clear();
        self.total = 0;
        let mut root = data();
        if legacy {
            root.pop();
        }
        match read(&root.join("library.sqlite3"), offset) {
            Ok((n, rows)) => {
                self.rows = rows;
                self.total = n;
            }
            Err(e) => self.error = format!("No se pudo leer el historial. {e}"),
        }
    }
}
impl Desktop {
    pub fn journal_ui(&mut self, ui: &mut Ui) {
        let j = &mut self.journal;
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(!j.legacy, "Versión 2").clicked() {
                j.load(false, 0);
            }
            if ui.selectable_label(j.legacy, "Archivo 1.x").clicked() {
                j.load(true, 0);
            }
            muted(ui, format!("{} lotes", j.total));
            if j.offset > 0 && ui.button("Anterior").clicked() {
                j.load(j.legacy, j.offset - 10)
            }
            if j.offset + 10 < j.total && ui.button("Siguiente").clicked() {
                j.load(j.legacy, j.offset + 10)
            }
        });
        if j.legacy {
            muted(
                ui,
                "El historial anterior se abre en modo de lectura. Puedes exportar cada lote.",
            )
        }
        if !j.error.is_empty() {
            ui.colored_label(palette().error, &j.error);
        } else if j.rows.is_empty() {
            muted(ui, "Los lotes aparecerán aquí después de renombrar.")
        }
        ScrollArea::vertical()
            .id_salt(("history", j.legacy, j.offset))
            .show(ui, |ui| {
                for (i, (date, b)) in j.rows.iter().enumerate() {
                    let n = b.operations.len();
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(date);
                            if n == 0 {
                                muted(ui, &b.pattern);
                            } else {
                                muted(ui, format!("{n} archivos"));
                            }
                            if ui.button("Exportar CSV").clicked() {
                                if let Some(p) = rfd::FileDialog::new()
                                    .set_file_name("Lote.csv")
                                    .add_filter("CSV", &["csv"])
                                    .save_file()
                                {
                                    self.status = match csv(b, &p) {
                                        Ok(()) => "CSV guardado".into(),
                                        Err(e) => {
                                            format!("No se guardó el CSV. Usa un nombre nuevo. {e}")
                                        }
                                    };
                                }
                            }
                            if !j.legacy
                                && j.offset == 0
                                && i == 0
                                && ui.button("Deshacer lote").clicked()
                            {
                                if let Some(info) = j.undo_latest() {
                                    self.undo_info = Some(info);
                                    self.confirm = Some(true);
                                }
                            }
                        });
                        ui.add(
                            Label::new(RichText::new(&b.pattern).color(palette().dim)).truncate(),
                        );
                        CollapsingHeader::new("Ver cambios")
                            .id_salt(&b.batch_id)
                            .show(ui, |ui| {
                                for op in &b.operations {
                                    ui.add(Label::new(&op.from_path).truncate())
                                        .on_hover_text(&op.from_path);
                                    ui.add(
                                        Label::new(
                                            RichText::new(&op.to_path).color(palette().accent),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(&op.to_path);
                                    ui.separator();
                                }
                            });
                    });
                }
            });
    }
}

#[cfg(test)]
#[test]
fn previous_history_is_read_only() {
    let path = std::env::temp_dir().join(format!("gm-log-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let file = path.join("library.sqlite3");
    let db = Connection::open(&file).unwrap();
    db.execute_batch("CREATE TABLE batches(seq INTEGER PRIMARY KEY,payload TEXT)")
        .unwrap();
    db.execute("INSERT INTO batches(payload) VALUES(?)",[r#"{"batchId":"id","timestampUnix":1000,"pattern":"a","operations":[{"fromPath":"=formula","toPath":"nuevo"}]}"#]).unwrap();
    drop(db);
    let before = std::fs::read(&file).unwrap();
    let (n, rows) = read(&file, 0).unwrap();
    assert_eq!(n, 1);
    let out = path.join("export.csv");
    csv(&rows[0].1, &out).unwrap();
    assert!(csv(&rows[0].1, &out).is_err());
    assert!(std::fs::read_to_string(&out).unwrap().contains("'=formula"));
    assert_eq!(before, std::fs::read(&file).unwrap());
    std::fs::remove_dir_all(path).unwrap();
}
