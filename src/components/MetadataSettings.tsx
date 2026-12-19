import {useEffect,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {checkApi,credential} from "../catalog";

export function MetadataSettings(){
 const [key,setKey]=useState(""),[saved,setSaved]=useState(false);
 const [busy,setBusy]=useState(true),[status,setStatus]=useState("");
 const load=()=>invoke<string>("tmdb_token",{action:"load",token:null});
 useEffect(()=>{void load().then(v=>setSaved(Boolean(v))).catch(()=>setSaved(false)).finally(()=>setBusy(false))},[]);
 async function run(action:"test"|"store"|"forget"){
   setBusy(true);setStatus("");
   try{
     if(action==="test"){
       await checkApi(credential(key)||await load());
       setStatus("Conexión con TMDB verificada.");
     }else{
       await invoke("tmdb_token",{action,token:action==="store"?credential(key):null});
       setSaved(action==="store");setKey("");
       setStatus(action==="store"?"Clave guardada. Pulsa Actualizar metadatos en Biblioteca.":"Clave eliminada.");
     }
   }catch(e){setStatus(String(e))}finally{setBusy(false)}
 }
 return <div className="panel">
   <h2>The Movie Database (TMDB)</h2>
   <p className="page-subtitle">Usa tu clave API v3 o token de lectura v4 para identificar películas y series. Se guarda en las credenciales de Windows. Sin clave, las series se consultan en TVmaze.</p>
   <input type="password" aria-label="Clave API de TMDB" autoComplete="off" style={{width:"100%",height:40,marginBlock:12}} disabled={busy} value={key} onChange={e=>{setKey(e.target.value);setStatus("")}} placeholder={saved?"Clave guardada · escribe otra para sustituirla":"Clave API o token de lectura"}/>
   <div className="topbar">
     <button className="btn btn-primary" disabled={busy||!credential(key)} onClick={()=>run("store")}>Guardar API</button>
     <button className="btn" disabled={busy||(!credential(key)&&!saved)} onClick={()=>run("test")}>Probar conexión</button>
     {saved&&<button className="btn" disabled={busy} onClick={()=>run("forget")}>Eliminar clave</button>}
   </div>
   {status&&<p role="status">{status}</p>}
 </div>
}
