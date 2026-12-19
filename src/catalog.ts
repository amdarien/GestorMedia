import type {ScannedFile} from "./types/media";
import {invoke} from "@tauri-apps/api/core";
import {video,groupFiles,subtitles,seriesInfo,movieTitle,stripOrder} from "./library";

export type Entry={pending?:boolean;file:ScannedFile;nfo:string|null};
export type Snapshot={count:number;changed:number;pending:number;root:string;id:string;online:boolean;entries:Entry[];warnings:string[];updated:number};
export type Meta={original?:string;title:string;year:string;genre:string;cast:string;director:string;plot:string;imdb:string;poster:string;source:string;rating?:number;votes?:string;expected?:number[];future?:number[];link?:string;category?:string;collection?:string;country?:string;language?:string;date?:string};
export type Work={localOnly?:boolean;key:string;series:boolean;meta:Meta;copies:{single:boolean;extras:ScannedFile[];subs:string[];audio:string[];codec:string;height:number;seconds:number;f:ScannedFile;online:boolean;pending?:boolean;episode?:string;root:string}[]};
export type Tech={height:number;seconds:number;audio:string[];codec:string|null};
export type Saved={tech?:Tech}&{info?:Meta;favorite?:boolean;watched?:boolean};
export const blank:Meta={title:"",year:"",genre:"",cast:"",director:"",plot:"",imdb:"",poster:"",source:"Local"};
export function parseNfo(text:string):Partial<Meta>{
 if(!text||/<!doctype|<!entity/i.test(text))return {};
 const doc=new DOMParser().parseFromString(text,"application/xml");
 const get=(s:string)=>doc.querySelector(s)?.textContent?.trim()||"";
 const list=(s:string)=>Array.from(doc.querySelectorAll(s),el=>el.textContent?.trim()).filter(Boolean).join(", ");
 const imdb=get("imdbid")||get("uniqueid[type='imdb']")||text.match(/\btt\d{5,12}\b/)?.[0]||"";
 const m={original:get("originaltitle"),title:get("title"),country:list("country"),language:get("original_language"),collection:get("set > name"),genre:list("genre"),cast:list("actor > name"),director:list("director"),plot:get("plot"),year:get("year"),imdb};
 return Object.values(m).some(Boolean)?{...m,source:"NFO"}:{};
}
export async function inventory(){
 const result=await invoke<Snapshot[]>("inventory_page",{source:null,offset:0});
 if(!result)return invoke<Snapshot[]>("inventory_load");
 for(const s of result){
 while(s.entries.length<s.count){
  const [page]=await invoke<Snapshot[]>("inventory_page",{source:s.id,offset:s.entries.length});
  if(!page||page.updated!==s.updated||page.online!==s.online||page.root!==s.root||!page.entries.length)throw Error("Cambió el inventario. Vuelve a abrir la biblioteca.");
  s.entries.push(...page.entries);
 }
 }
 return result
}
import {excluded,exclusions} from "./exclusions";
export function buildCatalog(scans:Snapshot[]){
 const rules=typeof window==="undefined"?["Animados"]:exclusions();
 const cache=new Map<string,Partial<Meta>>();
 function read(nfo?:string){if(!nfo)return {};if(!cache.has(nfo))cache.set(nfo,parseNfo(nfo));return cache.get(nfo)!}
 const works=new Map<string,Work>(),nfos=new Map<string,string>(),seen=new Set<string>();
 for(const s of scans)for(const {file:f,nfo} of s.entries)if(nfo)nfos.set(s.id+"|"+(f.parentDir+"/"+f.stem).toLowerCase(),nfo);
 for(const s of scans){
 // Incremental snapshots can reuse a scan-local ID. Associate sidecars by full path.
 const {links,videos}=groupFiles(s.entries.map(({file:f})=>({...f,id:f.fullPath})));
 const siblings=new Map<string,number>();
 for(const f of videos)siblings.set(f.parentDir,(siblings.get(f.parentDir)||0)+1);
 for(const {file:f,pending} of s.entries){
 if(f.parentDir.toLowerCase().endsWith(".gestormedia-cuarentena")||!video.includes(f.extension.toLowerCase())||seen.has(f.fullPath+f.signature))continue;
 seen.add(f.fullPath+f.signature);
 const show=seriesInfo(f);
 const series=!!show;
 const dir=f.parentDir.toLowerCase(), up=dir.replace(/[\\/][^\\/]+$/,"");
 const local=nfos.get(s.id+'|'+dir+"/"+f.stem.toLowerCase());
 const common=series?(nfos.get(s.id+'|'+dir+"/tvshow")||(show?.nested?nfos.get(s.id+'|'+up+"/tvshow"):undefined)):nfos.get(s.id+'|'+dir+"/movie");
 const info=read((series?common:(local||common))||"");
 const name=show?.name||movieTitle(f.stem);
 const title=series&&info.title?stripOrder(info.title):info.title||name;
 const year=info.year||(show?show.year:f.stem.match(/\b(?:19|20)\d{2}\b/)?.[0]||"");
 const localOnly=excluded(f.parentDir,rules);
 const key=JSON.stringify([series,name.toLowerCase(),show?show.year:f.stem.match(/\b(?:19|20)\d{2}\b/)?.[0]||""]);
 if(!works.has(key)) works.set(key,{key,series,meta:{...blank,...info,title,year},copies:[]});
 const w=works.get(key)!;
 if(localOnly)w.localOnly=true;
 if(info.source)w.meta={...w.meta,...info,title,year};
 const extras=links.get(f.fullPath)||[];
 const subs=extras.filter(v=>subtitles.includes(v.extension.toLowerCase())).map(v=>v.stem.slice(f.stem.length+1).split(".")[0].toLowerCase()||"Sin idioma");
 const h=Number(f.stem.match(/\b(480|576|720|1080|1440|2160|4320)p\b/i)?.[1]||0);
 const tracks=readTrack(local);
 w.copies.push({single:siblings.get(f.parentDir)===1,extras,subs,audio:tracks.audio,codec:tracks.codec||f.stem.match(/\b(x26[45]|AV1|HEVC|H[.]?26[45])\b/i)?.[0]?.toUpperCase()||"",height:tracks.height||h,seconds:0,f:{...f,detected:{name,episode:show?.episode??null,season:show?.season??null}},online:s.online&&!pending,pending,episode:series?read(local).title||show?.subtitle:undefined,root:s.root});
 }
 }
 return [...works.values()];
}

function readTrack(text?:string){
 const empty={height:0,codec:"",audio:[] as string[]};
 if(!text||!text.includes("streamdetails")||/<!doctype|<!entity/i.test(text))return empty;
 const doc=new DOMParser().parseFromString(text,"application/xml");
 return {height:Number(doc.querySelector("video > height")?.textContent||0),codec:doc.querySelector("video > codec")?.textContent||"",audio:Array.from(doc.querySelectorAll("audio > language"),n=>n.textContent||"").filter(Boolean)}
}
export type Candidate={original?:string;title:string;year:string;id:number;provider:string};
export function credential(raw:string){return raw.trim().replace(/^Bearer\s+/i,"")}
async function tmdb(path:string,raw:string){
 const key=credential(raw);
 if(!key)throw Error("Añade tu clave de TMDB en Configuración para consultar películas.");
 const v3=/^[a-f0-9]{32}$/i.test(key);
 const url="https://api.themoviedb.org/3/"+path+(v3?(path.includes("?")?"&":"?")+"api_key="+encodeURIComponent(key):"");
 let res:Response;
 try{res=await request(url,v3?{}:{headers:{Authorization:"Bearer "+key}})}
 catch{throw Error("Sin conexión con TMDB. Comprueba la red y vuelve a intentarlo.")}
 if(!res.ok)throw Error([401,403].includes(res.status)?"TMDB rechazó la clave. Revísala en Configuración.":res.status===429?"Límite de TMDB alcanzado. Inténtalo más tarde.":"TMDB no pudo devolver la ficha ("+res.status+").");
 return res
}
export async function checkApi(key:string){await tmdb("authentication",key)}
export async function resolveMeta(m:Meta,series:boolean,token:string){
 const raw=m.imdb.trim();
 if(raw){
 const imdb=raw.match(/^(?:https?:\/\/(?:www\.|m\.)?imdb\.com\/title\/)?(tt\d{7,10})(?:[/?#].*)?$/i)?.[1].toLowerCase();
 if(!imdb)throw Error("Introduce un ID como tt1234567 o el enlace de IMDb.");
 let result;
 if(token||!series){
 const data=await (await tmdb("find/"+imdb+"?external_source=imdb_id&language=es-ES",token)).json();
 result=data[series?"tv_results":"movie_results"]?.[0]
 }else{
 const res=await request("https://api.tvmaze.com/lookup/shows?imdb="+imdb);
 if(res.ok)result=await res.json();
 else if(res.status!==404)throw Error("TVmaze no disponible")
 }
 if(!result?.id)throw Error("Sin coincidencia para "+imdb+" como "+(series?"serie":"película")+". Revisa el ID o busca por título.");
 const info=await details({id:result.id,title:result.name||result.title,year:"",provider:token?"TMDB":"TVmaze"},series,token);
 if(info.imdb&&info.imdb!==imdb)throw Error("El proveedor devolvió otro ID. Revisa la ficha.");
 return {...info,imdb}
 }
 const known=m.link?.match(/^https:\/\/www\.themoviedb\.org\/(tv|movie)\/(\d+)$/);
 if(token&&known&&known[1]===(series?"tv":"movie"))return details({id:Number(known[2]),title:m.title,year:m.year,provider:"TMDB"},series,token);
 const clean=(v:string)=>v.normalize("NFD").toLowerCase().replace(/[^\p{L}\p{N}]/gu,"");
 const found=await lookup(m.title.trim(),series,token);
 const exact=found.filter(v=>[v.title,v.original].some(t=>t&&clean(t)===clean(m.title))&&(!m.year||m.year===v.year));
 if(exact.length===1)return details(exact[0],series,token);
 return found
}
export async function lookup(title:string,series:boolean,token:string):Promise<Candidate[]>{
 const q=encodeURIComponent(title);
 if(token){
 const res=await tmdb("search/"+(series?"tv":"movie")+"?language=es-ES&query="+q,token);
 return (await res.json()).results.slice(0,8).map((v:any)=>({original:v.original_title||v.original_name,title:v.title||v.name,year:(v.release_date||v.first_air_date||"").slice(0,4),id:v.id,provider:"TMDB"}));
 }
 if(!series)throw Error("Añade la clave de TMDB en Configuración para consultar películas.");
 const res=await request("https://api.tvmaze.com/search/shows?q="+q);
 if(!res.ok)throw Error("TVmaze no disponible");
 return (await res.json()).slice(0,8).map(({show:v}:any)=>({title:v.name,year:(v.premiered||"").slice(0,4),id:v.id,provider:"TVmaze"}));
}
export async function details(c:Candidate,series:boolean,token:string):Promise<Meta>{
 const tm=c.provider==="TMDB";
 const kind=series?"tv":"movie";
 const res=tm?await tmdb(kind+"/"+c.id+"?language=es-ES&append_to_response=credits,external_ids",token):await request("https://api.tvmaze.com/shows/"+c.id+"?embed[]=cast&embed[]=episodes");
 if(!res.ok)throw Error("No se ha podido descargar la ficha");
 const d=await res.json();
 const expected:number[]=[],future:number[]=[];
 const today=new Date().toISOString().slice(0,10);
 if(tm)for(const s of d.seasons||[]){
 if(s.air_date>today)future[s.season_number]=s.episode_count;
 else expected[s.season_number]=s.episode_count;
 }
 else for(const e of d._embedded?.episodes||[])if(e.number&&e.airdate){
 if(e.airdate<=today)expected[e.season]=Math.max(expected[e.season]||0,e.number);
 else future[e.season]=(future[e.season]||0)+1;
 }
 return {original:d.original_title||d.original_name||d.name||c.title,title:d.title||d.name||c.title,year:(d.release_date||d.first_air_date||d.premiered||c.year).slice(0,4),genre:(d.genres||[]).map((g:any)=>tm?g.name:g).join(", "),
 cast:(tm?d.credits?.cast||[]:d._embedded?.cast||[]).map((p:any)=>tm?p.name:p.person.name).join(", "),
 director:(d.credits?.crew||[]).filter((p:any)=>p.job==="Director").map((p:any)=>p.name).join(", "),
 imdb:d.external_ids?.imdb_id||d.externals?.imdb||"",plot:tm?d.overview||"":(d.summary||"").replace(/<[^>]*>/g,""),
 date:new Date().toLocaleDateString("es-ES"),country:tm?(d.production_countries||[]).map((v:any)=>v.name).join(", "):d.network?.country?.name||"",language:d.original_language||d.language||"",collection:d.belongs_to_collection?.name||"",source:c.provider,link:tm?"https://www.themoviedb.org/"+kind+"/"+c.id:d.url,poster:tm&&d.poster_path?"https://image.tmdb.org/t/p/w342"+d.poster_path:d.image?.medium||"",expected,future};
}
async function request(url:string,options?:RequestInit){
 for(let attempt=0;attempt<3;attempt++){
 const r=await fetch(url,{...options,signal:AbortSignal.timeout(15000)});
 if(![429,502,503,504].includes(r.status)||attempt===2)return r;
 const wait=Number(r.headers.get("Retry-After"))||2**attempt;
 if(wait>10)return r;
 await new Promise(resolve=>setTimeout(resolve,wait*1000));
 }
 throw Error("Sin respuesta del proveedor")
}
