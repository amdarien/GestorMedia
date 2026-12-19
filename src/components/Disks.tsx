import {syncSeries} from "./Shelf";
import {Transfers} from "./Transfers";
import {listen} from "@tauri-apps/api/event";
import {useEffect,useState,useRef} from "react";
import {invoke} from "@tauri-apps/api/core";
import {open} from "@tauri-apps/plugin-dialog";
import {confirm} from "../confirm";
import {HardDrive,FolderPlus,RefreshCw,ShieldCheck} from "lucide-react";
import {video,associated} from "../library";
import {buildCatalog,type Snapshot,type Saved} from "../catalog";

type Drive={unavailable:boolean;root:string;id:string;label:string;free:number;total:number;network:boolean};
type Row={id:string;path:string;bytes:number;files?:number|null;modified?:number;stamp:string};
export const bytes=(n:number)=>{const i=Math.min(4,Math.floor(Math.log2(Math.max(1,n))/10));return (n/1024**i).toLocaleString("es-ES",{maximumFractionDigits:1})+" "+["B","KiB","MiB","GiB","TiB"][i]};
export function Disks({mode,go}:{mode:string;go:(id:string)=>void}){
 const [units,setUnits]=useState<Drive[]>([]);
 const [roots,setRoots]=useState<string[]>([]);
 const [ext,setExt]=useState(".nfo");
 const [found,setFound]=useState<Row[]>([]);
 const [bin,setBin]=useState<Row[]>([]);
 const [chosen,setChosen]=useState(new Set<string>());
 const [inBin,setInBin]=useState(false);
 const [text,setText]=useState("");
 const [warnings,setWarnings]=useState<string[]>([]);
 const [status,setStatus]=useState("");
 const [working,setWorking]=useState("");
 const [paused,setPaused]=useState(false),[progress,setProgress]=useState("");
 useEffect(()=>{const off=listen<string>("inventory-progress",e=>setProgress(e.payload));return ()=>{void off.then(fn=>fn())}},[]);
 const stop=useRef(false);
 const [limit,setLimit]=useState(100);
 const [nfo,setNfo]=useState(new Map<string,string>());
 const [history,setHistory]=useState<[string,string,string,number][]>([]);
 const [sources,setSources]=useState<Snapshot[]>([]);
 const cleaning=mode==="clean";
 const refresh=async()=>{
   try{
    setUnits(await invoke<Drive[]>("list_drives")||[]);
    setBin(await invoke<Row[]>("cleanup_list")||[]);
    setSources(await invoke<Snapshot[]>("inventory_page",{source:null,offset:0})||[]);
    if(cleaning)setNfo(new Map(await invoke<[string,string][]>("nfo_status")||[]));
    setHistory(await invoke<typeof history>("cleanup_events")||[]);
   }catch(e){setWarnings([String(e)])}
 };
 useEffect(()=>{if(mode)void refresh();setChosen(new Set());const reload=()=>{if(mode)void refresh()};window.addEventListener("catalog-changed",reload);return ()=>window.removeEventListener("catalog-changed",reload)},[mode]);
 function reset(){setFound([]);setChosen(new Set());setLimit(100);setText("");setStatus("");setWarnings([])}
 function choose(list:string[]){reset();setRoots([...new Map(list.map(r=>[r.toLowerCase().replace(/[\\/]+$/,''),r])).values()])}
 async function browse(){
   const path=await open({directory:true,multiple:true});
   if(path) choose([...roots,...(typeof path==="string"?[path]:path)]);
 }
 async function run(index:boolean){
   const extensions=index?[...video,...associated]:ext.toLowerCase().split(/[,;\n]+/).map(s=>s.trim()).filter(Boolean);
   if(!extensions.length){setWarnings(["Escribe una extensión o un nombre de archivo"]);return}
   stop.current=false;reset();setProgress('');setPaused(false);setWorking("scan");setInBin(false);
   const hits=new Map<string,Row>();const errors:string[]=[];let count=0;
   const queue=roots.filter(p=>!roots.some(other=>other!==p && p.toLowerCase().startsWith(other.toLowerCase().replace(/[\\/]+$/,"")+"\\")));
   for(const [i,root] of queue.entries()){
    if(stop.current)break;
    setProgress("");setStatus(`Analizando ${i+1} de ${queue.length} · ${root}`);
    try{
     if(!index){
      const report=await invoke<{rows:Row[],warnings:string[]}>("cleanup_search",{root,patterns:extensions});
      for(const row of report.rows)hits.set(row.path,row);
      errors.push(...report.warnings);continue
     }
     const snap=await invoke<Snapshot>("inventory_scan",{root,extensions,catalog:index});
     errors.push(...snap.warnings);
     count+=snap.entries.length;
     if(index){
       const works=buildCatalog([snap]).filter(w=>w.meta.source==="NFO");
       if(works.length){
         const data=await invoke<[string,string][]>("library_data",{id:null,data:null});
         const saved=new Map(data);
         const updates=works.flatMap(w=>{
          const previous:Saved=JSON.parse(saved.get(w.key)??"{}");
          return previous.info&&previous.info.source!=="NFO"?[]:[[w.key,JSON.stringify({...previous,info:{...w.meta,...(previous.info?.imdb===w.meta.imdb?{rating:previous.info.rating,votes:previous.info.votes}:{})}})]];
         });
         if(updates.length)await invoke("save_metadata",{updates});
       }
     }
    }catch(e){errors.push(root+" · "+String(e))}
   }
   if(index&&!stop.current&&count>0){
    setStatus("Actualizando las carpetas de series en Biblioteca…");
    try{errors.push(...await syncSeries(()=>stop.current))}catch(e){errors.push(String(e))}
   }
   setFound([...hits.values()]);setWarnings(errors);
   setStatus((stop.current?"Cancelado · ":"")+(index?count+" archivos leídos":hits.size+(hits.size===1?" coincidencia":" coincidencias")));
   if(index){await refresh();window.dispatchEvent(new Event("catalog-changed"));}
   setWorking("");
 }
 const rows=(inBin?bin:found).filter(r=>r.path.toLowerCase().includes(text.toLowerCase()));
 const selected=rows.filter(r=>chosen.has(r.id));
 const amount=bytes(selected.reduce((s,r)=>s+r.bytes,0));
 async function act(action:string){
   const verb=action==="stage"?"Mover a cuarentena":action==="recycle"?"Enviar a la Papelera":action==="restore"?"Restaurar":"Eliminar definitivamente";
   const drives=[...new Set(selected.map(r=>r.path.split("\\")[0]))].join(", ");
   const extensions=[...new Set(selected.map(r=>"."+r.path.split(".").pop()?.toLowerCase()))].join(", ");
   const sample=selected.slice(0,4).map(r=>r.path).join("\n");
   if(!selected.length||!await confirm(`${verb} · ${selected.length} elementos · ${selected.filter(r=>r.files!=null).length} carpetas completas · ${amount}\n${drives} · ${extensions}\n${sample}\n${selected.length>4?"Y otros "+(selected.length-4)+" archivos.":""}\n${action==="recycle"?"Se recuperan desde la Papelera de Windows. Si Windows ofrece borrado permanente, cancela.":action==="purge"?"Esta operación es irreversible.":action==="stage"?"Se apartarán en el mismo disco. No se libera espacio. Otros reproductores pueden perder acceso a estos datos.": "Se respetarán los archivos existentes."}`,{title:"Confirmar selección",okLabel:verb,cancelLabel:"Cancelar"}))return;
   setWorking("change");stop.current=false;
   const errors:string[]=[];let processed=0;
   try{
    for(let i=0;i<selected.length&&!stop.current;i+=25){
      const part=selected.slice(i,i+25);
      errors.push(...await invoke<string[]>("cleanup",{items:part.map(r=>[r.id,r.stamp||""]),action}));
      processed+=part.length;setStatus(processed+" de "+selected.length);
    }
    reset();setStatus((processed-errors.length)+" completados · "+errors.length+" omitidos · "+(selected.length-processed)+" pendientes");
    setWarnings(errors);
   }catch(e){setWarnings([String(e)]);setChosen(new Set());setFound([])}
   finally{await refresh();setWorking("");window.dispatchEvent(new Event("media-changed"))}
 }
 const locals=units.filter(d=>!d.network&&!d.unavailable).map(d=>d.root);
 return <section className="renamer-layout disk-page">
  <header className="topbar"><div><h1 className="page-title">{cleaning?"Limpieza por nombre o extensión":"Mis discos"}</h1>
  <p className="page-subtitle">{cleaning?"Revisa la selección antes de apartar archivos.":"Elige dónde buscar vídeos, subtítulos y metadatos locales."}</p></div>
  {cleaning?<button disabled={!!working} className="btn" onClick={()=>{reset();setInBin(!inBin)}}>{inBin?"Volver a buscar":"Cuarentena ("+bin.length+")"}</button>:<button className="btn" onClick={()=>go("catalog")}>Ver catálogo</button>}</header>
  {(!cleaning||!inBin)&&<fieldset className="panel sources" disabled={!!working}>
    <h2>Ubicaciones</h2>
    <div className="topbar"><button className="btn" onClick={()=>choose(locals)}>Todos los discos locales</button>
    <button className="btn" onClick={browse}><FolderPlus size={16}/>Añadir carpeta</button>
    <button className="btn" onClick={()=>choose([])}>Desmarcar</button>
    <button className="btn" aria-label="Actualizar unidades" onClick={refresh}><RefreshCw size={15}/></button></div>
    {sources.length>0&&<button className="btn" onClick={()=>choose(sources.filter(s=>s.online).map(s=>s.root))}>Seleccionar ubicaciones guardadas</button>}
    {units.map(d=><label className="drive" key={d.root}><input type="checkbox" disabled={d.unavailable} checked={roots.includes(d.root)} onChange={e=>choose(e.target.checked?[...roots,d.root]:roots.filter(r=>r!==d.root))}/>
      <HardDrive size={21}/><span>{d.label|| (d.network?"Unidad de red":"Disco local")} · {d.root}</span>
      {d.unavailable&&<small>Unidad inaccesible o sin medio</small>}{d.total>0&&<span><progress max={d.total} value={d.total-d.free}/>{bytes(d.free)} libres de {bytes(d.total)}</span>}</label>)}
    {roots.filter(r=>!units.some(d=>d.root===r)).map(r=><label className="drive" key={r}><input type="checkbox" checked onChange={()=>choose(roots.filter(p=>p!==r))}/>{r}</label>)}
    <p className="page-subtitle">El programa protege su instalación. Al inventariar guarda copias de los NFO legibles y las fichas de series en Biblioteca. Se omiten carpetas de sistema y aplicaciones, enlaces, nombres que empiezan por punto (salvo .trickplay) y cuarentenas.</p>
    {cleaning&&<><div className="topbar">{[".nfo",".trickplay","thumb.jpg","*-thumb.jpg"].map(pattern=>{
      const list=ext.toLowerCase().split(/[,;]+/).map(s=>s.trim()).filter(Boolean);
      const on=list.includes(pattern);
      return <button key={pattern} aria-pressed={on} className={"btn"+(on?" btn-primary":"")} onClick={()=>{reset();setExt((on?list.filter(v=>v!==pattern):[...list,pattern]).join(", "))}}>{on?"✓ ":"+ "}{pattern}</button>})}</div>
      <p className="page-subtitle">Combina nombres y extensiones con comas. Las carpetas .trickplay se apartan completas en cuarentena. Se omiten las que contienen otros tipos de archivo.</p></>}
    <div className="topbar runbar">
    {cleaning&&<input type="text" aria-label="Extensiones a buscar" value={ext} onChange={e=>{reset();setExt(e.target.value)}} placeholder=".nfo, thumb.jpg, .trickplay"/>}
    <button className="btn btn-primary" disabled={!roots.length} onClick={()=>run(!cleaning)}>{cleaning?"Buscar archivos":"Actualizar inventario"} ({roots.length})</button>
    {cleaning&&<button className="btn" disabled={!roots.length} onClick={()=>run(true)}>Importar biblioteca y NFO</button>}</div>
  </fieldset>}
  <div className="topbar" role="status">{status}{working==="scan"&&<><button className="btn" onClick={async()=>{await invoke("pause_inventory",{paused:!paused});setPaused(!paused)}}>{paused?"Reanudar":"Pausar"}</button><small>{progress}</small></>}{working&&<button className="btn" onClick={()=>{stop.current=true;if(working==="scan")void invoke("cancel_inventory")}}>Cancelar</button>}</div>
  {!!warnings.length&&<details className="panel"><summary>{warnings.length} avisos</summary>{warnings.slice(0,100).map((e,i)=><p key={i}>{e}</p>)}</details>}
  {!cleaning&&<Transfers/>}
  {!cleaning&&<div className="panel"><h2>Últimos inventarios</h2>{!sources.length&&<p className="page-subtitle">Aún no hay carpetas guardadas.</p>}{sources.map(s=><div className="audit-row" key={s.id}><strong>{s.root}</strong>{s.count} archivos · {s.changed} cambios · {s.pending} pendientes · {new Date(s.updated*1000).toLocaleString("es-ES")} · {s.online?"Disponible":"Desconectado"}<button disabled={!!working} className="btn" onClick={async()=>{if(await confirm("Quitar del inventario "+s.root+" sin modificar los archivos del disco.",{okLabel:"Quitar",cancelLabel:"Cancelar"})){try{await invoke("forget_source",{id:s.id});await refresh()}catch(e){setWarnings([String(e)])}}}}>Quitar del catálogo</button></div>)}</div>}
  {cleaning&&<><p className="page-subtitle"><ShieldCheck size={14}/> {inBin?"Solo aquí puedes borrar definitivamente. Restaurar nunca reemplaza otro archivo.":"Los NFO pueden contener datos únicos. Importa la biblioteca antes de retirarlos. La cuarentena no libera espacio."}</p>
   {(inBin||found.length>0)&&<fieldset className="panel" disabled={!!working}>
     <input type="text" value={text} placeholder="Filtrar por ruta o nombre" onChange={e=>{setText(e.target.value);setChosen(new Set());setLimit(100)}}/>
     <div className="topbar">
     {[true,false].map(disk=><select key={String(disk)} aria-label={disk?"Marcar unidad":"Marcar carpeta"} value="" onChange={e=>{const path=e.target.value;setChosen(new Set(rows.filter(r=>r.path.slice(0,disk?3:r.path.lastIndexOf("\\"))===path).map(r=>r.id)))}}>
       <option value="" disabled>{disk?"Marcar unidad":"Marcar carpeta"}</option>
       {[...new Set(rows.map(r=>r.path.slice(0,disk?3:r.path.lastIndexOf("\\"))))].slice(0,500).map(path=><option key={path}>{path}</option>)}
     </select>)}</div>
     <div className="topbar selection"><label><input type="checkbox" checked={!!rows.length&&selected.length===rows.length} onChange={e=>setChosen(new Set(e.target.checked?rows.map(r=>r.id):[]))}/> Todos los filtrados ({rows.length})</label>
     <strong>{selected.length} seleccionados · {amount}</strong>
     <button className="btn btn-primary" disabled={!selected.length} onClick={()=>act(inBin?"restore":"stage")}>{inBin?"Restaurar selección":"Apartar selección"}</button>
     {!inBin&&<button className="btn" disabled={!selected.length||selected.some(r=>r.files!=null)} onClick={()=>act("recycle")}>Papelera de Windows</button>}
     <button className="btn" onClick={()=>setChosen(new Set(rows.slice(0,limit).map(r=>r.id)))}>Marcar visibles</button>
     {inBin&&<button className="btn erase" disabled={!selected.length} onClick={()=>act("purge")}>Eliminar definitivamente</button>}</div>
     {rows.slice(0,limit).map(r=><label className="drive" key={r.id}><input type="checkbox" checked={chosen.has(r.id)} onChange={()=>{const next=new Set(chosen);if(next.has(r.id))next.delete(r.id);else next.add(r.id);setChosen(next)}}/><span>{r.path}{r.files!=null&&<small> · Carpeta completa · {r.files} {r.files===1?'miniatura':'miniaturas'}</small>}{!inBin&&/\.nfo$/i.test(r.path)&&<small> · {nfo.get(r.stamp)||"Sin importar"}</small>}</span><small>{r.modified?new Date(r.modified*1000).toLocaleString('es-ES')+' · ':''}{bytes(r.bytes)}</small></label>)}
     {limit<rows.length&&<button className="btn" onClick={()=>setLimit(limit+100)}>Mostrar más</button>}
   </fieldset>}
  {!!history.length&&<details className="panel"><summary>Actividad de limpieza</summary>{history.map(([path,action,result,stamp],i)=><div key={i} className="drive"><small>{new Date(stamp*1000).toLocaleString("es-ES")}</small><b>{{stage:"Apartar",restore:"Restaurar",purge:"Eliminar",recycle:"Papelera"}[action]} · {result}</b><span>{path}</span></div>)}</details>}
  </>}
 </section>
}
