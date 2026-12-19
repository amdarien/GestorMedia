import {afterMovement} from "./Shelf";
import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {open} from "@tauri-apps/plugin-dialog";
import {confirm} from "../confirm";
import { CopyCheck, FolderOpen, Search } from "lucide-react";

type Report = {warnings:string[]; scanned: number; groups: {bytes: number; paths: string[]}[]};
const size = (n: number) => n < 1048576 ? n.toLocaleString("es-ES") + " B" :
  (n / 1048576).toLocaleString("es-ES", {maximumFractionDigits: 2}) + " MiB";

export function Duplicates() {
  const [directories, setDirectories] = useState<string[]>([]);
  const [recursive, setRecursive] = useState(true);
  const [busy, setBusy] = useState(false);
  const [report, setReport] = useState<Report | null>(null);
  const [error, setError] = useState("");
  const [limit, setLimit] = useState(40);
  const [notice,setNotice]=useState("");
  const [moving,setMoving]=useState(false);
  const [last,setLast]=useState("");
  async function move(path:string,keep:string){
    if(!await confirm(`Se moverá a .GestorMedia-Cuarentena en su carpeta de origen:\n${path}\n\nSe conservará:\n${keep}\n\nPuedes restaurarla desde el historial en orden inverso.`,{title:"Confirmar cuarentena",okLabel:"Mover",cancelLabel:"Cancelar"}))return;
    setMoving(true);setError("");setNotice("");
    try{
      const id=await invoke<string>("quarantine_copy",{path,keep});
      setLast(id);setReport(null);setNotice("Copia en cuarentena. Vuelve a analizar para actualizar la lista.");
      const warning=await afterMovement();if(warning)setError(warning);
      window.dispatchEvent(new Event("media-changed"));
    }catch(e){setError(String(e));}finally{setMoving(false);}
  }
  async function restore(){
    setMoving(true);setError("");
    try{
      await invoke("undo_last_rename",{batchId:last});
      setLast("");setReport(null);setNotice("Copia restaurada.");
      const warning=await afterMovement();if(warning)setError(warning);
      window.dispatchEvent(new Event("media-changed"));
    }catch(e){setError(String(e));}finally{setMoving(false);}
  }
  async function select() {
    try {
      const path = await open({ directory: true, multiple: true });
      if (path) {
        setDirectories(prev=>[...new Set([...prev,...(Array.isArray(path)?path:[path])])]);
        setReport(null);
        setError("");
      }
    } catch (err) { setError(String(err)); }
  }
  async function run() {
    setBusy(true);
    setReport(null);
    setError("");
    setLimit(40);
    try {
      setReport(await invoke<Report>("find_duplicates", {directories, recursive}));
    } catch (err) { setError(String(err)); }
    finally { setBusy(false); }
  }
  return <section className="renamer-layout" inert={moving}>
    <header>
      <h1 className="page-title">Buscador de duplicados</h1>
      <p className="page-subtitle">Compara el contenido completo de vídeos del mismo tamaño. Selecciona las carpetas y analiza sus vídeos.</p>
    </header>
    <div className="panel">
      <div className="topbar">
        <button className="btn" onClick={select} disabled={busy}><FolderOpen size={16}/> Elegir carpeta</button>
        <label className="checkbox-inline"><input type="checkbox" checked={recursive} disabled={busy}
          onChange={e => {setReport(null); setRecursive(e.target.checked);}}/> Incluir subcarpetas</label>
        {busy ? <button className="btn" onClick={() => invoke("cancel_duplicates")}>Cancelar</button> :
          <button className="btn btn-primary" disabled={!directories.length} onClick={run}><Search size={16}/> Analizar vídeos</button>}
      </div>
      <details className="quarantine-help"><summary>Cómo recuperar una copia</summary><p className="page-subtitle">La cuarentena mueve una copia a .GestorMedia-Cuarentena junto al archivo. No libera espacio. Después de cerrar, usa Deshacer lote en Renombrador en orden inverso.</p></details>
      {directories.map(d=><div className="topbar dup-row" key={d}><p className="dup-path">{d}</p>
        <button className="btn" disabled={busy} onClick={()=>{setDirectories(ds=>ds.filter(p=>p!==d));setReport(null)}}>Quitar</button></div>)}
    </div>
    {moving && <p>Verificando archivos…</p>}
    {notice && <div className="alert-banner alert-info">{notice}{last && <button className="btn" onClick={restore}>Restaurar copia</button>}</div>}
    {error && <div className="alert-banner alert-error" role="alert">{error}</div>}
    {report ? <>
      {!!report.warnings.length && <details><summary>Acceso incompleto · {report.warnings.length} avisos</summary>{report.warnings.join(" · ")}</details>}
      <div className="topbar" role="status">
        <strong>{report.groups.length === 1 ? "1 grupo de duplicados" : report.groups.length ? report.groups.length + " grupos de duplicados" : "Sin duplicados"}</strong>
        <span className="page-subtitle">{report.scanned === 1 ? "1 vídeo revisado" : report.scanned + " vídeos revisados"} · {size(report.groups.reduce((n,g) => n + g.bytes * (g.paths.length - 1), 0))} en copias adicionales</span>
      </div>
      {report.groups.slice(0,limit).map((g,i) => <article className="panel" key={i}>
        <strong>Grupo {i+1} · {g.paths.length} archivos idénticos · {size(g.bytes)} cada uno</strong>
        {g.paths.map((path,i) => <div className="topbar dup-row" key={path}><p className="dup-path">{path}</p>
          <button className="btn" onClick={()=>move(path,g.paths[i===0?1:0])}>Mover a cuarentena</button></div>)}
      </article>)}
      {report.groups.length > limit && <button className="btn" onClick={() => setLimit(limit + 40)}>Mostrar más</button>}
    </> : <div className="empty-state" role="status">
      <div className="empty-icon"><CopyCheck size={26}/></div>
      {busy ? "Analizando vídeos… La comparación puede tardar varios minutos." : "Añade una o varias carpetas para localizar copias exactas."}
    </div>}
  </section>;
}
