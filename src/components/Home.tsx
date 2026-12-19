import {historyPage} from "../history";
import {useEffect,useState} from "react";
import {Wand2,LibraryBig,HardDrive} from "lucide-react";
import type {RenameBatchRecord} from "../types/media";

export function Home({go}:{go:(id:string)=>void}){
  const [history,setHistory]=useState<RenameBatchRecord[]>([]);
  const [count,setCount]=useState(0);
  const [error,setError]=useState("");
  useEffect(()=>{historyPage(0,5).then(([total,rows])=>{setCount(total);setHistory(rows)}).catch(e=>setError(String(e)));},[]);
  return <section className="renamer-layout library">
    <header><h1 className="page-title">Inicio</h1><p className="page-subtitle">GestorMedia · Herramientas locales para tu colección</p></header>
    <div className="metrics shortcuts">
      <button className="panel" onClick={()=>go("renamer")}><Wand2/><strong>Renombrar</strong>Organiza series por temporada y vincula subtítulos.</button>
      <button className="panel" onClick={()=>go("catalog")}><LibraryBig/><strong>Explorar la colección</strong>Encuentra películas, series y temporadas.</button>
      <button className="panel" onClick={()=>go("disks")}><HardDrive/><strong>Añadir ubicaciones</strong>Elige qué carpetas incluir en el catálogo.</button>
    </div>
    <div className="panel"><h2>Actividad reciente</h2>
      {error?<p role="alert">{error}</p>:<>
        <p className="page-subtitle">{count} lotes en el historial · Últimos {history.length}</p>
        {!history.length && <p>Aquí aparecerán tus últimos renombrados.</p>}
        {history.map(b=><div className="audit-row" key={b.batchId}>
          <strong>{new Date(b.timestampUnix*1000).toLocaleString("es-ES")} · {b.operations.length} archivos</strong>
          <code>{b.pattern}</code><span>{b.operations[0]?.toPath}</span>
        </div>)}
      </>}
    </div>
  </section>
}
