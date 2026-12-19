import type {RenameOperation} from "../types/media";
import {video} from "../library";
import {useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {confirm} from "@tauri-apps/plugin-dialog";
import {inventory,buildCatalog,type Entry,type Saved,type Work,type Meta} from "../catalog";

type Plan={refreshPoster?:boolean;folder:string;nfo:string;poster?:string;existing:boolean;routes?:string;moves:{from:string;to:string}[];fingerprint:string};
function request(w:Work,meta:Meta,index:number,keep:boolean){
 const {title,original="",year,genre,cast,director,plot,imdb}=meta;
 return {artwork_url:meta.poster,id:w.key,series:w.series,title,original,year,genre,cast,director,plot,imdb,keep,
 locations:w.copies.filter((_,i)=>w.series||index===i).map(({f})=>({path:f.fullPath,stamp:f.signature,season:f.detected.season,episode:f.detected.episode}))}
}
export async function syncSeries(stop:()=>boolean,only?:Set<string>){
 const snapshots=await inventory();
 const series=buildCatalog(snapshots).filter(w=>w.series&&(!only||only.has(w.key)));
 if(!series.length)return [];
 const data=new Map(await invoke<[string,string][]>("library_data",{id:null,data:null}));
 const warnings:string[]=[];
 for(let i=0;i<series.length&&!stop();i+=30){
  const requests=series.slice(i,i+30).map(w=>{
    const saved:Saved=JSON.parse(data.get(w.key)||"{}");
    return request(w,saved.info||w.meta,0,false)
  });
  warnings.push(...await invoke<string[]>("shelf_sync",{requests})||[]);
 }
 return warnings;
}
type Change=[string,string,string];
async function syncRenamed(operations:RenameOperation[],undo:boolean){
 const changes:Change[]=[];
 for(const {signature,fromPath,toPath} of operations){
  const [from,to]=undo?[toPath,fromPath]:[fromPath,toPath];
  if(video.includes(to.split(".").pop()?.toLowerCase()||""))changes.push([signature,from,to]);
 }
 if(!changes.length)return [];
 const entries=await invoke<Entry[]>("renamed_entries",{changes});
 if(!entries.length)return [];
 const byPath=new Map(changes.map(change=>[change[2],change]));
 const works=buildCatalog([{entries,root:"",id:"",online:true,updated:0,warnings:[],pending:0,count:entries.length,changed:entries.length}]);
 const groups=works.filter(w=>w.series).map(w=>[w.key,w.copies.map(c=>byPath.get(c.f.fullPath)!)]);
 if(!groups.length)return [];
 const missing=await invoke<string[]>("patch_routes",{groups});
 return missing.length?syncSeries(()=>false,new Set(missing)):[];
}
export async function afterMovement(operations?:RenameOperation[],undo=false){
 let warning="";
 try{
 const warnings=operations?await syncRenamed(operations,undo):await syncSeries(()=>false);
 if(warnings.length)warning=warnings.join(" · ");
 }catch(e){warning=String(e)}
 window.dispatchEvent(new Event("catalog-changed"));
 return warning?" No se pudieron actualizar todas las fichas. "+warning:""
}
async function poster(url:string){
 if(!/^https:\/\/(image\.tmdb\.org|static\.tvmaze\.com)\//.test(url))throw Error("Proveedor de carátulas desconocido");
 const cached=await caches.match(url).catch(()=>undefined);
 const res=cached||await fetch(url,{referrerPolicy:"no-referrer",redirect:"error",signal:AbortSignal.timeout(20000)});
 if(!res.ok||Number(res.headers.get("Content-Length"))>12582912)throw Error("Póster no disponible");
 const blob=await res.blob();if(blob.size>12582912)throw Error("Póster demasiado grande");
 return new Promise<string>((resolve,reject)=>{const reader=new FileReader();reader.onerror=()=>reject(Error("Error leyendo imagen"));reader.onload=()=>resolve(String(reader.result).split(",")[1]);reader.readAsDataURL(blob)})
}
async function apply(req:ReturnType<typeof request>,plan:Plan,meta:Meta){
 let image:string|null=null;
 let note=plan.poster&&!plan.refreshPoster?" · Póster local":meta.poster?" · Póster descargado":" · Sin póster disponible";
 if((!plan.poster||plan.refreshPoster)&&meta.poster){try{image=await poster(meta.poster)}catch{note=" · No se pudo descargar el póster. Puedes reintentar al guardar."}}
 await invoke("shelf_save",{request:req,fingerprint:plan.fingerprint,image});
 window.dispatchEvent(new CustomEvent("poster-changed",{detail:req.id}));
 if(plan.moves.length){window.dispatchEvent(new Event("media-changed"));window.dispatchEvent(new Event("catalog-changed"))}
 return "Ficha guardada en "+plan.folder+note;
}
export async function identified(w:Work,m:Meta){
 if(!w.series)return "Ficha guardada. Revisa la carpeta de película antes de aplicar cambios.";
 const req=request(w,m,0,false);
 const plan=await invoke<Plan>("shelf_plan",{request:req});
 return apply(req,plan,m)
}
export function Shelf({work:w}:{work:Work}){
 const [index,setIndex]=useState(Math.max(0,w.copies.findIndex(c=>c.online)));
 const [keep,setKeep]=useState(false),[busy,setBusy]=useState(false);
 const [plan,setPlan]=useState<Plan>(),[msg,setMsg]=useState("");
 const req=request(w,w.meta,index,keep);
 const reset=()=>{setPlan(undefined);setMsg("")};
 async function review(){
 reset();setBusy(true);
 try{setPlan(await invoke<Plan>("shelf_plan",{request:req}))}
 catch(e){setMsg(String(e))}finally{setBusy(false)}
 }
 async function save(){
 if(!plan)return;
 setBusy(true);
 try{
 if(plan.moves.length&&!await confirm("Trasladar "+plan.moves.length+" archivos a "+plan.folder+" y guardar la ficha. Puedes deshacer el traslado en Mis discos. Los archivos generados se conservan.",{title:"Organizar película",okLabel:"Trasladar",cancelLabel:"Cancelar"}))return;
 setMsg(await apply(req,plan,w.meta));setPlan(undefined)
 }catch(e){setMsg(String(e))}finally{setBusy(false)}
 }
 return <details className="shelf-export" open={!w.series}>
 <summary>{w.series?"Archivos de la serie":"Carpeta de película"}</summary>
 <fieldset disabled={busy}>
 {w.series?<p>La carpeta Biblioteca junto al programa guarda la ficha, el póster y las ubicaciones de todos los capítulos. Los vídeos se quedan en sus discos.</p>:<>
 <label>Versión<select value={index} onChange={e=>{setIndex(Number(e.target.value));reset()}}>{w.copies.map(({f,online},i)=><option key={i} disabled={!online} value={i}>{f.fullPath}</option>)}</select></label>
 <label className="drive"><input type="checkbox" checked={keep} onChange={e=>{setKeep(e.target.checked);reset()}}/>Ya tiene carpeta propia. Conservarla</label></>}
 <button className="btn" disabled={!w.series&&!w.copies[index]?.online} onClick={review}>Ver destinos de la ficha</button>
 {plan&&<div className="panel"><strong>{plan.folder}</strong>
 {plan.moves.map(i=><p key={i.from}>{i.from}<br/>→ {i.to}</p>)}
 <p>{plan.existing&&!w.series?"Conservar NFO":"Guardar NFO"} · {plan.nfo}</p>
 {plan.routes&&<p>Ubicaciones · {plan.routes}</p>}
 <p>{plan.poster?"Póster local · "+plan.poster:w.meta.poster?"Se descargará el póster de "+w.meta.source:"Sin póster disponible. Identifica la obra para buscarlo."}</p>
 <button className="btn btn-primary" onClick={save}>{plan.moves.length?"Organizar y guardar":"Guardar archivos"}</button></div>}
 {busy&&<p>Preparando archivos…</p>}{msg&&<p role="status">{msg}</p>}
 </fieldset></details>
}
