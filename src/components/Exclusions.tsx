import {useState} from "react";
import {open} from "@tauri-apps/plugin-dialog";
import {FolderPlus, X} from "lucide-react";
import {exclusions,saveExclusions,normalizeFolder} from "../exclusions";

export function Exclusions(){
 const [rules,setRules]=useState(exclusions);
 const [input,setInput]=useState("");
 const [error,setError]=useState("");
 function save(next:string[]){
   try{saveExclusions(next);setRules(next);setInput("");setError("")}
   catch{setError("No se pudo guardar la lista en este equipo.")}
 }
 function add(value:string){
   const name=value.trim();
   if(!normalizeFolder(name))return;
   if(rules.some(v=>normalizeFolder(v)===normalizeFolder(name)))return setError("Ya está en la lista.");
   save([...rules,name])
 }
 return <section className="panel exclusions">
   <h2>Exclusiones de metadatos</h2>
   <p className="page-subtitle">Estas carpetas y sus subcarpetas siguen en Biblioteca. Sus títulos y carátulas se gestionan sin consultas en línea.</p>
   <form className="topbar" onSubmit={e=>{e.preventDefault();add(input)}}>
     <input type="text" aria-label="Nombre o ruta de la carpeta" placeholder="Nombre o ruta de la carpeta" value={input} onChange={e=>setInput(e.target.value)}/>
     <button className="btn" disabled={!input.trim()}>Añadir exclusión</button>
     <button type="button" className="btn" onClick={async()=>{try{const path=await open({directory:true,multiple:false});if(path)add(path)}catch(e){setError(String(e))}}}><FolderPlus size={16}/> Elegir carpeta</button>
   </form>
   {rules.map(rule=><div className="drive" key={rule}><span>{rule}</span><small>{/[\\/]/.test(rule)?"Ruta concreta":"En cualquier disco"}</small><button className="btn" aria-label={"Quitar exclusión "+rule} onClick={()=>save(rules.filter(v=>v!==rule))}><X size={15}/></button></div>)}
   {error&&<p role="alert">{error}</p>}
 </section>
}
