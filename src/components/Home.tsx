import {useEffect,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {Wand2,CopyCheck,FolderTree} from "lucide-react";
import type {RenameBatchRecord} from "../types/media";

export function Home({go}:{go:(id:string)=>void}){
  const [history,setHistory]=useState<RenameBatchRecord[]>([]);
  const [error,setError]=useState("");
  useEffect(()=>{invoke<RenameBatchRecord[]>("get_undo_history").then(setHistory).catch(e=>setError(String(e)));},[]);
  return <section className="renamer-layout library">
    <header><h1 className="page-title">Inicio</h1><p className="page-subtitle">GestorMedia · Herramientas locales para tu colección</p></header>
    <div className="metrics shortcuts">
      <button className="panel" onClick={()=>go("renamer")}><Wand2/><strong>Renombrar</strong>Organiza series por temporada y vincula subtítulos.</button>
      <button className="panel" onClick={()=>go("duplicates")}><CopyCheck/><strong>Comparar</strong>Localiza copias idénticas entre carpetas.</button>
      <button className="panel" onClick={()=>go("library")}><FolderTree/><strong>Revisar</strong>Detecta capítulos ausentes y consulta propiedades.</button>
    </div>
    <div className="panel"><h2>Actividad reciente</h2>
      {error?<p role="alert">{error}</p>:<>
        <p className="page-subtitle">{history.length} lotes en el historial · {history.reduce((n,b)=>n+b.operations.length,0)} cambios registrados</p>
        {!history.length && <p>Aquí aparecerán tus últimos renombrados.</p>}
        {history.slice(-5).reverse().map(b=><div className="audit-row" key={b.batchId}>
          <strong>{new Date(b.timestampUnix*1000).toLocaleString("es-ES")} · {b.operations.length} archivos</strong>
          <code>{b.pattern}</code><span>{b.operations[0]?.toPath}</span>
        </div>)}
      </>}
    </div>
  </section>
}
