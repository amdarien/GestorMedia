import {useState,useMemo,useRef} from "react";
import {invoke} from "@tauri-apps/api/core";
import {open} from "@tauri-apps/plugin-dialog";
import {FolderOpen,Search,Clapperboard} from "lucide-react";
import {groupFiles,video,associated,subtitles,audit} from "../library";
import type {ScanResult,ScannedFile} from "../types/media";

const size=(n:number)=>n<1048576?n.toLocaleString("es-ES")+" B":(n/1048576).toLocaleString("es-ES",{maximumFractionDigits:1})+" MiB";
type VideoInfo={codec:string|null;fps:number|null;audio:string[];width:number;height:number;seconds:number;bps:number};
export function Library(){
 const [scan,setScan]=useState<ScanResult|null>(null);
 const [busy,setBusy]=useState(false);
 const [error,setError]=useState("");
 const [filter,setFilter]=useState("all");
 const [query,setQuery]=useState("");
 const [limit,setLimit]=useState(40);
 const [info,setInfo]=useState("");
 const [selected,setSelected]=useState("");
 const current=useRef(0);
 const groups=useMemo(()=>groupFiles(scan?.files??[]),[scan]);
 const episodes=useMemo(()=>audit(groups.videos),[groups]);
 const noSubs=(f:ScannedFile)=>!groups.links.get(f.id)?.some(s=>subtitles.includes(s.extension.toLowerCase()));
 async function load(dir?:string){
   try{
     const directory=dir??await open({directory:true,multiple:false});
     if(!directory||typeof directory!=="string")return;
     current.current++;
     setBusy(true);setError("");setScan(null);setSelected("");setLimit(40);setQuery("");setFilter("all");
     setScan(await invoke<ScanResult>("scan_media_folder",{options:{directory,recursive:true,extensions:[...video,...associated]}}));
   }catch(e){setError(String(e))}finally{setBusy(false)}
 }
 async function inspect(f:ScannedFile){
   const id=++current.current;
   setSelected(f.id);setInfo("Leyendo propiedades…");
   try{
     const v=await invoke<VideoInfo>("inspect_video",{path:f.fullPath});
     if(id!==current.current)return;
     const details=[v.codec,v.fps?v.fps.toFixed(2)+" fps":"",...v.audio,v.width&&v.height?`${v.width} × ${v.height}`:"",v.seconds?`${Math.floor(v.seconds/60)} min ${v.seconds%60} s`:"",v.bps?Math.round(v.bps/1000)+" kb/s":""].filter(Boolean);
     setInfo(details.join(" · ")||"Windows no facilita propiedades para este archivo.");
   }catch{if(id===current.current)setInfo("Windows no pudo leer las propiedades del vídeo.")}
 }
 const rows=groups.videos.filter(f=>f.fileName.toLowerCase().includes(query.toLowerCase()) &&
  (filter==="all"|| (filter==="empty" && !f.sizeBytes) || (filter==="sub" && noSubs(f)) || (filter==="unknown" && f.detected.episode===null)));
 return <section className="renamer-layout library">
  <div className="topbar"><header><h1 className="page-title">Inspector</h1>
  <p className="page-subtitle">Auditoría e inspección de vídeos y subcarpetas en modo de lectura.</p></header>
  <button className="btn btn-primary" disabled={busy} onClick={()=>load()}><FolderOpen size={16}/>Analizar carpeta</button></div>
  {busy&&<p role="status">Revisando archivos…</p>}
  {error&&<p className="alert-banner alert-error">{error}</p>}
  {!busy&&!scan&&!error&&<div className="empty-state"><Clapperboard size={30}/>Selecciona una biblioteca para revisar capítulos, subtítulos y propiedades.</div>}
  {scan&&<>
    <div className="topbar"><span className="dup-path">{scan.directory}</span><button className="btn" onClick={()=>load(scan.directory)}>Actualizar</button></div>
    <div className="metrics">
      {([["all","Vídeos",groups.videos.length],["sub","Sin subtítulo externo",groups.videos.filter(noSubs).length],["empty","Vacíos",groups.videos.filter(f=>!f.sizeBytes).length],["unknown","Sin capítulo",groups.videos.filter(f=>f.detected.episode===null).length]] as const).map(([id,name,n])=>
      <button key={id} className="panel" aria-pressed={filter===id} onClick={()=>{setFilter(id);setLimit(40)}}><strong>{n}</strong>{name}</button>)}
    </div>
    {!!scan.warnings.length&&<details className="panel"><summary>{scan.warnings.length} avisos de lectura</summary>{scan.warnings.join(" · ")}</details>}
    <details className="panel" open><summary>Capítulos por serie y temporada · {episodes.length}</summary>
       <p className="page-subtitle">Se muestran huecos entre números detectados. Los episodios repetidos pueden ser versiones distintas.</p>
       {episodes.map(g=><div key={g.label} className="audit-row"><strong>{g.label} · {g.count} capítulos</strong>
         <span>{g.gaps.length?"Huecos: "+g.gaps.join(", "):"Sin huecos"} · {g.repeated.length?"Repetidos: "+g.repeated.join(", "):"Sin repeticiones"}</span></div>)}
    </details>
    {!!groups.unmatched.length&&<details className="panel"><summary>{groups.unmatched.length} anexos sin pareja inequívoca</summary>{groups.unmatched.map(f=><p className="dup-path" key={f.id}>{f.fullPath}</p>)}</details>}
    <div className="panel">
      <h2>Inspector · {rows.length} resultados</h2>
      <input type="text" placeholder="Buscar por nombre de vídeo" value={query} onChange={e=>{setQuery(e.target.value);setLimit(40)}}/>
      {rows.slice(0,limit).map(f=><div className="audit-row" key={f.id}>
        <strong>{f.fileName} · {size(f.sizeBytes)}</strong>
        <span className="dup-path">{f.parentDir}</span>
        {groups.links.get(f.id)?.map(side=><span key={side.id}>+ {side.fileName}</span>)}
        <div className="topbar"><button className="btn" onClick={()=>inspect(f)}><Search size={14}/>Propiedades</button>{selected===f.id&&<span>{info}</span>}</div>
      </div>)}
      {rows.length>limit&&<button className="btn" onClick={()=>setLimit(limit+40)}>Mostrar más</button>}
    </div>
  </>}
 </section>
}
