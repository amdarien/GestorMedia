import {historyPage} from "../../history";
import { invoke } from "@tauri-apps/api/core";
import { useRef, useState } from "react";
import { Bookmark, History, X } from "lucide-react";
import type { RenameBatchRecord, RenamePreviewRequest } from "../../types/media";

type Rules = Pick<RenamePreviewRequest, "pattern" | "prefix" | "suffix" |
  "findText" | "replaceText" | "caseMode" | "numberingMode" | "startNumber" |
  "useBatchName" | "useBatchSeason">;
type Profile = { name: string; rules: Rules };
const key = "gestormedia.rules.v2";

function loadProfiles(): Profile[] {
  try {
    const current = localStorage.getItem(key);
    const data = JSON.parse(current ?? localStorage.getItem("gestormedia.rules.v1") ?? "[]");
    const saved: Profile[] = Array.isArray(data) ? data.filter(p => typeof p?.name === "string" &&
      typeof p.rules?.pattern === "string") : [];
    if (current !== null) return saved;
    // Preserve unpadded numbers in profiles made before the shorthand was added.
    for (const {rules} of saved) {
      rules.pattern = rules.pattern.replace(/\{(temp|cap|num)\}/gi, "{$1:1}")
        .replace(/\{(temp|cap|num):02\}/gi, "{$1}");
    }
    const templates = [
      ["Prefijo T/C", "T{temp}-C{cap}-{nombre}.{ext}"],
      ["Plex / Kodi", "S{temp}E{cap} - {nombre}.{ext}"],
      ["Capítulo y nombre", "{cap} - {nombre}.{ext}"],
      ["Nombre y capítulo", "{nombre} - Cap {cap}.{ext}"],
    ];
    for (const [label, pattern] of templates) {
      let name = label;
      while (saved.some(p => p.name.toLowerCase() === name.toLowerCase())) name += " (base)";
      saved.push({name, rules: {pattern, prefix:"", suffix:"", findText:"", replaceText:"",
        useBatchName:true, useBatchSeason:true, caseMode:"smart_title", numberingMode:"detected_or_sequential", startNumber:1}});
    }
    return saved;
  } catch { return []; }
}

function validProfile(p: Profile) {
  const r=p?.rules;
  return typeof p?.name==="string" && p.name.trim() && p.name.length<=100 && r &&
    [r.pattern,r.prefix,r.suffix,r.findText,r.replaceText].every(v=>typeof v==="string"&&v.length<1024)
    && !!r.pattern.trim() && ["original","smart_title","upper","lower"].includes(r.caseMode)
    && ["detected_or_sequential","sequential_only"].includes(r.numberingMode)
    && Number.isInteger(r.startNumber) && r.startNumber>=0 && r.startNumber<=999999
    && typeof r.useBatchName==="boolean" && typeof r.useBatchSeason==="boolean";
}

export function BatchTools({ rules, apply }: {
  rules: Rules;
  apply: (rules: Rules) => void;
}) {
  const [history,setHistory]=useState<RenameBatchRecord[]>([]);
  const [total,setTotal]=useState(0);
  const [offset,setOffset]=useState(0);
  const [loading,setLoading]=useState(false);
  const [historyError,setHistoryError]=useState("");
  const requestId=useRef(0);
  async function loadPage(start:number){
    const id=++requestId.current;
    setLoading(true);setHistoryError("");setExpanded("");
    try{
      const [count,rows]=await historyPage(start,20);
      if(id!==requestId.current)return;
      setTotal(count);setHistory(rows);setOffset(start);
    }catch(e){if(id===requestId.current)setHistoryError(String(e))}
    finally{if(id===requestId.current)setLoading(false)}
  }
  const [expanded,setExpanded] = useState("");
  const dialog = useRef<HTMLDialogElement>(null);
  const [profiles, setProfiles] = useState(loadProfiles);
  const [name, setName] = useState("");
  const [error, setError] = useState("");
  const save = (next: Profile[]) => {
    try {
      localStorage.setItem(key, JSON.stringify(next));
      setProfiles(next);
      setName("");
      setError("");
    } catch { setError("No se pudieron guardar los perfiles en este equipo."); }
  };
  const picker=useRef<HTMLInputElement>(null);
  async function importProfiles(file:File){
    try {
      if(file.size>2000000) throw Error();
      const data:Profile[]=JSON.parse(await file.text());
      if(!Array.isArray(data)||!data.every(validProfile))throw Error();
      const names=new Set(profiles.map(p=>p.name.toLowerCase()));
      const added=data.filter(p=>{
        const key=p.name.toLowerCase();
        if(names.has(key)) return false;
        names.add(key); return true;
      });
      if(added.length) save([...profiles,...added]);
      else setError("Todos los perfiles ya existen.");
    }catch {setError("Elige un JSON de perfiles válido de hasta 2 MB.");}
  }
  return <>
    <div className="batch-tools">
      <details>
        <summary><Bookmark size={15}/> Mis perfiles · {profiles.length}</summary>
        <p>Guarda la plantilla, los ajustes de texto y la numeración. El nombre y la temporada se toman de cada lote.</p>
        <form onSubmit={e => {
          e.preventDefault();
          if (!name.trim() || !rules.pattern.trim()) return;
          if (profiles.some(p => p.name.toLowerCase() === name.trim().toLowerCase())) {
            setError("Ya existe ese perfil. Elige otro nombre.");
            return;
          }
          save([...profiles, {name: name.trim(), rules}]);
        }}>
          <input aria-label="Nombre del perfil" placeholder="Nombre del perfil" maxLength={60}
            value={name} onChange={e => setName(e.target.value)}/>
          <button className="btn" disabled={!name.trim() || !rules.pattern.trim()}>Guardar reglas</button>
        </form>
        <div className="batch-options">
          <button className="btn" onClick={async()=>{
            try{setError("Copia guardada en "+await invoke<string>("export_profiles",{data:JSON.stringify(profiles,null,2)}));}
            catch(e){setError(String(e));}
          }}>Exportar a Descargas</button>
          <button className="btn" onClick={()=>picker.current?.click()}>Importar JSON</button>
          <input hidden ref={picker} type="file" accept=".json" onChange={e=>{
            const file=e.target.files?.[0]; if(file) void importProfiles(file); e.target.value="";
          }}/>
        </div>
        {error && <p role="alert">{error}</p>}
        {profiles.map(p => <div className="profile-row" key={p.name}>
          <strong>{p.name}</strong><code>{p.rules.pattern}</code>
          <button className="btn" onClick={() => apply(p.rules)}>Usar</button>
          <button className="btn" aria-label={"Quitar perfil " + p.name}
            onClick={() => save(profiles.filter(item => item !== p))}><X size={15}/></button>
        </div>)}
      </details>
      <button className="btn" onClick={() => {dialog.current?.showModal(); void loadPage(0);}}>
        <History size={15}/> Historial de lotes
      </button>
    </div>
    <dialog onClose={() => {requestId.current++; setHistory([]); setTotal(0); setExpanded("");}} className="batch-history" ref={dialog} aria-label="Historial de lotes">
      <header><strong>Historial de lotes</strong>
        <button className="btn" onClick={() => dialog.current?.close()}>Cerrar</button>
      </header>
      {loading&&<p>Cargando historial…</p>}
      {historyError&&<p role="alert">{historyError}</p>}
      {!loading&&!historyError&&!total&&<p>Aquí aparecerán los lotes registrados.</p>}
      {total>20&&<div className="topbar">
        <button className="btn" disabled={loading||offset===0} onClick={()=>loadPage(offset-20)}>Anterior</button>
        <span>{offset+1}–{offset+history.length} de {total}</span>
        <button className="btn" disabled={loading||offset+20>=total} onClick={()=>loadPage(offset+20)}>Siguiente</button>
      </div>}
      {!loading && history.map((batch, i) => <details key={batch.batchId} open={expanded === batch.batchId}>
        <summary onClick={e => {e.preventDefault(); setExpanded(expanded === batch.batchId ? "" : batch.batchId);}}>{batch.pattern==="Cuarentena" && "Cuarentena · "}{!batch.operations[0]?.signature ? "Solo consulta · " : offset+i === 0 ? "Último lote · " : ""}{new Date(batch.timestampUnix * 1000).toLocaleString("es-ES")} · {batch.operations.length} archivos</summary>
        {expanded === batch.batchId && batch.operations.map(op => <p key={op.fromPath}>{op.fromPath}<br/><strong>→ {op.toPath}</strong></p>)}
      </details>)}
    </dialog>
  </>;
}
