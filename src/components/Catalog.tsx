import {Shelf,identified} from "./Shelf";
import {Transfers} from "./Transfers";
import {useState,useEffect,useMemo,useRef} from "react";
import {invoke} from "@tauri-apps/api/core";
import {open} from "@tauri-apps/plugin-dialog";
import {Film,Tv,Heart,Play,FolderOpen,Check} from "lucide-react";
import {inventory,type Tech,buildCatalog,resolveMeta,lookup,details,type Meta,type Candidate,type Saved,type Work} from "../catalog";
import {bytes} from "./Disks";
const order=new Intl.Collator("es",{numeric:true});
const empty={query:"",director:"",collection:"",country:"",language:"",audio:"",sub:"",resolution:"",codec:"",rating:"",source:"",type:"",genre:"",actor:"",year:"",root:"",state:"",sort:"Título"};
const fold=(s:string)=>s.normalize("NFD").replace(/[\u0300-\u036f]/g,"").toLowerCase();
const parts=(s:string)=>s.split(",").map(v=>v.trim()).filter(Boolean);
function Cover({work:w,posters}:{work:Work;posters:boolean}){
 const [image,setImage]=useState("");
 const [broken,setBroken]=useState("");
 const target=w.localOnly?"":w.meta.poster;
 const [revision,setRevision]=useState(0);
 const host=useRef<HTMLDivElement>(null);
 const [near,setNear]=useState(false);
 useEffect(()=>{
 const observer=new IntersectionObserver(entries=>setNear(entries.some(e=>e.isIntersecting)),{rootMargin:"240px"});
 if(host.current)observer.observe(host.current);
 const reload=(e:Event)=>{if((e as CustomEvent).detail===w.key)setRevision(n=>n+1)};
 window.addEventListener("poster-changed",reload);
 return ()=>{observer.disconnect();window.removeEventListener("poster-changed",reload)}
 },[w.key]);
 const first=w.copies.find(c=>c.online);
 const path=first?.f.fullPath,stamp=first?.f.signature;
 useEffect(()=>{
 if(!near)return;
 let live=true,url="";
 const cached=async()=>{
 const online=!!target&&/^https:\/\/(image\.tmdb\.org|static\.tvmaze\.com)\//.test(target);
 if(w.series||path){
 const local=await invoke<string|null>("local_poster",{id:w.key,video:w.series?null:path,stamp:stamp||"",single:first?.single||false}).catch(()=>null);
 if(!live)return;
 if(typeof local==="string"&&local.startsWith("data:image/")){setImage(local);return}
 }
 if(!online)return;
 const cache=await caches.open("gm-posters-v1").catch(()=>null);
 let response=await cache?.match(target);
 if(!response&&posters){
 response=await fetch(target,{referrerPolicy:"no-referrer",redirect:"error",signal:AbortSignal.timeout(12000)});
 if(!response.ok||!/^image\/(jpeg|png|webp)/.test(response.headers.get("Content-Type")||""))return;
 await cache?.put(target,response.clone()).catch(()=>{});
 }
 if(response&&live){const blob=await response.blob();if(live){url=URL.createObjectURL(blob);setImage(url)}}
 };
 setImage("");setBroken("");void cached().catch(()=>{});
 return ()=>{live=false;if(url)URL.revokeObjectURL(url)}
 },[target,posters,w.key,w.series,path,stamp,near,revision,first?.single]);
 const m=w.meta;
 return <div ref={host} className={"cover "+(w.series?"tv":"")}>
 {image&&image!==broken?<img loading="lazy" referrerPolicy="no-referrer" alt="" src={image} onError={()=>setBroken(image)}/>:<>{w.series?<Tv/>:<Film/>}<strong>{m.title}</strong><small>{m.genre|| (w.series?"Serie":"Película")}</small></>}
 </div>
}
export function Catalog({go}:{go:(id:string)=>void}){
 const [works,setWorks]=useState<Work[]>([]),[saved,setSaved]=useState<Record<string,Saved>>({});
 const [advanced,setAdvanced]=useState(false);
 const [filters,setFilters]=useState(empty),[list,setList]=useState(false),[limit,setLimit]=useState(80);
 const [posters,setPosters]=useState(localStorage.getItem("online-posters")==="1");
 const [token,setToken]=useState(""),[msg,setMsg]=useState(""),[busy,setBusy]=useState(false);
 const [edit,setEdit]=useState<Meta>(),[id,setId]=useState(""),[matches,setMatches]=useState<Candidate[]>([]);
 const modal=useRef<HTMLDialogElement>(null);
 const [presets,setPresets]=useState<Record<string,typeof empty>>(()=>{try{return JSON.parse(localStorage.getItem("catalog-filters")||"{}")||{}}catch{return {}}});
 function preset(name:string,remove=false){if(!name.trim())return;
 const next={...presets,[name]:filters};if(remove)delete next[name];localStorage.setItem("catalog-filters",JSON.stringify(next));setPresets(next)}
 async function refresh(){
 try{
 const [snap,data]=await Promise.all([inventory(),invoke<[string,string][]>("library_data",{id:null,data:null})]);
 setWorks(buildCatalog(snap));setSaved(Object.fromEntries(data.map(([k,v])=>[k,JSON.parse(v)])));
 }catch(e){setMsg(String(e))}}
 useEffect(()=>{void refresh();window.addEventListener("catalog-changed",refresh);return ()=>window.removeEventListener("catalog-changed",refresh)},[]);
 const all=useMemo(()=>works.map(w=>({...w,copies:w.copies.map(c=>{
 const t=saved["tech/"+c.f.signature]?.tech;
 return t?{...c,height:t.height||c.height,seconds:t.seconds,codec:t.codec||c.codec,audio:[...new Set([...c.audio,...t.audio])]}:c;
 }),meta:saved[w.key]?.info||w.meta})),[works,saved]);
 const w=all.find(v=>v.key===id);
 const opts=useMemo(()=>{const unique=(v:string[])=>[...new Set(v.filter(Boolean))].sort((a,b)=>a.localeCompare(b,"es"));
 return {type:["Película","Serie","Novela"],genre:unique(all.flatMap(v=>parts(v.meta.genre))),actor:unique(all.flatMap(v=>parts(v.meta.cast))),year:unique(all.map(v=>v.meta.year)).reverse(),root:unique(all.flatMap(v=>v.copies.map(c=>c.root))),state:["Disponibles","Desconectados","Favoritos","Vistos","Pendientes","Sin identificar","Solo locales"],sort:["Título","Año","Nota IMDb","Tamaño","Duración","Modificación"],
 director:unique(all.flatMap(v=>parts(v.meta.director))),collection:unique(all.map(v=>v.meta.collection||"")),country:unique(all.flatMap(v=>parts(v.meta.country||""))),language:unique(all.map(v=>v.meta.language||"")),source:unique(all.map(v=>v.meta.source)),audio:unique(all.flatMap(v=>v.copies.flatMap(c=>c.audio))),sub:unique(all.flatMap(v=>v.copies.flatMap(c=>c.subs))),resolution:["720p+","1080p+","2160p+"],codec:unique(all.flatMap(v=>v.copies.map(c=>c.codec))),rating:["5+","6+","7+","8+","9+"]}},[all]);
 function update(key:string,value:string){setLimit(80);setFilters({...filters,[key]:value})}
 const visible=useMemo(()=>{
 const f=filters;
 const term=fold(f.query);
 const duration=(v:Work)=>v.copies.reduce((n,c)=>n+c.seconds,0);
 const recent=(v:Work)=>v.copies.reduce((n,c)=>Math.max(n,c.f.modified||0),0);
 const size=(v:Work)=>v.copies.reduce((n,c)=>n+c.f.sizeBytes,0);
 return all.filter(v=>{
 const m=v.meta,s=saved[v.key],online=v.copies.some(c=>c.online&&(!f.root||f.root===c.root));
 if(f.director&&!parts(m.director).includes(f.director)||f.country&&!parts(m.country||"").includes(f.country)||f.collection&&m.collection!==f.collection||f.language&&m.language!==f.language||f.source&&m.source!==f.source||f.rating&&(m.rating||0)<parseInt(f.rating))return false;
 if(!v.copies.some(c=>(!f.root||f.root===c.root)&&(!f.audio||c.audio.includes(f.audio))&&(!f.sub||c.subs.includes(f.sub))&&(!f.codec||f.codec===c.codec)&&(!f.resolution||c.height>=parseInt(f.resolution))&&(f.state!=="Disponibles"||c.online)))return false;
 return (!f.type||f.type===(m.category|| (v.series?"Serie":"Película")))&&(!f.genre||parts(m.genre).includes(f.genre))&&(!f.actor||parts(m.cast).includes(f.actor))&&(!f.year||f.year===m.year)&&(!f.root||v.copies.some(c=>c.root===f.root))&&
 (!f.state||({"Disponibles":online,"Desconectados":!online,"Favoritos":s?.favorite,"Vistos":s?.watched,"Pendientes":!s?.watched,"Solo locales":v.localOnly,"Sin identificar":!v.localOnly&&m.source==="Local"} as Record<string,boolean|undefined>)[f.state])&&
 (!f.query||fold([m.title,m.genre,m.cast,m.director,m.imdb,...v.copies.map(c=>c.f.fileName)].join(" ")).includes(term))
 }).sort((a,b)=>(f.sort==="Título"?0:f.sort==="Año"?Number(b.meta.year)-Number(a.meta.year):f.sort==="Nota IMDb"?(b.meta.rating||0)-(a.meta.rating||0):f.sort==="Duración"?duration(b)-duration(a):f.sort==="Modificación"?recent(b)-recent(a):size(b)-size(a))||order.compare(a.meta.title,b.meta.title))
 },[all,filters,saved]);
 async function task(fn:()=>Promise<void>){setBusy(true);setMsg("");try{await fn()}catch(e){setMsg(String(e))}finally{setBusy(false)}}
 useEffect(()=>{if(id&&msg)modal.current?.scrollTo(0,0)},[msg,id]);
 async function save(changes:Record<string,Saved>){
 const data=Object.entries(changes).map(([k,v])=>[k,JSON.stringify({...saved[k],...v})]);
 await invoke("save_metadata",{updates:data});setSaved(prev=>({...prev,...Object.fromEntries(data.map(([k,d])=>[k,JSON.parse(d)]))}))
 }
 const stop=useRef(false);
 const [updating,setUpdating]=useState(false);
 type Issue={key:string;title:string;reason:string;choices:Candidate[]};
 const [issues,setIssues]=useState<Issue[]>([]);
 const [reviewLimit,setReviewLimit]=useState(25);
 const [progress,setProgress]=useState(0);
 const [reviewing,setReviewing]=useState(false);
 function openWork(v:Work,issue?:Issue){
   setMsg(issue?.reason||"");setId(v.key);setEdit(v.meta);
   setMatches(issue?.choices||[]);setReviewing(!!issue);
   modal.current?.showModal()
 }
 useEffect(()=>{
   if(!id||!modal.current)return;
   modal.current.scrollTop=0;
   if(correction.current)correction.current.open=reviewing
 },[id,reviewing]);
 function resolved(key:string){setIssues(prev=>prev.filter(v=>v.key!==key))}

 const correction=useRef<HTMLDetailsElement>(null);
 useEffect(()=>{void invoke<string>("tmdb_token",{action:"load",token:null}).then(v=>setToken(v||"")).catch(()=>{})},[]);
 async function commit(v:Work,info:Meta,category=v.meta.category){
   const next={...info,category,...(info.imdb&&info.imdb===v.meta.imdb?{rating:v.meta.rating,votes:v.meta.votes}:{})};
   await save({[v.key]:{info:next}});
   if(id===v.key){setEdit(next);setMatches([])}
   try{const note=await identified(v,next);if(id===v.key)resolved(v.key);return note}catch(e){throw Error("Ficha actualizada en el catálogo. No se pudo guardar en disco. "+String(e))}
 }
 async function updateOne(v:Work,m:Meta){
   if(v.localOnly)return;
   setMsg("Buscando la ficha…");setMatches([]);
   const changed=m.title!==v.meta.title||m.year!==v.meta.year;
   const result=await resolveMeta({...m,link:changed||m.imdb!==v.meta.imdb?undefined:m.link,imdb:changed&&m.imdb===v.meta.imdb?"":m.imdb},v.series,token);
   if(Array.isArray(result)){
     if(correction.current)correction.current.open=true;
     setMatches(result);setMsg(result.length?"Elige la coincidencia correcta en la lista.":"Sin resultados. Prueba otro título o ID de IMDb.");return
   }
   setMsg(await commit(v,result,m.category))
 }
 async function updateAll(){
   stop.current=false;setUpdating(true);setIssues([]);setReviewLimit(25);setProgress(0);
   let count=0,manual=0,local=0;
   const notes:Issue[]=[];
   try{
    for(const [i,v] of visible.entries()){
     if(stop.current)break;
     setProgress(100*i/visible.length);
     if(v.localOnly){local++;continue}
     if(v.meta.source==="Manual"){manual++;continue}
     setMsg("Actualizando "+(i+1)+" de "+visible.length+" · "+v.meta.title);
     try{
       const result=await resolveMeta(v.meta,v.series,token);
       if(stop.current)break;
       if(Array.isArray(result)){notes.push({key:v.key,title:v.meta.title,reason:result.length?"Elige la ficha que corresponde a tu archivo.":"Sin resultados. Prueba otro título o ID de IMDb.",choices:result});continue}
       await commit(v,result);count++
     }catch(e){notes.push({key:v.key,title:v.meta.title,reason:String(e),choices:[]});if(/rechazó|Límite de TMDB/.test(String(e)))break}
    }
    setIssues(notes);setMsg((stop.current?"Detenido · ":"")+count+(count===1?" ficha actualizada · ":" fichas actualizadas · ")+manual+" manuales conservadas · "+local+(local===1?" solo local · ":" solo locales · ")+(visible.length-count-manual-local)+" pendientes"+(notes.length?" · "+notes[0].reason:""))
   }finally{setUpdating(false)}
 }
 const [inspecting,setInspecting]=useState(false);
 useEffect(()=>()=>{stop.current=true},[]);
 async function inspect(){
 stop.current=false;setInspecting(true);
 let read=0,skipped=0;
 try{
 const copies=visible.flatMap(v=>v.copies).filter(c=>c.online&&!saved["tech/"+c.f.signature]);
 for(let i=0;i<copies.length&&!stop.current;i+=20){
 const changes:Record<string,Saved>={};
 for(const {f} of copies.slice(i,i+20)){
 if(stop.current)break;
 setMsg("Leyendo propiedades · "+(read+skipped+1)+" de "+copies.length);
 try{const tech=await invoke<Tech>("inspect_video",{path:f.fullPath,stamp:f.signature});if(!tech)throw Error();changes["tech/"+f.signature]={tech};read++}catch{skipped++}
 }
 const data=Object.entries(changes).map(([k,v])=>[k,JSON.stringify(v)]);
 if(data.length){await invoke("save_metadata",{updates:data});setSaved(prev=>({...prev,...changes}))}
 }
 setMsg(read+" vídeos analizados · "+skipped+" omitidos");
 }finally{setInspecting(false)}
 }
 async function ratings(){
 const ids=all.map(v=>v.meta.imdb).filter(Boolean);
 if(!ids.length){setMsg("Primero identifica alguna obra con un ID de IMDb.");return}
 const path=await open({multiple:false,filters:[{name:"title.ratings.tsv.gz",extensions:["tsv","gz"]}]});if(!path)return;
 const notes=await invoke<Record<string,[string,string]>>("imdb_ratings",{path,ids});
 await save(Object.fromEntries(all.filter(v=>notes[v.meta.imdb]).map(v=>[v.key,{info:{...v.meta,rating:Number(notes[v.meta.imdb][0]),votes:notes[v.meta.imdb][1]}}])));
 setMsg(Object.keys(notes).length+" notas importadas")
 }
 function seasons(v:Work){
 const groups=new Map<number,Work["copies"]>();
 v.copies.forEach(c=>{const season=c.f.detected.season??1;if(!groups.has(season))groups.set(season,[]);groups.get(season)!.push(c)});
 v.meta.expected?.forEach((n,i)=>{if(i&&n&&!groups.has(i))groups.set(i,[])});
 v.meta.future?.forEach((n,i)=>{if(n&&!groups.has(i))groups.set(i,[])});
 return [...groups].sort(([a],[b])=>a-b).map(([season,copies])=>{
 const nums=new Set<number>();
 for(const {f} of copies){const a=f.detected.episode??0;for(let i=a;i<=Math.min(a+1000,f.episodeEnd??a);i++)nums.add(i)}
 const max=Math.min(10000,v.meta.expected?.[season]||Math.max(0,...nums));
 const missing=Array.from({length:max},(_,i)=>i+1).filter(n=>!nums.has(n));
 return <details key={season} open={groups.size<=3} className="season"><summary>{v.series?(season===0?"Especiales":"Temporada "+season)+" · "+nums.size+" capítulos":"Versiones"} · {copies.length} archivos</summary>
 {!!v.meta.future?.[season]&&<p>{v.meta.future[season]} próximos capítulos · {v.meta.source}</p>}
 {v.series&&!!missing.length&&<p className="gap-note">Posibles faltantes {missing.join(", ")} · {v.meta.expected?.[season]?v.meta.source:"según numeración local"}</p>}
 {copies.sort((a,b)=>(a.f.detected.episode||0)-(b.f.detected.episode||0)).map(({f,online,pending,episode,height,seconds,codec,subs,audio},i)=><div className="drive" key={i}><span>{v.series&&<strong>Capítulo {f.detected.episode}{f.episodeEnd!=null&&f.episodeEnd!==f.detected.episode?"–"+f.episodeEnd:""}{episode?" · "+episode:""}<br/></strong>}{f.fullPath}<br/><small>{[bytes(f.sizeBytes),height?height+"p":"",codec,seconds?Math.floor(seconds/60)+" min":"",...audio,subs.length?"Sub. "+subs.join(", "):""].filter(Boolean).join(" · ")} · {pending?"Pendiente de comprobar":online?"Disponible":"Desconectado"}</small></span>
 {[false,true].map(folder=><button className="btn" key={String(folder)} disabled={!online} onClick={()=>task(()=>invoke("play_media",{path:f.fullPath,stamp:f.signature,folder}))}>{folder?<FolderOpen size={15}/>:<Play size={15}/>} {folder?"Carpeta":"Reproducir"}</button>)}</div>)}</details>})
 }

 return <section className="renamer-layout catalog">
 <header className="topbar"><div><h1 className="page-title">Biblioteca</h1><p className="page-subtitle">{visible.length} de {all.length} títulos · {all.reduce((n,v)=>n+v.copies.length,0)} vídeos</p></div>
 {updating?<button className="btn" onClick={()=>{stop.current=true}}>Detener actualización</button>:<button className="btn btn-primary" disabled={busy||!visible.length} onClick={()=>task(updateAll)}>Actualizar metadatos</button>}
 <button className="btn" onClick={()=>setList(!list)}>{list?"Carátulas":"Lista"}</button>
 <button className="btn btn-primary" onClick={()=>go("disks")}>Mis discos</button></header>
 <p className="page-subtitle">Actualizar consulta los títulos o ID filtrados en {token?"TMDB":"TVmaze para series. Añade TMDB en Configuración para películas"}. Las fichas manuales se conservan.</p>
 {msg&&!id&&<div role="status">{msg}</div>}
 {updating&&<progress aria-label="Actualización de metadatos" style={{width:"100%"}} value={progress} max={100}/>}
 {!!issues.length&&<details className="panel reviews" open><summary>Revisar resultados ({issues.length})</summary>
 {issues.slice(0,reviewLimit).map(issue=><div className="review-row" key={issue.key}>
   <div><strong>{issue.title}</strong><p className="page-subtitle">{issue.reason}</p></div>
   <button className="btn" disabled={busy} onClick={()=>{const item=all.find(v=>v.key===issue.key);if(item)openWork(item,issue);else setMsg("El título ya no está en el inventario.")}}>{issue.choices.length?"Ver coincidencias ("+issue.choices.length+")":"Revisar ficha"}</button>
 </div>)}
 {reviewLimit<issues.length&&<button className="btn" onClick={()=>setReviewLimit(v=>v+25)}>Mostrar más resultados</button>}
 </details>}
 <div className="panel filters">
 <input type="search" placeholder="Título, actor, dirección o archivo" value={filters.query} onChange={e=>update("query",e.target.value)}/>
 {Object.entries(opts).slice(0,advanced?undefined:3).map(([k,options],i)=>{const label=["Tipo","Género","Actor","Año","Ubicación","Estado","Ordenar por","Dirección","Colección","País","Idioma original","Fuente","Audio","Subtítulos externos","Resolución","Códec","Nota IMDb"][i];return <select key={k} aria-label={label} value={filters[k as keyof typeof filters]} onChange={e=>update(k,e.target.value)}>
 {k!=="sort"&&<option value="">{label}</option>}{options.map(o=><option key={o}>{o}</option>)}</select>})}
 <button className="btn" onClick={()=>setAdvanced(!advanced)}>{advanced?"Menos filtros":"Más filtros"}</button><button className="btn" onClick={()=>setFilters(empty)}>Limpiar filtros</button>
 <details><summary>Mis filtros</summary><form onSubmit={e=>{e.preventDefault();preset(String(new FormData(e.currentTarget).get("name")));e.currentTarget.reset()}}><input name="name" placeholder="Nombre del filtro" required/><button className="btn">Guardar</button></form>
 {Object.entries(presets).map(([n,f])=><div key={n}><button className="btn" onClick={()=>{setAdvanced(true);setFilters({...empty,...f})}}>{n}</button><button className="btn" aria-label={"Quitar "+n} onClick={()=>preset(n,true)}>×</button></div>)}</details>
 <details><summary>Propiedades técnicas</summary><p>Se leen los vídeos disponibles de los títulos filtrados. La lectura puede tardar. Los campos sin información se excluyen de los filtros específicos.</p><button className="btn" disabled={busy} onClick={()=>task(inspect)}>Analizar propiedades</button></details>
 <details><summary>Fuentes de datos</summary><label><input type="checkbox" checked={posters} onChange={e=>{setPosters(e.target.checked);localStorage.setItem("online-posters",e.target.checked?"1":"0")}}/> Descargar carátulas en línea al abrir la biblioteca</label><button className="btn" disabled={busy} onClick={()=>task(ratings)}>Importar notas IMDb</button>
 <button className="btn" onClick={()=>task(async()=>{await caches.delete("gm-posters-v1");setPosters(false);localStorage.removeItem("online-posters");setMsg("Caché de carátulas eliminada")})}>Vaciar caché de carátulas</button><p>Selecciona title.ratings.tsv.gz de IMDb para uso personal no comercial. Se cruzarán los identificadores guardados.</p>
 <p>TVmaze · CC BY-SA · https://www.tvmaze.com · This product uses the TMDB API but is not endorsed or certified by TMDB.</p></details></div>
 {inspecting&&<button className="btn" onClick={()=>{stop.current=true}}>Detener análisis</button>}
 {!visible.length&&<div className="panel"><h2>{all.length?"Sin coincidencias":"Añade tus películas y series"}</h2>{!all.length&&<p>En Mis discos selecciona unidades o carpetas y pulsa Actualizar inventario.</p>}</div>}
 <div className={list?"shelf rows":"shelf"}>{visible.slice(0,limit).map(v=><button key={v.key} className="tile" disabled={busy} onClick={()=>openWork(v,issues.find(i=>i.key===v.key))}>
 <Cover posters={posters} work={v}/><b>{saved[v.key]?.favorite?"♥ ":""}{v.meta.title}</b><small>{[v.meta.year,v.meta.category||(v.series?"Serie":"Película"),v.meta.rating?"★ "+v.meta.rating:"",v.localOnly?"Solo local":"",v.copies.length+" archivos",v.copies.some(c=>c.online)?"":"Desconectado"].filter(Boolean).join(" · ")}</small>
 </button>)}</div>
 {visible.length>limit&&<button className="btn" onClick={()=>setLimit(limit+80)}>Mostrar más</button>}
 <dialog ref={modal} className="work-modal" onClose={e=>{if(!e.currentTarget.open){setId("");setMsg("")}}} onCancel={e=>{if(busy)e.preventDefault()}}>
 {w&&edit&&<fieldset disabled={busy}>
 <div className="topbar"><h2>{w.meta.title} {w.meta.year}</h2><button className="btn" onClick={()=>modal.current?.close()}>Cerrar</button></div>
 {msg&&<p role="status">{msg}</p>}
 {!w.localOnly&&!!matches.length&&<div className="match-options" aria-label="Coincidencias">
 {matches.map(c=><button type="button" className="btn match-option" key={c.id} onClick={()=>task(async()=>{const info=await details(c,w.series,token);setMsg(await commit(w,info,edit.category))})}>
 <span>Usar {c.title} {c.year} · {c.id}</span>
 <small>{c.provider}{c.original&&c.original!==c.title?" · "+c.original:""}</small>
 </button>)}</div>}
 <div className="summary-work"><Cover posters={posters} work={w}/><div><strong>{w.meta.genre}</strong><p>{w.meta.plot}</p>
 <p>{w.meta.director}</p><p>{parts(w.meta.cast).map(actor=><button key={actor} className="btn" onClick={()=>{setFilters({...empty,actor});modal.current?.close()}}>{actor}</button>)}</p><p>{[w.meta.collection,w.meta.country,w.meta.language,w.meta.date].filter(Boolean).join(" · ")}</p>
 <small>{w.meta.source} {w.meta.link} {w.meta.imdb&&" · IMDb "+w.meta.imdb} {w.meta.rating&&"★ "+w.meta.rating+" / 10 · "+w.meta.votes+" votos"}</small>
 <div className="topbar"><button className="btn" onClick={()=>task(()=>save({[id]:{favorite:!saved[id]?.favorite}}))}><Heart size={15}/>{saved[id]?.favorite?"Quitar de favoritos":"Añadir a favoritos"}</button>
 <button className="btn" onClick={()=>task(()=>save({[id]:{watched:!saved[id]?.watched}}))}><Check size={15}/>{saved[id]?.watched?"Marcar pendiente":"Marcar como visto"}</button></div></div></div>
 <section className="chapters">{seasons(w)}</section>
 {w.localOnly?<p>Solo local · Carpeta excluida en Configuración. Puedes editar esta ficha sin consultar proveedores.</p>:<button className="btn btn-primary" onClick={()=>task(()=>updateOne(w,edit))}>Actualizar metadatos</button>}
 <details ref={correction}><summary>Identificar o corregir ficha</summary>
 <div className="filters">{(["title","original","year","genre","cast","director","imdb","plot","country","language","collection"] as const).map((k,i)=><label key={k}>{["Título","Título original","Año","Géneros","Reparto","Dirección","ID IMDb","Sinopsis","País","Idioma original","Colección"][i]}<input value={edit[k]||""} onChange={e=>{setMatches([]);setEdit({...edit,[k]:e.target.value})}}/></label>)}
 {w.series&&<label>Clasificación<select value={edit.category||"Serie"} onChange={e=>setEdit({...edit,category:e.target.value})}><option>Serie</option><option>Novela</option></select></label>}
 <button className="btn" disabled={!edit.title.trim()} onClick={()=>task(async()=>{if(!w.localOnly&&edit.imdb.trim()&&edit.imdb!==w.meta.imdb)return updateOne(w,edit);const next={...edit,link:undefined,source:"Manual",votes:edit.imdb===w.meta.imdb?edit.votes:undefined,rating:edit.imdb===w.meta.imdb?edit.rating:undefined};await save({[id]:{info:next}});setEdit(next);setMatches([]);setMsg(await identified(w,next));resolved(id)})}>Guardar ficha</button></div>
 {!w.localOnly&&<><p>Para corregir una ficha, cambia el ID de IMDb y pulsa Guardar ficha. También puedes buscar por título. Buscar envía el título al proveedor. Elegir una coincidencia sustituye la ficha y guarda el enlace a su carátula. Al guardar una serie se escribe su ficha en Biblioteca y se obtiene la carátula disponible. El token es temporal salvo que lo guardes en Windows.</p>
 <input type="password" autoComplete="off" placeholder="Token de lectura TMDB" value={token} onChange={e=>{setToken(e.target.value.trim());setMatches([])}}/>
 {(["load","store","forget"] as const).map((action,i)=><button key={action} className="btn" disabled={action==="store"&&!token} onClick={()=>task(async()=>{
 const result=await invoke<string>("tmdb_token",{action,token:action==="store"?token:null});
 if(action!=="store")setToken(result||"");setMatches([]);setMsg(["Token cargado","Guardado en el Administrador de credenciales de Windows","Token eliminado"][i])
 })}>{["Cargar de Windows","Guardar en Windows","Olvidar token"][i]}</button>)}
 <button className="btn" disabled={!edit.title.trim()} onClick={()=>task(async()=>{setMatches([]);setMsg("Buscando coincidencias…");const found=await lookup(edit.title,w.series,token);setMatches(found);modal.current?.scrollTo(0,0);setMsg(found.length?"Elige una coincidencia en la lista.":"Sin resultados")})}>Buscar en {token||!w.series?"TMDB":"TVmaze"}</button></>}
 </details>
 {w.series&&<details><summary>Organizar por temporada</summary><p>Se previsualizarán todos los vídeos y anexos de la carpeta con las reglas actuales del renombrador. Tras aplicar, actualiza el inventario.</p>{[...new Set(w.copies.filter(c=>c.online).map(c=>c.f.parentDir))].map(dir=><button className="btn" key={dir} onClick={()=>{window.dispatchEvent(new CustomEvent("organize-folder",{detail:dir}));go("renamer")}}>Revisar {dir}</button>)}</details>}
 <Shelf work={w} key={w.key+JSON.stringify(w.meta)}/><Transfers work={w} close={()=>modal.current?.close()}/></fieldset>}
 </dialog></section>
}
