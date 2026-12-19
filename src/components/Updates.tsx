import {createPortal} from "react-dom";
import {useEffect,useRef,useState} from "react";
import {Channel,invoke} from "@tauri-apps/api/core";
import {Download, X} from "lucide-react";

const mb=(n:number)=>(n/1048576).toLocaleString("es-ES",{maximumFractionDigits:2})+" MB";
type Stage="checking"|"current"|"available"|"downloading"|"cancelling"|"ready"|"opening"|"opened"|"error";
export function Updates({settings}:{settings:HTMLElement|null}){
 const [version,setVersion]=useState("");
 const [stage,setStage]=useState<Stage>("checking");
 const [checked,setChecked]=useState("");
 const [error,setError]=useState("");
 const [[done,total],setProgress]=useState<[number,number|null]>([0,null]);
 const dialog=useRef<HTMLDialogElement>(null),started=useRef(false);
 const active=["downloading","cancelling","opening"].includes(stage);
 async function check(){
   setStage("checking");setError("");
   try{
     const next=await invoke<string|null>("update_check");
     setChecked(new Date().toLocaleTimeString("es-ES"));
     setVersion(next||"");
     setStage(next?(stage==="ready"&&next===version?"ready":"available"):"current");
     if(next)dialog.current?.showModal()
   }catch(e){setError(String(e));setStage(stage==="ready"?"ready":"error")}
 }
 useEffect(()=>{if(!started.current){started.current=true;void check()}},[]);
 async function download(){
   setProgress([0,null]);setError("");setStage("downloading");
   const progress=new Channel<[number,number|null]>();
   progress.onmessage=data=>setProgress(data);
   try{await invoke("update_download",{progress});setStage("ready")}
   catch(e){setError(String(e));setStage("available")}
 }
 async function install(){
   setStage("opening");
   try{await invoke("update_install");setStage("opened")}
   catch(e){setError(String(e));setStage("available")}
 }
 const status={checking:"Buscando actualizaciones…",current:"Estás al día",available:"Actualización disponible",downloading:"Descargando instalador",cancelling:"Cancelando…",ready:"Instalador verificado",opening:"Abriendo el instalador…",opened:"Instalador abierto",error:"No se pudo comprobar la versión"}[stage];
 const percent=total?Math.min(100,Math.floor(done/total*100)):null;
 return <>
 {settings&&createPortal(<div className="panel update-settings"><h2>Actualizaciones</h2>
 <p className="page-subtitle" role="status">Versión instalada 1.9.7 · {status} {version}</p>
 {checked&&stage!=="checking"&&<p className="page-subtitle">Última comprobación a las {checked}</p>}
 {error&&<p role="alert">{error}</p>}
 <div className="topbar">
 <button className="btn btn-primary" disabled={active||stage==="checking"} onClick={()=>void check()}>{stage==="checking"?"Buscando…":"Buscar actualizaciones"}</button>
 {version&&stage!=="opened"&&stage!=="checking"&&stage!=="error"&&<button className="btn" onClick={()=>dialog.current?.showModal()}>Ver actualización</button>}
 </div></div>,settings)}
 <dialog className="app-dialog update-dialog" ref={dialog} aria-labelledby="update-title" onCancel={e=>{if(active)e.preventDefault()}}>
 <div className="topbar"><Download size={22}/><strong>GestorMedia {version}</strong><button className="btn" aria-label="Cerrar actualización" disabled={active} onClick={()=>dialog.current?.close()}><X size={16}/></button></div>
 <h2 id="update-title" aria-live="polite">{status}</h2>
 {stage==="available"&&<p>Tu versión es 1.9.7. Al terminar la descarga podrás elegir cuándo instalar.</p>}
 {(stage==="downloading"||stage==="cancelling"||stage==="ready")&&<><progress aria-label="Descarga del instalador" max={100} value={stage==="ready"?100:percent??undefined}/><p role="status">{stage==="ready"?"100 %":percent===100?"Verificando…":percent===null?"Descargando…":percent+" %"} · {mb(done)}{total?" de "+mb(total):""}</p></>}
 {stage==="ready"&&<p>Guarda tu trabajo antes de continuar. El instalador puede cerrar GestorMedia.</p>}
 {stage==="opened"&&<p>Continúa en el asistente de instalación.</p>}
 {error&&<p role="alert">{error}</p>}
 <footer>
 {!active&&<button className="btn" onClick={()=>dialog.current?.close()}>{stage==="opened"?"Cerrar":"Más tarde"}</button>}
 {stage==="available"&&<button className="btn btn-primary" onClick={download}>{error?"Reintentar descarga":"Descargar"}</button>}
 {stage==="downloading"&&<button className="btn" onClick={()=>{setStage("cancelling");void invoke("update_cancel").catch(e=>setError(String(e)))}}>Cancelar descarga</button>}
 {stage==="ready"&&<button className="btn btn-primary" onClick={install}>Instalar ahora</button>}
 </footer></dialog>
 </>
}
