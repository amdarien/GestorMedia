import {afterMovement} from "./Shelf";
import {useState,useEffect} from "react";
import {invoke} from "@tauri-apps/api/core";
import {open} from "@tauri-apps/plugin-dialog";
import {confirm} from "../confirm";
import type {Work} from "../catalog";
import {bytes} from "./Disks";

type Item={from:string;to:string;stamp:string};
type Job={id:string;items:Item[];bytes:number;cross:boolean;done:number;state:string;reverse:boolean};
const number=(n:number)=>String(n).padStart(2,"0");
const clean=(s:string)=>s.replace(/[\\/:*?"<>|]/g," ").replace(/\s+/g," ").trim().replace(/[. ]+$/,"");
export function Transfers({work,close}:{work?:Work;close?:()=>void}){
 const [jobs,setJobs]=useState<Job[]>([]),[plan,setPlan]=useState<Job>(),[working,setWorking]=useState(false);
 const [message,setMessage]=useState(""),[selected,setSelected]=useState(new Set<string>());
 const [original,setOriginal]=useState(false);
 async function refresh(){try{setJobs(await invoke<Job[]>("transfer_list")||[])}catch(e){setMessage(String(e))}}
 useEffect(()=>{if(!work)void refresh()},[work]);
 async function preview(){
 if(!work)return;
 setPlan(undefined);setMessage("");
 try{
 const dest=await open({directory:true,multiple:false});if(!dest)return;
 const items:Item[]=[];
 const title=clean(work.meta.title),name=title+(!work.series&&work.meta.year?" ("+clean(work.meta.year)+")":"");
 for(const {f,extras,online} of work.copies){
 if(!online||!selected.has(f.fullPath))continue;
 const season=number(f.detected.season??1);
 const folder=[dest.replace(/[\\/]+$/,""),work.series?"Series":"Películas",name,...(work.series?["Temporada "+season]:[])].join("\\");
 const stem=original?f.stem:work.series?title+" - S"+season+"E"+number(f.detected.episode??0)+(f.episodeEnd?"-E"+number(f.episodeEnd):""):name;
 for(const file of [f,...extras])items.push({from:file.fullPath,to:folder+"\\"+stem+file.fileName.slice(f.stem.length),stamp:file.signature});
 }
 setPlan(await invoke<Job>("transfer_check",{items}));
 }catch(e){setMessage(String(e))}
 }
 async function run(job:Job,action:string){
 const verb=action==="start"?"Trasladar":action==="resume"?"Reanudar":"Deshacer";
 if(!await confirm(verb+" · "+job.items.length+" archivos · "+bytes(job.bytes)+"\n"+(job.cross?"Se verificará cada copia antes de retirar su origen.":"No se reemplazarán archivos existentes.")+"\nRevisa todos los destinos antes de aceptar.",{okLabel:verb,cancelLabel:"Cancelar"}))return;
 setWorking(true);setMessage("");
 try{
 await invoke("transfer_run",{action,items:action==="start"?job.items:[],id:job.id});
 const warning=await afterMovement();setMessage("Operación completada. Inventario actualizado."+warning);
 setPlan(undefined);setSelected(new Set());
 window.dispatchEvent(new Event("media-changed"));if(!warning)close?.()
 }catch(e){setMessage(String(e)+" · Consulta Traslados en Mis discos.")}
 finally{setWorking(false);if(!work)void refresh()}
 }
 return <details className={work?"":"panel"}><summary>{work?"Trasladar a otra carpeta o disco":"Traslados · "+jobs.length+" registros"}</summary>
 {work&&<fieldset disabled={working}><p>Marca las versiones que quieres mover. Se incluyen anexos con el mismo nombre base. Los archivos compartidos y los ambiguos quedan fuera.</p>
 {work.copies.map(({f,online,extras},i)=><label className="drive" key={i}><input type="checkbox" disabled={!online} checked={selected.has(f.fullPath)} onChange={e=>{const next=new Set(selected);if(e.target.checked)next.add(f.fullPath);else next.delete(f.fullPath);setSelected(next);setPlan(undefined)}}/>{f.fileName} · {extras.length} anexos · {f.parentDir}</label>)}
 <label className="drive"><input type="checkbox" checked={original} onChange={e=>{setOriginal(e.target.checked);setPlan(undefined)}}/>Mantener nombres originales</label>
 <button className="btn" disabled={!selected.size} onClick={preview}>Elegir destino y revisar</button></fieldset>}
 {message&&<p role="status">{message}</p>}
 {working&&<button className="btn" onClick={()=>invoke("stop_transfer")}>Pausar traslado</button>}
 {(plan?[plan]:jobs).map(j=><div key={j.id}><h3>{j.state} · {j.done} de {j.items.length} · {bytes(j.bytes)} · {j.cross?"Entre discos":"Misma unidad"}</h3>
 {j.items.map((v,i)=><p key={i}><small>{j.reverse?v.to:v.from}</small><br/>→ {j.reverse?v.from:v.to}</p>)}
 <button className="btn btn-primary" disabled={working} onClick={()=>run(j,plan?"start":j.state==="Completado"?"undo":"resume")}>{plan?"Trasladar archivos":j.state==="Completado"?"Deshacer traslado":"Reanudar traslado"}</button></div>)}</details>
}
