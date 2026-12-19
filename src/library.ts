import type {ScannedFile} from "./types/media";

export const video = ["mp4","mkv","avi","mov","mpg","mpeg","wmv","ts","m4v","flv","webm"];
export const subtitles = ["srt","ass","ssa","vtt","sub","idx"];
export const associated = [...subtitles,"nfo","jpg","png"];
export function groupFiles(files:ScannedFile[]) {
  const owners = new Map<string,ScannedFile[]>();
  const links = new Map<string,ScannedFile[]>();
  const unmatched:ScannedFile[]=[];
  const videos=files.filter(f=>!associated.includes(f.extension.toLowerCase()));
  const key=(file:ScannedFile, stem:string)=>file.parentDir.toLowerCase()+"\n"+stem.toLowerCase();
  for(const f of videos) {
    if (!video.includes(f.extension.toLowerCase())) continue;
    const id=key(f,f.stem);
    owners.set(id,[...(owners.get(id)??[]),f]);
  }
  for(const f of files) {
    if(!associated.includes(f.extension.toLowerCase())) continue;
    let stem=f.stem;
    let found=false;
    while(stem) {
      const candidates=owners.get(key(f,stem));
      if(candidates) {
        if(candidates.length===1) {
          const id=candidates[0].id;
          links.set(id,[...(links.get(id)??[]),f]);
          found=true;
        }
        break;
      }
      const dot=stem.lastIndexOf(".");
      if(dot<1 || !/^[a-z0-9_-]{1,24}$/i.test(stem.slice(dot+1))) break;
      stem=stem.slice(0,dot);
    }
    if(!found) unmatched.push(f);
  }
  return {videos,links,unmatched};
}

// Keep this independent of the number of files in the scan. The rename path
// may supply just one episode while the library supplies the entire season.
const seasonFolder=/^(?:(.+?)[\s._–-]+)?(?:[\[(]?(?:temporada|temp|season|t|s)[\s._-]*(\d{1,3})|(\d{1,3})[ªºa.]?\s*(?:temporada|season))[\])]?$/i;
const episodeMarker=/(?:^|[\s._\-(\[])(?:s(\d{1,2})[\s._-]*e|t(\d{1,2})[\s._-]*c|(\d{1,2})\s*x\s*|(?:cap(?:ítulo|itulo)?|ep(?:isodio)?|episode)[\s._-]*)(\d{1,4})(?:-e\d+)?(?=$|[\s._\-\])])/i;
const tidy=(s:string)=>s.replace(/[._]+/g," ").replace(/^[\s\[\]()–-]+|[\s\[\]()–-]+$/g,"").replace(/\s+/g," ");
const foldTitle=(s:string)=>tidy(s).normalize("NFD").replace(/\p{M}/gu,"").toLowerCase();

export const stripOrder=(v:string)=>tidy(v).replace(/^0\d{1,3}[\s–-]+(?=\p{L})/u,"");
const cleanTag=(v:string)=>tidy(v.replace(/[\s._-]+[\[(]?(?:480p|720p|1080p|2160p|4k|blu-?ray|web-dl|hdtv|x26[45]|hd\b).*/i,""));
const movieRoot=/^(?:peliculas?|movies?|films?|cine)(?:\s|$)/;
const generic=/^(?:[a-z]:|series?|tv|tv shows|novelas?|videos?|descargas|downloads|media|temporadas?|copias|episodes?|capitulos?|\d+)$/;
export function movieTitle(stem:string){
 const clean=cleanTag(stem);
 return tidy(clean.replace(/[\s._-]+[\[(]?(?:19|20)\d{2}[\])]?$/,""))||clean||stem
}
export function seriesInfo(f:ScannedFile){
 const parts=f.parentDir.split(/[\\/]/).filter(Boolean);
 const parent=cleanTag(parts.pop()||"");
 const folder=seasonFolder.exec(parent);
 const ancestor=cleanTag(parts[parts.length-1]||"");
 const marker=episodeMarker.exec(f.stem);
 const numbered=/^(?:T(\d{1,3})[- ._]*C|(\d{1,3})-)(\d{1,4})\s*-\s*(.+)$/i.exec(f.stem);
 const bracketYear=/[\[(](?:19|20)\d{2}[\])]/.test(f.stem);
 if(!marker&&!folder&&!numbered&&(bracketYear||[...parts,parent].some(v=>movieRoot.test(foldTitle(v)))))return null;
 const episode=marker?Number(marker[4]):numbered?Number(numbered[3]):f.detected.episode;
 if(episode==null)return null;
 const dir=stripOrder(folder?(folder[1]||ancestor):parent);
 const named=dir&&!generic.test(foldTitle(dir))&&!movieRoot.test(foldTitle(dir));
 const prefix=marker?cleanTag(f.stem.slice(0,marker.index)):"";
 const prefixSeason=seasonFolder.exec(prefix);
 const before=stripOrder(prefixSeason?.[1]||prefix);
 const suffix=marker?tidy(f.stem.slice(marker.index+marker[0].length)):"";
 const detected=stripOrder(cleanTag(numbered?.[4]||f.detected.name));
 const base=before||detected;
 const same=base&&foldTitle(base)===foldTitle(dir);
 const useFolder=named&&(folder||(!before&&!!marker)||same||/^\d+$/.test(f.stem));
 const rawTitle=useFolder?dir:base||suffix||dir||f.stem;
 const title=stripOrder(seasonFolder.exec(rawTitle)?.[1]||rawTitle);
 const season=Number(marker?.[1]??marker?.[2]??marker?.[3]??numbered?.[1]??numbered?.[2]??folder?.[2]??folder?.[3]??prefixSeason?.[2]??prefixSeason?.[3]??f.detected.season??1);
 const year=title.match(/\b(?:19|20)\d{2}\b/)?.[0]||"";
 const name=movieTitle(title);
 return {name,year,season,episode,nested:!!folder&&!folder[1],subtitle:suffix&&foldTitle(suffix)!==foldTitle(name)?suffix:undefined};
}

export function audit(files:ScannedFile[]) {
  const groups=new Map<string,Map<number,number>>();
  for(const f of files){
    const show=seriesInfo(f);
    if(!show)continue;
    const {name,season,episode}=show;
    const label=name+" · "+(season===0?"Especiales":"Temporada "+season);
    if(!groups.has(label)) groups.set(label,new Map());
    const counts=groups.get(label)!;
    for(let n=episode;n<=(f.episodeEnd??episode);n++)counts.set(n,(counts.get(n)??0)+1);
  }
  return [...groups].map(([label,counts])=>{
    const nums=[...counts.keys()].sort((a,b)=>a-b);
    const gaps:string[]=[];
    for(let i=1;i<nums.length;i++){
      const start=nums[i-1]+1, end=nums[i]-1;
      if(start<=end) gaps.push(start===end?String(start):start+"–"+end);
    }
    return {label,gaps,repeated:nums.filter(n=>counts.get(n)!>1),count:nums.length};
  });
}

// A recursive scan can cover multiple shows. Only share the title within a single show root.
export function episodeFolder(directory:string,folderName:string,files:ScannedFile[]){
 const season=/^(?:t|temp(?:orada)?|s|season)[ ._-]*\d+$/i;
 const parts=(s:string)=>s.split(/[\\/]/).filter(Boolean);
 const root=parts(directory);
 const folders=[...new Set(files.map(v=>v.parentDir.toLowerCase()))];
 if(!files.some(v=>v.detected.episode!=null)||files.some(v=>video.includes(v.extension.toLowerCase())&&v.detected.episode==null))return "";
 const withinShow=folders.every(path=>{
   const segments=parts(path);
   if(!root.every((name,i)=>name.toLowerCase()===segments[i]))return false;
   return segments.length===root.length||(segments.length===root.length+1&&season.test(segments[segments.length-1]))
 });
 if(!withinShow)return "";
 const title=season.test(folderName)?root[root.length-2]:folderName;
 return title&&!/^[A-Za-z]:$/.test(title)&&!season.test(title)?title.trim():"";
}
